//! Distance maps over a level's free region, kept for every query over it
//! (#546).
//!
//! A map is a visibility graph over every corner of the level and every
//! target: up to [`ROUTE_BUDGET`] vertices, seconds each. Queries sharing
//! their targets (every room to the same exits) share one map
//! ([`WalkingMaps`]). The nearest of all other rooms has other targets from
//! every room, so [`Shared`] answers it from maps of halves of the rooms
//! that every room shares: the rooms are numbered, and a room's others are
//! those whose number differs from its own in the first binary digit, those
//! differing in the second, and so on. The nearest over those few maps is
//! the nearest of all others, and `2·log₂ n` maps answer all `n` rooms.

use std::any::TypeId;
use std::cmp::Ordering;
use std::sync::Arc;

use axiolid_core::Point2;
use axiolid_route::{DistanceMap, MapError, Reach, RouteError, Unreachable};
use axioval_engine::{
    DerivationError, DerivationKind, DerivationStore, DerivationVersion, Inputs,
    MetricRoutingServiceHandle, Precision,
};

use super::kept::Free;
use crate::derivations::{self, AXIOLID_CORE, AXIOLID_OVERLAY, AXIOLID_ROUTE};
use crate::walkable::{Plan, ROUTE_BUDGET};

/// A point by its coordinates' bits.
type Bits = [u64; 2];

fn bits(point: Point2) -> Bits {
    [point.x.to_bits(), point.y.to_bits()]
}

fn point([x, y]: Bits) -> Point2 {
    Point2::new(f64::from_bits(x), f64::from_bits(y))
}

/// Everything a map is built from (#439): the free region (by identity: the
/// key holds it), the barriers across it and the points it starts from, each
/// at its weight, all by their bits, and the precision class (#438); the
/// kind's version beside it. The graph is exact, so every reader asks Exact.
#[derive(Clone, PartialEq, Eq, Hash)]
pub(crate) struct MapKey {
    free: derivations::Over<Plan>,
    barriers: Vec<Vec<Bits>>,
    seeds: Vec<(Bits, u64)>,
    precision: Precision,
}

/// The derivation kind of distance maps over levels' free regions.
pub(crate) struct WalkingMaps;

impl DerivationKind for WalkingMaps {
    const NAME: &'static str = "walking map";
    /// Bumped whenever the same key could build another map: the visibility
    /// graph or the search over it changing what they return.
    const VERSION: DerivationVersion =
        DerivationVersion::new(1, &[AXIOLID_CORE, AXIOLID_OVERLAY, AXIOLID_ROUTE]);
    type Key = MapKey;
    /// A map the kernel refuses is refused alike for every query.
    type Value = Result<Arc<DistanceMap>, MapError>;

    fn build(key: &MapKey, _: &Inputs<'_>) -> Result<Self::Value, DerivationError> {
        let barriers: Vec<Vec<Point2>> = key
            .barriers
            .iter()
            .map(|barrier| barrier.iter().copied().map(point).collect())
            .collect();
        let seeds: Vec<(Point2, f64)> = key
            .seeds
            .iter()
            .map(|(at, weight)| (point(*at), f64::from_bits(*weight)))
            .collect();
        // With every weight zero this is `distance_map_within`.
        Ok(axiolid_route::distance_map_within_weighted(
            key.free.0.polygons(),
            &barriers,
            &seeds,
            ROUTE_BUDGET,
        )
        .map(Arc::new))
    }

    fn precision(key: &MapKey) -> Option<Precision> {
        Some(key.precision)
    }

    /// A graph of `n` vertices holds an edge for each two that see one
    /// another, at most `n²/2`, listed at both ends.
    fn size_hint(value: &Self::Value) -> Option<usize> {
        Some(value.as_ref().map_or(0, |map| {
            map.graph_vertices().pow(2) * std::mem::size_of::<(usize, f64)>() / 4
        }))
    }

    fn keep_bytes() -> Option<u64> {
        Some(derivations::keep_bytes())
    }

    fn read_through() -> Option<Vec<TypeId>> {
        Some(vec![TypeId::of::<MetricRoutingServiceHandle>()])
    }
}

