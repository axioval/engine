//! Metric routes over walkable surfaces on one level.
//!
//! ADR 0004: this module measures how long a route is and whether one
//! exists; whether that length is acceptable is a capability's decision.
//!
//! # What is measured
//!
//! The host declares the walkable surfaces (spaces), the portals (doors and
//! openings) and the vertical connectors. Every other object with a body is an
//! obstacle where it enters the band between the mobility profile's maximum
//! step and its clear height above a floor, so a threshold lower than a step
//! is stepped over and a ceiling above the head is not in the way.
//!
//! A route stays on the origin's **level**: the surfaces reachable from it
//! through portals and shared boundaries whose floors differ by no more than
//! the maximum step. Lengths are measured in plan. A request carrying
//! connectors climbs through them instead, across levels (see `climb`).
//!
//! # Verdicts available with `axiolid-overlay` 0.3.0
//!
//! - **Reachable**: a path proposed through the free region eroded from
//!   inside, accepted only once the body's sweep along
//!   it is proven inside the free region with exact booleans, and only if
//!   every door it crosses admits the body (a bodiless opening does; a door
//!   only through a stated clear width). Its length is the upper bound.
//! - **Lower bound**: the exact visibility-graph shortest path for a point
//!   through the level's free region, with every portal too narrow for the
//!   body cut at its mid-line. A body's centre can only move where a point
//!   can, so no route is shorter. Without complete evidence the bound falls
//!   back to the straight line between the points.
//! - **Blocked**, with complete evidence, when that point path does not exist
//!   (the destination is off the level, or free space and narrow portals
//!   separate the points) and no vertical connector touches the level.
//! - **Refused** otherwise. In particular, a gap between obstacles narrower
//!   than the body inside a room cannot be proven blocking until the kernel
//!   publishes one-sided erosion (`Region::erode_inner`, axiolid-overlay
//!   0.3.1); today such a route refuses rather than reports blocked.
//!
//! # Many targets
//!
//! Nearest-target and farthest-point queries build one `axiolid-route`
//! distance map over the level's free region, from every target placed on
//! the level at once. A target may stand in a portal as well as on a
//! surface, and the level then also holds the corridor of every portal
//! opening from it onto nothing else of it (an exit to the outside). A
//! target the service cannot place counts only by its straight-line
//! distance, which no route beats; one placed off a closed level is
//! unreachable.
//!
//! - **Nearest target**: the map's point distance is the lower bound; for a
//!   point body it is also the upper bound, since the kernel's path
//!   (axiolid/kernel#187, #189) stays in the closed free region. For a body
//!   with a radius the upper bound is a proven sweep to one target, as for a
//!   single route. Unreachable needs complete evidence and every placed
//!   target separated from the origin, as `Blocked` does.
//! - **Farthest point**: `axiolid-route`'s bracket of the largest map
//!   distance over the region's free part, measured for a point only (a
//!   body's positions need one-sided erosion). The upper bound holds
//!   whatever is missing, because missing free space only lengthens routes;
//!   the lower bound is the bracket's only on a closed level with every
//!   target placed, and otherwise the witness's straight-line distance to
//!   the nearest target. A part of the region no target reaches is
//!   reported, with a point of it, only on a closed level.

mod bounded;
mod climb;
mod kept;
mod legs;
mod maps;
mod sliver;
mod weighted;
mod within;

use axioval_ir::wording::{Listed as _, concat};
use std::any::TypeId;
use std::cell::{Cell, RefCell};
use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, OnceLock};

use axiolid_core::Point2;
use axiolid_mesh::TriMesh;
use axiolid_route::{FarthestError, MapError, Unreachable};
use axioval_engine::{
    BlockedMetricRouteEvidence, CompleteMetricEvidence, ContentDigest, DerivationError,
    DerivationKind, DerivationStore, DerivationVersion, FarthestPointEvidence,
    FarthestPointOutcome, FarthestPointRequest, ForcedWalkOutcome, ForcedWalkRequest, Inputs,
    LengthInterval, MetricPoint, MetricRouteEvidence, MetricRouteOutcome, MetricRouteRequest,
    MetricRoutingError, MetricRoutingService, MetricRoutingServiceHandle, MobilityProfile,
    NearestTargetEvidence, NearestTargetOutcome, NearestTargetRequest, PathTrace, PathTraceRequest,
    Precision, RouteLegs, RouteLegsRequest, UnreachableRegionEvidence, UnreachableTargetsEvidence,
};
use axioval_ir::{Evidence, ObjectId, SourceId};

use crate::geometry::{AxiolidGeometry, triangles};
use crate::planar::projected_polygons;
use crate::walkable::{
    BoundedObstacle, Clearance, EROSION_STEPS, Floor, MARGIN, ON_SURFACE, Obstacle, Plan,
    PortalFacts, PortalFrame, REACH, ROUTE_BUDGET, SWEEP_STEPS, Side, body, bounded_obstacles_of,
    bounded_obstructions, contains, corridor, crosses_mid_line, floor, intersect, join,
    meets_barrier, mid_line, mid_line_barriers, obstruction, plan_gap, polygon, segment_cover,
    separated, sides, standing_points, states, subtract, touching, trapezoids, union,
    witness_through,
};

use self::kept::{Against, Free};
use self::maps::Shared;

/// Relative allowance for the rounding of a summed polyline length.
const LENGTH_ROUNDING: f64 = 1e-12;

/// How many standing places next to an object a walk up to it considers,
/// nearest first, and how many of those whose reach is clear it tries to
/// walk to.
const APPROACH_CANDIDATES: usize = 32;
const APPROACH_WITNESSES: usize = 4;

/// Relative allowance for the rounding of a reach's covered length.
const APPROACH_ROUNDING: f64 = 1e-9;

/// The steps one query's walks may take together: one step is one edge of
/// the free region compared with a body's sweep, or one pair of vertices
/// compared with one edge in a visibility graph, the maps and erosions a
/// check keeps counted as if built (#546). A query is refused past it by
/// name. Every room of a level of 24 took under 1 % of it.
const WALK_STEPS: u64 = 4_000_000_000;

/// The work of one query, counted against [`WALK_STEPS`].
pub(crate) struct Walks {
    taken: Cell<u64>,
    budget: u64,
    /// The regions charged for their erosion, by address.
    eroded: RefCell<Vec<*const Plan>>,
}

impl Walks {
    fn new(budget: u64) -> Self {
        Self {
            taken: Cell::new(0),
            budget,
            eroded: RefCell::default(),
        }
    }

    /// Counts `steps` about to be taken, refusing them past the budget. The
    /// words never show: [`Self::outcome`] names the budget.
    fn take(&self, steps: u64) -> Result<(), String> {
        self.taken.set(self.taken.get().saturating_add(steps));
        if self.taken.get() > self.budget {
            return Err("the walking budget ran out".into());
        }
        Ok(())
    }

    /// Counts the visibility graphs a map reads.
    fn graphs(&self, map: &weighted::Map) -> Result<(), String> {
        for vertices in map.vertices() {
            self.take((vertices as u64).saturating_pow(3))?;
        }
        Ok(())
    }

    /// Counts a walk tried through `domain`: two sweeps held to it, and once
    /// a query its erosion.
    fn walk(&self, domain: &Free) -> Result<(), String> {
        let edges = domain.edges() as u64;
        let region = Arc::as_ptr(domain);
        if !self.eroded.borrow().contains(&region) {
            self.eroded.borrow_mut().push(region);
            self.take(edges.saturating_mul(EROSION_STEPS))?;
        }
        self.take(edges.saturating_mul(2 * SWEEP_STEPS))
    }

    /// What the query answers, or the budget it ran past.
    fn outcome<T>(&self, found: Result<T, String>) -> Result<T, MetricRoutingError> {
        if self.taken.get() > self.budget {
            return Err(MetricRoutingError::OverBudget {
                budget: self.budget,
            });
        }
        found.map_err(MetricRoutingError::Unavailable)
    }
}

/// Metric routes over host-declared walkable surfaces and portals.
pub struct AxiolidMetricRoutingService {
    routing: Arc<Routing>,
    /// The digest of what is declared in `routing`, taken once
    /// ([`Self::declared`]).
    declared: OnceLock<ContentDigest>,
    /// `routing` with every body known only within bounds in the way, where
    /// there is one ([`bounded`]).
    guarded: OnceLock<Option<Arc<Routing>>>,
}

/// What a metric-routing service routes over: the geometry and the host's
/// declarations. What the declarations yield ([`Prepared`]) is the check's
/// derivation store's, keyed over this state ([`PreparedRoutes`], #443):
/// the service keeps nothing of its own.
#[derive(Clone)]
pub(crate) struct Routing {
    geometry: AxiolidGeometry,
    source: SourceId,
    surfaces: BTreeSet<ObjectId>,
    portals: BTreeSet<ObjectId>,
    connectors: BTreeSet<ObjectId>,
    facts: PortalFacts,
    /// The state this one guards: the same but for the bodies known only
    /// within bounds, which stand in the way here and not there
    /// ([`bounded`]).
    guards: Option<Arc<Routing>>,
}

/// What the declarations yield, independent of any request.
pub(crate) struct Prepared {
    floors: Vec<Floor>,
    /// Declared surfaces, portals and connectors that could not be measured.
    gaps: Vec<String>,
    portals: Vec<(PortalFrame, [Option<Side>; 2], Clearance)>,
    touching: Vec<(usize, usize)>,
    /// Connector extents, for detours off the level.
    connectors: Vec<(ObjectId, crate::geometry::Extent)>,
    /// The extent enclosing each measured body, which every request reads
    /// of every obstacle.
    extents: HashMap<ObjectId, crate::geometry::Extent>,
    /// The meshed bodies known only within bounds ([`walkable::doubtful`]).
    ///
    /// [`walkable::doubtful`]: crate::walkable::doubtful
    doubtful: BTreeSet<ObjectId>,
}

/// Where a point stands: on a surface, or inside a portal's thickness.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Place {
    Floor(usize),
    Portal(usize),
}

/// The surfaces a route from some start may use, and how they join.
struct Level {
    floors: BTreeSet<usize>,
    /// Portals joining two of the level's floors.
    crossings: Vec<usize>,
    /// Portals opening from one of the level's floors onto no other floor
    /// of it; only many-target queries walk into them.
    ends: Vec<usize>,
    /// Why the level may not be closed; empty when it is.
    incomplete: Vec<String>,
    /// The level's surfaces, for evidence.
    text: String,
}

impl Level {
    fn complete(&self) -> bool {
        self.incomplete.is_empty()
    }

    /// Whether a place lies in the level's free region (with its ends).
    fn holds(&self, place: Place) -> bool {
        match place {
            Place::Floor(index) => self.floors.contains(&index),
            Place::Portal(index) => self.crossings.contains(&index) || self.ends.contains(&index),
        }
    }
}

