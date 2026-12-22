use serde::de::{
    self, DeserializeOwned, DeserializeSeed, IntoDeserializer, Visitor, value::StrDeserializer,
};

use crate::float::{Shortest, from_half, shortest};
use crate::ser::{ARRAY, DOUBLE, FALSE, HALF, MAP, NEGATIVE, NULL, SINGLE, TEXT, TRUE, UNSIGNED};
use crate::{Error, Limits, Problem};

/// Reads the one value `input` holds, under the default [`Limits`].
///
/// Members the type ignores are checked but not reported; see
/// [`from_slice_exact`](crate::from_slice_exact).
///
/// # Errors
///
/// Anything but the deterministic encoding of one value the type accepts.
pub fn from_slice<T: DeserializeOwned>(input: &[u8]) -> Result<T, Error> {
    from_slice_with(input, Limits::default())
}

/// [`from_slice`] under `limits`.
///
/// # Errors
///
/// As [`from_slice`].
pub fn from_slice_with<T: DeserializeOwned>(input: &[u8], limits: Limits) -> Result<T, Error> {
    let mut reader = Reader::new(input, limits);
    let value = T::deserialize(&mut reader).map_err(|error| error.or_at(reader.at))?;
    reader.end()?;
    Ok(value)
}

/// Checks that `input` is the deterministic encoding of one value, whatever
/// it means.
///
/// # Errors
///
/// As [`from_slice`], for a type accepting everything.
pub fn validate(input: &[u8], limits: Limits) -> Result<(), Error> {
    let mut reader = Reader::new(input, limits);
    reader.skip()?;
    reader.end()
}

/// The text of the encoded `key`, to name it in an error.
pub(crate) fn key_text(key: &[u8]) -> String {
    let start = match key.first() {
        Some(byte) => match byte & 0x1f {
            24 => 2,
            25 => 3,
            26 => 5,
            27 => 9,
            _ => 1,
        },
        None => 0,
    };
    String::from_utf8_lossy(key.get(start..).unwrap_or_default()).into_owned()
}

/// One item, or the head of an array or a map.
pub(crate) enum Item<'de> {
    Unsigned(u64),
    Negative(i64),
    Text(&'de str),
    Array(usize),
    Map(usize),
    Bool(bool),
    Null,
    Float(f64),
}

pub(crate) struct Reader<'de> {
    pub(crate) input: &'de [u8],
    pub(crate) at: usize,
    depth: usize,
    items: usize,
    limits: Limits,
}

impl<'de> Reader<'de> {
    pub(crate) fn new(input: &'de [u8], limits: Limits) -> Self {
        Self {
            input,
            at: 0,
            depth: 0,
            items: 0,
            limits,
        }
    }

    pub(crate) fn end(&self) -> Result<(), Error> {
        if self.at == self.input.len() {
            Ok(())
        } else {
            Err(Error::at(Problem::Trailing, self.at))
        }
    }

