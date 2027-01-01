//! Contact measurement backed by the Axiolid geometry kernel.
//!
//! ADR 0004: this module **measures**. It reports how much of a body's side is
//! in contact and what it touches; whether that is enough is a rule's decision.
//!
//! The contact is measured in plan, as the overlap of two footprints, and so
//! is the whole it is a share of: the footprint of the subject, which is what
//! its faces looking to either side cover (#565). Only the part of plan counts
//! where the subject's side and the counterpart's facing one lie no farther
//! apart than the maximum gap, measured vertically, and reach no farther into
//! each other than the maximum intersection (#567, `facing`); what several
//! counterparts lie beneath counts once.
//!
//! The engine's [`ContactService`] is source-neutral, so nothing here may
//! assume IFC: subjects arrive as `ObjectId`s and their geometry is supplied
//! by the host as triangle meshes. That is what lets a proprietary CAD source
//! use this adapter without an IFC dependency.
//!
//! A body placed far out is its shape but for the rounding of its
//! coordinates (`geometry::ROUNDED_WITHIN`), so its contact is measured within
//! bounds (#523), in a frame about the subject. Every point of it may lie its deviation
//! off, so a distance to it widens by both bodies' deviations, an area by
//! the band that wide along the boundaries it is cut from, and a counterpart
//! whose side or gap that leaves open counts for the bounds that include it
//! alone. A maximum gap finer than those deviations is read as twice them,
//! 0.1 um at 5,600 km: such coordinates cannot state that two faces touch
//! any closer, and the evidence names the bound. For the same reason ends no
//! farther apart than the deviations are level, and a level counterpart is
//! on the requested side as one exactly level is. A chord approximation of a
//! curved face is refused as before.
//!
//! Bodies near the origin whose corners were rounded before they were
//! written are measured the same way (#510), each deviation the most that
//! rounding moves a corner (`walking_surface::coordinate_rounding`). They
//! are read strictly first, and so where the strict reading shows the
//! rounding: the overlay refuses faces nanometres apart, the nearest
//! distance is positive but no more than both bodies' rounding, or a
//! counterpart misses the requested side by no more than that.

use axioval_ir::wording::LocalId;
use std::sync::Arc;

use axiolid_measure::surface_properties;
use axiolid_mesh::TriMesh;
use axioval_engine::rounding::{LENGTH, of_area_share};
use axioval_engine::{
    Bounds3, ContactError, ContactEvidence, ContactRequest, ContactService, ContactSide,
    ProximityError,
};
use axioval_ir::{Evidence, ObjectId};

use crate::geometry::{AxiolidGeometry, Triangle, triangles};
use crate::plan_area::{band, rounded, settled_overlap};
use crate::planar::{PlanarRefusal, measured_footprint};
use crate::proximity::bodies::{self, BodyKey, IndexedBody};
use crate::proximity::nearest_pair;
use crate::walking_surface::coordinate_rounding;

mod facing;

use facing::{Looking, Meeting, Piece, overlapping, united};

/// Tolerance used for mesh-health auditing when measuring areas.
///
/// Deliberately tight: this adapter reports `exact` evidence, so a mesh that
/// only measures cleanly under a loose tolerance must fail rather than be
/// laundered into the engine as fact.
const AUDIT_LINEAR_TOLERANCE: f64 = 1e-9;
const AUDIT_ANGULAR_TOLERANCE: f64 = 1e-9;

/// Measures contact between registered meshes using Axiolid.
#[derive(Debug)]
pub struct AxiolidContactService {
    geometry: AxiolidGeometry,
}

impl AxiolidContactService {
    /// Creates a service over the supplied geometry.
    #[must_use]
    pub fn new(geometry: AxiolidGeometry) -> Self {
        Self { geometry }
    }
}