/// Portals too narrow for a body: mid-line barriers for a point path, and
/// bands no body centre enters.
#[derive(Default)]
struct Narrow {
    barriers: Vec<Vec<Point2>>,
    cuts: Vec<axiolid_overlay::Polygon>,
    names: Vec<String>,
}

/// How each target of a many-target query stands against the level.
struct Targets {
    /// Indices of the targets placed on the level.
    placed: Vec<usize>,
    /// Targets bounded only by a straight line, with why.
    straight: Vec<(usize, String)>,
}

impl AxiolidMetricRoutingService {
    /// Creates a service over the supplied geometry.
    #[must_use]
    pub fn new(geometry: AxiolidGeometry, source: SourceId) -> Self {
        Self {
            routing: Arc::new(Routing {
                geometry,
                source,
                surfaces: BTreeSet::new(),
                portals: BTreeSet::new(),
                connectors: BTreeSet::new(),
                facts: PortalFacts::default(),
                guards: None,
            }),
            declared: OnceLock::new(),
            guarded: OnceLock::new(),
        }
    }

    /// The declarations, changed by `declare`: unshared while the host
    /// declares, so changed in place.
    fn declare(self, declare: impl FnOnce(Routing) -> Routing) -> Self {
        let routing = Arc::try_unwrap(self.routing).unwrap_or_else(|shared| (*shared).clone());
        Self {
            routing: Arc::new(declare(routing)),
            declared: OnceLock::new(),
            guarded: OnceLock::new(),
        }
    }

    /// The routing with every body known only within bounds in the way; `None`
    /// where there is none.
    fn guarded(&self) -> Option<&Arc<Routing>> {
        self.guarded
            .get_or_init(|| {
                let routing = &self.routing;
                let any = !routing.prepared().doubtful.is_empty()
                    || routing
                        .geometry
                        .unmeasured()
                        .any(|(id, _)| routing.obstructs(id));
                any.then(|| {
                    Arc::new(Routing {
                        guards: Some(Arc::clone(routing)),
                        ..(**routing).clone()
                    })
                })
            })
            .as_ref()
    }

    /// The digest of everything the host declared beside the geometry.
    fn declared(&self) -> ContentDigest {
        *self.declared.get_or_init(|| {
            let Routing {
                geometry: _,
                source: _,
                surfaces,
                portals,
                connectors,
                facts,
                guards: _,
            } = &*self.routing;
            ContentDigest::of(&(surfaces, portals, connectors, facts))
        })
    }

    /// Declares a walkable surface: a closed body standing on its floor.
    #[must_use]
    pub fn with_surface(self, surface: ObjectId) -> Self {
        self.declare(|routing| routing.with_surface(surface))
    }

    /// Declares a door or opening a route may pass through. Its body is not
    /// an obstacle.
    #[must_use]
    pub fn with_portal(self, portal: ObjectId) -> Self {
        self.declare(|routing| routing.with_portal(portal))
    }

    /// Declares a bodiless opening and the exact planar shape of its void.
    #[must_use]
    pub fn with_opening_void(self, opening: ObjectId, mesh: TriMesh) -> Self {
        self.declare(|routing| routing.with_opening_void(opening, mesh))
    }

    /// Declares an opening whose void is a tessellation; it is not measured.
    #[must_use]
    pub fn with_tessellated_opening_void(self, opening: ObjectId, mesh: TriMesh) -> Self {
        self.declare(|routing| routing.with_tessellated_opening_void(opening, mesh))
    }

    /// Declares an opening whose void could not be meshed.
    #[must_use]
    pub fn with_unmeasured_opening_void(
        self,
        opening: ObjectId,
        reason: impl Into<String>,
    ) -> Self {
        self.declare(|routing| routing.with_unmeasured_opening_void(opening, reason))
    }

    /// States the clear width, in metres, a door's leaf and lining leave.
    #[must_use]
    pub fn with_clear_width(self, portal: ObjectId, metres: f64) -> Self {
        self.declare(|routing| routing.with_clear_width(portal, metres))
    }

    /// Declares a vertical connector (a lift, stair or ramp). Routes do not
    /// climb it, but a level it touches is not closed, so no route leaving
    /// that level is reported blocked.
    #[must_use]
    pub fn with_connector(self, connector: ObjectId) -> Self {
        self.declare(|routing| routing.with_connector(connector))
    }
}

impl Routing {
    /// A plan point of `source`'s meshes in its model coordinates, as
    /// evidence reports it (#372).
    pub(crate) fn shown(&self, source: &SourceId, point: Point2) -> [f64; 2] {
        self.geometry
            .local_origin(source)
            .to_model([point.x, point.y])
    }

    fn with_surface(mut self, surface: ObjectId) -> Self {
        self.surfaces.insert(surface);
        self
    }

    fn with_portal(mut self, portal: ObjectId) -> Self {
        self.portals.insert(portal);
        self
    }

    fn with_opening_void(mut self, opening: ObjectId, mesh: TriMesh) -> Self {
        self.portals.insert(opening.clone());
        self.facts = self.facts.with_void(opening, mesh, true);
        self
    }

    fn with_tessellated_opening_void(mut self, opening: ObjectId, mesh: TriMesh) -> Self {
        self.portals.insert(opening.clone());
        self.facts = self.facts.with_void(opening, mesh, false);
        self
    }

    fn with_unmeasured_opening_void(
        mut self,
        opening: ObjectId,
        reason: impl Into<String>,
    ) -> Self {
        self.portals.insert(opening.clone());
        self.facts = self.facts.with_unmeasured_void(opening, reason.into());
        self
    }

    fn with_clear_width(mut self, portal: ObjectId, metres: f64) -> Self {
        self.facts = self.facts.with_clear_width(portal, metres);
        self
    }

    fn with_connector(mut self, connector: ObjectId) -> Self {
        self.connectors.insert(connector);
        self
    }

    /// What the declarations yield: the check's, prepared once for every
    /// request, rule and thread routing over them ([`PreparedRoutes`]).
    fn prepared(self: &Arc<Self>) -> Arc<Prepared> {
        if let Some(open) = &self.guards {
            return open.prepared();
        }
        let key = PreparedKey {
            routing: Over(Arc::clone(self)),
            precision: Precision::Exact,
        };
        // A store refusing the read (a cycle or a precision class, neither
        // of which a preparation can meet) prepares it here.
        DerivationStore::derive_current::<PreparedRoutes>(&key)
            .unwrap_or_else(|_| Arc::new(self.prepare()))
    }

    fn prepare(&self) -> Prepared {
        let mut gaps = Vec::new();
        let mut floors = Vec::new();
        for surface in &self.surfaces {
            match floor(&self.geometry, surface) {
                Ok(found) => floors.push(found),
                Err(reason) => gaps.push(reason),
            }
        }
        let mut portals = Vec::new();
        for portal in &self.portals {
            let measured = self.facts.frame(&self.geometry, portal).and_then(|frame| {
                let sides = sides(&frame, &floors)?;
                Ok((frame, sides, self.facts.clearance(portal)?))
            });
            match measured {
                Ok(found) => portals.push(found),
                Err(reason) => gaps.push(reason),
            }
        }
        let mut pairs = Vec::new();
        for a in 0..floors.len() {
            for b in a + 1..floors.len() {
                let (first, second) = (&floors[a], &floors[b]);
                if first.z0 >= second.top - ON_SURFACE || second.z0 >= first.top - ON_SURFACE {
                    continue;
                }
                match touching(&first.footprint, &second.footprint) {
                    Ok(true) => pairs.push((a, b)),
                    Ok(false) => {}
                    Err(reason) => gaps.push(reason),
                }
            }
        }
        let mut connectors = Vec::new();
        for connector in &self.connectors {
            match self.geometry.enclosing_extent(connector) {
                Some(extent) => connectors.push((connector.clone(), extent)),
                None => gaps.push(message!(
                    "vertical connector {connector} has no measured body",
                    connector
                )),
            }
        }
        Prepared {
            floors,
            gaps,
            portals,
            touching: pairs,
            connectors,
            extents: self
                .geometry
                .objects()
                .filter_map(|(id, _)| Some((id.clone(), self.geometry.enclosing_extent(id)?)))
                .collect(),
            doubtful: self.doubtful(),
        }
    }

    fn evidence(&self, locator: String) -> Evidence {
        Evidence::exact(self.source.clone(), locator)
    }

    /// Evidence from `source`, naming the products left out for stating no
    /// shape (#458).
    fn exact(&self, source: SourceId, locator: impl AsRef<str>) -> Evidence {
        let skipped = self.skipped_shapeless();
        Evidence::exact(
            source,
            locator!(
                "{locator}{without_shape}",
                locator = locator.as_ref(),
                without_shape = crate::free_space::without_shape(&skipped)
            ),
        )
    }

    fn completeness(&self, locator: &str) -> Result<CompleteMetricEvidence, String> {
        let skipped = self.skipped_shapeless();
        CompleteMetricEvidence::try_new(self.evidence(locator!(
            "{locator}{without_shape}",
            locator,
            without_shape = crate::free_space::without_shape(&skipped)
        )))
        .map_err(|e| e.to_string())
    }

    /// The products that state no shape, left out of the obstacles (#458).
    fn skipped_shapeless(&self) -> Vec<ObjectId> {
        self.geometry
            .shapeless()
            .filter(|id| !self.surfaces.contains(*id) && !self.portals.contains(*id))
            .cloned()
            .collect()
    }

    /// Whether a body may obstruct: any but the surfaces and portals and the
    /// products that state no shape.
    fn obstructs(&self, id: &ObjectId) -> bool {
        !self.surfaces.contains(id) && !self.portals.contains(id) && !self.geometry.is_shapeless(id)
    }

    /// The meshed bodies known only within bounds.
    fn doubtful(&self) -> BTreeSet<ObjectId> {
        self.geometry
            .objects()
            .map(|(id, _)| id)
            .filter(|id| self.obstructs(id))
            .filter(|id| {
                crate::walkable::obstacles(&self.geometry, [*id])
                    .is_ok_and(|found| found.iter().any(crate::walkable::doubtful))
            })
            .cloned()
            .collect()
    }

