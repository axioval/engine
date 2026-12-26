//! What a rule instance declares about its outcomes beyond the capability's
//! verdicts, run end to end: compiled from packages and executed by the
//! runtime over a session.
#![allow(missing_docs)]

mod common;

use std::collections::BTreeMap;
use std::sync::Arc;

use axioval_engine::{
    Bounds3, CapabilityRegistry, EngineError, EvidenceSession, GeometryFidelity, LengthInterval,
    ObjectBounds, PlanArea, PlanAreaError, PlanAreaService, PlanAreaServiceHandle, ProximityError,
    ProximityEvidence, ProximityRequest, ProximityService, ProximityServiceHandle,
};
use axioval_ir::{Evidence, ObjectId, Report, Severity};
use axioval_rules::{Clash, register_builtins};
use common::runtime::{definitions, entity, plan, rule, run, session, snapshot};
use common::{Model, id, source};
use serde_json::{Value, json};

fn registry() -> CapabilityRegistry {
    register_builtins(CapabilityRegistry::new()).unwrap()
}

/// `(subject, severity)` of every finding, in report order.
fn graded(report: &Report) -> Vec<(String, Severity)> {
    report
        .findings()
        .iter()
        .map(|finding| (common::subject(finding), finding.severity.clone()))
        .collect()
}

/// Footprint areas as stated intervals.
struct Areas(BTreeMap<ObjectId, (f64, f64)>);

impl PlanAreaService for Areas {
    #[allow(clippy::float_cmp)]
    fn measure_footprint(&self, object: &ObjectId) -> Result<PlanArea, PlanAreaError> {
        let (lower, upper) = self
            .0
            .get(object)
            .copied()
            .ok_or_else(|| PlanAreaError::UnknownObject(object.clone()))?;
        let mut evidence = Evidence::exact(source(), format!("footprint:{object}"));
        evidence.exact = lower == upper;
        PlanArea::try_new(lower, upper, evidence)
    }

    fn measure_plan_overlap(
        &self,
        first: &ObjectId,
        _: &ObjectId,
    ) -> Result<PlanArea, PlanAreaError> {
        Err(PlanAreaError::UnknownObject(first.clone()))
    }
}

mod severity_bands {
    use super::*;

    const PLAN_AREA: &str = "axioval:capability.plan-area";

    /// Spaces of 97, 70 and between 92 and 97 m², against a 100 m² minimum:
    /// 3 %, 30 % and 3 to 8 % short.
    fn spaces() -> EvidenceSession {
        let model = Model::default()
            .object("small", "space")
            .object("tiny", "space")
            .object("unsure", "space");
        let areas = Areas(BTreeMap::from([
            (id("small"), (97.0, 97.0)),
            (id("tiny"), (70.0, 70.0)),
            (id("unsure"), (92.0, 97.0)),
        ]));
        session(model)
            .with_host_service(PlanAreaServiceHandle::new(Arc::new(areas)), &[snapshot()])
            .unwrap()
    }

    fn area_rule(extra: Value) -> Value {
        rule(
            "area",
            PLAN_AREA,
            "error",
            entity("space"),
            json!({ "minimum": { "type": "number", "value": 100.0 } }),
            extra,
        )
    }

    fn bands() -> Value {
        json!({ "severityBands": [
            { "below": 0.05, "severity": "info" },
            { "below": 0.2, "severity": "warning" },
        ] })
    }

    fn check(extra: Value) -> Report {
        let registry = registry();
        let definitions = definitions(&registry, &[PLAN_AREA], &["space"], &[], &[]);
        let plan = plan(&registry, &definitions, vec![area_rule(extra)]).unwrap();
        run(registry, plan, &spaces(), |runtime| runtime).unwrap()
    }

    #[test]
    fn a_shortfall_is_graded_by_its_band() {
        let report = check(bands());
        assert_eq!(
            graded(&report),
            [
                ("small".into(), Severity::Info),
                ("tiny".into(), Severity::Error),
                ("unsure".into(), Severity::Warning),
            ]
        );
    }

