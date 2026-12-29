//! A body's sections all along an alignment (#642): the member list
//! `sections_along`.

use super::super::registry::{STATIONS, en_de};
use super::super::{
    MeasuredDescriptor, MeasuredExactness, MeasuredParameter, MeasuredParameterKind,
    MeasuredSubject,
};
use super::{AREA, LENGTH, MemberDescriptor, MemberFieldKind, field, guard_kinds};

pub(super) const SECTIONS_ALONG: MemberDescriptor = MemberDescriptor {
    list: MeasuredDescriptor {
        name: "sections_along",
        parameters: &[
            MeasuredParameter {
                required: true,
                ..guard_kinds(
                    "alignment",
                    &en_de(
                        "The alignments the sections stand square to: source kinds, or `@` a \
                         selector parameter of the rule.",
                        "Die Achsen, zu denen die Schnitte quer stehen: Quellarten oder mit `@` ein \
                         Selektorparameter der Regel.",
                    ),
                )
            },
            STATIONS[0],
            STATIONS[1],
            MeasuredParameter {
                key: "inset",
                kind: MeasuredParameterKind::Length { minimum: 0.0 },
                required: false,
                default: Some("0.01"),
                help: &en_de(
                    "How much of either end of a stretch is left out, in metres and at most a \
                     quarter of it: a skew end narrows to nothing.",
                    "Wie viel an jedem Ende einer Strecke außer Betracht bleibt, in Metern und \
                     höchstens ein Viertel davon: Ein schräges Ende läuft spitz aus.",
                ),
            },
        ],
        dimension: None,
        services: &["alignment", "type-hierarchy"],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            "the object has no closed body, or the alignment cannot be read",
            "the body reaches the centre of a bend, or lies beside two stretches at once",
            "the alignment turns on the spot within the range",
            "whether an alignment is selected is undecided",
        ],
        label: &en_de(
            "Sections along an alignment",
            "Schnitte entlang einer Achse",
        ),
        help: &en_de(
            "The object's own body in every section along an alignment, one member for each \
             stretch it lies beside without a break: how wide, how high and how large its section \
             is at the least and the greatest, how high its underside lies, and where. Nothing is \
             sampled, so a notch between two stations is found.",
            "Der Körper des Objekts in jedem Schnitt entlang einer Achse, ein Glied je Strecke, die \
             er ohne Lücke begleitet: wie breit, wie hoch und wie groß sein Schnitt mindestens und \
             höchstens ist, wie hoch seine Unterseite liegt, und wo. Nichts wird nur an \
             Stichproben gemessen, eine Kerbe zwischen zwei Stationen wird also gefunden.",
        ),
    },
    fields: &[
        field(
            "along",
            MemberFieldKind::Objects,
            &en_de("Alignment", "Achse"),
            &en_de("The alignment.", "Die Achse."),
        ),
        field(
            "start",
            LENGTH,
            &en_de("Start", "Anfang"),
            &en_de(
                "The station the stretch starts at.",
                "Die Station, an der die Strecke beginnt.",
            ),
        ),
        field(
            "end",
            LENGTH,
            &en_de("End", "Ende"),
            &en_de(
                "The station the stretch ends at.",
                "Die Station, an der die Strecke endet.",
            ),
        ),
        field(
            "least_width",
            LENGTH,
            &en_de("Least width", "Kleinste Breite"),
            &en_de(
                "The least over the stretch: from one side to the other, level and square to the alignment.",
                "Kleinste über die Strecke: von einer Seite zur anderen, waagerecht und quer zur Achse.",
            ),
        ),
        field(
            "least_width_station",
            LENGTH,
            &en_de("Station of the least width", "Station: kleinste Breite"),
            &en_de(
                "A station where it is so.",
                "Eine Station, an der es so ist.",
            ),
        ),
        field(
            "greatest_width",
            LENGTH,
            &en_de("Greatest width", "Größte Breite"),
            &en_de(
                "The greatest over the stretch: from one side to the other, level and square to the alignment.",
                "Größte über die Strecke: von einer Seite zur anderen, waagerecht und quer zur Achse.",
            ),
        ),
        field(
            "greatest_width_station",
            LENGTH,
            &en_de("Station of the greatest width", "Station: größte Breite"),
            &en_de(
                "A station where it is so.",
                "Eine Station, an der es so ist.",
            ),
        ),
        field(
            "least_height",
            LENGTH,
            &en_de("Least height", "Kleinste Höhe"),
            &en_de(
                "The least over the stretch: from the underside to the top.",
                "Kleinste über die Strecke: von der Unterseite zur Oberseite.",
            ),
        ),
        field(
            "least_height_station",
            LENGTH,
            &en_de("Station of the least height", "Station: kleinste Höhe"),
            &en_de(
                "A station where it is so.",
                "Eine Station, an der es so ist.",
            ),
        ),
        field(
            "greatest_height",
            LENGTH,
            &en_de("Greatest height", "Größte Höhe"),
            &en_de(
                "The greatest over the stretch: from the underside to the top.",
                "Größte über die Strecke: von der Unterseite zur Oberseite.",
            ),
        ),
        field(
            "greatest_height_station",
            LENGTH,
            &en_de("Station of the greatest height", "Station: größte Höhe"),
            &en_de(
                "A station where it is so.",
                "Eine Station, an der es so ist.",
            ),
        ),
        field(
            "least_area",
            AREA,
            &en_de("Least area", "Kleinste Fläche"),
            &en_de(
                "The least over the stretch: how much of the section the body fills.",
                "Kleinste über die Strecke: wie viel des Schnitts der Körper füllt.",
            ),
        ),
        field(
            "least_area_station",
            LENGTH,
            &en_de("Station of the least area", "Station: kleinste Fläche"),
            &en_de(
                "A station where it is so.",
                "Eine Station, an der es so ist.",
            ),
        ),
        field(
            "greatest_area",
            AREA,
            &en_de("Greatest area", "Größte Fläche"),
            &en_de(
                "The greatest over the stretch: how much of the section the body fills.",
                "Größte über die Strecke: wie viel des Schnitts der Körper füllt.",
            ),
        ),
        field(
            "greatest_area_station",
            LENGTH,
            &en_de("Station of the greatest area", "Station: größte Fläche"),
            &en_de(
                "A station where it is so.",
                "Eine Station, an der es so ist.",
            ),
        ),
        field(
            "least_underside",
            LENGTH,
            &en_de("Least underside", "Kleinste Unterseite"),
            &en_de(
                "The least over the stretch: how high the lowest place of the section lies above the alignment; negative below it.",
                "Kleinste über die Strecke: wie hoch die tiefste Stelle des Schnitts über der Achse liegt; negativ darunter.",
            ),
        ),
        field(
            "least_underside_station",
            LENGTH,
            &en_de(
                "Station of the least underside",
                "Station: kleinste Unterseite",
            ),
            &en_de(
                "A station where it is so.",
                "Eine Station, an der es so ist.",
            ),
        ),
        field(
            "greatest_underside",
            LENGTH,
            &en_de("Greatest underside", "Größte Unterseite"),
            &en_de(
                "The greatest over the stretch: how high the lowest place of the section lies above the alignment; negative below it.",
                "Größte über die Strecke: wie hoch die tiefste Stelle des Schnitts über der Achse liegt; negativ darunter.",
            ),
        ),
        field(
            "greatest_underside_station",
            LENGTH,
            &en_de(
                "Station of the greatest underside",
                "Station: größte Unterseite",
            ),
            &en_de(
                "A station where it is so.",
                "Eine Station, an der es so ist.",
            ),
        ),
    ],
};
