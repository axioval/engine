//! The floor a flight leads to, where its body ends on its last tread
//! (#533).
//!
//! Such a body shows no riser above that tread. Either the tread lies at
//! the upper floor's level, or one more riser climbs to the floor from its
//! back edge, which no part of the stair carries. What the model shows
//! there decides, read as [`Separate::ground`](super::separate) reads the
//! floor a stair in pieces starts from:
//!
//! 1. **Beyond the back edge**, up to [`EDGE`] from it across the tread: the
//!    uppermost slab surface and the space floors between [`LOWER`] below the
//!    tread and a step above it. All at its level: the flight ends there. All
//!    at one elevation a step above: the last riser climbs to it.
//! 2. Nothing there, but **around the tread** a slab or space floor at its
//!    level, or another stair starting from it: the tread is, or lies at, a
//!    landing, from which the next flight or the floor goes on.
//! 3. Nothing at its level: the **storeys** of its source. One at the
//!    tread's elevation ends the flight; one a step above it is the floor
//!    its last riser climbs to, stated as such.
//!
//! A floor up to [`FINISH`] above the tread is at its level but for a finish
//! one of the two is modelled with ([`Arrival::Finish`]): the tread is the top
//! step, and the rise is known only up to that floor. Two floors a step above
//! that far apart are one, its elevation known only between them.
//!
//! Two floors farther apart are told where one more riser as high as the
//! flight's own climbs to the highest, and the others lie under it beyond the
//! back edge (#574): no one steps onto a floor hidden under
//! another, less than a step ([`HIGHEST_RISER`]) below it. That is a floor
//! raised over a slab, with the slab or the floor of the space they lie in.
//!
//! Other floors that disagree by more, one lying beside the tread only, one between its
//! level and a step ([`LEAST_STEP`]), a sloping one and one that may lie
//! there but was not measured leave the last riser **open**
//! ([`Arrival::Open`]): the flight keeps every tread, going and width it
//! measured, and only what a further riser would change is unknown.
//!
//! Where nothing at all is found, it matters whether the model has floors.
//! One with slabs or spaces, none of them at the top of this flight, leaves
//! where it leads open. One that models no slab and no space (a stair on its
//! own, a fabricator's model) says nothing of floors anywhere: every flight
//! in it would be open for a floor the model never set out to show, so the
//! last tread is taken as the top step, as its author drew it, and the
//! evidence names the riser that is not in the model
//! ([`Arrival::Unmodelled`]).

use axioval_engine::{
    Arrival, ElevationInterval, HIGHEST_RISER, RiserClosure, TreadFlight, WalkingLine,
    WalkingSurfaceError,
};
use axioval_ir::{Evidence, ObjectId};

use super::separate::{
    EDGE, FINISH, Floors, OPENING, Surface, apart, clip_box, covers, hidden, plan, uppermost,
};
use super::{PlanFrame, Solid, area, clip_convex, interval, plan_cross, solid_body};
use crate::geometry::{AxiolidGeometry, Extent, Triangle};

/// How far, in metres, a floor may lie from the last tread's elevation and
/// be at its level: the rounding of modelled elevations, never a step.
const LEVEL: f64 = 1e-3;

/// How far below the last tread a floor may lie and still be the one it
/// leads to: a finish one of them carries and the other does not. Nothing
/// climbs to it.
const LOWER: f64 = 0.05;

/// The lowest riser anyone builds, in metres. A floor less far above the
/// last tread is no step, nor at its level: which of the two is finished is
/// not known.
const LEAST_STEP: f64 = 0.05;

/// What the evidence of a flight adds to its locator before what is known of
/// its last riser.
const LAST_RISER: &str = ":last-riser-to=";

type Plan = [f64; 2];

/// The last tread and where a floor is looked for.
struct Top {
    elevation: ElevationInterval,
    /// The tread's faces in plan.
    plan: Vec<Vec<Plan>>,
    /// The strip beyond its back edge.
    strip: Vec<Plan>,
    /// The back edge's middle axis: along and across the way up, with the
    /// position of the back edge and of the tread's sides.
    frame: PlanFrame,
    back: f64,
    across: (f64, f64),
    /// The flight's own last riser, up to the last tread.
    riser: (f64, f64),
}

