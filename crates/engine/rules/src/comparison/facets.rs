//! The facets of one matched pair and of one pair of sources.

use axioval_ir::wording::Listed as _;
use std::collections::{BTreeMap, BTreeSet};

use std::sync::Arc;

use axioval_engine::comparison::{Order, SURFACE_ROUNDING, Tolerance, numbers};
use axioval_engine::expression::from_geometry;
use axioval_engine::{
    ClassificationServiceHandle, CoordinateFrame, CoordinateSystemServiceHandle, MetricDirection,
    ObjectFrameError, ObjectFrameServiceHandle, PropertyResolutionServiceHandle, ProximityError,
    ProximityServiceHandle, RelationshipEdgesRequest, RelationshipKind,
    RelationshipSelectionServiceHandle, SourceCoordinateSystem, SurfaceBasis, SurfaceDirection,
    SurfaceDistanceEvidence, SurfaceDistanceRequest,
};
use axioval_ir::{
    DateTime, MEASURED_AREA, MEASURED_BOTTOM, MEASURED_EXTENT_X, MEASURED_EXTENT_Y,
    MEASURED_EXTENT_Z, MEASURED_TOP, MEASURED_VOLUME, Object, ObjectId, Property, PropertyValue,
    QuantityDimension, SourceId,
};

use super::{
    ComparedProperty, ComparisonRequest, ComparisonTolerance, Difference, Facet, GeometryMode,
    Measure, Measurement, ObjectChange, Revision, Side, SourceComparison, Unresolved, Witness,
};
use crate::body_facts::BodyFacts;
use crate::limits::longer;
use crate::selection::{NameSpec, enumerate};
use crate::support::{PropertyRef, display, number_bounds, resolve};
use crate::value_classes::same;

/// Where a revision's classification statements come from.
enum ClassificationBasis<'a> {
    Service(&'a ClassificationServiceHandle),
    Carried,
}

impl<'a> ClassificationBasis<'a> {
    fn of(revision: &Revision<'a>) -> Self {
        revision
            .context
            .services
            .get::<ClassificationServiceHandle>()
            .map_or(Self::Carried, Self::Service)
    }

    fn statements(&self, object: &Object) -> Result<BTreeSet<String>, String> {
        match self {
            Self::Carried => Ok(object
                .classifications
                .iter()
                .map(|c| format!("{}:{}", c.system, c.code))
                .collect()),
            Self::Service(service) => service
                .classifications(&object.id)
                .map(|assignments| {
                    assignments
                        .iter()
                        .map(|assignment| {
                            let codes: Vec<&str> = assignment
                                .codes
                                .iter()
                                .map(|code| code.as_deref().unwrap_or("?"))
                                .collect();
                            format!(
                                "{}:{}",
                                assignment.system.as_deref().unwrap_or("?"),
                                codes.join("/")
                            )
                        })
                        .collect()
                })
                .map_err(|error| error.to_string()),
        }
    }
}

/// Differences, gaps and undetermined measures collected for one pair.
#[derive(Default)]
pub(super) struct Outcome {
    pub(super) differences: Vec<Difference>,
    pub(super) unresolved: Vec<Unresolved>,
    pub(super) undetermined: Vec<Measurement>,
}

impl Outcome {
    pub(super) fn unresolved(
        &mut self,
        facet: Facet,
        subject: impl Into<String>,
        reason: impl Into<String>,
    ) {
        self.unresolved.push(Unresolved {
            facet,
            subject: subject.into(),
            reason: reason.into(),
        });
    }

    pub(super) fn stated(&mut self, facet: Facet, subject: &str, base: &str, revised: &str) {
        self.differences.push(Difference::Stated {
            facet,
            subject: subject.to_owned(),
            base: base.to_owned(),
            revised: revised.to_owned(),
        });
    }

    /// Judges a difference known to lie in `[lower, upper]`: changed when
    /// all of it exceeds the tolerance, unchanged when none of it does,
    /// otherwise undetermined.
    pub(super) fn measured(&mut self, measure: Measure, lower: f64, upper: f64, tolerance: f64) {
        self.witnessed(measure, (lower, upper), tolerance, None);
    }

    /// As [`Self::measured`], with where the difference is realised.
    pub(super) fn witnessed(
        &mut self,
        measure: Measure,
        (lower, upper): (f64, f64),
        tolerance: f64,
        witness: Option<Witness>,
    ) {
        let measurement = Measurement {
            measure,
            lower,
            upper,
            tolerance,
            witness,
        };
        match measure.exceeds((lower, upper), tolerance) {
            Some(true) => self.differences.push(Difference::Measured(measurement)),
            None => self.undetermined.push(measurement),
            Some(false) => {}
        }
    }

    /// Judges an exactly known difference.
    pub(super) fn exact(&mut self, measure: Measure, value: f64, tolerance: f64) {
        self.measured(measure, value, value, tolerance);
    }
}

/// How the objects of each revision are named when they are the target of a
/// relationship: by the identity of the pair they belong to, or else by
/// their identity in a scheme the comparison matches by.
pub(super) struct TargetNames<'o> {
    pub(super) base: BTreeMap<&'o ObjectId, String>,
    pub(super) revised: BTreeMap<&'o ObjectId, String>,
}

/// How a related object is named when two related-object sets are compared.
#[derive(Clone, Debug)]
pub(super) enum RelatedName {
    /// The same name on both sides: a matched pair's identity, or the
    /// scheme identity of an object the comparison does not match.
    Same(String),
    /// An object matched with nothing, held by its own side only.
    Unmatched(String),
}

/// What one side's objects relate to, one set per object at either end.
type Related = BTreeMap<ObjectId, BTreeSet<ObjectId>>;

