//! The legs of a walked route (#634) and the routes that pass an object
//! (#662): the member lists `route_legs` and `passing_routes`.

use super::super::registry::en_de;
use super::super::{
    LocalizedText, MeasuredDescriptor, MeasuredExactness, MeasuredParameter, MeasuredParameterKind,
    MeasuredSubject,
};
use super::places::{END_X, END_Y, END_Z, START_X, START_Y, START_Z};
use super::{LENGTH, MemberDescriptor, MemberFieldKind, field, guard_kinds};

const fn metres(key: &'static str, help: &'static [LocalizedText]) -> MeasuredParameter {
    MeasuredParameter {
        key,
        kind: MeasuredParameterKind::Length { minimum: 0.0 },
        required: true,
        default: None,
        help,
    }
}

const PARAMETERS: [MeasuredParameter; 9] = [
    MeasuredParameter {
        required: true,
        ..guard_kinds(
            "to",
            &en_de(
                "Where the walk leads: source kinds, or `@` a selector parameter of the rule. It \
                 ends at the nearest of them.",
                "Wohin der Weg führt: Quellarten oder mit `@` ein Selektorparameter der Regel. Er \
                 endet beim nächsten davon.",
            ),
        )
    },
    guard_kinds(
        "doors",
        &en_de(
            "The doors a walk starts at, named the same way, of which `door_path` finds those of \
             the space: one walk from each. Without them one walk starts at the point of the \
             space farthest from where it leads.",
            "Die Türen, an denen ein Weg beginnt, ebenso benannt; `door_path` findet davon die des \
             Raums, und an jeder beginnt ein Weg. Ohne Angabe beginnt ein Weg an der Stelle des \
             Raums, die am weitesten vom Ziel entfernt ist.",
        ),
    ),
    MeasuredParameter {
        key: "door_path",
        kind: MeasuredParameterKind::Path,
        required: false,
        default: None,
        help: &en_de(
            "The relationship steps from the space to its doors, for `doors`.",
            "Die Beziehungsschritte vom Raum zu seinen Türen, für `doors`.",
        ),
    },
    guard_kinds(
        "stairs",
        &en_de(
            "The stairs the walk may climb, named the same way. It climbs no other, and rides no \
             lift.",
            "Die Treppen, die der Weg steigen darf, ebenso benannt. Andere steigt er nicht, und \
             Aufzüge benutzt er nicht.",
        ),
    ),
    guard_kinds(
        "ramps",
        &en_de(
            "The ramps the walk may climb, named the same way.",
            "Die Rampen, die der Weg nehmen darf, ebenso benannt.",
        ),
    ),
    MeasuredParameter {
        key: "stair_length",
        kind: MeasuredParameterKind::Choice {
            options: &["slope", "horizontal-plus-vertical"],
        },
        required: false,
        default: Some("slope"),
        help: &en_de(
            "How long a climb counts: along its slope, or its length in plan and its rise added.",
            "Wie lang ein Aufstieg zählt: entlang der Neigung oder Grundrisslänge und Höhe \
             zusammengezählt.",
        ),
    },
    MeasuredParameter {
        key: "turn",
        kind: MeasuredParameterKind::Angle { below: 180.0 },
        required: false,
        default: None,
        help: &en_de(
            "By how many degrees the walk turns from the direction a leg set out in where the next \
             begins; without it a turn ends no leg.",
            "Um wie viel Grad der Weg von der Richtung abbiegt, in der ein Abschnitt begann, damit \
             der nächste beginnt; ohne Angabe beendet ein Knick keinen Abschnitt.",
        ),
    },
    metres(
        "walking_height",
        &en_de(
            "The height a walker needs clear above the floor.",
            "Die lichte Höhe, die ein Gehender über dem Boden braucht.",
        ),
    ),
    metres(
        "walking_step",
        &en_de(
            "The highest step a walker takes.",
            "Die höchste Stufe, die ein Gehender nimmt.",
        ),
    ),
];

const ANGLE: MemberFieldKind = MemberFieldKind::Number {
    dimension: Some(crate::QuantityDimension::PlaneAngle),
};

