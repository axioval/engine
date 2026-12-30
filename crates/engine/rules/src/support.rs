//! Parameter access, property resolution and relationship traversal shared by
//! the semantic capabilities.

use axioval_engine::{
    AbsentEndPolicy, CandidateUniverse, CompiledRule, NotEvaluatedReason, ParameterDescriptor,
    ParameterType, PathSegment, PropertyResolution, PropertyResolutionError,
    PropertyResolutionServiceHandle, RelationshipSelectionError,
    RelationshipSelectionServiceHandle, RuleContext, SessionSources,
};
use axioval_ir::contract::{CategoryLevel, ParameterValue, Selector};
use axioval_ir::wording::Listed as _;
use axioval_ir::{
    Date, DateTime, Evidence, Finding, Object, ObjectId, Property, PropertyValue,
    QuantityDimension, Severity, SourceId, TemporalPrecision,
};
use std::collections::BTreeSet;

use crate::selection::{bound_property_request, property_error};

pub(crate) use axioval_engine::comparison::{
    INCOMPARABLE_DATES, MAX_DECIMALS, Tolerance, exact_f64, round_decimal, temporal_holds,
    temporal_order,
};

/// Why an object or rule could not be evaluated.
pub(crate) type Unavailable = (NotEvaluatedReason, String);

/// The origin of the local frame `source`'s geometry and object frames are
/// measured in (#372), zero unless the host measures it in one. A position
/// a rule reports is moved back into model coordinates by it.
pub(crate) fn local_origin(
    context: &RuleContext<'_>,
    source: &axioval_ir::SourceId,
) -> axioval_engine::LocalOrigin {
    context
        .services
        .get::<axioval_engine::LocalOrigins>()
        .map(|origins| origins.of(source))
        .unwrap_or_default()
}

pub(crate) fn invalid(message: impl Into<String>) -> Unavailable {
    (NotEvaluatedReason::InvalidDeclaration, message.into())
}

/// Every source the run checks, sorted.
///
/// The runtime's [`SessionSources`] lists every source of the session,
/// including one that contributes no object; a capability forming one scope
/// per source must start from these, or an empty source is never judged and
/// its silence reads as a pass. Sources the project's objects name are
/// added, so a capability evaluated without the runtime still sees them.
pub(crate) fn sources(context: &RuleContext<'_>) -> BTreeSet<SourceId> {
    let mut sources: BTreeSet<SourceId> = context
        .services
        .get::<SessionSources>()
        .map(|sources| sources.iter().cloned().collect())
        .unwrap_or_default();
    sources.extend(
        context
            .project
            .objects()
            .map(|object| object.id.source.clone()),
    );
    sources
}

/// Typed read access to a compiled rule's parameters.
pub(crate) struct Parameters<'a>(pub(crate) &'a CompiledRule);

impl<'a> Parameters<'a> {
    fn get(&self, name: &str) -> Option<&'a ParameterValue> {
        self.0.parameters.get(name)
    }

    /// A present parameter of the wrong type is a declaration error, not absence.
    fn typed<T>(
        &self,
        name: &str,
        read: impl FnOnce(&'a ParameterValue) -> Option<T>,
    ) -> Result<Option<T>, Unavailable> {
        match self.get(name) {
            None => Ok(None),
            Some(value) => read(value)
                .map(Some)
                .ok_or_else(|| invalid(message!("parameter `{name}` has the wrong type", name))),
        }
    }

    fn required<T>(name: &str, value: Option<T>) -> Result<T, Unavailable> {
        value.ok_or_else(|| invalid(message!("parameter `{name}` is required", name)))
    }

    pub(crate) fn string(&self, name: &str) -> Result<Option<&'a str>, Unavailable> {
        self.typed(name, |value| match value {
            ParameterValue::String { value }
            | ParameterValue::Enum { value }
            | ParameterValue::Reference { value } => Some(value.as_str()),
            _ => None,
        })
    }

    pub(crate) fn required_string(&self, name: &str) -> Result<&'a str, Unavailable> {
        let value = self.string(name)?;
        Self::required(name, value)
    }

    pub(crate) fn integer(&self, name: &str) -> Result<Option<i64>, Unavailable> {
        self.typed(name, |value| match value {
            ParameterValue::Integer { value } => Some(*value),
            _ => None,
        })
    }

    pub(crate) fn number(&self, name: &str) -> Result<Option<f64>, Unavailable> {
        match self.typed(name, |value| match value {
            ParameterValue::Number { value } => Some(*value),
            _ => None,
        })? {
            Some(value) if !value.is_finite() => {
                Err(invalid(message!("parameter `{name}` is not finite", name)))
            }
            other => Ok(other),
        }
    }

    pub(crate) fn date(&self, name: &str) -> Result<Option<Date>, Unavailable> {
        self.typed(name, |value| match value {
            ParameterValue::Date { value } => Some(*value),
            _ => None,
        })
    }

    pub(crate) fn date_time(&self, name: &str) -> Result<Option<DateTime>, Unavailable> {
        self.typed(name, |value| match value {
            ParameterValue::DateTime { value } => Some(*value),
            _ => None,
        })
    }

    /// The optional `precision` parameter: `day`, or none for exact.
    pub(crate) fn precision(&self) -> Result<Option<TemporalPrecision>, Unavailable> {
        match self.string("precision")? {
            None => Ok(None),
            Some("day") => Ok(Some(TemporalPrecision::Day)),
            Some(other) => Err(invalid(message!(
                "precision `{other}` is unsupported; the only precision is `day`",
                other
            ))),
        }
    }

    pub(crate) fn boolean(&self, name: &str) -> Result<Option<bool>, Unavailable> {
        self.typed(name, |value| match value {
            ParameterValue::Boolean { value } => Some(*value),
            _ => None,
        })
    }

    pub(crate) fn strings(&self, name: &str) -> Result<Option<&'a [String]>, Unavailable> {
        self.typed(name, |value| match value {
            ParameterValue::StringList { value } | ParameterValue::ReferenceList { value } => {
                Some(value.as_slice())
            }
            _ => None,
        })
    }

    pub(crate) fn selector(&self, name: &str) -> Result<Option<&'a Selector>, Unavailable> {
        self.typed(name, |value| match value {
            ParameterValue::Selector { value } => Some(value.as_ref()),
            _ => None,
        })
    }

    pub(crate) fn required_selector(&self, name: &str) -> Result<&'a Selector, Unavailable> {
        let value = self.selector(name)?;
        Self::required(name, value)
    }

    pub(crate) fn property(&self, name: &str) -> Result<Option<PropertyRef<'a>>, Unavailable> {
        self.typed(name, |value| match value {
            ParameterValue::PropertyReference {
                property,
                property_set,
            } => Some(PropertyRef {
                set: property_set.as_deref(),
                name: property.as_str(),
            }),
            _ => None,
        })
    }

    pub(crate) fn required_property(&self, name: &str) -> Result<PropertyRef<'a>, Unavailable> {
        let value = self.property(name)?;
        Self::required(name, value)
    }
}

/// A property reference: optional set qualifier and name.
#[derive(Clone, Copy)]
pub(crate) struct PropertyRef<'a> {
    pub(crate) set: Option<&'a str>,
    pub(crate) name: &'a str,
}

/// A property's name is the model's or the author's, never translated.
impl axioval_ir::wording::Shown for PropertyRef<'_> {
    fn shown_as(&self, _: Option<usize>) -> axioval_ir::wording::Raw {
        axioval_ir::wording::Verbatim(self).shown_as(None)
    }
}

impl std::fmt::Display for PropertyRef<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.set {
            Some(set) => write!(f, "{set}.{}", self.name),
            None => f.write_str(self.name),
        }
    }
}

/// How a message names the property `name` of `set`, in the names the
/// source uses: `P.Count`, or for a reserved set the kind of field it is,
/// `attribute Name`, `type attribute Name`, `material Kind`, and `material`
/// for every name the material goes by.
pub(crate) fn property_label(set: Option<&str>, name: &str) -> String {
    match set {
        Some(axioval_ir::ATTRIBUTE_SET) => message!(
            "attribute {name}",
            name = axioval_ir::wording::Verbatim(name)
        ),
        Some(axioval_ir::TYPE_ATTRIBUTE_SET) => message!(
            "type attribute {name}",
            name = axioval_ir::wording::Verbatim(name)
        ),
        Some(axioval_ir::MATERIAL_SET) if name.eq_ignore_ascii_case(axioval_ir::MATERIAL_NAMES) => {
            "material".to_owned()
        }
        Some(axioval_ir::MATERIAL_SET) => message!(
            "material {name}",
            name = axioval_ir::wording::Verbatim(name)
        ),
        Some(set) => format!("{set}.{name}"),
        None => name.to_owned(),
    }
}

/// [`property_label`] as the subject of a sentence: `property P.Count`,
/// `attribute Name`, `material`.
pub(crate) fn property_subject(set: Option<&str>, name: &str) -> String {
    match set {
        Some(
            axioval_ir::ATTRIBUTE_SET | axioval_ir::TYPE_ATTRIBUTE_SET | axioval_ir::MATERIAL_SET,
        ) => property_label(set, name),
        _ => message!("property {set}", set = property_label(set, name)),
    }
}

