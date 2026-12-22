//! `reach-overlap`: objects whose reaches overlap in plan keep a least
//! difference in elevation (#483).
#![allow(missing_docs)]

mod common;

use std::collections::BTreeMap;
use std::sync::Arc;

use axioval_engine::{
    CapabilityEvaluation, CompiledRule, ElevationInterval, NotEvaluatedReason, VerticalExtent,
    VerticalExtentError, VerticalExtentService, VerticalExtentServiceHandle,
};
use axioval_ir::contract::{ComparisonOperator, ParameterValue, Selector};
use axioval_ir::{Evidence, ObjectId, PropertyValue, QuantityDimension};
use axioval_rules::ReachOverlap;
use common::doors::Doors;
use common::{Model, findings, flagged, kind, number, property, rule, selector, source, string};
use common::{deviation_of, unevaluated};

const ID: &str = "axioval:capability.reach-overlap";

/// Tops known within an interval; the bottoms lie at zero.
#[derive(Default)]
struct Tops(BTreeMap<String, (f64, f64)>);

impl VerticalExtentService for Tops {
    fn measure_vertical_extent(
        &self,
        object: &ObjectId,
    ) -> Result<VerticalExtent, VerticalExtentError> {
        let (lower, upper) = *self
            .0
            .get(&object.local_id)
            .ok_or_else(|| VerticalExtentError::UnknownObject(object.clone()))?;
        let mut evidence = Evidence::exact(source(), format!("top:{}", object.local_id));
        evidence.exact = lower >= upper;
        VerticalExtent::try_new(
            object.clone(),
            ElevationInterval::exact(0.0)?,
            ElevationInterval::try_new(lower, upper)?,
            evidence,
        )
    }
}

fn metres(value: f64) -> PropertyValue {
    PropertyValue::Quantity {
        value,
        dimension: QuantityDimension::Length,
    }
}

fn between(lower: f64, upper: f64) -> PropertyValue {
    PropertyValue::Measured {
        lower,
        upper,
        dimension: Some(QuantityDimension::Length),
    }
}

/// Cranes, each placed at a point, with its jib and hook height stated as
/// given.
#[derive(Default)]
struct Site {
    model: Model,
    frames: Option<Doors>,
    tops: Tops,
}

impl Site {
    fn crane(
        mut self,
        local: &str,
        at: [f64; 2],
        jib: Option<PropertyValue>,
        hook: Option<PropertyValue>,
    ) -> Self {
        // Every placement stands at its own height and turn, which say
        // nothing about its reach.
        #[allow(clippy::cast_precision_loss)]
        let turn = 37.0 * local.len() as f64 + at[0];
        self.frames = Some(self.frames.unwrap_or_default().placed(
            local,
            [at[0], at[1], 100.0 - at[0]],
            turn,
        ));
        self.unplaced(local, jib, hook)
    }

    fn unplaced(
        mut self,
        local: &str,
        jib: Option<PropertyValue>,
        hook: Option<PropertyValue>,
    ) -> Self {
        self.model = self.model.object(local, "crane");
        for (name, value) in [("Jib", jib), ("Hook", hook)] {
            if let Some(value) = value {
                self.model = self.model.value(local, "Pset", name, value);
            }
        }
        self
    }

    fn top(mut self, local: &str, top: (f64, f64)) -> Self {
        self.tops.0.insert(local.into(), top);
        self
    }

    fn run(self, rule: &CompiledRule) -> CapabilityEvaluation {
        let frames = self.frames.unwrap_or_default().handle();
        let tops = Arc::new(self.tops);
        self.model
            .evaluate_measured(&ReachOverlap, rule, move |services| {
                services.register(frames.clone()).unwrap();
                services
                    .register(VerticalExtentServiceHandle::new(tops.clone()))
                    .unwrap();
            })
    }
}

