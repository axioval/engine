//! Reading `CityJSON` files: what is taken from them, what is refused.
#![allow(missing_docs)]

use std::fmt::Write as _;
use std::path::Path;

use axioval_city::{
    ATTRIBUTES, CHILDREN, CITY_TYPE_SYSTEM, CityModel, CityRole, LodChoice, Unshaped,
};
use axioval_cityjson::{CityJsonError, import_city_json_session, is_city_json, read_city_json};
use axioval_engine::{
    CoordinateSystemServiceHandle, EvidenceSession, NameMatch, PropertyEnumerationRequest,
    PropertyRequest, PropertyResolution, PropertyResolutionServiceHandle, RelationshipKind,
    RelationshipQuery, RelationshipSelectionRequest, RelationshipSelectionServiceHandle,
    SemanticRelationship, SourceIntegrityServiceHandle, TraversalDirection, TypeHierarchyError,
    TypeHierarchyServiceHandle,
};
use axioval_ir::{ObjectId, PropertyValue, SourceId};
use serde_json::{Value, json};

/// The two complete objects of the specification (CC0 1.0,
/// <https://github.com/cityjson/specs>, version 2.0.2, "`CityJSON` Object").
const MINIMAL: &str = r#"{
  "type": "CityJSON",
  "version": "2.0",
  "transform": {
    "scale": [1.0, 1.0, 1.0],
    "translate": [0.0, 0.0, 0.0]
  },
  "CityObjects": {},
  "vertices": []
}"#;
const EMPTY: &str = r#"{
  "type": "CityJSON",
  "version": "2.0",
  "extensions": {},
  "transform": {
    "scale": [1.0, 1.0, 1.0],
    "translate": [0.0, 0.0, 0.0]
  },
  "metadata": {},
  "CityObjects": {},
  "vertices": [],
  "appearance": {},
  "geometry-templates": {}
}"#;

/// A file of `objects` over a unit cube's corners scaled by 10 m, and a
/// ninth vertex off it.
fn file(objects: &Value) -> Value {
    json!({
        "type": "CityJSON", "version": "2.0",
        "transform": {"scale": [0.001, 0.001, 0.001],
                      "translate": [565_000.25, 5_930_000.5, 7.0]},
        "metadata": {"referenceSystem": "https://www.opengis.net/def/crs/EPSG/0/7415"},
        "CityObjects": objects,
        "vertices": [[0, 0, 0], [10000, 0, 0], [10000, 10000, 0], [0, 10000, 0],
                     [0, 0, 10000], [10000, 0, 10000], [10000, 10000, 10000], [0, 10000, 10000],
                     [5000, 5000, 5000]],
    })
}

/// The cube's faces, wound outwards.
fn cube() -> Value {
    json!([
        [[0, 3, 2, 1]],
        [[4, 5, 6, 7]],
        [[0, 1, 5, 4]],
        [[1, 2, 6, 5]],
        [[2, 3, 7, 6]],
        [[3, 0, 4, 7]]
    ])
}

fn solid(lod: &str) -> Value {
    json!({"type": "Solid", "lod": lod, "boundaries": [cube()]})
}

fn read(value: &Value) -> Result<CityModel, CityJsonError> {
    read_city_json(value.to_string().as_bytes())
}

fn refused(value: &Value) -> String {
    read(value).unwrap_err().to_string()
}

#[test]
fn the_specifications_complete_objects_are_read() {
    for text in [MINIMAL, EMPTY] {
        let city = read_city_json(text.as_bytes()).unwrap();
        assert_eq!((city.format().version, city.objects().count()), ("2.0", 0));
        assert_eq!(city.reference_system(), None);
        import_city_json_session("empty.city.json", text.as_bytes()).unwrap();
        // Version 1.1 writes both alike.
        read_city_json(text.replace("\"2.0\"", "\"1.1\"").as_bytes()).unwrap();
    }
    assert!(is_city_json(MINIMAL.as_bytes()) && is_city_json(b"\xef\xbb\xbf \n{}"));
    assert!(!is_city_json(b"ISO-10303-21;") && !is_city_json(b"<ifcXML/>") && !is_city_json(b""));
}

