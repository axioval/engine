use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use axiolid_core::{Point3, Transform3};
use axioval_engine::{LocalOrigin, LocalOrigins, MeasuredContent, PlanAreaService, SpaceService};

use axioval_ir::renumbering::{Identities, naming};

use super::*;
use crate::geometry::VerticalExtentBounds;
use crate::{
    AxiolidBoundaryCoverageService, AxiolidFacadeAreaService, AxiolidFreeSpaceService,
    AxiolidGuardService, AxiolidLinearQuantityService, AxiolidMetricRoutingService,
    AxiolidPlanAreaService, AxiolidProximityService, AxiolidSpaceService,
    AxiolidWalkabilityService, AxiolidWalkingSurfaceService,
};

fn source() -> SourceId {
    SourceId::new("cad", "m").unwrap()
}

fn id(local: &str) -> ObjectId {
    ObjectId::new(source(), local).unwrap()
}

fn cuboid(min: [f64; 3], max: [f64; 3]) -> TriMesh {
    let corner = |at: usize| {
        let pick = |axis: usize| {
            if at >> axis & 1 == 1 {
                max[axis]
            } else {
                min[axis]
            }
        };
        Point3::new(pick(0), pick(1), pick(2))
    };
    TriMesh::new(
        (0..8).map(corner).collect(),
        vec![
            0, 2, 1, 1, 2, 3, 4, 5, 6, 5, 7, 6, 0, 1, 4, 1, 5, 4, 2, 6, 3, 3, 6, 7, 0, 4, 2, 2, 4,
            6, 1, 3, 5, 3, 7, 5,
        ],
    )
}

fn unit() -> TriMesh {
    cuboid([0.0; 3], [1.0; 3])
}

/// An exact cylinder standing on the origin.
fn exact_cylinder(height: f64) -> ExactBody {
    use axiolid_model::{GeometryGraphBuilder, GeometryNode, SolidOperation};
    use axiolid_profile::{CircleProfile, Profile};
    let mut graph = GeometryGraphBuilder::new();
    let profile = graph
        .push(GeometryNode::Profile(Profile::Circle(CircleProfile {
            radius: 0.5,
            thickness: None,
        })))
        .unwrap();
    let solid = graph
        .push(GeometryNode::SolidOperation(SolidOperation::Extrusion {
            profile,
            direction: axiolid_core::Vec3::Z,
            depth: height,
        }))
        .unwrap();
    crate::exact_boundary::exact_boundary(&graph.finish(vec![solid]).unwrap(), solid)
        .unwrap()
        .into_body()
}

