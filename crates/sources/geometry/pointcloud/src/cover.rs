//! Which places of a side a scan can speak for.
//!
//! A point within the reach of a side is taken for a point of it. That holds
//! only where no surface facing the other way stands within twice the reach
//! over the same place: there the point may be of either. Such a place is
//! *unsure*, and only it: the rest of a wall whose end is cut at a slant, or
//! that carries a thin lip, is compared as if it had none.
//!
//! A surface at 45 degrees beside others that face the side is unsure
//! throughout (`side.rs`).
//!
//! A body may be made of parts that touch, as a wall of its layers is. Where a
//! surface of one part lies on a surface of another facing the other way, both
//! are within the body: neither can be scanned, so the place is *within* and
//! no part of the side, and the pair stands in the way of no other surface.
//! Surfaces are taken to touch up to [`TOUCH`]: nothing looks into a gap of
//! that width.
//!
//! The plane is halved until a rectangle of its cells is all of one kind.
//! What is still mixed at a single cell is unsure, which claims nothing.

use std::f64::consts::FRAC_1_SQRT_2;

use crate::side::{Plane, area, clip};
use crate::solid::Solid;
use crate::triangle::{Vector, cross, dot, sub, unit};

/// How far apart two surfaces that touch may lie.
const TOUCH: f64 = 1e-3;
/// The share of a rectangle that is none of it: clipped areas are right to
/// far less.
const NONE: f64 = 1e-6;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Place {
    /// A point here is of this side.
    Clear,
    /// A point here may be of a surface facing another way.
    Unsure,
    /// Another part of the body lies on the surface here.
    Within,
}

/// The cells of a plane's box: where it starts, a cell's width, and how many
/// columns and rows.
#[derive(Clone, Copy)]
pub(crate) struct Grid {
    pub(crate) low: [f64; 2],
    pub(crate) size: f64,
    pub(crate) count: [usize; 2],
}

/// What each cell of a plane is.
pub(crate) struct Cover {
    wide: usize,
    /// Empty where every cell is clear.
    places: Vec<Place>,
    /// How near the nearest surface in the way comes.
    pub(crate) depth: Option<f64>,
}

/// A triangle in the plane's coordinates, and whether it faces as the side
/// does.
struct Sheet {
    corners: [Vector; 3],
    along: bool,
}

/// What of a sheet lies over a rectangle.
struct Piece {
    area: f64,
    /// Off the plane.
    low: f64,
    high: f64,
    along: bool,
}

impl Cover {
    pub(crate) fn of(
        solid: &Solid,
        plane: &Plane,
        direction: Vector,
        limit: f64,
        grid: Grid,
    ) -> Self {
        if plane.slanted {
            return Self {
                wide: grid.count[0],
                places: vec![Place::Unsure; grid.count[0] * grid.count[1]],
                depth: None,
            };
        }
        let sheets: Vec<Sheet> = solid
            .triangles
            .iter()
            .filter_map(|triangle| {
                let [a, b, c] = *triangle;
                let facing = dot(unit(cross(sub(b, a), sub(c, a)))?, direction);
                let corners = triangle.map(|corner| plane.local(corner));
                let near = corners.iter().any(|corner| corner[2] < limit)
                    && corners.iter().any(|corner| corner[2] > -limit);
                (near && facing.abs() >= FRAC_1_SQRT_2 - 1e-9).then_some(Sheet {
                    corners,
                    along: facing > 0.0,
                })
            })
            .collect();
        let mut cover = Self {
            wide: grid.count[0],
            places: Vec::new(),
            depth: None,
        };
        let all: Vec<&Sheet> = sheets.iter().collect();
        cover.split(&all, plane, limit, grid, ([0, 0], grid.count));
        cover
    }

    pub(crate) fn at(&self, column: usize, row: usize) -> Place {
        self.places
            .get(row * self.wide + column)
            .copied()
            .unwrap_or(Place::Clear)
    }

    /// Whether another part of the body lies on all of the plane.
    pub(crate) fn all_within(&self) -> bool {
        !self.places.is_empty() && self.places.iter().all(|place| *place == Place::Within)
    }

