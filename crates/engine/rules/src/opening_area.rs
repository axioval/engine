//! `opening-area`: a wall's stated gross side area less its net side area
//! equals the area of the openings it hosts.

use std::sync::LazyLock;

use axioval_engine::template::Template;
use axioval_engine::{
    CapabilityEvaluation, CompiledRule, NotEvaluatedReason, ParameterDescriptor, ParameterType,
    RelationshipKind, RuleCapability, RuleContext,
};
use axioval_ir::contract::Selector;
use axioval_ir::{Evidence, Object, ObjectId, QuantityDimension};

use crate::counts::Population;
use crate::opening_zone::face::{
    FLUSH, Face, FaceAxes, ROUNDING, Solid, Span, Vector, read_face, separation,
};
use crate::support::{Parameters, Traversal, Unavailable, invalid};

#[cfg(feature = "parity-reference")]
pub(crate) mod reference;
mod template;

/// Requires the openings each selected host holds to account for the
/// difference between its stated gross and net side areas: the sum of their
/// areas in its face must equal `gross_area` less `net_area` within
/// `area_tolerance`.
///
/// The openings are what `opening_path` reaches from the host among the
/// `opening_selector` objects (with IFC, `IfcRelVoidsElement` forward). The
/// host and each opening are read from the reserved body set as
/// `opening-zone` reads them, in the face `length_axis` and `height_axis`
/// span. A side area is measured on the host's middle plane, so an opening
/// counts with the exact area of its section when it crosses that plane
/// and not at all when it stops short of it (a recess). An opening's area is
/// known only when it is one straight extrusion through the host of a
/// rectangle, rounded rectangle, circle, ellipse or free polygon (its voids
/// subtracted) lying in the face, wholly within the host's face and clear
/// of the other openings. A host of a free outline must hold the opening
/// inside that outline, not only inside the box around it. A host of several
/// straight extrusions (the layers of a wall with no body of its own, or a
/// body's several items) is one plate where they hold the opening's whole
/// section at every depth, its middle plane halfway through them all; the
/// opening counts once, not once a layer. An opening
/// whose area in the face is below `minimum_opening_area` is left out, as
/// quantity rules leave small openings out of the net area.
///
/// A host stating neither area is not checked. One stating only one, an
/// opening whose area cannot be placed, or an opening whose selection is
/// undecided leaves the host not evaluated.
///
/// It runs as a template ([`axioval_engine::template`]): the truth that a
/// host stating either area has openings (`opening_area`) taking the
/// difference of the two, within the tolerance, judged by the truth judge.
pub struct OpeningArea;

static TEMPLATE: LazyLock<Template> = LazyLock::new(template::template);

/// The plans of the rules bound to it, kept across runs.
static PLANS: crate::templates::Plans = crate::templates::Plans::new();

impl RuleCapability for OpeningArea {
    /// Nothing (#448): the areas are read from the source's body set, never
    /// from a mesh.
    fn geometry_reach(
        &self,
        _rule: &axioval_engine::CompiledRule,
    ) -> axioval_engine::GeometryReach {
        axioval_engine::GeometryReach::None
    }

    fn id(&self) -> &'static str {
        template::ID
    }

    fn parameters(&self) -> Vec<ParameterDescriptor> {
        TEMPLATE.parameters.clone()
    }

    fn evaluate(&self, context: &RuleContext<'_>, rule: &CompiledRule) -> CapabilityEvaluation {
        crate::templates::run((&TEMPLATE, &PLANS), context, rule)
    }

    fn template(&self) -> Option<&Template> {
        Some(&TEMPLATE)
    }
}

/// The openings of a host and the face they are placed in: what
/// `opening-area` and `empty-host` share.
pub(crate) struct Openings<'a> {
    path: Traversal,
    /// The openings' selector, which the replaced implementations read;
    /// the measured values take it as an argument instead.
    #[cfg(feature = "parity-reference")]
    pub(crate) selector: &'a Selector,
    pub(crate) axes: FaceAxes,
    minimum_area: Option<f64>,
    marker: std::marker::PhantomData<&'a Selector>,
}

