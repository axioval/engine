//! Openings of a host made of several straight extrusions (#508): the
//! layers of a wall with no body of its own, or a body of several items,
//! measured as the one plate they make up.
#![allow(missing_docs)]

mod common;

use axioval_engine::RelationshipKind;
use axioval_ir::{BODY_SET, PropertyValue, QuantityDimension};
use common::{Model, id, measured};

const OPENINGS: &str = "path=voids:forward;length_axis=profile-x;height_axis=extrusion";
const FACE: &str = "middle_face_area;length_axis=profile-x;height_axis=extrusion";

type Vector = [f64; 3];

fn length(value: f64) -> PropertyValue {
    PropertyValue::Quantity {
        value,
        dimension: QuantityDimension::Length,
    }
}

/// Where a wall stands: turned about the vertical and moved, its length
/// along its own x.
#[derive(Clone, Copy)]
struct Stand {
    turn: (f64, f64),
    away: Vector,
}

const HERE: Stand = Stand {
    turn: (1.0, 0.0),
    away: [0.0; 3],
};

impl Stand {
    fn direction(&self, [x, y, z]: Vector) -> Vector {
        let (cos, sin) = self.turn;
        [x * cos - y * sin, x * sin + y * cos, z]
    }

    fn point(&self, point: Vector) -> Vector {
        let turned = self.direction(point);
        std::array::from_fn(|axis| turned[axis] + self.away[axis])
    }
}

/// A profile, in its own coordinates.
#[derive(Clone)]
enum Profile {
    Rectangle(f64, f64),
    Polygon(Vec<[f64; 2]>),
}

/// A straight extrusion in the wall's own coordinates.
#[derive(Clone)]
struct Extrusion {
    origin: Vector,
    axes: [Vector; 3],
    depth: f64,
    profile: Profile,
}

