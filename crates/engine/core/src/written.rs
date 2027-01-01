//! Kept answers as bytes, for a file they are read back from (#689).
//!
//! Every type an answer is made of states its fields to
//! [`named!`](crate::renamed::named) or [`nameless!`](crate::renamed::nameless)
//! once; both write and read it field by field from that list, so a field
//! added later is written too or does not compile. A number is written by its
//! bits. An object is written by its place among the objects of the answer,
//! and a list many parts of an answer share is written once.
//!
//! The form has no version of its own: the file it stands in names the
//! engine's, and a file of another is not read.

use std::any::Any;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Arc, Mutex, PoisonError};

use axioval_ir::{Evidence, ObjectId, SourceId};

/// An answer being written.
#[derive(Default)]
pub(crate) struct Writer {
    pub(crate) bytes: Vec<u8>,
    /// The objects it names, in the order they were first named.
    pub(crate) objects: Vec<ObjectId>,
    places: HashMap<ObjectId, u64>,
    /// The shared lists written, by where they are.
    shared: HashMap<usize, u64>,
    /// It holds something that has no written form.
    pub(crate) unwritable: bool,
}

/// An answer being read.
pub(crate) struct Reader<'a> {
    bytes: &'a [u8],
    objects: &'a [Arc<ObjectId>],
    shared: Vec<Box<dyn Any>>,
}

/// What can be written and read back the same to the bit.
pub(crate) trait Written: Sized {
    fn write(&self, to: &mut Writer);
    /// `None` where the bytes are none of it.
    fn read(from: &mut Reader<'_>) -> Option<Self>;
}

impl Writer {
    pub(crate) fn raw(&mut self, bytes: &[u8]) {
        self.bytes.extend_from_slice(bytes);
    }

    /// A whole number in as few bytes as it needs, seven bits each.
    pub(crate) fn number(&mut self, mut number: u64) {
        while number >= 0x80 {
            self.bytes.push((number & 0x7f) as u8 | 0x80);
            number >>= 7;
        }
        self.bytes.push((number & 0x7f) as u8);
    }

    pub(crate) fn text(&mut self, text: &str) {
        self.number(text.len() as u64);
        self.raw(text.as_bytes());
    }

    pub(crate) fn object(&mut self, object: &ObjectId) {
        let place = if let Some(place) = self.places.get(object) {
            *place
        } else {
            let place = self.objects.len() as u64;
            self.objects.push(object.clone());
            self.places.insert(object.clone(), place);
            place
        };
        self.number(place);
    }
}

impl<'a> Reader<'a> {
    pub(crate) fn new(bytes: &'a [u8], objects: &'a [Arc<ObjectId>]) -> Self {
        Self {
            bytes,
            objects,
            shared: Vec::new(),
        }
    }

    pub(crate) fn raw(&mut self, count: usize) -> Option<&'a [u8]> {
        let (taken, rest) = self.bytes.split_at_checked(count)?;
        self.bytes = rest;
        Some(taken)
    }

    pub(crate) fn number(&mut self) -> Option<u64> {
        let mut number = 0;
        for at in 0..10 {
            let [byte] = *self.raw(1)? else {
                return None;
            };
            number |= u64::from(byte & 0x7f) << (7 * at);
            if byte & 0x80 == 0 {
                return Some(number);
            }
        }
        None
    }

    /// How many items follow, no more than there are bytes for.
    pub(crate) fn count(&mut self) -> Option<usize> {
        let count = usize::try_from(self.number()?).ok()?;
        (count <= self.bytes.len()).then_some(count)
    }

    pub(crate) fn text(&mut self) -> Option<&'a str> {
        let count = self.count()?;
        std::str::from_utf8(self.raw(count)?).ok()
    }

    pub(crate) fn object(&mut self) -> Option<&'a Arc<ObjectId>> {
        self.objects.get(usize::try_from(self.number()?).ok()?)
    }

    /// What is left.
    pub(crate) fn rest(&self) -> &'a [u8] {
        self.bytes
    }

    /// Whether nothing is left.
    pub(crate) fn is_done(&self) -> bool {
        self.bytes.is_empty()
    }
}

/// What a variant is written as: a digest of its name, so that variants may
/// be moved or added.
pub(crate) const fn tag(name: &str) -> u64 {
    let bytes = name.as_bytes();
    let (mut tag, mut at) = (0x811c_9dc5_u32, 0);
    while at < bytes.len() {
        tag = (tag ^ bytes[at] as u32).wrapping_mul(0x0100_0193);
        at += 1;
    }
    (tag ^ (tag >> 14)) as u64 & 0x3fff
}

/// `text` as long as the process lives, held once: the names a few answers
/// state as the engine's own.
pub(crate) fn lasting(text: &str) -> &'static str {
    static HELD: Mutex<Option<HashSet<&'static str>>> = Mutex::new(None);
    let mut held = HELD.lock().unwrap_or_else(PoisonError::into_inner);
    let held = held.get_or_insert_default();
    if let Some(known) = held.get(text) {
        return known;
    }
    let new: &'static str = Box::leak(text.into());
    held.insert(new);
    new
}

