//! Sums along one route through a distribution network: `network_count`,
//! `network_length`, `network_sum`, `network_volume` and the member list
//! `network_routes`.
//!
//! The routes are the engine's ([`axioval_engine::FlowGraph::routes`]): from
//! the element measured to an element `to` names, in flow direction, against
//! it or either way, no element passed twice. What an element adds is 1, or
//! the value it states, has measured or derives; **neither the element
//! measured nor the end adds anything**, whatever either states: the water
//! between a heater and a tap is not the heater's own. An element `elements`
//! does not name adds nothing, and one it cannot decide adds its value or
//! nothing.
//!
//! What cannot be told stays open. An element of unknown value that may lie
//! on a route leaves the sum without a bound, so it is not evaluated and
//! names the element; an end only possibly reached widens the value towards
//! what it could make it, and where no end is surely reached the value is
//! not evaluated. No end reached at all is `null`, never zero: zero is an
//! end beside the element, with nothing counting between.

use axioval_ir::wording::Listed as _;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use axioval_engine::expression::{Interval, Value};
use axioval_engine::{
    Citation, EndRoute, FlowGraphs, MeasuredMember, MeasuredProvider, Measurement, MemberValue,
    NotEvaluatedReason, PropertyResolutionError, RouteQuery, RouteRefusal, Routes, RuleContext,
    TraversalDirection,
};
use axioval_ir::measured::{MeasuredCall, MeasuredSelection};
use axioval_ir::{Evidence, ObjectId, QuantityDimension};

use crate::measured_kinds::{interval, property, refused, selection_cow};
use crate::selection::object_by_id;
use crate::support::{PropertyRef, Resolved, Unavailable, invalid, resolve};

/// Measures the sums along a route.
pub(crate) struct NetworkRouteMeasures;

const COUNT: &str = "network_count";
const LENGTH: &str = "network_length";
const SUM: &str = "network_sum";
const VOLUME: &str = "network_volume";
const ROUTES: &str = "network_routes";

/// What is summed: a plain number, a length or a volume.
type Dimension = Option<QuantityDimension>;

const SUMMED: [(&str, Dimension, &str); 3] = [
    ("sum", None, "plain numbers"),
    ("length", Some(QuantityDimension::Length), "lengths"),
    ("volume", Some(QuantityDimension::Volume), "volumes"),
];

/// How a message names values of `dimension`.
fn plural(dimension: Dimension) -> &'static str {
    SUMMED
        .iter()
        .find(|(_, summed, _)| *summed == dimension)
        .map_or("other quantities", |(.., words)| *words)
}

/// What the elements met add, as each is read.
struct Contributions<'a> {
    context: &'a RuleContext<'a>,
    /// Which elements count; every one where `None`.
    elements: Option<&'a MeasuredSelection>,
    /// The property each adds; 1 where `None`.
    value: Option<PropertyRef<'a>>,
    /// The dimension the values are of, once known.
    dimension: Option<Dimension>,
    /// Whether every contribution is known exactly.
    exact: bool,
    evidence: BTreeMap<ObjectId, Vec<Evidence>>,
    unknown: BTreeMap<ObjectId, Unavailable>,
}

