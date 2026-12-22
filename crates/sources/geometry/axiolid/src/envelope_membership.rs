//! Envelope membership derived from geometry.
//!
//! ADR 0004: this module measures. It reports which objects the model DECLARES
//! to be on the envelope and which objects geometry DERIVES as being there;
//! whether those two sets agreeing matters is the capability's decision.
//!
//! ADR 0001 compliance: the declared set arrives as engine IR (`ObjectId`),
//! supplied by whichever adapter read the model. This crate never imports an
//! IFC type, so accepting declarations as data creates no combined adapter --
//! a proprietary CAD host supplies its own declarations the same way.
//!
//! # What decides one object
//!
//! Let `R` be the plan region all bounding objects cover together, whatever
//! storey each stands on, and `F` an object's plan footprint. The object is
//! on the envelope when `F` covers part of `R` and also leaves it or comes
//! within `t` = `HULL_TOLERANCE_METRES` of its outline.
//!
//! # Why a local derivation is sound (#509)
//!
//! Both conditions read `R` only within `t` of `F`: areas inside `F` itself,
//! and outline points at most `t` from its edges. Whether a point `p` is in
//! `R`, or on its outline, depends only on the bounding objects whose
//! footprint comes arbitrarily near `p`. So **a bounding object more than
//! `t` from `F` in plan cannot change the answer, whatever its shape**, and
//! no object that bounds nothing ever can. `CLEAR` is that reach, with
//! room for rounding.
//!
//! The influence is bounded in plan, not in height: a room two storeys below
//! covers the same plan points as the one beside the wall. A derivation of
//! one storey alone would therefore answer another question wherever storeys
//! differ in outline, and is not made. What the bound separates is
//! *connected parts*: groups of bounding objects whose boxes come within
//! `CLEAR` of one another. Each part is united on its own, so a part past
//! the overlay budget leaves the others decided; an object beside it is then
//! read against only the bounding objects whose footprints its own shadow
//! comes near.
//!
//! Courtyards, light wells and atriums need nothing of their own: a well no
//! bounding object covers on any storey is a hole of `R` with an outline
//! like any other, a space spanning storeys covers its plan once, and a well
//! covered on one storey only is no hole.
//!
//! # What a body that is not known leaves open
//!
//! `R` is certain outside the closed set `U` where a bounding object is not
//! known, and `R` always holds the union `E` of the exactly measured ones:
//!
//! - an unmeasured bounding object lies within its certified boxes (#507);
//! - one tessellated within `d` differs from its mesh's footprint only
//!   within `d` of that footprint's own outline, as a footprint's area is
//!   widened everywhere else in this crate;
//! - one whose footprint the overlay refuses, by budget or as degenerate,
//!   lies within its mesh's box.
//!
//! Each triangle of `F` farther than `CLEAR` from `U` is read as if all
//! were known. One nearer is still decided where it lies inside `E`, clear
//! of its outline: more covering can neither uncover it nor bring the
//! outline nearer. Of any other, only what holds for every region between
//! `E` and `E ∪ U` is used. An object is reported on or off the envelope
//! when that suffices, and is undecided otherwise, naming the body.
//!
//! An object that is itself tessellated within `d`, or unmeasured but
//! bounded by boxes, lies within its mesh grown by `d`, or within its boxes.
//! It is off the envelope when every piece of that lies clear of `U` and of
//! the outline, all inside or all outside, and undecided otherwise.
//!
//! # Spaces that stop at the inner faces (#535)
//!
//! The definition reads the outline of `R` as the building's. Around spaces
//! drawn to the inner faces of the walls it is not, and a wall covering none
//! of `R` may be an outer one, while an inner door reaches an outline that
//! lies inside the building. So beside an outline stretch of a bounding
//! *space* that no wall lines from inside, an object is neither off the
//! envelope for covering none of `R` nor on it for reaching that stretch;
//! the `lining` module says how that is read and how far such a stretch
//! reaches. Which bounding objects are spaces the request says, which
//! elements separate the host.
//!
//! # Building elements as bounding objects (#539)
//!
//! Building elements do not say on which side of them the building ends: a
//! roof overhangs the walls, a floor ends at either face of them, rooms are
//! holes of a region of walls. So around elements alone no separating or
//! bounding element is decided, wherever it stands, and no outline is firm.
//! Even a wall on the outermost face of the whole model, with a floor behind
//! it, may screen a balcony.
//!
//! Beside spaces, an object is judged by the spaces alone first, as if no
//! element bounded. Only where they leave it open are the elements read, and
//! only for what they can show. It is on the envelope where it reaches a
//! firm stretch of an element and touches a space: a garden wall draws an outline of its
//! own, and cladding meets the wall's. It is off it where it lies inside
//! the region and stands between spaces only; a floor or a roof covering a
//! wall says nothing of either side. What neither separates nor bounds is
//! also off it where the elements' outline puts it, clear of loose
//! stretches. A request that does not state which of its objects are spaces
//! is answered by the definition alone.

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use axiolid_core::{Aabb, Point2, Tolerance};
use axiolid_overlay::{FillRule, OverlayInput, OverlayOperation, Polygon};
use axioval_engine::{
    BOUNDING_REACH_METRES, EnvelopeDerivation, EnvelopeMembershipError, EnvelopeMembershipEvidence,
    EnvelopeMembershipRequest, EnvelopeMembershipService, EnvelopeUndecidedCause,
    UndecidedMembership,
};
use axioval_ir::{Evidence, ObjectId, SourceId};

