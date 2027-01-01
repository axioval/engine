//! Source-neutral proximity evidence between two model objects.
//!
//! ADR 0004: the service measures how close two bodies come and how deeply
//! they overlap; whether that is a clash, a clearance shortfall or an
//! acceptable joint is decided by a capability against declared tolerances.
//!
//! Two properties of the measurement are carried explicitly rather than
//! folded into one number:
//!
//! - **Fidelity.** A mesh of a curved part is a tessellation. Its chords cut
//!   inside the true surface, so a separation measured on it can be wrong by up
//!   to the chord deviation of each participant. Such evidence is marked
//!   approximate and carries that deviation, so a policy can widen its
//!   comparison instead of trusting a number the geometry cannot support.
//! - **Penetration is witnessed, not computed.** Zero separation does not say
//!   whether two bodies touch or interpenetrate. The adapter reports the
//!   deepest point it found inside the other body. That is a lower bound on
//!   the true depth. Only a closed solid has an inside; a surface entering a
//!   solid is measured against the solid, and two open surfaces, which share
//!   no volume, report `None`.
//! - **Shape comparisons are intervals.** The extent of the intersection
//!   along each axis ([`OverlapExtents`]) and the Hausdorff distance between
//!   the two surfaces are reported as [`LengthInterval`]s the true values lie
//!   in, so a policy judging them against a tolerance can tell a certain
//!   answer from an open one.
//! - **Volumes are certified intervals.** The volume two closed bodies share
//!   and each body's own volume ([`IntersectionVolume`]) are
//!   [`VolumeInterval`]s sure to contain the true values, never a point
//!   estimate.
//!
//! - **Extents along the bodies' own axes.** World axes misjudge a wall at
//!   an angle: a slab edge sunk 10 mm into it reaches far along x and y. An
//!   [`OverlapAlongRequest`] names the directions to measure along (such as
//!   each body's placement axes), and [`OverlapAlongEvidence`] answers the
//!   intersection's extent along each as a [`LengthInterval`].
//!
//! A second question rides on the same service: how far a body lies from
//! one class of another body's faces ([`FaceDistanceRequest`]), signed by
//! whether the body lies inside the other. It is what cover and protrusion
//! checks measure.

use std::sync::Arc;

use axioval_ir::{Evidence, ObjectId, Witness, WitnessKind};

use crate::{
    ConvexPlanRegion, LengthInterval, LocalHeightRequest, LocalHeights, MetricDirection, PointBox,
    SignedDistanceInterval,
};

/// How far a witness pair's distance may differ from the value it
/// witnesses, beyond the two points' own deviations: a micrometre, above
/// the rounding of building coordinates and of the tolerance below which an
/// adapter takes two surfaces to meet, and far below any tolerance a rule
/// states.
pub const WITNESS_ROUNDING_METRES: f64 = 1e-6;

/// Whether `witness`'s two points lie as far apart as `value` metres, to
/// [`WITNESS_ROUNDING_METRES`] and the points' deviations.
fn witnesses(witness: &Witness, value: f64) -> bool {
    let (a, b) = (witness.point_a(), witness.point_b());
    let slack = WITNESS_ROUNDING_METRES + a.deviation_metres() + b.deviation_metres();
    (a.distance(&b) - value).abs() <= slack
}

/// Why a proximity measurement could not be produced.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ProximityError {
    /// The adapter holds no measurable geometry for an object.
    #[error("proximity measurement is unavailable for the requested object")]
    Unavailable,
    /// As [`Self::Unavailable`], with the cause: the object that has no
    /// measured body and why, or what of its mesh cannot be measured.
    #[error("{}", message!("proximity measurement is unavailable: {value}", value = _0))]
    Unmeasured(String),
    /// Both bodies are held, but the geometry kernel refused a measurement
    /// on them, for the reason given (the plan overlay refusing a
    /// footprint, say). Distinct from [`Self::Unavailable`] so a report
    /// tells a kernel refusal from a body that could not be read.
    #[error("{}", message!("the geometry kernel refused the measurement: {value}", value = _0))]
    Refused(&'static str),
    /// The object is declared to occupy no material, such as a storey or an
    /// opening. A fact about the object, not a failure to measure it: an
    /// object whose body could not be measured is [`Self::Unmeasured`].
    #[error("the requested object occupies no material")]
    NoBody,
    /// Coordinates or measured quantities are non-finite, negative or incoherent.
    #[error("proximity measurement is not finite, non-negative and coherent")]
    InvalidMeasurement,
    /// The evidence's exactness disagrees with the measured geometry's fidelity.
    #[error("proximity evidence exactness must match geometry fidelity and be reviewable")]
    EvidenceFidelityMismatch,
    /// A body cannot be measured against itself.
    #[error("proximity of an object to itself is undefined")]
    SameObject,
    /// The request's projection is not measured by this method or service.
    #[error("the requested proximity projection is not supported")]
    UnsupportedProjection,
    /// The measurement takes more steps than the caller allows it
    /// ([`ProximityService::measure_distance_within`]), counted in work and
    /// never in time.
    #[error("{}", message!("the distance was not measured within a budget of {budget} steps", budget))]
    OverBudget {
        /// The steps allowed.
        budget: u64,
    },
}

/// An axis-aligned box in canonical metres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds3 {
    min: [f64; 3],
    max: [f64; 3],
}

impl Bounds3 {
    /// Creates a box, rejecting non-finite or inverted extents.
    pub fn try_new(min: [f64; 3], max: [f64; 3]) -> Result<Self, ProximityError> {
        let coherent = (0..3)
            .all(|axis| min[axis].is_finite() && max[axis].is_finite() && min[axis] <= max[axis]);
        if !coherent {
            return Err(ProximityError::InvalidMeasurement);
        }
        Ok(Self { min, max })
    }
    pub fn min(&self) -> [f64; 3] {
        self.min
    }
    pub fn max(&self) -> [f64; 3] {
        self.max
    }
    /// The box grown by `margin` metres on every side.
    #[must_use]
    pub fn expanded(&self, margin: f64) -> Self {
        Self {
            min: self.min.map(|value| value - margin),
            max: self.max.map(|value| value + margin),
        }
    }
    /// Euclidean distance between the two boxes; zero when they meet.
    ///
    /// A lower bound on the separation of anything the boxes enclose, which
    /// is what makes it safe to discard pairs by it.
    pub fn gap(&self, other: &Self) -> f64 {
        (0..3)
            .map(|axis| {
                let gap = (other.min[axis] - self.max[axis])
                    .max(self.min[axis] - other.max[axis])
                    .max(0.0);
                gap * gap
            })
            .sum::<f64>()
            .sqrt()
    }
}

/// How faithfully the measured geometry represents an object's true shape.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum GeometryFidelity {
    /// The mesh is the shape: every face of the object is planar.
    Exact,
    /// The mesh approximates curved faces: no point of the true surface lies
    /// farther than `chord_deviation_metres` from the mesh, and no point of
    /// the mesh farther from the true surface. A host declares a mesh only
    /// where both hold (#413), since every measurement is widened by the
    /// deviation.
    Tessellated { chord_deviation_metres: f64 },
}

impl GeometryFidelity {
    /// A tessellation with a declared chord deviation.
    pub fn tessellated(chord_deviation_metres: f64) -> Result<Self, ProximityError> {
        if !chord_deviation_metres.is_finite() || chord_deviation_metres < 0.0 {
            return Err(ProximityError::InvalidMeasurement);
        }
        Ok(Self::Tessellated {
            chord_deviation_metres,
        })
    }
    /// Whether measurements on this geometry are exact.
    pub fn is_exact(&self) -> bool {
        matches!(self, Self::Exact)
    }
    /// How far the true surface and the measured mesh may lie from each other.
    pub fn deviation_metres(&self) -> f64 {
        match self {
            Self::Exact => 0.0,
            Self::Tessellated {
                chord_deviation_metres,
            } => *chord_deviation_metres,
        }
    }
    /// Fidelity of a measurement taken between two bodies.
    ///
    /// Deviations add: each body's true surface may sit its own deviation away
    /// from its mesh, in the direction that shortens or lengthens the gap.
    #[must_use]
    pub fn combined(self, other: Self) -> Self {
        if self.is_exact() && other.is_exact() {
            Self::Exact
        } else {
            Self::Tessellated {
                chord_deviation_metres: self.deviation_metres() + other.deviation_metres(),
            }
        }
    }
}

/// An object's axis-aligned extent, for broad-phase candidate search.
#[derive(Clone, Debug, PartialEq)]
pub struct ObjectBounds {
    object: ObjectId,
    bounds: Bounds3,
    fidelity: GeometryFidelity,
}

impl ObjectBounds {
    pub fn try_new(
        object: ObjectId,
        bounds: Bounds3,
        fidelity: GeometryFidelity,
    ) -> Result<Self, ProximityError> {
        // Re-validate: `Tessellated` is constructible directly.
        let deviation = fidelity.deviation_metres();
        if !deviation.is_finite() || deviation < 0.0 {
            return Err(ProximityError::InvalidMeasurement);
        }
        Ok(Self {
            object,
            bounds,
            fidelity,
        })
    }
    pub fn object(&self) -> &ObjectId {
        &self.object
    }
    /// The extent of the measured mesh.
    pub fn bounds(&self) -> Bounds3 {
        self.bounds
    }
    pub fn fidelity(&self) -> GeometryFidelity {
        self.fidelity
    }
    /// A box guaranteed to enclose the true body, mesh extent grown by the
    /// chord deviation. A tessellated cylinder's true surface bulges past its
    /// mesh, so the mesh box alone could discard a pair that really clashes.
    pub fn enclosing(&self) -> Bounds3 {
        self.bounds.expanded(self.fidelity.deviation_metres())
    }
}

/// The direction in which a distance between two bodies is measured.
///
/// No projection's distance bounds another's from below, so the broad phase
/// prunes each by its own box gap ([`crate::projected_candidate_pairs`]).
#[derive(Clone, Copy, Debug)]
pub enum ProximityProjection {
    /// Shortest distance between the two surfaces in space; also for a body
    /// inside another, which [`Enclosure`] states beside it.
    Minimum3d,
    /// Plan distance between the two footprints: zero when they meet in plan.
    Horizontal,
    /// Gap between the two bodies' vertical extents (bottom to top), for
    /// bodies above or below one another. The bodies are related when their
    /// footprints overlap with positive area or, with a positive
    /// `footprint_offset_metres`, when the counterpart's footprint comes
    /// closer than the offset to the subject's (the subject's footprint grown
    /// by the offset), and when the counterpart lies in `direction` from the
    /// subject. Unrelated bodies have no distance in this projection.
    ///
    /// `surfaces` other than [`VerticalSurfaces::Extents`] measure between
    /// two chosen surfaces instead (see [`VerticalSurfaces`]).
    Vertical {
        footprint_offset_metres: f64,
        direction: VerticalDirection,
        surfaces: VerticalSurfaces,
    },
    /// Whether the footprints overlap with positive area: distance zero when
    /// they do, none when they do not.
    PlanOverlap,
}

/// Where the counterpart of a [`ProximityProjection::Vertical`] distance must
/// lie relative to the subject.
///
/// Compare the two vertical extents (bottom to top) end by end. A counterpart
/// lies **above** the subject unless it lies lower at both ends (its top
/// below the subject's top and its bottom below the subject's bottom), and
/// **below** unless it lies higher at both ends. A counterpart overlapping
/// the subject in height is therefore above, below or both at distance zero:
/// a pendant reaching down past a sprinkler's top is above it, a riser
/// passing the sprinkler is both. Every counterpart is above or below, so the
/// `Either` distance is the lesser of the two.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum VerticalDirection {
    /// Above or below: the gap between the two extents.
    Either,
    /// The counterpart lies above: the gap from the subject's top up to the
    /// counterpart's bottom, zero when the extents overlap.
    Above,
    /// The counterpart lies below: the gap from the subject's bottom down to
    /// the counterpart's top, zero when the extents overlap.
    Below,
}

/// Which surfaces a [`ProximityProjection::Vertical`] distance runs between.
///
/// A subject surface is a level: the subject's highest point (`Top`) or its
/// lowest (`Bottom`). A counterpart's `Top` and `Bottom` are levels too, and
/// the distance is the difference of the two levels in `direction`: a
/// counterpart level on the other side of the subject's is unrelated
/// (`Either` takes the absolute difference); the footprints must be related
/// as for [`Self::Extents`]. `Nearest` is the counterpart's surface directly
/// over or under the subject's footprint (the plan part of it overlapping
/// the footprint with positive area) nearest to the subject's level in
/// `direction`: a sprinkler's top to the underside of a sloped slab right
/// above it, not to the slab's lowest point elsewhere. A counterpart with no
/// such surface in that direction is unrelated. `Nearest` needs a footprint
/// offset of zero.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum VerticalSurfaces {
    /// The gap between the two vertical extents, zero when they overlap.
    #[default]
    Extents,
    /// From a level of the subject to a surface of the counterpart.
    Between {
        subject: SubjectSurface,
        counterpart: CounterpartSurface,
    },
}

/// The subject's level a [`VerticalSurfaces::Between`] distance starts at.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SubjectSurface {
    Top,
    Bottom,
}

/// The counterpart's surface a [`VerticalSurfaces::Between`] distance ends at.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CounterpartSurface {
    Top,
    Bottom,
    /// The nearest surface overlapping the subject's footprint in plan.
    Nearest,
}

impl SubjectSurface {
    /// The surface's spelling in rule parameters, evidence and messages.
    pub fn name(self) -> &'static str {
        match self {
            Self::Top => "top",
            Self::Bottom => "bottom",
        }
    }
}

impl CounterpartSurface {
    /// The surface's spelling in rule parameters, evidence and messages.
    pub fn name(self) -> &'static str {
        match self {
            Self::Top => "top",
            Self::Bottom => "bottom",
            Self::Nearest => "nearest",
        }
    }
}

impl VerticalDirection {
    /// The direction's spelling in rule parameters, evidence and messages.
    pub fn name(self) -> &'static str {
        match self {
            Self::Either => "either",
            Self::Above => "above",
            Self::Below => "below",
        }
    }
}

impl ProximityProjection {
    /// Whether the projection's offset is finite and non-negative.
    fn is_valid(&self) -> bool {
        match self {
            Self::Vertical {
                footprint_offset_metres,
                surfaces,
                ..
            } => {
                let nearest = matches!(
                    surfaces,
                    VerticalSurfaces::Between {
                        counterpart: CounterpartSurface::Nearest,
                        ..
                    }
                );
                footprint_offset_metres.is_finite()
                    && *footprint_offset_metres >= 0.0
                    && !(nearest && *footprint_offset_metres > 0.0)
            }
            _ => true,
        }
    }
    /// Whether a pair may have no distance at all in this projection.
    pub fn may_be_unrelated(&self) -> bool {
        matches!(self, Self::Vertical { .. } | Self::PlanOverlap)
    }
    /// The projection's spelling in evidence locators and messages.
    pub fn name(&self) -> &'static str {
        match self {
            Self::Minimum3d => "minimum_3d",
            Self::Horizontal => "horizontal",
            Self::Vertical { .. } => "vertical",
            Self::PlanOverlap => "plan_overlap",
        }
    }
    fn key(&self) -> (u8, f64, VerticalDirection, VerticalSurfaces) {
        let none = (VerticalDirection::Either, VerticalSurfaces::Extents);
        match self {
            Self::Minimum3d => (0, 0.0, none.0, none.1),
            Self::Horizontal => (1, 0.0, none.0, none.1),
            Self::Vertical {
                footprint_offset_metres,
                direction,
                surfaces,
            } => (2, *footprint_offset_metres, *direction, *surfaces),
            Self::PlanOverlap => (3, 0.0, none.0, none.1),
        }
    }
}

impl PartialEq for ProximityProjection {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == std::cmp::Ordering::Equal
    }
}
impl Eq for ProximityProjection {}
impl PartialOrd for ProximityProjection {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for ProximityProjection {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        let (a, a_offset, a_direction, a_surfaces) = self.key();
        let (b, b_offset, b_direction, b_surfaces) = other.key();
        a.cmp(&b)
            .then_with(|| a_offset.total_cmp(&b_offset))
            .then_with(|| a_direction.cmp(&b_direction))
            .then_with(|| a_surfaces.cmp(&b_surfaces))
    }
}

/// A request to measure the proximity of two distinct objects.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct ProximityRequest {
    subject: ObjectId,
    counterpart: ObjectId,
    projection: ProximityProjection,
    plan_overlap: bool,
    /// The bits of the limit in metres, finite and not negative, so that
    /// they order as the limits do.
    penetration_limit: Option<u64>,
}

impl ProximityRequest {
    /// A request in space ([`ProximityProjection::Minimum3d`]).
    pub fn try_new(subject: ObjectId, counterpart: ObjectId) -> Result<Self, ProximityError> {
        Self::projected(subject, counterpart, ProximityProjection::Minimum3d)
    }
    /// A request measured in `projection`; a vertical offset must be finite
    /// and non-negative.
    pub fn projected(
        subject: ObjectId,
        counterpart: ObjectId,
        projection: ProximityProjection,
    ) -> Result<Self, ProximityError> {
        if subject == counterpart {
            return Err(ProximityError::SameObject);
        }
        if !projection.is_valid() {
            return Err(ProximityError::InvalidMeasurement);
        }
        Ok(Self {
            subject,
            counterpart,
            projection,
            plan_overlap: false,
            penetration_limit: None,
        })
    }
    /// The same request, asking also for the plan overlap of the two
    /// footprints ([`ProximityEvidence::plan_overlap_square_metres`]).
    /// Unasked, a service leaves it unmeasured (`None`): it costs a polygon
    /// overlay per pair, and no separation, penetration or containment
    /// rests on it.
    #[must_use]
    pub fn with_plan_overlap(self) -> Self {
        Self {
            plan_overlap: true,
            ..self
        }
    }
    /// The same request, asking also to show whether the bodies reach into
    /// one another by more than `metres`
    /// ([`ProximityEvidence::penetration_upper_metres`], #572). The witnessed
    /// depth says only how deep they surely do; a proof that nothing lies
    /// deeper costs, so it is made against the one limit asked, and only where
    /// no cheaper bound is within it. A limit that is not finite or negative
    /// asks nothing.
    #[must_use]
    pub fn with_penetration_limit(self, metres: f64) -> Self {
        Self {
            penetration_limit: (metres.is_finite() && metres >= 0.0)
                .then(|| metres.abs().to_bits()),
            ..self
        }
    }
    /// The depth the request asks to be bounded against, in metres
    /// ([`Self::with_penetration_limit`]).
    pub fn penetration_limit(&self) -> Option<f64> {
        self.penetration_limit.map(f64::from_bits)
    }
    /// Whether the request asks for the plan overlap ([`Self::with_plan_overlap`]).
    pub fn asks_plan_overlap(&self) -> bool {
        self.plan_overlap
    }
    pub fn subject(&self) -> &ObjectId {
        &self.subject
    }
    pub fn counterpart(&self) -> &ObjectId {
        &self.counterpart
    }
    pub fn projection(&self) -> ProximityProjection {
        self.projection
    }
}

