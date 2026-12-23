//! Measurements kept across runs ([ADR 0008], #409): a host checking a
//! revised model again measures only what the revision changed.
//!
//! A host keeps one [`KeptMeasurements`] and hands it to every runtime
//! ([`crate::Runtime::with_kept_measurements`]). A service handle asked a
//! request looks there first (`kept`) and reuses an answer only where
//! everything it was measured from is unchanged:
//!
//! - its request, the service's own state ([`MeasuredContent::state`]) and
//!   the memory budget's size, which are the entry's key;
//! - what it read of the host's geometry, recorded while it was measured
//!   and checked against the geometry at hand. A geometry set notes each
//!   question it is asked: one object ([`note_object`]), every object
//!   ([`note_every`]), every object that may stand in a box
//!   ([`note_within`]), or that an object lies apart from one
//!   ([`note_apart`]).
//!
//! What a measurement reads through the check's [`crate::DerivationStore`]
//! was read when the value was built, so the store keeps a value's reads
//! beside it and gives them to every reader. A read nobody recorded spoils
//! the record, and the answer is then not kept: in doubt, measure.
//!
//! A message worded while measuring is known to a host asking for wordings
//! ([`axioval_ir::wording`]) by how it was composed, noted as it was worded.
//! An answer keeps those notes and repeats them when it is reused; one kept
//! without any is measured again for such a host.
//!
//! Selections, property reads, relationships, judgement and wording run in
//! every check; a reused answer is the value the service would return, so
//! no report depends on what was kept.
//!
//! [ADR 0008]: https://github.com/axioval/engine/blob/main/docs/src/adr-0008.md

use std::any::Any;
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::{self, Debug, Write as _};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use axioval_ir::ObjectId;
use axioval_ir::wording::{self, Collected, Collecting, Noted};
use sha2::{Digest as _, Sha256};

use crate::{memory, timing};

/// A SHA-256 over some content: what two revisions of an object, or two
/// requests, are compared by.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ContentDigest([u8; 32]);

impl ContentDigest {
    /// The digest of what `value` shows of itself ([`ContentHasher::shown`]).
    #[must_use]
    pub fn of(value: &(impl Debug + ?Sized)) -> Self {
        let mut hasher = ContentHasher::default();
        hasher.shown(value);
        hasher.finish()
    }
}

impl Debug for ContentDigest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.iter().try_for_each(|byte| write!(f, "{byte:02x}"))
    }
}

/// Digests content part by part. Every part is delimited, so two different
/// sequences of parts never feed the same bytes.
#[derive(Clone, Debug, Default)]
pub struct ContentHasher(Sha256);

impl ContentHasher {
    /// Adds what `value`'s [`Debug`] form shows. Use it only for a type
    /// whose form is derived all the way down: a derived form names every
    /// field, quotes every string and writes a float with the digits that
    /// read back to the same bits (a negative zero as one), so two values
    /// showing alike are alike. A form that hides a field, or that writes a
    /// hash map in its own order, must be taken apart instead.
    pub fn shown(&mut self, value: &(impl Debug + ?Sized)) {
        struct Into<'a>(&'a mut Sha256, u64);
        impl fmt::Write for Into<'_> {
            fn write_str(&mut self, text: &str) -> fmt::Result {
                self.0.update(text.as_bytes());
                self.1 += text.len() as u64;
                Ok(())
            }
        }
        let mut into = Into(&mut self.0, 0);
        // Writing into a hasher cannot fail; a form that fails by itself is
        // cut where it did, which its length below still delimits.
        let _ = write!(into, "{value:?}");
        let length = into.1;
        self.0.update(length.to_le_bytes());
    }

    /// Adds a count, an index or a flag.
    pub fn number(&mut self, number: u64) {
        self.0.update(number.to_le_bytes());
    }

    /// Adds numbers by their bits, and how many they are.
    pub fn floats(&mut self, floats: impl IntoIterator<Item = f64>) {
        self.words(
            floats
                .into_iter()
                .map(|float| float.to_bits().to_le_bytes()),
        );
    }

    /// Adds indices, and how many they are.
    pub fn indices(&mut self, indices: impl IntoIterator<Item = u32>) {
        self.words(indices.into_iter().map(u32::to_le_bytes));
    }

    /// Adds words of `N` bytes, many at a time: a large mesh has millions.
    fn words<const N: usize>(&mut self, words: impl Iterator<Item = [u8; N]>) {
        const AT_ONCE: usize = 1 << 13;
        let mut count = 0_u64;
        let mut held = Vec::with_capacity(AT_ONCE);
        for word in words {
            held.extend_from_slice(&word);
            count += 1;
            if held.len() + N > AT_ONCE {
                self.0.update(&held);
                held.clear();
            }
        }
        self.0.update(&held);
        self.number(count);
    }

    /// Adds another content's digest.
    pub fn digest(&mut self, digest: ContentDigest) {
        self.0.update(digest.0);
    }

    /// The digest of everything added.
    #[must_use]
    pub fn finish(self) -> ContentDigest {
        ContentDigest(self.0.finalize().into())
    }
}

