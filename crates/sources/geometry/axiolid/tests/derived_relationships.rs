//! Relationships derived from real Axiolid geometry.
//!
//! Two rooms, `a` (x 0..4) and `b` (x 4.2..8), share a 0.2 m wall; an
//! external wall runs along x -0.2..0. Everything is 3 m high.

use std::sync::Arc;

use axiolid_core::Point3;
use axiolid_mesh::{TriMesh, TriangleMeshView};
use axioval_axiolid::{AxiolidDerivedRelationshipService, AxiolidGeometry};
use axioval_engine::{
    DerivedRelationshipServiceHandle, RelationshipQuery, RelationshipSelectionError,
    RelationshipSelectionRequest, SemanticRelationship, TraversalDirection,
};
use axioval_ir::{ObjectId, SourceId};

fn source() -> SourceId {
    SourceId::new("cad", "model").expect("valid source")
}

fn id(local: &str) -> ObjectId {
    ObjectId::new(source(), local).expect("valid id")
}

/// A closed, outward-oriented box.
fn cuboid(min: [f64; 3], max: [f64; 3]) -> TriMesh {
    let [x0, y0, z0] = min;
    let [x1, y1, z1] = max;
    let points = vec![
        Point3::new(x0, y0, z0),
        Point3::new(x1, y0, z0),
        Point3::new(x1, y1, z0),
        Point3::new(x0, y1, z0),
        Point3::new(x0, y0, z1),
        Point3::new(x1, y0, z1),
        Point3::new(x1, y1, z1),
        Point3::new(x0, y1, z1),
    ];
    let indices = vec![
        0, 2, 1, 0, 3, 2, // floor, facing down
        4, 5, 6, 4, 6, 7, // ceiling, facing up
        0, 1, 5, 0, 5, 4, // sides
        1, 2, 6, 1, 6, 5, //
        2, 3, 7, 2, 7, 6, //
        3, 0, 4, 3, 4, 7,
    ];
    TriMesh::new(points, indices)
}

fn rooms() -> AxiolidGeometry {
    AxiolidGeometry::new()
        .with_mesh(id("a"), cuboid([0.0, 0.0, 0.0], [4.0, 4.0, 3.0]))
        .with_mesh(id("b"), cuboid([4.2, 0.0, 0.0], [8.0, 4.0, 3.0]))
        // A chair in a, a cabinet in b, a lamp in the shared wall nearer a.
        .with_mesh(id("chair"), cuboid([0.5, 0.5, 0.0], [1.0, 1.0, 0.9]))
        .with_mesh(id("cabinet"), cuboid([6.0, 1.0, 0.0], [7.0, 1.5, 2.0]))
        .with_mesh(id("lamp"), cuboid([4.02, 2.0, 1.8], [4.08, 2.2, 2.0]))
        // An internal door in the shared wall, an external one in the facade.
        .with_mesh(id("door"), cuboid([4.05, 1.0, 0.0], [4.15, 1.9, 2.1]))
        .with_mesh(id("exit"), cuboid([-0.15, 1.0, 0.0], [-0.05, 1.9, 2.1]))
        .with_no_body(id("storey"))
}

fn service(geometry: AxiolidGeometry) -> AxiolidDerivedRelationshipService {
    AxiolidDerivedRelationshipService::new(geometry)
        .with_space(id("a"))
        .with_space(id("b"))
        .with_opening(id("door"))
        .with_opening(id("exit"))
}

fn handle(service: AxiolidDerivedRelationshipService) -> DerivedRelationshipServiceHandle {
    DerivedRelationshipServiceHandle::new(Arc::new(service))
}

fn request(
    anchor: &str,
    universe: &[&str],
    relationship: &str,
    direction: TraversalDirection,
    follow_chain: bool,
) -> RelationshipSelectionRequest {
    RelationshipSelectionRequest::try_new(
        id(anchor),
        universe.iter().map(|local| id(local)).collect(),
        RelationshipQuery::Related {
            relationship: SemanticRelationship::try_new(relationship).unwrap(),
            direction,
            follow_chain,
        },
    )
    .unwrap()
}

fn select(
    handle: &DerivedRelationshipServiceHandle,
    anchor: &str,
    universe: &[&str],
    relationship: &str,
    direction: TraversalDirection,
) -> Result<(Vec<String>, Vec<String>), RelationshipSelectionError> {
    let selection = handle.select(&request(anchor, universe, relationship, direction, false))?;
    Ok((
        selection
            .candidates()
            .iter()
            .map(|candidate| candidate.local_id.clone())
            .collect(),
        selection
            .evidence()
            .iter()
            .map(|item| item.locator.clone())
            .collect(),
    ))
}

const CONTAINED: &str = "axioval:derived.contained-in-space";
const ADJACENT: &str = "axioval:derived.adjacent-space";
const GROUP: &str = "axioval:derived.overlapping-group-space";
const COMPONENTS: &[&str] = &["chair", "cabinet", "lamp", "storey"];

