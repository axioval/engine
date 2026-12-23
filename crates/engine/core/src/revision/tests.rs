use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};

use axioval_ir::SourceId;

use super::*;
use crate::{
    DerivationError, DerivationKind, DerivationStore, DerivationVersion, Inputs, KeyCompleteness,
    Parallelism, Precision, ServiceRegistry,
};

/// Held by each test for as long as it runs: whether messages are noted is
/// the process's, and an answer kept without notes is measured again while
/// they are.
fn alone() -> MutexGuard<'static, ()> {
    static RUNNING: Mutex<()> = Mutex::new(());
    lock(&RUNNING)
}

fn id(local: &str) -> ObjectId {
    ObjectId::new(SourceId::new("cad", "m").unwrap(), local).unwrap()
}

/// A geometry of heights on a line, noting every question.
#[derive(Default)]
struct Heights {
    objects: BTreeMap<ObjectId, (f64, f64)>,
    state: u32,
    asked: AtomicUsize,
    asked_every: AtomicUsize,
}

impl Heights {
    fn of(objects: &[(&str, f64, f64)]) -> Self {
        Self {
            objects: objects
                .iter()
                .map(|(name, at, height)| (id(name), (*at, *height)))
                .collect(),
            ..Self::default()
        }
    }

    fn height(&self, object: &ObjectId) -> Option<f64> {
        note_object(object);
        self.objects.get(object).map(|(_, height)| *height)
    }

    /// The names of the objects standing within `[low, high]`.
    fn within(&self, objects: &[ObjectId], low: f64, high: f64) -> Vec<String> {
        objects
            .iter()
            .filter(|object| {
                let apart = Apart::new(
                    (*object).clone(),
                    ([low, 0.0, 0.0], [high, 0.0, 0.0]),
                    false,
                );
                if self.apart(&apart) {
                    note_apart(apart);
                    return false;
                }
                note_object(object);
                self.objects.contains_key(object)
            })
            .map(ToString::to_string)
            .collect()
    }
}

impl MeasuredContent for Heights {
    fn state(&self) -> ContentDigest {
        ContentDigest::of(&self.state)
    }
    fn object(&self, object: &ObjectId) -> ContentDigest {
        ContentDigest::of(&self.objects.get(object))
    }
    fn every(&self) -> ContentDigest {
        ContentDigest::of(&self.objects)
    }
    fn all_within(
        &self,
        (low, high): ([f64; 3], [f64; 3]),
        _: bool,
        known: &dyn Fn(&ObjectId) -> bool,
    ) -> bool {
        self.objects
            .iter()
            .filter(|(_, (at, _))| *at >= low[0] && *at <= high[0])
            .all(|(object, _)| known(object))
    }
    fn aspect(&self, aspect: &'static str) -> Option<ContentDigest> {
        (aspect == "count").then(|| ContentDigest::of(&self.objects.len()))
    }
    fn apart(&self, apart: &Apart) -> bool {
        let (low, high) = apart.region();
        self.objects
            .get(apart.object())
            .is_some_and(|(at, _)| *at < low[0] || *at > high[0])
    }
    fn ask_again(&self, asked: Asked<'_>) {
        match asked {
            Asked::Object(_) => self.asked.fetch_add(1, Ordering::Relaxed),
            Asked::Every => self.asked_every.fetch_add(1, Ordering::Relaxed),
        };
    }
}

/// `measure` of `heights` for `request`, kept in `store`, and whether it
/// was taken.
fn asked<T: Clone + Send + Sync + 'static>(
    store: &KeptMeasurements,
    heights: &Heights,
    request: &impl Debug,
    measure: impl FnOnce() -> T,
) -> (T, bool) {
    let _store = store.enter();
    let mut taken = false;
    let answer = kept(("test", "height"), Some(heights), request, || {
        taken = true;
        measure()
    });
    (answer, taken)
}