/// The map over `free` from `seeds`, each starting at its weight, avoiding
/// `barriers`: the check's, built once for every query and thread reading
/// it; outside a check, for this read alone.
pub(super) fn map(
    free: &Free,
    barriers: &[Vec<Point2>],
    seeds: &[(Point2, f64)],
) -> Result<Arc<DistanceMap>, MapError> {
    DerivationStore::derive_current::<WalkingMaps>(&MapKey {
        free: derivations::Over(Arc::clone(free)),
        barriers: barriers
            .iter()
            .map(|barrier| barrier.iter().copied().map(bits).collect())
            .collect(),
        seeds: seeds
            .iter()
            .map(|(at, weight)| (bits(*at), weight.to_bits()))
            .collect(),
        precision: Precision::Exact,
    })
    .map_err(|_| MapError::Route(RouteError::Undecidable))?
    .as_ref()
    .clone()
}

/// Maps whose targets together are a query's.
pub(super) struct Shared {
    /// Each map with its targets' places among the query's.
    maps: Vec<(Arc<DistanceMap>, Vec<usize>)>,
    /// The vertices of the one map of all the targets, in its order.
    vertices: Vec<Point2>,
}

impl Shared {
    /// Maps answering for `targets`, each with the number of the floor it
    /// stands on, asked from floor `origin` of `floors`: `None` where one
    /// map of them all is as good, or the numbers do not part them from the
    /// origin.
    ///
    /// # Errors
    ///
    /// As the map of all the targets is refused, the vertex budget included.
    pub(super) fn try_new(
        free: &Free,
        barriers: &[Vec<Point2>],
        targets: &[(Point2, usize)],
        (origin, floors): (usize, usize),
    ) -> Result<Option<Self>, MapError> {
        let digits = floors.saturating_sub(1).bit_width();
        if targets.len() < 2 * digits as usize || targets.iter().any(|(_, floor)| *floor == origin)
        {
            return Ok(None);
        }
        // What the map of them all would refuse: with no vertex allowed the
        // kernel checks its input and counts the vertices, no more.
        let all: Vec<Point2> = targets.iter().map(|(at, _)| *at).collect();
        match axiolid_route::distance_map_within(free.polygons(), barriers, &all, 0) {
            Err(MapError::Route(RouteError::TooManyVertices { supplied, .. }))
                if supplied <= ROUTE_BUDGET => {}
            Err(MapError::Route(RouteError::TooManyVertices {
                supplied,
                lower_bound,
                ..
            })) => {
                return Err(MapError::Route(RouteError::TooManyVertices {
                    supplied,
                    budget: ROUTE_BUDGET,
                    lower_bound,
                }));
            }
            Err(error) => return Err(error),
            Ok(_) => return Ok(None),
        }
        let corners: Vec<Point2> = free
            .polygons()
            .iter()
            .flat_map(|polygon| std::iter::once(&polygon.outer).chain(&polygon.holes))
            .flat_map(|ring| ring.points.iter().copied())
            .chain(barriers.iter().flatten().copied())
            .collect();
        // A target on a corner is one vertex of either, and which decides
        // ties.
        if all.iter().any(|at| corners.contains(at)) {
            return Ok(None);
        }
        let mut maps = Vec::new();
        for digit in 0..digits {
            let half: Vec<usize> = (0..targets.len())
                .filter(|index| (targets[*index].1 ^ origin) >> digit & 1 == 1)
                .collect();
            if half.is_empty() {
                continue;
            }
            let seeds: Vec<(Point2, f64)> = half.iter().map(|index| (all[*index], 0.0)).collect();
            maps.push((map(free, barriers, &seeds)?, half));
        }
        let vertices = all.iter().copied().chain(corners).collect();
        Ok(Some(Self { maps, vertices }))
    }

    /// The vertices of each map's graph.
    pub(super) fn vertices(&self) -> Vec<usize> {
        self.maps
            .iter()
            .map(|(map, _)| map.graph_vertices())
            .collect()
    }