use crate::geometry::{AxiolidGeometry, Extent, Triangle, mesh_extent, triangles};
use crate::planar::{
    PlanarRefusal, footprint_and_slivers, plan_frame, plan_overlay, polygon_area,
    projected_polygons, ring_segments, united,
};

mod lining;
mod region;

use lining::{BESIDE, Before, Body, Outlined, Outlines};
use region::{
    Open, Place, Plan, Region, edges, grown, meet, plan_box, segment_distance, shape_distance,
};

/// How far outside the space hull an object may sit and still bound it.
///
/// Deliberately tight: this adapter reports exact evidence, so an object that
/// only touches the hull under a loose tolerance must not be laundered in.
const HULL_TOLERANCE_METRES: f64 = 1.0e-6;

/// How near, in plan, a bounding object must come to an object to take part
/// in whether it is on the envelope: more than [`HULL_TOLERANCE_METRES`],
/// so everything the definition reads lies within it, with as much again
/// for the overlay's snapping and rounding (both some nanometres).
const CLEAR: f64 = 2.0e-6;

/// How far off a footprint's outline a shadow without width may lie and
/// still add nothing to it: some of the overlay's own snaps (a nanometre).
const SLIVER: f64 = 1.0e-8;

/// How many distinct neighbourhoods of an unbuilt part are kept.
const KEPT_PLANS: usize = 64;

/// Derives envelope membership from supplied geometry and declarations.
///
/// The host registers which objects the model declares external or internal.
/// An object declared neither way is undeclared: its declaration is unknown,
/// never taken as internal. The bounding objects are not the host's: each
/// request names them ([`EnvelopeMembershipRequest::bounding`]), and the
/// service derives around exactly those, whichever derivation the request
/// names. Every one must have a mesh or certified bounds, or the derivation
/// is refused, naming it. Geometry then decides which objects actually bound
/// that envelope; one a body not known exactly leaves open is undecided,
/// naming that body (see the module's notes).
///
/// An object is on the envelope when its plan footprint overlaps the region
/// the bounding spaces cover and also reaches that region's outline, by
/// crossing it or touching it from inside. An object wholly inside, such as an
/// internal wall within a gross-area space, is not on the envelope. The
/// bounding spaces must therefore reach the envelope's outer faces, as
/// gross-area spaces do; net rooms that stop at the inner wall face do not
/// overlap the external walls at all.
pub struct AxiolidEnvelopeMembershipService {
    geometry: AxiolidGeometry,
    source: SourceId,
    declared_external: BTreeSet<ObjectId>,
    declared_internal: BTreeSet<ObjectId>,
    separating: BTreeSet<ObjectId>,
}

impl AxiolidEnvelopeMembershipService {
    /// Creates a service over the supplied geometry and model declarations.
    #[must_use]
    pub fn new(geometry: AxiolidGeometry, source: SourceId) -> Self {
        Self {
            geometry,
            source,
            declared_external: BTreeSet::new(),
            declared_internal: BTreeSet::new(),
            separating: BTreeSet::new(),
        }
    }

    /// Declares an element that closes spaces off, such as a wall, window,
    /// door, slab or roof. Where such elements fill the height of a bounding
    /// space just inside its outline, the space is drawn to their outer
    /// faces, and what stands before it is off the envelope; beside any
    /// other outline of a space it is undecided (#535).
    #[must_use]
    pub fn with_separating_element(mut self, element: ObjectId) -> Self {
        self.separating.insert(element);
        self
    }

    /// Records that the model declares this object to be on the envelope.
    #[must_use]
    pub fn with_declared_external(mut self, object: ObjectId) -> Self {
        self.declared_external.insert(object);
        self
    }

    /// Records that the model declares this object not to be on the envelope.
    #[must_use]
    pub fn with_declared_internal(mut self, object: ObjectId) -> Self {
        self.declared_internal.insert(object);
        self
    }
}

/// Why geometry leaves an object open: the kind of evidence missing, and
/// the cause in words.
type Refusal = (EnvelopeUndecidedCause, String);

/// A plan overlay's refusal, as what it leaves open.
fn refusal(refusal: &PlanarRefusal) -> Refusal {
    let cause = if refusal.is_budget() {
        EnvelopeUndecidedCause::OverBudget
    } else {
        EnvelopeUndecidedCause::Unmeasured
    };
    (cause, refusal.to_string())
}

/// What one bounding object covers in plan, as far as it is known.
struct Bounding {
    /// Boxes its true footprint lies within the union of.
    within: Vec<Aabb>,
    /// Its footprint, but within `open`.
    shown: Vec<Polygon>,
    /// Whether `shown` is surely covered, rather than a tessellation's.
    exact: bool,
    /// Where it may differ from `shown`: closed convex shapes, each with
    /// the reach around it.
    open: Vec<(Vec<Point2>, f64)>,
    /// What an object an open shape leaves undecided says of it.
    cause: Option<Refusal>,
}

/// The corners of a plan box.
fn corners(bounds: &Aabb) -> Vec<Point2> {
    let (low, high) = (bounds.min, bounds.max);
    vec![
        Point2::new(low.x, low.y),
        Point2::new(high.x, low.y),
        Point2::new(high.x, high.y),
        Point2::new(low.x, high.y),
    ]
}