/// [`property_subject`] of the names `name` of `set` binds to for `object`.
pub(crate) fn bound_subject(
    context: &RuleContext<'_>,
    object: &Object,
    set: Option<&str>,
    name: &str,
) -> String {
    let (set, name) = bound_names(context, object, PropertyRef { set, name });
    property_subject(set.as_deref(), &name)
}

/// The names `property` binds to in `object`'s source: a package concept
/// by the set and property names it stands for there, so a message names
/// what the model and the rule's author call it, never a generated concept
/// id. A reference that cannot be bound keeps its own names; resolving it
/// reports why.
pub(crate) fn bound_names(
    context: &RuleContext<'_>,
    object: &Object,
    property: PropertyRef<'_>,
) -> (Option<String>, String) {
    match bound_property_request(context, object, property.set, property.name) {
        // Read by a mapping: what the source calls it there, or the property
        // the rule names.
        Ok(request) if request.property_set() == Some(axioval_ir::MAPPED_SET) => context
            .services
            .get::<axioval_engine::ConceptBindings>()
            .and_then(|bindings| bindings.mapped_names(property.name, &object.id.source))
            .map_or_else(
                || (None, property.name.to_owned()),
                |(set, name)| (set.map(ToOwned::to_owned), name.to_owned()),
            ),
        Ok(request) => (
            request.property_set().map(ToOwned::to_owned),
            request.property().to_owned(),
        ),
        Err(_) => (
            property.set.map(ToOwned::to_owned),
            property.name.to_owned(),
        ),
    }
}

/// [`property_label`] of `property` in the names it binds to for `object`.
pub(crate) fn bound_label(
    context: &RuleContext<'_>,
    object: &Object,
    property: PropertyRef<'_>,
) -> String {
    let (set, name) = bound_names(context, object, property);
    property_label(set.as_deref(), &name)
}

/// Where a number read from a property comes from, which decides what a
/// comparison of it allows.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Origin {
    /// The source states it.
    Source,
    /// The engine measured it from geometry, moved by its coordinates'
    /// rounding by no more than stated, or by what its dimension allows.
    Geometry(Option<f64>),
}

impl Origin {
    /// The origin of the property `name` of `set`, whose measurement states
    /// `rounding`.
    pub(crate) fn of(set: Option<&str>, name: &str, rounding: Option<f64>) -> Self {
        if axioval_engine::expression::from_geometry(set, name) {
            Self::Geometry(rounding)
        } else {
            Self::Source
        }
    }

    /// The unit of a value of `dimension`, marked as measured where it was.
    pub(crate) fn unit(
        self,
        dimension: Option<QuantityDimension>,
    ) -> axioval_engine::expression::Unit {
        let unit = axioval_engine::expression::Unit::of(dimension);
        match self {
            Self::Source => unit,
            Self::Geometry(None) => unit.of_measured(),
            Self::Geometry(Some(rounding)) => unit.within(rounding),
        }
    }
}

/// An exact property answer.
// Most reads answer a value: boxing it would allocate for each of them.
#[allow(clippy::large_enum_variant)]
pub(crate) enum Resolved {
    Present(Property),
    Absent(Evidence),
}

impl Resolved {
    /// How far the measurement states its value may be off, if it does.
    pub(crate) fn rounding(&self) -> Option<f64> {
        match self {
            Self::Present(property) => property.rounding,
            Self::Absent(_) => None,
        }
    }

    /// The value, or `None` when absent.
    pub(crate) fn value(&self) -> Option<&PropertyValue> {
        match self {
            Self::Present(property) => Some(&property.value),
            Self::Absent(_) => None,
        }
    }

    /// The exact evidence behind this answer.
    pub(crate) fn evidence(&self) -> Vec<Evidence> {
        match self {
            Self::Present(property) => property.evidence.iter().cloned().collect(),
            Self::Absent(evidence) => vec![evidence.clone()],
        }
    }
}

/// Resolves one property of one object exactly, in the object's own vocabulary.
pub(crate) fn resolve(
    context: &RuleContext<'_>,
    object: &Object,
    property: PropertyRef<'_>,
) -> Result<Resolved, Unavailable> {
    let Some(service) = context.services.get::<PropertyResolutionServiceHandle>() else {
        return Err((
            NotEvaluatedReason::MissingService,
            "property-resolution service is not registered".into(),
        ));
    };
    let request = bound_property_request(context, object, property.set, property.name)?;
    resolved(service.resolve(&request))
}

/// A resolution as a capability reads it.
fn resolved(
    resolution: Result<PropertyResolution, PropertyResolutionError>,
) -> Result<Resolved, Unavailable> {
    match resolution {
        Ok(PropertyResolution::Present(resolved)) => {
            Ok(Resolved::Present(resolved.into_property()))
        }
        Ok(PropertyResolution::Absent(proof)) => Ok(Resolved::Absent(proof.evidence().clone())),
        Err(error) => Err(property_error(error)),
    }
}

/// A declared relationship traversal from each anchor.
///
/// Either one `relationship` (with `direction` and `follow_chain`) or a
/// `path` of steps in the grammar [`PathSegment`] parses, walked one after
/// another: `IfcRelVoidsElement:forward` then `IfcRelFillsElement:forward`
/// goes from a wall through its openings to the doors and windows filling
/// them. A step ending in `+` is taken one or more times:
/// `IfcRelAggregates:backward+` reaches every whole above an object, and
/// `IfcRelFillsElement|IfcRelVoidsElement:backward+` every element above one
/// through its openings. Intermediate objects may be anything; the objects
/// the last step reaches are restricted to the caller's universe.
#[derive(Clone)]
pub(crate) struct Traversal {
    /// How messages name the traversal: the relationship, or the steps.
    pub(crate) relationship: String,
    steps: Vec<PathSegment>,
    follow_chain: bool,
    absent_ends: AbsentEndPolicy,
}

impl Parameters<'_> {
    /// An optional relationship traversal declared by the `relationship`,
    /// `direction`, `follow_chain`, `path` and `skip_absent_relationship_ends`
    /// parameters.
    pub(crate) fn traversal(&self) -> Result<Option<Traversal>, Unavailable> {
        let relationship = self.string("relationship")?;
        let path = self.strings("path")?;
        let follow_chain = self.boolean("follow_chain")?.unwrap_or(false);
        let steps = match (relationship, path) {
            (None, None) => return Ok(None),
            (Some(_), Some(_)) => {
                return Err(invalid("declare either `relationship` or `path`, not both"));
            }
            (Some(relationship), None) => vec![single_step(
                relationship,
                direction(self.string("direction")?)?,
            )?],
            (None, Some(path)) => {
                if self.string("direction")?.is_some() || follow_chain {
                    return Err(invalid(
                        "a `path` states each step's direction and cannot follow chains",
                    ));
                }
                path_steps(path)?
            }
        };
        let absent_ends = if self.boolean("skip_absent_relationship_ends")? == Some(true) {
            AbsentEndPolicy::Skip
        } else {
            AbsentEndPolicy::Refuse
        };
        Ok(Some(Traversal::new(steps, follow_chain, absent_ends)))
    }
}

fn direction(value: Option<&str>) -> Result<&'static str, Unavailable> {
    match value {
        None | Some("forward") => Ok("forward"),
        Some("backward") => Ok("backward"),
        Some("either") => Ok("either"),
        Some(other) => Err(invalid(message!(
            "direction `{other}` is unsupported",
            other
        ))),
    }
}

/// The one step a `relationship` parameter declares, its identity taken
/// verbatim: alternatives belong in a `path` step.
fn single_step(relationship: &str, direction: &str) -> Result<PathSegment, Unavailable> {
    if relationship.contains('|') {
        return Err(invalid(
            "`relationship` names one relationship; alternatives belong in a `path` step",
        ));
    }
    let step = PathSegment::parse(&format!("{relationship}:{direction}")).map_err(invalid)?;
    match step.relationships() {
        [parsed] if parsed.as_str() == relationship.trim() => Ok(step),
        _ => Err(invalid(message!(
            "`relationship` `{relationship}` is no single relationship identity",
            relationship
        ))),
    }
}

/// The steps of a `path`, each in the grammar [`PathSegment`] parses.
fn path_steps(path: &[String]) -> Result<Vec<PathSegment>, Unavailable> {
    if path.is_empty() {
        return Err(invalid("`path` has no steps"));
    }
    path.iter()
        .map(|step| PathSegment::parse(step).map_err(invalid))
        .collect()
}

impl Traversal {
    fn new(steps: Vec<PathSegment>, follow_chain: bool, absent_ends: AbsentEndPolicy) -> Self {
        Self {
            relationship: steps
                .iter()
                .map(PathSegment::shown)
                .collect::<Vec<_>>()
                .listed(" then "),
            steps,
            follow_chain,
            absent_ends,
        }
    }

