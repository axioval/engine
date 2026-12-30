//! Guard-edge measurement over application-supplied geometry.
//!
//! ADR 0004: this module measures. It reports what sits near the exposed edge
//! of a walking surface -- barriers above it, landings below it, climbable
//! objects beside a barrier -- and never decides whether the edge is safe.
//!
//! Which objects are walking surfaces is a semantic fact a mesh does not
//! carry, so the host declares them. Likewise which bodies may act as
//! barriers, landings or climbing aids: when the search names a set for a
//! role, only its members are considered for that role; without one, any
//! nearby body is.
//!
//! Every ring of the surface's plan outline is walked, openings included,
//! and split into stretches along each of which the same bodies stand at
//! the same height (`along`, #604). Each stretch is an edge of its own, so
//! a railing guards the stretch it runs along and no other. Where the search
//! states a corner, every stretch ends there too, so none depends on where
//! the outline starts (#621). Each edge says where it lies.

use std::cell::{OnceCell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use axiolid_core::Point2;
use axiolid_overlay::{Polygon, Ring};
use axioval_engine::edge_curves::{outermost, outline_edges};
use axioval_engine::memory;
use axioval_engine::{
    ClimbableCandidate, Climbables, GuardCandidate, GuardEdge, GuardError, GuardEvidence,
    GuardPlace, GuardPossible, GuardRefusal, GuardSearch, GuardService, GuardSide,
    UnmeasuredBodies,
};
use axioval_ir::{Evidence, ObjectId, SourceId};

use crate::content::Declared;
use crate::geometry::{AxiolidGeometry, Extent, NOWHERE, Triangle, mesh_extent, triangles};
use crate::planar::{footprint_polygons, ring_area, ring_segments};

mod along;

use along::{Grown, Local, STEP, Span};

/// What a rounded coordinate may put between two bodies, in metres: heights
/// this close are one, and a stretch this short is none.
const ROUNDING: f64 = 1.0e-6;

/// Measures guard edges from application-supplied meshes.
pub struct AxiolidGuardService {
    geometry: AxiolidGeometry,
    source: SourceId,
    surfaces: Declared<BTreeSet<ObjectId>>,
}

impl AxiolidGuardService {
    /// Creates a service over the supplied geometry.
    #[must_use]
    pub fn new(geometry: AxiolidGeometry, source: SourceId) -> Self {
        Self {
            geometry,
            source,
            surfaces: Declared::default(),
        }
    }

    /// Declares an object to be a walking surface whose edges are measured.
    #[must_use]
    pub fn with_walking_surface(mut self, surface: ObjectId) -> Self {
        self.surfaces.insert(surface);
        self
    }
}

impl AxiolidGuardService {
    /// Whether every body the search admits to some role is known to lie
    /// somewhere: one that may be anywhere may be the rail at any edge.
    fn placed(
        &self,
        search: &GuardSearch,
        surfaces: &BTreeSet<ObjectId>,
    ) -> Result<(), GuardError> {
        let admitted = |id: &ObjectId| {
            search.admits_landing(id)
                || (!surfaces.contains(id)
                    && (search.admits_barrier(id) || search.admits_climbable(id)))
        };
        let nowhere = self.geometry.unmeasured().filter(|(id, _)| {
            admitted(id)
                && !self.geometry.is_shapeless(id)
                && self.geometry.certified_boxes(id).is_none()
        });
        let nowhere = nowhere.map(|(id, why)| (id.clone(), why.to_owned()));
        if let Some(bodies) = UnmeasuredBodies::new(nowhere.collect()) {
            return Err(GuardError::Unplaced(Box::new(bodies)));
        }
        // A tessellation whose deviation bounds nothing is no better.
        let unbounded = self
            .geometry
            .objects()
            .filter(|(id, _)| self.geometry.deviation(id).is_none() && admitted(id))
            .map(|(id, _)| {
                (
                    id.clone(),
                    "nothing bounds how far it lies from its mesh".to_owned(),
                )
            });
        match UnmeasuredBodies::new(unbounded.collect()) {
            Some(bodies) => Err(GuardError::Unbounded(Box::new(bodies))),
            None => Ok(()),
        }
    }

    /// The bodies the search admits as climbing aids or barriers, as boxes
    /// in plan with their heights.
    fn shapes(&self, admits: impl Fn(&ObjectId) -> bool) -> Vec<Shape<'_>> {
        let mut found = Vec::new();
        for (id, mesh) in self.geometry.objects() {
            if admits(id)
                && let Some(extent) = mesh_extent(mesh)
                && let Some(deviation) = self.geometry.deviation(id)
            {
                found.push(Shape::new(id, &extent, &extent, Known::Within(deviation)));
            }
        }
        for (id, _) in self.geometry.unmeasured() {
            if admits(id)
                && let Some(boxes) = self.geometry.certified_boxes(id)
            {
                let whole = boxes.iter().fold(NOWHERE, |(low, high), (min, max)| {
                    (
                        [0, 1, 2].map(|axis| f64::min(low[axis], min[axis])),
                        [0, 1, 2].map(|axis| f64::max(high[axis], max[axis])),
                    )
                });
                for part in &boxes {
                    found.push(Shape::new(id, part, &whole, Known::Boxed));
                }
            }
        }
        found
    }

    /// The bodies other than `surface` near enough to stand at its edge.
    fn bodies(
        &self,
        surface: &ObjectId,
        search: &GuardSearch,
        surfaces: &BTreeSet<ObjectId>,
    ) -> Vec<Body<'_>> {
        let Some((low, high)) = self.geometry.enclosing_extent(surface) else {
            return Vec::new();
        };
        let admitted = |id: &ObjectId| {
            id != surface
                && (search.admits_landing(id)
                    || (search.admits_barrier(id) && !surfaces.contains(id)))
        };
        let near = |triangle: &Triangle, radius: f64| {
            let span = |axis: fn(&axiolid_core::Point3) -> f64| {
                triangle
                    .iter()
                    .map(axis)
                    .fold((f64::MAX, f64::MIN), |(l, h), v| (l.min(v), h.max(v)))
            };
            let (x, y) = (span(|p| p.x), span(|p| p.y));
            x.0 <= high[0] + radius
                && x.1 >= low[0] - radius
                && y.0 <= high[1] + radius
                && y.1 >= low[1] - radius
        };
        let radius = search.candidate_radius_metres() + ROUNDING;
        let mut found = Vec::new();
        for (id, mesh) in self.geometry.objects() {
            let Some(deviation) = self.geometry.deviation(id).filter(|_| admitted(id)) else {
                continue;
            };
            let mut faces = triangles(mesh);
            faces.retain(|triangle| near(triangle, radius + deviation));
            if !faces.is_empty() {
                found.push(Body::new(id, faces, Known::Within(deviation)));
            }
        }
        for (id, _) in self.geometry.unmeasured() {
            if !admitted(id) {
                continue;
            }
            for part in self.geometry.certified_boxes(id).unwrap_or_default() {
                let faces = box_triangles(&part);
                if faces.iter().any(|triangle| near(triangle, radius)) {
                    found.push(Body::new(id, faces, Known::Boxed));
                }
            }
        }
        found
    }

    /// What stands along each of `sides`: as along a ring's segments, in a
    /// frame sheared upright so that the side's own line is level. That moves
    /// no point in plan and leaves every triangle one, so heights above a
    /// sloping line are as exact as above a level.
    #[allow(clippy::too_many_lines)] // One pass from a side to its edge.
    fn guard_sides(
        &self,
        search: &GuardSearch,
        sides: &[GuardSide],
    ) -> Result<GuardEvidence, GuardError> {
        let own: BTreeSet<ObjectId> = sides.iter().map(|side| side.surface().clone()).collect();
        self.placed(search, &own)?;
        let ids = RefCell::default();
        let mut edges = Vec::with_capacity(sides.len());
        for side in sides {
            let surface = side.surface();
            let bodies = self.bodies(surface, search, &own);
            let inexact: BTreeSet<&ObjectId> = bodies
                .iter()
                .filter(|body| !body.known.exact())
                .map(|body| body.id)
                .chain((side.within_metres() > 0.0).then_some(surface))
                .collect();
            let open = !inexact.is_empty();
            let asked = Asked {
                search,
                surfaces: &own,
                level: 0.0,
                levels: (0.0, 0.0),
                surface: Grown {
                    plan: side.within_metres(),
                    up: side.within_metres(),
                },
                climbables: &[],
                barriers: &[],
                inexact,
                ids: &ids,
            };
            // Nothing of the surface itself catches a step off its side.
            let body = Body::new(surface, Vec::new(), Known::Within(side.within_metres()));
            let (mut pieces, mut length) = (Vec::new(), 0.0);
            for pair in side.points().windows(2) {
                let [a, b] = [pair[0], pair[1]].map(|[x, y, _]| Point2::new(x, y));
                let Some(local) = Local::along(a, b, [pair[0][2], pair[1][2]]) else {
                    continue;
                };
                for sure in [true, false] {
                    if sure || open {
                        pieces.extend(segment_pieces(
                            &asked,
                            (&local, length),
                            sure,
                            &body,
                            &[],
                            &bodies,
                        ));
                    }
                }
                length += local.length;
            }
            if length <= 0.0 {
                return Err(GuardError::InvalidQuantity);
            }
            let stands = |may: bool| -> Result<Side, GuardError> {
                let mut found = Side::default();
                let mut aids = BTreeMap::new();
                for piece in pieces.iter().filter(|piece| may || piece.sure) {
                    let part = [piece.from, piece.to].map(|at| (at / length).clamp(0.0, 1.0));
                    found.add(&asked, (piece, part), may, &mut aids)?;
                }
                Ok(found)
            };
            let sure = stands(false)?;
            let edge = GuardEdge::new(
                surface.clone(),
                sure.barriers.clone(),
                sure.landings.clone(),
                Vec::new(),
            );
            edges.push(if open {
                let may = stands(true)?;
                if may.barriers == sure.barriers && may.landings == sure.landings {
                    edge
                } else {
                    let because = may
                        .barriers
                        .iter()
                        .chain(&may.landings)
                        .map(GuardCandidate::element)
                        .chain([surface])
                        .filter(|id| asked.inexact.contains(id))
                        .cloned()
                        .collect();
                    edge.with_possible(GuardPossible::new(
                        may.barriers,
                        may.landings,
                        Vec::new(),
                        because,
                    ))
                }
            } else {
                edge
            });
        }
        let evaluated = own.len();
        GuardEvidence::try_new(
            edges,
            evaluated,
            Evidence::exact(self.source.clone(), locator!("axiolid:guard-sides")),
        )
    }

    /// The stretches of every ring of `own`'s outline, each an edge with
    /// what stands all along it, and what may.
    fn ring_edges<'mesh>(
        asked: &Asked<'mesh>,
        own: &Body<'mesh>,
        rings: &[Ring],
        bodies: &[Body<'mesh>],
    ) -> Result<Vec<GuardEdge>, GuardError> {
        // Where every body is known exactly, what may stand there does.
        let open = !own.known.exact()
            || bodies.iter().any(|body| !body.known.exact())
            || asked.climbables.iter().any(|shape| !shape.known.exact());
        let mut edges = Vec::new();
        let mut aids: BTreeMap<(&ObjectId, bool), Arc<[ClimbableCandidate]>> = BTreeMap::new();
        // Every segment an opposite rim may lie on, whichever ring.
        let rims: Vec<(Point2, Point2)> = rings.iter().flat_map(ring_segments).collect();
        for run in rings.iter().flat_map(|ring| runs(ring, asked.search)) {
            let mut pieces = Vec::new();
            let mut length = 0.0;
            for &(a, b) in &run {
                if let Some(local) = Local::along(a, b, [asked.level; 2]) {
                    for sure in [true, false] {
                        if sure || open {
                            let segment = (&local, length);
                            pieces.extend(segment_pieces(asked, segment, sure, own, &rims, bodies));
                        }
                    }
                }
                length += (b - a).length();
            }
            let mut from = 0.0;
            for stretch in stretches(length, pieces) {
                let place = placed(asked, &run, (from, stretch.to))?;
                from = stretch.to;
                let mut side = |may: bool| -> Result<Side, GuardError> {
                    let mut side = Side::default();
                    for piece in stretch.pieces.iter().filter(|piece| may || piece.sure) {
                        // It stands all along the stretch.
                        side.add(asked, (piece, [0.0, 1.0]), may, &mut aids)?;
                    }
                    Ok(side)
                };
                let sure = side(false)?;
                let may = if open { Some(side(true)?) } else { None };
                let edge = GuardEdge::new(
                    own.id.clone(),
                    sure.barriers.clone(),
                    sure.landings.clone(),
                    sure.climbables.clone(),
                )
                .with_place(place);
                edges.push(match may {
                    Some(may)
                        if may.barriers != sure.barriers
                            || may.landings != sure.landings
                            || may.climbables != sure.climbables =>
                    {
                        let named = may
                            .barriers
                            .iter()
                            .chain(&may.landings)
                            .map(GuardCandidate::element)
                            .chain(may.climbables.iter().map(ClimbableCandidate::element));
                        let because = named
                            .chain([own.id])
                            .filter(|id| asked.inexact.contains(id))
                            .cloned()
                            .collect();
                        edge.with_possible(GuardPossible::new(
                            may.barriers,
                            may.landings,
                            may.climbables,
                            because,
                        ))
                    }
                    _ => edge,
                });
            }
        }
        Ok(edges)
    }
}