/// The plan box of an extent.
fn plan_extent((min, max): &Extent) -> Option<Aabb> {
    plan_box([Point2::new(min[0], min[1]), Point2::new(max[0], max[1])])
}

/// A triangle's plan corners, wound counter-clockwise.
fn shadow([a, b, c]: &Triangle) -> [Point2; 3] {
    let [a, b, c] = [a, b, c].map(|p| Point2::new(p.x, p.y));
    if (b - a).perp_dot(c - a) < 0.0 {
        [a, c, b]
    } else {
        [a, b, c]
    }
}

impl Bounding {
    /// What `object` covers, or why nothing says where it lies.
    #[allow(clippy::too_many_lines)]
    fn of(
        geometry: &AxiolidGeometry,
        object: &ObjectId,
        tolerance: Tolerance,
    ) -> Result<Self, String> {
        let Some(mesh) = geometry.mesh(object) else {
            let why = match geometry.unmeasured_of(object) {
                Some((part, reason)) if part != object => {
                    message!(
                        "its part {part} could not be measured ({reason})",
                        part,
                        reason
                    )
                }
                Some((_, reason)) => message!("its body could not be measured ({reason})", reason),
                None => "it has no body".to_owned(),
            };
            let within: Vec<Aabb> = geometry
                .certified_boxes(object)
                .unwrap_or_default()
                .iter()
                .filter_map(plan_extent)
                .collect();
            if within.is_empty() {
                return Err(message!(
                    "{object} bounds it, but {why} and nothing bounds where it lies",
                    object,
                    why
                ));
            }
            return Ok(Self {
                shown: Vec::new(),
                exact: true,
                open: within.iter().map(|held| (corners(held), 0.0)).collect(),
                cause: Some((
                    EnvelopeUndecidedCause::Unmeasured,
                    message!("{object} bounds the envelope here, and {why}", object, why),
                )),
                within,
            });
        };
        let held = geometry
            .enclosing_extent(object)
            .filter(|(min, max)| min.iter().chain(max).all(|value| value.is_finite()))
            .and_then(|extent| plan_extent(&extent));
        let (Some(held), Some(deviation)) = (held, geometry.deviation(object)) else {
            return Err(message!(
                "{object} bounds it, but its mesh does not say where it lies",
                object
            ));
        };
        let exact = !geometry.is_tessellated(object);
        let (shown, slivers) = match footprint_and_slivers(&triangles(mesh), tolerance) {
            Ok(footprint) => footprint,
            Err(refused) => {
                let (cause, why) = refusal(&refused);
                return Ok(Self {
                    within: vec![held],
                    shown: Vec::new(),
                    exact: true,
                    open: vec![(corners(&held), 0.0)],
                    cause: Some((
                        cause,
                        message!(
                            "the footprint of {object}, which bounds the envelope here, cannot be computed: {why}",
                            object,
                            why
                        ),
                    )),
                });
            }
        };
        // A shadow the overlay refuses as degenerate is covered too, but
        // was left out. Along the outline or inside it adds nothing beyond
        // rounding; anywhere else the region is open along it.
        let mut open: Vec<(Vec<Point2>, f64)> = Vec::new();
        if !slivers.is_empty() {
            let region = Region::new(shown.clone());
            open.extend(
                slivers
                    .into_iter()
                    .map(|sliver| sliver.outer.points)
                    .filter(|sliver| !region.hugs(sliver, SLIVER))
                    .map(|sliver| (sliver, deviation)),
            );
        }
        let mut cause = (!open.is_empty()).then(|| {
            (
                EnvelopeUndecidedCause::Inexact,
                message!("the footprint of {object}, which bounds the envelope here, has a sliver the plan overlay leaves out", object),
            )
        });
        if !exact {
            open.extend(
                shown
                    .iter()
                    .flat_map(|polygon| std::iter::once(&polygon.outer).chain(&polygon.holes))
                    .flat_map(ring_segments)
                    .map(|(a, b)| (vec![a, b], deviation)),
            );
            cause = Some((
                EnvelopeUndecidedCause::Inexact,
                message!(
                    "{object}, which bounds the envelope here, is tessellated within {deviation} m of its true body",
                    object,
                    deviation
                ),
            ));
        }
        Ok(Self {
            within: vec![held],
            shown,
            exact,
            open,
            cause,
        })
    }

    fn near(&self, bounds: &Aabb, reach: f64) -> bool {
        let bounds = grown(*bounds, reach);
        self.within.iter().any(|held| meet(held, &bounds))
    }
}

/// The groups of `bounding` whose boxes come within [`CLEAR`] of one
/// another, each and all in order: no two groups meet.
fn connected(bounding: &[Bounding]) -> Vec<Vec<usize>> {
    let mut group: Vec<usize> = (0..bounding.len()).collect();
    for second in 0..bounding.len() {
        for first in 0..second {
            let (a, b) = (group[first], group[second]);
            if a != b
                && bounding[first]
                    .within
                    .iter()
                    .any(|held| bounding[second].near(held, CLEAR))
            {
                let (kept, joined) = (a.min(b), a.max(b));
                for entry in &mut group {
                    if *entry == joined {
                        *entry = kept;
                    }
                }
            }
        }
    }
    let mut groups: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (item, group) in group.into_iter().enumerate() {
        groups.entry(group).or_default().push(item);
    }
    groups.into_values().collect()
}

