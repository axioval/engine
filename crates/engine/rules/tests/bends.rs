//! `bends` (#657) and `line_spacing` along an outline (#636) over services that
//! answer as told.
#![allow(missing_docs)]

mod common;

use std::sync::Arc;

use axioval_engine::{
    AxisBend, AxisStretch, CapabilityRegistry, CentrePlacement, DirectionalExtent,
    ElevationInterval, MeasuredMember, Measurement, MemberAxes, MemberAxis, MemberAxisError,
    MemberAxisService, MemberAxisServiceHandle, MemberValue, MetricDirection, PlanCentre,
    PlanLength, PlanOutline, PlanRectangle, PlanSpan, PlanSpanError, PlanSpanService,
    PlanSpanServiceHandle, VerticalExtent, VerticalExtentError, VerticalExtentService,
    VerticalExtentServiceHandle, measured_members,
};
use axioval_ir::{Evidence, ObjectId};
use common::{Model, id, source};

/// A bar with an arc and a free bend; anything else follows no axis.
struct Bars;

impl MemberAxisService for Bars {
    fn member_axes(&self, object: &ObjectId) -> Result<MemberAxes, MemberAxisError> {
        if object.local_id != "bar" {
            return Err(MemberAxisError::Unknown {
                object: object.clone(),
                why: "it is a box".into(),
            });
        }
        let points = [[0.0; 3], [1.0, 0.0, 0.0], [1.1, 0.1, 0.0], [1.1, 0.9, 0.0]];
        let axis = MemberAxis {
            course: points.to_vec(),
            bends: vec![
                AxisBend {
                    at: 1.0,
                    length: 0.157,
                    angle: 1.57,
                    radius: Some(0.1),
                    middle: [1.07, 0.03, 0.0],
                },
                AxisBend {
                    at: 1.957,
                    length: 0.3,
                    angle: 0.4,
                    radius: None,
                    middle: [1.1, 1.0, 0.0],
                },
            ],
            stretches: vec![
                AxisStretch {
                    from: points[0],
                    to: points[1],
                    at: 0.0,
                },
                AxisStretch {
                    from: points[2],
                    to: points[3],
                    at: 1.157,
                },
            ],
            radius: Some(0.01),
        };
        MemberAxes::try_new(
            object.clone(),
            vec![axis],
            1.0e-6,
            Evidence::exact(source(), "axis"),
        )
    }
}

/// A house 10 m by 6 m, its outline known within a distance, and posts, each
/// named by its place, 0.2 m wide.
struct House(f64);

fn cited(exact: bool, locator: &str) -> Evidence {
    let mut evidence = Evidence::exact(source(), locator);
    evidence.exact = exact;
    evidence
}

fn place(object: &ObjectId) -> [f64; 2] {
    let (x, y) = object.local_id.split_once('/').unwrap();
    [x.parse().unwrap(), y.parse().unwrap()]
}

impl PlanSpanService for House {
    fn measure_diameter(&self, _: &ObjectId) -> Result<PlanLength, PlanSpanError> {
        unreachable!("no diameter is asked for")
    }

    fn measure_span(
        &self,
        _: &ObjectId,
        _: &ObjectId,
        _: PlanSpan,
    ) -> Result<PlanLength, PlanSpanError> {
        unreachable!("no span is asked for")
    }

    fn measure_centre(&self, object: &ObjectId) -> Result<PlanCentre, PlanSpanError> {
        PlanCentre::try_new(
            object.clone(),
            place(object),
            0.0,
            CentrePlacement::Inside,
            cited(true, "centre"),
        )
    }

    fn measure_rectangle(&self, _: &ObjectId) -> Result<PlanRectangle, PlanSpanError> {
        unreachable!("no rectangle is asked for")
    }

    fn measure_outline(&self, object: &ObjectId) -> Result<PlanOutline, PlanSpanError> {
        PlanOutline::try_new(
            object.clone(),
            // Told from another corner than the one it is begun at.
            vec![vec![[10.0, 0.0], [10.0, 6.0], [0.0, 6.0], [0.0, 0.0]]],
            self.0,
            cited(self.0 <= 0.0, "outline"),
        )
    }
}

impl VerticalExtentService for House {
    fn measure_vertical_extent(&self, _: &ObjectId) -> Result<VerticalExtent, VerticalExtentError> {
        unreachable!("an outline lies in plan")
    }

    fn measure_directional_extent(
        &self,
        object: &ObjectId,
        along: MetricDirection,
    ) -> Result<DirectionalExtent, VerticalExtentError> {
        let ([x, y], d) = (place(object), along.components());
        let middle = x * d[0] + y * d[1];
        let half = 0.1 * (d[0].abs() + d[1].abs());
        DirectionalExtent::try_new(
            object.clone(),
            along,
            ElevationInterval::exact(middle - half)?,
            ElevationInterval::exact(middle + half)?,
            cited(true, "extent"),
        )
    }
}

