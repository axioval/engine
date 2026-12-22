//! Damaged and hostile files: refused with an error, or read as contents
//! that write back to the very bytes read. Never a panic.
#![allow(missing_docs)]

mod support;

use axioval_binary::{Container, Contents, Error, Limits};
use support::{Walk, everything, sealed};

fn put(file: &mut [u8], at: usize, bytes: &[u8]) {
    file[at..at + bytes.len()].copy_from_slice(bytes);
}

#[test]
fn every_truncation_is_refused() {
    let bytes = everything().to_bytes().unwrap();
    for cut in 0..bytes.len() {
        assert!(Container::read(&bytes[..cut]).is_err(), "cut at {cut}");
        let file = std::io::Cursor::new(&bytes[..cut]);
        assert!(Container::open(file).is_err(), "cut at {cut}");
    }
    let mut longer = bytes;
    longer.extend([0; 8]);
    assert!(matches!(
        Container::read(&longer),
        Err(Error::Length { .. })
    ));
}

#[test]
fn every_flipped_bit_is_noticed() {
    let bytes = everything().to_bytes().unwrap();
    for at in 0..bytes.len() {
        let mut changed = bytes.clone();
        changed[at] ^= 1 << (at % 8);
        // The minor version is under the header's checksum like the rest.
        let read = Container::read(&changed).and_then(|container| container.verify());
        assert!(read.is_err(), "byte {at}");
    }
}

#[test]
fn a_change_behind_right_checksums_never_reads_two_ways() {
    let bytes = everything().to_bytes().unwrap();
    let mut walk = Walk(0x9e37_79b9_7f4a_7c15);
    let mut read = 0;
    for round in 0..20_000 {
        let mut changed = bytes.clone();
        for _ in 0..=walk.below(3) {
            // Half of the changes in the header and the table.
            let limit = if round % 2 == 0 { 32 * 11 } else { bytes.len() };
            let at = walk.below(limit);
            changed[at] = match walk.below(3) {
                0 => changed[at] ^ (1 << walk.below(8)),
                1 => [0, 1, 0x7f, 0x80, 0xff][walk.below(5)],
                _ => walk.next().to_le_bytes()[0],
            };
        }
        if walk.below(8) == 0 {
            changed.truncate(walk.below(changed.len()).max(32));
        }
        let changed = sealed(changed);
        if let Ok(contents) = Contents::from_bytes(&changed) {
            let mut again = contents.to_bytes().unwrap();
            // Written in this version, whatever minor one was stated.
            put(&mut again, 10, &changed[10..12]);
            assert_eq!(sealed(again), changed, "round {round}");
            read += 1;
        }
    }
    println!("{read} changed files read");
    assert!(read > 100);
}

/// `everything`, one part of it changed under right checksums.
fn changed(change: impl FnOnce(&mut Vec<u8>)) -> Error {
    let mut bytes = everything().to_bytes().unwrap();
    change(&mut bytes);
    Contents::from_bytes(&sealed(bytes)).unwrap_err()
}

#[test]
fn the_table_has_one_form() {
    // Entry n's fields.
    let entry = |n: usize, field: usize| 32 + 32 * n + field;
    let far = u64::MAX.to_le_bytes();
    let text = |error: Error| error.to_string();

    // A section count, an offset and lengths naming what is not there.
    assert!(matches!(
        changed(|file| put(file, 12, &u32::MAX.to_le_bytes())),
        Error::Limit { .. }
    ));
    assert!(
        text(changed(|file| put(file, 12, &100_000u32.to_le_bytes()))).contains("past the end")
    );
    assert!(text(changed(|file| put(file, entry(0, 8), &far))).contains("does not start"));
    assert!(matches!(
        changed(|file| put(file, entry(0, 16), &far)),
        Error::Limit { .. }
    ));
    let error = changed(|file| put(file, entry(10, 16), &(1u64 << 30).to_le_bytes()));
    assert!(text(error).contains("past the end"));
    // Kinds out of order, a number missed out, flags.
    assert!(text(changed(|file| put(file, entry(0, 0), &[5]))).contains("order"));
    assert!(text(changed(|file| put(file, entry(0, 4), &[1]))).contains("numbered"));
    assert!(text(changed(|file| put(file, entry(1, 0), &[1]))).contains("numbered"));
    assert!(text(changed(|file| put(file, entry(0, 28), &[1]))).contains("flags"));
    // A kind nobody knows, in the last place.
    let last = everything().to_bytes().unwrap();
    let last = Container::read(&last).unwrap().sections().len() - 1;
    assert!(matches!(
        changed(|file| {
            put(file, entry(last, 0), &[200]);
            put(file, entry(last, 4), &[0]);
        }),
        Error::UnknownSection(200)
    ));
}

