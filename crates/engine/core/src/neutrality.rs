//! Where rules name a source's own words (#697).
//!
//! A path that says `IfcRelVoidsElement` or a measured value of
//! `to=IfcWall` works on models of one schema only, and nobody notices until
//! the first model of another arrives. Most of these words have a neutral
//! form: a relationship kind, a selector, a role. What a schema's words are
//! only its adapter knows ([`SourceWords`]).

use std::collections::BTreeSet;

use axioval_ir::measured::{MeasuredArgument, MeasuredCall, parse, parse_members};
use axioval_ir::wording::Listed as _;
use axioval_ir::{DefinitionPackage, MEASURED_SET, RuleSetPackage};
use serde_json::Value;

use crate::draft::Diagnostic;
use crate::path::PathSegment;
use crate::relationships::RelationshipKind;

/// The words of the schemas a source adapter reads.
pub trait SourceWords: Send + Sync {
    /// Whether `name` is a relationship of a schema: the neutral kind that says
    /// the same, `Some(None)` where there is none, `None` for no relationship.
    fn relationship(&self, name: &str) -> Option<Option<RelationshipKind>>;

    /// Whether `name` is a class of a schema.
    fn class(&self, name: &str) -> bool;
}

/// A code of [`Diagnostic::code`]: a relationship named as a schema does.
pub const SOURCE_RELATIONSHIP: &str = "sourceRelationship";
/// A code of [`Diagnostic::code`]: a class named in a measured value.
pub const SOURCE_CLASS: &str = "sourceClass";
/// A code of [`Diagnostic::code`]: an object type or property bound to the
/// names of schemas.
pub const BOUND_CONCEPT: &str = "boundConcept";

/// Every place `rulesets` name a word of a source, themselves or in the rule
/// definitions of `definitions` they use, and every concept with external
/// names they read. A package of mappings may use such words and is passed
/// over.
#[must_use]
pub fn words_of_a_source(
    words: &[&dyn SourceWords],
    definitions: &[DefinitionPackage],
    rulesets: &[RuleSetPackage],
) -> Vec<Diagnostic> {
    let mut found = Vec::new();
    for ruleset in rulesets {
        let Ok(document) = serde_json::to_value(ruleset) else {
            continue;
        };
        found.extend(in_document(words, &document));
        let named = texts(&document);
        for package in definitions.iter().filter(|package| {
            ruleset
                .definition_packages
                .iter()
                .any(|used| used.id() == package.package.id)
        }) {
            for (id, definition) in &package.definitions {
                if named.contains(id.as_str())
                    && let Ok(document) = serde_json::to_value(definition)
                {
                    found.extend(in_document(words, &document).into_iter().map(
                        |mut diagnostic| {
                            diagnostic.message = message!(
                                "definition `{id}`: {message}",
                                id,
                                message = diagnostic.message
                            );
                            diagnostic
                        },
                    ));
                }
            }
            found.extend(bound(package, &named));
        }
    }
    let mut seen = BTreeSet::new();
    found.retain(|diagnostic| {
        seen.insert((
            diagnostic.message.clone(),
            diagnostic.rule.clone(),
            diagnostic.pointer.clone(),
        ))
    });
    found
}

/// The concepts of `package` with external names among `named`.
fn bound(package: &DefinitionPackage, named: &BTreeSet<&str>) -> Vec<Diagnostic> {
    let types = package
        .object_types
        .values()
        .map(|concept| (&concept.id, &concept.external_names, true));
    let properties = package
        .properties
        .values()
        .map(|concept| (&concept.id, &concept.external_names, false));
    types
        .chain(properties)
        .filter(|(id, names, _)| !names.is_empty() && named.contains(id.as_str()))
        .map(|(id, names, is_type)| {
            let called: BTreeSet<&str> = names.iter().map(|name| name.name.as_str()).collect();
            let called = called.into_iter().collect::<Vec<_>>().listed(", ");
            Diagnostic {
                code: BOUND_CONCEPT.into(),
                message: if is_type {
                    message!(
                        "the rules select by `{id}`, which `{package}` binds to {called}; a role leaves that to a mapping",
                        id,
                        package = package.package.id,
                        called
                    )
                } else {
                    message!(
                        "the rules read `{id}`, which `{package}` binds to {called}; without external names a mapping reads it",
                        id,
                        package = package.package.id,
                        called
                    )
                },
                ..Diagnostic::default()
            }
        })
        .collect()
}

