//! Walkable-region topology from Axiolid geometry.
//!
//! ADR 0004: this module measures which walkable surfaces a body of the
//! requested width can move between, and bounds the width of every passage;
//! whether a route is acceptable is a capability's decision.
//!
//! # The graph
//!
//! Every selected surface is one region, `surface:{id}`, standing for a
//! **hub**: one position in the surface where the body provably fits (the
//! first landing in front of one of its portals, else its centroid), or no
//! position when none is proven. Every selected entrance has two regions,
//! `portal:{id}:-` and `portal:{id}:+`, one per face, standing for the
//! landing in front of that face (or the portal's mid-line point when the
//! face opens onto no surface).
//!
//! - A **spoke** joins a surface to the portal face opening onto it. It is
//!   definite when the body's sweep from the hub to the landing is proven
//!   inside the surface's free region.
//! - A **crossing** joins a portal's two faces and names the portal. Its
//!   width is at most the longest free interval of the portal's mid-line
//!   (and at most a stated clear width); it is definite only when the sweep
//!   from landing to landing through the mid-line point is proven inside the
//!   corridor and both surfaces, and the portal's leaf and lining admit the
//!   body: a bodiless opening does, a door only when its clear width is
//!   stated.
//! - Surfaces or portal faces that touch in plan at overlapping heights are
//!   joined without a width bound; surface pairs are definite when a sweep
//!   between their hubs is proven.
//! - A selected vertical connector joins every pair of surfaces whose floor
//!   lies within 1 m of its height range and whose plan lies within 1 m of
//!   its plan; forbidding the kind removes them. A stair or ramp measured
//!   as for metric routing (`crate::connector`) bounds the passage between
//!   the surfaces its landings stand on by its width, and makes it definite
//!   when it admits the body, its headroom clears the band and the sweeps
//!   hub to landing and landing to hub are proven. A lift makes a passage
//!   definite between two surfaces when the body at the first hub stands
//!   inside its plan and a sweep from there to the second hub is proven.
//!   Every other connector passage bounds no width.
//!
//! Every definite passage ends at the position the next one starts from, so
//! a definite route concatenates proven sweeps. Every width bound is a chord
//! bound or none, so a route absent from the possible graph cannot exist.
//!
//! # Swings and pieces
//!
//! Swept door sectors (the request's) are obstacles on the floors they
//! stand on. A hub stands clear of every swing's circumscribed polygon; a
//! portal's landings, spokes and crossing are proven clear of every swing
//! but the portal's own, which the body walks through.
//!
//! A surface that touches no other surface and that no connector joins is
//! split into its **possible pieces**: its footprint eroded from outside by
//! half the width less `MARGIN` (0.1 mm), less the obstacles and the swings'
//! inscribed polygons grown from inside by as much. A centre of the body
//! clear of walls, obstacles and swings lies inside one piece with a disc
//! of `MARGIN` (0.1 mm) around it, and the body moves between pieces only by
//! leaving the surface: through a portal's half on that side or the
//! portal's own swing. So each face is joined to the pieces within half the
//! width (and `MARGIN` (0.1 mm)) of those, and to the hub's piece always, with no
//! width when out of reach; faces whose such zones meet are joined too. The
//! hub's piece is `surface:{id}`, every other `surface:{id}#{k}`.
//!
//! # Slabs
//!
//! A declared volume is walked in, any other surface walked on, at its top
//! (#530). A slab carries rooms and runs through under walls and doors, so
//! the surfaces joined to one are split together (`shared`), each region
//! `surface:{id}#{k}` naming one of the group's pieces, and the portals
//! standing on a slab are cut out of it: a body passes them only as portals.
//!
//! # Work
//!
//! The proofs of one snapshot's walks share a budget of `PROOF_STEPS`,
//! counted and never timed (`Proofs`): past it no walk is tried, so its
//! passage is possible at most and says why, while every width bound and
//! separation is measured as ever. A route proven by then stays proven, one
//! no body takes stays blocked, and only the others are left open.
//!
//! # Undecided surfaces
//!
//! A surface whose floor is not known exactly (`undecided`, #514) is one
//! region that only possible passages meet, so definite routes use exact
//! surfaces alone and a route absent from the possible graph would not exist
//! with the undecided surface walkable all over.

mod shared;
mod undecided;

use std::cell::{Cell, OnceCell};
use std::collections::{BTreeMap, BTreeSet};

use axiolid_core::{Point2, Tolerance};
use axiolid_mesh::TriMesh;
use axiolid_overlay::{OverlayError, Polygon, Region, Ring};
use axioval_engine::{
    FreeSpaceError, LengthInterval, StretchLimit, SweptDoor, VerifiedWalkablePassage,
    VerticalConnector, VerticalConnectorKind, WalkabilityError, WalkabilityRegion,
    WalkabilityRegionId, WalkabilityRequest, WalkabilityService, WalkabilitySnapshot, WalkableRise,
    WalkableStretch,
};
use axioval_ir::{Evidence, ObjectId, SourceId};

use crate::connector::Passable;
use crate::content::Declared;
use crate::free_space::swept_rings;
use crate::geometry::AxiolidGeometry;
use crate::planar::{self, Morphology, PlanarRefusal, overlay_refusal};
use crate::walkable::{
    Blocker, Bounds2, Clearance, EROSION_STEPS, Floor, MARGIN, ON_SURFACE, Obstacle, Plan,
    PortalFacts, PortalFrame, REACH, ROUTE_BUDGET, SWEEP_STEPS, Side, UNBOUNDED, band_limits,
    bounded_obstacles, bounded_obstructions, bounds_gap, centroid, closest, contains, corridor,
    entry, grown, inner_point, intersect, join, landing, mid_line_width, obstruction, obstructions,
    plan_gap, plan_rectangle, polygon, region_bounds, sides, subtract, sweep, sweep_inside,
    touching, trapezoids, union, within, witness, witness_erosion,
};
use crate::walking_surface::LANDING_REACH;

use undecided::{Surface, Undecided};

/// Walkable regions and passages from supplied geometry.
///
/// Surfaces, entrances, obstacles and vertical connectors are the request's
/// (the rule's selection). What a mesh cannot show is the host's to declare:
/// the void of a bodiless opening ([`Self::with_opening_void`]) and the clear
/// width a door's leaf and lining leave ([`Self::with_clear_width`]). A
/// request may state clear widths too
/// ([`WalkabilityRequest::with_stated_clear_widths`], read by the rule from
/// its source); where both state one, the narrower counts.
pub struct AxiolidWalkabilityService {
    geometry: AxiolidGeometry,
    source: SourceId,
    facts: Declared<PortalFacts>,
    volumes: Declared<BTreeSet<ObjectId>>,
}

impl AxiolidWalkabilityService {
    /// Creates a service over the supplied geometry.
    #[must_use]
    pub fn new(geometry: AxiolidGeometry, source: SourceId) -> Self {
        Self {
            geometry,
            source,
            facts: Declared::default(),
            volumes: Declared::default(),
        }
    }

    /// Declares an object a volume a body walks in (a space), never a solid
    /// it walks on.
    ///
    /// A mesh does not show which of the two it is, and it decides where its
    /// floor lies: a volume's is its underside, any other surface's its top
    /// (#530). Declare every room a request may select.
    #[must_use]
    pub fn with_volume(mut self, object: ObjectId) -> Self {
        self.volumes.insert(object);
        self
    }

    /// Declares the exact planar void of a bodiless opening. Its corridor is
    /// its clear passage, with no leaf or lining to narrow it.
    #[must_use]
    pub fn with_opening_void(mut self, opening: ObjectId, mesh: TriMesh) -> Self {
        *self.facts = std::mem::take(&mut *self.facts).with_void(opening, mesh, true);
        self
    }

    /// Declares an opening's void as a tessellation; such a portal refuses.
    #[must_use]
    pub fn with_tessellated_opening_void(mut self, opening: ObjectId, mesh: TriMesh) -> Self {
        *self.facts = std::mem::take(&mut *self.facts).with_void(opening, mesh, false);
        self
    }

    /// Declares an opening whose void could not be meshed; it refuses.
    #[must_use]
    pub fn with_unmeasured_opening_void(
        mut self,
        opening: ObjectId,
        reason: impl Into<String>,
    ) -> Self {
        *self.facts = std::mem::take(&mut *self.facts).with_unmeasured_void(opening, reason.into());
        self
    }

    /// States the clear width, in metres, a door's leaf and lining leave.
    ///
    /// A mesh does not show which part of a door is leaf or lining. Without
    /// this statement a door bounds widths from above only.
    #[must_use]
    pub fn with_clear_width(mut self, portal: ObjectId, metres: f64) -> Self {
        *self.facts = std::mem::take(&mut *self.facts).with_clear_width(portal, metres);
        self
    }

    /// Set-level evidence: the snapshot as a whole, cited under the source
    /// given to the constructor.
    fn evidence(&self, locator: String) -> Evidence {
        Evidence::exact(self.source.clone(), locator)
    }
}

/// What a request's connectors are measured against.
struct Scene<'s> {
    proofs: &'s Proofs,
    floors: &'s [Floor],
    grounds: &'s [Ground],
    hubs: &'s [Option<Point2>],
    obstacles: &'s [ObjectId],
    radius: f64,
    band: Option<LengthInterval>,
    undecided: &'s [Undecided],
    /// Every obstacle the request selects, surfaces included, sorted.
    selected: &'s [ObjectId],
}

/// A passage a connector is measured to give between two surfaces.
struct Climbed {
    pair: (usize, usize),
    lower: f64,
    upper: f64,
    /// Whether only the budget kept it from being tried.
    untried: bool,
    note: String,
}

/// A portal measured for one request.
struct Portal {
    frame: PortalFrame,
    /// The surface each face opens onto; none where the face is contested.
    sides: [Option<Side>; 2],
    /// Per face, whether an undecided surface may lie before the side found
    /// among the decided ones (#514): nothing is proven through it.
    contested: [bool; 2],
    /// The sides found among the decided surfaces, contested or not.
    nearest: [Option<Side>; 2],
    /// Per face, the undecided surfaces it may open onto.
    may_open: [Vec<usize>; 2],
    /// Less every obstacle, possible ones included: where sweeps are proven.
    corridor: Plan,
    /// Less the measured obstacles only: what bounds a crossing's width
    /// from above. The same as `corridor` without possible obstacles.
    open: Plan,
    clearance: Clearance,
}

fn region_id(value: String) -> Result<WalkabilityRegionId, WalkabilityError> {
    WalkabilityRegionId::new(value)
}

fn surface_region(id: &ObjectId) -> String {
    locator!("surface:{id}", id)
}

fn face_region(id: &ObjectId, slot: usize) -> String {
    locator!(
        "portal:{id}:{value}",
        id,
        value = if slot == 0 { "-" } else { "+" }
    )
}

fn unavailable(reason: impl Into<String>) -> WalkabilityError {
    WalkabilityError::Unavailable(reason.into())
}

fn width(lower: f64, upper: f64) -> Result<LengthInterval, WalkabilityError> {
    LengthInterval::try_new(lower.min(upper), upper)
        .map_err(|_| unavailable("a passage width could not be bounded"))
}

/// One surface's free region, with and without the swept sectors on it.
///
/// With an obstruction depth, what an obstacle occupies within that depth
/// of the floor's boundary is tolerated. Where exactly that band ends is
/// bracketed by the one-sided erosions of the footprint, so the free region
/// a witness is proven in (`plain`) tolerates less than the exact one, and
/// the one width bounds and separations are measured in (`wide`, `sure`)
/// more.
struct Ground {
    /// The floor less what the obstacles occupy in the band, less the part
    /// surely within the obstruction depth of its boundary.
    plain: Plan,
    /// The floor less what the obstacles surely occupy beyond the depth:
    /// it contains the exact free region, so chords across it bound widths.
    wide: Plan,
    /// The portals standing on a slab: passed only as portals (#530).
    cuts: Plan,
    /// `plain` less every swept sector's circumscribed polygon.
    free: Plan,
    /// What the walks through `free` are proposed with, built once.
    tracks: OnceCell<Option<Tracks>>,
    /// What the obstacles occupy in the band over the floor grown by the
    /// surface gap, nothing tolerated: a gap to another surface is no
    /// boundary.
    raw: Plan,
    /// Per obstacle, what it surely occupies beyond the depth.
    sure: Vec<Blocker>,
    /// Per swept door standing on the floor: its sectors' inscribed and
    /// circumscribed polygons.
    swings: Vec<(ObjectId, Vec<Polygon>, Vec<Polygon>)>,
}

fn polygons(rings: Vec<Ring>) -> Vec<Polygon> {
    rings
        .into_iter()
        .map(|outer| Polygon {
            outer,
            holes: Vec::new(),
        })
        .collect()
}

/// A plan as an overlay region, through its convex pieces.
fn region_of(plan: &Plan) -> Result<Region, String> {
    let t = crate::free_space::tolerance().map_err(|error| error.to_string())?;
    let rings: Vec<Ring> = trapezoids(plan)
        .into_iter()
        .map(|piece| piece.outer)
        .collect();
    united(&rings, t)
}

fn joined_all<'p>(plans: impl IntoIterator<Item = &'p Plan>) -> Result<Plan, String> {
    let mut all = Plan::empty();
    for plan in plans {
        all = join(&all, plan)?;
    }
    Ok(all)
}

