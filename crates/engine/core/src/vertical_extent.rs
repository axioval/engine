//! Vertical extents: the elevations of an object's bottom and top.
//!
//! ADR 0004: this seam measures. Whether two stacked slabs are far enough
//! apart, or equally spaced, is a rule's judgement over these measurements.
//!
//! An elevation is an interval. A mesh that is the object's exact shape
//! measures exactly; one that approximates curved faces measures within its
//! declared chord deviation, and a rule must decide from the whole interval,
//! never from its midpoint.
//!
//! The same seam measures an object's extent along any direction
//! ([`DirectionalExtent`]): its lowest and highest positions projected onto
//! that direction. Along an object's own placement axis this is the body's
//! depth in that axis, such as a straight wall's thickness. Vertical is the
//! special case the rest of this module names.

use std::sync::Arc;

use axioval_ir::{Evidence, ObjectId};
use thiserror::Error;

use crate::MetricDirection;

/// Failure to measure a vertical extent.
#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum VerticalExtentError {
    /// The service holds no geometry for this object.
    #[error("{}", message!("no geometry for `{value}`", value = _0))]
    UnknownObject(ObjectId),
    /// The geometry could not be measured, for example a body the host could
    /// not mesh, or an object declared to have no body.
    #[error("{}", message!("vertical extent unavailable: {value}", value = _0))]
    Unavailable(String),
    /// An elevation is non-finite, its bounds are reversed, the bottom lies
    /// above the top, or the extent names another object.
    #[error("vertical extent measurement is invalid")]
    InvalidMeasurement,
    /// Evidence reported as exact for an interval, or as inexact for points.
    #[error("vertical extent evidence does not match its exactness")]
    InexactEvidence,
}

/// An elevation in metres, known to lie in `[lower, upper]`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ElevationInterval {
    lower: f64,
    upper: f64,
}

impl ElevationInterval {
    /// An elevation interval; bounds must be finite and ordered.
    pub fn try_new(lower: f64, upper: f64) -> Result<Self, VerticalExtentError> {
        if !lower.is_finite() || !upper.is_finite() || lower > upper {
            return Err(VerticalExtentError::InvalidMeasurement);
        }
        Ok(Self { lower, upper })
    }

    /// An elevation known exactly.
    pub fn exact(metres: f64) -> Result<Self, VerticalExtentError> {
        Self::try_new(metres, metres)
    }

    /// Lowest possible elevation, in metres.
    #[must_use]
    pub fn lower_metres(&self) -> f64 {
        self.lower
    }

    /// Highest possible elevation, in metres.
    #[must_use]
    pub fn upper_metres(&self) -> f64 {
        self.upper
    }

    /// Whether the elevation is a single value.
    #[must_use]
    #[allow(clippy::float_cmp)]
    pub fn is_exact(&self) -> bool {
        self.lower == self.upper
    }
}

/// The elevations of one object's lowest and highest points, with evidence.
#[derive(Clone, Debug, PartialEq)]
pub struct VerticalExtent {
    object: ObjectId,
    bottom: ElevationInterval,
    top: ElevationInterval,
    evidence: Evidence,
}

impl VerticalExtent {
    /// A vertical extent of `object`.
    ///
    /// The bottom may not lie above the top at either bound, and the evidence
    /// is exact exactly when both elevations are: an interval cannot be exact
    /// evidence, and points cannot be approximate.
    pub fn try_new(
        object: ObjectId,
        bottom: ElevationInterval,
        top: ElevationInterval,
        evidence: Evidence,
    ) -> Result<Self, VerticalExtentError> {
        if bottom.lower > top.lower || bottom.upper > top.upper {
            return Err(VerticalExtentError::InvalidMeasurement);
        }
        let exact = bottom.is_exact() && top.is_exact();
        if evidence.exact != exact || evidence.locator.trim().is_empty() {
            return Err(VerticalExtentError::InexactEvidence);
        }
        Ok(Self {
            object,
            bottom,
            top,
            evidence,
        })
    }

    /// The measured object.
    #[must_use]
    pub fn object(&self) -> &ObjectId {
        &self.object
    }

    /// Elevation of the object's lowest point.
    #[must_use]
    pub fn bottom(&self) -> ElevationInterval {
        self.bottom
    }

    /// Elevation of the object's highest point.
    #[must_use]
    pub fn top(&self) -> ElevationInterval {
        self.top
    }

    /// Whether both elevations are known exactly.
    #[must_use]
    pub fn is_exact(&self) -> bool {
        self.evidence.exact
    }

    /// Reviewable provenance of the measurement.
    #[must_use]
    pub fn evidence(&self) -> &Evidence {
        &self.evidence
    }

    /// The height, top less bottom, as `(lower, upper)` metres sure to hold
    /// the exact difference of the two elevations.
    #[must_use]
    pub fn height_metres(&self) -> (f64, f64) {
        let (low, _) = difference(self.top.lower, self.bottom.upper);
        let (_, high) = difference(self.top.upper, self.bottom.lower);
        (low.max(0.0), high.max(0.0))
    }

