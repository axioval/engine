//! A space's floor area by the clear height above it (#590): areas computed
//! by hand, and sweeps against a height computed from the solids themselves.
#![allow(
    missing_docs,
    clippy::cast_precision_loss,
    clippy::many_single_char_names,
    clippy::similar_names
)]

use axiolid_core::Point3;
use axiolid_mesh::TriMesh;
use axioval_axiolid::{AxiolidGeometry, AxiolidSpaceService};
use axioval_engine::{HeightBand, SpaceError, SpaceService};
use axioval_ir::{ObjectId, SourceId};

type P3 = [f64; 3];

fn source() -> SourceId {
    SourceId::new("cad", "model").unwrap()
}

fn id(local: &str) -> ObjectId {
    ObjectId::new(source(), local).unwrap()
}

/// A convex solid: a profile in y and z drawn out along x.
#[derive(Clone, Debug)]
struct Prism {
    profile: Vec<[f64; 2]>,
    from: f64,
    to: f64,
}

/// A prism along x over a profile in y and z, counter-clockwise seen from +x.
fn along_x(profile: &[[f64; 2]], from: f64, to: f64) -> Prism {
    Prism {
        profile: profile.to_vec(),
        from,
        to,
    }
}

fn cuboid(min: P3, max: P3) -> Prism {
    along_x(
        &[
            [min[1], min[2]],
            [max[1], min[2]],
            [max[1], max[2]],
            [min[1], max[2]],
        ],
        min[0],
        max[0],
    )
}

impl Prism {
    fn soup(&self) -> Vec<[P3; 3]> {
        let n = self.profile.len();
        let at = |x: f64, k: usize| [x, self.profile[k % n][0], self.profile[k % n][1]];
        let mut soup = Vec::new();
        for k in 1..n - 1 {
            soup.push([at(self.to, 0), at(self.to, k), at(self.to, k + 1)]);
            soup.push([at(self.from, 0), at(self.from, k + 1), at(self.from, k)]);
        }
        for k in 0..n {
            let (a, b) = (at(self.from, k), at(self.from, k + 1));
            let (c, d) = (at(self.to, k + 1), at(self.to, k));
            soup.push([a, b, c]);
            soup.push([a, c, d]);
        }
        soup
    }

    /// The heights the solid takes over a plan point, straight from its
    /// profile: no face, no mesh.
    fn stretch(&self, [x, y]: [f64; 2]) -> Option<(f64, f64)> {
        if x <= self.from || x >= self.to {
            return None;
        }
        let n = self.profile.len();
        let crossings: Vec<f64> = (0..n)
            .filter_map(|k| {
                let ([y0, z0], [y1, z1]) = (self.profile[k], self.profile[(k + 1) % n]);
                ((y0 < y) != (y1 < y)).then(|| z0 + (y - y0) / (y1 - y0) * (z1 - z0))
            })
            .collect();
        let low = crossings.iter().copied().fold(f64::INFINITY, f64::min);
        let high = crossings.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        (crossings.len() >= 2).then_some((low, high))
    }
}

/// How a body is placed: turned by a rational rotation, then moved.
#[derive(Clone, Copy, Debug)]
struct Placed {
    turn: [f64; 2],
    by: P3,
}

const HERE: Placed = Placed {
    turn: [1.0, 0.0],
    by: [0.0; 3],
};

const PLACES: &[Placed] = &[
    HERE,
    Placed {
        turn: [0.6, 0.8],
        by: [3.0, -7.0, 2.5],
    },
    Placed {
        turn: [0.866_025_403_784_438_6, 0.5],
        by: [4_500.0, -12_000.0, 310.0],
    },
    Placed {
        turn: [-0.8, 0.6],
        by: [350_000.0, 5_600_000.0, 480.0],
    },
];

fn mesh(soup: &[[P3; 3]], placed: Placed) -> TriMesh {
    // Corners at one place are one vertex, so the body closes.
    let (mut points, mut indices): (Vec<Point3>, Vec<u32>) = (Vec::new(), Vec::new());
    let mut known = std::collections::BTreeMap::new();
    for corner in soup.iter().flatten() {
        let [x, y, z] = *corner;
        let [c, s] = placed.turn;
        let index = *known.entry(corner.map(f64::to_bits)).or_insert_with(|| {
            points.push(Point3::new(
                c * x - s * y + placed.by[0],
                s * x + c * y + placed.by[1],
                z + placed.by[2],
            ));
            u32::try_from(points.len() - 1).unwrap()
        });
        indices.push(index);
    }
    TriMesh::new(points, indices)
}

