//! What runs along a line: the bends of a swept body (#657), and the line
//! `line_spacing` places members along (#636).

use super::super::registry::en_de;
use super::super::{
    LocalizedText, MeasuredDescriptor, MeasuredExactness, MeasuredParameter, MeasuredParameterKind,
    MeasuredSubject,
};
use super::places::{END_X, END_Y, END_Z, START_X, START_Y, START_Z, X, Y, Z};
use super::{LENGTH, MemberDescriptor, MemberField, MemberFieldKind, RATIO, field, guard_kinds};

/// The line members are placed along, where it is no direction of the model.
pub(super) const ALONG: MeasuredParameter = MeasuredParameter {
    key: "along",
    kind: MeasuredParameterKind::Choice {
        options: &["own_x", "own_y", "own_z", "long", "outline", "axis"],
    },
    required: false,
    default: None,
    help: &en_de(
        "The line, instead of `direction`: an axis of the object's own placement (`own_x`, \
         `own_y`, `own_z`), the longer side of the rectangle about its footprint (`long`), the \
         outline of its footprint all round (`outline`), or the axis it is swept along with its \
         bends (`axis`).",
        "Die Linie anstelle von `direction`: eine Achse der eigenen Platzierung des Objekts \
         (`own_x`, `own_y`, `own_z`), die längere Seite des Rechtecks um seinen Grundriss \
         (`long`), der Umriss seines Grundrisses ringsum (`outline`) oder die Achse, entlang der \
         es gezogen ist, mit ihren Bögen (`axis`).",
    ),
};

/// Members that stand side by side count as one.
pub(super) const TOGETHER: MeasuredParameter = MeasuredParameter {
    key: "together",
    kind: MeasuredParameterKind::Length { minimum: 0.0 },
    required: false,
    default: None,
    help: &en_de(
        "Members no farther apart along the line than this, in metres, are one row: the bolts of \
         a plate beside one another. Without it each counts by itself, and of two at one station \
         neither comes first.",
        "Glieder, die entlang der Linie nicht weiter als dieses Maß in Metern auseinanderliegen, \
         sind eine Reihe: die nebeneinanderliegenden Schrauben eines Blechs. Ohne Angabe zählt \
         jedes für sich, und von zweien an einer Station kommt keines zuerst.",
    ),
};

const ANGLE: MemberFieldKind = MemberFieldKind::Number {
    dimension: Some(crate::QuantityDimension::PlaneAngle),
};

const fn metres(
    name: &'static str,
    label: &'static [LocalizedText],
    help: &'static [LocalizedText],
) -> MemberField {
    field(name, LENGTH, label, help)
}

pub(super) const BENDS: MemberDescriptor = MemberDescriptor {
    list: MeasuredDescriptor {
        name: "bends",
        parameters: &[],
        dimension: None,
        services: &["member-axis"],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            "the body is not swept along a line, or its line cannot be read",
            "the bend is no arc of a circle (its radii)",
        ],
        label: &en_de("Bends", "Bögen"),
        help: &en_de(
            "Every bend of a pipe, a cable or a bar along the axis it is swept along, in order: \
             its radius, the angle it turns by and how long the body runs straight before and \
             after it. A corner is a bend of radius zero; a straight body has none.",
            "Jeder Bogen eines Rohrs, eines Kabels oder eines Stabs entlang der Achse, entlang \
             der er gezogen ist, der Reihe nach: sein Radius, der Winkel, um den er abbiegt, und \
             wie lang der Körper davor und danach gerade verläuft. Eine Ecke ist ein Bogen mit \
             dem Radius null; ein gerader Körper hat keinen.",
        ),
    },
    fields: &[
        field(
            "index",
            RATIO,
            &en_de("Index", "Nummer"),
            &en_de(
                "Its place along the axis, from 1.",
                "Sein Platz entlang der Achse, ab 1.",
            ),
        ),
        field(
            "axis",
            RATIO,
            &en_de("Axis", "Achse"),
            &en_de(
                "Which of the object's axes it is on, from 1: a layer of bars drawn as one object \
                 has several.",
                "Auf welcher der Achsen des Objekts er liegt, ab 1: Eine als ein Objekt \
                 gezeichnete Lage von Stäben hat mehrere.",
            ),
        ),
        metres(
            "radius",
            &en_de("Radius", "Radius"),
            &en_de(
                "The radius of the axis; zero at a corner.",
                "Der Radius der Achse; null an einer Ecke.",
            ),
        ),
        metres(
            "inside_radius",
            &en_de("Radius inside", "Innerer Radius"),
            &en_de(
                "The radius on the inside of the bend: that of the axis less that of the round \
                 section, and no less than zero. A bar is bent round a mandrel of twice this.",
                "Der Radius auf der Innenseite des Bogens: der der Achse abzüglich dessen des \
                 runden Querschnitts, mindestens null. Ein Stab wird um eine Biegerolle mit dem \
                 doppelten Maß gebogen.",
            ),
        ),
        metres(
            "section_radius",
            &en_de("Radius of the section", "Radius des Querschnitts"),
            &en_de(
                "The radius of the body's round section; `null` where it has another.",
                "Der Radius des runden Querschnitts des Körpers; `null`, wo er einen anderen hat.",
            ),
        ),
        field(
            "angle",
            ANGLE,
            &en_de("Angle", "Winkel"),
            &en_de(
                "By how much the axis turns in it.",
                "Um wie viel die Achse darin abbiegt.",
            ),
        ),
        metres(
            "length",
            &en_de("Length", "Länge"),
            &en_de(
                "How long the bend is along the axis.",
                "Wie lang der Bogen entlang der Achse ist.",
            ),
        ),
        metres(
            "station",
            &en_de("Station", "Station"),
            &en_de(
                "Where it begins, along the axis from the body's beginning.",
                "Wo er beginnt, entlang der Achse ab dem Anfang des Körpers.",
            ),
        ),
        metres(
            "before",
            &en_de("Straight before", "Gerade davor"),
            &en_de(
                "How long the body runs straight before it.",
                "Wie lang der Körper davor gerade verläuft.",
            ),
        ),
        metres(
            "after",
            &en_de("Straight after", "Gerade danach"),
            &en_de(
                "How long the body runs straight after it.",
                "Wie lang der Körper danach gerade verläuft.",
            ),
        ),
        X,
        Y,
        Z,
    ],
};