    #[test]
    fn a_deviation_straddling_bands_takes_the_worst_and_says_so() {
        let report = check(bands());
        let unsure = &report.findings()[2];
        assert!(
            unsure
                .message
                .ends_with("graded warning by its most severe band"),
            "{}",
            unsure.message
        );
        // A deviation within one band keeps its message.
        assert!(!report.findings()[0].message.contains("graded"));
    }

    #[test]
    fn without_bands_every_finding_keeps_the_rule_severity() {
        let banded = check(bands());
        let plain = check(json!({}));
        assert!(
            graded(&plain)
                .iter()
                .all(|(_, severity)| *severity == Severity::Error)
        );
        // Grading changes the severity, never which findings exist.
        assert_eq!(banded.findings().len(), plain.findings().len());
    }

    #[test]
    fn bands_on_a_capability_reporting_no_deviation_are_refused() {
        let registry = registry();
        let capability = "axioval:capability.property-exists";
        let definitions = definitions(&registry, &[capability], &["space"], &["Name"], &[]);
        let rule = rule(
            "exists",
            capability,
            "error",
            entity("space"),
            json!({ "property": { "type": "propertyReference", "property": "t:Name" } }),
            bands(),
        );
        assert!(matches!(
            plan(&registry, &definitions, vec![rule]),
            Err(EngineError::InvalidRefinement { .. })
        ));
    }

    #[test]
    fn bands_must_ascend() {
        let registry = registry();
        let definitions = definitions(&registry, &[PLAN_AREA], &["space"], &[], &[]);
        let descending = area_rule(json!({ "severityBands": [
            { "below": 0.2, "severity": "warning" },
            { "below": 0.05, "severity": "info" },
        ] }));
        assert!(matches!(
            plan(&registry, &definitions, vec![descending]),
            Err(EngineError::InvalidRefinement { .. })
        ));
    }
}

/// Unit boxes along x: every pair overlapping in x clashes by its overlap.
struct Boxes(BTreeMap<ObjectId, f64>);

impl ProximityService for Boxes {
    fn bounds(&self, object: &ObjectId) -> Result<ObjectBounds, ProximityError> {
        let x = *self.0.get(object).ok_or(ProximityError::Unavailable)?;
        ObjectBounds::try_new(
            object.clone(),
            Bounds3::try_new([x, 0.0, 0.0], [x + 1.0, 1.0, 1.0])?,
            GeometryFidelity::Exact,
        )
    }

    fn measure_proximity(
        &self,
        request: &ProximityRequest,
    ) -> Result<ProximityEvidence, ProximityError> {
        let gap = (self.0[request.subject()] - self.0[request.counterpart()]).abs() - 1.0;
        ProximityEvidence::try_new(
            request.clone(),
            gap.max(0.0),
            Some((-gap).max(0.0)),
            Some(0.0),
            None,
            GeometryFidelity::Exact,
            Evidence::exact(
                source(),
                format!("proximity:{}:{}", request.subject(), request.counterpart()),
            ),
        )?
        .with_penetration_bound((-gap).max(0.0))?
        .with_hausdorff(LengthInterval::try_new(1.0, 1.0).unwrap())
    }
}

mod severity_overrides {
    use super::*;

    const CLASH: &str = "axioval:capability.clash";

    /// Ducts `d1`, `d2` and `d3` each run through one wall: `w1` is load
    /// bearing, `w2` is not, and whether `w3` is cannot be read.
    fn ducts_and_walls() -> EvidenceSession {
        let model = Model::default()
            .object("d1", "duct")
            .object("d2", "duct")
            .object("d3", "duct")
            .object("w1", "wall")
            .object("w2", "wall")
            .object("w3", "wall")
            .text("w1", "Pset", "LoadBearing", "yes")
            .text("w2", "Pset", "LoadBearing", "no")
            .unreadable("w3");
        let boxes = Boxes(BTreeMap::from([
            (id("d1"), 0.0),
            (id("w1"), 0.5),
            (id("d2"), 5.0),
            (id("w2"), 5.5),
            (id("d3"), 10.0),
            (id("w3"), 10.5),
        ]));
        session(model)
            .with_host_service(ProximityServiceHandle::new(Arc::new(boxes)), &[snapshot()])
            .unwrap()
    }

