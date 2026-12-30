//! Source-neutral fall-protection evidence.
//!
//! ADR 0004: a service returns what was *measured*; a capability decides what
//! it means. Here the measurement is the set of exposed horizontal edges in a
//! model, together with the candidate barriers, landings and climbable objects
//! near each one -- and how near.
//!
//! The search radii travel with the request. Broad-phase distances and
//! sampling density decide *which* candidates are worth measuring, so they are
//! measurement inputs; the heights, gaps and widths that decide whether an
//! edge is adequately guarded stay with the capability. Without this
//! separation an adapter has to read the rule declaration to size its search,
//! which is how policy leaked behind the seam in the first place.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use axioval_ir::wording::{Listed as _, because_of};
use axioval_ir::{Evidence, ObjectId};

use crate::barrier::{BarrierError, BarrierEvidence, BarrierRequest};
use crate::services::reviewable_exact_evidence;

/// Why fall-protection geometry could not be measured.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum GuardError {
    /// A reported quantity is non-finite, or an interval is malformed.
    #[error("guard quantities must be finite and intervals ordered within [0, 1]")]
    InvalidQuantity,
    /// The evidence backing the measurement was not exact and reviewable.
    #[error("guard evidence must be exact and reviewable")]
    InexactEvidence,
    /// The adapter cannot measure fall protection for this model.
    #[error("guard measurement is unavailable")]
    Unavailable,
    /// Bodies that may stand at any edge lie nowhere known.
    #[error("{}", message!("any edge may be guarded or not: {bodies}", bodies = _0))]
    Unplaced(Box<UnmeasuredBodies>),
    /// Nothing bounds how far bodies lie from the meshes they are known by.
    #[error("{}", message!("what stands at an edge is not known well enough: {bodies}", bodies = _0))]
    Unbounded(Box<UnmeasuredBodies>),
    /// The requested search radii are not usable.
    #[error("guard search radii must be finite and positive")]
    InvalidSearch,
}

/// How many bodies the message of [`UnmeasuredBodies`] names.
const NAMED_BODIES: usize = 3;

/// Bodies that keep a measurement from being made, each with why it is not
/// known, in identity order, once each.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnmeasuredBodies {
    bodies: Vec<(ObjectId, String)>,
}

impl UnmeasuredBodies {
    /// Orders the bodies by identity and keeps the first reason given for a
    /// repeated one; `None` when there is none.
    #[must_use]
    pub fn new(mut bodies: Vec<(ObjectId, String)>) -> Option<Self> {
        bodies.sort_by(|a, b| a.0.cmp(&b.0));
        bodies.dedup_by(|later, first| later.0 == first.0);
        (!bodies.is_empty()).then_some(Self { bodies })
    }
    /// The bodies, each with why it is not known.
    #[must_use]
    pub fn bodies(&self) -> &[(ObjectId, String)] {
        &self.bodies
    }
}

impl std::fmt::Display for UnmeasuredBodies {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let named: Vec<String> = self
            .bodies
            .iter()
            .take(NAMED_BODIES)
            .map(|(object, reason)| message!("{object} ({reason})", object, reason))
            .collect();
        let more = match self.bodies.len() - named.len() {
            0 => String::new(),
            more => message!(", +{more} more", more),
        };
        let text = message!(
            "{count} body or bodies cannot be measured: {named}{more}",
            count = self.bodies.len(),
            named = named.listed(", "),
            more
        );
        if self.bodies.len() == named.len() {
            return f.write_str(&text);
        }
        // Those it only counts may be unmeasured for another reason.
        let objects = self.bodies.iter().map(|(object, _)| object);
        f.write_str(&because_of(text, objects))
    }
}

/// How far to look for candidates, how finely to sample an edge, which
/// walking surfaces to measure, and which objects may play each role.
///
/// Measurement inputs, not thresholds: these bound the search, they do not
/// judge what is found. The surfaces come from the rule's selection, so which
/// edges are checked for fall protection is stated in the ruleset rather than
/// guessed by a host.
///
/// The candidate sets work the same way. A mesh does not say whether a body
/// is a railing or a cupboard, so without them any nearby body counts as a
/// barrier, landing or climbing aid. A set that is present restricts that role
/// to its members; an absent set leaves the role open to every body.
#[derive(Clone, Debug, PartialEq)]
pub struct GuardSearch {
    candidate_radius_metres: f64,
    sample_spacing_metres: f64,
    reaches: Vec<f64>,
    barrier_opening_metres: Option<f64>,
    corner_radians: Option<f64>,
    surfaces: Vec<ObjectId>,
    barriers: Option<Vec<ObjectId>>,
    landings: Option<Vec<ObjectId>>,
    climbables: Option<Vec<ObjectId>>,
}

/// Sorts and deduplicates a candidate set so requests compare canonically.
fn canonical(mut objects: Vec<ObjectId>) -> Vec<ObjectId> {
    objects.sort();
    objects.dedup();
    objects
}

/// Whether `object` may play a role restricted to `set`.
fn admits(set: Option<&[ObjectId]>, object: &ObjectId) -> bool {
    set.is_none_or(|set| set.binary_search(object).is_ok())
}

