//! The water a surface holds with what stands round it (#641): the member list
//! `water_basins`.

use super::super::registry::en_de;
use super::super::{
    MeasuredDescriptor, MeasuredExactness, MeasuredParameter, MeasuredParameterKind,
    MeasuredSubject,
};
use super::{AREA, LENGTH, MemberDescriptor, MemberFieldKind, TRUTH, field, guard_kinds};

pub(super) const WATER_BASINS: MemberDescriptor = MemberDescriptor {
    list: MeasuredDescriptor {
        name: "water_basins",
        parameters: &[
            guard_kinds(
                "with",
                &en_de(
                    "What stands round the object and on it, and so holds water back or takes its \
                     place: source kinds, or `@` a selector parameter of the rule.",
                    "Was um das Objekt und darauf steht und so Wasser zurückhält oder verdrängt: \
                     Quellarten oder mit `@` ein Selektorparameter der Regel.",
                ),
            ),
            MeasuredParameter {
                key: "level",
                kind: MeasuredParameterKind::Length {
                    minimum: -100_000.0,
                },
                required: false,
                default: None,
                help: &en_de(
                    "How high the water may stand at most, a height of the model in metres; \
                     without it, up to where it runs over.",
                    "Wie hoch das Wasser höchstens stehen darf, als Höhe im Modell in Metern; ohne \
                     Angabe bis es überläuft.",
                ),
            },
            MeasuredParameter {
                key: "joint",
                kind: MeasuredParameterKind::Length { minimum: 0.0 },
                required: false,
                default: Some("0.001"),
                help: &en_de(
                    "The widest gap between two parts that is still tight, in metres.",
                    "Die größte Fuge zwischen zwei Teilen, die noch dicht ist, in Metern.",
                ),
            },
        ],
        dimension: None,
        services: &["proximity"],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            "the object, or something named at it, has no closed body that can be measured",
            "whether something at the object is selected is undecided",
            "the bodies have too many faces to cut along one another",
        ],
        label: &en_de("Water basins", "Wasserbecken"),
        help: &en_de(
            "Each place water stands on the object, a floor, a roof or a tray, with what stands \
             round it: how much, up to where it first runs over. An opening in a wall is one way \
             out from its sill on, and what stands or hangs in the water takes its place.",
            "Jede Stelle, an der auf dem Objekt, einem Boden, einem Dach oder einer Wanne, mit dem, \
             was darum steht, Wasser steht: wie viel, bis es zuerst überläuft. Eine Öffnung in \
             einer Wand ist ab ihrer Unterkante ein Ablauf, und was im Wasser steht oder hängt, \
             verdrängt es.",
        ),
    },
    fields: &[
        field(
            "volume",
            MemberFieldKind::Number {
                dimension: Some(crate::QuantityDimension::Volume),
            },
            &en_de("Volume", "Volumen"),
            &en_de(
                "How much water stands there.",
                "Wie viel Wasser dort steht.",
            ),
        ),
        field(
            "depth",
            LENGTH,
            &en_de("Depth", "Tiefe"),
            &en_de("Its greatest depth.", "Seine größte Tiefe."),
        ),
        field(
            "level",
            LENGTH,
            &en_de("Level", "Wasserstand"),
            &en_de(
                "The height of its surface in the model.",
                "Die Höhe seiner Oberfläche im Modell.",
            ),
        ),
        field(
            "area",
            AREA,
            &en_de("Area", "Fläche"),
            &en_de(
                "How much of the plan it covers.",
                "Wie viel des Grundrisses es bedeckt.",
            ),
        ),
        field(
            "runs_over",
            TRUTH,
            &en_de("Runs over", "Läuft über"),
            &en_de(
                "Whether it stands as high as it can, rather than at the `level` asked for.",
                "Ob es so hoch steht, wie es kann, und nicht am angegebenen `level`.",
            ),
        ),
        super::places::X,
        super::places::Y,
    ],
};
