//! Strict binding from portable schema packages to trusted executable plans.

use axioval_ir::wording::Listed as _;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

use axioval_ir::contract::{
    AggregateSource, CatalogueDefinition, ClassTree, ClassificationDefinition,
    ClassificationProperty, ColumnKind, Expression, GateCondition, GroupingDefinition, GroupingKey,
    ParameterKind, ParameterValue, RelationDefinition, RelationKey, RuleApplicability,
    RuleDefinition, RuleFolder, RuleGate, RuleInstance, Selector, TableColumnDefinition,
    TableFileColumn, TableFileReference, TableRow,
};
use axioval_ir::{CheckedDefinitions, CheckedRuleSet, DefinitionPackage, RuleId, RuleSetPackage};

use crate::concepts::{ConceptCatalog, ConceptKind};
use crate::format::{
    NormalForm, RULESET, conforming_definitions, conforming_ruleset, stated_version,
};
use crate::refinement::{RuleRefinement, validate_bands};
use crate::rule_outcomes;
use crate::{
    CapabilityRegistry, CompiledRule, DeferredRule, EngineError, ExecutionPlan,
    ParameterDescriptor, ParameterType, TableColumn,
};

/// Compiles a ruleset against its definition packages and host-controlled capabilities.
#[allow(clippy::too_many_lines)] // One pass over the ruleset, in compilation order.
pub fn compile(
    registry: &CapabilityRegistry,
    definitions: &[DefinitionPackage],
    ruleset: &RuleSetPackage,
) -> Result<ExecutionPlan, EngineError> {
    stated_version(RULESET, &ruleset.package.id, &ruleset.schema_version)?;
    let used = used_definitions(definitions, ruleset)?;
    let packages: BTreeMap<&str, &DefinitionPackage> = used
        .iter()
        .map(|used| (used.package.package.id.as_str(), used.package))
        .collect();
    let catalog = definition_catalog(ruleset, &packages)?;
    let concepts = declared_concepts(ruleset, &packages)?;
    components_once(packages.values().copied())?;
    let role_definitions = declared_roles(packages.values().copied())?;
    check_measurements(registry, &concepts)?;
    let (classifications, groupings, relations) = derivations(registry, &concepts, ruleset)?;
    let properties = vocabulary_properties(ruleset, &packages);
    let catalogues = catalogues(ruleset)?;
    let (vocabulary, values) =
        crate::expression_binding::check_values(&concepts, &properties, &catalogues, ruleset)?;
    let mut authored = Vec::new();
    flatten(&ruleset.root, &[], &mut authored);
    authored.sort_by(|(left, _), (right, _)| left.id.cmp(&right.id));
    let known: BTreeSet<&str> = authored.iter().map(|(rule, _)| rule.id.as_str()).collect();
    let disabled: BTreeSet<&str> = authored
        .iter()
        .filter(|(rule, _)| !rule.enabled)
        .map(|(rule, _)| rule.id.as_str())
        .collect();
    let mut ids = BTreeSet::new();
    let mut rules = Vec::new();
    let mut deferred = Vec::new();
    let mut refinements = BTreeMap::new();
    let mut gates = BTreeMap::new();
    let mut dependencies: BTreeMap<RuleId, BTreeSet<RuleId>> = BTreeMap::new();
    let mut recorded = BTreeSet::new();
    let mut auxiliary = BTreeSet::new();
    for (rule, folder_gates) in authored.into_iter().filter(|(rule, _)| rule.enabled) {
        if !ids.insert(rule.id.as_str()) {
            return Err(EngineError::DuplicateRule(rule.id.clone()));
        }
        let definition = catalog
            .get(rule.definition_id.as_str())
            .ok_or_else(|| EngineError::UnknownDefinition(rule.definition_id.clone()))?;
        let parameters = bind_parameters(registry, rule, definition)?;
        validate_bound(&vocabulary, registry, &rule.id, &parameters, definition)?;
        let id = RuleId::new(rule.id.clone())
            .map_err(|_| EngineError::InvalidRuleId(rule.id.clone()))?;
        let refinement = refinement(registry, &concepts, rule, &definition.capability)?;
        let dependency = rule_dependencies(rule, &folder_gates, &parameters, &refinement, &known)?;
        recorded.extend(dependency.per_object.iter().cloned());
        if rule.auxiliary {
            auxiliary.insert(id.clone());
        }
        if !dependency.whole.is_empty() {
            gates.insert(id.clone(), dependency.whole);
        }
        dependencies.insert(id.clone(), dependency.all);
        if !refinement.is_empty() {
            refinements.insert(id.clone(), refinement);
        }
        match applicability_selector(&concepts, rule)? {
            Ok(selector) => rules.push(CompiledRule {
                id,
                capability: definition.capability.clone(),
                severity: rule.severity.clone(),
                selector: gated(selector, dependency.narrowing),
                parameters,
            }),
            Err(groups) => deferred.push(DeferredRule {
                id,
                capability: definition.capability.clone(),
                reason: message!("capability `{capability}` evaluates one population; applicability names {groups} target groups", capability = definition.capability, groups),
            }),
        }
    }
    // An auxiliary rule reports only through the rules that read it, so
    // one nothing reads would hide its outcome entirely.
    if let Some(unread) = auxiliary
        .iter()
        .find(|id| !dependencies.values().any(|parents| parents.contains(*id)))
    {
        return Err(EngineError::InvalidDependency {
            rule: unread.to_string(),
            detail: "the rule is auxiliary, but no enabled rule reads its outcome, so it \
                     would never be reported"
                .into(),
        });
    }
    let rules = defer_dependents(rules, &mut deferred, &dependencies, &disabled);
    deferred.sort_by(|left, right| left.id.cmp(&right.id));
    let rules = ordered(registry, rules, &dependencies, &recorded)?;
    let package = checked_ruleset(ruleset, &used)?;
    let read = read_measurements(&concepts, ruleset, &used);
    let measurements = declared_measurements(&concepts, read);
    Ok(ExecutionPlan {
        packages: vec![package],
        rules,
        planned: None,
        deferred,
        types: Arc::new(vocabulary.declared_types()),
        concepts: Arc::new(concepts),
        refinements,
        gates,
        recorded,
        auxiliary,
        classifications,
        groupings,
        relations,
        supplied: BTreeMap::new(),
        catalogues: crate::Catalogues::declared(&catalogues),
        measurements,
        zones: crate::SuppliedZones::default(),
        values: Arc::new(values),
        mappings: Arc::new(crate::roles::Mappings::declared(role_definitions)),
        every_role: false,
        recognised: None,
        dependencies,
    })
}

/// The ruleset's catalogues, each checked
/// ([`crate::catalogues::check_definition`]), in id order.
fn catalogues(ruleset: &RuleSetPackage) -> Result<Vec<CatalogueDefinition>, EngineError> {
    ruleset
        .catalogues
        .iter()
        .map(|(id, definition)| {
            crate::catalogues::check_definition(id, definition)
                .map(|()| definition.clone())
                .map_err(|detail| EngineError::InvalidCatalogue {
                    catalogue: id.clone(),
                    detail,
                })
        })
        .collect()
}

/// The ruleset's classifications, groupings and relations, each checked.
fn derivations(
    registry: &CapabilityRegistry,
    concepts: &ConceptCatalog,
    ruleset: &RuleSetPackage,
) -> Result<Derived, EngineError> {
    Ok((
        classifications(registry, concepts, ruleset)?,
        groupings(registry, concepts, ruleset)?,
        relations(registry, concepts, ruleset)?,
    ))
}

/// The ruleset's relations, checked: each declared under its id, an id
/// usable in an identity, both selectors naming declared concepts and
/// reading neither a rule's outcome nor a declared relation (relations are
/// derived before any rule runs), and its key either two declared
/// properties or a table of text pairs, which is bound inline.
fn relations(
    registry: &CapabilityRegistry,
    concepts: &ConceptCatalog,
    ruleset: &RuleSetPackage,
) -> Result<Vec<RelationDefinition>, EngineError> {
    let mut checked = Vec::new();
    for (key, definition) in &ruleset.relations {
        let invalid = |detail: String| EngineError::InvalidRelation {
            relation: key.clone(),
            detail,
        };
        if *key != definition.id {
            return Err(invalid(message!(
                "is declared under the key `{key}`, not its id",
                key
            )));
        }
        if definition.id.trim().is_empty()
            || definition
                .id
                .chars()
                .any(|c| matches!(c, ':' | ';' | '|' | '/') || c.is_whitespace())
        {
            return Err(invalid(
                "its id must not be blank or hold `:`, `;`, `|`, `/` or whitespace".into(),
            ));
        }
        if registry.refiner().is_none() {
            return Err(invalid(
                "the host registered no outcome refiner to select its objects".into(),
            ));
        }
        for (end, selector) in [("from", &definition.from), ("to", &definition.to)] {
            validate_selector_concepts(concepts, &format!("{}#{end}", definition.id), selector)?;
            let mut rules = BTreeSet::new();
            rule_outcomes::selector_references(selector, &mut rules);
            if !rules.is_empty() || reads_relations(selector) {
                return Err(invalid(message!(
                    "its `{end}` reads a rule's outcome or a declared relation; relations are derived before any rule runs",
                    end
                )));
            }
        }
        let mut definition = definition.clone();
        match &mut definition.by {
            RelationKey::Property { from, to } => {
                for (end, property) in [("from", &*from), ("to", &*to)] {
                    require_property(
                        concepts,
                        &format!("{}#{end}", definition.id),
                        property.property_set.as_deref(),
                        &property.property,
                    )?;
                }
            }
            RelationKey::Pairs { pairs, scheme } => {
                if scheme
                    .as_ref()
                    .is_some_and(|scheme| scheme.trim().is_empty())
                {
                    return Err(invalid("its external id scheme is blank".into()));
                }
                *pairs = relation_pairs(pairs).map_err(invalid)?;
            }
            RelationKey::Supplied { columns, scheme } => {
                if scheme
                    .as_ref()
                    .is_some_and(|scheme| scheme.trim().is_empty())
                {
                    return Err(invalid("its external id scheme is blank".into()));
                }
                // Stated in full, so rulesets declaring it alike merge.
                *columns = Some(supplied_columns(columns.as_deref()).map_err(invalid)?);
            }
        }
        checked.push(definition);
    }
    Ok(checked)
}

/// The columns a supplied relation's pairs are read by: `columns` when
/// declared (exactly the text columns `from` and `to`, each once, headers
/// distinct and not empty), else the headers `from` and `to`.
pub(crate) fn supplied_columns(
    columns: Option<&[TableFileColumn]>,
) -> Result<Vec<TableFileColumn>, String> {
    let Some(columns) = columns else {
        return Ok(["from", "to"]
            .map(|id| TableFileColumn {
                id: id.into(),
                header: None,
                kind: ColumnKind::String,
                unit: None,
            })
            .into());
    };
    for column in columns {
        if !matches!(column.id.as_str(), "from" | "to") {
            return Err(message!(
                "its supplied column `{column}` is neither `from` nor `to`",
                column = column.id
            ));
        }
        if column.kind != ColumnKind::String {
            return Err(message!(
                "its supplied column `{column}` is declared {kind}, not string",
                column = column.id,
                kind = column.kind.as_str()
            ));
        }
    }
    crate::table_files::check_columns(columns)
        .map_err(|detail| message!("its supplied columns: {detail}", detail))?;
    if let Some(missing) = ["from", "to"]
        .into_iter()
        .find(|id| !columns.iter().any(|column| column.id == *id))
    {
        return Err(message!(
            "its supplied columns declare no `{missing}`",
            missing
        ));
    }
    Ok(columns.to_vec())
}