impl GuardSearch {
    pub fn try_new(
        candidate_radius_metres: f64,
        sample_spacing_metres: f64,
    ) -> Result<Self, GuardError> {
        let positive = |v: f64| v.is_finite() && v > 0.0;
        if !positive(candidate_radius_metres) || !positive(sample_spacing_metres) {
            return Err(GuardError::InvalidSearch);
        }
        Ok(Self {
            candidate_radius_metres,
            sample_spacing_metres,
            reaches: Vec::new(),
            barrier_opening_metres: None,
            corner_radians: None,
            surfaces: Vec::new(),
            barriers: None,
            landings: None,
            climbables: None,
        })
    }
    /// The gaps from an edge that matter to the caller, within the search
    /// radius: a body is reported along the stretches it reaches within each
    /// of them, so a stretch it reaches only within a wider one is not taken
    /// for the nearer. Those that are negative or not within the
    /// radius are left out.
    #[must_use]
    pub fn with_reaches(mut self, mut reaches: Vec<f64>) -> Self {
        reaches.retain(|reach| *reach >= 0.0 && *reach < self.candidate_radius_metres);
        reaches.sort_by(f64::total_cmp);
        reaches.dedup();
        self.reaches = reaches;
        self
    }
    /// The widest opening, upwards from the walking level, that does not end
    /// a barrier: what stands above a wider one, such as the wall of the
    /// storey above or a lintel, is none. Barriers standing on one another
    /// close openings together. Without it a barrier is as high as its top.
    /// Anything but a finite length of at least zero is no opening stated.
    #[must_use]
    pub fn with_barrier_opening(mut self, opening_metres: f64) -> Self {
        self.barrier_opening_metres =
            Some(opening_metres).filter(|opening| opening.is_finite() && *opening >= 0.0);
        self
    }
    /// The widest opening below or within a barrier, where one is stated.
    pub fn barrier_opening_metres(&self) -> Option<f64> {
        self.barrier_opening_metres
    }
    /// Ends every edge where the outline turns by more than this angle at one
    /// point, so each runs from a corner, or from where something else begins
    /// to stand, to the next, wherever the outline happens to start (#621).
    /// Without it an edge runs on around corners. Anything but a finite angle
    /// of at least zero is no corner stated.
    #[must_use]
    pub fn with_corner(mut self, radians: f64) -> Self {
        self.corner_radians = Some(radians).filter(|angle| angle.is_finite() && *angle >= 0.0);
        self
    }
    /// The angle above which a corner ends an edge, where one is stated.
    pub fn corner_radians(&self) -> Option<f64> {
        self.corner_radians
    }
    /// The gaps to report within, ascending, the search radius last.
    pub fn reaches(&self) -> impl Iterator<Item = f64> + '_ {
        self.reaches
            .iter()
            .copied()
            .chain([self.candidate_radius_metres])
    }
    /// Asks for these walking surfaces to be measured, in canonical order.
    #[must_use]
    pub fn with_surfaces(mut self, surfaces: Vec<ObjectId>) -> Self {
        self.surfaces = canonical(surfaces);
        self
    }
    /// Restricts barriers to these objects. An empty set admits none.
    #[must_use]
    pub fn with_barrier_candidates(mut self, barriers: Vec<ObjectId>) -> Self {
        self.barriers = Some(canonical(barriers));
        self
    }
    /// Restricts landings to these objects. An empty set admits none.
    #[must_use]
    pub fn with_landing_candidates(mut self, landings: Vec<ObjectId>) -> Self {
        self.landings = Some(canonical(landings));
        self
    }
    /// Restricts climbing aids to these objects. An empty set admits none.
    #[must_use]
    pub fn with_climbable_candidates(mut self, climbables: Vec<ObjectId>) -> Self {
        self.climbables = Some(canonical(climbables));
        self
    }
    /// Walking surfaces the caller asks to be measured.
    pub fn surfaces(&self) -> &[ObjectId] {
        &self.surfaces
    }
    /// Objects allowed to count as barriers, or `None` when any body may.
    pub fn barrier_candidates(&self) -> Option<&[ObjectId]> {
        self.barriers.as_deref()
    }
    /// Objects allowed to count as landings, or `None` when any body may.
    pub fn landing_candidates(&self) -> Option<&[ObjectId]> {
        self.landings.as_deref()
    }
    /// Objects allowed to count as climbing aids, or `None` when any body may.
    pub fn climbable_candidates(&self) -> Option<&[ObjectId]> {
        self.climbables.as_deref()
    }
    /// Whether `object` may be reported as a barrier.
    pub fn admits_barrier(&self, object: &ObjectId) -> bool {
        admits(self.barrier_candidates(), object)
    }
    /// Whether `object` may be reported as a landing.
    pub fn admits_landing(&self, object: &ObjectId) -> bool {
        admits(self.landing_candidates(), object)
    }
    /// Whether `object` may be reported as a climbing aid.
    pub fn admits_climbable(&self, object: &ObjectId) -> bool {
        admits(self.climbable_candidates(), object)
    }
    pub fn candidate_radius_metres(&self) -> f64 {
        self.candidate_radius_metres
    }
    pub fn sample_spacing_metres(&self) -> f64 {
        self.sample_spacing_metres
    }
}

