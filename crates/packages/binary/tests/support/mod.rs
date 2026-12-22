//! What the tests share: a file holding everything the format can hold.
#![allow(dead_code)]

use std::path::PathBuf;

use axioval_binary::{Colour, Contents, Exactness, Mesh};
use axioval_ir::{ObjectId, SourceId};
use serde_json::{Value, json};

pub fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures")
}

pub fn read_json(path: &str) -> Value {
    let path = fixtures().join(path);
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    serde_json::from_str(&text).unwrap()
}

fn object(local_id: &str) -> Value {
    json!({"source": {"system": "test", "document": "model"}, "local_id": local_id})
}

/// A check result with every kind of number the contracts carry: integers
/// beyond 2^53, a floating value of a whole amount, `-0.0`, the smallest and
/// the largest double.
pub fn result() -> Value {
    json!({
        "report": {
            "findings": [{
                "id": "6bce07c6-5d01-5b30-ba29-2c71bbe634b3",
                "rule_id": "clear-width",
                "object_id": object("#4"),
                "severity": "error",
                "message": "Tür: 0,79 m < 0,80 m",
                "related": [object("#5")],
                "evidence": [{
                    "source": {"system": "test", "document": "model"},
                    "locator": "gap:#4:#5",
                    "exact": false,
                    "witness": {
                        "kind": "separation",
                        "point_a": {"metres": [0.1, -0.0, 5e-324], "deviation_metres": 0.0},
                        "point_b": {"metres": [1.797_693_134_862_315_7e308, 1.0, 100_000.0], "deviation_metres": 0.001},
                    },
                }],
                "explanation": {"entries": [
                    {"path": "requirement.compare", "kind": "compare", "value": "false", "deciding": true},
                ]},
            }],
            "not_evaluated": [{
                "rule_id": "fire-rating",
                "object_id": null,
                "reason": "incomplete_evidence",
                "message": "no rating is stated",
            }],
            "tables": [{
                "rule_id": "areas",
                "name": "areas",
                "columns": [{"id": "area", "kind": "quantity", "dimension": "area"}],
                "rows": [
                    {"object_id": object("#1"), "values": [{"type": "exact", "value": 12.0}]},
                    {"object_id": object("#2"), "values": [{"type": "interval", "lower": 0.1, "upper": 0.3}]},
                    {"object_id": object("#3"), "values": [{"type": "unknown"}]},
                ],
            }],
            "rules": [
                {"rule_id": "clear-width", "checked": 2, "failed": 1, "not_evaluated": 0, "status": "failed"},
                {"rule_id": "stairs", "checked": 0, "failed": 0, "not_evaluated": 0, "status": "nothing_selected"},
            ],
            "resources": [{
                "id": object("#90"),
                "kind": "material",
                "properties": [
                    {"property_set": "p", "name": "large", "value": {"type": "integer", "value": 9_007_199_254_740_993_i64}, "evidence": null},
                    {"property_set": "p", "name": "least", "value": {"type": "integer", "value": i64::MIN}, "evidence": null},
                    {"property_set": "p", "name": "one", "value": {"type": "integer", "value": 1}, "evidence": null},
                    {"property_set": "p", "name": "one-as-decimal", "value": {"type": "decimal", "value": 1.0}, "evidence": null},
                    {"property_set": "p", "name": "none", "value": {"type": "null"}, "evidence": null},
                ],
                "classifications": [],
                "relationships": {},
            }],
        },
        "integrity": [],
        "objects": {"test:model/#4": {"kind": "door"}},
        "largest": u64::MAX,
    })
}

pub fn mesh(local_id: &str) -> Mesh {
    Mesh {
        object: ObjectId::new(SourceId::new("test", "model").unwrap(), local_id).unwrap(),
        exactness: Exactness::Exact,
        origin: [0.0; 3],
        colour: None,
        positions: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
        triangles: vec![[0, 1, 2]],
    }
}

/// One of everything.
pub fn everything() -> Contents {
    let result = result();
    let tables = serde_json::from_value(result["report"]["tables"].clone()).unwrap();
    let ruleset = read_json("schema-v0.1.0/ruleset.json");
    let definitions = read_json("schema-v0.1.0/definitions.json");
    Contents {
        definitions: vec![serde_json::from_value(definitions).unwrap()],
        rulesets: vec![serde_json::from_value(ruleset).unwrap()],
        tables: Some(tables),
        meshes: vec![
            Mesh {
                exactness: Exactness::Within {
                    deviation_metres: 0.002,
                },
                origin: [4_500_000.0, 5_300_000.0, 0.0],
                colour: Some(Colour {
                    rgb: [0.5, 0.1, 1.0],
                    transparency: Some(0.0),
                }),
                positions: vec![
                    [0.1, 0.2, 0.3],
                    [1.0, -0.0, 0.0],
                    [0.0, 1.0, 1e-300],
                    [0.0, 0.0, 1.0],
                ],
                triangles: vec![[0, 1, 2], [0, 2, 3], [3, 1, 0]],
                ..mesh("#4")
            },
            Mesh {
                exactness: Exactness::Unstated,
                ..mesh("#5")
            },
        ],
        ..Contents::of_result(&result).unwrap()
    }
}

/// A walk over numbers that looks random and is the same each time.
pub struct Walk(pub u64);

impl Walk {
    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    pub fn below(&mut self, limit: usize) -> usize {
        usize::try_from(self.next() % limit as u64).unwrap()
    }
}

/// `file` with every checksum made right for what it now holds, so that a
/// change reaches the checks behind them. Reads the table by its fixed
/// places; what cannot be read is left alone.
pub fn sealed(mut file: Vec<u8>) -> Vec<u8> {
    let word = |file: &[u8], at: usize| u64::from_le_bytes(file[at..at + 8].try_into().unwrap());
    let count = u32::from_le_bytes(file[12..16].try_into().unwrap()) as usize;
    let end = count
        .checked_mul(32)
        .and_then(|table| table.checked_add(32))
        .filter(|&end| end <= file.len());
    for entry in (32..end.unwrap_or(32)).step_by(32) {
        let start = usize::try_from(word(&file, entry + 8)).ok();
        let length = usize::try_from(word(&file, entry + 16)).ok();
        let section = start
            .zip(length)
            .and_then(|(start, length)| file.get(start..start.checked_add(length)?));
        if let Some(checksum) = section.map(crc32fast::hash) {
            file[entry + 24..entry + 28].copy_from_slice(&checksum.to_le_bytes());
        }
    }
    if let Some(end) = end {
        let table = crc32fast::hash(&file[32..end]);
        file[24..28].copy_from_slice(&table.to_le_bytes());
    }
    let header = crc32fast::hash(&file[..28]);
    file[28..32].copy_from_slice(&header.to_le_bytes());
    file
}
