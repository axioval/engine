//! One walk of a document along the contract: whether it conforms, its
//! normal form, and the format version it needs.
//!
//! The contract is a JSON Schema of a small vocabulary, with five
//! annotations of MCS's own: `x-since`, the version that brought a part;
//! `x-optional-since`, the version from which a member may be left out;
//! `x-keyed-by`, the member of its entries a map is keyed by; `x-unique-by`,
//! the member no two entries of a list share; and `x-version`, the version of
//! the contract. A document reaches this module from the engine's own types,
//! which already have its shape; the walk still refuses whatever it does not
//! recognise.

use std::collections::BTreeMap;
use std::fmt;
use std::sync::LazyLock;

use axioval_ir::wording::Listed as _;
use regex::Regex;
use serde::{Deserialize, Deserializer};
use serde_json::{Map, Value};

use super::{FormatError, FormatVersion, NormalForm, canonical};

#[derive(Deserialize)]
struct Contract {
    #[cfg(test)]
    version: FormatVersion,
    types: BTreeMap<String, Schema>,
    /// Of the checks, measured values and measured member lists, those that
    /// came after the first version, or have parameters that did.
    checks: BTreeMap<String, Since>,
    values: BTreeMap<String, Since>,
    members: BTreeMap<String, Since>,
    /// The reserved property sets that came after the first version.
    sets: BTreeMap<String, FormatVersion>,
    /// The members that may name a parameter of the rule, `@name`, and since
    /// when: of any node, or as `zone.value` of those of one kind.
    references: BTreeMap<String, FormatVersion>,
}

#[derive(Deserialize)]
struct Since {
    since: Option<FormatVersion>,
    /// Each parameter, and as `key=@` that it takes one of the rule's.
    #[serde(default)]
    parameters: BTreeMap<String, FormatVersion>,
}

/// The parts of JSON Schema 2020-12 the contract uses.
#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Schema {
    #[serde(rename = "$ref")]
    reference: Option<String>,
    #[serde(rename = "const")]
    constant: Option<String>,
    one_of: Vec<Schema>,
    any_of: Vec<Schema>,
    #[serde(rename = "type", deserialize_with = "one_or_many")]
    types: Vec<String>,
    properties: BTreeMap<String, Schema>,
    required: Vec<String>,
    additional_properties: Option<Additional>,
    property_names: Option<Box<Schema>>,
    items: Option<Box<Schema>>,
    pattern: Option<Pattern>,
    minimum: Option<f64>,
    exclusive_minimum: Option<f64>,
    min_items: usize,
    min_properties: usize,
    unique_items: bool,
    default: Option<Value>,
    #[serde(rename = "x-since")]
    since: Option<FormatVersion>,
    /// Since when it may be left out.
    #[serde(rename = "x-optional-since")]
    optional_since: Option<FormatVersion>,
    #[serde(rename = "x-keyed-by")]
    keyed_by: Option<String>,
    #[serde(rename = "x-unique-by")]
    unique_by: Option<String>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Additional {
    Allowed(bool),
    As(Box<Schema>),
}

struct Pattern(Regex);

impl<'de> Deserialize<'de> for Pattern {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        Regex::new(&text)
            .map(Self)
            .map_err(serde::de::Error::custom)
    }
}

fn one_or_many<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<String>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Types {
        One(String),
        Many(Vec<String>),
    }
    Ok(match Types::deserialize(deserializer)? {
        Types::One(name) => vec![name],
        Types::Many(names) => names,
    })
}

static CONTRACT: LazyLock<Contract> = LazyLock::new(|| {
    serde_json::from_str(include_str!("contract.json"))
        .unwrap_or_else(|error| unreachable!("the embedded contract is well formed: {error}"))
});

/// The version of the embedded contract.
#[cfg(test)]
pub(super) fn contract_version() -> FormatVersion {
    CONTRACT.version
}