/// An element near an exposed edge, with the geometry a policy needs.
#[derive(Clone, Debug, PartialEq)]
pub struct GuardCandidate {
    /// Shared: a body stands at a thousand edges.
    element: Arc<ObjectId>,
    horizontal_gap_metres: f64,
    /// Height of the candidate's top above the walking surface. Negative when
    /// the candidate lies below it, which is how a landing is distinguished
    /// from a barrier.
    top_offset_metres: f64,
    /// Portion of the edge this candidate covers, normalised to `[0, 1]`.
    edge_interval: [f64; 2],
    landing_width_metres: f64,
    /// Top of a curb beneath the candidate, when one exists.
    curb_top_offset_metres: Option<f64>,
}

impl GuardCandidate {
    pub fn try_new(
        element: impl Into<Arc<ObjectId>>,
        horizontal_gap_metres: f64,
        top_offset_metres: f64,
        edge_interval: [f64; 2],
        landing_width_metres: f64,
        curb_top_offset_metres: Option<f64>,
    ) -> Result<Self, GuardError> {
        let finite = |v: f64| v.is_finite();
        if !finite(horizontal_gap_metres)
            || !finite(top_offset_metres)
            || !finite(landing_width_metres)
            || horizontal_gap_metres < 0.0
            || landing_width_metres < 0.0
            || curb_top_offset_metres.is_some_and(|v| !v.is_finite())
        {
            return Err(GuardError::InvalidQuantity);
        }
        // A coverage interval outside [0, 1] or running backwards cannot be
        // unioned with its neighbours, and would silently distort coverage.
        let [start, end] = edge_interval;
        if !finite(start) || !finite(end) || start < 0.0 || end > 1.0 || start > end {
            return Err(GuardError::InvalidQuantity);
        }
        Ok(Self {
            element: element.into(),
            horizontal_gap_metres,
            top_offset_metres,
            edge_interval,
            landing_width_metres,
            curb_top_offset_metres,
        })
    }

    pub fn element(&self) -> &ObjectId {
        &self.element
    }
    pub fn horizontal_gap_metres(&self) -> f64 {
        self.horizontal_gap_metres
    }
    pub fn top_offset_metres(&self) -> f64 {
        self.top_offset_metres
    }
    pub fn edge_interval(&self) -> [f64; 2] {
        self.edge_interval
    }
    pub fn landing_width_metres(&self) -> f64 {
        self.landing_width_metres
    }
    pub fn curb_top_offset_metres(&self) -> Option<f64> {
        self.curb_top_offset_metres
    }
}

/// An object next to a barrier that could be climbed to defeat it.
#[derive(Clone, Debug, PartialEq)]
pub struct ClimbableCandidate {
    element: Arc<ObjectId>,
    barrier: Arc<ObjectId>,
    distance_to_barrier_metres: f64,
    top_offset_metres: f64,
    minimum_side_length_metres: f64,
}

impl ClimbableCandidate {
    pub fn try_new(
        element: impl Into<Arc<ObjectId>>,
        barrier: impl Into<Arc<ObjectId>>,
        distance_to_barrier_metres: f64,
        top_offset_metres: f64,
        minimum_side_length_metres: f64,
    ) -> Result<Self, GuardError> {
        if !distance_to_barrier_metres.is_finite()
            || !top_offset_metres.is_finite()
            || !minimum_side_length_metres.is_finite()
            || distance_to_barrier_metres < 0.0
            || minimum_side_length_metres < 0.0
        {
            return Err(GuardError::InvalidQuantity);
        }
        Ok(Self {
            element: element.into(),
            barrier: barrier.into(),
            distance_to_barrier_metres,
            top_offset_metres,
            minimum_side_length_metres,
        })
    }
    pub fn element(&self) -> &ObjectId {
        &self.element
    }
    pub fn barrier(&self) -> &ObjectId {
        &self.barrier
    }
    pub fn distance_to_barrier_metres(&self) -> f64 {
        self.distance_to_barrier_metres
    }
    pub fn top_offset_metres(&self) -> f64 {
        self.top_offset_metres
    }
    pub fn minimum_side_length_metres(&self) -> f64 {
        self.minimum_side_length_metres
    }
}

/// What can be climbed at an edge: for each barrier there, those of the
/// objects beside it that are lower than the barrier is at this edge.
///
/// The objects beside a barrier are the same wherever it stands, so every
/// edge it reaches shares one list of them (#691): a building's slabs have
/// thousands of edges, and a wall hundreds of bodies beside it.
#[derive(Clone, Default)]
pub struct Climbables {
    parts: Vec<Beside>,
}

/// The objects of one list whose top lies from `from` up to below `below`.
#[derive(Clone)]
struct Beside {
    all: Arc<[ClimbableCandidate]>,
    from: f64,
    below: f64,
}

impl Beside {
    fn iter(&self) -> impl Iterator<Item = &ClimbableCandidate> {
        self.all.iter().filter(|aid| self.holds(aid))
    }
    fn holds(&self, aid: &ClimbableCandidate) -> bool {
        aid.top_offset_metres >= self.from && aid.top_offset_metres < self.below
    }
}