/// One side's related objects per object, for every relationship kind.
pub(super) struct KindSide {
    /// Per kind, every object's related objects, or why the kind could not
    /// be listed.
    related: BTreeMap<RelationshipKind, Result<Related, String>>,
    /// The names related objects are compared by; an object missing here
    /// has no decided match.
    names: BTreeMap<ObjectId, RelatedName>,
}

/// The objects related to one object through one kind, by how they are
/// named: matched, unmatched, and undecided.
type Sorted = (BTreeSet<String>, Vec<String>, Vec<String>);

impl KindSide {
    /// Lists every kind's edges among `revision`'s objects once, through the
    /// revision's relationship service.
    pub(super) fn of(revision: &Revision<'_>, names: BTreeMap<ObjectId, RelatedName>) -> Self {
        let universe: Vec<ObjectId> = revision
            .objects
            .iter()
            .map(|object| object.id.clone())
            .collect();
        let service = revision
            .context
            .services
            .get::<RelationshipSelectionServiceHandle>();
        let related = RelationshipKind::ALL
            .into_iter()
            .map(|kind| {
                let listed = service
                    .ok_or_else(|| "a session has no relationship-selection service".to_owned())
                    .and_then(|service| {
                        RelationshipEdgesRequest::try_new(universe.clone(), kind.relationship())
                            .and_then(|request| service.edges(&request))
                            .map_err(|error| error.to_string())
                    })
                    .map(|listing| {
                        let mut related = Related::new();
                        for edge in listing.edges() {
                            if edge.relating == edge.related {
                                continue;
                            }
                            related
                                .entry(edge.relating.clone())
                                .or_default()
                                .insert(edge.related.clone());
                            related
                                .entry(edge.related.clone())
                                .or_default()
                                .insert(edge.relating.clone());
                        }
                        related
                    });
                (kind, listed)
            })
            .collect();
        Self { related, names }
    }

    fn sorted(&self, kind: RelationshipKind, object: &ObjectId) -> Result<Sorted, String> {
        let related = match self.related.get(&kind) {
            Some(Ok(related)) => related.get(object),
            Some(Err(reason)) => return Err(reason.clone()),
            None => None,
        };
        let (mut same, mut unmatched, mut undecided) = (BTreeSet::new(), Vec::new(), Vec::new());
        for target in related.into_iter().flatten() {
            match self.names.get(target) {
                Some(RelatedName::Same(name)) => {
                    same.insert(name.clone());
                }
                Some(RelatedName::Unmatched(name)) => unmatched.push(name.clone()),
                None => undecided.push(target.to_string()),
            }
        }
        Ok((same, unmatched, undecided))
    }
}

/// Both sides' related objects per relationship kind.
pub(super) struct KindRelations {
    pub(super) base: KindSide,
    pub(super) revised: KindSide,
}

struct Pair<'r, 'a> {
    base: &'r Revision<'a>,
    revised: &'r Revision<'a>,
    request: &'r ComparisonRequest,
    names: &'r TargetNames<'a>,
    kinds: Option<&'r KindRelations>,
    outcome: Outcome,
    /// Whether the two bodies are shown to be one ([`Pair::same_body`]),
    /// once asked.
    one_body: Option<bool>,
}

impl Pair<'_, '_> {
    fn unresolved(&mut self, facet: Facet, subject: impl Into<String>, reason: impl Into<String>) {
        self.outcome.unresolved(facet, subject, reason);
    }

    fn differ(&mut self, difference: Difference) {
        self.outcome.differences.push(difference);
    }

    fn classifications(&mut self, base: &Object, revised: &Object) {
        let (base_basis, revised_basis) = (
            ClassificationBasis::of(self.base),
            ClassificationBasis::of(self.revised),
        );
        if matches!(base_basis, ClassificationBasis::Service(_))
            != matches!(revised_basis, ClassificationBasis::Service(_))
        {
            // One side resolves inherited chains, the other lists what the
            // object carries: every difference would be an artefact.
            self.unresolved(
                Facet::Classifications,
                "",
                "the sessions state classifications through different services",
            );
            return;
        }
        match (
            base_basis.statements(base),
            revised_basis.statements(revised),
        ) {
            (Ok(before), Ok(after)) if before != after => {
                self.differ(Difference::Classifications {
                    removed: before.difference(&after).cloned().collect(),
                    added: after.difference(&before).cloned().collect(),
                });
            }
            (Ok(_), Ok(_)) => {}
            (Err(reason), _) | (_, Err(reason)) => {
                self.unresolved(Facet::Classifications, "", reason);
            }
        }
    }

    /// Whether `key` is compared some other way: named, or in a set compared
    /// whole through enumeration.
    fn compared_otherwise(&self, key: &ComparedProperty) -> bool {
        self.request.properties.contains(key)
            || key.property_set.as_ref().is_some_and(|set| {
                self.request.all_property_sets || self.request.property_sets.contains(set)
            })
    }

