//! Roles, and the mappings that recognise them (ADR 0010).
//!
//! A rule names a role, such as a load-bearing wall, and never how a model
//! states one. The vocabulary that declares the role names no format either.
//! Whoever checks supplies mappings beside the models
//! ([`crate::ExecutionPlan::supply_mapping`]): definition packages that say,
//! for the type systems they speak of, by a selector which objects have a
//! role and by an expression how a property is read. They apply in the order
//! supplied: the format's, an office's, a project's.
//!
//! The runtime derives the objects of every role its rules name once, before
//! any rule runs, as it does classes. A role is decided by three-valued
//! truth like any selector, and a source no mapping states it for leaves the
//! rules naming it open, never passed. So does a source that only leaves
//! unsaid what the role rests on, where no object has it ([`silences`]).

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::{Arc, OnceLock};

use axioval_ir::contract::{DefinitionPackage, MappingDefinition, RoleDefinition, Selector};
use axioval_ir::measured::ObjectKind;
use axioval_ir::wording::Listed as _;
use axioval_ir::{
    CheckedMapping, NotEvaluatedReason, Object, ObjectId, Project, RoleCount, Scope, SourceId,
    WithoutRole,
};
use serde::Serialize;
use serde_json::Value;

use crate::concepts::{ConceptCatalog, ObjectNature, TypeHierarchyServiceHandle};
use crate::expression::DeclaredTypes;
use crate::format::conforming_definitions;
use crate::{
    CapabilityEvaluation, CompiledRule, EngineError, OutcomeRefiner, RuleContext, SelectorVerdict,
    ServiceRegistry,
};

/// The locator prefix of the evidence that an object has a role:
/// `axioval:role;id=<role>;mapping=<package>@<version>`.
pub const ROLE_LOCATOR_PREFIX: &str = "axioval:role";

/// What follows a role's id where the mappings' own words for it are meant,
/// without its narrower roles. A role id never holds it in a package.
pub(crate) const OWN: &str = "#own";

/// How many reasons and examples a count of roles names.
const REASONS: usize = 3;

/// What the mappings' own words for `role` go by.
pub(crate) fn own(role: &str) -> String {
    format!("{role}{OWN}")
}

/// Each source's declared type systems.
pub(crate) type TypeSystems = BTreeMap<SourceId, Vec<Arc<str>>>;

/// One mapping of a supplied package.
#[derive(Clone, Debug, PartialEq)]
struct Layer {
    /// The place of its package in [`Mappings::packages`].
    package: usize,
    mapping: MappingDefinition,
}

impl Layer {
    fn speaks_of(&self, systems: &[Arc<str>]) -> bool {
        self.mapping
            .type_systems
            .iter()
            .any(|spoken| systems.iter().any(|system| **system == **spoken))
    }
}

/// The mappings supplied for a run, in the order they apply, and the roles
/// the rulesets' packages declare.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mappings {
    roles: BTreeMap<String, RoleDefinition>,
    packages: Vec<CheckedMapping>,
    layers: Vec<Layer>,
}

impl Mappings {
    /// No mappings yet, for a run whose rulesets' packages declare `roles`.
    pub(crate) fn declared(roles: BTreeMap<String, RoleDefinition>) -> Self {
        Self {
            roles,
            ..Self::default()
        }
    }

    /// The roles the rulesets' packages declare, by id.
    #[must_use]
    pub fn roles(&self) -> &BTreeMap<String, RoleDefinition> {
        &self.roles
    }

    /// The packages supplied, in the order they apply.
    #[must_use]
    pub fn packages(&self) -> &[CheckedMapping] {
        &self.packages
    }

    /// The broader roles of `role`, its own left out.
    fn broader(&self, role: &str) -> BTreeSet<&str> {
        let mut found = BTreeSet::new();
        let mut pending = vec![role];
        while let Some(next) = pending.pop() {
            for broader in self.roles.get(next).into_iter().flat_map(|r| &r.kind_of) {
                if found.insert(broader.as_str()) {
                    pending.push(broader);
                }
            }
        }
        found
    }

    /// The roles that are directly a kind of `role`.
    fn narrower<'s>(&'s self, role: &'s str) -> impl Iterator<Item = &'s str> {
        self.roles
            .values()
            .filter(move |known| known.kind_of.iter().any(|broader| broader == role))
            .map(|known| known.id.as_str())
    }

