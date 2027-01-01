//! How much of the region two bodies share a cover leaves uncovered (#625).
//!
//! ADR 0004: this module measures areas; how much may stay uncovered is a
//! rule's decision.
//!
//! # The region
//!
//! In plan it is the overlap of the two footprints. Between faces it is what
//! a face of the subject and a facing one of the other share, seen square to
//! them: the two are taken into a frame whose `z` is the face's normal, where
//! the same overlap answers. A face is the triangles of one plane, told by
//! how far their corners lie off it and never by the normal of a sliver. A
//! facing triangle tilted a little against the plane is no face it shares; it
//! may be meant as one, so its overlap widens every upper bound. Regions of
//! several faces add up.
//!
//! # The uncovered part
//!
//! With the subject's face `A`, the others' `B` and the cover `C`, the region
//! `A n B` less `C` has the area `|A n (B u C)| - |A n C|`: two overlaps of the
//! bodies' own triangles, never of a region already cut, whose corners the
//! overlay's snapping has moved. Several others at different heights each have
//! a space between of their own; a spot is uncovered where any of them is, so
//! the uncovered area lies between the greatest of theirs and their sum.
//!
//! # Between
//!
//! A cover between the two is cut to the slab from the subject's surface to
//! the other's ([`crate::elevation`]'s cut, cross-sections included). Where a
//! surface is not level, the sure slab is the part of height between the two
//! wherever they lie, the possible one reaches from the lowest of the lower
//! surface to the highest of the upper.
//!
//! # Uncertainty
//!
//! A cover grows as [`crate::plan_area`]'s do, bracketed by its deviation. The
//! subject's and the others' deviations move the region's outline: every bound
//! widens by the bands along both. A curved body has no faces to share here
//! and is refused; covers may be curved.

use axiolid_core::{Point3, Tolerance, Vec3};
use axiolid_overlay::Polygon;
use axioval_engine::{PlanAreaError, RegionCover, RegionCoverRequest, RegionMeeting};
use axioval_ir::wording::Listed as _;
use axioval_ir::{Evidence, ObjectId};

use crate::elevation;
use crate::face_normals::signed_volume;
use crate::geometry::{ROUNDED_WITHIN, Triangle};
use crate::plan_area::{AxiolidPlanAreaService, band, rounded, tolerance};
use crate::planar::{
    Disc, PlanarRefusal, grown_outline, grown_polygons, grown_region, measured_footprint,
    polygons_overlap_area, projected_polygons, ring_perimeter, snapping_area, united,
};
use crate::proximity::bodies::{BodyKey, indexed};
use crate::walking_surface::coordinate_rounding;

/// How far a corner may lie off the plane of its face, in metres.
const FLAT: f64 = 1e-5;

/// How deep, in metres, two faces may reach into each other and still meet.
const INTO: f64 = 1e-3;

/// How far a slab's sides move, in metres, for a cover resting on them.
const SLAB: f64 = 1e-7;

/// How far apart, in metres, computing it in a turned frame may leave a
/// corner two bodies share.
const TURNED: f64 = 2e-9;

/// The least growth drawn as polygons, in metres, as in plan.
const DRAWN: f64 = 1e-6;

/// The cosine from which a facing triangle may be meant as parallel: ten
/// degrees.
const PARALLEL: f64 = 0.985;

/// Pairs of a subject's plane and another's triangle compared at most.
const PAIRS: usize = 20_000_000;

type Bounds = (f64, f64);

/// A body in the frame measured in.
#[derive(Clone)]
struct Body {
    soup: Vec<Triangle>,
    deviation: f64,
    /// Whether it is closed, and then the sign its normals look outward by.
    outward: Option<f64>,
}

impl Body {
    fn read(service: &AxiolidPlanAreaService, object: &ObjectId) -> Result<Self, PlanAreaError> {
        let (soup, deviation) = service.shadow(object)?;
        let outward = indexed(&BodyKey::new(service.geometry(), object, false))
            .is_ok_and(|body| body.solid)
            .then(|| signed_volume(&soup))
            .filter(|volume| *volume != 0.0)
            .map(f64::signum);
        Ok(Self {
            soup,
            deviation,
            outward,
        })
    }

