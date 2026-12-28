//! The member lists of what a barrier leaves open (#628): its largest
//! openings and the parts to stand on.

use super::super::registry::en_de;
use super::super::{
    LocalizedText, MeasuredDescriptor, MeasuredExactness, MeasuredParameter, MeasuredParameterKind,
    MeasuredSubject,
};
use super::{ANGLE, LENGTH, MemberDescriptor, MemberFieldKind, field, guard_kinds};

const fn metres(
    key: &'static str,
    default: Option<&'static str>,
    help: &'static [LocalizedText],
) -> MeasuredParameter {
    MeasuredParameter {
        key,
        kind: MeasuredParameterKind::Length { minimum: 0.0 },
        required: false,
        default,
        help,
    }
}

const OVER: MeasuredParameter = MeasuredParameter {
    required: true,
    ..guard_kinds(
        "over",
        &en_de(
            "The surfaces the barrier stands on or beside, whose tops heights are taken from: \
             source kinds, or `@` a selector parameter of the rule.",
            "Die Flächen, auf oder neben denen die Umwehrung steht und von deren Oberseiten aus \
             Höhen zählen: Quellarten oder mit `@` ein Selektorparameter der Regel.",
        ),
    )
};
const FROM: MeasuredParameter = metres(
    "from",
    Some("0"),
    &en_de(
        "The lower end of the height band above the surfaces, in metres.",
        "Das untere Ende des Höhenbereichs über den Flächen in Metern.",
    ),
);
const TO: MeasuredParameter = metres(
    "to",
    None,
    &en_de(
        "The upper end of the height band, in metres; without it the band is open upwards.",
        "Das obere Ende des Höhenbereichs in Metern; ohne Angabe ist er nach oben offen.",
    ),
);
const REACH: MeasuredParameter = metres(
    "reach",
    Some("0.3"),
    &en_de(
        "How far beside the barrier a surface may end, in metres.",
        "Wie weit neben der Umwehrung eine Fläche enden darf, in Metern.",
    ),
);
const OVERHANG: MeasuredParameter = metres(
    "overhang",
    Some("0.3"),
    &en_de(
        "How far a handrail may reach past the last upright without that end counting, in \
         metres.",
        "Wie weit ein Handlauf über den letzten Pfosten hinausreichen darf, ohne dass dieses \
         Ende zählt, in Metern.",
    ),
);

const BARRIER_REFUSED: &[&str] = &[
    "no selected surface lies beneath or beside part of the barrier",
    "the barrier or a surface has no measured body",
    "the barrier runs along no straight line",
    "an object the selection cannot decide may lie beneath",
];
const GUARD_SERVICES: &[&str] = &["guard", "proximity", "type-hierarchy"];

pub(super) const BARRIER_OPENINGS: MemberDescriptor = MemberDescriptor {
    list: MeasuredDescriptor {
        name: "barrier_openings",
        parameters: &[OVER, FROM, TO, REACH, OVERHANG],
        dimension: None,
        services: GUARD_SERVICES,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: BARRIER_REFUSED,
        label: &en_de("Barrier openings", "Öffnungen der Umwehrung"),
        help: &en_de(
            "For each straight run of a railing or parapet, whether one body or many, its \
             largest opening that reaches into the height band: the largest sphere that passes \
             and the clear width between the bars to either side. A run without an opening, of \
             glass or a wall, has a sphere of zero. A part that could not be measured is a \
             possible member that says why.",
            "Für jeden geraden Abschnitt eines Geländers oder einer Brüstung, ob ein Körper oder \
             viele, die größte Öffnung, die in den Höhenbereich reicht: die größte Kugel, die \
             hindurchpasst, und die lichte Weite zwischen den Stäben zu beiden Seiten. Ein \
             Abschnitt ohne Öffnung, aus Glas oder als Wand, hat eine Kugel von null. Ein Teil, \
             der nicht gemessen werden konnte, ist ein mögliches Element und nennt den Grund.",
        ),
    },
    fields: &[
        field(
            "sphere",
            LENGTH,
            &en_de("Largest sphere", "Größte Kugel"),
            &en_de(
                "The diameter of the largest sphere that passes through the run.",
                "Der Durchmesser der größten Kugel, die durch den Abschnitt passt.",
            ),
        ),
        field(
            "width",
            LENGTH,
            &en_de("Clear width", "Lichte Weite"),
            &en_de(
                "The clear width along the run between what stands to either side of that \
                 sphere, such as neighbouring bars.",
                "Die lichte Weite entlang des Abschnitts zwischen dem, was zu beiden Seiten \
                 dieser Kugel steht, etwa benachbarten Stäben.",
            ),
        ),
        field(
            "height",
            LENGTH,
            &en_de("Clear height", "Lichte Höhe"),
            &en_de(
                "The clear height between what lies below and above that sphere.",
                "Die lichte Höhe zwischen dem, was unter und über dieser Kugel liegt.",
            ),
        ),
        field(
            "run_length",
            LENGTH,
            &en_de("Run length", "Abschnittslänge"),
            &en_de("The length of the run.", "Die Länge des Abschnitts."),
        ),
        field(
            "place",
            MemberFieldKind::Text,
            &en_de("Place", "Lage"),
            &en_de(
                "The middle of the opening: `opening at (x, y, z)`, in metres.",
                "Die Mitte der Öffnung: `opening at (x, y, z)`, in Metern.",
            ),
        ),
    ],
};

