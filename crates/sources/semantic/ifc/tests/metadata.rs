//! What a file states about itself: its authoring applications, from
//! `IfcOwnerHistory`, its project's name and its schema.
#![allow(missing_docs)]

use axioval_engine::SourceMetadata;
use axioval_ifc::import_ifc_session;
use axioval_ir::SourceId;
use axioval_ir::contract::SourceField;

const PEOPLE: &str = "\
#40=IFCPERSON($,'Doe','Jane',$,$,$,$,$);
#41=IFCORGANIZATION($,'Firm',$,$,$);
#42=IFCPERSONANDORGANIZATION(#40,#41,$);
";

fn file(schema: &str, data: &str) -> Vec<u8> {
    format!(
        "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION((''),'2;1');\nFILE_NAME('n','t',(''),(''),'p','o','a');\nFILE_SCHEMA(('{schema}'));\nENDSEC;\nDATA;\n{PEOPLE}{data}#99=IFCWALL('0000000000000000000099',$,$,$,$,$,$,$,$);\nENDSEC;\nEND-ISO-10303-21;\n"
    )
    .into_bytes()
}

fn metadata(schema: &str, data: &str) -> Option<SourceMetadata> {
    let session = import_ifc_session("m.ifc", &file(schema, data)).unwrap();
    let source = SourceId::new("ifc-step", "m.ifc").unwrap();
    session.source_metadata(&source).cloned()
}

fn values(metadata: &SourceMetadata, field: SourceField) -> Option<Vec<&str>> {
    metadata
        .values(field)
        .map(|values| values.iter().map(String::as_str).collect())
}

#[test]
fn owning_applications_and_the_project_name_are_read() {
    let data = "\
#43=IFCAPPLICATION(#41,'2024','Modeller Architecture 2024','MA');
#44=IFCAPPLICATION(#41,'1.0','Converter','CV');
#45=IFCOWNERHISTORY(#42,#43,$,.ADDED.,$,$,$,0);
#46=IFCOWNERHISTORY(#42,#44,$,.ADDED.,$,$,$,0);
#47=IFCOWNERHISTORY(#42,#43,$,.ADDED.,$,$,$,0);
#3=IFCPROJECT('0000000000000000000003',#45,'Clinic',$,$,$,$,$,$);
";
    let metadata = metadata("IFC4", data).unwrap();
    assert_eq!(
        values(&metadata, SourceField::Application),
        Some(vec!["Converter", "Modeller Architecture 2024"])
    );
    assert_eq!(
        values(&metadata, SourceField::Project),
        Some(vec!["Clinic"])
    );
    // The schema is the snapshot's and the file name the host's.
    assert_eq!(metadata.values(SourceField::Schema), None);
    assert_eq!(metadata.values(SourceField::FileName), None);
}

#[test]
fn ifc2x3_owner_histories_are_read_through_their_release() {
    let data = "\
#43=IFCAPPLICATION(#41,'2010','Modeller Structure 2010','MS');
#45=IFCOWNERHISTORY(#42,#43,$,.ADDED.,$,$,$,0);
";
    let metadata = metadata("IFC2X3", data).unwrap();
    assert_eq!(
        values(&metadata, SourceField::Application),
        Some(vec!["Modeller Structure 2010"])
    );
    // No project: the file states none.
    assert_eq!(values(&metadata, SourceField::Project), Some(vec![]));
}

#[test]
fn a_file_without_owner_histories_states_no_application() {
    let metadata = metadata("IFC4", "").unwrap();
    assert_eq!(values(&metadata, SourceField::Application), Some(vec![]));
}

#[test]
fn an_unreadable_application_leaves_the_field_unread() {
    // The owning application is not an `IfcApplication`.
    let data = "#45=IFCOWNERHISTORY(#42,#41,$,.ADDED.,$,$,$,0);\n";
    let metadata = metadata("IFC4", data).unwrap();
    assert_eq!(metadata.values(SourceField::Application), None);
    assert_eq!(values(&metadata, SourceField::Project), Some(vec![]));
}