    /// Bounds `(lower, upper)`, in metres, on the height of this extent that
    /// no member of `cover` spans once each is grown by `growth_metres` below
    /// its bottom and above its top: the vertical difference between this
    /// object and its counterparts.
    ///
    /// The uncovered height only grows as this extent widens and as a cover
    /// narrows, so the upper bound measures this extent at its widest
    /// against every cover at its narrowest, and the lower bound the reverse;
    /// both hold the exact value whatever the elevations are within their
    /// intervals. A cover whose narrowest extent is empty spans nothing. A
    /// growth that is negative or not finite is refused.
    pub fn uncovered_height(
        &self,
        cover: &[&VerticalExtent],
        growth_metres: f64,
    ) -> Result<(f64, f64), VerticalExtentError> {
        if !growth_metres.is_finite() || growth_metres < 0.0 {
            return Err(VerticalExtentError::InvalidMeasurement);
        }
        let upper = uncovered_length(
            (self.bottom.lower, self.top.upper),
            cover.iter().map(|extent| {
                (
                    extent.bottom.upper - growth_metres,
                    extent.top.lower + growth_metres,
                )
            }),
            true,
        );
        let lower = uncovered_length(
            (self.bottom.upper, self.top.lower),
            cover.iter().map(|extent| {
                (
                    extent.bottom.lower - growth_metres,
                    extent.top.upper + growth_metres,
                )
            }),
            false,
        );
        Ok((lower.min(upper), upper))
    }
}

/// The length of `span` outside every interval of `cover`, the upper bound
/// of each gap's rounded length when `upper`, else the lower.
fn uncovered_length(span: (f64, f64), cover: impl Iterator<Item = (f64, f64)>, upper: bool) -> f64 {
    let (start, end) = span;
    if start >= end {
        return 0.0;
    }
    let mut clipped: Vec<(f64, f64)> = cover
        .map(|(low, high)| (low.max(start), high.min(end)))
        .filter(|(low, high)| low < high)
        .collect();
    clipped.sort_by(|a, b| a.0.total_cmp(&b.0));
    let gap = |from: f64, to: f64| {
        let (low, high) = difference(to, from);
        if upper { high } else { low }.max(0.0)
    };
    let mut cursor = start;
    let mut uncovered = 0.0;
    for (low, high) in clipped {
        if low > cursor {
            uncovered += gap(cursor, low);
        }
        cursor = cursor.max(high);
    }
    if cursor < end {
        uncovered += gap(cursor, end);
    }
    uncovered
}

/// The lowest and highest positions of one object's body projected onto a
/// direction, in metres along it, with evidence.
///
/// Positions are coordinates along `direction` from the canonical origin, so
/// only their difference, the extent, means anything on its own.
#[derive(Clone, Debug, PartialEq)]
pub struct DirectionalExtent {
    object: ObjectId,
    direction: MetricDirection,
    lower: ElevationInterval,
    upper: ElevationInterval,
    evidence: Evidence,
}

impl DirectionalExtent {
    /// The extent of `object` along `direction`.
    ///
    /// As for a [`VerticalExtent`], the lowest position may not lie above
    /// the highest at either bound, and the evidence is exact exactly when
    /// both positions are points.
    pub fn try_new(
        object: ObjectId,
        direction: MetricDirection,
        lower: ElevationInterval,
        upper: ElevationInterval,
        evidence: Evidence,
    ) -> Result<Self, VerticalExtentError> {
        if lower.lower > upper.lower || lower.upper > upper.upper {
            return Err(VerticalExtentError::InvalidMeasurement);
        }
        let exact = lower.is_exact() && upper.is_exact();
        if evidence.exact != exact || evidence.locator.trim().is_empty() {
            return Err(VerticalExtentError::InexactEvidence);
        }
        Ok(Self {
            object,
            direction,
            lower,
            upper,
            evidence,
        })
    }

    /// The measured object.
    #[must_use]
    pub fn object(&self) -> &ObjectId {
        &self.object
    }

    /// The direction the body was projected onto.
    #[must_use]
    pub fn direction(&self) -> MetricDirection {
        self.direction
    }

    /// Position of the body's lowest point along the direction.
    #[must_use]
    pub fn lower(&self) -> ElevationInterval {
        self.lower
    }

    /// Position of the body's highest point along the direction.
    #[must_use]
    pub fn upper(&self) -> ElevationInterval {
        self.upper
    }

    /// The extent, highest less lowest position, as `(lower, upper)` metres
    /// sure to hold the exact difference of the two positions.
    #[must_use]
    pub fn length_metres(&self) -> (f64, f64) {
        let (low, _) = difference(self.upper.lower, self.lower.upper);
        let (_, high) = difference(self.upper.upper, self.lower.lower);
        (low.max(0.0), high.max(0.0))
    }

    /// Whether both positions are known exactly.
    #[must_use]
    pub fn is_exact(&self) -> bool {
        self.evidence.exact
    }

    /// Reviewable provenance of the measurement.
    #[must_use]
    pub fn evidence(&self) -> &Evidence {
        &self.evidence
    }
}

/// `minuend - subtrahend` as an interval sure to hold the exact difference:
/// the rounded difference, widened by one step where rounding moved it.
fn difference(minuend: f64, subtrahend: f64) -> (f64, f64) {
    let rounded = minuend - subtrahend;
    // Two-sum: the exact difference is `rounded + error`.
    let back = rounded - minuend;
    let error = (minuend - (rounded - back)) + (-subtrahend - back);
    if error > 0.0 {
        (rounded, rounded.next_up())
    } else if error < 0.0 {
        (rounded.next_down(), rounded)
    } else {
        (rounded, rounded)
    }
}

