//! Object types a source's release has no class for (#512).
//!
//! A package binds one concept to every release of a schema, and a release
//! may lack the class: IFC4's `IfcDuctSegment` bound for an IFC2X3 model.
//! No object of that source is one, so a selector naming it selects nothing
//! there. A rule that silently selects nothing would read as a pass, so the
//! run reports each such object type once per rule and source, as an
//! unbound concept, beside what the rule decides about the objects its
//! other selectors do select.
//!
//! Only a selector including subtypes is reported: it asks the source's
//! hierarchy what its class is. One naming a class exactly
//! (`includeSubtypes: false`) compares names alone, matches nothing where
//! no object has the name, and says no more, as IDS facets need: a class a
//! release lacks matches nothing there and passes.
//!
//! The report is worked out from the plan and the sources alone, never from
//! what a selector came to be asked: it cannot depend on a short circuit,
//! on what another rule already derived, or on the order rules ran in.

use std::collections::{BTreeMap, BTreeSet};

use axioval_ir::{CLASSIFICATION_SET, Project, RuleId, SourceId, VALUE_SET};
use serde_json::Value;

use crate::concepts::{ConceptBindings, TypeHierarchyError};
use crate::{ExecutionPlan, ServiceRegistry, TypeHierarchyServiceHandle};

/// How a path names a relation the ruleset derives, before its id.
const RELATION: &str = "axioval:derived.relation;id=";

/// A definition of the plan a rule may read, by its kind and id.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
enum Definition {
    Classification(String),
    Grouping(String),
    Relation(String),
    Value(String),
    Role(String),
}

/// The object types a rule or definition selects with their subtypes, and
/// the definitions it reads.
#[derive(Clone, Debug, Default)]
struct Named {
    types: BTreeSet<String>,
    reads: BTreeSet<Definition>,
}

impl Named {
    /// What `value` names, read from how it is written, so that every place
    /// a selector may stand (a parameter, an aggregate's filter, a
    /// refinement) is covered alike.
    fn of(value: &impl serde::Serialize) -> Self {
        let mut named = Self::default();
        if let Ok(value) = serde_json::to_value(value) {
            named.walk(&value);
        }
        named
    }

    fn walk(&mut self, value: &Value) {
        match value {
            Value::Object(fields) => {
                let text = |name: &str| fields.get(name).and_then(Value::as_str);
                match text("kind") {
                    Some("entityType")
                        if fields.get("includeSubtypes") != Some(&Value::Bool(false)) =>
                    {
                        self.types.extend(text("objectType").map(str::to_owned));
                    }
                    Some("derivedClass") => self.reads.extend(
                        text("classification").map(|id| Definition::Classification(id.into())),
                    ),
                    Some("role") => self
                        .reads
                        .extend(text("role").map(|id| Definition::Role(id.into()))),
                    Some("derivedGroup" | "group") => self
                        .reads
                        .extend(text("grouping").map(|id| Definition::Grouping(id.into()))),
                    Some("derived") => self
                        .reads
                        .extend(text("name").map(|id| Definition::Value(id.into()))),
                    _ => {}
                }
                if let (Some(set), Some(property)) = (text("propertySet"), text("property")) {
                    if set == CLASSIFICATION_SET {
                        // `<id>` or `<id>;level=<n>`.
                        let id = property.split(';').next().unwrap_or(property);
                        self.reads.insert(Definition::Classification(id.into()));
                    } else if set == VALUE_SET {
                        self.reads.insert(Definition::Value(property.into()));
                    }
                }
                fields.values().for_each(|field| self.walk(field));
            }
            Value::Array(items) => items.iter().for_each(|item| self.walk(item)),
            Value::String(text) => {
                for (at, _) in text.match_indices(RELATION) {
                    let rest = &text[at + RELATION.len()..];
                    let end = rest.find([':', '|', ';', '+', ',']).unwrap_or(rest.len());
                    self.reads.insert(Definition::Relation(rest[..end].into()));
                }
            }
            _ => {}
        }
    }
}