pub(super) const ROUTE_LEGS: MemberDescriptor = MemberDescriptor {
    list: MeasuredDescriptor {
        name: "route_legs",
        parameters: &PARAMETERS,
        dimension: None,
        services: &[
            "metric-routing",
            "plan-span",
            "vertical-extent",
            "relationship-selection",
        ],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            "no walk leads to a target",
            "the walk cannot be measured, or a shorter one is not ruled out",
            "a target or a door has no representative point",
            "whether an object the walk would reach or climb is selected is undecided",
        ],
        label: &en_de("Legs of a route", "Abschnitte eines Wegs"),
        help: &en_de(
            "The shortest walk from the space to the nearest target, leg by leg in walking order: \
             a leg ends where the walk passes a door or an opening, steps onto another space or \
             connector or, with `turn`, changes direction. Of several walks as short, one is \
             told.",
            "Der kürzeste Weg vom Raum zum nächsten Ziel, Abschnitt für Abschnitt in Gehrichtung: \
             Ein Abschnitt endet, wo der Weg eine Tür oder Öffnung passiert, einen anderen Raum \
             oder eine Treppe betritt oder mit `turn` die Richtung ändert. Von mehreren gleich \
             kurzen Wegen wird einer genannt.",
        ),
    },
    fields: &[
        field(
            "route",
            MemberFieldKind::Number { dimension: None },
            &en_de("Route", "Weg"),
            &en_de(
                "Which walk it belongs to, counted from 1: more than one only with `doors`.",
                "Zu welchem Weg er gehört, ab 1 gezählt: mehrere nur mit `doors`.",
            ),
        ),
        field(
            "leg",
            MemberFieldKind::Number { dimension: None },
            &en_de("Leg", "Abschnitt"),
            &en_de(
                "Its place in the walk, counted from 1.",
                "Seine Stelle im Weg, ab 1 gezählt.",
            ),
        ),
        field(
            "last",
            MemberFieldKind::Truth,
            &en_de("Last leg", "Letzter Abschnitt"),
            &en_de("Whether it ends at the target.", "Ob er am Ziel endet."),
        ),
        field(
            "object",
            MemberFieldKind::Objects,
            &en_de("Leads over", "Führt über"),
            &en_de(
                "The space, stair or ramp it leads over.",
                "Der Raum, die Treppe oder die Rampe, über die er führt.",
            ),
        ),
        field(
            "own",
            MemberFieldKind::Truth,
            &en_de("Within the space", "Im Raum selbst"),
            &en_de(
                "Whether it leads over the checked space itself.",
                "Ob er über den geprüften Raum selbst führt.",
            ),
        ),
        field(
            "climbs",
            MemberFieldKind::Truth,
            &en_de("Climbs", "Steigt"),
            &en_de(
                "Whether it leads over a stair or a ramp.",
                "Ob er über eine Treppe oder Rampe führt.",
            ),
        ),
        field(
            "entrance",
            MemberFieldKind::Objects,
            &en_de("Entered by", "Betreten durch"),
            &en_de(
                "The door or opening it is entered by, none where there is none.",
                "Die Tür oder Öffnung, durch die er betreten wird; leer, wo es keine gibt.",
            ),
        ),
        field(
            "entrance_width",
            LENGTH,
            &en_de("Width of the entrance", "Breite des Zugangs"),
            &en_de(
                "The clear width of that door as stated, or of a bare opening; at most the \
                 opening's for a door stating none. `null` without an entrance.",
                "Die angegebene lichte Breite dieser Tür oder die einer Öffnung ohne Tür; bei \
                 einer Tür ohne Angabe höchstens die der Öffnung. `null` ohne Zugang.",
            ),
        ),
        field(
            "length",
            LENGTH,
            &en_de("Length", "Länge"),
            &en_de("How long the leg is.", "Wie lang der Abschnitt ist."),
        ),
        field(
            "walked",
            LENGTH,
            &en_de("Walked so far", "Bis dahin gegangen"),
            &en_de(
                "How far the walk has led at the end of the leg.",
                "Wie weit der Weg am Ende des Abschnitts geführt hat.",
            ),
        ),
        field(
            "one_way",
            LENGTH,
            &en_de("One direction only", "Nur eine Richtung"),
            &en_de(
                "How much of the leg lies before there is another way to a target: up to the last \
                 line across the way that every walk from the start to any target crosses.",
                "Wie viel des Abschnitts vor der Stelle liegt, ab der es einen anderen Weg zu \
                 einem Ziel gibt: bis zur letzten Linie quer über den Weg, die jeder Weg vom \
                 Anfang zu irgendeinem Ziel überschreitet.",
            ),
        ),
        field(
            "width",
            LENGTH,
            &en_de("Clear width", "Lichte Breite"),
            &en_de(
                "The clear width at the narrowest place it passes, or of the stair or ramp; `null` \
                 where it passes none. The entrance is told apart.",
                "Die lichte Breite an der schmalsten Stelle, die er passiert, oder die der Treppe \
                 oder Rampe; `null`, wo er keine passiert. Der Zugang wird getrennt genannt.",
            ),
        ),
        field(
            "step",
            LENGTH,
            &en_de("Step", "Stufe"),
            &en_de(
                "How much higher it starts than the leg before ended; negative downwards.",
                "Um wie viel höher er beginnt, als der vorige endete; negativ abwärts.",
            ),
        ),
        field(
            "rise",
            LENGTH,
            &en_de("Rise", "Anstieg"),
            &en_de(
                "How much higher it ends than it starts; negative downwards.",
                "Um wie viel höher er endet, als er beginnt; negativ abwärts.",
            ),
        ),
        field(
            "slope",
            MemberFieldKind::Number { dimension: None },
            &en_de("Slope", "Neigung"),
            &en_de(
                "Its rise over its length in plan, without sign.",
                "Anstieg durch Grundrisslänge, ohne Vorzeichen.",
            ),
        ),
        field(
            "turn",
            ANGLE,
            &en_de("Turn", "Richtungsänderung"),
            &en_de(
                "By how much the walk turns into it from the leg before.",
                "Um wie viel der Weg vom vorigen Abschnitt in ihn abbiegt.",
            ),
        ),
        START_X,
        START_Y,
        START_Z,
        END_X,
        END_Y,
        END_Z,
    ],
};