/// Every row of a relation's pairs holds exactly a non-blank text `from`
/// and `to` cell.
pub(crate) fn check_pair_rows(rows: &[TableRow]) -> Result<(), String> {
    for (index, row) in rows.iter().enumerate() {
        validate_row(&trusted_columns(RELATION_PAIR_COLUMNS), row)
            .map_err(|detail| message!("pairs row {index}: {detail}", index = index + 1, detail))?;
        if row
            .values()
            .any(|cell| matches!(cell, ParameterValue::String { value } if value.trim().is_empty()))
        {
            return Err(message!(
                "pairs row {index} names a blank object",
                index = index + 1
            ));
        }
    }
    Ok(())
}

/// The columns of a relation's `pairs` table.
const RELATION_PAIR_COLUMNS: &[TableColumn] = &[
    TableColumn::required("from", ColumnKind::String),
    TableColumn::required("to", ColumnKind::String),
];

/// A relation's pairs as an inline table of non-blank text `from` and `to`
/// cells, refusing any other value, an unloaded table file and a table
/// file declaring other columns.
fn relation_pairs(pairs: &ParameterValue) -> Result<ParameterValue, String> {
    let pairs = match pairs {
        ParameterValue::TableFile(_) => bind_table_file(
            "relation",
            "pairs",
            &ParameterDescriptor::required("pairs", ParameterType::Table(RELATION_PAIR_COLUMNS)),
            pairs,
        )
        .map_err(|error| match error {
            EngineError::InvalidTableFile { path, detail, .. } => {
                message!("its pairs file `{path}`: {detail}", path, detail)
            }
            other => other.to_string(),
        })?,
        ParameterValue::Table { .. } => pairs.clone(),
        _ => return Err("its pairs must be a table or a table file".into()),
    };
    let ParameterValue::Table { value: rows } = &pairs else {
        return Err("its pairs must be a table or a table file".into());
    };
    check_pair_rows(rows)?;
    Ok(pairs)
}

/// Whether `selector` walks a declared relation.
fn reads_relations(selector: &Selector) -> bool {
    match selector {
        Selector::Related { path, selector, .. } => {
            path.iter()
                .any(|step| step.contains(crate::RELATION_RELATIONSHIP_PREFIX))
                || reads_relations(selector)
        }
        Selector::AllOf { operands } | Selector::AnyOf { operands } => {
            operands.iter().any(reads_relations)
        }
        Selector::Not { operand } | Selector::Certain { operand } => reads_relations(operand),
        _ => false,
    }
}

/// The ruleset's groupings, checked: each declared under its id, an id
/// usable in an identity (no `:`, `;`, `|` or `/`, not blank), members and
/// key naming declared concepts, and neither reading a rule's outcome nor a
/// derived group, since groups are derived before any rule runs and from
/// the model alone.
fn groupings(
    registry: &CapabilityRegistry,
    concepts: &ConceptCatalog,
    ruleset: &RuleSetPackage,
) -> Result<Vec<GroupingDefinition>, EngineError> {
    let mut checked = Vec::new();
    for (key, definition) in &ruleset.groupings {
        let invalid = |detail: String| EngineError::InvalidGrouping {
            grouping: key.clone(),
            detail,
        };
        if *key != definition.id {
            return Err(invalid(message!(
                "is declared under the key `{key}`, not its id",
                key
            )));
        }
        if definition.id.trim().is_empty()
            || definition
                .id
                .chars()
                .any(|c| matches!(c, ':' | ';' | '|' | '/') || c.is_whitespace())
        {
            return Err(invalid(
                "its id must not be blank or hold `:`, `;`, `|`, `/` or whitespace".into(),
            ));
        }
        if registry.refiner().is_none() {
            return Err(invalid(
                "the host registered no outcome refiner to select its members".into(),
            ));
        }
        let context = format!("{}#members", definition.id);
        validate_selector_concepts(concepts, &context, &definition.members)?;
        let mut rules = BTreeSet::new();
        rule_outcomes::selector_references(&definition.members, &mut rules);
        if !rules.is_empty() {
            return Err(invalid(
                "its members read a rule's outcome; groups are derived before any rule runs".into(),
            ));
        }
        if reads_groups(&definition.members) {
            return Err(invalid(
                "its members read derived groups; groups are derived from the model alone".into(),
            ));
        }
        match &definition.by {
            GroupingKey::Property {
                property_set,
                property,
            } => {
                if property_set.as_deref() == Some(axioval_ir::GROUP_SET) {
                    return Err(invalid("it groups by a derived group's own facts".into()));
                }
                require_property(concepts, &context, property_set.as_deref(), property)?;
            }
            GroupingKey::Classification { system } => {
                if system.trim().is_empty() {
                    return Err(invalid("its classification system is blank".into()));
                }
            }
            GroupingKey::Compartment {
                separators,
                boundary,
                tolerance,
                overlap,
            } => {
                if tolerance.is_some_and(|value| !value.is_finite() || value < 0.0)
                    || overlap.is_some_and(|value| !value.is_finite() || value <= 0.0)
                {
                    return Err(invalid(
                        "its tolerance must be finite and at least zero, its overlap finite and \
                         positive"
                            .into(),
                    ));
                }
                for (part, selector) in [("separators", separators), ("boundary", boundary)] {
                    validate_selector_concepts(
                        concepts,
                        &format!("{}#{part}", definition.id),
                        selector,
                    )?;
                    let mut rules = BTreeSet::new();
                    rule_outcomes::selector_references(selector, &mut rules);
                    if !rules.is_empty() || reads_groups(selector) {
                        return Err(invalid(message!(
                            "its {part} read a rule's outcome or a derived group",
                            part
                        )));
                    }
                }
            }
        }
        checked.push(definition.clone());
    }
    Ok(checked)
}

/// Whether `selector` reads derived groups: a `derivedGroup` selector, a
/// property of the reserved group set, a path to or from a group, or an
/// expression reading one.
fn reads_groups(selector: &Selector) -> bool {
    match selector {
        Selector::DerivedGroup { .. } => true,
        Selector::Property {
            property_set: Some(set),
            ..
        } => set == axioval_ir::GROUP_SET,
        Selector::AllOf { operands } | Selector::AnyOf { operands } => {
            operands.iter().any(reads_groups)
        }
        Selector::Not { operand } | Selector::Certain { operand } => reads_groups(operand),
        Selector::Related { path, selector, .. } => walks_groups(path) || reads_groups(selector),
        Selector::Expression { expression } => expression_reads_groups(expression),
        _ => false,
    }
}

fn walks_groups(path: &[String]) -> bool {
    path.iter()
        .any(|step| step.contains(crate::GROUP_RELATIONSHIP_PREFIX))
}

fn expression_reads_groups(expression: &Expression) -> bool {
    let here = match expression {
        Expression::Property {
            property_set: Some(set),
            ..
        } => set == axioval_ir::GROUP_SET,
        Expression::Aggregate { over, .. }
        | Expression::Argmin { over, .. }
        | Expression::Argmax { over, .. }
        | Expression::Pairs { over, .. } => match over {
            AggregateSource::Group { .. } => true,
            AggregateSource::Path { path } => walks_groups(path),
            AggregateSource::Selector { selector } => reads_groups(selector),
            AggregateSource::Measured { .. } | AggregateSource::Member { .. } => false,
        },
        _ => false,
    };
    here || expression
        .children()
        .into_iter()
        .any(expression_reads_groups)
        || expression.filters().into_iter().any(reads_groups)
}

/// The class tree of every classification, by id, refusing a
/// classification declared under another key than its id, one without an
/// id or rows, and a malformed tree ([`ClassTree::of`]).
fn class_trees<'a>(
    classifications: impl Iterator<Item = (&'a String, &'a ClassificationDefinition)>,
) -> Result<Vec<(String, ClassTree)>, EngineError> {
    classifications
        .map(|(key, definition)| {
            let invalid = |detail: String| EngineError::InvalidClassification {
                classification: key.clone(),
                detail,
            };
            if *key != definition.id {
                return Err(invalid(message!(
                    "is declared under the key `{key}`, not its id",
                    key
                )));
            }
            if definition.id.trim().is_empty() {
                return Err(invalid("its id is blank".into()));
            }
            if definition.rows.is_empty() {
                return Err(invalid("it has no rows".into()));
            }
            let tree = ClassTree::of(definition).map_err(invalid)?;
            Ok((key.clone(), tree))
        })
        .collect()
}

/// The ruleset's classifications, checked and ordered so each follows the
/// classifications its rows read.
fn classifications(
    registry: &CapabilityRegistry,
    concepts: &ConceptCatalog,
    ruleset: &RuleSetPackage,
) -> Result<Vec<ClassificationDefinition>, EngineError> {
    let mut read_by: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for (key, definition) in &ruleset.classifications {
        let invalid = |detail: String| EngineError::InvalidClassification {
            classification: key.clone(),
            detail,
        };
        if registry.refiner().is_none() {
            return Err(invalid(
                "the host registered no outcome refiner to evaluate its rows".into(),
            ));
        }
        let mut read = BTreeSet::new();
        for (index, row) in definition.rows.iter().enumerate() {
            if row.class.trim().is_empty() {
                return Err(invalid(message!(
                    "row {index} assigns a blank class",
                    index
                )));
            }
            let context = format!("{}#{index}", definition.id);
            validate_selector_concepts(concepts, &context, &row.selector)?;
            let mut rules = BTreeSet::new();
            rule_outcomes::selector_references(&row.selector, &mut rules);
            if !rules.is_empty() {
                return Err(invalid(message!(
                    "row {index} reads a rule's outcome; classes are derived before any rule runs",
                    index
                )));
            }
            if reads_groups(&row.selector) {
                return Err(invalid(message!(
                    "row {index} reads derived groups, which are derived after the classes",
                    index
                )));
            }
            classifications_read(&row.selector, &mut read);
        }
        read_by.insert(definition.id.as_str(), read);
    }
    let mut ordered: Vec<ClassificationDefinition> = Vec::new();
    let mut pending: BTreeSet<&str> = read_by.keys().copied().collect();
    while !pending.is_empty() {
        let next = pending
            .iter()
            .copied()
            .find(|id| read_by[id].iter().all(|needed| !pending.contains(needed)));
        let Some(next) = next else {
            let first = pending.iter().next().copied().unwrap_or_default();
            return Err(EngineError::InvalidClassification {
                classification: first.to_owned(),
                detail: message!(
                    "the classifications {pending} read one another in a cycle",
                    pending = pending
                        .iter()
                        .map(|id| format!("`{id}`"))
                        .collect::<Vec<_>>()
                        .listed(", ")
                ),
            });
        };
        pending.remove(next);
        ordered.push(ruleset.classifications[next].clone());
    }
    Ok(ordered)
}

/// Every classification a property or derived-class selector in
/// `selector` reads.
fn classifications_read<'a>(selector: &'a Selector, out: &mut BTreeSet<&'a str>) {
    match selector {
        Selector::Property {
            property_set: Some(set),
            property,
            ..
        } if set == axioval_ir::CLASSIFICATION_SET => {
            let read = ClassificationProperty::parse(property)
                .map_or(property.as_str(), |read| read.classification);
            out.insert(read);
        }
        Selector::DerivedClass { classification, .. } => {
            out.insert(classification);
        }
        Selector::AllOf { operands } | Selector::AnyOf { operands } => {
            for operand in operands {
                classifications_read(operand, out);
            }
        }
        Selector::Not { operand } | Selector::Certain { operand } => {
            classifications_read(operand, out);
        }
        Selector::Related { selector, .. } => classifications_read(selector, out),
        _ => {}
    }
}

