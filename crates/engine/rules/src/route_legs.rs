//! The legs of a walked route (#634) and the routes that pass an object
//! (#662): the member lists `route_legs` and `passing_routes`.

use std::collections::BTreeSet;
use std::sync::Arc;

use axioval_engine::{
    ArgumentsKey, ClimbLength, ConnectorRouting, FarthestPointOutcome, FarthestPointRequest,
    MeasuredMember, MeasuredMemo, MeasuredProvider, Measurement, MemberFields, MemberValue,
    MetricPoint, MetricRoutingServiceHandle, MobilityProfile, NotEvaluatedReason,
    PropertyResolutionError, RouteLeg, RouteLegs, RouteLegsRequest, RuleContext, StairLength,
    VerticalConnector, VerticalConnectorKind,
};
use axioval_ir::measured::{MeasuredArgument, MeasuredCall};
use axioval_ir::{ObjectId, QuantityDimension};

use crate::measured_kinds::{refused, selection};
use crate::places::{END, Place, START};
use crate::space_distance::{representative_point, unwalked};
use crate::support::{Traversal, Unavailable, invalid, local_origin};

/// Measures the legs of routes.
pub(crate) struct RouteLegMeasures;

const LEGS: &str = "route_legs";
const PASSING: &str = "passing_routes";

/// What the walks of a space depend on.
const ASKED: &[&str] = &[
    "to",
    "doors",
    "door_path",
    "stairs",
    "ramps",
    "stair_length",
    "turn",
    "walking_height",
    "walking_step",
];

/// How closely the farthest point is bracketed, in metres, as for
/// `escape-route`.
const FARTHEST_WITHIN: f64 = 0.01;

fn incomplete(message: String) -> Unavailable {
    (NotEvaluatedReason::IncompleteEvidence, message)
}

fn number(call: &MeasuredCall, key: &str) -> Option<f64> {
    match call.argument(key) {
        Some(MeasuredArgument::Length(value) | MeasuredArgument::Number(value)) => Some(*value),
        _ => None,
    }
}

/// Objects surely picked, and those that may be.
type Picked = (BTreeSet<ObjectId>, BTreeSet<ObjectId>);

/// The objects `key` names: those surely picked, and those that may be.
fn picked(
    context: &RuleContext<'_>,
    call: &MeasuredCall,
    key: &str,
) -> Result<Option<Picked>, Unavailable> {
    let picked = selection(context, call, key, None).map_err(crate::selection::property_error)?;
    Ok(picked.map(|picked| (picked.matched, picked.undecided)))
}

/// Proven, and still no list without members: a rule on every leg would hold
/// where nobody gets out.
fn no_walk(from: &ObjectId) -> Unavailable {
    incomplete(message!(
        "no walk leads from {from} to where it should, so it has no legs",
        from
    ))
}

/// The walk every call asks for, but for where it starts.
struct Walks<'c> {
    routes: &'c MetricRoutingServiceHandle,
    profile: MobilityProfile,
    connectors: ConnectorRouting,
    /// The targets surely picked, and after them those that may be.
    targets: Vec<MetricPoint>,
    sure: usize,
    turn: Option<f64>,
}

impl Walks<'_> {
    /// The legs from `origin`. A target that may not be one is no end of the
    /// walk; whether it is another way out stays open.
    fn from(&self, origin: &MetricPoint) -> Result<RouteLegs, Unavailable> {
        let subject = origin.subject().clone();
        let asked = |targets: &[MetricPoint]| {
            self.routes
                .route_legs(&RouteLegsRequest {
                    origin: origin.clone(),
                    targets: targets.to_vec(),
                    profile: self.profile,
                    connectors: self.connectors.clone(),
                    turn: self.turn,
                })
                .map_err(|error| {
                    unwalked(
                        &error,
                        message!("the walk from {subject}: {error}", subject, error),
                    )
                })
        };
        if self.sure == self.targets.len() {
            let walk = asked(&self.targets)?;
            return if walk.target.is_some() {
                Ok(walk)
            } else {
                Err(no_walk(&subject))
            };
        }
        let all = asked(&self.targets)?;
        match all.target {
            Some(target) if target >= self.sure => Err(incomplete(message!(
                "whether {target} is where the walk leads is undecided",
                target = self.targets[target].subject()
            ))),
            None => Err(no_walk(&subject)),
            Some(_) => {
                let mut sure = asked(&self.targets[..self.sure])?;
                // More targets may leave less of the walk leading one way.
                if sure.legs.len() != all.legs.len() {
                    return Err(incomplete(message!(
                        "the walk depends on whether {target} is where it leads",
                        target = self.targets[self.sure].subject()
                    )));
                }
                for (leg, with_all) in sure.legs.iter_mut().zip(&all.legs) {
                    leg.one_way = axioval_engine::LengthInterval::try_new(
                        with_all
                            .one_way
                            .lower_metres()
                            .min(leg.one_way.lower_metres()),
                        leg.one_way.upper_metres(),
                    )
                    .map_err(|error| incomplete(error.to_string()))?;
                }
                Ok(sure)
            }
        }
    }
}

