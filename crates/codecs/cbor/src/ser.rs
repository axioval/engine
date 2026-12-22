use std::fmt::Display;

use serde::ser::{self, Impossible, Serialize};

use crate::float::{Shortest, shortest};
use crate::{Error, MAX_DEPTH, Problem};

pub(crate) const UNSIGNED: u8 = 0;
pub(crate) const NEGATIVE: u8 = 1;
pub(crate) const TEXT: u8 = 3;
pub(crate) const ARRAY: u8 = 4;
pub(crate) const MAP: u8 = 5;
pub(crate) const FALSE: u8 = 0xf4;
pub(crate) const TRUE: u8 = 0xf5;
pub(crate) const NULL: u8 = 0xf6;
pub(crate) const HALF: u8 = 0xf9;
pub(crate) const SINGLE: u8 = 0xfa;
pub(crate) const DOUBLE: u8 = 0xfb;

/// `value` as the one document that stands for it.
///
/// # Errors
///
/// A number that is not finite or an integer that JSON readers would round,
/// a map key that is not text, a key stated twice, nesting past
/// [`MAX_DEPTH`], and what the type itself refuses.
pub fn to_vec<T: Serialize + ?Sized>(value: &T) -> Result<Vec<u8>, Error> {
    let mut writer = Writer::default();
    value.serialize(&mut writer)?;
    Ok(writer.out)
}

/// Appends the shortest head of a `major` type with `argument`.
#[expect(
    clippy::cast_possible_truncation,
    reason = "each arm holds what its width does"
)]
pub(crate) fn head(out: &mut Vec<u8>, major: u8, argument: u64) {
    let major = major << 5;
    match argument {
        0..=23 => out.push(major | argument as u8),
        24..=0xff => out.extend([major | 0x18, argument as u8]),
        0x100..=0xffff => {
            out.push(major | 0x19);
            out.extend((argument as u16).to_be_bytes());
        }
        0x1_0000..=0xffff_ffff => {
            out.push(major | 0x1a);
            out.extend((argument as u32).to_be_bytes());
        }
        _ => {
            out.push(major | 0x1b);
            out.extend(argument.to_be_bytes());
        }
    }
}

fn text(out: &mut Vec<u8>, value: &str) {
    head(out, TEXT, value.len() as u64);
    out.extend_from_slice(value.as_bytes());
}

#[derive(Default)]
struct Writer {
    out: Vec<u8>,
    depth: usize,
    /// Where each key of the maps being written starts and ends, and, once
    /// its map is whole, where its entry ends; innermost map last.
    keys: Vec<(usize, usize, usize)>,
    scratch: Vec<u8>,
}

impl Writer {
    fn enter(&mut self) -> Result<(), Error> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err(Problem::TooDeep(MAX_DEPTH).into());
        }
        Ok(())
    }

    /// Starts an array or a map of `declared` entries; its head is put right
    /// at the end when that is unknown or wrong.
    fn open(&mut self, major: u8, declared: Option<usize>) -> Result<Compound<'_>, Error> {
        self.enter()?;
        let start = self.out.len();
        if let Some(count) = declared {
            head(&mut self.out, major, count as u64);
        }
        Ok(Compound {
            start,
            body: self.out.len(),
            first_key: self.keys.len(),
            major,
            declared,
            count: 0,
            wrapped: false,
            writer: self,
        })
    }

    /// Starts the content of an enum variant: a map of `variant` to it.
    fn variant(&mut self, variant: &str) -> Result<(), Error> {
        self.enter()?;
        head(&mut self.out, MAP, 1);
        text(&mut self.out, variant);
        Ok(())
    }

    /// Puts the entries from `body` on, whose keys start at `first_key`,
    /// into the order of their encoded keys.
    fn sort(&mut self, body: usize, first_key: usize) -> Result<(), Error> {
        let out = &self.out;
        let entries = &mut self.keys[first_key..];
        let key = |entry: &(usize, usize, usize)| &out[entry.0..entry.1];
        if entries.windows(2).all(|pair| key(&pair[0]) < key(&pair[1])) {
            return Ok(());
        }
        // Each entry runs to the next one's key.
        let mut end = out.len();
        for entry in entries.iter_mut().rev() {
            entry.2 = end;
            end = entry.0;
        }
        entries.sort_unstable_by(|a, b| key(a).cmp(key(b)));
        for pair in entries.windows(2) {
            if key(&pair[0]) == key(&pair[1]) {
                let key = crate::de::key_text(key(&pair[0]));
                return Err(Problem::DuplicateKey(key).into());
            }
        }
        self.scratch.clear();
        self.scratch.extend_from_slice(&self.out[body..]);
        self.out.truncate(body);
        for &mut (start, _, end) in entries {
            self.out
                .extend_from_slice(&self.scratch[start - body..end - body]);
        }
        Ok(())
    }
}