fn area_of(
    body: TriMesh,
    deviation: f64,
    from: Option<f64>,
    to: Option<f64>,
) -> Result<(f64, f64), SpaceError> {
    let geometry = if deviation > 0.0 {
        AxiolidGeometry::new().with_tessellated_mesh(id("room"), body, deviation)
    } else {
        AxiolidGeometry::new().with_mesh(id("room"), body)
    };
    AxiolidSpaceService::new(geometry, source())
        .with_space(id("room"))
        .measure_floor_area_by_height(&id("room"), &HeightBand::try_new(from, to).unwrap())
        .map(|area| area.bounds_square_metres())
}

fn soup(solids: &[Prism]) -> Vec<[P3; 3]> {
    solids.iter().flat_map(Prism::soup).collect()
}

/// The areas below 1 m, from 1 m to 2 m, from 2 m up, and in all.
fn assert_areas(name: &str, solids: &[Prism], [low, half, full]: [f64; 3]) {
    for (k, placed) in PLACES.iter().enumerate() {
        // Coordinates of millions of metres are rounded to a nanometre.
        let slack = if k == 3 { 1e-3 } else { 1e-5 };
        for ((from, to), expected) in [
            ((None, Some(1.0)), low),
            ((Some(1.0), Some(2.0)), half),
            ((Some(2.0), None), full),
            ((None, None), low + half + full),
        ] {
            let (lower, upper) = area_of(mesh(&soup(solids), *placed), 0.0, from, to)
                .unwrap_or_else(|error| panic!("{name} {placed:?}: {error}"));
            assert!(
                lower <= expected + 1e-9 && expected - 1e-9 <= upper && upper - lower <= slack,
                "{name} {placed:?} {from:?}..{to:?}: {lower}..{upper}, not {expected}"
            );
        }
    }
}

/// An attic 10 m long and 8 m wide under a gable roof of 3 m.
fn attic() -> Prism {
    along_x(&[[0.0, 0.0], [8.0, 0.0], [4.0, 3.0]], 0.0, 10.0)
}

#[test]
fn a_box_has_one_height() {
    assert_areas(
        "box",
        &[cuboid([0.0; 3], [4.0, 5.0, 2.5])],
        [0.0, 0.0, 20.0],
    );
    // A level ceiling at a limit is at it, wherever the body stands.
    assert_areas(
        "2 m",
        &[cuboid([0.0; 3], [4.0, 5.0, 2.0])],
        [0.0, 0.0, 20.0],
    );
    assert_areas(
        "1 m",
        &[cuboid([0.0, 0.0, 0.3], [4.0, 5.0, 1.3])],
        [0.0, 20.0, 0.0],
    );
}

#[test]
fn a_gable_attic_is_divided_where_its_roof_passes_the_limits() {
    // 0.75 m higher per metre: 1 m is reached 4/3 m in, 2 m at 8/3 m.
    let strip = 2.0 * 10.0 * 4.0 / 3.0;
    assert_areas("gable", &[attic()], [strip, strip, 80.0 - 2.0 * strip]);
    // Walls of 1 m under the eaves: nothing lies below 1 m.
    let walls = along_x(
        &[[0.0, 0.0], [8.0, 0.0], [8.0, 1.0], [4.0, 3.0], [0.0, 1.0]],
        0.0,
        10.0,
    );
    assert_areas("walls", &[walls], [0.0, 40.0, 40.0]);
}

/// A hipped roof over 10 m by 8 m, rising 45 degrees on all four sides.
fn hipped() -> Vec<[P3; 3]> {
    let (a, b, c, d) = (
        [0.0, 0.0, 0.0],
        [10.0, 0.0, 0.0],
        [10.0, 8.0, 0.0],
        [0.0, 8.0, 0.0],
    );
    let (e, f) = ([4.0, 4.0, 4.0], [6.0, 4.0, 4.0]);
    vec![
        [a, c, b],
        [a, d, c],
        [a, b, f],
        [a, f, e],
        [b, c, f],
        [c, d, e],
        [c, e, f],
        [d, a, e],
    ]
}

#[test]
fn a_hipped_attic_is_divided_on_all_sides() {
    for placed in PLACES {
        for ((from, to), expected) in [
            ((None, Some(1.0)), 80.0 - 48.0),
            ((Some(1.0), Some(2.0)), 48.0 - 24.0),
            ((Some(2.0), None), 24.0),
        ] {
            let (lower, upper) = area_of(mesh(&hipped(), *placed), 0.0, from, to).unwrap();
            assert!(
                lower <= expected + 1e-9 && expected - 1e-9 <= upper && upper - lower < 1e-3,
                "{placed:?} {from:?}..{to:?}: {lower}..{upper}, not {expected}"
            );
        }
    }
}

#[test]
fn a_dormer_raises_the_floor_beneath_it() {
    // 2 m wide and 2.3 m high, over the 8/3 m where the roof is below 2 m.
    let strip = 2.0 * 10.0 * 4.0 / 3.0;
    let under = 2.0 * 4.0 / 3.0;
    assert_areas(
        "dormer",
        &[attic(), cuboid([3.0, 0.0, 0.0], [5.0, 3.0, 2.3])],
        [
            strip - under,
            strip - under,
            80.0 - 2.0 * strip + 2.0 * under,
        ],
    );
}