    /// The `path` of a `related` selector. A relationship end the source
    /// cannot resolve refuses the step rather than being skipped.
    pub(crate) fn path(path: &[String]) -> Result<Self, Unavailable> {
        Ok(Self::new(path_steps(path)?, false, AbsentEndPolicy::Refuse))
    }

    /// The same path walked back: its steps in reverse order, each in the
    /// other direction, so it leads from where this one ends to where it
    /// starts.
    pub(crate) fn reversed(&self) -> Self {
        let steps = self.steps.iter().rev().map(PathSegment::reversed).collect();
        Self::new(steps, self.follow_chain, self.absent_ends)
    }
}

/// Descriptors of the traversal parameters every relationship-scoped capability takes.
pub(crate) fn traversal_parameters() -> Vec<ParameterDescriptor> {
    vec![
        ParameterDescriptor::optional("relationship", ParameterType::String),
        ParameterDescriptor::optional("direction", ParameterType::String),
        ParameterDescriptor::optional("follow_chain", ParameterType::Boolean),
        ParameterDescriptor::optional("path", ParameterType::StringList),
        ParameterDescriptor::optional("skip_absent_relationship_ends", ParameterType::Boolean),
    ]
}

impl Traversal {
    /// Whether the declaration asks to follow chains of one relationship.
    pub(crate) fn follows_chain(&self) -> bool {
        self.follow_chain
    }

    /// The steps, in order.
    pub(crate) fn steps(&self) -> &[PathSegment] {
        &self.steps
    }

    /// Objects of `scope` one `step` away from `from` (with `chain`, one
    /// or more), with the service's evidence.
    fn step(
        &self,
        service: &RelationshipSelectionServiceHandle,
        step: &PathSegment,
        from: &ObjectId,
        everything: &CandidateUniverse,
        scope: &CandidateUniverse,
        chain: bool,
    ) -> Result<(BTreeSet<ObjectId>, Vec<Evidence>), Unavailable> {
        step.walk_within(service, from, everything, scope, chain, self.absent_ends)
            .map_err(refused)
    }

    /// Objects of `universe` related to `anchor`, with the completeness evidence.
    pub(crate) fn related(
        &self,
        context: &RuleContext<'_>,
        anchor: &ObjectId,
        universe: &[&Object],
    ) -> Result<(Vec<ObjectId>, Vec<Evidence>), Unavailable> {
        let universe: Vec<ObjectId> = universe.iter().map(|object| object.id.clone()).collect();
        self.related_ids(context, anchor, &universe)
    }

    /// [`Self::related`], the universe named by identity.
    pub(crate) fn related_ids(
        &self,
        context: &RuleContext<'_>,
        anchor: &ObjectId,
        universe: &[ObjectId],
    ) -> Result<(Vec<ObjectId>, Vec<Evidence>), Unavailable> {
        let universe = CandidateUniverse::try_new(universe.to_vec()).map_err(refused)?;
        self.related_within(context, anchor, &universe)
    }

    /// [`Self::related_ids`] over a universe built already: a caller
    /// relating many anchors to one universe builds it once
    /// ([`everything_universe`] for the whole project).
    pub(crate) fn related_within(
        &self,
        context: &RuleContext<'_>,
        anchor: &ObjectId,
        universe: &CandidateUniverse,
    ) -> Result<(Vec<ObjectId>, Vec<Evidence>), Unavailable> {
        let everything = everything_universe(context).map_err(refused)?;
        self.related_in(context, (anchor, true), universe, &everything)
    }

    /// [`Self::related_within`] for a selector asking many objects of every
    /// kind: one the first step is not defined for has no relatives, so it is
    /// not selected, rather than left undecided (#611).
    pub(crate) fn related_where_defined(
        &self,
        context: &RuleContext<'_>,
        anchor: &ObjectId,
        universe: &CandidateUniverse,
    ) -> Result<(Vec<ObjectId>, Vec<Evidence>), Unavailable> {
        let everything = everything_universe(context).map_err(refused)?;
        self.related_in(context, (anchor, false), universe, &everything)
    }

    /// [`Self::related_ids`], every object of the project listed already
    /// (`everything`, once per run: [`everything`]).
    pub(crate) fn related_among(
        &self,
        context: &RuleContext<'_>,
        anchor: &ObjectId,
        universe: &[ObjectId],
        everything: &[ObjectId],
    ) -> Result<(Vec<ObjectId>, Vec<Evidence>), Unavailable> {
        let universe = CandidateUniverse::try_new(universe.to_vec()).map_err(refused)?;
        let everything = CandidateUniverse::try_new(everything.to_vec()).map_err(refused)?;
        self.related_in(context, (anchor, true), &universe, &everything)
    }

    /// Objects of `universe` related to `anchor`, every step but the last
    /// passing through `everything`. Where the first step is not defined for
    /// `anchor` it is refused if the rule `asked` about that very object.
    fn related_in(
        &self,
        context: &RuleContext<'_>,
        (anchor, asked): (&ObjectId, bool),
        universe: &CandidateUniverse,
        everything: &CandidateUniverse,
    ) -> Result<(Vec<ObjectId>, Vec<Evidence>), Unavailable> {
        let service = relationship_service(context)?;
        let mut frontier = vec![anchor.clone()];
        let mut evidence = Vec::new();
        for (index, step) in self.steps.iter().enumerate() {
            let last = index + 1 == self.steps.len();
            let scope = if last { universe } else { everything };
            // One walk from the whole frontier: a closed chain is never
            // asked again from what it reached (#428).
            let chain = self.follow_chain || step.chain();
            let walked = if index == 0 && asked {
                step.walk_from_each(
                    service,
                    &frontier,
                    everything,
                    scope,
                    chain,
                    self.absent_ends,
                )
            } else {
                // From what an earlier step reached, or a selector tries: where
                // this one is not defined, it leads nowhere.
                step.walk_on_from_each(
                    service,
                    &frontier,
                    everything,
                    scope,
                    chain,
                    self.absent_ends,
                )
            };
            let (mut reached, cited) = walked.map_err(refused)?;
            evidence.extend(cited);
            // The anchor is never its own relative, even through a round trip.
            reached.remove(anchor);
            frontier = reached.into_iter().collect();
        }
        sort_evidence(&mut evidence);
        Ok((frontier, evidence))
    }

    /// The nearest `containers` above `anchor`: the steps are climbed in any
    /// order and any number of times, and the climb stops at each container
    /// it reaches, so a space nested in another space is the nearer one.
    ///
    /// An object that reaches no container is in none, exactly: every step
    /// was answered completely.
    pub(crate) fn nearest_containers(
        &self,
        context: &RuleContext<'_>,
        anchor: &ObjectId,
        containers: &BTreeSet<ObjectId>,
    ) -> Result<(BTreeSet<ObjectId>, Vec<Evidence>), Unavailable> {
        let service = relationship_service(context)?;
        let everything = everything_universe(context).map_err(refused)?;
        let mut found = BTreeSet::new();
        let mut seen = BTreeSet::from([anchor.clone()]);
        let mut frontier = vec![anchor.clone()];
        let mut evidence = Vec::new();
        while let Some(current) = frontier.pop() {
            for step in &self.steps {
                let (reached, cited) =
                    self.step(service, step, &current, &everything, &everything, false)?;
                evidence.extend(cited);
                for object in reached {
                    if containers.contains(&object) {
                        found.insert(object);
                    } else if seen.insert(object.clone()) {
                        frontier.push(object);
                    }
                }
            }
        }
        found.remove(anchor);
        sort_evidence(&mut evidence);
        Ok((found, evidence))
    }
}

/// A relationship service's refusal as the outcome a rule reports.
pub(crate) fn refused(error: RelationshipSelectionError) -> Unavailable {
    match error {
        RelationshipSelectionError::Unavailable(message) => {
            (NotEvaluatedReason::BackendUnavailable, message)
        }
        // The model does not say the object is one the relationship runs from.
        RelationshipSelectionError::NotDefined(message) => {
            (NotEvaluatedReason::IncompleteEvidence, message)
        }
        RelationshipSelectionError::OverBudget(_) => {
            (NotEvaluatedReason::ResourceLimit, error.to_string())
        }
        RelationshipSelectionError::InvalidRequest
        | RelationshipSelectionError::DuplicateCandidate => invalid(error.to_string()),
        other => (NotEvaluatedReason::InvalidEvidence, other.to_string()),
    }
}

fn relationship_service<'a>(
    context: &RuleContext<'a>,
) -> Result<&'a RelationshipSelectionServiceHandle, Unavailable> {
    context
        .services
        .get::<RelationshipSelectionServiceHandle>()
        .ok_or_else(|| {
            (
                NotEvaluatedReason::MissingService,
                "relationship-selection service is not registered".into(),
            )
        })
}

fn sort_evidence(evidence: &mut Vec<Evidence>) {
    evidence.sort_by(|a, b| (&a.source, &a.locator).cmp(&(&b.source, &b.locator)));
    evidence.dedup();
}

