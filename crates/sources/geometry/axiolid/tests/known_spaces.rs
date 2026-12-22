//! Which spaces hold, lie near and cover others, known within a deviation:
//! corners rounded apart, tessellations, bodies far out (#541).

mod invented;

use std::sync::Arc;

use axioval_axiolid::{AxiolidDerivedRelationshipService, AxiolidGeometry};
use axioval_engine::{
    DerivedRelationshipServiceHandle, RelationshipQuery, RelationshipSelectionRequest,
    SemanticRelationship, TraversalDirection,
};
use axioval_ir::{ObjectId, SourceId};
use invented::{AS_WRITTEN, Known, known, prism, random, rectangle};

fn source() -> SourceId {
    SourceId::new("cad", "model").unwrap()
}

fn id(local: &str) -> ObjectId {
    ObjectId::new(source(), local).unwrap()
}

/// A box in plan and elevation.
type Block = ([f64; 2], [f64; 2], [f64; 2]);

/// The spaces `relationship` reaches from `x`, or why that is undecided.
fn reached(
    blocks: &[(&str, Block)],
    spaces: &[&str],
    relationship: &str,
    known: Known,
) -> Result<Vec<String>, String> {
    let geometry = blocks
        .iter()
        .fold(AxiolidGeometry::new(), |geometry, (name, (x, y, z))| {
            known.register(geometry, id(name), prism(rectangle(*x, *y), *z, false))
        });
    let service = spaces.iter().fold(
        AxiolidDerivedRelationshipService::new(geometry),
        |service, space| service.with_space(id(space)),
    );
    let request = RelationshipSelectionRequest::try_new(
        id("x"),
        spaces.iter().map(|space| id(space)).collect(),
        RelationshipQuery::Related {
            relationship: SemanticRelationship::try_new(relationship).unwrap(),
            direction: TraversalDirection::Forward,
            follow_chain: false,
        },
    )
    .unwrap();
    DerivedRelationshipServiceHandle::new(Arc::new(service))
        .select(&request)
        .map(|selection| {
            selection
                .candidates()
                .iter()
                .map(|candidate| candidate.local_id.clone())
                .filter(|name| name != "x")
                .collect()
        })
        .map_err(|error| error.to_string())
}

/// How far a body known so may lie from the one built, with room for both.
fn band(known: Known) -> f64 {
    10.0 * (known.chords + known.placed.noise) + 1e-6
}

#[test]
fn an_element_lies_in_the_space_it_was_built_in() {
    let (mut decided, mut open) = (0, 0);
    for case in 0..1500_u64 {
        let mut state = case.wrapping_mul(0x2545_f491_4f6c_dd1d);
        let known = known(case, &mut state);
        let mut within =
            |low: f64, high: f64| low + (high - low) * 0.5 * (1.0 + random(&mut state));
        // Rooms at x 0 to 4 and 4.2 to 8; a device whose middle lies
        // anywhere, or by the side of the first room.
        let x = if case % 2 == 0 {
            within(-1.0, 9.0)
        } else {
            4.0 + within(-0.02, 0.02)
        };
        let (depth, height) = (within(0.5, 3.5), within(0.5, 2.5));
        let about = |at: f64, half: f64| [at - half, at + half];
        let block = |x: [f64; 2]| (x, [0.0, 4.0], [0.0, 3.0]);
        let blocks = [
            ("a", block([0.0, 4.0])),
            ("b", block([4.2, 8.0])),
            ("x", (about(x, 0.05), about(depth, 0.1), about(height, 0.1))),
        ];
        let horizontal = [0.0, 0.05, 0.5][usize::try_from(case / 20 % 3).unwrap()];
        let relationship =
            format!("axioval:derived.contained-in-space;horizontal={horizontal};vertical=0.3");
        let off = |[from, to]: [f64; 2]| (from - x).max(x - to).max(0.0);
        let (first, second) = (off([0.0, 4.0]), off([4.2, 8.0]));
        let built: Vec<String> = if first == 0.0 || (first <= horizontal && first < second) {
            vec!["a".into()]
        } else if second == 0.0 || second <= horizontal {
            vec!["b".into()]
        } else {
            Vec::new()
        };
        match reached(&blocks, &["a", "b"], &relationship, known) {
            Ok(read) => {
                assert_eq!(read, built, "{case} {known:?} {x} {horizontal}");
                decided += 1;
            }
            Err(why) => {
                let edges = [x, x - 4.0, x - 4.2, x - 8.0].map(f64::abs);
                let nearest = edges.into_iter().fold(f64::INFINITY, f64::min);
                // By a room's side, at the tolerance's end, or midway.
                let limit = [first - horizontal, second - horizontal, first - second]
                    .map(f64::abs)
                    .into_iter()
                    .fold(nearest, f64::min);
                // The nearest point of a side may be read as far along it as
                // twice what is known allows for: the root of that.
                let spread = band(known) + 3.0 * band(known).sqrt();
                assert!(limit <= spread, "{case} {known:?} {x} {horizontal}: {why}");
                open += 1;
            }
        }
    }
    assert!(decided > 1200 && open > 20, "{decided} {open}");
}