#[test]
fn what_lies_above_a_dropped_ceiling_does_not_count() {
    // 1.8 m under a ceiling over a third of the room, with the void above it.
    let room = [
        cuboid([0.0; 3], [4.0, 3.0, 2.6]),
        cuboid([4.0, 0.0, 0.0], [6.0, 3.0, 1.8]),
        cuboid([4.0, 0.0, 1.85], [6.0, 3.0, 2.6]),
    ];
    assert_areas("dropped", &room, [0.0, 6.0, 12.0]);
    // Two parts stacked face on face are one height.
    let stacked = [
        cuboid([0.0; 3], [4.0, 3.0, 1.2]),
        cuboid([0.0, 0.0, 1.2], [4.0, 3.0, 2.4]),
    ];
    assert_areas("stacked", &stacked, [0.0, 0.0, 12.0]);
    // A raised floor is measured from where it is.
    let steps = [
        cuboid([0.0; 3], [2.0, 3.0, 2.5]),
        cuboid([2.0, 0.0, 0.7], [4.0, 3.0, 2.5]),
    ];
    assert_areas("levels", &steps, [0.0, 6.0, 6.0]);
}

#[test]
fn a_body_without_an_inside_is_refused() {
    let mut open = soup(&[attic()]);
    open.pop();
    let why = area_of(mesh(&open, HERE), 0.0, None, Some(1.0)).unwrap_err();
    assert!(why.to_string().contains("not closed"), "{why}");
    // One part wound against the other.
    let mut against = soup(&[cuboid([0.0; 3], [4.0, 3.0, 2.0])]);
    against.extend(
        soup(&[cuboid([6.0, 0.0, 0.0], [8.0, 3.0, 2.0])])
            .into_iter()
            .map(|[a, b, c]| [a, c, b]),
    );
    let why = area_of(mesh(&against, HERE), 0.0, None, Some(1.0)).unwrap_err();
    assert!(why.to_string().contains("wound against"), "{why}");
    // A whole body wound inside out is still that body.
    let turned: Vec<_> = soup(&[attic()])
        .into_iter()
        .map(|[a, b, c]| [a, c, b])
        .collect();
    assert_eq!(
        area_of(mesh(&turned, HERE), 0.0, Some(2.0), None).unwrap(),
        area_of(mesh(&soup(&[attic()]), HERE), 0.0, Some(2.0), None).unwrap()
    );
}

/// `xorshift`, so every run sweeps the same bodies.
struct Random(u64);

impl Random {
    fn within(&mut self, low: f64, high: f64) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        low + (high - low) * ((self.0 >> 11) as f64 / (1_u64 << 53) as f64)
    }
}

fn random_solids(random: &mut Random) -> Vec<Prism> {
    let count = random.within(1.0, 3.99);
    let mut solids = Vec::new();
    while (solids.len() as f64) < count.floor() {
        let (x, y, z) = (
            random.within(0.0, 5.0),
            random.within(0.0, 4.0),
            random.within(0.0, 2.0),
        );
        let (long, wide) = (random.within(1.0, 5.0), random.within(1.0, 5.0));
        let (low, high) = (random.within(0.1, 1.5), random.within(1.6, 3.5));
        solids.push(match solids.len() % 3 {
            0 => along_x(
                &[
                    [y, z],
                    [y + wide, z],
                    [y + wide, z + low],
                    [y + wide * 0.4, z + high],
                    [y, z + low],
                ],
                x,
                x + long,
            ),
            1 => cuboid([x, y, z], [x + long, y + wide, z + high]),
            // An inclined floor.
            _ => along_x(
                &[
                    [y, z],
                    [y + wide, z + 0.4],
                    [y + wide, z + high],
                    [y, z + low],
                ],
                x,
                x + long,
            ),
        });
    }
    solids
}

/// The height over a plan point: the lowest stretch of the solids together.
fn height(solids: &[Prism], at: [f64; 2]) -> Option<f64> {
    let mut stretches: Vec<(f64, f64)> = solids.iter().filter_map(|s| s.stretch(at)).collect();
    stretches.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (floor, mut top) = *stretches.first()?;
    for (low, high) in stretches {
        if low <= top {
            top = top.max(high);
        }
    }
    Some(top - floor)
}

type Band = (Option<f64>, Option<f64>);

