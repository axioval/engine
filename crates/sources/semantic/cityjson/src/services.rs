//! The evidence services a `CityJSON` source answers from what it states.

use std::collections::BTreeSet;
use std::sync::Arc;

use axioval_engine::{
    CompletePropertyAbsenceEvidence, CompleteRelationshipEdges, CompleteRelationshipSelection,
    CoordinateFrame, CoordinateSystemError, CoordinateSystemService, IntegrityError,
    IntegrityIssue, IntegritySeverity, MapConversion, MetricDirection, ObjectNature,
    PropertyEnumeration, PropertyEnumerationRequest, PropertyRequest, PropertyResolution,
    PropertyResolutionError, PropertyResolutionService, RelationshipEdge, RelationshipEdgesRequest,
    RelationshipKind, RelationshipQuery, RelationshipSelectionError, RelationshipSelectionRequest,
    RelationshipSelectionService, ResolvedProperty, ResourceError, ResourceRequest,
    ResourceService, SemanticRelationship, SitePlacement, SourceCoordinateSystem,
    SourceIntegrityService, SourceSnapshot, TraversalDirection, TypeHierarchyError,
    TypeHierarchyService,
};
use axioval_ir::measured::ObjectKind;
use axioval_ir::{Evidence, Object, ObjectId, Property, PropertyValue, SourceId, is_reserved_set};
use serde_json::Value;

use crate::geometry::StatedKind;
use crate::kinds;
use crate::model::CityJson;

/// The property set a city object's `attributes` are read under.
pub const ATTRIBUTES: &str = "attributes";

/// The relationship from a city object to every child it has, members of a
/// group included; the source-neutral `aggregation` and `group` split it.
pub const CHILDREN: &str = "children";

/// The integrity code of a parent and child only one of which names the
/// other.
pub const ONE_SIDED_RELATION: &str = "cityjson.one-sided-relation";
/// The integrity code of textures and materials, which are not read.
pub const APPEARANCE_NOT_READ: &str = "cityjson.appearance-not-read";
/// The integrity code of points and lines, which are not read: no surface,
/// so no body (terrain intersections among them).
pub const POINTS_NOT_READ: &str = "cityjson.points-and-lines-not-read";
/// The integrity code of objects of an extension's type.
pub const EXTENSION_TYPE: &str = "cityjson.extension-type";

/// The one file every service of a session reads.
#[derive(Clone)]
pub(crate) struct City {
    pub(crate) model: Arc<CityJson>,
    pub(crate) snapshots: Arc<[SourceSnapshot]>,
}

impl City {
    fn source(&self) -> &SourceId {
        self.snapshots[0].source()
    }

    fn evidence(&self, detail: impl std::fmt::Display) -> Evidence {
        Evidence::exact(
            self.source().clone(),
            format!("cityjson:{}:{detail}", self.snapshots[0].fingerprint()),
        )
    }

    fn holds(&self, object: &ObjectId) -> bool {
        object.source == *self.source() && self.model.objects.contains_key(&object.local_id)
    }
}

/// The type a JSON value is of, as the file's vocabulary has it.
fn json_type(value: &Value) -> Option<&'static str> {
    match value {
        Value::Bool(_) => Some("boolean"),
        Value::Number(number) if number.is_f64() => Some("number"),
        Value::Number(_) => Some("integer"),
        Value::String(_) => Some("string"),
        Value::Null | Value::Array(_) | Value::Object(_) => None,
    }
}

fn scalar(value: &Value) -> Option<PropertyValue> {
    match value {
        Value::Bool(value) => Some(PropertyValue::Boolean(*value)),
        Value::Number(number) => number
            .as_i64()
            .map(PropertyValue::Integer)
            .or_else(|| number.as_f64().map(PropertyValue::Decimal)),
        Value::String(text) => Some(PropertyValue::String(text.clone())),
        Value::Null | Value::Array(_) | Value::Object(_) => None,
    }
}