/// That an object's measured body, grown by its deviation, lies strictly
/// apart from a box, in space or in plan: all a search reads of an object
/// it finds out of its reach.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Apart {
    object: ObjectId,
    low: [u64; 3],
    high: [u64; 3],
    plan: bool,
}

impl Apart {
    /// That `object` lies apart from the box from `low` to `high`, in plan
    /// alone when `plan`.
    #[must_use]
    pub fn new(object: ObjectId, (low, high): ([f64; 3], [f64; 3]), plan: bool) -> Self {
        Self {
            object,
            low: low.map(f64::to_bits),
            high: high.map(f64::to_bits),
            plan,
        }
    }

    fn of(object: &ObjectId, (low, high, plan): Region) -> Self {
        Self {
            object: object.clone(),
            low,
            high,
            plan,
        }
    }

    /// The object.
    #[must_use]
    pub fn object(&self) -> &ObjectId {
        &self.object
    }

    /// The box, as `(low, high)`.
    #[must_use]
    pub fn region(&self) -> ([f64; 3], [f64; 3]) {
        (self.low.map(f64::from_bits), self.high.map(f64::from_bits))
    }

    /// Whether only the plan counts.
    #[must_use]
    pub fn in_plan(&self) -> bool {
        self.plan
    }
}

/// A box as its low and high corner, and whether only the plan counts.
pub type Boxed = (([f64; 3], [f64; 3]), bool);

/// A question a reused answer asked of the geometry when it was measured,
/// asked again so that what the geometry counts of its questions (an object
/// a host left out, #410) counts it too.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asked<'a> {
    /// About one object.
    Object(&'a ObjectId),
    /// About every object, or about one in a way that depends on what else
    /// the host registered ([`note_registered`]).
    Every,
}

/// What a service measures from, beside its requests, so that its answers
/// may be kept for a later revision ([`KeptMeasurements`]).
///
/// A service stating it asserts that every answer the handle keeps is a
/// function of the request, [`Self::state`], the memory budget's size, and
/// the geometry read through accessors that note every question
/// ([`note_object`], [`note_every`], [`note_apart`]). A service that cannot
/// assert it states nothing, and is asked again in every run.
pub trait MeasuredContent: Send + Sync {
    /// The digest of everything the service answers from beside the
    /// objects' own content: which service it is, what its host declared to
    /// it, the frames its coordinates are stated in and its code's version.
    fn state(&self) -> ContentDigest;

    /// The digest of everything the geometry holds about `object`, that it
    /// holds nothing included.
    fn object(&self, object: &ObjectId) -> ContentDigest;

    /// The digest of everything the geometry holds about every object.
    fn every(&self) -> ContentDigest;

    /// Whether `known` holds of every object that may take part in a search
    /// of the box from `low` to `high`, in plan alone when `plan`
    /// ([`note_within`]). False where the service states no such search.
    fn all_within(
        &self,
        region: ([f64; 3], [f64; 3]),
        plan: bool,
        known: &dyn Fn(&ObjectId) -> bool,
    ) -> bool {
        let _ = (region, plan, known);
        false
    }

    /// The digest of the aspect of everything the service knows that it
    /// names `aspect` ([`note_aspect`]); none for one it does not.
    fn aspect(&self, aspect: &'static str) -> Option<ContentDigest> {
        let _ = aspect;
        None
    }

    /// Whether what `apart` states holds: exactly the condition under which
    /// a search that noted it skips the object.
    fn apart(&self, apart: &Apart) -> bool;

    /// Whether `object` lies apart ([`Self::apart`]) from each of `regions`,
    /// a box and whether only the plan counts. A service holding its boxes
    /// at hand answers it with one look at them.
    fn apart_from_all(&self, object: &ObjectId, regions: &[Boxed]) -> bool {
        regions
            .iter()
            .all(|(region, plan)| self.apart(&Apart::new(object.clone(), *region, *plan)))
    }

