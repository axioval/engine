//! Effective coverage: how much of a footprint the union of several sources'
//! effect areas covers.
//!
//! ADR 0004: this seam measures the covered area. Which sources count, how
//! far they reach and what share must be covered are a rule's judgement.
//!
//! Every source has an **effect area** in plan, of one [`EffectReach`] for
//! the whole request: its footprint grown by the range, the points within
//! the range of travel from its centre, the points it sees from its centre
//! within the range, or the disc of the range about a centre the request
//! states. The range is the request's, or each source's own
//! ([`CoverageRequest::with_ranges`]), an interval where it is known only
//! to one. The covered area is the union of the effect
//! areas clipped to the subject's footprint, reported as an interval: its
//! lower bound comes from inner bounds of the effects of *certain* sources
//! only, its upper bound from outer bounds of every effect. An effect that
//! could not be measured leaves the upper bound at the whole footprint.
//!
//! Travel and sight stay within the subject's **free region**: its footprint
//! less the footprints of the blockers. Blockers the request marks uncertain
//! narrow only the inner bounds, since they may be absent.
//!
//! A request may **continue effects into connected spaces**: the free region
//! then also holds the footprints of the connected spaces and of the doors
//! and openings (passages) joining them, so a sprinkler in the next room
//! travels or sees through an open doorway into the subject. The covered
//! area is still clipped to the subject's footprint. Connections the
//! request marks uncertain widen only the outer bounds, since they may be
//! absent; a connection that cannot be measured leaves the upper bound at
//! the whole footprint. A grown effect ignores walls already, so it takes
//! no connections.

use axioval_ir::{Evidence, ObjectId};

use crate::{PlanArea, PlanAreaError};

/// How far one source's effect reaches.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum EffectReach {
    /// The source's footprint grown by the range in every plan direction.
    Grown,
    /// The points of the free region whose shortest path within it from
    /// the source's footprint centre is no longer than the range.
    Travel,
    /// The points of the free region the source's footprint centre sees
    /// within it, no farther than the range.
    Visible,
    /// The disc of the range about the centre the request states for the
    /// source ([`CoverageRequest::with_centres`]), such as its placement's
    /// origin. The source's body is never measured, and walls do not cut
    /// the disc.
    Disc,
}

impl EffectReach {
    /// The reach's name, as a rule states it.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Grown => "grown",
            Self::Travel => "travel",
            Self::Visible => "visible",
            Self::Disc => "disc",
        }
    }
}

/// An object taking part in a coverage request, and whether it surely does.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Participant {
    object: ObjectId,
    certain: bool,
}

impl Participant {
    /// `object`, which surely takes part when `certain` and may otherwise.
    #[must_use]
    pub fn new(object: ObjectId, certain: bool) -> Self {
        Self { object, certain }
    }

    /// The participating object.
    #[must_use]
    pub fn object(&self) -> &ObjectId {
        &self.object
    }

    /// Whether it surely takes part.
    #[must_use]
    pub fn is_certain(&self) -> bool {
        self.certain
    }
}

/// The part of its reach a source has an effect in: a field in front of it,
/// not all round.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EffectField {
    /// Where the middle of the field faces in plan, in radians anticlockwise
    /// from the first axis, `(least, most)`; `None` where that is not known,
    /// so that it may face anywhere.
    pub towards: Option<(f64, f64)>,
    /// How far the field opens in all, in radians, `(least, most)`: a whole
    /// turn has no limit.
    pub opening: (f64, f64),
    /// Nearer than this it has no effect, in metres.
    pub from: f64,
}

/// A question about one subject: how much of its footprint the sources'
/// effect areas cover.
#[derive(Clone, Debug, PartialEq)]
pub struct CoverageRequest {
    subject: ObjectId,
    reach: EffectReach,
    range: f64,
    /// Each source's own range, in the sources' order; empty where the
    /// request's holds for all.
    ranges: Vec<(f64, f64)>,
    /// Each source's stated centre, in the sources' order; empty where none
    /// is stated.
    centres: Vec<[f64; 2]>,
    /// Each source's field, in the sources' order; empty where every one
    /// reaches all round.
    fields: Vec<EffectField>,
    sources: Vec<Participant>,
    blockers: Vec<Participant>,
    connected: Vec<Participant>,
    passages: Vec<Participant>,
}

