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
//! a railing guards the stretch it runs along and no other.

use std::collections::{BTreeMap, BTreeSet};

use axiolid_core::Point2;
use axiolid_overlay::{Polygon, Ring};
use axioval_engine::{
    ClimbableCandidate, GuardCandidate, GuardEdge, GuardError, GuardEvidence, GuardSearch,
    GuardService,
};
use axioval_ir::{Evidence, ObjectId, SourceId};

use crate::content::Declared;
use crate::geometry::{AxiolidGeometry, Triangle, triangles};
use crate::planar::{footprint_polygons, ring_area, ring_segments};

mod along;

use along::{Local, STEP, Span};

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
    /// Objects near a barrier, which could be climbed to defeat it where it
    /// is taller than they are.
    ///
    /// Separate from the edge pass because a climbing aid is measured
    /// against the barrier it would defeat, not against the surface edge.
    fn climbing_aids(
        &self,
        barrier: &ObjectId,
        walking_level: f64,
        search: &GuardSearch,
        surfaces: &BTreeSet<ObjectId>,
    ) -> Result<Vec<ClimbableCandidate>, GuardError> {
        let radius = search.candidate_radius_metres();
        let mut aids = Vec::new();
        let Some(barrier_mesh) = self.geometry.mesh(barrier) else {
            return Ok(aids);
        };
        let barrier_points = plan_points(&triangles(barrier_mesh));
        for (candidate_id, candidate_mesh) in self.geometry.objects() {
            if candidate_id == barrier
                || surfaces.contains(candidate_id)
                || !search.admits_climbable(candidate_id)
            {
                continue;
            }
            let candidate_triangles = triangles(candidate_mesh);
            let Some((_, candidate_top)) = vertical_span(&candidate_triangles) else {
                continue;
            };
            let points = plan_points(&candidate_triangles);
            let distance = footprint_gap(&points, &barrier_points);
            if !distance.is_finite() || distance > radius {
                continue;
            }
            let (min_x, max_x, min_y, max_y) = points.iter().fold(
                (f64::MAX, f64::MIN, f64::MAX, f64::MIN),
                |(lx, hx, ly, hy), p| (lx.min(p.x), hx.max(p.x), ly.min(p.y), hy.max(p.y)),
            );
            aids.push(ClimbableCandidate::try_new(
                candidate_id.clone(),
                barrier.clone(),
                distance,
                candidate_top - walking_level,
                (max_x - min_x).min(max_y - min_y),
            )?);
        }
        Ok(aids)
    }

    /// The bodies other than `surface` near enough to stand at its edge.
    fn bodies(
        &self,
        surface: &ObjectId,
        search: &GuardSearch,
        surfaces: &BTreeSet<ObjectId>,
    ) -> Vec<Body<'_>> {
        let radius = search.candidate_radius_metres() + ROUNDING;
        let Some((low, high)) = self.geometry.enclosing_extent(surface) else {
            return Vec::new();
        };
        self.geometry
            .objects()
            .filter(|(id, _)| {
                *id != surface
                    && (search.admits_landing(id)
                        || (search.admits_barrier(id) && !surfaces.contains(id)))
            })
            .filter_map(|(id, mesh)| {
                let near: Vec<Triangle> = triangles(mesh)
                    .into_iter()
                    .filter(|triangle| {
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
                    })
                    .collect();
                (!near.is_empty()).then_some(Body {
                    id,
                    triangles: near,
                })
            })
            .collect()
    }

    /// The stretches of every ring of `own`'s outline, each an edge with
    /// what stands all along it.
    fn ring_edges<'mesh>(
        &self,
        asked: &Asked<'_>,
        own: &Body<'mesh>,
        rings: &[Ring],
        bodies: &[Body<'mesh>],
    ) -> Result<Vec<GuardEdge>, GuardError> {
        let mut edges = Vec::new();
        let mut aids: BTreeMap<&ObjectId, Vec<ClimbableCandidate>> = BTreeMap::new();
        // Every segment an opposite rim may lie on, whichever ring.
        let rims: Vec<(Point2, Point2)> = rings.iter().flat_map(ring_segments).collect();
        for ring in rings {
            let mut pieces = Vec::new();
            let mut length = 0.0;
            for (a, b) in ring_segments(ring) {
                pieces.extend(segment_pieces(asked, (a, b), length, own, &rims, bodies));
                length += (b - a).length();
            }
            for stretch in stretches(length, pieces) {
                let (mut barriers, mut landings) = (Vec::new(), Vec::new());
                let mut climbables = Vec::new();
                for piece in &stretch.pieces {
                    let entry = GuardCandidate::try_new(
                        piece.id.clone(),
                        piece.gap,
                        piece.top,
                        // It stands all along the stretch.
                        [0.0, 1.0],
                        piece.width.unwrap_or(0.0),
                        None,
                    )?;
                    if piece.width.is_some() {
                        landings.push(entry);
                        continue;
                    }
                    barriers.push(entry);
                    if !aids.contains_key(piece.id) {
                        aids.insert(
                            piece.id,
                            self.climbing_aids(
                                piece.id,
                                asked.level,
                                asked.search,
                                asked.surfaces,
                            )?,
                        );
                    }
                    // Only a LOWER object helps defeat a barrier:
                    // something taller is a barrier in its own right,
                    // not a step up to this one.
                    for aid in &aids[piece.id] {
                        if aid.top_offset_metres() < piece.top && !climbables.contains(aid) {
                            climbables.push(aid.clone());
                        }
                    }
                }
                edges.push(GuardEdge::new(
                    own.id.clone(),
                    barriers,
                    landings,
                    climbables,
                ));
            }
        }
        Ok(edges)
    }
}