impl Ground {
    fn new(
        floor: &Floor,
        blockers: Vec<Blocker>,
        swept: &[SweptDoor],
        top: f64,
        depth: f64,
        cuts: Plan,
    ) -> Result<Self, String> {
        let raw = joined_all(blockers.iter().map(|blocker| &blocker.plan))?;
        let (blocked, sure) = if depth > 0.0 && !blockers.is_empty() {
            let footprint = region_of(&floor.footprint)?;
            let beyond_outer = Plan::of(
                morphed(
                    &footprint,
                    Morphology::ErodeOuter,
                    depth,
                    "obstruction depth",
                )?
                .polygons(),
            );
            let beyond_inner = Plan::of(
                morphed(
                    &footprint,
                    Morphology::ErodeInner,
                    depth,
                    "obstruction depth",
                )?
                .polygons(),
            );
            let mut sure = Vec::new();
            // A possible obstacle (#422) is never sure.
            for blocker in blockers.into_iter().filter(|blocker| !blocker.possible) {
                let plan = intersect(&blocker.plan, &beyond_inner)?;
                if !plan.is_empty() {
                    sure.push(Blocker { plan, ..blocker });
                }
            }
            (intersect(&raw, &beyond_outer)?, sure)
        } else {
            let sure = blockers
                .into_iter()
                .filter(|blocker| !blocker.possible)
                .collect();
            (raw.clone(), sure)
        };
        let plain = subtract(&subtract(&floor.footprint, &blocked)?, &cuts)?;
        let wide = subtract(
            &floor.footprint,
            &joined_all(sure.iter().map(|blocker| &blocker.plan))?,
        )?;
        let raw = join(&raw, &cuts)?;
        let mut swings = Vec::new();
        for door in swept {
            let (inner, outer) = swept_rings(std::slice::from_ref(door), floor.z0, top);
            if !inner.is_empty() {
                swings.push((door.door().clone(), polygons(inner), polygons(outer)));
            }
        }
        let mut ground = Self {
            free: plain.clone(),
            tracks: OnceCell::new(),
            plain,
            wide,
            cuts,
            raw,
            sure,
            swings,
        };
        ground.free = subtract(&ground.plain, &ground.swings_but(None)?)?;
        Ok(ground)
    }

    /// The obstacles, and the doors whose inscribed swing, meeting `area`;
    /// only those standing on the floor, or only those hanging above it.
    fn meeting(&self, area: &Plan, floor: &Floor, overhead: bool) -> Result<Vec<ObjectId>, String> {
        let mut found = Vec::new();
        for blocker in &self.sure {
            if is_overhead(blocker, floor) == overhead
                && !intersect(&blocker.plan, area)?.is_empty()
            {
                found.push(blocker.id.clone());
            }
        }
        if !overhead {
            for (door, inner, _) in &self.swings {
                if !intersect(&union(inner.clone())?, area)?.is_empty() {
                    found.push(door.clone());
                }
            }
        }
        Ok(found)
    }

    /// The circumscribed polygons of every swing but `door`'s.
    fn swings_but(&self, door: Option<&ObjectId>) -> Result<Plan, String> {
        union(
            self.swings
                .iter()
                .filter(|(swung, _, _)| Some(swung) != door)
                .flat_map(|(_, _, outer)| outer.iter().cloned())
                .collect(),
        )
    }

    /// The free region a body passing through `door` may use: clear of
    /// every swing but the door's own, which it walks through.
    fn past(&self, door: &ObjectId) -> Result<Plan, String> {
        if self.swing_of(door).is_empty() {
            return Ok(self.free.clone());
        }
        subtract(&self.plain, &self.swings_but(Some(door))?)
    }

    /// Whether a walk of a disc of `radius`, the request's, is proven from
    /// `hub` to `point`, clear of every swing but `door`'s.
    ///
    /// Without a swing of the door's own that is a walk through `free`, whose
    /// erosion and distance map from the hub every portal of the surface
    /// shares: a corridor's many doors would erode it again each (#552).
    fn reaches(
        &self,
        door: &ObjectId,
        (hub, point): (Point2, Point2),
        radius: f64,
        proofs: &Proofs,
    ) -> Result<bool, String> {
        if !self.swing_of(door).is_empty() {
            return Ok(proofs.walks(&self.past(door)?, hub, point, radius));
        }
        if !proofs.sweeps(&self.free, 2) {
            return Ok(false);
        }
        if stands(&self.free, &[hub, point], radius) {
            return Ok(true);
        }
        let Some(tracks) = self.tracks.get_or_init(|| {
            proofs.map(&self.free);
            Tracks::new(&self.free, hub, radius)
        }) else {
            return Ok(proofs.walks(&self.free, hub, point, radius));
        };
        Ok(match tracks.map.nearest(point) {
            Ok(Err(_)) => false,
            Ok(Ok(reach)) if stands(&self.free, &reach.route.polyline, radius) => true,
            // The one search may find another walk as long.
            _ => proofs.walks(&self.free, hub, point, radius),
        })
    }

    /// The circumscribed polygons of `door`'s own sectors here.
    fn swing_of(&self, door: &ObjectId) -> &[Polygon] {
        self.swings
            .iter()
            .find(|(swung, _, _)| swung == door)
            .map_or(&[], |(_, _, outer)| outer.as_slice())
    }
}

/// The walks from a surface's hub through its free region, eroded as a
/// single walk's is ([`witness_erosion`]).
struct Tracks {
    map: axiolid_route::DistanceMap,
}

impl Tracks {
    /// `None` where no map can be built.
    fn new(free: &Plan, hub: Point2, radius: f64) -> Option<Self> {
        let eroded = witness_erosion(free, radius).ok()?;
        axiolid_route::distance_map_within(eroded.polygons(), &[], &[hub], ROUTE_BUDGET)
            .ok()
            .map(|map| Self { map })
    }
}

/// How a surface enters the possible graph.
enum Parts {
    /// One region: whatever a body can do on it is possible.
    Whole,
    /// One region per possible piece of its free region eroded by half the
    /// body's width.
    Split(Box<Split>),
}

/// A piece a portal face may reach: its index, its region's name and
/// whether the body may reach it from the face.
type Reach = (usize, String, bool);

/// A surface's possible pieces, and what they would be with fewer
/// obstacles, to tell what a separation depends on.
struct Split {
    pieces: Vec<Region>,
    /// The piece holding the hub, and the first without one.
    hub: usize,
    /// Per piece, the footprint polygon it lies in: pieces of one polygon
    /// are joined by floor too narrow for the body.
    components: Vec<Option<usize>>,
    /// The pieces without the obstacles hanging above the floor, when there
    /// are any.
    standing: Option<Vec<Region>>,
    /// The pieces without any obstacle or swing.
    bare: Vec<Region>,
    /// For a slab or a surface split together with others (`shared`), which
    /// of the group's pieces each one is.
    keys: Option<Vec<usize>>,
}

/// An overlay's refusal as it always read, or the budget's by name (#432):
/// every boolean and disc morphology here is held to its budget.
fn overlay_error<E: Into<PlanarRefusal>>(context: &str) -> impl Fn(E) -> String + '_ {
    move |error| {
        message!(
            "{context}: {described}",
            context,
            described = error.into().to_string()
        )
    }
}

/// The union of counter-clockwise rings as a region, as
/// `placement::union` unites them, held to the overlay budgets
/// (`planar::soup_union`, #432, #433).
fn united(rings: &[Ring], t: Tolerance) -> Result<Region, String> {
    if rings.is_empty() {
        return Ok(Region::empty());
    }
    let footprint = |error: &OverlayError| {
        FreeSpaceError::Unavailable(message!(
            "footprint: {error}",
            error = overlay_refusal(error)
        ))
        .to_string()
    };
    let polygons = planar::soup_union(rings, t).map_err(|refusal| match refusal {
        PlanarRefusal::Overlay(error) => footprint(&error),
        budget => FreeSpaceError::Unavailable(message!("footprint: {budget}", budget)).to_string(),
    })?;
    Region::new(polygons, t).map_err(|error| footprint(&error))
}

/// `region` under the disc morphology `kind` by `radius`, held to the disc
/// morphology budget (#432).
fn morphed(
    region: &Region,
    kind: Morphology,
    radius: f64,
    context: &str,
) -> Result<Region, String> {
    let t = crate::free_space::tolerance().map_err(|error| error.to_string())?;
    planar::morphology(region, kind, radius, t).map_err(overlay_error(context))
}

/// Whether an obstacle's body begins above the floor: it hangs in the
/// headroom band rather than standing on the floor.
fn is_overhead(blocker: &Blocker, floor: &Floor) -> bool {
    blocker.bottom > floor.z0 + ON_SURFACE
}

/// Where the floor between two pieces lies: of the footprint that bodies
/// centred in neither piece cover, the largest part next to both, and a
/// point in it. `None` when no part is next to both.
fn between(floor: &Floor, a: &Plan, b: &Plan) -> Result<Option<(Point2, Plan)>, String> {
    let rest = subtract(&subtract(&floor.footprint, a)?, b)?;
    let mut best: Option<(f64, Plan)> = None;
    for polygon in rest.polygons() {
        let part = Plan::piece(polygon.clone());
        if within(&part, a, STRETCH_CONTACT)?
            && within(&part, b, STRETCH_CONTACT)?
            && best.as_ref().is_none_or(|(area, _)| part.area() > *area)
        {
            best = Some((part.area(), part));
        }
    }
    Ok(best.and_then(|(_, part)| {
        let point = centroid(&part)
            .filter(|point| contains(&part, *point))
            .or_else(|| inner_point(&part))?;
        Some((point, part))
    }))
}

/// How near a part of the floor must come to what a piece's bodies cover
/// to lie next to it: the overlay's snapping, with room to spare.
const STRETCH_CONTACT: f64 = 1e-3;

/// The polygons of a region, one region each.
fn split_region(room: &Region) -> Result<Vec<Region>, String> {
    let t = crate::free_space::tolerance().map_err(|error| error.to_string())?;
    room.polygons()
        .iter()
        .map(|polygon| Region::new(vec![polygon.clone()], t))
        .collect::<Result<_, _>>()
        .map_err(overlay_error("possible piece"))
}

fn plan_of(region: &Region) -> Plan {
    Plan::of(region.polygons())
}

impl Parts {
    /// The possible pieces of `floor`: its footprint eroded from outside by
    /// the radius less [`MARGIN`], less the sure obstacles (the obstacles'
    /// band footprint beyond the obstruction depth and every sector's
    /// inscribed polygon) dilated from inside by as much. Every centre of
    /// the body clear of walls and obstacles lies inside one piece, with a
    /// disc of [`MARGIN`] around it.
    fn split(
        floor: &Floor,
        ground: &Ground,
        hub: Option<Point2>,
        radius: f64,
    ) -> Result<Self, String> {
        let shrunk = radius - MARGIN;
        if shrunk <= 0.0 {
            return Ok(Self::Whole);
        }
        let t = crate::free_space::tolerance().map_err(|error| error.to_string())?;
        let bare = morphed(
            &region_of(&subtract(&floor.footprint, &ground.cuts)?)?,
            Morphology::ErodeOuter,
            shrunk,
            "possible pieces",
        )?;
        let carve = |overhead: bool| -> Result<Region, String> {
            let mut sure: Vec<Ring> = Vec::new();
            for blocker in &ground.sure {
                if overhead || !is_overhead(blocker, floor) {
                    sure.extend(trapezoids(&blocker.plan).into_iter().map(|p| p.outer));
                }
            }
            sure.extend(
                ground
                    .swings
                    .iter()
                    .flat_map(|(_, inner, _)| inner.iter().map(|polygon| polygon.outer.clone())),
            );
            let sure = united(&sure, t)?;
            if sure.is_empty() || bare.is_empty() {
                return Ok(bare.clone());
            }
            planar::difference(
                &bare,
                &morphed(&sure, Morphology::DilateInner, shrunk, "possible pieces")?,
                t,
            )
            .map_err(overlay_error("possible pieces"))
        };
        let pieces = split_region(&carve(true)?)?;
        let hub = match hub {
            None => 0,
            Some(point) => {
                let holder = pieces
                    .iter()
                    .position(|piece| contains(&plan_of(piece), point));
                // A proven hub lies in the exact erosion, hence in a piece;
                // one rounded out of every piece keeps the surface whole.
                match holder {
                    Some(index) => index,
                    None => return Ok(Self::Whole),
                }
            }
        };
        let components = pieces
            .iter()
            .map(|piece| {
                inner_point(&plan_of(piece)).and_then(|point| {
                    floor
                        .footprint
                        .polygons()
                        .iter()
                        .position(|polygon| contains(&Plan::piece(polygon.clone()), point))
                })
            })
            .collect();
        let standing = if ground
            .sure
            .iter()
            .any(|blocker| is_overhead(blocker, floor))
        {
            Some(split_region(&carve(false)?)?)
        } else {
            None
        };
        // A slab standing alone is a group of its own: a portal may open onto
        // it from beside.
        let keys = floor.solid.then(|| (0..pieces.len()).collect());
        Ok(Self::Split(Box::new(Split {
            pieces,
            hub,
            components,
            standing,
            bare: split_region(&bare)?,
            keys,
        })))
    }

    /// Whether floor too narrow for the body joins pieces `a` and `b`.
    fn joined(split: &Split, a: usize, b: usize) -> bool {
        split.components[a].is_some() && split.components[a] == split.components[b]
    }

    /// What a separation depends on, given whether it disappears among
    /// some pieces: the overhead obstacles when it disappears without them,
    /// else the standing obstacles and swings when it disappears without
    /// any, else the floor's own shape.
    fn limit(
        split: &Split,
        gone: impl Fn(&[Region]) -> Result<bool, String>,
    ) -> Result<StretchLimit, String> {
        if let Some(standing) = &split.standing
            && gone(standing)?
        {
            return Ok(StretchLimit::Low);
        }
        Ok(if gone(&split.bare)? {
            StretchLimit::Obstructed
        } else {
            StretchLimit::Narrow
        })
    }