    /// Compares one property's values, `old` in the base and `new` in the
    /// revised model, `None` where it is absent.
    ///
    /// Values stated or measured exactly differ or do not, those measured
    /// from geometry within the rounding of their coordinates (#369). One
    /// known only within bounds has changed only where the bounds lie apart
    /// (#554). Else it may have moved within them, however alike they read,
    /// and is not compared.
    ///
    /// Within the request's tolerance for measured values
    /// ([`ComparisonRequest::with_measured_tolerance`]) nothing has changed:
    /// a value of the body alone where the body is shown to be the same, and
    /// a length between two surfaces within twice the tolerance.
    fn property(
        &mut self,
        property: &ComparedProperty,
        (old, new): (Option<&PropertyValue>, Option<&PropertyValue>),
        (base, revised): (&Object, &Object),
    ) {
        let geometry = from_geometry(property.property_set(), property.name());
        let same = same([old, new], same_optional(old, new), geometry);
        if same == Some(true) {
            return;
        }
        if geometry
            && let (Some(old), Some(new)) = (old, new)
            && self.within_tolerance(property.name(), [old, new], same, (base, revised))
        {
            return;
        }
        match same {
            Some(_) => self.differ(Difference::Property {
                property: property.clone(),
                base: old.cloned(),
                revised: new.cloned(),
            }),
            None => self.unresolved(
                Facet::Property,
                property.to_string(),
                message!(
                    "it is {base} in the base and {revised} in the revised model, which may or \
                     may not be one value",
                    base = display(old),
                    revised = display(new)
                ),
            ),
        }
    }

    /// Whether two values of the measure `name`, `same` by themselves or
    /// not, are one within the request's tolerance for measured values.
    fn within_tolerance(
        &mut self,
        name: &str,
        [old, new]: [&PropertyValue; 2],
        same: Option<bool>,
        (base, revised): (&Object, &Object),
    ) -> bool {
        let tolerance = self.request.measured_length;
        let (Some((a, b, held)), Some((c, d, dimension))) =
            (number_bounds(old), number_bounds(new))
        else {
            return false;
        };
        if held != dimension {
            return false;
        }
        if of_body_alone(name) {
            // Without a tolerance, bounds lying apart are of two bodies.
            return (same.is_none() || tolerance > 0.0) && self.same_body(base, revised);
        }
        tolerance > 0.0
            && held == Some(QuantityDimension::Length)
            && between_surfaces(name)
            && numbers(
                Order::Equal,
                (a, b),
                (c, d),
                &Tolerance::new(2.0 * tolerance, 0.0, None),
            ) == Ok(true)
    }

    /// Whether the two bodies are shown to be one: their certified surface
    /// distance is within the request's tolerance for measured values, at
    /// least the rounding of placed coordinates. Two tessellations without
    /// exact boundaries show nothing, however alike.
    fn same_body(&mut self, base: &Object, revised: &Object) -> bool {
        if let Some(known) = self.one_body {
            return known;
        }
        let tolerance = self.request.measured_length.max(SURFACE_ROUNDING);
        let services = (
            self.base.context.services.get::<ProximityServiceHandle>(),
            self.revised
                .context
                .services
                .get::<ProximityServiceHandle>(),
        );
        let shown = if let (Some(before), Some(after)) = services {
            after
                .body_surface(&revised.id)
                .and_then(|surface| {
                    SurfaceDistanceRequest::try_new(
                        base.id.clone(),
                        Arc::new(surface),
                        mesh_accuracy(tolerance),
                    )
                })
                .and_then(|request| before.measure_surface_distance(&request))
                .is_ok_and(|measured| {
                    let upper = measured.distance().upper_metres();
                    longer((upper, upper), tolerance) == Some(false)
                })
        } else {
            false
        };
        self.one_body = Some(shown);
        shown
    }

    fn carried_properties(&mut self, base: &Object, revised: &Object) {
        let collect = |object: &Object| {
            let mut values: BTreeMap<ComparedProperty, Vec<PropertyValue>> = BTreeMap::new();
            for property in &object.properties {
                values
                    .entry(ComparedProperty {
                        property_set: Some(property.property_set.clone()),
                        name: property.name.clone(),
                    })
                    .or_default()
                    .push(property.value.clone());
            }
            values
        };
        let (before, after) = (collect(base), collect(revised));
        let keys: BTreeSet<&ComparedProperty> = before.keys().chain(after.keys()).collect();
        for key in keys {
            if self.compared_otherwise(key) {
                continue;
            }
            let (Ok(old), Ok(new)) = (single(before.get(key)), single(after.get(key))) else {
                self.unresolved(Facet::Property, key.to_string(), "stated more than once");
                continue;
            };
            self.property(key, (old, new), (base, revised));
        }
    }