const UP: [Vector; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

/// The box from `low` to `high`, extruded up from its plan.
fn upright(low: Vector, high: Vector) -> Extrusion {
    Extrusion {
        origin: [
            f64::midpoint(low[0], high[0]),
            f64::midpoint(low[1], high[1]),
            low[2],
        ],
        axes: UP,
        depth: high[2] - low[2],
        profile: Profile::Rectangle(high[0] - low[0], high[1] - low[1]),
    }
}

/// The box from `low` to `high`, extruded through the wall from its face.
fn across(low: Vector, high: Vector) -> Extrusion {
    Extrusion {
        origin: [
            f64::midpoint(low[0], high[0]),
            high[1],
            f64::midpoint(low[2], high[2]),
        ],
        axes: [[1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, -1.0, 0.0]],
        depth: high[1] - low[1],
        profile: Profile::Rectangle(high[0] - low[0], high[2] - low[2]),
    }
}

/// States `extrusion`'s facts of `local` under `prefix`.
fn stated(
    mut model: Model,
    local: &str,
    prefix: &str,
    extrusion: &Extrusion,
    stand: &Stand,
) -> Model {
    let origin = stand.point(extrusion.origin);
    let axes = extrusion.axes.map(|axis| stand.direction(axis));
    let mut put = |name: &str, value: PropertyValue| {
        let model_ = std::mem::take(&mut model);
        model = model_.value(local, BODY_SET, &format!("{prefix}{name}"), value);
    };
    put("Kind", PropertyValue::String("extrusion".into()));
    put("Extrusion.Depth", length(extrusion.depth));
    for (component, axis) in ["X", "Y", "Z"].iter().enumerate() {
        put(
            &format!("Placement.Origin{axis}"),
            length(origin[component]),
        );
        put(
            &format!("Extrusion.Direction{axis}"),
            PropertyValue::Decimal(axes[2][component]),
        );
        for (name, vector) in ["XAxis", "YAxis", "ZAxis"].iter().zip(axes) {
            put(
                &format!("Placement.{name}{axis}"),
                PropertyValue::Decimal(vector[component]),
            );
        }
    }
    match &extrusion.profile {
        Profile::Rectangle(x, y) => {
            put("Profile.Type", PropertyValue::String("rectangle".into()));
            put("Profile.XDim", length(*x));
            put("Profile.YDim", length(*y));
        }
        Profile::Polygon(ring) => {
            put(
                "Profile.Type",
                PropertyValue::String("arbitrary-closed".into()),
            );
            for (axis, name) in ["Profile.OutlineX", "Profile.OutlineY"].iter().enumerate() {
                put(
                    name,
                    PropertyValue::List(ring.iter().map(|point| length(point[axis])).collect()),
                );
            }
        }
    }
    model
}

/// Wall `w` of its parts' `layers`, `w1` and on, with no body of its own.
fn layered(layers: &[Extrusion], stand: &Stand) -> Model {
    let mut model = made_of(layers, "Parts.", stand).known(&relation(RelationshipKind::Voids));
    for index in 1..=layers.len() {
        let layer = format!("w{index}");
        model = model.object(&layer, "layer").edge(
            &relation(RelationshipKind::Aggregation),
            "w",
            &layer,
        );
    }
    model
}

fn relation(kind: RelationshipKind) -> String {
    kind.relationship().as_str().to_owned()
}

/// Opening `local` of the wall's layer `layer` alone.
fn layer_opening(model: Model, local: &str, layer: &str, void: &Extrusion) -> Model {
    let model =
        model
            .object(local, "opening")
            .value(local, BODY_SET, "Count", PropertyValue::Integer(1));
    stated(model, local, "", void, &HERE).edge(&relation(RelationshipKind::Voids), layer, local)
}

/// Wall `w` of `items`, counted under `prefix`.
fn made_of(items: &[Extrusion], prefix: &str, stand: &Stand) -> Model {
    let count = i64::try_from(items.len()).unwrap();
    let mut model = Model::default().object("w", "wall").value(
        "w",
        BODY_SET,
        &format!("{prefix}Count"),
        PropertyValue::Integer(count),
    );
    if let ([only], "") = (items, prefix) {
        return stated(model, "w", "", only, stand);
    }
    for (index, item) in items.iter().enumerate() {
        model = stated(
            model,
            "w",
            &format!("{prefix}Item{}.", index + 1),
            item,
            stand,
        );
    }
    model
}

fn opening(model: Model, local: &str, void: &Extrusion, stand: &Stand) -> Model {
    let model =
        model
            .object(local, "opening")
            .value(local, BODY_SET, "Count", PropertyValue::Integer(1));
    stated(model, local, "", void, stand).edge("voids", "w", local)
}

/// The measured value of the wall, or why there is none.
fn read(model: Model, name: &str) -> Result<(f64, f64), String> {
    let (project, services) = model.services();
    measured(&services, &project, &id("w"), name).map(|value| {
        let value = value.unwrap();
        (value.0, value.1)
    })
}

fn is(value: Result<(f64, f64), String>, expected: f64) {
    let (low, high) = value.unwrap();
    assert!(
        (low - expected).abs() < 1e-7 && (high - expected).abs() < 1e-7,
        "[{low}, {high}] is not {expected}"
    );
}

/// The layers of the wall of #508, 6 m long, 3 m high and 0.365 m thick,
/// from plaster to insulation.
fn three_layers() -> Vec<Extrusion> {
    [(0.0, 0.015), (0.015, 0.315), (0.315, 0.365)]
        .map(|(from, to)| upright([0.0, from, 0.0], [6.0, to, 3.0]))
        .to_vec()
}

fn windows(mut model: Model, stand: &Stand) -> Model {
    for (local, x) in [("o1", 1.0), ("o2", 3.5)] {
        let void = across([x, -0.1, 0.9], [x + 1.25, 0.5, 2.3]);
        model = opening(model, local, &void, stand);
    }
    model
}

#[test]
fn the_openings_of_a_wall_of_layers_count_once() {
    let wall = || windows(layered(&three_layers(), &HERE), &HERE);
    is(read(wall(), &format!("opening_area;{OPENINGS}")), 3.5);
    is(read(wall(), &format!("opening_count;{OPENINGS}")), 2.0);
    is(read(wall(), FACE), 18.0);
    // As one solid of the same size.
    let solid = [upright([0.0; 3], [6.0, 0.365, 3.0])];
    let one = || windows(made_of(&solid, "", &HERE), &HERE);
    is(read(one(), &format!("opening_area;{OPENINGS}")), 3.5);
    is(read(one(), FACE), 18.0);
}

#[test]
fn a_recess_short_of_the_whole_walls_middle_plane_takes_nothing() {
    // Through the plaster and 0.1 m of the core: past the plaster's middle,
    // not the wall's.
    let void = across([1.0, -0.1, 1.0], [2.0, 0.115, 2.0]);
    let wall = opening(layered(&three_layers(), &HERE), "o", &void, &HERE);
    is(read(wall, &format!("opening_area;{OPENINGS}")), 0.0);
    // And from the other side past it.
    let void = across([1.0, 0.1, 1.0], [2.0, 0.5, 2.0]);
    let wall = opening(layered(&three_layers(), &HERE), "o", &void, &HERE);
    is(read(wall, &format!("opening_area;{OPENINGS}")), 1.0);
}

#[test]
fn a_body_of_several_stretches_is_one_wall() {
    // Butted end to end, and overlapping: a window across the joint counts
    // whole.
    for joint in [3.0, 2.8] {
        let stretches = [
            upright([0.0; 3], [3.0, 0.2, 3.0]),
            upright([joint, 0.0, 0.0], [6.0, 0.2, 3.0]),
        ];
        let void = across([2.5, -0.1, 1.0], [3.5, 0.3, 2.0]);
        let wall = || opening(made_of(&stretches, "", &HERE), "o", &void, &HERE);
        is(read(wall(), &format!("opening_area;{OPENINGS}")), 1.0);
        is(read(wall(), FACE), 18.0);
    }
    // Set 0.5 m apart, the window's middle is no wall.
    let apart = [
        upright([0.0; 3], [3.0, 0.2, 3.0]),
        upright([3.5, 0.0, 0.0], [6.0, 0.2, 3.0]),
    ];
    let void = across([2.5, -0.1, 1.0], [4.0, 0.3, 2.0]);
    let wall = opening(made_of(&apart, "", &HERE), "o", &void, &HERE);
    let refused = read(wall, &format!("opening_area;{OPENINGS}")).unwrap_err();
    assert!(refused.contains("no one plate there"), "{refused}");
}

#[test]
fn layers_that_are_no_plate_are_refused_by_name() {
    let area = format!("opening_area;{OPENINGS}");
    let refused = |layers: &[Extrusion], name: &str| {
        read(windows(layered(layers, &HERE), &HERE), name).unwrap_err()
    };
    // An air gap between the leaves.
    let mut gap = three_layers();
    gap[2] = upright([0.0, 0.355, 0.0], [6.0, 0.405, 3.0]);
    let why = refused(&gap, &area);
    assert!(why.contains("leave a gap of 0.04 m through it"), "{why}");
    // A profile turned a quarter: the face's axes name no one direction.
    let mut turned = three_layers();
    turned[1].axes = [[0.0, 1.0, 0.0], [-1.0, 0.0, 0.0], [0.0, 0.0, 1.0]];
    turned[1].profile = Profile::Rectangle(0.3, 6.0);
    let why = refused(&turned, &area);
    assert!(
        why.contains("item 2 of the 3") && why.contains("is turned against"),
        "{why}"
    );
    // One extruded another way.
    let mut lying = three_layers();
    lying[2] = across([0.0, 0.315, 0.0], [6.0, 0.365, 3.0]);
    let why = refused(&lying, &area);
    assert!(why.contains("extruded along another direction"), "{why}");
    // A layer ending 0.5 m below the others: no common face, so no face
    // area; the windows lie in all three all the same.
    let mut low = three_layers();
    low[0] = upright([0.0; 3], [6.0, 0.015, 2.5]);
    let why = refused(&low, FACE);
    assert!(
        why.contains("do not form one plate with common faces"),
        "{why}"
    );
    is(read(windows(layered(&low, &HERE), &HERE), &area), 3.5);
    // One that ends below the windows' heads.
    low[0] = upright([0.0; 3], [6.0, 0.015, 2.0]);
    let why = refused(&low, &area);
    assert!(why.contains("no one plate there"), "{why}");
    // A pier beside the windows doubles the thickness where it stands.
    let mut pier = three_layers();
    pier.push(upright([5.0, 0.365, 0.0], [5.5, 0.73, 3.0]));
    assert!(refused(&pier, FACE).contains("common faces"));
    assert!(refused(&pier, &area).contains("no one plate there"));
}

/// #538: openings that void a layer and not the wall are never passed over:
/// with none of the wall's taking them in, its area and count are open, by
/// the name of the layer; beside the wall's own, each counts once.
#[test]
fn a_wall_whose_layers_alone_are_voided_is_not_answered() {
    let area = format!("opening_area;{OPENINGS}");
    let count = format!("opening_count;{OPENINGS}");
    let window = |from: f64, to: f64| across([1.0, from, 0.9], [2.25, to, 2.3]);
    // The path's relationship is known, and reaches nothing.
    let bare = || layered(&three_layers(), &HERE).known("voids");
    is(read(bare(), &area), 0.0);
    is(read(bare(), &count), 0.0);
    let cut = |mut model: Model| {
        for (layer, (from, to)) in [(1, (0.0, 0.015)), (2, (0.015, 0.315)), (3, (0.315, 0.365))] {
            let void = window(from, to);
            model = layer_opening(model, &format!("c{layer}"), &format!("w{layer}"), &void);
        }
        model
    };
    for name in [&area, &count] {
        let why = read(cut(bare()), name).unwrap_err();
        assert!(
            why.contains("part test:model/w1 is voided by test:model/c1"),
            "{why}"
        );
    }
    // The face needs no opening.
    is(read(cut(bare()), FACE), 18.0);
    // One window cut from the wall and from each layer is one.
    let both = || opening(cut(bare()), "o", &window(-0.1, 0.5), &HERE);
    is(read(both(), &area), 1.75);
    is(read(both(), &count), 1.0);
    // The wall's is smaller, or stops short of the last layer.
    let smaller = opening(
        cut(bare()),
        "o",
        &across([1.0, -0.1, 0.9], [2.0, 0.5, 2.3]),
        &HERE,
    );
    assert!(read(smaller, &area).unwrap_err().contains("w1 is voided"));
    let short = opening(cut(bare()), "o", &window(-0.1, 0.3), &HERE);
    assert!(read(short, &area).unwrap_err().contains("is voided by"));
    // A chase in one layer, too small to count, is left out as any other.
    let chase = |model| {
        layer_opening(
            model,
            "c",
            "w2",
            &across([4.0, 0.015, 0.5], [4.1, 0.1, 1.0]),
        )
    };
    is(read(chase(bare()), &format!("{area};minimum=0.1")), 0.0);
    assert!(read(chase(bare()), &area).is_err());
}

/// A corner wall whose layers are mitred together has one outline, and the
/// face area of the same wall as one mitred solid; layers mitred apart have
/// none.
#[test]
fn mitred_layers_have_the_face_of_the_mitred_wall() {
    let leaf = |from: f64, to: f64, shift: f64| Extrusion {
        origin: [0.0; 3],
        axes: UP,
        depth: 3.0,
        profile: Profile::Polygon(vec![
            [0.0, from],
            [5.0 + from + shift, from],
            [5.0 + to + shift, to],
            [0.0, to],
        ]),
    };
    let wall = [
        leaf(0.0, 0.1, 0.0),
        leaf(0.1, 0.3, 0.0),
        leaf(0.3, 0.4, 0.0),
    ];
    let one = [leaf(0.0, 0.4, 0.0)];
    is(read(layered(&wall, &HERE), FACE), 5.2 * 3.0);
    is(read(made_of(&one, "", &HERE), FACE), 5.2 * 3.0);
    let window = across([4.0, -0.1, 1.0], [4.9, 0.5, 2.0]);
    let area = format!("opening_area;{OPENINGS}");
    is(
        read(opening(layered(&wall, &HERE), "o", &window, &HERE), &area),
        0.9,
    );
    // Past the short face's end, into the mitre.
    let window = across([4.0, -0.1, 1.0], [5.05, 0.5, 2.0]);
    for wall in [layered(&wall, &HERE), made_of(&one, "", &HERE)] {
        assert!(read(opening(wall, "o", &window, &HERE), &area).is_err());
    }
    let apart = [leaf(0.0, 0.1, 0.0), leaf(0.1, 0.4, 0.05)];
    let why = read(layered(&apart, &HERE), FACE).unwrap_err();
    assert!(why.contains("common faces"), "{why}");
}

struct Random(u64);

impl Random {
    fn below(&mut self, below: u32) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        u32::try_from((self.0 >> 20) % u64::from(below)).unwrap()
    }

    fn between(&mut self, low: f64, high: f64) -> f64 {
        low + (high - low) * f64::from(self.below(1 << 30)) / f64::from(1 << 30)
    }
}

