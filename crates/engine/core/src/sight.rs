//! Lines of sight: whether any part of a target is in view from an eye
//! point, past a stated set of blockers.
//!
//! ADR 0004: this seam proves what can be seen. How many targets must be in
//! view, from which eye and within what radius, is a rule's judgement.
//!
//! Each answer is one of three, and only two of them are proofs. **Visible**
//! names a witness: a point of the target the straight segment from the eye
//! reaches before it meets any blocker. **Hidden** names the occluders that
//! together cover every ray from the eye to the target. **Undecided** is
//! neither, never a guess: a target seen edge-on, flush with a blocker, or
//! in view only by a sliver.
//!
//! Blockers are the request's (the rule's selection), never the host's: an
//! answer naming an occluder the request did not send is refused.

use std::collections::BTreeSet;
use std::sync::Arc;

use axioval_ir::{Evidence, ObjectId};
use thiserror::Error;

/// Failure to assess a line of sight.
#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum SightError {
    /// The service holds no geometry for this object.
    #[error("{}", message!("no geometry for `{value}`", value = _0))]
    UnknownObject(ObjectId),
    /// The request is malformed: a non-finite eye, a negative range, or the
    /// target among its own blockers.
    #[error("{}", message!("invalid sight request: {value}", value = _0))]
    InvalidRequest(String),
    /// The geometry could not be assessed, for example a blocker whose body
    /// was not measured or a tessellated target.
    #[error("{}", message!("line of sight unavailable: {value}", value = _0))]
    Unavailable(String),
    /// The answer does not fit the request: another target, an occluder the
    /// request did not send, a witness that is not finite, or a distance
    /// whose bounds are reversed.
    #[error("{}", message!("line-of-sight evidence is invalid: {value}", value = _0))]
    InvalidEvidence(String),
    /// The views asked together take more work than their budget, counted in
    /// steps of the search and never in time, so the same question runs out
    /// alike on every machine.
    #[error("{}", message!("the search for the views was stopped past the sight budget of {budget} steps", budget))]
    OverBudget {
        /// The budget, in steps.
        budget: u64,
    },
}

/// A question about one target: is any part of it in view from `eye`?
#[derive(Clone, Debug, PartialEq)]
pub struct SightRequest {
    eye: [f64; 3],
    target: ObjectId,
    blockers: Vec<ObjectId>,
    within: Option<f64>,
    eye_within: f64,
}

impl SightRequest {
    /// A line of sight from `eye` (canonical metres, the source's coordinate
    /// system) to `target`, past `blockers`, which are sorted and
    /// deduplicated.
    ///
    /// With `within`, the service measures the distance first and does not
    /// look at a target surely farther than that from the eye.
    ///
    /// # Errors
    ///
    /// [`SightError::InvalidRequest`] for a non-finite eye, a range that is
    /// negative or not finite, or a target among its blockers.
    pub fn try_new(
        eye: [f64; 3],
        target: ObjectId,
        mut blockers: Vec<ObjectId>,
        within: Option<f64>,
    ) -> Result<Self, SightError> {
        check_eye(eye, within)?;
        blockers.sort();
        blockers.dedup();
        if blockers.binary_search(&target).is_ok() {
            return Err(SightError::InvalidRequest(message!(
                "{target} cannot block the view of itself",
                target
            )));
        }
        Ok(Self {
            eye,
            target,
            blockers,
            within,
            eye_within: 0.0,
        })
    }

    /// The eye point, in canonical metres.
    #[must_use]
    pub fn eye(&self) -> [f64; 3] {
        self.eye
    }

    /// The same question from an eye known only to lie within `metres` of the
    /// point in plan, at its height, such as over a room's centre whose
    /// corners rounded: an answer holds from every position it may have. Only
    /// a service that [bounds eyes](SightService::bounds_eyes) is asked.
    ///
    /// # Errors
    ///
    /// [`SightError::InvalidRequest`] for a bound that is negative or not
    /// finite.
    pub fn with_eye_within(mut self, metres: f64) -> Result<Self, SightError> {
        if !metres.is_finite() || metres < 0.0 {
            return Err(SightError::InvalidRequest(
                "the eye's bound is not a non-negative length".into(),
            ));
        }
        self.eye_within = metres;
        Ok(self)
    }

    /// How far the eye may lie from its point in plan; zero for one known
    /// exactly.
    #[must_use]
    pub fn eye_within_metres(&self) -> f64 {
        self.eye_within
    }

    /// The object looked at.
    #[must_use]
    pub fn target(&self) -> &ObjectId {
        &self.target
    }

