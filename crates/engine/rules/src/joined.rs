//! What several objects measure as one, and where a plan or a body centres
//! (#647, #652): `joined_outline`, `centroid` and `centre_distance`.
//!
//! Which of several objects belong together may be open. Each way to settle it
//! is measured, and a measure holds what it is in every one: its sides may grow
//! or shrink with one object more, so no bound is taken from the most or the
//! fewest alone.

use std::collections::BTreeSet;
use std::sync::Arc;

use axioval_engine::{
    DerivedGroups, MeasuredMember, MeasuredProvider, Measurement, MemberFields, MemberValue,
    Membership, NotEvaluatedReason, PlanAreaServiceHandle, PlanFigure, PlanSpan,
    PlanSpanServiceHandle, PropertyResolutionError, ProximityServiceHandle, RuleContext,
    VerticalExtentServiceHandle,
};
use axioval_ir::measured::{MeasuredArgument, MeasuredCall};
use axioval_ir::wording::Listed as _;
use axioval_ir::{Evidence, Object, ObjectId, QuantityDimension};

use crate::measured_kinds::{refused, selection};
use crate::support::{Traversal, Unavailable, local_origin};

/// Measures joined outlines and centres.
pub(crate) struct JoinedMeasures;

const LIST: &str = "joined_outline";
const CENTROID: &str = "centroid";
const CENTRE_DISTANCE: &str = "centre_distance";

/// The most open members all of whose combinations are measured.
const OPEN: usize = 6;

/// Bounds this near are one number, rounded.
const ROUNDED: f64 = 1.0e-6;

fn incomplete(why: String) -> Unavailable {
    (NotEvaluatedReason::IncompleteEvidence, why)
}

fn service<'c, T: std::any::Any + Send + Sync>(
    context: &'c RuleContext<'_>,
    name: &str,
) -> Result<&'c T, Unavailable> {
    context.services.get::<T>().ok_or_else(|| {
        (
            NotEvaluatedReason::MissingService,
            message!("the {service} service is not registered", service = name),
        )
    })
}

fn told(
    (lower, upper): (f64, f64),
    dimension: Option<QuantityDimension>,
    exact: bool,
    locator: String,
) -> Measurement {
    if exact && upper - lower <= ROUNDED {
        Measurement::Rounded {
            lower,
            upper,
            dimension,
            locator,
        }
    } else {
        Measurement::Cited {
            lower,
            upper,
            dimension,
            locator,
            exact,
        }
    }
}

/// The objects taken together, and those that may be among them.
fn members(
    call: &MeasuredCall,
    object: &ObjectId,
    context: &RuleContext<'_>,
) -> Result<[BTreeSet<ObjectId>; 2], Unavailable> {
    let picked = selection(context, call, "of", None).map_err(crate::selection::property_error)?;
    let reached = match call.argument("path") {
        Some(MeasuredArgument::Path(steps)) => {
            let everything: Vec<&Object> = context.project.objects().collect();
            let (found, _) = Traversal::path(steps)?.related(context, object, &everything)?;
            Some(found.into_iter().collect::<BTreeSet<ObjectId>>())
        }
        _ => None,
    };
    Ok(match (picked, reached) {
        (Some(picked), None) => [picked.matched, picked.undecided],
        (Some(picked), Some(reached)) => {
            [&picked.matched, &picked.undecided].map(|found| found & &reached)
        }
        (None, Some(reached)) => [reached, BTreeSet::new()],
        (None, None) => grouped(context, object)
            .unwrap_or_else(|| [BTreeSet::from([object.clone()]), BTreeSet::new()]),
    })
}

/// The members of a derived group and those that may be: a group not known
/// completely may have any object that no complete group has.
fn grouped(context: &RuleContext<'_>, object: &ObjectId) -> Option<[BTreeSet<ObjectId>; 2]> {
    let groups = context.services.get::<Arc<DerivedGroups>>()?;
    let (grouping, group) = groups.group(object)?;
    let sure: BTreeSet<ObjectId> = group.members().iter().cloned().collect();
    let derived = groups.grouping(grouping)?;
    let open = |found: &ObjectId| match derived.membership(found) {
        Some(Membership::Undecided(..)) => true,
        Some(Membership::Grouped(other, _)) => {
            other != object
                && derived
                    .group(other)
                    .is_some_and(|other| other.undecided().is_some())
        }
        Some(Membership::Ungrouped(_)) | None => false,
    };
    let open = if group.undecided().is_none() {
        BTreeSet::new()
    } else {
        context
            .project
            .objects()
            .map(|candidate| &candidate.id)
            .filter(|id| id.source == object.source && !sure.contains(*id) && open(id))
            .cloned()
            .collect()
    };
    Some([sure, open])
}