/// How far the intersection of two bodies reaches along each world axis.
///
/// Each axis carries a [`LengthInterval`]: the extent of the intersection's
/// axis-aligned box along it. The lower bound is witnessed (points found in
/// both bodies), the upper bound proven (the bodies' boxes overlap no
/// further), so exact geometry need not report a point. An empty
/// intersection has zero extent on every axis.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OverlapExtents {
    axes: [LengthInterval; 3],
}

impl OverlapExtents {
    /// The extents along x, y and z.
    #[must_use]
    pub fn new(x: LengthInterval, y: LengthInterval, z: LengthInterval) -> Self {
        Self { axes: [x, y, z] }
    }
    pub fn x(&self) -> LengthInterval {
        self.axes[0]
    }
    pub fn y(&self) -> LengthInterval {
        self.axes[1]
    }
    pub fn z(&self) -> LengthInterval {
        self.axes[2]
    }
    /// The lesser of the x and y extents: how far the intersection reaches in
    /// plan along its narrower axis.
    pub fn horizontal(&self) -> LengthInterval {
        let (x, y) = (self.axes[0], self.axes[1]);
        LengthInterval::try_new(
            x.lower_metres().min(y.lower_metres()),
            x.upper_metres().min(y.upper_metres()),
        )
        .unwrap_or_else(|_| unreachable!("the lesser of two intervals is an interval"))
    }
    /// The z extent.
    pub fn vertical(&self) -> LengthInterval {
        self.axes[2]
    }
    fn is_empty(&self) -> bool {
        self.axes.iter().all(|axis| axis.lower_metres() == 0.0)
    }
}

/// A request for the extents of two bodies' intersection along stated
/// directions, such as each body's own placement axes.
#[derive(Clone, Debug, PartialEq)]
pub struct OverlapAlongRequest {
    subject: ObjectId,
    counterpart: ObjectId,
    directions: Vec<MetricDirection>,
}

impl OverlapAlongRequest {
    /// The most directions one request may name: two bodies' three axes.
    pub const MAX_DIRECTIONS: usize = 6;

    /// Refuses one object measured against itself, and no directions or
    /// more than [`Self::MAX_DIRECTIONS`].
    pub fn try_new(
        subject: ObjectId,
        counterpart: ObjectId,
        directions: Vec<MetricDirection>,
    ) -> Result<Self, ProximityError> {
        if subject == counterpart {
            return Err(ProximityError::SameObject);
        }
        if directions.is_empty() || directions.len() > Self::MAX_DIRECTIONS {
            return Err(ProximityError::InvalidMeasurement);
        }
        Ok(Self {
            subject,
            counterpart,
            directions,
        })
    }
    pub fn subject(&self) -> &ObjectId {
        &self.subject
    }
    pub fn counterpart(&self) -> &ObjectId {
        &self.counterpart
    }
    /// The unit directions to measure along, in request order.
    pub fn directions(&self) -> &[MetricDirection] {
        &self.directions
    }
}

/// How far two bodies' intersection reaches along each direction of an
/// [`OverlapAlongRequest`].
///
/// Each extent is a [`LengthInterval`] as for [`OverlapExtents`]: its lower
/// bound witnessed (points found in both bodies), its upper bound proven
/// (the bodies' own extents along the direction overlap no further). An
/// empty intersection has zero extent along every direction. The evidence
/// is exact exactly when the geometry is.
#[derive(Clone, Debug, PartialEq)]
pub struct OverlapAlongEvidence {
    request: OverlapAlongRequest,
    extents: Vec<LengthInterval>,
    fidelity: GeometryFidelity,
    evidence: Evidence,
}

impl OverlapAlongEvidence {
    /// Refuses one extent too many or too few, and evidence whose
    /// exactness does not match the geometry.
    pub fn try_new(
        request: OverlapAlongRequest,
        extents: Vec<LengthInterval>,
        fidelity: GeometryFidelity,
        evidence: Evidence,
    ) -> Result<Self, ProximityError> {
        if extents.len() != request.directions.len() {
            return Err(ProximityError::InvalidMeasurement);
        }
        if evidence.exact != fidelity.is_exact() || evidence.locator.trim().is_empty() {
            return Err(ProximityError::EvidenceFidelityMismatch);
        }
        Ok(Self {
            request,
            extents,
            fidelity,
            evidence,
        })
    }
    pub fn request(&self) -> &OverlapAlongRequest {
        &self.request
    }
    /// The extent along each requested direction, in request order.
    pub fn extents(&self) -> &[LengthInterval] {
        &self.extents
    }
    pub fn fidelity(&self) -> GeometryFidelity {
        self.fidelity
    }
    pub fn evidence(&self) -> &Evidence {
        &self.evidence
    }
}

/// One body, or a part of it, lying inside the other without their
/// surfaces meeting.
///
/// Inside is inside the material: a body in the cavity of another, or in
/// the room a ring of walls encloses, is apart from it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BodyContainment {
    /// The whole subject lies inside the counterpart.
    SubjectInsideCounterpart,
    /// The whole counterpart lies inside the subject.
    CounterpartInsideSubject,
    /// The subject's surface has several pieces apart from one another (a
    /// body of several items), and some of them, not all, lie inside the
    /// counterpart.
    SubjectPartInsideCounterpart,
    /// Some pieces of the counterpart's surface, not all, lie inside the
    /// subject.
    CounterpartPartInsideSubject,
}

impl BodyContainment {
    /// Whether the whole of one body lies inside the other, not a part.
    #[must_use]
    pub fn is_whole(self) -> bool {
        matches!(
            self,
            Self::SubjectInsideCounterpart | Self::CounterpartInsideSubject
        )
    }
    /// Whether it is the subject, or a part of it, that lies inside the
    /// counterpart, not the other way round.
    #[must_use]
    pub fn of_subject(self) -> bool {
        matches!(
            self,
            Self::SubjectInsideCounterpart | Self::SubjectPartInsideCounterpart
        )
    }
}

/// Whether either of two bodies lies inside the other, beside the distance
/// between their surfaces ([`ProjectedDistanceEvidence::enclosure`], #542).
///
/// A distance in space is measured between surfaces, so a body deep inside
/// another is as far from it as from its surface. Between two solids that
/// is no distance: they share material. Which reading a check needs depends
/// on what the objects are (a device is so far from the walls of the room
/// it stands in, and not at all from the wall it is built into), so the
/// measurement states both and the policy chooses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Enclosure {
    /// Neither body, nor a part of either, lies inside the other clear of
    /// its surface. The surface distance is also the distance between the
    /// bodies taken as solids; bodies whose surfaces meet or cross are at
    /// zero either way.
    Outside,
    /// One body, or a part of it, surely lies inside the other: taken as
    /// solids they are zero apart.
    Inside(BodyContainment),
    /// Whether either lies inside the other could not be told, for the
    /// reason given: taken as solids they are zero or the surface distance
    /// apart.
    Undecided(&'static str),
}

impl Enclosure {
    /// What evidence of a distance in space says until its service states
    /// more: a service that does not look for an enclosing body has not
    /// shown that there is none.
    pub const UNSTATED: Self = Self::Undecided("the service does not say");
}

/// Bounds on a volume in cubic metres: finite, non-negative, and sure to
/// contain the true value.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VolumeInterval {
    lower_cubic_metres: f64,
    upper_cubic_metres: f64,
}

impl VolumeInterval {
    /// Validates inclusive lower and upper bounds.
    pub fn try_new(
        lower_cubic_metres: f64,
        upper_cubic_metres: f64,
    ) -> Result<Self, ProximityError> {
        let valid = |value: f64| value.is_finite() && value >= 0.0;
        if !valid(lower_cubic_metres)
            || !valid(upper_cubic_metres)
            || lower_cubic_metres > upper_cubic_metres
        {
            return Err(ProximityError::InvalidMeasurement);
        }
        Ok(Self {
            lower_cubic_metres,
            upper_cubic_metres,
        })
    }
    /// A volume known exactly.
    pub fn exact(cubic_metres: f64) -> Result<Self, ProximityError> {
        Self::try_new(cubic_metres, cubic_metres)
    }
    pub fn lower_cubic_metres(&self) -> f64 {
        self.lower_cubic_metres
    }
    pub fn upper_cubic_metres(&self) -> f64 {
        self.upper_cubic_metres
    }
    /// Whether the interval proves one value.
    #[allow(clippy::float_cmp)]
    pub fn is_exact(&self) -> bool {
        self.lower_cubic_metres == self.upper_cubic_metres
    }
    /// `(lower, upper)` bounds on this volume's share of `whole`, for a
    /// part that lies within the whole: outward rounded and clamped to
    /// `[0, 1]`, so the true share always lies inside.
    pub fn share_of(self, whole: Self) -> (f64, f64) {
        let lower = if whole.upper_cubic_metres > 0.0 {
            (self.lower_cubic_metres / whole.upper_cubic_metres).next_down()
        } else {
            0.0
        };
        let upper = if whole.lower_cubic_metres > 0.0 {
            (self.upper_cubic_metres / whole.lower_cubic_metres).next_up()
        } else {
            1.0
        };
        let upper = upper.clamp(0.0, 1.0);
        (lower.clamp(0.0, upper), upper)
    }
}

/// The volume two closed bodies share, with each body's own volume.
///
/// Every value is a certified [`VolumeInterval`]. The shared volume cannot
/// exceed either body's, so bounds claiming it must are refused.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IntersectionVolume {
    shared: VolumeInterval,
    subject: VolumeInterval,
    counterpart: VolumeInterval,
    subject_outside: Option<VolumeInterval>,
    counterpart_outside: Option<VolumeInterval>,
}

impl IntersectionVolume {
    /// The shared volume and the volumes of the request's subject and
    /// counterpart.
    pub fn try_new(
        shared: VolumeInterval,
        subject: VolumeInterval,
        counterpart: VolumeInterval,
    ) -> Result<Self, ProximityError> {
        let most = subject
            .upper_cubic_metres
            .min(counterpart.upper_cubic_metres);
        if shared.lower_cubic_metres > most {
            return Err(ProximityError::InvalidMeasurement);
        }
        Ok(Self {
            shared,
            subject,
            counterpart,
            subject_outside: None,
            counterpart_outside: None,
        })
    }
    /// Adds bounds on the volume of the subject that lies outside the
    /// counterpart.
    ///
    /// A body measured as the union of overlapping closed shells has no
    /// single enclosed volume, so its own volume is known only within wide
    /// bounds (at least its largest shell, at most their sum), and its
    /// shared volume as wide. What lies outside the other body is bounded
    /// shell by shell, and it bounds the share of the smaller body however
    /// wide the volumes are ([`Self::ratio_of_smaller`]).
    #[must_use]
    pub fn with_subject_outside(mut self, outside: VolumeInterval) -> Self {
        self.subject_outside = Some(outside);
        self
    }
    /// Adds bounds on the volume of the counterpart that lies outside the
    /// subject, as [`Self::with_subject_outside`] does the other way.
    #[must_use]
    pub fn with_counterpart_outside(mut self, outside: VolumeInterval) -> Self {
        self.counterpart_outside = Some(outside);
        self
    }
    /// The bounds [`Self::with_subject_outside`] added, if any.
    pub fn subject_outside(&self) -> Option<VolumeInterval> {
        self.subject_outside
    }
    /// The bounds [`Self::with_counterpart_outside`] added, if any.
    pub fn counterpart_outside(&self) -> Option<VolumeInterval> {
        self.counterpart_outside
    }
    /// The volume both bodies occupy.
    pub fn shared(&self) -> VolumeInterval {
        self.shared
    }
    /// The subject's own volume.
    pub fn subject(&self) -> VolumeInterval {
        self.subject
    }
    /// The counterpart's own volume.
    pub fn counterpart(&self) -> VolumeInterval {
        self.counterpart
    }
    /// The volume of the smaller body: the lesser of the two volumes.
    pub fn smaller(&self) -> VolumeInterval {
        VolumeInterval {
            lower_cubic_metres: self
                .subject
                .lower_cubic_metres
                .min(self.counterpart.lower_cubic_metres),
            upper_cubic_metres: self
                .subject
                .upper_cubic_metres
                .min(self.counterpart.upper_cubic_metres),
        }
    }
    /// `(lower, upper)` bounds on the shared volume's share of the smaller
    /// body, between zero and one: one when one body lies wholly in the
    /// other. Rounded outward, so the true ratio always lies inside.
    ///
    /// Bounds on the volume of one body outside the other
    /// ([`Self::with_subject_outside`]) narrow it. The shared volume is that
    /// body's volume less what lies outside, and the smaller body is no
    /// larger than either, so the share is at least one less the outside
    /// volume's upper bound over the smaller body's lower bound. Where that
    /// body is surely the smaller one, the share is exactly one less the
    /// outside volume over its own, so at most one less the outside
    /// volume's lower bound over its own upper bound.
    pub fn ratio_of_smaller(&self) -> (f64, f64) {
        let smaller = self.smaller();
        let (mut lower, mut upper) = self.shared.share_of(smaller);
        for (outside, own, other) in [
            (self.subject_outside, self.subject, self.counterpart),
            (self.counterpart_outside, self.counterpart, self.subject),
        ] {
            let Some(outside) = outside else {
                continue;
            };
            if smaller.lower_cubic_metres > 0.0 {
                let share = (outside.upper_cubic_metres / smaller.lower_cubic_metres).next_up();
                lower = lower.max((1.0 - share).next_down());
            }
            if own.upper_cubic_metres <= other.lower_cubic_metres && own.upper_cubic_metres > 0.0 {
                let share = (outside.lower_cubic_metres / own.upper_cubic_metres).next_down();
                upper = upper.min((1.0 - share).next_up());
            }
        }
        let upper = upper.clamp(0.0, 1.0);
        (lower.clamp(0.0, upper), upper)
    }
}

/// The certified volume one closed body encloses.
///
/// A tessellated body's volume is widened by the band its chord deviation
/// allows, so the interval always holds the true volume; only an exact mesh
/// may carry exact evidence.
#[derive(Clone, Debug, PartialEq)]
pub struct BodyVolume {
    object: ObjectId,
    volume: VolumeInterval,
    fidelity: GeometryFidelity,
    evidence: Evidence,
}

impl BodyVolume {
    /// The volume of `object`. Exact evidence needs exact geometry, and
    /// every piece of evidence needs a reviewable locator.
    pub fn try_new(
        object: ObjectId,
        volume: VolumeInterval,
        fidelity: GeometryFidelity,
        evidence: Evidence,
    ) -> Result<Self, ProximityError> {
        if evidence.exact && !fidelity.is_exact() || evidence.locator.trim().is_empty() {
            return Err(ProximityError::EvidenceFidelityMismatch);
        }
        Ok(Self {
            object,
            volume,
            fidelity,
            evidence,
        })
    }
    /// The measured object.
    pub fn object(&self) -> &ObjectId {
        &self.object
    }
    /// Bounds on the enclosed volume.
    pub fn volume(&self) -> VolumeInterval {
        self.volume
    }
    pub fn fidelity(&self) -> GeometryFidelity {
        self.fidelity
    }
    pub fn evidence(&self) -> &Evidence {
        &self.evidence
    }
}

/// The centre of the volume one closed body encloses: where its mass centres
/// if it is of one material.
#[derive(Clone, Debug, PartialEq)]
pub struct BodyCentre {
    object: ObjectId,
    point: [f64; 3],
    radius: f64,
    evidence: Evidence,
}

impl BodyCentre {
    /// The centre of `object`, no farther than `radius` metres from `point`.
    ///
    /// # Errors
    ///
    /// [`ProximityError::InvalidMeasurement`] for a value that is not finite or
    /// a negative radius, [`ProximityError::EvidenceFidelityMismatch`] for
    /// evidence without a locator.
    pub fn try_new(
        object: ObjectId,
        point: [f64; 3],
        radius: f64,
        evidence: Evidence,
    ) -> Result<Self, ProximityError> {
        if !point.iter().all(|value| value.is_finite()) || !radius.is_finite() || radius < 0.0 {
            return Err(ProximityError::InvalidMeasurement);
        }
        if evidence.locator.trim().is_empty() {
            return Err(ProximityError::EvidenceFidelityMismatch);
        }
        Ok(Self {
            object,
            point,
            radius,
            evidence,
        })
    }
    /// The measured object.
    #[must_use]
    pub fn object(&self) -> &ObjectId {
        &self.object
    }
    /// The centre, in canonical metres.
    #[must_use]
    pub fn point(&self) -> [f64; 3] {
        self.point
    }
    /// How far the true centre may lie from [`Self::point`], in metres.
    #[must_use]
    pub fn radius_metres(&self) -> f64 {
        self.radius
    }
    #[must_use]
    pub fn evidence(&self) -> &Evidence {
        &self.evidence
    }
}

/// An exact boundary a backend registered for an object, handed out beside
/// its surface ([`BodySurface::exact_boundary`]) so a service of another
/// session can measure its own exact boundary against it.
///
/// Opaque to the engine, which never names a geometry kernel's types: only
/// a backend that knows the boundary's type reads it
/// ([`Self::downcast_ref`]); any other measures the mesh or refuses. Two
/// handles are equal when they share one boundary.
#[derive(Clone)]
pub struct ExactBoundaryHandle(Arc<dyn std::any::Any + Send + Sync>);

impl ExactBoundaryHandle {
    /// Wraps a backend's boundary.
    pub fn new<T: std::any::Any + Send + Sync>(boundary: Arc<T>) -> Self {
        Self(boundary)
    }
    /// The boundary, when it is a `T`.
    #[must_use]
    pub fn downcast_ref<T: std::any::Any>(&self) -> Option<&T> {
        self.0.downcast_ref()
    }
}

impl std::fmt::Debug for ExactBoundaryHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ExactBoundaryHandle(..)")
    }
}

impl PartialEq for ExactBoundaryHandle {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::addr_eq(Arc::as_ptr(&self.0), Arc::as_ptr(&other.0))
    }
}

/// One object's measured surface: a triangle mesh in world metres, and the
/// object's exact boundary where its backend registered one.
///
/// What [`ProximityService::body_surface`] hands out so another service,
/// possibly of another session, can measure its own body against it
/// ([`SurfaceDistanceRequest`]). Positions are in the session's world
/// coordinates, so two sessions' surfaces compare where they stand.
#[derive(Clone, Debug, PartialEq)]
pub struct BodySurface {
    object: ObjectId,
    positions: Vec<[f64; 3]>,
    triangles: Vec<[u32; 3]>,
    fidelity: GeometryFidelity,
    exact_boundary: Option<ExactBoundaryHandle>,
}

impl BodySurface {
    /// The digest of the surface as it is measured against points: its mesh
    /// and how far that may lie from the body, whatever object has it. Taken
    /// anew for each call.
    pub(crate) fn shape_digest(&self) -> crate::ContentDigest {
        let mut hasher = crate::ContentHasher::default();
        hasher.number(self.positions.len() as u64);
        hasher.floats(self.positions.iter().flatten().copied());
        hasher.indices(self.triangles.iter().flatten().copied());
        hasher.shown(&(self.fidelity, self.exact_boundary.is_some()));
        hasher.finish()
    }

