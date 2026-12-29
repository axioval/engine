//! The ends of a long member and what each meets (#655): the member list
//! `member_ends`.

use super::super::registry::en_de;
use super::super::{
    MeasuredDescriptor, MeasuredExactness, MeasuredParameter, MeasuredParameterKind,
    MeasuredSubject,
};
use super::places::{X, Y, Z};
use super::{ANGLE, LENGTH, MemberDescriptor, MemberFieldKind, RATIO, TRUTH, field, guard_kinds};

pub(super) const MEMBER_ENDS: MemberDescriptor = MemberDescriptor {
    list: MeasuredDescriptor {
        name: "member_ends",
        parameters: &[
            MeasuredParameter {
                required: true,
                ..guard_kinds(
                    "with",
                    &en_de(
                        "What an end may meet: source kinds, or `@` a selector parameter of the \
                         rule. The member itself is none.",
                        "Worauf ein Ende treffen kann: Quellarten oder mit `@` ein \
                         Selektorparameter der Regel. Das Bauteil selbst zählt nicht.",
                    ),
                )
            },
            MeasuredParameter {
                key: "along",
                kind: MeasuredParameterKind::Choice {
                    options: &["long", "axis"],
                },
                required: false,
                default: Some("long"),
                help: &en_de(
                    "What the member runs along: `long`, the longer side of its footprint, as of \
                     a wall, or `axis`, the line its section is swept along, as of a column, a \
                     sloping beam or a bent rail.",
                    "Woran entlang das Bauteil verläuft: `long`, die längere Seite des \
                     Grundrisses, wie bei einer Wand, oder `axis`, die Linie, an der sein \
                     Querschnitt geführt ist, wie bei einer Stütze, einem geneigten Träger oder \
                     einem gebogenen Holm.",
                ),
            },
            MeasuredParameter {
                key: "reach",
                kind: MeasuredParameterKind::Length { minimum: 0.001 },
                required: false,
                default: Some("0.5"),
                help: &en_de(
                    "How far from an end is looked for them, in metres.",
                    "Wie weit von einem Ende danach gesucht wird, in Metern.",
                ),
            },
        ],
        dimension: None,
        services: &["member-axis", "plan-span", "proximity", "vertical-extent"],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            "the object has no such line: its footprint is about as wide as long, or no section is swept along one",
            "the object, or something named near an end, has no body that can be measured",
            "whether something near an end is selected is undecided",
        ],
        label: &en_de("Ends of a member", "Enden eines Bauteils"),
        help: &en_de(
            "Both ends of a wall, a beam, a barrier or a pipe: where each lies, which way it \
             points and what it meets straight on and beside it.",
            "Beide Enden einer Wand, eines Trägers, einer Schutzeinrichtung oder eines Rohrs: wo \
             jedes liegt, wohin es weist und worauf es geradeaus und seitlich trifft.",
        ),
    },
    fields: &[
        field(
            "end",
            RATIO,
            &en_de("End", "Ende"),
            &en_de("Which end, 1 or 2.", "Welches Ende, 1 oder 2."),
        ),
        field(
            "ahead",
            MemberFieldKind::Objects,
            &en_de("Ahead", "Geradeaus"),
            &en_de(
                "The nearest object beyond the end, the one it stands against or in; empty where \
                 none is within `reach`.",
                "Das nächste Objekt jenseits des Endes, an oder in dem es steht; leer, wenn \
                 keines in `reach` liegt.",
            ),
        ),
        field(
            "ahead_gap",
            LENGTH,
            &en_de("Gap ahead", "Lücke geradeaus"),
            &en_de(
                "How far that is from the end's face; zero where it touches or stands in it.",
                "Wie weit es von der Stirnfläche entfernt ist; null, wo es berührt oder darin \
                 steht.",
            ),
        ),
        field(
            "beside",
            MemberFieldKind::Objects,
            &en_de("Beside", "Seitlich"),
            &en_de(
                "The nearest object beside the last stretch of the member, as long as it is \
                 thick: a wall ending on it, a bracket under it.",
                "Das nächste Objekt neben dem letzten Abschnitt des Bauteils, so lang wie es dick \
                 ist: eine Wand, die dort endet, eine Konsole darunter.",
            ),
        ),
        field(
            "beside_gap",
            LENGTH,
            &en_de("Gap beside", "Lücke seitlich"),
            &en_de(
                "How far that is from the member's sides there.",
                "Wie weit es dort von den Seiten des Bauteils entfernt ist.",
            ),
        ),
        field(
            "free",
            TRUTH,
            &en_de("Free", "Frei"),
            &en_de(
                "Whether nothing named lies within `reach` of the end.",
                "Ob nichts Genanntes in `reach` um das Ende liegt.",
            ),
        ),
        field(
            "slope",
            ANGLE,
            &en_de("Slope", "Neigung"),
            &en_de(
                "The angle the end points up by, negative down.",
                "Der Winkel, um den das Ende nach oben weist, negativ nach unten.",
            ),
        ),
        X,
        Y,
        Z,
    ],
};