    /// A stretch of `limit` at `at`, relating what it depends on near
    /// `area`: the headroom under overhead obstacles, or the standing
    /// obstacles and swings.
    fn stretch(
        floor: &Floor,
        ground: &Ground,
        limit: StretchLimit,
        at: Point2,
        area: &Plan,
    ) -> Result<WalkableStretch, String> {
        let related = match limit {
            StretchLimit::Narrow => Vec::new(),
            StretchLimit::Obstructed => ground.meeting(area, floor, false)?,
            StretchLimit::Low => ground.meeting(area, floor, true)?,
        };
        let headroom = (limit == StretchLimit::Low)
            .then(|| {
                ground
                    .sure
                    .iter()
                    .filter(|blocker| related.contains(&blocker.id))
                    .map(|blocker| blocker.bottom - floor.z0)
                    .reduce(f64::min)
            })
            .flatten();
        let stretch =
            WalkableStretch::try_new(floor.id.clone(), limit, [at.x, at.y, floor.z0], related)
                .map_err(|e| e.to_string())?;
        match headroom {
            Some(height) => stretch
                .with_headroom(width(height, height).map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string()),
            None => Ok(stretch),
        }
    }

    /// Every pair of pieces floor too narrow for the body joins, with the
    /// stretch between them: where the two come closest.
    fn stretches(
        &self,
        floor: &Floor,
        ground: &Ground,
        radius: f64,
    ) -> Result<Vec<(usize, usize, WalkableStretch)>, String> {
        let Self::Split(split) = self else {
            return Ok(Vec::new());
        };
        let plans: Vec<Plan> = split.pieces.iter().map(plan_of).collect();
        let points: Vec<Option<Point2>> = plans.iter().map(inner_point).collect();
        // What bodies centred in each piece cover, only for pieces with a
        // stretch.
        let mut covered: Vec<Option<Plan>> = vec![None; plans.len()];
        let mut found = Vec::new();
        for a in 0..plans.len() {
            for b in a + 1..plans.len() {
                let (Some(p), Some(q)) = (points[a], points[b]) else {
                    continue;
                };
                if !Self::joined(split, a, b) {
                    continue;
                }
                let limit = Self::limit(split, |pieces| {
                    Ok(pieces.iter().any(|piece| {
                        let plan = plan_of(piece);
                        contains(&plan, p) && contains(&plan, q)
                    }))
                })?;
                for index in [a, b] {
                    if covered[index].is_none() {
                        covered[index] = Some(plan_of(&morphed(
                            &split.pieces[index],
                            Morphology::DilateOuter,
                            radius,
                            "stretch",
                        )?));
                    }
                }
                let (Some(cover_a), Some(cover_b)) = (&covered[a], &covered[b]) else {
                    continue;
                };
                let (at, area) = if let Some(found) = between(floor, cover_a, cover_b)? {
                    found
                } else {
                    let Some((near_a, near_b)) = closest(&plans[a], &plans[b]) else {
                        continue;
                    };
                    (
                        near_a + (near_b - near_a) * 0.5,
                        sweep(&[near_a, near_b], radius + MARGIN)?,
                    )
                };
                found.push((a, b, Self::stretch(floor, ground, limit, at, &area)?));
            }
        }
        Ok(found)
    }

    /// The stretch in front of a portal face whose zone reaches no piece:
    /// nowhere on the surface there does the body fit.
    fn blocked_face(
        &self,
        floor: &Floor,
        ground: &Ground,
        zone: &Region,
        at: Point2,
    ) -> Result<Option<WalkableStretch>, String> {
        let Self::Split(split) = self else {
            return Ok(None);
        };
        let t = crate::free_space::tolerance().map_err(|error| error.to_string())?;
        let limit = Self::limit(split, |pieces| {
            for piece in pieces {
                if !planar::intersection(piece, zone, t)
                    .map_err(overlay_error("portal zone"))?
                    .is_empty()
                {
                    return Ok(true);
                }
            }
            Ok(false)
        })?;
        Self::stretch(floor, ground, limit, at, &plan_of(zone)).map(Some)
    }

    /// The piece that holds the hub, `surface:{id}` itself.
    fn hub_piece(&self) -> usize {
        match self {
            Self::Whole => 0,
            Self::Split(split) => split.hub,
        }
    }

    fn name(&self, id: &ObjectId, piece: usize) -> String {
        if piece == self.hub_piece() {
            surface_region(id)
        } else {
            locator!(
                "{surface_region}#{piece}",
                surface_region = surface_region(id),
                piece
            )
        }
    }

    /// Every region of the surface `id`.
    fn names(&self, id: &ObjectId) -> Vec<String> {
        match self {
            Self::Split(split) if !split.pieces.is_empty() => (0..split.pieces.len())
                .map(|piece| self.name(id, piece))
                .collect(),
            _ => vec![surface_region(id)],
        }
    }

    /// Where a body may leave the surface through a portal: within the
    /// radius (and [`MARGIN`]) of the portal's half on this side or of the
    /// portal's own swing, which it walks through.
    fn zone(half: Option<&Plan>, swing: &[Polygon], radius: f64) -> Result<Region, String> {
        let t = crate::free_space::tolerance().map_err(|error| error.to_string())?;
        let mut rings: Vec<Ring> = half
            .map(|half| {
                trapezoids(half)
                    .into_iter()
                    .map(|piece| piece.outer)
                    .collect()
            })
            .unwrap_or_default();
        rings.extend(swing.iter().map(|polygon| polygon.outer.clone()));
        morphed(
            &united(&rings, t)?,
            Morphology::DilateOuter,
            radius + MARGIN,
            "portal zone",
        )
    }

    /// The pieces a body entering through a portal may reach, by index,
    /// region name and whether it may: every piece within reach of `zone`,
    /// the portal's ([`Self::zone`]), and the hub's piece unless floor too narrow for the
    /// body joins it to one of those (a stretch then says where), so a
    /// separation is a passage too narrow rather than a missing one. With
    /// them the zone, when the surface is split.
    fn near(
        &self,
        id: &ObjectId,
        zone: impl FnOnce() -> Result<Region, String>,
    ) -> Result<(Vec<Reach>, Option<Region>), String> {
        let Self::Split(split) = self else {
            return Ok((vec![(0, surface_region(id), true)], None));
        };
        let zone = zone()?;
        if split.pieces.is_empty() {
            return Ok((vec![(0, surface_region(id), false)], Some(zone)));
        }
        let t = crate::free_space::tolerance().map_err(|error| error.to_string())?;
        let mut near = Vec::new();
        for (index, piece) in split.pieces.iter().enumerate() {
            let meets = !planar::intersection(piece, &zone, t)
                .map_err(overlay_error("portal zone"))?
                .is_empty();
            if meets {
                near.push((index, self.name(id, index), true));
            }
        }
        let hub = split.hub;
        if near
            .iter()
            .all(|(index, ..)| *index != hub && !Self::joined(split, *index, hub))
        {
            near.push((hub, self.name(id, hub), false));
        }
        Ok((near, Some(zone)))
    }

    /// The regions of the surface a body leaving through `zone` may be in:
    /// the group's pieces meeting it for a surface split with others, every
    /// region for any other.
    fn meeting(
        &self,
        id: &ObjectId,
        zone: impl Fn() -> Result<Region, String>,
    ) -> Result<Vec<usize>, String> {
        match self {
            Self::Split(split) if split.keys.is_some() => {
                let t = crate::free_space::tolerance().map_err(|error| error.to_string())?;
                let zone = zone()?;
                let mut met = Vec::new();
                for (index, piece) in split.pieces.iter().enumerate() {
                    if !planar::intersection(piece, &zone, t)
                        .map_err(overlay_error("portal zone"))?
                        .is_empty()
                    {
                        met.push(index);
                    }
                }
                Ok(met)
            }
            _ => Ok((0..self.names(id).len()).collect()),
        }
    }

    /// Whether the surface is a slab or was split together with one.
    fn grouped(&self) -> bool {
        matches!(self, Self::Split(split) if split.keys.is_some())
    }

    /// The pieces two surfaces split together share, by each one's index;
    /// their two regions when they were not split together.
    fn shared(&self, other: &Self) -> Vec<(usize, usize)> {
        let keys = |parts: &Self| match parts {
            Self::Split(split) => split.keys.clone(),
            Self::Whole => None,
        };
        let (Some(a), Some(b)) = (keys(self), keys(other)) else {
            return vec![(self.hub_piece(), other.hub_piece())];
        };
        a.iter()
            .enumerate()
            .filter_map(|(i, key)| Some((i, b.iter().position(|other| other == key)?)))
            .collect()
    }

    /// Whether a body may pass from one portal to another without standing
    /// wholly on this surface: their zones ([`Self::zone`]) meet.
    fn faces_near<'z>(
        &self,
        a: impl FnOnce() -> Result<&'z Region, String>,
        b: impl FnOnce() -> Result<&'z Region, String>,
    ) -> Result<bool, String> {
        if matches!(self, Self::Whole) {
            return Ok(false);
        }
        let (a, b) = (a()?, b()?);
        if apart(a, b) {
            return Ok(false);
        }
        let t = crate::free_space::tolerance().map_err(|error| error.to_string())?;
        Ok(!planar::intersection(a, b, t)
            .map_err(overlay_error("portal zone"))?
            .is_empty())
    }
}

/// Whether the boxes around two regions lie apart by more than rounding, so
/// that the regions share nothing.
fn apart(a: &Region, b: &Region) -> bool {
    match (region_bounds(&plan_of(a)), region_bounds(&plan_of(b))) {
        (Some(a), Some(b)) => bounds_gap(&a, &b) > ON_SURFACE,
        _ => true,
    }
}

/// The floor between two surfaces within `gap` of each other: the points
/// within the gap of both (from inside the exact set), less what any
/// obstacle occupies over either and every swing's circumscribed polygon.
fn bridge(
    first: &Floor,
    second: &Floor,
    one: &Ground,
    other: &Ground,
    gap: f64,
) -> Result<Plan, String> {
    let t = crate::free_space::tolerance().map_err(|error| error.to_string())?;
    let near = |floor: &Floor| -> Result<Region, String> {
        morphed(
            &region_of(&floor.footprint)?,
            Morphology::DilateInner,
            gap,
            "surface gap",
        )
    };
    let both = planar::intersection(&near(first)?, &near(second)?, t)
        .map_err(overlay_error("surface gap"))?;
    let mut floor = plan_of(&both);
    for ground in [one, other] {
        floor = subtract(&floor, &ground.raw)?;
        floor = subtract(&floor, &ground.swings_but(None)?)?;
    }
    Ok(floor)
}

