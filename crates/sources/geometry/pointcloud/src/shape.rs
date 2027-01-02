//! How flat what was scanned on a side of a body is, and how far it leans
//! (#658): the surface itself, not its distance from the model.
//!
//! The side is cut into its planes and each into squares a spacing wide. The
//! points standing over a square have a mean place and a mean height over the
//! plane; as each point lies within its error `e` of the surface, so does their
//! mean of the surface's mean there.
//!
//! **Flat.** A straight edge laid along or across the plane, or on one of its
//! diagonals, spans two places no farther apart than it is long. Over a hollow
//! it rests on both and the gap is beneath it; over a bulge it rests on the
//! crown and, laid level, stands off by as much at both ends. Either way the gap
//! is how far a third place between two lies from the line through them, and the
//! greatest over all three places is the narrowest strip that holds the surface
//! under the edge wherever it is laid. Each height is known within `e`, and so
//! is the line between two of them, hence the gap within `2 e`.
//!
//! **Plumb.** The plane that fits the squares best by least squares is a sum of
//! their heights with weights that do not depend on the heights, so its slope
//! is known within `e` times the sum of the weights' sizes.

use axioval_engine::{PointCloudError, ScanShapeEvidence, ScanSideRequest};

use crate::cover::{Cover, Grid, Place};
use crate::index::ScanIndex;
use crate::side::{Plane, planes};
use crate::solid::Solid;
use crate::triangle::{Vector, dot, sub};

/// The most squares of one plane.
const MOST: usize = 4_000_000;

/// A plane whose normal rises more than this is no wall's.
const UPRIGHT: f64 = 0.7;

/// The mean place of a square's points along the plane and over it.
type Mean = [f64; 3];

/// Whether a place lies in a triangle.
fn over([a, b, c]: &[[f64; 2]; 3], p: [f64; 2]) -> bool {
    let left =
        |a: [f64; 2], b: [f64; 2]| (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]);
    let sides = [left(*a, *b), left(*b, *c), left(*c, *a)];
    sides.iter().all(|side| *side >= 0.0) || sides.iter().all(|side| *side <= 0.0)
}

/// The squares of a plane by their column and row, `None` where one has no
/// point.
struct Squares {
    wide: usize,
    means: Vec<Option<Mean>>,
    /// Whether the plane lies within the body everywhere, so is no side.
    within: bool,
}

impl Squares {
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    fn of(
        index: &ScanIndex,
        plane: &Plane,
        solid: &Solid,
        direction: Vector,
        (reach, spacing): (f64, f64),
    ) -> Result<Self, PointCloudError> {
        let count = |axis: usize| {
            ((plane.high[axis] - plane.low[axis]) / spacing)
                .ceil()
                .max(1.0)
        };
        let (wide, deep) = (count(0), count(1));
        if wide * deep > MOST as f64 {
            return Err(PointCloudError::Unavailable(message!(
                "a side of the body has more than {MOST} squares of {spacing} m; a wider spacing has fewer",
                MOST,
                spacing
            )));
        }
        let (wide, deep) = (wide as usize, deep as usize);
        // The body is measured about a point of its own.
        let about = solid.origin;
        let grid = Grid {
            low: plane.low,
            size: spacing,
            count: [wide, deep],
        };
        let cover = Cover::of(solid, plane, direction, 2.0 * reach, grid);
        let mut sums = vec![([0.0_f64; 3], 0_u32); wide * deep];
        // The box round the plane's slab, in the bodies' coordinates.
        let (mut low, mut high) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        for out in [-reach, reach] {
            for u in [plane.low[0], plane.high[0]] {
                for v in [plane.low[1], plane.high[1]] {
                    let corner: Vector = std::array::from_fn(|axis| {
                        about[axis]
                            + plane.origin[axis]
                            + u * plane.axes[0][axis]
                            + v * plane.axes[1][axis]
                            + out * plane.axes[2][axis]
                    });
                    for axis in 0..3 {
                        low[axis] = low[axis].min(corner[axis]);
                        high[axis] = high[axis].max(corner[axis]);
                    }
                }
            }
        }
        index.visit(
            (low, high),
            |middle, corner| plane.local(sub(middle, about))[2].abs() <= reach + corner,
            |points| {
                for point in points {
                    let stands = plane.local(sub(point, about));
                    let flat = [stands[0], stands[1]];
                    if stands[2].abs() > reach
                        || !plane.triangles.iter().any(|face| over(face, flat))
                    {
                        continue;
                    }
                    let at = |axis: usize, most: usize| {
                        (((flat[axis] - plane.low[axis]) / spacing).max(0.0) as usize).min(most - 1)
                    };
                    let (column, row) = (at(0, wide), at(1, deep));
                    if cover.at(column, row) != Place::Clear {
                        continue;
                    }
                    let (sum, count) = &mut sums[row * wide + column];
                    for axis in 0..3 {
                        sum[axis] += stands[axis];
                    }
                    *count += 1;
                }
            },
        );
        Ok(Self {
            wide,
            within: cover.all_within(),
            means: sums
                .into_iter()
                .map(|(sum, count)| (count > 0).then(|| sum.map(|part| part / f64::from(count))))
                .collect(),
        })
    }

