//! Binding canonical package concepts to the vocabulary of each source.
//!
//! Rule packages name concepts (`axioval:fire.ifc4.wall`), and each concept
//! lists the names it has in external type systems. Sources expose data in
//! their own vocabulary (`IfcWall`, `Pset_WallCommon`). Evaluation therefore
//! translates per source, and only through a name declared for exactly the
//! type system that source's snapshot declares.
//!
//! A concept that cannot bind is never a silent non-match: without this
//! module a wall selector over an IFC model selected nothing and the rule
//! reported a clean pass.

use std::{
    collections::{BTreeMap, HashMap},
    sync::{Arc, PoisonError, RwLock},
};

use axioval_ir::SourceId;
use axioval_ir::contract::{
    ClassTree, ClassificationProperty, ExternalName, MeasurementDefinition, PropertyValueKind,
};
use axioval_ir::measured::ObjectKind;
use thiserror::Error;

use crate::session::{SnapshotBoundService, SourceSnapshot};

/// Which catalog a concept belongs to.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum ConceptKind {
    /// An object type such as a wall.
    ObjectType,
    /// A property such as a fire rating.
    Property,
    /// A property-set qualifier.
    PropertySet,
}

impl std::fmt::Display for ConceptKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::ObjectType => "object-type",
            Self::Property => "property",
            Self::PropertySet => "property-set",
        })
    }
}

/// Why a concept could not be bound for one source.
#[derive(Clone, Debug, Error, Eq, PartialEq)]
pub enum BindingError {
    /// The concept is not declared by any loaded definition package.
    #[error("{}", message!("unknown {kind} concept `{concept}`", kind, concept))]
    UnknownConcept {
        /// Catalog the concept was looked up in.
        kind: ConceptKind,
        /// Concept identifier.
        concept: String,
    },
    /// The property has no name in any type system, and no mapping supplied
    /// says how the source states it.
    #[error("{}", message!("no mapping says how source `{source}` states the property `{property}`", source = source_id, property))]
    Unmapped {
        /// The property.
        property: String,
        /// The source.
        source_id: SourceId,
    },
    /// The source declares no type system, so no concept can bind to it.
    #[error("{}", message!("source `{value}` declares no type system, so package concepts cannot bind to it", value = _0))]
    UndeclaredTypeSystem(SourceId),
    /// The concept has no name in any type system the source declared.
    #[error("{}", message!("{kind} concept `{concept}` has no external name in type systems {type_systems}", kind, concept, type_systems = format!("{:?}", type_systems)))]
    Unbound {
        /// Catalog the concept belongs to.
        kind: ConceptKind,
        /// Concept identifier.
        concept: String,
        /// Type systems the source declared.
        type_systems: Vec<String>,
    },
    /// The concept has different names in several declared type systems.
    ///
    /// Picking one would decide which vocabulary the source "really" uses,
    /// which only the source can say, so the binding is refused.
    #[error("{}", message!("{kind} concept `{concept}` binds ambiguously to {names}", kind, concept, names = format!("{:?}", names)))]
    Ambiguous {
        /// Catalog the concept belongs to.
        kind: ConceptKind,
        /// Concept identifier.
        concept: String,
        /// Distinct candidate names, sorted.
        names: Vec<String>,
    },
    /// No property concept has the external name in the source's declared
    /// type systems.
    #[error("{}", message!("no {kind} concept has the external name `{name}` in type systems {type_systems}", kind, name, type_systems = format!("{:?}", type_systems)))]
    NoConceptNamed {
        /// Catalog the concept was looked up in.
        kind: ConceptKind,
        /// The external name asked for.
        name: String,
        /// Type systems the source declared.
        type_systems: Vec<String>,
    },
    /// Several concepts have the external name in the source's declared
    /// type systems, and none is the concept whose id is the name itself.
    #[error("{}", message!("{kind} concepts {concepts} all have the external name `{name}`", kind, concepts = format!("{:?}", concepts), name))]
    AmbiguousName {
        /// Catalog the concepts were looked up in.
        kind: ConceptKind,
        /// The external name asked for.
        name: String,
        /// Their identifiers, sorted.
        concepts: Vec<String>,
    },
}