fn hooks(minimum: f64) -> CompiledRule {
    rule(
        ID,
        kind("crane"),
        vec![
            ("counterparts", selector(kind("crane"))),
            ("reach_property", property(Some("Pset"), "Jib")),
            ("elevation", string("property")),
            ("elevation_property", property(Some("Pset"), "Hook")),
            ("minimum_difference_metres", number(minimum)),
        ],
    )
}

fn tops(minimum: f64) -> CompiledRule {
    let mut rule = hooks(minimum);
    rule.parameters.insert("elevation".into(), string("top"));
    rule.parameters.remove("elevation_property");
    rule
}

/// Cranes `a` at the origin and `b` 5 m away (3, 4), each of the jib and
/// hook height given.
fn pair(a: (f64, f64), b: (f64, f64)) -> Site {
    Site::default()
        .crane("a", [0.0, 0.0], Some(metres(a.0)), Some(metres(a.1)))
        .crane("b", [3.0, 4.0], Some(metres(b.0)), Some(metres(b.1)))
}

fn passes(evaluation: &CapabilityEvaluation) -> bool {
    evaluation.findings().is_empty() && evaluation.not_evaluated_outcomes().is_empty()
}

/// The one message each not-evaluated object is open with.
fn opened(evaluation: &CapabilityEvaluation) -> Vec<(String, String)> {
    evaluation
        .not_evaluated_outcomes()
        .iter()
        .map(|outcome| {
            (
                outcome.object_id().unwrap().local_id.clone(),
                outcome.message().to_owned(),
            )
        })
        .collect()
}

#[test]
fn two_overlapping_cranes_too_close_in_height_find_each_other() {
    // 5 m between the masts, 6 m of jibs: 1 m of overlap; hooks 1.5 m apart.
    let evaluation = pair((4.0, 30.0), (2.0, 28.5)).run(&hooks(2.0));
    assert_eq!(
        findings(&evaluation),
        [
            (
                "a".to_owned(),
                "its reach overlaps that of test:model/b by 1 m in plan, and their elevations \
                 differ by 1.5 m; required at least 2 m"
                    .to_owned()
            ),
            (
                "b".to_owned(),
                "its reach overlaps that of test:model/a by 1 m in plan, and their elevations \
                 differ by 1.5 m; required at least 2 m"
                    .to_owned()
            )
        ]
    );
    assert_eq!(evaluation.findings()[0].related, [common::id("b")]);
    assert!(
        evaluation.findings()[0]
            .evidence
            .iter()
            .any(|cited| cited.locator == "placement:b"),
        "{:#?}",
        evaluation.findings()[0].evidence
    );
    assert!(evaluation.not_evaluated_outcomes().is_empty());
    // Graded by how much it misses: 0.5 m of 2 m.
    common::assert_deviation(
        deviation_of(&evaluation, "its reach overlaps"),
        (0.25, 0.25),
    );
}

#[test]
fn cranes_apart_touching_or_different_enough_in_height_pass() {
    // Apart by 1 m, and touching at 5 m exactly, at one height.
    assert!(passes(&pair((2.0, 30.0), (2.0, 30.0)).run(&hooks(2.0))));
    assert!(passes(&pair((3.0, 30.0), (2.0, 30.0)).run(&hooks(2.0))));
    // Overlapping, the difference at the minimum and above it, whichever is
    // the higher; decimals that round in binary too.
    for (a, b, minimum) in [
        (30.0, 28.0, 2.0),
        (28.0, 30.5, 2.0),
        (5.1, 3.1, 2.0),
        (10.3, 8.4, 1.9),
    ] {
        let evaluation = pair((4.0, a), (4.0, b)).run(&hooks(minimum));
        assert!(passes(&evaluation), "{a} {b}: {evaluation:#?}");
    }
    // Radii and centres whose decimals touch, though their doubles overlap.
    let site = Site::default()
        .crane("a", [0.0, 0.0], Some(metres(0.1)), Some(metres(9.0)))
        .crane("b", [0.3, 0.0], Some(metres(0.2)), Some(metres(9.0)));
    assert!(passes(&site.run(&hooks(1.0))));
}

