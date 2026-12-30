//! `flight_sides`: what stands along each side of a stair flight, or of each
//! run of a ramp.

use super::super::registry::en_de;
use super::super::{
    MeasuredDescriptor, MeasuredExactness, MeasuredParameter, MeasuredParameterKind,
    MeasuredSubject,
};
use super::places::{END_X, END_Y, END_Z, KEY, PLACE_LENGTH, START_X, START_Y, START_Z};
use super::{
    LENGTH, MemberDescriptor, MemberFieldKind, RATIO, TRUTH, WALKING_LINE_OFFSET, field,
    required_length,
};

const PARAMETERS: &[MeasuredParameter] = &[
    MeasuredParameter {
        key: "barriers",
        kind: MeasuredParameterKind::Objects,
        required: true,
        default: None,
        help: &en_de(
            "The objects that may be barriers, such as railings and walls: their source kinds, \
             `,`-separated, or `@` a selector parameter of the rule, whose undecided objects \
             leave the search refused.",
            "Die Objekte, die Absturzsicherungen sein können, etwa Geländer und Wände: ihre \
             Quellarten, durch `,` getrennt, oder mit `@` ein Selektorparameter der Regel, \
             dessen unentschiedene Objekte die Suche ablehnen lassen.",
        ),
    },
    MeasuredParameter {
        key: "landings",
        kind: MeasuredParameterKind::Objects,
        required: false,
        default: None,
        help: &en_de(
            "The objects that may be floors below, as `barriers` names them; any without it.",
            "Die Objekte, die Böden darunter sein können, benannt wie bei `barriers`; ohne \
             Angabe jede.",
        ),
    },
    required_length(
        "barrier_gap",
        &en_de(
            "The widest gap between barriers that still guards the side.",
            "Die größte Lücke zwischen Absturzsicherungen, die die Seite noch sichert.",
        ),
    ),
    required_length(
        "platform_gap",
        &en_de(
            "How far beside the side a barrier may stand.",
            "Wie weit neben der Seite eine Absturzsicherung stehen darf.",
        ),
    ),
    required_length(
        "landing_gap",
        &en_de(
            "How far beside the side a floor below may begin.",
            "Wie weit neben der Seite ein Boden darunter beginnen darf.",
        ),
    ),
    required_length(
        "landing_width",
        &en_de(
            "How wide a floor below must be to stand on.",
            "Wie breit ein Boden darunter sein muss, um darauf zu stehen.",
        ),
    ),
    MeasuredParameter {
        key: "barrier_opening",
        kind: MeasuredParameterKind::Length { minimum: 0.0 },
        required: false,
        default: Some("1.5"),
        help: &en_de(
            "The widest opening below or within a barrier, upwards from the pitch line: what \
             stands above a wider one is none, such as the flight above.",
            "Die größte Öffnung unter oder in einer Absturzsicherung, von der Steigungslinie \
             aufwärts: was über einer größeren steht, ist keine, etwa der Lauf darüber.",
        ),
    },
    MeasuredParameter {
        key: "of",
        kind: MeasuredParameterKind::Choice {
            options: &["flight", "ramp"],
        },
        required: false,
        default: Some("flight"),
        help: &en_de(
            "Whether the object is a stair flight or a ramp, measured in its runs.",
            "Ob das Objekt ein Treppenlauf oder eine Rampe ist, in ihren Läufen gemessen.",
        ),
    },
    WALKING_LINE_OFFSET,
];

