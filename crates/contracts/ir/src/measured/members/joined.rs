//! What several objects measure as one, and where a plan or a body centres
//! (#647, #652): the member list `joined_outline` and the values `centroid`
//! and `centre_distance`.

use super::super::registry::en_de;
use super::super::{
    MeasuredDescriptor, MeasuredExactness, MeasuredParameter, MeasuredParameterKind,
    MeasuredSubject,
};
use super::{AREA, LENGTH, MemberDescriptor, RATIO, field, guard_kinds};

pub(in super::super) const CENTROID: MeasuredDescriptor = MeasuredDescriptor {
    name: "centroid",
    parameters: &[
        MeasuredParameter {
            key: "axis",
            kind: MeasuredParameterKind::Choice {
                options: &["x", "y", "z"],
            },
            required: true,
            default: None,
            help: &en_de(
                "Which of its coordinates in the model; `z` of a body only.",
                "Welche seiner Koordinaten im Modell; `z` nur bei einem Körper.",
            ),
        },
        MeasuredParameter {
            key: "of",
            kind: MeasuredParameterKind::Choice {
                options: &["footprint", "body"],
            },
            required: false,
            default: Some("footprint"),
            help: &en_de(
                "`footprint`: the centre of the area it covers in plan; `body`: that of the \
                 volume it encloses, its centre of gravity if it is of one material.",
                "`footprint`: der Schwerpunkt der Fläche im Grundriss; `body`: der des \
                 umschlossenen Volumens, bei nur einem Material sein Massenschwerpunkt.",
            ),
        },
    ],
    dimension: Some(crate::QuantityDimension::Length),
    services: &["plan-span", "proximity"],
    exactness: MeasuredExactness::Measured,
    subject: MeasuredSubject::Object,
    not_evaluated: &[
        "the object has no footprint, or its body is not closed",
        "its area or volume is too uncertain to have a centre",
    ],
    label: &en_de("Centroid", "Schwerpunkt"),
    help: &en_de(
        "A coordinate of the centre of the object's footprint or body, which its placement's \
         origin (`x`, `y`, `z`) need not be.",
        "Eine Koordinate des Schwerpunkts von Grundriss oder Körper, der nicht der Ursprung \
         der Platzierung (`x`, `y`, `z`) sein muss.",
    ),
};

pub(in super::super) const CENTRE_DISTANCE: MeasuredDescriptor = MeasuredDescriptor {
    name: "centre_distance",
    parameters: &[
        MeasuredParameter {
            required: true,
            ..guard_kinds(
                "to",
                &en_de(
                    "What it is measured to: source kinds, `@` a selector parameter of the rule, \
                     or `@anchor`.",
                    "Wohin gemessen wird: Quellarten, mit `@` ein Selektorparameter der Regel \
                     oder `@anchor`.",
                ),
            )
        },
        MeasuredParameter {
            key: "mode",
            kind: MeasuredParameterKind::Choice {
                options: &["nearest", "farthest"],
            },
            required: false,
            default: Some("nearest"),
            help: &en_de(
                "The nearest or the farthest of them.",
                "Das nächste oder das fernste davon.",
            ),
        },
    ],
    dimension: Some(crate::QuantityDimension::Length),
    services: &["plan-span", "type-hierarchy"],
    exactness: MeasuredExactness::Measured,
    subject: MeasuredSubject::Object,
    not_evaluated: &[
        "a footprint cannot be measured",
        "nothing is surely selected to measure to",
    ],
    label: &en_de("Distance between centres", "Schwerpunktabstand"),
    help: &en_de(
        "How far the centre of the object's footprint lies in plan from that of the nearest \
         (or farthest) other: how far a column stands off the middle of its footing. `null` \
         where there is no other.",
        "Wie weit der Schwerpunkt des Grundrisses im Grundriss von dem des nächsten (oder \
         fernsten) anderen entfernt liegt: wie weit eine Stütze neben der Mitte ihres \
         Fundaments steht. `null`, wenn es kein anderes gibt.",
    ),
};

