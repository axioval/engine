//! Effective coverage: the union of several sources' effect areas, clipped
//! to a subject's footprint.
//!
//! ADR 0004: this module measures the covered area; whether it is enough is
//! a rule's decision.
//!
//! Every effect is bracketed between an inner region, inside the true one,
//! and an outer region holding it:
//!
//! - **Grown**: the source's footprint dilated by the range with a stated
//!   side (`Region::dilate_inner` and `Region::dilate_outer`).
//! - **Visible**: the exact visibility polygon of the source's footprint
//!   centre in the free region, cut to a regular 64-gon inscribed in the
//!   range's disc (inner) or circumscribing it (outer).
//! - **Travel**: the free region is cut into convex cells, and each cell is
//!   judged by the shortest-path distance `D` at its centroid `g`, from the
//!   kernel's distance map. Within a convex cell of the free region `D` is
//!   1-Lipschitz, so every point lies within `D(g) ± ρ` for the cell's
//!   radius `ρ` about `g`: a cell is covered when `D(g) + ρ` is within the
//!   range, uncovered when `D(g) − ρ` is beyond it, and split otherwise,
//!   until a depth or cell budget leaves it undecided (outer only).
//! - **Disc**: regular 64-gons inscribed in and circumscribing the range's
//!   disc about the centre the request states. What the distances from the
//!   centre decide is not left to them: a footprint whose every vertex lies
//!   within the least range is covered whole (a disc is convex), and one no
//!   nearer than the largest is not met.
//!
//! Each source has its own range where the request states them: the inner
//! regions reach its least and the outer its largest.
//!
//! Travel and sight stay in the free region: the subject's footprint less
//! the blockers' footprints, all blockers for the inner bounds and only the
//! certain ones for the outer. A source centre outside the free region
//! covers none of it; one on its boundary is unmeasured.
//!
//! A request's connections join the free region: the footprints of the
//! connected spaces and passages, the certain ones for the inner bounds and
//! all for the outer, before the blockers are taken away. A bodiless
//! passage joins through the void the host registered for it. A connection
//! that is tessellated, unmeasured or has neither body nor void is left out
//! of both, and the covered area's upper bound stays at the whole
//! footprint, since it might have widened the reach.
//!
//! Only exact meshes are measured. A tessellated subject or blocker refuses
//! the request; a tessellated or unmeasured source leaves its effect
//! unmeasured, which keeps the covered area's upper bound at the whole
//! footprint. The overlay snaps its output to a grid (axiolid/kernel#173),
//! so areas carry that rounding, as every plan area here does.

use std::fmt::Write as _;

use axiolid_core::{Point2, Tolerance};
use axiolid_overlay::{Polygon, Region, Ring};
use axiolid_route::{Unreachable, distance_map};
use axioval_engine::{
    CoverageEvidence, CoverageRequest, EffectMeets, EffectReach, PlanArea, PlanAreaError,
};
use axioval_ir::{Evidence, ObjectId};

use crate::geometry::triangles;
use crate::plan_area::{AxiolidPlanAreaService, tolerance};
use crate::planar::{
    self, Morphology, PlanarRefusal, collinear, footprint_polygons, polygon_moments, ring_area,
};
use crate::walkable::{Plan, trapezoids};

/// Sides of the regular polygons bracketing the range's disc.
const DISC_SIDES: u32 = 64;

/// Below this area, in square metres, an overlap is not claimed: the
/// overlay's grid snapping could have made it.
const AREA_EPSILON: f64 = 1e-6;

/// Distance within which a centre counts as on a boundary.
const ON_BOUNDARY: f64 = 1e-9;

/// Distance-map queries per effect bound before the rest stays undecided.
const CELL_BUDGET: usize = 4096;

/// How often a travel cell is split at most.
const MAX_DEPTH: u32 = 7;

/// Relative rounding bound on a travel distance, and its absolute floor.
const DISTANCE_SLACK: f64 = 1e-9;

/// An effect's inner and outer regions, or why it was not measured.
type Effect = Result<(Region, Region), String>;

