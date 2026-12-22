//! Distances between footprints: each body's projected triangles indexed
//! once per check, and the search for the closest two, its steps counted
//! (#515).

use std::any::TypeId;
use std::cell::Cell;
use std::sync::Arc;

use axiolid_core::Point3;
use axioval_engine::{
    Bounds3, DerivationError, DerivationKind, DerivationStore, DerivationVersion, Inputs,
    Precision, ProximityError,
};

use super::bodies::{self, BodyKey};
use super::{Flat, Indexed, LINEAR_TOLERANCE, flat_box, flat_distance, flatten};
use crate::derivations::{self, AXIOLID_CORE, AXIOLID_MEASURE, AXIOLID_MESH, AXIOLID_SPATIAL};

/// What one certified distance between exact boundaries counts as: the
/// kernel's refinement is bounded by its own budget and took about as long
/// as this many triangle pairs between two doors with round handles.
pub(crate) const CERTIFIED_STEPS: u64 = 5_000;

/// Steps of a measurement counted against a budget. One step is one box or
/// one projected triangle compared.
pub(crate) struct Meter {
    taken: Cell<u64>,
    budget: u64,
}

impl Meter {
    pub(crate) fn new(budget: u64) -> Self {
        Self {
            taken: Cell::new(0),
            budget,
        }
    }

    pub(crate) fn unlimited() -> Self {
        Self::new(u64::MAX)
    }

    pub(crate) fn taken(&self) -> u64 {
        self.taken.get()
    }

    /// Counts `steps` before they are taken, refusing them past the budget.
    pub(crate) fn take(&self, steps: u64) -> Result<(), ProximityError> {
        self.taken.set(self.taken.get().saturating_add(steps));
        if self.taken.get() > self.budget {
            return Err(ProximityError::OverBudget {
                budget: self.budget,
            });
        }
        Ok(())
    }
}

/// The least distance between two footprints, zero within
/// [`LINEAR_TOLERANCE`].
///
/// `super::nearest` takes the items in the mesh's order, so on two finely
/// faceted bodies it first measures an arbitrary item against every other
/// and closes in slowly. Here the search starts from the distance `best` of
/// two items near each other ([`start`]) and leaves out what cannot be
/// nearer ([`facing`]); the items left are measured as there.
pub(crate) fn nearest(
    first: &Indexed<Flat>,
    second: &Indexed<Flat>,
    meter: &Meter,
) -> Result<f64, ProximityError> {
    let measure = |a: usize, b: usize| {
        let measured = flat_distance(&first.items[a], &second.items[b])?;
        if measured.is_finite() {
            Ok(measured)
        } else {
            Err(ProximityError::InvalidMeasurement)
        }
    };
    let (mut best, pair) = start(first, second, measure, meter)?;
    if best <= LINEAR_TOLERANCE {
        return Ok(0.0);
    }
    let (ours, theirs) = facing(first, second, best, pair, meter)?;
    let mut found;
    for a in ours {
        let a_box = &first.boxes[a];
        let near: &[usize] = if theirs.len() <= SCANNED {
            &theirs
        } else {
            found = second.near(&a_box.expanded(best));
            &found
        };
        meter.take(near.len() as u64)?;
        for &b in near {
            if a_box.gap(&second.boxes[b]) < best {
                best = best.min(measure(a, b)?);
            }
        }
        if best <= LINEAR_TOLERANCE {
            return Ok(0.0);
        }
    }
    Ok(best)
}

/// The items compared one by one rather than asked of the hierarchy.
const SCANNED: usize = 64;