fn walks<'c>(call: &MeasuredCall, context: &RuleContext<'c>) -> Result<Walks<'c>, Unavailable> {
    let routes = context
        .services
        .get::<MetricRoutingServiceHandle>()
        .ok_or_else(|| {
            (
                NotEvaluatedReason::MissingService,
                "metric-routing service is not registered".to_owned(),
            )
        })?;
    let (sure, maybe) = picked(context, call, "to")?.unwrap_or_default();
    let points = |objects: &BTreeSet<ObjectId>| {
        objects
            .iter()
            .map(|object| Ok(representative_point(context, object)?.0))
            .collect::<Result<Vec<_>, Unavailable>>()
    };
    let mut targets = points(&sure)?;
    let count = targets.len();
    targets.extend(points(&maybe)?);
    let mut connectors = Vec::new();
    for (key, kind) in [
        ("stairs", VerticalConnectorKind::Stair),
        ("ramps", VerticalConnectorKind::Ramp),
    ] {
        let (sure, maybe) = picked(context, call, key)?.unwrap_or_default();
        if let Some(object) = maybe.first() {
            return Err(incomplete(message!(
                "whether {object} is a {kind} a walk may climb is undecided",
                object,
                kind = kind.as_str()
            )));
        }
        connectors.extend(
            sure.into_iter()
                .map(|object| VerticalConnector::new(object, kind)),
        );
    }
    let measure = if call.choice("stair_length") == Some("horizontal-plus-vertical") {
        StairLength::HorizontalPlusVertical
    } else {
        StairLength::Slope
    };
    let climb = ClimbLength::try_new(measure, 1.0).map_err(|error| invalid(error.to_string()))?;
    let turn = number(call, "turn").map(f64::to_radians);
    if turn.is_some_and(|turn| turn <= 0.0) {
        return Err(invalid("`turn` must be more than 0 degrees"));
    }
    Ok(Walks {
        routes,
        profile: MobilityProfile::try_new(
            0.0,
            number(call, "walking_height").unwrap_or(0.0),
            number(call, "walking_step").unwrap_or(0.0),
            0.0,
        )
        .map_err(|error| invalid(error.to_string()))?,
        connectors: ConnectorRouting::try_new(connectors, climb)
            .map_err(|error| invalid(error.to_string()))?,
        targets,
        sure: count,
        turn,
    })
}

/// Where the walks of `space` start: at each of its doors that is no target
/// itself, or where it is farthest from the targets.
fn starts(
    call: &MeasuredCall,
    space: &ObjectId,
    context: &RuleContext<'_>,
    walks: &Walks<'_>,
) -> Result<Vec<MetricPoint>, Unavailable> {
    match (picked(context, call, "doors")?, call.argument("door_path")) {
        (Some((sure, maybe)), Some(MeasuredArgument::Path(path))) => {
            let path = Traversal::path(path)?;
            let universe: Vec<ObjectId> = sure.iter().chain(&maybe).cloned().collect();
            let (mut found, _) = path.related_ids(context, space, &universe)?;
            if let Some(door) = found.iter().find(|door| maybe.contains(door)) {
                return Err(incomplete(message!(
                    "whether {door} is a door a walk starts at is undecided",
                    door
                )));
            }
            if found.is_empty() {
                return Err(incomplete(message!(
                    "{space} has no door a walk may start at",
                    space
                )));
            }
            found.sort();
            found.dedup();
            let ends = |door: &ObjectId| {
                walks.targets[..walks.sure]
                    .iter()
                    .any(|target| target.subject() == door)
            };
            found
                .iter()
                .filter(|door| !ends(door))
                .map(|door| Ok(representative_point(context, door)?.0))
                .collect()
        }
        (None, None) => {
            let request = FarthestPointRequest::try_new(
                space.clone(),
                walks.targets[..walks.sure].to_vec(),
                walks.profile,
                FARTHEST_WITHIN,
            )
            .map_err(|error| incomplete(error.to_string()))?
            .with_connectors(walks.connectors.clone());
            match walks.routes.farthest_point(&request) {
                Ok(FarthestPointOutcome::Bounded(bounded)) => Ok(vec![bounded.witness().clone()]),
                Ok(FarthestPointOutcome::Unreachable(_)) => Err(no_walk(space)),
                Err(error) => Err(unwalked(
                    &error,
                    message!(
                        "the farthest point of {space} from where the walk leads: {error}",
                        space,
                        error
                    ),
                )),
            }
        }
        _ => Err(invalid("`doors` and `door_path` go together")),
    }
}

