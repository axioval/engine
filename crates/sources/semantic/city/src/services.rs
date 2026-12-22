//! The evidence services a city model answers from what it states.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::sync::Arc;

use axioval_engine::{
    CompletePropertyAbsenceEvidence, CompleteRelationshipEdges, CompleteRelationshipSelection,
    CoordinateFrame, CoordinateSystemError, CoordinateSystemService, CoordinateSystemServiceHandle,
    EvidenceSession, IntegrityError, IntegrityIssue, IntegritySeverity, MapConversion,
    MetricDirection, ObjectNature, PropertyEnumeration, PropertyEnumerationRequest,
    PropertyRequest, PropertyResolution, PropertyResolutionError, PropertyResolutionService,
    PropertyResolutionServiceHandle, RelationshipEdge, RelationshipEdgesRequest, RelationshipKind,
    RelationshipQuery, RelationshipSelectionError, RelationshipSelectionRequest,
    RelationshipSelectionService, RelationshipSelectionServiceHandle, ResolvedProperty,
    ResourceError, ResourceRequest, ResourceService, ResourceServiceHandle, SemanticRelationship,
    SitePlacement, SourceCoordinateSystem, SourceIntegrityService, SourceIntegrityServiceHandle,
    SourceMetadata, SourceSnapshot, TraversalDirection, TypeHierarchyError, TypeHierarchyService,
    TypeHierarchyServiceHandle,
};
use axioval_ir::contract::SourceField;
use axioval_ir::measured::ObjectKind;
use axioval_ir::{Evidence, Object, ObjectId, Project, Property, SourceId, is_reserved_set};
use sha2::{Digest, Sha256};

use crate::geometry::StatedKind;
use crate::kinds;
use crate::model::{Attribute, CityModel};

/// The property set a city object's `attributes` are read under.
pub const ATTRIBUTES: &str = "attributes";

/// The relationship from a city object to every child it has, members of a
/// group included; the source-neutral `aggregation` and `group` split it.
pub const CHILDREN: &str = "children";

/// The integrity code of a parent and child only one of which names the
/// other, after the format's key (`cityjson.one-sided-relation`).
const ONE_SIDED_RELATION: &str = "one-sided-relation";
/// The integrity code of points and lines, which are not read: no surface,
/// so no body (terrain intersections among them).
const POINTS_NOT_READ: &str = "points-and-lines-not-read";
/// The integrity code of objects of an extension's type.
const EXTENSION_TYPE: &str = "extension-type";

/// The one file every service of a session reads.
#[derive(Clone)]
pub(crate) struct City {
    pub(crate) model: Arc<CityModel>,
    pub(crate) snapshots: Arc<[SourceSnapshot]>,
}

impl City {
    fn source(&self) -> &SourceId {
        self.snapshots[0].source()
    }

    fn evidence(&self, detail: impl std::fmt::Display) -> Evidence {
        Evidence::exact(
            self.source().clone(),
            format!(
                "{}:{}:{detail}",
                self.model.format.key,
                self.snapshots[0].fingerprint()
            ),
        )
    }

    fn holds(&self, object: &ObjectId) -> bool {
        object.source == *self.source() && self.model.objects.contains_key(&object.local_id)
    }
}

impl City {
    /// The attribute `name` of `set` as a property, or why its value cannot
    /// be carried.
    fn property(
        &self,
        id: &str,
        (set, name): (&str, &str),
        attribute: &Attribute,
    ) -> Result<Property, PropertyResolutionError> {
        let value = attribute.value.clone().map_err(|why| {
            PropertyResolutionError::Incomplete(message!("the attribute `{name}` {why}", name, why))
        })?;
        let property =
            Property::new(set, name, value).map_err(|_| PropertyResolutionError::InvalidRequest)?;
        let property = match &attribute.data_type {
            Some(kind) => property
                .with_data_type(kind)
                .map_err(|_| PropertyResolutionError::InexactEvidence)?,
            None => property,
        };
        Ok(property.with_evidence(self.evidence(format_args!("{id}:{set}/{name}"))))
    }

    /// Every attribute of `object` with its set and name.
    fn attributes<'a>(
        &'a self,
        object: &ObjectId,
    ) -> Result<
        impl Iterator<Item = ((&'a str, &'a str), &'a Attribute)> + use<'a>,
        PropertyResolutionError,
    > {
        if !self.holds(object) {
            return Err(PropertyResolutionError::InvalidRequest);
        }
        Ok(self.model.objects[&object.local_id]
            .attributes
            .iter()
            .map(|((set, name), attribute)| ((set.as_str(), name.as_str()), attribute)))
    }
}

impl PropertyResolutionService for City {
    fn source_snapshots(&self) -> &[SourceSnapshot] {
        &self.snapshots
    }