/// `rules` in dependency order, refused when they form a cycle or read
/// another rule per object without a refiner to record its selection.
fn ordered(
    registry: &CapabilityRegistry,
    rules: Vec<CompiledRule>,
    dependencies: &BTreeMap<RuleId, BTreeSet<RuleId>>,
    recorded: &BTreeSet<RuleId>,
) -> Result<Vec<CompiledRule>, EngineError> {
    let rules = rule_outcomes::dependency_order(rules, dependencies).map_err(|cycle| {
        EngineError::InvalidDependency {
            rule: cycle[0].to_string(),
            detail: message!(
                "the rules {cycle} depend on one another's outcomes in a cycle",
                cycle = cycle
                    .iter()
                    .map(|id| format!("`{id}`"))
                    .collect::<Vec<_>>()
                    .listed(", ")
            ),
        }
    })?;
    if let Some(reader) = rules.iter().find(|rule| {
        dependencies[&rule.id]
            .iter()
            .any(|parent| recorded.contains(parent))
    }) && registry.refiner().is_none()
    {
        return Err(EngineError::InvalidDependency {
            rule: reader.id.to_string(),
            detail: "the rule reads another rule's outcomes per object, and the host \
                     registered no outcome refiner to record that rule's selection"
                .into(),
        });
    }
    Ok(rules)
}

/// What one rule reads of other rules' outcomes.
struct RuleDependency {
    /// Every rule it reads, as a whole or per object.
    all: BTreeSet<RuleId>,
    /// Rules it reads per object, whose selection must be recorded.
    per_object: BTreeSet<RuleId>,
    /// Whole-rule gates, parent and condition.
    whole: Vec<(RuleId, GateCondition)>,
    /// Selectors its object gates narrow its applicability by.
    narrowing: Vec<Selector>,
}

/// The rules `rule` depends on through its folders' gates and its own, and
/// through `ruleOutcome` selectors in its applicability, parameters and
/// severity overrides. Every one must be a rule of the ruleset, and never
/// the rule itself.
fn rule_dependencies(
    rule: &RuleInstance,
    folder_gates: &[&RuleGate],
    parameters: &BTreeMap<String, ParameterValue>,
    refinement: &RuleRefinement,
    known: &BTreeSet<&str>,
) -> Result<RuleDependency, EngineError> {
    let invalid = |detail: String| EngineError::InvalidDependency {
        rule: rule.id.clone(),
        detail,
    };
    let mut per_object: BTreeSet<&str> = BTreeSet::new();
    match &rule.applicability {
        RuleApplicability::Selector(selector) => {
            rule_outcomes::selector_references(selector, &mut per_object);
        }
        RuleApplicability::Groups(groups) => {
            for group in groups.groups.values() {
                rule_outcomes::selector_references(&group.selector, &mut per_object);
            }
        }
    }
    for value in parameters.values() {
        rule_outcomes::value_references(value, &mut per_object);
    }
    for entry in &refinement.severity_overrides {
        rule_outcomes::selector_references(&entry.selector, &mut per_object);
    }
    let mut whole = Vec::new();
    let mut narrowing = Vec::new();
    for gate in folder_gates.iter().copied().chain(&rule.gate) {
        match rule_outcomes::gate_selector(&gate.rule, gate.condition) {
            Some(selector) => {
                per_object.insert(&gate.rule);
                narrowing.push(selector);
            }
            None => whole.push((gate.rule.as_str(), gate.condition)),
        }
    }
    let rule_id = |name: &str| {
        if name == rule.id {
            return Err(invalid(
                "the rule depends on its own outcome; a gate on a folder must name a rule \
                 outside it"
                    .into(),
            ));
        }
        if !known.contains(name) {
            return Err(invalid(message!(
                "the rule depends on rule `{name}`, which the ruleset does not define",
                name
            )));
        }
        RuleId::new(name).map_err(|_| EngineError::InvalidRuleId(name.into()))
    };
    let per_object = per_object
        .into_iter()
        .map(rule_id)
        .collect::<Result<BTreeSet<_>, _>>()?;
    let whole = whole
        .into_iter()
        .map(|(name, condition)| Ok((rule_id(name)?, condition)))
        .collect::<Result<Vec<_>, EngineError>>()?;
    let mut all = per_object.clone();
    all.extend(whole.iter().map(|(parent, _)| parent.clone()));
    Ok(RuleDependency {
        all,
        per_object,
        whole,
        narrowing,
    })
}

/// `selector` narrowed by an object gate's selectors, gates first.
fn gated(selector: &Selector, narrowing: Vec<Selector>) -> Selector {
    if narrowing.is_empty() {
        return selector.clone();
    }
    let mut operands = narrowing;
    operands.push(selector.clone());
    Selector::AllOf { operands }
}

/// `rules` without those depending, directly or through other rules, on a
/// disabled or deferred rule; those are deferred, since their parent never
/// runs and their gate or selection could never be decided.
fn defer_dependents(
    mut rules: Vec<CompiledRule>,
    deferred: &mut Vec<DeferredRule>,
    dependencies: &BTreeMap<RuleId, BTreeSet<RuleId>>,
    disabled: &BTreeSet<&str>,
) -> Vec<CompiledRule> {
    let blocking = |parent: &RuleId, deferred: &[DeferredRule]| {
        disabled.contains(parent.to_string().as_str()) || deferred.iter().any(|d| d.id == *parent)
    };
    while let Some(index) = rules.iter().position(|rule| {
        dependencies[&rule.id]
            .iter()
            .any(|parent| blocking(parent, deferred))
    }) {
        let rule = rules.remove(index);
        let parents = dependencies[&rule.id]
            .iter()
            .filter(|parent| blocking(parent, deferred))
            .map(|parent| format!("`{parent}`"))
            .collect::<Vec<_>>()
            .listed(", ");
        deferred.push(DeferredRule {
            id: rule.id,
            capability: rule.capability,
            reason: message!("the rule depends on the outcome of rule {parents}, which is disabled or cannot run", parents),
        });
    }
    rules
}

/// What `rule` asks of its outcomes, checked against the capability.
fn refinement(
    registry: &CapabilityRegistry,
    concepts: &ConceptCatalog,
    rule: &RuleInstance,
    capability: &str,
) -> Result<RuleRefinement, EngineError> {
    let invalid = |detail: String| EngineError::InvalidRefinement {
        rule: rule.id.clone(),
        detail,
    };
    if !rule.severity_bands.is_empty() {
        validate_bands(&rule.severity_bands).map_err(invalid)?;
        let grades = registry
            .get(capability)
            .is_some_and(|capability| capability.grades_deviation());
        if !grades {
            return Err(invalid(message!(
                "capability `{capability}` reports no deviation to grade by `severityBands`",
                capability
            )));
        }
    }
    for entry in &rule.severity_overrides {
        validate_selector_concepts(concepts, &rule.id, &entry.selector)?;
    }
    for level in &rule.categories {
        require_property(
            concepts,
            &rule.id,
            level.property_set.as_deref(),
            &level.property,
        )?;
        crate::path::check_steps(concepts, &level.path).map_err(invalid)?;
    }
    let refinement = RuleRefinement {
        severity_bands: rule.severity_bands.clone(),
        severity_overrides: rule.severity_overrides.clone(),
        categories: rule.categories.clone(),
    };
    if refinement.needs_refiner() && registry.refiner().is_none() {
        return Err(invalid(
            "the rule refines its outcomes by reading the model, and the host registered no \
             outcome refiner"
                .into(),
        ));
    }
    Ok(refinement)
}

/// Separates a ruleset's package ID from a rule ID in a qualified rule ID.
pub const QUALIFIED_RULE_SEPARATOR: char = '/';

/// Compiles several rulesets into one plan, each rule ID qualified by its
/// ruleset's package ID.
///
/// Every ruleset is compiled on its own, against its own declared definition
/// packages, exactly as [`compile`] compiles it. Its rule IDs then become
/// `package-id/rule-id` ([`QUALIFIED_RULE_SEPARATOR`]), so two rulesets may
/// both define `r1` and report both findings under distinct IDs, and the
/// plan's ID order groups rules by package. One ruleset compiles as
/// [`compile`] does, with its IDs unqualified. The plan's concepts are those
/// of every definition package any ruleset declares.
///
/// # Errors
///
/// Returns every error [`compile`] returns for any ruleset, and an error
/// when no ruleset is given, two rulesets share a package ID, or two
/// declared definition packages declare one concept.
#[allow(clippy::too_many_lines)] // One pass merging each ruleset's plan, part by part.
pub fn compile_rulesets(
    registry: &CapabilityRegistry,
    definitions: &[DefinitionPackage],
    rulesets: &[RuleSetPackage],
) -> Result<ExecutionPlan, EngineError> {
    let [first, rest @ ..] = rulesets else {
        return Err(EngineError::NoRuleSet);
    };
    if rest.is_empty() {
        return compile(registry, definitions, first);
    }
    let mut packages_seen = BTreeSet::new();
    let mut packages: Vec<CheckedRuleSet> = Vec::new();
    let mut used: Vec<&DefinitionPackage> = Vec::new();
    let mut by_package: BTreeMap<&str, Vec<CompiledRule>> = BTreeMap::new();
    let mut deferred = Vec::new();
    let mut refinements = BTreeMap::new();
    let mut gates = BTreeMap::new();
    let mut recorded = BTreeSet::new();
    let mut auxiliary = BTreeSet::new();
    let mut dependencies: BTreeMap<RuleId, BTreeSet<RuleId>> = BTreeMap::new();
    let mut derived: Derived = (Vec::new(), Vec::new(), Vec::new());
    let mut values: BTreeMap<String, axioval_ir::contract::Expression> = BTreeMap::new();
    let mut types = crate::expression::DeclaredTypes::default();
    let mut catalogues: Vec<CatalogueDefinition> = Vec::new();
    let mut measurements_read = BTreeSet::new();
    for ruleset in rulesets {
        let package = &ruleset.package.id;
        if !packages_seen.insert(package.as_str()) {
            return Err(EngineError::DuplicateRuleSet(package.clone()));
        }
        let plan = compile(registry, definitions, ruleset)?;
        one_version_each(&packages, &plan.packages)?;
        for used_here in used_definitions(definitions, ruleset)? {
            let id = &used_here.package.package.id;
            if !used.iter().any(|seen| seen.package.id == *id) {
                used.push(used_here.package);
            }
        }
        packages.extend(plan.packages);
        let qualify = |id: &RuleId| {
            let qualified = format!("{package}{QUALIFIED_RULE_SEPARATOR}{id}");
            RuleId::new(qualified.clone()).map_err(|_| EngineError::InvalidRuleId(qualified))
        };
        // A ruleset's rules read only its own rules' outcomes, by the same
        // qualified ids.
        let rename = |name: &str| format!("{package}{QUALIFIED_RULE_SEPARATOR}{name}");
        for mut rule in plan.rules {
            rule.id = qualify(&rule.id)?;
            rule_outcomes::rename_selector(&mut rule.selector, &rename);
            for value in rule.parameters.values_mut() {
                rule_outcomes::rename_value(value, &rename);
            }
            by_package.entry(package).or_default().push(rule);
        }
        for (id, mut refinement) in plan.refinements {
            for entry in &mut refinement.severity_overrides {
                rule_outcomes::rename_selector(&mut entry.selector, &rename);
            }
            refinements.insert(qualify(&id)?, refinement);
        }
        for (id, parents) in plan.gates {
            let parents = parents
                .into_iter()
                .map(|(parent, condition)| Ok((qualify(&parent)?, condition)))
                .collect::<Result<Vec<_>, EngineError>>()?;
            gates.insert(qualify(&id)?, parents);
        }
        for id in plan.recorded {
            recorded.insert(qualify(&id)?);
        }
        for id in plan.auxiliary {
            auxiliary.insert(qualify(&id)?);
        }
        for (id, needs) in plan.dependencies {
            let needs = needs
                .iter()
                .map(qualify)
                .collect::<Result<BTreeSet<_>, EngineError>>()?;
            dependencies.insert(qualify(&id)?, needs);
        }
        merge_derived(
            &mut derived,
            (plan.classifications, plan.groupings, plan.relations),
        )?;
        merge_values(&mut values, &plan.values)?;
        merge_catalogues(&mut catalogues, &plan.catalogues)?;
        measurements_read.extend(plan.measurements.read().iter().cloned());
        types.extend(&plan.types);
        for mut rule in plan.deferred {
            rule.id = qualify(&rule.id)?;
            deferred.push(rule);
        }
    }
    // Each ruleset's rules keep their dependency order; rulesets follow one
    // another by package ID, as their qualified IDs sort.
    let rules: Vec<CompiledRule> = by_package.into_values().flatten().collect();
    deferred.sort_by(|left, right| left.id.cmp(&right.id));
    let (classifications, groupings, relations) = derived;
    let role_definitions = declared_roles(used.iter().copied())?;
    let mut concepts = concepts_of(used.into_iter())?;
    concepts.declare_classifications(class_trees(
        classifications
            .iter()
            .map(|definition| (&definition.id, definition)),
    )?);
    concepts.declare_groupings(groupings.iter().map(|definition| definition.id.clone()));
    concepts.declare_relations(relations.iter().map(|definition| definition.id.clone()));
    concepts.declare_values(values.keys().cloned());
    let measurements = declared_measurements(&concepts, measurements_read);
    Ok(ExecutionPlan {
        packages,
        rules,
        planned: None,
        deferred,
        concepts: Arc::new(concepts),
        refinements,
        gates,
        recorded,
        auxiliary,
        classifications,
        groupings,
        relations,
        supplied: BTreeMap::new(),
        catalogues: crate::Catalogues::declared(&catalogues),
        measurements,
        zones: crate::SuppliedZones::default(),
        values: Arc::new(values),
        types: Arc::new(types),
        mappings: Arc::new(crate::roles::Mappings::declared(role_definitions)),
        every_role: false,
        recognised: None,
        dependencies,
    })
}

