//! Effective coverage of rooms known within a deviation: corners rounded
//! apart, tessellations, bodies far out (#541).

mod invented;

use axioval_axiolid::{AxiolidGeometry, AxiolidPlanAreaService};
use axioval_engine::{
    CoverageEvidence, CoverageRequest, EffectReach, Participant, PlanAreaService,
};
use axioval_ir::{ObjectId, SourceId};
use invented::{AS_WRITTEN, Known, Placed, known, prism, random, rectangle};

fn source() -> SourceId {
    SourceId::new("cad", "model").unwrap()
}

fn id(local: &str) -> ObjectId {
    ObjectId::new(source(), local).unwrap()
}

fn participants(names: &[&str]) -> Vec<Participant> {
    names
        .iter()
        .map(|name| Participant::new(id(name), true))
        .collect()
}

/// A room `west` 5 m by 4 m, half parted by a `screen`, joined by a `door`
/// in a wall 0.2 m thick to a room `east`, each with a source of its own.
struct Scene {
    near: [f64; 2],
    far: [f64; 2],
    screen: f64,
}

impl Scene {
    fn geometry(&self, known: Known) -> AxiolidGeometry {
        let head = |[x, y]: [f64; 2]| rectangle([x - 0.05, x + 0.05], [y - 0.05, y + 0.05]);
        [
            ("west", rectangle([0.0, 5.0], [0.0, 4.0])),
            ("east", rectangle([5.2, 10.2], [0.0, 4.0])),
            ("door", rectangle([5.0, 5.2], [1.5, 2.5])),
            (
                "screen",
                rectangle([self.screen, self.screen + 0.1], [0.0, 2.4]),
            ),
            ("near", head(self.near)),
            ("far", head(self.far)),
        ]
        .into_iter()
        .fold(AxiolidGeometry::new(), |geometry, (name, plan)| {
            known.register(geometry, id(name), prism(plan, [0.0, 2.5], false))
        })
    }

    fn measure(&self, known: Known, reach: EffectReach, range: f64) -> CoverageEvidence {
        let mut request = CoverageRequest::try_new(
            id("west"),
            reach,
            range,
            participants(&["near", "far"]),
            if reach == EffectReach::Grown {
                Vec::new()
            } else {
                participants(&["screen"])
            },
        )
        .unwrap();
        if reach != EffectReach::Grown {
            request = request
                .with_connections(participants(&["east"]), participants(&["door"]))
                .unwrap();
        }
        AxiolidPlanAreaService::new(self.geometry(known), source())
            .measure_coverage(&request)
            .unwrap_or_else(|error| panic!("{known:?} {reach:?}: {error}"))
    }
}

fn bounds(evidence: &CoverageEvidence) -> (f64, f64) {
    let covered = evidence.covered();
    (covered.lower_square_metres(), covered.upper_square_metres())
}

/// The bounds of a scene known loosely and those of the same scene as built
/// hold one covered area, and lie near one another.
#[test]
fn coverage_holds_that_of_the_rooms_built_however_the_corners_are_known() {
    let mut loose = 0;
    // Every seventh of a sweep of 120 that passes as a whole.
    for case in (0..120_u64).step_by(7) {
        let mut state = case.wrapping_mul(0x2545_f491_4f6c_dd1d);
        let mut known = known(case, &mut state);
        if known.chords > 0.0 {
            // The corners of a tessellation lie on the surface.
            known.placed.noise = 0.0;
        }
        let mut within =
            |low: f64, high: f64| low + (high - low) * 0.5 * (1.0 + random(&mut state));
        let scene = Scene {
            near: [within(0.3, 1.8), within(0.3, 3.7)],
            far: [within(5.6, 8.0), within(1.6, 2.4)],
            screen: within(2.2, 3.5),
        };
        let reach = [
            EffectReach::Grown,
            EffectReach::Travel,
            EffectReach::Visible,
        ][usize::try_from(case % 3).unwrap()];
        let range = within(1.5, 7.0);
        let built = Known {
            placed: Placed {
                turn: known.placed.turn,
                ..AS_WRITTEN
            },
            chords: 0.0,
        };
        let (reference, read) = (
            bounds(&scene.measure(built, reach, range)),
            scene.measure(known, reach, range),
        );
        let what = format!("{case} {reach:?} {range} {known:?}");
        let (lower, upper) = bounds(&read);
        assert!(
            lower <= reference.1 + 1e-4 && reference.0 <= upper + 1e-4,
            "{what}: {lower}..{upper} against {reference:?}"
        );
        let slack = 0.4 + 200.0 * known.chords;
        // A tessellated door is not surely joined to its rooms.
        let through = known.chords > 0.0 && reach != EffectReach::Grown;
        assert!(
            (through || reference.0 - lower <= slack) && upper - reference.1 <= slack,
            "{what}: {lower}..{upper} against {reference:?}"
        );
        let footprint = read.footprint();
        assert!(
            footprint.lower_square_metres() <= 20.0 + 1e-4
                && 20.0 <= footprint.upper_square_metres() + 1e-4,
            "{what}"
        );
        loose += u32::from(!footprint.evidence().exact);
    }
    assert!(loose > 8, "{loose}");
}

/// A room surely reached whole is covered whole, not but for what its area
/// is known within; one a source misses a corner of is not.
#[test]
fn a_rounded_room_reached_whole_has_a_share_of_one() {
    let scene = Scene {
        near: [2.5, 2.0],
        far: [7.0, 2.0],
        screen: 3.0,
    };
    let mut state = 1;
    for case in 0..60 {
        let known = known(case, &mut state);
        let whole = scene.measure(known, EffectReach::Grown, 3.4);
        let part = scene.measure(known, EffectReach::Grown, 2.9);
        if whole.footprint().evidence().exact {
            assert_eq!(whole.least_share(), None);
            assert_eq!(
                whole.covered().lower_square_metres(),
                whole.footprint().lower_square_metres()
            );
            continue;
        }
        assert_eq!(
            whole.least_share(),
            Some(1.0),
            "{case} {known:?}: {whole:?}"
        );
        assert!(part.least_share().unwrap() < 0.999, "{case} {known:?}");
    }
}