/// How well a body is known.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Known {
    /// Within this deviation of its triangles; zero for an exact body.
    Within(f64),
    /// Only somewhere in the box its triangles are.
    Boxed,
}

impl Known {
    fn exact(self) -> bool {
        matches!(self, Self::Within(deviation) if deviation <= 0.0)
    }
}

/// A body as its box in plan, with its heights: what climbing it needs.
struct Shape<'mesh> {
    id: &'mesh ObjectId,
    /// `(min_x, max_x, min_y, max_y)`.
    plan: [f64; 4],
    low: f64,
    high: f64,
    /// The shorter side of the whole body's box in plan.
    side: f64,
    known: Known,
}

impl<'mesh> Shape<'mesh> {
    fn new(id: &'mesh ObjectId, (min, max): &Extent, whole: &Extent, known: Known) -> Self {
        Self {
            id,
            plan: [min[0], max[0], min[1], max[1]],
            low: min[2],
            high: max[2],
            side: (whole.1[0] - whole.0[0]).min(whole.1[1] - whole.0[1]),
            known,
        }
    }
}

/// The box's twelve triangles.
fn box_triangles((min, max): &Extent) -> Vec<Triangle> {
    let corner = |index: usize| {
        let pick = |axis: usize| {
            if index >> axis & 1 == 0 {
                min[axis]
            } else {
                max[axis]
            }
        };
        axiolid_core::Point3::new(pick(0), pick(1), pick(2))
    };
    [
        [0, 1, 3, 2],
        [4, 5, 7, 6],
        [0, 1, 5, 4],
        [2, 3, 7, 6],
        [0, 2, 6, 4],
        [1, 3, 7, 5],
    ]
    .iter()
    .flat_map(|[a, b, c, d]| {
        let [a, b, c, d] = [a, b, c, d].map(|index| corner(*index));
        [[a, b, c], [a, c, d]]
    })
    .collect()
}