/// Canonical concepts of every definition package a ruleset loaded.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ConceptCatalog {
    entries: BTreeMap<(ConceptKind, String), Vec<ExternalName>>,
    /// The classifications the ruleset derives, by id, with their classes.
    classifications: BTreeMap<String, ClassTree>,
    /// The groupings the ruleset derives, by id.
    groupings: std::collections::BTreeSet<String>,
    /// The values the ruleset derives, by name.
    values: std::collections::BTreeSet<String>,
    /// The relations the ruleset declares, by id.
    relations: std::collections::BTreeSet<String>,
    /// The kind of value each declared property states.
    value_kinds: BTreeMap<String, PropertyValueKind>,
    /// The measurements the packages declare, by id.
    measurements: BTreeMap<String, MeasurementDefinition>,
    /// The roles the packages declare, by id.
    roles: std::collections::BTreeSet<String>,
}

impl ConceptCatalog {
    /// Adds one concept, refusing a second declaration of the same identity.
    pub(crate) fn insert(
        &mut self,
        kind: ConceptKind,
        concept: &str,
        names: &[ExternalName],
    ) -> Result<(), ()> {
        let key = (kind, concept.to_owned());
        if self.entries.contains_key(&key) {
            return Err(());
        }
        self.entries.insert(key, names.to_vec());
        Ok(())
    }

    /// Declares the values the ruleset derives, so references to them in
    /// the reserved value set resolve.
    pub(crate) fn declare_values(&mut self, names: impl IntoIterator<Item = String>) {
        self.values.extend(names);
    }

    /// Declares the classifications the ruleset derives, so references to
    /// them in the reserved classification set resolve.
    pub(crate) fn declare_classifications(
        &mut self,
        trees: impl IntoIterator<Item = (String, ClassTree)>,
    ) {
        self.classifications.extend(trees);
    }

    /// Declares the groupings the ruleset derives, so `derivedGroup`
    /// selectors naming them resolve.
    pub(crate) fn declare_groupings(&mut self, ids: impl IntoIterator<Item = String>) {
        self.groupings.extend(ids);
    }

    /// Declares the relations of the ruleset, so relationship paths walking
    /// them resolve.
    pub(crate) fn declare_relations(&mut self, ids: impl IntoIterator<Item = String>) {
        self.relations.extend(ids);
    }

    /// Declares roles, so `role` selectors naming them resolve.
    pub(crate) fn declare_roles(&mut self, ids: impl IntoIterator<Item = String>) {
        self.roles.extend(ids);
    }

    /// Whether a package declares the role `id`.
    #[must_use]
    pub fn role(&self, id: &str) -> bool {
        self.roles.contains(id)
    }

    /// Whether the property `id` has a name in any type system; one without
    /// is read as a mapping states it.
    #[must_use]
    pub fn is_named(&self, id: &str) -> bool {
        self.entries
            .get(&(ConceptKind::Property, id.to_owned()))
            .is_some_and(|names| !names.is_empty())
    }

    /// Adds the object types, properties and property sets of `other`; `Err`
    /// with one that has other names here.
    pub(crate) fn adopt(&mut self, other: &Self) -> Result<(), String> {
        for (key, names) in &other.entries {
            if self.entries.get(key).is_some_and(|known| known != names) {
                return Err(key.1.clone());
            }
        }
        self.entries
            .extend(other.entries.iter().map(|(k, v)| (k.clone(), v.clone())));
        self.value_kinds.extend(
            other
                .value_kinds
                .iter()
                .map(|(k, v)| (k.clone(), v.clone())),
        );
        Ok(())
    }