    /// The measured bodies that obstruct, those known only within bounds
    /// among them. An unmeasured one without a bound leaves free space
    /// unknown.
    fn obstacles(&self, prepared: &Prepared) -> Result<Vec<Obstacle<'_>>, String> {
        Ok(self.bounded_obstacles(prepared)?.0)
    }

    /// The bodies that obstruct, an unmeasured one the host bounds (an
    /// enclosure or authored boxes, #430) apart, as a possible obstacle. One without a bound still refuses; a product
    /// that states no shape obstructs nothing (#458).
    fn bounded_obstacles(
        &self,
        prepared: &Prepared,
    ) -> Result<(Vec<Obstacle<'_>>, Vec<BoundedObstacle<'_>>), String> {
        let others = |id: &&ObjectId| {
            !self.surfaces.contains(*id)
                && !self.portals.contains(*id)
                && !self.geometry.is_shapeless(id)
        };
        if let Some((id, reason)) = self.geometry.unmeasured().find(|(id, _)| {
            others(id)
                && self.geometry.enclosure(id).is_none()
                && self
                    .geometry
                    .unmeasured_bound(id)
                    .is_none_or(<[crate::geometry::Extent]>::is_empty)
        }) {
            return Err(message!(
                "{id} has a body that was not measured, so free space is unknown: {reason}",
                id,
                reason
            ));
        }
        bounded_obstacles_of(
            &self.geometry,
            self.geometry
                .objects()
                .map(|(id, _)| id)
                .chain(self.geometry.unmeasured().map(|(id, _)| id))
                .filter(|id| others(id)),
            |id| prepared.extents.get(id).copied(),
        )
    }

    /// What the bodies known only within bounds may occupy in the band above
    /// any of the `on` floors and `through` portals, with their ids: the
    /// unmeasured ones the host bounds and the [`Prepared::doubtful`]. Only a
    /// proven walk avoids it: no lower bound rests on it.
    fn possible(
        &self,
        prepared: &Prepared,
        (on, through): (&[usize], &[usize]),
        (measured, bounded): (&[Obstacle<'_>], &[BoundedObstacle<'_>]),
        (step, height): (f64, f64),
    ) -> Result<(Plan, BTreeSet<ObjectId>), String> {
        let mut region = Plan::empty();
        let mut named = BTreeSet::new();
        let doubtful: Vec<&Obstacle<'_>> = measured
            .iter()
            .filter(|obstacle| prepared.doubtful.contains(obstacle.id))
            .collect();
        if bounded.is_empty() && doubtful.is_empty() {
            return Ok((region, named));
        }
        let floors = on
            .iter()
            .map(|index| &prepared.floors[*index])
            .map(|floor| (floor.bounds, floor.z0));
        let crossings = through.iter().map(|index| {
            let frame = &prepared.portals[*index].0;
            (around(frame), frame.z0)
        });
        for (bounds, z0) in floors.chain(crossings) {
            let (lo, hi) = (z0 + step, z0 + height);
            for blocker in bounded_obstructions(bounded, &bounds, lo, hi)? {
                named.insert(blocker.id.clone());
                region = join(&region, &blocker.plan)?;
            }
            for obstacle in &doubtful {
                let deviation = self
                    .geometry
                    .fidelity(obstacle.id)
                    .map_or(0.0, |fidelity| fidelity.deviation_metres());
                let (min, max) = obstacle.extent;
                if plan_gap(&bounds, &obstacle.extent) > deviation + ON_SURFACE
                    || max[2] + deviation <= lo + ON_SURFACE
                    || min[2] - deviation >= hi - ON_SURFACE
                {
                    continue;
                }
                let plan = crate::walkable::may_occupy(obstacle, deviation, lo, hi)?;
                if !plan.is_empty() {
                    named.insert(obstacle.id.clone());
                    region = join(&region, &plan)?;
                }
            }
        }
        Ok((region, named))
    }

    /// The floor holding a point: its plan inside the footprint, its height
    /// between the floor (less a step) and the surface's top.
    fn locate(prepared: &Prepared, point: &MetricPoint, step: f64) -> Result<usize, String> {
        let [x, y, z] = point.coordinates_metres();
        let holding: Vec<usize> = prepared
            .floors
            .iter()
            .enumerate()
            .filter(|(_, floor)| {
                z >= floor.z0 - step - ON_SURFACE
                    && z <= floor.top + ON_SURFACE
                    && contains(&floor.footprint, Point2::new(x, y))
            })
            .map(|(index, _)| index)
            .collect();
        match holding.as_slice() {
            [single] => Ok(*single),
            [] if prepared.gaps.is_empty() => Err(message!(
                "{subject} lies on no walkable surface",
                subject = point.subject()
            )),
            [] => Err(message!(
                "{subject} lies on no measured walkable surface, and some were not measured: {gaps}",
                subject = point.subject(),
                gaps = prepared.gaps.listed("; ")
            )),
            _ => Err(message!(
                "{subject} lies on more than one walkable surface",
                subject = point.subject()
            )),
        }
    }

    /// Where a point stands: on one surface, or else inside the thickness
    /// of one portal that opens onto a surface, no lower than a step below
    /// its sill.
    fn place(prepared: &Prepared, point: &MetricPoint, step: f64) -> Result<Place, String> {
        let on_surface = match Self::locate(prepared, point, step) {
            Ok(index) => return Ok(Place::Floor(index)),
            Err(reason) => reason,
        };
        let [x, y, z] = point.coordinates_metres();
        let at = Point2::new(x, y);
        let inside: Vec<usize> = prepared
            .portals
            .iter()
            .enumerate()
            .filter(|(_, (frame, sides, _))| {
                let relative = at - frame.centre;
                let (along, across) = (relative.dot(frame.along), relative.dot(frame.normal));
                sides.iter().any(Option::is_some)
                    && along >= frame.u0 - ON_SURFACE
                    && along <= frame.u1 + ON_SURFACE
                    && across.abs() <= frame.half + ON_SURFACE
                    && z >= frame.z0 - step - ON_SURFACE
                    && z <= frame.z1 + ON_SURFACE
            })
            .map(|(index, _)| index)
            .collect();
        match inside.as_slice() {
            [single] => Ok(Place::Portal(*single)),
            [] => Err(on_surface),
            _ => Err(message!(
                "{subject} lies in more than one portal",
                subject = point.subject()
            )),
        }
    }

    /// The floors a place starts a level from.
    fn seeds(prepared: &Prepared, place: Place, step: f64) -> BTreeSet<usize> {
        match place {
            Place::Floor(index) => BTreeSet::from([index]),
            Place::Portal(index) => {
                let (frame, sides, _) = &prepared.portals[index];
                sides
                    .iter()
                    .flatten()
                    .filter(|side| {
                        (frame.z0 - prepared.floors[side.floor].z0).abs() <= step + ON_SURFACE
                    })
                    .map(|side| side.floor)
                    .collect()
            }
        }
    }

    /// The level reachable from `seeds` through portals and shared
    /// boundaries within a step.
    fn level(prepared: &Prepared, seeds: BTreeSet<usize>, step: f64) -> Result<Level, String> {
        let floors = &prepared.floors;
        let within = |frame: &PortalFrame, floor: usize| {
            (frame.z0 - floors[floor].z0).abs() <= step + ON_SURFACE
        };
        let mut level = seeds.clone();
        let mut frontier: Vec<usize> = seeds.into_iter().collect();
        let mut crossings: Vec<usize> = Vec::new();
        while let Some(current) = frontier.pop() {
            let mut next = Vec::new();
            // A portal is walked through only when its sill is within a step
            // of both floors: a window opening is no door.
            for (index, (frame, sides, _)) in prepared.portals.iter().enumerate() {
                if let [Some(a), Some(b)] = sides
                    && (a.floor == current || b.floor == current)
                    && within(frame, a.floor)
                    && within(frame, b.floor)
                {
                    next.extend([a.floor, b.floor]);
                    if !crossings.contains(&index) {
                        crossings.push(index);
                    }
                }
            }
            for (a, b) in &prepared.touching {
                if (*a == current || *b == current)
                    && (floors[*a].z0 - floors[*b].z0).abs() <= step + ON_SURFACE
                {
                    next.extend([*a, *b]);
                }
            }
            for floor in next {
                if level.insert(floor) {
                    frontier.push(floor);
                }
            }
        }
        crossings.sort_unstable();
        for (a, b) in &prepared.touching {
            if level.contains(a)
                && level.contains(b)
                && (floors[*a].z0 - floors[*b].z0).abs() > step + ON_SURFACE
            {
                return Err(message!(
                    "{floors} and {floors_2} share a boundary with a step higher than the profile allows, and both are on the route's level",
                    floors = floors[*a].id,
                    floors_2 = floors[*b].id
                ));
            }
        }
        let ends: Vec<usize> = prepared
            .portals
            .iter()
            .enumerate()
            .filter(|(index, (frame, sides, _))| {
                !crossings.contains(index)
                    && sides
                        .iter()
                        .flatten()
                        .any(|side| level.contains(&side.floor) && within(frame, side.floor))
            })
            .map(|(index, _)| index)
            .collect();
        let mut incomplete: Vec<String> = prepared.gaps.clone();
        incomplete.extend(
            prepared
                .connectors
                .iter()
                .filter(|(_, extent)| {
                    level.iter().any(|index| {
                        let floor = &floors[*index];
                        floor.z0 >= extent.0[2] - REACH
                            && floor.z0 <= extent.1[2] + REACH
                            && plan_gap(&floor.bounds, extent) <= REACH + ON_SURFACE
                    })
                })
                .map(|(id, _)| message!("vertical connector {id} leaves the level", id)),
        );
        let text = level
            .iter()
            .map(|index| floors[*index].id.to_string())
            .collect::<Vec<_>>()
            .listed(",");
        Ok(Level {
            floors: level,
            crossings,
            ends,
            incomplete,
            text,
        })
    }

    /// The level's free region: its floors less what obstructs the band
    /// above each, joined by its crossings' corridors and, with `ends`, the
    /// corridors of portals opening from it onto nothing else of it. Kept
    /// for every request over the level ([`kept::FreeLevels`]).
    fn domain(
        self: &Arc<Self>,
        level: &Level,
        against: Against<'_>,
        profile: MobilityProfile,
        ends: bool,
    ) -> Result<Free, String> {
        let band = (profile.maximum_step_metres(), profile.height_metres());
        kept::free(self, level, against, band, ends)
    }

    /// Measures a level's free region ([`Self::domain`]). What a body known
    /// only within bounds may occupy is free here and taken where the
    /// routing [`Self::guards`] another: that region is this one less it, and
    /// the very same where nothing is.
    fn free(&self, prepared: &Prepared, key: &kept::FreeKey) -> Result<Free, String> {
        let (step, height) = key.band();
        let against = key.against();
        let (mut obstacles, bounded) = self.bounded_obstacles(prepared)?;
        obstacles.retain(|obstacle| Some(obstacle.id) != against.without);
        obstacles.extend(crate::walkable::obstacles(&self.geometry, against.avoided)?);
        if let Some(open) = &self.guards {
            let whole = kept::same(open, key)?;
            let places = (key.floors(), key.opened());
            let found = (&obstacles[..], &bounded[..]);
            let (possible, _) = self.possible(prepared, places, found, (step, height))?;
            return if possible.is_empty() {
                Ok(whole)
            } else {
                subtract(&whole, &possible).map(Arc::new)
            };
        }
        obstacles.retain(|obstacle| !prepared.doubtful.contains(obstacle.id));
        let obstacles = &obstacles;
        let on = |floor: usize| key.floors().contains(&floor);
        let floors = &prepared.floors;
        let mut domain = Plan::empty();
        for index in key.floors() {
            let floor = &floors[*index];
            let blocked =
                obstruction(obstacles, &floor.bounds, floor.z0 + step, floor.z0 + height)?;
            domain = join(&domain, &subtract(&floor.footprint, &blocked)?)?;
        }
        for index in key.opened() {
            let (frame, sides, _) = &prepared.portals[*index];
            // An end walks into its corridor only from its own level.
            let sides = sides.clone().map(|side| {
                side.filter(|side| {
                    on(side.floor) && (frame.z0 - floors[side.floor].z0).abs() <= step + ON_SURFACE
                })
            });
            let bounds = around(frame);
            let blocked = obstruction(obstacles, &bounds, frame.z0 + step, frame.z0 + height)?;
            domain = join(&domain, &corridor(frame, &sides, &blocked)?)?;
        }
        Ok(Arc::new(domain))
    }

    /// Portals too narrow for the body. Their mid-line is a barrier for the
    /// point path (no body crosses it). Where the corridor's own chord rules
    /// the body out, a band around the mid-line holds no body centre at all:
    /// a centre at distance `t` from the line covers a chord of
    /// `2 sqrt(r^2 - t^2)` on it, longer than the free interval while
    /// `t < sqrt(r^2 - (L/2)^2)`. Cutting half that band out of the free
    /// region leaves every body path inside what remains.
    fn narrow(prepared: &Prepared, level: &Level, domain: &Plan, radius: f64) -> Narrow {
        let body = 2.0 * radius;
        let mut narrow = Narrow {
            barriers: Vec::new(),
            cuts: Vec::new(),
            names: Vec::new(),
        };
        for index in &level.crossings {
            let (frame, _, clearance) = &prepared.portals[*index];
            let intervals = mid_line(frame, &[domain]);
            let longest = intervals
                .iter()
                .map(|(a, b, _, _)| b - a)
                .fold(0.0, f64::max);
            let chord = longest + 2.0 * MARGIN;
            let stated = match clearance {
                Clearance::Stated(stated) => *stated,
                _ => f64::INFINITY,
            };
            if chord >= body && states(stated, body) {
                continue;
            }
            narrow.names.push(frame.id.to_string());
            if chord >= body {
                // Only the stated clear width rules the body out, and it
                // speaks for the door's own extent alone.
                narrow
                    .barriers
                    .push(vec![frame.point(frame.u0, 0.0), frame.point(frame.u1, 0.0)]);
            } else {
                narrow.barriers.extend(mid_line_barriers(frame, &[domain]));
                let half_band = 0.5 * (radius * radius - (longest * 0.5).powi(2)).sqrt();
                if half_band > MARGIN {
                    narrow
                        .cuts
                        .extend(intervals.iter().filter_map(|(a, b, before, after)| {
                            let start = a - (before / 3.0).min(MARGIN);
                            let end = b + (after / 3.0).min(MARGIN);
                            polygon(vec![
                                frame.point(start, -half_band),
                                frame.point(end, -half_band),
                                frame.point(end, half_band),
                                frame.point(start, half_band),
                            ])
                        }));
                }
            }
        }
        narrow
    }

    /// What the objects `own` occupy in the band above any of the level's
    /// floors and crossings: a region enclosing them wherever the level's
    /// free region is measured.
    fn occupied(
        prepared: &Prepared,
        level: &Level,
        own: &[Obstacle<'_>],
        profile: MobilityProfile,
    ) -> Result<Plan, String> {
        let (step, height) = (profile.maximum_step_metres(), profile.height_metres());
        let bases = level
            .floors
            .iter()
            .map(|index| prepared.floors[*index].z0)
            .chain(
                level
                    .crossings
                    .iter()
                    .map(|index| prepared.portals[*index].0.z0),
            );
        let mut region = Plan::empty();
        for base in bases {
            for obstacle in own {
                let (min, max) = obstacle.extent;
                let area = ([min[0], min[1]], [max[0], max[1]]);
                region = join(
                    &region,
                    &obstruction(
                        std::slice::from_ref(obstacle),
                        &area,
                        base + step,
                        base + height,
                    )?,
                )?;
            }
        }
        Ok(region)
    }

    /// A proven walk up to `to` (#361): the body's sweep from `from` to a
    /// place it stands in `domain`, then a straight reach to `to` lying in
    /// `open` (free floor or the object's own footprint) clear of the
    /// narrow portals' cuts and barriers, so the walk is one the point path
    /// in `open` bounds from below. The path ends at `to`; the reach is its
    /// last segment's length. `None` when no standing place is proven.
    fn approached(
        walks: &Walks,
        domain: &Free,
        open: &Plan,
        narrow: &Narrow,
        (from, to): (Point2, Point2),
        radius: f64,
    ) -> Result<Option<(Vec<Point2>, f64)>, String> {
        let reachable = if narrow.cuts.is_empty() {
            open.clone()
        } else {
            subtract(open, &union(narrow.cuts.clone())?)?
        };
        let mut tried = 0;
        for stand in standing_points(domain, to, radius)?
            .into_iter()
            .take(APPROACH_CANDIDATES)
        {
            let reach = (to - stand).length();
            if reach > 0.0 {
                let (inside, _) = segment_cover(&reachable, stand, to);
                if inside < reach * (1.0 - APPROACH_ROUNDING)
                    || meets_barrier(&narrow.barriers, stand, to)
                {
                    continue;
                }
            }
            if tried == APPROACH_WITNESSES {
                break;
            }
            tried += 1;
            if let Some(mut path) = Self::walked(walks, domain, from, stand, radius)? {
                if reach > 0.0 {
                    path.push(to);
                }
                return Ok(Some((path, reach)));
            }
        }
        Ok(None)
    }

    /// [`witness`](crate::walkable::witness) in `domain`, eroded once for
    /// every walk of the body through it ([`kept::ErodedLevels`]).
    fn walked(
        walks: &Walks,
        domain: &Free,
        from: Point2,
        to: Point2,
        radius: f64,
    ) -> Result<Option<Vec<Point2>>, String> {
        walks.walk(domain)?;
        witness_through(domain, (from, to), radius, || kept::eroded(domain, radius))
    }

    /// Refuses a route that crosses a door whose leaf and lining may not
    /// admit the body.
    fn admitted(prepared: &Prepared, path: &[Point2], body: f64) -> Result<(), String> {
        for pair in path.windows(2) {
            for (frame, _, clearance) in &prepared.portals {
                if crosses_mid_line(frame, pair[0], pair[1]) && !clearance.admits(body) {
                    return Err(message!(
                        "the route crosses {frame} whose clear width ({label}) does not admit the body",
                        frame = frame.id,
                        label = clearance.label()
                    ));
                }
            }
        }
        Ok(())
    }

    #[allow(clippy::too_many_lines)]
    fn measure(
        self: &Arc<Self>,
        request: &MetricRouteRequest,
        walks: &Walks,
    ) -> Result<MetricRouteOutcome, String> {
        let approach = request.approaches_destination();
        if let Some(routing) = request.connectors() {
            if approach {
                return Err(
                    "a walk up to an object stays on the origin's level and climbs no connector"
                        .into(),
                );
            }
            return self.route_across(request, routing, walks);
        }
        let profile = request.profile();
        let radius = profile.radius_metres();
        let step = profile.maximum_step_metres();
        let height = profile.height_metres();
        if height <= step {
            return Err("the clear height does not exceed the maximum step".into());
        }
        let prepared = &self.prepared();
        // A walk up to an object (#361) leaves the object's own body out of
        // the region its lower bound and separation are measured in: the
        // reach from where the body stands may cross it.
        let target = approach.then(|| request.destination().subject());
        let (measured, bounded) = self.bounded_obstacles(prepared)?;
        let (obstacles, own): (Vec<Obstacle<'_>>, Vec<Obstacle<'_>>) = measured
            .into_iter()
            .partition(|obstacle| Some(obstacle.id) != target);
        let counted = obstacles.len() + own.len();

        let origin = Self::locate(prepared, request.origin(), step)?;
        let destination = Self::locate(prepared, request.destination(), step)?;
        let level = Self::level(prepared, BTreeSet::from([origin]), step)?;
        let complete = level.complete();
        let level_text = &level.text;
        let blocked = |reason: &str| -> Result<MetricRouteOutcome, String> {
            let completeness = self.completeness(&locator!(
                "axiolid:metric-route:blocked:{reason}:level=[{level_text}]:\
                 surfaces={surfaces}:portals={portals}:obstacles={counted}:\
                 connectors={connectors}:radius={radius:.6}:step={step:.6}:height={height:.6}",
                reason,
                level_text,
                surfaces = self.surfaces.len(),
                portals = self.portals.len(),
                counted,
                connectors = self.connectors.len(),
                radius,
                step,
                height
            ))?;
            Ok(MetricRouteOutcome::Blocked(
                BlockedMetricRouteEvidence::new(request.clone(), completeness),
            ))
        };
        if !level.floors.contains(&destination) {
            if complete {
                return blocked("destination-off-level");
            }
            return Err(message!(
                "the destination is off the origin's level and the level is not closed: {incomplete}",
                incomplete = level.incomplete.listed("; ")
            ));
        }

        // `open` is the free region with the object walked up to left out
        // of the obstacles; `domain`, where the body walks, is it less what
        // that object occupies in any band of the level. Without an
        // approach both are the free region.
        let against = Against {
            without: target,
            ..Against::default()
        };
        let open = self.domain(&level, against, profile, false)?;
        let occupied = Self::occupied(prepared, &level, &own, profile)?;
        let domain = if occupied.is_empty() {
            open.clone()
        } else {
            Arc::new(subtract(&open, &occupied)?)
        };
        let narrow = Self::narrow(prepared, &level, &domain, radius);
        // A bounded obstacle (#430) is avoided by the walk alone: `open`,
        // `narrow` and so the lower bound and the separation stay as the
        // measured obstacles leave them.
        let on: Vec<usize> = level.floors.iter().copied().collect();
        let (possible, named) = self.possible(
            prepared,
            (&on, &level.crossings),
            (&obstacles, &bounded),
            (step, height),
        )?;
        let walk = if possible.is_empty() {
            domain.clone()
        } else {
            Arc::new(subtract(&domain, &possible)?)
        };

        let [ox, oy, _] = request.origin().coordinates_metres();
        let [dx, dy, _] = request.destination().coordinates_metres();
        let (from, to) = (Point2::new(ox, oy), Point2::new(dx, dy));
        if complete && separated(&open, narrow.cuts.clone(), from, to)? {
            return blocked(&locator!(
                "separated:narrow-portals=[{names}]",
                names = narrow.names.listed(",")
            ));
        }
        let straight = (to - from).length();
        let mut lower = straight;
        let mut point_bound = false;
        if complete {
            match axiolid_route::shortest_path_within(
                open.polygons(),
                &narrow.barriers,
                from,
                to,
                ROUTE_BUDGET,
            ) {
                Ok(Ok(route)) => {
                    lower = lower.max(route.length * (1.0 - LENGTH_ROUNDING));
                    point_bound = true;
                }
                Ok(Err(Unreachable::StartOutside | Unreachable::GoalOutside)) => {
                    return Err("an end point is not in free walkable space".into());
                }
                Err(axiolid_route::RouteError::TooManyVertices { lower_bound, .. }) => {
                    lower = lower.max(lower_bound);
                }
                Ok(Err(_)) | Err(_) => {}
            }
        }

        // An object out of the walking band is walked onto as any point is;
        // only one standing in its own way is walked up to.
        let (path, reach) = if occupied.is_empty() {
            (Self::walked(walks, &walk, from, to, radius)?, None)
        } else {
            match Self::approached(walks, &walk, &open, &narrow, (from, to), radius)? {
                Some((path, reach)) => (Some(path), Some(reach)),
                None => (None, None),
            }
        };
        let Some(path) = path else {
            let open = if complete {
                String::new()
            } else {
                message!(
                    "; the level is not closed: {incomplete}",
                    incomplete = level.incomplete.listed("; ")
                )
            };
            let bounds = if named.is_empty() {
                String::new()
            } else {
                message!(
                    "; {named} could not be measured and may obstruct within its bound",
                    named = named
                        .iter()
                        .map(ToString::to_string)
                        .collect::<Vec<_>>()
                        .listed(", ")
                )
            };
            return Err(message!(
                "no route wide enough for the body could be proven, and a blocking gap cannot be proven without one-sided erosion; shortest distance is at least {lower:.6}{open}{bounds}",
                lower,
                open,
                bounds
            ));
        };
        Self::admitted(prepared, &path, 2.0 * radius)?;

        let upper = rounded_up(length(&path));
        let distance =
            LengthInterval::try_new(lower.min(upper), upper).map_err(|e| e.to_string())?;
        let waypoints = Self::waypoints(
            request.origin(),
            &path,
            request.destination(),
            &level,
            prepared,
        )?;
        let traversed = Self::traversed(request, &path, &level, prepared);
        let route = MetricRouteEvidence::try_new(
            distance,
            waypoints,
            traversed,
            self.exact(
                request.origin().subject().source.clone(),
                concat(&[
                    &locator!(
                        "axiolid:metric-route:reachable:level=[{level_text}]:radius={radius:.6}:\
                         step={step:.6}:height={height:.6}:sweep=proven:lower={value}:upper={upper:.6}",
                        level_text,
                        radius,
                        step,
                        height,
                        value = if point_bound {
                            format!("point-path={lower:.6}")
                        } else {
                            format!("straight-line={lower:.6}")
                        },
                        upper
                    ),
                    &reach.map_or_else(String::new, |reach| format!(":approach-reach={reach:.6}")),
                    &crate::free_space::within_bounds(&named.into_iter().collect::<Vec<_>>()),
                ]),
            ),
        )
        .map_err(|e| e.to_string())?;
        Ok(MetricRouteOutcome::Reachable(route))
    }

    /// Sorts many targets: placed on the level, proven off a closed level
    /// (dropped), or bounded only by a straight line, as one whose bound is
    /// not proven to stay where it was placed is ([`within`]).
    fn targets(
        prepared: &Prepared,
        level: &Level,
        (domain, narrow): (&Plan, &Narrow),
        targets: &[MetricPoint],
        (step, radius): (f64, f64),
    ) -> Result<Targets, String> {
        let mut sorted = Targets {
            placed: Vec::new(),
            straight: Vec::new(),
        };
        for (index, target) in targets.iter().enumerate() {
            match Self::place(prepared, target, step) {
                Ok(place) if level.holds(place) => {
                    match within::unsteady(target, domain, narrow, radius)? {
                        None => sorted.placed.push(index),
                        Some(reason) => sorted.straight.push((index, reason)),
                    }
                }
                Ok(place) if level.complete() => {
                    if let Some(reason) = within::unplaced(prepared, target, place)? {
                        sorted.straight.push((index, reason));
                    }
                }
                Ok(_) => sorted.straight.push((
                    index,
                    message!(
                        "{subject} is off the level, which is not closed",
                        subject = target.subject()
                    ),
                )),
                Err(reason) => sorted.straight.push((index, reason)),
            }
        }
        Ok(sorted)
    }

    /// A distance map from the placed targets over the domain, kept for
    /// every query with the same ones ([`maps::WalkingMaps`]).
    fn map(
        domain: &Free,
        barriers: &[Vec<Point2>],
        targets: &[MetricPoint],
        placed: &[usize],
    ) -> Result<Arc<axiolid_route::DistanceMap>, String> {
        let seeds: Vec<(Point2, f64)> = placed
            .iter()
            .map(|index| (plan(&targets[*index]), 0.0))
            .collect();
        maps::map(domain, barriers, &seeds).map_err(|error| Self::unmapped(error, targets, placed))
    }

    /// Why no map was built from the placed targets.
    fn unmapped(error: MapError, targets: &[MetricPoint], placed: &[usize]) -> String {
        match error {
            MapError::TargetOutside { index } => message!(
                "{subject} is not in free walkable space",
                subject = targets[placed[index]].subject()
            ),
            other => message!(
                "the distance map could not be built: {other}",
                other = format!("{:?}", other)
            ),
        }
    }

    /// The map the nearest of the placed targets is read from: where they
    /// and the origin stand on floors of their own, a few maps every such
    /// origin shares ([`Shared`]), else one of them all.
    fn nearest_map(
        prepared: &Prepared,
        level: &Level,
        (domain, narrow): (&Free, &Narrow),
        start: Place,
        (targets, placed): (&[MetricPoint], &[usize]),
        step: f64,
    ) -> Result<weighted::Map, String> {
        // A floor's number on the level.
        let number = |floor: usize| level.floors.iter().position(|on| *on == floor);
        if let Place::Floor(origin) = start
            && let Some(origin) = number(origin)
        {
            let on_floors: Option<Vec<(Point2, usize)>> = placed
                .iter()
                .map(
                    |index| match Self::place(prepared, &targets[*index], step) {
                        Ok(Place::Floor(floor)) => Some((plan(&targets[*index]), number(floor)?)),
                        _ => None,
                    },
                )
                .collect();
            if let Some(on_floors) = on_floors
                && let Some(shared) = Shared::try_new(
                    domain,
                    &narrow.barriers,
                    &on_floors,
                    (origin, level.floors.len()),
                )
                .map_err(|error| Self::unmapped(error, targets, placed))?
            {
                return Ok(weighted::Map::Shared(shared));
            }
        }
        Self::map(domain, &narrow.barriers, targets, placed).map(weighted::Map::Plain)
    }

    #[allow(clippy::too_many_lines)]
    fn nearest(
        self: &Arc<Self>,
        request: &NearestTargetRequest,
        walks: &Walks,
    ) -> Result<NearestTargetOutcome, String> {
        let profile = request.profile();
        let (radius, step, height) = (
            profile.radius_metres(),
            profile.maximum_step_metres(),
            profile.height_metres(),
        );
        if radius > 0.0 && !request.costs().is_empty() {
            return Err(
                "weighted travel is measured for a point only: a body's walk is proven by \
                 its sweep, which the weighted map does not propose"
                    .into(),
            );
        }
        if let Some(routing) = request.connectors() {
            return self.nearest_across(request, routing, walks);
        }
        if height <= step {
            return Err("the clear height does not exceed the maximum step".into());
        }
        let prepared = &self.prepared();
        let mut obstacles = self.obstacles(prepared)?;
        // An avoided object obstructs like any other body, even a surface
        // or portal.
        obstacles.extend(crate::walkable::obstacles(
            &self.geometry,
            request.avoided(),
        )?);
        let start = Self::place(prepared, request.origin(), step)?;
        let level = Self::level(prepared, Self::seeds(prepared, start, step), step)?;
        let avoiding = Against {
            avoided: request.avoided(),
            ..Against::default()
        };
        let domain = self.domain(&level, avoiding, profile, true)?;
        let narrow = Self::narrow(prepared, &level, &domain, radius);
        let targets = request.targets();
        let sorted = Self::targets(
            prepared,
            &level,
            (&domain, &narrow),
            targets,
            (step, radius),
        )?;
        let from = plan(request.origin());
        let straight = sorted
            .straight
            .iter()
            .map(|(index, _)| (plan(&targets[*index]) - from).length())
            .fold(f64::INFINITY, f64::min);
        let why = || {
            let mut reasons: Vec<String> = sorted
                .straight
                .iter()
                .map(|(_, reason)| reason.clone())
                .collect();
            reasons.extend(level.incomplete.iter().cloned());
            reasons.listed("; ")
        };
        let avoided = request
            .avoided()
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .listed(",");
        let unreachable = |reason: &str| -> Result<NearestTargetOutcome, String> {
            let completeness = self.completeness(&locator!(
                "axiolid:metric-route:nearest:unreachable:{reason}:level=[{text}]:\
                 targets={targets}:avoided=[{avoided}]:surfaces={surfaces}:portals={portals}:\
                 obstacles={obstacles}:connectors={connectors}:radius={radius:.6}:\
                 step={step:.6}:height={height:.6}",
                reason,
                text = level.text,
                targets = targets.len(),
                avoided,
                surfaces = self.surfaces.len(),
                portals = self.portals.len(),
                obstacles = obstacles.len(),
                connectors = self.connectors.len(),
                radius,
                step,
                height
            ))?;
            Ok(NearestTargetOutcome::Unreachable(
                UnreachableTargetsEvidence::new(request.clone(), completeness),
            ))
        };
        if sorted.placed.is_empty() {
            if sorted.straight.is_empty() {
                return unreachable("targets-off-level");
            }
            return Err(message!(
                "no target is placed on the origin's level; the nearest is at least {straight:.6} away in a straight line: {why}",
                straight,
                why = why()
            ));
        }
        let costed = self.costed(prepared, request.costs())?;
        let regions = Self::cost_regions(&costed, &level, &domain)?;
        let points: Vec<Point2> = sorted
            .placed
            .iter()
            .map(|index| plan(&targets[*index]))
            .collect();
        let map = if regions.is_empty() {
            Self::nearest_map(
                prepared,
                &level,
                (&domain, &narrow),
                start,
                (targets, &sorted.placed),
                step,
            )?
        } else {
            Self::weighed_map(&domain, &narrow.barriers, &points, &regions, 0.0)?
        };
        walks.graphs(&map)?;
        let reach = match map.nearest(from) {
            Ok(Ok(reach)) => reach,
            Ok(Err(Unreachable::StartOutside)) => {
                return Err(message!(
                    "{subject} is not in free walkable space",
                    subject = request.origin().subject()
                ));
            }
            Ok(Err(_)) => {
                let mut apart = level.complete() && sorted.straight.is_empty();
                for index in &sorted.placed {
                    if !apart {
                        break;
                    }
                    apart = separated(&domain, narrow.cuts.clone(), from, plan(&targets[*index]))?;
                }
                if apart {
                    return unreachable(&locator!(
                        "separated:narrow-portals=[{names}]",
                        names = narrow.names.listed(",")
                    ));
                }
                return Err(message!(
                    "no placed target is reachable for a point, and the targets cannot be proven cut off: {why}",
                    why = why()
                ));
            }
            Err(error) => return Err(error),
        };
        // The map misses shortcuts through what the level does not close
        // over (an unmeasured surface, a connector), so only a closed level
        // bounds from below by it; otherwise every target's straight line,
        // which no walk undercuts, weighted or not.
        let lower = if level.complete() {
            (reach.lower * (1.0 - LENGTH_ROUNDING)).min(straight)
        } else {
            targets
                .iter()
                .map(|target| (plan(target) - from).length())
                .fold(f64::INFINITY, f64::min)
                .min(reach.lower)
        };
        let (target, path) = if radius <= 0.0 {
            (sorted.placed[reach.target], reach.path.clone())
        } else {
            // Any proven route to any target bounds the nearest from above:
            // the map's nearest first, then the rest by straight line.
            let mut order: Vec<usize> = (0..sorted.placed.len()).collect();
            order.sort_by(|a, b| {
                let key = |k: &usize| {
                    (
                        *k != reach.target,
                        (plan(&targets[sorted.placed[*k]]) - from).length(),
                    )
                };
                let (ka, kb) = (key(a), key(b));
                ka.0.cmp(&kb.0).then(ka.1.total_cmp(&kb.1))
            });
            let mut found = None;
            for k in order {
                let index = sorted.placed[k];
                if let Some(path) =
                    Self::walked(walks, &domain, from, plan(&targets[index]), radius)?
                    && Self::admitted(prepared, &path, 2.0 * radius).is_ok()
                {
                    found = Some((index, path));
                    break;
                }
            }
            found.ok_or_else(|| {
                message!("no route wide enough for the body to any target could be proven; the nearest target is at least {lower:.6} away", lower)
            })?
        };
        // A point's walk is the map's own, weighted or not; a body's is the
        // proven sweep, only ever plain.
        let upper = if radius <= 0.0 {
            rounded_up(reach.upper)
        } else {
            rounded_up(length(&path))
        };
        let distance =
            LengthInterval::try_new(lower.min(upper), upper).map_err(|e| e.to_string())?;
        let waypoints =
            Self::waypoints(request.origin(), &path, &targets[target], &level, prepared)?;
        let weighed = map.spacing().map_or_else(String::new, |spacing| {
            locator!(
                ":costs=[{costs}]:spacing={spacing:.6}",
                costs = weighted::costs_text(request.costs()),
                spacing
            )
        });
        let evidence = self.exact(
            request.origin().subject().source.clone(),
            locator!(
                "axiolid:metric-route:nearest:level=[{text}]:targets={targets}:placed={placed}:\
                 avoided=[{avoided}]{weighed}:radius={radius:.6}:step={step:.6}:\
                 height={height:.6}:lower={lower_metres}:upper={upper:.6}:witness={proven}",
                text = level.text,
                targets = targets.len(),
                placed = sorted.placed.len(),
                avoided,
                weighed,
                radius,
                step,
                height,
                lower_metres = if level.complete() {
                    format!("point-path={:.6}", distance.lower_metres())
                } else {
                    format!("straight-line={:.6}", distance.lower_metres())
                },
                upper,
                proven = if radius <= 0.0 {
                    "point-path"
                } else {
                    "sweep=proven"
                }
            ),
        );
        Ok(NearestTargetOutcome::Reached(
            NearestTargetEvidence::try_new(target, distance, waypoints, evidence)
                .map_err(|e| e.to_string())?,
        ))
    }

    /// The part of a floor whose places are judged: all of it, or, beside a
    /// routing `guarded` against the bodies known only within bounds, what is
    /// free there. A place such a body may cover is no place to walk from.
    fn judged(
        floor: &Floor,
        (level, domain): (&Level, &Free),
        band: (f64, f64),
        guarded: Option<&Arc<Self>>,
    ) -> Result<Plan, String> {
        let Some(guarded) = guarded else {
            return Ok(floor.footprint.clone());
        };
        let free = kept::free(guarded, level, Against::default(), band, true)?;
        if Arc::ptr_eq(&free, domain) {
            Ok(floor.footprint.clone())
        } else {
            intersect(&floor.footprint, &free)
        }
    }

    #[allow(clippy::too_many_lines)]
    fn farthest(
        self: &Arc<Self>,
        request: &FarthestPointRequest,
        guarded: Option<&Arc<Self>>,
        walks: &Walks,
    ) -> Result<FarthestPointOutcome, String> {
        if let Some(routing) = request.connectors() {
            return self.farthest_across(request, routing, guarded, walks);
        }
        let profile = request.profile();
        let (radius, step, height) = (
            profile.radius_metres(),
            profile.maximum_step_metres(),
            profile.height_metres(),
        );
        if radius > 0.0 {
            return Err(
                "the farthest point is measured for a point only: where a body of a radius \
                 can stand needs one-sided erosion"
                    .into(),
            );
        }
        if height <= step {
            return Err("the clear height does not exceed the maximum step".into());
        }
        let prepared = &self.prepared();
        let obstacles = self.obstacles(prepared)?;
        let region_id = request.region();
        let region = prepared
            .floors
            .iter()
            .position(|floor| &floor.id == region_id)
            .ok_or_else(|| {
                if self.surfaces.contains(region_id) {
                    message!(
                        "{region_id} was not measured as a walkable surface: {gaps}",
                        region_id,
                        gaps = prepared.gaps.listed("; ")
                    )
                } else {
                    message!("{region_id} is not a declared walkable surface", region_id)
                }
            })?;
        let floor = &prepared.floors[region];
        let level = Self::level(prepared, BTreeSet::from([region]), step)?;
        let domain = self.domain(&level, Against::default(), profile, true)?;
        let targets = request.targets();
        let sorted = Self::targets(
            prepared,
            &level,
            (&domain, &Narrow::default()),
            targets,
            (step, radius),
        )?;
        let closed = level.complete() && sorted.straight.is_empty();
        let why = || {
            let mut reasons: Vec<String> = sorted
                .straight
                .iter()
                .map(|(_, reason)| reason.clone())
                .collect();
            reasons.extend(level.incomplete.iter().cloned());
            reasons.listed("; ")
        };
        let at = |point: Point2| {
            MetricPoint::try_new(region_id.clone(), [point.x, point.y, floor.z0])
                .map_err(|e| e.to_string())
        };
        let unreachable = |point: Point2, reason: &str| -> Result<FarthestPointOutcome, String> {
            let completeness = self.completeness(&locator!(
                "axiolid:metric-route:farthest:unreachable:{reason}:region={region_id}:\
                 level=[{text}]:targets={targets}:surfaces={surfaces}:portals={portals}:\
                 obstacles={obstacles}:connectors={connectors}:step={step:.6}:\
                 height={height:.6}:witness=({shown:.6},{shown_2:.6})",
                reason,
                region_id,
                text = level.text,
                targets = targets.len(),
                surfaces = self.surfaces.len(),
                portals = self.portals.len(),
                obstacles = obstacles.len(),
                connectors = self.connectors.len(),
                step,
                height,
                shown = self.shown(&region_id.source, point)[0],
                shown_2 = self.shown(&region_id.source, point)[1]
            ))?;
            Ok(FarthestPointOutcome::Unreachable(
                UnreachableRegionEvidence::new(request.clone(), at(point)?, completeness),
            ))
        };
        let footprint = Self::judged(floor, (&level, &domain), (step, height), guarded)?;
        let free = intersect(&footprint, &domain)?;
        if sorted.placed.is_empty() {
            if closed {
                let point = inner_point(&free)
                    .ok_or_else(|| message!("{region_id} has no free walkable area", region_id))?;
                return unreachable(point, "targets-off-level");
            }
            return Err(message!(
                "no target is placed on {region_id}'s level: {why}",
                region_id,
                why = why()
            ));
        }
        let tolerance = request.tolerance_metres();
        let costed = self.costed(prepared, request.costs())?;
        let regions = Self::cost_regions(&costed, &level, &domain)?;
        let map = if regions.is_empty() {
            weighted::Map::Plain(Self::map(&domain, &[], targets, &sorted.placed)?)
        } else {
            let points: Vec<Point2> = sorted
                .placed
                .iter()
                .map(|index| plan(&targets[*index]))
                .collect();
            // The weighted bracket is first order in the spacing, about
            // twice it wide.
            Self::weighed_map(&domain, &[], &points, &regions, tolerance / 2.0)?
        };
        let seeded: Vec<(Point2, f64)> = sorted
            .placed
            .iter()
            .map(|index| (plan(&targets[*index]), 0.0))
            .collect();
        let mut best: Option<(f64, f64, Point2)> = None;
        let mut upper = 0.0_f64;
        let mut cells = 0;
        for piece in footprint.polygons() {
            match sliver::farthest(&map, (&domain, &[], &seeded), piece, tolerance) {
                Ok(found) => {
                    cells += found.cells;
                    upper = upper.max(found.upper);
                    let Some(witness) = found.witness else {
                        return Err(message!(
                            "the farthest point of {region_id} was bounded without sampling any point of it",
                            region_id
                        ));
                    };
                    if best.is_none_or(|(lower, _, _)| found.lower > lower) {
                        best = Some((found.lower, found.upper, witness));
                    }
                }
                Err(FarthestError::Empty) => {}
                Err(FarthestError::Unreachable { triangle }) => {
                    if !closed {
                        return Err(message!(
                            "part of {region_id} reaches no placed target, and the level is not closed: {why}",
                            region_id,
                            why = why()
                        ));
                    }
                    let cell = polygon(triangle.to_vec())
                        .ok_or_else(|| "an unreachable cell is degenerate".to_owned())?;
                    let part = intersect(&Plan::piece(cell), &Plan::piece(piece.clone()))?;
                    let point = inner_point(&part).ok_or_else(|| {
                        message!("part of {region_id} reaches no target, but no point of it could be placed inside the region", region_id)
                    })?;
                    return unreachable(point, "cut-off");
                }
                Err(error) => {
                    return Err(message!(
                        "the farthest point of {region_id} could not be bracketed: {error}",
                        region_id,
                        error = axioval_ir::wording::debugged(&error)
                    ));
                }
            }
        }
        let Some((bracket, _, witness)) = best else {
            return Err(message!("{region_id} has no free walkable area", region_id));
        };
        let (witness, moved) = sliver::inward([&footprint, &domain], witness);
        let bracket = (bracket - moved).max(0.0);
        // Missing free space only lengthens map routes, so the upper bound
        // stands; the lower bound needs every shortcut and target known.
        let lower = if closed {
            bracket
        } else {
            targets
                .iter()
                .map(|target| (plan(target) - witness).length())
                .fold(f64::INFINITY, f64::min)
                .min(upper)
        };
        let distance =
            LengthInterval::try_new(lower.min(upper), upper).map_err(|e| e.to_string())?;
        let converged = upper - distance.lower_metres() <= tolerance;
        let evidence = self.exact(
            region_id.source.clone(),
            locator!(
                "axiolid:metric-route:farthest:region={region_id}:level=[{text}]:\
                 targets={targets}:placed={placed}{spacing}:step={step:.6}:height={height:.6}:\
                 tolerance={tolerance:.6}:cells={cells}:lower={value}:upper={upper:.6}:\
                 witness=({shown:.6},{shown_2:.6})",
                region_id,
                text = level.text,
                targets = targets.len(),
                placed = sorted.placed.len(),
                spacing = map.spacing().map_or_else(String::new, |spacing| locator!(
                    ":costs=[{costs}]:spacing={spacing:.6}",
                    costs = weighted::costs_text(request.costs()),
                    spacing
                )),
                step,
                height,
                tolerance,
                cells,
                value = if closed {
                    format!("bracket={lower:.6}")
                } else {
                    format!("straight-line={lower:.6}")
                },
                upper,
                shown = self.shown(&region_id.source, witness)[0],
                shown_2 = self.shown(&region_id.source, witness)[1]
            ),
        );
        Ok(FarthestPointOutcome::Bounded(
            FarthestPointEvidence::try_new(distance, at(witness)?, converged, evidence)
                .map_err(|e| e.to_string())?,
        ))
    }

    /// How much of a polyline lies over each requested object's footprint.
    fn trace(self: &Arc<Self>, request: &PathTraceRequest) -> Result<PathTrace, String> {
        let points: Vec<Point2> = request.waypoints().iter().map(plan).collect();
        let prepared = &self.prepared();
        let lengths = request
            .objects()
            .iter()
            .map(|object| {
                let (footprint, sure) = self.footprint(prepared, object)?;
                let (inside, over) = points.windows(2).fold((0.0, 0.0), |(inside, over), pair| {
                    let (a, b) = segment_cover(&footprint, pair[0], pair[1]);
                    (inside + a, over + b)
                });
                let inside = if sure {
                    inside * (1.0 - LENGTH_ROUNDING)
                } else {
                    0.0
                };
                let over = if over > 0.0 { rounded_up(over) } else { 0.0 };
                LengthInterval::try_new(inside.min(over), over).map_err(|e| e.to_string())
            })
            .collect();
        let evidence = self.exact(
            self.source.clone(),
            locator!(
                "axiolid:metric-route:trace:waypoints={points}:length={length:.6}:\
                 objects=[{objects}]",
                points = points.len(),
                length = length(&points),
                objects = request
                    .objects()
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .listed(",")
            ),
        );
        PathTrace::try_new(lengths, evidence).map_err(|e| e.to_string())
    }

    /// An object's plan footprint, and whether it is exact: a declared
    /// surface's measured floor, a body's projection, or, for a
    /// tessellation, the plan box enclosing its true body (only an upper
    /// bound). A bodiless object covers nothing.
    fn footprint(&self, prepared: &Prepared, object: &ObjectId) -> Result<(Plan, bool), String> {
        if let Some(floor) = prepared.floors.iter().find(|floor| &floor.id == object) {
            return Ok((floor.footprint.clone(), true));
        }
        if self.geometry.mesh(object).is_none() && self.geometry.has_no_body(object) {
            return Ok((Plan::empty(), true));
        }
        let mesh = body(&self.geometry, object, "traced object")?;
        if self.geometry.is_tessellated(object) {
            let ([x0, y0, _], [x1, y1, _]) =
                self.geometry.enclosing_extent(object).ok_or_else(|| {
                    message!(
                        "{object} has an empty mesh or an invalid chord deviation",
                        object
                    )
                })?;
            // Grown by the margin, so even a flat body has an area.
            let (x0, y0, x1, y1) = (x0 - MARGIN, y0 - MARGIN, x1 + MARGIN, y1 + MARGIN);
            let corners = vec![
                Point2::new(x0, y0),
                Point2::new(x1, y0),
                Point2::new(x1, y1),
                Point2::new(x0, y1),
            ];
            let footprint = polygon(corners).map_or_else(Plan::empty, Plan::piece);
            return Ok((footprint, false));
        }
        Ok((union(projected_polygons(&triangles(mesh)))?, true))
    }

    /// The route's waypoints between two given end points, each inner one
    /// grounded on the surface of the level holding it.
    fn waypoints(
        start: &MetricPoint,
        path: &[Point2],
        end: &MetricPoint,
        level: &Level,
        prepared: &Prepared,
    ) -> Result<Vec<MetricPoint>, String> {
        let mut waypoints = vec![start.clone()];
        for point in path.iter().skip(1).take(path.len().saturating_sub(2)) {
            let floor = holder(prepared, level, *point)
                .unwrap_or(&prepared.floors[*level.floors.first().unwrap_or(&0)]);
            waypoints.push(
                MetricPoint::try_new(floor.id.clone(), [point.x, point.y, floor.z0])
                    .map_err(|e| e.to_string())?,
            );
        }
        waypoints.push(end.clone());
        Ok(waypoints)
    }

    /// The objects a route traverses, in order.
    fn traversed(
        request: &MetricRouteRequest,
        path: &[Point2],
        level: &Level,
        prepared: &Prepared,
    ) -> Vec<ObjectId> {
        let mut traversed: Vec<ObjectId> = Vec::new();
        let mut push = |id: &ObjectId| {
            if traversed.last() != Some(id) {
                traversed.push(id.clone());
            }
        };
        for pair in path.windows(2) {
            if let Some(floor) = holder(prepared, level, pair[0]) {
                push(&floor.id);
            }
            for (frame, _, _) in &prepared.portals {
                if crosses_mid_line(frame, pair[0], pair[1]) {
                    push(&frame.id);
                }
            }
            if let Some(floor) = holder(prepared, level, pair[1]) {
                push(&floor.id);
            }
        }
        if traversed.is_empty() {
            traversed.push(request.origin().subject().clone());
        }
        traversed
    }
}

