use super::{Asked, Place, Point, Shape};

fn asked(below: f64) -> Asked {
    Asked {
        below,
        recess: None,
        user: 0.6,
    }
}

/// `rings` turned by `angle` and moved by `by`.
fn placed(rings: &[Vec<Point>], angle: f64, by: Point) -> Vec<Vec<Point>> {
    let (sin, cos) = angle.sin_cos();
    rings
        .iter()
        .map(|ring| {
            ring.iter()
                .map(|[x, y]| [x * cos - y * sin + by[0], x * sin + y * cos + by[1]])
                .collect()
        })
        .collect()
}

/// The places of `rings` narrower than `below`, the same however they lie.
fn places(rings: &[Vec<Point>], below: f64) -> Vec<Place> {
    let found = |rings: &[Vec<Point>]| {
        let mut places = Shape::new(rings)
            .unwrap()
            .ways(&asked(below), &|_| true)
            .unwrap()
            .places;
        let key = |place: &Place| ((place.width * 1e6).round(), (place.length * 1e4).round());
        places.sort_by(|a, b| key(a).partial_cmp(&key(b)).unwrap());
        places
    };
    let plain = found(rings);
    for (angle, by) in [(0.7, [3.0, -8.0]), (2.9, [-40.0, 12.0]), (-1.2, [0.1, 0.2])] {
        let turned = found(&placed(rings, angle, by));
        assert_eq!(turned.len(), plain.len(), "{turned:?} is not {plain:?}");
        for (one, other) in turned.iter().zip(&plain) {
            assert!(
                (one.width - other.width).abs() < 1e-9 && (one.length - other.length).abs() < 1e-5,
                "{one:?} is not {other:?}"
            );
        }
        assert_eq!(
            turned.iter().filter(|place| place.bypassed).count(),
            plain.iter().filter(|place| place.bypassed).count()
        );
    }
    plain
}

fn near(value: f64, expected: f64) -> bool {
    (value - expected).abs() < 1e-5
}

fn hole(x: f64, y: f64, w: f64, d: f64) -> Vec<Point> {
    vec![[x, y], [x, y + d], [x + w, y + d], [x + w, y]]
}

fn corridor(length: f64, width: f64) -> Vec<Point> {
    vec![[0.0, 0.0], [length, 0.0], [length, width], [0.0, width]]
}

#[test]
fn a_straight_corridor_is_one_long_place() {
    let found = places(&[corridor(20.0, 2.0)], 2.5);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(near(found[0].width, 2.0) && near(found[0].length, 20.0));
    assert!(!found[0].bypassed);
    assert!(places(&[corridor(20.0, 2.0)], 2.0).is_empty());
}

#[test]
fn a_room_is_no_way() {
    assert!(places(&[corridor(5.0, 4.0)], 9.0).is_empty());
    let (low, high) = Shape::new(&[corridor(5.0, 4.0)])
        .unwrap()
        .widest(&|_| true)
        .unwrap();
    assert!((low - 4.0).abs() < 1e-12 && high < 4.001, "{low} {high}");
}

#[test]
fn a_narrow_stretch_has_its_width_and_length() {
    let ring = vec![
        [0.0, 0.0],
        [8.0, 0.0],
        [8.0, 0.8],
        [11.0, 0.8],
        [11.0, 0.0],
        [20.0, 0.0],
        [20.0, 2.0],
        [0.0, 2.0],
    ];
    let found = places(&[ring], 1.5);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        near(found[0].width, 1.2) && near(found[0].length, 3.0),
        "{found:?}"
    );
    assert!(near(found[0].middle[0], 9.5) && near(found[0].middle[1], 1.4));
}

#[test]
fn both_legs_of_a_corner_count_and_the_corner_does_not() {
    let ring = vec![
        [0.0, 0.0],
        [10.0, 0.0],
        [10.0, 8.0],
        [8.0, 8.0],
        [8.0, 2.0],
        [0.0, 2.0],
    ];
    let found = places(&[ring], 2.2);
    assert_eq!(found.len(), 2, "{found:?}");
    assert!(found.iter().all(|place| near(place.width, 2.0)));
}

