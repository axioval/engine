//! What a changed limit of a rule costs where a host keeps measurements
//! (#686): the building stays, a requirement asks for more or less, and what
//! was measured of the building has to answer again.
//!
//! [`a_changed_limit_is_judged_as_in_full`] holds a few rules to it in every
//! gate, byte for byte. [`what_a_changed_limit_costs`] is the benchmark behind
//! `docs/src/performance.md`: every number of the public rulesets that could
//! be a requirement's limit, in nine steps from -20 % to +25 %, with one store
//! for its values and without one. `AXIOVAL_LIMIT_MODELS` names its models, by
//! comma, `AXIOVAL_LIMIT_CASES` the rulesets, `AXIOVAL_LIMIT_RULES` the rules,
//! and `AXIOVAL_LIMIT_EVERY` takes every nth limit only.
#![allow(missing_docs)]

mod generated;

use std::collections::BTreeMap;
use std::num::NonZeroUsize;
use std::path::Path;

use axioval::engine::{EvidenceSession, KeptMeasurements, Parallelism, Runtime, compile};
use axioval::ifc_geometry as geometry;
use serde_json::{Value, json};

const FIXTURES: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../fixtures/parity/cases"
);

/// The ruleset's value first, then nine others.
const FACTORS: [f64; 10] = [1.0, 0.80, 0.85, 0.90, 0.95, 1.05, 1.10, 1.15, 1.20, 1.25];

/// Sizes a requirement states though their names say neither least nor most.
const SIZES: &[&str] = &[
    "area",
    "bottom_fraction",
    "clear_height_metres",
    "clearance_metres",
    "depth",
    "diameter_metres",
    "door_width_metres",
    "edge_distance",
    "end_distance",
    "end_fraction",
    "end_length_metres",
    "end_space_depth",
    "end_space_height",
    "end_space_width",
    "end_width_metres",
    "entrance_path_width",
    "exits",
    "fraction",
    "height",
    "height_metres",
    "high",
    "landing_door_height",
    "length_metres",
    "low",
    "opening_spacing",
    "passage_width",
    "passing_length_metres",
    "passing_spacing_metres",
    "passing_width_metres",
    "radius",
    "required_height_metres",
    "support_clearance",
    "support_distance",
    "top_fraction",
    "total_width",
    "width",
    "width_metres",
];

/// Bounds that are none of a requirement: how something is looked for or
/// from which size on it counts.
const NO_LIMITS: &[&str] = &[
    "handrail_both_sides_above_width",
    "handrail_reach_above",
    "maximum_climbable_height_metres",
    "maximum_gap_metres",
    "maximum_intersection_metres",
    "maximum_landing_gap_metres",
    "maximum_overlap_area",
    "maximum_platform_gap_metres",
    "minimum_climbable_side_length_metres",
    "minimum_opening_area",
    "minimum_polygon_area_square_metres",
    "uncovered_above",
];

fn is_limit(name: &str) -> bool {
    let bounds = ["minimum", "maximum", "min_", "max_"];
    !NO_LIMITS.contains(&name)
        && (SIZES.contains(&name)
            || name == "above"
            || bounds.iter().any(|bound| name.starts_with(bound))
            || ["_minimum", "_maximum", "_above"]
                .iter()
                .any(|bound| name.ends_with(bound)))
}

/// Where `value` states numbers that are limits, as JSON pointers.
fn limits(value: &Value, at: &str, name: &str, found: &mut Vec<String>) {
    match value {
        Value::Object(fields) => {
            for (key, value) in fields {
                let name = if key == "value" { name } else { key };
                limits(value, &format!("{at}/{key}"), name, found);
            }
        }
        Value::Array(items) => {
            for (index, value) in items.iter().enumerate() {
                limits(value, &format!("{at}/{index}"), name, found);
            }
        }
        Value::Number(number) if number.as_f64() != Some(0.0) && is_limit(name) => {
            found.push(at.to_owned());
        }
        _ => {}
    }
}