fn round(within: f64, posts: &[&str], more: &str) -> Vec<MeasuredMember> {
    let mut model = Model::default().object("house", "slab");
    for post in posts {
        model = model.object(post, "pipe").edge("Hosts", "house", post);
    }
    let (project, mut services) = model.services();
    let house = Arc::new(House(within));
    services
        .register(PlanSpanServiceHandle::new(house.clone()))
        .unwrap();
    services
        .register(VerticalExtentServiceHandle::new(house))
        .unwrap();
    axioval_rules::register_builtins(CapabilityRegistry::new())
        .unwrap()
        .install_measured(&mut services, &project);
    let list = format!("line_spacing;along=outline;members=pipe;member_path=Hosts{more}");
    measured_members(&services, &id("house"), &list).unwrap()
}

fn bounds(member: &MeasuredMember, field: &str) -> Option<(f64, f64)> {
    match &member.fields[field] {
        MemberValue::Measured(
            Measurement::Rounded { lower, upper, .. }
            | Measurement::Cited { lower, upper, .. }
            | Measurement::Value { lower, upper, .. },
        ) => Some((*lower, *upper)),
        MemberValue::Measured(Measurement::Absent { .. }) => None,
        other => panic!("{field}: {other:?}"),
    }
}

fn near(found: Option<(f64, f64)>, value: f64) {
    let (low, high) = found.unwrap();
    assert!(
        (low - value).abs() < 1e-6 && (high - value).abs() < 1e-6,
        "[{low}, {high}] is not {value}"
    );
}

fn open(member: &MeasuredMember, field: &str) -> bool {
    matches!(member.fields[field], MemberValue::Undecided { .. })
}

#[test]
fn a_bend_states_its_radii_and_a_free_one_only_its_angle() {
    let (project, mut services) = Model::default()
        .object("bar", "bar")
        .object("box", "box")
        .services();
    services
        .register(MemberAxisServiceHandle::new(Arc::new(Bars)))
        .unwrap();
    axioval_rules::register_builtins(CapabilityRegistry::new())
        .unwrap()
        .install_measured(&mut services, &project);
    let found = measured_members(&services, &id("bar"), "bends").unwrap();
    let [arc, free] = &found[..] else {
        panic!("{found:?}")
    };
    assert!(arc.exact && arc.certain);
    near(bounds(arc, "radius"), 0.1);
    near(bounds(arc, "inside_radius"), 0.09);
    near(bounds(arc, "before"), 1.0);
    near(bounds(arc, "after"), 0.8);
    assert!(open(free, "radius") && open(free, "inside_radius"));
    near(bounds(free, "angle"), 0.4);
    near(bounds(free, "after"), 0.0);
    let why = measured_members(&services, &id("box"), "bends").unwrap_err();
    assert!(why.to_string().contains("it is a box"), "{why}");
}

/// Stations run round from the westernmost corner; the first post follows the
/// last, and nothing is at an end.
#[test]
fn a_closed_outline_has_no_ends_and_a_corner_told_apart_only_where_it_is() {
    for within in [0.0, 0.01] {
        let found = round(within, &["5/0", "10/3", "0/3"], "");
        assert!(found.iter().all(|post| post.exact == (within <= 0.0)));
        let gaps: Vec<f64> = found
            .iter()
            .map(|post| {
                let (low, high) = bounds(post, "gap").unwrap();
                assert!((high - low - 4.0 * within).abs() < 1.0e-9);
                f64::midpoint(low, high)
            })
            .collect();
        // Begun past the widest gap, from (10, 3) round to (0, 3).
        for (gap, expected) in gaps.iter().zip([16.0, 8.0, 8.0]) {
            assert!((gap - expected).abs() < 1.0e-6, "{gaps:?}");
        }
        for post in &found {
            assert_eq!(bounds(post, "start_gap"), None);
            assert_eq!(bounds(post, "end_gap"), None);
            assert!(matches!(
                post.fields["last"],
                MemberValue::Truth { value: false, .. }
            ));
        }
    }
    // Clear gaps between faces, but none told of a post round a corner.
    let clear = round(0.0, &["5/0", "10/3", "0/3", "10/6"], ";gap=clear");
    let of = |name: &str| {
        clear
            .iter()
            .find(|post| {
                post.fields["what"]
                    == MemberValue::Text {
                        text: id(name).to_string(),
                    }
            })
            .unwrap()
    };
    near(bounds(of("10/3"), "gap"), 7.8);
    assert!(open(of("10/6"), "gap") && open(of("10/6"), "from"));
    // Inside the house, as near to one wall as to the other.
    let inside = round(0.0, &["5/0", "9/1", "0/3"], "");
    let (low, high) = bounds(
        inside
            .iter()
            .find(|post| {
                post.fields["what"]
                    == MemberValue::Text {
                        text: id("9/1").to_string(),
                    }
            })
            .unwrap(),
        "station",
    )
    .unwrap();
    assert!((low - 9.0).abs() < 1e-6 && (high - 11.0).abs() < 1e-6);
}
