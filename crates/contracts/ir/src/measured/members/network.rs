//! The member list `network_routes`: the greatest or least sum along one
//! route through a distribution network to each end it may reach, with the
//! end and the elements passed; and the parameters it shares with the
//! measured values `network_count`, `network_length`, `network_sum` and
//! `network_volume`.

use super::super::registry::en_de;
use super::super::{
    LocalizedText, MeasuredDescriptor, MeasuredExactness, MeasuredParameter, MeasuredParameterKind,
    MeasuredSubject,
};
use super::{LENGTH, MemberDescriptor, MemberFieldKind, RATIO, field};
use crate::QuantityDimension;

/// What a route reads: the network, and the values summed along it.
pub(in super::super) const SERVICES: &[&str] = &[
    "distribution-network",
    "property-resolution",
    "type-hierarchy",
];

/// What leaves a sum along a route not evaluated.
pub(in super::super) const NOT_EVALUATED: &[&str] = &[
    "whether an end is reached is undecided: a connection of undecided flow direction or a \
     cycle of flow lies on every route to it, or whether it is an end",
    "an element that may lie on a route has no value, or one that cannot be read",
    "a connection leads to a port of no single element",
    "the network's loops hold more routes than the search tries",
];

pub(in super::super) const TO: MeasuredParameter = MeasuredParameter {
    key: "to",
    kind: MeasuredParameterKind::Objects,
    required: true,
    default: None,
    help: &en_de(
        "The elements a route ends at: source kinds, `,`-separated (subtypes match), or a \
         selector parameter `@name`; never the element measured. A route may pass one end on \
         its way to another.",
        "Die Elemente, an denen ein Weg endet: Quellarten, durch `,` getrennt (Untertypen \
         zählen mit), oder ein Auswahlparameter `@name`; nie das gemessene Element selbst. Ein \
         Weg darf an einem Ende vorbei zu einem anderen führen.",
    ),
};

pub(in super::super) const DIRECTION: MeasuredParameter = MeasuredParameter {
    key: "direction",
    kind: MeasuredParameterKind::Choice {
        options: &["downstream", "upstream", "either"],
    },
    required: false,
    default: Some("downstream"),
    help: &en_de(
        "Which way a route runs: `downstream`, in flow direction; `upstream`, against it; or \
         `either`, along any connection.",
        "Wohin ein Weg führt: `downstream`, in Fließrichtung; `upstream`, gegen sie; oder \
         `either`, über jede Verbindung.",
    ),
};

pub(in super::super) const MEASURE: MeasuredParameter = MeasuredParameter {
    key: "measure",
    kind: MeasuredParameterKind::Choice {
        options: &["greatest", "least"],
    },
    required: false,
    default: Some("greatest"),
    help: &en_de(
        "Whether the route with the greatest sum is taken, or the one with the least.",
        "Ob der Weg mit der größten oder der mit der kleinsten Summe genommen wird.",
    ),
};

pub(in super::super) const ELEMENTS: MeasuredParameter = MeasuredParameter {
    key: "elements",
    kind: MeasuredParameterKind::Objects,
    required: false,
    default: None,
    help: &en_de(
        "Which of the elements on a route count (source kinds or `@name`), such as the pipes or \
         the fittings; every one where not stated. The others add nothing.",
        "Welche Elemente auf einem Weg zählen (Quellarten oder `@name`), etwa die Rohre oder \
         die Formstücke; ohne Angabe jedes. Die anderen tragen nichts bei.",
    ),
};

const fn value(required: bool, help: &'static [LocalizedText]) -> MeasuredParameter {
    MeasuredParameter {
        key: "value",
        kind: MeasuredParameterKind::Property,
        required,
        default: None,
        help,
    }
}

/// The value a `network_…` sums, by the property naming it.
pub(in super::super) const VALUE: MeasuredParameter = value(
    true,
    &en_de(
        "What each counting element adds, `set/name`: a property it states, a value measured of \
         it (`axioval:measured/volume`) or one the ruleset derives (`axioval:value/name`).",
        "Was jedes zählende Element beiträgt, `Satz/Name`: eine Eigenschaft, die es angibt, ein \
         an ihm gemessener Wert (`axioval:measured/volume`) oder ein vom Regelsatz \
         abgeleiteter (`axioval:value/name`).",
    ),
);

