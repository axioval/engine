//! Models that state one frame and lie apart in it (#584).
//!
//! Sources count as sharing a frame when what they state of it agrees. A
//! model exported about another point states the same and lies elsewhere, and
//! a clash or a clearance between it and the others then finds nothing, which
//! reads as a pass. So a model whose bodies meet, in plan, none of the
//! reference model's, nor of any model that does, is warned of with the gap.
//! Two buildings of one site may lie apart on purpose.
//!
//! Where a run measured only what its rules ask about, the placements of the
//! elements tell first whether it is worth measuring every body.

use axioval::ir::message;

use axioval::engine::{EvidenceSession, ObjectFrameServiceHandle, TypeHierarchyServiceHandle};
use axioval::ir::SourceId;

use crate::digest::IntegrityRecord;

/// `[west, south, east, north]`, in metres.
type Plan = [f64; 4];

fn gap(a: &Plan, b: &Plan) -> f64 {
    let x = (a[0] - b[2]).max(b[0] - a[2]).max(0.0);
    let y = (a[1] - b[3]).max(b[1] - a[3]).max(0.0);
    x.hypot(y)
}

/// Each source lying apart from the first and from every one that reaches
/// it by a chain of overlapping plans, with how far from the nearest of them
/// and which that is.
fn apart(plans: &[(SourceId, Plan)]) -> Vec<(&SourceId, f64, &SourceId)> {
    let mut near: Vec<usize> = Vec::from_iter((!plans.is_empty()).then_some(0));
    let mut index = 0;
    while index < near.len() {
        for other in 0..plans.len() {
            if !near.contains(&other) && gap(&plans[near[index]].1, &plans[other].1) <= 0.0 {
                near.push(other);
            }
        }
        index += 1;
    }
    plans
        .iter()
        .enumerate()
        .filter(|(index, _)| !near.contains(index))
        .filter_map(|(_, (source, plan))| {
            near.iter()
                .map(|held| (source, gap(plan, &plans[*held].1), &plans[*held].0))
                .min_by(|a, b| a.1.total_cmp(&b.1))
        })
        .collect()
}

/// The plan extents of the bodies of every source with one measured.
fn measured(session: &EvidenceSession) -> Vec<(SourceId, Plan)> {
    session
        .snapshots()
        .filter_map(|snapshot| {
            let source = snapshot.source();
            let plan = crate::zones::model_extent(session, source).ok()?;
            Some((source.clone(), plan))
        })
        .collect()
}

/// The plan extents of the placements of every source's elements.
fn placed(session: &EvidenceSession) -> Vec<(SourceId, Plan)> {
    let (Some(frames), Some(hierarchy)) = (
        session.service::<ObjectFrameServiceHandle>(),
        session.service::<TypeHierarchyServiceHandle>(),
    ) else {
        return Vec::new();
    };
    session
        .snapshots()
        .filter_map(|snapshot| {
            let source = snapshot.source();
            let mut plan = [
                f64::INFINITY,
                f64::INFINITY,
                f64::NEG_INFINITY,
                f64::NEG_INFINITY,
            ];
            for object in session.project().objects() {
                if object.id.source != *source
                    || !hierarchy
                        .is_a(source, object.kind(), "IfcElement")
                        .unwrap_or(false)
                {
                    continue;
                }
                let Ok(frame) = frames.object_frame(&object.id) else {
                    continue;
                };
                let [x, y, _] = frame.frame().origin().coordinates_metres();
                plan = [
                    plan[0].min(x),
                    plan[1].min(y),
                    plan[2].max(x),
                    plan[3].max(y),
                ];
            }
            (plan[0] <= plan[2]).then(|| (source.clone(), plan))
        })
        .collect()
}

/// A warning for each model of `session` lying apart from the first.
/// `every` measures every body of the models, for a session holding only
/// some; without it the session holds them all.
pub(crate) fn warnings(
    session: &EvidenceSession,
    every: Option<impl FnOnce() -> Option<EvidenceSession>>,
) -> Vec<IntegrityRecord> {
    if session.snapshots().count() < 2 {
        return Vec::new();
    }
    let plans = match every {
        None => measured(session),
        Some(every) => {
            if apart(&placed(session)).is_empty() {
                return Vec::new();
            }
            every().map_or_else(Vec::new, |session| measured(&session))
        }
    };
    apart(&plans)
        .into_iter()
        .map(|(source, gap, nearest)| IntegrityRecord {
            wording: None,
            code: "models-apart".into(),
            severity: "warning".into(),
            message: message!("every body of {source} lies {gap:.1} m or more apart from those of {nearest} in plan, though both state the same coordinates: unless they are meant to, a rule between them, such as a clash, finds nothing", source, gap, nearest),
            locator: source.to_string(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source(name: &str) -> SourceId {
        SourceId::new("cad", name).unwrap()
    }

    #[test]
    fn a_model_is_apart_from_all_that_reach_the_first() {
        let plans = |plans: &[(&str, Plan)]| -> Vec<(SourceId, Plan)> {
            plans
                .iter()
                .map(|(name, plan)| (source(name), *plan))
                .collect()
        };
        // `c` meets `a` only through `b`; `d` meets nothing.
        let four = plans(&[
            ("a", [0.0, 0.0, 10.0, 10.0]),
            ("b", [8.0, 0.0, 20.0, 10.0]),
            ("c", [19.0, 0.0, 30.0, 10.0]),
            ("d", [33.0, 14.0, 40.0, 20.0]),
        ]);
        let found = apart(&four);
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].0, found[0].2), (&source("d"), &source("c")));
        assert!((found[0].1 - 5.0).abs() < 1e-12);
        assert!(apart(&four[..3]).is_empty());
        assert!(apart(&[]).is_empty());
    }
}