impl Top {
    fn of(flight: &TreadFlight, solid: &Solid<'_>) -> Option<Self> {
        let last = flight.treads().last()?;
        let direction = match flight.walking_line() {
            WalkingLine::Straight(direction) => *direction,
            WalkingLine::Turning(vertices) => {
                let [.., from, to] = vertices[..] else {
                    return None;
                };
                super::plan_direction(from, to).ok()?
            }
        };
        let elevation = last.elevation();
        let below = match flight.treads() {
            [.., before, _] => before.elevation(),
            _ => flight.base(),
        };
        let riser = (
            elevation.lower_metres() - below.upper_metres(),
            elevation.upper_metres() - below.lower_metres(),
        );
        let slack = 1e-9 * elevation.upper_metres().abs().max(1.0);
        let faces: Vec<&Triangle> = solid
            .soup
            .iter()
            .filter(|triangle| {
                let (cross, bound) = plan_cross(triangle);
                cross > bound
                    && triangle.iter().all(|p| {
                        p.z >= elevation.lower_metres() - slack
                            && p.z <= elevation.upper_metres() + slack
                    })
            })
            .collect();
        let frame = PlanFrame::new(direction);
        let (mut back, mut across) = (f64::NEG_INFINITY, (f64::INFINITY, f64::NEG_INFINITY));
        for point in faces.iter().copied().flatten() {
            let [along, beside] = frame.map(point.x, point.y);
            back = back.max(along);
            across = (across.0.min(beside), across.1.max(beside));
        }
        if faces.is_empty() || across.0 >= across.1 {
            return None;
        }
        let strip = [
            [back, across.0],
            [back + EDGE, across.0],
            [back + EDGE, across.1],
            [back, across.1],
        ]
        .map(|[along, beside]| frame.unmap(along, beside))
        .to_vec();
        Some(Self {
            elevation,
            plan: faces.into_iter().map(plan).collect(),
            strip,
            frame,
            back,
            across,
            riser,
        })
    }

    /// Whether a box may hold a floor this one leads to.
    fn near(&self, (min, max): &Extent) -> bool {
        let points = || self.plan.iter().flatten();
        (0..2).all(|axis| {
            points().map(|p| p[axis]).fold(f64::INFINITY, f64::min) - EDGE <= max[axis]
                && points().map(|p| p[axis]).fold(f64::NEG_INFINITY, f64::max) + EDGE >= min[axis]
        }) && min[2] <= self.elevation.upper_metres() + HIGHEST_RISER
            && max[2] >= self.elevation.lower_metres() - LOWER
    }

    /// Where a floor between two elevations lies against the last tread.
    fn against(&self, low: f64, high: f64) -> Against {
        let (below, above) = (
            low - self.elevation.upper_metres(),
            high - self.elevation.lower_metres(),
        );
        if below >= -LOWER - LEVEL && above <= LEVEL {
            Against::Level
        } else if below >= -LOWER - LEVEL && above <= FINISH + LEVEL {
            Against::Finish
        } else if below >= LEAST_STEP && above <= HIGHEST_RISER {
            Against::Step
        } else if above < -LOWER || below > HIGHEST_RISER {
            Against::Elsewhere
        } else {
            Against::Neither
        }
    }

    /// Whether a plan polygon overlaps the tread or lies within [`EDGE`] of
    /// it.
    fn beside(&self, polygon: &[Plan]) -> bool {
        self.plan
            .iter()
            .any(|own| area(&clip_convex(own.clone(), polygon)) > 0.0)
            || apart(&self.plan, &[polygon.to_vec()]) <= EDGE
    }
}

/// Where a floor lies against the last tread.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Against {
    /// At its level, or a finish below.
    Level,
    /// Above it by a finish.
    Finish,
    /// A step above.
    Step,
    /// Above it by less than a step, or by more or less than a step within
    /// what is known.
    Neither,
    /// Too far below or above to be led to.
    Elsewhere,
}