/// The items of either side that may lie nearer than `best` to one of the
/// other's.
///
/// Along any direction two points are at least as far apart as their
/// positions differ, so an item reaching no farther toward the other side
/// than `best` before where that begins is not nearer than `best` to any
/// of it. Along the direction between the items of `pair`, which lie at
/// `best`, two round bodies apart keep the few faces between them. The
/// positions are compared with room for their rounding.
///
/// Of what is left, a pair nearer than `best` has each item's box nearer
/// than `best` to the box around the other side's items; the items that
/// are not are left out too.
fn facing(
    first: &Indexed<Flat>,
    second: &Indexed<Flat>,
    best: f64,
    (a, b): (usize, usize),
    meter: &Meter,
) -> Result<(Vec<usize>, Vec<usize>), ProximityError> {
    meter.take(2 * (first.items.len() + second.items.len()) as u64)?;
    let toward = direction(&first.boxes[a], &second.boxes[b]);
    let slack = 1e-9
        * [first.bounds, second.bounds]
            .iter()
            .flat_map(|bounds| bounds.min().into_iter().chain(bounds.max()))
            .fold(1.0_f64, |most, value| most.max(value.abs()));
    let reach = |set: &Indexed<Flat>, sign: f64| -> Vec<f64> {
        set.items
            .iter()
            .map(|flat| {
                corners(flat)
                    .iter()
                    .map(|p| sign * (p.x * toward[0] + p.y * toward[1]))
                    .fold(f64::NEG_INFINITY, f64::max)
            })
            .collect()
    };
    // How far each item reaches toward the other side, and the farthest.
    let (ours, theirs) = (reach(first, 1.0), reach(second, -1.0));
    let farthest = |reached: &[f64]| reached.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let (our_end, their_end) = (farthest(&ours), farthest(&theirs));
    let kept = |reached: &[f64], other_end: f64| -> Vec<usize> {
        reached
            .iter()
            .enumerate()
            .filter(|(_, reached)| **reached + other_end > -best - slack)
            .map(|(index, _)| index)
            .collect()
    };
    let (ours, theirs) = (kept(&ours, their_end), kept(&theirs, our_end));
    let near = |set: &Indexed<Flat>, kept: Vec<usize>, to: Option<Bounds3>| -> Vec<usize> {
        kept.into_iter()
            .filter(|index| to.is_some_and(|to| set.boxes[*index].gap(&to) < best))
            .collect()
    };
    let ours_box = around(ours.iter().map(|index| &first.boxes[*index]))?;
    let theirs_box = around(theirs.iter().map(|index| &second.boxes[*index]))?;
    Ok((
        near(first, ours, theirs_box),
        near(second, theirs, ours_box),
    ))
}

/// The unit direction in plan from one box to the other across the gap
/// between them; east where they meet.
fn direction(from: &Bounds3, to: &Bounds3) -> [f64; 2] {
    let across = |axis: usize| {
        let ahead = to.min()[axis] - from.max()[axis];
        let behind = to.max()[axis] - from.min()[axis];
        if ahead > 0.0 {
            ahead
        } else if behind < 0.0 {
            behind
        } else {
            0.0
        }
    };
    let (x, y) = (across(0), across(1));
    let length = x.hypot(y);
    if length > 0.0 && length.is_finite() {
        [x / length, y / length]
    } else {
        [1.0, 0.0]
    }
}

fn corners(flat: &Flat) -> &[Point3] {
    match flat {
        Flat::Triangle(corners) => corners,
        Flat::Segment(ends) => ends,
    }
}

/// The box around `boxes`; `None` around none.
fn around<'b>(
    mut boxes: impl Iterator<Item = &'b Bounds3>,
) -> Result<Option<Bounds3>, ProximityError> {
    let Some(first) = boxes.next() else {
        return Ok(None);
    };
    let (min, max) = boxes.fold((first.min(), first.max()), |(min, max), bounds| {
        (
            std::array::from_fn(|axis| min[axis].min(bounds.min()[axis])),
            std::array::from_fn(|axis| max[axis].max(bounds.max()[axis])),
        )
    });
    Bounds3::try_new(min, max).map(Some)
}

/// The rounds [`start`] takes at most: each reads every box of one side.
const ROUNDS: usize = 8;

/// The distance of two items near each other, and which: from the item of `first`
/// nearest `second`'s box, in turn the other side's item nearest the
/// present one, while that brings them closer.
fn start(
    first: &Indexed<Flat>,
    second: &Indexed<Flat>,
    measure: impl Fn(usize, usize) -> Result<f64, ProximityError>,
    meter: &Meter,
) -> Result<(f64, (usize, usize)), ProximityError> {
    let nearest_to = |set: &Indexed<Flat>, to: &Bounds3| {
        meter.take(set.boxes.len() as u64)?;
        set.boxes
            .iter()
            .enumerate()
            .map(|(index, bounds)| (index, bounds.gap(to)))
            .min_by(|(_, a), (_, b)| a.total_cmp(b))
            .map(|(index, _)| index)
            .ok_or(ProximityError::Unavailable)
    };
    let mut a = nearest_to(first, &second.bounds)?;
    let mut b = nearest_to(second, &first.boxes[a])?;
    let mut best = (measure(a, b)?, (a, b));
    for round in 0..ROUNDS {
        if round % 2 == 0 {
            a = nearest_to(first, &second.boxes[b])?;
        } else {
            b = nearest_to(second, &first.boxes[a])?;
        }
        let found = measure(a, b)?;
        if found >= best.0 {
            break;
        }
        best = (found, (a, b));
    }
    Ok(best)
}

