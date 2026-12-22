//! Measures resolve through their effective unit to canonical SI quantities.
#![allow(missing_docs)]

use axioval_engine::{
    EvidenceSession, PropertyRequest, PropertyResolution, PropertyResolutionError,
    PropertyResolutionServiceHandle,
};
use axioval_ifc::import_ifc_session;
use axioval_ir::{ATTRIBUTE_SET, ObjectId, PropertyValue, QuantityDimension, SourceId};

/// Millimetre lengths, square-metre areas, degree angles; one wall with a
/// property set of measures, and a storey at 3000 mm.
const DATA: &str = "\
#1=IFCSIUNIT(*,.LENGTHUNIT.,.MILLI.,.METRE.);
#2=IFCSIUNIT(*,.AREAUNIT.,$,.SQUARE_METRE.);
#3=IFCSIUNIT(*,.LENGTHUNIT.,$,.METRE.);
#4=IFCSIUNIT(*,.PLANEANGLEUNIT.,$,.RADIAN.);
#5=IFCDIMENSIONALEXPONENTS(0,0,0,0,0,0,0);
#6=IFCMEASUREWITHUNIT(IFCPLANEANGLEMEASURE(0.017453292519943295),#4);
#7=IFCCONVERSIONBASEDUNIT(#5,.PLANEANGLEUNIT.,'DEGREE',#6);
#8=IFCUNITASSIGNMENT((#1,#2,#7));
#9=IFCPROJECT('0000000000000000000009',$,'P',$,$,$,$,$,#8);
#10=IFCBUILDINGSTOREY('000000000000000000000A',$,'1',$,$,$,$,$,.ELEMENT.,3000.);
#11=IFCWALL('000000000000000000000B',$,'W',$,$,$,$,$,$);
#20=IFCPROPERTYSINGLEVALUE('Width',$,IFCPOSITIVELENGTHMEASURE(240.),$);
#21=IFCPROPERTYSINGLEVALUE('Height',$,IFCLENGTHMEASURE(2.5),#3);
#22=IFCPROPERTYSINGLEVALUE('Area',$,IFCAREAMEASURE(12.5),$);
#23=IFCPROPERTYSINGLEVALUE('Slope',$,IFCPLANEANGLEMEASURE(90.),$);
#24=IFCPROPERTYSINGLEVALUE('Share',$,IFCPOSITIVERATIOMEASURE(0.5),$);
#25=IFCPROPERTYSINGLEVALUE('ThermalTransmittance',$,IFCTHERMALTRANSMITTANCEMEASURE(0.24),$);
#26=IFCPROPERTYSINGLEVALUE('Count',$,IFCINTEGER(3),#3);
#30=IFCPROPERTYSET('000000000000000000000U',$,'Pset_Test',$,(#20,#21,#22,#23,#24,#25,#26));
#31=IFCRELDEFINESBYPROPERTIES('000000000000000000000V',$,$,$,(#11),#30);
";

fn session() -> EvidenceSession {
    let bytes = format!(
        "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION((''),'2;1');\nFILE_NAME('n','t',(''),(''),'p','o','a');\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n{DATA}ENDSEC;\nEND-ISO-10303-21;\n"
    );
    import_ifc_session("model.ifc", bytes.as_bytes()).unwrap()
}

fn resolve(
    local: &str,
    set: &str,
    name: &str,
) -> Result<PropertyResolution, PropertyResolutionError> {
    let object = ObjectId::new(SourceId::new("ifc-step", "model.ifc").unwrap(), local).unwrap();
    let request = PropertyRequest::try_new(object, Some(set.into()), name).unwrap();
    session()
        .service::<PropertyResolutionServiceHandle>()
        .unwrap()
        .resolve(&request)
}

fn value(local: &str, set: &str, name: &str) -> PropertyValue {
    match resolve(local, set, name).unwrap() {
        PropertyResolution::Present(resolved) => resolved.property().value.clone(),
        PropertyResolution::Absent(_) => panic!("{name} is absent"),
    }
}

fn quantity(value: PropertyValue) -> (f64, QuantityDimension) {
    match value {
        PropertyValue::Quantity { value, dimension } => (value, dimension),
        other => panic!("not a quantity: {other:?}"),
    }
}

fn close(actual: f64, expected: f64) -> bool {
    (actual - expected).abs() <= 1e-12 * expected.abs().max(1.0)
}

#[test]
fn a_project_default_unit_converts_to_metres() {
    let (width, dimension) = quantity(value("#11", "Pset_Test", "Width"));
    assert_eq!(dimension, QuantityDimension::Length);
    assert!(close(width, 0.24), "{width}");
    // The storey's elevation attribute takes the same project unit.
    let (elevation, dimension) = quantity(value("#10", ATTRIBUTE_SET, "Elevation"));
    assert_eq!(dimension, QuantityDimension::Length);
    assert!(close(elevation, 3.0), "{elevation}");
}