/// The greatest distance within `region` from a place of it to the nearest of
/// `seeds`, each starting at its weight: bounds, and the place the lower one is
/// found at.
pub(crate) fn farthest_from_points(
    region: &Plan,
    seeds: &[(Point2, f64)],
    tolerance: f64,
) -> Result<((f64, f64), Point2), String> {
    let refused = |error: String| {
        message!(
            "the ways through its free plan could not be measured: {error}",
            error
        )
    };
    // A place on the region's edge may be a rounding off it: moved in, or left
    // out where others beside it hold.
    let mut off = 0.0_f64;
    let seeds: Vec<(Point2, f64)> = seeds
        .iter()
        .filter_map(|&(seed, weight)| {
            let (seed, moved) = sliver::inward([region, region], seed);
            off = off.max(moved);
            contains(region, seed).then_some((seed, weight))
        })
        .collect();
    let seeds = &seeds[..];
    let map =
        axiolid_route::distance_map_within_weighted(region.polygons(), &[], seeds, ROUTE_BUDGET)
            .map_err(|error| refused(axioval_ir::wording::debugged(&error)))?;
    let map = weighted::Map::Plain(Arc::new(map));
    let (mut best, mut upper): (Option<(f64, Point2)>, f64) = (None, 0.0);
    for piece in region.polygons() {
        let found =
            sliver::farthest(&map, (region, &[], seeds), piece, tolerance).map_err(|error| {
                match error {
                    FarthestError::Unreachable { .. } => {
                        message!("part of its plan is cut off by what stands in the way")
                    }
                    other => refused(axioval_ir::wording::debugged(&other)),
                }
            })?;
        upper = upper.max(found.upper);
        if let Some(witness) = found.witness
            && best.is_none_or(|(least, _)| found.lower > least)
        {
            best = Some((found.lower, witness));
        }
    }
    let (lower, at) = best.ok_or_else(|| message!("it has no free plan"))?;
    Ok((((lower - off).max(0.0), upper + off), at))
}