/// A finding of `rule` against `object`, evidence sorted and deduplicated.
pub(crate) fn finding(
    rule: &CompiledRule,
    object: &ObjectId,
    message: String,
    mut evidence: Vec<Evidence>,
    related: Vec<ObjectId>,
) -> Finding {
    evidence.sort_by(|a, b| (&a.source, &a.locator).cmp(&(&b.source, &b.locator)));
    evidence.dedup();
    Finding {
        comparison: None,
        explanation: None,
        wording: None,
        id: None,
        decision: None,
        rule_id: rule.id.clone(),
        scope: axioval_ir::Scope::Object(object.clone()),
        related: Vec::new(),
        severity: match rule.severity {
            axioval_ir::contract::Severity::Error => Severity::Error,
            axioval_ir::contract::Severity::Warning => Severity::Warning,
            axioval_ir::contract::Severity::Info => Severity::Info,
        },
        message,
        evidence,
        location: None,
        categories: Vec::new(),
    }
    .with_related(related)
}

/// How many other objects of a group a finding cites, and how many of their
/// values it names, where another finding of the rule cites the whole group:
/// a group of thousands whose members each cite all the others makes a report
/// that grows with its square (#579).
///
/// The objects a finding cites are part of its identity
/// ([`axioval_ir::finding_ids`]), and decisions are recorded against that. A
/// group of up to 21 objects is cited whole by each member, so its findings
/// keep the identities and decisions they had before. Changing the number
/// gives the findings of larger groups new identities once more.
pub(crate) const CITED: usize = 20;

/// How many others a finding cites: all where it stands for its `whole`
/// group, else the first [`CITED`].
pub(crate) fn cites(whole: bool) -> usize {
    if whole { usize::MAX } else { CITED }
}

/// The first of some things as `named`, and how many `more` there are.
pub(crate) fn and_more(named: String, more: usize) -> String {
    if more == 0 {
        named
    } else {
        message!("{named} and {more} more", named, more)
    }
}

/// The distinct `values`, told apart by their keys, as a message names them:
/// the first [`CITED`], and how many more there are.
pub(crate) fn distinct_values<K: Ord, V: std::borrow::Borrow<str>>(
    values: impl Iterator<Item = (K, V)>,
) -> String {
    use axioval_ir::wording::Listed as _;
    let mut seen = std::collections::BTreeSet::new();
    let mut named: Vec<V> = Vec::new();
    for (key, value) in values {
        if seen.insert(key) && named.len() < CITED {
            named.push(value);
        }
    }
    let more = seen.len() - named.len();
    and_more(named.listed(", "), more)
}

/// A value as a reviewer reads it in a message.
pub(crate) fn display(value: Option<&PropertyValue>) -> String {
    match value {
        None => "absent".into(),
        Some(PropertyValue::Null) => "null".into(),
        Some(PropertyValue::Boolean(value)) => value.to_string(),
        Some(PropertyValue::Integer(value)) => axioval_ir::wording::number_text(value),
        Some(PropertyValue::Decimal(value)) => axioval_ir::wording::number_text(value),
        Some(PropertyValue::Quantity { value, dimension }) => {
            axioval_ir::wording::quantity(value, dimension.unit_symbol())
        }
        Some(PropertyValue::Measured {
            lower,
            upper,
            dimension,
        }) => message!(
            "{lower} to {upper}{unit_symbol} (measured)",
            lower,
            upper,
            unit_symbol = dimension.map_or(String::new(), |dimension| message!(
                " {unit_symbol}",
                unit_symbol = dimension.unit_symbol()
            ))
        ),
        Some(PropertyValue::String(value)) => format!("`{value}`"),
        Some(PropertyValue::Date(value)) => value.to_string(),
        Some(PropertyValue::DateTime(value)) => value.to_string(),
        Some(PropertyValue::Reference(target)) => message!("a reference to {target}", target),
        Some(PropertyValue::Complex) => "a complex property".into(),
        Some(PropertyValue::List(values)) => message!(
            "[{values}]",
            values = values
                .iter()
                .map(|value| display(Some(value)))
                .collect::<Vec<_>>()
                .listed(", ")
        ),
        Some(PropertyValue::Bounded {
            lower,
            upper,
            set_point,
        }) => {
            let shown = |part: &Option<Box<PropertyValue>>| {
                part.as_deref().map(|value| display(Some(value)))
            };
            let range = match (shown(lower), shown(upper)) {
                (Some(lower), Some(upper)) => message!("from {lower} to {upper}", lower, upper),
                (Some(lower), None) => message!("from {lower}, open above", lower),
                (None, Some(upper)) => message!("up to {upper}, open below", upper),
                (None, None) => "open".to_owned(),
            };
            match shown(set_point) {
                Some(point) => message!("[range {range}, set point {point}]", range, point),
                None => message!("[range {range}]", range),
            }
        }
        Some(PropertyValue::Table(rows)) => format!(
            "{{{}}}",
            rows.iter()
                .map(|row| message!(
                    "{defining} -> {defined}",
                    defining = display(Some(&row.defining)),
                    defined = display(Some(&row.defined))
                ))
                .collect::<Vec<_>>()
                .listed(", ")
        ),
    }
}

/// Whether a value is missing in the sense of "nothing stated": absent,
/// null, blank text, or a list of nothing but such values.
pub(crate) fn undefined(value: Option<&PropertyValue>) -> bool {
    match value {
        None | Some(PropertyValue::Null) => true,
        Some(PropertyValue::String(text)) => text.trim().is_empty(),
        Some(PropertyValue::List(values)) => values.iter().all(|value| undefined(Some(value))),
        Some(_) => false,
    }
}

/// The heading a `category_property` puts before an object's findings, such
/// as `[F90] `, and the evidence it cites.
///
/// An absent, null or blank value adds no heading. A value that cannot be
/// read is an error, so the caller reports the object not evaluated rather
/// than its findings under the wrong heading.
pub(crate) fn category_prefix(
    context: &RuleContext<'_>,
    object: &Object,
    category: PropertyRef<'_>,
) -> Result<(String, Vec<Evidence>), Unavailable> {
    let resolved = resolve(context, object, category)?;
    let prefix = heading(resolved.value())
        .map(|text| message!("[{text}] ", text = axioval_ir::wording::Verbatim(text)))
        .unwrap_or_default();
    Ok((prefix, resolved.evidence()))
}

/// A category value as its heading reads: text trimmed, anything else as
/// messages show it; `None` for nothing stated.
fn heading(value: Option<&PropertyValue>) -> Option<String> {
    match value {
        value if undefined(value) => None,
        Some(PropertyValue::String(text)) => Some(text.trim().to_owned()),
        value => Some(display(value)),
    }
}

/// The nested headings a rule's `categories` put before a finding about
/// `object`, outermost first (`F90`, `Office`; the caller brackets them as
/// `[F90] [Office] `), and the evidence they
/// cite.
///
/// Each level reads its property on the object or, with a `path`, on every
/// object the path reaches: distinct values join in one heading, sorted;
/// none (absent, null, blank, or nothing reached) is `[-]`, so every level
/// keeps its place. A property or path that cannot be read is an error, so
/// the caller reports the object not evaluated rather than its finding
/// under the wrong heading. This extends [`category_prefix`], which heads
/// one property and adds nothing for no value.
pub(crate) fn category_headings(
    context: &RuleContext<'_>,
    object: &Object,
    levels: &[CategoryLevel],
) -> Result<(Vec<String>, Vec<Evidence>), Unavailable> {
    let mut headings = Vec::new();
    let mut evidence = Vec::new();
    for level in levels {
        let property = PropertyRef {
            set: level.property_set.as_deref(),
            name: &level.property,
        };
        let holders: Vec<&Object> = if level.path.is_empty() {
            vec![object]
        } else {
            let everything: Vec<&Object> = context.project.objects().collect();
            let (reached, cited) =
                Traversal::path(&level.path)?.related(context, &object.id, &everything)?;
            evidence.extend(cited);
            reached
                .iter()
                .filter_map(|id| context.project.object(id))
                .collect()
        };
        let mut values = BTreeSet::new();
        for holder in holders {
            let resolved = resolve(context, holder, property)?;
            evidence.extend(resolved.evidence());
            values.extend(heading(resolved.value()));
        }
        let text = if values.is_empty() {
            "-".to_owned()
        } else {
            values.into_iter().collect::<Vec<_>>().listed(", ")
        };
        headings.push(text);
    }
    sort_evidence(&mut evidence);
    Ok((headings, evidence))
}

/// The group an object is judged in: its source, and optionally the objects a
/// declared relationship reaches from it (a storey, a zone).
///
/// Several reached objects form one combined group; reaching none forms the
/// group of everything in the source that reaches nothing.
pub(crate) fn scope_key(
    context: &RuleContext<'_>,
    traversal: Option<&Traversal>,
    across_sources: bool,
    object: &Object,
) -> Result<(String, Vec<Evidence>), Unavailable> {
    let mut key = if across_sources {
        String::new()
    } else {
        object.id.source.to_string()
    };
    let mut evidence = Vec::new();
    if let Some(traversal) = traversal {
        let universe: Vec<&Object> = context.project.objects().collect();
        let (reached, found) = traversal.related(context, &object.id, &universe)?;
        evidence = found;
        for id in reached {
            key.push('\n');
            key.push_str(&id.to_string());
        }
    }
    Ok((key, evidence))
}