impl CoverageRequest {
    /// Coverage of `subject` by `sources`, each reaching `range_metres` as
    /// `reach` says, travel and sight avoiding `blockers`.
    ///
    /// Sources and blockers are sorted by object; an object listed twice
    /// keeps its certain listing.
    ///
    /// # Errors
    ///
    /// [`PlanAreaError::Unavailable`] for a range that is negative or not
    /// finite, or an object that is both subject, source or blocker.
    pub fn try_new(
        subject: ObjectId,
        reach: EffectReach,
        range_metres: f64,
        sources: Vec<Participant>,
        blockers: Vec<Participant>,
    ) -> Result<Self, PlanAreaError> {
        if !range_metres.is_finite() || range_metres < 0.0 {
            return Err(PlanAreaError::Unavailable(message!(
                "a range of {range_metres} m is not a non-negative length",
                range_metres
            )));
        }
        let sources = merged(sources);
        let blockers = merged(blockers);
        let named = |list: &[Participant], object: &ObjectId| {
            list.iter()
                .any(|participant| participant.object() == object)
        };
        if named(&sources, &subject) || named(&blockers, &subject) {
            return Err(PlanAreaError::Unavailable(message!(
                "{subject} cannot cover or block its own footprint",
                subject
            )));
        }
        if let Some(both) = sources
            .iter()
            .find(|source| named(&blockers, source.object()))
        {
            return Err(PlanAreaError::Unavailable(message!(
                "{object} is both a source and a blocker",
                object = both.object()
            )));
        }
        Ok(Self {
            subject,
            reach,
            range: range_metres,
            ranges: Vec::new(),
            centres: Vec::new(),
            fields: Vec::new(),
            sources,
            blockers,
            connected: Vec::new(),
            passages: Vec::new(),
        })
    }

    /// Every source's own range, as the interval `(least, most)` of metres
    /// it is known to lie in (a point where it is stated exactly): its
    /// effect surely reaches the least and at most the most. The request's
    /// range becomes the largest. A service that measures with one range for
    /// every source must refuse such a request, never ignore the ranges.
    ///
    /// # Errors
    ///
    /// [`PlanAreaError::Unavailable`] for a range that is negative, not
    /// finite or reversed, for one of no source of the request, or for a
    /// source with none or two.
    pub fn with_ranges(
        mut self,
        ranges: Vec<(ObjectId, (f64, f64))>,
    ) -> Result<Self, PlanAreaError> {
        for (source, (least, most)) in &ranges {
            if !(least.is_finite() && most.is_finite() && 0.0 <= *least && least <= most) {
                return Err(PlanAreaError::Unavailable(message!(
                    "the range of {source}, {least} to {most} m, is no non-negative length",
                    source,
                    least,
                    most
                )));
            }
        }
        self.ranges = self.per_source("range", ranges)?;
        self.range = self
            .ranges
            .iter()
            .map(|(_, most)| *most)
            .fold(0.0, f64::max);
        Ok(self)
    }

    /// Every source's centre in plan, which a [`EffectReach::Disc`] effect
    /// lies about: in canonical metres, in the frame the subject's footprint
    /// is measured in.
    ///
    /// # Errors
    ///
    /// [`PlanAreaError::Unavailable`] for a reach that measures its own
    /// centres, a centre that is not finite, one of no source of the
    /// request, or a source with none or two.
    pub fn with_centres(
        mut self,
        centres: Vec<(ObjectId, [f64; 2])>,
    ) -> Result<Self, PlanAreaError> {
        if self.reach != EffectReach::Disc {
            return Err(PlanAreaError::Unavailable(message!(
                "a {reach} effect reaches from the source's footprint, not from a stated centre",
                reach = self.reach.as_str()
            )));
        }
        if let Some((source, _)) = centres
            .iter()
            .find(|(_, centre)| !centre.iter().all(|metres| metres.is_finite()))
        {
            return Err(PlanAreaError::Unavailable(message!(
                "the centre of {source} is not finite",
                source
            )));
        }
        self.centres = self.per_source("centre", centres)?;
        Ok(self)
    }