/// What an indexed projected triangle takes: its corners, its box and its
/// share of the hierarchy.
const FLAT_BYTES: usize = 80 + 48 + 64;

/// The derivation kind of bodies' footprints as indexed projected
/// triangles. Keyed as the body's index ([`BodyKey`]), which names the mesh
/// projected.
pub(crate) struct PlanIndexes;

impl DerivationKind for PlanIndexes {
    const NAME: &'static str = "plan index";
    /// Bumped whenever the same key could index another footprint: the
    /// body's own index, the projection or the hierarchy changing what they
    /// return.
    const VERSION: DerivationVersion = DerivationVersion::new(
        1,
        &[AXIOLID_CORE, AXIOLID_MEASURE, AXIOLID_MESH, AXIOLID_SPATIAL],
    );
    type Key = BodyKey;
    /// A body that cannot be measured is refused alike for every pair.
    type Value = Result<Arc<Indexed<Flat>>, ProximityError>;

    fn build(key: &BodyKey, _: &Inputs<'_>) -> Result<Self::Value, DerivationError> {
        Ok(bodies::indexed(key).and_then(|body| {
            let flats: Vec<Flat> = body.soup.items.iter().map(flatten).collect();
            let boxes = flats.iter().map(flat_box).collect();
            Indexed::build(flats, boxes).map(Arc::new)
        }))
    }

    fn precision(key: &BodyKey) -> Option<Precision> {
        Some(key.precision)
    }

    fn size_hint(value: &Self::Value) -> Option<usize> {
        Some(
            value
                .as_ref()
                .map_or(0, |index| index.items.len() * FLAT_BYTES),
        )
    }

    fn keep_bytes() -> Option<u64> {
        Some(derivations::keep_bytes())
    }

    fn read_through() -> Option<Vec<TypeId>> {
        Some(super::kept::readers())
    }
}

/// The plan index of `key`'s body: the check's, built once for every pair,
/// rule and thread reading it; outside a check, built for this read alone.
pub(crate) fn indexed(key: &BodyKey) -> Result<Arc<Indexed<Flat>>, ProximityError> {
    DerivationStore::derive_current::<PlanIndexes>(key)
        .map_err(|_| ProximityError::Unavailable)?
        .as_ref()
        .clone()
}

#[cfg(test)]
mod tests {
    use super::super::AxiolidProximityService;
    use super::*;
    use crate::geometry::AxiolidGeometry;
    use axiolid_core::Point3;
    use axiolid_mesh::TriMesh;
    use axioval_engine::{
        KeyCompleteness, ProximityProjection, ProximityRequest, ProximityService,
    };
    use axioval_ir::{ObjectId, SourceId};

    fn id(local: &str) -> ObjectId {
        ObjectId::new(SourceId::new("cad", "m").unwrap(), local).unwrap()
    }

    /// A ball of `bands` bands of as many faces, so `bands²` triangles
    /// twice over, turned a little so no two balls align.
    fn ball(centre: [f64; 3], radius: f64, bands: u32) -> TriMesh {
        let (mut positions, mut indices) = (Vec::new(), Vec::new());
        for i in 0..=bands {
            let up = std::f64::consts::PI * f64::from(i) / f64::from(bands);
            for j in 0..bands {
                let round = std::f64::consts::TAU * (f64::from(j) + centre[0]) / f64::from(bands);
                positions.push(Point3::new(
                    centre[0] + radius * up.sin() * round.cos(),
                    centre[1] + radius * up.sin() * round.sin(),
                    centre[2] + radius * up.cos(),
                ));
            }
        }
        for i in 0..bands {
            for j in 0..bands {
                let (a, b) = (i * bands + j, i * bands + (j + 1) % bands);
                let (c, d) = (a + bands, b + bands);
                indices.extend([a, c, d, a, d, b]);
            }
        }
        TriMesh::new(positions, indices)
    }

    fn index_of(mesh: &TriMesh) -> Indexed<Flat> {
        let flats: Vec<Flat> = crate::geometry::triangles(mesh)
            .iter()
            .map(flatten)
            .collect();
        let boxes = flats.iter().map(flat_box).collect();
        Indexed::build(flats, boxes).unwrap()
    }

    /// The least distance over every pair, the search aside.
    fn exhaustive(first: &Indexed<Flat>, second: &Indexed<Flat>) -> f64 {
        let mut best = f64::INFINITY;
        for a in &first.items {
            for b in &second.items {
                best = best.min(flat_distance(a, b).unwrap());
            }
        }
        if best <= LINEAR_TOLERANCE { 0.0 } else { best }
    }

