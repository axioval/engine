//! Walkable surfaces whose floor is not known exactly (#514).
//!
//! A surface is read as a volume a body walks in: its floor is its
//! underside, which must be one horizontal plane of an exact closed body.
//! One that is a tessellation, whose underside steps (a room with a step, a
//! slab over a recess) or that was not measured but is bounded is an
//! [`Undecided`] surface: the snapshot is built without it, and everything a
//! body could do on it stays possible.
//!
//! # Bounds
//!
//! - **Plan.** [`Undecided::plan`] holds the true body's plan. A tessellated
//!   body's boundary lies within the deviation `d` of its mesh, and every
//!   vertical line meeting the body meets its boundary, so its plan lies in
//!   the mesh's plan grown by `d`. Where that region is not computed, the
//!   box around the enclosing extent holds it.
//! - **Elevations.** The body lies between `bottom` and `top`. The floor of a
//!   declared volume lies at one of its downward faces, within `d`; that of
//!   any other surface (a slab is walked on top) anywhere in the body.
//! - **What it joins.** A volume joins what overlaps its height range, as an
//!   exact surface does. Any other surface may be stood upon, so its range
//!   reaches a body's height above its top.
//!
//! Each connection an exact reading of the surface could give is therefore
//! among the possible ones, so a route absent from the possible graph does
//! not exist however the surface is walked; and no definite passage uses it.
//! It is walkable without any obstacle subtracted: only the possible graph
//! reads it, where that can only add routes.

use axiolid_mesh::audit_mesh;
use axioval_ir::ObjectId;

use crate::geometry::{AxiolidGeometry, Extent, Triangle, triangles};
use crate::planar::{Morphology, projected_polygons};
use crate::walkable::{
    Blocker, Bounds2, Floor, ON_SURFACE, Plan, PortalFrame, REACH, band_footprint,
    bounded_obstacles, plan_gap, plan_rectangle, tolerance, union,
};

use super::{morphed, region_of};

/// A selected surface whose floor is not known exactly.
pub(super) struct Undecided {
    pub(super) id: ObjectId,
    /// Why its floor is not known.
    pub(super) reason: String,
    /// A region holding the body's plan.
    pub(super) plan: Plan,
    /// An extent holding the body.
    pub(super) extent: Extent,
    /// Elevations its floor lies between.
    pub(super) level: (f64, f64),
    /// The height range within which it joins other surfaces and portals.
    span: (f64, f64),
    /// Whether it is a declared volume, which obstructs nothing.
    volume: bool,
    /// Whether its mesh is its exact closed body.
    exact: bool,
}

/// A selected surface as the snapshot reads it.
pub(super) enum Surface {
    Decided(Floor),
    Undecided(Box<Undecided>),
}

/// Reads the surface `id`: its exact floor, else what bounds it. A body of
/// `radius` up to `stand` high is to walk on it.
///
/// # Errors
///
/// When nothing bounds the surface: it has no body, was not described, or
/// was not measured and the host bounds it by nothing.
pub(super) fn surface(
    geometry: &AxiolidGeometry,
    id: &ObjectId,
    volume: bool,
    stand: f64,
    radius: f64,
) -> Result<Surface, String> {
    let reason = match crate::walkable::floor(geometry, id) {
        Ok(floor) => return Ok(Surface::Decided(floor)),
        Err(reason) => reason,
    };
    let (plan, extent, level, exact) = if let Some(mesh) = geometry.mesh(id) {
        let Some(mut extent) = geometry.enclosing_extent(id) else {
            return Err(reason);
        };
        if let Some(bounds) = geometry.vertical_bounds(id) {
            extent.0[2] = bounds.bottom.0;
            extent.1[2] = bounds.top.1;
        }
        let deviation = geometry
            .fidelity(id)
            .map_err(|error| error.to_string())?
            .deviation_metres();
        let closed = audit_mesh(mesh, tolerance()?).is_closed_two_manifold();
        let faces = triangles(mesh);
        // An open mesh may miss part of the body's plan; its box does not.
        let plan = if closed {
            plan_within(&faces, deviation).ok()
        } else {
            None
        };
        let plan = match plan {
            Some(plan) => plan,
            None => plan_rectangle(&extent)?,
        };
        // A body wider than the deviation stands nowhere on the sliver at
        // the volume's edge where the deviation hides the downward faces.
        let level = (volume && closed && deviation < radius)
            .then(|| downward(&faces))
            .flatten()
            .map_or((extent.0[2], extent.1[2]), |(low, high)| {
                (
                    (low - deviation).max(extent.0[2]),
                    (high + deviation).min(extent.1[2]),
                )
            });
        (plan, extent, level, closed && deviation == 0.0)
    } else {
        let (_, bounded) = bounded_obstacles(geometry, [id]).map_err(|_| reason.clone())?;
        let Some(bound) = bounded.first() else {
            return Err(reason);
        };
        let extent = bound.extent;
        let plan = bound.footprint(extent.0[2] - 1.0, extent.1[2] + 1.0)?;
        (plan, extent, (extent.0[2], extent.1[2]), false)
    };
    let top = if volume {
        extent.1[2]
    } else {
        extent.1[2] + stand.max(REACH)
    };
    Ok(Surface::Undecided(Box::new(Undecided {
        id: id.clone(),
        reason,
        plan,
        extent,
        level,
        span: (extent.0[2], top),
        volume,
        exact,
    })))
}

