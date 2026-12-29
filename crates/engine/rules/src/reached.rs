//! The spaces reached through doors and openings (#643): the member list
//! `reached_spaces`.
//!
//! Two walks run over the same doors: one past what is surely passable alone,
//! one past what may be. A space both reach is one; a space only the second
//! reaches may be one.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::Arc;

use axioval_engine::{
    ArgumentsKey, MeasuredMember, MeasuredMemo, MeasuredProvider, Measurement, MemberFields,
    MemberValue, PropertyResolutionError, RuleContext,
};
use axioval_ir::ObjectId;
use axioval_ir::measured::{MeasuredArgument, MeasuredCall, MeasuredSelection};

use crate::measured_kinds::{interval, refused, selection};
use crate::member_ends::incomplete;
use crate::selection::property_error;
use crate::space_access::{AccessDeclaration, AccessIndex, Pick};
use crate::support::{Traversal, Unavailable};

/// Walks from space to space.
pub(crate) struct ReachedMeasures;

const LIST: &str = "reached_spaces";
const BESIDE: &str = "axioval:derived.adjacent-space";

fn path<'c>(call: &'c MeasuredCall, key: &str) -> Option<&'c [String]> {
    match call.argument(key) {
        Some(MeasuredArgument::Path(steps)) => Some(steps),
        _ => None,
    }
}

/// Whether a selection names an object: surely (`Some(true)`), not
/// (`Some(false)`), or undecided.
fn names(selection: Option<&MeasuredSelection>, object: &ObjectId) -> Option<bool> {
    match selection {
        Some(selection) if selection.matched.contains(object) => Some(true),
        Some(selection) if selection.undecided.contains(object) => None,
        _ => Some(false),
    }
}

/// What the call's doors join, read once for a run.
fn index(call: &MeasuredCall, context: &RuleContext<'_>) -> Result<Arc<AccessIndex>, Unavailable> {
    #[derive(Hash, PartialEq, Eq)]
    struct Joined(ArgumentsKey);
    let key = Joined(ArgumentsKey::of_keys(call, &["through", "spaces", "path"]));
    MeasuredMemo::of(context.services, key, || {
        let picked = |key: &str| selection(context, call, key, None).map_err(property_error);
        let (doors, spaces) = (picked("through")?, picked("spaces")?);
        let beside = [BESIDE.to_owned()];
        let access = AccessDeclaration::of(
            path(call, "path").unwrap_or(&beside),
            doors.as_ref().map(Pick::Selected),
            None,
            spaces.as_ref().map(Pick::Selected),
        )?;
        Ok(Arc::new(access.index(context)))
    })
}

/// The objects the steps lead to from `from`, among all.
fn related(
    steps: &[String],
    from: &ObjectId,
    context: &RuleContext<'_>,
) -> Result<BTreeSet<ObjectId>, Unavailable> {
    let all: Vec<_> = context.project.objects().collect();
    Traversal::path(steps)?
        .related(context, from, &all)
        .map(|(found, _)| found.into_iter().collect())
}

/// A space reached: past how many doors, and by which last.
type Way = (u32, Option<ObjectId>);

struct Walk<'a> {
    index: &'a AccessIndex,
    stop: Option<&'a MeasuredSelection>,
    /// The storeys of the spaces the way starts in, and of every space met.
    storeys: Option<(&'a [String], BTreeSet<ObjectId>)>,
    met: BTreeMap<ObjectId, Result<BTreeSet<ObjectId>, String>>,
}

impl Walk<'_> {
    /// Whether a space lies on a storey the way stays on.
    fn on_storey(&mut self, space: &ObjectId, context: &RuleContext<'_>) -> Option<bool> {
        let Some((steps, start)) = &self.storeys else {
            return Some(true);
        };
        let its = self
            .met
            .entry(space.clone())
            .or_insert_with(|| related(steps, space, context).map_err(|(_, why)| why));
        its.as_ref()
            .ok()
            .map(|its| its.intersection(start).next().is_some())
    }

    /// Every space one gets to, past what is surely passable alone or past
    /// what may be.
    fn from(
        &mut self,
        starts: &BTreeSet<ObjectId>,
        surely: bool,
        context: &RuleContext<'_>,
    ) -> BTreeMap<ObjectId, Way> {
        let passable = |answer: Option<bool>| answer.unwrap_or(!surely);
        let mut found: BTreeMap<ObjectId, Way> = starts
            .iter()
            .map(|start| (start.clone(), (0, None)))
            .collect();
        let mut pending: VecDeque<ObjectId> = starts.iter().cloned().collect();
        while let Some(space) = pending.pop_front() {
            let passed = found[&space].0;
            let ends = names(self.stop, &space).map(|ends| !ends);
            if passed > 0 && !passable(ends) {
                continue;
            }
            for joined in self.index.connections(&space).0 {
                let open = names(self.stop, &joined.via).map(|stopped| !stopped);
                if found.contains_key(&joined.space)
                    || surely && !joined.certain
                    || !passable(open)
                    || !passable(self.on_storey(&joined.space, context))
                {
                    continue;
                }
                found.insert(joined.space.clone(), (passed + 1, Some(joined.via)));
                pending.push_back(joined.space);
            }
        }
        found
    }
}