#[allow(clippy::too_many_lines)]
pub(crate) fn measure(
    service: &AxiolidPlanAreaService,
    request: &CoverageRequest,
) -> Result<CoverageEvidence, PlanAreaError> {
    let tolerance = tolerance()?;
    let subject = request.subject();
    let unavailable = |what: String| PlanAreaError::Unavailable(what);
    let exact_region = |object: &ObjectId, role: &str| -> Result<(Region, f64), PlanAreaError> {
        let footprint = service.measure(object)?;
        if footprint.deviation > 0.0 {
            return Err(unavailable(format!(
                "{role} {object} {}, so its footprint is not exact",
                footprint.inexact()
            )));
        }
        let polygons = footprint_polygons(&footprint.soup, tolerance).ok_or_else(|| {
            unavailable(format!(
                "the footprint of {role} {object} cannot be computed"
            ))
        })?;
        let region = Region::new(polygons, tolerance)
            .map_err(|error| unavailable(format!("the footprint of {object}: {error:?}")))?;
        Ok((region, footprint.area))
    };
    let (footprint, area) = exact_region(subject, "subject")?;
    if footprint.is_empty() || area <= 0.0 {
        return Err(unavailable(format!("{subject} has no plan footprint")));
    }
    // Every union, intersection and difference here is held to the overlay
    // budget (#432); an overlay refusal reads as it always did.
    let overlay = |error: PlanarRefusal| {
        unavailable(format!("the coverage of {subject}: {}", error.described()))
    };
    let mut unmeasured = false;
    let (free_inner, free_outer) = match request.reach() {
        EffectReach::Grown | EffectReach::Disc => (Region::empty(), Region::empty()),
        EffectReach::Travel | EffectReach::Visible => {
            let (joined_inner, joined_outer, cut) = joined(service, request, &footprint, tolerance)
                .map_err(|error| unavailable(format!("the coverage of {subject}: {error}")))?;
            unmeasured |= cut;
            let (mut all, mut certain) = (Region::empty(), Region::empty());
            for blocker in request.blockers() {
                if service.has_no_body(blocker.object()) {
                    continue;
                }
                let (region, _) = exact_region(blocker.object(), "blocker")?;
                all = planar::union(&all, &region, tolerance).map_err(overlay)?;
                if blocker.is_certain() {
                    certain = planar::union(&certain, &region, tolerance).map_err(overlay)?;
                }
            }
            (
                planar::difference(&joined_inner, &all, tolerance).map_err(overlay)?,
                planar::difference(&joined_outer, &certain, tolerance).map_err(overlay)?,
            )
        }
    };
    // With connections, travel is walked over the joined region but judged
    // only on the subject's part of it, where the covered area is measured.
    let connected = !(request.connected().is_empty() && request.passages().is_empty());
    let judged = |free: &Region| -> Result<Option<Region>, PlanAreaError> {
        if connected && request.reach() == EffectReach::Travel {
            planar::intersection(free, &footprint, tolerance)
                .map(Some)
                .map_err(overlay)
        } else {
            Ok(None)
        }
    };
    let (judged_inner, judged_outer) = (judged(&free_inner)?, judged(&free_outer)?);
    let clipped = |effect: &Region| {
        planar::intersection(effect, &footprint, tolerance)
            .map(|within| within.area())
            .map_err(|error| {
                format!(
                    "the overlay could not clip it to the footprint: {}",
                    error.described()
                )
            })
    };
    let mut inner_union = Region::empty();
    let mut outer_union = Region::empty();
    let mut effects = Vec::with_capacity(request.sources().len());
    // Whether one certain source surely covers the whole footprint.
    let mut whole = false;
    for source in request.sources() {
        let object = source.object();
        let range = request.range_of(object);
        let effect = match request.reach() {
            EffectReach::Grown => grown(service, object, range, tolerance),
            EffectReach::Disc => request
                .centre_of(object)
                .ok_or_else(|| format!("the request states no centre of {object}"))
                .and_then(|[x, y]| {
                    let centre = Point2::new(x, y);
                    whole |= source.is_certain() && holds(&footprint, centre, range.0);
                    about(&footprint, centre, range, tolerance)
                }),
            reach => centre(service, object, tolerance).and_then(|centre| {
                let origin = service.local_origin(&object.source);
                let one = |free: &Region, judged: Option<&Region>, inner: bool| {
                    let range = if inner { range.0 } else { range.1 };
                    match reach {
                        EffectReach::Travel => travel(
                            free,
                            judged.unwrap_or(free),
                            centre,
                            range,
                            inner,
                            tolerance,
                            origin,
                        ),
                        _ => visible(free, centre, range, inner, tolerance, origin),
                    }
                };
                Ok((
                    one(&free_inner, judged_inner.as_ref(), true)?,
                    one(&free_outer, judged_outer.as_ref(), false)?,
                ))
            }),
        }
        .and_then(|(inner, outer)| {
            let areas = (clipped(&inner)?, clipped(&outer)?);
            Ok((inner, outer, areas))
        });
        let meets = match effect {
            Ok((inner, outer, (inner_area, outer_area))) => {
                let meets = if inner_area > AREA_EPSILON {
                    EffectMeets::Surely
                } else if outer_area <= 0.0 {
                    EffectMeets::No
                } else {
                    EffectMeets::Possibly
                };
                let joined = (|| {
                    if source.is_certain() {
                        inner_union = planar::union(&inner_union, &inner, tolerance)?;
                    }
                    outer_union = planar::union(&outer_union, &outer, tolerance)?;
                    Ok(())
                })();
                joined.map_err(overlay)?;
                meets
            }
            Err(reason) => {
                unmeasured = true;
                EffectMeets::Unmeasured(reason)
            }
        };
        effects.push((object.clone(), meets));
    }
    let union_area = |union: &Region| {
        clipped(union)
            .map_err(|_| unavailable(format!("the coverage of {subject} cannot be computed")))
    };
    let lower = if whole {
        area
    } else {
        union_area(&inner_union)?.clamp(0.0, area)
    };
    let upper = if unmeasured {
        area
    } else {
        union_area(&outer_union)?.clamp(lower, area)
    };
    let listed = |list: &[axioval_engine::Participant]| {
        list.iter()
            .map(|participant| participant.object().to_string())
            .collect::<Vec<_>>()
            .join(",")
    };
    let mut locator = format!(
        "coverage:{subject}:{}:{}",
        request.reach().as_str(),
        reaching(service, request)
    );
    if !(request.connected().is_empty() && request.passages().is_empty()) {
        let _ = write!(
            locator,
            ":into={}:via={}",
            listed(request.connected()),
            listed(request.passages())
        );
    }
    #[allow(clippy::float_cmp)]
    let exact = lower == upper;
    let covered = PlanArea::try_new(
        lower,
        upper,
        Evidence {
            source: subject.source.clone(),
            locator,
            exact,
            witness: None,
        },
    )?;
    let footprint = PlanArea::try_new(
        area,
        area,
        Evidence::exact(subject.source.clone(), format!("footprint:{subject}")),
    )?;
    CoverageEvidence::try_new(subject.clone(), footprint, covered, effects)
}