/// The regions of a request, built part by part.
struct Derivation<'a> {
    bounding: &'a [Bounding],
    tolerance: Tolerance,
    /// Every part whose union was built, as one plan.
    built: Rc<Plan>,
    /// The bounding objects of the parts whose union was refused, each with
    /// what it covers alone.
    unbuilt: BTreeMap<usize, Plan>,
    /// The neighbourhoods read inside an unbuilt part, by its members.
    kept: BTreeMap<Vec<usize>, Rc<Plan>>,
    /// Neighbourhoods whose union was refused: one holding all of such a
    /// neighbourhood is refused as it was, not tried.
    refused: Vec<(Vec<usize>, Refusal)>,
}

/// The unions of the footprints `items` show, all of them and the exact
/// ones where some are not.
type Union = (Vec<Polygon>, Option<Vec<Polygon>>);

fn unite(
    bounding: &[Bounding],
    items: &[usize],
    tolerance: Tolerance,
) -> Result<Union, PlanarRefusal> {
    let of = |exact_only: bool| {
        united(
            items
                .iter()
                .filter(|&&item| bounding[item].exact || !exact_only)
                .flat_map(|&item| bounding[item].shown.iter().cloned())
                .collect(),
            tolerance,
        )
    };
    let shown = of(false)?;
    let certain = if items.iter().all(|&item| bounding[item].exact) {
        None
    } else {
        Some(of(true)?)
    };
    Ok((shown, certain))
}

/// Every open shape of `items`.
fn opened(bounding: &[Bounding], items: impl IntoIterator<Item = usize>) -> Vec<Open> {
    items
        .into_iter()
        .flat_map(|by| {
            bounding[by].open.iter().map(move |(shape, radius)| Open {
                shape: shape.clone(),
                radius: *radius,
                by,
            })
        })
        .collect()
}

impl<'a> Derivation<'a> {
    fn new(bounding: &'a [Bounding], tolerance: Tolerance) -> Self {
        Self::of_parts(bounding, tolerance, |part| unite(bounding, part, tolerance))
    }

    /// [`Self::new`], each connected part united by `whole`.
    fn of_parts(
        bounding: &'a [Bounding],
        tolerance: Tolerance,
        whole: impl Fn(&[usize]) -> Result<Union, PlanarRefusal>,
    ) -> Self {
        let (mut shown, mut certain, mut inexact) = (Vec::new(), Vec::new(), false);
        let (mut open, mut unbuilt) = (Vec::new(), BTreeMap::new());
        for part in connected(bounding) {
            match whole(&part) {
                Ok((all, exact)) => {
                    inexact |= exact.is_some();
                    certain.extend(exact.unwrap_or_else(|| all.clone()));
                    shown.extend(all);
                    open.extend(opened(bounding, part));
                }
                Err(_) => unbuilt.extend(part.into_iter().map(|item| {
                    let shown = Region::new(bounding[item].shown.clone());
                    (item, Plan::new(shown, None, opened(bounding, [item])))
                })),
            }
        }
        // The parts are apart, so their unions side by side are the union.
        let certain = inexact.then(|| Region::new(certain));
        Self {
            bounding,
            tolerance,
            built: Rc::new(Plan::new(Region::new(shown), certain, open)),
            unbuilt,
            kept: BTreeMap::new(),
            refused: Vec::new(),
        }
    }

    /// The region as far as it matters within `reach` of an object whose
    /// pieces' plan boxes are `pieces`.
    fn around(&mut self, pieces: &[Aabb], reach: f64) -> Result<Rc<Plan>, Refusal> {
        // Of an unbuilt part, only a bounding object whose own footprint
        // comes that near, not merely its box.
        let near = |item: usize| {
            pieces.iter().any(|piece| {
                self.bounding[item].near(piece, reach)
                    && self.unbuilt.get(&item).is_none_or(|alone| {
                        let shape = corners(piece);
                        alone.open_near(&shape, reach).next().is_some()
                            || alone.shown.place(&shape, reach) != Place::Outside
                    })
            })
        };
        if !self.unbuilt.keys().any(|&item| near(item)) {
            return Ok(Rc::clone(&self.built));
        }
        let items: Vec<usize> = (0..self.bounding.len())
            .filter(|&item| near(item))
            .collect();
        if let Some(plan) = self.kept.get(&items) {
            return Ok(Rc::clone(plan));
        }
        // Edges added to an overlay only add pairs and pieces, so a
        // neighbourhood holding a refused one is past the same budget.
        if let Some((_, refusal)) = self
            .refused
            .iter()
            .find(|(refused, _)| refused.iter().all(|item| items.binary_search(item).is_ok()))
        {
            return Err(refusal.clone());
        }
        match unite(self.bounding, &items, self.tolerance) {
            Ok((shown, certain)) => {
                let plan = Rc::new(Plan::new(
                    Region::new(shown),
                    certain.map(Region::new),
                    opened(self.bounding, items.iter().copied()),
                ));
                if self.kept.len() >= KEPT_PLANS {
                    self.kept.clear();
                }
                self.kept.insert(items, Rc::clone(&plan));
                Ok(plan)
            }
            Err(refused) => {
                let (cause, why) = refusal(&refused);
                let refusal = (
                    cause,
                    message!(
                        "the plan region of the {items} bounding object(s) beside it cannot be computed: {why}",
                        items = items.len(),
                        why
                    ),
                );
                self.refused.push((items, refusal.clone()));
                Err(refusal)
            }
        }
    }

