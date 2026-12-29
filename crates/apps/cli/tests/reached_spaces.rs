//! `axioval check` of the spaces a stair, a door or a lift leads to (#643), end
//! to end through the real binary.
#![allow(missing_docs)]

mod drawn;

use drawn::{Drawing, chosen, compared, drawn as picked, member, number, outcomes, over};
use serde_json::{Value, json};

fn held() -> Vec<String> {
    Vec::new()
}

/// Two stairwells at either end of a corridor, two rooms off it, and a store
/// behind the second.
struct Floor {
    drawing: Drawing,
    stairwells: [usize; 2],
    corridor: usize,
    rooms: [usize; 2],
    store: usize,
    /// To the first and the second stairwell, to either room, to the store.
    doors: [usize; 5],
}

fn floor() -> Floor {
    let mut drawing = Drawing::new();
    let first = drawing.space([-3.0, -0.2], [0.0, 2.0]);
    let corridor = drawing.space([0.0, 10.0], [0.0, 2.0]);
    let second = drawing.space([10.2, 13.0], [0.0, 2.0]);
    let rooms = [[0.0, 4.9], [5.1, 10.0]].map(|x| drawing.space(x, [2.2, 6.0]));
    let store = drawing.space([10.2, 13.0], [2.2, 6.0]);
    let doors = [
        ([-0.2, 0.0], [0.5, 1.5]),
        ([10.0, 10.2], [0.5, 1.5]),
        ([2.0, 3.0], [2.0, 2.2]),
        ([7.0, 8.0], [2.0, 2.2]),
        ([10.0, 10.2], [4.0, 5.0]),
    ]
    .map(|(x, y)| drawing.door(x, y));
    Floor {
        drawing,
        stairwells: [first, second],
        corridor,
        rooms,
        store,
        doors,
    }
}

const LIST: &str = "reached_spaces;through=IfcDoor;spaces=IfcSpace";

fn how_many(more: &str, count: f64) -> Value {
    let all = over(&format!("{LIST}{more}"), "sum", &number(1.0));
    compared(&all, "equals", &number(count))
}

/// How many of the spaces reached `when` holds for.
fn those(more: &str, when: &Value) -> Value {
    let one = chosen(when, &number(1.0), &number(0.0));
    over(&format!("{LIST}{more}"), "sum", &one)
}

/// What holds of the spaces `own` alone.
fn at(own: usize, rule: &Value) -> Value {
    let named = json!({"kind": "property", "propertySet": "axioval:attributes",
                       "property": "axioval:drawn.name"});
    let own = json!({"kind": "literal", "value": {"type": "string", "value": own.to_string()}});
    json!({"kind": "if", "branches": [
        {"when": compared(&named, "equals", &own), "then": rule}], "else": drawn::truth(true)})
}

#[test]
fn both_stairs_reach_the_rooms_off_their_corridor() {
    let floor = floor();
    let check = |name: &str, own: usize, rule: &Value, picks: &[(&str, Value)]| {
        outcomes(name, &floor.drawing, "IfcSpace", &at(own, rule), picks)
    };
    for (name, own) in [
        ("stair", floor.stairwells[0]),
        ("stair-2", floor.stairwells[1]),
    ] {
        // The corridor, both rooms, the store and the other stairwell.
        assert_eq!(check(name, own, &how_many("", 5.0), &[]), held());
    }
    let farthest = over(LIST, "max", &member("doors"));
    let far = compared(&farthest, "equals", &number(3.0));
    assert_eq!(check("far", floor.stairwells[0], &far, &[]), held());
    // Ending at the other stairwell and at the door of the store.
    let stop = [("stop", picked(&[floor.stairwells[1], floor.doors[4]]))];
    let own = floor.stairwells[0];
    assert_eq!(
        check("stop", own, &how_many(";stop=@stop", 4.0), &stop),
        held()
    );
    let ends = those(";stop=@stop", &member("stops"));
    let one = compared(&ends, "equals", &number(1.0));
    assert_eq!(check("ends", own, &one, &stop), held());
    // A corridor named is reached, but nothing past it.
    let corridor = [("stop", picked(&[floor.corridor]))];
    assert_eq!(
        check("past", own, &how_many(";stop=@stop", 1.0), &corridor),
        held()
    );
}

#[test]
fn what_lies_behind_an_undecided_door_is_possible() {
    let mut floor = floor();
    let open = floor.drawing.maybe(floor.doors[4], floor.doors[3]);
    let own = at(floor.stairwells[0], &how_many(";stop=@stop", 4.0));
    let found = outcomes(
        "open",
        &floor.drawing,
        "IfcSpace",
        &own,
        &[("stop", open.clone())],
    );
    assert!(found.len() == 1 && found[0] != "broken", "{found:?}");
    // Three are sure, and four at most.
    let most = json!({"kind": "between",
        "operand": over(&format!("{LIST};stop=@stop"), "sum", &number(1.0)),
        "low": number(3.0), "high": number(4.0)});
    let own = at(floor.stairwells[0], &most);
    assert_eq!(
        outcomes(
            "open-2",
            &floor.drawing,
            "IfcSpace",
            &own,
            &[("stop", open)]
        ),
        held()
    );
}

#[test]
fn a_door_leads_to_both_sides_and_a_stair_from_its_stairwell() {
    let mut floor = floor();
    let both = those("", &compared(&member("doors"), "equals", &number(0.0)));
    let two = compared(&both, "equals", &number(2.0));
    assert_eq!(
        outcomes("door", &floor.drawing, "IfcDoor", &two, &[]),
        held()
    );
    floor.drawing.boxed(
        "IFCSTAIR",
        [[-2.5, -1.0], [0.2, 1.8], [0.1, 2.0]],
        "$,.STRAIGHT_RUN_STAIR.",
    );
    let served = how_many(";from=axioval:derived.contained-in-space", 6.0);
    assert_eq!(
        outcomes("flight", &floor.drawing, "IfcStair", &served, &[]),
        held()
    );
}

#[test]
fn the_way_stays_on_the_storeys_it_starts_on() {
    let mut floor = floor();
    let own = floor.stairwells[0];
    let lower = [own, floor.corridor, floor.rooms[0], floor.rooms[1]];
    for parts in [&lower[..], &[floor.store, floor.stairwells[1]]] {
        let storey = floor
            .drawing
            .raw("{0}=IFCBUILDINGSTOREY('000000000000000storey',$,'S',$,$,$,$,$,.ELEMENT.,0.);");
        floor.drawing.holds(storey, parts);
    }
    let here = at(own, &how_many(";storey=IfcRelAggregates:backward", 3.0));
    assert_eq!(
        outcomes("storey", &floor.drawing, "IfcSpace", &here, &[]),
        held()
    );
}
