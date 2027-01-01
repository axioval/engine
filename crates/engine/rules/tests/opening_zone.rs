//! `opening-zone`: openings lie within their host and inside the zone the
//! host allows, clear of its ends, edges or flanges and of each other.
#![allow(missing_docs)]

mod common;

use std::collections::BTreeMap;
use std::sync::Arc;

use axioval_engine::{
    CapabilityEvaluation, GeometryFidelity, ObjectBounds, ProjectedDistanceEvidence,
    ProximityError, ProximityEvidence, ProximityRequest, ProximityService, ProximityServiceHandle,
};
use axioval_ir::contract::{ParameterValue, Selector, TableRow};
use axioval_ir::{
    BODY_SET, Evidence, NotEvaluatedReason, ObjectId, PropertyValue, QuantityDimension,
};
use axioval_rules::OpeningZone;
use common::{
    Model, assert_deviation, deviation_of, findings, id, kind, number, rule, selector, source,
    string, strings, unevaluated,
};

const ID: &str = "axioval:capability.opening-zone";

/// `opening-zone` as it runs, held to the implementation it replaced on
/// every evaluation.
static HELD: common::Held = common::Held(&OpeningZone, &axioval_rules::reference::OpeningZone);

type Vector = [f64; 3];

fn length(metres: f64) -> PropertyValue {
    PropertyValue::Quantity {
        value: metres,
        dimension: QuantityDimension::Length,
    }
}

/// A straight extrusion of `family` placed at `origin` with axes `x`, `y`,
/// `z`, extruded along `z` by `depth`.
#[allow(clippy::too_many_arguments)]
fn extrusion(
    mut model: Model,
    local: &str,
    object_kind: &str,
    origin: Vector,
    axes: [Vector; 3],
    depth: f64,
    family: &str,
    dimensions: &[(&str, f64)],
) -> Model {
    model = model
        .object(local, object_kind)
        .value(local, BODY_SET, "Count", PropertyValue::Integer(1))
        .text(local, BODY_SET, "Kind", "extrusion")
        .text(local, BODY_SET, "Profile.Type", family)
        .value(local, BODY_SET, "Extrusion.Depth", length(depth));
    for (component, axis) in ["X", "Y", "Z"].iter().enumerate().map(|(i, a)| (i, *a)) {
        model = model
            .value(
                local,
                BODY_SET,
                &format!("Placement.Origin{axis}"),
                length(origin[component]),
            )
            .value(
                local,
                BODY_SET,
                &format!("Extrusion.Direction{axis}"),
                PropertyValue::Decimal(axes[2][component]),
            );
        for (name, vector) in ["XAxis", "YAxis", "ZAxis"].iter().zip(axes) {
            model = model.value(
                local,
                BODY_SET,
                &format!("Placement.{name}{axis}"),
                PropertyValue::Decimal(vector[component]),
            );
        }
    }
    for (parameter, value) in dimensions {
        model = model.value(
            local,
            BODY_SET,
            &format!("Profile.{parameter}"),
            length(*value),
        );
    }
    model
}

/// A 300 x 300 I-beam `b` running 6 m along world x, its profile's Y up;
/// its web lies between z = -0.13 and 0.13.
fn beam() -> Model {
    extrusion(
        Model::default(),
        "b",
        "beam",
        [0.0; 3],
        [[0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]],
        6.0,
        "i-shape",
        &[
            ("OverallWidth", 0.3),
            ("OverallDepth", 0.3),
            ("WebThickness", 0.01),
            ("FlangeThickness", 0.02),
        ],
    )
}

/// A hole through the web at `(x, z)`: `family` extruded along world y.
fn hole(
    model: Model,
    local: &str,
    x: f64,
    z: f64,
    family: &str,
    dimensions: &[(&str, f64)],
) -> Model {
    extrusion(
        model,
        local,
        "opening",
        [x, -0.2, z],
        [[1.0, 0.0, 0.0], [0.0, 0.0, -1.0], [0.0, 1.0, 0.0]],
        0.4,
        family,
        dimensions,
    )
    .edge("voids", "b", local)
}

