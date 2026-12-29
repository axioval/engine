//! How far an object reaches beyond others or a line in plan (#651): the
//! member list `overhangs`.

use super::super::registry::{NORTH_REFERENCE, ZONE_OF_OBJECT, en_de};
use super::super::{MeasuredDescriptor, MeasuredExactness, MeasuredSubject};
use super::places::{END_X, END_Y, START_X, START_Y};
use super::{ANGLE, LENGTH, MemberDescriptor, field, guard_kinds};

pub(super) const OVERHANGS: MemberDescriptor = MemberDescriptor {
    list: MeasuredDescriptor {
        name: "overhangs",
        parameters: &[
            guard_kinds(
                "over",
                &en_de(
                    "What the object reaches beyond, taken as one: source kinds, or `@` a \
                     selector parameter of the rule.",
                    "Worüber das Objekt hinausragt, zusammengenommen: Quellarten oder mit `@` \
                     ein Selektorparameter der Regel.",
                ),
            ),
            ZONE_OF_OBJECT[0],
            ZONE_OF_OBJECT[1],
            NORTH_REFERENCE,
        ],
        dimension: None,
        services: &[
            "coordinate-system",
            "object-frame",
            "plan-area",
            "type-hierarchy",
        ],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            "the object, or something named, has no footprint",
            "whether something is among what it reaches beyond is undecided",
            "the zone is not supplied, cannot be placed or is a line",
        ],
        label: &en_de("Overhangs", "Überstände"),
        help: &en_de(
            "For each straight side of the outline of others or of a context zone that the \
             object stands at, how far it reaches beyond it, square to it: a roof beyond the \
             walls, a bay beyond the building line. Where it stays behind the side the depth is \
             negative. Holes in the others' outline have no side.",
            "Zu jeder geraden Seite des Umrisses anderer Objekte oder einer Kontextzone, an der \
             das Objekt steht, wie weit es rechtwinklig dazu darüber hinausragt: ein Dach über \
             die Wände, ein Erker über die Baugrenze. Bleibt es dahinter zurück, ist die Tiefe \
             negativ. Löcher im Umriss der anderen haben keine Seite.",
        ),
    },
    fields: &[
        field(
            "least",
            LENGTH,
            &en_de("Least depth", "Geringste Tiefe"),
            &en_de(
                "The least depth along the side; negative where the object stays behind it.",
                "Die geringste Tiefe entlang der Seite; negativ, wo das Objekt zurückbleibt.",
            ),
        ),
        field(
            "greatest",
            LENGTH,
            &en_de("Greatest depth", "Größte Tiefe"),
            &en_de(
                "The greatest depth along the side.",
                "Die größte Tiefe entlang der Seite.",
            ),
        ),
        field(
            "along",
            LENGTH,
            &en_de("Length along the side", "Länge entlang der Seite"),
            &en_de(
                "How much of the side the object stands at.",
                "An welcher Länge der Seite das Objekt steht.",
            ),
        ),
        field(
            "beyond",
            LENGTH,
            &en_de("Length beyond", "Überstehende Länge"),
            &en_de(
                "How much of the side it reaches beyond.",
                "Über welche Länge der Seite es hinausragt.",
            ),
        ),
        field(
            "azimuth",
            ANGLE,
            &en_de("Azimuth", "Azimut"),
            &en_de(
                "The compass direction the side faces, clockwise from north in `[0, 2π)`; not \
                 evaluated where the source states no north.",
                "Die Himmelsrichtung, in die die Seite weist, im Uhrzeigersinn von Norden in \
                 `[0, 2π)`; nicht ausgewertet, wo die Quelle keinen Norden angibt.",
            ),
        ),
        START_X,
        START_Y,
        END_X,
        END_Y,
    ],
};
