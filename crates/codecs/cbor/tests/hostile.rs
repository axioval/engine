//! Input nobody wrote with this crate: other encodings of a value, damage,
//! and lengths that promise what is not there.
#![allow(missing_docs)]

use axioval_cbor::{Limits, Problem, from_slice, from_slice_with, to_vec, validate};
use serde_json::{Value, json};

/// Reading, checking and `serde` agree that `bytes` is refused, and why.
fn refused(bytes: &[u8]) -> Problem {
    let read = from_slice::<Value>(bytes).expect_err("refused");
    let checked = validate(bytes, Limits::default()).expect_err("refused");
    assert_eq!(read.problem, checked.problem, "{bytes:02x?}");
    assert!(read.offset.unwrap() <= bytes.len());
    read.problem
}

#[test]
fn each_other_encoding_of_a_value_is_refused_by_name() {
    use Problem::{
        DuplicateKey, IntegerRange, KeyNotText, KeyOrder, NotFinite, NotShortest, NotUtf8,
        Trailing, Truncated, Unsupported,
    };
    let cases: &[(&[u8], Problem)] = &[
        // Integers, lengths and counts longer than they need to be.
        (&[0x18, 23], NotShortest),
        (&[0x19, 0, 255], NotShortest),
        (&[0x1a, 0, 0, 255, 255], NotShortest),
        (&[0x1b, 0, 0, 0, 0, 255, 255, 255, 255], NotShortest),
        (&[0x38, 23], NotShortest),
        (&[0x78, 1, b'a'], NotShortest),
        (&[0x98, 1, 0], NotShortest),
        (&[0xb8, 1, 0x61, b'a', 0], NotShortest),
        // Floating values a shorter form holds: 1.0 in 32 and 64 bits.
        (&[0xfa, 0x3f, 0x80, 0, 0], NotShortest),
        (&[0xfb, 0x3f, 0xf0, 0, 0, 0, 0, 0, 0], NotShortest),
        // Infinity and NaN.
        (&[0xf9, 0x7c, 0], NotFinite),
        (&[0xf9, 0x7e, 0], NotFinite),
        (&[0xfa, 0x7f, 0x80, 0, 0], NotFinite),
        (&[0xfb, 0xff, 0xf0, 0, 0, 0, 0, 0, 0], NotFinite),
        // Below `i64::MIN`.
        (&[0x3b, 0x80, 0, 0, 0, 0, 0, 0, 0], IntegerRange),
        // Indefinite lengths, byte strings, tags, other simple values.
        (&[0x9f, 0xff], Unsupported(0x9f)),
        (&[0xbf, 0xff], Unsupported(0xbf)),
        (&[0x7f, 0xff], Unsupported(0x7f)),
        (&[0x41, 0], Unsupported(0x41)),
        (&[0xc0, 0x60], Unsupported(0xc0)),
        (&[0xf7], Unsupported(0xf7)),
        (&[0xf8, 0x20], Unsupported(0xf8)),
        (&[0xff], Unsupported(0xff)),
        (&[0x1c], Unsupported(0x1c)),
        // Maps.
        (&[0xa1, 0x01, 0x01], KeyNotText),
        (
            &[0xa2, 0x61, b'a', 1, 0x61, b'a', 1],
            DuplicateKey("a".into()),
        ),
        (&[0xa2, 0x61, b'b', 1, 0x61, b'a', 1], KeyOrder("a".into())),
        (
            &[0xa2, 0x62, b'a', b'a', 1, 0x61, b'b', 1],
            KeyOrder("b".into()),
        ),
        (&[0x62, 0xc3, 0x28], NotUtf8),
        (&[0x01, 0x01], Trailing),
        (&[], Truncated),
        (&[0x19, 1], Truncated),
        (&[0x82, 1], Truncated),
    ];
    for (bytes, problem) in cases {
        assert_eq!(&refused(bytes), problem, "{bytes:02x?}");
    }
}

