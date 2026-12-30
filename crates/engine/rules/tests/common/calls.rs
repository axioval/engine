//! Complete calls of every registered measured value and member list, with
//! invented arguments, for the tests that hold the registry's tables to
//! what the engine refuses.
#![allow(missing_docs)]

use std::sync::Arc;

use axioval_ir::contract::{ParameterValue, TableRow};
use axioval_ir::measured::{
    MeasuredArgument, MeasuredCall, MeasuredDescriptor, MeasuredParameter, MeasuredParameterKind,
    MeasuredSelection, parse, parse_members,
};
use axioval_ir::{ObjectId, SourceId};

pub fn object() -> ObjectId {
    ObjectId::new(SourceId::new("model", "ifc").unwrap(), "o").unwrap()
}

/// A value a parameter of `kind` takes, as written.
pub fn sample(parameter: &MeasuredParameter, stated: &[&str]) -> String {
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
        // A height system is one the engine knows.
        MeasuredParameterKind::Text if parameter.key == "datum" => "DHHN2016".to_owned(),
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
        | MeasuredParameterKind::Area { .. }
        | MeasuredParameterKind::Volume { .. } => "1".to_owned(),
        _ => "Thing".to_owned(),
    }
}

/// The call of `descriptor` with its required and defaulted parameters and
/// exactly `stated` of its group, past the registry's check of the group:
/// what reaches the measuring code. Every table is empty
/// but the two that declare nothing without a row.
pub fn call(
    descriptor: &'static MeasuredDescriptor,
    member: bool,
    stated: &[&str],
) -> MeasuredCall {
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