#[test]
fn an_answer_is_reused_until_an_object_it_read_changes() {
    let _alone = alone();
    let store = KeptMeasurements::new();
    let ask = |heights: &Heights| asked(&store, heights, &"a", || heights.height(&id("a")));
    let first = Heights::of(&[("a", 0.0, 2.5), ("b", 1.0, 3.0)]);
    assert_eq!(ask(&first), (Some(2.5), true));
    assert_eq!(ask(&first), (Some(2.5), false));
    // Another object is no part of it, one that appears included.
    let other = Heights::of(&[("a", 0.0, 2.5), ("b", 1.0, 9.0), ("c", 5.0, 1.0)]);
    assert_eq!(ask(&other), (Some(2.5), false));
    let changed = Heights::of(&[("a", 0.0, 2.6), ("b", 1.0, 3.0)]);
    assert_eq!(ask(&changed), (Some(2.6), true));
    let gone = Heights::of(&[("b", 1.0, 3.0)]);
    assert_eq!(ask(&gone), (None, true));
    // Every content's answer is still held.
    assert_eq!(ask(&first), (Some(2.5), false));
    assert_eq!(ask(&gone), (None, false));
    assert_eq!(store.len(), 3);
    let statistics = store.take_statistics();
    assert_eq!(statistics.len(), 1);
    let KeptStatistics {
        service,
        question,
        reused,
        measured,
        unkept,
    } = statistics[0];
    assert_eq!((service, question), ("test", "height"));
    assert_eq!((reused, measured, unkept), (4, 3, 0));
    assert!(store.statistics().is_empty());
}

#[test]
fn an_answer_is_its_requests_its_services_and_its_budgets() {
    let _alone = alone();
    let store = KeptMeasurements::new();
    let mut heights = Heights::of(&[("a", 0.0, 2.5)]);
    let ask = |heights: &Heights, request: f64| {
        asked(&store, heights, &request, || heights.height(&id("a"))).1
    };
    assert!(ask(&heights, 0.0));
    assert!(!ask(&heights, 0.0));
    // To the bit: these two print differently.
    assert!(ask(&heights, -0.0));
    assert!(ask(&heights, 0.1 + 0.2));
    assert!(ask(&heights, 0.3));
    let budget = Arc::new(crate::MemoryBudget::new(1 << 20));
    {
        let _budget = budget.enter();
        assert!(ask(&heights, 0.0));
        assert!(!ask(&heights, 0.0));
    }
    heights.state = 1;
    assert!(ask(&heights, 0.0));
    // Another question taking the same request.
    let _store = store.enter();
    let mut taken = false;
    kept(("test", "width"), Some(&heights), &0.0, || {
        taken = true;
        heights.height(&id("a"))
    });
    assert!(taken);
}

#[test]
fn a_reused_answers_messages_are_noted_as_when_it_was_measured() {
    let _alone = alone();
    let store = KeptMeasurements::new();
    let heights = Arc::new(Heights::of(&[("a", 0.0, 2.5)]));
    let ask = || {
        asked(&store, &heights, &"a", || {
            // Worded on a worker, within a value built apart.
            let (text, reads) = recorded(|| {
                Parallelism::new(2.try_into().unwrap())
                    .map_ordered(&[1, 2], |at| {
                        let object = id("a");
                        axioval_ir::message!("{object} refuses for the {at}th time", object, at)
                    })
                    .remove(0)
            });
            note_value(reads.as_ref());
            heights.height(&id("a"));
            text
        })
    };
    let (text, taken) = ask();
    assert!(taken);
    {
        // Kept before anybody asked how messages are composed: measured
        // again for a host that does.
        let recording = wording::Recording::start();
        let (again, taken) = ask();
        assert!(taken);
        assert_eq!(again, text);
        assert!(recording.knows(&again));
    }
    {
        let recording = wording::Recording::start();
        let (again, taken) = ask();
        assert!(!taken);
        assert!(recording.knows(&again));
    }
    assert!(!ask().1);
}

#[test]
fn a_question_about_every_object_notices_one_that_appears() {
    let _alone = alone();
    let store = KeptMeasurements::new();
    let ask = |heights: &Heights| {
        asked(&store, heights, &"tallest", || {
            note_every();
            heights.objects.len()
        })
    };
    assert_eq!(ask(&Heights::of(&[("a", 0.0, 2.5)])), (1, true));
    let more = Heights::of(&[("a", 0.0, 2.5), ("b", 0.0, 1.0)]);
    assert_eq!(ask(&more), (2, true));
    assert_eq!(ask(&more), (2, false));
    assert_eq!(more.asked_every.load(Ordering::Relaxed), 1);
}