pub(super) const FOOTHOLDS: MemberDescriptor = MemberDescriptor {
    list: MeasuredDescriptor {
        name: "footholds",
        parameters: &[
            OVER,
            FROM,
            TO,
            metres(
                "depth",
                Some("0.01"),
                &en_de(
                    "The least depth of a foothold, in metres; shallower ledges are left out.",
                    "Die geringste Tiefe eines Auftritts in Metern; schmalere Kanten entfallen.",
                ),
            ),
            metres(
                "clear",
                Some("0.05"),
                &en_de(
                    "The height that must be clear above it, in metres.",
                    "Die Höhe in Metern, die darüber frei sein muss.",
                ),
            ),
            MeasuredParameter {
                key: "slope",
                kind: MeasuredParameterKind::Angle { below: 90.0 },
                required: false,
                default: Some("45"),
                help: &en_de(
                    "The steepest a foothold may be, in degrees.",
                    "Die größte Neigung eines Auftritts in Grad.",
                ),
            },
            REACH,
            OVERHANG,
        ],
        dimension: None,
        services: GUARD_SERVICES,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: BARRIER_REFUSED,
        label: &en_de("Footholds", "Auftritte"),
        help: &en_de(
            "The parts of a railing or parapet within the height band that one can stand on, \
             whether it is one body or many: rails, ledges and the tops of infill, each as long \
             as it is deep enough and free above. A part that could not be measured, or may be \
             too shallow, is a possible member.",
            "Die Teile eines Geländers oder einer Brüstung im Höhenbereich, auf die man treten \
             kann, ob ein Körper oder viele: Holme, Absätze und Oberkanten der Füllung, jeder so \
             lang, wie er tief genug und darüber frei ist. Ein Teil, der nicht gemessen werden \
             konnte oder vielleicht zu schmal ist, ist ein mögliches Element.",
        ),
    },
    fields: &[
        field(
            "height",
            LENGTH,
            &en_de("Height", "Höhe"),
            &en_de(
                "Its least height above the surface at the same place.",
                "Seine geringste Höhe über der Fläche an derselben Stelle.",
            ),
        ),
        field(
            "height_highest",
            LENGTH,
            &en_de("Greatest height", "Größte Höhe"),
            &en_de(
                "Its greatest height above the surface at the same place.",
                "Seine größte Höhe über der Fläche an derselben Stelle.",
            ),
        ),
        field(
            "depth",
            LENGTH,
            &en_de("Depth", "Tiefe"),
            &en_de(
                "How deep it is across the barrier, where it is deepest.",
                "Wie tief er quer zur Umwehrung ist, wo er am tiefsten ist.",
            ),
        ),
        field(
            "length",
            LENGTH,
            &en_de("Length", "Länge"),
            &en_de(
                "How far it goes along the barrier.",
                "Wie weit er entlang der Umwehrung reicht.",
            ),
        ),
        field(
            "slope",
            ANGLE,
            &en_de("Slope", "Neigung"),
            &en_de(
                "How steeply it runs along the barrier.",
                "Wie steil er entlang der Umwehrung verläuft.",
            ),
        ),
        field(
            "place",
            MemberFieldKind::Text,
            &en_de("Place", "Lage"),
            &en_de(
                "Where it is deepest: `foothold at (x, y, z)`, in metres.",
                "Wo er am tiefsten ist: `foothold at (x, y, z)`, in Metern.",
            ),
        ),
    ],
};