/// The normal form of `document`, a value of the contract's type `kind`.
pub(super) fn normalize(document: Value, kind: &str) -> Result<NormalForm, FormatError> {
    let mut walk = Walk {
        needs: FormatVersion::FIRST,
        needed_by: None,
    };
    let at = At::Document;
    let schema = CONTRACT
        .types
        .get(kind)
        .ok_or_else(|| at.refuse(message!("the format has no type `{kind}`", kind)))?;
    let document = walk.value(document, schema, &at)?;
    walk.registries(&document, &at);
    Ok(NormalForm {
        document,
        needs: walk.needs,
        needed_by: walk.needed_by,
    })
}

/// A place in a document.
#[derive(Clone, Copy)]
enum At<'a> {
    Document,
    Member(&'a At<'a>, &'a str),
    /// An entry of a map by its key, or of a list by its id.
    Entry(&'a At<'a>, &'a str),
    Item(&'a At<'a>, usize),
}

impl fmt::Display for At<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Document => Ok(()),
            Self::Member(Self::Document, name) => f.write_str(name),
            Self::Member(parent, name) => write!(f, "{parent}.{name}"),
            Self::Entry(parent, key) => write!(f, "{parent}[{key}]"),
            Self::Item(parent, index) => write!(f, "{parent}[{index}]"),
        }
    }
}

impl At<'_> {
    fn refuse(&self, detail: String) -> FormatError {
        FormatError {
            path: self.to_string(),
            detail,
        }
    }
}

struct Walk {
    needs: FormatVersion,
    needed_by: Option<String>,
}

impl Walk {
    /// Notes a part of the document that came with `since`; `name` is what
    /// it says there, for a part told by its value.
    fn came_with(&mut self, since: Option<FormatVersion>, at: &At<'_>, name: Option<&str>) {
        if let Some(since) = since
            && since > self.needs
        {
            self.needs = since;
            // A place, not words: the same in every language.
            let mut place = at.to_string();
            if let Some(name) = name {
                place.extend([" = ", name]);
            }
            self.needed_by = Some(place);
        }
    }

    fn value(
        &mut self,
        value: Value,
        schema: &'static Schema,
        at: &At<'_>,
    ) -> Result<Value, FormatError> {
        let (mut schema, mut name) = (schema, "");
        while let Some(reference) = &schema.reference {
            self.came_with(schema.since, at, None);
            (schema, name) = resolve(reference, at)?;
        }
        self.came_with(schema.since, at, None);
        let branches: Vec<&Schema> = schema.alternatives().filter(|b| !b.is_null()).collect();
        if !branches.is_empty() {
            return self.union(value, &branches, at);
        }
        let allows = |kind: &str| schema.types.iter().any(|name| name == kind);
        match value {
            Value::Object(members) if allows("object") => self.object(members, schema, at),
            Value::Array(items) if allows("array") => self.array(items, schema, at),
            Value::Bool(_) if allows("boolean") => Ok(value),
            Value::Number(number)
                if allows("number") || (allows("integer") && !number.is_f64()) =>
            {
                limits(number.as_f64(), schema).map_err(|detail| at.refuse(detail))?;
                Ok(Value::Number(number))
            }
            Value::String(text) if allows("string") => match &schema.pattern {
                Some(Pattern(pattern)) if !pattern.is_match(&text) => {
                    Err(at.refuse(mismatch(name, &text)))
                }
                _ => Ok(Value::String(text)),
            },
            other => Err(at.refuse(message!(
                "`{value}` is of another kind than the format states",
                value = other
            ))),
        }
    }

