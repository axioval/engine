//! Point clouds as context: a scan of what was built, supplied beside the
//! model as evidence and never as objects.
//!
//! A cloud is a set of samples, each with an error. What it proves differs
//! by direction, and every answer keeps the two apart:
//!
//! - **A point proves something is there.** Within the stated accuracy of
//!   every point lies a real surface, so the distance from a place to the
//!   nearest scanned surface is *at most* the distance to any point plus the
//!   accuracy. This needs no claim about the sampling.
//! - **No point proves nothing by itself.** That no surface lies nearer than
//!   the nearest point is only true where the region was sampled so densely
//!   that such a surface would have left a point. That density is read from
//!   the points around the place measured, never averaged over the cloud; a
//!   place without a point within the spacing asked for is *unsampled* and
//!   takes no part in an answer.
//!
//! The *scanned surface* an answer speaks of is therefore the part of what
//! was built that the cloud samples. A surface the scanner could not see is
//! no part of it, and nothing is said of it.
//!
//! The service answers in the coordinates the session's bodies are measured
//! in; placing a cloud there is its host's. It takes a body's surface with
//! the request and names no object of its own.

use std::sync::Arc;

use thiserror::Error;

use crate::proximity::BodySurface;

/// The prefix of every point cloud's locator:
/// `axioval:point-cloud;sha256=<digest>`.
pub const POINT_CLOUD_LOCATOR_PREFIX: &str = "axioval:point-cloud";

/// The measured values that read point clouds.
pub const POINT_CLOUD_VALUES: [&str; 5] = [
    "scan_coverage",
    "scan_deviation",
    "scan_distance",
    "scan_flatness",
    "scan_lean",
];

/// Failure to measure against the point clouds.
#[derive(Clone, Debug, Error, PartialEq)]
pub enum PointCloudError {
    /// No point lies near enough, which shows nothing.
    #[error("{}", message!("the point clouds have no point within {reach_metres} m of it, which shows neither that something is there nor that nothing is", reach_metres))]
    NoPoints {
        /// How far was looked.
        reach_metres: f64,
    },
    /// The points near it are too sparse for the spacing claimed.
    #[error("{}", message!("the point clouds are too sparse there: {value}", value = _0))]
    Sparse(String),
    /// The clouds cannot answer the request.
    #[error("{}", message!("the point clouds cannot be measured against: {value}", value = _0))]
    Unavailable(String),
    /// A request or an answer is malformed.
    #[error("point cloud measurement is invalid")]
    InvalidMeasurement,
}

/// One side of a body: its surfaces whose outward normals lie within 45
/// degrees of a direction.
#[derive(Clone, Debug, PartialEq)]
pub struct ScanSideRequest {
    surface: Arc<BodySurface>,
    direction: [f64; 3],
    reach_metres: f64,
    spacing_metres: f64,
}

impl ScanSideRequest {
    /// The side of `surface` facing `direction`, compared with the points at
    /// most `reach_metres` in front of or behind it, a place of it counted
    /// as sampled where a point lies within `spacing_metres` of it along the
    /// side. The direction must not be zero and both lengths be positive.
    pub fn try_new(
        surface: Arc<BodySurface>,
        direction: [f64; 3],
        reach_metres: f64,
        spacing_metres: f64,
    ) -> Result<Self, PointCloudError> {
        let length = direction.iter().fold(0.0_f64, |sum, part| sum.hypot(*part));
        if ![length, reach_metres, spacing_metres]
            .into_iter()
            .all(positive)
        {
            return Err(PointCloudError::InvalidMeasurement);
        }
        Ok(Self {
            surface,
            direction: direction.map(|part| part / length),
            reach_metres,
            spacing_metres,
        })
    }

    /// The body's surface.
    #[must_use]
    pub fn surface(&self) -> &BodySurface {
        &self.surface
    }

    /// The unit direction the side faces.
    #[must_use]
    pub fn direction(&self) -> [f64; 3] {
        self.direction
    }

    /// How far in front of and behind the side points are its.
    #[must_use]
    pub fn reach_metres(&self) -> f64 {
        self.reach_metres
    }

    /// The widest gap between points a sampled place may have.
    #[must_use]
    pub fn spacing_metres(&self) -> f64 {
        self.spacing_metres
    }

    /// The request as a question kept between runs shows it: the body by
    /// what its surface is and not by which object has it.
    fn shown(&self) -> impl std::fmt::Debug + use<> {
        (
            self.surface.shape_digest(),
            self.direction,
            self.reach_metres,
            self.spacing_metres,
        )
    }
}

