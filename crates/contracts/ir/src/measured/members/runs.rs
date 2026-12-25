//! The member list `parallel_runs`: how far other members run side by side
//! with an object, along the axes both follow in space.

use super::super::registry::en_de;
use super::super::{
    MeasuredDescriptor, MeasuredExactness, MeasuredParameter, MeasuredParameterKind,
    MeasuredSubject,
};
use super::{LENGTH, MemberDescriptor, MemberFieldKind, field, guard_kinds, required_length};

pub(super) const RUNS: MemberDescriptor = MemberDescriptor {
    list: MeasuredDescriptor {
        name: "parallel_runs",
        parameters: &[
            MeasuredParameter {
                required: true,
                ..guard_kinds(
                    "with",
                    &en_de(
                        "The other members: their source kinds, or `@` a selector parameter of the \
                         rule. The object itself is never among them.",
                        "Die anderen Bauteile: ihre Quellarten oder mit `@` ein Selektorparameter \
                         der Regel. Das Objekt selbst gehört nie dazu.",
                    ),
                )
            },
            required_length(
                "distance",
                &en_de(
                    "How far apart the two axes may lie and still run side by side.",
                    "Wie weit die beiden Achsen auseinander liegen dürfen, um noch nebeneinander \
                     zu verlaufen.",
                ),
            ),
            MeasuredParameter {
                key: "angle",
                kind: MeasuredParameterKind::Angle { below: 90.0 },
                required: false,
                default: Some("1"),
                help: &en_de(
                    "How far the two directions may turn from parallel, in degrees.",
                    "Wie weit die beiden Richtungen von der Parallelen abweichen dürfen, in Grad.",
                ),
            },
        ],
        dimension: None,
        services: &["member-axis", "type-hierarchy"],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            "the axis the object or another member follows is not known: only swept disks and \
             straight round bars state one",
        ],
        label: &en_de("Parallel runs", "Parallele Verläufe"),
        help: &en_de(
            "Every other member that comes within `distance` of the object, axis to axis, with the \
             length along which the two run side by side in space, whichever way they point: the \
             lap of two reinforcing bars, zero where they only meet end to end or cross. Only the \
             straight stretches of a bent bar count. A member drawn as several bars is listed bar \
             by bar.",
            "Jedes andere Bauteil, das dem Objekt von Achse zu Achse auf `distance` nahekommt, mit \
             der Länge, auf der beide im Raum nebeneinander verlaufen, gleich in welche Richtung \
             sie zeigen: der Übergreifungsstoß zweier Bewehrungsstäbe, null, wo sie nur aneinander \
             enden oder sich kreuzen. Von einem gebogenen Stab zählen nur die geraden Abschnitte. \
             Ein aus mehreren Stäben gezeichnetes Bauteil wird Stab für Stab aufgeführt.",
        ),
    },
    fields: &[
        field(
            "overlap",
            LENGTH,
            &en_de("Overlap", "Übergreifung"),
            &en_de(
                "The length of the object's axis with the other's beside it.",
                "Die Länge der Achse des Objekts, neben der die des anderen verläuft.",
            ),
        ),
        field(
            "axis_distance",
            LENGTH,
            &en_de("Axis distance", "Achsabstand"),
            &en_de(
                "How near the two axes come where they run side by side, or, where they do not, \
                 their straight stretches anywhere.",
                "Wie nah sich die beiden Achsen kommen, wo sie nebeneinander verlaufen, sonst ihre \
                 geraden Abschnitte überhaupt.",
            ),
        ),
        field(
            "clear_distance",
            LENGTH,
            &en_de("Clear distance", "Lichter Abstand"),
            &en_de(
                "The axis distance less the radii of both; `null` where one is not round.",
                "Der Achsabstand abzüglich beider Radien; `null`, wo eines nicht rund ist.",
            ),
        ),
        field(
            "from",
            LENGTH,
            &en_de("Begin", "Beginn"),
            &en_de(
                "Where on the object's axis the overlap begins, from the axis's own beginning; \
                 `null` without one.",
                "Wo auf der Achse des Objekts die Übergreifung beginnt, ab dem Beginn der Achse; \
                 `null` ohne Übergreifung.",
            ),
        ),
        field(
            "to",
            LENGTH,
            &en_de("End", "Ende"),
            &en_de(
                "Where on the object's axis the overlap ends; `null` without one.",
                "Wo auf der Achse des Objekts die Übergreifung endet; `null` ohne Übergreifung.",
            ),
        ),
        field(
            "axis",
            MemberFieldKind::Number { dimension: None },
            &en_de("Axis number", "Nummer der Achse"),
            &en_de(
                "Which of the object's axes it is, from 1: always 1 but for a member drawn as \
                 several bars.",
                "Welche Achse des Objekts es ist, ab 1: immer 1, außer bei einem aus mehreren \
                 Stäben gezeichneten Bauteil.",
            ),
        ),
        field(
            "other",
            MemberFieldKind::Objects,
            &en_de("Other member", "Anderes Bauteil"),
            &en_de("The other member.", "Das andere Bauteil."),
        ),
    ],
};