impl AxiolidWalkabilityService {
    /// The snapshot, its proofs held to `budget` steps.
    #[allow(clippy::too_many_lines)]
    fn build(
        &self,
        request: &WalkabilityRequest,
        budget: u64,
    ) -> Result<WalkabilitySnapshot, String> {
        let proofs = Proofs::new(budget);
        if request.includes_motion_envelopes() {
            return Err("moving envelopes (door swings) are not measured".into());
        }
        let required = request.minimum_width_metres();
        let radius = required * 0.5;
        let band = request.elevation_band();
        // A selected entrance is walked through and a selected room walked
        // in, so neither obstructs even when a broad selector also picks it
        // as an obstacle. A slab does, for every surface but itself (`decks`
        // below).
        // An unmeasured obstacle the host bounds is a possible obstacle
        // inside its bound (#422): sweeps avoid the bound, and nothing is
        // proven blocked by it.
        let (obstacles, bounded) = bounded_obstacles(
            &self.geometry,
            request.obstacles().iter().filter(|object| {
                request.surfaces().binary_search(object).is_err()
                    && request.entrances().binary_search(object).is_err()
            }),
        )?;
        let mut possible: BTreeSet<ObjectId> = BTreeSet::new();

        // A surface whose floor is not known exactly is undecided (#514):
        // the snapshot is built from the others, and it only adds possible
        // passages and possible obstacles.
        let mut floors: Vec<Floor> = Vec::new();
        let mut undecided: Vec<Undecided> = Vec::new();
        let stand = band.map(|band| band.upper_metres());
        for id in request.surfaces() {
            let volume = self.volumes.contains(id);
            match undecided::surface(&self.geometry, id, volume, stand, radius)? {
                Surface::Decided(floor) => floors.push(floor),
                Surface::Undecided(surface) => undecided.push(*surface),
            }
        }
        let undecided = undecided;
        let underfoot = |area: &Bounds2, lo: f64, hi: f64| {
            undecided::blockers(
                &self.geometry,
                &undecided,
                |id| request.obstacles().binary_search(id).is_ok(),
                area,
                lo,
                hi,
            )
        };
        // The slabs selected as obstacles too, by floor (#531).
        let mut decks: Vec<(usize, Obstacle<'_>)> = Vec::new();
        for (index, floor) in floors.iter().enumerate() {
            if floor.solid
                && let Ok(id) = request.obstacles().binary_search(&floor.id)
            {
                let id = &request.obstacles()[id];
                let found = crate::walkable::obstacles(&self.geometry, [id])?;
                decks.extend(found.into_iter().map(|deck| (index, deck)));
            }
        }
        let gap = request.surface_gap_metres();
        let step = request.surface_step_metres();
        let frames: Vec<PortalFrame> = request
            .entrances()
            .iter()
            .map(|entrance| self.facts.frame(&self.geometry, entrance))
            .collect::<Result<_, _>>()?;
        let mut grounds = Vec::with_capacity(floors.len());
        for (index, floor) in floors.iter().enumerate() {
            let (lo, hi) = band_limits(band, floor.z0, floor.top);
            let area = grown(&floor.bounds, gap);
            let mut blockers = obstructions(&obstacles, &area, lo, hi)?;
            let others = decks.iter().filter(|(own, _)| *own != index);
            let reach = step.map_or(hi, |step| hi.min(floor.z0 + step + ON_SURFACE));
            blockers.extend(hanging(others, &floors, &area, (lo, hi), reach)?);
            let mut may = bounded_obstructions(&bounded, &area, lo, hi)?;
            may.extend(underfoot(&area, lo, hi));
            possible.extend(may.iter().map(|blocker| blocker.id.clone()));
            blockers.extend(may);
            grounds.push(Ground::new(
                floor,
                blockers,
                request.swept_doors(),
                hi,
                request.obstruction_depth_metres(),
                shared::cuts(floor, &frames)?,
            )?);
        }

        let mut portals = Vec::new();
        for (entrance, frame) in request.entrances().iter().zip(frames) {
            let sides = sides(&frame, &floors)?;
            let (lo, hi) = band_limits(band, frame.z0, frame.z1);
            let reach = frame.half + REACH;
            let bounds = {
                let a = frame.point(frame.u0, -reach);
                let b = frame.point(frame.u1, reach);
                let c = frame.point(frame.u0, reach);
                let d = frame.point(frame.u1, -reach);
                (
                    [
                        a.x.min(b.x).min(c.x).min(d.x),
                        a.y.min(b.y).min(c.y).min(d.y),
                    ],
                    [
                        a.x.max(b.x).max(c.x).max(d.x),
                        a.y.max(b.y).max(c.y).max(d.y),
                    ],
                )
            };
            let mut blocked = obstruction(&obstacles, &bounds, lo, hi)?;
            let mut stood = Vec::new();
            for deck in hanging(decks.iter(), &floors, &bounds, (lo, hi), hi)? {
                if deck.possible {
                    stood.push(deck);
                } else {
                    blocked = join(&blocked, &deck.plan)?;
                }
            }
            let open = corridor(&frame, &sides, &blocked)?;
            let mut may = bounded_obstructions(&bounded, &bounds, lo, hi)?;
            may.extend(underfoot(&bounds, lo, hi));
            possible.extend(may.iter().map(|blocker| blocker.id.clone()));
            may.extend(stood);
            let corridor = if may.is_empty() {
                open.clone()
            } else {
                let mut all = blocked;
                for blocker in may {
                    all = join(&all, &blocker.plan)?;
                }
                corridor(&frame, &sides, &all)?
            };
            let clearance = self
                .facts
                .clearance(entrance)?
                .with_stated(request.stated_clear_width(entrance));
            let nearest = sides;
            let (contested, may_open) =
                contests(&frame, &nearest, (&floors, step.is_some()), &undecided);
            let mut sides = nearest.clone();
            for slot in 0..2 {
                if contested[slot] {
                    sides[slot] = None;
                }
            }
            portals.push(Portal {
                frame,
                sides,
                contested,
                nearest,
                may_open,
                corridor,
                open,
                clearance,
            });
        }

        // Landings, and each surface's hub. A portal's landings are proven
        // clear of every swing but its own, which the body walks through.
        let mut landings: Vec<[Option<Point2>; 2]> = Vec::with_capacity(portals.len());
        let mut mid_points: Vec<Option<(f64, Point2)>> = Vec::with_capacity(portals.len());
        let mut crossing_bounds = Vec::with_capacity(portals.len());
        for portal in &portals {
            let frame = &portal.frame;
            let pieces: Vec<&Plan> = floors
                .iter()
                .zip(&grounds)
                .filter(|(floor, _)| floor.z0 < frame.z1 && floor.top > frame.z0)
                .map(|(_, ground)| &ground.wide)
                .chain(
                    portals
                        .iter()
                        .filter(|other| other.frame.z0 < frame.z1 && other.frame.z1 > frame.z0)
                        .map(|other| &other.open),
                )
                .collect();
            let (mut upper, interval) = mid_line_width(frame, &pieces);
            // An undecided surface over the mid-line may widen the chord.
            let may: Vec<&Plan> = undecided
                .iter()
                .filter(|surface| surface.may_join_portal(frame))
                .map(|surface| &surface.plan)
                .collect();
            if !may.is_empty() {
                let all: Vec<&Plan> = pieces.iter().copied().chain(may).collect();
                upper = upper.max(mid_line_width(frame, &all).0);
            }
            crossing_bounds.push(upper);
            let mid = interval.map(|(a, b)| {
                let u = f64::midpoint(a, b);
                (u, frame.point(u, 0.0))
            });
            mid_points.push(mid);
            let mut found = [None, None];
            if let Some((u, _)) = mid {
                for (slot, side) in portal.sides.iter().enumerate() {
                    let Some(side) = side else { continue };
                    if sill_doubt(frame, &floors[side.floor], side.gap, (gap, step)).is_some() {
                        continue;
                    }
                    let sign = if slot == 0 { -1.0 } else { 1.0 };
                    if let Some(point) = landing(frame, &floors[side.floor], u, sign, radius)
                        && stands(&grounds[side.floor].past(&frame.id)?, &[point], radius)
                    {
                        found[slot] = Some(point);
                    }
                }
            }
            landings.push(found);
        }
        // A hub stands clear of every swing, so every spoke from it is a
        // sweep out of its surface's shared free region.
        let mut hubs: Vec<Option<Point2>> = vec![None; floors.len()];
        for (portal, found) in portals.iter().zip(&landings) {
            for (side, point) in portal.sides.iter().zip(found) {
                if let (Some(side), Some(point)) = (side, point)
                    && hubs[side.floor].is_none()
                    && stands(&grounds[side.floor].free, &[*point], radius)
                {
                    hubs[side.floor] = Some(*point);
                }
            }
        }
        for (index, hub) in hubs.iter_mut().enumerate() {
            let free = &grounds[index].free;
            if hub.is_none()
                && let Some(point) = centroid(free)
                && contains(free, point)
                && stands(free, &[point], radius)
            {
                *hub = Some(point);
            }
        }

        // Surfaces that touch, or lie within the surface gap, and those a
        // connector joins, stay one region: a body may stand across their
        // shared boundary, or the gap between them.
        // Those a step higher than the stated one parts are not joined
        // (#532), and a passage no body passes says so.
        let mut touches = Vec::new();
        let mut stepped = Vec::new();
        for a in 0..floors.len() {
            for b in a + 1..floors.len() {
                let (first, second) = (&floors[a], &floors[b]);
                if first.z0 >= second.top - ON_SURFACE
                    || second.z0 >= first.top - ON_SURFACE
                    || !within(&first.footprint, &second.footprint, gap)?
                {
                    continue;
                }
                if step.is_some_and(|step| level_apart(first, second) > step + ON_SURFACE) {
                    stepped.push((a, b));
                    continue;
                }
                let bridged = gap > 0.0 && !touching(&first.footprint, &second.footprint)?;
                touches.push((a, b, bridged));
            }
        }
        // An undecided surface joins whatever it may touch.
        let mut may_touch: Vec<(usize, usize)> = Vec::new();
        for (index, surface) in undecided.iter().enumerate() {
            for (at, floor) in floors.iter().enumerate() {
                if surface.may_join(floor)
                    && step
                        .is_none_or(|step| surface.may_lie(floor.z0, floor.z0, step + ON_SURFACE))
                    && within(&floor.footprint, &surface.plan, gap)?
                {
                    may_touch.push((index, at));
                }
            }
        }
        let mut joined_by_connector = vec![false; floors.len()];
        let mut connected = Vec::new();
        for connector in request.connectors() {
            let joined = self.joined(connector, &floors)?;
            for index in &joined {
                joined_by_connector[*index] = true;
            }
            let may_join = self.may_join(connector, &undecided)?;
            connected.push((connector, joined, may_join));
        }
        let mut may_meet: Vec<(usize, usize)> = Vec::new();
        for (i, first) in undecided.iter().enumerate() {
            for (j, second) in undecided.iter().enumerate().skip(i + 1) {
                if first.may_join_other(second)
                    && step.is_none_or(|step| {
                        first.may_lie(second.level.0, second.level.1, step + ON_SURFACE)
                    })
                    && within(&first.plan, &second.plan, gap)?
                {
                    may_meet.push((i, j));
                }
            }
        }
        // The half of each portal on each side: its corridor from the
        // mid-line out to where that side's surface begins.
        let halves: Vec<(usize, usize, Plan)> = portals
            .iter()
            .enumerate()
            .flat_map(|(index, portal)| {
                let frame = &portal.frame;
                // A contested face may open onto a surface as far off as
                // any side may lie.
                let reach = |slot: usize| {
                    if portal.contested[slot] {
                        return REACH + 1e-5;
                    }
                    portal.sides[slot]
                        .as_ref()
                        .map_or(0.0, |side| side.gap + 1e-5)
                };
                [
                    (index, 0, frame.band(-frame.half - reach(0), 0.0)),
                    (index, 1, frame.band(0.0, frame.half + reach(1))),
                ]
            })
            .filter_map(|(index, slot, shape)| Some((index, slot, shape?)))
            .map(|(index, slot, shape)| Ok((index, slot, union(vec![shape])?)))
            .collect::<Result<_, String>>()?;
        // Each half's zone on its own side's floor, built when first needed:
        // a corridor's every two doors compare theirs (#552).
        let kept: Vec<OnceCell<Region>> = halves.iter().map(|_| OnceCell::new()).collect();
        let own_zone = |at: usize| -> Result<&Region, String> {
            if let Some(zone) = kept[at].get() {
                return Ok(zone);
            }
            let (index, slot, half) = &halves[at];
            let portal = &portals[*index];
            let swing = portal.sides[*slot].as_ref().map_or(&[][..], |side| {
                grounds[side.floor].swing_of(&portal.frame.id)
            });
            let zone = Parts::zone(Some(half), swing, radius)?;
            Ok(kept[at].get_or_init(|| zone))
        };
        let reached: Vec<Polygon> = halves
            .iter()
            .flat_map(|(.., half)| half.polygons().iter().cloned())
            .collect();

        // Surfaces on or beside a slab are split together (`shared`); where
        // that is past a budget, or loses a hub to rounding, they stay whole.
        let mut parts: Vec<Option<Parts>> = floors.iter().map(|_| None).collect();
        let pairs: Vec<(usize, usize)> = touches.iter().map(|&(a, b, _)| (a, b)).collect();
        let leads = shared::leads(
            (floors.len(), undecided.len()),
            &pairs,
            &may_touch,
            &may_meet,
        );
        let mut through: BTreeMap<usize, Region> = BTreeMap::new();
        if let Some(band) = band {
            let strips = union(reached)?;
            for (lead, members) in shared::groups(&floors, &grounds, &undecided, &leads) {
                let alone = members.decided.len() + members.open.len() == 1
                    && !joined_by_connector[members.decided[0]];
                let found = shared::split(
                    &members,
                    (&obstacles, &decks),
                    &hubs,
                    (radius, gap, request.obstruction_depth_metres()),
                    (band.lower_metres(), band.upper_metres()),
                    &strips,
                );
                if alone {
                    // It is split on its own below, its narrow stretches
                    // located.
                    through.extend(found.ok().flatten().map(|found| (lead, found.through)));
                } else if let Ok(Some(found)) = found {
                    through.insert(lead, found.through);
                    for (at, part) in members.decided.iter().zip(found.parts) {
                        parts[*at] = Some(part);
                    }
                } else {
                    for at in &members.decided {
                        parts[*at] = Some(Parts::Whole);
                    }
                }
            }
        }
        let mut alone_parts: Vec<Parts> = Vec::with_capacity(floors.len());
        for (index, (floor, part)) in floors.iter().zip(parts).enumerate() {
            if let Some(part) = part {
                alone_parts.push(part);
                continue;
            }
            let alone = !joined_by_connector[index]
                && touches.iter().all(|&(a, b, _)| a != index && b != index)
                && may_touch.iter().all(|&(_, at)| at != index);
            alone_parts.push(if alone {
                Parts::split(floor, &grounds[index], hubs[index], radius)?
            } else {
                Parts::Whole
            });
        }
        let parts = alone_parts;

        let mut regions = Vec::new();
        for (floor, split) in floors.iter().zip(&parts) {
            for name in split.names(&floor.id) {
                regions.push(WalkabilityRegion::new(
                    region_id(name).map_err(|e| e.to_string())?,
                    vec![floor.id.clone()],
                ));
            }
        }
        for surface in &undecided {
            regions.push(WalkabilityRegion::new(
                region_id(surface_region(&surface.id)).map_err(|e| e.to_string())?,
                vec![surface.id.clone()],
            ));
        }
        for portal in &portals {
            for slot in 0..2 {
                regions.push(WalkabilityRegion::new(
                    region_id(face_region(&portal.frame.id, slot)).map_err(|e| e.to_string())?,
                    vec![portal.frame.id.clone()],
                ));
            }
        }

        let mut passages = Vec::new();
        // A passage cites the source of the object it measures: in a set
        // holding several sources, that object's own file.
        let passage = |cite: &ObjectId,
                       a: String,
                       b: String,
                       portal: Option<ObjectId>,
                       lower: f64,
                       upper: f64,
                       locator: String|
         -> Result<VerifiedWalkablePassage, String> {
            VerifiedWalkablePassage::try_new(
                region_id(a).map_err(|e| e.to_string())?,
                region_id(b).map_err(|e| e.to_string())?,
                portal,
                width(lower, upper).map_err(|e| e.to_string())?,
                Evidence::exact(
                    cite.source.clone(),
                    locator!("axiolid:walkability:{locator}", locator),
                ),
            )
            .map_err(|e| e.to_string())
        };

        // Spokes, and what is proven of each crossing.
        let mut crossings = Vec::new();
        for (index, portal) in portals.iter().enumerate() {
            let frame = &portal.frame;
            let id = &frame.id;
            for (slot, side) in portal.sides.iter().enumerate() {
                let Some(side) = side else { continue };
                let floor = &floors[side.floor];
                let ground = &grounds[side.floor];
                let (proven, untried) = match (hubs[side.floor], landings[index][slot]) {
                    (Some(hub), Some(point)) => {
                        proofs.ask(|| ground.reaches(id, (hub, point), radius, &proofs))?
                    }
                    _ => (false, false),
                };
                let face = face_region(id, slot);
                let half = halves
                    .iter()
                    .position(|(at, s, _)| *at == index && *s == slot);
                let split = &parts[side.floor];
                let (near, zone) = split.near(&floor.id, || match half {
                    Some(at) => own_zone(at).cloned(),
                    None => Parts::zone(None, ground.swing_of(id), radius),
                })?;
                // Nowhere in front of the face does the body fit: the
                // stretch there says why.
                let stranded = match &zone {
                    Some(zone) if near.iter().all(|(_, _, meets)| !meets) => {
                        let sign = if slot == 0 { -1.0 } else { 1.0 };
                        let at = frame.point(
                            f64::midpoint(frame.u0, frame.u1),
                            sign * (frame.half + side.gap),
                        );
                        split.blocked_face(floor, ground, zone, at)?
                    }
                    _ => None,
                };
                for (piece, name, meets) in near {
                    let definite = proven && piece == split.hub_piece();
                    let open = definite || meets;
                    let untried = untried && piece == split.hub_piece();
                    let mut spoke = passage(
                        &floor.id,
                        name,
                        face.clone(),
                        None,
                        if definite { required } else { 0.0 },
                        if open { UNBOUNDED } else { 0.0 },
                        locator!(
                            "spoke:{id}->{id_2}:side={value}:gap={gap:.6}:sweep={unproven}{limit}",
                            id = floor.id,
                            id_2 = id,
                            value = if slot == 0 { "-" } else { "+" },
                            gap = side.gap,
                            unproven = if definite { "proven" } else { "unproven" },
                            limit = match (&stranded, open) {
                                (_, true) => String::new(),
                                (Some(stretch), false) =>
                                    format!(":separated:{}", stretch.limit().as_str()),
                                (None, false) => ":separated".to_owned(),
                            }
                        ),
                    )?;
                    if untried {
                        spoke = spoke.with_untried_walk(budget);
                    }
                    if let (Some(stretch), false) = (&stranded, open) {
                        spoke = spoke
                            .with_stretch(stretch.clone())
                            .map_err(|e| e.to_string())?;
                    }
                    passages.push(spoke);
                }
            }
            if !request.traverses_verified_portals() {
                continue;
            }
            let mut upper = crossing_bounds[index];
            if let Clearance::Stated(stated) = portal.clearance {
                upper = upper.min(stated);
            }
            // A width the request states bounds even an opening's void.
            if let Some(stated) = request.stated_clear_width(id) {
                upper = upper.min(stated);
            }
            let (proven, untried) = proofs.ask(|| {
                Ok(match mid_points[index] {
                    Some((_, mid))
                        if portal.clearance.admits(required)
                            && required <= upper
                            && !portal.contested.contains(&true) =>
                    {
                        let ends: Vec<Option<Point2>> = (0..2)
                            .map(|slot| match &portal.sides[slot] {
                                Some(_) => landings[index][slot],
                                None => Some(mid),
                            })
                            .collect();
                        match (ends[0], ends[1]) {
                            (Some(start), Some(end)) => {
                                let mut local = portal.corridor.clone();
                                for side in portal.sides.iter().flatten() {
                                    let ground = &grounds[side.floor];
                                    local = subtract(&local, &ground.swings_but(Some(id))?)?;
                                    local = join(&local, &ground.past(id)?)?;
                                }
                                proofs.sweeps(&local, 1)
                                    && stands(&local, &[start, mid, end], radius)
                            }
                            _ => false,
                        }
                    }
                    _ => false,
                })
            })?;
            crossings.push((index, (proven, untried), upper));
        }

        // Surfaces touching surfaces, or across a gap within the surface
        // gap: the points within the gap of both surfaces are floor too,
        // less what any obstacle occupies there.
        for &(a, b, bridged) in &touches {
            let (first, second) = (&floors[a], &floors[b]);
            let (proven, untried) = proofs.ask(|| {
                Ok(match (hubs[a], hubs[b]) {
                    // Nothing shows that a room opens onto the slab beyond its
                    // edge: the walk is proven only without leaving the room.
                    (Some(from), Some(to)) if first.solid != second.solid => {
                        let domain = intersect(&grounds[a].free, &grounds[b].free)?;
                        level_apart(first, second)
                            <= step.map_or(LANDING_REACH, |step| step + ON_SURFACE)
                            && proofs.walks(&domain, from, to, radius)
                    }
                    (Some(from), Some(to))
                        if step.is_some()
                            || !first.solid
                            || level_with(first, (second.z0, second.base, second.z0)) =>
                    {
                        let mut domain = join(&grounds[a].free, &grounds[b].free)?;
                        if bridged {
                            domain = join(
                                &domain,
                                &bridge(first, second, &grounds[a], &grounds[b], gap)?,
                            )?;
                        }
                        proofs.walks(&domain, from, to, radius)
                    }
                    _ => false,
                })
            })?;
            // Why two floors are not joined for certain, in words that name
            // each slab once however many rooms stand on it.
            let room = |slab: &Floor| {
                message!(
                    "no portal shows whether a room opens onto {slab} beyond it",
                    slab = slab.id
                )
            };
            let doubt = match (first.solid, second.solid) {
                (true, true)
                    if step.is_none()
                        && !level_with(first, (second.z0, second.base, second.z0)) =>
                {
                    Some(message!(
                        "the floors of {id} and {second} lie {second_2:.6} m apart",
                        id = first.id,
                        second = second.id,
                        second_2 = level_apart(first, second)
                    ))
                }
                (true, false) => Some(room(first)),
                (false, true) => Some(room(second)),
                _ => None,
            };
            let (one, other) = (&parts[a], &parts[b]);
            for (i, j) in one.shared(other) {
                let hubs = i == one.hub_piece() && j == other.hub_piece();
                let (proven, untried) = (proven && hubs, untried && hubs);
                let mut touch = passage(
                    &first.id,
                    one.name(&first.id, i),
                    other.name(&second.id, j),
                    None,
                    if proven { required } else { 0.0 },
                    UNBOUNDED,
                    locator!(
                        "{touch}:{id}<->{id_2}:sweep={unproven}{step_text}",
                        touch = if bridged {
                            format!("gap<={gap:.6}")
                        } else {
                            "touch".to_owned()
                        },
                        id = first.id,
                        id_2 = second.id,
                        unproven = if proven { "proven" } else { "unproven" },
                        step_text = step_text(first, second)
                    ),
                )?;
                if let Some(step) = step_between(first, second)? {
                    touch = touch.with_step(step);
                }
                if let (false, Some(doubt)) = (proven, &doubt) {
                    touch = touch.with_doubt(doubt.clone());
                }
                if untried {
                    touch = touch.with_untried_walk(budget);
                }
                passages.push(touch);
            }
        }

        for (a, b) in stepped {
            let (first, second) = (&floors[a], &floors[b]);
            let Some(step) = step_between(first, second)? else {
                continue;
            };
            for one in parts[a].names(&first.id) {
                for other in parts[b].names(&second.id) {
                    let blocked = passage(
                        &first.id,
                        one.clone(),
                        other,
                        None,
                        0.0,
                        0.0,
                        locator!(
                            "step:{id}<->{id_2}{step_text}",
                            id = first.id,
                            id_2 = second.id,
                            step_text = step_text(first, second)
                        ),
                    )?;
                    passages.push(blocked.with_step(step.clone()));
                }
            }
        }

        // Whatever an undecided surface may join, without a width bound.
        for &(index, at) in &may_touch {
            let (surface, floor) = (&undecided[index], &floors[at]);
            // A body stepping off it stands at its edge, within the gap.
            for piece in parts[at].meeting(&floor.id, || {
                let t = crate::free_space::tolerance().map_err(|error| error.to_string())?;
                planar::morphology(
                    &region_of(&surface.plan)?,
                    Morphology::DilateOuter,
                    gap + MARGIN,
                    t,
                )
                .map_err(overlay_error("undecided surface"))
            })? {
                passages.push(passage(
                    &floor.id,
                    parts[at].name(&floor.id, piece),
                    surface_region(&surface.id),
                    None,
                    0.0,
                    UNBOUNDED,
                    locator!(
                        "undecided-surface:{id}<->{id_2}",
                        id = floor.id,
                        id_2 = surface.id
                    ),
                )?);
            }
        }
        for &(i, j) in &may_meet {
            let (first, second) = (&undecided[i], &undecided[j]);
            passages.push(passage(
                &first.id,
                surface_region(&first.id),
                surface_region(&second.id),
                None,
                0.0,
                UNBOUNDED,
                locator!(
                    "undecided-surface:{id}<->{id_2}",
                    id = first.id,
                    id_2 = second.id
                ),
            )?);
        }

        // Floor too narrow for the body between the pieces of one surface.
        for ((floor, ground), split) in floors.iter().zip(&grounds).zip(&parts) {
            for (a, b, stretch) in split.stretches(floor, ground, radius)? {
                // Reported in model coordinates (#372).
                let [x, y, z] = self
                    .geometry
                    .local_origin(&floor.id.source)
                    .point_to_model(stretch.at());
                let locator = locator!(
                    "stretch:{id}:{limit}:at={x:.4},{y:.4},{z:.4}",
                    id = floor.id,
                    limit = stretch.limit().as_str(),
                    x,
                    y,
                    z
                );
                passages.push(
                    passage(
                        &floor.id,
                        split.name(&floor.id, a),
                        split.name(&floor.id, b),
                        None,
                        0.0,
                        required - 2.0 * MARGIN,
                        locator,
                    )?
                    .with_stretch(stretch)
                    .map_err(|e| e.to_string())?,
                );
            }
        }

        // Portal faces touching anything but their own side, and faces a
        // body may pass between over a split surface without standing
        // wholly on it.
        //
        // On or beside a slab a body stands across surfaces, so a face is
        // reached from every one its zone meets, and two faces whose zones
        // meet where a body may stand are joined.
        let slabbed: Vec<bool> = leads
            .iter()
            .map(|lead| {
                leads.iter().enumerate().any(|(at, other)| {
                    other == lead
                        && match at.checked_sub(floors.len()) {
                            None => floors[at].solid,
                            Some(open) => !undecided[open].is_volume(),
                        }
                })
            })
            .collect();
        let mut zones: Vec<Option<(Region, Plan)>> = Vec::with_capacity(halves.len());
        let mut beside: Vec<BTreeSet<usize>> = Vec::with_capacity(halves.len());
        for (index, slot, half) in &halves {
            let frame = &portals[*index].frame;
            if !slabbed.contains(&true) {
                zones.push(None);
                beside.push(BTreeSet::new());
                continue;
            }
            let swings: Vec<Polygon> = grounds
                .iter()
                .flat_map(|ground| ground.swing_of(&frame.id))
                .cloned()
                .collect();
            // On its own side of the mid-line: a body centred across it
            // stands in the portal's other half.
            let far = frame.half + 2.0 * REACH + swung(&swings, frame) + 2.0 * radius;
            let own = polygon(vec![
                frame.point(frame.u0 - far, 0.0),
                frame.point(frame.u1 + far, 0.0),
                frame.point(frame.u1 + far, if *slot == 0 { -far } else { far }),
                frame.point(frame.u0 - far, if *slot == 0 { -far } else { far }),
            ]);
            let zone = Parts::zone(Some(half), &swings, radius)?;
            let plan = intersect(
                &plan_of(&zone),
                &Plan::of(&own.into_iter().collect::<Vec<_>>()),
            )?;
            let zone = region_of(&plan)?;
            let mut near = BTreeSet::new();
            for (at, floor) in floors.iter().enumerate() {
                if slabbed[at]
                    && floor.z0 < frame.z1
                    && floor.top > frame.z0
                    && within(&plan, &floor.footprint, MARGIN)?
                {
                    near.insert(at);
                }
            }
            for (at, surface) in undecided.iter().enumerate() {
                if slabbed[floors.len() + at]
                    && surface.may_join_portal(frame)
                    && within(&plan, &surface.plan, MARGIN)?
                {
                    near.insert(floors.len() + at);
                }
            }
            zones.push(Some((zone, plan)));
            beside.push(near);
        }
        let mut linked: BTreeSet<(String, String)> = BTreeSet::new();
        let mut faces: Vec<[Faced; 2]> = portals
            .iter()
            .map(|portal| {
                [0, 1].map(|slot| Faced {
                    floors: portal.sides[slot].iter().map(|side| side.floor).collect(),
                    more: portal.contested[slot] || !portal.may_open[slot].is_empty(),
                })
            })
            .collect();
        for (((index, slot, half), beside), zone) in halves.iter().zip(&beside).zip(&zones) {
            let portal = &portals[*index];
            let own = portal.sides[*slot].as_ref().map(|side| side.floor);
            // A side a step too far off the sill may not be what the portal
            // opens onto: any floor in reach near the sill may be. So may a
            // slab beginning so near its face that a body steps over the
            // stretch between, whatever lies in it.
            let frame = &portal.frame;
            let at_sill = |floor: &Floor| {
                step.is_some_and(|step| (floor.z0 - frame.z0).abs() <= step + ON_SURFACE)
            };
            let missed = step.is_some() && own.is_none_or(|own| !at_sill(&floors[own]));
            let sign = if *slot == 0 { -1.0 } else { 1.0 };
            let front = frame.point(0.0, sign * frame.half);
            for (other, floor) in floors.iter().enumerate() {
                if Some(other) == own || floor.z0 >= frame.z1 || floor.top <= frame.z0 {
                    continue;
                }
                let ahead = entry(&floor.footprint, front, frame.normal * sign, REACH)
                    .filter(|gap| at_sill(floor) && (missed || floor.solid && *gap <= radius));
                if !(ahead.is_some()
                    || parts[other].grouped() && beside.contains(&other)
                    || touching(half, &floor.footprint)?)
                {
                    continue;
                }
                let face = face_region(&portal.frame.id, *slot);
                faces[*index][*slot].floors.push(other);
                let swing = grounds[other].swing_of(&portal.frame.id);
                let zone = || match zone {
                    Some((zone, _)) => Ok(zone.clone()),
                    None => Parts::zone(Some(half), swing, radius),
                };
                let mut met = parts[other].meeting(&floor.id, zone)?;
                if let Some(gap) = ahead {
                    let strip = |far: f64| frame.band((sign * far).min(0.0), (sign * far).max(0.0));
                    let strip = union(strip(frame.half + gap).into_iter().collect())?;
                    let more = parts[other]
                        .meeting(&floor.id, || Parts::zone(Some(&strip), swing, radius))?;
                    met.extend(more);
                    met.sort_unstable();
                    met.dedup();
                }
                for piece in met {
                    let name = parts[other].name(&floor.id, piece);
                    if linked.insert((name.clone(), face.clone())) {
                        passages.push(passage(
                            &portal.frame.id,
                            name.clone(),
                            face.clone(),
                            None,
                            0.0,
                            UNBOUNDED,
                            locator!("touch:{name}<->{face}", name, face),
                        )?);
                    }
                }
            }
        }
        for ((index, slot, half), beside) in halves.iter().zip(&beside) {
            let portal = &portals[*index];
            for (at, surface) in undecided.iter().enumerate() {
                let joins = portal.may_open[*slot].contains(&at)
                    || beside.contains(&(floors.len() + at))
                    || (surface.may_join_portal(&portal.frame) && touching(half, &surface.plan)?);
                if !joins {
                    continue;
                }
                faces[*index][*slot].more = true;
                let face = face_region(&portal.frame.id, *slot);
                passages.push(passage(
                    &portal.frame.id,
                    surface_region(&surface.id),
                    face.clone(),
                    None,
                    0.0,
                    UNBOUNDED,
                    locator!("undecided-surface:{id}<->{face}", id = surface.id, face),
                )?);
            }
        }
        for (i, (a_index, a_slot, a_half)) in halves.iter().enumerate() {
            for (j, (b_index, b_slot, b_half)) in halves.iter().enumerate().skip(i + 1) {
                let (a, b) = (&portals[*a_index], &portals[*b_index]);
                if a_index == b_index || a.frame.z0 >= b.frame.z1 || b.frame.z0 >= a.frame.z1 {
                    continue;
                }
                let near = match (&a.sides[*a_slot], &b.sides[*b_slot]) {
                    (Some(first), Some(second)) if first.floor == second.floor => {
                        parts[first.floor].faces_near(|| own_zone(i), || own_zone(j))?
                    }
                    // Read from the decided surfaces alone, a contested face
                    // may open onto the floor the other one does.
                    _ if matches!(
                        (&a.nearest[*a_slot], &b.nearest[*b_slot]),
                        (Some(first), Some(second)) if first.floor == second.floor
                    ) =>
                    {
                        true
                    }
                    _ => match (&zones[i], &zones[j]) {
                        (Some((one, one_plan)), Some((other, other_plan)))
                            if within(one_plan, other_plan, 0.0)? =>
                        {
                            let t = crate::free_space::tolerance()
                                .map_err(|error| error.to_string())?;
                            let both = planar::intersection(one, other, t)
                                .map_err(overlay_error("portal zone"))?;
                            let leads_of = |near: &BTreeSet<usize>| -> BTreeSet<usize> {
                                near.iter().map(|at| leads[*at]).collect()
                            };
                            let mut meet = false;
                            for lead in leads_of(&beside[i]).intersection(&leads_of(&beside[j])) {
                                meet |= match through.get(lead) {
                                    None => !both.is_empty(),
                                    Some(through) => !planar::intersection(&both, through, t)
                                        .map_err(overlay_error("portal zone"))?
                                        .is_empty(),
                                };
                            }
                            meet
                        }
                        _ => false,
                    },
                };
                if !near && !touching(a_half, b_half)? {
                    continue;
                }
                faces[*a_index][*a_slot].more = true;
                faces[*b_index][*b_slot].more = true;
                let (first, second) = (
                    face_region(&a.frame.id, *a_slot),
                    face_region(&b.frame.id, *b_slot),
                );
                if linked.insert((first.clone(), second.clone())) {
                    passages.push(passage(
                        &a.frame.id,
                        first.clone(),
                        second.clone(),
                        None,
                        0.0,
                        UNBOUNDED,
                        locator!("touch:{first}<->{second}", first, second),
                    )?);
                }
            }
        }

        // Crossings, once it is known which floors each face opens onto.
        for (index, (proven, untried), mut upper) in crossings {
            let portal = &portals[index];
            let (frame, id) = (&portal.frame, &portal.frame.id);
            let across = Faced::across(&faces[index], &floors);
            if step.is_some_and(|step| Faced::parted(&faces[index], &floors, frame.z0, step)) {
                upper = 0.0;
            }
            let mut crossing = passage(
                id,
                face_region(id, 0),
                face_region(id, 1),
                Some(id.clone()),
                if proven { required } else { 0.0 },
                upper,
                locator!(
                    "crossing:{id}:mid-line-width<={crossing_bounds:.6}:clearance={label}:\
                     sweep={unproven}{step_text}",
                    id,
                    crossing_bounds = crossing_bounds[index],
                    label = portal.clearance.label(),
                    unproven = if proven { "proven" } else { "unproven" },
                    step_text =
                        across.map_or_else(String::new, |(one, other)| step_text(one, other))
                ),
            )?;
            if untried {
                crossing = crossing.with_untried_walk(budget);
            }
            if let Some((one, other)) = across
                && let Some(step) = step_between(one, other)?
            {
                crossing = crossing.with_step(step);
            }
            for side in portal.sides.iter().flatten() {
                if let Some(doubt) = sill_doubt(frame, &floors[side.floor], side.gap, (gap, step)) {
                    crossing = crossing.with_doubt(doubt);
                }
            }
            passages.push(crossing);
        }

        // Vertical connectors: a measured climb or ride between two hubs,
        // or a possible passage between every pair the connector may join.
        let above: Vec<ObjectId> = request
            .obstacles()
            .iter()
            .filter(|object| {
                request.surfaces().binary_search(object).is_err()
                    && request.entrances().binary_search(object).is_err()
            })
            .cloned()
            .collect();
        let scene = Scene {
            proofs: &proofs,
            floors: &floors,
            grounds: &grounds,
            hubs: &hubs,
            obstacles: &above,
            radius,
            band,
            undecided: &undecided,
            selected: request.obstacles(),
        };
        for (connector, joined, may_join) in &connected {
            let measured = self.climbs(connector, joined, &scene)?;
            // Where a body steps onto the connector: within its reach of the
            // box around it.
            let exits: Vec<Vec<usize>> = joined
                .iter()
                .map(|at| {
                    let mut met = parts[*at].meeting(&floors[*at].id, || {
                        self.connector_zone(connector.object(), radius)
                    })?;
                    let hub = parts[*at].hub_piece();
                    if parts[*at].grouped() && hubs[*at].is_some() && !met.contains(&hub) {
                        // A measured climb is proven to and from the hub.
                        met.push(hub);
                    }
                    Ok::<_, String>(met)
                })
                .collect::<Result<_, _>>()?;
            // Off one piece of a floor and back onto another.
            for (at, met) in joined.iter().zip(&exits) {
                if !parts[*at].grouped() {
                    continue;
                }
                for (i, a) in met.iter().enumerate() {
                    for b in &met[i + 1..] {
                        let id = &floors[*at].id;
                        passages.push(
                            passage(
                                connector.object(),
                                parts[*at].name(id, *a),
                                parts[*at].name(id, *b),
                                None,
                                0.0,
                                UNBOUNDED,
                                locator!(
                                    "connector:{kind}:{object}:beside:{id}",
                                    kind = connector.kind().as_str(),
                                    object = connector.object(),
                                    id
                                ),
                            )?
                            .with_connector((*connector).clone())
                            .map_err(|e| e.to_string())?,
                        );
                    }
                }
            }
            // An undecided surface the connector may meet joins every other
            // surface it may.
            for (i, first) in may_join.iter().enumerate() {
                let others = may_join[i + 1..]
                    .iter()
                    .map(|index| surface_region(&undecided[*index].id))
                    .chain(joined.iter().zip(&exits).flat_map(|(at, met)| {
                        met.iter()
                            .map(|piece| parts[*at].name(&floors[*at].id, *piece))
                    }));
                for other in others {
                    let id = &undecided[*first].id;
                    passages.push(
                        passage(
                            connector.object(),
                            surface_region(id),
                            other.clone(),
                            None,
                            0.0,
                            UNBOUNDED,
                            locator!(
                                "connector:{kind}:{object}:undecided-surface:{id}<->{other}",
                                kind = connector.kind().as_str(),
                                object = connector.object(),
                                id,
                                other
                            ),
                        )?
                        .with_connector((*connector).clone())
                        .map_err(|e| e.to_string())?,
                    );
                }
            }
            for (i, a) in joined.iter().enumerate() {
                for (j, b) in joined.iter().enumerate().skip(i + 1) {
                    let found = measured
                        .iter()
                        .find(|climb| climb.pair == (*a, *b) || climb.pair == (*b, *a));
                    let (lower, upper, note) = found.map_or_else(
                        || (0.0, UNBOUNDED, "climb=unmeasured".to_owned()),
                        |climb| (climb.lower, climb.upper, climb.note.clone()),
                    );
                    let hubs = (parts[*a].hub_piece(), parts[*b].hub_piece());
                    let pairs = exits[i]
                        .iter()
                        .flat_map(|p| exits[j].iter().map(move |q| (*p, *q)));
                    for (p, q) in pairs {
                        let (first, second) = (&floors[*a].id, &floors[*b].id);
                        let mut climb = passage(
                            connector.object(),
                            parts[*a].name(first, p),
                            parts[*b].name(second, q),
                            None,
                            if (p, q) == hubs { lower } else { 0.0 },
                            upper,
                            locator!(
                                "connector:{kind}:{object}:{first}<->{second}:{note}",
                                kind = connector.kind().as_str(),
                                object = connector.object(),
                                first,
                                second,
                                note
                            ),
                        )?
                        .with_connector((*connector).clone())
                        .map_err(|e| e.to_string())?;
                        if (p, q) == hubs && found.is_some_and(|climb| climb.untried) {
                            climb = climb.with_untried_walk(budget);
                        }
                        passages.push(climb);
                    }
                }
            }
        }

        let band_text = band.map_or_else(
            || "own-height".to_owned(),
            |band| format!("{:.6}..{:.6}", band.lower_metres(), band.upper_metres()),
        );
        let possible: Vec<ObjectId> = possible.into_iter().collect();
        // An undecided surface that may obstruct is named as a surface.
        let unmeasured: Vec<ObjectId> = possible
            .iter()
            .filter(|id| undecided.iter().all(|surface| surface.id != **id))
            .cloned()
            .collect();
        let shapeless: Vec<ObjectId> = request
            .obstacles()
            .iter()
            .filter(|object| {
                request.surfaces().binary_search(object).is_err()
                    && request.entrances().binary_search(object).is_err()
                    && self.geometry.is_shapeless(object)
            })
            .cloned()
            .collect();
        let evidence = self.evidence(locator!(
            "axiolid:walkability:complete:surfaces={surfaces}:entrances={entrances}:\
             obstacles={obstacles}:connectors={connectors}:swept={swept_doors}:\
             width={required:.6}:band={band_text}:\
             portals-traversed={traverses_verified_portals}{locator}{within_bounds}{without_shape}",
            surfaces = request.surfaces().len(),
            entrances = request.entrances().len(),
            obstacles = request.obstacles().len(),
            connectors = request.connectors().len(),
            swept_doors = request.swept_doors().len(),
            required,
            band_text,
            traverses_verified_portals = request.traverses_verified_portals(),
            locator = undecided::locator(&undecided),
            within_bounds = crate::free_space::within_bounds(&unmeasured),
            without_shape = crate::free_space::without_shape(&shapeless)
        ));
        WalkabilitySnapshot::try_new(request.clone(), regions, passages, evidence)
            .and_then(|snapshot| snapshot.with_possible_obstacles(possible))
            .and_then(|snapshot| {
                snapshot.with_undecided_surfaces(
                    undecided
                        .into_iter()
                        .map(|surface| (surface.id, surface.reason)),
                )
            })
            .map_err(|e| e.to_string())
    }

    /// The passages a connector is measured to give: for a stair or ramp,
    /// the climb between the surfaces its landings stand on; for a lift,
    /// the ride between every two surfaces whose hubs its car holds.
    #[allow(clippy::too_many_lines)]
    fn climbs(
        &self,
        connector: &VerticalConnector,
        joined: &[usize],
        scene: &Scene<'_>,
    ) -> Result<Vec<Climbed>, String> {
        if connector.kind() == VerticalConnectorKind::Lift {
            return self.rides(connector.object(), joined, scene);
        }
        let Ok(climb) = crate::connector::measure(&self.geometry, connector) else {
            return Ok(Vec::new());
        };
        let Scene {
            floors,
            grounds,
            hubs,
            radius,
            ..
        } = *scene;
        let required = 2.0 * radius;
        let landings = [climb.landing(0, radius), climb.landing(1, radius)];
        // Every joined floor holding the landing at its level: a room and the
        // slab it stands on may both do.
        let holding = |end: usize| -> Vec<usize> {
            joined
                .iter()
                .copied()
                .filter(|index| {
                    let floor = &floors[*index];
                    (floor.z0 - climb.ends[end].z).abs() <= LANDING_REACH
                        && contains(&floor.footprint, landings[end])
                })
                .collect()
        };
        let on = |end: usize| -> Option<usize> {
            // An undecided surface may hold the landing as well.
            let z = climb.ends[end].z;
            if scene.undecided.iter().any(|surface| {
                surface.may_lie(z, z, LANDING_REACH) && contains(&surface.plan, landings[end])
            }) {
                return None;
            }
            let held = holding(end);
            let rooms: Vec<usize> = held
                .iter()
                .copied()
                .filter(|at| !floors[*at].solid)
                .collect();
            match (rooms.as_slice(), held.as_slice()) {
                ([single], _) | ([], [single]) => Some(*single),
                _ => None,
            }
        };
        let (Some(below), Some(above)) = (on(0), on(1)) else {
            return Ok(Vec::new());
        };
        if below == above {
            return Ok(Vec::new());
        }
        let height = scene
            .band
            .map_or(floors[below].top - floors[below].z0, |band| {
                band.upper_metres()
            });
        let passable = climb.passable(
            &self.geometry,
            scene
                .obstacles
                .iter()
                .filter(|object| *object != connector.object())
                .cloned(),
            required,
            height,
        );
        let (swept, untried) = scene.proofs.ask(|| {
            Ok(match (hubs[below], hubs[above]) {
                (Some(from), Some(to)) => {
                    let proofs = scene.proofs;
                    proofs.walks(&grounds[below].free, from, landings[0], radius)
                        && proofs.walks(&grounds[above].free, landings[1], to, radius)
                }
                _ => false,
            })
        })?;
        // A slab or an undecided surface over the flight may lower its
        // headroom. The flight's own body often reaches into the slab it
        // ends at, so neither refuses the climb, only keeps it from being
        // proven.
        let hanging: Vec<ObjectId> = scene
            .undecided
            .iter()
            .filter(|surface| surface.may_obstruct())
            .map(|surface| &surface.id)
            .chain(
                floors
                    .iter()
                    .filter(|floor| floor.solid)
                    .map(|floor| &floor.id),
            )
            .filter(|id| scene.selected.binary_search(id).is_ok())
            .cloned()
            .collect();
        let clear = hanging.is_empty()
            || climb.passable(&self.geometry, hanging, required, height) == Passable::Proven;
        let (lower, upper, state) = match &passable {
            Passable::Refused(_) => (0.0, 0.0, "refused"),
            Passable::Proven if swept && clear => (climb.width.0, climb.width.1, "proven"),
            _ => (0.0, climb.width.1, "unproven"),
        };
        let note = |state: &str, swept: bool| {
            format!(
                "climb={state}:rise={:.6}:width={:.6}..{:.6}:sweep={}",
                climb.rise(),
                climb.width.0,
                climb.width.1,
                if swept { "proven" } else { "unproven" }
            )
        };
        let mut found = vec![Climbed {
            pair: (below, above),
            lower,
            upper,
            untried: untried && clear && passable == Passable::Proven,
            note: note(state, swept),
        }];
        // The same flight joins whatever else holds its landings, no wider.
        for a in holding(0) {
            for b in holding(1) {
                if a != b && (a, b) != (below, above) {
                    let state = if state == "refused" {
                        state
                    } else {
                        "unproven"
                    };
                    found.push(Climbed {
                        pair: (a, b),
                        lower: 0.0,
                        upper,
                        untried: false,
                        note: note(state, false),
                    });
                }
            }
        }
        Ok(found)
    }

    /// The rides a lift gives: between two surfaces within its height range
    /// when the body standing at the first one's hub lies inside the lift's
    /// plan (exact bodies only), and walks from there on the second surface
    /// to its hub.
    fn rides(
        &self,
        lift: &ObjectId,
        joined: &[usize],
        scene: &Scene<'_>,
    ) -> Result<Vec<Climbed>, String> {
        let Scene {
            floors,
            grounds,
            hubs,
            radius,
            ..
        } = *scene;
        if self.geometry.is_tessellated(lift) {
            return Ok(Vec::new());
        }
        let mesh = crate::walkable::body(&self.geometry, lift, "lift")?;
        let Some((low, high)) = self.geometry.enclosing_extent(lift) else {
            return Ok(Vec::new());
        };
        let car = union(crate::planar::projected_polygons(
            &crate::geometry::triangles(mesh),
        ))?;
        let mut rides = Vec::new();
        for (i, a) in joined.iter().enumerate() {
            for b in joined.iter().skip(i + 1) {
                let served = |index: usize| {
                    floors[index].z0 >= low[2] - LANDING_REACH && floors[index].z0 < high[2]
                };
                if !served(*a) || !served(*b) {
                    continue;
                }
                let (proven, untried) = scene.proofs.ask(|| {
                    Ok(match (hubs[*a], hubs[*b]) {
                        (Some(from), Some(to)) => {
                            stands(&car, &[from], radius)
                                && scene.proofs.walks(&grounds[*b].free, from, to, radius)
                        }
                        _ => false,
                    })
                })?;
                if proven {
                    rides.push(Climbed {
                        pair: (*a, *b),
                        lower: 2.0 * radius,
                        upper: UNBOUNDED,
                        untried: false,
                        note: "ride=proven".to_owned(),
                    });
                } else if untried {
                    rides.push(Climbed {
                        pair: (*a, *b),
                        lower: 0.0,
                        upper: UNBOUNDED,
                        untried,
                        note: "climb=unmeasured".to_owned(),
                    });
                }
            }
        }
        Ok(rides)
    }

    /// Where a body centred on a floor may step onto a connector: within
    /// [`REACH`], and its own radius, of the box around it.
    fn connector_zone(&self, connector: &ObjectId, radius: f64) -> Result<Region, String> {
        let extent = self.geometry.enclosing_extent(connector).ok_or_else(|| {
            message!(
                "vertical connector {connector} has an empty mesh or an invalid chord deviation",
                connector
            )
        })?;
        morphed(
            &region_of(&plan_rectangle(&extent)?)?,
            Morphology::DilateOuter,
            REACH + radius + MARGIN,
            "connector zone",
        )
    }

    /// The undecided surfaces a vertical connector may join, by where their
    /// floor may lie.
    fn may_join(
        &self,
        connector: &VerticalConnector,
        undecided: &[Undecided],
    ) -> Result<Vec<usize>, String> {
        if undecided.is_empty() {
            return Ok(Vec::new());
        }
        let object = connector.object();
        let extent = self.geometry.enclosing_extent(object).ok_or_else(|| {
            message!(
                "vertical connector {object} has an empty mesh or an invalid chord deviation",
                object
            )
        })?;
        Ok(undecided
            .iter()
            .enumerate()
            .filter(|(_, surface)| {
                surface.may_lie(extent.0[2], extent.1[2], REACH)
                    && plan_gap(&surface.bounds(), &extent) <= REACH + ON_SURFACE
            })
            .map(|(index, _)| index)
            .collect())
    }

    /// The surfaces a vertical connector may join: floors within [`REACH`]
    /// of its height range and plan.
    fn joined(
        &self,
        connector: &VerticalConnector,
        floors: &[Floor],
    ) -> Result<Vec<usize>, String> {
        let object = connector.object();
        crate::walkable::body(&self.geometry, object, "vertical connector")?;
        let extent = self.geometry.enclosing_extent(object).ok_or_else(|| {
            message!(
                "vertical connector {object} has an empty mesh or an invalid chord deviation",
                object
            )
        })?;
        Ok(floors
            .iter()
            .enumerate()
            .filter(|(_, floor)| {
                floor.z0 >= extent.0[2] - REACH
                    && floor.z0 <= extent.1[2] + REACH
                    && plan_gap(&floor.bounds, &extent) <= REACH + ON_SURFACE
            })
            .map(|(index, _)| index)
            .collect())
    }
}

/// What the slabs `decks` occupy in the band `lo < z < hi` over `area`
/// (#531). One whose top lies in the band may be stood on there instead, so
/// it is only a possible blocker; one reaching through the band's upper end
/// surely blocks it, and so does one whose top lies above `reach`, where no
/// step takes the body. A top level with `lo`, a room's floor on the slab,
/// does not reach into the band.
///
/// # Errors
///
/// When a band footprint cannot be computed.
fn hanging<'d, 'g: 'd>(
    decks: impl Iterator<Item = &'d (usize, Obstacle<'g>)>,
    floors: &[Floor],
    area: &Bounds2,
    (lo, hi): (f64, f64),
    reach: f64,
) -> Result<Vec<Blocker>, String> {
    let mut found = Vec::new();
    for (index, deck) in decks {
        for mut blocker in obstructions(std::slice::from_ref(deck), area, lo, hi)? {
            let top = floors[*index].z0;
            blocker.possible = top < hi - ON_SURFACE && top <= reach;
            found.push(blocker);
        }
    }
    Ok(found)
}