/// The range and the sources as the locator cites them: `<range>:<sources>`,
/// or each source with its own range after an `@` (`a@3,b@2..2.5`), and with
/// the centre its disc lies about, in model coordinates (#372).
fn reaching(service: &AxiolidPlanAreaService, request: &CoverageRequest) -> String {
    let sources = request
        .sources()
        .iter()
        .map(|participant| {
            let object = participant.object();
            let mut cited = object.to_string();
            if request.has_ranges() {
                let (least, most) = request.range_of(object);
                let _ = write!(cited, "@{least}");
                if least < most {
                    let _ = write!(cited, "..{most}");
                }
            }
            if let Some(centre) = request.centre_of(object) {
                let [x, y] = service.local_origin(&object.source).to_model(centre);
                let _ = write!(cited, "({x},{y})");
            }
            cited
        })
        .collect::<Vec<_>>()
        .join(",");
    if request.has_ranges() {
        sources
    } else {
        format!("{}:{sources}", request.range_metres())
    }
}

/// How far a distance or a radius computed from coordinates of `centre`'s
/// and `radius`'s magnitude may be off: eight units in the last place.
fn rounding(centre: Point2, radius: f64) -> f64 {
    8.0 * f64::EPSILON * centre.x.abs().max(centre.y.abs()).max(radius).max(1.0)
}

/// Whether the disc of `radius` about `centre` surely holds `region`: a disc
/// is convex, so it does where it holds every vertex.
fn holds(region: &Region, centre: Point2, radius: f64) -> bool {
    let within = radius - rounding(centre, radius);
    !region.is_empty()
        && region.boundary_rings().iter().all(|ring| {
            ring.points
                .iter()
                .all(|vertex| (*vertex - centre).length() <= within)
        })
}

/// Whether the disc of `radius` about `centre` surely shares no area with
/// `region`: the centre lies outside it, and its boundary no nearer than the
/// radius. Touching shares none.
fn misses(region: &Region, centre: Point2, radius: f64) -> bool {
    locate(region, centre) == Some(false)
        && region.boundary_rings().iter().all(|ring| {
            let points = &ring.points;
            (0..points.len()).all(|index| {
                let next = points[(index + 1) % points.len()];
                segment_distance(centre, points[index], next) >= radius
            })
        })
}