/// What stands at one stretch, by role.
#[derive(Default)]
struct Side {
    barriers: Vec<GuardCandidate>,
    landings: Vec<GuardCandidate>,
    climbables: Climbables,
}

impl Side {
    fn add<'mesh>(
        &mut self,
        asked: &Asked<'mesh>,
        (piece, along): (&Piece<'mesh>, [f64; 2]),
        may: bool,
        aids: &mut BTreeMap<(&'mesh ObjectId, bool), Arc<[ClimbableCandidate]>>,
    ) -> Result<(), GuardError> {
        let entry = GuardCandidate::try_new(
            asked.shared(piece.id),
            piece.gap,
            piece.top,
            along,
            piece.width.unwrap_or(0.0),
            None,
        )?;
        let list = if piece.width.is_some() {
            &mut self.landings
        } else {
            &mut self.barriers
        };
        if !list.contains(&entry) {
            list.push(entry);
        }
        if piece.width.is_some() {
            return Ok(());
        }
        let near = match aids.entry((piece.id, may)) {
            std::collections::btree_map::Entry::Occupied(found) => found.into_mut(),
            std::collections::btree_map::Entry::Vacant(place) => {
                place.insert(asked.climbing_aids(piece.id, may)?.into())
            }
        };
        // Only a LOWER object helps defeat a barrier: something taller is a
        // barrier in its own right, not a step up to this one.
        self.climbables.add_below(near, piece.top);
        Ok(())
    }
}

/// How far to look for bodies at an edge, whom to admit, and the surface.
struct Asked<'a> {
    search: &'a GuardSearch,
    surfaces: &'a BTreeSet<ObjectId>,
    level: f64,
    /// The least and greatest height the walking level may have.
    levels: (f64, f64),
    /// By how much the surface may differ from its mesh: its outline in
    /// plan, and its walking level.
    surface: Grown,
    /// What may be climbed, and the barriers it stands beside.
    climbables: &'a [Shape<'a>],
    barriers: &'a [Shape<'a>],
    /// The bodies, or the surface, not known exactly.
    inexact: BTreeSet<&'a ObjectId>,
    /// The ids told so far, each held once.
    ids: &'a RefCell<BTreeMap<ObjectId, Arc<ObjectId>>>,
}