/// Whether a disc of `radius` provably stays inside `domain` along `path`.
/// Where the overlay refuses to build the proof there is none, and the walk
/// is open; it takes no other passage with it.
fn stands(domain: &Plan, path: &[Point2], radius: f64) -> bool {
    sweep_inside(domain, path, radius).unwrap_or(false)
}

/// Whether a walk of a disc of `radius` between two points of `domain` is
/// proven, as [`stands`].
fn walks(domain: &Plan, from: Point2, to: Point2, radius: f64) -> bool {
    witness(domain, from, to, radius).is_ok_and(|path| path.is_some())
}

/// The steps the proofs of one snapshot may take together, as metric routing
/// counts its walks': one edge of a free region compared with a sweep, or
/// one pair of vertices with one edge in a visibility graph, whatever was
/// kept (#552). A level of 120 spaces took under 1 % of it.
const PROOF_STEPS: u64 = 4_000_000_000;

/// The work of one snapshot's proofs.
struct Proofs {
    taken: Cell<u64>,
    budget: u64,
    /// Whether a proof was left untried since last asked.
    cut: Cell<bool>,
}

impl Proofs {
    fn new(budget: u64) -> Self {
        Self {
            taken: Cell::new(0),
            budget,
            cut: Cell::new(false),
        }
    }