    /// What the map of all the targets answers from `from`.
    pub(super) fn nearest(&self, from: Point2) -> Result<Result<Reach, Unreachable>, RouteError> {
        let mut best: Option<Reach> = None;
        for (map, targets) in &self.maps {
            let mut reach = match map.nearest(from)? {
                Ok(reach) => reach,
                Err(Unreachable::StartOutside) => return Ok(Err(Unreachable::StartOutside)),
                Err(_) => continue,
            };
            reach.target = targets[reach.target];
            if best
                .as_ref()
                .is_none_or(|best| self.order(&reach, best) == Ordering::Less)
            {
                best = Some(reach);
            }
        }
        Ok(best.ok_or(Unreachable::DisconnectedComponents))
    }

    /// Which of two walks from one point the map of all the targets
    /// answers: the shorter; of two as long the one whose first vertex comes
    /// first in the graph; and where they part later, the one going on over
    /// the vertex nearer its target, then over the one that comes first,
    /// which is the one its search settled first.
    fn order(&self, a: &Reach, b: &Reach) -> Ordering {
        let shorter = a.distance.total_cmp(&b.distance);
        if shorter != Ordering::Equal {
            return shorter;
        }
        let rank = |at: Point2| {
            self.vertices
                .iter()
                .position(|vertex| *vertex == at)
                .unwrap_or(usize::MAX)
        };
        let (one, other) = (&a.route.polyline, &b.route.polyline);
        // How far each vertex lies from the target, summed as the search
        // sums it.
        let left = |line: &[Point2]| {
            let mut left = vec![0.0_f64; line.len()];
            for index in (0..line.len().saturating_sub(1)).rev() {
                left[index] = left[index + 1] + (line[index] - line[index + 1]).length();
            }
            left
        };
        let (one_left, other_left) = (left(one), left(other));
        for index in 1..one.len().min(other.len()) {
            let (p, q) = (one[index], other[index]);
            if p == q {
                continue;
            }
            let nearer = if index == 1 {
                Ordering::Equal
            } else {
                one_left[index].total_cmp(&other_left[index])
            };
            return nearer.then_with(|| rank(p).cmp(&rank(q)));
        }
        one.len()
            .cmp(&other.len())
            .then_with(|| a.target.cmp(&b.target))
    }
}

#[cfg(test)]
mod tests {
    use axioval_engine::KeyCompleteness;

    use super::*;
    use crate::walkable::{polygon, union};

    fn rectangle([x0, x1]: [f64; 2], [y0, y1]: [f64; 2], (cos, sin): (f64, f64)) -> Plan {
        let corner = |x: f64, y: f64| Point2::new(cos * x - sin * y, sin * x + cos * y);
        Plan::piece(
            polygon(vec![
                corner(x0, y0),
                corner(x1, y0),
                corner(x1, y1),
                corner(x0, y1),
            ])
            .unwrap(),
        )
    }

    /// `columns` by `rows` rooms of 4 m by 3 m, 0.2 m apart, joined by
    /// doors 1 m wide wherever `door` says, and the middle of each room,
    /// off by `aside`.
    fn grid(
        (columns, rows): (u32, u32),
        turn: (f64, f64),
        aside: f64,
        door: impl Fn(u32) -> bool,
    ) -> (Free, Vec<Point2>) {
        let (mut parts, mut middles, mut doors) = (Vec::new(), Vec::new(), 0);
        for row in 0..rows {
            for column in 0..columns {
                let (x, y) = (4.2 * f64::from(column), 3.2 * f64::from(row));
                parts.extend(
                    rectangle([x, x + 4.0], [y, y + 3.0], turn)
                        .polygons()
                        .to_vec(),
                );
                let (cos, sin) = turn;
                let (mx, my) = (x + 2.0 + aside, y + 1.5 + aside);
                middles.push(Point2::new(cos * mx - sin * my, sin * mx + cos * my));
                for (holds, xs, ys) in [
                    (column + 1 < columns, [x + 4.0, x + 4.2], [y + 1.0, y + 2.0]),
                    (row + 1 < rows, [x + 1.5, x + 2.5], [y + 3.0, y + 3.2]),
                ] {
                    if holds {
                        doors += 1;
                        if door(doors) {
                            parts.extend(rectangle(xs, ys, turn).polygons().to_vec());
                        }
                    }
                }
            }
        }
        (Arc::new(union(parts).unwrap()), middles)
    }

