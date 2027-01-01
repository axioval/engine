//! Stable finding identities, and decisions carried over by them.
#![allow(missing_docs)]

use axioval_ir::{
    ChangedFacet, Decision, DecisionError, DecisionStatus, Decisions, Evidence, EvidenceCheck,
    ExternalId, Finding, FindingId, IdentityError, NotEvaluated, NotEvaluatedReason, Object,
    ObjectId, Project, Report, RuleId, Scope, Severity, SourceId, finding_ids,
};
use serde_json::json;

const STABLE: &str = "stable";

fn source(document: &str) -> SourceId {
    SourceId::new("test", document).unwrap()
}

fn id(document: &str, local: u64) -> ObjectId {
    ObjectId::new(source(document), format!("#{local}")).unwrap()
}

/// A wall and a slab with stable aliases and a door without, numbered from
/// `first`: two numberings are two exports of one model.
fn project(document: &str, first: u64) -> Project {
    let alias = |value: &str| ExternalId::new(STABLE, value).unwrap();
    Project::new(vec![
        Object::new(id(document, first), "wall").with_external_id(alias("W")),
        Object::new(id(document, first + 1), "slab").with_external_id(alias("S")),
        Object::new(id(document, first + 2), "door"),
    ])
    .unwrap()
}

/// A wall resting badly on the slab, a door missing a property, and an
/// outcome that could not be evaluated.
fn report(document: &str, first: u64) -> Report {
    let wall = Finding::new(
        RuleId::new("contact").unwrap(),
        id(document, first),
        Severity::Error,
        "wall does not rest on the slab",
    )
    .with_related([id(document, first + 1)])
    .with_evidence([Evidence::exact(source(document), "contact:1")]);
    let door = Finding::new(
        RuleId::new("rating").unwrap(),
        id(document, first + 2),
        Severity::Warning,
        "rating is missing",
    );
    Report {
        findings: vec![wall, door],
        not_evaluated: vec![NotEvaluated {
            explanation: None,
            wording: None,
            rule_id: RuleId::new("headroom").unwrap(),
            scope: Scope::Project,
            reason: NotEvaluatedReason::MissingService,
            message: "no geometry".into(),
            location: None,
        }],
        ..Report::default()
    }
}

fn identified(document: &str, first: u64) -> Report {
    let mut report = report(document, first);
    report
        .identify_findings(&project(document, first), STABLE)
        .unwrap();
    report
}

fn at(date: &str) -> axioval_ir::DateTime {
    date.parse().unwrap()
}

fn decision(finding: &Finding, status: DecisionStatus) -> Decision {
    Decision::new(
        finding.id.unwrap(),
        status,
        "A. Reviewer",
        at("2026-09-27T08:00:00Z"),
    )
    .unwrap()
    .with_basis(finding)
}

#[test]
fn identities_survive_renumbering_where_objects_have_stable_aliases() {
    let (before, after) = (identified("a", 1), identified("a", 100));
    // The wall and slab keep their aliases; the door has none, so its
    // identity follows its local id and does not survive.
    assert_eq!(before.findings[0].id, after.findings[0].id);
    assert_ne!(before.findings[1].id, after.findings[1].id);
    // A revision saved under another file name keeps the aliased identity.
    assert_eq!(before.findings[0].id, identified("b", 1).findings[0].id);
}

#[test]
fn a_key_repeated_across_sources_is_qualified_to_stay_unique() {
    let mut objects: Vec<_> = project("a", 1).objects().cloned().collect();
    objects.extend(project("b", 1).objects().cloned());
    let federated = Project::new(objects).unwrap();
    let mut both = report("a", 1);
    both.findings.extend(report("b", 1).findings);
    let ids = finding_ids(&both, &federated, STABLE).unwrap();
    assert_ne!(ids[0], ids[2]);
    // Alone, the wall's identity is unqualified.
    assert_ne!(ids[0], identified("a", 1).findings[0].id.unwrap());
}