    /// Counts `steps`; whether they were left. Where not, the proof about to
    /// take them is not tried.
    fn take(&self, steps: u64) -> bool {
        self.taken.set(self.taken.get().saturating_add(steps));
        let left = self.taken.get() <= self.budget;
        if !left {
            self.cut.set(true);
        }
        left
    }

    fn sweeps(&self, domain: &Plan, sweeps: u64) -> bool {
        self.take((domain.edges() as u64).saturating_mul(sweeps * SWEEP_STEPS))
    }

    /// Counts a domain's erosion and a visibility graph over it.
    fn map(&self, domain: &Plan) -> bool {
        let edges = domain.edges() as u64;
        self.take(
            edges
                .saturating_mul(EROSION_STEPS)
                .saturating_add(edges.saturating_pow(3)),
        )
    }

    /// [`walks`], or `false` past the budget.
    fn walks(&self, domain: &Plan, from: Point2, to: Point2, radius: f64) -> bool {
        self.sweeps(domain, 2) && self.map(domain) && walks(domain, from, to, radius)
    }

    /// What `prove` proves, and whether it was left untried for the budget.
    fn ask(&self, prove: impl FnOnce() -> Result<bool, String>) -> Result<(bool, bool), String> {
        self.cut.set(false);
        let proven = prove()?;
        Ok((proven, !proven && self.cut.take()))
    }
}