#[test]
fn components_are_counted_in_the_space_that_contains_them() {
    let handle = handle(service(rooms()));
    let (in_a, evidence) = select(
        &handle,
        "a",
        COMPONENTS,
        CONTAINED,
        TraversalDirection::Backward,
    )
    .unwrap();
    assert_eq!(in_a, ["chair"]);
    assert!(
        evidence
            .iter()
            .all(|locator| locator.starts_with(CONTAINED)),
        "{evidence:?}"
    );
    assert!(
        evidence
            .iter()
            .any(|locator| locator.contains("/chair->cad:model/a:contains-point")),
        "{evidence:?}"
    );
    let (in_b, _) = select(
        &handle,
        "b",
        COMPONENTS,
        CONTAINED,
        TraversalDirection::Backward,
    )
    .unwrap();
    assert_eq!(in_b, ["cabinet"]);
    let (spaces, _) = select(
        &handle,
        "chair",
        &["a", "b"],
        CONTAINED,
        TraversalDirection::Forward,
    )
    .unwrap();
    assert_eq!(spaces, ["a"]);
}

#[test]
fn an_element_outside_every_space_goes_to_the_nearest_within_the_tolerances() {
    let handle = handle(service(rooms()));
    let (strict, evidence) = select(
        &handle,
        "lamp",
        &["a", "b"],
        CONTAINED,
        TraversalDirection::Forward,
    )
    .unwrap();
    assert!(strict.is_empty());
    assert!(
        evidence
            .iter()
            .any(|locator| locator.contains("in-no-space")),
        "{evidence:?}"
    );
    // 0.05 m from a in plan, 0.15 m from b.
    let near = "axioval:derived.contained-in-space;horizontal=0.1";
    let (spaces, evidence) = select(
        &handle,
        "lamp",
        &["a", "b"],
        near,
        TraversalDirection::Forward,
    )
    .unwrap();
    assert_eq!(spaces, ["a"]);
    assert!(
        evidence.iter().any(|locator| locator
            .starts_with("axioval:derived.contained-in-space;horizontal=0.1;vertical=0:")
            && locator.contains(":nearest")),
        "{evidence:?}"
    );
    let (in_a, _) = select(&handle, "a", COMPONENTS, near, TraversalDirection::Backward).unwrap();
    assert_eq!(in_a, ["chair", "lamp"]);
    let too_far = "axioval:derived.contained-in-space;horizontal=0.04";
    let (none, _) = select(
        &handle,
        "lamp",
        &["a", "b"],
        too_far,
        TraversalDirection::Forward,
    )
    .unwrap();
    assert!(none.is_empty());
}

#[test]
fn a_door_relates_to_the_two_spaces_it_connects_and_an_exit_to_one() {
    let handle = handle(service(rooms()));
    let (spaces, evidence) = select(
        &handle,
        "door",
        &["a", "b"],
        ADJACENT,
        TraversalDirection::Forward,
    )
    .unwrap();
    assert_eq!(spaces, ["a", "b"]);
    let sides: Vec<&String> = evidence
        .iter()
        .filter(|locator| locator.contains(":side="))
        .collect();
    assert_eq!(sides.len(), 2, "{evidence:?}");
    assert!(
        sides
            .iter()
            .any(|locator| locator.contains("/a:side=-(1.000000,0.000000)")),
        "{evidence:?}"
    );
    assert!(
        sides
            .iter()
            .any(|locator| locator.contains("/b:side=+(1.000000,0.000000)")),
        "{evidence:?}"
    );

    let (spaces, evidence) = select(
        &handle,
        "exit",
        &["a", "b"],
        ADJACENT,
        TraversalDirection::Forward,
    )
    .unwrap();
    assert_eq!(spaces, ["a"]);
    assert!(
        evidence
            .iter()
            .any(|locator| locator.contains("exit:side=-") && locator.contains(":outside")),
        "{evidence:?}"
    );

    let (doors_of_a, _) = select(
        &handle,
        "a",
        &["door", "exit", "chair"],
        ADJACENT,
        TraversalDirection::Backward,
    )
    .unwrap();
    assert_eq!(doors_of_a, ["door", "exit"]);
    // Too short a reach to cross from the leaf to either room.
    let short = "axioval:derived.adjacent-space;reach=0.01";
    let (none, _) = select(
        &handle,
        "door",
        &["a", "b"],
        short,
        TraversalDirection::Forward,
    )
    .unwrap();
    assert!(none.is_empty());
}

