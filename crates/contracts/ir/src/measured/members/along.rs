//! The member list `alignment_distances`: how far other objects lie ahead of
//! or behind an object along an alignment.

use super::super::registry::{ALIGNMENT, ALIGNMENT_PATH, en_de};
use super::super::{MeasuredDescriptor, MeasuredExactness, MeasuredParameter, MeasuredSubject};
use super::{LENGTH, MemberDescriptor, MemberFieldKind, field, guard_kinds};

pub(super) const DISTANCES: MemberDescriptor = MemberDescriptor {
    list: MeasuredDescriptor {
        name: "alignment_distances",
        parameters: &[
            ALIGNMENT,
            ALIGNMENT_PATH,
            MeasuredParameter {
                required: true,
                ..guard_kinds(
                    "to",
                    &en_de(
                        "The other objects: their source kinds, or `@` a selector parameter of the \
                         rule. The object itself is never among them.",
                        "Die anderen Objekte: ihre Quellarten oder mit `@` ein Selektorparameter \
                         der Regel. Das Objekt selbst gehört nie dazu.",
                    ),
                )
            },
        ],
        dimension: None,
        services: &["alignment", "type-hierarchy", "relationship-selection"],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            "the alignment cannot be read as a centreline, or not exactly one is selected",
            "a body reaches before the alignment's start or beyond its end",
            "part of a body lies about as near to one place of the alignment as to another",
            "a body cannot be measured (the object's: the whole list; another's: its fields)",
        ],
        label: &en_de(
            "Distances along an alignment",
            "Abstände entlang einer Achse",
        ),
        help: &en_de(
            "Every other object with the clear distance along the alignment between its body and \
             the object's, end to end: a protecting vehicle ahead of a work area.",
            "Jedes andere Objekt mit dem lichten Abstand entlang der Achse zwischen seinem Körper \
             und dem des Objekts, von Ende zu Ende: ein Sicherungsfahrzeug vor einer Arbeitsstelle.",
        ),
    },
    fields: &[
        field(
            "distance",
            LENGTH,
            &en_de("Clear distance", "Lichter Abstand"),
            &en_de(
                "The clear distance along the plan curve: positive where the other object lies \
                 ahead in the direction of the alignment, negative where it lies behind, zero \
                 where the two lie side by side.",
                "Der lichte Abstand entlang der Achse im Lageplan: positiv, wo das andere Objekt \
                 in Richtung der Achse voraus liegt, negativ, wo es zurück liegt, null, wo beide \
                 nebeneinander liegen.",
            ),
        ),
        field(
            "beside",
            LENGTH,
            &en_de("Length side by side", "Gemeinsame Länge"),
            &en_de(
                "How long the stretch of the alignment is that both bodies lie beside; zero where \
                 one lies wholly ahead of the other.",
                "Wie lang der Abschnitt der Achse ist, neben dem beide Körper liegen; null, wo \
                 einer ganz vor dem anderen liegt.",
            ),
        ),
        field(
            "other",
            MemberFieldKind::Objects,
            &en_de("Other object", "Anderes Objekt"),
            &en_de("The other object.", "Das andere Objekt."),
        ),
    ],
};