fn check(model: Model, extra: Vec<(&'static str, ParameterValue)>) -> CapabilityEvaluation {
    let mut parameters = vec![
        ("host_path", strings(&["voids:backward"])),
        ("host_selector", selector(kind("beam"))),
        ("length_axis", string("extrusion")),
        ("height_axis", string("profile-y")),
    ];
    parameters.extend(extra);
    model.evaluate(&HELD, &rule(ID, kind("opening"), parameters))
}

fn metres(value: f64) -> ParameterValue {
    ParameterValue::Quantity {
        value,
        unit: "m".into(),
    }
}

fn sorted(evaluation: &CapabilityEvaluation) -> Vec<(String, String)> {
    let mut found = findings(evaluation);
    found.sort();
    found
}

#[test]
fn a_hole_inside_the_web_zone_passes_and_holes_outside_it_are_found() {
    let circle = |model, local, x, z| hole(model, local, x, z, "circle", &[("Radius", 0.05)]);
    let model = circle(beam(), "inside", 3.0, 0.0);
    let model = circle(model, "near-end", 0.2, 0.0);
    let model = circle(model, "in-flange", 4.5, 0.1);
    let model = circle(model, "outside", 6.0, 0.0);
    let evaluation = check(
        model,
        vec![
            ("end_distance", metres(0.3)),
            ("zone", string("web")),
            ("edge_distance", metres(0.01)),
        ],
    );
    assert_eq!(
        sorted(&evaluation),
        [
            (
                "in-flange".into(),
                "opening reaches 0.02 m into the flanges of its host b; 0.01 m clear \
                 required"
                    .into()
            ),
            (
                "near-end".into(),
                "opening is 0.15 m from an end of its host b; 0.3 m required".into()
            ),
            (
                "outside".into(),
                "opening lies partly outside its host b: along its length it spans \
                 5.95 m to 6.05 m, the host 0 m to 6 m"
                    .into()
            ),
        ]
    );
    assert!(
        unevaluated(&evaluation).is_empty(),
        "{:?}",
        unevaluated(&evaluation)
    );
    // Every finding names the host.
    assert!(
        evaluation
            .findings()
            .iter()
            .all(|finding| finding.related.iter().any(|id| id.local_id == "b"))
    );
}

#[test]
fn openings_too_close_to_each_other_are_found_when_both_are_exact() {
    let rectangle = |model, local, x| {
        hole(
            model,
            local,
            x,
            0.0,
            "rectangle",
            &[("XDim", 0.2), ("YDim", 0.1)],
        )
    };
    let model = rectangle(beam(), "r1", 2.0);
    let model = rectangle(model, "r2", 2.25);
    let model = rectangle(model, "r3", 4.0);
    let evaluation = check(model, vec![("opening_spacing", metres(0.1))]);
    assert_eq!(
        sorted(&evaluation),
        [
            (
                "r1".into(),
                "opening is 0.05 m clear of another opening in its host b; 0.1 m \
                 required"
                    .into()
            ),
            (
                "r2".into(),
                "opening is 0.05 m clear of another opening in its host b; 0.1 m \
                 required"
                    .into()
            ),
        ]
    );
    // Two circles as close are only bounded from below: not evaluated.
    let circle = |model, local, x| hole(model, local, x, 0.0, "circle", &[("Radius", 0.1)]);
    let model = circle(beam(), "c1", 2.0);
    let model = circle(model, "c2", 2.25);
    let evaluation = check(model, vec![("opening_spacing", metres(0.1))]);
    assert!(findings(&evaluation).is_empty());
    assert_eq!(
        unevaluated(&evaluation),
        [
            ("c1".into(), NotEvaluatedReason::IncompleteEvidence),
            ("c2".into(), NotEvaluatedReason::IncompleteEvidence),
        ]
    );
}

#[test]
fn a_wall_opening_is_placed_in_the_walls_plan_outline_and_height() {
    // A 5 m x 0.2 m wall extruded 3 m up; a 1 m x 1.2 m window opening
    // through it at x = 4.8, reaching past the wall's end.
    let model = extrusion(
        Model::default(),
        "w",
        "wall",
        [0.0; 3],
        [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        3.0,
        "rectangle",
        &[("XDim", 5.0), ("YDim", 0.2), ("PositionX", 2.5)],
    );
    let model = extrusion(
        model,
        "o",
        "opening",
        [4.8, 0.1, 2.2],
        [[1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, -1.0, 0.0]],
        0.2,
        "rectangle",
        &[("XDim", 1.0), ("YDim", 1.2)],
    )
    .edge("voids", "w", "o");
    let evaluation = model.evaluate(
        &HELD,
        &rule(
            ID,
            kind("opening"),
            vec![
                ("host_path", strings(&["voids:backward"])),
                ("length_axis", string("profile-x")),
                ("height_axis", string("extrusion")),
                ("edge_distance", metres(0.5)),
            ],
        ),
    );
    assert_eq!(
        sorted(&evaluation),
        [
            (
                "o".into(),
                "opening is 0.2 m from an edge of its host w; 0.5 m clear required".into()
            ),
            (
                "o".into(),
                "opening lies partly outside its host w: along its length it spans \
                 1.8 m to 2.8 m, the host -2.5 m to 2.5 m"
                    .into()
            ),
        ]
    );
}

#[test]
fn hosts_and_openings_it_cannot_bound_are_not_evaluated() {
    // An arbitrary profile whose outline the body set does not state (a
    // curved one) bounds nothing.
    let model = extrusion(
        Model::default(),
        "b",
        "beam",
        [0.0; 3],
        [[0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]],
        6.0,
        "arbitrary-closed",
        &[],
    );
    let model = hole(model, "o", 3.0, 0.0, "circle", &[("Radius", 0.05)]);
    let evaluation = check(model, vec![]);
    assert_eq!(
        unevaluated(&evaluation),
        [("o".into(), NotEvaluatedReason::IncompleteEvidence)]
    );
    // An opening voiding no checked host (a slab, not a beam) is not checked.
    let model = beam()
        .object("free", "opening")
        .object("slab", "slab")
        .edge("voids", "slab", "free");
    let evaluation = check(model, vec![]);
    assert!(findings(&evaluation).is_empty());
    assert!(
        unevaluated(&evaluation).is_empty(),
        "{:?}",
        evaluation.not_evaluated_outcomes()
    );
}

#[test]
fn a_web_zone_needs_the_height_across_the_profile() {
    let evaluation = check(
        beam(),
        vec![
            ("height_axis", string("profile-x")),
            ("zone", string("web")),
        ],
    );
    assert_eq!(
        unevaluated(&evaluation),
        [("-".into(), NotEvaluatedReason::InvalidDeclaration)]
    );
}

/// A column under the beam `b` at `x`: `family` extruded up from 3 m below
/// to the beam's underside, its section's X axis along `x_axis`.
fn column(
    model: Model,
    local: &str,
    x: f64,
    x_axis: Vector,
    family: &str,
    dimensions: &[(&str, f64)],
) -> Model {
    let y_axis = [-x_axis[1], x_axis[0], 0.0];
    extrusion(
        model,
        local,
        "column",
        [x, 0.0, -3.0],
        [x_axis, y_axis, [0.0, 0.0, 1.0]],
        2.85,
        family,
        dimensions,
    )
}

fn square(model: Model, local: &str, x: f64) -> Model {
    column(
        model,
        local,
        x,
        [1.0, 0.0, 0.0],
        "rectangle",
        &[("XDim", 0.3), ("YDim", 0.3)],
    )
}

fn heb(model: Model, local: &str, x: f64, x_axis: Vector) -> Model {
    column(
        model,
        local,
        x,
        x_axis,
        "i-shape",
        &[
            ("OverallWidth", 0.3),
            ("OverallDepth", 0.3),
            ("WebThickness", 0.01),
            ("FlangeThickness", 0.02),
        ],
    )
}

fn circle(model: Model, local: &str, x: f64) -> Model {
    hole(model, local, x, 0.0, "circle", &[("Radius", 0.05)])
}

fn supported(model: Model, extra: Vec<(&'static str, ParameterValue)>) -> CapabilityEvaluation {
    let mut parameters = vec![
        ("support_path", strings(&["connects:either"])),
        ("support_selector", selector(kind("column"))),
        ("support_distance", metres(0.5)),
    ];
    parameters.extend(extra);
    check(model, parameters)
}

#[test]
fn a_hole_inside_a_support_zone_is_found_and_one_outside_passes() {
    // A square column under the start (x 0.35 to 0.65) and an HEB column,
    // its flanges' width along the beam (x 5.35 to 5.65), under the end.
    let model = square(beam(), "c1", 0.5)
        .edge("connects", "b", "c1")
        .edge("connects", "c2", "b");
    let model = heb(model, "c2", 5.5, [1.0, 0.0, 0.0]);
    let model = circle(model, "near-start", 0.9);
    let model = circle(model, "mid-span", 3.0);
    let model = circle(model, "near-end", 4.9);
    let evaluation = supported(model, vec![]);
    assert_eq!(
        sorted(&evaluation),
        [
            (
                "near-end".into(),
                "opening is 0.4 m from support c2 along its host b; 0.5 m required".into()
            ),
            (
                "near-start".into(),
                "opening is 0.2 m from support c1 along its host b; 0.5 m required".into()
            ),
        ]
    );
    assert!(
        unevaluated(&evaluation).is_empty(),
        "{:?}",
        evaluation.not_evaluated_outcomes()
    );
    // The finding relates the support and the host.
    let related: Vec<&str> = evaluation
        .findings()
        .iter()
        .find(|finding| finding.message.contains("c1"))
        .unwrap()
        .related
        .iter()
        .map(|id| id.local_id.as_str())
        .collect();
    assert_eq!(related, ["b", "c1"]);
}

#[test]
fn a_column_unconnected_or_unselected_is_no_support() {
    // c1 is not connected to the beam; the connected slab is not a column.
    let model = square(beam(), "c1", 0.5)
        .object("slab", "slab")
        .edge("connects", "b", "slab");
    let model = circle(model, "near-start", 0.9);
    let evaluation = supported(model, vec![]);
    assert!(findings(&evaluation).is_empty());
    assert!(unevaluated(&evaluation).is_empty());
}

#[test]
fn a_support_known_only_by_its_box_finds_near_holes_and_leaves_straddling_ones() {
    // An HEB column turned 45°: along the beam it reaches at least its
    // centre (x 3) and at most 0.212 m either side.
    let diagonal = std::f64::consts::FRAC_1_SQRT_2;
    let model = heb(beam(), "c", 3.0, [diagonal, diagonal, 0.0]).edge("connects", "b", "c");
    let model = circle(model, "near", 3.35);
    let model = circle(model, "between", 3.7);
    let model = circle(model, "far", 4.0);
    let evaluation = supported(model, vec![]);
    assert_eq!(
        sorted(&evaluation),
        [(
            "near".into(),
            "opening is at most 0.3 m from support c along its host b; 0.5 m required".into()
        )]
    );
    assert_eq!(
        unevaluated(&evaluation),
        [("between".into(), NotEvaluatedReason::IncompleteEvidence)]
    );
}

#[test]
fn a_support_whose_body_cannot_be_read_leaves_the_holes_not_evaluated() {
    let model = beam()
        .object("c", "column")
        .value("c", BODY_SET, "Count", PropertyValue::Integer(1))
        .text("c", BODY_SET, "Kind", "brep")
        .edge("connects", "b", "c");
    let model = circle(model, "o", 3.0);
    let evaluation = supported(model, vec![]);
    assert!(findings(&evaluation).is_empty());
    let outcomes = evaluation.not_evaluated_outcomes();
    assert_eq!(outcomes.len(), 1);
    assert!(
        outcomes[0]
            .message()
            .contains("(the support's body is a `brep`"),
        "{}",
        outcomes[0].message()
    );
}

#[test]
fn a_hole_overlapping_a_connecting_beams_footprint_is_found() {
    // A secondary beam of a 0.1 x 0.2 m rectangle frames into the web at
    // x 2 (x 1.95 to 2.05, z -0.1 to 0.1), extruded along y.
    let model = extrusion(
        beam(),
        "s",
        "beam",
        [2.0, 0.005, 0.0],
        [[1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 1.0, 0.0]],
        3.0,
        "rectangle",
        &[("XDim", 0.1), ("YDim", 0.2)],
    )
    .edge("connects", "s", "b");
    let rectangle = |model, local, x| {
        hole(
            model,
            local,
            x,
            0.0,
            "rectangle",
            &[("XDim", 0.1), ("YDim", 0.1)],
        )
    };
    let model = rectangle(model, "overlapping", 2.02);
    let model = rectangle(model, "beside", 2.5);
    // The column under the start is connected too; its footprint lies
    // below the web.
    let model = square(model, "c1", 0.5).edge("connects", "b", "c1");
    let model = rectangle(model, "above-column", 0.5);
    let evaluation = check(
        model,
        vec![
            ("support_path", strings(&["connects:either"])),
            (
                "support_selector",
                selector(Selector::AnyOf {
                    operands: vec![kind("column"), kind("beam")],
                }),
            ),
            ("support_clearance", metres(0.0)),
        ],
    );
    assert_eq!(
        sorted(&evaluation),
        [(
            "overlapping".into(),
            "opening overlaps connecting member s by 0.08 m in the face of its host b".into()
        )]
    );
    assert!(
        unevaluated(&evaluation).is_empty(),
        "{:?}",
        evaluation.not_evaluated_outcomes()
    );
}

#[test]
fn supports_need_a_way_to_be_found_and_a_requirement() {
    for parameters in [
        vec![("support_distance", metres(0.5))],
        vec![("support_path", strings(&["connects:either"]))],
        vec![("support_selector", selector(kind("column")))],
    ] {
        assert_eq!(
            unevaluated(&check(beam(), parameters)),
            [("-".into(), NotEvaluatedReason::InvalidDeclaration)]
        );
    }
}

/// A beam `b` like [`beam`] but `depth` deep, on a square column `c1`
/// (x 0.35 to 0.65) with holes 0.28 m (`close`) and 0.32 m (`farther`)
/// clear of it along the beam.
fn deep_beam(depth: f64) -> Model {
    let model = extrusion(
        Model::default(),
        "b",
        "beam",
        [0.0; 3],
        [[0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]],
        6.0,
        "i-shape",
        &[
            ("OverallWidth", 0.3),
            ("OverallDepth", depth),
            ("WebThickness", 0.01),
            ("FlangeThickness", 0.02),
        ],
    );
    let model = square(model, "c1", 0.5).edge("connects", "b", "c1");
    let model = circle(model, "close", 0.98);
    circle(model, "farther", 1.02)
}

fn ratio(value: f64, reference: &str) -> Vec<(&'static str, ParameterValue)> {
    vec![
        ("support_distance_ratio", number(value)),
        ("support_distance_reference", string(reference)),
    ]
}

#[test]
fn a_support_distance_scales_with_each_beams_depth_above_a_minimum() {
    // 0.5 × 0.6 m = 0.3 m exceeds the 0.25 m minimum.
    let evaluation = supported(
        deep_beam(0.6),
        [
            vec![("support_distance", metres(0.25))],
            ratio(0.5, "depth"),
        ]
        .concat(),
    );
    assert_eq!(
        sorted(&evaluation),
        [(
            "close".into(),
            "opening is 0.28 m from support c1 along its host b; 0.3 m (the larger of 0.25 m \
             and 0.5 × the host's depth 0.6 m) required"
                .into()
        )]
    );
    assert!(
        unevaluated(&evaluation).is_empty(),
        "{:?}",
        evaluation.not_evaluated_outcomes()
    );
    // 0.5 × 0.4 m = 0.2 m falls below it, so 0.25 m applies.
    let evaluation = supported(
        deep_beam(0.4),
        [
            vec![("support_distance", metres(0.25))],
            ratio(0.5, "depth"),
        ]
        .concat(),
    );
    assert!(
        findings(&evaluation).is_empty(),
        "{:?}",
        findings(&evaluation)
    );
    assert!(unevaluated(&evaluation).is_empty());
}

#[test]
fn a_support_distance_may_be_a_fraction_of_the_span_alone() {
    // A tenth of the 6 m span: both holes are too close.
    let mut parameters = ratio(0.1, "span");
    parameters.extend([
        ("support_path", strings(&["connects:either"])),
        ("support_selector", selector(kind("column"))),
    ]);
    let evaluation = check(deep_beam(0.3), parameters);
    assert_eq!(
        sorted(&evaluation),
        [
            (
                "close".into(),
                "opening is 0.28 m from support c1 along its host b; 0.6 m (0.1 × the host's \
                 span 6 m) required"
                    .into()
            ),
            (
                "farther".into(),
                "opening is 0.32 m from support c1 along its host b; 0.6 m (0.1 × the host's \
                 span 6 m) required"
                    .into()
            ),
        ]
    );
}

#[test]
fn a_support_distance_ratio_declaration_is_checked() {
    for parameters in [
        vec![("support_distance_ratio", number(0.5))],
        vec![("support_distance_reference", string("depth"))],
        ratio(0.5, "width"),
        ratio(-0.5, "depth"),
    ] {
        assert_eq!(
            unevaluated(&supported(deep_beam(0.6), parameters)),
            [("-".into(), NotEvaluatedReason::InvalidDeclaration)]
        );
    }
    // Without a way to find the supports the ratio is refused too.
    assert_eq!(
        unevaluated(&check(deep_beam(0.6), ratio(0.5, "depth"))),
        [("-".into(), NotEvaluatedReason::InvalidDeclaration)]
    );
}

/// Answers the distance between the beam and each column from a table;
/// a column not in it is far away. One named `let-in` stands in the beam's
/// material, that far from its surface.
struct Touching(BTreeMap<String, (f64, f64)>);

impl ProximityService for Touching {
    fn bounds(&self, _: &ObjectId) -> Result<ObjectBounds, ProximityError> {
        Err(ProximityError::Unavailable)
    }

    fn measure_proximity(&self, _: &ProximityRequest) -> Result<ProximityEvidence, ProximityError> {
        panic!("contact is measured through measure_distance")
    }

    fn measure_distance(
        &self,
        request: &ProximityRequest,
    ) -> Result<ProjectedDistanceEvidence, ProximityError> {
        let counterpart = &request.counterpart().local_id;
        let (lower, upper) = self.0.get(counterpart).copied().unwrap_or((5.0, 5.0));
        let fidelity = if lower < upper {
            GeometryFidelity::tessellated(upper - lower)?
        } else {
            GeometryFidelity::Exact
        };
        ProjectedDistanceEvidence::try_new(
            request.clone(),
            lower,
            upper,
            fidelity,
            Evidence {
                source: source(),
                locator: format!("contact:{counterpart}"),
                exact: fidelity.is_exact(),
                witness: None,
                place: None,
            },
        )
        .and_then(|measured| {
            if counterpart == "let-in" {
                measured.with_enclosure(axioval_engine::Enclosure::Inside(
                    axioval_engine::BodyContainment::CounterpartInsideSubject,
                ))
            } else {
                common::beside(measured)
            }
        })
    }
}

/// #542: a column let into the beam, 0.05 m of the beam around it, is as much
/// a support as one touching it.
#[test]
fn a_support_let_into_its_host_touches_it() {
    let model = circle(square(beam(), "let-in", 0.5), "near-start", 0.9);
    let touching = Touching(BTreeMap::from([("let-in".to_owned(), (0.05, 0.05))]));
    let rule = rule(
        ID,
        kind("opening"),
        vec![
            ("host_path", strings(&["voids:backward"])),
            ("host_selector", selector(kind("beam"))),
            ("length_axis", string("extrusion")),
            ("height_axis", string("profile-y")),
            ("support_selector", selector(kind("column"))),
            ("support_gap", metres(0.001)),
            ("support_distance", metres(0.5)),
        ],
    );
    let evaluation = model.evaluate_with(&HELD, &rule, |services| {
        services
            .register(ProximityServiceHandle::new(Arc::new(touching)))
            .unwrap();
    });
    assert_eq!(
        sorted(&evaluation),
        [(
            "near-start".into(),
            "opening is 0.2 m from support let-in along its host b; 0.5 m required".into()
        )]
    );
}

#[test]
fn supports_are_found_by_contact_and_an_undecided_contact_is_not_ignored() {
    // c1 touches the beam; c3 is close along it but apart (another frame);
    // whether c4 touches is undecided.
    let model = square(beam(), "c1", 0.5);
    let model = square(model, "c3", 1.2);
    let model = square(model, "c4", 3.3);
    let model = circle(model, "near-start", 0.9);
    let model = circle(model, "near-c4", 3.0);
    let model = circle(model, "clear", 2.2);
    let touching = Touching(BTreeMap::from([
        ("c1".to_owned(), (0.0, 0.0)),
        ("c3".to_owned(), (1.0, 1.0)),
        ("c4".to_owned(), (0.0, 0.01)),
    ]));
    let rule = rule(
        ID,
        kind("opening"),
        vec![
            ("host_path", strings(&["voids:backward"])),
            ("host_selector", selector(kind("beam"))),
            ("length_axis", string("extrusion")),
            ("height_axis", string("profile-y")),
            ("support_selector", selector(kind("column"))),
            ("support_gap", metres(0.001)),
            ("support_distance", metres(0.5)),
        ],
    );
    let evaluation = model.evaluate_with(&HELD, &rule, |services| {
        services
            .register(ProximityServiceHandle::new(Arc::new(touching)))
            .unwrap();
    });
    assert_eq!(
        sorted(&evaluation),
        [(
            "near-start".into(),
            "opening is 0.2 m from support c1 along its host b; 0.5 m required".into()
        )]
    );
    assert_eq!(
        unevaluated(&evaluation),
        [("near-c4".into(), NotEvaluatedReason::IncompleteEvidence)]
    );
    // The contact is cited.
    assert!(
        evaluation.findings()[0]
            .evidence
            .iter()
            .any(|evidence| evidence.locator == "contact:c1")
    );
    // Without a proximity service contact cannot be measured.
    let model = circle(square(beam(), "c1", 0.5), "o", 3.0);
    assert_eq!(
        unevaluated(&model.evaluate(&HELD, &rule)),
        [("o".into(), NotEvaluatedReason::MissingService)]
    );
}

fn lengths(values: impl IntoIterator<Item = f64>) -> PropertyValue {
    PropertyValue::List(values.into_iter().map(length).collect())
}

/// States `ring` as the outline of `local`'s profile.
fn outlined(model: Model, local: &str, ring: &[[f64; 2]]) -> Model {
    model
        .value(
            local,
            BODY_SET,
            "Profile.OutlineX",
            lengths(ring.iter().map(|vertex| vertex[0])),
        )
        .value(
            local,
            BODY_SET,
            "Profile.OutlineY",
            lengths(ring.iter().map(|vertex| vertex[1])),
        )
}

const UPRIGHT: [Vector; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

/// Wall `w`, 0.2 m thick (y 0 to 0.2), extruded 3 m up from a plan
/// outline mitred at its far end: 5 m long on its face y = 0, 5.2 m on its
/// face y = 0.2.
fn mitred_wall() -> Model {
    let model = extrusion(
        Model::default(),
        "w",
        "wall",
        [0.0; 3],
        UPRIGHT,
        3.0,
        "arbitrary-closed",
        &[],
    );
    outlined(
        model,
        "w",
        &[[0.0, 0.0], [5.0, 0.0], [5.2, 0.2], [0.0, 0.2]],
    )
}

/// An opening in wall `w` extruded straight through it along -y (from
/// y 0.3 to -0.1), its section's X along the wall and its Y up.
fn through_wall(
    model: Model,
    local: &str,
    origin: Vector,
    family: &str,
    dimensions: &[(&str, f64)],
) -> Model {
    extrusion(
        model,
        local,
        "opening",
        origin,
        [[1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, -1.0, 0.0]],
        0.4,
        family,
        dimensions,
    )
    .edge("voids", "w", local)
}

/// A 1 m x 1.2 m window through wall `w`, centred at `x` and 1.5 m up.
fn wall_window(model: Model, local: &str, x: f64) -> Model {
    through_wall(
        model,
        local,
        [x, 0.3, 1.5],
        "rectangle",
        &[("XDim", 1.0), ("YDim", 1.2)],
    )
}

fn wall_check(model: Model, extra: Vec<(&'static str, ParameterValue)>) -> CapabilityEvaluation {
    let mut parameters = vec![
        ("host_path", strings(&["voids:backward"])),
        ("host_selector", selector(kind("wall"))),
        ("length_axis", string("profile-x")),
        ("height_axis", string("extrusion")),
    ];
    parameters.extend(extra);
    model.evaluate(&HELD, &rule(ID, kind("opening"), parameters))
}

#[test]
fn openings_near_a_mitred_wall_end_are_bounded_by_its_outline() {
    let model = wall_window(mitred_wall(), "middle", 2.5);
    // 0.5 m from the end of the short face, though 0.7 m from the long one.
    let model = wall_window(model, "near-mitre", 4.0);
    // Inside the box around the outline, but through the mitre.
    let model = wall_window(model, "across-mitre", 4.6);
    let model = wall_window(model, "past-end", 5.5);
    // Extruded along the wall rather than through it, a box all the same: x
    // 4.3 to 4.8 and y 0.05 to 0.15, 0.25 m from the mitre.
    let model = extrusion(
        model,
        "along",
        "opening",
        [4.3, 0.1, 1.5],
        [[0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]],
        0.5,
        "rectangle",
        &[("XDim", 0.1), ("YDim", 1.0)],
    )
    .edge("voids", "w", "along");
    let evaluation = wall_check(
        model,
        vec![
            ("end_distance", metres(0.6)),
            ("edge_distance", metres(0.2)),
        ],
    );
    assert_eq!(
        sorted(&evaluation),
        [
            (
                "across-mitre".into(),
                "opening lies partly outside its host w: it crosses the edge of the host's \
                 outline"
                    .into()
            ),
            (
                "along".into(),
                "opening is 0.25 m from an end of its host w; 0.6 m required".into()
            ),
            (
                "near-mitre".into(),
                "opening is 0.5 m from an end of its host w; 0.6 m required".into()
            ),
            (
                "past-end".into(),
                "opening lies partly outside its host w: along its length it spans 5 m to \
                 6 m, the host 0 m to 5.2 m"
                    .into()
            ),
        ]
    );
    assert!(unevaluated(&evaluation).is_empty());
    // Without an end distance the opening along the wall lies inside it.
    let evaluation = wall_check(wall_window(mitred_wall(), "w1", 2.5), vec![]);
    assert!(findings(&evaluation).is_empty());
    assert!(unevaluated(&evaluation).is_empty());
}

#[test]
fn a_mitred_wall_end_reached_only_part_way_through_is_further_away() {
    // A recess 0.1 m deep into the wall's long face (y 0.1 to 0.2) at x
    // 4.4 to 4.6 meets the mitre at x 5.1 at the earliest: 0.5 m away.
    let model = || {
        extrusion(
            mitred_wall(),
            "recess",
            "opening",
            [4.5, 0.2, 1.5],
            [[1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, -1.0, 0.0]],
            0.1,
            "rectangle",
            &[("XDim", 0.2), ("YDim", 0.5)],
        )
        .edge("voids", "w", "recess")
    };
    let evaluation = wall_check(model(), vec![("end_distance", metres(0.5))]);
    assert!(
        findings(&evaluation).is_empty(),
        "{:?}",
        findings(&evaluation)
    );
    assert!(unevaluated(&evaluation).is_empty());
    assert_eq!(
        findings(&wall_check(model(), vec![("end_distance", metres(0.55))])),
        [(
            "recess".into(),
            "opening is 0.5 m from an end of its host w; 0.55 m required".into()
        )]
    );
}

/// An opening drawn as four corners is as well known as a rectangle: its
/// distance from the end of a wall drawn by its outline is one number, not
/// one known from below.
#[test]
fn an_opening_drawn_as_a_free_rectangle_has_exact_distances() {
    let corners = [[-0.5, -0.6], [0.5, -0.6], [0.5, 0.6], [-0.5, 0.6]];
    let drawn = outlined(
        through_wall(mitred_wall(), "o", [0.6, 0.3, 1.5], "arbitrary-closed", &[]),
        "o",
        &corners,
    );
    // Drawn from its plan and extruded upwards, it is the same box.
    let upwards = outlined(
        extrusion(
            mitred_wall(),
            "o",
            "opening",
            [0.6, 0.1, 0.9],
            UPRIGHT,
            1.2,
            "arbitrary-closed",
            &[],
        ),
        "o",
        &[[-0.5, -0.2], [0.5, -0.2], [0.5, 0.2], [-0.5, 0.2]],
    )
    .edge("voids", "w", "o");
    for model in [wall_window(mitred_wall(), "o", 0.6), drawn, upwards] {
        let (project, mut services) = model.services();
        axioval_rules::register_builtins(axioval_engine::CapabilityRegistry::new())
            .unwrap()
            .install_measured(&mut services, &project);
        let list = "opening_placements;host_path=voids:backward;length_axis=profile-x;\
                    height_axis=extrusion";
        let found = axioval_engine::measured_members(&services, &id("o"), list).unwrap();
        let [placement] = found.as_slice() else {
            panic!("{found:?}")
        };
        let axioval_engine::MemberValue::Measured(axioval_engine::Measurement::Value {
            lower,
            upper,
            ..
        }) = &placement.fields["end_distance"]
        else {
            panic!("{placement:?}")
        };
        assert!((lower - 0.1).abs() < 1e-6, "{lower}");
        assert!((upper - 0.1).abs() < 1e-6, "{upper}");
    }
}

#[test]
fn an_l_shaped_opening_reaches_as_far_as_its_outline() {
    // An L: a 1 m x 0.5 m foot with a 0.5 m x 1 m leg on its left, placed
    // at x 3.8 and 0.5 m up, so it spans x 3.8 to 4.8 and z 0.5 to 2.
    let model = through_wall(mitred_wall(), "l", [3.8, 0.3, 0.5], "arbitrary-closed", &[]);
    let model = outlined(
        model,
        "l",
        &[
            [0.0, 0.0],
            [1.0, 0.0],
            [1.0, 0.5],
            [0.5, 0.5],
            [0.5, 1.5],
            [0.0, 1.5],
        ],
    );
    let evaluation = wall_check(
        model,
        vec![
            ("end_distance", metres(0.3)),
            ("edge_distance", metres(0.6)),
        ],
    );
    assert_eq!(
        sorted(&evaluation),
        [
            (
                "l".into(),
                "opening is 0.2 m from an end of its host w; 0.3 m required".into()
            ),
            (
                "l".into(),
                "opening is 0.5 m from an edge of its host w; 0.6 m clear required".into()
            ),
        ]
    );
    assert!(unevaluated(&evaluation).is_empty());
}

#[test]
fn a_free_outline_that_is_not_one_region_or_is_curved_is_not_evaluated() {
    // The outline crosses itself.
    let model = outlined(
        extrusion(
            Model::default(),
            "w",
            "wall",
            [0.0; 3],
            UPRIGHT,
            3.0,
            "arbitrary-closed",
            &[],
        ),
        "w",
        &[[0.0, 0.0], [5.0, 0.0], [5.0, 0.2], [3.0, -0.1], [0.0, 0.2]],
    );
    let evaluation = wall_check(wall_window(model, "o", 2.5), vec![]);
    assert_eq!(
        unevaluated(&evaluation),
        [("o".into(), NotEvaluatedReason::InvalidEvidence)]
    );
    // An outline the source states no vertices for (a curved one) bounds
    // nothing.
    let model = extrusion(
        Model::default(),
        "w",
        "wall",
        [0.0; 3],
        UPRIGHT,
        3.0,
        "arbitrary-closed",
        &[],
    );
    let evaluation = wall_check(wall_window(model, "o", 2.5), vec![]);
    assert_eq!(
        unevaluated(&evaluation),
        [("o".into(), NotEvaluatedReason::IncompleteEvidence)]
    );
}

#[test]
fn a_shaft_through_a_notched_slab_keeps_clear_of_the_notch() {
    // Slab `s`, 0.2 m thick, of a 4 m x 3 m outline with a 2 m x 1 m
    // notch out of its corner at x 2 to 4, y 2 to 3.
    let model = outlined(
        extrusion(
            Model::default(),
            "s",
            "slab",
            [0.0; 3],
            UPRIGHT,
            0.2,
            "arbitrary-closed",
            &[],
        ),
        "s",
        &[
            [0.0, 0.0],
            [4.0, 0.0],
            [4.0, 2.0],
            [2.0, 2.0],
            [2.0, 3.0],
            [0.0, 3.0],
        ],
    );
    let shaft = |model: Model, local: &str, x: f64, y: f64| {
        extrusion(
            model,
            local,
            "opening",
            [x, y, -0.1],
            UPRIGHT,
            0.4,
            "rectangle",
            &[("XDim", 0.5), ("YDim", 0.5)],
        )
        .edge("voids", "s", local)
    };
    // 0.15 m below the notch, though 1.15 m from the slab's far edge.
    let model = shaft(model, "below-notch", 3.0, 1.6);
    let model = shaft(model, "in-notch", 2.2, 2.2);
    let model = shaft(model, "clear", 1.0, 1.0);
    let evaluation = model.evaluate(
        &HELD,
        &rule(
            ID,
            kind("opening"),
            vec![
                ("host_path", strings(&["voids:backward"])),
                ("host_selector", selector(kind("slab"))),
                ("length_axis", string("profile-x")),
                ("height_axis", string("profile-y")),
                ("edge_distance", metres(0.3)),
            ],
        ),
    );
    assert_eq!(
        sorted(&evaluation),
        [
            (
                "below-notch".into(),
                "opening is 0.15 m from an edge of its host s; 0.3 m clear required".into()
            ),
            (
                "in-notch".into(),
                "opening lies partly outside its host s: it crosses the edge of the host's \
                 outline"
                    .into()
            ),
        ]
    );
    assert!(unevaluated(&evaluation).is_empty());
}

/// A 5 m x 0.2 m wall 3 m high holding 1 m x 1.2 m windows centred at
/// `(x, z)`: `(1, 1.8)` has its head 0.6 m below the wall top, `(3.5, 2)`
/// 0.4 m.
fn windows_below_the_top() -> Model {
    let model = extrusion(
        Model::default(),
        "w",
        "wall",
        [0.0; 3],
        UPRIGHT,
        3.0,
        "rectangle",
        &[("XDim", 5.0), ("YDim", 0.2), ("PositionX", 2.5)],
    );
    let window = |model: Model, local: &str, x: f64, z: f64| {
        extrusion(
            model,
            local,
            "opening",
            [x, 0.1, z],
            [[1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, -1.0, 0.0]],
            0.2,
            "rectangle",
            &[("XDim", 1.0), ("YDim", 1.2)],
        )
        .edge("voids", "w", local)
    };
    let model = window(model, "low", 1.0, 1.8);
    window(model, "high", 3.5, 2.0)
}

fn wall_edges(extra: Vec<(&'static str, ParameterValue)>) -> CapabilityEvaluation {
    let mut parameters = vec![
        ("host_path", strings(&["voids:backward"])),
        ("length_axis", string("profile-x")),
        ("height_axis", string("extrusion")),
    ];
    parameters.extend(extra);
    windows_below_the_top().evaluate(&HELD, &rule(ID, kind("opening"), parameters))
}

/// `edge_distance_maximum` bounds the distance to the edges `maximum_edges`
/// names: a head 0.6 m below the wall top fails a 0.5 m maximum, one 0.4 m
/// below passes, and the sills far above the bottom are not judged.
#[test]
fn a_window_head_too_far_below_the_wall_top_is_found() {
    let evaluation = wall_edges(vec![
        ("edge_distance_maximum", metres(0.5)),
        ("maximum_edges", string("top")),
    ]);
    assert_eq!(
        sorted(&evaluation),
        [(
            "low".into(),
            "opening is 0.6 m from the top edge of its host w; at most 0.5 m allowed".into()
        )]
    );
    assert!(unevaluated(&evaluation).is_empty());

    // Both edges by default: every sill is far above the bottom too.
    let evaluation = wall_edges(vec![("edge_distance_maximum", metres(0.5))]);
    assert_eq!(sorted(&evaluation).len(), 3);

    // An unknown edge, or edges without a maximum, are invalid declarations.
    for extra in [
        vec![
            ("edge_distance_maximum", metres(0.5)),
            ("maximum_edges", string("left")),
        ],
        vec![("maximum_edges", string("top"))],
    ] {
        let evaluation = wall_edges(extra);
        assert_eq!(
            unevaluated(&evaluation),
            [("-".into(), NotEvaluatedReason::InvalidDeclaration)]
        );
    }
}

const INTERSECTS: &str = "axioval:derived.intersects";

/// A 0.1 m square duct running along world y from -1 m to 1 m at `(x, z)`,
/// with no opening modelled: it reaches each beam it passes through by the
/// derived relationship.
fn duct(model: Model, local: &str, x: f64, z: f64, beams: &[&str]) -> Model {
    let mut model = extrusion(
        model,
        local,
        "duct",
        [x, -1.0, z],
        [[1.0, 0.0, 0.0], [0.0, 0.0, -1.0], [0.0, 1.0, 0.0]],
        2.0,
        "rectangle",
        &[("XDim", 0.1), ("YDim", 0.1)],
    );
    for beam in beams {
        model = model.edge(INTERSECTS, local, beam);
    }
    model
}

fn penetrations(model: Model) -> CapabilityEvaluation {
    model.evaluate(
        &HELD,
        &rule(
            ID,
            kind("duct"),
            vec![
                ("host_path", strings(&[INTERSECTS])),
                ("host_selector", selector(kind("beam"))),
                ("length_axis", string("extrusion")),
                ("height_axis", string("profile-y")),
                ("end_distance", metres(0.3)),
                ("zone", string("web")),
            ],
        ),
    )
}

/// A duct crossing a beam with no void modelled is judged in every beam it
/// passes through: inside the web zone it passes, near an end or in a
/// flange it is found, once per beam.
#[test]
fn a_duct_through_beams_without_a_void_is_judged_in_each_beam() {
    let second = extrusion(
        beam(),
        "b2",
        "beam",
        [0.0, 0.8, 0.0],
        [[0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]],
        6.0,
        "i-shape",
        &[
            ("OverallWidth", 0.3),
            ("OverallDepth", 0.3),
            ("WebThickness", 0.01),
            ("FlangeThickness", 0.02),
        ],
    );
    let model = duct(second, "inside", 3.0, 0.0, &["b", "b2"]);
    let model = duct(model, "near-end", 0.2, 0.0, &["b", "b2"]);
    let model = duct(model, "in-flange", 4.5, 0.1, &["b"]);
    // Running past both beams, it reaches none and is not checked.
    let model = duct(model, "beside", 5.0, 1.0, &[]);
    let evaluation = penetrations(model);
    assert_eq!(
        sorted(&evaluation),
        [
            (
                "in-flange".into(),
                "opening reaches 0.02 m into the flanges of its host b; 0 m clear required".into()
            ),
            (
                "near-end".into(),
                "opening is 0.15 m from an end of its host b2; 0.3 m required".into()
            ),
            (
                "near-end".into(),
                "opening is 0.15 m from an end of its host b; 0.3 m required".into()
            ),
        ]
    );
    assert!(
        unevaluated(&evaluation).is_empty(),
        "{:?}",
        evaluation.not_evaluated_outcomes()
    );
    // A host whose body cannot be read leaves only that placement open.
    let unreadable = extrusion(
        beam(),
        "b2",
        "beam",
        [0.0, 0.8, 0.0],
        [[0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]],
        6.0,
        "i-shape",
        &[("OverallWidth", 0.3)],
    );
    let evaluation = penetrations(duct(unreadable, "near-end", 0.2, 0.0, &["b", "b2"]));
    assert_eq!(
        sorted(&evaluation),
        [(
            "near-end".into(),
            "opening is 0.15 m from an end of its host b; 0.3 m required".into()
        )]
    );
    assert_eq!(
        unevaluated(&evaluation),
        [("near-end".into(), NotEvaluatedReason::IncompleteEvidence)]
    );
}

fn table(rows: Vec<Vec<(&str, ParameterValue)>>) -> ParameterValue {
    ParameterValue::Table {
        value: rows
            .into_iter()
            .map(|cells| {
                cells
                    .into_iter()
                    .map(|(column, value)| (column.to_owned(), value))
                    .collect::<TableRow>()
            })
            .collect(),
    }
}

/// Two allowed zones in the 6 m I-beam: `middle`, clear of the ends by a
/// quarter of the span (at least 0.3 m) and of the top by 0.3 of the depth
/// (at least 0.05 m), of the bottom by 0.02 m; and `supports`, clear of the
/// ends by 0.3 m and of the top by 0.1 m, the bottom unbounded.
fn zones() -> ParameterValue {
    table(vec![
        vec![
            ("name", string("middle")),
            ("end_fraction", number(0.25)),
            ("end_minimum", metres(0.3)),
            ("top_fraction", number(0.3)),
            ("top_of", string("depth")),
            ("top_minimum", metres(0.05)),
            ("bottom_minimum", metres(0.02)),
        ],
        vec![
            ("name", string("supports")),
            ("end_minimum", metres(0.3)),
            ("top_minimum", metres(0.1)),
        ],
    ])
}

/// Several zone rows combine as a union: a hole in either passes, one in
/// neither is found, named and graded by the zone it misses least.
#[test]
fn a_hole_in_any_allowed_zone_passes_and_one_in_none_is_found() {
    let circle = |model, local, x, z| hole(model, local, x, z, "circle", &[("Radius", 0.05)]);
    let model = circle(beam(), "middle", 3.0, 0.0);
    let model = circle(model, "either", 1.0, 0.0);
    let model = circle(model, "near-top", 1.0, 0.02);
    let model = circle(model, "near-end", 0.2, 0.0);
    let evaluation = check(model, vec![("zones", zones())]);
    assert_eq!(
        sorted(&evaluation),
        [
            (
                "near-end".into(),
                "opening lies outside any of the 2 allowed zones of its host b: nearest is \
                 zone `supports`, where it is 0.15 m from an end (0.3 m required)"
                    .into()
            ),
            (
                "near-top".into(),
                "opening lies outside any of the 2 allowed zones of its host b: nearest is \
                 zone `supports`, where it is 0.08 m from the top edge (0.1 m required)"
                    .into()
            ),
        ]
    );
    assert!(unevaluated(&evaluation).is_empty());
    // 0.02 m short of 0.1 m, up to the rounding of composed placements.
    let (lower, upper) = deviation_of(
        &evaluation,
        "opening lies outside any of the 2 allowed zones of its host b: nearest is zone \
         `supports`, where it is 0.08",
    );
    assert!((lower - 0.2).abs() < 1e-9 && (upper - 0.2).abs() < 1e-9);
    assert_deviation(
        deviation_of(
            &evaluation,
            "opening lies outside any of the 2 allowed zones of its host b: nearest is zone \
             `supports`, where it is 0.15",
        ),
        (0.5, 0.5),
    );

    // One zone alone: `middle` finds the hole near the supports, missing
    // its 1.5 m end inset.
    let model = circle(beam(), "either", 1.0, 0.0);
    let middle = table(vec![vec![
        ("end_fraction", number(0.25)),
        ("top_minimum", metres(0.05)),
    ]]);
    let evaluation = check(model, vec![("zones", middle)]);
    assert_eq!(
        sorted(&evaluation),
        [(
            "either".into(),
            "opening lies outside its host b's allowed zone: nearest is zone 1, where it is \
             0.95 m from an end (1.5 m required)"
                .into()
        )]
    );
}

#[test]
fn zones_measure_from_the_flanges_in_the_web_and_refuse_bad_rows() {
    // In the web, the top inset runs from the upper flange.
    let model = hole(beam(), "high", 3.0, 0.05, "circle", &[("Radius", 0.05)]);
    let top = table(vec![vec![("top_minimum", metres(0.05))]]);
    let evaluation = check(model, vec![("zones", top), ("zone", string("web"))]);
    assert_eq!(
        sorted(&evaluation),
        [(
            "high".into(),
            "opening lies outside its host b's allowed zone: nearest is zone 1, where it is \
             0.03 m from the upper flange (0.05 m required)"
                .into()
        )]
    );
    for bad in [
        vec![("end_of", string("width"))],
        vec![("end_fraction", number(-0.1))],
        vec![("top_minimum", number(0.1))],
    ] {
        let evaluation = check(beam(), vec![("zones", table(vec![bad]))]);
        assert_eq!(
            unevaluated(&evaluation),
            [("-".into(), NotEvaluatedReason::InvalidDeclaration)]
        );
    }
}

/// A model maker.
type Beam = fn() -> Model;

/// A 6 m L-beam `b` along world x, its profile's Y up: `family` with
/// `dimensions`, or the free outline `ring`.
fn l_beam(family: &str, dimensions: &[(&str, f64)], ring: &[[f64; 2]]) -> Model {
    let model = extrusion(
        Model::default(),
        "b",
        "beam",
        [0.0; 3],
        [[0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]],
        6.0,
        family,
        dimensions,
    );
    if ring.is_empty() {
        model
    } else {
        outlined(model, "b", ring)
    }
}

/// Legs 0.1 m thick: the web zone runs from z = -0.1 to 0.2.
fn uniform_l() -> Model {
    l_beam(
        "l-shape",
        &[("Depth", 0.4), ("Width", 0.3), ("Thickness", 0.1)],
        &[],
    )
}

/// A 0.12 m web and a 0.08 m ledge, stated as a free outline.
fn non_uniform_l() -> Model {
    l_beam(
        "arbitrary-closed",
        &[],
        &[
            [-0.15, -0.2],
            [0.15, -0.2],
            [0.15, -0.12],
            [-0.03, -0.12],
            [-0.03, 0.2],
            [-0.15, 0.2],
        ],
    )
}

/// Holes drilled across the whole width through an L-beam's web: in its
/// web zone above the ledge they pass, reaching into the ledge they are
/// found, and past the web they leave the host into the notch, not its
/// outline.
#[test]
fn holes_through_the_web_of_an_l_beam_keep_clear_of_its_ledge() {
    let circle = |model, local, z| hole(model, local, 3.0, z, "circle", &[("Radius", 0.05)]);
    let beams: [(Beam, &str); 2] = [(uniform_l, "0.05"), (non_uniform_l, "0.03")];
    for (l, reach) in beams {
        let holes = || circle(circle(l(), "web", 0.05), "ledge", -0.1);
        let evaluation = check(
            holes(),
            vec![("zone", string("web")), ("edge_distance", metres(0.02))],
        );
        assert_eq!(
            sorted(&evaluation),
            [(
                "ledge".into(),
                format!(
                    "opening reaches {reach} m into the flanges of its host b; 0.02 m clear \
                     required"
                )
            )]
        );
        assert!(
            unevaluated(&evaluation).is_empty(),
            "{:?}",
            evaluation.not_evaluated_outcomes()
        );
        // Across the whole section, both lie within the web's height.
        let evaluation = check(holes(), vec![("edge_distance", metres(0.02))]);
        assert!(
            findings(&evaluation).is_empty(),
            "{:?}",
            findings(&evaluation)
        );
        assert!(unevaluated(&evaluation).is_empty());
    }
    // A rounded L is no polygon: only its box bounds it, with no web.
    let rounded = l_beam(
        "l-shape",
        &[
            ("Depth", 0.4),
            ("Width", 0.3),
            ("Thickness", 0.1),
            ("FilletRadius", 0.01),
        ],
        &[],
    );
    let evaluation = check(circle(rounded, "web", 0.05), vec![("zone", string("web"))]);
    assert_eq!(
        unevaluated(&evaluation),
        [("web".into(), NotEvaluatedReason::IncompleteEvidence)]
    );
}

/// Wall `w`, 5 m long (x 0 to 5) and 3 m high, with 1 m x 1.2 m windows
/// `w1` (x 0.2 to 1.2) and `w2` (x 1.5 to 2.5), 0.9 m to 2.1 m up, and a
/// 1 m x 2.1 m door `d1` (x 3.5 to 4.5) on the floor.
fn dimensioned_wall() -> Model {
    let model = extrusion(
        Model::default(),
        "w",
        "wall",
        [0.0; 3],
        UPRIGHT,
        3.0,
        "rectangle",
        &[("XDim", 5.0), ("YDim", 0.2), ("PositionX", 2.5)],
    );
    let opening = |model: Model, local: &str, kind: &str, x: f64, z: f64, height: f64| {
        extrusion(
            model,
            local,
            kind,
            [x, 0.1, z],
            [[1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, -1.0, 0.0]],
            0.2,
            "rectangle",
            &[("XDim", 1.0), ("YDim", height)],
        )
        .edge("voids", "w", local)
    };
    let model = opening(model, "w1", "window", 0.7, 1.5, 1.2);
    let model = opening(model, "w2", "window", 2.0, 1.5, 1.2);
    opening(model, "d1", "door", 4.0, 1.05, 2.1)
}

fn dimensioned(rows: Vec<Vec<(&str, ParameterValue)>>) -> CapabilityEvaluation {
    dimensioned_wall().evaluate(
        &HELD,
        &rule(
            ID,
            Selector::All,
            vec![
                ("host_path", strings(&["voids:backward"])),
                ("host_selector", selector(kind("wall"))),
                ("length_axis", string("profile-x")),
                ("height_axis", string("extrusion")),
                ("dimensions", table(rows)),
            ],
        ),
    )
}

/// The dimensioning table bounds distances from a door, window or opening
/// to the nearest other one of the wall, or to its top, bottom or side.
#[test]
fn a_window_too_near_the_wall_side_fails_the_dimensioning_table() {
    let windows = || selector(kind("window"));
    let doors = || selector(kind("door"));
    let evaluation = dimensioned(vec![
        vec![
            ("name", string("window to side")),
            ("source", windows()),
            ("edge", string("side")),
            ("minimum", metres(0.3)),
        ],
        vec![
            ("source", windows()),
            ("target", windows()),
            ("direction", string("length")),
            ("minimum", metres(0.5)),
            ("overlap", common::boolean(true)),
        ],
        vec![
            ("source", doors()),
            ("edge", string("bottom")),
            ("fixed", metres(0.0)),
        ],
        vec![
            ("source", doors()),
            ("target", windows()),
            ("direction", string("length")),
            ("maximum", metres(0.8)),
        ],
        vec![
            ("source", windows()),
            ("edge", string("top")),
            ("fixed", metres(0.85)),
            ("tolerance", metres(0.05)),
        ],
    ]);
    assert_eq!(
        sorted(&evaluation),
        [
            (
                "d1".into(),
                "opening is 1 m from opening w2 along the length of its host w; at most 0.8 m \
                 allowed (dimension row 4)"
                    .into()
            ),
            (
                "w1".into(),
                "opening is 0.2 m from the side of its host w along its length; at least 0.3 m \
                 required (dimension `window to side`)"
                    .into()
            ),
            (
                "w1".into(),
                "opening is 0.3 m from opening w2 along the length of its host w; at least \
                 0.5 m required (dimension row 2)"
                    .into()
            ),
            (
                "w2".into(),
                "opening is 0.3 m from opening w1 along the length of its host w; at least \
                 0.5 m required (dimension row 2)"
                    .into()
            ),
        ]
    );
    assert!(
        unevaluated(&evaluation).is_empty(),
        "{:?}",
        evaluation.not_evaluated_outcomes()
    );
    let (lower, upper) = deviation_of(&evaluation, "opening is 0.2 m from the side");
    assert!((lower - 1.0 / 3.0).abs() < 1e-9 && (upper - 1.0 / 3.0).abs() < 1e-9);
    // Findings relate the host and the opening measured to.
    let door = evaluation
        .findings()
        .iter()
        .find(|finding| finding.message.contains("at most 0.8 m"))
        .unwrap();
    assert!(door.related.iter().any(|id| id.local_id == "w2"));
    assert!(door.related.iter().any(|id| id.local_id == "w"));
}

#[test]
fn a_fixed_dimension_is_found_off_its_tolerance_and_bad_rows_are_refused() {
    let windows = || selector(kind("window"));
    let doors = || selector(kind("door"));
    // A fixed distance off by more than its tolerance is found either way.
    let evaluation = dimensioned(vec![vec![
        ("source", windows()),
        ("edge", string("top")),
        ("fixed", metres(0.8)),
        ("tolerance", metres(0.05)),
    ]]);
    assert_eq!(sorted(&evaluation).len(), 2);

    // A target needs a direction; an edge takes no overlap.
    for bad in [
        vec![
            ("source", windows()),
            ("target", doors()),
            ("minimum", metres(0.1)),
        ],
        vec![
            ("source", windows()),
            ("edge", string("top")),
            ("overlap", common::boolean(true)),
            ("minimum", metres(0.1)),
        ],
        vec![("source", windows()), ("edge", string("top"))],
        vec![
            ("source", windows()),
            ("edge", string("top")),
            ("direction", string("length")),
            ("minimum", metres(0.1)),
        ],
    ] {
        let evaluation = dimensioned(vec![bad]);
        assert_eq!(
            unevaluated(&evaluation),
            [("-".into(), NotEvaluatedReason::InvalidDeclaration)]
        );
    }
}

fn square_metres(value: f64) -> ParameterValue {
    ParameterValue::Quantity {
        value,
        unit: "m2".into(),
    }
}

/// A 0.2 m x 0.1 m hole `r1` at x = 2, a 0.02 m hole near the end and one
/// 0.03 m beside `r1`.
fn small_holes() -> Model {
    let model = hole(
        beam(),
        "r1",
        2.0,
        0.0,
        "rectangle",
        &[("XDim", 0.2), ("YDim", 0.1)],
    );
    let tiny = |model, local, x| hole(model, local, x, 0.0, "circle", &[("Radius", 0.01)]);
    tiny(tiny(model, "near-end", 0.05), "beside", 2.14)
}

/// Openings below `minimum_opening_area` are ignored: neither judged nor
/// anyone's neighbour. One whose area in the face is undecided is not
/// evaluated.
#[test]
fn openings_below_the_minimum_area_are_ignored() {
    let extra = |minimum: Option<f64>| {
        let mut extra = vec![
            ("end_distance", metres(0.3)),
            ("opening_spacing", metres(0.1)),
        ];
        if let Some(minimum) = minimum {
            extra.push(("minimum_opening_area", square_metres(minimum)));
        }
        extra
    };
    // Counted, the tiny hole is too near the end, and too near `r1` to
    // pass their spacing, which is only bounded from below for a circle.
    let evaluation = check(small_holes(), extra(None));
    assert_eq!(
        findings(&evaluation).len(),
        1,
        "{:?}",
        findings(&evaluation)
    );
    assert_eq!(
        unevaluated(&evaluation),
        [
            ("beside".into(), NotEvaluatedReason::IncompleteEvidence),
            ("r1".into(), NotEvaluatedReason::IncompleteEvidence),
        ]
    );
    let evaluation = check(small_holes(), extra(Some(0.001)));
    assert!(
        findings(&evaluation).is_empty(),
        "{:?}",
        findings(&evaluation)
    );
    assert!(unevaluated(&evaluation).is_empty());

    // A hole drilled down through the flanges, not across the web: its
    // area in the face is known only as its box's, which is not small.
    let model = extrusion(
        beam(),
        "down",
        "opening",
        [4.0, 0.0, -0.2],
        [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        0.4,
        "circle",
        &[("Radius", 0.005)],
    )
    .edge("voids", "b", "down");
    let evaluation = check(model, extra(Some(0.001)));
    assert_eq!(
        unevaluated(&evaluation),
        [("down".into(), NotEvaluatedReason::IncompleteEvidence)]
    );
}

/// A 1 m x 2.1 m door `local` through a 5 m x 3 m wall `w`, its bottom
/// `bottom` from the wall's, checked 0.1 m clear of the wall's edges.
fn door(local: &str, bottom: f64) -> CapabilityEvaluation {
    let wall = extrusion(
        Model::default(),
        "w",
        "wall",
        [0.0; 3],
        UPRIGHT,
        3.0,
        "rectangle",
        &[("XDim", 5.0), ("YDim", 0.2), ("PositionX", 2.5)],
    );
    let model = through_wall(
        wall,
        local,
        [2.5, 0.3, bottom + 1.05],
        "rectangle",
        &[("XDim", 1.0), ("YDim", 2.1)],
    );
    wall_check(model, vec![("edge_distance", metres(0.1))])
}

#[test]
fn a_door_flush_on_the_wall_bottom_within_the_cut_tests_depth_lies_inside() {
    // Its bottom 1 µm below the wall's, a placement's rounding: flush, and
    // 0 m from the bottom edge.
    let evaluation = door("flush", -0.000_001);
    assert_eq!(
        sorted(&evaluation),
        [(
            "flush".into(),
            "opening is 0 m from an edge of its host w; 0.1 m clear required".into()
        )]
    );
    assert!(unevaluated(&evaluation).is_empty());
}

#[test]
fn a_door_5_mm_below_the_wall_bottom_still_lies_outside() {
    let evaluation = door("below", -0.005);
    assert_eq!(
        sorted(&evaluation),
        [(
            "below".into(),
            "opening lies partly outside its host w: along its height it spans -0.005 m \
             to 2.095 m, the host 0 m to 3 m"
                .into()
        )]
    );
    assert!(unevaluated(&evaluation).is_empty());
}

#[test]
fn a_door_past_the_wall_bottom_by_the_flush_depth_itself_is_not_evaluated() {
    // 10 µm below: within the rounding of the depth it may lie flush
    // within, so whether it reaches past the wall cannot be told.
    let evaluation = door("edge", -0.000_01);
    assert!(findings(&evaluation).is_empty());
    assert_eq!(
        unevaluated(&evaluation),
        [("edge".into(), NotEvaluatedReason::IncompleteEvidence)]
    );
}

/// The margins rewritten as one expression over the opening's placements
/// (`opening_placements`): no placement outside its host, or inside it
/// nearer an end or edge than allowed, or farther from an edge than
/// allowed. Every margin fixture of this file runs through the parity
/// harness. Spacing, zones, dimensions and supports are not margins of one
/// placement and are not rewritten here.
#[allow(
    clippy::format_push_string,
    clippy::needless_pass_by_value,
    clippy::too_many_lines,
    clippy::type_complexity
)]
mod as_expressions {
    use axioval_rules::ExpressionRequirement;
    use serde_json::{Value, json};

    use super::*;

    /// The checks of one rule.
    #[derive(Clone, Copy, Default)]
    struct Margins {
        end: Option<f64>,
        edge: Option<f64>,
        web: bool,
        /// The largest distance from the low and the high edge.
        maximum: Option<(f64, bool, bool)>,
        minimum_area: Option<f64>,
    }

    /// Where the openings' hosts are: the path, the host kind if the rule
    /// selects one, and the face axes.
    #[derive(Clone, Copy)]
    struct Hosts {
        path: &'static str,
        kind: Option<&'static str>,
        axes: (&'static str, &'static str),
    }

    const BEAMS: Hosts = Hosts {
        path: "voids:backward",
        kind: Some("beam"),
        axes: ("extrusion", "profile-y"),
    };

    const WALLS: Hosts = Hosts {
        path: "voids:backward",
        kind: Some("wall"),
        axes: ("profile-x", "extrusion"),
    };

    fn field(name: &str) -> Value {
        json!({"kind": "property", "propertySet": "axioval:member", "property": name})
    }

    fn rounded(name: &str) -> Value {
        json!({"kind": "round", "operand": field(name),
            "step": {"kind": "literal", "value": {"type": "quantity", "value": 1e-6, "unit": "m"}}})
    }

    /// Inside its host, `name` compared by `operator` with `bound`.
    fn inside_and(name: &str, operator: &str, bound: f64) -> Value {
        json!({"kind": "and", "operands": [field("inside"),
            {"kind": "compare", "operator": operator, "left": rounded(name),
                "right": {"kind": "literal",
                    "value": {"type": "quantity", "value": bound, "unit": "m"}}}]})
    }

    fn requirement(hosts: Hosts, margins: Margins) -> Value {
        let mut list = format!(
            "opening_placements;host_path={};length_axis={};height_axis={}",
            hosts.path, hosts.axes.0, hosts.axes.1
        );
        if let Some(kind) = hosts.kind {
            list.push_str(&format!(";hosts={kind}"));
        }
        if margins.web {
            list.push_str(";zone=web");
        }
        if let Some(minimum) = margins.minimum_area {
            list.push_str(&format!(";minimum={minimum}"));
        }
        let mut violations = vec![json!({"kind": "not", "operand": field("inside")})];
        if let Some(end) = margins.end {
            violations.push(inside_and("end_distance", "lessThan", end));
        }
        if margins.edge.is_some() || margins.web {
            violations.push(inside_and(
                "edge_distance",
                "lessThan",
                margins.edge.unwrap_or(0.0),
            ));
        }
        if let Some((maximum, low, high)) = margins.maximum {
            if low {
                violations.push(inside_and("bottom_distance", "greaterThan", maximum));
            }
            if high {
                violations.push(inside_and("top_distance", "greaterThan", maximum));
            }
        }
        json!({"kind": "aggregate", "function": "none",
            "over": {"kind": "measured", "name": list},
            "value": {"kind": "or", "operands": violations}})
    }

    fn capability(hosts: Hosts, margins: Margins) -> Vec<(&'static str, ParameterValue)> {
        let mut parameters = vec![
            ("host_path", strings(&[hosts.path])),
            ("length_axis", string(hosts.axes.0)),
            ("height_axis", string(hosts.axes.1)),
        ];
        if let Some(host) = hosts.kind {
            parameters.push(("host_selector", selector(kind(host))));
        }
        if let Some(end) = margins.end {
            parameters.push(("end_distance", metres(end)));
        }
        if let Some(edge) = margins.edge {
            parameters.push(("edge_distance", metres(edge)));
        }
        if margins.web {
            parameters.push(("zone", string("web")));
        }
        if let Some((maximum, low, high)) = margins.maximum {
            parameters.push(("edge_distance_maximum", metres(maximum)));
            let edges = match (low, high) {
                (true, false) => "bottom",
                (false, true) => "top",
                _ => "both",
            };
            parameters.push(("maximum_edges", string(edges)));
        }
        if let Some(minimum) = margins.minimum_area {
            parameters.push(("minimum_opening_area", square_metres(minimum)));
        }
        parameters
    }

    /// Runs the capability and its rewrite over `of` on `model`, asserts
    /// parity and returns how many objects were found and left open.
    fn parity(
        model: impl Fn() -> Model,
        of: &str,
        hosts: Hosts,
        margins: Margins,
    ) -> (usize, usize) {
        let evaluated = model().evaluate(&HELD, &rule(ID, kind(of), capability(hosts, margins)));
        let rewritten = model().evaluate_measured(
            &ExpressionRequirement,
            &rule(
                "axioval:capability.expression",
                kind(of),
                vec![(
                    "requirement",
                    common::expression(requirement(hosts, margins)),
                )],
            ),
            |_| {},
        );
        // The capability reports each violated margin, the conjunction one
        // finding (divergence D1).
        let parity = axioval_rules::parity::Parity::outcomes()
            .uncounted()
            .compare_evaluations((ID, &evaluated), ("expression", &rewritten));
        assert!(parity.holds(), "{}", parity.diff());
        (parity.found, parity.open)
    }

    fn web_holes() -> Model {
        let circle = |model, local, x, z| hole(model, local, x, z, "circle", &[("Radius", 0.05)]);
        let model = circle(beam(), "inside", 3.0, 0.0);
        let model = circle(model, "near-end", 0.2, 0.0);
        let model = circle(model, "in-flange", 4.5, 0.1);
        circle(model, "outside", 6.0, 0.0)
    }

    #[test]
    fn ends_webs_and_flanges_of_beams_reach_the_verdicts() {
        let margins = Margins {
            end: Some(0.3),
            edge: Some(0.01),
            web: true,
            ..Margins::default()
        };
        assert_eq!(parity(web_holes, "opening", BEAMS, margins), (3, 0));
        // Without a web zone, the flanges' hole is too near the edge.
        let section = Margins {
            web: false,
            ..margins
        };
        assert_eq!(parity(web_holes, "opening", BEAMS, section), (3, 0));
        // A host whose outline is not stated bounds nothing; an opening of
        // another host is not checked.
        let unbounded = || {
            let model = extrusion(
                Model::default(),
                "b",
                "beam",
                [0.0; 3],
                [[0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]],
                6.0,
                "arbitrary-closed",
                &[],
            );
            hole(model, "o", 3.0, 0.0, "circle", &[("Radius", 0.05)])
        };
        assert_eq!(
            parity(unbounded, "opening", BEAMS, Margins::default()),
            (0, 1)
        );
        let elsewhere = || {
            beam()
                .object("free", "opening")
                .object("slab", "slab")
                .edge("voids", "slab", "free")
        };
        assert_eq!(parity(elsewhere, "opening", BEAMS, margins), (0, 0));
    }

    #[test]
    fn webs_of_l_beams_reach_the_verdicts() {
        let circle = |model, local, z| hole(model, local, 3.0, z, "circle", &[("Radius", 0.05)]);
        let web = Margins {
            edge: Some(0.02),
            web: true,
            ..Margins::default()
        };
        let section = Margins { web: false, ..web };
        for l in [uniform_l as Beam, non_uniform_l] {
            let holes = || circle(circle(l(), "web", 0.05), "ledge", -0.1);
            assert_eq!(parity(holes, "opening", BEAMS, web), (1, 0));
            assert_eq!(parity(holes, "opening", BEAMS, section), (0, 0));
        }
        let rounded = || {
            let rounded = l_beam(
                "l-shape",
                &[
                    ("Depth", 0.4),
                    ("Width", 0.3),
                    ("Thickness", 0.1),
                    ("FilletRadius", 0.01),
                ],
                &[],
            );
            circle(rounded, "web", 0.05)
        };
        let only_web = Margins {
            web: true,
            ..Margins::default()
        };
        assert_eq!(parity(rounded, "opening", BEAMS, only_web), (0, 1));
    }

    #[test]
    fn a_duct_judged_in_each_beam_reaches_the_verdicts() {
        let ducts = Hosts {
            path: INTERSECTS,
            ..BEAMS
        };
        let margins = Margins {
            end: Some(0.3),
            web: true,
            ..Margins::default()
        };
        let second = |model: Model, family_dimensions: &[(&str, f64)]| {
            extrusion(
                model,
                "b2",
                "beam",
                [0.0, 0.8, 0.0],
                [[0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]],
                6.0,
                "i-shape",
                family_dimensions,
            )
        };
        let through = || {
            let model = second(
                beam(),
                &[
                    ("OverallWidth", 0.3),
                    ("OverallDepth", 0.3),
                    ("WebThickness", 0.01),
                    ("FlangeThickness", 0.02),
                ],
            );
            let model = duct(model, "inside", 3.0, 0.0, &["b", "b2"]);
            let model = duct(model, "near-end", 0.2, 0.0, &["b", "b2"]);
            let model = duct(model, "in-flange", 4.5, 0.1, &["b"]);
            duct(model, "beside", 5.0, 1.0, &[])
        };
        assert_eq!(parity(through, "duct", ducts, margins), (2, 0));
        // An unreadable second beam leaves only its placement open: the
        // other placement's finding stands.
        let unreadable = || {
            let model = second(beam(), &[("OverallWidth", 0.3)]);
            duct(model, "near-end", 0.2, 0.0, &["b", "b2"])
        };
        assert_eq!(parity(unreadable, "duct", ducts, margins), (1, 0));
    }

    #[test]
    fn walls_and_their_outlines_reach_the_verdicts() {
        // A window reaching past the wall's end and too near its top.
        let past_end = || {
            let model = extrusion(
                Model::default(),
                "w",
                "wall",
                [0.0; 3],
                [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
                3.0,
                "rectangle",
                &[("XDim", 5.0), ("YDim", 0.2), ("PositionX", 2.5)],
            );
            extrusion(
                model,
                "o",
                "opening",
                [4.8, 0.1, 2.2],
                [[1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, -1.0, 0.0]],
                0.2,
                "rectangle",
                &[("XDim", 1.0), ("YDim", 1.2)],
            )
            .edge("voids", "w", "o")
        };
        let any_host = Hosts {
            kind: None,
            ..WALLS
        };
        let edge = Margins {
            edge: Some(0.5),
            ..Margins::default()
        };
        assert_eq!(parity(past_end, "opening", any_host, edge), (1, 0));
        // Openings near, across and past a mitred end, and one extruded
        // along the wall.
        let mitred = || {
            let model = wall_window(mitred_wall(), "middle", 2.5);
            let model = wall_window(model, "near-mitre", 4.0);
            let model = wall_window(model, "across-mitre", 4.6);
            let model = wall_window(model, "past-end", 5.5);
            extrusion(
                model,
                "along",
                "opening",
                [4.3, 0.1, 1.5],
                [[0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]],
                0.5,
                "rectangle",
                &[("XDim", 0.1), ("YDim", 1.0)],
            )
            .edge("voids", "w", "along")
        };
        let ends_and_edges = Margins {
            end: Some(0.6),
            edge: Some(0.2),
            ..Margins::default()
        };
        assert_eq!(parity(mitred, "opening", WALLS, ends_and_edges), (4, 0));
        assert_eq!(
            parity(
                || wall_window(mitred_wall(), "w1", 2.5),
                "opening",
                WALLS,
                Margins::default()
            ),
            (0, 0)
        );
        // A recess reaching the mitre only part way through.
        let recess = || {
            extrusion(
                mitred_wall(),
                "recess",
                "opening",
                [4.5, 0.2, 1.5],
                [[1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, -1.0, 0.0]],
                0.1,
                "rectangle",
                &[("XDim", 0.2), ("YDim", 0.5)],
            )
            .edge("voids", "w", "recess")
        };
        for (end, found) in [(0.5, 0), (0.55, 1)] {
            let margins = Margins {
                end: Some(end),
                ..Margins::default()
            };
            assert_eq!(parity(recess, "opening", WALLS, margins), (found, 0));
        }
        // An L-shaped opening, as far as its outline reaches.
        let l = || {
            let model = through_wall(mitred_wall(), "l", [3.8, 0.3, 0.5], "arbitrary-closed", &[]);
            outlined(
                model,
                "l",
                &[
                    [0.0, 0.0],
                    [1.0, 0.0],
                    [1.0, 0.5],
                    [0.5, 0.5],
                    [0.5, 1.5],
                    [0.0, 1.5],
                ],
            )
        };
        let margins = Margins {
            end: Some(0.3),
            edge: Some(0.6),
            ..Margins::default()
        };
        assert_eq!(parity(l, "opening", WALLS, margins), (1, 0));
        // Outlines that are no region, or are curved, bound nothing.
        let crossing = || {
            let model = outlined(
                extrusion(
                    Model::default(),
                    "w",
                    "wall",
                    [0.0; 3],
                    UPRIGHT,
                    3.0,
                    "arbitrary-closed",
                    &[],
                ),
                "w",
                &[[0.0, 0.0], [5.0, 0.0], [5.0, 0.2], [3.0, -0.1], [0.0, 0.2]],
            );
            wall_window(model, "o", 2.5)
        };
        let curved = || {
            let model = extrusion(
                Model::default(),
                "w",
                "wall",
                [0.0; 3],
                UPRIGHT,
                3.0,
                "arbitrary-closed",
                &[],
            );
            wall_window(model, "o", 2.5)
        };
        for model in [crossing as fn() -> Model, curved] {
            assert_eq!(parity(model, "opening", WALLS, Margins::default()), (0, 1));
        }
    }

    #[test]
    fn a_notched_slab_and_window_heads_reach_the_verdicts() {
        let slab = || {
            let model = outlined(
                extrusion(
                    Model::default(),
                    "s",
                    "slab",
                    [0.0; 3],
                    UPRIGHT,
                    0.2,
                    "arbitrary-closed",
                    &[],
                ),
                "s",
                &[
                    [0.0, 0.0],
                    [4.0, 0.0],
                    [4.0, 2.0],
                    [2.0, 2.0],
                    [2.0, 3.0],
                    [0.0, 3.0],
                ],
            );
            let shaft = |model: Model, local: &str, x: f64, y: f64| {
                extrusion(
                    model,
                    local,
                    "opening",
                    [x, y, -0.1],
                    UPRIGHT,
                    0.4,
                    "rectangle",
                    &[("XDim", 0.5), ("YDim", 0.5)],
                )
                .edge("voids", "s", local)
            };
            let model = shaft(model, "below-notch", 3.0, 1.6);
            let model = shaft(model, "in-notch", 2.2, 2.2);
            shaft(model, "clear", 1.0, 1.0)
        };
        let slabs = Hosts {
            path: "voids:backward",
            kind: Some("slab"),
            axes: ("profile-x", "profile-y"),
        };
        let edge = Margins {
            edge: Some(0.3),
            ..Margins::default()
        };
        assert_eq!(parity(slab, "opening", slabs, edge), (2, 0));
        let any_host = Hosts {
            kind: None,
            ..WALLS
        };
        for (edges, found) in [((false, true), 1), ((true, true), 2)] {
            let margins = Margins {
                maximum: Some((0.5, edges.0, edges.1)),
                ..Margins::default()
            };
            assert_eq!(
                parity(windows_below_the_top, "opening", any_host, margins),
                (found, 0)
            );
        }
    }

    #[test]
    fn openings_below_the_minimum_area_reach_the_verdicts() {
        let end = Margins {
            end: Some(0.3),
            ..Margins::default()
        };
        assert_eq!(parity(small_holes, "opening", BEAMS, end), (1, 0));
        let ignored = Margins {
            minimum_area: Some(0.001),
            ..end
        };
        assert_eq!(parity(small_holes, "opening", BEAMS, ignored), (0, 0));
        let down = || {
            extrusion(
                beam(),
                "down",
                "opening",
                [4.0, 0.0, -0.2],
                [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
                0.4,
                "circle",
                &[("Radius", 0.005)],
            )
            .edge("voids", "b", "down")
        };
        assert_eq!(parity(down, "opening", BEAMS, ignored), (0, 1));
    }
}

mod generated {
    use super::*;
    use proptest::prelude::*;

    /// A hole: its place along the beam and across it, its outline, its
    /// kind, and how it is hosted (voiding the beam, nowhere, or with a body
    /// the set cannot bound).
    type Hole = (u8, i8, u8, bool, u8);

    fn hole_of() -> impl Strategy<Value = Hole> {
        (0u8..66, -3i8..4, 0u8..4, any::<bool>(), 0u8..6)
    }

    /// Optional lengths in centimetres.
    fn centimetres(maximum: u8) -> impl Strategy<Value = Option<u8>> {
        proptest::option::of(0u8..maximum)
    }

    fn placed(model: Model, index: usize, (x, z, outline, window, hosted): Hole) -> Model {
        let local = format!("h{index}");
        let (x, z) = (f64::from(x) * 0.1 - 0.2, f64::from(z) * 0.05);
        let (family, dimensions): (&str, &[(&str, f64)]) = match outline {
            0 => ("rectangle", &[("XDim", 0.2), ("YDim", 0.1)]),
            1 => ("circle", &[("Radius", 0.05)]),
            2 => ("rectangle", &[("XDim", 0.6), ("YDim", 0.25)]),
            _ => ("circle", &[("Radius", 0.01)]),
        };
        let model = extrusion(
            model,
            &local,
            if window { "window" } else { "opening" },
            [x, -0.2, z],
            [[1.0, 0.0, 0.0], [0.0, 0.0, -1.0], [0.0, 1.0, 0.0]],
            0.4,
            family,
            dimensions,
        );
        match hosted {
            // Reaching no host.
            0 => model,
            // A body the set cannot bound.
            1 => model
                .text(&local, BODY_SET, "Kind", "mesh")
                .edge("voids", "b", &local),
            _ => model.edge("voids", "b", &local),
        }
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(96))]

        /// Holes anywhere in and beside the beam, hosted or not, judged by
        /// random margins, zones, dimension rows and supports: the template
        /// holds to the reference on every one.
        #[test]
        fn generated_holes_hold_parity(
            holes in proptest::collection::vec(hole_of(), 1..5),
            columns in proptest::collection::vec((0u8..61, any::<bool>()), 0..3),
            end in centimetres(60),
            edge in centimetres(15),
            far in proptest::option::of((0u8..20, 0u8..3)),
            web in any::<bool>(),
            spacing in centimetres(40),
            allowed in any::<bool>(),
            dimensions in proptest::option::of((0u8..60, 0u8..40, any::<bool>())),
            minimum in proptest::option::of(0u8..3),
            supports in proptest::option::of((0u8..3, any::<bool>())),
        ) {
            let mut model = beam();
            for (index, hole) in holes.iter().enumerate() {
                model = placed(model, index, *hole);
            }
            for (index, (x, connected)) in columns.iter().enumerate() {
                let local = format!("c{index}");
                model = square(model, &local, f64::from(*x) * 0.1);
                if *connected {
                    model = model.edge("connects", "b", &local);
                }
            }
            let cm = |value: u8| metres(f64::from(value) / 100.0);
            let mut extra = Vec::new();
            if let Some(end) = end {
                extra.push(("end_distance", cm(end)));
            }
            if let Some(edge) = edge {
                extra.push(("edge_distance", cm(edge)));
            }
            if let Some((maximum, edges)) = far {
                extra.push(("edge_distance_maximum", cm(maximum)));
                extra.push(("maximum_edges", string(["top", "bottom", "both"][usize::from(edges)])));
            }
            if web {
                extra.push(("zone", string("web")));
            }
            if let Some(spacing) = spacing {
                extra.push(("opening_spacing", cm(spacing)));
            }
            if allowed {
                extra.push(("zones", zones()));
            }
            if let Some((side, apart, overlap)) = dimensions {
                extra.push((
                    "dimensions",
                    table(vec![
                        vec![
                            ("source", selector(kind("opening"))),
                            ("edge", string("side")),
                            ("minimum", cm(side)),
                        ],
                        vec![
                            ("name", string("apart")),
                            ("source", selector(kind("window"))),
                            ("target", selector(kind("opening"))),
                            ("direction", string("length")),
                            ("minimum", cm(apart)),
                            ("overlap", ParameterValue::Boolean { value: overlap }),
                        ],
                    ]),
                ));
            }
            if let Some(minimum) = minimum {
                extra.push(("minimum_opening_area", square_metres(f64::from(minimum) * 0.01)));
            }
            if let Some((requirement, by_path)) = supports {
                if by_path {
                    extra.push(("support_path", strings(&["connects:either"])));
                } else {
                    extra.push(("support_gap", cm(5)));
                }
                extra.push(("support_selector", selector(kind("column"))));
                match requirement {
                    0 => extra.push(("support_distance", cm(50))),
                    1 => extra.push(("support_clearance", cm(10))),
                    _ => {
                        extra.push(("support_distance", cm(30)));
                        extra.push(("support_clearance", cm(5)));
                    }
                }
            }
            let mut parameters = vec![
                ("host_path", strings(&["voids:backward"])),
                ("host_selector", selector(kind("beam"))),
                ("length_axis", string("extrusion")),
                ("height_axis", string("profile-y")),
            ];
            parameters.extend(extra);
            // The held evaluation compares the template with the reference.
            model.evaluate(&HELD, &rule(ID, Selector::All, parameters));
        }
    }
}
