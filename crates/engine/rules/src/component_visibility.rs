//! Visibility of targets from an eye above each component: a reception desk
//! that must see the entrance doors, or a device that must be seen from
//! nowhere.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

use axioval_engine::template::Template;

use axioval_engine::{
    CapabilityEvaluation, CompiledRule, NotEvaluatedReason, ParameterDescriptor,
    PlanSpanServiceHandle, RuleCapability, RuleContext, SightError, SightEvidence, SightOutcome,
    SightServiceHandle, SightSurvey, VerticalExtentServiceHandle,
};
use axioval_ir::wording::Listed as _;
use axioval_ir::{Evidence, Object, ObjectId};

mod measured;
#[cfg(feature = "parity-reference")]
pub(crate) mod reference;
mod template;

pub(crate) use measured::ViewMeasures;

use crate::limits::longer;
use crate::support::Unavailable;

pub(crate) const NAME: &str = "component-visibility";

/// Requires targets within a radius to be in view from an eye point above
/// each selected component.
///
/// The eye stands `eye_height` above the component's base (the bottom of
/// its vertical extent), over the centre of its footprint. Every object
/// `targets` picks whose nearest point lies within `radius` of the eye is a
/// target; `blockers` picks the objects that may hide one. The component
/// itself and the target never block.
///
/// - `mode: at-least` requires at least `minimum` targets in view (one when
///   not declared).
/// - `mode: none` requires no target in view.
///
/// A target is in view when a straight segment from the eye reaches it past
/// every blocker (a witness point on it proves this), and hidden when the
/// blockers cover every ray to it. Neither may be provable, for a target
/// seen edge-on, flush with a blocker or only by a sliver; such a target is
/// undecided. Undecided targets, targets whose selection or distance is
/// undecided, and undecided blockers leave the component not evaluated
/// unless they cannot change the verdict. An eye whose centre or base is
/// not known exactly is not evaluated, and neither is a component whose views
/// together take more work than the sight service's budget.
///
/// Transparent blockers are left out by the `blockers` selection, through
/// `axioval:presentation.Transparency`; the rule has no threshold of its own.
pub struct ComponentVisibility;

static TEMPLATE: LazyLock<Template> = LazyLock::new(template::template);

/// The plans of the rules bound to it, kept across runs.
static PLANS: crate::templates::Plans = crate::templates::Plans::new();

impl RuleCapability for ComponentVisibility {
    /// The bodies of its subjects, targets and blockers, through the sight,
    /// plan-span and vertical-extent services (#448): a sight line is
    /// blocked by the blockers named alone.
    fn geometry_reach(&self, rule: &axioval_engine::CompiledRule) -> axioval_engine::GeometryReach {
        crate::reach::selected(
            rule,
            &["targets", "blockers"],
            crate::reach::of![
                SightServiceHandle,
                PlanSpanServiceHandle,
                VerticalExtentServiceHandle
            ],
        )
    }

    fn id(&self) -> &'static str {
        template::ID
    }

    fn parameters(&self) -> Vec<ParameterDescriptor> {
        TEMPLATE.parameters.clone()
    }

    fn evaluate(&self, context: &RuleContext<'_>, rule: &CompiledRule) -> CapabilityEvaluation {
        crate::templates::run((&TEMPLATE, &PLANS), context, rule)
    }

    fn template(&self) -> Option<&Template> {
        Some(&TEMPLATE)
    }
}

pub(crate) struct Services<'a> {
    sight: &'a SightServiceHandle,
    centres: &'a PlanSpanServiceHandle,
    extents: &'a VerticalExtentServiceHandle,
}

impl<'a> Services<'a> {
    pub(crate) fn of(context: &RuleContext<'a>) -> Result<Self, Unavailable> {
        let missing = |what: &str| {
            (
                NotEvaluatedReason::MissingService,
                message!("{what} service is not registered", what),
            )
        };
        Ok(Self {
            sight: context
                .services
                .get::<SightServiceHandle>()
                .ok_or_else(|| missing("line-of-sight"))?,
            centres: context
                .services
                .get::<PlanSpanServiceHandle>()
                .ok_or_else(|| missing("plan-span"))?,
            extents: context
                .services
                .get::<VerticalExtentServiceHandle>()
                .ok_or_else(|| missing("vertical-extent"))?,
        })
    }
}