    /// What the bounding objects `by` leave open, the first named.
    fn left_open(&self, by: &BTreeSet<usize>) -> Refusal {
        let mut causes = by
            .iter()
            .filter_map(|&item| self.bounding[item].cause.as_ref());
        let Some((cause, reason)) = causes.next() else {
            return (
                EnvelopeUndecidedCause::Inexact,
                "it reaches the envelope's outline within rounding".to_owned(),
            );
        };
        let more = match causes.count() {
            0 => String::new(),
            count => message!(
                " ({count} more bounding object(s) are not known exactly here)",
                count
            ),
        };
        (*cause, axioval_ir::wording::concat(&[reason, &more]))
    }
}

/// Where an object stands to the envelope.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Standing {
    On,
    /// Off it, inside the region.
    Within,
    /// Off it, covering none of the region.
    Apart,
}

/// Whether every piece of `shapes`, each grown by `reach`, lies on one side
/// of the region's outline and clear of it: the object is then off the
/// envelope, on that side, whatever part of the pieces it fills. Else the
/// bounding objects whose open shapes keep a piece from being placed.
fn off_wherever<'s>(
    plan: &Plan,
    shapes: impl Iterator<Item = &'s [Point2]>,
    reach: f64,
) -> Result<Standing, BTreeSet<usize>> {
    let mut side = None;
    let mut open = BTreeSet::new();
    let mut settled = true;
    for shape in shapes {
        let place = if plan.certain().place(shape, reach) == Place::Inside {
            Place::Inside
        } else {
            let near: Vec<usize> = plan.open_near(shape, reach).map(|near| near.by).collect();
            if near.is_empty() {
                plan.shown.place(shape, reach)
            } else {
                open.extend(near);
                Place::Edge
            }
        };
        settled &= place != Place::Edge && *side.get_or_insert(place) == place;
    }
    match (settled, side) {
        (false, _) => Err(open),
        (true, Some(Place::Inside)) => Ok(Standing::Within),
        (true, _) => Ok(Standing::Apart),
    }
}

/// Bounds on an area united from pieces: at least the largest piece's, at
/// most all of them together.
#[derive(Default)]
struct Area {
    least: f64,
    most: f64,
}

impl Area {
    fn add(&mut self, least: f64, most: f64) {
        self.least = self.least.max(least);
        self.most += most;
    }

    fn sure(&self) -> bool {
        self.least > HULL_TOLERANCE_METRES
    }

    fn never(&self) -> bool {
        self.most <= HULL_TOLERANCE_METRES
    }
}