    fn union(
        &mut self,
        value: Value,
        branches: &[&'static Schema],
        at: &At<'_>,
    ) -> Result<Value, FormatError> {
        if branches.iter().all(|branch| branch.constant.is_some()) {
            let told = branches
                .iter()
                .find(|branch| branch.constant.as_deref() == value.as_str());
            return match told {
                Some(branch) => {
                    self.came_with(branch.since, at, value.as_str());
                    Ok(value)
                }
                None => Err(at.refuse(message!(
                    "`{value}` is none of {names}",
                    value = value.as_str().unwrap_or_default(),
                    names = branches
                        .iter()
                        .filter_map(|branch| branch.constant.as_deref())
                        .map(|name| format!("`{name}`"))
                        .collect::<Vec<_>>()
                        .listed(", ")
                ))),
            };
        }
        let Some(branch) = branches.iter().find(|branch| branch.fits(&value)) else {
            return Err(at.refuse("it has none of the forms the format states".into()));
        };
        let tag = branch
            .properties
            .values()
            .find_map(|part| part.constant.as_deref());
        self.came_with(branch.since, at, tag);
        self.value(value, branch, at)
    }

    fn object(
        &mut self,
        members: Map<String, Value>,
        schema: &'static Schema,
        at: &At<'_>,
    ) -> Result<Value, FormatError> {
        let mut normal = Map::new();
        for (name, member) in members {
            let required = schema.required.contains(&name);
            if let Some(part) = schema.properties.get(&name) {
                if part.constant.is_some() {
                    normal.insert(name, member);
                    continue;
                }
                // Null, where it may be stated, is absent, and what equals its
                // default says nothing.
                if member.is_null() && !required && part.is_nullable() {
                    continue;
                }
                let inner = At::Member(at, &name);
                let versions = (self.needs, self.needed_by.clone());
                let member = self.value(member, part, &inner)?;
                if !required && part.default.as_ref() == Some(&member) {
                    (self.needs, self.needed_by) = versions;
                    continue;
                }
                normal.insert(name, member);
                continue;
            }
            match &schema.additional_properties {
                Some(Additional::As(entry)) => {
                    let inner = At::Entry(at, &name);
                    if let Some(names) = &schema.property_names {
                        self.value(Value::String(name.clone()), names, &inner)?;
                    }
                    let member = self.value(member, entry, &inner)?;
                    if let Some(key) = &schema.keyed_by
                        && member.get(key).and_then(Value::as_str) != Some(&name)
                    {
                        return Err(inner.refuse(message!(
                            "is declared under the key `{key}`, not its id",
                            key = name
                        )));
                    }
                    normal.insert(name, member);
                }
                Some(Additional::Allowed(true)) => {
                    normal.insert(name, member);
                }
                Some(Additional::Allowed(false)) | None => {
                    return Err(at.refuse(message!("the format has no member `{name}`", name)));
                }
            }
        }
        for (name, part) in &schema.properties {
            if part.optional_since.is_some() && !normal.contains_key(name) {
                self.came_with(part.optional_since, at, Some(name));
            }
        }
        if let Some(missing) = schema
            .required
            .iter()
            .find(|name| !normal.contains_key(*name))
        {
            return Err(at.refuse(message!("it lacks `{missing}`", missing)));
        }
        if normal.len() < schema.min_properties {
            return Err(at.refuse("it must not be empty".into()));
        }
        Ok(Value::Object(normal))
    }

    fn array(
        &mut self,
        items: Vec<Value>,
        schema: &'static Schema,
        at: &At<'_>,
    ) -> Result<Value, FormatError> {
        if items.len() < schema.min_items {
            return Err(at.refuse("it must not be empty".into()));
        }
        let item = schema
            .items
            .as_deref()
            .ok_or_else(|| at.refuse("the format states no list here".into()))?;
        let mut normal: Vec<Value> = Vec::with_capacity(items.len());
        for (index, value) in items.into_iter().enumerate() {
            let id = value.get("id").and_then(Value::as_str).map(str::to_owned);
            let inner = match &id {
                Some(id) => At::Entry(at, id),
                None => At::Item(at, index),
            };
            let value = self.value(value, item, &inner)?;
            // An entry that is a text alone, such as a package named by its
            // id, is told by it.
            if let Some(key) = &schema.unique_by {
                let told = |entry: &Value| {
                    let name = entry.get(key).unwrap_or(entry).as_str();
                    name.map(str::to_owned)
                };
                if let Some(name) = told(&value)
                    && normal
                        .iter()
                        .any(|other| told(other).as_ref() == Some(&name))
                {
                    return Err(inner.refuse(message!("`{name}` is used twice in one list", name)));
                }
            }
            if schema.unique_items && normal.contains(&value) {
                return Err(inner.refuse(message!(
                    "`{name}` is used twice in one list",
                    name = canonical::text(&value)
                )));
            }
            normal.push(value);
        }
        Ok(Value::Array(normal))
    }

    /// Notes the versions of the checks and measured values the document
    /// names. Whether it may name them is for the compiler.
    fn registries(&mut self, value: &Value, at: &At<'_>) {
        match value {
            Value::Array(items) => {
                for (index, item) in items.iter().enumerate() {
                    self.registries(item, &At::Item(at, index));
                }
            }
            Value::Object(members) => {
                let text = |name: &str| members.get(name).and_then(Value::as_str);
                if let Some(check) = text("capability")
                    && let Some(entry) = CONTRACT.checks.get(check)
                {
                    let inner = At::Member(at, "capability");
                    self.came_with(entry.since, &inner, Some(check));
                    if let Some(Value::Object(parameters)) = members.get("parameters") {
                        for (name, since) in &entry.parameters {
                            if parameters.contains_key(name) {
                                let inner = At::Member(at, "parameters");
                                self.came_with(Some(*since), &At::Entry(&inner, name), None);
                            }
                        }
                    }
                }
                if text("propertySet") == Some(axioval_ir::MEASURED_SET)
                    && let Some(call) = text("property")
                {
                    self.measured(call, &CONTRACT.values, &At::Member(at, "property"));
                }
                if let Some(set) = text("propertySet")
                    && let Some(since) = CONTRACT.sets.get(set)
                {
                    self.came_with(Some(*since), &At::Member(at, "propertySet"), Some(set));
                }
                if text("kind") == Some("measured")
                    && let Some(call) = text("name")
                {
                    self.measured(call, &CONTRACT.members, &At::Member(at, "name"));
                }
                for (name, since) in &CONTRACT.references {
                    let name = match name.split_once('.') {
                        Some((kind, _))
                            if members.get("kind").and_then(Value::as_str) != Some(kind) =>
                        {
                            continue;
                        }
                        Some((_, name)) => name,
                        None => name,
                    };
                    let named = |value: &Value| {
                        value
                            .as_str()
                            .filter(|text| text.starts_with('@'))
                            .map(str::to_owned)
                    };
                    let reference = match members.get(name) {
                        Some(Value::Array(items)) => items.iter().find_map(named),
                        Some(member) => named(member),
                        None => None,
                    };
                    if let Some(reference) = reference {
                        self.came_with(Some(*since), &At::Member(at, name), Some(&reference));
                    }
                }
                for (name, member) in members {
                    self.registries(member, &At::Member(at, name));
                }
            }
            _ => {}
        }
    }

    fn measured(&mut self, call: &str, known: &'static BTreeMap<String, Since>, at: &At<'_>) {
        let mut parts = call.split(';');
        let name = parts.next().unwrap_or_default().trim().to_ascii_lowercase();
        let Some(entry) = known.get(&name) else {
            return;
        };
        self.came_with(entry.since, at, Some(&name));
        for part in parts {
            let (key, value) = part.split_once('=').unwrap_or((part, ""));
            let mut key = key.trim().to_ascii_lowercase();
            self.came_with(entry.parameters.get(&key).copied(), at, Some(&key));
            if value.trim_start().starts_with('@') {
                key.push_str("=@");
                self.came_with(entry.parameters.get(&key).copied(), at, Some(&key));
            }
        }
    }
}

/// The type `reference` names.
fn resolve(
    reference: &'static str,
    at: &At<'_>,
) -> Result<(&'static Schema, &'static str), FormatError> {
    let name = reference.rsplit('/').next().unwrap_or(reference);
    CONTRACT
        .types
        .get(name)
        .map(|schema| (schema, name))
        .ok_or_else(|| at.refuse(message!("the format has no type `{kind}`", kind = name)))
}

impl Schema {
    fn alternatives(&'static self) -> impl Iterator<Item = &'static Self> {
        self.one_of.iter().chain(&self.any_of)
    }

    fn is_null(&self) -> bool {
        self.types.len() == 1 && self.types[0] == "null"
    }

    /// Whether a member of this schema may be null.
    fn is_nullable(&self) -> bool {
        self.types.iter().any(|name| name == "null")
            || self.one_of.iter().chain(&self.any_of).any(Self::is_null)
    }

    /// Whether `value` has the outer shape of this schema: enough to tell
    /// the branch of a union that states it.
    fn fits(&'static self, value: &Value) -> bool {
        if let Some(reference) = &self.reference {
            return resolve(reference, &At::Document).is_ok_and(|(schema, _)| schema.fits(value));
        }
        if let Some(constant) = &self.constant {
            return value.as_str() == Some(constant);
        }
        let mut alternatives = self.alternatives().peekable();
        if alternatives.peek().is_some() {
            return alternatives.any(|branch| branch.fits(value));
        }
        let is = |kind: &str| self.types.iter().any(|name| name == kind);
        match value {
            Value::Null => is("null"),
            Value::Bool(_) => is("boolean"),
            Value::Number(_) => is("number") || is("integer"),
            Value::String(_) => is("string"),
            Value::Array(_) => is("array"),
            Value::Object(members) => {
                is("object")
                    && self.required.iter().all(|name| members.contains_key(name))
                    && self.properties.iter().all(|(name, part)| {
                        part.constant.is_none()
                            || members.get(name).and_then(Value::as_str) == part.constant.as_deref()
                    })
            }
        }
    }
}

/// Whether a number is one the format allows there.
fn limits(value: Option<f64>, schema: &Schema) -> Result<(), String> {
    let value = value.filter(|value| value.is_finite());
    let Some(value) = value else {
        return Err("it is no finite number".into());
    };
    if let Some(minimum) = schema.minimum
        && value < minimum
    {
        return Err(message!("it must be at least {minimum}", minimum));
    }
    if let Some(minimum) = schema.exclusive_minimum
        && value <= minimum
    {
        return Err(message!("it must be above {minimum}", minimum));
    }
    Ok(())
}

/// What a text of the contract's type `kind` must be, and `text` is not.
fn mismatch(kind: &str, text: &str) -> String {
    match kind {
        "ConceptReference" => message!(
            "`{text}` is neither an identifier with a scheme, such as `axioval:example.wall`, nor `@` and the name of a parameter",
            text
        ),
        "QualifiedId" => message!(
            "`{text}` is no identifier with a scheme, such as `axioval:example.wall`",
            text
        ),
        "Identifier" => message!(
            "`{text}` is no name of the format: a lowercase letter, then letters and digits, in parts joined by single `.`, `_` or `-`",
            text
        ),
        "SemanticVersion" => message!("`{text}` is no semantic version, such as `1.4.0`", text),
        "FormatVersion" => message!(
            "`{value}` is no format version, such as `0.2.0`",
            value = text
        ),
        "NonBlankText" => "it is blank".into(),
        "HttpsAddress" => message!(
            "`{text}` is no absolute `https:` address without credentials",
            text
        ),
        "PublicationDate" => message!(
            "`{text}` is no year, month or day, such as `2018`, `2018-12` or `2018-12-31`",
            text
        ),
        "PackagePath" => message!(
            "`{text}` is no path of a file in the package: relative, with `/`, and without empty, `.` or `..` parts",
            text
        ),
        "Sha256" => message!("`{text}` is no SHA-256 in lowercase hexadecimal", text),
        "PackageDigest" => message!(
            "`{text}` is no digest: `sha256:` and 64 lowercase hexadecimal digits",
            text
        ),
        "DerivedId" => message!(
            "`{text}` is no id here: it must not be blank or hold `:`, `;`, `|`, `/` or whitespace",
            text
        ),
        "CatalogueId" => message!(
            "`{text}` is no id here: it must not be blank or hold `:`, `;`, `|`, `/`, `#`, `=` or whitespace",
            text
        ),
        _ => message!("`{text}` is not what the format states here", text),
    }
}