impl Asked<'_> {
    /// `object`'s id, shared by every candidate of this measurement.
    fn shared(&self, object: &ObjectId) -> Arc<ObjectId> {
        let mut ids = self.ids.borrow_mut();
        if let Some(held) = ids.get(object) {
            return Arc::clone(held);
        }
        let held = Arc::new(object.clone());
        ids.insert(object.clone(), Arc::clone(&held));
        held
    }

    /// By how much `body` is shrunk to where it surely is relative to the
    /// surface, or grown to where it may be; `None` where it surely is
    /// nowhere.
    fn grown(&self, body: Known, sure: bool) -> Option<Grown> {
        let deviation = match body {
            Known::Within(deviation) => deviation,
            Known::Boxed if sure => return None,
            Known::Boxed => 0.0,
        };
        let sign = if sure { -1.0 } else { 1.0 };
        Some(Grown {
            plan: sign * (deviation + self.surface.plan),
            up: sign * (deviation + self.surface.up),
        })
    }

    /// The objects near `barrier` that could be climbed to defeat it where
    /// it is taller than they are: those that surely stand there, or those
    /// that `may`, each as easy to climb as it may be.
    ///
    /// Separate from the edge pass because a climbing aid is measured
    /// against the barrier it would defeat, not against the surface edge.
    fn climbing_aids(
        &self,
        barrier: &ObjectId,
        may: bool,
    ) -> Result<Vec<ClimbableCandidate>, GuardError> {
        let radius = self.search.candidate_radius_metres();
        let mut aids: Vec<ClimbableCandidate> = Vec::new();
        let sign = if may { -1.0 } else { 1.0 };
        for own in self.barriers.iter().filter(|shape| shape.id == barrier) {
            for aid in self.climbables.iter().filter(|shape| shape.id != barrier) {
                let deviation = |known: Known| match known {
                    Known::Within(deviation) => Some(deviation),
                    Known::Boxed => may.then_some(0.0),
                };
                let (Some(first), Some(second)) = (deviation(own.known), deviation(aid.known))
                else {
                    continue;
                };
                let gap = (footprint_gap(&aid.plan, &own.plan) + sign * (first + second)).max(0.0);
                if !gap.is_finite() || gap > radius {
                    continue;
                }
                // A body somewhere in a box may be as low as the box.
                let top = if aid.known == Known::Boxed {
                    aid.low
                } else {
                    aid.high
                };
                let found = ClimbableCandidate::try_new(
                    self.shared(aid.id),
                    self.shared(barrier),
                    gap,
                    top - self.level + sign * (second + self.surface.up),
                    (aid.side - sign * 2.0 * second).max(0.0),
                )?;
                if !aids.contains(&found) {
                    aids.push(found);
                }
            }
        }
        Ok(aids)
    }
}