    /// The surface of `object`. Refuses a surface without triangles, a
    /// corner naming no position, a non-finite position, or an invalid
    /// chord deviation.
    pub fn try_new(
        object: ObjectId,
        positions: Vec<[f64; 3]>,
        triangles: Vec<[u32; 3]>,
        fidelity: GeometryFidelity,
    ) -> Result<Self, ProximityError> {
        let deviation = fidelity.deviation_metres();
        let coherent = !triangles.is_empty()
            && deviation.is_finite()
            && deviation >= 0.0
            && positions.iter().flatten().all(|value| value.is_finite())
            && triangles.iter().flatten().all(|corner| {
                usize::try_from(*corner).is_ok_and(|corner| corner < positions.len())
            });
        if !coherent {
            return Err(ProximityError::InvalidMeasurement);
        }
        Ok(Self {
            object,
            positions,
            triangles,
            fidelity,
            exact_boundary: None,
        })
    }
    /// The surface with the object's exact boundary, in the same world
    /// coordinates: the mesh may be a tessellation of it, the boundary is
    /// the body itself.
    #[must_use]
    pub fn with_exact_boundary(mut self, boundary: ExactBoundaryHandle) -> Self {
        self.exact_boundary = Some(boundary);
        self
    }
    /// The object's exact boundary, when its backend registered one.
    pub fn exact_boundary(&self) -> Option<&ExactBoundaryHandle> {
        self.exact_boundary.as_ref()
    }
    /// The object the surface bounds.
    pub fn object(&self) -> &ObjectId {
        &self.object
    }
    /// Vertex positions in world metres.
    pub fn positions(&self) -> &[[f64; 3]] {
        &self.positions
    }
    /// Triangles as three indices into [`Self::positions`].
    pub fn triangles(&self) -> &[[u32; 3]] {
        &self.triangles
    }
    /// How faithfully the mesh represents the object's true surface.
    pub fn fidelity(&self) -> GeometryFidelity {
        self.fidelity
    }
}

/// How far one body's surface lies from another's: the Hausdorff distance
/// between `subject` and the `counterpart` surface, refined to within
/// `accuracy_metres` where the backend can.
#[derive(Clone, Debug, PartialEq)]
pub struct SurfaceDistanceRequest {
    subject: ObjectId,
    counterpart: Arc<BodySurface>,
    accuracy_metres: f64,
}

impl SurfaceDistanceRequest {
    /// Measures `subject` against `counterpart`. Refuses a negative or
    /// non-finite accuracy, and a counterpart that is the subject's own
    /// surface.
    pub fn try_new(
        subject: ObjectId,
        counterpart: Arc<BodySurface>,
        accuracy_metres: f64,
    ) -> Result<Self, ProximityError> {
        if !accuracy_metres.is_finite() || accuracy_metres < 0.0 {
            return Err(ProximityError::InvalidMeasurement);
        }
        if counterpart.object() == &subject {
            return Err(ProximityError::SameObject);
        }
        Ok(Self {
            subject,
            counterpart,
            accuracy_metres,
        })
    }
    /// The object the service measures from its own geometry.
    pub fn subject(&self) -> &ObjectId {
        &self.subject
    }
    /// The surface it is measured against.
    pub fn counterpart(&self) -> &BodySurface {
        &self.counterpart
    }
    /// The interval width the request asks for; a backend may stop wider.
    pub fn accuracy_metres(&self) -> f64 {
        self.accuracy_metres
    }
}

/// A one-sided Hausdorff distance, `max over a in A of min over b in B of
/// |a - b|`, as an interval with its witness: `from`, a point of `A` at
/// least the lower bound from every point of `B`, and `to`, the nearest
/// point found to it on `B`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DirectedDistance {
    interval: LengthInterval,
    from: [f64; 3],
    to: [f64; 3],
}

impl DirectedDistance {
    /// Refuses a non-finite witness.
    pub fn try_new(
        interval: LengthInterval,
        from: [f64; 3],
        to: [f64; 3],
    ) -> Result<Self, ProximityError> {
        if !from.iter().chain(&to).all(|value| value.is_finite()) {
            return Err(ProximityError::InvalidMeasurement);
        }
        Ok(Self { interval, from, to })
    }
    /// Bounds on the distance.
    pub fn interval(&self) -> LengthInterval {
        self.interval
    }
    /// The witness on the side measured from, in world metres.
    pub fn from(&self) -> [f64; 3] {
        self.from
    }
    /// Its nearest point found on the other side, in world metres.
    pub fn to(&self) -> [f64; 3] {
        self.to
    }
}

/// Which way a [`DirectedDistance`] runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SurfaceDirection {
    /// From the subject to the counterpart.
    FromSubject,
    /// From the counterpart to the subject.
    FromCounterpart,
}

/// What a [`SurfaceDistanceEvidence`] was measured between.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SurfaceBasis {
    /// The two exact meshes.
    Mesh,
    /// The two exact boundaries ([`BodySurface::exact_boundary`]), whatever
    /// the meshes' fidelity.
    ExactBoundary,
}

/// The certified Hausdorff distance between a subject's surface and a
/// counterpart surface.
///
/// Only exact surfaces are measured: two exact meshes, or two exact
/// boundaries ([`SurfaceBasis`]). A tessellation bounds how far its true
/// surface may lie from the mesh, not how far the mesh may lie from the true
/// surface, so no distance between tessellations is certified: mesh
/// evidence for a tessellated counterpart, boundary evidence for a
/// counterpart without an exact boundary, and evidence that is not exact
/// are refused.
#[derive(Clone, Debug, PartialEq)]
pub struct SurfaceDistanceEvidence {
    request: SurfaceDistanceRequest,
    forward: DirectedDistance,
    backward: DirectedDistance,
    evidence: Evidence,
    basis: SurfaceBasis,
}

impl SurfaceDistanceEvidence {
    /// Measured between the two meshes: `forward` runs from the subject to
    /// the counterpart, `backward` the other way. Refuses a tessellated
    /// counterpart and evidence that is not exact or has no reviewable
    /// locator.
    pub fn try_new(
        request: SurfaceDistanceRequest,
        forward: DirectedDistance,
        backward: DirectedDistance,
        evidence: Evidence,
    ) -> Result<Self, ProximityError> {
        Self::measured(SurfaceBasis::Mesh, request, (forward, backward), evidence)
    }
    /// Measured between the two exact boundaries, as [`Self::try_new`]
    /// otherwise. Refuses a counterpart without an exact boundary and
    /// evidence that is not exact or has no reviewable locator; the meshes'
    /// fidelity does not enter.
    pub fn try_from_boundaries(
        request: SurfaceDistanceRequest,
        forward: DirectedDistance,
        backward: DirectedDistance,
        evidence: Evidence,
    ) -> Result<Self, ProximityError> {
        Self::measured(
            SurfaceBasis::ExactBoundary,
            request,
            (forward, backward),
            evidence,
        )
    }
    fn measured(
        basis: SurfaceBasis,
        request: SurfaceDistanceRequest,
        (forward, backward): (DirectedDistance, DirectedDistance),
        evidence: Evidence,
    ) -> Result<Self, ProximityError> {
        let counterpart = request.counterpart();
        let certified = match basis {
            SurfaceBasis::Mesh => counterpart.fidelity().is_exact(),
            SurfaceBasis::ExactBoundary => counterpart.exact_boundary().is_some(),
        };
        if !evidence.exact || !certified || evidence.locator.trim().is_empty() {
            return Err(ProximityError::EvidenceFidelityMismatch);
        }
        Ok(Self {
            request,
            forward,
            backward,
            evidence,
            basis,
        })
    }
    pub fn request(&self) -> &SurfaceDistanceRequest {
        &self.request
    }
    /// What the distance was measured between.
    pub fn basis(&self) -> SurfaceBasis {
        self.basis
    }
    /// How far the subject strays from the counterpart.
    pub fn forward(&self) -> DirectedDistance {
        self.forward
    }
    /// How far the counterpart strays from the subject.
    pub fn backward(&self) -> DirectedDistance {
        self.backward
    }
    /// The two-sided distance, `max(forward, backward)`: each bound is the
    /// larger of the two sides'.
    pub fn distance(&self) -> LengthInterval {
        let (forward, backward) = (self.forward.interval, self.backward.interval);
        LengthInterval::try_new(
            forward.lower_metres().max(backward.lower_metres()),
            forward.upper_metres().max(backward.upper_metres()),
        )
        .unwrap_or(forward)
    }
    /// The witness of the two-sided distance: the side with the larger
    /// lower bound, the subject's on a tie.
    pub fn witness(&self) -> (SurfaceDirection, DirectedDistance) {
        if self.backward.interval.lower_metres() > self.forward.interval.lower_metres() {
            (SurfaceDirection::FromCounterpart, self.backward)
        } else {
            (SurfaceDirection::FromSubject, self.forward)
        }
    }
    pub fn evidence(&self) -> &Evidence {
        &self.evidence
    }
}

/// How close two bodies come and how far they overlap.
#[derive(Clone, Debug, PartialEq)]
pub struct ProximityEvidence {
    request: ProximityRequest,
    separation_metres: f64,
    penetration_metres: Option<f64>,
    penetration_bound: Option<f64>,
    plan_overlap_square_metres: Option<f64>,
    containment: Option<BodyContainment>,
    overlap_extents: Option<OverlapExtents>,
    hausdorff: Option<LengthInterval>,
    volume: Option<IntersectionVolume>,
    certified_separation: Option<LengthInterval>,
    fidelity: GeometryFidelity,
    evidence: Evidence,
}

impl ProximityEvidence {
    /// Rejects incoherent measurements and evidence whose exactness does not
    /// match the geometry it was measured on.
    ///
    /// - `separation_metres`: shortest distance between the two surfaces.
    /// - `penetration_metres`: depth of the deepest witnessed point of either
    ///   body inside the other; `None` when neither body is a closed solid.
    /// - `plan_overlap_square_metres`: area of the two footprints' overlap;
    ///   `None` when the service could not measure it or the request did
    ///   not ask for it ([`ProximityRequest::with_plan_overlap`]). No separation,
    ///   penetration or containment rests on it, so an unmeasured plan
    ///   overlap leaves them standing.
    pub fn try_new(
        request: ProximityRequest,
        separation_metres: f64,
        penetration_metres: Option<f64>,
        plan_overlap_square_metres: Option<f64>,
        containment: Option<BodyContainment>,
        fidelity: GeometryFidelity,
        evidence: Evidence,
    ) -> Result<Self, ProximityError> {
        let finite_non_negative = |v: f64| v.is_finite() && v >= 0.0;
        if !finite_non_negative(separation_metres)
            || plan_overlap_square_metres.is_some_and(|area| !finite_non_negative(area))
            || penetration_metres.is_some_and(|depth| !finite_non_negative(depth))
            || !finite_non_negative(fidelity.deviation_metres())
        {
            return Err(ProximityError::InvalidMeasurement);
        }
        // Disjoint bodies cannot share volume. BodyContainment is the one way to be
        // apart at the surface and overlapping in volume, and it needs an
        // inside, so it cannot be claimed without a penetration measurement.
        let separated = separation_metres > 0.0;
        if (separated && containment.is_none() && penetration_metres.is_some_and(|d| d > 0.0))
            || (containment.is_some() && (!separated || penetration_metres.is_none()))
        {
            return Err(ProximityError::InvalidMeasurement);
        }
        if evidence.exact != fidelity.is_exact() || evidence.locator.trim().is_empty() {
            return Err(ProximityError::EvidenceFidelityMismatch);
        }
        // A witness is checked against the measurement it witnesses, so it
        // is attached only through `with_witness`.
        if evidence.witness.is_some() {
            return Err(ProximityError::InvalidMeasurement);
        }
        // Penetration and containment are questions in space.
        if request.projection() != ProximityProjection::Minimum3d {
            return Err(ProximityError::UnsupportedProjection);
        }
        Ok(Self {
            request,
            separation_metres,
            penetration_metres,
            penetration_bound: None,
            plan_overlap_square_metres,
            containment,
            overlap_extents: None,
            hausdorff: None,
            volume: None,
            certified_separation: None,
            fidelity,
            evidence,
        })
    }

    /// Adds a certified interval on the separation of the true surfaces,
    /// measured on their exact boundaries rather than on the meshes.
    ///
    /// Both it and the fidelity's interval hold the true separation, so
    /// [`Self::separation_interval_metres`] becomes their intersection. An
    /// interval missing the fidelity's is refused: the two measurements
    /// cannot describe one pair of bodies. Attach it before the Hausdorff
    /// distance, which is checked against the separation.
    pub fn with_certified_separation(
        mut self,
        interval: LengthInterval,
    ) -> Result<Self, ProximityError> {
        let (lower, upper) = self.separation_interval_metres();
        let lower = lower.max(interval.lower_metres());
        let upper = upper.min(interval.upper_metres());
        if lower > upper {
            return Err(ProximityError::InvalidMeasurement);
        }
        self.certified_separation = Some(
            LengthInterval::try_new(lower, upper)
                .map_err(|_| ProximityError::InvalidMeasurement)?,
        );
        Ok(self)
    }

    /// Adds a depth no point the true bodies share lies deeper than, in
    /// metres.
    ///
    /// Refused without a witnessed depth (two open surfaces reach into
    /// nothing), or below it.
    pub fn with_penetration_bound(mut self, upper: f64) -> Result<Self, ProximityError> {
        if !upper.is_finite() || self.penetration_metres.is_none_or(|lower| upper < lower) {
            return Err(ProximityError::InvalidMeasurement);
        }
        self.penetration_bound = Some(upper);
        Ok(self)
    }

    /// Adds the extents of the bodies' intersection along each axis.
    ///
    /// Refused when no penetration was measured (two open surfaces share no
    /// volume), and when bodies apart at the surface and not contained in
    /// one another claim a non-empty intersection.
    pub fn with_overlap_extents(mut self, extents: OverlapExtents) -> Result<Self, ProximityError> {
        let disjoint = self.separation_metres > 0.0 && self.containment.is_none();
        if self.penetration_metres.is_none() || (disjoint && !extents.is_empty()) {
            return Err(ProximityError::InvalidMeasurement);
        }
        self.overlap_extents = Some(extents);
        Ok(self)
    }

    /// Adds the Hausdorff distance between the two surfaces: the farthest
    /// any point of either surface lies from the other surface.
    ///
    /// It is never smaller than the separation, so an interval lying wholly
    /// below the separation's own interval is refused.
    pub fn with_hausdorff(mut self, interval: LengthInterval) -> Result<Self, ProximityError> {
        if interval.upper_metres() < self.separation_interval_metres().0 {
            return Err(ProximityError::InvalidMeasurement);
        }
        self.hausdorff = Some(interval);
        Ok(self)
    }

    /// Adds the certified volume the two bodies share, with their own
    /// volumes.
    ///
    /// Refused when no penetration was measured (open surfaces enclose no
    /// volume), when bodies apart at the surface and not contained in one
    /// another claim a shared volume, and when a body said to lie inside
    /// the other cannot share its whole volume with it.
    pub fn with_intersection_volume(
        mut self,
        volume: IntersectionVolume,
    ) -> Result<Self, ProximityError> {
        let disjoint = self.separation_metres > 0.0 && self.containment.is_none();
        let shared = volume.shared();
        let whole = |inner: VolumeInterval| {
            shared.upper_cubic_metres >= inner.lower_cubic_metres
                && shared.lower_cubic_metres <= inner.upper_cubic_metres
        };
        let contained = match self.containment {
            Some(BodyContainment::SubjectInsideCounterpart) => whole(volume.subject()),
            Some(BodyContainment::CounterpartInsideSubject) => whole(volume.counterpart()),
            // A part shares no more than the shared volume already states.
            Some(
                BodyContainment::SubjectPartInsideCounterpart
                | BodyContainment::CounterpartPartInsideSubject,
            )
            | None => true,
        };
        if self.penetration_metres.is_none()
            || (disjoint && shared.lower_cubic_metres > 0.0)
            || !contained
        {
            return Err(ProximityError::InvalidMeasurement);
        }
        self.volume = Some(volume);
        Ok(self)
    }

    /// Adds where the measurement happened (#388) to its evidence: the
    /// closest pair of the measured surfaces, or the deepest witnessed
    /// point of one body inside the other with the nearest point of the
    /// other's surface, and the extent of the shared region.
    ///
    /// Refused, so that no consumer frames a spot the measurement does not
    /// support, when the pair does not lie as far apart as the value it
    /// witnesses ([`WITNESS_ROUNDING_METRES`] and the points' deviations
    /// aside): a separation witness for bodies sharing volume, a
    /// penetration witness without a positive witnessed depth, or an
    /// extent for bodies sharing nothing or without measured
    /// [`OverlapExtents`] it cannot be narrower or wider than.
    /// Attach it after the overlap extents.
    pub fn with_witness(mut self, witness: Witness) -> Result<Self, ProximityError> {
        let penetration = self.penetration_metres.filter(|depth| *depth > 0.0);
        let coherent = match witness.kind() {
            WitnessKind::Separation => {
                penetration.is_none() && witnesses(&witness, self.separation_metres)
            }
            WitnessKind::PenetrationIntoCounterpart | WitnessKind::PenetrationIntoSubject => {
                penetration.is_some_and(|depth| witnesses(&witness, depth))
            }
        };
        let extent_coherent = match (witness.extent(), self.overlap_extents) {
            (None, _) => true,
            (Some(_), None) => false,
            (Some(extent), Some(extents)) => {
                let disjoint = self.separation_metres > 0.0 && self.containment.is_none();
                let slack = WITNESS_ROUNDING_METRES;
                let outer = extent.outer().size();
                let inner = extent.inner().map(|inner| inner.size());
                !disjoint
                    && extents.axes.iter().enumerate().all(|(axis, interval)| {
                        outer[axis] + slack >= interval.lower_metres()
                            && inner
                                .is_none_or(|inner| inner[axis] <= interval.upper_metres() + slack)
                    })
            }
        };
        if !coherent || !extent_coherent {
            return Err(ProximityError::InvalidMeasurement);
        }
        self.evidence.witness = Some(Box::new(witness));
        Ok(self)
    }

    /// Where the measurement happened, when the service found the spot.
    pub fn witness(&self) -> Option<&Witness> {
        self.evidence.witness.as_deref()
    }

