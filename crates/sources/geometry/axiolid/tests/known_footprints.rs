//! Recesses, sections and corridor ends of footprints known within a
//! deviation: corners rounded apart, tessellations, bodies far out (#541).

mod invented;

use axioval_axiolid::{AxiolidGeometry, AxiolidPlanSpanService};
use axioval_engine::{CorridorEndRequest, EndWall, PlanLength, PlanSpanService};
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

/// How the bodies of a case are known.
#[derive(Clone, Copy, Debug)]
struct Known {
    placed: Placed,
    /// The declared deviation of a tessellation, zero for a planar body.
    chords: f64,
}

/// One of the ways bodies are known, by `case`.
fn known(case: u64, state: &mut u64) -> Known {
    let (sin, cos) = [28.0, 30.0, 0.0, 180.0 * random(state)][usize::try_from(case % 4).unwrap()]
        .to_radians()
        .sin_cos();
    let (at, noise, chords) = [
        ([0.0; 3], 5e-9, 0.0),
        ([37.0, -12.0, 3.1], 5e-8, 0.0),
        (FAR, 5e-9, 0.0),
        ([37.0, -12.0, 3.1], 5e-4, 1e-3),
        ([0.0; 3], 0.0, 0.0),
    ][usize::try_from(case / 4 % 5).unwrap()];
    Known {
        placed: Placed {
            turn: (cos, sin),
            at,
            noise,
            seed: case,
        },
        chords,
    }
}

fn with(geometry: AxiolidGeometry, name: &str, plan: &[[f64; 2]], known: Known) -> AxiolidGeometry {
    let mesh = known
        .placed
        .place(prism(plan.to_vec(), [0.0, 2.5], known.placed.seed % 3 == 0));
    if known.chords > 0.0 {
        geometry.with_tessellated_mesh(id(name), mesh, known.chords)
    } else if known.placed.at == FAR {
        geometry.with_tessellated_mesh(id(name), mesh, FAR_ROUNDING)
    } else {
        geometry.with_mesh(id(name), mesh)
    }
}

/// How far a value read as written may lie off the one built.
fn off(known: Known) -> f64 {
    4.0 * known.placed.noise + 1e-6
}

/// `value` lies in the length, which no more than `within` spans.
fn holds(length: &PlanLength, value: f64, within: f64, slack: f64, what: &str) {
    let slack = if length.is_exact() { slack } else { 1e-9 };
    let (lower, upper) = (length.lower_metres(), length.upper_metres());
    assert!(
        lower - slack <= value && value <= upper + slack && upper - lower <= within,
        "{what}: {value} in {lower}..{upper}"
    );
}

/// How wide an interval may come out: a few times what the body is known by.
fn spread(known: Known) -> f64 {
    250.0 * known.chords + 1e-3
}

/// A wall 0.4 m deep and 6 m long with two niches in its face, the pier
/// between them `short` of the face.
fn niches(width: f64, depth: f64, short: f64) -> Vec<[f64; 2]> {
    let face = 0.4;
    vec![
        [0.0, 0.0],
        [6.0, 0.0],
        [6.0, face],
        [3.0 + width, face],
        [3.0 + width, face - depth],
        [3.0, face - depth],
        [3.0, face - short],
        [2.0, face - short],
        [2.0, face - depth],
        [1.0, face - depth],
        [1.0, face],
        [0.0, face],
    ]
}

#[test]
fn recesses_hold_those_built_however_the_corners_are_known() {
    let mut inexact = 0;
    for case in 0..600_u64 {
        let mut state = case.wrapping_mul(0x2545_f491_4f6c_dd1d);
        let mut known = known(case, &mut state);
        if known.chords > 0.0 {
            // The corners of a tessellation lie on the surface.
            known.placed.noise = 0.0;
        }
        let within =
            |state: &mut u64, low: f64, high: f64| low + (high - low) * 0.5 * (1.0 + random(state));
        let (width, depth) = (within(&mut state, 0.3, 2.5), within(&mut state, 0.02, 0.3));
        // The pier ends at the face, or clearly behind it.
        let short = if case % 3 == 0 { 0.3 * depth } else { 0.0 };
        let geometry = with(
            AxiolidGeometry::new(),
            "w",
            &niches(width, depth, short),
            known,
        );
        let found = AxiolidPlanSpanService::new(geometry, source())
            .measure_recesses(&id("w"))
            .unwrap_or_else(|error| panic!("{case} {known:?}: {error}"));
        let mut built = if short > 0.0 {
            vec![(2.0 + width, depth)]
        } else {
            vec![(1.0, depth), (width, depth)]
        };
        built.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut read: Vec<_> = found.recesses().iter().collect();
        read.sort_by(|a, b| {
            a.width()
                .lower_metres()
                .total_cmp(&b.width().lower_metres())
        });
        assert_eq!(read.len(), built.len(), "{case} {known:?}: {found:?}");
        for (recess, (width, depth)) in read.iter().zip(built) {
            let what = format!("{case} {known:?}");
            holds(recess.width(), width, spread(known), off(known), &what);
            holds(recess.depth(), depth, spread(known), off(known), &what);
        }
        inexact += u32::from(!found.evidence().exact);
    }
    assert!(inexact > 200, "{inexact}");
}