#[test]
fn a_space_belongs_to_the_larger_space_covering_it() {
    let geometry = rooms()
        .with_mesh(id("gross"), cuboid([0.0, 0.0, 0.0], [8.2, 4.0, 3.0]))
        .with_mesh(id("wing"), cuboid([-1.0, -1.0, 0.0], [20.0, 10.0, 3.0]))
        .with_mesh(id("upstairs"), cuboid([0.0, 0.0, 3.5], [4.0, 4.0, 6.0]));
    let handle = handle(
        service(geometry)
            .with_space(id("gross"))
            .with_space(id("wing"))
            .with_space(id("upstairs")),
    );
    let all = &["a", "b", "gross", "wing", "upstairs"];
    let ratio = "axioval:derived.overlapping-group-space;ratio=0.9";
    let (groups, evidence) = select(&handle, "a", all, ratio, TraversalDirection::Forward).unwrap();
    assert_eq!(groups, ["gross", "wing"]);
    assert!(
        evidence
            .iter()
            .any(|locator| locator.contains("covers=1.000000")),
        "{evidence:?}"
    );
    let (members, _) = select(&handle, "gross", all, GROUP, TraversalDirection::Backward).unwrap();
    assert_eq!(members, ["a", "b"]);
    // Upstairs lies 0.5 m above the gross space: close only with a tolerance.
    let (groups, _) = select(&handle, "upstairs", all, GROUP, TraversalDirection::Forward).unwrap();
    assert!(groups.is_empty());
    let (groups, _) = select(
        &handle,
        "upstairs",
        all,
        "axioval:derived.overlapping-group-space;vertical=0.5",
        TraversalDirection::Forward,
    )
    .unwrap();
    assert_eq!(groups, ["gross", "wing"]);
    // Transitively, a room reaches the wing through the gross space too.
    let chained = handle
        .select(&request(
            "wing",
            &["a", "b", "gross"],
            GROUP,
            TraversalDirection::Backward,
            true,
        ))
        .unwrap();
    assert_eq!(chained.candidates(), [id("a"), id("b"), id("gross")]);

    // A space enclosing both faces of a door is on neither side of it.
    let (spaces, _) = select(
        &handle,
        "door",
        &["a", "b", "gross", "wing"],
        ADJACENT,
        TraversalDirection::Forward,
    )
    .unwrap();
    assert_eq!(spaces, ["a", "b"]);
}

fn refusal(result: Result<(Vec<String>, Vec<String>), RelationshipSelectionError>) -> String {
    match result {
        Err(RelationshipSelectionError::Unavailable(message)) => message,
        other => panic!("expected a refusal, got {other:?}"),
    }
}

#[test]
fn unmeasured_bodies_boundaries_and_ties_refuse() {
    // An unmeasured or bodiless space could hold anything.
    let unmeasured =
        handle(service(rooms().with_unmeasured(id("c"), "no mesh")).with_space(id("c")));
    let message = refusal(select(
        &unmeasured,
        "a",
        COMPONENTS,
        CONTAINED,
        TraversalDirection::Backward,
    ));
    assert!(message.contains("was not measured"), "{message}");
    let bodiless = handle(service(rooms().with_no_body(id("c"))).with_space(id("c")));
    let message = refusal(select(
        &bodiless,
        "door",
        &["a", "b"],
        ADJACENT,
        TraversalDirection::Forward,
    ));
    assert!(message.contains("has no body"), "{message}");

    // An unmeasured component in the universe might be in the space.
    let component = handle(service(rooms().with_unmeasured(id("sofa"), "no mesh")));
    let message = refusal(select(
        &component,
        "a",
        &["chair", "sofa"],
        CONTAINED,
        TraversalDirection::Backward,
    ));
    assert!(message.contains("sofa"), "{message}");

    // A reference point on a space's boundary is neither in nor out.
    let on_boundary = handle(service(
        rooms().with_mesh(id("shelf"), cuboid([3.8, 3.0, 0.0], [4.2, 3.5, 2.0])),
    ));
    let message = refusal(select(
        &on_boundary,
        "shelf",
        &["a", "b"],
        CONTAINED,
        TraversalDirection::Forward,
    ));
    assert!(message.contains("boundary"), "{message}");

    // Equally near two spaces.
    let middle = handle(service(
        rooms().with_mesh(id("pipe"), cuboid([4.05, 3.0, 1.0], [4.15, 3.1, 1.2])),
    ));
    let message = refusal(select(
        &middle,
        "pipe",
        &["a", "b"],
        "axioval:derived.contained-in-space;horizontal=0.2",
        TraversalDirection::Forward,
    ));
    assert!(message.contains("equally near"), "{message}");
}

#[test]
fn tessellations_near_the_decision_and_shapeless_openings_refuse() {
    // The door's middle lies 0.5 mm from the end of room b's face.
    let curved_room = handle(service(rooms().with_tessellated_mesh(
        id("b"),
        cuboid([4.2, 1.4505, 0.0], [8.0, 4.0, 3.0]),
        0.001,
    )));
    let message = refusal(select(
        &curved_room,
        "door",
        &["a", "b"],
        ADJACENT,
        TraversalDirection::Forward,
    ));
    assert!(
        message.contains("is known within 0.001000 m") && message.contains("model/b"),
        "{message}"
    );
    // A door as thick as its deviation leaves open has no faces to tell.
    let curved_door = handle(service(rooms().with_tessellated_mesh(
        id("door"),
        cuboid([4.05, 1.0, 0.0], [4.15, 1.9, 2.1]),
        0.06,
    )));
    let message = refusal(select(
        &curved_door,
        "door",
        &["a", "b"],
        ADJACENT,
        TraversalDirection::Forward,
    ));
    assert!(message.contains("single direction"), "{message}");
    // A tessellation far from the question blocks nothing.
    let far = handle(
        service(rooms().with_tessellated_mesh(
            id("far"),
            cuboid([40.0, 0.0, 0.0], [44.0, 4.0, 3.0]),
            0.001,
        ))
        .with_space(id("far")),
    );
    let (spaces, _) = select(
        &far,
        "chair",
        &["a", "b"],
        CONTAINED,
        TraversalDirection::Forward,
    )
    .unwrap();
    assert_eq!(spaces, ["a"]);

    // A square opening has no single direction through it.
    let square = handle(service(
        rooms().with_mesh(id("door"), cuboid([4.0, 1.0, 0.0], [4.2, 1.2, 2.1])),
    ));
    let message = refusal(select(
        &square,
        "door",
        &["a", "b"],
        ADJACENT,
        TraversalDirection::Forward,
    ));
    assert!(message.contains("single direction"), "{message}");

    // Every refusal names the derivation it was asked for.
    assert!(
        message.starts_with("axioval:derived.adjacent-space;reach=1:"),
        "{message}"
    );
}

