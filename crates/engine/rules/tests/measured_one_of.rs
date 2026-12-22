//! What the catalogue states a request's parameters need of each other (the
//! one-of groups, a parameter taken only with another) and what the engine
//! refuses when it measures are the same: a request complete by the
//! descriptors is never refused for its parameters, and one that is not
//! complete always is.
#![allow(missing_docs)]

use std::collections::BTreeSet;
use std::sync::Arc;

use axioval_engine::{
    CapabilityRegistry, MeasuredValues, PropertyResolutionError, ServiceRegistry,
    measured_members_bound,
};
use axioval_ir::contract::{ParameterValue, TableRow};
use axioval_ir::measured::{
    MEASURED_MEMBERS, MEASURED_VALUES, MeasuredArgument, MeasuredCall, MeasuredDescriptor,
    MeasuredParameter, MeasuredParameterKind, MeasuredSelection, parse, parse_members,
};
use axioval_ir::{Object, ObjectId, Project, SourceId};

/// What the parameters alone do not decide: a value the source states
/// itself, answered by the host's resolver, and the lists the built-in
/// capabilities read with their whole declaration, whose modes and rows
/// decide what else they need. Those declarations are checked by their
/// capability.
const DECLARED: &[&str] = &[
    "level_height",
    "circulation_verdicts",
    "clash_matrix_pairs",
    "clearance_checks",
    "containment_items",
    "distance_items",
    "escape_verdicts",
    "parking_bay",
    "route_verdicts",
    "zone_checks",
];

/// Parameters only one option of another takes: the registry or the
/// measuring code checks the option, which no descriptor states.
fn of_an_option(name: &str, key: &str) -> bool {
    match key {
        // Only `face=facing`.
        "tolerance" | "direction"
            if ["cross_fall", "gradient_direction", "slope"].contains(&name) =>
        {
            true
        }
        // Only the `vertical` projection.
        "direction" => name == "distance" || name.ends_with("_within"),
        // Only `measure=walking`.
        "walking_radius" | "walking_height" | "walking_step" | "walking_slope" => {
            name.ends_with("_within")
        }
        // Only `of=level`.
        "path" => name == "above_terrain",
        _ => false,
    }
}

fn object() -> ObjectId {
    ObjectId::new(SourceId::new("model", "ifc").unwrap(), "o").unwrap()
}

/// A value a parameter of `kind` takes, as written.
fn sample(parameter: &MeasuredParameter, stated: &[&str]) -> String {
    match parameter.kind {
        // A search's shape is the one whose dimensions are stated.
        MeasuredParameterKind::Choice { .. } if parameter.key == "shape" => {
            if stated.iter().any(|key| key.starts_with("width")) {
                "rectangle"
            } else {
                "circle"
            }
            .to_owned()
        }
        MeasuredParameterKind::Pattern => "([0-9]+)".to_owned(),
        // A traversal's direction is a word the engine reads.
        MeasuredParameterKind::Text if parameter.key == "direction" => "forward".to_owned(),
        // The top lies above the bottom.
        MeasuredParameterKind::Length { .. } if parameter.key == "top" => "3".to_owned(),
        MeasuredParameterKind::Choice { options } | MeasuredParameterKind::Choices { options } => {
            options[0].to_owned()
        }
        MeasuredParameterKind::Vector => "1,0,0".to_owned(),
        MeasuredParameterKind::Polygon => "0:0,1:0,0:1".to_owned(),
        MeasuredParameterKind::Table => "@rows".to_owned(),
        MeasuredParameterKind::Objects => "@objects".to_owned(),
        MeasuredParameterKind::Truth => "true".to_owned(),
        MeasuredParameterKind::Length { .. }
        | MeasuredParameterKind::Number { .. }
        | MeasuredParameterKind::Angle { .. }
        | MeasuredParameterKind::Area { .. } => "1".to_owned(),
        _ => "Thing".to_owned(),
    }
}

