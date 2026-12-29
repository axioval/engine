//! An alignment piece by piece (#635): the member lists `alignment_pieces`,
//! each stretch over which none of its laws changes, and `sight_distances`,
//! the least sight distance of every stretch.

use super::super::registry::{SIGHTS, STATIONS, en_de};
use super::super::{
    LocalizedText, MeasuredDescriptor, MeasuredExactness, MeasuredParameter, MeasuredParameterKind,
    MeasuredSubject,
};
use super::{LENGTH, MemberDescriptor, MemberField, RATIO, field};

const INDEX: MemberField = field(
    "index",
    RATIO,
    &en_de("Index", "Nummer"),
    &en_de(
        "Its place along the alignment, from 1.",
        "Sein Platz entlang der Achse, ab 1.",
    ),
);

const FROM: MemberField = field(
    "from",
    LENGTH,
    &en_de("From station", "Von Station"),
    &en_de(
        "The station it starts at.",
        "Die Station, an der es beginnt.",
    ),
);

const TO: MemberField = field(
    "to",
    LENGTH,
    &en_de("To station", "Bis Station"),
    &en_de(
        "The station it ends at, counted on from its start.",
        "Die Station, an der es endet, vom Anfang aus weitergezählt.",
    ),
);

const LENGTH_ALONG: MemberField = field(
    "length",
    LENGTH,
    &en_de("Length", "Länge"),
    &en_de("Its plan length.", "Seine Länge im Lageplan."),
);

/// The greatest length of a stretch.
const fn length_of(required: bool, help: &'static [LocalizedText]) -> MeasuredParameter {
    MeasuredParameter {
        key: "step",
        kind: MeasuredParameterKind::Length { minimum: 0.001 },
        required,
        default: None,
        help,
    }
}

pub(super) const PIECES: MemberDescriptor = MemberDescriptor {
    list: MeasuredDescriptor {
        name: "alignment_pieces",
        parameters: &[
            STATIONS[0],
            STATIONS[1],
            length_of(
                false,
                &en_de(
                    "The greatest length of a piece, in metres; a law changing over a longer one \
                     is cut, so that each value lies within closer bounds.",
                    "Die größte Länge eines Stücks in Metern; ein Gesetz, das sich über ein \
                     längeres ändert, wird geteilt, sodass jeder Wert in engeren Grenzen liegt.",
                ),
            ),
        ],
        dimension: None,
        services: &["alignment"],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            "the object is no alignment the service can read as a centreline",
            "the range runs backwards or beyond the alignment",
            "a law is one whose rate the service cannot bound (its fields)",
        ],
        label: &en_de("Pieces of an alignment", "Stücke einer Achse"),
        help: &en_de(
            "The alignment cut wherever the law of its curvature, gradient, vertical curvature or \
             cant changes and at station equations, in order along it: at both ends of each piece \
             and over all of it, what each of them and the height are there. A formula on \
             several of them holds along the whole alignment where it holds for every piece.",
            "Die Achse, geteilt, wo sich das Gesetz von Krümmung, Längsneigung, Krümmung der \
             Gradiente oder Überhöhung ändert, und an Fehlstationen, der Reihe nach: an beiden \
             Enden jedes Stücks und über das ganze Stück, wie groß jede davon und die Höhe dort \
             sind. Eine Formel über mehrere davon gilt entlang der ganzen Achse, wo sie für \
             jedes Stück gilt.",
        ),
    },
    fields: &[
        INDEX,
        FROM,
        TO,
        LENGTH_ALONG,
        field(
            "curvature",
            RATIO,
            &en_de("Curvature", "Krümmung"),
            &en_de(
                "The plan's curvature per metre, positive turning left: every value it takes over the piece.",
                "Die Krümmung im Lageplan je Meter, positiv nach links: jeder Wert, den sie über das Stück annimmt.",
            ),
        ),
        field(
            "curvature_start",
            RATIO,
            &en_de("Curvature at the start", "Krümmung am Anfang"),
            &en_de(
                "The same where the piece starts.",
                "Dieselbe am Anfang des Stücks.",
            ),
        ),
        field(
            "curvature_end",
            RATIO,
            &en_de("Curvature at the end", "Krümmung am Ende"),
            &en_de(
                "The same where the piece ends.",
                "Dieselbe am Ende des Stücks.",
            ),
        ),
        field(
            "gradient",
            RATIO,
            &en_de("Gradient", "Längsneigung"),
            &en_de(
                "The gradient line's rise over plan run: every value it takes over the piece.",
                "Die Steigung der Gradiente über der Lagelänge: jeder Wert, den sie über das Stück annimmt.",
            ),
        ),
        field(
            "gradient_start",
            RATIO,
            &en_de("Gradient at the start", "Längsneigung am Anfang"),
            &en_de(
                "The same where the piece starts.",
                "Dieselbe am Anfang des Stücks.",
            ),
        ),
        field(
            "gradient_end",
            RATIO,
            &en_de("Gradient at the end", "Längsneigung am Ende"),
            &en_de(
                "The same where the piece ends.",
                "Dieselbe am Ende des Stücks.",
            ),
        ),
        field(
            "vertical_curvature",
            RATIO,
            &en_de("Vertical curvature", "Krümmung der Gradiente"),
            &en_de(
                "The gradient line's curvature per metre, positive in a sag: every value it takes over the piece.",
                "Die Krümmung der Gradiente je Meter, positiv in einer Wanne: jeder Wert, den sie über das Stück annimmt.",
            ),
        ),
        field(
            "vertical_curvature_start",
            RATIO,
            &en_de(
                "Vertical curvature at the start",
                "Krümmung der Gradiente am Anfang",
            ),
            &en_de(
                "The same where the piece starts.",
                "Dieselbe am Anfang des Stücks.",
            ),
        ),
        field(
            "vertical_curvature_end",
            RATIO,
            &en_de(
                "Vertical curvature at the end",
                "Krümmung der Gradiente am Ende",
            ),
            &en_de(
                "The same where the piece ends.",
                "Dieselbe am Ende des Stücks.",
            ),
        ),
        field(
            "cant",
            LENGTH,
            &en_de("Cant", "Überhöhung"),
            &en_de(
                "The cant, unsigned, `null` where the alignment states none: every value it takes over the piece.",
                "Die Überhöhung ohne Vorzeichen, `null`, wo die Achse keine angibt: jeder Wert, den sie über das Stück annimmt.",
            ),
        ),
        field(
            "cant_start",
            LENGTH,
            &en_de("Cant at the start", "Überhöhung am Anfang"),
            &en_de(
                "The same where the piece starts.",
                "Dieselbe am Anfang des Stücks.",
            ),
        ),
        field(
            "cant_end",
            LENGTH,
            &en_de("Cant at the end", "Überhöhung am Ende"),
            &en_de(
                "The same where the piece ends.",
                "Dieselbe am Ende des Stücks.",
            ),
        ),
        field(
            "cant_ratio",
            RATIO,
            &en_de("Cant ratio", "Bezogene Überhöhung"),
            &en_de(
                "The cant over the rail head distance, unsigned, `null` where the alignment states none: every value it takes over the piece.",
                "Die Überhöhung über dem Schienenkopfabstand ohne Vorzeichen, `null`, wo die Achse keine angibt: jeder Wert, den sie über das Stück annimmt.",
            ),
        ),
        field(
            "cant_ratio_start",
            RATIO,
            &en_de("Cant ratio at the start", "Bezogene Überhöhung am Anfang"),
            &en_de(
                "The same where the piece starts.",
                "Dieselbe am Anfang des Stücks.",
            ),
        ),
        field(
            "cant_ratio_end",
            RATIO,
            &en_de("Cant ratio at the end", "Bezogene Überhöhung am Ende"),
            &en_de(
                "The same where the piece ends.",
                "Dieselbe am Ende des Stücks.",
            ),
        ),
        field(
            "height",
            LENGTH,
            &en_de("Height", "Höhe"),
            &en_de(
                "The height of the gradient line in the model: every value it takes over the piece.",
                "Die Höhe der Gradiente im Modell: jeder Wert, den sie über das Stück annimmt.",
            ),
        ),
        field(
            "height_start",
            LENGTH,
            &en_de("Height at the start", "Höhe am Anfang"),
            &en_de(
                "The same where the piece starts.",
                "Dieselbe am Anfang des Stücks.",
            ),
        ),
        field(
            "height_end",
            LENGTH,
            &en_de("Height at the end", "Höhe am Ende"),
            &en_de(
                "The same where the piece ends.",
                "Dieselbe am Ende des Stücks.",
            ),
        ),
    ],
};

