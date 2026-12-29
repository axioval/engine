//! Where lightning may strike past the air terminals (#656): the member list
//! `strike_places`.

use super::super::registry::en_de;
use super::super::{
    MeasuredDescriptor, MeasuredExactness, MeasuredParameter, MeasuredParameterKind,
    MeasuredSubject,
};
use super::places::{X, Y, Z};
use super::{AREA, LENGTH, MemberDescriptor, MemberFieldKind, field, guard_kinds};

pub(super) const STRIKE_PLACES: MemberDescriptor = MemberDescriptor {
    list: MeasuredDescriptor {
        name: "strike_places",
        parameters: &[
            guard_kinds(
                "terminals",
                &en_de(
                    "The air terminals: source kinds, or `@` a selector parameter of the rule; none \
                     without it.",
                    "Die Fangeinrichtungen: Quellarten oder mit `@` ein Selektorparameter der \
                     Regel; ohne Angabe keine.",
                ),
            ),
            guard_kinds(
                "others",
                &en_de(
                    "What else a rolling sphere rests against: the parts beside, other buildings.",
                    "Woran die Blitzkugel sonst noch anliegt: benachbarte Teile, andere Gebäude.",
                ),
            ),
            MeasuredParameter {
                key: "radius",
                kind: MeasuredParameterKind::Length { minimum: 0.001 },
                required: false,
                default: None,
                help: &en_de(
                    "The radius of a sphere rolled over everything, in metres. Either this or \
                     `angle`.",
                    "Der Radius der Blitzkugel, die über alles gerollt wird, in Metern. Entweder \
                     dies oder `angle`.",
                ),
            },
            MeasuredParameter {
                key: "angle",
                kind: MeasuredParameterKind::Angle { below: 90.0 },
                required: false,
                default: None,
                help: &en_de(
                    "The protection angle: how far from the vertical a terminal keeps safe what \
                     lies below it, in degrees.",
                    "Der Schutzwinkel: wie weit zur Senkrechten eine Fangeinrichtung schützt, was \
                     unter ihr liegt, in Grad.",
                ),
            },
            MeasuredParameter {
                key: "ground",
                kind: MeasuredParameterKind::Length {
                    minimum: -100_000.0,
                },
                required: false,
                default: None,
                help: &en_de(
                    "The height of the ground in the model, in metres: a sphere rests on it. \
                     Without it there is no ground, and walls are struck down to their feet.",
                    "Die Höhe des Geländes im Modell, in Metern: Die Blitzkugel liegt darauf auf. \
                     Ohne Angabe gibt es keines, und Wände werden bis zum Fuß getroffen.",
                ),
            },
        ],
        dimension: None,
        services: &["proximity", "type-hierarchy"],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            "the object or a selected body has no closed body that can be measured",
            "whether a terminal is selected is undecided",
        ],
        label: &en_de("Places lightning may strike", "Einschlagstellen"),
        help: &en_de(
            "What of the object's surface the air terminals do not protect: each plane face, edge \
             and corner a sphere of the stated radius touches as it is rolled over the building, \
             or each face that lies outside the protection angle of every terminal. None where all \
             of it is protected.",
            "Was von der Oberfläche des Objekts die Fangeinrichtungen nicht schützen: jede ebene \
             Fläche, Kante und Ecke, die eine über das Gebäude gerollte Kugel mit dem angegebenen \
             Radius berührt, oder jede Fläche außerhalb des Schutzwinkels aller Fangeinrichtungen. \
             Keine, wenn alles geschützt ist.",
        ),
    },
    fields: &[
        field(
            "part",
            MemberFieldKind::Text,
            &en_de("Part", "Teil"),
            &en_de(
                "What it is: `face`, `edge` or `corner`; under an angle always a face.",
                "Was es ist: `face` (Fläche), `edge` (Kante) oder `corner` (Ecke); bei einem Winkel \
                 stets eine Fläche.",
            ),
        ),
        field(
            "area",
            AREA,
            &en_de("Area", "Fläche"),
            &en_de(
                "How much of the face is struck; `null` for an edge and a corner.",
                "Wie viel der Fläche getroffen wird; `null` bei Kante und Ecke.",
            ),
        ),
        field(
            "length",
            LENGTH,
            &en_de("Length", "Länge"),
            &en_de(
                "How much of the edge is struck; `null` for a face and a corner.",
                "Wie viel der Kante getroffen wird; `null` bei Fläche und Ecke.",
            ),
        ),
        X,
        Y,
        Z,
    ],
};
