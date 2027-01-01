//! How narrow the way over a surface is
//! ([`axioval_engine::DrivingService::narrow_ways`], #633).
//!
//! The free plan of the surface is its driven faces, joined with those it
//! goes on in, less what the obstacles occupy in the band above them, as
//! [`crate::driving`] builds its ground. [`shape`] takes that plan apart.
//!
//! What is not known exactly is held from both sides: tessellated bodies
//! grown and shrunk by their deviation, door leaves by the polygons around
//! and within what they sweep, bodies known only by a bound with it and
//! without. The way is measured in the least and in the greatest free plan,
//! and once more for every set of the objects that may or may not stand in
//! it; what is told holds all of the answers. The widest way between two
//! places is never narrower in a greater plan, so where both plans have a
//! place, its true width lies between theirs.

pub(crate) mod shape;

use std::sync::Arc;

use axiolid_core::{Point2, Tolerance, Vec2};
use axiolid_overlay::{MorphologyMode, Region};
use axioval_engine::{NarrowPlace, NarrowWayRequest, NarrowWays, SweptDoor};
use axioval_ir::{Evidence, ObjectId};

use crate::driving::{
    AxiolidDrivingService, JOINT, Surface, about_all, area, heights, meets, moved_extent, named,
};
use crate::free_space::{
    Measuring, Near, Occupied, swept_rings, within_bounds, within_deviation, without_shape,
};
use crate::geometry::{NOWHERE, mesh_extent};
use crate::placement;
use crate::planar::{self, Morphology, morphology, ring_area};
use crate::walkable;
use shape::{Asked, MOST_EDGES, Place, Point, Shape};

/// What reaches no higher than this above a surface lies on it rather than
/// stands in the way, in metres.
const LYING: f64 = 1.0e-4;

/// How far apart in height two surfaces may lie where they meet and still be
/// walked on over, in metres.
pub(crate) const LEVEL: f64 = 0.05;

/// A slice of a surface no higher than twice this is level, in metres: the
/// hair a slice is cut wider by.
const LEVEL_FACE: f64 = 2.0e-6;

/// The most objects that may or may not stand in the way: every set of them
/// is measured.
const MOST_POSSIBLE: usize = 4;

/// How far a corner may lie off the line between its neighbours and be left
/// out where the plan cannot be told apart with it, in metres, tried in turn.
const HAIRS: [f64; 2] = [1.0e-5, 1.0e-4];

/// Plan areas below this are none, in square metres.
const NOTHING: f64 = 1.0e-9;

/// What one thing in the way takes: at most, and surely.
struct Taken {
    most: Region,
    surely: Region,
}

/// Everything that takes some of a way.
struct InTheWay {
    /// What surely stands in it.
    standing: Vec<Taken>,
    /// What may or may not, by object.
    possible: Vec<(ObjectId, Taken)>,
    /// Whether what each takes is known exactly.
    exact: bool,
    /// The locator suffixes naming what is not, and what was left out.
    named: String,
}

/// What a free plan was measured to be.
struct Measured {
    narrowest: (f64, f64),
    places: Vec<Place>,
    /// How far each width told may be off, in metres.
    blurred: f64,
}

fn text(error: impl std::fmt::Display) -> String {
    error.to_string()
}

fn join(a: &Region, b: &Region, tolerance: Tolerance) -> Result<Region, String> {
    if a.is_empty() {
        return Ok(b.clone());
    }
    if b.is_empty() {
        return Ok(a.clone());
    }
    planar::union(a, b, tolerance).map_err(text)
}

fn less(a: &Region, b: &Region, tolerance: Tolerance) -> Result<Region, String> {
    if a.is_empty() || b.is_empty() {
        return Ok(a.clone());
    }
    planar::difference(a, b, tolerance).map_err(text)
}

