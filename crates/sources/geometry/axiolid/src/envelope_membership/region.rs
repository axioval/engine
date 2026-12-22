//! The plan region bounding objects cover, as far as it is known.
//!
//! A [`Region`] is a union of footprints with its outline indexed, so
//! whether a small shape lies inside, outside or at the outline is read from
//! the segments beside it. A [`Plan`] is a region known everywhere but
//! within the shapes in `open`, with the part of it that is certain.

use axiolid_core::{Aabb, Point2, Point3};
use axiolid_overlay::{Polygon, Ring};
use axiolid_spatial::{Bvh, SpatialItem};

use crate::planar::{ring_area, ring_segments};

/// A plan segment.
pub(super) type Segment = (Point2, Point2);

/// Where a closed shape lies in a region.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Place {
    /// In its interior, clear of its outline.
    Inside,
    /// Apart from it, clear of its outline.
    Outside,
    /// Not clear of its outline.
    Edge,
}

/// The closed plan box of `points`, which must not be empty.
pub(super) fn plan_box(points: impl IntoIterator<Item = Point2>) -> Option<Aabb> {
    points
        .into_iter()
        .fold(None, |bounds: Option<Aabb>, point| {
            let point = Point3::new(point.x, point.y, 0.0);
            Some(bounds.map_or(Aabb::from_point(point), |bounds| Aabb {
                min: bounds.min.min(point),
                max: bounds.max.max(point),
            }))
        })
}

/// `bounds` grown by `reach` on every side.
pub(super) fn grown(bounds: Aabb, reach: f64) -> Aabb {
    let reach = Point3::new(reach, reach, reach) - Point3::ZERO;
    Aabb {
        min: bounds.min - reach,
        max: bounds.max + reach,
    }
}

/// Whether two plan boxes meet.
pub(super) fn meet(a: &Aabb, b: &Aabb) -> bool {
    a.min.x <= b.max.x && b.min.x <= a.max.x && a.min.y <= b.max.y && b.min.y <= a.max.y
}

fn cross(o: Point2, p: Point2, q: Point2) -> f64 {
    (p - o).perp_dot(q - o)
}

/// The point of segment `s`-`e` nearest to `p`.
fn nearest_on(p: Point2, (s, e): Segment) -> Point2 {
    let along = e - s;
    let length = along.dot(along);
    let t = if length > 0.0 {
        ((p - s).dot(along) / length).clamp(0.0, 1.0)
    } else {
        0.0
    };
    s + along * t
}

/// Shortest distance between two plan segments, and a point of `b` at it.
pub(super) fn segment_distance(a: Segment, b: Segment) -> (f64, Point2) {
    let (d1, d2) = (cross(b.0, b.1, a.0), cross(b.0, b.1, a.1));
    let (d3, d4) = (cross(a.0, a.1, b.0), cross(a.0, a.1, b.1));
    if d1 * d2 < 0.0 && d3 * d4 < 0.0 {
        return (0.0, b.0 + (b.1 - b.0) * (d3 / (d3 - d4)));
    }
    let to = |p: Point2, segment: Segment| {
        let q = nearest_on(p, segment);
        ((q - p).length(), q)
    };
    let mut best = to(a.0, b);
    for candidate in [to(a.1, b), (to(b.0, a).0, b.0), (to(b.1, a).0, b.1)] {
        if candidate.0 < best.0 {
            best = candidate;
        }
    }
    best
}

/// The edges of a closed shape: a triangle, a rectangle, a segment or a
/// point.
pub(super) fn edges(shape: &[Point2]) -> impl Iterator<Item = Segment> + '_ {
    (0..shape.len()).map(|i| (shape[i], shape[(i + 1) % shape.len()]))
}

/// Whether the closed convex `shape` holds `p`; never for a shape without
/// area, whose edges are all of it.
fn holds(shape: &[Point2], p: Point2) -> bool {
    let sides = || edges(shape).map(|(a, b)| cross(a, b, p));
    shape.len() > 2
        && edges(shape).any(|(a, b)| cross(shape[0], a, b) != 0.0)
        && (sides().all(|side| side >= 0.0) || sides().all(|side| side <= 0.0))
}

/// Shortest distance between two closed convex shapes.
pub(super) fn shape_distance(a: &[Point2], b: &[Point2]) -> f64 {
    if b.first().is_some_and(|p| holds(a, *p)) || a.first().is_some_and(|p| holds(b, *p)) {
        return 0.0;
    }
    edges(a)
        .flat_map(|first| edges(b).map(move |second| segment_distance(first, second).0))
        .fold(f64::INFINITY, f64::min)
}

/// The items of `index` whose box comes within `reach` of `bounds`.
pub(super) fn hits<K: Copy>(
    index: &Bvh<K>,
    bounds: Aabb,
    reach: f64,
) -> impl Iterator<Item = K> + '_ {
    let mut found = Vec::new();
    index.query_aabb(&grown(bounds, reach), &mut found);
    found
        .into_iter()
        .filter_map(|hit| index.item(hit).map(|item| item.key))
}