#[test]
fn a_file_of_another_kind_or_version_is_refused_by_name() {
    let with = |key: &str, value: Value| {
        let mut file = file(&json!({}));
        file[key] = value;
        refused(&file)
    };
    assert!(with("type", json!("CityJSONFeature")).contains("`CityJSONFeature`"));
    assert!(with("version", json!("1.0")).contains("version 1.0 is not read"));
    assert!(with("version", json!("3.0")).contains("version 3.0 is not read"));
    assert!(refused(&json!({"asset": {}})).contains("no `type`"));
    assert!(refused(&json!([1])).contains("malformed"));
    // A sequence of features is several JSON texts.
    let lines = format!(
        "{}\n{}",
        file(&json!({})),
        json!({"type": "CityJSONFeature"})
    );
    assert!(matches!(
        read_city_json(lines.as_bytes()),
        Err(CityJsonError::Malformed(_))
    ));
}

#[test]
fn a_malformed_file_is_refused_where_it_is_wrong() {
    let building = |geometry: Value| {
        refused(&file(
            &json!({"B": {"type": "Building", "geometry": [geometry]}}),
        ))
    };
    let surface = |boundaries: Value| {
        building(json!({"type": "MultiSurface", "lod": "2", "boundaries": boundaries}))
    };
    for (message, expected) in [
        (
            surface(json!([[[0, 1, 9]]])),
            "geometry 0 of `B`: it names the vertex 9, but there are 9",
        ),
        (surface(json!([[[0, 1, -2]]])), "expected a vertex index"),
        (surface(json!([[[0, 1, 1.5]]])), "expected a vertex index"),
        (
            surface(json!([[[0, 1, 5_000_000_000_u64]]])),
            "out of range",
        ),
        (surface(json!([[[0, 1]]])), "2 vertices, fewer than three"),
        (surface(json!([[]])), "no outer ring"),
        (surface(json!([[0, 1, 2]])), "where a ring is expected"),
        (surface(json!([[[[0, 1, 2]]]])), "nested too deeply"),
        (
            building(json!({"type": "Solid", "boundaries": [cube()]})),
            "no level of detail",
        ),
        (
            building(json!({"type": "Solid", "lod": "two", "boundaries": [cube()]})),
            "`two`",
        ),
        (
            building(json!({"type": "Sphere", "lod": "2", "boundaries": []})),
            "`Sphere`",
        ),
        (
            building(
                json!({"type": "GeometryInstance", "template": 0, "boundaries": [0],
                         "transformationMatrix": vec![0.0; 16]}),
            ),
            "no template",
        ),
    ] {
        assert!(message.contains(expected), "{expected}: {message}");
    }
    let mut odd = file(&json!({}));
    odd["transform"]["scale"][1] = json!(0.0);
    assert!(refused(&odd).contains("scales axis 1 by 0"));
    let mut odd = file(&json!({}));
    odd["vertices"][0] = json!([0.5, 0, 0]);
    assert!(refused(&odd).contains("malformed"));
    // Nested past any depth a reader's stack holds.
    let deep = "[".repeat(100_000);
    let text = file(&json!({})).to_string().replace(
        "\"CityObjects\":{}",
        &format!("\"CityObjects\":{{\"B\":{{\"type\":\"Building\",\"attributes\":{{\"a\":{deep}"),
    );
    assert!(matches!(
        read_city_json(text.as_bytes()),
        Err(CityJsonError::Malformed(_))
    ));
}

