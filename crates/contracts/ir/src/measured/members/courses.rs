//! What runs along a line: the bends of a swept body (#657), and the line
//! `line_spacing` places members along (#636).

use super::super::registry::en_de;
use super::super::{
    LocalizedText, MeasuredDescriptor, MeasuredExactness, MeasuredParameter, MeasuredParameterKind,
    MeasuredSubject,
};
use super::places::{X, Y, Z};
use super::{LENGTH, MemberDescriptor, MemberField, MemberFieldKind, RATIO, field};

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