    /// Counts a question of a reused answer, as measuring it would have.
    fn ask_again(&self, asked: Asked<'_>);
}

/// What was read of a geometry set while something was measured or built.
#[derive(Debug, Default)]
pub(crate) struct Reads {
    objects: HashSet<ObjectId, foldhash::fast::FixedState>,
    apart: HashSet<Apart, foldhash::fast::FixedState>,
    /// The regions the request's list was read through ([`note_listed`]).
    listed: HashSet<Region, foldhash::fast::FixedState>,
    /// The regions the request's list was searched in ([`note_searched`]).
    searched: HashSet<Region, foldhash::fast::FixedState>,
    /// The regions every object was looked for in ([`note_within`]).
    within: HashSet<Region, foldhash::fast::FixedState>,
    /// The aspects read of everything known ([`note_aspect`]).
    aspects: HashSet<&'static str, foldhash::fast::FixedState>,
    /// Every object was read.
    every: bool,
    /// An answer depended on what else the host registered
    /// ([`note_registered`]).
    registered: bool,
    /// Something was read that nobody recorded.
    unknown: bool,
    /// How the messages worded meanwhile are composed, `None` where no
    /// [`axioval_ir::wording::Recording`] was held.
    notes: Option<Noted>,
    /// The reads of values built apart from this, each once, by address.
    of_values: BTreeMap<usize, Arc<Reads>>,
}

impl Reads {
    /// These reads and those of every value read, `each` told every one.
    fn flat(&self) -> Flat {
        let mut flat = Flat {
            notes: Some(Noted::default()),
            ..Flat::default()
        };
        let mut seen = HashSet::new();
        let mut open: Vec<&Reads> = vec![self];
        while let Some(reads) = open.pop() {
            flat.objects.extend(reads.objects.iter().cloned());
            flat.apart.extend(reads.apart.iter().cloned());
            flat.listed.extend(reads.listed.iter().copied());
            if std::ptr::eq(reads, self) {
                flat.searched.extend(reads.searched.iter().copied());
            } else {
                // Whose list was searched is not known here.
                flat.unknown |= !reads.searched.is_empty();
            }
            flat.within.extend(reads.within.iter().copied());
            flat.aspects.extend(reads.aspects.iter().copied());
            flat.every |= reads.every;
            flat.registered |= reads.registered;
            flat.unknown |= reads.unknown;
            match (&mut flat.notes, &reads.notes) {
                (Some(all), Some(notes)) => all.extend(notes),
                (all, _) => *all = None,
            }
            for (address, of) in &reads.of_values {
                if seen.insert(*address) {
                    open.push(of);
                }
            }
        }
        // An object read as a whole is checked as a whole.
        let objects = &flat.objects;
        flat.apart.retain(|apart| !objects.contains(&apart.object));
        flat
    }
}

/// [`Reads`] with those of every value read among them.
#[derive(Default)]
struct Flat {
    objects: HashSet<ObjectId, foldhash::fast::FixedState>,
    apart: HashSet<Apart, foldhash::fast::FixedState>,
    listed: HashSet<Region, foldhash::fast::FixedState>,
    searched: HashSet<Region, foldhash::fast::FixedState>,
    within: HashSet<Region, foldhash::fast::FixedState>,
    aspects: HashSet<&'static str, foldhash::fast::FixedState>,
    every: bool,
    registered: bool,
    unknown: bool,
    notes: Option<Noted>,
}

/// The record of what is being measured or built on a thread, shared with
/// the workers it fans out to.
type Record = Arc<Mutex<Reads>>;

/// What a thread working for a run records and reuses: the run's kept
/// measurements and the record in progress.
#[derive(Clone, Default)]
pub(crate) struct Recording {
    store: Option<KeptMeasurements>,
    record: Option<Record>,
    /// Where the messages worded for the record are collected.
    notes: Option<Collecting>,
}

thread_local! {
    static CURRENT: RefCell<Recording> = const {
        RefCell::new(Recording { store: None, record: None, notes: None })
    };
}

/// The calling thread's recording, for a worker it starts ([`enter`]).
pub(crate) fn current() -> Recording {
    CURRENT.with(|current| current.borrow().clone())
}

/// The calling thread's recording while held ([`enter`]); the one it
/// replaced is put back when dropped.
#[must_use = "the recording is entered only while this is held"]
pub(crate) struct Entered {
    outer: Recording,
    /// Puts back what the outer record's messages are collected in.
    _collected: Collected,
}

impl Drop for Entered {
    fn drop(&mut self) {
        let outer = std::mem::take(&mut self.outer);
        CURRENT.with(|current| *current.borrow_mut() = outer);
    }
}

/// Makes `recording` the calling thread's until the guard is dropped.
pub(crate) fn enter(recording: Recording) -> Entered {
    let collected = Collecting::enter(recording.notes.clone());
    let outer = CURRENT.with(|current| std::mem::replace(&mut *current.borrow_mut(), recording));
    Entered {
        outer,
        _collected: collected,
    }
}

/// Notes `change` on the record in progress on this thread, if any.
fn note(change: impl FnOnce(&mut Reads)) {
    CURRENT.with(|current| {
        if let Some(record) = &current.borrow().record {
            change(&mut lock(record));
        }
    });
}

/// Notes that a fact about `object` was read, or that there was none.
/// Costs a look at the thread's record where nothing is recorded.
pub fn note_object(object: &ObjectId) {
    note(|reads| {
        if !reads.objects.contains(object) {
            reads.objects.insert(object.clone());
        }
    });
}

/// Notes that a question about every object was asked.
pub fn note_every() {
    note(|reads| reads.every = true);
}

/// Notes that all that was read of an object is that it lies `apart` from
/// a box. Only where that condition alone decided that the object takes no
/// part, and nothing else was read of it.
pub fn note_apart(apart: Apart) {
    note(|reads| {
        reads.apart.insert(apart);
    });
}

/// Notes that of the list of objects a request names to be searched, only
/// those not apart from the box from `low` to `high` are read, whatever the
/// others are and however many: each of the list is noted by itself, as
/// apart ([`note_apart`]) or as read. An answer noting it is reused for a
/// request that names other objects too, or fewer, where those lie apart.
/// Only where the list is read in no other way.
pub fn note_listed((low, high): ([f64; 3], [f64; 3]), plan: bool) {
    note(|reads| {
        reads
            .listed
            .insert((low.map(f64::to_bits), high.map(f64::to_bits), plan));
    });
}

/// As [`note_listed`] for a search of several boxes, without a note of each
/// object left out: every object of the request's list that is not noted as
/// read ([`note_object`]) lies apart from each of `regions`. An answer
/// noting it is kept for its own request alone; whatever else is measured
/// from it is not kept.
pub fn note_searched(regions: &[Boxed]) {
    note(|reads| {
        for ((low, high), plan) in regions {
            reads
                .searched
                .insert((low.map(f64::to_bits), high.map(f64::to_bits), *plan));
        }
    });
}

/// Notes that every object known was looked for in the box from `low` to
/// `high`, in plan alone when `plan`, and each that may take part there
/// noted as read ([`note_object`]). The answer holds while no other may: an
/// object that newly appears or moves there is noticed, and one that
/// changes elsewhere is not looked at. A search noting fewer objects than
/// [`MeasuredContent::all_within`] finds is never reused.
pub fn note_within((low, high): ([f64; 3], [f64; 3]), plan: bool) {
    note(|reads| {
        reads
            .within
            .insert((low.map(f64::to_bits), high.map(f64::to_bits), plan));
    });
}

/// Notes that an aspect of everything the service knows was read, which it
/// digests under the same name ([`MeasuredContent::aspect`]).
pub fn note_aspect(aspect: &'static str) {
    note(|reads| {
        reads.aspects.insert(aspect);
    });
}

/// Notes that an answer about one object depends on what else the host
/// registered, for a host that left objects out ([`Asked::Every`]). The
/// answer itself is the object's own and noted by [`note_object`].
pub fn note_registered() {
    note(|reads| reads.registered = true);
}

/// Notes that something was read that is not recorded: what is being
/// measured is not kept.
pub(crate) fn note_unknown() {
    note(|reads| reads.unknown = true);
}

/// Notes the reads of a value built apart from what reads it now, `None`
/// where they were not recorded.
pub(crate) fn note_value(reads: Option<&Arc<Reads>>) {
    note(|record| match reads {
        Some(reads) => {
            record
                .of_values
                .entry(Arc::as_ptr(reads).addr())
                .or_insert_with(|| Arc::clone(reads));
        }
        None => record.unknown = true,
    });
}

/// Whether the calling thread's run keeps measurements.
pub(crate) fn keeping() -> bool {
    CURRENT.with(|current| current.borrow().store.is_some())
}

/// Whether what the calling thread reads is being recorded.
fn is_recorded() -> bool {
    CURRENT.with(|current| current.borrow().record.is_some())
}

/// `build`'s value and what it read, recorded apart from what the thread
/// is recording; no record where the run keeps no measurements.
pub(crate) fn recorded<T>(build: impl FnOnce() -> T) -> (T, Option<Arc<Reads>>) {
    let Recording { store, record, .. } = current();
    if store.is_none() && record.is_none() {
        return (build(), None);
    }
    let own = Record::default();
    let notes = wording::recording().then(Collecting::default);
    let value = {
        let _entered = enter(Recording {
            store,
            record: Some(Arc::clone(&own)),
            notes: notes.clone(),
        });
        build()
    };
    let mut reads = std::mem::take(&mut *lock(&own));
    reads.notes = notes.map(|notes| notes.take());
    (value, Some(Arc::new(reads)))
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    // Nothing panics while one of these is held.
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// How many facts a store keeps at most unless told otherwise
/// ([`KeptMeasurements::holding`]): 4 million, some hundred megabytes.
pub const DEFAULT_KEPT: usize = 1 << 22;

/// How many answers to one request are kept, each measured from another
/// content.
const ANSWERS: usize = 4;

/// How many of them where the request names a list, which its answers are
/// told apart by too: several rules search one room for as many lists.
const LISTED_ANSWERS: usize = 16;

/// Measurements a host keeps from one run to the next, so that checking a
/// revised model measures only what the revision changed ([ADR 0008]).
///
/// A clone shares the store. It may serve any number of runs, rulesets and
/// models, also at once, and never changes a report: an answer is reused
/// only where its request and everything it was measured from are
/// unchanged. Objects are matched by their source-qualified id, so a
/// revision has to keep its source's identity, and a renumbered object is
/// measured again.
///
/// ```
/// use axioval_engine::{CapabilityRegistry, KeptMeasurements, Runtime};
///
/// let kept = KeptMeasurements::new();
/// let runtime = Runtime::new(CapabilityRegistry::new()).with_kept_measurements(kept.clone());
/// // Run the runtime over each revision's session, then:
/// assert!(kept.statistics().is_empty());
/// ```
///
/// [ADR 0008]: https://github.com/axioval/engine/blob/main/docs/src/adr-0008.md
#[derive(Clone)]
pub struct KeptMeasurements(Arc<Store>);

struct Store {
    limit: usize,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    entries: HashMap<ContentDigest, Vec<Arc<Entry>>, foldhash::fast::FixedState>,
    /// The ids the entries name, each held once.
    objects: HashSet<Arc<ObjectId>, foldhash::fast::FixedState>,
    /// The lists their requests named, each held once: many a request asks
    /// about another target past the same objects.
    lists: HashSet<Arc<[Arc<ObjectId>]>, foldhash::fast::FixedState>,
    /// What `entries` hold, by [`Entry::facts`], and `lists`.
    facts: usize,
    /// Counts reads, so the answer read least recently is known.
    clock: u64,
    statistics: BTreeMap<(&'static str, &'static str), KeptStatistics>,
}

/// One kept answer and what it was measured from.
struct Entry {
    answer: Box<dyn Any + Send + Sync>,
    /// The list of the request it answered, sorted.
    list: Arc<[Arc<ObjectId>]>,
    /// The regions that list was read through; none where it was read in
    /// full, or not known not to be.
    listed: Vec<Region>,
    /// The regions each object of the list that is not among `objects` lay
    /// apart from.
    searched: Vec<Boxed>,
    /// Sorted by object.
    objects: Vec<(Arc<ObjectId>, ContentDigest)>,
    /// The objects that lay apart from each region.
    apart: Vec<(Region, Vec<Arc<ObjectId>>)>,
    within: Vec<Region>,
    aspects: Vec<(&'static str, ContentDigest)>,
    every: Option<ContentDigest>,
    registered: bool,
    /// How the messages worded measuring it are composed, `None` where
    /// nobody noted them.
    notes: Option<Noted>,
    /// When it was last read, by the store's clock.
    read: Mutex<u64>,
}

/// A box by its bits, and whether only the plan counts.
type Region = ([u64; 3], [u64; 3], bool);

impl Entry {
    /// How much of the store it takes: the answer and each read.
    fn facts(&self) -> usize {
        1 + self.objects.len()
            + self.searched.len()
            + self.within.len()
            + self.aspects.len()
            + self.notes.as_ref().map_or(0, Noted::len)
            + self
                .apart
                .iter()
                .map(|(_, objects)| objects.len())
                .sum::<usize>()
    }

    /// The objects that lay apart from a region.
    fn aparts(&self) -> impl Iterator<Item = (Region, &Arc<ObjectId>)> + '_ {
        self.apart
            .iter()
            .flat_map(|(region, objects)| objects.iter().map(|object| (*region, object)))
    }

    /// Whether everything the answer was measured from is so in `content`,
    /// its messages can be worded where a host asks how they are composed,
    /// and what it answered holds for `list` in its own list's place.
    ///
    /// An object only one of the two lists names takes no part in the
    /// answer where it lies apart from every region the list was read
    /// through: one no longer named did, or it would be among the objects
    /// read, and one newly named has to.
    fn holds(&self, content: &dyn MeasuredContent, list: &[ObjectId]) -> bool {
        let read = |object: &ObjectId| {
            self.objects
                .binary_search_by(|(held, _)| held.as_ref().cmp(object))
                .is_ok()
        };
        let same = self.list.iter().map(AsRef::as_ref).eq(list);
        let dropped = |object: &ObjectId| !same && list.binary_search(object).is_err();
        if !same {
            let held = |object: &ObjectId| {
                self.list
                    .binary_search_by(|held| held.as_ref().cmp(object))
                    .is_ok()
            };
            if (self.listed.is_empty() && self.searched.is_empty())
                || self
                    .list
                    .iter()
                    .any(|object| dropped(object) && read(object))
                || !list.iter().filter(|object| !held(object)).all(|object| {
                    self.listed
                        .iter()
                        .all(|region| content.apart(&Apart::of(object, *region)))
                })
            {
                return false;
            }
        }
        if !self.searched.is_empty()
            && !list
                .iter()
                .all(|object| read(object) || content.apart_from_all(object, &self.searched))
        {
            return false;
        }
        (self.notes.is_some() || !wording::recording())
            && self.every.is_none_or(|every| content.every() == every)
            && self
                .aspects
                .iter()
                .all(|(aspect, digest)| content.aspect(aspect) == Some(*digest))
            && self
                .objects
                .iter()
                .all(|(object, digest)| content.object(object) == *digest)
            && self.aparts().all(|(region, object)| {
                (self.listed.contains(&region) && dropped(object))
                    || content.apart(&Apart::of(object, region))
            })
            && self.within.iter().all(|(low, high, plan)| {
                let region = (low.map(f64::from_bits), high.map(f64::from_bits));
                content.all_within(region, *plan, &read)
            })
    }

    /// Asks the questions measuring the answer for `list` would ask, of
    /// `content` and of whatever is being recorded on this thread.
    fn ask_again(&self, content: &dyn MeasuredContent, list: &[ObjectId]) {
        if let Some(notes) = &self.notes {
            notes.renote();
        }
        for (object, _) in &self.objects {
            content.ask_again(Asked::Object(object));
            note_object(object);
        }
        for (region, object) in self.aparts() {
            if self.listed.contains(&region) && list.binary_search(object).is_err() {
                continue;
            }
            content.ask_again(Asked::Object(object));
            note_apart(Apart::of(object, region));
        }
        let recorded = is_recorded();
        for object in list {
            content.ask_again(Asked::Object(object));
            if !recorded {
                continue;
            }
            for region in &self.listed {
                if content.apart(&Apart::of(object, *region)) {
                    note_apart(Apart::of(object, *region));
                }
            }
            for (region, plan) in &self.searched {
                let apart = Apart::new(object.clone(), *region, *plan);
                if content.apart(&apart) {
                    note_apart(apart);
                }
            }
        }
        if self.every.is_some() || self.registered {
            content.ask_again(Asked::Every);
        }
        if self.every.is_some() {
            note_every();
        }
        if self.registered {
            note_registered();
        }
        for (low, high, plan) in &self.within {
            note_within((low.map(f64::from_bits), high.map(f64::from_bits)), *plan);
        }
        for (aspect, _) in &self.aspects {
            note_aspect(aspect);
        }
    }
}

/// How often one kind of measurement was reused
/// ([`KeptMeasurements::statistics`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct KeptStatistics {
    /// The service asked, as rule timings name it.
    pub service: &'static str,
    /// What it was asked.
    pub question: &'static str,
    /// Requests answered by a kept measurement.
    pub reused: u64,
    /// Requests measured, for want of a kept answer whose content holds.
    pub measured: u64,
    /// Of those measured, how many were not kept: they read something
    /// nobody recorded.
    pub unkept: u64,
}

impl Default for KeptMeasurements {
    fn default() -> Self {
        Self::new()
    }
}

impl Debug for KeptMeasurements {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("KeptMeasurements")
            .field("answers", &self.len())
            .field("limit", &self.0.limit)
            .finish()
    }
}

