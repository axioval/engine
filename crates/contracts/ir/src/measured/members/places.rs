//! Where a member lies (#621): the fields every list stating a place names
//! alike, in metres and the coordinates of the model, and which lists give
//! their members a key that lasts.
//!
//! A place along something has a start and an end (`start_x` … `end_z`), one
//! at a point its position (`x`, `y`, `z`).

use serde::Serialize;

use super::super::registry::en_de;
use super::super::{LocalizedText, MeasuredParameter, MeasuredParameterKind};
use super::{LENGTH, MemberDescriptor, MemberField, MemberFieldKind, field};

/// A key its member keeps when the same model is delivered again, whatever
/// its entities are numbered and in whatever order they stand.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MemberKey {
    /// The field that states it: unique among the members of one object, not
    /// beyond them.
    pub field: &'static str,
    /// The parameter a request states to have it; without it the key is not
    /// evaluated.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub with: Option<&'static str>,
    /// What it is derived from, and so what changes it.
    pub derived_from: &'static [LocalizedText],
}

/// The lists whose members have a key that lasts. A list not named here has
/// none: its members are told apart only by their place in the list.
const KEYS: &[(&str, MemberKey)] = &[
    (
        "barrier_openings",
        MemberKey {
            field: "key",
            with: None,
            derived_from: &en_de(
                "Where the straight run of the barrier begins and ends in plan, each coordinate of the model to the millimetre; not which of its openings is the largest.",
                "Anfang und Ende des geraden Abschnitts der Umwehrung im Grundriss, jede Koordinate im Modell auf den Millimeter; nicht, welche seiner Öffnungen die größte ist.",
            ),
        },
    ),
    (
        "edge_curves",
        MemberKey {
            field: "key",
            with: None,
            derived_from: &en_de(
                "The side the edge curves to and where the edge starts and ends, each \
                 coordinate of the model to the millimetre.",
                "Die Seite, nach der sich der Rand wölbt, und Anfang und Ende des Rands, jede \
                 Koordinate im Modell auf den Millimeter.",
            ),
        },
    ),
    (
        "footholds",
        MemberKey {
            field: "key",
            with: None,
            derived_from: &en_de(
                "Where the foothold begins and ends, each coordinate of the model to the millimetre; not how deep it is.",
                "Anfang und Ende des Auftritts, jede Koordinate im Modell auf den Millimeter; nicht, wie tief er ist.",
            ),
        },
    ),
    (
        "flight_sides",
        MemberKey {
            field: "key",
            with: None,
            derived_from: &en_de(
                "Where the side starts and ends, each coordinate of the model to the \
                 millimetre; neither what stands there nor how the model numbers it.",
                "Anfang und Ende der Seite, jede Koordinate im Modell auf den Millimeter; weder \
                 was dort steht noch wie das Modell es nummeriert.",
            ),
        },
    ),
    (
        "guard_edges",
        MemberKey {
            field: "key",
            with: Some("corner"),
            derived_from: &en_de(
                "Where the stretch starts and ends, each coordinate of the model to the \
                 millimetre; neither what stands there nor how the model numbers it.",
                "Anfang und Ende des Abschnitts, jede Koordinate im Modell auf den Millimeter; \
                 weder was dort steht noch wie das Modell es nummeriert.",
            ),
        },
    ),
    (
        "handrail_ends",
        MemberKey {
            field: "key",
            with: None,
            derived_from: &en_de(
                "The centre of the end, each coordinate of the model to the millimetre; not \
                 what it meets.",
                "Die Mitte des Endes, jede Koordinate im Modell auf den Millimeter; nicht, \
                 worauf es trifft.",
            ),
        },
    ),
    (
        "narrow_places",
        MemberKey {
            field: "key",
            with: None,
            derived_from: &en_de(
                "The middle of the way where it is narrowest, each coordinate of the model to \
                 the millimetre; not how narrow it is or what stands there.",
                "Die Mitte des Wegs, wo er am schmalsten ist, jede Koordinate im Modell auf den \
                 Millimeter; nicht, wie schmal er ist oder was dort steht.",
            ),
        },
    ),
    (
        "steps",
        MemberKey {
            field: "key",
            with: None,
            derived_from: &en_de(
                "The two ends of the step's nosing, each coordinate of the model to the millimetre; not its number in the flight.",
                "Die beiden Enden der Stufenvorderkante, jede Koordinate im Modell auf den Millimeter; nicht ihre Nummer im Lauf.",
            ),
        },
    ),
];

impl MemberDescriptor {
    /// The key its members keep when the model is delivered again, `None`
    /// for a list without one.
    #[must_use]
    pub fn lasting_key(&self) -> Option<MemberKey> {
        KEYS.iter()
            .find(|(list, _)| *list == self.list.name)
            .map(|(_, key)| *key)
    }
}

const fn coordinate(
    name: &'static str,
    label: &'static [LocalizedText],
    help: &'static [LocalizedText],
) -> MemberField {
    field(name, LENGTH, label, help)
}

