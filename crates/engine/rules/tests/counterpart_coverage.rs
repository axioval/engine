//! Coverage and conformity of walls by their structural counterparts.
//!
//! `counterpart-coverage` runs as a template (#282); every fixture runs it
//! and the implementation it replaced
//! (`axioval_rules::reference::CounterpartCoverage`) and holds the template
//! to the whole outside contract (`Parity::contract()`).
#![allow(missing_docs)]

mod common;

use std::collections::BTreeMap;
use std::sync::Arc;

use axioval_engine::{
    Bounds3, CapabilityEvaluation, CompiledRule, ElevationCover, ElevationInterval,
    ElevationRequest, GeometryFidelity, ObjectBounds, PlanArea, PlanAreaError, PlanAreaService,
    PlanAreaServiceHandle, PlanLength, PlanRectangle, PlanSpan, PlanSpanError, PlanSpanService,
    PlanSpanServiceHandle, ProximityError, ProximityEvidence, ProximityRequest, ProximityService,
    ProximityServiceHandle, RectangleOrientation, RegionCover, RegionCoverRequest, VerticalExtent,
    VerticalExtentError, VerticalExtentService, VerticalExtentServiceHandle,
};
use axioval_ir::contract::{ComparisonOperator, ParameterValue, Selector};
use axioval_ir::{Evidence, NotEvaluatedReason, ObjectId, Severity};
use axioval_rules::CounterpartCoverage;
use axioval_rules::reference::CounterpartCoverage as Reference;
use common::{Model, id, kind, number, rule, selector, source, string, unevaluated};

const ID: &str = "axioval:capability.counterpart-coverage";

/// A box: plan rectangle `(x0, y0, x1, y1)`, bottom and top elevation,
/// whether it is a tessellated mesh, and the mesh's chord deviation (zero
/// when exact, and possibly for a tessellation too).
#[derive(Clone, Copy)]
struct Body {
    plan: [f64; 4],
    bottom: f64,
    top: f64,
    tessellated: bool,
    deviation: f64,
}

/// Axis-aligned boxes. A stub: it grows a rectangle into a rectangle, which
/// is all these axis-aligned cases need.
#[derive(Default)]
struct Boxes(BTreeMap<ObjectId, Body>);

impl Boxes {
    fn with(mut self, local: &str, plan: [f64; 4], bottom: f64, top: f64) -> Self {
        self.0.insert(
            id(local),
            Body {
                plan,
                bottom,
                top,
                tessellated: false,
                deviation: 0.0,
            },
        );
        self
    }

    fn tessellated(mut self, local: &str, deviation: f64) -> Self {
        let body = self.0.get_mut(&id(local)).unwrap();
        body.tessellated = true;
        body.deviation = deviation;
        self
    }

    fn get(&self, object: &ObjectId) -> Result<Body, PlanAreaError> {
        self.0
            .get(object)
            .copied()
            .ok_or_else(|| PlanAreaError::UnknownObject(object.clone()))
    }
}

fn area(
    value: f64,
    (slack, approximate): (f64, bool),
    locator: String,
) -> Result<PlanArea, PlanAreaError> {
    let mut evidence = Evidence::exact(source(), locator);
    evidence.exact = !approximate;
    PlanArea::try_new((value - slack).max(0.0), value + slack, evidence)
}

/// The area of `plan` outside every rectangle of `cover`.
fn outside(plan: [f64; 4], cover: &[[f64; 4]]) -> f64 {
    let clip = |range: (f64, f64)| (range.0.max(plan[0]), range.1.min(plan[2]));
    let mut xs = vec![plan[0], plan[2]];
    let mut ys = vec![plan[1], plan[3]];
    for rect in cover {
        let (x0, x1) = clip((rect[0], rect[2]));
        xs.extend([x0, x1]);
        ys.extend([rect[1].max(plan[1]), rect[3].min(plan[3])]);
    }
    xs.retain(|x| (plan[0]..=plan[2]).contains(x));
    ys.retain(|y| (plan[1]..=plan[3]).contains(y));
    xs.sort_by(f64::total_cmp);
    ys.sort_by(f64::total_cmp);
    let mut sum = 0.0;
    for x in xs.windows(2) {
        for y in ys.windows(2) {
            let (cx, cy) = (f64::midpoint(x[0], x[1]), f64::midpoint(y[0], y[1]));
            let covered = cover
                .iter()
                .any(|r| r[0] <= cx && cx <= r[2] && r[1] <= cy && cy <= r[3]);
            if !covered {
                sum += (x[1] - x[0]) * (y[1] - y[0]);
            }
        }
    }
    sum
}

impl PlanAreaService for Boxes {
    fn measure_region_cover(
        &self,
        request: &RegionCoverRequest,
    ) -> Result<RegionCover, PlanAreaError> {
        self.region(request)
    }

    fn measure_footprint(&self, object: &ObjectId) -> Result<PlanArea, PlanAreaError> {
        let body = self.get(object)?;
        let [x0, y0, x1, y1] = body.plan;
        area(
            (x1 - x0) * (y1 - y0),
            (body.deviation, body.tessellated),
            format!("footprint:{object}"),
        )
    }

    fn measure_plan_overlap(&self, _: &ObjectId, _: &ObjectId) -> Result<PlanArea, PlanAreaError> {
        unreachable!("coverage measures uncovered areas, not overlaps")
    }

    fn measure_uncovered_area(
        &self,
        object: &ObjectId,
        cover: &[ObjectId],
        growth_metres: f64,
    ) -> Result<PlanArea, PlanAreaError> {
        let body = self.get(object)?;
        let mut slack = body.deviation;
        let mut approximate = body.tessellated;
        let mut rects = Vec::new();
        for member in cover {
            let member = self.get(member)?;
            slack += member.deviation;
            approximate |= member.tessellated;
            let [x0, y0, x1, y1] = member.plan;
            rects.push([
                x0 - growth_metres,
                y0 - growth_metres,
                x1 + growth_metres,
                y1 + growth_metres,
            ]);
        }
        area(
            outside(body.plan, &rects),
            (slack, approximate),
            format!("uncovered:{object}"),
        )
    }

    /// Boxes seen along a coordinate axis: a cover box counts when its
    /// depth meets the subject's widened by the along growth, and a frame
    /// by the box around its members, which is their hull for these cases.
    fn measure_elevation_cover(
        &self,
        request: &ElevationRequest,
    ) -> Result<ElevationCover, PlanAreaError> {
        let along_x = request.axis()[0].abs() > 0.5;
        let view = |body: &Body| {
            let [x0, y0, x1, y1] = body.plan;
            let (s, depth) = if along_x {
                ((x0, x1), (y0, y1))
            } else {
                ((y0, y1), (x0, x1))
            };
            ([s.0, body.bottom, s.1, body.top], depth)
        };
        let subject = self.get(request.object())?;
        let (face, depth) = view(&subject);
        let (a, b) = (
            request.along_growth_metres(),
            request.vertical_growth_metres(),
        );
        let mut slack = subject.deviation;
        let mut approximate = subject.tessellated;
        let mut near = |objects: &[ObjectId]| -> Result<Vec<[f64; 4]>, PlanAreaError> {
            let mut rects = Vec::new();
            for member in objects {
                let member = self.get(member)?;
                slack += member.deviation;
                approximate |= member.tessellated;
                let (rect, across) = view(&member);
                if across.1 >= depth.0 - a && across.0 <= depth.1 + a {
                    rects.push(rect);
                }
            }
            Ok(rects)
        };
        let mut rects = near(request.cover())?;
        let framed = near(request.frame())?;
        if !framed.is_empty() {
            rects.push(framed.iter().fold(
                [
                    f64::INFINITY,
                    f64::INFINITY,
                    f64::NEG_INFINITY,
                    f64::NEG_INFINITY,
                ],
                |[s0, z0, s1, z1], r| [s0.min(r[0]), z0.min(r[1]), s1.max(r[2]), z1.max(r[3])],
            ));
        }
        let grown: Vec<[f64; 4]> = rects
            .iter()
            .map(|r| [r[0] - a, r[1] - b, r[2] + a, r[3] + b])
            .collect();
        let whole = (face[2] - face[0]) * (face[3] - face[1]);
        let open = outside(face, &grown);
        let mut evidence = Evidence::exact(source(), format!("elevation:{}", request.object()));
        evidence.exact = !approximate;
        ElevationCover::try_new(
            request.object().clone(),
            (
                (whole - subject.deviation).max(0.0),
                whole + subject.deviation,
            ),
            (
                (open - slack).max(0.0),
                (open + slack).min(whole + subject.deviation),
            ),
            evidence,
        )
    }
}