    /// Adds the mappings of `package`, checked against what the rulesets
    /// declare: the concepts of the run gain the package's own, and
    /// `types` theirs.
    pub(crate) fn supply(
        &mut self,
        package: &DefinitionPackage,
        concepts: &mut ConceptCatalog,
        types: &mut DeclaredTypes,
    ) -> Result<(), EngineError> {
        let id = &package.package.id;
        let invalid = |detail: String| EngineError::InvalidMapping {
            mapping: id.clone(),
            detail,
        };
        let normal = conforming_definitions(package)?;
        if package.mappings.is_empty() {
            return Err(invalid("the package has no mappings".into()));
        }
        if self.packages.iter().any(|known| known.id == *id) {
            return Err(invalid("the package is supplied twice".into()));
        }
        if let Some(property) = package
            .properties
            .values()
            .find(|property| property.external_names.is_empty())
        {
            return Err(invalid(message!(
                "it declares the property `{property}` without a name in any type system, which only a mapping can read",
                property = property.id
            )));
        }
        // What the package may name: its own concepts, and roles that some
        // package declares or a mapping states.
        let mut own = crate::compiler::concepts_of([package].into_iter())?;
        own.declare_roles(self.roles.keys().cloned());
        for mapping in self.layers.iter().map(|layer| &layer.mapping) {
            own.declare_roles(mapping.roles.keys().cloned());
        }
        for mapping in &package.mappings {
            own.declare_roles(mapping.roles.keys().cloned());
        }
        concepts.adopt(&own).map_err(|concept| {
            invalid(message!(
                "it gives `{concept}` other names than a package before it",
                concept
            ))
        })?;
        let vocabulary = crate::expression_binding::PackageVocabulary::new(&own, package);
        types.extend(&vocabulary.declared_types());
        let mut layers = Vec::new();
        for mapping in &package.mappings {
            let mut mapping = mapping.clone();
            for (role, stated) in &mut mapping.roles {
                let place = message!("its role `{role}`", role);
                vocabulary
                    .check_selector(&place, &stated.selector)
                    .map_err(|error| invalid(said(&place, &error)))?;
                if !stated.selector.rule_references().is_empty() {
                    return Err(invalid(message!(
                        "{place} reads a rule's outcome; roles are told before any rule runs",
                        place
                    )));
                }
                let broader = self.broader(role);
                stated.selector = own_words(&stated.selector, &broader)
                    .ok_or_else(|| invalid(message!("{place} cannot be read", place)))?;
            }
            for (property, stated) in &mapping.properties {
                if concepts.is_named(property) {
                    return Err(invalid(message!(
                        "it states `{property}`, which has names of its own",
                        property
                    )));
                }
                vocabulary
                    .check_value(
                        property,
                        &stated.expression,
                        &types.property(None, property),
                    )
                    .map_err(|error| {
                        invalid(said(
                            &message!("its property `{property}`", property),
                            &error,
                        ))
                    })?;
            }
            layers.push(Layer {
                package: self.packages.len(),
                mapping,
            });
        }
        let before = self.layers.len();
        self.layers.extend(layers);
        if let Some(cycle) = self.cycle() {
            self.layers.truncate(before);
            return Err(invalid(message!(
                "the roles {cycle} are recognised by one another",
                cycle = cycle
            )));
        }
        self.packages.push(CheckedMapping {
            id: id.clone(),
            version: package.package.version.clone(),
            schema_version: package.schema_version.clone(),
            digest: normal.digest(),
        });
        Ok(())
    }