/// The bounds on each measure, in the order of [`FIELDS`].
type Measures = [(f64, f64); FIELDS.len()];

/// The measures of one way to settle who belongs.
fn measured(
    objects: &BTreeSet<ObjectId>,
    context: &RuleContext<'_>,
) -> Result<(Measures, Vec<Evidence>), Unavailable> {
    let areas = service::<PlanAreaServiceHandle>(context, "plan-area")?;
    let heights = service::<VerticalExtentServiceHandle>(context, "vertical-extent")?;
    let listed: Vec<ObjectId> = objects.iter().cloned().collect();
    let outline = areas
        .measure_footprint_outline(&listed)
        .map_err(|error| incomplete(error.to_string()))?;
    let (mut bottom, mut top) = (
        (f64::INFINITY, f64::INFINITY),
        (f64::NEG_INFINITY, f64::NEG_INFINITY),
    );
    let mut evidence = vec![outline.evidence().clone()];
    for object in &listed {
        let extent = heights
            .measure_vertical_extent(object)
            .map_err(|error| incomplete(error.to_string()))?;
        let (low, high) = (extent.bottom(), extent.top());
        bottom = (
            bottom.0.min(low.lower_metres()),
            bottom.1.min(low.upper_metres()),
        );
        top = (
            top.0.max(high.lower_metres()),
            top.1.max(high.upper_metres()),
        );
        evidence.push(extent.evidence().clone());
    }
    let figure = PlanFigure::of(&outline);
    #[allow(clippy::cast_precision_loss)]
    let pieces = (figure.pieces.0 as f64, figure.pieces.1 as f64);
    Ok((
        [
            figure.length,
            figure.width,
            figure.diagonal,
            figure.perimeter,
            figure.outer_area,
            figure.convex_area,
            pieces,
            bottom,
            top,
            ((top.0 - bottom.1).max(0.0), top.1 - bottom.0),
        ],
        evidence,
    ))
}

const LENGTH: Option<QuantityDimension> = Some(QuantityDimension::Length);
const AREA: Option<QuantityDimension> = Some(QuantityDimension::Area);
const FIELDS: [(&str, Option<QuantityDimension>); 10] = [
    ("length", LENGTH),
    ("width", LENGTH),
    ("diagonal", LENGTH),
    ("perimeter", LENGTH),
    ("outer_area", AREA),
    ("convex_area", AREA),
    ("pieces", None),
    ("bottom", LENGTH),
    ("top", LENGTH),
    ("height", LENGTH),
];

fn joined(
    call: &MeasuredCall,
    object: &ObjectId,
    context: &RuleContext<'_>,
) -> Result<Vec<MeasuredMember>, Unavailable> {
    let [sure, open] = members(call, object, context)?;
    if sure.is_empty() {
        if open.is_empty() {
            return Ok(Vec::new());
        }
        return Err(incomplete(message!(
            "none is surely among what is taken together"
        )));
    }
    if open.len() > OPEN {
        return Err(incomplete(message!(
            "whether {open} objects are among what is taken together is undecided",
            open = open.len()
        )));
    }
    let open: Vec<ObjectId> = open.into_iter().collect();
    let mut found = [(f64::INFINITY, f64::NEG_INFINITY); FIELDS.len()];
    let mut evidence: Vec<Evidence> = Vec::new();
    // The one with every open member last: its evidence names them all.
    for ways in 0..1_usize << open.len() {
        let mut objects = sure.clone();
        objects.extend(
            open.iter()
                .enumerate()
                .filter(|(index, _)| ways >> index & 1 == 1)
                .map(|(_, object)| object.clone()),
        );
        let (measures, cited) = measured(&objects, context)?;
        for (range, (low, high)) in found.iter_mut().zip(measures) {
            *range = (range.0.min(low), range.1.max(high));
        }
        evidence = cited;
    }
    let exact = evidence.iter().all(|evidence| evidence.exact);
    let locator = evidence
        .first()
        .map_or_else(String::new, |evidence| evidence.locator.clone());
    let fields: MemberFields = FIELDS
        .iter()
        .zip(found)
        .map(|((name, dimension), range)| {
            let at = format!("{locator}:{name}");
            (
                *name,
                MemberValue::Measured(told(range, *dimension, exact, at)),
            )
        })
        .collect::<std::collections::BTreeMap<_, _>>()
        .into();
    Ok(vec![MeasuredMember {
        certain: true,
        exact,
        fields,
        evidence,
    }])
}

