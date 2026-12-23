//! Lines of sight from an eye point to a model object, past blockers.
//!
//! ADR 0004: this module proves what is in view; how many targets must be,
//! and from where, is a rule's decision.
//!
//! Each question is decided exactly (`view`). A **visible** answer is one
//! ray, checked with exact predicates, that crosses a target triangle before
//! any blocker triangle. A **hidden** answer cuts the shadows of all blocker
//! pieces from the target until nothing is left: a triangle, two coplanar
//! triangles of one mesh forming a convex quadrilateral (a wall face), or a
//! whole closed convex blocker (a column). Several blockers hide a target
//! together, all of them named (#555). What neither proves stays
//! **undecided**, never guessed.
//!
//! Only exact meshes are looked at: a tessellated target or blocker could
//! be seen, or see past, where its mesh says otherwise, so the request
//! refuses once either could matter (a tessellated target's distance is
//! still measured, widened by its chord deviation). A blocker whose body was not measured may hide anything, so it
//! refuses too; a declared bodiless blocker hides nothing and is skipped. A
//! blocker whose box lies apart from the box holding the eye and the target
//! cannot meet any segment between them, so it is not handed over.
//!
//! The sky obstruction of an eye takes an unmeasured obstacle the host
//! bounds within its bound: it is left out where nothing in the bound could
//! rise as high as what was measured, and refused by name otherwise (#507).
//!
//! The distance to the target is the least distance from the eye to its
//! triangles, widened by a rounding bound, so a target is left unlooked-at
//! only when it lies surely beyond the requested range.

use axiolid_core::{Point3, Vec3};
use axiolid_inspect::{Sight, contains};
use axiolid_measure::{
    closest_point_on_triangle, closest_points_on_segments, closest_points_on_triangles,
};
use axiolid_mesh::TriMesh;
use axioval_engine::{
    SightError, SightEvidence, SightOutcome, SightRequest, SightService, SightSurvey,
    SkyObstruction, SkyObstructionRequest,
};
use axioval_ir::{Evidence, ObjectId};
use std::f64::consts::FRAC_PI_2;
use std::rc::Rc;

use crate::free_space::within_bounds;
use crate::geometry::{AxiolidGeometry, Extent, Triangle, mesh_extent, triangles};

mod view;

/// The steps one survey's views may take together, one plane of a blocker
/// read at one point each (`view::Steps`), counted and never timed, so a
/// survey runs out alike on every machine and with any number of threads
/// (#515). A room's 70 targets past 60 walls of 3 to 6 layers took up to 13
/// million, about 25 million a second.
const SIGHT_STEPS: u64 = 500_000_000;

/// Relative rounding bound on a measured distance, and its absolute floor.
const DISTANCE_SLACK: f64 = 1e-9;

/// Assesses lines of sight over registered meshes using Axiolid.
#[derive(Debug)]
pub struct AxiolidSightService {
    geometry: AxiolidGeometry,
}

impl AxiolidSightService {
    /// Creates a service over the supplied geometry.
    #[must_use]
    pub fn new(geometry: AxiolidGeometry) -> Self {
        Self { geometry }
    }

    /// The mesh of an object asked about, or why it cannot be used.
    fn mesh(&self, object: &ObjectId, role: &str) -> Result<&TriMesh, SightError> {
        if let Some((_, reason)) = self.geometry.unmeasured_of(object) {
            return Err(SightError::Unavailable(message!(
                "{role} {object} has a body that was not measured: {reason}",
                role,
                object,
                reason
            )));
        }
        self.geometry
            .mesh(object)
            .ok_or_else(|| SightError::UnknownObject(object.clone()))
    }

    /// Refuses a tessellation, whose mesh is not the object's shape.
    fn exact(&self, object: &ObjectId, role: &str) -> Result<(), SightError> {
        if self.geometry.is_tessellated(object) {
            return Err(SightError::Unavailable(message!(
                "{role} {object} is a tessellation, so its mesh is not its shape",
                role,
                object
            )));
        }
        Ok(())
    }
}

crate::content::measured_content!(
    AxiolidSightService,
    |service| service.geometry,
    service.geometry.state("sight", None, None)
);

impl SightService for AxiolidSightService {
    fn content(&self) -> Option<&dyn axioval_engine::MeasuredContent> {
        Some(self)
    }

    fn assess_sight(&self, request: &SightRequest) -> Result<SightEvidence, SightError> {
        let mut lookout = Lookout::new(self, request.eye(), request.blockers(), SIGHT_STEPS)
            .within(request.eye_within_metres());
        lookout.look_at(request.target(), request.within_metres())
    }

    fn survey_sights(&self, survey: &SightSurvey) -> Vec<Result<SightEvidence, SightError>> {
        let mut lookout = Lookout::new(self, survey.eye(), survey.blockers(), SIGHT_STEPS)
            .within(survey.eye_within_metres());
        survey
            .targets()
            .iter()
            .map(|target| lookout.look_at(target, survey.within_metres()))
            .collect()
    }

