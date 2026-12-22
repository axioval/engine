//! The file's JSON, read strictly: every member the adapter reads is typed,
//! a key stated twice in an object it reads is refused, and an index that
//! is no non-negative integer is refused where it stands.

use std::collections::BTreeMap;
use std::fmt;

use serde::Deserialize;
use serde::de::{self, Deserializer, IgnoredAny, MapAccess, SeqAccess, Visitor};
use serde_json::{Map, Number, Value};

/// What says whether the rest is worth reading.
#[derive(Deserialize)]
pub(crate) struct Header {
    #[serde(rename = "type")]
    pub(crate) kind: Option<String>,
    pub(crate) version: Option<Value>,
}

/// The members of a `CityJSON` object the adapter reads.
#[derive(Deserialize)]
pub(crate) struct File {
    pub(crate) transform: Transform,
    #[serde(default)]
    pub(crate) metadata: Option<Metadata>,
    #[serde(rename = "CityObjects")]
    pub(crate) objects: Objects,
    pub(crate) vertices: Vec<[i64; 3]>,
    #[serde(default, rename = "geometry-templates")]
    pub(crate) templates: Option<Templates>,
}

#[derive(Deserialize)]
pub(crate) struct Transform {
    pub(crate) scale: [f64; 3],
    pub(crate) translate: [f64; 3],
}

#[derive(Deserialize)]
pub(crate) struct Metadata {
    #[serde(default, rename = "referenceSystem")]
    pub(crate) reference_system: Option<String>,
}

#[derive(Default, Deserialize)]
pub(crate) struct Templates {
    #[serde(default)]
    pub(crate) templates: Vec<Geometry>,
    #[serde(default, rename = "vertices-templates")]
    pub(crate) vertices: Vec<[f64; 3]>,
}

#[derive(Deserialize)]
pub(crate) struct Object {
    #[serde(rename = "type")]
    pub(crate) kind: String,
    #[serde(default)]
    pub(crate) attributes: Attributes,
    #[serde(default)]
    pub(crate) geometry: Vec<Geometry>,
    #[serde(default)]
    pub(crate) parents: Vec<String>,
    #[serde(default)]
    pub(crate) children: Vec<String>,
}

#[derive(Deserialize)]
pub(crate) struct Geometry {
    #[serde(rename = "type")]
    pub(crate) kind: String,
    #[serde(default)]
    pub(crate) lod: Option<String>,
    pub(crate) boundaries: Boundary,
    #[serde(default)]
    pub(crate) template: Option<usize>,
    #[serde(default, rename = "transformationMatrix")]
    pub(crate) matrix: Option<[f64; 16]>,
    #[serde(default)]
    pub(crate) texture: Option<IgnoredAny>,
    #[serde(default)]
    pub(crate) material: Option<IgnoredAny>,
}

/// A geometry's nested arrays of vertex indices.
pub(crate) enum Boundary {
    Index(u32),
    List(Vec<Boundary>),
}

impl<'de> Deserialize<'de> for Boundary {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Nested;
        impl<'de> Visitor<'de> for Nested {
            type Value = Boundary;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a vertex index or an array of them")
            }
            fn visit_u64<E: de::Error>(self, index: u64) -> Result<Boundary, E> {
                u32::try_from(index)
                    .map(Boundary::Index)
                    .map_err(|_| E::custom(message!("vertex index {index} is out of range", index)))
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Boundary, A::Error> {
                let mut list = Vec::new();
                while let Some(item) = seq.next_element()? {
                    list.push(item);
                }
                Ok(Boundary::List(list))
            }
        }
        deserializer.deserialize_any(Nested)
    }
}

/// The city objects by id. JSON readers silently keep one of two objects
/// stated under one id; this one refuses the file.
pub(crate) struct Objects(pub(crate) BTreeMap<String, Object>);

impl<'de> Deserialize<'de> for Objects {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct ById;
        impl<'de> Visitor<'de> for ById {
            type Value = Objects;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("the city objects by id")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Objects, A::Error> {
                let mut objects = BTreeMap::new();
                while let Some(id) = map.next_key::<String>()? {
                    if objects.contains_key(&id) {
                        return Err(de::Error::custom(message!(
                            "two city objects have the id `{id}`",
                            id
                        )));
                    }
                    let object = map.next_value()?;
                    objects.insert(id, object);
                }
                Ok(Objects(objects))
            }
        }
        deserializer.deserialize_map(ById)
    }
}

/// A city object's attributes, none where the member is missing or null.
#[derive(Default)]
pub(crate) struct Attributes(pub(crate) Map<String, Value>);

impl<'de> Deserialize<'de> for Attributes {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        match Strict::deserialize(deserializer)?.0 {
            Value::Object(map) => Ok(Self(map)),
            Value::Null => Ok(Self::default()),
            _ => Err(de::Error::custom("`attributes` is no JSON object")),
        }
    }
}

/// A JSON value none of whose objects states a key twice.
struct Strict(Value);

impl<'de> Deserialize<'de> for Strict {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Any;
        impl<'de> Visitor<'de> for Any {
            type Value = Strict;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a JSON value")
            }
            fn visit_bool<E>(self, value: bool) -> Result<Strict, E> {
                Ok(Strict(Value::Bool(value)))
            }
            fn visit_i64<E>(self, value: i64) -> Result<Strict, E> {
                Ok(Strict(Value::Number(value.into())))
            }
            fn visit_u64<E>(self, value: u64) -> Result<Strict, E> {
                Ok(Strict(Value::Number(value.into())))
            }
            fn visit_f64<E: de::Error>(self, value: f64) -> Result<Strict, E> {
                Number::from_f64(value)
                    .map(|number| Strict(Value::Number(number)))
                    .ok_or_else(|| E::custom("a number is not finite"))
            }
            fn visit_str<E>(self, value: &str) -> Result<Strict, E> {
                Ok(Strict(Value::String(value.to_owned())))
            }
            fn visit_unit<E>(self) -> Result<Strict, E> {
                Ok(Strict(Value::Null))
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Strict, A::Error> {
                let mut list = Vec::new();
                while let Some(Strict(item)) = seq.next_element()? {
                    list.push(item);
                }
                Ok(Strict(Value::Array(list)))
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Strict, A::Error> {
                let mut object = Map::new();
                while let Some(key) = map.next_key::<String>()? {
                    if object.contains_key(&key) {
                        return Err(de::Error::custom(message!(
                            "the key `{key}` is stated twice",
                            key
                        )));
                    }
                    let Strict(value) = map.next_value()?;
                    object.insert(key, value);
                }
                Ok(Strict(Value::Object(object)))
            }
        }
        deserializer.deserialize_any(Any)
    }
}