/// The spaces the way starts in.
fn starts(
    call: &MeasuredCall,
    object: &ObjectId,
    index: &AccessIndex,
    context: &RuleContext<'_>,
) -> Result<BTreeSet<ObjectId>, Unavailable> {
    if let Some(steps) = path(call, "from") {
        let spaces = selection(context, call, "spaces", None).map_err(property_error)?;
        let mut found = related(steps, object, context)?;
        if let Some(spaces) = spaces {
            if let Some(open) = found.iter().find(|space| spaces.undecided.contains(space)) {
                return Err(incomplete(message!(
                    "whether {opening} is selected is undecided",
                    opening = open
                )));
            }
            found.retain(|space| spaces.matched.contains(space));
        }
        return Ok(found);
    }
    match index.spaces_of(object) {
        Some(joined) => joined.map_err(incomplete),
        None => Ok(BTreeSet::from([object.clone()])),
    }
}

fn members(
    call: &MeasuredCall,
    object: &ObjectId,
    context: &RuleContext<'_>,
) -> Result<Vec<MeasuredMember>, Unavailable> {
    let index = index(call, context)?;
    let stop = selection(context, call, "stop", None).map_err(property_error)?;
    // A door whose spaces are unknown may lead anywhere.
    if let Some(why) = index.unread(&|door| names(stop.as_ref(), door) == Some(true)) {
        return Err(incomplete(why.to_owned()));
    }
    let starts = starts(call, object, &index, context)?;
    let storeys = path(call, "storey")
        .map(|steps| {
            let mut all = BTreeSet::new();
            for start in &starts {
                all.extend(related(steps, start, context)?);
            }
            Ok((steps, all))
        })
        .transpose()?;
    let mut walk = Walk {
        index: &index,
        stop: stop.as_ref(),
        storeys,
        met: BTreeMap::new(),
    };
    let sure = walk.from(&starts, true, context);
    let maybe = walk.from(&starts, false, context);
    let mut found = Vec::new();
    for (space, (fewest, last)) in maybe {
        if space == *object {
            continue;
        }
        let at = |field: &str| format!("{LIST}:{object}->{space}:{field}");
        let (_, evidence) = index.cited(&space);
        let certain = sure.get(&space);
        // A shorter way may yet be open.
        let most = certain.map_or(fewest, |(doors, _)| *doors);
        let doors = MemberValue::Measured(interval(
            (f64::from(fewest), f64::from(most)),
            None,
            fewest == most,
            at("doors"),
        ));
        walk.on_storey(&space, context);
        let storeys = match walk.met.get(&space) {
            None => MemberValue::Objects {
                objects: Vec::new(),
            },
            Some(Ok(storeys)) => MemberValue::Objects {
                objects: storeys.iter().cloned().collect(),
            },
            Some(Err(why)) => MemberValue::Undecided { why: why.clone() },
        };
        let stops = match names(stop.as_ref(), &space) {
            Some(value) => MemberValue::Truth {
                value,
                locator: at("stops"),
            },
            None => MemberValue::Undecided {
                why: message!(
                    "whether {opening} is selected is undecided",
                    opening = space
                ),
            },
        };
        let last = certain.map_or(&last, |(_, last)| last);
        found.push(MeasuredMember {
            certain: certain.is_some(),
            exact: evidence.iter().all(|evidence| evidence.exact),
            fields: MemberFields::from([
                (
                    "last",
                    MemberValue::Objects {
                        objects: last.iter().cloned().collect(),
                    },
                ),
                ("doors", doors),
                ("stops", stops),
                ("storeys", storeys),
                (
                    "space",
                    MemberValue::Objects {
                        objects: vec![space],
                    },
                ),
            ]),
            evidence,
        });
    }
    Ok(found)
}

impl MeasuredProvider for ReachedMeasures {
    fn names(&self) -> &'static [&'static str] {
        &[]
    }

    fn member_lists(&self) -> &'static [&'static str] {
        &[LIST]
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
        members(call, object, context).map_err(refused(LIST, object))
    }
}
