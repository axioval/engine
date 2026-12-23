//! Contact measurement backed by the Axiolid geometry kernel.
//!
//! ADR 0004: this module **measures**. It reports how much of a body's side is
//! in contact and what it touches; whether that is enough is a rule's decision.
//!
//! The contact is measured in plan, as the overlap of two footprints, and so
//! is the whole it is a share of: the footprint of the subject, which is what
//! its faces looking to either side cover (#565). Everything a touching
//! counterpart covers in plan counts, also where a step or a slope of the
//! underside lifts it off.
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

use axiolid_measure::{closest_points_on_triangles, surface_properties};
use axiolid_mesh::TriMesh;
use axioval_engine::{ContactError, ContactEvidence, ContactRequest, ContactService, ContactSide};
use axioval_ir::{Evidence, ObjectId};

use crate::geometry::{AxiolidGeometry, Triangle, triangles};
use crate::plan_area::{band, rounded, settled_overlap};
use crate::planar::{PlanarRefusal, measured_footprint, measured_overlap_area};
use crate::walking_surface::coordinate_rounding;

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
/// test would wrongly reject that.
fn ahead(subject: &[Triangle], candidate: &[Triangle], side: ContactSide) -> Option<f64> {
    match side {
        ContactSide::Above => Some(extreme(candidate, f64::max)? - extreme(subject, f64::max)?),
        ContactSide::Below => Some(extreme(subject, f64::min)? - extreme(candidate, f64::min)?),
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

/// The extreme z coordinate of a triangle set under `pick`.
fn extreme(triangles: &[Triangle], pick: fn(f64, f64) -> f64) -> Option<f64> {
    triangles.iter().flatten().map(|point| point.z).reduce(pick)
}

/// Nearest separation between two triangle sets.
///
/// Contact AREA is measured separately in plan by `planar_contact_area`;
/// this pass answers only "how close do they come", which is a 3D question.
fn nearest_separation(
    subject: &[Triangle],
    counterpart: &[Triangle],
) -> Result<Option<f64>, ContactError> {
    let mut nearest: Option<f64> = None;
    for subject_triangle in subject {
        for counterpart_triangle in counterpart {
            let pair = closest_points_on_triangles(*subject_triangle, *counterpart_triangle)
                .map_err(|_| ContactError::Unavailable)?;
            let distance = pair.distance_squared.sqrt();
            if !distance.is_finite() {
                return Err(ContactError::Unavailable);
            }
            nearest = Some(nearest.map_or(distance, |current: f64| current.min(distance)));
        }
    }
    Ok(nearest)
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
        let subject = triangles(subject_mesh);
        let first = subject
            .first()
            .ok_or(ContactError::UncheckableOrientation)?[0];
        let origin = [first.x.floor(), first.y.floor()];
        let subject = local(subject, origin);
        audited(
            request.subject(),
            &local_mesh(subject_mesh, origin),
            tolerance,
        )?;
        let own = rounded(request.subject(), subject_mesh);
        let Outline {
            area,
            along: subject_outline,
            wider: subject_wider,
        } = outline(&subject, tolerance);
        let area = area.map_err(|refused| no_footprint(request.subject(), &refused))?;
        let whole = widened(area, subject_outline, own + subject_wider);
        if whole.0 <= 0.0 {
            return Err(no_side(request.subject()));
        }

        let gap = request.tolerance().maximum_gap_metres();
        let least_polygon = request.tolerance().minimum_polygon_area_square_metres();
        let mut nearest: Option<(f64, f64)> = None;
        let mut widest = own;
        let mut contact = (0.0, 0.0);
        let mut touching = Vec::new();
        for (id, mesh) in counterparts {
            let candidate = local(triangles(mesh), origin);
            let other = rounded(id, mesh);
            widest = widest.max(other);
            let deviation = own + other;
            let Some(ahead) = ahead(&subject, &candidate, request.side()) else {
                continue;
            };
            if ahead < -deviation {
                continue;
            }
            let Some(distance) = nearest_separation(&subject, &candidate)? else {
                continue;
            };
            let near = ((distance - deviation).max(0.0), distance + deviation);
            nearest =
                Some(nearest.map_or(near, |so_far| (so_far.0.min(near.0), so_far.1.min(near.1))));
            if distance - deviation > gap {
                continue;
            }
            // Whatever they share is bounded by parts of their outlines.
            let candidate_outline = outline(&candidate, tolerance);
            let along = subject_outline + candidate_outline.along;
            let (shared, settled) = match measured_overlap_area(&subject, &candidate, tolerance) {
                Ok(shared) => (shared, 0.0),
                Err(refused) => settled_overlap(&subject, &candidate)
                    .ok()
                    .flatten()
                    .ok_or_else(|| no_overlap(request.subject(), id, &refused))?,
            };
            let area = widened(
                shared,
                along,
                deviation + settled + subject_wider + candidate_outline.wider,
            );
            if area.1 >= least_polygon {
                contact.1 += area.1;
            }
            // Coordinates that rounded cannot state a gap finer than their
            // rounding, so none finer is asked of them: two faces meant to
            // touch are measured within it of each other, never at zero.
            let touches = distance + deviation <= gap.max(2.0 * deviation);
            if touches && area.0 >= least_polygon {
                contact.0 += area.0;
                touching.push((*id).clone());
            }
        }
        self.refuse_curved_near(request, nearest.map_or(f64::INFINITY, |(_, most)| most))?;
        ContactEvidence::try_bounded(
            request.clone(),
            whole,
            (contact.0.min(whole.0), contact.1.min(whole.1)),
            nearest,
            touching,
            Evidence {
                source: request.subject().source.clone(),
                locator: format!(
                    "axiolid:contact:{}:coordinates-rounded-within={:.1e}m",
                    request.subject().local_id,
                    widest
                ),
                exact: false,
                witness: None,
            },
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

        let mut nearest: Option<f64> = None;
        let mut contact_area = 0.0;
        let mut touching = Vec::new();
        for (candidate_id, candidate_mesh) in counterparts {
            let candidate = triangles(candidate_mesh);
            let Some(ahead) = ahead(&subject, &candidate, request.side()) else {
                continue;
            };
            let rounding = own + coordinate_rounding(candidate_mesh.positions.iter());
            // Ties count as on-side: a slab resting exactly on a wall top
            // shares the boundary height, which is precisely the contact case.
            if ahead < 0.0 {
                if ahead >= -rounding {
                    return Ok(None);
                }
                continue;
            }
            let pair_nearest = nearest_separation(&subject, &candidate)?;
            if pair_nearest.is_some_and(|distance| distance > 0.0 && distance <= rounding) {
                return Ok(None);
            }
            if let Some(distance) = pair_nearest {
                nearest = Some(nearest.map_or(distance, |current: f64| current.min(distance)));
            }
            // Only a counterpart within the gap tolerance is touching at all;
            // beyond it, plan overlap is just something passing overhead.
            let within_gap =
                pair_nearest.is_some_and(|d| d <= request.tolerance().maximum_gap_metres());
            if !within_gap {
                continue;
            }
            // Measured in plan: how much of the face is covered seen from
            // above. Counting triangles that come near would take one
            // spanning the whole face as covered by whatever touches a part.
            let pair_area = match measured_overlap_area(&subject, &candidate, tolerance) {
                Ok(area) => area,
                Err(refused) if refused.is_budget() => {
                    return Err(no_overlap(request.subject(), candidate_id, &refused));
                }
                Err(_) => return Ok(None),
            };
            if pair_area >= request.tolerance().minimum_polygon_area_square_metres() {
                contact_area += pair_area;
                touching.push((*candidate_id).clone());
            }
        }

        self.refuse_curved_near(request, nearest.unwrap_or(f64::INFINITY))?;

        // Independent counterparts may each touch overlapping triangles, so the
        // summed area can exceed the footprint. Clamp rather than reject: its
        // own area is the true upper bound of how much of it can be covered.
        let contact_area = contact_area.min(whole);

        ContactEvidence::try_new(
            request.clone(),
            whole,
            contact_area,
            nearest,
            touching,
            Evidence::exact(
                request.subject().source.clone(),
                format!("axiolid:contact:{}", request.subject().local_id),
            ),
        )
        .map(Some)
    }
}
