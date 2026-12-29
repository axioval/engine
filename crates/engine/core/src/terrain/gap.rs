//! How far a body's upper or lower side lies above the ground at every place
//! of its plan ([`TerrainGap`], #637).
//!
//! The side is what one sees of the body straight from above or from below:
//! each triangle less what the others hide. What is left is taken against the
//! ground's triangles, exactly in plan, and since both are plane there the
//! distance between them is least and greatest at a corner of what they share.
//! Nothing is sampled.

use super::{TerrainError, TerrainKind};
use crate::terrain::tin::{Grid, ROUNDING, TerrainSurface, cross, cuts_of, plane_weights};

/// Pieces with less plan area than this, in square metres, are none: what
/// rounding leaves along the edges of triangles that share one.
pub(super) const NO_AREA: f64 = 1.0e-10;

/// How far inside a body's outline its side is read along it, in metres: on
/// the outline itself rounding decides whether the body is there.
const INSIDE: f64 = 1.0e-5;

/// Heights closer than this are one where two faces meet, in metres.
const TOUCHING: f64 = 1.0e-7;

/// Which side of a body.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BodySide {
    Top,
    Bottom,
}

/// A body, by its triangles in the terrain's coordinates, held against one
/// surface.
#[derive(Clone, Debug, PartialEq)]
pub struct TerrainGapRequest {
    pub kind: TerrainKind,
    pub side: BodySide,
    pub triangles: Vec<[[f64; 3]; 3]>,
    /// The outline of the body's plan, the body on its left, where only what
    /// lies along it counts; all of its plan where it is empty.
    pub outline: Vec<Vec<[f64; 2]>>,
    /// How far the true body may lie from the triangles, in metres.
    pub deviation: f64,
}

impl TerrainGapRequest {
    pub(super) fn sound(&self) -> Result<(), TerrainError> {
        let finite = self
            .triangles
            .iter()
            .flatten()
            .flatten()
            .chain(self.outline.iter().flatten().flatten())
            .all(|value| value.is_finite());
        if self.triangles.is_empty()
            || !finite
            || !self.deviation.is_finite()
            || self.deviation < 0.0
        {
            return Err(TerrainError::InvalidMeasurement);
        }
        Ok(())
    }
}

/// How far the side lies above the ground: negative below it. Lengths are
/// bounds, in metres.
#[derive(Clone, Debug, PartialEq)]
pub struct TerrainGap {
    pub kind: TerrainKind,
    pub least: (f64, f64),
    /// Where, in the terrain's coordinates.
    pub least_at: [f64; 2],
    pub greatest: (f64, f64),
    pub greatest_at: [f64; 2],
    /// How much of the body's plan, or how long a part of its outline, lies
    /// over the ground, and how much beyond where the ground ends.
    pub covered: f64,
    pub beyond: f64,
    pub accuracy_metres: f64,
    pub exact: bool,
    pub locator: String,
}

type P2 = [f64; 2];

/// The least and the greatest seen so far, and where.
struct Extremes {
    least: (f64, P2),
    greatest: (f64, P2),
    /// How far rounding may move them, and the steepest ground met.
    slack: f64,
    steepest: f64,
}

impl Extremes {
    fn meet(&mut self, value: f64, at: P2, slack: f64) {
        if value < self.least.0 {
            self.least = (value, at);
        }
        if value > self.greatest.0 {
            self.greatest = (value, at);
        }
        self.slack = self.slack.max(slack);
    }
}

pub(super) fn area(piece: &[P2]) -> f64 {
    let Some(&first) = piece.first() else {
        return 0.0;
    };
    let off = |p: P2| [p[0] - first[0], p[1] - first[1]];
    piece
        .windows(2)
        .map(|pair| cross(off(pair[0]), off(pair[1])))
        .sum::<f64>()
        / 2.0
}