    pub fn request(&self) -> &ProximityRequest {
        &self.request
    }
    /// Shortest distance between the measured surfaces.
    pub fn separation_metres(&self) -> f64 {
        self.separation_metres
    }
    /// The separation the true surfaces may have, given the fidelity, or
    /// the certified interval where one was attached.
    ///
    /// `(lower, upper)`; both equal the measured separation for exact geometry.
    pub fn separation_interval_metres(&self) -> (f64, f64) {
        if let Some(certified) = self.certified_separation {
            return (certified.lower_metres(), certified.upper_metres());
        }
        let deviation = self.fidelity.deviation_metres();
        (
            (self.separation_metres - deviation).max(0.0),
            self.separation_metres + deviation,
        )
    }
    /// The certified separation interval, when the service measured the
    /// exact boundaries; `None` when only the mesh was measured.
    pub fn certified_separation(&self) -> Option<LengthInterval> {
        self.certified_separation
    }
    /// Witnessed interpenetration depth, a lower bound on the true depth.
    pub fn penetration_metres(&self) -> Option<f64> {
        self.penetration_metres
    }
    /// An upper bound on the true depth, in metres: no shared point lies
    /// deeper. Zero for bodies surely apart; infinite where the service shows
    /// none, `None` where no depth was measured. A pair is shown not to reach
    /// into one another by more than a limit only where this is within it.
    pub fn penetration_upper_metres(&self) -> Option<f64> {
        let lower = self.penetration_metres?;
        if self.containment.is_none() && self.separation_interval_metres().0 > 0.0 {
            return Some(lower);
        }
        Some(self.penetration_bound.unwrap_or(f64::INFINITY))
    }
    /// Area of the two footprints' overlap; `None` when it was not measured.
    pub fn plan_overlap_square_metres(&self) -> Option<f64> {
        self.plan_overlap_square_metres
    }
    pub fn containment(&self) -> Option<BodyContainment> {
        self.containment
    }
    /// Extents of the intersection along each axis; `None` when the service
    /// did not measure them or neither body is a closed solid.
    pub fn overlap_extents(&self) -> Option<OverlapExtents> {
        self.overlap_extents
    }
    /// Hausdorff distance between the two surfaces; `None` when the service
    /// did not measure it. Zero exactly when the surfaces coincide, so it is
    /// what tells a duplicate from a mere overlap.
    pub fn hausdorff_interval_metres(&self) -> Option<LengthInterval> {
        self.hausdorff
    }
    /// The certified volume the bodies share and their own volumes; `None`
    /// when the service did not measure it or a body is not a closed solid.
    pub fn intersection_volume(&self) -> Option<IntersectionVolume> {
        self.volume
    }
    pub fn fidelity(&self) -> GeometryFidelity {
        self.fidelity
    }
    pub fn evidence(&self) -> &Evidence {
        &self.evidence
    }
}

/// The distance between two bodies in a request's projection, as an interval.
///
/// `(lower, upper)` in metres, both equal for exact geometry. An upper bound
/// of infinity says the bodies may be unrelated in the projection (not above
/// one another, not overlapping in plan); a lower bound of infinity says they
/// are. Only [`ProximityProjection::may_be_unrelated`] projections may report
/// an infinite bound, and exact evidence is a point: whether exact bodies are
/// related is decided, never left open.
///
/// In space ([`ProximityProjection::Minimum3d`]) it is the distance between
/// the two **surfaces**, also where one body lies inside the other, and
/// [`Self::enclosure`] says whether one does. A reader asking how far two
/// solids are apart must read both. In every other projection a body inside
/// another's footprint or heights is at zero already.
#[derive(Clone, Debug, PartialEq)]
pub struct ProjectedDistanceEvidence {
    request: ProximityRequest,
    lower_metres: f64,
    upper_metres: f64,
    enclosure: Enclosure,
    fidelity: GeometryFidelity,
    evidence: Evidence,
}

impl ProjectedDistanceEvidence {
    /// Rejects incoherent intervals and evidence whose exactness does not
    /// match the geometry it was measured on.
    ///
    /// Whether either body lies inside the other is
    /// [`Enclosure::UNSTATED`] for a distance in space of more than zero
    /// until [`Self::with_enclosure`] states it.
    pub fn try_new(
        request: ProximityRequest,
        lower_metres: f64,
        upper_metres: f64,
        fidelity: GeometryFidelity,
        evidence: Evidence,
    ) -> Result<Self, ProximityError> {
        let deviation = fidelity.deviation_metres();
        let unbounded_allowed = request.projection().may_be_unrelated();
        let bound_ok = |value: f64| {
            value >= 0.0 && (value.is_finite() || (unbounded_allowed && value == f64::INFINITY))
        };
        if !bound_ok(lower_metres)
            || !bound_ok(upper_metres)
            || lower_metres > upper_metres
            || !deviation.is_finite()
            || deviation < 0.0
            || (fidelity.is_exact() && lower_metres < upper_metres)
            || evidence.witness.is_some()
        {
            return Err(ProximityError::InvalidMeasurement);
        }
        if evidence.exact != fidelity.is_exact() || evidence.locator.trim().is_empty() {
            return Err(ProximityError::EvidenceFidelityMismatch);
        }
        let enclosure =
            if request.projection() == ProximityProjection::Minimum3d && upper_metres > 0.0 {
                Enclosure::UNSTATED
            } else {
                Enclosure::Outside
            };
        Ok(Self {
            request,
            lower_metres,
            upper_metres,
            enclosure,
            fidelity,
            evidence,
        })
    }

    /// States whether either body lies inside the other, for a distance in
    /// space.
    ///
    /// Refused for another projection, which knows no inside, and for a
    /// body said to lie inside another clear of a surface it surely meets.
    pub fn with_enclosure(mut self, enclosure: Enclosure) -> Result<Self, ProximityError> {
        if self.request.projection() != ProximityProjection::Minimum3d {
            return Err(ProximityError::UnsupportedProjection);
        }
        if matches!(enclosure, Enclosure::Inside(_)) && self.upper_metres <= 0.0 {
            return Err(ProximityError::InvalidMeasurement);
        }
        self.enclosure = enclosure;
        Ok(self)
    }

    /// The distance interval of a measurement in space, with its witness
    /// where it is a separation's, and the containment it found. A pair of
    /// open surfaces apart from one another, whose penetration is unknown,
    /// leaves the enclosure undecided.
    pub fn from_proximity(measured: &ProximityEvidence) -> Result<Self, ProximityError> {
        let (lower, upper) = measured.separation_interval_metres();
        let mut evidence = measured.evidence().clone();
        let witness = evidence.witness.take();
        let projected = Self::try_new(
            measured.request().clone(),
            lower,
            upper,
            measured.fidelity(),
            evidence,
        )?;
        let enclosure = match (measured.containment(), measured.penetration_metres()) {
            (Some(containment), _) => Enclosure::Inside(containment),
            (None, Some(_)) => Enclosure::Outside,
            (None, None) => projected.enclosure,
        };
        let projected = projected.with_enclosure(enclosure)?;
        match witness.filter(|witness| witness.kind() == WitnessKind::Separation) {
            Some(witness) => projected.with_witness(*witness),
            None => Ok(projected),
        }
    }

    /// Adds the closest pair of the measured surfaces (#388), for a
    /// distance in space.
    ///
    /// Refused for another projection, whose distance the pair does not
    /// witness, for a penetration witness or an extent, and for a pair not
    /// as far apart as some distance in the interval
    /// ([`WITNESS_ROUNDING_METRES`] and the points' deviations aside).
    pub fn with_witness(mut self, witness: Witness) -> Result<Self, ProximityError> {
        if self.request.projection() != ProximityProjection::Minimum3d {
            return Err(ProximityError::UnsupportedProjection);
        }
        let (a, b) = (witness.point_a(), witness.point_b());
        let slack = WITNESS_ROUNDING_METRES + a.deviation_metres() + b.deviation_metres();
        let distance = a.distance(&b);
        if witness.kind() != WitnessKind::Separation
            || witness.extent().is_some()
            || distance + slack < self.lower_metres
            || distance - slack > self.upper_metres
        {
            return Err(ProximityError::InvalidMeasurement);
        }
        self.evidence.witness = Some(Box::new(witness));
        Ok(self)
    }

    /// The closest pair of the measured surfaces, when the service found it.
    pub fn witness(&self) -> Option<&Witness> {
        self.evidence.witness.as_deref()
    }

    pub fn request(&self) -> &ProximityRequest {
        &self.request
    }
    /// `(lower, upper)` bounds on the true distance; infinite when
    /// unrelated. In space it is the surfaces' distance, whatever
    /// [`Self::enclosure`] says.
    pub fn interval_metres(&self) -> (f64, f64) {
        (self.lower_metres, self.upper_metres)
    }
    /// Whether either body lies inside the other, clear of its surface.
    /// Always [`Enclosure::Outside`] in a projection other than
    /// [`ProximityProjection::Minimum3d`], whose distance is zero there.
    pub fn enclosure(&self) -> Enclosure {
        self.enclosure
    }
    pub fn fidelity(&self) -> GeometryFidelity {
        self.fidelity
    }
    pub fn evidence(&self) -> &Evidence {
        &self.evidence
    }
}

/// A request for the plan distance from a stated convex region to an
/// object's footprint, such as from the floor area a door leaf sweeps to a
/// column.
#[derive(Clone, Debug, PartialEq)]
pub struct RegionDistanceRequest {
    region: ConvexPlanRegion,
    counterpart: ObjectId,
}

impl RegionDistanceRequest {
    pub fn new(region: ConvexPlanRegion, counterpart: ObjectId) -> Self {
        Self {
            region,
            counterpart,
        }
    }
    pub fn region(&self) -> &ConvexPlanRegion {
        &self.region
    }
    pub fn counterpart(&self) -> &ObjectId {
        &self.counterpart
    }
}

/// The plan distance from a region to an object's footprint, as an
/// interval: zero when they meet in plan, a point exactly when the
/// counterpart's geometry is exact.
#[derive(Clone, Debug, PartialEq)]
pub struct RegionDistanceEvidence {
    request: RegionDistanceRequest,
    lower_metres: f64,
    upper_metres: f64,
    fidelity: GeometryFidelity,
    evidence: Evidence,
}

impl RegionDistanceEvidence {
    /// Rejects incoherent intervals, evidence whose exactness does not match
    /// the counterpart's geometry, and evidence from another source than the
    /// counterpart's.
    pub fn try_new(
        request: RegionDistanceRequest,
        lower_metres: f64,
        upper_metres: f64,
        fidelity: GeometryFidelity,
        evidence: Evidence,
    ) -> Result<Self, ProximityError> {
        let bound_ok = |value: f64| value.is_finite() && value >= 0.0;
        if !bound_ok(lower_metres)
            || !bound_ok(upper_metres)
            || lower_metres > upper_metres
            || (fidelity.is_exact() && lower_metres < upper_metres)
        {
            return Err(ProximityError::InvalidMeasurement);
        }
        if evidence.exact != fidelity.is_exact()
            || evidence.locator.trim().is_empty()
            || evidence.source != request.counterpart().source
        {
            return Err(ProximityError::EvidenceFidelityMismatch);
        }
        Ok(Self {
            request,
            lower_metres,
            upper_metres,
            fidelity,
            evidence,
        })
    }
    pub fn request(&self) -> &RegionDistanceRequest {
        &self.request
    }
    /// `(lower, upper)` bounds on the true plan distance.
    pub fn interval_metres(&self) -> (f64, f64) {
        (self.lower_metres, self.upper_metres)
    }
    pub fn fidelity(&self) -> GeometryFidelity {
        self.fidelity
    }
    pub fn evidence(&self) -> &Evidence {
        &self.evidence
    }
}

/// Which faces of a body a [`FaceDistanceRequest`] measures to, by the
/// direction of their outward normal.
///
/// A face is **top** when its outward normal points upwards within 45° of
/// vertical (its z component is at least √½), **bottom** when it points
/// downwards within 45°, and a **side** face otherwise. `Any` takes every
/// face.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FaceClass {
    Top,
    Side,
    Bottom,
    Any,
}

impl FaceClass {
    /// The class's spelling in rule parameters, evidence and messages.
    pub fn name(self) -> &'static str {
        match self {
            Self::Top => "top",
            Self::Side => "side",
            Self::Bottom => "bottom",
            Self::Any => "any",
        }
    }
    /// Parses [`Self::name`].
    pub fn parse(name: &str) -> Option<Self> {
        [Self::Top, Self::Side, Self::Bottom, Self::Any]
            .into_iter()
            .find(|class| class.name() == name)
    }
}

/// Why a face distance could not be measured.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum FaceDistanceError {
    /// The service does not measure face distances.
    #[error("face distances are not measured by this service")]
    Unsupported,
    /// The adapter holds no measurable geometry for an object.
    #[error("face distance is unavailable for the requested object")]
    Unavailable,
    /// As [`Self::Unavailable`], with the cause: the object that has no
    /// measured body and why, or what of its mesh cannot be measured.
    #[error("{}", message!("face distance is unavailable: {value}", value = _0))]
    Unmeasured(String),
    /// An object is declared to occupy no material.
    #[error("the requested object occupies no material")]
    NoBody,
    /// The host is not a closed solid, so it has no inside and no outward
    /// normals.
    #[error("the host body is not a closed solid")]
    NotClosed,
    /// The host has no face of the requested class.
    #[error("the host body has no face of the requested class")]
    NoFaces,
    /// The host is a tessellation: its chords do not state the true faces'
    /// normals, so no face class can be read from them.
    #[error("the host body is tessellated, so its face classes are unknown")]
    InexactHost,
    /// A face of the host lies at the 45° boundary between two classes
    /// within rounding, so which class it belongs to is undecided.
    #[error("a face of the host lies on the boundary between two face classes")]
    AmbiguousFace,
    /// Coordinates or measured quantities are non-finite or incoherent.
    #[error("face distance is not finite and coherent")]
    InvalidMeasurement,
    /// The evidence's exactness disagrees with the measured geometry's fidelity.
    #[error("face distance evidence exactness must match geometry fidelity and be reviewable")]
    EvidenceFidelityMismatch,
    /// A body cannot be measured against its own faces.
    #[error("the face distance of an object to itself is undefined")]
    SameObject,
}

/// A request for the signed distance from one body to one class of another
/// body's faces.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct FaceDistanceRequest {
    body: ObjectId,
    host: ObjectId,
    faces: FaceClass,
}

impl FaceDistanceRequest {
    /// The distance from `body` to the `faces` of `host`.
    pub fn try_new(
        body: ObjectId,
        host: ObjectId,
        faces: FaceClass,
    ) -> Result<Self, FaceDistanceError> {
        if body == host {
            return Err(FaceDistanceError::SameObject);
        }
        Ok(Self { body, host, faces })
    }
    /// The body measured from.
    pub fn body(&self) -> &ObjectId {
        &self.body
    }
    /// The body whose faces are measured to.
    pub fn host(&self) -> &ObjectId {
        &self.host
    }
    pub fn faces(&self) -> FaceClass {
        self.faces
    }
}

/// The signed distance from a body to a class of a host body's faces.
///
/// With `F` the host's faces of the class, each point `p` of the body has
/// the signed distance `+d(p, F)` when it lies in the host (boundary
/// included) and `-d(p, F)` when it lies outside. The body's distance is the
/// least over its points:
///
/// - **positive**: the whole body lies in the host, that far from the faces
///   (a cover);
/// - **negative**: part of the body lies outside the host, the farthest of
///   it that far from the faces (a protrusion);
/// - **zero**: the body reaches the faces.
///
/// It is a [`SignedDistanceInterval`] sure to contain the true value, a
/// point only when the measurement proves one.
#[derive(Clone, Debug, PartialEq)]
pub struct FaceDistanceEvidence {
    request: FaceDistanceRequest,
    signed: SignedDistanceInterval,
    fidelity: GeometryFidelity,
    evidence: Evidence,
}

impl FaceDistanceEvidence {
    /// Rejects evidence whose exactness does not match the geometry it was
    /// measured on.
    pub fn try_new(
        request: FaceDistanceRequest,
        signed: SignedDistanceInterval,
        fidelity: GeometryFidelity,
        evidence: Evidence,
    ) -> Result<Self, FaceDistanceError> {
        let deviation = fidelity.deviation_metres();
        if !deviation.is_finite() || deviation < 0.0 {
            return Err(FaceDistanceError::InvalidMeasurement);
        }
        if evidence.exact != fidelity.is_exact() || evidence.locator.trim().is_empty() {
            return Err(FaceDistanceError::EvidenceFidelityMismatch);
        }
        Ok(Self {
            request,
            signed,
            fidelity,
            evidence,
        })
    }
    pub fn request(&self) -> &FaceDistanceRequest {
        &self.request
    }
    /// Bounds on the signed distance: positive inside the host, negative
    /// outside.
    pub fn signed(&self) -> SignedDistanceInterval {
        self.signed
    }
    pub fn fidelity(&self) -> GeometryFidelity {
        self.fidelity
    }
    pub fn evidence(&self) -> &Evidence {
        &self.evidence
    }
}

/// A request for how high one object's top or bottom faces stand above the
/// surfaces of other objects beneath them.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct HeightAboveRequest {
    subject: ObjectId,
    surfaces: Vec<ObjectId>,
    edge: SubjectSurface,
}

impl HeightAboveRequest {
    /// The height of `subject`'s `edge` faces above the upward faces of
    /// `surfaces`, which are sorted and deduplicated. None may be the
    /// subject, and there must be one.
    pub fn try_new(
        subject: ObjectId,
        mut surfaces: Vec<ObjectId>,
        edge: SubjectSurface,
    ) -> Result<Self, ProximityError> {
        surfaces.sort();
        surfaces.dedup();
        if surfaces.contains(&subject) {
            return Err(ProximityError::SameObject);
        }
        if surfaces.is_empty() {
            return Err(ProximityError::InvalidMeasurement);
        }
        Ok(Self {
            subject,
            surfaces,
            edge,
        })
    }
    /// The object whose edge is measured.
    pub fn subject(&self) -> &ObjectId {
        &self.subject
    }
    /// The objects whose upward faces are the surfaces beneath, sorted.
    pub fn surfaces(&self) -> &[ObjectId] {
        &self.surfaces
    }
    /// Which of the subject's faces is its edge: those looking up (`Top`)
    /// or down (`Bottom`).
    pub fn edge(&self) -> SubjectSurface {
        self.edge
    }
}

/// How high an edge stands above the surfaces beneath it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum HeightAbove {
    /// A surface lies beneath every part of the edge: bounds on the least
    /// vertical distance from the edge down to the nearest surface beneath
    /// it, over the whole edge.
    Beneath {
        lower_metres: f64,
        upper_metres: f64,
    },
    /// Part of the edge's plan has no surface beneath it: that part's area
    /// and the whole edge's, in square metres.
    Uncovered {
        uncovered_square_metres: f64,
        edge_square_metres: f64,
    },
}

/// The height of a subject's edge above the surfaces beneath it.
///
/// The edge is the subject's faces looking up (within 45° of up) for
/// [`SubjectSurface::Top`], or down for [`SubjectSurface::Bottom`]; the
/// surfaces are the requested objects' faces looking up. Over each point of
/// the edge, the surface beneath is the nearest such face at or below it;
/// the height is the least vertical distance from the edge to it over the
/// whole edge. A part of the edge with no surface beneath it leaves the
/// height undefined there ([`HeightAbove::Uncovered`]), never measured to
/// the surfaces beside it.
#[derive(Clone, Debug, PartialEq)]
pub struct HeightAboveEvidence {
    request: HeightAboveRequest,
    height: HeightAbove,
    evidence: Evidence,
}

impl HeightAboveEvidence {
    /// Rejects incoherent heights and evidence without a locator.
    pub fn try_new(
        request: HeightAboveRequest,
        height: HeightAbove,
        evidence: Evidence,
    ) -> Result<Self, ProximityError> {
        let coherent = match height {
            HeightAbove::Beneath {
                lower_metres,
                upper_metres,
            } => {
                lower_metres.is_finite()
                    && upper_metres.is_finite()
                    && 0.0 <= lower_metres
                    && lower_metres <= upper_metres
            }
            HeightAbove::Uncovered {
                uncovered_square_metres,
                edge_square_metres,
            } => {
                uncovered_square_metres.is_finite()
                    && edge_square_metres.is_finite()
                    && 0.0 < uncovered_square_metres
                    && uncovered_square_metres <= edge_square_metres
            }
        };
        if !coherent {
            return Err(ProximityError::InvalidMeasurement);
        }
        if evidence.locator.trim().is_empty() {
            return Err(ProximityError::EvidenceFidelityMismatch);
        }
        Ok(Self {
            request,
            height,
            evidence,
        })
    }
    pub fn request(&self) -> &HeightAboveRequest {
        &self.request
    }
    pub fn height(&self) -> HeightAbove {
        self.height
    }
    pub fn evidence(&self) -> &Evidence {
        &self.evidence
    }
}