impl Boxes {
    /// The region in plan: what others and cover leave of the object tells
    /// what they share.
    fn region(&self, request: &RegionCoverRequest) -> Result<RegionCover, PlanAreaError> {
        let body = self.get(request.object())?;
        let (mut slack, mut approximate) = (body.deviation, body.tessellated);
        let mut plans = |objects: &[ObjectId], growth: f64| {
            objects
                .iter()
                .map(|member| {
                    let member = self.get(member)?;
                    slack += member.deviation;
                    approximate |= member.tessellated;
                    let [x0, y0, x1, y1] = member.plan;
                    Ok([x0 - growth, y0 - growth, x1 + growth, y1 + growth])
                })
                .collect::<Result<Vec<_>, PlanAreaError>>()
        };
        let others = plans(request.others(), 0.0)?;
        let cover = plans(request.cover(), request.growth_metres())?;
        let both: Vec<[f64; 4]> = others.iter().chain(&cover).copied().collect();
        let region = outside(body.plan, &[]) - outside(body.plan, &others);
        let open = outside(body.plan, &cover) - outside(body.plan, &both);
        let within = |value: f64| ((value - slack).max(0.0), (value + slack).max(0.0));
        let mut evidence = Evidence::exact(source(), format!("region:{}", request.object()));
        evidence.exact = !approximate;
        RegionCover::try_new(
            request.object().clone(),
            within(region),
            within(open),
            within(region - open),
            evidence,
        )
    }
}

impl ProximityService for Boxes {
    fn bounds(&self, object: &ObjectId) -> Result<ObjectBounds, ProximityError> {
        let body = self.get(object).map_err(|_| ProximityError::Unavailable)?;
        let [x0, y0, x1, y1] = body.plan;
        let fidelity = if body.tessellated {
            GeometryFidelity::tessellated(body.deviation)?
        } else {
            GeometryFidelity::Exact
        };
        ObjectBounds::try_new(
            object.clone(),
            Bounds3::try_new([x0, y0, body.bottom], [x1, y1, body.top])?,
            fidelity,
        )
    }

    fn measure_proximity(&self, _: &ProximityRequest) -> Result<ProximityEvidence, ProximityError> {
        unreachable!("coverage never measures pairwise proximity")
    }
}

/// Each box is its own least-area rectangle; a tessellated one has no
/// proven orientation.
impl PlanSpanService for Boxes {
    fn measure_diameter(&self, _: &ObjectId) -> Result<PlanLength, PlanSpanError> {
        unreachable!("coverage measures no diameters")
    }

    fn measure_span(
        &self,
        _: &ObjectId,
        _: &ObjectId,
        _: PlanSpan,
    ) -> Result<PlanLength, PlanSpanError> {
        unreachable!("coverage measures no spans")
    }

    fn measure_rectangle(&self, object: &ObjectId) -> Result<PlanRectangle, PlanSpanError> {
        let body = self
            .get(object)
            .map_err(|_| PlanSpanError::UnknownObject(object.clone()))?;
        let [x0, y0, x1, y1] = body.plan;
        let d = body.deviation;
        let mut evidence = Evidence::exact(source(), format!("rectangle:{object}"));
        evidence.exact = !body.tessellated;
        let half = |length: f64| ((length / 2.0 - d).max(0.0), length / 2.0 + d);
        PlanRectangle::try_new(
            object.clone(),
            [f64::midpoint(x0, x1), f64::midpoint(y0, y1)],
            d,
            [[1.0, 0.0], [0.0, 1.0]],
            0.0,
            [half(x1 - x0), half(y1 - y0)],
            if d == 0.0 {
                RectangleOrientation::Unique
            } else {
                RectangleOrientation::Unproven
            },
            evidence,
        )
    }
}

impl VerticalExtentService for Boxes {
    fn measure_vertical_extent(
        &self,
        object: &ObjectId,
    ) -> Result<VerticalExtent, VerticalExtentError> {
        let body = self
            .get(object)
            .map_err(|_| VerticalExtentError::UnknownObject(object.clone()))?;
        let d = body.deviation;
        let mut evidence = Evidence::exact(source(), format!("extent:{object}"));
        evidence.exact = !body.tessellated;
        VerticalExtent::try_new(
            object.clone(),
            ElevationInterval::try_new(body.bottom - d, body.bottom + d)?,
            ElevationInterval::try_new(body.top - d, body.top + d)?,
            evidence,
        )
    }
}

fn metres(value: f64) -> ParameterValue {
    ParameterValue::Quantity {
        value,
        unit: "m".into(),
    }
}

