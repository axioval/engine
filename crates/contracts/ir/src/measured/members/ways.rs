//! How narrow the way over a surface is (#633): the value `narrowest_width`
//! and the member list `narrow_places`.

use super::super::registry::en_de;
use super::super::{
    LocalizedText, MeasuredDescriptor, MeasuredExactness, MeasuredParameter, MeasuredParameterKind,
    MeasuredSubject,
};
use super::places::{KEY, X, Y, Z};
use super::{LENGTH, MemberDescriptor, MemberFieldKind, field, guard_kinds};

/// What bounds the way, for the value and the list alike.
const PARAMETERS: [MeasuredParameter; 9] = [
    MeasuredParameter {
        key: "band_to",
        kind: MeasuredParameterKind::Length { minimum: 0.0 },
        required: true,
        default: None,
        help: &en_de(
            "Up to which height above the surface, in metres, what stands there narrows the way.",
            "Bis zu welcher Höhe über der Fläche in Metern das, was dort steht, den Weg einengt.",
        ),
    },
    MeasuredParameter {
        key: "band_from",
        kind: MeasuredParameterKind::Length { minimum: 0.0 },
        required: false,
        default: Some("0"),
        help: &en_de(
            "From which height above the surface, in metres.",
            "Ab welcher Höhe über der Fläche in Metern.",
        ),
    },
    guard_kinds(
        "obstacles",
        &en_de(
            "What stands in the way: source kinds, or `@` a selector parameter of the rule. Only \
             what is named here is looked at.",
            "Was im Weg steht: Quellarten oder mit `@` ein Selektorparameter der Regel. Nur das \
             hier Genannte wird betrachtet.",
        ),
    ),
    guard_kinds(
        "open_doors",
        &en_de(
            "Doors taken to stand open, named the same way: whatever their leaves sweep is taken \
             from the way.",
            "Türen, die als offen stehend gelten, ebenso benannt: Was ihre Flügel überstreichen, \
             fehlt dem Weg.",
        ),
    ),
    guard_kinds(
        "with",
        &en_de(
            "Surfaces the way may go on over, named the same way. Those that meet the object, \
             directly or through one another, count as one with it; only places over the object \
             itself are told.",
            "Flächen, über die der Weg weiterführen kann, ebenso benannt. Die an das Objekt \
             anschließen, unmittelbar oder über weitere, zählen als eine Fläche mit ihm; genannt \
             werden nur Stellen über dem Objekt selbst.",
        ),
    ),
    MeasuredParameter {
        key: "on",
        kind: MeasuredParameterKind::Choice {
            options: &["top", "floor"],
        },
        required: false,
        default: Some("top"),
        help: &en_de(
            "Which side of the object is walked on: `top` of a slab, a ramp or a pavement, \
             `floor` for the lower side of a space.",
            "Welche Seite des Objekts begangen wird: `top` bei Decke, Rampe oder Gehweg, `floor` \
             für die Unterseite eines Raums.",
        ),
    },
    MeasuredParameter {
        key: "recess",
        kind: MeasuredParameterKind::Length { minimum: 0.0 },
        required: false,
        default: None,
        help: &en_de(
            "How deep, in metres, a part that leads nowhere may be and still be a recess rather \
             than a way; without it, as deep as it is wide.",
            "Wie tief in Metern ein Teil, der nirgends hinführt, sein darf und noch als Nische \
             gilt, nicht als Weg; ohne Angabe so tief, wie er breit ist.",
        ),
    },
    MeasuredParameter {
        key: "user_width",
        kind: MeasuredParameterKind::Length { minimum: 0.0 },
        required: false,
        default: Some("0.6"),
        help: &en_de(
            "How wide whoever uses the way is, in metres. A part they do not fit in, such as the \
             gap behind a cupboard, is no place to get to, so what leads there is no way.",
            "Wie breit ist, wer den Weg benutzt, in Metern. Ein Teil, in den er nicht passt, etwa \
             der Spalt hinter einem Schrank, ist kein Ziel; was dorthin führt, ist kein Weg.",
        ),
    },
    BELOW,
];

const BELOW: MeasuredParameter = MeasuredParameter {
    key: "below",
    kind: MeasuredParameterKind::Length { minimum: 0.0 },
    required: true,
    default: None,
    help: &en_de(
        "Places narrower than this are listed, in metres.",
        "Stellen, die schmaler sind, werden aufgeführt, in Metern.",
    ),
};

