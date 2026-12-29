//! Whether an object's body is closed and in one piece (#660): the member list
//! `body_quality`.

use super::super::registry::en_de;
use super::super::{MeasuredDescriptor, MeasuredExactness, MeasuredSubject};
use super::{MemberDescriptor, RATIO, TRUTH, field};

pub(super) const BODY_QUALITY: MemberDescriptor = MemberDescriptor {
    list: MeasuredDescriptor {
        name: "body_quality",
        parameters: &[],
        dimension: None,
        services: &["triangle-count"],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            "the object has a body that could not be meshed, or whose mesh cannot be read",
        ],
        label: &en_de("Body quality", "Körperqualität"),
        help: &en_de(
            "Whether the object's body is closed and in one piece, as one member; none without a \
             body. Edges and faces are those of the mesh made of the body, so their number \
             depends on it; that there are none does not.",
            "Ob der Körper geschlossen ist und aus einem Stück besteht, als ein Element; keines \
             ohne Körper. Kanten und Flächen sind die des aus dem Körper erzeugten Netzes, ihre \
             Anzahl hängt also davon ab, nicht aber, dass es keine gibt.",
        ),
    },
    fields: &[
        field(
            "closed",
            TRUTH,
            &en_de("Closed", "Geschlossen"),
            &en_de(
                "Whether every part encloses a volume.",
                "Ob jeder Teil ein Volumen umschließt.",
            ),
        ),
        field(
            "open_edges",
            RATIO,
            &en_de("Open edges", "Offene Kanten"),
            &en_de(
                "How many edges no other face carries on from, or only one the wrong way round.",
                "Wie viele Kanten keine andere Fläche fortsetzt oder nur eine verkehrt herum \
                 liegende.",
            ),
        ),
        field(
            "pieces",
            RATIO,
            &en_de("Pieces", "Teile"),
            &en_de(
                "How many parts do not touch; a hollow within one is none of its own.",
                "Wie viele Teile sich nicht berühren; ein Hohlraum in einem zählt nicht eigens.",
            ),
        ),
        field(
            "crossings",
            RATIO,
            &en_de("Crossings", "Durchdringungen"),
            &en_de(
                "How many pairs of faces cross, or lie on one another facing the same way. Of a \
                 curved body, whose faces are drawn in chords, up to so many.",
                "Wie viele Flächenpaare sich durchdringen oder gleich gerichtet aufeinander \
                 liegen. Bei gekrümmten Körpern, deren Flächen aus Sehnen bestehen, bis zu so \
                 viele.",
            ),
        ),
        field(
            "flat_faces",
            RATIO,
            &en_de("Faces without area", "Flächen ohne Inhalt"),
            &en_de(
                "How many faces have no area.",
                "Wie viele Flächen keinen Inhalt haben.",
            ),
        ),
    ],
};
