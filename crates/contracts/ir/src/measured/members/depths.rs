//! How far the farthest place of a plan lies from others (#639): the value
//! `farthest_distance` and the member list `farthest_place`.

use super::super::registry::en_de;
use super::super::{MeasuredDescriptor, MeasuredExactness, MeasuredParameter, MeasuredSubject};
use super::places::{X, Y};
use super::{LENGTH, MemberDescriptor, field, guard_kinds};

const PARAMETERS: [MeasuredParameter; 2] = [
    MeasuredParameter {
        required: true,
        ..guard_kinds(
            "from",
            &en_de(
                "What the distance is taken to, the nearest of them for each place: source kinds, \
                 `@` a selector parameter of the rule, or `@anchor`.",
                "Wohin der Abstand gemessen wird, für jede Stelle das Nächste davon: Quellarten, \
                 mit `@` ein Selektorparameter der Regel oder `@anchor`.",
            ),
        )
    },
    guard_kinds(
        "blockers",
        &en_de(
            "What the way leads round, whatever its height; straight on without any.",
            "Worum der Weg herumführt, gleich in welcher Höhe; ohne Angabe geradeaus.",
        ),
    ),
];

const SERVICES: &[&str] = &["plan-span", "type-hierarchy"];

const UNMEASURED: &[&str] = &[
    "the object, or something named, has no footprint",
    "nothing is surely selected to measure from",
    "whether something is in the way is undecided",
    "what stands in the way cuts a part of the object off",
];

pub(in super::super) const FARTHEST_DISTANCE: MeasuredDescriptor = MeasuredDescriptor {
    name: "farthest_distance",
    parameters: &PARAMETERS,
    dimension: Some(crate::QuantityDimension::Length),
    services: SERVICES,
    exactness: MeasuredExactness::Measured,
    subject: MeasuredSubject::Object,
    not_evaluated: UNMEASURED,
    label: &en_de("Farthest distance", "Größte Entfernung"),
    help: &en_de(
        "How far the farthest place of the object's footprint lies, in plan, from the nearest of \
         the objects `from` names: how deep a room is from its windows, or from how far away a \
         sign is read.",
        "Wie weit die fernste Stelle des Grundrisses im Grundriss vom Nächsten der mit `from` \
         genannten Objekte liegt: wie tief ein Raum ab seinen Fenstern ist oder aus welcher \
         Entfernung ein Schild gelesen wird.",
    ),
};

pub(super) const FARTHEST_PLACE: MemberDescriptor = MemberDescriptor {
    list: MeasuredDescriptor {
        name: "farthest_place",
        parameters: &PARAMETERS,
        dimension: None,
        services: SERVICES,
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: UNMEASURED,
        label: &en_de("Farthest place", "Fernste Stelle"),
        help: &en_de(
            "The place of the object's footprint farthest from the nearest of the objects `from` \
             names, as one member. Of several as far, one is told.",
            "Die Stelle des Grundrisses, die vom Nächsten der mit `from` genannten Objekte am \
             weitesten entfernt liegt, als ein Element. Von mehreren gleich fernen wird eine \
             genannt.",
        ),
    },
    fields: &[
        field(
            "distance",
            LENGTH,
            &en_de("Distance", "Entfernung"),
            &en_de(
                "How far it lies from the nearest of them, as `farthest_distance`.",
                "Wie weit sie vom Nächsten davon liegt, wie `farthest_distance`.",
            ),
        ),
        X,
        Y,
    ],
};
