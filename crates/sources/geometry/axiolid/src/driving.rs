//! Driving a vehicle over surfaces ([`DrivingService`], #597).
//!
//! The ground is the plan of the surfaces' driven faces less what the
//! obstacles occupy in the vehicle's height above them. It is held twice:
//! from inside, less all an obstacle may occupy, to prove a way
//! (`find_way`); and from outside, less only what one surely occupies, to
//! prove there is none, by eroding it by half the vehicle's width.
//!
//! The plan does not show heights, so the edges of every surface are walls
//! the vehicle cannot cross, except where another surface continues within a
//! step of the same height on their other side, looked at every
//! 25 cm; and a way found is driven again with the heights of the
//! surfaces under its axles, which must run on without a step and end at the
//! target's own. So a ramp's flank is no way down, and a target one storey
//! above the vehicle is not reached beneath it.

use std::collections::BTreeSet;
use std::sync::Arc;

use axiolid_core::{Point3, Tolerance};
use axiolid_mesh::TriMesh;
use axiolid_overlay::Region;
use axioval_engine::vehicle_path::{Ground, SEARCH_BUDGET, Vehicle, Way, find_way};
use axioval_engine::{
    Drive, DrivenSide, DrivingError, DrivingOutcome, DrivingRequest, DrivingService,
    NarrowWayRequest, NarrowWays,
};
use axioval_ir::wording::Listed as _;
use axioval_ir::{Evidence, ObjectId};

use crate::geometry::{AxiolidGeometry, Extent, NOWHERE, Triangle, mesh_extent, triangles};
use crate::narrow_way::LEVEL;
use crate::placement::bracketed_footprint;
use crate::planar::{Morphology, morphology, ring_area};
use crate::walkable::{self, bounded_obstacles};

/// A face counts as driven on up to this slope: 60 degrees, far past any
/// that is, so that no steep piece of a surface is taken for its end.
const LEAST_UPRIGHT: f64 = 0.5;

/// Joints between surfaces up to twice this wide are driven over, in metres.
pub(crate) const JOINT: f64 = 0.01;

/// The most a surface may rise within one of its slices, in metres: how
/// closely what stands in the vehicle's height is told on a slope.
const RISE: f64 = 0.25;

/// How closely an edge between two surfaces is looked at, in metres.
const SEAM_STEP: f64 = 0.25;

/// Measures driving over the registered meshes.
#[derive(Debug)]
pub struct AxiolidDrivingService {
    pub(crate) geometry: AxiolidGeometry,
}

/// One surface's driven faces about the request's origin.
pub(crate) struct Surface {
    pub(crate) faces: Vec<Triangle>,
    pub(crate) inner: Region,
    pub(crate) slices: Vec<Slice>,
}

/// The part of a surface between two heights no more than [`RISE`] apart,
/// its plan from outside.
pub(crate) struct Slice {
    pub(crate) low: f64,
    pub(crate) high: f64,
    pub(crate) region: Region,
}

type Ring = Vec<[f64; 2]>;

impl AxiolidDrivingService {
    /// A service over `geometry`.
    #[must_use]
    pub fn new(geometry: AxiolidGeometry) -> Self {
        Self { geometry }
    }

    /// The triangles of `object` about `about`, and its deviation.
    fn body(&self, object: &ObjectId, about: [f64; 2]) -> Option<(Vec<Triangle>, f64)> {
        let (mesh, deviation) = self.solid(object)?;
        let mut soup = triangles(mesh);
        for point in soup.iter_mut().flatten() {
            point.x -= about[0];
            point.y -= about[1];
        }
        Some((soup, deviation))
    }

    /// The mesh of `object` and how far it lies off the body.
    pub(crate) fn solid(&self, object: &ObjectId) -> Option<(&TriMesh, f64)> {
        let deviation = if self.geometry.is_tessellated(object) {
            self.geometry.deviation(object)?
        } else {
            0.0
        };
        Some((self.geometry.mesh(object)?, deviation))
    }

    /// The plan of `soup`, from inside and around, `deviation` off.
    fn plan(
        soup: &[Triangle],
        deviation: f64,
        tolerance: Tolerance,
    ) -> Result<(Region, Region), String> {
        let (inner, outer) =
            bracketed_footprint(soup, tolerance).map_err(|error| error.to_string())?;
        let outer = outer.map_err(|error| error.to_string())?;
        if deviation == 0.0 {
            return Ok((inner, outer));
        }
        let moved = |region: &Region, kind| {
            morphology(region, kind, deviation, tolerance).map_err(|error| error.to_string())
        };
        Ok((
            moved(&inner, Morphology::ErodeInner)?,
            moved(&outer, Morphology::DilateOuter)?,
        ))
    }