impl<'a> Openings<'a> {
    pub(crate) fn parse(parameters: &Parameters<'a>) -> Result<Self, Unavailable> {
        let path = parameters
            .strings("opening_path")?
            .ok_or_else(|| invalid("parameter `opening_path` is required"))?;
        let path = Traversal::path(path)?;
        let selector = parameters
            .selector("opening_selector")?
            .unwrap_or(&Selector::All);
        #[cfg(not(feature = "parity-reference"))]
        let _ = selector;
        Ok(Self {
            path,
            #[cfg(feature = "parity-reference")]
            selector,
            axes: FaceAxes::parse(
                parameters.required_string("length_axis")?,
                parameters.required_string("height_axis")?,
            )?,
            minimum_area: minimum_area(parameters)?,
            marker: std::marker::PhantomData,
        })
    }

    /// Whether `area` is below the minimum an opening counts from.
    fn below(&self, area: f64) -> bool {
        self.minimum_area
            .is_some_and(|minimum| crate::limits::less_area(area, minimum))
    }

    /// Whether an opening is smaller than the minimum even over the whole
    /// box it spans in the face.
    fn small(&self, host: &Face, solid: &Solid) -> bool {
        let span = |axis| {
            let extent = solid.extent(host.origin(), host.axis(axis).0).outer;
            extent.1 - extent.0
        };
        self.below(span(self.axes.length) * span(self.axes.height))
    }

    /// The path from a host to its openings.
    pub(crate) fn path(&self) -> &Traversal {
        &self.path
    }

    pub(crate) fn parameters() -> Vec<ParameterDescriptor> {
        vec![
            ParameterDescriptor::required("opening_path", ParameterType::StringList),
            ParameterDescriptor::optional("opening_selector", ParameterType::Selector),
            ParameterDescriptor::required("length_axis", ParameterType::String),
            ParameterDescriptor::required("height_axis", ParameterType::String),
            ParameterDescriptor::optional("minimum_opening_area", ParameterType::Quantity),
        ]
    }
}

/// Reads `minimum_opening_area`, a non-negative area.
pub(crate) fn minimum_area(parameters: &Parameters<'_>) -> Result<Option<f64>, Unavailable> {
    match parameters.quantity("minimum_opening_area")? {
        None => Ok(None),
        Some((value, QuantityDimension::Area)) if value >= 0.0 => Ok(Some(value)),
        Some(_) => Err(invalid("`minimum_opening_area` is not a non-negative area")),
    }
}

/// The objects that may be openings: those surely picked and those the
/// selection cannot decide, borrowed.
#[derive(Clone, Copy)]
pub(crate) struct Picks<'a> {
    pub(crate) matched: &'a std::collections::BTreeSet<ObjectId>,
    pub(crate) undecided: &'a std::collections::BTreeSet<ObjectId>,
}

impl<'a> Picks<'a> {
    /// The objects `population` may pick.
    pub(crate) fn of(population: &'a Population) -> Self {
        Self {
            matched: &population.matched,
            undecided: &population.undecided,
        }
    }

    /// The objects a bound selection may pick.
    pub(crate) fn selected(selection: &'a axioval_ir::measured::MeasuredSelection) -> Self {
        Self {
            matched: &selection.matched,
            undecided: &selection.undecided,
        }
    }

    /// Whether `id` may be picked.
    pub(crate) fn contains(&self, id: &ObjectId) -> bool {
        self.matched.contains(id) || self.undecided.contains(id)
    }
}

/// The area a host's openings take from its middle plane.
pub(crate) struct Voided {
    /// The summed area of the counted openings.
    pub(crate) sum: f64,
    /// Every opening reached, small ones included.
    pub(crate) reached: Vec<ObjectId>,
    /// The openings taking area from the middle plane.
    pub(crate) counted: Vec<ObjectId>,
    /// The host's face, which the replaced `empty-host` measured from;
    /// `middle_face_area` measures it for the template.
    #[cfg(feature = "parity-reference")]
    pub(crate) face: Face,
}

