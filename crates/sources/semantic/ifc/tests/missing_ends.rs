//! Which objects a relationship instance omitting a required end may omit
//! (#505), read from each release's schema and the instance's own statement.

use std::sync::Arc;

use axioval_engine::{
    EdgeEnd, IncompleteEdge, RelationshipKind, RelationshipSelectionServiceHandle,
    SemanticRelationship,
};
use axioval_ifc::import_ifc_session;
use axioval_ir::SourceId;

/// Space #1, wall #2, virtual element #3, opening #4 and storey #5, with
/// `boundaries` beside them.
fn incomplete(schema: &str, boundaries: &str) -> Option<Arc<[IncompleteEdge]>> {
    let (space, wall, virtual_, opening) = match schema {
        "IFC2X3" => (".INTERNAL.,$", "", "", ""),
        "IFC4" => (".INTERNAL.,$", ",$", "", ",$"),
        _ => (".INTERNAL.,$", ",$", ",$", ",$"),
    };
    let ifc = format!(
        "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION((''),'2;1');\n\
         FILE_NAME('n','t',(''),(''),'p','o','a');\nFILE_SCHEMA(('{schema}'));\nENDSEC;\nDATA;\n\
         #1=IFCSPACE('0000000000000000000001',$,$,$,$,$,$,$,.ELEMENT.,{space});\n\
         #2=IFCWALL('0000000000000000000002',$,$,$,$,$,$,${wall});\n\
         #3=IFCVIRTUALELEMENT('0000000000000000000003',$,$,$,$,$,$,${virtual_});\n\
         #4=IFCOPENINGELEMENT('0000000000000000000004',$,$,$,$,$,$,${opening});\n\
         #5=IFCBUILDINGSTOREY('0000000000000000000005',$,$,$,$,$,$,$,.ELEMENT.,$);\n\
         {boundaries}ENDSEC;\nEND-ISO-10303-21;\n"
    );
    let session = import_ifc_session("model.ifc", ifc.as_bytes()).unwrap();
    session
        .service::<RelationshipSelectionServiceHandle>()
        .unwrap()
        .incomplete_edges(
            &RelationshipKind::SpaceBoundary.relationship(),
            &SourceId::new("ifc-step", "model.ifc").unwrap(),
        )
}

fn boundary(space: &str, element: &str, kind: &str) -> String {
    format!(
        "#10=IFCRELSPACEBOUNDARY('0000000000000000000010',$,$,$,{space},{element},$,\
         {kind},.INTERNAL.);\n"
    )
}

fn end(end: &EdgeEnd) -> (bool, Vec<String>) {
    let (omitted, objects) = match end {
        EdgeEnd::Stated(objects) => (false, objects.as_slice()),
        EdgeEnd::Omitted(objects) => (true, objects.as_ref()),
    };
    (
        omitted,
        objects.iter().map(|id| id.local_id.clone()).collect(),
    )
}

fn ids(omitted: bool, objects: &[&str]) -> (bool, Vec<String>) {
    (
        omitted,
        objects.iter().map(|local| (*local).to_owned()).collect(),
    )
}

#[test]
fn a_boundary_without_its_element_admits_what_it_states_itself_to_be() {
    for schema in ["IFC4", "IFC4X3_ADD2"] {
        for (kind, admitted) in [
            // Given by a virtual element or an opening, never by a wall.
            (".VIRTUAL.", &["#3", "#4"][..]),
            // The schema bars only the virtual element here; every element
            // is kept, and a space or storey is none.
            (".PHYSICAL.", &["#2", "#3", "#4"]),
            (".NOTDEFINED.", &["#2", "#3", "#4"]),
            // Omitted itself, it states nothing.
            ("$", &["#2", "#3", "#4"]),
        ] {
            let edges = incomplete(schema, &boundary("#1", "$", kind)).unwrap();
            let [edge] = edges.as_ref() else {
                panic!("one edge expected: {edges:?}");
            };
            assert_eq!(end(&edge.relating), ids(false, &["#1"]));
            assert_eq!(end(&edge.related), ids(true, admitted), "{schema} {kind}");
            assert_eq!(
                edge.instance,
                "`IfcRelSpaceBoundary` #10 omits its required `RelatedBuildingElement`"
            );
        }
    }
}

#[test]
fn an_ifc2x3_boundary_may_leave_its_element_unset_but_not_its_space() {
    // `RelatedBuildingElement` is optional there: nothing is omitted.
    let edges = incomplete("IFC2X3", &boundary("#1", "$", ".VIRTUAL.")).unwrap();
    assert!(edges.is_empty(), "{edges:?}");
    let edges = incomplete("IFC2X3", &boundary("$", "#2", ".PHYSICAL.")).unwrap();
    let [edge] = edges.as_ref() else {
        panic!("one edge expected: {edges:?}");
    };
    assert_eq!(end(&edge.relating), ids(true, &["#1"]));
    assert_eq!(end(&edge.related), ids(false, &["#2"]));
}

#[test]
fn complete_boundaries_are_not_listed_and_a_malformed_type_tells_nothing() {
    let edges = incomplete("IFC4", &boundary("#1", "#2", ".PHYSICAL.")).unwrap();
    assert!(edges.is_empty(), "{edges:?}");
    let both = incomplete("IFC4", &boundary("$", "$", ".VIRTUAL.")).unwrap();
    assert_eq!(end(&both[0].relating), ids(true, &["#1"]));
    assert_eq!(end(&both[0].related), ids(true, &["#3", "#4"]));
    // A dangling end refuses the type as a whole.
    assert!(incomplete("IFC4", &boundary("#1", "#99", ".PHYSICAL.")).is_none());
    // So does an unknown identity.
    let session = import_ifc_session(
        "model.ifc",
        "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION((''),'2;1');\n\
         FILE_NAME('n','t',(''),(''),'p','o','a');\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n\
         #1=IFCWALL('0000000000000000000001',$,$,$,$,$,$,$,$);\nENDSEC;\nEND-ISO-10303-21;\n"
            .as_bytes(),
    )
    .unwrap();
    let service = session
        .service::<RelationshipSelectionServiceHandle>()
        .unwrap();
    let source = SourceId::new("ifc-step", "model.ifc").unwrap();
    let unknown = SemanticRelationship::try_new("IfcRelNothing").unwrap();
    assert!(service.incomplete_edges(&unknown, &source).is_none());
}