/// What was found at the top of a flight.
enum Found {
    /// The last tread lies at a floor's level.
    Level,
    /// It lies a finish below this floor, at most so far.
    Finish(ObjectId, f64),
    /// A floor a step above, how the last riser is closed and what it is.
    Above(ElevationInterval, RiserClosure, Arrival, String),
    Unmodelled,
    Open(String),
}

/// `flight` with the floor it leads to, where its body ends on its last
/// tread; any other as it is.
pub(super) fn arrive(
    geometry: &AxiolidGeometry,
    floors: &Floors,
    flight: TreadFlight,
    solid: &Solid<'_>,
) -> Result<TreadFlight, WalkingSurfaceError> {
    if flight.ends_in_riser() {
        return Ok(flight);
    }
    let Some(top) = Top::of(&flight, solid) else {
        return Ok(flight);
    };
    let (floor, closure, arrival, cited) =
        match find(geometry, floors, flight.object(), &top, solid) {
            // The body shows it: its reading and its evidence stay.
            Found::Level => return Ok(flight),
            Found::Above(floor, closure, arrival, cited) => (floor, closure, arrival, cited),
            Found::Finish(floor, above) => {
                let cited = locator!("finish:{floor}", floor);
                (
                    flight.top(),
                    RiserClosure::NotMeasured,
                    Arrival::Finish { floor, above },
                    cited,
                )
            }
            Found::Unmodelled => (
                flight.top(),
                RiserClosure::NotMeasured,
                Arrival::Unmodelled,
                "no-floor-modelled".to_owned(),
            ),
            Found::Open(why) => (
                flight.top(),
                RiserClosure::NotMeasured,
                Arrival::Open(why),
                "unknown".to_owned(),
            ),
        };
    let evidence = Evidence {
        locator: locator!(
            "{locator}{value}{cited}",
            locator = flight.evidence().locator,
            value = LAST_RISER,
            cited
        ),
        exact: flight.evidence().exact && floor.is_exact(),
        ..flight.evidence().clone()
    };
    TreadFlight::try_new(
        flight.request().clone(),
        flight.walking_line().clone(),
        flight.base(),
        floor,
        flight.treads().to_vec(),
        evidence,
    )?
    .with_final_riser(closure)
    .with_arrival(arrival)
}

/// The slabs and spaces at the top of a flight.
#[derive(Default)]
struct Floored {
    /// The slab surfaces and space floors over the strip beyond the back
    /// edge.
    beyond: Vec<Surface>,
    spaces: Vec<Surface>,
    /// Those overlapping or beside the last tread: where each lies against
    /// it and how far above.
    around: Vec<(Against, ObjectId, f64)>,
    /// The bodies of the slabs there, which may close the last riser.
    near: Vec<Triangle>,
    /// Whether the model has any slab or space beside the stair's own.
    modelled: bool,
}