/// Walls of layers, extruded up or through, some cut into stretches, turned
/// and far from the origin, their windows anywhere: each measures what the
/// same wall measures as one solid, or both refuse the opening that passes
/// the wall's end. `AXIOVAL_SWEEP` names more rounds.
#[test]
fn a_wall_of_layers_measures_as_the_same_wall_in_one_solid() {
    let mut random = Random(0x2545_f491_4f6c_dd1d);
    let turns = [(1.0, 0.0), (0.6, 0.8), (0.75_f64.sqrt(), 0.5), (-1.0, 0.0)];
    let places = [[0.0; 3], [-84.2, 517.3, 6.4], [3210.7, -2890.1, 11.0]];
    let (mut decided, mut refused) = (0, 0);
    let rounds = std::env::var("AXIOVAL_SWEEP")
        .ok()
        .and_then(|rounds| rounds.parse().ok())
        .unwrap_or(100_usize);
    for round in 0..rounds {
        let stand = Stand {
            turn: turns[round % 4],
            away: places[round / 4 % 3],
        };
        let size = [random.between(2.0, 9.0), 0.0, random.between(2.2, 4.0)];
        let mut faces = vec![0.0];
        for _ in 0..=random.below(4) {
            let last = faces[faces.len() - 1];
            faces.push(last + random.between(0.01, 0.3));
        }
        let thick = faces[faces.len() - 1];
        let up = random.below(2) == 0;
        let solid = |low: Vector, high: Vector| {
            if up {
                upright(low, high)
            } else {
                across(low, high)
            }
        };
        let mut items: Vec<Extrusion> = Vec::new();
        for pair in faces.windows(2) {
            // Some layers are drawn in two stretches, some of those lapped.
            let joint = random.between(0.2, 0.8) * size[0];
            let lap = if random.below(2) == 0 { 0.0 } else { 0.1 };
            if random.below(3) == 0 {
                items.push(solid([0.0, pair[0], 0.0], [joint + lap, pair[1], size[2]]));
                items.push(solid([joint, pair[0], 0.0], [size[0], pair[1], size[2]]));
            } else {
                items.push(solid([0.0, pair[0], 0.0], [size[0], pair[1], size[2]]));
            }
        }
        let one = [solid([0.0; 3], [size[0], thick, size[2]])];
        let mut voids = Vec::new();
        let mut known = Some(0.0);
        for slot in 0..=random.below(2) {
            // Side by side in halves of the wall, now and then past its end.
            let start = f64::from(slot) * size[0] / 2.0 + random.between(0.0, 0.3);
            let most = size[0] / 2.0 * if slot == 0 { 0.9 } else { 1.2 };
            let width = random.between(0.2, most.max(0.6) - 0.3);
            let sill = random.between(0.0, 1.0);
            let head = random.between(1.2, 2.2);
            let depth = match random.below(4) {
                0 => 0.3 * thick,
                1 => 0.7 * thick,
                _ => thick + 0.1,
            };
            voids.push(across([start, -0.05, sill], [start + width, depth, head]));
            known = known.filter(|_| start + width <= size[0]).map(|sum| {
                sum + if depth > 0.5 * thick {
                    width * (head - sill)
                } else {
                    0.0
                }
            });
        }
        let with = |mut model: Model| {
            for (index, void) in voids.iter().enumerate() {
                model = opening(model, &format!("o{index}"), void, &stand);
            }
            model
        };
        let names = if up {
            (format!("opening_area;{OPENINGS}"), FACE.to_owned())
        } else {
            let axes = "length_axis=profile-x;height_axis=profile-y";
            (
                format!("opening_area;path=voids:forward;{axes}"),
                format!("middle_face_area;{axes}"),
            )
        };
        let parts = read(with(layered(&items, &stand)), &names.0);
        let whole = read(with(made_of(&one, "", &stand)), &names.0);
        match (known, &parts, &whole) {
            (Some(known), Ok(_), Ok(_)) => {
                decided += 1;
                is(parts, known);
                is(whole, known);
            }
            (None, Err(_), Err(_)) => refused += 1,
            other => panic!("{round}: {other:?}"),
        }
        is(read(layered(&items, &stand), &names.1), size[0] * size[2]);
        is(read(made_of(&one, "", &stand), &names.1), size[0] * size[2]);
    }
    println!("{decided} measured, {refused} refused");
    assert!(decided > rounds / 2 && refused > 2, "{decided} {refused}");
}