impl Derivation<'_> {
    /// Where an exactly measured body stands to the envelope.
    ///
    /// Reads triangle by triangle and builds no footprint: the area a
    /// footprint shares with the region lies between its largest triangle's
    /// share and the sum of them all, and either decides all but a sliver.
    fn exact(&self, plan: &Plan, body: &[Triangle]) -> Result<Standing, Refusal> {
        let (mut inside, mut outside) = (Area::default(), Area::default());
        let mut reaches = false;
        let mut open = BTreeSet::new();
        for triangle in body {
            let shape = shadow(triangle);
            // As `projected_polygons`: a face seen edge-on has no footprint,
            // but its edges may still reach the outline.
            let area = projected_polygons(std::slice::from_ref(triangle))
                .iter()
                .map(polygon_area)
                .sum::<f64>();
            let certain = plan.certain().place(&shape, CLEAR);
            if certain == Place::Inside {
                inside.add(area, area);
                continue;
            }
            let near: Vec<&Open> = plan.open_near(&shape, CLEAR).collect();
            if near.is_empty() {
                match plan.shown.place(&shape, CLEAR) {
                    Place::Inside => inside.add(area, area),
                    Place::Outside => outside.add(area, area),
                    Place::Edge => {
                        let covered = if area > 0.0 {
                            plan.shown.covered_area(shape).min(area)
                        } else {
                            0.0
                        };
                        inside.add(covered, covered);
                        outside.add(area - covered, area - covered);
                        if !reaches {
                            reaches = reaches_outline(plan, &shape, &near);
                        }
                    }
                }
            } else {
                // Any region from the certain one to one covering all of
                // the triangle may be the true one here, and its outline
                // may run anywhere in it: never surely off, by this
                // triangle, but where nothing of it can be covered.
                let covered = if area > 0.0 {
                    plan.certain().covered_area(shape).min(area)
                } else {
                    0.0
                };
                inside.add(covered, area);
                if !reaches {
                    reaches = reaches_outline(plan, &shape, &near);
                }
                open.extend(near.iter().map(|near| near.by));
            }
            if inside.sure() && (reaches || outside.sure()) {
                return Ok(Standing::On);
            }
        }
        if inside.never() {
            return Ok(Standing::Apart);
        }
        if outside.never() && !reaches && open.is_empty() {
            return Ok(Standing::Within);
        }
        if !open.is_empty() {
            return Err(self.left_open(&open));
        }
        // Slivers no one of which is wide enough: measured together.
        let footprint = OverlayInput {
            frame: plan_frame(),
            polygons: projected_polygons(body),
        };
        let region = OverlayInput {
            frame: plan_frame(),
            polygons: plan.shown.polygons.clone(),
        };
        let shares = |operation| {
            overlap_area(&footprint, &region, operation, self.tolerance)
                .map(|area| area > HULL_TOLERANCE_METRES)
                .map_err(|refused| {
                    let (cause, why) = refusal(&refused);
                    (
                        cause,
                        message!("its footprint cannot be computed: {why}", why),
                    )
                })
        };
        if !inside.sure() && !shares(OverlayOperation::Intersection)? {
            Ok(Standing::Apart)
        } else if reaches || outside.sure() || shares(OverlayOperation::Difference)? {
            Ok(Standing::On)
        } else {
            Ok(Standing::Within)
        }
    }

    /// Where `object` stands to the envelope, or why that is open.
    fn membership(
        &mut self,
        geometry: &AxiolidGeometry,
        object: &ObjectId,
    ) -> Result<Standing, Refusal> {
        let Some(mesh) = geometry.mesh(object) else {
            let why = geometry
                .unmeasured_of(object)
                .map_or("it has no mesh", |(_, reason)| reason);
            let unmeasured = || {
                (
                    EnvelopeUndecidedCause::Unmeasured,
                    message!("its body could not be measured ({why})", why),
                )
            };
            let held: Vec<Aabb> = geometry
                .certified_boxes(object)
                .unwrap_or_default()
                .iter()
                .filter_map(plan_extent)
                .collect();
            if held.is_empty() {
                return Err(unmeasured());
            }
            let plan = self.around(&held, CLEAR).map_err(|_| unmeasured())?;
            let shapes: Vec<Vec<Point2>> = held.iter().map(corners).collect();
            return off_wherever(&plan, shapes.iter().map(Vec::as_slice), CLEAR)
                .map_err(|_| unmeasured());
        };
        let body = triangles(mesh);
        let finite = body
            .iter()
            .flatten()
            .all(|point| point.x.is_finite() && point.y.is_finite());
        let (true, Some(deviation)) = (finite, geometry.deviation(object)) else {
            return Err((
                EnvelopeUndecidedCause::Unmeasured,
                "its mesh does not say where its body lies".to_owned(),
            ));
        };
        let reach = deviation + CLEAR;
        let shadows: Vec<[Point2; 3]> = body.iter().map(shadow).collect();
        let Some(whole) = plan_box(shadows.iter().flatten().copied()) else {
            return Ok(Standing::Apart);
        };
        if !self.bounding.iter().any(|space| space.near(&whole, reach)) {
            return Ok(Standing::Apart);
        }
        let pieces: Vec<Aabb> = shadows
            .iter()
            .filter_map(|shadow| plan_box(*shadow))
            .collect();
        let plan = self.around(&pieces, reach)?;
        if geometry.is_tessellated(object) {
            return off_wherever(&plan, shadows.iter().map(<[Point2; 3]>::as_slice), reach)
                .map_err(|open| {
                    if open.is_empty() {
                        (
                            EnvelopeUndecidedCause::Inexact,
                            message!("its body is tessellated within {deviation} m and may reach the envelope's outline within that", deviation),
                        )
                    } else {
                        self.left_open(&open)
                    }
                });
        }
        self.exact(&plan, &body)
    }
}

/// Whether an edge of `shape` surely comes within the hull tolerance of the
/// region's outline: at a point of the shown outline clear of every shape in
/// `open`, near which the shown region is the true one.
fn reaches_outline(plan: &Plan, shape: &[Point2], open: &[&Open]) -> bool {
    let Some(bounds) = plan_box(shape.iter().copied()) else {
        return false;
    };
    plan.shown
        .outline_near(bounds, HULL_TOLERANCE_METRES)
        .any(|segment| {
            edges(shape).any(|edge| {
                let (distance, at) = segment_distance(edge, segment);
                distance <= HULL_TOLERANCE_METRES
                    && open
                        .iter()
                        .all(|open| shape_distance(&[at], &open.shape) > open.radius + CLEAR)
            })
        })
}

/// Why a separating or bounding element is open around building elements
/// alone.
const UNSIDED: &str = "the envelope is drawn around building elements alone, which do not say on \
     which side of them the building ends, so whether this element closes it off is not known; \
     bound the envelope by spaces drawn to the walls' outer faces, such as gross-area spaces";

/// Why an object `standing` as it does is open beside `space`.
fn unenclosed(space: &ObjectId, standing: Standing) -> String {
    let stands = match standing {
        Standing::On => "it reaches the outline of the bounding objects",
        Standing::Within => "it lies within the bounding objects",
        Standing::Apart => "it covers none of the bounding objects",
    };
    message!(
        "{stands}, but beside {space} (within {BOUNDING_REACH_METRES} m) their outline is not shown to be the building's: no wall of full height stands just inside it, as around spaces drawn to the walls' inner faces, so whether it closes the building off is not known; bound the envelope by spaces drawn to the walls' outer faces, such as gross-area spaces",
        stands,
        space,
        BOUNDING_REACH_METRES
    )
}

/// The area of `footprint` combined with the covered `region` by
/// `operation`, held to the overlay budget.
fn overlap_area(
    footprint: &OverlayInput,
    region: &OverlayInput,
    operation: OverlayOperation,
    tolerance: Tolerance,
) -> Result<f64, PlanarRefusal> {
    plan_overlay(footprint, region, operation, FillRule::NonZero, tolerance)
        .map(|result| result.polygons.iter().map(polygon_area).sum())
}