/// The level's floor holding a plan point.
fn holder<'p>(prepared: &'p Prepared, level: &Level, point: Point2) -> Option<&'p Floor> {
    level
        .floors
        .iter()
        .map(|index| &prepared.floors[*index])
        .find(|floor| contains(&floor.footprint, point))
}

/// A point's plan position.
fn plan(point: &MetricPoint) -> Point2 {
    let [x, y, _] = point.coordinates_metres();
    Point2::new(x, y)
}

/// A polyline's summed length.
fn length(path: &[Point2]) -> f64 {
    path.windows(2)
        .map(|pair| (pair[1] - pair[0]).length())
        .sum()
}

/// A summed length raised past its rounding.
fn rounded_up(length: f64) -> f64 {
    length * (1.0 + LENGTH_ROUNDING) + f64::EPSILON
}

/// A point strictly inside a region: the centre of its largest convex
/// piece.
fn inner_point(region: &Plan) -> Option<Point2> {
    let pieces = trapezoids(region);
    let piece = pieces
        .iter()
        .max_by(|a, b| crate::planar::polygon_area(a).total_cmp(&crate::planar::polygon_area(b)))?;
    let points = &piece.outer.points;
    #[allow(clippy::cast_precision_loss)]
    let count = points.len() as f64;
    let sum = points.iter().fold(Point2::new(0.0, 0.0), |sum, p| {
        Point2::new(sum.x + p.x, sum.y + p.y)
    });
    Some(Point2::new(sum.x / count, sum.y / count))
}