/// What stands along one segment of a ring, from `a` to `b` and `start`
/// metres from the ring's start: what surely does, or what may.
fn segment_pieces<'mesh>(
    asked: &Asked<'_>,
    (local, start): (&Local, f64),
    sure: bool,
    own: &Body<'mesh>,
    rims: &[(Point2, Point2)],
    bodies: &[Body<'mesh>],
) -> Vec<Piece<'mesh>> {
    let spacing = asked.search.sample_spacing_metres();
    let mut pieces: Vec<Piece<'mesh>> = Vec::new();
    // The places in `pieces` of each body's, as a barrier and as a landing.
    let mut told: BTreeMap<(&'mesh ObjectId, bool), Vec<usize>> = BTreeMap::new();
    let mut push = |id: &'mesh ObjectId, span: &Span, width: Option<f64>| {
        // Told already as near and no lower, within a lesser reach.
        let (from, to) = (start + span.from, start + span.to);
        let told = told.entry((id, width.is_some())).or_default();
        if told.iter().any(|at| {
            let told = &pieces[*at];
            told.from <= from && told.to >= to && told.top >= span.top
        }) {
            return;
        }
        told.push(pieces.len());
        pieces.push(Piece {
            id,
            from,
            to,
            gap: span.gap,
            top: span.top,
            highest: span.top,
            width,
            sure,
        });
    };
    let bodies: Vec<_> = bodies
        .iter()
        .filter_map(|body| {
            let grown = asked.grown(body.known, sure)?;
            // Most bodies at the surface are nowhere near this segment.
            let reach = asked.search.candidate_radius_metres() + grown.plan.max(0.0);
            if local.apart(&body.plan, reach) {
                return None;
            }
            let faces = local.near(&body.triangles, reach);
            (!faces.is_empty()).then_some((body, faces, grown))
        })
        .collect();
    let barrier =
        |body: &Body<'_>| asked.search.admits_barrier(body.id) && !asked.surfaces.contains(body.id);
    // All of a body, also what lies beyond the reach: a landing's width.
    let whole: Vec<OnceCell<Vec<_>>> = bodies.iter().map(|_| OnceCell::new()).collect();
    for reach in asked.search.reaches() {
        // How far each barrier is closed from the walking level up, all of
        // them together: a railing stands on its parapet.
        let closed = asked.search.barrier_opening_metres().map(|opening| {
            let standing: Vec<(&[_], Grown)> = bodies
                .iter()
                .map(|(body, faces, grown)| {
                    let faces: &[_] = if barrier(body) { faces } else { &[] };
                    (faces, *grown)
                })
                .collect();
            along::closed(&standing, local.length, (reach, opening), spacing)
        });
        for (index, (body, faces, grown)) in bodies.iter().enumerate() {
            let barrier = barrier(body);
            let spans = along::spans_grown(faces, local.length, reach, *grown, local.slopes());
            // Sign is the whole distinction: a body above the walking level
            // is a barrier, one at or below it a landing. One a step up is a
            // landing too, unless it may be a barrier: the next slab, two
            // centimetres higher.
            if asked.search.admits_landing(body.id) {
                let highest = if barrier { ROUNDING } else { STEP };
                for span in &spans {
                    if body.known == Known::Boxed {
                        // Somewhere in the box, as near the level and as
                        // wide as that lets it be.
                        if body.low() - local.highest() <= highest + grown.up {
                            let top = span.top.min(0.0);
                            push(body.id, &Span { top, ..*span }, Some(body.diagonal()));
                        }
                    } else if span.top <= highest {
                        let faces = whole[index].get_or_init(|| local.faces(&body.triangles));
                        let width = along::width(faces, span, reach, spacing);
                        push(body.id, span, Some((width + 2.0 * grown.plan).max(0.0)));
                    }
                }
            }
            if barrier {
                let standing = match &closed {
                    Some(closed) => along::cut(&spans, &closed[index]),
                    None => spans,
                };
                for span in standing.iter().filter(|span| span.top > ROUNDING) {
                    push(body.id, span, None);
                }
            }
        }
    }
    // Across an opening or a notch no wider than the reach, the surface
    // itself catches the step.
    let slack = if sure { -2.0 } else { 2.0 } * asked.surface.plan;
    let faces = OnceCell::new();
    for reach in asked.search.reaches().filter(|reach| reach + slack >= 0.0) {
        for mut span in local.across(rims, reach + slack) {
            let faces = faces.get_or_init(|| local.faces(&own.triangles));
            let width = along::width_across(faces, &span, spacing);
            span.gap = (span.gap - slack).clamp(0.0, reach);
            push(own.id, &span, Some((width + slack).max(0.0)));
        }
    }
    pieces
}