    fn requested_properties(&mut self, base: &Object, revised: &Object) {
        let resolvers = (
            self.base
                .context
                .services
                .get::<PropertyResolutionServiceHandle>(),
            self.revised
                .context
                .services
                .get::<PropertyResolutionServiceHandle>(),
        );
        let request = self.request;
        for property in &request.properties {
            if resolvers.0.is_none() || resolvers.1.is_none() {
                self.unresolved(
                    Facet::Property,
                    property.to_string(),
                    "a session has no property resolver",
                );
                continue;
            }
            let named = PropertyRef {
                set: property.property_set(),
                name: property.name(),
            };
            let value = |revision: &Revision<'_>, object: &Object| {
                resolve(&revision.context, object, named)
                    .map(|resolved| resolved.value().cloned())
                    .map_err(|(_, message)| message)
            };
            match (value(self.base, base), value(self.revised, revised)) {
                (Ok(old), Ok(new)) => {
                    self.property(property, (old.as_ref(), new.as_ref()), (base, revised));
                }
                (Err(reason), _) | (_, Err(reason)) => {
                    self.unresolved(Facet::Property, property.to_string(), reason);
                }
            }
        }
    }

    /// Properties of whole sets, listed through each revision's enumeration:
    /// every set with `all_property_sets`, otherwise the named ones.
    fn property_sets(&mut self, base: &Object, revised: &Object) {
        let request = self.request;
        let named: Vec<Option<&str>> = if request.all_property_sets {
            vec![None]
        } else {
            request
                .property_sets
                .iter()
                .map(|set| Some(set.as_str()))
                .collect()
        };
        for set in named {
            let subject = set.unwrap_or("*");
            let spec = set.map_or(NameSpec::Any, NameSpec::Exact);
            let listed = |revision: &Revision<'_>, object: &Object| {
                enumerate(&revision.context, object, spec, NameSpec::Any)
                    .map(|enumeration| enumeration.properties().to_vec())
                    .map_err(|(_, message)| message)
            };
            let (before, after) = match (listed(self.base, base), listed(self.revised, revised)) {
                (Ok(before), Ok(after)) => (before, after),
                (Err(reason), _) | (_, Err(reason)) => {
                    self.unresolved(Facet::Property, subject, reason);
                    continue;
                }
            };
            self.compare_listed((&before, &after), (base, revised));
        }
    }

    /// Compares two listings property by property.
    fn compare_listed(
        &mut self,
        (before, after): (&[Property], &[Property]),
        (base, revised): (&Object, &Object),
    ) {
        let collect = |listed: &[Property]| {
            let mut values: BTreeMap<ComparedProperty, Vec<PropertyValue>> = BTreeMap::new();
            for property in listed {
                values
                    .entry(ComparedProperty {
                        property_set: Some(property.property_set.clone()),
                        name: property.name.clone(),
                    })
                    .or_default()
                    .push(property.value.clone());
            }
            values
        };
        let (before, after) = (collect(before), collect(after));
        let sets = |values: &BTreeMap<ComparedProperty, Vec<PropertyValue>>| -> BTreeSet<String> {
            values
                .keys()
                .filter_map(|key| key.property_set.clone())
                .collect()
        };
        let (sets_before, sets_after) = (sets(&before), sets(&after));
        // A set on one side only is one difference, not one per property.
        for set in sets_before.symmetric_difference(&sets_after) {
            self.differ(Difference::PropertySet {
                property_set: set.clone(),
                added: sets_after.contains(set),
            });
        }
        let keys: BTreeSet<&ComparedProperty> = before.keys().chain(after.keys()).collect();
        for key in keys {
            // A property also named is compared through the resolver alone.
            if self.request.properties.contains(key)
                || key
                    .property_set
                    .as_ref()
                    .is_some_and(|set| sets_before.contains(set) != sets_after.contains(set))
            {
                continue;
            }
            let (Ok(old), Ok(new)) = (single(before.get(key)), single(after.get(key))) else {
                self.unresolved(Facet::Property, key.to_string(), "listed more than once");
                continue;
            };
            self.property(key, (old, new), (base, revised));
        }
    }

    fn relationships(&mut self, base: &Object, revised: &Object) {
        let names: BTreeSet<&String> = base
            .relationships
            .keys()
            .chain(revised.relationships.keys())
            .collect();
        for name in names {
            let targets = |named: &BTreeMap<&ObjectId, String>,
                           object: &Object|
             -> Option<BTreeSet<String>> {
                object
                    .relationships
                    .get(name)
                    .into_iter()
                    .flatten()
                    .map(|target| named.get(target).cloned())
                    .collect()
            };
            match (
                targets(&self.names.base, base),
                targets(&self.names.revised, revised),
            ) {
                (Some(before), Some(after)) => {
                    if before != after {
                        self.differ(Difference::Relationship {
                            name: name.clone(),
                            removed: before.difference(&after).cloned().collect(),
                            added: after.difference(&before).cloned().collect(),
                        });
                    }
                }
                _ => self.unresolved(
                    Facet::Relationship,
                    name.clone(),
                    "a target has no unique identity in the scheme",
                ),
            }
        }
    }

    /// Related objects per relationship kind, mapped through the matching.
    ///
    /// Matched related objects are compared by their pair's identity, so a
    /// difference among them is a change. A related object matched with
    /// nothing (added or removed itself) is listed as unmatched, and one
    /// whose match is undecided as undecided: neither is a change of the
    /// relationship, and both leave the kind not compared beyond the
    /// matched objects.
    fn relationship_kinds(&mut self, base: &Object, revised: &Object) {
        let Some(kinds) = self.kinds else {
            return;
        };
        for kind in RelationshipKind::ALL {
            let (before, after) = match (
                kinds.base.sorted(kind, &base.id),
                kinds.revised.sorted(kind, &revised.id),
            ) {
                (Ok(before), Ok(after)) => (before, after),
                (Err(reason), _) | (_, Err(reason)) => {
                    self.unresolved(Facet::Relationship, kind.name(), reason);
                    continue;
                }
            };
            let ((before, base_unmatched, base_undecided), (after, unmatched, undecided)) =
                (before, after);
            if before != after {
                self.differ(Difference::Relationship {
                    name: kind.name().to_owned(),
                    removed: before.difference(&after).cloned().collect(),
                    added: after.difference(&before).cloned().collect(),
                });
            }
            let mut gaps = Vec::new();
            for (what, base_list, revised_list) in [
                ("unmatched", &base_unmatched, &unmatched),
                ("undecided", &base_undecided, &undecided),
            ] {
                let mut sides = Vec::new();
                if !base_list.is_empty() {
                    sides.push(message!(
                        "base {base_list}",
                        base_list = base_list.listed(", ")
                    ));
                }
                if !revised_list.is_empty() {
                    sides.push(message!(
                        "revised {revised_list}",
                        revised_list = revised_list.listed(", ")
                    ));
                }
                if !sides.is_empty() {
                    gaps.push(message!(
                        "{what} related objects ({sides})",
                        what,
                        sides = sides.listed("; ")
                    ));
                }
            }
            if !gaps.is_empty() {
                self.unresolved(
                    Facet::Relationship,
                    kind.name(),
                    message!(
                        "{gaps}; compared through matched objects only",
                        gaps = gaps.listed(", ")
                    ),
                );
            }
        }
    }

    /// Placement frames: origin distance and axis rotation, both exact.
    fn placement(&mut self, base: &Object, revised: &Object, tolerance: ComparisonTolerance) {
        let (Some(base_frames), Some(revised_frames)) = (
            self.base.context.services.get::<ObjectFrameServiceHandle>(),
            self.revised
                .context
                .services
                .get::<ObjectFrameServiceHandle>(),
        ) else {
            self.unresolved(
                Facet::Placement,
                "",
                "a session has no object-frame service",
            );
            return;
        };
        match (
            base_frames.object_frame(&base.id),
            revised_frames.object_frame(&revised.id),
        ) {
            (Err(ObjectFrameError::NotPlaced(_)), Err(ObjectFrameError::NotPlaced(_))) => {}
            (Ok(_), Err(ObjectFrameError::NotPlaced(_))) => {
                self.outcome
                    .stated(Facet::Placement, "placement", "placed", "not placed");
            }
            (Err(ObjectFrameError::NotPlaced(_)), Ok(_)) => {
                self.outcome
                    .stated(Facet::Placement, "placement", "not placed", "placed");
            }
            (Ok(before), Ok(after)) => {
                let (before, after) = (before.frame(), after.frame());
                let axes = |frame: &axioval_engine::MetricFrame| {
                    [frame.right(), frame.forward(), frame.up()]
                };
                self.outcome.exact(
                    Measure::Origin,
                    distance(
                        before.origin().coordinates_metres(),
                        after.origin().coordinates_metres(),
                    ),
                    tolerance.length_metres,
                );
                self.outcome.exact(
                    Measure::Orientation,
                    rotation(axes(before), axes(after)),
                    tolerance.angle_radians,
                );
                self.mirroring(base, revised);
            }
            (Err(error), _) | (_, Err(error)) => {
                self.unresolved(Facet::Placement, "", error.to_string());
            }
        }
    }

    /// Mirrored against rotated: the sign of the determinant of the
    /// transform placing each body, as the body facts state it. A frame is
    /// right-handed by contract, so a mirroring is the body's, never the
    /// frame's; a rotation cannot turn one into the other.
    fn mirroring(&mut self, base: &Object, revised: &Object) {
        let word = |mirrored: bool| if mirrored { "mirrored" } else { "not mirrored" };
        match (mirrored(self.base, base), mirrored(self.revised, revised)) {
            (Ok(before), Ok(after)) if before != after => {
                self.outcome
                    .stated(Facet::Placement, "mirroring", word(before), word(after));
            }
            (Ok(_), Ok(_)) => {}
            (Err(reason), _) | (_, Err(reason)) => {
                self.unresolved(Facet::Placement, "mirroring", reason);
            }
        }
    }

    /// The geometry facet in the request's mode.
    fn geometry(&mut self, base: &Object, revised: &Object, tolerance: ComparisonTolerance) {
        let (Some(base_bodies), Some(revised_bodies)) = (
            self.base.context.services.get::<ProximityServiceHandle>(),
            self.revised
                .context
                .services
                .get::<ProximityServiceHandle>(),
        ) else {
            self.unresolved(Facet::Geometry, "", "a session has no geometry service");
            return;
        };
        match self.request.geometry_mode {
            GeometryMode::Bounds => {
                self.bounds(base, revised, (base_bodies, revised_bodies), tolerance);
            }
            GeometryMode::Mesh => {
                self.mesh(base, revised, (base_bodies, revised_bodies), tolerance);
            }
        }
    }

    /// The certified two-sided Hausdorff distance between the two surfaces,
    /// in world coordinates: the revised body's surface, handed out by its
    /// session, measured against the base body by the base session's
    /// service. Where both bodies have an exact boundary the service
    /// measures between the boundaries ([`Measure::Boundary`]), whatever the
    /// meshes' fidelity; otherwise only exact meshes are measured
    /// ([`Measure::Mesh`]), and a tessellation leaves the facet unresolved,
    /// never unchanged.
    fn mesh(
        &mut self,
        base: &Object,
        revised: &Object,
        (base_bodies, revised_bodies): (&ProximityServiceHandle, &ProximityServiceHandle),
        tolerance: ComparisonTolerance,
    ) {
        let facet = Facet::Geometry;
        match (
            base_bodies.body_surface(&base.id),
            revised_bodies.body_surface(&revised.id),
        ) {
            (Err(ProximityError::NoBody), Err(ProximityError::NoBody)) => {}
            (Ok(_), Err(ProximityError::NoBody)) => {
                self.outcome.stated(facet, "body", "present", "none");
            }
            (Err(ProximityError::NoBody), Ok(_)) => {
                self.outcome.stated(facet, "body", "none", "present");
            }
            (Ok(before), Ok(after)) => {
                let boundaries =
                    before.exact_boundary().is_some() && after.exact_boundary().is_some();
                for (side, exact) in [
                    (Side::Base, before.fidelity().is_exact()),
                    (Side::Revised, after.fidelity().is_exact()),
                ] {
                    if !exact && !boundaries {
                        self.unresolved(
                            facet,
                            "mesh",
                            message!("the {side} body is a tessellation without an exact boundary on both sides, so its surface distance cannot be certified", side = side.name()),
                        );
                        return;
                    }
                }
                let length = tolerance.length_metres;
                let measured = SurfaceDistanceRequest::try_new(
                    base.id.clone(),
                    Arc::new(after),
                    mesh_accuracy(length),
                )
                .and_then(|request| base_bodies.measure_surface_distance(&request));
                match measured {
                    Ok(measured) => self.surface_distance(&measured, length),
                    Err(error) => self.unresolved(facet, "mesh", error.to_string()),
                }
            }
            (Err(error), _) | (_, Err(error)) => {
                self.unresolved(facet, "", error.to_string());
            }
        }
    }

    /// Judges a certified surface distance against the tolerance, as the
    /// measure its basis names.
    ///
    /// A distance between exact boundaries may come back wider than asked
    /// where the kernel's refinement ran out (an unmatched pair closes only
    /// at first order). It is sound however wide, so it is judged like every
    /// measure: decided when it lies wholly on one side of the tolerance,
    /// undetermined when it straddles it, never decided by its width.
    fn surface_distance(&mut self, measured: &SurfaceDistanceEvidence, length: f64) {
        let distance = measured.distance();
        let (lower, upper) = (distance.lower_metres(), distance.upper_metres());
        let measure = match measured.basis() {
            SurfaceBasis::Mesh => Measure::Mesh,
            SurfaceBasis::ExactBoundary => Measure::Boundary,
        };
        let (direction, directed) = measured.witness();
        let witness = Witness {
            side: match direction {
                SurfaceDirection::FromSubject => Side::Base,
                SurfaceDirection::FromCounterpart => Side::Revised,
            },
            from: directed.from(),
            to: directed.to(),
        };
        self.outcome
            .witnessed(measure, (lower, upper), length, Some(witness));
    }

    /// Measured bounds: the largest shift of any bound, widened by both
    /// tessellations' chord deviations.
    fn bounds(
        &mut self,
        base: &Object,
        revised: &Object,
        (base_bodies, revised_bodies): (&ProximityServiceHandle, &ProximityServiceHandle),
        tolerance: ComparisonTolerance,
    ) {
        match (
            base_bodies.bounds(&base.id),
            revised_bodies.bounds(&revised.id),
        ) {
            (Err(ProximityError::NoBody), Err(ProximityError::NoBody)) => {}
            (Ok(_), Err(ProximityError::NoBody)) => {
                self.outcome
                    .stated(Facet::Geometry, "body", "present", "none");
            }
            (Err(ProximityError::NoBody), Ok(_)) => {
                self.outcome
                    .stated(Facet::Geometry, "body", "none", "present");
            }
            (Ok(before), Ok(after)) => {
                let shift = bounds_shift(&before.bounds(), &after.bounds());
                // Each true bound lies within its body's chord deviation of
                // the measured one, so the true shift lies within their sum.
                let widening =
                    before.fidelity().deviation_metres() + after.fidelity().deviation_metres();
                self.outcome.measured(
                    Measure::Bounds,
                    (shift - widening).max(0.0),
                    shift + widening,
                    tolerance.length_metres,
                );
            }
            (Err(error), _) | (_, Err(error)) => {
                self.unresolved(Facet::Geometry, "", error.to_string());
            }
        }
    }
}