    fn load_bearing() -> Value {
        json!({
            "kind": "property", "propertySet": "t:Pset", "property": "t:LoadBearing",
            "operator": "equals", "value": {"type": "string", "value": "yes"},
        })
    }

    fn check(extra: Value) -> Result<Report, EngineError> {
        let registry = registry();
        let definitions = definitions(
            &registry,
            &[CLASH],
            &["duct", "wall"],
            &["LoadBearing"],
            &["Pset"],
        );
        let rule = rule(
            "ducts-through-walls",
            CLASH,
            "warning",
            entity("duct"),
            json!({ "counterparts": { "type": "selector", "value": entity("wall") },
                "penetration_tolerance_metres": { "type": "number", "value": 0.01 } }),
            extra,
        );
        let plan = plan(&registry, &definitions, vec![rule])?;
        run(registry, plan, &ducts_and_walls(), |runtime| runtime)
    }

    #[test]
    fn a_clash_with_a_load_bearing_wall_is_an_error() {
        let report = check(json!({ "severityOverrides": [
            { "selector": load_bearing(), "severity": "error" },
        ] }))
        .unwrap();
        assert_eq!(
            graded(&report),
            [
                ("d1".into(), Severity::Error),
                ("d2".into(), Severity::Warning),
            ]
        );
        // The wall's load bearing is cited beside the clash.
        assert!(
            report.findings()[0]
                .evidence
                .iter()
                .any(|evidence| evidence.locator.contains("LoadBearing"))
        );
        // Whether `w3` bears load is unknown: the clash stands, its severity
        // does not, and it is never defaulted to the rule's.
        let [undecided] = report.not_evaluated() else {
            panic!("{report:?}");
        };
        assert_eq!(undecided.object_id(), Some(&id("d3")));
        assert!(
            undecided.message.contains("error or warning"),
            "{}",
            undecided.message
        );
    }

    #[test]
    fn without_overrides_every_clash_keeps_the_rule_severity() {
        let report = check(json!({})).unwrap();
        assert_eq!(
            graded(&report),
            [
                ("d1".into(), Severity::Warning),
                ("d2".into(), Severity::Warning),
                ("d3".into(), Severity::Warning),
            ]
        );
    }

    #[test]
    fn an_undecided_override_that_cannot_change_the_severity_decides_nothing() {
        // Whether or not `w3` bears load, `d3` is a warning.
        let report = check(json!({ "severityOverrides": [
            { "selector": load_bearing(), "severity": "warning" },
        ] }))
        .unwrap();
        assert_eq!(
            graded(&report),
            [
                ("d1".into(), Severity::Warning),
                ("d2".into(), Severity::Warning),
                ("d3".into(), Severity::Warning),
            ]
        );
        assert!(report.not_evaluated().is_empty());
    }

    #[test]
    fn overrides_need_a_refiner_and_known_concepts() {
        let registry = CapabilityRegistry::new().register(Clash).unwrap();
        let definitions = definitions(&registry, &[CLASH], &["duct", "wall"], &[], &[]);
        let overriding = |selector: Value| {
            rule(
                "r",
                CLASH,
                "warning",
                entity("duct"),
                json!({ "counterparts": { "type": "selector", "value": entity("wall") },
                "penetration_tolerance_metres": { "type": "number", "value": 0.01 } }),
                json!({ "severityOverrides": [{ "selector": selector, "severity": "error" }] }),
            )
        };
        assert!(matches!(
            plan(&registry, &definitions, vec![overriding(entity("wall"))]),
            Err(EngineError::InvalidRefinement { .. })
        ));
        let registry = super::registry();
        assert!(matches!(
            plan(&registry, &definitions, vec![overriding(entity("column"))]),
            Err(EngineError::UnknownConcept { .. })
        ));
    }
}

mod categories {
    use super::*;

    const CLASH: &str = "axioval:capability.clash";