/// Bounds told as exactly as they were measured: a wider interval than
/// rounding leaves holds what is not known, not rounding.
fn told(
    (lower, upper): (f64, f64),
    dimension: Option<QuantityDimension>,
    exact: bool,
    locator: String,
) -> MemberValue {
    MemberValue::Measured(if exact && upper - lower > 1.0e-6 {
        Measurement::Cited {
            lower,
            upper,
            dimension,
            locator,
            exact,
        }
    } else {
        crate::measured_kinds::interval((lower, upper), dimension, exact, locator)
    })
}

struct Told<'a> {
    space: &'a ObjectId,
    route: usize,
    walk: &'a RouteLegs,
}

impl Told<'_> {
    /// Leg `index` as a member of the list, the walk `walked` long before it.
    fn member(
        &self,
        index: usize,
        walked: &mut (f64, f64),
        context: &RuleContext<'_>,
    ) -> MeasuredMember {
        let evidence = &self.walk.evidence;
        let leg: &RouteLeg = &self.walk.legs[index];
        let at = |field: &str| format!("{}#{}.{}:{field}", evidence.locator, self.route, index + 1);
        let metres = |field: &str, bounds: (f64, f64)| {
            told(
                bounds,
                Some(QuantityDimension::Length),
                evidence.exact,
                at(field),
            )
        };
        let absent =
            |field: &str| MemberValue::Measured(Measurement::Absent { locator: at(field) });
        let truth = |field: &str, value: bool| MemberValue::Truth {
            value,
            locator: at(field),
        };
        #[allow(clippy::cast_precision_loss)] // Counts.
        let count =
            |field: &str, value: usize| told((value as f64, value as f64), None, true, at(field));
        let objects = |object: Option<&ObjectId>| MemberValue::Objects {
            objects: object.into_iter().cloned().collect(),
        };
        let length = (leg.length.lower_metres(), leg.length.upper_metres());
        *walked = (walked.0 + length.0, walked.1 + length.1);
        let slope = if leg.plan_length > 0.0 {
            leg.rise.abs() / leg.plan_length
        } else {
            0.0
        };
        let mut fields = MemberFields::from([
            ("route", count("route", self.route)),
            ("leg", count("leg", index + 1)),
            ("last", truth("last", index + 1 == self.walk.legs.len())),
            ("object", objects(Some(&leg.object))),
            ("own", truth("own", leg.object == *self.space)),
            ("climbs", truth("climbs", leg.climbs)),
            (
                "entrance",
                objects(leg.entrance.as_ref().map(|by| &by.object)),
            ),
            (
                "entrance_width",
                leg.entrance.as_ref().map_or_else(
                    || absent("entrance_width"),
                    |by| metres("entrance_width", by.width),
                ),
            ),
            ("length", metres("length", length)),
            ("walked", metres("walked", *walked)),
            (
                "one_way",
                metres(
                    "one_way",
                    (leg.one_way.lower_metres(), leg.one_way.upper_metres()),
                ),
            ),
            (
                "width",
                match &leg.width {
                    Ok(Some(width)) => metres("width", *width),
                    Ok(None) => absent("width"),
                    Err(why) => MemberValue::Undecided { why: why.clone() },
                },
            ),
            ("step", metres("step", (leg.step, leg.step))),
            ("rise", metres("rise", (leg.rise, leg.rise))),
            (
                "slope",
                told((slope, slope), None, evidence.exact, at("slope")),
            ),
            (
                "turn",
                told(
                    (leg.turn, leg.turn),
                    Some(QuantityDimension::PlaneAngle),
                    evidence.exact,
                    at("turn"),
                ),
            ),
        ]);
        let origin = local_origin(context, &leg.object.source);
        for (names, [x, y, z]) in [(START, leg.start), (END, leg.end)] {
            fields.extend(Place::new(origin, [x, y], 0.0, Some((z, z))).fields(names, &at));
        }
        MeasuredMember {
            certain: true,
            exact: evidence.exact,
            fields,
            evidence: vec![evidence.clone()],
        }
    }
}