/// Every fact a host states about an object changes its digest, and the
/// digest of the whole set, and no other object's.
#[test]
#[allow(clippy::too_many_lines)] // One row a fact.
fn every_fact_about_an_object_changes_its_digest_alone() {
    let base = || {
        AxiolidGeometry::new()
            .with_tessellated_mesh(id("a"), unit(), 0.01)
            .with_mesh(id("b"), unit())
            .with_unmeasured(id("u"), "why")
            .with_unmeasured_enclosure(id("u"), unit(), None, None)
    };
    let bounds = |top: f64| VerticalExtentBounds {
        outer: (-0.001, top),
        inner: None,
    };
    let nudged = |axis: usize| {
        let mut max = [1.0; 3];
        max[axis] = f64::from_bits(1.0_f64.to_bits() + 1);
        max
    };
    let mut turned = unit();
    turned.indices.rotate_left(3);
    let whole = |set: &AxiolidGeometry| set.compose(&[id("b")]).unwrap();
    let mut changed: Vec<(&str, &str, AxiolidGeometry)> = vec![
        (
            "a coordinate's last bit",
            "a",
            base().with_tessellated_mesh(id("a"), cuboid([0.0; 3], nudged(1)), 0.01),
        ),
        (
            "the sign of a zero",
            "b",
            base().with_mesh(id("b"), cuboid([0.0, 0.0, -0.0], [1.0; 3])),
        ),
        (
            "the triangles' order",
            "a",
            base().with_tessellated_mesh(id("a"), turned, 0.01),
        ),
        ("fidelity", "a", base().with_mesh(id("a"), unit())),
        (
            "the deviation",
            "a",
            base().with_tessellated_mesh(id("a"), unit(), 0.02),
        ),
        ("a new object", "new", base().with_mesh(id("new"), unit())),
        ("no body", "b", base().with_no_body(id("b"))),
        ("unmeasured", "b", base().with_unmeasured(id("b"), "why")),
        (
            "why it is unmeasured",
            "u",
            base().with_unmeasured(id("u"), "another why"),
        ),
        ("no shape", "u", base().with_shapeless(id("u"), "why")),
        (
            "a bound",
            "u",
            base().with_unmeasured_bound(id("u"), [0.0; 3], [1.0; 3]),
        ),
        (
            "another enclosure",
            "u",
            base().with_unmeasured_enclosure(id("u"), unit(), Some(0.1), None),
        ),
        (
            "points reached",
            "u",
            base().with_unmeasured_points(id("u"), vec![[0.5; 3]]),
        ),
        (
            "certified elevations",
            "a",
            base().with_vertical_extent_bounds(id("a"), bounds(1.005)),
        ),
        (
            "an exact body",
            "a",
            base().with_exact_body(id("a"), exact_cylinder(1.0)),
        ),
        (
            "surely no exact body",
            "a",
            base().with_exact_bodies_settled(&BTreeSet::from([id("b")])),
        ),
        ("a group", "z", base().with_group(id("z"), [id("a")])),
        (
            "an undecided group",
            "z",
            base().with_undecided_group(id("z"), "why"),
        ),
        ("a void", "o", base().with_void(id("o"), unit())),
        (
            "a tessellated void",
            "o",
            base().with_tessellated_void(id("o"), unit(), 0.01),
        ),
        (
            "an unmeasured void",
            "o",
            base().with_unmeasured_void(id("o"), "why"),
        ),
        (
            "applied openings",
            "b",
            base().with_applied_openings(id("b"), vec![id("o")]),
        ),
        (
            "a whole's openings",
            "b",
            base().with_whole_openings(id("b"), vec![id("o")]),
        ),
        (
            "a body placed in plan alone",
            "u",
            base().with_plan_bodies(AxiolidGeometry::new().with_mesh(id("u"), unit())),
        ),
        (
            "left out",
            "b",
            base().with_left_out(BTreeSet::from([id("b")])),
        ),
        ("a whole", "w", {
            let set = base();
            let body = whole(&set);
            set.with_composed_body(id("w"), body)
        }),
    ];
    // Two sets built alike are alike, whatever order they were built in.
    let given = base();
    assert_eq!(given.digest_of_every(), base().digest_of_every());
    let objects = ["a", "b", "u", "new", "z", "o", "w"];
    for (what, about, set) in &changed {
        for object in objects {
            assert_eq!(
                set.digest_of(&id(object)) != given.digest_of(&id(object)),
                object == *about,
                "{what}: {object}"
            );
        }
        assert_ne!(set.digest_of_every(), given.digest_of_every(), "{what}");
    }
    // And told apart from one another.
    changed.push(("nothing", "a", base()));
    let digests: BTreeSet<ContentDigest> = changed
        .iter()
        .map(|(_, _, set)| set.digest_of_every())
        .collect();
    assert_eq!(digests.len(), changed.len());
}

/// An exact body's digest is the same however its hash maps order it, and
/// holds its shape, placement, perturbation and rounding.
#[test]
fn an_exact_bodys_digest_holds_its_whole_shape() {
    let digest = |body: ExactBody| {
        AxiolidGeometry::new()
            .with_exact_body(id("a"), body)
            .digest_of(&id("a"))
    };
    let given = digest(exact_cylinder(1.0));
    for _ in 0..8 {
        assert_eq!(digest(exact_cylinder(1.0)), given);
    }
    let brep = exact_cylinder(1.0).items()[0].clone();
    let others = [
        digest(exact_cylinder(1.0 + 1e-12)),
        digest(exact_cylinder(1.0).with_perturbation(1e-9)),
        digest(exact_cylinder(1.0).with_perturbation(0.0)),
        digest(exact_cylinder(1.0).with_rounding(1e-9)),
        digest(ExactBody::placed(
            vec![brep.clone()],
            Transform3::from_translation(axiolid_core::Vec3::new(1e-9, 0.0, 0.0)),
        )),
        digest(ExactBody::placed(
            vec![brep.clone(), brep],
            Transform3::IDENTITY,
        )),
    ];
    let told: BTreeSet<ContentDigest> = others.into_iter().chain([given]).collect();
    assert_eq!(told.len(), 7);
}