#[test]
fn padding_holds_nothing() {
    let bytes = everything().to_bytes().unwrap();
    let container = Container::read(&bytes).unwrap();
    let padded = container
        .sections()
        .iter()
        .find(|section| section.length % 8 != 0)
        .unwrap();
    let at = usize::try_from(padded.offset + padded.length).unwrap();
    assert!(changed(|file| file[at] = 1).to_string().contains("padding"));
}

#[test]
fn limits_are_the_readers_to_set() {
    let bytes = everything().to_bytes().unwrap();
    let with = |limits: Limits| {
        Container::with_limits(bytes.as_slice(), limits).and_then(|container| container.contents())
    };
    assert!(with(Limits::default()).is_ok());
    let refused = [
        Limits {
            max_sections: 3,
            ..Limits::default()
        },
        Limits {
            max_section_bytes: 100,
            ..Limits::default()
        },
        Limits {
            cbor: axioval_binary::cbor::Limits {
                max_items: 20,
                ..axioval_binary::cbor::Limits::default()
            },
            ..Limits::default()
        },
    ];
    for limits in refused {
        assert!(with(limits).is_err(), "{limits:?}");
    }
}

#[test]
fn a_length_alone_allocates_nothing() {
    // A header and a table that state 4 GiB sections, and no more bytes: the
    // reader notices by the file's own length, before reading.
    let mut file = everything().to_bytes().unwrap();
    file.truncate(64);
    put(&mut file, 12, &1u32.to_le_bytes());
    put(&mut file, 16, &(64u64 + (1 << 32)).to_le_bytes());
    put(&mut file, 40, &64u64.to_le_bytes());
    put(&mut file, 48, &(1u64 << 32).to_le_bytes());
    let file = sealed(file);
    assert!(matches!(Container::read(&file), Err(Error::Length { .. })));
    // Stated right, the section runs past the end.
    let mut file = file;
    put(&mut file, 16, &64u64.to_le_bytes());
    assert!(matches!(
        Container::open(std::io::Cursor::new(sealed(file))),
        Err(Error::Malformed(_))
    ));
}

/// One document in a file of its own, written by hand.
fn single(kind: u8, document: &[u8]) -> Vec<u8> {
    let mut file = Vec::new();
    file.extend(axioval_binary::MAGIC);
    file.extend([1, 0, 0, 0, 1, 0, 0, 0]);
    let padded = document.len().next_multiple_of(8);
    file.extend((64 + padded as u64).to_le_bytes());
    file.extend([0; 8]);
    file.extend([kind, 0, 0, 0, 0, 0, 0, 0]);
    file.extend(64u64.to_le_bytes());
    file.extend((document.len() as u64).to_le_bytes());
    file.extend([0; 8]);
    file.extend(document);
    file.resize(64 + padded, 0);
    sealed(file)
}

#[test]
fn a_document_is_its_contracts_and_nothing_more() {
    let ruleset = support::read_json("schema-v0.1.0/ruleset.json");
    let write =
        |value: &serde_json::Value| single(5, &axioval_binary::cbor::to_vec(value).unwrap());
    assert!(Contents::from_bytes(&write(&ruleset)).is_ok());
    let mut newer = ruleset.clone();
    newer["addedLater"] = serde_json::json!(1);
    let error = Contents::from_bytes(&write(&newer)).unwrap_err();
    assert!(error.to_string().contains("addedLater"), "{error}");
    // A report without its summary, and a check record without its report.
    let empty = serde_json::json!({"findings": [], "not_evaluated": []});
    let report = axioval_binary::cbor::to_vec(&empty).unwrap();
    let error = Contents::from_bytes(&single(2, &report)).unwrap_err();
    assert!(error.to_string().contains("summary"), "{error}");
    let error = Contents::from_bytes(&single(3, &[0xa0])).unwrap_err();
    assert!(error.to_string().contains("no report"), "{error}");
}