    /// Ducts `d1`, `d2` and `d3` each run through one wall. `d1` is a supply
    /// duct serving the office `r1`, `d2` serves no room and states no
    /// system, and `d3` serves `r1` and the lab `r2`, whose use cannot be
    /// read.
    fn ducts(model: Model) -> EvidenceSession {
        let model = model
            .object("d1", "duct")
            .object("d2", "duct")
            .object("d3", "duct")
            .object("w1", "wall")
            .object("w2", "wall")
            .object("w3", "wall")
            .object("r1", "room")
            .object("r2", "room")
            .text("d1", "Pset", "System", "Supply")
            .text("d3", "Pset", "System", "Exhaust")
            .text("r1", "Pset", "Use", " Office ")
            .text("r2", "Pset", "Use", "Lab")
            .edge("serves", "d1", "r1")
            .edge("serves", "d3", "r1")
            .edge("serves", "d3", "r2");
        let boxes = Boxes(BTreeMap::from([
            (id("d1"), 0.0),
            (id("w1"), 0.5),
            (id("d2"), 5.0),
            (id("w2"), 5.5),
            (id("d3"), 10.0),
            (id("w3"), 10.5),
        ]));
        session(model)
            .with_host_service(ProximityServiceHandle::new(Arc::new(boxes)), &[snapshot()])
            .unwrap()
    }

    fn check(model: Model, extra: Value) -> Report {
        let registry = registry();
        let definitions = definitions(
            &registry,
            &[CLASH],
            &["duct", "wall"],
            &["System", "Use"],
            &["Pset"],
        );
        let rule = rule(
            "ducts-through-walls",
            CLASH,
            "error",
            entity("duct"),
            json!({
                "counterparts": { "type": "selector", "value": entity("wall") },
                "penetration_tolerance_metres": { "type": "number", "value": 0.01 },
            }),
            extra,
        );
        let plan = plan(&registry, &definitions, vec![rule]).unwrap();
        run(registry, plan, &ducts(model), |runtime| runtime).unwrap()
    }

    fn nested() -> Value {
        json!({ "categories": [
            { "propertySet": "t:Pset", "property": "t:System" },
            { "propertySet": "t:Pset", "property": "t:Use", "path": ["serves"] },
        ] })
    }

    /// The headings before each finding's own message.
    fn headings(report: &Report, plain: &Report) -> Vec<(String, String)> {
        report
            .findings()
            .iter()
            .zip(plain.findings())
            .map(|(finding, plain)| {
                let heading = finding
                    .message
                    .strip_suffix(&plain.message)
                    .unwrap_or_else(|| panic!("{:?} lost its message", finding.message));
                (common::subject(finding), heading.to_owned())
            })
            .collect()
    }

    #[test]
    fn findings_are_nested_under_their_subject_and_what_it_reaches() {
        let report = check(Model::default(), nested());
        let plain = check(Model::default(), json!({}));
        assert_eq!(
            headings(&report, &plain),
            [
                ("d1".into(), "[Supply] [Office] ".into()),
                ("d2".into(), "[-] [-] ".into()),
                ("d3".into(), "[Exhaust] [Lab, Office] ".into()),
            ]
        );
        // The levels are kept as data too, for sinks that label by them.
        let categories: Vec<&[String]> = report
            .findings()
            .iter()
            .map(|finding| finding.categories.as_slice())
            .collect();
        assert_eq!(
            categories,
            [
                &["Supply".to_owned(), "Office".to_owned()][..],
                &["-".to_owned(), "-".to_owned()][..],
                &["Exhaust".to_owned(), "Lab, Office".to_owned()][..],
            ]
        );
        assert!(plain.findings().iter().all(|f| f.categories.is_empty()));
        // The values heading a finding are cited beside it.
        assert!(
            report.findings()[0]
                .evidence
                .iter()
                .any(|evidence| evidence.locator.contains("System"))
        );
        assert!(report.not_evaluated().is_empty());
    }

    #[test]
    fn an_unreadable_category_leaves_the_finding_not_evaluated() {
        let report = check(Model::default().unreadable("r2"), nested());
        assert_eq!(common::subject(&report.findings()[0]), "d1");
        assert_eq!(report.findings().len(), 2);
        let [undecided] = report.not_evaluated() else {
            panic!("{report:?}");
        };
        assert_eq!(undecided.object_id(), Some(&id("d3")));
        assert!(
            undecided
                .message
                .starts_with("the finding's category cannot be read"),
            "{}",
            undecided.message
        );
    }