#[test]
fn a_bodiless_opening_is_probed_through_its_void() {
    let geometry = rooms().with_no_body(id("void"));
    let handle = handle(
        service(geometry).with_opening_void(id("void"), cuboid([4.0, 2.5, 0.0], [4.2, 3.4, 2.1])),
    );
    let (spaces, _) = select(
        &handle,
        "void",
        &["a", "b"],
        ADJACENT,
        TraversalDirection::Forward,
    )
    .unwrap();
    assert_eq!(spaces, ["a", "b"]);
}

/// #611: asked of what a relationship is not defined for, it says so; that
/// nothing is related would be a claim nothing was examined for.
#[test]
fn what_a_relationship_is_not_defined_for_is_refused_rather_than_unrelated() {
    use TraversalDirection::{Backward, Either, Forward};
    let handle = handle(service(rooms()));
    let across = "axioval:derived.adjacent-across";
    for (relationship, anchor, direction, why) in [
        (ADJACENT, "chair", Forward, "doors, windows and openings"),
        (ADJACENT, "chair", Either, "doors, windows and openings"),
        (ADJACENT, "door", Backward, "leads to spaces"),
        (CONTAINED, "a", Forward, "is a space itself"),
        (CONTAINED, "chair", Backward, "leads to spaces"),
        (across, "chair", Forward, "walls and slabs"),
        (GROUP, "chair", Forward, "leads from spaces"),
        ("axioval:derived.spans-level", "a", Backward, "storeys"),
    ] {
        let error =
            select(&handle, anchor, &["b", "cabinet"], relationship, direction).unwrap_err();
        let RelationshipSelectionError::NotDefined(message) = &error else {
            panic!("{relationship} of {anchor}: {error:?}");
        };
        assert!(
            message.contains(why) && message.contains(anchor),
            "{relationship} of {anchor}: {message}"
        );
    }
    // Where it is defined, that nothing is related is an answer.
    let (none, _) = select(&handle, "a", &["cabinet"], ADJACENT, Either).unwrap();
    assert!(none.is_empty());
}

const SPANS: &str = "axioval:derived.spans-level";

/// Storeys `eg` (0..3), `og` (3..6) and `dg` (6.., the highest) with a
/// two-storey atrium, an office on each lower storey, and a gallery rising
/// 0.5 m from `eg` into `og`.
fn storeys(atrium: AxiolidGeometry) -> AxiolidDerivedRelationshipService {
    let geometry = atrium
        .with_mesh(id("office"), cuboid([10.0, 0.0, 0.0], [14.0, 4.0, 3.0]))
        .with_mesh(id("upper"), cuboid([10.0, 0.0, 3.0], [14.0, 4.0, 6.0]))
        .with_mesh(id("gallery"), cuboid([20.0, 0.0, 0.0], [24.0, 4.0, 3.5]));
    ["atrium", "office", "upper", "gallery"]
        .into_iter()
        .fold(
            AxiolidDerivedRelationshipService::new(geometry),
            |service, space| service.with_space(id(space)),
        )
        .with_level(id("eg"), 0.0, Some(3.0))
        .with_level(id("og"), 3.0, Some(6.0))
        .with_level(id("dg"), 6.0, None)
}

const SPACES: &[&str] = &["atrium", "office", "upper", "gallery"];

#[test]
fn a_space_spans_every_level_it_rises_into_far_enough() {
    let handle = handle(storeys(
        AxiolidGeometry::new().with_mesh(id("atrium"), cuboid([0.0, 0.0, 0.0], [8.0, 8.0, 6.0])),
    ));
    let spanned = |space: &str| {
        select(
            &handle,
            space,
            &["eg", "og", "dg"],
            SPANS,
            TraversalDirection::Forward,
        )
        .unwrap()
        .0
    };
    assert_eq!(spanned("atrium"), ["eg", "og"]);
    assert_eq!(spanned("office"), ["eg"]);
    assert_eq!(spanned("upper"), ["og"]);
    // 0.5 m into `og` is less than the 1 m overlap.
    assert_eq!(spanned("gallery"), ["eg"]);
    let (reached, evidence) =
        select(&handle, "og", SPACES, SPANS, TraversalDirection::Backward).unwrap();
    assert_eq!(reached, ["atrium", "upper"]);
    assert!(
        evidence
            .iter()
            .any(|locator| locator.starts_with(&format!("{SPANS};overlap=1:"))),
        "{evidence:?}"
    );
    let loose = select(
        &handle,
        "og",
        SPACES,
        &format!("{SPANS};overlap=0.5"),
        TraversalDirection::Backward,
    )
    .unwrap()
    .0;
    assert_eq!(loose, ["atrium", "gallery", "upper"]);
}