impl KeptMeasurements {
    /// An empty store keeping at most [`DEFAULT_KEPT`] facts.
    #[must_use]
    pub fn new() -> Self {
        Self::holding(DEFAULT_KEPT)
    }

    /// An empty store keeping at most `facts`: one for each answer and one
    /// for each object an answer was measured from. Past it, the answers
    /// read least recently are dropped, which only ever costs time.
    #[must_use]
    pub fn holding(facts: usize) -> Self {
        Self(Arc::new(Store {
            limit: facts,
            state: Mutex::default(),
        }))
    }

    /// How many answers are held.
    #[must_use]
    pub fn len(&self) -> usize {
        lock(&self.0.state).entries.values().map(Vec::len).sum()
    }

    /// Whether none is.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// How often each kind of measurement was reused and taken since the
    /// store was made or [`Self::take_statistics`] last called, by name.
    #[must_use]
    pub fn statistics(&self) -> Vec<KeptStatistics> {
        lock(&self.0.state).statistics.values().copied().collect()
    }

    /// [`Self::statistics`], counted from zero again: called after each
    /// run, what that run reused.
    #[allow(clippy::must_use_candidate)] // Called to start counting anew too.
    pub fn take_statistics(&self) -> Vec<KeptStatistics> {
        std::mem::take(&mut lock(&self.0.state).statistics)
            .into_values()
            .collect()
    }