    /// From every room of regular and irregular grids the shared maps answer
    /// the nearest of all other rooms as the one map of them does: the same
    /// room, walk and length to the bit, equally long walks included, or as
    /// unreachable.
    #[test]
    fn shared_maps_answer_as_the_one_map_of_all_other_rooms() {
        let (mut reached, mut cut_off, mut ties) = (0, 0, 0);
        let turns = [(1.0, 0.0), (0.6, 0.8)];
        for (size, turn, aside, every) in [
            ((4, 3), turns[0], 0.0, 0),
            ((4, 3), turns[1], 0.0, 0),
            ((5, 2), turns[0], 0.7, 3),
            ((5, 2), turns[1], 0.0, 4),
            ((9, 1), turns[0], 0.0, 0),
            ((4, 3), turns[0], 0.3, 2),
            ((4, 3), turns[0], 0.0, 1),
        ] {
            let (free, middles) = grid(size, turn, aside, |door| every == 0 || door % every != 0);
            for origin in 0..middles.len() {
                let targets: Vec<(Point2, usize)> = middles
                    .iter()
                    .copied()
                    .enumerate()
                    .filter(|(room, _)| *room != origin)
                    .map(|(room, at)| (at, room))
                    .collect();
                let shared = Shared::try_new(&free, &[], &targets, (origin, middles.len()))
                    .unwrap()
                    .expect("enough rooms to share maps");
                let seeds: Vec<(Point2, f64)> = targets.iter().map(|(at, _)| (*at, 0.0)).collect();
                let one = map(&free, &[], &seeds).unwrap();
                let (ours, single) = (
                    shared.nearest(middles[origin]).unwrap(),
                    one.nearest(middles[origin]).unwrap(),
                );
                match (&ours, &single) {
                    (Ok(ours), Ok(single)) => {
                        assert_eq!(ours.target, single.target, "{size:?} {origin}");
                        assert_eq!(ours.route.polyline, single.route.polyline);
                        assert_eq!(ours.distance.to_bits(), single.distance.to_bits());
                        assert_eq!(ours.route.length.to_bits(), single.route.length.to_bits());
                        reached += 1;
                        // Another room as near.
                        ties += usize::from(shared.maps.iter().any(|(map, places)| {
                            map.nearest(middles[origin]).unwrap().is_ok_and(|other| {
                                other.distance.to_bits() == single.distance.to_bits()
                                    && places[other.target] != single.target
                            })
                        }));
                    }
                    (Err(Unreachable::DisconnectedComponents), Err(other)) => {
                        assert_eq!(*other, Unreachable::DisconnectedComponents);
                        cut_off += 1;
                    }
                    _ => panic!("{ours:?} against {single:?}"),
                }
            }
        }
        assert!(
            reached > 40 && cut_off >= 12 && ties > 5,
            "{reached} {cut_off} {ties}"
        );
    }

    /// All rooms of a level read as many maps as twice the digits of their
    /// number, and one map serves every origin with the same targets.
    #[test]
    fn the_rooms_of_a_level_share_their_maps() {
        let (free, middles) = grid((4, 3), (1.0, 0.0), 0.0, |_| true);
        let store = DerivationStore::new();
        let _entered = store.enter();
        let built = || {
            store
                .statistics()
                .into_iter()
                .find(|kind| kind.kind == WalkingMaps::NAME)
                .map_or(0, |kind| kind.builds)
        };
        for origin in 0..middles.len() {
            let targets: Vec<(Point2, usize)> = (0..middles.len())
                .filter(|room| *room != origin)
                .map(|room| (middles[room], room))
                .collect();
            let shared = Shared::try_new(&free, &[], &targets, (origin, middles.len())).unwrap();
            assert!(shared.is_some());
        }
        assert!(built() <= 8, "{}", built());
        let before = built();
        for _ in 0..3 {
            map(&free, &[], &[(middles[0], 0.0), (middles[5], 0.0)]).unwrap();
        }
        assert_eq!(built(), before + 1);
        // Too few targets to share maps, or one in the origin's own room.
        let few = [(middles[1], 1), (middles[2], 2)];
        assert!(
            Shared::try_new(&free, &[], &few, (0, 12))
                .unwrap()
                .is_none()
        );
        let own: Vec<(Point2, usize)> = middles.iter().copied().zip(0..).collect();
        assert!(
            Shared::try_new(&free, &[], &own, (0, 12))
                .unwrap()
                .is_none()
        );
    }

