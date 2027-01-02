//! One side of a body compared with the scanned surface.
//!
//! What is measured is the greatest distance from a sampled place of the
//! side to the scanned surface: how far, at its worst, the side as modelled
//! lies from what was built. It is a distance *from the side*, so what else
//! was scanned near it (the floor at a wall's foot) never enlarges it.
//!
//! The side is cut into its planes, and each plane into square cells a third
//! of the spacing wide. A cell keeps of the points standing over it, at most
//! the reach in front of or behind the plane, the one nearest the plane.
//! Write `e` for the error of a point.
//!
//! **Sampled places.** A cell is sampled where every place of it has a kept
//! point within the spacing, along the plane. The greatest such distance
//! over the cell is its *gap*. A cell without one takes no part: it shows
//! nothing.
//!
//! **Above.** Within `e` of each point lies a scanned surface, so a place
//! `x` lies at most `|x - p| + e` from it, for any point `p`. The bound of a
//! cell takes its farthest corner from one of its points; the side's is the
//! greatest of its sampled cells'. No claim about the sampling enters.
//!
//! **Below.** Take a place `x` and let `m` be its distance to the nearest
//! point (or the reach, where that is less). Suppose a scanned surface came
//! nearer to `x` than that, at a place `t` over the cell `q`, at least `l`
//! from `x` along the plane.
//!
//! - Where `q` is sampled with gap `g`, the surface at `t` is scanned as
//!   `q` is: some point of it lies within `g` of `t` along the plane, so
//!   within `sqrt(2) g + e` of it, the surface leaning no more than 45
//!   degrees there. That point is at least `m` from `x`, so `t` is at least
//!   `m - sqrt(2) g - e` from it. It is also at least `l`.
//! - Where `q` is not sampled, `t` may be there unseen, `l` from `x`.
//!
//! So `x` is at least as far from anything scanned as the least of these
//! over the cells within `m` of it, and the side at its worst no nearer than
//! any one place. This is the one claim made, and it is made of the cells
//! around `x` alone: *a surface near a sampled place is scanned as densely
//! as that place.* What the scanner could not see behind another surface is
//! no part of the scanned surface, and nothing is said of it.
//!
//! **Places of another side.** Where a surface facing the other way stands
//! within twice the reach, or another part of the body lies on the side
//! (`cover.rs`), no point is kept. The former count as neither sampled nor
//! unsampled, the latter are no part of the side. For the bound below both are
//! cells not sampled.
//!
//! So are the cells of a surface at 45 degrees beside others that face the
//! side, such as the mitred end of a wall: it faces the next side as much, is
//! often covered by another body, and the points near its edge are of the
//! surface beside it.
//!
//! The body's own deviation from its triangles, and what a plane's corners
//! leave it by, widen both bounds.

use std::f64::consts::{FRAC_1_SQRT_2, SQRT_2};

use axioval_engine::{PointCloudError, ScanSideEvidence, ScanSideRequest, memory};

use crate::cover::{Cover, Grid, Place};
use crate::index::ScanIndex;
use crate::solid::Solid;
use crate::triangle::{Vector, cross, dot, length, sub, unit};

/// How far off a plane a corner may lie and still be taken for its: widened
/// for.
const PLANE: f64 = 1e-6;
/// How much nearer than 45 degrees a surface must face a side, by the cosine,
/// to be told from the next side's: less than one degree.
const SLANT: f64 = 0.01;
/// Cells a spacing.
const CELLS: f64 = 3.0;
/// The places a lower bound is taken at: those that look farthest off, and
/// as many spread over the plane.
const PLACES: usize = 128;
/// Bytes a cell takes.
const CELL_BYTES: u64 = 64;
/// The most cells of one plane, whatever the budget.
const MOST_CELLS: f64 = 1e8;