    pub(crate) fn surface(
        &self,
        object: &ObjectId,
        side: DrivenSide,
        about: [f64; 2],
        tolerance: Tolerance,
    ) -> Result<Surface, String> {
        let (soup, deviation) = self
            .body(object, about)
            .ok_or_else(|| self.geometry.why_no_mesh(object))?;
        let faces: Vec<Triangle> = soup
            .into_iter()
            .filter(|[a, b, c]| {
                let normal = (*b - *a).cross(*c - *a);
                let up = normal.z / normal.length();
                match side {
                    DrivenSide::Top => up >= LEAST_UPRIGHT,
                    DrivenSide::Floor => up <= -LEAST_UPRIGHT,
                }
            })
            .collect();
        let (whole, _) = Self::plan(&faces, 0.0, tolerance)?;
        let laid: f64 = faces
            .iter()
            .map(|[a, b, c]| ((b.x - a.x) * (c.y - a.y) - (c.x - a.x) * (b.y - a.y)).abs() / 2.0)
            .sum();
        // One turning above itself has no one plan to drive on.
        if laid > area(&whole) * 1.001 + 0.001 {
            return Err(message!(
                "{object} lies above itself, so its plan does not tell where it leads",
                object
            ));
        }
        let (inner, _) = Self::plan(&faces, deviation, tolerance)?;
        let slices = slices(&faces, deviation, tolerance)?;
        Ok(Surface {
            faces,
            inner,
            slices,
        })
    }
}

/// `faces` cut at heights [`RISE`] apart.
fn slices(faces: &[Triangle], deviation: f64, tolerance: Tolerance) -> Result<Vec<Slice>, String> {
    let (low, high) = faces
        .iter()
        .flatten()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), point| {
            (low.min(point.z), high.max(point.z))
        });
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let count = ((high - low) / RISE).ceil().clamp(1.0, 4096.0) as u32;
    let mut found = Vec::new();
    for index in 0..count {
        let at = |index: u32| low + (high - low) * f64::from(index) / f64::from(count);
        // A hair wider, so that nothing falls between two.
        let (from, to) = (at(index) - 1.0e-6, at(index + 1) + 1.0e-6);
        let cut: Vec<Triangle> = faces
            .iter()
            .flat_map(|face| {
                let kept = clipped(&clipped(face, |point| point.z - from), |point| to - point.z);
                (1..kept.len().saturating_sub(1))
                    .map(|index| [kept[0], kept[index], kept[index + 1]])
                    .collect::<Vec<_>>()
            })
            .collect();
        if cut.is_empty() {
            continue;
        }
        let (_, region) = AxiolidDrivingService::plan(&cut, deviation, tolerance)?;
        found.push(Slice {
            low: from,
            high: to,
            region,
        });
    }
    Ok(found)
}

/// The part of a convex polygon where `side` is not negative.
fn clipped(polygon: &[Point3], side: impl Fn(&Point3) -> f64) -> Vec<Point3> {
    let mut kept = Vec::with_capacity(polygon.len() + 1);
    for (index, a) in polygon.iter().enumerate() {
        let b = &polygon[(index + 1) % polygon.len()];
        let (from, to) = (side(a), side(b));
        if from >= 0.0 {
            kept.push(*a);
        }
        if (from > 0.0 && to < 0.0) || (from < 0.0 && to > 0.0) {
            kept.push(*a + (*b - *a) * (from / (from - to)));
        }
    }
    kept
}

pub(crate) fn area(region: &Region) -> f64 {
    region
        .polygons()
        .iter()
        .map(|polygon| {
            ring_area(&polygon.outer).abs()
                - polygon
                    .holes
                    .iter()
                    .map(|hole| ring_area(hole).abs())
                    .sum::<f64>()
        })
        .sum()
}

fn rings(region: &Region) -> Vec<Ring> {
    region
        .polygons()
        .iter()
        .flat_map(|polygon| std::iter::once(&polygon.outer).chain(&polygon.holes))
        .map(|ring| ring.points.iter().map(|point| [point.x, point.y]).collect())
        .collect()
}