    /// Declares the kind of value the property `id` states.
    pub(crate) fn declare_value_kind(&mut self, id: &str, kind: &PropertyValueKind) {
        self.value_kinds.insert(id.to_owned(), kind.clone());
    }

    /// Declares the measurement `definition`; one of its id already
    /// declared is refused.
    pub(crate) fn declare_measurement(
        &mut self,
        definition: &MeasurementDefinition,
    ) -> Result<(), ()> {
        self.measurements
            .insert(definition.id.clone(), definition.clone())
            .map_or(Ok(()), |_| Err(()))
    }

    /// The measurement `id` a definition package declares.
    #[must_use]
    pub fn measurement(&self, id: &str) -> Option<&MeasurementDefinition> {
        self.measurements.get(id)
    }

    /// Every measurement the definition packages declare, by id.
    pub fn measurements(&self) -> impl Iterator<Item = &MeasurementDefinition> {
        self.measurements.values()
    }

    /// Whether the ruleset declares the relation `id`.
    #[must_use]
    pub fn relation(&self, id: &str) -> bool {
        self.relations.contains(id)
    }

    /// The kind of value the property `property` of `set` states: a declared
    /// property's own, or what the engine derives there. `None` when only
    /// reading it tells.
    #[must_use]
    pub fn value_kind(&self, set: Option<&str>, property: &str) -> Option<PropertyValueKind> {
        match set {
            Some(axioval_ir::GROUP_SET) => Some(if property == axioval_ir::GROUP_MEMBERS {
                PropertyValueKind::Integer
            } else {
                PropertyValueKind::String
            }),
            Some(axioval_ir::CLASSIFICATION_SET) => {
                let read = ClassificationProperty::parse(property).ok()?;
                let tree = self.classifications.get(read.classification)?;
                Some(if tree.assigns_several() {
                    PropertyValueKind::StringList
                } else {
                    PropertyValueKind::String
                })
            }
            Some(axioval_ir::MEASURED_SET) => {
                let call = axioval_ir::measured::parse(property).ok()?;
                Some(if call.dimension().is_some() {
                    PropertyValueKind::Quantity
                } else {
                    PropertyValueKind::Number
                })
            }
            Some(axioval_ir::SUPPLIED_SET) => self.measurements.get(property).map(|definition| {
                if definition.dimension.is_some() {
                    PropertyValueKind::Quantity
                } else {
                    PropertyValueKind::Number
                }
            }),
            Some(set) if axioval_ir::is_derived_set(set) => None,
            _ => self.value_kinds.get(property).cloned(),
        }
    }

    /// Whether the ruleset derives the grouping `id`.
    #[must_use]
    pub fn grouping(&self, id: &str) -> bool {
        self.groupings.contains(id)
    }

    /// The classes of the declared classification `id`.
    #[must_use]
    pub fn classification(&self, id: &str) -> Option<&ClassTree> {
        self.classifications.get(id)
    }

    /// Whether `name` names something the engine derives in the reserved
    /// set `set`; `None` when `set` is not a derived set.
    #[must_use]
    pub fn derives(&self, set: &str, name: &str) -> Option<bool> {
        if set == axioval_ir::MEASURED_SET {
            return Some(crate::measured::parse(name).is_ok());
        }
        if set == axioval_ir::VALUE_SET {
            return Some(self.values.contains(name));
        }
        if set == axioval_ir::SUPPLIED_SET {
            return Some(self.measurements.contains_key(name));
        }
        if set == axioval_ir::MAPPED_SET {
            return Some(false);
        }
        if set == axioval_ir::GROUP_SET {
            return Some(name == axioval_ir::GROUP_KEY || name == axioval_ir::GROUP_MEMBERS);
        }
        if set == axioval_ir::MEMBER_SET {
            return Some(axioval_ir::measured::is_member_field(name));
        }
        if set == axioval_ir::SOURCE_SET {
            return Some(crate::derived::source_field(name).is_some());
        }
        (set == axioval_ir::CLASSIFICATION_SET).then(|| {
            ClassificationProperty::parse(name).is_ok_and(|read| {
                self.classifications
                    .get(read.classification)
                    .is_some_and(|tree| {
                        read.level
                            .is_none_or(|level| tree.is_hierarchical() && level <= tree.depth())
                    })
            })
        })
    }

