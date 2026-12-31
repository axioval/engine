//! What the parameters of measured values and the options of a choice are called
//! (#664).
//!
//! A parameter is labelled by its key, as one key means one thing in every value,
//! and an option by its word, or by the key it is chosen for where the same word
//! means something else there. The keywords themselves are what a rule states.

use super::{LocalizedText, MeasuredParameterKind, en_de};

/// A keyword and its label in English and German.
type Label = (&'static str, &'static [LocalizedText]);

/// The label of a parameter `key` of this kind.
#[must_use]
pub fn parameter_label(key: &str, kind: MeasuredParameterKind) -> &'static [LocalizedText] {
    // A place measured to and a station a range runs to are two things.
    if key == "to" && matches!(kind, MeasuredParameterKind::Objects) {
        return TO_OBJECTS;
    }
    find(PARAMETERS, key)
}

/// The label of an option of a choice named `key`.
#[must_use]
pub fn option_label(key: &str, option: &str) -> &'static [LocalizedText] {
    OPTIONS_OF
        .iter()
        .find(|(of, its, _)| *of == key && *its == option)
        .map_or_else(|| find(OPTIONS, option), |(_, _, label)| *label)
}

fn find(labels: &'static [Label], word: &str) -> &'static [LocalizedText] {
    labels
        .binary_search_by_key(&word, |(known, _)| known)
        .map_or(&[], |index| labels[index].1)
}

const TO_OBJECTS: &[LocalizedText] = &en_de("To", "Zu");

/// Every parameter's label by its key, sorted.
const PARAMETERS: &[Label] = &[
    ("access", &en_de("Path to the spaces", "Weg zu den Räumen")),
    (
        "access_path",
        &en_de("Path to the spaces", "Weg zu den Räumen"),
    ),
    (
        "across_sources",
        &en_de("Across sources", "Über Quellen hinweg"),
    ),
    (
        "aisle_reach",
        &en_de("Reach for aisles", "Reichweite für Fahrgassen"),
    ),
    ("aisles", &en_de("Aisles", "Fahrgassen")),
    ("align", &en_de("Alignment", "Ausrichtung")),
    ("alignment", &en_de("Alignments", "Achsen")),
    (
        "allowed_intruders",
        &en_de("Allowed intruders", "Erlaubte Eindringlinge"),
    ),
    ("along", &en_de("Along", "Entlang")),
    ("anchor", &en_de("Path from the anchor", "Weg vom Anker")),
    (
        "anchor_key",
        &en_de("Key of the anchor", "Schlüssel des Ankers"),
    ),
    ("anchor_selector", &en_de("Anchors", "Anker")),
    ("angle", &en_de("Angle", "Winkel")),
    (
        "angle_tolerance",
        &en_de("Tolerance of the angle", "Winkeltoleranz"),
    ),
    ("applies_when", &en_de("Applies when", "Gilt wenn")),
    ("area_mode", &en_de("How areas count", "Wie Flächen zählen")),
    (
        "area_property",
        &en_de("Property of the area", "Eigenschaft der Fläche"),
    ),
    ("at", &en_de("At", "An")),
    ("at_least", &en_de("At least", "Mindestens")),
    ("axis", &en_de("Axis", "Achse")),
    (
        "axis_tolerance",
        &en_de("Tolerance of the axis", "Toleranz der Achse"),
    ),
    (
        "back",
        &en_de("Distance of the eye", "Entfernung des Auges"),
    ),
    ("band_from", &en_de("Band from", "Band von")),
    ("band_from_metres", &en_de("Band from", "Band von")),
    ("band_to", &en_de("Band to", "Band bis")),
    ("band_to_metres", &en_de("Band to", "Band bis")),
    (
        "barrier_gap",
        &en_de("Gap between barriers", "Lücke zwischen Umwehrungen"),
    ),
    (
        "barrier_opening",
        &en_de("Opening in a barrier", "Öffnung in einer Umwehrung"),
    ),
    ("barriers", &en_de("Barriers", "Umwehrungen")),
    ("below", &en_de("Narrower than", "Schmaler als")),
    ("between", &en_de("Between", "Zwischen")),
    ("blockers", &en_de("Blocking objects", "Hindernde Objekte")),
    ("bodies", &en_de("Bodies", "Körper")),
    ("both_sides", &en_de("On both sides", "Auf beiden Seiten")),
    ("bottom", &en_de("Lowest board", "Unterster Boden")),
    (
        "bottom_elements",
        &en_de("Elements below", "Bauteile unten"),
    ),
    (
        "bounding",
        &en_de("Bounding objects", "Umgrenzende Objekte"),
    ),
    (
        "break_doors",
        &en_de("Doors at breaks", "Türen an Unterbrechungen"),
    ),
    (
        "bridge",
        &en_de("Bridged breaks", "Überbrückte Unterbrechungen"),
    ),
    ("by", &en_de("Counterparts", "Gegenstücke")),
    ("candidates", &en_de("Candidates", "Kandidaten")),
    ("cant", &en_de("Follows the cant", "Folgt der Überhöhung")),
    ("cap", &en_de("Cap", "Abschluss")),
    (
        "capacity_multiplier",
        &en_de("Factor of the capacity", "Faktor der Kapazität"),
    ),
    (
        "capacity_multiplier_property",
        &en_de("Property of the factor", "Eigenschaft des Faktors"),
    ),
    (
        "capacity_property",
        &en_de("Property of the capacity", "Eigenschaft der Kapazität"),
    ),
    (
        "case_sensitive",
        &en_de("Case-sensitive", "Groß- und Kleinschreibung"),
    ),
    ("cells", &en_de("Cells of the matrix", "Zellen der Matrix")),
    ("centre_line", &en_de("Centre line", "Mittellinie")),
    ("check", &en_de("Checked", "Geprüft")),
    (
        "check_entrance_width",
        &en_de("Check the entrance width", "Zugangsbreite prüfen"),
    ),
    ("chord", &en_de("Length of the chord", "Sehnenlänge")),
    ("cites", &en_de("Cited openings", "Genannte Öffnungen")),
    ("clear", &en_de("Clear height", "Lichte Höhe")),
    ("clear_height_metres", &en_de("Clear height", "Lichte Höhe")),
    (
        "clear_height_property",
        &en_de(
            "Property of the clear height",
            "Eigenschaft der lichten Höhe",
        ),
    ),
    (
        "clear_width_from_leaves",
        &en_de(
            "Clear width from the leaves",
            "Lichte Breite aus den Flügeln",
        ),
    ),
    (
        "clear_width_property",
        &en_de(
            "Property of the clear width",
            "Eigenschaft der lichten Breite",
        ),
    ),
    ("clearance", &en_de("Clearance", "Freihaltung")),
    ("clearance_metres", &en_de("Clearance", "Abstand")),
    (
        "climb_distance",
        &en_de("Distance for climbing", "Abstand zum Beklettern"),
    ),
    (
        "climb_height",
        &en_de("Height for climbing", "Höhe zum Beklettern"),
    ),
    (
        "climb_side",
        &en_de("Least side to stand on", "Mindestseite zum Stehen"),
    ),
    (
        "climbables",
        &en_de("Climbable objects", "Bekletterbare Objekte"),
    ),
    ("colour", &en_de("Colour", "Farbe")),
    (
        "combine_adjacent",
        &en_de("Join adjacent ones", "Angrenzende verbinden"),
    ),
    (
        "common_path_factor",
        &en_de("Factor of the common path", "Faktor des gemeinsamen Wegs"),
    ),
    (
        "compartment_overlap",
        &en_de(
            "Overlap with the compartment",
            "Überdeckung mit dem Abschnitt",
        ),
    ),
    (
        "compartment_path",
        &en_de("Path to the compartment", "Weg zum Abschnitt"),
    ),
    ("compartment_selector", &en_de("Compartments", "Abschnitte")),
    (
        "component_mode",
        &en_de("How components count", "Wie Bauteile zählen"),
    ),
    ("component_selector", &en_de("Components", "Bauteile")),
    ("connections", &en_de("Connections", "Verbindungen")),
    ("container_selector", &en_de("Containers", "Behälter")),
    (
        "content_kinds",
        &en_de("Kinds of the contents", "Arten des Inhalts"),
    ),
    ("contents", &en_de("Path to the contents", "Weg zum Inhalt")),
    ("corner", &en_de("Angle of a corner", "Winkel einer Ecke")),
    ("corridor", &en_de("Path to the corridor", "Weg zum Flur")),
    ("count", &en_de("Count", "Anzahl")),
    (
        "counterpart_extent",
        &en_de("Extent of a counterpart", "Ausdehnung eines Gegenstücks"),
    ),
    (
        "counterpart_radius_property",
        &en_de(
            "Property of the counterpart's radius",
            "Eigenschaft des Radius des Gegenstücks",
        ),
    ),
    (
        "counterpart_surface",
        &en_de("Surface of the counterpart", "Fläche des Gegenstücks"),
    ),
    ("counterparts", &en_de("Counterparts", "Gegenstücke")),
    ("cover", &en_de("Bands of cover", "Deckungsbereiche")),
    ("coverage", &en_de("Covered share", "Erfasster Anteil")),
    ("datum", &en_de("Datum", "Höhenbezug")),
    ("deduction", &en_de("Deduction", "Abzug")),
    ("depth", &en_de("Depth", "Tiefe")),
    ("depth_from", &en_de("Depth from", "Tiefe von")),
    ("depth_maximum", &en_de("Greatest depth", "Größte Tiefe")),
    ("depth_minimum", &en_de("Least depth", "Kleinste Tiefe")),
    (
        "depth_mode",
        &en_de("How the depth counts", "Wie die Tiefe zählt"),
    ),
    (
        "depth_slide_from",
        &en_de("Depth shifted from", "Tiefe verschoben von"),
    ),
    (
        "depth_slide_to",
        &en_de("Depth shifted to", "Tiefe verschoben bis"),
    ),
    ("derivation", &en_de("Derivation", "Ableitung")),
    ("derivations", &en_de("Derivations", "Ableitungen")),
    ("diameter", &en_de("Diameter", "Durchmesser")),
    ("diameter_metres", &en_de("Diameter", "Durchmesser")),
    ("dimensions", &en_de("Dimensions", "Bemaßungen")),
    ("direction", &en_de("Direction", "Richtung")),
    ("distance", &en_de("Distance", "Abstand")),
    ("distances", &en_de("Distances", "Abstände")),
    ("door_kinds", &en_de("Kinds of doors", "Arten der Türen")),
    ("door_path", &en_de("Path to the doors", "Weg zu den Türen")),
    ("door_selector", &en_de("Doors", "Türen")),
    (
        "door_type_defaults",
        &en_de("Defaults by door type", "Vorgaben je Türtyp"),
    ),
    ("door_width_metres", &en_de("Width of doors", "Türbreite")),
    ("doors", &en_de("Doors", "Türen")),
    (
        "duplicate_quantities",
        &en_de("Quantities of duplicates", "Mengen von Dubletten"),
    ),
    (
        "duplicate_tolerance_metres",
        &en_de("Tolerance of duplicates", "Toleranz von Dubletten"),
    ),
    ("edge", &en_de("Edge", "Kante")),
    (
        "edge_distance",
        &en_de("Distance from the edges", "Abstand von den Rändern"),
    ),
    (
        "edge_distance_maximum",
        &en_de(
            "Greatest distance from the edges",
            "Größter Abstand von den Rändern",
        ),
    ),
    ("elements", &en_de("Elements", "Bauteile")),
    ("elevation", &en_de("Elevation", "Höhenlage")),
    (
        "elevation_offset_metres",
        &en_de("Difference in elevation", "Höhenunterschied"),
    ),
    (
        "elevation_overlap",
        &en_de("Overlap in elevation", "Überdeckung in der Höhe"),
    ),
    (
        "elevation_property",
        &en_de("Property of the elevation", "Eigenschaft der Höhenlage"),
    ),
    ("end", &en_de("End", "Ende")),
    (
        "end_distance",
        &en_de("Distance from the ends", "Abstand von den Enden"),
    ),
    (
        "end_exempt_reach_metres",
        &en_de("Reach of exempt ends", "Reichweite ausgenommener Enden"),
    ),
    (
        "end_exempt_selector",
        &en_de("Exempt ends", "Ausgenommene Enden"),
    ),
    (
        "end_length_metres",
        &en_de("Length of an end", "Länge eines Endes"),
    ),
    (
        "end_obstructions",
        &en_de("Obstructed ends", "Verstellte Enden"),
    ),
    (
        "end_reach_metres",
        &en_de("Reach at an end", "Reichweite am Ende"),
    ),
    (
        "end_states",
        &en_de("States of the ends", "Zustände der Enden"),
    ),
    (
        "end_width_metres",
        &en_de("Width of an end", "Breite eines Endes"),
    ),
    ("ends", &en_de("Ends", "Enden")),
    (
        "entrance_path_width",
        &en_de("Width of the way in", "Breite des Zugangswegs"),
    ),
    (
        "entrance_tolerance_metres",
        &en_de("Tolerance at the entrance", "Toleranz am Zugang"),
    ),
    (
        "entrance_width",
        &en_de("Width of the entrance", "Breite des Zugangs"),
    ),
    ("envelope", &en_de("Envelope", "Umgrenzung")),
    (
        "every",
        &en_de("Length of a stretch", "Länge eines Abschnitts"),
    ),
    (
        "exclude_paths",
        &en_de("Ways to excluded ones", "Wege zu Ausgenommenen"),
    ),
    (
        "exclude_same_layer",
        &en_de("Leave out the same layer", "Gleiche Ebene ausnehmen"),
    ),
    (
        "exclude_same_system",
        &en_de("Leave out the same system", "Gleiches System ausnehmen"),
    ),
    (
        "exclude_target_property",
        &en_de("Property of excluded ones", "Eigenschaft Ausgenommener"),
    ),
    (
        "exit_count",
        &en_de("Number of exits", "Anzahl der Ausgänge"),
    ),
    (
        "exit_door_direction",
        &en_de("Direction of exit doors", "Richtung der Ausgangstüren"),
    ),
    (
        "exit_path",
        &en_de("Path to the exits", "Weg zu den Ausgängen"),
    ),
    ("exit_selector", &en_de("Exits", "Ausgänge")),
    ("exits", &en_de("Path to the exits", "Weg zu den Ausgängen")),
    (
        "external_property",
        &en_de("Property for outside", "Eigenschaft für außen"),
    ),
    ("eye_height", &en_de("Height of the eye", "Augenhöhe")),
    (
        "eye_offset",
        &en_de("Offset of the eye", "Versatz des Auges"),
    ),
    ("face", &en_de("Face", "Seite")),
    ("faces", &en_de("Faces", "Seiten")),
    ("facing", &en_de("Facing share", "Zugewandter Anteil")),
    ("factor", &en_de("Factor", "Faktor")),
    ("feature", &en_de("Feature", "Merkmal")),
    (
        "field_angle",
        &en_de("Angle of the field", "Öffnungswinkel des Felds"),
    ),
    (
        "field_angle_property",
        &en_de("Property of the angle", "Eigenschaft des Winkels"),
    ),
    ("field_axis", &en_de("Axis of the field", "Achse des Felds")),
    (
        "field_turn_property",
        &en_de("Property of the turn", "Eigenschaft der Drehung"),
    ),
    ("first", &en_de("First number", "Erste Nummer")),
    ("flag", &en_de("Flag", "Kennzeichen")),
    (
        "flag_default",
        &en_de("Default of the flag", "Vorgabe des Kennzeichens"),
    ),
    (
        "flag_path",
        &en_de("Path to the flag", "Weg zum Kennzeichen"),
    ),
    (
        "flag_sources",
        &en_de("Places of the flag", "Fundorte des Kennzeichens"),
    ),
    (
        "flagged_fraction",
        &en_de("Share where flagged", "Anteil bei Kennzeichen"),
    ),
    ("flights", &en_de("Flights", "Treppenläufe")),
    (
        "floor_path",
        &en_de("Path to the floor", "Weg zum Fußboden"),
    ),
    ("floors", &en_de("Floors", "Fußböden")),
    ("follow_chain", &en_de("Follow chains", "Ketten folgen")),
    (
        "footprint_offset_metres",
        &en_de("Offset of the footprint", "Zuschlag zum Grundriss"),
    ),
    (
        "footprint_path",
        &en_de("Path to the footprints", "Weg zu den Grundrissen"),
    ),
    ("footprints", &en_de("Footprints", "Grundrisse")),
    (
        "forbid_stairs",
        &en_de("Forbid stairs", "Treppen ausschließen"),
    ),
    ("fraction", &en_de("Share", "Anteil")),
    ("frame", &en_de("Frame", "Rahmen")),
    ("frame_width", &en_de("Width of the frame", "Rahmenbreite")),
    ("from", &en_de("From", "Von")),
    ("from_curb", &en_de("From the curb", "Ab der Aufkantung")),
    ("from_leaves", &en_de("From the leaves", "Aus den Flügeln")),
    (
        "front_axis",
        &en_de("Axis of the front", "Achse der Vorderseite"),
    ),
    (
        "front_overhang",
        &en_de("Front overhang", "Vorderer Überhang"),
    ),
    ("gap", &en_de("Gap", "Fuge")),
    ("gap_free", &en_de("Without gaps", "Lückenlos")),
    (
        "glazing_ratio_per",
        &en_de("Glazing share per", "Glasanteil je"),
    ),
    ("grade_by", &en_de("Graded by", "Eingestuft nach")),
    ("grid", &en_de("Grid", "Raster")),
    ("ground", &en_de("Height of the ground", "Geländehöhe")),
    ("group", &en_de("Group", "Gruppe")),
    ("group_by", &en_de("Grouped by", "Gruppiert nach")),
    (
        "group_key",
        &en_de("Key of the group", "Schlüssel der Gruppe"),
    ),
    (
        "group_key_1",
        &en_de("Key 1 of the group", "Schlüssel 1 der Gruppe"),
    ),
    (
        "group_key_2",
        &en_de("Key 2 of the group", "Schlüssel 2 der Gruppe"),
    ),
    (
        "group_key_3",
        &en_de("Key 3 of the group", "Schlüssel 3 der Gruppe"),
    ),
    ("group_path", &en_de("Path to the group", "Weg zur Gruppe")),
    (
        "group_property",
        &en_de("Property of the group", "Eigenschaft der Gruppe"),
    ),
    (
        "group_tolerance_metres",
        &en_de("Tolerance within a group", "Toleranz in einer Gruppe"),
    ),
    ("groups", &en_de("Groups", "Gruppen")),
    ("growth", &en_de("Growth", "Vergrößerung")),
    ("height", &en_de("Height", "Höhe")),
    (
        "height_axis",
        &en_de("Axis of the height", "Achse der Höhe"),
    ),
    ("height_maximum", &en_de("Greatest height", "Größte Höhe")),
    ("height_metres", &en_de("Height", "Höhe")),
    ("height_minimum", &en_de("Least height", "Kleinste Höhe")),
    (
        "height_mode",
        &en_de("How the height counts", "Wie die Höhe zählt"),
    ),
    (
        "height_reference",
        &en_de("Reference of the height", "Bezug der Höhe"),
    ),
    ("high", &en_de("Upper height", "Obere Höhe")),
    ("highest", &en_de("Highest level", "Oberstes Geschoss")),
    ("horizontal", &en_de("Horizontally", "Waagerecht")),
    (
        "horizontal_tolerance_metres",
        &en_de("Horizontal tolerance", "Waagerechte Toleranz"),
    ),
    ("host_path", &en_de("Path to the host", "Weg zum Träger")),
    ("host_selector", &en_de("Hosts", "Träger")),
    ("hosts", &en_de("Hosts", "Träger")),
    ("in", &en_de("In", "In")),
    ("increment", &en_de("Increment", "Schrittweite")),
    ("infill_above", &en_de("Infill above", "Ausfachung über")),
    ("inset", &en_de("Inset", "Einrückung")),
    (
        "intermediate",
        &en_de("Intermediate landings", "Zwischenpodeste"),
    ),
    (
        "intersection",
        &en_de("Greatest intersection", "Größte Durchdringung"),
    ),
    ("joint", &en_de("Joint", "Fuge")),
    ("key_1", &en_de("Key 1", "Schlüssel 1")),
    ("key_1_path", &en_de("Path to key 1", "Weg zu Schlüssel 1")),
    ("key_2", &en_de("Key 2", "Schlüssel 2")),
    ("key_2_path", &en_de("Path to key 2", "Weg zu Schlüssel 2")),
    ("key_3", &en_de("Key 3", "Schlüssel 3")),
    ("key_3_path", &en_de("Path to key 3", "Weg zu Schlüssel 3")),
    ("key_4", &en_de("Key 4", "Schlüssel 4")),
    ("key_4_path", &en_de("Path to key 4", "Weg zu Schlüssel 4")),
    ("kind", &en_de("Kind", "Art")),
    ("kinds", &en_de("Kinds", "Arten")),
    ("landing", &en_de("Landings", "Podeste")),
    (
        "landing_gap",
        &en_de("Gap to a landing", "Lücke zum Podest"),
    ),
    (
        "landing_width",
        &en_de("Width of a landing", "Podestbreite"),
    ),
    ("landings", &en_de("Landings", "Podeste")),
    (
        "lateral_offset",
        &en_de("Lateral offset", "Seitlicher Versatz"),
    ),
    ("layer", &en_de("Layers", "Schichten")),
    ("layout", &en_de("Layout", "Trassierung")),
    ("least_range", &en_de("Least range", "Kleinste Reichweite")),
    ("length", &en_de("Length", "Länge")),
    (
        "length_axis",
        &en_de("Axis of the length", "Achse der Länge"),
    ),
    ("length_metres", &en_de("Length", "Länge")),
    ("level", &en_de("Level", "Höhe")),
    (
        "level_over",
        &en_de("Length of the extension", "Länge des Überstands"),
    ),
    (
        "level_path",
        &en_de("Path to the level", "Weg zum Geschoss"),
    ),
    ("levels", &en_de("Levels", "Geschosse")),
    ("lift_selector", &en_de("Lifts", "Aufzüge")),
    (
        "light_area_table",
        &en_de("Table of light areas", "Tabelle der Lichtflächen"),
    ),
    (
        "light_size_tolerance",
        &en_de("Tolerance of the size", "Toleranz der Größe"),
    ),
    ("light_type", &en_de("Type of the window", "Fenstertyp")),
    ("light_type_path", &en_de("Path to the type", "Weg zum Typ")),
    ("limits", &en_de("Limits", "Grenzwerte")),
    ("lining", &en_de("Lining", "Futter")),
    (
        "lining_thickness",
        &en_de("Thickness of the lining", "Dicke des Futters"),
    ),
    ("low", &en_de("Lower height", "Untere Höhe")),
    ("lowest", &en_de("Lowest level", "Unterstes Geschoss")),
    ("max_height", &en_de("Greatest height", "Größte Höhe")),
    ("max_length", &en_de("Greatest length", "Größte Länge")),
    ("max_width", &en_de("Greatest width", "Größte Breite")),
    ("maximum", &en_de("Maximum", "Höchstwert")),
    ("maximum_count", &en_de("Greatest count", "Höchstanzahl")),
    (
        "maximum_edges",
        &en_de("Edges of the maximum", "Ränder des Höchstwerts"),
    ),
    (
        "maximum_metres",
        &en_de("Greatest distance", "Größter Abstand"),
    ),
    ("measure", &en_de("Measure", "Maß")),
    ("measure_from", &en_de("Measured from", "Gemessen ab")),
    ("measured_value", &en_de("Measured value", "Messwert")),
    ("meeting", &en_de("Shared region", "Gemeinsamer Bereich")),
    (
        "member_path",
        &en_de("Path to the members", "Weg zu den Gliedern"),
    ),
    ("member_selector", &en_de("Members", "Glieder")),
    ("members", &en_de("Members", "Glieder")),
    (
        "merge",
        &en_de("Path to joined spaces", "Weg zu verbundenen Räumen"),
    ),
    (
        "merge_path",
        &en_de("Path to joined spaces", "Weg zu verbundenen Räumen"),
    ),
    ("min_height", &en_de("Least height", "Kleinste Höhe")),
    ("min_length", &en_de("Least length", "Kleinste Länge")),
    ("min_width", &en_de("Least width", "Kleinste Breite")),
    ("minimum", &en_de("Minimum", "Mindestwert")),
    (
        "minimum_clear_height",
        &en_de("Least clear height", "Kleinste lichte Höhe"),
    ),
    ("minimum_count", &en_de("Least count", "Mindestanzahl")),
    (
        "minimum_exits",
        &en_de("Least number of exits", "Mindestzahl der Ausgänge"),
    ),
    ("minimum_fall", &en_de("Least fall", "Mindestgefälle")),
    ("minimum_metres", &en_de("Least distance", "Mindestabstand")),
    (
        "minimum_opening_area",
        &en_de("Least area of an opening", "Mindestfläche einer Öffnung"),
    ),
    (
        "minimum_volume_ratio",
        &en_de("Least share of the volume", "Mindestanteil des Volumens"),
    ),
    ("mode", &en_de("Mode", "Modus")),
    ("name", &en_de("Dimension", "Abmessung")),
    (
        "narrow_end_metres",
        &en_de("Width of a narrow end", "Breite eines schmalen Endes"),
    ),
    (
        "neighbour_reach",
        &en_de("Reach for neighbours", "Reichweite für Nachbarn"),
    ),
    (
        "no_escape_selector",
        &en_de("Spaces without escape", "Räume ohne Fluchtweg"),
    ),
    ("not_towards", &en_de("Not towards", "Nicht in Richtung")),
    ("objects", &en_de("Objects", "Objekte")),
    ("obstacle_selector", &en_de("Obstacles", "Hindernisse")),
    ("obstacles", &en_de("Obstacles", "Hindernisse")),
    (
        "obstruction_depth_metres",
        &en_de("Depth of an obstruction", "Tiefe eines Hindernisses"),
    ),
    (
        "obstruction_reach",
        &en_de("Reach for obstructions", "Reichweite für Hindernisse"),
    ),
    ("of", &en_de("Of", "Wovon")),
    ("offset", &en_de("Offset", "Versatz")),
    ("on", &en_de("On", "Auf")),
    ("open_doors", &en_de("Open doors", "Offene Türen")),
    ("opening_selector", &en_de("Openings", "Öffnungen")),
    (
        "opening_spacing",
        &en_de("Spacing of openings", "Abstand der Öffnungen"),
    ),
    ("openings", &en_de("Openings", "Öffnungen")),
    ("order", &en_de("Order", "Reihenfolge")),
    (
        "order_fallback",
        &en_de("Order without a value", "Reihenfolge ohne Wert"),
    ),
    ("orientation", &en_de("Orientation", "Ausrichtung")),
    ("orientations", &en_de("Orientations", "Ausrichtungen")),
    ("others", &en_de("Others", "Andere")),
    ("otherwise", &en_de("Otherwise", "Sonst")),
    ("outlets", &en_de("Outlets", "Abläufe")),
    ("outline", &en_de("Outlines", "Umrisse")),
    (
        "outline_path",
        &en_de("Path to the outlines", "Weg zu den Umrissen"),
    ),
    ("over", &en_de("Over", "Über")),
    ("overall", &en_de("Overall size", "Gesamtmaß")),
    ("overall_height", &en_de("Overall height", "Gesamthöhe")),
    ("overall_width", &en_de("Overall width", "Gesamtbreite")),
    ("overhang", &en_de("Overhang", "Überstand")),
    ("pair_key", &en_de("Key of each side", "Schlüssel je Seite")),
    ("pairs", &en_de("Pairs", "Paare")),
    ("partner_selector", &en_de("Partners", "Partner")),
    (
        "passage_path",
        &en_de("Path to the passages", "Weg zu den Durchgängen"),
    ),
    ("passage_selector", &en_de("Passages", "Durchgänge")),
    (
        "passage_width_property",
        &en_de(
            "Property of the passage width",
            "Eigenschaft der Durchgangsbreite",
        ),
    ),
    (
        "passing_length_metres",
        &en_de("Length of a passing place", "Länge einer Begegnungsfläche"),
    ),
    (
        "passing_reach_metres",
        &en_de(
            "Reach of a passing place",
            "Reichweite einer Begegnungsfläche",
        ),
    ),
    (
        "passing_spacing_metres",
        &en_de("Spacing of passing places", "Abstand der Begegnungsflächen"),
    ),
    (
        "passing_width_metres",
        &en_de("Width of a passing place", "Breite einer Begegnungsfläche"),
    ),
    ("path", &en_de("Path", "Weg")),
    ("pattern", &en_de("Pattern", "Muster")),
    (
        "penetration_tolerance_metres",
        &en_de("Tolerance of penetration", "Toleranz der Durchdringung"),
    ),
    ("per_storey", &en_de("Per storey", "Je Geschoss")),
    ("pieces", &en_de("Pieces", "Teile")),
    (
        "plane",
        &en_de("Tolerance of the plane", "Toleranz der Ebene"),
    ),
    (
        "platform_gap",
        &en_de("Gap at the platform", "Lücke an der Standfläche"),
    ),
    (
        "polygon",
        &en_de("Least contact area", "Kleinste Kontaktfläche"),
    ),
    ("portal_selector", &en_de("Portals", "Portale")),
    ("posts", &en_de("Posts", "Pfosten")),
    (
        "prefix_length",
        &en_de("Length of the prefix", "Länge des Präfixes"),
    ),
    ("projection", &en_de("Projection", "Projektion")),
    ("property", &en_de("Property", "Eigenschaft")),
    ("protrusion", &en_de("Protrusion", "Vorsprung")),
    ("quantifier", &en_de("How many", "Wie viele")),
    ("quantity", &en_de("Quantity", "Größe")),
    (
        "quantity_property",
        &en_de("Property of the quantity", "Eigenschaft der Größe"),
    ),
    ("radius", &en_de("Radius", "Radius")),
    ("rails", &en_de("Rails", "Handläufe")),
    (
        "ramp_reach",
        &en_de("Reach for ramps", "Reichweite für Rampen"),
    ),
    ("ramp_selector", &en_de("Ramps", "Rampen")),
    (
        "ramp_width_metres",
        &en_de("Width of ramps", "Rampenbreite"),
    ),
    ("ramps", &en_de("Ramps", "Rampen")),
    ("range", &en_de("Range", "Reichweite")),
    (
        "range_property",
        &en_de("Property of the range", "Eigenschaft der Reichweite"),
    ),
    ("rate", &en_de("Rate of change", "Änderungsrate")),
    ("ratio", &en_de("Share", "Anteil")),
    ("reach", &en_de("Reach", "Reichweite")),
    ("reach_above", &en_de("Reach above", "Reichweite nach oben")),
    (
        "reach_across",
        &en_de("Reach across", "Reichweite zur Seite"),
    ),
    ("read", &en_de("Read as", "Gelesen als")),
    ("recess", &en_de("Depth of a recess", "Tiefe einer Nische")),
    ("reference", &en_de("Reference", "Bezug")),
    ("relationship", &en_de("Relationship", "Beziehung")),
    (
        "report_absent_groups",
        &en_de("Report absent groups", "Fehlende Gruppen melden"),
    ),
    (
        "report_containment",
        &en_de("Report contained bodies", "Enthaltene Körper melden"),
    ),
    (
        "report_duplicates",
        &en_de("Report duplicates", "Dubletten melden"),
    ),
    (
        "report_intersections",
        &en_de("Report intersections", "Durchdringungen melden"),
    ),
    (
        "report_orphans",
        &en_de("Report orphans", "Verwaiste melden"),
    ),
    (
        "report_unmatched",
        &en_de("Report unmatched pairs", "Nicht zugeordnete Paare melden"),
    ),
    (
        "require_entrances",
        &en_de("Require entrances", "Zugänge verlangen"),
    ),
    (
        "require_map",
        &en_de("Require a map conversion", "Kartenbezug verlangen"),
    ),
    ("requirements", &en_de("Requirements", "Anforderungen")),
    ("reversing", &en_de("Reversing", "Rückwärtsfahren")),
    ("roof", &en_de("Roofs", "Dächer")),
    (
        "roof_share",
        &en_de("Share of the roof", "Anteil des Dachs"),
    ),
    ("roofs", &en_de("Roofs", "Dächer")),
    (
        "route_door_direction",
        &en_de("Direction of doors on the way", "Richtung der Türen im Weg"),
    ),
    (
        "route_door_selector",
        &en_de("Doors on the way", "Türen im Weg"),
    ),
    ("route_selector", &en_de("Routes", "Wege")),
    ("rows", &en_de("Rows", "Zeilen")),
    ("scale", &en_de("Scale", "Maßstab")),
    (
        "section_path",
        &en_de("Path to the sections", "Weg zu den Abschnitten"),
    ),
    ("sections", &en_de("Sections", "Abschnitte")),
    ("sector", &en_de("Sector", "Sektor")),
    ("segment", &en_de("Least length", "Mindestlänge")),
    ("selection", &en_de("Selection", "Auswahl")),
    ("separation", &en_de("Separation", "Trennung")),
    (
        "severity_by_class",
        &en_de("Severity by class", "Schwere je Klasse"),
    ),
    (
        "severity_grades",
        &en_de("Grades of severity", "Stufen der Schwere"),
    ),
    ("shape", &en_de("Shape", "Form")),
    ("shared_with", &en_de("Shared with", "Geteilt mit")),
    (
        "short_end_metres",
        &en_de("Length of a short end", "Länge eines kurzen Endes"),
    ),
    ("side", &en_de("Side", "Seite")),
    (
        "side_obstructions",
        &en_de("Obstructed sides", "Verstellte Seiten"),
    ),
    (
        "side_states",
        &en_de("States of the sides", "Zustände der Seiten"),
    ),
    (
        "side_zone",
        &en_de("Middle of the side", "Mittelteil der Seite"),
    ),
    (
        "side_zone_length",
        &en_de(
            "Length of the middle of the side",
            "Länge des Mittelteils der Seite",
        ),
    ),
    ("sides", &en_de("Sides", "Seiten")),
    (
        "size_mode",
        &en_de("How the size counts", "Wie die Größe zählt"),
    ),
    (
        "size_tolerance",
        &en_de("Tolerance of the size", "Toleranz der Größe"),
    ),
    (
        "skip_absent_relationship_ends",
        &en_de("Skip absent ends", "Fehlende Enden übergehen"),
    ),
    ("slabs", &en_de("Slabs", "Decken")),
    ("slide_from", &en_de("Shifted from", "Verschoben von")),
    ("slide_to", &en_de("Shifted to", "Verschoben bis")),
    ("slope", &en_de("Slope", "Neigung")),
    ("sources", &en_de("Sources", "Quellen")),
    ("space", &en_de("Space", "Raum")),
    (
        "space_path",
        &en_de("Path to the spaces", "Weg zu den Räumen"),
    ),
    ("space_selector", &en_de("Spaces", "Räume")),
    ("spaces", &en_de("Spaces", "Räume")),
    ("spacing", &en_de("Spacing", "Abstand")),
    (
        "stair",
        &en_de("Path to the parts of the stair", "Weg zu den Treppenteilen"),
    ),
    (
        "stair_length",
        &en_de("Length of a climb", "Länge eines Aufstiegs"),
    ),
    ("stair_selector", &en_de("Stairs", "Treppen")),
    (
        "stair_width_metres",
        &en_de("Width of stairs", "Treppenbreite"),
    ),
    ("stairs", &en_de("Stairs", "Treppen")),
    (
        "stands_in",
        &en_de("Zone it stands in", "Zone, in der es steht"),
    ),
    ("start", &en_de("Start", "Anfang")),
    ("start_selector", &en_de("Starts", "Anfänge")),
    ("stated", &en_de("Stated value", "Angegebener Wert")),
    ("station", &en_de("Station", "Station")),
    ("step", &en_de("Step", "Schritt")),
    ("stop", &en_de("End of the way", "Ende des Wegs")),
    (
        "storey",
        &en_de("Path to the storeys", "Weg zu den Geschossen"),
    ),
    (
        "storey_path",
        &en_de("Path to the storeys", "Weg zu den Geschossen"),
    ),
    ("storey_selector", &en_de("Storeys", "Geschosse")),
    ("storeys", &en_de("Storeys", "Geschosse")),
    ("stretch", &en_de("Flight itself", "Lauf selbst")),
    (
        "subject_extent",
        &en_de("Extent of the object", "Ausdehnung des Objekts"),
    ),
    (
        "subject_radius_property",
        &en_de(
            "Property of the object's radius",
            "Eigenschaft des Radius des Objekts",
        ),
    ),
    (
        "subject_surface",
        &en_de("Surface of the object", "Fläche des Objekts"),
    ),
    ("subjects", &en_de("Checked objects", "Geprüfte Objekte")),
    (
        "subtract_door_swings",
        &en_de("Subtract door swings", "Türaufschläge abziehen"),
    ),
    (
        "support_clearance",
        &en_de("Clearance from supports", "Freihaltung an Auflagern"),
    ),
    (
        "support_distance",
        &en_de("Distance from supports", "Abstand von Auflagern"),
    ),
    (
        "support_distance_ratio",
        &en_de(
            "Share of the distance from supports",
            "Anteil des Abstands von Auflagern",
        ),
    ),
    (
        "support_distance_reference",
        &en_de("Reference of the share", "Bezug des Anteils"),
    ),
    (
        "support_gap",
        &en_de("Gap to supports", "Lücke zu Auflagern"),
    ),
    (
        "support_path",
        &en_de("Path to the supports", "Weg zu den Auflagern"),
    ),
    ("support_selector", &en_de("Supports", "Auflager")),
    (
        "support_tolerance",
        &en_de("Tolerance of supports", "Toleranz der Auflager"),
    ),
    (
        "support_width",
        &en_de("Width of supports", "Breite der Auflager"),
    ),
    ("surface", &en_de("Surfaces", "Flächen")),
    (
        "surface_gap_metres",
        &en_de("Gap in the surface", "Lücke in der Fläche"),
    ),
    (
        "surface_step_metres",
        &en_de("Step in the surface", "Absatz in der Fläche"),
    ),
    ("surfaces", &en_de("Surfaces", "Flächen")),
    (
        "surroundings_spacing",
        &en_de("Spacing of the surroundings", "Punktabstand der Umgebung"),
    ),
    (
        "swing",
        &en_de("Swinging doors too", "Auch schwenkende Türen"),
    ),
    ("swings", &en_de("Doors that swing", "Schwenkende Türen")),
    (
        "symmetric",
        &en_de("Either way round", "In beiden Richtungen"),
    ),
    (
        "system_path",
        &en_de("Path to the system", "Weg zum System"),
    ),
    ("tactiles", &en_de("Tactile surfaces", "Taktile Flächen")),
    (
        "target_height",
        &en_de("Height of the target", "Höhe des Ziels"),
    ),
    (
        "target_offset",
        &en_de("Offset of the target", "Versatz des Ziels"),
    ),
    ("targets", &en_de("Targets", "Ziele")),
    ("terminals", &en_de("Air terminals", "Fangeinrichtungen")),
    ("terrain", &en_de("Terrain", "Gelände")),
    ("thickness", &en_de("Thickness", "Dicke")),
    ("threshold", &en_de("Threshold", "Schwelle")),
    (
        "threshold_thickness",
        &en_de("Thickness of the threshold", "Dicke der Schwelle"),
    ),
    ("through", &en_de("Through", "Durch")),
    ("to", &en_de("To", "Bis")),
    ("together", &en_de("Counted together", "Zusammen gezählt")),
    ("tolerance", &en_de("Tolerance", "Toleranz")),
    (
        "tolerance_cases",
        &en_de("Cases of tolerance", "Toleranzfälle"),
    ),
    ("tolerance_metres", &en_de("Tolerance", "Toleranz")),
    ("top", &en_de("Top", "Oberkante")),
    (
        "top_datum",
        &en_de("Datum of the top", "Bezug der Oberkante"),
    ),
    ("top_elements", &en_de("Elements above", "Bauteile oben")),
    (
        "top_offset",
        &en_de("Offset of the top", "Versatz der Oberkante"),
    ),
    (
        "touch_tolerance",
        &en_de("Tolerance of touching", "Toleranz der Berührung"),
    ),
    ("toward", &en_de("Toward", "Himmelsrichtung")),
    ("towards", &en_de("Towards", "In Richtung")),
    ("turn", &en_de("Turn", "Drehung")),
    ("turning_radius", &en_de("Turning radius", "Wenderadius")),
    (
        "uncovered_above",
        &en_de("Uncovered above", "Unbedeckt über"),
    ),
    (
        "ungrouped_selector",
        &en_de("Objects to be grouped", "Zu gruppierende Objekte"),
    ),
    (
        "user_width",
        &en_de("Width of the user", "Breite der Person"),
    ),
    ("uses", &en_de("Uses", "Nutzungen")),
    ("value", &en_de("Value", "Wert")),
    ("vertical", &en_de("Vertically", "Senkrecht")),
    (
        "vertical_direction",
        &en_de("Vertical direction", "Senkrechte Richtung"),
    ),
    (
        "vertical_factor",
        &en_de("Factor for rise", "Faktor für Höhe"),
    ),
    (
        "vertical_offset",
        &en_de("Vertical offset", "Senkrechter Versatz"),
    ),
    (
        "vertical_tolerance_metres",
        &en_de("Vertical tolerance", "Senkrechte Toleranz"),
    ),
    (
        "volume_tolerance_cubic_metres",
        &en_de("Tolerance of the volume", "Toleranz des Volumens"),
    ),
    (
        "walked_passages",
        &en_de("Passages walked", "Begangene Durchgänge"),
    ),
    (
        "walking_height",
        &en_de("Height of the walker", "Höhe der gehenden Person"),
    ),
    (
        "walking_line_offset",
        &en_de("Offset of the walking line", "Abstand der Lauflinie"),
    ),
    (
        "walking_radius",
        &en_de("Radius of the walker", "Radius der gehenden Person"),
    ),
    ("walking_slope", &en_de("Slope walked", "Begehbare Neigung")),
    ("walking_step", &en_de("Step walked", "Begehbare Stufe")),
    (
        "wall_inset",
        &en_de("Inset of the wall", "Einrückung der Wand"),
    ),
    (
        "wall_reach",
        &en_de("Reach for walls", "Reichweite für Wände"),
    ),
    ("wall_selector", &en_de("Walls", "Wände")),
    ("walls", &en_de("Walls", "Wände")),
    ("wheelbase", &en_de("Wheelbase", "Radstand")),
    ("whole", &en_de("Whole objects", "Ganze Objekte")),
    ("widening", &en_de("Widening", "Verbreiterung")),
    ("width", &en_de("Width", "Breite")),
    (
        "width_deduction",
        &en_de("Deduction from the width", "Abzug von der Breite"),
    ),
    ("width_maximum", &en_de("Greatest width", "Größte Breite")),
    ("width_metres", &en_de("Width", "Breite")),
    ("width_minimum", &en_de("Least width", "Kleinste Breite")),
    (
        "width_mode",
        &en_de("How the width counts", "Wie die Breite zählt"),
    ),
    ("widths", &en_de("Widths", "Breiten")),
    ("windows", &en_de("Windows", "Fenster")),
    ("with", &en_de("With", "Mit")),
    ("within", &en_de("Within", "Innerhalb")),
    (
        "within_space",
        &en_de("Within the space", "Innerhalb des Raums"),
    ),
    ("zone", &en_de("Zone", "Zone")),
    ("zones", &en_de("Zones", "Zonen")),
];

/// Options that mean something of their own for one choice, by its key.
const OPTIONS_OF: &[(&str, &str, &[LocalizedText])] = &[
    (
        "objectKind",
        "physical",
        &en_de("Physical element", "Bauteil"),
    ),
    (
        "objectKind",
        "spatial",
        &en_de("Spatial element", "Räumliches Element"),
    ),
    ("objectKind", "void", &en_de("Opening", "Öffnung")),
    (
        "objectKind",
        "virtual",
        &en_de("Virtual element", "Virtuelles Element"),
    ),
    (
        "objectKind",
        "abstract",
        &en_de("Abstract object", "Abstraktes Objekt"),
    ),
    ("objectKind", "space", &en_de("Space", "Raum")),
    ("objectKind", "storey", &en_de("Storey", "Geschoss")),
    ("objectKind", "door", &en_de("Door", "Tür")),
    ("objectKind", "window", &en_de("Window", "Fenster")),
    ("objectKind", "stair", &en_de("Stair", "Treppe")),
    (
        "objectKind",
        "stairFlight",
        &en_de("Stair flight", "Treppenlauf"),
    ),
    ("objectKind", "ramp", &en_de("Ramp", "Rampe")),
    (
        "objectKind",
        "rampFlight",
        &en_de("Ramp flight", "Rampenlauf"),
    ),
    ("objectKind", "slab", &en_de("Slab", "Decke oder Platte")),
    ("objectKind", "alignment", &en_de("Alignment", "Achse")),
    ("name", "depth", &en_de("Depth", "Höhe des Profils")),
    (
        "between",
        "farthest",
        &en_de("Farthest points", "Entfernteste Punkte"),
    ),
    (
        "separation",
        "farthest",
        &en_de("Farthest points", "Entfernteste Punkte"),
    ),
    ("layout", "horizontal", &en_de("Horizontal", "Lageplan")),
    ("of", "north", &en_de("True north", "Geografisch Nord")),
    ("layout", "vertical", &en_de("Vertical", "Gradiente")),
];

/// Every option's label by its word, sorted.
const OPTIONS: &[Label] = &[
    ("above", &en_de("Above", "Darüber")),
    ("abutment", &en_de("Abutment", "Anschluss")),
    ("across", &en_de("Across", "Quer")),
    ("against-wall", &en_de("Along the wall", "An der Wand")),
    ("all", &en_de("All", "Alle")),
    ("all-spaces", &en_de("All spaces", "Alle Räume")),
    ("along", &en_de("Along", "Längs")),
    ("angle", &en_de("Angle", "Winkel")),
    ("any", &en_de("Any", "Eines")),
    ("area", &en_de("Area", "Fläche")),
    ("average", &en_de("Average", "Mittelwert")),
    ("axis", &en_de("Axis", "Achse")),
    ("back", &en_de("Back", "Rückseite")),
    ("below", &en_de("Below", "Darunter")),
    ("beneath", &en_de("Beneath the point", "Unter dem Punkt")),
    ("body", &en_de("Body", "Körper")),
    ("both", &en_de("Both", "Beide")),
    ("bottom", &en_de("Bottom", "Unten")),
    (
        "bottom_to_bottom",
        &en_de("Underside to underside", "Unterkante zu Unterkante"),
    ),
    ("cant", &en_de("Cant", "Überhöhung")),
    (
        "cant_ratio",
        &en_de("Cant ratio", "Querneigung aus Überhöhung"),
    ),
    ("centre", &en_de("Centre", "Mitte")),
    ("centres", &en_de("Centres", "Mitten")),
    ("checked", &en_de("Checked", "Geprüft")),
    ("circle", &en_de("Circle", "Kreis")),
    ("clear", &en_de("Clear distance", "Lichter Abstand")),
    ("clear-height", &en_de("Clear height", "Lichte Höhe")),
    ("clear-width", &en_de("Clear width", "Lichte Breite")),
    ("closest", &en_de("Closest points", "Nächste Punkte")),
    ("comma", &en_de("Comma", "Komma")),
    ("count", &en_de("Count", "Anzahl")),
    ("counted", &en_de("Counted ones", "Gezählte")),
    (
        "coverage_ratio_max",
        &en_de("Greatest site coverage", "Größte Grundflächenzahl"),
    ),
    (
        "coverage_ratio_min",
        &en_de("Least site coverage", "Kleinste Grundflächenzahl"),
    ),
    ("crossing", &en_de("Crossing", "Kreuzung")),
    ("curb", &en_de("Curb", "Aufkantung")),
    ("curvature", &en_de("Curvature", "Krümmung")),
    ("cut", &en_de("Cut", "Abtrag")),
    ("darkest", &en_de("The darkest", "Die dunkelste")),
    ("day", &en_de("Whole days", "Ganze Tage")),
    ("depth", &en_de("Depth", "Tiefe")),
    ("disc", &en_de("Disc", "Kreisscheibe")),
    (
        "distinctCount",
        &en_de("Distinct count", "Anzahl verschiedener"),
    ),
    ("door", &en_de("Door", "Tür")),
    ("downstream", &en_de("Downstream", "Stromabwärts")),
    ("east", &en_de("East", "Osten")),
    ("eaves", &en_de("Eaves", "Traufe")),
    ("eaves_height", &en_de("Eaves height", "Traufhöhe")),
    (
        "eaves_height_max",
        &en_de("Greatest eaves height", "Größte Traufhöhe"),
    ),
    (
        "eaves_height_min",
        &en_de("Least eaves height", "Kleinste Traufhöhe"),
    ),
    ("edge_radius", &en_de("Edge radius", "Kantenradius")),
    ("either", &en_de("Either", "Beliebig")),
    ("elevation", &en_de("Elevation", "Ansicht")),
    ("ends", &en_de("Ends", "Enden")),
    ("extrusion", &en_de("Extrusion", "Extrusion")),
    ("facade", &en_de("Facade", "Fassade")),
    ("face", &en_de("Shared face", "Gemeinsame Fläche")),
    (
        "face_normal",
        &en_de("Normal of the face", "Flächennormale"),
    ),
    (
        "facing",
        &en_de("Facing a direction", "Einer Richtung zugewandt"),
    ),
    ("failed", &en_de("Failed", "Nicht bestanden")),
    ("farther", &en_de("Farther", "Entfernterer")),
    ("farthest", &en_de("Farthest", "Entferntester")),
    (
        "farthest-point",
        &en_de("Farthest point", "Entferntester Punkt"),
    ),
    ("fill", &en_de("Fill", "Auftrag")),
    (
        "fillet_radius",
        &en_de("Fillet radius", "Ausrundungsradius"),
    ),
    ("finished", &en_de("Finished", "Fertig")),
    (
        "flange_slope",
        &en_de("Slope of the flange", "Flanschneigung"),
    ),
    (
        "flange_thickness",
        &en_de("Thickness of the flange", "Flanschdicke"),
    ),
    ("flight", &en_de("Flight", "Treppenlauf")),
    ("floor", &en_de("Floor", "Fußboden")),
    (
        "floor_area_ratio_max",
        &en_de("Greatest floor area ratio", "Größte Geschossflächenzahl"),
    ),
    (
        "floor_area_ratio_min",
        &en_de("Least floor area ratio", "Kleinste Geschossflächenzahl"),
    ),
    ("footprint", &en_de("Footprint", "Grundriss")),
    ("forward", &en_de("Forward", "Nach vorn")),
    ("frame", &en_de("Frame", "Rahmen")),
    ("from", &en_de("From", "Ab")),
    ("front", &en_de("Front", "Vorderseite")),
    ("girth", &en_de("Girth", "Umbugmaß")),
    ("glazing-ratio", &en_de("Glazing share", "Glasanteil")),
    ("gradient", &en_de("Gradient", "Längsneigung")),
    ("greatest", &en_de("Greatest", "Größter")),
    (
        "gross-area-groups",
        &en_de("Groups of gross areas", "Gruppen der Bruttoflächen"),
    ),
    ("grown", &en_de("Grown footprint", "Vergrößerter Grundriss")),
    ("height", &en_de("Height", "Höhe")),
    ("high", &en_de("High end", "Oberes Ende")),
    ("hip", &en_de("Hip", "Grat")),
    ("horizontal", &en_de("Horizontal", "Waagerecht")),
    (
        "horizontal-plus-vertical",
        &en_de("Horizontal plus vertical", "Waagerecht plus senkrecht"),
    ),
    ("ignored", &en_de("Ignored", "Übergangen")),
    ("intermediate", &en_de("Intermediate", "Dazwischen")),
    ("largest", &en_de("Largest", "Größte")),
    ("lateral", &en_de("Lateral", "Seitlich")),
    ("leaf", &en_de("Leaf", "Flügel")),
    ("least", &en_de("Least", "Kleinster")),
    ("left", &en_de("Left", "Links")),
    ("leg_slope", &en_de("Slope of the leg", "Schenkelneigung")),
    ("length", &en_de("Length", "Länge")),
    ("level", &en_de("Level", "Geschosshöhe")),
    ("lightest", &en_de("The lightest", "Die hellste")),
    ("long", &en_de("Long side", "Lange Seite")),
    ("longest", &en_de("Longest", "Längste")),
    ("low", &en_de("Low end", "Unteres Ende")),
    ("map", &en_de("Map", "Karte")),
    ("max", &en_de("Greatest", "Größter Wert")),
    ("mean", &en_de("Mean", "Mittel")),
    ("measured", &en_de("Measured", "Gemessen")),
    (
        "member-plan-area",
        &en_de("Plan area of the members", "Grundfläche der Glieder"),
    ),
    ("min", &en_de("Least", "Kleinster Wert")),
    ("minimum_3d", &en_de("In space", "Im Raum")),
    ("minus_x", &en_de("Against x", "Gegen x")),
    ("minus_y", &en_de("Against y", "Gegen y")),
    ("minus_z", &en_de("Against z", "Gegen z")),
    ("narrowest", &en_de("Narrowest", "Schmalster")),
    ("nearest", &en_de("Nearest", "Nächster")),
    ("no", &en_de("No", "Nein")),
    ("none", &en_de("None", "Keine")),
    ("north", &en_de("North", "Norden")),
    ("nosing", &en_de("Nosing", "Vorderkante")),
    ("original", &en_de("Original", "Ursprünglich")),
    (
        "outer_fillet_radius",
        &en_de("Outer fillet radius", "Äußerer Ausrundungsradius"),
    ),
    ("outline", &en_de("Outline", "Umriss")),
    ("overall", &en_de("Overall size", "Gesamtmaß")),
    ("own", &en_de("Own", "Eigene")),
    ("own_x", &en_de("Own x axis", "Eigene x-Achse")),
    ("own_y", &en_de("Own y axis", "Eigene y-Achse")),
    ("own_z", &en_de("Own z axis", "Eigene z-Achse")),
    ("passage", &en_de("Whole passage", "Ganzer Durchgang")),
    ("passed", &en_de("Passed", "Bestanden")),
    ("percent", &en_de("Percent", "Prozent")),
    ("placement", &en_de("Placement", "Platzierung")),
    (
        "placement_height",
        &en_de("Height of the placement", "Höhe der Platzierung"),
    ),
    ("plan", &en_de("In plan", "Im Grundriss")),
    ("plan-area", &en_de("Plan area", "Grundfläche")),
    (
        "plan_and_height",
        &en_de("In plan and height", "Im Grundriss und in der Höhe"),
    ),
    (
        "plan_overlap",
        &en_de("Overlap in plan", "Überdeckung im Grundriss"),
    ),
    ("point", &en_de("Point", "Punkt")),
    ("profile-x", &en_de("x of the profile", "x des Profils")),
    ("profile-y", &en_de("y of the profile", "y des Profils")),
    ("project_north", &en_de("Project north", "Projektnord")),
    ("property", &en_de("Property", "Eigenschaft")),
    ("radius", &en_de("Radius", "Radius")),
    ("ramp", &en_de("Ramp", "Rampe")),
    ("ratio", &en_de("Ratio", "Verhältnis")),
    ("reached", &en_de("Every one reached", "Jede erreichte")),
    ("rectangle", &en_de("Rectangle", "Rechteck")),
    ("reference", &en_de("Reference", "Bezug")),
    ("ridge", &en_de("Ridge", "First")),
    ("ridge_height", &en_de("Ridge height", "Firsthöhe")),
    (
        "ridge_height_max",
        &en_de("Greatest ridge height", "Größte Firsthöhe"),
    ),
    (
        "ridge_height_min",
        &en_de("Least ridge height", "Kleinste Firsthöhe"),
    ),
    ("right", &en_de("Right", "Rechts")),
    ("riser", &en_de("Riser", "Setzstufe")),
    ("roof_pitch", &en_de("Roof pitch", "Dachneigung")),
    (
        "roof_pitch_max",
        &en_de("Greatest roof pitch", "Größte Dachneigung"),
    ),
    (
        "roof_pitch_min",
        &en_de("Least roof pitch", "Kleinste Dachneigung"),
    ),
    ("roofs", &en_de("Roofs", "Dächer")),
    ("runs", &en_de("Runs", "Rampenläufe")),
    ("section", &en_de("Section", "Querschnitt")),
    ("seen", &en_de("Seen side", "Gesehene Seite")),
    ("semi_axis_1", &en_de("First semi-axis", "Erste Halbachse")),
    (
        "semi_axis_2",
        &en_de("Second semi-axis", "Zweite Halbachse"),
    ),
    ("short", &en_de("Short side", "Kurze Seite")),
    ("side", &en_de("Side", "Seite")),
    ("sides", &en_de("Sides", "Seiten")),
    ("sill-height", &en_de("Sill height", "Brüstungshöhe")),
    ("similar", &en_de("Similar pairs", "Ähnliche Paare")),
    ("site", &en_de("Site", "Grundstück")),
    ("slabs", &en_de("Slabs", "Decken")),
    ("slope", &en_de("Along the slope", "Entlang der Neigung")),
    (
        "smallest_extent",
        &en_de("Smallest extent", "Kleinste Ausdehnung"),
    ),
    ("south", &en_de("South", "Süden")),
    ("space", &en_de("In space", "Im Raum")),
    ("span", &en_de("Span", "Stützweite")),
    ("stated", &en_de("Stated", "Angegeben")),
    ("storeys", &en_de("Storeys", "Vollgeschosse")),
    (
        "storeys_max",
        &en_de("Greatest number of storeys", "Höchstzahl der Vollgeschosse"),
    ),
    (
        "storeys_min",
        &en_de("Least number of storeys", "Mindestzahl der Vollgeschosse"),
    ),
    ("strong", &en_de("Strong axis", "Starke Achse")),
    ("subject", &en_de("Checked object", "Geprüftes Objekt")),
    ("sum", &en_de("Sum", "Summe")),
    ("table", &en_de("Table", "Tabelle")),
    ("thickness", &en_de("Thickness", "Dicke")),
    (
        "threshold-step",
        &en_de("Step at the threshold", "Absatz an der Schwelle"),
    ),
    ("top", &en_de("Top", "Oben")),
    (
        "top_edge_radius",
        &en_de("Edge radius above", "Kantenradius oben"),
    ),
    (
        "top_fillet_radius",
        &en_de("Fillet radius above", "Ausrundungsradius oben"),
    ),
    (
        "top_flange_slope",
        &en_de("Slope of the upper flange", "Neigung des Obergurts"),
    ),
    (
        "top_flange_thickness",
        &en_de("Thickness of the upper flange", "Dicke des Obergurts"),
    ),
    (
        "top_height",
        &en_de("Greatest building height", "Oberkante des Gebäudes"),
    ),
    (
        "top_height_max",
        &en_de(
            "Upper limit of the building height",
            "Obergrenze der Oberkante",
        ),
    ),
    (
        "top_height_min",
        &en_de(
            "Lower limit of the building height",
            "Untergrenze der Oberkante",
        ),
    ),
    ("top_offset", &en_de("Offset above", "Versatz oben")),
    (
        "top_to_bottom",
        &en_de("Top to underside", "Oberkante zu Unterkante"),
    ),
    ("top_to_top", &en_de("Top to top", "Oberkante zu Oberkante")),
    ("top_width", &en_de("Width above", "Breite oben")),
    ("total", &en_de("Total", "Gesamt")),
    ("touching", &en_de("Touching", "Berührend")),
    ("travel", &en_de("By the way walked", "Über den Laufweg")),
    ("true_north", &en_de("True north", "Geografisch Nord")),
    ("type_pair", &en_de("Pair of types", "Typenpaar")),
    ("undecided", &en_de("Undecided", "Unentschieden")),
    ("up", &en_de("Up", "Nach oben")),
    ("upTo", &en_de("Up to", "Bis")),
    ("upstream", &en_de("Upstream", "Stromaufwärts")),
    ("valley", &en_de("Valley", "Kehle")),
    ("verge", &en_de("Verge", "Ortgang")),
    ("vertical", &en_de("Vertical", "Senkrecht")),
    (
        "vertical_curvature",
        &en_de("Vertical curvature", "Krümmung im Höhenplan"),
    ),
    ("visible", &en_de("Visible", "Sichtbar")),
    ("volume", &en_de("Volume", "Volumen")),
    ("walking", &en_de("By walking", "Zu Fuß")),
    (
        "wall_thickness",
        &en_de("Thickness of the wall", "Wanddicke"),
    ),
    ("weak", &en_de("Weak axis", "Schwache Achse")),
    ("web", &en_de("Web", "Steg")),
    (
        "web_edge_radius",
        &en_de("Edge radius of the web", "Kantenradius des Stegs"),
    ),
    ("web_slope", &en_de("Slope of the web", "Stegneigung")),
    ("web_thickness", &en_de("Thickness of the web", "Stegdicke")),
    ("west", &en_de("West", "Westen")),
    ("widest", &en_de("Widest", "Breitester")),
    ("widest-leaf", &en_de("Widest leaf", "Breitester Flügel")),
    ("width", &en_de("Width", "Breite")),
    ("within", &en_de("Within", "Innerhalb")),
    ("world", &en_de("World", "Welt")),
    ("x", &en_de("x axis", "x-Achse")),
    ("y", &en_de("y axis", "y-Achse")),
    ("yes", &en_de("Yes", "Ja")),
    ("z", &en_de("z axis", "z-Achse")),
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalogue::{EXPRESSION_KINDS, SELECTOR_KINDS};
    use crate::measured::{MEASURED_MEMBERS, MEASURED_VALUES};

    fn labelled(label: &[LocalizedText]) -> bool {
        let languages: Vec<&str> = label
            .iter()
            .filter(|text| !text.text.trim().is_empty())
            .map(|text| text.language)
            .collect();
        languages == ["en", "de"]
    }

    #[test]
    fn labels_are_sorted_for_looking_them_up() {
        for labels in [PARAMETERS, OPTIONS] {
            assert!(labels.is_sorted_by(|a, b| a.0 < b.0));
        }
    }

    /// Every parameter and every option has a label, and none is left over.
    #[test]
    fn every_parameter_and_every_option_is_labelled_in_english_and_german() {
        let descriptors = || {
            MEASURED_VALUES
                .iter()
                .chain(MEASURED_MEMBERS.iter().map(|members| &members.list))
        };
        let (mut missing, mut keys, mut options) = (Vec::new(), Vec::new(), Vec::new());
        for descriptor in descriptors() {
            for parameter in descriptor.parameters {
                keys.push(parameter.key);
                if !labelled(parameter.label()) {
                    missing.push(format!("{}.{}", descriptor.name, parameter.key));
                }
                for option in parameter.kind.options() {
                    options.push((parameter.key, *option));
                }
            }
        }
        let fields = EXPRESSION_KINDS
            .iter()
            .flat_map(|kind| kind.fields)
            .chain(SELECTOR_KINDS.iter().flat_map(|kind| kind.fields));
        for field in fields {
            options.extend(
                field
                    .kind
                    .options()
                    .iter()
                    .map(|option| (field.name, *option)),
            );
        }
        for (key, option) in &options {
            if !labelled(option_label(key, option)) {
                missing.push(format!("{key}={option}"));
            }
        }
        assert_eq!(
            missing,
            Vec::<String>::new(),
            "not labelled in English and German"
        );
        let unused: Vec<&str> = PARAMETERS
            .iter()
            .map(|(key, _)| *key)
            .filter(|key| !keys.contains(key))
            .chain(
                OPTIONS
                    .iter()
                    .map(|(option, _)| *option)
                    .filter(|option| !options.iter().any(|(_, its)| its == option)),
            )
            .chain(
                OPTIONS_OF
                    .iter()
                    .filter(|(key, option, _)| !options.contains(&(*key, *option)))
                    .map(|(key, _, _)| *key),
            )
            .collect();
        assert_eq!(
            unused,
            Vec::<&str>::new(),
            "labelled, but no value takes it"
        );
    }
}
