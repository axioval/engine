//! The spaces reached through doors and openings (#643): the member list
//! `reached_spaces`.

use super::super::registry::en_de;
use super::super::{
    LocalizedText, MeasuredDescriptor, MeasuredExactness, MeasuredParameter, MeasuredParameterKind,
    MeasuredSubject,
};
use super::{MemberDescriptor, MemberFieldKind, TRUTH, field, guard_kinds};

const fn steps(key: &'static str, help: &'static [LocalizedText]) -> MeasuredParameter {
    MeasuredParameter {
        key,
        kind: MeasuredParameterKind::Path,
        required: false,
        default: None,
        help,
    }
}

pub(super) const REACHED_SPACES: MemberDescriptor = MemberDescriptor {
    list: MeasuredDescriptor {
        name: "reached_spaces",
        parameters: &[
            MeasuredParameter {
                required: true,
                ..guard_kinds(
                    "through",
                    &en_de(
                        "The doors and openings one passes: source kinds, or `@` a selector \
                         parameter of the rule.",
                        "Die Türen und Öffnungen, durch die man geht: Quellarten oder mit `@` ein \
                         Selektorparameter der Regel.",
                    ),
                )
            },
            guard_kinds(
                "spaces",
                &en_de(
                    "The spaces that count; every object the doors lead to without it.",
                    "Die Räume, die zählen; ohne Angabe jedes Objekt, zu dem die Türen führen.",
                ),
            ),
            guard_kinds(
                "stop",
                &en_de(
                    "Where the way ends: a door or opening named here is not passed, and a space \
                     named here is reached but not walked on from.",
                    "Wo der Weg endet: Eine hier genannte Tür oder Öffnung wird nicht passiert, \
                     ein hier genannter Raum erreicht, aber nicht weiter durchquert.",
                ),
            ),
            steps(
                "path",
                &en_de(
                    "The relationship steps from a door or opening to the spaces it joins; \
                     `axioval:derived.adjacent-space` without it.",
                    "Die Beziehungsschritte von einer Tür oder Öffnung zu den Räumen, die sie \
                     verbindet; ohne Angabe `axioval:derived.adjacent-space`.",
                ),
            ),
            steps(
                "from",
                &en_de(
                    "The relationship steps from the object to the spaces the way starts in, as \
                     from a stair to its stairwell. Without it a space starts in itself, and a \
                     door or opening on either side.",
                    "Die Beziehungsschritte vom Objekt zu den Räumen, in denen der Weg beginnt, \
                     etwa von einer Treppe zu ihrem Treppenraum. Ohne Angabe beginnt er bei einem \
                     Raum in ihm selbst, bei einer Tür oder Öffnung zu beiden Seiten.",
                ),
            ),
            steps(
                "storey",
                &en_de(
                    "The relationship steps from a space to its storeys. With it the way stays in \
                     spaces that share a storey with where it starts.",
                    "Die Beziehungsschritte von einem Raum zu seinen Geschossen. Mit Angabe bleibt \
                     der Weg in Räumen, die ein Geschoss mit seinem Anfang teilen.",
                ),
            ),
        ],
        dimension: None,
        services: &["relationship-selection", "type-hierarchy"],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            "the spaces a door or opening joins cannot be read",
            "the spaces the way starts in cannot be read, or their storeys",
        ],
        label: &en_de("Reached spaces", "Erreichte Räume"),
        help: &en_de(
            "Every space one gets to from the object, a space, a door, a stair or a lift, through \
             doors and openings, however many: what a stair or a lift serves. A space only reached \
             past something undecided may be one.",
            "Jeder Raum, zu dem man vom Objekt aus, einem Raum, einer Tür, einer Treppe oder einem \
             Aufzug, durch Türen und Öffnungen kommt, gleich wie viele: was eine Treppe oder ein \
             Aufzug erschließt. Ein Raum, den man nur an etwas Unentschiedenem vorbei erreicht, \
             ist vielleicht einer.",
        ),
    },
    fields: &[
        field(
            "space",
            MemberFieldKind::Objects,
            &en_de("Space", "Raum"),
            &en_de("The space.", "Der Raum."),
        ),
        field(
            "doors",
            MemberFieldKind::Number { dimension: None },
            &en_de("Doors passed", "Passierte Türen"),
            &en_de(
                "The fewest doors and openings one passes on the way; none in the spaces the way \
                 starts in.",
                "Durch wie viele Türen und Öffnungen man mindestens geht; keine in den Räumen, in \
                 denen der Weg beginnt.",
            ),
        ),
        field(
            "last",
            MemberFieldKind::Objects,
            &en_de("Last door", "Letzte Tür"),
            &en_de(
                "The door or opening one enters it by on such a way; none where the way starts.",
                "Die Tür oder Öffnung, durch die man ihn auf einem solchen Weg betritt; keine, wo \
                 der Weg beginnt.",
            ),
        ),
        field(
            "stops",
            TRUTH,
            &en_de("Way ends", "Weg endet"),
            &en_de(
                "Whether `stop` names the space, so the way ends there.",
                "Ob `stop` den Raum nennt und der Weg dort endet.",
            ),
        ),
        field(
            "storeys",
            MemberFieldKind::Objects,
            &en_de("Storeys", "Geschosse"),
            &en_de(
                "The storeys it lies on, where `storey` is stated.",
                "Die Geschosse, in denen er liegt, sofern `storey` angegeben ist.",
            ),
        ),
    ],
};