/// An array or a map being written.
struct Compound<'a> {
    writer: &'a mut Writer,
    start: usize,
    body: usize,
    first_key: usize,
    major: u8,
    declared: Option<usize>,
    count: usize,
    /// Whether it is an enum variant's content, inside a map of one entry.
    wrapped: bool,
}

impl Compound<'_> {
    fn item<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), Error> {
        self.count += 1;
        value.serialize(&mut *self.writer)
    }

    fn key<T: Serialize + ?Sized>(&mut self, key: &T) -> Result<(), Error> {
        self.count += 1;
        let start = self.writer.out.len();
        key.serialize(Key(&mut self.writer.out))?;
        let end = self.writer.out.len();
        self.writer.keys.push((start, end, end));
        Ok(())
    }

    fn close(self) -> Result<(), Error> {
        if self.major == MAP {
            self.writer.sort(self.body, self.first_key)?;
            self.writer.keys.truncate(self.first_key);
        }
        if self.declared != Some(self.count) {
            let mut right = Vec::with_capacity(9);
            head(&mut right, self.major, self.count as u64);
            self.writer.out.splice(self.start..self.body, right);
        }
        self.writer.depth -= 1 + usize::from(self.wrapped);
        Ok(())
    }
}

impl<'a> ser::Serializer for &'a mut Writer {
    type Ok = ();
    type Error = Error;
    type SerializeSeq = Compound<'a>;
    type SerializeTuple = Compound<'a>;
    type SerializeTupleStruct = Compound<'a>;
    type SerializeTupleVariant = Compound<'a>;
    type SerializeMap = Compound<'a>;
    type SerializeStruct = Compound<'a>;
    type SerializeStructVariant = Compound<'a>;

