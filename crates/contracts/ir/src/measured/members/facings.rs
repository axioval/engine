//! How far apart two bodies stand where they face each other (#649): the member
//! list `facing_gaps`.

use super::super::registry::en_de;
use super::super::{
    MeasuredDescriptor, MeasuredExactness, MeasuredParameter, MeasuredParameterKind,
    MeasuredSubject,
};
use super::{AREA, LENGTH, MemberDescriptor, MemberFieldKind, field, guard_kinds};

pub(super) const FACING_GAPS: MemberDescriptor = MemberDescriptor {
    list: MeasuredDescriptor {
        name: "facing_gaps",
        parameters: &[
            MeasuredParameter {
                required: true,
                ..guard_kinds(
                    "to",
                    &en_de(
                        "What the object faces: source kinds, or `@` a selector parameter of the \
                         rule. The object itself is none.",
                        "Was dem Objekt gegenübersteht: Quellarten oder mit `@` ein \
                         Selektorparameter der Regel. Das Objekt selbst zählt nicht.",
                    ),
                )
            },
            MeasuredParameter {
                key: "reach",
                kind: MeasuredParameterKind::Length { minimum: 0.0001 },
                required: true,
                default: None,
                help: &en_de(
                    "The widest gap looked across, in metres.",
                    "Die größte Fuge, über die hinweg gesucht wird, in Metern.",
                ),
            },
            MeasuredParameter {
                key: "from",
                kind: MeasuredParameterKind::Length { minimum: 0.0 },
                required: false,
                default: Some("0"),
                help: &en_de(
                    "Only where the gap is at least this wide, in metres: how much of a joint is \
                     wider than allowed.",
                    "Nur wo die Fuge mindestens so breit ist, in Metern: wie viel einer Fuge \
                     breiter ist als erlaubt.",
                ),
            },
        ],
        dimension: None,
        services: &["proximity"],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            "the object, or something named within reach, has no closed body that can be measured",
            "whether something within reach is selected is undecided",
        ],
        label: &en_de("Gaps between facing faces", "Fugen zwischen Gegenflächen"),
        help: &en_de(
            "For each plane face of the object and each other body it faces within `reach`: how \
             far apart the two stand, square to the face, at the narrowest and at the widest \
             place, whatever way the face looks. Of a curved face, one member for each of its \
             chords.",
            "Zu jeder ebenen Fläche des Objekts und jedem anderen Körper, dem sie innerhalb von \
             `reach` gegenübersteht: wie weit beide rechtwinklig zur Fläche auseinanderstehen, \
             an der engsten und an der weitesten Stelle, gleich wohin die Fläche weist. Bei \
             gekrümmten Flächen ein Element je Sehne.",
        ),
    },
    fields: &[
        field(
            "other",
            MemberFieldKind::Objects,
            &en_de("Other", "Gegenüber"),
            &en_de("The body faced.", "Der gegenüberstehende Körper."),
        ),
        field(
            "least",
            LENGTH,
            &en_de("Least gap", "Kleinste Fuge"),
            &en_de(
                "The gap at the narrowest place.",
                "Die Fuge an der engsten Stelle.",
            ),
        ),
        field(
            "greatest",
            LENGTH,
            &en_de("Greatest gap", "Größte Fuge"),
            &en_de(
                "The gap at the widest place, the one `x`, `y` and `z` tell.",
                "Die Fuge an der weitesten Stelle, die `x`, `y` und `z` nennen.",
            ),
        ),
        field(
            "length",
            LENGTH,
            &en_de("Length", "Länge"),
            &en_de(
                "How long the two face each other: the longer side of the rectangle about that \
                 part of the face.",
                "Über welche Länge sich beide gegenüberstehen: die längere Seite des Rechtecks \
                 um diesen Teil der Fläche.",
            ),
        ),
        field(
            "area",
            AREA,
            &en_de("Area", "Fläche"),
            &en_de(
                "How much of the face faces the other.",
                "Wie viel der Fläche der anderen gegenübersteht.",
            ),
        ),
        super::places::X,
        super::places::Y,
        super::places::Z,
    ],
};