/// A request for whether water on a surface's top runs to its outlets.
#[derive(Clone, Debug, PartialEq)]
pub struct DrainageRequest {
    surface: ObjectId,
    outlets: Vec<ObjectId>,
    minimum_fall: f64,
}

impl DrainageRequest {
    /// How water runs off `surface`'s faces looking up to `outlets` (drains,
    /// gutters), which are sorted and deduplicated and never the surface;
    /// none leaves every point undrained. A face falling less than
    /// `minimum_fall` (a ratio, rise over run, at least zero) holds water.
    pub fn try_new(
        surface: ObjectId,
        mut outlets: Vec<ObjectId>,
        minimum_fall: f64,
    ) -> Result<Self, ProximityError> {
        outlets.sort();
        outlets.dedup();
        if outlets.contains(&surface) {
            return Err(ProximityError::SameObject);
        }
        if !minimum_fall.is_finite() || minimum_fall < 0.0 {
            return Err(ProximityError::InvalidMeasurement);
        }
        Ok(Self {
            surface,
            outlets,
            minimum_fall,
        })
    }
    /// The object whose top is drained.
    pub fn surface(&self) -> &ObjectId {
        &self.surface
    }
    /// The objects taking the water, sorted.
    pub fn outlets(&self) -> &[ObjectId] {
        &self.outlets
    }
    /// The least fall a face must have to shed water, rise over run.
    pub fn minimum_fall(&self) -> f64 {
        self.minimum_fall
    }
}

/// The longest path water runs on a surface to the outlet it reaches.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DrainagePath {
    /// Bounds on the length of the longest steepest-descent path, along the
    /// surface, from a point that may drain to where it reaches an outlet.
    Bounded {
        lower_metres: f64,
        upper_metres: f64,
    },
    /// No point of the surface may reach an outlet.
    NoOutlet,
    /// Some point may drain, but how far its water runs cannot be bounded.
    Unbounded,
}

/// How water runs off a surface's top to its outlets.
///
/// Water falls on the surface's faces looking up and runs down each face's
/// steepest descent, along the valleys where two faces drain into one edge,
/// and on from a vertex down its steepest way, until it reaches an outlet's
/// footprint in plan, leaves the surface over its border, or comes to rest:
/// in a hollow, on a level edge, or on a face falling less than the
/// request's minimum. `surface_square_metres` bounds the top's plan area,
/// `undrained_square_metres` the plan area whose water does not reach an
/// outlet: its lower bound the area surely not draining, its upper bound
/// all but the area surely draining. Whatever cannot be decided (a face
/// level within rounding, a direction on the tie between two edges, a
/// tessellation's chords) widens the upper bound, never the drained area.
/// The surface drains when its undrained area is zero.
#[derive(Clone, Debug, PartialEq)]
pub struct DrainageEvidence {
    request: DrainageRequest,
    surface: (f64, f64),
    undrained: (f64, f64),
    path: DrainagePath,
    evidence: Evidence,
}

impl DrainageEvidence {
    /// Rejects incoherent areas and lengths, and evidence without a
    /// locator.
    pub fn try_new(
        request: DrainageRequest,
        surface: (f64, f64),
        undrained: (f64, f64),
        path: DrainagePath,
        evidence: Evidence,
    ) -> Result<Self, ProximityError> {
        let ordered = |(lower, upper): (f64, f64)| {
            lower.is_finite() && upper.is_finite() && 0.0 <= lower && lower <= upper
        };
        let coherent = ordered(surface)
            && ordered(undrained)
            && undrained.0 <= surface.1
            && match path {
                DrainagePath::Bounded {
                    lower_metres,
                    upper_metres,
                } => ordered((lower_metres, upper_metres)),
                DrainagePath::NoOutlet | DrainagePath::Unbounded => true,
            };
        if !coherent {
            return Err(ProximityError::InvalidMeasurement);
        }
        if evidence.locator.trim().is_empty() {
            return Err(ProximityError::EvidenceFidelityMismatch);
        }
        Ok(Self {
            request,
            surface,
            undrained,
            path,
            evidence,
        })
    }
    pub fn request(&self) -> &DrainageRequest {
        &self.request
    }
    /// The least and greatest plan area of the surface's top.
    pub fn surface_square_metres(&self) -> (f64, f64) {
        self.surface
    }
    /// The least and greatest plan area whose water reaches no outlet.
    pub fn undrained_square_metres(&self) -> (f64, f64) {
        self.undrained
    }
    pub fn path(&self) -> DrainagePath {
        self.path
    }
    pub fn evidence(&self) -> &Evidence {
        &self.evidence
    }
}

/// How a distance to a line is measured: in space, or between the plan
/// projections of the body and the line.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LineProjection {
    /// The least distance in space.
    Space,
    /// The least distance between the footprint and the line's projection
    /// onto the horizontal plane.
    Plan,
}

impl LineProjection {
    /// The projection's name, as a locator writes it.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Space => "space",
            Self::Plan => "plan",
        }
    }
}

/// The distance from an object's body to a stated straight line, such as a
/// roof's ridge, whose ends are known within boxes.
#[derive(Clone, Debug, PartialEq)]
pub struct LineDistanceRequest {
    object: ObjectId,
    start: PointBox,
    end: PointBox,
    projection: LineProjection,
}

impl LineDistanceRequest {
    /// The distance from `object` to the line from `start` to `end`, in
    /// `projection`.
    #[must_use]
    pub fn new(
        object: ObjectId,
        start: PointBox,
        end: PointBox,
        projection: LineProjection,
    ) -> Self {
        Self {
            object,
            start,
            end,
            projection,
        }
    }

    /// The object measured from.
    #[must_use]
    pub fn object(&self) -> &ObjectId {
        &self.object
    }

    /// Where the line starts.
    #[must_use]
    pub fn start(&self) -> PointBox {
        self.start
    }

    /// Where the line ends.
    #[must_use]
    pub fn end(&self) -> PointBox {
        self.end
    }

    /// How the distance is measured.
    #[must_use]
    pub fn projection(&self) -> LineProjection {
        self.projection
    }
}

/// The least distance from an object's body to a line, as an interval sure
/// to hold it: zero where they meet (or the line runs inside a closed
/// body), widened by the line's end boxes and the body's chord deviation.
/// The evidence is exact only where the body and both ends are.
#[derive(Clone, Debug, PartialEq)]
pub struct LineDistanceEvidence {
    request: LineDistanceRequest,
    lower_metres: f64,
    upper_metres: f64,
    evidence: Evidence,
}

impl LineDistanceEvidence {
    /// Rejects incoherent intervals, and evidence without a locator or from
    /// another source than the object's.
    ///
    /// # Errors
    ///
    /// [`ProximityError::InvalidMeasurement`] for bounds not finite,
    /// negative or reversed, [`ProximityError::EvidenceFidelityMismatch`]
    /// for evidence that cannot be reviewed.
    pub fn try_new(
        request: LineDistanceRequest,
        lower_metres: f64,
        upper_metres: f64,
        evidence: Evidence,
    ) -> Result<Self, ProximityError> {
        let bound_ok = |value: f64| value.is_finite() && value >= 0.0;
        if !bound_ok(lower_metres) || !bound_ok(upper_metres) || lower_metres > upper_metres {
            return Err(ProximityError::InvalidMeasurement);
        }
        if evidence.locator.trim().is_empty() || evidence.source != request.object().source {
            return Err(ProximityError::EvidenceFidelityMismatch);
        }
        Ok(Self {
            request,
            lower_metres,
            upper_metres,
            evidence,
        })
    }

    /// The request answered.
    #[must_use]
    pub fn request(&self) -> &LineDistanceRequest {
        &self.request
    }

    /// The least distance it may be, in metres.
    #[must_use]
    pub fn lower_metres(&self) -> f64 {
        self.lower_metres
    }

    /// The greatest distance it may be, in metres.
    #[must_use]
    pub fn upper_metres(&self) -> f64 {
        self.upper_metres
    }

    /// The source and exactness of the measurement.
    #[must_use]
    pub fn evidence(&self) -> &Evidence {
        &self.evidence
    }
}

/// Measures extents and pairwise proximity of model objects.
///
/// ADR 0004: every method returns a measurement. None decides a clash.
pub trait ProximityService: Send + Sync + 'static {
    /// What the service measures from beside its requests, for a run that
    /// keeps measurements for the next revision of its model
    /// ([`crate::KeptMeasurements`], #409). None unless the service states
    /// it: it is then asked again in every run.
    // gate: reads
    fn content(&self) -> Option<&dyn crate::MeasuredContent> {
        None
    }
    /// The extent of one object's measured geometry.
    // gate: measures length
    fn bounds(&self, object: &ObjectId) -> Result<ObjectBounds, ProximityError>;
    /// The extent of one object's measured geometry in plan alone, for a
    /// broad phase of plan distances: its heights mean nothing.
    ///
    /// The default is [`Self::bounds`]. A service that knows where a body
    /// stands in plan but not how high (one from a source with another
    /// height reference) refuses [`Self::bounds`] and answers here, and
    /// measures only plan distances of it.
    // gate: measures length
    fn bounds_in_plan(&self, object: &ObjectId) -> Result<ObjectBounds, ProximityError> {
        self.bounds(object)
    }
    /// Boxes whose union surely holds `object`'s true body, never empty: a
    /// measured body's enclosing box, or, for a body that could not be
    /// measured, the bound the host certified for it.
    ///
    /// They only say where the body cannot be; nothing says it reaches
    /// them, so no relation, extent or size may be read off them. The
    /// default answers from [`Self::bounds`], so a service knowing no bound
    /// of an unmeasured body refuses.
    // gate: measures length
    fn enclosing_boxes(&self, object: &ObjectId) -> Result<Vec<Bounds3>, ProximityError> {
        Ok(vec![self.bounds(object)?.enclosing()])
    }
    /// How close two objects come and how far they overlap, in space.
    ///
    /// A request in any other projection is refused with
    /// [`ProximityError::UnsupportedProjection`].
    // gate: measures length
    fn measure_proximity(
        &self,
        request: &ProximityRequest,
    ) -> Result<ProximityEvidence, ProximityError>;
    /// The distance between two objects in the request's projection.
    ///
    /// The default answers [`ProximityProjection::Minimum3d`] from
    /// [`Self::measure_proximity`] and refuses every other projection, so a
    /// service that does not measure projections fails closed.
    ///
    /// A distance in space is the surfaces'; whether either body lies
    /// inside the other is stated beside it
    /// ([`ProjectedDistanceEvidence::enclosure`]).
    // gate: measures length
    fn measure_distance(
        &self,
        request: &ProximityRequest,
    ) -> Result<ProjectedDistanceEvidence, ProximityError> {
        match request.projection() {
            ProximityProjection::Minimum3d => {
                ProjectedDistanceEvidence::from_proximity(&self.measure_proximity(request)?)
            }
            _ => Err(ProximityError::UnsupportedProjection),
        }
    }
    /// [`Self::measure_distance`] within `budget` steps of work, and the
    /// steps it took: a function of the two bodies and the projection
    /// alone, whatever the service kept from earlier measurements, so a
    /// caller adding up the steps of many pairs stops at the same pair on
    /// every machine and with any number of threads.
    ///
    /// Past the budget the answer is [`ProximityError::OverBudget`] and the
    /// steps are more than `budget`. The default counts every measurement
    /// as one step.
    // gate: measures length
    fn measure_distance_within(
        &self,
        request: &ProximityRequest,
        budget: u64,
    ) -> (Result<ProjectedDistanceEvidence, ProximityError>, u64) {
        if budget == 0 {
            return (Err(ProximityError::OverBudget { budget }), 1);
        }
        (self.measure_distance(request), 1)
    }
    /// The signed distance from one body to a class of another's faces.
    ///
    /// The default refuses with [`FaceDistanceError::Unsupported`], so a
    /// service that does not measure face distances fails closed.
    // gate: measures length
    fn measure_face_distance(
        &self,
        request: &FaceDistanceRequest,
    ) -> Result<FaceDistanceEvidence, FaceDistanceError> {
        let _ = request;
        Err(FaceDistanceError::Unsupported)
    }
    /// The plan distance from a stated region to an object's footprint.
    ///
    /// The default refuses with [`ProximityError::UnsupportedProjection`],
    /// so a service that does not measure regions fails closed.
    // gate: measures length
    fn measure_region_distance(
        &self,
        request: &RegionDistanceRequest,
    ) -> Result<RegionDistanceEvidence, ProximityError> {
        let _ = request;
        Err(ProximityError::UnsupportedProjection)
    }
    /// The least distance from an object's body to a stated line.
    ///
    /// The default refuses with [`ProximityError::UnsupportedProjection`],
    /// so a service that does not measure lines fails closed.
    // gate: measures length
    fn measure_line_distance(
        &self,
        request: &LineDistanceRequest,
    ) -> Result<LineDistanceEvidence, ProximityError> {
        let _ = request;
        Err(ProximityError::UnsupportedProjection)
    }
    /// The extents of two bodies' intersection along stated directions.
    ///
    /// The default refuses with [`ProximityError::UnsupportedProjection`],
    /// so a service that does not measure them fails closed.
    // gate: measures length
    fn measure_overlap_along(
        &self,
        request: &OverlapAlongRequest,
    ) -> Result<OverlapAlongEvidence, ProximityError> {
        let _ = request;
        Err(ProximityError::UnsupportedProjection)
    }

    /// How high the subject's top or bottom faces stand above the upward
    /// faces of other objects beneath them ([`HeightAboveEvidence`]).
    ///
    /// The default refuses with [`ProximityError::Unavailable`], so a
    /// service that does not measure heights above surfaces fails closed.
    // gate: measures length, area
    fn measure_height_above(
        &self,
        request: &HeightAboveRequest,
    ) -> Result<HeightAboveEvidence, ProximityError> {
        let _ = request;
        Err(ProximityError::Unavailable)
    }

    /// How far the subject lies above the surfaces beneath it at every place
    /// ([`LocalHeights`]).
    ///
    /// The default refuses with [`ProximityError::Unavailable`].
    // gate: measures length, area
    fn measure_local_heights(
        &self,
        request: &LocalHeightRequest,
    ) -> Result<LocalHeights, ProximityError> {
        let _ = request;
        Err(ProximityError::Unavailable)
    }

    /// Whether water on the surface's top runs to the outlets, and how far
    /// ([`DrainageEvidence`]).
    ///
    /// The default refuses with [`ProximityError::Unavailable`], so a
    /// service that does not trace drainage fails closed.
    // gate: measures area, length
    fn measure_drainage(
        &self,
        request: &DrainageRequest,
    ) -> Result<DrainageEvidence, ProximityError> {
        let _ = request;
        Err(ProximityError::Unavailable)
    }

    /// The volume one closed body encloses.
    ///
    /// The default refuses with [`ProximityError::Unavailable`], so a
    /// service that does not measure volumes fails closed.
    // gate: measures volume
    fn measure_body_volume(&self, object: &ObjectId) -> Result<BodyVolume, ProximityError> {
        let _ = object;
        Err(ProximityError::Unavailable)
    }

    /// The centre of the volume one closed body encloses.
    ///
    /// The default refuses with [`ProximityError::Unavailable`], so a
    /// service that does not measure volumes fails closed.
    // gate: measures length
    fn measure_body_centre(&self, object: &ObjectId) -> Result<BodyCentre, ProximityError> {
        let _ = object;
        Err(ProximityError::Unavailable)
    }

    /// One object's measured surface in world metres, for another service
    /// to measure against ([`Self::measure_surface_distance`]).
    ///
    /// The default refuses with [`ProximityError::Unavailable`], so a
    /// service that does not hand out surfaces fails closed.
    // gate: measures area, length
    fn body_surface(&self, object: &ObjectId) -> Result<BodySurface, ProximityError> {
        let _ = object;
        Err(ProximityError::Unavailable)
    }

    /// The certified Hausdorff distance between the subject's surface and
    /// the request's counterpart surface, which may come from another
    /// session. Only exact surfaces are measured: where the subject and the
    /// counterpart both have an exact boundary a service may measure between
    /// the boundaries ([`SurfaceBasis::ExactBoundary`]); otherwise it refuses
    /// a tessellated subject or counterpart rather than widen a distance it
    /// cannot certify.
    ///
    /// The default refuses with [`ProximityError::Unavailable`], so a
    /// service that does not measure surface distances fails closed.
    // gate: measures length
    fn measure_surface_distance(
        &self,
        request: &SurfaceDistanceRequest,
    ) -> Result<SurfaceDistanceEvidence, ProximityError> {
        let _ = request;
        Err(ProximityError::Unavailable)
    }

    /// Whether the two objects' measured bodies share material because one
    /// is built from the other: a whole with no body of its own measured as
    /// the union of its parts, and one of those parts (at any depth), or two
    /// wholes holding a part in common.
    ///
    /// Such a pair is one piece of material counted twice, never two bodies
    /// to compare: pairwise rules (clash, containment, distance) leave it
    /// out. The default answers `false`, which is right for a service that
    /// measures no body through its parts.
    // gate: reads
    fn shares_body(&self, first: &ObjectId, second: &ObjectId) -> bool {
        let _ = (first, second);
        false
    }
}

/// Registry handle for a [`ProximityService`].
///
/// A handle may also carry a second view of the same geometry that measures
/// voids ([`Self::with_voids`]): an object occupying no material whose void
/// the host measured (an opening) is then measured as the solid of its
/// void. The handle itself measures material only, so every pairwise rule
/// that does not ask for voids (clashes above all) keeps refusing such an
/// object as [`ProximityError::NoBody`].
#[derive(Clone)]
pub struct ProximityServiceHandle {
    service: Arc<dyn ProximityService>,
    voids: Option<Arc<ProximityServiceHandle>>,
}

impl ProximityServiceHandle {
    pub fn new(service: Arc<dyn ProximityService>) -> Self {
        Self {
            service,
            voids: None,
        }
    }

    /// The handle with `service` as its view measuring voids: the same
    /// geometry, where an object declared to occupy no material whose void
    /// the host measured (an opening) answers as the solid of that void,
    /// and every other object as through this handle.
    #[must_use]
    pub fn with_voids(mut self, service: Arc<dyn ProximityService>) -> Self {
        self.voids = Some(Arc::new(Self::new(service)));
        self
    }