/// Whether the transform placing `object`'s body mirrors it
/// (`axioval:body.Mirrored`); an object without body facts has no body to
/// mirror.
fn mirrored(revision: &Revision<'_>, object: &Object) -> Result<bool, String> {
    let mut facts = BodyFacts::of(&revision.context, object).map_err(|(_, message)| message)?;
    match facts.value("Mirrored").map_err(|(_, message)| message)? {
        None => Ok(false),
        Some(PropertyValue::Boolean(mirrored)) => Ok(mirrored),
        Some(other) => Err(message!(
            "`axioval:body.Mirrored` is {other}, not a boolean",
            other = display(Some(&other))
        )),
    }
}

/// How tight a surface distance is asked for: a tenth of the tolerance, so
/// an interval rarely straddles it, and no tighter than rounding allows.
fn mesh_accuracy(tolerance_metres: f64) -> f64 {
    (tolerance_metres / 10.0).max(1e-9)
}

/// The largest shift of any face of two axis-aligned bounds.
pub(super) fn bounds_shift(a: &axioval_engine::Bounds3, b: &axioval_engine::Bounds3) -> f64 {
    (0..3)
        .flat_map(|axis| {
            [
                (a.min()[axis] - b.min()[axis]).abs(),
                (a.max()[axis] - b.max()[axis]).abs(),
            ]
        })
        .fold(0.0_f64, f64::max)
}