    /// The objects that may block the view, sorted and unique.
    #[must_use]
    pub fn blockers(&self) -> &[ObjectId] {
        &self.blockers
    }

    /// The range beyond which the target is not looked at.
    #[must_use]
    pub fn within_metres(&self) -> Option<f64> {
        self.within
    }
}

/// A question about many targets from one eye: is any part of each in view
/// past the same blockers?
///
/// A target among the blockers does not block the view of itself. The
/// answers share one budget of work ([`SightError::OverBudget`]).
#[derive(Clone, Debug, PartialEq)]
pub struct SightSurvey {
    eye: [f64; 3],
    targets: Vec<ObjectId>,
    blockers: Vec<ObjectId>,
    within: Option<f64>,
    eye_within: f64,
}

impl SightSurvey {
    /// The lines of sight from `eye` to each of `targets`, answered in that
    /// order, past `blockers`, which are sorted and deduplicated; `within`
    /// as in [`SightRequest::try_new`].
    ///
    /// # Errors
    ///
    /// [`SightError::InvalidRequest`] for a non-finite eye or a range that
    /// is negative or not finite.
    pub fn try_new(
        eye: [f64; 3],
        targets: Vec<ObjectId>,
        mut blockers: Vec<ObjectId>,
        within: Option<f64>,
    ) -> Result<Self, SightError> {
        check_eye(eye, within)?;
        blockers.sort();
        blockers.dedup();
        Ok(Self {
            eye,
            targets,
            blockers,
            within,
            eye_within: 0.0,
        })
    }

    /// The eye point, in canonical metres.
    #[must_use]
    pub fn eye(&self) -> [f64; 3] {
        self.eye
    }

    /// The same question from an eye known only to lie within `metres` of the
    /// point in plan, at its height, such as over a room's centre whose
    /// corners rounded: an answer holds from every position it may have. Only
    /// a service that [bounds eyes](SightService::bounds_eyes) is asked.
    ///
    /// # Errors
    ///
    /// [`SightError::InvalidRequest`] for a bound that is negative or not
    /// finite.
    pub fn with_eye_within(mut self, metres: f64) -> Result<Self, SightError> {
        if !metres.is_finite() || metres < 0.0 {
            return Err(SightError::InvalidRequest(
                "the eye's bound is not a non-negative length".into(),
            ));
        }
        self.eye_within = metres;
        Ok(self)
    }

    /// How far the eye may lie from its point in plan; zero for one known
    /// exactly.
    #[must_use]
    pub fn eye_within_metres(&self) -> f64 {
        self.eye_within
    }

    /// The objects looked at, in the order they are answered.
    #[must_use]
    pub fn targets(&self) -> &[ObjectId] {
        &self.targets
    }

    /// The objects that may block a view, sorted and unique.
    #[must_use]
    pub fn blockers(&self) -> &[ObjectId] {
        &self.blockers
    }

    /// The range beyond which a target is not looked at.
    #[must_use]
    pub fn within_metres(&self) -> Option<f64> {
        self.within
    }

    /// The question about one target alone.
    #[must_use]
    pub fn request(&self, target: &ObjectId) -> SightRequest {
        SightRequest {
            eye: self.eye,
            target: target.clone(),
            blockers: self
                .blockers
                .iter()
                .filter(|blocker| *blocker != target)
                .cloned()
                .collect(),
            within: self.within,
            eye_within: self.eye_within,
        }
    }
}

fn check_eye(eye: [f64; 3], within: Option<f64>) -> Result<(), SightError> {
    if !eye.iter().all(|value| value.is_finite()) {
        return Err(SightError::InvalidRequest(
            "the eye is not a finite point".into(),
        ));
    }
    if within.is_some_and(|range| !range.is_finite() || range < 0.0) {
        return Err(SightError::InvalidRequest(
            "the range is not a non-negative length".into(),
        ));
    }
    Ok(())
}

/// What was proven about the view of one target.
#[derive(Clone, Debug, PartialEq)]
pub enum SightOutcome {
    /// The segment from the eye to `through`, a point of the target, meets
    /// no blocker before it reaches the target.
    Visible {
        /// The witness point on the target, in canonical metres.
        through: [f64; 3],
    },
    /// Every ray from the eye to the target meets one of `occluders` first.
    Hidden {
        /// The blockers the proof used, sorted and unique, never empty.
        occluders: Vec<ObjectId>,
    },
    /// Neither could be proven.
    Undecided,
}

/// The answer to a [`SightRequest`].
#[derive(Clone, Debug, PartialEq)]
pub struct SightEvidence {
    target: ObjectId,
    distance: (f64, f64),
    outcome: Option<SightOutcome>,
    evidence: Evidence,
}