/// The memory the edges of a surface with the outline `rings` may take, in
/// bytes: an edge names what stands at it, a segment has about as many edges
/// as bodies near it, and each is looked at by its triangles.
///
/// Where a body is not known exactly, the edge names what may stand there
/// beside what surely does.
fn needs(asked: &Asked<'_>, rings: &[Ring], bodies: &[Body<'_>]) -> u64 {
    let told_twice = !asked.inexact.is_empty();
    let reach = asked.search.candidate_radius_metres();
    let (mut told, mut triangles) = (0_usize, 0_usize);
    for (a, b) in rings.iter().flat_map(ring_segments) {
        let Some(local) = Local::along(a, b, [asked.level; 2]) else {
            continue;
        };
        let near = bodies.iter().filter(|body| !local.apart(&body.plan, reach));
        let (mut count, mut faces) = (0_usize, 0_usize);
        for body in near {
            count += 1;
            faces += body.triangles.len();
        }
        told = told.saturating_add(count.saturating_mul(count));
        triangles = triangles.max(faces);
    }
    let bytes = told
        .saturating_mul(CANDIDATE_BYTES * if told_twice { 4 } else { 2 })
        .saturating_add(triangles.saturating_mul(2 * size_of::<Triangle>()));
    u64::try_from(bytes).unwrap_or(u64::MAX)
}

/// What one candidate at one edge takes; its id is shared.
const CANDIDATE_BYTES: usize = size_of::<GuardCandidate>();

/// The parts of a ring walked as one, each a run of segments: the whole ring
/// from its first point, or, where the search states a corner, every edge
/// from one corner to the next.
fn runs(ring: &Ring, search: &GuardSearch) -> Vec<Vec<(Point2, Point2)>> {
    let Some(corner) = search.corner_radians() else {
        return vec![ring_segments(ring)];
    };
    let mut points: Vec<[f64; 2]> = ring.points.iter().map(|point| [point.x, point.y]).collect();
    let first = outermost(&points);
    points.rotate_left(first);
    outline_edges(&points, corner)
        .into_iter()
        .map(|edge| {
            edge.windows(2)
                .map(|pair| {
                    let [a, b] = [pair[0], pair[1]].map(|[x, y]| Point2::new(x, y));
                    (a, b)
                })
                .collect()
        })
        .collect()
}

/// Where the stretch of `run` between two distances from its start lies.
fn placed(
    asked: &Asked<'_>,
    run: &[(Point2, Point2)],
    (from, to): (f64, f64),
) -> Result<GuardPlace, GuardError> {
    let mut ends = [run.first(), run.last()]
        .map(|segment| segment.map_or(Point2::ZERO, |(a, _)| *a))
        .map(|point| [point.x, point.y]);
    let mut start = 0.0;
    let mut touched = 0.0;
    for (index, (a, b)) in run.iter().enumerate() {
        let length = (*b - *a).length();
        for (at, end) in [from, to].into_iter().zip(&mut ends) {
            let last = index + 1 == run.len();
            // The corner itself, where it is one.
            if at >= start - ROUNDING && (at < start + length - ROUNDING || last) {
                let along = at - start;
                let point = if along <= ROUNDING {
                    *a
                } else if along >= length - ROUNDING {
                    *b
                } else {
                    *a + (*b - *a) * (along / length)
                };
                *end = [point.x, point.y];
            }
        }
        if start < to && start + length > from {
            touched += 1.0;
        }
        start += length;
    }
    // A curve bulging by no more than the deviation off a chord is longer
    // than it by at most twice that.
    let within = asked.surface.plan;
    let length = to - from;
    GuardPlace::try_new(
        ends,
        within,
        asked.levels,
        (
            (length - 2.0 * within).max(0.0),
            length + 2.0 * within * touched,
        ),
    )
}

/// Vertical span of a triangle set as `(min_z, max_z)`.
fn vertical_span(triangles: &[Triangle]) -> Option<(f64, f64)> {
    let mut span: Option<(f64, f64)> = None;
    for point in triangles.iter().flatten() {
        span = Some(match span {
            None => (point.z, point.z),
            Some((lo, hi)) => (lo.min(point.z), hi.max(point.z)),
        });
    }
    span
}

/// Every ring of a footprint, wound with the surface to its left: outlines
/// counter-clockwise, openings clockwise.
fn outline(polygons: Vec<Polygon>) -> Vec<Ring> {
    polygons
        .into_iter()
        .flat_map(|polygon| {
            std::iter::once((polygon.outer, true))
                .chain(polygon.holes.into_iter().map(|hole| (hole, false)))
        })
        .map(|(mut ring, outer)| {
            if (ring_area(&ring) > 0.0) != outer {
                ring.points.reverse();
            }
            ring
        })
        .collect()
}

/// Separation between two footprints in plan, zero when they overlap.
///
/// Vertex-to-vertex distance is not the question: two boxes whose faces are
/// 50 mm apart have corner vertices a metre apart, so a real climbing aid
/// would read as remote. The gap between footprints is what a person steps
/// across.
fn footprint_gap(a: &[f64; 4], b: &[f64; 4]) -> f64 {
    let dx = (b[0] - a[1]).max(a[0] - b[1]).max(0.0);
    let dy = (b[2] - a[3]).max(a[2] - b[3]).max(0.0);
    dx.hypot(dy)
}

