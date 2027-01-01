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
    identities: Option<Arc<Identities>>,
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
    fn identities(&self) -> Option<&Arc<Identities>> {
        self.identities.as_ref()
    }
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
fn asked<T: Kept>(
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
        carried,
        reordered,
        order_free,
    } = statistics[0];
    assert_eq!((carried, reordered, order_free), (0, 0, false));
    assert_eq!((service, question), ("test", "height"));
    assert_eq!((reused, measured, unkept), (4, 3, 0));
    assert!(store.statistics().is_empty());
}

#[test]
fn an_answer_is_its_requests_and_its_services() {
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
    {
        // It took no step a budget admits.
        let _budget = Arc::new(crate::MemoryBudget::new(1 << 20)).enter();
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
        let recording = wording::Recording::start();
        let (again, taken) = ask();
        assert!(!taken);
        assert_eq!(again, text);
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

crate::renamed::named! { struct Search(list) }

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
            kept(("other", "thing"), None, &"a", || 1_u32)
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

/// `objects` as the revision's own names state them: each by its id, what
/// it is called there and where it stands.
fn revision(objects: &[(&str, &str, f64, f64)]) -> Heights {
    let placed: Vec<_> = objects
        .iter()
        .map(|(object, _, at, height)| (*object, *at, *height))
        .collect();
    let names = objects
        .iter()
        .map(|(object, name, ..)| (id(object), (!name.is_empty()).then(|| (*name).to_owned())));
    Heights {
        identities: Some(Arc::new(Identities::new(names))),
        ..Heights::of(&placed)
    }
}

/// The higher of two objects by its text, the first where they are level.
fn higher(
    store: &KeptMeasurements,
    heights: &Heights,
    (one, other): (&str, &str),
    free: bool,
) -> (String, bool) {
    let _store = store.enter();
    let (one, other) = (id(one), id(other));
    let mut taken = false;
    let question: Question = if free {
        order_free(("test", "free"), "a test")
    } else {
        ("test", "higher").into()
    };
    let answer = kept(question, Some(heights), &(&one, &other), || {
        taken = true;
        let higher = if heights.height(&one) >= heights.height(&other) {
            &one
        } else {
            &other
        };
        axioval_ir::locator!("highest:{higher}", higher)
    });
    (answer, taken)
}

#[test]
fn an_answer_is_carried_to_a_revision_numbering_its_objects_anew() {
    let _alone = alone();
    let store = KeptMeasurements::new();
    let given = revision(&[
        ("1", "a", 0.0, 1.0),
        ("2", "b", 0.0, 2.0),
        ("5", "", 0.0, 3.0),
    ]);
    let ask = |heights: &Heights, pair, free| higher(&store, heights, pair, free);
    assert_eq!(
        ask(&given, ("1", "2"), false),
        ("highest:cad:m/2".into(), true)
    );
    // In their order, another between them.
    let anew = revision(&[
        ("3", "a", 0.0, 1.0),
        ("4", "c", 0.0, 9.0),
        ("7", "b", 0.0, 2.0),
    ]);
    assert_eq!(
        ask(&anew, ("3", "7"), false),
        ("highest:cad:m/7".into(), false)
    );
    assert_eq!(store.statistics()[0].carried, 1);
    // Now it is this revision's answer.
    assert_eq!(
        ask(&anew, ("3", "7"), false),
        ("highest:cad:m/7".into(), false)
    );
    assert_eq!(store.statistics()[0].carried, 1);
    // The name alone keeps nothing: the content has to.
    let grown = revision(&[("3", "a", 0.0, 5.0), ("7", "b", 0.0, 2.0)]);
    assert_eq!(
        ask(&grown, ("3", "7"), false),
        ("highest:cad:m/3".into(), true)
    );
    // Names that trade their objects are other content.
    let traded = revision(&[("1", "b", 0.0, 1.0), ("2", "a", 0.0, 2.0)]);
    assert_eq!(
        ask(&traded, ("1", "2"), false),
        ("highest:cad:m/2".into(), true)
    );
    // Doubled or missing, a name is nobody's.
    let doubled = revision(&[
        ("3", "a", 0.0, 1.0),
        ("7", "b", 0.0, 2.0),
        ("8", "b", 0.0, 2.0),
    ]);
    assert!(ask(&doubled, ("3", "7"), false).1);
    let missing = revision(&[("3", "", 0.0, 1.0), ("7", "b", 0.0, 2.0)]);
    assert!(ask(&missing, ("3", "7"), false).1);
    // Nameless in both, an object is its number.
    assert!(ask(&given, ("1", "5"), false).1);
    let nameless = revision(&[("4", "a", 0.0, 1.0), ("5", "", 0.0, 3.0)]);
    assert_eq!(
        ask(&nameless, ("4", "5"), false),
        ("highest:cad:m/5".into(), false)
    );
}

#[test]
fn an_answer_is_carried_past_a_changed_order_only_where_that_is_free() {
    let _alone = alone();
    let store = KeptMeasurements::new();
    let given = revision(&[("1", "a", 0.0, 1.0), ("2", "b", 0.0, 2.0)]);
    let turned = revision(&[("8", "a", 0.0, 1.0), ("7", "b", 0.0, 2.0)]);
    for free in [false, true] {
        assert!(higher(&store, &given, ("1", "2"), free).1);
        let (answer, taken) = higher(&store, &turned, ("8", "7"), free);
        assert_eq!((answer.as_str(), taken), ("highest:cad:m/7", !free));
        // Asked the other way round it is another question.
        assert!(higher(&store, &turned, ("7", "8"), free).1);
    }
    let of = |name: &str| {
        let statistics = store.statistics();
        *statistics.iter().find(|one| one.question == name).unwrap()
    };
    let (free, bound) = (of("free"), of("higher"));
    assert_eq!(
        (free.carried, free.reordered, free.order_free),
        (1, 1, true)
    );
    assert_eq!((bound.carried, bound.order_free), (0, false));
}

/// A text naming an object without a note of where cannot be written again,
/// so its answer is measured; one naming none is carried as it is.
#[test]
fn a_text_nobody_noted_is_carried_only_where_it_names_nothing() {
    let _alone = alone();
    let store = KeptMeasurements::new();
    let ask = |heights: &Heights, object: &str, naming: bool| {
        let object = id(object);
        asked(&store, heights, &(&object, naming), || {
            note_object(&object);
            if naming {
                format!("at {}", object.local_id)
            } else {
                "at rest".to_owned()
            }
        })
    };
    let given = revision(&[("#1", "a", 0.0, 1.0)]);
    let anew = revision(&[("#4", "a", 0.0, 1.0)]);
    for naming in [true, false] {
        assert!(ask(&given, "#1", naming).1);
    }
    assert_eq!(ask(&anew, "#4", true), ("at #4".to_owned(), true));
    assert_eq!(ask(&anew, "#4", false), ("at rest".to_owned(), false));
}

/// A list is searched again where one of it that comes near is numbered
/// anew, not where one lying apart is gone or bears another number.
#[test]
fn a_list_is_carried_by_what_was_near() {
    let _alone = alone();
    for reading in [Read::Each, Read::Near] {
        let store = KeptMeasurements::new();
        let shown = |name: &str| vec![id(name).to_string()];
        let given = revision(&[
            ("1", "a", 1.0, 1.0),
            ("2", "x", 50.0, 1.0),
            ("3", "y", 60.0, 1.0),
        ]);
        assert!(searched(&store, &given, &["1", "2", "3"], reading).1);
        // The far ones trade places in the order, one is gone, one is new.
        let anew = revision(&[
            ("4", "a", 1.0, 1.0),
            ("1", "x", 50.0, 1.0),
            ("6", "z", 70.0, 1.0),
        ]);
        let found = searched(&store, &anew, &["1", "4", "6"], reading);
        assert_eq!(found, (shown("4"), false));
        let near = revision(&[("4", "a", 1.0, 1.0), ("1", "x", 5.0, 1.0)]);
        assert!(searched(&store, &near, &["1", "4"], reading).1);
    }
}

/// Of what is worded while measuring only what the answer says is kept: a
/// store full of what a search said to itself would drop its answers.
#[test]
fn only_the_notes_of_the_answer_are_kept() {
    let _alone = alone();
    let store = KeptMeasurements::new();
    let given = revision(&[("1", "a", 0.0, 1.0)]);
    let object = id("1");
    let ask = |heights: &Heights, object: &ObjectId| {
        asked(&store, heights, &(object,), || {
            note_object(object);
            for step in 0..100 {
                let _ = axioval_ir::message!("{object} at step {step}", object, step);
            }
            let part = axioval_ir::locator!("part:{object}", object);
            axioval_ir::locator!("whole:{part}", part)
        })
    };
    assert!(ask(&given, &object).1);
    // The answer, what it read, and three notes: both texts and the object.
    assert!(lock(&store.0.state).facts <= 6);
    let anew = revision(&[("7", "a", 0.0, 1.0)]);
    assert_eq!(
        ask(&anew, &id("7")),
        ("whole:part:cad:m/7".to_owned(), false)
    );
}

/// An object that had to lie apart though the request's list does not name it
/// is watched whatever list is asked about next.
#[test]
fn an_object_apart_beside_the_list_is_watched_for_every_list() {
    let _alone = alone();
    let store = KeptMeasurements::new();
    let region = ([0.0; 3], [10.0, 0.0, 0.0]);
    let ask = |heights: &Heights, list: &[&str]| {
        let _store = store.enter();
        let list: Vec<ObjectId> = list.iter().map(|name| id(name)).collect();
        let mut taken = false;
        kept_past(("test", "beside"), Some(heights), (&"q", &list), || {
            taken = true;
            note_listed(region, false);
            heights.within(&list, 0.0, 10.0);
            heights.within(&[id("door")], 0.0, 10.0);
        });
        taken
    };
    let given = Heights::of(&[("a", 1.0, 1.0), ("door", 50.0, 1.0), ("x", 60.0, 1.0)]);
    assert!(ask(&given, &["a", "x"]));
    assert!(!ask(&given, &["a"]));
    let near = Heights::of(&[("a", 1.0, 1.0), ("door", 5.0, 1.0), ("x", 60.0, 1.0)]);
    assert!(ask(&near, &["a"]));
}

/// A search through one region of a list whose objects all lie apart costs
/// the store no more than one of the region: every room of a building names
/// every object in it.
#[test]
fn a_list_lying_apart_costs_an_answer_its_region() {
    let _alone = alone();
    let names: Vec<String> = (0..200).map(|at| format!("x{at}")).collect();
    let mut placed = vec![("a", 1.0, 1.0)];
    placed.extend(names.iter().map(|name| (name.as_str(), 50.0, 1.0)));
    let heights = Heights::of(&placed);
    let everyone: Vec<&str> = placed.iter().map(|(name, ..)| *name).collect();
    let store = KeptMeasurements::new();
    assert!(searched(&store, &heights, &everyone, Read::Each).1);
    assert!(!searched(&store, &heights, &everyone, Read::Each).1);
    let state = lock(&store.0.state);
    let entry = state.entries.values().flatten().next().unwrap();
    assert!(entry.facts() < 6, "{}", entry.facts());
}

/// A file of kept measurements of its own, gone with the test.
struct Shelf(std::path::PathBuf);

impl Shelf {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("axioval-kept-{}-{name}", std::process::id()));
        let _ = std::fs::remove_file(&path);
        Self(path)
    }
    fn open(&self) -> KeptMeasurements {
        KeptMeasurements::in_file(&self.0, 1 << 30).unwrap()
    }
    fn bytes(&self) -> Vec<u8> {
        std::fs::read(&self.0).unwrap()
    }
    fn set(&self, bytes: &[u8]) {
        std::fs::write(&self.0, bytes).unwrap();
    }
}