pub(super) const FLIGHT_SIDES: MemberDescriptor = MemberDescriptor {
    list: MeasuredDescriptor {
        name: "flight_sides",
        parameters: PARAMETERS,
        dimension: None,
        services: &["walking-surface", "guard", "type-hierarchy"],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            "where the sides run is not known: a tread or run fills no rectangle, or a winding \
             flight's nosing is not measured",
            "the walking-surface service cannot measure the flight or ramp",
            "the guard service cannot measure what stands along the sides",
        ],
        label: &en_de("Sides of a flight", "Seiten eines Laufs"),
        help: &en_de(
            "The two sides of a stair flight, or of each run of a ramp, each with what guards \
             it: the height above the pitch line its barriers reach along all of it, the share \
             they reach along at all, and the fall beside it. A side runs through the ends of \
             the nosings, from the first to the floor a straight flight leads to, or to the \
             last nosing of a turning one; one without a length, at a newel, is left out.",
            "Die beiden Seiten eines Treppenlaufs oder jedes Laufs einer Rampe, jede mit dem, \
             was sie sichert: die Höhe über der Steigungslinie, die ihre Absturzsicherungen \
             entlang der ganzen Seite erreichen, der Anteil, den sie überhaupt erreichen, und \
             die Fallhöhe daneben. Eine Seite verläuft durch die Enden der Stufenvorderkanten, \
             von der ersten bis zum Boden, auf den ein gerader Lauf führt, oder bis zur letzten \
             eines gewendelten; eine ohne Länge, an einer Spindel, fehlt.",
        ),
    },
    fields: &[
        field(
            "run",
            RATIO,
            &en_de("Run", "Lauf"),
            &en_de(
                "The run of a ramp the side belongs to, counted from 1; 1 on a flight.",
                "Der Lauf einer Rampe, zu dem die Seite gehört, ab 1 gezählt; 1 bei einer \
                 Treppe.",
            ),
        ),
        field(
            "left",
            TRUTH,
            &en_de("Left side", "Linke Seite"),
            &en_de(
                "Whether it is the left side, seen climbing; the right one otherwise.",
                "Ob es die linke Seite ist, steigend gesehen; sonst die rechte.",
            ),
        ),
        field(
            "guarded_height",
            LENGTH,
            &en_de("Guarded height", "Gesicherte Höhe"),
            &en_de(
                "The greatest height above the pitch line such that barriers at least that \
                 tall run along the whole side; `null` when barriers never do.",
                "Die größte Höhe über der Steigungslinie, bei der mindestens so hohe \
                 Absturzsicherungen entlang der ganzen Seite verlaufen; `null`, wenn sie es \
                 nie tun.",
            ),
        ),
        field(
            "barrier_share",
            RATIO,
            &en_de("Barrier share", "Anteil mit Absturzsicherung"),
            &en_de(
                "The share of the side barriers run along, whatever their height.",
                "Der Anteil der Seite, an dem Absturzsicherungen verlaufen, gleich welcher \
                 Höhe.",
            ),
        ),
        field(
            "tallest_barrier",
            LENGTH,
            &en_de("Tallest barrier", "Höchste Absturzsicherung"),
            &en_de(
                "The height above the pitch line of the tallest barrier beside it; `null` \
                 with none.",
                "Die Höhe der höchsten Absturzsicherung daneben über der Steigungslinie; \
                 `null` ohne.",
            ),
        ),
        field(
            "tallest",
            MemberFieldKind::Objects,
            &en_de(
                "Tallest barrier object",
                "Objekt der höchsten Absturzsicherung",
            ),
            &en_de(
                "The tallest barrier beside it; none without one.",
                "Die höchste Absturzsicherung daneben; keine ohne eine.",
            ),
        ),
        field(
            "partial_height",
            LENGTH,
            &en_de("Height along a part", "Höhe entlang eines Teils"),
            &en_de(
                "The height of the tallest barrier along part of the side at all; `null` \
                 with none.",
                "Die Höhe der höchsten Absturzsicherung, die an einem Teil der Seite verläuft; \
                 `null` ohne.",
            ),
        ),
        field(
            "landing_fall",
            LENGTH,
            &en_de("Fall beside it", "Fallhöhe daneben"),
            &en_de(
                "The greatest fall from the pitch line onto the floors below, wide enough and \
                 near enough; `null` where they do not lie along the whole side.",
                "Die größte Fallhöhe von der Steigungslinie auf die Böden darunter, die breit \
                 und nah genug sind; `null`, wo sie nicht entlang der ganzen Seite liegen.",
            ),
        ),
        START_X,
        START_Y,
        START_Z,
        END_X,
        END_Y,
        END_Z,
        PLACE_LENGTH,
        KEY,
    ],
};