/// What a run derives before any rule: classifications, groupings and
/// relations.
type Derived = (
    Vec<ClassificationDefinition>,
    Vec<GroupingDefinition>,
    Vec<RelationDefinition>,
);

/// Adds one ruleset's derived definitions to those of the rulesets before
/// it. One run derives one class per classification id, one set of groups
/// per grouping id and one relation per relation id, so rulesets share
/// each only when they declare it alike.
fn merge_derived(
    (classifications, groupings, relations): &mut Derived,
    (more_classifications, more_groupings, more_relations): Derived,
) -> Result<(), EngineError> {
    merge(classifications, more_classifications, |known| &known.id).map_err(|id| {
        EngineError::InvalidClassification {
            classification: id,
            detail: "two rulesets declare it with different rows or classes".into(),
        }
    })?;
    merge(groupings, more_groupings, |known| &known.id).map_err(|id| {
        EngineError::InvalidGrouping {
            grouping: id,
            detail: "two rulesets declare it differently".into(),
        }
    })?;
    merge(relations, more_relations, |known| &known.id).map_err(|id| EngineError::InvalidRelation {
        relation: id,
        detail: "two rulesets declare it differently".into(),
    })
}

/// Adds one ruleset's catalogues to those of the rulesets before it: one
/// run reads one catalogue per id, so rulesets share it only when they
/// declare it alike.
fn merge_catalogues(
    catalogues: &mut Vec<CatalogueDefinition>,
    more: &crate::Catalogues,
) -> Result<(), EngineError> {
    merge(catalogues, more.definitions().cloned().collect(), |known| {
        &known.id
    })
    .map_err(|id| EngineError::InvalidCatalogue {
        catalogue: id,
        detail: "two rulesets declare it differently".into(),
    })
}

/// Adds each of `more` to `known` unless an equal one is there; `Err` with
/// the id of one declared differently.
fn merge<T: PartialEq>(
    known: &mut Vec<T>,
    more: Vec<T>,
    id: impl Fn(&T) -> &String,
) -> Result<(), String> {
    for definition in more {
        match known.iter().find(|seen| id(seen) == id(&definition)) {
            Some(seen) if *seen == definition => {}
            Some(_) => return Err(id(&definition).clone()),
            None => known.push(definition),
        }
    }
    Ok(())
}

/// Every rule definition the ruleset's declared packages provide, by ID.
fn definition_catalog<'a>(
    ruleset: &RuleSetPackage,
    packages: &BTreeMap<&str, &'a DefinitionPackage>,
) -> Result<BTreeMap<&'a str, &'a RuleDefinition>, EngineError> {
    let mut catalog = BTreeMap::new();
    for used in &ruleset.definition_packages {
        for (id, definition) in &packages[used.id()].definitions {
            if catalog.insert(id.as_str(), definition).is_some() {
                return Err(EngineError::CapabilityContract {
                    definition: id.clone(),
                    capability: definition.capability.clone(),
                    detail: "duplicate definition id".into(),
                });
            }
        }
    }
    Ok(catalog)
}

/// The trusted capability `definition` names, as its parameter descriptors
/// and whether it takes authored parameters, once its parameters are the
/// capability's signature: the check every rule of it passes first, and the
/// authoring catalogue's `available`.
pub(crate) fn bound_capability(
    registry: &CapabilityRegistry,
    definition_id: &str,
    definition: &RuleDefinition,
) -> Result<(Vec<ParameterDescriptor>, bool), EngineError> {
    let capability = registry
        .get(&definition.capability)
        .ok_or_else(|| EngineError::UnknownCapability(definition.capability.clone()))?;
    let descriptors = capability.parameters();
    let authored = capability.takes_authored_parameters();
    validate_signature(
        definition_id,
        &definition.capability,
        &descriptors,
        &definition.parameters,
        authored,
    )?;
    Ok((descriptors, authored))
}

/// A definition's contract refusal, with the rule that uses the definition.
fn naming_rule(error: EngineError, rule: &str) -> EngineError {
    match error {
        EngineError::CapabilityContract {
            definition,
            capability,
            detail,
        } => EngineError::CapabilityContract {
            definition,
            capability,
            detail: message!("{detail} (used by rule `{rule}`)", detail, rule),
        },
        other => other,
    }
}

/// Refuses a rule stating an optional parameter of the capability (`known`)
/// that its definition leaves out.
fn refuse_undeclared(
    rule: &RuleInstance,
    definition: &RuleDefinition,
    known: &BTreeMap<&str, &ParameterDescriptor>,
    parameters: &BTreeMap<String, ParameterValue>,
) -> Result<(), EngineError> {
    let undeclared = parameters.keys().find(|name| {
        known.contains_key(name.as_str()) && !definition.parameters.contains_key(*name)
    });
    match undeclared {
        None => Ok(()),
        Some(undeclared) => contract_error(
            &rule.definition_id,
            &definition.capability,
            &message!(
                "rule `{rule}` states the parameter `{undeclared}`, which the definition does not declare",
                rule = rule.id,
                undeclared
            ),
        ),
    }
}

/// Binds a rule's parameters to its definition and to the trusted capability.
///
/// Applies declared defaults, then checks every binding against the
/// capability's descriptor and the definition's allowed values.
fn bind_parameters(
    registry: &CapabilityRegistry,
    rule: &RuleInstance,
    definition: &RuleDefinition,
) -> Result<BTreeMap<String, ParameterValue>, EngineError> {
    let (descriptors, authored) = bound_capability(registry, &rule.definition_id, definition)
        .map_err(|error| naming_rule(error, &rule.id))?;
    // A fixed parameter takes its definition's default. An instance that
    // states its own would replace the template's logic, which only a new
    // definition may do.
    let stated: Vec<String> = definition
        .parameters
        .iter()
        .filter(|(name, parameter)| parameter.fixed && rule.parameters.contains_key(*name))
        .map(|(name, _)| name.clone())
        .collect();
    if !stated.is_empty() {
        return Err(EngineError::FixedParameter {
            rule: rule.id.clone(),
            definition: rule.definition_id.clone(),
            parameters: stated,
        });
    }
    let mut parameters = rule.parameters.clone();
    for (name, parameter) in &definition.parameters {
        if !parameters.contains_key(name) {
            if let Some(default) = &parameter.default_value {
                parameters.insert(name.clone(), default.clone());
            } else if parameter.required {
                return Err(EngineError::MissingParameter {
                    capability: definition.capability.clone(),
                    parameter: name.clone(),
                });
            }
        }
    }
    let known: BTreeMap<_, _> = descriptors
        .iter()
        .map(|item| (item.name.as_str(), item))
        .collect();
    refuse_undeclared(rule, definition, &known, &parameters)?;
    if authored {
        crate::parameter_references::bind(&rule.id, &mut parameters, &definition.parameters)?;
    }
    bind_table_files(definition, &known, &mut parameters)?;
    for (name, value) in &parameters {
        let Some(descriptor) = known.get(name.as_str()) else {
            match definition.parameters.get(name) {
                Some(declared) if authored => {
                    bind_authored(&definition.capability, name, declared, value)?;
                    continue;
                }
                _ => {
                    return Err(EngineError::UnknownParameter {
                        capability: definition.capability.clone(),
                        parameter: name.clone(),
                    });
                }
            }
        };
        if computed(&rule.id, name, descriptor, value)? {
            continue;
        }
        if !descriptor.parameter_type.accepts(value) {
            return Err(EngineError::InvalidParameterType {
                capability: definition.capability.clone(),
                parameter: name.clone(),
            });
        }
        if let (ParameterType::Table(columns), ParameterValue::Table { value: rows }) =
            (descriptor.parameter_type, value)
        {
            let columns = trusted_columns(columns);
            for (row, cells) in rows.iter().enumerate() {
                validate_row(&columns, cells).map_err(|detail| EngineError::InvalidTableRow {
                    capability: definition.capability.clone(),
                    parameter: name.clone(),
                    row,
                    detail,
                })?;
            }
        }
        let definition_parameter = &definition.parameters[name];
        if !definition_parameter.allowed_values.is_empty()
            && !definition_parameter.allowed_values.contains(value)
        {
            return Err(EngineError::CapabilityContract {
                definition: rule.definition_id.clone(),
                capability: definition.capability.clone(),
                detail: message!("parameter `{name}` is outside allowedValues", name),
            });
        }
    }
    Ok(parameters)
}