/// The signed area of `ring` inside the counter-clockwise `triangle`.
///
/// Clipping a ring to a convex window may join its pieces along the
/// window's edges, there and back, which adds no area; so the sum is the
/// area however often the ring leaves the triangle.
fn clipped_area(ring: &Ring, triangle: [Point2; 3]) -> f64 {
    let mut points = ring.points.clone();
    for (a, b) in edges(&triangle) {
        let mut kept = Vec::with_capacity(points.len() + 4);
        for (index, &p) in points.iter().enumerate() {
            let q = points[(index + 1) % points.len()];
            let (at_p, at_q) = (cross(a, b, p), cross(a, b, q));
            if at_p >= 0.0 {
                kept.push(p);
            }
            if (at_p > 0.0 && at_q < 0.0) || (at_p < 0.0 && at_q > 0.0) {
                kept.push(p + (q - p) * (at_p / (at_p - at_q)));
            }
        }
        points = kept;
        if points.len() < 3 {
            return 0.0;
        }
    }
    ring_area(&Ring { points })
}

/// A union of footprints: disjoint polygons, holes and all.
pub(super) struct Region {
    pub(super) polygons: Vec<Polygon>,
    boxes: Vec<Option<Aabb>>,
    outline: Vec<Segment>,
    index: Bvh<usize>,
}

impl Region {
    pub(super) fn new(polygons: Vec<Polygon>) -> Self {
        let outline: Vec<Segment> = polygons
            .iter()
            .flat_map(|polygon| std::iter::once(&polygon.outer).chain(&polygon.holes))
            .flat_map(ring_segments)
            .collect();
        let index = Bvh::build(
            outline
                .iter()
                .enumerate()
                .filter_map(|(key, &(a, b))| Some(SpatialItem::new(key, plan_box([a, b])?))),
        );
        Self {
            boxes: polygons
                .iter()
                .map(|polygon| plan_box(polygon.outer.points.iter().copied()))
                .collect(),
            polygons,
            outline,
            index,
        }
    }

    /// The outline's segments whose box comes within `reach` of `bounds`.
    pub(super) fn outline_near(
        &self,
        bounds: Aabb,
        reach: f64,
    ) -> impl Iterator<Item = Segment> + '_ {
        hits(&self.index, bounds, reach).map(|key| self.outline[key])
    }

    /// Where the closed convex `shape` lies, clear of the outline by more
    /// than `margin` or at its edge.
    pub(super) fn place(&self, shape: &[Point2], margin: f64) -> Place {
        let Some(bounds) = plan_box(shape.iter().copied()) else {
            return Place::Outside;
        };
        if self
            .outline_near(bounds, margin)
            .any(|(a, b)| shape_distance(shape, &[a, b]) <= margin)
        {
            return Place::Edge;
        }
        // Clear of the outline, the whole shape lies on the side its first
        // corner does: a ray to the east crosses the outline an odd number
        // of times from inside.
        let p = shape[0];
        let ray = Aabb {
            min: Point3::new(p.x, p.y, 0.0),
            max: Point3::new(f64::MAX, p.y, 0.0),
        };
        let crossings = hits(&self.index, ray, 0.0)
            .filter(|&key| {
                let (a, b) = self.outline[key];
                (a.y > p.y) != (b.y > p.y) && (cross(a, b, p) > 0.0) == (b.y > a.y)
            })
            .count();
        if crossings % 2 == 1 {
            Place::Inside
        } else {
            Place::Outside
        }
    }

    /// Whether every edge of `shape` runs within `reach` of the outline, or
    /// the shape lies inside: covering it too would move nothing further.
    ///
    /// An outline segment both of whose ends lie within `reach` of an
    /// edge's line stays so between them, so it accounts for the stretch of
    /// the edge beside it; the stretches must leave no gap wider than
    /// `reach`.
    pub(super) fn hugs(&self, shape: &[Point2], reach: f64) -> bool {
        let Some(bounds) = plan_box(shape.iter().copied()) else {
            return true;
        };
        if self.place(shape, 0.0) == Place::Inside {
            return true;
        }
        let near: Vec<Segment> = self.outline_near(bounds, reach).collect();
        edges(shape).all(|(a, b)| {
            let length = (b - a).length();
            if length <= reach {
                return near
                    .iter()
                    .any(|&segment| segment_distance((a, b), segment).0 <= reach);
            }
            let along = (b - a) * (1.0 / length);
            let mut beside: Vec<(f64, f64)> = near
                .iter()
                .filter(|(s, e)| {
                    along.perp_dot(*s - a).abs() <= reach && along.perp_dot(*e - a).abs() <= reach
                })
                .map(|(s, e)| {
                    let (s, e) = (along.dot(*s - a), along.dot(*e - a));
                    (s.min(e), s.max(e))
                })
                .collect();
            beside.sort_by(|a, b| a.0.total_cmp(&b.0));
            let end = beside.iter().fold(0.0_f64, |end, &(from, to)| {
                if from <= end + reach {
                    end.max(to)
                } else {
                    end
                }
            });
            end + reach >= length
        })
    }

    /// The area of the counter-clockwise `triangle` the region covers.
    pub(super) fn covered_area(&self, triangle: [Point2; 3]) -> f64 {
        let Some(bounds) = plan_box(triangle) else {
            return 0.0;
        };
        self.polygons
            .iter()
            .zip(&self.boxes)
            .filter(|(_, held)| held.as_ref().is_some_and(|held| meet(held, &bounds)))
            .map(|(polygon, _)| {
                let within = |ring: &Ring| clipped_area(ring, triangle).abs();
                within(&polygon.outer) - polygon.holes.iter().map(within).sum::<f64>()
            })
            .sum::<f64>()
            .max(0.0)
    }
}

