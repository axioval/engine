//! `certain` selectors: what a missing statement leaves undecided.
#![allow(missing_docs)]

mod common;

use axioval_engine::RuleContext;
use axioval_ir::contract::{ComparisonOperator, ParameterValue, RelatedQuantifier, Selector};
use axioval_ir::{NotEvaluatedReason, PropertyValue};
use axioval_rules::{ManualIssue, decided_by_missing_statements, explain_selector};
use common::{Model, id, kind, rule, string, unevaluated};

/// `(selected, undecided)` for a selector over the model.
fn select(model: Model, selector: Selector) -> (Vec<String>, Vec<String>) {
    let evaluation = model.evaluate(
        &ManualIssue,
        &rule(
            "axioval:capability.manual-issue",
            selector,
            vec![("title", string("selected"))],
        ),
    );
    let mut chosen: Vec<String> = evaluation
        .findings()
        .iter()
        .flat_map(|finding| finding.object_id().into_iter().chain(&finding.related))
        .map(|id| id.local_id.clone())
        .collect();
    chosen.sort();
    let undecided = unevaluated(&evaluation)
        .into_iter()
        .map(|(object, reason)| {
            assert_eq!(reason, NotEvaluatedReason::IncompleteEvidence, "{object}");
            object
        })
        .collect();
    (chosen, undecided)
}

fn certain(operand: Selector) -> Selector {
    Selector::Certain {
        operand: Box::new(operand),
    }
}

fn not(operand: Selector) -> Selector {
    Selector::Not {
        operand: Box::new(operand),
    }
}

fn is(name: &str, value: bool) -> Selector {
    Selector::property(
        Some("Pset".into()),
        name,
        ComparisonOperator::Equals,
        Some(ParameterValue::Boolean { value }),
    )
}