#[test]
fn a_straddling_extent_or_an_unmeasured_level_refuses() {
    // A tessellated atrium reaching 1 m ± 1 mm into `og`.
    let handle_of = |service| handle(service);
    let straddling = handle_of(storeys(AxiolidGeometry::new().with_tessellated_mesh(
        id("atrium"),
        cuboid([0.0, 0.0, 0.0], [8.0, 8.0, 4.0]),
        0.001,
    )));
    assert!(matches!(
        select(
            &straddling,
            "og",
            SPACES,
            SPANS,
            TraversalDirection::Backward
        ),
        Err(RelationshipSelectionError::Unavailable(_))
    ));
    let unmeasured = handle_of(
        storeys(
            AxiolidGeometry::new()
                .with_mesh(id("atrium"), cuboid([0.0, 0.0, 0.0], [8.0, 8.0, 6.0])),
        )
        .with_unmeasured_level(id("zg"), "another storey shares its elevation"),
    );
    assert!(matches!(
        select(
            &unmeasured,
            "atrium",
            &["eg", "og"],
            SPANS,
            TraversalDirection::Forward
        ),
        Err(RelationshipSelectionError::Unavailable(_))
    ));
}

#[test]
fn storeys_sharing_an_elevation_refuse_only_the_spaces_that_may_reach_them() {
    // `ug` and `fg` share the band 0..3 (next elevation `og` at 3); the
    // spaces on `og` and above do not reach it.
    let build = |reason: &str| {
        let geometry = AxiolidGeometry::new()
            .with_mesh(id("cellar"), cuboid([0.0, 0.0, 0.0], [4.0, 4.0, 3.0]))
            .with_mesh(id("upper"), cuboid([10.0, 0.0, 3.0], [14.0, 4.0, 6.0]))
            .with_mesh(id("tall"), cuboid([20.0, 0.0, 1.5], [24.0, 4.0, 6.0]));
        handle(
            ["cellar", "upper", "tall"]
                .into_iter()
                .fold(
                    AxiolidDerivedRelationshipService::new(geometry),
                    |service, space| service.with_space(id(space)),
                )
                .with_shared_level(id("ug"), 0.0, Some(3.0), reason)
                .with_shared_level(id("fg"), 0.0, Some(3.0), reason)
                .with_level(id("og"), 3.0, Some(6.0)),
        )
    };
    let sharing = build("another storey shares its elevation");
    let levels = ["ug", "fg", "og"];
    // Away from the shared band: decided as before.
    let (upper, _) = select(
        &sharing,
        "upper",
        &levels,
        SPANS,
        TraversalDirection::Forward,
    )
    .unwrap();
    assert_eq!(upper, ["og"]);
    // 0.5 m into the band is under the overlap, as for a measured level.
    let brush_geometry =
        AxiolidGeometry::new().with_mesh(id("brush"), cuboid([0.0, 0.0, 2.5], [4.0, 4.0, 6.0]));
    let brushing = handle(
        AxiolidDerivedRelationshipService::new(brush_geometry)
            .with_space(id("brush"))
            .with_shared_level(id("ug"), 0.0, Some(3.0), "shared")
            .with_level(id("og"), 3.0, Some(6.0)),
    );
    let (brush, _) = select(
        &brushing,
        "brush",
        &["ug", "og"],
        SPANS,
        TraversalDirection::Forward,
    )
    .unwrap();
    assert_eq!(brush, ["og"]);
    // Within or reaching into it: undecided, with the cause named.
    for space in ["cellar", "tall"] {
        match select(&sharing, space, &levels, SPANS, TraversalDirection::Forward) {
            Err(RelationshipSelectionError::Unavailable(message)) => {
                assert!(
                    message.contains("another storey shares its elevation"),
                    "{message}"
                );
            }
            other => panic!("{space}: {other:?}"),
        }
    }
}

const INTERSECTS: &str = "axioval:derived.intersects";

/// A 0.3 m square beam `beam` 6 m along x; a duct `through` crossing it
/// along y, one `resting` on its top, one `apart` beside it, and a duct
/// `inside` wholly within it.
fn members() -> AxiolidGeometry {
    AxiolidGeometry::new()
        .with_mesh(id("beam"), cuboid([0.0, -0.15, 2.7], [6.0, 0.15, 3.0]))
        .with_mesh(id("through"), cuboid([2.9, -1.0, 2.8], [3.1, 1.0, 2.9]))
        .with_mesh(id("resting"), cuboid([4.0, -1.0, 3.0], [4.2, 1.0, 3.1]))
        .with_mesh(id("apart"), cuboid([1.0, 0.5, 2.8], [1.2, 1.5, 2.9]))
        .with_mesh(id("inside"), cuboid([5.0, -0.05, 2.8], [5.1, 0.05, 2.9]))
        .with_no_body(id("storey"))
}

const DUCTS: &[&str] = &["through", "resting", "apart", "inside", "storey"];