#[test]
fn a_search_of_every_object_in_a_region_notices_one_that_comes_there() {
    let _alone = alone();
    let store = KeptMeasurements::new();
    let search = |heights: &Heights, noting: bool| {
        asked(&store, heights, &noting, || {
            note_within(([0.0; 3], [10.0; 3]), false);
            let found: Vec<ObjectId> = heights
                .objects
                .iter()
                .filter(|(_, (at, _))| (0.0..=10.0).contains(at))
                .map(|(object, _)| object.clone())
                .collect();
            if noting {
                found.iter().for_each(note_object);
            }
            found.len()
        })
    };
    let one = Heights::of(&[("a", 1.0, 1.0), ("far", 50.0, 1.0)]);
    assert_eq!(search(&one, true), (1, true));
    // Elsewhere one changes, another appears.
    let elsewhere = Heights::of(&[("a", 1.0, 1.0), ("far", 40.0, 9.0), ("new", 60.0, 1.0)]);
    assert_eq!(search(&elsewhere, true), (1, false));
    let moved = Heights::of(&[("a", 1.0, 1.0), ("far", 9.0, 1.0)]);
    assert_eq!(search(&moved, true), (2, true));
    let left = Heights::of(&[("a", 11.0, 1.0), ("far", 50.0, 1.0)]);
    assert_eq!(search(&left, true), (0, true));
    // One noting less than it found is measured every time.
    assert_eq!(search(&one, false), (1, true));
    assert_eq!(search(&one, false), (1, true));
}

#[test]
fn an_aspect_read_is_compared_by_its_digest_and_an_unknown_one_never_kept() {
    let _alone = alone();
    let store = KeptMeasurements::new();
    let ask = |heights: &Heights, aspect: &'static str| {
        asked(&store, heights, &aspect, || {
            note_aspect(aspect);
            heights.objects.len()
        })
    };
    let one = Heights::of(&[("a", 1.0, 1.0)]);
    assert_eq!(ask(&one, "count"), (1, true));
    let taller = Heights::of(&[("a", 1.0, 7.0)]);
    assert_eq!(ask(&taller, "count"), (1, false));
    let two = Heights::of(&[("a", 1.0, 1.0), ("b", 1.0, 1.0)]);
    assert_eq!(ask(&two, "count"), (2, true));
    assert!(ask(&one, "colour").1 && ask(&one, "colour").1);
}

#[test]
fn an_object_read_as_apart_may_change_until_it_is_not() {
    let _alone = alone();
    let store = KeptMeasurements::new();
    let objects = [id("near"), id("far")];
    let ask = |heights: &Heights| {
        asked(&store, heights, &objects, || {
            heights.within(&objects, 0.0, 10.0)
        })
    };
    let near = vec![id("near").to_string()];
    let (answer, taken) = ask(&Heights::of(&[("near", 1.0, 1.0), ("far", 50.0, 1.0)]));
    assert_eq!((answer, taken), (near.clone(), true));
    // Moved and grown, but still elsewhere; its question is asked again.
    let moved = Heights::of(&[("near", 1.0, 1.0), ("far", 40.0, 7.0)]);
    assert_eq!(ask(&moved), (near.clone(), false));
    assert_eq!(moved.asked.load(Ordering::Relaxed), 2);
    // Gone, it is no longer known to stand elsewhere.
    let gone = Heights::of(&[("near", 1.0, 1.0)]);
    assert_eq!(ask(&gone), (near, true));
    let (answer, taken) = ask(&Heights::of(&[("near", 1.0, 1.0), ("far", 9.0, 1.0)]));
    assert_eq!((answer.len(), taken), (2, true));
}

/// A search of `[0, 10]` for the objects a request names.
#[derive(Clone, Debug, PartialEq)]
struct Search(Vec<ObjectId>);

impl Listing for Search {
    fn list(&self) -> &[ObjectId] {
        &self.0
    }
    fn unlisted(&self) -> Self {
        Self(Vec::new())
    }
}