/// The call of `descriptor` with its required and defaulted parameters and
/// exactly `stated` of its group, past the registry's check of the group:
/// what reaches the measuring code. Every table is empty
/// but the two that declare nothing without a row.
fn call(descriptor: &'static MeasuredDescriptor, member: bool, stated: &[&str]) -> MeasuredCall {
    // Any complete alternative the registry takes, for the arguments.
    let alternatives = descriptor.one_of().unwrap_or(&[&[]]);
    let read = |keys: &[&str]| {
        let written = descriptor
            .parameters
            .iter()
            .filter(|parameter| parameter.required || keys.contains(&parameter.key))
            .fold(descriptor.name.to_owned(), |name, parameter| {
                format!("{name};{}={}", parameter.key, sample(parameter, keys))
            });
        if member {
            parse_members(&written)
        } else {
            parse(&written)
        }
    };
    let found: Vec<MeasuredCall> = alternatives
        .iter()
        .map(|keys| read(keys).unwrap_or_else(|error| panic!("{error}")))
        .collect();
    let complete = alternatives.iter().position(|keys| *keys == stated);
    let mut call = found[complete.unwrap_or(0)].clone();
    for key in alternatives.iter().copied().flatten() {
        if stated.contains(key) {
            let argument = found.iter().find_map(|other| other.argument(key));
            call.arguments.insert(key, argument.unwrap().clone());
        } else {
            call.arguments.remove(key);
        }
    }
    let row = [
        ("width", 1.0, "m"),
        ("height", 1.0, "m"),
        ("light_area", 0.5, "m2"),
    ];
    let rows = vec![TableRow::from(row.map(|(column, value, unit)| {
        let unit = unit.to_owned();
        (column.to_owned(), ParameterValue::Quantity { value, unit })
    }))];
    let anchor = MeasuredArgument::Objects(Arc::new(MeasuredSelection::anchor(object())));
    let references: Vec<_> = call.references().map(|(key, _)| key).collect();
    for key in references {
        let table = match key {
            "light_area_table" => rows.clone(),
            "requirements" if descriptor.name == "compositions" => {
                let one = ParameterValue::Integer { value: 1 };
                vec![TableRow::from([("count".to_owned(), one)])]
            }
            _ => Vec::new(),
        };
        let bound = call
            .bind(key, anchor.clone())
            .or_else(|_| call.bind(key, MeasuredArgument::Table(table.clone())));
        assert_eq!(bound, Ok(()), "{} {key}", descriptor.name);
    }
    call
}

/// `base` with `keys` stated too, as the registry reads them; `None` where
/// it refuses the name.
fn with(
    descriptor: &'static MeasuredDescriptor,
    member: bool,
    base: &MeasuredCall,
    keys: &[&str],
) -> Option<MeasuredCall> {
    let written = descriptor
        .parameters
        .iter()
        .filter(|parameter| {
            parameter.required
                || keys.contains(&parameter.key)
                || (parameter.default.is_none() && base.argument(parameter.key).is_some())
        })
        .fold(descriptor.name.to_owned(), |name, parameter| {
            format!("{name};{}={}", parameter.key, sample(parameter, keys))
        });
    let parsed = if member {
        parse_members(&written)
    } else {
        parse(&written)
    };
    let mut parsed = parsed.ok()?;
    for (key, argument) in &base.arguments {
        parsed.arguments.insert(key, argument.clone());
    }
    let anchor = MeasuredArgument::Objects(Arc::new(MeasuredSelection::anchor(object())));
    let references: Vec<_> = parsed.references().map(|(key, _)| key).collect();
    for key in references {
        parsed
            .bind(key, anchor.clone())
            .or_else(|_| parsed.bind(key, MeasuredArgument::Table(Vec::new())))
            .unwrap();
    }
    Some(parsed)
}

