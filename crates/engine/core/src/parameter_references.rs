//! What an expression takes from the rule it is bound in (#665): `@name` in
//! place of a property, an object type or a step of a path.
//!
//! A definition can fix its requirement and leave to the rule which property it
//! reads, which objects it ranges over and which way it walks. Before anything
//! is checked the parameters stand in for their names, so that types, units and
//! concepts are checked on what the rule really asks:
//!
//! - a property `@name`, read or selected by, is the one the `propertyReference`
//!   parameter names,
//! - an object type `@name` is what the `selector` parameter selects,
//! - a step `@name` is the steps of the `stringList` parameter,
//! - in a `zone` node `@name` is the text of the `string` parameter: the zone,
//!   the kind of the zone stood in or the key read.
//!
//! An optional parameter the rule leaves out reads as `null` and selects
//! nothing, a table left out has no row, and an argument of a measured name
//! that is left out is not stated there either: a value that cannot be measured
//! without it is `null`, and so is what ranges over such a list. A path has to
//! be stated.

use std::collections::BTreeMap;

use axioval_ir::contract::{Expression, ParameterDefinition, ParameterValue};
use axioval_ir::measured::{self, MeasuredCall, MeasuredError};
use serde_json::{Map, Value, json};

use crate::EngineError;

/// The rule and what it states, for telling what a name stands for.
struct Stated<'a> {
    rule: &'a str,
    /// The parameter whose expression is read.
    within: &'a str,
    parameters: &'a BTreeMap<String, ParameterValue>,
    declared: &'a BTreeMap<String, ParameterDefinition>,
}

/// The parameter a text names, if it names one.
fn named(text: &str) -> Option<&str> {
    text.strip_prefix('@')
}

/// The members of a `zone` node that may name a parameter.
const ZONE_MEMBERS: [&str; 3] = ["zone", "standsIn", "value"];

/// The arguments of a measured name, each with its key.
fn arguments(call: &str) -> impl Iterator<Item = (&str, &str)> {
    call.split(';')
        .skip(1)
        .filter_map(|part| part.split_once('='))
        .map(|(key, value)| (key.trim(), value.trim()))
}

/// Puts the rule's parameters in place of their names in every expression among
/// `parameters`.
///
/// # Errors
///
/// [`EngineError::InvalidExpression`] at the place of a name that is no
/// parameter of the definition, or one of another kind.
pub(crate) fn bind(
    rule: &str,
    parameters: &mut BTreeMap<String, ParameterValue>,
    declared: &BTreeMap<String, ParameterDefinition>,
) -> Result<(), EngineError> {
    let mut bound = Vec::new();
    for (name, value) in parameters.iter() {
        let ParameterValue::Expression { value } = value else {
            continue;
        };
        let written = serde_json::to_value(value).unwrap_or_default();
        let stated = Stated {
            rule,
            within: name,
            parameters,
            declared,
        };
        if !names_any(&written) && !stated.leaves_out(&written) {
            continue;
        }
        let placed = stated.expression(written, name)?;
        let value: Expression = serde_json::from_value(placed)
            .map_err(|error| stated.refuse(name, error.to_string()))?;
        bound.push((
            name.clone(),
            ParameterValue::Expression {
                value: Box::new(value),
            },
        ));
    }
    parameters.extend(bound);
    Ok(())
}

/// Whether anything in a written expression names a parameter so.
fn names_any(value: &Value) -> bool {
    match value {
        Value::Object(members) => members.iter().any(|(key, member)| match member {
            Value::String(text) => {
                (matches!(key.as_str(), "property" | "objectType")
                    || is_zone(members) && ZONE_MEMBERS.contains(&key.as_str()))
                    && named(text).is_some()
            }
            Value::Array(items) if key == "path" => items
                .iter()
                .any(|item| item.as_str().and_then(named).is_some()),
            _ => names_any(member),
        }),
        Value::Array(items) => items.iter().any(names_any),
        _ => false,
    }
}

fn is_zone(members: &Map<String, Value>) -> bool {
    members.get("kind").and_then(Value::as_str) == Some("zone")
}