    /// What the one map refuses, the shared ones refuse alike.
    #[test]
    fn shared_maps_refuse_what_the_one_map_refuses() {
        let refusal = |free: &Free, targets: &[(Point2, usize)], floors: usize| {
            let seeds: Vec<(Point2, f64)> = targets.iter().map(|(at, _)| (*at, 0.0)).collect();
            let one = map(free, &[], &seeds).unwrap_err();
            let shared = Shared::try_new(free, &[], targets, (0, floors)).err();
            assert_eq!(shared, Some(one));
            one
        };
        let others = |middles: &[Point2]| -> Vec<(Point2, usize)> {
            middles.iter().copied().zip(0..).skip(1).collect()
        };
        let (free, middles) = grid((4, 3), (1.0, 0.0), 0.0, |_| true);
        let mut targets = others(&middles);
        targets[4].0 = Point2::new(-50.0, 0.0);
        let error = refusal(&free, &targets, 12);
        assert_eq!(error, MapError::TargetOutside { index: 4 });
        // Past the vertex budget all together, though not each half.
        let (free, middles) = grid((10, 6), (1.0, 0.0), 0.0, |_| true);
        let error = refusal(&free, &others(&middles), 60);
        assert!(matches!(
            error,
            MapError::Route(RouteError::TooManyVertices {
                budget: ROUTE_BUDGET,
                ..
            })
        ));
    }

    /// Every input a map is built from is in its key (#439).
    #[test]
    fn changing_any_input_of_a_walking_map_changes_its_key() {
        let (one, middles) = grid((3, 1), (1.0, 0.0), 0.0, |_| true);
        let (other, _) = grid((2, 2), (1.0, 0.0), 0.0, |_| true);
        let key = |free: &Free, barrier: Option<f64>, seeds: &[(Point2, f64)]| MapKey {
            free: derivations::Over(Arc::clone(free)),
            barriers: barrier
                .map(|x| vec![bits(Point2::new(x, 1.0)), bits(Point2::new(x, 2.0))])
                .into_iter()
                .collect(),
            seeds: seeds
                .iter()
                .map(|(at, weight)| (bits(*at), weight.to_bits()))
                .collect(),
            precision: Precision::Exact,
        };
        let base = key(&one, None, &[(middles[0], 0.0)]);
        // The distance from the middle room.
        KeyCompleteness::<WalkingMaps, _>::new(base.clone(), |value| match value {
            Ok(map) => format!(
                "{} {:?}",
                map.graph_vertices(),
                map.nearest(Point2::new(6.2, 1.5))
                    .map(|reach| reach.map(|reach| reach.distance))
            ),
            Err(error) => format!("refused: {error:?}"),
        })
        .same("the same inputs", key(&one, None, &[(middles[0], 0.0)]))
        .changes_value("the free region", key(&other, None, &[(middles[0], 0.0)]))
        .changes_value("a barrier", key(&one, Some(4.1), &[(middles[0], 0.0)]))
        .changes_value(
            "the points",
            key(&one, None, &[(middles[2], 0.0), (middles[0], 0.0)]),
        )
        .changes_value("a weight", key(&one, None, &[(middles[0], 2.0)]))
        .precision(
            "the precision class",
            MapKey {
                precision: Precision::fast(1.0e-3),
                ..base
            },
        )
        .check();
    }
}
