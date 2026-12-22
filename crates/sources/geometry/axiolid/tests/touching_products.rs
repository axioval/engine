//! `intersects` between products that touch, overlap or lie apart by a
//! little, measured by their own bodies or through their parts (#518).

mod invented;

use std::sync::Arc;

use axioval_axiolid::{AxiolidDerivedRelationshipService, AxiolidGeometry};
use axioval_engine::{
    DerivedRelationshipServiceHandle, RelationshipQuery, RelationshipSelectionRequest,
    SemanticRelationship, TraversalDirection,
};
use axioval_ir::{ObjectId, SourceId};
use invented::{AS_WRITTEN, FAR, Placed, prism, random, rectangle};

fn source() -> SourceId {
    SourceId::new("cad", "model").unwrap()
}

fn id(local: &str) -> ObjectId {
    ObjectId::new(source(), local).unwrap()
}

/// Sixteen machine epsilons of the largest coordinate at [`FAR`]: what a
/// host declares of a body placed there.
const FAR_ROUNDING: f64 = 16.0 * f64::EPSILON * 5_653_010.0;

/// A box as its plan and elevations.
type Block = ([f64; 2], [f64; 2], [f64; 2]);

/// Two layers side by side make one wall.
fn layered(along: [f64; 2], up: [f64; 2]) -> Vec<Block> {
    vec![(along, [0.0, 0.25], up), (along, [0.25, 0.40], up)]
}

fn with_product(
    mut geometry: AxiolidGeometry,
    name: &str,
    blocks: &[Block],
    placed: Placed,
) -> AxiolidGeometry {
    let single = blocks.len() == 1;
    let mut parts = Vec::new();
    for (index, (x, y, z)) in blocks.iter().enumerate() {
        let part = if single {
            id(name)
        } else {
            id(&format!("{name}-{index}"))
        };
        let mesh = placed.place(prism(rectangle(*x, *y), *z, false));
        geometry = if placed.at == FAR {
            geometry.with_tessellated_mesh(part.clone(), mesh, FAR_ROUNDING)
        } else {
            geometry.with_mesh(part.clone(), mesh)
        };
        parts.push(part);
    }
    if single {
        return geometry;
    }
    let body = geometry.compose(&parts).unwrap();
    geometry.with_composed_body(id(name), body)
}

/// Whether product `a` intersects `b`, asked from either.
fn intersects(a: &[Block], b: &[Block], placed: Placed) -> Result<bool, String> {
    let geometry = with_product(AxiolidGeometry::new(), "a", a, placed);
    let geometry = with_product(geometry, "b", b, placed);
    let handle = DerivedRelationshipServiceHandle::new(Arc::new(
        AxiolidDerivedRelationshipService::new(geometry),
    ));
    let ask = |from: &str, to: &str| {
        let request = RelationshipSelectionRequest::try_new(
            id(from),
            vec![id(to)],
            RelationshipQuery::Related {
                relationship: SemanticRelationship::try_new("axioval:derived.intersects").unwrap(),
                direction: TraversalDirection::Forward,
                follow_chain: false,
            },
        )
        .unwrap();
        handle
            .select(&request)
            .map(|selection| !selection.candidates().is_empty())
            .map_err(|error| error.to_string())
    };
    let forward = ask("a", "b");
    assert_eq!(forward.is_ok(), ask("b", "a").is_ok());
    forward
}

/// The issue's model: walls of two layers, one standing on another and two
/// end to end, do not intersect; the same walls run into one another do.
#[test]
fn walls_of_layers_that_touch_do_not_intersect() {
    let lower = layered([0.0, 4.0], [-2.5, 0.0]);
    for upper in [
        layered([0.0, 4.0], [0.0, 2.8]),
        layered([4.0, 6.0], [0.0, 2.8]),
        layered([4.0, 6.0], [-2.5, 0.0]),
    ] {
        assert_eq!(intersects(&lower, &upper, AS_WRITTEN), Ok(false));
        // As one body each.
        let whole = |blocks: &[Block]| vec![(blocks[0].0, [0.0, 0.40], blocks[0].2)];
        assert_eq!(
            intersects(&whole(&lower), &whole(&upper), AS_WRITTEN),
            Ok(false)
        );
        assert_eq!(intersects(&lower, &whole(&upper), AS_WRITTEN), Ok(false));
    }
    for upper in [
        layered([0.0, 4.0], [-0.01, 2.8]),
        layered([3.99, 6.0], [-2.5, 0.0]),
    ] {
        assert_eq!(intersects(&lower, &upper, AS_WRITTEN), Ok(true));
    }
}

/// Pairs of invented walls meeting in several ways with a gap or an overlap
/// of known size, turned, moved and rounded: touching pairs do not
/// intersect, an overlap beyond the rounding is never missed, and one apart
/// is never found.
#[test]
fn a_sweep_of_meeting_products_is_decided_as_built() {
    let mut found = 0;
    // Every eleventh of a sweep of 1,200 that passes as a whole.
    for case in (0..1200_u64).step_by(11) {
        let mut state = case.wrapping_mul(0x2545_f491_4f6c_dd1d);
        let mut within =
            |low: f64, high: f64| low + (high - low) * 0.5 * (1.0 + random(&mut state));
        let pick = |of: u64, count: u64| case / of % count;
        // Negative overlaps, positive leaves a gap.
        let gap = [0.0, -1e-2, 0.0, -5e-6, 1e-5, 0.0][usize::try_from(pick(1, 6)).unwrap()];
        let (length, height) = (within(1.0, 6.0), within(1.0, 4.0));
        let one = layered([0.0, length], [0.0, height]);
        let other: Vec<Block> = match pick(6, 4) {
            // Standing on it.
            0 => layered([0.3, length + 0.5], [height + gap, height + gap + 2.8]),
            // End to end.
            1 => layered([length + gap, length + gap + 2.0], [0.0, height]),
            // Its end against the other's side.
            2 => {
                let at = within(0.0, length - 0.4);
                vec![
                    ([at, at + 0.2], [0.40 + gap, 3.0], [0.0, height]),
                    ([at + 0.2, at + 0.35], [0.40 + gap, 3.0], [0.0, height]),
                ]
            }
            // Side by side.
            _ => vec![([0.5, length + 1.0], [0.40 + gap, 0.6], [0.2, height])],
        };
        let one = if pick(24, 3) == 0 {
            vec![([0.0, length], [0.0, 0.40], [0.0, height])]
        } else {
            one
        };
        let degrees: f64 =
            [0.0, 28.0, 30.0, within(0.0, 360.0)][usize::try_from(pick(72, 4)).unwrap()];
        let (sin, cos) = degrees.to_radians().sin_cos();
        let placed = Placed {
            turn: if pick(72, 8) == 5 {
                (0.6, 0.8)
            } else {
                (cos, sin)
            },
            at: [[0.0; 3], [37.0, -12.0, 3.1], FAR][usize::try_from(pick(7, 3)).unwrap()],
            noise: [0.0, 5e-9, 5e-8][usize::try_from(pick(5, 3)).unwrap()],
            seed: case,
        };
        let read = intersects(&one, &other, placed);
        if gap < 0.0 {
            assert_eq!(read, Ok(true), "{case} {gap} {placed:?} {one:?} {other:?}");
            found += 1;
        } else {
            assert_eq!(read, Ok(false), "{case} {gap} {placed:?} {one:?} {other:?}");
        }
    }
    assert!(found > 30, "{found}");
}