/// The part of the convex `piece` on the left of the line through `a` and `b`,
/// and the part on its right.
fn divided(piece: &[P2], a: P2, b: P2) -> [Vec<P2>; 2] {
    let along = [b[0] - a[0], b[1] - a[1]];
    let length = along[0].hypot(along[1]);
    let side = |p: P2| cross(along, [p[0] - a[0], p[1] - a[1]]) / length;
    let mut parts = [Vec::new(), Vec::new()];
    for (index, &p) in piece.iter().enumerate() {
        let q = piece[(index + 1) % piece.len()];
        let (from, to) = (side(p), side(q));
        if from >= 0.0 {
            parts[0].push(p);
        }
        if from <= 0.0 {
            parts[1].push(p);
        }
        if (from > 0.0 && to < 0.0) || (from < 0.0 && to > 0.0) {
            let share = from / (from - to);
            let met = [
                (q[0] - p[0]).mul_add(share, p[0]),
                (q[1] - p[1]).mul_add(share, p[1]),
            ];
            parts[0].push(met);
            parts[1].push(met);
        }
    }
    parts
}

/// What `piece` shares with the counter-clockwise `triangle`, and, in
/// `outside`, the convex pieces of what it does not.
pub(super) fn shared(
    piece: &[P2],
    triangle: [P2; 3],
    mut outside: Option<&mut Vec<Vec<P2>>>,
) -> Vec<P2> {
    let mut left = piece.to_vec();
    for edge in 0..3 {
        let [inside, beyond] = divided(&left, triangle[edge], triangle[(edge + 1) % 3]);
        if let Some(outside) = outside.as_deref_mut()
            && area(&beyond) > NO_AREA
        {
            outside.push(beyond);
        }
        left = inside;
        if left.len() < 3 {
            return Vec::new();
        }
    }
    left
}

/// The body about the surface's centre: its triangles counter-clockwise in
/// plan, those upright left out.
struct Body {
    points: Vec<[f64; 3]>,
    triangles: Vec<[u32; 3]>,
    grid: Grid,
}

impl Body {
    fn new(triangles: &[[[f64; 3]; 3]], centre: P2) -> Option<Self> {
        let (mut points, mut faces) = (Vec::new(), Vec::new());
        for triangle in triangles {
            let moved = triangle.map(|[x, y, z]| [x - centre[0], y - centre[1], z]);
            let whole = area(&moved.map(|[x, y, _]| [x, y]));
            if whole.abs() <= NO_AREA {
                continue;
            }
            let first = u32::try_from(points.len()).ok()?;
            points.extend(moved);
            faces.push(if whole > 0.0 {
                [first, first + 1, first + 2]
            } else {
                [first, first + 2, first + 1]
            });
        }
        (!faces.is_empty()).then(|| Self {
            grid: Grid::new(&points, &faces),
            points,
            triangles: faces,
        })
    }

    fn plan(&self, triangle: u32) -> [P2; 3] {
        self.triangles[triangle as usize].map(|corner| {
            let [x, y, _] = self.points[corner as usize];
            [x, y]
        })
    }

    fn height(&self, triangle: u32, at: P2) -> f64 {
        height(&self.points, self.triangles[triangle as usize], at)
    }

    /// What is seen of `triangle` from the `side`: what none of the others
    /// hides.
    fn seen(&self, triangle: u32, side: BodySide) -> Vec<Vec<P2>> {
        let plan = self.plan(triangle);
        let mut pieces = vec![plan.to_vec()];
        let (low, high) = bounds(&plan);
        for other in self.grid.within(low, high) {
            if other == triangle || pieces.is_empty() {
                continue;
            }
            let hiding = self.plan(other);
            let mut left = Vec::with_capacity(pieces.len());
            for piece in pieces {
                let mut outside = Vec::new();
                let under = shared(&piece, hiding, Some(&mut outside));
                if area(&under) <= NO_AREA {
                    left.push(piece);
                    continue;
                }
                let middle = middle(&under);
                let over = self.height(other, middle) - self.height(triangle, middle);
                let over = if side == BodySide::Top { over } else { -over };
                // Of two faces in one place the first is seen.
                if over > TOUCHING || (over.abs() <= TOUCHING && other < triangle) {
                    left.extend(outside);
                } else {
                    left.push(piece);
                }
            }
            pieces = left;
        }
        pieces
    }