    /// Every source's field about its centre, for a [`EffectReach::Disc`] or
    /// [`EffectReach::Visible`] effect. A service that knows none must refuse
    /// such a request, never ignore the fields.
    ///
    /// # Errors
    ///
    /// [`PlanAreaError::Unavailable`] for a reach without a centre to look
    /// from, a field whose numbers are not finite, negative or reversed, one of
    /// no source of the request, or a source with none or two.
    pub fn with_fields(
        mut self,
        fields: Vec<(ObjectId, EffectField)>,
    ) -> Result<Self, PlanAreaError> {
        if !matches!(self.reach, EffectReach::Disc | EffectReach::Visible) {
            return Err(PlanAreaError::Unavailable(message!(
                "a {reach} effect has no field in front of its source",
                reach = self.reach.as_str()
            )));
        }
        let ordered =
            |(least, most): (f64, f64)| least.is_finite() && most.is_finite() && least <= most;
        if let Some((source, _)) = fields.iter().find(|(_, field)| {
            !(ordered(field.opening)
                && field.opening.0 >= 0.0
                && field.towards.is_none_or(ordered)
                && field.from.is_finite()
                && field.from >= 0.0)
        }) {
            return Err(PlanAreaError::Unavailable(message!(
                "the field of {source} is not one",
                source
            )));
        }
        self.fields = self.per_source("field", fields)?;
        Ok(self)
    }

    /// `stated`, one `what` per source, in the sources' order.
    fn per_source<T>(
        &self,
        what: &str,
        mut stated: Vec<(ObjectId, T)>,
    ) -> Result<Vec<T>, PlanAreaError> {
        stated.sort_by(|a, b| a.0.cmp(&b.0));
        let asked = self.sources.iter().map(Participant::object);
        if !stated.iter().map(|(source, _)| source).eq(asked) {
            return Err(PlanAreaError::Unavailable(message!(
                "a {what} must be stated for every source of the request, once each",
                what
            )));
        }
        Ok(stated.into_iter().map(|(_, value)| value).collect())
    }

    /// Continues travel and sight into the `connected` spaces through the
    /// `passages` (doors and openings) joining them to the subject: the free
    /// region becomes the union of the subject's, the connected spaces' and
    /// the passages' footprints, less the blockers. A service that cannot
    /// continue effects refuses such a request; it never ignores the
    /// connections.
    ///
    /// Both lists are sorted by object; an object listed twice keeps its
    /// certain listing.
    ///
    /// # Errors
    ///
    /// [`PlanAreaError::Unavailable`] for a grown or disc reach, which ignore
    /// walls and have nothing to continue through, or a connected space or passage
    /// that is also the subject, a source, a blocker, or both.
    pub fn with_connections(
        mut self,
        connected: Vec<Participant>,
        passages: Vec<Participant>,
    ) -> Result<Self, PlanAreaError> {
        if matches!(self.reach, EffectReach::Grown | EffectReach::Disc)
            && !(connected.is_empty() && passages.is_empty())
        {
            return Err(PlanAreaError::Unavailable(message!(
                "a {reach} effect ignores walls, so it continues through no connection",
                reach = self.reach.as_str()
            )));
        }
        let connected = merged(connected);
        let passages = merged(passages);
        let taken = |object: &ObjectId| {
            *object == self.subject
                || self
                    .sources
                    .iter()
                    .chain(&self.blockers)
                    .any(|participant| participant.object() == object)
        };
        if let Some(clash) = connected
            .iter()
            .chain(&passages)
            .find(|participant| taken(participant.object()))
        {
            return Err(PlanAreaError::Unavailable(message!(
                "{object} cannot be a connection and the subject, a source or a blocker",
                object = clash.object()
            )));
        }
        if let Some(both) = connected.iter().find(|space| {
            passages
                .iter()
                .any(|passage| passage.object() == space.object())
        }) {
            return Err(PlanAreaError::Unavailable(message!(
                "{object} is both a connected space and a passage",
                object = both.object()
            )));
        }
        self.connected = connected;
        self.passages = passages;
        Ok(self)
    }

    /// The object whose footprint is covered.
    #[must_use]
    pub fn subject(&self) -> &ObjectId {
        &self.subject
    }

    /// How every source's effect reaches.
    #[must_use]
    pub fn reach(&self) -> EffectReach {
        self.reach
    }