#[test]
fn a_duct_intersects_the_beam_it_passes_through_both_ways() {
    let handle = handle(AxiolidDerivedRelationshipService::new(members()));
    for direction in [
        TraversalDirection::Backward,
        TraversalDirection::Forward,
        TraversalDirection::Either,
    ] {
        let (reached, evidence) = select(&handle, "beam", DUCTS, INTERSECTS, direction).unwrap();
        assert_eq!(reached, ["inside", "through"], "{direction:?}");
        assert!(
            evidence
                .iter()
                .all(|locator| locator.starts_with(INTERSECTS)),
            "{evidence:?}"
        );
        assert!(
            evidence
                .iter()
                .any(|locator| locator.contains("/beam->cad:model/through:")
                    && locator.contains("penetration=")),
            "{evidence:?}"
        );
        assert!(
            evidence
                .iter()
                .any(|locator| locator.contains("5 candidate(s)")),
            "{evidence:?}"
        );
    }
    let (hosts, _) = select(
        &handle,
        "through",
        &["beam"],
        INTERSECTS,
        TraversalDirection::Forward,
    )
    .unwrap();
    assert_eq!(hosts, ["beam"]);
    // Resting on the beam is touching, not passing through.
    let (hosts, _) = select(
        &handle,
        "resting",
        &["beam"],
        INTERSECTS,
        TraversalDirection::Forward,
    )
    .unwrap();
    assert!(hosts.is_empty());
}

#[test]
fn an_unmeasured_or_nearly_touching_tessellated_body_refuses_intersects() {
    let unmeasured = handle(AxiolidDerivedRelationshipService::new(
        members().with_unmeasured(id("pipe"), "not meshed"),
    ));
    assert!(
        refusal(select(
            &unmeasured,
            "beam",
            &["through", "pipe"],
            INTERSECTS,
            TraversalDirection::Backward,
        ))
        .contains("not measured")
    );
    // A tessellated duct 0.5 mm above the beam, meshed to within 1 mm.
    let near = handle(AxiolidDerivedRelationshipService::new(
        members().with_tessellated_mesh(
            id("round"),
            cuboid([2.0, -1.0, 3.0005], [2.2, 1.0, 3.2]),
            0.001,
        ),
    ));
    assert!(
        refusal(select(
            &near,
            "beam",
            &["round"],
            INTERSECTS,
            TraversalDirection::Backward,
        ))
        .contains("undecided")
    );
    // Far from every candidate it is decided without measuring.
    let (reached, _) = select(
        &near,
        "apart",
        &["round", "beam"],
        INTERSECTS,
        TraversalDirection::Forward,
    )
    .unwrap();
    assert!(reached.is_empty());
    // It relates bodies, not groups.
    let shared = RelationshipSelectionRequest::try_new(
        id("beam"),
        vec![id("through")],
        RelationshipQuery::SharedGroup {
            relationship: SemanticRelationship::try_new(INTERSECTS).unwrap(),
        },
    )
    .unwrap();
    assert!(matches!(
        near.select(&shared),
        Err(RelationshipSelectionError::Unavailable(_))
    ));
}

/// A counter-clockwise profile in (x, z), its caps triangulated by `caps`,
/// extruded over y from `y0` to `y1`: a closed, outward mesh.
fn extruded(profile: &[[f64; 2]], caps: &[[u32; 3]], y0: f64, y1: f64) -> TriMesh {
    let n = u32::try_from(profile.len()).unwrap();
    let mut positions: Vec<Point3> = profile
        .iter()
        .map(|[x, z]| Point3::new(*x, y0, *z))
        .collect();
    positions.extend(profile.iter().map(|[x, z]| Point3::new(*x, y1, *z)));
    let mut indices = Vec::new();
    for [a, b, c] in caps {
        indices.extend([*a, *b, *c, a + n, c + n, b + n]);
    }
    for i in 0..n {
        let j = (i + 1) % n;
        indices.extend([i, j + n, j, i, i + n, j + n]);
    }
    TriMesh::new(positions, indices)
}

/// A layer 4 m long, 3 m high and 0.1 m thick with a door hole 1 m wide and
/// 2.1 m high already cut, and the opening box spanning x `x0..x1` through
/// it. The layer's vertex centroid lies in the hole.
fn layer_and_opening(x0: f64, x1: f64) -> (TriMesh, TriMesh) {
    let layer = extruded(
        &[
            [0.0, 0.0],
            [1.5, 0.0],
            [1.5, 2.1],
            [2.5, 2.1],
            [2.5, 0.0],
            [4.0, 0.0],
            [4.0, 3.0],
            [0.0, 3.0],
        ],
        &[
            [0, 1, 2],
            [0, 2, 7],
            [2, 3, 7],
            [3, 6, 7],
            [3, 4, 6],
            [4, 5, 6],
        ],
        -0.1,
        0.0,
    );
    let opening = extruded(
        &[[x0, 0.0], [x1, 0.0], [x1, 2.1], [x0, 2.1]],
        &[[0, 1, 2], [0, 2, 3]],
        -0.2,
        0.1,
    );
    (layer, opening)
}

