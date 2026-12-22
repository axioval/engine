//! Deterministic CBOR of the JSON data model, for `serde`.
//!
//! A value is written as the CBOR of RFC 8949 under its core deterministic
//! encoding requirements (section 4.2.1), so equal values are equal bytes,
//! and only with the items JSON has too: text, integers, floating-point
//! numbers, `true`, `false`, `null`, arrays, and maps whose keys are text.
//! Every document therefore has one JSON equivalent, and a type's `serde`
//! form in CBOR is its form in JSON: the traits are used as `serde_json`
//! uses them, map keys that are integers written as text included.
//!
//! What differs from JSON is only what JSON leaves open:
//!
//! - every `f64` survives bit for bit, `-0.0` included, and a floating
//!   value stays apart from an integer of the same amount;
//! - integers are exact from `i64::MIN` to `u64::MAX`, and refused beyond;
//! - a value that is not finite is refused ([`Problem::NotFinite`]), where
//!   JSON writers put `null`.
//!
//! # Reading
//!
//! Input is untrusted. [`from_slice`] accepts the deterministic encoding and
//! nothing else: a number longer than it needs to be, map keys out of order
//! or stated twice, an indefinite length, a byte string, a tag, bytes after
//! the value: each is refused by name and offset. Nothing is allocated from
//! a declared length, which is checked against the bytes left first, and
//! [`Limits`] bound the nesting and the number of items.
//!
//! A type may ignore members it does not know. [`from_slice_exact`] refuses
//! instead: every member read must be in what the type writes back.
#![forbid(unsafe_code)]

mod de;
mod error;
mod exact;
mod float;
mod ser;

pub use de::{from_slice, from_slice_with, validate};
pub use error::{Error, Problem};
pub use exact::{Split, from_slice_exact, join_member, split_member};
pub use ser::to_vec;

/// The deepest nesting of arrays and maps written, and read by default.
pub const MAX_DEPTH: usize = 128;

/// What a reader accepts at most.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// How deep arrays and maps may nest.
    pub max_depth: usize,
    /// How many items (keys, values, arrays and maps) one document holds.
    pub max_items: usize,
}

impl Default for Limits {
    /// [`MAX_DEPTH`], and 2^26 items.
    fn default() -> Self {
        Self {
            max_depth: MAX_DEPTH,
            max_items: 1 << 26,
        }
    }
}