/// #580: an object of one source related to one of another, and the other way
/// round, under one stable alias.
#[test]
fn two_objects_of_one_alias_citing_each_other_are_two_findings() {
    let mut objects: Vec<_> = project("a", 1).objects().cloned().collect();
    objects.extend(project("b", 1).objects().cloned());
    let federated = Project::new(objects).unwrap();
    let shares = |document: &str, other: &str| {
        Finding::new(
            RuleId::new("unique").unwrap(),
            id(document, 1),
            Severity::Error,
            "`W` is also used by 1 other object(s)",
        )
        .with_related([id(other, 1)])
    };
    let both = Report {
        findings: vec![shares("a", "b"), shares("b", "a")],
        ..Report::default()
    };
    let ids = finding_ids(&both, &federated, STABLE).unwrap();
    assert_ne!(ids[0], ids[1]);
    // Each is the same finding whichever comes first.
    let turned = Report {
        findings: both.findings.iter().rev().cloned().collect(),
        ..Report::default()
    };
    let again = finding_ids(&turned, &federated, STABLE).unwrap();
    assert_eq!([again[1], again[0]], ids[..]);
}

mod distinct {
    use super::*;
    use axioval_ir::not_evaluated_ids;
    use proptest::prelude::*;
    use std::collections::BTreeSet;

    /// Three sources that share their aliases and local ids.
    const SOURCES: [&str; 3] = ["a", "b", "c"];

    fn federated() -> Project {
        let objects = SOURCES
            .iter()
            .flat_map(|source| project(source, 1).objects().cloned().collect::<Vec<_>>());
        Project::new(objects.collect()).unwrap()
    }

    fn scope() -> impl Strategy<Value = Scope> {
        prop_oneof![
            8 => (0..3_usize, 1..4_u64).prop_map(|(at, local)| Scope::Object(id(SOURCES[at], local))),
            1 => (0..3_usize).prop_map(|at| Scope::Source(source(SOURCES[at]))),
            1 => Just(Scope::Project),
        ]
    }

    /// Messages, some ending like a key qualified by a source or an ordinal.
    fn message() -> impl Strategy<Value = String> {
        prop::sample::select(vec![
            "m",
            "m\ntest:a",
            "m\ntest:a\ntest:a",
            "m\n1",
            "m\ntest:a\n1",
        ])
        .prop_map(str::to_owned)
    }

    fn findings() -> impl Strategy<Value = Vec<Finding>> {
        let related = prop::collection::vec((0..3_usize, 1..4_u64), 0..3);
        let finding = (scope(), related, message()).prop_map(|(scope, related, message)| {
            let mut finding = Finding::new(
                RuleId::new("rule").unwrap(),
                id("a", 1),
                Severity::Error,
                message,
            );
            finding.scope = scope;
            finding.with_related(
                related
                    .into_iter()
                    .map(|(at, local)| id(SOURCES[at], local)),
            )
        });
        prop::collection::vec(finding, 1..25)
    }

    proptest! {
        /// Whatever a report holds, no two of its outcomes share an identity,
        /// and one whose key no other has keeps the identity it has alone.
        #[test]
        fn identities_in_one_report_are_distinct(findings in findings()) {
            let project = federated();
            let of = |findings: Vec<Finding>| {
                let report = Report { findings, ..Report::default() };
                finding_ids(&report, &project, STABLE).unwrap()
            };
            let ids = of(findings.clone());
            let distinct: BTreeSet<_> = ids.iter().copied().collect();
            prop_assert_eq!(distinct.len(), ids.len());
            let alone: Vec<_> = findings.iter().map(|one| of(vec![one.clone()])[0]).collect();
            for (at, own) in alone.iter().enumerate() {
                if alone.iter().filter(|other| *other == own).count() == 1 {
                    prop_assert_eq!(ids[at], *own);
                }
            }
        }

        #[test]
        fn so_are_those_of_what_was_not_evaluated(
            outcomes in prop::collection::vec((scope(), message()), 1..25)
        ) {
            let not_evaluated: Vec<_> = outcomes
                .into_iter()
                .map(|(scope, message)| NotEvaluated {
                    explanation: None,
                    wording: None,
                    rule_id: RuleId::new("rule").unwrap(),
                    scope,
                    reason: NotEvaluatedReason::MissingService,
                    message,
                    location: None,
                })
                .collect();
            let count = not_evaluated.len();
            let report = Report { not_evaluated, ..Report::default() };
            let ids = not_evaluated_ids(&report, &federated(), STABLE).unwrap();
            prop_assert_eq!(ids.into_iter().collect::<BTreeSet<_>>().len(), count);
        }
    }
}