    /// Whether a concept of this kind is declared.
    #[must_use]
    pub fn contains(&self, kind: ConceptKind, concept: &str) -> bool {
        self.entries.contains_key(&(kind, concept.to_owned()))
    }

    fn names(&self, kind: ConceptKind, concept: &str) -> Result<&[ExternalName], BindingError> {
        self.entries
            .get(&(kind, concept.to_owned()))
            .map(Vec::as_slice)
            .ok_or_else(|| BindingError::UnknownConcept {
                kind,
                concept: concept.to_owned(),
            })
    }
}

/// Per-run translation from package concepts to source names.
///
/// Only the engine constructs this, from the compiled plan and the evidence
/// session's declared type systems, and registers it for the duration of one
/// run. Capabilities find it in the service registry; a capability evaluated
/// directly by a trusted host without it works in raw source vocabulary.
#[derive(Clone, Debug)]
pub struct ConceptBindings {
    catalog: Arc<ConceptCatalog>,
    type_systems: BTreeMap<SourceId, Vec<Arc<str>>>,
    mappings: Arc<crate::roles::Mappings>,
}

impl ConceptBindings {
    pub(crate) fn new(
        catalog: Arc<ConceptCatalog>,
        type_systems: BTreeMap<SourceId, Vec<Arc<str>>>,
    ) -> Self {
        Self {
            catalog,
            type_systems,
            mappings: Arc::default(),
        }
    }

    /// These bindings, reading properties without names as `mappings` say.
    pub(crate) fn mapped_by(mut self, mappings: Arc<crate::roles::Mappings>) -> Self {
        self.mappings = mappings;
        self
    }

    /// Where the mapping lies that reads the property `concept` in `source`;
    /// `None` for a property with names of its own.
    pub(crate) fn mapped(
        &self,
        concept: &str,
        source: &SourceId,
    ) -> Option<Result<usize, BindingError>> {
        if !self.catalog.contains(ConceptKind::Property, concept) || self.catalog.is_named(concept)
        {
            return None;
        }
        let systems = self.type_systems.get(source).map_or(&[][..], Vec::as_slice);
        Some(
            self.mappings
                .property(concept, systems)
                .ok_or_else(|| BindingError::Unmapped {
                    property: concept.to_owned(),
                    source_id: source.clone(),
                }),
        )
    }

    /// What `source` calls a property a mapping reads there: the set and name
    /// of the one property its expression reads. `None` where it reads
    /// several or something else.
    #[must_use]
    pub fn mapped_names(&self, property: &str, source: &SourceId) -> Option<(Option<&str>, &str)> {
        use axioval_ir::contract::Expression;
        let place = self.mapped(property, source)?.ok()?;
        let mut read: Option<(Option<&str>, &str)> = None;
        let mut pending = vec![self.mappings.expression(place, property)?];
        while let Some(node) = pending.pop() {
            if let Expression::Property {
                property_set,
                property,
                ..
            } = node
            {
                let this = (property_set.as_deref(), property.as_str());
                if read.is_some_and(|before| before != this) {
                    return None;
                }
                read = Some(this);
            }
            pending.extend(node.children());
        }
        let (set, name) = read?;
        if set.is_some_and(axioval_ir::is_derived_set) {
            return None;
        }
        let set = match set {
            Some(set) if !axioval_ir::is_reserved_set(set) => {
                Some(self.property_set(set, source).ok()?)
            }
            set => set,
        };
        Some((set, self.property(name, source).ok()?))
    }

