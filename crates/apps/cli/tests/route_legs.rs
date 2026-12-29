//! `axioval check` of the legs of a walked route (#634) end to end through the
//! real binary: a room, a corridor with a dead end and two ways out.
#![allow(missing_docs)]

mod drawn;

use drawn::{Drawing, chosen, compared, drawn, member, metres, number, outcomes, over, truth};
use serde_json::{Value, json};

const HEIGHT: [f64; 2] = [0.0, 2.5];

struct House {
    drawing: Drawing,
    /// The doors out: at the corridor's far end, and in its side.
    out: [usize; 2],
    room_door: usize,
    /// The room and the corridor.
    spaces: [usize; 2],
}

/// A corridor 20 m long and 2 m wide, a room at its closed west end, a door
/// out at its east end and one in its south wall at x = 9 to 10.
fn house() -> House {
    let mut drawing = Drawing::new();
    let corridor = drawing.space([0.0, 20.0], [0.0, 2.0]);
    let room = drawing.space([0.0, 4.0], [2.2, 6.2]);
    let room_door = drawing.door([0.2, 1.2], [2.0, 2.2]);
    let out = [
        drawing.door([20.0, 20.2], [0.5, 1.5]),
        drawing.door([9.0, 10.0], [-0.2, 0.0]),
    ];
    for x in [[1.2, 20.0], [0.0, 0.2]] {
        drawing.element("IFCWALL", [x, [2.0, 2.2], HEIGHT]);
    }
    for (space, door) in [
        (corridor, room_door),
        (room, room_door),
        (corridor, out[0]),
        (corridor, out[1]),
    ] {
        drawing.bounds(space, door);
    }
    House {
        drawing,
        out,
        room_door,
        spaces: [room, corridor],
    }
}

const WALK: &str = "walking_height=2;walking_step=0.02";

fn check(name: &str, house: &House, out: &[usize], requirement: &Value) -> Vec<String> {
    outcomes(
        name,
        &house.drawing,
        "IfcSpace",
        requirement,
        &[("out", drawn(out)), ("inner", drawn(&[house.room_door]))],
    )
}

/// The corridor's stretch with one direction of escape, from the room's door:
/// up to the way out in its side, 8 m on.
#[test]
fn a_dead_end_is_held_to_a_length_of_its_own() {
    let house = house();
    let list =
        format!("route_legs;to=@out;doors=@inner;door_path=IfcRelSpaceBoundary:forward;{WALK}");
    let within = |limit: f64| {
        over(
            &list,
            "all",
            &compared(&member("one_way"), "lessThanOrEquals", &metres(limit)),
        )
    };
    let held: [String; 0] = [];
    let both = |name: &str, limit| check(name, &house, &house.out, &within(limit));
    assert_eq!(both("legs-dead-end", 9.5), held);
    // From the corridor and from the room, whose walk begins at the same door.
    assert_eq!(both("legs-dead-end-2", 7.5), ["broken"; 2]);
    // With the way out at the east end alone, all of it leads one way.
    let one = check("legs-dead-end-3", &house, &house.out[..1], &within(15.0));
    assert_eq!(one, ["broken"; 2]);
}

/// Out of the room through one other space at most, by a door wide enough,
/// and nothing on the way.
#[test]
fn a_route_tells_the_rooms_and_doors_it_passes() {
    let house = house();
    let list = format!("route_legs;to=@out;{WALK}");
    let held: [String; 0] = [];
    let others = |most: f64| {
        compared(
            &over(
                &list,
                "sum",
                &chosen(&member("own"), &number(0.0), &number(1.0)),
            ),
            "lessThanOrEquals",
            &number(most),
        )
    };
    assert_eq!(check("legs-rooms", &house, &house.out, &others(1.0)), held);
    assert_eq!(
        check("legs-rooms-2", &house, &house.out, &others(0.0)),
        ["broken"]
    );
    // A leg passing no narrow place has no width to hold.
    let wide = |least: f64| {
        let narrow = json!({"kind": "isDefined", "operand": member("width")});
        let enough = compared(&member("width"), "greaterThanOrEquals", &metres(least));
        over(&list, "all", &chosen(&narrow, &enough, &truth(true)))
    };
    assert_eq!(check("legs-width", &house, &house.out, &wide(2.0)), held);
    assert_eq!(
        check("legs-width-2", &house, &house.out, &wide(2.1)).len(),
        2
    );
}

/// Where no walk leads out, no rule on the legs holds.
#[test]
fn a_space_without_a_way_out_is_left_open_with_why() {
    let mut house = house();
    house.drawing.space([40.0, 42.0], [0.0, 2.0]);
    let list = format!("route_legs;to=@out;{WALK}");
    let requirement = over(
        &list,
        "all",
        &compared(&member("length"), "lessThanOrEquals", &metres(100.0)),
    );
    let found = check("legs-none", &house, &house.out, &requirement);
    assert_eq!(found.len(), 1, "{found:#?}");
    assert!(found[0].contains("no walk leads from"), "{found:?}");
}

/// Clean ways out of the room and unclean ones out of the corridor meet in the
/// corridor, not at the room's door.
#[test]
fn two_kinds_of_ways_are_told_where_they_meet() {
    let house = house();
    let passes = |who: &str| {
        let list = format!("passing_routes;from=@{who};to=@out;{WALK}");
        compared(
            &over(&list, "sum", &number(1.0)),
            "greaterThan",
            &number(0.0),
        )
    };
    let meet = json!({"kind": "and", "operands": [passes("clean"), passes("unclean")]});
    let apart = json!({"kind": "not", "operand": meet});
    let check = |name: &str, class: &str, clean: &[usize], unclean: &[usize], out: &[usize]| {
        let ways = [
            ("out", drawn(out)),
            ("clean", drawn(clean)),
            ("unclean", drawn(unclean)),
        ];
        outcomes(name, &house.drawing, class, &apart, &ways)
    };
    let held: [String; 0] = [];
    let ([room, corridor], out) = (house.spaces, &house.out[..]);
    assert_eq!(
        check("meet", "IfcSpace", &[room], &[corridor], out),
        ["broken"]
    );
    assert_eq!(check("meet-2", "IfcDoor", &[room], &[corridor], out), held);
    // Through its own door only the room's way leads.
    let through = json!({"kind": "aggregate", "function": "sum",
        "over": {"kind": "measured", "name": format!("passing_routes;from=@clean;to=@out;{WALK}")},
        "value": chosen(&member("through"), &number(1.0), &number(0.0))});
    let one = compared(&through, "lessThanOrEquals", &number(0.0));
    let ways = [("out", drawn(out)), ("clean", drawn(&[room]))];
    let doors = outcomes("meet-3", &house.drawing, "IfcDoor", &one, &ways);
    assert_eq!(doors, ["broken"]);
    assert_eq!(check("meet-4", "IfcSpace", &[room], &[], out), held);
}
