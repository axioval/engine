//! Source-neutral walkable-region topology and service contracts.
use crate::door_leaves::{SweptDoor, tidy_swept};
use crate::{LengthInterval, ServiceRegistry, ServiceRegistryError};
use axioval_ir::message;
use axioval_ir::{Evidence, ObjectId};
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    sync::Arc,
};
use thiserror::Error;
#[derive(Clone, Debug, Error, PartialEq)]
pub enum WalkabilityError {
    #[error("minimum width must be finite and positive")]
    InvalidMinimumWidth,
    #[error("walkability region identifier is blank")]
    InvalidRegionId,
    #[error("passage joins a region to itself")]
    SelfPassage,
    #[error("passage evidence is not exact and reviewable")]
    InexactPassage,
    #[error("walkability evidence is incomplete")]
    IncompleteEvidence,
    #[error("duplicate walkability region")]
    DuplicateRegion,
    #[error("passage names an unknown region")]
    UnknownRegion,
    #[error("duplicate walkable passage")]
    DuplicatePassage,
    #[error("region maps an object outside the request universe")]
    UnexpectedMappedObject,
    #[error("portal passage violates the request portal policy")]
    ForbiddenPortalPassage,
    #[error("walkability object is not mapped to a region")]
    ObjectUnavailable,
    #[error("backend returned another request")]
    ResponseRequestMismatch,
    #[error("vertical connector is declared twice with different kinds")]
    ConflictingConnector,
    #[error("passage is both a portal and a vertical connector")]
    PortalConnectorPassage,
    #[error("connector passage violates the request connector declaration")]
    ForbiddenConnectorPassage,
    /// A stated clear width is not finite and positive, names an object
    /// that is not a requested entrance, or is stated twice.
    #[error("stated clear width is invalid or names no requested entrance")]
    InvalidStatedClearWidth,
    /// One door is given twice with different swept sectors.
    #[error("a swept door is given twice with different sectors")]
    ConflictingSweptDoors,
    /// An obstruction depth or surface gap is not finite and non-negative.
    #[error("a walkability tolerance must be finite and non-negative")]
    InvalidTolerance,
    /// A stretch lies on a portal or connector passage, is not narrower
    /// than the request's width, or names an object the request does not.
    #[error("a narrow stretch does not fit its passage or the request")]
    InvalidStretch,
    /// A step has no positive height, joins a surface to itself or names an
    /// object that is not a requested surface.
    #[error("a step between surfaces does not fit the request")]
    InvalidStep,
    /// The backend refused: evidence it would need is missing, approximate
    /// or outside what it can measure. Never a negative verdict.
    #[error("{}", message!("walkability unavailable: {value}", value = _0))]
    Unavailable(String),
}
/// What kind of vertical connector joins walkable regions on different levels.
///
/// The kind is the rule's (or its source's) classification, carried in the
/// request, never inferred from geometry. A rule forbids a kind by routing
/// with [`WalkabilitySnapshot::route_between_avoiding`], so a route that
/// needs a stair is unreachable for it.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum VerticalConnectorKind {
    Lift,
    Ramp,
    Stair,
}
impl VerticalConnectorKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Lift => "lift",
            Self::Ramp => "ramp",
            Self::Stair => "stair",
        }
    }
}
/// A selected object that joins levels, and its kind.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct VerticalConnector {
    object: ObjectId,
    kind: VerticalConnectorKind,
}
impl VerticalConnector {
    pub fn new(object: ObjectId, kind: VerticalConnectorKind) -> Self {
        Self { object, kind }
    }
    pub fn object(&self) -> &ObjectId {
        &self.object
    }
    pub fn kind(&self) -> VerticalConnectorKind {
        self.kind
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct WalkabilityRequest {
    surfaces: Vec<ObjectId>,
    entrances: Vec<ObjectId>,
    obstacles: Vec<ObjectId>,
    minimum_width: f64,
    elevation_band: Option<LengthInterval>,
    traverse_verified_portals: bool,
    include_motion_envelopes: bool,
    connectors: Vec<VerticalConnector>,
    stated_clear_widths: BTreeMap<ObjectId, f64>,
    swept: Vec<SweptDoor>,
    obstruction_depth: f64,
    surface_gap: f64,
    surface_step: Option<f64>,
}
impl WalkabilityRequest {
    pub fn try_new(
        mut surfaces: Vec<ObjectId>,
        mut entrances: Vec<ObjectId>,
        mut obstacles: Vec<ObjectId>,
        minimum_width: f64,
        elevation_band: Option<LengthInterval>,
        traverse_verified_portals: bool,
        include_motion_envelopes: bool,
    ) -> Result<Self, WalkabilityError> {
        if !minimum_width.is_finite() || minimum_width <= 0.0 {
            return Err(WalkabilityError::InvalidMinimumWidth);
        }
        surfaces.sort();
        surfaces.dedup();
        entrances.sort();
        entrances.dedup();
        obstacles.sort();
        obstacles.dedup();
        Ok(Self {
            surfaces,
            entrances,
            obstacles,
            minimum_width,
            elevation_band,
            traverse_verified_portals,
            include_motion_envelopes,
            connectors: Vec::new(),
            stated_clear_widths: BTreeMap::new(),
            swept: Vec::new(),
            obstruction_depth: 0.0,
            surface_gap: 0.0,
            surface_step: None,
        })
    }
    /// Tolerates obstacles intruding up to `metres` into a surface from its
    /// boundary: whatever an obstacle occupies within that distance of the
    /// surface's plan boundary (a skirting, a pipe along the wall) does not
    /// obstruct it. Zero, the default, tolerates nothing.
    ///
    /// # Errors
    ///
    /// [`WalkabilityError::InvalidTolerance`] when `metres` is not finite
    /// and non-negative.
    pub fn with_obstruction_depth(mut self, metres: f64) -> Result<Self, WalkabilityError> {
        self.obstruction_depth = tolerance(metres)?;
        Ok(self)
    }
    /// The depth, in metres, up to which obstacles may intrude.
    pub fn obstruction_depth_metres(&self) -> f64 {
        self.obstruction_depth
    }
    /// Joins surfaces whose plans lie at most `metres` apart at overlapping
    /// heights as if they touched, with the gap between them walkable: a
    /// modelling gap between two spaces does not cut a route. Obstacles in
    /// the gap still obstruct. Zero, the default, joins only surfaces that
    /// touch.
    ///
    /// # Errors
    ///
    /// [`WalkabilityError::InvalidTolerance`] when `metres` is not finite
    /// and non-negative.
    pub fn with_surface_gap(mut self, metres: f64) -> Result<Self, WalkabilityError> {
        self.surface_gap = tolerance(metres)?;
        Ok(self)
    }
    /// The widest gap, in metres, joined between surfaces.
    pub fn surface_gap_metres(&self) -> f64 {
        self.surface_gap
    }
    /// Limits the step a body takes between two surfaces to `metres`: where
    /// the floors of two that touch, or that a portal joins, lie further
    /// apart in height, only a vertical connector joins them. Without a
    /// limit, the default, a step of any height joins them, and the passage
    /// states it ([`VerifiedWalkablePassage::step`]).
    ///
    /// # Errors
    ///
    /// [`WalkabilityError::InvalidTolerance`] when `metres` is not finite
    /// and non-negative.
    pub fn with_surface_step(mut self, metres: f64) -> Result<Self, WalkabilityError> {
        self.surface_step = Some(tolerance(metres)?);
        Ok(self)
    }
    /// The highest step, in metres, between two joined surfaces; `None`
    /// without a limit.
    pub fn surface_step_metres(&self) -> Option<f64> {
        self.surface_step
    }
    /// Counts the sectors `swept` doors sweep as obstacles on the surfaces
    /// they stand on (see [`SweptDoor`]): a definite passage stays clear of
    /// their circumscribed polygons, a proof that none exists holds against
    /// their inscribed ones. A requested entrance is walked through, so a
    /// backend never counts its own swing against a passage through it,
    /// only against passages past it.
    ///
    /// # Errors
    ///
    /// [`WalkabilityError::ConflictingSweptDoors`] when one door is given
    /// twice with different sectors.
    pub fn with_swept_doors(mut self, swept: Vec<SweptDoor>) -> Result<Self, WalkabilityError> {
        self.swept = tidy_swept(swept).ok_or(WalkabilityError::ConflictingSweptDoors)?;
        Ok(self)
    }
    /// The doors whose swept sectors are obstacles, sorted by door.
    pub fn swept_doors(&self) -> &[SweptDoor] {
        &self.swept
    }
    /// States, in metres, the clear width a requested entrance's leaf and
    /// lining leave, as the rule reads it from its source (a door's stated
    /// clear width, say). A backend bounds the entrance's crossing by it
    /// from above and may use it to admit the body; it never widens what
    /// the geometry shows.
    ///
    /// # Errors
    ///
    /// [`WalkabilityError::InvalidStatedClearWidth`] when a width is not
    /// finite and positive, an object is not a requested entrance, or one
    /// entrance is stated twice.
    pub fn with_stated_clear_widths(
        mut self,
        widths: impl IntoIterator<Item = (ObjectId, f64)>,
    ) -> Result<Self, WalkabilityError> {
        let mut stated = BTreeMap::new();
        for (object, metres) in widths {
            if !metres.is_finite()
                || metres <= 0.0
                || self.entrances.binary_search(&object).is_err()
                || stated.insert(object, metres).is_some()
            {
                return Err(WalkabilityError::InvalidStatedClearWidth);
            }
        }
        self.stated_clear_widths = stated;
        Ok(self)
    }
    /// The clear width stated for `entrance`, if any.
    pub fn stated_clear_width(&self, entrance: &ObjectId) -> Option<f64> {
        self.stated_clear_widths.get(entrance).copied()
    }
    /// Every stated clear width, ordered by entrance.
    pub fn stated_clear_widths(&self) -> &BTreeMap<ObjectId, f64> {
        &self.stated_clear_widths
    }
    /// Declares the vertical connectors the backend may join levels through.
    ///
    /// # Errors
    ///
    /// [`WalkabilityError::ConflictingConnector`] when one object is given
    /// two kinds.
    pub fn with_connectors(
        mut self,
        mut connectors: Vec<VerticalConnector>,
    ) -> Result<Self, WalkabilityError> {
        connectors.sort();
        connectors.dedup();
        if connectors
            .windows(2)
            .any(|pair| pair[0].object == pair[1].object)
        {
            return Err(WalkabilityError::ConflictingConnector);
        }
        self.connectors = connectors;
        Ok(self)
    }
    pub fn connectors(&self) -> &[VerticalConnector] {
        &self.connectors
    }
    pub fn surfaces(&self) -> &[ObjectId] {
        &self.surfaces
    }
    pub fn entrances(&self) -> &[ObjectId] {
        &self.entrances
    }
    pub fn obstacles(&self) -> &[ObjectId] {
        &self.obstacles
    }
    pub fn minimum_width_metres(&self) -> f64 {
        self.minimum_width
    }
    pub fn elevation_band(&self) -> Option<LengthInterval> {
        self.elevation_band
    }
    pub fn traverses_verified_portals(&self) -> bool {
        self.traverse_verified_portals
    }
    pub fn includes_motion_envelopes(&self) -> bool {
        self.include_motion_envelopes
    }
}
fn tolerance(metres: f64) -> Result<f64, WalkabilityError> {
    if metres.is_finite() && metres >= 0.0 {
        Ok(metres)
    } else {
        Err(WalkabilityError::InvalidTolerance)
    }
}
/// What keeps a body from passing a stretch of one surface.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum StretchLimit {
    /// The surface itself is too narrow there: its boundary alone stops the
    /// body.
    Narrow,
    /// Obstacles standing on the floor, or swung doors, stop the body; the
    /// surface alone would not.
    Obstructed,
    /// Obstacles hanging above the floor, inside the headroom band, stop
    /// the body: without them it would not be stopped there.
    Low,
}
impl StretchLimit {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Narrow => "narrow",
            Self::Obstructed => "obstructed",
            Self::Low => "low",
        }
    }
}
/// Where, inside one walkable surface, a body of the request's width cannot
/// pass, and why.
///
/// The backend proves the passage it marks too narrow; the position only
/// locates it for a reviewer (where the parts it separates come closest, in
/// the model's coordinates, at the floor's elevation) and is never a
/// measurement. The obstacles are those found there that the limit depends
/// on, possibly none.
#[derive(Clone, Debug, PartialEq)]
pub struct WalkableStretch {
    surface: ObjectId,
    limit: StretchLimit,
    at: [f64; 3],
    obstacles: Vec<ObjectId>,
    headroom: Option<LengthInterval>,
}
impl WalkableStretch {
    /// A stretch of `surface` at `at`.
    ///
    /// # Errors
    ///
    /// [`WalkabilityError::InvalidStretch`] when a coordinate is not finite.
    pub fn try_new(
        surface: ObjectId,
        limit: StretchLimit,
        at: [f64; 3],
        mut obstacles: Vec<ObjectId>,
    ) -> Result<Self, WalkabilityError> {
        if at.iter().any(|value| !value.is_finite()) {
            return Err(WalkabilityError::InvalidStretch);
        }
        obstacles.sort();
        obstacles.dedup();
        Ok(Self {
            surface,
            limit,
            at,
            obstacles,
            headroom: None,
        })
    }
    /// The headroom the obstacles of a [`StretchLimit::Low`] stretch leave
    /// above the floor.
    ///
    /// # Errors
    ///
    /// [`WalkabilityError::InvalidStretch`] for any other limit.
    pub fn with_headroom(mut self, headroom: LengthInterval) -> Result<Self, WalkabilityError> {
        if self.limit != StretchLimit::Low {
            return Err(WalkabilityError::InvalidStretch);
        }
        self.headroom = Some(headroom);
        Ok(self)
    }
    pub fn surface(&self) -> &ObjectId {
        &self.surface
    }
    pub fn limit(&self) -> StretchLimit {
        self.limit
    }
    /// Where the stretch lies: plan position and floor elevation, metres.
    pub fn at(&self) -> [f64; 3] {
        self.at
    }
    /// The obstacles (or swept doors) the limit depends on, sorted.
    pub fn obstacles(&self) -> &[ObjectId] {
        &self.obstacles
    }
    pub fn headroom(&self) -> Option<LengthInterval> {
        self.headroom
    }
}
/// The step between the floors of two walkable surfaces a passage joins.
#[derive(Clone, Debug, PartialEq)]
pub struct WalkableRise {
    surfaces: [ObjectId; 2],
    height: f64,
}
impl WalkableRise {
    /// A step of `height` metres between the floors of two surfaces.
    ///
    /// # Errors
    ///
    /// [`WalkabilityError::InvalidStep`] when the height is not finite and
    /// positive or both surfaces are the same.
    pub fn try_new(mut surfaces: [ObjectId; 2], height: f64) -> Result<Self, WalkabilityError> {
        if !height.is_finite() || height <= 0.0 || surfaces[0] == surfaces[1] {
            return Err(WalkabilityError::InvalidStep);
        }
        surfaces.sort();
        Ok(Self { surfaces, height })
    }
    /// The two surfaces, sorted.
    pub fn surfaces(&self) -> &[ObjectId; 2] {
        &self.surfaces
    }
    /// How far apart their floors lie in height, metres.
    pub fn height_metres(&self) -> f64 {
        self.height
    }
}
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct WalkabilityRegionId(String);
impl WalkabilityRegionId {
    pub fn new(value: impl Into<String>) -> Result<Self, WalkabilityError> {
        let value = value.into();
        if value.trim().is_empty() {
            Err(WalkabilityError::InvalidRegionId)
        } else {
            Ok(Self(value))
        }
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct WalkabilityRegion {
    id: WalkabilityRegionId,
    objects: Vec<ObjectId>,
}
impl WalkabilityRegion {
    pub fn new(id: WalkabilityRegionId, mut objects: Vec<ObjectId>) -> Self {
        objects.sort();
        objects.dedup();
        Self { id, objects }
    }
    pub fn id(&self) -> &WalkabilityRegionId {
        &self.id
    }
    pub fn objects(&self) -> &[ObjectId] {
        &self.objects
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct VerifiedWalkablePassage {
    a: WalkabilityRegionId,
    b: WalkabilityRegionId,
    portal: Option<ObjectId>,
    connector: Option<VerticalConnector>,
    stretch: Option<WalkableStretch>,
    doubt: Option<String>,
    untried: bool,
    step: Option<WalkableRise>,
    clear_width: LengthInterval,
    evidence: Evidence,
}
impl VerifiedWalkablePassage {
    pub fn try_new(
        mut a: WalkabilityRegionId,
        mut b: WalkabilityRegionId,
        portal: Option<ObjectId>,
        clear_width: LengthInterval,
        evidence: Evidence,
    ) -> Result<Self, WalkabilityError> {
        if a == b {
            return Err(WalkabilityError::SelfPassage);
        }
        if !evidence.exact || evidence.locator.trim().is_empty() {
            return Err(WalkabilityError::InexactPassage);
        }
        if b < a {
            std::mem::swap(&mut a, &mut b);
        }
        Ok(Self {
            a,
            b,
            portal,
            connector: None,
            stretch: None,
            doubt: None,
            untried: false,
            step: None,
            clear_width,
            evidence,
        })
    }
    /// Marks this passage as a climb through a vertical connector.
    ///
    /// # Errors
    ///
    /// [`WalkabilityError::PortalConnectorPassage`] when the passage already
    /// crosses a portal.
    pub fn with_connector(
        mut self,
        connector: VerticalConnector,
    ) -> Result<Self, WalkabilityError> {
        if self.portal.is_some() {
            return Err(WalkabilityError::PortalConnectorPassage);
        }
        if self.stretch.is_some() {
            return Err(WalkabilityError::InvalidStretch);
        }
        self.connector = Some(connector);
        Ok(self)
    }
    /// Marks this passage as a stretch of one surface no body of the
    /// request's width passes, located by `stretch`. The snapshot accepts
    /// it only with an upper width bound below the request's width.
    ///
    /// # Errors
    ///
    /// [`WalkabilityError::InvalidStretch`] when the passage crosses a
    /// portal or climbs a connector.
    pub fn with_stretch(mut self, stretch: WalkableStretch) -> Result<Self, WalkabilityError> {
        if self.portal.is_some() || self.connector.is_some() {
            return Err(WalkabilityError::InvalidStretch);
        }
        self.stretch = Some(stretch);
        Ok(self)
    }
    /// Says why the backend does not prove this passage, where its evidence
    /// shows no more than that it may exist (a door sill off the floor in
    /// front of it, say). It only words an undecided route.
    #[must_use]
    pub fn with_doubt(mut self, reason: impl Into<String>) -> Self {
        self.doubt = Some(reason.into());
        self
    }
    /// Says that the walk proving this passage was not tried, because the
    /// snapshot's walks had taken their `budget` of counted steps. Its
    /// [doubt](Self::doubt) names the budget.
    #[must_use]
    pub fn with_untried_walk(mut self, budget: u64) -> Self {
        self.untried = true;
        self.with_doubt(message!(
            "not every walk was tried: together they take more than the walking budget of {budget} steps",
            budget
        ))
    }
    /// Whether only its budget kept the backend from trying to prove this
    /// passage ([`Self::with_untried_walk`]).
    pub fn is_untried(&self) -> bool {
        self.untried
    }
    /// States the step between the floors this passage joins.
    #[must_use]
    pub fn with_step(mut self, step: WalkableRise) -> Self {
        self.step = Some(step);
        self
    }
    /// The step between the floors this passage joins; `None` where they
    /// lie level or the passage is no single step (a connector, a stretch).
    pub fn step(&self) -> Option<&WalkableRise> {
        self.step.as_ref()
    }
    /// Why this passage is not proven ([`Self::with_doubt`]).
    pub fn doubt(&self) -> Option<&str> {
        self.doubt.as_deref()
    }
    /// Where this passage is too narrow inside a surface, when it is.
    pub fn stretch(&self) -> Option<&WalkableStretch> {
        self.stretch.as_ref()
    }
    pub fn connector(&self) -> Option<&VerticalConnector> {
        self.connector.as_ref()
    }
    pub fn endpoints(&self) -> (&WalkabilityRegionId, &WalkabilityRegionId) {
        (&self.a, &self.b)
    }
    pub fn portal(&self) -> Option<&ObjectId> {
        self.portal.as_ref()
    }
    pub fn clear_width(&self) -> LengthInterval {
        self.clear_width
    }
    pub fn evidence(&self) -> &Evidence {
        &self.evidence
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct WalkabilitySnapshot {
    request: WalkabilityRequest,
    regions: Vec<WalkabilityRegion>,
    passages: Vec<VerifiedWalkablePassage>,
    /// Per object, the numbers of its regions among `regions`, ascending.
    object_regions: BTreeMap<ObjectId, Vec<usize>>,
    /// Per passage, the numbers of the regions it joins.
    ends: Vec<(usize, usize)>,
    /// Per region, the regions passages join to it, ascending, each with the
    /// passage's number: a rule asks for many routes, each a search over
    /// numbers (#552).
    beside: Vec<Vec<(usize, usize)>>,
    evidence: Evidence,
    possible_obstacles: Vec<ObjectId>,
    undecided_surfaces: BTreeMap<ObjectId, String>,
}
impl WalkabilitySnapshot {
    #[allow(clippy::too_many_lines)]
    pub fn try_new(
        request: WalkabilityRequest,
        mut regions: Vec<WalkabilityRegion>,
        mut passages: Vec<VerifiedWalkablePassage>,
        evidence: Evidence,
    ) -> Result<Self, WalkabilityError> {
        if !evidence.exact || evidence.locator.trim().is_empty() {
            return Err(WalkabilityError::IncompleteEvidence);
        }
        regions.sort_by(|a, b| a.id.cmp(&b.id));
        if regions.windows(2).any(|w| w[0].id == w[1].id) {
            return Err(WalkabilityError::DuplicateRegion);
        }
        let ids: BTreeSet<_> = regions.iter().map(|r| r.id.clone()).collect();
        if passages
            .iter()
            .any(|p| !ids.contains(&p.a) || !ids.contains(&p.b))
        {
            return Err(WalkabilityError::UnknownRegion);
        }
        let universe: BTreeSet<_> = request
            .surfaces()
            .iter()
            .chain(request.entrances())
            .chain(request.obstacles())
            .chain(request.connectors().iter().map(VerticalConnector::object))
            .cloned()
            .collect();
        if regions
            .iter()
            .flat_map(|region| region.objects.iter())
            .any(|object| !universe.contains(object))
        {
            return Err(WalkabilityError::UnexpectedMappedObject);
        }
        if passages.iter().any(|passage| {
            passage.portal.as_ref().is_some_and(|portal| {
                !request.traverse_verified_portals
                    || request.entrances.binary_search(portal).is_err()
            })
        }) {
            return Err(WalkabilityError::ForbiddenPortalPassage);
        }
        if passages.iter().any(|passage| {
            passage
                .connector
                .as_ref()
                .is_some_and(|connector| request.connectors.binary_search(connector).is_err())
        }) {
            return Err(WalkabilityError::ForbiddenConnectorPassage);
        }
        let swept: BTreeSet<&ObjectId> = request.swept.iter().map(SweptDoor::door).collect();
        if passages.iter().any(|passage| {
            passage.stretch.as_ref().is_some_and(|stretch| {
                passage.clear_width.upper_metres() >= request.minimum_width
                    || request.surfaces.binary_search(&stretch.surface).is_err()
                    || stretch.obstacles.iter().any(|object| {
                        request.obstacles.binary_search(object).is_err() && !swept.contains(object)
                    })
            })
        }) {
            return Err(WalkabilityError::InvalidStretch);
        }
        if passages.iter().any(|passage| {
            passage.step.as_ref().is_some_and(|step| {
                step.surfaces
                    .iter()
                    .any(|surface| request.surfaces.binary_search(surface).is_err())
            })
        }) {
            return Err(WalkabilityError::InvalidStep);
        }
        let key = |p: &VerifiedWalkablePassage| {
            (
                p.a.clone(),
                p.b.clone(),
                p.portal.clone(),
                p.connector.clone(),
            )
        };
        passages.sort_by_key(key);
        if passages
            .windows(2)
            .any(|window| key(&window[0]) == key(&window[1]))
        {
            return Err(WalkabilityError::DuplicatePassage);
        }
        let mut object_regions: BTreeMap<ObjectId, Vec<usize>> = BTreeMap::new();
        for (number, region) in regions.iter().enumerate() {
            for object in &region.objects {
                object_regions
                    .entry(object.clone())
                    .or_default()
                    .push(number);
            }
        }
        for mapped in object_regions.values_mut() {
            mapped.dedup();
        }
        let number = |id: &WalkabilityRegionId| {
            regions
                .binary_search_by(|region| region.id.cmp(id))
                .map_err(|_| WalkabilityError::UnknownRegion)
        };
        let ends = passages
            .iter()
            .map(|passage| Ok((number(&passage.a)?, number(&passage.b)?)))
            .collect::<Result<Vec<_>, WalkabilityError>>()?;
        let mut beside: Vec<Vec<(usize, usize)>> = vec![Vec::new(); regions.len()];
        for (passage, (a, b)) in ends.iter().enumerate() {
            beside[*a].push((*b, passage));
            beside[*b].push((*a, passage));
        }
        for joined in &mut beside {
            joined.sort_unstable();
        }
        Ok(Self {
            request,
            regions,
            passages,
            object_regions,
            ends,
            beside,
            evidence,
            possible_obstacles: Vec::new(),
            undecided_surfaces: BTreeMap::new(),
        })
    }
    /// Declares the requested obstacles the backend could not measure but
    /// bounded, or that are [undecided surfaces](Self::undecided_surfaces)
    /// which may obstruct, so they entered the snapshot as possible
    /// obstacles: no passage's lower bound passes through their bound, and
    /// no upper bound rests on them. A route they may block is at most
    /// `Indeterminate`; these name why. Sorted and deduplicated.
    ///
    /// # Errors
    ///
    /// [`WalkabilityError::UnexpectedMappedObject`] when one is not a
    /// requested obstacle.
    pub fn with_possible_obstacles(
        mut self,
        mut obstacles: Vec<ObjectId>,
    ) -> Result<Self, WalkabilityError> {
        obstacles.sort();
        obstacles.dedup();
        if obstacles
            .iter()
            .any(|object| self.request.obstacles.binary_search(object).is_err())
        {
            return Err(WalkabilityError::UnexpectedMappedObject);
        }
        self.possible_obstacles = obstacles;
        Ok(self)
    }
    /// The obstacles bounded rather than measured
    /// ([`Self::with_possible_obstacles`]); empty when every obstacle was
    /// measured.
    pub fn possible_obstacles(&self) -> &[ObjectId] {
        &self.possible_obstacles
    }
    /// Declares the requested surfaces whose floor the backend does not know
    /// exactly, each with why. No definite passage uses one, and every
    /// connection it could give is among the possible ones, so a route it
    /// could carry is at most `Indeterminate` and one it cannot is decided
    /// as usual. One the request also selects as an obstacle, and that may
    /// obstruct, is among the [possible obstacles](Self::possible_obstacles)
    /// too.
    ///
    /// # Errors
    ///
    /// [`WalkabilityError::UnexpectedMappedObject`] when one is not a
    /// requested surface.
    pub fn with_undecided_surfaces(
        mut self,
        surfaces: impl IntoIterator<Item = (ObjectId, String)>,
    ) -> Result<Self, WalkabilityError> {
        let surfaces: BTreeMap<ObjectId, String> = surfaces.into_iter().collect();
        if surfaces
            .keys()
            .any(|object| self.request.surfaces.binary_search(object).is_err())
        {
            return Err(WalkabilityError::UnexpectedMappedObject);
        }
        self.undecided_surfaces = surfaces;
        Ok(self)
    }
    /// The surfaces whose floor is not known exactly, and why
    /// ([`Self::with_undecided_surfaces`]).
    pub fn undecided_surfaces(&self) -> &BTreeMap<ObjectId, String> {
        &self.undecided_surfaces
    }
    /// The [undecided surfaces](Self::undecided_surfaces) a route from
    /// `from` to `to` could use: those the possible graph reaches from both.
    ///
    /// # Errors
    ///
    /// [`WalkabilityError::ObjectUnavailable`] when an endpoint is mapped to
    /// no region.
    pub fn undecided_surfaces_between(
        &self,
        from: &ObjectId,
        to: &ObjectId,
        admit: impl Fn(&VerifiedWalkablePassage) -> PassageAdmission,
    ) -> Result<Vec<&ObjectId>, WalkabilityError> {
        let (starts, goals) = self.endpoints(from, to)?;
        if self.undecided_surfaces.is_empty() {
            return Ok(Vec::new());
        }
        let reached = self.reach(starts, |edge| self.usable(edge, true, &admit));
        // The graph is undirected, so the goal lies in the reached part or
        // no route between the two exists at all.
        if !goals.iter().any(|goal| reached[*goal]) {
            return Ok(Vec::new());
        }
        Ok(self
            .undecided_surfaces
            .keys()
            .filter(|surface| {
                self.object_regions
                    .get(*surface)
                    .is_some_and(|regions| regions.iter().any(|region| reached[*region]))
            })
            .collect())
    }
    /// The [doubts](VerifiedWalkablePassage::doubt) about the passages a
    /// route from `from` to `to` could use: those the possible graph reaches
    /// from both and the definite one lacks. Sorted, each once.
    ///
    /// # Errors
    ///
    /// [`WalkabilityError::ObjectUnavailable`] when an endpoint is mapped to
    /// no region.
    pub fn doubts_between(
        &self,
        from: &ObjectId,
        to: &ObjectId,
        admit: impl Fn(&VerifiedWalkablePassage) -> PassageAdmission,
    ) -> Result<BTreeSet<&str>, WalkabilityError> {
        let (starts, goals) = self.endpoints(from, to)?;
        if self.passages.iter().all(|passage| passage.doubt.is_none()) {
            return Ok(BTreeSet::new());
        }
        let reached = self.reach(starts, |edge| self.usable(edge, true, &admit));
        if !goals.iter().any(|goal| reached[*goal]) {
            return Ok(BTreeSet::new());
        }
        Ok(self
            .passages
            .iter()
            .zip(&self.ends)
            .filter_map(|(edge, (a, _))| Some((edge, *a, edge.doubt()?)))
            .filter(|(edge, a, _)| {
                reached[*a] && self.usable(edge, true, &admit) && !self.usable(edge, false, &admit)
            })
            .map(|(_, _, doubt)| doubt)
            .collect())
    }
    pub fn request(&self) -> &WalkabilityRequest {
        &self.request
    }
    pub fn regions(&self) -> &[WalkabilityRegion] {
        &self.regions
    }
    pub fn passages(&self) -> &[VerifiedWalkablePassage] {
        &self.passages
    }
    pub fn evidence(&self) -> &Evidence {
        &self.evidence
    }
    pub fn route_between(
        &self,
        from: &ObjectId,
        to: &ObjectId,
    ) -> Result<WalkabilityRouteOutcome, WalkabilityError> {
        self.route_between_avoiding(from, to, &[])
    }
    /// Routes as [`Self::route_between`], but never through a passage whose
    /// vertical connector is of a `forbidden` kind. Forbidding
    /// [`VerticalConnectorKind::Stair`] makes a stairs-only connection
    /// unreachable.
    ///
    /// # Errors
    ///
    /// [`WalkabilityError::ObjectUnavailable`] when an endpoint is mapped to
    /// no region.
    pub fn route_between_avoiding(
        &self,
        from: &ObjectId,
        to: &ObjectId,
        forbidden: &[VerticalConnectorKind],
    ) -> Result<WalkabilityRouteOutcome, WalkabilityError> {
        self.route_between_admitting(from, to, |passage| {
            if passage
                .connector
                .as_ref()
                .is_some_and(|connector| forbidden.contains(&connector.kind))
            {
                PassageAdmission::Refused
            } else {
                PassageAdmission::Admitted
            }
        })
    }
    /// Routes as [`Self::route_between`], with a rule's own judgement of
    /// each passage on top of the width: the definite graph keeps only
    /// passages it [admits](PassageAdmission::Admitted), the possible graph
    /// drops only those it [refuses](PassageAdmission::Refused). A rule
    /// that cannot decide a passage (a door whose required width it cannot
    /// read) can therefore only turn a verdict `Indeterminate`.
    ///
    /// # Errors
    ///
    /// [`WalkabilityError::ObjectUnavailable`] when an endpoint is mapped to
    /// no region.
    pub fn route_between_admitting(
        &self,
        from: &ObjectId,
        to: &ObjectId,
        admit: impl Fn(&VerifiedWalkablePassage) -> PassageAdmission,
    ) -> Result<WalkabilityRouteOutcome, WalkabilityError> {
        let (starts, goals) = self.endpoints(from, to)?;
        if let Some(path) = self.path(starts, goals, |edge| self.usable(edge, false, &admit)) {
            return Ok(WalkabilityRouteOutcome::Reachable(path));
        }
        if self
            .path(starts, goals, |edge| self.usable(edge, true, &admit))
            .is_some()
        {
            Ok(WalkabilityRouteOutcome::Indeterminate)
        } else {
            Ok(WalkabilityRouteOutcome::Unreachable)
        }
    }
    /// Whether a route from `from` to `to` would be proven if every walk
    /// left [untried](VerifiedWalkablePassage::is_untried) for the backend's
    /// budget were: nothing but the budget leaves such a route open.
    ///
    /// # Errors
    ///
    /// [`WalkabilityError::ObjectUnavailable`] when an endpoint is mapped to
    /// no region.
    pub fn awaits_untried_walks(
        &self,
        from: &ObjectId,
        to: &ObjectId,
        admit: impl Fn(&VerifiedWalkablePassage) -> PassageAdmission,
    ) -> Result<bool, WalkabilityError> {
        let (starts, goals) = self.endpoints(from, to)?;
        if !self.passages.iter().any(|passage| passage.untried) {
            return Ok(false);
        }
        let proven = self.path(starts, goals, |edge| self.usable(edge, false, &admit));
        let hoped = |edge: &VerifiedWalkablePassage| {
            self.usable(edge, false, &admit)
                || edge.untried
                    && edge.clear_width.upper_metres() >= self.request.minimum_width
                    && admit(edge) == PassageAdmission::Admitted
        };
        Ok(proven.is_none() && self.path(starts, goals, hoped).is_some())
    }
    /// The passages that block every route from `from` to `to`: those
    /// leaving the regions the possible graph reaches from `from` (too
    /// narrow, or refused by `admit`) towards a region from which `to` can
    /// be reached, widths and admission ignored, without re-entering them.
    /// Empty when a possible route exists, and when nothing joins the two
    /// at all.
    ///
    /// Any route, once it last leaves the reached regions, crosses a
    /// returned passage: they form a cut, ordered as the snapshot orders
    /// its passages. A block that only guards some other region is left
    /// out.
    ///
    /// # Errors
    ///
    /// [`WalkabilityError::ObjectUnavailable`] when an endpoint is mapped to
    /// no region.
    pub fn blocking_passages(
        &self,
        from: &ObjectId,
        to: &ObjectId,
        admit: impl Fn(&VerifiedWalkablePassage) -> PassageAdmission,
    ) -> Result<Vec<&VerifiedWalkablePassage>, WalkabilityError> {
        let (starts, goals) = self.endpoints(from, to)?;
        let reached = self.reach(starts, |edge| self.usable(edge, true, &admit));
        if goals.iter().any(|goal| reached[*goal]) {
            return Ok(Vec::new());
        }
        // Regions the goal reaches, ignoring widths and admission, without
        // passing through the reached side: a block behind another
        // reached region is not this goal's.
        let mut leads_to_goal = vec![false; self.regions.len()];
        let mut queue: VecDeque<usize> = goals.iter().copied().collect();
        for goal in goals {
            leads_to_goal[*goal] = true;
        }
        while let Some(node) = queue.pop_front() {
            for (next, _) in &self.beside[node] {
                if !reached[*next] && !leads_to_goal[*next] {
                    leads_to_goal[*next] = true;
                    queue.push_back(*next);
                }
            }
        }
        Ok(self
            .passages
            .iter()
            .zip(&self.ends)
            .filter(|(_, (a, b))| {
                reached[*a] && !reached[*b] && leads_to_goal[*b]
                    || reached[*b] && !reached[*a] && leads_to_goal[*a]
            })
            .map(|(edge, _)| edge)
            .collect())
    }
    fn endpoints(
        &self,
        from: &ObjectId,
        to: &ObjectId,
    ) -> Result<(&[usize], &[usize]), WalkabilityError> {
        let starts = self
            .object_regions
            .get(from)
            .ok_or(WalkabilityError::ObjectUnavailable)?;
        let goals = self
            .object_regions
            .get(to)
            .ok_or(WalkabilityError::ObjectUnavailable)?;
        Ok((starts, goals))
    }
    /// Whether `edge` belongs to the possible or the definite graph.
    fn usable(
        &self,
        edge: &VerifiedWalkablePassage,
        possible: bool,
        admit: &impl Fn(&VerifiedWalkablePassage) -> PassageAdmission,
    ) -> bool {
        let minimum = self.request.minimum_width;
        if possible {
            edge.clear_width.upper_metres() >= minimum && admit(edge) != PassageAdmission::Refused
        } else {
            edge.clear_width.lower_metres() >= minimum && admit(edge) == PassageAdmission::Admitted
        }
    }
    /// Per region, whether passages `keep` keeps lead to it from `starts`.
    fn reach(
        &self,
        starts: &[usize],
        keep: impl Fn(&VerifiedWalkablePassage) -> bool,
    ) -> Vec<bool> {
        let mut seen = vec![false; self.regions.len()];
        let mut queue: VecDeque<usize> = starts.iter().copied().collect();
        for start in starts {
            seen[*start] = true;
        }
        while let Some(node) = queue.pop_front() {
            for (next, passage) in &self.beside[node] {
                if !seen[*next] && keep(&self.passages[*passage]) {
                    seen[*next] = true;
                    queue.push_back(*next);
                }
            }
        }
        seen
    }
    /// The regions of a route through passages `keep` keeps with the fewest
    /// of them, the first such by its regions' order.
    fn path(
        &self,
        starts: &[usize],
        goals: &[usize],
        keep: impl Fn(&VerifiedWalkablePassage) -> bool,
    ) -> Option<Vec<WalkabilityRegionId>> {
        let mut parent: Vec<Option<Option<usize>>> = vec![None; self.regions.len()];
        let mut queue: VecDeque<usize> = starts.iter().copied().collect();
        for start in starts {
            parent[*start] = Some(None);
        }
        while let Some(node) = queue.pop_front() {
            if goals.contains(&node) {
                let mut path = vec![self.regions[node].id.clone()];
                let mut cursor = node;
                while let Some(Some(previous)) = parent[cursor] {
                    path.push(self.regions[previous].id.clone());
                    cursor = previous;
                }
                path.reverse();
                return Some(path);
            }
            for (next, passage) in &self.beside[node] {
                if parent[*next].is_none() && keep(&self.passages[*passage]) {
                    parent[*next] = Some(Some(node));
                    queue.push_back(*next);
                }
            }
        }
        None
    }
}
/// A rule's judgement of one passage, on top of its width (see
/// [`WalkabilitySnapshot::route_between_admitting`]).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PassageAdmission {
    /// The rule accepts the passage.
    Admitted,
    /// The rule cannot decide: the passage stays possible, never definite.
    Undecided,
    /// The rule rejects the passage: it is in neither graph.
    Refused,
}
#[derive(Clone, Debug, PartialEq)]
pub enum WalkabilityRouteOutcome {
    Reachable(Vec<WalkabilityRegionId>),
    Unreachable,
    Indeterminate,
}
pub trait WalkabilityService: Send + Sync {
    /// What the service measures from beside its requests, for a run that
    /// keeps measurements for the next revision of its model
    /// ([`crate::KeptMeasurements`], #409). None unless the service states
    /// it: it is then asked again in every run.
    // gate: reads
    fn content(&self) -> Option<&dyn crate::MeasuredContent> {
        None
    }
    // gate: measures length
    fn snapshot(
        &self,
        request: &WalkabilityRequest,
    ) -> Result<WalkabilitySnapshot, WalkabilityError>;
}
#[derive(Clone)]
pub struct WalkabilityServiceHandle(Arc<dyn WalkabilityService>);
impl WalkabilityServiceHandle {
    pub fn new(service: Arc<dyn WalkabilityService>) -> Self {
        Self(service)
    }
    pub fn snapshot(
        &self,
        request: &WalkabilityRequest,
    ) -> Result<WalkabilitySnapshot, WalkabilityError> {
        let snapshot = crate::revision::kept(
            ("walkability", "snapshot"),
            self.0.content(),
            request,
            || self.0.snapshot(request),
        )?;
        if snapshot.request() != request {
            return Err(WalkabilityError::ResponseRequestMismatch);
        }
        Ok(snapshot)
    }
    pub fn register(self, services: &mut ServiceRegistry) -> Result<(), ServiceRegistryError> {
        services.register(self)
    }
}

crate::renamed::named! {
    struct VerifiedWalkablePassage { a, b, portal, connector, stretch, doubt, untried, step, clear_width, evidence }
    struct VerticalConnector { object, kind }
    enum WalkabilityError { InvalidMinimumWidth, InvalidRegionId, SelfPassage, InexactPassage, IncompleteEvidence, DuplicateRegion, UnknownRegion, DuplicatePassage, UnexpectedMappedObject, ForbiddenPortalPassage, ObjectUnavailable, ResponseRequestMismatch, ConflictingConnector, PortalConnectorPassage, ForbiddenConnectorPassage, InvalidStatedClearWidth, ConflictingSweptDoors, InvalidTolerance, InvalidStretch, InvalidStep, Unavailable(value) }
    struct WalkabilityRegion { id, objects }
    struct WalkabilityRegionId(inner)
    struct WalkabilityRequest { surfaces, entrances, obstacles, minimum_width, elevation_band, traverse_verified_portals, include_motion_envelopes, connectors, stated_clear_widths, swept, obstruction_depth, surface_gap, surface_step }
    struct WalkabilitySnapshot { request, regions, passages, object_regions, ends, beside, evidence, possible_obstacles, undecided_surfaces }
    struct WalkableRise { surfaces, height }
    struct WalkableStretch { surface, limit, at, obstacles, headroom }
}

crate::renamed::nameless! {
    enum StretchLimit { Narrow, Obstructed, Low }
    enum VerticalConnectorKind { Lift, Ramp, Stair }
}
