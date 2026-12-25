//! What `reach-overlap` is composed of, as measured values any expression
//! may read:
//!
//! - `stated_length`: the length an object states under a property, `null`
//!   where it states none (absent, null or blank);
//! - `reach_overlaps`, a member list: each counterpart whose reach disc may
//!   overlap the object's in plan ([`crate::reach_disc`]), how deep, and,
//!   where an elevation is asked for, how far the two differ in it.
//!
//! The counterparts' discs are read once per rule, and an object's
//! elevation once, only where some pair needs it.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};

use axioval_engine::{
    MeasuredMember, MeasuredProvider, Measurement, MemberValue, NotEvaluatedReason,
    PropertyResolutionError, RuleContext, VerticalExtentServiceHandle,
};
use axioval_ir::measured::MeasuredCall;
use axioval_ir::{Evidence, ObjectId, QuantityDimension};

use crate::measured_kinds::{interval, latest, property, refused, refused_field, selection};
use crate::reach_disc::{self, Disc, NoDisc, Span, Stated};
use crate::support::{PropertyRef, Unavailable, invalid};

/// Measures `stated_length` and lists `reach_overlaps`.
pub(crate) struct ReachMeasures;

const LENGTH: &str = "stated_length";
const OVERLAPS: &str = "reach_overlaps";

/// How an object's elevation is read.
#[derive(Clone, Copy)]
enum Height<'c> {
    Property(PropertyRef<'c>),
    Top,
}

/// An elevation with what it was read from, or why it is not known.
type Elevation = Result<(Span, Vec<Evidence>), Unavailable>;

impl<'c> Height<'c> {
    /// How `call` asks for elevations; `None` where it asks for none.
    fn of(call: &'c MeasuredCall) -> Result<Option<Self>, Unavailable> {
        Ok(
            match (
                call.choice("elevation"),
                property(call, "elevation_property"),
            ) {
                (None, None) => None,
                (None | Some("property"), Some(stated)) => Some(Self::Property(stated)),
                (Some("property"), None) => {
                    return Err(invalid("elevation `property` needs `elevation_property`"));
                }
                (Some(_), None) => Some(Self::Top),
                (Some(_), Some(_)) => {
                    return Err(invalid(
                        "elevation_property applies only to elevation `property`",
                    ));
                }
            },
        )
    }

    fn read(self, context: &RuleContext<'_>, object: &ObjectId) -> Elevation {
        match self {
            Self::Property(stated) => match reach_disc::length(context, object, stated) {
                Stated::Length(span, evidence) => Ok((span, evidence)),
                Stated::Missing(_) => Err(not_stated(stated, object)),
                Stated::Unknown(unavailable) => Err(unavailable),
            },
            Self::Top => {
                let service = context
                    .services
                    .get::<VerticalExtentServiceHandle>()
                    .ok_or_else(|| {
                        (
                            NotEvaluatedReason::MissingService,
                            "vertical-extent service is not registered".to_owned(),
                        )
                    })?;
                let extent = service.measure_vertical_extent(object).map_err(|error| {
                    let (reason, why) = crate::orientation::extent_unavailable(&error);
                    (
                        reason,
                        message!("the top of {object} cannot be measured: {why}", object, why),
                    )
                })?;
                let top = extent.top();
                Ok((
                    (top.lower_metres(), top.upper_metres()),
                    vec![extent.evidence().clone()],
                ))
            }
        }
    }
}

fn not_stated(property: PropertyRef<'_>, object: &ObjectId) -> Unavailable {
    (
        NotEvaluatedReason::IncompleteEvidence,
        message!("{property} of {object} is not stated", property, object),
    )
}

/// The disc of `object`, or why it is not known.
fn disc(
    context: &RuleContext<'_>,
    object: &ObjectId,
    reach: PropertyRef<'_>,
) -> Result<Disc, Unavailable> {
    Disc::of(context, object, reach).map_err(|why| match why {
        NoDisc::Missing(_) => not_stated(reach, object),
        NoDisc::Unknown(unavailable) => unavailable,
    })
}

/// A counterpart: why it may be none, where the selection leaves it
/// undecided, and its disc.
struct Counterpart {
    undecided: Option<String>,
    disc: Result<Disc, Unavailable>,
}

/// What a rule's objects share.
struct Reaches {
    counterparts: BTreeMap<ObjectId, Counterpart>,
    elevations: Mutex<BTreeMap<ObjectId, Arc<Elevation>>>,
}