fn names(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

/// Every pair of `External` and `Bearing` as true, false, `null` or absent,
/// named by their letters: `tn` is external and states `null` for bearing.
fn walls() -> Model {
    let states = [
        ("t", Some(PropertyValue::Boolean(true))),
        ("f", Some(PropertyValue::Boolean(false))),
        ("n", Some(PropertyValue::Null)),
        ("a", None),
    ];
    let mut model = Model::default();
    for (first, external) in &states {
        for (second, bearing) in &states {
            let wall = format!("{first}{second}");
            model = model.object(&wall, "wall");
            for (name, value) in [("External", external), ("Bearing", bearing)] {
                if let Some(value) = value {
                    model = model.value(&wall, "Pset", name, value.clone());
                }
            }
        }
    }
    model
}

#[test]
fn without_it_a_missing_statement_answers_no() {
    let (chosen, undecided) = select(walls(), not(is("External", true)));
    assert_eq!(chosen.len(), 12);
    assert_eq!(undecided, names(&[]));
}

/// Whether a wall is selected, by whether it is external and bearing.
type Holds = fn(bool, bool) -> bool;

/// The definition itself: decided exactly where every way of filling in the
/// missing statements gives one answer.
#[test]
fn a_verdict_holds_however_the_missing_statements_are_filled_in() {
    let both = || vec![is("External", true), is("Bearing", true)];
    let selectors: [(Selector, Holds); 5] = [
        (is("External", true), |external, _| external),
        (not(is("External", true)), |external, _| !external),
        (Selector::AllOf { operands: both() }, |a, b| a && b),
        (Selector::AnyOf { operands: both() }, |a, b| a || b),
        (
            not(Selector::AllOf {
                operands: vec![is("External", true), not(is("Bearing", true))],
            }),
            |a, b| !a || b,
        ),
    ];
    let filled = |letter: char| match letter {
        't' => vec![true],
        'f' => vec![false],
        _ => vec![true, false],
    };
    for (selector, holds) in selectors {
        let (mut expected, mut open) = (vec![], vec![]);
        for first in ['a', 'f', 'n', 't'] {
            for second in ['a', 'f', 'n', 't'] {
                let mut answers: Vec<bool> = filled(first)
                    .into_iter()
                    .flat_map(|a| filled(second).into_iter().map(move |b| holds(a, b)))
                    .collect();
                answers.sort_unstable();
                answers.dedup();
                match answers[..] {
                    [true] => expected.push(format!("{first}{second}")),
                    [false] => {}
                    _ => open.push(format!("{first}{second}")),
                }
            }
        }
        let (chosen, mut undecided) = select(walls(), certain(selector.clone()));
        undecided.sort();
        assert_eq!((chosen, undecided), (expected, open), "{selector:?}");
    }
}

#[test]
fn presence_itself_stays_decided() {
    let exists = |operator| Selector::property(Some("Pset".into()), "External", operator, None);
    for operator in [
        ComparisonOperator::Exists,
        ComparisonOperator::IsEmpty,
        ComparisonOperator::IsNotEmpty,
    ] {
        let plain = select(walls(), exists(operator.clone()));
        assert_eq!(select(walls(), certain(exists(operator))), plain);
        assert_eq!(plain.1, names(&[]));
    }
}

/// `w1` has a door stating its rating and one that does not, `w2` only one
/// that does not, `w3` no door.
fn doors() -> Model {
    [("w1", &["d1", "d2"][..]), ("w2", &["d3"]), ("w3", &[])]
        .into_iter()
        .fold(Model::default(), |model, (wall, doors)| {
            doors
                .iter()
                .fold(model.object(wall, "wall"), |model, door| {
                    model.object(door, "door").edge("holds", wall, door)
                })
        })
        .value("d1", "Pset", "Rated", PropertyValue::Boolean(true))
}

fn walls_with(quantifier: RelatedQuantifier) -> Selector {
    Selector::AllOf {
        operands: vec![
            kind("wall"),
            Selector::Related {
                path: vec!["holds".into()],
                quantifier,
                selector: Box::new(is("Rated", true)),
            },
        ],
    }
}

#[test]
fn it_reaches_through_relationships() {
    for (quantifier, chosen, undecided) in [
        (RelatedQuantifier::Any, &["w1"][..], &["w2"][..]),
        (RelatedQuantifier::All, &[], &["w1", "w2"]),
        (RelatedQuantifier::None, &["w3"], &["w2"]),
    ] {
        assert_eq!(
            select(doors(), certain(walls_with(quantifier))),
            (names(chosen), names(undecided)),
            "{quantifier:?}"
        );
    }
}

#[test]
fn an_expression_that_is_null_is_undecided_and_one_that_reads_null_is_not() {
    let expression = |value: serde_json::Value| {
        serde_json::from_value::<Selector>(serde_json::json!({
            "kind": "expression", "expression": value
        }))
        .unwrap()
    };
    let read = serde_json::json!({"kind": "property", "propertySet": "Pset", "property": "Rated"});
    let doors_that = |test| Selector::AllOf {
        operands: vec![kind("door"), expression(test)],
    };
    assert_eq!(
        select(doors(), certain(doors_that(read.clone()))),
        (names(&["d1"]), names(&["d2", "d3"]))
    );
    assert_eq!(
        select(
            doors(),
            certain(doors_that(
                serde_json::json!({"kind": "isDefined", "operand": read})
            ))
        ),
        (names(&["d1"]), names(&[]))
    );
}

#[test]
fn a_verdict_states_what_it_rests_on_and_where_it_was_read() {
    let (project, services) = doors().services();
    let context = RuleContext {
        project: &project,
        services: &services,
    };
    let explained = explain_selector(
        &context,
        &certain(walls_with(RelatedQuantifier::Any)),
        project.object(&id("w2")).unwrap(),
    );
    let (reason, message) = explained.selected.unwrap_err();
    assert_eq!(reason, NotEvaluatedReason::IncompleteEvidence);
    assert!(
        message.contains("Pset.Rated") && message.contains("d3"),
        "{message}"
    );
    let facts: Vec<_> = explained
        .facts
        .iter()
        .map(|fact| {
            (
                fact.path.as_str(),
                fact.kind,
                fact.object.local_id.as_str(),
                fact.read.as_str(),
                fact.value.as_deref(),
            )
        })
        .collect();
    assert_eq!(
        facts,
        [
            ("certain.allOf[1]", "related", "w2", "holds", Some("1")),
            (
                "certain.allOf[1].related",
                "property",
                "d3",
                "Pset.Rated",
                None
            ),
        ]
    );
}

#[test]
fn the_objects_a_plain_selector_decides_by_what_is_missing_are_listed() {
    let (project, services) = doors().services();
    let context = RuleContext {
        project: &project,
        services: &services,
    };
    let listed = |quantifier| -> Vec<(String, bool)> {
        decided_by_missing_statements(&context, &walls_with(quantifier))
            .into_iter()
            .map(|(object, selected, facts)| {
                assert!(facts.iter().any(|fact| fact.value.is_none()));
                (object.id.local_id.clone(), selected)
            })
            .collect()
    };
    assert_eq!(listed(RelatedQuantifier::Any), [("w2".to_owned(), false)]);
    assert_eq!(listed(RelatedQuantifier::None), [("w2".to_owned(), true)]);
}
