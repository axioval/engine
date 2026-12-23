//! What the findings of a large group cite (#579): each the first few
//! others, and one or two of them the whole group.

mod common;

use std::collections::BTreeSet;

use axioval_engine::{CapabilityEvaluation, RuleCapability};
use axioval_ir::Finding;
use axioval_ir::contract::ParameterValue;
use axioval_rules::{ConsistentValue, NumberingConsistency, UniqueValue, reference};

use common::{Model, boolean, integer, kind, number, property, rule, string};

const FEW: usize = 20;

static UNIQUE: common::Held = common::Held(&UniqueValue, &reference::UniqueValue);
static CONSISTENT: common::Held = common::Held(&ConsistentValue, &reference::ConsistentValue);
static NUMBERING: common::Held =
    common::Held(&NumberingConsistency, &reference::NumberingConsistency);

/// `objects` spaces, each stating the text `name` gives its place, and the
/// `level` it gives where it gives one.
fn spaces(
    objects: usize,
    name: impl Fn(usize) -> String,
    level: impl Fn(usize) -> Option<f64>,
) -> Model {
    (0..objects).fold(Model::default(), |model, at| {
        let id = id(at);
        let model = model
            .object(&id, "space")
            .text(&id, "Pset", "Name", &name(at));
        match level(at) {
            Some(level) => model.value(
                &id,
                "Pset",
                "Level",
                axioval_ir::PropertyValue::Decimal(level),
            ),
            None => model,
        }
    })
}

fn id(at: usize) -> String {
    format!("s{at:04}")
}

fn check(
    capability: &dyn RuleCapability,
    model: &Model,
    parameters: Vec<(&str, ParameterValue)>,
) -> CapabilityEvaluation {
    model.clone().evaluate_measured(
        capability,
        &rule(capability.id(), kind("space"), parameters),
        |_| {},
    )
}

/// The ids of the group a finding states: its subject and what it relates.
fn group(finding: &Finding) -> BTreeSet<String> {
    finding
        .object_id()
        .into_iter()
        .chain(&finding.related)
        .map(|object| object.local_id.clone())
        .collect()
}

fn all(objects: usize) -> BTreeSet<String> {
    (0..objects).map(id).collect()
}

fn of<'a>(evaluation: &'a CapabilityEvaluation, object: &str) -> &'a Finding {
    evaluation
        .findings()
        .iter()
        .find(|finding| finding.object_id().unwrap().local_id == object)
        .unwrap()
}

/// Findings of `evaluation` citing more than the few.
fn whole(evaluation: &CapabilityEvaluation) -> Vec<String> {
    evaluation
        .findings()
        .iter()
        .filter(|finding| finding.related.len() > FEW)
        .map(|finding| finding.object_id().unwrap().local_id.clone())
        .collect()
}

#[test]
fn the_first_object_of_a_value_cites_all_that_share_it() {
    let named = vec![("property", property(Some("Pset"), "Name"))];
    // As many as are cited whole by each member, and one more.
    for (objects, citing_all) in [(21, vec![]), (22, vec![id(0)]), (300, vec![id(0)])] {
        let model = spaces(objects, |_| "Same".into(), |_| None);
        let evaluation = check(&UNIQUE, &model, named.clone());
        assert_eq!(evaluation.findings().len(), objects);
        assert_eq!(whole(&evaluation), citing_all);
        assert_eq!(group(of(&evaluation, &id(0))), all(objects));
        for finding in evaluation.findings() {
            assert_eq!(
                finding.message,
                format!(
                    "Pset.Name `Same` is also used by {} other object(s)",
                    objects - 1
                )
            );
            // The way to the whole group.
            if finding.object_id().unwrap().local_id != id(0) {
                assert_eq!(finding.related[0].local_id, id(0));
                assert_eq!(finding.related.len(), FEW);
            }
            // Its own evidence is always there.
            let own = &finding.object_id().unwrap().local_id;
            assert!(finding.evidence.iter().any(|e| e.locator.contains(own)));
        }
    }
}

/// Rounded values are a group; values within a tolerance are none, so no
/// finding says it cites all.
#[test]
fn a_tolerance_counts_all_and_cites_the_first_few() {
    let level = |extra: (&'static str, ParameterValue)| {
        vec![("property", property(Some("Pset"), "Level")), extra]
    };
    #[allow(clippy::cast_precision_loss)]
    let model = spaces(60, |_| "x".into(), |at| Some(3.0 + at as f64 * 1e-4));
    let within = check(&UNIQUE, &model, level(("tolerance", number(0.1))));
    assert_eq!(within.findings().len(), 60);
    assert!(whole(&within).is_empty());
    for finding in within.findings() {
        assert!(
            finding
                .message
                .ends_with("is also used by 59 other object(s) (within tolerance 0.1)"),
            "{}",
            finding.message
        );
        assert_eq!(finding.related.len(), FEW);
    }
    let rounded = check(&UNIQUE, &model, level(("decimals", integer(1))));
    assert_eq!(whole(&rounded), [id(0)]);
}

