//! What a room sees through its windows (#654): the values `view_angle` and
//! `sky_share` and the member list `window_views`.

use std::collections::BTreeSet;

use axioval_engine::{
    MeasuredMember, MeasuredProvider, Measurement, MemberFields, MemberValue, NoWindow,
    PropertyResolutionError, ProximityServiceHandle, RoomFloor, RoomWindow, RuleContext,
};
use axioval_ir::measured::{MeasuredArgument, MeasuredCall};
use axioval_ir::{Evidence, ObjectId, QuantityDimension};

use crate::measured_kinds::{interval, refused, selection};
use crate::member_ends::{Faces, faces, incomplete, missing};
use crate::selection::property_error;
use crate::support::{Unavailable, invalid};

/// Looks out of windows.
pub(crate) struct WindowMeasures;

const ANGLE: &str = "view_angle";
const SKY: &str = "sky_share";
const LIST: &str = "window_views";

/// How large a share of the floor may stay open.
const CLOSE: f64 = 0.01;

fn length(call: &MeasuredCall, key: &str, without: f64) -> f64 {
    match call.argument(key) {
        Some(MeasuredArgument::Length(value)) => *value,
        _ => without,
    }
}

/// A space and its windows.
struct Room {
    floor: RoomFloor,
    windows: Vec<(ObjectId, RoomWindow)>,
    /// What stands outside, the undecided apart.
    outside: [Vec<(ObjectId, Faces)>; 2],
    deviation: f64,
    evidence: Vec<Evidence>,
}

fn room(
    call: &MeasuredCall,
    space: &ObjectId,
    context: &RuleContext<'_>,
) -> Result<Room, Unavailable> {
    let proximity = context
        .services
        .get::<ProximityServiceHandle>()
        .ok_or_else(|| missing("proximity"))?;
    let own = faces(proximity, space)?;
    let floor = RoomFloor::of(&own.all).ok_or_else(|| {
        incomplete(message!(
            "no face of {space} looks down, so it has no floor",
            space
        ))
    })?;
    let picked = selection(context, call, "windows", Some(space))
        .map_err(property_error)?
        .ok_or_else(|| invalid(message!("`{name}` is required", name = "windows")))?;
    let mut room = Room {
        floor,
        windows: Vec::new(),
        outside: [Vec::new(), Vec::new()],
        deviation: own.deviation,
        evidence: vec![own.evidence],
    };
    for window in picked.matched.iter().chain(&picked.undecided) {
        let body = faces(proximity, window)?;
        match room.floor.window(&body.all) {
            Err(NoWindow::Elsewhere) => {}
            Err(NoWindow::NotUpright) => {
                return Err(incomplete(message!(
                    "{window} lies in the ceiling of the space or slants, and only upright windows are looked through",
                    window
                )));
            }
            Ok(_) if picked.undecided.contains(window) => {
                return Err(incomplete(message!(
                    "whether {opening} is selected is undecided",
                    opening = window
                )));
            }
            Ok(seen) => {
                room.windows.push((window.clone(), seen));
                room.deviation = room.deviation.max(body.deviation);
                room.evidence.push(body.evidence);
            }
        }
    }
    if let Some(obstacles) =
        selection(context, call, "obstacles", Some(space)).map_err(property_error)?
    {
        let looked: BTreeSet<ObjectId> = room
            .windows
            .iter()
            .map(|(window, _)| window.clone())
            .collect();
        for (index, picked) in [&obstacles.matched, &obstacles.undecided]
            .into_iter()
            .enumerate()
        {
            for obstacle in picked.iter().filter(|obstacle| !looked.contains(*obstacle)) {
                let body = faces(proximity, obstacle)?;
                room.deviation = room.deviation.max(body.deviation);
                room.evidence.push(body.evidence.clone());
                room.outside[index].push((obstacle.clone(), body));
            }
        }
    }
    Ok(room)
}

impl Room {
    fn seen(&self) -> Vec<RoomWindow> {
        self.windows
            .iter()
            .map(|(_, window)| window.clone())
            .collect()
    }

    fn locator(&self, name: &str, space: &ObjectId) -> String {
        format!("{name}:{space}:{} windows", self.windows.len())
    }
}

fn view_angle(
    call: &MeasuredCall,
    space: &ObjectId,
    context: &RuleContext<'_>,
) -> Result<Measurement, Unavailable> {
    let room = room(call, space, context)?;
    let (height, inset) = (length(call, "height", 1.2), length(call, "inset", 0.5));
    let windows = room.seen();
    let exact = room.deviation <= 0.0;
    let told = |bounds| {
        interval(
            bounds,
            Some(QuantityDimension::PlaneAngle),
            exact,
            room.locator(ANGLE, space),
        )
    };
    let Some(at) = selection(context, call, "at", Some(space)).map_err(property_error)? else {
        return match room
            .floor
            .least_angle(&windows, height, (inset, room.deviation))
        {
            Some((bounds, _)) => Ok(told(bounds)),
            None => Err(incomplete(message!(
                "no place of {space} is found {inset} m from all its walls",
                space,
                inset
            ))),
        };
    };
    let proximity = context
        .services
        .get::<ProximityServiceHandle>()
        .ok_or_else(|| missing("proximity"))?;
    let mut least: Option<(f64, f64)> = None;
    for (place, sure) in at
        .matched
        .iter()
        .map(|place| (place, true))
        .chain(at.undecided.iter().map(|place| (place, false)))
    {
        let bounds = proximity
            .bounds(place)
            .map(|bounds| bounds.enclosing())
            .map_err(|error| {
                incomplete(message!("{object}: {why}", object = place, why = error))
            })?;
        let middle = [0, 1].map(|axis| f64::midpoint(bounds.min()[axis], bounds.max()[axis]));
        if !room.floor.holds(middle) {
            continue;
        }
        let (low, high) = room
            .floor
            .angle_at(&windows, middle, height, room.deviation);
        least = Some(match least {
            None if sure => (low, high),
            None => (low, std::f64::consts::TAU),
            Some((least, most)) => (least.min(low), if sure { most.min(high) } else { most }),
        });
    }
    match least {
        Some(bounds) => Ok(told(bounds)),
        None => Ok(Measurement::Absent {
            locator: room.locator(ANGLE, space),
        }),
    }
}