impl Reaches {
    /// The counterparts `call` names, their discs read once for the rule.
    fn of(
        context: &RuleContext<'_>,
        call: &MeasuredCall,
        reach: PropertyRef<'_>,
    ) -> Arc<Result<Self, Unavailable>> {
        #[derive(Hash, PartialEq, Eq)]
        struct Latest;
        latest(context, Latest, call, || {
            let picked = selection(context, call, "counterparts", None)
                .map_err(|error| (NotEvaluatedReason::IncompleteEvidence, error.to_string()))?
                .ok_or_else(|| invalid("`counterparts` is required"))?;
            let sure = picked.matched.iter().map(|object| (object, None));
            let undecided = picked.undecided.iter().map(|object| {
                let why = picked
                    .reasons
                    .get(object)
                    .map_or_else(String::new, |(_, why)| message!(" ({why})", why));
                (
                    object,
                    Some(message!(
                        "whether {object} is a counterpart is undecided{why}",
                        object,
                        why
                    )),
                )
            });
            Ok(Self {
                counterparts: sure
                    .chain(undecided)
                    .map(|(object, undecided)| {
                        let disc = disc(context, object, reach);
                        (object.clone(), Counterpart { undecided, disc })
                    })
                    .collect(),
                elevations: Mutex::default(),
            })
        })
    }

    fn elevation(
        &self,
        context: &RuleContext<'_>,
        object: &ObjectId,
        height: Height<'_>,
    ) -> Arc<Elevation> {
        let known = |held: &BTreeMap<ObjectId, Arc<Elevation>>| held.get(object).cloned();
        let lock = || {
            self.elevations
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
        };
        if let Some(elevation) = known(&lock()) {
            return elevation;
        }
        // Read outside the lock: a measurement may take long.
        let read = Arc::new(height.read(context, object));
        lock().entry(object.clone()).or_insert(read).clone()
    }
}

/// Whether two discs overlap: surely, or why it is not decided; `None`
/// where they surely do not. Overlapping by no more than the rounding of
/// the coordinates and radii is touching, which is no overlap.
fn overlap(own: &Disc, other: &Disc, counterpart: &ObjectId) -> Option<Result<(), String>> {
    let gap = own.gap(other);
    let touching = -own.rounding(other);
    if gap.0 >= touching {
        None
    } else if gap.1 < touching {
        Some(Ok(()))
    } else {
        Some(Err(message!(
            "its disc and that of {counterpart} lie between {gap:.4} and {gap_2:.4} m apart, negative where they overlap",
            counterpart,
            gap = gap.0,
            gap_2 = gap.1
        )))
    }
}

fn length(name: &str, at: &str, span: Span, exact: bool) -> MemberValue {
    MemberValue::Measured(interval(
        span,
        Some(QuantityDimension::Length),
        exact,
        format!("{OVERLAPS}:{at}:{name}"),
    ))
}

fn absent(name: &str, at: &str) -> MemberValue {
    MemberValue::Measured(Measurement::Absent {
        locator: format!("{OVERLAPS}:{at}:{name}"),
    })
}