#[test]
fn an_explicit_unit_wins_over_the_project_default() {
    let (height, _) = quantity(value("#11", "Pset_Test", "Height"));
    assert!(close(height, 2.5), "{height}");
}

#[test]
fn areas_and_angles_keep_their_own_dimension() {
    assert_eq!(
        quantity(value("#11", "Pset_Test", "Area")),
        (12.5, QuantityDimension::Area)
    );
    let (slope, dimension) = quantity(value("#11", "Pset_Test", "Slope"));
    assert_eq!(dimension, QuantityDimension::PlaneAngle);
    assert!(close(slope, std::f64::consts::FRAC_PI_2), "{slope}");
}

#[test]
fn a_ratio_is_a_plain_number() {
    assert_eq!(
        value("#11", "Pset_Test", "Share"),
        PropertyValue::Decimal(0.5)
    );
}

#[test]
fn a_measure_without_any_applicable_unit_is_refused() {
    // The project assigns no thermal transmittance unit: the value is not
    // read, only its declared type is answered.
    assert!(matches!(
        resolve("#11", "Pset_Test", "ThermalTransmittance"),
        Err(PropertyResolutionError::UnreadableValue(unreadable))
            if unreadable.data_type() == "IFCTHERMALTRANSMITTANCEMEASURE"
                && unreadable.reason().contains("IFCTHERMALTRANSMITTANCEMEASURE")
    ));
}

#[test]
fn a_unit_on_a_plain_scalar_is_still_refused() {
    assert_eq!(
        resolve("#11", "Pset_Test", "Count"),
        Err(PropertyResolutionError::InexactEvidence)
    );
}

/// The wall's `SoundLevel` in a model of `schema` whose project assigns the
/// length unit and `assigned`, `records` among its records, and whose
/// property states `value` with `unit`.
fn level(
    schema: &str,
    records: &str,
    assigned: &str,
    value: &str,
    unit: &str,
) -> Result<PropertyValue, String> {
    let bytes = format!(
        "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION((''),'2;1');\nFILE_NAME('n','t',(''),(''),'p','o','a');\nFILE_SCHEMA(('{schema}'));\nENDSEC;\nDATA;\n\
         #3=IFCSIUNIT(*,.LENGTHUNIT.,$,.METRE.);\n{records}\
         #8=IFCUNITASSIGNMENT((#3{assigned}));\n\
         #9=IFCPROJECT('0000000000000000000009',$,'P',$,$,$,$,$,#8);\n\
         #11=IFCWALL('000000000000000000000B',$,'W',$,$,$,$,$,$);\n\
         #20=IFCPROPERTYSINGLEVALUE('SoundLevel',$,{value},{unit});\n\
         #30=IFCPROPERTYSET('000000000000000000000U',$,'Pset_Test',$,(#20));\n\
         #31=IFCRELDEFINESBYPROPERTIES('000000000000000000000V',$,$,$,(#11),#30);\n\
         ENDSEC;\nEND-ISO-10303-21;\n"
    );
    let object = ObjectId::new(SourceId::new("ifc-step", "model.ifc").unwrap(), "#11").unwrap();
    let request = PropertyRequest::try_new(object, Some("Pset_Test".into()), "SoundLevel").unwrap();
    match import_ifc_session("model.ifc", bytes.as_bytes())
        .unwrap()
        .service::<PropertyResolutionServiceHandle>()
        .unwrap()
        .resolve(&request)
    {
        Ok(PropertyResolution::Present(resolved)) => Ok(resolved.property().value.clone()),
        Ok(PropertyResolution::Absent(_)) => panic!("the level is absent"),
        Err(PropertyResolutionError::UnreadableValue(unreadable)) => {
            Err(unreadable.reason().to_owned())
        }
        Err(error) => Err(error.to_string()),
    }
}

/// A decibel, named as a unit without dimensions, and a derived unit of it
/// for each level measure; and units that are none.
const LEVEL_UNITS: &str = "\
#40=IFCDIMENSIONALEXPONENTS(0,0,0,0,0,0,0);
#41=IFCCONTEXTDEPENDENTUNIT(#40,.USERDEFINED.,'Decibel');
#42=IFCDERIVEDUNITELEMENT(#41,1);
#43=IFCDERIVEDUNIT((#42),.SOUNDPRESSURELEVELUNIT.,$);
#44=IFCDERIVEDUNIT((#42),.SOUNDPOWERLEVELUNIT.,$);
#45=IFCSIUNIT(*,.PRESSUREUNIT.,$,.PASCAL.);
#46=IFCDERIVEDUNITELEMENT(#45,1);
#47=IFCDERIVEDUNIT((#46),.SOUNDPRESSURELEVELUNIT.,$);
#48=IFCDERIVEDUNITELEMENT(#41,2);
#49=IFCDERIVEDUNIT((#48),.SOUNDPRESSURELEVELUNIT.,$);
#50=IFCDERIVEDUNIT((#42,#46),.SOUNDPRESSURELEVELUNIT.,$);
#51=IFCCONTEXTDEPENDENTUNIT(#40,.USERDEFINED.,'neper');
#52=IFCDIMENSIONALEXPONENTS(1,0,0,0,0,0,0);
#53=IFCCONTEXTDEPENDENTUNIT(#52,.USERDEFINED.,'dB');
";