impl Climbables {
    /// Adds those of `all` whose top lies below `height`, except the ones an
    /// earlier call with the same list added.
    pub fn add_below(&mut self, all: &Arc<[ClimbableCandidate]>, height: f64) {
        let from = self
            .parts
            .iter()
            .filter(|part| Arc::ptr_eq(&part.all, all))
            .map(|part| part.below)
            .fold(f64::NEG_INFINITY, f64::max);
        let part = Beside {
            all: Arc::clone(all),
            from,
            below: height,
        };
        if part.iter().next().is_some() {
            self.parts.push(part);
        }
    }
    /// Every one of them.
    pub fn iter(&self) -> impl Iterator<Item = &ClimbableCandidate> {
        self.parts.iter().flat_map(Beside::iter)
    }
    /// Whether there is none.
    pub fn is_empty(&self) -> bool {
        self.iter().next().is_none()
    }
    /// Hands `each` those `admits` admits, in their order. Handed the same
    /// `sifted` for several edges, it tests a list they share once: the test
    /// has to be the same for all.
    pub fn sift(
        &self,
        sifted: &mut Sifted,
        admits: impl Fn(&ClimbableCandidate) -> bool,
        mut each: impl FnMut(&ClimbableCandidate),
    ) {
        for part in &self.parts {
            let (_, admitted) = sifted
                .0
                .entry(Arc::as_ptr(&part.all).cast::<ClimbableCandidate>())
                .or_insert_with(|| {
                    (
                        Arc::clone(&part.all),
                        part.all.iter().map(&admits).collect(),
                    )
                });
            for (aid, admitted) in part.all.iter().zip(admitted.iter()) {
                if *admitted && part.holds(aid) {
                    each(aid);
                }
            }
        }
    }
    /// Keeps those `admits` admits, looking at a shared list once for all the
    /// edges `seen` is handed along.
    fn retain(&mut self, admits: &impl Fn(&ClimbableCandidate) -> bool, seen: &mut Seen) {
        self.parts.retain_mut(|part| {
            let (_, kept) = seen
                .entry(Arc::as_ptr(&part.all).cast::<ClimbableCandidate>())
                .or_insert_with(|| {
                    let kept = if part.all.iter().all(admits) {
                        Arc::clone(&part.all)
                    } else {
                        part.all.iter().filter(|aid| admits(aid)).cloned().collect()
                    };
                    (Arc::clone(&part.all), kept)
                });
            part.all = Arc::clone(kept);
            part.iter().next().is_some()
        });
    }
}

/// The lists [`Climbables::sift`] looked at with one test, by where they are,
/// each held so that no other can take its place, with whether it admits each
/// of the objects: a copy of those would be as large as the lists.
#[derive(Default)]
pub struct Sifted(
    #[allow(clippy::type_complexity)]
    HashMap<*const ClimbableCandidate, (Arc<[ClimbableCandidate]>, Box<[bool]>)>,
);

/// The lists already looked at, by where they are, each held so that no other
/// can take its place, with what was kept of it.
type Seen =
    HashMap<*const ClimbableCandidate, (Arc<[ClimbableCandidate]>, Arc<[ClimbableCandidate]>)>;

impl From<Vec<ClimbableCandidate>> for Climbables {
    fn from(all: Vec<ClimbableCandidate>) -> Self {
        let mut found = Self::default();
        found.add_below(&all.into(), f64::INFINITY);
        found
    }
}

impl std::fmt::Debug for Climbables {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_list().entries(self.iter()).finish()
    }
}

impl PartialEq for Climbables {
    fn eq(&self, other: &Self) -> bool {
        self.iter().eq(other.iter())
    }
}

/// Where an edge lies, the walking surface on its left, in the frame its
/// surface is measured in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GuardPlace {
    ends: [[f64; 2]; 2],
    within_metres: f64,
    level: (f64, f64),
    length: (f64, f64),
}

impl GuardPlace {
    /// An edge from the first of `ends` to the second in plan, each known
    /// within `within_metres`, at `level` and as long as `length`, both the
    /// least and the most they may be.
    pub fn try_new(
        ends: [[f64; 2]; 2],
        within_metres: f64,
        level: (f64, f64),
        length: (f64, f64),
    ) -> Result<Self, GuardError> {
        let ordered =
            |(least, most): (f64, f64)| least.is_finite() && most.is_finite() && least <= most;
        if !ends.iter().flatten().all(|at| at.is_finite())
            || !within_metres.is_finite()
            || within_metres < 0.0
            || !ordered(level)
            || !ordered(length)
            || length.0 < 0.0
        {
            return Err(GuardError::InvalidQuantity);
        }
        Ok(Self {
            ends,
            within_metres,
            level,
            length,
        })
    }
    /// Its start and end in plan.
    pub fn ends(&self) -> [[f64; 2]; 2] {
        self.ends
    }
    /// How far the true ends may lie from those stated.
    pub fn within_metres(&self) -> f64 {
        self.within_metres
    }
    /// The least and greatest height of the walking level.
    pub fn level(&self) -> (f64, f64) {
        self.level
    }
    /// The least and greatest length along the outline.
    pub fn length(&self) -> (f64, f64) {
        self.length
    }
}