    /// The package that states the mapping at `place`.
    pub(crate) fn mapping_at(&self, place: usize) -> Option<&axioval_ir::CheckedMapping> {
        self.mappings.package_at(place)
    }

    /// Source name of an object-type concept.
    pub fn object_type(&self, concept: &str, source: &SourceId) -> Result<&str, BindingError> {
        self.bind(ConceptKind::ObjectType, concept, source)
    }

    /// Source name of a property concept.
    pub fn property(&self, concept: &str, source: &SourceId) -> Result<&str, BindingError> {
        self.bind(ConceptKind::Property, concept, source)
    }

    /// Source name of a property-set concept.
    pub fn property_set(&self, concept: &str, source: &SourceId) -> Result<&str, BindingError> {
        self.bind(ConceptKind::PropertySet, concept, source)
    }

    /// The property concept a capability reads by the name its source gives
    /// it, for a capability that must read one attribute whatever id the
    /// definition package chose (#511).
    ///
    /// It is the one property concept whose external name in a type system
    /// the source declares is `external`. No such concept, or several, is
    /// refused; never one picked.
    ///
    /// # Errors
    ///
    /// A source with no declared type system, no concept or several named
    /// `external`, or a concept that cannot bind.
    pub fn property_named(&self, external: &str, source: &SourceId) -> Result<&str, BindingError> {
        let declared = self
            .type_systems
            .get(source)
            .filter(|systems| !systems.is_empty())
            .ok_or_else(|| BindingError::UndeclaredTypeSystem(source.clone()))?;
        let named: Vec<&str> = self
            .catalog
            .entries
            .iter()
            .filter(|((kind, _), names)| {
                *kind == ConceptKind::Property
                    && names.iter().any(|name| {
                        name.name == external && declared.iter().any(|s| **s == *name.type_system)
                    })
            })
            .map(|((_, id), _)| id.as_str())
            .collect();
        match named.as_slice() {
            [id] => Ok(id),
            [] => Err(BindingError::NoConceptNamed {
                kind: ConceptKind::Property,
                name: external.to_owned(),
                type_systems: declared.iter().map(ToString::to_string).collect(),
            }),
            _ => Err(BindingError::AmbiguousName {
                kind: ConceptKind::Property,
                name: external.to_owned(),
                concepts: named.iter().map(ToString::to_string).collect(),
            }),
        }
    }

    fn bind(
        &self,
        kind: ConceptKind,
        concept: &str,
        source: &SourceId,
    ) -> Result<&str, BindingError> {
        let names = self.catalog.names(kind, concept)?;
        let declared = self
            .type_systems
            .get(source)
            .filter(|systems| !systems.is_empty())
            .ok_or_else(|| BindingError::UndeclaredTypeSystem(source.clone()))?;
        // The package contract allows at most one name per type system, but a
        // source may declare several systems, so distinct matches are possible.
        let mut matched: Vec<&str> = names
            .iter()
            .filter(|name| declared.iter().any(|system| **system == *name.type_system))
            .map(|name| name.name.as_str())
            .collect();
        matched.sort_unstable();
        matched.dedup();
        match matched.as_slice() {
            [name] => Ok(name),
            [] => Err(BindingError::Unbound {
                kind,
                concept: concept.to_owned(),
                type_systems: declared.iter().map(ToString::to_string).collect(),
            }),
            _ => Err(BindingError::Ambiguous {
                kind,
                concept: concept.to_owned(),
                names: matched.iter().map(ToString::to_string).collect(),
            }),
        }
    }
}