/// How far `candidate` reaches beyond `subject` on the requested side.
///
/// Compares the extreme coordinates rather than centroids: a large slab
/// centred below a small subject can still rest on top of it, and a centroid
/// test would wrongly reject that. It says which counterparts the nearest
/// distance is of, and on which side an open surface lies, whose faces look
/// both ways; a solid's faces tell that themselves, so a beam in a pocket of
/// a wall lies on the wall however high the wall reaches beside it.
fn ahead(subject: &Bounds3, candidate: &Bounds3, side: ContactSide) -> f64 {
    match side {
        ContactSide::Above => candidate.max()[2] - subject.max()[2],
        ContactSide::Below => subject.min()[2] - candidate.min()[2],
    }
}

/// The triangles of `soup` moved by `-origin` in plan: exact for a body
/// within a factor of two of it.
fn local(soup: Vec<Triangle>, origin: [f64; 2]) -> Vec<Triangle> {
    soup.into_iter()
        .map(|triangle| {
            triangle.map(|p| axiolid_core::Point3::new(p.x - origin[0], p.y - origin[1], p.z))
        })
        .collect()
}

/// The length of every edge of every triangle: at least that of any
/// boundary cut from them.
fn edges(soup: &[Triangle]) -> f64 {
    soup.iter()
        .map(|[a, b, c]| (*b - *a).length() + (*c - *b).length() + (*a - *c).length())
        .sum()
}

/// A body's plan footprint: its area, the length of its boundary and how much
/// wider the band along it must be: nothing for the footprint as it is.
///
/// The area is what the contact is a share of, `None` where the overlay
/// unites it neither way. The faces of a solid looking up, and those looking
/// down, each cover its footprint and nothing beside it, once where none lies
/// over another; the contact is the overlap of two footprints, so no part of
/// it lies outside.
///
/// Where the overlay unites only the settled corners ([`rounded`]), each
/// within `s` of the body's, the area as measured lies within the band `s`
/// wide along that boundary of the settled one, and the one meant within the
/// band `d + s` wide, so the two within one `d + 2 s` wide. Where it unites
/// neither, the length is that of every edge, which holds any boundary.
fn outline(soup: &[Triangle], tolerance: axiolid_core::Tolerance) -> Outline {
    match rounded::footprint(soup.to_vec(), tolerance) {
        Ok(footprint) => Outline {
            area: Ok(footprint.area()),
            along: footprint.perimeter(),
            wider: 2.0 * footprint.rounding,
        },
        Err(refused) => Outline {
            area: Err(refused),
            along: edges(soup),
            wider: 0.0,
        },
    }
}

/// The footprint of a subject known within a deviation, its contact's whole.
struct Whole {
    /// The point of its own it is measured about.
    origin: [f64; 2],
    area: (f64, f64),
    along: f64,
    wider: f64,
}

impl Whole {
    fn of(
        subject: &ObjectId,
        mesh: &TriMesh,
        deviation: f64,
        tolerance: axiolid_core::Tolerance,
    ) -> Result<Self, ContactError> {
        let soup = triangles(mesh);
        let first = soup.first().ok_or(ContactError::UncheckableOrientation)?[0];
        let origin = [first.x.floor(), first.y.floor()];
        audited(subject, &local_mesh(mesh, origin), tolerance)?;
        let Outline { area, along, wider } = outline(&local(soup, origin), tolerance);
        let area = area.map_err(|refused| no_footprint(subject, &refused))?;
        let area = widened(area, along, deviation + wider);
        if area.0 <= 0.0 {
            return Err(no_side(subject));
        }
        Ok(Self {
            origin,
            area,
            along,
            wider,
        })
    }
}

/// See [`outline`].
struct Outline {
    area: Result<f64, PlanarRefusal>,
    along: f64,
    wider: f64,
}

/// `area` as `(lower, upper)` where its boundary, `along` metres long, may
/// lie `deviation` off.
fn widened(area: f64, along: f64, deviation: f64) -> (f64, f64) {
    let slack = band(along, deviation);
    ((area - slack).max(0.0), area + slack)
}