    /// The view measuring voids ([`Self::with_voids`]), or this handle when
    /// the host registered none, so a void stays
    /// [`ProximityError::NoBody`]. Only rules that name voids as subjects
    /// or counterparts in their own right (distance, containment, a body's
    /// volume) ask for it; a void is never material to clash with or stand
    /// on.
    #[must_use]
    pub fn measuring_voids(&self) -> &Self {
        self.voids.as_deref().unwrap_or(self)
    }
    pub fn bounds(&self, object: &ObjectId) -> Result<ObjectBounds, ProximityError> {
        crate::timing::host("proximity", || self.service.bounds(object))
    }
    /// The object's extent in plan, its heights without meaning
    /// ([`ProximityService::bounds_in_plan`]).
    pub fn bounds_in_plan(&self, object: &ObjectId) -> Result<ObjectBounds, ProximityError> {
        crate::timing::host("proximity", || self.service.bounds_in_plan(object))
    }
    /// Boxes whose union surely holds the object's true body, measured or
    /// not ([`ProximityService::enclosing_boxes`]). None at all holds
    /// nothing and is refused.
    pub fn enclosing_boxes(&self, object: &ObjectId) -> Result<Vec<Bounds3>, ProximityError> {
        let boxes = crate::timing::host("proximity", || self.service.enclosing_boxes(object))?;
        if boxes.is_empty() {
            return Err(ProximityError::InvalidMeasurement);
        }
        Ok(boxes)
    }
    /// Whether one body is built from the other's
    /// ([`ProximityService::shares_body`]), so the two never form a pair.
    #[must_use]
    pub fn shares_body(&self, first: &ObjectId, second: &ObjectId) -> bool {
        self.service.shares_body(first, second)
    }
    pub fn measure_proximity(
        &self,
        request: &ProximityRequest,
    ) -> Result<ProximityEvidence, ProximityError> {
        crate::revision::kept(
            // Which of the two is the subject is the request's: a rule pairing
            // objects by their ids asks another request once their order changes.
            crate::revision::order_free(
                ("proximity", "proximity"),
                "the request states the roles of the two objects and nothing compares their ids",
            ),
            self.service.content(),
            request,
            || self.service.measure_proximity(request),
        )
    }
    /// The distance in the request's projection. Evidence answering another
    /// request, projection included, is refused.
    pub fn measure_distance(
        &self,
        request: &ProximityRequest,
    ) -> Result<ProjectedDistanceEvidence, ProximityError> {
        let measured = crate::revision::kept(
            crate::revision::order_free(
                ("proximity", "distance"),
                "the request states the roles of the two objects and nothing compares their ids",
            ),
            self.service.content(),
            request,
            || self.service.measure_distance(request),
        )?;
        if measured.request() != request {
            return Err(ProximityError::InvalidMeasurement);
        }
        Ok(measured)
    }
    /// [`Self::measure_distance`] within `budget` steps, and the steps it
    /// took ([`ProximityService::measure_distance_within`]).
    pub fn measure_distance_within(
        &self,
        request: &ProximityRequest,
        budget: u64,
    ) -> (Result<ProjectedDistanceEvidence, ProximityError>, u64) {
        // The steps are kept with the answer: a reused one counts as if it
        // were measured.
        let (measured, steps) = crate::revision::kept(
            ("proximity", "distance-within"),
            self.service.content(),
            &(request, budget),
            || self.service.measure_distance_within(request, budget),
        );
        let measured = measured.and_then(|measured| {
            if measured.request() == request {
                Ok(measured)
            } else {
                Err(ProximityError::InvalidMeasurement)
            }
        });
        (measured, steps)
    }
    /// The signed face distance. Evidence answering another request is
    /// refused.
    pub fn measure_face_distance(
        &self,
        request: &FaceDistanceRequest,
    ) -> Result<FaceDistanceEvidence, FaceDistanceError> {
        let measured = crate::revision::kept(
            ("proximity", "face-distance"),
            self.service.content(),
            request,
            || self.service.measure_face_distance(request),
        )?;
        if measured.request() != request {
            return Err(FaceDistanceError::InvalidMeasurement);
        }
        Ok(measured)
    }
    /// The intersection's extents along stated directions. Evidence
    /// answering another request is refused.
    pub fn measure_overlap_along(
        &self,
        request: &OverlapAlongRequest,
    ) -> Result<OverlapAlongEvidence, ProximityError> {
        let measured = crate::revision::kept(
            ("proximity", "overlap-along"),
            self.service.content(),
            request,
            || self.service.measure_overlap_along(request),
        )?;
        if measured.request() != request {
            return Err(ProximityError::InvalidMeasurement);
        }
        Ok(measured)
    }
    /// The height of an edge above the surfaces beneath it. Evidence
    /// answering another request is refused.
    pub fn measure_height_above(
        &self,
        request: &HeightAboveRequest,
    ) -> Result<HeightAboveEvidence, ProximityError> {
        let measured = crate::revision::kept(
            ("proximity", "height-above"),
            self.service.content(),
            request,
            || self.service.measure_height_above(request),
        )?;
        if measured.request() != request {
            return Err(ProximityError::InvalidMeasurement);
        }
        Ok(measured)
    }
    /// How far one object lies above others at every place. Evidence
    /// answering another request is refused.
    pub fn measure_local_heights(
        &self,
        request: &LocalHeightRequest,
    ) -> Result<LocalHeights, ProximityError> {
        let measured = crate::revision::kept(
            ("proximity", "local-heights"),
            self.service.content(),
            request,
            || self.service.measure_local_heights(request),
        )?;
        measured.answers(request)?;
        Ok(measured)
    }
    /// How water runs off a surface to its outlets. Evidence answering
    /// another request is refused.
    pub fn measure_drainage(
        &self,
        request: &DrainageRequest,
    ) -> Result<DrainageEvidence, ProximityError> {
        let measured = crate::revision::kept(
            ("proximity", "drainage"),
            self.service.content(),
            request,
            || self.service.measure_drainage(request),
        )?;
        if measured.request() != request {
            return Err(ProximityError::InvalidMeasurement);
        }
        Ok(measured)
    }
    /// The centre of the volume `object` encloses. One naming another object
    /// is refused.
    ///
    /// # Errors
    ///
    /// Whatever the service refuses the body for.
    pub fn measure_body_centre(&self, object: &ObjectId) -> Result<BodyCentre, ProximityError> {
        let measured =
            crate::timing::host("proximity", || self.service.measure_body_centre(object))?;
        if measured.object() != object {
            return Err(ProximityError::InvalidMeasurement);
        }
        Ok(measured)
    }
    /// The volume `object` encloses. A volume naming another object answers
    /// a different question and is refused.
    pub fn measure_body_volume(&self, object: &ObjectId) -> Result<BodyVolume, ProximityError> {
        let measured = crate::revision::kept(
            ("proximity", "body-volume"),
            self.service.content(),
            object,
            || self.service.measure_body_volume(object),
        )?;
        if measured.object() != object {
            return Err(ProximityError::InvalidMeasurement);
        }
        Ok(measured)
    }
    /// The surface of `object`. A surface of another object is refused.
    pub fn body_surface(&self, object: &ObjectId) -> Result<BodySurface, ProximityError> {
        let surface = crate::timing::host("proximity", || self.service.body_surface(object))?;
        if surface.object() != object {
            return Err(ProximityError::InvalidMeasurement);
        }
        Ok(surface)
    }
    /// The certified surface distance. Evidence answering another request
    /// is refused.
    pub fn measure_surface_distance(
        &self,
        request: &SurfaceDistanceRequest,
    ) -> Result<SurfaceDistanceEvidence, ProximityError> {
        let measured = crate::timing::host("proximity", || {
            self.service.measure_surface_distance(request)
        })?;
        if measured.request() != request {
            return Err(ProximityError::InvalidMeasurement);
        }
        Ok(measured)
    }
    /// The plan distance from a region. Evidence answering another request
    /// is refused.
    pub fn measure_region_distance(
        &self,
        request: &RegionDistanceRequest,
    ) -> Result<RegionDistanceEvidence, ProximityError> {
        let measured = crate::revision::kept(
            ("proximity", "region-distance"),
            self.service.content(),
            request,
            || self.service.measure_region_distance(request),
        )?;
        if measured.request() != request {
            return Err(ProximityError::InvalidMeasurement);
        }
        Ok(measured)
    }
    /// The distance from a body to a line. Evidence answering another
    /// request is refused.
    pub fn measure_line_distance(
        &self,
        request: &LineDistanceRequest,
    ) -> Result<LineDistanceEvidence, ProximityError> {
        let measured = crate::revision::kept(
            ("proximity", "line-distance"),
            self.service.content(),
            request,
            || self.service.measure_line_distance(request),
        )?;
        if measured.request() != request {
            return Err(ProximityError::InvalidMeasurement);
        }
        Ok(measured)
    }
}

crate::renamed::named! {
    struct BodyVolume { object, volume, fidelity, evidence }
    struct DrainageEvidence { request, surface, undrained, path, evidence }
    struct DrainageRequest { surface, outlets, minimum_fall }
    enum FaceDistanceError { Unsupported, Unavailable, Unmeasured(value), NoBody, NotClosed, NoFaces, InexactHost, AmbiguousFace, InvalidMeasurement, EvidenceFidelityMismatch, SameObject }
    struct FaceDistanceEvidence { request, signed, fidelity, evidence }
    struct FaceDistanceRequest { body, host, faces }
    struct HeightAboveEvidence { request, height, evidence }
    struct HeightAboveRequest { subject, surfaces, edge }
    struct LineDistanceEvidence { request, lower_metres, upper_metres, evidence }
    struct LineDistanceRequest { object, start, end, projection }
    struct OverlapAlongEvidence { request, extents, fidelity, evidence }
    struct OverlapAlongRequest { subject, counterpart, directions }
    struct ProjectedDistanceEvidence { request, lower_metres, upper_metres, enclosure, fidelity, evidence }
    enum ProximityError { Unavailable, Unmeasured(value), Refused(value), NoBody, InvalidMeasurement, EvidenceFidelityMismatch, SameObject, UnsupportedProjection, OverBudget { budget } }
    struct ProximityEvidence { request, separation_metres, penetration_metres, penetration_bound, plan_overlap_square_metres, containment, overlap_extents, hausdorff, volume, certified_separation, fidelity, evidence }
    struct ProximityRequest { subject, counterpart, projection, plan_overlap, penetration_limit }
    struct RegionDistanceEvidence { request, lower_metres, upper_metres, fidelity, evidence }
    struct RegionDistanceRequest { region, counterpart }
}