/// What the planes of a side add up to.
#[derive(Default)]
struct Sum {
    area: f64,
    sampled: f64,
    unsampled: f64,
    /// Whether every cell met is sampled.
    all: bool,
    /// Whether every cell met surely is not.
    none: bool,
    lower: f64,
    upper: f64,
    /// Whether a point over any cell is surely of the side.
    clear: bool,
    /// How near a surface facing the other way comes to a cell where a point
    /// may be of either.
    depth: Option<f64>,
}

pub(crate) fn measure(
    index: &ScanIndex,
    request: &ScanSideRequest,
) -> Result<ScanSideEvidence, PointCloudError> {
    let (reach, spacing) = (request.reach_metres(), request.spacing_metres());
    index.within(reach)?;
    let solid = Solid::of(request.surface());
    let unavailable = |why: String| Err(PointCloudError::Unavailable(why));
    if !solid.closed {
        return unavailable(
            "the body's surfaces do not close, so which way they face is not known".into(),
        );
    }
    let direction = request.direction();
    let shown = direction.map(|part| (part * 1e3).round() / 1e3 + 0.0);
    let planes = planes(&solid, direction);
    if planes.is_empty() {
        return unavailable(message!(
            "no surface of the body faces ({x}, {y}, {z}) within 45 degrees",
            x = shown[0],
            y = shown[1],
            z = shown[2]
        ));
    }
    let mut sum = Sum {
        all: true,
        none: true,
        ..Sum::default()
    };
    for plane in &planes {
        plane.compare(index, &solid, direction, (reach, spacing), &mut sum)?;
    }
    if !sum.clear
        && let Some(depth) = sum.depth
    {
        return unavailable(message!(
            "an opposite side of the body lies {depth:.4} m away, so within a reach of {reach} m a point may be of either: a reach of at most half of that tells them apart",
            depth,
            reach
        ));
    }
    if sum.all && sum.none {
        return unavailable("the side of the body has no area to compare".into());
    }
    // Areas are sums of clipped cells, right to far less than this.
    let rounding = 1e-9;
    let surely = if sum.all {
        1.0
    } else if sum.sampled > 0.0 {
        (sum.sampled / sum.area - rounding).clamp(f64::MIN_POSITIVE, 1.0)
    } else {
        0.0
    };
    let possibly = if sum.none {
        0.0
    } else {
        (1.0 - sum.unsampled / sum.area + rounding).clamp(surely, 1.0)
    };
    let share = (surely, possibly);
    let deviation = (share.0 > 0.0).then(|| (sum.lower.min(sum.upper), sum.upper));
    ScanSideEvidence::try_new(
        share,
        deviation,
        format!(
            "{};facing={},{},{};reach={reach};spacing={spacing};sampled={:.4}",
            index.locator(),
            shown[0],
            shown[1],
            shown[2],
            (share.0 * 1e4).floor() / 1e4
        ),
    )
}

/// The triangles of a side in one plane, in its own coordinates.
pub(crate) struct Plane {
    pub(crate) origin: Vector,
    /// Along the plane, along the plane, and outward.
    pub(crate) axes: [Vector; 3],
    pub(crate) triangles: Vec<[[f64; 2]; 3]>,
    /// The box round them.
    pub(crate) low: [f64; 2],
    pub(crate) high: [f64; 2],
    /// How far any corner lies off the plane.
    off: f64,
    /// Whether it turns as far from the side as towards the next one, while
    /// other planes face the side: the slanted end of a wall.
    pub(crate) slanted: bool,
}

impl Plane {
    pub(crate) fn local(&self, point: Vector) -> Vector {
        let from = sub(point, self.origin);
        self.axes.map(|axis| dot(from, axis))
    }
}

