//! An object held against the supplied terrain (#637): the member list
//! `terrain_distances`.

use super::super::registry::{TERRAIN, en_de};
use super::super::{
    MeasuredDescriptor, MeasuredExactness, MeasuredParameter, MeasuredParameterKind,
    MeasuredSubject,
};
use super::{LENGTH, MemberDescriptor, MemberFieldKind, field};

pub(super) const TERRAIN_DISTANCES: MemberDescriptor = MemberDescriptor {
    list: MeasuredDescriptor {
        name: "terrain_distances",
        parameters: &[
            TERRAIN,
            MeasuredParameter {
                key: "edge",
                kind: MeasuredParameterKind::Choice {
                    options: &["bottom", "top"],
                },
                required: false,
                default: Some("bottom"),
                help: &en_de(
                    "The side of the object measured from: its underside (`bottom`) or its `top`.",
                    "Die Seite des Objekts, von der gemessen wird: seine Unterseite (`bottom`) \
                     oder seine Oberseite (`top`).",
                ),
            },
            MeasuredParameter {
                key: "along",
                kind: MeasuredParameterKind::Choice {
                    options: &["footprint", "outline"],
                },
                required: false,
                default: Some("footprint"),
                help: &en_de(
                    "Over which places: all of its `footprint`, or only its `outline`, all round, \
                     as for ground beside a building rather than beneath it.",
                    "Über welche Stellen: den ganzen Grundriss (`footprint`) oder nur seinen Umriss \
                     ringsum (`outline`), wie beim Gelände neben statt unter einem Gebäude.",
                ),
            },
        ],
        dimension: None,
        services: &["terrain", "proximity", "plan-span", "coordinate-system"],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            "no such terrain is supplied, or none of the object lies over it",
            "the terrain lies at two heights beneath the object",
            "the terrain is on a map and the source states no usable map conversion",
            "the object has no measured body",
        ],
        label: &en_de("Distances to the terrain", "Abstände zum Gelände"),
        help: &en_de(
            "How far the object's side lies above the supplied terrain at every place of its \
             plan, as one member: the least and the greatest, negative below the ground, and \
             where. The cover of a pipe is the greatest of its `top`, the other way round.",
            "Wie weit die Seite des Objekts an jeder Stelle seines Grundrisses über dem \
             gelieferten Gelände liegt, als ein Element: das kleinste und das größte Maß, negativ \
             unter dem Gelände, und wo. Die Überdeckung einer Leitung ist das größte Maß ihrer \
             Oberseite (`top`), andersherum.",
        ),
    },
    fields: &[
        field(
            "least",
            LENGTH,
            &en_de("Least", "Kleinster"),
            &en_de(
                "The least height above the ground; negative where it lies below.",
                "Die kleinste Höhe über dem Gelände; negativ, wo sie darunter liegt.",
            ),
        ),
        field(
            "greatest",
            LENGTH,
            &en_de("Greatest", "Größter"),
            &en_de(
                "The greatest height above the ground; negative where all of it lies below.",
                "Die größte Höhe über dem Gelände; negativ, wo alles darunter liegt.",
            ),
        ),
        field(
            "whole",
            MemberFieldKind::Truth,
            &en_de("Wholly over the terrain", "Ganz über dem Gelände"),
            &en_de(
                "Whether the terrain reaches beneath all of it. Where it does not, the rest is \
                 not measured, so a rule on every place asks for this, too.",
                "Ob das Gelände unter alles davon reicht. Wo nicht, ist der Rest nicht gemessen; \
                 eine Regel über jede Stelle verlangt daher auch das.",
            ),
        ),
        field(
            "least_x",
            LENGTH,
            &en_de("Least, x", "Kleinster, x"),
            &en_de(
                "The x coordinate in the model where it is least.",
                "Die x-Koordinate im Modell, wo das Maß am kleinsten ist.",
            ),
        ),
        field(
            "least_y",
            LENGTH,
            &en_de("Least, y", "Kleinster, y"),
            &en_de(
                "The y coordinate in the model where it is least.",
                "Die y-Koordinate im Modell, wo das Maß am kleinsten ist.",
            ),
        ),
        field(
            "greatest_x",
            LENGTH,
            &en_de("Greatest, x", "Größter, x"),
            &en_de(
                "The x coordinate in the model where it is greatest.",
                "Die x-Koordinate im Modell, wo das Maß am größten ist.",
            ),
        ),
        field(
            "greatest_y",
            LENGTH,
            &en_de("Greatest, y", "Größter, y"),
            &en_de(
                "The y coordinate in the model where it is greatest.",
                "Die y-Koordinate im Modell, wo das Maß am größten ist.",
            ),
        ),
    ],
};
