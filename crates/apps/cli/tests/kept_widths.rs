//! The example host that lists clear widths from kept measurements (#690).

#[path = "../examples/clear_widths.rs"]
mod example;
mod generated;

use axioval::engine::KeptMeasurements;
use serde_json::json;

/// Three rooms with furniture, whose narrowest ways a rule asks for.
#[test]
fn the_example_lists_the_widths_the_check_measured() {
    let named =
        |id: &str| json!({"id": id, "name": {"default": id}, "version": "1.0.0", "authors": []});
    let definitions = json!({
        "schemaVersion": "0.3.0", "package": named("axioval:widths.definitions"),
        "objectTypes": {"axioval:widths.space": {
            "id": "axioval:widths.space", "name": {"default": "Room"}, "citations": [],
            "externalNames": [{"typeSystem": axioval::ifc::IFC4_TYPE_SYSTEM, "name": "IfcSpace"}]}},
        "definitions": {"axioval:widths.expression": {
            "id": "axioval:widths.expression", "name": {"default": "Expression"},
            "citations": [], "tags": [], "capability": "axioval:capability.expression",
            "parameters": {"requirement": {"id": "requirement", "name": {"default": "Requirement"},
                                           "kind": "expression", "required": true}}}}
    });
    let width = "narrowest_width;band_to=2;on=floor;user_width=0.6;obstacles=IfcFurniture,IfcWall";
    let ruleset = json!({
        "schemaVersion": "0.3.0", "package": named("axioval:widths"),
        "definitionPackages": ["axioval:widths.definitions"],
        "root": {"id": "widths", "name": {"default": "Widths"}, "rules": [{
            "id": "narrowest", "definitionId": "axioval:widths.expression",
            "name": {"default": "Narrowest way"}, "severity": "error", "citations": [], "tags": [],
            "applicability": {"kind": "entityType", "objectType": "axioval:widths.space",
                              "includeSubtypes": true},
            "parameters": {"requirement": {"type": "expression", "value": {
                "kind": "compare", "operator": "greaterThanOrEquals",
                "left": {"kind": "property", "propertySet": "axioval:measured", "property": width},
                "right": {"kind": "literal",
                          "value": {"type": "quantity", "value": 0.9, "unit": "m"}}}}}}]}
    });
    let model = generated::building(1);
    let kept = KeptMeasurements::new();
    let list = || {
        let (definitions, ruleset) = (definitions.to_string(), ruleset.to_string());
        example::clear_widths(model.as_bytes(), &definitions, &ruleset, &kept).unwrap()
    };
    let widths = list();
    assert_eq!(widths.lines().count(), 3, "one a room: {widths}");
    for line in widths.lines() {
        assert!(line.contains(" m clear, measured from "), "{line}");
    }
    kept.take_statistics();
    assert_eq!(list(), widths);
    assert!(kept.statistics().iter().all(|one| one.measured == 0));
}
