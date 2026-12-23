//! The walking surface of a stair in several pieces, and the floor it
//! starts from (#517).
//!
//! A stair of separate treads on stringers has no connected body, so
//! neither which of its faces are walked on nor where its first riser
//! starts can be read as from one body (`flight.rs`). Both are read here,
//! from geometry alone, and refused by name where the reading is not the
//! only one.
//!
//! **Walked on** are the level upward faces of its pieces at least
//! [`WALKABLE`] across at their narrowest. A face narrower than [`EDGE`] is
//! the edge of a stringer, a riser board or a rail, whatever it belongs to;
//! one between the two may be either, and refuses. A landing is walked on
//! like any tread, as it is in one body. A face wholly under a walked-on one
//! within [`STEP`] carries it (a core under its finish, a beam under the
//! treads) and is no step. What then is left over refuses rather than being
//! dropped: a sloped wide face, a piece that is a plate in plan without a
//! level top, two pieces at one elevation, surfaces mostly over each other,
//! and consecutive surfaces farther apart than a step in height or than
//! [`EDGE`] in plan. A tread missed or invented would show as one of those.
//!
//! **The first riser** starts at the floor under the lowest tread: the
//! uppermost slab surface there, or the floor of a space reaching up from
//! it, no more than [`STEP`] below. A lower slab counts only where the upper
//! one leaves it open. Where they disagree, the highest is the one if the
//! stair's foot stands on it ([`stood_on`], #574): nothing of the stair
//! reaches the others, on which it would float, and they lie less than
//! [`STEP`] below, too close for anyone to stand under it. A slab beside the
//! edge of a raised floor, or the floor of the space the raised floor stands
//! in, is such a one. Other floors that disagree refuse. Without any, the
//! elevation of the stair's storey is taken, within the same reach, and the
//! evidence says so.

use std::collections::{BTreeMap, BTreeSet};

use axiolid_inspect::{PlaneTolerance, detect_planes};
use axioval_engine::{
    ElevationInterval, HIGHEST_RISER, RiserClosure, TreadFlight, WalkingSurfaceError,
};
use axioval_ir::ObjectId;

use super::{
    LEVEL_TOLERANCE, Solid, area, clip_convex, connected, coordinate_rounding, counter_clockwise,
    elevations, gradient, height, interval, plan_cross, solid_body, subtract,
};
use crate::geometry::{AxiolidGeometry, Extent, Triangle};

/// The narrowest a face people walk on may be, in metres: well below any
/// going, and wider than the plates and beams treads are carried by.
const WALKABLE: f64 = 0.15;

/// The widest the edge of a stringer, riser board or rail may be, in metres,
/// and the widest gap in plan between one tread and the next.
pub(super) const EDGE: f64 = 0.10;

/// How far a floor may lie from what stands on it or meets it and still be a
/// finish one of the two is modelled without, in metres: a lip people walk
/// over.
pub(super) const FINISH: f64 = 0.02;

/// The highest step anyone takes: a surface farther above another is not the
/// next one, whatever lies between them.
const STEP: f64 = HIGHEST_RISER;

/// The least width, in metres, of an opening in a riser: a narrower one is a
/// joint between pieces, and leaves whether the riser is open unmeasured.
pub(super) const OPENING: f64 = 0.01;

/// The widest angle, in radians, between a triangle and the plane it joins.
const PLANE_ANGLE: f64 = 0.05;

/// How the evidence cites a first riser starting at a stated elevation.
const STOREY: &str = "storey-elevation:";

/// Whether a flight's first riser starts at its storey's stated elevation
/// rather than at a measured floor.
pub(crate) fn starts_at_storey(flight: &TreadFlight) -> bool {
    flight
        .evidence()
        .locator
        .contains(&format!("{FIRST_RISER}{STOREY}"))
}

/// What the evidence of a flight in several pieces adds to its locator
/// before where its first riser starts.
pub(crate) const FIRST_RISER: &str = ":first-riser-from=";

type Plan = [f64; 2];

fn unsupported(message: String) -> WalkingSurfaceError {
    WalkingSurfaceError::Unsupported(message)
}

/// The floors a host states a stair may start from.
#[derive(Clone, Debug, Default)]
pub(crate) struct Floors {
    pub(crate) slabs: BTreeSet<ObjectId>,
    pub(crate) spaces: BTreeSet<ObjectId>,
    /// The stairs and flights another one may lead to.
    pub(crate) stairs: BTreeSet<ObjectId>,
    /// Every storey's known elevation.
    pub(crate) levels: BTreeMap<ObjectId, f64>,
    /// Each stair's storey and that storey's elevation, or why it has none.
    pub(crate) storeys: BTreeMap<ObjectId, (ObjectId, Result<f64, String>)>,
}

/// A stair in several pieces, and what it may stand on.
pub(crate) struct Separate<'a> {
    pub(crate) geometry: &'a AxiolidGeometry,
    pub(crate) floors: &'a Floors,
    /// The piece each triangle belongs to.
    pub(crate) piece: Vec<usize>,
}