    fn resolve(
        &self,
        request: &PropertyRequest,
    ) -> Result<PropertyResolution, PropertyResolutionError> {
        let attributes = self.attributes(request.object_id())?;
        let id = &request.object_id().local_id;
        if let Some(set) = request.property_set().filter(|set| is_reserved_set(set)) {
            return Err(PropertyResolutionError::Unavailable(message!(
                "a {name} file states nothing the set `{set}` reads",
                name = self.model.format.name,
                set
            )));
        }
        let mut stated = attributes.filter(|((set, name), _)| {
            *name == request.property() && request.property_set().is_none_or(|asked| asked == *set)
        });
        let found = stated.next();
        if let (Some((first, _)), Some((second, _))) = (found, stated.next()) {
            return Err(PropertyResolutionError::Conflicting(message!(
                "`{first}` and `{second}` both state an attribute `{first_2}`",
                first = first.0,
                second = second.0,
                first_2 = first.1
            )));
        }
        match found {
            Some((key, attribute)) => Ok(PropertyResolution::Present(ResolvedProperty::try_new(
                request.clone(),
                self.property(id, key, attribute)?,
            )?)),
            None => Ok(PropertyResolution::Absent(
                CompletePropertyAbsenceEvidence::try_new(
                    request.clone(),
                    self.evidence(format_args!(
                        "{id}:absence:{}/{}",
                        request.property_set().unwrap_or("*"),
                        request.property()
                    )),
                )?,
            )),
        }
    }

    fn enumerate(
        &self,
        request: &PropertyEnumerationRequest,
    ) -> Result<PropertyEnumeration, PropertyResolutionError> {
        let attributes = self.attributes(request.object_id())?;
        let id = &request.object_id().local_id;
        let properties = attributes
            .filter(|((set, name), _)| {
                request.property_set().matches(set) && request.property().matches(name)
            })
            .map(|(key, attribute)| self.property(id, key, attribute))
            .collect::<Result<Vec<_>, _>>()?;
        PropertyEnumeration::try_new(
            request.clone(),
            properties,
            self.evidence(format_args!(
                "{id}:enumeration:{}/{}",
                request.property_set(),
                request.property()
            )),
        )
    }
}

/// Which parent-to-child edges a relationship lists.
#[derive(Clone, Copy)]
enum Edges {
    All,
    Aggregation,
    Members,
}

impl City {
    /// The edges `relationship` names. Any other relationship is refused,
    /// never answered empty: the file's vocabulary has no other.
    fn edges_of(
        &self,
        relationship: &SemanticRelationship,
    ) -> Result<Edges, RelationshipSelectionError> {
        let name = relationship.as_str();
        match RelationshipKind::of(name) {
            Some(RelationshipKind::Aggregation) => Ok(Edges::Aggregation),
            Some(RelationshipKind::GroupMembership) => Ok(Edges::Members),
            None if name == CHILDREN => Ok(Edges::All),
            _ => Err(RelationshipSelectionError::Unavailable(message!(
                "a {name_2} file states no relationship `{name}`",
                name_2 = self.model.format.name,
                name
            ))),
        }
    }

    fn admits(&self, edges: Edges, parent: &str) -> bool {
        let group = self
            .model
            .objects
            .get(parent)
            .is_some_and(|object| object.kind == "CityObjectGroup");
        match edges {
            Edges::All => true,
            Edges::Aggregation => !group,
            Edges::Members => group,
        }
    }

    fn neighbours(&self, edges: Edges, at: &str, direction: TraversalDirection) -> Vec<&str> {
        let down = self
            .model
            .children(at)
            .filter(|_| direction != TraversalDirection::Backward && self.admits(edges, at));
        let up = self
            .model
            .parents
            .get(at)
            .into_iter()
            .flatten()
            .map(String::as_str)
            .filter(|parent| {
                direction != TraversalDirection::Forward && self.admits(edges, parent)
            });
        down.chain(up).collect()
    }

    fn reached(
        &self,
        anchor: &str,
        query: &RelationshipQuery,
    ) -> Result<BTreeSet<&str>, RelationshipSelectionError> {
        let edges = self.edges_of(query.relationship())?;
        let mut found = BTreeSet::new();
        match query {
            RelationshipQuery::SharedGroup { .. } => {
                for group in self.neighbours(edges, anchor, TraversalDirection::Backward) {
                    found.extend(self.neighbours(edges, group, TraversalDirection::Forward));
                }
            }
            RelationshipQuery::Related {
                direction,
                follow_chain,
                ..
            } => {
                let mut open = self.neighbours(edges, anchor, *direction);
                while let Some(at) = open.pop() {
                    if found.insert(at) && *follow_chain {
                        open.extend(self.neighbours(edges, at, *direction));
                    }
                }
            }
        }
        found.remove(anchor);
        Ok(found)
    }
}

