//! Whether layers run on where elements meet (#640): the member list
//! `layer_junctions`.

use super::super::registry::en_de;
use super::super::{
    LocalizedText, MeasuredDescriptor, MeasuredExactness, MeasuredParameter, MeasuredParameterKind,
    MeasuredSubject,
};
use super::{LENGTH, MemberDescriptor, MemberFieldKind, TRUTH, field, guard_kinds};

const fn within(
    key: &'static str,
    default: &'static str,
    help: &'static [LocalizedText],
) -> MeasuredParameter {
    MeasuredParameter {
        key,
        kind: MeasuredParameterKind::Length { minimum: 0.0 },
        required: false,
        default: Some(default),
        help,
    }
}

pub(super) const LAYER_JUNCTIONS: MemberDescriptor = MemberDescriptor {
    list: MeasuredDescriptor {
        name: "layer_junctions",
        parameters: &[
            MeasuredParameter {
                required: true,
                ..guard_kinds(
                    "with",
                    &en_de(
                        "The elements it may meet: source kinds, or `@` a selector parameter of \
                         the rule.",
                        "Die Bauteile, an die es anschließen kann: Quellarten oder mit `@` ein \
                         Selektorparameter der Regel.",
                    ),
                )
            },
            MeasuredParameter {
                key: "layer",
                kind: MeasuredParameterKind::Pattern,
                required: true,
                default: None,
                help: &en_de(
                    "Which layers have to run on: a pattern the whole category, name or material \
                     of a layer matches, such as `.*nsulation.*`.",
                    "Welche Schichten durchlaufen sollen: ein Muster, dem Kategorie, Name oder \
                     Material einer Schicht ganz entspricht, etwa `.*ämmung.*`.",
                ),
            },
            guard_kinds(
                "whole",
                &en_de(
                    "The objects that are such a layer themselves: one modelled as a part, or a \
                     window its layer runs up to.",
                    "Die Objekte, die selbst eine solche Schicht sind: eine als Teil modellierte \
                     oder ein Fenster, an das sie anschließt.",
                ),
            ),
            within(
                "joint",
                "0.001",
                &en_de(
                    "How far apart two layers may lie and still touch, in metres.",
                    "Wie weit zwei Schichten auseinanderliegen dürfen und sich noch berühren, in \
                     Metern.",
                ),
            ),
            within(
                "reach",
                "0.02",
                &en_de(
                    "How far apart two elements may lie and still meet, in metres.",
                    "Wie weit zwei Bauteile auseinanderliegen dürfen und noch aneinander \
                     anschließen, in Metern.",
                ),
            ),
        ],
        dimension: None,
        services: &[
            "material-layer",
            "object-frame",
            "proximity",
            "type-hierarchy",
        ],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            "the element has no closed body, or states no layers",
            "where its layers lie in its body is not known: they state no direction, or are not as \
             thick together as the body",
            "whether an element is selected is undecided",
        ],
        label: &en_de("Layers at junctions", "Schichten an Anschlüssen"),
        help: &en_de(
            "Whether the chosen layers of the element, its insulation or its airtight layer, run on \
             into each element it meets: one member for each of its layers and each such element, \
             with the gap between the two layers and the length over which they touch. Layers lie \
             in the body as they are stated, from one face to the other.",
            "Ob die gewählten Schichten des Bauteils, seine Dämmung oder seine luftdichte Schicht, \
             in jedem Bauteil weiterlaufen, an das es anschließt: ein Glied je Schicht und \
             Bauteil, mit dem Abstand der beiden Schichten und der Länge, auf der sie sich \
             berühren. Schichten liegen im Körper, wie sie angegeben sind, von einer Seite zur \
             anderen.",
        ),
    },
    fields: &[
        field(
            "other",
            MemberFieldKind::Objects,
            &en_de("Other element", "Anderes Bauteil"),
            &en_de(
                "The element it meets.",
                "Das Bauteil, an das es anschließt.",
            ),
        ),
        field(
            "layer",
            MemberFieldKind::Text,
            &en_de("Layer", "Schicht"),
            &en_de("The layer of the element.", "Die Schicht des Bauteils."),
        ),
        field(
            "other_layer",
            MemberFieldKind::Text,
            &en_de("Other layer", "Andere Schicht"),
            &en_de(
                "The nearest such layer of the other; `null` where it has none.",
                "Die nächste solche Schicht des anderen; `null`, wo es keine hat.",
            ),
        ),
        field(
            "touches",
            TRUTH,
            &en_de("Touches", "Berührt"),
            &en_de(
                "Whether the two layers touch anywhere; not where the other has none.",
                "Ob sich die beiden Schichten irgendwo berühren; nicht, wo das andere keine hat.",
            ),
        ),
        field(
            "gap",
            LENGTH,
            &en_de("Gap", "Abstand"),
            &en_de(
                "How far apart the two layers lie where they are nearest; `null` where the other \
                 has none.",
                "Wie weit die beiden Schichten an der nächsten Stelle auseinanderliegen; `null`, \
                 wo das andere keine hat.",
            ),
        ),
        field(
            "length",
            LENGTH,
            &en_de("Length touching", "Länge der Berührung"),
            &en_de(
                "Over what length of the junction the two layers touch.",
                "Auf welcher Länge des Anschlusses sich die beiden Schichten berühren.",
            ),
        ),
        field(
            "junction",
            LENGTH,
            &en_de("Length of the junction", "Länge des Anschlusses"),
            &en_de(
                "Over what length the two elements meet.",
                "Auf welcher Länge die beiden Bauteile aneinander anschließen.",
            ),
        ),
    ],
};