/// How a search says what it read of its list.
#[derive(Clone, Copy, PartialEq)]
enum Read {
    /// Each object as read or as apart, and not that the region decided.
    Whole,
    /// Each object, and the region ([`note_listed`]).
    Each,
    /// Those near and two halves of the region ([`note_searched`]).
    Near,
}

/// What `heights` holds within the region of the objects `named`, stated
/// with the request it answers, and whether it was measured, `reading` the
/// list.
fn searched(
    store: &KeptMeasurements,
    heights: &Heights,
    named: &[&str],
    reading: Read,
) -> (Vec<String>, bool) {
    let mut named: Vec<ObjectId> = named.iter().map(|name| id(name)).collect();
    named.sort();
    let request = Search(named);
    let _store = store.enter();
    let mut taken = false;
    let (answered, found) = kept_listed(
        ("test", "search"),
        Some(heights),
        &request,
        || {
            taken = true;
            let found = match reading {
                Read::Near => {
                    note_searched(&[
                        (([0.0; 3], [5.0, 0.0, 0.0]), false),
                        (([5.0, 0.0, 0.0], [10.0, 0.0, 0.0]), false),
                    ]);
                    // One the geometry holds nothing of is not known to lie
                    // apart.
                    let place = |object: &ObjectId| heights.objects.get(object).map(|held| held.0);
                    let near = |at: f64| (0.0..=10.0).contains(&at);
                    let list = request.list().iter();
                    list.filter(|object| place(object).is_none_or(near))
                        .inspect(|object| note_object(object))
                        .filter(|object| place(object).is_some())
                        .map(ToString::to_string)
                        .collect()
                }
                Read::Whole | Read::Each => {
                    if reading == Read::Each {
                        note_listed(([0.0; 3], [10.0, 0.0, 0.0]), false);
                    }
                    heights.within(request.list(), 0.0, 10.0)
                }
            };
            (request.clone(), found)
        },
        |(_, found), request| (request.clone(), found),
    );
    assert_eq!(answered, request, "the answer is another request's");
    (found, taken)
}

#[test]
fn an_object_apart_may_join_or_leave_the_list_searched() {
    let _alone = alone();
    for reading in [Read::Each, Read::Near] {
        joining_and_leaving(reading);
    }
}

fn joining_and_leaving(reading: Read) {
    let heights = Heights::of(&[("a", 1.0, 1.0), ("b", 2.0, 1.0), ("x", 50.0, 1.0)]);
    let shown =
        |names: &[&str]| -> Vec<String> { names.iter().map(|name| id(name).to_string()).collect() };
    let store = KeptMeasurements::new();
    let ask = |heights: &Heights, named: &[&str]| searched(&store, heights, named, reading);
    assert_eq!(ask(&heights, &["a", "x"]), (shown(&["a"]), true));
    // Left out, or another named, where both lie apart.
    let grown = Heights::of(&[
        ("a", 1.0, 1.0),
        ("b", 2.0, 1.0),
        ("x", 50.0, 1.0),
        ("y", 60.0, 1.0),
    ]);
    assert_eq!(ask(&heights, &["a"]), (shown(&["a"]), false));
    assert_eq!(ask(&grown, &["a", "x", "y"]), (shown(&["a"]), false));
    // One that takes part, joining or leaving.
    assert_eq!(ask(&grown, &["a", "b", "x"]), (shown(&["a", "b"]), true));
    assert_eq!(ask(&grown, &["b", "x"]), (shown(&["b"]), true));
    assert_eq!(ask(&grown, &[]), (shown(&[]), true));
    // An object apart is gone from the geometry with the list, or stays
    // named without being known.
    let gone = Heights::of(&[("a", 1.0, 1.0), ("b", 2.0, 1.0)]);
    assert_eq!(ask(&gone, &["a"]), (shown(&["a"]), false));
    assert_eq!(ask(&gone, &["a", "x"]), (shown(&["a"]), true));
    // One that joined and then came near.
    let near = Heights::of(&[("a", 1.0, 1.0), ("b", 2.0, 1.0), ("y", 6.0, 1.0)]);
    assert_eq!(ask(&near, &["a", "y"]), (shown(&["a", "y"]), true));
}