#[test]
fn an_id_or_key_stated_twice_is_refused() {
    let text = |objects: &str| {
        file(&json!({})).to_string().replace(
            "\"CityObjects\":{}",
            &format!("\"CityObjects\":{{{objects}}}"),
        )
    };
    let refused = |objects: &str| {
        read_city_json(text(objects).as_bytes())
            .unwrap_err()
            .to_string()
    };
    let twice = refused(r#""B":{"type":"Building"},"B":{"type":"LandUse"}"#);
    assert!(
        twice.contains("two city objects have the id `B`"),
        "{twice}"
    );
    let twice = refused(r#""B":{"type":"Building","attributes":{"h":1,"h":2}}"#);
    assert!(twice.contains("the key `h` is stated twice"), "{twice}");
    let twice = refused(r#""B":{"type":"Building","type":"LandUse"}"#);
    assert!(twice.contains("duplicate field `type`"), "{twice}");
}

#[test]
fn a_family_names_objects_and_never_leads_back() {
    let dangling = refused(&file(
        &json!({"B": {"type": "Building", "children": ["P"]}}),
    ));
    assert!(
        dangling.contains("`B` names the child `P`, no city object"),
        "{dangling}"
    );
    let dangling = refused(&file(
        &json!({"P": {"type": "BuildingPart", "parents": ["B"]}}),
    ));
    assert!(dangling.contains("`P` names the parent `B`"), "{dangling}");
    let cycle = refused(&file(&json!({
        "A": {"type": "CityObjectGroup", "children": ["B"]},
        "B": {"type": "CityObjectGroup", "children": ["C"]},
        "C": {"type": "CityObjectGroup", "children": ["B", "D"]},
        "D": {"type": "Building"},
    })));
    assert!(
        cycle.contains("is its own ancestor") && !cycle.contains("`D`"),
        "{cycle}"
    );
    let own = refused(&file(
        &json!({"A": {"type": "CityObjectGroup", "children": ["A"]}}),
    ));
    assert!(own.contains("`A` is its own ancestor"), "{own}");
}

/// A chain as long as a file can hold is walked without recursion.
#[test]
fn a_long_chain_of_groups_is_read() {
    let mut objects = String::new();
    for index in 0..200_000 {
        let _ = write!(
            objects,
            "\"g{index}\":{{\"type\":\"CityObjectGroup\",\"children\":[\"g{}\"]}},",
            index + 1
        );
    }
    objects.push_str(r#""g200000":{"type":"Building"}"#);
    let text = file(&json!({})).to_string().replace(
        "\"CityObjects\":{}",
        &format!("\"CityObjects\":{{{objects}}}"),
    );
    assert_eq!(
        read_city_json(text.as_bytes()).unwrap().objects().count(),
        200_001
    );
}

#[test]
#[allow(clippy::float_cmp)] // The transform is exact, rounded once.
fn a_shape_is_the_level_chosen_with_exact_coordinates() {
    let city = read(&file(&json!({"B": {"type": "Building", "geometry": [
        solid("1.2"), solid("2.2"),
        {"type": "MultiSurface", "lod": "2.0", "boundaries": [[[0, 1, 2, 3]]]},
        {"type": "MultiSurface", "lod": "0", "boundaries": [[[0, 1, 2, 3]]]},
        {"type": "MultiPoint", "lod": "3", "boundaries": [0]},
    ]}})))
    .unwrap();
    let lod = |choice: &str| {
        city.shape("B", LodChoice::parse(choice).unwrap(), [0.0; 3])
            .map(|shape| shape.lod.to_string())
    };
    let highest = city
        .shape("B", LodChoice::Highest, [565_000.0, 5_930_000.0, 0.0])
        .unwrap();
    assert_eq!(highest.lod.to_string(), "2.2");
    assert_eq!(highest.pieces.len(), 1);
    assert!(highest.pieces[0].solid);
    // Vertex 3, the second of the first face.
    assert_eq!(highest.pieces[0].positions[1], [0.25, 10.5, 7.0]);
    assert_eq!(lod("2").unwrap(), "2.2");
    assert_eq!(lod("2.0").unwrap(), "2");
    assert_eq!(lod("1").unwrap(), "1.2");
    assert!(matches!(lod("3"), Err(Unshaped::OtherLod(why)) if why.contains("1.2, 2, 2.2")));
    assert!(matches!(lod("0"), Err(Unshaped::OtherLod(_))));
    assert_eq!(LodChoice::parse("2.22"), None);
    assert_eq!(LodChoice::parse(""), None);
}

#[test]
fn repeated_vertices_are_one_position_and_holes_stay_holes() {
    let mut value = file(&json!({"B": {"type": "Building", "geometry": [
        {"type": "MultiSurface", "lod": "2", "boundaries": [
            [[0, 1, 1, 2, 3, 9], [8, 4, 5]], [[9, 1, 5, 4]]]}]}}));
    value["vertices"]
        .as_array_mut()
        .unwrap()
        .push(json!([0, 0, 0]));
    let shape = read(&value)
        .unwrap()
        .shape("B", LodChoice::Highest, [0.0; 3])
        .unwrap();
    let piece = &shape.pieces[0];
    assert!(!piece.solid);
    assert_eq!(piece.polygons[0].outer, [0, 1, 2, 3]);
    assert_eq!(piece.polygons[0].holes, [vec![4, 5, 6]]);
    // The second face starts at the first one's corner.
    assert_eq!(piece.polygons[1].outer, [0, 1, 6, 5]);
    // A face collapsed to an edge of another takes nothing with it, one
    // collapsed to a line of its own would.
    value["CityObjects"]["B"]["geometry"][0]["boundaries"] =
        json!([[[0, 1, 9]], [[0, 1, 2, 3], [4, 4, 5]]]);
    let shape = read(&value)
        .unwrap()
        .shape("B", LodChoice::Highest, [0.0; 3])
        .unwrap();
    assert_eq!(shape.pieces[0].polygons.len(), 1);
    assert_eq!(shape.pieces[0].polygons[0].holes.len(), 0);
    value["CityObjects"]["B"]["geometry"][0]["boundaries"] = json!([[[0, 1, 9]]]);
    assert!(matches!(
        read(&value)
            .unwrap()
            .shape("B", LodChoice::Highest, [0.0; 3]),
        Err(Unshaped::Unreadable(_))
    ));
}

#[test]
fn an_instance_places_its_template_at_its_reference_point() {
    let mut value = file(
        &json!({"T": {"type": "SolitaryVegetationObject", "geometry": [
        {"type": "GeometryInstance", "template": 0, "boundaries": [1],
         "transformationMatrix": [2.0, 0.0, 0.0, 1.0, 0.0, 2.0, 0.0, 0.0,
                                  0.0, 0.0, 2.0, 0.0, 0.0, 0.0, 0.0, 1.0]}]}}),
    );
    value["geometry-templates"] = json!({
        "templates": [{"type": "MultiSurface", "lod": "2", "boundaries": [[[0, 1, 2]]]}],
        "vertices-templates": [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.5]],
    });
    let shape = read(&value)
        .unwrap()
        .shape("T", LodChoice::Highest, [565_000.0, 5_930_000.0, 0.0])
        .unwrap();
    assert_eq!(
        shape.pieces[0].positions,
        [[11.25, 0.5, 7.0], [13.25, 0.5, 7.0], [11.25, 0.5, 10.0]]
    );
    value["CityObjects"]["T"]["geometry"][0]["transformationMatrix"][12] = json!(0.1);
    assert!(refused(&value).contains("not affine"));
}

#[test]
fn an_object_without_a_body_says_why() {
    let city = read(&file(&json!({
        "none": {"type": "Building"},
        "foot": {"type": "Building", "geometry": [
            {"type": "MultiSurface", "lod": "0.1", "boundaries": [[[0, 1, 2]]]}]},
        "land": {"type": "LandUse", "geometry": [
            {"type": "MultiSurface", "lod": "0", "boundaries": [[[0, 1, 2]]]}]},
        "lamp": {"type": "CityFurniture", "geometry": [
            {"type": "MultiPoint", "lod": "1", "boundaries": [0]}]},
    })))
    .unwrap();
    let why = |id: &str| match city.shape(id, LodChoice::Highest, [0.0; 3]) {
        Err(Unshaped::NoBody(why)) => why,
        other => panic!("{other:?}"),
    };
    assert!(why("none").contains("no geometry"));
    assert!(why("foot").contains("only its footprint"));
    assert!(why("lamp").contains("points or lines"));
    assert!(city.shape("land", LodChoice::Highest, [0.0; 3]).is_ok());
    assert_eq!(city.role("land"), Some(CityRole::Land));
}

fn source() -> SourceId {
    SourceId::new("cityjson", "a.city.json").unwrap()
}

fn id(local: &str) -> ObjectId {
    ObjectId::new(source(), local).unwrap()
}

fn session() -> EvidenceSession {
    let mut value = file(&json!({
        "B": {"type": "Building", "children": ["P", "R"], "attributes": {
            "roofType": "gable", "storeys": 3, "height": 9.5, "listed": false, "note": null,
            "uses": ["shop", "flat"], "parcel": {"value": 437, "uom": "m2"},
            "odd": ["a", ["b"]]}},
        "P": {"type": "BuildingPart", "parents": ["B"], "geometry": [solid("2")]},
        "R": {"type": "BuildingRoom", "parents": ["B"]},
        "G": {"type": "CityObjectGroup", "children": ["B", "N"]},
        "N": {"type": "+NoiseBarrier", "geometry": [
            {"type": "MultiLineString", "lod": "1", "boundaries": [[0, 1]]}]},
    }));
    value["CityObjects"]["P"]["geometry"][0]["texture"] = json!({"t": {"values": []}});
    value["CityObjects"]["R"]["parents"] = json!([]);
    import_city_json_session("a.city.json", value.to_string().as_bytes()).unwrap()
}

#[test]
fn attributes_are_properties_with_their_json_types() {
    let session = session();
    let service = session
        .service::<PropertyResolutionServiceHandle>()
        .unwrap();
    let get = |set: Option<&str>, name: &str| {
        let request = PropertyRequest::try_new(id("B"), set.map(str::to_owned), name).unwrap();
        service.resolve(&request)
    };
    for (name, value, kind) in [
        (
            "roofType",
            PropertyValue::String("gable".into()),
            Some("string"),
        ),
        ("storeys", PropertyValue::Integer(3), Some("integer")),
        ("height", PropertyValue::Decimal(9.5), Some("number")),
        ("listed", PropertyValue::Boolean(false), Some("boolean")),
        ("note", PropertyValue::Null, None),
        ("parcel", PropertyValue::Complex, None),
        (
            "uses",
            PropertyValue::List(vec![
                PropertyValue::String("shop".into()),
                PropertyValue::String("flat".into()),
            ]),
            None,
        ),
    ] {
        for set in [None, Some(ATTRIBUTES)] {
            let PropertyResolution::Present(found) = get(set, name).unwrap() else {
                panic!("{name} is absent");
            };
            assert_eq!(found.property().value, value, "{name}");
            assert_eq!(found.property().data_type(), kind, "{name}");
        }
    }
    assert!(matches!(
        get(None, "owner"),
        Ok(PropertyResolution::Absent(_))
    ));
    assert!(matches!(
        get(Some("Pset"), "height"),
        Ok(PropertyResolution::Absent(_))
    ));
    // A list this cannot carry, and sets a file has nothing for, are no
    // absence.
    assert!(get(None, "odd").is_err());
    assert!(get(Some("axioval:attributes"), "Name").is_err());
    let all = PropertyEnumerationRequest::try_new(
        id("B"),
        NameMatch::Any,
        NameMatch::Exact("height".into()),
    )
    .unwrap();
    assert_eq!(service.enumerate(&all).unwrap().properties().len(), 1);
}

#[test]
fn parents_and_children_are_relationships() {
    use RelationshipKind::{Aggregation, Containment, GroupMembership};
    use TraversalDirection::{Backward, Forward};
    let session = session();
    let service = session
        .service::<RelationshipSelectionServiceHandle>()
        .unwrap();
    let everything: Vec<ObjectId> = ["B", "G", "N", "P", "R"].map(id).to_vec();
    let related = |from: &str, relationship: SemanticRelationship, direction, follow_chain| {
        let query = RelationshipQuery::Related {
            relationship,
            direction,
            follow_chain,
        };
        service
            .select(
                &RelationshipSelectionRequest::try_new(id(from), everything.clone(), query)
                    .unwrap(),
            )
            .map(|found| {
                found
                    .candidates()
                    .iter()
                    .map(|o| o.local_id.clone())
                    .collect::<Vec<_>>()
            })
    };
    let kind = |kind: RelationshipKind| kind.relationship();
    // The room is a child though it does not name its parent.
    assert_eq!(
        related("B", kind(Aggregation), Forward, false).unwrap(),
        ["P", "R"]
    );
    assert_eq!(
        related("P", kind(Aggregation), Backward, true).unwrap(),
        ["B"]
    );
    assert_eq!(
        related("G", kind(GroupMembership), Forward, true).unwrap(),
        ["B", "N"]
    );
    let children = SemanticRelationship::try_new(CHILDREN).unwrap();
    assert_eq!(
        related("G", children, Forward, true).unwrap(),
        ["B", "N", "P", "R"]
    );
    assert!(related("B", kind(Containment), Forward, false).is_err());
    let foreign = SemanticRelationship::try_new("IfcRelAggregates").unwrap();
    assert!(related("B", foreign, Forward, false).is_err());
}

#[test]
fn types_the_reference_system_and_what_is_not_read_are_stated() {
    let session = session();
    let snapshot = session.snapshots().next().unwrap();
    assert_eq!(snapshot.schema(), Some("CityJSON 2.0"));
    assert_eq!(&*snapshot.type_systems()[0], CITY_TYPE_SYSTEM);
    let types = session.service::<TypeHierarchyServiceHandle>().unwrap();
    assert_eq!(
        types.is_a(&source(), "BuildingPart", "AbstractBuilding"),
        Ok(true)
    );
    assert_eq!(
        types.is_a(&source(), "LandUse", "AbstractBuilding"),
        Ok(false)
    );
    assert!(matches!(
        types.is_a(&source(), "LandUse", "IfcWall"),
        Err(TypeHierarchyError::UnknownAncestor(_))
    ));
    // What an extension's type is of cannot be told.
    assert!(matches!(
        types.is_a(&source(), "+NoiseBarrier", "Building"),
        Err(TypeHierarchyError::UnknownType(_))
    ));
    let system = session
        .service::<CoordinateSystemServiceHandle>()
        .unwrap()
        .coordinate_system(&source())
        .unwrap();
    let map = system.map().unwrap();
    assert_eq!(map.heights(), Ok(5709));
    assert_eq!(map.metres_per_map_unit(), Some(1.0));
    let issues = session
        .service::<SourceIntegrityServiceHandle>()
        .unwrap()
        .issues(&source())
        .unwrap();
    let codes: Vec<&str> = issues.iter().map(|issue| issue.code.as_str()).collect();
    assert_eq!(
        codes,
        [
            "cityjson.extension-type",
            "cityjson.appearance-not-read",
            "cityjson.one-sided-relation",
            "cityjson.points-and-lines-not-read",
        ]
    );
}

/// Every example the maintainers of `CityJSON` publish, where
/// `CITYJSON_EXAMPLES` names a directory holding checkouts of them (such as
/// `cityjson/themotherofallfiles` and `cityjson/cjval`): each file is read
/// into a session with every object's shape or a reason, or refused by name.
#[test]
#[ignore = "needs CITYJSON_EXAMPLES, a directory of published examples"]
fn corpus_every_published_example_is_read_or_refused_by_name() {
    fn walk(directory: &Path, files: &mut Vec<std::path::PathBuf>) {
        for entry in std::fs::read_dir(directory).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(&path, files);
            } else if path.extension().is_some_and(|end| end == "json") {
                files.push(path);
            }
        }
    }
    let root = std::env::var("CITYJSON_EXAMPLES").expect("CITYJSON_EXAMPLES");
    let mut files = Vec::new();
    walk(Path::new(&root), &mut files);
    files.sort();
    let (mut read, mut shapes) = (0, 0);
    for path in files {
        let bytes = std::fs::read(&path).unwrap();
        match read_city_json(&bytes) {
            Ok(city) => {
                read += 1;
                import_city_json_session("example", &bytes).unwrap();
                for (id, kind) in city.objects() {
                    match city.shape(id, LodChoice::Highest, [0.0; 3]) {
                        Ok(_) => shapes += 1,
                        Err(why) => println!("{}: {kind} {id}: {why}", path.display()),
                    }
                }
            }
            Err(why) => println!("{}: refused: {why}", path.display()),
        }
    }
    println!("{read} files read, {shapes} shapes");
    assert!(read > 0 && shapes > 0);
}