/// The heights of `faces` over a point in plan.
pub(crate) fn heights<'f>(
    faces: impl Iterator<Item = &'f Triangle> + 'f,
    point: [f64; 2],
) -> impl Iterator<Item = f64> + 'f {
    faces.filter_map(move |[a, b, c]| {
        let (along, aside) = (*b - *a, *c - *a);
        let whole = along.x * aside.y - along.y * aside.x;
        let off = [point[0] - a.x, point[1] - a.y];
        let first = (off[0] * aside.y - off[1] * aside.x) / whole;
        let second = (along.x * off[1] - along.y * off[0]) / whole;
        let slack = 1.0e-9;
        (whole != 0.0 && first >= -slack && second >= -slack && first + second <= 1.0 + slack)
            .then_some(a.z + first * along.z + second * aside.z)
    })
}

/// The edges of the surfaces the vehicle cannot cross: all but where another
/// surface goes on behind them within `step` of the same height.
fn walls(surfaces: &[Surface], step: f64) -> Vec<[[f64; 2]; 2]> {
    let mut found = Vec::new();
    for (index, surface) in surfaces.iter().enumerate() {
        for ring in rings(&surface.inner) {
            for (place, a) in ring.iter().enumerate() {
                let b = ring[(place + 1) % ring.len()];
                let along = [b[0] - a[0], b[1] - a[1]];
                let long = along[0].hypot(along[1]);
                if long == 0.0 {
                    continue;
                }
                let normal = [along[1] / long, -along[0] / long];
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let count = (long / SEAM_STEP).ceil().max(1.0) as u32;
                let at = |share: f64| [a[0] + along[0] * share, a[1] + along[1] * share];
                // Whether it goes on across the point, to either side.
                let goes_on = |share: f64| {
                    let point = at(share);
                    let beside =
                        |off: f64| [point[0] + normal[0] * off, point[1] + normal[1] * off];
                    [1.0, -1.0].into_iter().any(|side| {
                        let Some(own) = heights(surface.faces.iter(), beside(-0.002 * side)).next()
                        else {
                            return false;
                        };
                        surfaces.iter().enumerate().any(|(other, next)| {
                            other != index
                                && [0.002, 2.0 * JOINT + 0.002].into_iter().any(|off| {
                                    heights(next.faces.iter(), beside(off * side))
                                        .any(|height| (height - own).abs() <= step)
                                })
                        })
                    })
                };
                for piece in 0..count {
                    let (from, to) = (
                        f64::from(piece) / f64::from(count),
                        f64::from(piece + 1) / f64::from(count),
                    );
                    let nudge = 0.02 * (to - from);
                    let seam = [from + nudge, f64::midpoint(from, to), to - nudge]
                        .into_iter()
                        .all(&goes_on);
                    if !seam {
                        found.push([at(from), at(to)]);
                    }
                }
            }
        }
    }
    found
}

/// Whether the ground under both axles runs on along `way` without a step
/// higher than `step`, from the start's height to the goal's.
fn runs_on(
    way: &Way,
    vehicle: &Vehicle,
    surfaces: &[Surface],
    [start, goal]: [(f64, f64); 2],
    step: f64,
) -> bool {
    let over = |point: [f64; 2]| -> Vec<f64> {
        heights(surfaces.iter().flat_map(|surface| &surface.faces), point).collect()
    };
    let within =
        |height: f64, (low, high): (f64, f64)| low - step <= height && height <= high + step;
    let points = |pose: &axioval_engine::vehicle_path::Pose| {
        // The middle of the rear axle, and the middle of the front end.
        let [left, right, ..] = pose.corners(vehicle);
        [
            pose.at,
            [
                f64::midpoint(left[0], right[0]),
                f64::midpoint(left[1], right[1]),
            ],
        ]
    };
    let first = points(&way.poses[0]);
    over(first[0]).into_iter().any(|begun| {
        if !within(begun, start) {
            return false;
        }
        let mut held = [begun; 2];
        let mut front_known = false;
        for pose in &way.poses {
            for (side, point) in points(pose).into_iter().enumerate() {
                // Over a joint there is nothing to stand on for a moment.
                let Some(next) = over(point)
                    .into_iter()
                    .min_by(|a, b| (a - held[side]).abs().total_cmp(&(b - held[side]).abs()))
                else {
                    continue;
                };
                // The front begins as far off as the steepest ramp puts it.
                let allowed = if side == 1 && !front_known {
                    front_known = true;
                    0.3 * vehicle
                        .width()
                        .max((first[1][0] - first[0][0]).hypot(first[1][1] - first[0][1]))
                } else {
                    // A tenth of a metre on, a slope of three in ten.
                    step.max(0.03)
                };
                if (next - held[side]).abs() > allowed {
                    return false;
                }
                held[side] = next;
            }
        }
        within(held[0], goal) || within(held[1], goal)
    })
}