impl SightEvidence {
    /// The view of `target`: the distance from the eye to its nearest point,
    /// known to lie in `distance` (metres, inclusive), and the outcome, which
    /// is `None` only when the target lies surely beyond the request's range.
    ///
    /// # Errors
    ///
    /// [`SightError::InvalidEvidence`] for reversed, negative or non-finite
    /// distance bounds, a witness that is not finite, a hidden target with no
    /// occluders, or evidence without a locator.
    pub fn try_new(
        target: ObjectId,
        distance: (f64, f64),
        mut outcome: Option<SightOutcome>,
        evidence: Evidence,
    ) -> Result<Self, SightError> {
        let (lower, upper) = distance;
        if !lower.is_finite() || !upper.is_finite() || lower < 0.0 || lower > upper {
            return Err(SightError::InvalidEvidence(
                "the distance bounds are not an interval of lengths".into(),
            ));
        }
        match &mut outcome {
            Some(SightOutcome::Visible { through }) if !through.iter().all(|v| v.is_finite()) => {
                return Err(SightError::InvalidEvidence(
                    "the witness is not a finite point".into(),
                ));
            }
            Some(SightOutcome::Hidden { occluders }) => {
                occluders.sort();
                occluders.dedup();
                if occluders.is_empty() {
                    return Err(SightError::InvalidEvidence(
                        "a hidden target names no occluder".into(),
                    ));
                }
            }
            _ => {}
        }
        if evidence.locator.trim().is_empty() {
            return Err(SightError::InvalidEvidence(
                "the evidence has no locator".into(),
            ));
        }
        Ok(Self {
            target,
            distance,
            outcome,
            evidence,
        })
    }

    /// The object looked at.
    #[must_use]
    pub fn target(&self) -> &ObjectId {
        &self.target
    }

    /// Bounds on the distance from the eye to the target's nearest point, in
    /// metres.
    #[must_use]
    pub fn distance_metres(&self) -> (f64, f64) {
        self.distance
    }

    /// The outcome, or `None` for a target surely beyond the range.
    #[must_use]
    pub fn outcome(&self) -> Option<&SightOutcome> {
        self.outcome.as_ref()
    }

    /// Reviewable provenance of the assessment.
    #[must_use]
    pub fn evidence(&self) -> &Evidence {
        &self.evidence
    }
}

/// A question about how high obstacles rise in front of an eye: the
/// greatest elevation angle above the eye's horizontal plane of any point
/// of `obstacles` lying in front of the eye along `toward` and within
/// `half_width` of it in plan.
///
/// "In front" is strictly ahead: a point counts only where its plan
/// distance along `toward` exceeds a micrometre, so a body flush with the
/// face the eye stands on does not rise straight above it.
#[derive(Clone, Debug, PartialEq)]
pub struct SkyObstructionRequest {
    from: ObjectId,
    eye: [f64; 3],
    toward: [f64; 2],
    half_width: f64,
    obstacles: Vec<ObjectId>,
}

impl SkyObstructionRequest {
    /// From `eye` on `from` (canonical metres, its source's coordinate
    /// system), looking along the plan direction `toward` (normalised here), over a
    /// sector reaching `half_width` radians to either side, at most a
    /// quarter turn, past `obstacles`, which are sorted and deduplicated.
    ///
    /// # Errors
    ///
    /// [`SightError::InvalidRequest`] for a non-finite eye, a direction
    /// that is not a finite non-zero plan vector, a half-width outside
    /// `[0, π/2]`, or `from` among its own obstacles.
    pub fn try_new(
        from: ObjectId,
        eye: [f64; 3],
        toward: [f64; 2],
        half_width: f64,
        mut obstacles: Vec<ObjectId>,
    ) -> Result<Self, SightError> {
        if !eye.iter().all(|value| value.is_finite()) {
            return Err(SightError::InvalidRequest(
                "the eye is not a finite point".into(),
            ));
        }
        let length = toward[0].hypot(toward[1]);
        if !length.is_finite() || length == 0.0 {
            return Err(SightError::InvalidRequest(
                "the direction is not a finite plan vector".into(),
            ));
        }
        if !(0.0..=std::f64::consts::FRAC_PI_2).contains(&half_width) {
            return Err(SightError::InvalidRequest(
                "the sector reaches more than a quarter turn to either side".into(),
            ));
        }
        obstacles.sort();
        obstacles.dedup();
        if obstacles.binary_search(&from).is_ok() {
            return Err(SightError::InvalidRequest(message!(
                "{from} cannot obstruct the view from itself",
                from
            )));
        }
        Ok(Self {
            from,
            eye,
            toward: [toward[0] / length, toward[1] / length],
            half_width,
            obstacles,
        })
    }