/// How far to look for bodies at an edge, whom to admit, and the surface.
struct Asked<'a> {
    search: &'a GuardSearch,
    surfaces: &'a BTreeSet<ObjectId>,
    level: f64,
}

/// What stands along one segment of a ring, `start` metres from its start.
fn segment_pieces<'mesh>(
    asked: &Asked<'_>,
    (a, b): (Point2, Point2),
    start: f64,
    own: &Body<'mesh>,
    ring: &[(Point2, Point2)],
    bodies: &[Body<'mesh>],
) -> Vec<Piece<'mesh>> {
    let Some(local) = Local::along(a, b, asked.level) else {
        return Vec::new();
    };
    let spacing = asked.search.sample_spacing_metres();
    let mut pieces = Vec::new();
    let mut push = |id: &'mesh ObjectId, span: &Span, width: Option<f64>| {
        // Told already as near and no lower, within a lesser reach.
        let (from, to) = (start + span.from, start + span.to);
        if pieces.iter().any(|told: &Piece<'_>| {
            told.id == id
                && told.width.is_some() == width.is_some()
                && told.from <= from
                && told.to >= to
                && told.top >= span.top
        }) {
            return;
        }
        pieces.push(Piece {
            id,
            from,
            to,
            gap: span.gap,
            top: span.top,
            width,
        });
    };
    let faces: Vec<_> = bodies
        .iter()
        .map(|body| local.faces(&body.triangles))
        .collect();
    let barrier =
        |body: &Body<'_>| asked.search.admits_barrier(body.id) && !asked.surfaces.contains(body.id);
    for reach in asked.search.reaches() {
        // How far each barrier is closed from the walking level up, all of
        // them together: a railing stands on its parapet.
        let closed = asked.search.barrier_opening_metres().map(|opening| {
            let standing: Vec<&[_]> = bodies
                .iter()
                .zip(&faces)
                .map(|(body, faces)| if barrier(body) { &faces[..] } else { &[] })
                .collect();
            along::closed(&standing, local.length, (reach, opening), spacing)
        });
        for (index, body) in bodies.iter().enumerate() {
            let (faces, barrier) = (&faces[index], barrier(body));
            let spans = along::spans(faces, local.length, reach);
            // Sign is the whole distinction: a body above the walking level
            // is a barrier, one at or below it a landing. One a step up is a
            // landing too, unless it may be a barrier: the next slab, two
            // centimetres higher.
            if asked.search.admits_landing(body.id) {
                for span in &spans {
                    if span.top <= if barrier { ROUNDING } else { STEP } {
                        push(
                            body.id,
                            span,
                            Some(along::width(faces, span, reach, spacing)),
                        );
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
    if ring.len() > 2 {
        let faces = local.faces(&own.triangles);
        for reach in asked.search.reaches() {
            for span in local.across(ring, reach) {
                let width = along::width_across(&faces, &span, spacing);
                push(own.id, &span, Some(width));
            }
        }
    }
    pieces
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

/// Footprint of a candidate as plan points, for edge proximity tests.
fn plan_points(triangles: &[Triangle]) -> Vec<Point2> {
    triangles
        .iter()
        .flatten()
        .map(|p| Point2::new(p.x, p.y))
        .collect()
}

/// Plan bounding extent of a point set as `(min_x, max_x, min_y, max_y)`.
fn plan_extent(points: &[Point2]) -> Option<(f64, f64, f64, f64)> {
    let first = points.first()?;
    Some(points.iter().fold(
        (first.x, first.x, first.y, first.y),
        |(lx, hx, ly, hy), p| (lx.min(p.x), hx.max(p.x), ly.min(p.y), hy.max(p.y)),
    ))
}

/// Separation between two footprints in plan, zero when they overlap.
///
/// Vertex-to-vertex distance is not the question: two boxes whose faces are
/// 50 mm apart have corner vertices a metre apart, so a real climbing aid
/// would read as remote. The gap between footprints is what a person steps
/// across.
fn footprint_gap(candidate: &[Point2], barrier: &[Point2]) -> f64 {
    let (Some(a), Some(b)) = (plan_extent(candidate), plan_extent(barrier)) else {
        return f64::INFINITY;
    };
    let dx = (b.0 - a.1).max(a.0 - b.1).max(0.0);
    let dy = (b.2 - a.3).max(a.2 - b.3).max(0.0);
    (dx * dx + dy * dy).sqrt()
}

/// A body that may guard or catch at an edge, or be climbed there.
struct Body<'mesh> {
    id: &'mesh ObjectId,
    triangles: Vec<Triangle>,
}

/// One body along part of a ring, in metres from the ring's start.
#[derive(Clone)]
struct Piece<'mesh> {
    id: &'mesh ObjectId,
    from: f64,
    to: f64,
    gap: f64,
    top: f64,
    /// How wide it is to stand on; `None` for a barrier.
    width: Option<f64>,
}

/// One stretch of a ring and the pieces standing all along it.
struct Stretch<'mesh> {
    to: f64,
    pieces: Vec<Piece<'mesh>>,
}

impl Stretch<'_> {
    /// Whether `next` has the same bodies at the same heights, so the two
    /// are one stretch.
    fn continues(&self, next: &[Piece<'_>]) -> bool {
        self.pieces.len() == next.len()
            && self.pieces.iter().zip(next).all(|(a, b)| {
                a.id == b.id
                    && (a.top - b.top).abs() <= ROUNDING
                    && (a.gap - b.gap).abs() <= ROUNDING
                    && match (a.width, b.width) {
                        (Some(a), Some(b)) => (a - b).abs() <= ROUNDING,
                        (None, None) => true,
                        _ => false,
                    }
            })
    }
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
        let mut here = open.clone();
        here.sort_by(|a, b| {
            a.id.cmp(b.id)
                .then(a.top.total_cmp(&b.top))
                .then(a.gap.total_cmp(&b.gap))
        });
        match found.last_mut() {
            Some(last) if last.continues(&here) => last.to = to,
            _ => found.push(Stretch { to, pieces: here }),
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

    fn measure_guard_edges(&self, search: GuardSearch) -> Result<GuardEvidence, GuardError> {
        let tolerance =
            axiolid_core::Tolerance::new(1.0e-9, 1.0e-9).map_err(|_| GuardError::Unavailable)?;
        let radius = search.candidate_radius_metres();
        // A body that could not be meshed may be exactly the rail that guards
        // an edge, and its extent is unknown, so no edge answer is complete.
        if self.geometry.unmeasured().next().is_some() {
            return Err(GuardError::Unavailable);
        }
        let surfaces: BTreeSet<ObjectId> = self
            .surfaces
            .iter()
            .chain(search.surfaces())
            .cloned()
            .collect();

        let mut edges = Vec::new();
        let mut evaluated = 0usize;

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
            // Barriers and landings lie within the search radius of the edge,
            // climbing aids within the radius of a barrier. A tessellated
            // surface, or a tessellated candidate whose true body could fall
            // within that reach, makes the edge evidence an estimate.
            let extent = self
                .geometry
                .enclosing_extent(surface)
                .ok_or(GuardError::Unavailable)?;
            if self.geometry.is_tessellated(surface)
                || self
                    .geometry
                    .tessellated_near(&extent, 2.0 * radius, true, |object| {
                        surfaces.contains(object) && !search.admits_landing(object)
                    })
                    .is_some()
            {
                return Err(GuardError::InexactEvidence);
            }
            evaluated += 1;

            let bodies = self.bodies(surface, &search, &surfaces);
            let own = Body {
                id: surface,
                triangles: surface_triangles,
            };
            let asked = Asked {
                search: &search,
                surfaces: &surfaces,
                level: walking_level,
            };
            edges.extend(self.ring_edges(&asked, &own, &rings, &bodies)?);
        }

        GuardEvidence::try_new(
            edges,
            evaluated,
            Evidence::exact(self.source.clone(), "axiolid:guard"),
        )
    }
}