    /// The entries for `role` in a source of the type systems `systems`, the
    /// one that decides first, up to the first that replaces those before it.
    fn entries<'s>(
        &'s self,
        role: &'s str,
        systems: &'s [Arc<str>],
    ) -> impl Iterator<Item = (&'s Layer, &'s Selector)> {
        let mut decided = false;
        self.layers
            .iter()
            .rev()
            .filter(move |layer| layer.speaks_of(systems))
            .filter_map(move |layer| Some((layer, layer.mapping.roles.get(role)?)))
            .take_while(move |(_, stated)| {
                let before = decided;
                decided = decided || !stated.adds;
                !before
            })
            .map(|(layer, stated)| (layer, &stated.selector))
    }

    /// The nodes the objects of `node` are told from: a role, or its own
    /// words ([`OWN`]).
    fn needs(&self, node: &str) -> BTreeSet<String> {
        match node.strip_suffix(OWN) {
            Some(role) => self
                .layers
                .iter()
                .filter_map(|layer| layer.mapping.roles.get(role))
                .flat_map(|stated| named(&stated.selector))
                .collect(),
            None => std::iter::once(own(node))
                .chain(self.narrower(node).map(str::to_owned))
                .collect(),
        }
    }

    /// `nodes` and everything they are told from, each after what it needs;
    /// `Err` with the nodes of a cycle.
    fn ordered(&self, nodes: impl IntoIterator<Item = String>) -> Result<Vec<String>, Vec<String>> {
        fn visit(
            mappings: &Mappings,
            node: String,
            path: &mut Vec<String>,
            ordered: &mut Vec<String>,
        ) -> Result<(), Vec<String>> {
            if ordered.contains(&node) {
                return Ok(());
            }
            if let Some(start) = path.iter().position(|seen| *seen == node) {
                return Err(path[start..].to_vec());
            }
            path.push(node.clone());
            for needed in mappings.needs(&node) {
                visit(mappings, needed, path, ordered)?;
            }
            path.pop();
            ordered.push(node);
            Ok(())
        }
        let mut ordered = Vec::new();
        for node in nodes {
            visit(self, node, &mut Vec::new(), &mut ordered)?;
        }
        Ok(ordered)
    }

    /// The roles that recognise one another in a cycle, if any do.
    fn cycle(&self) -> Option<String> {
        let stated = self
            .layers
            .iter()
            .flat_map(|layer| layer.mapping.roles.keys().cloned());
        let cycle = self.ordered(stated).err()?;
        let mut roles: Vec<String> = Vec::new();
        for node in cycle {
            let role = format!("`{}`", node.trim_end_matches(OWN));
            if !roles.contains(&role) {
                roles.push(role);
            }
        }
        Some(roles.listed(", "))
    }

    /// The expression that reads the property `property` in a source of the
    /// type systems `systems`, by the place of its mapping.
    pub(crate) fn property(&self, property: &str, systems: &[Arc<str>]) -> Option<usize> {
        self.layers
            .iter()
            .enumerate()
            .rev()
            .find(|(_, layer)| {
                layer.speaks_of(systems) && layer.mapping.properties.contains_key(property)
            })
            .map(|(place, _)| place)
    }

    /// Every property expression, by the name [`mapped_name`] gives it.
    pub(crate) fn expressions(
        &self,
    ) -> impl Iterator<Item = (String, &axioval_ir::contract::Expression)> {
        self.layers.iter().enumerate().flat_map(|(place, layer)| {
            layer
                .mapping
                .properties
                .iter()
                .map(move |(property, stated)| (mapped_name(place, property), &stated.expression))
        })
    }

    /// The expression by which the mapping at `place` reads `property`.
    pub(crate) fn expression(
        &self,
        place: usize,
        property: &str,
    ) -> Option<&axioval_ir::contract::Expression> {
        let stated = self.layers.get(place)?.mapping.properties.get(property)?;
        Some(&stated.expression)
    }

    /// The package that states the mapping at `place`.
    pub(crate) fn package_at(&self, place: usize) -> Option<&CheckedMapping> {
        self.packages.get(self.layers.get(place)?.package)
    }

    /// What the mappings state of `role`, of each narrower one and of every
    /// role these are told by, for what reads their words.
    pub(crate) fn stated(&self) -> impl Iterator<Item = (&str, &Selector)> {
        self.layers.iter().flat_map(|layer| {
            layer
                .mapping
                .roles
                .iter()
                .map(|(role, stated)| (role.as_str(), &stated.selector))
        })
    }

    /// Every role that is declared or stated, with the nodes it is told
    /// from.
    pub(crate) fn reads(&self) -> BTreeMap<String, BTreeSet<String>> {
        self.roles
            .keys()
            .map(String::as_str)
            .chain(self.stated().map(|(role, _)| role))
            .map(|role| (role.to_owned(), self.needs(role)))
            .collect()
    }

    /// Whether no mapping is supplied.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.layers.is_empty()
    }
}

/// What is wrong with `place` of a mapping: the refusals of rules, without
/// the rule they name.
fn said(place: &str, error: &EngineError) -> String {
    match error {
        EngineError::InvalidExpression { detail, .. }
        | EngineError::InvalidSelector { detail, .. }
        | EngineError::InvalidMeasured { detail, .. } => {
            message!("{place}: {detail}", place, detail)
        }
        EngineError::UnknownConcept { concept, .. } => {
            message!(
                "{place} names `{concept}`, which the package does not declare",
                place,
                concept
            )
        }
        other => message!("{place}: {detail}", place, detail = other),
    }
}

