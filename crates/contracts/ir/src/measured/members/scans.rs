//! The shape of what was scanned on a side of an object (#658): the values
//! `scan_flatness` and `scan_lean`.

use super::super::registry::{
    NO_GEOMETRY, SCAN_COVERAGE, SCAN_DIRECTION, SCAN_NO_SIDE, SCAN_REACH, SCAN_SERVICES, SCAN_SIDE,
    SCAN_SPACING, SCAN_UNSUPPLIED, en_de,
};
use super::super::{
    MeasuredDescriptor, MeasuredExactness, MeasuredParameter, MeasuredParameterKind,
    MeasuredSubject,
};

const TOO_LITTLE: &str = "less of a side than `coverage` asks has points of the scan near it";

pub(in super::super) const SCAN_FLATNESS: MeasuredDescriptor = MeasuredDescriptor {
    name: "scan_flatness",
    parameters: &[
        SCAN_DIRECTION,
        SCAN_SIDE,
        SCAN_REACH,
        SCAN_SPACING,
        MeasuredParameter {
            key: "edge",
            kind: MeasuredParameterKind::Length { minimum: 0.01 },
            required: true,
            default: None,
            help: &en_de(
                "The length of the straight edge laid on the surface, in metres.",
                "Die Länge der auf die Fläche gelegten Richtlatte in Metern.",
            ),
        },
        SCAN_COVERAGE,
    ],
    dimension: Some(crate::QuantityDimension::Length),
    services: SCAN_SERVICES,
    exactness: MeasuredExactness::Measured,
    subject: MeasuredSubject::Object,
    not_evaluated: &[SCAN_UNSUPPLIED, TOO_LITTLE, SCAN_NO_SIDE, NO_GEOMETRY],
    label: &en_de("Flatness of the scan", "Ebenheit des Scans"),
    help: &en_de(
        "The greatest gap between what was scanned on the side and a straight edge `edge` long \
         laid on it, along it, across it or diagonally: beneath the edge over a hollow, at its \
         ends over a bulge. An interval including the scan's stated accuracy; how the side was \
         modelled plays no part.",
        "Der größte Abstand zwischen der gescannten Fläche der Seite und einer `edge` langen \
         Richtlatte darauf, längs, quer oder diagonal: bei einer Mulde unter der Latte, bei \
         einer Beule an ihren Enden. Ein Intervall einschließlich der angegebenen Genauigkeit \
         des Scans; wie die Seite modelliert ist, spielt keine Rolle.",
    ),
};

pub(in super::super) const SCAN_LEAN: MeasuredDescriptor = MeasuredDescriptor {
    name: "scan_lean",
    parameters: &[
        SCAN_DIRECTION,
        SCAN_SIDE,
        SCAN_REACH,
        SCAN_SPACING,
        SCAN_COVERAGE,
    ],
    dimension: Some(crate::QuantityDimension::Length),
    services: SCAN_SERVICES,
    exactness: MeasuredExactness::Measured,
    subject: MeasuredSubject::Object,
    not_evaluated: &[
        SCAN_UNSUPPLIED,
        TOO_LITTLE,
        "the side does not stand upright",
        SCAN_NO_SIDE,
        NO_GEOMETRY,
    ],
    label: &en_de("Lean of the scan", "Lotabweichung des Scans"),
    help: &en_de(
        "How far what was scanned on the side leans out of plumb over the height of the side, \
         forwards or backwards: the lean of the plane that fits it best, an interval including \
         the scan's stated accuracy.",
        "Wie weit die gescannte Fläche der Seite über deren Höhe aus dem Lot steht, nach vorn \
         oder hinten: die Neigung der bestpassenden Ebene, ein Intervall einschließlich der \
         angegebenen Genauigkeit des Scans.",
    ),
};