/// One side of a stair flight or of a ramp's run: the line its walking
/// surface is stepped off across, rising with it.
#[derive(Clone, Debug, PartialEq)]
pub struct GuardSide {
    surface: ObjectId,
    points: Vec<[f64; 3]>,
    within_metres: f64,
}

impl GuardSide {
    /// The side of `surface` through `points`, straight from each to the next
    /// and rising with the pitch line, each known within `within_metres` in
    /// plan and in height. It takes two points at least, no two in a row
    /// above one another.
    pub fn try_new(
        surface: ObjectId,
        points: Vec<[f64; 3]>,
        within_metres: f64,
    ) -> Result<Self, GuardError> {
        #[allow(clippy::float_cmp)]
        let apart = points.windows(2).all(|pair| pair[0][..2] != pair[1][..2]);
        if points.len() < 2
            || !apart
            || !points.iter().flatten().all(|at| at.is_finite())
            || !within_metres.is_finite()
            || within_metres < 0.0
        {
            return Err(GuardError::InvalidQuantity);
        }
        Ok(Self {
            surface,
            points,
            within_metres,
        })
    }
    /// The flight or ramp.
    pub fn surface(&self) -> &ObjectId {
        &self.surface
    }
    /// The points of the line.
    pub fn points(&self) -> &[[f64; 3]] {
        &self.points
    }
    /// How far the true points may lie from those stated.
    pub fn within_metres(&self) -> f64 {
        self.within_metres
    }
}

/// One exposed edge of a walking surface, or a stretch of one, and what
/// sits near it.
///
/// A surface has as many as its service measures: a stretch without a
/// barrier is best an edge of its own, since a candidate covers one interval
/// of its edge at one height.
#[derive(Clone, Debug, PartialEq)]
pub struct GuardEdge {
    surface: ObjectId,
    barriers: Vec<GuardCandidate>,
    landings: Vec<GuardCandidate>,
    climbables: Climbables,
    possible: Option<Box<GuardPossible>>,
    place: Option<GuardPlace>,
}

/// What may stand at an edge beyond what surely does: each candidate as
/// favourable to its role as it may be, those that surely stand there among
/// them, for bodies known only within a deviation or a box.
#[derive(Clone, Debug, PartialEq)]
pub struct GuardPossible {
    barriers: Vec<GuardCandidate>,
    landings: Vec<GuardCandidate>,
    climbables: Climbables,
    because: Vec<ObjectId>,
}

impl GuardPossible {
    /// `because` names the bodies, or the surface, not known exactly.
    pub fn new(
        barriers: Vec<GuardCandidate>,
        landings: Vec<GuardCandidate>,
        climbables: impl Into<Climbables>,
        because: Vec<ObjectId>,
    ) -> Self {
        Self {
            barriers,
            landings,
            climbables: climbables.into(),
            because: canonical(because),
        }
    }
    /// The bodies not known exactly, sorted.
    pub fn because(&self) -> &[ObjectId] {
        &self.because
    }
}

impl GuardEdge {
    pub fn new(
        surface: ObjectId,
        barriers: Vec<GuardCandidate>,
        landings: Vec<GuardCandidate>,
        climbables: impl Into<Climbables>,
    ) -> Self {
        Self {
            surface,
            barriers,
            landings,
            climbables: climbables.into(),
            possible: None,
            place: None,
        }
    }
    /// States where the edge lies.
    #[must_use]
    pub fn with_place(mut self, place: GuardPlace) -> Self {
        self.place = Some(place);
        self
    }
    /// Where the edge lies, where the service states it.
    pub fn place(&self) -> Option<&GuardPlace> {
        self.place.as_ref()
    }
    /// States what may stand at the edge beyond what surely does.
    #[must_use]
    pub fn with_possible(mut self, possible: GuardPossible) -> Self {
        self.possible = Some(Box::new(possible));
        self
    }
    /// Which bodies leave it open what stands at the edge; none where all of
    /// it is known.
    pub fn because(&self) -> &[ObjectId] {
        self.possible.as_deref().map_or(&[], GuardPossible::because)
    }
    /// The edge with everything that may stand at it, where that is not what
    /// surely does.
    #[must_use]
    pub fn at_most(&self) -> Option<Self> {
        let possible = self.possible.as_deref()?;
        Some(Self::new(
            self.surface.clone(),
            possible.barriers.clone(),
            possible.landings.clone(),
            possible.climbables.clone(),
        ))
    }
    /// What surely stands at the edge, and what may.
    fn sides(&self) -> impl Iterator<Item = (&[GuardCandidate], &[GuardCandidate], &Climbables)> {
        let may = self.possible.as_deref();
        std::iter::once((&*self.barriers, &*self.landings, &self.climbables))
            .chain(may.map(|may| (&*may.barriers, &*may.landings, &may.climbables)))
    }
    /// Keeps only the barriers, landings and climbable objects each test
    /// admits, among what surely stands at the edge and what may.
    fn retain(
        &mut self,
        barrier: &impl Fn(&GuardCandidate) -> bool,
        landing: &impl Fn(&GuardCandidate) -> bool,
        climbable: &impl Fn(&ClimbableCandidate) -> bool,
        seen: &mut Seen,
    ) {
        fn keep<T>(all: &mut Vec<T>, admits: impl Fn(&T) -> bool) {
            let before = all.len();
            all.retain(admits);
            if all.len() < before {
                all.shrink_to_fit();
            }
        }
        keep(&mut self.barriers, barrier);
        keep(&mut self.landings, landing);
        self.climbables.retain(climbable, seen);
        if let Some(possible) = &mut self.possible {
            keep(&mut possible.barriers, barrier);
            keep(&mut possible.landings, landing);
            possible.climbables.retain(climbable, seen);
        }
    }
    pub fn surface(&self) -> &ObjectId {
        &self.surface
    }
    pub fn barriers(&self) -> &[GuardCandidate] {
        &self.barriers
    }
    pub fn landings(&self) -> &[GuardCandidate] {
        &self.landings
    }
    pub fn climbables(&self) -> &Climbables {
        &self.climbables
    }