/// A pier a little nearer to the face than a tessellation is known by may
/// part two recesses or not, and a pocket that shallow may be none.
#[test]
fn recesses_the_deviation_leaves_open_refuse_with_their_place() {
    let known = Known {
        placed: AS_WRITTEN,
        chords: 1e-3,
    };
    let read = |plan: &[[f64; 2]]| {
        let geometry = with(AxiolidGeometry::new(), "w", plan, known);
        AxiolidPlanSpanService::new(geometry, source()).measure_recesses(&id("w"))
    };
    let refused = read(&niches(1.0, 0.2, 2e-3)).unwrap_err().to_string();
    assert!(refused.contains("one recess or several"), "{refused}");
    // Pockets that shallow may be none: their depth starts at zero.
    let shallow = read(&niches(1.0, 3e-3, 0.0)).unwrap();
    assert_eq!(shallow.recesses().len(), 2);
    for recess in shallow.recesses() {
        let depth = recess.depth();
        assert!(depth.lower_metres() == 0.0 && depth.upper_metres() >= 3e-3);
    }
    assert_eq!(read(&niches(1.0, 0.2, 5e-3)).unwrap().recesses().len(), 1);
    assert_eq!(read(&niches(1.0, 0.2, 0.0)).unwrap().recesses().len(), 2);
}

#[test]
fn sections_hold_those_built_however_the_corners_are_known() {
    let (mut inexact, mut open) = (0, 0);
    for case in 0..600_u64 {
        let mut state = case.wrapping_mul(0x2545_f491_4f6c_dd1d);
        let known = known(case, &mut state);
        let mut within =
            |low: f64, high: f64| low + (high - low) * 0.5 * (1.0 + random(&mut state));
        let (length, width) = (within(2.0, 6.0), within(1.0, 1.8));
        // Overlapping, touching along a face, or apart.
        let kind = case / 20 % 4;
        let (x, y) = match kind {
            0 | 1 => (within(0.0, 0.5) * length, within(-0.4, 0.4) * width),
            2 => (length, 0.0),
            _ => (length + 0.1, 0.0),
        };
        let geometry = with(
            AxiolidGeometry::new(),
            "a",
            &rectangle([0.0, length], [0.0, width]),
            known,
        );
        let geometry = with(
            geometry,
            "b",
            &rectangle([x, x + length], [y, y + width]),
            known,
        );
        let read =
            AxiolidPlanSpanService::new(geometry, source()).measure_section(&[id("a"), id("b")]);
        let sides = [length - x, width - y.abs()];
        let (short, long) = (sides[0].min(sides[1]), sides[0].max(sides[1]));
        let what = format!("{case} {known:?} {length} {width} {x} {y}");
        let section = match read {
            Ok(section) => section,
            Err(error) => {
                // Chords leave the edge two touching bodies share open, and
                // the orientation of a section nearly square.
                assert!(
                    known.chords > 0.0 && (kind == 2 || long - short < 0.2),
                    "{what}: {error}"
                );
                open += 1;
                continue;
            }
        };
        if kind >= 2 {
            assert!(
                section.area_upper() < 1e-5 || known.chords > 0.0,
                "{what}: {section:?}"
            );
            continue;
        }
        let exact = section.evidence().exact;
        let slack = if exact { 20.0 * off(known) } else { 0.0 };
        assert!(
            section.area_lower() - slack <= short * long
                && short * long <= section.area_upper() + slack
                && section.area_upper() - section.area_lower() <= 30.0 * spread(known),
            "{what}: {section:?}"
        );
        holds(
            section.width().unwrap(),
            short,
            spread(known),
            off(known),
            &what,
        );
        holds(
            section.length().unwrap(),
            long,
            spread(known),
            off(known),
            &what,
        );
        inexact += u32::from(!exact);
    }
    assert!(inexact > 100 && open < 60, "{inexact} {open}");
}

#[test]
fn corridor_ends_are_the_walls_built_however_the_corners_are_known() {
    let mut decided = 0;
    for case in 0..40_u64 {
        let mut state = case.wrapping_mul(0x2545_f491_4f6c_dd1d);
        let known = known(case, &mut state);
        let mut within =
            |low: f64, high: f64| low + (high - low) * 0.5 * (1.0 + random(&mut state));
        let (length, width) = (within(8.0, 14.0), within(1.4, 2.4));
        let (from, to, gap) = (within(0.1, 0.4) * width, within(0.6, 0.9) * width, 0.05);
        let geometry = with(
            AxiolidGeometry::new(),
            "hall",
            &rectangle([0.0, length], [0.0, width]),
            known,
        );
        let geometry = with(
            geometry,
            "window",
            &rectangle([length + gap, length + gap + 0.1], [from, to]),
            known,
        );
        let ends = AxiolidPlanSpanService::new(geometry, source())
            .measure_corridor_ends(
                &CorridorEndRequest::try_new(id("hall"), [id("window")]).unwrap(),
            )
            .unwrap_or_else(|error| panic!("{case} {known:?}: {error}"));
        assert_eq!(ends.ends().len(), 2, "{case} {known:?}: {ends:?}");
        let mut facing = 0;
        for end in ends.ends() {
            let EndWall::Decided {
                start,
                end: last,
                contacts,
            } = end.wall()
            else {
                panic!("{case} {known:?}: {end:?}");
            };
            let what = format!("{case} {known:?}");
            let long = (last[0] - start[0]).hypot(last[1] - start[1]);
            assert!((long - width).abs() <= 1e-5 + 4.0 * known.chords, "{what}");
            let contact = &contacts[0];
            if contact.gap().lower_metres() < 1.0 {
                holds(contact.gap(), gap, spread(known), off(known), &what);
                holds(
                    contact.facing(),
                    to - from,
                    spread(known),
                    off(known),
                    &what,
                );
                facing += 1;
            }
            decided += 1;
        }
        assert_eq!(facing, 1);
    }
    assert_eq!(decided, 80);
}
