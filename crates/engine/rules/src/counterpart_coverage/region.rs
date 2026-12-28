//! The region an element shares with other objects as the whole the coverage
//! values measure (#625): the part of its footprint others stand over, or of
//! its faces others' lie against, and how much of that the counterparts
//! leave.
//!
//! The selections leave two things open: which objects share the region and
//! which cover it. The uncovered area is largest with every possible other
//! and the sure covers alone, least with the sure others and every possible
//! cover; the covered area the other way round. The share follows from both.

use std::collections::BTreeSet;

use axioval_engine::{
    NotEvaluatedReason, ObjectBounds, RegionCover, RegionCoverRequest, RegionMeeting, RuleContext,
};
use axioval_ir::measured::{MeasuredArgument, MeasuredCall, MeasuredSelection};
use axioval_ir::wording::because_of;
use axioval_ir::{Object, ObjectId};

use super::measured::{Named, Part, Summary, candidates, named, number};
use super::{Cover, Services};
use crate::plan_area::unavailable;
use crate::support::{Unavailable, invalid};

/// An area, in square metres, below which two objects only touch: a square
/// millimetre.
const TOUCH: f64 = 1e-6;

/// How much farther than asked, in metres, objects are looked for, so that
/// rounding far from the origin loses none; the measurement decides.
const NEARBY: f64 = 1e-3;

/// The region a call asks about.
pub(super) struct Shared {
    others: MeasuredSelection,
    named: Named,
    meeting: RegionMeeting,
    between: bool,
}

/// [`Shared`] as a memo keys it.
#[derive(Clone, Hash, PartialEq, Eq)]
pub(super) struct SharedKey(Named, Option<u64>, bool);

impl Shared {
    /// The region `call` names, `None` where it measures the element itself.
    pub(super) fn of(
        context: &RuleContext<'_>,
        call: &MeasuredCall,
    ) -> Result<Option<Self>, Unavailable> {
        let between = matches!(
            call.argument("between"),
            Some(MeasuredArgument::Truth(true))
        );
        let face = call.choice("meeting") == Some("face");
        let Some((others, named)) = named(context, call, "shared_with")? else {
            return if between || face {
                Err(invalid(
                    "`meeting` and `between` need `shared_with`, the objects the region is shared with",
                ))
            } else {
                Ok(None)
            };
        };
        if !matches!(call.choice("measure"), None | Some("plan")) {
            return Err(invalid(
                "a region shared with others is measured with `measure=plan` alone",
            ));
        }
        if call.argument("frame").is_some() || number(call, "axis_tolerance").is_some() {
            return Err(invalid(
                "a region shared with others takes neither `frame` nor `axis_tolerance`",
            ));
        }
        Ok(Some(Self {
            others,
            named,
            meeting: if face {
                RegionMeeting::Face {
                    gap: number(call, "gap").unwrap_or(0.001),
                }
            } else {
                RegionMeeting::Plan
            },
            between,
        }))
    }

    pub(super) fn key(&self) -> SharedKey {
        SharedKey(
            self.named.clone(),
            match self.meeting {
                RegionMeeting::Plan => None,
                RegionMeeting::Face { gap } => Some(gap.to_bits()),
            },
            self.between,
        )
    }

    /// The counterparts that may cover some of the region, from the plan
    /// broad phase where the cover has to lie by the element.
    fn covering(
        &self,
        near: impl Fn(f64) -> Vec<ObjectId>,
        growth: f64,
        by: &MeasuredSelection,
        blind: &BTreeSet<ObjectId>,
    ) -> Vec<ObjectId> {
        match self.meeting {
            RegionMeeting::Plan => near(growth + NEARBY),
            RegionMeeting::Face { gap } if self.between => near(gap + growth + NEARBY),
            // Square to a face a cover may stand anywhere.
            RegionMeeting::Face { .. } => by
                .matched
                .union(&by.undecided)
                .filter(|id| !blind.contains(*id))
                .cloned()
                .collect(),
        }
    }