/// The closed convex plan shapes an object's body lies within the union of,
/// and how far beyond them.
fn standing_shapes(geometry: &AxiolidGeometry, object: &ObjectId) -> (Vec<Vec<Point2>>, f64) {
    match geometry.mesh(object) {
        Some(mesh) => (
            triangles(mesh)
                .iter()
                .map(|triangle| shadow(triangle).to_vec())
                .collect(),
            geometry.deviation(object).unwrap_or_default(),
        ),
        None => (
            geometry
                .certified_boxes(object)
                .unwrap_or_default()
                .iter()
                .filter_map(plan_extent)
                .map(|held| corners(&held))
                .collect(),
            0.0,
        ),
    }
}

/// The spaces of a request read without its building elements.
struct Spaces<'a> {
    names: &'a [ObjectId],
    derivation: Derivation<'a>,
    outlines: Outlines,
    before: Before,
}

impl AxiolidEnvelopeMembershipService {
    /// What each of `objects` covers. One nothing bounds (bodiless,
    /// unmeasured or never described) might cover any part of the plan, so
    /// it refuses the derivation.
    fn known(
        &self,
        objects: &[ObjectId],
        tolerance: Tolerance,
    ) -> Result<Vec<Bounding>, EnvelopeMembershipError> {
        objects
            .iter()
            .map(|object| Bounding::of(&self.geometry, object, tolerance))
            .collect::<Result<_, _>>()
            .map_err(EnvelopeMembershipError::Unbounded)
    }

    /// An object's triangles, where they are to be `read` and it has some.
    fn body(&self, object: &ObjectId, read: bool) -> Body {
        let deviation = self.geometry.deviation(object);
        Body {
            triangles: self
                .geometry
                .mesh(object)
                .filter(|_| read && deviation.is_some())
                .map(triangles)
                .unwrap_or_default(),
            deviation: deviation.unwrap_or_default(),
        }
    }

    /// The spaces `names`, whose `bounding` is known, on their own.
    fn spaces_alone<'a>(
        &self,
        names: &'a [ObjectId],
        bounding: &'a [Bounding],
        tolerance: Tolerance,
    ) -> Spaces<'a> {
        let bodies: Vec<Body> = names
            .iter()
            .zip(bounding)
            .map(|(object, known)| self.body(object, known.exact && !known.shown.is_empty()))
            .collect();
        Spaces {
            names,
            derivation: Derivation::new(bounding, tolerance),
            outlines: self.outlines(names, names, bounding),
            before: Before::of(bounding, &bodies),
        }
    }

    /// Where `object` stands beside `spaces` and the elements that bound with
    /// them, whose region and outlines are `whole`; `closes` where it is a
    /// separating or bounding element itself.
    fn beside_elements(
        &self,
        spaces: &mut Spaces<'_>,
        whole: (&mut Derivation<'_>, &Outlines),
        object: &ObjectId,
        closes: bool,
    ) -> Result<Standing, Refusal> {
        let alone = spaces.derivation.membership(&self.geometry, object)?;
        let Some(space) = self.beside_loose(&spaces.outlines, object, alone) else {
            return Ok(alone);
        };
        let (shapes, deviation) = standing_shapes(&self.geometry, object);
        // Cladding touches a space drawn to the wall's outer face, and that
        // wall lines it; what closes a space off covers part of it, or
        // touches it where nothing lines it.
        let closing = || {
            alone == Standing::On
                || spaces
                    .outlines
                    .loose_beside(&shapes, BESIDE + deviation)
                    .is_some()
        };
        let (derivation, outlines) = whole;
        let standing = derivation.membership(&self.geometry, object)?;
        // What closes nothing off is where the elements' outline has it.
        let read = || !closes && self.beside_loose(outlines, object, standing).is_none();
        let shown = match standing {
            // A space's own stretch would have decided it alone; elements
            // covering the rest of its edge make that no firmer.
            Standing::On => outlines.drawn_beside(&shapes, HULL_TOLERANCE_METRES) && closing(),
            Standing::Within => spaces.before.between_spaces(&shapes) || read(),
            Standing::Apart => read(),
        };
        if shown {
            Ok(standing)
        } else {
            Err((
                EnvelopeUndecidedCause::Unenclosed,
                unenclosed(&spaces.names[space], alone),
            ))
        }
    }

    /// The outlines of the bounding objects `names`, whose `bounding` is
    /// known, the `spaces` among them as such.
    fn outlines(&self, names: &[ObjectId], spaces: &[ObjectId], bounding: &[Bounding]) -> Outlines {
        let deviation = |object: &ObjectId| self.geometry.deviation(object).unwrap_or_default();
        let outlined: Vec<Outlined> = names
            .iter()
            .map(|object| Outlined {
                space: spaces.binary_search(object).is_ok(),
                height: self
                    .geometry
                    .mesh(object)
                    .and_then(mesh_extent)
                    .map(|(min, max)| (min[2], max[2])),
                deviation: deviation(object),
            })
            .collect();
        let bodies: Vec<Body> = names
            .iter()
            .zip(bounding)
            .map(|(object, known)| self.body(object, known.exact && !known.shown.is_empty()))
            .collect();
        let separating: Vec<Body> = self
            .separating
            .iter()
            .map(|object| self.body(object, true))
            .collect();
        Outlines::of(bounding, &outlined, &bodies, &separating)
    }

    /// The bounding object whose outline leaves open where `object`,
    /// `standing` as the region has it, stands to the building.
    fn beside_loose(
        &self,
        outlines: &Outlines,
        object: &ObjectId,
        standing: Standing,
    ) -> Option<usize> {
        let (shapes, deviation) = standing_shapes(&self.geometry, object);
        let reach = BOUNDING_REACH_METRES + deviation;
        if standing == Standing::Within {
            return outlines.overhang_beside(&shapes, reach);
        }
        let space = outlines.loose_beside(&shapes, reach)?;
        let firm = standing == Standing::On && outlines.firm_beside(&shapes, HULL_TOLERANCE_METRES);
        (!firm).then_some(space)
    }
}

