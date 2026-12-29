//! How much of a body lies below the ground and how much above it, and how much
//! lies between two grounds ([`TerrainVolume`], #645).
//!
//! Of a closed body, its outside faces weigh the volume: a face looking up
//! counts what is beneath it, one looking down takes it away again. Measured
//! from the ground and cut where the face passes through it, the faces below it
//! add up to the volume below, those above it to the volume above. Over a piece
//! that lies in one triangle of the body and one of the ground both are plane,
//! so nothing is sampled. A ground surface laid over the other looks up
//! everywhere: what lies beneath the ground is dug, what lies above it filled.

use super::gap::{BodySide, NO_AREA, area, bounds, shared};
use super::tin::{TerrainSurface, plane_weights};
use super::{TerrainError, TerrainKind};

type P2 = [f64; 2];
type Face = [[f64; 3]; 3];

/// The rounding of a sum over pieces, in parts of the area they lie over.
const ROUNDING: f64 = 1.0e-9;

/// Faces in the terrain's coordinates weighed against one surface.
#[derive(Clone, Debug, PartialEq)]
pub struct TerrainVolumeRequest {
    pub kind: TerrainKind,
    /// A closed body's faces turned outwards, or a surface looking up.
    pub triangles: Vec<Face>,
    /// How much higher or lower than stated the faces may lie, in metres.
    pub within: f64,
}

/// What lies below the ground and above it, `(least, greatest)` in cubic
/// metres. Of a surface looking up, what lies below is negative.
#[derive(Clone, Debug, PartialEq)]
pub struct TerrainVolume {
    pub kind: TerrainKind,
    pub below: (f64, f64),
    pub above: (f64, f64),
    pub accuracy_metres: f64,
    pub locator: String,
}

/// The part of a piece where `heights`, changing evenly over it, are positive
/// on `side`, weighed by them.
fn weighed(piece: &[P2], heights: &[f64], side: f64) -> f64 {
    let mut kept: Vec<(P2, f64)> = Vec::new();
    for index in 0..piece.len() {
        let next = (index + 1) % piece.len();
        let (from, to) = (heights[index] * side, heights[next] * side);
        if from >= 0.0 {
            kept.push((piece[index], from));
        }
        if (from > 0.0 && to < 0.0) || (from < 0.0 && to > 0.0) {
            let share = from / (from - to);
            let (p, q) = (piece[index], piece[next]);
            let at = [0, 1].map(|axis| (q[axis] - p[axis]).mul_add(share, p[axis]));
            kept.push((at, 0.0));
        }
    }
    let sum: f64 = (1..kept.len().saturating_sub(1))
        .map(|index| {
            let corners = [kept[0], kept[index], kept[index + 1]];
            let mean = corners.iter().map(|(_, height)| height).sum::<f64>() / 3.0;
            area(&corners.map(|(at, _)| at)) * mean
        })
        .sum();
    side * sum
}

impl TerrainSurface {
    /// The faces' weight below the surface raised by `by` and above it, and the
    /// plan area they lie over.
    fn weigh(&self, triangles: &[Face], by: f64) -> Result<([f64; 2], f64), TerrainError> {
        let centre = self.centre();
        let (mut below, mut above, mut whole) = (0.0, 0.0, 0.0);
        for triangle in triangles {
            let mut corners = triangle.map(|[x, y, z]| [x - centre[0], y - centre[1], z]);
            let turned = area(&corners.map(|[x, y, _]| [x, y]));
            if turned.abs() <= NO_AREA {
                continue;
            }
            if turned < 0.0 {
                corners.swap(1, 2);
            }
            let plan = corners.map(|[x, y, _]| [x, y]);
            let (low, high) = bounds(&plan);
            let mut covered = 0.0;
            for ground in self.near(low, high) {
                let piece = shared(&plan, self.plan(ground), None);
                let held = area(&piece);
                if held <= NO_AREA {
                    continue;
                }
                covered += held;
                let heights: Vec<f64> = piece
                    .iter()
                    .map(|&at| {
                        let weights = plane_weights(&corners, [0, 1, 2], at);
                        let own: f64 = (0..3).map(|index| weights[index] * corners[index][2]).sum();
                        own - self.height_of(ground, at).0 - by
                    })
                    .collect();
                let way = turned.signum();
                below += way * weighed(&piece, &heights, -1.0);
                above += way * weighed(&piece, &heights, 1.0);
            }
            whole += covered;
            if turned.abs() - covered > 1.0e-6 * turned.abs().max(1.0e-3) {
                let [x, y] = super::gap::middle(&plan);
                return Err(self.outside([x + centre[0], y + centre[1]]));
            }
            if covered - turned.abs() > 1.0e-6 * turned.abs().max(1.0e-3) {
                return Err(TerrainError::Unavailable(message!(
                    "the terrain lies at two heights beneath the body"
                )));
            }
        }
        Ok(([below, above], whole))
    }