    fn bounds_eyes(&self) -> bool {
        true
    }

    fn measure_sky_obstruction(
        &self,
        request: &SkyObstructionRequest,
    ) -> Result<SkyObstruction, SightError> {
        let wedge = Wedge::of(request);
        // Each obstacle's own greatest elevation, where it has a point in
        // front within the sector.
        let mut tops: Vec<(&ObjectId, f64)> = Vec::new();
        // The greatest elevation each unmeasured obstacle may reach within
        // its certified bound, where the bound comes in front.
        let mut bounded: Vec<(&ObjectId, f64)> = Vec::new();
        for obstacle in request.obstacles() {
            if self.geometry.has_no_body(obstacle) {
                continue;
            }
            if let Some(boxes) = self.geometry.certified_boxes(obstacle) {
                let top = boxes
                    .iter()
                    .filter_map(|boxed| wedge.highest_within(boxed))
                    .reduce(f64::max);
                if let Some(top) = top {
                    bounded.push((obstacle, top));
                }
                continue;
            }
            let mesh = self.mesh(obstacle, "obstacle")?;
            if mesh_extent(mesh).is_some_and(|extent| wedge.behind(&extent)) {
                continue;
            }
            self.exact(obstacle, "obstacle")?;
            let top = triangles(mesh)
                .iter()
                .filter_map(|triangle| wedge.highest(triangle))
                .reduce(f64::max);
            if let Some(top) = top {
                tops.push((obstacle, top));
            }
        }
        let greatest = tops
            .iter()
            .map(|(_, top)| *top)
            .fold(f64::NEG_INFINITY, f64::max);
        // An unmeasured obstacle rises no higher than its bound, so one
        // whose bound stays below every angle that counts (below the
        // horizon where nothing measured rises above it, else more than the
        // angles' rounding below the greatest measured) neither raises the
        // angle nor joins the obstacles attaining it: the answer is the one
        // it would have measured. Any other could raise the angle.
        let counts = (greatest - 2.0 * ANGLE_SLACK).max(-ANGLE_SLACK);
        if let Some((obstacle, _)) = bounded.iter().find(|(_, top)| *top >= counts) {
            let reason = self
                .geometry
                .unmeasured_of(obstacle)
                .map_or("", |(_, reason)| reason);
            return Err(SightError::Unavailable(message!(
                "obstacle {obstacle} has a body that was not measured ({reason}) and within its bound may rise above the others",
                obstacle,
                reason
            )));
        }
        let highest: Vec<ObjectId> = tops
            .iter()
            .filter(|(_, top)| *top > -ANGLE_SLACK && *top >= greatest - 2.0 * ANGLE_SLACK)
            .map(|(id, _)| (*id).clone())
            .collect();
        let angle = if greatest < -ANGLE_SLACK {
            (0.0, 0.0)
        } else {
            (
                (greatest - ANGLE_SLACK).max(0.0),
                (greatest + ANGLE_SLACK).min(FRAC_PI_2),
            )
        };
        let [x, y, z] = self
            .geometry
            .local_origin(&request.from().source)
            .point_to_model(request.eye());
        let [east, north] = request.toward();
        let named = highest
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(",");
        let evidence = Evidence {
            source: request.from().source.clone(),
            locator: format!(
                "sky-obstruction:{}:({x},{y},{z}):toward=({east},{north}):half-width={}:\
                 highest={named}{}",
                request.from(),
                request.half_width(),
                within_bounds(
                    &bounded
                        .iter()
                        .map(|(id, _)| (*id).clone())
                        .collect::<Vec<_>>()
                )
            ),
            exact: true,
            witness: None,
        };
        SkyObstruction::try_new(angle, highest, evidence)
    }
}

/// What a requested blocker is to every target seen from one eye.
enum Standing<'g> {
    /// Its body, the box it fills, and why it may not decide a view it could
    /// touch, when it may not.
    Body {
        mesh: &'g TriMesh,
        extent: Option<Extent>,
        inexact: Option<SightError>,
        /// What each of the eyes sees of it, read when first needed.
        seen: Option<view::Seen>,
    },
    /// It refuses every view it is asked for.
    Refused(SightError),
}

/// The views from one eye past one set of blockers: each blocker is read
/// once for all targets, and all targets share one budget of steps.
struct Lookout<'g> {
    service: &'g AxiolidSightService,
    eye: [f64; 3],
    /// How far the eye may lie from there in plan.
    within: f64,
    /// Where the eye may be (`view::eyes_within`).
    eyes: Vec<Point3>,
    /// The blockers with a body, in the order asked.
    blockers: Vec<(&'g ObjectId, Standing<'g>)>,
    steps: view::Steps,
    budget: u64,
}