/// The planes of the surfaces facing `direction` within 45 degrees, the
/// largest triangle's first.
pub(crate) fn planes(solid: &Solid, direction: Vector) -> Vec<Plane> {
    let mut facing: Vec<(f64, Vector, &[Vector; 3])> = solid
        .triangles
        .iter()
        .filter_map(|triangle| {
            let [a, b, c] = *triangle;
            let turned = cross(sub(b, a), sub(c, a));
            let normal = unit(turned)?;
            // A surface at 45 degrees faces both ways, so it must be scanned
            // for either.
            (dot(normal, direction) >= FRAC_1_SQRT_2 - 1e-9).then_some((
                length(turned),
                normal,
                triangle,
            ))
        })
        .collect();
    // Stable: triangles of one size stay in the body's order.
    facing.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut found: Vec<(Vector, Vector, f64, Vec<[Vector; 3]>)> = Vec::new();
    let mut near: std::collections::HashMap<[i64; 4], usize> = std::collections::HashMap::new();
    for (_, normal, triangle) in facing {
        #[allow(clippy::cast_possible_truncation)] // A bucket, not a number.
        let bucket = [
            (normal[0] * 1e4).round() as i64,
            (normal[1] * 1e4).round() as i64,
            (normal[2] * 1e4).round() as i64,
            (dot(normal, triangle[0]) * 1e3).round() as i64,
        ];
        let off = |(origin, axis): (Vector, Vector)| {
            triangle.iter().fold(0.0_f64, |most, corner| {
                most.max(dot(sub(*corner, origin), axis).abs())
            })
        };
        // Triangles of one plane that fall in two buckets are two planes:
        // each is measured, and only the lower bound near their seam is
        // looser.
        if let Some(plane) = near.get(&bucket).map(|at| &mut found[*at])
            && off((plane.0, plane.1)) <= PLANE
        {
            plane.2 = plane.2.max(off((plane.0, plane.1)));
            plane.3.push(*triangle);
            continue;
        }
        near.insert(bucket, found.len());
        found.push((triangle[0], normal, 0.0, vec![*triangle]));
    }
    let mut planes: Vec<Plane> = found
        .into_iter()
        .filter_map(|(origin, normal, off, triangles)| {
            // Along whichever edge of the largest triangle boxes it closest,
            // so a rectangle's cells end where it does.
            let [a, b, c] = triangles[0];
            let mut best: Option<(f64, Plane)> = None;
            for edge in [sub(b, a), sub(c, b), sub(a, c)] {
                let along = unit(edge)?;
                let axes = [along, cross(normal, along), normal];
                let flat: Vec<[[f64; 2]; 3]> = triangles
                    .iter()
                    .map(|triangle| {
                        triangle.map(|corner| {
                            let from = sub(corner, origin);
                            [dot(from, axes[0]), dot(from, axes[1])]
                        })
                    })
                    .collect();
                let (mut low, mut high) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
                for corner in flat.iter().flatten() {
                    for axis in 0..2 {
                        low[axis] = low[axis].min(corner[axis]);
                        high[axis] = high[axis].max(corner[axis]);
                    }
                }
                let area = (high[0] - low[0]) * (high[1] - low[1]);
                if best.as_ref().is_none_or(|(least, _)| area < *least) {
                    best = Some((
                        area,
                        Plane {
                            origin,
                            axes,
                            triangles: flat,
                            low,
                            high,
                            off,
                            slanted: false,
                        },
                    ));
                }
            }
            best.map(|(_, plane)| plane)
        })
        .collect();
    let slanted = |plane: &Plane| dot(plane.axes[2], direction) < FRAC_1_SQRT_2 + SLANT;
    if !planes.iter().all(slanted) {
        for plane in &mut planes {
            plane.slanted = slanted(plane);
        }
    }
    planes
}

/// A rectangle along the plane.
#[derive(Clone, Copy)]
struct Rect {
    low: [f64; 2],
    high: [f64; 2],
}

impl Rect {
    /// The farthest a place of it lies from `at`.
    fn far(&self, at: [f64; 2]) -> f64 {
        let along = |axis: usize| {
            (at[axis] - self.low[axis])
                .abs()
                .max((self.high[axis] - at[axis]).abs())
        };
        along(0).hypot(along(1))
    }

    /// The nearest a place of it lies to `at`.
    fn near(&self, at: [f64; 2]) -> f64 {
        let along = |axis: usize| {
            (self.low[axis] - at[axis])
                .max(at[axis] - self.high[axis])
                .max(0.0)
        };
        along(0).hypot(along(1))
    }