/// A clone changed after digesting is digested anew; the set it was cloned
/// from keeps its digests.
#[test]
fn a_changed_clone_never_keeps_an_earlier_digest() {
    let set = AxiolidGeometry::new().with_mesh(id("a"), unit());
    let (one, every) = (set.digest_of(&id("a")), set.digest_of_every());
    let moved = set
        .clone()
        .with_mesh(id("a"), cuboid([2.0; 3], [3.0; 3]))
        .with_mesh(id("b"), unit());
    assert_ne!(moved.digest_of(&id("a")), one);
    assert_ne!(moved.digest_of_every(), every);
    assert_eq!(set.digest_of(&id("a")), one);
}

/// A whole's digest is over its parts' names, whether the first to ask shows
/// objects by name or by number: another process asks in another order.
#[test]
fn a_wholes_digest_does_not_depend_on_who_asks_first() {
    let set = |ids: [&str; 3]| {
        let set = AxiolidGeometry::new()
            .with_mesh(id(ids[0]), unit())
            .with_mesh(id(ids[1]), cuboid([2.0; 3], [3.0; 3]));
        let body = set.compose(&[id(ids[0]), id(ids[1])]).unwrap();
        let names = ["one", "two", "whole"].map(|name| Some(name.to_owned()));
        let identities = Arc::new(Identities::new(ids.map(id).into_iter().zip(names)));
        let set = set
            .with_composed_body(id(ids[2]), body)
            .with_identities(Arc::clone(&identities));
        (set, identities)
    };
    let (plain, _) = set(["#1", "#2", "#3"]);
    let digests = (plain.digest_of(&id("#3")), plain.digest_of_every());
    let (asked_by_name, identities) = set(["#1", "#2", "#3"]);
    {
        let _named = naming(identities);
        assert_eq!(asked_by_name.digest_of(&id("#3")), digests.0);
        assert_eq!(asked_by_name.digest_of_every(), digests.1);
    }
    let (renumbered, _) = set(["#4", "#5", "#6"]);
    assert_eq!(renumbered.digest_of(&id("#6")), digests.0);
}

/// A service's state is its kind, its declarations and its frames.
#[test]
fn a_services_state_is_all_it_answers_from_beside_its_bodies() {
    let set = AxiolidGeometry::new().with_mesh(id("a"), unit());
    let framed = set.clone().with_local_origins(LocalOrigins::new([(
        source(),
        LocalOrigin::new([1000.0, 0.0]).unwrap(),
    )]));
    let other = SourceId::new("cad", "n").unwrap();
    let proximity = AxiolidProximityService::new(set.clone());
    let area = || AxiolidPlanAreaService::new(set.clone(), source());
    let space = || AxiolidSpaceService::new(set.clone(), source());
    let states = [
        MeasuredContent::state(&proximity),
        MeasuredContent::state(&proximity.measuring_voids()),
        MeasuredContent::state(&AxiolidProximityService::new(framed)),
        MeasuredContent::state(&AxiolidFreeSpaceService::new(set.clone(), source())),
        MeasuredContent::state(&AxiolidFreeSpaceService::new(set.clone(), other)),
        PlanAreaService::content(&area()).unwrap().state(),
        MeasuredContent::state(&area().with_opening_void(id("o"), unit())),
        MeasuredContent::state(&area().with_opening_void(id("o"), cuboid([0.0; 3], [2.0; 3]))),
        MeasuredContent::state(&area().with_unmeasured_opening_void(id("o"))),
        SpaceService::content(&space()).unwrap().state(),
    ];
    let told: BTreeSet<ContentDigest> = states.iter().copied().collect();
    assert_eq!(told.len(), states.len());
    // A declaration made after the state was read counts.
    let service = area();
    let before = MeasuredContent::state(&service);
    assert_ne!(
        MeasuredContent::state(&service.with_unmeasured_opening_void(id("o"))),
        before
    );
}

