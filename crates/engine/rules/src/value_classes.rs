//! Which stated values are one, where a rule keys or groups objects by a
//! value (#547, #551).
//!
//! A value stated exactly is its own key (`support::value_key`). A value the
//! engine knows only within bounds is not: two objects whose bounds read
//! alike may hold different values, and two overlapping ones may hold one.
//! So numbers of which any is known only within bounds, and numbers measured
//! from geometry, whose last digits decide nothing (#369), are compared pair
//! by pair through the one comparison every rule uses. The answer has three
//! values: surely one, surely two, or not known.

use std::collections::BTreeMap;

use axioval_engine::comparison::{self, Order};
use axioval_engine::expression::Unit;
use axioval_ir::{PropertyValue, QuantityDimension};

use crate::support::{CITED, Tolerance, number_bounds};

/// Whether a value is known only within bounds.
pub(crate) fn is_measured(value: &PropertyValue) -> bool {
    matches!(value, PropertyValue::Measured { .. })
}

/// `tolerance` for values of `dimension`, widened by the rounding of the
/// geometry they were measured from.
fn widened(
    tolerance: Tolerance,
    dimension: Option<QuantityDimension>,
    geometry: bool,
) -> Tolerance {
    if geometry {
        tolerance.and_measured(&Unit::of(dimension).of_measured())
    } else {
        tolerance
    }
}

/// Whether two stated values are one: `None` where that is not known.
///
/// `keys` tells whether their exact keys agree, which decides values stated
/// exactly, and values that are no numbers of one dimension.
pub(crate) fn same(
    [first, second]: [Option<&PropertyValue>; 2],
    keys: bool,
    geometry: bool,
) -> Option<bool> {
    let (Some(first), Some(second)) = (first, second) else {
        return Some(keys);
    };
    if !(geometry || is_measured(first) || is_measured(second)) {
        return Some(keys);
    }
    let (Some((a, b, held)), Some((c, d, dimension))) =
        (number_bounds(first), number_bounds(second))
    else {
        return Some(keys);
    };
    if held != dimension {
        return Some(false);
    }
    let tolerance = widened(Tolerance::EXACT, held, geometry);
    comparison::numbers(Order::Equal, (a, b), (c, d), &tolerance).ok()
}

/// The others of a list a value is, and may be, one with, by their place in
/// the list.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Near {
    surely: Vec<usize>,
    possibly: Vec<usize>,
}

/// What each of `values`, numbers of one `dimension`, is near under
/// `tolerance`.
fn near(
    values: &[(f64, f64)],
    dimension: Option<QuantityDimension>,
    tolerance: Tolerance,
    geometry: bool,
) -> Vec<Near> {
    let mut found = vec![Near::default(); values.len()];
    pairs(values, dimension, tolerance, geometry, |at, other, sure| {
        let near = &mut found[at];
        if sure {
            near.surely.push(other);
        } else {
            near.possibly.push(other);
        }
    });
    for near in &mut found {
        near.surely.sort_unstable();
        near.possibly.sort_unstable();
    }
    found
}

/// The others of a list a value is one with: how many, and the first of them
/// by their place in the list, at most [`CITED`] unless one lists them all.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Others {
    pub(crate) count: usize,
    pub(crate) first: Vec<usize>,
}

impl Others {
    fn add(&mut self, other: usize) {
        self.count += 1;
        let place = self.first.partition_point(|held| *held < other);
        if place < CITED {
            self.first.insert(place, other);
            self.first.truncate(CITED);
        }
    }
}

/// What a value is, and may be, one with, as far as a finding cites it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Nearest {
    pub(crate) surely: Others,
    pub(crate) possibly: Others,
}

/// [`near`], holding of each value's others the first few and their count: a
/// thousand values near one another are a million pairs.
pub(crate) fn nearest(
    values: &[(f64, f64)],
    dimension: Option<QuantityDimension>,
    tolerance: Tolerance,
    geometry: bool,
) -> Vec<Nearest> {
    let mut found = vec![Nearest::default(); values.len()];
    pairs(values, dimension, tolerance, geometry, |at, other, sure| {
        let near = &mut found[at];
        if sure {
            near.surely.add(other);
        } else {
            near.possibly.add(other);
        }
    });
    found
}