    /// The region `object` shares and what `by` leaves of it, each growing by
    /// `growth`.
    #[allow(clippy::too_many_lines)] // The two selections, then their bounds.
    pub(super) fn summary(
        &self,
        context: &RuleContext<'_>,
        services: &Services<'_>,
        (by, by_named): (&MeasuredSelection, &Named),
        growth: f64,
        object: &Object,
        own: &ObjectBounds,
    ) -> Result<Summary, Unavailable> {
        let mut cover = Cover {
            least: Vec::new(),
            most: Vec::new(),
            unknown: Vec::new(),
            unread: 0,
            axes: Vec::new(),
            evidence: Vec::new(),
        };
        let others = candidates(context, services, &self.others, &self.named);
        if let Some(blind) = others.blind.iter().find(|id| **id != object.id) {
            return Err((
                NotEvaluatedReason::IncompleteEvidence,
                because_of(
                    message!(
                        "{blind} has no readable extent, so what {object} shares with it is not known",
                        blind,
                        object = object.id
                    ),
                    [blind],
                ),
            ));
        }
        let gap = match self.meeting {
            RegionMeeting::Plan => 0.0,
            RegionMeeting::Face { gap } => gap,
        };
        let all = others.near(own, gap + NEARBY);
        let sure: Vec<ObjectId> = all
            .iter()
            .filter(|id| others.matched.contains(*id))
            .cloned()
            .collect();
        let measure =
            |others: &[ObjectId], cover: &[ObjectId]| -> Result<RegionCover, Unavailable> {
                let request = RegionCoverRequest::try_new(
                    object.id.clone(),
                    others,
                    self.meeting,
                    cover,
                    growth,
                    self.between,
                )
                .map_err(unavailable)?;
                services
                    .areas
                    .measure_region_cover(&request)
                    .map_err(unavailable)
            };
        let widest = measure(&all, &[])?;
        cover.evidence.push(widest.evidence().clone());
        let most = widest.region_square_metres().1;
        if most <= TOUCH {
            let mut summary = Summary::of(&cover);
            summary.plan = Some(Ok(Part::none(widest.evidence().exact)));
            return Ok(summary);
        }
        let found = candidates(context, services, by, by_named);
        let blind: Vec<&ObjectId> = found
            .blind
            .iter()
            .filter(|id| **id != object.id && !sure.contains(id))
            .collect();
        if !blind.is_empty() {
            cover.unread += blind.len();
            let unknown = message!(
                "{blind} counterpart(s) have no readable extent, so they may cover it",
                blind = blind.len()
            );
            cover.unknown.push(because_of(unknown, blind));
        }
        // One that may be an other or a cover is taken for either.
        let mut either = false;
        for counterpart in self.covering(|margin| found.near(own, margin), growth, by, &found.blind)
        {
            if counterpart == object.id || sure.contains(&counterpart) {
                continue;
            }
            if all.contains(&counterpart) {
                either = true;
                cover.most.push(counterpart);
                continue;
            }
            let covered = match measure(&all, std::slice::from_ref(&counterpart)) {
                Ok(measured) => measured,
                Err((_, error)) => {
                    cover.unread += 1;
                    cover.unknown.push(message!(
                        "whether {counterpart} covers it is unknown: {error}",
                        counterpart,
                        error
                    ));
                    continue;
                }
            };
            let (low, high) = covered.covered_square_metres();
            if high <= TOUCH {
                continue;
            }
            cover.evidence.push(covered.evidence().clone());
            if low > TOUCH && found.matched.contains(&counterpart) {
                cover.least.push(counterpart.clone());
            }
            cover.most.push(counterpart);
        }
        let mut asked = |others: &[ObjectId], covers: &[ObjectId]| {
            let measured = measure(others, covers)?;
            cover.evidence.push(measured.evidence().clone());
            Ok::<_, Unavailable>(measured)
        };
        let (least, possible) = (cover.least.clone(), cover.most.clone());
        let upper = asked(&all, &least)?;
        let decided = all == sure;
        let same = least == possible;
        let lower = if decided && same {
            upper.clone()
        } else {
            asked(&sure, &possible)?
        };
        let (kept, given) = match (decided, same) {
            (true, true) => (upper.clone(), upper.clone()),
            (true, false) => (upper.clone(), lower.clone()),
            (false, true) => (lower.clone(), upper.clone()),
            (false, false) => (asked(&sure, &least)?, asked(&all, &possible)?),
        };
        let whole = (lower.region_square_metres().0, most);
        let mut uncovered = (
            lower.uncovered_square_metres().0,
            upper.uncovered_square_metres().1,
        );
        let mut covered = (
            kept.covered_square_metres().0,
            given.covered_square_metres().1,
        );
        if !cover.unknown.is_empty() {
            uncovered.0 = 0.0;
        }
        if !cover.unknown.is_empty() || either {
            covered.1 = whole.1;
        }
        let mut summary = Summary::of(&cover);
        summary.plan = Some(Ok(Part::shared(
            uncovered,
            covered,
            whole,
            whole.0 > TOUCH,
            cover.unknown.is_empty() && cover.evidence.iter().all(|cited| cited.exact),
        )));
        Ok(summary)
    }
}