/// How far apart the levels of two floors lie, in metres.
fn level_apart(first: &Floor, second: &Floor) -> f64 {
    (first.z0 - second.z0).abs()
}

/// The floors a portal's face opens onto, its side first.
struct Faced {
    floors: Vec<usize>,
    /// Whether a body may come to it from anything else: an undecided
    /// surface or another portal's face.
    more: bool,
}

impl Faced {
    /// The two floors a portal's faces open onto first.
    fn across<'f>(faces: &[Self; 2], floors: &'f [Floor]) -> Option<(&'f Floor, &'f Floor)> {
        let [one, other] = faces;
        Some((
            &floors[*one.floors.first()?],
            &floors[*other.floors.first()?],
        ))
    }

    /// Whether no step of at most `step` takes a body from any floor on one
    /// side to any on the other: neither straight across, where a floor runs
    /// on through the doorway, nor over the `sill`.
    fn parted(faces: &[Self; 2], floors: &[Floor], sill: f64, step: f64) -> bool {
        let [one, other] = faces;
        let near = |a: f64, b: f64| (a - b).abs() <= step + ON_SURFACE;
        !one.more
            && !other.more
            && !one.floors.is_empty()
            && !other.floors.is_empty()
            && one.floors.iter().all(|a| {
                other.floors.iter().all(|b| {
                    let (a, b) = (floors[*a].z0, floors[*b].z0);
                    !(near(a, b) || near(a, sill) && near(sill, b))
                })
            })
    }
}

