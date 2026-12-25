//! How far other members run side by side with an object: the member list
//! `parallel_runs` (#601).
//!
//! The axes are the service's ([`axioval_engine::MemberAxes`]), exact but for
//! rounding, which widens every length. Another member whose axes are not
//! known may run beside any object its body comes near: it is listed as an
//! undecided member naming why, unless the boxes of the two bodies lie
//! farther apart than the distance asked.

use std::collections::BTreeSet;
use std::sync::Arc;

use axioval_engine::{
    MeasuredMember, MeasuredMemo, MeasuredProvider, Measurement, MemberAxes,
    MemberAxisServiceHandle, MemberFields, MemberValue, NotEvaluatedReason,
    PropertyResolutionError, ProximityServiceHandle, RuleContext,
};
use axioval_ir::measured::{MeasuredArgument, MeasuredCall, MeasuredSelection};
use axioval_ir::{Evidence, ObjectId, QuantityDimension};

use crate::measured_kinds::{interval, refused, selection};
use crate::support::Unavailable;

/// Measures members running side by side.
pub(crate) struct RunMeasures;

const RUNS: &str = "parallel_runs";

/// A box in space.
type Extent = [[f64; 3]; 2];

/// One of the members measured against.
struct Other {
    object: ObjectId,
    /// Whether it surely is one of them.
    certain: bool,
    axes: Result<MemberAxes, String>,
    extent: Option<Extent>,
}

/// The box about the straight stretches of `axes`; `None` without any.
fn extent(axes: &MemberAxes) -> Option<Extent> {
    axes.axes()
        .iter()
        .flat_map(|axis| &axis.stretches)
        .flat_map(|stretch| [stretch.from, stretch.to])
        .fold(None, |held: Option<Extent>, point| {
            let [low, high] = held.unwrap_or([point, point]);
            Some([
                [0, 1, 2].map(|axis| low[axis].min(point[axis])),
                [0, 1, 2].map(|axis| high[axis].max(point[axis])),
            ])
        })
}

fn apart(a: &Extent, b: &Extent) -> f64 {
    (0..3)
        .map(|axis| {
            (a[0][axis] - b[1][axis])
                .max(b[0][axis] - a[1][axis])
                .max(0.0)
        })
        .fold(0.0, f64::hypot)
}

/// A box surely holding the body of `object`, measured or not.
fn body(context: &RuleContext<'_>, object: &ObjectId) -> Option<Extent> {
    let boxes = context
        .services
        .get::<ProximityServiceHandle>()?
        .enclosing_boxes(object)
        .ok()?;
    boxes
        .into_iter()
        .map(|held| [held.min(), held.max()])
        .reduce(|[low, high], [min, max]| {
            [
                [0, 1, 2].map(|axis| low[axis].min(min[axis])),
                [0, 1, 2].map(|axis| high[axis].max(max[axis])),
            ]
        })
}

fn service<'c>(context: &RuleContext<'c>) -> Result<&'c MemberAxisServiceHandle, Unavailable> {
    context
        .services
        .get::<MemberAxisServiceHandle>()
        .ok_or_else(|| {
            (
                NotEvaluatedReason::MissingService,
                "no member-axis service is registered".to_owned(),
            )
        })
}

/// The members `with` names, read once per run for every object asking.
fn others(context: &RuleContext<'_>, call: &MeasuredCall) -> Result<Arc<Vec<Other>>, Unavailable> {
    #[derive(Hash, PartialEq, Eq)]
    enum Key {
        Kinds(String),
        Picked(BTreeSet<ObjectId>, BTreeSet<ObjectId>),
    }
    let key = match call.argument("with") {
        Some(MeasuredArgument::Objects(picked)) => {
            Key::Picked(picked.matched.clone(), picked.undecided.clone())
        }
        argument => Key::Kinds(format!("{argument:?}")),
    };
    MeasuredMemo::of(context.services, key, || {
        let service = service(context)?;
        let MeasuredSelection {
            matched, undecided, ..
        } = selection(context, call, "with", None)
            .map_err(crate::selection::property_error)?
            .ok_or_else(|| {
                (
                    NotEvaluatedReason::InvalidDeclaration,
                    "the other members are named by `with`".to_owned(),
                )
            })?;
        let mut found = Vec::new();
        for (objects, certain) in [(matched, true), (undecided, false)] {
            for object in objects {
                let axes = service
                    .member_axes(&object)
                    .map_err(|error| error.to_string());
                let extent = match &axes {
                    Ok(axes) => extent(axes),
                    Err(_) => body(context, &object),
                };
                found.push(Other {
                    object,
                    certain,
                    axes,
                    extent,
                });
            }
        }
        Ok(Arc::new(found))
    })
}

const LENGTH: Option<QuantityDimension> = Some(QuantityDimension::Length);