#[test]
fn identifying_a_report_from_another_project_is_refused() {
    let mut report = report("a", 1);
    let error = report
        .identify_findings(&project("b", 1), STABLE)
        .unwrap_err();
    assert!(matches!(error, IdentityError::UnknownObject(id) if id.source.document == "a"));
    assert!(report.findings.iter().all(|finding| finding.id.is_none()));
}

#[test]
fn an_identity_reads_back_from_its_text() {
    let id = identified("a", 1).findings[0].id.unwrap();
    assert_eq!(id.to_string().parse::<FindingId>().unwrap(), id);
    assert!(matches!(
        "not-a-uuid".parse::<FindingId>(),
        Err(IdentityError::NotAnIdentity(_))
    ));
}

#[test]
fn a_report_without_identities_or_decisions_serializes_as_before() {
    let text = serde_json::to_value(report("a", 1)).unwrap();
    let finding = &text["findings"][0];
    assert!(finding.get("id").is_none(), "{finding}");
    assert!(finding.get("decision").is_none(), "{finding}");
    assert!(text.get("stale_decisions").is_none(), "{text}");
}

#[test]
fn a_decided_report_round_trips() {
    let mut report = identified("a", 1);
    let decisions = Decisions::new([
        decision(&report.findings[0], DecisionStatus::Accepted).with_comment("agreed")
    ])
    .unwrap();
    report.apply_decisions(&decisions).unwrap();
    let text = serde_json::to_value(&report).unwrap();
    assert_eq!(
        text["findings"][0]["id"],
        json!(report.findings[0].id.unwrap().to_string())
    );
    assert_eq!(
        text["findings"][0]["decision"],
        json!({"status": "accepted", "author": "A. Reviewer",
               "date": "2026-09-27T08:00:00Z", "comment": "agreed", "evidence": "unchanged"})
    );
    let back: Report = serde_json::from_value(text).unwrap();
    assert_eq!(back, report);
}

#[test]
fn revision_two_carries_revision_ones_decisions_and_lists_stale_ones() {
    let first = identified("a", 1);
    let decisions = Decisions::new([
        decision(&first.findings[0], DecisionStatus::Accepted),
        decision(&first.findings[1], DecisionStatus::Rejected),
    ])
    .unwrap();

    // Revision 2 renumbers everything: the wall's finding is still there
    // under its identity; the door's, keyed by its local id, is not.
    let mut second = identified("a", 100);
    second.apply_decisions(&decisions).unwrap();
    let wall = second.findings[0].decision.as_ref().unwrap();
    assert_eq!(wall.status, DecisionStatus::Accepted);
    assert_eq!(wall.evidence, EvidenceCheck::Unchanged);
    assert!(second.findings[1].decision.is_none());
    assert_eq!(second.stale_decisions().len(), 1);
    assert_eq!(
        second.stale_decisions()[0].finding,
        first.findings[1].id.unwrap()
    );
    // Nothing is hidden: every finding and outcome is still reported.
    assert_eq!(second.findings.len(), 2);
    assert_eq!(second.not_evaluated.len(), 1);
}

#[test]
fn a_changed_severity_or_evidence_is_flagged() {
    let first = identified("a", 1);
    let decisions =
        Decisions::new([decision(&first.findings[0], DecisionStatus::Accepted)]).unwrap();
    let mut second = identified("a", 100);
    second.findings[0].severity = Severity::Warning;
    second.findings[0].evidence.push(Evidence {
        source: source("a"),
        locator: "contact:2".into(),
        exact: false,
        witness: None,
        place: None,
    });
    second.apply_decisions(&decisions).unwrap();
    let decision = second.findings[0].decision.as_ref().unwrap();
    assert_eq!(decision.evidence, EvidenceCheck::Changed);
    let changes: Vec<_> = decision
        .changes
        .iter()
        .map(|change| (change.facet, change.decided.as_str(), change.now.as_str()))
        .collect();
    assert_eq!(
        changes,
        [
            (ChangedFacet::Severity, "error", "warning"),
            (ChangedFacet::Evidence, "1", "2"),
            (ChangedFacet::InexactEvidence, "0", "1"),
        ]
    );
}