/// Which face of a body a surface measurement reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SurfaceFace {
    /// The faces looking up: on a closed body, those whose outward normal
    /// points up; on an open surface, every face not vertical.
    Top,
    /// The faces looking down: on a closed body, those whose outward
    /// normal points down; on an open surface, every face not vertical.
    Bottom,
}

/// A box sure to hold a normal of one planar piece of a face, as an
/// unnormalised vector `[x, y, z]`: each component lies in
/// `[lower[i], upper[i]]`, all scaled alike.
///
/// A planar body's piece is its triangle, and the box only bounds the
/// rounding of its cross product. A tessellated piece's box also holds every
/// normal the true surface may have over it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FaceNormal {
    lower: [f64; 3],
    upper: [f64; 3],
    turn: Option<f64>,
}

impl FaceNormal {
    /// The box `[lower, upper]`; every bound finite and ordered, and the box
    /// clear of the zero vector.
    ///
    /// # Errors
    ///
    /// [`VerticalExtentError::InvalidMeasurement`] for a bound that is not
    /// finite or not ordered, or a box holding the zero vector.
    pub fn try_new(lower: [f64; 3], upper: [f64; 3]) -> Result<Self, VerticalExtentError> {
        let valid = (0..3).all(|axis| {
            lower[axis].is_finite() && upper[axis].is_finite() && lower[axis] <= upper[axis]
        });
        let holds_zero = (0..3).all(|axis| lower[axis] <= 0.0 && 0.0 <= upper[axis]);
        if !valid || holds_zero {
            return Err(VerticalExtentError::InvalidMeasurement);
        }
        Ok(Self {
            lower,
            upper,
            turn: None,
        })
    }

    /// The exactly known normal `vector`.
    ///
    /// # Errors
    ///
    /// As [`Self::try_new`].
    pub fn exact(vector: [f64; 3]) -> Result<Self, VerticalExtentError> {
        Self::try_new(vector, vector)
    }

    /// The least value of each component.
    #[must_use]
    pub fn lower(&self) -> [f64; 3] {
        self.lower
    }

    /// The greatest value of each component.
    #[must_use]
    pub fn upper(&self) -> [f64; 3] {
        self.upper
    }

    /// The normal of a face the rounding of whose coordinates turns it by no
    /// more than `radians` ([`crate::comparison::SURFACE_ROUNDING`] at its
    /// corners). The box states the normal as computed, never widened by
    /// this; a value that is no angle states nothing.
    #[must_use]
    pub fn turned_by(self, radians: f64) -> Self {
        Self {
            turn: (radians.is_finite() && radians >= 0.0).then_some(radians),
            ..self
        }
    }

    /// How far, in radians, the rounding of the face's coordinates may turn
    /// the normal, where the service states it: a value of the normal does
    /// not tell how large the face is.
    #[must_use]
    pub fn turn(&self) -> Option<f64> {
        self.turn
    }

    /// Whether the normal is known exactly.
    #[must_use]
    #[allow(clippy::float_cmp)]
    pub fn is_exact(&self) -> bool {
        self.lower == self.upper
    }
}

/// The normals of every planar piece of one face of a body, with evidence.
/// The face is the union of the pieces, so a measurement over the face is
/// the hull of its measurement over each.
#[derive(Clone, Debug, PartialEq)]
pub struct FaceNormals {
    object: ObjectId,
    face: SurfaceFace,
    normals: Vec<FaceNormal>,
    evidence: Evidence,
}

impl FaceNormals {
    /// The normals of `object`'s `face`. A face has at least one piece, and
    /// the evidence is exact exactly when every normal is.
    ///
    /// # Errors
    ///
    /// [`VerticalExtentError::InvalidMeasurement`] for a face without
    /// pieces, [`VerticalExtentError::InexactEvidence`] for evidence that
    /// does not match the normals.
    pub fn try_new(
        object: ObjectId,
        face: SurfaceFace,
        normals: Vec<FaceNormal>,
        evidence: Evidence,
    ) -> Result<Self, VerticalExtentError> {
        if normals.is_empty() {
            return Err(VerticalExtentError::InvalidMeasurement);
        }
        let exact = normals.iter().all(FaceNormal::is_exact);
        if evidence.exact != exact || evidence.locator.trim().is_empty() {
            return Err(VerticalExtentError::InexactEvidence);
        }
        Ok(Self {
            object,
            face,
            normals,
            evidence,
        })
    }

    /// The measured object.
    #[must_use]
    pub fn object(&self) -> &ObjectId {
        &self.object
    }

    /// The face measured.
    #[must_use]
    pub fn face(&self) -> SurfaceFace {
        self.face
    }

    /// The normal of each piece of the face.
    #[must_use]
    pub fn normals(&self) -> &[FaceNormal] {
        &self.normals
    }

    /// The source and exactness of the measurement.
    #[must_use]
    pub fn evidence(&self) -> &Evidence {
        &self.evidence
    }
}