/// The name the property `property` of the mapping at `place` goes by among
/// the run's derived values: none a ruleset may give one.
pub(crate) fn mapped_name(place: usize, property: &str) -> String {
    format!("{}/{place}/{property}", axioval_ir::MAPPED_SET)
}

/// The roles `value` names wherever a selector may stand in it.
pub(crate) fn named(value: &impl serde::Serialize) -> BTreeSet<String> {
    fn walk(value: &Value, found: &mut BTreeSet<String>) {
        match value {
            Value::Object(fields) => {
                if fields.get("kind").and_then(Value::as_str) == Some("role") {
                    found.extend(
                        fields
                            .get("role")
                            .and_then(Value::as_str)
                            .map(str::to_owned),
                    );
                }
                fields.values().for_each(|field| walk(field, found));
            }
            Value::Array(items) => items.iter().for_each(|item| walk(item, found)),
            _ => {}
        }
    }
    let mut found = BTreeSet::new();
    if let Ok(value) = serde_json::to_value(value) {
        walk(&value, &mut found);
    }
    found
}

/// Whether a selector in `value` asks for a neutral kind of object.
pub(crate) fn asks_for_kind(value: &impl serde::Serialize) -> bool {
    fn walk(value: &Value) -> bool {
        match value {
            Value::Object(fields) => {
                fields.get("kind").and_then(Value::as_str) == Some("objectKind")
                    || fields.values().any(walk)
            }
            Value::Array(items) => items.iter().any(walk),
            _ => false,
        }
    }
    serde_json::to_value(value).is_ok_and(|value| walk(&value))
}

/// `selector` with each of the roles `broader` read as the mappings state it
/// themselves: a wall that bears load is told among the walls, which it
/// belongs to.
fn own_words(selector: &Selector, broader: &BTreeSet<&str>) -> Option<Selector> {
    fn walk(value: &mut Value, broader: &BTreeSet<&str>) {
        match value {
            Value::Object(fields) => {
                if fields.get("kind").and_then(Value::as_str) == Some("role")
                    && let Some(Value::String(role)) = fields.get_mut("role")
                    && broader.contains(role.as_str())
                {
                    role.push_str(OWN);
                }
                fields.values_mut().for_each(|field| walk(field, broader));
            }
            Value::Array(items) => items.iter_mut().for_each(|item| walk(item, broader)),
            _ => {}
        }
    }
    let mut value = serde_json::to_value(selector).ok()?;
    walk(&mut value, broader);
    serde_json::from_value(value).ok()
}

/// What the source of `object` does not state, where `selector` leaves it out
/// for that reason alone: it is undecided under [`Selector::Certain`].
pub(crate) fn unsaid(
    refiner: &dyn OutcomeRefiner,
    context: &RuleContext<'_>,
    selector: &Selector,
    object: &Object,
) -> Option<String> {
    let certain = Selector::Certain {
        operand: Box::new(selector.clone()),
    };
    match refiner.evaluate_selector(context, &certain, object) {
        SelectorVerdict::Undecided(_, why) => Some(why),
        _ => None,
    }
}

/// The sources where `rule`, whose selector names a role, selects nothing
/// and leaves objects out only because the source does not state something,
/// with what to say of each (#708). A source is passed over where the rule
/// selects an object or cannot decide one, or where `evaluation` says already
/// that it was not evaluated.
pub(crate) fn silences(
    refiner: &dyn OutcomeRefiner,
    context: &RuleContext<'_>,
    rule: &CompiledRule,
    evaluation: &CapabilityEvaluation,
) -> Vec<(SourceId, String)> {
    if named(&rule.selector).is_empty() {
        return Vec::new();
    }
    let mut open: BTreeMap<&SourceId, Vec<&Object>> = BTreeMap::new();
    let mut spoken: BTreeSet<&SourceId> = BTreeSet::new();
    for outcome in evaluation.not_evaluated_outcomes() {
        match outcome.scope() {
            Scope::Project => return Vec::new(),
            Scope::Source(source) => {
                spoken.insert(source);
            }
            Scope::Object(_) => {}
        }
    }
    for object in context.project.objects() {
        let source = &object.id.source;
        if spoken.contains(source) {
            continue;
        }
        match refiner.evaluate_selector(context, &rule.selector, object) {
            SelectorVerdict::NoMatch(_) => open.entry(source).or_default().push(object),
            _ => {
                spoken.insert(source);
            }
        }
    }
    open.retain(|source, _| !spoken.contains(source));
    open.into_iter()
        .filter_map(|(source, objects)| {
            let mut unsaid = objects.into_iter().filter_map(|object| {
                let why = unsaid(refiner, context, &rule.selector, object)?;
                Some((&object.id, why))
            });
            let mut first = unsaid.next()?;
            let mut count = 1;
            for next in unsaid {
                count += 1;
                if next.0 < first.0 {
                    first = next;
                }
            }
            let why = first.1;
            Some((
                source.clone(),
                message!(
                    "no object is selected; {count} object(s) are left out only because the source does not state something: {why}",
                    count,
                    why
                ),
            ))
        })
        .collect()
}