/// `mesh` moved by `-origin` in plan, as [`local`] moves its triangles.
fn local_mesh(mesh: &TriMesh, origin: [f64; 2]) -> TriMesh {
    let mut near = mesh.clone();
    for point in &mut near.positions {
        point.x -= origin[0];
        point.y -= origin[1];
    }
    near
}

/// The indexed body of `object`, or why it has none.
fn indexed(
    geometry: &AxiolidGeometry,
    object: &ObjectId,
) -> Result<Arc<IndexedBody>, ContactError> {
    bodies::indexed(&BodyKey::new(geometry, object, false)).map_err(|error| unmeasured(&error))
}

fn unmeasured(error: &ProximityError) -> ContactError {
    match error {
        ProximityError::Unmeasured(why) => ContactError::Unmeasured(why.clone()),
        _ => ContactError::Unavailable,
    }
}

/// How near a counterpart must come to touch at all: sides within the gap of
/// each other, or within the intersection of passing through each other, are
/// no farther apart than the larger.
fn reach(request: &ContactRequest) -> f64 {
    let tolerance = request.tolerance();
    tolerance
        .maximum_gap_metres()
        .max(tolerance.maximum_intersection_metres())
}

/// Why the plan overlap of two bodies was not measured.
fn no_overlap(first: &ObjectId, second: &ObjectId, error: &PlanarRefusal) -> ContactError {
    ContactError::Unmeasured(message!(
        "the plan overlap of {first} and {second} cannot be computed{note}",
        first,
        second,
        note = error.note()
    ))
}

/// Why the footprint its contact is a share of was not measured.
fn no_footprint(object: &ObjectId, error: &PlanarRefusal) -> ContactError {
    ContactError::Unmeasured(message!(
        "the footprint of {object} cannot be computed{note}",
        object,
        note = error.note()
    ))
}

/// Whether `object`'s mesh passes the health audit, or what refused it.
fn audited(
    object: &ObjectId,
    mesh: &TriMesh,
    tolerance: axiolid_core::Tolerance,
) -> Result<(), ContactError> {
    surface_properties(mesh, tolerance)
        .map(|_| ())
        .map_err(|error| {
            ContactError::Unmeasured(message!(
                "the surface area of {object} cannot be measured: {error}",
                object,
                error
            ))
        })
}

/// Why a body standing upright without thickness has no contact share: no
/// face of it looks up or down.
fn no_side(object: &ObjectId) -> ContactError {
    ContactError::Unmeasured(message!(
        "{object} has no area in plan, so no face of it looks up or down",
        object
    ))
}

/// Whether the rounding of the coordinates, `rounding` for both bodies, could
/// decide whether a piece of one clearance is in contact: it lies that near a
/// limit, and not at it.
fn undecided(piece: &Piece, (into, gap): (f64, f64), rounding: f64) -> bool {
    let (least, greatest) = piece.clearance();
    greatest - least <= rounding
        && [-into, gap].into_iter().any(|limit| {
            let off = (least - limit).abs().max((greatest - limit).abs());
            off > LENGTH && off <= rounding
        })
}

/// Where two exact bodies' sides are in contact, as their coordinates state.
struct Strictly {
    area: f64,
    /// The area the rounding of a length may add or take, where sides at an
    /// angle pass a limit.
    open: f64,
    soup: Vec<Triangle>,
}