/// An opening filling the hole already cut in a layer touches it and does
/// not intersect it, although the layer's centroid lies inside the opening;
/// reaching past the hole's edge, it intersects (#315).
#[test]
fn an_opening_filling_its_layers_hole_does_not_intersect_it() {
    let (layer, opening) = layer_and_opening(1.5, 2.5);
    let filling = handle(AxiolidDerivedRelationshipService::new(
        AxiolidGeometry::new()
            .with_mesh(id("layer"), layer)
            .with_mesh(id("opening"), opening),
    ));
    for (anchor, other) in [("layer", "opening"), ("opening", "layer")] {
        let (reached, evidence) = select(
            &filling,
            anchor,
            &[other],
            INTERSECTS,
            TraversalDirection::Forward,
        )
        .unwrap();
        assert!(reached.is_empty(), "{anchor}: {evidence:?}");
    }
    let (layer, opening) = layer_and_opening(1.45, 2.5);
    let overlapping = handle(AxiolidDerivedRelationshipService::new(
        AxiolidGeometry::new()
            .with_mesh(id("layer"), layer)
            .with_mesh(id("opening"), opening),
    ));
    let (reached, evidence) = select(
        &overlapping,
        "layer",
        &["opening"],
        INTERSECTS,
        TraversalDirection::Forward,
    )
    .unwrap();
    assert_eq!(reached, ["opening"]);
    assert!(
        evidence
            .iter()
            .any(|locator| locator.contains("penetration=0.050000")),
        "{evidence:?}"
    );
}

/// A box missing its ceiling: an open surface, never a closed solid.
fn open_box(min: [f64; 3], max: [f64; 3]) -> TriMesh {
    let closed = cuboid(min, max);
    let points = (0..closed.position_count())
        .map(|index| closed.position(index))
        .collect();
    let mut indices = Vec::new();
    for (triangle, corners) in closed.indices.chunks(3).enumerate() {
        if triangle != 2 && triangle != 3 {
            indices.extend_from_slice(corners);
        }
    }
    TriMesh::new(points, indices)
}

/// Rooms `a` and `b` as above, a far open-plan `hall` whose mesh is open,
/// and objects in `a`, beside `hall` and inside it (#478).
fn rooms_and_open_hall() -> AxiolidDerivedRelationshipService {
    let geometry = rooms()
        .with_mesh(id("hall"), open_box([50.0, 0.0, 0.0], [54.0, 4.0, 3.0]))
        .with_mesh(id("far"), cuboid([100.0, 0.0, 0.0], [101.0, 1.0, 1.0]))
        .with_mesh(id("in-hall"), cuboid([51.0, 1.0, 0.0], [52.0, 2.0, 1.0]))
        .with_mesh(id("hall-door"), cuboid([53.9, 1.0, 0.0], [54.1, 1.9, 2.1]));
    service(geometry)
        .with_space(id("hall"))
        .with_opening(id("hall-door"))
}

/// One space that is not a closed solid no longer refuses every read: an
/// object or opening that cannot meet it is decided from the other spaces,
/// and one that may meet it is refused, naming it (#478).
#[test]
fn an_open_space_refuses_only_the_reads_it_may_take_part_in() {
    let handle = handle(rooms_and_open_hall());
    let objects = [
        "chair",
        "far",
        "in-hall",
        "door",
        "hall-door",
        "a",
        "b",
        "hall",
    ];
    let (chair, _) = select(
        &handle,
        "chair",
        &objects,
        CONTAINED,
        TraversalDirection::Forward,
    )
    .expect("the chair is far from the open space");
    assert_eq!(chair, ["a"]);
    let (far, evidence) = select(
        &handle,
        "far",
        &objects,
        CONTAINED,
        TraversalDirection::Forward,
    )
    .expect("an object far from every space lies in none");
    assert!(far.is_empty());
    assert!(evidence.iter().any(|item| item.contains("in-no-space")));
    let (door, _) = select(
        &handle,
        "door",
        &objects,
        ADJACENT,
        TraversalDirection::Forward,
    )
    .expect("the door is far from the open space");
    assert_eq!(door, ["a", "b"]);
    for (subject, relationship) in [("in-hall", CONTAINED), ("hall-door", ADJACENT)] {
        match select(
            &handle,
            subject,
            &objects,
            relationship,
            TraversalDirection::Forward,
        ) {
            Err(RelationshipSelectionError::Unavailable(message)) => assert!(
                message.contains("space cad:model:hall is not a closed solid")
                    || message.contains("hall is not a closed solid"),
                "{subject}: {message}"
            ),
            other => panic!("{subject} may lie in the open hall, got {other:?}"),
        }
    }
    // Walking backward from a space asks every subject of the universe.
    assert!(
        select(
            &handle,
            "a",
            &objects,
            CONTAINED,
            TraversalDirection::Backward
        )
        .is_err(),
        "the universe holds an object that may lie in the open hall"
    );
    let (in_a, _) = select(
        &handle,
        "a",
        &["chair", "far", "door"],
        CONTAINED,
        TraversalDirection::Backward,
    )
    .expect("none of these can lie in the open hall");
    assert_eq!(in_a, ["chair"]);
}

/// A space with no mesh at all may be anywhere, so it refuses every read.
#[test]
fn a_space_without_a_mesh_refuses_every_read() {
    let handle = handle(service(rooms()).with_space(id("ghost")));
    assert!(matches!(
        select(&handle, "chair", COMPONENTS, CONTAINED, TraversalDirection::Forward),
        Err(RelationshipSelectionError::Unavailable(message)) if message.contains("ghost")
    ));
}