/// What every definition of `plan` names.
fn definitions(plan: &ExecutionPlan) -> BTreeMap<Definition, Named> {
    let classifications = plan.classifications.iter().map(|definition| {
        (
            Definition::Classification(definition.id.clone()),
            Named::of(definition),
        )
    });
    let groupings = plan.groupings.iter().map(|definition| {
        (
            Definition::Grouping(definition.id.clone()),
            Named::of(definition),
        )
    });
    let relations = plan.relations.iter().map(|definition| {
        (
            Definition::Relation(definition.id.clone()),
            Named::of(definition),
        )
    });
    let values = plan
        .values
        .iter()
        .map(|(name, value)| (Definition::Value(name.clone()), Named::of(value)));
    let mut all: BTreeMap<Definition, Named> = classifications
        .chain(groupings)
        .chain(relations)
        .chain(values)
        .collect();
    for (role, needs) in plan.mappings.reads() {
        let named = all.entry(Definition::Role(role)).or_default();
        named.reads.extend(needs.into_iter().map(Definition::Role));
    }
    for (role, selector) in plan.mappings.stated() {
        let stated = Named::of(selector);
        let named = all
            .entry(Definition::Role(crate::roles::own(role)))
            .or_default();
        named.types.extend(stated.types);
        named.reads.extend(stated.reads);
    }
    all
}

/// The object types `own` names, itself or through the definitions it
/// reads.
fn types_named(own: Named, definitions: &BTreeMap<Definition, Named>) -> BTreeSet<String> {
    let mut types = own.types;
    let mut pending: Vec<Definition> = own.reads.into_iter().collect();
    let mut seen = BTreeSet::new();
    while let Some(next) = pending.pop() {
        if let Some(read) = definitions.get(&next)
            && seen.insert(next)
        {
            types.extend(read.types.iter().cloned());
            pending.extend(read.reads.iter().cloned());
        }
    }
    types
}

/// Why `object_type` selects nothing in `source`, whose objects are of
/// `kinds`: only where the source's hierarchy says another release of its
/// schema alone declares the class.
fn gap(
    object_type: &str,
    (source, kinds): (&SourceId, &BTreeSet<&str>),
    bindings: Option<&ConceptBindings>,
    hierarchy: &TypeHierarchyServiceHandle,
) -> Option<String> {
    let class = match bindings {
        // An unbound concept is reported by the objects it leaves open.
        Some(bindings) => bindings.object_type(object_type, source).ok()?,
        None => object_type,
    };
    // An object written as the class is one, whatever its release declares.
    if kinds.iter().any(|kind| kind.eq_ignore_ascii_case(class)) {
        return None;
    }
    // A kind the hierarchy cannot place is refused before the class is
    // looked at; any other kind tells.
    let why = kinds
        .iter()
        .find_map(|kind| match hierarchy.is_a(source, kind, class) {
            Err(TypeHierarchyError::UnknownType(_)) => None,
            Err(TypeHierarchyError::OtherReleaseAncestor(why)) => Some(Some(why)),
            _ => Some(None),
        })
        .flatten()?;
    Some(message!(
        "object type `{object_type}` selects nothing in source `{source}`: {why}",
        object_type,
        source,
        why
    ))
}

/// For each rule of `plan`, the object types it names (itself, or through
/// the classifications, groupings, relations and values it reads) whose
/// class a source's release lacks while another release declares it, with
/// the source and why; rules without one are left out.
pub(crate) fn of_rules(
    plan: &ExecutionPlan,
    project: &Project,
    services: &ServiceRegistry,
) -> BTreeMap<RuleId, Vec<(SourceId, String)>> {
    // Asked for the report alone, so it is no read of a host's evidence.
    let Some(hierarchy) = services.peek::<TypeHierarchyServiceHandle>() else {
        return BTreeMap::new();
    };
    let bindings = services.peek::<ConceptBindings>();
    let mut kinds: BTreeMap<&SourceId, BTreeSet<&str>> = BTreeMap::new();
    for object in project.objects() {
        kinds
            .entry(&object.id.source)
            .or_default()
            .insert(object.kind());
    }
    let definitions = definitions(plan);
    let mut told: BTreeMap<String, Vec<(SourceId, String)>> = BTreeMap::new();
    let mut gaps = BTreeMap::new();
    for rule in &plan.rules {
        let refinement = plan
            .refinements
            .get(&rule.id)
            .map(|refinement| (&refinement.severity_overrides, &refinement.categories));
        let named = Named::of(&(&rule.selector, &rule.parameters, refinement));
        let mut found = Vec::new();
        for object_type in types_named(named, &definitions) {
            let at = told.entry(object_type.clone()).or_insert_with(|| {
                kinds
                    .iter()
                    .filter_map(|(source, kinds)| {
                        gap(&object_type, (source, kinds), bindings, hierarchy)
                            .map(|why| ((*source).clone(), why))
                    })
                    .collect()
            });
            found.extend(at.iter().cloned());
        }
        if !found.is_empty() {
            gaps.insert(rule.id.clone(), found);
        }
    }
    gaps
}