const FROM_AND: [MeasuredParameter; 10] = {
    let mut all = [MeasuredParameter {
        required: true,
        ..guard_kinds(
            "from",
            &en_de(
                "The spaces whose walks are followed: source kinds, or `@` a selector parameter \
                 of the rule. The other parameters say where each leads, as for `route_legs`.",
                "Die Räume, deren Wege verfolgt werden: Quellarten oder mit `@` ein \
                 Selektorparameter der Regel. Die anderen Parameter sagen wie bei `route_legs`, \
                 wohin jeder führt.",
            ),
        )
    }; 10];
    let mut index = 0;
    while index < PARAMETERS.len() {
        all[index + 1] = PARAMETERS[index];
        index += 1;
    }
    all
};

pub(super) const PASSING_ROUTES: MemberDescriptor = MemberDescriptor {
    list: MeasuredDescriptor {
        name: "passing_routes",
        parameters: &FROM_AND,
        label: &en_de("Routes passing here", "Hier verlaufende Wege"),
        help: &en_de(
            "For a space, a door, an opening or a connector, each walk out of the spaces `from` \
             names that leads over it or through it, with where it starts. A walk that is not \
             known may be one of them. Two such lists on one object tell whether two kinds of \
             ways meet there.",
            "Für einen Raum, eine Tür, eine Öffnung oder eine Treppe jeder Weg aus den mit `from` \
             genannten Räumen, der darüber oder hindurch führt, mit seinem Anfang. Ein nicht \
             bekannter Weg ist vielleicht einer davon. Zwei solche Listen an einem Objekt sagen, \
             ob sich dort zwei Arten von Wegen begegnen.",
        ),
        not_evaluated: &["the walks cannot be measured with the parameters given"],
        ..ROUTE_LEGS.list
    },
    fields: &[
        field(
            "start",
            MemberFieldKind::Objects,
            &en_de("Start", "Anfang"),
            &en_de(
                "The space the walk leads out of.",
                "Der Raum, aus dem der Weg führt.",
            ),
        ),
        field(
            "route",
            MemberFieldKind::Number { dimension: None },
            &en_de("Route", "Weg"),
            &en_de(
                "Which walk of that space, from 1, as in `route_legs`.",
                "Welcher Weg dieses Raums, ab 1, wie bei `route_legs`.",
            ),
        ),
        field(
            "leg",
            MemberFieldKind::Number { dimension: None },
            &en_de("Leg", "Abschnitt"),
            &en_de(
                "The first of its legs that leads over the object or enters by it, from 1.",
                "Der erste seiner Abschnitte, der über das Objekt führt oder durch es beginnt, \
                 ab 1.",
            ),
        ),
        field(
            "through",
            MemberFieldKind::Truth,
            &en_de("Through", "Hindurch"),
            &en_de(
                "Whether that leg enters by it, a door or an opening, rather than leading over it.",
                "Ob dieser Abschnitt durch das Objekt, eine Tür oder Öffnung, beginnt, statt \
                 darüber zu führen.",
            ),
        ),
        field(
            "walked",
            LENGTH,
            &en_de("Walked before", "Davor gegangen"),
            &en_de(
                "How far the walk is before that leg.",
                "Wie lang der Weg vor diesem Abschnitt ist.",
            ),
        ),
    ],
};