/// The disc about a stated centre, surely within the least radius and at
/// most within the largest, as far as it can bear on `footprint`: the
/// footprint itself where the disc holds it, nothing where it misses it, and
/// polygons bracketing the disc otherwise.
fn about(
    footprint: &Region,
    centre: Point2,
    (least, most): (f64, f64),
    tolerance: Tolerance,
) -> Effect {
    let inner = if holds(footprint, centre, least) {
        footprint.clone()
    } else if least > 0.0 {
        disc(centre, least, true, tolerance)?
    } else {
        Region::empty()
    };
    let outer = if most <= 0.0 || misses(footprint, centre, most) {
        Region::empty()
    } else {
        disc(centre, most, false, tolerance)?
    };
    Ok((inner, outer))
}

/// The subject's footprint joined with its connections: with the certain
/// ones (inner) and with every one (outer), and whether one could not be
/// measured and was left out.
fn joined(
    service: &AxiolidPlanAreaService,
    request: &CoverageRequest,
    footprint: &Region,
    tolerance: Tolerance,
) -> Result<(Region, Region, bool), String> {
    let (mut inner, mut outer) = (footprint.clone(), footprint.clone());
    let mut cut = false;
    for connection in request.connected().iter().chain(request.passages()) {
        let Ok(region) = connection_region(service, connection.object(), tolerance) else {
            cut = true;
            continue;
        };
        let failed = |error: PlanarRefusal| {
            format!("joining {}: {}", connection.object(), error.described())
        };
        outer = planar::union(&outer, &region, tolerance).map_err(failed)?;
        if connection.is_certain() {
            inner = planar::union(&inner, &region, tolerance).map_err(failed)?;
        }
    }
    Ok((inner, outer, cut))
}

/// A connected space's or passage's exact footprint: its body's, or for a
/// bodiless opening the void the host registered.
fn connection_region(
    service: &AxiolidPlanAreaService,
    object: &ObjectId,
    tolerance: Tolerance,
) -> Result<Region, String> {
    if service.has_no_body(object) {
        let mesh = service.void(object)?;
        let polygons = footprint_polygons(&triangles(mesh), tolerance)
            .ok_or_else(|| format!("the footprint of the void of {object} cannot be computed"))?;
        return Region::new(polygons, tolerance)
            .map_err(|error| format!("the void of {object}: {error:?}"));
    }
    source_region(service, object, tolerance)?.ok_or_else(|| format!("{object} has no body"))
}

/// A source's exact footprint as a region; `None` for a bodiless source.
fn source_region(
    service: &AxiolidPlanAreaService,
    object: &ObjectId,
    tolerance: Tolerance,
) -> Result<Option<Region>, String> {
    if service.has_no_body(object) {
        return Ok(None);
    }
    let footprint = service.measure(object).map_err(|error| error.to_string())?;
    if footprint.deviation > 0.0 {
        return Err(format!(
            "{object} {}, so its effect is not exact",
            footprint.inexact()
        ));
    }
    let polygons = footprint_polygons(&footprint.soup, tolerance)
        .ok_or_else(|| format!("the footprint of {object} cannot be computed"))?;
    Region::new(polygons, tolerance)
        .map(Some)
        .map_err(|error| format!("the footprint of {object}: {error:?}"))
}

/// The footprint dilated by the least `range` from inside and by the largest
/// from outside the true dilation. A bodiless source covers nothing.
fn grown(
    service: &AxiolidPlanAreaService,
    object: &ObjectId,
    (least, most): (f64, f64),
    tolerance: Tolerance,
) -> Effect {
    let Some(region) = source_region(service, object, tolerance)? else {
        return Ok((Region::empty(), Region::empty()));
    };
    let grown = |kind, range| {
        planar::morphology(&region, kind, range, tolerance)
            .map_err(|error| format!("{object} grown by {range} m: {}", error.described()))
    };
    Ok((
        grown(Morphology::DilateInner, least)?,
        grown(Morphology::DilateOuter, most)?,
    ))
}