#[test]
fn a_recess_is_no_way_and_a_deep_one_is() {
    let recess = |depth: f64| {
        vec![
            [0.0, 0.0],
            [20.0, 0.0],
            [20.0, 2.0],
            [10.6, 2.0],
            [10.6, 2.0 + depth],
            [10.0, 2.0 + depth],
            [10.0, 2.0],
            [0.0, 2.0],
        ]
    };
    assert!(places(&[recess(0.3)], 1.5).is_empty());
    let deep = places(&[recess(3.0)], 1.5);
    assert_eq!(deep.len(), 1, "{deep:?}");
    assert!(near(deep[0].width, 0.6), "{deep:?}");
    // Unless recesses are said to be as deep.
    let shape = Shape::new(&[recess(3.0)]).unwrap();
    assert!(
        shape
            .ways(
                &Asked {
                    recess: Some(3.5),
                    ..asked(1.5)
                },
                &|_| true
            )
            .unwrap()
            .places
            .is_empty()
    );
}

#[test]
fn a_plan_without_its_hairs_has_the_same_ways() {
    // A corridor whose sides jitter by a hundredth of a millimetre.
    let jitter = |index: u32| if index.is_multiple_of(2) { 1.0e-5 } else { 0.0 };
    let mut ring: Vec<Point> = (0..=40)
        .map(|index| [f64::from(index) * 0.5, jitter(index)])
        .collect();
    ring.extend(
        (0..=40)
            .rev()
            .map(|index| [f64::from(index) * 0.5, 2.0 - jitter(index)]),
    );
    let shape = Shape::new(&[ring, hole(10.0, 0.0001, 0.4, 0.5)]).unwrap();
    let plain = shape.simplified(1.0e-4).unwrap();
    assert!(plain.edge_count() <= 10, "{}", plain.edge_count());
    let ways = plain.ways(&asked(1.9), &|_| true).unwrap();
    assert!((ways.narrowest - 1.5).abs() < 2.0e-4, "{}", ways.narrowest);
}

#[test]
fn a_slit_leading_nowhere_is_no_way_and_a_pinch_between_rooms_is() {
    // 5 cm behind a cupboard closed at one end.
    let slit = vec![
        [0.0, 0.0],
        [6.0, 0.0],
        [6.0, 4.0],
        [1.0, 4.0],
        [1.0, 1.0],
        [0.05, 1.0],
        [0.05, 4.0],
        [0.0, 4.0],
    ];
    assert!(places(std::slice::from_ref(&slit), 0.99).is_empty());
    // It is one for whoever fits in.
    let thin = Asked {
        user: 0.04,
        ..asked(0.99)
    };
    let shape = Shape::new(&[slit]).unwrap();
    assert_eq!(shape.ways(&thin, &|_| true).unwrap().places.len(), 1);
    // As wide a gap between two rooms closes the way but for it.
    let pinch = vec![
        [0.0, 0.0],
        [3.0, 0.0],
        [3.0, 2.0],
        [3.1, 2.0],
        [3.1, 0.0],
        [6.0, 0.0],
        [6.0, 4.0],
        [3.1, 4.0],
        [3.1, 2.05],
        [3.0, 2.05],
        [3.0, 4.0],
        [0.0, 4.0],
    ];
    let found = places(&[pinch], 1.0);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(near(found[0].width, 0.05), "{found:?}");
}

#[test]
fn beside_a_column_the_wider_way_counts() {
    let with = |y: f64| [corridor(20.0, 2.4), hole(10.0, y, 0.4, 0.4)];
    // In the middle both are as wide: one counts, the other is bypassed.
    let found = places(&with(1.0), 1.5);
    assert_eq!(found.len(), 2, "{found:?}");
    assert!(found.iter().all(|place| near(place.width, 1.0)));
    assert!(found.iter().all(|place| near(place.length, 0.4)));
    assert_eq!(found.iter().filter(|place| place.bypassed).count(), 1);
    // Off it the gap behind is bypassed by the wider way before it.
    let found = places(&with(0.2), 1.9);
    assert_eq!(found.len(), 2, "{found:?}");
    assert!(near(found[0].width, 0.2) && found[0].bypassed, "{found:?}");
    assert!(near(found[1].width, 1.8) && !found[1].bypassed, "{found:?}");
}