/// Only a measured body lies apart, by its extent grown by its deviation:
/// what a search may skip without reading more of it.
#[test]
fn only_a_measured_body_strictly_apart_is_apart() {
    let set = AxiolidGeometry::new()
        .with_mesh(id("exact"), unit())
        .with_tessellated_mesh(id("rounded"), unit(), 0.1)
        .with_tessellated_mesh(id("invalid"), unit(), f64::NAN)
        .with_mesh(id("bodiless"), unit())
        .with_no_body(id("bodiless"))
        .with_no_body(id("storey"))
        .with_unmeasured(id("unmeasured"), "why")
        .with_unmeasured_bound(id("unmeasured"), [0.0; 3], [1.0; 3]);
    let beside = |gap: f64| ([1.0 + gap, 0.0, 0.0], [5.0, 1.0, 1.0]);
    let above = ([0.0, 0.0, 9.0], [1.0, 1.0, 10.0]);
    let expected = [
        ("exact", beside(0.05), false, true),
        ("exact", beside(0.0), false, false),
        ("exact", above, false, true),
        ("exact", above, true, false),
        ("rounded", beside(0.05), false, false),
        ("rounded", beside(0.15), true, true),
        ("invalid", beside(1.0), false, false),
        ("bodiless", beside(1.0), false, false),
        // What has no body stands nowhere, least of all here.
        ("storey", beside(0.0), false, true),
        ("storey", ([0.0; 3], [1.0; 3]), true, true),
        ("unmeasured", beside(1.0), false, false),
        ("unknown", beside(1.0), false, false),
    ];
    for (name, region, plan, apart) in expected {
        let object = id(name);
        assert_eq!(set.lies_apart(&object, &region, plan), apart, "{name}");
        // Checked for a later revision by the same condition.
        assert_eq!(
            set.holds_apart(&Apart::new(object, region, plan)),
            apart,
            "{name}"
        );
        assert_eq!(
            set.is_apart_from_all(&id(name), &[(region, plan)]),
            apart,
            "{name}"
        );
    }
}

/// A reused answer asks its questions of the watch over the bodies a host
/// left out.
#[test]
fn a_question_asked_again_reaches_the_left_out() {
    let set = || {
        let set = AxiolidGeometry::new()
            .with_mesh(id("a"), unit())
            .with_left_out(BTreeSet::from([id("b")]));
        let watch = set.left_out().unwrap();
        watch.arm();
        (set, watch)
    };
    let (geometry, watch) = set();
    geometry.ask_again(Asked::Object(&id("a")));
    assert!(!watch.reached());
    geometry.ask_again(Asked::Object(&id("b")));
    assert!(watch.reached());
    let (geometry, watch) = set();
    geometry.ask_again(Asked::Every);
    assert!(watch.reached());
}

/// Every accessor of the geometry set that reads a fact notes the question
/// (#409, #410): one that did not would leave a kept measurement blind to a
/// change of what it read. Those that read no fact of an object, or are not
/// a measurement's, are named.
#[test]
fn every_accessor_notes_what_it_reads() {
    const SILENT: &[&str] = &[
        // Identity and state.
        "fmt",
        "origins",
        // The set of bodies placed in plan alone; `in_plan` notes.
        "plan_bodies",
        "describes",
        "local_origin",
        "left_out",
        // The left-out watch itself.
        "watch",
        "watch_all",
        "ask_boundary",
        // Read by `lies_apart`, which notes it, and by the digest.
        "occupied",
        "enclosing",
        // Read by the ways, which note what they found with `lies_apart`.
        "extent_unnoted",
        // Registering, as every `with_` method.
        "extent_bounds_tightened",
    ];
    let source = include_str!("../geometry.rs");
    let (mut name, mut body, mut checked) = ("", String::new(), Vec::new());
    let mut silent = Vec::new();
    for line in source.lines().chain(["    fn end("]) {
        let declares = line
            .trim_start()
            .trim_start_matches("pub(crate) ")
            .trim_start_matches("pub ")
            .strip_prefix("fn ");
        if let Some(declared) = declares.filter(|_| line.starts_with("    ")) {
            if body.contains("self.data.") && !name.starts_with("with_") {
                checked.push(name);
                let notes = ["self.ask", "revision::note_", "self.enclosure(object)"];
                if !notes.iter().any(|note| body.contains(note)) {
                    silent.push(name);
                }
            }
            name = declared.split(['(', '<']).next().unwrap();
            body.clear();
        }
        if !line.trim_start().starts_with("//") {
            body.push_str(line);
        }
    }
    assert!(
        checked.contains(&"mesh") && checked.len() > 25,
        "{checked:?}"
    );
    silent.retain(|name| !SILENT.contains(name));
    assert!(silent.is_empty(), "accessors noting nothing: {silent:?}");
}

