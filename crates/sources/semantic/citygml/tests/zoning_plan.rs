//! Zoning plans as context zones (#321, #603): which features are zones,
//! which values are read of them, and what is told of the rest.
#![allow(missing_docs)]

use axioval_citygml::{is_zoning_plan, read_zoning_plan};
use axioval_engine::{ContextZone, ContextZones, ZoneReference, ZoneShape, ZoneValue};
use axioval_ir::measured::{ZONE_ANGLES, ZONE_LENGTHS, ZONE_NUMBERS};

/// A plan of `version` (`6/0`) holding `members`.
fn plan(version: &str, members: &str) -> String {
    format!(
        "<xplan:XPlanAuszug xmlns:xplan=\"http://www.xplanung.de/xplangml/{version}\" \
         xmlns:gml=\"http://www.opengis.net/gml/3.2\" gml:id=\"A\">\
         <gml:featureMember><xplan:BP_Plan gml:id=\"P\"/></gml:featureMember>{members}\
         </xplan:XPlanAuszug>"
    )
}

fn feature(class: &str, id: &str, body: &str) -> String {
    format!(
        "<gml:featureMember><xplan:{class} gml:id=\"{id}\">{body}</xplan:{class}>\
         </gml:featureMember>"
    )
}

const AREA: &str = "<xplan:position><gml:Polygon srsName=\"EPSG:25832\"><gml:exterior>\
    <gml:LinearRing><gml:posList>0 0 40 0 40 30 0 30 0 0</gml:posList></gml:LinearRing>\
    </gml:exterior></gml:Polygon></xplan:position>";

const LINE: &str = "<xplan:position><gml:LineString srsName=\"EPSG:25832\">\
    <gml:posList>0 0 10 0</gml:posList></gml:LineString></xplan:position>";

fn area(id: &str, body: &str) -> String {
    feature("BP_BaugebietsTeilFlaeche", id, &format!("{AREA}{body}"))
}

fn height(point: &str, datum: &str, element: &str, value: &str) -> String {
    let datum = if datum.is_empty() {
        String::new()
    } else {
        format!("<xplan:hoehenbezug>{datum}</xplan:hoehenbezug>")
    };
    format!(
        "<xplan:hoehenangabe><xplan:XP_Hoehenangabe>{datum}\
         <xplan:bezugspunkt>{point}</xplan:bezugspunkt>\
         <xplan:{element} uom=\"m\">{value}</xplan:{element}></xplan:XP_Hoehenangabe>\
         </xplan:hoehenangabe>"
    )
}

fn roof(body: &str) -> String {
    format!(
        "<xplan:dachgestaltung><xplan:BP_Dachgestaltung>{body}</xplan:BP_Dachgestaltung>\
         </xplan:dachgestaltung>"
    )
}

fn read(members: &str) -> Result<ContextZones, String> {
    read_zoning_plan(plan("6/0", members).as_bytes(), "plan.gml", 0.1)
}

fn stated(zone: &ContextZone, key: &str) -> Option<f64> {
    match zone.values().get(key)? {
        ZoneValue::Stated { value, .. } => Some(*value),
        other => panic!("{key}: {other:?}"),
    }
}

fn unread(zone: &ContextZone, key: &str) -> String {
    match &zone.values()[key] {
        ZoneValue::Unread { why } => why.clone(),
        other => panic!("{key}: {other:?}"),
    }
}