/// Walls against columns and structural walls (`structure`), graded info
/// above 1 %, warning above 25 % and error above 75 % uncovered.
fn coverage_rule(tolerances: Vec<(&'static str, ParameterValue)>) -> CompiledRule {
    let mut parameters = vec![
        ("counterparts", selector(kind("structure"))),
        ("info_above", number(0.01)),
        ("warning_above", number(0.25)),
        ("error_above", number(0.75)),
    ];
    parameters.extend(tolerances);
    rule(ID, kind("wall"), parameters)
}

fn model(boxes: &Boxes) -> Model {
    boxes.0.keys().fold(Model::default(), |model, object| {
        let kind = match object.local_id.as_bytes()[0] {
            b'w' => "wall",
            b'b' => "beam",
            _ => "structure",
        };
        model.object(&object.local_id, kind)
    })
}

/// The template's evaluation, held to the replaced implementation's whole
/// contract.
fn run_with(model: Model, boxes: Boxes, rule: &CompiledRule) -> CapabilityEvaluation {
    let shared = Arc::new(boxes);
    model.holding_contract(
        &CounterpartCoverage,
        &Reference,
        rule,
        |services| {
            services
                .register(PlanAreaServiceHandle::new(shared.clone()))
                .unwrap();
            services
                .register(ProximityServiceHandle::new(shared.clone()))
                .unwrap();
            services
                .register(VerticalExtentServiceHandle::new(shared.clone()))
                .unwrap();
            services
                .register(PlanSpanServiceHandle::new(shared.clone()))
                .unwrap();
        },
        &[],
        0.0,
    )
}

fn run(boxes: Boxes, rule: &CompiledRule) -> CapabilityEvaluation {
    run_with(model(&boxes), boxes, rule)
}

/// `(object, severity, message)` of every finding, sorted.
fn graded(evaluation: &CapabilityEvaluation) -> Vec<(String, Severity, String)> {
    let mut found: Vec<_> = evaluation
        .findings()
        .iter()
        .map(|finding| {
            (
                common::subject(finding),
                finding.severity.clone(),
                finding.message.clone(),
            )
        })
        .collect();
    found.sort_by(|a, b| (&a.0, &a.2).cmp(&(&b.0, &b.2)));
    found
}

/// Three 4 m walls, 0.2 m thick and 3 m high: `w1` stands on a structural
/// wall of its own size, `w2` on nothing, and `w3` on one along half of it.
fn three_walls() -> Boxes {
    Boxes::default()
        .with("w1", [0.0, 0.0, 4.0, 0.2], 0.0, 3.0)
        .with("s1", [0.0, 0.0, 4.0, 0.2], 0.0, 3.0)
        .with("w2", [0.0, 5.0, 4.0, 5.2], 0.0, 3.0)
        .with("w3", [0.0, 10.0, 4.0, 10.2], 0.0, 3.0)
        .with("s3", [0.0, 10.0, 2.0, 10.2], 0.0, 3.0)
}

#[test]
fn a_wall_with_no_counterpart_and_a_partly_covered_one_are_graded() {
    let evaluation = run(
        three_walls(),
        &coverage_rule(vec![("tolerance", metres(0.02))]),
    );
    let found = graded(&evaluation);
    assert_eq!(found.len(), 3, "{found:#?}");
    // Nothing stands under w2: all of it is uncovered, in plan and height.
    assert_eq!(found[0].0, "w2");
    assert_eq!(found[0].1, Severity::Error);
    assert_eq!(
        found[0].2,
        "height: 1 of the height (3 of 3 m) lies outside every counterpart overlapping it in \
         plan, grown by 0.02 m; no counterpart overlaps it"
    );
    assert_eq!(
        found[1],
        (
            "w2".to_owned(),
            Severity::Error,
            "plan: 1 of the footprint (0.8 of 0.8 m²) lies outside every counterpart grown by \
             0.02 m; no counterpart overlaps it"
                .to_owned()
        )
    );
    // Half of w3 is uncovered in plan, less the 2 cm the grown column
    // reaches past its end; its height is covered where they meet.
    assert_eq!(found[2].0, "w3");
    assert_eq!(found[2].1, Severity::Warning);
    assert!(
        found[2]
            .2
            .starts_with("plan: 0.495 of the footprint (0.396 of 0.8 m²)"),
        "{}",
        found[2].2
    );
    assert_eq!(
        evaluation.findings()[2].related,
        vec![id("s3")],
        "the counterpart is named"
    );
    assert!(evaluation.not_evaluated_outcomes().is_empty());
}

#[test]
fn conformity_takes_separate_tolerances_and_a_negative_one_switches_a_check_off() {
    // A structural wall shifted 3 cm across and 0.5 m lower than w1.
    let shifted = || {
        Boxes::default()
            .with("w1", [0.0, 0.0, 4.0, 0.2], 0.0, 3.0)
            .with("s1", [0.0, 0.03, 4.0, 0.23], 0.0, 2.5)
    };
    // Within 5 cm across it conforms in plan; its height is not checked.
    let plan_only = coverage_rule(vec![
        ("horizontal_tolerance", metres(0.05)),
        ("vertical_tolerance", metres(-1.0)),
    ]);
    let evaluation = run(shifted(), &plan_only);
    assert!(graded(&evaluation).is_empty(), "{:#?}", graded(&evaluation));
    assert!(evaluation.not_evaluated_outcomes().is_empty());

    // With 1 cm across, a 2 cm strip stays uncovered: 10 %, info.
    let tight = coverage_rule(vec![
        ("horizontal_tolerance", metres(0.01)),
        ("vertical_tolerance", metres(-1.0)),
    ]);
    let found = graded(&run(shifted(), &tight));
    assert_eq!(found.len(), 1, "{found:#?}");
    assert_eq!(found[0].1, Severity::Info);
    assert!(
        found[0].2.starts_with("plan: 0.1 of the footprint"),
        "{found:#?}"
    );

    // Height only: the top 0.5 m of 3 m is uncovered, or 0.4 m within 10 cm.
    let height_only = |vertical: f64| {
        coverage_rule(vec![
            ("horizontal_tolerance", metres(-1.0)),
            ("vertical_tolerance", metres(vertical)),
        ])
    };
    let found = graded(&run(shifted(), &height_only(0.0)));
    assert_eq!(found.len(), 1, "{found:#?}");
    assert!(
        found[0]
            .2
            .starts_with("height: 0.1667 of the height (0.5 of 3 m)"),
        "{found:#?}"
    );
    let found = graded(&run(shifted(), &height_only(0.1)));
    assert!(
        found[0]
            .2
            .starts_with("height: 0.1333 of the height (0.4 of 3 m)"),
        "{found:#?}"
    );
    assert_eq!(found[0].1, Severity::Info);
}

#[test]
fn one_tolerance_covers_both_checks() {
    let shifted = Boxes::default()
        .with("w1", [0.0, 0.0, 4.0, 0.2], 0.0, 3.0)
        .with("s1", [0.0, 0.03, 4.0, 0.23], 0.0, 2.95);
    // 5 cm covers both the 3 cm shift and the 5 cm short top.
    let evaluation = run(shifted, &coverage_rule(vec![("tolerance", metres(0.05))]));
    assert!(graded(&evaluation).is_empty(), "{:#?}", graded(&evaluation));
    assert!(evaluation.not_evaluated_outcomes().is_empty());
}

/// Structure is `structure`, or anything whose `Pset.LoadBearing` exists.
fn structure_or_load_bearing() -> Selector {
    Selector::AnyOf {
        operands: vec![
            kind("structure"),
            Selector::Property {
                property_set: Some("Pset".into()),
                property: "LoadBearing".into(),
                operator: ComparisonOperator::Exists,
                value: None,
                case_sensitive: true,
                trim: false,
                quantifier: None,
                precision: None,
            },
        ],
    }
}

#[test]
fn an_undecided_counterpart_leaves_only_a_pass_standing() {
    // `b2` might be structure under w2; w1 is covered either way.
    let boxes = three_walls().with("b2", [0.0, 5.0, 4.0, 5.2], 0.0, 3.0);
    let model = model(&boxes).unreadable("b2");
    let mut declared = coverage_rule(vec![("tolerance", metres(0.02))]);
    declared
        .parameters
        .insert("counterparts".into(), selector(structure_or_load_bearing()));
    let evaluation = run_with(model, boxes, &declared);
    let found = graded(&evaluation);
    // w3's half cover is a finding whatever b2 is: it stands far away.
    assert_eq!(
        found.iter().map(|f| f.0.as_str()).collect::<Vec<_>>(),
        ["w3"],
        "{found:#?}"
    );
    let outcomes = unevaluated(&evaluation);
    assert_eq!(
        outcomes,
        [
            ("w2".to_owned(), NotEvaluatedReason::IncompleteEvidence),
            ("w2".to_owned(), NotEvaluatedReason::IncompleteEvidence),
        ],
        "{outcomes:#?}"
    );
    assert!(
        evaluation.not_evaluated_outcomes()[0]
            .message()
            .contains("straddles the threshold 0.01"),
        "{:?}",
        evaluation.not_evaluated_outcomes()
    );
}

#[test]
fn a_counterpart_without_a_readable_extent_leaves_only_a_pass_standing() {
    let boxes = three_walls();
    // `s9` is selected but has no geometry: it may stand anywhere.
    let model = model(&boxes).object("s9", "structure");
    let evaluation = run_with(
        model,
        boxes,
        &coverage_rule(vec![("tolerance", metres(0.02))]),
    );
    assert!(graded(&evaluation).is_empty(), "{:#?}", graded(&evaluation));
    let mut objects: Vec<String> = unevaluated(&evaluation)
        .into_iter()
        .map(|(object, _)| object)
        .collect();
    objects.dedup();
    // w1 passes; w2 and w3 might be covered by s9.
    assert_eq!(objects, ["w2", "w3"]);
    assert!(
        evaluation.not_evaluated_outcomes()[0]
            .message()
            .contains("1 counterpart(s) have no readable extent")
    );
}

#[test]
fn a_share_straddling_a_higher_threshold_is_graded_by_its_upper_bound() {
    // A tessellated counterpart under 70 % of the wall: 30 % uncovered,
    // give or take its deviation's slack.
    let boxes = Boxes::default()
        .with("w1", [0.0, 0.0, 4.0, 0.2], 0.0, 3.0)
        .with("s1", [0.0, 0.0, 2.8, 0.2], 0.0, 3.0)
        .tessellated("s1", 0.05);
    let rule = coverage_rule(vec![
        ("horizontal_tolerance", metres(0.0)),
        ("vertical_tolerance", metres(-1.0)),
    ]);
    let found = graded(&run(boxes, &rule));
    assert_eq!(found.len(), 1, "{found:#?}");
    // Between 0.24 and 0.36 m² of 0.8: 0.3 ± 0.0625, across 25 %.
    assert_eq!(found[0].1, Severity::Warning);
    assert!(
        found[0]
            .2
            .ends_with("graded warning by its upper bound, at least info"),
        "{found:#?}"
    );
}

#[test]
fn invalid_declarations_refuse_the_rule() {
    for (tolerances, bands) in [
        (vec![], vec![("info_above", number(0.0))]),
        (
            vec![
                ("tolerance", metres(0.02)),
                ("horizontal_tolerance", metres(0.02)),
            ],
            vec![("info_above", number(0.0))],
        ),
        (
            vec![("horizontal_tolerance", metres(0.02))],
            vec![("info_above", number(0.0))],
        ),
        (
            vec![("tolerance", metres(-1.0))],
            vec![("info_above", number(0.0))],
        ),
        (
            vec![(
                "tolerance",
                ParameterValue::Quantity {
                    value: 1.0,
                    unit: "m2".into(),
                },
            )],
            vec![("info_above", number(0.0))],
        ),
        (vec![("tolerance", metres(0.0))], vec![]),
        (
            vec![("tolerance", metres(0.0))],
            vec![("info_above", number(0.5)), ("error_above", number(0.5))],
        ),
        (
            vec![("tolerance", metres(0.0))],
            vec![("warning_above", number(1.0))],
        ),
    ] {
        let mut parameters = vec![("counterparts", selector(kind("structure")))];
        parameters.extend(tolerances);
        parameters.extend(bands);
        let evaluation = run(three_walls(), &rule(ID, kind("wall"), parameters));
        assert!(evaluation.findings().is_empty());
        let outcomes = unevaluated(&evaluation);
        assert_eq!(
            outcomes,
            [("-".to_owned(), NotEvaluatedReason::InvalidDeclaration)],
            "{:?}",
            evaluation.not_evaluated_outcomes()
        );
    }
}

#[test]
fn a_missing_service_leaves_every_wall_not_evaluated() {
    let evaluation = model(&three_walls()).holding_contract(
        &CounterpartCoverage,
        &Reference,
        &coverage_rule(vec![("tolerance", metres(0.0))]),
        |_| {},
        &[],
        0.0,
    );
    assert!(evaluation.findings().is_empty());
    assert_eq!(
        unevaluated(&evaluation),
        ["w1", "w2", "w3"].map(|wall| (wall.to_owned(), NotEvaluatedReason::MissingService))
    );
}

fn degrees(value: f64) -> ParameterValue {
    ParameterValue::Quantity {
        value,
        unit: "deg".into(),
    }
}

/// `w1` along x with `p1`, a structural wall across it, standing on its
/// middle.
fn crossed() -> Boxes {
    Boxes::default()
        .with("w1", [0.0, 0.0, 4.0, 0.2], 0.0, 3.0)
        .with("p1", [1.9, -1.0, 2.1, 1.2], 0.0, 3.0)
}

#[test]
fn a_perpendicular_counterpart_counts_only_without_an_axis_tolerance() {
    // Without an axis tolerance, p1 covers w1's height where they cross.
    let found = graded(&run(
        crossed(),
        &coverage_rule(vec![("tolerance", metres(0.0))]),
    ));
    assert_eq!(found.len(), 1, "{found:#?}");
    assert!(
        found[0].2.starts_with("plan: 0.95 of the footprint"),
        "{found:#?}"
    );

    // Within 5 degrees of parallel only, p1 is no counterpart at all.
    let evaluation = run(
        crossed(),
        &coverage_rule(vec![
            ("tolerance", metres(0.0)),
            ("axis_tolerance", degrees(5.0)),
        ]),
    );
    let found = graded(&evaluation);
    assert_eq!(found.len(), 2, "{found:#?}");
    assert!(
        found
            .iter()
            .all(|(_, _, message)| message.ends_with("no counterpart overlaps it")),
        "{found:#?}"
    );
    assert!(evaluation.not_evaluated_outcomes().is_empty());
}

#[test]
fn a_parallel_counterpart_counts_with_an_axis_tolerance() {
    let boxes = three_walls();
    let found = graded(&run(
        boxes,
        &coverage_rule(vec![
            ("tolerance", metres(0.02)),
            ("axis_tolerance", degrees(5.0)),
        ]),
    ));
    // As without the tolerance: every structural wall is parallel.
    assert_eq!(
        found.iter().map(|f| f.0.as_str()).collect::<Vec<_>>(),
        ["w2", "w2", "w3"],
        "{found:#?}"
    );
}

#[test]
fn a_counterpart_without_a_long_axis_is_an_undecided_cover() {
    // A square column under all of w1: it may or may not share its axis.
    let boxes = Boxes::default()
        .with("w1", [0.0, 0.0, 4.0, 0.2], 0.0, 3.0)
        .with("q1", [0.0, -1.9, 4.0, 2.1], 0.0, 3.0);
    let evaluation = run(
        boxes,
        &coverage_rule(vec![
            ("tolerance", metres(0.0)),
            ("axis_tolerance", degrees(5.0)),
        ]),
    );
    assert!(graded(&evaluation).is_empty(), "{:#?}", graded(&evaluation));
    let outcomes = evaluation.not_evaluated_outcomes();
    assert_eq!(outcomes.len(), 2, "{outcomes:?}");
    assert!(
        outcomes
            .iter()
            .all(|outcome| outcome.message().contains("too close to equal")),
        "{outcomes:?}"
    );
}

#[test]
fn an_element_without_proven_axes_leaves_every_cover_undecided() {
    // w1 is tessellated: which way it runs is not proven.
    let boxes = three_walls().tessellated("w1", 0.001);
    let evaluation = run(
        boxes,
        &coverage_rule(vec![
            ("tolerance", metres(0.02)),
            ("axis_tolerance", degrees(5.0)),
        ]),
    );
    let outcomes: Vec<String> = unevaluated(&evaluation)
        .into_iter()
        .map(|(object, _)| object)
        .collect();
    assert_eq!(
        outcomes,
        ["w1", "w1"],
        "{:?}",
        evaluation.not_evaluated_outcomes()
    );
    assert!(
        evaluation.not_evaluated_outcomes()[0]
            .message()
            .contains("is tessellated")
    );
}

/// `w1` stands on a full-height structural wall along its left half and a
/// half-height one along its right half.
fn two_heights() -> Boxes {
    Boxes::default()
        .with("w1", [0.0, 0.0, 4.0, 0.2], 0.0, 3.0)
        .with("s1", [0.0, 0.0, 2.0, 0.2], 0.0, 3.0)
        .with("s2", [2.0, 0.0, 4.0, 0.2], 0.0, 1.5)
}

fn elevation_rule(extra: Vec<(&'static str, ParameterValue)>) -> CompiledRule {
    let mut tolerances = vec![
        ("tolerance", metres(0.02)),
        ("measure", string("elevation")),
    ];
    tolerances.extend(extra);
    coverage_rule(tolerances)
}

#[test]
fn two_heights_pass_plan_and_height_but_fail_in_elevation() {
    let separate = run(
        two_heights(),
        &coverage_rule(vec![("tolerance", metres(0.02))]),
    );
    assert!(graded(&separate).is_empty(), "{:#?}", graded(&separate));
    assert!(separate.not_evaluated_outcomes().is_empty());

    let evaluation = run(two_heights(), &elevation_rule(vec![]));
    let found = graded(&evaluation);
    assert_eq!(found.len(), 1, "{found:#?}");
    // The upper right quarter, less 2 cm along and in height:
    // 1.98 × 1.48 of 12 m².
    assert_eq!(found[0].1, Severity::Info);
    assert_eq!(
        found[0].2,
        "elevation: 0.2442 of the elevation (2.9304 of 12 m²) lies outside every \
         counterpart, grown by 0.02 m along its axis and 0.02 m in height"
    );
    assert_eq!(evaluation.findings()[0].related, vec![id("s1"), id("s2")]);
    let deviation = evaluation.deviation(0).expect("graded");
    // 0.2442 over the lowest threshold of 0.01.
    assert!((deviation.lower() - 23.42).abs() < 1e-6, "{deviation:?}");
    assert!(evaluation.not_evaluated_outcomes().is_empty());
}

/// `w1` fills the bay of two columns and a beam (`bc1`, `bc2`, `bb`).
fn bay() -> Boxes {
    Boxes::default()
        .with("w1", [0.0, 0.0, 4.0, 0.2], 0.0, 3.0)
        .with("bc1", [-0.3, 0.0, 0.0, 0.2], 0.0, 3.0)
        .with("bc2", [4.0, 0.0, 4.3, 0.2], 0.0, 3.0)
        .with("bb", [-0.3, 0.0, 4.3, 0.2], 3.0, 3.4)
}

#[test]
fn a_wall_filling_a_frame_passes_with_infill_on() {
    let without = graded(&run(bay(), &elevation_rule(vec![])));
    assert_eq!(without.len(), 1, "{without:#?}");
    assert_eq!(without[0].1, Severity::Error);

    let evaluation = run(
        bay(),
        &elevation_rule(vec![("infill_counterparts", selector(kind("beam")))]),
    );
    assert!(graded(&evaluation).is_empty(), "{:#?}", graded(&evaluation));
    assert!(evaluation.not_evaluated_outcomes().is_empty());
}

#[test]
fn the_infill_covers_only_above_its_share() {
    // A structural wall under 60 % of w1 leaves less than half uncovered,
    // so the frame's infill does not count.
    let boxes = bay().with("s1", [0.0, 0.0, 2.4, 0.2], 0.0, 3.0);
    let found = graded(&run(
        boxes,
        &elevation_rule(vec![("infill_counterparts", selector(kind("beam")))]),
    ));
    assert_eq!(found.len(), 1, "{found:#?}");
    assert!(
        found[0]
            .2
            .starts_with("elevation: 0.395 of the elevation (4.74 of 12 m²)"),
        "{found:#?}"
    );
    // Above a share of a third it does.
    let boxes = bay().with("s1", [0.0, 0.0, 2.4, 0.2], 0.0, 3.0);
    let evaluation = run(
        boxes,
        &elevation_rule(vec![
            ("infill_counterparts", selector(kind("beam"))),
            ("infill_above", number(0.3)),
        ]),
    );
    assert!(graded(&evaluation).is_empty(), "{:#?}", graded(&evaluation));
}

#[test]
fn an_element_without_a_long_axis_has_no_elevation() {
    let boxes = Boxes::default()
        .with("w1", [0.0, 0.0, 1.0, 1.0], 0.0, 3.0)
        .with("s1", [0.0, 0.0, 1.0, 1.0], 0.0, 3.0);
    let evaluation = run(boxes, &elevation_rule(vec![]));
    assert!(evaluation.findings().is_empty());
    let outcomes = evaluation.not_evaluated_outcomes();
    assert_eq!(outcomes.len(), 1, "{outcomes:?}");
    assert!(
        outcomes[0].message().contains("no long axis"),
        "{outcomes:?}"
    );
}

#[test]
fn invalid_elevation_declarations_refuse_the_rule() {
    for parameters in [
        vec![("tolerance", metres(0.02)), ("measure", string("section"))],
        vec![
            ("measure", string("elevation")),
            ("horizontal_tolerance", metres(0.02)),
            ("vertical_tolerance", metres(-1.0)),
        ],
        vec![
            ("tolerance", metres(0.02)),
            ("infill_counterparts", selector(kind("beam"))),
        ],
        vec![
            ("tolerance", metres(0.02)),
            ("measure", string("elevation")),
            ("infill_above", number(0.5)),
        ],
        vec![
            ("tolerance", metres(0.02)),
            ("measure", string("elevation")),
            ("infill_counterparts", selector(kind("beam"))),
            ("infill_above", number(1.0)),
        ],
    ] {
        let evaluation = run(bay(), &coverage_rule(parameters));
        assert_eq!(
            unevaluated(&evaluation),
            [("-".to_owned(), NotEvaluatedReason::InvalidDeclaration)],
            "{:?}",
            evaluation.not_evaluated_outcomes()
        );
    }
}

/// The measured uncovered area over the measured footprint, graded by the
/// rule's bands, reaches the plan check's grades.
#[test]
fn the_measured_uncovered_share_reaches_the_plan_grades() {
    let evaluation = run(
        three_walls(),
        &coverage_rule(vec![("tolerance", metres(0.02))]),
    );
    let (project, mut services) = model(&three_walls()).services();
    services
        .register(PlanAreaServiceHandle::new(Arc::new(three_walls())))
        .unwrap();
    for wall in ["w1", "w2", "w3"] {
        let read = |name: &str| {
            common::measured(&services, &project, &id(wall), name)
                .unwrap()
                .unwrap()
        };
        let (uncovered, area) = (
            read("uncovered_area;by=structure;growth=0.02"),
            read("area"),
        );
        let share = (uncovered.0 / area.1, uncovered.1 / area.0);
        let band = |share: f64| {
            if share > 0.75 {
                Some(Severity::Error)
            } else if share > 0.25 {
                Some(Severity::Warning)
            } else if share > 0.01 {
                Some(Severity::Info)
            } else {
                None
            }
        };
        assert_eq!(band(share.0), band(share.1), "{wall} straddles a band");
        let graded = evaluation
            .findings()
            .iter()
            .find(|finding| {
                common::subject(finding) == wall && finding.message.starts_with("plan:")
            })
            .map(|finding| finding.severity.clone());
        assert_eq!(band(share.0), graded, "{wall}: {share:?}");
    }
}

/// Each band as an expression rule over the measured uncovered shares, at
/// the band's severity: an element passes a band where every check's share
/// is at most its threshold. Absorbed together, they grade an element by
/// the most severe band it surely exceeds.
mod as_expressions {
    use axioval_rules::parity::{Difference, Outcome, ParityEvidence};
    use serde_json::{Value, json};

    use super::*;

    fn share(check: &str) -> Value {
        json!({"kind": "property", "propertySet": "axioval:measured",
            "property": format!("counterpart_uncovered_share;by=structure;{check}")})
    }

    /// The capability under `declared` and the band rules over `checks`,
    /// both on `boxes`, compared by the parity harness.
    fn parity(
        boxes: &dyn Fn() -> Boxes,
        model: &dyn Fn() -> Model,
        declared: &CompiledRule,
        checks: &[&str],
    ) -> ParityEvidence {
        let expected = run_with(model(), boxes(), declared);
        let register = |services: &mut axioval_engine::ServiceRegistry| {
            let shared = Arc::new(boxes());
            services
                .register(PlanAreaServiceHandle::new(shared.clone()))
                .unwrap();
            services
                .register(ProximityServiceHandle::new(shared.clone()))
                .unwrap();
            services
                .register(VerticalExtentServiceHandle::new(shared.clone()))
                .unwrap();
            services
                .register(PlanSpanServiceHandle::new(shared))
                .unwrap();
        };
        let mut rewritten = CapabilityEvaluation::default();
        for (threshold, severity) in [
            (0.75, axioval_ir::contract::Severity::Error),
            (0.25, axioval_ir::contract::Severity::Warning),
            (0.01, axioval_ir::contract::Severity::Info),
        ] {
            let requirement = json!({"kind": "and", "operands": checks.iter().map(|check| {
                json!({"kind": "compare", "operator": "lessThanOrEquals", "left": share(check),
                    "right": {"kind": "literal", "value": {"type": "number", "value": threshold}}})
            }).collect::<Vec<_>>()});
            let mut band = rule(
                "axioval:capability.expression",
                kind("wall"),
                vec![("requirement", common::expression(requirement))],
            );
            band.severity = severity;
            rewritten.absorb(model().evaluate_measured(
                &axioval_rules::ExpressionRequirement,
                &band,
                register,
            ));
        }
        // One rule per band finds a share in every band it exceeds, where
        // the capability reports it once at its grade (divergence D1).
        axioval_rules::parity::Parity::outcomes()
            .uncounted()
            .compare_evaluations((ID, &expected), ("expression", &rewritten))
    }

    /// [`parity`] over `boxes` and their own model.
    fn of(boxes: &dyn Fn() -> Boxes, declared: &CompiledRule, checks: &[&str]) -> ParityEvidence {
        parity(boxes, &|| model(&boxes()), declared, checks)
    }

    fn holds(parity: &ParityEvidence) {
        assert!(parity.holds(), "{}", parity.diff());
    }

    #[test]
    fn plan_and_height_shares_reach_the_grades() {
        let both = |growth: &str| {
            [
                format!("horizontal={growth}"),
                format!("measure=height;horizontal={growth};vertical={growth}"),
            ]
        };
        let [plan, height] = both("0.02");
        let evidence = of(
            &three_walls,
            &coverage_rule(vec![("tolerance", metres(0.02))]),
            &[&plan, &height],
        );
        holds(&evidence);
        assert_eq!(evidence.found, 2);
        let shifted = || {
            Boxes::default()
                .with("w1", [0.0, 0.0, 4.0, 0.2], 0.0, 3.0)
                .with("s1", [0.0, 0.03, 4.0, 0.23], 0.0, 2.5)
        };
        for (horizontal, found) in [(0.05, 0), (0.01, 1)] {
            let evidence = of(
                &shifted,
                &coverage_rule(vec![
                    ("horizontal_tolerance", metres(horizontal)),
                    ("vertical_tolerance", metres(-1.0)),
                ]),
                &[&format!("horizontal={horizontal}")],
            );
            holds(&evidence);
            assert_eq!(evidence.found, found);
        }
        for vertical in [0.0, 0.1] {
            let evidence = of(
                &shifted,
                &coverage_rule(vec![
                    ("horizontal_tolerance", metres(-1.0)),
                    ("vertical_tolerance", metres(vertical)),
                ]),
                &[&format!("measure=height;vertical={vertical}")],
            );
            holds(&evidence);
            assert_eq!(evidence.found, 1);
        }
        let short = || {
            Boxes::default()
                .with("w1", [0.0, 0.0, 4.0, 0.2], 0.0, 3.0)
                .with("s1", [0.0, 0.03, 4.0, 0.23], 0.0, 2.95)
        };
        let [plan, height] = both("0.05");
        let evidence = of(
            &short,
            &coverage_rule(vec![("tolerance", metres(0.05))]),
            &[&plan, &height],
        );
        holds(&evidence);
        assert_eq!(evidence.objects, 0);
    }

    #[test]
    fn blind_counterparts_and_missing_services_leave_the_same_walls_open() {
        let [plan, height] = [
            "horizontal=0.02",
            "measure=height;horizontal=0.02;vertical=0.02",
        ];
        let declared = coverage_rule(vec![("tolerance", metres(0.02))]);
        // `s9` is selected but has no geometry: it may stand anywhere.
        let evidence = parity(
            &three_walls,
            &|| model(&three_walls()).object("s9", "structure"),
            &declared,
            &[plan, height],
        );
        holds(&evidence);
        assert_eq!((evidence.found, evidence.open), (0, 2));
        // Without any service every wall is open.
        let expected = model(&three_walls()).evaluate(&CounterpartCoverage, &declared);
        let mut band = rule(
            "axioval:capability.expression",
            kind("wall"),
            vec![(
                "requirement",
                common::expression(json!({"kind": "compare", "operator": "lessThanOrEquals",
                    "left": share(plan),
                    "right": {"kind": "literal", "value": {"type": "number", "value": 0.01}}})),
            )],
        );
        band.severity = axioval_ir::contract::Severity::Info;
        let rewritten = model(&three_walls()).evaluate_measured(
            &axioval_rules::ExpressionRequirement,
            &band,
            |_| {},
        );
        let evidence =
            axioval_rules::parity::compare_evaluations((ID, &expected), ("expression", &rewritten));
        holds(&evidence);
        assert_eq!(evidence.open, 3);
    }

    #[test]
    fn axis_tolerances_reach_the_grades() {
        let both = |growth: &str, axis: &str| {
            [
                format!("horizontal={growth}{axis}"),
                format!("measure=height;horizontal={growth};vertical={growth}{axis}"),
            ]
        };
        let [plan, height] = both("0", "");
        holds(&of(
            &crossed,
            &coverage_rule(vec![("tolerance", metres(0.0))]),
            &[&plan, &height],
        ));
        let [plan, height] = both("0", ";axis_tolerance=5");
        let parallel = coverage_rule(vec![
            ("tolerance", metres(0.0)),
            ("axis_tolerance", degrees(5.0)),
        ]);
        let evidence = of(&crossed, &parallel, &[&plan, &height]);
        holds(&evidence);
        assert_eq!(evidence.found, 1);
        // A square column may or may not share the wall's axis.
        let square = || {
            Boxes::default()
                .with("w1", [0.0, 0.0, 4.0, 0.2], 0.0, 3.0)
                .with("q1", [0.0, -1.9, 4.0, 2.1], 0.0, 3.0)
        };
        let evidence = of(&square, &parallel, &[&plan, &height]);
        holds(&evidence);
        assert_eq!(evidence.open, 1);
        let [plan, height] = both("0.02", ";axis_tolerance=5");
        let parallel = coverage_rule(vec![
            ("tolerance", metres(0.02)),
            ("axis_tolerance", degrees(5.0)),
        ]);
        let evidence = of(&three_walls, &parallel, &[&plan, &height]);
        holds(&evidence);
        assert_eq!(evidence.found, 2);
        // A tessellated wall has no proven axes.
        let unproven = || three_walls().tessellated("w1", 0.001);
        let evidence = of(&unproven, &parallel, &[&plan, &height]);
        holds(&evidence);
        assert_eq!(evidence.open, 1);
    }

    #[test]
    fn elevation_shares_and_frames_reach_the_grades() {
        let elevation = "measure=elevation;horizontal=0.02;vertical=0.02";
        let evidence = of(&two_heights, &elevation_rule(vec![]), &[elevation]);
        holds(&evidence);
        assert_eq!(evidence.found, 1);
        holds(&of(&bay, &elevation_rule(vec![]), &[elevation]));
        let framed = format!("{elevation};frame=beam");
        let infill = elevation_rule(vec![("infill_counterparts", selector(kind("beam")))]);
        let evidence = of(&bay, &infill, &[&framed]);
        holds(&evidence);
        assert_eq!(evidence.objects, 0);
        let partly = || bay().with("s1", [0.0, 0.0, 2.4, 0.2], 0.0, 3.0);
        let evidence = of(&partly, &infill, &[&framed]);
        holds(&evidence);
        assert_eq!(evidence.found, 1);
        let evidence = of(
            &partly,
            &elevation_rule(vec![
                ("infill_counterparts", selector(kind("beam"))),
                ("infill_above", number(0.3)),
            ]),
            &[&format!("{framed};infill_above=0.3")],
        );
        holds(&evidence);
        assert_eq!(evidence.objects, 0);
        let square = || {
            Boxes::default()
                .with("w1", [0.0, 0.0, 1.0, 1.0], 0.0, 3.0)
                .with("s1", [0.0, 0.0, 1.0, 1.0], 0.0, 3.0)
        };
        let evidence = of(&square, &elevation_rule(vec![]), &[elevation]);
        holds(&evidence);
        assert_eq!(evidence.open, 1);
    }

    /// A share above the lowest threshold straddling a higher one: the
    /// capability grades it by the band its upper bound reaches, while the
    /// band rules find it only in the band it surely exceeds and leave the
    /// higher band open, which the harness reads as the milder finding.
    #[test]
    fn a_share_straddling_a_higher_band_is_graded_milder() {
        let boxes = || {
            Boxes::default()
                .with("w1", [0.0, 0.0, 4.0, 0.2], 0.0, 3.0)
                .with("s1", [0.0, 0.0, 2.8, 0.2], 0.0, 3.0)
                .tessellated("s1", 0.05)
        };
        let declared = coverage_rule(vec![
            ("horizontal_tolerance", metres(0.0)),
            ("vertical_tolerance", metres(-1.0)),
        ]);
        let evidence = of(&boxes, &declared, &["horizontal=0"]);
        assert_eq!(
            evidence.differences,
            vec![Difference {
                scope: id("w1").into(),
                capability: Some(Outcome::Finding {
                    severity: Severity::Warning,
                    exact: false
                }),
                expression: Some(Outcome::Finding {
                    severity: Severity::Info,
                    exact: false
                }),
                details: vec![],
            }]
        );
    }
}

/// Covered by a tessellated counterpart, the uncovered share is never
/// exact; covered by an exact one, it is. (A plan area is a point exactly
/// when exact, so a tessellation always widens it.)
#[test]
fn a_share_measured_on_a_tessellation_is_inexact() {
    for (deviation, exact) in [(Some(0.05), false), (None, true)] {
        let mut boxes = Boxes::default()
            .with("w1", [0.0, 0.0, 4.0, 0.2], 0.0, 3.0)
            .with("s1", [0.0, 0.0, 2.8, 0.2], 0.0, 3.0);
        if let Some(deviation) = deviation {
            boxes = boxes.tessellated("s1", deviation);
        }
        let (project, mut services) = model(&boxes).services();
        let shared = Arc::new(boxes);
        services
            .register(PlanAreaServiceHandle::new(shared.clone()))
            .unwrap();
        services
            .register(ProximityServiceHandle::new(shared.clone()))
            .unwrap();
        services
            .register(VerticalExtentServiceHandle::new(shared.clone()))
            .unwrap();
        services
            .register(PlanSpanServiceHandle::new(shared))
            .unwrap();
        let ((lower, upper), cited) = common::measured_cited(
            &services,
            &project,
            &id("w1"),
            "counterpart_uncovered_share;by=structure;horizontal=0",
        )
        .unwrap()
        .unwrap();
        assert!(
            lower <= 0.3 + 1e-9 && 0.3 - 1e-9 <= upper,
            "{lower}..{upper}"
        );
        assert_eq!(cited, exact, "deviation {deviation:?}");
        // The part uncovered and the whole are cited alike.
        for (name, area) in [("counterpart_uncovered", 0.24), ("counterpart_whole", 0.8)] {
            let ((lower, upper), cited) = common::measured_cited(
                &services,
                &project,
                &id("w1"),
                &format!("{name};by=structure;horizontal=0"),
            )
            .unwrap()
            .unwrap();
            assert!(
                lower <= area + 1e-9 && area - 1e-9 <= upper,
                "{name} {lower}..{upper}"
            );
            assert_eq!(cited, exact, "{name}, deviation {deviation:?}");
        }
    }
}

/// The region an element shares with others as the whole measured (#625): a
/// lower workplace 10 m long and 2 m wide, a higher one over its last 3 m.
mod shared_regions {
    use serde_json::json;

    use super::*;

    const NET: &str = "by=net;shared_with=structure;horizontal=0";

    fn workplaces() -> Boxes {
        Boxes::default()
            .with("w1", [0.0, 0.0, 10.0, 2.0], 0.0, 0.2)
            .with("s1", [7.0, 0.0, 17.0, 2.0], 5.0, 5.2)
    }

    fn net(boxes: Boxes, local: &str, from: f64) -> Boxes {
        boxes.with(local, [from, 0.0, 17.0, 2.0], 3.0, 3.1)
    }

    fn register(boxes: Boxes) -> impl Fn(&mut axioval_engine::ServiceRegistry) {
        let shared = Arc::new(boxes);
        move |services| {
            services
                .register(PlanAreaServiceHandle::new(shared.clone()))
                .unwrap();
            services
                .register(ProximityServiceHandle::new(shared.clone()))
                .unwrap();
            services
                .register(VerticalExtentServiceHandle::new(shared.clone()))
                .unwrap();
            services
                .register(PlanSpanServiceHandle::new(shared.clone()))
                .unwrap();
        }
    }

    /// The boxes as objects: `w…` walls, `s…` structure, `n…` nets.
    fn objects(boxes: &Boxes) -> Model {
        boxes.0.keys().fold(Model::default(), |model, id| {
            let kind = match &id.local_id[..1] {
                "w" => "wall",
                "s" => "structure",
                "n" => "net",
                _ => "other",
            };
            model.object(&id.local_id, kind)
        })
    }

    fn value(boxes: Boxes, name: &str) -> Result<Option<(f64, f64)>, String> {
        let (project, mut services) = objects(&boxes).services();
        register(boxes)(&mut services);
        common::measured(&services, &project, &id("w1"), name)
    }

    #[track_caller]
    fn holds(found: Result<Option<(f64, f64)>, String>, low: f64, high: f64) {
        let (lower, upper) = found.unwrap().unwrap();
        assert!(
            (lower - low).abs() < 1e-5 && (upper - high).abs() < 1e-5,
            "[{lower}, {upper}] is not [{low}, {high}]"
        );
    }

    #[test]
    fn the_region_two_share_is_the_whole() {
        for (nets, left) in [(vec![], 1.0), (vec![8.5], 0.5), (vec![7.0], 0.0)] {
            let boxes = || {
                nets.iter()
                    .fold(workplaces(), |boxes, from| net(boxes, "n1", *from))
            };
            let of = |name: &str| value(boxes(), &format!("{name};{NET}"));
            holds(of("counterpart_uncovered_share"), left, left);
            holds(of("counterpart_uncovered"), 6.0 * left, 6.0 * left);
            holds(of("counterpart_whole"), 6.0, 6.0);
            let covering = if nets.is_empty() { 0.0 } else { 1.0 };
            holds(of("counterpart_covering"), covering, covering);
        }
        // Without it, the net leaves 7 m of the lower workplace.
        let whole = "counterpart_uncovered_share;by=net;horizontal=0";
        holds(value(net(workplaces(), "n1", 7.0), whole), 0.7, 0.7);
    }

    #[test]
    fn where_nothing_is_shared_nothing_is_a_share_of_it() {
        let apart = || {
            Boxes::default()
                .with("w1", [0.0, 0.0, 10.0, 2.0], 0.0, 0.2)
                .with("s1", [20.0, 0.0, 27.0, 2.0], 5.0, 5.2)
        };
        let of = |name: &str| value(apart(), &format!("{name};{NET}"));
        assert_eq!(of("counterpart_uncovered_share"), Ok(None));
        holds(of("counterpart_uncovered"), 0.0, 0.0);
        holds(of("counterpart_whole"), 0.0, 0.0);
        // Beside each other within a tessellation's deviation: open.
        let close = Boxes::default()
            .with("w1", [0.0, 0.0, 10.0, 2.0], 0.0, 0.2)
            .with("s1", [10.0, 0.0, 27.0, 2.0], 5.0, 5.2)
            .tessellated("s1", 0.05);
        let open = value(close, &format!("counterpart_uncovered_share;{NET}"));
        assert!(open.unwrap_err().contains("whether it shares a region"));
    }

    #[test]
    fn a_tessellated_net_widens_the_share() {
        let boxes = net(workplaces(), "n1", 8.5).tessellated("n1", 0.3);
        let (lower, upper) = value(boxes, &format!("counterpart_uncovered_share;{NET}"))
            .unwrap()
            .unwrap();
        assert!(
            lower < 0.46 && 0.54 < upper && 0.4 < lower && upper < 0.6,
            "[{lower}, {upper}]"
        );
    }

    #[test]
    fn a_region_is_declared_in_plan_and_with_its_others() {
        for wrong in [
            "by=net;meeting=face",
            "by=net;between=true",
            "by=net;shared_with=structure;measure=height",
            "by=net;shared_with=structure;measure=elevation",
            "by=net;shared_with=structure;frame=beam",
            "by=net;shared_with=structure;horizontal=-1",
        ] {
            let found = value(
                net(workplaces(), "n1", 7.0),
                &format!("counterpart_uncovered_share;{wrong}"),
            );
            assert!(found.is_err(), "{wrong}: {found:?}");
        }
    }

    /// `held`, `broken` or `open`: at most a hundredth of what `w1` shares
    /// with structure is left by nets. An object of neither kind whose
    /// properties are `unreadable` may be either, as `maybe` says.
    fn verdict(boxes: Boxes, maybe: &str, unread: &[&str], bodiless: Option<&str>) -> &'static str {
        let either = |known: &str, role: &str| {
            if maybe != role {
                return kind(known);
            }
            Selector::AnyOf {
                operands: vec![
                    kind(known),
                    Selector::AllOf {
                        operands: vec![
                            kind("other"),
                            Selector::Property {
                                property_set: Some("Pset".into()),
                                property: "Role".into(),
                                operator: ComparisonOperator::Exists,
                                value: None,
                                case_sensitive: true,
                                trim: false,
                                quantifier: None,
                                precision: None,
                            },
                        ],
                    },
                ],
            }
        };
        let mut model = unread
            .iter()
            .fold(objects(&boxes), |model, local| model.unreadable(local));
        if let Some(kind) = bodiless {
            model = model.object("bodiless", kind);
        }
        let requirement = json!({"kind": "compare", "operator": "lessThanOrEquals",
            "left": {"kind": "property", "propertySet": "axioval:measured",
                     "property": "counterpart_uncovered_share;by=@nets;shared_with=@above;\
                                  horizontal=0"},
            "right": {"kind": "literal", "value": {"type": "number", "value": 0.01}}});
        let declared = rule(
            "axioval:capability.expression",
            kind("wall"),
            vec![
                ("requirement", common::expression(requirement)),
                ("nets", selector(either("net", "net"))),
                ("above", selector(either("structure", "above"))),
            ],
        );
        let evaluation = model.evaluate_measured(
            &axioval_rules::ExpressionRequirement,
            &declared,
            register(boxes),
        );
        if !unevaluated(&evaluation).is_empty() {
            "open"
        } else if evaluation.findings().is_empty() {
            "held"
        } else {
            "broken"
        }
    }

    #[test]
    fn undecided_objects_widen_the_share() {
        // `x1` may be a net under all of the region.
        let maybe_net = |boxes| net(boxes, "x1", 7.0);
        let ask = |boxes, maybe| verdict(boxes, maybe, &["x1"], None);
        assert_eq!(ask(maybe_net(workplaces()), "net"), "open");
        assert_eq!(ask(maybe_net(workplaces()), ""), "broken");
        assert_eq!(ask(maybe_net(net(workplaces(), "n1", 7.0)), "net"), "held");
        // Under the last metre alone it cannot save the rest.
        assert_eq!(ask(net(workplaces(), "x1", 9.0), "net"), "broken");
        // `x1` may be a workplace above the metres from 4 to 7.
        let maybe_above = |boxes: Boxes| boxes.with("x1", [4.0, 0.0, 7.0, 2.0], 5.0, 5.2);
        assert_eq!(
            ask(maybe_above(net(workplaces(), "n1", 7.0)), "above"),
            "open"
        );
        assert_eq!(ask(maybe_above(net(workplaces(), "n1", 7.0)), ""), "held");
        assert_eq!(
            ask(maybe_above(net(workplaces(), "n1", 4.0)), "above"),
            "held"
        );
        assert_eq!(ask(maybe_above(workplaces()), "above"), "broken");
    }

    #[test]
    fn objects_without_a_body_leave_the_share_open() {
        let ask = |boxes, kind| verdict(boxes, "", &[], Some(kind));
        // A net somewhere only matters where one is missing.
        assert_eq!(ask(workplaces(), "net"), "open");
        assert_eq!(ask(net(workplaces(), "n1", 7.0), "net"), "held");
        // A workplace somewhere may stand over anything.
        assert_eq!(ask(net(workplaces(), "n1", 7.0), "structure"), "open");
    }
}

/// Generated walls and counterparts, held to the replaced implementation's
/// whole contract: random plan boxes along either axis, heights, chord
/// deviations, counterparts without geometry or of undecided selection,
/// tolerances (some switched off), bands, axis tolerances, elevations and
/// frames.
mod generated {
    use proptest::collection::vec;
    use proptest::prelude::*;

    use super::*;

    /// A box: its kind (0 wall, 1 structure, 2 beam), its start along x and
    /// y in decimetres, its length (decimetres, along x or y), its top in
    /// decimetres, and its chord deviation in centimetres (0 exact).
    type Placed = (u32, (u32, u32), (u32, bool), u32, u32);

    fn placed() -> impl Strategy<Value = Placed> {
        (
            0u32..3,
            (0u32..30, 0u32..30),
            (2u32..40, any::<bool>()),
            10u32..35,
            prop_oneof![4 => Just(0u32), 1 => 1u32..6],
        )
    }

    fn boxes(placed: &[Placed]) -> Boxes {
        placed.iter().enumerate().fold(
            Boxes::default(),
            |boxes, (index, (kind, (x, y), (length, along_x), top, deviation))| {
                let local = match kind {
                    0 => format!("w{index}"),
                    1 => format!("s{index}"),
                    _ => format!("b{index}"),
                };
                let (x, y) = (f64::from(*x) / 10.0, f64::from(*y) / 10.0);
                let length = f64::from(*length) / 10.0;
                let plan = if *along_x {
                    [x, y, x + length, y + 0.2]
                } else {
                    [x, y, x + 0.2, y + length]
                };
                let bottom = if *kind == 2 { 2.5 } else { 0.0 };
                let mut boxes = boxes.with(&local, plan, bottom, f64::from(*top) / 10.0 + bottom);
                if *deviation > 0 {
                    boxes = boxes.tessellated(&local, f64::from(*deviation) / 100.0);
                }
                boxes
            },
        )
    }

    /// A tolerance in centimetres, negative switching its check off.
    fn tolerance() -> impl Strategy<Value = i32> {
        prop_oneof![4 => 0i32..8, 1 => Just(-1i32)]
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(96))]

        #[test]
        fn generated_walls_hold_parity(
            placed in vec(placed(), 1..8),
            blind in any::<bool>(),
            undecided in any::<bool>(),
            tolerances in (any::<bool>(), tolerance(), tolerance()),
            bands in (any::<bool>(), any::<bool>(), any::<bool>(), 1u32..30),
            axis in any::<bool>(),
            elevation in any::<bool>(),
            infill in (any::<bool>(), proptest::option::of(2u32..9)),
        ) {
            let boxes_of = || {
                let mut boxes = boxes(&placed);
                if undecided {
                    boxes = boxes.with("u0", [0.0, 0.0, 3.0, 0.2], 0.0, 3.0);
                }
                boxes
            };
            let mut model = model(&boxes(&placed));
            if blind {
                model = model.object("s99", "structure");
            }
            if undecided {
                model = model.object("u0", "other").unreadable("u0");
            }
            let (one, horizontal, vertical) = tolerances;
            let centimetres = |value: i32| metres(f64::from(value) / 100.0);
            let mut parameters = vec![(
                "counterparts",
                selector(if undecided {
                    structure_or_load_bearing()
                } else {
                    kind("structure")
                }),
            )];
            if one {
                parameters.push(("tolerance", centimetres(horizontal)));
            } else {
                parameters.push(("horizontal_tolerance", centimetres(horizontal)));
                parameters.push(("vertical_tolerance", centimetres(vertical)));
            }
            let (info, warning, error, step) = bands;
            let step = f64::from(step) / 100.0;
            for (stated, name, threshold) in [
                (info, "info_above", step / 4.0),
                (warning, "warning_above", step),
                (error, "error_above", (step * 3.0).min(0.95)),
            ] {
                if stated {
                    parameters.push((name, number(threshold)));
                }
            }
            if axis {
                parameters.push(("axis_tolerance", degrees(5.0)));
            }
            if elevation {
                parameters.push(("measure", string("elevation")));
                let (framed, above) = infill;
                if framed {
                    parameters.push(("infill_counterparts", selector(kind("beam"))));
                    if let Some(above) = above {
                        parameters.push(("infill_above", number(f64::from(above) / 10.0)));
                    }
                }
            }
            run_with(model, boxes_of(), &rule(ID, kind("wall"), parameters));
        }
    }
}