impl Drop for Shelf {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// Asks `store` for the height of every object, and tells which were measured.
fn all_heights(store: &KeptMeasurements, heights: &Heights, of: &[&str]) -> Vec<bool> {
    of.iter()
        .map(|object| {
            let (answer, taken) = asked(store, heights, object, || heights.height(&id(object)));
            assert_eq!(answer, heights.height(&id(object)), "{object}");
            taken
        })
        .collect()
}

/// The next process reuses what was measured and nothing whose object changed
/// (#689).
#[test]
fn a_file_answers_in_the_next_process_what_still_holds() {
    let _alone = alone();
    let shelf = Shelf::new("next");
    let first = Heights::of(&[("a", 0.0, 2.5), ("b", 1.0, 3.0), ("c", 5.0, 1.0)]);
    let store = shelf.open();
    assert_eq!(all_heights(&store, &first, &["a", "b"]), [true, true]);
    store.save().unwrap();
    drop(store);
    let changed = Heights::of(&[("a", 0.0, 2.5), ("b", 1.0, 4.0), ("c", 5.0, 1.0)]);
    let store = shelf.open();
    assert_eq!(store.len(), 2);
    assert_eq!(
        all_heights(&store, &changed, &["a", "b", "c"]),
        [false, true, true]
    );
    drop(store);
    // Both answers for `b` are there, for the model as it was and as it is.
    let store = shelf.open();
    let of = ["a", "b", "c"];
    assert_eq!(all_heights(&store, &changed, &of), [false; 3]);
    assert_eq!(all_heights(&store, &first, &["b"]), [false]);
}

/// Wherever a file is cut or a byte of it changed, what is read of it is what
/// was written or nothing, and it goes on being written.
#[test]
fn a_damaged_file_is_measured_again_and_never_wrong() {
    let _alone = alone();
    let shelf = Shelf::new("damaged");
    let heights = Heights::of(&[("a", 0.0, 2.5), ("b", 1.0, 3.0), ("c", 5.0, 1.0)]);
    let of = ["a", "b", "c"];
    all_heights(&shelf.open(), &heights, &of);
    let sound = shelf.bytes();
    let begun = sound.len() - 1;
    let mut reused = 0;
    for at in (24..sound.len()).step_by(7) {
        for cut in [true, false] {
            let mut damaged = sound.clone();
            if cut {
                damaged.truncate(at);
            } else {
                damaged[at] ^= 0x41;
            }
            shelf.set(&damaged);
            let taken = all_heights(&shelf.open(), &heights, &of);
            reused += taken.iter().filter(|taken| !**taken).count();
            // What was measured again was written after what was sound.
            let store = shelf.open();
            assert_eq!(all_heights(&store, &heights, &of), [false; 3], "{at} {cut}");
        }
    }
    assert!(reused > 0, "damage near the end of {begun} bytes loses all");
}

/// A file that is no store is left as it is; one of another version of the
/// engine is begun anew.
#[test]
fn a_foreign_file_is_refused_and_an_older_one_begun_anew() {
    let _alone = alone();
    let shelf = Shelf::new("foreign");
    let model = b"ISO-10303-21;\nHEADER;\nENDSEC;\nDATA;\nENDSEC;\nEND-ISO-10303-21;\n";
    shelf.set(model);
    let refused = KeptMeasurements::in_file(&shelf.0, 1 << 30).unwrap_err();
    assert_eq!(refused.kind(), std::io::ErrorKind::InvalidData);
    assert_eq!(shelf.bytes(), model);

    let heights = Heights::of(&[("a", 0.0, 2.5)]);
    shelf.set(b"");
    all_heights(&shelf.open(), &heights, &["a"]);
    let mut older = shelf.bytes();
    // The version stands after the magic and its length.
    older[17] = b'9';
    shelf.set(&older);
    let store = shelf.open();
    assert!(store.is_empty());
    assert_eq!(all_heights(&store, &heights, &["a"]), [true]);
}

/// Two processes write one file, each in numbers of its own, and a file is
/// taken over into another.
#[test]
fn several_writers_and_several_files_come_to_one() {
    let _alone = alone();
    let (shelf, other) = (Shelf::new("one"), Shelf::new("other"));
    let heights = Heights::of(&[("a", 0.0, 2.5), ("b", 1.0, 3.0), ("c", 5.0, 1.0)]);
    let (first, second) = (shelf.open(), shelf.open());
    all_heights(&first, &heights, &["a", "b"]);
    all_heights(&second, &heights, &["c", "b"]);
    first.save().unwrap();
    second.save().unwrap();
    drop((first, second));
    let of = ["a", "b", "c"];
    assert_eq!(all_heights(&shelf.open(), &heights, &of), [false; 3]);

    let store = other.open();
    assert_eq!(all_heights(&store, &heights, &["a"]), [true]);
    assert_eq!(store.absorb(&shelf.0).unwrap(), 2, "`b` and `c`");
    assert_eq!(store.absorb(&shelf.0).unwrap(), 0, "all there already");
    drop(store);
    assert_eq!(all_heights(&other.open(), &heights, &of), [false; 3]);
}

/// Past its limit a file keeps what was read or written last.
#[test]
fn a_file_past_its_limit_forgets_what_was_read_longest_ago() {
    let _alone = alone();
    let shelf = Shelf::new("limit");
    let names: Vec<String> = (0..60).map(|number| format!("object {number}")).collect();
    let all: Vec<(&str, f64, f64)> = names.iter().map(|name| (&**name, 0.0, 2.0)).collect();
    let heights = Heights::of(&all);
    let of: Vec<&str> = names.iter().map(String::as_str).collect();
    all_heights(&shelf.open(), &heights, &of);
    let whole = shelf.bytes().len() as u64;
    // The first ten are read again, then the file is held to half its size.
    let store = KeptMeasurements::in_file(&shelf.0, whole / 2).unwrap();
    all_heights(&store, &heights, &of[..10]);
    store.save().unwrap();
    drop(store);
    assert!((shelf.bytes().len() as u64) < whole / 2);
    let store = shelf.open();
    let taken = all_heights(&store, &heights, &of);
    assert_eq!(taken[..10], [false; 10], "read last");
    assert!(taken[10..20].iter().all(|taken| *taken), "read longest ago");
    assert!(!taken[59], "written last");
}

/// An answer holds under every budget that admits its largest step, and a
/// refusal under the budget that refused.
#[test]
fn an_answer_holds_under_any_budget_that_admits_its_steps() {
    let _alone = alone();
    let store = KeptMeasurements::new();
    let heights = Heights::of(&[("a", 0.0, 2.5)]);
    let ask = |request: &str, bytes: u64, budget: Option<u64>| {
        let budget = budget.map(|limit| Arc::new(crate::MemoryBudget::new(limit)));
        let _budget = crate::memory::enter(budget);
        let measure = || match crate::memory::admit(bytes) {
            Ok(_) => format!("{:?}", heights.height(&id("a"))),
            Err(over) => over.to_string(),
        };
        asked(&store, &heights, &request, measure)
    };
    assert!(ask("tall", 500, Some(1000)).1);
    for (budget, taken) in [(Some(500), false), (Some(9000), false), (None, false)] {
        assert_eq!(ask("tall", 500, budget).1, taken, "{budget:?}");
    }
    let (refused, taken) = ask("tall", 500, Some(499));
    assert!(taken && refused.contains("499"), "{refused}");
    assert_eq!(ask("tall", 500, Some(499)), (refused, false));
    assert!(ask("tall", 500, Some(498)).1);
    assert!(!ask("tall", 500, Some(1000)).1);
}

/// Every form an answer takes comes back to the bit, and a list two parts
/// share is one again.
#[test]
fn what_is_written_is_read_the_same() {
    #[derive(Clone, Debug, PartialEq)]
    enum Shape {
        None,
        Round { radius: f64 },
        Listed(Arc<[ObjectId]>, Arc<[ObjectId]>),
    }
    crate::renamed::named! { enum Shape { None, Round { radius }, Listed(one, other) } }
    fn back<T: Kept>(value: &T) -> T {
        let written = written(value).unwrap();
        Answer::written_as(written).get::<T>().unwrap().clone()
    }
    for number in [0.0, -0.0, 0.1 + 0.2, f64::MIN_POSITIVE, f64::INFINITY] {
        let Shape::Round { radius } = back(&Shape::Round { radius: number }) else {
            panic!("another shape");
        };
        assert_eq!(radius.to_bits(), number.to_bits());
    }
    assert_eq!(back(&Shape::None), Shape::None);
    let list: Arc<[ObjectId]> = vec![id("a"), id("b"), id("a")].into();
    let Shape::Listed(one, other) = back(&Shape::Listed(list.clone(), list.clone())) else {
        panic!("another shape");
    };
    assert_eq!(one, list);
    assert!(Arc::ptr_eq(&one, &other));
    let value: Result<Vec<Option<(String, u64)>>, String> =
        Ok(vec![None, Some(("größer".into(), u64::MAX))]);
    assert_eq!(back(&value), value);
    // Of another type it is none.
    let bytes = written(&"text".to_owned()).unwrap();
    assert!(Answer::written_as(bytes).get::<Shape>().is_none());
}

/// Names are known again whoever wrote them: an answer of a source naming
/// its objects is reused as it is and written once, by however many processes
/// it is asked for (#689).
#[test]
fn an_answer_of_named_objects_is_written_once() {
    let _alone = alone();
    let shelf = Shelf::new("names");
    let names = |numbers: [&str; 2]| {
        let named = ["wall/7", "door/3"].map(str::to_owned).map(Some);
        Some(Arc::new(Identities::new(
            numbers.map(id).into_iter().zip(named),
        )))
    };
    let revision = || {
        let mut heights = Heights::of(&[("#1", 0.0, 2.5), ("#2", 1.0, 3.0)]);
        heights.identities = names(["#1", "#2"]);
        heights
    };
    let ask = |object: &str| {
        let (store, heights) = (shelf.open(), revision());
        let (_, taken) = asked(&store, &heights, &id(object), || {
            heights.height(&id(object))
        });
        let carried: u64 = store.statistics().iter().map(|one| one.carried).sum();
        assert_eq!(carried, 0, "{object}");
        taken
    };
    assert!(ask("#1"));
    let first = shelf.bytes().len();
    assert!(!ask("#1"));
    assert_eq!(shelf.bytes().len(), first);
    // Another process writes its answer, and the names by their digest.
    assert!(ask("#2"));
    assert!(!ask("#1") && !ask("#2"));
    // Numbered anew, both are known by name.
    let mut renumbered = Heights::of(&[("#7", 0.0, 2.5), ("#8", 1.0, 3.0)]);
    renumbered.identities = names(["#7", "#8"]);
    let store = shelf.open();
    for object in ["#7", "#8"] {
        let (height, taken) = asked(&store, &renumbered, &id(object), || {
            renumbered.height(&id(object))
        });
        assert_eq!((height, taken), (renumbered.height(&id(object)), false));
    }
}

/// A host reads what a check asked, with its numbers or why there is none,
/// and nothing of earlier checks (#690).
#[test]
fn a_host_reads_what_was_asked_since_a_mark() {
    use crate::{PlanLength, PlanSpanError};
    let _alone = alone();
    let store = KeptMeasurements::new();
    let heights = Heights::of(&[("a", 0.0, 2.5), ("b", 1.0, 3.0)]);
    let ask = |object: &str, reach: f64| {
        asked(&store, &heights, &(reach, id(object), id(object)), || {
            let height = heights
                .height(&id(object))
                .ok_or_else(|| PlanSpanError::UnknownObject(id(object)))?;
            let evidence = axioval_ir::Evidence {
                source: id(object).source,
                locator: "test".into(),
                exact: false,
                witness: None,
                place: None,
            };
            PlanLength::try_new(height - 0.1, height, evidence)
        })
    };
    ask("a", 1.0).0.unwrap();
    let mark = store.mark();
    assert!(store.answers_since(mark).is_empty());
    assert!(ask("b", 1.0).1 && !ask("a", 1.0).1 && ask("c", 1.0).1);
    let answers = store.answers_since(mark);
    assert_eq!(answers.len(), 3);
    let [a, b, c] = &answers[..] else {
        panic!("sorted by what was asked");
    };
    assert_eq!((a.service(), a.question()), ("test", "height"));
    assert_eq!(a.request(), "(1.0, {0}, {0})");
    assert_eq!(a.asked().collect::<Vec<_>>(), [&id("a")]);
    assert_eq!(a.read().collect::<Vec<_>>(), [&id("a")]);
    assert!(!a.read_everything() && a.evidence().len() == 1);
    let [length] = b.quantities() else {
        panic!("one number");
    };
    assert_eq!((length.name, length.unit), ("length", KeptUnit::Metre));
    assert_eq!((length.lower, length.upper), (2.9, 3.0));
    let typed = b.answer::<Result<PlanLength, PlanSpanError>>().unwrap();
    assert_eq!(
        typed.as_ref().unwrap().upper_metres().to_bits(),
        3_f64.to_bits()
    );
    assert!(b.answer::<PlanLength>().is_none());
    assert!(c.quantities().is_empty());
    assert!(c.refusal().unwrap().contains("no geometry"));

    // Another check reads them as supplied results.
    let export = |answers: &[KeptAnswer]| {
        KeptExport {
            measurement: "axioval:test.height",
            arguments: &BTreeMap::new(),
            computed_by: &crate::ComputedBy {
                name: "test".into(),
                version: "1".into(),
                sha256: None,
            },
            date: "2026-12-30",
            models: &[format!("sha256:{}", "0".repeat(64))],
            quantity: "length",
        }
        .write(answers, |object| object.local_id.clone())
    };
    let file = export(&answers).unwrap();
    let read = crate::MeasurementResults::read(file.as_bytes(), "heights.json").unwrap();
    assert_eq!(
        (read.entries(), read.measurement()),
        (3, "axioval:test.height")
    );
    assert!(
        file.contains("\"unit\": \"m\"") && file.contains("notMeasured"),
        "{file}"
    );
    // One object with two answers has none to export.
    let _ = asked(&store, &heights, &(2.0, id("a")), || {
        let mut one = a
            .answer::<Result<PlanLength, PlanSpanError>>()
            .unwrap()
            .clone();
        if let Ok(length) = &mut one {
            *length = PlanLength::try_new(1.0, 2.0, length.evidence().clone()).unwrap();
        }
        one
    });
    assert!(
        export(&store.answers_since(mark))
            .unwrap_err()
            .contains("several")
    );
}

/// A large answer is packed, and read back the same or not at all.
#[test]
fn a_large_answer_is_packed() {
    let _alone = alone();
    let shelf = Shelf::new("large");
    let heights = Heights::of(&[("a", 0.0, 2.5)]);
    let large: Vec<(String, f64)> = (0..5000)
        .map(|number| (format!("place {number}"), f64::from(number) / 7.0))
        .collect();
    let ask = || {
        asked(&shelf.open(), &heights, &"a", || {
            heights.height(&id("a"));
            large.clone()
        })
    };
    assert_eq!(ask(), (large.clone(), true));
    let sound = shelf.bytes();
    assert!(sound.len() < 80_000, "{} bytes", sound.len());
    assert_eq!(ask(), (large.clone(), false));
    let mut damaged = sound.clone();
    damaged[sound.len() / 2] ^= 1;
    shelf.set(&damaged);
    assert_eq!(ask(), (large.clone(), true));
}

/// A computation met again names no object of the revision it was made for:
/// what is measured with it rests on the objects of its own.
#[test]
fn a_computation_brings_no_object_of_the_revision_it_was_made_for() {
    #[derive(Clone)]
    struct Twice(f64);
    impl Nameless for Twice {}
    let _alone = alone();
    let store = KeptMeasurements::new();
    let ask = |local: &str, name: &str| {
        let identities = Identities::new([(id(local), Some("a".to_owned()))]);
        let mut heights = Heights::of(&[(local, 0.0, 2.5)]);
        heights.identities = Some(Arc::new(identities));
        let mark = store.mark();
        let (_, taken) = asked(&store, &heights, &name, || {
            let input = || ContentDigest::of(&heights.height(&id(local)).unwrap());
            kept_computation(("test", "twice"), "1", input, || {
                heights.height(&id(local)).map(|height| Twice(2.0 * height))
            })
            .map(|twice| twice.0)
        });
        assert!(taken);
        let answers = store.answers_since(mark);
        assert_eq!(answers.len(), 1);
        answers[0].read().cloned().collect::<Vec<_>>()
    };
    assert_eq!(ask("#1", "one"), [id("#1")]);
    // The computation is reused, of an object numbered anew.
    assert_eq!(ask("#7", "another"), [id("#7")]);
    let counts = store.statistics();
    let twice = counts.iter().find(|one| one.question == "twice").unwrap();
    assert_eq!((twice.reused, twice.measured), (1, 1));
}