/// A value as a grouping key: text trimmed and folded as declared.
pub(crate) fn value_key(value: &PropertyValue, trim: bool, case_sensitive: bool) -> String {
    match value {
        PropertyValue::String(text) => {
            let text = if trim { text.trim() } else { text.as_str() };
            let text = if case_sensitive {
                text.to_owned()
            } else {
                text.to_lowercase()
            };
            format!("text:{text}")
        }
        // Elements keep their order; `\u{1f}` cannot occur in a key's prefix.
        PropertyValue::List(values) => format!(
            "list:{}",
            values
                .iter()
                .map(|value| value_key(value, trim, case_sensitive))
                .collect::<Vec<_>>()
                .join("\u{1f}")
        ),
        // Zoned dates beginning at one instant are one value, whichever
        // zone states them; an unzoned date equals no zoned one.
        PropertyValue::Date(date) => match date.offset_minutes() {
            None => format!("date:{date}"),
            Some(offset) => format!(
                "zoned-date:{}",
                date.days_since_epoch() * 1440 - i64::from(offset)
            ),
        },
        // One instant is one value, whichever offset states it.
        PropertyValue::DateTime(instant) => {
            let (seconds, nanoseconds) = instant.unix_instant();
            format!("instant:{seconds}.{nanoseconds:09}")
        }
        other => format!("value:{}", display(Some(other))),
    }
}

/// Whether a value is a level in decibels, which no sum, factor or mean
/// takes.
pub(crate) fn is_level(value: &PropertyValue) -> bool {
    matches!(
        value,
        PropertyValue::Quantity {
            dimension: QuantityDimension::Level,
            ..
        } | PropertyValue::Measured {
            dimension: Some(QuantityDimension::Level),
            ..
        }
    )
}

/// Whether a value is a date or a date-time.
pub(crate) fn temporal(value: &PropertyValue) -> bool {
    matches!(value, PropertyValue::Date(_) | PropertyValue::DateTime(_))
}

/// A declared quantity in canonical SI: the value and its dimension.
///
/// Units are the ones rule authors write for building checks: lengths
/// (`m`, `cm`, `mm`, `km`), areas (`m2`, `cm2`, `mm2`), volumes (`m3`,
/// `cm3`, `mm3`, `l`) and plane angles (`rad`, `deg`); `²`, `³` and `°` are
/// accepted too. Anything else is a declaration error, never a guess.
pub(crate) fn si_quantity(value: f64, unit: &str) -> Result<(f64, QuantityDimension), Unavailable> {
    use QuantityDimension::{Area, Length, PlaneAngle, Volume};
    let unit = unit
        .trim()
        .replace('²', "2")
        .replace('³', "3")
        .replace('°', "deg");
    let (scale, dimension) = match unit.as_str() {
        "m" => (1.0, Length),
        "cm" => (1e-2, Length),
        "mm" => (1e-3, Length),
        "km" => (1e3, Length),
        "m2" => (1.0, Area),
        "cm2" => (1e-4, Area),
        "mm2" => (1e-6, Area),
        "m3" => (1.0, Volume),
        "cm3" => (1e-6, Volume),
        "mm3" => (1e-9, Volume),
        "l" | "L" => (1e-3, Volume),
        "rad" => (1.0, PlaneAngle),
        "deg" => (std::f64::consts::PI / 180.0, PlaneAngle),
        other => return Err(invalid(message!("unit `{other}` is not supported", other))),
    };
    // The double nearest the decimal stated, so `950 mm` is `0.95 m`.
    let si = axioval_engine::decimal::coherent(value, scale);
    if si.is_finite() {
        Ok((si, dimension))
    } else {
        Err(invalid("quantity is not finite"))
    }
}

impl Parameters<'_> {
    /// A quantity parameter in canonical SI.
    pub(crate) fn quantity(
        &self,
        name: &str,
    ) -> Result<Option<(f64, QuantityDimension)>, Unavailable> {
        match self.typed(name, |value| match value {
            ParameterValue::Quantity { value, unit } => Some((*value, unit.as_str())),
            _ => None,
        })? {
            Some((value, unit)) => {
                si_quantity(value, unit)
                    .map(Some)
                    .map_err(|(reason, message)| {
                        (
                            reason,
                            message!("parameter `{name}`: {message}", name, message),
                        )
                    })
            }
            None => Ok(None),
        }
    }
}

/// Descriptors of the tolerance parameters numeric comparisons take.
pub(crate) fn tolerance_parameters() -> Vec<ParameterDescriptor> {
    vec![
        ParameterDescriptor::optional("tolerance", ParameterType::Number),
        ParameterDescriptor::optional("relative_tolerance", ParameterType::Number),
        ParameterDescriptor::optional("decimals", ParameterType::Integer),
    ]
}

impl Parameters<'_> {
    /// The tolerance declared by `tolerance`, `relative_tolerance` and
    /// `decimals`; exact when none is given.
    pub(crate) fn tolerance(&self) -> Result<Tolerance, Unavailable> {
        let absolute = self.number("tolerance")?;
        let relative = self.number("relative_tolerance")?;
        let decimals = match self.integer("decimals")? {
            None => None,
            Some(value) if (0..=MAX_DECIMALS).contains(&value) => {
                Some(u32::try_from(value).expect("bounded above"))
            }
            Some(_) => {
                return Err(invalid(message!(
                    "`decimals` must be between 0 and {MAX_DECIMALS}",
                    MAX_DECIMALS
                )));
            }
        };
        if absolute.is_some_and(|value| value < 0.0) {
            return Err(invalid("`tolerance` is negative"));
        }
        if relative.is_some_and(|value| !(0.0..1.0).contains(&value)) {
            return Err(invalid(
                "`relative_tolerance` must be at least 0 and below 1",
            ));
        }
        if decimals.is_some() && (absolute.is_some() || relative.is_some()) {
            return Err(invalid(
                "declare either `decimals` or a tolerance, not both",
            ));
        }
        Ok(Tolerance::new(
            absolute.unwrap_or(0.0),
            relative.unwrap_or(0.0),
            decimals,
        ))
    }
}