/// D27: an element that is its own kind's counterpart. Two walls standing
/// on each other's footprint, both selected and both counterparts: the
/// capability's one broad phase over every subject reported the pair once,
/// from the wall of lesser identity, so the other never counted it as a
/// counterpart; the measured cover finds every counterpart near each wall.
#[test]
fn a_subject_counts_every_near_counterpart_of_its_own_kind() {
    let boxes = || {
        Boxes::default()
            .with("w1", [0.0, 0.0, 4.0, 0.2], 0.0, 3.0)
            .with("w2", [0.0, 0.0, 4.0, 0.2], 0.0, 3.0)
    };
    let declared = rule(
        ID,
        kind("wall"),
        vec![
            ("counterparts", selector(kind("wall"))),
            ("tolerance", metres(0.0)),
            ("info_above", number(0.01)),
        ],
    );
    let register = |shared: Arc<Boxes>| {
        move |services: &mut axioval_engine::ServiceRegistry| {
            services
                .register(PlanAreaServiceHandle::new(shared.clone()))
                .unwrap();
            services
                .register(ProximityServiceHandle::new(shared.clone()))
                .unwrap();
            services
                .register(VerticalExtentServiceHandle::new(shared.clone()))
                .unwrap();
            services
                .register(PlanSpanServiceHandle::new(shared.clone()))
                .unwrap();
        }
    };
    let template = model(&boxes()).evaluate_measured(
        &CounterpartCoverage,
        &declared,
        register(Arc::new(boxes())),
    );
    let replaced =
        model(&boxes()).evaluate_with(&Reference, &declared, register(Arc::new(boxes())));
    // Each wall covers the other whole.
    assert!(template.findings().is_empty(), "{:#?}", template.findings());
    assert!(template.not_evaluated_outcomes().is_empty());
    // The replaced implementation left w2 uncovered in plan and height.
    assert_eq!(
        graded(&replaced)
            .iter()
            .map(|(wall, severity, _)| (wall.as_str(), severity.clone()))
            .collect::<Vec<_>>(),
        [("w2", Severity::Info), ("w2", Severity::Info)]
    );
}