/// The walks of `space`, found once for every list and object reading them.
fn routes(
    call: &MeasuredCall,
    space: &ObjectId,
    context: &RuleContext<'_>,
) -> Result<Arc<Vec<RouteLegs>>, Unavailable> {
    #[derive(Hash, PartialEq, Eq)]
    struct Of(ObjectId, ArgumentsKey);
    let key = Of(space.clone(), ArgumentsKey::of_keys(call, ASKED));
    MeasuredMemo::of(context.services, key, || {
        let walks = walks(call, context)?;
        if walks.sure == 0 {
            return Err(match walks.targets.first() {
                None => incomplete(message!("nothing is selected for the walk to lead to")),
                Some(target) => incomplete(message!(
                    "whether {target} is where the walk leads is undecided",
                    target = target.subject()
                )),
            });
        }
        starts(call, space, context, &walks)?
            .iter()
            .map(|start| walks.from(start))
            .collect::<Result<Vec<_>, _>>()
            .map(Arc::new)
    })
}

/// The walks of the spaces `from` names that lead over `object` or through it.
/// One that is not known may be one of them, wherever the object is.
fn passing(
    call: &MeasuredCall,
    object: &ObjectId,
    context: &RuleContext<'_>,
) -> Result<Vec<MeasuredMember>, Unavailable> {
    let (sure, maybe) = picked(context, call, "from")?.unwrap_or_default();
    let mut members = Vec::new();
    for (space, certain) in sure
        .iter()
        .map(|space| (space, true))
        .chain(maybe.iter().map(|space| (space, false)))
    {
        let start = MemberValue::Objects {
            objects: vec![space.clone()],
        };
        let routes = match routes(call, space, context) {
            Ok(routes) => routes,
            Err((NotEvaluatedReason::IncompleteEvidence, why)) => {
                let open = || MemberValue::Undecided { why: why.clone() };
                members.push(MeasuredMember {
                    certain: false,
                    exact: false,
                    fields: MemberFields::from([
                        ("start", start),
                        ("route", open()),
                        ("leg", open()),
                        ("through", open()),
                        ("walked", open()),
                    ]),
                    evidence: Vec::new(),
                });
                continue;
            }
            Err(refused) => return Err(refused),
        };
        for (index, walk) in routes.iter().enumerate() {
            let evidence = &walk.evidence;
            let mut walked = (0.0, 0.0);
            for (number, leg) in walk.legs.iter().enumerate() {
                let through = leg.entrance.as_ref().is_some_and(|by| by.object == *object);
                if through || leg.object == *object {
                    let at = |field: &str| {
                        format!("{}#{}.{}:{field}", evidence.locator, index + 1, number + 1)
                    };
                    #[allow(clippy::cast_precision_loss)] // Counts.
                    let count = |field: &str, value: usize| {
                        told((value as f64, value as f64), None, true, at(field))
                    };
                    members.push(MeasuredMember {
                        certain,
                        exact: evidence.exact,
                        fields: MemberFields::from([
                            ("start", start.clone()),
                            ("route", count("route", index + 1)),
                            ("leg", count("leg", number + 1)),
                            (
                                "through",
                                MemberValue::Truth {
                                    value: through,
                                    locator: at("through"),
                                },
                            ),
                            (
                                "walked",
                                told(
                                    walked,
                                    Some(QuantityDimension::Length),
                                    evidence.exact,
                                    at("walked"),
                                ),
                            ),
                        ]),
                        evidence: vec![evidence.clone()],
                    });
                    // Where it is come back to it is passed already.
                    break;
                }
                walked.0 += leg.length.lower_metres();
                walked.1 += leg.length.upper_metres();
            }
        }
    }
    Ok(members)
}