/// What a role is for one object, where it is not surely not one.
#[derive(Clone, Debug, PartialEq)]
enum Told {
    /// It has the role, as the package at this place says.
    Has(usize),
    /// It cannot be told, and why.
    Open(NotEvaluatedReason, String),
}

/// The objects of one role, or of its own words.
#[derive(Clone, Debug, Default, PartialEq)]
struct Table {
    objects: HashMap<ObjectId, Told>,
    /// The sources no mapping states it for: an object there not in
    /// `objects` is open.
    unstated: BTreeSet<SourceId>,
    /// The objects that do not have it only because their source does not
    /// state something, and what.
    silent: HashMap<ObjectId, String>,
}

/// Every object's roles in a run, derived before any rule runs.
#[derive(Debug, Default)]
pub struct Roles {
    mappings: Arc<Mappings>,
    /// By role, and by a role's own words.
    tables: BTreeMap<String, OnceLock<Table>>,
    kinds: OnceLock<HashMap<ObjectId, ObjectKind>>,
}

impl Roles {
    /// Room for the objects of `named` and of all they are told from.
    pub(crate) fn of(mappings: Arc<Mappings>, named: BTreeSet<String>) -> Self {
        // A cycle is refused where a mapping is supplied.
        let nodes = mappings.ordered(named).unwrap_or_default();
        Self {
            tables: nodes
                .into_iter()
                .map(|node| (node, OnceLock::new()))
                .collect(),
            mappings,
            kinds: OnceLock::new(),
        }
    }

