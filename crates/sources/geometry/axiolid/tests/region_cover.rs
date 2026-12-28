//! The region two bodies share and what a cover leaves of it (#625): two
//! workplaces above one another and a net between them, and a wall joining
//! another with cladding running on behind it, turned in space and far out.
#![allow(missing_docs)]

use std::sync::Arc;

use axiolid_core::Vec3;
use axiolid_mesh::TriMesh;
use axioval_axiolid::{AxiolidGeometry, AxiolidPlanAreaService};
use axioval_engine::{
    PlanAreaError, PlanAreaServiceHandle, RegionCover, RegionCoverRequest, RegionMeeting,
};
use axioval_ir::{ObjectId, SourceId};

fn source() -> SourceId {
    SourceId::new("cad", "model").unwrap()
}

fn id(local: &str) -> ObjectId {
    ObjectId::new(source(), local).unwrap()
}

/// A model's placement: a turn about the vertical, then about `X`, and a
/// move.
#[derive(Clone, Copy, Debug)]
struct Placed {
    turn: f64,
    tilt: f64,
    at: [f64; 3],
}

impl Placed {
    fn point(self, [x, y, z]: [f64; 3]) -> Vec3 {
        let (sin, cos) = self.turn.sin_cos();
        let (x, y) = (x * cos - y * sin, x * sin + y * cos);
        let (sin, cos) = self.tilt.sin_cos();
        let (y, z) = (y * cos - z * sin, y * sin + z * cos);
        Vec3::new(x + self.at[0], y + self.at[1], z + self.at[2])
    }

    /// The closed box `[low, high]`, its faces turned outwards, one side
    /// moved by `lean` along `Y` at its top.
    fn leaning(self, low: [f64; 3], high: [f64; 3], lean: f64) -> TriMesh {
        let positions = (0..8)
            .map(|corner| {
                let pick = |axis: usize| {
                    if corner & (1 << axis) == 0 {
                        low[axis]
                    } else {
                        high[axis]
                    }
                };
                let moved = if corner & 2 == 0 && corner & 4 != 0 {
                    lean
                } else {
                    0.0
                };
                self.point([pick(0), pick(1) + moved, pick(2)])
            })
            .collect();
        let quads: [[u32; 4]; 6] = [
            [0, 4, 6, 2],
            [1, 3, 7, 5],
            [0, 1, 5, 4],
            [2, 6, 7, 3],
            [0, 2, 3, 1],
            [4, 5, 7, 6],
        ];
        let indices = quads
            .iter()
            .flat_map(|[a, b, c, d]| [*a, *b, *c, *a, *c, *d])
            .collect();
        TriMesh::new(positions, indices)
    }

    fn cuboid(self, low: [f64; 3], high: [f64; 3]) -> TriMesh {
        self.leaning(low, high, 0.0)
    }
}

const fn placed(turn: f64, tilt: f64, at: [f64; 3]) -> Placed {
    Placed { turn, tilt, at }
}

/// Upright, a model turned and moved.
const UPRIGHT: [Placed; 5] = [
    placed(0.0, 0.0, [0.0; 3]),
    placed(0.35, 0.0, [12.0, -7.0, 3.0]),
    placed(std::f64::consts::FRAC_PI_2, 0.0, [0.0; 3]),
    placed(1.1, 0.0, [4_120.0, 5_650.0, 240.0]),
    placed(2.7, 0.0, [412_000.0, 5_653_000.0, 240.0]),
];

fn service(bodies: Vec<(&str, TriMesh, f64)>) -> PlanAreaServiceHandle {
    let geometry = bodies.into_iter().fold(
        AxiolidGeometry::new(),
        |geometry, (local, mesh, deviation)| {
            if deviation > 0.0 {
                geometry.with_tessellated_mesh(id(local), mesh, deviation)
            } else {
                geometry.with_mesh(id(local), mesh)
            }
        },
    );
    PlanAreaServiceHandle::new(Arc::new(AxiolidPlanAreaService::new(geometry, source())))
}

fn asked(
    service: &PlanAreaServiceHandle,
    meeting: RegionMeeting,
    (object, others): (&str, &[&str]),
    cover: &[&str],
    (growth, between): (f64, bool),
) -> Result<RegionCover, PlanAreaError> {
    let ids = |locals: &[&str]| locals.iter().map(|local| id(local)).collect::<Vec<_>>();
    service.measure_region_cover(
        &RegionCoverRequest::try_new(
            id(object),
            &ids(others),
            meeting,
            &ids(cover),
            growth,
            between,
        )
        .unwrap(),
    )
}

