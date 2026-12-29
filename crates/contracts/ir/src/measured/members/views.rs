//! What a room sees through its windows (#654): the values `view_angle` and
//! `sky_share` and the member list `window_views`.

use super::super::registry::en_de;
use super::super::{
    LocalizedText, MeasuredDescriptor, MeasuredExactness, MeasuredParameter, MeasuredParameterKind,
    MeasuredSubject,
};
use super::{LENGTH, MemberDescriptor, MemberFieldKind, field, guard_kinds};
use crate::QuantityDimension;

const WINDOWS: MeasuredParameter = MeasuredParameter {
    required: true,
    ..guard_kinds(
        "windows",
        &en_de(
            "The windows looked through: source kinds, or `@` a selector parameter of the rule. \
             Those in no wall of the room are left out.",
            "Die Fenster, durch die geblickt wird: Quellarten oder mit `@` ein Selektorparameter \
             der Regel. Solche in keiner Wand des Raums bleiben außer Betracht.",
        ),
    )
};

const OBSTACLES: MeasuredParameter = guard_kinds(
    "obstacles",
    &en_de(
        "What stands outside: source kinds, or `@` a selector parameter of the rule, never a \
         window looked through; nothing without it.",
        "Was draußen steht: Quellarten oder mit `@` ein Selektorparameter der Regel, nie ein \
         Fenster, durch das geblickt wird; ohne Angabe nichts.",
    ),
);

const fn height(default: &'static str, help: &'static [LocalizedText]) -> MeasuredParameter {
    MeasuredParameter {
        key: "height",
        kind: MeasuredParameterKind::Length { minimum: 0.0 },
        required: false,
        default: Some(default),
        help,
    }
}

const EYE: MeasuredParameter = height(
    "1.2",
    &en_de(
        "How high the eye is above the floor, in metres.",
        "Wie hoch das Auge über dem Fußboden ist, in Metern.",
    ),
);

const NOT_EVALUATED: &[&str] = &[
    "the space or a selected body has no surface that can be measured",
    "a window of the room slants or lies in its ceiling",
    "whether a window is selected is undecided",
];

pub(in crate::measured) const VIEW_ANGLE: MeasuredDescriptor = MeasuredDescriptor {
    name: "view_angle",
    parameters: &[
        WINDOWS,
        EYE,
        guard_kinds(
            "at",
            &en_de(
                "The places looked from, by the middle of each: workplaces, a desk. Without it \
                 every place of the floor.",
                "Die Orte, von denen aus geblickt wird, jeweils ihre Mitte: Arbeitsplätze, ein \
                 Tisch. Ohne Angabe jede Stelle des Fußbodens.",
            ),
        ),
        MeasuredParameter {
            key: "inset",
            kind: MeasuredParameterKind::Length { minimum: 0.0 },
            required: false,
            default: Some("0.5"),
            help: &en_de(
                "How far the places of the floor lie from its walls at least, in metres; not for \
                 those `at` names.",
                "Wie weit die Stellen des Fußbodens mindestens von seinen Wänden liegen, in \
                 Metern; nicht für die Orte aus `at`.",
            ),
        },
    ],
    dimension: Some(QuantityDimension::PlaneAngle),
    services: &["proximity", "type-hierarchy"],
    exactness: MeasuredExactness::Measured,
    subject: MeasuredSubject::Object,
    not_evaluated: NOT_EVALUATED,
    label: &en_de("Angle of view", "Sichtwinkel"),
    help: &en_de(
        "The horizontal angle the windows of a space open to an eye in it, all of them together, at \
         the place where it is the least. The wall a window stands in narrows it from the side, and \
         so do the walls of the room.",
        "Der waagerechte Winkel, den die Fenster eines Raums einem Auge darin zusammen öffnen, an der \
         Stelle, wo er am kleinsten ist. Die Wand, in der ein Fenster steht, verengt ihn von der \
         Seite, ebenso die Wände des Raums.",
    ),
};

pub(in crate::measured) const SKY_SHARE: MeasuredDescriptor = MeasuredDescriptor {
    name: "sky_share",
    parameters: &[
        WINDOWS,
        OBSTACLES,
        height(
            "0.85",
            &en_de(
                "How high above the floor the sky is looked for from, in metres.",
                "Aus welcher Höhe über dem Fußboden nach dem Himmel geblickt wird, in Metern.",
            ),
        ),
    ],
    dimension: None,
    services: &["proximity", "type-hierarchy"],
    exactness: MeasuredExactness::Measured,
    subject: MeasuredSubject::Object,
    not_evaluated: NOT_EVALUATED,
    label: &en_de(
        "Share of the floor seeing the sky",
        "Anteil des Bodens mit Himmelssicht",
    ),
    help: &en_de(
        "From what share of the floor of a space, 0 to 1, some sky is seen through its windows past \
         what stands outside: the part before the no-sky line. Told within a hundredth.",
        "Von welchem Anteil des Fußbodens eines Raums, 0 bis 1, durch seine Fenster an dem vorbei, was \
         draußen steht, etwas Himmel zu sehen ist. Auf ein Hundertstel bestimmt.",
    ),
};

pub(super) const WINDOW_VIEWS: MemberDescriptor = MemberDescriptor {
    list: MeasuredDescriptor {
        name: "window_views",
        parameters: &[WINDOWS, OBSTACLES, EYE],
        dimension: None,
        services: &["proximity", "type-hierarchy"],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: NOT_EVALUATED,
        label: &en_de("Views through windows", "Ausblicke durch Fenster"),
        help: &en_de(
            "The windows of a space, each with how far off what stands before it is.",
            "Die Fenster eines Raums, jeweils mit der Entfernung dessen, was davor steht.",
        ),
    },
    fields: &[
        field(
            "window",
            MemberFieldKind::Objects,
            &en_de("Window", "Fenster"),
            &en_de("The window.", "Das Fenster."),
        ),
        field(
            "distance",
            LENGTH,
            &en_de("Distance outside", "Entfernung draußen"),
            &en_de(
                "The least distance in plan from its outer face to an obstacle at the height of the \
                 eye that can be seen through it from the room; `null` where nothing stands there.",
                "Der kleinste Abstand im Grundriss von seiner Außenseite zu einem Hindernis auf \
                 Augenhöhe, das vom Raum aus durch es zu sehen ist; `null`, wo nichts steht.",
            ),
        ),
        field(
            "nearest",
            MemberFieldKind::Objects,
            &en_de("Nearest obstacle", "Nächstes Hindernis"),
            &en_de("That obstacle.", "Dieses Hindernis."),
        ),
    ],
};