/// The area of each band, from the heights at the points of a grid.
fn sampled(solids: &[Prism], bands: [Band; 4], grid: u32) -> [f64; 4] {
    let side = 10.5 / f64::from(grid);
    let mut counted = [0_u32; 4];
    for i in 0..grid {
        for j in 0..grid {
            let at = [(f64::from(i) + 0.5) * side, (f64::from(j) + 0.5) * side];
            let Some(height) = height(solids, at) else {
                continue;
            };
            for (count, (from, to)) in counted.iter_mut().zip(bands) {
                if from.is_none_or(|from| height >= from) && to.is_none_or(|to| height < to) {
                    *count += 1;
                }
            }
        }
    }
    counted.map(|count| f64::from(count) * side * side)
}

fn cases(least: u32) -> u32 {
    std::env::var("AXIOVAL_SWEEP").map_or(least, |cases| cases.parse().unwrap())
}

/// Bodies of overlapping solids, turned and far away: the certain and the
/// possible area agree to rounding, and with the share of a grid of points
/// whose height, computed from the solids alone, lies in the band.
#[test]
fn areas_agree_with_heights_computed_point_by_point() {
    const GRID: u32 = 200;
    let mut random = Random(0x5eed_0590);
    for case in 0..cases(16) {
        let solids = random_solids(&mut random);
        let placed = PLACES[case as usize % PLACES.len()];
        let body = mesh(&soup(&solids), placed);
        let limits = [random.within(0.3, 1.5), random.within(1.6, 2.5)];
        let bands = [
            (None, Some(limits[0])),
            (Some(limits[0]), Some(limits[1])),
            (Some(limits[1]), None),
            (None, None),
        ];
        let coarse = sampled(&solids, bands, GRID);
        let mut sums = (0.0, 0.0);
        for (k, (from, to)) in bands.into_iter().enumerate() {
            let (lower, upper) = area_of(body.clone(), 0.0, from, to)
                .unwrap_or_else(|error| panic!("{case} {solids:?}: {error}"));
            // Far away the strips the rounding leaves open are wider.
            assert!(upper - lower < 2e-3, "{case}: {lower}..{upper} {placed:?}");
            // A boundary misjudges the points of the cells it passes, about
            // half to either side: less the finer the grid.
            let off = |areas: [f64; 4]| (areas[k] - f64::midpoint(lower, upper)).abs();
            assert!(
                off(coarse) < 0.2 || off(sampled(&solids, bands, 6 * GRID)) < 0.08,
                "{case} {from:?}..{to:?}: {lower}..{upper}, sampled {}: {solids:?}",
                coarse[k]
            );
            if k < 3 {
                sums = (sums.0 + lower, sums.1 + upper);
            } else {
                // The bands share out the whole floor.
                assert!(
                    sums.0 <= upper && lower <= sums.1,
                    "{case}: {sums:?} against {lower}..{upper}"
                );
            }
        }
    }
}

/// Bodies whose corners lie anywhere within the deviation of the mesh
/// measured: their own areas lie within the bounds, which stay about as wide
/// as the deviation makes them.
#[test]
fn the_bounds_of_a_tessellation_hold_every_body_it_stands_for() {
    let mut random = Random(0x0590_5eed);
    for case in 0..cases(60) {
        let solids = random_solids(&mut random);
        let faces = soup(&solids);
        let deviation = [0.001, 0.005, 0.02][case as usize % 3];
        // One move per corner, so the faces still meet.
        let mut moves = std::collections::BTreeMap::new();
        let moved: Vec<[P3; 3]> = faces
            .iter()
            .map(|face| {
                face.map(|corner| {
                    let by = *moves.entry(corner.map(f64::to_bits)).or_insert_with(|| {
                        // Within the deviation along the diagonal too.
                        let most = 0.57 * deviation;
                        [0; 3].map(|_| random.within(-most, most))
                    });
                    [0, 1, 2].map(|axis| corner[axis] + by[axis])
                })
            })
            .collect();
        let placed = PLACES[case as usize % 3];
        let limits = [random.within(0.3, 1.5), random.within(1.6, 2.5)];
        for (from, to) in [
            (None, Some(limits[0])),
            (Some(limits[0]), Some(limits[1])),
            (Some(limits[1]), None),
            (None, None),
        ] {
            let bounds = area_of(mesh(&faces, placed), deviation, from, to)
                .unwrap_or_else(|error| panic!("{case} {solids:?}: {error}"));
            let own = area_of(mesh(&moved, placed), 0.0, from, to)
                .unwrap_or_else(|error| panic!("{case} moved {solids:?}: {error}"));
            assert!(
                bounds.0 <= own.1 && own.0 <= bounds.1,
                "{case} {deviation} {from:?}..{to:?}: {own:?} outside {bounds:?}: {solids:?}"
            );
            // Of one body: where several overlap, a face steeper than 45
            // degrees inside the others may end the height there.
            assert!(
                solids.len() > 1 || bounds.1 - bounds.0 < 400.0 * deviation,
                "{case} {deviation}: {bounds:?} is loose: {solids:?}"
            );
        }
    }
}