/// An answer noting its search once for the whole list notices one of the
/// list that comes near, and counts the list once for all its answers.
#[test]
fn a_list_searched_is_held_once_and_watched_whole() {
    let _alone = alone();
    let store = KeptMeasurements::new();
    let given = Heights::of(&[("a", 1.0, 1.0), ("x", 50.0, 1.0)]);
    let list = [id("a"), id("x")];
    let mut taken = 0;
    let mut ask = |heights: &Heights, question: u32| {
        let _store = store.enter();
        kept_past(("test", "past"), Some(heights), (&question, &list), || {
            taken += 1;
            note_searched(&[(([0.0; 3], [10.0, 0.0, 0.0]), false)]);
            note_object(&list[0]);
        });
        taken
    };
    assert_eq!((ask(&given, 1), ask(&given, 2), ask(&given, 1)), (1, 2, 2));
    let elsewhere = Heights::of(&[("a", 1.0, 1.0), ("x", 40.0, 3.0)]);
    assert_eq!(ask(&elsewhere, 1), 2);
    let near = Heights::of(&[("a", 1.0, 1.0), ("x", 4.0, 1.0)]);
    assert_eq!(ask(&near, 1), 3);
    let state = lock(&store.0.state);
    assert_eq!(state.lists.len(), 1);
    let entries = state.entries.values().flatten();
    assert_eq!(
        state.facts,
        entries.map(|entry| entry.facts()).sum::<usize>() + list.len()
    );
}

/// What is measured from an answer that noted only its search is not kept:
/// it does not know the list that was searched.
#[test]
fn a_search_within_a_measurement_leaves_that_one_unkept() {
    let _alone = alone();
    let store = KeptMeasurements::new();
    let heights = Heights::of(&[("a", 1.0, 1.0), ("x", 50.0, 1.0)]);
    let list = [id("a"), id("x")];
    for _ in 0..2 {
        // Reused the second time, each object is noted by itself.
        let ((), taken) = asked(&store, &heights, &"outer", || {
            kept_past(("test", "past"), Some(&heights), (&"q", &list), || {
                note_searched(&[(([0.0; 3], [10.0, 0.0, 0.0]), false)]);
                note_object(&list[0]);
            });
        });
        assert!(taken);
    }
    let ((), taken) = asked(&store, &heights, &"outer", || ());
    assert!(!taken);
    let near = Heights::of(&[("a", 1.0, 1.0), ("x", 5.0, 1.0)]);
    assert!(asked(&store, &near, &"outer", || ()).1);
}

#[test]
fn a_list_read_in_another_way_answers_that_list_alone() {
    let _alone = alone();
    let heights = Heights::of(&[("a", 1.0, 1.0), ("x", 50.0, 1.0)]);
    let store = KeptMeasurements::new();
    let ask = |named: &[&str]| searched(&store, &heights, named, Read::Whole).1;
    assert!(ask(&["a"]));
    assert!(!ask(&["a"]));
    assert!(ask(&["a", "x"]));
    assert!(!ask(&["a"]));
}

#[test]
fn what_nobody_recorded_is_measured_again() {
    let _alone = alone();
    let store = KeptMeasurements::new();
    let heights = Heights::of(&[("a", 0.0, 2.5)]);
    for _ in 0..2 {
        // A service stating nothing, asked within the measurement.
        let (_, taken) = asked(&store, &heights, &"a", || {
            kept(("other", "thing"), None, &"a", || 1)
        });
        assert!(taken);
    }
    assert!(store.is_empty());
    assert_eq!(store.statistics()[0].unkept, 2);
    // Asked by itself, such a service is asked every time.
    let _store = store.enter();
    let calls = AtomicUsize::new(0);
    for _ in 0..2 {
        kept(("other", "thing"), None, &"a", || {
            calls.fetch_add(1, Ordering::Relaxed)
        });
    }
    assert_eq!(calls.load(Ordering::Relaxed), 2);
}