    fn take(&mut self, count: usize) -> Result<&'de [u8], Error> {
        let bytes = self
            .input
            .get(self.at..)
            .and_then(|rest| rest.get(..count))
            .ok_or_else(|| Error::at(Problem::Truncated, self.at))?;
        self.at += count;
        Ok(bytes)
    }

    fn number<const N: usize>(&mut self) -> Result<[u8; N], Error> {
        let mut bytes = [0; N];
        bytes.copy_from_slice(self.take(N)?);
        Ok(bytes)
    }

    /// The argument of the head whose initial byte, at `start`, is `initial`.
    fn argument(&mut self, initial: u8, start: usize) -> Result<u64, Error> {
        let (argument, least) = match initial & 0x1f {
            short @ 0..=23 => (u64::from(short), 0),
            24 => (u64::from(u8::from_be_bytes(self.number()?)), 24),
            25 => (u64::from(u16::from_be_bytes(self.number()?)), 1 << 8),
            26 => (u64::from(u32::from_be_bytes(self.number()?)), 1 << 16),
            27 => (u64::from_be_bytes(self.number()?), 1 << 32),
            _ => return Err(Error::at(Problem::Unsupported(initial), start)),
        };
        if argument < least {
            return Err(Error::at(Problem::NotShortest, start));
        }
        Ok(argument)
    }

    /// A count of things of at least `size` bytes each, all still to come.
    fn count(&self, argument: u64, size: usize, start: usize) -> Result<usize, Error> {
        usize::try_from(argument)
            .ok()
            .filter(|&count| count <= (self.input.len() - self.at) / size)
            .ok_or_else(|| Error::at(Problem::Truncated, start))
    }

    /// The next item, checked; an array or a map up to its first entry.
    pub(crate) fn item(&mut self) -> Result<Item<'de>, Error> {
        let start = self.at;
        self.items += 1;
        if self.items > self.limits.max_items {
            return Err(Error::at(
                Problem::TooManyItems(self.limits.max_items),
                start,
            ));
        }
        let [initial] = self.number()?;
        Ok(match initial >> 5 {
            UNSIGNED => Item::Unsigned(self.argument(initial, start)?),
            NEGATIVE => {
                let argument = i64::try_from(self.argument(initial, start)?)
                    .map_err(|_| Error::at(Problem::IntegerRange, start))?;
                Item::Negative(!argument)
            }
            TEXT => {
                let argument = self.argument(initial, start)?;
                let length = self.count(argument, 1, start)?;
                let bytes = self.take(length)?;
                Item::Text(
                    std::str::from_utf8(bytes).map_err(|_| Error::at(Problem::NotUtf8, start))?,
                )
            }
            ARRAY => {
                let argument = self.argument(initial, start)?;
                Item::Array(self.count(argument, 1, start)?)
            }
            MAP => {
                let argument = self.argument(initial, start)?;
                Item::Map(self.count(argument, 2, start)?)
            }
            _ => match initial {
                FALSE => Item::Bool(false),
                TRUE => Item::Bool(true),
                NULL => Item::Null,
                HALF | SINGLE | DOUBLE => Item::Float(self.float(initial, start)?),
                _ => return Err(Error::at(Problem::Unsupported(initial), start)),
            },
        })
    }

    fn float(&mut self, initial: u8, start: usize) -> Result<f64, Error> {
        let value = match initial {
            HALF => from_half(u16::from_be_bytes(self.number()?)).unwrap_or(f64::NAN),
            SINGLE => f64::from(f32::from_be_bytes(self.number()?)),
            _ => f64::from_be_bytes(self.number()?),
        };
        if !value.is_finite() {
            return Err(Error::at(Problem::NotFinite, start));
        }
        let form = match shortest(value) {
            Shortest::Half(_) => HALF,
            Shortest::Single(_) => SINGLE,
            Shortest::Double(_) => DOUBLE,
        };
        if form != initial {
            return Err(Error::at(Problem::NotShortest, start));
        }
        Ok(value)
    }

    pub(crate) fn enter(&mut self) -> Result<(), Error> {
        self.depth += 1;
        if self.depth > self.limits.max_depth {
            return Err(Error::at(Problem::TooDeep(self.limits.max_depth), self.at));
        }
        Ok(())
    }

    pub(crate) fn leave(&mut self) {
        self.depth -= 1;
    }

    /// The next key of a map whose last one was `previous`, which it
    /// replaces.
    pub(crate) fn key(&mut self, previous: &mut Option<&'de [u8]>) -> Result<&'de str, Error> {
        let start = self.at;
        let Item::Text(text) = self.item()? else {
            return Err(Error::at(Problem::KeyNotText, start));
        };
        let key = &self.input[start..self.at];
        match *previous {
            Some(last) if last == key => {
                return Err(Error::at(Problem::DuplicateKey(text.to_owned()), start));
            }
            Some(last) if last > key => {
                return Err(Error::at(Problem::KeyOrder(text.to_owned()), start));
            }
            _ => *previous = Some(key),
        }
        Ok(text)
    }

    /// Checks one whole value and passes over it.
    pub(crate) fn skip(&mut self) -> Result<(), Error> {
        match self.item()? {
            Item::Array(count) => {
                self.enter()?;
                for _ in 0..count {
                    self.skip()?;
                }
                self.leave();
            }
            Item::Map(count) => {
                self.enter()?;
                let mut previous = None;
                for _ in 0..count {
                    self.key(&mut previous)?;
                    self.skip()?;
                }
                self.leave();
            }
            _ => {}
        }
        Ok(())
    }

    fn is_null(&self) -> bool {
        self.input.get(self.at) == Some(&NULL)
    }
}