impl MeasuredProvider for RouteLegMeasures {
    fn names(&self) -> &'static [&'static str] {
        &[]
    }

    fn member_lists(&self) -> &'static [&'static str] {
        &[LEGS, PASSING]
    }

    fn measure(
        &self,
        _: &MeasuredCall,
        _: &ObjectId,
        _: &RuleContext<'_>,
    ) -> Result<Measurement, PropertyResolutionError> {
        Err(PropertyResolutionError::InvalidRequest)
    }

    fn members(
        &self,
        call: &MeasuredCall,
        object: &ObjectId,
        context: &RuleContext<'_>,
    ) -> Result<Vec<MeasuredMember>, PropertyResolutionError> {
        if call.name() == PASSING {
            return passing(call, object, context).map_err(refused(PASSING, object));
        }
        let mut members = Vec::new();
        for (index, walk) in routes(call, object, context)
            .map_err(refused(LEGS, object))?
            .iter()
            .enumerate()
        {
            let told = Told {
                space: object,
                route: index + 1,
                walk,
            };
            let mut walked = (0.0, 0.0);
            members
                .extend((0..walk.legs.len()).map(|index| told.member(index, &mut walked, context)));
        }
        Ok(members)
    }
}

#[cfg(test)]
mod tests {
    use axioval_engine::{
        LengthInterval, MetricRouteOutcome, MetricRouteRequest, MetricRoutingError,
        MetricRoutingService,
    };
    use axioval_ir::{Evidence, SourceId};

    use super::*;

    fn at(local: &str, x: f64) -> MetricPoint {
        let source = SourceId::new("cad", "model").unwrap();
        MetricPoint::try_new(ObjectId::new(source, local).unwrap(), [x, 0.0, 0.0]).unwrap()
    }

    /// Walks along x to the nearest target, one way for all of it or, with
    /// more targets than one, for a third.
    struct Straight;

    impl MetricRoutingService for Straight {
        fn route(&self, _: &MetricRouteRequest) -> Result<MetricRouteOutcome, MetricRoutingError> {
            unreachable!("no single route is asked for")
        }

        fn climbs_connectors(&self) -> bool {
            true
        }

        fn route_legs(&self, request: &RouteLegsRequest) -> Result<RouteLegs, MetricRoutingError> {
            let far = |index: usize| request.targets[index].coordinates_metres()[0];
            let target = (0..request.targets.len())
                .min_by(|&a, &b| far(a).total_cmp(&far(b)))
                .unwrap();
            let length = far(target);
            let one_way = if request.targets.len() > 1 {
                length / 3.0
            } else {
                length
            };
            Ok(RouteLegs {
                request: request.clone(),
                target: Some(target),
                legs: vec![RouteLeg {
                    object: request.origin.subject().clone(),
                    climbs: false,
                    entrance: None,
                    length: LengthInterval::exact(length)?,
                    one_way: LengthInterval::exact(one_way)?,
                    width: Ok(None),
                    step: 0.0,
                    rise: 0.0,
                    plan_length: length,
                    turn: 0.0,
                    start: [0.0; 3],
                    end: [length, 0.0, 0.0],
                }],
                evidence: Evidence::exact(request.origin.subject().source.clone(), "walk"),
            })
        }
    }

    /// A target that may be none ends no walk, and as another way out leaves
    /// open how much of it leads one way.
    #[test]
    fn an_undecided_target_leaves_open_what_it_would_change() {
        let routes = MetricRoutingServiceHandle::new(Arc::new(Straight));
        let from = |targets: Vec<MetricPoint>| {
            Walks {
                routes: &routes,
                profile: MobilityProfile::try_new(0.0, 2.0, 0.02, 0.0).unwrap(),
                connectors: ConnectorRouting::try_new(Vec::new(), ClimbLength::slope()).unwrap(),
                targets,
                sure: 1,
                turn: None,
            }
            .from(&at("room", 0.0))
        };
        let settled = from(vec![at("exit", 9.0)]).unwrap();
        assert_eq!(settled.legs[0].one_way, settled.legs[0].length);
        let open = from(vec![at("exit", 9.0), at("perhaps", 12.0)]).unwrap();
        let one_way = open.legs[0].one_way;
        assert!((one_way.lower_metres() - 3.0).abs() < 1e-12);
        assert!((one_way.upper_metres() - 9.0).abs() < 1e-12);
        let (_, why) = from(vec![at("exit", 9.0), at("perhaps", 6.0)]).unwrap_err();
        assert!(why.contains("perhaps"), "{why}");
    }
}
