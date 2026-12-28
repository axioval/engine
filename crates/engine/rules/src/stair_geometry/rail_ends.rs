//! The ends of a handrail as a measured member list (`handrail_ends`, #626):
//! where each is, where it points and what it meets.
//!
//! The rail is the object itself. An object a selection cannot decide may be
//! the wall an end returns to, so it leaves a distance open and never makes
//! one; one that may be another piece of the rail refuses the list, for the
//! rail may go on in it.

use std::collections::BTreeMap;

use axioval_engine::{
    LocalOrigin, MeasuredMember, Measurement, MemberValue, PropertyResolutionError, RailEnd,
    RailEndsRequest, RailGap, RailTarget, RailTargets, RuleContext, WalkingSurfaceServiceHandle,
};
use axioval_ir::ObjectId;
use axioval_ir::measured::MeasuredCall;
use axioval_ir::wording::Listed as _;

use super::items::{length, objects, refused, text, truth, undecided};
use super::service_error;
use crate::measured_kinds::selection;
use crate::places::{POINT, Place, keep_unique, key, length as metres, untold};

/// The ends of the handrail `object`.
pub(super) fn members(
    call: &MeasuredCall,
    object: &ObjectId,
    context: &RuleContext<'_>,
    service: &WalkingSurfaceServiceHandle,
) -> Result<Vec<MeasuredMember>, PropertyResolutionError> {
    let invalid = || PropertyResolutionError::InvalidRequest;
    let stated = |name: &str| length(call, name).ok_or_else(invalid);
    let mut request = RailEndsRequest::try_new(
        object.clone(),
        stated("thickness")?,
        stated("joint")?,
        stated("reach")?,
    )
    .map_err(|_| {
        refused(
            call,
            object,
            "`joint` must be greater than zero and at most half of `thickness`, and `reach` \
             greater than zero",
        )
    })?;
    if let Some(pieces) = selection(context, call, "pieces", Some(object))? {
        let open: Vec<String> = pieces
            .undecided
            .iter()
            .filter(|piece| *piece != object)
            .map(ToString::to_string)
            .collect();
        if !open.is_empty() {
            let why = message!(
                "the rail may go on in what may be a piece of it: {objects}",
                objects = open.listed(", ")
            );
            return Err(refused(call, object, &why));
        }
        request = request.with_pieces(pieces.matched);
    }
    for (target, name) in [
        (RailTarget::Wall, "walls"),
        (RailTarget::Floor, "floors"),
        (RailTarget::Post, "posts"),
    ] {
        if let Some(picked) = selection(context, call, name, Some(object))? {
            request =
                request.with_targets(target, RailTargets::new(picked.matched, picked.undecided));
        }
    }
    let measured = service
        .measure_rail_ends(&request)
        .map_err(|error| refused(call, object, &service_error(&error).1))?;
    let origin = crate::support::local_origin(context, &object.source);
    let total = measured.ends().len();
    let mut members: Vec<MeasuredMember> = measured
        .ends()
        .iter()
        .enumerate()
        .map(|(index, end)| {
            let at = |field: &str| {
                format!(
                    "{name}:{object}#{number}/{total}:{field}",
                    name = call.name(),
                    number = index + 1
                )
            };
            member(end, origin, &at)
        })
        .collect();
    keep_unique(&mut members);
    Ok(members)
}

fn member(end: &RailEnd, origin: LocalOrigin, at: &dyn Fn(&str) -> String) -> MeasuredMember {
    let [x, y, z] = end.position;
    let place = Place::new(
        origin,
        [x, y],
        end.within,
        Some((z - end.within, z + end.within)),
    );
    let mut fields: BTreeMap<&'static str, MemberValue> = BTreeMap::new();
    fields.extend(place.fields(POINT, at));
    let pointing = ["direction_x", "direction_y", "direction_z"];
    if let Some((direction, off)) = end.direction {
        for (name, value) in pointing.into_iter().zip(direction) {
            // Turned by so much, a component changes by no more.
            let (lower, upper) = ((value - off).max(-1.0), (value + off).min(1.0));
            fields.insert(
                name,
                MemberValue::Measured(Measurement::Value {
                    lower,
                    upper,
                    dimension: None,
                    locator: at(name),
                }),
            );
        }
    } else {
        fields.extend(untold(
            pointing,
            "the rail is not straight where it ends, so it points in no one direction",
        ));
    }
    for (names, gap) in [
        (["ahead", "ahead_kind", "ahead_objects"], &end.ahead),
        (["nearest", "nearest_kind", "nearest_objects"], &end.nearest),
    ] {
        fields.insert(names[0], distance(gap, at(names[0])));
        let (kind, met) = meets(gap);
        fields.insert(names[1], kind);
        fields.insert(names[2], objects(&met));
    }
    for (name, gap) in ["wall", "floor", "post"].into_iter().zip(&end.targets) {
        fields.insert(name, distance(gap, at(name)));
    }
    fields.insert("piece", distance(&end.piece, at("piece")));
    fields.insert(
        "lower",
        match end.lower {
            Some(lower) => truth(lower, at("lower")),
            None => undecided("whether the rail runs on above this end cannot be told"),
        },
    );
    fields.insert("doubt", text(end.doubt.clone().unwrap_or_default()));
    fields.insert("key", key("end", &[place]));
    MeasuredMember {
        certain: end.doubt.is_none(),
        exact: end.exact,
        fields: fields.into(),
        evidence: Vec::new(),
    }
}

/// A distance, `null` where there is nothing within reach.
fn distance(gap: &RailGap, locator: String) -> MemberValue {
    match gap {
        RailGap::Within { metres: known, .. } => metres((known[0], known[1]), locator),
        RailGap::Nothing => MemberValue::Measured(Measurement::Absent { locator }),
        RailGap::Unknown(why) => undecided(why.clone()),
    }
}

/// What an end meets there, and the objects.
fn meets(gap: &RailGap) -> (MemberValue, Vec<ObjectId>) {
    match gap {
        RailGap::Within { meets, sure, .. } => {
            let kind = |target: Option<RailTarget>| target.map_or("", RailTarget::as_str);
            let first = meets.first().and_then(|(target, _)| *target);
            let known = *sure || meets.iter().all(|(target, _)| *target == first);
            let named = if known {
                text(kind(first))
            } else {
                undecided("which of several is nearer cannot be told")
            };
            let met = if *sure {
                meets
                    .iter()
                    .take(1)
                    .map(|(_, object)| object.clone())
                    .collect()
            } else {
                meets.iter().map(|(_, object)| object.clone()).collect()
            };
            (named, met)
        }
        RailGap::Nothing => (text(""), Vec::new()),
        RailGap::Unknown(why) => (undecided(why.clone()), Vec::new()),
    }
}