crate::renamed::nameless! {
    enum CounterpartSurface { Top, Bottom, Nearest }
    enum VerticalDirection { Either, Above, Below }
    enum VerticalSurfaces { Extents, Between { subject, counterpart } }
    enum BodyContainment { SubjectInsideCounterpart, CounterpartInsideSubject, SubjectPartInsideCounterpart, CounterpartPartInsideSubject }
    enum DrainagePath { Bounded { lower_metres, upper_metres }, NoOutlet, Unbounded }
    enum Enclosure { Outside, Inside(value), Undecided(value) }
    enum FaceClass { Top, Side, Bottom, Any }
    enum GeometryFidelity { Exact, Tessellated { chord_deviation_metres } }
    enum HeightAbove { Beneath { lower_metres, upper_metres }, Uncovered { uncovered_square_metres, edge_square_metres } }
    struct IntersectionVolume { shared, subject, counterpart, subject_outside, counterpart_outside }
    enum LineProjection { Space, Plan }
    struct OverlapExtents { axes }
    enum ProximityProjection { Minimum3d, Horizontal, Vertical { footprint_offset_metres, direction, surfaces }, PlanOverlap }
    enum SubjectSurface { Top, Bottom }
    struct VolumeInterval { lower_cubic_metres, upper_cubic_metres }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axioval_ir::SourceId;

    fn id(local: &str) -> ObjectId {
        ObjectId::new(SourceId::new("cad", "m").unwrap(), local).unwrap()
    }
    fn request() -> ProximityRequest {
        ProximityRequest::try_new(id("pipe"), id("wall")).unwrap()
    }

    /// A service answering one volume whatever it is asked.
    struct OneVolume(BodyVolume);

    /// A service answering one height whatever it is asked.
    struct OneHeight(HeightAboveEvidence);

    impl ProximityService for OneHeight {
        fn bounds(&self, _: &ObjectId) -> Result<ObjectBounds, ProximityError> {
            Err(ProximityError::Unavailable)
        }
        fn measure_proximity(
            &self,
            _: &ProximityRequest,
        ) -> Result<ProximityEvidence, ProximityError> {
            Err(ProximityError::Unavailable)
        }
        fn measure_height_above(
            &self,
            _: &HeightAboveRequest,
        ) -> Result<HeightAboveEvidence, ProximityError> {
            Ok(self.0.clone())
        }
    }

    #[test]
    fn a_height_above_names_its_request_and_stays_coherent() {
        let request = HeightAboveRequest::try_new(
            id("upstand"),
            vec![id("roof"), id("floor"), id("roof")],
            SubjectSurface::Top,
        )
        .unwrap();
        assert_eq!(request.surfaces(), &[id("floor"), id("roof")]);
        assert_eq!(
            HeightAboveRequest::try_new(id("roof"), vec![id("roof")], SubjectSurface::Top),
            Err(ProximityError::SameObject)
        );
        assert_eq!(
            HeightAboveRequest::try_new(id("roof"), Vec::new(), SubjectSurface::Top),
            Err(ProximityError::InvalidMeasurement)
        );
        let beneath = |lower_metres, upper_metres| HeightAbove::Beneath {
            lower_metres,
            upper_metres,
        };
        for incoherent in [
            beneath(-0.1, 0.1),
            beneath(0.2, 0.1),
            beneath(0.1, f64::INFINITY),
            HeightAbove::Uncovered {
                uncovered_square_metres: 0.0,
                edge_square_metres: 1.0,
            },
            HeightAbove::Uncovered {
                uncovered_square_metres: 2.0,
                edge_square_metres: 1.0,
            },
        ] {
            assert_eq!(
                HeightAboveEvidence::try_new(request.clone(), incoherent, exact()),
                Err(ProximityError::InvalidMeasurement)
            );
        }
        let measured =
            HeightAboveEvidence::try_new(request.clone(), beneath(0.12, 0.12), exact()).unwrap();
        let handle = ProximityServiceHandle::new(Arc::new(OneHeight(measured.clone())));
        assert_eq!(handle.measure_height_above(&request), Ok(measured));
        let other =
            HeightAboveRequest::try_new(id("upstand"), vec![id("roof")], SubjectSurface::Top)
                .unwrap();
        assert_eq!(
            handle.measure_height_above(&other),
            Err(ProximityError::InvalidMeasurement)
        );
    }

    /// A service answering one drainage whatever it is asked.
    struct OneDrainage(DrainageEvidence);

    impl ProximityService for OneDrainage {
        fn bounds(&self, _: &ObjectId) -> Result<ObjectBounds, ProximityError> {
            Err(ProximityError::Unavailable)
        }
        fn measure_proximity(
            &self,
            _: &ProximityRequest,
        ) -> Result<ProximityEvidence, ProximityError> {
            Err(ProximityError::Unavailable)
        }
        fn measure_drainage(
            &self,
            _: &DrainageRequest,
        ) -> Result<DrainageEvidence, ProximityError> {
            Ok(self.0.clone())
        }
    }

    #[test]
    fn a_drainage_names_its_request_and_stays_coherent() {
        let request =
            DrainageRequest::try_new(id("roof"), vec![id("drain-2"), id("drain-1")], 0.02).unwrap();
        assert_eq!(request.outlets(), &[id("drain-1"), id("drain-2")]);
        assert_eq!(
            DrainageRequest::try_new(id("roof"), vec![id("roof")], 0.0),
            Err(ProximityError::SameObject)
        );
        for fall in [-0.01, f64::NAN] {
            assert_eq!(
                DrainageRequest::try_new(id("roof"), Vec::new(), fall),
                Err(ProximityError::InvalidMeasurement)
            );
        }
        let path = DrainagePath::Bounded {
            lower_metres: 7.0,
            upper_metres: 7.1,
        };
        for (surface, undrained, path) in [
            ((100.0, 100.0), (-1.0, 0.0), path),
            ((100.0, 100.0), (0.0, f64::INFINITY), path),
            ((100.0, 100.0), (101.0, 101.0), path),
            (
                (100.0, 100.0),
                (0.0, 0.0),
                DrainagePath::Bounded {
                    lower_metres: 2.0,
                    upper_metres: 1.0,
                },
            ),
        ] {
            assert_eq!(
                DrainageEvidence::try_new(request.clone(), surface, undrained, path, exact()),
                Err(ProximityError::InvalidMeasurement)
            );
        }
        let measured = DrainageEvidence::try_new(
            request.clone(),
            (100.0, 100.0),
            (40.0, 40.0),
            DrainagePath::NoOutlet,
            exact(),
        )
        .unwrap();
        let handle = ProximityServiceHandle::new(Arc::new(OneDrainage(measured.clone())));
        assert_eq!(handle.measure_drainage(&request), Ok(measured));
        let other = DrainageRequest::try_new(id("roof"), vec![id("drain-1")], 0.02).unwrap();
        assert_eq!(
            handle.measure_drainage(&other),
            Err(ProximityError::InvalidMeasurement)
        );
    }

    #[test]
    fn a_body_volume_keeps_its_exactness_honest_and_names_its_object() {
        let tessellated = GeometryFidelity::Tessellated {
            chord_deviation_metres: 0.01,
        };
        let volume = VolumeInterval::try_new(1.0, 1.1).unwrap();
        assert_eq!(
            BodyVolume::try_new(id("wall"), volume, tessellated, exact()),
            Err(ProximityError::EvidenceFidelityMismatch)
        );
        let measured = BodyVolume::try_new(id("wall"), volume, tessellated, approximate()).unwrap();
        let handle = ProximityServiceHandle::new(Arc::new(OneVolume(measured.clone())));
        assert_eq!(handle.measure_body_volume(&id("wall")), Ok(measured));
        assert_eq!(
            handle.measure_body_volume(&id("pipe")),
            Err(ProximityError::InvalidMeasurement)
        );
    }

    impl ProximityService for OneVolume {
        fn bounds(&self, _: &ObjectId) -> Result<ObjectBounds, ProximityError> {
            Err(ProximityError::Unavailable)
        }
        fn measure_proximity(
            &self,
            _: &ProximityRequest,
        ) -> Result<ProximityEvidence, ProximityError> {
            Err(ProximityError::Unavailable)
        }
        fn measure_body_volume(&self, _: &ObjectId) -> Result<BodyVolume, ProximityError> {
            Ok(self.0.clone())
        }
    }
    fn triangle(object: &str, fidelity: GeometryFidelity) -> BodySurface {
        BodySurface::try_new(
            id(object),
            vec![[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
            vec![[0, 1, 2]],
            fidelity,
        )
        .unwrap()
    }

    fn directed(lower: f64, upper: f64) -> DirectedDistance {
        DirectedDistance::try_new(
            LengthInterval::try_new(lower, upper).unwrap(),
            [lower, 0.0, 0.0],
            [0.0; 3],
        )
        .unwrap()
    }

    /// A service answering one surface and one distance whatever it is asked.
    struct OneSurface(BodySurface, SurfaceDistanceEvidence);

    impl ProximityService for OneSurface {
        fn bounds(&self, _: &ObjectId) -> Result<ObjectBounds, ProximityError> {
            Err(ProximityError::Unavailable)
        }
        fn measure_proximity(
            &self,
            _: &ProximityRequest,
        ) -> Result<ProximityEvidence, ProximityError> {
            Err(ProximityError::Unavailable)
        }
        fn body_surface(&self, _: &ObjectId) -> Result<BodySurface, ProximityError> {
            Ok(self.0.clone())
        }
        fn measure_surface_distance(
            &self,
            _: &SurfaceDistanceRequest,
        ) -> Result<SurfaceDistanceEvidence, ProximityError> {
            Ok(self.1.clone())
        }
    }

    #[test]
    fn a_surface_refuses_corners_it_does_not_have() {
        assert_eq!(
            BodySurface::try_new(
                id("wall"),
                vec![[0.0; 3]],
                vec![[0, 1, 2]],
                GeometryFidelity::Exact
            ),
            Err(ProximityError::InvalidMeasurement)
        );
        assert_eq!(
            BodySurface::try_new(id("wall"), vec![], vec![], GeometryFidelity::Exact),
            Err(ProximityError::InvalidMeasurement)
        );
        assert_eq!(
            BodySurface::try_new(
                id("wall"),
                vec![[f64::NAN, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
                vec![[0, 1, 2]],
                GeometryFidelity::Exact
            ),
            Err(ProximityError::InvalidMeasurement)
        );
    }

    #[test]
    fn a_surface_distance_is_certified_on_exact_surfaces_only() {
        let surface = Arc::new(triangle("revised", GeometryFidelity::Exact));
        let request = SurfaceDistanceRequest::try_new(id("base"), surface.clone(), 0.001).unwrap();
        assert_eq!(
            SurfaceDistanceRequest::try_new(id("revised"), surface.clone(), 0.001),
            Err(ProximityError::SameObject)
        );
        assert_eq!(
            SurfaceDistanceRequest::try_new(id("base"), surface, -1.0),
            Err(ProximityError::InvalidMeasurement)
        );
        assert_eq!(
            SurfaceDistanceEvidence::try_new(
                request.clone(),
                directed(0.1, 0.2),
                directed(0.0, 0.1),
                approximate()
            ),
            Err(ProximityError::EvidenceFidelityMismatch)
        );
        let tessellated = Arc::new(triangle(
            "revised",
            GeometryFidelity::tessellated(0.001).unwrap(),
        ));
        let curved = SurfaceDistanceRequest::try_new(id("base"), tessellated, 0.001).unwrap();
        assert_eq!(
            SurfaceDistanceEvidence::try_new(
                curved,
                directed(0.1, 0.2),
                directed(0.0, 0.1),
                exact()
            ),
            Err(ProximityError::EvidenceFidelityMismatch)
        );

        // The two-sided distance takes each bound from the larger side, and
        // its witness from the side with the larger lower bound.
        let measured = SurfaceDistanceEvidence::try_new(
            request.clone(),
            directed(0.1, 0.15),
            directed(0.12, 0.13),
            exact(),
        )
        .unwrap();
        assert_eq!(
            measured.distance(),
            LengthInterval::try_new(0.12, 0.15).unwrap()
        );
        assert_eq!(
            measured.witness(),
            (SurfaceDirection::FromCounterpart, directed(0.12, 0.13))
        );

        let handle = ProximityServiceHandle::new(Arc::new(OneSurface(
            triangle("revised", GeometryFidelity::Exact),
            measured.clone(),
        )));
        assert!(handle.body_surface(&id("revised")).is_ok());
        assert_eq!(
            handle.body_surface(&id("other")),
            Err(ProximityError::InvalidMeasurement)
        );
        assert_eq!(handle.measure_surface_distance(&request), Ok(measured));
        let other = SurfaceDistanceRequest::try_new(
            id("other"),
            Arc::new(triangle("revised", GeometryFidelity::Exact)),
            0.001,
        )
        .unwrap();
        assert_eq!(
            handle.measure_surface_distance(&other),
            Err(ProximityError::InvalidMeasurement)
        );
    }

    /// Two exact boundaries certify a distance whatever their meshes'
    /// fidelity; a counterpart without one certifies nothing.
    #[test]
    fn a_surface_distance_between_exact_boundaries_needs_the_counterparts() {
        let tessellated = GeometryFidelity::tessellated(0.001).unwrap();
        let boundary = ExactBoundaryHandle::new(Arc::new(7_u32));
        assert_eq!(boundary.downcast_ref::<u32>(), Some(&7));
        assert_eq!(boundary.downcast_ref::<f64>(), None);
        assert_eq!(boundary, boundary.clone());
        assert_ne!(boundary, ExactBoundaryHandle::new(Arc::new(7_u32)));

        let bare = Arc::new(triangle("revised", tessellated));
        let bounded = Arc::new(triangle("revised", tessellated).with_exact_boundary(boundary));
        assert!(bare.exact_boundary().is_none());
        assert!(bounded.exact_boundary().is_some());
        let request = |surface: &Arc<BodySurface>| {
            SurfaceDistanceRequest::try_new(id("base"), surface.clone(), 0.001).unwrap()
        };
        assert_eq!(
            SurfaceDistanceEvidence::try_from_boundaries(
                request(&bare),
                directed(0.1, 0.2),
                directed(0.0, 0.1),
                exact()
            ),
            Err(ProximityError::EvidenceFidelityMismatch)
        );
        assert_eq!(
            SurfaceDistanceEvidence::try_from_boundaries(
                request(&bounded),
                directed(0.1, 0.2),
                directed(0.0, 0.1),
                approximate()
            ),
            Err(ProximityError::EvidenceFidelityMismatch)
        );
        // The mesh basis still refuses the tessellation.
        assert_eq!(
            SurfaceDistanceEvidence::try_new(
                request(&bounded),
                directed(0.1, 0.2),
                directed(0.0, 0.1),
                exact()
            ),
            Err(ProximityError::EvidenceFidelityMismatch)
        );
        let measured = SurfaceDistanceEvidence::try_from_boundaries(
            request(&bounded),
            directed(0.1, 0.2),
            directed(0.0, 0.1),
            exact(),
        )
        .unwrap();
        assert_eq!(measured.basis(), SurfaceBasis::ExactBoundary);
        assert_eq!(
            measured.distance(),
            LengthInterval::try_new(0.1, 0.2).unwrap()
        );
    }

    fn exact() -> Evidence {
        Evidence::exact(SourceId::new("cad", "m").unwrap(), "proximity:pipe:wall")
    }
    fn approximate() -> Evidence {
        Evidence {
            exact: false,
            ..exact()
        }
    }

    #[test]
    fn an_object_is_not_measured_against_itself() {
        assert_eq!(
            ProximityRequest::try_new(id("pipe"), id("pipe")),
            Err(ProximityError::SameObject)
        );
    }

    /// A tessellation cannot be presented as fact, nor exact geometry as an
    /// estimate: either would misstate what a reviewer can rely on.
    #[test]
    fn evidence_exactness_must_match_fidelity() {
        let tessellated = GeometryFidelity::tessellated(0.002).unwrap();
        assert_eq!(
            ProximityEvidence::try_new(
                request(),
                0.1,
                Some(0.0),
                Some(0.0),
                None,
                tessellated,
                exact()
            ),
            Err(ProximityError::EvidenceFidelityMismatch)
        );
        assert_eq!(
            ProximityEvidence::try_new(
                request(),
                0.1,
                Some(0.0),
                Some(0.0),
                None,
                GeometryFidelity::Exact,
                approximate()
            ),
            Err(ProximityError::EvidenceFidelityMismatch)
        );
        assert!(
            ProximityEvidence::try_new(
                request(),
                0.1,
                Some(0.0),
                Some(0.0),
                None,
                tessellated,
                approximate()
            )
            .is_ok()
        );
    }

    #[test]
    fn separated_bodies_cannot_penetrate_unless_one_contains_the_other() {
        let exact_fidelity = GeometryFidelity::Exact;
        assert_eq!(
            ProximityEvidence::try_new(
                request(),
                0.1,
                Some(0.05),
                Some(0.0),
                None,
                exact_fidelity,
                exact()
            ),
            Err(ProximityError::InvalidMeasurement)
        );
        assert!(
            ProximityEvidence::try_new(
                request(),
                0.1,
                Some(0.05),
                Some(0.0),
                Some(BodyContainment::SubjectInsideCounterpart),
                exact_fidelity,
                exact()
            )
            .is_ok()
        );
        // Touching bodies are not contained in one another.
        assert_eq!(
            ProximityEvidence::try_new(
                request(),
                0.0,
                Some(0.05),
                Some(0.0),
                Some(BodyContainment::SubjectInsideCounterpart),
                exact_fidelity,
                exact()
            ),
            Err(ProximityError::InvalidMeasurement)
        );
    }

    #[test]
    fn tessellated_separation_widens_by_the_combined_deviation() {
        let fidelity = GeometryFidelity::tessellated(0.002)
            .unwrap()
            .combined(GeometryFidelity::tessellated(0.001).unwrap());
        let measured = ProximityEvidence::try_new(
            request(),
            0.01,
            Some(0.0),
            Some(0.0),
            None,
            fidelity,
            approximate(),
        )
        .unwrap();
        let (lower, upper) = measured.separation_interval_metres();
        assert!((lower - 0.007).abs() < 1e-12 && (upper - 0.013).abs() < 1e-12);
    }

    #[test]
    fn a_vertical_offset_must_be_finite_and_non_negative() {
        for offset in [-0.1, f64::NAN, f64::INFINITY] {
            assert_eq!(
                ProximityRequest::projected(
                    id("pipe"),
                    id("wall"),
                    ProximityProjection::Vertical {
                        footprint_offset_metres: offset,
                        direction: VerticalDirection::Either,
                        surfaces: crate::VerticalSurfaces::Extents,
                    }
                ),
                Err(ProximityError::InvalidMeasurement)
            );
        }
    }

    #[test]
    fn surface_pairs_are_distinct_projections_and_nearest_takes_no_offset() {
        use crate::{CounterpartSurface, SubjectSurface, VerticalSurfaces};
        let between = |counterpart, offset| ProximityProjection::Vertical {
            footprint_offset_metres: offset,
            direction: VerticalDirection::Above,
            surfaces: VerticalSurfaces::Between {
                subject: SubjectSurface::Top,
                counterpart,
            },
        };
        let extents = ProximityProjection::Vertical {
            footprint_offset_metres: 0.0,
            direction: VerticalDirection::Above,
            surfaces: VerticalSurfaces::Extents,
        };
        assert_ne!(between(CounterpartSurface::Nearest, 0.0), extents);
        assert_ne!(
            between(CounterpartSurface::Nearest, 0.0),
            between(CounterpartSurface::Bottom, 0.0)
        );
        assert!(
            ProximityRequest::projected(
                id("pipe"),
                id("wall"),
                between(CounterpartSurface::Bottom, 0.5)
            )
            .is_ok()
        );
        assert_eq!(
            ProximityRequest::projected(
                id("pipe"),
                id("wall"),
                between(CounterpartSurface::Nearest, 0.5)
            ),
            Err(ProximityError::InvalidMeasurement)
        );
        assert_eq!(SubjectSurface::Bottom.name(), "bottom");
        assert_eq!(CounterpartSurface::Nearest.name(), "nearest");
    }

    /// Above and below are different questions.
    #[test]
    fn a_vertical_direction_distinguishes_requests() {
        let vertical = |direction| ProximityProjection::Vertical {
            footprint_offset_metres: 0.0,
            direction,
            surfaces: crate::VerticalSurfaces::Extents,
        };
        let above = vertical(VerticalDirection::Above);
        assert_ne!(above, vertical(VerticalDirection::Below));
        assert_ne!(above, vertical(VerticalDirection::Either));
        assert!(vertical(VerticalDirection::Either) < above);
    }

    /// Penetration is a question in space; a projected request cannot carry it.
    #[test]
    fn full_proximity_evidence_is_only_measured_in_space() {
        let horizontal =
            ProximityRequest::projected(id("pipe"), id("wall"), ProximityProjection::Horizontal)
                .unwrap();
        assert_eq!(
            ProximityEvidence::try_new(
                horizontal,
                0.1,
                Some(0.0),
                Some(0.0),
                None,
                GeometryFidelity::Exact,
                exact()
            ),
            Err(ProximityError::UnsupportedProjection)
        );
    }

    #[test]
    fn projected_distance_intervals_are_coherent() {
        let plan =
            ProximityRequest::projected(id("pipe"), id("wall"), ProximityProjection::PlanOverlap)
                .unwrap();
        let tessellated = GeometryFidelity::tessellated(0.002).unwrap();
        // Exact evidence is a point, related or not.
        assert!(
            ProjectedDistanceEvidence::try_new(
                plan.clone(),
                f64::INFINITY,
                f64::INFINITY,
                GeometryFidelity::Exact,
                exact()
            )
            .is_ok()
        );
        assert_eq!(
            ProjectedDistanceEvidence::try_new(
                plan.clone(),
                0.0,
                f64::INFINITY,
                GeometryFidelity::Exact,
                exact()
            ),
            Err(ProximityError::InvalidMeasurement)
        );
        // A tessellation may leave the relation open, but never claim exactness.
        assert!(
            ProjectedDistanceEvidence::try_new(
                plan.clone(),
                0.0,
                f64::INFINITY,
                tessellated,
                approximate()
            )
            .is_ok()
        );
        assert_eq!(
            ProjectedDistanceEvidence::try_new(plan, 0.0, 0.0, tessellated, exact()),
            Err(ProximityError::EvidenceFidelityMismatch)
        );
        // Bodies always have a distance in space and in plan.
        assert_eq!(
            ProjectedDistanceEvidence::try_new(
                request(),
                0.0,
                f64::INFINITY,
                tessellated,
                approximate()
            ),
            Err(ProximityError::InvalidMeasurement)
        );
        assert_eq!(
            ProjectedDistanceEvidence::try_new(request(), 0.3, 0.2, tessellated, approximate()),
            Err(ProximityError::InvalidMeasurement)
        );
    }

    /// The narrower plan axis bounds how far an intersection reaches in plan.
    /// #542: a distance in space says nothing of an enclosing body until
    /// its service does; elsewhere there is nothing to say.
    #[test]
    fn a_distance_in_space_states_whether_a_body_lies_inside_the_other() {
        let distance = |request: ProximityRequest, metres: f64| {
            ProjectedDistanceEvidence::try_new(
                request,
                metres,
                metres,
                GeometryFidelity::Exact,
                exact(),
            )
            .unwrap()
        };
        let inside = Enclosure::Inside(BodyContainment::SubjectInsideCounterpart);
        let apart = distance(request(), 0.2);
        assert_eq!(apart.enclosure(), Enclosure::UNSTATED);
        let held = apart.with_enclosure(inside).unwrap();
        assert_eq!(held.enclosure(), inside);
        // The surfaces' distance stands.
        assert_eq!(held.interval_metres(), (0.2, 0.2));
        // Surfaces that meet are at zero either way.
        let meeting = distance(request(), 0.0);
        assert_eq!(meeting.enclosure(), Enclosure::Outside);
        assert_eq!(
            meeting.with_enclosure(inside),
            Err(ProximityError::InvalidMeasurement)
        );
        let plan = ProximityRequest::projected(id("a"), id("b"), ProximityProjection::Horizontal);
        let plan = distance(plan.unwrap(), 0.2);
        assert_eq!(plan.enclosure(), Enclosure::Outside);
        assert_eq!(
            plan.with_enclosure(inside),
            Err(ProximityError::UnsupportedProjection)
        );
        // Read from a full measurement: its containment, or, between open
        // surfaces, nothing.
        let full = |penetration, containment| {
            let measured = ProximityEvidence::try_new(
                request(),
                0.2,
                penetration,
                None,
                containment,
                GeometryFidelity::Exact,
                exact(),
            )
            .unwrap();
            ProjectedDistanceEvidence::from_proximity(&measured)
                .unwrap()
                .enclosure()
        };
        let part = BodyContainment::CounterpartPartInsideSubject;
        assert_eq!(full(Some(0.3), Some(part)), Enclosure::Inside(part));
        assert_eq!(full(Some(0.0), None), Enclosure::Outside);
        assert_eq!(full(None, None), Enclosure::UNSTATED);
    }

    #[test]
    fn horizontal_extent_is_the_narrower_plan_axis() {
        let extents = OverlapExtents::new(
            LengthInterval::try_new(0.1, 0.3).unwrap(),
            LengthInterval::try_new(0.2, 0.25).unwrap(),
            LengthInterval::exact(1.0).unwrap(),
        );
        assert_eq!(
            extents.horizontal(),
            LengthInterval::try_new(0.1, 0.25).unwrap()
        );
        assert_eq!(extents.vertical(), LengthInterval::exact(1.0).unwrap());
    }

    #[test]
    fn overlap_extents_need_a_shared_volume() {
        let extents = OverlapExtents::new(
            LengthInterval::exact(0.1).unwrap(),
            LengthInterval::exact(0.1).unwrap(),
            LengthInterval::exact(0.1).unwrap(),
        );
        let measured = |separation: f64, penetration: Option<f64>| {
            ProximityEvidence::try_new(
                request(),
                separation,
                penetration,
                Some(0.0),
                None,
                GeometryFidelity::Exact,
                exact(),
            )
            .unwrap()
        };
        assert!(
            measured(0.0, Some(0.1))
                .with_overlap_extents(extents)
                .is_ok()
        );
        // Two open surfaces have no inside to share.
        assert_eq!(
            measured(0.0, None).with_overlap_extents(extents),
            Err(ProximityError::InvalidMeasurement)
        );
        // Bodies apart at the surface, neither inside the other, share nothing.
        assert_eq!(
            measured(0.2, Some(0.0)).with_overlap_extents(extents),
            Err(ProximityError::InvalidMeasurement)
        );
    }

    /// No point of a surface lies closer to the other than the separation.
    #[test]
    fn hausdorff_distance_is_never_below_the_separation() {
        let measured = ProximityEvidence::try_new(
            request(),
            0.2,
            Some(0.0),
            Some(0.0),
            None,
            GeometryFidelity::Exact,
            exact(),
        )
        .unwrap();
        assert_eq!(
            measured
                .clone()
                .with_hausdorff(LengthInterval::try_new(0.0, 0.1).unwrap()),
            Err(ProximityError::InvalidMeasurement)
        );
        assert!(
            measured
                .with_hausdorff(LengthInterval::try_new(0.2, 0.5).unwrap())
                .is_ok()
        );
    }

    /// A certified interval narrows the fidelity's to their intersection,
    /// and one missing it cannot describe the same bodies.
    #[test]
    fn a_certified_separation_narrows_the_fidelity_interval() {
        let measured = ProximityEvidence::try_new(
            request(),
            2.004,
            None,
            Some(0.0),
            None,
            GeometryFidelity::tessellated(0.005).unwrap(),
            approximate(),
        )
        .unwrap();
        assert_eq!(measured.certified_separation(), None);
        let (lower, upper) = measured.separation_interval_metres();
        assert!((lower - 1.999).abs() < 1e-12 && (upper - 2.009).abs() < 1e-12);

        let certified = measured
            .clone()
            .with_certified_separation(LengthInterval::try_new(1.999_999, 2.000_001).unwrap())
            .unwrap();
        assert_eq!(
            certified.separation_interval_metres(),
            (1.999_999, 2.000_001)
        );
        assert!(certified.certified_separation().is_some());
        // Wider on one side than the fidelity allows: the intersection.
        let clipped = measured
            .clone()
            .with_certified_separation(LengthInterval::try_new(1.5, 2.0).unwrap())
            .unwrap();
        let (lower, upper) = clipped.separation_interval_metres();
        assert!((lower - 1.999).abs() < 1e-12 && (upper - 2.0).abs() < 1e-12);
        assert_eq!(
            measured.with_certified_separation(LengthInterval::try_new(2.5, 2.6).unwrap()),
            Err(ProximityError::InvalidMeasurement)
        );
    }

    fn volume(lower: f64, upper: f64) -> VolumeInterval {
        VolumeInterval::try_new(lower, upper).unwrap()
    }

    #[test]
    fn volume_intervals_are_finite_non_negative_and_ordered() {
        for (lower, upper) in [
            (-0.1, 0.1),
            (0.2, 0.1),
            (0.0, f64::INFINITY),
            (f64::NAN, 1.0),
        ] {
            assert_eq!(
                VolumeInterval::try_new(lower, upper),
                Err(ProximityError::InvalidMeasurement)
            );
        }
        assert!(VolumeInterval::exact(0.0).unwrap().is_exact());
    }

    /// Two bodies cannot share more than the smaller of them holds.
    #[test]
    fn a_shared_volume_never_exceeds_either_body() {
        assert_eq!(
            IntersectionVolume::try_new(volume(0.5, 0.6), volume(1.0, 1.0), volume(0.4, 0.4)),
            Err(ProximityError::InvalidMeasurement)
        );
        let measured =
            IntersectionVolume::try_new(volume(0.3, 0.4), volume(1.0, 1.0), volume(0.4, 0.5))
                .unwrap();
        assert_eq!(measured.smaller(), volume(0.4, 0.5));
        let (lower, upper) = measured.ratio_of_smaller();
        assert!(lower <= 0.6 && lower > 0.599, "{lower}");
        assert!((upper - 1.0).abs() < f64::EPSILON, "{upper}");
    }

    /// A share's bounds are rounded outward, so the true share lies inside.
    #[test]
    fn a_volume_share_is_rounded_outward_and_clamped() {
        let third = volume(1.0 / 3.0, 1.0 / 3.0);
        let (lower, upper) = third.share_of(volume(1.0, 1.0));
        assert!(lower < 1.0 / 3.0 && upper > 1.0 / 3.0);
        assert_eq!(volume(0.0, 0.0).share_of(volume(0.0, 0.0)), (0.0, 1.0));
        assert!((volume(1.0, 1.0).share_of(volume(1.0, 1.0)).1 - 1.0).abs() < f64::EPSILON);
    }

    /// A body of overlapping shells is known only within wide bounds; what
    /// it has outside the other bounds its share all the same, from below
    /// always and from above where it is surely the smaller body.
    #[test]
    fn what_lies_outside_bounds_the_share() {
        // Shells of 1 and 0.5 m3 overlapping somewhere: 1 to 1.5 m3, all
        // but 0.001 m3 of it inside a room of 50 m3.
        let wide =
            IntersectionVolume::try_new(volume(0.999, 1.5), volume(1.0, 1.5), volume(50.0, 50.0))
                .unwrap();
        let (lower, upper) = wide.ratio_of_smaller();
        assert!(lower < 0.7, "{lower}");
        assert!((upper - 1.0).abs() < f64::EPSILON, "{upper}");
        let inside = wide.with_subject_outside(volume(0.0, 0.001));
        let (lower, upper) = inside.ratio_of_smaller();
        assert!(lower < 0.999 && lower > 0.998_999, "{lower}");
        assert!((upper - 1.0).abs() < f64::EPSILON, "{upper}");
        assert_eq!(inside.subject_outside(), Some(volume(0.0, 0.001)));
        assert_eq!(inside.counterpart_outside(), None);
        // At least 0.3 m3 outside: at most 0.8 of the body is shared.
        let across =
            IntersectionVolume::try_new(volume(0.2, 1.2), volume(1.0, 1.5), volume(50.0, 50.0))
                .unwrap()
                .with_subject_outside(volume(0.3, 1.3));
        let (lower, upper) = across.ratio_of_smaller();
        assert!(lower < 0.2, "{lower}");
        assert!(upper > 0.8 && upper < 0.800_001, "{upper}");
        // Read the same from the other end.
        let reversed =
            IntersectionVolume::try_new(volume(0.2, 1.2), volume(50.0, 50.0), volume(1.0, 1.5))
                .unwrap()
                .with_counterpart_outside(volume(0.3, 1.3));
        assert_eq!(reversed.ratio_of_smaller(), across.ratio_of_smaller());
        // Not surely the smaller body: nothing bounds the share from above.
        let larger =
            IntersectionVolume::try_new(volume(0.2, 1.2), volume(1.0, 1.5), volume(1.2, 1.2))
                .unwrap()
                .with_subject_outside(volume(0.3, 1.3));
        assert!((larger.ratio_of_smaller().1 - 1.0).abs() < f64::EPSILON);
        // A smaller body of no certified volume bounds nothing from below.
        let empty =
            IntersectionVolume::try_new(volume(0.0, 0.0), volume(0.0, 1.0), volume(50.0, 50.0))
                .unwrap()
                .with_subject_outside(volume(0.0, 0.0));
        assert_eq!(empty.ratio_of_smaller(), (0.0, 1.0));
    }

    #[test]
    fn an_intersection_volume_needs_a_shared_inside() {
        let measured = |separation: f64, penetration: Option<f64>, containment| {
            ProximityEvidence::try_new(
                request(),
                separation,
                penetration,
                Some(0.0),
                containment,
                GeometryFidelity::Exact,
                exact(),
            )
            .unwrap()
        };
        let shared = |lower: f64, upper: f64| {
            IntersectionVolume::try_new(volume(lower, upper), volume(1.0, 1.0), volume(8.0, 8.0))
                .unwrap()
        };
        assert!(
            measured(0.0, Some(0.1), None)
                .with_intersection_volume(shared(0.2, 0.2))
                .is_ok()
        );
        // Open surfaces enclose nothing.
        assert_eq!(
            measured(0.0, None, None).with_intersection_volume(shared(0.0, 0.0)),
            Err(ProximityError::InvalidMeasurement)
        );
        // Bodies apart at the surface share nothing unless one holds the
        // other,
        assert_eq!(
            measured(0.2, Some(0.0), None).with_intersection_volume(shared(0.1, 0.2)),
            Err(ProximityError::InvalidMeasurement)
        );
        assert!(
            measured(0.2, Some(0.0), None)
                .with_intersection_volume(shared(0.0, 0.0))
                .is_ok()
        );
        // and then they share the whole of the inner body.
        let inside = || {
            measured(
                0.2,
                Some(0.1),
                Some(BodyContainment::SubjectInsideCounterpart),
            )
        };
        assert!(inside().with_intersection_volume(shared(1.0, 1.0)).is_ok());
        assert_eq!(
            inside().with_intersection_volume(shared(0.5, 0.6)),
            Err(ProximityError::InvalidMeasurement)
        );
    }

    #[test]
    fn a_face_distance_is_between_two_objects() {
        assert_eq!(
            FaceDistanceRequest::try_new(id("pipe"), id("pipe"), FaceClass::Top),
            Err(FaceDistanceError::SameObject)
        );
        for class in [
            FaceClass::Top,
            FaceClass::Side,
            FaceClass::Bottom,
            FaceClass::Any,
        ] {
            assert_eq!(FaceClass::parse(class.name()), Some(class));
        }
        assert_eq!(FaceClass::parse("front"), None);
        let request =
            FaceDistanceRequest::try_new(id("pipe"), id("wall"), FaceClass::Side).unwrap();
        let signed = SignedDistanceInterval::try_new(-0.1, 0.2).unwrap();
        assert_eq!(
            FaceDistanceEvidence::try_new(
                request.clone(),
                signed,
                GeometryFidelity::tessellated(0.001).unwrap(),
                exact()
            ),
            Err(FaceDistanceError::EvidenceFidelityMismatch)
        );
        assert!(
            FaceDistanceEvidence::try_new(request, signed, GeometryFidelity::Exact, exact())
                .is_ok()
        );
    }

    /// A service that does not measure face distances says so.
    #[test]
    fn face_distances_are_refused_by_default() {
        struct Silent;
        impl ProximityService for Silent {
            fn bounds(&self, _: &ObjectId) -> Result<ObjectBounds, ProximityError> {
                Err(ProximityError::Unavailable)
            }
            fn measure_proximity(
                &self,
                _: &ProximityRequest,
            ) -> Result<ProximityEvidence, ProximityError> {
                Err(ProximityError::Unavailable)
            }
        }
        let request = FaceDistanceRequest::try_new(id("pipe"), id("wall"), FaceClass::Any).unwrap();
        assert_eq!(
            ProximityServiceHandle::new(Arc::new(Silent)).measure_face_distance(&request),
            Err(FaceDistanceError::Unsupported)
        );
    }

    #[test]
    fn box_gap_is_euclidean_and_zero_when_boxes_meet() {
        let a = Bounds3::try_new([0.0; 3], [1.0; 3]).unwrap();
        let b = Bounds3::try_new([4.0, 5.0, 0.0], [5.0, 6.0, 1.0]).unwrap();
        assert!((a.gap(&b) - 5.0).abs() < 1e-12);
        let touching = Bounds3::try_new([1.0, 0.0, 0.0], [2.0, 1.0, 1.0]).unwrap();
        assert!(a.gap(&touching).abs() < f64::EPSILON);
        assert_eq!(
            Bounds3::try_new([1.0, 0.0, 0.0], [0.0, 1.0, 1.0]),
            Err(ProximityError::InvalidMeasurement)
        );
    }

    #[test]
    fn region_distances_bind_their_request_and_default_to_refusal() {
        struct Nothing;
        impl ProximityService for Nothing {
            fn bounds(&self, _: &ObjectId) -> Result<ObjectBounds, ProximityError> {
                Err(ProximityError::Unavailable)
            }
            fn measure_proximity(
                &self,
                _: &ProximityRequest,
            ) -> Result<ProximityEvidence, ProximityError> {
                Err(ProximityError::Unavailable)
            }
        }
        let region = ConvexPlanRegion::try_new(vec![[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]]).unwrap();
        let request = RegionDistanceRequest::new(region, id("wall"));
        let evidence = |exact: bool| Evidence {
            source: SourceId::new("cad", "m").unwrap(),
            locator: "region".into(),
            exact,
            witness: None,
            place: None,
        };
        assert!(
            RegionDistanceEvidence::try_new(
                request.clone(),
                0.5,
                0.5,
                GeometryFidelity::Exact,
                evidence(true)
            )
            .is_ok()
        );
        // Exact evidence is a point; tessellated evidence is not exact.
        assert_eq!(
            RegionDistanceEvidence::try_new(
                request.clone(),
                0.4,
                0.5,
                GeometryFidelity::Exact,
                evidence(true)
            ),
            Err(ProximityError::InvalidMeasurement)
        );
        assert_eq!(
            RegionDistanceEvidence::try_new(
                request.clone(),
                0.4,
                0.5,
                GeometryFidelity::tessellated(0.05).unwrap(),
                evidence(true)
            ),
            Err(ProximityError::EvidenceFidelityMismatch)
        );
        assert_eq!(
            ProximityServiceHandle::new(Arc::new(Nothing)).measure_region_distance(&request),
            Err(ProximityError::UnsupportedProjection)
        );
    }

    /// Extents along stated directions: one per direction, bound to their
    /// request, refused by default.
    #[test]
    fn extents_along_directions_bind_their_request_and_default_to_refusal() {
        struct Nothing;
        impl ProximityService for Nothing {
            fn bounds(&self, _: &ObjectId) -> Result<ObjectBounds, ProximityError> {
                Err(ProximityError::Unavailable)
            }
            fn measure_proximity(
                &self,
                _: &ProximityRequest,
            ) -> Result<ProximityEvidence, ProximityError> {
                Err(ProximityError::Unavailable)
            }
        }
        /// Answers every request with the evidence for another.
        struct Other(OverlapAlongEvidence);
        impl ProximityService for Other {
            fn bounds(&self, _: &ObjectId) -> Result<ObjectBounds, ProximityError> {
                Err(ProximityError::Unavailable)
            }
            fn measure_proximity(
                &self,
                _: &ProximityRequest,
            ) -> Result<ProximityEvidence, ProximityError> {
                Err(ProximityError::Unavailable)
            }
            fn measure_overlap_along(
                &self,
                _: &OverlapAlongRequest,
            ) -> Result<OverlapAlongEvidence, ProximityError> {
                Ok(self.0.clone())
            }
        }
        let axis = |vector| MetricDirection::try_new(vector).unwrap();
        let along = |directions: Vec<MetricDirection>| {
            OverlapAlongRequest::try_new(id("pipe"), id("wall"), directions)
        };
        assert_eq!(along(Vec::new()), Err(ProximityError::InvalidMeasurement));
        assert_eq!(
            along(vec![axis([1.0, 0.0, 0.0]); 7]),
            Err(ProximityError::InvalidMeasurement)
        );
        assert_eq!(
            OverlapAlongRequest::try_new(id("pipe"), id("pipe"), vec![axis([0.0, 0.0, 1.0])]),
            Err(ProximityError::SameObject)
        );
        let request = along(vec![axis([1.0, 1.0, 0.0]), axis([0.0, 0.0, 1.0])]).unwrap();
        let extent = LengthInterval::try_new(0.01, 0.02).unwrap();
        assert_eq!(
            OverlapAlongEvidence::try_new(
                request.clone(),
                vec![extent],
                GeometryFidelity::Exact,
                exact()
            ),
            Err(ProximityError::InvalidMeasurement)
        );
        assert_eq!(
            OverlapAlongEvidence::try_new(
                request.clone(),
                vec![extent, extent],
                GeometryFidelity::tessellated(0.001).unwrap(),
                exact()
            ),
            Err(ProximityError::EvidenceFidelityMismatch)
        );
        let measured = OverlapAlongEvidence::try_new(
            request.clone(),
            vec![extent, extent],
            GeometryFidelity::Exact,
            exact(),
        )
        .unwrap();
        assert_eq!(measured.extents(), &[extent, extent]);

        assert_eq!(
            ProximityServiceHandle::new(Arc::new(Nothing)).measure_overlap_along(&request),
            Err(ProximityError::UnsupportedProjection)
        );

        let other = along(vec![axis([0.0, 1.0, 0.0]), axis([0.0, 0.0, 1.0])]).unwrap();
        assert_eq!(
            ProximityServiceHandle::new(Arc::new(Other(measured))).measure_overlap_along(&other),
            Err(ProximityError::InvalidMeasurement)
        );
    }

    fn point(metres: [f64; 3]) -> axioval_ir::WitnessPoint {
        axioval_ir::WitnessPoint::try_new(metres, 0.0).unwrap()
    }

    fn witness(kind: WitnessKind, a: [f64; 3], b: [f64; 3]) -> Witness {
        Witness::new(kind, point(a), point(b))
    }

    /// A witness is held to the measurement it witnesses: a pair not as
    /// far apart as the value, a kind the measurement does not have, or
    /// an extent of bodies sharing nothing is refused rather than framed.
    #[test]
    fn a_witness_must_witness_its_measurement() {
        let apart = || {
            ProximityEvidence::try_new(
                request(),
                0.5,
                Some(0.0),
                None,
                None,
                GeometryFidelity::Exact,
                exact(),
            )
            .unwrap()
        };
        let closest = witness(WitnessKind::Separation, [1.0, 0.0, 0.0], [1.5, 0.0, 0.0]);
        let measured = apart().with_witness(closest).unwrap();
        assert_eq!(measured.witness(), Some(&closest));
        assert_eq!(measured.evidence().witness.as_deref(), Some(&closest));
        let projected = ProjectedDistanceEvidence::from_proximity(&measured).unwrap();
        assert_eq!(projected.witness(), Some(&closest));
        let too_far = witness(WitnessKind::Separation, [1.0, 0.0, 0.0], [1.6, 0.0, 0.0]);
        assert_eq!(
            apart().with_witness(too_far),
            Err(ProximityError::InvalidMeasurement)
        );
        let deep = witness(
            WitnessKind::PenetrationIntoCounterpart,
            [1.0, 0.0, 0.0],
            [1.5, 0.0, 0.0],
        );
        assert_eq!(
            apart().with_witness(deep),
            Err(ProximityError::InvalidMeasurement)
        );
        let shared = axioval_ir::WitnessBox::try_new([0.0; 3], [1.0; 3]).unwrap();
        let extent = axioval_ir::WitnessExtent::try_new(None, shared).unwrap();
        assert_eq!(
            apart().with_witness(closest.with_extent(extent)),
            Err(ProximityError::InvalidMeasurement)
        );
        // Evidence naming a witness of its own is refused: it is checked
        // only through `with_witness`.
        assert_eq!(
            ProximityEvidence::try_new(
                request(),
                0.5,
                Some(0.0),
                None,
                None,
                GeometryFidelity::Exact,
                exact().with_witness(closest),
            ),
            Err(ProximityError::InvalidMeasurement)
        );

        let overlapping = ProximityEvidence::try_new(
            request(),
            0.0,
            Some(0.25),
            None,
            None,
            GeometryFidelity::Exact,
            exact(),
        )
        .unwrap();
        let exact_extent = |size: f64| LengthInterval::exact(size).unwrap();
        let overlapping = overlapping
            .with_overlap_extents(OverlapExtents::new(
                exact_extent(1.0),
                exact_extent(1.0),
                exact_extent(1.0),
            ))
            .unwrap();
        assert_eq!(
            overlapping.clone().with_witness(closest),
            Err(ProximityError::InvalidMeasurement)
        );
        let deep = witness(
            WitnessKind::PenetrationIntoSubject,
            [0.5, 0.5, 0.75],
            [0.5, 0.5, 0.5],
        )
        .with_extent(axioval_ir::WitnessExtent::try_new(Some(shared), shared).unwrap());
        assert_eq!(
            overlapping.clone().with_witness(deep).unwrap().witness(),
            Some(&deep)
        );
        // An outer box narrower than the measured extent cannot hold the
        // region.
        let narrow = axioval_ir::WitnessBox::try_new([0.0; 3], [0.5, 1.0, 1.0]).unwrap();
        let narrow = deep.with_extent(axioval_ir::WitnessExtent::try_new(None, narrow).unwrap());
        assert_eq!(
            overlapping.with_witness(narrow),
            Err(ProximityError::InvalidMeasurement)
        );
    }

    /// Only a distance in space is witnessed by a pair of points in space.
    #[test]
    fn a_projected_witness_must_be_a_separation_in_space() {
        let closest = witness(WitnessKind::Separation, [0.0; 3], [0.5, 0.0, 0.0]);
        let space = ProjectedDistanceEvidence::try_new(
            request(),
            0.5,
            0.5,
            GeometryFidelity::Exact,
            exact(),
        )
        .unwrap();
        assert!(space.clone().with_witness(closest).is_ok());
        let far = witness(WitnessKind::Separation, [0.0; 3], [0.7, 0.0, 0.0]);
        assert_eq!(
            space.with_witness(far),
            Err(ProximityError::InvalidMeasurement)
        );
        let plan = ProjectedDistanceEvidence::try_new(
            ProximityRequest::projected(id("pipe"), id("wall"), ProximityProjection::Horizontal)
                .unwrap(),
            0.5,
            0.5,
            GeometryFidelity::Exact,
            exact(),
        )
        .unwrap();
        assert_eq!(
            plan.with_witness(closest),
            Err(ProximityError::UnsupportedProjection)
        );
    }
}