/// What a host declares of an object to the space service is a fact about
/// it: its digest changes with it, no other object's does, and neither does
/// the state every answer rests on.
#[test]
fn a_space_services_declarations_are_facts_about_their_objects() {
    let set = AxiolidGeometry::new()
        .with_mesh(id("a"), unit())
        .with_mesh(id("b"), unit())
        .with_unmeasured(id("u"), "why");
    let service = || AxiolidSpaceService::new(set.clone(), source());
    let given = service();
    let changed = [
        ("a", service().with_space(id("a"))),
        ("a", service().with_slab(id("a"))),
        ("a", service().with_roof(id("a"))),
        ("a", service().with_storey(id("a"), id("s"))),
        ("a", service().with_storey(id("a"), id("t"))),
        ("u", service().with_slab(id("u"))),
        ("s", service().with_building(id("s"))),
    ];
    for (about, changed) in &changed {
        for object in ["a", "b", "u"] {
            assert_eq!(
                MeasuredContent::object(changed, &id(object))
                    != MeasuredContent::object(&given, &id(object)),
                object == *about,
                "{about}: {object}"
            );
        }
        assert_eq!(
            MeasuredContent::state(changed),
            MeasuredContent::state(&given)
        );
        assert_ne!(changed.every(), given.every());
        assert_ne!(changed.aspect("declared"), given.aspect("declared"));
        assert_eq!(
            changed.aspect("unmeasured") != given.aspect("unmeasured"),
            *about == "u"
        );
    }
    let told: BTreeSet<ContentDigest> = changed
        .iter()
        .map(|(_, changed)| changed.every())
        .chain([given.every()])
        .collect();
    assert_eq!(told.len(), changed.len() + 1);
}

/// A search of a region reads the bodies that may stand in it, and is told
/// of any other that later does.
#[test]
fn a_search_of_a_region_knows_every_body_that_may_stand_there() {
    let region = ([0.5, 0.5, 0.0], [3.0, 3.0, 1.0]);
    let set = AxiolidGeometry::new()
        .with_mesh(id("in"), unit())
        .with_mesh(id("above"), cuboid([1.0, 1.0, 8.0], [2.0, 2.0, 9.0]))
        .with_mesh(id("beside"), cuboid([3.05, 0.0, 0.0], [4.0, 1.0, 1.0]))
        .with_tessellated_mesh(id("nearly"), cuboid([3.05, 0.0, 0.0], [4.0, 1.0, 1.0]), 0.1)
        .with_tessellated_mesh(id("anywhere"), cuboid([9.0; 3], [10.0; 3]), f64::NAN)
        .with_no_body(id("storey"))
        .with_unmeasured(id("u"), "why");
    for (plan, found) in [
        (true, vec!["above", "anywhere", "in", "nearly"]),
        (false, vec!["anywhere", "in", "nearly"]),
    ] {
        let within: Vec<&str> = set
            .within(&region, plan)
            .into_iter()
            .map(|(object, _)| object.local_id.as_str())
            .collect();
        assert_eq!(within, found);
        let knowing = |missing: Option<&str>| {
            set.all_within(&region, plan, &|object| {
                missing != Some(object.local_id.as_str())
                    && found.contains(&object.local_id.as_str())
            })
        };
        assert!(knowing(None));
        for missing in &found {
            assert!(!knowing(Some(missing)));
        }
    }
}