/// The first object cites those that differ from it, the first of those the
/// others: the two hold the whole group.
#[test]
fn two_findings_hold_a_group_that_disagrees() {
    let model = spaces(
        100,
        |_| "Mark".into(),
        |at| Some(if at < 60 { 1.0 } else { 2.0 }),
    );
    let parameters = vec![
        ("key", property(Some("Pset"), "Name")),
        ("value", property(Some("Pset"), "Level")),
    ];
    let evaluation = check(&CONSISTENT, &model, parameters.clone());
    assert_eq!(evaluation.findings().len(), 100);
    assert_eq!(whole(&evaluation), [id(0), id(60)]);
    let mut both = group(of(&evaluation, &id(0)));
    both.extend(group(of(&evaluation, &id(60))));
    assert_eq!(both, all(100));
    for finding in evaluation.findings() {
        assert!([id(0), id(60)].contains(&finding.related[0].local_id));
    }

    // A value of its own each: the message names the first few of them.
    #[allow(clippy::cast_precision_loss)]
    let model = spaces(50, |_| "Mark".into(), |at| Some(at as f64));
    let evaluation = check(&CONSISTENT, &model, parameters);
    let message = &of(&evaluation, &id(30)).message;
    assert!(
        message.contains("have 0, 1, 2,") && message.ends_with(", 19 and 29 more"),
        "{message}"
    );
}

/// Under a tolerance the first outlier cites the group, and the others it.
#[test]
fn the_first_outlier_cites_the_group() {
    let model = spaces(
        100,
        |_| "Mark".into(),
        |at| Some(if at < 60 { 1.0 } else { 2.0 }),
    );
    let evaluation = check(
        &CONSISTENT,
        &model,
        vec![
            ("key", property(Some("Pset"), "Name")),
            ("value", property(Some("Pset"), "Level")),
            ("tolerance", number(0.5)),
        ],
    );
    assert_eq!(evaluation.findings().len(), 40);
    assert_eq!(whole(&evaluation), [id(60)]);
    assert_eq!(group(of(&evaluation, &id(60))), all(100));
    let flagged: BTreeSet<_> = evaluation
        .findings()
        .iter()
        .map(|finding| finding.object_id().unwrap())
        .collect();
    for finding in &evaluation.findings()[1..] {
        assert_eq!(finding.related.len(), FEW);
        // The first object it cites that has a finding too is that outlier.
        let first = finding.related.iter().find(|one| flagged.contains(one));
        assert_eq!(first.unwrap().local_id, id(60));
    }
}

/// Numbers share the objects below a gap, the holders of the prefix they
/// depart from, or a scope of mixed prefixes.
#[test]
fn the_first_departing_number_cites_the_whole_group() {
    let numbered = |options: Vec<(&'static str, ParameterValue)>| {
        let mut parameters = vec![
            ("property", property(Some("Pset"), "Name")),
            ("pattern", string(r"(\d+)")),
        ];
        parameters.extend(options);
        parameters
    };
    let split = |at: usize, low: usize| if at < low { "101" } else { "203" }.to_owned();
    let uneven = spaces(100, |at| split(at, 60), |_| None);
    let prefix = check(
        &NUMBERING,
        &uneven,
        numbered(vec![("prefix_length", integer(1))]),
    );
    let gap = check(
        &NUMBERING,
        &uneven,
        numbered(vec![("gap_free", boolean(true))]),
    );
    for evaluation in [prefix, gap] {
        assert_eq!(evaluation.findings().len(), 40);
        assert_eq!(whole(&evaluation), [id(60)]);
        let cited = &of(&evaluation, &id(60)).related;
        assert_eq!(cited.len(), 60);
        // The others cite the first of the same objects.
        for finding in &evaluation.findings()[1..] {
            assert_eq!(finding.related, cited[..FEW]);
        }
    }
    let mixed = check(
        &NUMBERING,
        &spaces(100, |at| split(at, 50), |_| None),
        numbered(vec![("prefix_length", integer(1))]),
    );
    assert_eq!(mixed.findings().len(), 100);
    assert_eq!(whole(&mixed), [id(0)]);
    assert_eq!(group(of(&mixed, &id(0))), all(100));
}

/// What the findings of a value cite grows with their number, not with its
/// square.
#[test]
fn what_is_cited_grows_with_the_findings() {
    let cited = |objects: usize| -> usize {
        let model = spaces(objects, |_| "Same".into(), |_| None);
        let named = vec![("property", property(Some("Pset"), "Name"))];
        check(&UniqueValue, &model, named)
            .findings()
            .iter()
            .map(|finding| finding.related.len() + finding.evidence.len())
            .sum()
    };
    assert!(cited(1_500) < 50 * 1_500);
    assert!(cited(3_000) < 50 * 3_000);
}