/// Which pieces of a body's boundary a piece measurement lists.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FacePieceSet {
    /// The pieces of the top face, as [`SurfaceFace::Top`] reads it.
    Top,
    /// The pieces of the bottom face, as [`SurfaceFace::Bottom`] reads it.
    Bottom,
    /// Every piece of a closed body's boundary, vertical sides included,
    /// each normal pointing out of the body. An open surface has no
    /// outside, so a service refuses it.
    Boundary,
}

impl From<SurfaceFace> for FacePieceSet {
    fn from(face: SurfaceFace) -> Self {
        match face {
            SurfaceFace::Top => Self::Top,
            SurfaceFace::Bottom => Self::Bottom,
        }
    }
}

/// One planar or smooth piece of a body's boundary: the normal boxes of
/// the triangles (or other planar parts) it is made of, each as
/// [`FaceNormal`] bounds it, and its surface area as an interval sure to
/// hold the true piece's.
///
/// Where one piece ends and the next begins is the service's: a piece
/// never spans a crease the geometry states, so a crest and the batters
/// beside it are separate pieces. Any partition is sound, since every
/// value of a piece is taken over all of its parts.
#[derive(Clone, Debug, PartialEq)]
pub struct FacePiece {
    normals: Vec<FaceNormal>,
    area: (f64, f64),
}

impl FacePiece {
    /// A piece of the parts `normals`, with an area in `[lower, upper]`
    /// square metres.
    ///
    /// # Errors
    ///
    /// [`VerticalExtentError::InvalidMeasurement`] for a piece without parts
    /// or an area not finite, negative or reversed.
    pub fn try_new(
        normals: Vec<FaceNormal>,
        lower: f64,
        upper: f64,
    ) -> Result<Self, VerticalExtentError> {
        if normals.is_empty()
            || !lower.is_finite()
            || !upper.is_finite()
            || lower < 0.0
            || lower > upper
        {
            return Err(VerticalExtentError::InvalidMeasurement);
        }
        Ok(Self {
            normals,
            area: (lower, upper),
        })
    }

    /// The normal box of each part of the piece.
    #[must_use]
    pub fn normals(&self) -> &[FaceNormal] {
        &self.normals
    }

    /// The least and greatest area the piece may have, in square metres.
    #[must_use]
    pub fn area_square_metres(&self) -> (f64, f64) {
        self.area
    }
}

/// The pieces of one set of a body's boundary, in the service's stable
/// order, with evidence.
///
/// The evidence is exact only where the service states that the pieces
/// are of the object's exact shape, so every box and area holds nothing
/// but rounding; a tessellation is never exact.
#[derive(Clone, Debug, PartialEq)]
pub struct FacePieces {
    object: ObjectId,
    set: FacePieceSet,
    pieces: Vec<FacePiece>,
    evidence: Evidence,
}

impl FacePieces {
    /// The pieces of `object`'s `set`; at least one.
    ///
    /// # Errors
    ///
    /// [`VerticalExtentError::InvalidMeasurement`] for a set without
    /// pieces, [`VerticalExtentError::InexactEvidence`] for evidence
    /// without a locator.
    pub fn try_new(
        object: ObjectId,
        set: FacePieceSet,
        pieces: Vec<FacePiece>,
        evidence: Evidence,
    ) -> Result<Self, VerticalExtentError> {
        if pieces.is_empty() {
            return Err(VerticalExtentError::InvalidMeasurement);
        }
        if evidence.locator.trim().is_empty() {
            return Err(VerticalExtentError::InexactEvidence);
        }
        Ok(Self {
            object,
            set,
            pieces,
            evidence,
        })
    }

    /// The measured object.
    #[must_use]
    pub fn object(&self) -> &ObjectId {
        &self.object
    }

    /// The set of pieces measured.
    #[must_use]
    pub fn set(&self) -> FacePieceSet {
        self.set
    }

    /// Every piece, in the service's order.
    #[must_use]
    pub fn pieces(&self) -> &[FacePiece] {
        &self.pieces
    }

    /// The source and exactness of the measurement.
    #[must_use]
    pub fn evidence(&self) -> &Evidence {
        &self.evidence
    }
}

/// A box sure to hold a point in world coordinates, in metres: each
/// coordinate lies in `[lower[i], upper[i]]`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PointBox {
    lower: [f64; 3],
    upper: [f64; 3],
}

impl PointBox {
    /// The box `[lower, upper]`; every bound finite and ordered.
    ///
    /// # Errors
    ///
    /// [`VerticalExtentError::InvalidMeasurement`] for a bound that is not
    /// finite or not ordered.
    pub fn try_new(lower: [f64; 3], upper: [f64; 3]) -> Result<Self, VerticalExtentError> {
        let valid = (0..3).all(|axis| {
            lower[axis].is_finite() && upper[axis].is_finite() && lower[axis] <= upper[axis]
        });
        if !valid {
            return Err(VerticalExtentError::InvalidMeasurement);
        }
        Ok(Self { lower, upper })
    }

    /// The exactly known point `point`.
    ///
    /// # Errors
    ///
    /// As [`Self::try_new`].
    pub fn exact(point: [f64; 3]) -> Result<Self, VerticalExtentError> {
        Self::try_new(point, point)
    }

    /// The least value of each coordinate.
    #[must_use]
    pub fn lower(&self) -> [f64; 3] {
        self.lower
    }