#[test]
fn a_measurement_reads_what_one_reused_within_it_read() {
    let _alone = alone();
    let store = KeptMeasurements::new();
    let first = Heights::of(&[("a", 0.0, 2.0), ("b", 9.0, 1.0)]);
    let inner = |heights: &Heights| {
        kept(("test", "height"), Some(heights), &"a", || {
            let within = heights.within(&[id("a"), id("b")], 0.0, 5.0);
            (heights.height(&id("a")), within.len())
        })
    };
    let outer = |heights: &Heights| asked(&store, heights, &"outer", || inner(heights));
    asked(&store, &first, &"", || inner(&first));
    assert_eq!(store.len(), 2);
    // Its own record is the reused answer's.
    assert_eq!(outer(&first), ((Some(2.0), 1), true));
    assert_eq!(outer(&first), ((Some(2.0), 1), false));
    let taller = Heights::of(&[("a", 0.0, 3.0), ("b", 9.0, 1.0)]);
    assert_eq!(outer(&taller), ((Some(3.0), 1), true));
    let nearer = Heights::of(&[("a", 0.0, 2.0), ("b", 4.0, 1.0)]);
    assert_eq!(outer(&nearer), ((Some(2.0), 2), true));
}

/// A derivation reading one object's height from the services it is built
/// with.
struct Doubled;

impl DerivationKind for Doubled {
    const NAME: &'static str = "doubled";
    const VERSION: DerivationVersion = DerivationVersion::new(1, &[]);
    type Key = ObjectId;
    type Value = Option<f64>;

    fn build(key: &ObjectId, inputs: &Inputs<'_>) -> Result<Option<f64>, DerivationError> {
        let heights = inputs.services().get::<Arc<Heights>>().unwrap();
        Ok(heights.height(key).map(|height| height * 2.0))
    }

    fn precision(_: &ObjectId) -> Option<Precision> {
        None
    }
}

#[test]
fn the_doubled_heights_key_is_complete() {
    let _alone = alone();
    let mut services = ServiceRegistry::new();
    services
        .register(Arc::new(Heights::of(&[("a", 0.0, 2.0), ("b", 0.0, 3.0)])))
        .unwrap();
    KeyCompleteness::<Doubled, _>::new(id("a"), |value| value.map(f64::to_bits))
        .with_services(services)
        .same("the same object", id("a"))
        .changes_value("the object", id("b"))
        .check();
}

#[test]
fn a_derivations_reads_are_every_readers() {
    let _alone = alone();
    let store = KeptMeasurements::new();
    let services = |heights: &Arc<Heights>| {
        let mut services = ServiceRegistry::new();
        services.register(Arc::clone(heights)).unwrap();
        services
    };
    // Each check derives in a store of its own, the value built once and
    // read by two requests.
    let check = |heights: Heights| {
        let heights = Arc::new(heights);
        let (derivations, services) = (DerivationStore::new(), services(&heights));
        ["first", "second"].map(|request| {
            asked(&store, &heights, &request, || {
                *derivations.derive::<Doubled>(&services, &id("a")).unwrap()
            })
        })
    };
    let one = || Heights::of(&[("a", 0.0, 2.0)]);
    assert_eq!(check(one()), [(Some(4.0), true), (Some(4.0), true)]);
    assert_eq!(check(one()), [(Some(4.0), false), (Some(4.0), false)]);
    // Both read what the one build read.
    let other = Heights::of(&[("a", 0.0, 3.0)]);
    assert_eq!(check(other), [(Some(6.0), true), (Some(6.0), true)]);
}

#[test]
fn a_value_built_unrecorded_spoils_what_reads_it() {
    let _alone = alone();
    let store = KeptMeasurements::new();
    let heights = Arc::new(Heights::of(&[("a", 0.0, 2.0)]));
    let mut services = ServiceRegistry::new();
    services.register(Arc::clone(&heights)).unwrap();
    let derivations = DerivationStore::new();
    // Built outside any run keeping measurements.
    derivations.derive::<Doubled>(&services, &id("a")).unwrap();
    let ask = || {
        asked(&store, &heights, &"a", || {
            *derivations.derive::<Doubled>(&services, &id("a")).unwrap()
        })
    };
    assert_eq!(ask(), (Some(4.0), true));
    assert_eq!(ask(), (Some(4.0), true));
    assert!(store.is_empty());
}

