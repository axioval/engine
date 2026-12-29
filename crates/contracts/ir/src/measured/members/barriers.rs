//! The member lists of what a barrier leaves open (#628, #623): its largest
//! openings, the parts to stand on and the gap beneath it; and the local
//! distances between two surfaces.

use super::super::registry::en_de;
use super::super::{
    LocalizedText, MeasuredDescriptor, MeasuredExactness, MeasuredParameter, MeasuredParameterKind,
    MeasuredSubject,
};
use super::places::{X, Y, Z};
use super::{
    ANGLE, AREA, END_X, END_Y, END_Z, KEY, LENGTH, MemberDescriptor, MemberFieldKind, START_X,
    START_Y, START_Z, field, guard_kinds,
};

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
        X,
        Y,
        Z,
        START_X,
        START_Y,
        END_X,
        END_Y,
        KEY,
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
        X,
        Y,
        Z,
        START_X,
        START_Y,
        START_Z,
        END_X,
        END_Y,
        END_Z,
        KEY,
    ],
};

pub(super) const UNDERSIDE_GAPS: MemberDescriptor = MemberDescriptor {
    list: MeasuredDescriptor {
        name: "underside_gaps",
        parameters: &[
            OVER,
            FROM,
            TO,
            metres(
                "support_width",
                Some("0"),
                &en_de(
                    "Parts standing on the surface over no more than this length, such as posts, \
                     are left out, in metres.",
                    "Teile, die auf höchstens dieser Länge auf der Fläche stehen, etwa Pfosten, \
                     bleiben außer Betracht, in Metern.",
                ),
            ),
            metres(
                "bridge",
                Some("0"),
                &en_de(
                    "Breaks in the underside up to this long, such as between bars, are passed \
                     over, in metres.",
                    "Lücken der Unterseite bis zu dieser Länge, etwa zwischen Stäben, werden \
                     übergangen, in Metern.",
                ),
            ),
            REACH,
            OVERHANG,
        ],
        dimension: None,
        services: GUARD_SERVICES,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: BARRIER_REFUSED,
        label: &en_de("Gap beneath", "Abstand darunter"),
        help: &en_de(
            "For each straight run of a railing or parapet the vertical distance from its \
             underside to the surface beneath, at every place along it: the least, the greatest \
             and the length over which it lies in the band from `from` to `to`. A part that \
             could not be measured is a possible member that says why.",
            "Für jeden geraden Abschnitt eines Geländers oder einer Brüstung der senkrechte \
             Abstand seiner Unterseite zur Fläche darunter, an jeder Stelle entlang des \
             Abschnitts: der kleinste, der größte und die Länge, auf der er zwischen `from` und \
             `to` liegt. Ein Teil, der nicht gemessen werden konnte, ist ein mögliches Element \
             und nennt den Grund.",
        ),
    },
    fields: &[
        LEAST,
        GREATEST,
        field(
            "length",
            LENGTH,
            &en_de("Length", "Länge"),
            &en_de(
                "The length measured, without the supports left out.",
                "Die gemessene Länge ohne die ausgelassenen Stützen.",
            ),
        ),
        field(
            "band_length",
            LENGTH,
            &en_de("Length in the band", "Länge im Bereich"),
            &en_de(
                "The length over which the distance lies within the band.",
                "Die Länge, auf der der Abstand im Bereich liegt.",
            ),
        ),
        LEAST_PLACE,
        GREATEST_PLACE,
        LEAST_X,
        LEAST_Y,
        LEAST_Z,
        GREATEST_X,
        GREATEST_Y,
        GREATEST_Z,
        START_X,
        START_Y,
        END_X,
        END_Y,
    ],
};

const LEAST: super::MemberField = field(
    "least",
    LENGTH,
    &en_de("Least distance", "Kleinster Abstand"),
    &en_de(
        "The least vertical distance.",
        "Der kleinste senkrechte Abstand.",
    ),
);
const GREATEST: super::MemberField = field(
    "greatest",
    LENGTH,
    &en_de("Greatest distance", "Größter Abstand"),
    &en_de(
        "The greatest vertical distance.",
        "Der größte senkrechte Abstand.",
    ),
);
const LEAST_PLACE: super::MemberField = field(
    "least_place",
    MemberFieldKind::Text,
    &en_de("Place of the least", "Lage des kleinsten"),
    &en_de(
        "Where the distance is least: `least at (x, y, z)`, in metres.",
        "Wo der Abstand am kleinsten ist: `least at (x, y, z)`, in Metern.",
    ),
);
const GREATEST_PLACE: super::MemberField = field(
    "greatest_place",
    MemberFieldKind::Text,
    &en_de("Place of the greatest", "Lage des größten"),
    &en_de(
        "Where the distance is greatest: `greatest at (x, y, z)`, in metres.",
        "Wo der Abstand am größten ist: `greatest at (x, y, z)`, in Metern.",
    ),
);