    /// The greatest value of each coordinate.
    #[must_use]
    pub fn upper(&self) -> [f64; 3] {
        self.upper
    }

    /// Whether the point is known exactly.
    #[must_use]
    #[allow(clippy::float_cmp)]
    pub fn is_exact(&self) -> bool {
        self.lower == self.upper
    }
}

/// One face beside a [`FaceEdge`]: the normal box of the face where it
/// meets the edge, pointing out of a closed body (up, on an open surface),
/// and on which side of the edge the face lies. `left` states that the
/// face lies where the cross product of its normal and the edge's
/// direction (from its start to its end) points; otherwise it lies the
/// other way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EdgeSide {
    normal: FaceNormal,
    left: bool,
}

impl EdgeSide {
    /// A face of normal `normal` lying `left` of the edge, as
    /// [`EdgeSide`] reads it.
    #[must_use]
    pub fn new(normal: FaceNormal, left: bool) -> Self {
        Self { normal, left }
    }

    /// The normal box of the face beside the edge.
    #[must_use]
    pub fn normal(&self) -> FaceNormal {
        self.normal
    }

    /// Whether the face lies where its normal crossed with the edge's
    /// direction points.
    #[must_use]
    pub fn left(&self) -> bool {
        self.left
    }
}

/// One straight line where pieces of a body's boundary meet: its two ends
/// and the faces beside it. A closed body's edge has two sides; an open
/// surface's border has one.
#[derive(Clone, Debug, PartialEq)]
pub struct FaceEdge {
    start: PointBox,
    end: PointBox,
    sides: Vec<EdgeSide>,
}

impl FaceEdge {
    /// The line from `start` to `end` between the faces `sides`, one or
    /// two.
    ///
    /// # Errors
    ///
    /// [`VerticalExtentError::InvalidMeasurement`] for no side or more than
    /// two.
    pub fn try_new(
        start: PointBox,
        end: PointBox,
        sides: Vec<EdgeSide>,
    ) -> Result<Self, VerticalExtentError> {
        if sides.is_empty() || sides.len() > 2 {
            return Err(VerticalExtentError::InvalidMeasurement);
        }
        Ok(Self { start, end, sides })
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

    /// The faces beside the line: two on a closed body, one on an open
    /// surface's border.
    #[must_use]
    pub fn sides(&self) -> &[EdgeSide] {
        &self.sides
    }
}

/// The edges of one body's boundary where its planar or smooth pieces
/// meet, as [`FacePieces`] tells the pieces apart, merged into straight
/// lines, in the service's stable order, with evidence.
///
/// The evidence is exact only where the service states that the edges are
/// of the object's exact shape, so every box holds nothing but rounding; a
/// tessellation is never exact.
#[derive(Clone, Debug, PartialEq)]
pub struct FaceEdges {
    object: ObjectId,
    edges: Vec<FaceEdge>,
    evidence: Evidence,
}

impl FaceEdges {
    /// The edges of `object`'s boundary; none for a body of one smooth
    /// piece.
    ///
    /// # Errors
    ///
    /// [`VerticalExtentError::InexactEvidence`] for evidence without a
    /// locator.
    pub fn try_new(
        object: ObjectId,
        edges: Vec<FaceEdge>,
        evidence: Evidence,
    ) -> Result<Self, VerticalExtentError> {
        if evidence.locator.trim().is_empty() {
            return Err(VerticalExtentError::InexactEvidence);
        }
        Ok(Self {
            object,
            edges,
            evidence,
        })
    }

    /// The measured object.
    #[must_use]
    pub fn object(&self) -> &ObjectId {
        &self.object
    }

    /// Every edge, in the service's order.
    #[must_use]
    pub fn edges(&self) -> &[FaceEdge] {
        &self.edges
    }

    /// The source and exactness of the measurement.
    #[must_use]
    pub fn evidence(&self) -> &Evidence {
        &self.evidence
    }
}

/// How thick a body is along a direction: every local thickness, the
/// length inside the body of a line along the direction, lies in `[lower,
/// upper]`. A slab of constant thickness is a point; a tapered or sloped
/// one spans the thicknesses it has.
#[derive(Clone, Debug, PartialEq)]
pub struct Thickness {
    object: ObjectId,
    direction: MetricDirection,
    lower: f64,
    upper: f64,
    evidence: Evidence,
}

impl Thickness {
    /// The thicknesses of `object` along `direction`, in `[lower, upper]`
    /// metres; the evidence is exact exactly when the bounds coincide.
    ///
    /// # Errors
    ///
    /// [`VerticalExtentError::InvalidMeasurement`] for bounds not finite,
    /// negative or reversed; [`VerticalExtentError::InexactEvidence`] for
    /// evidence that does not match them.
    pub fn try_new(
        object: ObjectId,
        direction: MetricDirection,
        lower: f64,
        upper: f64,
        evidence: Evidence,
    ) -> Result<Self, VerticalExtentError> {
        if !lower.is_finite() || !upper.is_finite() || lower < 0.0 || lower > upper {
            return Err(VerticalExtentError::InvalidMeasurement);
        }
        #[allow(clippy::float_cmp)]
        let exact = lower == upper;
        if evidence.exact != exact || evidence.locator.trim().is_empty() {
            return Err(VerticalExtentError::InexactEvidence);
        }
        Ok(Self {
            object,
            direction,
            lower,
            upper,
            evidence,
        })
    }