    /// Whether no rule names a role.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.tables.is_empty()
    }

    /// Whether `object` has `role`; an error gives the reason it cannot be
    /// told. `Ok(Some(…))` names the package that says so.
    ///
    /// # Errors
    ///
    /// No mapping states the role for the object's source, or what it reads
    /// cannot be decided.
    pub fn has(
        &self,
        role: &str,
        object: &ObjectId,
    ) -> Result<Option<&CheckedMapping>, (NotEvaluatedReason, String)> {
        let shown = role.trim_end_matches(OWN);
        let unstated = || {
            (
                NotEvaluatedReason::UnboundConcept,
                message!(
                    "no mapping says how source `{source}` states the role `{role}`",
                    source = object.source,
                    role = shown
                ),
            )
        };
        let Some(table) = self.tables.get(role).and_then(OnceLock::get) else {
            return Err(unstated());
        };
        match table.objects.get(object) {
            Some(Told::Has(package)) => Ok(self.mappings.packages.get(*package)),
            Some(Told::Open(reason, why)) => Err((reason.clone(), why.clone())),
            None if table.unstated.contains(&object.source) => Err(unstated()),
            None => Ok(None),
        }
    }

    /// What the source of `object` does not state, where `object` does not
    /// have `role` for that reason alone.
    #[must_use]
    pub fn silence(&self, role: &str, object: &ObjectId) -> Option<&str> {
        let table = self.tables.get(role)?.get()?;
        table.silent.get(object).map(String::as_str)
    }

    /// The kind the roles of `object` state, where they agree on one.
    #[must_use]
    pub fn kind(&self, object: &ObjectId) -> Option<ObjectKind> {
        self.kinds.get()?.get(object).copied()
    }

    /// Derives every table, each after those it reads.
    pub(crate) fn derive(
        &self,
        refiner: Option<&dyn OutcomeRefiner>,
        project: &Project,
        services: &ServiceRegistry,
        systems: &TypeSystems,
    ) {
        let context = RuleContext { project, services };
        for node in self
            .mappings
            .ordered(self.tables.keys().cloned())
            .unwrap_or_default()
        {
            let table = match node.strip_suffix(OWN) {
                Some(role) => self.own(role, refiner, &context, systems),
                None => self.whole(&node, project),
            };
            if let Some(place) = self.tables.get(&node) {
                // Derived once.
                let _ = place.set(table);
            }
        }
        let _ = self.kinds.set(self.kinds_stated());
    }

    /// The objects the mappings' own words for `role` tell.
    fn own(
        &self,
        role: &str,
        refiner: Option<&dyn OutcomeRefiner>,
        context: &RuleContext<'_>,
        systems: &TypeSystems,
    ) -> Table {
        let mut table = Table::default();
        let mut by_source: BTreeMap<&SourceId, Vec<(&Layer, &Selector)>> = BTreeMap::new();
        for (source, spoken) in systems {
            let entries: Vec<_> = self.mappings.entries(role, spoken).collect();
            if entries.is_empty() {
                table.unstated.insert(source.clone());
            }
            by_source.insert(source, entries);
        }
        for object in context.project.objects() {
            let (Some(entries), Some(spoken)) = (
                by_source.get(&object.id.source),
                systems.get(&object.id.source),
            ) else {
                table.unstated.insert(object.id.source.clone());
                continue;
            };
            let named = self.named_object(role, object, spoken);
            let told = match (named, refiner) {
                (Some((_, true, package)), _) => Some(Told::Has(package)),
                (named, Some(refiner)) => {
                    // Only a mapping after the one that denies it has a say.
                    let after = named.map(|(place, _, _)| place);
                    let entries: Vec<_> = entries
                        .iter()
                        .filter(|(layer, _)| after.is_none_or(|after| self.place_of(layer) > after))
                        .collect();
                    let mut open = None;
                    let mut has = None;
                    for (layer, selector) in &entries {
                        match refiner.evaluate_selector(context, selector, object) {
                            SelectorVerdict::Match(_) => {
                                has = Some(Told::Has(layer.package));
                                break;
                            }
                            SelectorVerdict::NoMatch(_) => {}
                            SelectorVerdict::Undecided(reason, why) => {
                                open.get_or_insert(Told::Open(reason, why));
                            }
                        }
                    }
                    if has.is_none() && open.is_none() {
                        let silence = entries
                            .iter()
                            .find_map(|(_, selector)| unsaid(refiner, context, selector, object));
                        if let Some(why) = silence {
                            table.silent.insert(object.id.clone(), why);
                        }
                    }
                    has.or(open)
                }
                (_, None) => Some(Told::Open(
                    NotEvaluatedReason::MissingService,
                    "the host's outcome refiner evaluates no selectors".into(),
                )),
            };
            if let Some(told) = told {
                table.objects.insert(object.id.clone(), told);
            }
        }
        table
    }

    fn place_of(&self, layer: &Layer) -> usize {
        self.mappings
            .layers
            .iter()
            .position(|known| std::ptr::eq(known, layer))
            .unwrap_or_default()
    }

    /// Whether the last mapping that names `object` itself gives or denies
    /// it `role`: its place, which, and its package.
    fn named_object(
        &self,
        role: &str,
        object: &Object,
        systems: &[Arc<str>],
    ) -> Option<(usize, bool, usize)> {
        self.mappings
            .layers
            .iter()
            .enumerate()
            .rev()
            .filter(|(_, layer)| !layer.mapping.objects.is_empty() && layer.speaks_of(systems))
            .find_map(|(place, layer)| {
                let stated = object
                    .external_ids
                    .iter()
                    .map(|id| id.value.as_str())
                    .chain(
                        object
                            .external_ids
                            .is_empty()
                            .then_some(object.id.local_id.as_str()),
                    )
                    .find_map(|id| layer.mapping.objects.get(id))?;
                let is = |roles: &[String]| roles.iter().any(|named| named == role);
                (is(&stated.has) || is(&stated.has_not))
                    .then(|| (place, is(&stated.has), layer.package))
            })
    }

    /// The objects of `role`: those its own words tell and those of its
    /// narrower roles.
    fn whole(&self, role: &str, project: &Project) -> Table {
        let read = |node: &str| self.tables.get(node).and_then(OnceLock::get);
        let mut table = read(&own(role)).cloned().unwrap_or_default();
        let narrower: Vec<&Table> = self.mappings.narrower(role).filter_map(read).collect();
        if narrower.is_empty() {
            return table;
        }
        for object in project.objects() {
            for told in narrower
                .iter()
                .filter_map(|one| one.objects.get(&object.id))
            {
                let known = table.objects.get(&object.id);
                if matches!(told, Told::Has(_)) && !matches!(known, Some(Told::Has(_)))
                    || known.is_none() && !table.unstated.contains(&object.id.source)
                {
                    table.objects.insert(object.id.clone(), told.clone());
                }
            }
        }
        for (object, why) in narrower.iter().flat_map(|one| &one.silent) {
            table
                .silent
                .entry(object.clone())
                .or_insert_with(|| why.clone());
        }
        let objects = &table.objects;
        table
            .silent
            .retain(|object, _| !objects.contains_key(object));
        table
    }

    /// The kind each object's roles state, where all that state one agree:
    /// the finest of kinds within one another.
    fn kinds_stated(&self) -> HashMap<ObjectId, ObjectKind> {
        let mut found: HashMap<ObjectId, Option<ObjectKind>> = HashMap::new();
        for (role, table) in &self.tables {
            let kind = self.mappings.roles.get(role).and_then(|r| r.object_kind);
            let (Some(kind), Some(table)) = (kind, table.get()) else {
                continue;
            };
            for (object, told) in &table.objects {
                if !matches!(told, Told::Has(_)) {
                    continue;
                }
                found
                    .entry(object.clone())
                    .and_modify(|known| {
                        *known = known.and_then(|known| {
                            if known.is(kind) {
                                Some(known)
                            } else {
                                kind.is(known).then_some(kind)
                            }
                        });
                    })
                    .or_insert(Some(kind));
            }
        }
        found
            .into_iter()
            .filter_map(|(object, kind)| Some((object, kind?)))
            .collect()
    }

    /// What each of `roles` found in each source, by role and source.
    #[must_use]
    pub(crate) fn counts(
        &self,
        roles: impl IntoIterator<Item = String>,
        (project, sources): (&Project, &TypeSystems),
        hierarchy: Option<&TypeHierarchyServiceHandle>,
    ) -> Vec<RoleCount> {
        let mut counts = Vec::new();
        for role in roles {
            let kind = self.mappings.roles.get(&role).and_then(|r| r.object_kind);
            let differs = |object: &ObjectId| {
                let (Some(kind), Some(hierarchy), Some(object)) =
                    (kind, hierarchy, project.object(object))
                else {
                    return false;
                };
                match hierarchy.object_kind(&object.id.source, object.kind()) {
                    Ok(Some(own)) => !own.is(kind),
                    _ => false,
                }
            };
            let table = self.tables.get(&role).and_then(OnceLock::get);
            for source in sources.keys() {
                let mut why = BTreeSet::new();
                let mut other_kind = BTreeSet::new();
                let mut count = RoleCount {
                    role: role.clone(),
                    source: source.clone(),
                    stated: table.is_some_and(|table| !table.unstated.contains(source)),
                    objects: 0,
                    undecided: 0,
                    why: Vec::new(),
                    silent: 0,
                    not_stated: Vec::new(),
                    other_kind: Vec::new(),
                };
                let silent: BTreeMap<&ObjectId, &String> = table
                    .into_iter()
                    .flat_map(|table| &table.silent)
                    .filter(|(object, _)| object.source == *source)
                    .collect();
                count.silent = silent.len();
                count.not_stated = silent.into_values().take(REASONS).cloned().collect();
                for (object, told) in table
                    .into_iter()
                    .flat_map(|table| &table.objects)
                    .filter(|(object, _)| object.source == *source)
                {
                    match told {
                        Told::Has(_) => {
                            count.objects += 1;
                            if differs(object) {
                                other_kind.insert(object);
                            }
                        }
                        Told::Open(_, reason) => {
                            count.undecided += 1;
                            why.insert(reason);
                        }
                    }
                }
                count.why = why.into_iter().take(REASONS).cloned().collect();
                count.other_kind = other_kind.into_iter().take(REASONS).cloned().collect();
                counts.push(count);
            }
        }
        counts
    }

    /// The physical objects of `project` that surely have none of the roles
    /// derived, by source and kind.
    fn unrecognised<'p>(
        &self,
        project: &'p Project,
        hierarchy: Option<&TypeHierarchyServiceHandle>,
    ) -> BTreeMap<(&'p SourceId, &'p str), Vec<&'p ObjectId>> {
        let mut found: BTreeMap<(&SourceId, &str), Vec<&ObjectId>> = BTreeMap::new();
        for object in project.objects() {
            let source = &object.id.source;
            let physical = hierarchy.is_none_or(|hierarchy| {
                !matches!(
                    hierarchy.nature(source, object.kind()),
                    Ok(nature) if nature != ObjectNature::Physical
                )
            });
            let told = self
                .tables
                .values()
                .filter_map(OnceLock::get)
                .any(|table| table.objects.contains_key(&object.id));
            if physical && !told {
                found
                    .entry((source, object.kind()))
                    .or_default()
                    .push(&object.id);
            }
        }
        found
    }

    /// [`Self::unrecognised`] as a report states them, with the first of each.
    pub(crate) fn without(
        &self,
        project: &Project,
        hierarchy: Option<&TypeHierarchyServiceHandle>,
    ) -> Vec<WithoutRole> {
        self.unrecognised(project, hierarchy)
            .into_iter()
            .map(|((source, kind), objects)| WithoutRole {
                source: source.clone(),
                kind: kind.to_owned(),
                objects: objects.len(),
                examples: objects.into_iter().take(REASONS).cloned().collect(),
            })
            .collect()
    }

    /// Every object of every role derived.
    pub(crate) fn recognised(
        &self,
        project: &Project,
        hierarchy: Option<&TypeHierarchyServiceHandle>,
    ) -> Recognised {
        let roles = self.mappings.roles.keys().filter_map(|role| {
            let table = self.tables.get(role)?.get()?;
            let mut recognised = RecognisedRole {
                unstated: table.unstated.iter().cloned().collect(),
                ..RecognisedRole::default()
            };
            for (object, told) in &table.objects {
                let object = object.clone();
                match told {
                    Told::Has(package) => {
                        let mapping = self.mappings.packages.get(*package)?.id.clone();
                        let found = RecognisedObject { object, mapping };
                        recognised.objects.push(found);
                    }
                    Told::Open(reason, why) => recognised.undecided.push(UndecidedObject {
                        object,
                        reason: reason.clone(),
                        why: why.clone(),
                    }),
                }
            }
            for (object, why) in &table.silent {
                recognised.silent.push(SilentObject {
                    object: object.clone(),
                    not_stated: why.clone(),
                });
            }
            recognised.silent.sort_by(|a, b| a.object.cmp(&b.object));
            recognised.objects.sort_by(|a, b| a.object.cmp(&b.object));
            recognised.undecided.sort_by(|a, b| a.object.cmp(&b.object));
            Some((role.clone(), recognised))
        });
        Recognised {
            mappings: self.mappings.packages.clone(),
            roles: roles.collect(),
            without_role: self
                .unrecognised(project, hierarchy)
                .into_iter()
                .map(|((source, kind), objects)| UnrecognisedKind {
                    source: source.clone(),
                    kind: kind.to_owned(),
                    objects: objects.into_iter().cloned().collect(),
                })
                .collect(),
        }
    }
}