#[test]
fn the_header_time_stamp_is_read_as_written() {
    // The fixture header's time stamp is `t`, not a date-time: still read.
    let metadata = metadata("IFC4", "").unwrap();
    assert_eq!(values(&metadata, SourceField::Timestamp), Some(vec!["t"]));
    let session = import_ifc_session(
        "m.ifc",
        &String::from_utf8(file("IFC4", ""))
            .unwrap()
            .replace("'n','t'", "'n','2024-01-15T10:20:30'")
            .into_bytes(),
    )
    .unwrap();
    let source = SourceId::new("ifc-step", "m.ifc").unwrap();
    assert_eq!(
        values(
            session.source_metadata(&source).unwrap(),
            SourceField::Timestamp
        ),
        Some(vec!["2024-01-15T10:20:30"])
    );
}

/// The header's description, author and organisation and the project's
/// units, each as the file states it (#599).
#[test]
fn the_view_definition_units_and_author_are_read() {
    let read = |schema: &str, header: &str, data: &str| {
        let text = String::from_utf8(file(schema, data)).unwrap().replace(
            "FILE_DESCRIPTION((''),'2;1');\nFILE_NAME('n','t',(''),(''),",
            header,
        );
        let session = import_ifc_session("m.ifc", text.as_bytes()).unwrap();
        let source = SourceId::new("ifc-step", "m.ifc").unwrap();
        session.source_metadata(&source).unwrap().clone()
    };
    let project = |units: &str| {
        format!(
            "#3=IFCPROJECT('0000000000000000000003',$,'P',$,$,$,$,$,#4);\n{units}\
             #20=IFCDIMENSIONALEXPONENTS(1,0,0,0,0,0,0);\n"
        )
    };
    let metric = project(
        "#4=IFCUNITASSIGNMENT((#5,#6,#7,#8));\n\
         #5=IFCSIUNIT(*,.LENGTHUNIT.,.MILLI.,.METRE.);\n\
         #6=IFCSIUNIT(*,.AREAUNIT.,$,.SQUARE_METRE.);\n\
         #7=IFCSIUNIT(*,.VOLUMEUNIT.,.DECI.,.CUBIC_METRE.);\n\
         #8=IFCMONETARYUNIT('EUR');\n",
    );
    let header = "FILE_DESCRIPTION(('ViewDefinition [ReferenceView_V1.2, DesignTransferView]','Comment [x]'),'2;1');\nFILE_NAME('n','t',('Jane Doe','John Roe'),('Firm'),";
    for schema in ["IFC4", "IFC4X3_ADD2"] {
        let metadata = read(schema, header, &metric);
        for (field, expected) in [
            (
                SourceField::ViewDefinition,
                vec!["DesignTransferView", "ReferenceView_V1.2"],
            ),
            (SourceField::Author, vec!["Jane Doe", "John Roe"]),
            (SourceField::Organization, vec!["Firm"]),
            (SourceField::LengthUnit, vec!["millimetre"]),
            (SourceField::AreaUnit, vec!["square metre"]),
            (SourceField::VolumeUnit, vec!["cubic decimetre"]),
        ] {
            assert_eq!(
                values(&metadata, field),
                Some(expected),
                "{schema} {field:?}"
            );
        }
        // The host's to state.
        assert_eq!(metadata.values(SourceField::FileSize), None);
    }
    let imperial = project(
        "#4=IFCUNITASSIGNMENT((#5));\n\
         #5=IFCCONVERSIONBASEDUNIT(#20,.LENGTHUNIT.,'FOOT',#6);\n\
         #6=IFCMEASUREWITHUNIT(IFCLENGTHMEASURE(0.3048),#7);\n\
         #7=IFCSIUNIT(*,.LENGTHUNIT.,$,.METRE.);\n",
    );
    let header = "FILE_DESCRIPTION(('viewDefinition[CoordinationView]'),'2;1');\nFILE_NAME('n','t',(''),(''),";
    let metadata = read("IFC2X3", header, &imperial);
    assert_eq!(
        values(&metadata, SourceField::ViewDefinition),
        Some(vec!["CoordinationView"])
    );
    assert_eq!(
        values(&metadata, SourceField::LengthUnit),
        Some(vec!["foot"])
    );
    // Stated nowhere: none, not unread.
    for field in [
        SourceField::AreaUnit,
        SourceField::Author,
        SourceField::Organization,
    ] {
        assert_eq!(values(&metadata, field), Some(vec![]), "{field:?}");
    }
    let plain = "FILE_DESCRIPTION((''),'2;1');\nFILE_NAME('n','t',(''),(''),";
    assert_eq!(
        values(&read("IFC4", plain, &metric), SourceField::ViewDefinition),
        Some(vec![])
    );
}