/// The entries of an array or a map still to be read.
struct Entries<'a, 'de> {
    reader: &'a mut Reader<'de>,
    left: usize,
    previous: Option<&'de [u8]>,
}

impl<'a, 'de> Entries<'a, 'de> {
    fn read<V>(
        reader: &'a mut Reader<'de>,
        count: usize,
        read: impl FnOnce(&mut Entries<'_, 'de>) -> Result<V, Error>,
    ) -> Result<V, Error> {
        reader.enter()?;
        let mut entries = Entries {
            reader: &mut *reader,
            left: count,
            previous: None,
        };
        let value = read(&mut entries)?;
        if entries.left > 0 {
            let message = format!("{} more entries than expected", entries.left);
            return Err(Error::at(Problem::Contract(message), reader.at));
        }
        reader.leave();
        Ok(value)
    }
}

impl<'de> de::SeqAccess<'de> for Entries<'_, 'de> {
    type Error = Error;

    fn next_element_seed<T: DeserializeSeed<'de>>(
        &mut self,
        seed: T,
    ) -> Result<Option<T::Value>, Error> {
        if self.left == 0 {
            return Ok(None);
        }
        self.left -= 1;
        seed.deserialize(&mut *self.reader).map(Some)
    }

    /// At most the bytes left, as the count was checked against them; what
    /// `serde` allocates for a hint is bounded besides.
    fn size_hint(&self) -> Option<usize> {
        Some(self.left)
    }
}

impl<'de> de::MapAccess<'de> for Entries<'_, 'de> {
    type Error = Error;

    fn next_key_seed<K: DeserializeSeed<'de>>(
        &mut self,
        seed: K,
    ) -> Result<Option<K::Value>, Error> {
        if self.left == 0 {
            return Ok(None);
        }
        self.left -= 1;
        let key = self.reader.key(&mut self.previous)?;
        seed.deserialize(Key(key)).map(Some)
    }

    fn next_value_seed<V: DeserializeSeed<'de>>(&mut self, seed: V) -> Result<V::Value, Error> {
        seed.deserialize(&mut *self.reader)
    }

    fn size_hint(&self) -> Option<usize> {
        Some(self.left)
    }
}

impl<'de> de::Deserializer<'de> for &mut Reader<'de> {
    type Error = Error;

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        match self.item()? {
            Item::Unsigned(value) => visitor.visit_u64(value),
            Item::Negative(value) => visitor.visit_i64(value),
            Item::Text(value) => visitor.visit_borrowed_str(value),
            Item::Bool(value) => visitor.visit_bool(value),
            Item::Null => visitor.visit_unit(),
            Item::Float(value) => visitor.visit_f64(value),
            Item::Array(count) => Entries::read(self, count, |entries| visitor.visit_seq(entries)),
            Item::Map(count) => Entries::read(self, count, |entries| visitor.visit_map(entries)),
        }
    }

    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        if self.is_null() {
            self.item()?;
            visitor.visit_none()
        } else {
            visitor.visit_some(self)
        }
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        _: &'static str,
        visitor: V,
    ) -> Result<V::Value, Error> {
        visitor.visit_newtype_struct(self)
    }

    /// A variant's name, or a map of it to its content.
    fn deserialize_enum<V: Visitor<'de>>(
        self,
        _: &'static str,
        _: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Error> {
        let start = self.at;
        match self.item()? {
            Item::Text(variant) => visitor.visit_enum(variant.into_deserializer()),
            Item::Map(1) => Entries::read(self, 1, |entries| {
                visitor.visit_enum(Variant {
                    entries: Entries {
                        reader: &mut *entries.reader,
                        left: std::mem::take(&mut entries.left),
                        previous: None,
                    },
                })
            }),
            _ => {
                let message = "expected a variant's name, or a map of it to its content";
                Err(Error::at(Problem::Contract(message.into()), start))
            }
        }
    }

    fn deserialize_ignored_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        self.skip()?;
        visitor.visit_unit()
    }

    serde::forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string
        bytes byte_buf unit unit_struct seq tuple tuple_struct map struct
        identifier
    }
}