    #[test]
    fn a_category_names_a_declared_property() {
        let registry = registry();
        let definitions = definitions(&registry, &[CLASH], &["duct", "wall"], &[], &[]);
        let rule = rule(
            "r",
            CLASH,
            "error",
            entity("duct"),
            json!({
                "counterparts": { "type": "selector", "value": entity("wall") },
                "penetration_tolerance_metres": { "type": "number", "value": 0.01 },
            }),
            json!({ "categories": [{ "property": "t:Use" }] }),
        );
        assert!(matches!(
            plan(&registry, &definitions, vec![rule]),
            Err(EngineError::UnknownConcept { .. })
        ));
    }
}

mod locations {
    use super::*;
    use axioval_engine::{LocationMethod, LocationPolicy, Runtime};
    use axioval_ir::{Location, Place};

    const CLASH: &str = "axioval:capability.clash";

    /// Storey `s1` ("Level 1") aggregates space `r1` ("101"). Duct `d1` is
    /// contained in `r1` and clashes with wall `w1`, contained in `s1`.
    /// Duct `d2` in `r1` has no geometry.
    fn building() -> EvidenceSession {
        let model = Model::default()
            .object("s1", "IfcBuildingStorey")
            .object("r1", "IfcSpace")
            .object("d1", "duct")
            .object("d2", "duct")
            .object("w1", "wall")
            .text("s1", "Attributes", "Name", "Level 1")
            .text("r1", "Attributes", "Name", "101")
            .edge("aggregates", "s1", "r1")
            .edge("contains", "r1", "d1")
            .edge("contains", "r1", "d2")
            .edge("contains", "s1", "w1");
        let boxes = Boxes(BTreeMap::from([(id("d1"), 0.0), (id("w1"), 0.5)]));
        session(model)
            .with_host_service(ProximityServiceHandle::new(Arc::new(boxes)), &[snapshot()])
            .unwrap()
    }

    fn policy(method: LocationMethod, containment: &[&str]) -> LocationPolicy {
        LocationPolicy {
            method,
            storey_kinds: vec!["IfcBuildingStorey".into()],
            space_kinds: vec!["IfcSpace".into()],
            containment: containment.iter().map(|step| (*step).to_owned()).collect(),
            name: Some(("Attributes".into(), "Name".into())),
        }
    }

    fn check(configure: impl FnOnce(Runtime) -> Runtime) -> Report {
        let registry = registry();
        let definitions = definitions(&registry, &[CLASH], &["duct", "wall"], &[], &[]);
        let rule = rule(
            "ducts-through-walls",
            CLASH,
            "error",
            entity("duct"),
            json!({
                "counterparts": { "type": "selector", "value": entity("wall") },
                "penetration_tolerance_metres": { "type": "number", "value": 0.01 },
            }),
            json!({}),
        );
        let plan = plan(&registry, &definitions, vec![rule]).unwrap();
        run(registry, plan, &building(), configure).unwrap()
    }

    fn place(local: &str, name: &str) -> Place {
        Place {
            id: id(local),
            name: Some(name.into()),
        }
    }

    const CLIMB: &[&str] = &["contains:backward", "aggregates:backward"];

    #[test]
    fn a_clash_is_located_on_its_storey_and_in_its_space() {
        let report =
            check(|runtime| runtime.with_locations(policy(LocationMethod::Containers, CLIMB)));
        let [finding] = report.findings() else {
            panic!("{report:?}");
        };
        assert_eq!(
            finding.location,
            Some(Location {
                storeys: vec![place("s1", "Level 1")],
                spaces: vec![place("r1", "101")],
                unresolved: None,
            })
        );
        // The duct that could not be measured is located too.
        let unmeasured = report
            .not_evaluated()
            .iter()
            .find(|outcome| outcome.object_id() == Some(&id("d2")))
            .unwrap();
        assert_eq!(
            unmeasured
                .location
                .as_ref()
                .map(|location| &location.spaces),
            Some(&vec![place("r1", "101")])
        );
    }

    #[test]
    fn storeys_only_names_no_space() {
        let report =
            check(|runtime| runtime.with_locations(policy(LocationMethod::Storeys, CLIMB)));
        let location = report.findings()[0].location.clone().unwrap();
        assert_eq!(location.storeys, [place("s1", "Level 1")]);
        assert!(location.spaces.is_empty());
    }