/// Where the `sides` of the subject and a counterpart are in contact; `None`
/// where the rounding of the coordinates, `rounding` for both, may decide it.
fn strictly(
    request: &ContactRequest,
    [faces, back]: [&Looking; 2],
    rounding: f64,
    tolerance: axiolid_core::Tolerance,
) -> Result<Option<Strictly>, PlanarRefusal> {
    let limits = (
        request.tolerance().maximum_intersection_metres(),
        request.tolerance().maximum_gap_metres(),
    );
    // A clearance met but for the rounding of a length meets its limit.
    let within = (-limits.0 - LENGTH, limits.1 + LENGTH);
    let meeting = Meeting::of(
        faces,
        back,
        request.side(),
        limits,
        rounding.max(LENGTH),
        [0.0, 0.0],
    );
    let pieces = &meeting.pieces;
    if pieces
        .iter()
        .any(|piece| undecided(piece, limits, rounding))
    {
        return Ok(None);
    }
    let open = pieces
        .iter()
        .map(|piece| {
            piece.area_within((within.0 - LENGTH, within.1 + LENGTH))
                - piece.area_within((within.0 + LENGTH, within.1 - LENGTH))
        })
        .sum();
    let soup = meeting.within(tolerance, |_| within);
    let area = if meeting.lies_within(request.side(), within) {
        meeting.overlap(tolerance)?
    } else if soup.is_empty() {
        0.0
    } else {
        let region = united(soup.clone(), tolerance)?;
        if region.rounding > 0.0 {
            return Ok(None);
        }
        region.area
    };
    Ok(Some(Strictly { area, open, soup }))
}

/// The part of plan where two bodies' sides are in contact, or may be.
struct Shared {
    area: f64,
    /// The length of the outline the clearance's limits and steps cut, beside
    /// the bodies' own outlines.
    along: f64,
    /// How far settling its corners may have moved it.
    settled: f64,
    soup: Vec<Triangle>,
}

/// How the sides of a subject and a counterpart that are known within
/// `deviations` are measured.
struct Sides<'a> {
    request: &'a ContactRequest,
    deviations: [f64; 2],
    tolerance: axiolid_core::Tolerance,
    origin: [f64; 2],
}

impl Sides<'_> {
    /// The clearances surely in contact and those possibly, of faces so
    /// steep whose own clearance is `(low, high)`.
    ///
    /// A plane moved by `d` in any direction moves its height at a place by
    /// `d (1 + s)` at the most, `s` its steepness. Coordinates that rounded
    /// cannot state a gap finer than their rounding, so none finer is asked
    /// of two faces level to each other within it: meant to touch, they are
    /// measured within it of each other, never at zero. Faces at an angle
    /// pass the limit along a line, which that would move.
    fn bands(&self, steepness: [f64; 2], (low, high): (f64, f64)) -> [(f64, f64); 2] {
        let moved = |most: f64| {
            self.deviations
                .iter()
                .zip(steepness)
                .map(|(deviation, steep)| deviation * (1.0 + steep.min(most)))
                .sum::<f64>()
        };
        let off = moved(f64::INFINITY);
        let finest = if high - low <= 2.0 * off {
            2.0 * moved(1.0)
        } else {
            0.0
        };
        let limits = self.request.tolerance();
        let (into, gap) = (
            limits.maximum_intersection_metres(),
            limits.maximum_gap_metres(),
        );
        [
            (off - into.max(finest), gap.max(finest) - off),
            (-into - off, gap + off),
        ]
    }

    /// Where the sides are surely in contact, and where they may be.
    fn shared(&self, faces: &Looking, back: &Looking) -> Result<[Shared; 2], PlanarRefusal> {
        let side = self.request.side();
        let limits = self.request.tolerance();
        let meeting = Meeting::of(
            faces,
            back,
            side,
            (
                limits.maximum_intersection_metres(),
                limits.maximum_gap_metres(),
            ),
            self.deviations.iter().sum(),
            self.origin,
        );
        let soups = [0, 1].map(|which| {
            meeting.within(self.tolerance, |piece| {
                self.bands(piece.steepness, piece.clearance())[which]
            })
        });
        // All in contact: the faces' own corners state the region, and only
        // the bodies' outlines bound it.
        if let Some((clearance, steepness)) = meeting.span(side)
            && holds(self.bands(steepness, clearance)[0], clearance)
        {
            let (own, theirs) = meeting.faces();
            let measured = match meeting.overlap(self.tolerance) {
                Ok(area) => Some((area, 0.0)),
                Err(refused) if refused.is_budget() => return Err(refused),
                Err(_) => settled_overlap(own, theirs).ok().flatten(),
            };
            if let Some((area, settled)) = measured {
                return Ok(soups.map(|soup| Shared {
                    area,
                    along: 0.0,
                    settled,
                    soup,
                }));
            }
        }
        let [sure, possible] = soups.map(|soup| {
            if soup.is_empty() {
                return Ok(Shared {
                    area: 0.0,
                    along: 0.0,
                    settled: 0.0,
                    soup,
                });
            }
            united(soup.clone(), self.tolerance).map(|region| Shared {
                area: region.area,
                along: region.perimeter,
                settled: 2.0 * region.rounding,
                soup,
            })
        });
        Ok([sure?, possible?])
    }
}