/// The objects a selector picks, and those it cannot decide.
pub(crate) struct Picked {
    pub(crate) matched: BTreeSet<ObjectId>,
    pub(crate) undecided: BTreeSet<ObjectId>,
}

impl Picked {
    #[cfg(feature = "parity-reference")]
    pub(crate) fn of(context: &RuleContext<'_>, selector: &axioval_ir::contract::Selector) -> Self {
        let (matched, selection) = crate::selection::select_objects(context, selector);
        Self {
            matched: matched.iter().map(|object| object.id.clone()).collect(),
            undecided: selection
                .not_evaluated_outcomes()
                .iter()
                .filter_map(|outcome| outcome.object_id().cloned())
                .collect(),
        }
    }

    fn all(&self) -> impl Iterator<Item = &ObjectId> {
        self.matched.iter().chain(&self.undecided)
    }
}

/// Whether one target is in view.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Seen {
    Surely,
    Maybe,
    No,
}

/// The targets of one component, sorted by what is known of them.
pub(crate) struct View {
    pub(crate) visible: Vec<ObjectId>,
    /// Targets that may be in view, and why they are not known to be.
    pub(crate) unknown: Vec<(ObjectId, String)>,
    /// Targets in range, known hidden.
    pub(crate) hidden: Vec<ObjectId>,
    /// The blockers that hide them, together where no one does alone.
    hiding: BTreeSet<ObjectId>,
    pub(crate) evidence: Vec<Evidence>,
}

impl View {
    /// The view from the eye `eye_height` above the component's base over
    /// its centre, of the targets within `radius`. A centre known only
    /// within a bound is looked from at every position it may have.
    #[allow(clippy::too_many_lines)] // One measurement, read in order.
    pub(crate) fn of(
        services: &Services<'_>,
        (eye_height, radius): (f64, f64),
        targets: &Picked,
        blockers: &Picked,
        component: &Object,
    ) -> Result<Self, Unavailable> {
        let own = &component.id;
        let centre = services.centres.measure_centre(own).map_err(|error| {
            (
                NotEvaluatedReason::BackendUnavailable,
                message!("the centre of {own} cannot be located: {error}", own, error),
            )
        })?;
        let extent = services
            .extents
            .measure_vertical_extent(own)
            .map_err(|error| {
                (
                    NotEvaluatedReason::BackendUnavailable,
                    message!("the base of {own} cannot be measured: {error}", own, error),
                )
            })?;
        let base = extent.bottom();
        if !base.is_exact() {
            return Err((
                NotEvaluatedReason::IncompleteEvidence,
                message!(
                    "the base of {own} is not known exactly, so the eye is not a point",
                    own
                ),
            ));
        }
        let [x, y] = centre.point();
        let eye = [x, y, base.lower_metres() + eye_height];
        let mut view = Self {
            visible: Vec::new(),
            unknown: Vec::new(),
            hidden: Vec::new(),
            hiding: BTreeSet::new(),
            evidence: vec![centre.evidence().clone(), extent.evidence().clone()],
        };
        // The targets are looked at together: the service reads each blocker
        // once, and the whole view shares one budget.
        let except_own = |list: &mut dyn Iterator<Item = &ObjectId>| -> Vec<ObjectId> {
            list.filter(|object| *object != own).cloned().collect()
        };
        let looked_at = except_own(&mut targets.all());
        let ask = |targets: &[ObjectId], past: Vec<ObjectId>| {
            let answers = match SightSurvey::try_new(eye, targets.to_vec(), past, Some(radius))
                .and_then(|survey| survey.with_eye_within(centre.radius_metres()))
            {
                Ok(survey) => services.sight.survey_sights(&survey),
                Err(error) => vec![Err(error); targets.len()],
            };
            match answers
                .iter()
                .find(|answer| matches!(answer, Err(SightError::OverBudget { .. })))
            {
                Some(Err(error)) => Err((
                    NotEvaluatedReason::ResourceLimit,
                    message!(
                        "the view from above {own} was not decided: {error}",
                        own,
                        error
                    ),
                )),
                _ => Ok(answers),
            }
        };
        let answers = ask(&looked_at, except_own(&mut blockers.all()))?;
        // Targets hidden by blockers whose selection is undecided are looked
        // at again past the others alone.
        let doubtful: Vec<ObjectId> = looked_at
            .iter()
            .zip(&answers)
            .filter(|(_, answer)| {
                answer
                    .as_ref()
                    .is_ok_and(|answer| hidden_in_doubt(answer, blockers, radius))
            })
            .map(|(target, _)| target.clone())
            .collect();
        let again: BTreeMap<ObjectId, Result<SightEvidence, SightError>> = if doubtful.is_empty() {
            BTreeMap::new()
        } else {
            let answers = ask(&doubtful, except_own(&mut blockers.matched.iter()))?;
            doubtful.into_iter().zip(answers).collect()
        };
        for (target, answer) in looked_at.iter().zip(answers) {
            let selected = targets.matched.contains(target);
            let (seen, why) = match answer {
                Err(error) => (Seen::Maybe, describe(&error)),
                Ok(answer) => view.classify(&answer, radius, again.get(target)),
            };
            match (seen, selected) {
                (Seen::No, _) => {
                    if !why.is_empty() {
                        view.hidden.push(target.clone());
                    }
                }
                (Seen::Surely, true) => view.visible.push(target.clone()),
                (Seen::Surely, false) => view.unknown.push((
                    target.clone(),
                    "is in view, but whether it is a target is undecided".to_owned(),
                )),
                (Seen::Maybe, _) => view.unknown.push((target.clone(), why)),
            }
        }
        Ok(view)
    }