/// The box the regions of `slices` lie in, in the model's frame, grown by
/// `margin` in plan and [`LEVEL`] in height; [`NOWHERE`] where there is none.
pub(crate) fn about_all<'a>(
    slices: impl Iterator<Item = &'a Slice>,
    about: [f64; 2],
    margin: f64,
) -> Extent {
    slices.fold(NOWHERE, |held, slice| {
        let corners = slice.region.polygons().iter();
        corners
            .flat_map(|polygon| &polygon.outer.points)
            .fold(held, |(low, high), p| {
                let (x, y) = (p.x + about[0], p.y + about[1]);
                (
                    [
                        low[0].min(x - margin),
                        low[1].min(y - margin),
                        low[2].min(slice.low - LEVEL),
                    ],
                    [
                        high[0].max(x + margin),
                        high[1].max(y + margin),
                        high[2].max(slice.high + LEVEL),
                    ],
                )
            })
    })
}

crate::content::measured_content!(
    AxiolidDrivingService,
    |service| service.geometry,
    service.geometry.state("driving", None, None)
);

impl AxiolidDrivingService {
    #[allow(clippy::too_many_lines)] // One request, step by step.
    fn measure(&self, request: &DrivingRequest) -> Result<Vec<Drive>, String> {
        let tolerance = walkable::tolerance()?;
        let start = self
            .geometry
            .mesh(&request.start)
            .and_then(mesh_extent)
            .ok_or_else(|| self.geometry.why_no_mesh(&request.start))?;
        let about = [start.0[0].floor(), start.0[1].floor()];
        let mut surfaces = Vec::new();
        for object in &request.surfaces {
            surfaces.push(self.surface(object, request.side, about, tolerance)?);
        }
        if surfaces.is_empty() {
            return Err(message!("no surface to drive on is selected"));
        }
        // What may lead on besides, unknown where it cannot be measured.
        let mut besides = Vec::new();
        let mut unknown = Vec::new();
        for object in &request.possible_surfaces {
            match self.surface(object, request.side, about, tolerance) {
                Ok(surface) => besides.push(surface),
                Err(_) if self.geometry.has_no_body(object) => {}
                Err(_) => unknown.push(object.clone()),
            }
        }
        let join = |a: Region, b: &Region| a.union(b, tolerance).map_err(|error| error.to_string());
        let less = |a: Region, b: &Region| {
            a.difference(b, tolerance)
                .map_err(|error| error.to_string())
        };
        let moved = |region: &Region, kind, by: f64| {
            morphology(region, kind, by, tolerance).map_err(|error| error.to_string())
        };
        let mut inner = Region::empty();
        for surface in &surfaces {
            inner = join(inner, &surface.inner)?;
        }
        if surfaces.len() > 1 {
            // Joints are driven over.
            let closed = moved(&inner, Morphology::DilateInner, JOINT)?;
            inner = join(moved(&closed, Morphology::ErodeInner, JOINT)?, &inner)?;
        }

        let taken: BTreeSet<&ObjectId> = request
            .surfaces
            .iter()
            .chain(&request.possible_surfaces)
            .collect();
        let mut hidden = Vec::new();
        // One apart in plan from every surface stands in no way, and nothing
        // else of it is read, so an answer holds while it stays apart (#687).
        let region = about_all(
            surfaces
                .iter()
                .chain(&besides)
                .flat_map(|surface| &surface.slices),
            about,
            0.0,
        );
        for (objects, certain) in [
            (&request.obstacles, true),
            (&request.possible_obstacles, false),
        ] {
            let near = self.geometry.near(objects, &region, true);
            for object in near.into_iter().filter(|object| !taken.contains(object)) {
                let Ok((measured, bounded)) =
                    bounded_obstacles(&self.geometry, std::iter::once(object))
                else {
                    hidden.push(object.clone());
                    continue;
                };
                for obstacle in &measured {
                    let Some((mesh, deviation)) = self.solid(object) else {
                        hidden.push(object.clone());
                        continue;
                    };
                    let local = moved_mesh(mesh, about);
                    let extent = moved_extent(&obstacle.extent, about);
                    let band = |from: f64, to: f64| -> Result<Region, String> {
                        let plan = walkable::band_footprint(object, &local, from, to)?;
                        Region::new(plan.polygons().to_vec(), tolerance)
                            .map_err(|error| error.to_string())
                    };
                    for slice in surfaces
                        .iter_mut()
                        .chain(&mut besides)
                        .flat_map(|surface| &mut surface.slices)
                    {
                        let (from, to) = (slice.low + request.step, slice.high + request.height);
                        if extent.1[2] <= from
                            || extent.0[2] >= to
                            || !meets(&slice.region, &extent)
                        {
                            continue;
                        }
                        let Ok(mut may) = band(from - deviation, to + deviation) else {
                            hidden.push(object.clone());
                            break;
                        };
                        if deviation > 0.0 {
                            may = moved(&may, Morphology::DilateOuter, deviation)?;
                        }
                        let may = may
                            .intersection(&slice.region, tolerance)
                            .map_err(|error| error.to_string())?;
                        inner = less(inner, &may)?;
                        let (from, to) = (slice.high + request.step, slice.low + request.height);
                        if certain && deviation == 0.0 && from < to {
                            slice.region = less(slice.region.clone(), &band(from, to)?)?;
                        }
                    }
                }
                for obstacle in &bounded {
                    let extent = moved_extent(&obstacle.extent, about);
                    for slice in surfaces.iter().flat_map(|surface| &surface.slices) {
                        if !meets(&slice.region, &extent) {
                            continue;
                        }
                        let may = obstacle
                            .footprint(slice.low + request.step, slice.high + request.height)?;
                        let mut polygons = may.polygons().to_vec();
                        for point in polygons.iter_mut().flat_map(|polygon| {
                            std::iter::once(&mut polygon.outer)
                                .chain(&mut polygon.holes)
                                .flat_map(|ring| &mut ring.points)
                        }) {
                            point.x -= about[0];
                            point.y -= about[1];
                        }
                        let may = Region::new(polygons, tolerance)
                            .and_then(|may| may.intersection(&slice.region, tolerance))
                            .map_err(|error| error.to_string())?;
                        inner = less(inner, &may)?;
                    }
                }
            }
        }
        // What is left of each surface, so that what stands on one level does
        // not close another above it.
        let mut outer = Region::empty();
        for slice in surfaces
            .iter()
            .chain(&besides)
            .flat_map(|surface| &surface.slices)
        {
            outer = join(outer, &slice.region)?;
        }
        outer = moved(&outer, Morphology::DilateOuter, JOINT)?;

        let ground = Ground::new(rings(&inner), &walls(&surfaces, request.step));
        // Wherever a disc a hair narrower than the vehicle may stand.
        let open = moved(
            &outer,
            Morphology::ErodeOuter,
            request.vehicle.disc() / 2.0 - 0.001,
        )?;
        let (begun, may_begin) = self.place(&request.start, about, tolerance)?;
        let from: Vec<Region> = parts(&open, tolerance)?
            .into_iter()
            .filter_map(|part| match part.intersection(&may_begin, tolerance) {
                Ok(shared) if shared.is_empty() => None,
                _ => Some(part),
            })
            .collect();
        let start_heights = (start.0[2], start.1[2]);
        request
            .targets
            .iter()
            .map(|target| {
                let outcome = self.reach(
                    request,
                    target,
                    about,
                    tolerance,
                    (&begun, start_heights),
                    &from,
                    &ground,
                    &surfaces,
                    (&unknown, &hidden),
                );
                Ok(Drive {
                    target: target.clone(),
                    outcome,
                    evidence: Evidence {
                        source: request.start.source.clone(),
                        locator: locator!(
                            "driving:{start}->{target}",
                            start = request.start,
                            target
                        ),
                        exact: false,
                        witness: None,
                        place: None,
                    },
                })
            })
            .collect()
    }