pub(super) const EMBEDDED: MemberDescriptor = MemberDescriptor {
    list: MeasuredDescriptor {
        name: "embedded_stretches",
        parameters: &[MeasuredParameter {
            required: true,
            ..guard_kinds(
                "in",
                &en_de(
                    "The objects the member may run in, such as walls, beams or a ground layer: \
                     source kinds, or `@` a selector parameter of the rule.",
                    "Die Objekte, in denen das Bauteil verlaufen kann, etwa Wände, Balken oder \
                     eine Bodenschicht: Quellarten oder mit `@` ein Selektorparameter der Regel.",
                ),
            )
        }],
        dimension: None,
        services: &["member-axis", "proximity", "type-hierarchy"],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            "the body is not swept along a line, or its line cannot be read",
            "a body of the others the member may run in is not measured",
            "the member runs along the very surface of another (`inside`)",
        ],
        label: &en_de("Embedded stretches", "Eingebettete Abschnitte"),
        help: &en_de(
            "For every other object the member's axis runs through, each stretch of the axis \
             inside it and each outside, in order: how long it is, where it begins and ends and \
             how far it reaches away from the object. A bar bent in it counts along its axis. \
             Objects the axis does not enter have no stretches.",
            "Für jedes andere Objekt, durch das die Achse des Bauteils verläuft, jeder Abschnitt \
             der Achse darin und jeder außerhalb, der Reihe nach: wie lang er ist, wo er beginnt \
             und endet und wie weit er vom Objekt weg reicht. Ein darin gebogener Stab zählt \
             entlang seiner Achse. Objekte, in die die Achse nicht eintritt, haben keine \
             Abschnitte.",
        ),
    },
    fields: &[
        field(
            "other",
            MemberFieldKind::Objects,
            &en_de("Other object", "Anderes Objekt"),
            &en_de(
                "The object it runs in or beside.",
                "Das Objekt, in dem oder neben dem er verläuft.",
            ),
        ),
        field(
            "inside",
            MemberFieldKind::Truth,
            &en_de("Inside", "Darin"),
            &en_de(
                "Whether it runs inside the object.",
                "Ob er in dem Objekt verläuft.",
            ),
        ),
        field(
            "axis",
            RATIO,
            &en_de("Axis", "Achse"),
            &en_de(
                "Which of the member's axes it is on, from 1.",
                "Auf welcher der Achsen des Bauteils er liegt, ab 1.",
            ),
        ),
        metres(
            "length",
            &en_de("Length", "Länge"),
            &en_de(
                "How long it is, along the axis.",
                "Wie lang er ist, entlang der Achse.",
            ),
        ),
        metres(
            "before",
            &en_de("Before", "Davor"),
            &en_de(
                "How far along the axis it begins.",
                "Wie weit entlang der Achse er beginnt.",
            ),
        ),
        metres(
            "after",
            &en_de("After", "Danach"),
            &en_de(
                "How far the axis runs on beyond it.",
                "Wie weit die Achse danach weiterläuft.",
            ),
        ),
        metres(
            "reach",
            &en_de("Reach", "Reichweite"),
            &en_de(
                "How far the farther of its ends lies from the object's surface: how far a pipe \
                 reaches out square to an oblique wall, or how deep the tip of a bar lies.",
                "Wie weit das fernere seiner Enden von der Oberfläche des Objekts liegt: wie weit \
                 ein Rohr rechtwinklig aus einer schrägen Wand ragt oder wie tief die Spitze \
                 eines Stabs liegt.",
            ),
        ),
        field(
            "first",
            MemberFieldKind::Truth,
            &en_de("First", "Erster"),
            &en_de(
                "Whether the member begins with it.",
                "Ob das Bauteil mit ihm beginnt.",
            ),
        ),
        field(
            "last",
            MemberFieldKind::Truth,
            &en_de("Last", "Letzter"),
            &en_de(
                "Whether the member ends with it. A stretch inside that is neither passes through.",
                "Ob das Bauteil mit ihm endet. Ein Abschnitt darin, der weder das eine noch das \
                 andere ist, geht hindurch.",
            ),
        ),
        START_X,
        START_Y,
        START_Z,
        END_X,
        END_Y,
        END_Z,
    ],
};