/// Table-valued parameters and the shared row matching.
///
/// The binder has already checked every row against the capability's
/// declared columns, so a cell of another kind here is a declaration error,
/// never "absent". Capabilities match rows with [`table::match_rows`] rather
/// than reimplementing first, most specific or all-rows semantics.
pub(crate) mod table {
    #![cfg_attr(
        not(test),
        allow(
            dead_code,
            reason = "shared helper; built-ins read only some cell kinds and selections yet"
        )
    )]

    use axioval_ir::contract::{ParameterValue, Selector, TableRow};
    use regex::{Regex, RegexBuilder};

    use super::{Parameters, Unavailable, invalid};
    use crate::selection::wildcard;

    impl<'a> Parameters<'a> {
        /// The rows of a table parameter, in declared order.
        pub(crate) fn table(&self, name: &str) -> Result<Option<Vec<Row<'a>>>, Unavailable> {
            self.typed(name, |value| match value {
                ParameterValue::Table { value } => Some(value.iter().map(Row).collect()),
                _ => None,
            })
        }
    }

    /// Typed read access to one row's cells.
    #[derive(Clone, Copy, Debug)]
    pub(crate) struct Row<'a>(pub(crate) &'a TableRow);

    impl<'a> Row<'a> {
        fn typed<T>(
            self,
            column: &str,
            read: impl FnOnce(&'a ParameterValue) -> Option<T>,
        ) -> Result<Option<T>, Unavailable> {
            match self.0.get(column) {
                None => Ok(None),
                Some(value) => read(value).map(Some).ok_or_else(|| {
                    invalid(message!(
                        "table column `{column}` has the wrong type",
                        column
                    ))
                }),
            }
        }

        /// A `string` or `textPattern` cell as written.
        pub(crate) fn text(self, column: &str) -> Result<Option<&'a str>, Unavailable> {
            self.typed(column, |value| match value {
                ParameterValue::String { value } => Some(value.as_str()),
                _ => None,
            })
        }

        /// A `textPattern` cell compiled for matching.
        pub(crate) fn pattern(
            self,
            column: &str,
            case_sensitive: bool,
        ) -> Result<Option<TextPattern>, Unavailable> {
            self.pattern_by(column, case_sensitive, TextPattern::new)
        }

        /// A `textPattern` cell compiled for matching by `compile`
        /// ([`TextPattern::new`] or [`TextPattern::kept`]).
        pub(crate) fn pattern_by(
            self,
            column: &str,
            case_sensitive: bool,
            compile: Compile,
        ) -> Result<Option<TextPattern>, Unavailable> {
            self.text(column)?
                .map(|pattern| compile(pattern, case_sensitive).map_err(invalid))
                .transpose()
        }

        pub(crate) fn reference(self, column: &str) -> Result<Option<&'a str>, Unavailable> {
            self.typed(column, |value| match value {
                ParameterValue::Reference { value } => Some(value.as_str()),
                _ => None,
            })
        }

        pub(crate) fn integer(self, column: &str) -> Result<Option<i64>, Unavailable> {
            self.typed(column, |value| match value {
                ParameterValue::Integer { value } => Some(*value),
                _ => None,
            })
        }

        pub(crate) fn number(self, column: &str) -> Result<Option<f64>, Unavailable> {
            self.typed(column, |value| match value {
                ParameterValue::Number { value } if value.is_finite() => Some(*value),
                _ => None,
            })
        }

        /// A `quantity` cell as its value and unit.
        pub(crate) fn quantity(self, column: &str) -> Result<Option<(f64, &'a str)>, Unavailable> {
            self.typed(column, |value| match value {
                ParameterValue::Quantity { value, unit } if value.is_finite() => {
                    Some((*value, unit.as_str()))
                }
                _ => None,
            })
        }

        pub(crate) fn boolean(self, column: &str) -> Result<Option<bool>, Unavailable> {
            self.typed(column, |value| match value {
                ParameterValue::Boolean { value } => Some(*value),
                _ => None,
            })
        }

        pub(crate) fn selector(self, column: &str) -> Result<Option<&'a Selector>, Unavailable> {
            self.typed(column, |value| match value {
                ParameterValue::Selector { value } => Some(value.as_ref()),
                _ => None,
            })
        }

        /// A `date` or `dateTime` cell as the property value it bounds.
        pub(crate) fn temporal(
            self,
            column: &str,
        ) -> Result<Option<axioval_ir::PropertyValue>, Unavailable> {
            self.typed(column, |value| match value {
                ParameterValue::Date { value } => Some(axioval_ir::PropertyValue::Date(*value)),
                ParameterValue::DateTime { value } => {
                    Some(axioval_ir::PropertyValue::DateTime(*value))
                }
                _ => None,
            })
        }
    }

    /// A whole-value wildcard pattern, read as `like` reads it in property
    /// selectors.
    ///
    /// Its specificity is the number of literal characters: `Office` is more
    /// specific than `Off*`, which is more specific than `*`.
    /// The patterns [`TextPattern::kept`] compiled, by their text: the
    /// case-insensitive ones first, then the case-sensitive ones.
    type Kept = [std::collections::HashMap<Box<str>, TextPattern>; 2];

    static KEPT: std::sync::LazyLock<std::sync::Mutex<Kept>> =
        std::sync::LazyLock::new(std::sync::Mutex::default);

    /// How a cell's wildcard pattern is compiled: afresh
    /// ([`TextPattern::new`]) or once ([`TextPattern::kept`]).
    pub(crate) type Compile = fn(&str, bool) -> Result<TextPattern, String>;

    /// How many compiled patterns [`TextPattern::kept`] keeps per case.
    const PATTERNS_KEPT: usize = 256;

    #[derive(Clone, Debug)]
    pub(crate) struct TextPattern {
        regex: Regex,
        literals: u32,
    }

    impl TextPattern {
        pub(crate) fn new(pattern: &str, case_sensitive: bool) -> Result<Self, String> {
            let regex = RegexBuilder::new(&wildcard(pattern)?)
                .case_insensitive(!case_sensitive)
                .build()
                .map_err(|error| message!("invalid wildcard pattern: {error}", error))?;
            let mut literals = 0_u32;
            let mut chars = pattern.chars();
            while let Some(c) = chars.next() {
                match c {
                    '*' | '?' => {}
                    '\\' => {
                        chars.next();
                        literals = literals.saturating_add(1);
                    }
                    _ => literals = literals.saturating_add(1),
                }
            }
            Ok(Self { regex, literals })
        }

        /// `pattern` compiled as [`TextPattern::new`] compiles it, kept
        /// once compiled: a rule's patterns are the same every run, so a
        /// host checking model after model compiles them once. A pattern
        /// that does not compile is refused the same way every time, and
        /// is not kept. At most [`PATTERNS_KEPT`] per case, all dropped
        /// when one more would not fit.
        pub(crate) fn kept(pattern: &str, case_sensitive: bool) -> Result<Self, String> {
            let lookup = |kept: &Kept| kept[usize::from(case_sensitive)].get(pattern).cloned();
            if let Some(found) = KEPT.lock().ok().and_then(|kept| lookup(&kept)) {
                return Ok(found);
            }
            let compiled = Self::new(pattern, case_sensitive)?;
            if let Ok(mut kept) = KEPT.lock() {
                let patterns = &mut kept[usize::from(case_sensitive)];
                if patterns.len() >= PATTERNS_KEPT {
                    patterns.clear();
                }
                patterns.insert(pattern.into(), compiled.clone());
            }
            Ok(compiled)
        }

        /// Whether `pattern` is kept ([`Self::kept`]) in either case.
        #[cfg(test)]
        pub(crate) fn is_kept(pattern: &str) -> bool {
            KEPT.lock()
                .is_ok_and(|kept| kept.iter().any(|patterns| patterns.contains_key(pattern)))
        }

        /// How many literal characters the pattern holds: none for a bare
        /// wildcard.
        pub(crate) fn literals(&self) -> u32 {
            self.literals
        }

        /// Whether `text` matches, weighted by this pattern's specificity.
        pub(crate) fn test(&self, text: &str) -> RowTest {
            if self.regex.is_match(text) {
                RowTest::Match(self.literals)
            } else {
                RowTest::NoMatch
            }
        }
    }

    /// Whether one row applies to what is being checked.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(crate) enum RowTest {
        NoMatch,
        /// It applies, with this specificity; higher is more specific.
        Match(u32),
        /// It cannot be decided, for example because a key value is unknown.
        Undecided,
    }

    impl RowTest {
        /// Two keys of one row: a mismatch decides, specificities add.
        #[must_use]
        pub(crate) fn and(self, other: Self) -> Self {
            match (self, other) {
                (Self::NoMatch, _) | (_, Self::NoMatch) => Self::NoMatch,
                (Self::Undecided, _) | (_, Self::Undecided) => Self::Undecided,
                (Self::Match(left), Self::Match(right)) => Self::Match(left.saturating_add(right)),
            }
        }
    }

    /// Which matching rows a capability wants.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(crate) enum RowSelection {
        /// The first matching row in declared order.
        First,
        /// The single matching row of highest specificity.
        MostSpecific,
        /// Every matching row, in declared order.
        All,
    }

    /// The outcome of matching rows; indices are zero-based declared positions.
    #[derive(Debug, PartialEq)]
    pub(crate) enum Matched<'r, R> {
        /// The selected rows; empty when no row matched.
        Rows(Vec<(usize, &'r R)>),
        /// A row that could change the outcome is undecided.
        Undecided,
        /// Several rows tie for the highest specificity.
        Ambiguous(Vec<usize>),
    }

    /// Matches `rows` in declared order and selects as `selection` asks.
    ///
    /// Fails closed: `First` is undecided when an undecided row precedes the
    /// first match or no row matches, `MostSpecific` and `All` whenever any
    /// row is undecided, since it might be the more specific or another
    /// matching row. A tie for the most specific row is reported, never
    /// broken by declaration order.
    pub(crate) fn match_rows<R>(
        rows: &[R],
        selection: RowSelection,
        mut test: impl FnMut(&R) -> RowTest,
    ) -> Matched<'_, R> {
        let mut matches = Vec::new();
        let mut undecided = false;
        for (index, row) in rows.iter().enumerate() {
            match test(row) {
                RowTest::NoMatch => {}
                RowTest::Undecided => undecided = true,
                RowTest::Match(specificity) => {
                    if selection == RowSelection::First {
                        return if undecided {
                            Matched::Undecided
                        } else {
                            Matched::Rows(vec![(index, row)])
                        };
                    }
                    matches.push((index, row, specificity));
                }
            }
        }
        if undecided {
            return Matched::Undecided;
        }
        if selection == RowSelection::MostSpecific {
            let Some(best) = matches.iter().map(|(_, _, specificity)| *specificity).max() else {
                return Matched::Rows(Vec::new());
            };
            matches.retain(|(_, _, specificity)| *specificity == best);
            if matches.len() > 1 {
                return Matched::Ambiguous(matches.iter().map(|(index, _, _)| *index).collect());
            }
        }
        Matched::Rows(
            matches
                .into_iter()
                .map(|(index, row, _)| (index, row))
                .collect(),
        )
    }

    #[cfg(test)]
    mod tests {
        use axioval_engine::{
            CapabilityEvaluation, CapabilityRegistry, ColumnKind, CompiledRule, NotEvaluatedReason,
            ParameterDescriptor, ParameterType, RuleCapability, RuleContext, Runtime, TableColumn,
            compile,
        };
        use axioval_ir::{DefinitionPackage, Object, ObjectId, Project, RuleSetPackage, SourceId};
        use serde_json::{Value, json};

        use super::{Matched, Row, RowSelection, RowTest, TextPattern, match_rows};
        use crate::support::{Parameters, finding};

        fn indices<R>(matched: &Matched<'_, R>) -> Vec<usize> {
            match matched {
                Matched::Rows(rows) => rows.iter().map(|(index, _)| *index).collect(),
                other => panic!("expected rows, got {:?}", discriminant(other)),
            }
        }

        fn discriminant<R>(matched: &Matched<'_, R>) -> &'static str {
            match matched {
                Matched::Rows(_) => "rows",
                Matched::Undecided => "undecided",
                Matched::Ambiguous(_) => "ambiguous",
            }
        }

        use RowTest::{Match, NoMatch, Undecided};

        #[test]
        fn first_takes_the_earliest_match_unless_an_undecided_row_precedes_it() {
            let rows = [NoMatch, Match(1), Match(5)];
            assert_eq!(
                indices(&match_rows(&rows, RowSelection::First, RowTest::clone)),
                [1]
            );
            let rows = [Match(0), Undecided];
            assert_eq!(
                indices(&match_rows(&rows, RowSelection::First, RowTest::clone)),
                [0]
            );
            let rows = [Undecided, Match(3)];
            assert_eq!(
                match_rows(&rows, RowSelection::First, RowTest::clone),
                Matched::Undecided
            );
            let rows = [NoMatch, Undecided];
            assert_eq!(
                match_rows(&rows, RowSelection::First, RowTest::clone),
                Matched::Undecided
            );
            let rows = [NoMatch, NoMatch];
            assert!(indices(&match_rows(&rows, RowSelection::First, RowTest::clone)).is_empty());
        }

        #[test]
        fn most_specific_takes_the_single_best_row_and_reports_ties() {
            let rows = [Match(0), Match(6), NoMatch, Match(3)];
            assert_eq!(
                indices(&match_rows(
                    &rows,
                    RowSelection::MostSpecific,
                    RowTest::clone
                )),
                [1]
            );
            let rows = [Match(2), Match(4), Match(4)];
            assert_eq!(
                match_rows(&rows, RowSelection::MostSpecific, RowTest::clone),
                Matched::Ambiguous(vec![1, 2])
            );
            let rows = [Match(9), Undecided];
            assert_eq!(
                match_rows(&rows, RowSelection::MostSpecific, RowTest::clone),
                Matched::Undecided
            );
            let rows: [RowTest; 0] = [];
            assert!(
                indices(&match_rows(
                    &rows,
                    RowSelection::MostSpecific,
                    RowTest::clone
                ))
                .is_empty()
            );
        }

        #[test]
        fn all_takes_every_match_in_declared_order() {
            let rows = [Match(1), NoMatch, Match(0)];
            assert_eq!(
                indices(&match_rows(&rows, RowSelection::All, RowTest::clone)),
                [0, 2]
            );
            let rows = [Match(1), Undecided];
            assert_eq!(
                match_rows(&rows, RowSelection::All, RowTest::clone),
                Matched::Undecided
            );
        }

        #[test]
        fn keys_combine_by_conjunction() {
            assert_eq!(Match(2).and(Match(3)), Match(5));
            assert_eq!(Match(2).and(NoMatch), NoMatch);
            assert_eq!(Undecided.and(NoMatch), NoMatch);
            assert_eq!(Undecided.and(Match(1)), Undecided);
        }

        #[test]
        fn text_patterns_match_the_whole_value_and_weigh_literals() {
            let office = TextPattern::new("Office", true).unwrap();
            let prefix = TextPattern::new("Off*", true).unwrap();
            let any = TextPattern::new("*", true).unwrap();
            let escaped = TextPattern::new(r"A\*?", true).unwrap();
            assert_eq!(office.test("Office"), Match(6));
            assert_eq!(office.test("Office 2"), NoMatch);
            assert_eq!(office.test("office"), NoMatch);
            assert_eq!(prefix.test("Office 2"), Match(3));
            assert_eq!(any.test(""), Match(0));
            assert_eq!(escaped.test("A*x"), Match(2));
            assert_eq!(escaped.test("Abx"), NoMatch);
            let folded = TextPattern::new("office", false).unwrap();
            assert_eq!(folded.test("OFFICE"), Match(6));
            assert!(TextPattern::new("a\\", true).is_err());
        }

        #[test]
        fn kept_patterns_match_as_compiled_ones_and_keep_their_case() {
            for _ in 0..2 {
                let sensitive = TextPattern::kept("Office*", true).unwrap();
                let folded = TextPattern::kept("Office*", false).unwrap();
                assert_eq!(sensitive.test("Office 2"), Match(6));
                assert_eq!(sensitive.test("OFFICE 2"), NoMatch);
                assert_eq!(folded.test("OFFICE 2"), Match(6));
                assert_eq!(
                    TextPattern::kept("a\\", true).unwrap_err(),
                    TextPattern::new("a\\", true).unwrap_err()
                );
            }
        }

        #[test]
        #[allow(clippy::float_cmp)]
        fn cells_read_as_their_kind_and_another_kind_is_a_declaration_error() {
            let cells: axioval_ir::contract::TableRow = serde_json::from_value(json!({
                "text": {"type": "string", "value": "Office*"},
                "reference": {"type": "reference", "value": "axioval:example.office"},
                "integer": {"type": "integer", "value": 3},
                "number": {"type": "number", "value": 0.5},
                "quantity": {"type": "quantity", "value": 10.0, "unit": "m2"},
                "boolean": {"type": "boolean", "value": true},
                "selector": {"type": "selector", "value": {"kind": "all"}},
            }))
            .unwrap();
            let row = Row(&cells);
            assert_eq!(row.text("text").unwrap(), Some("Office*"));
            assert_eq!(
                row.pattern("text", true).unwrap().unwrap().test("Office 1"),
                Match(6)
            );
            assert_eq!(
                row.reference("reference").unwrap(),
                Some("axioval:example.office")
            );
            assert_eq!(row.integer("integer").unwrap(), Some(3));
            assert_eq!(row.number("number").unwrap(), Some(0.5));
            assert_eq!(row.quantity("quantity").unwrap(), Some((10.0, "m2")));
            assert_eq!(row.boolean("boolean").unwrap(), Some(true));
            assert!(row.selector("selector").unwrap().is_some());
            assert_eq!(row.integer("absent").unwrap(), None);
            let (reason, message) = row.number("integer").unwrap_err();
            assert_eq!(reason, NotEvaluatedReason::InvalidDeclaration);
            assert_eq!(message, "table column `integer` has the wrong type");
        }

        const COLUMNS: &[TableColumn] = &[
            TableColumn::required("object_type", ColumnKind::TextPattern),
            TableColumn::required("label", ColumnKind::String),
        ];

        /// A test capability: labels each object with the most specific row
        /// whose `object_type` pattern matches its kind.
        struct Labels;
        impl RuleCapability for Labels {
            fn id(&self) -> &'static str {
                "axioval:capability.property-exists"
            }
            fn parameters(&self) -> Vec<ParameterDescriptor> {
                vec![ParameterDescriptor::required(
                    "labels",
                    ParameterType::Table(COLUMNS),
                )]
            }
            fn evaluate(
                &self,
                context: &RuleContext<'_>,
                rule: &CompiledRule,
            ) -> CapabilityEvaluation {
                let read = || -> Result<Vec<(TextPattern, &str)>, crate::support::Unavailable> {
                    let rows = Parameters(rule).table("labels")?.unwrap_or_default();
                    rows.iter()
                        .map(|row: &Row<'_>| {
                            Ok((
                                row.pattern("object_type", true)?.expect("required"),
                                row.text("label")?.expect("required"),
                            ))
                        })
                        .collect()
                };
                let rows = match read() {
                    Ok(rows) => rows,
                    Err((reason, message)) => {
                        return CapabilityEvaluation::not_evaluated(reason, message);
                    }
                };
                let mut evaluation = CapabilityEvaluation::default();
                for object in context.project.objects() {
                    match match_rows(&rows, RowSelection::MostSpecific, |(pattern, _)| {
                        pattern.test(object.kind())
                    }) {
                        Matched::Rows(found) => {
                            let message = match found.first() {
                                Some((index, (_, label))) => format!("row {index}: {label}"),
                                None => "no row".into(),
                            };
                            evaluation.push_finding(finding(
                                rule,
                                &object.id,
                                message,
                                vec![],
                                vec![],
                            ));
                        }
                        Matched::Undecided | Matched::Ambiguous(_) => evaluation
                            .push_object_not_evaluated(
                                object.id.clone(),
                                NotEvaluatedReason::InvalidDeclaration,
                                "several rows apply equally",
                            ),
                    }
                }
                evaluation
            }
        }

        fn text(value: &str) -> Value {
            json!({"default": value, "translations": {}})
        }

        fn row(pattern: &str, label: &str) -> Value {
            json!({
                "object_type": {"type": "string", "value": pattern},
                "label": {"type": "string", "value": label},
            })
        }

        #[test]
        fn a_capability_matches_the_typed_rows_a_package_declares() {
            let mut definitions: Value = serde_json::from_str(include_str!(
                "../../../../fixtures/schema-v0.1.0/definitions.json"
            ))
            .unwrap();
            definitions["definitions"]["axioval:example.property-exists"]["parameters"] = json!({
                "labels": {
                    "id": "labels",
                    "name": text("Labels"),
                    "kind": "table",
                    "required": true,
                    "allowedValues": [],
                    "columns": [
                        {"id": "label", "name": text("Label"), "kind": "string", "required": true},
                        {"id": "object_type", "name": text("Object type"), "kind": "textPattern", "required": true},
                    ],
                }
            });
            let mut ruleset: Value = serde_json::from_str(include_str!(
                "../../../../fixtures/schema-v0.1.0/ruleset.json"
            ))
            .unwrap();
            ruleset["root"]["rules"][0]["parameters"] = json!({"labels": {"type": "table", "value": [
                row("*", "anything"),
                row("Wall*", "a wall"),
                row("WallStandard", "a standard wall"),
                row("Slab?", "slab, one letter"),
                row("Sla?X", "slab, one letter"),
            ]}});
            let definitions: DefinitionPackage = serde_json::from_value(definitions).unwrap();
            let ruleset: RuleSetPackage = serde_json::from_value(ruleset).unwrap();
            let registry = || CapabilityRegistry::new().register(Labels).unwrap();
            let plan = compile(&registry(), &[definitions], &ruleset).unwrap();

            let source = SourceId::new("test", "model").unwrap();
            let object = |local: &str, kind: &str| {
                Object::new(ObjectId::new(source.clone(), local).unwrap(), kind)
            };
            let project = Project::new(vec![
                object("a", "WallStandard"),
                object("b", "WallCurved"),
                object("c", "Door"),
                object("d", "SlabX"),
            ])
            .unwrap();
            let report = Runtime::new(registry()).run(&project, plan).unwrap();
            let messages: Vec<_> = report
                .findings()
                .iter()
                .map(|finding| finding.message.as_str())
                .collect();
            assert_eq!(
                messages,
                ["row 2: a standard wall", "row 1: a wall", "row 0: anything"]
            );
            assert_eq!(report.not_evaluated().len(), 1);
        }
    }
}

