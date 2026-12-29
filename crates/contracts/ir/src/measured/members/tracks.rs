//! How two alignments lie to one another (#653): the member lists
//! `alignment_crossings` and `alignment_spacing`.

use super::super::registry::{STATIONS, en_de};
use super::super::{MeasuredDescriptor, MeasuredExactness, MeasuredParameter, MeasuredSubject};
use super::places::{X, Y};
use super::{ANGLE, LENGTH, MemberDescriptor, MemberField, MemberFieldKind, field, guard_kinds};

const TO: MeasuredParameter = MeasuredParameter {
    required: true,
    ..guard_kinds(
        "with",
        &en_de(
            "The other alignments: source kinds, or `@` a selector parameter of the rule.",
            "Die anderen Achsen: Quellarten oder mit `@` ein Selektorparameter der Regel.",
        ),
    )
};

const OTHER: MemberField = field(
    "other",
    MemberFieldKind::Objects,
    &en_de("Other alignment", "Andere Achse"),
    &en_de("The other alignment.", "Die andere Achse."),
);

const STATION: MemberField = field(
    "station",
    LENGTH,
    &en_de("Station", "Station"),
    &en_de(
        "The station of the alignment they cross at.",
        "Die Station der Achse, an der sie sich kreuzen.",
    ),
);

pub(super) const ALIGNMENT_CROSSINGS: MemberDescriptor = MemberDescriptor {
    list: MeasuredDescriptor {
        name: "alignment_crossings",
        parameters: &[TO, STATIONS[0], STATIONS[1]],
        dimension: None,
        services: &["alignment", "type-hierarchy"],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            "one of the alignments cannot be read",
            "whether an alignment is selected is undecided",
        ],
        label: &en_de("Crossings of alignments", "Kreuzungen von Achsen"),
        help: &en_de(
            "Every place where the alignment crosses another in plan, or meets its end: a level \
             crossing, a junction, a bridge. A place where the two only come within rounding of \
             one another, or run along one another, may be one.",
            "Jede Stelle, an der die Achse eine andere im Grundriss kreuzt oder auf ihr Ende \
             trifft: ein Bahnübergang, eine Einmündung, eine Brücke. Eine Stelle, an der sich \
             beide nur bis auf Rundung nähern oder aufeinander verlaufen, ist vielleicht eine.",
        ),
    },
    fields: &[
        OTHER,
        STATION,
        field(
            "other_station",
            LENGTH,
            &en_de("Other station", "Andere Station"),
            &en_de(
                "The station of the other alignment there.",
                "Die Station der anderen Achse dort.",
            ),
        ),
        field(
            "angle",
            ANGLE,
            &en_de("Angle", "Winkel"),
            &en_de(
                "The acute angle they cross at; a right angle at most.",
                "Der spitze Winkel, unter dem sie sich kreuzen; höchstens ein rechter.",
            ),
        ),
        field(
            "height",
            LENGTH,
            &en_de("Height above", "Höhe darüber"),
            &en_de(
                "How much higher the other alignment lies there; negative below.",
                "Um wie viel die andere Achse dort höher liegt; negativ darunter.",
            ),
        ),
        X,
        Y,
    ],
};

pub(super) const ALIGNMENT_SPACING: MemberDescriptor = MemberDescriptor {
    list: MeasuredDescriptor {
        name: "alignment_spacing",
        parameters: &[TO, STATIONS[0], STATIONS[1]],
        dimension: None,
        services: &["alignment", "type-hierarchy"],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            "one of the alignments cannot be read",
            "whether an alignment is selected is undecided",
        ],
        label: &en_de("Spacing of alignments", "Abstand von Achsen"),
        help: &en_de(
            "For each other alignment, how far the alignment runs from it in plan: from each of \
             its places to the nearest of the other.",
            "Zu jeder anderen Achse, wie weit die Achse im Grundriss von ihr entfernt verläuft: \
             von jeder ihrer Stellen zur nächsten der anderen.",
        ),
    },
    fields: &[
        OTHER,
        field(
            "least",
            LENGTH,
            &en_de("Least distance", "Kleinster Abstand"),
            &en_de("The least of them.", "Der kleinste davon."),
        ),
        field(
            "least_station",
            LENGTH,
            &en_de("Station of the least", "Station des kleinsten"),
            &en_de(
                "A station where it is so.",
                "Eine Station, an der er vorkommt.",
            ),
        ),
        field(
            "greatest",
            LENGTH,
            &en_de("Greatest distance", "Größter Abstand"),
            &en_de("The greatest of them.", "Der größte davon."),
        ),
        field(
            "greatest_station",
            LENGTH,
            &en_de("Station of the greatest", "Station des größten"),
            &en_de(
                "A station where it is so.",
                "Eine Station, an der er vorkommt.",
            ),
        ),
    ],
};
