//! Reading `CityGML` documents: what is taken from them, what is refused.
#![allow(missing_docs, clippy::format_collect, clippy::too_many_lines)]

use std::fmt::Write as _;
use std::path::Path;

use axioval_city::{CityModel, CityRole, LodChoice, Unshaped};
use axioval_citygml::{CityGmlError, import_city_gml_session, is_city_gml, read_city_gml};
use axioval_engine::{
    PropertyRequest, PropertyResolution, PropertyResolutionServiceHandle, RelationshipKind,
    RelationshipQuery, RelationshipSelectionRequest, RelationshipSelectionServiceHandle,
    SourceIntegrityServiceHandle, TraversalDirection,
};
use axioval_ir::{ObjectId, PropertyValue, QuantityDimension, SourceId};

/// A document of `members`, each the content of the city model.
fn document(members: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<c:CityModel xmlns:c="http://www.opengis.net/citygml/2.0"
    xmlns:bldg="http://www.opengis.net/citygml/building/2.0"
    xmlns:gen="http://www.opengis.net/citygml/generics/2.0"
    xmlns:grp="http://www.opengis.net/citygml/cityobjectgroup/2.0"
    xmlns:veg="http://www.opengis.net/citygml/vegetation/2.0"
    xmlns:luse="http://www.opengis.net/citygml/landuse/2.0"
    xmlns:dem="http://www.opengis.net/citygml/relief/2.0"
    xmlns:app="http://www.opengis.net/citygml/appearance/2.0"
    xmlns:ade="http://example.org/ade"
    xmlns:gml="http://www.opengis.net/gml"
    xmlns:xlink="http://www.w3.org/1999/xlink">
  <gml:boundedBy><gml:Envelope srsName="urn:adv:crs:ETRS89_UTM32*DE_DHHN2016_NH" srsDimension="3">
    <gml:lowerCorner>565000 5930000 7</gml:lowerCorner>
    <gml:upperCorner>565010 5930010 17</gml:upperCorner></gml:Envelope></gml:boundedBy>
{members}
</c:CityModel>"#
    )
}

/// The eight corners of a box standing on (565000.25, 5930000.5, 7), 10 m a
/// side.
fn corner(index: usize) -> String {
    let (x, y) = [(0, 0), (10, 0), (10, 10), (0, 10)][index % 4];
    format!(
        "{}.25 {}.5 {}",
        565_000 + x,
        5_930_000 + y,
        7 + 10 * (index / 4)
    )
}

/// A closed ring over corners.
fn ring(corners: &[usize]) -> String {
    let positions: Vec<String> = corners
        .iter()
        .chain(corners.first())
        .map(|index| corner(*index))
        .collect();
    format!(
        "<gml:LinearRing><gml:posList>{}</gml:posList></gml:LinearRing>",
        positions.join(" ")
    )
}

fn polygon(id: &str, corners: &[usize]) -> String {
    format!(
        r#"<gml:Polygon gml:id="{id}"><gml:exterior>{}</gml:exterior></gml:Polygon>"#,
        ring(corners)
    )
}

fn member(geometry: &str) -> String {
    format!("<gml:surfaceMember>{geometry}</gml:surfaceMember>")
}

const FACES: [[usize; 4]; 6] = [
    [0, 3, 2, 1],
    [4, 5, 6, 7],
    [0, 1, 5, 4],
    [1, 2, 6, 5],
    [2, 3, 7, 6],
    [3, 0, 4, 7],
];

/// The box's solid, its faces stated in place, their ids beginning `id`.
fn solid(id: &str) -> String {
    let faces: String = FACES
        .iter()
        .enumerate()
        .map(|(index, face)| member(&polygon(&format!("{id}{index}"), face)))
        .collect();
    format!(
        "<gml:Solid><gml:exterior><gml:CompositeSurface>{faces}</gml:CompositeSurface>\
         </gml:exterior></gml:Solid>"
    )
}

/// One city object.
fn object(content: &str) -> String {
    format!("<c:cityObjectMember>{content}</c:cityObjectMember>")
}

fn building(id: &str, content: &str) -> String {
    object(&format!(
        r#"<bldg:Building gml:id="{id}">{content}</bldg:Building>"#
    ))
}

fn read(members: &str) -> Result<CityModel, CityGmlError> {
    read_city_gml(document(members).as_bytes())
}

fn refused(members: &str) -> String {
    match read(members) {
        Err(error) => error.to_string(),
        Ok(_) => panic!("read: {members}"),
    }
}

const BASE: [f64; 3] = [565_000.0, 5_930_000.0, 0.0];