/// A number or quantity as the interval it lies in, with its dimension:
/// a quantity is a point, a measured value its interval.
pub(crate) fn quantity_bounds(value: &PropertyValue) -> Option<(f64, f64, QuantityDimension)> {
    match value {
        PropertyValue::Quantity { value, dimension } => Some((*value, *value, *dimension)),
        PropertyValue::Measured {
            lower,
            upper,
            dimension: Some(dimension),
        } => Some((*lower, *upper, *dimension)),
        _ => None,
    }
}

/// Any number as the interval it lies in, with its dimension: `None` for a
/// plain number. An integer beyond 2^53, which no float states, is none.
pub(crate) fn number_bounds(
    value: &PropertyValue,
) -> Option<(f64, f64, Option<QuantityDimension>)> {
    match value {
        PropertyValue::Decimal(value) => Some((*value, *value, None)),
        PropertyValue::Integer(value) => exact_f64(*value).map(|value| (value, value, None)),
        PropertyValue::Measured {
            lower,
            upper,
            dimension: None,
        } => Some((*lower, *upper, None)),
        other => {
            quantity_bounds(other).map(|(lower, upper, dimension)| (lower, upper, Some(dimension)))
        }
    }
}

/// A bound as a finding states it: its number, or the interval it lies in,
/// whether it fails itself, and the parameter stating it.
pub(crate) type StatedBound<'a> = ((f64, f64), bool, Option<&'a str>);