/// Failure to answer a type-hierarchy question conclusively.
#[derive(Clone, Debug, Error, Eq, PartialEq)]
pub enum TypeHierarchyError {
    /// The service does not cover this source.
    #[error("{}", message!("type hierarchy does not cover source `{value}`", value = _0))]
    UncoveredSource(SourceId),
    /// The type is not declared by the source's schema: for
    /// [`TypeHierarchyService::is_a`], the kind asked about, which the
    /// hierarchy cannot place and so may be anything.
    #[error("{}", message!("type `{value}` is not declared by the source schema", value = _0))]
    UnknownType(String),
    /// [`TypeHierarchyService::is_a`] was asked about an ancestor no
    /// release of the source's schema the service knows declares, for a
    /// kind it does (#449): most likely a misspelt name, so what the rule
    /// meant is unknown. A selection refuses it, as it refuses
    /// [`Self::UnknownType`]; no object of a declared kind is one of it.
    #[error("{}", message!("type `{value}` is not declared by the source schema", value = _0))]
    UnknownAncestor(String),
    /// [`TypeHierarchyService::is_a`] was asked about an ancestor the
    /// source's release does not declare while another release of the same
    /// schema does, for a kind the source's release declares (#512). The
    /// name is a real class that no object of this source can be, so a
    /// selection reads "no"; the hierarchy still says so rather than
    /// answering "no", and the run reports it once per rule and source.
    #[error("{}", message!("type `{value}` is declared by another release of the source schema only", value = _0))]
    OtherReleaseAncestor(String),
    /// The service does not say what objects of this type are.
    #[error("{}", message!("the type hierarchy does not say what `{value}` objects are", value = _0))]
    Unmapped(String),
}

/// What objects of a kind are, in source-neutral terms (#392): whether
/// they are bodies that occupy space, as an adapter maps its own
/// vocabulary. A capability needing "the physical objects" by default asks
/// this rather than naming a source's classes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ObjectNature {
    /// A physical element: built, installed or placed, occupying space
    /// (a wall, a column, furniture, a duct, a proxy element).
    Physical,
    /// A spatial element: a site, building, storey, space or spatial zone,
    /// which encloses air rather than occupying it.
    Spatial,
    /// A void another element is cut by: an opening or a recess.
    Void,
    /// A virtual element: a boundary drawn where nothing is built.
    Virtual,
    /// Anything else: groups, systems, grids, annotations, ports, types.
    Abstract,
}

impl From<ObjectNature> for ObjectKind {
    fn from(nature: ObjectNature) -> Self {
        match nature {
            ObjectNature::Physical => Self::Physical,
            ObjectNature::Spatial => Self::Spatial,
            ObjectNature::Void => Self::Void,
            ObjectNature::Virtual => Self::Virtual,
            ObjectNature::Abstract => Self::Abstract,
        }
    }
}

/// Source-declared subtype relation, used for `includeSubtypes` selection.
pub trait TypeHierarchyService: Send + Sync {
    /// Exact source snapshots this hierarchy answers for.
    // gate: reads
    fn source_snapshots(&self) -> &[SourceSnapshot];
    /// Whether `kind` is `ancestor` or one of its subtypes.
    ///
    /// A service that cannot tell refuses rather than answering "no": with
    /// [`TypeHierarchyError::UnknownType`] for a `kind` its schema does not
    /// declare (checked first), and with
    /// [`TypeHierarchyError::UnknownAncestor`] for an `ancestor` it does not
    /// declare while it declares `kind`, or
    /// [`TypeHierarchyError::OtherReleaseAncestor`] where another release
    /// of the schema declares that ancestor.
    // gate: reads
    fn is_a(&self, kind: &str, ancestor: &str) -> Result<bool, TypeHierarchyError>;
    /// What objects of `kind` are ([`ObjectNature`]). A service that does
    /// not map its vocabulary refuses, never guessing a nature.
    // gate: reads
    fn nature(&self, kind: &str) -> Result<ObjectNature, TypeHierarchyError> {
        Err(TypeHierarchyError::Unmapped(kind.to_owned()))
    }
    /// The finest [`ObjectKind`] objects of `kind` are, by which a measured
    /// value is left not evaluated for objects it is not defined for:
    /// their nature where it is none of the finer kinds (a wall is
    /// `Physical`), and `None` where `kind` leaves open which it is (a
    /// proxy may be a stair), as by default. An adapter never answers a
    /// kind its own vocabulary does not state.
    // gate: reads
    fn object_kind(&self, kind: &str) -> Result<Option<ObjectKind>, TypeHierarchyError> {
        let _ = kind;
        Ok(None)
    }
}