impl<'g> Lookout<'g> {
    fn new(
        service: &'g AxiolidSightService,
        eye: [f64; 3],
        blockers: &'g [ObjectId],
        budget: u64,
    ) -> Self {
        let blockers = blockers
            .iter()
            .filter(|blocker| !service.geometry.has_no_body(blocker))
            .map(|blocker| {
                let standing = match service.mesh(blocker, "blocker") {
                    Err(refused) => Standing::Refused(refused),
                    Ok(mesh) => Standing::Body {
                        mesh,
                        extent: mesh_extent(mesh),
                        inexact: service.exact(blocker, "blocker").err(),
                        seen: None,
                    },
                };
                (blocker, standing)
            })
            .collect();
        Self {
            service,
            eye,
            within: 0.0,
            eyes: vec![point(eye)],
            blockers,
            steps: view::Steps::new(budget),
            budget,
        }
    }

    /// The same views from an eye known only within `within` metres in plan:
    /// each answer holds from every position it may have.
    fn within(mut self, within: f64) -> Self {
        self.within = within;
        self.eyes = view::eyes_within(point(self.eye), within);
        self
    }

    /// Whether the segment from the measured eye to `through` keeps farther
    /// from every blocker than the eye may lie from there, so that the
    /// segment from each position the eye may have misses them all.
    fn steady(&self, through: Point3, near: &[Vec<Triangle>]) -> bool {
        let from = point(self.eye);
        let sliver = sliver(from, through);
        let scale = [from, through]
            .iter()
            .fold(1.0_f64, |most, at| most.max(at.abs().max_element()));
        let margin = self.within * (1.0 + DISTANCE_SLACK) + DISTANCE_SLACK * scale;
        near.iter().flatten().all(|triangle| {
            self.steps.count(1);
            distance_to(sliver.as_ref(), (from, through), triangle).is_some_and(|gap| gap > margin)
        })
    }

    fn look_at(
        &mut self,
        target: &ObjectId,
        within: Option<f64>,
    ) -> Result<SightEvidence, SightError> {
        let geometry = &self.service.geometry;
        if geometry.has_no_body(target) {
            return Err(SightError::Unavailable(message!(
                "target {target} has no body to be seen",
                target
            )));
        }
        let mesh = self.service.mesh(target, "target")?;
        let [x, y, z] = self.eye;
        let eye = Point3::new(x, y, z);
        let distance = nearest(eye, mesh).ok_or_else(|| {
            SightError::Unavailable(message!(
                "target {target} has no triangles to be seen",
                target
            ))
        })?;
        // A tessellation lies within its chord deviation of the true surface.
        let deviation = geometry
            .fidelity(target)
            .map_err(|error| {
                SightError::Unavailable(message!("target {target}: {error}", target, error))
            })?
            .deviation_metres();
        let slack = DISTANCE_SLACK * (1.0 + distance) + deviation + self.within;
        let bounds = ((distance - slack).max(0.0), distance + slack);
        // The eye in model coordinates (#372).
        let [x, y, z] = geometry
            .local_origin(&target.source)
            .point_to_model(self.eye);
        let within_eye = if self.within > 0.0 {
            format!(":eye-within={:e}", self.within)
        } else {
            String::new()
        };
        let locator =
            |what: &str| format!("line-of-sight:({x},{y},{z}){within_eye}:{target}:{what}");
        let evidence = |what: &str| Evidence {
            source: target.source.clone(),
            locator: locator(what),
            exact: deviation <= 0.0,
            witness: None,
        };
        if within.is_some_and(|range| bounds.0 > range) {
            return SightEvidence::try_new(target.clone(), bounds, None, evidence("beyond-range"));
        }
        self.service.exact(target, "target")?;
        let reach = mesh_extent(mesh)
            .map(|(min, max)| {
                self.eyes.iter().fold((min, max), |(min, max), eye| {
                    let eye = [eye.x, eye.y, eye.z];
                    (
                        std::array::from_fn(|axis| min[axis].min(eye[axis])),
                        std::array::from_fn(|axis| max[axis].max(eye[axis])),
                    )
                })
            })
            .ok_or_else(|| {
                SightError::Unavailable(message!("target {target} has no positions", target))
            })?;
        let near = self.near(target, &reach)?;
        let blockers: Vec<view::Seen> = near.iter().map(|(_, seen)| Rc::clone(seen)).collect();
        // Read only for an eye known within a bound.
        let faces = std::cell::OnceCell::new();
        let steady = |through: Point3| {
            let faces: &Vec<Vec<Triangle>> = faces.get_or_init(|| {
                near.iter()
                    .filter_map(|(id, _)| geometry.mesh(id).map(triangles))
                    .collect()
            });
            self.steady(through, faces)
        };
        let sight = view::line_of_sight(&self.eyes, mesh, &blockers, &steady, &self.steps)
            .map_err(|refusal| self.refused(target, refusal))?;
        let (outcome, what) = match sight {
            Sight::Visible { through, .. } => (
                SightOutcome::Visible {
                    through: [through.x, through.y, through.z],
                },
                "visible".to_owned(),
            ),
            Sight::Hidden { occluders } => {
                let occluders: Vec<ObjectId> = occluders
                    .iter()
                    .filter_map(|index| near.get(*index).map(|(id, _)| (*id).clone()))
                    .collect();
                let named = occluders
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join(",");
                (
                    SightOutcome::Hidden { occluders },
                    format!("hidden-by:{named}"),
                )
            }
            _ => (SightOutcome::Undecided, "undecided".to_owned()),
        };
        SightEvidence::try_new(target.clone(), bounds, Some(outcome), evidence(&what))
    }