    /// What of the faces lies below the surface and above it, whatever height
    /// either may have.
    pub(super) fn volume(
        &self,
        request: &TerrainVolumeRequest,
    ) -> Result<TerrainVolume, TerrainError> {
        let margin = self.accuracy_metres() + request.within;
        let ([low_below, low_above], area) = self.weigh(&request.triangles, -margin)?;
        let ([high_below, high_above], _) = if margin > 0.0 {
            self.weigh(&request.triangles, margin)?
        } else {
            ([low_below, low_above], area)
        };
        let off = ROUNDING * area;
        let widened = |a: f64, b: f64| (a.min(b) - off, a.max(b) + off);
        Ok(TerrainVolume {
            kind: self.kind(),
            below: widened(low_below, high_below),
            above: widened(low_above, high_above),
            accuracy_metres: self.accuracy_metres(),
            locator: format!(
                "{};volume={}-triangles",
                self.locator(),
                request.triangles.len()
            ),
        })
    }

    /// This surface over the plan of a body, looking up.
    pub(super) fn over(&self, triangles: &[Face]) -> Result<Vec<Face>, TerrainError> {
        let centre = self.centre();
        let mut found = Vec::new();
        let (mut whole, mut covered) = (0.0, 0.0);
        for piece in super::gap::seen_of(triangles, centre, BodySide::Top) {
            whole += area(&piece);
            let (low, high) = bounds(&piece);
            for ground in self.near(low, high) {
                let part = shared(&piece, self.plan(ground), None);
                let held = area(&part);
                if held <= NO_AREA {
                    continue;
                }
                covered += held;
                let corners: Vec<[f64; 3]> = part
                    .iter()
                    .map(|&at| {
                        [
                            at[0] + centre[0],
                            at[1] + centre[1],
                            self.height_of(ground, at).0,
                        ]
                    })
                    .collect();
                for index in 1..corners.len() - 1 {
                    found.push([corners[0], corners[index], corners[index + 1]]);
                }
            }
        }
        if whole - covered > 1.0e-6 * whole.max(1.0e-3) || found.is_empty() {
            let at = triangles
                .first()
                .map_or([0.0; 2], |face| [face[0][0], face[0][1]]);
            return Err(self.outside(at));
        }
        Ok(found)
    }
}