/// Cloneable, type-erased type-hierarchy service registered by an adapter.
///
/// A handle may hold several services over disjoint sources, as a federated
/// session does; each question goes to the service covering the source. What
/// objects of a kind are is a fact of the source's schema, so each service is
/// asked it once per kind: a measured value defined for some kinds asks it of
/// every object.
#[derive(Clone)]
pub struct TypeHierarchyServiceHandle {
    members: Arc<[Arc<Member>]>,
    snapshots: Arc<[SourceSnapshot]>,
}

/// One service of a handle, with what it answered of each kind.
struct Member {
    service: Arc<dyn TypeHierarchyService>,
    natures: Answered<ObjectNature>,
    kinds: Answered<Option<ObjectKind>>,
}

/// A service's answers by kind, refusals included.
struct Answered<T>(RwLock<HashMap<String, Result<T, TypeHierarchyError>>>);

impl<T: Copy> Answered<T> {
    fn new() -> Self {
        Self(RwLock::default())
    }

    fn of(
        &self,
        kind: &str,
        ask: impl FnOnce() -> Result<T, TypeHierarchyError>,
    ) -> Result<T, TypeHierarchyError> {
        let known = self.0.read().unwrap_or_else(PoisonError::into_inner);
        if let Some(answer) = known.get(kind) {
            return answer.clone();
        }
        drop(known);
        let answer = ask();
        self.0
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(kind.to_owned(), answer.clone());
        answer
    }
}

impl TypeHierarchyServiceHandle {
    /// Wraps a trusted hierarchy service.
    #[must_use]
    pub fn new(service: Arc<dyn TypeHierarchyService>) -> Self {
        let snapshots = service.source_snapshots().into();
        Self {
            members: Arc::from([Arc::new(Member {
                service,
                natures: Answered::new(),
                kinds: Answered::new(),
            })]),
            snapshots,
        }
    }

    /// One handle answering from each of `handles` for its own sources.
    pub(crate) fn federated(handles: &[&Self]) -> Self {
        Self {
            members: handles
                .iter()
                .flat_map(|handle| handle.members.iter().cloned())
                .collect(),
            snapshots: handles
                .iter()
                .flat_map(|handle| handle.snapshots.iter().cloned())
                .collect(),
        }
    }

    /// The service covering `source`.
    fn covering(&self, source: &SourceId) -> Result<&Member, TypeHierarchyError> {
        self.members
            .iter()
            .find(|member| {
                member
                    .service
                    .source_snapshots()
                    .iter()
                    .any(|snapshot| snapshot.source() == source)
            })
            .map(|member| &**member)
            .ok_or_else(|| TypeHierarchyError::UncoveredSource(source.clone()))
    }

    /// Answers for one object's source, refusing sources the service does not cover.
    pub fn is_a(
        &self,
        source: &SourceId,
        kind: &str,
        ancestor: &str,
    ) -> Result<bool, TypeHierarchyError> {
        self.covering(source)?.service.is_a(kind, ancestor)
    }

    /// What objects of `kind` in `source` are, refusing sources the
    /// service does not cover.
    ///
    /// # Errors
    ///
    /// An uncovered source, an unknown type, or a service that does not
    /// map its vocabulary.
    pub fn nature(
        &self,
        source: &SourceId,
        kind: &str,
    ) -> Result<ObjectNature, TypeHierarchyError> {
        let member = self.covering(source)?;
        member.natures.of(kind, || member.service.nature(kind))
    }