    /// The plan of `object`, from inside and around.
    fn place(
        &self,
        object: &ObjectId,
        about: [f64; 2],
        tolerance: Tolerance,
    ) -> Result<(Region, Region), String> {
        let (soup, deviation) = self
            .body(object, about)
            .ok_or_else(|| self.geometry.why_no_mesh(object))?;
        Self::plan(&soup, deviation, tolerance)
    }

    #[allow(clippy::too_many_arguments)] // One request's parts, once.
    fn reach(
        &self,
        request: &DrivingRequest,
        target: &ObjectId,
        about: [f64; 2],
        tolerance: Tolerance,
        (begun, start): (&Region, (f64, f64)),
        from: &[Region],
        ground: &Ground,
        surfaces: &[Surface],
        (unknown, hidden): (&[ObjectId], &[ObjectId]),
    ) -> DrivingOutcome {
        let Some(extent) = self.geometry.mesh(target).and_then(mesh_extent) else {
            return DrivingOutcome::Undecided(self.geometry.why_no_mesh(target));
        };
        let (goal, may_end) = match self.place(target, about, tolerance) {
            Ok(place) => place,
            Err(why) => return DrivingOutcome::Undecided(why),
        };
        let apart = from.iter().all(|part| {
            part.intersection(&may_end, tolerance)
                .is_ok_and(|shared| shared.is_empty())
        });
        if apart {
            return if unknown.is_empty() {
                DrivingOutcome::Separated
            } else {
                DrivingOutcome::Undecided(message!(
                    "no way leads there, unless over what could not be measured: {objects}",
                    objects = named(unknown)
                ))
            };
        }
        if !hidden.is_empty() {
            return DrivingOutcome::Undecided(message!(
                "what could not be measured may stand in the way: {objects}",
                objects = named(hidden)
            ));
        }
        let Some(way) = find_way(
            &request.vehicle,
            ground,
            &rings(begun),
            &rings(&goal),
            request.reversing,
            SEARCH_BUDGET,
        ) else {
            return DrivingOutcome::Undecided(message!(
                "no way was found for the vehicle, though one as wide may pass"
            ));
        };
        if runs_on(
            &way,
            &request.vehicle,
            surfaces,
            [start, (extent.0[2], extent.1[2])],
            request.step,
        ) {
            DrivingOutcome::Reached { length: way.length }
        } else {
            DrivingOutcome::Undecided(message!(
                "the way found in plan does not stay on one level up to the target"
            ))
        }
    }
}