    /// The squares along each line of the grid: its rows, its columns and both
    /// ways across.
    fn lines(&self) -> Vec<Vec<Mean>> {
        let (wide, deep) = (self.wide, self.means.len() / self.wide);
        let line = |start: (usize, usize), step: (usize, isize)| -> Vec<Mean> {
            let mut found = Vec::new();
            let (mut column, mut row) = (Some(start.0), Some(start.1));
            while let (Some(x), Some(y)) = (column, row)
                && x < wide
                && y < deep
            {
                found.extend(self.means[y * wide + x]);
                column = x.checked_add(step.0);
                row = y.checked_add_signed(step.1);
            }
            found
        };
        let mut lines = Vec::new();
        for row in 0..deep {
            lines.push(line((0, row), (1, 0)));
            lines.push(line((0, row), (1, 1)));
            lines.push(line((0, row), (1, -1)));
        }
        for column in 0..wide {
            lines.push(line((column, 0), (0, 1)));
            if column > 0 {
                lines.push(line((column, 0), (1, 1)));
                lines.push(line((column, deep - 1), (1, -1)));
            }
        }
        lines.retain(|line| line.len() > 2);
        lines
    }

    /// The greatest gap beneath an edge laid on two of the squares, no farther
    /// apart than it is long.
    fn gap(&self, edge: f64) -> Option<f64> {
        let mut greatest: Option<f64> = None;
        for line in self.lines() {
            // How far along the line each square's mean lies.
            let (first, last) = (line[0], line[line.len() - 1]);
            let way = [last[0] - first[0], last[1] - first[1]];
            let length = way[0].hypot(way[1]);
            let places: Vec<(f64, f64)> = line
                .iter()
                .map(|mean| {
                    let along = (mean[0] - first[0]) * way[0] + (mean[1] - first[1]) * way[1];
                    (along / length, mean[2])
                })
                .collect();
            for (index, &(from, start)) in places.iter().enumerate() {
                for (end, &(to, stop)) in places.iter().enumerate().skip(index + 2) {
                    if to - from > edge {
                        break;
                    }
                    for &(at, height) in &places[index + 1..end] {
                        let line = (stop - start).mul_add((at - from) / (to - from), start);
                        greatest = Some(greatest.unwrap_or(0.0).max((line - height).abs()));
                    }
                }
            }
        }
        greatest
    }