    /// Fraction of this edge covered by candidates whose gap is within
    /// `maximum_gap_metres`, unioning overlapping intervals.
    ///
    /// Union rather than sum: two barriers covering the same half of an edge
    /// guard half of it, not all of it. Summing would let overlapping rails
    /// hide an unguarded run.
    pub fn covered_fraction<'a>(
        candidates: impl IntoIterator<Item = &'a GuardCandidate>,
        maximum_gap_metres: f64,
    ) -> f64 {
        let mut intervals: Vec<[f64; 2]> = candidates
            .into_iter()
            .filter(|candidate| candidate.horizontal_gap_metres() <= maximum_gap_metres)
            .map(GuardCandidate::edge_interval)
            .collect();
        intervals.sort_by(|a, b| a[0].total_cmp(&b[0]));
        let mut covered = 0.0;
        let mut cursor = f64::NEG_INFINITY;
        for [start, end] in intervals {
            let from = start.max(cursor);
            if end > from {
                covered += end - from;
                cursor = end;
            }
        }
        covered
    }
}

/// Measured fall-protection geometry for a model.
#[derive(Clone, Debug, PartialEq)]
pub struct GuardEvidence {
    /// Shared with whoever keeps the answer for the next run: a building's
    /// slabs have thousands of edges, each with what stands at it.
    edges: Arc<[GuardEdge]>,
    evaluated_surfaces: usize,
    evidence: Evidence,
    refused: Vec<GuardRefusal>,
}

/// A surface whose edges could not be measured, beside others that were.
#[derive(Clone, Debug, PartialEq)]
pub struct GuardRefusal {
    surface: ObjectId,
    why: String,
}

impl GuardRefusal {
    pub fn new(surface: ObjectId, why: impl Into<String>) -> Self {
        Self {
            surface,
            why: why.into(),
        }
    }
    pub fn surface(&self) -> &ObjectId {
        &self.surface
    }
    /// Why, in plain words.
    pub fn why(&self) -> &str {
        &self.why
    }
}

impl GuardEvidence {
    pub fn try_new(
        edges: Vec<GuardEdge>,
        evaluated_surfaces: usize,
        evidence: Evidence,
    ) -> Result<Self, GuardError> {
        if !reviewable_exact_evidence(&evidence) {
            return Err(GuardError::InexactEvidence);
        }
        Ok(Self {
            edges: edges.into(),
            evaluated_surfaces,
            evidence,
            refused: Vec::new(),
        })
    }
    /// States surfaces whose edges could not be measured.
    #[must_use]
    pub fn with_refused(mut self, refused: Vec<GuardRefusal>) -> Self {
        self.refused = refused;
        self
    }
    /// Why `surface`'s edges could not be measured, where they could not.
    pub fn refusal(&self, surface: &ObjectId) -> Option<&str> {
        self.refused
            .iter()
            .find(|refusal| refusal.surface == *surface)
            .map(GuardRefusal::why)
    }
    pub fn edges(&self) -> &[GuardEdge] {
        &self.edges
    }
    /// Keeps only the barriers, landings and climbable objects each test
    /// admits at every edge, among what surely stands there and what may. A
    /// landing is tested with the surface its edge is of.
    pub fn retain(
        &mut self,
        barrier: impl Fn(&GuardCandidate) -> bool,
        landing: impl Fn(&ObjectId, &GuardCandidate) -> bool,
        climbable: impl Fn(&ClimbableCandidate) -> bool,
    ) {
        // A service that asked for whom it may name has nobody else: then
        // nothing changes, and nothing is copied.
        let mut looked: HashSet<*const ClimbableCandidate> = HashSet::new();
        let all = self.edges.iter().all(|edge| {
            edge.sides().all(|(barriers, landings, climbables)| {
                barriers.iter().all(&barrier)
                    && landings.iter().all(|found| landing(&edge.surface, found))
                    && climbables.parts.iter().all(|part| {
                        !looked.insert(Arc::as_ptr(&part.all).cast())
                            || part.all.iter().all(&climbable)
                    })
            })
        });
        if all {
            return;
        }
        let mut seen = Seen::new();
        let mut edges = self.edges.to_vec();
        for edge in &mut edges {
            let surface = edge.surface.clone();
            edge.retain(
                &barrier,
                &|found| landing(&surface, found),
                &climbable,
                &mut seen,
            );
        }
        self.edges = edges.into();
    }
    /// How many walking surfaces the measurement considered.
    pub fn evaluated_surfaces(&self) -> usize {
        self.evaluated_surfaces
    }
    pub fn evidence(&self) -> &Evidence {
        &self.evidence
    }
}