    fn refused(&self, target: &ObjectId, refusal: view::Refusal) -> SightError {
        match refusal {
            view::Refusal::Exhausted => SightError::OverBudget {
                budget: self.budget,
            },
            refusal => SightError::Unavailable(message!(
                "the view of {target} cannot be assessed: {error}",
                target,
                error = axioval_ir::wording::debugged(&refusal)
            )),
        }
    }

    /// The blockers whose box meets `reach`, the box holding the eye and
    /// the target, as seen from each of the eyes.
    fn near(
        &mut self,
        target: &ObjectId,
        reach: &Extent,
    ) -> Result<Vec<(&'g ObjectId, view::Seen)>, SightError> {
        let mut near = Vec::new();
        for index in 0..self.blockers.len() {
            let (blocker, standing) = &self.blockers[index];
            let blocker = *blocker;
            if blocker == target {
                continue;
            }
            let (mesh, seen) = match standing {
                Standing::Body { extent, .. }
                    if extent
                        .as_ref()
                        .is_some_and(|extent| !boxes_meet(extent, reach)) =>
                {
                    continue;
                }
                Standing::Refused(refusal)
                | Standing::Body {
                    inexact: Some(refusal),
                    ..
                } => return Err(refusal.clone()),
                Standing::Body { mesh, seen, .. } => (*mesh, seen.clone()),
            };
            let seen = if let Some(seen) = seen {
                seen
            } else {
                let read = self
                    .eyes
                    .iter()
                    .map(|eye| view::Blocker::new(*eye, mesh, &self.steps))
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(|refusal| self.refused(target, refusal))?;
                let read = Rc::new(read);
                if let Standing::Body { seen, .. } = &mut self.blockers[index].1 {
                    *seen = Some(Rc::clone(&read));
                }
                read
            };
            near.push((blocker, seen));
        }
        Ok(near)
    }
}

/// Bodies a straight sight line between two points is tested against,
/// read once for the many sight lines of one measurement (a sight
/// distance along an alignment samples many targets).
///
/// Two questions are answered, each a proof:
///
/// - [`Self::near`] names the obstacles that may come within a reach of
///   the segment from an eye to a target. An obstacle is cleared when
///   every triangle of its mesh lies farther than the reach, its chord
///   deviation and a rounding bound from the segment (measured against a
///   sliver triangle holding it, so never nearer than the true distance),
///   and the eye lies outside its mesh by the kernel's exact winding
///   number. Every segment from the eye to a point within the reach of
///   the target then misses it.
/// - [`Self::blocking`] names the exact obstacles the kernel's
///   `line_of_sight` proves to hide the target point: they hide every ray
///   from the eye to a small triangle across the sight line holding the
///   target, so the ray to the target meets them before it.
///
/// An unmeasured obstacle may stand anywhere, so it refuses the whole
/// question; a declared bodiless one is skipped. A tessellated obstacle
/// may be cleared by its deviation but never proves a block.
#[derive(Debug)]
pub struct SightObstacles<'g> {
    obstacles: Vec<Obstacle<'g>>,
}

#[derive(Debug)]
struct Obstacle<'g> {
    id: ObjectId,
    mesh: &'g TriMesh,
    triangles: Vec<Triangle>,
    extent: Extent,
    deviation: f64,
}

impl<'g> SightObstacles<'g> {
    /// The obstacles among `objects` that have a body in `geometry`.
    ///
    /// # Errors
    ///
    /// [`SightError::Unavailable`] for an unmeasured obstacle or one whose
    /// deviation is unusable, [`SightError::UnknownObject`] for one the
    /// geometry holds nothing about.
    pub fn new(geometry: &'g AxiolidGeometry, objects: &[ObjectId]) -> Result<Self, SightError> {
        let mut obstacles = Vec::new();
        for object in objects {
            if geometry.has_no_body(object) {
                continue;
            }
            if let Some((_, reason)) = geometry.unmeasured_of(object) {
                return Err(SightError::Unavailable(message!(
                    "obstacle {object} has a body that was not measured: {reason}",
                    object,
                    reason
                )));
            }
            let mesh = geometry
                .mesh(object)
                .ok_or_else(|| SightError::UnknownObject(object.clone()))?;
            let deviation = geometry
                .fidelity(object)
                .map_err(|error| {
                    SightError::Unavailable(message!("obstacle {object}: {error}", object, error))
                })?
                .deviation_metres();
            let Some(extent) = mesh_extent(mesh) else {
                continue;
            };
            obstacles.push(Obstacle {
                id: object.clone(),
                mesh,
                triangles: triangles(mesh),
                extent,
                deviation,
            });
        }
        Ok(Self { obstacles })
    }