impl Contributions<'_> {
    /// What `element` adds; `None` where it cannot be told, noting why.
    fn of(&mut self, element: &ObjectId) -> Option<Interval> {
        let nothing = Interval::point(0.0);
        let sure = match self.elements {
            None => true,
            Some(elements) if elements.matched.contains(element) => true,
            Some(elements)
                if elements.undecided.contains(element)
                    || object_by_id(self.context, element).is_none() =>
            {
                self.exact = false;
                false
            }
            Some(_) => return Some(nothing),
        };
        let own = match self.value {
            None => Interval::point(1.0),
            Some(property) => match self.read(element, property) {
                Ok(own) => own,
                Err(why) => {
                    self.exact = false;
                    self.unknown.insert(element.clone(), why);
                    return None;
                }
            },
        };
        Some(if sure { own } else { own.hull(nothing) })
    }

    fn read(
        &mut self,
        element: &ObjectId,
        property: PropertyRef<'_>,
    ) -> Result<Interval, Unavailable> {
        let object = object_by_id(self.context, element).ok_or_else(|| {
            (
                NotEvaluatedReason::IncompleteEvidence,
                message!("{element} is not in the project", element),
            )
        })?;
        let unreadable =
            |why: String| message!("{property} of {element}: {why}", property, element, why);
        let resolved = resolve(self.context, object, property)
            .map_err(|(reason, why)| (reason, unreadable(why)))?;
        let missing = || {
            (
                NotEvaluatedReason::IncompleteEvidence,
                message!("{element} states no {property}", element, property),
            )
        };
        let evidence = resolved.evidence();
        let Resolved::Present(found) = resolved else {
            return Err(missing());
        };
        let refused = |why: String| (NotEvaluatedReason::InvalidEvidence, why);
        let value = Value::from_property(&found.value).map_err(|why| refused(unreadable(why)))?;
        let (value, dimension) = match value {
            Value::Null => return Err(missing()),
            Value::Number { value, unit } => {
                let dimension = if unit.is_plain() {
                    Some(None)
                } else {
                    unit.dimension()
                        .ok()
                        .flatten()
                        .filter(|unit| {
                            matches!(unit, QuantityDimension::Length | QuantityDimension::Volume)
                        })
                        .map(Some)
                };
                (value, dimension)
            }
            other => {
                return Err(refused(message!(
                    "{property} of {element} is {kind}, not a number",
                    property,
                    element,
                    kind = other.kind()
                )));
            }
        };
        let expected = self.dimension;
        match dimension {
            Some(dimension) if expected.is_none_or(|expected| expected == dimension) => {
                self.dimension = Some(dimension);
            }
            _ => {
                return Err(refused(match expected {
                    Some(expected) => message!(
                        "{property} of {element} is not one of the {expected} summed",
                        property,
                        element,
                        expected = plural(expected)
                    ),
                    None => message!(
                        "{property} of {element} is no plain number, length or volume",
                        property,
                        element
                    ),
                }));
            }
        }
        self.exact &= evidence.iter().all(|item| item.exact);
        self.evidence.insert(element.clone(), evidence);
        Ok(value)
    }

    /// Why nothing bounds the sum along `route`.
    fn why_unbounded(&self, route: &EndRoute) -> Unavailable {
        route
            .unknown
            .iter()
            .find_map(|element| self.unknown.get(element))
            .map_or_else(
                || {
                    (
                        NotEvaluatedReason::InvalidEvidence,
                        "the sum along a route is not finite".to_owned(),
                    )
                },
                |(reason, why)| {
                    (
                        reason.clone(),
                        message!("what an element on a route adds is unknown: {why}", why),
                    )
                },
            )
    }

    /// The evidence of `route`: its connections and what its elements add.
    fn cited(&self, route: &EndRoute) -> Vec<Evidence> {
        let values = route
            .via
            .iter()
            .filter_map(|element| self.evidence.get(element))
            .flatten();
        route.evidence.iter().chain(values).cloned().collect()
    }
}

/// The routes `call` asks for from `object`, and what was read for them.
struct Read<'a> {
    ends: &'a MeasuredSelection,
    routes: Routes,
    contributions: Contributions<'a>,
    greatest: bool,
}

impl Read<'_> {
    /// Whether the sums are known but for rounding.
    fn exact(&self) -> bool {
        self.routes.decided
            && self.contributions.exact
            && self
                .routes
                .ends
                .iter()
                .all(|route| self.ends.matched.contains(&route.end))
    }

    /// Why `route` is no sure one: how its end is reached, or whether it
    /// is an end.
    fn doubt(&self, route: &EndRoute) -> Unavailable {
        if let Some(why) = &route.doubt {
            return (NotEvaluatedReason::IncompleteEvidence, why.clone());
        }
        match self.ends.reasons.get(&route.end) {
            Some((reason, why)) => (
                reason.clone(),
                message!(
                    "whether {end} is an end is undecided: {why}",
                    end = route.end,
                    why
                ),
            ),
            None => (
                NotEvaluatedReason::IncompleteEvidence,
                message!("whether {end} is an end is undecided", end = route.end),
            ),
        }
    }
}

