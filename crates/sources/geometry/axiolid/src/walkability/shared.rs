//! Possible pieces of surfaces lying on or beside a slab (#530).
//!
//! A slab is walked on top, so the rooms standing on it, the slabs beside it
//! and the slab itself share their floor: a body may stand partly on one and
//! partly on another. They are split together.
//!
//! # Bound
//!
//! Let the members of a group be every surface joined, directly or through
//! others, to one slab. A body centred on a decided member keeps its disc
//! inside the members' union `U` and, whatever member's level it stands at,
//! clear of what every obstacle surely occupies in the band common to all
//! levels, of every inscribed swing standing on all of them, and, unless it
//! passes a portal, of the portals standing on a slab. Its centre therefore
//! lies in `U` less those, eroded by its radius. The pieces are a region
//! holding that one (the union closed by [`CLOSING`], eroded from outside by
//! the radius less `MARGIN`), so the body moves from one piece to another
//! only through a portal's half, a portal's own swing, a connector or an
//! undecided surface, each of which is joined to every piece it may reach.
//! An undecided member counts as floor all over.

use axiolid_core::Point2;
use axiolid_overlay::{Polygon, Region};

use crate::planar::Morphology;
use crate::walkable::{
    Bounds2, Floor, MARGIN, Obstacle, Plan, contains, join, obstructions, region_bounds, subtract,
    union, within,
};

use super::undecided::Undecided;
use super::{Ground, Parts, Split, joined_all, morphed, plan_of, region_of, split_region};

/// How far the union of the members is grown and shrunk again, so that
/// floors sharing an edge up to rounding and the overlay's snapping do not
/// come apart along it.
const CLOSING: f64 = MARGIN / 2.0;

/// The surfaces one group is made of.
pub(super) struct Members<'s> {
    pub(super) floors: &'s [Floor],
    pub(super) grounds: &'s [Ground],
    pub(super) undecided: &'s [Undecided],
    /// The members among `floors` and `undecided`, by index.
    pub(super) decided: Vec<usize>,
    pub(super) open: Vec<usize>,
}

/// Which surfaces belong together: the floors, then the undecided surfaces,
/// each with the lead of its group by the pairs that touch.
pub(super) fn leads(
    (floors, undecided): (usize, usize),
    touches: &[(usize, usize)],
    may_touch: &[(usize, usize)],
    may_meet: &[(usize, usize)],
) -> Vec<usize> {
    let mut root: Vec<usize> = (0..floors + undecided).collect();
    let find = |root: &[usize], mut at: usize| {
        while root[at] != at {
            at = root[at];
        }
        at
    };
    let pairs = touches
        .iter()
        .copied()
        .chain(may_touch.iter().map(|&(open, at)| (at, floors + open)))
        .chain(may_meet.iter().map(|&(a, b)| (floors + a, floors + b)));
    for (a, b) in pairs {
        let (a, b) = (find(&root, a), find(&root, b));
        root[a.max(b)] = a.min(b);
    }
    (0..root.len()).map(|at| find(&root, at)).collect()
}

/// The groups by `leads` holding a decided slab, each by its lead.
pub(super) fn groups<'s>(
    floors: &'s [Floor],
    grounds: &'s [Ground],
    undecided: &'s [Undecided],
    leads: &[usize],
) -> Vec<(usize, Members<'s>)> {
    let mut found = Vec::new();
    for lead in 0..leads.len() {
        let decided: Vec<usize> = (0..floors.len()).filter(|at| leads[*at] == lead).collect();
        if decided.iter().any(|at| floors[*at].solid) {
            let open = (0..undecided.len())
                .filter(|at| leads[floors.len() + at] == lead)
                .collect();
            let members = Members {
                floors,
                grounds,
                undecided,
                decided,
                open,
            };
            found.push((lead, members));
        }
    }
    found
}

/// A group split into its possible pieces.
pub(super) struct Shared {
    /// The parts of each decided member, in order.
    pub(super) parts: Vec<Parts>,
    /// Where a body may stand whatever portals it stands in: as the pieces,
    /// with the portals' own floor. A body between two portals' zones
    /// stands here.
    pub(super) through: Region,
}

