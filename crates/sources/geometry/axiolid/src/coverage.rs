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
//! A source may have its effect in a field in front of it only
//! ([`EffectField`]): a disc or a view is then cut to a sector about the centre
//! and to beyond the least distance ([`within_field`]).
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
//! that is unmeasured or has neither body nor void is left out
//! of both, and the covered area's upper bound stays at the whole
//! footprint, since it might have widened the reach.
//!
//! A footprint known within `d`, a tessellation or one whose corners rounded
//! (#541), stands for two: the measured one less every point within `d` of its
//! outline, inside the true one, and that with them, around it
//! ([`planar::bracket`]). The inner bounds take the inner footprints of the
//! subject, its connections and the sources and the outer ones of the
//! blockers, the outer bounds the reverse; dilation, distance and sight all
//! grow with the free region, so either stays on its side. Spaces and passages
//! meant to share a face would be apart by their own bands inside, so rounded
//! ones are joined before the bands are taken off: gaps within the rounding
//! close, as they may be nothing else, and so do those between a rounded
//! blocker and the side it stands against ([`without_slits`]). Tessellated ones are not, and an
//! effect surely continues between them only where they overlap.
//!
//! A source centre known within `e` is the measured one in a free region
//! less, or with, every point within `e` of its outline, its range `e`
//! shorter or longer. Inside: where the segments of a path from the measured
//! centre keep `e` clear of every wall, the straight way from the true centre
//! to the measured one is free, and so is every line of sight shifted by up
//! to `e` at its one end. Outside: a path or a line of sight from the true
//! centre, begun at the measured one, stays within `e` of the true one's.
//!
//! What of the subject's footprint may lie uncovered is its outer region less
//! the certain effects' inner union, so a footprint surely covered whole says
//! so however loosely its area is known
//! ([`CoverageEvidence::with_most_uncovered`]).
//!
//! An unmeasured source, or one too small for its deviation to bound its
//! centre, leaves its effect
//! unmeasured, which keeps the covered area's upper bound at the whole
//! footprint. The overlay snaps its output to a grid (axiolid/kernel#173),
//! so areas carry that rounding, as every plan area here does.

use axioval_ir::wording::{Listed as _, append};
use std::cmp::Ordering;
use std::collections::{BTreeMap, BinaryHeap};

use axiolid_core::{Point2, Tolerance};
use axiolid_overlay::{Polygon, Region, Ring};
use axiolid_route::{Unreachable, distance_map};
use axioval_engine::{
    CoverageEvidence, CoverageRequest, EffectField, EffectMeets, EffectReach, PlanArea,
    PlanAreaError,
};
use axioval_ir::{Evidence, ObjectId};