#[track_caller]
fn holds((low, high): (f64, f64), value: f64, width: f64) {
    assert!(
        low <= value + 1e-6 && value - 1e-6 <= high && high - low <= width + 1e-6,
        "[{low}, {high}] must hold {value} within {width}"
    );
}

/// A lower workplace 10 m long, a higher one over its last 3 m, and nets
/// 2 m wide: `net` under all of the overlap, `half` under 1.5 m of it,
/// `below` under the lower workplace.
fn workplaces(at: Placed) -> PlanAreaServiceHandle {
    service(vec![
        ("low", at.cuboid([0.0, 0.0, 0.0], [10.0, 2.0, 0.2]), 0.0),
        ("high", at.cuboid([7.0, 0.0, 5.0], [17.0, 2.0, 5.2]), 0.0),
        ("net", at.cuboid([7.0, 0.0, 3.0], [17.0, 2.0, 3.02]), 0.0),
        ("half", at.cuboid([8.5, 0.0, 3.0], [17.0, 2.0, 3.02]), 0.0),
        ("below", at.cuboid([0.0, 0.0, -1.0], [17.0, 2.0, -0.9]), 0.0),
        ("beside", at.cuboid([20.0, 0.0, 5.0], [27.0, 2.0, 5.2]), 0.0),
        ("next", at.cuboid([10.0, 0.0, 5.0], [27.0, 2.0, 5.2]), 0.0),
    ])
}

#[test]
fn only_the_part_two_workplaces_overlap_over_has_to_be_covered() {
    for at in UPRIGHT {
        let service = workplaces(at);
        for between in [false, true] {
            for (cover, left) in [(&["net"][..], 0.0), (&["half"], 3.0), (&[], 6.0)] {
                for pair in [("low", ["high"]), ("high", ["low"])] {
                    let found = asked(
                        &service,
                        RegionMeeting::Plan,
                        (pair.0, &pair.1),
                        cover,
                        (0.0, between),
                    )
                    .unwrap();
                    holds(found.region_square_metres(), 6.0, 0.0);
                    holds(found.uncovered_square_metres(), left, 0.0);
                    holds(found.covered_square_metres(), 6.0 - left, 0.0);
                }
            }
        }
        // A net under the lower one covers its plan, but not between the two.
        for (between, left) in [(false, 0.0), (true, 6.0)] {
            let found = asked(
                &service,
                RegionMeeting::Plan,
                ("low", &["high"]),
                &["below"],
                (0.0, between),
            )
            .unwrap();
            holds(found.uncovered_square_metres(), left, 0.0);
        }
        // Growth closes the strip it reaches over.
        let found = asked(
            &service,
            RegionMeeting::Plan,
            ("low", &["high"]),
            &["half"],
            (0.5, true),
        )
        .unwrap();
        // Within what a corner's round growth is drawn by.
        holds(found.uncovered_square_metres(), 2.0, 0.02);
        // One standing beside, and one only touching it in plan, share nothing.
        for other in ["beside", "next"] {
            let found = asked(
                &service,
                RegionMeeting::Plan,
                ("low", &[other]),
                &["net"],
                (0.0, true),
            )
            .unwrap();
            holds(found.region_square_metres(), 0.0, 0.0);
        }
    }
}

/// Two workplaces above a third at different heights, over parts of it that
/// overlap: each has its own space between.
#[test]
fn each_workplace_above_has_its_own_space_between() {
    let at = UPRIGHT[1];
    let service = service(vec![
        ("low", at.cuboid([0.0, 0.0, 0.0], [10.0, 2.0, 0.2]), 0.0),
        ("mid", at.cuboid([5.0, 0.0, 3.0], [8.0, 2.0, 3.2]), 0.0),
        ("top", at.cuboid([7.0, 0.0, 6.0], [10.0, 2.0, 6.2]), 0.0),
        ("upper", at.cuboid([5.0, 0.0, 5.0], [10.0, 2.0, 5.02]), 0.0),
        ("lower", at.cuboid([5.0, 0.0, 1.0], [10.0, 2.0, 1.02]), 0.0),
    ]);
    let left = |cover: &str| {
        let found = asked(
            &service,
            RegionMeeting::Plan,
            ("low", &["mid", "top"]),
            &[cover],
            (0.0, true),
        )
        .unwrap();
        holds(found.region_square_metres(), 10.0, 0.0);
        found.uncovered_square_metres()
    };
    holds(left("lower"), 0.0, 0.0);
    // Between `low` and `top`, but above `mid`.
    holds(left("upper"), 6.0, 0.0);
}