/// The centroid of a source's footprint.
fn centre(
    service: &AxiolidPlanAreaService,
    object: &ObjectId,
    tolerance: Tolerance,
) -> Result<Point2, String> {
    let region = source_region(service, object, tolerance)?
        .ok_or_else(|| format!("{object} has no body, so no centre"))?;
    let (mut area, mut x, mut y) = (0.0, 0.0, 0.0);
    for polygon in region.polygons() {
        let (a, mx, my) = polygon_moments(polygon);
        area += a;
        x += mx;
        y += my;
    }
    if area <= 0.0 {
        return Err(format!("{object} has no plan footprint, so no centre"));
    }
    Ok(Point2::new(x / area, y / area))
}

/// Where a point lies in a region: `Some(true)` inside, `Some(false)`
/// outside, `None` on (or within rounding of) its boundary.
fn locate(region: &Region, point: Point2) -> Option<bool> {
    let mut winding = 0_i32;
    for ring in region.boundary_rings() {
        let points = &ring.points;
        for index in 0..points.len() {
            let (a, b) = (points[index], points[(index + 1) % points.len()]);
            if segment_distance(point, a, b) <= ON_BOUNDARY {
                return None;
            }
            let cross = (b.x - a.x) * (point.y - a.y) - (point.x - a.x) * (b.y - a.y);
            if a.y <= point.y && b.y > point.y && cross > 0.0 {
                winding += 1;
            } else if b.y <= point.y && a.y > point.y && cross < 0.0 {
                winding -= 1;
            }
        }
    }
    Some(winding != 0)
}