/// Places and sums the openings of `host`, leaving out those below the
/// minimum area; an error when an opening cannot be placed, its selection
/// is undecided, or two may overlap.
pub(crate) fn voided(
    context: &RuleContext<'_>,
    openings: &Openings<'_>,
    population: Picks<'_>,
    host: &Object,
    evidence: &mut Vec<Evidence>,
) -> Result<Voided, Unavailable> {
    let universe: Vec<&Object> = context
        .project
        .objects()
        .filter(|object| population.contains(&object.id))
        .collect();
    let (reached, cited) = openings.path.related(context, &host.id, &universe)?;
    evidence.extend(cited);
    if let Some(undecided) = reached.iter().find(|id| !population.matched.contains(*id)) {
        return Err((
            NotEvaluatedReason::IncompleteEvidence,
            message!(
                "whether {undecided} is one of its openings is undecided",
                undecided
            ),
        ));
    }
    let face = read_face(context, &host.id, openings.axes)?;
    evidence.extend(face.evidence().iter().cloned());
    let mut placed: Vec<(ObjectId, [Span; 2])> = Vec::new();
    let mut sum = 0.0;
    for id in &reached {
        let object = context
            .project
            .object(id)
            .ok_or_else(|| invalid(message!("opening {id} is not in the project", id)))?;
        let Some((area, rectangle)) = opening_area(context, openings, &face, object, evidence)
            .map_err(|(reason, message)| {
                (reason, message!("opening {id}: {message}", id, message))
            })?
        else {
            continue;
        };
        if area > 0.0 {
            if let Some((other, _)) = placed
                .iter()
                .find(|(_, other)| separation(rectangle, *other) < -ROUNDING)
            {
                return Err((
                    NotEvaluatedReason::IncompleteEvidence,
                    message!(
                        "openings {other} and {id} may overlap in its face, so their areas cannot be summed",
                        other,
                        id
                    ),
                ));
            }
            placed.push((id.clone(), rectangle));
            sum += area;
        }
    }
    if let Face::Plate(plate) = &face
        && plate.of_parts()
    {
        parts_voided_too(
            context,
            openings,
            population,
            (host, &face),
            &reached,
            evidence,
        )?;
    }
    Ok(Voided {
        sum,
        reached,
        counted: placed.into_iter().map(|(id, _)| id).collect(),
        #[cfg(feature = "parity-reference")]
        face,
    })
}

/// Checks that no part of `host`, a whole measured through its parts, is
/// voided by an opening the path did not reach: a file may void each layer
/// of a wall instead of the wall, or beside it, and the area the reached
/// ones take is then not all that is taken (#538). An opening of a part is
/// no more where a reached one takes in all of it, as where a file cuts one
/// window from the wall and from each of its layers; below the minimum area
/// it is left out as any other; and one the rule does not count as an
/// opening is not looked at. Any other leaves the host open, by the name of
/// the part and the opening.
fn parts_voided_too(
    context: &RuleContext<'_>,
    openings: &Openings<'_>,
    population: Picks<'_>,
    (host, face): (&Object, &Face),
    reached: &[ObjectId],
    evidence: &mut Vec<Evidence>,
) -> Result<(), Unavailable> {
    let step =
        |kind: RelationshipKind, taken: &str| format!("{}:{taken}", kind.relationship().as_str());
    let universe: Vec<&Object> = context.project.objects().collect();
    let below = step(RelationshipKind::Aggregation, "forward+");
    let (parts, cited) = Traversal::path(&[below])?.related(context, &host.id, &universe)?;
    evidence.extend(cited);
    let voids = Traversal::path(&[step(RelationshipKind::Voids, "forward")])?;
    let solid = |id: &ObjectId| {
        let object = context
            .project
            .object(id)
            .ok_or_else(|| invalid(message!("opening {id} is not in the project", id)))?;
        Solid::opening(context, object)
    };
    let mut whole: Option<Vec<Solid>> = None;
    for part in parts {
        let (own, cited) = voids.related(context, &part, &universe)?;
        evidence.extend(cited);
        for id in own {
            if reached.contains(&id) || !population.contains(&id) {
                continue;
            }
            // The reached ones were all read when they were placed.
            let whole = match &whole {
                Some(whole) => whole,
                None => whole.insert(reached.iter().map(solid).collect::<Result<_, _>>()?),
            };
            let unknown = |why: &str| {
                (
                    NotEvaluatedReason::IncompleteEvidence,
                    message!(
                        "its part {part} is voided by {id}, which is no opening of the whole, and {why}, so what is taken from its face is not known",
                        part,
                        id,
                        why
                    ),
                )
            };
            let void = solid(&id).map_err(|(_, why)| unknown(&why))?;
            if openings.small(face, &void)
                || whole
                    .iter()
                    .any(|other| takes_in(face, openings.axes, other, &void))
            {
                continue;
            }
            return Err(unknown("no opening of the whole takes it in"));
        }
    }
    Ok(())
}