/// Which objects the mappings supplied with the models recognise, object by
/// object ([`Runtime::recognise_session`](crate::Runtime::recognise_session)).
/// As long as the model is: a report has the counts alone.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[non_exhaustive]
pub struct Recognised {
    /// The packages of mappings, in the order they apply.
    pub mappings: Vec<CheckedMapping>,
    /// By the id of each role declared.
    pub roles: BTreeMap<String, RecognisedRole>,
    /// The physical objects that surely have no role, by source and by what
    /// the source calls them.
    pub without_role: Vec<UnrecognisedKind>,
}

/// The objects of one role ([`Recognised`]).
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[non_exhaustive]
pub struct RecognisedRole {
    /// Those that have it, by identity.
    pub objects: Vec<RecognisedObject>,
    /// Those that cannot be told, by identity.
    pub undecided: Vec<UndecidedObject>,
    /// Those that do not have it only because their source does not state
    /// something, by identity.
    pub silent: Vec<SilentObject>,
    /// The sources no mapping states it for: whether an object there that is
    /// in neither list has it is not known.
    pub unstated: Vec<SourceId>,
}

/// An object that has a role ([`RecognisedRole::objects`]).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct RecognisedObject {
    /// The object.
    pub object: ObjectId,
    /// The id of the package of mappings that says so.
    pub mapping: String,
}

/// An object of which it cannot be told whether it has a role
/// ([`RecognisedRole::undecided`]).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct UndecidedObject {
    /// The object.
    pub object: ObjectId,
    /// Why, as rules report it.
    pub reason: NotEvaluatedReason,
    /// Why, in words.
    pub why: String,
}

/// An object that does not have a role only because its source does not state
/// something ([`RecognisedRole::silent`]).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct SilentObject {
    /// The object.
    pub object: ObjectId,
    /// What its source does not state, in words.
    pub not_stated: String,
}

/// The objects of one kind that have no role ([`Recognised::without_role`]).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct UnrecognisedKind {
    /// The source.
    pub source: SourceId,
    /// What the source calls them, such as `IfcBuildingElementProxy`.
    pub kind: String,
    /// All of them, by identity.
    pub objects: Vec<ObjectId>,
}