#[test]
fn a_document_is_told_by_its_root_namespace() {
    let text = document("");
    assert!(is_city_gml(text.as_bytes()));
    assert!(is_city_gml(format!("\u{feff}{text}").as_bytes()));
    for other in [
        "",
        "ISO-10303-21;",
        "{}",
        "<ifcXML/>",
        r#"<CityModel xmlns="http://www.opengis.net/gml"/>"#,
        "<c:CityModel/>",
    ] {
        assert!(!is_city_gml(other.as_bytes()), "{other}");
    }
    for (version, why) in [("1.0", "version 1.0 is not read"), ("4.0", "version 4.0")] {
        let text = text.replace("/2.0", &format!("/{version}"));
        assert!(is_city_gml(text.as_bytes()));
        let error = read_city_gml(text.as_bytes()).unwrap_err();
        assert!(matches!(&error, CityGmlError::Unsupported(_)));
        assert!(error.to_string().contains(why), "{error}");
    }
    let mixed = refused(&object(
        r#"<b:Building xmlns:b="http://www.opengis.net/citygml/building/1.0"/>"#,
    ));
    assert!(
        mixed.contains("mixes elements of CityGML 2.0 and 1.0"),
        "{mixed}"
    );
}

/// Done when (#543): an external entity, a reference cycle and mixed
/// reference systems are each refused by name.
#[test]
fn an_entity_is_never_declared_fetched_or_expanded() {
    let text = document(&building("B", "<gml:name>&secret;</gml:name>"));
    let hostile = [
        r#"<!DOCTYPE x [<!ENTITY secret SYSTEM "file:///etc/hostname">]>"#,
        r#"<!DOCTYPE x SYSTEM "http://example.org/x.dtd">"#,
        r#"<!DOCTYPE x [<!ENTITY a "aaaa"><!ENTITY secret "&a;&a;&a;">]>"#,
    ];
    for declaration in hostile {
        let text = text.replacen("?>", &format!("?>{declaration}"), 1);
        assert!(is_city_gml(text.as_bytes()), "told, to be refused by name");
        let error = read_city_gml(text.as_bytes()).unwrap_err().to_string();
        assert!(error.contains("declares a document type"), "{error}");
    }
    let error = read_city_gml(text.as_bytes()).unwrap_err().to_string();
    assert!(
        error.contains("the entity `secret`, which is not read"),
        "{error}"
    );
    // The predefined ones and characters are plain text.
    read(&building("B", "<gml:name>A &amp; B &#x41;</gml:name>")).unwrap();
}

#[test]
fn a_reference_leading_back_to_itself_is_refused() {
    let composite = |id: &str, to: &str| {
        format!(
            r##"<gml:CompositeSurface gml:id="{id}"><gml:surfaceMember xlink:href="#{to}"/></gml:CompositeSurface>"##
        )
    };
    let around = refused(&building(
        "B",
        &format!(
            "<bldg:lod2MultiSurface>{}</bldg:lod2MultiSurface>\
             <bldg:lod3MultiSurface>{}</bldg:lod3MultiSurface>",
            composite("one", "two"),
            composite("two", "one")
        ),
    ));
    assert!(
        around.contains("the geometry of `B`: a reference leads from `one` back to itself"),
        "{around}"
    );
    let own = refused(&building(
        "B",
        &format!(
            "<bldg:lod2MultiSurface>{}</bldg:lod2MultiSurface>",
            composite("a", "a")
        ),
    ));
    assert!(own.contains("`a` back to itself"), "{own}");
    // Among objects too: a group is no member of its own member.
    let groups = refused(&format!(
        "{}{}",
        object(
            r##"<grp:CityObjectGroup gml:id="G"><grp:groupMember xlink:href="#H"/></grp:CityObjectGroup>"##
        ),
        object(
            r##"<grp:CityObjectGroup gml:id="H"><grp:groupMember xlink:href="#G"/></grp:CityObjectGroup>"##
        ),
    ));
    assert!(groups.contains("is its own ancestor"), "{groups}");
}