impl City {
    /// The attribute `name` as a property: a scalar with its JSON type, a
    /// list of scalars, an object as [`PropertyValue::Complex`] (it groups
    /// members and is no value of its own). A list holding anything else
    /// cannot be carried and is refused.
    fn property(
        &self,
        id: &str,
        name: &str,
        value: &Value,
    ) -> Result<Property, PropertyResolutionError> {
        let read = match value {
            Value::Null => PropertyValue::Null,
            Value::Object(_) => PropertyValue::Complex,
            Value::Array(items) if items.is_empty() => PropertyValue::Null,
            Value::Array(items) => {
                PropertyValue::List(items.iter().map(scalar).collect::<Option<_>>().ok_or_else(
                    || {
                        PropertyResolutionError::Incomplete(format!(
                            "the attribute `{name}` is a list of other than plain values"
                        ))
                    },
                )?)
            }
            value => scalar(value).ok_or(PropertyResolutionError::InvalidValue)?,
        };
        let property = Property::new(ATTRIBUTES, name, read)
            .map_err(|_| PropertyResolutionError::InvalidRequest)?;
        let property = match json_type(value) {
            Some(json) => property
                .with_data_type(json)
                .map_err(|_| PropertyResolutionError::InexactEvidence)?,
            None => property,
        };
        Ok(property.with_evidence(self.evidence(format_args!("{id}:attributes/{name}"))))
    }

    fn attributes(
        &self,
        object: &ObjectId,
    ) -> Result<&serde_json::Map<String, Value>, PropertyResolutionError> {
        if !self.holds(object) {
            return Err(PropertyResolutionError::InvalidRequest);
        }
        Ok(&self.model.objects[&object.local_id].attributes)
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
            return Err(PropertyResolutionError::Unavailable(format!(
                "a CityJSON file states nothing the set `{set}` reads"
            )));
        }
        let stated = attributes
            .get(request.property())
            .filter(|_| request.property_set().is_none_or(|set| set == ATTRIBUTES));
        match stated {
            Some(value) => Ok(PropertyResolution::Present(ResolvedProperty::try_new(
                request.clone(),
                self.property(id, request.property(), value)?,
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
            .iter()
            .filter(|(name, _)| {
                request.property_set().matches(ATTRIBUTES) && request.property().matches(name)
            })
            .map(|(name, value)| self.property(id, name, value))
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
    fn edges_of(relationship: &SemanticRelationship) -> Result<Edges, RelationshipSelectionError> {
        let name = relationship.as_str();
        match RelationshipKind::of(name) {
            Some(RelationshipKind::Aggregation) => Ok(Edges::Aggregation),
            Some(RelationshipKind::GroupMembership) => Ok(Edges::Members),
            None if name == CHILDREN => Ok(Edges::All),
            _ => Err(RelationshipSelectionError::Unavailable(format!(
                "a CityJSON file states no relationship `{name}`"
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
        let edges = Self::edges_of(query.relationship())?;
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
        let edges = Self::edges_of(request.relationship())?;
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
            return Err(TypeHierarchyError::UnknownType(format!(
                "`{kind}` is no CityJSON type; an extension's may be of any class"
            )));
        }
        if !kinds::is_class(ancestor) {
            return Err(TypeHierarchyError::UnknownAncestor(format!(
                "`{ancestor}` is no CityJSON type or class"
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

/// A `CityJSON` file's coordinates are map coordinates: its frame is the
/// identity, and it maps onto the system `referenceSystem` names as it is.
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
            "metadata/referenceSystem"
        } else {
            "metadata/no-reference-system"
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
            code: code.to_owned(),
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
                format!(
                    "only one of `{parent}` and its child `{child}` names the other; they are \
                     read as parent and child"
                ),
                format!("one-sided:{parent}/{child}"),
            ));
        }
        if self.model.appearance {
            issues.push(issue(
                APPEARANCE_NOT_READ,
                "the file's textures and materials are not read".into(),
                "appearance".into(),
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
                    format!(
                        "`{id}` is a `{}`, a type of an extension that is not read: which \
                         class it is of is unknown",
                        object.kind
                    ),
                    format!("{id}:type"),
                ));
            }
        }
        if pointwise > 0 {
            issues.push(issue(
                POINTS_NOT_READ,
                format!(
                    "{pointwise} object(s) state points or lines, which bound no body and are \
                     not read"
                ),
                "points-and-lines".into(),
            ));
        }
        Ok(issues)
    }
}