#[allow(clippy::too_many_lines)] // One member, field by field.
fn listed(
    call: &MeasuredCall,
    object: &ObjectId,
    context: &RuleContext<'_>,
) -> Result<(Vec<MeasuredMember>, Vec<Evidence>), Unavailable> {
    let number = |key: &str| match call.argument(key) {
        Some(MeasuredArgument::Length(value) | MeasuredArgument::Number(value)) => Some(*value),
        _ => None,
    };
    let reach = number("distance").unwrap_or(0.0);
    let angle = number("angle").unwrap_or(1.0).to_radians();
    let own = service(context)?
        .member_axes(object)
        .map_err(|error| (NotEvaluatedReason::IncompleteEvidence, error.to_string()))?;
    let own_extent = extent(&own);
    let mut own_body: Option<Option<Extent>> = None;
    let mut members = Vec::new();
    for other in others(context, call)?.iter() {
        if other.object == *object {
            continue;
        }
        let its = match &other.axes {
            Ok(its) => its,
            Err(why) => {
                // Its axis lies in its body, as the object's does in its own.
                let mine = own_body.get_or_insert_with(|| body(context, object));
                let far = mine
                    .as_ref()
                    .zip(other.extent.as_ref())
                    .is_some_and(|(mine, its)| apart(mine, its) > reach);
                if !far {
                    members.push(unknown(other, why));
                }
                continue;
            }
        };
        let off = own.off() + its.off();
        if own_extent
            .as_ref()
            .zip(other.extent.as_ref())
            .is_none_or(|(mine, its)| apart(mine, its) > reach + off)
        {
            continue;
        }
        for (index, axis) in own.axes().iter().enumerate() {
            for against in its.axes() {
                let Some(run) = axis.beside(against, angle, reach, off) else {
                    continue;
                };
                let at = |field: &str| {
                    format!("{RUNS}:{object}#{}->{}:{field}", index + 1, other.object)
                };
                let length = |value: (f64, f64), field: &str| {
                    MemberValue::Measured(interval(value, LENGTH, true, at(field)))
                };
                let within = |value: f64| ((value - 2.0 * off).max(0.0), value + 2.0 * off);
                let absent =
                    |field: &str| MemberValue::Measured(Measurement::Absent { locator: at(field) });
                let clear = axis.radius.zip(against.radius).map(|(a, b)| {
                    let (low, high) = within(run.distance);
                    ((low - a - b).max(0.0), (high - a - b).max(0.0))
                });
                #[allow(clippy::cast_precision_loss)] // A few bars.
                let number = (index + 1) as f64;
                let end = |value: Option<f64>, field: &str| {
                    value.map_or_else(|| absent(field), |value| length(within(value), field))
                };
                members.push(MeasuredMember {
                    certain: other.certain,
                    exact: true,
                    fields: MemberFields::from([
                        (
                            "axis",
                            MemberValue::Measured(interval(
                                (number, number),
                                None,
                                true,
                                at("axis"),
                            )),
                        ),
                        (
                            "axis_distance",
                            length(within(run.distance), "axis_distance"),
                        ),
                        (
                            "clear_distance",
                            clear.map_or_else(
                                || absent("clear_distance"),
                                |clear| length(clear, "clear_distance"),
                            ),
                        ),
                        ("from", end(run.span.map(|span| span.0), "from")),
                        (
                            "other",
                            MemberValue::Objects {
                                objects: vec![other.object.clone()],
                            },
                        ),
                        ("overlap", length(run.length, "overlap")),
                        ("to", end(run.span.map(|span| span.1), "to")),
                    ]),
                    evidence: vec![its.evidence().clone()],
                });
            }
        }
    }
    Ok((members, vec![own.evidence().clone()]))
}

/// A member that may run beside the object, its axes not known.
fn unknown(other: &Other, why: &str) -> MeasuredMember {
    let undecided = || MemberValue::Undecided {
        why: why.to_owned(),
    };
    MeasuredMember {
        certain: false,
        exact: true,
        fields: MemberFields::from([
            ("axis", undecided()),
            ("axis_distance", undecided()),
            ("clear_distance", undecided()),
            ("from", undecided()),
            (
                "other",
                MemberValue::Objects {
                    objects: vec![other.object.clone()],
                },
            ),
            ("overlap", undecided()),
            ("to", undecided()),
        ]),
        evidence: Vec::new(),
    }
}

impl MeasuredProvider for RunMeasures {
    fn names(&self) -> &'static [&'static str] {
        &[]
    }

    fn member_lists(&self) -> &'static [&'static str] {
        &[RUNS]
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
        self.members_cited(call, object, context)
            .map(|(members, _)| members)
    }

    fn members_cited(
        &self,
        call: &MeasuredCall,
        object: &ObjectId,
        context: &RuleContext<'_>,
    ) -> Result<(Vec<MeasuredMember>, Vec<Evidence>), PropertyResolutionError> {
        listed(call, object, context).map_err(refused(call.name(), object))
    }
}