/// Whether measuring `call` is refused for its parameters, and why.
fn refusal(
    services: &ServiceRegistry,
    project: &Project,
    (call, member): (&MeasuredCall, bool),
) -> Option<String> {
    let object = object();
    let error = if member {
        measured_members_bound(services, &object, call).err()
    } else {
        MeasuredValues::of(services, project)
            .read_bound_batch(call.name(), call, &[&object])
            .remove(0)
            .err()
    }?;
    matches!(
        error,
        PropertyResolutionError::InvalidArgument(_) | PropertyResolutionError::InvalidRequest
    )
    .then(|| error.to_string())
}

#[test]
fn the_catalogues_groups_are_what_measuring_refuses() {
    let project = Project::new(vec![Object::new(object(), "Thing")]).unwrap();
    let registry = axioval_rules::register_builtins(CapabilityRegistry::new()).unwrap();
    let mut services = ServiceRegistry::new();
    registry.install_measured(&mut services, &project);
    let mut failures = Vec::new();
    let mut grouped = 0;
    let mut needing = 0;
    let values = MEASURED_VALUES.iter().map(|value| (value, false));
    let members = MEASURED_MEMBERS.iter().map(|members| (&members.list, true));
    for (descriptor, member) in values.chain(members) {
        let name = descriptor.name;
        let groups: Vec<&[&str]> = descriptor
            .one_of()
            .map_or_else(|| vec![&[][..]], <[_]>::to_vec);
        if DECLARED.contains(&name) {
            assert!(descriptor.one_of().is_none(), "{name}");
            assert!(
                refusal(
                    &services,
                    &project,
                    (&call(descriptor, member, &[]), member)
                )
                .is_some()
            );
            continue;
        }
        for stated in &groups {
            if let Some(why) = refusal(
                &services,
                &project,
                (&call(descriptor, member, stated), member),
            ) {
                failures.push(format!("{name} {stated:?}: {why}"));
            }
        }
        // One optional parameter more, alone: refused when measuring only
        // where the descriptor says what it needs, and always there.
        // A member list's combinations are its capability's to check.
        for parameter in descriptor.parameters.iter().filter(|_| !member) {
            let key = parameter.key;
            let grouped = groups.iter().any(|keys| keys.contains(&key));
            if parameter.required || grouped || of_an_option(name, key) {
                continue;
            }
            let needs = descriptor.needs().iter().find(|need| need.parameter == key);
            let base = call(descriptor, member, groups[0]);
            let full: Vec<&str> = needs.iter().map(|need| need.needs).chain([key]).collect();
            let Some(mut alone) = with(descriptor, member, &base, &full) else {
                failures.push(format!("{name} {full:?} is refused by its name"));
                continue;
            };
            // A side is compared in the vertical projection only.
            if key.ends_with("_surface") {
                let vertical = MeasuredArgument::Choice("vertical");
                alone.arguments.insert("projection", vertical);
            }
            if let Some(why) = refusal(&services, &project, (&alone, member)) {
                failures.push(format!("{name} {full:?}: {why}"));
            }
            if let Some(need) = needs {
                needing += 1;
                alone.arguments.remove(need.needs);
                if refusal(&services, &project, (&alone, member)).is_none() {
                    failures.push(format!("{name} {key} is measured without {}", need.needs));
                }
            }
        }
        if descriptor.one_of().is_none() {
            continue;
        }
        grouped += 1;
        let keys: BTreeSet<&str> = groups
            .iter()
            .flat_map(|keys| keys.iter().copied())
            .collect();
        let keys: Vec<&str> = keys.into_iter().collect();
        for incomplete in [&[][..], &keys[..]] {
            let complete = groups.iter().any(|stated| stated.len() == incomplete.len());
            if !complete
                && refusal(
                    &services,
                    &project,
                    (&call(descriptor, member, incomplete), member),
                )
                .is_none()
            {
                failures.push(format!("{name} {incomplete:?} is measured"));
            }
        }
    }
    assert!(grouped >= 20, "{grouped}");
    assert_eq!(needing, 18);
    assert_eq!(failures, [""; 0], "{}", failures.join("\n"));
}