    fn serialize_bool(self, value: bool) -> Result<(), Error> {
        self.out.push(if value { TRUE } else { FALSE });
        Ok(())
    }
    fn serialize_i8(self, value: i8) -> Result<(), Error> {
        self.serialize_i64(value.into())
    }
    fn serialize_i16(self, value: i16) -> Result<(), Error> {
        self.serialize_i64(value.into())
    }
    fn serialize_i32(self, value: i32) -> Result<(), Error> {
        self.serialize_i64(value.into())
    }
    fn serialize_i64(self, value: i64) -> Result<(), Error> {
        match u64::try_from(value) {
            Ok(value) => head(&mut self.out, UNSIGNED, value),
            // `-1 - value`, which two's complement writes as `!value`.
            Err(_) => head(&mut self.out, NEGATIVE, (!value).cast_unsigned()),
        }
        Ok(())
    }
    fn serialize_i128(self, value: i128) -> Result<(), Error> {
        if let Ok(value) = u64::try_from(value) {
            return self.serialize_u64(value);
        }
        self.serialize_i64(i64::try_from(value).map_err(|_| Problem::IntegerRange)?)
    }
    fn serialize_u8(self, value: u8) -> Result<(), Error> {
        self.serialize_u64(value.into())
    }
    fn serialize_u16(self, value: u16) -> Result<(), Error> {
        self.serialize_u64(value.into())
    }
    fn serialize_u32(self, value: u32) -> Result<(), Error> {
        self.serialize_u64(value.into())
    }
    fn serialize_u64(self, value: u64) -> Result<(), Error> {
        head(&mut self.out, UNSIGNED, value);
        Ok(())
    }
    fn serialize_u128(self, value: u128) -> Result<(), Error> {
        self.serialize_u64(u64::try_from(value).map_err(|_| Problem::IntegerRange)?)
    }
    fn serialize_f32(self, value: f32) -> Result<(), Error> {
        self.serialize_f64(value.into())
    }
    fn serialize_f64(self, value: f64) -> Result<(), Error> {
        if !value.is_finite() {
            return Err(Problem::NotFinite.into());
        }
        match shortest(value) {
            Shortest::Half(bits) => {
                self.out.push(HALF);
                self.out.extend(bits.to_be_bytes());
            }
            Shortest::Single(bits) => {
                self.out.push(SINGLE);
                self.out.extend(bits.to_be_bytes());
            }
            Shortest::Double(bits) => {
                self.out.push(DOUBLE);
                self.out.extend(bits.to_be_bytes());
            }
        }
        Ok(())
    }
    fn serialize_char(self, value: char) -> Result<(), Error> {
        self.serialize_str(value.encode_utf8(&mut [0; 4]))
    }
    fn serialize_str(self, value: &str) -> Result<(), Error> {
        text(&mut self.out, value);
        Ok(())
    }
    /// An array of integers, as JSON has no byte strings.
    fn serialize_bytes(self, value: &[u8]) -> Result<(), Error> {
        value.serialize(self)
    }
    fn serialize_none(self) -> Result<(), Error> {
        self.serialize_unit()
    }
    fn serialize_some<T: Serialize + ?Sized>(self, value: &T) -> Result<(), Error> {
        value.serialize(self)
    }
    fn serialize_unit(self) -> Result<(), Error> {
        self.out.push(NULL);
        Ok(())
    }
    fn serialize_unit_struct(self, _: &'static str) -> Result<(), Error> {
        self.serialize_unit()
    }
    fn serialize_unit_variant(
        self,
        _: &'static str,
        _: u32,
        variant: &'static str,
    ) -> Result<(), Error> {
        self.serialize_str(variant)
    }
    fn serialize_newtype_struct<T: Serialize + ?Sized>(
        self,
        _: &'static str,
        value: &T,
    ) -> Result<(), Error> {
        value.serialize(self)
    }
    fn serialize_newtype_variant<T: Serialize + ?Sized>(
        self,
        _: &'static str,
        _: u32,
        variant: &'static str,
        value: &T,
    ) -> Result<(), Error> {
        self.variant(variant)?;
        value.serialize(&mut *self)?;
        self.depth -= 1;
        Ok(())
    }
    fn serialize_seq(self, len: Option<usize>) -> Result<Compound<'a>, Error> {
        self.open(ARRAY, len)
    }
    fn serialize_tuple(self, len: usize) -> Result<Compound<'a>, Error> {
        self.open(ARRAY, Some(len))
    }
    fn serialize_tuple_struct(self, _: &'static str, len: usize) -> Result<Compound<'a>, Error> {
        self.open(ARRAY, Some(len))
    }
    fn serialize_tuple_variant(
        self,
        _: &'static str,
        _: u32,
        variant: &'static str,
        len: usize,
    ) -> Result<Compound<'a>, Error> {
        self.variant(variant)?;
        Ok(Compound {
            wrapped: true,
            ..self.open(ARRAY, Some(len))?
        })
    }
    fn serialize_map(self, len: Option<usize>) -> Result<Compound<'a>, Error> {
        self.open(MAP, len)
    }
    fn serialize_struct(self, _: &'static str, len: usize) -> Result<Compound<'a>, Error> {
        self.open(MAP, Some(len))
    }
    fn serialize_struct_variant(
        self,
        _: &'static str,
        _: u32,
        variant: &'static str,
        len: usize,
    ) -> Result<Compound<'a>, Error> {
        self.variant(variant)?;
        Ok(Compound {
            wrapped: true,
            ..self.open(MAP, Some(len))?
        })
    }
}

impl ser::SerializeSeq for Compound<'_> {
    type Ok = ();
    type Error = Error;
    fn serialize_element<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), Error> {
        self.item(value)
    }
    fn end(self) -> Result<(), Error> {
        self.close()
    }
}

impl ser::SerializeTuple for Compound<'_> {
    type Ok = ();
    type Error = Error;
    fn serialize_element<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), Error> {
        self.item(value)
    }
    fn end(self) -> Result<(), Error> {
        self.close()
    }
}

impl ser::SerializeTupleStruct for Compound<'_> {
    type Ok = ();
    type Error = Error;
    fn serialize_field<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), Error> {
        self.item(value)
    }
    fn end(self) -> Result<(), Error> {
        self.close()
    }
}

impl ser::SerializeTupleVariant for Compound<'_> {
    type Ok = ();
    type Error = Error;
    fn serialize_field<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), Error> {
        self.item(value)
    }
    fn end(self) -> Result<(), Error> {
        self.close()
    }
}

impl ser::SerializeMap for Compound<'_> {
    type Ok = ();
    type Error = Error;
    fn serialize_key<T: Serialize + ?Sized>(&mut self, key: &T) -> Result<(), Error> {
        self.key(key)
    }
    fn serialize_value<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), Error> {
        value.serialize(&mut *self.writer)
    }
    fn end(self) -> Result<(), Error> {
        self.close()
    }
}