    /// The obstacles not proven to stay farther than `reach` from the
    /// segment from `eye` to `target`, in the order given; none when every
    /// segment from the eye to a point within `reach` of the target is
    /// clear of every obstacle.
    #[must_use]
    pub fn near(&self, eye: [f64; 3], target: [f64; 3], reach: f64) -> Vec<&ObjectId> {
        let (from, to) = (point(eye), point(target));
        let sliver = sliver(from, to);
        let scale = eye
            .iter()
            .chain(&target)
            .fold(1.0_f64, |held, value| held.max(value.abs()));
        let segment_box: Extent = (
            std::array::from_fn(|axis| eye[axis].min(target[axis])),
            std::array::from_fn(|axis| eye[axis].max(target[axis])),
        );
        let mut near = Vec::new();
        for obstacle in &self.obstacles {
            let margin =
                (reach + obstacle.deviation) * (1.0 + DISTANCE_SLACK) + DISTANCE_SLACK * scale;
            let grown: Extent = (
                obstacle.extent.0.map(|value| value - margin),
                obstacle.extent.1.map(|value| value + margin),
            );
            if !boxes_meet(&grown, &segment_box) {
                continue;
            }
            let apart = obstacle.triangles.iter().all(|triangle| {
                distance_to(sliver.as_ref(), (from, to), triangle).is_some_and(|gap| gap > margin)
            });
            // Farther than the margin from every face: the reach around the
            // segment lies wholly inside the body or wholly outside it, as
            // the eye does.
            if !(apart && contains(obstacle.mesh, from) == Some(false)) {
                near.push(&obstacle.id);
            }
        }
        near
    }

    /// The exact obstacles proven to hide `target` from `eye`, sorted;
    /// `None` when no such proof was found. The target is taken as known
    /// within `within` metres: the proof covers every point that near it
    /// across the sight line.
    ///
    /// # Errors
    ///
    /// [`SightError::InvalidRequest`] for a point that is not finite or a
    /// target at the eye.
    pub fn blocking(
        &self,
        eye: [f64; 3],
        target: [f64; 3],
        within: f64,
    ) -> Result<Option<Vec<ObjectId>>, SightError> {
        let (from, to) = (point(eye), point(target));
        let along = to - from;
        let length = along.length();
        if !(length.is_finite() && length > 0.0 && within.is_finite()) {
            return Err(SightError::InvalidRequest(
                "the sight line has no finite length".into(),
            ));
        }
        let segment_box: Extent = (
            std::array::from_fn(|axis| eye[axis].min(target[axis]) - within),
            std::array::from_fn(|axis| eye[axis].max(target[axis]) + within),
        );
        let candidates: Vec<&Obstacle<'_>> = self
            .obstacles
            .iter()
            .filter(|obstacle| obstacle.deviation <= 0.0)
            .filter(|obstacle| boxes_meet(&obstacle.extent, &segment_box))
            .collect();
        if candidates.is_empty() {
            return Ok(None);
        }
        // A small triangle across the sight line whose inscribed circle
        // (half its circumradius) holds every point within `within` of the
        // target.
        let radius = 2.0 * within.max(1e-9 * (1.0 + length));
        let (u, v) = across(along * (1.0 / length));
        let corners: Vec<Point3> = [0.0_f64, 1.0, 2.0]
            .iter()
            .map(|corner| {
                let angle = corner * 2.0 * std::f64::consts::FRAC_PI_3;
                to + u * (radius * angle.cos()) + v * (radius * angle.sin())
            })
            .collect();
        let spot = TriMesh::new(corners, vec![0, 1, 2]);
        // The search is bounded by its cells; one small triangle takes few.
        let steps = view::Steps::new(u64::MAX);
        let sight = candidates
            .iter()
            .map(|obstacle| {
                view::Blocker::new(from, obstacle.mesh, &steps).map(|seen| Rc::new(vec![seen]))
            })
            .collect::<Result<Vec<_>, _>>()
            .and_then(|blockers| view::line_of_sight(&[from], &spot, &blockers, &|_| true, &steps));
        match sight {
            Ok(Sight::Hidden { occluders }) => {
                let mut named: Vec<ObjectId> = occluders
                    .iter()
                    .filter_map(|index| candidates.get(*index).map(|found| found.id.clone()))
                    .collect();
                named.sort();
                named.dedup();
                Ok((!named.is_empty()).then_some(named))
            }
            Ok(_) => Ok(None),
            Err(error) => Err(SightError::InvalidRequest(message!(
                "the sight line cannot be assessed: {error}",
                error = axioval_ir::wording::debugged(&error)
            ))),
        }
    }
}