use crate::plan_area::{AxiolidPlanAreaService, Footprint, tolerance};
use crate::plan_span::AxiolidPlanSpanService;
use crate::planar::{self, Morphology, PlanarRefusal, collinear, ring_area};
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
    // Everything is measured about a point of the subject's.
    let about = service.origin_of(subject);
    let known = |object: &ObjectId, role: &str| {
        let footprint = service.known(object, about)?;
        let area = footprint.area;
        Bounds::of(&footprint, tolerance)
            .map(|bounds| (bounds, area))
            .map_err(|error| {
                unavailable(message!(
                    "the footprint of {role} {object}: {error}",
                    role,
                    object,
                    error
                ))
            })
    };
    let (footprint, area) = known(subject, "subject")?;
    if footprint.outer.is_empty() || area <= 0.0 {
        return Err(unavailable(message!(
            "{subject} has no plan footprint",
            subject
        )));
    }
    let area = if footprint.known_within > 0.0 {
        (footprint.inner.area(), footprint.outer.area())
    } else {
        (area, area)
    };
    // Every union, intersection and difference here is held to the overlay
    // budget (#432); an overlay refusal reads as it always did.
    let overlay = |error: PlanarRefusal| {
        unavailable(message!(
            "the coverage of {subject}: {described}",
            subject,
            described = error.to_string()
        ))
    };
    let mut unmeasured = false;
    // Whether the free region is known only within bounds.
    let mut loose = footprint.known_within > 0.0;
    let (mut rounded, mut band) = (footprint.rounded, footprint.band());
    let (free_inner, free_outer) = match request.reach() {
        EffectReach::Grown | EffectReach::Disc => (Region::empty(), Region::empty()),
        EffectReach::Travel | EffectReach::Visible => {
            let (joined, cut) =
                joined(service, request, &footprint, about, tolerance).map_err(|error| {
                    unavailable(message!(
                        "the coverage of {subject}: {error}",
                        subject,
                        error
                    ))
                })?;
            let (joined_inner, joined_outer) = (joined.inner, joined.outer);
            loose |= joined.known_within > 0.0;
            rounded &= joined.rounded;
            band = band.max(joined.band);
            unmeasured |= cut;
            let (mut all, mut certain) = (Region::empty(), Region::empty());
            for blocker in request.blockers() {
                if service.has_no_body(blocker.object()) {
                    continue;
                }
                let (region, _) = known(blocker.object(), "blocker")?;
                loose |= region.known_within > 0.0;
                rounded &= region.rounded;
                band = band.max(region.band());
                all = planar::union(&all, &region.outer, tolerance).map_err(overlay)?;
                if blocker.is_certain() {
                    certain = planar::union(&certain, &region.inner, tolerance).map_err(overlay)?;
                }
            }
            let free = planar::difference(&joined_inner, &all, tolerance).map_err(overlay)?;
            let mut around =
                planar::difference(&joined_outer, &certain, tolerance).map_err(overlay)?;
            if loose && rounded && !certain.is_empty() {
                around = without_slits(&around, band, tolerance).map_err(overlay)?;
            }
            (free, around)
        }
    };
    // With connections, travel is walked over the joined region but judged
    // only on the subject's part of it, where the covered area is measured.
    let connected = !(request.connected().is_empty() && request.passages().is_empty());
    let judged = |free: &Region, within: &Region| -> Result<Option<Region>, PlanarRefusal> {
        if connected && request.reach() == EffectReach::Travel {
            planar::intersection(free, within, tolerance).map(Some)
        } else {
            Ok(None)
        }
    };
    // The free regions a centre known within so many metres is measured in,
    // most of them within none.
    let mut free: BTreeMap<u64, Free> = BTreeMap::new();
    if matches!(request.reach(), EffectReach::Travel | EffectReach::Visible) {
        let measured = Free {
            judged: [
                judged(&free_inner, &footprint.inner).map_err(overlay)?,
                judged(&free_outer, &footprint.outer).map_err(overlay)?,
            ],
            regions: [free_inner, free_outer],
        };
        free.insert(0.0_f64.to_bits(), measured);
    }
    let clipped = |effect: &Region, footprint: &Region| {
        planar::intersection(effect, footprint, tolerance)
            // An empty sum is a negative zero.
            .map(|within| within.area() + 0.0)
            .map_err(|error| {
                message!(
                    "the overlay could not clip it to the footprint: {described}",
                    described = error.to_string()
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
            EffectReach::Grown => grown(service, object, range, about, tolerance),
            EffectReach::Disc => request
                .centre_of(object)
                .ok_or_else(|| message!("the request states no centre of {object}", object))
                .and_then(|[x, y]| {
                    let centre = Point2::new(x - about[0], y - about[1]);
                    let field = request.field_of(object);
                    whole |= source.is_certain()
                        && field.is_none()
                        && holds(&footprint.outer, centre, range.0);
                    let disc = disc_about(&footprint.outer, centre, range, tolerance)?;
                    within_field(disc, (centre, 0.0), (field, range.1), tolerance)
                }),
            reach => centre(service, object, about).and_then(|(centre, off)| {
                let origin = service.local_origin(&object.source);
                if !free.contains_key(&off.to_bits()) {
                    let known = Free::about(&free[&0.0_f64.to_bits()], off, tolerance)
                        .and_then(|[inner, outer]| {
                            Ok(Free {
                                judged: [
                                    judged(&inner, &footprint.inner)?,
                                    judged(&outer, &footprint.outer)?,
                                ],
                                regions: [inner, outer],
                            })
                        })
                        .map_err(|error| {
                            message!(
                                "the free region about it: {described}",
                                described = error.to_string()
                            )
                        })?;
                    free.insert(off.to_bits(), known);
                }
                let known = &free[&off.to_bits()];
                let one = |inner: bool| {
                    let side = usize::from(!inner);
                    let region = &known.regions[side];
                    let range = if inner { range.0 - off } else { range.1 + off };
                    // A centre on the outline of a region known within bounds
                    // is outside the true one's inner side, or on its outer.
                    let (loose, view) = (loose || off > 0.0, (about, origin));
                    if range < 0.0 || !stands(region, centre, loose, view)? {
                        return Ok(Region::empty());
                    }
                    match reach {
                        EffectReach::Travel => travel(
                            region,
                            known.judged[side].as_ref().unwrap_or(region),
                            centre,
                            range,
                            inner,
                            tolerance,
                        ),
                        _ => visible(region, centre, range, inner, tolerance),
                    }
                };
                let effect = (one(true)?, one(false)?);
                let field = request.field_of(object);
                within_field(effect, (centre, off), (field, range.1), tolerance)
            }),
        }
        .and_then(|(inner, outer)| {
            let areas = (
                clipped(&inner, &footprint.inner)?,
                clipped(&outer, &footprint.outer)?,
            );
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
    let union_area = |union: &Region, footprint: &Region| {
        clipped(union, footprint).map_err(|_| {
            unavailable(message!(
                "the coverage of {subject} cannot be computed",
                subject
            ))
        })
    };
    let lower = if whole {
        area.0
    } else {
        union_area(&inner_union, &footprint.inner)?.clamp(0.0, area.0)
    };
    let upper = if unmeasured {
        area.1
    } else {
        union_area(&outer_union, &footprint.outer)?.clamp(lower, area.1)
    };
    let most_uncovered = if footprint.known_within <= 0.0 {
        None
    } else if whole {
        Some(0.0)
    } else {
        let left = planar::difference(&footprint.outer, &inner_union, tolerance)
            .map_err(overlay)?
            .area();
        Some(left)
    };
    let listed = |list: &[axioval_engine::Participant]| {
        list.iter()
            .map(|participant| participant.object().to_string())
            .collect::<Vec<_>>()
            .listed(",")
    };
    let mut locator = locator!(
        "coverage:{subject}:{reach}:{reaching}",
        subject,
        reach = request.reach().as_str(),
        reaching = reaching(service, request)
    );
    if !(request.connected().is_empty() && request.passages().is_empty()) {
        append(
            &mut locator,
            &locator!(
                ":into={connected}:via={passages}",
                connected = listed(request.connected()),
                passages = listed(request.passages())
            ),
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
            place: None,
        },
    )?;
    #[allow(clippy::float_cmp)]
    let footprint = PlanArea::try_new(
        area.0,
        area.1,
        Evidence {
            source: subject.source.clone(),
            locator: locator!("footprint:{subject}", subject),
            exact: area.0 == area.1,
            witness: None,
            place: None,
        },
    )?;
    let evidence = CoverageEvidence::try_new(subject.clone(), footprint, covered, effects)?;
    match most_uncovered {
        Some(area) => evidence.with_most_uncovered(area),
        None => Ok(evidence),
    }
}

/// `region`, the free one from outside, without the slits the bands leave
/// between a blocker and a room's side, or another blocker, it stands against:
/// shrunk by twice the widest band, which closes any slit two of them leave,
/// and grown by eight times it again. That holds all there was of it but the
/// slits and the last few bands of a corner sharper than 15 degrees.
fn without_slits(
    region: &Region,
    band: f64,
    tolerance: Tolerance,
) -> Result<Region, PlanarRefusal> {
    let [shrunk, _] = planar::bracket(region.polygons(), 2.0 * band, tolerance)?;
    let [_, around] = planar::bracket(&shrunk, 8.0 * band, tolerance)?;
    Ok(Region::new(around, tolerance)?)
}

/// A region inside a true footprint and one around it, both the footprint
/// itself where it is exact.
#[derive(Clone)]
struct Bounds {
    inner: Region,
    outer: Region,
    /// How far the true footprint may lie from the measured one.
    known_within: f64,
    /// Whether that is only the rounding of its corners.
    rounded: bool,
}

impl Bounds {
    /// How far its two regions lie from the measured outline: nothing where
    /// it is exact.
    fn band(&self) -> f64 {
        if self.known_within > 0.0 {
            planar::bracket_width(self.outer.polygons(), self.known_within)
        } else {
            0.0
        }
    }

    fn of(footprint: &Footprint, tolerance: Tolerance) -> Result<Self, String> {
        let polygons = planar::plan_footprint(&footprint.soup, tolerance)
            .map_err(|error| error.to_string())?;
        let region = |polygons: Vec<Polygon>| {
            Region::new(polygons, tolerance).map_err(|error| axioval_ir::wording::debugged(&error))
        };
        let (inner, outer) = if footprint.deviation > 0.0 {
            let [inner, outer] = planar::bracket(&polygons, footprint.deviation, tolerance)
                .map_err(|error| error.to_string())?;
            (region(inner)?, region(outer)?)
        } else {
            let exact = region(polygons)?;
            (exact.clone(), exact)
        };
        Ok(Self {
            inner,
            outer,
            known_within: footprint.deviation,
            rounded: footprint.is_rounded(),
        })
    }
}

/// The free region from inside and from outside, and the parts of them
/// travel is judged on where those are not all.
struct Free {
    regions: [Region; 2],
    judged: [Option<Region>; 2],
}

impl Free {
    /// The free regions for a centre known within `off`.
    fn about(&self, off: f64, tolerance: Tolerance) -> Result<[Region; 2], PlanarRefusal> {
        let [inner, _] = planar::bracket(self.regions[0].polygons(), off, tolerance)?;
        let [_, outer] = planar::bracket(self.regions[1].polygons(), off, tolerance)?;
        Ok([
            Region::new(inner, tolerance)?,
            Region::new(outer, tolerance)?,
        ])
    }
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
                append(&mut cited, &format!("@{least}"));
                if least < most {
                    append(&mut cited, &format!("..{most}"));
                }
            }
            if let Some(centre) = request.centre_of(object) {
                let [x, y] = service.local_origin(&object.source).to_model(centre);
                append(&mut cited, &format!("({x},{y})"));
            }
            cited
        })
        .collect::<Vec<_>>()
        .listed(",");
    if request.has_ranges() {
        sources
    } else {
        locator!(
            "{range_metres}:{sources}",
            range_metres = request.range_metres(),
            sources
        )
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
fn disc_about(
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

/// The part of an effect in its source's field, the source known within `off`
/// of `centre` and reaching `most` at the farthest.
///
/// A place `off` or more within a field is in that of every centre so near;
/// such places are the field of a centre moved into it along its middle.
/// Where the field faces is known within half its bounds' spread, by which it
/// is narrowed inside and widened outside.
fn within_field(
    (inner, outer): (Region, Region),
    (centre, off): (Point2, f64),
    (field, most): (Option<EffectField>, f64),
    tolerance: Tolerance,
) -> Effect {
    let Some(field) = field else {
        return Ok((inner, outer));
    };
    let refused = |error: PlanarRefusal| {
        message!(
            "the field in front of it: {error}",
            error = error.to_string()
        )
    };
    let reach = 2.0 * (most + off) + 1.0;
    let (towards, turn) = field
        .towards
        .map_or((0.0, std::f64::consts::TAU), |(low, high)| {
            (f64::midpoint(low, high), (high - low) / 2.0)
        });
    let cut = |effect: Region, half: f64, forward: f64| -> Result<Region, String> {
        if half >= std::f64::consts::PI || effect.is_empty() {
            return Ok(effect);
        }
        if half <= 0.0 {
            return Ok(Region::empty());
        }
        let by = forward / half.sin();
        let apex = centre + Point2::new(towards.cos(), towards.sin()) * by;
        let field = sector(apex, towards, half, reach + by.abs(), tolerance)?;
        planar::intersection(&effect, &field, tolerance).map_err(refused)
    };
    // Where it may face anywhere nothing is surely in it.
    let narrow = if field.opening.0 >= std::f64::consts::TAU {
        std::f64::consts::PI
    } else {
        field.opening.0 / 2.0 - turn - ROUNDED_ANGLE
    };
    let wide = field.opening.1 / 2.0 + turn + ROUNDED_ANGLE;
    let mut inner = cut(inner, narrow, off)?;
    let mut outer = cut(outer, wide, -off)?;
    if field.from > 0.0 {
        let near = disc(centre, field.from + off, false, tolerance)?;
        inner = planar::difference(&inner, &near, tolerance).map_err(refused)?;
        if field.from > off {
            let near = disc(centre, field.from - off, true, tolerance)?;
            outer = planar::difference(&outer, &near, tolerance).map_err(refused)?;
        }
    }
    Ok((inner, outer))
}

/// What rounding turns a direction by at most, in radians.
const ROUNDED_ANGLE: f64 = 1.0e-12;

/// The sector of half an angle less than half a turn to either side of
/// `towards`, reaching `radius` at least.
fn sector(
    apex: Point2,
    towards: f64,
    half: f64,
    radius: f64,
    tolerance: Tolerance,
) -> Result<Region, String> {
    let step = std::f64::consts::TAU / f64::from(DISC_SIDES);
    let reach = radius / (step / 2.0).cos();
    let sides = (1..=DISC_SIDES)
        .find(|sides| f64::from(*sides) * step >= 2.0 * half)
        .unwrap_or(DISC_SIDES);
    let arc = (0..=sides).map(|index| {
        let angle = towards + half * (2.0 * f64::from(index) / f64::from(sides) - 1.0);
        Point2::new(
            reach.mul_add(angle.cos(), apex.x),
            reach.mul_add(angle.sin(), apex.y),
        )
    });
    Region::new(
        vec![Polygon {
            outer: Ring {
                points: std::iter::once(apex).chain(arc).collect(),
            },
            holes: Vec::new(),
        }],
        tolerance,
    )
    .map_err(|error| {
        message!(
            "the field in front of it: {error}",
            error = axioval_ir::wording::debugged(&error)
        )
    })
}

/// The subject's footprint and its connections as one region: from inside
/// and from outside, and how well it is known.
struct Joined {
    inner: Region,
    outer: Region,
    known_within: f64,
    rounded: bool,
    /// The widest band of its rounded parts ([`Bounds::band`]).
    band: f64,
}

/// The subject's footprint joined with its connections: with the certain
/// ones (inner) and with every one (outer), and whether one could not be
/// measured and was left out.
fn joined(
    service: &AxiolidPlanAreaService,
    request: &CoverageRequest,
    footprint: &Bounds,
    about: [f64; 2],
    tolerance: Tolerance,
) -> Result<(Joined, bool), String> {
    let mut outer = footprint.outer.clone();
    let mut certain = vec![(footprint.clone(), request.subject())];
    let (mut known_within, mut rounded) = (footprint.known_within, footprint.rounded);
    let mut cut = false;
    let failed = |object: &ObjectId, error: &PlanarRefusal| {
        message!(
            "joining {object}: {described}",
            object,
            described = error.to_string()
        )
    };
    for connection in request.connected().iter().chain(request.passages()) {
        let object = connection.object();
        let Ok(region) = connection_region(service, object, about, tolerance) else {
            cut = true;
            continue;
        };
        known_within = known_within.max(region.known_within);
        rounded &= region.rounded;
        outer = planar::union(&outer, &region.outer, tolerance)
            .map_err(|error| failed(object, &error))?;
        if connection.is_certain() {
            certain.push((region, object));
        }
    }
    // Rounded parts are joined with their bands, which are then taken off
    // the whole, a part grown by its own losing it twice (see the module's
    // documentation).
    let band = certain
        .iter()
        .filter(|(part, _)| part.rounded)
        .map(|(part, _)| part.band())
        .fold(0.0, f64::max);
    let mut inner = Region::empty();
    for (part, object) in certain.iter().filter(|(part, _)| part.rounded) {
        inner = planar::union(&inner, &part.outer, tolerance)
            .map_err(|error| failed(object, &error))?;
    }
    if band > 0.0 {
        let [shrunk, _] = planar::bracket(inner.polygons(), 2.0 * band, tolerance)
            .map_err(|error| failed(request.subject(), &error))?;
        inner = Region::new(shrunk, tolerance)
            .map_err(|error| failed(request.subject(), &error.into()))?;
    }
    for (part, object) in certain.iter().filter(|(part, _)| !part.rounded) {
        inner = planar::union(&inner, &part.inner, tolerance)
            .map_err(|error| failed(object, &error))?;
    }
    let joined = Joined {
        inner,
        outer,
        known_within,
        rounded,
        band,
    };
    Ok((joined, cut))
}

/// A connected space's or passage's footprint: its body's, or for a
/// bodiless opening the void the host registered.
fn connection_region(
    service: &AxiolidPlanAreaService,
    object: &ObjectId,
    about: [f64; 2],
    tolerance: Tolerance,
) -> Result<Bounds, String> {
    let footprint = if service.has_no_body(object) {
        service.known_void(object, about)?
    } else {
        service
            .known(object, about)
            .map_err(|error| error.to_string())?
    };
    Bounds::of(&footprint, tolerance)
        .map_err(|error| message!("the footprint of {object}: {error}", object, error))
}

/// The footprint dilated by the least `range` from inside and by the largest
/// from outside the true dilation. A bodiless source covers nothing.
fn grown(
    service: &AxiolidPlanAreaService,
    object: &ObjectId,
    (least, most): (f64, f64),
    about: [f64; 2],
    tolerance: Tolerance,
) -> Effect {
    if service.has_no_body(object) {
        return Ok((Region::empty(), Region::empty()));
    }
    let source = connection_region(service, object, about, tolerance)?;
    let grown = |region, kind, range| {
        planar::morphology(region, kind, range, tolerance).map_err(|error| {
            message!(
                "{object} grown by {range} m: {described}",
                object,
                range,
                described = error.to_string()
            )
        })
    };
    Ok((
        grown(&source.inner, Morphology::DilateInner, least)?,
        grown(&source.outer, Morphology::DilateOuter, most)?,
    ))
}

/// The centroid of a source's footprint, and how far the true one may lie
/// from it.
fn centre(
    service: &AxiolidPlanAreaService,
    object: &ObjectId,
    about: [f64; 2],
) -> Result<(Point2, f64), String> {
    if service.has_no_body(object) {
        return Err(message!("{object} has no body, so no centre", object));
    }
    let footprint = service
        .known(object, about)
        .map_err(|error| error.to_string())?;
    if footprint.area <= 0.0 {
        return Err(message!(
            "{object} has no plan footprint, so no centre",
            object
        ));
    }
    let ((x, y), off) =
        AxiolidPlanSpanService::centre_of(object, &footprint).map_err(|error| error.to_string())?;
    Ok((Point2::new(x, y), off))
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

/// Whether the centre stands in the free region: not outside it, where the
/// effect is empty; an error on its boundary, unless the region is `loose`,
/// known within bounds, so that its boundary is not the true one's.
fn stands(
    free: &Region,
    centre: Point2,
    loose: bool,
    (about, origin): ([f64; 2], axioval_engine::LocalOrigin),
) -> Result<bool, String> {
    if free.is_empty() {
        return Ok(false);
    }
    match locate(free, centre) {
        Some(inside) => Ok(inside),
        None if loose => Ok(false),
        None => {
            // Reported in model coordinates (#372).
            let [x, y] = origin.to_model([centre.x + about[0], centre.y + about[1]]);
            Err(message!(
                "the centre ({x:.6}, {y:.6}) lies on the boundary of the free region",
                x,
                y
            ))
        }
    }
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
    .map_err(|error| {
        message!(
            "the range's disc: {error}",
            error = axioval_ir::wording::debugged(&error)
        )
    })
}

/// How much farther, in metres, a free region is shrunk or grown where its
/// view is refused as it is, least first.
const STEPS: [f64; 3] = [1e-6, 1e-5, 1e-4];

/// What the centre sees of the free region. Where edges of it nearly
/// coincide, as those of a wall flush with a room's side do once either is
/// known only within bounds, the view may have corners the overlay refuses:
/// it is then taken of a region a little smaller (`inner`) or larger, which
/// is seen less or more of, without them.
fn seen(
    free: &Region,
    centre: Point2,
    inner: bool,
    tolerance: Tolerance,
) -> Result<Region, String> {
    let refused = match free.visibility_polygon(centre, tolerance) {
        Ok(seen) => return Ok(seen),
        Err(error) => message!(
            "the view from the centre: {error}",
            error = axioval_ir::wording::debugged(&error)
        ),
    };
    for by in STEPS {
        let Ok([less, more]) = planar::bracket(free.polygons(), by, tolerance) else {
            continue;
        };
        let Ok(region) = Region::new(if inner { less } else { more }, tolerance) else {
            continue;
        };
        if locate(&region, centre) == Some(true)
            && let Ok(seen) = region.visibility_polygon(centre, tolerance)
        {
            return Ok(seen);
        }
    }
    Err(refused)
}

/// What the centre sees of the free region, within the range.
fn visible(
    free: &Region,
    centre: Point2,
    range: f64,
    inner: bool,
    tolerance: Tolerance,
) -> Result<Region, String> {
    if range <= 0.0 {
        return Ok(Region::empty());
    }
    let seen = seen(free, centre, inner, tolerance)?;
    planar::intersection(&seen, &disc(centre, range, inner, tolerance)?, tolerance).map_err(
        |error| {
            message!(
                "the view within range: {described}",
                described = error.to_string()
            )
        },
    )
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
) -> Result<Region, String> {
    let map = distance_map(free.polygons(), &[], &[centre]).map_err(|error| {
        message!(
            "the travel distances from the centre: {error}",
            error = axioval_ir::wording::debugged(&error)
        )
    })?;
    let mut cells = BinaryHeap::new();
    for polygon in judged.polygons() {
        for piece in trapezoids(&Plan::piece(polygon.clone())) {
            let points = &piece.outer.points;
            for index in 1..points.len().saturating_sub(1) {
                cells.push(Cell::of(
                    [points[0], points[index], points[index + 1]],
                    0,
                    cells.len(),
                ));
            }
        }
    }
    let mut reached: Vec<Ring> = Vec::new();
    let mut budget = CELL_BUDGET;
    let mut made = cells.len();
    while let Some(Cell {
        radius,
        centroid: g,
        corners,
        depth,
        ..
    }) = cells.pop()
    {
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
                    cells.push(Cell::of(child, depth + 1, made));
                    made += 1;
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

/// A convex cell of the free region still to be judged: the widest first,
/// among equals the first made, so that the budget is spent where most is
/// open rather than on the last cell cut.
struct Cell {
    /// The farthest corner from its centroid.
    radius: f64,
    centroid: Point2,
    corners: [Point2; 3],
    depth: u32,
    made: usize,
}

impl Cell {
    fn of(corners: [Point2; 3], depth: u32, made: usize) -> Self {
        let centroid = Point2::new(
            (corners[0].x + corners[1].x + corners[2].x) / 3.0,
            (corners[0].y + corners[1].y + corners[2].y) / 3.0,
        );
        Self {
            radius: corners
                .iter()
                .map(|corner| (*corner - centroid).length())
                .fold(0.0, f64::max),
            centroid,
            corners,
            depth,
            made,
        }
    }
}

impl Ord for Cell {
    fn cmp(&self, other: &Self) -> Ordering {
        self.radius
            .total_cmp(&other.radius)
            .then(other.made.cmp(&self.made))
    }
}

impl PartialOrd for Cell {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl PartialEq for Cell {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for Cell {}

/// The union of the reached travel cells as a region, held to the overlay
/// budget (#432).
fn united_cells(reached: &[Ring], tolerance: Tolerance) -> Result<Region, String> {
    let cells = |error: PlanarRefusal| {
        message!(
            "the travel cells within range: {described}",
            described = error.to_string()
        )
    };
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
            refused.to_string().ends_with(&format!(
                "past the disc morphology budget of {DISC_PAIRS} pairs"
            )),
            "{}",
            refused.to_string()
        );
    }
}