/// The slabs and spaces at the top of a flight, or why one that may lie
/// there is not known.
fn gather(
    geometry: &AxiolidGeometry,
    floors: &Floors,
    object: &ObjectId,
    top: &Top,
) -> Result<Floored, String> {
    let strip = std::slice::from_ref(&top.strip);
    let mut found = Floored::default();
    for (floor, slab) in floors
        .slabs
        .iter()
        .map(|slab| (slab, true))
        .chain(floors.spaces.iter().map(|space| (space, false)))
    {
        if floor == object || geometry.shares_body(object, floor) || geometry.has_no_body(floor) {
            continue;
        }
        found.modelled = true;
        let what = if slab { "slab" } else { "space" };
        if let Some((_, reason)) = geometry.unmeasured_of(floor) {
            if geometry
                .unmeasured_bound(floor)
                .is_some_and(|boxes| !boxes.iter().any(|extent| top.near(extent)))
            {
                continue;
            }
            return Err(message!(
                "{what} {floor}, which may be the floor the flight leads to, was not measured: {reason}",
                what,
                floor,
                reason
            ));
        }
        let Some(extent) = geometry.enclosing_extent(floor) else {
            return Err(message!(
                "{what} {floor}, which may be the floor the flight leads to, has no body to measure",
                what,
                floor
            ));
        };
        if !top.near(&extent) {
            continue;
        }
        let body = match solid_body(geometry, floor, true) {
            Ok(body) => body,
            Err(error) => {
                return Err(message!(
                    "{what} {floor}, which may be the floor the flight leads to, was not measured: {error}",
                    what,
                    floor,
                    error
                ));
            }
        };
        for surface in super::separate::surfaces(floor, slab, &body, &extent, strip) {
            if top.against(surface.low, surface.high) != Against::Elsewhere {
                if slab {
                    found.beyond.push(surface);
                } else {
                    found.spaces.push(surface);
                }
            }
        }
        for triangle in &body.soup {
            let (cross, bound) = plan_cross(triangle);
            let facing = if slab { cross > bound } else { cross < -bound };
            let (low, high) = super::elevations(triangle);
            let against = top.against(low - body.deviation, high + body.deviation);
            if facing && against != Against::Elsewhere && top.beside(&plan(triangle)) {
                let above = high + body.deviation - top.elevation.lower_metres();
                found.around.push((against, floor.clone(), above));
            }
        }
        if slab {
            found.near.extend(body.soup);
        }
    }
    Ok(found)
}

fn find(
    geometry: &AxiolidGeometry,
    floors: &Floors,
    object: &ObjectId,
    top: &Top,
    solid: &Solid<'_>,
) -> Found {
    let Floored {
        beyond,
        spaces,
        around,
        near,
        modelled,
    } = match gather(geometry, floors, object, top) {
        Ok(found) => found,
        Err(why) => return Found::Open(why),
    };
    let mut found = uppermost(beyond, std::slice::from_ref(&top.strip));
    found.extend(spaces);
    let at = |wanted: Against| {
        around
            .iter()
            .find(|(against, ..)| *against == wanted)
            .map(|(_, floor, above)| (floor.clone(), *above))
    };
    let level = at(Against::Level).map(|(floor, _)| floor);
    let level = level.or_else(|| next(geometry, floors, object, top));
    let finish = at(Against::Finish);
    let meets = level.as_ref().or(finish.as_ref().map(|(floor, _)| floor));
    match beyond_the_edge(&found, top, meets) {
        None => {}
        Some(Beyond::Level) => return Found::Level,
        Some(Beyond::Finish(floor, above)) => return Found::Finish(floor, above),
        Some(Beyond::Open(why)) => return Found::Open(why),
        Some(Beyond::Step(floor, object, over)) => {
            let closure = closure(top, solid, &near, floor);
            let cited = match over {
                None => locator!("floor:{object}", object),
                Some(below) => locator!("floor:{object};over:{below}", object, below),
            };
            return Found::Above(floor, closure, Arrival::Floor(object), cited);
        }
    }
    if level.is_some() {
        return Found::Level;
    }
    if let Some((floor, above)) = finish {
        return Found::Finish(floor, above);
    }
    if let Some(found) = storey(floors, object, top) {
        return found;
    }
    if let Some((_, floor, above)) = around.first() {
        return Found::Open(message!(
            "{floor} lies {above:.3} m above the last tread beside it and none beyond its back edge",
            floor,
            above
        ));
    }
    if modelled {
        Found::Open(
            "no slab or space floor lies at the back edge of the last tread, at its level or a \
             step above, and no storey's elevation does"
                .to_owned(),
        )
    } else {
        Found::Unmodelled
    }
}

/// What the floors beyond the back edge say.
enum Beyond {
    Level,
    Finish(ObjectId, f64),
    /// A floor a step above, and one under it that it is raised over.
    Step(ElevationInterval, ObjectId, Option<ObjectId>),
    /// They do not say one thing, and why.
    Open(String),
}