#[test]
fn a_renumbered_evidence_locator_is_not_a_change() {
    let first = identified("a", 1);
    let decisions =
        Decisions::new([decision(&first.findings[0], DecisionStatus::Accepted)]).unwrap();
    let mut second = identified("a", 100);
    second.findings[0].evidence[0].locator = "contact:57".into();
    second.apply_decisions(&decisions).unwrap();
    assert_eq!(
        second.findings[0].decision.as_ref().unwrap().evidence,
        EvidenceCheck::Unchanged
    );
}

#[test]
fn a_decision_without_a_basis_cannot_tell_whether_anything_changed() {
    let mut report = identified("a", 1);
    let bare = Decision::new(
        report.findings[0].id.unwrap(),
        DecisionStatus::Rejected,
        "A. Reviewer",
        at("2026-09-27T08:00:00Z"),
    )
    .unwrap();
    report
        .apply_decisions(&Decisions::new([bare]).unwrap())
        .unwrap();
    let decision = report.findings[0].decision.as_ref().unwrap();
    assert_eq!(decision.evidence, EvidenceCheck::Unknown);
    assert!(decision.changes.is_empty());
}

#[test]
fn decisions_are_refused_for_a_report_without_identities() {
    let identified = identified("a", 1);
    let decisions =
        Decisions::new([decision(&identified.findings[0], DecisionStatus::Accepted)]).unwrap();
    let mut plain = report("a", 1);
    assert!(matches!(
        plain.apply_decisions(&decisions),
        Err(DecisionError::Unidentified(_))
    ));
    // No decisions need no identities.
    plain.apply_decisions(&Decisions::default()).unwrap();
}

#[test]
fn applying_again_replaces_earlier_decisions() {
    let mut report = identified("a", 1);
    let decisions =
        Decisions::new([decision(&report.findings[0], DecisionStatus::Accepted)]).unwrap();
    report.apply_decisions(&decisions).unwrap();
    report.apply_decisions(&Decisions::default()).unwrap();
    assert!(report.findings[0].decision.is_none());
    assert!(report.stale_decisions().is_empty());
}

#[test]
fn decisions_are_unique_ordered_and_authored() {
    let report = identified("a", 1);
    let wall = decision(&report.findings[0], DecisionStatus::Accepted);
    let door = decision(&report.findings[1], DecisionStatus::Rejected);
    assert_eq!(
        Decisions::new([wall.clone(), wall.clone()]),
        Err(DecisionError::Duplicate(wall.finding))
    );
    let decisions = Decisions::new([door.clone(), wall.clone()]).unwrap();
    let order: Vec<_> = decisions.decisions().iter().map(|d| d.finding).collect();
    let mut sorted = order.clone();
    sorted.sort();
    assert_eq!(order, sorted);
    assert!(matches!(
        Decision::new(
            wall.finding,
            DecisionStatus::Open,
            " ",
            at("2026-09-27T08:00:00Z")
        ),
        Err(DecisionError::BlankAuthor(_))
    ));

    // Recording replaces the decision about the same finding.
    let mut decisions = decisions;
    let reopened = Decision {
        status: DecisionStatus::Open,
        ..wall.clone()
    };
    assert_eq!(decisions.record(reopened).unwrap(), Some(wall.clone()));
    assert_eq!(
        decisions.get(wall.finding).unwrap().status,
        DecisionStatus::Open
    );
    assert_eq!(decisions.decisions().len(), 2);
}

