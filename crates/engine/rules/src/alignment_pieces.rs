//! An alignment piece by piece (#635): the member lists `alignment_pieces` and
//! `sight_distances`.
//!
//! The pieces are those of every parameter's profile laid over one another
//! ([`axioval_engine::AlignmentProfile`]), so over none of them does any law
//! change. What a parameter is over a piece holds every value it takes there,
//! which the law's certified rate bounds; nothing is interpolated.

use axioval_engine::{
    AlignmentError, AlignmentInterval, AlignmentParameter, AlignmentProfile,
    AlignmentProfileRequest, AlignmentServiceHandle, MeasuredMember, MeasuredProvider, Measurement,
    MemberFields, MemberValue, NotEvaluatedReason, ProfilePiece, PropertyResolutionError,
    RuleContext, SightDistanceRequest,
};
use axioval_ir::measured::{MeasuredArgument, MeasuredCall};
use axioval_ir::{Evidence, ObjectId, QuantityDimension};

use crate::measured_kinds::{every_object_of_kinds, refused};
use crate::support::{Unavailable, invalid};

/// Measures an alignment piece by piece.
pub(crate) struct AlignmentPieceMeasures;

const PIECES: &str = "alignment_pieces";
const SIGHTS: &str = "sight_distances";
const LENGTH: Option<QuantityDimension> = Some(QuantityDimension::Length);

/// Places of the alignment closer than this are one, in metres: laws of its
/// plan and its height state one place by sums that differ by rounding.
const SAME: f64 = 1.0e-6;

/// The most stretches one list holds.
const MOST: usize = 100_000;

/// Every parameter with its three fields: over the piece, at its start and at
/// its end.
const PARAMETERS: [(AlignmentParameter, [&str; 3], Option<QuantityDimension>); 6] = [
    (
        AlignmentParameter::Curvature,
        ["curvature", "curvature_start", "curvature_end"],
        None,
    ),
    (
        AlignmentParameter::Gradient,
        ["gradient", "gradient_start", "gradient_end"],
        None,
    ),
    (
        AlignmentParameter::VerticalCurvature,
        [
            "vertical_curvature",
            "vertical_curvature_start",
            "vertical_curvature_end",
        ],
        None,
    ),
    (
        AlignmentParameter::Cant,
        ["cant", "cant_start", "cant_end"],
        LENGTH,
    ),
    (
        AlignmentParameter::CantRatio,
        ["cant_ratio", "cant_ratio_start", "cant_ratio_end"],
        None,
    ),
    (
        AlignmentParameter::Height,
        ["height", "height_start", "height_end"],
        LENGTH,
    ),
];

pub(crate) fn metres(call: &MeasuredCall, key: &str) -> Option<f64> {
    match call.argument(key) {
        Some(MeasuredArgument::Length(value)) => Some(*value),
        _ => None,
    }
}

pub(crate) fn service<'c>(
    context: &RuleContext<'c>,
) -> Result<&'c AlignmentServiceHandle, Unavailable> {
    context
        .services
        .get::<AlignmentServiceHandle>()
        .ok_or_else(|| {
            (
                NotEvaluatedReason::MissingService,
                "no alignment service is registered".to_owned(),
            )
        })
}

pub(crate) fn unavailable(error: &AlignmentError) -> Unavailable {
    let reason = match error {
        AlignmentError::InvalidMeasurement | AlignmentError::InexactEvidence => {
            NotEvaluatedReason::InvalidEvidence
        }
        _ => NotEvaluatedReason::IncompleteEvidence,
    };
    (reason, error.to_string())
}

/// Each parameter's profile over the range the call asks, or why there is
/// none.
type Profiles = Vec<Result<AlignmentProfile, Unavailable>>;

