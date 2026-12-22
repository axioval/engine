//! The golden file, and the reader in `reader.py`, written from the
//! specification alone: it reads the same and refuses the same.
#![allow(missing_docs)]

mod support;

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use axioval_binary::{Container, Contents, Kind, cbor};
use serde_json::{Value, json};
use support::{Walk, everything, result, sealed};

fn golden() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/everything.axb")
}

fn reader() -> Command {
    let mut command = Command::new("python3");
    command
        .arg("-I")
        .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/reader.py"));
    command
}

/// The bytes of version 1 never change. `AXIOVAL_BINARY_RECORD=1` writes the
/// file anew, for a fixture package or a contract that changed; a change of
/// the framing or the encoding needs a new format version instead.
#[test]
fn the_golden_file_is_what_is_written() {
    let bytes = everything().to_bytes().unwrap();
    if std::env::var_os("AXIOVAL_BINARY_RECORD").is_some() {
        std::fs::write(golden(), &bytes).unwrap();
    }
    let recorded = std::fs::read(golden()).unwrap();
    assert!(recorded == bytes, "the format or a contract changed");
    assert_eq!(Contents::from_bytes(&recorded).unwrap(), everything());
}

/// The golden file as JSON, as the Python reader prints it.
fn expected() -> Value {
    let contents = everything();
    let report = contents.report.as_ref().unwrap();
    let mut check = result();
    check.as_object_mut().unwrap().remove("report");
    let meshes: Vec<Value> = contents
        .meshes
        .iter()
        .zip(
            Container::read(&contents.to_bytes().unwrap())
                .unwrap()
                .meshes()
                .unwrap(),
        )
        .map(|(mesh, info)| {
            let mut value = serde_json::to_value(info).unwrap();
            value["vertices"] = json!(mesh.positions);
            value["triangles"] = json!(mesh.triangles);
            value
        })
        .collect();
    json!({
        "summary": axioval_binary::Summary::of(report),
        "report": report,
        "check": check,
        "definitions": contents.definitions,
        "rulesets": contents.rulesets,
        "tables": contents.tables,
        "meshes": meshes,
    })
}

#[test]
fn a_reader_written_from_the_specification_reads_the_golden_file() {
    let output = reader().arg(golden()).output().expect("python3 runs");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let read: Value = serde_json::from_slice(&output.stdout).unwrap();
    let expected = expected();
    // As text too: `1` and `1.0`, `0.0` and `-0.0` are different numbers.
    assert_eq!(read, expected);
    assert_eq!(read.to_string(), expected.to_string());
}

/// Whether the framing and the encoding of every document are right.
fn well_formed(bytes: &[u8]) -> bool {
    Container::read(bytes).is_ok_and(|container| {
        container.sections().iter().all(|&section| {
            container
                .bytes(section)
                .is_ok_and(|bytes| match Kind::from_code(section.kind) {
                    None | Some(Kind::Positions | Kind::Triangles) => true,
                    Some(_) => cbor::validate(&bytes, cbor::Limits::default()).is_ok(),
                })
        })
    })
}

#[test]
fn both_readers_refuse_the_same_files() {
    let bytes = everything().to_bytes().unwrap();
    let mut walk = Walk(0x2545_f491_4f6c_dd1d);
    let mut files = vec![bytes.clone()];
    for cut in (0..bytes.len()).step_by(97).chain(0..64) {
        files.push(bytes[..cut].to_vec());
    }
    for round in 0..4_000 {
        let mut changed = bytes.clone();
        let limit = if round % 2 == 0 { 32 * 11 } else { bytes.len() };
        let at = walk.below(limit);
        changed[at] = match walk.below(2) {
            0 => changed[at] ^ (1 << walk.below(8)),
            _ => walk.next().to_le_bytes()[0],
        };
        files.push(if round % 10 == 0 {
            changed
        } else {
            sealed(changed)
        });
    }
    let mut child = reader()
        .arg("--verdicts")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("python3 runs");
    let mut stdin = child.stdin.take().unwrap();
    let sent = files.clone();
    let writer = std::thread::spawn(move || {
        for file in sent {
            stdin.write_all(&(file.len() as u64).to_le_bytes()).unwrap();
            stdin.write_all(&file).unwrap();
        }
    });
    let output = child.wait_with_output().unwrap();
    writer.join().unwrap();
    let output = String::from_utf8(output.stdout).unwrap();
    let verdicts: Vec<&str> = output.lines().collect();
    assert_eq!(verdicts.len(), files.len());
    let mut accepted = 0;
    for (index, (file, verdict)) in files.iter().zip(verdicts).enumerate() {
        assert_eq!(
            well_formed(file),
            verdict == "ok",
            "file {index}: {verdict}"
        );
        accepted += usize::from(verdict == "ok");
    }
    println!("{accepted} of {} accepted by both", files.len());
    assert!(accepted > 100 && accepted < files.len());
}

/// The example of the specification is the file it says it is.
#[test]
fn the_example_in_the_specification_is_right() {
    let page = support::fixtures().join("../docs/src/binary.md");
    let page = std::fs::read_to_string(page).unwrap();
    let example = page.split("```text\n").nth(1).unwrap();
    let example = example.split("```").next().unwrap();
    // Each line: bytes in hexadecimal, then what they are.
    let bytes: Vec<u8> = example
        .lines()
        .flat_map(|line| line.split("  ").next().unwrap().split_whitespace())
        .map(|byte| u8::from_str_radix(byte, 16).unwrap())
        .collect();
    let contents = Contents {
        report: Some(axioval_ir::Report::default()),
        ..Contents::default()
    };
    let written = contents.to_bytes().unwrap();
    if bytes != written {
        for row in written.chunks(16) {
            let row: Vec<String> = row.iter().map(|byte| format!("{byte:02X}")).collect();
            println!("{}", row.join(" "));
        }
    }
    assert!(bytes == written, "{} bytes", written.len());
}