const OPTIONAL_VALUE: MeasuredParameter = value(
    false,
    &en_de(
        "What each counting element adds, `set/name`: a plain number, a length or a volume it \
         states, measures or derives; without it each adds 1.",
        "Was jedes zählende Element beiträgt, `Satz/Name`: eine reine Zahl, eine Länge oder ein \
         Volumen, angegeben, gemessen oder abgeleitet; ohne Angabe trägt jedes 1 bei.",
    ),
);

const TEXT: MemberFieldKind = MemberFieldKind::Text;
const OBJECTS: MemberFieldKind = MemberFieldKind::Objects;

pub(super) const ROUTES: MemberDescriptor = MemberDescriptor {
    list: MeasuredDescriptor {
        name: "network_routes",
        parameters: &[TO, DIRECTION, MEASURE, ELEMENTS, OPTIONAL_VALUE],
        dimension: None,
        services: SERVICES,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: NOT_EVALUATED,
        label: &en_de("Routes through the network", "Wege durch das Leitungsnetz"),
        help: &en_de(
            "Each end a route through the distribution network reaches from the element, with \
             the greatest (or least) sum along one route to it, over the elements strictly \
             between the two, and the elements passed. An end only possibly reached is a \
             possible member.",
            "Jedes Ende, das ein Weg durch das Leitungsnetz vom Element aus erreicht, mit der \
             größten (oder kleinsten) Summe entlang eines Weges dorthin, über die Elemente \
             zwischen beiden, und den durchlaufenen Elementen. Ein nur möglicherweise \
             erreichtes Ende ist ein mögliches Mitglied.",
        ),
    },
    fields: &[
        field(
            "end",
            OBJECTS,
            &en_de("End", "Ende"),
            &en_de("The end reached.", "Das erreichte Ende."),
        ),
        field(
            "elements",
            OBJECTS,
            &en_de("Elements on the route", "Elemente auf dem Weg"),
            &en_de(
                "The elements between the element measured and the end, whether they count or not.",
                "Die Elemente zwischen dem gemessenen Element und dem Ende, ob sie zählen oder \
                 nicht.",
            ),
        ),
        field(
            "route",
            TEXT,
            &en_de("Route", "Weg"),
            &en_de(
                "The route in the order passed, from the element measured to the end, as a \
                 finding names it.",
                "Der Weg in der durchlaufenen Reihenfolge, vom gemessenen Element bis zum Ende, \
                 wie ein Befund ihn nennt.",
            ),
        ),
        field(
            "count",
            RATIO,
            &en_de("Count", "Anzahl"),
            &en_de(
                "How many counting elements the route passes; not evaluated where `value` sums \
                 something else.",
                "Wie viele zählende Elemente der Weg durchläuft; nicht ausgewertet, wo `value` \
                 etwas anderes summiert.",
            ),
        ),
        field(
            "sum",
            RATIO,
            &en_de("Sum", "Summe"),
            &en_de(
                "The sum of a plain number `value`; not evaluated for any other.",
                "Die Summe einer reinen Zahl `value`; nicht ausgewertet für jede andere.",
            ),
        ),
        field(
            "length",
            LENGTH,
            &en_de("Length", "Länge"),
            &en_de(
                "The sum of a length `value`; not evaluated for any other.",
                "Die Summe einer Länge `value`; nicht ausgewertet für jede andere.",
            ),
        ),
        field(
            "volume",
            MemberFieldKind::Number {
                dimension: Some(QuantityDimension::Volume),
            },
            &en_de("Volume", "Volumen"),
            &en_de(
                "The sum of a volume `value`; not evaluated for any other.",
                "Die Summe eines Volumens `value`; nicht ausgewertet für jede andere.",
            ),
        ),
    ],
};