fn point([x, y, z]: [f64; 3]) -> Point3 {
    Point3::new(x, y, z)
}

/// Two unit vectors across the unit direction `along` and across each
/// other.
fn across(along: Vec3) -> (Vec3, Vec3) {
    let helper = if along.x.abs() < 0.9 {
        Vec3::new(1.0, 0.0, 0.0)
    } else {
        Vec3::new(0.0, 1.0, 0.0)
    };
    let u = along.cross(helper);
    let u = u * (1.0 / u.length());
    (u, along.cross(u))
}

/// A thin triangle holding the segment from `from` to `to`; `None` for a
/// segment of no length.
fn sliver(from: Point3, to: Point3) -> Option<Triangle> {
    let along = to - from;
    let length = along.length();
    if !(length.is_finite() && length > 0.0) {
        return None;
    }
    let (u, _) = across(along * (1.0 / length));
    Some([from, to, to + u * (1e-6 * length)])
}

/// A lower bound on the distance from the segment `[from, to]` to
/// `triangle`: its distance to `sliver`, which holds the segment, or the
/// segment's own distance to a degenerate triangle's edges. `None` where
/// none can be measured.
fn distance_to(
    sliver: Option<&Triangle>,
    (from, to): (Point3, Point3),
    triangle: &Triangle,
) -> Option<f64> {
    let whole = match sliver {
        Some(sliver) => closest_points_on_triangles(*sliver, *triangle)
            .ok()
            .map(|pair| pair.distance_squared.sqrt()),
        None => closest_point_on_triangle(from, *triangle)
            .ok()
            .map(|closest| (closest - from).length()),
    };
    whole.or_else(|| {
        // A degenerate triangle is its edges.
        (0..3)
            .map(|i| {
                closest_points_on_segments([triangle[i], triangle[(i + 1) % 3]], [from, to])
                    .ok()
                    .map(|pair| pair.distance_squared.sqrt())
            })
            .try_fold(f64::INFINITY, |held, gap| gap.map(|gap| held.min(gap)))
    })
}

/// Bound on the rounding of a measured elevation angle, in radians.
const ANGLE_SLACK: f64 = 1e-9;

/// How far a certified bound is taken to reach beyond its own coordinates,
/// for the rounding of placing it, in metres.
const BOUND_ROUNDING: f64 = 1e-7;

/// How far in front of the eye, along the direction looked, a point must
/// lie to count: a body flush with the face the eye stands on does not
/// rise straight above it.
const IN_FRONT: f64 = 1e-6;

/// A point relative to the eye: how far ahead along the direction looked,
/// how far to its left, and how far above the eye, in metres.
#[derive(Clone, Copy, Debug)]
struct Local {
    ahead: f64,
    left: f64,
    above: f64,
}

impl Local {
    /// The point `share` of the way from `self` to `other`.
    fn towards(self, other: Self, share: f64) -> Self {
        Self {
            ahead: self.ahead + (other.ahead - self.ahead) * share,
            left: self.left + (other.left - self.left) * share,
            above: self.above + (other.above - self.above) * share,
        }
    }

    /// Its elevation angle above the eye's horizontal plane.
    fn elevation(self) -> f64 {
        self.above.atan2(self.ahead.hypot(self.left))
    }
}

/// The sector in front of an eye, in which obstacles are looked at.
struct Wedge {
    eye: [f64; 3],
    toward: [f64; 2],
    /// The tangent of the half-width; `None` for a half-plane.
    spread: Option<f64>,
}

impl Wedge {
    fn of(request: &SkyObstructionRequest) -> Self {
        let half = request.half_width();
        Self {
            eye: request.eye(),
            toward: request.toward(),
            spread: (half < FRAC_PI_2).then(|| half.tan()),
        }
    }

    fn local(&self, point: &Point3) -> Local {
        let [x, y, z] = [
            point.x - self.eye[0],
            point.y - self.eye[1],
            point.z - self.eye[2],
        ];
        let [east, north] = self.toward;
        Local {
            ahead: x * east + y * north,
            left: y * east - x * north,
            above: z,
        }
    }

    /// Whether a box lies wholly at or behind the line the eye looks out
    /// of, so no point of it is in front.
    fn behind(&self, (min, max): &Extent) -> bool {
        let [east, north] = self.toward;
        let ahead = |x: f64, y: f64| (x - self.eye[0]) * east + (y - self.eye[1]) * north;
        [
            ahead(min[0], min[1]),
            ahead(min[0], max[1]),
            ahead(max[0], min[1]),
            ahead(max[0], max[1]),
        ]
        .into_iter()
        .all(|value| value <= IN_FRONT)
    }