/// A walked-on level: its lowest and highest corner and its triangles.
pub(crate) type Level = (f64, f64, Vec<usize>);

impl<'a> Separate<'a> {
    pub(crate) fn new(
        geometry: &'a AxiolidGeometry,
        floors: &'a Floors,
        solid: &Solid<'_>,
    ) -> Self {
        let all: Vec<usize> = (0..solid.soup.len()).collect();
        let mut piece = vec![0; all.len()];
        for (index, members) in connected(solid.mesh, &all).into_iter().enumerate() {
            for member in members {
                piece[member] = index;
            }
        }
        Self {
            geometry,
            floors,
            piece,
        }
    }

    /// The levels of `object` walked on, lowest first.
    pub(crate) fn levels(
        &self,
        object: &ObjectId,
        solid: &Solid<'_>,
        tolerance: f64,
    ) -> Result<Vec<Level>, WalkingSurfaceError> {
        self.outward(object, solid)?;
        let faces = upward(object, solid, &self.piece, tolerance)?;
        // From the top down, a level lying wholly under those kept above it
        // carries them.
        let mut found = faces.levels;
        found.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut levels: Vec<Level> = Vec::new();
        for level in found {
            if !covered(solid, &level.2, &levels, tolerance) {
                levels.push(level);
            }
        }
        levels.reverse();
        // Faces of one piece at one elevation are one level, as in one body.
        let mut merged: Vec<Level> = Vec::with_capacity(levels.len());
        for (low, high, members) in levels {
            match merged.last_mut() {
                Some(last)
                    if low <= last.1 + tolerance
                        && self.piece[last.2[0]] == self.piece[members[0]] =>
                {
                    last.1 = last.1.max(high);
                    last.2.extend(members);
                }
                _ => merged.push((low, high, members)),
            }
        }
        let levels = merged;
        for (across, narrow) in &faces.narrow {
            if !covered(solid, narrow, &levels, tolerance) {
                return Err(unsupported(message!(
                    "{object} is in several pieces, one with a level face {across:.3} m across, which may be a tread or the edge of a stringer",
                    object,
                    across
                )));
            }
        }
        for sloped in &faces.sloped {
            if !covered(solid, sloped, &levels, tolerance) {
                return Err(unsupported(message!(
                    "{object} is in several pieces, one with a wide sloped face looking up, which is no tread",
                    object
                )));
            }
        }
        self.plates(object, solid, &levels, tolerance)?;
        Self::steps(object, solid, &levels, tolerance)?;
        Ok(levels)
    }

    /// Refuses a piece whose faces look inward: which of them look up is
    /// unknown, though the whole's volume is positive.
    fn outward(&self, object: &ObjectId, solid: &Solid<'_>) -> Result<(), WalkingSurfaceError> {
        let mut pieces: BTreeMap<usize, Vec<Triangle>> = BTreeMap::new();
        for (triangle, piece) in solid.soup.iter().zip(&self.piece) {
            pieces.entry(*piece).or_default().push(*triangle);
        }
        if pieces
            .values()
            .any(|soup| crate::face_normals::signed_volume(soup) <= 0.0)
        {
            return Err(unsupported(message!(
                "a piece of {object} faces inward, so which of its faces look up is unknown",
                object
            )));
        }
        Ok(())
    }

    /// Refuses a piece whose upward faces not walked on make a plate in
    /// plan, filling most of what they span, and carry nothing: a tread whose
    /// top is curved or cut into narrow strips. A stringer or rail is narrow,
    /// or bends round a landing and fills little of it, and so does the
    /// rounded edge of a tread.
    fn plates(
        &self,
        object: &ObjectId,
        solid: &Solid<'_>,
        levels: &[Level],
        tolerance: f64,
    ) -> Result<(), WalkingSurfaceError> {
        let walked: BTreeSet<usize> = levels
            .iter()
            .flat_map(|(_, _, members)| members.iter().copied())
            .collect();
        let mut tops: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for (index, triangle) in solid.soup.iter().enumerate() {
            let (cross, bound) = plan_cross(triangle);
            if cross > bound && gradient(triangle) <= 1.0 && !walked.contains(&index) {
                tops.entry(self.piece[index]).or_default().push(index);
            }
        }
        for members in tops.into_values() {
            let points = || members.iter().flat_map(|i| solid.soup[*i].iter());
            let hull = hull(points().map(|p| [p.x, p.y]).collect());
            let filled: f64 = members
                .iter()
                .map(|index| plan_cross(&solid.soup[*index]).0 / 2.0)
                .sum();
            if plan_width(points()) >= EDGE
                && filled >= area(&hull) / 2.0
                && !covered(solid, &members, levels, tolerance)
            {
                return Err(unsupported(message!(
                    "{object} is in several pieces, one a plate without a level top, which may be a tread",
                    object
                )));
            }
        }
        Ok(())
    }