#[test]
fn a_decisions_file_is_read_strictly() {
    let report = identified("a", 1);
    let id = report.findings[0].id.unwrap().to_string();
    let file = json!({"decisions": [{
        "finding": id, "status": "rejected", "author": "A. Reviewer",
        "date": "2026-09-27T08:00:00Z", "comment": "false positive"
    }]});
    let decisions: Decisions = serde_json::from_value(file.clone()).unwrap();
    assert_eq!(serde_json::to_value(&decisions).unwrap(), file);

    for bad in [
        json!({"decisions": [], "extra": 1}),
        json!({"decisions": [{"finding": id, "status": "maybe", "author": "A",
                              "date": "2026-09-27T08:00:00Z"}]}),
        json!({"decisions": [{"finding": id, "status": "open", "author": "",
                              "date": "2026-09-27T08:00:00Z"}]}),
        json!({"decisions": [{"finding": id, "status": "open", "author": "A",
                              "date": "2026-09-27T08:00:00"}]}),
        json!({"decisions": [
            {"finding": id, "status": "open", "author": "A", "date": "2026-09-27T08:00:00Z"},
            {"finding": id, "status": "accepted", "author": "B", "date": "2026-09-27T09:00:00Z"}
        ]}),
    ] {
        assert!(
            serde_json::from_value::<Decisions>(bad.clone()).is_err(),
            "{bad}"
        );
    }
}

#[test]
fn assignee_due_date_priority_and_labels_are_carried_to_the_finding() {
    let mut report = identified("a", 1);
    let decided = decision(&report.findings[0], DecisionStatus::Open)
        .with_assignee("C. Engineer")
        .with_due_date(at("2026-10-15T17:00:00+02:00"))
        .with_priority("Critical")
        .with_labels(["structure", "site visit"]);
    let decisions = Decisions::new([decided.clone()]).unwrap();
    let text = serde_json::to_value(&decisions).unwrap();
    assert_eq!(text["decisions"][0]["assigned_to"], "C. Engineer");
    assert_eq!(
        text["decisions"][0]["due_date"],
        "2026-10-15T17:00:00+02:00"
    );
    let back: Decisions = serde_json::from_value(text).unwrap();
    assert_eq!(back, decisions);

    report.apply_decisions(&decisions).unwrap();
    let carried = report.findings[0].decision.as_ref().unwrap();
    assert_eq!(carried.assigned_to.as_deref(), Some("C. Engineer"));
    assert_eq!(carried.due_date, decided.due_date);
    assert_eq!(carried.priority.as_deref(), Some("Critical"));
    assert_eq!(carried.labels, ["structure", "site visit"]);
    let text = serde_json::to_value(&report).unwrap();
    assert_eq!(
        text["findings"][0]["decision"]["labels"],
        json!(["structure", "site visit"])
    );
    let back: Report = serde_json::from_value(text).unwrap();
    assert_eq!(back, report);
}

#[test]
fn decisions_without_review_fields_serialize_byte_identically() {
    let file = r#"{"decisions":[{"finding":"5c1f0c9e-6a0b-5d53-9a8e-2f3b8f6c1d20","status":"rejected","author":"A. Reviewer","date":"2026-09-27T08:00:00Z","comment":"a lining","basis":{"rule_id":"contact","message":"m","severity":"error","evidence":3,"inexact_evidence":0}}]}"#;
    let decisions: Decisions = serde_json::from_str(file).unwrap();
    assert_eq!(serde_json::to_string(&decisions).unwrap(), file);
    let report = r##"{"findings":[{"id":"5c1f0c9e-6a0b-5d53-9a8e-2f3b8f6c1d20","rule_id":"contact","object_id":{"source":{"system":"test","document":"a"},"local_id":"#1"},"severity":"error","message":"m","evidence":[],"decision":{"status":"accepted","author":"A. Reviewer","date":"2026-09-27T08:00:00Z","comment":"agreed","evidence":"unknown"}}],"not_evaluated":[]}"##;
    let parsed: Report = serde_json::from_str(report).unwrap();
    assert_eq!(serde_json::to_string(&parsed).unwrap(), report);
}