    /// The height of the `side` at a place, `None` off the body.
    fn at(&self, at: P2, side: BodySide) -> Option<f64> {
        self.grid
            .at(at)
            .iter()
            .filter(|&&triangle| {
                plane_weights(&self.points, self.triangles[triangle as usize], at)
                    .iter()
                    .all(|weight| *weight >= -1.0e-9)
            })
            .map(|&triangle| self.height(triangle, at))
            .reduce(|a, b| match side {
                BodySide::Top => a.max(b),
                BodySide::Bottom => a.min(b),
            })
    }
}

fn height(points: &[[f64; 3]], triangle: [u32; 3], at: P2) -> f64 {
    let weights = plane_weights(points, triangle, at);
    let z = triangle.map(|corner| points[corner as usize][2]);
    weights[0].mul_add(z[0], weights[1].mul_add(z[1], weights[2] * z[2]))
}

pub(super) fn bounds(points: &[P2]) -> (P2, P2) {
    points.iter().fold(
        ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]),
        |(low, high), p| {
            (
                [low[0].min(p[0]), low[1].min(p[1])],
                [high[0].max(p[0]), high[1].max(p[1])],
            )
        },
    )
}

/// What is seen of a body from one side, as convex pieces of its plan about
/// `centre` that share no area.
pub(super) fn seen_of(triangles: &[[[f64; 3]; 3]], centre: P2, side: BodySide) -> Vec<Vec<P2>> {
    let Some(body) = Body::new(triangles, centre) else {
        return Vec::new();
    };
    #[allow(clippy::cast_possible_truncation)] // Numbered so when built.
    (0..body.triangles.len() as u32)
        .flat_map(|triangle| body.seen(triangle, side))
        .collect()
}

/// The middle of the corners of a convex piece.
pub(super) fn middle(piece: &[P2]) -> P2 {
    #[allow(clippy::cast_precision_loss)] // A few corners.
    let count = piece.len() as f64;
    let sum = piece
        .iter()
        .fold([0.0; 2], |sum, p| [sum[0] + p[0], sum[1] + p[1]]);
    [sum[0] / count, sum[1] / count]
}

impl TerrainSurface {
    /// How far a body's side lies above the surface.
    ///
    /// # Errors
    ///
    /// [`TerrainError::Outside`] where none of the body lies over it,
    /// [`TerrainError::Folded`] where it lies at two heights.
    pub(super) fn gap(&self, request: &TerrainGapRequest) -> Result<TerrainGap, TerrainError> {
        let centre = self.centre();
        let body = Body::new(&request.triangles, centre)
            .ok_or_else(|| TerrainError::Unavailable(message!("the body has no area in plan")))?;
        let mut found = Extremes {
            least: (f64::INFINITY, [0.0; 2]),
            greatest: (f64::NEG_INFINITY, [0.0; 2]),
            slack: 0.0,
            steepest: 0.0,
        };
        let (covered, beyond) = if request.outline.is_empty() {
            self.over_plan(&body, request.side, &mut found)?
        } else {
            self.along_outline(&body, request, &mut found)?
        };
        if covered <= 0.0 {
            let [x, y] = middle(&body.plan(0));
            return Err(self.outside([x + centre[0], y + centre[1]]));
        }
        // A point of the true body lies within the deviation of the triangles,
        // over ground as much higher or lower as that is steep.
        let slack = found.slack
            + request.deviation * (1.0 + found.steepest)
            + if request.outline.is_empty() {
                0.0
            } else {
                INSIDE * found.steepest
            };
        let margin = self.accuracy_metres() + slack;
        let widened = |value: f64| ((value - margin).next_down(), (value + margin).next_up());
        let placed = |at: P2| [at[0] + centre[0], at[1] + centre[1]];
        Ok(TerrainGap {
            kind: self.kind(),
            least: widened(found.least.0),
            least_at: placed(found.least.1),
            greatest: widened(found.greatest.0),
            greatest_at: placed(found.greatest.1),
            covered,
            beyond,
            accuracy_metres: self.accuracy_metres(),
            exact: self.accuracy_metres() == 0.0 && request.deviation == 0.0,
            locator: format!(
                "{};gap={}-triangles",
                self.locator(),
                request.triangles.len()
            ),
        })
    }