#[test]
fn workers_record_where_the_measurement_does() {
    let _alone = alone();
    let store = KeptMeasurements::new();
    let names: Vec<ObjectId> = (0..40).map(|at| id(&format!("o{at}"))).collect();
    let heights = |last: f64| Heights {
        objects: names
            .iter()
            .enumerate()
            .map(|(at, name)| (name.clone(), (0.0, if at == 39 { last } else { 1.0 })))
            .collect(),
        ..Heights::default()
    };
    let ask = |heights: &Heights| {
        asked(&store, heights, &"sum", || {
            Parallelism::new(8.try_into().unwrap())
                .map_ordered(&names, |name| heights.height(name).unwrap())
                .iter()
                .sum::<f64>()
        })
    };
    assert_eq!(ask(&heights(1.0)), (40.0, true));
    assert_eq!(ask(&heights(1.0)), (40.0, false));
    assert_eq!(ask(&heights(2.0)), (41.0, true));
}

#[test]
fn a_panicking_measurement_keeps_nothing_and_leaves_no_record() {
    let _alone = alone();
    let store = KeptMeasurements::new();
    let heights = Heights::of(&[("a", 0.0, 2.0)]);
    let raised = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        asked(&store, &heights, &"a", || -> f64 { panic!("no") })
    }));
    assert!(raised.is_err());
    assert!(store.is_empty());
    let recording = current();
    assert!(recording.store.is_none() && recording.record.is_none());
}

#[test]
fn the_store_is_bounded_and_drops_what_was_read_least_recently() {
    let _alone = alone();
    // Each answer takes two facts: itself and the object it read.
    let store = KeptMeasurements::holding(8);
    let heights = Heights::of(&[("a", 0.0, 2.0)]);
    let ask = |request: u32| asked(&store, &heights, &request, || heights.height(&id("a"))).1;
    assert!((0..4).all(ask));
    assert_eq!(store.len(), 4);
    assert!(!ask(0));
    // Past the bound a quarter of it is made free.
    assert!(ask(4));
    assert_eq!(store.len(), 3);
    assert!(!ask(4) && !ask(0) && !ask(3));
    assert!(ask(1));
    assert_eq!(lock(&store.0.state).objects.len(), 1);
    // An answer past the bound by itself is not kept.
    let store = KeptMeasurements::holding(1);
    let ask = || asked(&store, &heights, &"a", || heights.height(&id("a"))).1;
    assert!(ask() && ask());
    assert!(store.is_empty());

    // One request keeps its last answers only.
    let store = KeptMeasurements::new();
    let ask = |height: f64| {
        let heights = Heights::of(&[("a", 0.0, height)]);
        asked(&store, &heights, &"a", || heights.height(&id("a"))).1
    };
    for height in 0..5 {
        assert!(ask(f64::from(height)));
    }
    assert_eq!(store.len(), ANSWERS);
    assert!(!ask(4.0) && !ask(1.0));
    assert!(ask(0.0));
}

#[test]
fn content_is_told_apart_part_by_part() {
    let _alone = alone();
    let digest = |add: &dyn Fn(&mut ContentHasher)| {
        let mut hasher = ContentHasher::default();
        add(&mut hasher);
        hasher.finish()
    };
    let digests = [
        digest(&|_| {}),
        digest(&|h| h.shown("ab")),
        digest(&|h| {
            h.shown("a");
            h.shown("b");
        }),
        digest(&|h| h.shown(&"a\"\"b")),
        digest(&|h| h.floats([0.0])),
        digest(&|h| h.floats([-0.0])),
        digest(&|h| h.floats([0.1 + 0.2])),
        digest(&|h| h.floats([0.3])),
        digest(&|h| h.floats([])),
        digest(&|h| h.shown(&0.0)),
        digest(&|h| h.shown(&-0.0)),
        digest(&|h| h.shown(&(0.1 + 0.2))),
        digest(&|h| h.shown(&0.3)),
        digest(&|h| h.number(3)),
    ];
    // `floats([])` and `number(0)` alone feed alike and are never both a
    // part in one place; every pair here differs.
    for (at, one) in digests.iter().enumerate() {
        for other in &digests[at + 1..] {
            assert_ne!(one, other);
        }
    }
}
