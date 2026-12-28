//! What a barrier leaves open along its length: the openings in it, the
//! places one can stand on, and the gap beneath it (#628, #623).
//!
//! ADR 0004: this seam measures. How wide an opening may be, or from which
//! height a ledge is dangerous, is a rule's judgement.
//!
//! A barrier runs in straight *runs* from corner to corner; every answer is
//! told per run, whether the barrier is one body or many, level or rising
//! with a stair. Heights are taken above the surfaces it stands on or
//! beside, at the same place along it. Where no surface is found the part is
//! told apart with the reason ([`BarrierGap`]), never measured from another
//! level.

use axioval_ir::{Evidence, ObjectId};
use thiserror::Error;

/// What is asked of a barrier.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BarrierQuestion {
    /// The largest opening of each run ([`BarrierOpening`]).
    Openings,
    /// The parts to stand on ([`Foothold`]): with at least `room` metres free
    /// above them, at least `depth` metres deep, and running no steeper along
    /// the barrier than `steepest` radians.
    Footholds {
        room: f64,
        depth: f64,
        steepest: f64,
    },
    /// The gap beneath it ([`BarrierUnderside`]). Parts reaching down to the
    /// surface over no more than `supports` metres are left out, and breaks in
    /// the underside of no more than `bridged` metres are passed over.
    Underside { supports: f64, bridged: f64 },
}

/// One question about one barrier.
#[derive(Clone, Debug, PartialEq)]
pub struct BarrierRequest {
    pub barrier: ObjectId,
    /// The surfaces it stands on or beside, whose tops heights are taken
    /// from.
    pub surfaces: Vec<ObjectId>,
    /// The heights above the surfaces asked about, in metres; the upper one
    /// may be infinite. For the underside, the band its distance is held
    /// against.
    pub band: (f64, f64),
    /// How far beside the barrier a surface may end, in plan, in metres.
    pub reach: f64,
    /// How far past its last upright a run may reach, as a handrail does,
    /// without that part counting, in metres.
    pub overhang: f64,
    pub question: BarrierQuestion,
}

/// The largest opening of one run that reaches into the band.
///
/// Lengths are bounds in metres. A run without any has a sphere of zero.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BarrierOpening {
    /// The diameter of the largest sphere that passes.
    pub sphere: (f64, f64),
    /// The clear width between the bars to either side of that sphere, level
    /// along the run.
    pub width: (f64, f64),
    /// The clear height between what lies below and above it.
    pub height: (f64, f64),
    /// The length of the run.
    pub run: f64,
    /// The middle of the sphere in the plane of the barrier.
    pub at: [f64; 3],
}

/// A part of a run one can stand on. Lengths are bounds in metres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Foothold {
    /// How deep it is across the run at most, free of what stands on it.
    pub depth: (f64, f64),
    /// How long it is along the run.
    pub length: (f64, f64),
    /// Its least and greatest height above the surface.
    pub lowest: (f64, f64),
    pub highest: (f64, f64),
    /// How steeply it runs along the barrier, in radians.
    pub slope: f64,
    /// Whether it surely is as deep, and within the band, as asked.
    pub certain: bool,
    pub at: [f64; 3],
}

/// The gap beneath one run. Lengths are bounds in metres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BarrierUnderside {
    pub least: (f64, f64),
    pub greatest: (f64, f64),
    /// How much of the run was measured, and how much of that lies in the
    /// band.
    pub length: (f64, f64),
    pub band_length: (f64, f64),
    pub least_at: [f64; 3],
    pub greatest_at: [f64; 3],
}

/// A part of the barrier nothing is told of.
#[derive(Clone, Debug, PartialEq)]
pub struct BarrierGap {
    /// Why, in plain words.
    pub why: String,
    pub at: [f64; 3],
}

/// The answer to a question, one entry per run, or per foothold.
#[derive(Clone, Debug, PartialEq)]
pub enum BarrierFindings {
    Openings(Vec<BarrierOpening>),
    Footholds(Vec<Foothold>),
    Underside(Vec<BarrierUnderside>),
}

/// What was measured of a barrier.
#[derive(Clone, Debug, PartialEq)]
pub struct BarrierEvidence {
    pub request: BarrierRequest,
    pub found: BarrierFindings,
    pub gaps: Vec<BarrierGap>,
    pub evidence: Evidence,
}

/// Why nothing is told of a barrier.
#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum BarrierError {
    #[error("{}", message!("the barrier is not measured: {value}", value = _0))]
    Unavailable(String),
    #[error("the guard service answered for another barrier than asked")]
    ResponseRequestMismatch,
}

impl BarrierEvidence {
    /// Whether every bound is a finite interval and the answer is of the kind
    /// asked for.
    pub(crate) fn answers(&self, request: &BarrierRequest) -> bool {
        let ordered = |bounds: &(f64, f64)| {
            bounds.0.is_finite() && bounds.1.is_finite() && bounds.0 <= bounds.1
        };
        let held = match (&self.found, request.question) {
            (BarrierFindings::Openings(found), BarrierQuestion::Openings) => {
                found.iter().all(|opening| {
                    [&opening.sphere, &opening.width, &opening.height]
                        .into_iter()
                        .all(ordered)
                })
            }
            (BarrierFindings::Footholds(found), BarrierQuestion::Footholds { .. }) => {
                found.iter().all(|foothold| {
                    [
                        &foothold.depth,
                        &foothold.length,
                        &foothold.lowest,
                        &foothold.highest,
                    ]
                    .into_iter()
                    .all(ordered)
                })
            }
            (BarrierFindings::Underside(found), BarrierQuestion::Underside { .. }) => {
                found.iter().all(|under| {
                    [
                        &under.least,
                        &under.greatest,
                        &under.length,
                        &under.band_length,
                    ]
                    .into_iter()
                    .all(ordered)
                })
            }
            _ => false,
        };
        held && self.request == *request && !self.evidence.locator.trim().is_empty()
    }
}

crate::renamed::named! {
    struct BarrierRequest { barrier, surfaces, band, reach, overhang, question }
    struct BarrierGap { why, at }
    struct BarrierEvidence { request, found, gaps, evidence }
    enum BarrierFindings { Openings(found), Footholds(found), Underside(found) }
    enum BarrierError { Unavailable(why), ResponseRequestMismatch }
}
crate::renamed::nameless!(BarrierQuestion, BarrierOpening, Foothold, BarrierUnderside);