impl AxiolidDrivingService {
    pub(crate) fn measure_ways(&self, request: &NarrowWayRequest) -> Result<NarrowWays, String> {
        let tolerance = walkable::tolerance()?;
        let extent = self
            .geometry
            .mesh(&request.surface)
            .and_then(mesh_extent)
            .ok_or_else(|| self.geometry.why_no_mesh(&request.surface))?;
        let about = [extent.0[0].floor(), extent.0[1].floor()];
        let surfaces = self.surfaces(request, about, tolerance)?;
        let own = &surfaces[0];

        let mut inner = Region::empty();
        let mut outer = Region::empty();
        for surface in &surfaces {
            inner = join(&inner, &surface.inner, tolerance)?;
            for slice in &surface.slices {
                outer = join(&outer, &slice.region, tolerance)?;
            }
        }
        if surfaces.len() > 1 {
            inner = join(&inner, &seams(&surfaces, &inner, tolerance)?, tolerance)?;
            outer = join(&outer, &seams(&surfaces, &outer, tolerance)?, tolerance)?;
        }

        let exact = std::iter::once(&request.surface)
            .chain(&request.continuing)
            .all(|object| !self.geometry.is_tessellated(object));
        let InTheWay {
            standing,
            possible,
            exact: known,
            named: notes,
        } = self.in_the_way(request, &surfaces, about, tolerance)?;
        let exact = exact && known;
        for taken in &standing {
            inner = less(&inner, &taken.most, tolerance)?;
            outer = less(&outer, &taken.surely, tolerance)?;
        }

        let own_plan = shapes(&own.inner)?;
        let mut cases: Vec<Measured> = Vec::new();
        // Everything that may stand there first, nothing of it last.
        for set in (0..1_usize << possible.len()).rev() {
            let mut plans = [inner.clone(), outer.clone()];
            for (index, (_, taken)) in possible.iter().enumerate() {
                if set & (1 << index) != 0 {
                    plans[0] = less(&plans[0], &taken.most, tolerance)?;
                    plans[1] = less(&plans[1], &taken.surely, tolerance)?;
                }
            }
            // Without anything held from two sides both are one plan.
            let differ = !exact || own.slices.len() > 1 || surfaces.len() > 1;
            for plan in plans.iter().take(if differ { 2 } else { 1 }) {
                cases.push(measured(plan, &own_plan, request)?);
            }
        }
        let exact = exact && cases.iter().all(|case| case.blurred == 0.0);
        let narrowest = cases.iter().fold((f64::INFINITY, 0.0_f64), |held, case| {
            (held.0.min(case.narrowest.0), held.1.max(case.narrowest.1))
        });
        let height = |middle: Point| {
            let found = heights(own.faces.iter(), middle).fold(None::<(f64, f64)>, |held, z| {
                Some(held.map_or((z, z), |(low, high)| (low.min(z), high.max(z))))
            });
            found.unwrap_or((extent.0[2], extent.1[2]))
        };
        let places = told(&cases, request)
            .into_iter()
            .map(|mut place| {
                place.height = height(place.middle);
                place.middle = [place.middle[0] + about[0], place.middle[1] + about[1]];
                place
            })
            .collect();
        Ok(NarrowWays {
            request: request.clone(),
            narrowest,
            places,
            evidence: Evidence {
                source: request.surface.source.clone(),
                locator: format!("narrow-way:{}{notes}", request.surface),
                exact,
                witness: None,
                place: None,
            },
        })
    }

    /// What takes some of the surfaces, surely and possibly.
    fn in_the_way(
        &self,
        request: &NarrowWayRequest,
        surfaces: &[Surface],
        about: [f64; 2],
        tolerance: Tolerance,
    ) -> Result<InTheWay, String> {
        let mut way = InTheWay {
            standing: Vec::new(),
            possible: Vec::new(),
            exact: true,
            named: String::new(),
        };
        let mut found: Vec<(ObjectId, bool, Taken)> = Vec::new();
        let measuring = Measuring::over(self.geometry.clone());
        for (objects, certain) in [
            (&request.obstacles, true),
            (&request.possible_obstacles, false),
        ] {
            occupied(
                &measuring,
                (objects, certain),
                request.band,
                surfaces,
                about,
                tolerance,
                (&mut way, &mut found),
            )?;
        }
        for (doors, certain) in [(&request.swept, true), (&request.possible_swept, false)] {
            for door in doors {
                let taken = swept(door, request.band.1, surfaces, about, tolerance)?;
                if area(&taken.most) > NOTHING {
                    way.exact = false;
                    found.push((door.door().clone(), certain, taken));
                }
            }
        }
        for (door, why) in &request.unread_doors {
            if !self.stands_apart(door, request.band.1, surfaces, about)? {
                return Err(message!(
                    "how far {door} opens is unknown: {why}",
                    door,
                    why
                ));
            }
        }
        for (object, certain, taken) in found {
            if certain {
                way.standing.push(taken);
            } else {
                way.possible.push((object, taken));
            }
        }
        if way.possible.len() > MOST_POSSIBLE {
            let objects: Vec<ObjectId> =
                way.possible.into_iter().map(|(object, _)| object).collect();
            return Err(message!(
                "too much may or may not stand in the way to try every case: {objects}",
                objects = named(&objects)
            ));
        }
        Ok(way)
    }