/// A closed convex shape within `radius` of which the region is not known,
/// because of the bounding object `by`.
#[derive(Clone, Debug)]
pub(super) struct Open {
    pub(super) shape: Vec<Point2>,
    pub(super) radius: f64,
    pub(super) by: usize,
}

/// The region bounding objects cover: `shown` everywhere but within the
/// `open` shapes, and `certain` at least.
pub(super) struct Plan {
    pub(super) shown: Region,
    /// The part surely covered, where it is not all of `shown`.
    certain: Option<Region>,
    open: Vec<Open>,
    index: Bvh<usize>,
}

impl Plan {
    pub(super) fn new(shown: Region, certain: Option<Region>, open: Vec<Open>) -> Self {
        let index = Bvh::build(open.iter().enumerate().filter_map(|(key, open)| {
            let bounds = plan_box(open.shape.iter().copied())?;
            Some(SpatialItem::new(key, grown(bounds, open.radius)))
        }));
        Self {
            shown,
            certain,
            open,
            index,
        }
    }

    pub(super) fn certain(&self) -> &Region {
        self.certain.as_ref().unwrap_or(&self.shown)
    }

    /// The open shapes whose reach comes within `margin` of the closed
    /// convex `shape`.
    pub(super) fn open_near<'a>(
        &'a self,
        shape: &'a [Point2],
        margin: f64,
    ) -> impl Iterator<Item = &'a Open> + 'a {
        plan_box(shape.iter().copied())
            .into_iter()
            .flat_map(move |bounds| hits(&self.index, bounds, margin))
            .map(|key| &self.open[key])
            .filter(move |open| shape_distance(shape, &open.shape) <= open.radius + margin)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ring(points: &[(f64, f64)]) -> Ring {
        Ring {
            points: points.iter().map(|&(x, y)| Point2::new(x, y)).collect(),
        }
    }

    /// A square ring with a square hole.
    fn court() -> Region {
        Region::new(vec![Polygon {
            outer: ring(&[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)]),
            holes: vec![ring(&[(4.0, 4.0), (4.0, 6.0), (6.0, 6.0), (6.0, 4.0)])],
        }])
    }

    #[test]
    fn a_shape_is_placed_by_the_outline_beside_it() {
        let court = court();
        let point = |x, y| court.place(&[Point2::new(x, y)], 1e-6);
        assert_eq!(point(2.0, 5.0), Place::Inside);
        assert_eq!(point(5.0, 5.0), Place::Outside, "in the court");
        assert_eq!(point(-1.0, 5.0), Place::Outside);
        // Level with corners of both rings.
        assert_eq!(point(2.0, 4.0), Place::Inside);
        assert_eq!(point(-1.0, 0.0), Place::Outside);
        assert_eq!(point(4.0, 5.0), Place::Edge);
        // A triangle around the whole court meets no edge with its own.
        let around = [(1.0, 1.0), (9.0, 1.0), (5.0, 9.9)].map(|(x, y)| Point2::new(x, y));
        assert_eq!(court.place(&around, 1e-6), Place::Edge);
    }

    /// The covered part of a triangle is measured whole, where the ring
    /// leaves the triangle more than once and where a hole lies in it.
    #[test]
    fn the_covered_area_of_a_triangle_leaves_holes_out() {
        let triangle = |points: [(f64, f64); 3]| points.map(|(x, y)| Point2::new(x, y));
        let around = triangle([(-20.0, -10.0), (30.0, -10.0), (5.0, 60.0)]);
        assert!((court().covered_area(around) - 96.0).abs() < 1e-9);
        let comb = Region::new(vec![Polygon {
            outer: ring(&[
                (0.0, 0.0),
                (5.0, 0.0),
                (5.0, 4.0),
                (4.0, 4.0),
                (4.0, 1.0),
                (1.0, 1.0),
                (1.0, 4.0),
                (0.0, 4.0),
            ]),
            holes: Vec::new(),
        }]);
        // Above y = 2 only the two teeth are left, 1 m wide each.
        let above = triangle([(-50.0, 2.0), (50.0, 2.0), (0.0, 500.0)]);
        assert!((comb.covered_area(above) - 4.0).abs() < 1e-9);
    }
}