impl Stated<'_> {
    /// Puts the texts the rule states in a `zone` node; whether it still names
    /// a zone and what to read of it.
    fn zone(&self, members: &mut Map<String, Value>, path: &str) -> Result<bool, EngineError> {
        for key in ZONE_MEMBERS {
            let Some(name) = members.get(key).and_then(Value::as_str).and_then(named) else {
                continue;
            };
            match self.parameter(name, path)? {
                Some(ParameterValue::String { value }) => {
                    let text = json!(value);
                    members.insert(key.to_owned(), text);
                }
                // A key left out is none to read, and never the zone's id.
                None if key == "value" => return Ok(false),
                None => {
                    members.remove(key);
                }
                Some(_) => {
                    return Err(self.refuse(
                        path,
                        message!(
                            "`@{name}` stands for a text, so parameter `{name}` must be a string",
                            name
                        ),
                    ));
                }
            }
        }
        Ok(members.contains_key("zone") || members.contains_key("standsIn"))
    }

    /// Whether the definition declares a parameter the rule leaves out.
    fn unstated(&self, name: &str) -> bool {
        self.declared.contains_key(name) && !self.parameters.contains_key(name)
    }

    /// Whether anything in a written expression reads a parameter left out.
    fn leaves_out(&self, value: &Value) -> bool {
        match value {
            Value::Object(members) => {
                let text = |key: &str| members.get(key).and_then(Value::as_str);
                let node = match text("kind") {
                    Some("parameter" | "measured") => text("name"),
                    Some("lookup" | "lookup2" | "interpolate") => text("table"),
                    Some("property") => text("property"),
                    _ => None,
                };
                node.is_some_and(|name| {
                    self.unstated(name)
                        || arguments(name)
                            .any(|(_, value)| named(value).is_some_and(|name| self.unstated(name)))
                }) || members.values().any(|member| self.leaves_out(member))
            }
            Value::Array(items) => items.iter().any(|item| self.leaves_out(item)),
            _ => false,
        }
    }

    /// Whether the rule leaves out an argument a measured name cannot do
    /// without.
    fn unmeasurable(
        &self,
        call: &str,
        parse: impl Fn(&str) -> Result<MeasuredCall, MeasuredError>,
    ) -> bool {
        let stated = self.stated_call(call);
        stated != call
            && matches!(
                parse(&stated),
                Err(MeasuredError::Missing { .. } | MeasuredError::MissingOneOf { .. })
            )
    }

    /// A measured name without the arguments the rule leaves out.
    fn stated_call(&self, call: &str) -> String {
        let mut parts = call.split(';');
        let mut kept = parts.next().unwrap_or_default().to_owned();
        for part in parts {
            let left_out = part
                .split_once('=')
                .and_then(|(_, value)| named(value.trim()))
                .is_some_and(|name| self.unstated(name));
            if !left_out {
                kept.push(';');
                kept.push_str(part);
            }
        }
        kept
    }

    fn refuse(&self, path: &str, detail: String) -> EngineError {
        EngineError::InvalidExpression {
            rule: self.rule.to_owned(),
            parameter: self.within.to_owned(),
            path: path.to_owned(),
            detail,
        }
    }

    /// The parameter `name` stands for, `None` where the rule leaves it out.
    fn parameter(&self, name: &str, path: &str) -> Result<Option<&ParameterValue>, EngineError> {
        match self.parameters.get(name) {
            Some(value) => Ok(Some(value)),
            None if self.declared.contains_key(name) => Ok(None),
            None => Err(self.refuse(
                path,
                message!(
                    "`@{name}` names no parameter of the rule's definition",
                    name
                ),
            )),
        }
    }

    /// `value`, a node of an expression or something within one, with every
    /// name replaced. `path` is written as the expression checker writes it.
    fn expression(&self, value: Value, path: &str) -> Result<Value, EngineError> {
        match value {
            Value::Array(items) => items
                .into_iter()
                .enumerate()
                .map(|(index, item)| self.expression(item, &format!("{path}[{index}]")))
                .collect::<Result<Vec<_>, _>>()
                .map(Value::Array),
            Value::Object(mut members) => {
                let kind = members
                    .get("kind")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned();
                let path = if kind.is_empty() {
                    path.to_owned()
                } else {
                    format!("{path}.{kind}")
                };
                if let Some(replaced) = self.node(&kind, &mut members, &path)? {
                    return Ok(replaced);
                }
                let mut placed = Map::new();
                for (key, member) in members {
                    let at = if key == "operands" {
                        path.clone()
                    } else {
                        format!("{path}.{key}")
                    };
                    let member = if key == "path" {
                        self.steps(member, &at)?
                    } else {
                        self.expression(member, &at)?
                    };
                    placed.insert(key, member);
                }
                Ok(Value::Object(placed))
            }
            other => Ok(other),
        }
    }

    /// What stands in place of a whole node, or `None` where it stays, its own
    /// members put right.
    fn node(
        &self,
        kind: &str,
        members: &mut Map<String, Value>,
        path: &str,
    ) -> Result<Option<Value>, EngineError> {
        let name = |key: &str| {
            members
                .get(key)
                .and_then(Value::as_str)
                .and_then(named)
                .map(str::to_owned)
        };
        let (objects, property) = (name("objectType"), name("property"));
        let nothing = || json!({"kind": "not", "operand": {"kind": "all"}});
        let read = match kind {
            "parameter" => Some("name"),
            "lookup" | "lookup2" | "interpolate" => Some("table"),
            _ => None,
        };
        if read
            .and_then(|key| members.get(key))
            .and_then(Value::as_str)
            .is_some_and(|name| self.unstated(name))
        {
            return Ok(Some(json!({"kind": "null"})));
        }
        if kind == "zone" && !self.zone(members, path)? {
            return Ok(Some(json!({"kind": "null"})));
        }
        let listed = members
            .get("over")
            .filter(|over| over.get("kind").and_then(Value::as_str) == Some("measured"))
            .and_then(|over| over.get("name"))
            .and_then(Value::as_str);
        if listed.is_some_and(|list| self.unmeasurable(list, measured::parse_members)) {
            return Ok(Some(json!({"kind": "null"})));
        }
        let call = match kind {
            "measured" => Some("name"),
            "property"
                if members.get("propertySet").and_then(Value::as_str)
                    == Some(axioval_ir::MEASURED_SET) =>
            {
                Some("property")
            }
            _ => None,
        };
        if let Some(key) = call
            && let Some(Value::String(text)) = members.get(key)
        {
            if key == "property" && self.unmeasurable(text, measured::parse) {
                return Ok(Some(if members.contains_key("operator") {
                    nothing()
                } else {
                    json!({"kind": "null"})
                }));
            }
            let stated = self.stated_call(text);
            members.insert(key.to_owned(), json!(stated));
        }
        if let Some(name) = objects.filter(|_| kind == "entityType") {
            return match self.parameter(&name, path)? {
                None => Ok(Some(nothing())),
                Some(ParameterValue::Selector { value }) => {
                    Ok(Some(serde_json::to_value(value).unwrap_or_default()))
                }
                Some(_) => Err(self.refuse(
                    path,
                    message!(
                        "`@{name}` stands for objects, so parameter `{name}` must be a selector",
                        name
                    ),
                )),
            };
        }
        let Some(name) = property.filter(|_| kind == "property") else {
            return Ok(None);
        };
        match self.parameter(&name, path)? {
            None => Ok(Some(if members.contains_key("operator") {
                nothing()
            } else {
                json!({"kind": "null"})
            })),
            Some(ParameterValue::PropertyReference {
                property,
                property_set,
            }) => {
                members.insert("property".into(), json!(property));
                match property_set {
                    Some(set) => members.insert("propertySet".into(), json!(set)),
                    None => members.remove("propertySet"),
                };
                Ok(None)
            }
            Some(_) => Err(self.refuse(
                path,
                message!(
                    "`@{name}` stands for a property, so parameter `{name}` must be a property reference",
                    name
                ),
            )),
        }
    }

    /// The steps of a path, those a parameter holds in place of its name.
    fn steps(&self, path: Value, at: &str) -> Result<Value, EngineError> {
        let Value::Array(steps) = path else {
            return Ok(path);
        };
        let mut walked = Vec::with_capacity(steps.len());
        for (index, step) in steps.into_iter().enumerate() {
            let Some(name) = step.as_str().and_then(named) else {
                walked.push(step);
                continue;
            };
            let at = format!("{at}[{index}]");
            match self.parameter(name, &at)? {
                Some(ParameterValue::StringList { value }) => {
                    walked.extend(value.iter().map(|step| json!(step)));
                }
                None => {
                    return Err(self.refuse(
                        &at,
                        message!(
                            "the path walks `@{name}`, which the rule does not state",
                            name
                        ),
                    ));
                }
                Some(_) => {
                    return Err(self.refuse(
                        &at,
                        message!(
                            "`@{name}` stands for steps of a path, so parameter `{name}` must be a list of texts",
                            name
                        ),
                    ));
                }
            }
        }
        Ok(Value::Array(walked))
    }
}