impl RelationshipSelectionService for City {
    fn source_snapshots(&self) -> &[SourceSnapshot] {
        &self.snapshots
    }

    fn select(
        &self,
        request: &RelationshipSelectionRequest,
    ) -> Result<CompleteRelationshipSelection, RelationshipSelectionError> {
        if !self.holds(request.anchor())
            || !request.candidate_universe().iter().all(|id| self.holds(id))
        {
            return Err(RelationshipSelectionError::InvalidRequest);
        }
        let anchor = &request.anchor().local_id;
        let reached = self.reached(anchor, request.query())?;
        let candidates = request
            .candidate_universe()
            .iter()
            .filter(|id| reached.contains(id.local_id.as_str()))
            .cloned()
            .collect();
        CompleteRelationshipSelection::try_new(
            request.clone(),
            candidates,
            vec![self.evidence(format_args!(
                "{anchor}:relationship:{}",
                request.query().relationship().as_str()
            ))],
        )
    }

    fn edges(
        &self,
        request: &RelationshipEdgesRequest,
    ) -> Result<CompleteRelationshipEdges, RelationshipSelectionError> {
        let edges = self.edges_of(request.relationship())?;
        if !request.universe().iter().all(|id| self.holds(id)) {
            return Err(RelationshipSelectionError::InvalidRequest);
        }
        let mut listed = Vec::new();
        for relating in request.universe() {
            let children: BTreeSet<&str> = self
                .neighbours(edges, &relating.local_id, TraversalDirection::Forward)
                .into_iter()
                .collect();
            if children.is_empty() {
                continue;
            }
            listed.extend(children.into_iter().filter_map(|child| {
                let related = ObjectId::new(relating.source.clone(), child).ok()?;
                request
                    .universe()
                    .binary_search(&related)
                    .is_ok()
                    .then(|| RelationshipEdge {
                        relating: relating.clone(),
                        related,
                    })
            }));
        }
        CompleteRelationshipEdges::try_new(
            request.clone(),
            listed,
            vec![self.evidence(format_args!(
                "relationships:{}",
                request.relationship().as_str()
            ))],
        )
    }
}

impl TypeHierarchyService for City {
    fn source_snapshots(&self) -> &[SourceSnapshot] {
        &self.snapshots
    }

    fn is_a(&self, kind: &str, ancestor: &str) -> Result<bool, TypeHierarchyError> {
        if kind == ancestor {
            return Ok(true);
        }
        if !kinds::is_known(kind) {
            return Err(TypeHierarchyError::UnknownType(message!(
                "`{kind}` is no city object type; an extension's may be of any class",
                kind
            )));
        }
        if !kinds::is_class(ancestor) {
            return Err(TypeHierarchyError::UnknownAncestor(message!(
                "`{ancestor}` is no city object type or class",
                ancestor
            )));
        }
        Ok(kinds::is_a(kind, ancestor))
    }

    fn nature(&self, kind: &str) -> Result<ObjectNature, TypeHierarchyError> {
        kinds::nature(kind).ok_or_else(|| TypeHierarchyError::Unmapped(kind.to_owned()))
    }

    fn object_kind(&self, kind: &str) -> Result<Option<ObjectKind>, TypeHierarchyError> {
        Ok(kinds::object_kind(kind))
    }
}

/// A city model's coordinates are map coordinates: its frame is the identity,
/// and it maps onto the system it names as it is.
impl CoordinateSystemService for City {
    fn source_snapshots(&self) -> &[SourceSnapshot] {
        &self.snapshots
    }

    fn coordinate_system(
        &self,
        source: &SourceId,
    ) -> Result<SourceCoordinateSystem, CoordinateSystemError> {
        if source != self.source() {
            return Err(CoordinateSystemError::UncoveredSource(source.clone()));
        }
        let axis = |vector| {
            MetricDirection::try_new(vector).map_err(|_| CoordinateSystemError::InvalidMeasurement)
        };
        let world = CoordinateFrame::try_new(
            [0.0; 3],
            axis([1.0, 0.0, 0.0])?,
            axis([0.0, 1.0, 0.0])?,
            axis([0.0, 0.0, 1.0])?,
        )?;
        let map = self
            .model
            .reference_system()
            .map(|name| {
                MapConversion::try_new(
                    Some(name.to_owned()),
                    [0.0; 3],
                    [1.0, 0.0],
                    1.0,
                    axioval_engine::reference_system::ReferenceSystem::parse(name)
                        .and_then(|system| system.metres_per_unit()),
                )
            })
            .transpose()?;
        let locator = if map.is_some() {
            "reference-system"
        } else {
            "no-reference-system"
        };
        Ok(SourceCoordinateSystem::try_new(
            source.clone(),
            Some(world),
            None,
            map,
            self.evidence(locator),
        )?
        .with_site(SitePlacement::Absent))
    }
}