    /// The slope of the plane that fits best, along `up` in the plane, and how
    /// far it may be off where each height is off by `error`.
    fn slope(&self, up: [f64; 2], error: f64) -> Option<(f64, f64)> {
        let means: Vec<&Mean> = self.means.iter().flatten().collect();
        #[allow(clippy::cast_precision_loss)] // A count of squares.
        let count = means.len() as f64;
        if means.len() < 3 {
            return None;
        }
        let middle = |axis: usize| means.iter().map(|mean| mean[axis]).sum::<f64>() / count;
        let (u, v) = (middle(0), middle(1));
        let (mut uu, mut uv, mut vv) = (0.0, 0.0, 0.0);
        for mean in &means {
            let (a, b) = (mean[0] - u, mean[1] - v);
            uu += a * a;
            uv += a * b;
            vv += b * b;
        }
        let spread = uu * vv - uv * uv;
        if spread <= 1.0e-9 * uu * vv {
            return None;
        }
        // The slope's weights on the heights, along `up`.
        let (x, y) = (
            (up[0] * vv - up[1] * uv) / spread,
            (up[1] * uu - up[0] * uv) / spread,
        );
        let weight = |mean: &Mean| x * (mean[0] - u) + y * (mean[1] - v);
        Some((
            means.iter().map(|mean| weight(mean) * mean[2]).sum(),
            error * means.iter().map(|mean| weight(mean).abs()).sum::<f64>(),
        ))
    }
}

/// How far the scanned surface over an upright plane leans over `height`,
/// outwards at the top.
fn lean(squares: &Squares, plane: &Plane, height: f64, error: f64) -> Option<(f64, f64)> {
    let out = plane.axes[2];
    if out[2].abs() > UPRIGHT {
        return None;
    }
    // Straight up in the plane.
    let up = [plane.axes[0][2], plane.axes[1][2]];
    let size = up[0].hypot(up[1]);
    let up = up.map(|part| part / size);
    let (slope, off) = squares.slope(up, error)?;
    let climb: Vector =
        std::array::from_fn(|axis| up[0] * plane.axes[0][axis] + up[1] * plane.axes[1][axis]);
    let level = out[0].hypot(out[1]);
    let ahead = [out[0] / level, out[1] / level, 0.0];
    let leaning = |slope: f64| {
        let way: Vector = std::array::from_fn(|axis| climb[axis] + slope * out[axis]);
        dot(way, ahead) / way[2] * height
    };
    let (a, b) = (leaning(slope - off), leaning(slope + off));
    Some((a.min(b), a.max(b)))
}

pub(crate) fn measure(
    index: &ScanIndex,
    request: &ScanSideRequest,
    edge: f64,
) -> Result<ScanShapeEvidence, PointCloudError> {
    let (reach, spacing) = (request.reach_metres(), request.spacing_metres());
    // Refused as a comparison is: a side that cannot be told has no shape.
    let compared = crate::side::measure(index, request)?;
    let solid = Solid::of(request.surface());
    let planes = planes(&solid, request.direction());
    let error = index.error();
    let mut gap: Option<(f64, f64)> = None;
    let mut leaning = None;
    let mut largest = 0.0;
    let heights = planes.iter().flat_map(|plane| {
        plane
            .triangles
            .iter()
            .flatten()
            .map(|[u, v]| plane.origin[2] + u * plane.axes[0][2] + v * plane.axes[1][2])
    });
    let (low, high) = heights.fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), z| {
        (low.min(z), high.max(z))
    });
    for plane in &planes {
        let squares = Squares::of(index, plane, &solid, request.direction(), (reach, spacing))?;
        if let Some(found) = squares.gap(edge) {
            let (least, most) = gap.unwrap_or((0.0, 0.0));
            gap = Some((
                f64::max(least, found - 2.0 * error).max(0.0),
                f64::max(most, found + 2.0 * error),
            ));
        }
        if squares.within {
            continue;
        }
        let size = (plane.high[0] - plane.low[0]) * (plane.high[1] - plane.low[1]);
        if size > largest {
            largest = size;
            leaning = lean(&squares, plane, high - low, error);
        }
    }
    Ok(ScanShapeEvidence {
        gap,
        lean: leaning,
        locator: format!("{};edge={edge}", compared.locator()),
    })
}