    /// The body in the frame of `axes` about `origin`.
    fn framed(&self, origin: Point3, [u, v, n]: [Vec3; 3]) -> Self {
        let to = |point: &Point3| {
            let p = *point - origin;
            Point3::new(p.dot(u), p.dot(v), p.dot(n))
        };
        Self {
            soup: self
                .soup
                .iter()
                .map(|triangle| [to(&triangle[0]), to(&triangle[1]), to(&triangle[2])])
                .collect(),
            ..*self
        }
    }

    fn heights(&self) -> Bounds {
        heights(self.soup.iter())
    }

    /// The heights of its surface looking up, or down; of all of it where
    /// it has no outside.
    fn looking(&self, up: bool) -> Bounds {
        let Some(outward) = self.outward else {
            return self.heights();
        };
        let found = heights(self.soup.iter().filter(|triangle| {
            let z = normal(triangle).z * outward;
            if up { z > 0.0 } else { z < 0.0 }
        }));
        if found.0 <= found.1 {
            found
        } else {
            self.heights()
        }
    }
}

fn normal([a, b, c]: &Triangle) -> Vec3 {
    (*b - *a).cross(*c - *a)
}

fn heights<'t>(soup: impl Iterator<Item = &'t Triangle>) -> Bounds {
    soup.flatten()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), p| {
            (low.min(p.z), high.max(p.z))
        })
}

/// The heights a cover has to lie between: surely, and possibly. `None`
/// where there is no such height.
#[derive(Clone, Copy)]
struct Slab {
    sure: Option<Bounds>,
    possible: Option<Bounds>,
}

/// One other surface over a face of the subject.
struct Part {
    facing: Vec<Triangle>,
    /// `None` where a cover counts at any height.
    slab: Option<Slab>,
}

/// A face of the subject and everything it shares a region with, in the
/// frame of the face.
struct Face {
    own: Vec<Triangle>,
    parts: Vec<Part>,
    /// What may be shared beside: triangles tilted against the face.
    tilted: Vec<Triangle>,
    covers: Vec<Body>,
    /// The deviations of the subject and of the others.
    deviation: [f64; 2],
}

/// The areas of a region, its uncovered part.
#[derive(Clone, Copy, Default)]
struct Areas {
    region: Bounds,
    uncovered: Bounds,
    covered: Bounds,
}

/// The polygons a cover surely fills and may fill, and those along its
/// outline the sure ones may be too large by.
#[derive(Default)]
struct Filled {
    sure: Vec<Polygon>,
    lost: Vec<Polygon>,
    possible: Vec<Polygon>,
    /// The area either may be off by along outlines known too closely to
    /// draw a band about.
    fine: f64,
}

fn plan_box<'t>(soup: impl Iterator<Item = &'t Triangle>) -> [f64; 4] {
    soup.flatten().fold(
        [
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        ],
        |[a, b, c, d], p| [a.min(p.x), b.min(p.y), c.max(p.x), d.max(p.y)],
    )
}

/// Why a face was not measured: the overlay, or the cut of a cover.
enum Refused {
    Overlay(PlanarRefusal),
    Cut(PlanAreaError),
}

impl From<PlanarRefusal> for Refused {
    fn from(refusal: PlanarRefusal) -> Self {
        Self::Overlay(refusal)
    }
}