/// Each level of these refers to the next twice, so following every
/// reference would read 2^40 faces.
#[test]
fn references_of_references_are_bounded() {
    let mut levels = String::new();
    for level in 0..40 {
        let twice = format!(r##"<gml:surfaceMember xlink:href="#s{}"/>"##, level + 1).repeat(2);
        let _ = write!(
            levels,
            r#"<bldg:lod2MultiSurface><gml:MultiSurface gml:id="s{level}">{twice}</gml:MultiSurface></bldg:lod2MultiSurface>"#
        );
    }
    let last = member(&polygon("p", &FACES[0]));
    let _ = write!(
        levels,
        r#"<bldg:lod2MultiSurface><gml:MultiSurface gml:id="s40">{last}</gml:MultiSurface></bldg:lod2MultiSurface>"#
    );
    let error = refused(&building("B", &levels));
    assert!(error.contains("faces"), "{error}");
    // A chain is refused where it nests past any geometry's depth.
    let mut chain = String::new();
    for link in 0..100 {
        let _ = write!(
            chain,
            r##"<bldg:lod2MultiSurface><gml:MultiSurface gml:id="c{link}"><gml:surfaceMember xlink:href="#c{}"/></gml:MultiSurface></bldg:lod2MultiSurface>"##,
            link + 1
        );
    }
    let _ = write!(
        chain,
        r#"<bldg:lod2MultiSurface><gml:MultiSurface gml:id="c100">{last}</gml:MultiSurface></bldg:lod2MultiSurface>"#
    );
    let error = refused(&building("B", &chain));
    assert!(error.contains("nest more than 64 deep"), "{error}");
    let deep = format!("{}{}", "<gml:x>".repeat(300), "</gml:x>".repeat(300));
    assert!(refused(&deep).contains("more than 256 deep"));
}

#[test]
fn geometries_in_two_reference_systems_are_refused() {
    let in_system = |name: &str| {
        building(
            "B",
            &format!(
                "<bldg:lod1Solid>{}</bldg:lod1Solid>",
                solid("p").replacen("<gml:Solid", &format!("<gml:Solid srsName=\"{name}\""), 1)
            ),
        )
    };
    for other in ["EPSG:25833+7837", "EPSG:25832", "somewhere"] {
        let error = refused(&in_system(other));
        assert!(
            error.contains(&format!(
                "mixes reference systems: a `Solid` without an id is in `{other}`"
            )),
            "{error}"
        );
    }
    // One system by two names is one.
    let city = read(&in_system("urn:ogc:def:crs,crs:EPSG::25832,crs:EPSG::7837")).unwrap();
    assert_eq!(
        city.reference_system(),
        Some("urn:adv:crs:ETRS89_UTM32*DE_DHHN2016_NH")
    );
}

#[test]
fn a_malformed_geometry_is_refused_naming_it() {
    let faces = |geometry: &str| {
        refused(&building(
            "B",
            &format!(
                "<bldg:lod2MultiSurface><gml:MultiSurface>{geometry}</gml:MultiSurface></bldg:lod2MultiSurface>"
            ),
        ))
    };
    let good = member(&polygon("p", &FACES[0]));
    for (geometry, why) in [
        (
            good.replace("565000.25", "565,25"),
            "`565,25` is no finite number",
        ),
        (
            good.replace("565000.25", "NaN"),
            "`NaN` is no finite number",
        ),
        (good.replace(" 7</", "</"), "no whole positions"),
        (
            good.replace("<gml:posList>", "<gml:posList srsDimension=\"2\">"),
            "have 2 numbers",
        ),
        (
            member("<gml:Polygon gml:id=\"q\"/>"),
            "`q` has no `exterior`",
        ),
        (
            "<gml:surfaceMember/>".into(),
            "holds no geometry and refers to none",
        ),
        (
            "<gml:surfaceMember xlink:href=\"#none\"/>".into(),
            "refers to `#none`, no element",
        ),
        (
            "<gml:surfaceMember xlink:href=\"other.gml#p\"/>".into(),
            "outside the document",
        ),
        (format!("{good}{good}"), "two elements have the id `p`"),
    ] {
        let error = faces(&geometry);
        assert!(error.contains(why), "{why}: {error}");
    }
    let open = document("").replace("</c:CityModel>", "");
    assert!(matches!(
        read_city_gml(open.as_bytes()),
        Err(CityGmlError::Malformed(_))
    ));
}

/// A solid whose walls are the building's bounding surfaces is one body, and
/// a surface the solid does not state (an overhang) lies beside it.
#[test]
fn a_solid_shares_its_bounding_surfaces() {
    let surfaces: String = FACES
        .iter()
        .enumerate()
        .map(|(index, face)| {
            format!(
                "<bldg:boundedBy><bldg:WallSurface><bldg:lod2MultiSurface><gml:MultiSurface>{}\
                 </gml:MultiSurface></bldg:lod2MultiSurface></bldg:WallSurface></bldg:boundedBy>",
                member(&polygon(&format!("w{index}"), face))
            )
        })
        .collect();
    let references: String = (0..6)
        .map(|index| format!(r##"<gml:surfaceMember xlink:href="#w{index}"/>"##))
        .collect();
    let solid = format!(
        "<bldg:lod2Solid><gml:Solid><gml:exterior><gml:CompositeSurface>{references}\
         </gml:CompositeSurface></gml:exterior></gml:Solid></bldg:lod2Solid>"
    );
    let shape = |content: &str| {
        read(&building("B", content))
            .unwrap()
            .shape("B", LodChoice::Highest, BASE)
            .unwrap()
    };
    let shared = shape(&format!("{solid}{surfaces}"));
    assert_eq!(shared.pieces.len(), 1);
    assert!(shared.pieces[0].solid);
    assert_eq!(shared.pieces[0].positions.len(), 8);
    assert_eq!(shared.pieces[0].positions[0], [0.25, 0.5, 7.0]);
    // Without a solid, the surfaces are what the building has.
    let loose = shape(&surfaces);
    assert_eq!((loose.pieces.len(), loose.pieces[0].solid), (1, false));
    assert_eq!(loose.pieces[0].polygons.len(), 6);
    let overhang = surfaces.replacen(
        "<gml:surfaceMember>",
        &format!("{}<gml:surfaceMember>", member(&polygon("o", &[4, 5, 6]))),
        1,
    );
    let beside = shape(&format!("{solid}{overhang}"));
    assert_eq!(beside.pieces.len(), 2);
    assert_eq!(beside.pieces[1].polygons.len(), 1);
}

#[test]
fn surfaces_are_read_in_every_form() {
    let forms = [
        member(&polygon("p", &[0, 1, 2])),
        member(&format!(
            "<gml:OrientableSurface orientation=\"-\"><gml:baseSurface>{}</gml:baseSurface></gml:OrientableSurface>",
            polygon("p", &[2, 1, 0])
        )),
        member(&format!(
            "<gml:TriangulatedSurface><gml:trianglePatches><gml:Triangle><gml:exterior>{}</gml:exterior>\
             </gml:Triangle></gml:trianglePatches></gml:TriangulatedSurface>",
            ring(&[0, 1, 2])
        )),
        format!(
            "<gml:surfaceMembers>{}</gml:surfaceMembers>",
            polygon("p", &[0, 1, 2])
        ),
        member(&format!(
            "<gml:Polygon><gml:exterior><gml:LinearRing>{}</gml:LinearRing></gml:exterior></gml:Polygon>",
            [0, 1, 2, 0]
                .map(|index| format!("<gml:pos>{}</gml:pos>", corner(index)))
                .concat()
        )),
    ];
    for form in forms {
        let city = read(&building(
            "B",
            &format!("<bldg:lod2MultiSurface><gml:MultiSurface>{form}</gml:MultiSurface></bldg:lod2MultiSurface>"),
        ))
        .unwrap();
        let shape = city.shape("B", LodChoice::Highest, BASE).unwrap();
        let piece = &shape.pieces[0];
        let mut corners: Vec<[f64; 3]> = piece.polygons[0]
            .outer
            .iter()
            .map(|index| piece.positions[*index as usize])
            .collect();
        let first = corners.iter().position(|corner| corner[0] < 1.0).unwrap();
        corners.rotate_left(first);
        assert_eq!(
            corners,
            [[0.25, 0.5, 7.0], [10.25, 0.5, 7.0], [10.25, 10.5, 7.0]],
            "{form}"
        );
    }
    // A form not read leaves its object without a shape, never without a
    // body.
    let arc = member(
        "<gml:Polygon><gml:exterior><gml:Ring><gml:curveMember/></gml:Ring></gml:exterior></gml:Polygon>",
    );
    let city = read(&building(
        "B",
        &format!("<bldg:lod2MultiSurface><gml:MultiSurface>{arc}</gml:MultiSurface></bldg:lod2MultiSurface>"),
    ))
    .unwrap();
    assert!(matches!(
        city.shape("B", LodChoice::Highest, BASE),
        Err(Unshaped::Unreadable(why)) if why.contains("`Ring`")
    ));
}

#[test]
fn an_implicit_geometry_is_placed_at_its_reference_point() {
    let tree = |id: &str, geometry: &str| {
        object(&format!(
            r#"<veg:SolitaryVegetationObject gml:id="{id}"><veg:lod2ImplicitRepresentation>
            <c:ImplicitGeometry>
              <c:transformationMatrix>2 0 0 1 0 2 0 0 0 0 2 0 0 0 0 1</c:transformationMatrix>
              {geometry}
              <c:referencePoint><gml:Point><gml:pos>565010.25 5930000.5 7</gml:pos></gml:Point></c:referencePoint>
            </c:ImplicitGeometry></veg:lod2ImplicitRepresentation></veg:SolitaryVegetationObject>"#
        ))
    };
    let stated = r#"<c:relativeGMLGeometry><gml:MultiSurface gml:id="crown"><gml:surfaceMember>
        <gml:Polygon><gml:exterior><gml:LinearRing>
        <gml:posList>0 0 0 1 0 0 0 0 1.5 0 0 0</gml:posList></gml:LinearRing></gml:exterior></gml:Polygon>
        </gml:surfaceMember></gml:MultiSurface></c:relativeGMLGeometry>"#;
    let city = read(&format!(
        "{}{}{}",
        tree("T", stated),
        tree("U", r##"<c:relativeGMLGeometry xlink:href="#crown"/>"##),
        tree("L", "<c:libraryObject>tree.wrl</c:libraryObject>"),
    ))
    .unwrap();
    for id in ["T", "U"] {
        assert_eq!(
            city.shape(id, LodChoice::Highest, BASE).unwrap().pieces[0].positions,
            [[11.25, 0.5, 7.0], [13.25, 0.5, 7.0], [11.25, 0.5, 10.0]],
            "{id}"
        );
    }
    assert!(matches!(
        city.shape("L", LodChoice::Highest, BASE),
        Err(Unshaped::Unreadable(why)) if why.contains("library file")
    ));
}

/// Everything nested in and beside one building, over one session.
#[test]
fn objects_attributes_and_relations_are_read() {
    let content = format!(
        r##"<gml:name>Town hall</gml:name>
        <c:creationDate>2024-05-01</c:creationDate>
        <gen:stringAttribute name="owner"><gen:value>town</gen:value></gen:stringAttribute>
        <gen:measureAttribute name="plot"><gen:value uom="m2">437.5</gen:value></gen:measureAttribute>
        <gen:genericAttributeSet name="survey">
          <gen:intAttribute name="points"><gen:value>12</gen:value></gen:intAttribute>
          <gen:doubleAttribute name="error"><gen:value>0.25</gen:value></gen:doubleAttribute>
        </gen:genericAttributeSet>
        <bldg:function>1000</bldg:function><bldg:function>1100</bldg:function>
        <bldg:usage/>
        <bldg:yearOfConstruction>1985</bldg:yearOfConstruction>
        <bldg:measuredHeight uom="urn:adv:uom:m">9.5</bldg:measuredHeight>
        <bldg:storeysAboveGround>three</bldg:storeysAboveGround>
        <bldg:storeyHeightsAboveGround uom="#furlong">1</bldg:storeyHeightsAboveGround>
        <bldg:outerBuildingInstallation><bldg:BuildingInstallation gml:id="I"/></bldg:outerBuildingInstallation>
        <bldg:interiorRoom><bldg:Room gml:id="R"/></bldg:interiorRoom>
        <bldg:consistsOfBuildingPart><bldg:BuildingPart>
          <bldg:lod1Solid>{}</bldg:lod1Solid>
          <bldg:lod1TerrainIntersection><gml:MultiCurve/></bldg:lod1TerrainIntersection>
        </bldg:BuildingPart></bldg:consistsOfBuildingPart>"##,
        solid("s")
    );
    let text = document(&format!(
        r#"{}{}{}<app:appearanceMember><app:Appearance/></app:appearanceMember>
        <c:cityObjectMember><ade:Mast gml:id="M"/></c:cityObjectMember>
        <c:cityObjectMember><dem:ReliefFeature gml:id="D"><dem:lod>1</dem:lod>
          <dem:reliefComponent><dem:TINRelief gml:id="DT"><dem:lod>1</dem:lod><dem:tin>
            <gml:TriangulatedSurface><gml:trianglePatches><gml:Triangle><gml:exterior>{}</gml:exterior></gml:Triangle>
            </gml:trianglePatches></gml:TriangulatedSurface></dem:tin></dem:TINRelief></dem:reliefComponent>
          <dem:reliefComponent><dem:MassPointRelief/></dem:reliefComponent>
        </dem:ReliefFeature></c:cityObjectMember>"#,
        building("B", &content),
        object(r#"<luse:LandUse gml:id="L"/>"#),
        object(
            r##"<grp:CityObjectGroup gml:id="G"><grp:groupMember xlink:href="#B"/><grp:groupMember xlink:href="#L"/></grp:CityObjectGroup>"##
        ),
        ring(&[0, 1, 2]),
    ));
    let city = read_city_gml(text.as_bytes()).unwrap();
    let part = "/cityObjectMember[1]/Building[1]/consistsOfBuildingPart[1]/BuildingPart[1]";
    assert_eq!(
        city.objects().collect::<Vec<_>>(),
        [
            (part, "BuildingPart"),
            ("B", "Building"),
            ("D", "ReliefFeature"),
            ("DT", "TINRelief"),
            ("G", "CityObjectGroup"),
            ("I", "BuildingInstallation"),
            ("L", "LandUse"),
            ("M", "+Mast"),
            ("R", "BuildingRoom"),
        ]
    );
    assert_eq!(city.parts("B"), [part, "I"]);
    assert_eq!(city.role("DT"), Some(CityRole::Land));
    assert_eq!(
        city.shape("DT", LodChoice::Highest, BASE)
            .unwrap()
            .lod
            .to_string(),
        "1"
    );
    assert!(city.shape(part, LodChoice::Highest, BASE).unwrap().pieces[0].solid);

    let session = import_city_gml_session("a.gml", text.as_bytes()).unwrap();
    let source = SourceId::new("citygml", "a.gml").unwrap();
    let id = |local: &str| ObjectId::new(source.clone(), local).unwrap();
    let properties = session
        .service::<PropertyResolutionServiceHandle>()
        .unwrap();
    let get = |set: Option<&str>, name: &str| {
        properties
            .resolve(&PropertyRequest::try_new(id("B"), set.map(str::to_owned), name).unwrap())
            .map(|found| match found {
                PropertyResolution::Present(found) => Some(found.property().value.clone()),
                PropertyResolution::Absent(_) => None,
            })
    };
    let text_of = |text: &str| PropertyValue::String(text.into());
    let metres = |value, dimension| PropertyValue::Quantity { value, dimension };
    for (name, value) in [
        ("name", text_of("Town hall")),
        ("creationDate", text_of("2024-05-01")),
        ("owner", text_of("town")),
        ("plot", metres(437.5, QuantityDimension::Area)),
        (
            "function",
            PropertyValue::List(vec![text_of("1000"), text_of("1100")]),
        ),
        ("usage", PropertyValue::Null),
        ("yearOfConstruction", PropertyValue::Integer(1985)),
        ("measuredHeight", metres(9.5, QuantityDimension::Length)),
    ] {
        assert_eq!(get(None, name).unwrap(), Some(value), "{name}");
    }
    assert_eq!(
        get(Some("survey"), "points").unwrap(),
        Some(PropertyValue::Integer(12))
    );
    assert_eq!(get(Some("attributes"), "points").unwrap(), None);
    assert_eq!(get(None, "roofType").unwrap(), None);
    // A number that is none, and a unit nobody knows, are no absence.
    for name in ["storeysAboveGround", "storeyHeightsAboveGround"] {
        assert!(get(None, name).is_err(), "{name}");
    }

    let relations = session
        .service::<RelationshipSelectionServiceHandle>()
        .unwrap();
    let related = |from: &str, kind: RelationshipKind| {
        let query = RelationshipQuery::Related {
            relationship: kind.relationship(),
            direction: TraversalDirection::Forward,
            follow_chain: false,
        };
        let everything = city.objects().map(|(object, _)| id(object)).collect();
        relations
            .select(&RelationshipSelectionRequest::try_new(id(from), everything, query).unwrap())
            .unwrap()
            .candidates()
            .iter()
            .map(|object| object.local_id.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        related("B", RelationshipKind::Aggregation),
        [part, "I", "R"]
    );
    assert_eq!(related("G", RelationshipKind::GroupMembership), ["B", "L"]);
    let mut codes: Vec<String> = session
        .service::<SourceIntegrityServiceHandle>()
        .unwrap()
        .issues(&source)
        .unwrap()
        .into_iter()
        .map(|issue| issue.code)
        .collect();
    codes.sort();
    assert_eq!(
        codes,
        [
            "citygml.appearance-not-read",
            "citygml.extension-type",
            "citygml.object-without-id",
            "citygml.points-and-lines-not-read",
            "citygml.relief-not-read",
        ]
    );
}

/// A ring that does not close bounds nothing as written: its object has a body
/// that is not known, and the others are read.
#[test]
fn an_open_ring_leaves_its_object_without_a_shape() {
    let faces = |id: &str, face: &str| {
        building(
            id,
            &format!(
                "<bldg:lod2MultiSurface><gml:MultiSurface>{face}</gml:MultiSurface></bldg:lod2MultiSurface>"
            ),
        )
    };
    let good = member(&polygon("p", &FACES[0]));
    let open = member(&polygon("q", &FACES[0]).replace(" 5930000.5 7</", " 5930000.5 8</"));
    let short = member(&polygon("r", &FACES[0][..2]));
    let city = read(&format!(
        "{}{}{}",
        faces("good", &good),
        faces("open", &open),
        faces("short", &short)
    ))
    .unwrap();
    assert!(city.shape("good", LodChoice::Highest, BASE).is_ok());
    for (id, why) in [
        ("open", "a ring of `q`: it does not end where it starts"),
        (
            "short",
            "a ring of `r`: it has 3 positions, fewer than four",
        ),
    ] {
        assert_eq!(
            city.shape(id, LodChoice::Highest, BASE),
            Err(Unshaped::Unreadable(why.into()))
        );
    }
}

/// Version 3.0 states the same objects over spaces and their boundaries.
#[test]
fn version_3_reads_as_version_2_does() {
    let walls = |boundary: [&str; 2], surface: [&str; 2]| -> String {
        FACES
            .iter()
            .enumerate()
            .map(|(index, face)| {
                format!(
                    "{}{}<gml:MultiSurface>{}</gml:MultiSurface>{}{}",
                    boundary[0],
                    surface[0],
                    member(&polygon(&format!("w{index}"), face)),
                    surface[1],
                    boundary[1]
                )
            })
            .collect()
    };
    let shell: String = (0..6)
        .map(|index| format!(r##"<gml:surfaceMember xlink:href="#w{index}"/>"##))
        .collect();
    let two = document(&building(
        "B",
        &format!(
            r#"<gen:stringAttribute name="owner"><gen:value>town</gen:value></gen:stringAttribute>
            <gen:genericAttributeSet name="survey"><gen:measureAttribute name="error">
              <gen:value uom="m">0.25</gen:value></gen:measureAttribute></gen:genericAttributeSet>
            <bldg:storeysAboveGround>3</bldg:storeysAboveGround>
            <bldg:lod2Solid><gml:Solid><gml:exterior><gml:CompositeSurface>{shell}</gml:CompositeSurface>
            </gml:exterior></gml:Solid></bldg:lod2Solid>{}
            <bldg:interiorRoom><bldg:Room gml:id="R"/></bldg:interiorRoom>"#,
            walls(
                [
                    "<bldg:boundedBy><bldg:WallSurface>",
                    "</bldg:WallSurface></bldg:boundedBy>"
                ],
                ["<bldg:lod2MultiSurface>", "</bldg:lod2MultiSurface>"]
            )
        ),
    ));
    let three = document(&building(
        "B",
        &format!(
            r##"<c:genericAttribute><gen:StringAttribute><gen:name>owner</gen:name>
              <gen:value>town</gen:value></gen:StringAttribute></c:genericAttribute>
            <c:genericAttribute><gen:GenericAttributeSet><gen:name>survey</gen:name>
              <gen:genericAttribute><gen:MeasureAttribute><gen:name>error</gen:name>
              <gen:value uom="m">0.25</gen:value></gen:MeasureAttribute></gen:genericAttribute>
              </gen:GenericAttributeSet></c:genericAttribute>{}
            <c:lod2Solid><gml:Solid><gml:exterior><gml:Shell>{shell}</gml:Shell></gml:exterior>
            </gml:Solid></c:lod2Solid>
            <bldg:storeysAboveGround>3</bldg:storeysAboveGround>
            <bldg:buildingRoom><bldg:BuildingRoom gml:id="R"/></bldg:buildingRoom>
            <c:relatedTo><c:CityObjectRelation><c:relatedTo xlink:href="#B"/></c:CityObjectRelation></c:relatedTo>"##,
            walls(
                ["<c:boundary><con:WallSurface>", "</con:WallSurface></c:boundary>"],
                ["<c:lod2MultiSurface>", "</c:lod2MultiSurface>"]
            )
        ),
    ))
    .replace(
        "xmlns:ade=",
        "xmlns:con=\"http://www.opengis.net/citygml/construction/2.0\" xmlns:ade=",
    )
    .replace("/2.0\"", "/3.0\"")
    .replace("opengis.net/gml\"", "opengis.net/gml/3.2\"");
    let read = |text: &str| {
        let city = read_city_gml(text.as_bytes()).unwrap();
        let session = import_city_gml_session("a.gml", text.as_bytes()).unwrap();
        let service = session
            .service::<PropertyResolutionServiceHandle>()
            .unwrap();
        let id = ObjectId::new(SourceId::new("citygml", "a.gml").unwrap(), "B").unwrap();
        let values: Vec<_> = ["owner", "error", "storeysAboveGround"]
            .map(|name| {
                match service.resolve(&PropertyRequest::try_new(id.clone(), None, name).unwrap()) {
                    Ok(PropertyResolution::Present(found)) => {
                        let property = found.property();
                        (property.property_set.clone(), property.value.clone())
                    }
                    other => panic!("{name}: {other:?}"),
                }
            })
            .to_vec();
        let objects: Vec<_> = city
            .objects()
            .map(|(id, kind)| (id.to_owned(), kind.to_owned()))
            .collect();
        let children: Vec<_> = city.children("B").map(str::to_owned).collect();
        let shape = city.shape("B", LodChoice::Highest, BASE).unwrap();
        (
            objects,
            children,
            values,
            shape.lod,
            shape.pieces.len(),
            shape.pieces[0].positions.len(),
        )
    };
    assert_eq!(read(&two), read(&three));
}

/// Version 3.0 puts air over a road, whose volume is no part of it, and names
/// a group's members through roles.
#[test]
fn a_road_is_its_surfaces_and_a_role_its_member() {
    let text = document(&format!(
        "{}{}",
        object(&format!(
            r#"<tran:Road gml:id="W"><tran:section><tran:Section><tran:trafficSpace><tran:TrafficSpace>
            <c:boundary><tran:TrafficArea><c:lod2MultiSurface><gml:MultiSurface>{}</gml:MultiSurface>
            </c:lod2MultiSurface></tran:TrafficArea></c:boundary>
            <c:lod2Solid>{}</c:lod2Solid></tran:TrafficSpace></tran:trafficSpace></tran:Section></tran:section></tran:Road>"#,
            member(&polygon("p", &FACES[0])),
            solid("air")
        )),
        object(
            r##"<grp:CityObjectGroup gml:id="G"><grp:groupMember><grp:Role><grp:role>main</grp:role>
            <grp:groupMember xlink:href="#W"/></grp:Role></grp:groupMember></grp:CityObjectGroup>"##
        ),
    ))
    .replace(
        "xmlns:ade=",
        "xmlns:tran=\"http://www.opengis.net/citygml/transportation/2.0\" xmlns:ade=",
    )
    .replace("/2.0\"", "/3.0\"")
    .replace("opengis.net/gml\"", "opengis.net/gml/3.2\"");
    let text = text.replace(
        "</c:CityModel>",
        "<c:versionMember><v:Version xmlns:v=\"http://www.opengis.net/citygml/versioning/3.0\"/>\
         </c:versionMember></c:CityModel>",
    );
    let session = import_city_gml_session("a.gml", text.as_bytes()).unwrap();
    let issues = session
        .service::<SourceIntegrityServiceHandle>()
        .unwrap()
        .issues(&SourceId::new("citygml", "a.gml").unwrap())
        .unwrap();
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].code, "citygml.feature-not-read");
    assert_eq!(issues[0].message, "no `Version` is read");
    let city = read_city_gml(text.as_bytes()).unwrap();
    let shape = city.shape("W", LodChoice::Highest, BASE).unwrap();
    assert_eq!((shape.pieces.len(), shape.pieces[0].solid), (1, false));
    assert_eq!(shape.pieces[0].polygons.len(), 1);
    assert_eq!(city.children("G").collect::<Vec<_>>(), ["W"]);
}

/// What an extension states of an object in `CityGML`'s own terms is read;
/// geometry it states in its own leaves the object without a shape, never as
/// one stated without a body.
#[test]
fn an_extensions_object_has_a_body_that_may_not_be_read() {
    let faces = |property: &str| {
        object(&format!(
            "<ade:Shed gml:id=\"S\"><ade:{property}><gml:MultiSurface>{}</gml:MultiSurface></ade:{property}></ade:Shed>",
            member(&polygon("p", &FACES[0]))
        ))
    };
    let city = read(&faces("lod2MultiSurface")).unwrap();
    assert!(city.shape("S", LodChoice::Highest, BASE).is_ok());
    let city = read(&faces("outline")).unwrap();
    assert!(matches!(
        city.shape("S", LodChoice::Highest, BASE),
        Err(Unshaped::Unreadable(why)) if why.contains("as an extension does")
    ));
}

/// Every example published with the encodings and by the maintainers of open
/// readers, where `CITYGML_EXAMPLES` names a directory holding checkouts of
/// them (such as `opengeospatial/CityGML-3.0Encodings` and
/// `citygml4j/citygml4j`): each is read into a session with every object's
/// shape or a reason, or refused by name.
#[test]
#[ignore = "needs CITYGML_EXAMPLES, a directory of published examples"]
fn corpus_every_published_example_is_read_or_refused_by_name() {
    fn walk(directory: &Path, files: &mut Vec<std::path::PathBuf>) {
        for entry in std::fs::read_dir(directory).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(&path, files);
            } else if path.extension().is_some_and(|end| end == "gml") {
                files.push(path);
            }
        }
    }
    let root = std::env::var("CITYGML_EXAMPLES").expect("CITYGML_EXAMPLES");
    let mut files = Vec::new();
    walk(Path::new(&root), &mut files);
    files.sort();
    let (mut read, mut shapes, mut without) = (0, 0, 0);
    for path in files {
        let bytes = std::fs::read(&path).unwrap();
        let name = path.file_name().unwrap().to_string_lossy();
        match read_city_gml(&bytes) {
            Ok(city) => {
                read += 1;
                import_city_gml_session("example", &bytes).unwrap();
                let (mut here, mut reasons) = (0, std::collections::BTreeMap::new());
                for (id, kind) in city.objects() {
                    match city.shape(id, LodChoice::Highest, [0.0; 3]) {
                        Ok(_) => here += 1,
                        Err(why) => {
                            without += 1;
                            *reasons.entry(format!("{kind}: {why}")).or_insert(0) += 1;
                        }
                    }
                }
                shapes += here;
                println!("{name}: {here} shapes, without: {reasons:?}");
            }
            Err(why) => println!("{name}: refused: {why}"),
        }
    }
    println!("{read} files read, {shapes} shapes, {without} objects without");
    assert!(read > 0 && shapes > 0);
}