/// The shape of what was scanned on one side of a body, whatever the side as
/// modelled looks like.
#[derive(Clone, Debug, PartialEq)]
pub struct ScanShapeEvidence {
    /// The greatest gap between the scanned surface and a straight edge laid on
    /// it; `None` where too little is scanned for one.
    pub gap: Option<(f64, f64)>,
    /// How far the plane that fits the surface best leans over the height of the
    /// side, positive outwards at the top; `None` for a side that is no wall's,
    /// or too little scanned.
    pub lean: Option<(f64, f64)>,
    pub locator: String,
}

/// How a side of a body lies to the scanned surface.
#[derive(Clone, Debug, PartialEq)]
pub struct ScanSideEvidence {
    share: (f64, f64),
    deviation: Option<(f64, f64)>,
    locator: String,
}

impl ScanSideEvidence {
    /// Bounds on the share of the side's area that is sampled, and on the
    /// greatest distance from a sampled place of it to the scanned surface:
    /// `None` exactly where no place surely is sampled.
    pub fn try_new(
        share: (f64, f64),
        deviation: Option<(f64, f64)>,
        locator: impl Into<String>,
    ) -> Result<Self, PointCloudError> {
        let locator = locator.into();
        let ordered = |(lower, upper): (f64, f64)| 0.0 <= lower && lower <= upper;
        let valid = ordered(share)
            && share.1 <= 1.0
            && deviation.is_none_or(|bounds| ordered(bounds) && bounds.1.is_finite())
            && deviation.is_some() == (share.0 > 0.0)
            && !locator.trim().is_empty();
        if !valid {
            return Err(PointCloudError::InvalidMeasurement);
        }
        Ok(Self {
            share,
            deviation,
            locator,
        })
    }

    /// Bounds on the share of the side that is sampled, 1 only where every
    /// place of it is.
    #[must_use]
    pub fn share(&self) -> (f64, f64) {
        self.share
    }

    /// Bounds on the greatest distance from a sampled place of the side to
    /// the scanned surface, in metres.
    #[must_use]
    pub fn deviation_metres(&self) -> Option<(f64, f64)> {
        self.deviation
    }

    /// The clouds measured against, and how.
    #[must_use]
    pub fn locator(&self) -> &str {
        &self.locator
    }
}

/// The least distance between a body and the scanned surface.
#[derive(Clone, Debug, PartialEq)]
pub struct ScanDistanceRequest {
    surface: Arc<BodySurface>,
    reach_metres: f64,
    spacing_metres: Option<f64>,
}

impl ScanDistanceRequest {
    /// The distance of the body of `surface` to the nearest scanned surface
    /// within `reach_metres`. `spacing_metres` is the claim that everything
    /// within the reach was scanned with no gap between points wider than
    /// it; without it nothing bounds the distance from below. Both lengths
    /// are positive.
    pub fn try_new(
        surface: Arc<BodySurface>,
        reach_metres: f64,
        spacing_metres: Option<f64>,
    ) -> Result<Self, PointCloudError> {
        if !positive(reach_metres) || !spacing_metres.is_none_or(positive) {
            return Err(PointCloudError::InvalidMeasurement);
        }
        Ok(Self {
            surface,
            reach_metres,
            spacing_metres,
        })
    }

    /// The body's surface.
    #[must_use]
    pub fn surface(&self) -> &BodySurface {
        &self.surface
    }

    /// How far points are looked for.
    #[must_use]
    pub fn reach_metres(&self) -> f64 {
        self.reach_metres
    }

    /// The widest gap between points claimed of everything within reach.
    #[must_use]
    pub fn spacing_metres(&self) -> Option<f64> {
        self.spacing_metres
    }

    /// As [`ScanSideRequest::shown`].
    fn shown(&self) -> impl std::fmt::Debug + use<> {
        (
            self.surface.shape_digest(),
            self.reach_metres,
            self.spacing_metres,
        )
    }
}

/// Bounds on the distance between a body and the scanned surface.
#[derive(Clone, Debug, PartialEq)]
pub struct ScanDistanceEvidence {
    lower_metres: f64,
    upper_metres: f64,
    locator: String,
}