fn read(case: &str, file: &str) -> Value {
    let path = Path::new(FIXTURES).join(case).join(file);
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

/// One rule of a public ruleset, alone.
struct Rule {
    case: String,
    id: String,
    definitions: Value,
    ruleset: Value,
}

impl Rule {
    fn of(case: &str) -> Vec<Self> {
        let (definitions, ruleset) = (read(case, "definitions.json"), read(case, "ruleset.json"));
        let rules = ruleset["root"]["rules"].as_array().unwrap();
        let alone = |rule: &Value| {
            let mut alone = ruleset.clone();
            alone["root"]["rules"] = json!([rule]);
            Self {
                case: case.to_owned(),
                id: rule["id"].as_str().unwrap().to_owned(),
                definitions: definitions.clone(),
                ruleset: alone,
            }
        };
        rules.iter().map(alone).collect()
    }

    fn limits(&self) -> Vec<String> {
        let mut found = Vec::new();
        let parameters = &self.ruleset["root"]["rules"][0]["parameters"];
        limits(parameters, "", "", &mut found);
        found
    }

    /// The rule with its limit at `pointer` as the `index`th of [`FACTORS`]
    /// makes it; a count goes up one by one.
    fn varied(&self, pointer: &str, index: usize) -> Value {
        let mut ruleset = self.ruleset.clone();
        let limit = ruleset["root"]["rules"][0]["parameters"]
            .pointer_mut(pointer)
            .unwrap();
        *limit = match limit.as_i64() {
            Some(count) => json!(count + i64::try_from(index).unwrap()),
            // Rounded, so that 0.9 times 1.1 reads 0.99.
            None => json!((limit.as_f64().unwrap() * FACTORS[index] * 1e9).round() / 1e9),
        };
        ruleset
    }
}

fn session(bytes: &[u8]) -> EvidenceSession {
    let session = axioval::ifc::import_ifc_session("model.ifc", bytes).unwrap();
    let source = session.snapshots().next().unwrap().source().clone();
    let bytes = geometry::ModelBytes::from([(source, bytes.to_vec())]);
    geometry::attach(session, &bytes, geometry::Options::meshes(false))
        .unwrap()
        .0
}

/// What one run took and asked.
struct Run {
    /// The report without its timings; `None` where the engine refuses the
    /// limit.
    report: Option<Value>,
    seconds: f64,
    /// Calls of services.
    calls: u64,
}

fn run(
    session: &EvidenceSession,
    definitions: &Value,
    ruleset: &Value,
    kept: Option<&KeptMeasurements>,
) -> Run {
    let registry = axioval::default_registry().unwrap();
    let definitions = serde_json::from_value(definitions.clone()).unwrap();
    let ruleset = serde_json::from_value(ruleset.clone()).unwrap();
    let refused = Run {
        report: None,
        seconds: 0.0,
        calls: 0,
    };
    let Ok(plan) = compile(&registry, &[definitions], &ruleset) else {
        return refused;
    };
    let mut runtime = Runtime::new(registry)
        .with_parallelism(Parallelism::new(NonZeroUsize::MIN))
        .with_rule_summaries()
        .with_rule_timings();
    if let Some(kept) = kept {
        runtime = runtime.with_kept_measurements(kept.clone());
    }
    let Ok(report) = runtime.run_session(session, plan) else {
        return refused;
    };
    let (mut seconds, mut calls) = (0.0, 0);
    for timing in report
        .rules()
        .iter()
        .filter_map(|rule| rule.timing.as_ref())
    {
        seconds += timing.wall_seconds;
        calls += timing.services.iter().map(|one| one.calls).sum::<u64>();
    }
    let mut report = serde_json::to_value(&report).unwrap();
    for rule in report["rules"].as_array_mut().into_iter().flatten() {
        rule.as_object_mut().unwrap().remove("timing");
    }
    Run {
        report: Some(report),
        seconds,
        calls,
    }
}

/// What the nine changed values of one limit cost with one store.
#[derive(Default)]
struct Cost {
    reused: u64,
    measured: u64,
    /// Which questions were measured again.
    again: BTreeMap<String, u64>,
    calls: u64,
    with: f64,
    without: f64,
}

/// Checks `rule` with its limit at `pointer` as it is and as each of `steps`
/// makes it, with one store for all of them and without one.
fn vary(session: &EvidenceSession, rule: &Rule, pointer: &str, steps: &[usize]) -> Cost {
    let kept = KeptMeasurements::new();
    run(
        session,
        &rule.definitions,
        &rule.varied(pointer, 0),
        Some(&kept),
    );
    kept.take_statistics();
    let mut cost = Cost::default();
    for &step in steps {
        let ruleset = rule.varied(pointer, step);
        let with = run(session, &rule.definitions, &ruleset, Some(&kept));
        let without = run(session, &rule.definitions, &ruleset, None);
        assert!(
            with.report == without.report,
            "{} {} {pointer}, step {step}: another report with kept measurements",
            rule.case,
            rule.id
        );
        for one in kept.take_statistics() {
            cost.reused += one.reused;
            cost.measured += one.measured;
            if one.measured > 0 {
                let question = format!("{}/{}", one.service, one.question);
                *cost.again.entry(question).or_default() += one.measured;
            }
        }
        cost.calls += with.calls;
        cost.with += with.seconds;
        cost.without += without.seconds;
    }
    cost
}

fn named(case: &str, id: &str) -> Rule {
    Rule::of(case)
        .into_iter()
        .find(|rule| rule.id == id)
        .unwrap()
}

/// A changed limit gives the report of a check in full, and measures only
/// what the limit itself shapes: a distance nothing, a height that no body
/// begins or ends at nothing of the floor, a circle's diameter the search for
/// that circle, a range the targets it newly reaches.
#[test]
fn a_changed_limit_is_judged_as_in_full() {
    let session = session(generated::building(2).as_bytes());
    let cost = |case: &str, id: &str, name: &str| {
        let rule = named(case, id);
        let pointer = rule
            .limits()
            .into_iter()
            .find(|pointer| pointer.contains(name))
            .unwrap_or_else(|| panic!("{id} has no limit {name}: {:?}", rule.limits()));
        let cost = vary(&session, &rule, &pointer, &[1, 4, 6, 9]);
        println!(
            "{id} {name}: {} reused, {} measured, {:?}",
            cost.reused, cost.measured, cost.again
        );
        cost
    };
    // Compared alone.
    let gap = cost("clashes", "clash-structure", "above");
    assert!(gap.reused > 0 && gap.measured == 0, "{:?}", gap.again);
    // The table and the wardrobe end within some of these heights.
    let height = cost("floors", "ff-circle-large", "height");
    let of = |cost: &Cost, question: &str| cost.again.get(question).copied().unwrap_or(0);
    assert!(
        2 * of(&height, "free-space/search") < of(&height, "free-space/placement"),
        "{:?}",
        height.again
    );
    // The largest circle was measured already.
    let circle = cost("floors", "ff-circle-large", "diameter");
    assert!(circle.reused > circle.measured, "{:?}", circle.again);
    assert_eq!(
        of(&circle, "free-space/free-floor"),
        0,
        "{:?}",
        circle.again
    );
    let range = cost("proximity", "visibility-at-least", "radius");
    assert!(range.reused > 2 * range.measured, "{:?}", range.again);
}

/// The table of `docs/src/performance.md`.
#[test]
#[ignore = "a measurement over the models AXIOVAL_LIMIT_MODELS names"]
fn what_a_changed_limit_costs() {
    let listed = |name: &str| -> Vec<String> {
        let value = std::env::var(name).unwrap_or_default();
        value
            .split(',')
            .filter(|one| !one.is_empty())
            .map(str::to_owned)
            .collect()
    };
    let mut cases = listed("AXIOVAL_LIMIT_CASES");
    if cases.is_empty() {
        cases = std::fs::read_dir(FIXTURES)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
    }
    cases.sort();
    let rules = listed("AXIOVAL_LIMIT_RULES");
    let every = std::env::var("AXIOVAL_LIMIT_EVERY").map_or(1, |every| every.parse().unwrap());
    let steps: Vec<usize> = (1..FACTORS.len()).collect();
    // Limits, requests reused and measured, seconds with and without a store.
    let mut kinds: BTreeMap<&str, (u64, u64, u64, f64, f64)> = BTreeMap::new();
    for model in listed("AXIOVAL_LIMIT_MODELS") {
        let session = session(&std::fs::read(&model).unwrap());
        let mut index = 0;
        for rule in cases.iter().flat_map(|case| Rule::of(case)) {
            if !(rules.is_empty() || rules.contains(&rule.id)) {
                continue;
            }
            for pointer in rule.limits() {
                index += 1;
                if index % every != 0 {
                    continue;
                }
                let cost = vary(&session, &rule, &pointer, &steps);
                let kind = if cost.measured > 0 {
                    "measured again"
                } else if cost.reused > 0 {
                    "nothing measured again"
                } else if cost.calls > 0 {
                    "only what no store keeps"
                } else {
                    "asks for no measurement"
                };
                let sum = kinds.entry(kind).or_default();
                sum.0 += 1;
                sum.1 += cost.reused;
                sum.2 += cost.measured;
                sum.3 += cost.with;
                sum.4 += cost.without;
                println!(
                    "{model}\t{}\t{}\t{pointer}\t{kind}\t{}\t{}\t{:.3}\t{:.3}\t{:?}",
                    rule.case,
                    rule.id,
                    cost.reused,
                    cost.measured,
                    cost.with,
                    cost.without,
                    cost.again
                );
            }
        }
    }
    println!("{kinds:#.1?}");
}