/// A wall 0.2 m thick and 3 m high ending `gap` before one it joins, whose
/// cladding runs on behind the end up to `up` metres.
fn junction(at: Placed, gap: f64, up: f64, deviation: f64) -> PlanAreaServiceHandle {
    service(vec![
        ("wall", at.cuboid([-0.1, gap, 0.0], [0.1, 4.0, 3.0]), 0.0),
        ("host", at.cuboid([-3.0, -0.3, 0.0], [3.0, 0.0, 3.0]), 0.0),
        (
            "cladding",
            at.cuboid([-3.0, 0.0, 0.0], [3.0, 0.0125, up]),
            deviation,
        ),
        (
            "behind",
            at.cuboid([-3.0, -0.32, 0.0], [3.0, -0.3, 3.0]),
            0.0,
        ),
    ])
}

#[test]
fn a_strip_left_out_behind_a_junction_is_noticed() {
    let tilted = [
        placed(0.4, 0.6, [3.0, 2.0, 1.0]),
        placed(2.2, 1.3, [120.0, 0.0, 7.0]),
    ];
    for at in UPRIGHT.into_iter().chain(tilted) {
        let face = RegionMeeting::Face { gap: 0.0125 };
        for (up, left) in [(3.0, 0.0), (2.5, 0.1)] {
            let service = junction(at, 0.0125, up, 0.0);
            for between in [false, true] {
                for (object, other) in [("wall", "host"), ("host", "wall")] {
                    let found = asked(
                        &service,
                        face,
                        (object, &[other]),
                        &["cladding"],
                        (0.0, between),
                    )
                    .unwrap();
                    holds(found.region_square_metres(), 0.6, 0.0);
                    holds(found.uncovered_square_metres(), left, 0.0);
                }
            }
        }
        let service = junction(at, 0.0125, 3.0, 0.0);
        for (cover, between, left) in [
            (&[][..], true, 0.6),
            // Cladding on the far side is not between the two.
            (&["behind"], true, 0.6),
            (&["behind"], false, 0.0),
        ] {
            let found = asked(&service, face, ("wall", &["host"]), cover, (0.0, between)).unwrap();
            holds(found.uncovered_square_metres(), left, 0.0);
        }
        // Farther apart than asked, they do not meet.
        let near = RegionMeeting::Face { gap: 0.005 };
        let found = asked(&service, near, ("wall", &["host"]), &[], (0.0, true)).unwrap();
        holds(found.region_square_metres(), 0.0, 0.0);
        // Against each other nothing fits between.
        let service = junction(at, 0.0, 3.0, 0.0);
        let touching = RegionMeeting::Face { gap: 0.001 };
        let found = asked(&service, touching, ("wall", &["host"]), &[], (0.0, true)).unwrap();
        holds(found.region_square_metres(), 0.6, 0.0);
        holds(found.uncovered_square_metres(), 0.6, 0.0);
    }
}

#[test]
fn what_shapes_leave_open_widens_the_bounds() {
    let face = RegionMeeting::Face { gap: 0.0125 };
    let at = UPRIGHT[1];
    // A tessellated cover ends within its deviation.
    let found = asked(
        &junction(at, 0.0125, 2.5, 0.002),
        face,
        ("wall", &["host"]),
        &["cladding"],
        (0.0, false),
    )
    .unwrap();
    assert!(!found.evidence().exact);
    let (low, high) = found.uncovered_square_metres();
    assert!(
        low < 0.1 && high > 0.1 && low > 0.0995 && high < 0.1015,
        "[{low}, {high}]"
    );
    // A wall end leaning by 1 mm over its height is no parallel face: the
    // region may be there or not.
    let service = service(vec![
        (
            "wall",
            at.leaning([-0.1, 0.0, 0.0], [0.1, 4.0, 3.0], 0.001),
            0.0,
        ),
        ("host", at.cuboid([-3.0, -0.3, 0.0], [3.0, 0.0, 3.0]), 0.0),
        ("round", at.cuboid([-0.1, 0.0, 0.0], [0.1, 4.0, 3.0]), 0.01),
    ]);
    for (object, other) in [("host", "wall"), ("wall", "host")] {
        let found = asked(&service, face, (object, &[other]), &[], (0.0, true)).unwrap();
        let (low, high) = found.region_square_metres();
        assert!(low < 1e-6 && high > 0.59, "[{low}, {high}]");
        assert!(found.uncovered_square_metres().1 > 0.59);
    }
    // Curved faces are not told apart.
    let refused = asked(&service, face, ("round", &["host"]), &[], (0.0, true));
    assert!(
        matches!(&refused, Err(PlanAreaError::Unavailable(why)) if why.contains("tessellation")),
        "{refused:?}"
    );
}