    /// The object the eye stands on.
    #[must_use]
    pub fn from(&self) -> &ObjectId {
        &self.from
    }

    /// The eye point, in canonical metres.
    #[must_use]
    pub fn eye(&self) -> [f64; 3] {
        self.eye
    }

    /// The unit plan direction looked along.
    #[must_use]
    pub fn toward(&self) -> [f64; 2] {
        self.toward
    }

    /// How far the sector reaches to either side of the direction, in
    /// radians.
    #[must_use]
    pub fn half_width(&self) -> f64 {
        self.half_width
    }

    /// The objects that may rise in front of the eye, sorted and unique.
    #[must_use]
    pub fn obstacles(&self) -> &[ObjectId] {
        &self.obstacles
    }
}

/// The answer to an [`SkyObstructionRequest`]: the greatest elevation angle, in
/// radians in `[0, π/2]`, zero where nothing rises above the horizon, and
/// the obstacles that may attain it.
#[derive(Clone, Debug, PartialEq)]
pub struct SkyObstruction {
    angle: (f64, f64),
    highest: Vec<ObjectId>,
    evidence: Evidence,
}

impl SkyObstruction {
    /// An angle sure to lie in `angle`, attained by one of `highest`
    /// (sorted here); none where it is zero because nothing rises above the
    /// horizon.
    ///
    /// # Errors
    ///
    /// [`SightError::InvalidEvidence`] for bounds that are reversed, not
    /// finite or outside `[0, π/2]`, an angle above zero with no obstacle
    /// attaining it, or evidence without a locator.
    pub fn try_new(
        (lower, upper): (f64, f64),
        mut highest: Vec<ObjectId>,
        evidence: Evidence,
    ) -> Result<Self, SightError> {
        if !lower.is_finite()
            || !upper.is_finite()
            || lower < 0.0
            || lower > upper
            || upper > std::f64::consts::FRAC_PI_2.next_up()
        {
            return Err(SightError::InvalidEvidence(
                "the elevation bounds are not an interval of angles above the horizon".into(),
            ));
        }
        highest.sort();
        highest.dedup();
        if lower > 0.0 && highest.is_empty() {
            return Err(SightError::InvalidEvidence(
                "an elevation above the horizon names no obstacle".into(),
            ));
        }
        if evidence.locator.trim().is_empty() {
            return Err(SightError::InvalidEvidence(
                "the evidence has no locator".into(),
            ));
        }
        Ok(Self {
            angle: (lower, upper),
            highest,
            evidence,
        })
    }

    /// Bounds on the greatest elevation angle, in radians.
    #[must_use]
    pub fn angle_radians(&self) -> (f64, f64) {
        self.angle
    }

    /// The obstacles that may rise highest, sorted and unique.
    #[must_use]
    pub fn highest(&self) -> &[ObjectId] {
        &self.highest
    }

    /// Reviewable provenance of the measurement.
    #[must_use]
    pub fn evidence(&self) -> &Evidence {
        &self.evidence
    }
}

/// A survey's views, looked at one by one ([`SightService::views`]).
pub trait SightViews {
    /// The view of `target` as [`SightService::survey_sights`] answers it
    /// where no other target shares its budget.
    fn look_at(&mut self, target: &ObjectId) -> SightView;

    /// How `target` lies to the survey's range, told without looking past
    /// any blocker. A target that may lie within it is looked at, and what
    /// is then seen rests on no range: it answers a survey of any other that
    /// looks at the target too (#686). Unknown unless the service tells.
    fn range(&mut self, target: &ObjectId) -> SightRange {
        let _ = target;
        SightRange::Unknown
    }

    /// The most steps the survey's views may take together.
    fn budget(&self) -> u64;
}

/// How a target lies to a survey's range ([`SightViews::range`]).
#[derive(Clone, Debug, PartialEq)]
pub enum SightRange {
    /// The service does not tell: its views may rest on the range.
    Unknown,
    /// Surely farther: the view, which looks at nothing.
    Beyond(Box<SightView>),
    /// It may lie within the range, or cannot be measured.
    Within,
}

/// One view of a survey, and what it takes of the survey's budget.
#[derive(Clone, Debug, PartialEq)]
pub struct SightView {
    /// The answer.
    pub answer: Result<SightEvidence, SightError>,
    /// The steps taken, those reading the blockers aside.
    pub steps: u64,
    /// The blockers read, each with the steps that took: a survey reads
    /// each once for all its targets.
    pub read: Vec<(ObjectId, u64)>,
}