impl Face {
    /// What the covers fill of the face, cut to `slab`, grown by `growth`.
    fn filled(
        &self,
        slab: Option<Slab>,
        growth: f64,
        tolerance: Tolerance,
        object: &ObjectId,
    ) -> Result<Filled, Refused> {
        let own = plan_box(self.own.iter());
        let mut filled = Filled::default();
        for body in &self.covers {
            let d = body.deviation;
            let its = plan_box(body.soup.iter());
            let reach = growth.max(DRAWN) * std::f64::consts::SQRT_2 + d;
            if its[0] - reach > own[2]
                || own[0] - reach > its[2]
                || its[1] - reach > own[3]
                || own[1] - reach > its[3]
            {
                continue;
            }
            let (sure, possible) = if let Some(slab) = slab {
                let wide = SLAB + self.deviation[0] + self.deviation[1] + d;
                let cut = |bounds: Option<Bounds>, wide: f64, all: bool| {
                    let Some((low, high)) = bounds.map(|(a, b)| (a - wide, b + wide)) else {
                        return Ok(Vec::new());
                    };
                    let (least, most) = body.heights();
                    if low >= high || most < low || least > high {
                        return Ok(Vec::new());
                    }
                    if body.outward.is_none() && all {
                        // Without an inside, what lies in the slab of a body
                        // reaching through it cannot be told.
                        return Ok(projected_polygons(&body.soup));
                    }
                    elevation::slab(
                        &body.soup,
                        (low, high),
                        body.outward.is_some(),
                        tolerance,
                        object,
                    )
                    .map_err(Refused::Cut)
                };
                (
                    cut(slab.sure, -wide, false)?,
                    cut(slab.possible, wide, true)?,
                )
            } else {
                (Vec::new(), Vec::new())
            };
            let grown = |region: &[Polygon], by: f64, disc: Disc| {
                if slab.is_some() {
                    grown_region(region, by, disc)
                } else {
                    grown_polygons(&body.soup, by, disc)
                }
            };
            if growth == 0.0 && 0.0 < d && d < DRAWN {
                for polygons in [&sure, &possible] {
                    let outline: f64 = united(grown(polygons, 0.0, Disc::Inscribed), tolerance)?
                        .iter()
                        .flat_map(|polygon| std::iter::once(&polygon.outer).chain(&polygon.holes))
                        .map(ring_perimeter)
                        .sum();
                    filled.fine += band(outline, d);
                }
                filled.sure.extend(grown(&sure, 0.0, Disc::Inscribed));
                filled
                    .possible
                    .extend(grown(&possible, 0.0, Disc::Inscribed));
                continue;
            }
            if growth >= d {
                filled
                    .sure
                    .extend(grown(&sure, growth - d, Disc::Inscribed));
            } else {
                // The cover as measured, less the band its outline may lie
                // within.
                let polygons = grown(&sure, 0.0, Disc::Inscribed);
                filled.lost.extend(grown_outline(
                    &united(polygons.clone(), tolerance)?,
                    d,
                    Disc::Circumscribed,
                ));
                filled.sure.extend(polygons);
            }
            filled
                .possible
                .extend(grown(&possible, growth + d, Disc::Circumscribed));
        }
        Ok(filled)
    }

    /// The part of the overlap of the face and `facing` outside `cover`.
    fn outside(
        &self,
        facing: &[Triangle],
        cover: &[Polygon],
        tolerance: Tolerance,
    ) -> Result<f64, PlanarRefusal> {
        let own = || projected_polygons(&self.own);
        let mut either = projected_polygons(facing);
        either.extend_from_slice(cover);
        Ok((polygons_overlap_area(own(), either, tolerance)?
            - polygons_overlap_area(own(), cover.to_vec(), tolerance)?)
        .max(0.0))
    }

    /// As [`Self::outside`]; past the overlay budget over the cover united,
    /// with what its snapping may have moved.
    fn left(
        &self,
        facing: &[Triangle],
        cover: &[Polygon],
        tolerance: Tolerance,
    ) -> Result<Bounds, PlanarRefusal> {
        match self.outside(facing, cover, tolerance) {
            Ok(area) => Ok((area, area)),
            Err(refusal) if refusal.is_budget() => {
                let cover = united(cover.to_vec(), tolerance)?;
                let moved = 2.0 * snapping_area(&cover);
                let area = self.outside(facing, &cover, tolerance)?;
                Ok(((area - moved).max(0.0), area + moved))
            }
            Err(refusal) => Err(refusal),
        }
    }