    /// Names the blockers that hide the hidden targets, the first three.
    pub(crate) fn hiding(&self) -> String {
        let named = self
            .hiding
            .iter()
            .take(3)
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .listed(", ");
        match self.hiding.len().saturating_sub(3) {
            0 => named,
            more => message!("{named} and {more} more", named, more),
        }
    }

    /// What one answer shows, with a reason when the target is undecided
    /// or, for a target known not in view, `hidden` when it is in range.
    /// `without_undecided` is the answer past the surely selected blockers
    /// alone, for a target others may hide ([`hidden_in_doubt`]).
    fn classify(
        &mut self,
        answer: &SightEvidence,
        radius: f64,
        without_undecided: Option<&Result<SightEvidence, SightError>>,
    ) -> (Seen, String) {
        let (near, far) = answer.distance_metres();
        let Some(outcome) = answer.outcome() else {
            return (Seen::No, String::new());
        };
        if longer((near, far), radius) == Some(true) {
            return (Seen::No, String::new());
        }
        let in_range = longer((near, far), radius) == Some(false);
        let straddles = || {
            message!(
                "lies between {near:.3} and {far:.3} m from the eye",
                near,
                far
            )
        };
        match outcome {
            SightOutcome::Visible { .. } => {
                self.evidence.push(answer.evidence().clone());
                if in_range {
                    (Seen::Surely, String::new())
                } else {
                    (
                        Seen::Maybe,
                        message!("is in view but {straddles}", straddles = straddles()),
                    )
                }
            }
            SightOutcome::Hidden { .. } => {
                let answer = match without_undecided {
                    None => answer,
                    Some(Ok(again)) => again,
                    Some(Err(error)) => return (Seen::Maybe, describe(error)),
                };
                if let Some(SightOutcome::Hidden { occluders }) = answer.outcome() {
                    self.evidence.push(answer.evidence().clone());
                    self.hiding.extend(occluders.iter().cloned());
                    (Seen::No, "hidden".into())
                } else {
                    (
                        Seen::Maybe,
                        "is hidden only by blockers whose selection is undecided".into(),
                    )
                }
            }
            SightOutcome::Undecided => (
                Seen::Maybe,
                "can be proven neither in view nor hidden (seen edge-on, flush with a blocker, or \
                 in view only by a sliver)"
                    .into(),
            ),
        }
    }
}

/// Whether a target in range is hidden by a blocker whose selection is
/// undecided.
fn hidden_in_doubt(answer: &SightEvidence, blockers: &Picked, radius: f64) -> bool {
    longer(answer.distance_metres(), radius) != Some(true)
        && matches!(
            answer.outcome(),
            Some(SightOutcome::Hidden { occluders })
                if !occluders.iter().all(|occluder| blockers.matched.contains(occluder))
        )
}

fn describe(error: &SightError) -> String {
    message!("cannot be assessed: {error}", error)
}