fn segment_distance(point: Point2, a: Point2, b: Point2) -> f64 {
    let along = b - a;
    let length = along.dot(along);
    let t = if length > 0.0 {
        ((point - a).dot(along) / length).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (point - (a + along * t)).length()
}

/// Where the centre stands in the free region: `Ok(false)` outside it, so
/// the effect is empty; an error on its boundary.
fn inside(
    free: &Region,
    centre: Point2,
    origin: axioval_engine::LocalOrigin,
) -> Result<bool, String> {
    if free.is_empty() {
        return Ok(false);
    }
    locate(free, centre).ok_or_else(|| {
        // Reported in model coordinates (#372).
        let [x, y] = origin.to_model([centre.x, centre.y]);
        format!("the centre ({x:.6}, {y:.6}) lies on the boundary of the free region")
    })
}

/// A regular polygon inscribed in (`inner`) or circumscribing the disc of
/// `radius` about `centre`.
fn disc(centre: Point2, radius: f64, inner: bool, tolerance: Tolerance) -> Result<Region, String> {
    let step = std::f64::consts::TAU / f64::from(DISC_SIDES);
    let (offset, reach) = if inner {
        (0.0, radius)
    } else {
        // Rounding the vertices may pull an edge inward by an ulp; the
        // margin keeps the polygon around the disc.
        (
            step / 2.0,
            radius / (step / 2.0).cos() * (1.0 + 1e-12) + 1e-12,
        )
    };
    let points = (0..DISC_SIDES)
        .map(|index| {
            let angle = offset + step * f64::from(index);
            Point2::new(
                centre.x + reach * angle.cos(),
                centre.y + reach * angle.sin(),
            )
        })
        .collect();
    Region::new(
        vec![Polygon {
            outer: Ring { points },
            holes: Vec::new(),
        }],
        tolerance,
    )
    .map_err(|error| format!("the range's disc: {error:?}"))
}

/// What the centre sees of the free region, within the range.
fn visible(
    free: &Region,
    centre: Point2,
    range: f64,
    inner: bool,
    tolerance: Tolerance,
    origin: axioval_engine::LocalOrigin,
) -> Result<Region, String> {
    if range <= 0.0 || !inside(free, centre, origin)? {
        return Ok(Region::empty());
    }
    let seen = free
        .visibility_polygon(centre, tolerance)
        .map_err(|error| format!("the view from the centre: {error:?}"))?;
    planar::intersection(&seen, &disc(centre, range, inner, tolerance)?, tolerance)
        .map_err(|error| format!("the view within range: {}", error.described()))
}

/// The part of `judged`, a part of the free region, within `range` of
/// travel from the centre through the free region: surely (`inner`) or
/// possibly.
fn travel(
    free: &Region,
    judged: &Region,
    centre: Point2,
    range: f64,
    inner: bool,
    tolerance: Tolerance,
    origin: axioval_engine::LocalOrigin,
) -> Result<Region, String> {
    if !inside(free, centre, origin)? {
        return Ok(Region::empty());
    }
    let map = distance_map(free.polygons(), &[], &[centre])
        .map_err(|error| format!("the travel distances from the centre: {error:?}"))?;
    let mut cells: Vec<([Point2; 3], u32)> = Vec::new();
    for polygon in judged.polygons() {
        for piece in trapezoids(&Plan::piece(polygon.clone())) {
            let points = &piece.outer.points;
            for index in 1..points.len().saturating_sub(1) {
                cells.push(([points[0], points[index], points[index + 1]], 0));
            }
        }
    }
    let mut reached: Vec<Ring> = Vec::new();
    let mut budget = CELL_BUDGET;
    while let Some((corners, depth)) = cells.pop() {
        let g = Point2::new(
            (corners[0].x + corners[1].x + corners[2].x) / 3.0,
            (corners[0].y + corners[1].y + corners[2].y) / 3.0,
        );
        let radius = corners
            .iter()
            .map(|corner| (*corner - g).length())
            .fold(0.0, f64::max);
        let judged = if budget == 0 {
            None
        } else {
            budget -= 1;
            match map.nearest(g) {
                Ok(Ok(reach)) => {
                    let d = reach.route.length;
                    let slack = DISTANCE_SLACK * (1.0 + d);
                    if d + slack + radius <= range {
                        Some(true)
                    } else if d - slack - radius > range {
                        Some(false)
                    } else {
                        None
                    }
                }
                // No part of a convex cell of the free region is reachable
                // when its centroid is not.
                Ok(Err(Unreachable::DisconnectedComponents)) => Some(false),
                _ => None,
            }
        };
        match judged {
            Some(true) => reached.push(triangle_ring(corners)),
            Some(false) => {}
            None if depth < MAX_DEPTH && budget > 0 => {
                let [a, b, c] = corners;
                let mid = |p: Point2, q: Point2| {
                    Point2::new(f64::midpoint(p.x, q.x), f64::midpoint(p.y, q.y))
                };
                let (ab, bc, ca) = (mid(a, b), mid(b, c), mid(c, a));
                for child in [[a, ab, ca], [ab, b, bc], [ca, bc, c], [ab, bc, ca]] {
                    cells.push((child, depth + 1));
                }
            }
            None => {
                if !inner {
                    reached.push(triangle_ring(corners));
                }
            }
        }
    }
    // A cell without area covers nothing; footprints are built from
    // shadows filtered the same way (`planar::projected_polygons`).
    reached.retain(|ring| ring_area(ring).abs() > 0.0 && !collinear(&ring.points));
    united_cells(&reached, tolerance)
}

/// The union of the reached travel cells as a region, held to the overlay
/// budget (#432).
fn united_cells(reached: &[Ring], tolerance: Tolerance) -> Result<Region, String> {
    let cells =
        |error: PlanarRefusal| format!("the travel cells within range: {}", error.described());
    let polygons = planar::soup_union(reached, tolerance).map_err(cells)?;
    Region::new(polygons, tolerance).map_err(|error| cells(error.into()))
}

/// A cell as a counter-clockwise ring.
fn triangle_ring(corners: [Point2; 3]) -> Ring {
    let mut ring = Ring {
        points: corners.to_vec(),
    };
    if ring_area(&ring) < 0.0 {
        ring.points.reverse();
    }
    ring
}

#[cfg(test)]
mod budget_tests {
    use axiolid_overlay::Region;

    use crate::planar::budget::{DISC_PAIRS, OVERLAY_PAIRS};
    use crate::planar::{crowded_polygons, slivers};

    /// Travel cells, and a source's footprint grown by its range, past
    /// their budgets leave the effect unmeasured with the budget named,
    /// never built (#432).
    #[test]
    fn effects_past_their_budgets_are_refused_by_name() {
        let tolerance = axiolid_core::Tolerance::new(1e-9, 1e-9).unwrap();
        let refused = super::united_cells(&slivers(), tolerance).unwrap_err();
        assert!(
            refused.ends_with(&format!("past the overlay budget of {OVERLAY_PAIRS} pairs")),
            "{refused}"
        );
        let crowded = Region::new(crowded_polygons(), tolerance).unwrap();
        let refused = crate::planar::morphology(
            &crowded,
            crate::planar::Morphology::DilateInner,
            1.0,
            tolerance,
        )
        .unwrap_err();
        assert!(
            refused.described().ends_with(&format!(
                "past the disc morphology budget of {DISC_PAIRS} pairs"
            )),
            "{}",
            refused.described()
        );
    }
}