#[test]
fn a_round_column_leaves_the_way_beside_it() {
    let round: Vec<Point> = (0..48)
        .rev()
        .map(|step| {
            let angle = f64::from(step) * std::f64::consts::TAU / 48.0;
            [10.0 + 0.3 * angle.cos(), 0.5 + 0.3 * angle.sin()]
        })
        .collect();
    let found = places(&[corridor(20.0, 2.0), round], 1.5);
    let way: Vec<_> = found.iter().filter(|place| !place.bypassed).collect();
    assert_eq!(way.len(), 1, "{found:?}");
    assert!(near(way[0].width, 1.2), "{found:?}");
    // Narrower than 1.5 m between the two places where the circle leaves it.
    assert!((way[0].length - 0.6).abs() < 0.01, "{found:?}");
}

#[test]
fn walls_running_together_narrow_the_way_to_where_it_ends() {
    // From 2 m to 1 m over 20 m: it ends 1 m wide, and is so narrow only
    // where it goes on as far as it is wide.
    let ring = vec![[0.0, 0.0], [20.0, 0.5], [20.0, 1.5], [0.0, 2.0]];
    let found = places(&[ring], 1.9);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].width > 1.0 && found[0].width < 1.06, "{found:?}");
}

#[test]
fn a_ring_about_a_block_is_as_wide_as_its_wider_ways() {
    // Ways of 1.0, 1.2, 1.5 and 1.6 m about a block: the narrowest is
    // bypassed by the other three.
    let block = hole(1.0, 1.2, 10.0, 8.0);
    let room = corridor(12.5, 10.8);
    let found = places(&[room, block], 1.8);
    let open: Vec<f64> = found
        .iter()
        .filter(|place| !place.bypassed)
        .map(|place| place.width)
        .collect();
    let around: Vec<f64> = found
        .iter()
        .filter(|place| place.bypassed)
        .map(|place| place.width)
        .collect();
    assert_eq!(around.len(), 1, "{found:?}");
    assert!(near(around[0], 1.0), "{found:?}");
    assert_eq!(open.len(), 3, "{found:?}");
    assert!(
        near(open[0], 1.2) && near(open[1], 1.5) && near(open[2], 1.6),
        "{found:?}"
    );
}

#[test]
fn two_corners_across_from_each_other_leave_a_pinch() {
    // Piers offset along the corridor: the way runs aslant between them.
    let ring = vec![
        [0.0, 0.0],
        [9.0, 0.0],
        [9.0, 1.2],
        [9.2, 1.2],
        [9.2, 0.0],
        [20.0, 0.0],
        [20.0, 2.4],
        [10.2, 2.4],
        [10.2, 1.2],
        [10.0, 1.2],
        [10.0, 2.4],
        [0.0, 2.4],
    ];
    let found = places(&[ring], 1.1);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(near(found[0].width, 0.8), "{found:?}");
}

#[test]
fn a_crossing_of_ways_has_the_width_of_each() {
    let ring = vec![
        [0.0, 0.0],
        [6.0, 0.0],
        [6.0, -7.0],
        [7.5, -7.0],
        [7.5, 0.0],
        [14.0, 0.0],
        [14.0, 1.8],
        [7.5, 1.8],
        [7.5, 9.0],
        [6.0, 9.0],
        [6.0, 1.8],
        [0.0, 1.8],
    ];
    let found = places(&[ring], 1.7);
    assert_eq!(found.len(), 2, "{found:?}");
    assert!(
        found.iter().all(|place| near(place.width, 1.5)),
        "{found:?}"
    );
}

/// A generator of the same numbers every time.
struct Dice(u64);

impl Dice {
    #[allow(clippy::cast_precision_loss)]
    fn between(&mut self, low: f64, high: f64) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        low + (high - low) * ((self.0 >> 33) as f64 / (1_u64 << 31) as f64)
    }
}