crate::content::measured_content!(
    AxiolidMetricRoutingService,
    |service| service.routing.geometry,
    service.routing.geometry.state(
        "metric-routing",
        Some(&service.routing.source),
        Some(service.declared())
    )
);

impl MetricRoutingService for AxiolidMetricRoutingService {
    fn content(&self) -> Option<&dyn axioval_engine::MeasuredContent> {
        Some(self)
    }

    fn route(
        &self,
        request: &MetricRouteRequest,
    ) -> Result<MetricRouteOutcome, MetricRoutingError> {
        let walks = Walks::new(WALK_STEPS);
        walks.outcome(self.routing.measure_within(request, &walks))
    }

    fn nearest_target(
        &self,
        request: &NearestTargetRequest,
    ) -> Result<NearestTargetOutcome, MetricRoutingError> {
        let walks = Walks::new(WALK_STEPS);
        bounded::nearest(&self.routing, self.guarded(), request, &walks)
    }

    fn avoids_objects(&self) -> bool {
        true
    }

    fn weighs_travel(&self) -> bool {
        true
    }

    fn forced_walk(
        &self,
        request: &ForcedWalkRequest,
    ) -> Result<ForcedWalkOutcome, MetricRoutingError> {
        bounded::forced(&self.routing, self.guarded(), request)
            .map_err(MetricRoutingError::Unavailable)
    }