    /// The greatest elevation of any point of a body lying within `boxed`,
    /// `None` where no part of the box is within the sector.
    ///
    /// The box is grown by [`BOUND_ROUNDING`] for the rounding of placing
    /// it. Over any point of the plan the elevation grows with height, so
    /// the greatest within the box lies on its top face.
    fn highest_within(&self, (min, max): &Extent) -> Option<f64> {
        let min = min.map(|value| value - BOUND_ROUNDING);
        let max = max.map(|value| value + BOUND_ROUNDING);
        let corner = |x: f64, y: f64| Point3::new(x, y, max[2]);
        let (a, b) = (corner(min[0], min[1]), corner(max[0], min[1]));
        let (c, d) = (corner(max[0], max[1]), corner(min[0], max[1]));
        [[a, b, c], [a, c, d]]
            .iter()
            .filter_map(|triangle| self.highest(triangle))
            .reduce(f64::max)
    }

    /// The greatest elevation of the triangle's part within the sector,
    /// `None` where none of it is.
    ///
    /// Along any ray from the eye's vertical line, the elevation over a
    /// plane is monotone in the distance, so the greatest lies on the
    /// boundary of the part: on its edges, at an end or where an edge's
    /// elevation is stationary.
    fn highest(&self, triangle: &Triangle) -> Option<f64> {
        let corners: Vec<Local> = triangle.iter().map(|point| self.local(point)).collect();
        let ahead = clip(&corners, |point| point.ahead - IN_FRONT);
        let part = match self.spread {
            None => ahead,
            Some(spread) if spread > 0.0 => {
                let right = clip(&ahead, |point| point.ahead * spread - point.left);
                clip(&right, |point| point.ahead * spread + point.left)
            }
            Some(_) => on_line(&ahead),
        };
        match part.as_slice() {
            [] => None,
            [point] => Some(point.elevation()),
            points => (0..points.len())
                .map(|at| edge_highest(points[at], points[(at + 1) % points.len()]))
                .reduce(f64::max),
        }
    }
}

/// The part of the convex polygon `points` where `side` is not negative.
fn clip(points: &[Local], side: impl Fn(&Local) -> f64) -> Vec<Local> {
    let mut kept = Vec::new();
    for (at, point) in points.iter().enumerate() {
        let next = points[(at + 1) % points.len()];
        let (here, there) = (side(point), side(&next));
        if here >= 0.0 {
            kept.push(*point);
        }
        if (here >= 0.0) != (there >= 0.0) {
            kept.push(point.towards(next, here / (here - there)));
        }
    }
    kept
}

/// The part of the convex polygon `points` on the vertical plane straight
/// ahead of the eye (`left` zero): the polygon itself where it lies in
/// that plane, otherwise the points where its edges cross it.
#[allow(clippy::float_cmp)]
fn on_line(points: &[Local]) -> Vec<Local> {
    if points.iter().all(|point| point.left == 0.0) {
        return points.to_vec();
    }
    let mut crossing = Vec::new();
    for (at, point) in points.iter().enumerate() {
        let next = points[(at + 1) % points.len()];
        if point.left == 0.0 {
            crossing.push(*point);
        } else if (point.left < 0.0) != (next.left < 0.0) && next.left != 0.0 {
            let mut met = point.towards(next, point.left / (point.left - next.left));
            met.left = 0.0;
            crossing.push(met);
        }
    }
    crossing
}

/// The greatest elevation along the segment from `start` to `end`: at an
/// end, or where `above / distance` is stationary, which for a straight
/// segment is one root of a linear equation.
fn edge_highest(start: Local, end: Local) -> f64 {
    let ends = start.elevation().max(end.elevation());
    let (ahead, left, above) = (
        end.ahead - start.ahead,
        end.left - start.left,
        end.above - start.above,
    );
    // The squared plan distance is `a·s² + b·s + c` along the share `s`.
    let a = ahead * ahead + left * left;
    let b = 2.0 * (start.ahead * ahead + start.left * left);
    let c = start.ahead * start.ahead + start.left * start.left;
    let denominator = above * b / 2.0 - start.above * a;
    if denominator == 0.0 {
        return ends;
    }
    let share = (start.above * b / 2.0 - above * c) / denominator;
    if share > 0.0 && share < 1.0 {
        ends.max(start.towards(end, share).elevation())
    } else {
        ends
    }
}

/// Whether two closed boxes share a point.
fn boxes_meet(a: &Extent, b: &Extent) -> bool {
    (0..3).all(|axis| a.0[axis] <= b.1[axis] && b.0[axis] <= a.1[axis])
}