/// A body that may guard or catch at an edge, or be climbed there.
struct Body<'mesh> {
    id: &'mesh ObjectId,
    triangles: Vec<Triangle>,
    known: Known,
    /// Its box in plan, `(min_x, max_x, min_y, max_y)`.
    plan: [f64; 4],
}

impl<'mesh> Body<'mesh> {
    fn new(id: &'mesh ObjectId, triangles: Vec<Triangle>, known: Known) -> Self {
        let plan = triangles.iter().flatten().fold(
            [f64::MAX, f64::MIN, f64::MAX, f64::MIN],
            |[x0, x1, y0, y1], p| [x0.min(p.x), x1.max(p.x), y0.min(p.y), y1.max(p.y)],
        );
        Self {
            id,
            triangles,
            known,
            plan,
        }
    }

    fn low(&self) -> f64 {
        vertical_span(&self.triangles).map_or(f64::INFINITY, |(low, _)| low)
    }

    /// The longest way across it in plan.
    fn diagonal(&self) -> f64 {
        let [x0, x1, y0, y1] = self.plan;
        (x1 - x0).hypot(y1 - y0)
    }
}

/// One body along part of a ring, in metres from the ring's start.
#[derive(Clone)]
struct Piece<'mesh> {
    id: &'mesh ObjectId,
    from: f64,
    to: f64,
    gap: f64,
    /// The least height it keeps along the piece.
    top: f64,
    /// The greatest height it has in the stretch the piece is told in.
    highest: f64,
    /// How wide it is to stand on; `None` for a barrier.
    width: Option<f64>,
    /// Whether it surely stands there, or only may.
    sure: bool,
}

/// One stretch of a ring and the pieces standing all along it.
struct Stretch<'mesh> {
    to: f64,
    pieces: Vec<Piece<'mesh>>,
}

/// How much a body's height may change along one stretch, in metres; its
/// least height along it is stated.
const VARIES: f64 = 0.1;

impl<'mesh> Stretch<'mesh> {
    /// Takes in the stretch `next` to it up to `to`, where that leaves
    /// every verdict on the two as it is: the same bodies stand at both,
    /// and at the stronger of them each is as near, as high and as wide as
    /// wherever it is told at the weaker, or more, so what guards the weaker
    /// guards both. The weaker is kept. `None` where they stay two.
    fn join(&mut self, next: &[Piece<'mesh>], to: f64) -> Option<()> {
        let roles = |pieces: &[Piece<'mesh>]| -> BTreeSet<_> {
            pieces
                .iter()
                .map(|piece| (piece.id, piece.sure, piece.width.is_some()))
                .collect()
        };
        // The weaker's pieces, each reaching up to what the stronger has.
        let weaker = |weak: &[Piece<'mesh>], strong: &[Piece<'mesh>]| -> Option<Vec<_>> {
            weak.iter()
                .map(|piece| {
                    let highest = strong
                        .iter()
                        .filter(|other| other.id == piece.id && other.covers(piece))
                        .map(|other| other.highest.max(piece.highest))
                        .reduce(f64::min)?;
                    (highest - piece.top <= VARIES).then(|| Piece {
                        highest,
                        ..piece.clone()
                    })
                })
                .collect()
        };
        if roles(&self.pieces) != roles(next) {
            return None;
        }
        self.pieces = weaker(&self.pieces, next).or_else(|| weaker(next, &self.pieces))?;
        self.to = to;
        Some(())
    }
}

impl Piece<'_> {
    /// Whether it does all `other` does in the same role: as near, as high
    /// and as wide, or more.
    fn covers(&self, other: &Self) -> bool {
        self.sure == other.sure
            && self.width.is_some() == other.width.is_some()
            && self.gap <= other.gap + ROUNDING
            && self.top >= other.top - ROUNDING
            && self.width.unwrap_or(0.0) >= other.width.unwrap_or(0.0) - ROUNDING
    }
}

/// `pieces` without those another of the same body, or for landings of any,
/// makes needless: as near, as high and as wide or more.
fn foremost<'mesh>(pieces: &[Piece<'mesh>]) -> Vec<Piece<'mesh>> {
    let beats = |a: &Piece<'_>, b: &Piece<'_>| (a.id == b.id || a.width.is_some()) && a.covers(b);
    pieces
        .iter()
        .enumerate()
        .filter(|(index, piece)| {
            !pieces.iter().enumerate().any(|(other, better)| {
                other != *index && beats(better, piece) && (other < *index || !beats(piece, better))
            })
        })
        .map(|(_, piece)| piece.clone())
        .collect()
}