    fn climbs_connectors(&self) -> bool {
        true
    }

    fn approaches_objects(&self) -> bool {
        true
    }

    fn bounds_points(&self) -> bool {
        true
    }

    fn trace_path(&self, request: &PathTraceRequest) -> Result<PathTrace, MetricRoutingError> {
        self.routing
            .trace(request)
            .map_err(MetricRoutingError::Unavailable)
    }

    fn route_legs(&self, request: &RouteLegsRequest) -> Result<RouteLegs, MetricRoutingError> {
        let walks = Walks::new(WALK_STEPS);
        bounded::legs(&self.routing, self.guarded(), request, &walks)
    }

    fn farthest_point(
        &self,
        request: &FarthestPointRequest,
    ) -> Result<FarthestPointOutcome, MetricRoutingError> {
        let walks = Walks::new(WALK_STEPS);
        bounded::farthest(&self.routing, self.guarded(), request, &walks)
    }
}

/// The plan bounds of a portal's corridor.
fn around(frame: &PortalFrame) -> crate::walkable::Bounds2 {
    let reach = frame.half + REACH;
    [
        frame.point(frame.u0, -reach),
        frame.point(frame.u1, reach),
        frame.point(frame.u0, reach),
        frame.point(frame.u1, -reach),
    ]
    .iter()
    .fold(
        ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]),
        |(min, max), p| {
            (
                [min[0].min(p.x), min[1].min(p.y)],
                [max[0].max(p.x), max[1].max(p.y)],
            )
        },
    )
}