/// The least distance from `point` to the mesh's triangles; `None` for a
/// mesh without triangles. A degenerate triangle is measured by its edges.
fn nearest(point: Point3, mesh: &TriMesh) -> Option<f64> {
    let mut best: Option<f64> = None;
    for triangle in triangles(mesh) {
        let distance = match closest_point_on_triangle(point, triangle) {
            Ok(closest) => Some((closest - point).length()),
            Err(_) => (0..3)
                .filter_map(|i| {
                    closest_points_on_segments([triangle[i], triangle[(i + 1) % 3]], [point, point])
                        .ok()
                        .map(|pair| pair.distance_squared.sqrt())
                })
                .reduce(f64::min),
        };
        if let Some(distance) = distance {
            best = Some(best.map_or(distance, |held| held.min(distance)));
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;
    use axioval_ir::SourceId;

    fn id(local: &str) -> ObjectId {
        ObjectId::new(SourceId::new("cad", "m").unwrap(), local).unwrap()
    }

    /// A closed box.
    fn cuboid([x0, y0, z0]: [f64; 3], [x1, y1, z1]: [f64; 3]) -> TriMesh {
        let corners = [[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
        let positions = [z0, z1]
            .iter()
            .flat_map(|z| corners.map(|[x, y]| Point3::new(x, y, *z)))
            .collect();
        TriMesh::new(
            positions,
            vec![
                0, 2, 1, 0, 3, 2, 4, 5, 6, 4, 6, 7, 0, 1, 5, 0, 5, 4, 3, 7, 6, 3, 6, 2, 0, 4, 7, 0,
                7, 3, 1, 2, 6, 1, 6, 5,
            ],
        )
    }

    /// Targets `t0` to `t5` in a row behind two walls, one of them short.
    fn street() -> (AxiolidSightService, Vec<ObjectId>, Vec<ObjectId>) {
        let mut geometry = AxiolidGeometry::new()
            .with_mesh(id("long"), cuboid([2.0, -8.0, 0.0], [2.2, 1.0, 3.0]))
            .with_mesh(id("short"), cuboid([3.0, 0.5, 0.0], [3.2, 2.0, 3.0]));
        let mut targets = Vec::new();
        for index in 0..6_u32 {
            let (target, y) = (id(&format!("t{index}")), 1.5 * f64::from(index) - 3.0);
            geometry =
                geometry.with_mesh(target.clone(), cuboid([6.0, y, 0.0], [6.2, y + 1.0, 2.0]));
            targets.push(target);
        }
        let blockers = vec![id("long"), id("short")];
        (AxiolidSightService::new(geometry), targets, blockers)
    }

    const EYE: [f64; 3] = [0.0, 0.0, 1.5];

    /// A survey answers each target as it is answered alone, and reads each
    /// blocker once.
    #[test]
    fn a_survey_answers_each_target_as_alone_for_less_work() {
        let (service, targets, blockers) = street();
        let mut together = Lookout::new(&service, EYE, &blockers, u64::MAX);
        let (mut seen, mut apart) = ([0; 2], 0);
        for target in &targets {
            let mut alone = Lookout::new(&service, EYE, &blockers, u64::MAX);
            let answer = alone.look_at(target, None).unwrap();
            assert_eq!(together.look_at(target, None).unwrap(), answer);
            seen[usize::from(matches!(
                answer.outcome(),
                Some(SightOutcome::Hidden { .. })
            ))] += 1;
            apart += alone.steps.taken();
        }
        assert!(seen.iter().all(|count| *count > 0), "{seen:?}");
        assert!(together.steps.taken() < apart);
    }

    /// Steps are counted alike every time, one step fewer runs out, and
    /// every target after that is refused with the budget named.
    #[test]
    fn views_past_their_shared_budget_are_refused_by_name() {
        let (service, targets, blockers) = street();
        let run = |budget: u64| {
            let mut lookout = Lookout::new(&service, EYE, &blockers, budget);
            let answers: Vec<_> = targets
                .iter()
                .map(|target| lookout.look_at(target, None))
                .collect();
            (answers, lookout.steps.taken())
        };
        let (all, steps) = run(u64::MAX);
        assert!(all.iter().all(Result::is_ok));
        assert_eq!(run(steps), (all.clone(), steps));
        let budget = steps / 2;
        let (some, _) = run(budget);
        let decided = some.iter().take_while(|answer| answer.is_ok()).count();
        assert!((1..targets.len()).contains(&decided), "{decided}");
        assert_eq!(some[..decided], all[..decided]);
        for answer in &some[decided..] {
            assert_eq!(answer, &Err(SightError::OverBudget { budget }));
        }
        assert_eq!(
            SightError::OverBudget { budget: 12 }.to_string(),
            "the search for the views was stopped past the sight budget of 12 steps"
        );
    }
}