fn profiles(
    call: &MeasuredCall,
    alignment: &ObjectId,
    context: &RuleContext<'_>,
    step: Option<f64>,
) -> Result<Profiles, Unavailable> {
    let service = service(context)?;
    let (from, to) = (metres(call, "from"), metres(call, "to"));
    if let (Some(from), Some(to)) = (from, to)
        && from > to
    {
        return Err(invalid(message!(
            "the range runs backwards, from station {from} to station {to}",
            from,
            to
        )));
    }
    let found: Profiles = PARAMETERS
        .iter()
        .map(|(parameter, _, _)| {
            AlignmentProfileRequest::try_new(alignment.clone(), *parameter, from, to, step)
                .and_then(|request| service.measure_alignment_profile(&request))
                .map_err(|error| unavailable(&error))
        })
        .collect();
    // No law read at all: nothing says where the alignment runs.
    if !found
        .iter()
        .flatten()
        .any(|profile| profile.pieces().is_some())
        && let Some(why) = found.iter().find_map(|found| found.as_ref().err())
    {
        return Err(why.clone());
    }
    Ok(found)
}

/// A stretch of plan distances and the station it starts at.
#[derive(Clone, Copy)]
struct Stretch {
    from: f64,
    to: f64,
    station: f64,
}

/// The stretches between every two places `pieces` meet at, none longer than
/// `step`.
fn stretches<'p>(
    pieces: impl Iterator<Item = &'p ProfilePiece>,
    step: Option<f64>,
) -> Result<Vec<Stretch>, Unavailable> {
    // Each start with its station; the end carries none.
    let mut starts: Vec<(f64, f64)> = Vec::new();
    let mut end = f64::NEG_INFINITY;
    for piece in pieces {
        starts.push((piece.distance().lower(), piece.station()));
        end = end.max(piece.distance().upper());
    }
    starts.sort_by(|a, b| a.0.total_cmp(&b.0));
    starts.dedup_by(|later, earlier| later.0 - earlier.0 <= SAME);
    let mut found = Vec::new();
    for (index, &(from, station)) in starts.iter().enumerate() {
        let to = starts.get(index + 1).map_or(end, |next| next.0);
        if to - from <= SAME && starts.len() != 1 {
            continue;
        }
        let count = step.map_or(1.0, |step| ((to - from) / step).ceil().max(1.0));
        #[allow(clippy::cast_precision_loss)]
        if count + found.len() as f64 > MOST as f64 {
            return Err(invalid(message!(
                "the range is cut into more than {MOST} pieces",
                MOST
            )));
        }
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        for part in 0..count as u32 {
            let at = |part: u32| {
                if f64::from(part) >= count {
                    to
                } else {
                    (to - from).mul_add(f64::from(part) / count, from)
                }
            };
            found.push(Stretch {
                from: at(part),
                to: at(part + 1),
                station: station + (at(part) - from),
            });
        }
    }
    Ok(found)
}

/// What a profile states over a stretch: every value it takes, and the values
/// at the start and the end, each from within the stretch.
fn over(pieces: &[ProfilePiece], stretch: Stretch) -> Option<[AlignmentInterval; 3]> {
    let first = pieces.partition_point(|piece| piece.distance().upper() <= stretch.from + SAME);
    // A stretch of one place lies at the end of the last piece.
    let first = first.min(pieces.len().checked_sub(1)?);
    let met: Vec<&ProfilePiece> = pieces[first..]
        .iter()
        .enumerate()
        .take_while(|(index, piece)| *index == 0 || piece.distance().lower() < stretch.to - SAME)
        .map(|(_, piece)| piece)
        .collect();
    let (start, end) = (*met.first()?, *met.last()?);
    let all = met
        .iter()
        .map(|piece| piece.values_over(stretch.from, stretch.to));
    let (least, greatest) = all.fold(
        (f64::INFINITY, f64::NEG_INFINITY),
        |(least, greatest), value| (least.min(value.lower()), greatest.max(value.upper())),
    );
    // A cut a rounding off a law's own is that one.
    let near = |at: f64, piece: &ProfilePiece| {
        let (low, high) = (piece.distance().lower(), piece.distance().upper());
        if (at - low).abs() <= SAME {
            low
        } else if (at - high).abs() <= SAME {
            high
        } else {
            at
        }
    };
    Some([
        AlignmentInterval::try_new(least, greatest).ok()?,
        start.value_at(near(stretch.from, start)),
        end.value_at(near(stretch.to, end)),
    ])
}