/// The pair of `object` and one counterpart; `None` where their discs
/// surely do not overlap.
fn pair(
    context: &RuleContext<'_>,
    (object, own): (&ObjectId, &Disc),
    (id, counterpart): (&ObjectId, &Counterpart),
    (reaches, height): (&Reaches, Option<Height<'_>>),
) -> Result<Option<MeasuredMember>, Unavailable> {
    let at = format!("{object}:{id}");
    let mut fields: BTreeMap<&'static str, MemberValue> = BTreeMap::from([(
        "counterpart",
        MemberValue::Objects {
            objects: vec![id.clone()],
        },
    )]);
    let mut evidence = own.evidence.clone();
    let doubt = match &counterpart.disc {
        Err((reason, why)) => {
            // Its reach is not known: the pair is open whatever else is.
            let why = message!("the reach of {id} is not known: {why}", id, why);
            fields.extend(refused_field("overlaps", (reason.clone(), why.clone())));
            for name in ["depth", "difference"] {
                fields.insert(name, MemberValue::Undecided { why: why.clone() });
            }
            fields.insert("rounding", absent("rounding", &at));
            fields.insert("doubt", MemberValue::Text { text: why });
            return Ok(Some(MeasuredMember {
                certain: true,
                exact: evidence.iter().all(|cited| cited.exact),
                fields: fields.into(),
                evidence,
            }));
        }
        Ok(disc) => {
            let Some(overlap) = overlap(own, disc, id) else {
                return Ok(None);
            };
            evidence.extend(disc.evidence.iter().cloned());
            let gap = own.gap(disc);
            let exact = evidence.iter().all(|cited| cited.exact);
            fields.insert("depth", length("depth", &at, (-gap.1, -gap.0), exact));
            counterpart.undecided.clone().or(overlap.err())
        }
    };
    fields.insert(
        "overlaps",
        match &doubt {
            None => MemberValue::Truth {
                value: true,
                locator: format!("{OVERLAPS}:{at}:overlaps"),
            },
            Some(why) => MemberValue::Undecided { why: why.clone() },
        },
    );
    fields.insert(
        "doubt",
        MemberValue::Text {
            text: doubt.unwrap_or_default(),
        },
    );
    let (mut difference, mut rounding) = (absent("difference", &at), absent("rounding", &at));
    if let Some(height) = height {
        let own_height = reaches.elevation(context, object, height);
        let (own_span, own_cited) = own_height.as_ref().as_ref().map_err(Clone::clone)?;
        match reaches.elevation(context, id, height).as_ref() {
            Ok((span, cited)) => {
                evidence.extend(own_cited.iter().chain(cited).cloned());
                let exact = own_cited.iter().chain(cited).all(|cited| cited.exact);
                let apart = reach_disc::difference(*own_span, *span);
                let magnitude = [own_span.0, own_span.1, span.0, span.1]
                    .into_iter()
                    .fold(0.0_f64, |most, metres| most.max(metres.abs()));
                let allowed = reach_disc::rounding(magnitude);
                difference = length("difference", &at, apart, exact);
                rounding = length("rounding", &at, (allowed, allowed), true);
            }
            Err((reason, why)) => {
                let why = message!("the elevation of {id} is not known: {why}", id, why);
                let [undecided, stated] = refused_field("difference", (reason.clone(), why));
                difference = undecided.1;
                fields.insert(stated.0, stated.1);
            }
        }
    }
    fields.insert("difference", difference);
    fields.insert("rounding", rounding);
    Ok(Some(MeasuredMember {
        certain: true,
        exact: evidence.iter().all(|cited| cited.exact),
        fields: fields.into(),
        evidence,
    }))
}

/// Each counterpart whose disc may overlap `object`'s, by identity.
fn overlaps(
    call: &MeasuredCall,
    object: &ObjectId,
    context: &RuleContext<'_>,
) -> Result<Vec<MeasuredMember>, Unavailable> {
    let reach = property(call, "reach").ok_or_else(|| invalid("`reach` is required"))?;
    let height = Height::of(call)?;
    let own = disc(context, object, reach)?;
    let reaches = Reaches::of(context, call, reach);
    let reaches = reaches.as_ref().as_ref().map_err(Clone::clone)?;
    let mut members = Vec::new();
    for (id, counterpart) in &reaches.counterparts {
        if id != object {
            members.extend(pair(
                context,
                (object, &own),
                (id, counterpart),
                (reaches, height),
            )?);
        }
    }
    Ok(members)
}

/// The length `object` states.
fn stated(
    call: &MeasuredCall,
    object: &ObjectId,
    context: &RuleContext<'_>,
) -> Result<Measurement, Unavailable> {
    let property = property(call, "property").ok_or_else(|| invalid("`property` is required"))?;
    let locator = |cited: &[Evidence]| {
        cited.first().map_or_else(
            || format!("{LENGTH}:{object}"),
            |cited| cited.locator.clone(),
        )
    };
    match reach_disc::length(context, object, property) {
        Stated::Length(span, cited) => Ok(interval(
            span,
            Some(QuantityDimension::Length),
            cited.iter().all(|cited| cited.exact),
            locator(&cited),
        )),
        Stated::Missing(cited) => Ok(Measurement::Absent {
            locator: locator(&cited),
        }),
        Stated::Unknown(unavailable) => Err(unavailable),
    }
}

impl MeasuredProvider for ReachMeasures {
    fn names(&self) -> &'static [&'static str] {
        &[LENGTH]
    }

    fn member_lists(&self) -> &'static [&'static str] {
        &[OVERLAPS]
    }

    fn measure(
        &self,
        call: &MeasuredCall,
        object: &ObjectId,
        context: &RuleContext<'_>,
    ) -> Result<Measurement, PropertyResolutionError> {
        stated(call, object, context).map_err(refused(call.name(), object))
    }

    fn members(
        &self,
        call: &MeasuredCall,
        object: &ObjectId,
        context: &RuleContext<'_>,
    ) -> Result<Vec<MeasuredMember>, PropertyResolutionError> {
        overlaps(call, object, context).map_err(refused(call.name(), object))
    }
}