    /// How far, in metres: the range of every source, or the largest one
    /// may have where each has its own ([`Self::with_ranges`]).
    #[must_use]
    pub fn range_metres(&self) -> f64 {
        self.range
    }

    /// How far the effect of `source` reaches, as the interval of metres its
    /// range lies in: its own, or the request's where none is stated.
    #[must_use]
    pub fn range_of(&self, source: &ObjectId) -> (f64, f64) {
        self.place(source)
            .and_then(|index| self.ranges.get(index))
            .copied()
            .unwrap_or((self.range, self.range))
    }

    /// Whether every source has its own range ([`Self::with_ranges`]).
    #[must_use]
    pub fn has_ranges(&self) -> bool {
        !self.ranges.is_empty()
    }

    /// The centre stated for `source`, if one is ([`Self::with_centres`]).
    #[must_use]
    pub fn centre_of(&self, source: &ObjectId) -> Option<[f64; 2]> {
        self.place(source)
            .and_then(|index| self.centres.get(index))
            .copied()
    }

    /// Where `source` stands among the sources, which are sorted.
    /// The field of `source`, where the request states fields.
    #[must_use]
    pub fn field_of(&self, source: &ObjectId) -> Option<EffectField> {
        self.place(source)
            .and_then(|place| self.fields.get(place))
            .copied()
    }

    fn place(&self, source: &ObjectId) -> Option<usize> {
        self.sources
            .binary_search_by(|participant| participant.object().cmp(source))
            .ok()
    }

    /// The sources, sorted by object.
    #[must_use]
    pub fn sources(&self) -> &[Participant] {
        &self.sources
    }

    /// The blockers travel and sight avoid, sorted by object.
    #[must_use]
    pub fn blockers(&self) -> &[Participant] {
        &self.blockers
    }

    /// The spaces effects continue into, sorted by object; empty unless
    /// [`Self::with_connections`] added them.
    #[must_use]
    pub fn connected(&self) -> &[Participant] {
        &self.connected
    }

    /// The doors and openings joining the connected spaces to the subject,
    /// sorted by object.
    #[must_use]
    pub fn passages(&self) -> &[Participant] {
        &self.passages
    }
}

/// Sorted by object, one entry per object, certain where any listing is.
fn merged(mut list: Vec<Participant>) -> Vec<Participant> {
    list.sort_by(|a, b| a.object.cmp(&b.object).then(b.certain.cmp(&a.certain)));
    list.dedup_by(|later, kept| later.object == kept.object);
    list
}

/// Whether one source's effect area meets the subject's footprint.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EffectMeets {
    /// Its inner bound covers part of the footprint.
    Surely,
    /// Its outer bound reaches the footprint, its inner bound does not.
    Possibly,
    /// Its outer bound misses the footprint.
    No,
    /// It could not be measured, for the reason given.
    Unmeasured(String),
}

/// The answer to a [`CoverageRequest`].
#[derive(Clone, Debug, PartialEq)]
pub struct CoverageEvidence {
    subject: ObjectId,
    footprint: PlanArea,
    covered: PlanArea,
    effects: Vec<(ObjectId, EffectMeets)>,
    most_uncovered: Option<f64>,
}

impl CoverageEvidence {
    /// The subject's `footprint`, the `covered` part of it and, per source
    /// in request order, whether its effect meets the footprint.
    ///
    /// # Errors
    ///
    /// [`PlanAreaError::InvalidMeasurement`] for a covered area that may
    /// exceed the footprint.
    pub fn try_new(
        subject: ObjectId,
        footprint: PlanArea,
        covered: PlanArea,
        effects: Vec<(ObjectId, EffectMeets)>,
    ) -> Result<Self, PlanAreaError> {
        if covered.lower_square_metres() > footprint.upper_square_metres() {
            return Err(PlanAreaError::InvalidMeasurement);
        }
        Ok(Self {
            subject,
            footprint,
            covered,
            effects,
            most_uncovered: None,
        })
    }

    /// The most of the footprint, in square metres, that may lie outside
    /// every certain effect, for a footprint known only within bounds: its
    /// own bounds and those of the covered part come from one outline, so a
    /// footprint surely covered whole (0) has a share of 1 whatever it
    /// measures.
    ///
    /// # Errors
    ///
    /// [`PlanAreaError::InvalidMeasurement`] for a negative or non-finite
    /// area.
    pub fn with_most_uncovered(mut self, area: f64) -> Result<Self, PlanAreaError> {
        if !area.is_finite() || area < 0.0 {
            return Err(PlanAreaError::InvalidMeasurement);
        }
        self.most_uncovered = Some(area);
        Ok(self)
    }