/// The rule forked from the template, an `expression` rule requiring each
/// check that applies to the rule (its share at most the lowest threshold)
/// and carrying the counterparts, growths and frame, reaches the template's
/// verdicts on every fixture: the objects found and those left open. Its
/// findings take the rule's severity, one per object (D1).
#[test]
fn the_forked_rule_reaches_the_templates_verdicts() {
    use axioval_rules::ExpressionRequirement;
    use axioval_rules::templates::{Fork, fork};
    let verdicts = |evaluation: &CapabilityEvaluation| {
        let mut found: Vec<ObjectId> = evaluation
            .findings()
            .iter()
            .filter_map(|finding| match &finding.scope {
                axioval_ir::Scope::Object(object) => Some(object.clone()),
                _ => None,
            })
            .collect();
        found.sort();
        found.dedup();
        let mut open: Vec<ObjectId> = evaluation
            .not_evaluated_outcomes()
            .iter()
            .filter_map(|outcome| outcome.object_id().cloned())
            .filter(|object| !found.contains(object))
            .collect();
        open.sort();
        open.dedup();
        (found, open)
    };
    let cases: Vec<(&dyn Fn() -> Boxes, CompiledRule)> = vec![
        (
            &three_walls,
            coverage_rule(vec![("tolerance", metres(0.02))]),
        ),
        (
            &three_walls,
            coverage_rule(vec![
                ("horizontal_tolerance", metres(-1.0)),
                ("vertical_tolerance", metres(0.0)),
            ]),
        ),
        (&crossed, coverage_rule(vec![("tolerance", metres(0.0))])),
        (
            &crossed,
            coverage_rule(vec![
                ("tolerance", metres(0.0)),
                ("axis_tolerance", degrees(5.0)),
            ]),
        ),
        (&two_heights, elevation_rule(vec![])),
        (
            &bay,
            elevation_rule(vec![("infill_counterparts", selector(kind("beam")))]),
        ),
    ];
    for (boxes, bound) in cases {
        let forked = fork(&CounterpartCoverage, &bound).unwrap();
        let mut expression_rule = bound.clone();
        expression_rule.capability = Fork::CAPABILITY.into();
        expression_rule.parameters = forked.parameters();
        let register = |services: &mut axioval_engine::ServiceRegistry| {
            let shared = Arc::new(boxes());
            services
                .register(PlanAreaServiceHandle::new(shared.clone()))
                .unwrap();
            services
                .register(ProximityServiceHandle::new(shared.clone()))
                .unwrap();
            services
                .register(VerticalExtentServiceHandle::new(shared.clone()))
                .unwrap();
            services
                .register(PlanSpanServiceHandle::new(shared))
                .unwrap();
        };
        let template = model(&boxes()).evaluate_measured(&CounterpartCoverage, &bound, register);
        let forked =
            model(&boxes()).evaluate_measured(&ExpressionRequirement, &expression_rule, register);
        assert_eq!(
            verdicts(&template),
            verdicts(&forked),
            "{:?}",
            bound.parameters
        );
    }
}