    /// Refuses levels that do not follow each other as steps do.
    fn steps(
        object: &ObjectId,
        solid: &Solid<'_>,
        levels: &[Level],
        tolerance: f64,
    ) -> Result<(), WalkingSurfaceError> {
        for pair in levels.windows(2) {
            let ((low, high, lower), (next, _, upper)) = (&pair[0], &pair[1]);
            if *next <= high + tolerance {
                return Err(unsupported(message!(
                    "{object} has two separate pieces walked on at one elevation ({low:.3} m); their union is not measured",
                    object,
                    low = *low
                )));
            }
            if next - high > STEP {
                return Err(unsupported(message!(
                    "{object} is in several pieces, and the next surface above the one at {high:.3} m lies {high_2:.3} m higher, which is no step",
                    object,
                    high = *high,
                    high_2 = next - high
                )));
            }
            let (below, above) = (plans(solid, lower), plans(solid, upper));
            let shared: f64 = below
                .iter()
                .flat_map(|a| above.iter().map(|b| area(&clip_convex(a.clone(), b))))
                .sum();
            let least = |plans: &[Vec<Plan>]| plans.iter().map(|p| area(p)).sum::<f64>();
            if shared > least(&below).min(least(&above)) / 2.0 {
                return Err(unsupported(message!(
                    "{object} is in several pieces, and its surfaces at {high:.3} m and {next:.3} m lie mostly over each other, so which is the tread is not known",
                    object,
                    high = *high,
                    next = *next
                )));
            }
            if shared == 0.0 && apart(&below, &above) > EDGE {
                return Err(unsupported(message!(
                    "{object} is in several pieces, and its surfaces at {high:.3} m and {next:.3} m lie more than {EDGE} m apart in plan, so they are no two steps of one flight",
                    object,
                    high = *high,
                    next = *next,
                    EDGE
                )));
            }
        }
        Ok(())
    }

    /// The floor the stair starts from under its lowest level, and how the
    /// evidence cites it.
    pub(crate) fn ground(
        &self,
        object: &ObjectId,
        solid: &Solid<'_>,
        (low, high, members): (f64, f64, &[usize]),
    ) -> Result<(ElevationInterval, String), WalkingSurfaceError> {
        let tread = Tread {
            low: low - solid.deviation,
            high: high + solid.deviation,
            plan: plans(solid, members),
        };
        let mut surfaces = Vec::new();
        for slab in &self.floors.slabs {
            self.surfaces(object, slab, true, &tread, &mut surfaces)?;
        }
        let mut found = uppermost(surfaces, &tread.plan);
        let slab = found.iter().map(|surface| surface.high).reduce(f64::max);
        let mut floors = Vec::new();
        for space in &self.floors.spaces {
            self.surfaces(object, space, false, &tread, &mut floors)?;
        }
        // A space whose top lies at or below the slab is the one beneath it;
        // without a slab, a space counts when the tread stands in it.
        found.extend(floors.into_iter().filter(|floor| match slab {
            Some(slab) => floor.ceiling > slab + floor.slack + 1e-6,
            None => floor.ceiling >= tread.high,
        }));
        if let Some(first) = found.first() {
            if let Some(sloped) = found.iter().find(|surface| !surface.level) {
                return Err(unsupported(message!(
                    "{object} is in several pieces, and the floor of {object_2} under its lowest tread slopes, so where its first riser starts is not one elevation",
                    object,
                    object_2 = sloped.object
                )));
            }
            let apart = |a: &Surface, b: &Surface| {
                let slack = a.slack + b.slack;
                b.low - slack > a.high || a.low - slack > b.high
            };
            if let Some(other) = found.iter().find(|other| apart(first, other)) {
                if let Some(floor) = stood_on(solid, &found, apart)? {
                    return Ok(floor);
                }
                return Err(unsupported(message!(
                    "{object} is in several pieces, and more than one floor lies under its lowest tread: {object_2} at {high:.3} m and {object_3} at {high_2:.3} m",
                    object,
                    object_2 = first.object,
                    high = first.high,
                    object_3 = other.object,
                    high_2 = other.high
                )));
            }
            let floor = interval((
                found.iter().map(|s| s.low).fold(f64::INFINITY, f64::min),
                found
                    .iter()
                    .map(|s| s.high)
                    .fold(f64::NEG_INFINITY, f64::max),
            ))?;
            return Ok((floor, locator!("floor:{object}", object = first.object)));
        }
        self.storey(object, &tread)
    }