/// The evidence of a contact of bodies known within `widest` metres.
fn rounded_within(subject: &ObjectId, widest: f64) -> Evidence {
    Evidence {
        source: subject.source.clone(),
        locator: locator!(
            "axiolid:contact:{local_id}:coordinates-rounded-within={widest}m",
            local_id = LocalId(subject),
            widest = format!("{:.1e}", widest)
        ),
        exact: false,
        witness: None,
        place: None,
    }
}

/// The nearer of two distances known within bounds.
fn nearer_of(so_far: Option<(f64, f64)>, near: (f64, f64)) -> (f64, f64) {
    so_far.map_or(near, |so_far| (so_far.0.min(near.0), so_far.1.min(near.1)))
}

/// Whether the interval `band` holds `(low, high)`.
fn holds(band: (f64, f64), (low, high): (f64, f64)) -> bool {
    band.0 <= low && high <= band.1
}

/// The regions several counterparts are in contact over, each with how far
/// its area may be off.
#[derive(Default)]
struct Regions {
    soups: Vec<Vec<Triangle>>,
    areas: Vec<f64>,
    slacks: Vec<f64>,
}

impl Regions {
    fn push(&mut self, region: &Shared, slack: f64) {
        self.soups.push(region.soup.clone());
        self.areas.push(region.area);
        self.slacks.push(slack);
    }

    /// The area of their union where two may share a spot, which counts
    /// once, and what the settling adds to its slack; `None` where the
    /// overlay refuses it.
    fn union(&self, tolerance: axiolid_core::Tolerance) -> Option<(f64, f64)> {
        if !overlapping(&self.soups) {
            return Some((self.areas.iter().sum(), 0.0));
        }
        let region = united(self.soups.concat(), tolerance).ok()?;
        Some((region.area, band(region.perimeter, 2.0 * region.rounding)))
    }

    /// The least area they cover together: at least that of the largest.
    fn least(&self, tolerance: axiolid_core::Tolerance) -> f64 {
        let largest = self
            .areas
            .iter()
            .zip(&self.slacks)
            .map(|(area, slack)| area - slack)
            .fold(0.0, f64::max);
        self.union(tolerance).map_or(largest, |(area, settled)| {
            largest.max(area - settled - self.slacks.iter().sum::<f64>())
        })
    }

    /// The most they cover together: at most what each covers, added.
    fn greatest(&self, tolerance: axiolid_core::Tolerance) -> f64 {
        let slack = self.slacks.iter().sum::<f64>();
        let added = self.areas.iter().sum::<f64>();
        self.union(tolerance)
            .map_or(added, |(area, settled)| added.min(area + settled))
            + slack
    }
}

impl AxiolidContactService {
    /// The deviation of a body that is its shape but for the rounding of its
    /// coordinates; zero for an exact one, and for a chord approximation,
    /// which is refused where it lies near enough to matter.
    fn rounded(&self, object: &ObjectId) -> f64 {
        if self.geometry.is_tessellated(object) && self.geometry.is_rounded(object) {
            self.geometry
                .fidelity(object)
                .map_or(0.0, |fidelity| fidelity.deviation_metres())
        } else {
            0.0
        }
    }