    /// The measured object.
    #[must_use]
    pub fn object(&self) -> &ObjectId {
        &self.object
    }

    /// The direction measured along.
    #[must_use]
    pub fn direction(&self) -> MetricDirection {
        self.direction
    }

    /// The least thickness the body may have anywhere, in metres.
    #[must_use]
    pub fn lower_metres(&self) -> f64 {
        self.lower
    }

    /// The greatest thickness the body may have anywhere, in metres.
    #[must_use]
    pub fn upper_metres(&self) -> f64 {
        self.upper
    }

    /// The source and exactness of the measurement.
    #[must_use]
    pub fn evidence(&self) -> &Evidence {
        &self.evidence
    }
}

/// Measures the vertical extents of model objects.
pub trait VerticalExtentService: Send + Sync + 'static {
    /// The elevations of `object`'s lowest and highest points.
    // gate: measures length
    fn measure_vertical_extent(
        &self,
        object: &ObjectId,
    ) -> Result<VerticalExtent, VerticalExtentError>;

    /// The lowest and highest positions of `object`'s body along
    /// `direction`.
    ///
    /// A service that measures elevations only refuses; it never answers
    /// with the vertical extent.
    // gate: measures length
    fn measure_directional_extent(
        &self,
        object: &ObjectId,
        direction: MetricDirection,
    ) -> Result<DirectionalExtent, VerticalExtentError> {
        let _ = (object, direction);
        Err(VerticalExtentError::Unavailable(
            "this service measures vertical extents only".into(),
        ))
    }

    /// How thick `object`'s body is along `direction`.
    ///
    /// A service that does not measure thicknesses refuses.
    // gate: measures length
    fn measure_thickness(
        &self,
        object: &ObjectId,
        direction: MetricDirection,
    ) -> Result<Thickness, VerticalExtentError> {
        let _ = (object, direction);
        Err(VerticalExtentError::Unavailable(
            "this service does not measure thicknesses".into(),
        ))
    }

    /// The normals of the pieces of `object`'s `face`.
    ///
    /// A service that does not measure faces refuses.
    // gate: measures plane_angle, number
    fn measure_face_normals(
        &self,
        object: &ObjectId,
        face: SurfaceFace,
    ) -> Result<FaceNormals, VerticalExtentError> {
        let _ = (object, face);
        Err(VerticalExtentError::Unavailable(
            "this service does not measure faces".into(),
        ))
    }

    /// The planar or smooth pieces of `object`'s boundary in `set`.
    ///
    /// A service that does not tell a face's pieces apart refuses; it
    /// never answers with one piece per face or per triangle it cannot
    /// group.
    // gate: measures plane_angle, area
    fn measure_face_pieces(
        &self,
        object: &ObjectId,
        set: FacePieceSet,
    ) -> Result<FacePieces, VerticalExtentError> {
        let _ = (object, set);
        Err(VerticalExtentError::Unavailable(
            "this service does not measure the pieces of faces".into(),
        ))
    }

    /// The edges where the pieces of `object`'s boundary meet, merged into
    /// straight lines: on a closed body between pieces as
    /// [`FacePieceSet::Boundary`] tells them apart, normals pointing out;
    /// on an open surface also its border, normals pointing up.
    ///
    /// A service that does not tell a body's edges apart refuses; it never
    /// answers with the edges of every triangle.
    // gate: measures length, plane_angle
    fn measure_face_edges(&self, object: &ObjectId) -> Result<FaceEdges, VerticalExtentError> {
        let _ = object;
        Err(VerticalExtentError::Unavailable(
            "this service does not measure the edges of faces".into(),
        ))
    }
}

/// Registry handle for a [`VerticalExtentService`].
#[derive(Clone)]
pub struct VerticalExtentServiceHandle(Arc<dyn VerticalExtentService>);

impl VerticalExtentServiceHandle {
    /// Wraps a trusted vertical-extent service.
    #[must_use]
    pub fn new(service: Arc<dyn VerticalExtentService>) -> Self {
        Self(service)
    }

    /// The vertical extent of `object`. An extent naming another object
    /// answers a different question and is refused.
    pub fn measure_vertical_extent(
        &self,
        object: &ObjectId,
    ) -> Result<VerticalExtent, VerticalExtentError> {
        let extent =
            crate::timing::host("vertical-extent", || self.0.measure_vertical_extent(object))?;
        if extent.object() != object {
            return Err(VerticalExtentError::InvalidMeasurement);
        }
        Ok(extent)
    }

    /// The extent of `object` along `direction`. An extent naming another
    /// object or another direction answers a different question and is
    /// refused.
    pub fn measure_directional_extent(
        &self,
        object: &ObjectId,
        direction: MetricDirection,
    ) -> Result<DirectionalExtent, VerticalExtentError> {
        let extent = crate::timing::host("vertical-extent", || {
            self.0.measure_directional_extent(object, direction)
        })?;
        if extent.object() != object || extent.direction() != direction {
            return Err(VerticalExtentError::InvalidMeasurement);
        }
        Ok(extent)
    }