#[test]
fn an_undecided_overlap_passes_only_when_the_difference_is_surely_enough() {
    let site = |hook: f64| {
        Site::default()
            .crane("a", [0.0, 0.0], Some(between(2.0, 4.0)), Some(metres(30.0)))
            .crane("b", [3.0, 4.0], Some(metres(2.0)), Some(metres(hook)))
    };
    assert!(passes(&site(27.0).run(&hooks(2.0))));
    let evaluation = site(29.0).run(&hooks(2.0));
    assert!(findings(&evaluation).is_empty(), "{evaluation:#?}");
    assert_eq!(
        opened(&evaluation)[0],
        (
            "a".to_owned(),
            "its elevation and that of test:model/b differ by 1 m, less than the required 2 m, \
             and whether their reaches overlap is undecided: its disc and that of test:model/b \
             lie between -1.0000 and 1.0000 m apart, negative where they overlap"
                .to_owned()
        )
    );
    assert_eq!(evaluation.not_evaluated_outcomes().len(), 2);
}

#[test]
fn an_elevation_interval_straddling_the_minimum_is_not_evaluated() {
    let site = |top: (f64, f64)| {
        Site::default()
            .crane("a", [0.0, 0.0], Some(metres(4.0)), None)
            .crane("b", [3.0, 4.0], Some(metres(2.0)), None)
            .top("a", (30.0, 30.0))
            .top("b", top)
    };
    // Surely enough, surely not, and either.
    assert!(passes(&site((27.0, 28.0)).run(&tops(2.0))));
    assert_eq!(flagged(&site((28.5, 29.0)).run(&tops(2.0))), ["a", "b"]);
    let evaluation = site((27.5, 28.5)).run(&tops(2.0));
    assert!(findings(&evaluation).is_empty());
    assert_eq!(
        opened(&evaluation)[0].1,
        "its reach may overlap that of test:model/b in plan, and their elevations differ by \
         between 1.5 m and 2.5 m, which straddles the required 2 m"
    );
    // A top that is not measured leaves both open, unless they are apart.
    let unmeasured = |jib: f64| {
        Site::default()
            .crane("a", [0.0, 0.0], Some(metres(jib)), None)
            .crane("b", [3.0, 4.0], Some(metres(2.0)), None)
            .top("a", (30.0, 30.0))
    };
    let evaluation = unmeasured(4.0).run(&tops(2.0));
    assert_eq!(
        unevaluated(&evaluation),
        [
            ("a".to_owned(), NotEvaluatedReason::BackendUnavailable),
            ("b".to_owned(), NotEvaluatedReason::BackendUnavailable)
        ]
    );
    assert!(
        opened(&evaluation)[0]
            .1
            .contains("the elevation of test:model/b is not known: the top of test:model/b"),
        "{evaluation:#?}"
    );
    assert!(passes(&unmeasured(2.0).run(&tops(2.0))));
}

#[test]
fn a_value_the_subject_does_not_state_is_one_finding() {
    for (jib, hook, missing) in [
        (None, Some(metres(30.0)), "Pset.Jib"),
        (Some(metres(4.0)), None, "Pset.Hook"),
        (None, None, "Pset.Jib"),
        (
            Some(PropertyValue::String(" ".into())),
            Some(metres(30.0)),
            "Pset.Jib",
        ),
        (Some(metres(4.0)), Some(PropertyValue::Null), "Pset.Hook"),
    ] {
        let evaluation = Site::default()
            .crane("a", [0.0, 0.0], jib, hook)
            .crane("b", [3.0, 4.0], Some(metres(2.0)), Some(metres(10.0)))
            .run(&hooks(2.0));
        assert_eq!(
            findings(&evaluation),
            [(
                "a".to_owned(),
                format!("missing value: its {missing} is not stated")
            )]
        );
        // Far below as `b` hangs, what `a` does is not known: never passed.
        assert_eq!(
            unevaluated(&evaluation),
            [("b".to_owned(), NotEvaluatedReason::IncompleteEvidence)],
            "{evaluation:#?}"
        );
        assert!(
            opened(&evaluation)[0]
                .1
                .contains(&format!("{missing} of test:model/a is not stated")),
            "{evaluation:#?}"
        );
    }
}