pub(super) const JOINED_OUTLINE: MemberDescriptor = MemberDescriptor {
    list: MeasuredDescriptor {
        name: "joined_outline",
        parameters: &[
            guard_kinds(
                "of",
                &en_de(
                    "What is taken together: source kinds, or `@` a selector parameter of the \
                     rule; with `path`, only those it reaches.",
                    "Was zusammengenommen wird: Quellarten oder mit `@` ein Selektorparameter \
                     der Regel; mit `path` nur, was davon erreicht wird.",
                ),
            ),
            MeasuredParameter {
                key: "path",
                kind: MeasuredParameterKind::Path,
                required: false,
                default: None,
                help: &en_de(
                    "The relationship steps from the object to what is taken together.",
                    "Die Beziehungsschritte vom Objekt zu dem, was zusammengenommen wird.",
                ),
            },
        ],
        dimension: None,
        services: &["plan-area", "vertical-extent", "relationship-selection"],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            "one of them has no footprint",
            "none is surely among them, or more than six may be",
        ],
        label: &en_de("Joined outline", "Gemeinsamer Umriss"),
        help: &en_de(
            "What several objects measure as one, as one member: those of `of`, those `path` \
             reaches, or without either the members of a derived group and any other object \
             alone. A row of houses has one length, a fire section of several rooms one width.",
            "Was mehrere Objekte zusammen messen, als ein Element: die mit `of` genannten, die \
             über `path` erreichten oder ohne beides die Glieder einer abgeleiteten Gruppe, \
             sonst das Objekt allein. Eine Hausreihe hat eine Länge, ein Brandabschnitt aus \
             mehreren Räumen eine Breite.",
        ),
    },
    fields: &[
        field(
            "length",
            LENGTH,
            &en_de("Length", "Länge"),
            &en_de(
                "The longer side of the enclosing rectangle of least area, at any angle.",
                "Die längere Seite des kleinsten umschließenden Rechtecks, in beliebiger Lage.",
            ),
        ),
        field(
            "width",
            LENGTH,
            &en_de("Width", "Breite"),
            &en_de("Its shorter side.", "Seine kürzere Seite."),
        ),
        field(
            "diagonal",
            LENGTH,
            &en_de("Diagonal", "Diagonale"),
            &en_de(
                "The longest distance between two points of the outline.",
                "Der größte Abstand zweier Punkte des Umrisses.",
            ),
        ),
        field(
            "perimeter",
            LENGTH,
            &en_de("Perimeter", "Umfang"),
            &en_de(
                "The length of the outline all round, courtyards left out.",
                "Die Länge des Umrisses, ohne Innenhöfe.",
            ),
        ),
        field(
            "outer_area",
            AREA,
            &en_de("Outer area", "Umrissfläche"),
            &en_de(
                "The area within the outline, courtyards and other holes filled.",
                "Die Fläche innerhalb des Umrisses, Innenhöfe und andere Löcher gefüllt.",
            ),
        ),
        field(
            "convex_area",
            AREA,
            &en_de("Convex area", "Konvexe Fläche"),
            &en_de(
                "The area of the convex outline, every pocket and the room between separate \
                 parts filled.",
                "Die Fläche der konvexen Hülle, jeder Rücksprung und der Raum zwischen \
                 getrennten Teilen gefüllt.",
            ),
        ),
        field(
            "pieces",
            RATIO,
            &en_de("Pieces", "Teile"),
            &en_de(
                "How many parts do not touch; an interval where two may.",
                "Wie viele Teile sich nicht berühren; ein Intervall, wo zwei es vielleicht tun.",
            ),
        ),
        field(
            "bottom",
            LENGTH,
            &en_de("Bottom", "Unterkante"),
            &en_de(
                "The least height of any.",
                "Die geringste Höhenlage von allen.",
            ),
        ),
        field(
            "top",
            LENGTH,
            &en_de("Top", "Oberkante"),
            &en_de(
                "The greatest height of any.",
                "Die größte Höhenlage von allen.",
            ),
        ),
        field(
            "height",
            LENGTH,
            &en_de("Height", "Höhe"),
            &en_de("From `bottom` to `top`.", "Von `bottom` bis `top`."),
        ),
    ],
};