fn centroid(
    call: &MeasuredCall,
    object: &ObjectId,
    context: &RuleContext<'_>,
) -> Result<Measurement, Unavailable> {
    let axis = match call.choice("axis") {
        Some("x") => 0,
        Some("y") => 1,
        _ => 2,
    };
    let body = call.choice("of") == Some("body");
    let (plan, height, radius, evidence) = if body {
        let centre = service::<ProximityServiceHandle>(context, "proximity")?
            .measure_body_centre(object)
            .map_err(|error| incomplete(error.to_string()))?;
        let [x, y, z] = centre.point();
        ([x, y], z, centre.radius_metres(), centre.evidence().clone())
    } else if axis == 2 {
        return Err(crate::support::invalid(
            "a footprint's centre has no height: `axis=z` needs `of=body`",
        ));
    } else {
        let centre = service::<PlanSpanServiceHandle>(context, "plan-span")?
            .measure_centre(object)
            .map_err(|error| incomplete(error.to_string()))?;
        (
            centre.point(),
            0.0,
            centre.radius_metres(),
            centre.evidence().clone(),
        )
    };
    let (at, rounding) = local_origin(context, &object.source).to_model_bounded(plan);
    let (value, off) = match axis {
        2 => (height, radius),
        axis => (at[axis], radius + rounding),
    };
    Ok(told(
        (value - off, value + off),
        LENGTH,
        evidence.exact,
        evidence.locator,
    ))
}

fn centre_distance(
    call: &MeasuredCall,
    object: &ObjectId,
    context: &RuleContext<'_>,
) -> Result<Measurement, Unavailable> {
    let spans = service::<PlanSpanServiceHandle>(context, "plan-span")?;
    let picked = selection(context, call, "to", None)
        .map_err(crate::selection::property_error)?
        .ok_or_else(|| crate::support::invalid("`to` is required"))?;
    let farthest = call.choice("mode") == Some("farthest");
    // As a nearest distance; the farthest one is that of the negated ones.
    let turn = |(lower, upper): (f64, f64)| {
        if farthest {
            (-upper, -lower)
        } else {
            (lower, upper)
        }
    };
    let mut all: Vec<((f64, f64), bool, Evidence)> = Vec::new();
    for (others, sure) in [(&picked.matched, true), (&picked.undecided, false)] {
        for other in others.iter().filter(|other| *other != object) {
            let span = spans
                .measure_span(object, other, PlanSpan::Centres)
                .map_err(|error| incomplete(error.to_string()))?;
            let bounds = turn((span.lower_metres(), span.upper_metres()));
            all.push((bounds, sure, span.evidence().clone()));
        }
    }
    if all.is_empty() {
        return Ok(Measurement::Absent {
            locator: "no counterpart".into(),
        });
    }
    let upper = all
        .iter()
        .filter(|(_, sure, _)| *sure)
        .map(|((_, upper), ..)| *upper)
        .fold(f64::INFINITY, f64::min);
    if upper.is_infinite() {
        return Err(incomplete(message!(
            "nothing is surely selected to measure to"
        )));
    }
    let lower = all
        .iter()
        .map(|((lower, _), ..)| *lower)
        .fold(f64::INFINITY, f64::min);
    // Those that may be the one it is told of.
    all.retain(|((least, _), ..)| *least <= upper);
    let exact = all.iter().all(|(.., evidence)| evidence.exact);
    let locators: Vec<String> = all
        .into_iter()
        .map(|(.., evidence)| evidence.locator)
        .collect();
    Ok(told(
        turn((lower, upper)),
        LENGTH,
        exact,
        locators.listed("; "),
    ))
}

impl MeasuredProvider for JoinedMeasures {
    fn names(&self) -> &'static [&'static str] {
        &[CENTROID, CENTRE_DISTANCE]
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
        if call.name() == CENTROID {
            centroid(call, object, context)
        } else {
            centre_distance(call, object, context)
        }
        .map_err(refused(call.name(), object))
    }

    fn members(
        &self,
        call: &MeasuredCall,
        object: &ObjectId,
        context: &RuleContext<'_>,
    ) -> Result<Vec<MeasuredMember>, PropertyResolutionError> {
        joined(call, object, context).map_err(refused(LIST, object))
    }
}