pub(super) const START_X: MemberField = coordinate(
    "start_x",
    &en_de("Start, x", "Anfang, x"),
    &en_de(
        "The x coordinate of its start in the model.",
        "Die x-Koordinate des Anfangs im Modell.",
    ),
);
pub(super) const START_Y: MemberField = coordinate(
    "start_y",
    &en_de("Start, y", "Anfang, y"),
    &en_de(
        "The y coordinate of its start in the model.",
        "Die y-Koordinate des Anfangs im Modell.",
    ),
);
pub(super) const START_Z: MemberField = coordinate(
    "start_z",
    &en_de("Start, z", "Anfang, z"),
    &en_de(
        "The height of its start in the model.",
        "Die Höhe des Anfangs im Modell.",
    ),
);
pub(super) const END_X: MemberField = coordinate(
    "end_x",
    &en_de("End, x", "Ende, x"),
    &en_de(
        "The x coordinate of its end in the model.",
        "Die x-Koordinate des Endes im Modell.",
    ),
);
pub(super) const END_Y: MemberField = coordinate(
    "end_y",
    &en_de("End, y", "Ende, y"),
    &en_de(
        "The y coordinate of its end in the model.",
        "Die y-Koordinate des Endes im Modell.",
    ),
);
pub(super) const END_Z: MemberField = coordinate(
    "end_z",
    &en_de("End, z", "Ende, z"),
    &en_de(
        "The height of its end in the model.",
        "Die Höhe des Endes im Modell.",
    ),
);
pub(super) const X: MemberField = coordinate(
    "x",
    &en_de("Position, x", "Lage, x"),
    &en_de(
        "Its x coordinate in the model.",
        "Seine x-Koordinate im Modell.",
    ),
);
pub(super) const Y: MemberField = coordinate(
    "y",
    &en_de("Position, y", "Lage, y"),
    &en_de(
        "Its y coordinate in the model.",
        "Seine y-Koordinate im Modell.",
    ),
);
pub(super) const Z: MemberField = coordinate(
    "z",
    &en_de("Position, z", "Lage, z"),
    &en_de("Its height in the model.", "Seine Höhe im Modell."),
);
pub(super) const PLACE_LENGTH: MemberField = coordinate(
    "length",
    &en_de("Length", "Länge"),
    &en_de(
        "How long it is, along itself.",
        "Wie lang es ist, an ihm entlang gemessen.",
    ),
);
pub(super) const KEY: MemberField = field(
    "key",
    MemberFieldKind::Text,
    &en_de("Lasting key", "Bleibender Schlüssel"),
    &en_de(
        "A key it keeps when the model is delivered again, unique among the members of the \
         object; not evaluated where a coordinate lies too close to a rounding step to tell.",
        "Ein Schlüssel, den es bei einer erneuten Lieferung des Modells behält, eindeutig unter \
         den Elementen des Objekts; nicht auswertbar, wo eine Koordinate zu nah an einer \
         Rundungsgrenze liegt.",
    ),
);

/// Where a corner of an outline ends a stretch.
const CORNER: MeasuredParameter = MeasuredParameter {
    key: "corner",
    kind: MeasuredParameterKind::Angle { below: 180.0 },
    required: false,
    default: None,
    help: &en_de(
        "The outline turning by more than this at one point, in degrees, is a corner, where one \
         stretch ends and the next begins; without it a stretch runs on around corners and no \
         edge has a lasting `key`.",
        "Knickt der Umriss an einem Punkt um mehr als diesen Winkel in Grad ab, ist das eine \
         Ecke, an der ein Abschnitt endet und der nächste beginnt; ohne Angabe läuft ein \
         Abschnitt um Ecken weiter, und keine Kante hat einen bleibenden `key`.",
    ),
};

/// `parameters` with the corner a stretch ends at last.
pub(super) const fn cornered<const N: usize, const M: usize>(
    parameters: &[MeasuredParameter; N],
) -> [MeasuredParameter; M] {
    assert!(M == N + 1);
    let mut all = [CORNER; M];
    let mut index = 0;
    while index < N {
        all[index] = parameters[index];
        index += 1;
    }
    all
}

#[cfg(test)]
mod tests {
    use super::super::MEASURED_MEMBERS;
    use super::*;

    /// A key is declared of registered lists only, whose members state it
    /// as text, with a parameter the list takes; a field named so without a
    /// declaration would be a key nobody vouches for.
    #[test]
    fn a_lasting_key_is_declared_where_it_is_stated() {
        for (list, key) in KEYS {
            let members = MEASURED_MEMBERS
                .iter()
                .find(|members| members.list.name == *list)
                .unwrap_or_else(|| panic!("`{list}` is not registered"));
            assert_eq!(
                members.field(key.field).map(|field| field.kind),
                Some(MemberFieldKind::Text)
            );
            if let Some(with) = key.with {
                assert!(!members.list.parameter(with).unwrap().required, "{list}");
            }
        }
        for members in MEASURED_MEMBERS {
            assert_eq!(
                members.field("key").is_some(),
                members.lasting_key().is_some(),
                "{}",
                members.list.name
            );
        }
    }
}