    fn measure(
        &self,
        growth: f64,
        tolerance: Tolerance,
        object: &ObjectId,
    ) -> Result<Areas, Refused> {
        let facing: Vec<Triangle> = self
            .parts
            .iter()
            .flat_map(|part| &part.facing)
            .copied()
            .collect();
        let shared = |soup: &[Triangle]| {
            polygons_overlap_area(
                projected_polygons(&self.own),
                projected_polygons(soup),
                tolerance,
            )
        };
        let region = shared(&facing)?;
        let beside = if self.tilted.is_empty() {
            0.0
        } else {
            shared(&self.tilted)?
        };
        let mut slack = 0.0;
        for (soup, deviation) in [(&self.own, self.deviation[0]), (&facing, self.deviation[1])] {
            if deviation > 0.0 && !soup.is_empty() {
                slack += band(measured_footprint(soup, tolerance)?.1, deviation);
            }
        }
        let region = ((region - slack).max(0.0), region + slack + beside);
        let (mut least, mut most) = (0.0_f64, 0.0_f64);
        for part in &self.parts {
            let filled = self.filled(part.slab, growth, tolerance, object)?;
            let low = self.left(&part.facing, &filled.possible, tolerance)?.0;
            let high = self.left(&part.facing, &filled.sure, tolerance)?.1;
            least = least.max(low - slack - filled.fine);
            let lost =
                polygons_overlap_area(projected_polygons(&self.own), filled.lost, tolerance)?;
            most += high + slack + filled.fine + lost;
        }
        let most = (most + beside).min(region.1);
        let uncovered = (least.clamp(0.0, most), most);
        Ok(Areas {
            region,
            uncovered,
            covered: (
                (region.0 - uncovered.1).max(0.0),
                (region.1 - uncovered.0).max(0.0),
            ),
        })
    }

    /// Everything in it with its corners within `rounding` settled together, each body's
    /// deviation grown by how far that may have moved them.
    fn settled(&self, rounding: f64) -> Option<Self> {
        let soups = || {
            std::iter::once(&self.own)
                .chain(self.parts.iter().map(|part| &part.facing))
                .chain(std::iter::once(&self.tilted))
                .chain(self.covers.iter().map(|body| &body.soup))
        };
        let all: Vec<Triangle> = soups().flatten().copied().collect();
        let settled = rounded::settle(&all, rounding)?;
        let mut rest = settled.soup.into_iter();
        let mut take =
            |soup: &Vec<Triangle>| -> Vec<Triangle> { rest.by_ref().take(soup.len()).collect() };
        let by = settled.deviation;
        Some(Self {
            own: take(&self.own),
            parts: self
                .parts
                .iter()
                .map(|part| Part {
                    facing: take(&part.facing),
                    slab: part.slab,
                })
                .collect(),
            tilted: take(&self.tilted),
            covers: self
                .covers
                .iter()
                .map(|body| Body {
                    soup: take(&body.soup),
                    deviation: body.deviation + by,
                    outward: body.outward,
                })
                .collect(),
            deviation: self.deviation.map(|deviation| deviation + by),
        })
    }
}

/// The plan region as one face looking up, about a point of the subject's.
fn plan(request: &RegionCoverRequest, own: &Body, others: &[Body], covers: &[Body]) -> Vec<Face> {
    let Some(corner) = own.soup.first().map(|triangle| triangle[0]) else {
        return Vec::new();
    };
    let origin = Point3::new(corner.x.floor(), corner.y.floor(), 0.0);
    let axes = [
        Vec3::new(1.0, 0.0, 0.0),
        Vec3::new(0.0, 1.0, 0.0),
        Vec3::new(0.0, 0.0, 1.0),
    ];
    let about = |body: &Body| body.framed(origin, axes);
    let own = about(own);
    let others: Vec<Body> = others.iter().map(about).collect();
    let parts = if request.between() {
        others
            .iter()
            .map(|other| Part {
                slab: Some(space(&own, other)),
                facing: other.soup.clone(),
            })
            .collect()
    } else {
        vec![Part {
            facing: others.iter().flat_map(|body| &body.soup).copied().collect(),
            slab: None,
        }]
    };
    let deviation = others.iter().map(|body| body.deviation).fold(0.0, f64::max);
    vec![Face {
        parts,
        tilted: Vec::new(),
        covers: covers.iter().map(about).collect(),
        deviation: [own.deviation, deviation],
        own: own.soup,
    }]
}

/// The heights between two bodies above one another.
fn space(own: &Body, other: &Body) -> Slab {
    let (mine, its) = (own.heights(), other.heights());
    let rounding = 2.0 * SLAB + own.deviation + other.deviation;
    let (below, above) = if mine.1 <= its.0 + rounding {
        (own, other)
    } else if its.1 <= mine.0 + rounding {
        (other, own)
    } else {
        // They reach past each other: nothing surely lies between.
        return Slab {
            sure: None,
            possible: Some((mine.0.min(its.0), mine.1.max(its.1))),
        };
    };
    let sure = (below.heights().1, above.heights().0);
    let possible = (below.looking(true).0, above.looking(false).1);
    let room = |(low, high): Bounds| (high - low > rounding).then_some((low, high));
    Slab {
        sure: room(sure),
        possible: room(possible),
    }
}