    /// Makes this the store the calling thread's measurements are kept in
    /// until the guard is dropped.
    pub(crate) fn enter(&self) -> Entered {
        enter(Recording {
            store: Some(self.clone()),
            record: None,
            notes: None,
        })
    }

    fn count(
        &self,
        (service, question): (&'static str, &'static str),
        change: impl FnOnce(&mut KeptStatistics),
    ) {
        change(
            lock(&self.0.state)
                .statistics
                .entry((service, question))
                .or_insert(KeptStatistics {
                    service,
                    question,
                    ..KeptStatistics::default()
                }),
        );
    }

    /// The answers kept under `key`, the one read last first.
    fn answers(&self, key: ContentDigest) -> Vec<Arc<Entry>> {
        lock(&self.0.state)
            .entries
            .get(&key)
            .cloned()
            .unwrap_or_default()
    }

    /// Puts `entry` first among the answers under `key` and counts it read.
    fn read(&self, key: ContentDigest, entry: &Arc<Entry>) {
        let mut state = lock(&self.0.state);
        *lock(&entry.read) = state.tick();
        if let Some(answers) = state.entries.get_mut(&key)
            && let Some(at) = answers.iter().position(|held| Arc::ptr_eq(held, entry))
        {
            answers[..=at].rotate_right(1);
        }
    }