fn sky_share(
    call: &MeasuredCall,
    space: &ObjectId,
    context: &RuleContext<'_>,
) -> Result<Measurement, Unavailable> {
    let room = room(call, space, context)?;
    let height = length(call, "height", 0.85);
    let windows = room.seen();
    let all = |kinds: &[usize]| -> Vec<[[f64; 3]; 3]> {
        kinds
            .iter()
            .flat_map(|kind| &room.outside[*kind])
            .flat_map(|(_, body)| body.all.iter().copied())
            .collect()
    };
    let share = |outside: &[[[f64; 3]; 3]]| {
        room.floor
            .sky_share(&windows, outside, height, (CLOSE, room.deviation))
    };
    let mut bounds = share(&all(&[0]));
    if !room.outside[1].is_empty() {
        bounds.0 = share(&all(&[0, 1])).0.min(bounds.1);
    }
    // Pieces of the floor stay open, so it is never told to the digit.
    Ok(Measurement::Value {
        lower: bounds.0,
        upper: bounds.1,
        dimension: None,
        locator: room.locator(SKY, space),
    })
}

fn views(
    call: &MeasuredCall,
    space: &ObjectId,
    context: &RuleContext<'_>,
) -> Result<Vec<MeasuredMember>, Unavailable> {
    let room = room(call, space, context)?;
    let eye = room.floor.level() + length(call, "height", 1.2);
    let exact = room.deviation <= 0.0;
    Ok(room
        .windows
        .iter()
        .map(|(object, window)| {
            let nearest = |kind: usize| {
                room.outside[kind]
                    .iter()
                    .filter_map(|(obstacle, body)| {
                        Some((window.clear_before(&body.all, eye)?, obstacle))
                    })
                    .min_by(|a, b| a.0.total_cmp(&b.0))
            };
            let (sure, maybe) = (nearest(0), nearest(1));
            let at = |field: &str| format!("{LIST}:{space}:{object}:{field}");
            let off = 2.0 * room.deviation;
            let closer = maybe.filter(|maybe| sure.is_none_or(|sure| maybe.0 < sure.0));
            let undecided = |obstacle: &ObjectId| MemberValue::Undecided {
                why: message!(
                    "whether {opening} is selected is undecided",
                    opening = obstacle
                ),
            };
            let distance = match (sure, closer) {
                (None, Some((_, obstacle))) => undecided(obstacle),
                (None, None) => MemberValue::Measured(Measurement::Absent {
                    locator: at("distance"),
                }),
                (Some((distance, _)), closer) => {
                    let least = closer.map_or(distance, |(closer, _)| closer);
                    MemberValue::Measured(interval(
                        ((least - off).max(0.0), distance + off),
                        Some(QuantityDimension::Length),
                        exact && closer.is_none(),
                        at("distance"),
                    ))
                }
            };
            let which = match (closer, sure) {
                (Some((_, obstacle)), _) => undecided(obstacle),
                (None, sure) => MemberValue::Objects {
                    objects: sure
                        .map(|(_, obstacle)| obstacle.clone())
                        .into_iter()
                        .collect(),
                },
            };
            MeasuredMember {
                certain: true,
                exact,
                fields: MemberFields::from([
                    (
                        "window",
                        MemberValue::Objects {
                            objects: vec![object.clone()],
                        },
                    ),
                    ("distance", distance),
                    ("nearest", which),
                ]),
                evidence: room.evidence.clone(),
            }
        })
        .collect())
}

impl MeasuredProvider for WindowMeasures {
    fn names(&self) -> &'static [&'static str] {
        &[ANGLE, SKY]
    }

    fn member_lists(&self) -> &'static [&'static str] {
        &[LIST]
    }

    fn measure(
        &self,
        call: &MeasuredCall,
        object: &ObjectId,
        context: &RuleContext<'_>,
    ) -> Result<Measurement, PropertyResolutionError> {
        if call.name() == SKY {
            sky_share(call, object, context).map_err(refused(SKY, object))
        } else {
            view_angle(call, object, context).map_err(refused(ANGLE, object))
        }
    }

    fn members(
        &self,
        call: &MeasuredCall,
        object: &ObjectId,
        context: &RuleContext<'_>,
    ) -> Result<Vec<MeasuredMember>, PropertyResolutionError> {
        views(call, object, context).map_err(refused(LIST, object))
    }
}