    /// The elevation of the stair's storey, where it lies a step below.
    fn storey(
        &self,
        object: &ObjectId,
        tread: &Tread,
    ) -> Result<(ElevationInterval, String), WalkingSurfaceError> {
        let unknown = |why: String| {
            unsupported(message!(
                "{object} is in several pieces; its first riser needs the floor it starts from, and no slab or space floor lies under its lowest tread within {STEP} m, while {why}",
                object,
                STEP,
                why
            ))
        };
        match self.floors.storeys.get(object) {
            None => Err(unknown("it is in no one storey".to_owned())),
            Some((storey, Err(why))) => Err(unknown(message!(
                "the elevation of its storey {storey} is unknown: {why}",
                storey,
                why
            ))),
            Some((storey, Ok(elevation)))
                if !(*elevation < tread.low && *elevation >= tread.high - STEP) =>
            {
                Err(unknown(message!(
                    "its storey {storey}, at {elevation:.3} m, is no step below it",
                    storey,
                    elevation = *elevation
                )))
            }
            Some((storey, Ok(elevation))) => Ok((
                interval((*elevation, *elevation))?,
                locator!("{value}{storey}", value = STOREY, storey),
            )),
        }
    }

    /// The surfaces of `floor` (a slab's upward faces, a space's floor) a
    /// step or less under the tread.
    fn surfaces(
        &self,
        object: &ObjectId,
        floor: &ObjectId,
        slab: bool,
        tread: &Tread,
        found: &mut Vec<Surface>,
    ) -> Result<(), WalkingSurfaceError> {
        if floor == object
            || self.geometry.shares_body(object, floor)
            || self.geometry.has_no_body(floor)
        {
            return Ok(());
        }
        let near = |(min, max): &Extent| {
            tread.meets((min, max)) && min[2] <= tread.high && max[2] >= tread.high - STEP
        };
        let what = if slab { "slab" } else { "space" };
        if let Some((_, reason)) = self.geometry.unmeasured_of(floor) {
            if self
                .geometry
                .unmeasured_bound(floor)
                .is_some_and(|boxes| !boxes.iter().any(near))
            {
                return Ok(());
            }
            return Err(WalkingSurfaceError::Unavailable(message!(
                "{object} is in several pieces, and {what} {floor}, which may be the floor its first riser starts from, was not measured: {reason}",
                object,
                what,
                floor,
                reason
            )));
        }
        let extent = self
            .geometry
            .enclosing_extent(floor)
            .ok_or_else(|| WalkingSurfaceError::UnknownObject(floor.clone()))?;
        if !near(&extent) {
            return Ok(());
        }
        let solid = solid_body(self.geometry, floor, true)?;
        for surface in self::surfaces(floor, slab, &solid, &extent, &tread.plan) {
            if slab && extent.0[2] < tread.low && surface.high + surface.slack >= tread.low {
                return Err(unsupported(message!(
                    "{object} is in several pieces, and its lowest tread lies in slab {floor}, not on a floor below it",
                    object,
                    floor
                )));
            }
            if surface.high < tread.low && surface.low >= tread.high - STEP {
                found.push(surface);
            }
        }
        Ok(())
    }

    /// Whether the riser from a lower level to the next one closes the
    /// step, read in front of and under the upper tread along its nosing,
    /// `from` to `to`, over `depth` behind it.
    ///
    /// **Open** when some stretch of the nosing wider than [`OPENING`] sees
    /// through, front to back, between two heights over the lower tread and
    /// under the upper one: no triangle of any piece reaches into that box.
    /// **Closed** when the faces in one vertical plane along the nosing
    /// cover the strip from the lower tread up to the upper one's underside
    /// there. Not measured otherwise.
    ///
    /// Beside it, how far behind the nosing something may close the step, as
    /// the least and greatest distance: the face that closes it, or for one
    /// not measured anything from the first face there on. The lower tread
    /// ends there where that stands on it.
    pub(crate) fn riser(
        &self,
        solid: &Solid<'_>,
        lower: f64,
        (upper, members): (f64, &BTreeSet<usize>),
        (from, to): (Plan, Plan),
        (centre, linear): (Plan, f64),
    ) -> (RiserClosure, Option<(f64, f64)>) {
        let edge = [to[0] - from[0], to[1] - from[1]];
        let length = edge[0].hypot(edge[1]);
        if length <= OPENING {
            return (RiserClosure::NotMeasured, None);
        }
        let along = [edge[0] / length, edge[1] / length];
        let mut behind = [-along[1], along[0]];
        if (centre[0] - from[0]) * behind[0] + (centre[1] - from[1]) * behind[1] < 0.0 {
            behind = [-behind[0], -behind[1]];
        }
        // Along the nosing, behind it, and up.
        let local = |triangle: &Triangle| {
            triangle.map(|p| {
                let (x, y) = (p.x - from[0], p.y - from[1]);
                [
                    x * along[0] + y * along[1],
                    x * behind[0] + y * behind[1],
                    p.z,
                ]
            })
        };
        let depth = members
            .iter()
            .flat_map(|index| local(&solid.soup[*index]))
            .fold(0.0_f64, |depth, p| depth.max(p[1]));
        let upper_piece = members.iter().next().map(|index| self.piece[*index]);
        let mut near = Vec::new();
        for (index, triangle) in solid.soup.iter().enumerate() {
            let corners = clip_box(
                local(triangle).to_vec(),
                [0.0, -EDGE, lower + linear],
                [length, depth, upper - linear],
            );
            if !corners.is_empty() {
                near.push((index, corners));
            }
        }
        if opening(&near, length, (lower + linear, upper - linear), linear) {
            return (RiserClosure::Open, None);
        }
        let mut planes: Vec<f64> = near
            .iter()
            .filter(|(_, corners)| {
                corners
                    .iter()
                    .all(|p| (p[1] - corners[0][1]).abs() <= linear)
            })
            .map(|(_, corners)| corners[0][1])
            .collect();
        planes.sort_by(f64::total_cmp);
        planes.dedup_by(|a, b| *a - *b <= linear);
        for plane in planes {
            // The upper tread's underside over the plane, its top without.
            let underside = solid
                .soup
                .iter()
                .enumerate()
                .filter(|(index, _)| Some(self.piece[*index]) == upper_piece)
                .filter(|(_, triangle)| {
                    let (cross, bound) = plan_cross(triangle);
                    let behind = local(triangle).map(|p| p[1]);
                    cross < -bound
                        && behind.iter().any(|b| *b <= plane + linear)
                        && behind.iter().any(|b| *b >= plane - linear)
                })
                .map(|(_, triangle)| elevations(triangle).0)
                .fold(upper, f64::min);
            if underside <= lower + linear {
                // The upper tread's own piece reaches down to the lower one
                // over the plane: its face there closes the riser.
                if covers(&near, plane, length, (lower, upper), linear) {
                    return (RiserClosure::Closed, Some((plane, plane)));
                }
                continue;
            }
            if covers(&near, plane, length, (lower, underside), linear) {
                return (RiserClosure::Closed, Some((plane, plane)));
            }
        }
        let first = near
            .iter()
            .filter(|(index, _)| Some(self.piece[*index]) != upper_piece)
            .flat_map(|(_, corners)| corners.iter().map(|p| p[1]))
            .reduce(f64::min);
        (
            RiserClosure::NotMeasured,
            first.map(|first| (first, f64::INFINITY)),
        )
    }
}