    /// Keeps `answer`, measured from `reads` of `content`; false where
    /// something it read was not recorded, or it alone is past the bound.
    fn keep(
        &self,
        (key, list): (ContentDigest, Option<&[ObjectId]>),
        answer: Box<dyn Any + Send + Sync>,
        reads: Flat,
        content: &dyn MeasuredContent,
    ) -> bool {
        if reads.unknown || (list.is_none() && !reads.searched.is_empty()) {
            return false;
        }
        // Measured twice at once by two threads: one is enough.
        let most = list.map_or(ANSWERS, |_| LISTED_ANSWERS);
        let list = list.unwrap_or_default();
        if self
            .answers(key)
            .iter()
            .any(|entry| entry.holds(content, list))
        {
            return true;
        }
        let mut digests: Vec<(ObjectId, ContentDigest)> = reads
            .objects
            .into_iter()
            .map(|object| {
                let digest = content.object(&object);
                (object, digest)
            })
            .collect();
        digests.sort_unstable();
        let every = reads.every.then(|| content.every());
        let mut aspects = Vec::new();
        for aspect in reads.aspects {
            let Some(digest) = content.aspect(aspect) else {
                return false;
            };
            aspects.push((aspect, digest));
        }
        let mut apart: BTreeMap<Region, Vec<ObjectId>> = BTreeMap::new();
        for one in reads.apart {
            apart
                .entry((one.low, one.high, one.plan))
                .or_default()
                .push(one.object);
        }
        let mut state = lock(&self.0.state);
        let entry = Arc::new(Entry {
            answer,
            list: state.list(list),
            listed: reads.listed.into_iter().collect(),
            searched: reads
                .searched
                .into_iter()
                .map(|(low, high, plan)| {
                    ((low.map(f64::from_bits), high.map(f64::from_bits)), plan)
                })
                .collect(),
            objects: digests
                .into_iter()
                .map(|(object, digest)| (state.object(object), digest))
                .collect(),
            apart: apart
                .into_iter()
                .map(|(region, objects)| {
                    let objects = objects
                        .into_iter()
                        .map(|object| state.object(object))
                        .collect();
                    (region, objects)
                })
                .collect(),
            within: reads.within.into_iter().collect(),
            aspects,
            every,
            registered: reads.registered,
            notes: reads.notes,
            read: Mutex::new(state.tick()),
        });
        if entry.facts() + entry.list.len() > self.0.limit {
            return false;
        }
        state.facts += entry.facts();
        let answers = state.entries.entry(key).or_default();
        answers.insert(0, entry);
        if answers.len() > most
            && let Some(last) = answers.pop()
        {
            state.facts -= last.facts();
        }
        if state.facts > self.0.limit {
            state.drop_oldest(self.0.limit - self.0.limit / 4);
        }
        true
    }
}