#[test]
fn a_value_of_another_kind_or_no_placement_is_not_evaluated() {
    for (jib, why) in [
        (PropertyValue::Decimal(4.0), "is 4, not a length"),
        (metres(-4.0), "a reach is not negative"),
    ] {
        let evaluation = Site::default()
            .crane("a", [0.0, 0.0], Some(jib), Some(metres(30.0)))
            .crane("b", [3.0, 4.0], Some(metres(2.0)), Some(metres(10.0)))
            .run(&hooks(2.0));
        assert!(findings(&evaluation).is_empty());
        let open = opened(&evaluation);
        assert_eq!(open.len(), 2, "{open:?}");
        assert!(
            open.iter().all(|(_, words)| words.contains(why)),
            "{open:?}"
        );
    }
    let evaluation = Site::default()
        .unplaced("a", Some(metres(4.0)), Some(metres(30.0)))
        .crane("b", [3.0, 4.0], Some(metres(2.0)), Some(metres(10.0)))
        .run(&hooks(2.0));
    let open = opened(&evaluation);
    assert_eq!(open.len(), 2, "{open:?}");
    assert!(
        open.iter()
            .all(|(_, words)| words.contains("the placement of test:model/a cannot be read")),
        "{open:?}"
    );
}

#[test]
fn a_counterpart_the_selection_leaves_undecided_is_never_a_finding() {
    let site = |hook: f64| {
        let mut site = pair((4.0, 30.0), (4.0, hook));
        site.model = site
            .model
            .unreadable_value("b", "Pset", "Slews", "IFCLABEL");
        site
    };
    let mut rule = hooks(2.0);
    rule.selector = Selector::AllOf {
        operands: vec![kind("crane")],
    };
    rule.parameters.insert(
        "counterparts".into(),
        selector(Selector::Property {
            property_set: Some("Pset".into()),
            property: "Slews".into(),
            operator: ComparisonOperator::Equals,
            value: Some(ParameterValue::String {
                value: "yes".into(),
            }),
            case_sensitive: true,
            trim: false,
            quantifier: None,
            precision: None,
        }),
    );
    assert!(findings(&site(29.0).run(&rule)).is_empty());
    let open = opened(&site(29.0).run(&rule));
    assert_eq!(open.len(), 1, "{open:?}");
    assert_eq!(open[0].0, "a");
    assert!(
        open[0]
            .1
            .contains("whether test:model/b is a counterpart is undecided"),
        "{open:?}"
    );
    assert!(passes(&site(20.0).run(&rule)));
}

#[test]
fn a_rule_is_declared_whole() {
    let refused = |change: &dyn Fn(&mut CompiledRule)| {
        let mut rule = hooks(2.0);
        change(&mut rule);
        let evaluation = pair((4.0, 30.0), (4.0, 29.0)).run(&rule);
        assert_eq!(
            unevaluated(&evaluation),
            [("-".to_owned(), NotEvaluatedReason::InvalidDeclaration)]
        );
        evaluation.not_evaluated_outcomes()[0].message().to_owned()
    };
    assert_eq!(
        refused(&|rule| {
            rule.parameters.remove("elevation_property");
        }),
        "reach-overlap: elevation `property` needs `elevation_property`"
    );
    assert_eq!(
        refused(&|rule| {
            rule.parameters.insert("elevation".into(), string("top"));
        }),
        "reach-overlap: elevation_property applies only to elevation `property`"
    );
    assert_eq!(
        refused(&|rule| {
            rule.parameters.insert("elevation".into(), string("bottom"));
        }),
        "reach-overlap: elevation `bottom` is unsupported; use `property` or `top`"
    );
    for minimum in [0.0, -1.0] {
        assert_eq!(
            refused(&|rule| {
                rule.parameters
                    .insert("minimum_difference_metres".into(), number(minimum));
            }),
            "reach-overlap: minimum_difference_metres must be a positive number of metres"
        );
    }
}