/// Whether a piece has a sloped face wide enough to walk on, as a ramp's
/// run is.
pub(crate) fn slopes(object: &ObjectId, solid: &Solid<'_>, tolerance: f64) -> bool {
    upward(object, solid, &vec![0; solid.soup.len()], tolerance)
        .is_ok_and(|upward| !upward.sloped.is_empty())
}

/// The wide upward faces of `object`, each of one `piece`: level ones, and
/// those flatter than 45°.
fn upward(
    object: &ObjectId,
    solid: &Solid<'_>,
    piece: &[usize],
    tolerance: f64,
) -> Result<Upward, WalkingSurfaceError> {
    let planes = detect_planes(
        solid.mesh,
        PlaneTolerance {
            distance: tolerance,
            angle: PLANE_ANGLE,
        },
    )
    .map_err(|_| {
        WalkingSurfaceError::Unavailable(message!("the mesh of {object} cannot be read", object))
    })?;
    let mut upward = Upward::default();
    let parted = planes.iter().flat_map(|plane| {
        let mut parts: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for index in &plane.triangles {
            if let Ok(index) = usize::try_from(*index) {
                parts.entry(piece[index]).or_default().push(index);
            }
        }
        parts.into_values().map(move |members| (plane, members))
    });
    for (plane, members) in parted {
        let across = plan_width(members.iter().flat_map(|i| solid.soup[*i].iter()));
        if across < EDGE {
            continue;
        }
        let (low, high) = span(solid, &members);
        if high - low <= tolerance && plane.deviation <= tolerance {
            let (mut up, mut down) = (0_usize, 0_usize);
            for index in &members {
                let (cross, bound) = plan_cross(&solid.soup[*index]);
                up += usize::from(cross > bound);
                down += usize::from(cross < -bound);
            }
            if up == 0 && down > 0 {
                continue;
            }
            if up < members.len() {
                return Err(unsupported(message!(
                    "a horizontal face of {object} is too small to tell whether it faces up",
                    object
                )));
            }
            if across < WALKABLE {
                upward.narrow.push((across, members));
            } else {
                upward.levels.push((low, high, members));
            }
        } else if plane.normal.z > 0.0
            && plane.normal.x.hypot(plane.normal.y) <= plane.normal.z * (1.0 + 1e-9)
        {
            upward.sloped.push(members);
        }
    }
    Ok(upward)
}

/// Whether the clipped faces lying in the vertical plane `at` behind the
/// nosing cover the strip under it between two elevations.
pub(super) fn covers(
    near: &[(usize, Vec<[f64; 3]>)],
    at: f64,
    length: f64,
    (bottom, top): (f64, f64),
    linear: f64,
) -> bool {
    let height = top - bottom;
    let mut rest = vec![vec![
        [0.0, bottom],
        [length, bottom],
        [length, top],
        [0.0, top],
    ]];
    for (_, corners) in near {
        if corners.iter().any(|p| (p[1] - at).abs() > 2.0 * linear) {
            continue;
        }
        let hole = counter_clockwise(corners.iter().map(|p| [p[0], p[2]]).collect());
        if hole.len() < 3 || area(&hole) <= 1e-12 {
            continue;
        }
        rest = rest
            .into_iter()
            .flat_map(|piece| less(piece, &hole))
            .collect();
    }
    let left: f64 = rest.iter().map(|piece| area(piece)).sum();
    left <= 4.0 * linear * (length + height) + 1e-9 * length * height
}

