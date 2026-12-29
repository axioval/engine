//! `reached_spaces` (#643): as exact as what tells which spaces a door joins,
//! and refused where a door does not say.
#![allow(missing_docs)]

mod common;

use axioval_engine::{CapabilityRegistry, MeasuredMember, MemberValue, measured_members};
use common::{Model, id};

const JOINS: &str = "joins";

/// Three spaces in a row, a door between any two.
fn row(exact: bool) -> Model {
    let mut model = ["a", "b", "c"]
        .into_iter()
        .fold(Model::default(), |model, space| {
            model.object(space, "space")
        });
    for (door, sides) in [("d1", ["a", "b"]), ("d2", ["b", "c"])] {
        model = model.object(door, "door");
        for side in sides {
            model = model.edge(JOINS, door, side);
        }
        model = if exact {
            model.cite(JOINS, door, "drawn")
        } else {
            model.cite_approximate(JOINS, door, "drawn")
        };
    }
    model
}

fn ask(model: Model, more: &str) -> Result<Vec<MeasuredMember>, String> {
    let (project, mut services) = model.services();
    axioval_rules::register_builtins(CapabilityRegistry::new())
        .unwrap()
        .install_measured(&mut services, &project);
    let list = format!("reached_spaces;through=door;spaces=space;path={JOINS}{more}");
    measured_members(&services, &id("a"), &list).map_err(|error| error.to_string())
}

#[test]
fn a_space_is_reached_only_through_doors_known_exactly() {
    let found = ask(row(true), "").unwrap();
    assert_eq!(found.len(), 2, "{found:?}");
    assert!(found.iter().all(|space| space.certain && space.exact));
    let MemberValue::Objects { objects } = &found[1].fields["last"] else {
        panic!("{found:?}")
    };
    assert_eq!(objects, &[id("d2")]);
    // A door known only roughly may lead anywhere.
    let why = ask(row(false), "").unwrap_err();
    assert!(why.contains("d1"), "{why}");
}

#[test]
fn a_stop_is_reached_and_not_passed() {
    let stops = row(true).object("e", "exit");
    assert_eq!(ask(stops, ";stop=exit").unwrap().len(), 2);
    assert!(ask(row(true), ";stop=door").unwrap().is_empty());
    assert_eq!(ask(row(true), ";stop=space").unwrap().len(), 1);
}