    /// The nearest it lies to another.
    fn apart(&self, other: &Self) -> f64 {
        let along = |axis: usize| {
            (self.low[axis] - other.high[axis])
                .max(other.low[axis] - self.high[axis])
                .max(0.0)
        };
        along(0).hypot(along(1))
    }
}

/// The cells of a plane and round it, wide enough that every point within
/// the reach of a place of the plane stands over one.
struct Cells {
    size: f64,
    low: [f64; 2],
    /// Cells round the plane's box, on each side.
    margin: usize,
    /// Cells of the plane's box, and with the margin.
    inner: [usize; 2],
    outer: [usize; 2],
    /// Each cell's point nearest the plane: along it, along it and off it;
    /// no number where none.
    points: Vec<[f64; 3]>,
    /// The widest gap a cell of the plane may have, and how many cells away
    /// a point within it may stand.
    spacing: f64,
    window: usize,
    /// What each cell of the plane's box is.
    cover: Cover,
}

impl Cells {
    fn at(&self, column: usize, row: usize) -> usize {
        row * self.outer[0] + column
    }

    #[allow(clippy::cast_precision_loss)] // Far fewer cells than 2^52.
    fn rect(&self, column: usize, row: usize) -> Rect {
        let margin = self.margin as f64;
        let low = [
            (column as f64 - margin).mul_add(self.size, self.low[0]),
            (row as f64 - margin).mul_add(self.size, self.low[1]),
        ];
        Rect {
            low,
            high: low.map(|part| part + self.size),
        }
    }

    /// The cells at most `away` columns and rows from one, that one among
    /// them.
    fn around(
        &self,
        column: usize,
        row: usize,
        away: usize,
    ) -> impl Iterator<Item = (usize, usize)> + use<> {
        let columns = column.saturating_sub(away)..(column + away + 1).min(self.outer[0]);
        let rows = row.saturating_sub(away)..(row + away + 1).min(self.outer[1]);
        rows.flat_map(move |row| columns.clone().map(move |column| (column, row)))
    }

    fn point(&self, column: usize, row: usize) -> Option<[f64; 3]> {
        let point = self.points[self.at(column, row)];
        (!point[2].is_nan()).then_some(point)
    }

    /// What a cell is; one round the plane's box is as it was scanned.
    fn place(&self, column: usize, row: usize) -> Place {
        match (
            column.checked_sub(self.margin),
            row.checked_sub(self.margin),
        ) {
            (Some(column), Some(row)) if column < self.inner[0] && row < self.inner[1] => {
                self.cover.at(column, row)
            }
            _ => Place::Clear,
        }
    }

    /// The gap of `rect`, over the cell given: the farthest a place of it
    /// lies from a kept point at most `window` cells away, and the most any
    /// lies from one in space; `None` where that passes the spacing.
    fn gap(&self, (column, row): (usize, usize), rect: Rect, window: usize) -> Option<(f64, f64)> {
        let mut gap: Option<(f64, f64)> = None;
        for (column, row) in self.around(column, row, window) {
            let Some([u, v, off]) = self.point(column, row) else {
                continue;
            };
            let far = rect.far([u, v]);
            if far <= self.spacing {
                let away = far.hypot(off);
                gap = Some(gap.map_or((far, away), |(least, nearest)| {
                    (least.min(far), nearest.min(away))
                }));
            }
        }
        gap
    }
}