/// Splits a group, `strips` holding the portals' floor. `None` where a
/// member's hub lies in no piece (rounded out of it), so nothing is
/// separated.
///
/// # Errors
///
/// When a boolean or a disc morphology fails or passes its budget.
pub(super) fn split(
    members: &Members<'_>,
    obstacles: (&[Obstacle<'_>], &[(usize, Obstacle<'_>)]),
    hubs: &[Option<Point2>],
    (radius, gap, depth): (f64, f64, f64),
    band: (f64, f64),
    strips: &Plan,
) -> Result<Option<Shared>, String> {
    let shrunk = radius - MARGIN;
    if shrunk <= 0.0 {
        return Ok(None);
    }
    let floors = || members.decided.iter().map(|at| &members.floors[*at]);
    let grounds = || members.decided.iter().map(|at| &members.grounds[*at]);
    // The gap between two floors is walkable, from outside.
    let reaching = |plan: &Plan| -> Result<Plan, String> {
        if gap <= 0.0 {
            return Ok(plan.clone());
        }
        let grown = morphed(
            &region_of(plan)?,
            Morphology::DilateOuter,
            gap,
            "surface gap",
        )?;
        Ok(plan_of(&grown))
    };
    let mut floor = Plan::empty();
    let mut uncut = strips.clone();
    for (surface, ground) in floors().zip(grounds()) {
        let own = subtract(&surface.footprint, &ground.cuts)?;
        floor = join(&floor, &reaching(&own)?)?;
        uncut = join(&uncut, &reaching(&surface.footprint)?)?;
    }
    // Swings and obstacles met at whatever level the body stands.
    let mut taken = common(members, obstacles, depth, band)?;
    for (door, inner, _) in grounds().next().map_or(&[][..], |g| &g.swings[..]) {
        if grounds().all(|ground| ground.swings.iter().any(|(swung, ..)| swung == door)) {
            taken = join(&taken, &union(inner.clone())?)?;
        }
    }
    let mut open = Plan::empty();
    for at in &members.open {
        open = join(&open, &reaching(&members.undecided[*at].plan)?)?;
    }
    let eroded = |floor: &Plan| -> Result<Region, String> {
        let closed = morphed(
            &region_of(&join(floor, &open)?)?,
            Morphology::DilateOuter,
            CLOSING,
            "possible pieces",
        )?;
        morphed(
            &closed,
            Morphology::ErodeOuter,
            shrunk + CLOSING,
            "possible pieces",
        )
    };
    let pieces = split_region(&eroded(&subtract(&floor, &taken)?)?)?;
    let bare = split_region(&eroded(&floor)?)?;
    let plans: Vec<Plan> = pieces.iter().map(plan_of).collect();
    let mut parts = Vec::with_capacity(members.decided.len());
    for at in &members.decided {
        let surface = &members.floors[*at];
        let mut keys = Vec::new();
        for (key, plan) in plans.iter().enumerate() {
            if within(plan, &surface.footprint, MARGIN)? {
                keys.push(key);
            }
        }
        let hub = match hubs[*at] {
            None => 0,
            Some(point) => match keys.iter().position(|key| contains(&plans[*key], point)) {
                Some(index) => index,
                None => return Ok(None),
            },
        };
        parts.push(Parts::Split(Box::new(Split {
            pieces: keys.iter().map(|key| pieces[*key].clone()).collect(),
            hub,
            components: vec![None; keys.len()],
            standing: None,
            bare: bare.clone(),
            keys: Some(keys),
        })));
    }
    Ok(Some(Shared {
        parts,
        through: eroded(&subtract(&uncut, &taken)?)?,
    }))
}

/// What the obstacles surely occupy in the band common to every member's
/// level, less what is tolerated within `depth` of any member's
/// boundary. A slab selected as an obstacle counts where it is no member:
/// nobody walks from a member onto it, so it hangs over them.
fn common(
    members: &Members<'_>,
    (obstacles, decks): (&[Obstacle<'_>], &[(usize, Obstacle<'_>)]),
    depth: f64,
    band: (f64, f64),
) -> Result<Plan, String> {
    // An undecided member's floor lies anywhere between its bounds; counted
    // as the decided ones, it separates no more than its exact reading does.
    let levels = || {
        let decided = members.decided.iter().map(|at| {
            let level = members.floors[*at].z0;
            (level, level)
        });
        let open = members.open.iter().map(|at| members.undecided[*at].level);
        decided.chain(open)
    };
    let lo = levels().map(|level| level.1).fold(f64::MIN, f64::max) + band.0;
    let hi = levels().map(|level| level.0).fold(f64::MAX, f64::min) + band.1;
    if lo >= hi {
        return Ok(Plan::empty());
    }
    let mut area: Option<Bounds2> = None;
    for at in &members.decided {
        let own = members.floors[*at].bounds;
        area = Some(area.map_or(own, |all| {
            (
                [all.0[0].min(own.0[0]), all.0[1].min(own.0[1])],
                [all.1[0].max(own.1[0]), all.1[1].max(own.1[1])],
            )
        }));
    }
    let Some(area) = area else {
        return Ok(Plan::empty());
    };
    let mut found = obstructions(obstacles, &area, lo, hi)?;
    for (index, deck) in decks {
        if !members.decided.contains(index) {
            found.extend(obstructions(std::slice::from_ref(deck), &area, lo, hi)?);
        }
    }
    let mut taken = joined_all(found.iter().map(|blocker| &blocker.plan))?;
    if depth > 0.0 && region_bounds(&taken).is_some() {
        for at in &members.decided {
            let footprint = &members.floors[*at].footprint;
            let beyond = morphed(
                &region_of(footprint)?,
                Morphology::ErodeInner,
                depth,
                "obstruction depth",
            )?;
            taken = subtract(&taken, &subtract(footprint, &plan_of(&beyond))?)?;
        }
    }
    Ok(taken)
}

/// The plan of the portals standing on the slab `floor`, which a body passes
/// only as portals; empty for a volume, which ends at the wall.
pub(super) fn cuts(floor: &Floor, frames: &[crate::walkable::PortalFrame]) -> Result<Plan, String> {
    if !floor.solid {
        return Ok(Plan::empty());
    }
    let standing: Vec<Polygon> = frames
        .iter()
        .filter(|frame| floor.z0 < frame.z1 && floor.top > frame.z0)
        .filter_map(|frame| frame.band(-frame.half, frame.half))
        .collect();
    union(standing)
}