impl ScanDistanceEvidence {
    /// The bounds, finite, ordered and not negative.
    pub fn try_new(
        (lower_metres, upper_metres): (f64, f64),
        locator: impl Into<String>,
    ) -> Result<Self, PointCloudError> {
        let locator = locator.into();
        if !(0.0 <= lower_metres && lower_metres <= upper_metres && upper_metres.is_finite())
            || locator.trim().is_empty()
        {
            return Err(PointCloudError::InvalidMeasurement);
        }
        Ok(Self {
            lower_metres,
            upper_metres,
            locator,
        })
    }

    /// The least the distance may be.
    #[must_use]
    pub fn lower_metres(&self) -> f64 {
        self.lower_metres
    }

    /// The most the distance may be.
    #[must_use]
    pub fn upper_metres(&self) -> f64 {
        self.upper_metres
    }

    /// The clouds measured against, and how.
    #[must_use]
    pub fn locator(&self) -> &str {
        &self.locator
    }
}

/// Trusted seam measuring bodies against point clouds.
pub trait PointCloudService: Send + Sync + 'static {
    /// What the service measures from beside its requests, for a run that
    /// keeps measurements for the next revision of its model
    /// ([`crate::KeptMeasurements`], #687): the points it holds, since a
    /// request states the body. None unless the service states it: it is
    /// then asked again in every run.
    // gate: reads
    fn content(&self) -> Option<&dyn crate::MeasuredContent> {
        None
    }

    /// How one side of a body lies to the scanned surface. A place without
    /// points near is unsampled, never far from anything.
    // gate: measures length, number
    fn measure_scanned_side(
        &self,
        request: &ScanSideRequest,
    ) -> Result<ScanSideEvidence, PointCloudError>;

    /// How flat what was scanned on a side is under a straight edge
    /// `edge_metres` long, and how far it leans. The default refuses, so a
    /// service that only compares fails closed.
    // gate: measures length
    fn measure_scanned_shape(
        &self,
        request: &ScanSideRequest,
        edge_metres: f64,
    ) -> Result<ScanShapeEvidence, PointCloudError> {
        let _ = (request, edge_metres);
        Err(PointCloudError::Unavailable(message!(
            "this point-cloud service measures no shape"
        )))
    }

    /// The least distance between a body and the scanned surface, 0 where
    /// something scanned lies in it. No point within the reach is a refusal,
    /// never a distance.
    // gate: measures length
    fn measure_scanned_distance(
        &self,
        request: &ScanDistanceRequest,
    ) -> Result<ScanDistanceEvidence, PointCloudError>;
}

/// Registry handle for a [`PointCloudService`].
#[derive(Clone)]
pub struct PointCloudServiceHandle(Arc<dyn PointCloudService>);

impl PointCloudServiceHandle {
    /// Wraps a trusted point cloud service.
    #[must_use]
    pub fn new(service: Arc<dyn PointCloudService>) -> Self {
        Self(service)
    }

    /// How the request's side lies to the scanned surface.
    pub fn measure_scanned_side(
        &self,
        request: &ScanSideRequest,
    ) -> Result<ScanSideEvidence, PointCloudError> {
        let content = self.0.content();
        crate::revision::kept(("point-cloud", "side"), content, &request.shown(), || {
            self.0.measure_scanned_side(request)
        })
    }

    /// The shape of what was scanned on a side. An answer that is no
    /// measurement is refused.
    ///
    /// # Errors
    ///
    /// [`PointCloudError::InvalidMeasurement`] for an edge without length, and
    /// whatever the service refuses.
    pub fn measure_scanned_shape(
        &self,
        request: &ScanSideRequest,
        edge_metres: f64,
    ) -> Result<ScanShapeEvidence, PointCloudError> {
        if !positive(edge_metres) {
            return Err(PointCloudError::InvalidMeasurement);
        }
        let asked = (request.shown(), edge_metres);
        let found =
            crate::revision::kept(("point-cloud", "shape"), self.0.content(), &asked, || {
                self.0.measure_scanned_shape(request, edge_metres)
            })?;
        let sound = |bounds: Option<(f64, f64)>, least: f64| {
            bounds.is_none_or(|(low, high)| {
                low.is_finite() && high.is_finite() && least <= low && low <= high
            })
        };
        if !sound(found.gap, 0.0)
            || !sound(found.lean, f64::NEG_INFINITY)
            || found.locator.trim().is_empty()
        {
            return Err(PointCloudError::InvalidMeasurement);
        }
        Ok(found)
    }