/// Every declaration a host makes to a service beside its geometry changes
/// the state its answers rest on, whenever it is made.
#[test]
fn every_declaration_changes_a_services_state() {
    fn told<S: MeasuredContent>(what: &str, make: &dyn Fn() -> S, declare: &[&dyn Fn(S) -> S]) {
        let given = make().state();
        assert_eq!(given, make().state(), "{what}");
        let mut states = BTreeSet::from([given]);
        for (at, declare) in declare.iter().enumerate() {
            let service = make();
            // Read before the declaration: never what is answered after it.
            let _ = service.state();
            let declared = declare(service).state();
            assert!(states.insert(declared), "{what}: declaration {at}");
        }
    }
    let set = AxiolidGeometry::new().with_mesh(id("a"), unit());
    let two = || cuboid([0.0; 3], [2.0; 3]);
    told(
        "walkability",
        &|| AxiolidWalkabilityService::new(set.clone(), source()),
        &[
            &|s| s.with_volume(id("a")),
            &|s| s.with_opening_void(id("a"), unit()),
            &|s| s.with_opening_void(id("a"), two()),
            &|s| s.with_tessellated_opening_void(id("a"), unit()),
            &|s| s.with_unmeasured_opening_void(id("a"), "why"),
            &|s| s.with_clear_width(id("a"), 0.9),
            &|s| s.with_clear_width(id("a"), 0.8),
        ],
    );
    told(
        "metric routing",
        &|| AxiolidMetricRoutingService::new(set.clone(), source()),
        &[
            &|s| s.with_surface(id("a")),
            &|s| s.with_portal(id("a")),
            &|s| s.with_connector(id("a")),
            &|s| s.with_opening_void(id("a"), unit()),
            &|s| s.with_tessellated_opening_void(id("a"), unit()),
            &|s| s.with_unmeasured_opening_void(id("a"), "why"),
            &|s| s.with_clear_width(id("a"), 0.9),
        ],
    );
    told(
        "walking surfaces",
        &|| AxiolidWalkingSurfaceService::new(set.clone()),
        &[
            &|s| s.with_slab(id("a")),
            &|s| s.with_space(id("a")),
            &|s| s.with_stair(id("a")),
            &|s| s.with_storey(id("a"), 1.0),
            &|s| s.with_storey(id("a"), 2.0),
            &|s| s.with_storey_elevation(id("a"), id("s"), Ok(1.0)),
            &|s| s.with_storey_elevation(id("a"), id("s"), Err("why".into())),
        ],
    );
    told(
        "boundary coverage",
        &|| AxiolidBoundaryCoverageService::new(set.clone()),
        &[
            &|s| s.with_space(id("a")),
            &|s| s.with_boundary(id("a"), id("b"), None, unit()),
            &|s| s.with_boundary(id("a"), id("b"), Some(id("w")), unit()),
            &|s| s.with_tessellated_boundary(id("a"), id("b"), None, unit(), 0.1),
            &|s| s.with_unmeasured_boundary(id("a"), id("b"), None, "why"),
        ],
    );
    told(
        "facades",
        &|| AxiolidFacadeAreaService::new(set.clone()),
        &[&|s| s.with_space(id("a"))],
    );
    told(
        "guards",
        &|| AxiolidGuardService::new(set.clone(), source()),
        &[&|s| s.with_walking_surface(id("a"))],
    );
    told(
        "linear quantities",
        &|| AxiolidLinearQuantityService::new(set.clone()),
        &[
            &|s| s.with_opening_void(id("a"), unit()),
            &|s| s.with_tessellated_opening_void(id("a"), unit(), 0.1),
            &|s| s.with_unmeasured_opening_void(id("a")),
        ],
    );
}

/// What is only looked up by object is the same declaration whatever order
/// the ids have; what is gone through is not.
#[test]
fn a_map_looked_up_is_digested_without_its_order() {
    let declared = |ids: [&str; 2]| {
        let mut declared: Declared<BTreeMap<ObjectId, u32>> = Declared::default();
        for (object, value) in ids.into_iter().zip([1, 2]) {
            declared.insert(id(object), value);
        }
        declared
    };
    let named = |ids: [&str; 2]| {
        naming(Arc::new(Identities::new(
            ids.map(id)
                .into_iter()
                .zip(["one", "two"].map(|name| Some(name.to_owned()))),
        )))
    };
    let digests = |ids: [&str; 2]| {
        let _named = named(ids);
        (declared(ids).digest(), declared(ids).digest_looked_up())
    };
    let (gone_through, looked_up) = digests(["a", "b"]);
    assert_eq!(digests(["c", "d"]), (gone_through, looked_up));
    let turned = digests(["z", "y"]);
    assert_ne!(turned.0, gone_through);
    assert_eq!(turned.1, looked_up);
    let mut more = declared(["a", "b"]);
    more.insert(id("c"), 3);
    let _named = named(["a", "b"]);
    assert_ne!(more.digest_looked_up(), looked_up);
}
