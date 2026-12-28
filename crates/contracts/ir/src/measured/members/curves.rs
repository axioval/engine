//! The member list `edge_curves`: how tightly the edges of a footprint curve.

use super::super::registry::en_de;
use super::super::{
    MeasuredDescriptor, MeasuredExactness, MeasuredParameter, MeasuredParameterKind,
    MeasuredSubject,
};
use super::{
    END_X, END_Y, KEY, LENGTH, MemberDescriptor, MemberFieldKind, START_X, START_Y, field,
};

pub(super) const EDGE_CURVES: MemberDescriptor = MemberDescriptor {
    list: MeasuredDescriptor {
        name: "edge_curves",
        parameters: &[
            MeasuredParameter {
                key: "chord",
                kind: MeasuredParameterKind::Length { minimum: 0.01 },
                required: true,
                default: None,
                help: &en_de(
                    "The length of the chord the edge's bulge is measured over, in metres. Take \
                     it no longer than twice the least radius asked for: a tighter bend is not \
                     told apart.",
                    "Die Länge der Sehne in Metern, über der die Wölbung des Rands gemessen wird. \
                     Sie sollte höchstens das Doppelte des verlangten Mindestradius sein: engere \
                     Bögen werden nicht unterschieden.",
                ),
            },
            MeasuredParameter {
                key: "corner",
                kind: MeasuredParameterKind::Angle { below: 180.0 },
                required: false,
                default: Some("45"),
                help: &en_de(
                    "The outline turning by more than this at one point is a corner, where one \
                     edge ends and the next begins, in degrees.",
                    "Knickt der Umriss an einem Punkt um mehr als diesen Winkel in Grad ab, ist \
                     das eine Ecke, an der ein Rand endet und der nächste beginnt.",
                ),
            },
        ],
        dimension: None,
        services: &["plan-span"],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &["the plan-span service does not trace the outline"],
        label: &en_de("Edge curves", "Randbögen"),
        help: &en_de(
            "The curves of the edges of the object's footprint, as of a ramp or a lane: for each \
             edge between two corners its tightest curve to either side. The radius is that of \
             the arc bulging as far off a chord of `chord` metres as the edge does where it does \
             so most, an interval that holds the true one. A straight edge has no member; one \
             known too coarsely to tell is a possible member with a large radius.",
            "Die Bögen der Ränder des Grundrisses, etwa einer Rampe oder Fahrspur: für jeden Rand \
             zwischen zwei Ecken sein engster Bogen nach jeder Seite. Der Radius ist der des \
             Kreisbogens, der sich über einer Sehne von `chord` Metern so weit wölbt wie der Rand \
             an seiner stärksten Stelle, ein Intervall, das den wahren Wert enthält. Ein gerader \
             Rand hat kein Element; einer, der dafür zu grob bekannt ist, ist ein mögliches \
             Element mit großem Radius.",
        ),
    },
    fields: &[
        field(
            "side",
            MemberFieldKind::Text,
            &en_de("Side", "Seite"),
            &en_de(
                "`inner` for the inside of a bend, `outer` for its outside.",
                "`inner` für die Innenseite einer Kurve, `outer` für ihre Außenseite.",
            ),
        ),
        field(
            "radius",
            LENGTH,
            &en_de("Radius", "Radius"),
            &en_de(
                "The least radius of the curve; a million metres stands for a straight edge.",
                "Der kleinste Radius des Bogens; eine Million Meter steht für einen geraden Rand.",
            ),
        ),
        field(
            "length",
            LENGTH,
            &en_de("Edge length", "Randlänge"),
            &en_de(
                "The length of the whole edge from corner to corner.",
                "Die Länge des ganzen Rands von Ecke zu Ecke.",
            ),
        ),
        field(
            "place",
            MemberFieldKind::Text,
            &en_de("Place", "Lage"),
            &en_de(
                "Where the edge curves most tightly: `curve at (x, y)`, in metres.",
                "Wo der Rand am engsten gebogen ist: `curve at (x, y)`, in Metern.",
            ),
        ),
        START_X,
        START_Y,
        END_X,
        END_Y,
        KEY,
    ],
};