/// Replaces every table file by its rows, held to the columns of the check's
/// parameter or of the definition's own.
fn bind_table_files(
    definition: &RuleDefinition,
    known: &BTreeMap<&str, &ParameterDescriptor>,
    parameters: &mut BTreeMap<String, ParameterValue>,
) -> Result<(), EngineError> {
    for (name, value) in parameters {
        let ParameterValue::TableFile(file) = &*value else {
            continue;
        };
        if let Some(descriptor) = known.get(name.as_str()) {
            *value = bind_table_file(&definition.capability, name, descriptor, value)?;
        } else if let Some(declared) = definition.parameters.get(name)
            && declared.kind == ParameterKind::Table
        {
            // A table of the definition's own: its columns are the ones to
            // hold.
            let columns: Vec<_> = declared
                .columns
                .iter()
                .map(|column| (column.id.as_str(), column.kind, column.required))
                .collect();
            *value = table_file_rows(file, &columns).map_err(|detail| {
                EngineError::InvalidTableFile {
                    capability: definition.capability.clone(),
                    parameter: name.clone(),
                    path: file.path.clone(),
                    detail,
                }
            })?;
        }
    }
    Ok(())
}

/// Checks a parameter a definition declares beyond the capability's own
/// (`RuleCapability::takes_authored_parameters`) against its declared kind,
/// and a table's rows against its declared columns.
fn bind_authored(
    capability: &str,
    name: &str,
    declared: &axioval_ir::contract::ParameterDefinition,
    value: &ParameterValue,
) -> Result<(), EngineError> {
    let invalid = || EngineError::InvalidParameterType {
        capability: capability.into(),
        parameter: name.into(),
    };
    if declared.kind == ParameterKind::Table {
        let ParameterValue::Table { value: rows } = value else {
            return Err(invalid());
        };
        let columns: Vec<_> = declared
            .columns
            .iter()
            .map(|column| (column.id.as_str(), column.kind, column.required))
            .collect();
        for (row, cells) in rows.iter().enumerate() {
            if cells
                .values()
                .any(|cell| matches!(cell, ParameterValue::Expression { .. }))
            {
                return Err(EngineError::InvalidTableRow {
                    capability: capability.into(),
                    parameter: name.into(),
                    row,
                    detail: "a table the rule's expressions read holds no expression cell".into(),
                });
            }
            validate_row(&columns, cells).map_err(|detail| EngineError::InvalidTableRow {
                capability: capability.into(),
                parameter: name.into(),
                row,
                detail,
            })?;
        }
        return Ok(());
    }
    if from_kind(&declared.kind).accepts(value) {
        Ok(())
    } else {
        Err(invalid())
    }
}

/// The rows of a loaded table file, bound as the same rows written inline.
///
/// Refused when the file was not loaded, the parameter is not a table, a
/// declared column is not one of the table's or has another kind, or a
/// required column of the table is not declared.
fn bind_table_file(
    capability: &str,
    parameter: &str,
    descriptor: &ParameterDescriptor,
    value: &ParameterValue,
) -> Result<ParameterValue, EngineError> {
    let ParameterValue::TableFile(file) = value else {
        return Ok(value.clone());
    };
    let refuse = |detail: String| EngineError::InvalidTableFile {
        capability: capability.into(),
        parameter: parameter.into(),
        path: file.path.clone(),
        detail,
    };
    let ParameterType::Table(columns) = descriptor.parameter_type else {
        return Err(EngineError::InvalidParameterType {
            capability: capability.into(),
            parameter: parameter.into(),
        });
    };
    table_file_rows(file, &trusted_columns(columns)).map_err(refuse)
}

/// The rows of a loaded table file as a table of `columns`, each by its id,
/// kind and whether every row holds it.
fn table_file_rows(
    file: &TableFileReference,
    columns: &[(&str, ColumnKind, bool)],
) -> Result<ParameterValue, String> {
    let Some(rows) = &file.rows else {
        return Err(
            "the file was not loaded; load the package's table files before binding it".into(),
        );
    };
    for column in &file.columns {
        let (_, kind, _) = columns
            .iter()
            .find(|(id, _, _)| *id == column.id)
            .ok_or_else(|| {
                message!(
                    "`{column}` is not a column of the table",
                    column = column.id
                )
            })?;
        if *kind != column.kind {
            return Err(message!(
                "column `{column}` is declared {kind} but the table's is {kind_2}",
                column = column.id,
                kind = column.kind.as_str(),
                kind_2 = kind.as_str()
            ));
        }
    }
    if let Some((missing, _, _)) = columns
        .iter()
        .find(|(id, _, required)| *required && !file.columns.iter().any(|column| column.id == *id))
    {
        return Err(message!(
            "the table's required column `{missing}` is not declared",
            missing
        ));
    }
    Ok(ParameterValue::Table {
        value: rows.clone(),
    })
}

/// The one selector a capability evaluates, or the group count when there is none.
///
/// Every selector's concepts are validated either way, so an unknown concept
/// is a compile error even in a rule that will be deferred. One group names
/// exactly one population, the same one a flat selector would. With several,
/// a capability that takes one selector would have to pick a group or their
/// union, which evaluates a population the author did not name.
fn applicability_selector<'r>(
    concepts: &ConceptCatalog,
    rule: &'r RuleInstance,
) -> Result<Result<&'r Selector, usize>, EngineError> {
    match &rule.applicability {
        RuleApplicability::Selector(selector) => {
            validate_selector_concepts(concepts, &rule.id, selector)?;
            Ok(Ok(selector))
        }
        RuleApplicability::Groups(groups) => {
            for group in groups.groups.values() {
                validate_selector_concepts(concepts, &rule.id, &group.selector)?;
            }
            Ok(
                match groups.groups.values().collect::<Vec<_>>().as_slice() {
                    [only] => Ok(&only.selector),
                    _ => Err(groups.groups.len()),
                },
            )
        }
    }
}

/// Collects every concept the ruleset's declared definition packages provide.
fn concept_catalog(
    ruleset: &RuleSetPackage,
    packages: &BTreeMap<&str, &DefinitionPackage>,
) -> Result<ConceptCatalog, EngineError> {
    concepts_of(
        ruleset
            .definition_packages
            .iter()
            .map(|used| packages[used.id()]),
    )
}

/// Every concept `packages` declare, each once.
pub(crate) fn concepts_of<'a>(
    packages: impl Iterator<Item = &'a DefinitionPackage>,
) -> Result<ConceptCatalog, EngineError> {
    let mut catalog = ConceptCatalog::default();
    for package in packages {
        let entries = package
            .object_types
            .values()
            .map(|c| (ConceptKind::ObjectType, &c.id, &c.external_names))
            .chain(
                package
                    .properties
                    .values()
                    .map(|c| (ConceptKind::Property, &c.id, &c.external_names)),
            )
            .chain(
                package
                    .property_sets
                    .values()
                    .map(|c| (ConceptKind::PropertySet, &c.id, &c.external_names)),
            );
        for (kind, id, names) in entries {
            if catalog.insert(kind, id, names).is_err() {
                return Err(EngineError::DuplicateConcept(id.clone()));
            }
        }
        catalog.declare_roles(package.roles.keys().cloned());
        for (id, property) in &package.properties {
            catalog.declare_value_kind(id, &property.value_kind);
        }
        for definition in package.measurements.values() {
            if catalog.declare_measurement(definition).is_err() {
                return Err(EngineError::DuplicateConcept(definition.id.clone()));
            }
        }
    }
    Ok(catalog)
}

fn require_concept(
    concepts: &ConceptCatalog,
    rule: &str,
    kind: ConceptKind,
    concept: &str,
) -> Result<(), EngineError> {
    if concepts.contains(kind, concept) {
        Ok(())
    } else {
        Err(EngineError::UnknownConcept {
            rule: rule.into(),
            kind: kind.to_string(),
            concept: concept.into(),
        })
    }
}

/// A property-set qualifier is a declared concept, or a reserved attribute set.
///
/// The attribute sets are engine vocabulary, not package concepts: they bind
/// to the same meaning in every source, so a package cannot redeclare them.
fn require_set_concept(
    concepts: &ConceptCatalog,
    rule: &str,
    set: &str,
) -> Result<(), EngineError> {
    if axioval_ir::is_reserved_set(set) {
        return Ok(());
    }
    require_concept(concepts, rule, ConceptKind::PropertySet, set)
}

/// Checks every relationship path the measured name `name` walks
/// ([`crate::path::check_steps`]).
pub(crate) fn measured_paths(concepts: &ConceptCatalog, name: &str) -> Result<(), String> {
    axioval_ir::measured::parse(name)
        .map_err(|error| error.to_string())
        .and_then(|call| call_paths(concepts, &call))
}

/// As [`measured_paths`], of a call already parsed.
pub(crate) fn call_paths(
    concepts: &ConceptCatalog,
    call: &axioval_ir::measured::MeasuredCall,
) -> Result<(), String> {
    call.arguments
        .iter()
        .try_for_each(|(key, argument)| match argument {
            axioval_ir::measured::MeasuredArgument::Path(steps) => {
                crate::path::check_steps(concepts, steps).map_err(|detail| {
                    message!(
                        "`{call}` parameter `{key}`: {detail}",
                        call = call.name(),
                        key,
                        detail
                    )
                })
            }
            _ => Ok(()),
        })
}

/// A property reference: a declared property concept in a declared set or
/// a reserved one, or, in a derived set, a name the engine derives there.
pub(crate) fn require_property(
    concepts: &ConceptCatalog,
    rule: &str,
    set: Option<&str>,
    property: &str,
) -> Result<(), EngineError> {
    if set == Some(axioval_ir::MEASURED_SET) {
        return crate::measured::parse(property)
            .map(drop)
            .and_then(|()| measured_paths(concepts, property))
            .map_err(|detail| EngineError::InvalidMeasured {
                rule: rule.into(),
                property: property.into(),
                detail,
            });
    }
    if let Some(set) = set {
        match concepts.derives(set, property) {
            Some(true) => return Ok(()),
            Some(false) => {
                return Err(EngineError::UnknownConcept {
                    rule: rule.into(),
                    kind: set.into(),
                    concept: property.into(),
                });
            }
            None => require_set_concept(concepts, rule, set)?,
        }
        if concepts.contains(ConceptKind::Property, property) && !concepts.is_named(property) {
            return Err(EngineError::InvalidSelector {
                rule: rule.into(),
                detail: message!(
                    "the property `{property}` is read as a mapping states it, so no property set is named with it",
                    property
                ),
            });
        }
    }
    require_concept(concepts, rule, ConceptKind::Property, property)
}

/// Checks that every concept `selector` names is declared, and that each of
/// its nodes states something that can be decided
/// ([`crate::selector_check`]).
pub(crate) fn validate_selector_concepts(
    concepts: &ConceptCatalog,
    rule: &str,
    selector: &Selector,
) -> Result<(), EngineError> {
    selector_concepts(concepts, rule, selector)?;
    crate::selector_check::check(concepts, selector).map_err(|detail| {
        EngineError::InvalidSelector {
            rule: rule.into(),
            detail,
        }
    })
}