impl State {
    fn tick(&mut self) -> u64 {
        self.clock += 1;
        self.clock
    }

    /// `object`, held once.
    fn object(&mut self, object: ObjectId) -> Arc<ObjectId> {
        if let Some(held) = self.objects.get(&object) {
            return Arc::clone(held);
        }
        let held = Arc::new(object);
        self.objects.insert(Arc::clone(&held));
        held
    }

    /// `list`, held once.
    fn list(&mut self, list: &[ObjectId]) -> Arc<[Arc<ObjectId>]> {
        let list: Arc<[Arc<ObjectId>]> = list
            .iter()
            .map(|object| self.object(object.clone()))
            .collect();
        if let Some(held) = self.lists.get(&list) {
            return Arc::clone(held);
        }
        self.facts += list.len();
        self.lists.insert(Arc::clone(&list));
        list
    }

    /// Drops the answers read least recently until at most `facts` are
    /// left, but the one read last.
    fn drop_oldest(&mut self, facts: usize) {
        let mut read: Vec<(u64, usize)> = self
            .entries
            .values()
            .flatten()
            .map(|entry| (*lock(&entry.read), entry.facts()))
            .collect();
        read.sort_unstable();
        let mut before = 0;
        for (at, of) in read {
            if self.facts <= facts || at == self.clock {
                break;
            }
            self.facts -= of;
            before = at;
        }
        self.entries.retain(|_, answers| {
            answers.retain(|entry| *lock(&entry.read) > before);
            !answers.is_empty()
        });
        let facts = &mut self.facts;
        self.lists.retain(|list| {
            let named = Arc::strong_count(list) > 1;
            if !named {
                *facts -= list.len();
            }
            named
        });
        self.objects.retain(|object| Arc::strong_count(object) > 1);
    }
}