/// Measures exposed edges and the elements that could guard them.
///
/// ADR 0004: every method returns a measurement. None returns a finding.
pub trait GuardService: Send + Sync + 'static {
    /// What the service measures from beside its requests, for a run that
    /// keeps measurements for the next revision of its model
    /// ([`crate::KeptMeasurements`], #409). None unless the service states
    /// it: it is then asked again in every run.
    // gate: reads
    fn content(&self) -> Option<&dyn crate::MeasuredContent> {
        None
    }
    // gate: measures length
    fn measure_guard_edges(&self, search: GuardSearch) -> Result<GuardEvidence, GuardError>;
    /// What stands along each of `sides`, one edge for each in their order:
    /// its barriers and landings with the parts of the side they stand along,
    /// their heights above the line of the side. `search` states the gaps and
    /// the candidates; it names no surfaces. A service that measures level
    /// edges only refuses by default.
    // gate: measures length
    fn measure_guard_sides(
        &self,
        search: &GuardSearch,
        sides: &[GuardSide],
    ) -> Result<GuardEvidence, GuardError> {
        let _ = (search, sides);
        Err(GuardError::Unavailable)
    }
    /// What a barrier leaves open along its length: its openings, its
    /// footholds or the gap beneath it. A service that does not look at one
    /// barrier by itself refuses by default.
    // gate: measures length, plane_angle
    fn measure_barrier(&self, request: &BarrierRequest) -> Result<BarrierEvidence, BarrierError> {
        Err(BarrierError::Unavailable(message!(
            "this guard service does not measure {barrier} by itself",
            barrier = request.barrier
        )))
    }
}

/// Registry handle for a [`GuardService`].
#[derive(Clone)]
pub struct GuardServiceHandle(Arc<dyn GuardService>);

impl GuardServiceHandle {
    pub fn new(service: Arc<dyn GuardService>) -> Self {
        Self(service)
    }
    pub fn measure_guard_edges(&self, search: GuardSearch) -> Result<GuardEvidence, GuardError> {
        let asked = search.clone();
        crate::revision::kept(("guard", "edges"), self.0.content(), &asked, move || {
            self.0.measure_guard_edges(search)
        })
    }
    /// What stands along each of `sides`; an answer for others is refused.
    pub fn measure_guard_sides(
        &self,
        search: &GuardSearch,
        sides: &[GuardSide],
    ) -> Result<GuardEvidence, GuardError> {
        let asked = (search, sides);
        let found = crate::revision::kept(("guard", "sides"), self.0.content(), &asked, || {
            self.0.measure_guard_sides(search, sides)
        })?;
        let answered = found.edges().len() == sides.len()
            && found
                .edges()
                .iter()
                .zip(sides)
                .all(|(edge, side)| edge.surface() == side.surface());
        if !answered {
            return Err(GuardError::InvalidQuantity);
        }
        Ok(found)
    }
    /// What the barrier of `request` leaves open; an answer to another
    /// request, or with bounds that are none, is refused.
    pub fn measure_barrier(
        &self,
        request: &BarrierRequest,
    ) -> Result<BarrierEvidence, BarrierError> {
        let found = crate::revision::kept(("guard", "barrier"), self.0.content(), request, || {
            self.0.measure_barrier(request)
        })?;
        if !found.answers(request) {
            return Err(BarrierError::ResponseRequestMismatch);
        }
        Ok(found)
    }
}

crate::renamed::named! {
    struct Climbables { parts }
    struct Beside { all, from, below }
    struct ClimbableCandidate { element, barrier, distance_to_barrier_metres, top_offset_metres, minimum_side_length_metres }
    struct GuardCandidate { element, horizontal_gap_metres, top_offset_metres, edge_interval, landing_width_metres, curb_top_offset_metres }
    struct GuardPossible { barriers, landings, climbables, because }
    struct GuardEdge { surface, barriers, landings, climbables, possible, place }
    struct GuardRefusal { surface, why }
    struct UnmeasuredBodies { bodies }
    enum GuardError { InvalidQuantity, InexactEvidence, Unavailable, Unplaced(value), Unbounded(value), InvalidSearch }
    struct GuardEvidence { edges, evaluated_surfaces, evidence, refused }
}