fn selector_concepts(
    concepts: &ConceptCatalog,
    rule: &str,
    selector: &Selector,
) -> Result<(), EngineError> {
    match selector {
        // A rule reference is checked with the rule's dependencies.
        Selector::All
        | Selector::ObjectKind { .. }
        | Selector::Classification { .. }
        | Selector::Discipline { .. }
        | Selector::RuleOutcome { .. }
        | Selector::Objects { .. } => Ok(()),
        // Its types are checked once the ruleset's values are known.
        Selector::Expression { expression } => {
            crate::expression_binding::expression_concepts(concepts, rule, expression)
        }
        Selector::Role { role } if concepts.role(role) => Ok(()),
        Selector::Role { role } => Err(EngineError::UnknownConcept {
            rule: rule.into(),
            kind: "axioval:role".into(),
            concept: role.clone(),
        }),
        Selector::EntityType { object_type, .. } => {
            require_concept(concepts, rule, ConceptKind::ObjectType, object_type)
        }
        Selector::DerivedClass {
            classification,
            class,
            ..
        } => match concepts.classification(classification) {
            None => Err(EngineError::UnknownConcept {
                rule: rule.into(),
                kind: axioval_ir::CLASSIFICATION_SET.into(),
                concept: classification.clone(),
            }),
            Some(tree) if !tree.contains(class) => Err(EngineError::UnknownConcept {
                rule: rule.into(),
                kind: message!("{value} class", value = axioval_ir::CLASSIFICATION_SET),
                concept: format!("{classification}/{class}"),
            }),
            Some(_) => Ok(()),
        },
        Selector::DerivedGroup { grouping } => {
            if concepts.grouping(grouping) {
                Ok(())
            } else {
                Err(EngineError::UnknownConcept {
                    rule: rule.into(),
                    kind: "axioval:grouping".into(),
                    concept: grouping.clone(),
                })
            }
        }
        Selector::Property {
            property_set,
            property,
            value,
            ..
        } => {
            require_property(concepts, rule, property_set.as_deref(), property)?;
            value
                .iter()
                .try_for_each(|value| validate_parameter_concepts(concepts, rule, value))
        }
        // Name patterns match source names and bind to no concept.
        Selector::PropertyPattern { value, .. } | Selector::Source { value, .. } => value
            .iter()
            .try_for_each(|value| validate_parameter_concepts(concepts, rule, value)),
        Selector::AllOf { operands } | Selector::AnyOf { operands } => operands
            .iter()
            .try_for_each(|operand| validate_selector_concepts(concepts, rule, operand)),
        Selector::Not { operand } | Selector::Certain { operand } => {
            validate_selector_concepts(concepts, rule, operand)
        }
        Selector::Related { selector, .. } => validate_selector_concepts(concepts, rule, selector),
    }
}

/// Every concept the ruleset may name: its packages' vocabulary and the
/// classifications, groupings and values it derives.
fn declared_concepts(
    ruleset: &RuleSetPackage,
    packages: &BTreeMap<&str, &DefinitionPackage>,
) -> Result<ConceptCatalog, EngineError> {
    let mut concepts = concept_catalog(ruleset, packages)?;
    concepts.declare_classifications(class_trees(ruleset.classifications.iter())?);
    concepts.declare_groupings(ruleset.groupings.keys().cloned());
    concepts.declare_values(ruleset.values.keys().cloned());
    concepts.declare_relations(ruleset.relations.keys().cloned());
    Ok(concepts)
}

/// Checks what the packages say of the measurements they declare: a dimension
/// the engine reads, and objects told apart before any rule runs, by nothing
/// that is supplied itself.
fn check_measurements(
    registry: &CapabilityRegistry,
    concepts: &ConceptCatalog,
) -> Result<(), EngineError> {
    for definition in concepts.measurements() {
        let invalid = |detail: String| EngineError::InvalidMeasurement {
            measurement: definition.id.clone(),
            detail,
        };
        crate::supplied::unit_of(definition).map_err(invalid)?;
        for (name, value) in &definition.arguments {
            crate::expression::Value::from_literal(value)
                .map_err(|why| invalid(message!("its argument `{name}`: {why}", name, why)))?;
        }
        if registry.refiner().is_none() {
            return Err(invalid(
                "the host registered no outcome refiner to select the objects it is defined for"
                    .into(),
            ));
        }
        validate_selector_concepts(concepts, &definition.id, &definition.defined_for)?;
        let mut rules = BTreeSet::new();
        rule_outcomes::selector_references(&definition.defined_for, &mut rules);
        let reads_supplied = serde_json::to_string(&definition.defined_for).is_ok_and(|text| {
            text.contains(axioval_ir::SUPPLIED_SET) || text.contains(axioval_ir::VALUE_SET)
        });
        if !rules.is_empty() || reads_supplied {
            return Err(invalid(
                "the objects it is defined for are told by a rule's outcome, a derived value or \
                 a supplied measurement; they are told before any of these"
                    .into(),
            ));
        }
    }
    Ok(())
}

/// The measurements the packages declare, none supplied yet, `read` of them
/// named by a ruleset.
fn declared_measurements(
    concepts: &ConceptCatalog,
    read: BTreeSet<String>,
) -> crate::SuppliedMeasurements {
    crate::SuppliedMeasurements::declared(
        concepts
            .measurements()
            .map(|definition| (definition.id.clone(), definition.clone())),
        read,
    )
}

/// The declared measurements `ruleset` names, itself or in a rule definition
/// it uses: what a host warns about where nobody supplies them.
fn read_measurements(
    concepts: &ConceptCatalog,
    ruleset: &RuleSetPackage,
    used: &[UsedPackage<'_>],
) -> BTreeSet<String> {
    if concepts.measurements().next().is_none() {
        return BTreeSet::new();
    }
    // Every reference states the set beside the name, as members of one
    // object or as `set/name` within a measured name.
    let mut named = String::new();
    let mut state = |text: Result<String, serde_json::Error>| {
        if let Ok(text) = text
            && text.contains(axioval_ir::SUPPLIED_SET)
        {
            named.push_str(&text);
        }
    };
    state(serde_json::to_string(ruleset));
    for package in used {
        state(serde_json::to_string(&package.package.definitions));
    }
    concepts
        .measurements()
        .map(|definition| &definition.id)
        .filter(|id| named.contains(id.as_str()))
        .cloned()
        .collect()
}

/// Adds `more` to the values merged from earlier rulesets; a name two
/// rulesets derive differently is refused.
fn merge_values(
    values: &mut BTreeMap<String, axioval_ir::contract::Expression>,
    more: &BTreeMap<String, axioval_ir::contract::Expression>,
) -> Result<(), EngineError> {
    for (name, expression) in more {
        match values.get(name) {
            Some(seen) if seen != expression => {
                return Err(EngineError::InvalidValue {
                    value: name.clone(),
                    detail: "two rulesets derive it differently".into(),
                });
            }
            _ => {
                values.insert(name.clone(), expression.clone());
            }
        }
    }
    Ok(())
}

/// Every property the ruleset's definition packages declare, by id.
fn vocabulary_properties<'a>(
    ruleset: &RuleSetPackage,
    packages: &BTreeMap<&str, &'a DefinitionPackage>,
) -> BTreeMap<&'a str, &'a axioval_ir::contract::PropertyDefinition> {
    ruleset
        .definition_packages
        .iter()
        .flat_map(|used| packages[used.id()].properties.iter())
        .map(|(id, property)| (id.as_str(), property))
        .collect()
}

/// Checks a rule's bound parameters: the concepts they name, and its
/// expressions' structure and types.
fn validate_bound(
    vocabulary: &crate::expression_binding::Vocabulary<'_>,
    registry: &CapabilityRegistry,
    rule: &str,
    parameters: &BTreeMap<String, ParameterValue>,
    definition: &RuleDefinition,
) -> Result<(), EngineError> {
    let descriptors = registry
        .get(&definition.capability)
        .map(|capability| capability.parameters())
        .unwrap_or_default();
    for (name, value) in parameters {
        validate_parameter_concepts(vocabulary.concepts, rule, value)?;
        referenced_kind(vocabulary.concepts, rule, definition, (name, value))?;
    }
    crate::expression_binding::check_rule_expressions(
        vocabulary,
        rule,
        parameters,
        &definition.parameters,
        &descriptors,
    )
}

/// A property reference names a property of the value kind its definition
/// asks for. One whose kind only a model tells is left to the check.
fn referenced_kind(
    concepts: &ConceptCatalog,
    rule: &str,
    definition: &RuleDefinition,
    (name, value): (&str, &ParameterValue),
) -> Result<(), EngineError> {
    let ParameterValue::PropertyReference {
        property,
        property_set,
    } = value
    else {
        return Ok(());
    };
    let asked = definition
        .parameters
        .get(name)
        .and_then(|parameter| parameter.referenced_value_kind.as_ref());
    let stated = concepts.value_kind(property_set.as_deref(), property);
    match (asked, stated) {
        (Some(asked), Some(stated)) if *asked != stated => Err(EngineError::InvalidRefinement {
            rule: rule.into(),
            detail: message!(
                "parameter `{name}` takes a property stating {asked}, and `{property}` states {stated}",
                name,
                asked = crate::selector_check::kind_name(asked),
                property,
                stated = crate::selector_check::kind_name(&stated)
            ),
        }),
        _ => Ok(()),
    }
}

fn validate_parameter_concepts(
    concepts: &ConceptCatalog,
    rule: &str,
    value: &ParameterValue,
) -> Result<(), EngineError> {
    match value {
        ParameterValue::ObjectTypeReference { object_type, .. } => {
            require_concept(concepts, rule, ConceptKind::ObjectType, object_type)
        }
        ParameterValue::PropertyReference {
            property,
            property_set,
        } => require_property(concepts, rule, property_set.as_deref(), property),
        ParameterValue::Selector { value } => validate_selector_concepts(concepts, rule, value),
        ParameterValue::Table { value: rows } => rows
            .iter()
            .flat_map(TableRow::values)
            .try_for_each(|cell| validate_parameter_concepts(concepts, rule, cell)),
        _ => Ok(()),
    }
}

/// A definition package a ruleset uses, with its normal form.
struct UsedPackage<'a> {
    package: &'a DefinitionPackage,
    normal: NormalForm,
    pinned: bool,
}

/// A plan without rules that recognises every role the definition packages
/// `vocabulary` declare, by the mappings supplied to it
/// ([`ExecutionPlan::supply_mapping`]): its report says what each role found
/// ([`axioval_ir::Report::roles`]) and which physical objects have none
/// ([`axioval_ir::Report::without_role`]).
///
/// # Errors
///
/// What refuses the packages, or any two of them together.
pub fn recognition_plan(
    registry: &CapabilityRegistry,
    vocabulary: &[DefinitionPackage],
) -> Result<ExecutionPlan, EngineError> {
    let text = |text: &str| axioval_ir::contract::LocalizedText::plain(text);
    let mut ids: Vec<&String> = vocabulary.iter().map(|used| &used.package.id).collect();
    ids.sort_unstable();
    ids.dedup();
    let ruleset = RuleSetPackage {
        schema_version: crate::format::FormatVersion::SUPPORTED.to_string(),
        package: axioval_ir::contract::PackageMetadata {
            id: "axioval:roles".into(),
            name: text("Roles"),
            version: "0.0.0".into(),
            description: None,
            repository: None,
            license: None,
            authors: Vec::new(),
        },
        sources: BTreeMap::new(),
        definition_packages: ids
            .into_iter()
            .map(|id| axioval_ir::contract::UsedDefinitions::from(id.as_str()))
            .collect(),
        root: RuleFolder {
            id: "roles".into(),
            name: text("Roles"),
            description: None,
            rules: Vec::new(),
            folders: Vec::new(),
            gate: None,
            annotations: BTreeMap::new(),
        },
        classifications: BTreeMap::new(),
        groupings: BTreeMap::new(),
        relations: BTreeMap::new(),
        values: BTreeMap::new(),
        catalogues: BTreeMap::new(),
    };
    let mut plan = compile(registry, vocabulary, &ruleset)?;
    // No ruleset decided anything.
    plan.packages.clear();
    plan.every_role = true;
    Ok(plan)
}