/// Bounds as told: what a law takes over a piece is no rounding.
fn told(
    value: AlignmentInterval,
    dimension: Option<QuantityDimension>,
    exact: bool,
    locator: String,
) -> MemberValue {
    MemberValue::Measured(Measurement::Cited {
        lower: value.lower(),
        upper: value.upper(),
        dimension,
        locator,
        exact,
    })
}

/// The fields every stretch states alike.
fn placed(index: usize, stretch: Stretch, at: &dyn Fn(&str) -> String) -> MemberFields {
    let point = |value: f64, dimension, field: &str| {
        MemberValue::Measured(crate::measured_kinds::interval(
            (value, value),
            dimension,
            true,
            at(field),
        ))
    };
    let length = stretch.to - stretch.from;
    #[allow(clippy::cast_precision_loss)] // A count.
    MemberFields::from([
        ("index", point(index as f64 + 1.0, None, "index")),
        ("from", point(stretch.station, LENGTH, "from")),
        ("to", point(stretch.station + length, LENGTH, "to")),
        ("length", point(length, LENGTH, "length")),
    ])
}

fn pieces(
    call: &MeasuredCall,
    alignment: &ObjectId,
    context: &RuleContext<'_>,
) -> Result<Vec<MeasuredMember>, Unavailable> {
    let step = metres(call, "step");
    let laws = profiles(call, alignment, context, None)?;
    let cut = stretches(
        laws.iter()
            .flatten()
            .filter_map(AlignmentProfile::pieces)
            .flatten(),
        step,
    )?;
    // Read again as finely as the pieces are cut: how fast a law changes over
    // a short piece bounds it closer than over all of the law.
    let profiles = if step.is_some() {
        profiles(call, alignment, context, step)?
    } else {
        laws
    };
    let evidence: Vec<Evidence> = profiles
        .iter()
        .flatten()
        .map(|profile| profile.evidence().clone())
        .collect();
    let exact = evidence.iter().all(|evidence| evidence.exact);
    let member = |(index, stretch): (usize, Stretch)| {
        let at = |field: &str| format!("{PIECES}:{alignment}#{}:{field}", index + 1);
        let mut fields = placed(index, stretch, &at);
        for ((_, names, dimension), profile) in PARAMETERS.iter().zip(&profiles) {
            let read = match profile {
                Err((_, why)) => {
                    fields.extend(
                        names.map(|name| (name, MemberValue::Undecided { why: why.clone() })),
                    );
                    continue;
                }
                Ok(profile) => profile
                    .pieces()
                    .and_then(|pieces| over(pieces, stretch))
                    .map(|values| (values, profile.evidence().exact)),
            };
            fields.extend(names.iter().enumerate().map(|(which, name)| {
                let value = match read {
                    Some((values, exact)) => told(values[which], *dimension, exact, at(name)),
                    None => MemberValue::Measured(Measurement::Absent { locator: at(name) }),
                };
                (*name, value)
            }));
        }
        MeasuredMember {
            certain: true,
            exact,
            fields,
            evidence: evidence.clone(),
        }
    };
    Ok(cut.into_iter().enumerate().map(member).collect())
}