impl ser::SerializeStruct for Compound<'_> {
    type Ok = ();
    type Error = Error;
    fn serialize_field<T: Serialize + ?Sized>(
        &mut self,
        key: &'static str,
        value: &T,
    ) -> Result<(), Error> {
        self.key(key)?;
        value.serialize(&mut *self.writer)
    }
    fn end(self) -> Result<(), Error> {
        self.close()
    }
}

impl ser::SerializeStructVariant for Compound<'_> {
    type Ok = ();
    type Error = Error;
    fn serialize_field<T: Serialize + ?Sized>(
        &mut self,
        key: &'static str,
        value: &T,
    ) -> Result<(), Error> {
        self.key(key)?;
        value.serialize(&mut *self.writer)
    }
    fn end(self) -> Result<(), Error> {
        self.close()
    }
}

/// Writes a map key: text, or what JSON writes as text, an integer, a
/// boolean or a character.
struct Key<'a>(&'a mut Vec<u8>);

impl Key<'_> {
    fn text(self, value: impl Display) {
        text(self.0, &value.to_string());
    }
}

type No = Impossible<(), Error>;

macro_rules! written_as_text {
    ($($method:ident: $type:ty),* $(,)?) => {
        $(fn $method(self, value: $type) -> Result<(), Error> {
            self.text(value);
            Ok(())
        })*
    };
}

impl ser::Serializer for Key<'_> {
    type Ok = ();
    type Error = Error;
    type SerializeSeq = No;
    type SerializeTuple = No;
    type SerializeTupleStruct = No;
    type SerializeTupleVariant = No;
    type SerializeMap = No;
    type SerializeStruct = No;
    type SerializeStructVariant = No;

    written_as_text!(
        serialize_bool: bool,
        serialize_i8: i8,
        serialize_i16: i16,
        serialize_i32: i32,
        serialize_i64: i64,
        serialize_i128: i128,
        serialize_u8: u8,
        serialize_u16: u16,
        serialize_u32: u32,
        serialize_u64: u64,
        serialize_u128: u128,
        serialize_char: char,
    );
    fn serialize_str(self, value: &str) -> Result<(), Error> {
        text(self.0, value);
        Ok(())
    }
    fn serialize_unit_variant(
        self,
        _: &'static str,
        _: u32,
        variant: &'static str,
    ) -> Result<(), Error> {
        self.serialize_str(variant)
    }
    fn serialize_newtype_struct<T: Serialize + ?Sized>(
        self,
        _: &'static str,
        value: &T,
    ) -> Result<(), Error> {
        value.serialize(self)
    }
    fn serialize_some<T: Serialize + ?Sized>(self, value: &T) -> Result<(), Error> {
        value.serialize(self)
    }
    fn serialize_f32(self, _: f32) -> Result<(), Error> {
        Err(Problem::KeyNotText.into())
    }
    fn serialize_f64(self, _: f64) -> Result<(), Error> {
        Err(Problem::KeyNotText.into())
    }
    fn serialize_bytes(self, _: &[u8]) -> Result<(), Error> {
        Err(Problem::KeyNotText.into())
    }
    fn serialize_none(self) -> Result<(), Error> {
        Err(Problem::KeyNotText.into())
    }
    fn serialize_unit(self) -> Result<(), Error> {
        Err(Problem::KeyNotText.into())
    }
    fn serialize_unit_struct(self, _: &'static str) -> Result<(), Error> {
        Err(Problem::KeyNotText.into())
    }
    fn serialize_newtype_variant<T: Serialize + ?Sized>(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
        _: &T,
    ) -> Result<(), Error> {
        Err(Problem::KeyNotText.into())
    }
    fn serialize_seq(self, _: Option<usize>) -> Result<No, Error> {
        Err(Problem::KeyNotText.into())
    }
    fn serialize_tuple(self, _: usize) -> Result<No, Error> {
        Err(Problem::KeyNotText.into())
    }
    fn serialize_tuple_struct(self, _: &'static str, _: usize) -> Result<No, Error> {
        Err(Problem::KeyNotText.into())
    }
    fn serialize_tuple_variant(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
        _: usize,
    ) -> Result<No, Error> {
        Err(Problem::KeyNotText.into())
    }
    fn serialize_map(self, _: Option<usize>) -> Result<No, Error> {
        Err(Problem::KeyNotText.into())
    }
    fn serialize_struct(self, _: &'static str, _: usize) -> Result<No, Error> {
        Err(Problem::KeyNotText.into())
    }
    fn serialize_struct_variant(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
        _: usize,
    ) -> Result<No, Error> {
        Err(Problem::KeyNotText.into())
    }
}