impl Plane {
    /// Lays the cells and stands the index's points over them.
    fn cells(
        &self,
        index: &ScanIndex,
        solid: &Solid,
        direction: Vector,
        (reach, spacing): (f64, f64),
    ) -> Result<(Cells, Option<memory::Admission>), PointCloudError> {
        let size = spacing / CELLS;
        let count = |length: f64| (length / size - 1e-9).ceil().max(1.0);
        let wide = [0, 1].map(|axis| count(self.high[axis] - self.low[axis]));
        let margin = count(reach) + 1.0;
        let all = (wide[0] + 2.0 * margin) * (wide[1] + 2.0 * margin);
        if all > MOST_CELLS {
            return Err(PointCloudError::Unavailable(message!(
                "a surface of the body {width:.1} m by {height:.1} m needs too many places at a spacing of {spacing} m",
                width = self.high[0] - self.low[0],
                height = self.high[1] - self.low[1],
                spacing
            )));
        }
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        // Whole, positive and below `MOST_CELLS`.
        let (inner, margin, all) = (
            wide.map(|cells| cells as usize),
            margin as usize,
            all as usize,
        );
        let admission = memory::admit(all as u64 * CELL_BYTES).map_err(|over| {
            PointCloudError::Unavailable(message!(
                "a surface of the body was not compared at a spacing of {spacing} m: {over}",
                spacing,
                over
            ))
        })?;
        let outer = inner.map(|cells| cells + 2 * margin);
        let grid = Grid {
            low: self.low,
            size,
            count: inner,
        };
        let mut cells = Cells {
            size,
            low: self.low,
            margin,
            inner,
            outer,
            points: vec![[f64::NAN; 3]; all],
            spacing,
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            window: CELLS as usize + 1,
            cover: Cover::of(solid, self, direction, 2.0 * reach, grid),
        };
        // The box, in the index's coordinates, round the slab over the cells.
        #[allow(clippy::cast_precision_loss)]
        let grow = margin as f64 * size;
        let far = [0, 1].map(|axis| {
            #[allow(clippy::cast_precision_loss)]
            let end = (inner[axis] as f64).mul_add(size, self.low[axis]);
            (self.low[axis] - grow, end + grow)
        });
        let (mut low, mut high) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        for corner in 0..8 {
            let pick = |bit: usize, (low, high): (f64, f64)| {
                if corner >> bit & 1 == 0 { low } else { high }
            };
            let at = [pick(0, far[0]), pick(1, far[1]), pick(2, (-reach, reach))];
            for axis in 0..3 {
                let part = solid.origin[axis]
                    + self.origin[axis]
                    + (0..3).map(|i| at[i] * self.axes[i][axis]).sum::<f64>();
                low[axis] = low[axis].min(part);
                high[axis] = high[axis].max(part);
            }
        }
        index.visit(
            (low, high),
            |middle, corner| {
                let [u, v, off] = self.local(sub(middle, solid.origin));
                off.abs() <= reach + corner
                    && (far[0].0 - corner..=far[0].1 + corner).contains(&u)
                    && (far[1].0 - corner..=far[1].1 + corner).contains(&v)
            },
            |points| {
                for point in points {
                    let at = self.local(sub(point, solid.origin));
                    if at[2].abs() > reach {
                        continue;
                    }
                    let place = [0, 1].map(|axis| ((at[axis] - far[axis].0) / size).floor());
                    #[allow(clippy::cast_precision_loss)]
                    let inside =
                        (0..2).all(|axis| place[axis] >= 0.0 && place[axis] < outer[axis] as f64);
                    if !inside {
                        continue;
                    }
                    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                    let [column, row] = place.map(|cell| cell as usize);
                    if cells.place(column, row) != Place::Clear {
                        continue;
                    }
                    let slot = cells.at(column, row);
                    let kept = &mut cells.points[slot];
                    if kept[2].is_nan() || nearer(at, *kept) {
                        *kept = at;
                    }
                }
            },
        );
        Ok((cells, admission))
    }