    /// The contact of bodies whose coordinates rounded, within bounds (see
    /// the module's documentation): by their placement far out, or, where
    /// `written`, before they were written.
    fn bounded_contact(
        &self,
        request: &ContactRequest,
        subject_mesh: &TriMesh,
        counterparts: &[(&ObjectId, &TriMesh)],
        written: bool,
    ) -> Result<ContactEvidence, ContactError> {
        let rounded = |object: &ObjectId, mesh: &TriMesh| {
            let written = if written {
                coordinate_rounding(mesh.positions.iter())
            } else {
                0.0
            };
            self.rounded(object) + written
        };
        let tolerance =
            axiolid_core::Tolerance::new(AUDIT_LINEAR_TOLERANCE, AUDIT_ANGULAR_TOLERANCE)
                .map_err(|_| ContactError::Unavailable)?;
        let own = rounded(request.subject(), subject_mesh);
        let Whole {
            origin,
            area: whole,
            along: subject_outline,
            wider: subject_wider,
        } = Whole::of(request.subject(), subject_mesh, own, tolerance)?;

        let body = indexed(&self.geometry, request.subject())?;
        let faces = Looking::new(body.clone(), request.side() == ContactSide::Above, own);
        let least_polygon = request.tolerance().minimum_polygon_area_square_metres();
        let mut nearest: Option<(f64, f64)> = None;
        let mut widest = own;
        let mut surely = Regions::default();
        let mut possibly = Regions::default();
        let mut touching = Vec::new();
        for (id, mesh) in counterparts {
            let other = rounded(id, mesh);
            widest = widest.max(other);
            let deviation = own + other;
            let candidate = indexed(&self.geometry, id)?;
            let beside = ahead(&body.soup.bounds, &candidate.soup.bounds, request.side());
            let beyond = beside >= -deviation;
            if !(beyond || body.solid && candidate.solid) {
                continue;
            }
            // One farther off than the nearest so far, and than any contact,
            // changes neither.
            let apart = body.soup.bounds.gap(&candidate.soup.bounds) - deviation;
            if apart > reach(request)
                && !(beyond && nearest.is_none_or(|(least, _)| apart <= least))
            {
                continue;
            }
            let (distance, _) =
                nearest_pair(&body.soup, &candidate.soup).map_err(|error| unmeasured(&error))?;
            let near = ((distance - deviation).max(0.0), distance + deviation);
            let nearer = |so_far: Option<(f64, f64)>| Some(nearer_of(so_far, near));
            if beyond {
                nearest = nearer(nearest);
            }
            if distance - deviation > reach(request) {
                continue;
            }
            let back = Looking::new(candidate, request.side() == ContactSide::Below, other);
            let sides = Sides {
                request,
                deviations: [own, other],
                tolerance,
                origin,
            };
            let [sure, may] = &sides
                .shared(&faces, &back)
                .map_err(|refused| no_overlap(request.subject(), id, &refused))?;
            // The sides shared lie along both bodies' outlines, and along
            // what the band and the steps of either side cut.
            let candidate_outline = outline(&local(triangles(mesh), origin), tolerance);
            let slack = |region: &Shared| {
                band(
                    subject_outline + candidate_outline.along + region.along,
                    deviation + region.settled + subject_wider + candidate_outline.wider,
                )
            };
            if may.area + slack(may) >= least_polygon {
                possibly.push(may, slack(may));
            }
            let least = sure.area - slack(sure);
            if least > 0.0 && least >= least_polygon {
                nearest = nearer(nearest);
                surely.push(sure, slack(sure));
                touching.push((*id).clone());
            }
        }
        let contact = (
            surely.least(tolerance).min(whole.0),
            possibly.greatest(tolerance).min(whole.1),
        );
        self.refuse_curved_near(request, nearest.map_or(f64::INFINITY, |(_, most)| most))?;
        ContactEvidence::try_bounded(
            request.clone(),
            whole,
            (contact.0.min(contact.1), contact.1),
            nearest,
            touching,
            rounded_within(request.subject(), widest),
        )
    }