/// The ring split wherever a piece begins or ends.
fn stretches<'mesh>(length: f64, mut pieces: Vec<Piece<'mesh>>) -> Vec<Stretch<'mesh>> {
    pieces.sort_by(|a, b| a.from.total_cmp(&b.from));
    let mut cuts: Vec<f64> = pieces
        .iter()
        .flat_map(|piece| [piece.from, piece.to])
        .chain([0.0, length])
        .collect();
    cuts.sort_by(f64::total_cmp);
    let mut found: Vec<Stretch<'mesh>> = Vec::new();
    let mut open: Vec<Piece<'mesh>> = Vec::new();
    let mut waiting = pieces.into_iter().peekable();
    let mut from = 0.0;
    for to in cuts {
        // Shorter than coordinates are rounded to: the next one takes it.
        if to - from <= ROUNDING {
            continue;
        }
        while let Some(piece) = waiting.next_if(|piece| piece.from <= from + ROUNDING) {
            open.push(piece);
        }
        open.retain(|piece| piece.to >= to - ROUNDING);
        let mut here = foremost(&open);
        here.sort_by(|a, b| {
            b.sure
                .cmp(&a.sure)
                .then(a.id.cmp(b.id))
                .then(a.top.total_cmp(&b.top))
                .then(a.gap.total_cmp(&b.gap))
        });
        if found
            .last_mut()
            .and_then(|last| last.join(&here, to))
            .is_none()
        {
            found.push(Stretch { to, pieces: here });
        }
        from = to;
    }
    found
}

crate::content::measured_content!(
    AxiolidGuardService,
    |service| service.geometry,
    service.geometry.state(
        "guard",
        Some(&service.source),
        Some(service.surfaces.digest())
    )
);

impl GuardService for AxiolidGuardService {
    fn content(&self) -> Option<&dyn axioval_engine::MeasuredContent> {
        Some(self)
    }

    fn measure_barrier(
        &self,
        request: &axioval_engine::BarrierRequest,
    ) -> Result<axioval_engine::BarrierEvidence, axioval_engine::BarrierError> {
        crate::barrier::measure(&self.geometry, request)
    }

    fn measure_guard_sides(
        &self,
        search: &GuardSearch,
        sides: &[GuardSide],
    ) -> Result<GuardEvidence, GuardError> {
        self.guard_sides(search, sides)
    }

    fn measure_guard_edges(&self, search: GuardSearch) -> Result<GuardEvidence, GuardError> {
        let tolerance =
            axiolid_core::Tolerance::new(1.0e-9, 1.0e-9).map_err(|_| GuardError::Unavailable)?;
        let surfaces: BTreeSet<ObjectId> = self
            .surfaces
            .iter()
            .chain(search.surfaces())
            .cloned()
            .collect();
        self.placed(&search, &surfaces)?;
        let climbables = self.shapes(|id| search.admits_climbable(id) && !surfaces.contains(id));
        let barriers = self.shapes(|id| search.admits_barrier(id) && !surfaces.contains(id));

        let ids = RefCell::default();
        let mut edges = Vec::new();
        let mut refused = Vec::new();
        let mut evaluated = 0usize;
        // Held until all is measured: the edges of every surface are.
        let mut admitted = Vec::new();
        for surface in &surfaces {
            let Some(mesh) = self.geometry.mesh(surface) else {
                continue;
            };
            let surface_triangles = triangles(mesh);
            let Some((_, walking_level)) = vertical_span(&surface_triangles) else {
                continue;
            };
            let Some(rings) = footprint_polygons(&surface_triangles, tolerance)
                .map(outline)
                .filter(|rings| !rings.is_empty())
            else {
                continue;
            };
            let (Some(deviation), Some(bounds)) = (
                self.geometry.deviation(surface),
                self.geometry.vertical_bounds(surface),
            ) else {
                refused.push(GuardRefusal::new(
                    surface.clone(),
                    "nothing bounds how far the surface lies from its mesh",
                ));
                continue;
            };
            evaluated += 1;

            let bodies = self.bodies(surface, &search, &surfaces);
            let own = Body::new(surface, surface_triangles, Known::Within(deviation));
            let inexact = bodies
                .iter()
                .chain([&own])
                .map(|body| (body.id, body.known))
                .chain(climbables.iter().map(|shape| (shape.id, shape.known)))
                .filter(|(_, known)| !known.exact())
                .map(|(id, _)| id)
                .collect();
            let asked = Asked {
                search: &search,
                surfaces: &surfaces,
                level: walking_level,
                levels: bounds.top,
                surface: Grown {
                    plan: deviation,
                    up: (bounds.top.1 - walking_level).max(walking_level - bounds.top.0),
                },
                climbables: &climbables,
                barriers: &barriers,
                inexact,
                ids: &ids,
            };
            match memory::admit(needs(&asked, &rings, &bodies)) {
                Ok(step) => admitted.push(step),
                Err(over) => {
                    refused.push(GuardRefusal::new(surface.clone(), over.to_string()));
                    continue;
                }
            }
            edges.extend(Self::ring_edges(&asked, &own, &rings, &bodies)?);
        }

        let shapeless: Vec<ObjectId> = self
            .geometry
            .shapeless()
            .filter(|id| {
                search.admits_landing(id)
                    || search.admits_barrier(id)
                    || search.admits_climbable(id)
            })
            .cloned()
            .collect();
        Ok(GuardEvidence::try_new(
            edges,
            evaluated,
            Evidence::exact(
                self.source.clone(),
                locator!(
                    "axiolid:guard{without_shape}",
                    without_shape = crate::free_space::without_shape(&shapeless)
                ),
            ),
        )?
        .with_refused(refused))
    }
}