    /// The finest kind objects of `kind` in `source` are, `None` where
    /// `kind` leaves it open ([`TypeHierarchyService::object_kind`]).
    ///
    /// # Errors
    ///
    /// An uncovered source or an unknown type.
    pub fn object_kind(
        &self,
        source: &SourceId,
        kind: &str,
    ) -> Result<Option<ObjectKind>, TypeHierarchyError> {
        let member = self.covering(source)?;
        member.kinds.of(kind, || member.service.object_kind(kind))
    }
}

impl SnapshotBoundService for TypeHierarchyServiceHandle {
    fn source_snapshots(&self) -> &[SourceSnapshot] {
        &self.snapshots
    }
}

/// Why a concept cannot be bound, in a report's terms: a concept no package
/// declares is a broken declaration, one the source's vocabulary cannot
/// express a fact of the package and source pairing.
#[must_use]
pub fn binding_reason(error: &BindingError) -> (axioval_ir::NotEvaluatedReason, String) {
    let reason = match error {
        BindingError::UnknownConcept { .. }
        | BindingError::NoConceptNamed { .. }
        | BindingError::AmbiguousName { .. } => axioval_ir::NotEvaluatedReason::InvalidDeclaration,
        _ => axioval_ir::NotEvaluatedReason::UnboundConcept,
    };
    (reason, error.to_string())
}

/// Builds a property request in `object`'s own source vocabulary.
///
/// Package rules reference canonical concepts, which are bound through the
/// object's declared type system first, for both the property and its
/// optional set qualifier; without [`ConceptBindings`] in `services` names
/// are the source's own. A derived set's names are the engine's or the
/// ruleset's, the same in every source, and the reserved sets bind to
/// themselves. An unbindable concept is never passed through verbatim: a
/// source asked for a name it does not use would answer "absent" and turn a
/// vocabulary gap into a violation.
///
/// # Errors
///
/// A concept that cannot be bound, or a malformed request.
pub fn bound_property_request(
    services: &crate::ServiceRegistry,
    object: &axioval_ir::ObjectId,
    set: Option<&str>,
    name: &str,
) -> Result<crate::PropertyRequest, (axioval_ir::NotEvaluatedReason, String)> {
    bind_request(services.get::<ConceptBindings>(), object, set, name)
}

/// [`bound_property_request`] with the run's bindings, if any.
pub(crate) fn bind_request(
    bindings: Option<&ConceptBindings>,
    object: &axioval_ir::ObjectId,
    set: Option<&str>,
    name: &str,
) -> Result<crate::PropertyRequest, (axioval_ir::NotEvaluatedReason, String)> {
    let invalid = |error: crate::PropertyResolutionError| {
        (
            axioval_ir::NotEvaluatedReason::InvalidDeclaration,
            error.to_string(),
        )
    };
    if let Some(derived) = set.filter(|set| axioval_ir::is_derived_set(set)) {
        return crate::PropertyRequest::try_new(object.clone(), Some(derived.to_owned()), name)
            .map_err(invalid);
    }
    let (property_set, property) = match bindings {
        None => (set.map(ToOwned::to_owned), name),
        Some(bindings) => {
            let source = &object.source;
            if let Some(mapped) = bindings.mapped(name, source) {
                mapped.map_err(|error| binding_reason(&error))?;
                return crate::PropertyRequest::try_new(
                    object.clone(),
                    Some(axioval_ir::MAPPED_SET.to_owned()),
                    name,
                )
                .map_err(invalid);
            }
            let property = bindings
                .property(name, source)
                .map_err(|error| binding_reason(&error))?;
            let property_set = set
                .map(|set| {
                    if axioval_ir::is_reserved_set(set) {
                        Ok(set.to_owned())
                    } else {
                        bindings.property_set(set, source).map(ToOwned::to_owned)
                    }
                })
                .transpose()
                .map_err(|error| binding_reason(&error))?;
            (property_set, property)
        }
    };
    crate::PropertyRequest::try_new(object.clone(), property_set, property).map_err(invalid)
}