    /// The least share of the footprint surely covered as far as what may
    /// lie uncovered tells ([`Self::with_most_uncovered`]): none where that
    /// is not stated or the footprint may have no area.
    #[must_use]
    pub fn least_share(&self) -> Option<f64> {
        let least = self.footprint.lower_square_metres();
        let uncovered = self.most_uncovered.filter(|_| least > 0.0)?;
        Some(if uncovered == 0.0 {
            1.0
        } else {
            (1.0 - (uncovered / least).next_up()).next_down().max(0.0)
        })
    }

    /// The object whose footprint was covered.
    #[must_use]
    pub fn subject(&self) -> &ObjectId {
        &self.subject
    }

    /// The subject's footprint area.
    #[must_use]
    pub fn footprint(&self) -> &PlanArea {
        &self.footprint
    }

    /// The covered part of the footprint.
    #[must_use]
    pub fn covered(&self) -> &PlanArea {
        &self.covered
    }

    /// Per source, whether its effect meets the footprint.
    #[must_use]
    pub fn effects(&self) -> &[(ObjectId, EffectMeets)] {
        &self.effects
    }

    /// Reviewable provenance of the footprint and the covered area.
    #[must_use]
    pub fn evidence(&self) -> [&Evidence; 2] {
        [self.footprint.evidence(), self.covered.evidence()]
    }
}

/// Checks an answer against its request: the same subject, one entry per
/// requested source in order, and a covered area no larger than the
/// footprint could be.
pub(crate) fn check_answer(
    request: &CoverageRequest,
    answer: &CoverageEvidence,
) -> Result<(), PlanAreaError> {
    if answer.subject() != request.subject() {
        return Err(PlanAreaError::Unavailable(message!(
            "coverage of {subject} was returned for {subject_2}",
            subject = answer.subject(),
            subject_2 = request.subject()
        )));
    }
    let answered = answer.effects().iter().map(|(object, _)| object);
    let asked = request.sources().iter().map(Participant::object);
    if !answered.eq(asked) {
        return Err(PlanAreaError::Unavailable(
            "the coverage answer does not list the requested sources".into(),
        ));
    }
    Ok(())
}

