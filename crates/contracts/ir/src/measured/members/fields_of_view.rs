//! What stands in the sight field of a crossing (#646): the member list
//! `sight_field_bodies`.

use super::super::registry::en_de;
use super::super::{
    LocalizedText, MeasuredDescriptor, MeasuredExactness, MeasuredParameter, MeasuredParameterKind,
    MeasuredSubject,
};
use super::{LENGTH, MemberDescriptor, MemberFieldKind, field, guard_kinds};

const fn length(
    key: &'static str,
    minimum: f64,
    help: &'static [LocalizedText],
) -> MeasuredParameter {
    MeasuredParameter {
        key,
        kind: MeasuredParameterKind::Length { minimum },
        required: true,
        default: None,
        help,
    }
}

pub(super) const SIGHT_FIELD_BODIES: MemberDescriptor = MemberDescriptor {
    list: MeasuredDescriptor {
        name: "sight_field_bodies",
        parameters: &[
            MeasuredParameter {
                required: true,
                ..guard_kinds(
                    "with",
                    &en_de(
                        "The alignments it crosses and looks along: source kinds, or `@` a \
                         selector parameter of the rule.",
                        "Die Achsen, die sie kreuzt und an denen entlang geblickt wird: Quellarten \
                         oder mit `@` ein Selektorparameter der Regel.",
                    ),
                )
            },
            MeasuredParameter {
                required: true,
                ..guard_kinds(
                    "bodies",
                    &en_de(
                        "What must not stand in the field: source kinds, or `@` a selector \
                         parameter of the rule.",
                        "Was nicht im Sichtfeld stehen darf: Quellarten oder mit `@` ein \
                         Selektorparameter der Regel.",
                    ),
                )
            },
            length(
                "back",
                0.001,
                &en_de(
                    "How far before the crossing the eye stands, along the alignment, in metres.",
                    "Wie weit vor der Kreuzung das Auge steht, entlang der Achse, in Metern.",
                ),
            ),
            length(
                "reach",
                0.001,
                &en_de(
                    "How far along the other alignment it has to see to either side, in metres.",
                    "Wie weit es an der anderen Achse nach beiden Seiten sehen muss, in Metern.",
                ),
            ),
            length(
                "low",
                -100.0,
                &en_de(
                    "The height the field starts at above the plane through both alignments there, \
                     in metres.",
                    "Die Höhe über der Ebene durch beide Achsen dort, in der das Sichtfeld \
                     beginnt, in Metern.",
                ),
            ),
            length(
                "high",
                -100.0,
                &en_de(
                    "The height it ends at, above `low`, in metres.",
                    "Die Höhe, in der es endet, über `low`, in Metern.",
                ),
            ),
        ],
        dimension: None,
        services: &["alignment", "type-hierarchy"],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            "one of the alignments cannot be read, or whether one is selected is undecided",
            "a selected body has no closed body that can be measured",
            "the alignment ends between the crossing and the eye",
        ],
        label: &en_de("Bodies in the sight field", "Körper im Sichtfeld"),
        help: &en_de(
            "Everything selected that stands in the sight field where the alignment crosses \
             another: seen from the stated distance before the crossing, over the stated stretch of \
             the other to either side, between two heights. The field follows the bends of the \
             other. One member for each body and each side one comes from.",
            "Alles Ausgewählte, das im Sichtfeld steht, wo die Achse eine andere kreuzt: gesehen \
             aus der angegebenen Entfernung vor der Kreuzung, über die angegebene Strecke der \
             anderen nach beiden Seiten, zwischen zwei Höhen. Das Sichtfeld folgt den Bögen der \
             anderen. Ein Glied je Körper und je Seite, von der man kommt.",
        ),
    },
    fields: &[
        field(
            "body",
            MemberFieldKind::Objects,
            &en_de("Body", "Körper"),
            &en_de("What stands in the field.", "Was im Sichtfeld steht."),
        ),
        field(
            "along",
            MemberFieldKind::Objects,
            &en_de("Other alignment", "Andere Achse"),
            &en_de(
                "The alignment looked along.",
                "Die Achse, an der entlang geblickt wird.",
            ),
        ),
        field(
            "station",
            LENGTH,
            &en_de("Station", "Station"),
            &en_de("The station of the crossing.", "Die Station der Kreuzung."),
        ),
        field(
            "eye_station",
            LENGTH,
            &en_de("Station of the eye", "Station des Auges"),
            &en_de(
                "The station the eye stands at.",
                "Die Station, an der das Auge steht.",
            ),
        ),
        field(
            "above",
            LENGTH,
            &en_de("Height in the field", "Höhe im Sichtfeld"),
            &en_de(
                "How high above the lower side of the field the body reaches in it.",
                "Wie hoch der Körper im Sichtfeld über dessen Unterseite reicht.",
            ),
        ),
    ],
};