#[allow(clippy::too_many_lines)] // One pass over the stretches.
fn sights(
    call: &MeasuredCall,
    alignment: &ObjectId,
    context: &RuleContext<'_>,
) -> Result<Vec<MeasuredMember>, Unavailable> {
    let service = service(context)?;
    let heights = |from: Option<f64>, to: Option<f64>| {
        AlignmentProfileRequest::try_new(
            alignment.clone(),
            AlignmentParameter::Height,
            from,
            to,
            None,
        )
        .and_then(|request| service.measure_alignment_profile(&request))
        .map_err(|error| unavailable(&error))
    };
    let whole = heights(None, None)?;
    let end = whole
        .pieces()
        .and_then(<[ProfilePiece]>::last)
        .map_or(0.0, |piece| piece.distance().upper());
    let looked = heights(metres(call, "from"), metres(call, "to"))?;
    // Only a station equation cuts a stretch, not a change of the gradient.
    let mut road: Vec<Stretch> = Vec::new();
    for piece in looked.pieces().unwrap_or_default() {
        let (from, to) = (piece.distance().lower(), piece.distance().upper());
        match road.last_mut() {
            Some(last) if (last.station + (from - last.from) - piece.station()).abs() <= SAME => {
                last.to = to;
            }
            _ => road.push(Stretch {
                from,
                to,
                station: piece.station(),
            }),
        }
    }
    let every = metres(call, "every").unwrap_or(f64::INFINITY);
    let mut cut = Vec::new();
    for stretch in road {
        let count = ((stretch.to - stretch.from) / every).ceil().max(1.0);
        #[allow(clippy::cast_precision_loss)]
        if count + cut.len() as f64 > MOST as f64 {
            return Err(invalid(message!(
                "the range is cut into more than {MOST} pieces",
                MOST
            )));
        }
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        for part in 0..count as u32 {
            let along = |part: u32| (stretch.to - stretch.from) * f64::from(part) / count;
            cut.push(Stretch {
                from: stretch.from + along(part),
                to: stretch.from + along(part + 1),
                station: stretch.station + along(part),
            });
        }
    }
    let obstacles = if call.argument("obstacles").is_some() {
        let mut found: Vec<ObjectId> = every_object_of_kinds(context, call, "obstacles")
            .map_err(crate::selection::property_error)?
            .into_iter()
            .collect();
        found.retain(|body| body.source == alignment.source && body != alignment);
        found
    } else {
        Vec::new()
    };
    let asked = |key: &str| metres(call, key).unwrap_or(0.0);
    Ok(cut
        .into_iter()
        .enumerate()
        .map(|(index, stretch)| {
            let at = |field: &str| format!("{SIGHTS}:{alignment}#{}:{field}", index + 1);
            let mut fields = placed(index, stretch, &at);
            let ahead = (end - stretch.to).max(0.0);
            fields.extend([(
                "ahead",
                MemberValue::Measured(crate::measured_kinds::interval(
                    (ahead, ahead),
                    LENGTH,
                    true,
                    at("ahead"),
                )),
            )]);
            let found = SightDistanceRequest::try_new(
                alignment.clone(),
                stretch.station,
                [asked("eye_offset"), asked("eye_height")],
                [asked("target_offset"), asked("target_height")],
                (asked("range"), asked("step")),
                obstacles.clone(),
            )
            .and_then(|request| request.over((stretch.to - stretch.from).max(0.0)))
            .and_then(|request| service.measure_sight_distance(&request));
            let (value, evidence, exact) = match found {
                Ok(sight) => {
                    let evidence = sight.evidence().clone();
                    let exact = evidence.exact;
                    let locator = evidence.locator.clone();
                    (
                        told(sight.distance(), LENGTH, exact, locator),
                        vec![evidence],
                        exact,
                    )
                }
                Err(error) => (
                    MemberValue::Undecided {
                        why: error.to_string(),
                    },
                    Vec::new(),
                    false,
                ),
            };
            fields.extend([("distance", value)]);
            MeasuredMember {
                certain: true,
                exact,
                fields,
                evidence,
            }
        })
        .collect())
}

impl MeasuredProvider for AlignmentPieceMeasures {
    fn names(&self) -> &'static [&'static str] {
        &[]
    }

    fn member_lists(&self) -> &'static [&'static str] {
        &[PIECES, SIGHTS]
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
        if call.name() == PIECES {
            pieces(call, object, context)
        } else {
            sights(call, object, context)
        }
        .map_err(refused(call.name(), object))
    }
}