    #[test]
    fn a_containment_that_cannot_be_climbed_is_unresolved_never_empty() {
        let report = check(|runtime| {
            runtime.with_locations(policy(LocationMethod::Containers, &["hosts:backward"]))
        });
        let location = report.findings()[0].location.clone().unwrap();
        assert!(location.unresolved.is_some(), "{location:?}");
    }

    #[test]
    fn without_a_location_method_the_report_is_unchanged() {
        let plain = check(|runtime| runtime);
        assert!(
            plain
                .findings()
                .iter()
                .all(|finding| finding.location.is_none())
        );
        let json = serde_json::to_string(&plain).unwrap();
        assert!(!json.contains("location"), "{json}");
        let located =
            check(|runtime| runtime.with_locations(policy(LocationMethod::Containers, CLIMB)));
        assert_eq!(located.findings().len(), plain.findings().len());
        assert!(
            serde_json::to_string(&located)
                .unwrap()
                .contains("\"location\"")
        );
    }

    #[test]
    fn locating_needs_a_refiner() {
        let registry = CapabilityRegistry::new().register(Clash).unwrap();
        let definitions = definitions(&registry, &[CLASH], &["duct", "wall"], &[], &[]);
        let rule = rule(
            "r",
            CLASH,
            "error",
            entity("duct"),
            json!({
                "counterparts": { "type": "selector", "value": entity("wall") },
                "penetration_tolerance_metres": { "type": "number", "value": 0.01 },
            }),
            json!({}),
        );
        let plan = plan(&registry, &definitions, vec![rule]).unwrap();
        assert!(matches!(
            run(registry, plan, &building(), |runtime| {
                runtime.with_locations(policy(LocationMethod::Containers, CLIMB))
            }),
            Err(EngineError::MissingRefiner(_))
        ));
    }
}

mod rule_summaries {
    use super::*;
    use axioval_ir::{RuleStatus, RuleSummary};

    const EXISTS: &str = "axioval:capability.property-exists";

    /// Ten walls, all but `w9` and `w10` stating a reference, and one wall
    /// whose properties cannot be read.
    fn walls(unreadable: bool) -> EvidenceSession {
        let mut model = Model::default();
        for index in 1..=10 {
            let wall = format!("w{index}");
            model = model.object(&wall, "wall");
            if index <= 8 {
                model = model.text(&wall, "Pset", "Reference", "W");
            }
        }
        if unreadable {
            model = model.object("w11", "wall").unreadable("w11");
        }
        session(model)
    }

    fn exists(id: &str, over: &str) -> Value {
        rule(
            id,
            EXISTS,
            "error",
            entity(over),
            json!({ "property": {
                "type": "propertyReference", "propertySet": "t:Pset", "property": "t:Reference",
            } }),
            json!({}),
        )
    }

    fn check(session: &EvidenceSession, summaries: bool) -> Report {
        let registry = registry();
        let definitions = definitions(
            &registry,
            &[EXISTS],
            &["wall", "column"],
            &["Reference"],
            &["Pset"],
        );
        let plan = plan(
            &registry,
            &definitions,
            vec![exists("columns", "column"), exists("walls", "wall")],
        )
        .unwrap();
        run(registry, plan, session, |runtime| {
            if summaries {
                runtime.with_rule_summaries()
            } else {
                runtime
            }
        })
        .unwrap()
    }

    fn summary(
        id: &str,
        checked: usize,
        failed: usize,
        open: usize,
        status: RuleStatus,
    ) -> RuleSummary {
        RuleSummary {
            rule_id: axioval_ir::RuleId::new(id).unwrap(),
            checked,
            failed,
            not_evaluated: open,
            status,
            timing: None,
        }
    }

    #[test]
    fn each_rule_reports_what_it_checked_and_how_it_fared() {
        let report = check(&walls(false), true);
        assert_eq!(
            report.rules(),
            [
                summary("columns", 0, 0, 0, RuleStatus::NothingSelected),
                summary("walls", 10, 2, 0, RuleStatus::Failed),
            ]
        );
    }