/// Tells `found` of each two of `values` that are near under `tolerance`, or
/// may be (not `sure`): once from either side.
///
/// Sorted by their lower ends, a value is compared with those after it until
/// one begins past its upper end and is surely another: later ones begin
/// farther away still, and a tolerance grows by less than the distance does.
fn pairs(
    values: &[(f64, f64)],
    dimension: Option<QuantityDimension>,
    tolerance: Tolerance,
    geometry: bool,
    mut found: impl FnMut(usize, usize, bool),
) {
    let tolerance = widened(tolerance, dimension, geometry);
    let mut order: Vec<usize> = (0..values.len()).collect();
    order.sort_by(|a, b| values[*a].0.total_cmp(&values[*b].0));
    for (at, &one) in order.iter().enumerate() {
        for &other in &order[at + 1..] {
            match comparison::numbers(Order::Equal, values[one], values[other], &tolerance) {
                Ok(true) => {
                    found(one, other, true);
                    found(other, one, true);
                }
                Ok(false) if values[other].0 > values[one].1 => break,
                Ok(false) => {}
                Err(_) => {
                    found(one, other, false);
                    found(other, one, false);
                }
            }
        }
    }
}

/// The class a key belongs to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Class {
    /// This one, named by the exact key of its first value.
    Sure(String),
    /// Not known: a class of its own, or one of these.
    Open(Vec<String>),
}

/// The class of each of `keys`, a value with its exact key.
///
/// Values stated exactly are classed by their keys. Where numbers of one
/// dimension are known only within bounds or measured from `geometry`, those
/// surely one with the same others are a class. A value that may be another
/// one is of no sure class; an exact value keeps its own beside an interval
/// that may hold it.
fn classes(keys: &[(&PropertyValue, &str)], geometry: bool) -> Vec<Class> {
    let mut classes: Vec<Class> = keys
        .iter()
        .map(|(_, key)| Class::Sure((*key).to_owned()))
        .collect();
    if !geometry && !keys.iter().any(|(value, _)| is_measured(value)) {
        return classes;
    }
    let mut dimensions: Vec<Option<QuantityDimension>> = Vec::new();
    for (value, _) in keys {
        if let Some((_, _, dimension)) = number_bounds(value)
            && !dimensions.contains(&dimension)
        {
            dimensions.push(dimension);
        }
    }
    for dimension in dimensions {
        let (places, values): (Vec<usize>, Vec<(f64, f64)>) = keys
            .iter()
            .enumerate()
            .filter_map(|(place, (value, _))| {
                number_bounds(value)
                    .filter(|(_, _, held)| *held == dimension)
                    .map(|(lower, upper, _)| (place, (lower, upper)))
            })
            .unzip();
        if !geometry && !places.iter().any(|place| is_measured(keys[*place].0)) {
            continue;
        }
        let near = near(&values, dimension, Tolerance::EXACT, geometry);
        let alike: Vec<Vec<usize>> = near
            .iter()
            .enumerate()
            .map(|(at, near)| {
                let mut alike = near.surely.clone();
                alike.push(at);
                alike.sort_unstable();
                alike
            })
            .collect();
        // Values each within the rounding of the next need not be within it
        // of one another, and are then no class.
        let sure: Vec<bool> = (0..places.len())
            .map(|at| {
                (near[at].possibly.is_empty() || !is_measured(keys[places[at]].0))
                    && alike[at].iter().all(|other| alike[*other] == alike[at])
            })
            .collect();
        let name = |at: usize| keys[places[alike[at][0]]].1.to_owned();
        for at in 0..places.len() {
            classes[places[at]] = if sure[at] {
                Class::Sure(name(at))
            } else {
                let mut reached: Vec<String> = near[at]
                    .surely
                    .iter()
                    .chain(&near[at].possibly)
                    .filter(|other| sure[**other])
                    .map(|other| name(*other))
                    .collect();
                reached.sort();
                reached.dedup();
                Class::Open(reached)
            };
        }
    }
    classes
}