/// A number `actual` held to a least and a greatest bound, as data; `None`
/// where it is no number, and without a bound.
pub(crate) fn held_to(
    compared: axioval_ir::Compared,
    actual: &PropertyValue,
    least: Option<StatedBound<'_>>,
    most: Option<StatedBound<'_>>,
) -> Option<Box<axioval_ir::Comparison>> {
    if least.is_none() && most.is_none() {
        return None;
    }
    let (lower, upper, dimension) = number_bounds(actual)?;
    let unit: Option<std::sync::Arc<str>> = dimension.map(|dimension| {
        axioval_engine::expression::Unit::of(Some(dimension))
            .to_string()
            .into()
    });
    let limit = |bound: Option<StatedBound<'_>>| match bound {
        None => Some(None),
        Some(((lower, upper), exclusive, parameter)) => {
            let amount = axioval_ir::Amount::new(lower, upper, unit.clone())?;
            Some(Some(std::sync::Arc::new(axioval_ir::Limit {
                amount,
                exclusive,
                parameter: parameter.map(Into::into),
            })))
        }
    };
    Some(Box::new(axioval_ir::Comparison {
        compared: std::sync::Arc::new(compared),
        value: axioval_ir::Amount::new(lower, upper, unit.clone())?,
        at_least: limit(least)?,
        at_most: limit(most)?,
    }))
}

/// `actual` held to `bound` by `order`: a least bound, a greatest one, or
/// both where they have to be equal; `None` where it asks for no bound.
pub(crate) fn ordered_to(
    compared: axioval_ir::Compared,
    actual: &PropertyValue,
    order: axioval_engine::comparison::Order,
    (bound, parameter): ((f64, f64), Option<&str>),
) -> Option<Box<axioval_ir::Comparison>> {
    use axioval_engine::comparison::Order as O;
    let held = |exclusive| Some((bound, exclusive, parameter));
    let (least, most) = match order {
        O::Equal => (held(false), held(false)),
        O::NotEqual => return None,
        O::GreaterOrEqual => (held(false), None),
        O::Greater => (held(true), None),
        O::LessOrEqual => (None, held(false)),
        O::Less => (None, held(true)),
    };
    held_to(compared, actual, least, most)
}

/// Why a comparison involving `value` could not be decided: a measured
/// interval is incomplete evidence, anything else invalid.
pub(crate) fn undecided_reason(values: &[&PropertyValue]) -> NotEvaluatedReason {
    if values
        .iter()
        .any(|value| matches!(value, PropertyValue::Measured { .. }))
    {
        NotEvaluatedReason::IncompleteEvidence
    } else {
        NotEvaluatedReason::InvalidEvidence
    }
}

/// The memo key of every object of the project.
#[derive(Clone, Copy, Hash, PartialEq, Eq)]
struct Everything;

/// The memo key of the project's candidate universe.
#[derive(Clone, Copy, Hash, PartialEq, Eq)]
struct EverythingUniverse;

/// Every object of the project as one candidate universe, built once per
/// run (`MeasuredMemo`) and shared by every relationship request over it:
/// a traversal from each of many objects costs what it reaches, never a
/// copy of the project per object.
pub(crate) fn everything_universe(
    context: &RuleContext<'_>,
) -> Result<CandidateUniverse, RelationshipSelectionError> {
    axioval_engine::MeasuredMemo::of(context.services, EverythingUniverse, || {
        CandidateUniverse::try_new(
            context
                .project
                .objects()
                .map(|object| object.id.clone())
                .collect(),
        )
    })
}

/// Every object of the project by identity, in the project's order, listed
/// once per run (`MeasuredMemo`): what a traversal walks through.
pub(crate) fn everything(context: &RuleContext<'_>) -> std::sync::Arc<Vec<ObjectId>> {
    axioval_engine::MeasuredMemo::of(context.services, Everything, || {
        std::sync::Arc::new(
            context
                .project
                .objects()
                .map(|object| object.id.clone())
                .collect(),
        )
    })
}

/// Refuses `object` where the measured value `value` is not defined for
/// it, for the parity references: a template reads such values, which the engine refuses
/// for an object of another kind (#501), where the replaced implementation
/// asked its service.
#[cfg(feature = "parity-reference")]
pub(crate) fn defined_for(
    context: &axioval_engine::RuleContext<'_>,
    object: &axioval_ir::Object,
    value: &str,
) -> Result<(), Unavailable> {
    use axioval_engine::TypeHierarchyError;
    use axioval_ir::measured::{MeasuredDomain, ObjectKind};
    let domain = MeasuredDomain::of(value);
    let Some(types) = context
        .services
        .get::<axioval_engine::TypeHierarchyServiceHandle>()
    else {
        return Ok(());
    };
    let (source, kind) = (&object.id.source, object.kind.as_str());
    // As the engine: a source mapping no vocabulary leaves it to the service.
    let open = |error: &TypeHierarchyError| {
        matches!(
            error,
            TypeHierarchyError::Unmapped(_) | TypeHierarchyError::UncoveredSource(_)
        )
    };
    let held = match types.object_kind(source, kind) {
        Ok(Some(own)) => domain.holds(own),
        Ok(None) => types.nature(source, kind).map_or_else(
            |error| open(&error),
            |nature| domain.may_hold(ObjectKind::from(nature)),
        ),
        Err(error) => open(&error),
    };
    if held {
        return Ok(());
    }
    Err((
        axioval_ir::NotEvaluatedReason::InvalidDeclaration,
        format!(
            "`{value}` is defined for {} only, and the object is of kind `{kind}`",
            domain.described()
        ),
    ))
}