/// Levels are read in decibels where the project assigns their unit no
/// other, in every release that defines them.
#[test]
fn a_sound_level_is_read_in_decibels() {
    let decibels = |value: f64| {
        Ok(PropertyValue::Quantity {
            value,
            dimension: QuantityDimension::Level,
        })
    };
    for schema in ["IFC4", "IFC4X3_ADD2"] {
        // IFC4X3 gives a derived unit a name.
        let units = if schema == "IFC4" {
            LEVEL_UNITS.to_owned()
        } else {
            LEVEL_UNITS.replace("LEVELUNIT.,$)", "LEVELUNIT.,$,$)")
        };
        for (measure, assigned) in [
            ("IFCSOUNDPRESSURELEVELMEASURE", ",#43"),
            ("IFCSOUNDPOWERLEVELMEASURE", ",#44"),
        ] {
            let value = format!("{measure}(52.5)");
            // None assigned; a decibel; the other level's unit; an explicit
            // decibel, plain or derived.
            for (assigned, unit) in [
                ("", "$"),
                (assigned, "$"),
                ("", "#41"),
                ("", &assigned[1..]),
            ] {
                assert_eq!(
                    level(schema, &units, assigned, &value, unit),
                    decibels(52.5),
                    "{schema} {measure} {assigned} {unit}"
                );
            }
        }
    }
    let pressure = "IFCSOUNDPRESSURELEVELMEASURE(-3.)";
    assert_eq!(
        level("IFC4", LEVEL_UNITS, ",#44", pressure, "$"),
        decibels(-3.0)
    );
}

#[test]
fn a_sound_level_in_another_unit_is_refused_with_the_reason() {
    let pressure = "IFCSOUNDPRESSURELEVELMEASURE(52.)";
    for (assigned, unit, expected) in [
        (
            ",#47",
            "$",
            "the project's unit #47 is no decibel: it is an IFCSIUNIT",
        ),
        (",#49", "$", "derived from a power of a unit"),
        (",#50", "$", "derived from several units"),
        (",#43,#47", "$", "DuplicateProjectUnit"),
        ("", "#45", "its unit #45 is no decibel: it is an IFCSIUNIT"),
        ("", "#51", "it is named `neper`"),
        ("", "#53", "`dB` states dimensions"),
        ("", "#44", "its unit #44 is no SOUNDPRESSURELEVELUNIT"),
    ] {
        let refused = level("IFC4", LEVEL_UNITS, assigned, pressure, unit).unwrap_err();
        assert!(
            refused.contains(expected) && refused.contains("IFCSOUNDPRESSURELEVELMEASURE"),
            "{assigned} {unit}: {refused}"
        );
    }
    // IFC2X3 defines no level measure; a pH is logarithmic too, and none.
    assert!(level("IFC2X3", "", "", pressure, "$").is_err());
    assert!(level("IFC4", "", "", "IFCPHMEASURE(7.)", "$").is_err());
}

/// What the bundled releases say of the two measures: IFC4 and later define
/// them and an `IfcDerivedUnitEnum` constant each, IFC2X3 neither.
#[test]
fn the_releases_define_level_units_with_the_level_measures() {
    use ifc_schema::{SchemaVersion, TypeKind, for_version};
    for (version, defined) in [
        (SchemaVersion::Ifc2x3, false),
        (SchemaVersion::Ifc4, true),
        (SchemaVersion::Ifc4x3, true),
    ] {
        let schema = for_version(version).unwrap();
        let units = schema.type_def("IFCDERIVEDUNITENUM").unwrap();
        let TypeKind::Enumeration(units) = &units.kind else {
            panic!("an enumeration");
        };
        for (measure, unit) in [
            ("IFCSOUNDPRESSURELEVELMEASURE", "SOUNDPRESSURELEVELUNIT"),
            ("IFCSOUNDPOWERLEVELMEASURE", "SOUNDPOWERLEVELUNIT"),
        ] {
            assert_eq!(schema.type_def(measure).is_some(), defined, "{measure}");
            assert_eq!(
                units.iter().any(|known| known.eq_ignore_ascii_case(unit)),
                defined,
                "{unit}"
            );
        }
    }
}