    /// How thick `object` is along `direction`. A thickness naming another
    /// object or direction answers a different question and is refused.
    pub fn measure_thickness(
        &self,
        object: &ObjectId,
        direction: MetricDirection,
    ) -> Result<Thickness, VerticalExtentError> {
        let thickness = crate::timing::host("vertical-extent", || {
            self.0.measure_thickness(object, direction)
        })?;
        if thickness.object() != object || thickness.direction() != direction {
            return Err(VerticalExtentError::InvalidMeasurement);
        }
        Ok(thickness)
    }

    /// The normals of `object`'s `face`. Normals naming another object or
    /// face answer a different question and are refused.
    pub fn measure_face_normals(
        &self,
        object: &ObjectId,
        face: SurfaceFace,
    ) -> Result<FaceNormals, VerticalExtentError> {
        let normals = crate::timing::host("vertical-extent", || {
            self.0.measure_face_normals(object, face)
        })?;
        if normals.object() != object || normals.face() != face {
            return Err(VerticalExtentError::InvalidMeasurement);
        }
        Ok(normals)
    }

    /// The pieces of `object`'s `set`. Pieces naming another object or set
    /// answer a different question and are refused.
    pub fn measure_face_pieces(
        &self,
        object: &ObjectId,
        set: FacePieceSet,
    ) -> Result<FacePieces, VerticalExtentError> {
        let pieces = crate::timing::host("vertical-extent", || {
            self.0.measure_face_pieces(object, set)
        })?;
        if pieces.object() != object || pieces.set() != set {
            return Err(VerticalExtentError::InvalidMeasurement);
        }
        Ok(pieces)
    }

    /// The edges of `object`'s boundary. Edges naming another object
    /// answer a different question and are refused.
    pub fn measure_face_edges(&self, object: &ObjectId) -> Result<FaceEdges, VerticalExtentError> {
        let edges = crate::timing::host("vertical-extent", || self.0.measure_face_edges(object))?;
        if edges.object() != object {
            return Err(VerticalExtentError::InvalidMeasurement);
        }
        Ok(edges)
    }
}