    /// Whether `door` stands so far from the surfaces that no leaf of its may
    /// reach them, whichever way it opens.
    ///
    /// A leaf is no wider than the door's body is long in plan and turns about
    /// a point of it, and some corner of the body lies no farther than half
    /// that length from any point of it.
    fn stands_apart(
        &self,
        door: &ObjectId,
        up_to: f64,
        surfaces: &[Surface],
        about: [f64; 2],
    ) -> Result<bool, String> {
        let Some((mesh, extent)) = self
            .geometry
            .mesh(door)
            .and_then(|mesh| Some((mesh, mesh_extent(mesh)?)))
        else {
            return Ok(false);
        };
        let extent = moved_extent(&extent, about);
        let reach = 1.5 * (extent.1[0] - extent.0[0]).hypot(extent.1[1] - extent.0[1]) + JOINT;
        for slice in surfaces.iter().flat_map(|surface| &surface.slices) {
            if !meets(&slice.region, &grown(&extent, reach))
                || extent.1[2] < slice.low
                || extent.0[2] > slice.high + up_to
            {
                continue;
            }
            let near = shapes(&slice.region)?.iter().any(|shape| {
                mesh.positions
                    .iter()
                    .any(|p| shape.depth([p.x - about[0], p.y - about[1]]) >= -reach)
            });
            if near {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// The surface asked about, and those the way goes on over from it.
    fn surfaces(
        &self,
        request: &NarrowWayRequest,
        about: [f64; 2],
        tolerance: Tolerance,
    ) -> Result<Vec<Surface>, String> {
        let mut found = vec![self.surface(&request.surface, request.side, about, tolerance)?];
        if area(&found[0].inner) <= NOTHING {
            return Err(message!(
                "{surface} has no face to walk on",
                surface = request.surface
            ));
        }
        let mut left = Vec::new();
        for object in &request.continuing {
            // Read without a note where it can be told apart below.
            let extent = match self.geometry.occupied(object) {
                Some(held) if held != NOWHERE => self.geometry.extent_unnoted(object),
                _ if self.geometry.has_no_body(object) => continue,
                _ => self.geometry.mesh(object).and_then(mesh_extent),
            };
            let extent = extent.ok_or_else(|| self.geometry.why_no_mesh(object))?;
            left.push((object, moved_extent(&extent, about)));
        }
        let mut next = 0;
        while next < found.len() {
            let mut kept = Vec::new();
            for (object, extent) in left {
                let near = found[next].slices.iter().any(|slice| {
                    let grown = (
                        [extent.0[0] - 2.0 * JOINT, extent.0[1] - 2.0 * JOINT, 0.0],
                        [extent.1[0] + 2.0 * JOINT, extent.1[1] + 2.0 * JOINT, 0.0],
                    );
                    extent.0[2] <= slice.high + LEVEL
                        && slice.low - LEVEL <= extent.1[2]
                        && meets(&slice.region, &grown)
                });
                if !near {
                    kept.push((object, extent));
                    continue;
                }
                let surface = self.surface(object, request.side, about, tolerance)?;
                if joined(&found[next], &surface, tolerance)? {
                    found.push(surface);
                } else {
                    kept.push((object, extent));
                }
            }
            left = kept;
            next += 1;
        }
        // The way goes on over none of the others. Nothing more is read of
        // one that lies apart from it, so the answer holds while it does.
        let slices = found.iter().flat_map(|surface| &surface.slices);
        let region = about_all(slices, about, 2.0 * JOINT + LEVEL);
        for (object, _) in left {
            self.geometry.lies_apart(object, &region, false);
        }
        Ok(found)
    }
}

/// Adds what `objects` take of every surface in the band above it.
#[allow(clippy::too_many_arguments)] // One request's parts, once.
fn occupied(
    measuring: &Arc<Measuring>,
    (objects, certain): (&[ObjectId], bool),
    band: (f64, f64),
    surfaces: &[Surface],
    about: [f64; 2],
    tolerance: Tolerance,
    (way, found): (&mut InTheWay, &mut Vec<(ObjectId, bool, Taken)>),
) -> Result<(), String> {
    for slice in surfaces.iter().flat_map(|surface| &surface.slices) {
        let corners = || {
            slice
                .region
                .polygons()
                .iter()
                .flat_map(|polygon| &polygon.outer.points)
        };
        let least = corners().fold([f64::INFINITY; 2], |low, p| {
            [low[0].min(p.x), low[1].min(p.y)]
        });
        let most = corners().fold([f64::NEG_INFINITY; 2], |high, p| {
            [high[0].max(p.x), high[1].max(p.y)]
        });
        if least[0] > most[0] {
            continue;
        }
        // A level face is known where it is; a slope's height varies
        // over the slice as an uncertain floor's would.
        let level = f64::midpoint(slice.low, slice.high);
        let half = (slice.high - slice.low) / 2.0;
        let mut occupied = Occupied::new(true);
        measuring
            .occupy(
                objects,
                &Near {
                    room_box: (
                        [least[0] + about[0], least[1] + about[1], f64::NEG_INFINITY],
                        [most[0] + about[0], most[1] + about[1], f64::INFINITY],
                    ),
                    band: (level + band.0.max(LYING), level + band.1),
                    uncertainty: if half < LEVEL_FACE { 0.0 } else { half },
                    origin: Vec2::new(about[0], about[1]),
                },
                tolerance,
                MorphologyMode::Exact,
                &mut occupied,
            )
            .map_err(text)?;
        way.exact &= occupied.bracketed.is_empty() && occupied.bounded.is_empty();
        for note in [
            within_deviation(&occupied.bracketed),
            within_bounds(&occupied.bounded),
            without_shape(&occupied.shapeless),
        ] {
            if !way.named.contains(&note) {
                way.named.push_str(&note);
            }
        }
        for taken in occupied.taken.unwrap_or_default() {
            let here = |region: &Region| -> Result<Region, String> {
                let local = region
                    .translate(Vec2::new(-about[0], -about[1]))
                    .map_err(text)?;
                planar::intersection(&local, &slice.region, tolerance).map_err(text)
            };
            let own = Taken {
                most: here(&taken.possible)?,
                surely: here(&taken.sure)?,
            };
            if area(&own.most) <= NOTHING {
                continue;
            }
            if let Some((_, _, held)) = found
                .iter_mut()
                .find(|(object, _, _)| *object == taken.object)
            {
                held.most = join(&held.most, &own.most, tolerance)?;
                held.surely = join(&held.surely, &own.surely, tolerance)?;
            } else {
                found.push((taken.object, certain, own));
            }
        }
    }
    Ok(())
}

/// How far the middle of a place may lie from the true one, in metres: the
/// ends of a stretch as wide throughout are told this closely.
const MIDDLE: f64 = 1.0e-6;

/// What the leaves of `door` sweep of the surfaces, `up_to` above them.
fn swept(
    door: &SweptDoor,
    up_to: f64,
    surfaces: &[Surface],
    about: [f64; 2],
    tolerance: Tolerance,
) -> Result<Taken, String> {
    let mut taken = Taken {
        most: Region::empty(),
        surely: Region::empty(),
    };
    for slice in surfaces.iter().flat_map(|surface| &surface.slices) {
        let (mut within, mut around) =
            swept_rings(std::slice::from_ref(door), slice.low, slice.high + up_to);
        for point in within
            .iter_mut()
            .chain(&mut around)
            .flat_map(|ring| &mut ring.points)
        {
            *point = Point2::new(point.x - about[0], point.y - about[1]);
        }
        for (rings, held) in [(within, &mut taken.surely), (around, &mut taken.most)] {
            let swept = placement::union(&rings, tolerance).map_err(text)?;
            let swept = planar::intersection(&swept, &slice.region, tolerance).map_err(text)?;
            *held = join(held, &swept, tolerance)?;
        }
    }
    Ok(taken)
}

fn grown((low, high): &crate::geometry::Extent, by: f64) -> crate::geometry::Extent {
    (low.map(|c| c - by), high.map(|c| c + by))
}

/// Whether one surface goes on in the other: they meet in plan, a joint
/// between them at most, at the same height.
fn joined(one: &Surface, other: &Surface, tolerance: Tolerance) -> Result<bool, String> {
    for slice in &one.slices {
        for next in &other.slices {
            if slice.low > next.high + LEVEL || next.low > slice.high + LEVEL {
                continue;
            }
            let near = |region: &Region| {
                morphology(region, Morphology::DilateOuter, JOINT, tolerance).map_err(text)
            };
            let shared =
                planar::intersection(&near(&slice.region)?, &near(&next.region)?, tolerance)
                    .map_err(text)?;
            if area(&shared) > NOTHING {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

/// The joints between `surfaces`: what closing gaps of up to twice
/// [`JOINT`] adds to `whole` where two of them come that near.
fn seams(surfaces: &[Surface], whole: &Region, tolerance: Tolerance) -> Result<Region, String> {
    let near = surfaces
        .iter()
        .map(|surface| {
            morphology(
                &surface.inner,
                Morphology::DilateOuter,
                1.5 * JOINT,
                tolerance,
            )
            .map_err(text)
        })
        .collect::<Result<Vec<_>, _>>()?;
    let mut between = Region::empty();
    for (index, one) in near.iter().enumerate() {
        for other in &near[index + 1..] {
            between = join(
                &between,
                &planar::intersection(one, other, tolerance).map_err(text)?,
                tolerance,
            )?;
        }
    }
    let closed = morphology(whole, Morphology::DilateInner, JOINT, tolerance).map_err(text)?;
    let closed = morphology(&closed, Morphology::ErodeInner, JOINT, tolerance).map_err(text)?;
    if closed.is_empty() || between.is_empty() {
        return Ok(Region::empty());
    }
    planar::intersection(&closed, &between, tolerance).map_err(text)
}

/// The connected parts of `region`.
fn shapes(region: &Region) -> Result<Vec<Shape>, String> {
    let mut found = Vec::new();
    let mut edges = 0;
    for polygon in region.polygons() {
        let ring = |ring: &axiolid_overlay::Ring, anticlockwise: bool| -> Vec<Point> {
            let mut points: Vec<Point> = ring.points.iter().map(|p| [p.x, p.y]).collect();
            if (ring_area(ring) > 0.0) != anticlockwise {
                points.reverse();
            }
            points
        };
        let mut rings = vec![ring(&polygon.outer, true)];
        rings.extend(polygon.holes.iter().map(|hole| ring(hole, false)));
        if let Some(shape) = Shape::new(&rings) {
            edges += shape.edge_count();
            found.push(shape);
        }
    }
    if edges > MOST_EDGES {
        return Err(message!(
            "the free plan has {edges} edges, more than are taken apart",
            edges
        ));
    }
    Ok(found)
}

/// The ways of one free plan, over the surface `own` alone.
fn measured(plan: &Region, own: &[Shape], request: &NarrowWayRequest) -> Result<Measured, String> {
    let over = |p: Point| own.iter().any(|shape| shape.depth(p) >= -JOINT);
    let mut parts = Vec::new();
    for shape in shapes(plan)? {
        let widest = shape.widest(&|_| true)?;
        parts.push((shape, widest));
    }
    // A part whoever uses the way does not fit in, such as the gap behind a
    // cupboard, is not where it goes on; where none fits one, the widest
    // stands for all.
    let most = parts.iter().map(|(_, widest)| widest.1).fold(0.0, f64::max);
    let least = request.user_width.min(most);
    parts.retain(|(_, widest)| widest.1 >= least);
    if parts.is_empty() {
        return Ok(Measured {
            narrowest: (0.0, 0.0),
            places: Vec::new(),
            blurred: 0.0,
        });
    }

    let mut places: Vec<Place> = Vec::new();
    let mut narrowest = f64::INFINITY;
    let mut room = (0.0_f64, 0.0_f64);
    let asked = Asked {
        below: request.below.unwrap_or(0.0),
        recess: request.recess,
        user: request.user_width,
    };
    let mut blurred: f64 = 0.0;
    for (shape, _) in &parts {
        // Corners all but meeting may not be told apart. A plan without the
        // ones that change nothing beyond a hair is taken then, and every
        // width told that much looser.
        let (found, off) = match shape.ways(&asked, &over) {
            Ok(found) => (found, 0.0),
            Err(why) => HAIRS
                .iter()
                .find_map(|&hair| {
                    let found = shape.simplified(hair)?.ways(&asked, &over).ok()?;
                    Some((found, 2.0 * hair))
                })
                .ok_or(why)?,
        };
        narrowest = narrowest.min(found.narrowest);
        places.extend(found.places);
        blurred = blurred.max(off);
    }
    if narrowest.is_infinite() {
        for (shape, _) in &parts {
            let (low, high) = shape.widest(&over)?;
            room = (room.0.max(low), room.1.max(high));
        }
    }
    let shapes: Vec<&Shape> = parts.iter().map(|(shape, _)| shape).collect();
    for (middle, gap) in shape::gaps(&shapes) {
        if over(middle) {
            narrowest = 0.0;
            places.push(Place {
                middle,
                width: 0.0,
                length: gap,
                bypassed: false,
            });
        }
    }
    places.sort_by(|a, b| a.width.total_cmp(&b.width));
    let narrowest = if narrowest.is_finite() {
        (narrowest, narrowest)
    } else {
        room
    };
    Ok(Measured {
        narrowest: ((narrowest.0 - blurred).max(0.0), narrowest.1 + blurred),
        places,
        blurred,
    })
}

/// The places every case tells of, each as wide as any case says, and those
/// only some do, not certain.
fn told(cases: &[Measured], request: &NarrowWayRequest) -> Vec<NarrowPlace> {
    if request.below.is_none() {
        return Vec::new();
    }
    let mut found: Vec<NarrowPlace> = Vec::new();
    for (index, case) in cases.iter().enumerate() {
        let mut taken = vec![false; found.len()];
        let spread = |value: f64| ((value - case.blurred).max(0.0), value + case.blurred);
        for place in &case.places {
            let off = |other: &NarrowPlace| {
                (place.middle[0] - other.middle[0]).hypot(place.middle[1] - other.middle[1])
            };
            // The same place lies where it lay, a little aside where what
            // stands there is a little greater.
            let reach = (place.width / 2.0).max(0.25);
            let same = (0..taken.len())
                .filter(|&at| !taken[at] && off(&found[at]) <= reach)
                .min_by(|&a, &b| off(&found[a]).total_cmp(&off(&found[b])));
            if let Some(at) = same {
                taken[at] = true;
                let aside = off(&found[at]);
                let held = &mut found[at];
                for by in [-case.blurred, case.blurred] {
                    held.width = hull(held.width, (place.width + by).max(0.0));
                    held.length = hull(held.length, (place.length + by).max(0.0));
                }
                held.within = held.within.max(aside + MIDDLE);
                if held.bypassed != Some(place.bypassed) {
                    held.bypassed = None;
                }
            } else {
                found.push(NarrowPlace {
                    width: spread(place.width),
                    length: spread(place.length),
                    bypassed: Some(place.bypassed),
                    certain: index == 0,
                    middle: place.middle,
                    within: MIDDLE,
                    height: (0.0, 0.0),
                });
            }
        }
        for (at, taken) in taken.into_iter().enumerate() {
            if !taken {
                found[at].certain = false;
            }
        }
    }
    found.sort_by(|a, b| {
        (a.width.0.total_cmp(&b.width.0))
            .then(a.middle[0].total_cmp(&b.middle[0]))
            .then(a.middle[1].total_cmp(&b.middle[1]))
    });
    found
}

fn hull((low, high): (f64, f64), value: f64) -> (f64, f64) {
    (low.min(value), high.max(value))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::planar::crowded_polygons;

    #[test]
    fn plans_past_their_budgets_are_refused_by_name() {
        let tolerance = walkable::tolerance().unwrap();
        let square = |side: f64| {
            let ring = [[0.0, 0.0], [side, 0.0], [side, side], [0.0, side]]
                .map(|[x, y]| Point2::new(x, y));
            Region::new(
                vec![axiolid_overlay::Polygon {
                    outer: axiolid_overlay::Ring {
                        points: ring.to_vec(),
                    },
                    holes: Vec::new(),
                }],
                tolerance,
            )
            .unwrap()
        };
        let crowded = Region::new(crowded_polygons(), tolerance).unwrap();
        for refused in [
            join(&square(10.0), &crowded, tolerance),
            less(&square(10.0), &crowded, tolerance),
        ] {
            assert!(refused.unwrap_err().contains("budget"));
        }
    }
}
