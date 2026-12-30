//! What a rule compared for every object, passes included (#701).
#![allow(missing_docs)]

mod generated;

use std::collections::BTreeSet;
use std::path::Path;

use axioval::engine::draft::ExpressionTraces;
use axioval::engine::{
    ExecutionPlan, JudgedAs, ObjectComparison, ObjectComparisons, Runtime, compile,
};
use axioval::ifc_geometry as geometry;
use axioval::ir::{Report, Scope};

fn plan(case: &str) -> ExecutionPlan {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../fixtures/parity/cases")
        .join(case);
    let read = |name: &str| std::fs::read_to_string(folder.join(name)).unwrap();
    let definitions = serde_json::from_str(&read("definitions.json")).unwrap();
    let ruleset = serde_json::from_str(&read("ruleset.json")).unwrap();
    compile(
        &axioval::default_registry().unwrap(),
        &[definitions],
        &ruleset,
    )
    .unwrap()
}

/// The report of `case` on the generated building, and what was recorded.
fn run(case: &str, recorders: Option<(&ObjectComparisons, &ExpressionTraces)>) -> Report {
    let model = generated::building(2).into_bytes();
    let session = axioval::ifc::import_ifc_session("model.ifc", &model).unwrap();
    let source = session.snapshots().next().unwrap().source().clone();
    let bytes = geometry::ModelBytes::from([(source, model)]);
    let (mut session, _) =
        geometry::attach(session, &bytes, geometry::Options::meshes(false)).unwrap();
    if let Some((comparisons, traces)) = recorders {
        let snapshots: Vec<_> = session.snapshots().cloned().collect();
        session = session
            .with_host_service(comparisons.clone(), &snapshots)
            .and_then(|session| session.with_host_service(traces.clone(), &snapshots))
            .unwrap();
    }
    Runtime::new(axioval::default_registry().unwrap())
        .run_session(&session, plan(case))
        .unwrap()
}

fn of<'r>(kept: &'r [ObjectComparison], rule: &str) -> Vec<&'r ObjectComparison> {
    kept.iter().filter(|one| one.rule == rule).collect()
}

/// Recording changes no report, and holds what each finding compared.
#[test]
fn every_finding_with_a_comparison_is_among_the_recorded() {
    let (mut passed, mut missing) = (0, Vec::new());
    let cases = std::fs::read_dir(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/parity/cases"),
    )
    .unwrap()
    .map(|entry| entry.unwrap().file_name().into_string().unwrap());
    for case in cases.filter(|case| case != "unmeshed") {
        let case = &*case;
        let (recorder, traces) = (ObjectComparisons::new(), ExpressionTraces::new());
        let report = run(case, Some((&recorder, &traces)));
        let plain = run(case, None);
        assert_eq!(
            serde_json::to_string(&report).unwrap(),
            serde_json::to_string(&plain).unwrap(),
            "{case}"
        );
        let kept = recorder.take();
        passed += kept
            .iter()
            .filter(|one| one.verdict == JudgedAs::Passed)
            .count();
        let expressions: BTreeSet<String> =
            traces.take().into_iter().map(|trace| trace.rule).collect();
        for finding in report.findings() {
            let (Some(comparison), Scope::Object(object)) = (&finding.comparison, &finding.scope)
            else {
                continue;
            };
            let rule = finding.rule_id.to_string();
            let known = of(&kept, &rule).iter().any(|one| {
                one.object == *object
                    && one.verdict == JudgedAs::Failed
                    && one.comparison.as_ref() == Some(&**comparison)
            });
            // An expression rule's are in its trace.
            if !known && !expressions.contains(&rule) {
                missing.push(format!("{case} {rule} {object}: {comparison:?}"));
            }
        }
    }
    assert!(missing.is_empty(), "{}", missing.join("\n"));
    assert!(passed > 20, "{passed}");
}

/// The diameter of a free circle is part of what is measured: a room it fits
/// passes without a number, and one it does not states the largest.
#[test]
fn a_free_circle_says_that_its_limit_is_measured() {
    let recorder = ObjectComparisons::new();
    run("floors", Some((&recorder, &ExpressionTraces::new())));
    let kept = recorder.take();
    let circles: Vec<_> = kept
        .iter()
        .filter(|one| one.rule.starts_with("ff-circle"))
        .collect();
    assert!(!circles.is_empty());
    for one in &circles {
        assert!(
            one.measured_with
                .iter()
                .any(|name| name == "diameter_metres")
        );
        match one.verdict {
            JudgedAs::Passed => assert!(one.comparison.is_none()),
            // None where no path from an entrance reaches a place it fits.
            JudgedAs::Failed => {
                assert_eq!(one.is_limit_measured(), one.comparison.is_some());
            }
            JudgedAs::NotEvaluated => {}
        }
    }
    let has = |verdict| circles.iter().any(|one| one.verdict == verdict);
    assert!(
        has(JudgedAs::Passed) && has(JudgedAs::Failed),
        "{circles:?}"
    );
}