    /// Every pair measured alike, by the search, by the scan in mesh order
    /// it replaced and exhaustively, to the bit.
    #[test]
    fn the_nearest_search_finds_the_exhaustive_distance() {
        let mut measured = 0;
        for bands in [3, 5, 9] {
            for step in 0..60_u32 {
                let at = f64::from(step);
                let centre = [
                    (at * 0.77).sin() * 3.0,
                    (at * 1.31).cos() * 3.0,
                    (at * 0.4).sin(),
                ];
                let first = index_of(&ball([0.1, 0.2, 0.0], 1.0, bands));
                let second = index_of(&ball(centre, 0.4 + 0.02 * at, bands + 2));
                let expected = exhaustive(&first, &second);
                let found = nearest(&first, &second, &Meter::unlimited()).unwrap();
                let scanned = super::super::nearest(&first, &second, flat_distance).unwrap();
                assert_eq!(found.to_bits(), expected.to_bits(), "{bands} {step}");
                assert_eq!(found.to_bits(), scanned.to_bits(), "{bands} {step}");
                measured += usize::from(found > 0.0);
            }
        }
        assert!(measured > 60, "{measured}");
    }

    /// The steps two bodies apart take grow with their triangles, not with
    /// the pairs of them (#515).
    #[test]
    fn steps_grow_with_the_triangles_not_with_their_pairs() {
        let steps = |bands: u32| {
            let first = index_of(&ball([0.0; 3], 0.4, bands));
            let second = index_of(&ball([5.0, 1.0, 0.0], 0.4, bands));
            let meter = Meter::unlimited();
            nearest(&first, &second, &meter).unwrap();
            (meter.taken(), first.items.len() + second.items.len())
        };
        for bands in [12, 48, 96] {
            let (taken, triangles) = steps(bands);
            assert!(taken < 16 * triangles as u64, "{bands}: {taken}");
        }
    }

    /// The steps are the same whatever the store kept, and a budget they
    /// pass refuses by name.
    #[test]
    fn a_distance_past_its_budget_is_refused_and_counts_alike_when_kept() {
        let geometry = AxiolidGeometry::new()
            .with_mesh(id("a"), ball([0.0; 3], 0.4, 12))
            .with_mesh(id("b"), ball([2.0, 0.0, 0.0], 0.4, 12));
        let service = AxiolidProximityService::new(geometry);
        let request =
            ProximityRequest::projected(id("a"), id("b"), ProximityProjection::Horizontal).unwrap();
        let (alone, steps) = service.measure_distance_within(&request, u64::MAX);
        assert_eq!(alone, service.measure_distance(&request));
        let store = DerivationStore::new();
        let _entered = store.enter();
        for _ in 0..2 {
            let (kept, again) = service.measure_distance_within(&request, steps);
            assert_eq!((kept, again), (alone.clone(), steps));
        }
        let (refused, over) = service.measure_distance_within(&request, steps - 1);
        assert_eq!(
            refused,
            Err(ProximityError::OverBudget { budget: steps - 1 })
        );
        assert!(over >= steps);
    }

    /// Every input a footprint's index is built from is in its key (#439).
    #[test]
    fn changing_any_input_of_a_plan_index_changes_its_key() {
        let geometry = |radius: f64| {
            AxiolidGeometry::new()
                .with_mesh(id("ball"), ball([0.0; 3], radius, 6))
                .with_mesh(id("other"), ball([3.0; 3], 0.5, 6))
                .with_no_body(id("opening"))
                .with_void(id("opening"), ball([5.0; 3], 0.5, 6))
        };
        let (one, larger) = (geometry(1.0), geometry(2.0));
        let base = BodyKey::new(&one, &id("ball"), false);
        KeyCompleteness::<PlanIndexes, _>::new(base.clone(), |value| match value {
            Ok(index) => format!("{} in {:?}", index.items.len(), index.bounds),
            Err(error) => format!("refused: {error:?}"),
        })
        .same("the same inputs", BodyKey::new(&one, &id("ball"), false))
        .changes_value("the geometry", BodyKey::new(&larger, &id("ball"), false))
        .changes_value("the object", BodyKey::new(&one, &id("other"), false))
        .changes_value("measuring a void", BodyKey::new(&one, &id("opening"), true))
        // The poles' triangles stay degenerate and the others not.
        .input(
            "the tolerance",
            BodyKey {
                tolerance: [base.tolerance[0] + 1, base.tolerance[1]],
                ..base.clone()
            },
        )
        .precision(
            "the precision class",
            BodyKey {
                precision: Precision::fast(1.0e-3),
                ..base
            },
        )
        .check();
    }
}