/// Assesses lines of sight between an eye point and model objects.
pub trait SightService: Send + Sync + 'static {
    /// What the service measures from beside its requests, for a run that
    /// keeps measurements for the next revision of its model
    /// ([`crate::KeptMeasurements`], #409). None unless the service states
    /// it: it is then asked again in every run.
    // gate: reads
    fn content(&self) -> Option<&dyn crate::MeasuredContent> {
        None
    }
    /// Whether any part of the request's target is in view from its eye.
    // gate: measures truth
    fn assess_sight(&self, request: &SightRequest) -> Result<SightEvidence, SightError>;

    /// Whether any part of each of the survey's targets is in view from its
    /// eye: one answer per target, in the survey's order.
    ///
    /// A service may read the blockers once for all targets, and stops with
    /// [`SightError::OverBudget`] once the targets together take more work
    /// than it allows one survey; every target not decided by then is
    /// answered with it. The default asks [`Self::assess_sight`] for each.
    // gate: measures truth
    fn survey_sights(&self, survey: &SightSurvey) -> Vec<Result<SightEvidence, SightError>> {
        survey
            .targets()
            .iter()
            .map(|target| self.assess_sight(&survey.request(target)))
            .collect()
    }

    /// The survey's views one by one, for a run that keeps measurements for
    /// the next revision of its model: a target past whose blockers nothing
    /// changed is then not looked at again. None from a service that answers
    /// a survey only as a whole.
    // gate: reads
    fn views<'s>(&'s self, survey: &'s SightSurvey) -> Option<Box<dyn SightViews + 's>> {
        let _ = survey;
        None
    }

    /// Whether every answer holds from each position of an eye known only
    /// within a bound ([`SightRequest::with_eye_within`]). The default is
    /// `false`, and the handle then refuses such a question rather than let
    /// the service answer from the eye's point alone.
    // gate: reads
    fn bounds_eyes(&self) -> bool {
        false
    }

    /// How high the request's obstacles rise in front of its eye.
    ///
    /// The default refuses with [`SightError::Unavailable`], so a service
    /// that does not measure elevations fails closed.
    // gate: measures plane_angle
    fn measure_sky_obstruction(
        &self,
        request: &SkyObstructionRequest,
    ) -> Result<SkyObstruction, SightError> {
        let _ = request;
        Err(SightError::Unavailable(
            "this service does not measure elevation angles".into(),
        ))
    }
}

/// Registry handle for a [`SightService`].
#[derive(Clone)]
pub struct SightServiceHandle(Arc<dyn SightService>);

impl SightServiceHandle {
    /// Wraps a trusted line-of-sight service.
    #[must_use]
    pub fn new(service: Arc<dyn SightService>) -> Self {
        Self(service)
    }

    /// Refuses an eye known only within a bound unless the service [bounds
    /// eyes](SightService::bounds_eyes).
    fn bounding(&self, eye_within: f64) -> Result<(), SightError> {
        if eye_within > 0.0 && !self.0.bounds_eyes() {
            return Err(SightError::Unavailable(
                "this service looks from no eye known only within a bound".into(),
            ));
        }
        Ok(())
    }

    /// The view of the request's target.
    ///
    /// An answer about another target, naming an occluder the request did
    /// not send, or skipping a target that may lie within the range, is
    /// refused.
    pub fn assess_sight(&self, request: &SightRequest) -> Result<SightEvidence, SightError> {
        self.bounding(request.eye_within_metres())?;
        let answer = crate::revision::kept(("sight", "sight"), self.0.content(), request, || {
            self.0.assess_sight(request)
        })?;
        checked(
            answer,
            (request.target(), request.blockers()),
            request.within_metres(),
        )
    }

    /// The survey's views taken one by one, each kept on its own, where the
    /// run keeps measurements. None where they together pass the budget:
    /// which of them run out then depends on the others.
    fn each(&self, survey: &SightSurvey) -> Option<Vec<Result<SightEvidence, SightError>>> {
        let content = self.0.content()?;
        if !crate::revision::keeping() {
            return None;
        }
        let mut views = self.0.views(survey)?;
        let mut left = views.budget();
        let mut read = BTreeSet::new();
        let mut answers = Vec::with_capacity(survey.targets().len());
        for target in survey.targets() {
            let range = views.range(target);
            let asked = (
                survey.eye,
                target,
                survey.within.filter(|_| range == SightRange::Unknown),
                survey.eye_within,
                views.budget(),
            );
            let view = match range {
                SightRange::Beyond(view) => *view,
                SightRange::Unknown | SightRange::Within => crate::revision::kept_past(
                    ("sight", "view"),
                    Some(content),
                    (&asked, survey.blockers()),
                    || views.look_at(target),
                ),
            };
            let mut steps = view.steps;
            for (blocker, taken) in view.read {
                if read.insert(blocker) {
                    steps = steps.saturating_add(taken);
                }
            }
            left = left.checked_sub(steps)?;
            answers.push(view.answer);
        }
        Some(answers)
    }