/// Whether some box `OPENING` or more along the nosing, from the front of
/// the clipped volume to its back, holds none of the clipped faces between
/// two of their corners' elevations.
fn opening(
    near: &[(usize, Vec<[f64; 3]>)],
    length: f64,
    (bottom, top): (f64, f64),
    linear: f64,
) -> bool {
    let mut cuts: Vec<f64> = near
        .iter()
        .flat_map(|(_, corners)| corners.iter().map(|p| p[2]))
        .chain([bottom, top])
        .filter(|z| (bottom..=top).contains(z))
        .collect();
    cuts.sort_by(f64::total_cmp);
    cuts.windows(2).any(|pair| {
        let (from, to) = (pair[0], pair[1]);
        if to - from < OPENING {
            return false;
        }
        let mut taken: Vec<(f64, f64)> = near
            .iter()
            .filter_map(|(_, corners)| {
                let inside = clip_box(
                    corners.clone(),
                    [0.0, f64::NEG_INFINITY, from + linear],
                    [length, f64::INFINITY, to - linear],
                );
                inside
                    .iter()
                    .map(|p| p[0])
                    .fold(None, |span: Option<(f64, f64)>, s| {
                        Some(span.map_or((s, s), |(low, high)| (low.min(s), high.max(s))))
                    })
            })
            .collect();
        taken.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut reached = 0.0_f64;
        for (low, high) in taken {
            if low - reached >= OPENING {
                return true;
            }
            reached = reached.max(high);
        }
        length - reached >= OPENING
    })
}

/// A convex polygon in space clipped to a box; `±∞` leaves a side open.
pub(super) fn clip_box(mut polygon: Vec<[f64; 3]>, min: [f64; 3], max: [f64; 3]) -> Vec<[f64; 3]> {
    for axis in 0..3 {
        for (bound, sign) in [(min[axis], 1.0), (max[axis], -1.0)] {
            if bound.is_infinite() {
                continue;
            }
            let inside = |p: &[f64; 3]| sign * (p[axis] - bound);
            let input = std::mem::take(&mut polygon);
            for (index, from) in input.iter().enumerate() {
                let to = &input[(index + 1) % input.len()];
                let (here, there) = (inside(from), inside(to));
                if here >= 0.0 {
                    polygon.push(*from);
                }
                if (here >= 0.0) != (there >= 0.0) {
                    let share = here / (here - there);
                    let mut at = [0, 1, 2].map(|k| share.mul_add(to[k] - from[k], from[k]));
                    at[axis] = bound;
                    polygon.push(at);
                }
            }
        }
    }
    polygon
}

/// The wide upward faces of a stair's pieces.
#[derive(Default)]
struct Upward {
    levels: Vec<Level>,
    /// Level ones between [`EDGE`] and [`WALKABLE`] across, with how wide.
    narrow: Vec<(f64, Vec<usize>)>,
    sloped: Vec<Vec<usize>>,
}

/// The lowest tread, as convex plan pieces.
struct Tread {
    low: f64,
    high: f64,
    plan: Vec<Vec<Plan>>,
}

impl Tread {
    /// Whether a box meets the tread's plan box.
    fn meets(&self, (min, max): (&[f64; 3], &[f64; 3])) -> bool {
        (0..2).all(|axis| {
            let values = || self.plan.iter().flatten().map(|p| p[axis]);
            values().fold(f64::INFINITY, f64::min) <= max[axis]
                && values().fold(f64::NEG_INFINITY, f64::max) >= min[axis]
        })
    }
}

/// A piece of a floor under the lowest tread or beyond the last.
pub(super) struct Surface {
    pub(super) object: ObjectId,
    pub(super) low: f64,
    pub(super) high: f64,
    /// How far apart two surfaces at one elevation may be measured.
    pub(super) slack: f64,
    pub(super) level: bool,
    /// The highest point of the object carrying it.
    ceiling: f64,
    plan: Vec<Plan>,
}