/// What the floors beyond the back edge say, `None` where none lies there,
/// while `meets` lies around the last tread at its level.
fn beyond_the_edge(found: &[Surface], top: &Top, meets: Option<&ObjectId>) -> Option<Beyond> {
    let first = found.first()?;
    let last = top.elevation;
    if let Some(sloped) = found.iter().find(|surface| !surface.level) {
        return Some(Beyond::Open(message!(
            "the floor of {object} beyond the last tread slopes",
            object = sloped.object
        )));
    }
    let is = |surface: &Surface, wanted: Against| top.against(surface.low, surface.high) == wanted;
    if found.iter().all(|surface| is(surface, Against::Level)) {
        return Some(Beyond::Level);
    }
    let highest = found
        .iter()
        .max_by(|a, b| a.high.total_cmp(&b.high))
        .unwrap_or(first);
    if found
        .iter()
        .all(|surface| is(surface, Against::Level) || is(surface, Against::Finish))
    {
        return Some(Beyond::Finish(
            highest.object.clone(),
            highest.high - last.lower_metres(),
        ));
    }
    if let Some(neither) = found.iter().find(|s| is(s, Against::Neither)) {
        return Some(Beyond::Open(message!(
            "{object} lies {upper_metres:.3} m above the last tread, neither level with it nor a step",
            object = neither.object,
            upper_metres = neither.high - last.upper_metres()
        )));
    }
    if let Some(step) = raised(found, top) {
        return Some(step);
    }
    let low = found.iter().map(|s| s.low).fold(f64::INFINITY, f64::min);
    if let Some(other) = found
        .iter()
        .find(|other| highest.high - other.low > FINISH + highest.slack + other.slack)
    {
        return Some(Beyond::Open(message!(
            "more than one floor lies beyond the last tread: {object} at {high:.3} m and {object_2} at {high_2:.3} m",
            object = highest.object,
            high = highest.high,
            object_2 = other.object,
            high_2 = other.high
        )));
    }
    if let Some(meets) = meets {
        return Some(Beyond::Open(message!(
            "{object} lies {upper_metres:.3} m above the last tread beyond its back edge, while {meets} meets the tread at its own level",
            object = first.object,
            upper_metres = first.high - last.upper_metres(),
            meets
        )));
    }
    Some(match interval((low, highest.high)) {
        Ok(floor) => Beyond::Step(floor, first.object.clone(), None),
        Err(error) => Beyond::Open(error.to_string()),
    })
}

/// The highest floor beyond the back edge as the one the flight climbs to by
/// one more riser as high as its own, the others under it (#574);
/// `None` where there is only one floor, or that does not hold.
fn raised(found: &[Surface], top: &Top) -> Option<Beyond> {
    let highest = found.iter().max_by(|a, b| a.high.total_cmp(&b.high))?;
    let (upper, lower): (Vec<&Surface>, Vec<&Surface>) = found
        .iter()
        .partition(|s| highest.high - s.low <= FINISH + highest.slack + s.slack);
    let low = upper.iter().map(|s| s.low).fold(f64::INFINITY, f64::min);
    let below = lower.first()?;
    let rise = (
        low - top.elevation.upper_metres(),
        highest.high - top.elevation.lower_metres(),
    );
    let climbs = top.against(low, highest.high) == Against::Step
        && rise.0 >= top.riser.0 - FINISH
        && rise.1 <= top.riser.1 + FINISH;
    if !climbs || !lower.iter().all(|floor| hidden(floor, &upper)) {
        return None;
    }
    let floor = interval((low, highest.high)).ok()?;
    Some(Beyond::Step(
        floor,
        highest.object.clone(),
        Some(below.object.clone()),
    ))
}