    /// Over all that is seen of the body: the plan area over the ground and
    /// beyond it.
    fn over_plan(
        &self,
        body: &Body,
        side: BodySide,
        found: &mut Extremes,
    ) -> Result<(f64, f64), TerrainError> {
        let (mut covered, mut whole) = (0.0, 0.0);
        for triangle in 0..body.triangles.len() {
            #[allow(clippy::cast_possible_truncation)] // Numbered so when built.
            let triangle = triangle as u32;
            for piece in body.seen(triangle, side) {
                whole += area(&piece);
                let (low, high) = bounds(&piece);
                for ground in self.near(low, high) {
                    let part = shared(&piece, self.plan(ground), None);
                    let held = area(&part);
                    if held <= NO_AREA {
                        continue;
                    }
                    covered += held;
                    // Refuses ground lying at two heights there.
                    self.one_height(middle(&part))?;
                    found.steepest = found.steepest.max(self.steepness(ground));
                    for at in part {
                        let (elevation, slack) = self.height_of(ground, at);
                        let own = body.height(triangle, at);
                        let slack = slack + ROUNDING * own.abs().max(1.0) * 64.0;
                        found.meet(own - elevation, at, slack);
                    }
                }
            }
        }
        let beyond = whole - covered;
        // What rounding leaves of a plan is no part beyond the ground.
        let some = beyond > 1.0e-6 * whole.max(1.0e-3);
        Ok((covered, if some { beyond } else { 0.0 }))
    }