pub(crate) fn distance(a: [f64; 3], b: [f64; 3]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

/// The rotation angle between two orthonormal axis triples.
///
/// For a rotation by θ, the Frobenius norm of the difference of the two
/// rotation matrices is `2·√2·sin(θ/2)`; unlike the trace formula this stays
/// accurate for the small angles a tolerance is about.
pub(crate) fn rotation(a: [MetricDirection; 3], b: [MetricDirection; 3]) -> f64 {
    let squared: f64 = a
        .iter()
        .zip(&b)
        .map(|(x, y)| {
            let (x, y) = (x.components(), y.components());
            (x[0] - y[0]).powi(2) + (x[1] - y[1]).powi(2) + (x[2] - y[2]).powi(2)
        })
        .sum();
    2.0 * (squared.sqrt() / (2.0 * std::f64::consts::SQRT_2))
        .min(1.0)
        .asin()
}

/// The angle between two unit plan directions.
pub(crate) fn plan_angle(a: [f64; 2], b: [f64; 2]) -> f64 {
    let cross = a[0] * b[1] - a[1] * b[0];
    let dot = a[0] * b[0] + a[1] * b[1];
    cross.abs().atan2(dot)
}

fn stated(value: bool) -> &'static str {
    if value { "stated" } else { "not stated" }
}