/// How far the polygons of a portal's own swing reach from its centre.
fn swung(swings: &[Polygon], frame: &PortalFrame) -> f64 {
    swings
        .iter()
        .flat_map(|swing| &swing.outer.points)
        .map(|point| (*point - frame.centre).length())
        .fold(0.0, f64::max)
}

/// The step between two floors, `None` where they lie level.
fn step_between(first: &Floor, second: &Floor) -> Result<Option<WalkableRise>, String> {
    let height = level_apart(first, second);
    if height <= ON_SURFACE || first.id == second.id {
        return Ok(None);
    }
    WalkableRise::try_new([first.id.clone(), second.id.clone()], height)
        .map(Some)
        .map_err(|error| error.to_string())
}

/// The locator suffix stating the step between two floors; empty where they
/// lie level.
fn step_text(first: &Floor, second: &Floor) -> String {
    let height = level_apart(first, second);
    if height <= ON_SURFACE {
        String::new()
    } else {
        format!(":step={height:.6}")
    }
}

/// Whether a walk between a floor and something else at `level`, whose body
/// spans `low..high`, is one the snapshot may prove.
///
/// A room's height bounds what it joins, as it always did. A slab's does
/// not: its headroom reaches far above it. It joins what lies at its level
/// (within the landings' rounding) or what its own body overlaps in height:
/// another slab, as two did before their tops were read, or a sill sunk into
/// it. Anything further off stays possible.
fn level_with(floor: &Floor, (level, low, high): (f64, f64, f64)) -> bool {
    !floor.solid
        || (floor.z0 - level).abs() <= LANDING_REACH
        || (floor.base < high - ON_SURFACE && low < floor.z0 - ON_SURFACE)
}

/// Why a portal does not open for certain onto the slab `floor` beginning
/// `off` before its face: its sill lies off the slab's level
/// ([`level_with`]), or off any floor by more than the stated `step`, or
/// nothing carries a body over the stretch between,
/// which only a stated surface gap (`joined`) bridges. A room needs neither:
/// it states the space in front of the portal, floor included.
fn sill_doubt(
    frame: &PortalFrame,
    floor: &Floor,
    off: f64,
    (joined, step): (f64, Option<f64>),
) -> Option<String> {
    let off_level = step.map_or_else(
        || !level_with(floor, (frame.z0, frame.z0, frame.z0 + 2.0 * ON_SURFACE)),
        |step| (floor.z0 - frame.z0).abs() > step + ON_SURFACE,
    );
    if off_level {
        return Some(message!(
            "the sill of {frame} lies {z0:.6} m off the floor of {floor}",
            frame = frame.id,
            z0 = (frame.z0 - floor.z0).abs(),
            floor = floor.id
        ));
    }
    (floor.solid && off > joined + LANDING_REACH).then(|| {
        message!(
            "{floor} begins {off:.6} m from the face of {frame}",
            floor = floor.id,
            off,
            frame = frame.id
        )
    })
}

/// What the undecided surfaces leave open about a portal's faces, given
/// its nearest decided sides: per face, whether one may lie before the
/// side, and which it may open onto.
///
/// The probe a side is found with meets an undecided surface's enclosing
/// plan no later than the surface itself, so one entered after the nearest
/// decided side cannot take its place. A slab never takes a room's place,
/// and a room always takes a slab's. Where steps are `limited`, the nearest
/// side may lie a step too far off for the portal, so any in reach may be
/// what it opens onto.
fn contests(
    frame: &PortalFrame,
    sides: &[Option<Side>; 2],
    (floors, limited): (&[Floor], bool),
    undecided: &[Undecided],
) -> ([bool; 2], [Vec<usize>; 2]) {
    let mut contested = [false; 2];
    let mut may_open = [Vec::new(), Vec::new()];
    for (index, surface) in undecided.iter().enumerate() {
        if !surface.may_join_portal(frame) {
            continue;
        }
        for (slot, sign) in [-1.0, 1.0].into_iter().enumerate() {
            let face = frame.point(0.0, sign * frame.half);
            let Some(gap) = entry(&surface.plan, face, frame.normal * sign, REACH) else {
                continue;
            };
            let nearer = |side: &Side| gap <= side.gap + ON_SURFACE;
            let takes = sides[slot].as_ref().is_none_or(|side| {
                match (surface.is_volume(), floors[side.floor].solid) {
                    (true, true) => true,
                    (false, false) => false,
                    _ => nearer(side),
                }
            });
            contested[slot] |= takes;
            if takes || limited || sides[slot].as_ref().is_none_or(nearer) {
                may_open[slot].push(index);
            }
        }
    }
    (contested, may_open)
}

crate::content::measured_content!(
    AxiolidWalkabilityService,
    |service| service.geometry,
    service.geometry.state(
        "walkability",
        Some(&service.source),
        Some(axioval_engine::ContentDigest::of(&(
            service.facts.digest_by(PortalFacts::looked_up),
            service.volumes.digest_looked_up()
        )))
    )
);

impl WalkabilityService for AxiolidWalkabilityService {
    fn content(&self) -> Option<&dyn axioval_engine::MeasuredContent> {
        Some(self)
    }

    fn snapshot(
        &self,
        request: &WalkabilityRequest,
    ) -> Result<WalkabilitySnapshot, WalkabilityError> {
        self.build(request, PROOF_STEPS).map_err(unavailable)
    }
}

#[cfg(test)]
mod budget_tests {
    use axiolid_overlay::Region;

    use super::{Morphology, morphed, united};
    use crate::planar::budget::{DISC_PAIRS, OVERLAY_PAIRS};
    use crate::planar::{crowded_polygons, slivers};

    /// A footprint, an obstacle union and a disc morphology of a surface
    /// past their budgets are refused by name before they are built (#432).
    #[test]
    fn surfaces_past_their_budgets_are_refused_by_name() {
        let t = crate::free_space::tolerance().unwrap();
        let refused = united(&slivers(), t).unwrap_err();
        assert!(
            refused.ends_with(&format!("past the overlay budget of {OVERLAY_PAIRS} pairs")),
            "{refused}"
        );
        let crowded = Region::new(crowded_polygons(), t).unwrap();
        for kind in [
            Morphology::ErodeOuter,
            Morphology::ErodeInner,
            Morphology::DilateInner,
            Morphology::DilateOuter,
        ] {
            let refused = morphed(&crowded, kind, 0.4, "possible pieces").unwrap_err();
            assert!(
                refused.starts_with("possible pieces: ")
                    && refused.ends_with(&format!(
                        "past the disc morphology budget of {DISC_PAIRS} pairs"
                    )),
                "{refused}"
            );
        }
    }
}

#[cfg(test)]
mod proof_tests {
    use super::*;

    fn id(local: &str) -> ObjectId {
        ObjectId::new(SourceId::new("cad", "m").unwrap(), local).unwrap()
    }

    fn cuboid([x0, y0, z0]: [f64; 3], [x1, y1, z1]: [f64; 3]) -> TriMesh {
        let points = [z0, z1]
            .iter()
            .flat_map(|z| {
                [[x0, y0], [x1, y0], [x1, y1], [x0, y1]]
                    .map(|[x, y]| axiolid_core::Point3::new(x, y, *z))
            })
            .collect();
        TriMesh::new(
            points,
            vec![
                0, 2, 1, 0, 3, 2, 4, 5, 6, 4, 6, 7, 0, 1, 5, 0, 5, 4, 1, 2, 6, 1, 6, 5, 2, 3, 7, 2,
                7, 6, 3, 0, 4, 3, 4, 7,
            ],
        )
    }

    /// A corridor 2 m wide with `rooms` rooms along it, each behind a door
    /// 1 m wide and stated clear, and pillars standing in the corridor.
    fn hall(rooms: u32) -> (AxiolidWalkabilityService, WalkabilityRequest) {
        let long = 4.0 * f64::from(rooms);
        let mut geometry =
            AxiolidGeometry::new().with_mesh(id("hall"), cuboid([0.0; 3], [long, 2.0, 3.0]));
        let (mut surfaces, mut doors, mut pillars) = (vec![id("hall")], Vec::new(), Vec::new());
        for room in 0..rooms {
            let x = 4.0 * f64::from(room);
            let names = ["room", "door", "pillar"].map(|name| id(&format!("{name}{room:02}")));
            let [space, door, pillar] = names;
            geometry = geometry
                .with_mesh(
                    space.clone(),
                    cuboid([x + 0.1, 2.2, 0.0], [x + 3.9, 6.0, 3.0]),
                )
                .with_mesh(
                    door.clone(),
                    cuboid([x + 1.0, 2.0, 0.0], [x + 2.0, 2.2, 2.1]),
                )
                .with_mesh(
                    pillar.clone(),
                    cuboid([x + 2.8, 0.8, 0.0], [x + 3.0, 1.0, 3.0]),
                );
            surfaces.push(space);
            doors.push(door);
            pillars.push(pillar);
        }
        let service = doors.iter().fold(
            AxiolidWalkabilityService::new(geometry, SourceId::new("cad", "m").unwrap()),
            |service, door| service.with_clear_width(door.clone(), 1.0),
        );
        let service = surfaces
            .iter()
            .cloned()
            .fold(service, AxiolidWalkabilityService::with_volume);
        let band = LengthInterval::try_new(0.02, 2.0).unwrap();
        let request =
            WalkabilityRequest::try_new(surfaces, doors, pillars, 0.7, Some(band), true, false)
                .unwrap();
        (service, request)
    }

    /// Past the budget no walk is proven, and that passage says why; what no
    /// body passes, and what was proven before, is as without a budget.
    #[test]
    fn walks_past_the_budget_are_left_open_and_everything_else_stands() {
        let (service, request) = hall(6);
        let whole = service.build(&request, PROOF_STEPS).unwrap();
        let proven = |snapshot: &WalkabilitySnapshot| {
            snapshot
                .passages()
                .iter()
                .filter(|passage| passage.clear_width().lower_metres() > 0.0)
                .count()
        };
        // Two spokes and a crossing for each door.
        assert_eq!(proven(&whole), 18);
        assert!(whole.passages().iter().all(|one| one.doubt().is_none()));
        let mut counts = Vec::new();
        for budget in [0, 3_000, 6_000, 12_000, 20_000, 1_000_000_000] {
            let held = service.build(&request, budget).unwrap();
            assert_eq!(held, service.build(&request, budget).unwrap());
            assert_eq!(held.passages().len(), whole.passages().len());
            for (one, other) in held.passages().iter().zip(whole.passages()) {
                assert_eq!(one.endpoints(), other.endpoints());
                let (width, full) = (one.clear_width(), other.clear_width());
                assert_eq!(
                    width.upper_metres().to_bits(),
                    full.upper_metres().to_bits()
                );
                if width != full {
                    assert!(width.lower_metres() <= 0.0 && one.is_untried());
                    assert!(one.doubt().unwrap().contains("walking budget"));
                }
            }
            counts.push(proven(&held));
        }
        assert!(counts.is_sorted(), "{counts:?}");
        assert_eq!((counts[0], counts[5]), (0, 18), "{counts:?}");
        assert!(
            counts.iter().any(|count| 0 < *count && *count < 18),
            "{counts:?}"
        );
    }

    /// Every walk from the hub over the kept map is proven where a walk
    /// searched for alone is, and not elsewhere (#552).
    #[test]
    fn walks_over_the_kept_map_are_proven_as_each_alone() {
        let proofs = Proofs::new(u64::MAX);
        let (mut found, mut missed) = (0, 0);
        for gap in [0.69, 0.72] {
            // Baffles from alternate sides, each leaving `gap`.
            let mut free = union(
                polygon(vec![
                    Point2::new(0.0, 0.0),
                    Point2::new(12.0, 0.0),
                    Point2::new(12.0, 3.0),
                    Point2::new(0.0, 3.0),
                ])
                .into_iter()
                .collect(),
            )
            .unwrap();
            for baffle in 1..5_u32 {
                let x = 2.4 * f64::from(baffle);
                let (low, high) = if baffle % 2 == 0 {
                    (0.0, 3.0 - gap)
                } else {
                    (gap, 3.0)
                };
                let wall = polygon(vec![
                    Point2::new(x, low),
                    Point2::new(x + 0.1, low),
                    Point2::new(x + 0.1, high),
                    Point2::new(x, high),
                ]);
                free = subtract(&free, &union(wall.into_iter().collect()).unwrap()).unwrap();
            }
            let ground = Ground {
                plain: free.clone(),
                wide: free.clone(),
                cuts: Plan::empty(),
                free: free.clone(),
                tracks: OnceCell::new(),
                raw: Plan::empty(),
                sure: Vec::new(),
                swings: Vec::new(),
            };
            let hub = Point2::new(0.8, 1.5);
            for step in 0..7_u32 {
                let point = Point2::new(0.4 + 1.8 * f64::from(step), 1.5);
                let kept = ground
                    .reaches(&id("door"), (hub, point), 0.35, &proofs)
                    .unwrap();
                assert_eq!(kept, walks(&free, hub, point, 0.35), "{gap} {point:?}");
                found += usize::from(kept);
                missed += usize::from(!kept);
            }
        }
        assert!(found >= 5 && missed >= 5, "{found} {missed}");
    }
}