    /// Tells the cells `from..to`, halving them where they differ.
    fn split(
        &mut self,
        sheets: &[&Sheet],
        plane: &Plane,
        limit: f64,
        grid: Grid,
        (from, to): ([usize; 2], [usize; 2]),
    ) {
        #[allow(clippy::cast_precision_loss)] // Far fewer cells than 2^52.
        let edge = |axis: usize, cell: usize| {
            (cell as f64)
                .mul_add(grid.size, grid.low[axis])
                .min(plane.high[axis])
        };
        let low = [edge(0, from[0]), edge(1, from[1])];
        let high = [edge(0, to[0]), edge(1, to[1])];
        let size = (high[0] - low[0]) * (high[1] - low[1]);
        let (mut over, mut pieces) = (Vec::new(), Vec::new());
        for sheet in sheets {
            if let Some(piece) = sheet.over(low, high)
                && piece.area > NONE * size
                && piece.low < limit
                && piece.high > -limit
            {
                over.push(*sheet);
                pieces.push(piece);
            }
        }
        if pieces.iter().all(|piece| piece.along) {
            return;
        }
        let whole = |pieces: &[&Piece]| {
            let share = pieces.iter().map(|piece| piece.area).sum::<f64>() / size;
            (share - 1.0).abs() <= NONE
        };
        // Whether the surfaces at a height, facing this way and the other,
        // both cover the rectangle.
        let touched = |height: f64| {
            [true, false].into_iter().all(|along| {
                let there: Vec<&Piece> = pieces
                    .iter()
                    .filter(|piece| {
                        piece.along == along
                            && (piece.low - height).abs() <= TOUCH
                            && (piece.high - height).abs() <= TOUCH
                    })
                    .collect();
                whole(&there)
            })
        };
        let kind = if touched(0.0) {
            Some(Place::Within)
        } else {
            let left: Vec<&Piece> = pieces
                .iter()
                .filter(|piece| !piece.along && !touched(f64::midpoint(piece.low, piece.high)))
                .collect();
            let inside = |piece: &&&Piece| piece.low > -limit && piece.high < limit;
            if left.is_empty() {
                Some(Place::Clear)
            } else if (to[0] - from[0] == 1 && to[1] - from[1] == 1)
                || left
                    .iter()
                    .filter(inside)
                    .any(|piece| (piece.area / size - 1.0).abs() <= NONE)
            {
                let depth = left
                    .iter()
                    .map(|piece| {
                        if piece.low > 0.0 {
                            piece.low
                        } else {
                            (-piece.high).max(0.0)
                        }
                    })
                    .fold(f64::INFINITY, f64::min);
                self.depth = Some(self.depth.map_or(depth, |nearest| nearest.min(depth)));
                Some(Place::Unsure)
            } else {
                None
            }
        };
        match kind {
            Some(Place::Clear) => {}
            Some(kind) => {
                if self.places.is_empty() {
                    self.places = vec![Place::Clear; grid.count[0] * grid.count[1]];
                }
                for row in from[1]..to[1] {
                    self.places[row * self.wide + from[0]..row * self.wide + to[0]].fill(kind);
                }
            }
            None => {
                let axis = usize::from(to[1] - from[1] > to[0] - from[0]);
                let middle = from[axis].midpoint(to[axis]);
                let (mut until, mut since) = (to, from);
                until[axis] = middle;
                since[axis] = middle;
                self.split(&over, plane, limit, grid, (from, until));
                self.split(&over, plane, limit, grid, (since, to));
            }
        }
    }
}

impl Sheet {
    fn over(&self, low: [f64; 2], high: [f64; 2]) -> Option<Piece> {
        let apart = (0..2).any(|axis| {
            self.corners.iter().all(|corner| corner[axis] <= low[axis])
                || self.corners.iter().all(|corner| corner[axis] >= high[axis])
        });
        if apart {
            return None;
        }
        let [a, b, c] = self.corners;
        let mut shape: Vec<[f64; 2]> = self.corners.map(|[u, v, _]| [u, v]).to_vec();
        for axis in 0..2 {
            clip(&mut shape, axis, low[axis], 1.0);
            clip(&mut shape, axis, high[axis], -1.0);
        }
        // The triangle's height over a place of the plane.
        let normal = cross(sub(b, a), sub(c, a));
        let (mut least, mut most) = (f64::INFINITY, f64::NEG_INFINITY);
        for [u, v] in &shape {
            let height = a[2] - (normal[0] * (u - a[0]) + normal[1] * (v - a[1])) / normal[2];
            // One seen from its edge has no height; it also has no area.
            if height.is_finite() {
                least = least.min(height);
                most = most.max(height);
            }
        }
        (shape.len() > 2 && least <= most).then(|| Piece {
            area: area(&shape),
            low: least,
            high: most,
            along: self.along,
        })
    }
}