    /// Adds how the plane lies to the scanned surface to `sum`.
    fn compare(
        &self,
        index: &ScanIndex,
        solid: &Solid,
        direction: Vector,
        (reach, spacing): (f64, f64),
        sum: &mut Sum,
    ) -> Result<(), PointCloudError> {
        let (cells, _admission) = self.cells(index, solid, direction, (reach, spacing))?;
        let areas = self.areas(&cells);
        let whole = cells.size * cells.size;
        let error = index.error();
        let body = solid.deviation + self.off;
        // Whole cells of the plane, by how far off their middle seems.
        let mut places: Vec<(f64, usize, usize)> = Vec::new();
        for row in 0..cells.inner[1] {
            for column in 0..cells.inner[0] {
                let area = areas[row * cells.inner[0] + column];
                if area <= whole * 1e-12 {
                    continue;
                }
                let (column, row) = (column + cells.margin, row + cells.margin);
                match cells.place(column, row) {
                    Place::Within => continue,
                    Place::Unsure => {
                        sum.area += area;
                        sum.all = false;
                        sum.none = false;
                        continue;
                    }
                    Place::Clear => {}
                }
                sum.clear = true;
                sum.area += area;
                let mut rect = cells.rect(column, row);
                // What of the cell lies past the plane's box is none of it.
                for axis in 0..2 {
                    rect.high[axis] = rect.high[axis].min(self.high[axis]);
                }
                // The side's bound is its worst cell's: one no worse than
                // that by the points close by needs no closer look.
                let close = cells
                    .gap((column, row), rect, 1)
                    .filter(|(_, away)| away + error + body <= sum.upper);
                let gap = close.or_else(|| cells.gap((column, row), rect, cells.window));
                if let Some((_, away)) = gap {
                    sum.sampled += area;
                    sum.none = false;
                    sum.upper = sum.upper.max(away + error + body);
                    if area >= whole * (1.0 - 1e-9) {
                        places.push((away, column, row));
                    }
                    continue;
                }
                sum.all = false;
                let empty = cells
                    .around(column, row, cells.window)
                    .filter(|(column, row)| cells.point(*column, *row).is_some())
                    .all(|(column, row)| cells.rect(column, row).apart(&rect) > spacing);
                if empty {
                    sum.unsampled += area;
                } else {
                    sum.none = false;
                }
            }
        }
        if let Some(depth) = cells.cover.depth {
            sum.depth = Some(sum.depth.map_or(depth, |nearest| nearest.min(depth)));
        }
        // Any places give a lower bound; those that seem farthest off give
        // the best. The order is of the numbers, then of the cells.
        let spread = places.len().div_ceil(PLACES).max(1);
        let mut looked: Vec<(f64, usize, usize)> = places.iter().step_by(spread).copied().collect();
        places.sort_unstable_by(|a, b| {
            b.0.total_cmp(&a.0)
                .then_with(|| (a.2, a.1).cmp(&(b.2, b.1)))
        });
        looked.extend(places.iter().take(PLACES));
        let mut gaps: Vec<f32> = vec![f32::NAN; cells.points.len()];
        for (away, column, row) in looked {
            // The most this place can give.
            if away - error - body > sum.lower {
                let lower = below(&cells, &mut gaps, (away, column, row), (reach, error));
                sum.lower = sum.lower.max(lower - body);
            }
        }
        Ok(())
    }

    /// The area of the plane in each cell of its box.
    fn areas(&self, cells: &Cells) -> Vec<f64> {
        let mut areas = vec![0.0; cells.inner[0] * cells.inner[1]];
        for triangle in &self.triangles {
            let ends = |axis: usize| {
                let (low, high) = triangle
                    .iter()
                    .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), corner| {
                        (low.min(corner[axis]), high.max(corner[axis]))
                    });
                let place = |at: f64| ((at - self.low[axis]) / cells.size).floor().max(0.0);
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                (
                    place(low) as usize,
                    (place(high) as usize + 1).min(cells.inner[axis]),
                )
            };
            let (columns, rows) = (ends(0), ends(1));
            for row in rows.0..rows.1 {
                let rect = cells.rect(cells.margin, row + cells.margin);
                // The triangle's part in the row, then in each cell of it.
                let mut band = triangle.to_vec();
                clip(&mut band, 1, rect.low[1], 1.0);
                clip(&mut band, 1, rect.high[1], -1.0);
                if band.len() < 3 {
                    continue;
                }
                for column in columns.0..columns.1 {
                    let rect = cells.rect(column + cells.margin, row + cells.margin);
                    let mut part = band.clone();
                    clip(&mut part, 0, rect.low[0], 1.0);
                    clip(&mut part, 0, rect.high[0], -1.0);
                    areas[row * cells.inner[0] + column] += area(&part);
                }
            }
        }
        areas
    }
}