/// The package `used` names among `definitions`.
pub(crate) fn named_package<'a>(
    used: &axioval_ir::contract::UsedDefinitions,
    definitions: &'a [DefinitionPackage],
) -> Result<&'a DefinitionPackage, EngineError> {
    used_package(used, definitions, used.id()).map(|used| used.package)
}

/// The definition packages `ruleset` uses, in the order it names them: of
/// those supplied, the one with each entry's id, and for a pinned entry the
/// one of its version and digest.
fn used_definitions<'a>(
    definitions: &'a [DefinitionPackage],
    ruleset: &RuleSetPackage,
) -> Result<Vec<UsedPackage<'a>>, EngineError> {
    let mut found: Vec<UsedPackage<'a>> = Vec::new();
    for entry in &ruleset.definition_packages {
        let id = entry.id();
        if found.iter().any(|used| used.package.package.id == id) {
            return Err(EngineError::DuplicateDefinitionPackage(id.to_owned()));
        }
        found.push(used_package(entry, definitions, &ruleset.package.id)?);
    }
    Ok(found)
}

/// The package `entry` names among `definitions`, for the package `by`.
fn used_package<'a>(
    entry: &axioval_ir::contract::UsedDefinitions,
    definitions: &'a [DefinitionPackage],
    by: &str,
) -> Result<UsedPackage<'a>, EngineError> {
    let id = entry.id();
    let mut supplied = Vec::new();
    for package in definitions
        .iter()
        .filter(|package| package.package.id == id)
    {
        let normal = conforming_definitions(package)?;
        // Copies that say the same are one package.
        if supplied
            .iter()
            .all(|known: &UsedPackage<'_>| known.normal != normal)
        {
            supplied.push(UsedPackage {
                package,
                normal,
                pinned: entry.pin().is_some(),
            });
        }
    }
    let used = match entry.pin() {
        _ if supplied.is_empty() => {
            return Err(EngineError::MissingDefinitionPackage(id.to_owned()));
        }
        None if supplied.len() > 1 => {
            return Err(EngineError::AmbiguousDefinitionPackage {
                package: id.to_owned(),
                supplied: versions(&supplied),
            });
        }
        None => supplied.remove(0),
        Some(pin) => {
            let exact = |used: &UsedPackage<'_>| {
                used.package.package.version == pin.version && used.normal.digest() == pin.digest
            };
            match supplied.iter().position(exact) {
                Some(index) => supplied.swap_remove(index),
                None => {
                    return Err(EngineError::OtherDefinitionPackage {
                        ruleset: by.to_owned(),
                        package: id.to_owned(),
                        version: pin.version.clone(),
                        digest: pin.digest.as_str().into(),
                        supplied: versions(&supplied).into(),
                    });
                }
            }
        }
    };
    fixed_parameters_have_defaults(used.package)?;
    Ok(used)
}

/// The version and digest of each package.
fn versions(packages: &[UsedPackage<'_>]) -> String {
    packages
        .iter()
        .map(|used| {
            message!(
                "{version} with {digest}",
                version = used.package.package.version,
                digest = used.normal.digest()
            )
        })
        .collect::<Vec<_>>()
        .listed(", ")
}

/// A fixed parameter binds every instance to its default, so it must have
/// one.
fn fixed_parameters_have_defaults(package: &DefinitionPackage) -> Result<(), EngineError> {
    for (id, definition) in &package.definitions {
        if let Some((name, _)) = definition
            .parameters
            .iter()
            .find(|(_, parameter)| parameter.fixed && parameter.default_value.is_none())
        {
            return Err(EngineError::FixedWithoutDefault {
                definition: id.clone(),
                parameter: name.clone(),
            });
        }
    }
    Ok(())
}

/// Checks definition packages without a ruleset, as a library of rule
/// templates is published: each conforms to the format, they declare every
/// component once, and every rule definition is one a rule can be bound to.
/// Answers how many rule definitions they hold.
///
/// # Errors
///
/// Every error [`compile`] returns for a definition package, whichever rules
/// use it.
pub fn check_definitions(
    registry: &CapabilityRegistry,
    definitions: &[DefinitionPackage],
) -> Result<usize, EngineError> {
    let mut packages: BTreeSet<&str> = BTreeSet::new();
    let mut count = 0;
    for package in definitions {
        if !packages.insert(&package.package.id) {
            return Err(EngineError::DuplicateDefinitionPackage(
                package.package.id.clone(),
            ));
        }
        conforming_definitions(package)?;
        fixed_parameters_have_defaults(package)?;
    }
    // Mappings are read as a check reads them: after what the others declare,
    // in the order given.
    let (mappings, others): (Vec<_>, Vec<_>) = definitions
        .iter()
        .partition(|package| !package.mappings.is_empty());
    let mut concepts = concepts_of(others.iter().copied())?;
    components_once(others.iter().copied())?;
    let mut recognised = crate::roles::Mappings::declared(declared_roles(others.iter().copied())?);
    let mut types = crate::expression::DeclaredTypes::default();
    for package in others {
        let own = concepts_of([package].into_iter())?;
        types.extend(
            &crate::expression_binding::PackageVocabulary::new(&own, package).declared_types(),
        );
    }
    for package in mappings {
        recognised.supply(package, &mut concepts, &mut types)?;
    }
    for package in definitions {
        for (id, definition) in &package.definitions {
            bound_capability(registry, id, definition)?;
            count += 1;
        }
    }
    Ok(count)
}

/// Refuses an id that names two components of the packages, of one kind or
/// two: what a reference to it means would depend on where it stands.
fn components_once<'a>(
    packages: impl Iterator<Item = &'a DefinitionPackage>,
) -> Result<(), EngineError> {
    let mut seen: BTreeSet<&str> = BTreeSet::new();
    for package in packages {
        let ids = package
            .definitions
            .keys()
            .chain(package.object_types.keys())
            .chain(package.properties.keys())
            .chain(package.property_sets.keys())
            .chain(package.measurements.keys())
            .chain(package.roles.keys());
        for id in ids {
            if !seen.insert(id) {
                return Err(EngineError::DuplicateConcept(id.clone()));
            }
        }
    }
    Ok(())
}

/// The roles `packages` declare, by id: each a kind of declared roles only
/// and never of itself. A package with mappings is refused: it is supplied
/// with the models, and a ruleset using it would decide how a model states
/// its roles.
fn declared_roles<'a>(
    packages: impl Iterator<Item = &'a DefinitionPackage>,
) -> Result<BTreeMap<String, axioval_ir::contract::RoleDefinition>, EngineError> {
    let mut roles = BTreeMap::new();
    for package in packages {
        if !package.mappings.is_empty() {
            return Err(EngineError::InvalidMapping {
                mapping: package.package.id.clone(),
                detail: "a ruleset uses the package, and mappings are supplied with the models"
                    .into(),
            });
        }
        roles.extend(package.roles.clone());
    }
    for (id, role) in &roles {
        let invalid = |detail: String| EngineError::InvalidRole {
            role: id.clone(),
            detail,
        };
        if id.contains(crate::roles::OWN) {
            return Err(invalid(message!(
                "its id holds `{word}`, which the engine keeps for itself",
                word = crate::roles::OWN
            )));
        }
        let mut seen = BTreeSet::new();
        let mut pending: Vec<&String> = role.kind_of.iter().collect();
        while let Some(broader) = pending.pop() {
            if broader == id {
                return Err(invalid("it is a kind of itself".into()));
            }
            let Some(definition) = roles.get(broader) else {
                return Err(invalid(message!(
                    "it is a kind of `{broader}`, which no package declares",
                    broader
                )));
            };
            if seen.insert(broader) {
                pending.extend(&definition.kind_of);
            }
        }
    }
    Ok(roles)
}