#[test]
fn a_space_is_covered_by_the_larger_one_it_was_built_in() {
    let (mut decided, mut open) = (0, 0);
    for case in 0..600_u64 {
        let mut state = case.wrapping_mul(0x2545_f491_4f6c_dd1d);
        let known = known(case, &mut state);
        let mut within =
            |low: f64, high: f64| low + (high - low) * 0.5 * (1.0 + random(&mut state));
        let (length, width) = (within(2.0, 5.0), within(2.0, 4.0));
        // A group holding a share of it, all of it, or its very twin.
        let kind = case / 20 % 3;
        let share = within(0.5, 1.0);
        let group = match kind {
            0 => ([length * (1.0 - share), 12.0], [-1.0, 5.0], [0.0, 3.0]),
            1 => ([0.0, 12.0], [0.0, 5.0], [0.0, 3.0]),
            _ => ([0.0, length], [0.0, width], [0.0, 3.0]),
        };
        let blocks = [
            ("x", ([0.0, length], [0.0, width], [0.0, 3.0])),
            ("group", group),
        ];
        let covers = match kind {
            0 => share >= 0.8,
            1 => true,
            _ => false,
        };
        let built: Vec<String> = covers.then(|| "group".to_owned()).into_iter().collect();
        match reached(
            &blocks,
            &["x", "group"],
            "axioval:derived.overlapping-group-space;ratio=0.8",
            known,
        ) {
            Ok(read) => {
                assert_eq!(read, built, "{case} {known:?} {group:?}");
                decided += 1;
            }
            Err(why) => {
                // Chords leave open which of two twins is the larger.
                assert!(
                    (kind == 0 && (share - 0.8).abs() <= 10.0 * band(known))
                        || (kind == 2 && known.chords > 0.0),
                    "{case} {known:?} {group:?}: {why}"
                );
                assert!(why.contains("known within"), "{why}");
                open += 1;
            }
        }
    }
    assert!(decided > 500 && open > 20, "{decided} {open}");
}

/// Undecided cases name the space and what is known: a point by a side, one
/// at the end of the tolerance, one as near to two.
#[test]
fn what_a_tessellation_leaves_open_names_the_space() {
    let known = Known {
        placed: AS_WRITTEN,
        chords: 0.01,
    };
    let read = |x: f64, relationship: &str| {
        let block = |x: [f64; 2]| (x, [0.0, 4.0], [0.0, 3.0]);
        let device = ([x - 0.05, x + 0.05], [1.9, 2.1], [1.4, 1.6]);
        reached(
            &[
                ("a", block([0.0, 4.0])),
                ("b", block([4.4, 8.0])),
                ("x", device),
            ],
            &["a", "b"],
            relationship,
            known,
        )
    };
    let plain = "axioval:derived.contained-in-space";
    let refused = read(4.005, plain).unwrap_err();
    assert!(
        refused.contains("model/a") && refused.contains("known within 0.0273"),
        "{refused}"
    );
    assert_eq!(read(3.9, plain), Ok(vec!["a".to_owned()]));
    assert_eq!(read(4.1, plain), Ok(Vec::new()));
    let near = "axioval:derived.contained-in-space;horizontal=0.6;vertical=1";
    let refused = read(4.205, near).unwrap_err();
    assert!(refused.contains("equally near"), "{refused}");
    let refused = read(8.59, near).unwrap_err();
    assert!(refused.contains("within the tolerances"), "{refused}");
}