/// The widest way between places far from every wall is as wide as a grid
/// of points finds it, about blocks standing at random.
#[test]
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    clippy::cast_possible_wrap,
    clippy::too_many_lines
)]
fn the_widest_ways_are_those_a_grid_finds() {
    const STEP: f64 = 0.1;
    let (length, width) = (12.0, 9.0);
    let (columns, rows) = ((length / STEP) as usize + 1, (width / STEP) as usize + 1);
    let mut compared = 0;
    for seed in 1..=8 {
        let mut dice = Dice(seed * 7_919);
        let mut rings = vec![corridor(length, width)];
        let mut blocks: Vec<(Point, f64)> = Vec::new();
        for _ in 0..60 {
            let size = [dice.between(0.3, 2.0), dice.between(0.3, 2.0)];
            let reach = size[0].hypot(size[1]) / 2.0;
            let at = [
                dice.between(reach + 0.05, length - reach - 0.05),
                dice.between(reach + 0.05, width - reach - 0.05),
            ];
            if blocks
                .iter()
                .any(|(other, own)| (at[0] - other[0]).hypot(at[1] - other[1]) < own + reach + 0.05)
            {
                continue;
            }
            blocks.push((at, reach));
            let block = hole(-size[0] / 2.0, -size[1] / 2.0, size[0], size[1]);
            rings.extend(placed(&[block], dice.between(0.0, 3.0), at));
        }
        let shape = Shape::new(&rings).unwrap();
        let apart = shape
            .taken_apart()
            .unwrap_or_else(|why| panic!("{seed}: {why}"));

        // The grid's depths, and its points from the deepest down.
        let point = |index: usize| {
            [
                (index % columns) as f64 * STEP,
                (index / columns) as f64 * STEP,
            ]
        };
        let depths: Vec<f64> = (0..columns * rows)
            .map(|index| shape.depth(point(index)))
            .collect();
        let near = |index: usize| {
            let (x, y) = (index % columns, index / columns);
            let mut found = Vec::new();
            for (dx, dy) in [
                (0, 1),
                (1, 0),
                (1, 1),
                (0, -1),
                (-1, 0),
                (-1, -1),
                (1, -1),
                (-1, 1),
            ] {
                let (x, y) = (x as i64 + dx, y as i64 + dy);
                if x >= 0 && y >= 0 && x < columns as i64 && y < rows as i64 {
                    found.push(y as usize * columns + x as usize);
                }
            }
            found
        };
        // The deepest point of each piece.
        let inside = |ring: &[Point], p: Point| {
            let mut inside = false;
            for (place, a) in ring.iter().enumerate() {
                let b = ring[(place + 1) % ring.len()];
                if (a[1] > p[1]) != (b[1] > p[1])
                    && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0]
                {
                    inside = !inside;
                }
            }
            inside
        };
        let tops: Vec<(usize, usize)> = apart
            .pieces
            .corners
            .iter()
            .enumerate()
            // The blocks and the outside are pieces too, joined to none.
            .filter(|&(piece, _)| !apart.reached[piece].is_empty())
            .filter_map(|(piece, ring)| {
                (0..depths.len())
                    .filter(|&index| depths[index] > 0.0 && inside(ring, point(index)))
                    .max_by(|&a, &b| depths[a].total_cmp(&depths[b]))
                    .filter(|&top| near(top).iter().all(|&next| depths[next] <= depths[top]))
                    .map(|top| (piece, top))
            })
            .collect();
        let widest = |from: usize, to: usize| {
            let mut best = vec![0.0; apart.pieces.corners.len()];
            best[from] = f64::INFINITY;
            let mut pending = vec![from];
            while let Some(piece) = pending.pop() {
                for &(next, cut) in &apart.reached[piece] {
                    if best[next] == 0.0 {
                        best[next] = f64::min(best[piece], apart.widths[cut]);
                        pending.push(next);
                    }
                }
            }
            best[to]
        };
        for (index, &(piece, top)) in tops.iter().enumerate() {
            let &(other, goal) = &tops[(index * 7 + 3) % tops.len()];
            if piece == other {
                continue;
            }
            // The widest way over the grid: the depth at which both meet.
            let mut best = vec![0.0; depths.len()];
            best[top] = depths[top];
            let mut pending =
                std::collections::BinaryHeap::from([((depths[top] * 1e6) as u64, top)]);
            while let Some((_, at)) = pending.pop() {
                for next in near(at) {
                    let through = f64::min(best[at], depths[next]);
                    if through > best[next] {
                        best[next] = through;
                        pending.push(((through * 1e6) as u64, next));
                    }
                }
            }
            let exact = widest(piece, other)
                .min(2.0 * depths[top])
                .min(2.0 * depths[goal]);
            let found = 2.0 * best[goal];
            assert!(
                found <= exact + 2.0 * STEP && exact <= found + 4.0 * STEP,
                "{seed}: {found} over the grid is not {exact}"
            );
            compared += 1;
        }
    }
    assert!(compared > 80, "{compared}");
}