/// The first of `objects`, as a refusal lists them.
pub(crate) fn named(objects: &[ObjectId]) -> String {
    let first: Vec<String> = objects.iter().take(3).map(ToString::to_string).collect();
    first.listed(", ")
}

pub(crate) fn moved_extent((low, high): &Extent, about: [f64; 2]) -> Extent {
    let local = |point: &[f64; 3]| [point[0] - about[0], point[1] - about[1], point[2]];
    (local(low), local(high))
}

/// Whether the plan of `extent` comes near `region`.
pub(crate) fn meets(region: &Region, extent: &Extent) -> bool {
    region.polygons().iter().any(|polygon| {
        let points = || polygon.outer.points.iter();
        let (x, y) = (points().map(|point| point.x), points().map(|point| point.y));
        let reach = |values: &mut dyn Iterator<Item = f64>| {
            values.fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), value| {
                (low.min(value), high.max(value))
            })
        };
        let (x, y) = (reach(&mut x.into_iter()), reach(&mut y.into_iter()));
        x.0 <= extent.1[0] && extent.0[0] <= x.1 && y.0 <= extent.1[1] && extent.0[1] <= y.1
    })
}

pub(crate) fn moved_mesh(mesh: &TriMesh, about: [f64; 2]) -> TriMesh {
    let mut local = mesh.clone();
    for point in &mut local.positions {
        point.x -= about[0];
        point.y -= about[1];
    }
    local
}

/// The parts of `region`, each connected.
fn parts(region: &Region, tolerance: Tolerance) -> Result<Vec<Region>, String> {
    region
        .polygons()
        .iter()
        .map(|polygon| {
            Region::new(vec![polygon.clone()], tolerance).map_err(|error| error.to_string())
        })
        .collect()
}

impl DrivingService for AxiolidDrivingService {
    fn content(&self) -> Option<&dyn axioval_engine::MeasuredContent> {
        Some(self)
    }

    fn drives(&self, request: &DrivingRequest) -> Result<Vec<Drive>, DrivingError> {
        self.measure(request).map_err(DrivingError::Unavailable)
    }

    fn narrow_ways(&self, request: &NarrowWayRequest) -> Result<NarrowWays, DrivingError> {
        self.measure_ways(request)
            .map_err(DrivingError::Unavailable)
    }
}

/// The service as the hosts register it.
#[must_use]
pub fn driving(geometry: AxiolidGeometry) -> axioval_engine::DrivingServiceHandle {
    axioval_engine::DrivingServiceHandle::new(Arc::new(AxiolidDrivingService::new(geometry)))
}