/// How far the middle of a cell of the plane surely lies from any scanned
/// surface (the module's *Below*). A point lies at most `away` from it.
fn below(
    cells: &Cells,
    gaps: &mut [f32],
    (away, column, row): (f64, usize, usize),
    (reach, error): (f64, f64),
) -> f64 {
    let rect = cells.rect(column, row);
    let middle = [0, 1].map(|axis| f64::midpoint(rect.low[axis], rect.high[axis]));
    // Every cell a point nearer than `away` may stand over.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // At most the margin.
    let wide = (away.min(reach) / cells.size + 0.5).ceil() as usize;
    // The nearest a point lies: one in a cell lies no nearer the plane than
    // the one kept, wherever it stands over the cell.
    let mut point = reach;
    for (c, r) in cells.around(column, row, wide) {
        if let Some([.., off]) = cells.point(c, r) {
            point = point.min(cells.rect(c, r).near(middle).hypot(off));
        }
    }
    let mut least = point;
    for (c, r) in cells.around(column, row, wide) {
        let rect = cells.rect(c, r);
        let along = rect.near(middle);
        if along >= least {
            continue;
        }
        let slot = cells.at(c, r);
        // What is over a place that is not the side's alone was not kept.
        if cells.place(c, r) != Place::Clear {
            gaps[slot] = f32::INFINITY;
        }
        if gaps[slot].is_nan() {
            // Rounded up; an unsampled cell has no bound.
            #[allow(clippy::cast_possible_truncation)]
            let gap = cells
                .gap((c, r), rect, cells.window)
                .map_or(f32::INFINITY, |(gap, _)| (gap as f32).next_up());
            gaps[slot] = gap;
        }
        let there = SQRT_2.mul_add(-f64::from(gaps[slot]), point) - error;
        least = least.min(along.max(there));
    }
    least
}

/// Whether `first` is kept before `second`: nearer the plane, or as near and
/// first by its coordinates, so the points' order does not matter.
fn nearer(first: Vector, second: Vector) -> bool {
    first[2]
        .abs()
        .total_cmp(&second[2].abs())
        .then_with(|| first[0].total_cmp(&second[0]))
        .then_with(|| first[1].total_cmp(&second[1]))
        .then_with(|| first[2].total_cmp(&second[2]))
        .is_lt()
}

/// Cuts `polygon` at `at` along `axis`, keeping what lies on the side `way`
/// points to.
pub(crate) fn clip(polygon: &mut Vec<[f64; 2]>, axis: usize, at: f64, way: f64) {
    let inside = |corner: &[f64; 2]| (corner[axis] - at) * way >= 0.0;
    if polygon.iter().all(inside) {
        return;
    }
    let mut kept = Vec::with_capacity(polygon.len() + 1);
    for (index, from) in polygon.iter().enumerate() {
        let to = &polygon[(index + 1) % polygon.len()];
        if inside(from) {
            kept.push(*from);
        }
        if inside(from) != inside(to) {
            let part = (at - from[axis]) / (to[axis] - from[axis]);
            let mut cut = [0, 1].map(|i| (to[i] - from[i]).mul_add(part, from[i]));
            cut[axis] = at;
            kept.push(cut);
        }
    }
    *polygon = kept;
}

pub(crate) fn area(polygon: &[[f64; 2]]) -> f64 {
    let Some(first) = polygon.first() else {
        return 0.0;
    };
    polygon
        .windows(2)
        .map(|pair| {
            let [a, b] = [0, 1].map(|i| [pair[i][0] - first[0], pair[i][1] - first[1]]);
            a[0] * b[1] - a[1] * b[0]
        })
        .sum::<f64>()
        .abs()
        / 2.0
}