#[test]
fn a_use_area_states_its_ratios_pitches_and_heights_in_every_version() {
    let body = format!(
        "<xplan:GRZ>0.4</xplan:GRZ><xplan:GFZ>0.8</xplan:GFZ><xplan:Zzwingend>2</xplan:Zzwingend>\
         <xplan:GRZ_Ausn>0.6</xplan:GRZ_Ausn>{}{}{}",
        roof(
            "<xplan:DNmin uom=\"grad\">30</xplan:DNmin><xplan:DNmax uom=\"grad\">45</xplan:DNmax>"
        ),
        height("1000", "2000", "hMax", "6.5"),
        height("2000", "1000", "h", "62.0"),
    );
    for version in ["5/0", "5/1", "5/2", "5/3", "5/4", "6/0", "6/1"] {
        let text = plan(version, &area("WA1", &body));
        assert!(is_zoning_plan(text.as_bytes()));
        let zones = read_zoning_plan(text.as_bytes(), "plan.gml", 0.1).unwrap();
        assert_eq!(zones.format(), Some("xplan-gml"));
        assert_eq!(zones.reference(), &ZoneReference::Map("EPSG:25832".into()));
        let zone = &zones.zones()[0];
        assert_eq!(
            (zone.id(), zone.kind(), zone.feature()),
            ("WA1", "use-area", 2)
        );
        for (key, value) in [
            ("coverage_ratio_max", Some(0.4)),
            ("floor_area_ratio_max", Some(0.8)),
            ("storeys", Some(2.0)),
            ("roof_pitch_min", Some(30.0)),
            ("roof_pitch_max", Some(45.0)),
            ("eaves_height_max", Some(6.5)),
            // Stated nowhere: null.
            ("coverage_ratio_min", None),
        ] {
            assert_eq!(stated(zone, key), value, "{version} {key}");
        }
        assert!(unread(zone, "ridge_height_max").contains("reference `1000`"));
        for key in zone.values().keys() {
            assert!(
                [ZONE_NUMBERS, ZONE_LENGTHS, ZONE_ANGLES]
                    .iter()
                    .any(|keys| keys.contains(&key.as_str())),
                "{key}"
            );
        }
        assert!(matches!(
            &zone.values()["roof_pitch_max"],
            ZoneValue::Stated { degrees: true, .. }
        ));
    }
}

#[test]
fn a_value_that_does_not_hold_outright_is_unread() {
    let gable = roof("<xplan:DNmax uom=\"grad\">45</xplan:DNmax>");
    let flat = roof("<xplan:dachform>1000</xplan:dachform>");
    let start = "<xplan:startBedingung><xplan:XP_VeraenderungsZeitpunkt/></xplan:startBedingung>";
    for (body, key, why) in [
        (
            "<xplan:GRZ>0.4</xplan:GRZ><xplan:GRZmax>0.5</xplan:GRZmax>".to_owned(),
            "coverage_ratio_max",
            "`GRZ` 0.4 and `GRZmax` 0.5",
        ),
        (
            format!("{gable}{flat}"),
            "roof_pitch_max",
            "some of the permitted roofs only",
        ),
        (
            format!(
                "{gable}{}",
                roof("<xplan:DNmax uom=\"grad\">30</xplan:DNmax>")
            ),
            "roof_pitch_max",
            "stated differently",
        ),
        (
            format!("{start}<xplan:GRZ>0.4</xplan:GRZ>"),
            "coverage_ratio_max",
            "from or until an event",
        ),
        (
            height("1000", "", "hMax", "6.5"),
            "eaves_height_max",
            "above no reference",
        ),
        (
            "<xplan:GRZ>much</xplan:GRZ>".to_owned(),
            "coverage_ratio_max",
            "is not a number",
        ),
        (
            height("1000", "2000", "hMax", "x"),
            "eaves_height_max",
            "is not read",
        ),
    ] {
        let zones = read(&area("WA1", &body)).unwrap();
        let told = unread(&zones.zones()[0], key);
        assert!(told.contains(why), "{why}: {told}");
    }
    // The same stated twice alike is stated.
    let zones = read(&area(
        "WA1",
        "<xplan:GFZ>0.8</xplan:GFZ><xplan:GFZmax>0.8</xplan:GFZmax>",
    ))
    .unwrap();
    assert_eq!(stated(&zones.zones()[0], "floor_area_ratio_max"), Some(0.8));
}