    #[test]
    fn an_object_not_evaluated_is_counted_apart_from_the_checked_ones() {
        let report = check(&walls(true), true);
        assert_eq!(
            report.rules()[1],
            summary("walls", 11, 2, 1, RuleStatus::Failed)
        );
    }

    #[test]
    fn without_asking_the_report_is_unchanged() {
        let report = check(&walls(false), false);
        assert!(report.rules().is_empty());
        let json = serde_json::to_string(&report).unwrap();
        assert!(!json.contains("\"rules\""), "{json}");
    }
}

mod rule_timings {
    use super::*;
    use axioval_engine::Runtime;

    const CLASH: &str = "axioval:capability.clash";

    /// Two ducts, each through a wall, measured by the host's proximity
    /// service.
    fn ducts() -> EvidenceSession {
        let model = Model::default()
            .object("d1", "duct")
            .object("d2", "duct")
            .object("w1", "wall")
            .object("w2", "wall");
        let boxes = Boxes(BTreeMap::from([
            (id("d1"), 0.0),
            (id("w1"), 0.5),
            (id("d2"), 5.0),
            (id("w2"), 5.5),
        ]));
        session(model)
            .with_host_service(ProximityServiceHandle::new(Arc::new(boxes)), &[snapshot()])
            .unwrap()
    }

    fn check(configure: impl FnOnce(Runtime) -> Runtime) -> Report {
        let registry = registry();
        let definitions = definitions(&registry, &[CLASH], &["duct", "wall"], &[], &[]);
        let rule = rule(
            "ducts-through-walls",
            CLASH,
            "warning",
            entity("duct"),
            json!({ "counterparts": { "type": "selector", "value": entity("wall") },
                "penetration_tolerance_metres": { "type": "number", "value": 0.01 } }),
            json!({}),
        );
        let plan = plan(&registry, &definitions, vec![rule]).unwrap();
        let session = ducts();
        let mut report = run(registry, plan, &session, configure).unwrap();
        report
            .identify_findings(session.project(), "axioval:test")
            .unwrap();
        report
    }

    #[test]
    fn without_timings_no_summary_carries_one() {
        let report = check(Runtime::with_rule_summaries);
        assert!(!report.rules().is_empty());
        assert!(report.rules().iter().all(|rule| rule.timing.is_none()));
        let json = serde_json::to_string(&report).unwrap();
        assert!(!json.contains("timing"), "{json}");
    }

    #[test]
    fn each_rule_carries_its_wall_time_and_the_host_services_it_called() {
        let report = check(Runtime::with_rule_timings);
        let [summary] = report.rules() else {
            panic!("{:?}", report.rules());
        };
        assert_eq!(summary.checked, 2);
        let timing = summary.timing.as_ref().expect("a timed rule");
        assert!(timing.host_seconds <= timing.wall_seconds, "{timing:?}");
        let [proximity] = timing.services.as_slice() else {
            panic!("{timing:?}");
        };
        assert_eq!(proximity.service, "proximity");
        assert!(proximity.calls > 0, "{timing:?}");
        let json = serde_json::to_value(&report).unwrap();
        assert!(
            json["rules"][0]["timing"]["wall_seconds"].is_f64(),
            "{json:#}"
        );
    }

    #[test]
    fn timings_never_change_the_report_or_its_identities() {
        let plain = check(Runtime::with_rule_summaries);
        let timed = check(Runtime::with_rule_timings);
        assert_eq!(timed, plain);
        let ids = |report: &Report| -> Vec<_> {
            report.findings().iter().map(|finding| finding.id).collect()
        };
        assert!(!plain.findings().is_empty());
        assert!(ids(&plain).iter().all(Option::is_some));
        assert_eq!(ids(&timed), ids(&plain));
        // Without its timings, the report serializes byte for byte as one
        // run without them.
        let mut stripped = timed.clone();
        for rule in &mut stripped.rules {
            rule.timing = None;
        }
        assert_eq!(
            serde_json::to_string(&stripped).unwrap(),
            serde_json::to_string(&plain).unwrap()
        );
        // A saved report with timings reads back with them.
        let read: Report = serde_json::from_str(&serde_json::to_string(&timed).unwrap()).unwrap();
        assert_eq!(read, timed);
        assert_eq!(read.rules()[0].timing, timed.rules()[0].timing);
    }
}