/// The faces of `floor` that people stand on (a slab's upward faces, a
/// space's floor) over the convex plan pieces `region`, `solid` its body
/// within `extent`.
pub(super) fn surfaces(
    floor: &ObjectId,
    slab: bool,
    solid: &Solid<'_>,
    extent: &Extent,
    region: &[Vec<Plan>],
) -> Vec<Surface> {
    let rounding = coordinate_rounding(solid.mesh.positions.iter());
    let least = 1e-6 * region.iter().map(|plan| area(plan)).sum::<f64>();
    let mut found = Vec::new();
    for triangle in &solid.soup {
        let (cross, bound) = plan_cross(triangle);
        let faces = if slab { cross > bound } else { cross < -bound };
        if !faces {
            continue;
        }
        let plan = plan(triangle);
        let (bottom, top) = elevations(triangle);
        let scale = triangle.iter().fold(1.0_f64, |scale, p| {
            scale.max(p.x.abs()).max(p.y.abs()).max(p.z.abs())
        });
        let slack = LEVEL_TOLERANCE.mul_add(scale, 2.0f64.mul_add(solid.deviation, 2.0 * rounding));
        let level = top - bottom <= slack;
        for under in region {
            let shared = clip_convex(under.clone(), &plan);
            if shared.len() < 3 || area(&shared) <= least {
                continue;
            }
            let (low, high) = if level {
                (bottom, top)
            } else {
                shared
                    .iter()
                    .map(|[x, y]| height(triangle, *x, *y))
                    .fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), z| {
                        (l.min(z), h.max(z))
                    })
            };
            found.push(Surface {
                object: floor.clone(),
                low: low - solid.deviation,
                high: high + solid.deviation,
                slack,
                level,
                ceiling: extent.1[2],
                plan: shared,
            });
        }
    }
    found
}

/// The highest of `found`, floors less than a step below a tread, where the
/// foot of the stair stands on it, with how the evidence cites it and a floor
/// below that it passes over (#574); `None` where the foot stands on none, or
/// on another.
///
/// The foot is the lowest point of the stair's body, within a finish
/// ([`FINISH`]) of the floor and within [`EDGE`] of it in plan.
fn stood_on(
    solid: &Solid<'_>,
    found: &[Surface],
    apart: impl Fn(&Surface, &Surface) -> bool,
) -> Result<Option<(ElevationInterval, String)>, WalkingSurfaceError> {
    let Some(highest) = found.iter().max_by(|a, b| a.high.total_cmp(&b.high)) else {
        return Ok(None);
    };
    let floor: Vec<&Surface> = found
        .iter()
        .filter(|other| !apart(highest, other))
        .collect();
    let (low, high) = floor
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), s| {
            (low.min(s.low), high.max(s.high))
        });
    let foot = solid
        .soup
        .iter()
        .flatten()
        .map(|p| p.z)
        .fold(f64::INFINITY, f64::min);
    if foot - solid.deviation < low - FINISH || foot + solid.deviation > high + FINISH {
        return Ok(None);
    }
    let lowest = solid
        .soup
        .iter()
        .flatten()
        .filter(|p| p.z <= high + FINISH)
        .any(|p| floor.iter().any(|s| within([p.x, p.y], &s.plan, EDGE)));
    let below = found.iter().find(|other| apart(highest, other));
    Ok(match below {
        Some(below) if lowest => Some((
            interval((low, high))?,
            locator!(
                "floor:{object};over:{object_2}",
                object = highest.object,
                object_2 = below.object
            ),
        )),
        _ => None,
    })
}

/// Whether a plan point lies in a convex counter-clockwise polygon or within
/// `reach` of it.
fn within(point: Plan, polygon: &[Plan], reach: f64) -> bool {
    let sides = || (0..polygon.len()).map(|i| (polygon[i], polygon[(i + 1) % polygon.len()]));
    let inside = sides()
        .all(|(a, b)| (b[0] - a[0]) * (point[1] - a[1]) - (b[1] - a[1]) * (point[0] - a[0]) >= 0.0);
    inside
        || sides().any(|(a, b)| {
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let (x, y) = (point[0] - a[0], point[1] - a[1]);
            let length = dx * dx + dy * dy;
            let share = if length > 0.0 {
                ((x * dx + y * dy) / length).clamp(0.0, 1.0)
            } else {
                0.0
            };
            (x - share * dx).hypot(y - share * dy) <= reach
        })
}

/// Whether `lower` lies under `upper` in plan but for less than a joint
/// ([`OPENING`]) across [`EDGE`]: nothing of it shows that a foot could step
/// on.
pub(super) fn hidden(lower: &Surface, upper: &[&Surface]) -> bool {
    let mut rest = vec![lower.plan.clone()];
    for cover in upper {
        rest = rest
            .into_iter()
            .flat_map(|piece| less(piece, &cover.plan))
            .collect();
    }
    rest.iter().map(|piece| area(piece)).sum::<f64>() < OPENING * EDGE
}

/// The surfaces seen looking down on the convex plan pieces `region`: from
/// the highest, each that covers part of what those above it leave open.
pub(super) fn uppermost(mut surfaces: Vec<Surface>, region: &[Vec<Plan>]) -> Vec<Surface> {
    surfaces.sort_by(|a, b| {
        b.high
            .total_cmp(&a.high)
            .then_with(|| a.object.cmp(&b.object))
    });
    let least = 1e-6 * region.iter().map(|plan| area(plan)).sum::<f64>();
    let mut open = region.to_vec();
    surfaces.retain(|surface| {
        let seen: f64 = open
            .iter()
            .map(|piece| area(&clip_convex(piece.clone(), &surface.plan)))
            .sum();
        open = std::mem::take(&mut open)
            .into_iter()
            .flat_map(|piece| less(piece, &surface.plan))
            .collect();
        seen > least
    });
    surfaces
}