/// engine#507: an unmeasured body bounded away from an object shares
/// nothing with it; one whose bound may reach it is named.
#[test]
fn an_unmeasured_body_bounded_apart_shares_nothing() {
    let with = |bounds: Vec<([f64; 3], [f64; 3])>| {
        handle(AxiolidDerivedRelationshipService::new(
            members()
                .with_unmeasured(id("pipe"), "curved")
                .with_unmeasured_bounds(id("pipe"), bounds),
        ))
    };
    let ask = |handle: &DerivedRelationshipServiceHandle, anchor: &str, universe: &[&str]| {
        select(
            handle,
            anchor,
            universe,
            INTERSECTS,
            TraversalDirection::Backward,
        )
    };
    // In two parts on either side of the beam, the box around both holding
    // the beam.
    let apart = with(vec![
        ([0.0, -3.0, 2.0], [6.0, -2.0, 3.0]),
        ([0.0, 2.0, 2.0], [6.0, 3.0, 3.0]),
    ]);
    let (reached, _) = ask(&apart, "beam", &["through", "pipe"]).unwrap();
    assert_eq!(reached, ["through"]);
    // Asked from the unmeasured body too, and of a bodiless one.
    let (reached, _) = ask(&apart, "pipe", &["beam", "storey"]).unwrap();
    assert!(reached.is_empty());
    // Within reach, or touching, it may share volume with the beam alone.
    for bottom in [2.9, 3.0] {
        let near = with(vec![([0.0, -0.1, bottom], [0.5, 0.1, 3.5])]);
        let why = refusal(ask(&near, "beam", &["pipe"]));
        assert!(why.contains(&id("pipe").to_string()), "{why}");
        let (reached, _) = ask(&near, "apart", &["pipe", "beam"]).unwrap();
        assert!(reached.is_empty());
    }
    // Two unmeasured bodies are apart where their bounds are.
    let two = |min: [f64; 3], max: [f64; 3]| {
        handle(AxiolidDerivedRelationshipService::new(
            members()
                .with_unmeasured(id("pipe"), "curved")
                .with_unmeasured_bound(id("pipe"), [0.0; 3], [1.0; 3])
                .with_unmeasured(id("cable"), "curved")
                .with_unmeasured_bound(id("cable"), min, max),
        ))
    };
    assert!(ask(&two([2.0; 3], [3.0; 3]), "pipe", &["cable"]).is_ok());
    assert!(ask(&two([0.5; 3], [3.0; 3]), "pipe", &["cable"]).is_err());
}

/// engine#507: over many pairs, turned and far from the origin, whatever is
/// decided beside a bounded unmeasured body is what is measured with it.
#[test]
fn decided_intersections_agree_with_the_measured_bodies() {
    let mut state = 507_u64;
    let mut draw = |low: f64, high: f64| {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        let share = f64::from(u32::try_from(state >> 33).unwrap()) / f64::from(1_u32 << 31);
        low + (high - low) * share
    };
    let half = 0.75_f64.sqrt();
    let (mut decided, mut refused, mut shared) = (0, 0, 0);
    for round in 0..4_000 {
        let (cos, sin) = [(1.0, 0.0), (half, 0.5), (0.6, 0.8)][round % 3];
        let origin = [[0.0, 0.0], [600_000.0, 5_600_000.0]][round % 2];
        let mut placed = |flush: bool| {
            let size = [draw(0.1, 2.0), draw(0.1, 2.0), draw(0.1, 2.0)];
            let min = if flush {
                [1.0, draw(-1.0, 1.0), draw(-1.0, 1.0)]
            } else {
                [draw(-2.0, 2.0), draw(-2.0, 2.0), draw(-2.0, 2.0)]
            };
            let mut mesh = cuboid(min, std::array::from_fn(|axis| min[axis] + size[axis]));
            for point in &mut mesh.positions {
                *point = Point3::new(
                    point.x * cos - point.y * sin + origin[0],
                    point.x * sin + point.y * cos + origin[1],
                    point.z,
                );
            }
            mesh
        };
        let (one, body) = (placed(false), placed(round % 5 == 0));
        let bound = |sign: f64| -> [f64; 3] {
            std::array::from_fn(|axis| {
                sign * body
                    .positions
                    .iter()
                    .map(|point| sign * point.to_array()[axis])
                    .fold(f64::NEG_INFINITY, f64::max)
            })
        };
        let base = AxiolidGeometry::new().with_mesh(id("one"), one);
        let unmeasured = base
            .clone()
            .with_unmeasured(id("body"), "refused")
            .with_unmeasured_bound(id("body"), bound(-1.0), bound(1.0));
        let ask = |geometry: AxiolidGeometry| {
            select(
                &handle(AxiolidDerivedRelationshipService::new(geometry)),
                "one",
                &["body"],
                INTERSECTS,
                TraversalDirection::Forward,
            )
            .map(|(reached, _)| reached)
        };
        let truth = ask(base.with_mesh(id("body"), body)).unwrap();
        shared += truth.len();
        match ask(unmeasured) {
            Ok(reached) => {
                decided += 1;
                assert_eq!(reached, truth, "round {round}");
            }
            Err(error) => {
                refused += 1;
                assert!(error.to_string().contains(&id("body").to_string()));
            }
        }
    }
    assert!(
        decided > 2_000 && refused > 300 && shared > 200,
        "{decided} {refused} {shared}"
    );
}
