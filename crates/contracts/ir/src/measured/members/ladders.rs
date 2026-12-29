//! The rungs of a ladder (#648): the member list `ladder_rungs`.

use super::super::registry::en_de;
use super::super::{
    MeasuredDescriptor, MeasuredExactness, MeasuredParameter, MeasuredParameterKind,
    MeasuredSubject,
};
use super::places::{X, Y, Z};
use super::{LENGTH, MemberDescriptor, RATIO, TRUTH, field};

pub(super) const LADDER_RUNGS: MemberDescriptor = MemberDescriptor {
    list: MeasuredDescriptor {
        name: "ladder_rungs",
        parameters: &[MeasuredParameter {
            key: "pieces",
            kind: MeasuredParameterKind::Path,
            required: false,
            default: None,
            help: &en_de(
                "The relationship steps from the ladder to the parts it is made of, for one whose \
                 rungs and stiles are objects of their own.",
                "Die Beziehungsschritte von der Leiter zu ihren Teilen, wenn Sprossen und Holme \
                 eigene Objekte sind.",
            ),
        }],
        dimension: None,
        services: &["proximity", "relationship-selection"],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            "the ladder, or one of its parts, has no body that can be measured",
            "its body has no rungs: down its middle it is cut as one piece",
        ],
        label: &en_de("Rungs of a ladder", "Sprossen einer Leiter"),
        help: &en_de(
            "The rungs, steps or treads of a ladder from below, read from its body, however it \
             stands.",
            "Die Sprossen oder Stufen einer Leiter von unten, aus ihrem Körper gelesen, wie auch \
             immer sie steht.",
        ),
    },
    fields: &[
        field(
            "rung",
            RATIO,
            &en_de("Rung", "Sprosse"),
            &en_de(
                "Its number from below, from 1.",
                "Ihre Nummer von unten, ab 1.",
            ),
        ),
        field(
            "height",
            LENGTH,
            &en_de("Height", "Höhe"),
            &en_de(
                "How high its top lies above the foot of the ladder.",
                "Wie hoch ihre Oberkante über dem Fuß der Leiter liegt.",
            ),
        ),
        field(
            "spacing",
            LENGTH,
            &en_de("Spacing", "Abstand"),
            &en_de(
                "How far its top lies above that of the rung below, or of the first above the foot.",
                "Wie weit ihre Oberkante über der der Sprosse darunter liegt, bei der ersten über \
                 dem Fuß.",
            ),
        ),
        field(
            "clear_width",
            LENGTH,
            &en_de("Clear width", "Lichte Breite"),
            &en_de(
                "How far the stiles stand apart just above it; `null` without two.",
                "Wie weit die Holme direkt darüber auseinanderstehen; `null` ohne zwei.",
            ),
        ),
        field(
            "depth",
            LENGTH,
            &en_de("Depth", "Tiefe"),
            &en_de(
                "Its extent in the direction one climbs from; of a round one its diameter.",
                "Ihre Ausdehnung in der Richtung, aus der man steigt; bei einer runden ihr \
                 Durchmesser.",
            ),
        ),
        field(
            "above",
            LENGTH,
            &en_de("Ladder above", "Leiter darüber"),
            &en_de(
                "How far the ladder reaches above it: at the last one, the stiles to hold on to.",
                "Wie weit die Leiter darüber hinausreicht: bei der letzten die Holme zum \
                 Festhalten.",
            ),
        ),
        field(
            "last",
            TRUTH,
            &en_de("Last", "Letzte"),
            &en_de("Whether it is the highest.", "Ob sie die oberste ist."),
        ),
        X,
        Y,
        Z,
    ],
};