#[test]
fn a_length_that_is_not_there_is_refused_before_anything_is_allocated() {
    for major in [0x60u8, 0x80, 0xa0] {
        for length in [1u64 << 16, 1 << 32, 1 << 40, 1 << 63, u64::MAX] {
            let mut bytes = if let Ok(length) = u32::try_from(length) {
                let mut bytes = vec![major | 0x1a];
                bytes.extend(length.to_be_bytes());
                bytes
            } else {
                let mut bytes = vec![major | 0x1b];
                bytes.extend(length.to_be_bytes());
                bytes
            };
            bytes.extend([0x60; 64]);
            assert_eq!(refused(&bytes), Problem::Truncated);
            assert!(from_slice::<Vec<String>>(&bytes).is_err());
        }
    }
    // A map of n entries needs 2n bytes.
    assert_eq!(refused(&[0xa2, 0x60, 0, 0]), Problem::Truncated);
}

#[test]
fn nesting_and_items_are_bounded() {
    let mut deep = vec![0x81; 100_000];
    deep.push(0);
    assert_eq!(refused(&deep), Problem::TooDeep(128));
    let limits = Limits {
        max_items: 10,
        ..Limits::default()
    };
    assert!(from_slice_with::<Value>(&to_vec(&vec![0; 9]).unwrap(), limits).is_ok());
    let error = from_slice_with::<Value>(&to_vec(&vec![0; 10]).unwrap(), limits).unwrap_err();
    assert_eq!(error.problem, Problem::TooManyItems(10));
}

fn sample() -> Vec<u8> {
    to_vec(&json!({
        "id": "wall-1",
        "values": [1, -1, 1.5, 0.1, 100_000.0, 70_000, u64::MAX, i64::MIN],
        "nested": {"a": null, "bb": [true, false, {}], "text": "Wände"},
        "long": "x".repeat(300),
    }))
    .unwrap()
}

#[test]
fn every_truncation_is_refused() {
    let bytes = sample();
    for cut in 0..bytes.len() {
        assert_eq!(refused(&bytes[..cut]), Problem::Truncated, "cut at {cut}");
    }
}

/// Whatever reads is the one encoding of what was read.
fn read_or_refused(bytes: &[u8]) {
    if let Ok(value) = from_slice::<Value>(bytes) {
        assert_eq!(to_vec(&value).unwrap(), bytes);
        assert!(validate(bytes, Limits::default()).is_ok());
    } else {
        assert!(validate(bytes, Limits::default()).is_err());
    }
}

#[test]
fn every_changed_byte_is_refused_or_is_another_value() {
    let bytes = sample();
    for at in 0..bytes.len() {
        for bit in 0..8 {
            let mut changed = bytes.clone();
            changed[at] ^= 1 << bit;
            read_or_refused(&changed);
        }
        for byte in [0x00, 0x1b, 0x5f, 0x7b, 0x9b, 0xbb, 0xff] {
            let mut changed = bytes.clone();
            changed[at] = byte;
            read_or_refused(&changed);
        }
    }
}

#[test]
fn random_bytes_never_panic_and_never_read_two_ways() {
    // Deterministic (xorshift), leaning to initial bytes that mean something.
    let mut state = 0x2545_f491_4f6c_dd1d_u64;
    let mut next = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    let heads = [
        0x00, 0x17, 0x18, 0x20, 0x38, 0x60, 0x61, 0x62, 0x80, 0x81, 0x82, 0xa0, 0xa1, 0xa2, 0xf4,
        0xf6, 0xf9, 0xfa, 0xfb,
    ];
    let mut read = 0;
    for _ in 0..200_000 {
        let length = next() % 24;
        let bytes: Vec<u8> = (0..length)
            .map(|_| {
                let draw = next();
                if draw & 1 == 0 {
                    heads[usize::try_from(draw >> 1).unwrap() % heads.len()]
                } else {
                    draw.to_le_bytes()[1]
                }
            })
            .collect();
        read += usize::from(from_slice::<Value>(&bytes).is_ok());
        read_or_refused(&bytes);
    }
    assert!(read > 1000, "{read} documents read");
}