crate::renamed::nameless! {
    struct ElevationInterval { lower, upper }
    struct FaceNormal { lower, upper, turn }
    struct PointBox { lower, upper }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axioval_ir::SourceId;

    fn id(local: &str) -> ObjectId {
        ObjectId::new(SourceId::new("cad", "m").unwrap(), local).unwrap()
    }

    fn exact() -> Evidence {
        Evidence::exact(SourceId::new("cad", "m").unwrap(), "vertical-extent:a")
    }

    fn point(value: f64) -> ElevationInterval {
        ElevationInterval::exact(value).unwrap()
    }

    #[test]
    fn a_normal_states_its_turn_and_stays_exact() {
        let up = FaceNormal::try_new([0.0, 0.0, 1.0], [0.0, 0.0, 1.0]).unwrap();
        assert_eq!(up.turn(), None);
        let turned = up.turned_by(1e-8);
        assert_eq!(turned.turn(), Some(1e-8));
        assert!(turned.is_exact());
        for nonsense in [f64::NAN, f64::INFINITY, -1.0] {
            assert_eq!(up.turned_by(nonsense).turn(), None);
        }
    }

    #[test]
    fn exactness_and_intervals_must_agree() {
        assert!(VerticalExtent::try_new(id("a"), point(0.0), point(0.2), exact()).is_ok());
        let widened = ElevationInterval::try_new(0.199, 0.201).unwrap();
        assert_eq!(
            VerticalExtent::try_new(id("a"), point(0.0), widened, exact()),
            Err(VerticalExtentError::InexactEvidence)
        );
        let mut approximate = exact();
        approximate.exact = false;
        assert!(VerticalExtent::try_new(id("a"), point(0.0), widened, approximate.clone()).is_ok());
        assert_eq!(
            VerticalExtent::try_new(id("a"), point(0.0), point(0.2), approximate),
            Err(VerticalExtentError::InexactEvidence)
        );
    }

    #[test]
    fn incoherent_elevations_are_refused() {
        assert_eq!(
            ElevationInterval::try_new(1.0, 0.0),
            Err(VerticalExtentError::InvalidMeasurement)
        );
        assert_eq!(
            ElevationInterval::try_new(f64::NAN, 0.0),
            Err(VerticalExtentError::InvalidMeasurement)
        );
        assert_eq!(
            VerticalExtent::try_new(id("a"), point(1.0), point(0.0), exact()),
            Err(VerticalExtentError::InvalidMeasurement)
        );
    }

    struct Other;
    impl VerticalExtentService for Other {
        fn measure_vertical_extent(
            &self,
            _: &ObjectId,
        ) -> Result<VerticalExtent, VerticalExtentError> {
            VerticalExtent::try_new(id("b"), point(0.0), point(1.0), exact())
        }
    }

    fn extent(bottom: (f64, f64), top: (f64, f64)) -> VerticalExtent {
        let mut evidence = exact();
        #[allow(clippy::float_cmp)]
        {
            evidence.exact = bottom.0 == bottom.1 && top.0 == top.1;
        }
        VerticalExtent::try_new(
            id("a"),
            ElevationInterval::try_new(bottom.0, bottom.1).unwrap(),
            ElevationInterval::try_new(top.0, top.1).unwrap(),
            evidence,
        )
        .unwrap()
    }

    #[test]
    #[allow(clippy::float_cmp)]
    fn the_uncovered_height_is_what_no_grown_cover_spans() {
        let wall = extent((0.0, 0.0), (3.0, 3.0));
        // Nothing covers the whole height.
        assert_eq!(wall.uncovered_height(&[], 0.0).unwrap(), (3.0, 3.0));
        // Two overlapping covers leave 0.5 m at the bottom and 0.25 m at the top.
        let low = extent((0.5, 0.5), (2.0, 2.0));
        let high = extent((1.5, 1.5), (2.75, 2.75));
        assert_eq!(
            wall.uncovered_height(&[&high, &low], 0.0).unwrap(),
            (0.75, 0.75)
        );
        // Grown by 0.25 m the covers reach the top and 0.25 m from the bottom.
        assert_eq!(
            wall.uncovered_height(&[&high, &low], 0.25).unwrap(),
            (0.25, 0.25)
        );
        // A cover beyond the extent spans none of it.
        let above = extent((4.0, 4.0), (5.0, 5.0));
        assert_eq!(wall.uncovered_height(&[&above], 0.5).unwrap(), (3.0, 3.0));
        assert!(wall.uncovered_height(&[], -0.1).is_err());
        assert!(wall.uncovered_height(&[], f64::NAN).is_err());
    }

    #[test]
    fn an_uncertain_extent_bounds_its_uncovered_height_from_both_sides() {
        let wall = extent((-0.01, 0.01), (2.99, 3.01));
        let cover = extent((-0.01, 0.01), (1.99, 2.01));
        let (lower, upper) = wall.uncovered_height(&[&cover], 0.0).unwrap();
        // Exactly 1 m at the nominal elevations; the narrowest wall against
        // the widest cover leaves 0.98 m, the widest against the narrowest 1.04 m.
        assert!((lower - 0.98).abs() < 1e-9 && (upper - 1.04).abs() < 1e-9);
        let (short, tall) = wall.height_metres();
        assert!((short - 2.98).abs() < 1e-9 && (tall - 3.02).abs() < 1e-9);
    }

    #[test]
    fn an_extent_of_another_object_is_refused() {
        let handle = VerticalExtentServiceHandle::new(Arc::new(Other));
        assert_eq!(
            handle.measure_vertical_extent(&id("a")),
            Err(VerticalExtentError::InvalidMeasurement)
        );
    }

    fn along(vector: [f64; 3]) -> MetricDirection {
        MetricDirection::try_new(vector).unwrap()
    }

    #[test]
    fn a_service_measuring_elevations_only_refuses_directions() {
        let handle = VerticalExtentServiceHandle::new(Arc::new(Other));
        assert!(matches!(
            handle.measure_directional_extent(&id("a"), along([0.0, 1.0, 0.0])),
            Err(VerticalExtentError::Unavailable(_))
        ));
    }

    #[test]
    fn directional_exactness_and_order_must_agree() {
        let y = along([0.0, 1.0, 0.0]);
        let extent =
            DirectionalExtent::try_new(id("a"), y, point(0.1), point(0.4), exact()).unwrap();
        let (low, high) = extent.length_metres();
        // 0.4 - 0.1 rounds, so the interval holds the exact difference.
        assert!(low <= 0.3 && 0.3 <= high && high - low <= 2.0 * f64::EPSILON);
        assert_eq!(
            DirectionalExtent::try_new(id("a"), y, point(0.4), point(0.1), exact()),
            Err(VerticalExtentError::InvalidMeasurement)
        );
        let widened = ElevationInterval::try_new(0.39, 0.41).unwrap();
        assert_eq!(
            DirectionalExtent::try_new(id("a"), y, point(0.1), widened, exact()),
            Err(VerticalExtentError::InexactEvidence)
        );
        let exact_length = DirectionalExtent::try_new(id("a"), y, point(1.0), point(1.5), exact())
            .unwrap()
            .length_metres();
        assert_eq!(exact_length, (0.5, 0.5));
    }

    struct Sideways;
    impl VerticalExtentService for Sideways {
        fn measure_vertical_extent(
            &self,
            object: &ObjectId,
        ) -> Result<VerticalExtent, VerticalExtentError> {
            VerticalExtent::try_new(object.clone(), point(0.0), point(1.0), exact())
        }
        fn measure_directional_extent(
            &self,
            object: &ObjectId,
            _: MetricDirection,
        ) -> Result<DirectionalExtent, VerticalExtentError> {
            DirectionalExtent::try_new(
                object.clone(),
                along([1.0, 0.0, 0.0]),
                point(0.0),
                point(1.0),
                exact(),
            )
        }
    }

    #[test]
    fn an_extent_along_another_direction_is_refused() {
        let handle = VerticalExtentServiceHandle::new(Arc::new(Sideways));
        assert!(
            handle
                .measure_directional_extent(&id("a"), along([1.0, 0.0, 0.0]))
                .is_ok()
        );
        assert_eq!(
            handle.measure_directional_extent(&id("a"), along([0.0, 1.0, 0.0])),
            Err(VerticalExtentError::InvalidMeasurement)
        );
    }
}