/// How much of a closed body `faces` bound lies below the height `level`, in
/// cubic metres.
#[must_use]
pub fn volume_below(faces: &[Face], level: f64) -> f64 {
    faces
        .iter()
        .map(|face| {
            let plan = face.map(|[x, y, _]| [x, y]);
            let heights = face.map(|[_, _, z]| z - level);
            // A piece turned the other way round weighs the other way.
            weighed(&plan, &heights, -1.0)
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::terrain::{TerrainFrame, TerrainServiceHandle, TinTerrain};
    use std::sync::Arc;

    /// Ground over 20 m by 20 m rising along x by `rise` in a metre from
    /// `from`.
    fn ground(kind: TerrainKind, from: f64, rise: f64, accuracy: f64) -> TerrainSurface {
        let at = |x: f64, y: f64| [x, y, from + rise * x];
        TerrainSurface::try_new(
            kind,
            "ground",
            TerrainFrame::Model,
            None,
            accuracy,
            ("ground.xml", "ab"),
            &[at(0.0, 0.0), at(20.0, 0.0), at(20.0, 20.0), at(0.0, 20.0)],
            vec![[0, 1, 2], [0, 2, 3]],
        )
        .unwrap()
    }

    fn block(x: P2, y: P2, z: P2) -> Vec<Face> {
        let c = |index: usize| {
            let at = |bit: usize, [low, high]: P2| if index & bit == 0 { low } else { high };
            [at(1, x), at(2, y), at(4, z)]
        };
        [
            [0, 2, 3, 1],
            [4, 5, 7, 6],
            [0, 1, 5, 4],
            [2, 6, 7, 3],
            [0, 4, 6, 2],
            [1, 3, 7, 5],
        ]
        .iter()
        .flat_map(|&[a, b, d, e]| [[c(a), c(b), c(d)], [c(a), c(d), c(e)]])
        .collect()
    }

    fn near((low, high): (f64, f64), value: f64, by: f64) -> bool {
        (low - (value - by)).abs() < 1.0e-6 && (high - (value + by)).abs() < 1.0e-6
    }

    #[test]
    fn a_house_on_a_slope_is_split_where_the_ground_meets_it() {
        // 10 m long, 6 m wide, from -1 m to 5 m; the ground runs from 0 to 1 m.
        let house = block([5.0, 15.0], [3.0, 9.0], [-1.0, 5.0]);
        for accuracy in [0.0, 0.1] {
            let surface = ground(TerrainKind::Original, -0.5, 0.1, accuracy);
            let found = surface
                .volume(&TerrainVolumeRequest {
                    kind: TerrainKind::Original,
                    triangles: house.clone(),
                    within: 0.0,
                })
                .unwrap();
            // Half a metre up on average, over a metre below: 60 m2 by 1.5 m.
            assert!(near(found.below, 90.0, 60.0 * accuracy), "{found:?}");
            assert!(near(found.above, 270.0, 60.0 * accuracy), "{found:?}");
        }
        assert!((volume_below(&house, 1.0) - 120.0).abs() < 1.0e-9);
        assert!(volume_below(&house, -2.0).abs() < 1.0e-9);
        assert!((volume_below(&house, 9.0) - 360.0).abs() < 1.0e-9);
    }

    #[test]
    fn cut_and_fill_between_two_grounds_agree_with_the_sum_by_hand() {
        let original = ground(TerrainKind::Original, 0.0, 0.1, 0.0);
        let finished = ground(TerrainKind::Finished, 1.0, 0.0, 0.02);
        let service = TerrainServiceHandle::new(Arc::new(
            TinTerrain::try_new(vec![original, finished]).unwrap(),
        ));
        // Level at 1 m over ground rising from 0.5 m to 1.5 m.
        let plot = block([5.0, 15.0], [2.0, 8.0], [0.0, 0.1]);
        let [cut, fill] = service
            .measure_earthworks((TerrainKind::Original, TerrainKind::Finished), &plot)
            .unwrap();
        // Each a wedge 5 m long, half a metre high, 6 m wide, the level 2 cm off.
        assert!(cut.0 < 7.5 && cut.1 > 7.5 && cut.1 - cut.0 < 1.3, "{cut:?}");
        assert!(
            fill.0 < 7.5 && fill.1 > 7.5 && fill.1 - fill.0 < 1.3,
            "{fill:?}"
        );
    }

    #[test]
    fn beyond_the_ground_nothing_is_told() {
        let surface = ground(TerrainKind::Original, 0.0, 0.0, 0.0);
        let found = surface.volume(&TerrainVolumeRequest {
            kind: TerrainKind::Original,
            triangles: block([15.0, 25.0], [2.0, 8.0], [-1.0, 1.0]),
            within: 0.0,
        });
        assert!(
            matches!(found, Err(TerrainError::Outside { .. })),
            "{found:?}"
        );
    }
}