pub(super) const SIGHT_DISTANCES: MemberDescriptor = MemberDescriptor {
    list: MeasuredDescriptor {
        name: "sight_distances",
        parameters: &SIGHTS,
        dimension: None,
        services: &["alignment", "type-hierarchy"],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            "the object is no alignment the service can read as a centreline",
            "a selected obstacle is unmeasured (the fields)",
            "a law is one whose gradient the service cannot bound (the fields)",
        ],
        label: &en_de(
            "Sight distances along a road",
            "Sichtweiten entlang einer Straße",
        ),
        help: &en_de(
            "The road cut into stretches no longer than `every`, in order along it, with the \
             least sight distance of every eye standing in each, as `available_sight_distance` \
             measures it: proven for every place of the stretch, not only at its ends.",
            "Die Straße, in Abschnitte von höchstens `every` geteilt, der Reihe nach, mit der \
             kleinsten Sichtweite aller Augpunkte darin, wie `available_sight_distance` sie misst: \
             für jede Stelle des Abschnitts bewiesen, nicht nur an seinen Enden.",
        ),
    },
    fields: &[
        INDEX,
        FROM,
        TO,
        LENGTH_ALONG,
        field(
            "distance",
            LENGTH,
            &en_de("Least sight distance", "Kleinste Sichtweite"),
            &en_de(
                "The least sight distance from any place of the stretch, `range` at most.",
                "Die kleinste Sichtweite von irgendeiner Stelle des Abschnitts, höchstens `range`.",
            ),
        ),
        field(
            "ahead",
            LENGTH,
            &en_de("Road ahead", "Straße voraus"),
            &en_de(
                "How far the alignment goes on beyond the stretch. No sight is measured past its \
                 end, so near it a rule asks for no more than this.",
                "Wie weit die Achse hinter dem Abschnitt weiterführt. Über ihr Ende hinaus wird \
                 keine Sicht gemessen; kurz davor verlangt eine Regel daher nicht mehr als das.",
            ),
        ),
    ],
};