/// Compares what two paired sources state about themselves: their coordinate
/// systems, when `request` asks.
pub(super) fn sources(
    base: (&Revision<'_>, &SourceId),
    revised: (&Revision<'_>, &SourceId),
    request: &ComparisonRequest,
) -> SourceComparison {
    let mut outcome = Outcome::default();
    if let Some(tolerance) = request.coordinate_systems {
        coordinate_systems(base, revised, tolerance, &mut outcome);
    }
    if request.timestamps {
        timestamps(base, revised, &mut outcome);
    }
    SourceComparison {
        base: base.1.clone(),
        revised: revised.1.clone(),
        differences: outcome.differences,
        unresolved: outcome.unresolved,
        undetermined: outcome.undetermined,
    }
}

/// A header timestamp as the nanoseconds since 1970 it may state: one
/// instant with a UTC offset, or, without one, every instant the local time
/// may be in any zone (offsets run to 14 hours either way).
fn instants(written: &str) -> Option<(i128, i128)> {
    let nanoseconds = |instant: DateTime| {
        let (seconds, nanoseconds) = instant.unix_instant();
        i128::from(seconds) * 1_000_000_000 + i128::from(nanoseconds)
    };
    if let Ok(instant) = written.parse::<DateTime>() {
        let at = nanoseconds(instant);
        return Some((at, at));
    }
    let local = nanoseconds(format!("{written}Z").parse::<DateTime>().ok()?);
    let zones = 14 * 3600 * 1_000_000_000_i128;
    Some((local - zones, local + zones))
}

/// The one timestamp a source states, as written, with its instants.
fn timestamp(
    revision: &Revision<'_>,
    source: &SourceId,
    side: &str,
) -> Result<(String, (i128, i128)), String> {
    let Some(Some(values)) = revision.timestamps.get(source) else {
        return Err(message!("the {side} source's timestamp was not read", side));
    };
    let [written] = values.as_slice() else {
        return Err(if values.is_empty() {
            message!("the {side} source states no timestamp", side)
        } else {
            message!(
                "the {side} source states {values} timestamps",
                side,
                values = values.len()
            )
        });
    };
    let instants = instants(written).ok_or_else(|| {
        message!(
            "the {side} source's timestamp `{written}` is no date-time",
            side,
            written
        )
    })?;
    Ok((written.clone(), instants))
}

/// A revised source written surely before its base source is a
/// difference; one that may have been is unresolved.
fn timestamps(
    base: (&Revision<'_>, &SourceId),
    revised: (&Revision<'_>, &SourceId),
    outcome: &mut Outcome,
) {
    let facet = Facet::Timestamp;
    match (
        timestamp(base.0, base.1, "base"),
        timestamp(revised.0, revised.1, "revised"),
    ) {
        (Ok((before, (base_lower, base_upper))), Ok((after, (revised_lower, revised_upper)))) => {
            if revised_upper < base_lower {
                outcome.differences.push(Difference::OlderTimestamp {
                    base: before,
                    revised: after,
                });
            } else if revised_lower < base_upper {
                outcome.unresolved(
                    facet,
                    "",
                    message!("`{after}` and `{before}` may be in either order: a timestamp without a UTC offset may be in any zone", after, before),
                );
            }
        }
        (Err(reason), _) | (_, Err(reason)) => outcome.unresolved(facet, "", reason),
    }
}

/// Compares the coordinate systems of two sources.
fn coordinate_systems(
    base: (&Revision<'_>, &SourceId),
    revised: (&Revision<'_>, &SourceId),
    tolerance: ComparisonTolerance,
    outcome: &mut Outcome,
) {
    let facet = Facet::CoordinateSystem;
    match (
        base.0
            .context
            .services
            .get::<CoordinateSystemServiceHandle>(),
        revised
            .0
            .context
            .services
            .get::<CoordinateSystemServiceHandle>(),
    ) {
        (Some(before), Some(after)) => {
            match (
                before.coordinate_system(base.1),
                after.coordinate_system(revised.1),
            ) {
                (Ok(before), Ok(after)) => {
                    compare_systems(&before, &after, tolerance, outcome);
                }
                (Err(error), _) | (_, Err(error)) => {
                    outcome.unresolved(facet, "", error.to_string());
                }
            }
        }
        _ => outcome.unresolved(facet, "", "a session has no coordinate-system service"),
    }
}

fn compare_systems(
    before: &SourceCoordinateSystem,
    after: &SourceCoordinateSystem,
    tolerance: ComparisonTolerance,
    outcome: &mut Outcome,
) {
    let facet = Facet::CoordinateSystem;
    let frame_axes = |frame: &CoordinateFrame| frame.axes();
    match (before.world(), after.world()) {
        (Some(a), Some(b)) => {
            outcome.exact(
                Measure::WorldOrigin,
                distance(a.origin_metres(), b.origin_metres()),
                tolerance.length_metres,
            );
            outcome.exact(
                Measure::WorldOrientation,
                rotation(frame_axes(a), frame_axes(b)),
                tolerance.angle_radians,
            );
        }
        (None, None) => {}
        (a, b) => outcome.stated(
            facet,
            "world frame",
            stated(a.is_some()),
            stated(b.is_some()),
        ),
    }
    match (before.true_north(), after.true_north()) {
        (Some(a), Some(b)) => {
            outcome.exact(
                Measure::TrueNorth,
                plan_angle(a, b),
                tolerance.angle_radians,
            );
        }
        (None, None) => {}
        (a, b) => outcome.stated(
            facet,
            "true north",
            stated(a.is_some()),
            stated(b.is_some()),
        ),
    }
    match (before.map(), after.map()) {
        (Some(a), Some(b)) => {
            let name = |map: &axioval_engine::MapConversion| {
                map.target().unwrap_or("(unnamed)").to_owned()
            };
            if a.target() != b.target() {
                outcome.stated(facet, "map target", &name(a), &name(b));
            }
            match (a.offset_metres(), b.offset_metres()) {
                (Some(x), Some(y)) => {
                    outcome.exact(Measure::MapOffset, distance(x, y), tolerance.length_metres);
                }
                // Equal statements in one unit are equal whatever the unit.
                #[allow(clippy::float_cmp)] // Identical statements, not measurements.
                _ if a.offset() == b.offset()
                    && a.metres_per_map_unit() == b.metres_per_map_unit() => {}
                _ => outcome.unresolved(
                    facet,
                    "map offset",
                    "the map unit is not stated exactly, so the offsets cannot be measured in metres",
                ),
            }
            outcome.exact(
                Measure::MapRotation,
                plan_angle(a.x_axis(), b.x_axis()),
                tolerance.angle_radians,
            );
            outcome.exact(Measure::MapScale, (a.scale() - b.scale()).abs(), 0.0);
        }
        (None, None) => {}
        (a, b) => outcome.stated(
            facet,
            "map conversion",
            stated(a.is_some()),
            stated(b.is_some()),
        ),
    }
}

fn single(values: Option<&Vec<PropertyValue>>) -> Result<Option<&PropertyValue>, ()> {
    match values.map(Vec::as_slice) {
        None | Some([]) => Ok(None),
        Some([value]) => Ok(Some(value)),
        Some(_) => Err(()),
    }
}

/// Whether the measured value `name` is one of the object's body alone, so
/// one body has one such value.
fn of_body_alone(name: &str) -> bool {
    [
        MEASURED_EXTENT_X,
        MEASURED_EXTENT_Y,
        MEASURED_EXTENT_Z,
        MEASURED_BOTTOM,
        MEASURED_TOP,
        MEASURED_AREA,
        MEASURED_VOLUME,
    ]
    .iter()
    .any(|known| known.eq_ignore_ascii_case(name))
}

/// Whether the measured value `name` is a length between two surfaces, or
/// from one to a level or line: a distance, a gap, a clearance. Each surface
/// may move by the tolerance, so the length by twice that.
fn between_surfaces(name: &str) -> bool {
    let name = name.split(';').next().unwrap_or(name);
    BETWEEN_SURFACES
        .iter()
        .any(|known| known.eq_ignore_ascii_case(name))
}

const BETWEEN_SURFACES: [&str; 20] = [
    "above_terrain",
    "bottom_above_level",
    "centre_line_distance",
    "clear_height",
    "clear_width",
    "clearance_below",
    "contact_gap",
    "cover",
    "distance",
    "distance_to_feature",
    "headroom",
    "height_above_surface",
    "landing_clear_width",
    "shelf_clear_height",
    "sill_height",
    "space_height",
    "stack_distance",
    "threshold_step",
    "well_gap",
    "zone_distance",
];

/// Value equality in which a value equals itself, NaN included, and the two
/// zeros are equal: a comparison must not report a property as changed
/// against its own unchanged value.
fn same_value(a: &PropertyValue, b: &PropertyValue) -> bool {
    #[allow(clippy::float_cmp)] // Exact equality is the question asked.
    let same = |x: f64, y: f64| x == y || (x.is_nan() && y.is_nan());
    match (a, b) {
        (PropertyValue::Decimal(x), PropertyValue::Decimal(y)) => same(*x, *y),
        (
            PropertyValue::Quantity {
                value: x,
                dimension: dx,
            },
            PropertyValue::Quantity {
                value: y,
                dimension: dy,
            },
        ) => dx == dy && same(*x, *y),
        _ => a == b,
    }
}

fn same_optional(a: Option<&PropertyValue>, b: Option<&PropertyValue>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => same_value(a, b),
        _ => false,
    }
}

/// Compares one matched pair on every requested facet.
pub(super) fn matched<'a>(
    (base, revised): (&Revision<'a>, &Revision<'a>),
    request: &ComparisonRequest,
    (names, kinds): (&TargetNames<'a>, Option<&KindRelations>),
    old: &Object,
    new: &Object,
) -> ObjectChange {
    let mut pair = Pair {
        base,
        revised,
        request,
        names,
        kinds,
        outcome: Outcome::default(),
        one_body: None,
    };
    if old.kind != new.kind {
        pair.differ(Difference::Kind {
            base: old.kind.clone(),
            revised: new.kind.clone(),
        });
    }
    pair.classifications(old, new);
    pair.carried_properties(old, new);
    pair.requested_properties(old, new);
    if request.all_property_sets || !request.property_sets.is_empty() {
        pair.property_sets(old, new);
    }
    pair.relationships(old, new);
    pair.relationship_kinds(old, new);
    if let Some(tolerance) = request.placement {
        pair.placement(old, new, tolerance);
    }
    if let Some(tolerance) = request.geometry {
        pair.geometry(old, new, tolerance);
    }
    ObjectChange::Matched {
        base: old.id.clone(),
        revised: new.id.clone(),
        differences: pair.outcome.differences,
        unresolved: pair.outcome.unresolved,
        undetermined: pair.outcome.undetermined,
    }
}

#[cfg(test)]
mod tests {
    use axioval_ir::QuantityDimension;
    use axioval_ir::measured::{MEASURED_VALUES, MeasuredExactness};

    use super::BETWEEN_SURFACES;

    #[test]
    fn every_length_between_surfaces_is_a_measured_length() {
        for name in BETWEEN_SURFACES {
            let known = MEASURED_VALUES.iter().find(|value| value.name == name);
            let known = known.unwrap_or_else(|| panic!("`{name}` is no measured value"));
            assert_eq!(known.dimension, Some(QuantityDimension::Length), "{name}");
            assert_eq!(known.exactness, MeasuredExactness::Measured, "{name}");
        }
    }
}