impl Written for () {
    fn write(&self, _: &mut Writer) {}
    fn read(_: &mut Reader<'_>) -> Option<Self> {
        Some(())
    }
}

impl Written for bool {
    fn write(&self, to: &mut Writer) {
        to.raw(&[u8::from(*self)]);
    }
    fn read(from: &mut Reader<'_>) -> Option<Self> {
        match from.raw(1)? {
            [0] => Some(false),
            [1] => Some(true),
            _ => None,
        }
    }
}

macro_rules! whole {
    ($($name:ty),*) => {$(
        impl Written for $name {
            fn write(&self, to: &mut Writer) {
                // Each fits: a place is no wider than a word anywhere.
                to.number(u64::try_from(*self).unwrap_or(u64::MAX));
            }
            fn read(from: &mut Reader<'_>) -> Option<Self> {
                Self::try_from(from.number()?).ok()
            }
        }
    )*};
}
whole!(u32, usize);

impl Written for u8 {
    fn write(&self, to: &mut Writer) {
        to.raw(&[*self]);
    }
    fn read(from: &mut Reader<'_>) -> Option<Self> {
        from.raw(1)?.first().copied()
    }
}

impl Written for u64 {
    fn write(&self, to: &mut Writer) {
        to.number(*self);
    }
    fn read(from: &mut Reader<'_>) -> Option<Self> {
        from.number()
    }
}

impl Written for f64 {
    fn write(&self, to: &mut Writer) {
        to.raw(&self.to_bits().to_le_bytes());
    }
    fn read(from: &mut Reader<'_>) -> Option<Self> {
        let bytes = from.raw(8)?.try_into().ok()?;
        Some(Self::from_bits(u64::from_le_bytes(bytes)))
    }
}

impl Written for &'static str {
    fn write(&self, to: &mut Writer) {
        to.text(self);
    }
    fn read(from: &mut Reader<'_>) -> Option<Self> {
        from.text().map(lasting)
    }
}

impl Written for String {
    fn write(&self, to: &mut Writer) {
        to.text(self);
    }
    fn read(from: &mut Reader<'_>) -> Option<Self> {
        from.text().map(str::to_owned)
    }
}

impl Written for ObjectId {
    fn write(&self, to: &mut Writer) {
        to.object(self);
    }
    fn read(from: &mut Reader<'_>) -> Option<Self> {
        from.object().map(|object| (**object).clone())
    }
}

impl Written for Arc<ObjectId> {
    fn write(&self, to: &mut Writer) {
        to.object(self);
    }
    fn read(from: &mut Reader<'_>) -> Option<Self> {
        from.object().cloned()
    }
}

impl Written for SourceId {
    fn write(&self, to: &mut Writer) {
        to.text(&self.system);
        to.text(&self.document);
    }
    fn read(from: &mut Reader<'_>) -> Option<Self> {
        let system = from.text()?.to_owned();
        Self::new(system, from.text()?).ok()
    }
}

impl Written for Evidence {
    fn write(&self, to: &mut Writer) {
        let Self {
            source,
            locator,
            exact,
            witness,
            place,
        } = self;
        // A rule states a place, and no answer of a service holds one.
        to.unwritable |= place.is_some();
        source.write(to);
        locator.write(to);
        exact.write(to);
        // Its numbers are read back to the bit (`float_roundtrip`).
        match witness.as_ref().map(serde_json::to_string) {
            None => to.text(""),
            Some(Ok(witness)) => to.text(&witness),
            Some(Err(_)) => to.unwritable = true,
        }
    }
    fn read(from: &mut Reader<'_>) -> Option<Self> {
        Some(Self {
            source: Written::read(from)?,
            locator: Written::read(from)?,
            exact: Written::read(from)?,
            witness: match from.text()? {
                "" => None,
                witness => Some(serde_json::from_str(witness).ok()?),
            },
            place: None,
        })
    }
}

impl<T: Written> Written for Vec<T> {
    fn write(&self, to: &mut Writer) {
        to.number(self.len() as u64);
        for item in self {
            item.write(to);
        }
    }
    fn read(from: &mut Reader<'_>) -> Option<Self> {
        // A unit takes no byte, but no answer lists units.
        let count = from.count()?;
        (0..count).map(|_| T::read(from)).collect()
    }
}

impl<T: Written + Clone + 'static> Written for Arc<[T]> {
    fn write(&self, to: &mut Writer) {
        let next = to.shared.len() as u64;
        let place = *to
            .shared
            .entry(Arc::as_ptr(self).cast::<()>().addr())
            .or_insert(next);
        to.number(place);
        if place == next {
            to.number(self.len() as u64);
            for item in self.iter() {
                item.write(to);
            }
        }
    }
    fn read(from: &mut Reader<'_>) -> Option<Self> {
        let place = usize::try_from(from.number()?).ok()?;
        if let Some(held) = from.shared.get(place) {
            return held.downcast_ref::<Self>().cloned();
        }
        if place != from.shared.len() {
            return None;
        }
        // Its place is taken before what it holds is read.
        from.shared.push(Box::new(()));
        let list: Self = Vec::<T>::read(from)?.into();
        from.shared[place] = Box::new(Arc::clone(&list));
        Some(list)
    }
}