/// The unit axes of a frame whose third is `n`.
fn axes(n: Vec3) -> [Vec3; 3] {
    let up = if n.z.abs() < 0.9 {
        Vec3::new(0.0, 0.0, 1.0)
    } else {
        Vec3::new(1.0, 0.0, 0.0)
    };
    let u = up.cross(n);
    let u = u * (1.0 / u.length());
    [u, n.cross(u), n]
}

/// Every face of the subject another's looks at from within `gap`.
#[allow(clippy::too_many_lines)] // One plane, then what looks at it.
fn faces(
    request: &RegionCoverRequest,
    gap: f64,
    own: &Body,
    others: &[Body],
    covers: &[Body],
) -> Result<Vec<Face>, PlanAreaError> {
    let deviation = others.iter().map(|body| body.deviation).fold(0.0, f64::max);
    let flat = FLAT + 2.0 * (own.deviation + deviation);
    let mut order: Vec<(usize, Vec3)> = own.soup.iter().map(normal).enumerate().collect();
    order.sort_by(|a, b| b.1.length().total_cmp(&a.1.length()));
    let sides: &[f64] = match own.outward {
        Some(outward) if outward < 0.0 => &[-1.0],
        Some(_) => &[1.0],
        // An open surface looks both ways.
        None => &[1.0, -1.0],
    };
    let facing_count: usize = others.iter().map(|body| body.soup.len()).sum();
    let mut found = Vec::new();
    let mut compared = 0_usize;
    for side in sides {
        let mut taken = vec![false; own.soup.len()];
        for (seed, along) in &order {
            if taken[*seed] || along.length() < 1e-12 {
                continue;
            }
            compared += own.soup.len() + facing_count;
            if compared > PAIRS {
                return Err(PlanAreaError::Unavailable(message!(
                    "{object} has too many faces to tell which meet another's",
                    object = request.object()
                )));
            }
            let n = *along * (side / along.length());
            let origin = own.soup[*seed][0];
            let height = |p: &Point3| (*p - origin).dot(n);
            let mut members = Vec::new();
            for (index, triangle) in own.soup.iter().enumerate() {
                let looks = normal(triangle).dot(n) * side;
                if !taken[index]
                    && triangle.iter().all(|p| height(p).abs() <= flat)
                    && (index == *seed || own.outward.is_none() || looks >= 0.0)
                {
                    taken[index] = true;
                    members.push(*triangle);
                }
            }
            let mut level: Vec<(f64, Triangle)> = Vec::new();
            let mut tilted = Vec::new();
            for other in others {
                for triangle in &other.soup {
                    let across = normal(triangle);
                    let size = across.length();
                    if size < 1e-12 {
                        continue;
                    }
                    let looks = across.dot(n) / size;
                    let looks = other
                        .outward
                        .map_or(-looks.abs(), |outward| looks * outward);
                    let at = triangle.map(|p| height(&p));
                    let low = at.into_iter().fold(f64::INFINITY, f64::min);
                    let high = at.into_iter().fold(f64::NEG_INFINITY, f64::max);
                    if looks >= -0.5 || low > gap + flat || high < -gap.min(INTO) - flat {
                        continue;
                    }
                    if high - low <= 2.0 * flat {
                        level.push((f64::midpoint(low, high), *triangle));
                    } else if looks <= -PARALLEL {
                        tilted.push(*triangle);
                    }
                }
            }
            if level.is_empty() && tilted.is_empty() {
                continue;
            }
            let axes = axes(n);
            let frame = |soup: Vec<Triangle>| {
                Body {
                    soup,
                    deviation: 0.0,
                    outward: None,
                }
                .framed(origin, axes)
                .soup
            };
            level.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut parts: Vec<(f64, f64, Vec<Triangle>)> = Vec::new();
            for (at, triangle) in level {
                match parts.last_mut() {
                    Some((_, last, held)) if !request.between() || at - *last <= 2.0 * flat => {
                        *last = at;
                        held.push(triangle);
                    }
                    _ => parts.push((at, at, vec![triangle])),
                }
            }
            found.push(Face {
                own: frame(members),
                parts: parts
                    .into_iter()
                    .map(|(low, high, facing)| Part {
                        slab: request.between().then(|| {
                            let room = (low > 2.0 * flat).then_some(());
                            Slab {
                                sure: room.map(|()| (0.0, low)),
                                possible: room.map(|()| (0.0, high)),
                            }
                        }),
                        facing: frame(facing),
                    })
                    .collect(),
                tilted: frame(tilted),
                covers: covers
                    .iter()
                    .map(|body| body.framed(origin, axes))
                    .collect(),
                deviation: [own.deviation, deviation],
            });
        }
    }
    Ok(found)
}