/// Whether what `whole` takes from the host surely holds what `part` takes:
/// its extents hold the other's, and it fills them, or both are one circle.
fn takes_in(host: &Face, axes: FaceAxes, whole: &Solid, part: &Solid) -> bool {
    let (through, bounds) = host.axis(axes.through());
    let along = |solid: &Solid, axis: Vector| solid.extent(host.origin(), axis).outer;
    let near = |a: f64, b: f64| (a - b).abs() <= FLUSH;
    let [length, height] = [axes.length, axes.height].map(|axis| host.axis(axis).0);
    let holds = |axis| {
        let (outer, inner) = (along(whole, axis), along(part, axis));
        outer.0 <= inner.0 + FLUSH && inner.1 <= outer.1 + FLUSH
    };
    let same = |axis| {
        let (one, other) = (along(whole, axis), along(part, axis));
        near(one.0, other.0) && near(one.1, other.1)
    };
    let (outer, inner) = (along(whole, through), along(part, through));
    whole.extruded_along(through)
        && holds(length)
        && holds(height)
        && outer.0.max(bounds.0) <= inner.0.max(bounds.0) + FLUSH
        && inner.1.min(bounds.1) <= outer.1.min(bounds.1) + FLUSH
        && (whole.aligned_rectangle(length, height)
            || same(length)
                && same(height)
                && part.extruded_along(through)
                && whole.is_circle()
                && part.is_circle())
}

/// The area an opening takes from its host's middle plane, and its extents
/// in the face; `None` for an opening below the minimum area, which is left
/// out.
pub(crate) fn opening_area(
    context: &RuleContext<'_>,
    openings: &Openings<'_>,
    host: &Face,
    opening: &Object,
    evidence: &mut Vec<Evidence>,
) -> Result<Option<(f64, [Span; 2])>, Unavailable> {
    let incomplete = |message: String| (NotEvaluatedReason::IncompleteEvidence, message);
    let axes = openings.axes;
    let solid = Solid::opening(context, opening)?;
    evidence.extend(solid.evidence.iter().cloned());
    let (length_axis, length_bounds) = host.axis(axes.length);
    let (height_axis, height_bounds) = host.axis(axes.height);
    let (through, through_bounds) = host.axis(axes.through());
    let length = solid.extent(host.origin(), length_axis).outer;
    let height = solid.extent(host.origin(), height_axis).outer;
    let below = |area: f64| openings.below(area);
    if openings.small(host, &solid) {
        return Ok(None);
    }
    if !solid.extruded_along(through) {
        return Err(incomplete(
            "it is not extruded through its host from a section in the face, so its area in \
             the face is not known"
                .to_owned(),
        ));
    }
    let area = solid.section_area().ok_or_else(|| {
        incomplete(message!(
            "its `{family}` section has no area known exactly",
            family = solid.family()
        ))
    })?;
    if below(area) {
        return Ok(None);
    }
    let within = |extent: Span, bounds: Span| {
        extent.0 >= bounds.0 - ROUNDING && extent.1 <= bounds.1 + ROUNDING
    };
    if !within(length, length_bounds) || !within(height, height_bounds) {
        return Err(incomplete(
            "it reaches past its host's face, so the part of it the side area loses is not \
             known"
                .to_owned(),
        ));
    }
    let depth = solid.extent(host.origin(), through).outer;
    if !host.holds(axes, length, height, depth) {
        return Err(incomplete(match host {
            Face::One(_) => {
                "it may reach past its host's outline, so the part of it the side area \
                             loses is not known"
                    .to_owned()
            }
            Face::Plate(_) => "its host's items do not hold its whole section at every depth, so \
                               they are no one plate there and the part of it the side area loses \
                               is not known"
                .to_owned(),
        }));
    }
    let middle = f64::midpoint(through_bounds.0, through_bounds.1);
    if depth.1 < middle - ROUNDING || depth.0 > middle + ROUNDING {
        // A recess stopping short of the middle plane takes no side area.
        return Ok(Some((0.0, [length, height])));
    }
    if depth.0 > middle - ROUNDING || depth.1 < middle + ROUNDING {
        return Err(incomplete(
            "it reaches its host's middle plane only within rounding".to_owned(),
        ));
    }
    Ok(Some((area, [length, height])))
}