/// The class each of `keys` belongs to among those of its scope ([`classes`]):
/// a scope, the value keyed by (`None` for an object without one, a class of
/// its own key) and its exact key.
pub(crate) fn classes_by<S: Ord>(
    keys: &[(S, Option<&PropertyValue>, &str)],
    geometry: bool,
) -> Vec<Class> {
    let mut found: Vec<Class> = keys
        .iter()
        .map(|(_, _, key)| Class::Sure((*key).to_owned()))
        .collect();
    if !geometry
        && !keys
            .iter()
            .any(|(_, value, _)| value.is_some_and(is_measured))
    {
        return found;
    }
    let mut scopes: BTreeMap<&S, Vec<usize>> = BTreeMap::new();
    for (place, (scope, value, _)) in keys.iter().enumerate() {
        if value.is_some() {
            scopes.entry(scope).or_default().push(place);
        }
    }
    for places in scopes.into_values() {
        let held: Vec<(&PropertyValue, &str)> = places
            .iter()
            .filter_map(|place| keys[*place].1.map(|value| (value, keys[*place].2)))
            .collect();
        for (place, class) in places.into_iter().zip(classes(&held, geometry)) {
            found[place] = class;
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A small generator, so every run sweeps the same values.
    struct Random(u64);

    impl Random {
        fn below(&mut self, limit: u64) -> u64 {
            self.0 = self
                .0
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (self.0 >> 33) % limit
        }
    }

    /// The sorted search finds what comparing every pair finds, for points
    /// and intervals of either sign, exact, rounded and under tolerances.
    #[test]
    fn the_search_finds_every_near_value() {
        let mut random = Random(7);
        let tolerances = [
            Tolerance::EXACT,
            Tolerance::new(0.3, 0.0, None),
            Tolerance::new(0.1, 0.2, None),
            Tolerance::new(0.0, 0.0, Some(0)),
        ];
        let (mut sure, mut possible) = (0, 0);
        for run in 0..4_000 {
            #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
            let values: Vec<(f64, f64)> = (0..random.below(if run % 40 == 0 { 60 } else { 12 }))
                .map(|_| {
                    let lower = random.below(60) as f64 / 10.0 - 3.0;
                    let lower = lower + [0.0, 1e-10, 3e-9][random.below(3) as usize];
                    let width = [0.0, 0.0, 0.2, 2.0][random.below(4) as usize];
                    (lower, lower + width)
                })
                .collect();
            let geometry = run % 2 == 0;
            let dimension = [
                None,
                Some(QuantityDimension::Length),
                Some(QuantityDimension::Area),
            ][run % 3];
            let tolerance = tolerances[run % 4];
            let compared = widened(tolerance, dimension, geometry);
            let found = near(&values, dimension, tolerance, geometry);
            let nearest = nearest(&values, dimension, tolerance, geometry);
            for (at, near) in found.iter().enumerate() {
                for (all, few) in [
                    (&near.surely, &nearest[at].surely),
                    (&near.possibly, &nearest[at].possibly),
                ] {
                    assert_eq!(few.count, all.len(), "{values:?} {at}");
                    assert_eq!(few.first, all[..all.len().min(CITED)], "{values:?} {at}");
                }
                let expected = |verdict: Option<bool>| -> Vec<usize> {
                    (0..values.len())
                        .filter(|other| *other != at)
                        .filter(|other| {
                            comparison::numbers(Order::Equal, values[at], values[*other], &compared)
                                .ok()
                                == verdict
                        })
                        .collect()
                };
                assert_eq!(near.surely, expected(Some(true)), "{values:?} {at}");
                assert_eq!(near.possibly, expected(None), "{values:?} {at}");
                sure += near.surely.len();
                possible += near.possibly.len();
            }
        }
        assert!(sure > 1_000 && possible > 1_000, "{sure} {possible}");
    }

    #[test]
    fn a_value_that_may_be_another_is_of_no_sure_class() {
        let length = |value: f64| PropertyValue::Quantity {
            value,
            dimension: QuantityDimension::Length,
        };
        let between = |lower: f64, upper: f64| PropertyValue::Measured {
            lower,
            upper,
            dimension: Some(QuantityDimension::Length),
        };
        let classed = |values: &[PropertyValue], geometry: bool| {
            let names: Vec<String> = (0..values.len()).map(|at| at.to_string()).collect();
            let keys: Vec<((), Option<&PropertyValue>, &str)> = values
                .iter()
                .zip(&names)
                .map(|(value, name)| ((), Some(value), name.as_str()))
                .collect();
            classes_by(&keys, geometry)
        };
        let sure = |name: &str| Class::Sure(name.to_owned());
        let open = |names: &[&str]| Class::Open(names.iter().map(|n| (*n).to_owned()).collect());
        assert_eq!(
            classed(
                &[
                    length(3.0),
                    between(2.9, 3.1),
                    between(3.05, 3.2),
                    between(5.0, 5.1),
                    PropertyValue::Decimal(3.0),
                    PropertyValue::String("3".into()),
                ],
                false
            ),
            [
                sure("0"),
                open(&["0"]),
                open(&[]),
                sure("3"),
                sure("4"),
                sure("5")
            ]
        );
        // Turned walls at one level but for the last digits are one class.
        assert_eq!(
            classed(&[length(3.0), length(3.0 + 1e-10), length(3.1)], true),
            [sure("0"), sure("0"), sure("2")]
        );
        // Each is within 2 nm of the next, the ends are not of each other.
        assert_eq!(
            classed(
                &[length(3.0), length(3.0 + 1.5e-9), length(3.0 + 3e-9)],
                true
            ),
            [open(&[]), open(&[]), open(&[])]
        );
    }
}