struct Variant<'a, 'de> {
    entries: Entries<'a, 'de>,
}

impl<'a, 'de> de::EnumAccess<'de> for Variant<'a, 'de> {
    type Error = Error;
    type Variant = Content<'a, 'de>;

    fn variant_seed<V: DeserializeSeed<'de>>(
        mut self,
        seed: V,
    ) -> Result<(V::Value, Content<'a, 'de>), Error> {
        let key = self.entries.reader.key(&mut self.entries.previous)?;
        let variant = seed.deserialize(Key(key))?;
        Ok((variant, Content(self.entries.reader)))
    }
}

/// The content of a variant that has some.
struct Content<'a, 'de>(&'a mut Reader<'de>);

impl<'de> de::VariantAccess<'de> for Content<'_, 'de> {
    type Error = Error;

    fn unit_variant(self) -> Result<(), Error> {
        de::Deserialize::deserialize(self.0)
    }
    fn newtype_variant_seed<T: DeserializeSeed<'de>>(self, seed: T) -> Result<T::Value, Error> {
        seed.deserialize(self.0)
    }
    fn tuple_variant<V: Visitor<'de>>(self, _: usize, visitor: V) -> Result<V::Value, Error> {
        de::Deserializer::deserialize_any(self.0, visitor)
    }
    fn struct_variant<V: Visitor<'de>>(
        self,
        _: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Error> {
        de::Deserializer::deserialize_any(self.0, visitor)
    }
}

/// A map key, read as text or as what JSON writes as text.
struct Key<'de>(&'de str);

macro_rules! read_from_text {
    ($($method:ident: $type:ty => $visit:ident),* $(,)?) => {
        $(fn $method<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
            match self.0.parse::<$type>() {
                // Only as the writer spells it: `+1` and `01` are other keys.
                Ok(value) if value.to_string() == self.0 => visitor.$visit(value),
                _ => visitor.visit_borrowed_str(self.0),
            }
        })*
    };
}

impl<'de> de::Deserializer<'de> for Key<'de> {
    type Error = Error;

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        visitor.visit_borrowed_str(self.0)
    }

    read_from_text!(
        deserialize_bool: bool => visit_bool,
        deserialize_i8: i8 => visit_i8,
        deserialize_i16: i16 => visit_i16,
        deserialize_i32: i32 => visit_i32,
        deserialize_i64: i64 => visit_i64,
        deserialize_i128: i128 => visit_i128,
        deserialize_u8: u8 => visit_u8,
        deserialize_u16: u16 => visit_u16,
        deserialize_u32: u32 => visit_u32,
        deserialize_u64: u64 => visit_u64,
        deserialize_u128: u128 => visit_u128,
    );

    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        visitor.visit_some(self)
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        _: &'static str,
        visitor: V,
    ) -> Result<V::Value, Error> {
        visitor.visit_newtype_struct(self)
    }

    fn deserialize_enum<V: Visitor<'de>>(
        self,
        _: &'static str,
        _: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Error> {
        visitor.visit_enum(StrDeserializer::new(self.0))
    }

    serde::forward_to_deserialize_any! {
        f32 f64 char str string bytes byte_buf unit unit_struct seq tuple
        tuple_struct map struct identifier ignored_any
    }
}
