//! The member lists `grid_axes` and `grid_crossings`: the structural grids of
//! an object's source, seen from the object; and the parameters they share with
//! the measured value `grid_distance`.

use super::super::registry::en_de;
use super::super::{
    MeasuredDescriptor, MeasuredExactness, MeasuredParameter, MeasuredParameterKind,
    MeasuredSubject,
};
use super::{LENGTH, MemberDescriptor, MemberField, MemberFieldKind, field};
use crate::QuantityDimension;

const TEXT: MemberFieldKind = MemberFieldKind::Text;

pub(in super::super) const SERVICES: &[&str] = &["structural-grid", "plan-span", "object-frame"];

pub(in super::super) const NOT_EVALUATED: &[&str] = &[
    "an axis follows a curve that is neither straight nor circular, or two axes touch without \
     crossing",
    "the grid is malformed or not level",
    "the object has no footprint to take the centre of, or no placement",
];

pub(in super::super) const GRID: MeasuredParameter = MeasuredParameter {
    key: "grid",
    kind: MeasuredParameterKind::Text,
    required: false,
    default: None,
    help: &en_de(
        "The name of the grid meant, exactly as the source states it; without it every grid of \
         the source counts.",
        "Der Name des gemeinten Rasters, genau wie die Quelle ihn angibt; ohne Angabe zählt jedes \
         Raster der Quelle.",
    ),
};

pub(in super::super) const OF: MeasuredParameter = MeasuredParameter {
    key: "of",
    kind: MeasuredParameterKind::Choice {
        options: &["centre", "placement"],
    },
    required: false,
    default: Some("centre"),
    help: &en_de(
        "Which point of the object is measured from: the `centre` of its footprint, or the origin \
         of its `placement`, which needs no geometry.",
        "Von welchem Punkt des Objekts gemessen wird: vom Mittelpunkt seines Grundrisses \
         (`centre`) oder vom Ursprung seiner Platzierung (`placement`), der keine Geometrie \
         braucht.",
    ),
};

const NAMED: MemberField = field(
    "grid",
    TEXT,
    &en_de("Grid", "Raster"),
    &en_de(
        "The name of the grid; `null` where unstated.",
        "Der Name des Rasters; `null` ohne Angabe.",
    ),
);

pub(super) const AXES: MemberDescriptor = MemberDescriptor {
    list: MeasuredDescriptor {
        name: "grid_axes",
        parameters: &[GRID, OF],
        dimension: None,
        services: SERVICES,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: NOT_EVALUATED,
        label: &en_de("Grid axes", "Rasterachsen"),
        help: &en_de(
            "Every axis of the structural grids of the object's source, with how far the object \
             lies from it in plan and at which angle. A wall runs along a grid axis where `any` \
             has a small distance and a small angle. Empty where the source has no grid.",
            "Jede Achse der Tragwerksraster in der Quelle des Objekts, mit dem Abstand des Objekts \
             im Grundriss und dem Winkel dazu. Eine Wand verläuft auf einer Rasterachse, wo `any` \
             einen kleinen Abstand und einen kleinen Winkel hat. Leer, wo die Quelle kein Raster \
             hat.",
        ),
    },
    fields: &[
        field(
            "axis",
            TEXT,
            &en_de("Axis", "Achse"),
            &en_de(
                "The axis as findings name it: its tag, else its identity in the source.",
                "Die Achse, wie Befunde sie nennen: ihre Bezeichnung, sonst ihre Identität in der \
                 Quelle.",
            ),
        ),
        field(
            "tag",
            TEXT,
            &en_de("Tag", "Bezeichnung"),
            &en_de(
                "Its tag, such as `B` or `3`; `null` where unstated.",
                "Ihre Bezeichnung, etwa `B` oder `3`; `null` ohne Angabe.",
            ),
        ),
        field(
            "family",
            TEXT,
            &en_de("Family", "Schar"),
            &en_de(
                "Which family of the grid it belongs to: `u`, `v` or `w`.",
                "Zu welcher Achsenschar des Rasters sie gehört: `u`, `v` oder `w`.",
            ),
        ),
        NAMED,
        field(
            "distance",
            LENGTH,
            &en_de("Distance", "Abstand"),
            &en_de(
                "The plan distance from the object to the axis as far as it is drawn.",
                "Der Abstand des Objekts im Grundriss von der Achse, soweit sie gezeichnet ist.",
            ),
        ),
        field(
            "offset",
            LENGTH,
            &en_de("Offset", "Versatz"),
            &en_de(
                "The distance to the line the axis follows, also beyond its ends: positive to the \
                 left of its direction, or outside a circle. The spacing of parallel axes is the \
                 difference of their offsets.",
                "Der Abstand zur Linie, der die Achse folgt, auch über ihre Enden hinaus: positiv \
                 links ihrer Richtung oder außerhalb eines Kreises. Der Abstand paralleler Achsen \
                 ist die Differenz ihrer Versätze.",
            ),
        ),
        field(
            "angle",
            MemberFieldKind::Number {
                dimension: Some(QuantityDimension::PlaneAngle),
            },
            &en_de("Angle", "Winkel"),
            &en_de(
                "The angle in plan, up to 90°, between the long axis of the object's footprint \
                 and the axis where it is nearest; not evaluated for a footprint without a long \
                 axis, such as a square column.",
                "Der Winkel im Grundriss, bis 90°, zwischen der Längsachse des Objekts und der \
                 Achse an ihrer nächsten Stelle; nicht ausgewertet für einen Grundriss ohne \
                 Längsachse, etwa eine quadratische Stütze.",
            ),
        ),
    ],
};

pub(super) const CROSSINGS: MemberDescriptor = MemberDescriptor {
    list: MeasuredDescriptor {
        name: "grid_crossings",
        parameters: &[GRID, OF],
        dimension: None,
        services: SERVICES,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: NOT_EVALUATED,
        label: &en_de("Grid crossings", "Rasterkreuzungen"),
        help: &en_de(
            "Every crossing of two axes of different families of one structural grid, as far as \
             they are drawn, with how far the object lies from it in plan. An `argmin` by \
             `distance` names the nearest, such as `B/3`.",
            "Jede Kreuzung zweier Achsen verschiedener Scharen eines Tragwerksrasters, soweit sie \
             gezeichnet sind, mit dem Abstand des Objekts im Grundriss. Ein `argmin` nach \
             `distance` nennt die nächste, etwa `B/3`.",
        ),
    },
    fields: &[
        field(
            "crossing",
            TEXT,
            &en_de("Crossing", "Kreuzung"),
            &en_de(
                "Its name: the axes' tags, joined by `/`, that of the earlier family first.",
                "Ihr Name: die Bezeichnungen der Achsen, verbunden durch `/`, die der früheren \
                 Schar zuerst.",
            ),
        ),
        field(
            "first",
            TEXT,
            &en_de("First axis", "Erste Achse"),
            &en_de(
                "The tag of the axis of the earlier family; `null` where unstated.",
                "Die Bezeichnung der Achse der früheren Schar; `null` ohne Angabe.",
            ),
        ),
        field(
            "second",
            TEXT,
            &en_de("Second axis", "Zweite Achse"),
            &en_de(
                "The tag of the other axis; `null` where unstated.",
                "Die Bezeichnung der anderen Achse; `null` ohne Angabe.",
            ),
        ),
        NAMED,
        field(
            "distance",
            LENGTH,
            &en_de("Distance", "Abstand"),
            &en_de(
                "The plan distance from the object to the crossing.",
                "Der Abstand des Objekts im Grundriss von der Kreuzung.",
            ),
        ),
    ],
};
