//! `luminance` (#668): the relative luminance of the colours an object is
//! shown in.
#![allow(missing_docs)]

mod common;

use axioval_ir::{
    PRESENTATION_BLUE, PRESENTATION_GREEN, PRESENTATION_RED, PRESENTATION_SET, PropertyValue,
};
use common::{Model, id};

fn shown(colours: &[[f64; 3]]) -> Model {
    [PRESENTATION_RED, PRESENTATION_GREEN, PRESENTATION_BLUE]
        .into_iter()
        .enumerate()
        .fold(
            Model::default().object("a", "wall"),
            |model, (index, name)| {
                let shares = colours
                    .iter()
                    .map(|colour| PropertyValue::Decimal(colour[index]))
                    .collect();
                model.value("a", PRESENTATION_SET, name, PropertyValue::List(shares))
            },
        )
}

fn of(model: Model, name: &str) -> Result<Option<(f64, f64)>, String> {
    let (project, services) = model.services();
    common::measured(&services, &project, &id("a"), name)
}

fn close((lower, upper): (f64, f64), expected: (f64, f64)) {
    assert!(
        (lower - expected.0).abs() < 1e-9 && (upper - expected.1).abs() < 1e-9,
        "{lower}..{upper} is not {expected:?}"
    );
}

#[test]
fn white_black_and_the_primaries_have_the_luminance_they_are_defined_by() {
    for (colour, expected) in [
        ([1.0, 1.0, 1.0], 1.0),
        ([0.0, 0.0, 0.0], 0.0),
        ([1.0, 0.0, 0.0], 0.2126),
        ([0.0, 1.0, 0.0], 0.7152),
        ([0.0, 0.0, 1.0], 0.0722),
        // Half the signal is about a fifth of the light.
        ([0.5, 0.5, 0.5], 0.214_041_140_482),
        // The straight part of the curve near black.
        ([0.0404, 0.0404, 0.0404], 0.0404 / 12.92),
    ] {
        let found = of(shown(&[colour]), "luminance").unwrap();
        close(found.unwrap(), (expected, expected));
    }
}

#[test]
fn several_colours_are_covered_unless_one_is_asked_for() {
    let model = || shown(&[[0.0; 3], [1.0, 0.0, 0.0], [1.0; 3]]);
    for (name, expected) in [
        ("luminance", (0.0, 1.0)),
        ("luminance;colour=darkest", (0.0, 0.0)),
        ("luminance;colour=lightest", (1.0, 1.0)),
    ] {
        close(of(model(), name).unwrap().unwrap(), expected);
    }
}

#[test]
fn an_object_of_no_colour_has_none_and_a_wrong_one_is_refused() {
    let bare = Model::default().object("a", "wall");
    assert!(of(bare, "luminance").unwrap().is_none());
    let error = of(shown(&[[2.0, 0.0, 0.0]]), "luminance").unwrap_err();
    assert!(error.contains("shares from 0 to 1"), "{error}");
}