/// The finding on two tops cites them as exactly as they were measured: a
/// tessellated body's never exactly, a point included.
#[test]
fn an_elevation_measured_on_a_tessellation_is_inexact() {
    for (top, exact) in [((28.5, 29.0), false), ((29.0, 29.0), true)] {
        let evaluation = Site::default()
            .crane("a", [0.0, 0.0], Some(metres(4.0)), None)
            .crane("b", [3.0, 4.0], Some(metres(2.0)), None)
            .top("a", (30.0, 30.0))
            .top("b", top)
            .run(&tops(2.0));
        assert_eq!(flagged(&evaluation), ["a", "b"]);
        for finding in evaluation.findings() {
            assert!(
                finding
                    .evidence
                    .iter()
                    .any(|cited| cited.locator == "top:b" && cited.exact == exact),
                "{finding:#?}"
            );
            assert_eq!(
                finding.evidence.iter().all(|cited| cited.exact),
                exact,
                "{finding:#?}"
            );
        }
    }
}

/// The overlaps are a measured list any expression may range over.
#[test]
fn the_overlaps_compose_in_an_expression() {
    let requirement = common::expression(serde_json::json!({
        "kind": "aggregate", "function": "count",
        "over": {"kind": "measured",
                 "name": "reach_overlaps;counterparts=crane;reach=Pset/Jib"},
    }));
    let rule = rule(
        "axioval:capability.expression",
        kind("crane"),
        vec![(
            "requirement",
            common::expression(serde_json::json!({
                "kind": "compare", "operator": "equals",
                "left": match requirement {
                    ParameterValue::Expression { value } => serde_json::to_value(*value).unwrap(),
                    _ => unreachable!(),
                },
                "right": {"kind": "literal", "value": {"type": "integer", "value": 0}},
            })),
        )],
    );
    for (jib, clear) in [(2.0, true), (4.0, false)] {
        let site = pair((jib, 0.0), (2.0, 0.0));
        let frames = site.frames.unwrap_or_default().handle();
        let evaluation = site.model.evaluate_measured(
            &axioval_rules::ExpressionRequirement,
            &rule,
            move |services| {
                services.register(frames.clone()).unwrap();
            },
        );
        assert!(
            evaluation.not_evaluated_outcomes().is_empty(),
            "{evaluation:#?}"
        );
        assert_eq!(evaluation.findings().is_empty(), clear, "{evaluation:#?}");
    }
}

/// Steps of the sweep's grid per metre: 2⁻²⁰ m, so squares of sums stay
/// exact in an `i128` at any site.
const GRID: f64 = 1_048_576.0;

struct Random(u64);

impl Random {
    /// A whole number of grid steps in `[low, high)` metres.
    #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
    fn steps(&mut self, low: f64, high: f64) -> i64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        let unit = (self.0 >> 11) as f64 / (1_u64 << 53) as f64;
        ((low + unit * (high - low)) * GRID) as i64
    }
}

/// A crane of the sweep, in whole grid steps: where it stands, how far it
/// reaches and how high its hook hangs, each known to an interval.
struct Swept {
    at: [i64; 2],
    jib: (i64, i64),
    hook: (i64, i64),
}