/// Every object a file states is a city object, so it has no other
/// instances to list.
impl ResourceService for City {
    fn source_snapshots(&self) -> &[SourceSnapshot] {
        &self.snapshots
    }

    fn resources(&self, _: &ResourceRequest) -> Result<Vec<Object>, ResourceError> {
        Ok(Vec::new())
    }
}

impl SourceIntegrityService for City {
    fn source_snapshots(&self) -> &[SourceSnapshot] {
        &self.snapshots
    }

    fn issues(&self, source: &SourceId) -> Result<Vec<IntegrityIssue>, IntegrityError> {
        if source != self.source() {
            return Err(IntegrityError::UncoveredSource(source.clone()));
        }
        let issue = |code: &str, message: String, locator: String| IntegrityIssue {
            code: format!("{}.{code}", self.model.format.key),
            severity: IntegritySeverity::Warning,
            message,
            evidence: self.evidence(locator),
        };
        let mut issues = Vec::new();
        for (parent, child) in &self.model.one_sided {
            // A group's members need not name it: many writers leave it out.
            if self.admits(Edges::Members, parent) {
                continue;
            }
            issues.push(issue(
                ONE_SIDED_RELATION,
                message!("only one of `{parent}` and its child `{child}` names the other; they are read as parent and child", parent, child),
                format!("one-sided:{parent}/{child}"),
            ));
        }
        for note in &self.model.notes {
            issues.push(issue(
                &note.code,
                note.message.clone(),
                note.locator.clone(),
            ));
        }
        let mut pointwise = 0_usize;
        for (id, object) in &self.model.objects {
            if object
                .geometry
                .iter()
                .any(|geometry| matches!(geometry.kind, StatedKind::Pointwise))
            {
                pointwise += 1;
            }
            if !kinds::is_known(&object.kind) {
                issues.push(issue(
                    EXTENSION_TYPE,
                    message!("`{id}` is a `{kind}`, a type of an extension that is not read: which class it is of is unknown", id, kind = object.kind),
                    format!("{id}:type"),
                ));
            }
        }
        if pointwise > 0 {
            issues.push(issue(
                POINTS_NOT_READ,
                message!("{pointwise} object(s) state points or lines, which bound no body and are not read", pointwise),
                "points-and-lines".into(),
            ));
        }
        Ok(issues)
    }
}

/// Binds `model`, read from `bytes`, into an evidence session over one source
/// named `document`.
///
/// # Errors
///
/// A blank `document`, or a session that cannot be constructed.
pub fn session(
    model: CityModel,
    document: impl Into<String>,
    bytes: &[u8],
) -> Result<EvidenceSession, String> {
    let words = |error: &dyn std::fmt::Display| error.to_string();
    let source = SourceId::new(model.format.key, document.into()).map_err(|error| words(&error))?;
    let mut fingerprint = String::from("sha256:");
    for byte in Sha256::digest(bytes) {
        let _ = write!(fingerprint, "{byte:02x}");
    }
    let objects = model
        .objects()
        .map(|(id, kind)| Ok(Object::new(ObjectId::new(source.clone(), id)?, kind)))
        .collect::<Result<Vec<_>, axioval_ir::IrError>>()
        .map_err(|error| words(&error))?;
    let project = Project::new(objects).map_err(|error| words(&error))?;
    let schema = message!(
        "{name} {version}",
        name = model.format.name,
        version = model.format.version
    );
    let snapshot = SourceSnapshot::try_new(source.clone(), fingerprint.clone(), fingerprint)
        .and_then(|snapshot| snapshot.with_schema(schema))
        .and_then(|snapshot| snapshot.with_type_system(crate::CITY_TYPE_SYSTEM))
        .map_err(|error| words(&error))?;
    let city = Arc::new(City {
        model: Arc::new(model),
        snapshots: Arc::from([snapshot.clone()]),
    });
    EvidenceSession::try_new(project, [snapshot])
        .map_err(|error| words(&error))?
        .with_service(PropertyResolutionServiceHandle::new(city.clone()))
        .and_then(|s| s.with_service(RelationshipSelectionServiceHandle::new(city.clone())))
        .and_then(|s| s.with_service(TypeHierarchyServiceHandle::new(city.clone())))
        .and_then(|s| s.with_service(CoordinateSystemServiceHandle::new(city.clone())))
        .and_then(|s| s.with_service(ResourceServiceHandle::new(city.clone())))
        .and_then(|s| s.with_service(SourceIntegrityServiceHandle::new(city)))
        .and_then(|s| {
            // No application is read from a city model: the field is empty.
            s.with_source_metadata(
                &source,
                SourceMetadata::new().with(SourceField::Application, Vec::<String>::new()),
            )
        })
        .map_err(|error| words(&error))
}