/// Another stair or flight starting from the last tread: its lowest point
/// at the tread's level, beside it.
fn next(
    geometry: &AxiolidGeometry,
    floors: &Floors,
    object: &ObjectId,
    top: &Top,
) -> Option<ObjectId> {
    floors
        .stairs
        .iter()
        .find(|stair| {
            if *stair == object || geometry.shares_body(object, stair) {
                return false;
            }
            let (Some((min, max)), Some(mesh)) =
                (geometry.enclosing_extent(stair), geometry.mesh(stair))
            else {
                return false;
            };
            let deviation = geometry.deviation(stair).unwrap_or(0.0);
            let level = |z: f64| {
                z >= top.elevation.lower_metres() - LEVEL - deviation
                    && z <= top.elevation.upper_metres() + LEVEL + deviation
            };
            level(min[2] + deviation)
                && max[2] > top.elevation.upper_metres() + LEAST_STEP
                && top.near(&(min, max))
                && crate::geometry::triangles(mesh).iter().any(|triangle| {
                    let (cross, bound) = plan_cross(triangle);
                    cross < -bound
                        && triangle.iter().all(|p| level(p.z))
                        && top.beside(&plan(triangle))
                })
        })
        .cloned()
}

/// What the elevations of the source's storeys say, `None` where none lies
/// at the last tread's level or a step above.
fn storey(floors: &Floors, object: &ObjectId, top: &Top) -> Option<Found> {
    let near: Vec<(&ObjectId, f64, Against)> = floors
        .levels
        .iter()
        .filter(|(storey, _)| storey.source == object.source)
        .map(|(storey, elevation)| (storey, *elevation, top.against(*elevation, *elevation)))
        .filter(|(_, _, against)| *against != Against::Elsewhere)
        .collect();
    let (storey, elevation, against) = *near.first()?;
    let last = top.elevation.upper_metres();
    if near.iter().any(|(_, _, other)| *other == Against::Level) {
        return Some(Found::Level);
    }
    if let Some((storey, at, _)) = near.iter().find(|(_, _, other)| *other == Against::Finish) {
        let above = at - top.elevation.lower_metres();
        return Some(Found::Finish((*storey).clone(), above));
    }
    if let Some((other, at, _)) = near
        .iter()
        .find(|(_, at, _)| (at - elevation).abs() > LEVEL)
    {
        return Some(Found::Open(message!(
            "storeys {storey} at {elevation:.3} m and {other} at {at:.3} m both lie above the last tread",
            storey,
            elevation,
            other,
            at
        )));
    }
    if against != Against::Step {
        return Some(Found::Open(message!(
            "storey {storey} lies {elevation:.3} m above the last tread, neither level with it nor a step",
            storey,
            elevation = elevation - last
        )));
    }
    Some(match interval((elevation, elevation)) {
        Ok(floor) => Found::Above(
            floor,
            RiserClosure::NotMeasured,
            Arrival::Storey(storey.clone()),
            locator!("storey-elevation:{storey}", storey),
        ),
        Err(error) => Found::Open(error.to_string()),
    })
}

/// Whether the last riser is closed: the faces of the slabs, or of the
/// stair's own pieces, in one vertical plane at the back edge cover it from
/// the last tread to the floor. Never open: what else may stand there, a
/// wall or a beam under the slab's edge, is not looked at.
fn closure(
    top: &Top,
    solid: &Solid<'_>,
    slabs: &[Triangle],
    floor: ElevationInterval,
) -> RiserClosure {
    let length = top.across.1 - top.across.0;
    let (bottom, height) = (top.elevation.upper_metres(), floor.lower_metres());
    let linear = 1e-9 * height.abs().max(1.0) + 2.0 * solid.deviation;
    let near: Vec<(usize, Vec<[f64; 3]>)> = solid
        .soup
        .iter()
        .chain(slabs)
        .enumerate()
        .filter_map(|(index, triangle)| {
            let corners = triangle.map(|p| {
                let [along, beside] = top.frame.map(p.x, p.y);
                [beside - top.across.0, along - top.back, p.z]
            });
            let clipped = clip_box(
                corners.to_vec(),
                [0.0, -linear, bottom],
                [length, OPENING, height],
            );
            (!clipped.is_empty()).then_some((index, clipped))
        })
        .collect();
    let closed = near
        .iter()
        .filter(|(_, corners)| {
            corners
                .iter()
                .all(|p| (p[1] - corners[0][1]).abs() <= linear)
        })
        .any(|(_, corners)| covers(&near, corners[0][1], length, (bottom, height), linear));
    if closed {
        RiserClosure::Closed
    } else {
        RiserClosure::NotMeasured
    }
}