/// Every text in `value`.
fn texts(value: &Value) -> BTreeSet<&str> {
    fn walk<'v>(value: &'v Value, found: &mut BTreeSet<&'v str>) {
        match value {
            Value::String(text) => {
                found.insert(text);
            }
            Value::Array(items) => items.iter().for_each(|item| walk(item, found)),
            Value::Object(fields) => fields.values().for_each(|field| walk(field, found)),
            _ => {}
        }
    }
    let mut found = BTreeSet::new();
    walk(value, &mut found);
    found
}

/// Every place `document`, a rule, a ruleset or a rule definition as JSON,
/// names a word of a source, with the pointer to it and the rule it stands
/// in.
#[must_use]
pub fn in_document(words: &[&dyn SourceWords], document: &Value) -> Vec<Diagnostic> {
    let mut walk = Walk {
        words,
        found: Vec::new(),
        rule: None,
    };
    walk.value(document, &mut String::new());
    walk.found
}

struct Walk<'w> {
    words: &'w [&'w dyn SourceWords],
    found: Vec<Diagnostic>,
    rule: Option<String>,
}

impl Walk<'_> {
    fn value(&mut self, value: &Value, at: &mut String) {
        match value {
            Value::Object(fields) => {
                let text = |name: &str| fields.get(name).and_then(Value::as_str);
                let before = self.rule.clone();
                if fields.contains_key("definitionId") {
                    self.rule = text("id").map(ToOwned::to_owned);
                }
                if text("propertySet") == Some(MEASURED_SET) {
                    self.measured(text("property"), false, &format!("{at}/property"));
                }
                if text("kind") == Some("measured") {
                    self.measured(text("name"), true, &format!("{at}/name"));
                }
                for (name, field) in fields {
                    let end = at.len();
                    at.push('/');
                    at.push_str(&name.replace('~', "~0").replace('/', "~1"));
                    self.value(field, at);
                    at.truncate(end);
                }
                self.rule = before;
            }
            Value::Array(items) => {
                for (index, item) in items.iter().enumerate() {
                    let end = at.len();
                    at.push('/');
                    at.push_str(&index.to_string());
                    // Steps come in lists; a text elsewhere is no step.
                    if let Some(step) = item.as_str() {
                        self.step(step, at);
                    }
                    self.value(item, at);
                    at.truncate(end);
                }
            }
            _ => {}
        }
    }

    fn measured(&mut self, name: Option<&str>, list: bool, at: &str) {
        let read = |name: &str| -> Option<MeasuredCall> {
            if list {
                parse_members(name).ok()
            } else {
                parse(name).ok()
            }
        };
        let Some(call) = name.and_then(read) else {
            return;
        };
        for (key, argument) in &call.arguments {
            match argument {
                MeasuredArgument::Path(steps) => {
                    for step in steps.iter().flat_map(|path| path.split_whitespace()) {
                        self.step(step, at);
                    }
                }
                MeasuredArgument::SourceKind(kinds) => {
                    for class in kinds.split(',').map(str::trim) {
                        if self.words.iter().any(|words| words.class(class)) {
                            self.push(
                                SOURCE_CLASS,
                                message!(
                                    "`{call}` takes `{key}` as the class `{class}` of a format; `{key}=@name` takes a selector parameter",
                                    call = call.name(),
                                    key,
                                    class
                                ),
                                at,
                            );
                        }
                    }
                }
                _ => {}
            }
        }
    }

    /// The relationships `step` names, where it is one.
    fn step(&mut self, step: &str, at: &str) {
        let Ok(segment) = PathSegment::parse(step) else {
            return;
        };
        for relationship in segment.relationships() {
            let name = relationship.as_str();
            let known = self.words.iter().find_map(|words| words.relationship(name));
            match known {
                None => {}
                Some(Some(kind)) => {
                    let neutral = kind.relationship();
                    self.push(
                        SOURCE_RELATIONSHIP,
                        message!(
                            "`{name}` is a relationship of a format; every source answers `{neutral}`",
                            name,
                            neutral = neutral.as_str()
                        ),
                        at,
                    );
                    if let Some(last) = self.found.last_mut() {
                        last.suggestion = Some(neutral.as_str().to_owned());
                    }
                }
                Some(None) => self.push(
                    SOURCE_RELATIONSHIP,
                    message!(
                        "`{name}` is a relationship of a format, and no neutral kind says the same",
                        name
                    ),
                    at,
                ),
            }
        }
    }

    fn push(&mut self, code: &str, message: String, at: &str) {
        self.found.push(Diagnostic {
            code: code.into(),
            message,
            rule: self.rule.clone(),
            pointer: Some(at.to_owned()),
            ..Diagnostic::default()
        });
    }
}