/// Whether the faces `members` lie wholly under `levels`, each part of them
/// a step or less below one.
fn covered(solid: &Solid<'_>, members: &[usize], levels: &[Level], tolerance: f64) -> bool {
    members.iter().all(|index| {
        let face = &solid.soup[*index];
        let own = plan(face);
        let least = 1e-6 * area(&own);
        let mut rest = vec![own.clone()];
        for (low, _, above) in levels {
            for cover in above {
                let hole = clip_convex(own.clone(), &plan(&solid.soup[*cover]));
                if hole.len() < 3 || area(&hole) <= 1e-12 {
                    continue;
                }
                let under = hole.iter().all(|[x, y]| {
                    let z = height(face, *x, *y);
                    z < low - tolerance && z >= low - STEP
                });
                if under {
                    rest = rest
                        .into_iter()
                        .flat_map(|piece| less(piece, &hole))
                        .collect();
                }
            }
        }
        rest.iter().map(|piece| area(piece)).sum::<f64>() <= least
    })
}

/// `polygon` less the convex counter-clockwise `hole`, whose corners a clip
/// may repeat: an edge of no length has no side to cut along.
fn less(polygon: Vec<Plan>, hole: &[Plan]) -> Vec<Vec<Plan>> {
    let near = |a: &Plan, b: &Plan| (a[0] - b[0]).hypot(a[1] - b[1]) <= 1e-9;
    let mut ring: Vec<Plan> = Vec::with_capacity(hole.len());
    for corner in hole {
        if ring.last().is_none_or(|last| !near(last, corner)) {
            ring.push(*corner);
        }
    }
    while ring.len() > 1 && near(&ring[0], &ring[ring.len() - 1]) {
        ring.pop();
    }
    if ring.len() < 3 {
        return vec![polygon];
    }
    subtract(polygon, &ring)
}

/// A triangle's plan, counter-clockwise.
pub(super) fn plan(triangle: &Triangle) -> Vec<Plan> {
    counter_clockwise(triangle.iter().map(|p| [p.x, p.y]).collect())
}

fn plans(solid: &Solid<'_>, members: &[usize]) -> Vec<Vec<Plan>> {
    members
        .iter()
        .map(|index| plan(&solid.soup[*index]))
        .collect()
}

fn span(solid: &Solid<'_>, members: &[usize]) -> (f64, f64) {
    members
        .iter()
        .map(|index| elevations(&solid.soup[*index]))
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), (l, h)| {
            (low.min(l), high.max(h))
        })
}

/// The least distance in plan between two sets of triangles sharing no area.
pub(super) fn apart(first: &[Vec<Plan>], second: &[Vec<Plan>]) -> f64 {
    let to_edges = |points: &[Vec<Plan>], pieces: &[Vec<Plan>]| {
        points
            .iter()
            .flatten()
            .flat_map(|p| {
                pieces.iter().flat_map(move |piece| {
                    (0..piece.len()).map(move |i| {
                        let (a, b) = (piece[i], piece[(i + 1) % piece.len()]);
                        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                        let (x, y) = (p[0] - a[0], p[1] - a[1]);
                        let share = ((x * dx + y * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
                        (x - share * dx).hypot(y - share * dy)
                    })
                })
            })
            .fold(f64::INFINITY, f64::min)
    };
    to_edges(first, second).min(to_edges(second, first))
}

/// The convex hull of some plan points, counter-clockwise.
fn hull(mut points: Vec<Plan>) -> Vec<Plan> {
    points.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    points.dedup();
    if points.len() < 3 {
        return points;
    }
    let chain = |points: &mut dyn Iterator<Item = &Plan>| {
        let mut chain: Vec<Plan> = Vec::new();
        for p in points {
            while let [.., a, b] = chain[..] {
                if (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]) > 0.0 {
                    break;
                }
                chain.pop();
            }
            chain.push(*p);
        }
        chain.pop();
        chain
    };
    let mut hull = chain(&mut points.iter());
    hull.extend(chain(&mut points.iter().rev()));
    hull
}

/// How wide some points are in plan, across the direction they are
/// narrowest.
fn plan_width<'p>(points: impl Iterator<Item = &'p axiolid_core::Point3>) -> f64 {
    let hull = hull(points.map(|p| [p.x, p.y]).collect());
    if hull.len() < 3 {
        return 0.0;
    }
    (0..hull.len())
        .map(|i| {
            let (a, b) = (hull[i], hull[(i + 1) % hull.len()]);
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            hull.iter()
                .map(|p| (dx * (p[1] - a[1]) - dy * (p[0] - a[0])).abs() / dx.hypot(dy))
                .fold(0.0, f64::max)
        })
        .fold(f64::INFINITY, f64::min)
}