/// What exact integer arithmetic says of a pair: a pass, a finding, or
/// neither. Discs no deeper in one another than the binary rounding of
/// their coordinates, eight units in the last place, touch.
#[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
fn exact(a: &Swept, b: &Swept, minimum: i64) -> Option<bool> {
    // Finer steps, so the rounding far from the origin is some of them.
    const FINER: i64 = 1 << 12;
    let square = |value: i64| i128::from(value) * i128::from(value);
    let along = |axis: usize| (a.at[axis] - b.at[axis]) * FINER;
    let between = square(along(0)) + square(along(1));
    let largest = [a, b]
        .into_iter()
        .flat_map(|crane| [crane.at[0], crane.at[1], crane.jib.1])
        .fold(GRID, |most, steps| most.max(steps.abs() as f64));
    let touching = (8.0 * f64::EPSILON * largest * FINER as f64) as i64;
    let overlaps = |reach: i64| between < square(reach * FINER - touching);
    let least = (a.hook.0 - b.hook.1).max(b.hook.0 - a.hook.1).max(0);
    let most = (a.hook.1 - b.hook.0).max(b.hook.1 - a.hook.0);
    if !overlaps(a.jib.1 + b.jib.1) || least >= minimum {
        Some(true)
    } else if overlaps(a.jib.0 + b.jib.0) && most < minimum {
        Some(false)
    } else {
        None
    }
}

/// Random sites of six cranes, up to 5,600 km from the origin, their
/// placements turned, some radii a step of the grid from touching, some
/// radii and heights known to an interval: every crane is judged exactly as
/// integer arithmetic judges its five pairs.
#[test]
#[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
fn random_sites_are_judged_as_exact_arithmetic_judges_them() {
    let mut random = Random(3);
    let minimum = 3 * GRID as i64 / 2;
    let (mut found, mut passed, mut open) = (0, 0, 0);
    for round in 0..300 {
        let offset = [0.0, 812.5, 4.5e5, 5.6e6][round % 4];
        let mut cranes: Vec<Swept> = Vec::new();
        for index in 0..6_usize {
            let at = [
                random.steps(offset, offset + 60.0),
                random.steps(offset - 30.0, offset + 30.0),
            ];
            let mut jib = random.steps(1.0, 18.0);
            if let (true, Some(last)) = (index % 2 == 1, cranes.last()) {
                // Within a step of touching the crane before.
                let (dx, dy) = ((at[0] - last.at[0]) as f64, (at[1] - last.at[1]) as f64);
                jib = (dx.hypot(dy) as i64 + random.steps(-2.0, 3.0) / GRID as i64 - last.jib.1)
                    .max(0);
            }
            let widen = |random: &mut Random, value: i64| {
                if random.steps(0.0, 1.0) < GRID as i64 / 5 {
                    (value, value + random.steps(0.0, 1.0))
                } else {
                    (value, value)
                }
            };
            let hook = random.steps(20.0, 26.0);
            cranes.push(Swept {
                at,
                jib: widen(&mut random, jib),
                hook: widen(&mut random, hook),
            });
        }
        let metric = |steps: i64| steps as f64 / GRID;
        let stated = |(lower, upper): (i64, i64)| {
            if lower == upper {
                metres(metric(lower))
            } else {
                between(metric(lower), metric(upper))
            }
        };
        let site = cranes
            .iter()
            .enumerate()
            .fold(Site::default(), |site, (index, crane)| {
                site.crane(
                    &"c".repeat(index + 1),
                    crane.at.map(metric),
                    Some(stated(crane.jib)),
                    Some(stated(crane.hook)),
                )
            });
        let evaluation = site.run(&hooks(1.5));
        let flagged = flagged(&evaluation);
        let opened = opened(&evaluation);
        for (index, crane) in cranes.iter().enumerate() {
            let name = "c".repeat(index + 1);
            let verdicts: Vec<Option<bool>> = cranes
                .iter()
                .enumerate()
                .filter(|(other, _)| *other != index)
                .map(|(_, other)| exact(crane, other, minimum))
                .collect();
            let count = |verdict| verdicts.iter().filter(|held| **held == verdict).count();
            assert_eq!(
                flagged.iter().filter(|object| **object == name).count(),
                count(Some(false)),
                "{round}: {name}"
            );
            assert_eq!(
                opened.iter().filter(|(object, _)| *object == name).count(),
                count(None),
                "{round}: {name}"
            );
            found += count(Some(false));
            passed += count(Some(true));
            open += count(None);
        }
    }
    assert!(
        found > 300 && passed > 3000 && open > 150,
        "{found} {passed} {open}"
    );
}