crate::renamed::named! {
    struct CoverageEvidence { subject, footprint, covered, effects, most_uncovered }
    enum EffectMeets { Surely, Possibly, No, Unmeasured(value) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axioval_ir::SourceId;

    fn id(local: &str) -> ObjectId {
        ObjectId::new(SourceId::new("cad", "m").unwrap(), local).unwrap()
    }

    fn area(value: f64) -> PlanArea {
        PlanArea::try_new(
            value,
            value,
            Evidence::exact(SourceId::new("cad", "m").unwrap(), "area"),
        )
        .unwrap()
    }

    #[test]
    fn a_request_merges_listings_and_refuses_overlaps_and_bad_ranges() {
        let source = |local, certain| Participant::new(id(local), certain);
        let request = CoverageRequest::try_new(
            id("s"),
            EffectReach::Grown,
            1.0,
            vec![source("b", false), source("a", false), source("b", true)],
            vec![],
        )
        .unwrap();
        assert_eq!(request.sources(), [source("a", false), source("b", true)]);
        for range in [-1.0, f64::NAN] {
            assert!(
                CoverageRequest::try_new(id("s"), EffectReach::Grown, range, vec![], vec![])
                    .is_err()
            );
        }
        assert!(
            CoverageRequest::try_new(
                id("s"),
                EffectReach::Travel,
                1.0,
                vec![source("s", true)],
                vec![]
            )
            .is_err()
        );
        assert!(
            CoverageRequest::try_new(
                id("s"),
                EffectReach::Travel,
                1.0,
                vec![source("a", true)],
                vec![source("a", false)]
            )
            .is_err()
        );
    }

    #[test]
    #[allow(clippy::float_cmp)]
    fn ranges_and_centres_are_stated_once_for_every_source() {
        let request = |reach| {
            let sources = ["b", "a"].map(|local| Participant::new(id(local), true));
            CoverageRequest::try_new(id("s"), reach, 3.0, sources.to_vec(), vec![]).unwrap()
        };
        let plain = request(EffectReach::Grown);
        assert!(!plain.has_ranges());
        assert_eq!(plain.range_of(&id("a")), (3.0, 3.0));
        let own = plain
            .clone()
            .with_ranges(vec![(id("b"), (1.0, 1.5)), (id("a"), (0.5, 0.5))])
            .unwrap();
        assert!(own.has_ranges());
        assert_eq!(own.range_of(&id("a")), (0.5, 0.5));
        assert_eq!(own.range_of(&id("b")), (1.0, 1.5));
        assert_eq!(own.range_metres(), 1.5);
        for ranges in [
            vec![(id("a"), (1.0, 1.0))],
            vec![(id("a"), (1.0, 1.0)), (id("a"), (1.0, 1.0))],
            vec![(id("a"), (1.0, 1.0)), (id("c"), (1.0, 1.0))],
            vec![(id("a"), (1.0, 1.0)), (id("b"), (2.0, 1.0))],
            vec![(id("a"), (1.0, 1.0)), (id("b"), (-1.0, 1.0))],
            vec![(id("a"), (1.0, 1.0)), (id("b"), (1.0, f64::NAN))],
        ] {
            assert!(plain.clone().with_ranges(ranges).is_err());
        }
        let centres = || vec![(id("b"), [1.0, 2.0]), (id("a"), [3.0, 4.0])];
        let discs = request(EffectReach::Disc).with_centres(centres()).unwrap();
        assert_eq!(discs.centre_of(&id("a")), Some([3.0, 4.0]));
        assert_eq!(discs.centre_of(&id("c")), None);
        assert!(plain.with_centres(centres()).is_err());
        assert!(
            request(EffectReach::Disc)
                .with_centres(vec![(id("a"), [0.0; 2]), (id("b"), [0.0, f64::NAN])])
                .is_err()
        );
        assert!(
            discs
                .with_connections(vec![Participant::new(id("n"), true)], vec![])
                .is_err()
        );
    }

    #[test]
    fn connections_are_merged_and_refused_where_they_overlap() {
        let one = |local, certain| Participant::new(id(local), certain);
        let request = || {
            CoverageRequest::try_new(
                id("s"),
                EffectReach::Travel,
                5.0,
                vec![one("a", true)],
                vec![one("w", true)],
            )
            .unwrap()
        };
        let joined = request()
            .with_connections(vec![one("n", false), one("n", true)], vec![one("d", false)])
            .unwrap();
        assert_eq!(joined.connected(), [one("n", true)]);
        assert_eq!(joined.passages(), [one("d", false)]);
        assert!(request().connected().is_empty() && request().passages().is_empty());
        for (connected, passages) in [
            (vec![one("s", true)], vec![]),
            (vec![one("a", true)], vec![]),
            (vec![], vec![one("w", false)]),
            (vec![one("n", true)], vec![one("n", true)]),
        ] {
            assert!(request().with_connections(connected, passages).is_err());
        }
        let grown =
            CoverageRequest::try_new(id("s"), EffectReach::Grown, 1.0, vec![], vec![]).unwrap();
        assert!(
            grown
                .clone()
                .with_connections(vec![one("n", true)], vec![])
                .is_err()
        );
        assert!(grown.with_connections(vec![], vec![]).is_ok());
    }

    #[test]
    fn an_answer_must_fit_its_request() {
        let request = CoverageRequest::try_new(
            id("s"),
            EffectReach::Grown,
            1.0,
            vec![Participant::new(id("a"), true)],
            vec![],
        )
        .unwrap();
        assert!(CoverageEvidence::try_new(id("s"), area(1.0), area(2.0), vec![]).is_err());
        let wrong = CoverageEvidence::try_new(id("s"), area(1.0), area(0.5), vec![]).unwrap();
        assert!(check_answer(&request, &wrong).is_err());
        let right = CoverageEvidence::try_new(
            id("s"),
            area(1.0),
            area(0.5),
            vec![(id("a"), EffectMeets::Surely)],
        )
        .unwrap();
        assert!(check_answer(&request, &right).is_ok());
    }
}