/// The declarations a routing state was prepared from, compared and hashed
/// by their address.
#[derive(Clone)]
pub(crate) struct Over(Arc<Routing>);

impl PartialEq for Over {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for Over {}

impl std::hash::Hash for Over {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        Arc::as_ptr(&self.0).hash(state);
    }
}

/// Everything what the declarations yield is prepared from (#439): the
/// geometry and declarations (by identity) and the precision class (#438);
/// exact, as every footprint and portal frame here.
#[derive(Clone, PartialEq, Eq, Hash)]
pub(crate) struct PreparedKey {
    routing: Over,
    precision: Precision,
}

/// The derivation kind of what a routing service's declarations yield:
/// its floors, portals and connectors, and what could not be measured.
pub(crate) struct PreparedRoutes;

impl DerivationKind for PreparedRoutes {
    const NAME: &'static str = "prepared routes";
    /// Bumped whenever the same declarations could prepare otherwise: the
    /// floors, the portal frames, their sides or the touching floors
    /// changing what they return.
    const VERSION: DerivationVersion = DerivationVersion::new(
        2,
        &[
            crate::derivations::AXIOLID_CORE,
            crate::derivations::AXIOLID_MESH,
            crate::derivations::AXIOLID_OVERLAY,
        ],
    );
    type Key = PreparedKey;
    type Value = Prepared;

    fn build(key: &PreparedKey, _: &Inputs<'_>) -> Result<Self::Value, DerivationError> {
        Ok(key.routing.0.prepare())
    }

    fn precision(key: &PreparedKey) -> Option<Precision> {
        Some(key.precision)
    }

    fn size_hint(value: &Prepared) -> Option<usize> {
        Some(
            value
                .floors
                .iter()
                .map(|floor| floor.footprint.bytes() + std::mem::size_of::<Floor>())
                .sum::<usize>()
                + value.portals.len()
                    * std::mem::size_of::<(PortalFrame, [Option<Side>; 2], Clearance)>()
                + value.extents.len() * std::mem::size_of::<(ObjectId, crate::geometry::Extent)>()
                + value.gaps.iter().map(String::len).sum::<usize>(),
        )
    }

    fn keep_bytes() -> Option<u64> {
        Some(crate::derivations::keep_bytes())
    }

    /// Prepared for the metric-routing service's requests alone.
    fn read_through() -> Option<Vec<TypeId>> {
        Some(vec![TypeId::of::<MetricRoutingServiceHandle>()])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axiolid_core::Point3;
    use axioval_engine::KeyCompleteness;

    fn source() -> SourceId {
        SourceId::new("cad", "m").unwrap()
    }

    fn id(local: &str) -> ObjectId {
        ObjectId::new(source(), local).unwrap()
    }

    /// A closed, outward-wound box.
    fn cuboid(min: [f64; 3], max: [f64; 3]) -> TriMesh {
        let [x0, y0, z0] = min;
        let [x1, y1, z1] = max;
        let positions = vec![
            Point3::new(x0, y0, z0),
            Point3::new(x1, y0, z0),
            Point3::new(x1, y1, z0),
            Point3::new(x0, y1, z0),
            Point3::new(x0, y0, z1),
            Point3::new(x1, y0, z1),
            Point3::new(x1, y1, z1),
            Point3::new(x0, y1, z1),
        ];
        let indices = vec![
            0, 2, 1, 0, 3, 2, 4, 5, 6, 4, 6, 7, 0, 1, 5, 0, 5, 4, 1, 2, 6, 1, 6, 5, 2, 3, 7, 2, 7,
            6, 3, 0, 4, 3, 4, 7,
        ];
        TriMesh::new(positions, indices)
    }

    /// Two rooms side by side, both declared walkable unless `one_room`.
    fn routing(one_room: bool) -> Arc<Routing> {
        let geometry = AxiolidGeometry::new()
            .with_mesh(id("a"), cuboid([0.0; 3], [4.0, 4.0, 3.0]))
            .with_mesh(id("b"), cuboid([4.0, 0.0, 0.0], [8.0, 4.0, 3.0]));
        let service = AxiolidMetricRoutingService::new(geometry, source()).with_surface(id("a"));
        let service = if one_room {
            service
        } else {
            service.with_surface(id("b"))
        };
        service.routing
    }

    fn prepared(value: &Prepared) -> String {
        format!(
            "{:?} {:?} {:?}",
            value
                .floors
                .iter()
                .map(|floor| (&floor.id.local_id, floor.z0, floor.footprint.area()))
                .collect::<Vec<_>>(),
            value.touching,
            value.gaps
        )
    }

    /// Every input what the declarations yield is prepared from is in its
    /// key (#439).
    #[test]
    fn changing_any_input_of_prepared_routes_changes_their_key() {
        let one = routing(false);
        let key = |routing: &Arc<Routing>| PreparedKey {
            routing: Over(Arc::clone(routing)),
            precision: Precision::Exact,
        };
        KeyCompleteness::<PreparedRoutes, _>::new(key(&one), prepared)
            .same("the same inputs", key(&one))
            .changes_value("the declarations", key(&routing(true)))
            .precision(
                "the precision class",
                PreparedKey {
                    precision: Precision::fast(1.0e-3),
                    ..key(&one)
                },
            )
            .check();
    }

    /// Four rooms in a row, 4 m by 4 m, open to one another, with a wall
    /// standing out into the third from either side, and their middles.
    fn row() -> (AxiolidMetricRoutingService, Vec<MetricPoint>) {
        let mut geometry = AxiolidGeometry::new()
            .with_mesh(id("north"), cuboid([9.0, 1.5, 0.0], [9.2, 4.0, 3.0]))
            .with_mesh(id("south"), cuboid([10.5, 0.0, 0.0], [10.7, 2.5, 3.0]));
        let mut middles = Vec::new();
        for room in 0..4_u32 {
            let x = 4.0 * f64::from(room);
            let name = id(&format!("room{room}"));
            geometry = geometry.with_mesh(name.clone(), cuboid([x, 0.0, 0.0], [x + 4.0, 4.0, 3.0]));
            middles.push(MetricPoint::try_new(name, [x + 2.0, 2.0, 0.0]).unwrap());
        }
        let service = (0..4).fold(
            AxiolidMetricRoutingService::new(geometry, source()),
            |service, room| service.with_surface(id(&format!("room{room}"))),
        );
        (service, middles)
    }

    fn body() -> MobilityProfile {
        MobilityProfile::try_new(0.3, 2.0, 0.05, 0.0).unwrap()
    }

    /// A query past its budget is refused with the budget named, and one
    /// within it answers as with any, whether what it reads was kept or not:
    /// kept regions and maps count as if built.
    #[test]
    fn a_walk_past_its_budget_is_refused_by_name_and_counts_alike_when_kept() {
        let (service, middles) = row();
        let nearest = NearestTargetRequest::try_new(
            middles[3].clone(),
            vec![middles[0].clone(), middles[1].clone()],
            body(),
        )
        .unwrap();
        let route = MetricRouteRequest::new(middles[0].clone(), middles[3].clone(), body());
        let steps = |budget: u64| {
            let (near, far) = (Walks::new(budget), Walks::new(budget));
            let answers = (
                near.outcome(service.routing.nearest(&nearest, &near)),
                far.outcome(service.routing.measure(&route, &far)),
            );
            (answers, near.taken.get(), far.taken.get())
        };
        let (answers, near, far) = steps(u64::MAX);
        assert!(matches!(answers.0, Ok(NearestTargetOutcome::Reached(_))));
        assert!(matches!(answers.1, Ok(MetricRouteOutcome::Reachable(_))));
        assert_eq!(answers.0, service.nearest_target(&nearest));
        assert_eq!(answers.1, service.route(&route));
        let store = DerivationStore::new();
        let _entered = store.enter();
        for _ in 0..2 {
            assert_eq!(steps(u64::MAX), (answers.clone(), near, far));
        }
        for budget in [near.min(far) - 1, 0] {
            let (refused, _, _) = steps(budget);
            assert_eq!(refused.0, Err(MetricRoutingError::OverBudget { budget }));
            assert_eq!(refused.1, Err(MetricRoutingError::OverBudget { budget }));
        }
        assert_eq!(
            MetricRoutingError::OverBudget { budget: 7 }.to_string(),
            "the walks were not all tried: they take more than the walking budget of 7 steps"
        );
    }

    /// Every query over a level measures and erodes it once, and answers as
    /// it does alone.
    #[test]
    fn queries_over_one_level_measure_and_erode_it_once() {
        let (service, middles) = row();
        let ask = || -> Vec<_> {
            (0..middles.len())
                .map(|from| {
                    let others = middles
                        .iter()
                        .enumerate()
                        .filter(|(to, _)| *to != from)
                        .map(|(_, at)| at.clone())
                        .collect();
                    let request =
                        NearestTargetRequest::try_new(middles[from].clone(), others, body())
                            .unwrap();
                    service.nearest_target(&request)
                })
                .collect()
        };
        let alone = ask();
        assert!(alone.iter().all(Result::is_ok), "{alone:?}");
        let store = DerivationStore::new();
        let _entered = store.enter();
        assert_eq!(ask(), alone);
        assert_eq!(ask(), alone);
        let builds = |name: &str| {
            store
                .statistics()
                .into_iter()
                .find(|kind| kind.kind == name)
                .map(|kind| kind.builds)
        };
        assert_eq!(builds(kept::FreeLevels::NAME), Some(1));
        assert!(builds(kept::ErodedLevels::NAME).is_none_or(|built| built == 1));
    }
}