impl EnvelopeMembershipService for AxiolidEnvelopeMembershipService {
    fn measure_envelope_membership(
        &self,
        request: &EnvelopeMembershipRequest,
    ) -> Result<EnvelopeMembershipEvidence, EnvelopeMembershipError> {
        // Both derivations measure the same way; they differ in which objects
        // the rule chose to bound them. An unknown derivation is an error,
        // never a silently empty envelope.
        match request.derivation() {
            EnvelopeDerivation::AllSpaces | EnvelopeDerivation::GrossAreaGroups => {}
            _ => return Err(EnvelopeMembershipError::UnsupportedDerivation),
        }
        let tolerance =
            Tolerance::new(1.0e-9, 1.0e-9).map_err(|_| EnvelopeMembershipError::Unavailable)?;
        // No bounding object means there is no envelope to compare against.
        // Reporting an empty derived set instead would call declared walls
        // discrepancies nobody measured.
        if request.bounding().is_empty() {
            return Err(EnvelopeMembershipError::Unavailable);
        }
        let bounding = self.known(request.bounding(), tolerance)?;
        let mut derivation = Derivation::new(&bounding, tolerance);
        // Where the request does not say what its objects are, the region's
        // outline is taken as the building's.
        let stated = !request.spaces().is_empty() || !request.elements().is_empty();
        let outlines =
            stated.then(|| self.outlines(request.bounding(), request.spaces(), &bounding));
        let known = if request.elements().is_empty() {
            Vec::new()
        } else {
            self.known(request.spaces(), tolerance)?
        };
        // What bounds beside spaces, or alone, where the request says so.
        let mut spaces = (!request.elements().is_empty())
            .then(|| self.spaces_alone(request.spaces(), &known, tolerance));

        let element = |object: &ObjectId| request.elements().binary_search(object).is_ok();
        // A bounding space is the envelope's inside, never on it; an element
        // that bounds it may close it off itself.
        let inner = |object: &ObjectId| {
            request.bounding().binary_search(object).is_ok() && !element(object)
        };
        let (mut derived, mut undecided) = (Vec::new(), Vec::new());
        // What the model declares of an object whose body could not be
        // measured is not compared, whatever geometry's bound says of it.
        let mut undeclared: Vec<ObjectId> = Vec::new();
        let mut evaluated = 0usize;
        let mut place = |object: &ObjectId| {
            if let (Some(spaces), Some(outlines)) = (&mut spaces, &outlines) {
                let closes = element(object) || self.separating.contains(object);
                if !spaces.names.is_empty() {
                    let whole = (&mut derivation, outlines);
                    return self.beside_elements(spaces, whole, object, closes);
                }
                if closes {
                    // Its own body comes first, where that is not known.
                    derivation.membership(&self.geometry, object)?;
                    return Err((EnvelopeUndecidedCause::Unenclosed, UNSIDED.to_owned()));
                }
            }
            let standing = derivation.membership(&self.geometry, object)?;
            let space = outlines
                .as_ref()
                .and_then(|outlines| self.beside_loose(outlines, object, standing));
            match space {
                Some(space) => Err((
                    EnvelopeUndecidedCause::Unenclosed,
                    unenclosed(&request.bounding()[space], standing),
                )),
                None => Ok(standing),
            }
        };
        let mut read = |object: &ObjectId| match place(object) {
            Ok(Standing::On) => derived.push(object.clone()),
            Ok(Standing::Within | Standing::Apart) => {}
            Err((cause, reason)) => undecided.push(UndecidedMembership {
                object: object.clone(),
                cause,
                reason,
            }),
        };
        for (object, _) in self.geometry.objects() {
            if inner(object) {
                continue;
            }
            evaluated += 1;
            if !self.declared_external.contains(object) && !self.declared_internal.contains(object)
            {
                undeclared.push(object.clone());
            }
            read(object);
        }
        for (object, _) in self.geometry.unmeasured() {
            if inner(object) || self.geometry.mesh(object).is_some() {
                continue;
            }
            undeclared.push(object.clone());
            read(object);
        }

        // A bounding space is compared with nothing, whatever it declares.
        EnvelopeMembershipEvidence::try_new(
            request.clone(),
            self.declared_external
                .iter()
                .filter(|object| !inner(object))
                .cloned()
                .collect(),
            derived,
            evaluated,
            Evidence::exact(
                self.source.clone(),
                format!("envelope:{}", request.derivation().as_str()),
            ),
        )
        .map(|evidence| {
            evidence
                .with_undeclared(undeclared)
                .with_undecided(undecided)
        })
    }
}

#[cfg(test)]
#[allow(clippy::many_single_char_names)]
mod tests;