    /// The view of each of the survey's targets, in the survey's order.
    ///
    /// Each answer is held to what [`Self::assess_sight`] holds one to; an
    /// answer too few or too many refuses them all.
    #[must_use]
    pub fn survey_sights(&self, survey: &SightSurvey) -> Vec<Result<SightEvidence, SightError>> {
        if let Err(refused) = self.bounding(survey.eye_within_metres()) {
            return vec![Err(refused); survey.targets().len()];
        }
        let answers = self.each(survey).unwrap_or_else(|| {
            crate::revision::kept(("sight", "survey"), self.0.content(), survey, || {
                self.0.survey_sights(survey)
            })
        });
        if answers.len() != survey.targets().len() {
            let refused = SightError::InvalidEvidence(message!(
                "{answers} answers were returned for {targets} targets",
                answers = answers.len(),
                targets = survey.targets().len()
            ));
            return vec![Err(refused); survey.targets().len()];
        }
        answers
            .into_iter()
            .zip(survey.targets())
            .map(|(answer, target)| {
                checked(answer?, (target, survey.blockers()), survey.within_metres())
            })
            .collect()
    }

    /// How high the request's obstacles rise in front of its eye. An
    /// answer naming an obstacle the request did not send is refused.
    pub fn measure_sky_obstruction(
        &self,
        request: &SkyObstructionRequest,
    ) -> Result<SkyObstruction, SightError> {
        let answer = crate::revision::kept(
            ("sight", "sky-obstruction"),
            self.0.content(),
            request,
            || self.0.measure_sky_obstruction(request),
        )?;
        if let Some(stranger) = answer
            .highest()
            .iter()
            .find(|obstacle| request.obstacles().binary_search(obstacle).is_err())
        {
            return Err(SightError::InvalidEvidence(message!(
                "{stranger} was not among the requested obstacles",
                stranger
            )));
        }
        Ok(answer)
    }
}

/// `answer`, refused unless it is about `target`, names only occluders among
/// `blockers` other than the target, and skips it only beyond the range.
fn checked(
    answer: SightEvidence,
    (target, blockers): (&ObjectId, &[ObjectId]),
    within: Option<f64>,
) -> Result<SightEvidence, SightError> {
    if answer.target() != target {
        return Err(SightError::InvalidEvidence(message!(
            "an answer about {target} was returned for {target_2}",
            target = answer.target(),
            target_2 = target
        )));
    }
    if let Some(SightOutcome::Hidden { occluders }) = answer.outcome()
        && let Some(stranger) = occluders
            .iter()
            .find(|occluder| *occluder == target || blockers.binary_search(occluder).is_err())
    {
        return Err(SightError::InvalidEvidence(message!(
            "{stranger} was not among the requested blockers",
            stranger
        )));
    }
    if answer.outcome().is_none() && !within.is_some_and(|range| answer.distance_metres().0 > range)
    {
        return Err(SightError::InvalidEvidence(message!(
            "{target} may lie within range but was not looked at",
            target
        )));
    }
    Ok(answer)
}