const LEAST_X: super::MemberField = field(
    "least_x",
    LENGTH,
    &en_de("Place of the least, x", "Lage des kleinsten, x"),
    &en_de(
        "The x coordinate in the model where the distance is least.",
        "Die x-Koordinate im Modell, wo der Abstand am kleinsten ist.",
    ),
);
const LEAST_Y: super::MemberField = field(
    "least_y",
    LENGTH,
    &en_de("Place of the least, y", "Lage des kleinsten, y"),
    &en_de(
        "The y coordinate in the model where the distance is least.",
        "Die y-Koordinate im Modell, wo der Abstand am kleinsten ist.",
    ),
);
const LEAST_Z: super::MemberField = field(
    "least_z",
    LENGTH,
    &en_de("Place of the least, z", "Lage des kleinsten, z"),
    &en_de(
        "The height in the model where the distance is least.",
        "Die Höhe im Modell, wo der Abstand am kleinsten ist.",
    ),
);
const GREATEST_X: super::MemberField = field(
    "greatest_x",
    LENGTH,
    &en_de("Place of the greatest, x", "Lage des größten, x"),
    &en_de(
        "The x coordinate in the model where the distance is greatest.",
        "Die x-Koordinate im Modell, wo der Abstand am größten ist.",
    ),
);
const GREATEST_Y: super::MemberField = field(
    "greatest_y",
    LENGTH,
    &en_de("Place of the greatest, y", "Lage des größten, y"),
    &en_de(
        "The y coordinate in the model where the distance is greatest.",
        "Die y-Koordinate im Modell, wo der Abstand am größten ist.",
    ),
);
const GREATEST_Z: super::MemberField = field(
    "greatest_z",
    LENGTH,
    &en_de("Place of the greatest, z", "Lage des größten, z"),
    &en_de(
        "The height in the model where the distance is greatest.",
        "Die Höhe im Modell, wo der Abstand am größten ist.",
    ),
);

pub(super) const SURFACE_DISTANCES: MemberDescriptor = MemberDescriptor {
    list: MeasuredDescriptor {
        name: "surface_distances",
        parameters: &[
            guard_kinds(
                "surface",
                &en_de(
                    "The objects whose tops lie beneath, such as the floor of a trench: source \
                     kinds, or `@` a selector parameter of the rule. Without it the distance is \
                     that from the object's top to its own underside.",
                    "Die Objekte, deren Oberseiten darunter liegen, etwa die Sohle eines Grabens: \
                     Quellarten oder mit `@` ein Selektorparameter der Regel. Ohne Angabe gilt \
                     der Abstand von der Oberseite des Objekts zu seiner eigenen Unterseite.",
                ),
            ),
            MeasuredParameter {
                key: "edge",
                kind: MeasuredParameterKind::Choice {
                    options: &["top", "bottom"],
                },
                required: false,
                default: Some("top"),
                help: &en_de(
                    "The side of the object measured from: its `top` or its underside \
                     (`bottom`).",
                    "Die Seite des Objekts, von der gemessen wird: seine Oberseite (`top`) oder \
                     seine Unterseite (`bottom`).",
                ),
            },
            metres(
                "from",
                Some("0"),
                &en_de(
                    "The lower end of the band the distance is held against, in metres.",
                    "Das untere Ende des Bereichs, an dem der Abstand gemessen wird, in Metern.",
                ),
            ),
            metres(
                "to",
                None,
                &en_de(
                    "The upper end of that band, in metres; without it the band is open upwards.",
                    "Das obere Ende dieses Bereichs in Metern; ohne Angabe ist er nach oben \
                     offen.",
                ),
            ),
        ],
        dimension: None,
        services: &["proximity", "type-hierarchy"],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            "no selected surface lies beneath any part of the object",
            "a body is tessellated, or measured to its own underside without being closed",
            "an object the selection cannot decide may lie beneath",
        ],
        label: &en_de("Distances between surfaces", "Abstände zwischen Flächen"),
        help: &en_de(
            "The vertical distance from the object's surface down to the nearest surface \
             beneath, at every place both lie at, as one member: the least, the greatest and \
             the plan area where it lies in the band from `from` to `to`, such as the depth of a \
             trench under falling ground.",
            "Der senkrechte Abstand von der Fläche des Objekts zur nächsten Fläche darunter, an \
             jeder Stelle, an der beide liegen, als ein Element: der kleinste, der größte und \
             die Grundrissfläche, auf der er zwischen `from` und `to` liegt, etwa die Tiefe \
             eines Grabens unter geneigtem Gelände.",
        ),
    },
    fields: &[
        LEAST,
        GREATEST,
        field(
            "area",
            AREA,
            &en_de("Area", "Fläche"),
            &en_de(
                "The plan area over which both surfaces lie.",
                "Die Grundrissfläche, auf der beide Flächen liegen.",
            ),
        ),
        field(
            "band_area",
            AREA,
            &en_de("Area in the band", "Fläche im Bereich"),
            &en_de(
                "The plan area where the distance lies within the band.",
                "Die Grundrissfläche, auf der der Abstand im Bereich liegt.",
            ),
        ),
        field(
            "uncovered_area",
            AREA,
            &en_de("Area with nothing beneath", "Fläche ohne Gegenfläche"),
            &en_de(
                "The plan area of the object with no selected surface beneath, which is not \
                 measured.",
                "Die Grundrissfläche des Objekts, unter der keine gewählte Fläche liegt und die \
                 nicht gemessen wird.",
            ),
        ),
        LEAST_PLACE,
        GREATEST_PLACE,
        LEAST_X,
        LEAST_Y,
        LEAST_Z,
        GREATEST_X,
        GREATEST_Y,
        GREATEST_Z,
    ],
};
