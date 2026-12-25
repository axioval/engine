//! The member list `drivable_targets`: what a vehicle gets to from an object.

use super::super::registry::en_de;
use super::super::{
    MeasuredDescriptor, MeasuredExactness, MeasuredParameter, MeasuredParameterKind,
    MeasuredSubject,
};
use super::{LENGTH, MemberDescriptor, MemberFieldKind, field, guard_kinds};

pub(super) const DRIVABLE_TARGETS: MemberDescriptor = MemberDescriptor {
    list: MeasuredDescriptor {
        name: "drivable_targets",
        parameters: &[
            MeasuredParameter {
                required: true,
                ..guard_kinds(
                    "to",
                    &en_de(
                        "What the vehicle is to reach: source kinds, or `@` a selector \
                         parameter of the rule. It is reached when the middle of the vehicle \
                         comes to lie over it.",
                        "Was das Fahrzeug erreichen soll: Quellarten oder mit `@` ein \
                         Selektorparameter der Regel. Es gilt als erreicht, wenn die Mitte des \
                         Fahrzeugs darüber zu liegen kommt.",
                    ),
                )
            },
            MeasuredParameter {
                required: true,
                ..guard_kinds(
                    "over",
                    &en_de(
                        "The surfaces it drives on, named the same way: slabs, ramps, roads or \
                         spaces.",
                        "Die Flächen, auf denen es fährt, ebenso benannt: Decken, Rampen, \
                         Fahrbahnen oder Räume.",
                    ),
                )
            },
            MeasuredParameter {
                required: true,
                ..guard_kinds(
                    "obstacles",
                    &en_de(
                        "What stands in its way, named the same way. Only what is named here is \
                         looked at.",
                        "Was ihm im Weg steht, ebenso benannt. Nur das hier Genannte wird \
                         betrachtet.",
                    ),
                )
            },
            MeasuredParameter {
                key: "length",
                kind: MeasuredParameterKind::Length { minimum: 0.1 },
                required: true,
                default: None,
                help: &en_de(
                    "The length of the vehicle, in metres.",
                    "Die Länge des Fahrzeugs in Metern.",
                ),
            },
            MeasuredParameter {
                key: "width",
                kind: MeasuredParameterKind::Length { minimum: 0.1 },
                required: true,
                default: None,
                help: &en_de("Its width, in metres.", "Seine Breite in Metern."),
            },
            MeasuredParameter {
                key: "wheelbase",
                kind: MeasuredParameterKind::Length { minimum: 0.1 },
                required: true,
                default: None,
                help: &en_de(
                    "The distance between its axles, in metres.",
                    "Der Abstand seiner Achsen in Metern.",
                ),
            },
            MeasuredParameter {
                key: "front_overhang",
                kind: MeasuredParameterKind::Length { minimum: 0.0 },
                required: true,
                default: None,
                help: &en_de(
                    "How far it reaches past its front axle, in metres.",
                    "Wie weit es über die Vorderachse hinausragt, in Metern.",
                ),
            },
            MeasuredParameter {
                key: "turning_radius",
                kind: MeasuredParameterKind::Length { minimum: 0.1 },
                required: true,
                default: None,
                help: &en_de(
                    "The radius of the least circle its outer front wheel runs on, in metres.",
                    "Der Radius des kleinsten Kreises in Metern, auf dem sein äußeres Vorderrad \
                     läuft.",
                ),
            },
            MeasuredParameter {
                key: "height",
                kind: MeasuredParameterKind::Length { minimum: 0.0 },
                required: true,
                default: None,
                help: &en_de(
                    "The height it needs clear above the surface, in metres.",
                    "Die lichte Höhe in Metern, die es über der Fläche braucht.",
                ),
            },
            MeasuredParameter {
                key: "step",
                kind: MeasuredParameterKind::Length { minimum: 0.0 },
                required: false,
                default: Some("0.03"),
                help: &en_de(
                    "The highest step it drives over, in metres.",
                    "Die höchste Stufe in Metern, über die es fährt.",
                ),
            },
            MeasuredParameter {
                key: "on",
                kind: MeasuredParameterKind::Choice {
                    options: &["top", "floor"],
                },
                required: false,
                default: Some("top"),
                help: &en_de(
                    "Which side of the surfaces is driven on: `top` of a slab or ramp, `floor` \
                     for the lower side of a space.",
                    "Welche Seite der Flächen befahren wird: `top` bei Decke oder Rampe, \
                     `floor` für die Unterseite eines Raums.",
                ),
            },
            MeasuredParameter {
                key: "reversing",
                kind: MeasuredParameterKind::Truth,
                required: false,
                default: Some("false"),
                help: &en_de(
                    "Whether it may also drive backwards.",
                    "Ob es auch rückwärts fahren darf.",
                ),
            },
        ],
        dimension: None,
        services: &["driving", "type-hierarchy"],
        exactness: MeasuredExactness::Measured,
        subject: MeasuredSubject::Object,
        not_evaluated: &[
            "no way was found for the vehicle, though nothing shows that there is none",
            "the object or a surface has no measured body",
        ],
        label: &en_de("Drivable targets", "Anfahrbare Ziele"),
        help: &en_de(
            "Every target with whether the vehicle gets there from the object over the \
             surfaces, its middle starting over the object, facing any way. It does where a way \
             is found whose whole swept area lies on the surfaces and clear of the obstacles, \
             and does not where not even a disc as wide as the vehicle gets through; everything \
             between is not evaluated.",
            "Jedes Ziel mit der Angabe, ob das Fahrzeug vom Objekt aus über die Flächen dorthin \
             gelangt; seine Mitte beginnt über dem Objekt, die Richtung ist beliebig. Es \
             gelangt dorthin, wo ein Weg gefunden wird, dessen ganze überstrichene Fläche auf \
             den Flächen und frei von Hindernissen liegt, und nicht dorthin, wo nicht einmal \
             eine Scheibe von der Breite des Fahrzeugs hindurchpasst; alles dazwischen wird \
             nicht ausgewertet.",
        ),
    },
    fields: &[
        field(
            "target",
            MemberFieldKind::Objects,
            &en_de("Target", "Ziel"),
            &en_de("The target.", "Das Ziel."),
        ),
        field(
            "reached",
            MemberFieldKind::Truth,
            &en_de("Reached", "Erreicht"),
            &en_de(
                "Whether the vehicle gets there.",
                "Ob das Fahrzeug dorthin gelangt.",
            ),
        ),
        field(
            "way_length",
            LENGTH,
            &en_de("Length of the way", "Länge des Wegs"),
            &en_de(
                "How far it drives along the way found, not the shortest there is; `null` where \
                 none was found.",
                "Wie weit es auf dem gefundenen Weg fährt, nicht dem kürzesten möglichen; \
                 `null`, wo keiner gefunden wurde.",
            ),
        ),
    ],
};