crate::renamed::named! {
    enum SightError { UnknownObject(value), InvalidRequest(value), Unavailable(value), InvalidEvidence(value), OverBudget { budget } }
    struct SightEvidence { target, distance, outcome, evidence }
    enum SightOutcome { Visible { through }, Hidden { occluders }, Undecided }
    struct SightView { answer, steps, read }
    struct SkyObstruction { angle, highest, evidence }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axioval_ir::SourceId;

    fn id(local: &str) -> ObjectId {
        ObjectId::new(SourceId::new("cad", "m").unwrap(), local).unwrap()
    }

    fn evidence() -> Evidence {
        Evidence::exact(SourceId::new("cad", "m").unwrap(), "sight:a")
    }

    struct Answer(Option<SightOutcome>, (f64, f64), ObjectId);

    impl SightService for Answer {
        fn assess_sight(&self, _: &SightRequest) -> Result<SightEvidence, SightError> {
            SightEvidence::try_new(self.2.clone(), self.1, self.0.clone(), evidence())
        }
    }

    fn handle(
        outcome: Option<SightOutcome>,
        distance: (f64, f64),
        target: &str,
    ) -> SightServiceHandle {
        SightServiceHandle::new(Arc::new(Answer(outcome, distance, id(target))))
    }

    #[test]
    fn a_request_refuses_a_bad_eye_range_or_a_self_blocking_target() {
        assert!(SightRequest::try_new([0.0, f64::NAN, 0.0], id("t"), vec![], None).is_err());
        assert!(SightRequest::try_new([0.0; 3], id("t"), vec![], Some(-1.0)).is_err());
        assert!(SightRequest::try_new([0.0; 3], id("t"), vec![id("t")], None).is_err());
        let request = SightRequest::try_new(
            [0.0; 3],
            id("t"),
            vec![id("b"), id("a"), id("b")],
            Some(2.0),
        )
        .unwrap();
        assert_eq!(request.blockers(), [id("a"), id("b")]);
    }

    #[test]
    fn evidence_needs_an_interval_a_finite_witness_and_occluders() {
        let hidden = |occluders| Some(SightOutcome::Hidden { occluders });
        assert!(SightEvidence::try_new(id("t"), (2.0, 1.0), None, evidence()).is_err());
        assert!(SightEvidence::try_new(id("t"), (1.0, 1.0), hidden(vec![]), evidence()).is_err());
        let witness = Some(SightOutcome::Visible {
            through: [f64::INFINITY, 0.0, 0.0],
        });
        assert!(SightEvidence::try_new(id("t"), (1.0, 1.0), witness, evidence()).is_err());
        let sorted = SightEvidence::try_new(
            id("t"),
            (1.0, 1.0),
            hidden(vec![id("b"), id("a")]),
            evidence(),
        )
        .unwrap();
        assert_eq!(
            sorted.outcome(),
            Some(&SightOutcome::Hidden {
                occluders: vec![id("a"), id("b")]
            })
        );
    }

    #[test]
    fn an_obstruction_request_needs_a_direction_and_a_sector_within_a_quarter_turn() {
        assert!(
            SkyObstructionRequest::try_new(id("f"), [0.0; 3], [0.0, 0.0], 0.0, vec![]).is_err()
        );
        assert!(
            SkyObstructionRequest::try_new(id("f"), [0.0; 3], [0.0, 1.0], 2.0, vec![]).is_err()
        );
        assert!(
            SkyObstructionRequest::try_new(id("f"), [f64::NAN, 0.0, 0.0], [0.0, 1.0], 0.0, vec![])
                .is_err()
        );
        let request = SkyObstructionRequest::try_new(
            id("f"),
            [0.0; 3],
            [0.0, -2.0],
            0.5,
            vec![id("b"), id("a")],
        )
        .unwrap();
        assert!((request.toward()[1] + 1.0).abs() < 1e-15 && request.toward()[0].abs() < 1e-15);
        assert_eq!(request.obstacles(), [id("a"), id("b")]);
        assert!(
            SkyObstructionRequest::try_new(id("a"), [0.0; 3], [0.0, 1.0], 0.0, vec![id("a")])
                .is_err()
        );
    }

    #[test]
    fn an_obstruction_above_the_horizon_names_what_attains_it() {
        struct Stranger;
        impl SightService for Stranger {
            fn assess_sight(&self, _: &SightRequest) -> Result<SightEvidence, SightError> {
                Err(SightError::Unavailable("none".into()))
            }
            fn measure_sky_obstruction(
                &self,
                _: &SkyObstructionRequest,
            ) -> Result<SkyObstruction, SightError> {
                SkyObstruction::try_new((0.1, 0.1), vec![id("z")], evidence())
            }
        }
        assert!(SkyObstruction::try_new((0.1, 0.2), vec![], evidence()).is_err());
        assert!(SkyObstruction::try_new((0.2, 0.1), vec![id("a")], evidence()).is_err());
        assert!(SkyObstruction::try_new((0.0, 2.0), vec![id("a")], evidence()).is_err());
        assert!(SkyObstruction::try_new((0.0, 0.0), vec![], evidence()).is_ok());
        let request =
            SkyObstructionRequest::try_new(id("f"), [0.0; 3], [0.0, 1.0], 0.0, vec![id("a")])
                .unwrap();
        assert!(
            SightServiceHandle::new(Arc::new(Stranger))
                .measure_sky_obstruction(&request)
                .is_err()
        );
    }

    #[test]
    fn the_handle_refuses_strangers_other_targets_and_unlooked_targets_in_range() {
        let request = SightRequest::try_new([0.0; 3], id("t"), vec![id("a")], Some(2.0)).unwrap();
        let stranger = Some(SightOutcome::Hidden {
            occluders: vec![id("z")],
        });
        assert!(
            handle(stranger, (1.0, 1.0), "t")
                .assess_sight(&request)
                .is_err()
        );
        assert!(
            handle(Some(SightOutcome::Undecided), (1.0, 1.0), "u")
                .assess_sight(&request)
                .is_err()
        );
        assert!(
            handle(None, (1.5, 2.5), "t")
                .assess_sight(&request)
                .is_err()
        );
        assert!(handle(None, (2.5, 3.0), "t").assess_sight(&request).is_ok());
        let known = Some(SightOutcome::Hidden {
            occluders: vec![id("a")],
        });
        assert!(
            handle(known, (1.0, 1.0), "t")
                .assess_sight(&request)
                .is_ok()
        );
    }

    /// A service that does not bound eyes is not asked about one known only
    /// within a bound (#544).
    #[test]
    fn an_eye_within_a_bound_is_refused_unless_the_service_bounds_eyes() {
        struct Bounding(bool);
        impl SightService for Bounding {
            fn assess_sight(&self, request: &SightRequest) -> Result<SightEvidence, SightError> {
                assert!(self.0 || request.eye_within_metres() <= 0.0);
                SightEvidence::try_new(
                    request.target().clone(),
                    (1.0, 1.0),
                    Some(SightOutcome::Undecided),
                    evidence(),
                )
            }
            fn bounds_eyes(&self) -> bool {
                self.0
            }
        }
        let survey = SightSurvey::try_new([0.0; 3], vec![id("t"), id("u")], vec![], None).unwrap();
        let bounded = survey.clone().with_eye_within(1e-9).unwrap();
        assert!(survey.clone().with_eye_within(-1.0).is_err());
        assert!(survey.clone().with_eye_within(f64::NAN).is_err());
        let (blind, able) = (
            SightServiceHandle::new(Arc::new(Bounding(false))),
            SightServiceHandle::new(Arc::new(Bounding(true))),
        );
        assert!(blind.survey_sights(&survey).iter().all(Result::is_ok));
        assert!(able.survey_sights(&bounded).iter().all(Result::is_ok));
        assert!(able.assess_sight(&bounded.request(&id("t"))).is_ok());
        let refused = [
            blind.survey_sights(&bounded),
            vec![blind.assess_sight(&bounded.request(&id("t")))],
        ];
        assert_eq!(refused[0].len(), 2);
        assert!(
            refused
                .iter()
                .flatten()
                .all(|answer| matches!(answer, Err(SightError::Unavailable(_))))
        );
    }

    /// A survey asks each target past every blocker but itself, and holds
    /// every answer to what a single one is held to.
    #[test]
    fn a_survey_asks_for_each_target_and_checks_each_answer() {
        struct Each;
        impl SightService for Each {
            fn assess_sight(&self, request: &SightRequest) -> Result<SightEvidence, SightError> {
                assert!(!request.blockers().contains(request.target()));
                let outcome = Some(SightOutcome::Hidden {
                    occluders: vec![id("a")],
                });
                SightEvidence::try_new(request.target().clone(), (1.0, 1.0), outcome, evidence())
            }
        }
        struct Few;
        impl SightService for Few {
            fn assess_sight(&self, _: &SightRequest) -> Result<SightEvidence, SightError> {
                unreachable!("only surveyed")
            }
            fn survey_sights(&self, _: &SightSurvey) -> Vec<Result<SightEvidence, SightError>> {
                vec![Err(SightError::OverBudget { budget: 7 })]
            }
        }
        assert!(SightSurvey::try_new([f64::NAN, 0.0, 0.0], vec![], vec![], None).is_err());
        assert!(SightSurvey::try_new([0.0; 3], vec![], vec![], Some(-1.0)).is_err());
        let survey = SightSurvey::try_new(
            [0.0; 3],
            vec![id("t"), id("a"), id("b")],
            vec![id("b"), id("a"), id("b")],
            Some(2.0),
        )
        .unwrap();
        assert_eq!(survey.blockers(), [id("a"), id("b")]);
        let answers = SightServiceHandle::new(Arc::new(Each)).survey_sights(&survey);
        assert_eq!(answers.len(), 3);
        assert_eq!(answers[0].as_ref().unwrap().target(), &id("t"));
        // `a` cannot hide itself.
        assert!(matches!(answers[1], Err(SightError::InvalidEvidence(_))));
        assert!(answers[2].is_ok());
        let answers = SightServiceHandle::new(Arc::new(Few)).survey_sights(&survey);
        assert_eq!(answers.len(), 3);
        assert!(
            answers
                .iter()
                .all(|answer| matches!(answer, Err(SightError::InvalidEvidence(_))))
        );
    }
}
