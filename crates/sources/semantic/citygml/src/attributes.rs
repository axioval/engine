//! A feature's simple properties as attributes of its city object.
//!
//! `CityGML` types its properties in a schema, so what is a number is known
//! by its name; a generic attribute states its type itself. A measure has a
//! unit, and is a quantity where the unit is known, or a value that cannot be
//! read: never a bare number.

use std::collections::BTreeMap;

use axioval_city::{ATTRIBUTES, Attribute};
use axioval_engine::expression::parse_whole_unit;
use axioval_ir::{PropertyValue, is_reserved_set};

use crate::geometry::numbers;
use crate::xml::{Key, Module, Node, Space};

/// The simple properties that are whole numbers.
const WHOLE: &[&str] = &[
    "storeysAboveGround",
    "storeysBelowGround",
    "yearOfConstruction",
    "yearOfDemolition",
];

/// A value and the name of its type, as `CityJSON` names the plain ones.
type Typed = Result<(PropertyValue, &'static str), String>;

/// Every simple property of `node` and every generic attribute, by set and
/// name.
pub(crate) fn read(node: &Node) -> BTreeMap<(String, String), Attribute> {
    let mut stated: BTreeMap<(String, String), Vec<Typed>> = BTreeMap::new();
    for property in &node.children {
        if let Some(plain) = plain(property) {
            stated
                .entry((ATTRIBUTES.to_owned(), property.name.to_string()))
                .or_default()
                .extend(plain);
        }
        generic(property, ATTRIBUTES, &mut stated);
        for held in &property.children {
            match (&*property.name, &*held.name) {
                ("genericAttribute", _) => generic_3(held, ATTRIBUTES, &mut stated),
                // Between which references it is measured is not carried.
                ("height", "Height") => {
                    if let Some(value) = held.child("value").and_then(plain) {
                        stated
                            .entry((ATTRIBUTES.to_owned(), "height".to_owned()))
                            .or_default()
                            .extend(value);
                    }
                }
                _ => {}
            }
        }
    }
    stated
        .into_iter()
        .map(|(key, values)| (key, attribute(values)))
        .collect()
}

/// The values of a property that holds text alone, `None` for any other.
fn plain(property: &Node) -> Option<Vec<Typed>> {
    let relation = property.attribute(Key::Href).is_some()
        || matches!(&*property.name, "lod" | "boundedBy" | "metaDataProperty");
    if !property.children.is_empty() || relation {
        return None;
    }
    let text = property.text();
    if let Some(unit) = property.attribute(Key::Unit) {
        // Storey heights are a list of measures, empty at most.
        return Some(match numbers(text) {
            Ok(values) => values
                .into_iter()
                .map(|value| measure(value, unit))
                .collect(),
            Err(why) => vec![Err(message!("is no measure: {why}", why))],
        });
    }
    if WHOLE.contains(&&*property.name) {
        return Some(vec![whole(text)]);
    }
    Some(vec![Ok((PropertyValue::String(text.to_owned()), "string"))])
}

fn whole(text: &str) -> Typed {
    text.parse()
        .map(|value| (PropertyValue::Integer(value), "integer"))
        .map_err(|_| message!("is `{text}`, no whole number", text))
}

/// `value` in `unit`, in the coherent unit of its dimension.
fn measure(value: f64, unit: &str) -> Typed {
    // The registers' names of a unit, whose last part is its symbol.
    let symbol = ["urn:adv:uom:", "urn:ogc:def:uom:UCUM::", "#"]
        .iter()
        .find_map(|prefix| unit.strip_prefix(prefix))
        .unwrap_or(unit);
    let symbol = match symbol {
        "metre" | "meter" | "metres" | "meters" => "m",
        "sqm" => "m2",
        "cbm" => "m3",
        symbol => symbol,
    };
    let unread = || message!("is stated in `{unit}`, a unit that cannot be read", unit);
    let written = parse_whole_unit(symbol).map_err(|_| unread())?;
    let value = written.coherent(value);
    if !value.is_finite() {
        return Err("overflows in coherent units".into());
    }
    match written.unit().dimension().map_err(|_| unread())? {
        Some(dimension) => Ok((PropertyValue::Quantity { value, dimension }, "measure")),
        None => Ok((PropertyValue::Decimal(value), "number")),
    }
}

/// The generic attributes `property` is or holds: in version 2.0 an element
/// naming itself, `<gen:stringAttribute name="…"><gen:value>…`.
fn generic(property: &Node, set: &str, stated: &mut BTreeMap<(String, String), Vec<Typed>>) {
    if property.space != Space::City(Module::Generics) {
        return;
    }
    let Some(name) = property
        .attribute(Key::Name)
        .filter(|name| !name.is_empty())
    else {
        return;
    };
    if &*property.name == "genericAttributeSet" {
        // A set of a name the engine keeps cannot be told from its own.
        if !is_reserved_set(name) {
            for member in &property.children {
                generic(member, name, stated);
            }
        }
        return;
    }
    let kind = property.name.strip_suffix("Attribute").unwrap_or_default();
    if let Some(typed) = typed(kind, property.child("value")) {
        stated
            .entry((set.to_owned(), name.to_owned()))
            .or_default()
            .push(typed);
    }
}

/// The generic attribute `held`, as version 3.0 writes it: its name and value
/// both elements, `<gen:StringAttribute><gen:name>…</gen:name><gen:value>…`.
fn generic_3(held: &Node, set: &str, stated: &mut BTreeMap<(String, String), Vec<Typed>>) {
    let Some(name) = held
        .child("name")
        .map(Node::text)
        .filter(|name| held.space == Space::City(Module::Generics) && !name.is_empty())
    else {
        return;
    };
    if &*held.name == "GenericAttributeSet" {
        if !is_reserved_set(name) {
            for member in held
                .children
                .iter()
                .filter(|child| &*child.name == "genericAttribute")
                .flat_map(|child| &child.children)
            {
                generic_3(member, name, stated);
            }
        }
        return;
    }
    let kind = held.name.strip_suffix("Attribute").unwrap_or_default();
    if let Some(typed) = typed(&kind.to_ascii_lowercase(), held.child("value")) {
        stated
            .entry((set.to_owned(), name.to_owned()))
            .or_default()
            .push(typed);
    }
}

/// A generic attribute's `value` by the `kind` its element states; `None` for
/// no kind of one.
fn typed(kind: &str, value: Option<&Node>) -> Option<Typed> {
    let text = value.map_or("", Node::text);
    Some(match kind {
        "string" | "uri" | "date" | "code" => {
            Ok((PropertyValue::String(text.to_owned()), "string"))
        }
        "int" => whole(text),
        "double" => match numbers(text).as_deref() {
            Ok([value]) => Ok((PropertyValue::Decimal(*value), "number")),
            _ => Err(message!("is `{text}`, no number", text)),
        },
        "measure" => {
            let unit = value.and_then(|value| value.attribute(Key::Unit));
            match (numbers(text).as_deref(), unit) {
                (Ok([value]), Some(unit)) => measure(*value, unit),
                (Ok([_]), None) => Err("is a measure without a unit".into()),
                _ => Err(message!("is `{text}`, no number", text)),
            }
        }
        _ => return None,
    })
}

/// The values stated under one name as one attribute: none is null, several
/// a list.
fn attribute(mut values: Vec<Typed>) -> Attribute {
    if values.len() > 1 {
        return Attribute {
            value: values
                .into_iter()
                .map(|value| value.map(|(value, _)| value))
                .collect::<Result<_, _>>()
                .map(PropertyValue::List),
            data_type: None,
        };
    }
    match values.pop() {
        None => Attribute {
            value: Ok(PropertyValue::Null),
            data_type: None,
        },
        // An empty element states no value.
        Some(Ok((PropertyValue::String(text), kind))) if text.is_empty() => Attribute {
            value: Ok(PropertyValue::Null),
            data_type: Some(kind.to_owned()),
        },
        Some(Ok((value, kind))) => Attribute {
            value: Ok(value),
            data_type: Some(kind.to_owned()),
        },
        Some(Err(why)) => Attribute {
            value: Err(why),
            data_type: None,
        },
    }
}