impl<T: Written, const N: usize> Written for [T; N] {
    fn write(&self, to: &mut Writer) {
        for item in self {
            item.write(to);
        }
    }
    fn read(from: &mut Reader<'_>) -> Option<Self> {
        let items: Vec<T> = (0..N).map(|_| T::read(from)).collect::<Option<_>>()?;
        items.try_into().ok()
    }
}

impl<T: Written> Written for Option<T> {
    fn write(&self, to: &mut Writer) {
        self.is_some().write(to);
        if let Some(item) = self {
            item.write(to);
        }
    }
    fn read(from: &mut Reader<'_>) -> Option<Self> {
        if bool::read(from)? {
            T::read(from).map(Some)
        } else {
            Some(None)
        }
    }
}

impl<T: Written> Written for Box<T> {
    fn write(&self, to: &mut Writer) {
        (**self).write(to);
    }
    fn read(from: &mut Reader<'_>) -> Option<Self> {
        T::read(from).map(Self::new)
    }
}

impl<T: Written, E: Written> Written for Result<T, E> {
    fn write(&self, to: &mut Writer) {
        self.is_ok().write(to);
        match self {
            Ok(value) => value.write(to),
            Err(error) => error.write(to),
        }
    }
    fn read(from: &mut Reader<'_>) -> Option<Self> {
        if bool::read(from)? {
            T::read(from).map(Ok)
        } else {
            E::read(from).map(Err)
        }
    }
}

impl<K: Written + Ord, V: Written> Written for BTreeMap<K, V> {
    fn write(&self, to: &mut Writer) {
        to.number(self.len() as u64);
        for (key, value) in self {
            key.write(to);
            value.write(to);
        }
    }
    fn read(from: &mut Reader<'_>) -> Option<Self> {
        let count = from.count()?;
        (0..count)
            .map(|_| Some((K::read(from)?, V::read(from)?)))
            .collect()
    }
}

macro_rules! tuples {
    ($(($($name:ident),*))*) => {$(
        impl<$($name: Written),*> Written for ($($name,)*) {
            fn write(&self, to: &mut Writer) {
                #[allow(non_snake_case)]
                let ($($name,)*) = self;
                $($name.write(to);)*
            }
            fn read(from: &mut Reader<'_>) -> Option<Self> {
                Some(($($name::read(from)?,)*))
            }
        }
    )*};
}
tuples!((A, B)(A, B, C)(A, B, C, D));

/// Implements [`Written`] for types stated by all their fields, or variants,
/// as [`named!`](crate::renamed::named) takes them.
macro_rules! written {
    () => {};
    (struct $name:ident { $($field:ident),* $(,)? } $($rest:tt)*) => {
        impl $crate::written::Written for $name {
            fn write(&self, to: &mut $crate::written::Writer) {
                let Self { $($field),* } = self;
                $($crate::written::Written::write($field, to);)*
            }
            fn read(from: &mut $crate::written::Reader<'_>) -> Option<Self> {
                $(let $field = $crate::written::Written::read(from)?;)*
                Some(Self { $($field),* })
            }
        }
        $crate::written::written!($($rest)*);
    };
    (struct $name:ident ( $($field:ident),* ) $($rest:tt)*) => {
        impl $crate::written::Written for $name {
            fn write(&self, to: &mut $crate::written::Writer) {
                let Self($($field),*) = self;
                $($crate::written::Written::write($field, to);)*
            }
            fn read(from: &mut $crate::written::Reader<'_>) -> Option<Self> {
                $(let $field = $crate::written::Written::read(from)?;)*
                Some(Self($($field),*))
            }
        }
        $crate::written::written!($($rest)*);
    };
    (enum $name:ident {
        $($variant:ident $(($($item:ident),*))? $({ $($field:ident),* $(,)? })?),* $(,)?
    } $($rest:tt)*) => {
        impl $crate::written::Written for $name {
            fn write(&self, to: &mut $crate::written::Writer) {
                match self {
                    $(Self::$variant $(($($item),*))? $({ $($field),* })? => {
                        to.number(const { $crate::written::tag(stringify!($variant)) });
                        $($($crate::written::Written::write($item, to);)*)?
                        $($($crate::written::Written::write($field, to);)*)?
                    })*
                }
            }
            fn read(from: &mut $crate::written::Reader<'_>) -> Option<Self> {
                let tag = from.number()?;
                $(if tag == const { $crate::written::tag(stringify!($variant)) } {
                    $($(let $item = $crate::written::Written::read(from)?;)*)?
                    $($(let $field = $crate::written::Written::read(from)?;)*)?
                    return Some(Self::$variant $(($($item),*))? $({ $($field),* })?);
                })*
                None
            }
        }
        $crate::written::written!($($rest)*);
    };
}
pub(crate) use written;
