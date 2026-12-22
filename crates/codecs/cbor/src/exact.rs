//! Reading that loses nothing, and maps taken apart without decoding them.

use std::cmp::Ordering;
use std::fmt::Write;

use serde::{Serialize, de::DeserializeOwned};

use crate::de::{Item, Reader, from_slice_with};
use crate::ser::{MAP, TEXT, head, to_vec};
use crate::{Error, Limits, Problem, validate};

/// Reads `input` as `T`, refusing any member or value `T` does not keep.
///
/// What was read is written again and compared. A member of `input` that is
/// missing from it, or has another value, is an error naming its path, so a
/// document of a newer contract is never read with part of it silently
/// dropped. Members `T` adds because `input` left out their default are fine.
///
/// # Errors
///
/// As [`from_slice`](crate::from_slice), and [`Problem::NotKept`].
pub fn from_slice_exact<T: Serialize + DeserializeOwned>(
    input: &[u8],
    limits: Limits,
) -> Result<T, Error> {
    let value: T = from_slice_with(input, limits)?;
    let written = to_vec(&value)?;
    if written != input {
        let mut path = String::from("$");
        // What was written has no other limits than the writer's.
        let unlimited = Limits {
            max_items: usize::MAX,
            ..Limits::default()
        };
        kept(
            &mut Reader::new(input, limits),
            &mut Reader::new(&written, unlimited),
            &mut path,
        )?;
    }
    Ok(value)
}

/// Fails at the first value of `read` that `written` lacks or changes.
fn kept(read: &mut Reader<'_>, written: &mut Reader<'_>, path: &mut String) -> Result<(), Error> {
    let start = read.at;
    let lost = |path: &str| Err(Error::at(Problem::NotKept(path.to_owned()), start));
    let length = path.len();
    match (read.item()?, written.item()?) {
        (Item::Unsigned(a), Item::Unsigned(b)) if a == b => {}
        (Item::Negative(a), Item::Negative(b)) if a == b => {}
        (Item::Text(a), Item::Text(b)) if a == b => {}
        (Item::Bool(a), Item::Bool(b)) if a == b => {}
        (Item::Float(a), Item::Float(b)) if a.to_bits() == b.to_bits() => {}
        (Item::Null, Item::Null) => {}
        (Item::Array(a), Item::Array(b)) if a == b => {
            read.enter()?;
            written.enter()?;
            for index in 0..a {
                let _ = write!(path, "[{index}]");
                kept(read, written, path)?;
                path.truncate(length);
            }
            read.leave();
            written.leave();
        }
        (Item::Map(a), Item::Map(mut left)) => {
            read.enter()?;
            written.enter()?;
            let (mut previous, mut other) = (None, None);
            for _ in 0..a {
                let key = read.key(&mut previous)?;
                path.push('.');
                path.push_str(key);
                loop {
                    if left == 0 {
                        return lost(path);
                    }
                    left -= 1;
                    written.key(&mut other)?;
                    // Both are in the order of their encoded keys.
                    match other.cmp(&previous) {
                        Ordering::Less => written.skip()?,
                        Ordering::Equal => break,
                        Ordering::Greater => return lost(path),
                    }
                }
                kept(read, written, path)?;
                path.truncate(length);
            }
            for _ in 0..left {
                written.key(&mut other)?;
                written.skip()?;
            }
            read.leave();
            written.leave();
        }
        _ => return lost(path),
    }
    Ok(())
}

/// A map without one member, and that member's value, both encoded.
pub type Split<'a> = (Vec<u8>, &'a [u8]);

/// Splits the map `input` into the map without its member `name`, and that
/// member's value; `None` when `input` is no map or has no such member.
///
/// # Errors
///
/// When `input` is not the deterministic encoding of one value.
pub fn split_member<'a>(
    input: &'a [u8],
    name: &str,
    limits: Limits,
) -> Result<Option<Split<'a>>, Error> {
    validate(input, limits)?;
    let mut reader = Reader::new(input, limits);
    let Item::Map(count) = reader.item()? else {
        return Ok(None);
    };
    let body = reader.at;
    let mut previous = None;
    for _ in 0..count {
        let entry = reader.at;
        let key = reader.key(&mut previous)?;
        let value = reader.at;
        reader.skip()?;
        if key == name {
            let mut rest = Vec::with_capacity(input.len() - (reader.at - entry));
            head(&mut rest, MAP, count as u64 - 1);
            rest.extend_from_slice(&input[body..entry]);
            rest.extend_from_slice(&input[reader.at..]);
            return Ok(Some((rest, &input[value..reader.at])));
        }
    }
    Ok(None)
}

/// The map `input` with the member `name` of the encoded `value` added: what
/// [`split_member`] took apart.
///
/// # Errors
///
/// When `input` is not the deterministic encoding of a map, or has the
/// member already. `value` is taken as it is.
pub fn join_member(
    input: &[u8],
    name: &str,
    value: &[u8],
    limits: Limits,
) -> Result<Vec<u8>, Error> {
    validate(input, limits)?;
    let mut reader = Reader::new(input, limits);
    let Item::Map(count) = reader.item()? else {
        return Err(Error::at(Problem::Contract("expected a map".into()), 0));
    };
    let mut member = Vec::with_capacity(name.len() + 9);
    head(&mut member, TEXT, name.len() as u64);
    member.extend_from_slice(name.as_bytes());

    let body = reader.at;
    let mut place = input.len();
    let mut previous = None;
    for _ in 0..count {
        let entry = reader.at;
        reader.key(&mut previous)?;
        match previous.map(|key| key.cmp(&member)) {
            Some(Ordering::Equal) => {
                return Err(Error::at(Problem::DuplicateKey(name.to_owned()), entry));
            }
            Some(Ordering::Greater) => {
                place = entry;
                break;
            }
            _ => reader.skip()?,
        }
    }
    let mut out = Vec::with_capacity(input.len() + member.len() + value.len() + 9);
    head(&mut out, MAP, count as u64 + 1);
    out.extend_from_slice(&input[body..place]);
    out.extend_from_slice(&member);
    out.extend_from_slice(value);
    out.extend_from_slice(&input[place..]);
    Ok(out)
}