/// The plan of `faces` grown by `deviation`.
fn plan_within(faces: &[Triangle], deviation: f64) -> Result<Plan, String> {
    let plan = union(projected_polygons(faces))?;
    if deviation <= 0.0 {
        return Ok(plan);
    }
    let grown = morphed(
        &region_of(&plan)?,
        Morphology::DilateOuter,
        deviation,
        "undecided surface",
    )?;
    Ok(Plan::of(grown.polygons()))
}

/// The elevations the downward faces of a closed mesh span; `None` when
/// which way its faces look cannot be told.
fn downward(faces: &[Triangle]) -> Option<(f64, f64)> {
    let origin = faces.first()?[0];
    let volume: f64 = faces
        .iter()
        .map(|[a, b, c]| (*a - origin).dot((*b - origin).cross(*c - origin)))
        .sum();
    if volume == 0.0 {
        return None;
    }
    faces
        .iter()
        .filter(|[a, b, c]| (*b - *a).cross(*c - *a).z * volume.signum() < 0.0)
        .flatten()
        .map(|point| point.z)
        .fold(None, |range, z| {
            let (low, high) = range.unwrap_or((z, z));
            Some((f64::min(low, z), f64::max(high, z)))
        })
}

impl Undecided {
    pub(super) fn bounds(&self) -> Bounds2 {
        let (min, max) = self.extent;
        ([min[0], min[1]], [max[0], max[1]])
    }

    /// Whether it may join a surface or portal between `low` and `high`.
    fn overlaps(&self, low: f64, high: f64) -> bool {
        low < self.span.1 - ON_SURFACE && self.span.0 < high - ON_SURFACE
    }

    pub(super) fn may_join(&self, floor: &Floor) -> bool {
        self.overlaps(floor.z0, floor.top)
    }

    pub(super) fn may_join_other(&self, other: &Self) -> bool {
        self.overlaps(other.span.0, other.span.1)
    }

    pub(super) fn may_join_portal(&self, frame: &PortalFrame) -> bool {
        self.overlaps(frame.z0, frame.z1)
    }

    /// Whether an exact reading could take it for a portal's side: its
    /// height range overlaps the portal's, not only what stands on it.
    pub(super) fn may_hold(&self, frame: &PortalFrame) -> bool {
        self.extent.0[2] < frame.z1 && self.extent.1[2] > frame.z0 + ON_SURFACE
    }

    /// Whether its floor may lie within `reach` of the range `low..high`.
    pub(super) fn may_lie(&self, low: f64, high: f64, reach: f64) -> bool {
        self.level.0 <= high + reach && self.level.1 >= low - reach
    }

    /// Whether its body, where it is not a volume, may obstruct what is
    /// walked below it or beside it.
    pub(super) fn may_obstruct(&self) -> bool {
        !self.volume
    }

    /// What it may occupy in the open band `lo < z < hi` over `area`: a
    /// possible blocker, never a sure one, since a body may also stand on
    /// it there.
    fn blocker(
        &self,
        geometry: &AxiolidGeometry,
        area: &Bounds2,
        lo: f64,
        hi: f64,
    ) -> Option<Blocker> {
        if !self.may_obstruct()
            || plan_gap(area, &self.extent) > ON_SURFACE
            || self.extent.1[2] <= lo + ON_SURFACE
            || self.extent.0[2] >= hi - ON_SURFACE
        {
            return None;
        }
        let exact = self
            .exact
            .then(|| geometry.mesh(&self.id))
            .flatten()
            .and_then(|mesh| band_footprint(&self.id, mesh, lo, hi).ok());
        let plan = exact.unwrap_or_else(|| self.plan.clone());
        (!plan.is_empty()).then(|| Blocker {
            id: self.id.clone(),
            plan,
            bottom: self.extent.0[2],
            possible: true,
        })
    }
}

/// The possible blockers among `surfaces` in the band `lo < z < hi` over
/// `area`, those the request also selects as obstacles (`selected`).
pub(super) fn blockers(
    geometry: &AxiolidGeometry,
    surfaces: &[Undecided],
    selected: impl Fn(&ObjectId) -> bool,
    area: &Bounds2,
    lo: f64,
    hi: f64,
) -> Vec<Blocker> {
    surfaces
        .iter()
        .filter(|surface| selected(&surface.id))
        .filter_map(|surface| surface.blocker(geometry, area, lo, hi))
        .collect()
}

/// The locator suffix naming the undecided surfaces; empty when none.
pub(super) fn locator(surfaces: &[Undecided]) -> String {
    if surfaces.is_empty() {
        return String::new();
    }
    let named: Vec<String> = surfaces.iter().map(|s| s.id.to_string()).collect();
    format!(":undecided-surfaces={}", named.join(","))
}