crate::renamed::nameless! {
    struct GuardPlace { ends, within_metres, level, length }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axioval_ir::SourceId;

    fn oid(local: &str) -> ObjectId {
        ObjectId::new(SourceId::new("cad", "m").unwrap(), local).unwrap()
    }
    fn candidate(gap: f64, interval: [f64; 2]) -> GuardCandidate {
        GuardCandidate::try_new(oid("rail"), gap, 1.1, interval, 0.0, None).unwrap()
    }

    fn aid(element: &str, top: f64) -> ClimbableCandidate {
        ClimbableCandidate::try_new(oid(element), oid("rail"), 0.1, top, 0.5).unwrap()
    }
    fn elements(climbables: &Climbables) -> Vec<String> {
        climbables
            .iter()
            .map(|aid| aid.element().local_id.clone())
            .collect()
    }

    /// An edge names the objects lower than its barrier in the order of the
    /// barrier's list, those only a higher part of the barrier admits after
    /// them, and none twice.
    #[test]
    fn an_edge_takes_what_is_lower_than_its_barrier_from_the_shared_list() {
        let all: Arc<[_]> = vec![aid("cupboard", 0.9), aid("box", 0.3), aid("sill", 0.8)].into();
        let mut found = Climbables::default();
        found.add_below(&all, 0.3);
        assert!(found.is_empty(), "nothing is lower than 0.3 m");
        found.add_below(&all, 0.85);
        found.add_below(&all, 0.5);
        assert_eq!(elements(&found), ["box", "sill"]);
        found.add_below(&all, 1.0);
        assert_eq!(elements(&found), ["box", "sill", "cupboard"]);
        let own = vec![aid("box", 0.3), aid("sill", 0.8), aid("cupboard", 0.9)];
        assert_eq!(found, Climbables::from(own));
    }

    /// What is not admitted goes from every edge, and the edges go on
    /// sharing one list.
    #[test]
    fn edges_share_a_list_after_it_was_sifted() {
        let all: Arc<[_]> = vec![aid("cupboard", 0.9), aid("box", 0.3)].into();
        let edge = |height: f64| {
            let mut found = Climbables::default();
            found.add_below(&all, height);
            GuardEdge::new(oid("slab"), Vec::new(), Vec::new(), found)
        };
        let evidence = Evidence::exact(SourceId::new("cad", "m").unwrap(), "x");
        let mut measured =
            GuardEvidence::try_new(vec![edge(1.0), edge(0.5), edge(1.0)], 1, evidence).unwrap();
        measured.retain(
            |_| true,
            |_, _| true,
            |aid| aid.element().local_id != "cupboard",
        );
        let lists = measured.edges().iter().map(GuardEdge::climbables);
        let mut shared = Vec::new();
        for list in lists {
            assert_eq!(elements(list), ["box"]);
            shared.push(Arc::as_ptr(&list.parts[0].all));
        }
        assert!(shared.windows(2).all(|pair| std::ptr::eq(pair[0], pair[1])));
    }

    /// Two rails guarding the same half of an edge guard half of it. Summing
    /// would report full coverage and hide the unguarded run.
    #[test]
    fn overlapping_candidates_are_unioned_not_summed() {
        let covered = GuardEdge::covered_fraction(
            &[candidate(0.0, [0.0, 0.5]), candidate(0.0, [0.25, 0.5])],
            0.1,
        );
        assert!((covered - 0.5).abs() < 1.0e-9, "{covered}");
    }

    #[test]
    fn candidates_beyond_the_gap_do_not_count_as_coverage() {
        let covered = GuardEdge::covered_fraction(&[candidate(0.9, [0.0, 1.0])], 0.1);
        assert!(covered.abs() < 1.0e-9, "{covered}");
    }

    #[test]
    fn disjoint_candidates_accumulate() {
        let covered = GuardEdge::covered_fraction(
            &[candidate(0.0, [0.0, 0.25]), candidate(0.0, [0.75, 1.0])],
            0.1,
        );
        assert!((covered - 0.5).abs() < 1.0e-9, "{covered}");
    }

    #[test]
    fn malformed_intervals_are_refused() {
        for interval in [[0.5, 0.25], [-0.1, 0.5], [0.0, 1.5], [f64::NAN, 1.0]] {
            assert_eq!(
                GuardCandidate::try_new(oid("r"), 0.0, 1.0, interval, 0.0, None),
                Err(GuardError::InvalidQuantity)
            );
        }
    }

    #[test]
    fn non_positive_search_radii_are_refused() {
        assert_eq!(
            GuardSearch::try_new(0.0, 0.1),
            Err(GuardError::InvalidSearch)
        );
        assert_eq!(
            GuardSearch::try_new(1.0, 0.0),
            Err(GuardError::InvalidSearch)
        );
        assert!(GuardSearch::try_new(1.0, 0.1).is_ok());
    }

    /// An absent set admits every body; a present one only its members, and
    /// an empty one none at all.
    #[test]
    fn candidate_sets_restrict_only_their_own_role() {
        let open = GuardSearch::try_new(1.0, 0.1).unwrap();
        assert!(open.admits_barrier(&oid("cupboard")));
        assert!(open.admits_landing(&oid("cupboard")));
        assert!(open.admits_climbable(&oid("cupboard")));

        let restricted = open
            .with_barrier_candidates(vec![oid("rail"), oid("rail")])
            .with_landing_candidates(Vec::new());
        assert_eq!(restricted.barrier_candidates(), Some(&[oid("rail")][..]));
        assert!(restricted.admits_barrier(&oid("rail")));
        assert!(!restricted.admits_barrier(&oid("cupboard")));
        assert!(!restricted.admits_landing(&oid("terrace")));
        assert!(restricted.admits_climbable(&oid("cupboard")));
    }
}