#[test]
fn a_blank_assignee_priority_or_label_is_refused() {
    let report = identified("a", 1);
    let base = decision(&report.findings[0], DecisionStatus::Open);
    for (decided, field) in [
        (base.clone().with_assignee(" "), "assigned_to"),
        (base.clone().with_priority(""), "priority"),
        (base.clone().with_labels(["ok", " "]), "labels"),
    ] {
        assert_eq!(
            Decisions::new([decided.clone()]),
            Err(DecisionError::Blank {
                finding: decided.finding,
                field
            })
        );
        assert!(Decisions::default().record(decided).is_err());
    }
}

#[test]
fn a_comment_thread_round_trips_and_a_single_comment_stays_as_it_was() {
    let mut report = identified("a", 1);
    let thread = decision(&report.findings[0], DecisionStatus::Accepted)
        .with_comment("agreed")
        .with_reply(axioval_ir::DecisionComment::new(
            "B. Engineer",
            at("2026-09-28T08:00:00Z"),
            "the drawing shows a lining",
        ))
        .with_reply(
            axioval_ir::DecisionComment::new("C. Site", at("2026-09-29T08:00:00Z"), "checked")
                .with_id("7e1d2c3b-4a59-4687-9a1b-2c3d4e5f6a7b".parse().unwrap()),
        );
    let decisions = Decisions::new([thread]).unwrap();
    let text = serde_json::to_value(&decisions).unwrap();
    assert!(text["decisions"][0].get("comment").is_none(), "{text}");
    assert_eq!(
        text["decisions"][0]["comments"],
        json!([
            {"author": "A. Reviewer", "date": "2026-09-27T08:00:00Z", "text": "agreed"},
            {"author": "B. Engineer", "date": "2026-09-28T08:00:00Z",
             "text": "the drawing shows a lining"},
            {"author": "C. Site", "date": "2026-09-29T08:00:00Z", "text": "checked",
             "id": "7e1d2c3b-4a59-4687-9a1b-2c3d4e5f6a7b"},
        ])
    );
    let back: Decisions = serde_json::from_value(text).unwrap();
    assert_eq!(back, decisions);
    report.apply_decisions(&decisions).unwrap();
    let carried = report.findings[0].decision.as_ref().unwrap();
    assert_eq!(carried.comments.len(), 3);
    let back: Report = serde_json::from_value(serde_json::to_value(&report).unwrap()).unwrap();
    assert_eq!(back, report);

    // One comment by someone else, or at another time, is a thread too.
    let other = decision(&report.findings[0], DecisionStatus::Open).with_reply(
        axioval_ir::DecisionComment::new("B. Engineer", at("2026-09-28T08:00:00Z"), "why?"),
    );
    let text = serde_json::to_value(&other).unwrap();
    assert!(text.get("comment").is_none(), "{text}");
    assert_eq!(text["comments"][0]["author"], "B. Engineer");
}

#[test]
fn an_old_single_comment_reads_as_the_first_of_the_thread() {
    let old = r#"{"finding":"5c1f0c9e-6a0b-5d53-9a8e-2f3b8f6c1d20","status":"rejected","author":"A. Reviewer","date":"2026-09-27T08:00:00Z","comment":"a lining"}"#;
    let decision: Decision = serde_json::from_str(old).unwrap();
    assert_eq!(
        decision.comments,
        [axioval_ir::DecisionComment::new(
            "A. Reviewer",
            at("2026-09-27T08:00:00Z"),
            "a lining"
        )]
    );
    assert_eq!(serde_json::to_string(&decision).unwrap(), old);
    // Both forms at once are ambiguous.
    let both = r#"{"finding":"5c1f0c9e-6a0b-5d53-9a8e-2f3b8f6c1d20","status":"rejected","author":"A","date":"2026-09-27T08:00:00Z","comment":"x","comments":[{"author":"B","date":"2026-09-27T08:00:00Z","text":"y"}]}"#;
    assert!(serde_json::from_str::<Decision>(both).is_err());
    // A comment without an author is refused like a decision without one.
    let blank = decision.with_reply(axioval_ir::DecisionComment::new(
        " ",
        at("2026-09-28T08:00:00Z"),
        "x",
    ));
    assert!(matches!(
        Decisions::new([blank]),
        Err(DecisionError::Blank {
            field: "comment author",
            ..
        })
    ));
}
