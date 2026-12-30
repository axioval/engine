//! Every measured value's descriptor, sorted by name.

use super::members::{grids, network};
use super::{
    ANGLE_TO, BEARING, CLEAR_HEIGHT, CLEAR_WIDTH, CLEARANCE_BELOW, COUNT_WITHIN, CROSS_FALL,
    DISTANCE, EXTENT, GRADIENT_DIRECTION, HEADROOM, INCLINATION, LENGTH, LocalizedText, MAX_WITHIN,
    MEAN_WITHIN, MIN_WITHIN, MeasuredDescriptor, MeasuredExactness, MeasuredParameter,
    MeasuredParameterKind, MeasuredSubject, PERIMETER, SKEW, SLOPE, SLOPE_ALONG, SUM_WITHIN,
    THICKNESS, ZONE_ANGLES, ZONE_LENGTHS, ZONE_NUMBERS,
};
use crate::{
    MEASURED_AREA, MEASURED_BOTTOM, MEASURED_BOTTOM_ABOVE_LEVEL, MEASURED_BOUNDARY_AREA,
    MEASURED_EXTENT_X, MEASURED_EXTENT_Y, MEASURED_EXTENT_Z, MEASURED_LEVEL_HEIGHT, MEASURED_TOP,
    MEASURED_VOLUME, MEASURED_X, MEASURED_Y, MEASURED_Z, QuantityDimension,
};

/// English and German texts, in that order.
pub const fn en_de(en: &'static str, de: &'static str) -> [LocalizedText; 2] {
    [
        LocalizedText {
            language: "en",
            text: en,
        },
        LocalizedText {
            language: "de",
            text: de,
        },
    ]
}

const VERTICAL: &[&str] = &["vertical-extent"];
const FACES: &[&str] = &["vertical-extent"];
const FACES_AND_FRAMES: &[&str] = &["vertical-extent", "object-frame"];
pub(super) const NO_FACE: &str = "the body has no such face, or it cannot be told apart";
const STANDS_VERTICAL: &str = "a piece of the face stands vertical, so it has no gradient";

/// The face a surface value reads: the pieces looking up or down, or those
/// facing a direction ([`FACING`]).
pub(super) const FACE: MeasuredParameter = MeasuredParameter {
    key: "face",
    kind: MeasuredParameterKind::Choice {
        options: &["top", "bottom", "facing"],
    },
    required: false,
    default: Some("top"),
    help: &en_de(
        "The face read: `top`, looking up, or `bottom`, looking down (an open \
         surface is both), or `facing`, the pieces of a closed body whose outward \
         normal lies within `tolerance` of `direction`.",
        "Die gelesene Fläche: `top`, nach oben, oder `bottom`, nach unten (eine \
         offene Fläche ist beides), oder `facing`, die Teile eines geschlossenen \
         Körpers, deren äußere Normale höchstens `tolerance` von `direction` abweicht.",
    ),
};

/// The face a surface value reads where `direction` is taken: up or down.
const FACE_UP_OR_DOWN: MeasuredParameter = MeasuredParameter {
    key: "face",
    kind: MeasuredParameterKind::Choice {
        options: &["top", "bottom"],
    },
    required: false,
    default: Some("top"),
    help: &en_de(
        "The face read: `top`, looking up, or `bottom`, looking down. An open \
         surface is both.",
        "Die gelesene Fläche: `top`, nach oben, oder `bottom`, nach unten. Eine \
         offene Fläche ist beides.",
    ),
};

/// The direction and tolerance of `face=facing`, stated exactly with it.
pub(super) const FACING: [MeasuredParameter; 2] = [
    MeasuredParameter {
        key: "direction",
        kind: MeasuredParameterKind::Vector,
        required: false,
        default: None,
        help: &en_de(
            "With `face=facing`: the direction the pieces face, `x,y,z` in world \
             coordinates.",
            "Mit `face=facing`: die Richtung, in die die Teile zeigen, `x,y,z` in \
             Weltkoordinaten.",
        ),
    },
    MeasuredParameter {
        key: "tolerance",
        kind: MeasuredParameterKind::Length { minimum: 0.0 },
        required: false,
        default: None,
        help: &en_de(
            "With `face=facing`: how far a piece's outward normal may lean from \
             `direction`, in degrees, at most 180.",
            "Mit `face=facing`: wie weit die äußere Normale eines Teils von \
             `direction` abweichen darf, in Grad, höchstens 180.",
        ),
    },
];

/// Why a face's pieces facing a direction cannot be told apart.
pub(super) const FACING_UNDECIDED: &str = "whether a piece faces the direction cannot be decided";

const RECTANGLES: &[&str] = &["plan-span", "relationship-selection"];
const NO_LONG_AXIS: &str = "a footprint has no long axis of its own (a square, a tie, a \
     tessellation)";

const REFERENCE_PATH: MeasuredParameter = MeasuredParameter {
    key: "path",
    kind: MeasuredParameterKind::Path,
    required: true,
    default: None,
    help: &en_de(
        "The relationship steps from the object to the objects it is measured against; \
         the angle is the hull over every one reached, none when none is.",
        "Die Beziehungsschritte vom Objekt zu den Objekten, gegen die gemessen wird; \
         der Winkel ist die Hülle über alle erreichten, keiner, wenn keines erreicht wird.",
    ),
};

const WALKING: &[&str] = &["walking-surface", "type-hierarchy"];
const NO_WALKING_SURFACE: &str = "the object has no walking surface the service can measure";
const UNDECIDED_KIND: &str = "an object's kind cannot be decided";

const fn kinds(key: &'static str, help: &'static [LocalizedText]) -> MeasuredParameter {
    MeasuredParameter {
        key,
        kind: MeasuredParameterKind::Objects,
        required: true,
        default: None,
        help,
    }
}

const FLIGHT: &[&str] = &["walking-surface", "type-hierarchy"];
const NO_FLIGHT: &str = "the walking-surface service cannot measure the flight or ramp";
const LANDING_UNMEASURED: &str = "the landing fills no rectangle along the walking direction";

const LANDING_OBJECTS: MeasuredParameter = kinds(
    "landing",
    &en_de(
        "The source kinds that may carry a landing, `,`-separated, subtypes included.",
        "Die Quellarten, die ein Podest tragen können, durch `,` getrennt, Untertypen \
         eingeschlossen.",
    ),
);

const LANDING_END: MeasuredParameter = MeasuredParameter {
    key: "end",
    kind: MeasuredParameterKind::Choice {
        options: &["bottom", "top"],
    },
    required: true,
    default: None,
    help: &en_de(
        "Which end: a flight's bottom or top, a ramp's lowest run's bottom or highest \
         run's top.",
        "Welches Ende: Fuß oder Kopf eines Laufs, Fuß des untersten oder Kopf des \
         obersten Rampenlaufs.",
    ),
};

const WALKING_KIND: MeasuredParameter = MeasuredParameter {
    key: "of",
    kind: MeasuredParameterKind::Choice {
        options: &["flight", "ramp"],
    },
    required: false,
    default: Some("flight"),
    help: &en_de(
        "Whether the object is a stair flight or a ramp.",
        "Ob das Objekt ein Treppenlauf oder eine Rampe ist.",
    ),
};

pub(super) const WELL_MEMBERS: MeasuredParameter = MeasuredParameter {
    key: "members",
    kind: MeasuredParameterKind::Path,
    required: true,
    default: None,
    help: &en_de(
        "The relationship steps from the well to its stacked spaces.",
        "Die Beziehungsschritte vom Schacht zu seinen gestapelten Räumen.",
    ),
};

const fn need_metres(key: &'static str, help: &'static [LocalizedText]) -> MeasuredParameter {
    MeasuredParameter {
        key,
        kind: MeasuredParameterKind::Length { minimum: 0.0 },
        required: true,
        default: None,
        help,
    }
}

const fn optional_kinds(key: &'static str, help: &'static [LocalizedText]) -> MeasuredParameter {
    MeasuredParameter {
        key,
        kind: MeasuredParameterKind::SourceKind,
        required: false,
        default: None,
        help,
    }
}

const fn yes_no(key: &'static str, help: &'static [LocalizedText]) -> MeasuredParameter {
    MeasuredParameter {
        key,
        kind: MeasuredParameterKind::Choice {
            options: &["no", "yes"],
        },
        required: false,
        default: Some("no"),
        help,
    }
}

const DEFECT_RAILS: MeasuredParameter = kinds(
    "rails",
    &en_de(
        "The source kinds that may be handrails, `,`-separated, subtypes included.",
        "Die Quellarten, die Handläufe sein können, durch `,` getrennt, Untertypen \
         eingeschlossen.",
    ),
);
const DEFECT_REACH_ACROSS: MeasuredParameter = need_metres(
    "reach_across",
    &en_de(
        "How far outside the walking surface's sides a rail may run.",
        "Wie weit außerhalb der Seiten der Lauffläche ein Handlauf liegen darf.",
    ),
);
const DEFECT_REACH_ABOVE: MeasuredParameter = need_metres(
    "reach_above",
    &en_de(
        "How far above the pitch line a rail may run.",
        "Wie weit über der Steigungslinie ein Handlauf liegen darf.",
    ),
);
const STAIR_PATH: MeasuredParameter = MeasuredParameter {
    key: "stair",
    kind: MeasuredParameterKind::Path,
    required: false,
    default: None,
    help: &en_de(
        "The relationship steps from a whole stair to its parts; the object is then a stair.",
        "Die Beziehungsschritte von einer ganzen Treppe zu ihren Teilen; das Objekt ist dann \
         eine Treppe.",
    ),
};
const WITHIN_STAIR: MeasuredParameter = MeasuredParameter {
    key: "within",
    kind: MeasuredParameterKind::Path,
    required: false,
    default: None,
    help: &en_de(
        "The relationship steps from a flight to the whole stairs it is part of: the check \
         runs on them, with `stair` and `flights`, and counts what it reports about the flight.",
        "Die Beziehungsschritte von einem Lauf zu den ganzen Treppen, zu denen er gehört: die \
         Prüfung läuft auf ihnen, mit `stair` und `flights`, und zählt, was sie über den Lauf \
         meldet.",
    ),
};
const STAIR_FLIGHTS: MeasuredParameter = optional_kinds(
    "flights",
    &en_de(
        "The source kinds of the stair's flights among its parts.",
        "Die Quellarten der Läufe unter den Teilen der Treppe.",
    ),
);
const DEFECT_LANDING: MeasuredParameter = kinds(
    "landing",
    &en_de(
        "The source kinds that may carry a landing, `,`-separated, subtypes included.",
        "Die Quellarten, die ein Podest tragen können, durch `,` getrennt, Untertypen \
         eingeschlossen.",
    ),
);
const DEFECTS: &[&str] = &[
    "walking-surface",
    "free-space",
    "proximity",
    "type-hierarchy",
];
const DEFECT_OPEN: &str = "the capability's search leaves a defect open";

const PROXIMITY: &[&str] = &["proximity", "type-hierarchy"];

const COUNTERPARTS: MeasuredParameter = MeasuredParameter {
    key: "to",
    kind: MeasuredParameterKind::Objects,
    required: true,
    default: None,
    help: &en_de(
        "The source kinds of the counterparts, `,`-separated, subtypes included.",
        "Die Quellarten der Gegenstücke, durch `,` getrennt, Untertypen eingeschlossen.",
    ),
};

const PROJECTION: MeasuredParameter = MeasuredParameter {
    key: "projection",
    kind: MeasuredParameterKind::Choice {
        options: &["minimum_3d", "horizontal", "vertical", "plan_overlap"],
    },
    required: false,
    default: Some("minimum_3d"),
    help: &en_de(
        "Surface to surface in space, in plan, vertically, or as overlap in plan.",
        "Oberfläche zu Oberfläche im Raum, im Grundriss, vertikal oder als \
         Überlappung im Grundriss.",
    ),
};

const VERTICAL_DIRECTION: MeasuredParameter = MeasuredParameter {
    key: "direction",
    kind: MeasuredParameterKind::Choice {
        options: &["either", "above", "below"],
    },
    required: false,
    default: None,
    help: &en_de(
        "With `vertical`: counterparts above, below, or either.",
        "Mit `vertical`: Gegenstücke darüber, darunter oder beides.",
    ),
};

const NO_DISTANCE: &str = "a counterpart's distance could not be read or straddles";

/// The parameters of a value aggregated over the counterparts within a
/// radius (`sum_within`, `min_within`, `max_within`, `mean_within`).
const WITHIN: &[MeasuredParameter] = &[
    COUNTERPARTS,
    MeasuredParameter {
        key: "value",
        kind: MeasuredParameterKind::Property,
        required: true,
        default: None,
        help: &en_de(
            "The plain number each counterpart states, such as `Pset_Extinguisher/Units`.",
            "Die reine Zahl, die jedes Gegenstück angibt, etwa `Pset_Extinguisher/Units`.",
        ),
    },
    MeasuredParameter {
        key: "radius",
        kind: MeasuredParameterKind::Length { minimum: 0.0 },
        required: false,
        default: None,
        help: &en_de(
            "The greatest distance a counterpart counts at, in metres; one of it, `group` or \
             `zone`.",
            "Der größte Abstand, in dem ein Gegenstück zählt, in Metern; einer von ihm, \
             `group` oder `zone`.",
        ),
    },
    MeasuredParameter {
        key: "from",
        kind: MeasuredParameterKind::Length { minimum: 0.0 },
        required: false,
        default: Some("0"),
        help: &en_de(
            "The least distance a counterpart counts at, in metres.",
            "Der kleinste Abstand, in dem ein Gegenstück zählt, in Metern.",
        ),
    },
    PROJECTION,
    VERTICAL_DIRECTION,
    MeasuredParameter {
        key: "measure",
        kind: MeasuredParameterKind::Choice {
            options: &["closest", "walking"],
        },
        required: false,
        default: Some("closest"),
        help: &en_de(
            "How the distance is measured: between the bodies under `projection`, or the \
             shortest walk between the representative points, with the `walking_` profile.",
            "Wie der Abstand gemessen wird: zwischen den Körpern unter `projection` oder als \
             kürzester Weg zwischen den repräsentativen Punkten, mit dem `walking_`-Profil.",
        ),
    },
    MeasuredParameter {
        key: "walking_radius",
        kind: MeasuredParameterKind::Length { minimum: 0.0 },
        required: false,
        default: None,
        help: &en_de(
            "With `measure=walking`: the walking body's radius.",
            "Mit `measure=walking`: der Radius des gehenden Körpers.",
        ),
    },
    MeasuredParameter {
        key: "walking_height",
        kind: MeasuredParameterKind::Length { minimum: 0.0 },
        required: false,
        default: None,
        help: &en_de(
            "With `measure=walking`: the walking body's height.",
            "Mit `measure=walking`: die Höhe des gehenden Körpers.",
        ),
    },
    MeasuredParameter {
        key: "walking_step",
        kind: MeasuredParameterKind::Length { minimum: 0.0 },
        required: false,
        default: None,
        help: &en_de(
            "With `measure=walking`: the step the walking body takes over.",
            "Mit `measure=walking`: die Stufe, die der gehende Körper überwindet.",
        ),
    },
    MeasuredParameter {
        key: "walking_slope",
        kind: MeasuredParameterKind::Number {
            minimum: f64::NEG_INFINITY,
        },
        required: false,
        default: None,
        help: &en_de(
            "With `measure=walking`: the slope the walking body climbs; level by default.",
            "Mit `measure=walking`: die Neigung, die der gehende Körper steigt; \
             standardmäßig eben.",
        ),
    },
    MeasuredParameter {
        key: "group",
        kind: MeasuredParameterKind::Text,
        required: false,
        default: None,
        help: &en_de(
            "The grouping whose group the counterparts share with the object (or which the \
             object is), in place of `radius`, such as `compartments`.",
            "Die Gruppierung, deren Gruppe die Gegenstücke mit dem Objekt teilen (oder die \
             das Objekt ist), anstelle von `radius`, etwa `compartments`.",
        ),
    },
    WITHIN_ZONE,
];

/// `zone` reaching the counterparts of a value within: those whose
/// footprint lies in a context zone.
const WITHIN_ZONE: MeasuredParameter = MeasuredParameter {
    key: "zone",
    kind: MeasuredParameterKind::Text,
    required: false,
    default: None,
    help: &en_de(
        "The context zone the counterparts lie in, in place of `radius`: its id among the \
         zones supplied beside the model (`check --zones`), or `@` a text parameter of the \
         rule naming it. A counterpart lies in it by its footprint, or, where it has none \
         or one of no area, by its placement point.",
        "Die Kontextzone, in der die Gegenstücke liegen, anstelle von `radius`: ihre \
         Kennung unter den neben dem Modell gelieferten Zonen (`check --zones`), oder mit \
         `@` ein Textparameter der Regel, der sie nennt. Ein Gegenstück liegt mit seiner \
         Grundfläche darin, oder, wo es keine oder eine ohne Fläche hat, mit seinem \
         Platzierungspunkt.",
    ),
};

/// What leaves a value over the counterparts in a context zone not
/// evaluated.
const WITHIN_ZONE_UNREAD: &str = "by zone, the zone is not supplied, cannot be placed or is a \
     line, or the plan-area or object-frame service is missing";

/// What leaves a value over the counterparts within a radius not
/// evaluated.
const WITHIN_NOT_EVALUATED: &[&str] = &[
    NO_GEOMETRY,
    UNDECIDED_KIND,
    "a counterpart that is or may be within cannot be read, or states no plain number",
    "a counterpart that may or may not be within states no value",
    "walking, the object has no representative point, or a route, plan-span or vertical-extent \
     service is missing",
    "by group, the object's membership is undecided, or the run derives no groups",
    WITHIN_ZONE_UNREAD,
];

/// A value aggregated over the counterparts within a radius.
const fn within(
    name: &'static str,
    label: &'static [LocalizedText],
    help: &'static [LocalizedText],
) -> MeasuredDescriptor {
    MeasuredDescriptor {
        name,
        parameters: WITHIN,
        dimension: None,
        services: &[
            "proximity",
            "type-hierarchy",
            "property-resolution",
            "metric-routing",
            "plan-span",
            "vertical-extent",
            "plan-area",
            "coordinate-system",
            "object-frame",
        ],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: WITHIN_NOT_EVALUATED,
        label,
        help,
    }
}

pub(super) const SPACE: &[&str] = &["space"];
pub(super) const SPACE_UNMEASURED: &str =
    "the space service cannot measure this aspect of the space";

/// The elements a space-validation aspect is measured against.
pub(super) const SPACE_SELECTED: MeasuredParameter = MeasuredParameter {
    key: "elements",
    kind: MeasuredParameterKind::Objects,
    required: false,
    default: None,
    help: &en_de(
        "The elements: their source kinds or `@` a selector parameter of the rule, whose \
         undecided objects leave the value not evaluated; without it, the service's own.",
        "Die Bauteile: ihre Quellarten oder mit `@` ein Selektorparameter der Regel, dessen \
         unentschiedene Objekte den Wert nicht auswerten lassen; ohne Angabe die des Dienstes.",
    ),
};

/// How thick an overlap of a space must be to intersect.
pub(super) const SPACE_TOLERANCE: MeasuredParameter = MeasuredParameter {
    key: "tolerance",
    kind: MeasuredParameterKind::Length { minimum: 0.0 },
    required: true,
    default: None,
    help: &en_de(
        "A partial overlap no higher than this, or whose shared plan region holds no disc \
         wider than this, is contact, in metres.",
        "Eine teilweise Überlappung, die nicht höher ist oder deren gemeinsamer Grundriss \
         keine breitere Kreisscheibe enthält, ist Berührung, in Metern.",
    ),
};

/// The services the outward faces' orientation reads.
const FACING_SERVICES: &[&str] = &["facade-area", "coordinate-system"];
/// Why an object has no one outward direction.
const NO_OUTWARD_FACE: &str = "no face of the body looks outside";
const OUTWARD_SIDE_UNDECIDED: &str =
    "both sides of the body look outside, so which side faces out is undecided";
const SEVERAL_DIRECTIONS: &str =
    "the body looks outside in several directions and none surely holds the most area";
const NO_TRUE_NORTH: &str = "the source states no true north";

/// `reference`: north as the plan states it or as the source states it.
pub(super) const NORTH_REFERENCE: MeasuredParameter = MeasuredParameter {
    key: "reference",
    kind: MeasuredParameterKind::Choice {
        options: &["true_north", "project_north"],
    },
    required: false,
    default: Some("true_north"),
    help: &en_de(
        "`true_north` as the source states it, or `project_north`, the plan y axis.",
        "`true_north`, wie die Quelle sie angibt, oder `project_north`, die y-Achse des \
         Plans.",
    ),
};

/// `elements`: the objects whose faces looking outside make the envelope.
const ENVELOPE_ELEMENTS: MeasuredParameter = selected(
    "elements",
    true,
    &en_de(
        "The objects whose faces looking outside make the envelope: their source kinds, \
         `,`-separated, or `@` a selector parameter of the rule.",
        "Die Objekte, deren nach außen blickende Flächen die Hülle bilden: ihre \
         Quellarten, durch `,` getrennt, oder mit `@` ein Selektorparameter der Regel.",
    ),
);
const ENVELOPE_UNDECIDED: &str =
    "the selection leaves elements undecided that may bound the envelope";
const ENVELOPE_OPEN: &str =
    "the faces looking outside do not close, or a face only partly looks outside";

/// Why a drainage value is not evaluated.
const DRAINAGE_UNMEASURED: &str =
    "the surface has no face looking up, or an outlet has no body or footprint in plan";

/// The outlets a drainage value is traced to, and the least fall a face
/// must have to shed water.
const DRAINAGE: [MeasuredParameter; 2] = [
    selected(
        "outlets",
        true,
        &en_de(
            "The objects taking the water, drains or gutters: their source kinds, \
             `,`-separated, or `@` a selector parameter of the rule. Water reaching an \
             outlet's footprint in plan (the convex hull of its body) is taken.",
            "Die Objekte, die das Wasser aufnehmen, Abläufe oder Rinnen: ihre Quellarten, \
             durch `,` getrennt, oder mit `@` ein Selektorparameter der Regel. Wasser, das \
             den Grundriss eines Ablaufs (die konvexe Hülle seines Körpers) erreicht, wird \
             aufgenommen.",
        ),
    ),
    MeasuredParameter {
        key: "minimum_fall",
        kind: MeasuredParameterKind::Number { minimum: 0.0 },
        required: false,
        default: Some("0"),
        help: &en_de(
            "The least fall, rise over run (0.02 for 2 %), a face must have to shed water; \
             a face falling less holds the water on it.",
            "Das kleinste Gefälle, Höhe durch Länge (0,02 für 2 %), mit dem eine Fläche \
             Wasser ableitet; auf einer flacheren Fläche bleibt das Wasser stehen.",
        ),
    },
];

/// Why a space-validation value of selected elements is not evaluated.
pub(super) const SPACE_UNDECIDED: &str = "the selection leaves elements undecided";

const ELEMENTS: MeasuredParameter = MeasuredParameter {
    key: "elements",
    kind: MeasuredParameterKind::Objects,
    required: false,
    default: None,
    help: &en_de(
        "The source kinds of the elements counted, `,`-separated; without it, the \
         service's own default.",
        "Die Quellarten der berücksichtigten Bauteile, durch `,` getrennt; ohne sie die \
         Vorgabe des Dienstes.",
    ),
};

const fn objects(
    key: &'static str,
    required: bool,
    help: &'static [LocalizedText],
) -> MeasuredParameter {
    MeasuredParameter {
        key,
        kind: MeasuredParameterKind::Objects,
        required,
        default: None,
        help,
    }
}

/// What every measurement of `counterpart-coverage` takes: the
/// counterparts, the check, the growths (negative switching a check off, as
/// the capability's tolerances do), the axis tolerance and the frame.
const COVERAGE: &[MeasuredParameter] = &[
    selected(
        "by",
        true,
        &en_de(
            "The counterparts: source kinds, such as structural walls and columns, \
             `,`-separated, subtypes included, or a selector parameter of the rule, those \
             it cannot decide possibly covering.",
            "Die Gegenstücke: Quellarten, etwa tragende Wände und Stützen, durch `,` \
             getrennt, Untertypen eingeschlossen, oder ein Selektorparameter der Regel, \
             dessen unentschiedene Objekte möglicherweise bedecken.",
        ),
    ),
    MeasuredParameter {
        key: "measure",
        kind: MeasuredParameterKind::Choice {
            options: &["plan", "height", "elevation", "plan_and_height"],
        },
        required: false,
        default: Some("plan"),
        help: &en_de(
            "The share of the footprint (`plan`), of the height (`height`), or of the \
             elevation along the footprint's long axis (`elevation`); `plan_and_height`, as \
             a coverage rule names both checks, measures as `plan` and needs the \
             vertical-extent service where `vertical` is not negative.",
            "Der Anteil der Grundfläche (`plan`), der Höhe (`height`) oder der Ansicht \
             entlang der Längsachse des Grundrisses (`elevation`); `plan_and_height`, wie \
             eine Regel beide Prüfungen nennt, misst wie `plan` und braucht den \
             Höhenausdehnungsdienst, wo `vertical` nicht negativ ist.",
        ),
    },
    MeasuredParameter {
        key: "horizontal",
        kind: MeasuredParameterKind::Length {
            minimum: f64::NEG_INFINITY,
        },
        required: false,
        default: Some("0"),
        help: &en_de(
            "How far each counterpart grows in plan, or along the axis in the elevation, in \
             metres; for `height`, how far it grows to overlap in plan. Negative switches \
             the plan check off: nothing grows, and the plan share is refused.",
            "Wie weit jedes Gegenstück im Grundriss wächst, in der Ansicht entlang der Achse, \
             in Metern; für `height`, wie weit es wächst, um im Grundriss zu überlappen. \
             Negativ schaltet die Grundrissprüfung ab: nichts wächst, der Anteil im \
             Grundriss wird verweigert.",
        ),
    },
    MeasuredParameter {
        key: "vertical",
        kind: MeasuredParameterKind::Length {
            minimum: f64::NEG_INFINITY,
        },
        required: false,
        default: Some("0"),
        help: &en_de(
            "How far each counterpart grows in height, in metres; unused in plan. Negative \
             switches the height check off, and its share is refused.",
            "Wie weit jedes Gegenstück in der Höhe wächst, in Metern; im Grundriss \
             ungenutzt. Negativ schaltet die Höhenprüfung ab, ihr Anteil wird verweigert.",
        ),
    },
    MeasuredParameter {
        key: "axis_tolerance",
        kind: MeasuredParameterKind::Angle { below: 45.0 },
        required: false,
        default: None,
        help: &en_de(
            "Only counterparts whose long axis lies within this angle of parallel count, in \
             degrees, below 45; any angle without it.",
            "Nur Gegenstücke, deren Längsachse höchstens um diesen Winkel von parallel \
             abweicht, zählen, in Grad, unter 45; ohne Angabe jeder Winkel.",
        ),
    },
    selected(
        "frame",
        false,
        &en_de(
            "A frame's members whose infill covers too, in the elevation only: source \
             kinds, `,`-separated, or a selector parameter of the rule.",
            "Die Rahmenbauteile, deren Ausfachung ebenfalls bedeckt, nur in der Ansicht: \
             Quellarten, durch `,` getrennt, oder ein Selektorparameter der Regel.",
        ),
    ),
    MeasuredParameter {
        key: "infill_above",
        kind: MeasuredParameterKind::Number { minimum: 0.0 },
        required: false,
        default: Some("0.5"),
        help: &en_de(
            "The share, below 1, above which the frame's infill covers.",
            "Der Anteil, unter 1, ab dem die Ausfachung des Rahmens bedeckt.",
        ),
    },
    selected(
        "shared_with",
        false,
        &en_de(
            "Other objects the element shares a region with, `,`-separated kinds or a selector \
             parameter of the rule: that region, not the element, is then the whole measured. \
             With `measure=plan` alone, without `frame` and `axis_tolerance`; neither the \
             element nor these objects cover it.",
            "Andere Objekte, mit denen das Bauteil einen Bereich teilt, als Arten, durch `,` \
             getrennt, oder ein Selektorparameter der Regel: gemessen wird dann dieser Bereich \
             statt des Bauteils. Nur mit `measure=plan`, ohne `frame` und `axis_tolerance`; \
             weder das Bauteil noch diese Objekte bedecken ihn.",
        ),
    ),
    MeasuredParameter {
        key: "meeting",
        kind: MeasuredParameterKind::Choice {
            options: &["plan", "face"],
        },
        required: false,
        default: Some("plan"),
        help: &en_de(
            "The region shared: where the footprints overlap (`plan`), or where parallel faces \
             look at each other from within `gap` (`face`), seen square to them.",
            "Der geteilte Bereich: wo sich die Grundflächen überlappen (`plan`), oder wo \
             parallele Flächen einander im Abstand von höchstens `gap` gegenüberliegen (`face`), \
             senkrecht zu ihnen gesehen.",
        ),
    },
    MeasuredParameter {
        key: "gap",
        kind: MeasuredParameterKind::Length { minimum: 0.0 },
        required: false,
        default: Some("0.001"),
        help: &en_de(
            "The greatest distance between two faces that meet, in metres: the thickness of the \
             layer between them.",
            "Der größte Abstand zweier Flächen, die aneinander anschließen, in Metern: die Dicke \
             der Schicht dazwischen.",
        ),
    },
    MeasuredParameter {
        key: "between",
        kind: MeasuredParameterKind::Truth,
        required: false,
        default: Some("false"),
        help: &en_de(
            "Whether a counterpart covers the shared region only where it lies between the two \
             objects; otherwise wherever it stands above, below or behind.",
            "Ob ein Gegenstück den geteilten Bereich nur bedeckt, wo es zwischen den beiden \
             Objekten liegt; sonst gleich, ob es darüber, darunter oder dahinter steht.",
        ),
    },
];

/// What every measurement of `effective-coverage` takes, each named as the
/// capability names its parameter.
pub(super) const EFFECTIVE: &[MeasuredParameter] = &[
    selected(
        "sources",
        true,
        &en_de(
            "The sources whose effect covers: source kinds, `,`-separated, or a selector \
             parameter of the rule, those it cannot decide counting only possibly.",
            "Die Quellen, deren Wirkung bedeckt: Quellarten, durch `,` getrennt, oder ein \
             Selektorparameter der Regel, dessen unentschiedene Objekte nur möglicherweise \
             zählen.",
        ),
    ),
    selected(
        "blockers",
        false,
        &en_de(
            "What cuts travel and sight (`travel`, `visible`): source kinds or a selector \
             parameter; a source never blocks.",
            "Was Weg und Sicht unterbricht (`travel`, `visible`): Quellarten oder ein \
             Selektorparameter; eine Quelle unterbricht nie.",
        ),
    ),
    MeasuredParameter {
        key: "mode",
        kind: MeasuredParameterKind::Choice {
            options: &["grown", "touching", "travel", "visible", "disc"],
        },
        required: false,
        default: Some("grown"),
        help: &en_de(
            "How the effect reaches: a footprint grown by the range (`grown`, or `touching` \
             counting only sources touching the element), the free region within the \
             range of travel (`travel`) or sight (`visible`), or the disc of the range about \
             the source's placement point (`disc`).",
            "Wie die Wirkung reicht: ein um die Reichweite vergrößerter Grundriss (`grown`, \
             oder `touching` nur mit berührenden Quellen), der freie Bereich in \
             Reichweite zu Fuß (`travel`) oder in Sicht (`visible`), oder der Kreis der \
             Reichweite um den Platzierungspunkt der Quelle (`disc`).",
        ),
    },
    MeasuredParameter {
        key: "range",
        kind: MeasuredParameterKind::Length { minimum: 0.0 },
        required: false,
        default: None,
        help: &en_de(
            "How far the effect of every source reaches, in metres; it or `range_property` is \
             stated.",
            "Wie weit die Wirkung jeder Quelle reicht, in Metern; angegeben ist sie oder \
             `range_property`.",
        ),
    },
    MeasuredParameter {
        key: "range_property",
        kind: MeasuredParameterKind::Property,
        required: false,
        default: None,
        help: &en_de(
            "Where each source states how far its own effect reaches, a length, in place of \
             `range`; a source stating none may cover anything.",
            "Wo jede Quelle angibt, wie weit ihre eigene Wirkung reicht, eine Länge, anstelle \
             von `range`; eine Quelle ohne Angabe kann alles bedecken.",
        ),
    },
    MeasuredParameter {
        key: "field_angle",
        kind: MeasuredParameterKind::Angle { below: 360.0 },
        required: false,
        default: None,
        help: &en_de(
            "With `disc` or `visible`, how far the field opens in all in which a source has its \
             effect, in degrees, half to either side of `field_axis`; all round without it.",
            "Mit `disc` oder `visible`, wie weit sich das Feld insgesamt öffnet, in dem eine \
             Quelle wirkt, in Grad, je zur Hälfte beiderseits von `field_axis`; ohne Angabe \
             ringsum.",
        ),
    },
    MeasuredParameter {
        key: "field_angle_property",
        kind: MeasuredParameterKind::Property,
        required: false,
        default: None,
        help: &en_de(
            "Where each source states how far its own field opens, an angle, in place of \
             `field_angle`; one stating none may cover anything within its range.",
            "Wo jede Quelle angibt, wie weit sich ihr Feld öffnet, ein Winkel, anstelle von \
             `field_angle`; eine ohne Angabe kann alles in ihrer Reichweite bedecken.",
        ),
    },
    MeasuredParameter {
        key: "field_axis",
        kind: MeasuredParameterKind::Choice {
            options: &["own_x", "own_y", "own_z", "minus_x", "minus_y", "minus_z"],
        },
        required: false,
        default: None,
        help: &en_de(
            "The axis of the source's placement the middle of its field follows in plan, or, \
             with `minus_`, its opposite. One pointing up or down leaves open where it faces.",
            "Die Achse der Platzierung, der die Mitte des Feldes im Grundriss folgt, mit \
             `minus_` entgegengesetzt. Zeigt sie nach oben oder unten, bleibt offen, wohin das \
             Feld weist.",
        ),
    },
    MeasuredParameter {
        key: "field_turn_property",
        kind: MeasuredParameterKind::Property,
        required: false,
        default: None,
        help: &en_de(
            "Where each source states by how much its field is turned from that axis, an angle, \
             anticlockwise seen from above.",
            "Wo jede Quelle angibt, um wie viel ihr Feld von dieser Achse weggedreht ist, ein \
             Winkel, von oben gesehen gegen den Uhrzeigersinn.",
        ),
    },
    MeasuredParameter {
        key: "least_range",
        kind: MeasuredParameterKind::Length { minimum: 0.0 },
        required: false,
        default: None,
        help: &en_de(
            "With `disc` or `visible`, how near to a source it has no effect yet, in metres.",
            "Mit `disc` oder `visible`, wie nah an einer Quelle sie noch nicht wirkt, in Metern.",
        ),
    },
    MeasuredParameter {
        key: "touch_tolerance",
        kind: MeasuredParameterKind::Length { minimum: 0.0 },
        required: false,
        default: None,
        help: &en_de(
            "With `touching`, how far apart a source's footprint and the element's may be \
             and still touch, in metres; none without it.",
            "Mit `touching`, wie weit der Grundriss einer Quelle von dem des Bauteils \
             entfernt sein darf und noch berührt, in Metern.",
        ),
    },
    MeasuredParameter {
        key: "area_property",
        kind: MeasuredParameterKind::Property,
        required: false,
        default: None,
        help: &en_de(
            "Where the element states its area, read in place of its footprint's.",
            "Wo das Bauteil seine Fläche angibt, statt der Grundfläche gelesen.",
        ),
    },
    MeasuredParameter {
        key: "access_path",
        kind: MeasuredParameterKind::Path,
        required: false,
        default: None,
        help: &en_de(
            "With `travel` or `visible`, the steps from a door or opening to the spaces it \
             joins, through which the effect continues.",
            "Mit `travel` oder `visible`, die Schritte von einer Tür oder Öffnung zu den \
             Räumen, die sie verbindet und durch die die Wirkung weiterreicht.",
        ),
    },
    selected(
        "door_selector",
        false,
        &en_de(
            "The doors `access_path` starts from.",
            "Die Türen, von denen `access_path` ausgeht.",
        ),
    ),
    selected(
        "opening_selector",
        false,
        &en_de(
            "The openings `access_path` starts from.",
            "Die Öffnungen, von denen `access_path` ausgeht.",
        ),
    ),
    selected(
        "space_selector",
        false,
        &en_de(
            "The spaces doors and openings join.",
            "Die Räume, die Türen und Öffnungen verbinden.",
        ),
    ),
    MeasuredParameter {
        key: "capacity_property",
        kind: MeasuredParameterKind::Property,
        required: false,
        default: None,
        help: &en_de(
            "The capacity each source states, summed over the sources whose effect meets \
             the footprint.",
            "Die Kapazität jeder Quelle, summiert über die Quellen, deren Wirkung den \
             Grundriss erreicht.",
        ),
    },
    MeasuredParameter {
        key: "capacity_multiplier",
        kind: MeasuredParameterKind::Number { minimum: 0.0 },
        required: false,
        default: None,
        help: &en_de(
            "What every source's capacity is multiplied by.",
            "Womit die Kapazität jeder Quelle multipliziert wird.",
        ),
    },
    MeasuredParameter {
        key: "capacity_multiplier_property",
        kind: MeasuredParameterKind::Property,
        required: false,
        default: None,
        help: &en_de(
            "What each source states its capacity is multiplied by.",
            "Womit jede Quelle ihre Kapazität multipliziert.",
        ),
    },
];

/// What `effective-coverage`'s values need.
pub(super) const EFFECT_SERVICES: &[&str] = &[
    "object-frame",
    "plan-area",
    "property-resolution",
    "proximity",
    "relationship-selection",
    "type-hierarchy",
];

/// Why `effective-coverage`'s values may not be measured.
pub(super) const EFFECT_UNMEASURED: &[&str] = &[
    NO_GEOMETRY,
    UNDECIDED_KIND,
    "the element's coverage cannot be measured",
];

/// Objects measured against, by source kind or through a selector
/// parameter or the anchor of the rule reading the value.
const fn selected(
    key: &'static str,
    required: bool,
    help: &'static [LocalizedText],
) -> MeasuredParameter {
    MeasuredParameter {
        key,
        kind: MeasuredParameterKind::Objects,
        required,
        default: None,
        help,
    }
}

const fn metres(
    key: &'static str,
    default: &'static str,
    help: &'static [LocalizedText],
) -> MeasuredParameter {
    MeasuredParameter {
        key,
        kind: MeasuredParameterKind::Length { minimum: 0.0 },
        required: false,
        default: Some(default),
        help,
    }
}

const PLANE: MeasuredParameter = metres(
    "plane",
    "0",
    &en_de(
        "How far from the body's face planes a boundary still counts, in metres.",
        "Wie weit von den Flächenebenen des Körpers eine Begrenzung noch zählt, in Metern.",
    ),
);

/// Why `space-boundary-coverage`'s values may not be measured.
const BOUNDARY_UNMEASURED: &[&str] = &[
    NO_GEOMETRY,
    "a boundary surface cannot be read",
    "the space's body is curved",
];

const CONTACT: [MeasuredParameter; 5] = [
    selected(
        "with",
        false,
        &en_de(
            "The objects it may touch: their source kinds, `,`-separated, or `@` a selector \
             parameter of the rule, whose undecided objects may add contact; without it, \
             every other object.",
            "Die Objekte, die es berühren können: ihre Quellarten, durch `,` getrennt, oder \
             mit `@` ein Selektorparameter der Regel, dessen unentschiedene Objekte Kontakt \
             hinzufügen können; ohne sie jedes andere Objekt.",
        ),
    ),
    MeasuredParameter {
        key: "side",
        kind: MeasuredParameterKind::Choice {
            options: &["below", "above"],
        },
        required: false,
        default: Some("below"),
        help: &en_de(
            "The face measured: the one `below` or `above`.",
            "Die gemessene Fläche: die untere (`below`) oder obere (`above`).",
        ),
    },
    metres(
        "gap",
        "0",
        &en_de(
            "The largest gap still touching, in metres.",
            "Der größte Spalt, der noch berührt, in Metern.",
        ),
    ),
    metres(
        "intersection",
        "0",
        &en_de(
            "The deepest intersection still touching, in metres.",
            "Die tiefste Durchdringung, die noch berührt, in Metern.",
        ),
    ),
    MeasuredParameter {
        key: "polygon",
        kind: MeasuredParameterKind::Length { minimum: 0.0 },
        required: false,
        default: Some("0"),
        help: &en_de(
            "The least contact polygon counted, in square metres.",
            "Das kleinste gezählte Kontaktpolygon, in Quadratmetern.",
        ),
    },
];

const EFFECT: [MeasuredParameter; 4] = [
    objects(
        "sources",
        true,
        &en_de(
            "The source kinds whose effect areas cover, `,`-separated.",
            "Die Quellarten, deren Wirkbereiche bedecken, durch `,` getrennt.",
        ),
    ),
    objects(
        "blockers",
        false,
        &en_de(
            "The source kinds that block an effect, `,`-separated.",
            "Die Quellarten, die eine Wirkung abschirmen, durch `,` getrennt.",
        ),
    ),
    MeasuredParameter {
        key: "reach",
        kind: MeasuredParameterKind::Choice {
            options: &["grown", "travel", "visible"],
        },
        required: false,
        default: Some("grown"),
        help: &en_de(
            "The source's footprint `grown` by the range, or the free region within \
             the range by `travel` or in view (`visible`).",
            "Der Grundriss der Quelle um die Reichweite vergrößert (`grown`) oder der \
             freie Bereich in Reichweite auf dem Weg (`travel`) oder in Sicht \
             (`visible`).",
        ),
    },
    metres(
        "range",
        "0",
        &en_de(
            "The effect's range, in metres.",
            "Die Reichweite der Wirkung, in Metern.",
        ),
    ),
];

const fn stated(key: &'static str, help: &'static [LocalizedText]) -> MeasuredParameter {
    MeasuredParameter {
        key,
        kind: MeasuredParameterKind::Property,
        required: false,
        default: None,
        help,
    }
}

const DOOR: &[&str] = &["property-resolution", "object-frame", "vertical-extent"];
const NO_DOOR: &str = "what the door states does not give the value";

const FLOOR_PATH: MeasuredParameter = MeasuredParameter {
    key: "floor_path",
    kind: MeasuredParameterKind::Path,
    required: true,
    default: None,
    help: &en_de(
        "The relationship steps from the object to the spaces whose floors count.",
        "Die Beziehungsschritte vom Objekt zu den Räumen, deren Böden zählen.",
    ),
};

const OVER_FLOORS: MeasuredParameter = MeasuredParameter {
    key: "measure",
    kind: MeasuredParameterKind::Choice {
        options: &["greatest", "least"],
    },
    required: false,
    default: Some("greatest"),
    help: &en_de(
        "Over the floors reached: the `greatest` or the `least`.",
        "Über die erreichten Böden: der größte (`greatest`) oder kleinste (`least`).",
    ),
};

const PROFILE_UNREAD: &str = "the body is no single swept profile, or a derived one";

const LEVEL_PATH: MeasuredParameter = MeasuredParameter {
    key: "path",
    kind: MeasuredParameterKind::Path,
    required: false,
    default: None,
    help: &en_de(
        "The relationship steps from the object to its level; without it, the object \
         is the level.",
        "Die Beziehungsschritte vom Objekt zu seinem Geschoss; ohne sie ist das Objekt \
         das Geschoss.",
    ),
};

const DATUM: MeasuredParameter = MeasuredParameter {
    key: "datum",
    kind: MeasuredParameterKind::Length { minimum: -1.0e6 },
    required: false,
    default: Some("0"),
    help: &en_de(
        "The elevation the ground level lies at or above, in metres.",
        "Die Höhe, auf oder über der das Erdgeschoss liegt, in Metern.",
    ),
};

const LEVELS: &[&str] = &["object-frame", "relationship-selection"];
const LEVEL_UNPLACED: &str = "a level's placement is not stated exactly";

const OWN_AXIS: MeasuredParameterKind = MeasuredParameterKind::Choice {
    options: &["own_x", "own_y", "own_z", "x", "y", "z"],
};

/// [`OWN_AXIS`] and the body's own: across and along its footprint.
const BODY_AXIS: MeasuredParameterKind = MeasuredParameterKind::Choice {
    options: &["own_x", "own_y", "own_z", "x", "y", "z", "across", "along"],
};

const PLAN_AXIS: MeasuredParameterKind = MeasuredParameterKind::Choice {
    options: &["x", "y", "own_x", "own_y"],
};
const NOT_THE_BODYS: &str = "the placement's axis is not one of the body's own";
const UNORIENTED: &str = "the footprint has no one long axis";
pub(super) const NO_GEOMETRY: &str = "the object has no body the service can measure";

/// The members paired as `wall-spacing` pairs them.
pub(super) const SPACED_MEMBERS: MeasuredParameter = MeasuredParameter {
    key: "members",
    kind: MeasuredParameterKind::Objects,
    required: true,
    default: None,
    help: &en_de(
        "The source kinds of the members paired, such as walls or beams, `,`-separated.",
        "Die Quellarten der gepaarten Bauteile, etwa Wände oder Träger, durch `,` getrennt.",
    ),
};

pub(super) const MEMBER_PATH: MeasuredParameter = MeasuredParameter {
    key: "member_path",
    kind: MeasuredParameterKind::Path,
    required: true,
    default: None,
    help: &en_de(
        "The relationship steps from the object to its members.",
        "Die Beziehungsschritte vom Objekt zu seinen Bauteilen.",
    ),
};

/// An angle in degrees, written as a plain number.
pub(super) const ANGLE_TOLERANCE: MeasuredParameter = MeasuredParameter {
    key: "angle_tolerance",
    kind: MeasuredParameterKind::Length { minimum: 0.0 },
    required: true,
    default: None,
    help: &en_de(
        "How far from parallel two long axes may be and still pair, in degrees, \
         below 45.",
        "Wie weit zwei Längsachsen von parallel abweichen dürfen, um ein Paar zu \
         bilden, in Grad, unter 45.",
    ),
};

pub(super) const PAIRED: &[&str] = &[
    "plan-span",
    "proximity",
    "vertical-extent",
    "relationship-selection",
    "type-hierarchy",
];

const PAIRED_PLAN_AREA: &[&str] = &[
    "plan-span",
    "proximity",
    "vertical-extent",
    "plan-area",
    "relationship-selection",
    "type-hierarchy",
];

/// The fallback an opening's light area is derived by, as `area-ratio`'s
/// `light-area` numerator names it: each key the rule parameter of that
/// name, so a value reads `overall_width=@overall_width`.
const LIGHT: [MeasuredParameter; 8] = [
    stated(
        "stated",
        &en_de(
            "The light area the object states: the first step, where stated.",
            "Die Lichtfläche, die das Objekt angibt: der erste Schritt, wo angegeben.",
        ),
    ),
    MeasuredParameter {
        key: "overall_width",
        kind: MeasuredParameterKind::Property,
        required: true,
        default: None,
        help: &en_de(
            "The length the object states as its overall width.",
            "Die Länge, die das Objekt als Gesamtbreite angibt.",
        ),
    },
    MeasuredParameter {
        key: "overall_height",
        kind: MeasuredParameterKind::Property,
        required: true,
        default: None,
        help: &en_de(
            "The length the object states as its overall height.",
            "Die Länge, die das Objekt als Gesamthöhe angibt.",
        ),
    },
    MeasuredParameter {
        key: "light_area_table",
        kind: MeasuredParameterKind::Table,
        required: false,
        default: None,
        help: &en_de(
            "Rows of `width`, `height`, `light_area` and an optional `type` pattern: the \
             most specific row of the object's overall size and type gives its light area.",
            "Zeilen aus `width`, `height`, `light_area` und einem optionalen `type`-Muster: \
             die spezifischste Zeile zu Gesamtgröße und Typ des Objekts gibt seine \
             Lichtfläche.",
        ),
    },
    stated(
        "light_type",
        &en_de(
            "The type name a row's `type` pattern matches.",
            "Der Typname, den das `type`-Muster einer Zeile prüft.",
        ),
    ),
    MeasuredParameter {
        key: "light_type_path",
        kind: MeasuredParameterKind::Path,
        required: false,
        default: None,
        help: &en_de(
            "The relationship steps to the objects stating the type name; without them, \
             the object itself.",
            "Die Beziehungsschritte zu den Objekten, die den Typnamen angeben; ohne sie \
             das Objekt selbst.",
        ),
    },
    MeasuredParameter {
        key: "light_size_tolerance",
        kind: MeasuredParameterKind::Length { minimum: 0.0 },
        required: false,
        default: None,
        help: &en_de(
            "How far a row's size may differ from the overall size, in metres; none \
             when not given.",
            "Wie weit die Größe einer Zeile von der Gesamtgröße abweichen darf, in \
             Metern; keine Abweichung, wenn nicht angegeben.",
        ),
    },
    MeasuredParameter {
        key: "frame_width",
        kind: MeasuredParameterKind::Length { minimum: 0.0 },
        required: false,
        default: None,
        help: &en_de(
            "The frame allowance, in metres: the last step, the overall size less \
             2·(W+H) times it.",
            "Der Rahmenabzug, in Metern: der letzte Schritt, die Gesamtgröße abzüglich \
             2·(B+H) mal diesem Wert.",
        ),
    },
];

/// What `light_area` reads of the fallback.
const LIGHT_READ: MeasuredParameter = MeasuredParameter {
    key: "read",
    kind: MeasuredParameterKind::Choice {
        options: &["area", "stated", "overall"],
    },
    required: false,
    default: Some("area"),
    help: &en_de(
        "The light `area` by the first step giving one; the area only where it is \
         `stated` (none otherwise); or the `overall` area, width times height.",
        "Die Lichtfläche (`area`) nach dem ersten Schritt, der eine ergibt; die Fläche \
         nur, wo sie angegeben ist (`stated`, sonst keine); oder die Gesamtfläche \
         (`overall`), Breite mal Höhe.",
    ),
};

/// Which step `light_step` tells.
const LIGHT_STEP: MeasuredParameter = MeasuredParameter {
    key: "step",
    kind: MeasuredParameterKind::Choice {
        options: &["stated", "table", "frame"],
    },
    required: true,
    default: None,
    help: &en_de(
        "The step: the `stated` area, the `table`, or the `frame` allowance.",
        "Der Schritt: die angegebene Fläche (`stated`), die Tabelle (`table`) oder der \
         Rahmenabzug (`frame`).",
    ),
};

/// Which side `light_size` reads.
const LIGHT_SIDE: MeasuredParameter = MeasuredParameter {
    key: "side",
    kind: MeasuredParameterKind::Choice {
        options: &["width", "height"],
    },
    required: true,
    default: None,
    help: &en_de(
        "The overall `width` or `height`.",
        "Die Gesamtbreite (`width`) oder -höhe (`height`).",
    ),
};

const LIGHT_UNKNOWN: &str = "no step of the fallback gives a light area";
const LIGHT_SIZE_UNKNOWN: &str = "the overall width or height is not stated as a positive length";

/// A rule's traversal, each parameter named as the rule names it
/// (`relationship=@relationship`): what a measured search walks to the
/// objects it measures against.
pub(super) const TRAVERSAL: [MeasuredParameter; 5] = [
    MeasuredParameter {
        key: "relationship",
        kind: MeasuredParameterKind::Text,
        required: false,
        default: None,
        help: &en_de(
            "The relationship walked from the object.",
            "Die vom Objekt aus begangene Beziehung.",
        ),
    },
    MeasuredParameter {
        key: "direction",
        kind: MeasuredParameterKind::Text,
        required: false,
        default: None,
        help: &en_de(
            "The relationship's direction: `forward` (the default), `backward` or `either`.",
            "Die Richtung der Beziehung: `forward` (Vorgabe), `backward` oder `either`.",
        ),
    },
    MeasuredParameter {
        key: "path",
        kind: MeasuredParameterKind::Path,
        required: false,
        default: None,
        help: &en_de(
            "Relationship steps walked instead of one relationship.",
            "Beziehungsschritte statt einer Beziehung.",
        ),
    },
    MeasuredParameter {
        key: "follow_chain",
        kind: MeasuredParameterKind::Truth,
        required: false,
        default: None,
        help: &en_de(
            "Whether chains of the relationship are followed.",
            "Ob Ketten der Beziehung verfolgt werden.",
        ),
    },
    MeasuredParameter {
        key: "skip_absent_relationship_ends",
        kind: MeasuredParameterKind::Truth,
        required: false,
        default: None,
        help: &en_de(
            "Whether a relationship end the source does not state is skipped.",
            "Ob ein von der Quelle nicht angegebenes Beziehungsende übersprungen wird.",
        ),
    },
];

/// What `level-spacing` orders a level among, shared by the level values.
const LEVEL_KINDS: MeasuredParameter = MeasuredParameter {
    key: "levels",
    kind: MeasuredParameterKind::SourceKind,
    required: true,
    default: None,
    help: &en_de(
        "The source kinds of the levels, `,`-separated, such as storeys.",
        "Die Quellarten der Geschosse, durch `,` getrennt, etwa Geschosse eines Gebäudes.",
    ),
};

const LEVEL_ORDER: MeasuredParameter = MeasuredParameter {
    key: "order",
    kind: MeasuredParameterKind::Property,
    required: true,
    default: None,
    help: &en_de(
        "The length every level states its elevation in, such as `Levels/Elevation`.",
        "Die Länge, in der jedes Geschoss seine Höhenlage angibt, etwa `Levels/Elevation`.",
    ),
};

const LEVEL_ANCHOR: MeasuredParameter = MeasuredParameter {
    key: "anchor",
    kind: MeasuredParameterKind::Path,
    required: false,
    default: None,
    help: &en_de(
        "The relationship steps from an anchor (a building) to its levels, walked back \
         from the level; without it, every level of the source.",
        "Die Beziehungsschritte von einem Anker (einem Gebäude) zu seinen Geschossen, vom \
         Geschoss zurück gegangen; ohne sie alle Geschosse der Quelle.",
    ),
};

const LEVEL_ENDS: [MeasuredParameter; 4] = [
    MeasuredParameter {
        key: "lowest",
        kind: MeasuredParameterKind::Choice {
            options: &["checked", "ignored"],
        },
        required: false,
        default: Some("checked"),
        help: &en_de(
            "Whether the lowest level is `checked` or `ignored` (a basement): an ignored \
             level has no rise.",
            "Ob das unterste Geschoss geprüft (`checked`) oder übergangen (`ignored`, ein \
             Keller) wird: ein übergangenes Geschoss hat keine Steighöhe.",
        ),
    },
    MeasuredParameter {
        key: "highest",
        kind: MeasuredParameterKind::Choice {
            options: &["undecided", "ignored"],
        },
        required: false,
        default: Some("undecided"),
        help: &en_de(
            "The highest level, with no level above it: `undecided` unless measured from \
             its contents, or `ignored`, without a rise.",
            "Das höchste Geschoss, ohne Geschoss darüber: unentschieden (`undecided`), \
             sofern nicht aus seinem Inhalt gemessen, oder übergangen (`ignored`), ohne \
             Steighöhe.",
        ),
    },
    MeasuredParameter {
        key: "contents",
        kind: MeasuredParameterKind::Path,
        required: false,
        default: None,
        help: &en_de(
            "The relationship steps from the highest level to its contents, whose highest \
             top less its elevation is its rise.",
            "Die Beziehungsschritte vom höchsten Geschoss zu seinem Inhalt, dessen höchste \
             Oberkante weniger seiner Höhenlage seine Steighöhe ist.",
        ),
    },
    MeasuredParameter {
        key: "content_kinds",
        kind: MeasuredParameterKind::SourceKind,
        required: false,
        default: None,
        help: &en_de(
            "The source kinds of the contents counted, `,`-separated; without it, every \
             object reached.",
            "Die Quellarten des berücksichtigten Inhalts, durch `,` getrennt; ohne sie jedes \
             erreichte Objekt.",
        ),
    },
];

const LEVEL_UNORDERED: &str = "a level of the anchor states no length to order it by, or the \
     level reaches several anchors";
const LEVEL_SERVICES: &[&str] = &[
    "property-resolution",
    "relationship-selection",
    "vertical-extent",
];

const fn shelf_length(key: &'static str, help: &'static [LocalizedText]) -> MeasuredParameter {
    MeasuredParameter {
        key,
        kind: MeasuredParameterKind::Length { minimum: 0.0 },
        required: true,
        default: None,
        help,
    }
}

/// The shelving arrangement and the doors it keeps clear, as
/// `shelf-capacity` declares them.
const SHELVING: [MeasuredParameter; 10] = [
    shelf_length(
        "depth",
        &en_de(
            "The shelves' depth, in metres.",
            "Die Tiefe der Regale, in Metern.",
        ),
    ),
    shelf_length(
        "horizontal",
        &en_de(
            "The horizontal spacing between shelf runs, in metres.",
            "Der waagerechte Abstand zwischen Regalreihen, in Metern.",
        ),
    ),
    shelf_length(
        "vertical",
        &en_de(
            "The vertical spacing between shelf boards, in metres.",
            "Der senkrechte Abstand zwischen Regalböden, in Metern.",
        ),
    ),
    shelf_length(
        "bottom",
        &en_de(
            "The lowest board's elevation above the floor, in metres.",
            "Die Höhe des untersten Bodens über dem Fußboden, in Metern.",
        ),
    ),
    shelf_length(
        "top",
        &en_de(
            "The shelving's top elevation above the floor, in metres.",
            "Die Oberkante der Regale über dem Fußboden, in Metern.",
        ),
    ),
    shelf_length(
        "clearance",
        &en_de(
            "The clearance kept in front of each door or opening, in metres.",
            "Der vor jeder Tür oder Öffnung frei gehaltene Abstand, in Metern.",
        ),
    ),
    MeasuredParameter {
        key: "access",
        kind: MeasuredParameterKind::Path,
        required: true,
        default: None,
        help: &en_de(
            "The relationship steps from a door or opening to the spaces it reaches.",
            "Die Beziehungsschritte von einer Tür oder Öffnung zu den Räumen, die sie \
             erreicht.",
        ),
    },
    selected(
        "doors",
        false,
        &en_de(
            "The doors: their source kinds, `,`-separated, or `@` a selector parameter \
             of the rule.",
            "Die Türen: ihre Quellarten, durch `,` getrennt, oder mit `@` ein \
             Selektorparameter der Regel.",
        ),
    ),
    selected(
        "openings",
        false,
        &en_de(
            "The openings: their source kinds, `,`-separated, or `@` a selector \
             parameter of the rule.",
            "Die Öffnungen: ihre Quellarten, durch `,` getrennt, oder mit `@` ein \
             Selektorparameter der Regel.",
        ),
    ),
    selected(
        "spaces",
        false,
        &en_de(
            "The spaces a door or opening may reach: their source kinds, `,`-separated, \
             or `@` a selector parameter of the rule; without it, every object.",
            "Die Räume, die eine Tür oder Öffnung erreichen kann: ihre Quellarten, durch \
             `,` getrennt, oder mit `@` ein Selektorparameter der Regel; ohne sie jedes \
             Objekt.",
        ),
    ),
];

const SHELVING_UNMEASURED: &[&str] = &[
    "the linear-quantity service cannot measure the space",
    "an element that may reach the space has unreadable spaces or an undecided kind",
    "a selector parameter it names picks objects it cannot list",
];

/// The storeys `slab-contact` orders by their `Elevation` attribute, and the
/// path to the object's one storey.
const STOREYS: [MeasuredParameter; 2] = [
    MeasuredParameter {
        key: "levels",
        kind: MeasuredParameterKind::SourceKind,
        required: true,
        default: None,
        help: &en_de(
            "The source kinds of the storeys, `,`-separated.",
            "Die Quellarten der Geschosse, durch `,` getrennt.",
        ),
    },
    MeasuredParameter {
        key: "path",
        kind: MeasuredParameterKind::Path,
        required: true,
        default: None,
        help: &en_de(
            "The relationship steps from the object to its one storey.",
            "Die Beziehungsschritte vom Objekt zu seinem einen Geschoss.",
        ),
    },
];

const STOREYS_UNORDERED: &str = "a storey states no length `Elevation`, or the object reaches no \
     storey or several";

/// The storeys `slab-contact` leaves out the top or bottom of, and the
/// traversal to the object's one storey, as the rule declares them.
const STOREY_END: [MeasuredParameter; 7] = [
    MeasuredParameter {
        key: "end",
        kind: MeasuredParameterKind::Choice {
            options: &["top", "bottom"],
        },
        required: true,
        default: None,
        help: &en_de(
            "Which storey: the highest (`top`) or the lowest (`bottom`) of the source.",
            "Welches Geschoss: das höchste (`top`) oder das niedrigste (`bottom`) der Quelle.",
        ),
    },
    selected(
        "storeys",
        true,
        &en_de(
            "The storeys: their source kinds, `,`-separated, or `@` a selector parameter of \
             the rule.",
            "Die Geschosse: ihre Quellarten, durch `,` getrennt, oder mit `@` ein \
             Selektorparameter der Regel.",
        ),
    ),
    TRAVERSAL[0],
    TRAVERSAL[1],
    TRAVERSAL[2],
    TRAVERSAL[3],
    TRAVERSAL[4],
];

/// The source a coordinate system is compared with.
const REFERENCE_SOURCE: MeasuredParameter = MeasuredParameter {
    key: "reference",
    kind: MeasuredParameterKind::Text,
    required: false,
    default: None,
    help: &en_de(
        "The discipline of the one reference source; without it, the first source in \
         identity order.",
        "Die Disziplin der einen Referenzquelle; ohne sie die erste Quelle in der \
         Reihenfolge der Kennungen.",
    ),
};

pub(super) const COORDINATES: &[&str] = &["coordinate-system"];
const UNCOMPARED: &str = "only one of the two sources makes the statement, or a coordinate \
     system cannot be read";
const UNGEOREFERENCED: &str = "a source states no map conversion (not recorded)";

/// The reference and tolerances two coordinate systems are compared with.
pub(super) const COORDINATE_DIFFERENCES: [MeasuredParameter; 5] = [
    REFERENCE_SOURCE,
    MeasuredParameter {
        key: "length",
        kind: MeasuredParameterKind::Length { minimum: 0.0 },
        required: false,
        default: Some("0.001"),
        help: &en_de(
            "How far origins and offsets may lie apart, in metres.",
            "Wie weit Ursprünge und Versätze auseinanderliegen dürfen, in Metern.",
        ),
    },
    MeasuredParameter {
        key: "angle",
        kind: MeasuredParameterKind::Number { minimum: 0.0 },
        required: false,
        default: Some("0.01"),
        help: &en_de(
            "How far axes, true north and the map rotation may turn, in degrees.",
            "Wie weit Achsen, geografisch Nord und die Kartendrehung abweichen dürfen, in \
             Grad.",
        ),
    },
    MeasuredParameter {
        key: "scale",
        kind: MeasuredParameterKind::Number { minimum: 0.0 },
        required: false,
        default: Some("0"),
        help: &en_de(
            "How far the map scales may differ.",
            "Wie weit die Kartenmaßstäbe abweichen dürfen.",
        ),
    },
    MeasuredParameter {
        key: "require_map",
        kind: MeasuredParameterKind::Truth,
        required: false,
        default: Some("false"),
        help: &en_de(
            "Whether every source must state a map conversion: one stating none then \
             differs, rather than leaving the georeference unknown.",
            "Ob jede Quelle eine Kartenumrechnung angeben muss: eine ohne weicht dann ab, \
             statt die Georeferenz offen zu lassen.",
        ),
    },
];

/// What a coordinate system cannot be compared for.
pub(super) const COORDINATES_UNREAD: &str = "a coordinate system cannot be read";

const ENVELOPE: &[&str] = &["envelope-membership", "relationship-selection"];
const NO_ENVELOPE: &str = "the derivation's objects cannot all be decided, it is derived around \
     none, or the envelope-membership service cannot derive it";
const UNDECLARED: &str =
    "the model states neither external nor internal, or the body could not be measured";
const WALL_UNDECLARED: &str = "a wall states no external flag, or an object may be a wall";
const UNLISTED: &str = "the objects of the source, or of the selection, cannot all be listed";

/// The derivation of a building envelope.
const DERIVATION: MeasuredParameter = MeasuredParameter {
    key: "derivation",
    kind: MeasuredParameterKind::Choice {
        options: &["all-spaces", "gross-area-groups"],
    },
    required: true,
    default: None,
    help: &en_de(
        "Around the objects `bounding` picks (`all-spaces`), or around the members the \
         groups `groups` picks reach along `group_path` (`gross-area-groups`).",
        "Um die Objekte, die `bounding` wählt (`all-spaces`), oder um die Mitglieder, die \
         die von `groups` gewählten Gruppen entlang `group_path` erreichen \
         (`gross-area-groups`).",
    ),
};

/// What a derivation of the building envelope is derived around.
const ENVELOPE_BOUNDS: [MeasuredParameter; 3] = [
    selected(
        "bounding",
        false,
        &en_de(
            "The objects the `all-spaces` envelope is derived around, every one decided.",
            "Die Objekte, um die die Hülle `all-spaces` abgeleitet wird, jedes entschieden.",
        ),
    ),
    selected(
        "groups",
        false,
        &en_de(
            "The groups whose members the `gross-area-groups` envelope is derived around, \
             every one decided.",
            "Die Gruppen, um deren Mitglieder die Hülle `gross-area-groups` abgeleitet wird, \
             jede entschieden.",
        ),
    ),
    MeasuredParameter {
        key: "group_path",
        kind: MeasuredParameterKind::Path,
        required: false,
        default: None,
        help: &en_de(
            "The relationship path from a group to its members.",
            "Der Beziehungspfad von einer Gruppe zu ihren Mitgliedern.",
        ),
    },
];

/// What `envelope_size` and the values read from the same derivation take.
const ENVELOPE_DERIVED: [MeasuredParameter; 4] = [
    DERIVATION,
    ENVELOPE_BOUNDS[0],
    ENVELOPE_BOUNDS[1],
    ENVELOPE_BOUNDS[2],
];

macro_rules! plain {
    ($name:expr, $dimension:expr, $services:expr, $exactness:expr, $not:expr,
     $label:expr, $help:expr) => {
        MeasuredDescriptor {
            name: $name,
            parameters: &[],
            dimension: $dimension,
            services: $services,
            exactness: $exactness,
            subject: MeasuredSubject::Object,
            not_evaluated: $not,
            label: &$label,
            help: &$help,
        }
    };
}

/// The rows of a keyed table and the keys an object selects one by, as
/// `keyed-limit` reads them.
pub(super) const LIMIT_ROWS: [MeasuredParameter; 11] = [
    MeasuredParameter {
        key: "limits",
        kind: MeasuredParameterKind::Table,
        required: true,
        default: None,
        help: &en_de(
            "The rule's limit rows: a text pattern per key (`key_1` … `key_4`, `other_side` for the pair key), and an optional `minimum` and `maximum`.",
            "Die Grenzzeilen der Regel: je Schlüssel ein Textmuster (`key_1` … `key_4`, `other_side` für den Paarschlüssel) und ein optionales `minimum` und `maximum`.",
        ),
    },
    MeasuredParameter {
        key: "key_1",
        kind: MeasuredParameterKind::Property,
        required: true,
        default: None,
        help: &en_de(
            "The property key 1 is read from, written `set/name`.",
            "Die Eigenschaft, aus der Schlüssel 1 gelesen wird, geschrieben `set/name`.",
        ),
    },
    MeasuredParameter {
        key: "key_1_path",
        kind: MeasuredParameterKind::Path,
        required: false,
        default: None,
        help: &en_de(
            "The relationship steps to the objects key 1 is read on; the object itself without it.",
            "Die Beziehungsschritte zu den Objekten, an denen Schlüssel 1 gelesen wird; ohne Angabe das Objekt selbst.",
        ),
    },
    MeasuredParameter {
        key: "key_2",
        kind: MeasuredParameterKind::Property,
        required: false,
        default: None,
        help: &en_de(
            "The property key 2 is read from, written `set/name`.",
            "Die Eigenschaft, aus der Schlüssel 2 gelesen wird, geschrieben `set/name`.",
        ),
    },
    MeasuredParameter {
        key: "key_2_path",
        kind: MeasuredParameterKind::Path,
        required: false,
        default: None,
        help: &en_de(
            "The relationship steps to the objects key 2 is read on; the object itself without it.",
            "Die Beziehungsschritte zu den Objekten, an denen Schlüssel 2 gelesen wird; ohne Angabe das Objekt selbst.",
        ),
    },
    MeasuredParameter {
        key: "key_3",
        kind: MeasuredParameterKind::Property,
        required: false,
        default: None,
        help: &en_de(
            "The property key 3 is read from, written `set/name`.",
            "Die Eigenschaft, aus der Schlüssel 3 gelesen wird, geschrieben `set/name`.",
        ),
    },
    MeasuredParameter {
        key: "key_3_path",
        kind: MeasuredParameterKind::Path,
        required: false,
        default: None,
        help: &en_de(
            "The relationship steps to the objects key 3 is read on; the object itself without it.",
            "Die Beziehungsschritte zu den Objekten, an denen Schlüssel 3 gelesen wird; ohne Angabe das Objekt selbst.",
        ),
    },
    MeasuredParameter {
        key: "key_4",
        kind: MeasuredParameterKind::Property,
        required: false,
        default: None,
        help: &en_de(
            "The property key 4 is read from, written `set/name`.",
            "Die Eigenschaft, aus der Schlüssel 4 gelesen wird, geschrieben `set/name`.",
        ),
    },
    MeasuredParameter {
        key: "key_4_path",
        kind: MeasuredParameterKind::Path,
        required: false,
        default: None,
        help: &en_de(
            "The relationship steps to the objects key 4 is read on; the object itself without it.",
            "Die Beziehungsschritte zu den Objekten, an denen Schlüssel 4 gelesen wird; ohne Angabe das Objekt selbst.",
        ),
    },
    MeasuredParameter {
        key: "pair_key",
        kind: MeasuredParameterKind::Text,
        required: false,
        default: None,
        help: &en_de(
            "The key read on each face of the object along the derived adjacency: `key_1` … `key_4`.",
            "Der Schlüssel, der an jeder Seite des Objekts entlang der abgeleiteten Nachbarschaft gelesen wird: `key_1` … `key_4`.",
        ),
    },
    MeasuredParameter {
        key: "case_sensitive",
        kind: MeasuredParameterKind::Truth,
        required: false,
        default: None,
        help: &en_de(
            "Whether the rows' patterns match case; they do without it.",
            "Ob die Muster der Zeilen Groß- und Kleinschreibung unterscheiden; ohne Angabe tun sie es.",
        ),
    },
];

/// [`LIMIT_ROWS`] and what the rows bound, as `keyed-limit` reads it.
pub(super) const LIMITED: [MeasuredParameter; 31] = [
    MeasuredParameter {
        key: "limits",
        kind: MeasuredParameterKind::Table,
        required: true,
        default: None,
        help: &en_de(
            "The rule's limit rows: a text pattern per key (`key_1` … `key_4`, `other_side` for the pair key), and an optional `minimum` and `maximum`.",
            "Die Grenzzeilen der Regel: je Schlüssel ein Textmuster (`key_1` … `key_4`, `other_side` für den Paarschlüssel) und ein optionales `minimum` und `maximum`.",
        ),
    },
    MeasuredParameter {
        key: "key_1",
        kind: MeasuredParameterKind::Property,
        required: true,
        default: None,
        help: &en_de(
            "The property key 1 is read from, written `set/name`.",
            "Die Eigenschaft, aus der Schlüssel 1 gelesen wird, geschrieben `set/name`.",
        ),
    },
    MeasuredParameter {
        key: "key_1_path",
        kind: MeasuredParameterKind::Path,
        required: false,
        default: None,
        help: &en_de(
            "The relationship steps to the objects key 1 is read on; the object itself without it.",
            "Die Beziehungsschritte zu den Objekten, an denen Schlüssel 1 gelesen wird; ohne Angabe das Objekt selbst.",
        ),
    },
    MeasuredParameter {
        key: "key_2",
        kind: MeasuredParameterKind::Property,
        required: false,
        default: None,
        help: &en_de(
            "The property key 2 is read from, written `set/name`.",
            "Die Eigenschaft, aus der Schlüssel 2 gelesen wird, geschrieben `set/name`.",
        ),
    },
    MeasuredParameter {
        key: "key_2_path",
        kind: MeasuredParameterKind::Path,
        required: false,
        default: None,
        help: &en_de(
            "The relationship steps to the objects key 2 is read on; the object itself without it.",
            "Die Beziehungsschritte zu den Objekten, an denen Schlüssel 2 gelesen wird; ohne Angabe das Objekt selbst.",
        ),
    },
    MeasuredParameter {
        key: "key_3",
        kind: MeasuredParameterKind::Property,
        required: false,
        default: None,
        help: &en_de(
            "The property key 3 is read from, written `set/name`.",
            "Die Eigenschaft, aus der Schlüssel 3 gelesen wird, geschrieben `set/name`.",
        ),
    },
    MeasuredParameter {
        key: "key_3_path",
        kind: MeasuredParameterKind::Path,
        required: false,
        default: None,
        help: &en_de(
            "The relationship steps to the objects key 3 is read on; the object itself without it.",
            "Die Beziehungsschritte zu den Objekten, an denen Schlüssel 3 gelesen wird; ohne Angabe das Objekt selbst.",
        ),
    },
    MeasuredParameter {
        key: "key_4",
        kind: MeasuredParameterKind::Property,
        required: false,
        default: None,
        help: &en_de(
            "The property key 4 is read from, written `set/name`.",
            "Die Eigenschaft, aus der Schlüssel 4 gelesen wird, geschrieben `set/name`.",
        ),
    },
    MeasuredParameter {
        key: "key_4_path",
        kind: MeasuredParameterKind::Path,
        required: false,
        default: None,
        help: &en_de(
            "The relationship steps to the objects key 4 is read on; the object itself without it.",
            "Die Beziehungsschritte zu den Objekten, an denen Schlüssel 4 gelesen wird; ohne Angabe das Objekt selbst.",
        ),
    },
    MeasuredParameter {
        key: "pair_key",
        kind: MeasuredParameterKind::Text,
        required: false,
        default: None,
        help: &en_de(
            "The key read on each face of the object along the derived adjacency: `key_1` … `key_4`.",
            "Der Schlüssel, der an jeder Seite des Objekts entlang der abgeleiteten Nachbarschaft gelesen wird: `key_1` … `key_4`.",
        ),
    },
    MeasuredParameter {
        key: "case_sensitive",
        kind: MeasuredParameterKind::Truth,
        required: false,
        default: None,
        help: &en_de(
            "Whether the rows' patterns match case; they do without it.",
            "Ob die Muster der Zeilen Groß- und Kleinschreibung unterscheiden; ohne Angabe tun sie es.",
        ),
    },
    MeasuredParameter {
        key: "quantity",
        kind: MeasuredParameterKind::Choice {
            options: &[
                "clear-height",
                "clear-width",
                "glazing-ratio",
                "measured",
                "member-plan-area",
                "plan-area",
                "property",
                "sill-height",
                "threshold-step",
            ],
        },
        required: true,
        default: None,
        help: &en_de(
            "What the rows bound, as `keyed-limit`'s `quantity` names it.",
            "Was die Zeilen begrenzen, wie `quantity` von `keyed-limit` es nennt.",
        ),
    },
    MeasuredParameter {
        key: "quantity_property",
        kind: MeasuredParameterKind::Property,
        required: false,
        default: None,
        help: &en_de(
            "The property a stated quantity, clear width or height or glazing ratio is read from.",
            "Die Eigenschaft, aus der eine angegebene Größe, lichte Breite oder Höhe oder ein Verglasungsanteil gelesen wird.",
        ),
    },
    MeasuredParameter {
        key: "measured_value",
        kind: MeasuredParameterKind::Text,
        required: false,
        default: None,
        help: &en_de(
            "The measured value `measured` reads, as written.",
            "Der Messwert, den `measured` liest, wie geschrieben.",
        ),
    },
    MeasuredParameter {
        key: "floor_path",
        kind: MeasuredParameterKind::Path,
        required: false,
        default: None,
        help: &en_de(
            "The relationship steps to the spaces whose floors a sill height or threshold step is measured from.",
            "Die Beziehungsschritte zu den Räumen, von deren Böden eine Brüstungshöhe oder Schwellenstufe gemessen wird.",
        ),
    },
    MeasuredParameter {
        key: "overall_width",
        kind: MeasuredParameterKind::Property,
        required: false,
        default: None,
        help: &en_de(
            "The door's overall width, less a deduction for its clear width.",
            "Die Gesamtbreite der Tür, abzüglich eines Abzugs für ihre lichte Breite.",
        ),
    },
    MeasuredParameter {
        key: "width_deduction",
        kind: MeasuredParameterKind::Length { minimum: 0.0 },
        required: false,
        default: None,
        help: &en_de(
            "The rule's deduction from the overall width, in metres.",
            "Der Abzug der Regel von der Gesamtbreite, in Metern.",
        ),
    },
    MeasuredParameter {
        key: "clear_width_from_leaves",
        kind: MeasuredParameterKind::Choice {
            options: &["passage", "widest-leaf"],
        },
        required: false,
        default: None,
        help: &en_de(
            "Whether, and how, a clear width is derived from the door's leaves.",
            "Ob und wie eine lichte Breite aus den Flügeln der Tür abgeleitet wird.",
        ),
    },
    MeasuredParameter {
        key: "overall_height",
        kind: MeasuredParameterKind::Property,
        required: false,
        default: None,
        help: &en_de(
            "The door's overall height, less its lining and threshold for its clear height.",
            "Die Gesamthöhe der Tür, abzüglich Futter und Schwelle für ihre lichte Höhe.",
        ),
    },
    MeasuredParameter {
        key: "lining_thickness",
        kind: MeasuredParameterKind::Property,
        required: false,
        default: None,
        help: &en_de(
            "The head lining's thickness the door states.",
            "Die Dicke des oberen Futters, die die Tür angibt.",
        ),
    },
    MeasuredParameter {
        key: "threshold_thickness",
        kind: MeasuredParameterKind::Property,
        required: false,
        default: None,
        help: &en_de(
            "The threshold's thickness the door states.",
            "Die Dicke der Schwelle, die die Tür angibt.",
        ),
    },
    MeasuredParameter {
        key: "ramp_selector",
        kind: MeasuredParameterKind::Objects,
        required: false,
        default: None,
        help: &en_de(
            "The ramps that may be a door side's floor: source kinds, `,`-separated, or `@` a selector parameter of the rule.",
            "Die Rampen, die der Boden einer Türseite sein können: Quellarten, durch `,` getrennt, oder mit `@` ein Selektorparameter der Regel.",
        ),
    },
    MeasuredParameter {
        key: "ramp_reach",
        kind: MeasuredParameterKind::Length { minimum: 0.0 },
        required: false,
        default: None,
        help: &en_de(
            "How near the door a ramp must lie in plan, in metres.",
            "Wie nah an der Tür eine Rampe im Grundriss liegen muss, in Metern.",
        ),
    },
    MeasuredParameter {
        key: "member_selector",
        kind: MeasuredParameterKind::Objects,
        required: false,
        default: None,
        help: &en_de(
            "The members whose footprints `member-plan-area` sums.",
            "Die Glieder, deren Grundflächen `member-plan-area` summiert.",
        ),
    },
    MeasuredParameter {
        key: "relationship",
        kind: MeasuredParameterKind::Text,
        required: false,
        default: None,
        help: &en_de(
            "The relationship to the members, as `relationship` declares it.",
            "Die Beziehung zu den Gliedern, wie `relationship` sie angibt.",
        ),
    },
    MeasuredParameter {
        key: "direction",
        kind: MeasuredParameterKind::Text,
        required: false,
        default: None,
        help: &en_de(
            "The direction the relationship is followed in.",
            "Die Richtung, in der die Beziehung verfolgt wird.",
        ),
    },
    MeasuredParameter {
        key: "follow_chain",
        kind: MeasuredParameterKind::Truth,
        required: false,
        default: None,
        help: &en_de(
            "Whether the relationship is followed as a chain.",
            "Ob die Beziehung als Kette verfolgt wird.",
        ),
    },
    MeasuredParameter {
        key: "path",
        kind: MeasuredParameterKind::Path,
        required: false,
        default: None,
        help: &en_de(
            "The relationship steps to the members.",
            "Die Beziehungsschritte zu den Gliedern.",
        ),
    },
    MeasuredParameter {
        key: "skip_absent_relationship_ends",
        kind: MeasuredParameterKind::Truth,
        required: false,
        default: None,
        help: &en_de(
            "Whether a relationship end that is absent is skipped.",
            "Ob ein fehlendes Beziehungsende übersprungen wird.",
        ),
    },
    MeasuredParameter {
        key: "door_type_defaults",
        kind: MeasuredParameterKind::Table,
        required: false,
        default: None,
        help: &en_de(
            "The rule's defaults per door type, used where the door states no value.",
            "Die Vorgaben der Regel je Türtyp, verwendet, wo die Tür keinen Wert angibt.",
        ),
    },
    MeasuredParameter {
        key: "glazing_ratio_per",
        kind: MeasuredParameterKind::Choice {
            options: &["door", "leaf"],
        },
        required: false,
        default: None,
        help: &en_de(
            "Whether a glazing ratio is the door's (`door`, without it) or each leaf's \
             (`leaf`), measured from geometry where the door states none.",
            "Ob ein Verglasungsanteil der der Tür ist (`door`, ohne Angabe) oder der jedes \
             Flügels (`leaf`), aus der Geometrie gemessen, wo die Tür keinen angibt.",
        ),
    },
];

/// The host axes a face is measured in, as `opening-area` reads them.
pub(super) const FACE_AXES: [MeasuredParameter; 2] = [
    MeasuredParameter {
        key: "length_axis",
        kind: MeasuredParameterKind::Choice {
            options: &["extrusion", "profile-x", "profile-y"],
        },
        required: false,
        default: Some("extrusion"),
        help: &en_de(
            "The host's axis along its length.",
            "Die Achse des Wirts entlang seiner Länge.",
        ),
    },
    MeasuredParameter {
        key: "height_axis",
        kind: MeasuredParameterKind::Choice {
            options: &["extrusion", "profile-x", "profile-y"],
        },
        required: false,
        default: Some("profile-y"),
        help: &en_de(
            "The host's axis along its height.",
            "Die Achse des Wirts entlang seiner Höhe.",
        ),
    },
];

const OPENINGS_PATH: MeasuredParameter = MeasuredParameter {
    key: "path",
    kind: MeasuredParameterKind::Path,
    required: true,
    default: None,
    help: &en_de(
        "The relationship steps from the host to its openings.",
        "Die Beziehungsschritte vom Wirt zu seinen Öffnungen.",
    ),
};

pub(super) const OPENINGS_MINIMUM: MeasuredParameter = MeasuredParameter {
    key: "minimum",
    kind: MeasuredParameterKind::Area { minimum: 0.0 },
    required: false,
    default: None,
    help: &en_de(
        "Openings smaller than this many square metres are not counted.",
        "Öffnungen kleiner als so viele Quadratmeter werden nicht gezählt.",
    ),
};

/// The openings a host's path may reach: an opening reached that they
/// cannot decide leaves the host not evaluated.
const OPENINGS_PICKED: MeasuredParameter = selected(
    "openings",
    false,
    &en_de(
        "The openings: their source kinds, `,`-separated, or `@` a selector parameter \
         of the rule; without it, every object the path reaches.",
        "Die Öffnungen: ihre Quellarten, durch `,` getrennt, oder mit `@` ein \
         Selektorparameter der Regel; ohne sie jedes Objekt, das der Pfad erreicht.",
    ),
);

/// Which openings a value cites: every one reached, or those taking area
/// from the middle plane.
const OPENINGS_CITED: MeasuredParameter = MeasuredParameter {
    key: "cites",
    kind: MeasuredParameterKind::Choice {
        options: &["reached", "counted"],
    },
    required: false,
    default: Some("reached"),
    help: &en_de(
        "The openings the value cites: every one the path `reached`, or those `counted`, \
         taking area from the middle plane.",
        "Die Öffnungen, die der Wert nennt: jede, die der Pfad erreicht (`reached`), oder die \
         gezählten (`counted`), die der Mittelebene Fläche nehmen.",
    ),
};

/// A host's openings and the face they void, as `opening-area` and
/// `empty-host` read them.
const HOST_OPENINGS: &[MeasuredParameter] = &[
    OPENINGS_PATH,
    FACE_AXES[0],
    FACE_AXES[1],
    OPENINGS_MINIMUM,
    OPENINGS_PICKED,
    OPENINGS_CITED,
];

pub(super) const ALIGNMENT: MeasuredParameter = MeasuredParameter {
    key: "alignment",
    kind: MeasuredParameterKind::SourceKind,
    required: true,
    default: None,
    help: &en_de(
        "The source kinds of the alignment, `,`-separated; subtypes match. The one \
         object of these kinds the path reaches, or without a path the one in the \
         object's source.",
        "Die Quellarten der Achse, durch `,` getrennt; Untertypen zählen mit. Das eine \
         Objekt dieser Arten, das der Pfad erreicht, oder ohne Pfad das eine in der \
         Quelle des Objekts.",
    ),
};

pub(super) const ALIGNMENT_PATH: MeasuredParameter = MeasuredParameter {
    key: "path",
    kind: MeasuredParameterKind::Path,
    required: false,
    default: None,
    help: &en_de(
        "The relationship steps from the object to its alignment; without it, every \
         object of the alignment's kinds in the object's source is a candidate.",
        "Die Beziehungsschritte vom Objekt zu seiner Achse; ohne sie ist jedes Objekt \
         der Arten der Achse in der Quelle des Objekts ein Kandidat.",
    ),
};

const ALIGNMENT_SERVICES: &[&str] = &["alignment", "type-hierarchy", "relationship-selection"];
const OFF_RANGE: &str = "the reference point's nearest foot lies before the alignment's start \
     or beyond its end";
const AMBIGUOUS_FOOT: &str = "two feet on the alignment are equally near within the \
     measurement's bounds, or none can be decided";
const ALIGNMENT_UNREAD: &str = "the alignment cannot be read as a centreline, the object's \
     reference point cannot be resolved, or not exactly one alignment is selected";
const PARAMETER_UNBOUNDED: &str = "a segment of the alignment follows a law the service cannot \
     bound, such as a transition spiral of an unsupported family";

pub(super) const TERRAIN: MeasuredParameter = MeasuredParameter {
    key: "terrain",
    kind: MeasuredParameterKind::Choice {
        options: &["original", "finished"],
    },
    required: true,
    default: None,
    help: &en_de(
        "The ground measured against: the `original` terrain before construction or the \
         `finished` terrain after it, as supplied beside the model.",
        "Das Gelände, gegen das gemessen wird: das `original` Gelände vor dem Bau oder das \
         `finished` Gelände danach, wie neben dem Modell geliefert.",
    ),
};

const TERRAIN_OUTLINE: MeasuredParameter = MeasuredParameter {
    key: "outline",
    kind: MeasuredParameterKind::SourceKind,
    required: false,
    default: None,
    help: &en_de(
        "The source kinds of the objects whose footprints, united, make the outline, \
         `,`-separated; subtypes match. Without it, the object's own footprint.",
        "Die Quellarten der Objekte, deren vereinigte Grundrisse den Umriss bilden, durch \
         `,` getrennt; Untertypen zählen mit. Ohne sie der eigene Grundriss des Objekts.",
    ),
};

const TERRAIN_OUTLINE_PATH: MeasuredParameter = MeasuredParameter {
    key: "outline_path",
    kind: MeasuredParameterKind::Path,
    required: false,
    default: None,
    help: &en_de(
        "The relationship steps from the object to the outline's objects; without it, \
         every object of the outline's kinds in the object's source.",
        "Die Beziehungsschritte vom Objekt zu den Objekten des Umrisses; ohne sie jedes \
         Objekt der Arten des Umrisses in der Quelle des Objekts.",
    ),
};

const TERRAIN_SERVICES: &[&str] = &[
    "terrain",
    "plan-area",
    "object-frame",
    "vertical-extent",
    "coordinate-system",
    "relationship-selection",
    "type-hierarchy",
];
const TERRAIN_UNSUPPLIED: &str = "no terrain of the named ground is supplied";
const TERRAIN_OUTSIDE: &str = "a plan point measured, or part of the outline, lies outside the \
     terrain surface, or the surface folds over it";
const TERRAIN_UNPLACED: &str = "the terrain is in map coordinates and the object's source states \
     no map conversion, states its map unit inexactly, does not state its world frame as the \
     identity, scales by more than 0.1 % or maps onto another reference system than the \
     terrain names";
const TERRAIN_NO_OUTLINE: &str = "the outline's objects have no footprint the service can \
     measure, or none is selected";

pub(super) const SCAN_DIRECTION: MeasuredParameter = MeasuredParameter {
    key: "direction",
    kind: BODY_AXIS,
    required: true,
    default: None,
    help: &en_de(
        "The axis whose sides are compared: `across` or `along` the body's footprint, an axis \
         of its placement (`own_x`, `own_y`, `own_z`) or a world axis. A side is every surface \
         of the body whose outward normal lies within 45 degrees of it.",
        "Die Achse, deren Seiten verglichen werden: quer (`across`) oder längs (`along`) zum \
         Grundriss des Körpers, eine Achse seiner Platzierung (`own_x`, `own_y`, `own_z`) oder \
         eine Weltachse. Eine Seite ist jede Fläche des Körpers, deren äußere Normale höchstens \
         45 Grad von ihr abweicht.",
    ),
};

pub(super) const SCAN_SIDE: MeasuredParameter = MeasuredParameter {
    key: "side",
    kind: MeasuredParameterKind::Choice {
        options: &["front", "back", "both", "seen"],
    },
    required: true,
    default: None,
    help: &en_de(
        "Which sides are compared: the one facing along the axis (`front`), the one facing \
         against it (`back`), each of the two (`both`), or those the scan has points of \
         (`seen`), so a wall scanned from one room is judged by that side alone and nothing \
         is said of the other.",
        "Welche Seiten verglichen werden: die in Richtung der Achse (`front`), die ihr \
         entgegen (`back`), beide (`both`) oder die, von denen der Scan Punkte hat (`seen`): \
         Eine nur aus einem Raum gescannte Wand wird dann nach dieser Seite beurteilt, und \
         über die andere wird nichts gesagt.",
    ),
};

pub(super) const SCAN_REACH: MeasuredParameter = MeasuredParameter {
    key: "reach",
    kind: MeasuredParameterKind::Length { minimum: 1.0e-6 },
    required: true,
    default: None,
    help: &en_de(
        "How far in front of or behind the side, in metres, a point is still taken as a point \
         of it; at most half the distance to an opposite side. A surface farther off leaves \
         the side without points.",
        "Wie weit vor oder hinter der Seite, in Metern, ein Punkt noch als Punkt von ihr gilt; \
         höchstens der halbe Abstand zu einer gegenüberliegenden Seite. Eine weiter entfernte \
         Fläche lässt die Seite ohne Punkte.",
    ),
};

pub(super) const SCAN_SPACING: MeasuredParameter = MeasuredParameter {
    key: "spacing",
    kind: MeasuredParameterKind::Length { minimum: 1.0e-4 },
    required: true,
    default: None,
    help: &en_de(
        "How near, in metres along the side, a point must lie to a place for the place to \
         count as scanned: about twice the scan's own point spacing there. The smaller it is, \
         the narrower the interval and the denser the scan needed.",
        "Wie nah, in Metern entlang der Seite, ein Punkt an einer Stelle liegen muss, damit \
         sie als gescannt gilt: etwa das Doppelte des dortigen Punktabstands. Je kleiner, \
         desto enger das Intervall und desto dichter der nötige Scan.",
    ),
};

pub(super) const SCAN_SERVICES: &[&str] =
    &["point-cloud", "proximity", "object-frame", "plan-span"];
pub(super) const SCAN_UNSUPPLIED: &str = "no point cloud is supplied, or one supplied could not be placed \
     beside the model or takes more than the memory budget";
pub(super) const SCAN_NO_SIDE: &str = "no surface of the body faces the axis, its surfaces do not close, or \
     the reach is more than half the distance to an opposite side";

const SETBACK_FACTOR: MeasuredParameter = MeasuredParameter {
    key: "factor",
    kind: MeasuredParameterKind::Number { minimum: 0.0 },
    required: true,
    default: None,
    help: &en_de(
        "The setback depth per metre of the wall's height H, such as 0.4; the depth is \
         factor × H, at least `minimum`.",
        "Die Tiefe der Abstandsfläche je Meter der Wandhöhe H, etwa 0,4; die Tiefe ist \
         factor × H, mindestens `minimum`.",
    ),
};

const SETBACK_MINIMUM: MeasuredParameter = MeasuredParameter {
    key: "minimum",
    kind: MeasuredParameterKind::Length { minimum: 0.0 },
    required: false,
    default: None,
    help: &en_de(
        "The least setback depth, in metres, whatever the height; none without it.",
        "Die kleinste Tiefe der Abstandsfläche in Metern, unabhängig von der Höhe; ohne \
         sie keine.",
    ),
};

const SETBACK_ROOF: MeasuredParameter = MeasuredParameter {
    key: "roof",
    kind: MeasuredParameterKind::SourceKind,
    required: false,
    default: None,
    help: &en_de(
        "The source kinds of the roofs (or gables modelled apart) that add to the wall's \
         height, `,`-separated; subtypes match. Those of the wall's source whose footprint \
         overlaps the wall's add `roof_share` of their rise above the wall's top. Taken \
         only with `roof_share`.",
        "Die Quellarten der Dächer (oder getrennt modellierten Giebel), die zur Wandhöhe \
         hinzukommen, durch `,` getrennt; Untertypen zählen mit. Die der Quelle der Wand, \
         deren Grundfläche die der Wand überlappt, fügen `roof_share` ihrer Höhe über der \
         Wandoberkante hinzu. Nur mit `roof_share`.",
    ),
};

const SETBACK_ROOF_SHARE: MeasuredParameter = MeasuredParameter {
    key: "roof_share",
    kind: MeasuredParameterKind::Number { minimum: 0.0 },
    required: false,
    default: None,
    help: &en_de(
        "The share of a roof's rise above the wall's top that counts towards H, such as \
         1/3 or 1. Taken only with `roof`.",
        "Der Anteil der Höhe eines Dachs über der Wandoberkante, der zu H zählt, etwa 1/3 \
         oder 1. Nur mit `roof`.",
    ),
};

/// What every setback value takes: the ground, the depth's factor and
/// minimum, and the roofs adding to the height.
const SETBACK: &[MeasuredParameter] = &[
    TERRAIN,
    SETBACK_FACTOR,
    SETBACK_MINIMUM,
    SETBACK_ROOF,
    SETBACK_ROOF_SHARE,
];

const SETBACK_SERVICES: &[&str] = &[
    "terrain",
    "plan-area",
    "facade-area",
    "vertical-extent",
    "coordinate-system",
    "type-hierarchy",
];
const SETBACK_HEIGHT_UNREAD: &str = "the wall's top above the terrain, or a roof's top or \
     whether it stands over the wall, cannot be read";
const SETBACK_TESSELLATED: &str =
    "the wall is a tessellation, so the directions it looks out along are approximate";
const SETBACK_OTHERS_UNREAD: &str = "a compared wall's setback cannot be measured";

/// The three positions along an alignment take the same parameters.
const ALONG: &[MeasuredParameter] = &[ALIGNMENT, ALIGNMENT_PATH];

const STATION_END: MeasuredParameter = MeasuredParameter {
    key: "end",
    kind: MeasuredParameterKind::Choice {
        options: &["low", "high"],
    },
    required: true,
    default: None,
    help: &en_de(
        "Which end of the body: `low`, its least station, or `high`, its greatest.",
        "Welches Ende des Körpers: `low`, seine kleinste Station, oder `high`, seine größte.",
    ),
};

const STATION: MeasuredParameter = MeasuredParameter {
    key: "station",
    kind: MeasuredParameterKind::Length { minimum: -1.0e6 },
    required: true,
    default: None,
    help: &en_de(
        "The station of the section, in metres, as the alignment labels it through its \
         station equations.",
        "Die Station des Schnitts, in Metern, wie die Achse sie über ihre \
         Stationsgleichungen bezeichnet.",
    ),
};

const SECTION_SERVICES: &[&str] = &["alignment", "type-hierarchy", "relationship-selection"];
const SECTION_UNREAD: &str = "the alignment cannot be read as a centreline, not exactly one \
     alignment is selected, or no station or several distances along it carry the station";
const SECTION_BODY: &str = "the object's body is unmeasured, is no closed solid, or is measured \
     through parts whose overlaps a cut cannot tell apart";
const STATION_OFF_RANGE: &str = "the station lies before the alignment's start or beyond its end";

const ENVELOPE_PARAMETERS: &[MeasuredParameter] = &[
    MeasuredParameter {
        key: "bodies",
        kind: MeasuredParameterKind::Objects,
        required: true,
        default: None,
        help: &en_de(
            "The source kinds of the bodies checked against the envelope, `,`-separated; \
             subtypes match. Every object of these kinds in the alignment's source.",
            "Die Quellarten der gegen die Umgrenzung geprüften Körper, durch `,` getrennt; \
             Untertypen zählen mit. Jedes Objekt dieser Arten in der Quelle der Achse.",
        ),
    },
    MeasuredParameter {
        key: "envelope",
        kind: MeasuredParameterKind::Polygon,
        required: true,
        default: None,
        help: &en_de(
            "The clearance envelope in the section, `lateral:up` vertices in metres, \
             `,`-separated: lateral horizontal, positive to the left of the direction of \
             travel, up vertical above the gradient line.",
            "Die Lichtraumumgrenzung im Schnitt, Eckpunkte `seitlich:oben` in Metern, durch \
             `,` getrennt: seitlich waagerecht, positiv links der Stationierungsrichtung, \
             oben lotrecht über der Gradiente.",
        ),
    },
    MeasuredParameter {
        key: "from",
        kind: MeasuredParameterKind::Length { minimum: -1.0e6 },
        required: true,
        default: None,
        help: &en_de(
            "The station the checked range starts at, in metres.",
            "Die Station, an der der geprüfte Bereich beginnt, in Metern.",
        ),
    },
    MeasuredParameter {
        key: "to",
        kind: MeasuredParameterKind::Length { minimum: -1.0e6 },
        required: true,
        default: None,
        help: &en_de(
            "The station the checked range ends at, in metres; not before `from`.",
            "Die Station, an der der geprüfte Bereich endet, in Metern; nicht vor `from`.",
        ),
    },
    MeasuredParameter {
        key: "step",
        kind: MeasuredParameterKind::Length { minimum: 0.001 },
        required: true,
        default: None,
        help: &en_de(
            "The plan distance between sampled sections, in metres. Between two samples the \
             check is bounded, never interpolated; a step too coarse to decide leaves the \
             value undecided.",
            "Der Abstand der geprüften Schnitte im Lageplan, in Metern. Zwischen zwei \
             Schnitten wird die Prüfung abgeschätzt, nie interpoliert; ein zu grober Schritt \
             lässt den Wert unentschieden.",
        ),
    },
    MeasuredParameter {
        key: "widening",
        kind: MeasuredParameterKind::Table,
        required: false,
        default: None,
        help: &en_de(
            "How much the envelope widens in bends: rows of `radius`, `inner` and `outer`, each \
             row from its radius up to the next. The greatest radius holds for a straight too, so \
             both its sides widen alike, usually by nothing. Named only as a rule parameter.",
            "Wie viel breiter die Umgrenzung in Bögen wird: Zeilen mit `radius`, `inner` und \
             `outer`, jede ab ihrem Radius bis zum nächsten. Der größte Radius gilt auch für die \
             Gerade, seine beiden Seiten sind also gleich, meist null. Nur als Regelparameter.",
        ),
    },
    MeasuredParameter {
        key: "cant",
        kind: MeasuredParameterKind::Truth,
        required: false,
        default: Some("false"),
        help: &en_de(
            "Whether the envelope turns and rises with the rails by the cant at each station; it \
             stays upright where the alignment states no cant.",
            "Ob sich die Umgrenzung an jeder Station mit den Schienen um die Überhöhung neigt und \
             hebt; ohne angegebene Überhöhung bleibt sie aufrecht.",
        ),
    },
];

/// Where the eye and the target stand and how far ahead the available
/// sight distance is looked for.
const SIGHT_DISTANCE_PARAMETERS: &[MeasuredParameter] = &[
    MeasuredParameter {
        key: "obstacles",
        kind: MeasuredParameterKind::Objects,
        required: false,
        default: None,
        help: &en_de(
            "The source kinds of the bodies the sight line must clear, `,`-separated; \
             subtypes match. Every object of these kinds in the alignment's source; without \
             it only the gradient line.",
            "Die Quellarten der Körper, die die Sichtlinie meiden muss, durch `,` getrennt; \
             Untertypen zählen mit. Jedes Objekt dieser Arten in der Quelle der Achse; ohne \
             sie nur die Gradiente.",
        ),
    },
    MeasuredParameter {
        key: "station",
        kind: MeasuredParameterKind::Length { minimum: -1.0e6 },
        required: true,
        default: None,
        help: &en_de(
            "The station the eye stands at, in metres.",
            "Die Station des Augpunkts, in Metern.",
        ),
    },
    MeasuredParameter {
        key: "eye_height",
        kind: MeasuredParameterKind::Length { minimum: 0.001 },
        required: true,
        default: None,
        help: &en_de(
            "How high the eye stands above the gradient line, in metres.",
            "Wie hoch der Augpunkt über der Gradiente liegt, in Metern.",
        ),
    },
    MeasuredParameter {
        key: "eye_offset",
        kind: MeasuredParameterKind::Length { minimum: -1.0e3 },
        required: false,
        default: Some("0"),
        help: &en_de(
            "How far the eye stands to the left of the centreline, in metres; negative to \
             the right.",
            "Wie weit der Augpunkt links der Achse liegt, in Metern; negativ rechts.",
        ),
    },
    MeasuredParameter {
        key: "target_height",
        kind: MeasuredParameterKind::Length { minimum: 0.001 },
        required: true,
        default: None,
        help: &en_de(
            "How high the target stands above the gradient line, in metres.",
            "Wie hoch der Zielpunkt über der Gradiente liegt, in Metern.",
        ),
    },
    MeasuredParameter {
        key: "target_offset",
        kind: MeasuredParameterKind::Length { minimum: -1.0e3 },
        required: false,
        default: Some("0"),
        help: &en_de(
            "How far the target stands to the left of the centreline, in metres; negative \
             to the right.",
            "Wie weit der Zielpunkt links der Achse liegt, in Metern; negativ rechts.",
        ),
    },
    MeasuredParameter {
        key: "range",
        kind: MeasuredParameterKind::Length { minimum: 0.001 },
        required: true,
        default: None,
        help: &en_de(
            "How far ahead the target is looked for, in metres of plan distance; the value \
             is capped there.",
            "Wie weit voraus das Ziel gesucht wird, in Metern der Lagelänge; der Wert endet \
             dort.",
        ),
    },
    MeasuredParameter {
        key: "step",
        kind: MeasuredParameterKind::Length { minimum: 0.001 },
        required: false,
        default: Some("10"),
        help: &en_de(
            "The greatest plan distance between two targets looked at, in metres. Between \
             them the sight line is bounded, never interpolated, and refined where it comes \
             near an obstruction.",
            "Der größte Abstand zweier betrachteter Zielpunkte im Lageplan, in Metern. \
             Dazwischen wird die Sichtlinie abgeschätzt, nie interpoliert, und nahe einem \
             Hindernis verfeinert.",
        ),
    },
    MeasuredParameter {
        key: "over",
        kind: MeasuredParameterKind::Length { minimum: 0.0 },
        required: false,
        default: None,
        help: &en_de(
            "How far on from the station the eye may stand, in metres of plan distance: the \
             value is then the least of every place up to there, proven for all of them.",
            "Bis wie weit hinter der Station der Augpunkt liegen darf, in Metern der Lagelänge: \
             Der Wert ist dann der kleinste aller Stellen bis dorthin, für alle bewiesen.",
        ),
    },
];

/// The parameters of `sight_distances`: those of `available_sight_distance`
/// with a range of stations for the one, cut into stretches.
pub(super) const SIGHTS: [MeasuredParameter; 10] = [
    STATIONS[0],
    STATIONS[1],
    MeasuredParameter {
        key: "every",
        kind: MeasuredParameterKind::Length { minimum: 0.1 },
        required: true,
        default: None,
        help: &en_de(
            "The greatest length of a stretch, in metres.",
            "Die größte Länge eines Abschnitts in Metern.",
        ),
    },
    SIGHT_DISTANCE_PARAMETERS[0],
    SIGHT_DISTANCE_PARAMETERS[2],
    SIGHT_DISTANCE_PARAMETERS[3],
    SIGHT_DISTANCE_PARAMETERS[4],
    SIGHT_DISTANCE_PARAMETERS[5],
    SIGHT_DISTANCE_PARAMETERS[6],
    SIGHT_DISTANCE_PARAMETERS[7],
];

/// The parameter a station profile reads.
const PROFILE_OF: MeasuredParameter = MeasuredParameter {
    key: "of",
    kind: MeasuredParameterKind::Choice {
        options: &[
            "gradient",
            "curvature",
            "cant",
            "cant_ratio",
            "vertical_curvature",
            "height",
        ],
    },
    required: true,
    default: None,
    help: &en_de(
        "The value along the alignment: `gradient` (rise over plan run), `curvature` (plan \
         curvature per metre, positive turning left), `cant` (metres, unsigned), \
         `cant_ratio` (the cant over the rail head distance, unsigned), \
         `vertical_curvature` (the gradient line's curvature per metre, positive in a sag) or \
         `height` (the gradient line's height in the model, in metres).",
        "Der Wert entlang der Achse: `gradient` (Steigung über der Lagelänge), `curvature` \
         (Krümmung im Lageplan je Meter, positiv nach links), `cant` (Meter, ohne \
         Vorzeichen), `cant_ratio` (die Überhöhung über dem Schienenkopfabstand, ohne \
         Vorzeichen), `vertical_curvature` (die Krümmung der Gradiente je Meter, positiv \
         in einer Wanne) oder `height` (die Höhe der Gradiente im Modell, in Metern).",
    ),
};

const PROFILE_STEP: MeasuredParameter = MeasuredParameter {
    key: "step",
    kind: MeasuredParameterKind::Length { minimum: 0.001 },
    required: false,
    default: None,
    help: &en_de(
        "The greatest plan distance between samples, in metres: each piece of the law is \
         split so. Between two samples the value is bounded by its rate, never \
         interpolated; without it each piece of the law is one stretch.",
        "Der größte Abstand der Stützstellen im Lageplan, in Metern: jedes Stück des \
         Gesetzes wird so geteilt. Zwischen zwei Stützstellen wird der Wert über seine \
         Änderungsrate abgeschätzt, nie interpoliert; ohne ihn ist jedes Stück des Gesetzes \
         ein Abschnitt.",
    ),
};

/// The stations a stretch of an alignment runs from and to.
pub(super) const STATIONS: [MeasuredParameter; 2] = [
    MeasuredParameter {
        key: "from",
        kind: MeasuredParameterKind::Length { minimum: -1.0e6 },
        required: false,
        default: None,
        help: &en_de(
            "The station the range starts at, in metres; the alignment's start without it.",
            "Die Station, an der der Bereich beginnt, in Metern; ohne sie der Anfang der Achse.",
        ),
    },
    MeasuredParameter {
        key: "to",
        kind: MeasuredParameterKind::Length { minimum: -1.0e6 },
        required: false,
        default: None,
        help: &en_de(
            "The station the range ends at, in metres, not before `from`; the alignment's end \
             without it.",
            "Die Station, an der der Bereich endet, in Metern, nicht vor `from`; ohne sie das \
             Ende der Achse.",
        ),
    },
];

/// A station range along an alignment, the whole alignment where open.
const PROFILE_RANGE: &[MeasuredParameter] = &[
    PROFILE_OF,
    STATIONS[0],
    STATIONS[1],
    PROFILE_STEP,
    MeasuredParameter {
        key: "rate",
        kind: MeasuredParameterKind::Truth,
        required: false,
        default: None,
        help: &en_de(
            "`true`: the extreme of the value's rate of change along plan distance (per metre) \
             instead of the value, such as the steepest cant ramp of a transition.",
            "`true`: das Extrem der Änderungsrate des Werts entlang der Lagelänge (je Meter) \
             statt des Werts, etwa die steilste Rampe einer Überhöhungsrampe.",
        ),
    },
];

/// A rate of change at a station, or over a stated length from it.
const PROFILE_RATE: &[MeasuredParameter] = &[
    PROFILE_OF,
    MeasuredParameter {
        key: "station",
        kind: MeasuredParameterKind::Length { minimum: -1.0e6 },
        required: true,
        default: None,
        help: &en_de(
            "The station the rate is read at, in metres.",
            "Die Station, an der die Rate gelesen wird, in Metern.",
        ),
    },
    MeasuredParameter {
        key: "over",
        kind: MeasuredParameterKind::Length { minimum: 0.001 },
        required: false,
        default: None,
        help: &en_de(
            "A length in metres: the change from `station` to the station `over` further on, \
             over the plan length between them; without it the derivative at `station`.",
            "Eine Länge in Metern: die Änderung von `station` bis zur Station `over` weiter, \
             über der Lagelänge dazwischen; ohne sie die Ableitung an `station`.",
        ),
    },
];

const PROFILE_SERVICES: &[&str] = &["alignment"];
const PROFILE_NOT_EVALUATED: &[&str] = &[
    "the object is no alignment the service can read as a centreline",
    "a station of the range is carried by no distance or by several, or lies before the \
     alignment's start or beyond its end",
    "a piece of the alignment follows a law whose rate the service cannot bound",
    "the range runs backwards",
];

/// The greatest or least value along a station range.
const fn along(
    name: &'static str,
    label: &'static [LocalizedText],
    help: &'static [LocalizedText],
) -> MeasuredDescriptor {
    MeasuredDescriptor {
        name,
        parameters: PROFILE_RANGE,
        dimension: None,
        services: PROFILE_SERVICES,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: PROFILE_NOT_EVALUATED,
        label,
        help,
    }
}

/// `coverage`: how much of a side must be scanned.
pub(super) const SCAN_COVERAGE: MeasuredParameter = MeasuredParameter {
    key: "coverage",
    kind: MeasuredParameterKind::Number { minimum: 0.0 },
    required: false,
    default: Some("1"),
    help: &en_de(
        "The share of each side, from 0 to 1, that must be scanned; the deviation \
         is then of the scanned part. By default the whole side.",
        "Der Anteil jeder Seite, von 0 bis 1, der gescannt sein muss; die Abweichung \
         ist dann die des gescannten Teils. Ohne Angabe die ganze Seite.",
    ),
};

/// Every measured value, sorted by name.
pub static MEASURED_VALUES: &[MeasuredDescriptor] = &[
    MeasuredDescriptor {
        name: "above_terrain",
        parameters: &[
            TERRAIN,
            MeasuredParameter {
                key: "of",
                kind: MeasuredParameterKind::Choice {
                    options: &["point", "bottom", "top", "level"],
                },
                required: true,
                default: None,
                help: &en_de(
                    "What is measured above the terrain: the object's placement origin \
                     (`point`), its lowest or highest point (`bottom`, `top`), or the elevation \
                     of its level (`level`, the object itself or the one level `path` \
                     reaches).",
                    "Was über dem Gelände gemessen wird: der Platzierungsursprung des Objekts \
                     (`point`), sein tiefster oder höchster Punkt (`bottom`, `top`) oder die \
                     Höhe seines Geschosses (`level`, das Objekt selbst oder das eine \
                     Geschoss, das `path` erreicht).",
                ),
            },
            MeasuredParameter {
                key: "reference",
                kind: MeasuredParameterKind::Choice {
                    options: &["mean", "beneath"],
                },
                required: false,
                default: Some("mean"),
                help: &en_de(
                    "The terrain height measured from: the mean terrain elevation along the \
                     outline (`mean`), or, with `of=point`, the terrain directly beneath the \
                     point (`beneath`).",
                    "Die Geländehöhe, von der gemessen wird: die mittlere Geländehöhe entlang \
                     des Umrisses (`mean`) oder, mit `of=point`, das Gelände direkt unter dem \
                     Punkt (`beneath`).",
                ),
            },
            MeasuredParameter {
                key: "path",
                kind: MeasuredParameterKind::Path,
                required: false,
                default: None,
                help: &en_de(
                    "With `of=level`, the relationship steps from the object to its level; \
                     without it, the object is the level.",
                    "Mit `of=level` die Beziehungsschritte vom Objekt zu seinem Geschoss; ohne \
                     sie ist das Objekt das Geschoss.",
                ),
            },
            TERRAIN_OUTLINE,
            TERRAIN_OUTLINE_PATH,
        ],
        dimension: Some(QuantityDimension::Length),
        services: TERRAIN_SERVICES,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            TERRAIN_UNSUPPLIED,
            TERRAIN_OUTSIDE,
            TERRAIN_UNPLACED,
            TERRAIN_NO_OUTLINE,
            "the object's placement, extent or level cannot be read exactly",
        ],
        label: &en_de("Height above terrain", "Höhe über Gelände"),
        help: &en_de(
            "The height of the object's placement origin, lowest or highest point, or level \
             above the terrain: above the mean terrain elevation along the outline, or above \
             the terrain beneath the point; an interval including the terrain's stated \
             accuracy.",
            "Die Höhe des Platzierungsursprungs, des tiefsten oder höchsten Punkts oder des \
             Geschosses des Objekts über dem Gelände: über der mittleren Geländehöhe entlang \
             des Umrisses oder über dem Gelände unter dem Punkt; ein Intervall einschließlich \
             der angegebenen Genauigkeit des Geländes.",
        ),
    },
    MeasuredDescriptor {
        name: "alignment_cant",
        parameters: ALONG,
        dimension: Some(QuantityDimension::Length),
        services: ALIGNMENT_SERVICES,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            ALIGNMENT_UNREAD,
            OFF_RANGE,
            AMBIGUOUS_FOOT,
            PARAMETER_UNBOUNDED,
        ],
        label: &en_de("Cant", "Überhöhung"),
        help: &en_de(
            "How far one rail head stands above the other at the object's station, \
             unsigned; none when the alignment states no cant.",
            "Wie weit ein Schienenkopf über dem anderen steht, an der Station des Objekts, \
             ohne Vorzeichen; keine, wenn die Achse keine Überhöhung angibt.",
        ),
    },
    MeasuredDescriptor {
        name: "alignment_cant_ratio",
        parameters: ALONG,
        dimension: None,
        services: ALIGNMENT_SERVICES,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            ALIGNMENT_UNREAD,
            OFF_RANGE,
            AMBIGUOUS_FOOT,
            PARAMETER_UNBOUNDED,
        ],
        label: &en_de("Cant ratio", "Überhöhungsverhältnis"),
        help: &en_de(
            "The cant at the object's station over the rail head distance, unsigned: the sine \
             of the bank angle, a plain number; none when the alignment states no cant.",
            "Die Überhöhung an der Station des Objekts über dem Schienenkopfabstand, ohne \
             Vorzeichen: der Sinus des Querneigungswinkels, eine reine Zahl; keine, wenn die \
             Achse keine Überhöhung angibt.",
        ),
    },
    MeasuredDescriptor {
        name: "alignment_curvature",
        parameters: ALONG,
        dimension: None,
        services: ALIGNMENT_SERVICES,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            ALIGNMENT_UNREAD,
            OFF_RANGE,
            AMBIGUOUS_FOOT,
            PARAMETER_UNBOUNDED,
        ],
        label: &en_de("Horizontal curvature", "Krümmung im Lageplan"),
        help: &en_de(
            "The plan curvature of the alignment at the object's station, per metre: positive \
             turning left, zero on a straight.",
            "Die Krümmung der Achse im Lageplan an der Station des Objekts, je Meter: positiv \
             nach links, null auf einer Geraden.",
        ),
    },
    MeasuredDescriptor {
        name: "alignment_gradient",
        parameters: ALONG,
        dimension: None,
        services: ALIGNMENT_SERVICES,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            ALIGNMENT_UNREAD,
            OFF_RANGE,
            AMBIGUOUS_FOOT,
            PARAMETER_UNBOUNDED,
        ],
        label: &en_de("Gradient", "Längsneigung"),
        help: &en_de(
            "The gradient line's rise over plan run at the object's station, positive rising \
             in the direction of travel.",
            "Steigung der Gradiente über der Lagelänge an der Station des Objekts, positiv \
             steigend in Stationierungsrichtung.",
        ),
    },
    MeasuredDescriptor {
        name: "alignment_radius",
        parameters: ALONG,
        dimension: Some(QuantityDimension::Length),
        services: ALIGNMENT_SERVICES,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            ALIGNMENT_UNREAD,
            OFF_RANGE,
            AMBIGUOUS_FOOT,
            PARAMETER_UNBOUNDED,
            "the alignment may run straight there, so its radius is unbounded",
        ],
        label: &en_de("Horizontal radius", "Radius im Lageplan"),
        help: &en_de(
            "The plan radius of the alignment at the object's station, unsigned; not evaluated \
             where the alignment may run straight there.",
            "Der Radius der Achse im Lageplan an der Station des Objekts, ohne Vorzeichen; nicht \
             ausgewertet, wo die Achse dort gerade verlaufen kann.",
        ),
    },
    MeasuredDescriptor {
        name: "alignment_vertical_curvature",
        parameters: ALONG,
        dimension: None,
        services: ALIGNMENT_SERVICES,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            ALIGNMENT_UNREAD,
            OFF_RANGE,
            AMBIGUOUS_FOOT,
            PARAMETER_UNBOUNDED,
        ],
        label: &en_de("Vertical curvature", "Krümmung der Gradiente"),
        help: &en_de(
            "The curvature of the gradient line in its vertical plane at the object's station, \
             per metre: positive in a sag, negative on a crest, zero on a constant gradient.",
            "Die Krümmung der Gradiente in ihrer lotrechten Ebene an der Station des Objekts, je \
             Meter: positiv in einer Wanne, negativ auf einer Kuppe, null bei konstanter \
             Längsneigung.",
        ),
    },
    MeasuredDescriptor {
        name: "alignment_vertical_radius",
        parameters: ALONG,
        dimension: Some(QuantityDimension::Length),
        services: ALIGNMENT_SERVICES,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            ALIGNMENT_UNREAD,
            OFF_RANGE,
            AMBIGUOUS_FOOT,
            PARAMETER_UNBOUNDED,
            "the gradient line may run at a constant gradient there, so its radius is unbounded",
        ],
        label: &en_de("Vertical radius", "Halbmesser der Gradiente"),
        help: &en_de(
            "The radius of the gradient line in its vertical plane at the object's station, \
             unsigned, crest or sag; not evaluated where it may run at a constant gradient \
             there.",
            "Der Halbmesser der Gradiente in ihrer lotrechten Ebene an der Station des Objekts, \
             ohne Vorzeichen, Kuppe oder Wanne; nicht ausgewertet, wo sie dort mit konstanter \
             Längsneigung verlaufen kann.",
        ),
    },
    MeasuredDescriptor {
        name: ANGLE_TO,
        parameters: &[
            MeasuredParameter {
                key: "between",
                kind: MeasuredParameterKind::Choice {
                    options: &["axis", "face_normal"],
                },
                required: false,
                default: Some("axis"),
                help: &en_de(
                    "`axis`: the acute angle between the footprints' long axes in plan; \
                     `face_normal`: the angle between the top faces' normals.",
                    "`axis`: der spitze Winkel zwischen den Längsachsen der Grundrisse; \
                     `face_normal`: der Winkel zwischen den Normalen der Oberseiten.",
                ),
            },
            REFERENCE_PATH,
        ],
        dimension: Some(QuantityDimension::PlaneAngle),
        services: &["plan-span", "relationship-selection", "vertical-extent"],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[NO_GEOMETRY, NO_LONG_AXIS, STANDS_VERTICAL],
        label: &en_de("Angle to", "Winkel zu"),
        help: &en_de(
            "The angle between the object and the objects a path reaches.",
            "Der Winkel zwischen dem Objekt und den Objekten, die ein Pfad erreicht.",
        ),
    },
    MeasuredDescriptor {
        name: "any_external",
        parameters: &[
            MeasuredParameter {
                key: "host_selector",
                kind: MeasuredParameterKind::Objects,
                required: true,
                default: None,
                help: &en_de(
                    "The walls: source kinds, `,`-separated, or `@` a selector parameter of \
                     the rule, whose undecided objects may be walls.",
                    "Die Wände: Quellarten, durch `,` getrennt, oder mit `@` ein \
                     Selektorparameter der Regel, dessen unentschiedene Objekte Wände sein \
                     können.",
                ),
            },
            MeasuredParameter {
                key: "external_property",
                kind: MeasuredParameterKind::Property,
                required: true,
                default: None,
                help: &en_de(
                    "The boolean property a wall declares itself external with.",
                    "Die boolesche Eigenschaft, mit der eine Wand sich als außenliegend angibt.",
                ),
            },
        ],
        dimension: None,
        services: &["property-resolution"],
        exactness: MeasuredExactness::Stated,
        subject: MeasuredSubject::Source,
        not_evaluated: &[WALL_UNDECLARED, UNDECIDED_KIND],
        label: &en_de("Any external wall", "Eine Außenwand"),
        help: &en_de(
            "Whether any of the source's walls declares itself external: 1 where one surely \
             does, 0 where none can, between where a wall declaring nothing or an object that \
             may be a wall could; read in identity order up to the first that does, as \
             `opening-spaces` reads the source.",
            "Ob eine der Wände der Quelle sich als außenliegend angibt: 1, wo eine es sicher \
             tut, 0, wo keine es kann, dazwischen, wo eine Wand ohne Angabe oder ein Objekt, \
             das eine Wand sein kann, es könnte; in Kennungsreihenfolge bis zur ersten \
             gelesen, wie `opening-spaces` die Quelle liest.",
        ),
    },
    plain!(
        MEASURED_AREA,
        Some(QuantityDimension::Area),
        &["plan-area"],
        MeasuredExactness::Measured,
        &[NO_GEOMETRY],
        en_de("Footprint area", "Grundfläche"),
        en_de(
            "The area of the object's footprint in plan, overlaps counted once.",
            "Die Fläche des Grundrisses des Objekts, Überlappungen einmal gezählt."
        )
    ),
    MeasuredDescriptor {
        name: "available_sight_distance",
        parameters: SIGHT_DISTANCE_PARAMETERS,
        dimension: Some(QuantityDimension::Length),
        services: &["alignment", "type-hierarchy"],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            "the object is no alignment the service can read as a centreline, or no station or \
             several distances along it carry the station",
            "the station lies before the alignment's start or beyond its end",
            "a selected obstacle is unmeasured",
            "a segment of the alignment follows a law whose gradient the service cannot bound",
        ],
        label: &en_de("Available sight distance", "Vorhandene Sichtweite"),
        help: &en_de(
            "Of an alignment: how far ahead along it, in metres of plan distance up to \
             `range`, the target stays in view from the eye at `station`: the greatest distance \
             for which the straight sight line to every nearer target clears the gradient line \
             (the road surface in the developed longitudinal profile) and the selected \
             obstacles. Proven clear up to the lower bound and proven blocked at the upper one; \
             an obstacle neither cleared nor proven blocking widens it. Terrain counts only as \
             a selected body.",
            "Einer Achse: wie weit voraus entlang der Achse, in Metern der Lagelänge bis \
             `range`, das Ziel vom Augpunkt an `station` aus sichtbar bleibt: die größte \
             Entfernung, für die die gerade Sichtlinie zu jedem näheren Ziel über der Gradiente \
             (der Fahrbahn im abgewickelten Längsschnitt) bleibt und die ausgewählten \
             Hindernisse meidet. Bis zur unteren Grenze als frei, an der oberen als verdeckt \
             bewiesen; ein weder freies noch sicher verdeckendes Hindernis verbreitert sie. \
             Gelände zählt nur als ausgewählter Körper.",
        ),
    },
    MeasuredDescriptor {
        name: "azimuth",
        parameters: &[NORTH_REFERENCE],
        dimension: Some(QuantityDimension::PlaneAngle),
        services: FACING_SERVICES,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            NO_GEOMETRY,
            NO_OUTWARD_FACE,
            OUTWARD_SIDE_UNDECIDED,
            SEVERAL_DIRECTIONS,
            "the face looking outside is level, so it faces no compass direction",
            NO_TRUE_NORTH,
        ],
        label: &en_de("Azimuth", "Azimut"),
        help: &en_de(
            "The compass direction the object faces, clockwise from north in `[0, 2π)`: \
             the plan direction of the outward normal of its faces looking outside, those \
             of the one direction surely holding the most area (a window's outer face, a \
             wall's external side).",
            "Die Himmelsrichtung, in die das Objekt weist, im Uhrzeigersinn von Norden in \
             `[0, 2π)`: die Grundrissrichtung der äußeren Normale seiner nach außen \
             blickenden Flächen, derjenigen der einen Richtung, die sicher die größte \
             Fläche hat (die Außenseite eines Fensters, die Außenseite einer Wand).",
        ),
    },
    MeasuredDescriptor {
        name: "band_uncovered_area",
        parameters: &[
            SPACED_MEMBERS,
            MEMBER_PATH,
            ANGLE_TOLERANCE,
            MeasuredParameter {
                key: "maximum",
                kind: MeasuredParameterKind::Length { minimum: 0.0 },
                required: true,
                default: None,
                help: &en_de(
                    "The farthest apart a parallel pair may stand and still bound a \
                     band, in metres.",
                    "Der größte Abstand, mit dem ein paralleles Paar noch ein Band \
                     begrenzt, in Metern.",
                ),
            },
            objects(
                "footprints",
                true,
                &en_de(
                    "The source kinds of the footprint objects, such as slabs, \
                     `,`-separated.",
                    "Die Quellarten der Grundrissobjekte, etwa Decken, durch `,` getrennt.",
                ),
            ),
            MeasuredParameter {
                key: "footprint_path",
                kind: MeasuredParameterKind::Path,
                required: true,
                default: None,
                help: &en_de(
                    "The relationship steps from the object to its footprint objects.",
                    "Die Beziehungsschritte vom Objekt zu seinen Grundrissobjekten.",
                ),
            },
        ],
        dimension: Some(QuantityDimension::Area),
        services: PAIRED_PLAN_AREA,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            NO_GEOMETRY,
            "the path reaches no footprint object",
            "a member's extent cannot be read",
        ],
        label: &en_de("Area outside bands", "Fläche außerhalb der Bänder"),
        help: &en_de(
            "The largest area of a footprint the object reaches that lies outside every \
             band between parallel members at most `maximum` apart, as `wall-spacing` \
             measures its coverage.",
            "Die größte Fläche eines erreichten Grundrissobjekts außerhalb aller Bänder \
             zwischen parallelen Bauteilen mit höchstens `maximum` Abstand, wie \
             `wall-spacing` die Abdeckung misst.",
        ),
    },
    MeasuredDescriptor {
        name: BEARING,
        parameters: &[
            MeasuredParameter {
                key: "axis",
                kind: MeasuredParameterKind::Choice {
                    options: &["own_x", "own_y", "long"],
                },
                required: true,
                default: None,
                help: &en_de(
                    "`own_x` or `own_y` of the placement in plan, or the footprint's \
                     `long` axis, which has no direction (a bearing in `[0, π)`).",
                    "`own_x` oder `own_y` der Platzierung im Grundriss oder die `long` \
                     Längsachse des Grundrisses, die keine Richtung hat (in `[0, π)`).",
                ),
            },
            MeasuredParameter {
                key: "reference",
                kind: MeasuredParameterKind::Choice {
                    options: &["project_north", "true_north"],
                },
                required: false,
                default: Some("project_north"),
                help: &en_de(
                    "`project_north`, the plan y axis, or `true_north` as the source \
                     states it.",
                    "`project_north`, die y-Achse des Plans, oder `true_north`, wie die \
                     Quelle sie angibt.",
                ),
            },
        ],
        dimension: Some(QuantityDimension::PlaneAngle),
        services: &["object-frame", "plan-span", "coordinate-system"],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            "the placement is not stated exactly",
            NO_LONG_AXIS,
            "the source states no true north",
            "the axis stands vertical",
        ],
        label: &en_de("Bearing", "Ausrichtung"),
        help: &en_de(
            "The plan bearing of an axis, clockwise from north.",
            "Die Grundrissrichtung einer Achse, im Uhrzeigersinn von Norden.",
        ),
    },
    MeasuredDescriptor {
        name: "body_extent",
        parameters: &[MeasuredParameter {
            key: "axis",
            kind: MeasuredParameterKind::Choice {
                options: &["right", "forward", "up"],
            },
            required: true,
            default: None,
            help: &en_de(
                "The placement's own axis: `right` (its first), `forward` (its second, \
                 across a wall whose layers run along its first) or `up`.",
                "Die eigene Achse der Platzierung: `right` (ihre erste), `forward` (ihre \
                 zweite, quer zu einer Wand, deren Schichten entlang der ersten laufen) \
                 oder `up`.",
            ),
        }],
        dimension: Some(QuantityDimension::Length),
        services: FACES_AND_FRAMES,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            NO_GEOMETRY,
            "the object's placement is not stated or not readable",
        ],
        label: &en_de("Body extent", "Körperausdehnung"),
        help: &en_de(
            "The body's depth along one of its own placement axes, as `body-extent` \
             measures it: the highest less the lowest point projected onto the axis.",
            "Die Tiefe des Körpers entlang einer eigenen Achse seiner Platzierung, wie \
             `body-extent` sie misst: der höchste weniger der tiefste auf die Achse \
             projizierte Punkt.",
        ),
    },
    MeasuredDescriptor {
        name: "body_position",
        parameters: &[
            MeasuredParameter {
                key: "axis",
                kind: MeasuredParameterKind::Choice {
                    options: &["right", "forward", "up"],
                },
                required: true,
                default: None,
                help: &en_de(
                    "The placement's own axis, as for `body_extent`.",
                    "Die eigene Achse der Platzierung, wie bei `body_extent`.",
                ),
            },
            MeasuredParameter {
                key: "end",
                kind: MeasuredParameterKind::Choice {
                    options: &["low", "high"],
                },
                required: true,
                default: None,
                help: &en_de(
                    "`low`, the body's lowest point projected onto the axis, or `high`, its \
                     highest.",
                    "`low`, der tiefste auf die Achse projizierte Punkt des Körpers, oder \
                     `high`, der höchste.",
                ),
            },
        ],
        dimension: Some(QuantityDimension::Length),
        services: FACES_AND_FRAMES,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            NO_GEOMETRY,
            "the object's placement is not stated or not readable",
        ],
        label: &en_de("Body position", "Körperlage"),
        help: &en_de(
            "Where the body begins or ends along one of its own placement axes: its lowest \
             or highest point projected onto the axis, measured from the origin of the \
             coordinates along it. `body_extent` is the high less the low end; the \
             positions are the magnitudes the binary rounding of that difference scales \
             with.",
            "Wo der Körper entlang einer eigenen Achse seiner Platzierung beginnt oder endet: \
             sein tiefster oder höchster auf die Achse projizierter Punkt, gemessen vom \
             Ursprung der Koordinaten entlang der Achse. `body_extent` ist das hohe weniger \
             das tiefe Ende; die Lagen sind die Größen, mit denen die binäre Rundung dieser \
             Differenz wächst.",
        ),
    },
    MeasuredDescriptor {
        name: "body_station",
        parameters: &[ALIGNMENT, ALIGNMENT_PATH, STATION_END],
        dimension: Some(QuantityDimension::Length),
        services: ALIGNMENT_SERVICES,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            "the alignment cannot be read as a centreline, the object has no measured body, or \
             not exactly one alignment is selected",
            "the body reaches before the alignment's start or beyond its end",
            "part of the body lies about as near to one place of the alignment as to another",
        ],
        label: &en_de("Station of a body's end", "Station eines Körperendes"),
        help: &en_de(
            "The least or the greatest station any point of the object's body stands at along the \
             alignment, where `station` reads its reference point alone.",
            "Die kleinste oder größte Station, an der ein Punkt des Körpers des Objekts entlang \
             der Achse liegt; `station` liest dagegen nur seinen Bezugspunkt.",
        ),
    },
    plain!(
        MEASURED_BOTTOM,
        Some(QuantityDimension::Length),
        VERTICAL,
        MeasuredExactness::Measured,
        &[NO_GEOMETRY],
        en_de("Bottom elevation", "Unterkante"),
        en_de(
            "The elevation of the object's lowest point.",
            "Die Höhe des tiefsten Punkts des Objekts."
        )
    ),
    MeasuredDescriptor {
        name: MEASURED_BOTTOM_ABOVE_LEVEL,
        parameters: &[MeasuredParameter {
            key: "path",
            kind: MeasuredParameterKind::Path,
            required: true,
            default: None,
            help: &en_de(
                "The relationship steps from the object to its level.",
                "Die Beziehungsschritte vom Objekt zu seinem Geschoss.",
            ),
        }],
        dimension: Some(QuantityDimension::Length),
        services: &["relationship-selection", "object-frame", "vertical-extent"],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            NO_GEOMETRY,
            "a reached level's placement is not stated exactly",
            "the path reaches levels at different elevations",
        ],
        label: &en_de("Bottom above level", "Unterkante über Geschoss"),
        help: &en_de(
            "The object's bottom above the placement origin of the one level the path \
             reaches; none when it reaches no level.",
            "Die Unterkante des Objekts über dem Ursprung des einen Geschosses, das der \
             Pfad erreicht; keine, wenn er kein Geschoss erreicht.",
        ),
    },
    MeasuredDescriptor {
        name: MEASURED_BOUNDARY_AREA,
        parameters: &[
            MeasuredParameter {
                key: "kind",
                kind: MeasuredParameterKind::SourceKind,
                required: true,
                default: None,
                help: &en_de(
                    "The kind of bounding element, subtypes included.",
                    "Die Art des begrenzenden Bauteils, Untertypen eingeschlossen.",
                ),
            },
            MeasuredParameter {
                key: "plane",
                kind: MeasuredParameterKind::Length { minimum: 0.0 },
                required: false,
                default: Some("0"),
                help: &en_de(
                    "How far from the body's face planes a boundary still counts, in metres.",
                    "Wie weit von den Flächenebenen des Körpers eine Begrenzung noch zählt, \
                     in Metern.",
                ),
            },
        ],
        dimension: Some(QuantityDimension::Area),
        services: &["boundary-coverage", "type-hierarchy"],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            "a boundary names no bounding element",
            "a bounding element's kind cannot be decided",
            NO_GEOMETRY,
        ],
        label: &en_de("Boundary area", "Begrenzungsfläche"),
        help: &en_de(
            "A space's summed space-boundary area against elements of one kind.",
            "Die summierte Raumbegrenzungsfläche eines Raums gegen Bauteile einer Art.",
        ),
    },
    MeasuredDescriptor {
        name: "boundary_coverage_off",
        parameters: &[PLANE],
        dimension: None,
        services: &["boundary-coverage"],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: BOUNDARY_UNMEASURED,
        label: &en_de("Misplaced boundaries", "Falsch platzierte Begrenzungen"),
        help: &en_de(
            "How many of a space's declared boundaries lie on no face of its body, as \
             `space-boundary-coverage` measures it; it cites the elements they bound against \
             and notes the boundaries.",
            "Wie viele Raumbegrenzungen eines Raums auf keiner Fläche seines Körpers liegen, \
             wie `space-boundary-coverage` es misst; er nennt die Bauteile, gegen die sie \
             begrenzen, und vermerkt die Begrenzungen.",
        ),
    },
    MeasuredDescriptor {
        name: "boundary_coverage_overlap",
        parameters: &[PLANE],
        dimension: Some(QuantityDimension::Area),
        services: &["boundary-coverage"],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: BOUNDARY_UNMEASURED,
        label: &en_de("Boundary overlap", "Überlappung der Begrenzungen"),
        help: &en_de(
            "The area a space's declared boundaries cover twice, as \
             `space-boundary-coverage` measures it; it cites the elements of the boundaries \
             that surely overlap and notes those pairs.",
            "Die Fläche, die die Raumbegrenzungen eines Raums doppelt bedecken, wie \
             `space-boundary-coverage` sie misst; er nennt die Bauteile der sicher \
             überlappenden Begrenzungen und vermerkt diese Paare.",
        ),
    },
    MeasuredDescriptor {
        name: "boundary_coverage_share",
        parameters: &[PLANE],
        dimension: None,
        services: &["boundary-coverage"],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: BOUNDARY_UNMEASURED,
        label: &en_de("Boundary coverage", "Bedeckung durch Begrenzungen"),
        help: &en_de(
            "The share of a space body's surface its declared boundaries cover, from 0 to 1, as \
             `space-boundary-coverage` measures it.",
            "Der Anteil der Oberfläche eines Raumkörpers, den seine Raumbegrenzungen bedecken, \
             von 0 bis 1, wie `space-boundary-coverage` ihn misst.",
        ),
    },
    MeasuredDescriptor {
        name: "boundary_coverage_surface",
        parameters: &[PLANE],
        dimension: Some(QuantityDimension::Area),
        services: &["boundary-coverage"],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: BOUNDARY_UNMEASURED,
        label: &en_de("Bounded surface", "Begrenzte Oberfläche"),
        help: &en_de(
            "The area of the space body's surface its declared boundaries are measured \
             against, as `space-boundary-coverage` measures it.",
            "Die Fläche der Oberfläche des Raumkörpers, gegen die seine Raumbegrenzungen \
             gemessen werden, wie `space-boundary-coverage` sie misst.",
        ),
    },
    MeasuredDescriptor {
        name: "boundary_coverage_uncovered",
        parameters: &[PLANE],
        dimension: Some(QuantityDimension::Area),
        services: &["boundary-coverage"],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: BOUNDARY_UNMEASURED,
        label: &en_de("Unbounded surface", "Unbegrenzte Oberfläche"),
        help: &en_de(
            "The area of a space body's surface no declared boundary covers, as \
             `space-boundary-coverage` measures it.",
            "Die Fläche der Oberfläche eines Raumkörpers, die keine Raumbegrenzung bedeckt, \
             wie `space-boundary-coverage` sie misst.",
        ),
    },
    MeasuredDescriptor {
        name: "boundary_covered_share",
        parameters: &[PLANE],
        dimension: None,
        services: &["boundary-coverage"],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[NO_GEOMETRY],
        label: &en_de("Covered boundary share", "Bedeckter Randanteil"),
        help: &en_de(
            "The share of a space body's surface its declared space boundaries cover, from 0 to 1.",
            "Der Anteil der Oberfläche eines Raumkörpers, den seine Raumbegrenzungen bedecken, von 0 bis 1.",
        ),
    },
    MeasuredDescriptor {
        name: "boundary_gap",
        parameters: &[
            ELEMENTS,
            MeasuredParameter {
                key: "at_least",
                kind: MeasuredParameterKind::Length { minimum: 0.0 },
                required: false,
                default: Some("0"),
                help: &en_de(
                    "Only gaps at least this long count, in metres.",
                    "Nur Lücken mindestens dieser Länge zählen, in Metern.",
                ),
            },
            MeasuredParameter {
                key: "measure",
                kind: MeasuredParameterKind::Choice {
                    options: &["total", "longest"],
                },
                required: false,
                default: Some("total"),
                help: &en_de(
                    "Their `total` length, or the `longest`.",
                    "Ihre Gesamtlänge (`total`) oder die längste (`longest`).",
                ),
            },
        ],
        dimension: Some(QuantityDimension::Length),
        services: SPACE,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[SPACE_UNMEASURED],
        label: &en_de("Uncovered boundary", "Unbedeckter Raumrand"),
        help: &en_de(
            "How much of a space's boundary no element covers, as `space-validation` \
             counts it.",
            "Wie viel vom Rand eines Raums kein Bauteil bedeckt, wie \
             `space-validation` es zählt.",
        ),
    },
    MeasuredDescriptor {
        name: "boundary_off_surface_count",
        parameters: &[PLANE],
        dimension: None,
        services: &["boundary-coverage"],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[NO_GEOMETRY],
        label: &en_de(
            "Boundaries off the surface",
            "Begrenzungen neben der Oberfläche",
        ),
        help: &en_de(
            "How many of a space's declared boundaries lie on no face of its body, so \
             cover nothing.",
            "Wie viele Raumbegrenzungen eines Raums auf keiner Fläche seines Körpers \
             liegen und daher nichts bedecken.",
        ),
    },
    MeasuredDescriptor {
        name: "boundary_overlap_area",
        parameters: &[PLANE],
        dimension: Some(QuantityDimension::Area),
        services: &["boundary-coverage"],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[NO_GEOMETRY],
        label: &en_de(
            "Overlapping boundary area",
            "Überlappende Begrenzungsfläche",
        ),
        help: &en_de(
            "The area a space's declared boundaries cover twice.",
            "Die Fläche, die die Raumbegrenzungen doppelt bedecken.",
        ),
    },
    MeasuredDescriptor {
        name: "boundary_uncovered_area",
        parameters: &[PLANE],
        dimension: Some(QuantityDimension::Area),
        services: &["boundary-coverage"],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[NO_GEOMETRY],
        label: &en_de("Uncovered boundary area", "Unbedeckte Begrenzungsfläche"),
        help: &en_de(
            "The area of a space body's surface no declared boundary covers.",
            "Die Fläche der Oberfläche eines Raumkörpers, die keine Raumbegrenzung bedeckt.",
        ),
    },
    MeasuredDescriptor {
        name: "bounds_envelope",
        parameters: &ENVELOPE_DERIVED,
        dimension: None,
        services: ENVELOPE,
        exactness: MeasuredExactness::Stated,
        subject: MeasuredSubject::Object,
        not_evaluated: &[NO_ENVELOPE],
        label: &en_de("Bounds the envelope", "Begrenzt die Hülle"),
        help: &en_de(
            "1 where the derivation is derived around the object (a space bounding the \
             envelope, a member of a group), 0 elsewhere.",
            "1, wo die Ableitung um das Objekt erfolgt (ein Raum, der die Hülle begrenzt, ein \
             Mitglied einer Gruppe), sonst 0.",
        ),
    },
    MeasuredDescriptor {
        name: "cap_coverage",
        parameters: &[
            MeasuredParameter {
                key: "cap",
                kind: MeasuredParameterKind::Choice {
                    options: &["top", "bottom"],
                },
                required: true,
                default: None,
                help: &en_de(
                    "The `top` or `bottom` cap.",
                    "Die obere oder untere Abdeckung.",
                ),
            },
            ELEMENTS,
        ],
        dimension: None,
        services: SPACE,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[SPACE_UNMEASURED],
        label: &en_de("Cap coverage", "Deckenabdeckung"),
        help: &en_de(
            "The share of a space's top or bottom the elements cover, from 0 to 1; none \
             when no element of the kinds named exists.",
            "Der Anteil der Ober- oder Unterseite eines Raums, den die Bauteile bedecken, \
             von 0 bis 1; keiner, wenn kein Bauteil der genannten Arten besteht.",
        ),
    },
    super::members::joined::CENTRE_DISTANCE,
    MeasuredDescriptor {
        name: "centre_line_distance",
        parameters: &[
            kinds(
                "walls",
                &en_de(
                    "The source kinds of the walls beside it, `,`-separated, subtypes included.",
                    "Die Quellarten der Wände daneben, durch `,` getrennt, Untertypen \
                     eingeschlossen.",
                ),
            ),
            MeasuredParameter {
                key: "centre_line",
                kind: MeasuredParameterKind::Choice {
                    options: &["long", "short", "against-wall"],
                },
                required: true,
                default: None,
                help: &en_de(
                    "The footprint's centre line: along its long or short axis, or from the \
                     wall it stands against to its front.",
                    "Die Mittellinie des Grundrisses: entlang seiner langen oder kurzen Achse \
                     oder von der Wand, vor der es steht, zu seiner Vorderseite.",
                ),
            },
            MeasuredParameter {
                key: "side",
                kind: MeasuredParameterKind::Choice {
                    options: &["nearest", "farther"],
                },
                required: false,
                default: Some("nearest"),
                help: &en_de(
                    "The nearer of the two sides' walls, or the farther: every side's wall is \
                     within the farther's distance.",
                    "Die nähere der Wände beider Seiten oder die fernere: jede Seite hat ihre \
                     Wand innerhalb des Abstands der ferneren.",
                ),
            },
            MeasuredParameter {
                key: "reach",
                kind: MeasuredParameterKind::Length { minimum: 0.0 },
                required: true,
                default: None,
                help: &en_de(
                    "How far from the centre line a wall is searched.",
                    "Wie weit von der Mittellinie eine Wand gesucht wird.",
                ),
            },
            metres(
                "inset",
                "0",
                &en_de(
                    "How far the strip beside the footprint is narrowed at both ends.",
                    "Um wie viel der Streifen neben dem Grundriss an beiden Enden verkürzt \
                     wird.",
                ),
            ),
        ],
        dimension: Some(QuantityDimension::Length),
        services: &["plan-span", "type-hierarchy"],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            "the footprint has no long axis",
            "no side is surely nearer a wall than the others",
        ],
        label: &en_de(
            "Distance from the centre line",
            "Abstand von der Mittellinie",
        ),
        help: &en_de(
            "How far the centre line of the footprint's least-area rectangle lies from the \
             nearest wall beside it, square to it; just past `reach` where a wall may but \
             need not lie, none where none may.",
            "Wie weit die Mittellinie des kleinsten umschließenden Rechtecks des Grundrisses \
             von der nächsten Wand daneben liegt, rechtwinklig zu ihr; knapp jenseits von \
             `reach`, wo eine Wand liegen kann, aber nicht muss, keiner, wo keine liegen kann.",
        ),
    },
    super::members::joined::CENTROID,
    plain!(
        CLEAR_HEIGHT,
        Some(QuantityDimension::Length),
        &["space"],
        MeasuredExactness::Measured,
        &[NO_GEOMETRY, "the space's floor or ceiling cannot be found"],
        en_de("Clear height", "Lichte Höhe"),
        en_de(
            "A space's clear height, as the space service measures it for \
             `space-validation`.",
            "Die lichte Höhe eines Raums, wie der Raumdienst sie für \
             `space-validation` misst."
        )
    ),
    MeasuredDescriptor {
        name: CLEAR_WIDTH,
        parameters: &[
            kinds(
                "obstacles",
                &en_de(
                    "The source kinds that narrow it, `,`-separated, subtypes included: \
                     walls, handrails, anything beside or over it.",
                    "Die Quellarten, die sie einengen, durch `,` getrennt, Untertypen \
                     eingeschlossen: Wände, Handläufe, alles daneben oder darüber.",
                ),
            ),
            MeasuredParameter {
                key: "band_from",
                kind: MeasuredParameterKind::Length { minimum: 0.0 },
                required: false,
                default: Some("0"),
                help: &en_de(
                    "The band's bottom above the pitch line, in metres.",
                    "Die Unterkante des Bands über der Steigungslinie, in Metern.",
                ),
            },
            MeasuredParameter {
                key: "band_to",
                kind: MeasuredParameterKind::Length { minimum: 0.0 },
                required: true,
                default: None,
                help: &en_de(
                    "The band's top above the pitch line, in metres.",
                    "Die Oberkante des Bands über der Steigungslinie, in Metern.",
                ),
            },
            MeasuredParameter {
                key: "along",
                kind: MeasuredParameterKind::Choice {
                    options: &["flight", "runs"],
                },
                required: false,
                default: Some("flight"),
                help: &en_de(
                    "A stair `flight`, or a ramp's `runs` (the least over them).",
                    "Ein Treppenlauf (`flight`) oder die Läufe einer Rampe (`runs`, der \
                     kleinste).",
                ),
            },
        ],
        dimension: Some(QuantityDimension::Length),
        services: WALKING,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[NO_WALKING_SURFACE, UNDECIDED_KIND],
        label: &en_de("Clear width", "Lichte Breite"),
        help: &en_de(
            "The narrowest free width across a flight or a ramp's runs between two \
             heights above its pitch line, as `stair-geometry` measures it.",
            "Die kleinste freie Breite quer über einen Lauf oder die Läufe einer Rampe \
             zwischen zwei Höhen über der Steigungslinie, wie `stair-geometry` sie misst.",
        ),
    },
    MeasuredDescriptor {
        name: CLEARANCE_BELOW,
        parameters: &[kinds(
            "spaces",
            &en_de(
                "The source kinds of the spaces whose floors are below, `,`-separated.",
                "Die Quellarten der Räume, deren Böden darunter liegen, durch `,` getrennt.",
            ),
        )],
        dimension: Some(QuantityDimension::Length),
        services: WALKING,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            NO_WALKING_SURFACE,
            UNDECIDED_KIND,
            "the object crosses a floor",
        ],
        label: &en_de("Clearance below", "Durchgangshöhe darunter"),
        help: &en_de(
            "The least height between a flight's or ramp's underside and the floors \
             of the spaces below; none when it stands above none.",
            "Die kleinste Höhe zwischen der Unterseite eines Laufs oder einer Rampe und \
             den Böden der Räume darunter; keine, wenn sie über keinem steht.",
        ),
    },
    MeasuredDescriptor {
        name: "compactness",
        parameters: &[ENVELOPE_ELEMENTS],
        dimension: None,
        services: &["facade-area"],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Project,
        not_evaluated: &[NO_GEOMETRY, ENVELOPE_UNDECIDED, ENVELOPE_OPEN],
        label: &en_de("Compactness (A/V)", "Kompaktheit (A/V)"),
        help: &en_de(
            "Of the project: `envelope_area` over `envelope_volume` of the same elements, \
             per metre (A/V).",
            "Des Projekts: `envelope_area` durch `envelope_volume` derselben Bauteile, je \
             Meter (A/V).",
        ),
    },
    MeasuredDescriptor {
        name: "contact_area",
        parameters: &CONTACT,
        dimension: Some(QuantityDimension::Area),
        services: &["contact", "type-hierarchy"],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[NO_GEOMETRY],
        label: &en_de("Contact area", "Kontaktfläche"),
        help: &en_de(
            "The area of a face in contact with the objects of the kinds named, as `slab-contact` measures it.",
            "Die Fläche einer Seite in Kontakt mit Objekten der genannten Arten, wie `slab-contact` sie misst.",
        ),
    },
    MeasuredDescriptor {
        name: "contact_gap",
        parameters: &CONTACT,
        dimension: Some(QuantityDimension::Length),
        services: &["contact", "type-hierarchy"],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            NO_GEOMETRY,
            "the body has no direction the service can orient",
        ],
        label: &en_de("Contact gap", "Kontaktabstand"),
        help: &en_de(
            "How far the nearest object of the kinds named lies from the face, as the \
             contact service reports it with the contact area; none where it reports \
             none near.",
            "Wie weit das nächste Objekt der genannten Arten von der Fläche entfernt ist, \
             wie der Kontaktdienst es mit der Kontaktfläche meldet; keiner, wo er keines \
             in der Nähe meldet.",
        ),
    },
    MeasuredDescriptor {
        name: "contact_share",
        parameters: &CONTACT,
        dimension: None,
        services: &["contact", "type-hierarchy"],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[NO_GEOMETRY],
        label: &en_de("Contact share", "Kontaktanteil"),
        help: &en_de(
            "The share of the object's area in plan, which is that of its upper or lower \
             side, in contact with the objects of the kinds named, from 0 to 1, as \
             `slab-contact` judges it.",
            "Der Anteil der Grundrissfläche des Objekts, also der seiner Ober- oder \
             Unterseite, in Kontakt mit Objekten der genannten Arten, von 0 bis 1, wie \
             `slab-contact` ihn beurteilt.",
        ),
    },
    MeasuredDescriptor {
        name: "coordinate_reference",
        parameters: &[REFERENCE_SOURCE],
        dimension: None,
        services: &["source-disciplines"],
        exactness: MeasuredExactness::Stated,
        subject: MeasuredSubject::Project,
        not_evaluated: &[
            "the run checks fewer than two sources",
            "no source, or several, of the reference discipline, or sources declaring none",
        ],
        label: &en_de("Coordinate reference", "Koordinatenreferenz"),
        help: &en_de(
            "How many sources of the run are compared with the reference source (the one of \
             the discipline `reference` names, or the first in identity order), which it \
             cites: at least one.",
            "Wie viele Quellen des Laufs mit der Referenzquelle verglichen werden (der der \
             Disziplin, die `reference` nennt, oder der ersten nach Kennung), die er nennt: \
             mindestens eine.",
        ),
    },
    MeasuredDescriptor {
        name: "coordinate_shift",
        parameters: &[
            MeasuredParameter {
                key: "of",
                kind: MeasuredParameterKind::Choice {
                    options: &["world", "site", "map"],
                },
                required: true,
                default: None,
                help: &en_de(
                    "The world frame's origin, the site placement's origin, or the map \
                     conversion's offset in metres.",
                    "Der Ursprung des Weltrahmens, der Ursprung der Grundstücksplatzierung \
                     oder der Versatz der Kartenumrechnung in Metern.",
                ),
            },
            REFERENCE_SOURCE,
        ],
        dimension: Some(QuantityDimension::Length),
        services: COORDINATES,
        exactness: MeasuredExactness::Stated,
        subject: MeasuredSubject::Source,
        not_evaluated: &[
            UNCOMPARED,
            "the map unit is not stated exactly",
            UNGEOREFERENCED,
        ],
        label: &en_de("Coordinate shift", "Koordinatenversatz"),
        help: &en_de(
            "How far the source moves a statement of its coordinate system from \
             the reference source's, as `coordinate-consistency` compares them; none where \
             neither states a site.",
            "Wie weit die Quelle eine Angabe ihres Koordinatensystems gegenüber der \
             Referenzquelle verschiebt, wie `coordinate-consistency` sie vergleicht; \
             keiner, wo keine ein Grundstück angibt.",
        ),
    },
    MeasuredDescriptor {
        name: "coordinate_turn",
        parameters: &[
            MeasuredParameter {
                key: "of",
                kind: MeasuredParameterKind::Choice {
                    options: &["world", "site", "north", "map"],
                },
                required: true,
                default: None,
                help: &en_de(
                    "The world frame's axes, the site placement's axes, true north, or the \
                     map conversion's rotation.",
                    "Die Achsen des Weltrahmens, die Achsen der Grundstücksplatzierung, \
                     geografisch Nord oder die Drehung der Kartenumrechnung.",
                ),
            },
            REFERENCE_SOURCE,
        ],
        dimension: Some(QuantityDimension::PlaneAngle),
        services: COORDINATES,
        exactness: MeasuredExactness::Stated,
        subject: MeasuredSubject::Source,
        not_evaluated: &[UNCOMPARED, UNGEOREFERENCED],
        label: &en_de("Coordinate turn", "Koordinatendrehung"),
        help: &en_de(
            "How far the source turns a statement of its coordinate system from \
             the reference source's, as `coordinate-consistency` compares them; none where \
             neither states a site or true north.",
            "Wie weit die Quelle eine Angabe ihres Koordinatensystems gegenüber der \
             Referenzquelle dreht, wie `coordinate-consistency` sie vergleicht; keine, \
             wo keine ein Grundstück oder geografisch Nord angibt.",
        ),
    },
    MeasuredDescriptor {
        name: COUNT_WITHIN,
        parameters: &[
            COUNTERPARTS,
            MeasuredParameter {
                key: "radius",
                kind: MeasuredParameterKind::Length { minimum: 0.0 },
                required: false,
                default: None,
                help: &en_de(
                    "The greatest distance counted, in metres; either it or `zone`.",
                    "Der größte gezählte Abstand, in Metern; entweder er oder `zone`.",
                ),
            },
            MeasuredParameter {
                key: "from",
                kind: MeasuredParameterKind::Length { minimum: 0.0 },
                required: false,
                default: Some("0"),
                help: &en_de(
                    "The least distance counted, in metres.",
                    "Der kleinste gezählte Abstand, in Metern.",
                ),
            },
            PROJECTION,
            VERTICAL_DIRECTION,
            WITHIN_ZONE,
        ],
        dimension: None,
        services: &[
            "proximity",
            "type-hierarchy",
            "plan-area",
            "coordinate-system",
            "object-frame",
        ],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[NO_GEOMETRY, UNDECIDED_KIND, WITHIN_ZONE_UNREAD],
        label: &en_de("Count within", "Anzahl im Umkreis"),
        help: &en_de(
            "How many counterparts lie within a radius, or in a context zone: an interval \
             from those surely within to those possibly within, a point when every one is \
             decided.",
            "Wie viele Gegenstücke im Umkreis oder in einer Kontextzone liegen: ein \
             Intervall von den sicher bis zu den möglicherweise darin liegenden, ein Punkt, \
             wenn alle entschieden sind.",
        ),
    },
    MeasuredDescriptor {
        name: "counterpart_covering",
        parameters: COVERAGE,
        dimension: None,
        services: &[
            "plan-area",
            "proximity",
            "vertical-extent",
            "plan-span",
            "type-hierarchy",
        ],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            NO_GEOMETRY,
            UNDECIDED_KIND,
            "the element has no long axis for its elevation",
        ],
        label: &en_de("Counterparts covering", "Bedeckende Gegenstücke"),
        help: &en_de(
            "How many counterparts cover part of the element: from those surely covering to \
             every one that may, those whose extent or cover cannot be read included; zero \
             where nothing covers it, nor may.",
            "Wie viele Gegenstücke einen Teil des Bauteils bedecken: von den sicher \
             bedeckenden bis zu allen möglicherweise bedeckenden, auch denen, deren \
             Ausdehnung oder Bedeckung nicht lesbar ist; null, wo nichts sie bedeckt oder \
             bedecken könnte.",
        ),
    },
    MeasuredDescriptor {
        name: "counterpart_infill",
        parameters: COVERAGE,
        dimension: None,
        services: &[
            "plan-area",
            "proximity",
            "vertical-extent",
            "plan-span",
            "type-hierarchy",
        ],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            NO_GEOMETRY,
            UNDECIDED_KIND,
            "the element has no long axis for its elevation",
        ],
        label: &en_de("Frame infill covering", "Bedeckende Rahmenausfachung"),
        help: &en_de(
            "In the elevation, whether the infill of the frame `frame` names covers: 1 where \
             more than `infill_above` is surely uncovered without it, 0 where surely not or \
             no frame is declared, between 0 and 1 where undecided; it cites the frame's \
             members.",
            "In der Ansicht, ob die Ausfachung des Rahmens aus `frame` bedeckt: 1, wo ohne \
             sie sicher mehr als `infill_above` unbedeckt ist, 0, wo sicher nicht oder kein \
             Rahmen angegeben ist, zwischen 0 und 1, wo unentschieden; sie nennt die \
             Rahmenbauteile.",
        ),
    },
    MeasuredDescriptor {
        name: "counterpart_uncovered",
        parameters: COVERAGE,
        dimension: None,
        services: &[
            "plan-area",
            "proximity",
            "vertical-extent",
            "plan-span",
            "type-hierarchy",
        ],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            NO_GEOMETRY,
            UNDECIDED_KIND,
            "the element has no long axis for its elevation",
        ],
        label: &en_de(
            "Part left uncovered by counterparts",
            "Von Gegenstücken unbedeckter Teil",
        ),
        help: &en_de(
            "The part of the element's footprint (m²), height (m) or elevation (m²) outside \
             every counterpart, as `counterpart_uncovered_share` measures it: from the most \
             cover counterparts may give to the least they surely give.",
            "Der Teil der Grundfläche (m²), Höhe (m) oder Ansicht (m²) des Bauteils außerhalb \
             aller Gegenstücke, wie `counterpart_uncovered_share` ihn misst: von der größten \
             möglichen bis zur sicheren Bedeckung.",
        ),
    },
    MeasuredDescriptor {
        name: "counterpart_uncovered_share",
        parameters: COVERAGE,
        dimension: None,
        services: &[
            "plan-area",
            "proximity",
            "vertical-extent",
            "plan-span",
            "type-hierarchy",
        ],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            NO_GEOMETRY,
            UNDECIDED_KIND,
            "the element has no long axis for its elevation",
        ],
        label: &en_de(
            "Share left uncovered by counterparts",
            "Von Gegenstücken unbedeckter Anteil",
        ),
        help: &en_de(
            "The share of the element's footprint, height or elevation outside every \
             counterpart, from 0 to 1, as `counterpart-coverage` measures it: from the most \
             cover counterparts may give to the least they surely give.",
            "Der Anteil der Grundfläche, Höhe oder Ansicht des Bauteils außerhalb aller \
             Gegenstücke, von 0 bis 1, wie `counterpart-coverage` ihn misst: von der größten \
             möglichen bis zur sicheren Bedeckung.",
        ),
    },
    MeasuredDescriptor {
        name: "counterpart_whole",
        parameters: COVERAGE,
        dimension: None,
        services: &[
            "plan-area",
            "proximity",
            "vertical-extent",
            "plan-span",
            "type-hierarchy",
        ],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            NO_GEOMETRY,
            UNDECIDED_KIND,
            "the element has no long axis for its elevation",
        ],
        label: &en_de(
            "Whole measured for coverage",
            "Für die Bedeckung gemessenes Ganzes",
        ),
        help: &en_de(
            "The element's footprint (m²), height (m) or elevation (m²), the whole \
             `counterpart_uncovered_share` is a share of.",
            "Die Grundfläche (m²), Höhe (m) oder Ansicht (m²) des Bauteils, das Ganze, dessen \
             Anteil `counterpart_uncovered_share` ist.",
        ),
    },
    MeasuredDescriptor {
        name: "cover",
        parameters: &[
            MeasuredParameter {
                key: "host_path",
                kind: MeasuredParameterKind::Path,
                required: true,
                default: None,
                help: &en_de(
                    "The relationship steps from the embedded object to its one host.",
                    "Die Beziehungsschritte vom eingebetteten Objekt zu seinem einen Wirt.",
                ),
            },
            MeasuredParameter {
                key: "faces",
                kind: MeasuredParameterKind::Choices {
                    options: &["top", "side", "bottom"],
                },
                required: false,
                default: Some("top,side,bottom"),
                help: &en_de(
                    "The host's faces measured to, by the direction they look: `top` \
                     (within 45° of up), `side` or `bottom`, `,`-separated; the faces the \
                     object is meant to pass through are left out.",
                    "Die Seiten des Wirts, zu denen gemessen wird, nach ihrer Blickrichtung: \
                     oben (`top`, bis 45° von der Senkrechten), seitlich (`side`) oder unten \
                     (`bottom`), durch `,` getrennt; die Seiten, durch die das Objekt \
                     hindurchgehen soll, bleiben weg.",
                ),
            },
        ],
        dimension: Some(QuantityDimension::Length),
        services: &["proximity", "relationship-selection"],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            NO_GEOMETRY,
            "the path reaches several hosts",
            "the host is no exact closed solid",
            "the object is not wholly inside its host, or that cannot be decided",
        ],
        label: &en_de("Cover", "Überdeckung"),
        help: &en_de(
            "The least distance from an embedded object, over its whole body, to the \
             chosen faces of its host: the concrete cover of a bar or a duct; none \
             where the path reaches no host.",
            "Der kleinste Abstand eines eingebetteten Objekts, über seinen ganzen Körper, \
             zu den gewählten Seiten seines Wirts: die Betondeckung eines Stabs oder \
             Hüllrohrs; keiner, wo der Pfad keinen Wirt erreicht.",
        ),
    },
    MeasuredDescriptor {
        name: CROSS_FALL,
        parameters: &[
            MeasuredParameter {
                key: "axis",
                kind: PLAN_AXIS,
                required: true,
                default: None,
                help: &en_de(
                    "The plan axis the fall is read across: world `x` or `y`, or the \
                     object's own `own_x` or `own_y` in plan.",
                    "Die Grundrissachse, quer zu der das Gefälle gelesen wird: `x` oder \
                     `y` der Welt oder die eigene `own_x` oder `own_y` im Grundriss.",
                ),
            },
            FACE,
            FACING[0],
            FACING[1],
        ],
        dimension: Some(QuantityDimension::PlaneAngle),
        services: FACES_AND_FRAMES,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[NO_GEOMETRY, NO_FACE, STANDS_VERTICAL, FACING_UNDECIDED],
        label: &en_de("Cross fall", "Quergefälle"),
        help: &en_de(
            "The face's gradient across a plan axis, unsigned, as an angle; the hull \
             over its pieces.",
            "Das Gefälle der Fläche quer zu einer Grundrissachse, ohne Vorzeichen, als \
             Winkel; die Hülle über ihre Teile.",
        ),
    },
    MeasuredDescriptor {
        name: "declared_external",
        parameters: &ENVELOPE_DERIVED,
        dimension: None,
        services: ENVELOPE,
        exactness: MeasuredExactness::Stated,
        subject: MeasuredSubject::Object,
        not_evaluated: &[NO_ENVELOPE, UNDECLARED],
        label: &en_de("Declared external", "Als außen angegeben"),
        help: &en_de(
            "1 where the model declares the object part of the building envelope (external), \
             0 where it declares it internal, as the derivation reads the declarations.",
            "1, wo das Modell das Objekt als Teil der Gebäudehülle (außen) angibt, 0, wo es \
             es als innen angibt, wie die Ableitung die Angaben liest.",
        ),
    },
    MeasuredDescriptor {
        name: DISTANCE,
        parameters: &[
            COUNTERPARTS,
            MeasuredParameter {
                key: "mode",
                kind: MeasuredParameterKind::Choice {
                    options: &["nearest", "farthest"],
                },
                required: false,
                default: Some("nearest"),
                help: &en_de(
                    "The nearest or the farthest counterpart.",
                    "Das nächste oder das fernste Gegenstück.",
                ),
            },
            PROJECTION,
            VERTICAL_DIRECTION,
            MeasuredParameter {
                key: "subject_surface",
                kind: MeasuredParameterKind::Choice {
                    options: &["top", "bottom"],
                },
                required: false,
                default: None,
                help: &en_de(
                    "With `vertical`: from the object's top or bottom; with \
                     `counterpart_surface`.",
                    "Mit `vertical`: von Ober- oder Unterseite des Objekts; mit \
                     `counterpart_surface`.",
                ),
            },
            MeasuredParameter {
                key: "counterpart_surface",
                kind: MeasuredParameterKind::Choice {
                    options: &["top", "bottom", "nearest"],
                },
                required: false,
                default: None,
                help: &en_de(
                    "With `vertical`: to the counterpart's top, bottom, or the surface \
                     directly over or under the object.",
                    "Mit `vertical`: zur Ober- oder Unterseite des Gegenstücks oder der \
                     Fläche direkt darüber oder darunter.",
                ),
            },
            MeasuredParameter {
                key: "within",
                kind: MeasuredParameterKind::Length { minimum: 0.0 },
                required: false,
                default: Some("1000"),
                help: &en_de(
                    "How far counterparts are searched for, in metres; none within is no \
                     distance.",
                    "Wie weit nach Gegenstücken gesucht wird, in Metern; keines darin ist \
                     kein Abstand.",
                ),
            },
        ],
        dimension: Some(QuantityDimension::Length),
        services: PROXIMITY,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[NO_GEOMETRY, UNDECIDED_KIND, NO_DISTANCE],
        label: &en_de("Distance", "Abstand"),
        help: &en_de(
            "The nearest or farthest counterpart's distance, as `distance` measures \
             it; an undecided counterpart widens it towards the bound it could move.",
            "Der Abstand zum nächsten oder fernsten Gegenstück, wie `distance` ihn misst; \
             ein unentschiedenes Gegenstück weitet ihn zur Grenze, die es verschieben \
             könnte.",
        ),
    },
    MeasuredDescriptor {
        name: "distance_to_feature",
        parameters: &[
            MeasuredParameter {
                key: "feature",
                kind: MeasuredParameterKind::Choice {
                    options: &["ridge", "hip", "valley", "eaves", "verge", "abutment"],
                },
                required: true,
                default: None,
                help: &en_de(
                    "The class of roof feature line measured to, as `roof_features` \
                     classifies it.",
                    "Die Art der Dachlinie, zu der gemessen wird, wie `roof_features` sie \
                     einordnet.",
                ),
            },
            MeasuredParameter {
                key: "roofs",
                kind: MeasuredParameterKind::Objects,
                required: true,
                default: None,
                help: &en_de(
                    "The roofs whose lines are measured to: source kinds, `,`-separated, \
                     or a selector parameter of the rule (`@name`).",
                    "Die Dächer, zu deren Linien gemessen wird: Quellarten, durch `,` \
                     getrennt, oder ein Auswahlparameter der Regel (`@name`).",
                ),
            },
            MeasuredParameter {
                key: "projection",
                kind: MeasuredParameterKind::Choice {
                    options: &["space", "plan"],
                },
                required: false,
                default: Some("space"),
                help: &en_de(
                    "`space` measures the least distance in space, which for an object in \
                     the roof plane is the distance along it; `plan` between the object's \
                     footprint and the line's plan.",
                    "`space` misst den kleinsten Abstand im Raum, für ein Objekt in der \
                     Dachfläche den Abstand entlang ihr; `plan` zwischen dem Grundriss des \
                     Objekts und dem der Linie.",
                ),
            },
            MeasuredParameter {
                key: "tolerance",
                kind: MeasuredParameterKind::Angle { below: 45.0 },
                required: false,
                default: Some("2"),
                help: &en_de(
                    "The tolerance `roof_features` classifies the lines with, in degrees.",
                    "Die Toleranz, mit der `roof_features` die Linien einordnet, in Grad.",
                ),
            },
        ],
        dimension: Some(QuantityDimension::Length),
        services: &["vertical-extent", "proximity", "type-hierarchy"],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            NO_GEOMETRY,
            "a roof's edges cannot be read",
            "a line that may be of the class, but is not surely, may lie nearer than the \
             nearest that surely is",
        ],
        label: &en_de("Distance to a roof line", "Abstand zu einer Dachlinie"),
        help: &en_de(
            "The least distance from the object to the nearest roof feature line of the \
             class on the roofs, such as a skylight's to a valley or a chimney's to the \
             ridge; none when the roofs have no such line.",
            "Der kleinste Abstand vom Objekt zur nächsten Dachlinie der Art auf den \
             Dächern, etwa eines Dachfensters zur Kehle oder eines Schornsteins zum First; \
             keiner, wenn die Dächer keine solche Linie haben.",
        ),
    },
    MeasuredDescriptor {
        name: "door_clear_height",
        parameters: &[
            stated(
                "stated",
                &en_de(
                    "The clear height the door states.",
                    "Die angegebene lichte Höhe der Tür.",
                ),
            ),
            stated(
                "overall",
                &en_de(
                    "The overall height the door states.",
                    "Die angegebene Gesamthöhe der Tür.",
                ),
            ),
            stated(
                "lining",
                &en_de(
                    "The head lining thickness it states.",
                    "Die angegebene Sturzbekleidung.",
                ),
            ),
            stated(
                "threshold",
                &en_de(
                    "The threshold thickness it states.",
                    "Die angegebene Schwellenhöhe.",
                ),
            ),
        ],
        dimension: Some(QuantityDimension::Length),
        services: DOOR,
        exactness: MeasuredExactness::Stated,
        subject: MeasuredSubject::Object,
        not_evaluated: &[NO_DOOR],
        label: &en_de("Door clear height", "Lichte Türhöhe"),
        help: &en_de(
            "A door's clear height, as `keyed-limit`'s `clear-height` reads it: stated, \
             else the overall height less its lining and threshold.",
            "Die lichte Höhe einer Tür, wie `keyed-limit` sie als `clear-height` liest: \
             angegeben, sonst die Gesamthöhe weniger Sturzbekleidung und Schwelle.",
        ),
    },
    MeasuredDescriptor {
        name: "door_clear_width",
        parameters: &[
            stated(
                "stated",
                &en_de(
                    "The clear width the door states.",
                    "Die angegebene lichte Breite der Tür.",
                ),
            ),
            MeasuredParameter {
                key: "from_leaves",
                kind: MeasuredParameterKind::Choice {
                    options: &["passage", "widest-leaf"],
                },
                required: false,
                default: None,
                help: &en_de(
                    "Derive it from the leaves: the whole `passage`, or the `widest-leaf`.",
                    "Aus den Flügeln ableiten: der ganze Durchgang (`passage`) oder der \
                     breiteste Flügel (`widest-leaf`).",
                ),
            },
            stated(
                "overall",
                &en_de(
                    "The overall width the door states.",
                    "Die angegebene Gesamtbreite der Tür.",
                ),
            ),
            MeasuredParameter {
                key: "deduction",
                kind: MeasuredParameterKind::Length { minimum: 0.0 },
                required: false,
                default: None,
                help: &en_de(
                    "The deduction from the overall width, in metres.",
                    "Der Abzug von der Gesamtbreite, in Metern.",
                ),
            },
        ],
        dimension: Some(QuantityDimension::Length),
        services: DOOR,
        exactness: MeasuredExactness::Stated,
        subject: MeasuredSubject::Object,
        not_evaluated: &[NO_DOOR],
        label: &en_de("Door clear width", "Lichte Türbreite"),
        help: &en_de(
            "A door's clear width, as `keyed-limit`'s `clear-width` reads it: stated, \
             else from its leaves, else the overall width less the deduction.",
            "Die lichte Breite einer Tür, wie `keyed-limit` sie als `clear-width` liest: \
             angegeben, sonst aus den Flügeln, sonst die Gesamtbreite weniger dem Abzug.",
        ),
    },
    MeasuredDescriptor {
        name: "drainage_path",
        parameters: &DRAINAGE,
        dimension: Some(QuantityDimension::Length),
        services: &["proximity", "type-hierarchy"],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            NO_GEOMETRY,
            DRAINAGE_UNMEASURED,
            "the selection leaves an outlet undecided",
            "how far water runs cannot be bounded",
        ],
        label: &en_de("Drainage path", "Fließweg"),
        help: &en_de(
            "The longest path water runs on the object's top, down the steepest descent and \
             along its valleys, from a point that drains to where it reaches an outlet's \
             footprint, along the surface; `null` where no point drains.",
            "Der längste Weg, den Wasser auf der Oberseite des Objekts zurücklegt, entlang \
             des steilsten Gefälles und seiner Kehlen, von einer entwässerten Stelle bis zum \
             Grundriss eines Ablaufs, entlang der Fläche; `null`, wo keine Stelle entwässert.",
        ),
    },
    plain!(
        "duplicate_count",
        None,
        SPACE,
        MeasuredExactness::Measured,
        &[SPACE_UNMEASURED],
        en_de("Duplicates", "Duplikate"),
        en_de(
            "How many other spaces' bodies coincide with the space's.",
            "Wie viele andere Räume denselben Körper wie der Raum haben."
        )
    ),
    super::members::volumes::EARTHWORK_VOLUME,
    MeasuredDescriptor {
        name: "effect_covered_area",
        parameters: &EFFECT,
        dimension: Some(QuantityDimension::Area),
        services: &["plan-area", "type-hierarchy"],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[NO_GEOMETRY],
        label: &en_de("Effect-covered area", "Wirkbedeckte Fläche"),
        help: &en_de(
            "The part of the footprint the sources' effect areas cover, as `effective-coverage` measures it.",
            "Der Teil des Grundrisses, den die Wirkbereiche der Quellen bedecken, wie `effective-coverage` ihn misst.",
        ),
    },
    MeasuredDescriptor {
        name: "effect_covered_share",
        parameters: &EFFECT,
        dimension: None,
        services: &["plan-area", "type-hierarchy"],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[NO_GEOMETRY],
        label: &en_de("Effect-covered share", "Wirkbedeckter Anteil"),
        help: &en_de(
            "The share of the footprint the sources' effect areas cover, from 0 to 1.",
            "Der Anteil des Grundrisses, den die Wirkbereiche der Quellen bedecken, von 0 bis 1.",
        ),
    },
    MeasuredDescriptor {
        name: "effective_area",
        parameters: EFFECTIVE,
        dimension: Some(QuantityDimension::Area),
        services: EFFECT_SERVICES,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: EFFECT_UNMEASURED,
        label: &en_de("Area covered against", "Bezugsfläche der Bedeckung"),
        help: &en_de(
            "The area the sources' cover is a share of: the area the element states under \
             `area_property`, or its footprint.",
            "Die Fläche, deren Anteil die Quellen bedecken: die Fläche, die das Bauteil unter \
             `area_property` angibt, oder seine Grundfläche.",
        ),
    },
    MeasuredDescriptor {
        name: "effective_capacity",
        parameters: EFFECTIVE,
        dimension: Some(QuantityDimension::Area),
        services: EFFECT_SERVICES,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: EFFECT_UNMEASURED,
        label: &en_de("Summed capacity", "Summierte Kapazität"),
        help: &en_de(
            "The capacity of the sources whose effect meets the footprint, each times its \
             multiplier, from those surely contributing to every one that may, over the \
             contributions read; `effective_unread` says how many cannot be.",
            "Die Kapazität der Quellen, deren Wirkung den Grundriss erreicht, jede mal ihrem \
             Faktor, von den sicher bis zu allen möglicherweise beitragenden, über die \
             gelesenen Beiträge; `effective_unread` sagt, wie viele nicht lesbar sind.",
        ),
    },
    MeasuredDescriptor {
        name: "effective_covered",
        parameters: EFFECTIVE,
        dimension: Some(QuantityDimension::Area),
        services: EFFECT_SERVICES,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: EFFECT_UNMEASURED,
        label: &en_de("Area the sources cover", "Von den Quellen bedeckte Fläche"),
        help: &en_de(
            "The part of the footprint the sources' effect areas cover, as `effective-coverage` \
             measures it: from what certain sources surely cover to what every source may.",
            "Der Teil des Grundrisses, den die Wirkungsbereiche der Quellen bedecken, wie \
             `effective-coverage` ihn misst: von der sicheren bis zur möglichen Bedeckung.",
        ),
    },
    MeasuredDescriptor {
        name: "effective_reaching",
        parameters: EFFECTIVE,
        dimension: None,
        services: EFFECT_SERVICES,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: EFFECT_UNMEASURED,
        label: &en_de("Sources reaching", "Erreichende Quellen"),
        help: &en_de(
            "How many sources reach the element; stated absent where the element states no \
             area under `area_property`, which is then all there is to say of it.",
            "Wie viele Quellen das Bauteil erreichen; als fehlend angegeben, wo das Bauteil \
             unter `area_property` keine Fläche angibt, was dann alles ist, was sich sagen lässt.",
        ),
    },
    MeasuredDescriptor {
        name: "effective_share",
        parameters: EFFECTIVE,
        dimension: None,
        services: EFFECT_SERVICES,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: EFFECT_UNMEASURED,
        label: &en_de(
            "Share the sources cover",
            "Von den Quellen bedeckter Anteil",
        ),
        help: &en_de(
            "The share of the element's area the sources' effect areas cover, from 0 to 1, as \
             `effective-coverage` measures it; it cites the sources surely contributing.",
            "Der Anteil der Fläche des Bauteils, den die Wirkungsbereiche der Quellen bedecken, \
             von 0 bis 1, wie `effective-coverage` ihn misst; er nennt die sicher \
             beitragenden Quellen.",
        ),
    },
    MeasuredDescriptor {
        name: "effective_unread",
        parameters: EFFECTIVE,
        dimension: None,
        services: EFFECT_SERVICES,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: EFFECT_UNMEASURED,
        label: &en_de("Capacities not read", "Nicht gelesene Kapazitäten"),
        help: &en_de(
            "How many contributions to `effective_capacity` cannot be read: a source stating no \
             capacity or multiplier, or none of another kind, and sources that cannot be \
             placed.",
            "Wie viele Beiträge zu `effective_capacity` nicht lesbar sind: eine Quelle ohne \
             Kapazität oder Faktor oder mit einem anderer Art, und Quellen, die sich nicht \
             verorten lassen.",
        ),
    },
    MeasuredDescriptor {
        name: "elevation_above_datum",
        parameters: &[
            MeasuredParameter {
                key: "of",
                kind: MeasuredParameterKind::Choice {
                    options: &["point", "bottom", "top", "level"],
                },
                required: true,
                default: None,
                help: &en_de(
                    "What is measured: the object's placement origin (`point`), its lowest or \
                     highest point (`bottom`, `top`), or the elevation of its level (`level`, \
                     the object itself or the one level `path` reaches).",
                    "Was gemessen wird: der Platzierungsursprung des Objekts (`point`), sein \
                     tiefster oder höchster Punkt (`bottom`, `top`) oder die Höhe seines \
                     Geschosses (`level`, das Objekt selbst oder das eine Geschoss, das `path` \
                     erreicht).",
                ),
            },
            MeasuredParameter {
                key: "path",
                kind: MeasuredParameterKind::Path,
                required: false,
                default: None,
                help: &en_de(
                    "With `of=level`, the relationship steps from the object to its level; \
                     without it, the object is the level.",
                    "Mit `of=level` die Beziehungsschritte vom Objekt zu seinem Geschoss; ohne \
                     sie ist das Objekt das Geschoss.",
                ),
            },
            MeasuredParameter {
                key: "datum",
                kind: MeasuredParameterKind::Text,
                required: false,
                default: None,
                help: &en_de(
                    "The height system the elevation is asked in, such as `DHHN2016` or \
                     `EPSG:7837`: a model stating another or none is not evaluated. Without it, \
                     whichever system the model states.",
                    "Das Höhensystem, in dem die Höhe gefragt ist, etwa `DHHN2016` oder \
                     `EPSG:7837`: Ein Modell, das ein anderes oder keines angibt, wird nicht \
                     ausgewertet. Ohne Angabe das System, das das Modell angibt.",
                ),
            },
        ],
        dimension: Some(QuantityDimension::Length),
        services: &[
            "coordinate-system",
            "vertical-extent",
            "relationship-selection",
        ],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            "the map conversion cannot be read exactly, or its unit, world frame or scale leaves the heights open",
            "the model's heights are surely not, or not surely, in the `datum` asked for",
            "the object's placement, extent or level cannot be read exactly",
        ],
        label: &en_de("Elevation above datum", "Höhe über dem Höhenbezug"),
        help: &en_de(
            "The elevation of the object's placement origin, lowest or highest point, or level \
             above the vertical datum its model's map conversion states heights in: above sea \
             level, say. None in a model without a map conversion. A map scale other than one \
             leaves an interval, since it may or may not stretch heights.",
            "Die Höhe des Platzierungsursprungs, des tiefsten oder höchsten Punkts oder des \
             Geschosses des Objekts über dem Höhenbezug, in dem die Kartenumrechnung seines \
             Modells Höhen angibt, etwa über dem Meeresspiegel. Keine in einem Modell ohne \
             Kartenumrechnung. Ein Kartenmaßstab ungleich eins lässt ein Intervall, da er \
             Höhen strecken kann oder nicht.",
        ),
    },
    MeasuredDescriptor {
        name: "end_width",
        parameters: &[LANDING_END],
        dimension: Some(QuantityDimension::Length),
        services: FLIGHT,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[NO_FLIGHT, "the width at that end is not measured"],
        label: &en_de("Width at an end", "Breite an einem Ende"),
        help: &en_de(
            "The width a landing at one end of a flight is compared with: the flight's, or \
             a turning flight's tread meeting it.",
            "Die Breite, mit der ein Podest an einem Ende eines Laufs verglichen wird: die \
             des Laufs oder bei einem gewendelten Lauf die der angrenzenden Stufe.",
        ),
    },
    MeasuredDescriptor {
        name: "envelope_area",
        parameters: &[
            ENVELOPE_ELEMENTS,
            MeasuredParameter {
                key: "toward",
                kind: MeasuredParameterKind::Choice {
                    options: &["north", "east", "south", "west"],
                },
                required: false,
                default: None,
                help: &en_de(
                    "Only the faces looking within 45° of this compass direction (north \
                     from 315° up to 45°, east from 45° up to 135°, and so on); a level face \
                     looks in none. Without it, every face.",
                    "Nur die Flächen, die höchstens 45° von dieser Himmelsrichtung abweichen \
                     (Norden von 315° bis unter 45°, Osten von 45° bis unter 135° und so \
                     weiter); eine waagerechte Fläche blickt in keine. Ohne Angabe jede \
                     Fläche.",
                ),
            },
            NORTH_REFERENCE,
        ],
        dimension: Some(QuantityDimension::Area),
        services: FACING_SERVICES,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Project,
        not_evaluated: &[NO_GEOMETRY, NO_TRUE_NORTH],
        label: &en_de("Envelope area", "Hüllfläche"),
        help: &en_de(
            "Of the project: the summed area of the elements' faces looking outside, of any \
             slope, or of those looking towards one compass direction. Faces only partly \
             looking outside, faces that may look the other way and elements the selection \
             leaves undecided add only to the most it may be.",
            "Des Projekts: die Summe der Flächen der Bauteile, die nach außen blicken, jeder \
             Neigung, oder derer, die in eine Himmelsrichtung blicken. Nur teilweise nach \
             außen blickende Flächen, Flächen, die auch anders blicken können, und \
             Bauteile, die die Auswahl offenlässt, erhöhen nur den Höchstwert.",
        ),
    },
    MeasuredDescriptor {
        name: "envelope_intrusions",
        parameters: ENVELOPE_PARAMETERS,
        dimension: None,
        services: &["alignment", "type-hierarchy"],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            "the object is no alignment the service can read as a centreline, or a station \
             of the range is carried by no distance or by several",
            "the range lies partly before the alignment's start or beyond its end",
            "a selected body is unmeasured or is no closed solid",
        ],
        label: &en_de(
            "Clearance envelope intrusions",
            "Eingriffe in die Lichtraumumgrenzung",
        ),
        help: &en_de(
            "How many of the selected bodies reach into the clearance envelope swept along \
             the alignment from `from` to `to`, measured on the alignment: the bodies surely \
             intruding to those that may. Between sampled sections the envelope is grown by \
             how far it can move, so a body crossing it between two samples is never missed; \
             one that cannot be decided widens the count.",
            "Wie viele der ausgewählten Körper in die längs der Achse von `from` bis `to` \
             geführte Lichtraumumgrenzung hineinragen, gemessen an der Achse: von den sicher \
             hineinragenden bis zu denen, die hineinragen können. Zwischen den Schnitten wird \
             die Umgrenzung um ihre mögliche Bewegung vergrößert, sodass ein Körper zwischen \
             zwei Schnitten nie übersehen wird; ein unentscheidbarer verbreitert die Anzahl.",
        ),
    },
    MeasuredDescriptor {
        name: "envelope_size",
        parameters: &ENVELOPE_DERIVED,
        dimension: None,
        services: ENVELOPE,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Project,
        not_evaluated: &[NO_ENVELOPE],
        label: &en_de("Envelope size", "Größe der Hülle"),
        help: &en_de(
            "How many objects the derivation places on the building envelope, whatever the \
             model declares: the project's envelope, derived once per run.",
            "Wie viele Objekte die Ableitung auf die Gebäudehülle legt, was immer das Modell \
             angibt: die Hülle des Projekts, einmal je Lauf abgeleitet.",
        ),
    },
    MeasuredDescriptor {
        name: "envelope_volume",
        parameters: &[ENVELOPE_ELEMENTS],
        dimension: Some(QuantityDimension::Volume),
        services: &["facade-area"],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Project,
        not_evaluated: &[NO_GEOMETRY, ENVELOPE_UNDECIDED, ENVELOPE_OPEN],
        label: &en_de("Envelope volume", "Hüllvolumen"),
        help: &en_de(
            "Of the project: the volume the elements' faces looking outside enclose \
             together, the gross volume of a building its walls, roofs, slabs, windows and \
             doors bound, closed across the reveals in front of windows and doors set back; \
             refused where those faces do not close.",
            "Des Projekts: das Volumen, das die nach außen blickenden Flächen der Bauteile \
             gemeinsam umschließen, das Bruttovolumen eines Gebäudes, das seine Wände, \
             Dächer, Decken, Fenster und Türen begrenzen, über die Laibungen vor \
             zurückgesetzten Fenstern und Türen geschlossen; verweigert, wo diese Flächen \
             sich nicht schließen.",
        ),
    },
    MeasuredDescriptor {
        name: EXTENT,
        parameters: &[
            MeasuredParameter {
                key: "axis",
                kind: OWN_AXIS,
                required: false,
                default: None,
                help: &en_de(
                    "An own axis of the placement (`own_x`, `own_y`, `own_z`) or a world \
                     axis (`x`, `y`, `z`); this or `direction`.",
                    "Eine eigene Achse der Platzierung (`own_x`, `own_y`, `own_z`) oder \
                     eine Weltachse (`x`, `y`, `z`); dies oder `direction`.",
                ),
            },
            MeasuredParameter {
                key: "direction",
                kind: MeasuredParameterKind::Vector,
                required: false,
                default: None,
                help: &en_de(
                    "A world direction `x,y,z`; this or `axis`.",
                    "Eine Weltrichtung `x,y,z`; dies oder `axis`.",
                ),
            },
        ],
        dimension: Some(QuantityDimension::Length),
        services: &["vertical-extent", "object-frame"],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[NO_GEOMETRY, "the placement is not stated exactly"],
        label: &en_de("Extent", "Ausdehnung"),
        help: &en_de(
            "The body's depth along an axis: its highest less its lowest point \
             projected onto it.",
            "Die Tiefe des Körpers entlang einer Achse: sein höchster weniger sein \
             tiefster Punkt, auf sie projiziert.",
        ),
    },
    plain!(
        MEASURED_EXTENT_X,
        Some(QuantityDimension::Length),
        VERTICAL,
        MeasuredExactness::Measured,
        &[NO_GEOMETRY],
        en_de("Extent along x", "Ausdehnung in x"),
        en_de(
            "The body's extent along the world x axis.",
            "Die Ausdehnung des Körpers entlang der x-Achse."
        )
    ),
    plain!(
        MEASURED_EXTENT_Y,
        Some(QuantityDimension::Length),
        VERTICAL,
        MeasuredExactness::Measured,
        &[NO_GEOMETRY],
        en_de("Extent along y", "Ausdehnung in y"),
        en_de(
            "The body's extent along the world y axis.",
            "Die Ausdehnung des Körpers entlang der y-Achse."
        )
    ),
    plain!(
        MEASURED_EXTENT_Z,
        Some(QuantityDimension::Length),
        VERTICAL,
        MeasuredExactness::Measured,
        &[NO_GEOMETRY],
        en_de("Height", "Höhe"),
        en_de(
            "The body's vertical extent.",
            "Die vertikale Ausdehnung des Körpers."
        )
    ),
    MeasuredDescriptor {
        name: "external_declarations",
        parameters: &[
            MeasuredParameter {
                key: "derivations",
                kind: MeasuredParameterKind::Choices {
                    options: &["all-spaces", "gross-area-groups"],
                },
                required: true,
                default: None,
                help: &en_de(
                    "The derivations whose declarations are read, `,`-separated.",
                    "Die Ableitungen, deren Angaben gelesen werden, durch `,` getrennt.",
                ),
            },
            ENVELOPE_BOUNDS[0],
            ENVELOPE_BOUNDS[1],
            ENVELOPE_BOUNDS[2],
            selected(
                "objects",
                true,
                &en_de(
                    "The objects counted: those of the source a selector parameter surely \
                     picks.",
                    "Die gezählten Objekte: die der Quelle, die ein Selektorparameter sicher \
                     wählt.",
                ),
            ),
        ],
        dimension: None,
        services: ENVELOPE,
        exactness: MeasuredExactness::Stated,
        subject: MeasuredSubject::Source,
        not_evaluated: &[NO_ENVELOPE],
        label: &en_de("External declarations", "Angaben als außen"),
        help: &en_de(
            "How many of the source's objects the model declares external in any derivation \
             that can be derived: an interval up to those whose declaration is unknown in one \
             (stating neither external nor internal, or unmeasured).",
            "Wie viele der Objekte der Quelle das Modell in einer ableitbaren Ableitung als \
             außen angibt: ein Intervall bis zu denen, deren Angabe in einer unbekannt ist \
             (weder außen noch innen angegeben oder nicht gemessen).",
        ),
    },
    MeasuredDescriptor {
        name: "facade_area",
        parameters: &[],
        dimension: Some(QuantityDimension::Area),
        services: &["facade-area"],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[NO_GEOMETRY],
        label: &en_de("Facade area", "Fassadenfläche"),
        help: &en_de(
            "The object's facade area, as `plan-area` with `measure` `facade` reads it.",
            "Die Fassadenfläche des Objekts, wie `plan-area` mit `measure` `facade` sie liest.",
        ),
    },
    MeasuredDescriptor {
        name: "face_area",
        parameters: &[],
        dimension: Some(QuantityDimension::Area),
        services: &["facade-area"],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[NO_GEOMETRY],
        label: &en_de("Face area", "Seitenfläche"),
        help: &en_de(
            "The area of the object's largest plane face: a wall's or slab's side.",
            "Die Fläche der größten ebenen Seite des Objekts: die Seite einer Wand oder Decke.",
        ),
    },
    MeasuredDescriptor {
        name: "fall_in_flow",
        parameters: &[],
        dimension: None,
        services: &["distribution-network", "object-frame"],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            "the element states no single inlet and outlet port",
            "the flow direction at the element is undecided",
            "a port's placement is not stated exactly",
            "the inlet lies plumb above or below the outlet",
        ],
        label: &en_de("Fall in flow direction", "Gefälle in Fließrichtung"),
        help: &en_de(
            "How far a run falls in flow direction per unit of plan length, a ratio: from \
             the placement of the port flow enters by (its sink) to the one it leaves by \
             (its source), positive where it falls, negative where it is laid against the \
             flow.",
            "Wie weit ein Strang in Fließrichtung je Grundrisslänge fällt, als Verhältnis: \
             von der Lage des Anschlusses, durch den der Durchfluss eintritt (Senke), zu \
             dem, durch den er austritt (Quelle), positiv bei Gefälle, negativ, wo er gegen \
             die Fließrichtung verlegt ist.",
        ),
    },
    super::members::depths::FARTHEST_DISTANCE,
    MeasuredDescriptor {
        name: "flight_rise",
        parameters: &[super::members::WALKING_LINE_OFFSET],
        dimension: Some(QuantityDimension::Length),
        services: FLIGHT,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[NO_FLIGHT],
        label: &en_de("Flight rise", "Laufhöhe"),
        help: &en_de(
            "How far a stair flight rises, from its base to the top of its last riser.",
            "Wie hoch ein Treppenlauf steigt, von seinem Fuß bis zur Oberkante der letzten \
             Steigung.",
        ),
    },
    MeasuredDescriptor {
        name: "flight_width",
        parameters: &[],
        dimension: Some(QuantityDimension::Length),
        services: FLIGHT,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[NO_FLIGHT, "a tread fills no rectangle along the flight"],
        label: &en_de("Flight width", "Laufbreite"),
        help: &en_de(
            "A stair flight's width: its narrowest tread's, across the direction it climbs.",
            "Die Breite eines Treppenlaufs: die seiner schmalsten Stufe quer zur \
             Laufrichtung.",
        ),
    },
    MeasuredDescriptor {
        name: "floor_area_by_height",
        parameters: &[
            MeasuredParameter {
                key: "from",
                kind: MeasuredParameterKind::Length { minimum: 0.0 },
                required: false,
                default: None,
                help: &en_de(
                    "The least clear height counted, in metres, itself included; without it, \
                     every height below `to`.",
                    "Die kleinste gezählte lichte Höhe in Metern, sie selbst eingeschlossen; \
                     ohne Angabe jede Höhe unter `to`.",
                ),
            },
            MeasuredParameter {
                key: "to",
                kind: MeasuredParameterKind::Length { minimum: 0.0 },
                required: false,
                default: None,
                help: &en_de(
                    "The clear height counted up to, in metres, itself left out; above `from`. \
                     Without it, every height from `from` up.",
                    "Die lichte Höhe in Metern, bis zu der gezählt wird, sie selbst \
                     ausgenommen; größer als `from`. Ohne Angabe jede Höhe ab `from`.",
                ),
            },
        ],
        dimension: Some(QuantityDimension::Area),
        services: SPACE,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            SPACE_UNMEASURED,
            "the space's body is not closed, or its faces are wound against one another",
            "`from` is not below `to`",
        ],
        label: &en_de(
            "Floor area by clear height",
            "Grundfläche nach lichter Höhe",
        ),
        help: &en_de(
            "The plan area of a space's floor above which its clear height lies from `from` up \
             to, but not at, `to`: at each plan point the distance from the lowest point of the \
             space's body up to where the body first ends, so what lies above a dropped \
             ceiling does not count. Without either end, the space's whole floor area.",
            "Die Grundfläche eines Raums, über der seine lichte Höhe mindestens `from` und \
             weniger als `to` beträgt: an jedem Punkt des Grundrisses der Abstand vom tiefsten \
             Punkt des Raumkörpers bis dorthin, wo der Körper zuerst endet, sodass nicht zählt, \
             was über einer abgehängten Decke liegt. Ohne beide Angaben die ganze Grundfläche \
             des Raums.",
        ),
    },
    MeasuredDescriptor {
        name: GRADIENT_DIRECTION,
        parameters: &[FACE, FACING[0], FACING[1]],
        dimension: Some(QuantityDimension::PlaneAngle),
        services: FACES,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            NO_GEOMETRY,
            NO_FACE,
            STANDS_VERTICAL,
            FACING_UNDECIDED,
            "a piece of the face is level, so it descends nowhere",
            "the face descends in directions more than a half turn apart",
        ],
        label: &en_de("Direction of descent", "Fallrichtung"),
        help: &en_de(
            "The plan bearing of the face's steepest descent, clockwise from plan \
             north (the y axis).",
            "Die Grundrissrichtung des steilsten Gefälles der Fläche, im Uhrzeigersinn \
             von Plannord (der y-Achse).",
        ),
    },
    MeasuredDescriptor {
        name: "grid_distance",
        parameters: &[
            MeasuredParameter {
                key: "to",
                kind: MeasuredParameterKind::Choice {
                    options: &["axis", "crossing"],
                },
                required: false,
                default: Some("axis"),
                help: &en_de(
                    "Whether the nearest `axis` is meant, or the nearest `crossing` of two axes of \
                     different families.",
                    "Ob die nächste Achse (`axis`) gemeint ist oder die nächste Kreuzung \
                     (`crossing`) zweier Achsen verschiedener Scharen.",
                ),
            },
            grids::GRID,
            grids::OF,
        ],
        dimension: Some(QuantityDimension::Length),
        services: grids::SERVICES,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: grids::NOT_EVALUATED,
        label: &en_de("Distance to the grid", "Abstand zum Raster"),
        help: &en_de(
            "How far the object lies in plan from the nearest axis or crossing of the structural \
             grids of its source, as far as they are drawn. `null` where the source has no grid.",
            "Wie weit das Objekt im Grundriss von der nächsten Achse oder Kreuzung der \
             Tragwerksraster in seiner Quelle entfernt liegt, soweit sie gezeichnet sind. `null`, \
             wo die Quelle kein Raster hat.",
        ),
    },
    MeasuredDescriptor {
        name: "guard_surfaces",
        parameters: &super::members::GUARD,
        dimension: None,
        services: &["guard", "type-hierarchy"],
        exactness: MeasuredExactness::Stated,
        subject: MeasuredSubject::Project,
        not_evaluated: &[
            "the gaps define no usable search",
            "a role selection leaves objects undecided",
            "the guard service cannot measure the surfaces' exposed edges",
        ],
        label: &en_de("Guarded surfaces measured", "Gemessene Laufflächen"),
        help: &en_de(
            "How many walking surfaces the guard service measured in the one request \
             `guard_edges` lists every surface's edges from, as `horizontal-guard` asks it: \
             refused, as the rule is, where the gaps define no search, a role selection \
             leaves objects undecided or the service cannot measure.",
            "Wie viele Laufflächen der Absturzdienst in der einen Anfrage gemessen hat, aus \
             der `guard_edges` die Kanten jeder Lauffläche liest, wie `horizontal-guard` ihn \
             fragt: abgelehnt, wie die Regel, wo die Lücken keine Suche ergeben, eine \
             Rollenauswahl Objekte unentschieden lässt oder der Dienst nicht messen kann.",
        ),
    },
    MeasuredDescriptor {
        name: "handrail_breaks",
        parameters: &[
            DEFECT_RAILS,
            DEFECT_REACH_ACROSS,
            DEFECT_REACH_ABOVE,
            WALKING_KIND,
            STAIR_PATH,
            STAIR_FLIGHTS,
            optional_kinds(
                "break_doors",
                &en_de(
                    "The source kinds of doors at which a rail may break.",
                    "Die Quellarten der Türen, an denen ein Handlauf enden darf.",
                ),
            ),
            MeasuredParameter {
                key: "landing",
                kind: MeasuredParameterKind::SourceKind,
                required: false,
                default: None,
                help: &en_de(
                    "The source kinds that may carry a landing, for `break_doors`.",
                    "Die Quellarten, die ein Podest tragen können, für `break_doors`.",
                ),
            },
            MeasuredParameter {
                key: "height",
                kind: MeasuredParameterKind::Length { minimum: 0.0 },
                required: false,
                default: None,
                help: &en_de(
                    "How high over a landing a break door stands, for `break_doors`.",
                    "Wie hoch über einem Podest eine Unterbrechungstür steht, für `break_doors`.",
                ),
            },
            MeasuredParameter {
                key: "tolerance",
                kind: MeasuredParameterKind::Length { minimum: 0.0 },
                required: false,
                default: None,
                help: &en_de(
                    "The gap a ramp's rail may leave across a landing.",
                    "Die Lücke, die der Handlauf einer Rampe über einem Podest lassen darf.",
                ),
            },
        ],
        dimension: None,
        services: DEFECTS,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[NO_FLIGHT, DEFECT_OPEN],
        label: &en_de("Handrail breaks", "Handlaufunterbrechungen"),
        help: &en_de(
            "How many times the handrail along a whole stair breaks across its landings, or along a ramp across its landings between runs, as `stair-geometry` and `ramp-geometry` judge it.",
            "Wie oft der Handlauf entlang einer ganzen Treppe über ihren Podesten oder entlang einer Rampe über den Podesten zwischen ihren Läufen unterbrochen ist, wie `stair-geometry` und `ramp-geometry` es beurteilen.",
        ),
    },
    MeasuredDescriptor {
        name: HEADROOM,
        parameters: &[kinds(
            "obstacles",
            &en_de(
                "The source kinds that may stand above, `,`-separated, subtypes included.",
                "Die Quellarten, die darüber stehen können, durch `,` getrennt, \
                 Untertypen eingeschlossen.",
            ),
        )],
        dimension: Some(QuantityDimension::Length),
        services: WALKING,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            NO_WALKING_SURFACE,
            UNDECIDED_KIND,
            "an obstacle crosses the surface",
        ],
        label: &en_de("Headroom", "Kopfhöhe"),
        help: &en_de(
            "The least vertical clearance above a walking surface; none when nothing \
             selected stands above.",
            "Der kleinste lichte Abstand über einer Lauffläche; keiner, wenn nichts \
             Ausgewähltes darüber steht.",
        ),
    },
    MeasuredDescriptor {
        name: "height_above_gradient",
        parameters: ALONG,
        dimension: Some(QuantityDimension::Length),
        services: ALIGNMENT_SERVICES,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[ALIGNMENT_UNREAD, OFF_RANGE, AMBIGUOUS_FOOT],
        label: &en_de("Height above gradient", "Höhe über Gradiente"),
        help: &en_de(
            "The reference point's elevation above the alignment's gradient line at its foot.",
            "Die Höhe des Bezugspunkts über der Gradiente der Achse an seinem Lotfußpunkt.",
        ),
    },
    MeasuredDescriptor {
        name: "height_above_ground",
        parameters: &[LEVEL_PATH, DATUM],
        dimension: Some(QuantityDimension::Length),
        services: LEVELS,
        exactness: MeasuredExactness::Stated,
        subject: MeasuredSubject::Object,
        not_evaluated: &[LEVEL_UNPLACED, "no level lies at or above the datum"],
        label: &en_de("Height above ground", "Höhe über Erdgeschoss"),
        help: &en_de(
            "The level's elevation above the source's ground level: the lowest of its \
             levels at or above the datum.",
            "Die Höhe des Geschosses über dem Erdgeschoss der Quelle: dem niedrigsten \
             Geschoss auf oder über der Bezugshöhe.",
        ),
    },
    MeasuredDescriptor {
        name: "height_above_surface",
        parameters: &[
            selected(
                "surface",
                true,
                &en_de(
                    "The objects whose faces looking up are the surfaces: their source kinds, \
                     `,`-separated, or `@` a selector parameter of the rule, whose undecided \
                     objects beneath leave the height undecided.",
                    "Die Objekte, deren nach oben weisende Seiten die Oberflächen sind: ihre \
                     Quellarten, durch `,` getrennt, oder mit `@` ein Selektorparameter der \
                     Regel, dessen unentschiedene Objekte darunter die Höhe offen lassen.",
                ),
            ),
            MeasuredParameter {
                key: "edge",
                kind: MeasuredParameterKind::Choice {
                    options: &["top", "bottom"],
                },
                required: false,
                default: Some("top"),
                help: &en_de(
                    "The object's edge measured from: its faces looking up (`top`, an \
                     upstand's crest) or down (`bottom`, a sill's underside).",
                    "Die Kante des Objekts, von der gemessen wird: seine nach oben weisenden \
                     Seiten (`top`, die Krone einer Aufkantung) oder nach unten weisenden \
                     (`bottom`, die Unterseite einer Brüstung).",
                ),
            },
        ],
        dimension: Some(QuantityDimension::Length),
        services: &["proximity", "type-hierarchy"],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            NO_GEOMETRY,
            "no selected surface lies beneath part of the edge",
            "a body is tessellated or no closed solid",
            "an object the selection cannot decide may lie beneath",
        ],
        label: &en_de("Height above surface", "Höhe über Oberfläche"),
        help: &en_de(
            "The least vertical distance from the object's top or bottom faces down to the \
             nearest selected surface beneath them, over the whole edge: an upstand's height \
             above a sloped roof.",
            "Der kleinste lotrechte Abstand von den oberen oder unteren Seiten des Objekts \
             zur nächsten gewählten Oberfläche darunter, über die ganze Kante: die Höhe einer \
             Aufkantung über einem geneigten Dach.",
        ),
    },
    MeasuredDescriptor {
        name: "hinged_leaves",
        parameters: &[],
        dimension: None,
        services: &["object-frame"],
        exactness: MeasuredExactness::Stated,
        not_evaluated: &[
            "the leaves of the door are unknown",
            "the door has no hinged leaf",
        ],
        label: &en_de("Hinged leaves", "Drehflügel"),
        help: &en_de(
            "How many hinged leaves a door or window has, as its operation states \
             them; refused for an object with none, so a check of where a door swings \
             is left open there before anything else is read.",
            "Wie viele Drehflügel eine Tür oder ein Fenster hat, wie ihre Bedienart sie \
             angibt; verweigert für ein Objekt ohne, sodass eine Prüfung, wohin eine Tür \
             aufschlägt, dort offen bleibt, bevor anderes gelesen wird.",
        ),
        subject: MeasuredSubject::Object,
    },
    MeasuredDescriptor {
        name: "host_walls",
        parameters: &[
            MeasuredParameter {
                key: "host_selector",
                kind: MeasuredParameterKind::Objects,
                required: true,
                default: None,
                help: &en_de(
                    "The walls: source kinds, `,`-separated, or `@` a selector parameter of \
                     the rule, whose undecided objects may be walls.",
                    "Die Wände: Quellarten, durch `,` getrennt, oder mit `@` ein \
                     Selektorparameter der Regel, dessen unentschiedene Objekte Wände sein \
                     können.",
                ),
            },
            MeasuredParameter {
                key: "external_property",
                kind: MeasuredParameterKind::Property,
                required: true,
                default: None,
                help: &en_de(
                    "The boolean property a wall declares itself external with.",
                    "Die boolesche Eigenschaft, mit der eine Wand sich als außenliegend angibt.",
                ),
            },
        ],
        dimension: None,
        services: &["property-resolution"],
        exactness: MeasuredExactness::Stated,
        subject: MeasuredSubject::Source,
        not_evaluated: &[UNLISTED],
        label: &en_de("Walls", "Wände"),
        help: &en_de(
            "How many walls the source surely holds.",
            "Wie viele Wände die Quelle sicher enthält.",
        ),
    },
    MeasuredDescriptor {
        name: INCLINATION,
        parameters: &[MeasuredParameter {
            key: "axis",
            kind: MeasuredParameterKind::Choice {
                options: &["own_x", "own_y", "own_z"],
            },
            required: true,
            default: None,
            help: &en_de(
                "The object's own axis: `own_z` is measured from the vertical, \
                 `own_x` and `own_y` from the horizontal.",
                "Die eigene Achse des Objekts: `own_z` wird von der Senkrechten \
                 gemessen, `own_x` und `own_y` von der Waagerechten.",
            ),
        }],
        dimension: Some(QuantityDimension::PlaneAngle),
        services: &["object-frame"],
        exactness: MeasuredExactness::Stated,
        subject: MeasuredSubject::Object,
        not_evaluated: &["the placement is not stated exactly"],
        label: &en_de("Inclination", "Neigung"),
        help: &en_de(
            "The tilt of one of the object's placement axes.",
            "Die Neigung einer Achse der Platzierung des Objekts.",
        ),
    },
    MeasuredDescriptor {
        name: "intersection_count",
        parameters: &[
            ELEMENTS,
            MeasuredParameter {
                key: "tolerance",
                kind: MeasuredParameterKind::Length { minimum: 0.0 },
                required: false,
                default: Some("0.005"),
                help: &en_de(
                    "A partial overlap no higher than this, or whose shared plan region \
                     holds no disc wider than this, is no intersection, in metres.",
                    "Eine Teilüberlappung, die nicht höher ist oder deren gemeinsamer \
                     Grundriss keine breitere Kreisscheibe enthält, ist keine Durchdringung, \
                     in Metern.",
                ),
            },
        ],
        dimension: None,
        services: SPACE,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[SPACE_UNMEASURED],
        label: &en_de("Intersections", "Durchdringungen"),
        help: &en_de(
            "How many bodies contain, are contained by or substantially intersect the \
             space, as `space-validation` counts them.",
            "Wie viele Körper den Raum enthalten, in ihm liegen oder ihn wesentlich \
             durchdringen, wie `space-validation` sie zählt.",
        ),
    },
    MeasuredDescriptor {
        name: "landing_clear_width",
        parameters: &[
            LANDING_OBJECTS,
            LANDING_END,
            kinds(
                "obstacles",
                &en_de(
                    "The source kinds that narrow it, `,`-separated, subtypes included.",
                    "Die Quellarten, die sie einengen, durch `,` getrennt, Untertypen \
                     eingeschlossen.",
                ),
            ),
            need_metres(
                "band_from",
                &en_de(
                    "The band's bottom above the landing's level.",
                    "Die Unterkante des Bands über der Podesthöhe.",
                ),
            ),
            need_metres(
                "band_to",
                &en_de(
                    "The band's top above the landing's level.",
                    "Die Oberkante des Bands über der Podesthöhe.",
                ),
            ),
        ],
        dimension: Some(QuantityDimension::Length),
        services: FLIGHT,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            NO_FLIGHT,
            "no selected obstacle bounds a side of the landing",
        ],
        label: &en_de("Landing clear width", "Lichte Podestbreite"),
        help: &en_de(
            "The clear width of the landing at one end of a flight between two heights above \
             its level, across the direction leaving the flight; none when no selected object \
             carries one.",
            "Die lichte Breite des Podests an einem Ende eines Laufs zwischen zwei Höhen über \
             seiner Höhe, quer zur Richtung aus dem Lauf; keine, wenn kein ausgewähltes Objekt \
             eines trägt.",
        ),
    },
    MeasuredDescriptor {
        name: "landing_count",
        parameters: &[LANDING_OBJECTS, LANDING_END, WALKING_KIND],
        dimension: None,
        services: FLIGHT,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[NO_FLIGHT, UNDECIDED_KIND],
        label: &en_de("Landings at an end", "Podeste an einem Ende"),
        help: &en_de(
            "Whether a landing of the kinds meets one end of a flight or ramp: 1 or 0.",
            "Ob ein Podest der Arten ein Ende eines Laufs oder einer Rampe trifft: 1 oder 0.",
        ),
    },
    MeasuredDescriptor {
        name: "landing_depth",
        parameters: &[LANDING_OBJECTS, LANDING_END, WALKING_KIND],
        dimension: Some(QuantityDimension::Length),
        services: FLIGHT,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[NO_FLIGHT, UNDECIDED_KIND, LANDING_UNMEASURED],
        label: &en_de("Landing depth", "Podesttiefe"),
        help: &en_de(
            "How deep the landing at one end of a flight or ramp is along the walking \
             direction; none when no selected object carries one.",
            "Wie tief das Podest an einem Ende eines Laufs oder einer Rampe in \
             Gehrichtung ist; keine, wenn kein ausgewähltes Objekt eines trägt.",
        ),
    },
    MeasuredDescriptor {
        name: "landing_door_conflicts",
        parameters: &[
            DEFECT_LANDING,
            kinds(
                "doors",
                &en_de(
                    "The source kinds of doors, `,`-separated.",
                    "Die Quellarten der Türen, durch `,` getrennt.",
                ),
            ),
            need_metres(
                "height",
                &en_de(
                    "How high the column over each landing reaches.",
                    "Wie hoch die Säule über jedem Podest reicht.",
                ),
            ),
            yes_no(
                "swing",
                &en_de(
                    "Whether a door swinging over a landing counts too.",
                    "Ob auch eine über ein Podest aufschlagende Tür zählt.",
                ),
            ),
            WALKING_KIND,
        ],
        dimension: None,
        services: DEFECTS,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[NO_FLIGHT, DEFECT_OPEN],
        label: &en_de("Doors at landings", "Türen an Podesten"),
        help: &en_de(
            "How many landings at the ends of a flight or ramp a door stands in the column over, or with `swing=yes` swings over.",
            "An wie vielen Podesten an den Enden eines Laufs oder einer Rampe eine Tür in der Säule darüber steht oder mit `swing=yes` darüber aufschlägt.",
        ),
    },
    MeasuredDescriptor {
        name: "landing_width",
        parameters: &[LANDING_OBJECTS, LANDING_END, WALKING_KIND],
        dimension: Some(QuantityDimension::Length),
        services: FLIGHT,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[NO_FLIGHT, UNDECIDED_KIND, LANDING_UNMEASURED],
        label: &en_de("Landing width", "Podestbreite"),
        help: &en_de(
            "How wide the landing at one end of a flight or ramp is across the walking \
             direction; none when no selected object carries one.",
            "Wie breit das Podest an einem Ende eines Laufs oder einer Rampe quer zur \
             Gehrichtung ist; keine, wenn kein ausgewähltes Objekt eines trägt.",
        ),
    },
    plain!(
        "largest_unallocated_region",
        Some(QuantityDimension::Area),
        SPACE,
        MeasuredExactness::Measured,
        &[SPACE_UNMEASURED],
        en_de("Largest unallocated region", "Größte unzugeordnete Fläche"),
        en_de(
            "The largest connected region of a storey's floor no space covers; zero when \
             none is.",
            "Die größte zusammenhängende Geschossfläche, die kein Raum bedeckt; null, wenn \
             keine."
        )
    ),
    plain!(
        "leaf_count",
        None,
        &["object-frame"],
        MeasuredExactness::Stated,
        &["the door states no leaves"],
        en_de("Leaves", "Flügel"),
        en_de(
            "How many leaves a door or window has.",
            "Wie viele Flügel eine Tür oder ein Fenster hat."
        )
    ),
    MeasuredDescriptor {
        name: "leaf_width",
        parameters: &[MeasuredParameter {
            key: "measure",
            kind: MeasuredParameterKind::Choice {
                options: &["widest", "narrowest", "total"],
            },
            required: false,
            default: Some("widest"),
            help: &en_de(
                "The `widest` leaf, the `narrowest`, or their `total`.",
                "Der breiteste Flügel (`widest`), der schmalste (`narrowest`) oder ihre \
                 Summe (`total`).",
            ),
        }],
        dimension: Some(QuantityDimension::Length),
        services: &["object-frame"],
        exactness: MeasuredExactness::Stated,
        subject: MeasuredSubject::Object,
        not_evaluated: &["the door states no leaves"],
        label: &en_de("Leaf width", "Flügelbreite"),
        help: &en_de(
            "A width of a door's or window's leaves.",
            "Eine Breite der Flügel einer Tür oder eines Fensters.",
        ),
    },
    MeasuredDescriptor {
        name: LENGTH,
        parameters: &[MeasuredParameter {
            key: "axis",
            kind: MeasuredParameterKind::Choice {
                options: &["own_x", "own_y", "own_z", "along", "across"],
            },
            required: false,
            default: Some("own_x"),
            help: &en_de(
                "The member's own axis it is swept along: `own_x` for a beam or member \
                 as placed, `own_z` for a column; or `along` or `across` its footprint, \
                 whatever its placement.",
                "Die eigene Achse, entlang der das Bauteil verläuft: `own_x` für einen \
                 Träger, `own_z` für eine Stütze; oder längs (`along`) oder quer \
                 (`across`) zu seinem Grundriss, unabhängig von der Platzierung.",
            ),
        }],
        dimension: Some(QuantityDimension::Length),
        services: &["vertical-extent", "object-frame", "plan-span"],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            NO_GEOMETRY,
            "the placement is not stated exactly",
            NOT_THE_BODYS,
            UNORIENTED,
        ],
        label: &en_de("Length", "Länge"),
        help: &en_de(
            "A member's length: its body's extent along its own sweep axis.",
            "Die Länge eines Bauteils: die Ausdehnung seines Körpers entlang seiner \
             eigenen Achse.",
        ),
    },
    MeasuredDescriptor {
        name: "level_elevation",
        parameters: &[LEVEL_PATH],
        dimension: Some(QuantityDimension::Length),
        services: LEVELS,
        exactness: MeasuredExactness::Stated,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            LEVEL_UNPLACED,
            "the path reaches levels at different elevations",
        ],
        label: &en_de("Level elevation", "Geschosshöhe über Null"),
        help: &en_de(
            "The elevation of the level's placement origin; none when the path reaches no \
             level.",
            "Die Höhe des Platzierungsursprungs des Geschosses; keine, wenn der Pfad kein \
             Geschoss erreicht.",
        ),
    },
    plain!(
        MEASURED_LEVEL_HEIGHT,
        Some(QuantityDimension::Length),
        &["property-resolution"],
        MeasuredExactness::Stated,
        &["the source does not state storey elevations"],
        en_de("Storey height", "Geschosshöhe"),
        en_de(
            "A storey's height to the next storey of the same spatial parent, as the \
             source states it; none for the highest storey.",
            "Die Höhe eines Geschosses bis zum nächsten Geschoss desselben räumlichen \
             Elternteils, wie die Quelle sie angibt; keine für das oberste Geschoss."
        )
    ),
    MeasuredDescriptor {
        name: "level_index",
        parameters: &[LEVEL_PATH, DATUM],
        dimension: None,
        services: LEVELS,
        exactness: MeasuredExactness::Stated,
        subject: MeasuredSubject::Object,
        not_evaluated: &[LEVEL_UNPLACED, "no level lies at or above the datum"],
        label: &en_de("Level index", "Geschossindex"),
        help: &en_de(
            "The level's index counted from the ground level: 0 on it, up above and \
             negative below; levels at one elevation share an index.",
            "Der Index des Geschosses vom Erdgeschoss aus: 0 auf ihm, aufwärts darüber, \
             negativ darunter; Geschosse gleicher Höhe teilen einen Index.",
        ),
    },
    MeasuredDescriptor {
        name: "level_rise",
        parameters: &[
            LEVEL_KINDS,
            LEVEL_ORDER,
            LEVEL_ANCHOR,
            LEVEL_PATH,
            LEVEL_ENDS[0],
            LEVEL_ENDS[1],
            LEVEL_ENDS[2],
            LEVEL_ENDS[3],
        ],
        dimension: Some(QuantityDimension::Length),
        services: LEVEL_SERVICES,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            LEVEL_UNORDERED,
            "the highest level's rise is undecided, or its contents cannot be measured",
        ],
        label: &en_de("Level rise", "Geschosshöhe"),
        help: &en_de(
            "A level's height as `level-spacing` measures it: the rise of its `order` to \
             the next level up among its anchor's levels, the highest one's from its \
             contents; none for an ignored level.",
            "Die Höhe eines Geschosses, wie `level-spacing` sie misst: der Anstieg seiner \
             Höhenlage (`order`) zum nächsthöheren Geschoss seines Ankers, die des höchsten \
             aus seinem Inhalt; keine für ein übergangenes Geschoss.",
        ),
    },
    MeasuredDescriptor {
        name: "levels_above",
        parameters: &STOREYS,
        dimension: None,
        services: &["property-resolution", "relationship-selection"],
        exactness: MeasuredExactness::Stated,
        subject: MeasuredSubject::Object,
        not_evaluated: &[STOREYS_UNORDERED],
        label: &en_de("Storeys above", "Geschosse darüber"),
        help: &en_de(
            "How many storeys of the object's source lie above its storey by their \
             `Elevation` attribute, a whole number: none on the top storey, as \
             `slab-contact` decides it.",
            "Wie viele Geschosse der Quelle des Objekts nach ihrem Attribut `Elevation` über \
             seinem Geschoss liegen, eine ganze Zahl: keines auf dem obersten Geschoss, wie \
             `slab-contact` es entscheidet.",
        ),
    },
    MeasuredDescriptor {
        name: "levels_below",
        parameters: &STOREYS,
        dimension: None,
        services: &["property-resolution", "relationship-selection"],
        exactness: MeasuredExactness::Stated,
        subject: MeasuredSubject::Object,
        not_evaluated: &[STOREYS_UNORDERED],
        label: &en_de("Storeys below", "Geschosse darunter"),
        help: &en_de(
            "How many storeys of the object's source lie below its storey by their \
             `Elevation` attribute, a whole number: none on the bottom storey, as \
             `slab-contact` decides it.",
            "Wie viele Geschosse der Quelle des Objekts nach ihrem Attribut `Elevation` \
             unter seinem Geschoss liegen, eine ganze Zahl: keines auf dem untersten \
             Geschoss, wie `slab-contact` es entscheidet.",
        ),
    },
    MeasuredDescriptor {
        name: "light_area",
        parameters: &[
            LIGHT[0], LIGHT[1], LIGHT[2], LIGHT[3], LIGHT[4], LIGHT[5], LIGHT[6], LIGHT[7],
            LIGHT_READ,
        ],
        dimension: Some(QuantityDimension::Area),
        services: &["property-resolution", "relationship-selection"],
        exactness: MeasuredExactness::Stated,
        subject: MeasuredSubject::Object,
        not_evaluated: &[LIGHT_UNKNOWN, LIGHT_SIZE_UNKNOWN],
        label: &en_de("Light area", "Lichtfläche"),
        help: &en_de(
            "An opening's light-transmitting area by the first step of a fallback that \
             gives one, as `area-ratio`'s `light-area` numerator derives it: the area it \
             states, else the most specific light-area row of its overall size and type, \
             else its overall size less the frame allowance.",
            "Die lichtdurchlässige Fläche einer Öffnung nach dem ersten Schritt einer \
             Rückfallkette, der eine ergibt, wie der Zähler `light-area` von `area-ratio` \
             sie ableitet: die angegebene Fläche, sonst die spezifischste Lichtflächenzeile \
             zu Gesamtgröße und Typ, sonst die Gesamtgröße abzüglich des Rahmenabzugs.",
        ),
    },
    MeasuredDescriptor {
        name: "light_size",
        parameters: &[
            LIGHT[0], LIGHT[1], LIGHT[2], LIGHT[3], LIGHT[4], LIGHT[5], LIGHT[6], LIGHT[7],
            LIGHT_SIDE,
        ],
        dimension: Some(QuantityDimension::Length),
        services: &["property-resolution"],
        exactness: MeasuredExactness::Stated,
        subject: MeasuredSubject::Object,
        not_evaluated: &[LIGHT_SIZE_UNKNOWN],
        label: &en_de("Overall opening size", "Gesamtgröße der Öffnung"),
        help: &en_de(
            "The overall width or height an opening states, which its light area is \
             compared with and derived from.",
            "Die Gesamtbreite oder -höhe, die eine Öffnung angibt, mit der ihre \
             Lichtfläche verglichen und aus der sie abgeleitet wird.",
        ),
    },
    MeasuredDescriptor {
        name: "light_step",
        parameters: &[
            LIGHT[0], LIGHT[1], LIGHT[2], LIGHT[3], LIGHT[4], LIGHT[5], LIGHT[6], LIGHT[7],
            LIGHT_STEP,
        ],
        dimension: None,
        services: &["property-resolution", "relationship-selection"],
        exactness: MeasuredExactness::Stated,
        subject: MeasuredSubject::Object,
        not_evaluated: &[LIGHT_UNKNOWN],
        label: &en_de("Light-area step", "Schritt der Lichtfläche"),
        help: &en_de(
            "1 where the opening's light area comes from the step, 0 where another \
             gives it: summed over openings, how many areas each step gave.",
            "1, wo die Lichtfläche der Öffnung aus dem Schritt stammt, 0, wo ein anderer \
             sie ergibt: über Öffnungen summiert, wie viele Flächen jeder Schritt ergab.",
        ),
    },
    MeasuredDescriptor {
        name: "luminance",
        parameters: &[MeasuredParameter {
            key: "colour",
            kind: MeasuredParameterKind::Choice {
                options: &["darkest", "lightest"],
            },
            required: false,
            default: None,
            help: &en_de(
                "Which of several colours counts: the `darkest` or the `lightest`; without \
                 it the value covers them all, and what differs between them is undecided.",
                "Welche von mehreren Farben zählt: die dunkelste (`darkest`) oder die hellste \
                 (`lightest`); ohne Angabe umfasst der Wert alle, und was sich zwischen ihnen \
                 unterscheidet, bleibt offen.",
            ),
        }],
        dimension: None,
        services: &["property-resolution"],
        exactness: MeasuredExactness::Stated,
        subject: MeasuredSubject::Object,
        not_evaluated: &["a surface style states no colour that can be read"],
        label: &en_de("Luminance", "Leuchtdichte"),
        help: &en_de(
            "How light the surface colours are the model shows the object in, relative to white: \
             from 0 for black to 1 for white, by the sRGB transfer function (IEC 61966-2-1) and \
             the weights of ITU-R BT.709. It is that of the model's colour, not of the built \
             material; none for an object without a colour.",
            "Wie hell die Oberflächenfarben sind, in denen das Modell das Objekt zeigt, bezogen \
             auf Weiß: von 0 für Schwarz bis 1 für Weiß, nach der sRGB-Kennlinie (IEC 61966-2-1) \
             und den Gewichten von ITU-R BT.709. Es ist die der Farbe im Modell, nicht die des \
             gebauten Materials; keine bei einem Objekt ohne Farbe.",
        ),
    },
    MeasuredDescriptor {
        name: "map_conversion",
        parameters: &[
            MeasuredParameter {
                key: "of",
                kind: MeasuredParameterKind::Choice {
                    options: &["own", "reference"],
                },
                required: false,
                default: Some("own"),
                help: &en_de(
                    "The source itself, or the reference source.",
                    "Die Quelle selbst oder die Referenzquelle.",
                ),
            },
            REFERENCE_SOURCE,
        ],
        dimension: None,
        services: COORDINATES,
        exactness: MeasuredExactness::Stated,
        subject: MeasuredSubject::Source,
        not_evaluated: &["a coordinate system cannot be read"],
        label: &en_de("Map conversion stated", "Kartenumrechnung angegeben"),
        help: &en_de(
            "1 where the source states a map conversion, 0 where it is not georeferenced.",
            "1, wo die Quelle eine Kartenumrechnung angibt, 0, wo sie nicht georeferenziert \
             ist.",
        ),
    },
    MeasuredDescriptor {
        name: "map_scale_change",
        parameters: &[REFERENCE_SOURCE],
        dimension: None,
        services: COORDINATES,
        exactness: MeasuredExactness::Stated,
        subject: MeasuredSubject::Source,
        not_evaluated: &["a coordinate system cannot be read", UNGEOREFERENCED],
        label: &en_de("Map scale change", "Änderung des Kartenmaßstabs"),
        help: &en_de(
            "How far the map conversion's scale of the source differs from the \
             reference source's, a plain number.",
            "Wie weit der Maßstab der Kartenumrechnung der Quelle von dem der \
             Referenzquelle abweicht, eine reine Zahl.",
        ),
    },
    MeasuredDescriptor {
        name: "map_target_change",
        parameters: &[REFERENCE_SOURCE],
        dimension: None,
        services: COORDINATES,
        exactness: MeasuredExactness::Stated,
        subject: MeasuredSubject::Source,
        not_evaluated: &["a coordinate system cannot be read", UNGEOREFERENCED],
        label: &en_de("Map target change", "Änderung des Zielsystems"),
        help: &en_de(
            "1 where the map conversion of the source targets another system than \
             the reference source's, 0 where both name the same.",
            "1, wo die Kartenumrechnung der Quelle ein anderes Zielsystem nennt \
             als die der Referenzquelle, 0, wo beide dasselbe nennen.",
        ),
    },
    along(
        "max_along",
        &en_de("Greatest along", "Größter entlang"),
        &en_de(
            "Of an alignment: the greatest value of `of` along it from station `from` to `to`, \
             in its own unit. Where the value changes monotonically over a piece of the law it \
             is read at the piece's ends, exactly; elsewhere it is bounded by how fast it can \
             change. With `rate=true` the greatest rate of change per metre instead. The \
             evidence names the stations where it may be attained.",
            "Einer Achse: der größte Wert von `of` entlang der Achse von Station `from` bis \
             `to`, in seiner eigenen Einheit. Wo sich der Wert über ein Stück des Gesetzes \
             monoton ändert, wird er an dessen Enden exakt gelesen; sonst über seine \
             Änderungsrate abgeschätzt. Mit `rate=true` stattdessen die größte Änderungsrate \
             je Meter. Der Nachweis nennt die Stationen, an denen er erreicht werden kann.",
        ),
    ),
    within(
        MAX_WITHIN,
        &en_de("Greatest within", "Größter im Umkreis"),
        &en_de(
            "The greatest value a counterpart within a radius states: a counterpart whose \
             distance straddles the radius may raise it; null where a counterpart surely \
             within states none, or none is within.",
            "Der größte Wert, den ein Gegenstück im Umkreis angibt: ein Gegenstück, dessen \
             Abstand den Radius überdeckt, kann ihn anheben; null, wo ein sicher darin \
             liegendes Gegenstück keinen angibt oder keines darin liegt.",
        ),
    ),
    MeasuredDescriptor {
        name: "mean_terrain_height",
        parameters: &[TERRAIN, TERRAIN_OUTLINE, TERRAIN_OUTLINE_PATH],
        dimension: Some(QuantityDimension::Length),
        services: TERRAIN_SERVICES,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            TERRAIN_UNSUPPLIED,
            TERRAIN_OUTSIDE,
            TERRAIN_UNPLACED,
            TERRAIN_NO_OUTLINE,
        ],
        label: &en_de("Mean terrain height", "Mittlere Geländehöhe"),
        help: &en_de(
            "The mean terrain elevation along the outline of the object's footprint (or of \
             the outline's objects, united), weighted by length, in the model's coordinates; \
             an interval including the terrain's stated accuracy.",
            "Die mittlere Geländehöhe entlang des Umrisses des Grundrisses des Objekts (oder \
             der vereinigten Objekte des Umrisses), nach Länge gewichtet, in den Koordinaten \
             des Modells; ein Intervall einschließlich der angegebenen Genauigkeit des \
             Geländes.",
        ),
    },
    within(
        MEAN_WITHIN,
        &en_de("Mean within", "Mittelwert im Umkreis"),
        &en_de(
            "The mean of the values the counterparts within a radius state; not evaluated \
             while a counterpart may or may not be within, null where one surely within \
             states none, or none is within.",
            "Der Mittelwert der Werte, die die Gegenstücke im Umkreis angeben; ungeprüft, \
             solange ein Gegenstück darin liegen kann oder nicht, null, wo ein sicher darin \
             liegendes keinen angibt oder keines darin liegt.",
        ),
    ),
    MeasuredDescriptor {
        name: "middle_face_area",
        parameters: &FACE_AXES,
        dimension: Some(QuantityDimension::Area),
        services: &["body-facts"],
        exactness: MeasuredExactness::Stated,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            "the host is no straight extrusion the body set bounds",
            "its outline's edge runs along its middle plane",
        ],
        label: &en_de("Middle-plane face area", "Fläche der Mittelebene"),
        help: &en_de(
            "The area of a host's face on its middle plane, as `empty-host` compares its \
             openings with it: the box's length times its height, the outline's area, or \
             the outline's chord along the face times the height.",
            "Die Fläche der Ansicht eines Wirts auf seiner Mittelebene, wie `empty-host` \
             seine Öffnungen mit ihr vergleicht: Länge mal Höhe des Quaders, die Fläche \
             des Umrisses oder seine Sehne entlang der Ansicht mal der Höhe.",
        ),
    },
    along(
        "min_along",
        &en_de("Least along", "Kleinster entlang"),
        &en_de(
            "Of an alignment: the least value of `of` along it from station `from` to `to`, \
             as `max_along` bounds the greatest. The evidence names the stations where it may \
             be attained.",
            "Einer Achse: der kleinste Wert von `of` entlang der Achse von Station `from` bis \
             `to`, so abgeschätzt wie `max_along` den größten. Der Nachweis nennt die \
             Stationen, an denen er erreicht werden kann.",
        ),
    ),
    within(
        MIN_WITHIN,
        &en_de("Least within", "Kleinster im Umkreis"),
        &en_de(
            "The least value a counterpart within a radius states: a counterpart whose \
             distance straddles the radius may lower it; null where a counterpart surely \
             within states none, or none is within.",
            "Der kleinste Wert, den ein Gegenstück im Umkreis angibt: ein Gegenstück, dessen \
             Abstand den Radius überdeckt, kann ihn senken; null, wo ein sicher darin \
             liegendes Gegenstück keinen angibt oder keines darin liegt.",
        ),
    ),
    MeasuredDescriptor {
        name: "missing_tactile_strips",
        parameters: &[
            kinds(
                "tactiles",
                &en_de(
                    "The source kinds that may be tactile surfaces.",
                    "Die Quellarten, die taktile Flächen sein können.",
                ),
            ),
            need_metres(
                "offset",
                &en_de(
                    "How far before the first riser and beyond the last the strip lies.",
                    "Wie weit vor der ersten und hinter der letzten Steigung der Streifen liegt.",
                ),
            ),
            need_metres(
                "depth",
                &en_de("How deep the strip is.", "Wie tief der Streifen ist."),
            ),
            yes_no(
                "intermediate",
                &en_de(
                    "Whether the landings between a stair's flights need strips too.",
                    "Ob auch die Podeste zwischen den Läufen einer Treppe Streifen brauchen.",
                ),
            ),
            STAIR_PATH,
            STAIR_FLIGHTS,
            WITHIN_STAIR,
        ],
        dimension: None,
        services: DEFECTS,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[NO_FLIGHT, DEFECT_OPEN],
        label: &en_de("Missing tactile strips", "Fehlende taktile Streifen"),
        help: &en_de(
            "How many of the tactile strips required before the first riser and beyond the last of a flight (or a whole stair) no selected object covers.",
            "Wie viele der vor der ersten und hinter der letzten Steigung eines Laufs (oder einer ganzen Treppe) geforderten taktilen Streifen kein ausgewähltes Objekt bedeckt.",
        ),
    },
    super::members::ways::NARROWEST_WIDTH,
    MeasuredDescriptor {
        name: "network_count",
        parameters: &[
            network::TO,
            network::DIRECTION,
            network::MEASURE,
            network::ELEMENTS,
        ],
        dimension: None,
        services: network::SERVICES,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: network::NOT_EVALUATED,
        label: &en_de("Elements along a route", "Elemente entlang eines Weges"),
        help: &en_de(
            "How many elements the route through the distribution network with the most (or fewest) of \
             them passes from the element to an end, counted over the elements strictly between the two: neither the element measured nor the end \
             counts. `null` where no end is reached.",
            "Wie viele Elemente der Weg durch das Leitungsnetz mit den meisten (oder wenigsten) vom \
             Element zu einem Ende durchläuft, gezählt über die Elemente zwischen beiden: weder das gemessene Element noch das Ende zählt. `null`, \
             wo kein Ende erreicht wird.",
        ),
    },
    MeasuredDescriptor {
        name: "network_length",
        parameters: &[
            network::TO,
            network::DIRECTION,
            network::MEASURE,
            network::ELEMENTS,
            network::VALUE,
        ],
        dimension: Some(QuantityDimension::Length),
        services: network::SERVICES,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: network::NOT_EVALUATED,
        label: &en_de("Length along a route", "Länge entlang eines Weges"),
        help: &en_de(
            "The greatest (or least) sum of a length along one route through the distribution network \
             from the element to an end, over the elements strictly between the two: neither the element measured nor the end \
             counts. `null` where no end is reached.",
            "Die größte (oder kleinste) Summe einer Länge entlang eines Weges durch das Leitungsnetz vom \
             Element zu einem Ende, über die Elemente zwischen beiden: weder das gemessene Element noch das Ende zählt. `null`, \
             wo kein Ende erreicht wird.",
        ),
    },
    MeasuredDescriptor {
        name: "network_sum",
        parameters: &[
            network::TO,
            network::DIRECTION,
            network::MEASURE,
            network::ELEMENTS,
            network::VALUE,
        ],
        dimension: None,
        services: network::SERVICES,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: network::NOT_EVALUATED,
        label: &en_de("Sum along a route", "Summe entlang eines Weges"),
        help: &en_de(
            "The greatest (or least) sum of a plain number along one route through the distribution network \
             from the element to an end, over the elements strictly between the two: neither the element measured nor the end \
             counts. `null` where no end is reached.",
            "Die größte (oder kleinste) Summe einer reinen Zahl entlang eines Weges durch das Leitungsnetz vom \
             Element zu einem Ende, über die Elemente zwischen beiden: weder das gemessene Element noch das Ende zählt. `null`, \
             wo kein Ende erreicht wird.",
        ),
    },
    MeasuredDescriptor {
        name: "network_volume",
        parameters: &[
            network::TO,
            network::DIRECTION,
            network::MEASURE,
            network::ELEMENTS,
            network::VALUE,
        ],
        dimension: Some(QuantityDimension::Volume),
        services: network::SERVICES,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: network::NOT_EVALUATED,
        label: &en_de("Volume along a route", "Volumen entlang eines Weges"),
        help: &en_de(
            "The greatest (or least) sum of a volume along one route through the distribution network \
             from the element to an end, over the elements strictly between the two: neither the element measured nor the end \
             counts. `null` where no end is reached.",
            "Die größte (oder kleinste) Summe eines Volumens entlang eines Weges durch das Leitungsnetz vom \
             Element zu einem Ende, über die Elemente zwischen beiden: weder das gemessene Element noch das Ende zählt. `null`, \
             wo kein Ende erreicht wird.",
        ),
    },
    MeasuredDescriptor {
        name: "obstructed_end_spaces",
        parameters: &[
            kinds(
                "obstacles",
                &en_de(
                    "The source kinds that obstruct an end space.",
                    "Die Quellarten, die einen Freiraum am Ende verstellen.",
                ),
            ),
            need_metres(
                "depth",
                &en_de(
                    "How deep the free space before the end is.",
                    "Wie tief der Freiraum vor dem Ende ist.",
                ),
            ),
            need_metres(
                "width",
                &en_de("How wide the free space is.", "Wie breit der Freiraum ist."),
            ),
            need_metres(
                "height",
                &en_de("How high the free space is.", "Wie hoch der Freiraum ist."),
            ),
            WALKING_KIND,
        ],
        dimension: None,
        services: DEFECTS,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[NO_FLIGHT, DEFECT_OPEN],
        label: &en_de("Obstructed end spaces", "Verstellte Freiräume an den Enden"),
        help: &en_de(
            "How many of the free spaces before the first riser and beyond the last of a flight (or before the lowest and beyond the highest run of a ramp) an obstacle reaches into.",
            "In wie viele der Freiräume vor der ersten und hinter der letzten Steigung eines Laufs (oder vor dem untersten und hinter dem obersten Rampenlauf) ein Hindernis reicht.",
        ),
    },
    MeasuredDescriptor {
        name: "obstruction_angle",
        parameters: &[
            selected(
                "obstacles",
                true,
                &en_de(
                    "The objects that may obstruct the sky: their source kinds, `,`-separated, \
                     or `@` a selector parameter of the rule, whose undecided objects may \
                     obstruct; never the object itself.",
                    "Die Objekte, die den Himmel verstellen können: ihre Quellarten, durch `,` \
                     getrennt, oder mit `@` ein Selektorparameter der Regel, dessen \
                     unentschiedene Objekte verstellen können; nie das Objekt selbst.",
                ),
            ),
            MeasuredParameter {
                key: "sector",
                kind: MeasuredParameterKind::Angle { below: 180.0 },
                required: false,
                default: Some("0"),
                help: &en_de(
                    "The width of the horizontal sector looked over, centred on the outward \
                     direction, in degrees; 0 for the vertical plane straight out.",
                    "Die Breite des betrachteten waagerechten Sektors um die Richtung nach \
                     außen, in Grad; 0 für die senkrechte Ebene geradeaus.",
                ),
            },
        ],
        dimension: Some(QuantityDimension::PlaneAngle),
        services: &["facade-area", "line-of-sight"],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            NO_GEOMETRY,
            NO_OUTWARD_FACE,
            OUTWARD_SIDE_UNDECIDED,
            SEVERAL_DIRECTIONS,
            "the face looking outside is level, so it looks along no plan direction",
            "the object is a tessellation, so the direction it faces is approximate",
            "an obstacle in front was not measured or is a tessellation",
        ],
        label: &en_de("Obstruction angle", "Verbauungswinkel"),
        help: &en_de(
            "How high obstacles rise in front of the object, an angle above the horizon in \
             `[0, π/2]`: the greatest elevation of any point of them seen from the centroid \
             of its faces looking outside, strictly in front along their outward direction \
             and within the sector; 0 where nothing rises above the horizon.",
            "Wie hoch Hindernisse vor dem Objekt aufragen, ein Winkel über dem Horizont in \
             `[0, π/2]`: die größte Erhebung eines ihrer Punkte vom Schwerpunkt seiner nach \
             außen blickenden Flächen aus, echt davor in deren Richtung nach außen und \
             innerhalb des Sektors; 0, wo nichts über den Horizont ragt.",
        ),
    },
    MeasuredDescriptor {
        name: "obstruction_count",
        parameters: &[
            objects(
                "obstacles",
                true,
                &en_de(
                    "The source kinds that may obstruct, `,`-separated.",
                    "Die Quellarten, die versperren können, durch `,` getrennt.",
                ),
            ),
            MeasuredParameter {
                key: "reach",
                kind: MeasuredParameterKind::Length { minimum: 0.0 },
                required: true,
                default: None,
                help: &en_de(
                    "How far from the footprint in plan an obstacle counts, in metres.",
                    "Wie weit vom Grundriss entfernt ein Hindernis zählt, in Metern.",
                ),
            },
            MeasuredParameter {
                key: "at",
                kind: MeasuredParameterKind::Choice {
                    options: &["ends", "sides", "within"],
                },
                required: true,
                default: None,
                help: &en_de(
                    "How many of the two `ends` (across the long axis) or the two \
                     `sides` (along it) are obstructed, or how many obstacles stand \
                     `within` the rectangle, past none of its edges.",
                    "Wie viele der zwei Enden (`ends`, quer zur Längsachse) oder der \
                     zwei Seiten (`sides`, entlang) versperrt sind, oder wie viele \
                     Hindernisse innerhalb (`within`) des Rechtecks stehen.",
                ),
            },
            MeasuredParameter {
                key: "side_zone",
                kind: MeasuredParameterKind::Length { minimum: 0.0 },
                required: false,
                default: None,
                help: &en_de(
                    "The length of the central stretch of a side an obstacle must \
                     overlap, in metres; without it, the whole side.",
                    "Die Länge des mittleren Abschnitts einer Seite, den ein Hindernis \
                     überdecken muss, in Metern; ohne sie die ganze Seite.",
                ),
            },
        ],
        dimension: None,
        services: &[
            "plan-span",
            "proximity",
            "vertical-extent",
            "type-hierarchy",
        ],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            NO_GEOMETRY,
            NO_LONG_AXIS,
            "an obstacle near it cannot be placed",
        ],
        label: &en_de("Obstruction count", "Anzahl Versperrungen"),
        help: &en_de(
            "How many ends or sides of the footprint's least-area rectangle obstacles \
             within reach obstruct, or how many stand within it, as `parking-bay` counts \
             them: a plain number, an interval when an obstacle only may obstruct.",
            "Wie viele Enden oder Seiten des flächenkleinsten Rechtecks Hindernisse in \
             Reichweite versperren oder wie viele darin stehen, wie `parking-bay` sie \
             zählt: eine Zahl, ein Intervall, wenn ein Hindernis nur versperren kann.",
        ),
    },
    MeasuredDescriptor {
        name: "offset",
        parameters: &[
            ALIGNMENT,
            ALIGNMENT_PATH,
            MeasuredParameter {
                key: "side",
                kind: MeasuredParameterKind::Choice {
                    options: &["left", "right"],
                },
                required: false,
                default: Some("left"),
                help: &en_de(
                    "The side counted positive, looking in the direction of travel.",
                    "Die positiv gezählte Seite, in Stationierungsrichtung gesehen.",
                ),
            },
        ],
        dimension: Some(QuantityDimension::Length),
        services: ALIGNMENT_SERVICES,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[ALIGNMENT_UNREAD, OFF_RANGE, AMBIGUOUS_FOOT],
        label: &en_de("Offset", "Achsabstand"),
        help: &en_de(
            "The signed plan distance of the reference point from the alignment, \
             perpendicular to it at its foot.",
            "Der vorzeichenbehaftete Abstand des Bezugspunkts von der Achse im Lageplan, \
             senkrecht zu ihr an seinem Lotfußpunkt.",
        ),
    },
    MeasuredDescriptor {
        name: "on_envelope",
        parameters: &ENVELOPE_DERIVED,
        dimension: None,
        services: ENVELOPE,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[NO_ENVELOPE],
        label: &en_de("On the envelope", "Auf der Hülle"),
        help: &en_de(
            "1 where the derivation places the object on the building envelope, whatever the \
             model declares, 0 elsewhere (an object whose body could not be measured is not \
             on it).",
            "1, wo die Ableitung das Objekt auf die Gebäudehülle legt, was immer das Modell \
             angibt, sonst 0 (ein Objekt, dessen Körper nicht gemessen werden konnte, liegt \
             nicht darauf).",
        ),
    },
    MeasuredDescriptor {
        name: "opening_area",
        parameters: HOST_OPENINGS,
        dimension: Some(QuantityDimension::Area),
        services: &["relationship-selection", "body-facts"],
        exactness: MeasuredExactness::Stated,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            "an opening cannot be placed on the host's middle plane",
            "openings may overlap",
        ],
        label: &en_de("Opening area", "Öffnungsfläche"),
        help: &en_de(
            "The summed section areas of a host's openings on its middle plane, as \
             `opening-area` measures them against `gross_area − net_area`.",
            "Die summierten Schnittflächen der Öffnungen eines Wirts auf seiner \
             Mittelebene, wie `opening-area` sie mit `gross_area − net_area` vergleicht.",
        ),
    },
    MeasuredDescriptor {
        name: "opening_count",
        parameters: HOST_OPENINGS,
        dimension: None,
        services: &["relationship-selection", "body-facts"],
        exactness: MeasuredExactness::Stated,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            "an opening cannot be placed on the host's middle plane",
            "openings may overlap",
        ],
        label: &en_de("Voiding openings", "Durchbrechende Öffnungen"),
        help: &en_de(
            "How many of a host's openings take area from its middle plane, as \
             `opening_area` sums them: recesses short of it and openings below the \
             minimum are not counted.",
            "Wie viele Öffnungen eines Wirts seiner Mittelebene Fläche nehmen, wie \
             `opening_area` sie summiert: Nischen davor und Öffnungen unter dem Minimum \
             zählen nicht.",
        ),
    },
    MeasuredDescriptor {
        name: "opening_section_area",
        parameters: &[
            MeasuredParameter {
                key: "host_path",
                kind: MeasuredParameterKind::Path,
                required: true,
                default: None,
                help: &en_de(
                    "The relationship steps from the opening to its one host.",
                    "Die Beziehungsschritte von der Öffnung zu ihrem einen Wirt.",
                ),
            },
            MeasuredParameter {
                key: "length_axis",
                kind: MeasuredParameterKind::Choice {
                    options: &["extrusion", "profile-x", "profile-y"],
                },
                required: false,
                default: Some("extrusion"),
                help: &en_de(
                    "The host's axis along its length.",
                    "Die Achse des Wirts entlang seiner Länge.",
                ),
            },
            MeasuredParameter {
                key: "height_axis",
                kind: MeasuredParameterKind::Choice {
                    options: &["extrusion", "profile-x", "profile-y"],
                },
                required: false,
                default: Some("profile-y"),
                help: &en_de(
                    "The host's axis along its height.",
                    "Die Achse des Wirts entlang seiner Höhe.",
                ),
            },
        ],
        dimension: Some(QuantityDimension::Area),
        services: &["relationship-selection", "body-facts"],
        exactness: MeasuredExactness::Stated,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            "the opening cannot be placed on its host's middle plane",
            "the opening voids several hosts",
        ],
        label: &en_de("Opening section area", "Öffnungsschnittfläche"),
        help: &en_de(
            "The area one opening takes from its host's middle plane: zero for a recess \
             stopping short of it; none when it voids no host.",
            "Die Fläche, die eine Öffnung der Mittelebene ihres Wirts nimmt: null für eine \
             Nische, die davor endet; keine, wenn sie keinen Wirt durchbricht.",
        ),
    },
    plain!(
        PERIMETER,
        Some(QuantityDimension::Length),
        &["plan-area"],
        MeasuredExactness::Measured,
        &[NO_GEOMETRY],
        en_de("Perimeter", "Umfang"),
        en_de(
            "The length of the footprint's boundary in plan, holes included.",
            "Die Länge des Grundrissrands, Löcher eingeschlossen."
        )
    ),
    MeasuredDescriptor {
        name: "plan_area",
        parameters: &[MeasuredParameter {
            key: "measure",
            kind: MeasuredParameterKind::Choice {
                options: &["footprint", "facade"],
            },
            required: false,
            default: Some("footprint"),
            help: &en_de(
                "The plan `footprint`, or the outward-facing `facade` surface.",
                "Der Grundriss (`footprint`) oder die nach außen weisende Fassadenfläche \
                 (`facade`).",
            ),
        }],
        dimension: Some(QuantityDimension::Area),
        services: &["plan-area", "facade-area"],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            NO_GEOMETRY,
            "the footprint is empty, so the object has no body",
        ],
        label: &en_de("Plan area", "Planfläche"),
        help: &en_de(
            "The object's own area as `plan-area` measures it: its footprint, which an \
             object with a body never has empty, or its facade area.",
            "Die eigene Fläche des Objekts, wie `plan-area` sie misst: sein Grundriss, \
             der bei einem Objekt mit Körper nie leer ist, oder seine Fassadenfläche.",
        ),
    },
    MeasuredDescriptor {
        name: "plan_coverage",
        parameters: &[
            selected(
                "candidates",
                true,
                &en_de(
                    "The candidates that may cover the footprint.",
                    "Die Kandidaten, die den Grundriss überdecken können.",
                ),
            ),
            MeasuredParameter {
                key: "minimum",
                kind: MeasuredParameterKind::Number { minimum: 0.0 },
                required: true,
                default: None,
                help: &en_de(
                    "The share searched for: a candidate surely covering it ends the search.",
                    "Der gesuchte Anteil: ein Kandidat, der ihn sicher überdeckt, beendet die Suche.",
                ),
            },
            TRAVERSAL[0],
            TRAVERSAL[1],
            TRAVERSAL[2],
            TRAVERSAL[3],
            TRAVERSAL[4],
        ],
        dimension: None,
        services: &["plan-area", "relationship-selection"],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[NO_GEOMETRY, "the subject has no plan footprint"],
        label: &en_de("Plan coverage", "Grundrissüberdeckung"),
        help: &en_de(
            "The share of the object's footprint within the candidate covering most of it, as `plan-coverage` searches the candidates the traversal reaches: a candidate surely covering the minimum ends the search, and a share or candidate that may reach it leaves the value reaching it at least.",
            "Der Anteil des Grundrisses des Objekts innerhalb des Kandidaten, der ihn am meisten überdeckt, wie `plan-coverage` die erreichten Kandidaten durchsucht: ein Kandidat, der das Minimum sicher überdeckt, beendet die Suche, und ein Anteil oder Kandidat, der es erreichen kann, lässt den Wert es mindestens erreichen.",
        ),
    },
    plain!(
        "plan_diameter",
        Some(QuantityDimension::Length),
        &["plan-span"],
        MeasuredExactness::Measured,
        &["the footprint has no point"],
        en_de("Longest plan diagonal", "Längste Diagonale im Grundriss"),
        en_de(
            "The longest distance between two points of the footprint.",
            "Der größte Abstand zweier Punkte des Grundrisses."
        )
    ),
    MeasuredDescriptor {
        name: "plan_overlap",
        parameters: &[
            objects(
                "with",
                true,
                &en_de(
                    "The source kinds overlapped, `,`-separated.",
                    "Die überlappten Quellarten, durch `,` getrennt.",
                ),
            ),
            MeasuredParameter {
                key: "measure",
                kind: MeasuredParameterKind::Choice {
                    options: &["largest", "total"],
                },
                required: false,
                default: Some("largest"),
                help: &en_de(
                    "The `largest` overlap with one of them, or their `total`.",
                    "Die größte Überlappung mit einem (`largest`) oder ihre Summe (`total`).",
                ),
            },
        ],
        dimension: Some(QuantityDimension::Area),
        services: &["plan-area", "type-hierarchy"],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[NO_GEOMETRY],
        label: &en_de("Plan overlap", "Grundrissüberlappung"),
        help: &en_de(
            "The footprint's overlap in plan with objects of the kinds named; with the footprint `area`, `plan-coverage`'s ratio.",
            "Die Überlappung des Grundrisses mit Objekten der genannten Arten; mit der Grundfläche `area` das Verhältnis von `plan-coverage`.",
        ),
    },
    MeasuredDescriptor {
        name: "possible_hosts",
        parameters: &[
            MeasuredParameter {
                key: "host_selector",
                kind: MeasuredParameterKind::Objects,
                required: true,
                default: None,
                help: &en_de(
                    "The walls: source kinds, `,`-separated, or `@` a selector parameter of \
                     the rule, whose undecided objects may be walls.",
                    "Die Wände: Quellarten, durch `,` getrennt, oder mit `@` ein \
                     Selektorparameter der Regel, dessen unentschiedene Objekte Wände sein \
                     können.",
                ),
            },
            MeasuredParameter {
                key: "external_property",
                kind: MeasuredParameterKind::Property,
                required: true,
                default: None,
                help: &en_de(
                    "The boolean property a wall declares itself external with.",
                    "Die boolesche Eigenschaft, mit der eine Wand sich als außenliegend angibt.",
                ),
            },
        ],
        dimension: None,
        services: &["property-resolution"],
        exactness: MeasuredExactness::Stated,
        subject: MeasuredSubject::Source,
        not_evaluated: &[UNLISTED],
        label: &en_de("Possible walls", "Mögliche Wände"),
        help: &en_de(
            "How many more of the source's objects may be walls: their selection is undecided.",
            "Wie viele weitere Objekte der Quelle Wände sein können: ihre Auswahl ist unentschieden.",
        ),
    },
    MeasuredDescriptor {
        name: "prevailing_elevation",
        parameters: &[
            MeasuredParameter {
                key: "side",
                kind: MeasuredParameterKind::Choice {
                    options: &["bottom", "top"],
                },
                required: true,
                default: None,
                help: &en_de(
                    "The spaces' `bottom` or `top` elevation.",
                    "Die Unterkante (`bottom`) oder Oberkante (`top`) der Räume.",
                ),
            },
            MeasuredParameter {
                key: "spaces",
                kind: MeasuredParameterKind::Path,
                required: true,
                default: None,
                help: &en_de(
                    "The relationship steps from a level to its spaces; the space's level is \
                     the one they reach back from it.",
                    "Die Beziehungsschritte von einem Geschoss zu seinen Räumen; das Geschoss \
                     des Raums ist das, das sie von ihm zurück erreichen.",
                ),
            },
            objects(
                "kinds",
                false,
                &en_de(
                    "The source kinds of the spaces compared, `,`-separated; without it, \
                     every object reached.",
                    "Die Quellarten der verglichenen Räume, durch `,` getrennt; ohne sie jedes \
                     erreichte Objekt.",
                ),
            ),
            metres(
                "tolerance",
                "0",
                &en_de(
                    "Within how many metres elevations count as one when the prevailing one \
                     is chosen.",
                    "Innerhalb wie vieler Meter Höhen bei der Wahl der vorherrschenden als \
                     eine zählen.",
                ),
            ),
        ],
        dimension: Some(QuantityDimension::Length),
        services: &["vertical-extent", "relationship-selection"],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            NO_GEOMETRY,
            "no space of the level has an exact elevation, or the space reaches several \
             levels",
        ],
        label: &en_de("Prevailing elevation", "Vorherrschende Höhe"),
        help: &en_de(
            "The bottom or top elevation most spaces of the space's level share, the lowest \
             of equally common ones, from exact elevations only, as `level-spacing`'s \
             `space_elevation` compares them; none for a level with fewer than two spaces.",
            "Die Unter- oder Oberkante, die die meisten Räume des Geschosses des Raums \
             teilen, die niedrigste unter gleich häufigen, nur aus exakten Höhen, wie \
             `level-spacing` mit `space_elevation` sie vergleicht; keine für ein Geschoss mit \
             weniger als zwei Räumen.",
        ),
    },
    MeasuredDescriptor {
        name: "prevailing_rise",
        parameters: &[
            LEVEL_KINDS,
            LEVEL_ORDER,
            LEVEL_ANCHOR,
            LEVEL_PATH,
            LEVEL_ENDS[0],
            LEVEL_ENDS[1],
            LEVEL_ENDS[2],
            LEVEL_ENDS[3],
            metres(
                "tolerance",
                "0.001",
                &en_de(
                    "Within how many metres rises count as one when the prevailing one is \
                     chosen.",
                    "Innerhalb wie vieler Meter Steighöhen bei der Wahl der vorherrschenden \
                     als eine zählen.",
                ),
            ),
        ],
        dimension: Some(QuantityDimension::Length),
        services: LEVEL_SERVICES,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[LEVEL_UNORDERED],
        label: &en_de("Prevailing rise", "Vorherrschende Geschosshöhe"),
        help: &en_de(
            "The level rise most of the anchor's checked levels share, the lowest of equally \
             common ones, from exact rises only, as `level-spacing`'s `consistent` compares \
             them; none with fewer than two rises or no exact one.",
            "Die Geschosshöhe, die die meisten geprüften Geschosse des Ankers teilen, die \
             niedrigste unter gleich häufigen, nur aus exakten Höhen, wie `level-spacing` mit \
             `consistent` sie vergleicht; keine bei weniger als zwei Höhen oder keiner \
             exakten.",
        ),
    },
    MeasuredDescriptor {
        name: "profile_dimension",
        parameters: &[MeasuredParameter {
            key: "name",
            kind: MeasuredParameterKind::Choice {
                options: &[
                    "width",
                    "depth",
                    "web_thickness",
                    "flange_thickness",
                    "thickness",
                    "wall_thickness",
                    "radius",
                    "girth",
                    "fillet_radius",
                    "semi_axis_1",
                    "semi_axis_2",
                    "top_width",
                    "top_offset",
                    "top_flange_thickness",
                    "top_fillet_radius",
                    "edge_radius",
                    "top_edge_radius",
                    "web_edge_radius",
                    "outer_fillet_radius",
                ],
            },
            required: true,
            default: None,
            help: &en_de(
                "The dimension, named alike for every profile family as `allowed-profile` \
                 names it.",
                "Die Abmessung, für jede Profilfamilie gleich benannt wie in \
                 `allowed-profile`.",
            ),
        }],
        dimension: Some(QuantityDimension::Length),
        services: &["property-resolution"],
        exactness: MeasuredExactness::Stated,
        subject: MeasuredSubject::Object,
        not_evaluated: &[PROFILE_UNREAD],
        label: &en_de("Profile dimension", "Profilabmessung"),
        help: &en_de(
            "A dimension of the member's swept profile, its parent's for a mirrored one; \
             none when its family has no such dimension or the source leaves it unset.",
            "Eine Abmessung des Profils des Bauteils, bei einem gespiegelten die seines \
             Ursprungs; keine, wenn die Familie sie nicht hat oder die Quelle sie nicht \
             angibt.",
        ),
    },
    MeasuredDescriptor {
        name: "profile_slope",
        parameters: &[MeasuredParameter {
            key: "name",
            kind: MeasuredParameterKind::Choice {
                options: &["flange_slope", "top_flange_slope", "leg_slope", "web_slope"],
            },
            required: true,
            default: None,
            help: &en_de(
                "The slope, as `allowed-profile` names it.",
                "Die Neigung, wie `allowed-profile` sie benennt.",
            ),
        }],
        dimension: Some(QuantityDimension::PlaneAngle),
        services: &["property-resolution"],
        exactness: MeasuredExactness::Stated,
        subject: MeasuredSubject::Object,
        not_evaluated: &[PROFILE_UNREAD],
        label: &en_de("Profile slope", "Profilneigung"),
        help: &en_de(
            "A slope of the member's swept profile, an angle.",
            "Eine Neigung des Profils des Bauteils, ein Winkel.",
        ),
    },
    MeasuredDescriptor {
        name: "rails_over_surfaces",
        parameters: &[
            DEFECT_RAILS,
            DEFECT_REACH_ACROSS,
            DEFECT_REACH_ABOVE,
            kinds(
                "surfaces",
                &en_de(
                    "The source kinds of accessible surfaces.",
                    "Die Quellarten der barrierefreien Flächen.",
                ),
            ),
            MeasuredParameter {
                key: "of",
                kind: MeasuredParameterKind::Choice { options: &["ramp"] },
                required: false,
                default: Some("ramp"),
                help: &en_de("A ramp.", "Eine Rampe."),
            },
        ],
        dimension: None,
        services: DEFECTS,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[NO_FLIGHT, DEFECT_OPEN],
        label: &en_de(
            "Rails over accessible surfaces",
            "Handläufe über barrierefreien Flächen",
        ),
        help: &en_de(
            "How many times a rail of a ramp, or a rail joined to one, reaches over an accessible surface in plan.",
            "Wie oft ein Handlauf einer Rampe oder ein damit verbundener über eine barrierefreie Fläche im Grundriss reicht.",
        ),
    },
    MeasuredDescriptor {
        name: "rate_along",
        parameters: PROFILE_RATE,
        dimension: None,
        services: PROFILE_SERVICES,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: PROFILE_NOT_EVALUATED,
        label: &en_de("Rate of change along", "Änderungsrate entlang"),
        help: &en_de(
            "Of an alignment: how fast `of` changes along it per metre of plan length, the \
             derivative at `station` (both one-sided derivatives where two laws meet there), \
             or with `over` its change from `station` to the station `over` further on over \
             the plan length between them.",
            "Einer Achse: wie schnell sich `of` je Meter Lagelänge entlang der Achse ändert, \
             die Ableitung an `station` (beide einseitigen Ableitungen, wo dort zwei Gesetze \
             aneinanderstoßen), oder mit `over` die Änderung von `station` bis zur Station \
             `over` weiter über der Lagelänge dazwischen.",
        ),
    },
    MeasuredDescriptor {
        name: "ratio_area",
        parameters: &[
            stated(
                "property",
                &en_de(
                    "The area the object states, read instead of measuring one.",
                    "Die Fläche, die das Objekt angibt, statt eine zu messen.",
                ),
            ),
            MeasuredParameter {
                key: "measure",
                kind: MeasuredParameterKind::Choice {
                    options: &["footprint", "facade"],
                },
                required: false,
                default: None,
                help: &en_de(
                    "The plan `footprint`, or the outward-facing `facade` surface.",
                    "Der Grundriss (`footprint`) oder die nach außen weisende \
                     Fassadenfläche (`facade`).",
                ),
            },
            MeasuredParameter {
                key: "otherwise",
                kind: MeasuredParameterKind::Choice {
                    options: &["footprint", "facade"],
                },
                required: false,
                default: None,
                help: &en_de(
                    "The measure where `measure` is not given; the footprint where neither \
                     is.",
                    "Das Maß, wo `measure` nicht angegeben ist; der Grundriss, wo keines \
                     angegeben ist.",
                ),
            },
        ],
        dimension: Some(QuantityDimension::Area),
        services: &["plan-area", "facade-area", "property-resolution"],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[NO_GEOMETRY, "the property states no area"],
        label: &en_de("Area in a ratio", "Fläche in einem Verhältnis"),
        help: &en_de(
            "The object's area as `area-ratio` sums it: the area a property states, or \
             its footprint (an empty one counting zero) or facade area.",
            "Die Fläche des Objekts, wie `area-ratio` sie summiert: die angegebene Fläche \
             oder sein Grundriss (ein leerer zählt null) oder seine Fassadenfläche.",
        ),
    },
    MeasuredDescriptor {
        name: "rectangle_side",
        parameters: &[MeasuredParameter {
            key: "side",
            kind: MeasuredParameterKind::Choice {
                options: &["width", "length"],
            },
            required: true,
            default: None,
            help: &en_de(
                "The shorter side (`width`) or the longer (`length`).",
                "Die kürzere Seite (`width`) oder die längere (`length`).",
            ),
        }],
        dimension: Some(QuantityDimension::Length),
        services: &["plan-span"],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            NO_GEOMETRY,
            "the footprint has several least-area rectangles, or a tessellated one",
        ],
        label: &en_de("Rectangle side", "Rechteckseite"),
        help: &en_de(
            "A side of the footprint's least-area rectangle: its size along its own \
             axes, as `parking-bay` judges a bay's width and length.",
            "Eine Seite des flächenkleinsten Rechtecks um den Grundriss: seine Größe \
             entlang der eigenen Achsen, wie `parking-bay` Breite und Länge prüft.",
        ),
    },
    MeasuredDescriptor {
        name: "run_count",
        parameters: &[],
        dimension: None,
        services: FLIGHT,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[NO_FLIGHT],
        label: &en_de("Ramp runs", "Rampenläufe"),
        help: &en_de(
            "How many sloped runs the walking-surface service measures of a ramp, as \
             `ramp-geometry` measures them before it judges any.",
            "Wie viele geneigte Läufe der Laufflächendienst an einer Rampe misst, wie \
             `ramp-geometry` sie misst, bevor es einen beurteilt.",
        ),
    },
    MeasuredDescriptor {
        name: "scan_coverage",
        parameters: &[SCAN_DIRECTION, SCAN_SIDE, SCAN_REACH, SCAN_SPACING],
        dimension: None,
        services: SCAN_SERVICES,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[SCAN_UNSUPPLIED, SCAN_NO_SIDE, NO_GEOMETRY],
        label: &en_de("Scanned share of a side", "Gescannter Anteil einer Seite"),
        help: &en_de(
            "The share of the object's side, from 0 to 1, that has a point of the scan within \
             `spacing` along the side and `reach` in front of or behind it; of several sides \
             the least. It says where the scan can be read, never that something is missing.",
            "Der Anteil der Seite des Objekts, von 0 bis 1, an dem ein Punkt des Scans \
             höchstens `spacing` entlang der Seite und `reach` vor oder hinter ihr liegt; von \
             mehreren Seiten der kleinste. Er sagt, wo der Scan etwas aussagt, nie, dass etwas \
             fehlt.",
        ),
    },
    MeasuredDescriptor {
        name: "scan_deviation",
        parameters: &[
            SCAN_DIRECTION,
            SCAN_SIDE,
            SCAN_REACH,
            SCAN_SPACING,
            SCAN_COVERAGE,
        ],
        dimension: Some(QuantityDimension::Length),
        services: SCAN_SERVICES,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            SCAN_UNSUPPLIED,
            "less of a side than `coverage` asks has points of the scan near it",
            SCAN_NO_SIDE,
            NO_GEOMETRY,
        ],
        label: &en_de("Deviation from the scan", "Abweichung vom Scan"),
        help: &en_de(
            "How far the object's side lies from the scanned surface, at the place of it that \
             lies farthest off: an interval including the scan's stated accuracy and the gaps \
             between its points. The upper bound is proven by the points; the lower one takes \
             a surface near a scanned place to be scanned as densely as that place.",
            "Wie weit die Seite des Objekts von der gescannten Fläche entfernt ist, an ihrer am \
             weitesten entfernten Stelle: ein Intervall einschließlich der angegebenen \
             Genauigkeit des Scans und der Lücken zwischen seinen Punkten. Die obere Grenze \
             belegen die Punkte; die untere setzt voraus, dass eine Fläche nahe einer \
             gescannten Stelle so dicht gescannt ist wie diese.",
        ),
    },
    MeasuredDescriptor {
        name: "scan_distance",
        parameters: &[
            MeasuredParameter {
                key: "reach",
                kind: MeasuredParameterKind::Length { minimum: 1.0e-6 },
                required: true,
                default: None,
                help: &en_de(
                    "How far from the body, in metres, points of the scan are looked for.",
                    "Wie weit um den Körper, in Metern, nach Punkten des Scans gesucht wird.",
                ),
            },
            MeasuredParameter {
                key: "surroundings_spacing",
                kind: MeasuredParameterKind::Length { minimum: 1.0e-4 },
                required: false,
                default: None,
                help: &en_de(
                    "The claim that everything within `reach` of the body was scanned with no \
                     gap between points wider than this, in metres. Points cannot prove it; \
                     without it the distance has no lower bound but 0, so a least distance is \
                     never found kept.",
                    "Die Zusicherung, dass alles im Umkreis `reach` des Körpers gescannt wurde, \
                     ohne Lücken zwischen Punkten über diesem Maß, in Metern. Punkte können \
                     das nicht belegen; ohne sie ist die untere Grenze des Abstands 0, ein \
                     Mindestabstand wird also nie als eingehalten befunden.",
                ),
            },
        ],
        dimension: Some(QuantityDimension::Length),
        services: &["point-cloud", "proximity"],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            SCAN_UNSUPPLIED,
            "the scan has no point within `reach` of the body, or too few for the spacing \
             claimed",
            NO_GEOMETRY,
        ],
        label: &en_de("Distance to the scan", "Abstand zum Scan"),
        help: &en_de(
            "The least distance between the object's body and anything scanned, 0 where \
             something scanned lies in it: an interval including the scan's stated accuracy.",
            "Der kleinste Abstand zwischen dem Körper des Objekts und irgendetwas Gescanntem, 0, \
             wo etwas Gescanntes in ihm liegt: ein Intervall einschließlich der angegebenen \
             Genauigkeit des Scans.",
        ),
    },
    super::members::scans::SCAN_FLATNESS,
    super::members::scans::SCAN_LEAN,
    plain!(
        "section_area",
        Some(QuantityDimension::Area),
        &["property-resolution"],
        MeasuredExactness::Stated,
        &[PROFILE_UNREAD, "the family defines no section area here"],
        en_de("Section area", "Querschnittsfläche"),
        en_de(
            "The area of the member's profile: rectangles, hollow rectangles without \
             fillets, circles, hollow circles, ellipses and I-sections without slopes.",
            "Die Fläche des Profils: Rechtecke, Hohlrechtecke ohne Ausrundung, Kreise, \
             Hohlkreise, Ellipsen und I-Profile ohne Neigung."
        )
    ),
    MeasuredDescriptor {
        name: "section_modulus",
        parameters: &[MeasuredParameter {
            key: "axis",
            kind: MeasuredParameterKind::Choice {
                options: &["strong", "weak"],
            },
            required: false,
            default: Some("strong"),
            help: &en_de(
                "About the `strong` or `weak` axis.",
                "Um die starke (`strong`) oder schwache (`weak`) Achse.",
            ),
        }],
        dimension: Some(QuantityDimension::Volume),
        services: &["property-resolution"],
        exactness: MeasuredExactness::Stated,
        subject: MeasuredSubject::Object,
        not_evaluated: &[PROFILE_UNREAD, "the family defines no section modulus here"],
        label: &en_de("Section modulus", "Widerstandsmoment"),
        help: &en_de(
            "The elastic section modulus of rectangular and circular profiles, solid or \
             hollow.",
            "Das elastische Widerstandsmoment rechteckiger und kreisförmiger Profile, voll \
             oder hohl.",
        ),
    },
    MeasuredDescriptor {
        name: "setback_area",
        parameters: SETBACK,
        dimension: Some(QuantityDimension::Area),
        services: SETBACK_SERVICES,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            NO_GEOMETRY,
            TERRAIN_UNSUPPLIED,
            TERRAIN_OUTSIDE,
            TERRAIN_UNPLACED,
            SETBACK_HEIGHT_UNREAD,
            OUTWARD_SIDE_UNDECIDED,
            SEVERAL_DIRECTIONS,
            SETBACK_TESSELLATED,
        ],
        label: &en_de("Setback area", "Abstandsfläche"),
        help: &en_de(
            "The area of the setback in front of an external wall: its footprint swept \
             straight out along each plan direction its steep faces look outside, by \
             `setback_depth`, less the footprint. Faces only partly outside add only to the \
             most; a wall no steep face of which looks outside has none, exactly.",
            "Die Fläche der Abstandsfläche vor einer Außenwand: ihre Grundfläche, entlang \
             jeder Grundrissrichtung, in die ihre steilen Flächen nach außen blicken, um \
             `setback_depth` gerade hinaus geschoben, ohne die Grundfläche. Nur teilweise \
             außen liegende Flächen erhöhen nur den Höchstwert; eine Wand, von der keine \
             steile Fläche nach außen blickt, hat genau keine.",
        ),
    },
    MeasuredDescriptor {
        name: "setback_depth",
        parameters: SETBACK,
        dimension: Some(QuantityDimension::Length),
        services: SETBACK_SERVICES,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            TERRAIN_UNSUPPLIED,
            TERRAIN_OUTSIDE,
            TERRAIN_UNPLACED,
            SETBACK_HEIGHT_UNREAD,
        ],
        label: &en_de("Setback depth", "Tiefe der Abstandsfläche"),
        help: &en_de(
            "How deep the setback in front of a wall reaches: `factor` × H, at least \
             `minimum`, where H is the wall's top above the mean terrain along its outline \
             (`above_terrain`, its accuracy included) plus `roof_share` of the rise of the \
             `roof` objects over it above the wall's top. An interval: the terrain's \
             accuracy widens H and so the depth.",
            "Wie tief die Abstandsfläche vor einer Wand reicht: `factor` × H, mindestens \
             `minimum`, wobei H die Oberkante der Wand über der mittleren Geländehöhe \
             entlang ihres Umrisses ist (`above_terrain`, samt Genauigkeit) zuzüglich \
             `roof_share` der Höhe der Objekte aus `roof` über ihr oberhalb der \
             Wandoberkante. Ein Intervall: die Genauigkeit des Geländes erweitert H und so \
             die Tiefe.",
        ),
    },
    MeasuredDescriptor {
        name: "setback_outside_area",
        parameters: &[
            TERRAIN,
            SETBACK_FACTOR,
            SETBACK_MINIMUM,
            SETBACK_ROOF,
            SETBACK_ROOF_SHARE,
            ZONE_OF_OBJECT[0],
            ZONE_OF_OBJECT[1],
        ],
        dimension: Some(QuantityDimension::Area),
        services: SETBACK_SERVICES,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            NO_GEOMETRY,
            TERRAIN_UNSUPPLIED,
            TERRAIN_OUTSIDE,
            TERRAIN_UNPLACED,
            SETBACK_HEIGHT_UNREAD,
            OUTWARD_SIDE_UNDECIDED,
            SEVERAL_DIRECTIONS,
            SETBACK_TESSELLATED,
            ZONE_UNSUPPLIED,
            ZONE_UNPLACED,
            ZONE_STANDS_UNDECIDED,
            ZONE_LINE,
        ],
        label: &en_de(
            "Setback outside a zone",
            "Abstandsfläche außerhalb einer Zone",
        ),
        help: &en_de(
            "The area of the wall's setback (`setback_area`) outside a context zone, such as \
             its parcel with half the public area beside it, under every boundary the zone's \
             stated accuracy allows: the setback lies inside where it is zero, and one \
             straddling the boundary within the accuracy is never surely inside.",
            "Die Fläche der Abstandsfläche der Wand (`setback_area`) außerhalb einer \
             Kontextzone, etwa ihres Flurstücks mit der Hälfte der angrenzenden öffentlichen \
             Fläche, bei jedem Rand, den die angegebene Genauigkeit der Zone zulässt: bei \
             null liegt sie innerhalb, und eine, die den Rand innerhalb der Genauigkeit \
             überschreitet, liegt nie sicher innerhalb.",
        ),
    },
    MeasuredDescriptor {
        name: "setback_overlap_area",
        parameters: &[
            TERRAIN,
            SETBACK_FACTOR,
            SETBACK_MINIMUM,
            SETBACK_ROOF,
            SETBACK_ROOF_SHARE,
            selected(
                "others",
                true,
                &en_de(
                    "The walls whose setbacks, each measured with the same parameters, are \
                     compared: their source kinds, `,`-separated, or `@` a selector parameter \
                     of the rule, whose undecided walls may overlap; never the wall itself. \
                     Walls of other buildings and of other models are compared alike.",
                    "Die Wände, deren Abstandsflächen, jede mit denselben Parametern \
                     gemessen, verglichen werden: ihre Quellarten, durch `,` getrennt, oder \
                     mit `@` ein Selektorparameter der Regel, dessen unentschiedene Wände \
                     überlappen können; nie die Wand selbst. Wände anderer Gebäude und \
                     anderer Modelle werden ebenso verglichen.",
                ),
            ),
        ],
        dimension: Some(QuantityDimension::Area),
        services: SETBACK_SERVICES,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            NO_GEOMETRY,
            TERRAIN_UNSUPPLIED,
            TERRAIN_OUTSIDE,
            TERRAIN_UNPLACED,
            SETBACK_HEIGHT_UNREAD,
            OUTWARD_SIDE_UNDECIDED,
            SEVERAL_DIRECTIONS,
            SETBACK_TESSELLATED,
            SETBACK_OTHERS_UNREAD,
        ],
        label: &en_de("Overlap of setbacks", "Überdeckung von Abstandsflächen"),
        help: &en_de(
            "The area of the wall's setback (`setback_area`) that the setbacks of the `others` \
             overlap, united: zero where none does. The finding relates the walls whose \
             setbacks may overlap it. A compared wall no steep face of which looks outside \
             has no setback.",
            "Die Fläche der Abstandsfläche der Wand (`setback_area`), die die vereinigten \
             Abstandsflächen der `others` überdecken: null, wo keine es tut. Der Befund nennt \
             die Wände, deren Abstandsflächen sie überdecken können. Eine verglichene Wand, \
             von der keine steile Fläche nach außen blickt, hat keine Abstandsfläche.",
        ),
    },
    MeasuredDescriptor {
        name: "shelf_clear_height",
        parameters: &SHELVING,
        dimension: Some(QuantityDimension::Length),
        services: &["linear-quantity", "relationship-selection"],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            SHELVING_UNMEASURED[0],
            SHELVING_UNMEASURED[1],
            SHELVING_UNMEASURED[2],
            "the service did not measure the clear height",
        ],
        label: &en_de("Shelving clear height", "Lichte Höhe für Regale"),
        help: &en_de(
            "The space's clear height the linear-quantity service measures with the \
             shelving, as `shelf-capacity` compares it with the shelving's top.",
            "Die lichte Höhe des Raums, die der Mengendienst mit den Regalen misst, wie \
             `shelf-capacity` sie mit der Oberkante der Regale vergleicht.",
        ),
    },
    MeasuredDescriptor {
        name: "shelf_length",
        parameters: &SHELVING,
        dimension: Some(QuantityDimension::Length),
        services: &["linear-quantity", "relationship-selection"],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: SHELVING_UNMEASURED,
        label: &en_de("Shelf running metres", "Regalmeter"),
        help: &en_de(
            "The running metres of shelving the arrangement fits into the space, the \
             clearances of its doors and openings kept free, as `shelf-capacity` measures \
             them.",
            "Die laufenden Meter Regal, die die Anordnung im Raum unterbringt, die \
             Freiflächen seiner Türen und Öffnungen ausgespart, wie `shelf-capacity` sie \
             misst.",
        ),
    },
    MeasuredDescriptor {
        name: "sill_height",
        parameters: &[FLOOR_PATH, OVER_FLOORS],
        dimension: Some(QuantityDimension::Length),
        services: &["vertical-extent", "relationship-selection"],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[NO_GEOMETRY, "a floor reached cannot be measured"],
        label: &en_de("Sill height", "Brüstungshöhe"),
        help: &en_de(
            "The object's bottom above the floors the path reaches, as `keyed-limit`'s \
             `sill-height` judges it per floor; none when it reaches none.",
            "Die Unterkante des Objekts über den erreichten Böden, wie `keyed-limit` \
             `sill-height` je Boden beurteilt; keine, wenn keiner erreicht wird.",
        ),
    },
    MeasuredDescriptor {
        name: SKEW,
        parameters: &[REFERENCE_PATH],
        dimension: Some(QuantityDimension::PlaneAngle),
        services: RECTANGLES,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[NO_GEOMETRY, NO_LONG_AXIS],
        label: &en_de("Skew", "Schiefe"),
        help: &en_de(
            "How far the footprint's long axis is from square to the long axes of the \
             objects a path reaches, in `[0, π/2]`: a pier's skew to the deck it carries.",
            "Wie weit die Längsachse des Grundrisses von rechtwinklig zu den Längsachsen \
             der erreichten Objekte abweicht, in `[0, π/2]`: die Schiefe eines Pfeilers.",
        ),
    },
    super::members::views::SKY_SHARE,
    MeasuredDescriptor {
        name: SLOPE,
        parameters: &[FACE, FACING[0], FACING[1]],
        dimension: Some(QuantityDimension::PlaneAngle),
        services: FACES,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[NO_GEOMETRY, NO_FACE, STANDS_VERTICAL, FACING_UNDECIDED],
        label: &en_de("Slope", "Neigung der Fläche"),
        help: &en_de(
            "The face's steepest gradient as an angle from the horizontal; a curved \
             or warped face gives the hull over its pieces. `convertSlope` turns it \
             into a ratio or percent.",
            "Das steilste Gefälle der Fläche als Winkel zur Waagerechten; eine \
             gekrümmte oder verwundene Fläche ergibt die Hülle über ihre Teile. \
             `convertSlope` rechnet es in ein Verhältnis oder Prozent um.",
        ),
    },
    MeasuredDescriptor {
        name: SLOPE_ALONG,
        parameters: &[
            MeasuredParameter {
                key: "direction",
                kind: PLAN_AXIS,
                required: true,
                default: None,
                help: &en_de(
                    "The plan direction: world `x` or `y`, or the object's own `own_x` \
                     or `own_y` in plan.",
                    "Die Grundrissrichtung: `x` oder `y` der Welt oder die eigene \
                     `own_x` oder `own_y` im Grundriss.",
                ),
            },
            FACE_UP_OR_DOWN,
        ],
        dimension: Some(QuantityDimension::PlaneAngle),
        services: FACES_AND_FRAMES,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[NO_GEOMETRY, NO_FACE, STANDS_VERTICAL],
        label: &en_de("Slope along", "Längsgefälle"),
        help: &en_de(
            "The face's gradient in a plan direction as a signed angle: rising along \
             it is positive.",
            "Das Gefälle der Fläche in einer Grundrissrichtung als Winkel mit \
             Vorzeichen: steigend ist positiv.",
        ),
    },
    MeasuredDescriptor {
        name: "space_cap",
        parameters: &[
            MeasuredParameter {
                key: "cap",
                kind: MeasuredParameterKind::Choice {
                    options: &["top", "bottom"],
                },
                required: true,
                default: None,
                help: &en_de(
                    "The cap: `top` or `bottom`.",
                    "Der Abschluss: `top` oder `bottom`.",
                ),
            },
            MeasuredParameter {
                key: "check",
                kind: MeasuredParameterKind::Truth,
                required: true,
                default: None,
                help: &en_de(
                    "Whether the cap is checked at all; stated absent where not.",
                    "Ob der Abschluss überhaupt geprüft wird; sonst als fehlend angegeben.",
                ),
            },
            SPACE_SELECTED,
        ],
        dimension: None,
        services: SPACE,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[SPACE_UNMEASURED, SPACE_UNDECIDED],
        label: &en_de("Covered cap share", "Bedeckter Abschlussanteil"),
        help: &en_de(
            "The share of a space's top or bottom cap the elements cover, as \
             `space-validation` measures it, citing the elements covering it; stated absent \
             where the cap is not checked, the selection names no element or no element of \
             the model could form it.",
            "Der Anteil des oberen oder unteren Abschlusses eines Raums, den die Bauteile \
             bedecken, wie `space-validation` ihn misst, mit den bedeckenden Bauteilen; als \
             fehlend angegeben, wo der Abschluss nicht geprüft wird, die Auswahl kein Bauteil \
             nennt oder kein Bauteil des Modells ihn bilden kann.",
        ),
    },
    MeasuredDescriptor {
        name: "space_duplicates",
        parameters: &[MeasuredParameter {
            key: "space",
            kind: MeasuredParameterKind::Objects,
            required: false,
            default: None,
            help: &en_de(
                "The space, `@anchor` where a template reads it with the spaces it cites; the \
                 object itself without it.",
                "Der Raum, `@anchor`, wo eine Vorlage ihn mit den genannten Räumen liest; ohne \
                 Angabe das Objekt selbst.",
            ),
        }],
        dimension: None,
        services: SPACE,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[SPACE_UNMEASURED],
        label: &en_de("Duplicate spaces", "Doppelte Räume"),
        help: &en_de(
            "How many other spaces have the same body, as `space-validation` measures it, \
             citing them.",
            "Wie viele andere Räume denselben Körper haben, wie `space-validation` es misst, \
             mit diesen Räumen.",
        ),
    },
    MeasuredDescriptor {
        name: "space_height",
        parameters: &[],
        dimension: Some(QuantityDimension::Length),
        services: SPACE,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[SPACE_UNMEASURED],
        label: &en_de("Space clear height", "Lichte Raumhöhe"),
        help: &en_de(
            "A space's clear height, as `space-validation` measures it.",
            "Die lichte Höhe eines Raums, wie `space-validation` sie misst.",
        ),
    },
    MeasuredDescriptor {
        name: "space_intersections",
        parameters: &[SPACE_SELECTED, SPACE_TOLERANCE],
        dimension: None,
        services: SPACE,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[SPACE_UNMEASURED, SPACE_UNDECIDED],
        label: &en_de("Intersecting bodies", "Durchdringende Körper"),
        help: &en_de(
            "How many bodies a space contains, is contained by or intersects, as \
             `space-validation` counts them (`space_overlaps` lists them); stated absent \
             where the selection names no element.",
            "Wie viele Körper ein Raum enthält, ihn enthalten oder ihn durchdringen, wie \
             `space-validation` sie zählt (`space_overlaps` listet sie); als fehlend \
             angegeben, wo die Auswahl kein Bauteil nennt.",
        ),
    },
    MeasuredDescriptor {
        name: "space_supports",
        parameters: &[
            MeasuredParameter {
                key: "top",
                kind: MeasuredParameterKind::Truth,
                required: true,
                default: None,
                help: &en_de(
                    "Whether the top cap is checked.",
                    "Ob der obere Abschluss geprüft wird.",
                ),
            },
            MeasuredParameter {
                key: "bottom",
                kind: MeasuredParameterKind::Truth,
                required: true,
                default: None,
                help: &en_de(
                    "Whether the bottom cap is checked.",
                    "Ob der untere Abschluss geprüft wird.",
                ),
            },
            MeasuredParameter {
                key: "top_elements",
                kind: MeasuredParameterKind::Objects,
                required: false,
                default: None,
                help: &en_de(
                    "The elements forming the top cap; the model's slabs and roofs without it.",
                    "Die Bauteile des oberen Abschlusses; ohne Angabe die Platten und Dächer \
                     des Modells.",
                ),
            },
            MeasuredParameter {
                key: "bottom_elements",
                kind: MeasuredParameterKind::Objects,
                required: false,
                default: None,
                help: &en_de(
                    "The elements forming the bottom cap; the model's slabs without it.",
                    "Die Bauteile des unteren Abschlusses; ohne Angabe die Platten des Modells.",
                ),
            },
        ],
        dimension: None,
        services: SPACE,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Project,
        not_evaluated: &[SPACE_UNMEASURED],
        label: &en_de("Cap supports", "Abschlussbauteile"),
        help: &en_de(
            "How many slabs the model has to form a cap, asked of the space service only \
             where a checked cap names no elements of its own, as `space-validation` asks it: \
             zero otherwise.",
            "Wie viele Platten das Modell für einen Abschluss hat, beim Raumdienst nur \
             erfragt, wo ein geprüfter Abschluss keine eigenen Bauteile nennt, wie \
             `space-validation` es fragt: sonst null.",
        ),
    },
    MeasuredDescriptor {
        name: "space_uncovered_boundary",
        parameters: &[
            MeasuredParameter {
                key: "segment",
                kind: MeasuredParameterKind::Length { minimum: 0.0 },
                required: true,
                default: None,
                help: &en_de(
                    "Only uncovered runs at least this long count, in metres.",
                    "Nur unbedeckte Abschnitte mindestens dieser Länge zählen, in Metern.",
                ),
            },
            SPACE_SELECTED,
        ],
        dimension: Some(QuantityDimension::Length),
        services: SPACE,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[SPACE_UNMEASURED, SPACE_UNDECIDED],
        label: &en_de("Uncovered space boundary", "Unbedeckter Raumrand"),
        help: &en_de(
            "The summed length of a space's boundary runs no element covers, each at least \
             `segment` long, as `space-validation` measures it, citing the elements along \
             them; stated absent where the selection names no element.",
            "Die summierte Länge der Abschnitte des Raumrands, die kein Bauteil bedeckt, \
             jeder mindestens `segment` lang, wie `space-validation` sie misst, mit den \
             Bauteilen daran; als fehlend angegeben, wo die Auswahl kein Bauteil nennt.",
        ),
    },
    MeasuredDescriptor {
        name: "stack_distance",
        parameters: &[
            MeasuredParameter {
                key: "measure",
                kind: MeasuredParameterKind::Choice {
                    options: &["top_to_top", "bottom_to_bottom", "top_to_bottom"],
                },
                required: true,
                default: None,
                help: &en_de(
                    "The rise from top to top, from bottom to bottom, or the clear gap from \
                     this slab's top to the next one's underside.",
                    "Der Anstieg von Oberkante zu Oberkante, von Unterkante zu Unterkante oder \
                     der lichte Abstand von der Oberkante dieser Platte zur Unterseite der \
                     nächsten.",
                ),
            },
            selected(
                "slabs",
                true,
                &en_de(
                    "The slabs stacked: their source kinds, `,`-separated, or `@` a selector \
                     parameter of the rule (`@selection`, in a template, the rule's own \
                     selection), whose undecided objects may stack but are never measured \
                     from.",
                    "Die gestapelten Platten: ihre Quellarten, durch `,` getrennt, oder mit \
                     `@` ein Selektorparameter der Regel (`@selection`, in einer Vorlage, die \
                     eigene Auswahl der Regel), deren unentschiedene Objekte gestapelt sein \
                     können, von denen aber nie gemessen wird.",
                ),
            ),
            MeasuredParameter {
                key: "ratio",
                kind: MeasuredParameterKind::Length { minimum: 0.0 },
                required: true,
                default: None,
                help: &en_de(
                    "The least share of the smaller footprint two slabs overlap by to stack, \
                     above 0 and at most 1.",
                    "Der kleinste Anteil des kleineren Grundrisses, um den sich zwei Platten \
                     überlappen, um übereinander zu liegen, über 0 und höchstens 1.",
                ),
            },
        ],
        dimension: Some(QuantityDimension::Length),
        services: &["vertical-extent", "plan-area", "type-hierarchy"],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            NO_GEOMETRY,
            "whether two slabs stack, or which is the next one up, cannot be decided",
            "a slab of the kinds has no measurable extent",
        ],
        label: &en_de("Stack distance", "Stapelabstand"),
        help: &en_de(
            "The distance from the slab to the next slab up in its stack, as \
             `slab-stack-spacing` pairs and measures them; none where no slab stacks above.",
            "Der Abstand von der Platte zur nächsthöheren Platte ihres Stapels, wie \
             `slab-stack-spacing` sie paart und misst; keiner, wo keine Platte darüber liegt.",
        ),
    },
    MeasuredDescriptor {
        name: "stack_prevailing",
        parameters: &[
            MeasuredParameter {
                key: "measure",
                kind: MeasuredParameterKind::Choice {
                    options: &["top_to_top", "bottom_to_bottom", "top_to_bottom"],
                },
                required: true,
                default: None,
                help: &en_de(
                    "The distance the stack's consecutive slabs are compared by, as \
                     `stack_distance` measures it.",
                    "Der Abstand, nach dem die aufeinanderfolgenden Platten des Stapels \
                     verglichen werden, wie `stack_distance` ihn misst.",
                ),
            },
            selected(
                "slabs",
                true,
                &en_de(
                    "The slabs stacked, as `stack_distance` reads them.",
                    "Die gestapelten Platten, wie `stack_distance` sie liest.",
                ),
            ),
            MeasuredParameter {
                key: "ratio",
                kind: MeasuredParameterKind::Length { minimum: 0.0 },
                required: true,
                default: None,
                help: &en_de(
                    "The least share of the smaller footprint two slabs overlap by to stack.",
                    "Der kleinste Anteil des kleineren Grundrisses, um den sich zwei Platten \
                     überlappen, um übereinander zu liegen.",
                ),
            },
            MeasuredParameter {
                key: "tolerance",
                kind: MeasuredParameterKind::Length { minimum: 0.0 },
                required: false,
                default: Some("0.001"),
                help: &en_de(
                    "How far distances may differ and still count as the same, in metres.",
                    "Wie weit Abstände voneinander abweichen dürfen und noch als gleich \
                     gelten, in Metern.",
                ),
            },
        ],
        dimension: Some(QuantityDimension::Length),
        services: &["vertical-extent", "plan-area", "type-hierarchy"],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            NO_GEOMETRY,
            "whether two slabs stack, or which is the next one up, cannot be decided",
            "a slab of the kinds has no measurable extent",
        ],
        label: &en_de("Prevailing stack distance", "Vorherrschender Stapelabstand"),
        help: &en_de(
            "The distance most consecutive slabs of the slab's stack share within the \
             tolerance (the lowest of equally common ones), as `slab-stack-spacing` compares \
             them; none where the slab has none above, its stack fewer than two pairs, or no \
             distance prevails.",
            "Der Abstand, den die meisten aufeinanderfolgenden Platten des Stapels der \
             Platte innerhalb der Toleranz teilen (der niedrigste unter gleich häufigen), wie \
             `slab-stack-spacing` sie vergleicht; keiner, wo über der Platte keine liegt, ihr \
             Stapel weniger als zwei Paare hat oder kein Abstand vorherrscht.",
        ),
    },
    MeasuredDescriptor {
        name: "stair_rise",
        parameters: &[
            MeasuredParameter {
                key: "stair",
                kind: MeasuredParameterKind::Path,
                required: true,
                default: None,
                help: &en_de(
                    "The relationship steps from the stair to its parts.",
                    "Die Beziehungsschritte von der Treppe zu ihren Teilen.",
                ),
            },
            kinds(
                "flights",
                &en_de(
                    "The source kinds of its flights among its parts.",
                    "Die Quellarten ihrer Läufe unter ihren Teilen.",
                ),
            ),
        ],
        dimension: Some(QuantityDimension::Length),
        services: FLIGHT,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[NO_FLIGHT, "the path reaches no flight"],
        label: &en_de("Stair rise", "Treppenhöhe"),
        help: &en_de(
            "How far a whole stair rises, from its lowest flight's base to its highest \
             flight's top.",
            "Wie hoch eine ganze Treppe steigt, vom Fuß ihres untersten Laufs bis zum Kopf \
             ihres obersten.",
        ),
    },
    MeasuredDescriptor {
        name: "stated_length",
        parameters: &[MeasuredParameter {
            key: "property",
            kind: MeasuredParameterKind::Property,
            required: true,
            default: None,
            help: &en_de(
                "The property the object states the length under.",
                "Die Eigenschaft, unter der das Objekt die Länge angibt.",
            ),
        }],
        dimension: Some(QuantityDimension::Length),
        services: &["property-resolution"],
        exactness: MeasuredExactness::Stated,
        subject: MeasuredSubject::Object,
        not_evaluated: &["the property cannot be read or is no length"],
        label: &en_de("Stated length", "Angegebene Länge"),
        help: &en_de(
            "The length the object states under a property; `null` where it states none: the \
             value is absent, null or blank. A bare number states no unit and is no length.",
            "Die Länge, die das Objekt unter einer Eigenschaft angibt; `null`, wo es keine \
             angibt: der Wert fehlt, ist null oder leer. Eine bloße Zahl nennt keine Einheit \
             und ist keine Länge.",
        ),
    },
    MeasuredDescriptor {
        name: "station",
        parameters: ALONG,
        dimension: Some(QuantityDimension::Length),
        services: ALIGNMENT_SERVICES,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[ALIGNMENT_UNREAD, OFF_RANGE, AMBIGUOUS_FOOT],
        label: &en_de("Station", "Station"),
        help: &en_de(
            "The station of the reference point's foot on the alignment: its plan distance from \
             the start, labelled through the station equations the alignment states.",
            "Die Station des Lotfußpunkts des Bezugspunkts auf der Achse: sein Abstand vom Anfang \
             im Lageplan, bezeichnet über die Stationsgleichungen der Achse.",
        ),
    },
    MeasuredDescriptor {
        name: "station_section_area",
        parameters: &[ALIGNMENT, ALIGNMENT_PATH, STATION],
        dimension: Some(QuantityDimension::Area),
        services: SECTION_SERVICES,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[SECTION_UNREAD, STATION_OFF_RANGE, SECTION_BODY],
        label: &en_de(
            "Section area at a station",
            "Schnittfläche an einer Station",
        ),
        help: &en_de(
            "The area of the object's body cut by the vertical plane normal to the alignment \
             at the station; zero where the plane misses it.",
            "Die Fläche des Körpers des Objekts im lotrechten Schnitt normal zur Achse an der \
             Station; null, wo der Schnitt ihn verfehlt.",
        ),
    },
    MeasuredDescriptor {
        name: "station_section_thickness",
        parameters: &[
            ALIGNMENT,
            ALIGNMENT_PATH,
            STATION,
            MeasuredParameter {
                key: "direction",
                kind: MeasuredParameterKind::Choice {
                    options: &["lateral", "up"],
                },
                required: false,
                default: Some("up"),
                help: &en_de(
                    "Across the section horizontally (`lateral`) or vertically (`up`).",
                    "Quer durch den Schnitt waagerecht (`lateral`) oder lotrecht (`up`).",
                ),
            },
        ],
        dimension: Some(QuantityDimension::Length),
        services: SECTION_SERVICES,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[SECTION_UNREAD, STATION_OFF_RANGE, SECTION_BODY],
        label: &en_de(
            "Section thickness at a station",
            "Schnittdicke an einer Station",
        ),
        help: &en_de(
            "How far the object's section at the station reaches across the direction: from \
             its lowest to its highest point vertically, or from its rightmost to its leftmost \
             horizontally; none where the plane misses it.",
            "Wie weit der Schnitt des Objekts an der Station in der Richtung reicht: lotrecht \
             vom tiefsten zum höchsten Punkt, waagerecht vom rechten zum linken Rand; keine, \
             wo der Schnitt ihn verfehlt.",
        ),
    },
    MeasuredDescriptor {
        name: "storey_end",
        parameters: &STOREY_END,
        dimension: None,
        services: &["property-resolution", "relationship-selection"],
        exactness: MeasuredExactness::Stated,
        subject: MeasuredSubject::Object,
        not_evaluated: &[STOREYS_UNORDERED, "a storey's selection is undecided"],
        label: &en_de("On the end storey", "Auf dem Endgeschoss"),
        help: &en_de(
            "1 where the one storey the traversal reaches from the object is the highest \
             (`top`) or lowest (`bottom`) of its source by the storeys' `Elevation` \
             attribute, 0 where it is not: the storey `slab-contact` leaves out.",
            "1, wo das eine Geschoss, das die Traversierung vom Objekt aus erreicht, nach dem \
             Attribut `Elevation` der Geschosse das höchste (`top`) oder niedrigste \
             (`bottom`) seiner Quelle ist, 0, wo nicht: das Geschoss, das `slab-contact` \
             auslässt.",
        ),
    },
    within(
        SUM_WITHIN,
        &en_de("Sum within", "Summe im Umkreis"),
        &en_de(
            "The sum of the values the counterparts within a radius state: an interval \
             where a counterpart's distance straddles the radius, since it adds its value \
             or nothing; zero where none is within, null where one surely within states \
             none.",
            "Die Summe der Werte, die die Gegenstücke im Umkreis angeben: ein Intervall, \
             wo der Abstand eines Gegenstücks den Radius überdeckt, da es seinen Wert oder \
             nichts beiträgt; null, wo keines darin liegt, kein Wert, wo ein sicher darin \
             liegendes keinen angibt.",
        ),
    ),
    MeasuredDescriptor {
        name: "support_count",
        parameters: &[MeasuredParameter {
            key: "of",
            kind: MeasuredParameterKind::Choice {
                options: &["slabs", "roofs"],
            },
            required: false,
            default: Some("slabs"),
            help: &en_de(
                "Count the `slabs` or the `roofs`.",
                "Die Decken (`slabs`) oder die Dächer (`roofs`) zählen.",
            ),
        }],
        dimension: None,
        services: SPACE,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[SPACE_UNMEASURED],
        label: &en_de("Supporting elements", "Tragende Bauteile"),
        help: &en_de(
            "How many slabs or roofs the model has that can form a space's caps.",
            "Wie viele Decken oder Dächer das Modell hat, die Raumabdeckungen bilden \
             können.",
        ),
    },
    plain!(
        "swing_area",
        Some(QuantityDimension::Area),
        &["object-frame"],
        MeasuredExactness::Measured,
        &["the door states no leaves", "a leaf does not swing in plan"],
        en_de("Swing area", "Schwenkbereich"),
        en_de(
            "The plan area the leaves of a door or window sweep.",
            "Die Grundrissfläche, die die Flügel einer Tür oder eines Fensters überstreichen."
        )
    ),
    MeasuredDescriptor {
        name: "swings_into",
        parameters: &[MeasuredParameter {
            key: "path",
            kind: MeasuredParameterKind::Path,
            required: true,
            default: None,
            help: &en_de(
                "The relationship steps from the door to the spaces beside it.",
                "Die Beziehungsschritte von der Tür zu den Räumen daneben.",
            ),
        }],
        dimension: None,
        services: &["object-frame", "free-space", "relationship-selection"],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            "the door has no hinged leaf",
            "a space's side cannot be decided",
        ],
        label: &en_de("Swings into", "Schlägt auf in"),
        help: &en_de(
            "How many of the spaces the path reaches a door's leaves swing into.",
            "In wie viele der erreichten Räume die Flügel einer Tür aufschlagen.",
        ),
    },
    MeasuredDescriptor {
        name: THICKNESS,
        parameters: &[
            MeasuredParameter {
                key: "direction",
                kind: BODY_AXIS,
                required: false,
                default: None,
                help: &en_de(
                    "The axis the thickness is measured along: the body's own, `across` or \
                     `along` its footprint, an axis of its placement (`own_x`, `own_y`, \
                     `own_z`) or a world axis; this or `face`.",
                    "Die Achse, entlang der die Dicke gemessen wird: die eigene des Körpers, \
                     quer (`across`) oder längs (`along`) zu seinem Grundriss, eine der \
                     Platzierung (`own_x`, `own_y`, `own_z`) oder eine Weltachse; dies oder \
                     `face`.",
                ),
            },
            MeasuredParameter {
                key: "face",
                kind: MeasuredParameterKind::Choice {
                    options: &["top", "bottom"],
                },
                required: false,
                default: None,
                help: &en_de(
                    "Measure square to this planar face; this or `direction`.",
                    "Rechtwinklig zu dieser ebenen Fläche messen; dies oder `direction`.",
                ),
            },
        ],
        dimension: Some(QuantityDimension::Length),
        services: &["vertical-extent", "object-frame", "plan-span"],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            NO_GEOMETRY,
            "the body is not closed, so it has no inside",
            "the face is not planar",
            NOT_THE_BODYS,
            UNORIENTED,
        ],
        label: &en_de("Thickness", "Dicke"),
        help: &en_de(
            "How thick the body is along a direction: an interval holding every local \
             thickness, so a tapered member spans its thinnest and thickest.",
            "Wie dick der Körper entlang einer Richtung ist: ein Intervall mit jeder \
             örtlichen Dicke, ein verjüngtes Bauteil reicht von dünnster bis dickster.",
        ),
    },
    MeasuredDescriptor {
        name: "threshold_step",
        parameters: &[
            FLOOR_PATH,
            stated(
                "threshold",
                &en_de(
                    "The threshold thickness the door states.",
                    "Die angegebene Schwellenhöhe der Tür.",
                ),
            ),
            OVER_FLOORS,
            objects(
                "ramps",
                false,
                &en_de(
                    "The source kinds of ramps, `,`-separated, subtypes included: a ramp \
                     within `ramp_reach` of the door and over a space is that side's floor, \
                     measured at its top.",
                    "Die Quellarten der Rampen, durch `,` getrennt, Untertypen \
                     eingeschlossen: eine Rampe innerhalb von `ramp_reach` der Tür über einem \
                     Raum ist der Boden dieser Seite, an ihrer Oberkante gemessen.",
                ),
            ),
            MeasuredParameter {
                key: "ramp_reach",
                kind: MeasuredParameterKind::Length { minimum: 0.0 },
                required: false,
                default: None,
                help: &en_de(
                    "With `ramps`, how far from the door in plan a ramp may lie, in metres.",
                    "Mit `ramps`, wie weit eine Rampe im Grundriss von der Tür liegen darf, \
                     in Metern.",
                ),
            },
        ],
        dimension: Some(QuantityDimension::Length),
        services: &["vertical-extent", "relationship-selection", "proximity"],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            NO_GEOMETRY,
            "the door states no threshold",
            "a floor reached cannot be measured",
        ],
        label: &en_de("Threshold step", "Schwellenstufe"),
        help: &en_de(
            "The step from each floor the path reaches to the door's bottom and \
             threshold, as `keyed-limit`'s `threshold-step` measures it: a ramp surely \
             near and over a space is its floor, one that only may be leaves both \
             possible.",
            "Die Stufe von jedem erreichten Boden zur Türunterkante mit Schwelle, wie \
             `keyed-limit` `threshold-step` misst: eine Rampe sicher nahe über einem Raum \
             ist sein Boden, eine nur mögliche lässt beide offen.",
        ),
    },
    MeasuredDescriptor {
        name: "tilt",
        parameters: &[],
        dimension: Some(QuantityDimension::PlaneAngle),
        services: &["facade-area"],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            NO_GEOMETRY,
            NO_OUTWARD_FACE,
            OUTWARD_SIDE_UNDECIDED,
            SEVERAL_DIRECTIONS,
        ],
        label: &en_de("Tilt", "Neigung der Außenseite"),
        help: &en_de(
            "How far the object's outward faces tilt from looking straight up, in `[0, π]`: \
             0 for a flat roof, `π/2` for an upright facade, `π` for a face looking straight \
             down; of the faces looking outside in the one direction surely holding the most \
             area.",
            "Wie weit die nach außen blickenden Flächen des Objekts vom Blick senkrecht nach \
             oben abweichen, in `[0, π]`: 0 für ein Flachdach, `π/2` für eine senkrechte \
             Fassade, `π` für eine Fläche, die senkrecht nach unten blickt; die der einen \
             Richtung, die sicher die größte Fläche hat.",
        ),
    },
    plain!(
        MEASURED_TOP,
        Some(QuantityDimension::Length),
        VERTICAL,
        MeasuredExactness::Measured,
        &[NO_GEOMETRY],
        en_de("Top elevation", "Oberkante"),
        en_de(
            "The elevation of the object's highest point.",
            "Die Höhe des höchsten Punkts des Objekts."
        )
    ),
    MeasuredDescriptor {
        name: "travel_distance",
        parameters: &[
            MeasuredParameter {
                key: "exits",
                kind: MeasuredParameterKind::Path,
                required: true,
                default: None,
                help: &en_de(
                    "The relationship steps from the space to its exits.",
                    "Die Beziehungsschritte vom Raum zu seinen Ausgängen.",
                ),
            },
            kinds(
                "kinds",
                &en_de(
                    "The source kinds of the exits, `,`-separated, subtypes included.",
                    "Die Quellarten der Ausgänge, durch `,` getrennt, Untertypen eingeschlossen.",
                ),
            ),
            MeasuredParameter {
                key: "start",
                kind: MeasuredParameterKind::Choice {
                    options: &["farthest-point", "door"],
                },
                required: false,
                default: Some("farthest-point"),
                help: &en_de(
                    "Where the walk starts: every point of the space's walkable area, or each \
                     of its doors.",
                    "Wo der Weg beginnt: an jedem Punkt der begehbaren Fläche des Raums oder \
                     an jeder seiner Türen.",
                ),
            },
            MeasuredParameter {
                key: "doors",
                kind: MeasuredParameterKind::Path,
                required: false,
                default: None,
                help: &en_de(
                    "The relationship steps from the space to its doors, for `start=door`.",
                    "Die Beziehungsschritte vom Raum zu seinen Türen, für `start=door`.",
                ),
            },
            MeasuredParameter {
                key: "door_kinds",
                kind: MeasuredParameterKind::SourceKind,
                required: false,
                default: None,
                help: &en_de(
                    "The source kinds of the doors, `,`-separated.",
                    "Die Quellarten der Türen, durch `,` getrennt.",
                ),
            },
            MeasuredParameter {
                key: "walking_height",
                kind: MeasuredParameterKind::Length { minimum: 0.0 },
                required: true,
                default: None,
                help: &en_de(
                    "The height a walker needs clear above the floor.",
                    "Die lichte Höhe, die ein Gehender über dem Boden braucht.",
                ),
            },
            MeasuredParameter {
                key: "walking_step",
                kind: MeasuredParameterKind::Length { minimum: 0.0 },
                required: true,
                default: None,
                help: &en_de(
                    "The highest step a walker takes.",
                    "Die höchste Stufe, die ein Gehender nimmt.",
                ),
            },
        ],
        dimension: Some(QuantityDimension::Length),
        services: &[
            "metric-routing",
            "plan-span",
            "vertical-extent",
            "relationship-selection",
        ],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            "an exit has no representative point",
            "the walk cannot be measured",
            "no door to start from",
        ],
        label: &en_de("Travel distance", "Fluchtweglänge"),
        help: &en_de(
            "The longest walk from a start to the nearest exit, as `escape-route` walks it \
             without multiplied sections; none where the space has no exit or a start \
             reaches none.",
            "Der längste Weg von einem Startpunkt zum nächsten Ausgang, wie `escape-route` \
             ihn geht, ohne vervielfachte Abschnitte; keiner, wo der Raum keinen Ausgang hat \
             oder ein Startpunkt keinen erreicht.",
        ),
    },
    plain!(
        "triangle_count",
        None,
        &["triangle-count"],
        MeasuredExactness::Measured,
        &[
            "the host could not mesh the body",
            "the host does not know the object",
        ],
        en_de("Triangle count", "Dreiecksanzahl"),
        en_de(
            "How many triangles the host's mesh of the body holds, as `triangle-count` \
             reads it: a whole number, cited as approximate where the mesh tessellates \
             curved faces, so the count depends on the host. A bodiless object counts none.",
            "Wie viele Dreiecke das Netz des Hosts für den Körper enthält, wie \
             `triangle-count` es liest: eine ganze Zahl, als angenähert belegt, wo das \
             Netz gekrümmte Flächen zerlegt und die Anzahl damit vom Host abhängt. Ein \
             Objekt ohne Körper zählt keine."
        )
    ),
    plain!(
        "unallocated_share",
        None,
        SPACE,
        MeasuredExactness::Measured,
        &[
            SPACE_UNMEASURED,
            "the storey's gross floor area is not measured"
        ],
        en_de("Unallocated share", "Unzugeordneter Anteil"),
        en_de(
            "The share of a storey's gross floor area no space covers, from 0 to 1.",
            "Der Anteil der Brutto-Geschossfläche, den kein Raum bedeckt, von 0 bis 1."
        )
    ),
    MeasuredDescriptor {
        name: "uncovered_area",
        parameters: &[
            objects(
                "by",
                true,
                &en_de(
                    "The source kinds that cover, `,`-separated.",
                    "Die bedeckenden Quellarten, durch `,` getrennt.",
                ),
            ),
            metres(
                "growth",
                "0",
                &en_de(
                    "How far each cover is grown in plan first, in metres.",
                    "Um wie viel jede Bedeckung im Grundriss zuvor vergrößert wird, in Metern.",
                ),
            ),
        ],
        dimension: Some(QuantityDimension::Area),
        services: &["plan-area", "type-hierarchy"],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[NO_GEOMETRY],
        label: &en_de("Uncovered area", "Unbedeckte Fläche"),
        help: &en_de(
            "The part of the footprint the objects of the kinds named, grown, leave uncovered in plan.",
            "Der Teil des Grundrisses, den die Objekte der genannten Arten, vergrößert, im Grundriss unbedeckt lassen.",
        ),
    },
    MeasuredDescriptor {
        name: "undecided_count",
        parameters: &[selected(
            "objects",
            false,
            &en_de(
                "The objects counted: their source kinds, `,`-separated (none undecided), \
                     or `@` a selector parameter of the rule; without it, none.",
                "Die gezählten Objekte: ihre Quellarten, durch `,` getrennt (keines \
                     unentschieden), oder mit `@` ein Selektorparameter der Regel; ohne sie \
                     keines.",
            ),
        )],
        dimension: None,
        services: &["property-resolution"],
        exactness: MeasuredExactness::Stated,
        subject: MeasuredSubject::Object,
        not_evaluated: &["a selector parameter it names picks objects it cannot list"],
        label: &en_de("Undecided objects", "Unentschiedene Objekte"),
        help: &en_de(
            "How many objects other than this one a selection cannot decide: a whole number, \
             none where it decides every other object.",
            "Wie viele Objekte außer diesem eine Auswahl nicht entscheiden kann: eine ganze \
             Zahl, keines, wo sie jedes andere Objekt entscheidet.",
        ),
    },
    MeasuredDescriptor {
        name: "undeclared_hosts",
        parameters: &[
            MeasuredParameter {
                key: "host_selector",
                kind: MeasuredParameterKind::Objects,
                required: true,
                default: None,
                help: &en_de(
                    "The walls: source kinds, `,`-separated, or `@` a selector parameter of \
                     the rule, whose undecided objects may be walls.",
                    "Die Wände: Quellarten, durch `,` getrennt, oder mit `@` ein \
                     Selektorparameter der Regel, dessen unentschiedene Objekte Wände sein \
                     können.",
                ),
            },
            MeasuredParameter {
                key: "external_property",
                kind: MeasuredParameterKind::Property,
                required: true,
                default: None,
                help: &en_de(
                    "The boolean property a wall declares itself external with.",
                    "Die boolesche Eigenschaft, mit der eine Wand sich als außenliegend angibt.",
                ),
            },
        ],
        dimension: None,
        services: &["property-resolution"],
        exactness: MeasuredExactness::Stated,
        subject: MeasuredSubject::Source,
        not_evaluated: &[UNLISTED],
        label: &en_de("Undeclared walls", "Wände ohne Angabe"),
        help: &en_de(
            "How many of the source's walls declare no usable exposure (absent, `null` or not a \
             boolean) where none declares itself external; 0 where one does.",
            "Wie viele Wände der Quelle keine verwertbare Lage angeben (fehlend, `null` oder \
             kein Wahrheitswert), wo keine sich als außenliegend angibt; 0, wo eine es tut.",
        ),
    },
    MeasuredDescriptor {
        name: "undrained_area",
        parameters: &DRAINAGE,
        dimension: Some(QuantityDimension::Area),
        services: &["proximity", "type-hierarchy"],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[NO_GEOMETRY, DRAINAGE_UNMEASURED],
        label: &en_de("Undrained area", "Nicht entwässerte Fläche"),
        help: &en_de(
            "The plan area of the object's top whose water reaches no outlet: held in a \
             hollow, on a level edge or on a face falling less than the minimum, or run off \
             its edge. It drains where this is 0 m²; what cannot be decided (a face level \
             within rounding, a tessellation) widens the upper bound.",
            "Die Grundrissfläche der Oberseite des Objekts, deren Wasser keinen Ablauf \
             erreicht: in einer Mulde, auf einer waagerechten Kante oder einer Fläche mit \
             weniger als dem kleinsten Gefälle gehalten, oder über ihren Rand abgelaufen. \
             Sie entwässert, wo diese 0 m² beträgt; was sich nicht entscheiden lässt (eine \
             im Rundungsrahmen waagerechte Fläche, eine Tessellierung), weitet die obere \
             Grenze.",
        ),
    },
    super::members::views::VIEW_ANGLE,
    plain!(
        MEASURED_VOLUME,
        Some(QuantityDimension::Volume),
        &["proximity"],
        MeasuredExactness::Measured,
        &[NO_GEOMETRY, "the body is not closed"],
        en_de("Volume", "Volumen"),
        en_de(
            "The volume the object's body encloses.",
            "Das vom Körper des Objekts umschlossene Volumen."
        )
    ),
    super::members::volumes::VOLUME_ABOVE_GROUND,
    super::members::volumes::VOLUME_BELOW_GROUND,
    super::members::volumes::VOLUME_BETWEEN,
    MeasuredDescriptor {
        name: "walking_line_turns",
        parameters: &[],
        dimension: None,
        services: FLIGHT,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[NO_FLIGHT],
        label: &en_de("Turning flight", "Gewendelter Lauf"),
        help: &en_de(
            "Whether a stair flight turns, so has winders: 1, or 0 for a straight flight.",
            "Ob ein Treppenlauf sich wendet und also Wendelstufen hat: 1, oder 0 für einen \
             geraden Lauf.",
        ),
    },
    MeasuredDescriptor {
        name: "well_gap",
        parameters: &[WELL_MEMBERS],
        dimension: Some(QuantityDimension::Length),
        services: &["vertical-extent", "relationship-selection"],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &["the path reaches no space"],
        label: &en_de("Largest gap in the well", "Größte Lücke im Schacht"),
        help: &en_de(
            "The largest vertical gap between consecutive stacked spaces, bottom to top.",
            "Die größte senkrechte Lücke zwischen aufeinanderfolgenden gestapelten Räumen, \
             von unten nach oben.",
        ),
    },
    MeasuredDescriptor {
        name: "well_height",
        parameters: &[WELL_MEMBERS],
        dimension: Some(QuantityDimension::Length),
        services: &["vertical-extent", "relationship-selection"],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &["the path reaches no space"],
        label: &en_de("Well height", "Schachthöhe"),
        help: &en_de(
            "From the lowest bottom to the highest top of the stacked spaces.",
            "Vom tiefsten Boden bis zur höchsten Oberkante der gestapelten Räume.",
        ),
    },
    MeasuredDescriptor {
        name: "well_section_area",
        parameters: &[WELL_MEMBERS],
        dimension: Some(QuantityDimension::Area),
        services: &["plan-span", "relationship-selection"],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            "the path reaches no space",
            "a stacked space's vertical extent cannot be measured",
        ],
        label: &en_de("Well section area", "Schachtquerschnitt"),
        help: &en_de(
            "The area of the plan section the stacked spaces share.",
            "Die Fläche des Grundrissquerschnitts, den die gestapelten Räume teilen.",
        ),
    },
    MeasuredDescriptor {
        name: "well_section_width",
        parameters: &[WELL_MEMBERS],
        dimension: Some(QuantityDimension::Length),
        services: &["plan-span", "relationship-selection"],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            "the path reaches no space",
            "a stacked space's vertical extent cannot be measured",
            "the section's rectangle is tied",
        ],
        label: &en_de("Well section width", "Schachtbreite"),
        help: &en_de(
            "The short side of the shared section's least-area rectangle; none for an empty \
             section.",
            "Die kurze Seite des kleinsten umschließenden Rechtecks des geteilten \
             Querschnitts; keine bei leerem Querschnitt.",
        ),
    },
    plain!(
        MEASURED_X,
        Some(QuantityDimension::Length),
        &["object-frame"],
        MeasuredExactness::Stated,
        &["the placement is not stated exactly"],
        en_de("Origin x", "Ursprung x"),
        en_de(
            "The world x coordinate of the object's placement origin.",
            "Die x-Koordinate des Platzierungsursprungs des Objekts."
        )
    ),
    plain!(
        MEASURED_Y,
        Some(QuantityDimension::Length),
        &["object-frame"],
        MeasuredExactness::Stated,
        &["the placement is not stated exactly"],
        en_de("Origin y", "Ursprung y"),
        en_de(
            "The world y coordinate of the object's placement origin.",
            "Die y-Koordinate des Platzierungsursprungs des Objekts."
        )
    ),
    plain!(
        MEASURED_Z,
        Some(QuantityDimension::Length),
        &["object-frame"],
        MeasuredExactness::Stated,
        &["the placement is not stated exactly"],
        en_de("Origin z", "Ursprung z"),
        en_de(
            "The world z coordinate of the object's placement origin.",
            "Die z-Koordinate des Platzierungsursprungs des Objekts."
        )
    ),
    MeasuredDescriptor {
        name: "zone_angle",
        parameters: &[
            ZONE_OF_OBJECT[0],
            ZONE_OF_OBJECT[1],
            MeasuredParameter {
                key: "value",
                kind: MeasuredParameterKind::Choice {
                    options: ZONE_ANGLES,
                },
                required: true,
                default: None,
                help: &en_de(
                    "Which angle: `roof_pitch`, `roof_pitch_min` or `roof_pitch_max`.",
                    "Welcher Winkel: `roof_pitch`, `roof_pitch_min` oder `roof_pitch_max`.",
                ),
            },
        ],
        dimension: Some(QuantityDimension::PlaneAngle),
        services: ZONE_SERVICES,
        exactness: MeasuredExactness::Stated,
        subject: MeasuredSubject::Object,
        not_evaluated: &[ZONE_UNSUPPLIED, ZONE_STANDS_UNDECIDED, ZONE_VALUE_UNREAD],
        label: &en_de("Angle a zone states", "Winkel einer Zone"),
        help: &en_de(
            "The value a context zone states, such as a zoning area of a zoning plan: as \
             stated (a `null` where the zone states none, never a default), cited as the \
             zone's statement. An angle: the roof pitch required (`roof_pitch`), or the least and \
             greatest allowed.",
            "Der Wert, den eine Kontextzone angibt, etwa eine Baugebietsfläche eines \
             Bebauungsplans: wie angegeben (`null`, wo die Zone keinen angibt, nie ein \
             Vorgabewert), belegt als Angabe der Zone. Ein Winkel: die vorgeschriebene Dachneigung (`roof_pitch`) oder die \
             kleinste und größte zulässige.",
        ),
    },
    MeasuredDescriptor {
        name: "zone_area",
        parameters: &ZONE_OF_OBJECT,
        dimension: Some(QuantityDimension::Area),
        services: COORDINATES,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            ZONE_UNSUPPLIED,
            ZONE_UNPLACED,
            ZONE_STANDS_UNDECIDED,
            ZONE_LINE,
        ],
        label: &en_de("Zone area", "Zonenfläche"),
        help: &en_de(
            "The area of a context zone supplied beside the model (a parcel, a zoning area), \
             placed in the object's model coordinates: an interval holding every boundary its \
             stated accuracy allows. The plot ratio GRZ is `zone_footprint_area` over it.",
            "Die Fläche einer neben dem Modell gelieferten Kontextzone (ein Flurstück, eine \
             Baugebietsfläche), in die Modellkoordinaten des Objekts gelegt: ein Intervall, \
             das jeden Rand hält, den ihre angegebene Genauigkeit zulässt. Die GRZ ist \
             `zone_footprint_area` durch sie.",
        ),
    },
    MeasuredDescriptor {
        name: "zone_distance",
        parameters: &ZONE_OF_OBJECT,
        dimension: Some(QuantityDimension::Length),
        services: &["proximity", "coordinate-system"],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            NO_GEOMETRY,
            ZONE_UNSUPPLIED,
            ZONE_UNPLACED,
            ZONE_STANDS_UNDECIDED,
        ],
        label: &en_de("Distance to a zone's line", "Abstand zur Linie einer Zone"),
        help: &en_de(
            "The least plan distance from the object's footprint to a context zone's line (a \
             building line) or to its boundary (a parcel's, a building limit's), zero where \
             they meet, widened by the zone's stated accuracy.",
            "Der kleinste Abstand im Grundriss von der Grundfläche des Objekts zur Linie einer \
             Kontextzone (einer Baulinie) oder zu ihrem Rand (dem eines Flurstücks, einer \
             Baugrenze), null, wo sie sich berühren, erweitert um die angegebene Genauigkeit \
             der Zone.",
        ),
    },
    MeasuredDescriptor {
        name: "zone_floor_area",
        parameters: &[ZONE, ZONE_ELEMENTS],
        dimension: Some(QuantityDimension::Area),
        services: ZONE_SERVICES,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Project,
        not_evaluated: &[
            NO_GEOMETRY,
            ZONE_UNSUPPLIED,
            ZONE_UNPLACED,
            ZONE_LINE,
            ZONE_SOURCES,
        ],
        label: &en_de("Floor area in a zone", "Geschossfläche in einer Zone"),
        help: &en_de(
            "Of the project: the sum of each selected element's footprint inside a context \
             zone, such as every storey's floor slab, so floors stacked above one another each \
             count. The plot ratio GFZ is it over `zone_area`. Elements the selection leaves \
             undecided add only to the most it may be.",
            "Des Projekts: die Summe der Grundfläche jedes gewählten Bauteils innerhalb einer \
             Kontextzone, etwa der Bodenplatte jedes Geschosses, sodass übereinanderliegende \
             Geschosse jedes zählen. Die GFZ ist sie durch `zone_area`. Bauteile, die die \
             Auswahl offenlässt, erhöhen nur den Höchstwert.",
        ),
    },
    MeasuredDescriptor {
        name: "zone_footprint_area",
        parameters: &[ZONE, ZONE_ELEMENTS],
        dimension: Some(QuantityDimension::Area),
        services: ZONE_SERVICES,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Project,
        not_evaluated: &[
            NO_GEOMETRY,
            ZONE_UNSUPPLIED,
            ZONE_UNPLACED,
            ZONE_LINE,
            ZONE_SOURCES,
        ],
        label: &en_de("Footprint in a zone", "Grundfläche in einer Zone"),
        help: &en_de(
            "Of the project: the area of the union of the selected elements' footprints inside \
             a context zone, overlaps counted once: the area a parcel's buildings cover. The \
             plot ratio GRZ is it over `zone_area`. Elements the selection leaves undecided \
             add only to the most it may be.",
            "Des Projekts: die Fläche der Vereinigung der Grundflächen der gewählten Bauteile \
             innerhalb einer Kontextzone, Überlappungen einmal gezählt: die Fläche, die die \
             Gebäude eines Flurstücks überdecken. Die GRZ ist sie durch `zone_area`. Bauteile, \
             die die Auswahl offenlässt, erhöhen nur den Höchstwert.",
        ),
    },
    MeasuredDescriptor {
        name: "zone_inside_area",
        parameters: &ZONE_OF_OBJECT,
        dimension: Some(QuantityDimension::Area),
        services: ZONE_SERVICES,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            NO_GEOMETRY,
            ZONE_UNSUPPLIED,
            ZONE_UNPLACED,
            ZONE_STANDS_UNDECIDED,
            ZONE_LINE,
        ],
        label: &en_de(
            "Footprint inside a zone",
            "Grundfläche innerhalb einer Zone",
        ),
        help: &en_de(
            "The area of the object's footprint inside a context zone, under every boundary \
             the zone's stated accuracy allows. None of it is inside where it is zero.",
            "Die Fläche der Grundfläche des Objekts innerhalb einer Kontextzone, bei jedem \
             Rand, den die angegebene Genauigkeit der Zone zulässt. Bei null liegt nichts \
             davon innerhalb.",
        ),
    },
    MeasuredDescriptor {
        name: "zone_length",
        parameters: &[
            ZONE_OF_OBJECT[0],
            ZONE_OF_OBJECT[1],
            MeasuredParameter {
                key: "value",
                kind: MeasuredParameterKind::Choice {
                    options: ZONE_LENGTHS,
                },
                required: true,
                default: None,
                help: &en_de(
                    "Which height: `eaves_height`, `ridge_height` or `top_height`, each also `_min` or \
                     `_max`.",
                    "Welche Höhe: `eaves_height`, `ridge_height` oder `top_height`, jede auch mit \
                     `_min` oder `_max`.",
                ),
            },
        ],
        dimension: Some(QuantityDimension::Length),
        services: ZONE_SERVICES,
        exactness: MeasuredExactness::Stated,
        subject: MeasuredSubject::Object,
        not_evaluated: &[ZONE_UNSUPPLIED, ZONE_STANDS_UNDECIDED, ZONE_VALUE_UNREAD],
        label: &en_de("Length a zone states", "Länge einer Zone"),
        help: &en_de(
            "The value a context zone states, such as a zoning area of a zoning plan: as \
             stated (a `null` where the zone states none, never a default), cited as the \
             zone's statement. A height above the terrain: of the eaves, the ridge or the top, \
             required, least or greatest. A height the zone states above another \
             reference is not evaluated, never read as above the terrain.",
            "Der Wert, den eine Kontextzone angibt, etwa eine Baugebietsfläche eines \
             Bebauungsplans: wie angegeben (`null`, wo die Zone keinen angibt, nie ein \
             Vorgabewert), belegt als Angabe der Zone. Eine Höhe über dem Gelände: der Traufe, des Firsts oder der Oberkante, \
             vorgeschrieben, kleinste oder größte. Eine Höhe, die die Zone über einem \
             anderen Bezug angibt, wird nicht ausgewertet, nie als Höhe über dem Gelände \
             gelesen.",
        ),
    },
    MeasuredDescriptor {
        name: "zone_outside_area",
        parameters: &ZONE_OF_OBJECT,
        dimension: Some(QuantityDimension::Area),
        services: ZONE_SERVICES,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            NO_GEOMETRY,
            ZONE_UNSUPPLIED,
            ZONE_UNPLACED,
            ZONE_STANDS_UNDECIDED,
            ZONE_LINE,
        ],
        label: &en_de(
            "Footprint outside a zone",
            "Grundfläche außerhalb einer Zone",
        ),
        help: &en_de(
            "The area of the object's footprint outside a context zone (beyond a building \
             limit, off its parcel), under every boundary the zone's stated accuracy allows: \
             the footprint lies inside where it is zero, and one straddling the boundary \
             within that accuracy is never surely inside.",
            "Die Fläche der Grundfläche des Objekts außerhalb einer Kontextzone (jenseits einer \
             Baugrenze, außerhalb ihres Flurstücks), bei jedem Rand, den die angegebene \
             Genauigkeit der Zone zulässt: bei null liegt die Grundfläche innerhalb, und eine, \
             die den Rand innerhalb dieser Genauigkeit überspannt, liegt nie sicher innerhalb.",
        ),
    },
    MeasuredDescriptor {
        name: "zone_value",
        parameters: &[
            ZONE_OF_OBJECT[0],
            ZONE_OF_OBJECT[1],
            MeasuredParameter {
                key: "value",
                kind: MeasuredParameterKind::Choice {
                    options: ZONE_NUMBERS,
                },
                required: true,
                default: None,
                help: &en_de(
                    "Which number: `coverage_ratio_min`, `coverage_ratio_max`, `floor_area_ratio_min`, \
                     `floor_area_ratio_max`, `storeys`, `storeys_min` or `storeys_max`.",
                    "Welche Zahl: `coverage_ratio_min`, `coverage_ratio_max`, `floor_area_ratio_min`, \
                     `floor_area_ratio_max`, `storeys`, `storeys_min` oder `storeys_max`.",
                ),
            },
        ],
        dimension: None,
        services: ZONE_SERVICES,
        exactness: MeasuredExactness::Stated,
        subject: MeasuredSubject::Object,
        not_evaluated: &[ZONE_UNSUPPLIED, ZONE_STANDS_UNDECIDED, ZONE_VALUE_UNREAD],
        label: &en_de("Number a zone states", "Zahl einer Zone"),
        help: &en_de(
            "The value a context zone states, such as a zoning area of a zoning plan: as \
             stated (a `null` where the zone states none, never a default), cited as the \
             zone's statement. A plain number: the least or greatest coverage ratio (GRZ) or \
             floor area ratio (GFZ), or the full storeys required, least or greatest. \
             Compare a measured GRZ, `zone_inside_area` over `zone_area` of the parcel, \
             with `coverage_ratio_max`.",
            "Der Wert, den eine Kontextzone angibt, etwa eine Baugebietsfläche eines \
             Bebauungsplans: wie angegeben (`null`, wo die Zone keinen angibt, nie ein \
             Vorgabewert), belegt als Angabe der Zone. Eine reine Zahl: die kleinste oder größte Grundflächenzahl (GRZ) oder \
             Geschossflächenzahl (GFZ), oder die vorgeschriebene, kleinste oder größte \
             Zahl der Vollgeschosse. Eine gemessene GRZ, `zone_inside_area` durch \
             `zone_area` des Flurstücks, wird mit `coverage_ratio_max` verglichen.",
        ),
    },
];

/// `zone`: the context zone a value reads.
const ZONE: MeasuredParameter = MeasuredParameter {
    key: "zone",
    kind: MeasuredParameterKind::Text,
    required: true,
    default: None,
    help: &en_de(
        "The id of the context zone, among the zones supplied beside the model (`check \
         --zones`), or `@` a text parameter of the rule naming it.",
        "Die Kennung der Kontextzone unter den neben dem Modell gelieferten Zonen (`check \
         --zones`), oder mit `@` ein Textparameter der Regel, der sie nennt.",
    ),
};

/// `zone` or `stands_in`: the context zone a value of an object reads,
/// named by its id or by the kind of zone the object stands in; exactly
/// one of them.
pub(super) const ZONE_OF_OBJECT: [MeasuredParameter; 2] = [
    MeasuredParameter {
        key: "zone",
        kind: MeasuredParameterKind::Text,
        required: false,
        default: None,
        help: &en_de(
            "The id of the context zone, among the zones supplied beside the model (`check \
             --zones`), or `@` a text parameter of the rule naming it; either it or \
             `stands_in`.",
            "Die Kennung der Kontextzone unter den neben dem Modell gelieferten Zonen (`check \
             --zones`), oder mit `@` ein Textparameter der Regel, der sie nennt; entweder sie \
             oder `stands_in`.",
        ),
    },
    MeasuredParameter {
        key: "stands_in",
        kind: MeasuredParameterKind::Text,
        required: false,
        default: None,
        help: &en_de(
            "In place of `zone`: the kind of the zone the object stands in, such as `parcel`, \
             or `@` a text parameter of the rule naming it. Of the supplied areas of that \
             kind, it is the one the object's footprint surely lies in (by its placement \
             point where it has no footprint of any area); an object that may lie in \
             several, straddles a boundary within its accuracy, or lies in none is not \
             evaluated, never given one.",
            "Anstelle von `zone`: die Art der Zone, in der das Objekt steht, etwa `parcel`, \
             oder mit `@` ein Textparameter der Regel, der sie nennt. Von den gelieferten \
             Flächen dieser Art ist es die, in der die Grundfläche des Objekts sicher liegt \
             (mit seinem Platzierungspunkt, wo es keine Grundfläche mit Fläche hat); ein \
             Objekt, das in mehreren liegen kann, eine Grenze innerhalb ihrer Genauigkeit \
             überschreitet oder in keiner liegt, wird nicht ausgewertet, nie einer \
             zugeordnet.",
        ),
    },
];

/// What leaves a value reading the zone an object stands in not
/// evaluated.
/// What leaves a value a zone states not evaluated.
const ZONE_VALUE_UNREAD: &str = "the zone states the value in a way that is not read (a height \
     above another reference, two different statements of it)";

pub(super) const ZONE_STANDS_UNDECIDED: &str = "by `stands_in`, the object may lie in several \
     zones of the kind, straddles a boundary within its accuracy, lies in none, or a zone of \
     the kind cannot be placed";

/// `elements`: the objects whose footprints a zone's aggregate takes.
const ZONE_ELEMENTS: MeasuredParameter = selected(
    "elements",
    true,
    &en_de(
        "The objects whose footprints are taken: their source kinds, `,`-separated, or `@` a \
         selector parameter of the rule. They must lie in one source.",
        "Die Objekte, deren Grundflächen genommen werden: ihre Quellarten, durch `,` \
         getrennt, oder mit `@` ein Selektorparameter der Regel. Sie müssen in einer Quelle \
         liegen.",
    ),
);

pub(super) const ZONE_SERVICES: &[&str] = &["plan-area", "coordinate-system"];
pub(super) const ZONE_UNSUPPLIED: &str = "no zone of that id was supplied beside the model";
pub(super) const ZONE_UNPLACED: &str = "the zone's coordinates cannot be placed in the model's (another \
     reference system, a map conversion not stated exactly)";
pub(super) const ZONE_LINE: &str = "the zone is a line, which encloses no area";
const ZONE_SOURCES: &str = "the elements lie in several sources";