/// What a run records of `ruleset` and the definition packages it uses, once
/// the ruleset conforms to the format.
fn checked_ruleset(
    ruleset: &RuleSetPackage,
    used: &[UsedPackage<'_>],
) -> Result<CheckedRuleSet, EngineError> {
    let normal = conforming_ruleset(ruleset)?;
    Ok(CheckedRuleSet {
        id: ruleset.package.id.clone(),
        version: ruleset.package.version.clone(),
        schema_version: ruleset.schema_version.clone(),
        digest: normal.digest(),
        definitions: used
            .iter()
            .map(|used| CheckedDefinitions {
                id: used.package.package.id.clone(),
                version: used.package.package.version.clone(),
                schema_version: used.package.schema_version.clone(),
                digest: used.normal.digest(),
                pinned: used.pinned,
            })
            .collect(),
    })
}

/// Refuses rulesets of one run that use different versions of a definition
/// package: a run has one vocabulary.
fn one_version_each(before: &[CheckedRuleSet], more: &[CheckedRuleSet]) -> Result<(), EngineError> {
    for ruleset in more {
        for used in &ruleset.definitions {
            let other = before.iter().find_map(|earlier| {
                earlier
                    .definitions
                    .iter()
                    .find(|other| other.id == used.id && other.digest != used.digest)
                    .map(|other| (earlier, other))
            });
            if let Some((earlier, other)) = other {
                return Err(EngineError::DefinitionPackageVersions {
                    package: used.id.clone(),
                    first: earlier.id.clone(),
                    first_version: other.version.as_str().into(),
                    second: ruleset.id.clone(),
                    second_version: used.version.as_str().into(),
                });
            }
        }
    }
    Ok(())
}

/// Every rule in `folder` and its subfolders, each with the gates of the
/// folders around it, outermost first.
fn flatten<'a>(
    folder: &'a RuleFolder,
    outer: &[&'a RuleGate],
    out: &mut Vec<(&'a RuleInstance, Vec<&'a RuleGate>)>,
) {
    let mut gates = outer.to_vec();
    gates.extend(&folder.gate);
    out.extend(folder.rules.iter().map(|rule| (rule, gates.clone())));
    for child in &folder.folders {
        flatten(child, &gates, out);
    }
}

/// The parameters a definition adds to its capability's: each a scalar
/// value, a string list, a selector, a property reference or a table of distinct
/// columns.
fn validate_authored(
    definition_id: &str,
    capability_id: &str,
    descriptors: &[ParameterDescriptor],
    parameters: &BTreeMap<String, axioval_ir::contract::ParameterDefinition>,
) -> Result<(), EngineError> {
    for (name, parameter) in parameters {
        if descriptors
            .iter()
            .any(|descriptor| descriptor.name == *name)
        {
            continue;
        }
        let scalar = matches!(
            parameter.kind,
            ParameterKind::String
                    | ParameterKind::Boolean
                    | ParameterKind::Integer
                    | ParameterKind::Number
                    | ParameterKind::Quantity
                    | ParameterKind::Enum
                    | ParameterKind::Date
                    | ParameterKind::DateTime
                    | ParameterKind::StringList
                    // What `@name` stands for in a measured name, or in place
                    // of an object type or a property in an expression.
                    | ParameterKind::Selector
                    | ParameterKind::PropertyReference
        );
        let table = parameter.kind == ParameterKind::Table;
        if !(scalar || table) {
            return contract_error(
                definition_id,
                capability_id,
                &message!(
                    "authored parameter `{name}` must be a scalar value, a string list, a selector, a property reference or a table",
                    name
                ),
            );
        }
        let mut ids: Vec<_> = parameter.columns.iter().map(|column| &column.id).collect();
        ids.sort_unstable();
        ids.dedup();
        if table && (ids.is_empty() || ids.len() != parameter.columns.len()) {
            return contract_error(
                definition_id,
                capability_id,
                &message!("table parameter `{name}` needs distinct columns", name),
            );
        }
        if !table && !parameter.columns.is_empty() {
            return contract_error(
                definition_id,
                capability_id,
                &message!(
                    "only a table parameter declares columns, not `{name}`",
                    name
                ),
            );
        }
    }
    Ok(())
}

fn validate_signature(
    definition_id: &str,
    capability_id: &str,
    descriptors: &[ParameterDescriptor],
    parameters: &BTreeMap<String, axioval_ir::contract::ParameterDefinition>,
    authored: bool,
) -> Result<(), EngineError> {
    if authored {
        validate_authored(definition_id, capability_id, descriptors, parameters)?;
    }
    if let Some(detail) = differing_names(descriptors, parameters, authored) {
        return contract_error(definition_id, capability_id, &detail);
    }
    for descriptor in descriptors {
        // Only an optional parameter is absent here: `differing_names`
        // refused every other one.
        let Some(parameter) = parameters.get(&descriptor.name) else {
            continue;
        };
        // A definition may ask more of its rules than the capability does,
        // so one that requires an optional parameter stays valid when a
        // capability stops requiring it (#484).
        if descriptor.required && !parameter.required {
            return contract_error(
                definition_id,
                capability_id,
                &message!(
                    "parameter `{descriptor}` must be declared required",
                    descriptor = descriptor.name
                ),
            );
        }
        if !same_type(descriptor.parameter_type, &parameter.kind) {
            return contract_error(
                definition_id,
                capability_id,
                &message!(
                    "parameter `{descriptor}` is of another kind",
                    descriptor = descriptor.name
                ),
            );
        }
        match descriptor.parameter_type {
            ParameterType::Table(columns) => {
                if !same_columns(columns, &parameter.columns) {
                    return contract_error(
                        definition_id,
                        capability_id,
                        &message!(
                            "table parameter `{descriptor}` columns differ",
                            descriptor = descriptor.name
                        ),
                    );
                }
                if !parameter.allowed_values.is_empty() {
                    return contract_error(
                        definition_id,
                        capability_id,
                        &message!(
                            "table parameter `{descriptor}` must not declare allowedValues",
                            descriptor = descriptor.name
                        ),
                    );
                }
            }
            _ if !parameter.columns.is_empty() => {
                return contract_error(
                    definition_id,
                    capability_id,
                    &message!(
                        "only a table parameter declares columns, not `{descriptor}`",
                        descriptor = descriptor.name
                    ),
                );
            }
            _ => {}
        }
    }
    Ok(())
}

/// How a definition's parameter names differ from the capability's, naming
/// each: a required one the definition leaves out, or, unless the capability
/// takes authored parameters, one the capability does not have. An optional
/// one left out is no difference: no rule of the definition can state it, so
/// it is absent, which the capability accepts.
fn differing_names(
    descriptors: &[ParameterDescriptor],
    parameters: &BTreeMap<String, axioval_ir::contract::ParameterDefinition>,
    authored: bool,
) -> Option<String> {
    let quoted = |names: Vec<&str>| {
        let quoted: Vec<String> = names.iter().map(|name| format!("`{name}`")).collect();
        let names = quoted.listed(", ");
        if quoted.len() == 1 {
            message!("parameter {names}", names)
        } else {
            message!("parameters {names}", names)
        }
    };
    let missing: Vec<&str> = descriptors
        .iter()
        .filter(|descriptor| descriptor.required && !parameters.contains_key(&descriptor.name))
        .map(|descriptor| descriptor.name.as_str())
        .collect();
    let extra: Vec<&str> = parameters
        .keys()
        .filter(|name| {
            !authored
                && !descriptors
                    .iter()
                    .any(|descriptor| descriptor.name == **name)
        })
        .map(String::as_str)
        .collect();
    let mut differences = Vec::new();
    if !missing.is_empty() {
        differences.push(message!(
            "it leaves out the required {missing}",
            missing = quoted(missing)
        ));
    }
    if !extra.is_empty() {
        differences.push(message!(
            "it declares the {extra}, which the capability does not have",
            extra = quoted(extra)
        ));
    }
    (!differences.is_empty()).then(|| differences.listed("; "))
}

/// Whether a definition's columns are the descriptor's, in any order.
///
/// Column names and descriptions are presentation; IDs, kinds and whether a
/// cell is required are the contract. Duplicate IDs never match.
fn same_columns(trusted: &[TableColumn], declared: &[TableColumnDefinition]) -> bool {
    let mut trusted: Vec<_> = trusted
        .iter()
        .map(|column| (column.id, column.kind, column.required))
        .collect();
    let mut declared: Vec<_> = declared
        .iter()
        .map(|column| (column.id.as_str(), column.kind, column.required))
        .collect();
    trusted.sort_unstable();
    declared.sort_unstable();
    let distinct = declared.windows(2).all(|pair| pair[0].0 != pair[1].0);
    distinct && trusted == declared
}

/// A capability's table columns as `validate_row` reads them.
fn trusted_columns(columns: &[TableColumn]) -> Vec<(&str, ColumnKind, bool)> {
    columns
        .iter()
        .map(|column| (column.id, column.kind, column.required))
        .collect()
}

/// Checks one table row against columns: id, kind, whether required.
pub(crate) fn validate_row(
    columns: &[(&str, ColumnKind, bool)],
    row: &TableRow,
) -> Result<(), String> {
    for (id, cell) in row {
        let (_, kind, _) = columns
            .iter()
            .find(|(column, _, _)| column == id)
            .ok_or_else(|| message!("unknown column `{id}`", id))?;
        if !cell_fits(*kind, cell) {
            return Err(message!(
                "column `{id}` takes a {kind} cell",
                id,
                kind = kind.as_str()
            ));
        }
    }
    match columns
        .iter()
        .find(|(id, _, required)| *required && !row.contains_key(*id))
    {
        Some((id, _, _)) => Err(message!("required column `{id}` is empty", id)),
        None => Ok(()),
    }
}

/// Whether `value` is an expression a per-object parameter computes, so
/// its type is checked with the rule's expressions; refused on a parameter
/// constant for the rule, as is a table with expression cells.
fn computed(
    rule: &str,
    name: &str,
    descriptor: &ParameterDescriptor,
    value: &ParameterValue,
) -> Result<bool, EngineError> {
    let constant = |path: String, what: &str| EngineError::InvalidExpression {
        rule: rule.into(),
        parameter: name.into(),
        path,
        detail: message!(
            "`{name}` is constant for the rule and takes no {what}",
            name,
            what
        ),
    };
    match value {
        // The capability parses and checks an expression's text, and the
        // expression itself, against what only it knows (its columns).
        ParameterValue::Expression { value: expression } if descriptor.expression_text => {
            expression
                .validate()
                .map_err(|error| EngineError::InvalidExpression {
                    rule: rule.into(),
                    parameter: name.into(),
                    path: name.into(),
                    detail: error.to_string(),
                })?;
            Ok(true)
        }
        ParameterValue::Expression { .. }
            if !matches!(
                descriptor.parameter_type,
                ParameterType::Expression | ParameterType::NumberExpression
            ) =>
        {
            if descriptor.per_object && computable(descriptor.parameter_type) {
                Ok(true)
            } else {
                Err(constant(name.into(), "expression"))
            }
        }
        ParameterValue::Table { value: rows } if !descriptor.per_object => {
            match rows.iter().position(|cells| {
                cells
                    .values()
                    .any(|cell| matches!(cell, ParameterValue::Expression { .. }))
            }) {
                Some(row) => Err(constant(format!("{name}[{row}]"), "expression cell")),
                None => Ok(false),
            }
        }
        _ => Ok(false),
    }
}

/// Whether a parameter of this type may be computed per object.
fn computable(parameter_type: ParameterType) -> bool {
    matches!(
        parameter_type,
        ParameterType::Boolean
            | ParameterType::Integer
            | ParameterType::Number
            | ParameterType::Quantity
            | ParameterType::String
            | ParameterType::Enum
            | ParameterType::Date
            | ParameterType::DateTime
            | ParameterType::Table(_)
    )
}

fn cell_fits(kind: ColumnKind, cell: &ParameterValue) -> bool {
    // A scalar cell may be an expression where its table is computed per
    // object; whether it may is checked with the table.
    if let ParameterValue::Expression { .. } = cell {
        return !matches!(kind, ColumnKind::Selector | ColumnKind::Reference);
    }
    match (kind, cell) {
        (ColumnKind::String, ParameterValue::String { .. })
        | (ColumnKind::Integer, ParameterValue::Integer { .. })
        | (ColumnKind::Boolean, ParameterValue::Boolean { .. })
        | (ColumnKind::Selector, ParameterValue::Selector { .. })
        | (ColumnKind::Reference, ParameterValue::Reference { .. })
        | (ColumnKind::Date, ParameterValue::Date { .. })
        | (ColumnKind::DateTime, ParameterValue::DateTime { .. }) => true,
        (ColumnKind::TextPattern, ParameterValue::String { value }) => well_formed_pattern(value),
        (ColumnKind::Number, ParameterValue::Number { value }) => value.is_finite(),
        (ColumnKind::Quantity, ParameterValue::Quantity { value, unit }) => {
            value.is_finite() && !unit.is_empty()
        }
        _ => false,
    }
}

/// A wildcard pattern whose every backslash escapes a following character.
fn well_formed_pattern(pattern: &str) -> bool {
    let mut chars = pattern.chars();
    while let Some(c) = chars.next() {
        if c == '\\' && chars.next().is_none() {
            return false;
        }
    }
    true
}

fn same_type(parameter_type: ParameterType, kind: &ParameterKind) -> bool {
    match (parameter_type, kind) {
        (ParameterType::NumberExpression, ParameterKind::Expression)
        | (ParameterType::Table(_), ParameterKind::Table) => true,
        (ParameterType::Table(_), _) | (_, ParameterKind::Table) => false,
        (parameter_type, kind) => parameter_type == from_kind(kind),
    }
}

fn contract_error<T>(definition: &str, capability: &str, detail: &str) -> Result<T, EngineError> {
    Err(EngineError::CapabilityContract {
        definition: definition.into(),
        capability: capability.into(),
        detail: detail.into(),
    })
}

pub(crate) fn from_kind(kind: &ParameterKind) -> ParameterType {
    match kind {
        ParameterKind::String => ParameterType::String,
        ParameterKind::Boolean => ParameterType::Boolean,
        ParameterKind::Integer => ParameterType::Integer,
        ParameterKind::Number => ParameterType::Number,
        ParameterKind::Quantity => ParameterType::Quantity,
        ParameterKind::Enum => ParameterType::Enum,
        ParameterKind::Date => ParameterType::Date,
        ParameterKind::DateTime => ParameterType::DateTime,
        ParameterKind::Reference => ParameterType::Reference,
        ParameterKind::ObjectTypeReference => ParameterType::ObjectTypeReference,
        ParameterKind::PropertyReference => ParameterType::PropertyReference,
        ParameterKind::Selector => ParameterType::Selector,
        ParameterKind::Expression => ParameterType::Expression,
        ParameterKind::StringList => ParameterType::StringList,
        ParameterKind::ReferenceList => ParameterType::ReferenceList,
        ParameterKind::Table => ParameterType::Table(&[]),
    }
}