/// The parameters of the value: all but the width the list ends at.
const fn of_the_value() -> [MeasuredParameter; 8] {
    let mut kept = [BELOW; 8];
    let mut index = 0;
    while index < 8 {
        kept[index] = PARAMETERS[index];
        index += 1;
    }
    kept
}

const SERVICES: &[&str] = &["driving", "type-hierarchy", "object-frame"];

const UNMEASURED: &[&str] = &[
    "the object, a surface the way goes on over or something named in its way has no measured body",
    "the leaves of a door taken to stand open cannot be read",
    "the selections leave more than four objects undecided that would narrow the way",
];

/// The least clear width of the way over the object.
pub(in super::super) const NARROWEST_WIDTH: MeasuredDescriptor = MeasuredDescriptor {
    name: "narrowest_width",
    parameters: &of_the_value(),
    dimension: Some(crate::QuantityDimension::Length),
    services: SERVICES,
    exactness: MeasuredExactness::Measured,
    subject: MeasuredSubject::Object,
    not_evaluated: UNMEASURED,
    label: &en_de("Narrowest width of a way", "Geringste Breite eines Wegs"),
    help: &en_de(
        "The least clear width of the way over the object: the diameter of the circle touching \
         both sides where the way is narrowest and goes on beyond. Beside something standing in \
         it the wider side counts. A recess or a corner is no way; an object without a narrow \
         place is as wide as the largest circle on it, and a way that is closed is zero wide.",
        "Die geringste lichte Breite des Wegs über das Objekt: der Durchmesser des Kreises, der \
         beide Seiten berührt, wo der Weg am schmalsten ist und dahinter weiterführt. Neben \
         etwas, das darin steht, zählt die breitere Seite. Eine Nische oder Ecke ist kein Weg; \
         ein Objekt ohne schmale Stelle ist so breit wie der größte Kreis darauf, und ein \
         versperrter Weg hat die Breite null.",
    ),
};

const HELP_WIDTH: &[LocalizedText] = &en_de(
    "The clear width where it is narrowest; zero where the way is closed.",
    "Die lichte Breite, wo sie am geringsten ist; null, wo der Weg versperrt ist.",
);

pub(super) const NARROW_PLACES: MemberDescriptor = MemberDescriptor {
    list: MeasuredDescriptor {
        name: "narrow_places",
        parameters: &PARAMETERS,
        dimension: None,
        services: SERVICES,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: UNMEASURED,
        label: &en_de("Narrow places of a way", "Schmale Stellen eines Wegs"),
        help: &en_de(
            "Every place the way over the object is narrower than `below`, with its width, how \
             long it stays so narrow and where it lies; a stretch narrow throughout is one \
             place. A place a selection leaves open is not certain.",
            "Jede Stelle, an der der Weg über das Objekt schmaler ist als `below`, mit ihrer \
             Breite, der Länge, über die er so schmal bleibt, und ihrer Lage; ein durchgehend \
             schmaler Abschnitt ist eine Stelle. Eine Stelle, die eine Auswahl offenlässt, ist \
             nicht sicher.",
        ),
    },
    fields: &[
        field(
            "width",
            LENGTH,
            &en_de("Clear width", "Lichte Breite"),
            HELP_WIDTH,
        ),
        field(
            "length",
            LENGTH,
            &en_de("Length", "Länge"),
            &en_de(
                "How far, straight on, the way stays narrower than `below`, measured square to \
                 it; in a curve, up to where it turns away.",
                "Wie weit der Weg geradeaus schmaler bleibt als `below`, quer dazu gemessen; in \
                 einer Kurve bis dorthin, wo er abbiegt.",
            ),
        ),
        field(
            "bypassed",
            MemberFieldKind::Truth,
            &en_de("Bypassed", "Umgehbar"),
            &en_de(
                "Whether another way over the surface, at least as wide, leads round it, as \
                 beside a column. `narrowest_width` leaves such places out.",
                "Ob ein anderer, mindestens ebenso breiter Weg über die Fläche darum herumführt, \
                 etwa neben einer Stütze. `narrowest_width` lässt solche Stellen aus.",
            ),
        ),
        X,
        Y,
        Z,
        KEY,
    ],
};
