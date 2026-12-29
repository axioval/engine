//! Volumes between heights and beside the ground (#645).

use super::super::registry::{NO_GEOMETRY, TERRAIN, en_de};
use super::super::{
    LocalizedText, MeasuredDescriptor, MeasuredExactness, MeasuredParameter, MeasuredParameterKind,
    MeasuredSubject,
};

const CLOSED: &str = "the object's body is not closed";
const GROUND: &str = "no such terrain is supplied, or it does not reach under all of the object";

const fn height(key: &'static str, help: &'static [LocalizedText]) -> MeasuredParameter {
    MeasuredParameter {
        key,
        kind: MeasuredParameterKind::Length {
            minimum: -100_000.0,
        },
        required: false,
        default: None,
        help,
    }
}

const fn volume(
    name: &'static str,
    parameters: &'static [MeasuredParameter],
    not_evaluated: &'static [&'static str],
    (label, help): (&'static [LocalizedText], &'static [LocalizedText]),
) -> MeasuredDescriptor {
    MeasuredDescriptor {
        name,
        parameters,
        dimension: Some(crate::QuantityDimension::Volume),
        services: &["coordinate-system", "proximity", "terrain"],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated,
        label,
        help,
    }
}

pub(in super::super) const VOLUME_BETWEEN: MeasuredDescriptor = MeasuredDescriptor {
    services: &["proximity"],
    ..volume(
        "volume_between",
        &[
            height(
                "from",
                &en_de(
                    "Only what lies above this height of the model counts, in metres.",
                    "Nur was über dieser Höhe im Modell liegt, zählt, in Metern.",
                ),
            ),
            height(
                "to",
                &en_de(
                    "Only what lies below this height of the model counts, in metres.",
                    "Nur was unter dieser Höhe im Modell liegt, zählt, in Metern.",
                ),
            ),
        ],
        &[NO_GEOMETRY, CLOSED],
        (
            &en_de("Volume between heights", "Volumen zwischen Höhen"),
            &en_de(
                "How much of the object's body lies above `from` and below `to`: what a flood \
                 up to a height takes in.",
                "Wie viel vom Körper des Objekts über `from` und unter `to` liegt: was ein \
                 Hochwasser bis zu einer Höhe einnimmt.",
            ),
        ),
    )
};

pub(in super::super) const VOLUME_BELOW_GROUND: MeasuredDescriptor = volume(
    "volume_below_ground",
    &[TERRAIN],
    &[GROUND, NO_GEOMETRY, CLOSED],
    (
        &en_de("Volume below ground", "Volumen unter Gelände"),
        &en_de(
            "How much of the object's body lies below the supplied terrain, whatever its slope.",
            "Wie viel vom Körper des Objekts unter dem gelieferten Gelände liegt, gleich wie es \
             geneigt ist.",
        ),
    ),
);

pub(in super::super) const VOLUME_ABOVE_GROUND: MeasuredDescriptor = volume(
    "volume_above_ground",
    &[TERRAIN],
    &[GROUND, NO_GEOMETRY, CLOSED],
    (
        &en_de("Volume above ground", "Volumen über Gelände"),
        &en_de(
            "How much of the object's body lies above the supplied terrain. With \
             `volume_below_ground` it makes up the whole.",
            "Wie viel vom Körper des Objekts über dem gelieferten Gelände liegt. Mit \
             `volume_below_ground` ergibt es das Ganze.",
        ),
    ),
);

pub(in super::super) const EARTHWORK_VOLUME: MeasuredDescriptor = volume(
    "earthwork_volume",
    &[MeasuredParameter {
        key: "side",
        kind: MeasuredParameterKind::Choice {
            options: &["cut", "fill"],
        },
        required: true,
        default: None,
        help: &en_de(
            "`cut`: what is dug where the finished terrain lies lower; `fill`: what is filled \
             where it lies higher.",
            "`cut`: der Abtrag, wo das fertige Gelände tiefer liegt; `fill`: der Auftrag, wo es \
             höher liegt.",
        ),
    }],
    &[
        "the original or the finished terrain is not supplied, or does not reach under all of the \
         object",
        NO_GEOMETRY,
    ],
    (
        &en_de("Cut and fill", "Abtrag und Auftrag"),
        &en_de(
            "How much is dug or filled between the original and the finished terrain, over the \
             footprint of the object.",
            "Wie viel zwischen dem ursprünglichen und dem fertigen Gelände über dem Grundriss des \
             Objekts ab- oder aufgetragen wird.",
        ),
    ),
);