    /// Refuses where a chord approximation among the candidates may touch
    /// the subject or be the nearest, `nearest` metres off as measured: its
    /// enclosing box is grown by its chord deviation and never farther than
    /// its body. Only candidates can touch; a curved object outside them is
    /// not measured and so cannot make the answer an estimate, and one that
    /// only rounded is measured within bounds.
    fn refuse_curved_near(
        &self,
        request: &ContactRequest,
        nearest: f64,
    ) -> Result<(), ContactError> {
        let gap = request.tolerance().maximum_gap_metres();
        let reach = if nearest.is_finite() {
            nearest.max(gap)
        } else {
            gap
        };
        let subject_extent = self
            .geometry
            .enclosing_extent(request.subject())
            .ok_or(ContactError::Unavailable)?;
        if let Some(curved) = self.geometry.tessellated_among(
            request.candidates(),
            &subject_extent,
            reach,
            false,
            |object| self.geometry.is_rounded(object),
        ) {
            return Err(curved_contact(curved));
        }
        Ok(())
    }
}

crate::content::measured_content!(
    AxiolidContactService,
    |service| service.geometry,
    service.geometry.state("contact", None, None)
);

impl ContactService for AxiolidContactService {
    fn content(&self) -> Option<&dyn axioval_engine::MeasuredContent> {
        Some(self)
    }

    fn measure_contact(&self, request: &ContactRequest) -> Result<ContactEvidence, ContactError> {
        let missing = |object| ContactError::Unmeasured(self.geometry.why_no_mesh(object));
        let subject_mesh = self
            .geometry
            .mesh(request.subject())
            .ok_or_else(|| missing(request.subject()))?;
        // Contact evidence is exact; a chord approximation of the face is not.
        if self.geometry.is_tessellated(request.subject())
            && !self.geometry.is_rounded(request.subject())
        {
            return Err(curved_contact(request.subject()));
        }
        // Counterparts are exactly the requested candidates. A candidate whose
        // body could not be measured, or that the host never described, may be
        // exactly what the subject rests on and its extent is unknown, so no
        // answer is complete. An unmeasured object the rule did not ask about
        // cannot change the answer and blocks nothing.
        let mut counterparts = Vec::with_capacity(request.candidates().len());
        for candidate in request.candidates() {
            if self.geometry.is_unmeasured(candidate) {
                return Err(missing(candidate));
            }
            if let Some(mesh) = self.geometry.mesh(candidate) {
                counterparts.push((candidate, mesh));
            } else if !self.geometry.has_no_body(candidate) {
                return Err(missing(candidate));
            }
        }
        if self.rounded(request.subject()) > 0.0
            || counterparts
                .iter()
                .any(|(candidate, _)| self.rounded(candidate) > 0.0)
        {
            return self.bounded_contact(request, subject_mesh, &counterparts, false);
        }
        match self.strict_contact(request, subject_mesh, &counterparts)? {
            Some(measured) => Ok(measured),
            None => self.bounded_contact(request, subject_mesh, &counterparts, true),
        }
    }
}

/// The refusal of a contact with `object`, a chord approximation.
fn curved_contact(object: &ObjectId) -> ContactError {
    ContactError::Approximate(message!(
        "{object} is a tessellation of curved faces, so which part of it touches is not known",
        object
    ))
}