    /// Along the body's outline: the length over the ground and beyond it.
    fn along_outline(
        &self,
        body: &Body,
        request: &TerrainGapRequest,
        found: &mut Extremes,
    ) -> Result<(f64, f64), TerrainError> {
        let centre = self.centre();
        let (mut covered, mut beyond) = (0.0, 0.0);
        for ring in &request.outline {
            for index in 0..ring.len() {
                let [a, b] = [ring[index], ring[(index + 1) % ring.len()]]
                    .map(|p| [p[0] - centre[0], p[1] - centre[1]]);
                let along = [b[0] - a[0], b[1] - a[1]];
                let length = along[0].hypot(along[1]);
                if length <= 3.0 * INSIDE {
                    continue;
                }
                let [x, y] = along.map(|part| part * INSIDE / length);
                let (a, b) = ([a[0] + x - y, a[1] + y + x], [b[0] - x - y, b[1] - y + x]);
                let mut stops: Vec<f64> = self
                    .cuts(a, b)
                    .into_iter()
                    .chain(cuts_of(&body.points, &body.triangles, &body.grid, a, b))
                    .flat_map(|(from, to)| [from, to])
                    .collect();
                stops.sort_by(f64::total_cmp);
                stops.dedup();
                let point = |t: f64| {
                    [
                        (b[0] - a[0]).mul_add(t, a[0]),
                        (b[1] - a[1]).mul_add(t, a[1]),
                    ]
                };
                for pair in stops.windows(2) {
                    let part = (pair[1] - pair[0]) * length;
                    let half = point(f64::midpoint(pair[0], pair[1]));
                    if part <= 1.0e-9 || body.at(half, request.side).is_none() {
                        continue;
                    }
                    let Some(ground) = self.holding(half)? else {
                        beyond += part;
                        continue;
                    };
                    covered += part;
                    found.steepest = found.steepest.max(self.steepness(ground));
                    // Both are plane between the two: read just inside them.
                    let inner = (pair[1] - pair[0]) * 1.0e-6;
                    for t in [pair[0] + inner, pair[1] - inner] {
                        let at = point(t);
                        let Some(own) = body.at(at, request.side) else {
                            continue;
                        };
                        let (elevation, slack) = self.height_of(ground, at);
                        found.meet(own - elevation, at, slack + 1.0e-6 * part);
                    }
                }
            }
        }
        Ok((covered, beyond))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::terrain::{TerrainFrame, TerrainServiceHandle, TinTerrain};
    use std::sync::Arc;

    /// Ground falling from 10 m at x = 0 to 9 m at x = 10, level beyond to
    /// x = 20, 10 m wide.
    fn ground(accuracy: f64) -> TerrainServiceHandle {
        let points = [
            [0.0, 0.0, 10.0],
            [10.0, 0.0, 9.0],
            [20.0, 0.0, 9.0],
            [0.0, 10.0, 10.0],
            [10.0, 10.0, 9.0],
            [20.0, 10.0, 9.0],
        ]
        .map(|[x, y, z]: [f64; 3]| [x + 5.0e5, y + 5.6e6, z]);
        let surface = TerrainSurface::try_new(
            TerrainKind::Finished,
            "ground",
            TerrainFrame::Model,
            None,
            accuracy,
            ("ground.xml", "ab"),
            &points,
            vec![[0, 1, 4], [0, 4, 3], [1, 2, 5], [1, 5, 4]],
        )
        .unwrap();
        TerrainServiceHandle::new(Arc::new(TinTerrain::try_new(vec![surface]).unwrap()))
    }

    /// A box whose upper and lower side fall by `fall` per metre of x.
    fn block(x: [f64; 2], y: [f64; 2], z: [f64; 2], fall: f64) -> Vec<[[f64; 3]; 3]> {
        let corner = |i: usize, j: usize, k: usize| {
            [x[i] + 5.0e5, y[j] + 5.6e6, z[k] - fall * (x[i] - x[0])]
        };
        let quad = |a, b, c, d| [[a, b, c], [a, c, d]];
        [
            quad(
                corner(0, 0, 0),
                corner(0, 1, 0),
                corner(1, 1, 0),
                corner(1, 0, 0),
            ),
            quad(
                corner(0, 0, 1),
                corner(1, 0, 1),
                corner(1, 1, 1),
                corner(0, 1, 1),
            ),
            quad(
                corner(0, 0, 0),
                corner(1, 0, 0),
                corner(1, 0, 1),
                corner(0, 0, 1),
            ),
            quad(
                corner(0, 1, 0),
                corner(0, 1, 1),
                corner(1, 1, 1),
                corner(1, 1, 0),
            ),
        ]
        .concat()
    }

    fn gap(
        terrain: &TerrainServiceHandle,
        triangles: Vec<[[f64; 3]; 3]>,
        side: BodySide,
        deviation: f64,
    ) -> Result<TerrainGap, TerrainError> {
        terrain.measure_gap(&TerrainGapRequest {
            kind: TerrainKind::Finished,
            side,
            triangles,
            outline: Vec::new(),
            deviation,
        })
    }

    #[track_caller]
    fn near(found: (f64, f64), value: f64, by: f64) {
        assert!(
            (found.0 - (value - by)).abs() < 1.0e-6 && (found.1 - (value + by)).abs() < 1.0e-6,
            "{found:?} is not {value} within {by}"
        );
    }

    #[test]
    fn a_pipe_is_covered_least_where_the_ground_falls_off() {
        // Level at 8 m, 0.5 m high, under ground from 9.8 m to 9 m.
        let pipe = block([2.0, 15.0], [4.0, 4.5], [7.5, 8.0], 0.0);
        let found = gap(&ground(0.0), pipe.clone(), BodySide::Top, 0.0).unwrap();
        near(found.least, -1.8, 0.0);
        near(found.greatest, -1.0, 0.0);
        assert!(found.exact && found.beyond == 0.0);
        assert!((found.covered - 6.5).abs() < 1.0e-6);
        assert!((found.least_at[0] - 5.0e5 - 2.0).abs() < 1.0e-6);
        assert!(found.greatest_at[0] - 5.0e5 >= 10.0 - 1.0e-6);
        near(
            gap(&ground(0.0), pipe.clone(), BodySide::Bottom, 0.0)
                .unwrap()
                .least,
            -2.3,
            0.0,
        );
        // Falling with the ground, its cover stays: 10 % over 8 m.
        let falling = block([2.0, 10.0], [4.0, 4.5], [7.5, 8.0], 0.1);
        let found = gap(&ground(0.0), falling, BodySide::Top, 0.0).unwrap();
        near(found.least, -1.8, 0.0);
        near(found.greatest, -1.8, 0.0);
        // The stated accuracy and a deviation, over ground falling by 10 %.
        let found = gap(&ground(0.05), pipe, BodySide::Top, 0.01).unwrap();
        near(found.least, -1.8, 0.05 + 0.011);
        assert!(!found.exact);
    }

    /// What lies beneath another part is not seen from above, and only the
    /// step beside it counts.
    #[test]
    fn hidden_faces_are_no_side_of_the_body() {
        // A plate at 12 m, on it a block to 13 m over half of it.
        let mut stepped = block([11.0, 19.0], [2.0, 8.0], [11.5, 12.0], 0.0);
        stepped.extend(block([11.0, 15.0], [2.0, 8.0], [12.0, 13.0], 0.0));
        let found = gap(&ground(0.0), stepped, BodySide::Top, 0.0).unwrap();
        near(found.least, 3.0, 0.0);
        near(found.greatest, 4.0, 0.0);
        assert!((found.covered - 48.0).abs() < 1.0e-6);
        // Under a block over all of it, nothing of the plate is.
        let mut hidden = block([11.0, 19.0], [2.0, 8.0], [11.5, 12.0], 0.0);
        hidden.extend(block([10.5, 19.5], [1.0, 9.0], [12.5, 13.0], 0.0));
        near(
            gap(&ground(0.0), hidden, BodySide::Top, 0.0).unwrap().least,
            4.0,
            0.0,
        );
    }

    #[test]
    fn what_lies_beyond_the_ground_is_told_apart() {
        let wall = block([15.0, 25.0], [4.0, 5.0], [9.0, 11.0], 0.0);
        let found = gap(&ground(0.0), wall, BodySide::Top, 0.0).unwrap();
        assert!((found.covered - 5.0).abs() < 1.0e-6 && (found.beyond - 5.0).abs() < 1.0e-6);
        let away = block([30.0, 40.0], [4.0, 5.0], [9.0, 11.0], 0.0);
        assert!(matches!(
            gap(&ground(0.0), away, BodySide::Top, 0.0),
            Err(TerrainError::Outside { .. })
        ));
    }

    /// Along the outline of a building the ground beneath its middle does not
    /// count: a hollow under it is not seen.
    #[test]
    fn along_an_outline_only_the_ground_round_the_body_counts() {
        let (x, y) = ([2.0, 18.0], [2.0, 8.0]);
        let ring = vec![[x[0], y[0]], [x[1], y[0]], [x[1], y[1]], [x[0], y[1]]]
            .into_iter()
            .map(|[x, y]: [f64; 2]| [x + 5.0e5, y + 5.6e6])
            .collect();
        let found = ground(0.0)
            .measure_gap(&TerrainGapRequest {
                kind: TerrainKind::Finished,
                side: BodySide::Bottom,
                triangles: block(x, y, [9.5, 12.0], 0.0),
                outline: vec![ring],
                deviation: 0.0,
            })
            .unwrap();
        assert!((found.least.0 + 0.3).abs() < 1.0e-4 && (found.greatest.1 - 0.5).abs() < 1.0e-4);
        assert!((found.covered - 44.0).abs() < 1.0e-3);
    }
}
