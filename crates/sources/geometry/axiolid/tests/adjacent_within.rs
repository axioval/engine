//! `adjacent-space` between openings and spaces known within deviations
//! (#506).

mod invented;

use std::sync::Arc;

use axioval_axiolid::{AxiolidDerivedRelationshipService, AxiolidGeometry};
use axioval_engine::{
    DerivedRelationshipServiceHandle, RelationshipQuery, RelationshipSelectionRequest,
    SemanticRelationship, TraversalDirection,
};
use axioval_ir::{ObjectId, SourceId};
use invented::{AS_WRITTEN, Placed, prism, random, rectangle};

fn source() -> SourceId {
    SourceId::new("cad", "model").unwrap()
}

fn id(local: &str) -> ObjectId {
    ObjectId::new(source(), local).unwrap()
}

/// A box in plan and elevation, with its mesh's deviation: every corner is
/// moved by up to a third of it along each axis.
#[derive(Clone, Copy, Debug)]
struct Body([f64; 2], [f64; 2], [f64; 2], f64);

fn with(geometry: AxiolidGeometry, name: &str, body: Body, placed: Placed) -> AxiolidGeometry {
    let Body(x, y, z, deviation) = body;
    let mesh = Placed {
        noise: placed.noise + 0.57 * deviation,
        ..placed
    }
    .place(prism(rectangle(x, y), z, true));
    if deviation > 0.0 {
        geometry.with_tessellated_mesh(id(name), mesh, deviation)
    } else {
        geometry.with_mesh(id(name), mesh)
    }
}

/// The spaces beside `opening`, or why that is undecided.
fn adjacent(
    opening: Body,
    spaces: &[(&str, Body)],
    placed: Placed,
    reach: f64,
) -> Result<Vec<String>, String> {
    let mut geometry = with(AxiolidGeometry::new(), "opening", opening, placed);
    for (name, body) in spaces {
        geometry = with(geometry, name, *body, placed);
    }
    let service = spaces.iter().fold(
        AxiolidDerivedRelationshipService::new(geometry).with_opening(id("opening")),
        |service, (name, _)| service.with_space(id(name)),
    );
    let relationship = format!("axioval:derived.adjacent-space;reach={reach}");
    let request = RelationshipSelectionRequest::try_new(
        id("opening"),
        spaces.iter().map(|(name, _)| id(name)).collect(),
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
                .collect()
        })
        .map_err(|error| error.to_string())
}

const STOREY: [f64; 2] = [0.0, 2.8];

/// The issue's window: 0.10 m thick, flush with or set back in a wall
/// 0.30 m thick beside a faceted space, reaches that space; a door between
/// two rooms reaches both, and which of the bodies is the tessellation does
/// not matter.
#[test]
fn an_opening_beside_a_tessellated_space_reaches_it() {
    for (opening, space) in [(0.0, 0.002), (0.002, 0.0), (0.002, 0.002)] {
        for set_back in [0.0, 0.05, 0.2] {
            let window = Body(
                [1.0, 2.2],
                [-0.1 - set_back, -set_back],
                [0.9, 2.1],
                opening,
            );
            let room = Body([0.0, 4.0], [0.0, 3.0], STOREY, space);
            let read = adjacent(window, &[("room", room)], AS_WRITTEN, 1.0);
            assert_eq!(read, Ok(vec!["room".to_owned()]), "{opening} {set_back}");
        }
        let door = Body([1.0, 2.0], [-0.15, -0.05], [0.0, 2.1], opening);
        let read = adjacent(
            door,
            &[
                ("hall", Body([0.0, 4.0], [-3.0, -0.2], STOREY, space)),
                ("room", Body([0.0, 4.0], [0.0, 3.0], STOREY, space)),
            ],
            AS_WRITTEN,
            1.0,
        );
        assert_eq!(read, Ok(vec!["hall".to_owned(), "room".to_owned()]));
    }
}

/// Only an opening whose middle lies within the deviations of the end of a
/// space's face, or whose reach ends there, is undecided, naming both.
#[test]
fn an_opening_at_the_end_of_a_tessellated_face_is_undecided() {
    let room = Body([0.0, 4.0], [0.0, 3.0], STOREY, 0.01);
    let window = |middle: f64| Body([middle - 0.6, middle + 0.6], [-0.3, -0.2], [0.9, 2.1], 0.0);
    let read =
        |middle: f64, reach: f64| adjacent(window(middle), &[("room", room)], AS_WRITTEN, reach);
    assert_eq!(read(3.98, 1.0), Ok(vec!["room".to_owned()]));
    assert_eq!(read(4.02, 1.0), Ok(Vec::new()));
    for middle in [3.995, 4.0, 4.005] {
        let refused = read(middle, 1.0).unwrap_err();
        assert!(
            refused.contains("cad:model/room is known within 0.010000 m")
                && refused.contains("cad:model/opening"),
            "{refused}"
        );
    }
    assert_eq!(read(2.0, 0.215), Ok(vec!["room".to_owned()]));
    assert_eq!(read(2.0, 0.185), Ok(Vec::new()));
    assert!(read(2.0, 0.2).is_err());
}