/// `measure`'s answer to `request`, asked of the service `content`
/// describes through its handle: a kept one where the run keeps
/// measurements and everything it was measured from is unchanged, else
/// measured, and kept where all it read was recorded.
///
/// The question is named by its service and itself; two questions taking
/// alike requests have two names. A call that reaches the service counts
/// against the rule being timed ([`timing::host`]), a reused answer does
/// not.
pub(crate) fn kept<T, Q>(
    question: (&'static str, &'static str),
    content: Option<&dyn MeasuredContent>,
    request: &Q,
    measure: impl FnOnce() -> T,
) -> T
where
    T: Clone + Send + Sync + 'static,
    Q: Debug + ?Sized,
{
    reuse(question, content, (&request, None), T::clone, measure)
}

/// A request naming a list of objects to be searched, sorted, of which an
/// answer may have read only those near what it searched
/// ([`note_listed`]).
pub(crate) trait Listing: Debug + Sized {
    /// The list.
    fn list(&self) -> &[ObjectId];

    /// The same request with an empty list.
    fn unlisted(&self) -> Self;
}

/// [`kept`] for a request naming a list: an answer to the same request with
/// another list is reused too, where the objects only one of them names lie
/// apart from every region the list was read through. `answering` states an
/// answer as this request's.
pub(crate) fn kept_listed<T, Q>(
    question: (&'static str, &'static str),
    content: Option<&dyn MeasuredContent>,
    request: &Q,
    measure: impl FnOnce() -> T,
    answering: impl FnOnce(T, &Q) -> T,
) -> T
where
    T: Clone + Send + Sync + 'static,
    Q: Listing,
{
    let unlisted = request.unlisted();
    reuse(
        question,
        content,
        (&unlisted, Some(request.list())),
        |answer| answering(answer.clone(), request),
        measure,
    )
}

/// [`kept`] for one of many questions asked past the same `list`: `request`
/// shows all of the question but that.
pub(crate) fn kept_past<T: Clone + Send + Sync + 'static>(
    question: (&'static str, &'static str),
    content: Option<&dyn MeasuredContent>,
    (request, list): (&dyn Debug, &[ObjectId]),
    measure: impl FnOnce() -> T,
) -> T {
    reuse(question, content, (request, Some(list)), T::clone, measure)
}

fn reuse<T: Clone + Send + Sync + 'static>(
    (service, question): (&'static str, &'static str),
    content: Option<&dyn MeasuredContent>,
    (request, list): (&dyn Debug, Option<&[ObjectId]>),
    answering: impl FnOnce(&T) -> T,
    measure: impl FnOnce() -> T,
) -> T {
    let measure = || timing::host(service, measure);
    let Some(content) = content else {
        // What it reads is unknown to whatever is being recorded.
        note_unknown();
        return measure();
    };
    let Some(store) = CURRENT.with(|current| current.borrow().store.clone()) else {
        return measure();
    };
    let key = {
        let mut hasher = ContentHasher::default();
        hasher.shown(&(service, question));
        hasher.digest(content.state());
        hasher.shown(&memory::current().map(|budget| budget.limit()));
        hasher.shown(request);
        hasher.finish()
    };
    let named = list.unwrap_or_default();
    for entry in store.answers(key) {
        if let Some(answer) = entry.answer.downcast_ref::<T>()
            && entry.holds(content, named)
        {
            entry.ask_again(content, named);
            store.read(key, &entry);
            store.count((service, question), |counts| counts.reused += 1);
            return answering(answer);
        }
    }
    let (answer, reads) = recorded(measure);
    note_value(reads.as_ref());
    let is_kept = reads.is_some_and(|reads| {
        store.keep((key, list), Box::new(answer.clone()), reads.flat(), content)
    });
    store.count((service, question), |counts| {
        counts.measured += 1;
        counts.unkept += u64::from(!is_kept);
    });
    answer
}

#[cfg(test)]
mod tests;