    /// The least distance between the request's body and the scanned
    /// surface. Bounds past what was asked are refused: a lower bound
    /// without the claim it rests on.
    pub fn measure_scanned_distance(
        &self,
        request: &ScanDistanceRequest,
    ) -> Result<ScanDistanceEvidence, PointCloudError> {
        let content = self.0.content();
        let answer = crate::revision::kept(
            ("point-cloud", "distance"),
            content,
            &request.shown(),
            || self.0.measure_scanned_distance(request),
        )?;
        if request.spacing_metres().is_none() && answer.lower_metres() > 0.0 {
            return Err(PointCloudError::InvalidMeasurement);
        }
        Ok(answer)
    }
}

crate::renamed::named! {
    struct ScanSideEvidence { share, deviation, locator }
    struct ScanShapeEvidence { gap, lean, locator }
    struct ScanDistanceEvidence { lower_metres, upper_metres, locator }
    enum PointCloudError { NoPoints { reach_metres }, Sparse(value), Unavailable(value), InvalidMeasurement }
}

fn positive(length: f64) -> bool {
    length.is_finite() && length > 0.0
}

/// Whether anything of `plan` reads a value measured against point clouds:
/// a host reads the clouds only then, and warns of rules reading clouds it
/// was given none of.
#[must_use]
pub fn reads_point_clouds(plan: &crate::ExecutionPlan) -> bool {
    let named = |value: Result<String, serde_json::Error>| {
        value.map_or(true, |text| {
            let text = text.to_ascii_lowercase();
            POINT_CLOUD_VALUES.iter().any(|name| text.contains(name))
        })
    };
    named(serde_json::to_string(&*plan.values))
        || named(serde_json::to_string(&plan.classifications))
        || named(serde_json::to_string(&plan.groupings))
        || named(serde_json::to_string(&plan.relations))
        || plan.rules.iter().any(|rule| {
            named(serde_json::to_string(&(&rule.selector, &rule.parameters)))
                || plan.refinements.get(&rule.id).is_some_and(|refinement| {
                    named(serde_json::to_string(&refinement.severity_overrides))
                        || named(serde_json::to_string(&refinement.categories))
                })
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_deviation_is_answered_exactly_where_something_is_sampled() {
        assert!(ScanSideEvidence::try_new((0.5, 0.6), Some((0.0, 0.1)), "l").is_ok());
        assert!(ScanSideEvidence::try_new((0.0, 0.6), None, "l").is_ok());
        for (share, deviation) in [
            ((0.5, 0.6), None),
            ((0.0, 0.6), Some((0.0, 0.1))),
            ((0.6, 0.5), Some((0.0, 0.1))),
            ((0.5, 1.1), Some((0.0, 0.1))),
            ((0.5, 0.6), Some((0.2, 0.1))),
            ((0.5, 0.6), Some((0.2, f64::INFINITY))),
        ] {
            assert_eq!(
                ScanSideEvidence::try_new(share, deviation, "l"),
                Err(PointCloudError::InvalidMeasurement)
            );
        }
    }

    #[test]
    fn a_lower_bound_without_its_claim_is_refused() {
        struct Fixed;
        impl PointCloudService for Fixed {
            fn measure_scanned_side(
                &self,
                _: &ScanSideRequest,
            ) -> Result<ScanSideEvidence, PointCloudError> {
                Err(PointCloudError::InvalidMeasurement)
            }
            fn measure_scanned_distance(
                &self,
                _: &ScanDistanceRequest,
            ) -> Result<ScanDistanceEvidence, PointCloudError> {
                ScanDistanceEvidence::try_new((0.1, 0.2), "l")
            }
        }
        let source = axioval_ir::SourceId::new("test", "a").unwrap();
        let surface = Arc::new(
            BodySurface::try_new(
                axioval_ir::ObjectId::new(source, "wall").unwrap(),
                vec![[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
                vec![[0, 1, 2]],
                crate::GeometryFidelity::Exact,
            )
            .unwrap(),
        );
        let handle = PointCloudServiceHandle::new(Arc::new(Fixed));
        let claimed = ScanDistanceRequest::try_new(surface.clone(), 1.0, Some(0.01)).unwrap();
        assert!(handle.measure_scanned_distance(&claimed).is_ok());
        let unclaimed = ScanDistanceRequest::try_new(surface.clone(), 1.0, None).unwrap();
        assert_eq!(
            handle.measure_scanned_distance(&unclaimed),
            Err(PointCloudError::InvalidMeasurement)
        );
        assert!(ScanDistanceRequest::try_new(surface.clone(), 0.0, None).is_err());
        assert!(ScanSideRequest::try_new(surface, [0.0; 3], 1.0, 1.0).is_err());
    }
}