/// Measures `request` over the plan-area service's bodies.
pub(crate) fn measure(
    service: &AxiolidPlanAreaService,
    request: &RegionCoverRequest,
) -> Result<RegionCover, PlanAreaError> {
    let object = request.object();
    let read = |objects: &[ObjectId]| {
        objects
            .iter()
            .map(|id| Body::read(service, id))
            .collect::<Result<Vec<_>, _>>()
    };
    let own = Body::read(service, object)?;
    let (others, covers) = (read(request.others())?, read(request.cover())?);
    let (faces, meeting) = match request.meeting() {
        RegionMeeting::Plan => (plan(request, &own, &others, &covers), "plan".to_owned()),
        RegionMeeting::Face { gap } => {
            let bodies = std::iter::once(object).chain(request.others());
            if let Some((curved, _)) = bodies
                .zip(std::iter::once(&own).chain(&others))
                .find(|(_, body)| body.deviation > ROUNDED_WITHIN)
            {
                return Err(PlanAreaError::Unavailable(message!(
                    "{curved} is a tessellation of curved faces, so which of them meet another's is not known",
                    curved
                )));
            }
            (
                faces(request, gap, &own, &others, &covers)?,
                format!("face:{gap}"),
            )
        }
    };
    let tolerance = tolerance()?;
    let growth = request.growth_metres();
    let mut total = Areas::default();
    let mut exact = std::iter::once(&own)
        .chain(&others)
        .chain(&covers)
        .all(|body| body.deviation == 0.0);
    for face in &faces {
        let mut measured = face.measure(growth, tolerance, object);
        // Corners meant as one, rounded apart by the turn into the frame, by
        // a placement far out or as they were written: settled no farther
        // than the overlay needs.
        let written = coordinate_rounding(
            std::iter::once(&face.own)
                .chain(face.covers.iter().map(|body| &body.soup))
                .flatten()
                .flatten(),
        );
        for rounding in [TURNED, 10.0 * TURNED, written] {
            if !matches!(&measured, Err(Refused::Overlay(refusal)) if !refusal.is_budget()) {
                break;
            }
            if let Some(settled) = face.settled(rounding) {
                measured = settled.measure(growth, tolerance, object);
                exact &= rounding <= 10.0 * TURNED;
            }
        }
        let areas = measured.map_err(|refused| match refused {
            Refused::Cut(error) => error,
            Refused::Overlay(refusal) => PlanAreaError::Unavailable(message!(
                "the region {object} shares cannot be computed{note}",
                object,
                note = refusal.note()
            )),
        })?;
        let add = |a: Bounds, b: Bounds| (a.0 + b.0, a.1 + b.1);
        total = Areas {
            region: add(total.region, areas.region),
            uncovered: add(total.uncovered, areas.uncovered),
            covered: add(total.covered, areas.covered),
        };
    }
    let named = |objects: &[ObjectId]| {
        objects
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .listed(",")
    };
    let locator = locator!(
        "region-cover:{object}:{meeting}:{growth}:{others}|{cover}{between}",
        object,
        meeting,
        growth,
        others = named(request.others()),
        cover = named(request.cover()),
        between = if request.between() { ";between" } else { "" }
    );
    RegionCover::try_new(
        object.clone(),
        total.region,
        total.uncovered,
        total.covered,
        Evidence {
            source: service.source().clone(),
            locator,
            exact,
            witness: None,
            place: None,
        },
    )
}