impl AxiolidContactService {
    /// The contact of exact bodies with their coordinates as written; `None`
    /// where those show that they were rounded (see the module's
    /// documentation).
    fn strict_contact(
        &self,
        request: &ContactRequest,
        subject_mesh: &TriMesh,
        counterparts: &[(&ObjectId, &TriMesh)],
    ) -> Result<Option<ContactEvidence>, ContactError> {
        let tolerance =
            axiolid_core::Tolerance::new(AUDIT_LINEAR_TOLERANCE, AUDIT_ANGULAR_TOLERANCE)
                .map_err(|_| ContactError::Unavailable)?;
        // A mesh that fails the health audit is not measurable evidence. Failing
        // here is what keeps `exact` honest.
        audited(request.subject(), subject_mesh, tolerance)?;
        let subject = triangles(subject_mesh);
        if subject.is_empty() {
            return Err(ContactError::UncheckableOrientation);
        }
        let whole = match measured_footprint(&subject, tolerance) {
            Ok((area, _)) if area > 0.0 => area,
            Ok(_) => return Err(no_side(request.subject())),
            Err(refused) if refused.is_budget() => {
                return Err(no_footprint(request.subject(), &refused));
            }
            Err(_) => return Ok(None),
        };
        let own = coordinate_rounding(subject_mesh.positions.iter());

        let body = indexed(&self.geometry, request.subject())?;
        let faces = Looking::new(body.clone(), request.side() == ContactSide::Above, 0.0);
        let mut nearest: Option<f64> = None;
        let mut open = 0.0;
        let mut regions = Vec::new();
        let mut contact_area = 0.0;
        let mut touching = Vec::new();
        for (candidate_id, candidate_mesh) in counterparts {
            let candidate = indexed(&self.geometry, candidate_id)?;
            let ahead = ahead(&body.soup.bounds, &candidate.soup.bounds, request.side());
            let rounding = own + coordinate_rounding(candidate_mesh.positions.iter());
            // Ties count as on-side: a slab resting exactly on a wall top
            // shares the boundary height, which is precisely the contact case.
            if (-rounding..0.0).contains(&ahead) {
                return Ok(None);
            }
            let beyond = ahead >= 0.0;
            if !(beyond || body.solid && candidate.solid) {
                continue;
            }
            // One farther off than the nearest so far, and than any contact,
            // changes neither.
            let apart = body.soup.bounds.gap(&candidate.soup.bounds);
            if apart > reach(request) && !(beyond && nearest.is_none_or(|nearest| apart <= nearest))
            {
                continue;
            }
            let (distance, _) =
                nearest_pair(&body.soup, &candidate.soup).map_err(|error| unmeasured(&error))?;
            let nearer =
                |so_far: Option<f64>| Some(so_far.map_or(distance, |so_far| so_far.min(distance)));
            if beyond {
                if distance > 0.0 && distance <= rounding {
                    return Ok(None);
                }
                nearest = nearer(nearest);
            }
            // Only a counterpart that near is touching at all; beyond it,
            // plan overlap is just something passing overhead.
            if distance > reach(request) + LENGTH {
                continue;
            }
            let back = Looking::new(candidate, request.side() == ContactSide::Below, 0.0);
            let shared = match strictly(request, [&faces, &back], rounding, tolerance) {
                Ok(Some(shared)) => shared,
                Err(refused) if refused.is_budget() => {
                    return Err(no_overlap(request.subject(), candidate_id, &refused));
                }
                Ok(None) | Err(_) => return Ok(None),
            };
            open += shared.open;
            let pair_area = shared.area;
            if pair_area > 0.0
                && pair_area >= request.tolerance().minimum_polygon_area_square_metres()
            {
                nearest = nearer(nearest);
                contact_area += pair_area;
                regions.push(shared.soup);
                touching.push((*candidate_id).clone());
            }
        }
        // A sloping side leaves the clearance's limit along a line, which the
        // rounding of a length moves by that over the slope.
        if open > whole * of_area_share((whole, whole)) {
            return Ok(None);
        }

        self.refuse_curved_near(request, nearest.unwrap_or(f64::INFINITY))?;

        // Two counterparts beneath one spot support it once.
        if overlapping(&regions) {
            match united(regions.concat(), tolerance) {
                Ok(region) if region.rounding == 0.0 => contact_area = region.area,
                _ => return Ok(None),
            }
        }
        // The overlays round apart from each other.
        let contact_area = contact_area.min(whole);

        ContactEvidence::try_new(
            request.clone(),
            whole,
            contact_area,
            nearest,
            touching,
            Evidence::exact(
                request.subject().source.clone(),
                locator!(
                    "axiolid:contact:{local_id}",
                    local_id = LocalId(request.subject())
                ),
            ),
        )
        .map(Some)
    }
}