/// Reads the routes and passes them to `answer`.
fn read<T>(
    call: &MeasuredCall,
    object: &ObjectId,
    context: &RuleContext<'_>,
    dimension: Option<Dimension>,
    answer: impl FnOnce(&Read<'_>) -> Result<T, Unavailable>,
) -> Result<T, PropertyResolutionError> {
    let refuse = refused(call.name(), object);
    let graphs = context.services.get::<Arc<FlowGraphs>>().ok_or_else(|| {
        refuse((
            NotEvaluatedReason::MissingService,
            "no distribution network service is registered".into(),
        ))
    })?;
    let ends =
        selection_cow(context, call, "to")?.ok_or_else(|| refuse(invalid("`to` is required")))?;
    let elements = selection_cow(context, call, "elements")?;
    let graph = graphs
        .graph(&object.source)
        .map_err(|why| refuse((NotEvaluatedReason::BackendUnavailable, why)))?;
    let mut contributions = Contributions {
        context,
        elements: elements.as_deref(),
        value: property(call, "value"),
        dimension,
        exact: true,
        evidence: BTreeMap::new(),
        unknown: BTreeMap::new(),
    };
    let greatest = call.choice("measure") != Some("least");
    let routes = graph
        .routes(
            &RouteQuery {
                from: object,
                direction: match call.choice("direction") {
                    Some("upstream") => TraversalDirection::Backward,
                    Some("either") => TraversalDirection::Either,
                    _ => TraversalDirection::Forward,
                },
                greatest,
                ends: &ends.matched,
                possible_ends: &ends.undecided,
            },
            &mut |element| contributions.of(element),
        )
        .map_err(|refusal| {
            refuse(match refusal {
                RouteRefusal::Undecided(why) => (NotEvaluatedReason::IncompleteEvidence, why),
                RouteRefusal::TooMany(why) => (NotEvaluatedReason::ResourceLimit, why),
            })
        })?;
    answer(&Read {
        ends: &ends,
        routes,
        contributions,
        greatest,
    })
    .map_err(refuse)
}

/// Where the sum along `route` was measured: its end and the elements
/// passed, in order.
fn locator(name: &str, object: &ObjectId, route: &EndRoute) -> String {
    let via: Vec<String> = route.via.iter().map(ToString::to_string).collect();
    format!("{name}:{object}->{};via={}", route.end, via.join(","))
}

/// The greatest or least sum over every end.
fn overall(
    name: &str,
    dimension: Dimension,
    object: &ObjectId,
    read: &Read<'_>,
) -> Result<(Measurement, Citation), Unavailable> {
    let ends = &read.routes.ends;
    let evidence = read.routes.evidence.clone();
    let Some(first) = ends.first() else {
        return Ok((
            Measurement::Absent {
                locator: format!("{name}:{object}->none"),
            },
            Citation {
                evidence,
                ..Citation::default()
            },
        ));
    };
    // An end surely reached bounds the sum on one side, every end that may
    // be on the other.
    let further = |far: f64, than: f64| {
        if read.greatest {
            far > than
        } else {
            far < than
        }
    };
    let near = |route: &EndRoute| {
        if read.greatest {
            route.lower
        } else {
            route.upper
        }
    };
    let far = |route: &EndRoute| {
        if read.greatest {
            route.upper
        } else {
            route.lower
        }
    };
    let mut proven: Option<&EndRoute> = None;
    for route in ends.iter().filter(|route| route.certain) {
        if proven.is_none_or(|known| further(near(route), near(known))) {
            proven = Some(route);
        }
    }
    let Some(proven) = proven else {
        return Err(read.doubt(first));
    };
    let mut outer = first;
    for route in ends {
        if further(far(route), far(outer)) {
            outer = route;
        }
    }
    for (bound, route) in [(far(outer), outer), (near(proven), proven)] {
        if !bound.is_finite() {
            return Err(read.contributions.why_unbounded(route));
        }
    }
    let (near, far) = (near(proven), far(outer));
    let mut related = proven.via.clone();
    related.push(proven.end.clone());
    related.sort();
    Ok((
        interval(
            if read.greatest {
                (near, far)
            } else {
                (far, near)
            },
            dimension,
            read.exact(),
            locator(name, object, proven),
        ),
        Citation {
            related,
            evidence: evidence
                .into_iter()
                .chain(read.contributions.cited(proven))
                .collect(),
            ..Citation::default()
        },
    ))
}

/// The items of `network_routes`: one per end that may be reached.
fn items(object: &ObjectId, read: &Read<'_>) -> Vec<MeasuredMember> {
    let exact = read.exact();
    let counting = read.contributions.value.is_none();
    // What the values read are; anything, where none lies on a route.
    let summed = read.contributions.dimension;
    read.routes
        .ends
        .iter()
        .map(|route| {
            let at = locator(ROUTES, object, route);
            let along = |dimension: Dimension| {
                if route.lower.is_finite() && route.upper.is_finite() {
                    MemberValue::Measured(interval(
                        (route.lower, route.upper),
                        dimension,
                        exact,
                        at.clone(),
                    ))
                } else {
                    MemberValue::Undecided {
                        why: read.contributions.why_unbounded(route).1,
                    }
                }
            };
            let undecided = |why: String| MemberValue::Undecided { why };
            let count = if counting {
                along(None)
            } else {
                undecided("a `value` is summed, the elements are not counted".to_owned())
            };
            let mut fields = BTreeMap::from([("count", count)]);
            for (field, dimension, _) in SUMMED {
                let value = if counting {
                    undecided("no `value` is summed, only the elements are counted".to_owned())
                } else {
                    match summed {
                        Some(summed) if summed != dimension => undecided(message!(
                            "the values summed are {summed}",
                            summed = plural(summed)
                        )),
                        _ => along(dimension),
                    }
                };
                fields.insert(field, value);
            }
            let passed: BTreeSet<ObjectId> = route.via.iter().cloned().collect();
            let route_text = std::iter::once(object)
                .chain(&route.via)
                .chain([&route.end])
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .listed(" → ");
            fields.insert(
                "end",
                MemberValue::Objects {
                    objects: vec![route.end.clone()],
                },
            );
            fields.insert(
                "elements",
                MemberValue::Objects {
                    objects: passed.into_iter().collect(),
                },
            );
            fields.insert("route", MemberValue::Text { text: route_text });
            MeasuredMember {
                certain: route.certain,
                exact,
                fields: fields.into(),
                evidence: read.contributions.cited(route),
            }
        })
        .collect()
}

impl MeasuredProvider for NetworkRouteMeasures {
    fn names(&self) -> &'static [&'static str] {
        &[COUNT, LENGTH, SUM, VOLUME]
    }

    fn member_lists(&self) -> &'static [&'static str] {
        &[ROUTES]
    }

    fn measure(
        &self,
        call: &MeasuredCall,
        object: &ObjectId,
        context: &RuleContext<'_>,
    ) -> Result<Measurement, PropertyResolutionError> {
        self.measure_cited(call, object, context)
            .map(|(measurement, _)| measurement)
    }

    fn measure_cited(
        &self,
        call: &MeasuredCall,
        object: &ObjectId,
        context: &RuleContext<'_>,
    ) -> Result<(Measurement, Citation), PropertyResolutionError> {
        let dimension = call.descriptor.dimension;
        read(call, object, context, Some(dimension), |read| {
            overall(call.name(), dimension, object, read)
        })
    }

    fn members(
        &self,
        call: &MeasuredCall,
        object: &ObjectId,
        context: &RuleContext<'_>,
    ) -> Result<Vec<MeasuredMember>, PropertyResolutionError> {
        self.members_cited(call, object, context)
            .map(|(members, _)| members)
    }

    fn members_cited(
        &self,
        call: &MeasuredCall,
        object: &ObjectId,
        context: &RuleContext<'_>,
    ) -> Result<(Vec<MeasuredMember>, Vec<Evidence>), PropertyResolutionError> {
        read(call, object, context, None, |read| {
            Ok((items(object, read), read.routes.evidence.clone()))
        })
    }
}