#[test]
fn what_is_no_zone_is_counted_not_refused_and_not_dropped() {
    let note = "<xplan:rechtscharakter>6000</xplan:rechtscharakter>";
    let zones = read(
        &[
            feature("BP_BauGrenze", "BG1", LINE),
            feature("BP_BauLinie", "BL1", LINE),
            feature("BP_BauGrenze", "note", &format!("{note}{LINE}")),
            feature(
                "BP_UeberbaubareGrundstuecksFlaeche",
                "cellar",
                &format!("<xplan:ebene>-1</xplan:ebene>{AREA}"),
            ),
            feature(
                "BP_UeberbaubareGrundstuecksFlaeche",
                "upper",
                &format!("{AREA}<xplan:geschossMin>2</xplan:geschossMin>"),
            ),
            feature("BP_Wegerecht", "W1", AREA),
            feature("BP_Wegerecht", "W2", AREA),
        ]
        .concat(),
    )
    .unwrap();
    let kinds: Vec<_> = zones
        .zones()
        .iter()
        .map(|zone| (zone.id(), zone.kind()))
        .collect();
    assert_eq!(kinds, [("BG1", "building-limit"), ("BL1", "building-line")]);
    let told: Vec<_> = zones
        .passed_over()
        .iter()
        .map(|(class, count)| (class.as_str(), *count))
        .collect();
    assert_eq!(
        told,
        [
            ("BP_BauGrenze (not binding)", 1),
            ("BP_Plan", 1),
            (
                "BP_UeberbaubareGrundstuecksFlaeche (for some storeys or heights only)",
                1
            ),
            ("BP_UeberbaubareGrundstuecksFlaeche (not on the ground)", 1),
            ("BP_Wegerecht", 2),
        ]
    );
}

/// An arc is read as chords no farther off than the accuracy grows by.
#[test]
fn an_arc_is_read_within_the_accuracy_it_adds() {
    let arc = "<xplan:position><gml:Curve srsName=\"EPSG:25832\"><gml:segments><gml:ArcString>\
        <gml:posList>10 0 0 10 -10 0</gml:posList></gml:ArcString></gml:segments></gml:Curve>\
        </xplan:position>";
    let zones = read(&feature("BP_BauGrenze", "BG1", arc)).unwrap();
    let zone = &zones.zones()[0];
    assert!((zone.accuracy_metres() - 0.101).abs() < 1e-12);
    let ZoneShape::Line(points) = zone.shape() else {
        panic!("{:?}", zone.shape());
    };
    assert!(points.len() > 50);
    for pair in points.windows(2) {
        let middle = [
            f64::midpoint(pair[0][0], pair[1][0]),
            f64::midpoint(pair[0][1], pair[1][1]),
        ];
        assert!((middle[0].hypot(middle[1]) - 10.0).abs() <= 0.001);
    }
}

#[test]
fn an_answer_of_a_feature_service_is_a_plan_too() {
    let text = format!(
        "<wfs:FeatureCollection xmlns:wfs=\"http://www.opengis.net/wfs/2.0\" \
         xmlns:xplan=\"http://www.xplanung.de/xplangml/5/1\" \
         xmlns:gml=\"http://www.opengis.net/gml/3.2\" numberMatched=\"1\" numberReturned=\"1\">\
         <wfs:member><xplan:BP_BauGrenze gml:id=\"BG1\">{LINE}</xplan:BP_BauGrenze></wfs:member>\
         </wfs:FeatureCollection>"
    );
    assert!(is_zoning_plan(text.as_bytes()));
    let zones = read_zoning_plan(text.as_bytes(), "answer.gml", 0.0).unwrap();
    assert_eq!(zones.zones()[0].kind(), "building-limit");
    assert!(!is_zoning_plan(b"<AX_Bestandsdatenauszug/>"));
}

#[test]
fn a_zone_that_cannot_be_read_refuses_the_file_by_name() {
    let elsewhere = LINE.replace("EPSG:25832", "EPSG:4326");
    for (members, why) in [
        (
            feature("BP_BaugebietsTeilFlaeche", "WA1", LINE),
            "`WA1`: its `position` is not an area",
        ),
        (feature("BP_BauGrenze", "BG1", AREA), "is not a line"),
        (feature("BP_BauGrenze", "BG1", ""), "states no `position`"),
        (
            feature("BP_BauGrenze", "BG1", &elsewhere),
            "never guesses another system's axis order",
        ),
        (
            feature("BP_BauGrenze", "BG1", LINE) + &feature("BP_BauLinie", "BL1", &elsewhere),
            "two reference systems",
        ),
        (
            feature("BP_Wegerecht", "W1", AREA),
            "no feature that is a zone",
        ),
    ] {
        let error = read(&members).unwrap_err();
        assert!(error.contains(why), "{why}: {error}");
    }
    let error = read_zoning_plan(
        b"<a xmlns='http://www.xplanung.de/xplangml/9/9'/>",
        "p",
        0.1,
    )
    .unwrap_err();
    assert!(error.contains("the zoning plan is not read"), "{error}");
}