/// Two spaces one behind the other: the nearer one is beside the opening,
/// and where the deviations leave open which is nearer, neither is stated.
#[test]
fn the_first_space_behind_an_opening_is_told_apart_or_left_open() {
    let window = Body([1.0, 2.2], [-0.1, 0.0], [0.9, 2.1], 0.0);
    let behind = |gap: f64| {
        adjacent(
            window,
            &[
                ("duct", Body([0.0, 4.0], [0.1, 0.4], STOREY, 0.005)),
                ("room", Body([0.0, 4.0], [0.1 + gap, 3.0], STOREY, 0.005)),
            ],
            AS_WRITTEN,
            1.0,
        )
    };
    assert_eq!(behind(0.3), Ok(vec!["duct".to_owned()]));
    assert_eq!(behind(0.03), Ok(vec!["duct".to_owned()]));
    assert!(behind(0.005).unwrap_err().contains("begins first"));
}

/// Openings and rooms of invented sizes, places, turns and deviations,
/// their corners moved within them: what is decided is as built, and
/// everything clear of a face's end and of the reach is decided.
#[test]
fn a_sweep_of_openings_near_tessellated_spaces_is_decided_as_built() {
    let (mut decided, mut open) = (0, 0);
    for case in 0..2000_u64 {
        let mut state = case.wrapping_mul(0x2545_f491_4f6c_dd1d);
        let mut within =
            |low: f64, high: f64| low + (high - low) * 0.5 * (1.0 + random(&mut state));
        let deviations = [0.0, 5e-4, 3e-3];
        let opening = deviations[usize::try_from(case % 3).unwrap()];
        let space = deviations[usize::try_from(case / 3 % 3).unwrap()];
        let (width, thickness) = (within(0.6, 2.0), within(0.05, 0.3));
        let length = within(2.0, 6.0);
        // Its middle: anywhere along the wall, or near the room's end.
        let middle = if case % 2 == 0 {
            within(-0.5, length + 0.5)
        } else {
            length + within(-0.02, 0.02)
        };
        let gap = [0.0, 0.02, 0.2, within(0.9, 1.1)][usize::try_from(case / 18 % 4).unwrap()];
        let window = Body(
            [middle - 0.5 * width, middle + 0.5 * width],
            [-gap - thickness, -gap],
            [0.9, 2.1],
            opening,
        );
        let room = Body([0.0, length], [0.0, 3.0], STOREY, space);
        let hall = Body([0.0, length], [-4.0, -gap - thickness - 0.1], STOREY, space);
        let spaces = if case % 5 == 0 {
            vec![("room", room)]
        } else {
            vec![("hall", hall), ("room", room)]
        };
        let (sin, cos) = within(0.0, 360.0).to_radians().sin_cos();
        let placed = Placed {
            turn: if case % 7 == 0 {
                (0.6, 0.8)
            } else {
                (cos, sin)
            },
            at: [[0.0; 3], [37.0, -12.0, 3.1]][usize::try_from(case / 72 % 2).unwrap()],
            noise: 0.0,
            seed: case,
        };
        let read = adjacent(window, &spaces, placed, 1.0);
        // How far the opening's middle is from a face's end, and the room's
        // face from the reach.
        let clear = middle.abs().min((length - middle).abs());
        let reached = middle > 0.0 && middle < length;
        let mut built = Vec::new();
        if reached && spaces.len() > 1 {
            built.push("hall".to_owned());
        }
        if reached && gap < 1.0 {
            built.push("room".to_owned());
        }
        match read {
            Ok(read) => {
                assert_eq!(read, built, "{case} {window:?} {room:?} {placed:?}");
                decided += 1;
            }
            Err(why) => {
                // Thirty deviations hold the turn a window thrice as wide as
                // thick leaves open.
                let band = 30.0 * (opening + space);
                assert!(
                    clear <= band || (gap - 1.0).abs() <= band,
                    "{case} {window:?} {room:?} {placed:?}: {why}"
                );
                open += 1;
            }
        }
    }
    assert!(decided > 1200 && open > 50, "{decided} {open}");
}
