//! Measurements kept across runs ([ADR 0008], #409): a host checking a
//! revised model again measures only what the revision changed.
//!
//! A host keeps one [`KeptMeasurements`] and hands it to every runtime
//! ([`crate::Runtime::with_kept_measurements`]). A service handle asked a
//! request looks there first (`kept`) and reuses an answer only where
//! everything it was measured from is unchanged:
//!
//! - its request and the service's own state ([`MeasuredContent::state`]),
//!   which are the entry's key;
//! - that the memory budget admits the largest step it took, or is the one
//!   that refused one;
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
use std::io;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

use axioval_ir::ObjectId;
use axioval_ir::renumbering::{Identities, Named, Renumbering, naming, placing};
use axioval_ir::wording::{self, Collected, Collecting, Noted};
use sha2::{Digest as _, Sha256};

use crate::renamed::{Renamed, Renaming, texts_of};
use crate::written::{Reader, Writer, Written};
use crate::{memory, timing};

mod file;
mod view;

use file::{Bytes, KeptFile};
pub use view::{KeptAnswer, KeptExport, KeptMark, KeptQuantity, KeptUnit};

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

/// A service's content, asked while objects show themselves by the names it
/// knows them by.
struct Content<'a> {
    of: &'a dyn MeasuredContent,
    identities: Arc<Identities>,
}

impl<'a> Content<'a> {
    fn new(of: &'a dyn MeasuredContent, store: &KeptMeasurements) -> Self {
        Self {
            of,
            identities: store.identities(of.identities()),
        }
    }

    fn named(&self) -> Named {
        naming(Arc::clone(&self.identities))
    }

    fn state(&self) -> ContentDigest {
        let _named = self.named();
        self.of.state()
    }

    fn object(&self, object: &ObjectId) -> ContentDigest {
        let _named = self.named();
        self.of.object(object)
    }

    fn every(&self) -> ContentDigest {
        let _named = self.named();
        self.of.every()
    }

    fn aspect(&self, aspect: &'static str) -> Option<ContentDigest> {
        let _named = self.named();
        self.of.aspect(aspect)
    }
}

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
    /// By which names the objects are known in another revision, for a
    /// source that numbers them anew. Every digest here is taken while
    /// objects show themselves by these names
    /// ([`axioval_ir::renumbering::naming`]), so whatever a digest covers of an
    /// object's id it covers of its name. None where ids last.
    fn identities(&self) -> Option<&Arc<Identities>> {
        None
    }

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

/// What the memory budget said of the steps of a measurement.
#[derive(Clone, Copy, Debug, Default)]
struct Steps {
    /// The largest step it admitted, in bytes ([`note_admitted`]).
    admitted: u64,
    /// It refused one ([`note_refused`]).
    refused: bool,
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
    steps: Steps,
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
            flat.steps.admitted = flat.steps.admitted.max(reads.steps.admitted);
            flat.steps.refused |= reads.steps.refused;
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
    steps: Steps,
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

/// Notes that the memory budget admitted a step estimated at `bytes`: any
/// budget at least as large admits it too, and what is built within it does
/// not depend on the budget.
pub(crate) fn note_admitted(bytes: u64) {
    note(|reads| reads.steps.admitted = reads.steps.admitted.max(bytes));
}

/// Notes that the memory budget refused a step: what is measured holds under
/// that budget alone.
pub(crate) fn note_refused() {
    note(|reads| reads.steps.refused = true);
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
    // Noted for a host asking how messages are composed, and to write an
    // answer again for a revision that numbers its objects anew.
    let notes = Collecting::default();
    let value = {
        let _entered = enter(Recording {
            store,
            record: Some(Arc::clone(&own)),
            notes: Some(notes.clone()),
        });
        build()
    };
    let mut reads = std::mem::take(&mut *lock(&own));
    reads.notes = Some(notes.take());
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

/// Of how many revisions the store knows which name their objects alike. One
/// told of again after more is compared anew.
const REVISIONS: usize = 16;

/// Measurements a host keeps from one run to the next, so that checking a
/// revised model measures only what the revision changed ([ADR 0008]).
///
/// A clone shares the store. It may serve any number of runs, rulesets and
/// models, also at once, and never changes a report: an answer is reused
/// only where its request and everything it was measured from are
/// unchanged. Objects are matched by the names their source knows them by
/// from one revision to the next ([`MeasuredContent::identities`]), else by
/// their source-qualified id, so a revision has to keep its source's
/// identity.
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
    /// What adapters prepared that was reused, and what was not there.
    prepared: [AtomicU64; 2],
    /// Where the answers are written, for the next process.
    file: Option<Mutex<KeptFile>>,
    limit: usize,
    /// For a source whose ids last.
    unnamed: Arc<Identities>,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    entries: HashMap<ContentDigest, Vec<Arc<Entry>>, foldhash::fast::FixedState>,
    /// The ids the entries name, each held once.
    objects: HashSet<Arc<ObjectId>, foldhash::fast::FixedState>,
    /// The names of the objects of the revisions seen last, as told and as
    /// held: equal ones are held once.
    identities: Vec<(Arc<Identities>, Arc<Identities>)>,
    /// The lists their requests named, each held once: many a request asks
    /// about another target past the same objects.
    lists: HashSet<Arc<[Arc<ObjectId>]>, foldhash::fast::FixedState>,
    /// The requests in words, each held once: many differ by their objects
    /// alone.
    texts: HashSet<Arc<str>, foldhash::fast::FixedState>,
    /// What `entries` hold, by [`Entry::facts`], and `lists`.
    facts: usize,
    /// Counts reads, so the answer read least recently is known.
    clock: u64,
    statistics: BTreeMap<(&'static str, &'static str), KeptStatistics>,
}

impl Drop for Store {
    fn drop(&mut self) {
        // A host that asks how it went calls `KeptMeasurements::save`.
        if let Some(file) = &self.file {
            let _ = lock(file).close();
        }
    }
}

/// An answer: the value itself, or as it was written, made a value when it is
/// first asked for.
struct Answer {
    made: OnceLock<Option<Box<dyn Any + Send + Sync>>>,
    written: Option<Bytes>,
}

impl Answer {
    fn of(answer: Box<dyn Any + Send + Sync>) -> Self {
        Self {
            made: OnceLock::from(Some(answer)),
            written: None,
        }
    }

    fn written_as(written: Bytes) -> Self {
        Self {
            made: OnceLock::new(),
            written: Some(written),
        }
    }

    /// The value, `None` where it is none of the kind asked for.
    fn get<T: Written + Send + Sync + 'static>(&self) -> Option<&T> {
        let made = self.made.get_or_init(|| {
            let written = self.written.as_ref()?;
            let mut from = Reader::new(&written.answer, &written.objects);
            let answer = T::read(&mut from)?;
            from.is_done().then(|| Box::new(answer) as _)
        });
        made.as_ref()?.downcast_ref()
    }

    /// It as it was read from a file.
    fn written(&self) -> Option<Bytes> {
        self.written.clone()
    }
}

/// `answer` as bytes; `None` where it holds something without a written form.
fn written(answer: &impl Written) -> Option<Bytes> {
    let mut to = Writer::default();
    answer.write(&mut to);
    (!to.unwritable).then(|| Bytes {
        answer: to.bytes.into(),
        objects: to.objects.into_iter().map(Arc::new).collect(),
    })
}

/// Under which budget a step of a measurement was refused: `None` where none
/// was, else the budget, or that there was none.
type Refusal = Option<Option<u64>>;

/// One kept answer and what it was measured from.
struct Entry {
    /// The service asked and what it was asked.
    question: (&'static str, &'static str),
    /// The request in the engine's words, each object as its place in `asked`;
    /// empty for a computation, which nobody asked for by itself.
    request: Arc<str>,
    answer: Answer,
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
    /// By which names its objects are known in another revision.
    identities: Arc<Identities>,
    /// The objects its request names but the list, in the order it does.
    asked: Vec<Arc<ObjectId>>,
    /// The largest step the memory budget admitted while it was measured.
    admitted: u64,
    refused: Refusal,
    /// When it was last read, by the store's clock.
    read: Mutex<u64>,
    /// When it last answered a request, none before it did.
    answered: AtomicU64,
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

    /// Whether it answers for the same content, list and names as `other`, an
    /// answer to the same question.
    fn rests_on_the_same(&self, other: &Self) -> bool {
        self.objects == other.objects
            && self.list == other.list
            && self.listed == other.listed
            && self.searched == other.searched
            && self.apart == other.apart
            && self.within == other.within
            && self.aspects == other.aspects
            && self.every == other.every
            && self.asked == other.asked
            && self.identities == other.identities
            && (self.admitted, self.refused) == (other.admitted, other.refused)
    }

    /// Whether the list of the request it answered names `object`.
    fn names(&self, object: &ObjectId) -> bool {
        self.list
            .binary_search_by(|held| held.as_ref().cmp(object))
            .is_ok()
    }

    /// The objects that lay apart from a region.
    fn aparts(&self) -> impl Iterator<Item = (Region, &Arc<ObjectId>)> + '_ {
        self.apart
            .iter()
            .flat_map(|(region, objects)| objects.iter().map(|object| (*region, object)))
    }

    /// Whether its objects bear the ids they have in `content`.
    fn is_of(&self, content: &Content<'_>) -> bool {
        Arc::ptr_eq(&self.identities, &content.identities)
    }

    /// This entry as measured of `content`'s revision, which gives its
    /// objects other ids, and whether their order by id changed; `None` where
    /// that cannot be told.
    ///
    /// The digests are of names and not of ids, so whether it holds there is
    /// for [`Self::holds`] to tell, as ever. Measuring takes objects in the
    /// order of their ids, which can decide a tie or the last digit of a
    /// sum: where it changed among the objects asked about, read or named,
    /// the answer is not this one, unless the question is `order_free`.
    fn renumbered<T: Kept>(&self, content: &Content<'_>, order_free: bool) -> Option<(Self, bool)> {
        let to = Renumbering::new(
            Arc::clone(&self.identities),
            Arc::clone(&content.identities),
        );
        if !to.keeps_sources(&self.request) {
            return None;
        }
        let (notes, texts) = self.notes.as_ref()?.renumbered(&to);
        let mut names = Renaming::new(&to, &texts);
        let mut answer = self.answer.get::<T>()?.clone();
        answer.rename(&mut names);
        if names.failed {
            return None;
        }
        let mut involved = names.objects;
        let mut renamed = |object: &ObjectId| {
            let new = to.object(object)?;
            involved.push((object.clone(), new.clone()));
            Some(new)
        };
        let asked: Vec<Arc<ObjectId>> = self
            .asked
            .iter()
            .map(|object| renamed(object).map(Arc::new))
            .collect::<Option<_>>()?;
        let mut objects: Vec<(Arc<ObjectId>, ContentDigest)> = self
            .objects
            .iter()
            .map(|(object, digest)| Some((Arc::new(renamed(object)?), *digest)))
            .collect::<Option<_>>()?;
        objects.sort();
        involved.sort();
        involved.dedup();
        let reordered = !involved.is_sorted_by(|(_, before), (_, after)| before < after);
        if reordered && !order_free {
            return None;
        }
        // One gone from the list took no part, or it would be among those
        // read; one gone that had to lie apart by itself is not known to.
        let mut list: Vec<Arc<ObjectId>> = self
            .list
            .iter()
            .filter_map(|object| to.object(object).map(Arc::new))
            .collect();
        list.sort();
        let mut apart = Vec::with_capacity(self.apart.len());
        for (region, objects) in &self.apart {
            let mut there = Vec::with_capacity(objects.len());
            for object in objects {
                match to.object(object) {
                    Some(new) => there.push(Arc::new(new)),
                    None if self.listed.contains(region) && self.names(object) => {}
                    None => return None,
                }
            }
            apart.push((*region, there));
        }
        let entry = Self {
            question: self.question,
            request: Arc::clone(&self.request),
            answer: Answer::of(Box::new(answer)),
            list: list.into(),
            listed: self.listed.clone(),
            searched: self.searched.clone(),
            objects,
            apart,
            within: self.within.clone(),
            aspects: self.aspects.clone(),
            every: self.every,
            registered: self.registered,
            notes: Some(notes),
            identities: Arc::clone(&content.identities),
            asked,
            admitted: self.admitted,
            refused: self.refused,
            read: Mutex::new(0),
            answered: AtomicU64::new(0),
        };
        Some((entry, reordered))
    }

    /// Whether the memory budget at hand admits and refuses what the one it was
    /// measured under did. What is built under a budget does not depend on it,
    /// so any that admits the largest step gives the same answer.
    fn is_admitted(&self) -> bool {
        let limit = memory::current().map(|budget| budget.limit());
        match self.refused {
            Some(under) => under == limit,
            None => limit.is_none_or(|limit| self.admitted <= limit),
        }
    }

    /// Whether everything the answer was measured from is so in `content`,
    /// its messages can be worded where a host asks how they are composed,
    /// and what it answered holds for `list` in its own list's place.
    ///
    /// An object only one of the two lists names takes no part in the
    /// answer where it lies apart from every region the list was read
    /// through: one no longer named did, or it would be among the objects
    /// read, and one newly named has to.
    fn holds(&self, content: &Content<'_>, list: &[ObjectId]) -> bool {
        let read = |object: &ObjectId| {
            self.objects
                .binary_search_by(|(held, _)| held.as_ref().cmp(object))
                .is_ok()
        };
        let same = self.list.iter().map(AsRef::as_ref).eq(list);
        let dropped =
            |object: &ObjectId| !same && list.binary_search(object).is_err() && self.names(object);
        if !same
            && ((self.listed.is_empty() && self.searched.is_empty())
                || self
                    .list
                    .iter()
                    .any(|object| dropped(object) && read(object))
                || !list
                    .iter()
                    .filter(|object| !self.names(object))
                    .all(|object| {
                        self.listed
                            .iter()
                            .all(|region| content.of.apart(&Apart::of(object, *region)))
                    }))
        {
            return false;
        }
        if !self.searched.is_empty()
            && !list
                .iter()
                .all(|object| read(object) || content.of.apart_from_all(object, &self.searched))
        {
            return false;
        }
        (self.notes.is_some() || !wording::held())
            && self.is_admitted()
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
                    || content.of.apart(&Apart::of(object, region))
            })
            && self.within.iter().all(|(low, high, plan)| {
                let region = (low.map(f64::from_bits), high.map(f64::from_bits));
                content.of.all_within(region, *plan, &read)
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
            if self.listed.contains(&region)
                && list.binary_search(object).is_err()
                && self.names(object)
            {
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
    /// Of those reused, how many were measured of a revision giving their
    /// objects other ids.
    pub carried: u64,
    /// Of those carried, how many name objects whose order by id changed.
    pub reordered: u64,
    /// Whether an answer holds however its objects are ordered by id.
    pub order_free: bool,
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
            prepared: Default::default(),
            file: None,
            limit: facts,
            unnamed: Arc::default(),
            state: Mutex::default(),
        }))
    }

    /// A store that writes each answer to the file at `path` when it is
    /// measured and reads those there when they are asked for, so that the next
    /// process reuses what this one measured (#689). The file is made where
    /// there is none. Past `limit` bytes it is written anew when the store is
    /// dropped or [saved](Self::save), without the answers read longest ago.
    ///
    /// Several processes may use one file at once: each reads what was there
    /// when it opened it. A file another version of the engine wrote is begun
    /// anew. Whatever of a file is damaged is not there.
    ///
    /// **The file holds shapes, distances and ids of the models measured. It is
    /// as confidential as they are.**
    ///
    /// # Errors
    ///
    /// The file cannot be read, written or locked, or holds something else.
    pub fn in_file(path: &Path, limit: u64) -> io::Result<Self> {
        let file = KeptFile::open(path, limit)?;
        let mut state = State::default();
        // Known again by the names the file's revisions have.
        for names in file.names().take(REVISIONS) {
            state
                .identities
                .push((Arc::clone(names), Arc::clone(names)));
        }
        Ok(Self(Arc::new(Store {
            prepared: Default::default(),
            file: Some(Mutex::new(file)),
            limit: DEFAULT_KEPT,
            unnamed: Arc::default(),
            state: Mutex::new(state),
        })))
    }

    /// Writes what is not written yet and tells how it went. Dropping the last
    /// clone does the same and tells nobody.
    ///
    /// # Errors
    ///
    /// Something could not be written, now or before; what was measured since
    /// is in this store alone.
    pub fn save(&self) -> io::Result<()> {
        self.0
            .file
            .as_ref()
            .map_or(Ok(()), |file| lock(file).close())
    }

    /// Adds what the file at `path` holds, such as one another machine wrote,
    /// to this store's file, and tells how many answers that were. One the file
    /// has already is not taken twice.
    ///
    /// # Errors
    ///
    /// This store has no file, or `path` names none of this version.
    pub fn absorb(&self, path: &Path) -> io::Result<usize> {
        let Some(file) = &self.0.file else {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "this store keeps nothing in a file",
            ));
        };
        lock(file).absorb(path)
    }

    /// How many answers are held, those of its file included.
    #[must_use]
    pub fn len(&self) -> usize {
        let waiting = self.0.file.as_ref().map_or(0, |file| lock(file).waiting());
        let held: usize = lock(&self.0.state).entries.values().map(Vec::len).sum();
        held + waiting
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

    /// What an adapter prepared under `key` in an earlier process, such as the
    /// mesh of a body ([`Self::keep_prepared`]); `None` where the store has no
    /// file or the file does not hold it whole.
    #[must_use]
    pub fn prepared(&self, key: ContentDigest) -> Option<Vec<u8>> {
        // Unpacked once the file is free for the other threads.
        let frame = lock(self.0.file.as_ref()?).prepared(key)?;
        frame.prepared()
    }

    /// Writes what an adapter prepared to the store's file, if it has one.
    /// `key` has to cover everything the bytes rest on, the program that
    /// prepared them included: the store only holds them to what was written.
    /// They are not kept in memory; that is the adapter's.
    pub fn keep_prepared(&self, key: ContentDigest, bytes: &[u8]) {
        if let Some(file) = &self.0.file {
            lock(file).append_prepared(key, bytes);
        }
    }

    /// Whether the store has a file.
    #[must_use]
    pub fn has_file(&self) -> bool {
        self.0.file.is_some()
    }

    /// Counts what an adapter took from the file, or had to prepare.
    pub fn count_prepared(&self, reused: bool) {
        self.0.prepared[usize::from(!reused)].fetch_add(1, Ordering::Relaxed);
    }

    /// How much adapters took from the file, and how much they prepared for
    /// want of it ([`Self::prepared`]).
    #[must_use]
    pub fn prepared_counts(&self) -> (u64, u64) {
        let [reused, made] = &self.0.prepared;
        (reused.load(Ordering::Relaxed), made.load(Ordering::Relaxed))
    }

    /// `identities`, each source known as the one it was in the revisions this
    /// store holds answers of: a model file that bears another name now is
    /// recognised by the lasting names of its objects (#710). For a host that
    /// cannot give a model one document name for all its revisions, before it
    /// hands them to the geometry it measures
    /// ([`MeasuredContent::identities`]).
    ///
    /// Each source is matched with the one it shares the most objects with,
    /// one without any with that of its own name. A wrong match costs
    /// measuring and never gives a wrong answer: whether one holds is decided
    /// by what it was measured from.
    #[must_use]
    pub fn recognise(&self, identities: Identities) -> Identities {
        let mut earlier: Vec<Arc<Identities>> = lock(&self.0.state)
            .identities
            .iter()
            .map(|(_, held)| Arc::clone(held))
            .collect();
        if let Some(file) = &self.0.file {
            earlier.extend(lock(file).names().map(Arc::clone));
        }
        identities.known_from(&earlier)
    }

    /// `identities` as the store holds them: two revisions naming their
    /// objects alike share one.
    fn identities(&self, identities: Option<&Arc<Identities>>) -> Arc<Identities> {
        let Some(new) = identities else {
            return Arc::clone(&self.0.unnamed);
        };
        let mut state = lock(&self.0.state);
        let known = &mut state.identities;
        if let Some((_, held)) = known.iter().find(|(told, _)| Arc::ptr_eq(told, new)) {
            return Arc::clone(held);
        }
        let held = known
            .iter()
            .map(|(_, held)| held)
            .find(|held| *held == new)
            .map_or_else(|| Arc::clone(new), Arc::clone);
        known.push((Arc::clone(new), Arc::clone(&held)));
        if known.len() > REVISIONS {
            known.remove(0);
        }
        held
    }

    fn count(
        &self,
        Question {
            service,
            asked: question,
            order_free,
            computed: _,
        }: Question,
        change: impl FnOnce(&mut KeptStatistics),
    ) {
        change(
            lock(&self.0.state)
                .statistics
                .entry((service, question))
                .or_insert(KeptStatistics {
                    service,
                    question,
                    order_free: order_free.is_some(),
                    ..KeptStatistics::default()
                }),
        );
    }

    /// The answers kept under `key`, the one read last first.
    fn answers(&self, key: ContentDigest) -> Vec<Arc<Entry>> {
        if let Some(file) = &self.0.file {
            let found = lock(file).take(key, &self.0.unnamed);
            // The one written last is to be asked first.
            for found in found.into_iter().rev() {
                let mut state = lock(&self.0.state);
                *lock(&found.entry.read) = state.tick();
                self.insert(&mut state, key, Arc::new(found.entry), LISTED_ANSWERS);
            }
        }
        lock(&self.0.state)
            .entries
            .get(&key)
            .cloned()
            .unwrap_or_default()
    }

    /// Puts `entry` first among the answers under `key` and counts it read.
    fn read(&self, key: ContentDigest, entry: &Arc<Entry>) {
        let mut state = lock(&self.0.state);
        let now = state.tick();
        *lock(&entry.read) = now;
        entry.answered.store(now, Ordering::Relaxed);
        if let Some(answers) = state.entries.get_mut(&key)
            && let Some(at) = answers.iter().position(|held| Arc::ptr_eq(held, entry))
        {
            answers[..=at].rotate_right(1);
        }
    }

    /// Keeps `answer`, measured from `reads` of `content`; false where
    /// something it read was not recorded, or it alone is past the bound.
    #[allow(clippy::too_many_lines)] // One entry, field by field.
    fn keep(
        &self,
        (key, question, request, list): (ContentDigest, Question, &dyn Debug, Option<&[ObjectId]>),
        answer: impl Kept,
        reads: Flat,
        content: &Content<'_>,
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
            .any(|entry| entry.is_of(content) && entry.holds(content, list))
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
        let mut apart: BTreeMap<Region, HashSet<ObjectId>> = BTreeMap::new();
        for one in reads.apart {
            apart
                .entry((one.low, one.high, one.plan))
                .or_default()
                .insert(one.object);
        }
        // Where each of the list was read, or lay apart from a region it was
        // read through, the region says so for all of them: a room's search
        // names a thousand objects, and one of each would fill the store.
        let read = |object: &ObjectId| {
            digests
                .binary_search_by(|(held, _)| held.cmp(object))
                .is_ok()
        };
        let mut searched = reads.searched;
        let mut listed = Vec::new();
        for region in reads.listed {
            let away = apart.entry(region).or_default();
            if list
                .iter()
                .all(|object| away.contains(object) || read(object))
            {
                away.retain(|object| list.binary_search(object).is_err());
                searched.insert(region);
            } else {
                listed.push(region);
            }
        }
        apart.retain(|_, objects| !objects.is_empty());
        let refused = reads
            .steps
            .refused
            .then(|| memory::current().map(|budget| budget.limit()));
        let written = self.0.file.as_ref().and_then(|_| written(&answer));
        let (request, asked) = if question.computed {
            (String::new(), Vec::new())
        } else {
            let placed = placing();
            (format!("{request:?}"), placed.shown())
        };
        let mut state = lock(&self.0.state);
        let now = state.tick();
        let entry = Arc::new(Entry {
            question: (question.service, question.asked),
            request: state.text(&request),
            answer: Answer::of(Box::new(answer)),
            list: state.list(list),
            listed,
            searched: searched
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
            identities: Arc::clone(&content.identities),
            asked: asked
                .into_iter()
                .map(|object| state.object(object))
                .collect(),
            admitted: reads.steps.admitted,
            refused,
            read: Mutex::new(now),
            answered: AtomicU64::new(now),
        });
        let is_kept = self.insert(&mut state, key, Arc::clone(&entry), most);
        drop(state);
        self.write(key, &entry, written);
        is_kept
    }

    /// Writes `entry` to the store's file, `written` its answer.
    fn write(&self, key: ContentDigest, entry: &Entry, written: Option<Bytes>) {
        if let (Some(file), Some(written)) = (&self.0.file, written) {
            lock(file).append(key, entry, &written);
        }
    }

    /// Keeps `entry`, whose answer is a `T` written again for the revision at
    /// hand.
    fn carry<T: Kept>(&self, key: ContentDigest, entry: Entry, listed: bool) {
        let written = self
            .0
            .file
            .as_ref()
            .and_then(|_| written(entry.answer.get::<T>()?));
        let mut state = lock(&self.0.state);
        let now = state.tick();
        let Entry {
            list,
            objects,
            apart,
            asked,
            ..
        } = &entry;
        let entry = Entry {
            list: {
                let list: Vec<ObjectId> = list.iter().map(|object| (**object).clone()).collect();
                state.list(&list)
            },
            objects: objects
                .iter()
                .map(|(object, digest)| (state.object((**object).clone()), *digest))
                .collect(),
            apart: apart
                .iter()
                .map(|(region, objects)| {
                    let objects = objects.iter();
                    let objects = objects.map(|object| state.object((**object).clone()));
                    (*region, objects.collect())
                })
                .collect(),
            asked: asked
                .iter()
                .map(|object| state.object((**object).clone()))
                .collect(),
            read: Mutex::new(now),
            answered: AtomicU64::new(now),
            ..entry
        };
        let most = if listed { LISTED_ANSWERS } else { ANSWERS };
        let entry = Arc::new(entry);
        self.insert(&mut state, key, Arc::clone(&entry), most);
        drop(state);
        self.write(key, &entry, written);
    }

    /// Puts `entry` first among the answers under `key`, of which `most` are
    /// kept; false where it alone is past the bound.
    fn insert(
        &self,
        state: &mut State,
        key: ContentDigest,
        entry: Arc<Entry>,
        most: usize,
    ) -> bool {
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

    /// `text`, held once.
    fn text(&mut self, text: &str) -> Arc<str> {
        if let Some(held) = self.texts.get(text) {
            return Arc::clone(held);
        }
        let held: Arc<str> = text.into();
        self.texts.insert(Arc::clone(&held));
        held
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
        self.texts.retain(|text| Arc::strong_count(text) > 1);
    }
}

/// What an answer is made of: it can be named again for another revision, and
/// written and read back.
pub(crate) trait Kept: Clone + Renamed + Written + Send + Sync + 'static {}

impl<T: Clone + Renamed + Written + Send + Sync + 'static> Kept for T {}

/// A kind of question a service handle asks, by the service's name and its
/// own.
#[derive(Clone, Copy)]
pub(crate) struct Question {
    service: &'static str,
    asked: &'static str,
    /// Why the answer holds however the ids of the objects it names, was
    /// asked about or read are ordered; `None` where that is not shown.
    order_free: Option<&'static str>,
    /// Whether it is a step of a measurement and none of its own.
    computed: bool,
}

impl From<(&'static str, &'static str)> for Question {
    fn from((service, asked): (&'static str, &'static str)) -> Self {
        Self {
            service,
            asked,
            order_free: None,
            computed: false,
        }
    }
}

/// A question whose service nowhere compares the ids of the objects it is
/// asked about or goes through several in their order, for the reason
/// `because` gives. Its answer is carried over to a revision whose ids order
/// them otherwise. `crates/apps/cli/tests/revisions.rs` finds every use of
/// this and holds it to a check in full of a shuffled file.
pub(crate) fn order_free(
    (service, asked): (&'static str, &'static str),
    because: &'static str,
) -> Question {
    Question {
        service,
        asked,
        order_free: Some(because),
        computed: false,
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
    question: impl Into<Question>,
    content: Option<&dyn MeasuredContent>,
    request: &Q,
    measure: impl FnOnce() -> T,
) -> T
where
    T: Kept,
    Q: Debug + ?Sized,
{
    reuse(
        question.into(),
        content,
        (&request, None),
        (T::clone, T::clone),
        measure,
    )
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
    question: impl Into<Question>,
    content: Option<&dyn MeasuredContent>,
    request: &Q,
    measure: impl FnOnce() -> T,
    answering: impl Fn(T, &Q) -> T,
) -> T
where
    T: Kept,
    Q: Listing,
{
    let unlisted = request.unlisted();
    reuse(
        question.into(),
        content,
        (&unlisted, Some(request.list())),
        // Kept without the list: it is no part of the answer, and an object
        // gone from the model could not be named in another revision.
        (
            |answer: &T| answering(answer.clone(), request),
            |answer: &T| answering(answer.clone(), &unlisted),
        ),
        measure,
    )
}

/// [`kept`] for one of many questions asked past the same `list`: `request`
/// shows all of the question but that.
pub(crate) fn kept_past<T: Kept>(
    question: impl Into<Question>,
    content: Option<&dyn MeasuredContent>,
    (request, list): (&dyn Debug, &[ObjectId]),
    measure: impl FnOnce() -> T,
) -> T {
    reuse(
        question.into(),
        content,
        (request, Some(list)),
        (T::clone, T::clone),
        measure,
    )
}

/// What a computation returns that names no object and holds no text a host
/// is shown: numbers, plan regions, choices ([`kept_computation`]).
///
/// A small answer that is asked for again may have a written form, so that a
/// store in a file keeps it for the next process.
pub trait Nameless: Clone + Send + Sync + 'static {
    /// The answer as bytes; `None` where it has no written form.
    fn to_bytes(&self) -> Option<Vec<u8>> {
        None
    }
    /// The answer [`Self::to_bytes`] wrote; `None` where `bytes` are none.
    fn from_bytes(bytes: &[u8]) -> Option<Self> {
        let _ = bytes;
        None
    }
}

/// A [`Nameless`] value, which no other revision names otherwise.
#[derive(Clone)]
struct Computed<T>(T);

impl<T> Renamed for Computed<T> {
    fn rename(&mut self, _: &mut crate::renamed::Renaming<'_>) {}
}

impl<T: Nameless> Written for Computed<T> {
    fn write(&self, to: &mut Writer) {
        match self.0.to_bytes() {
            Some(bytes) => {
                to.number(bytes.len() as u64);
                to.raw(&bytes);
            }
            None => to.unwritable = true,
        }
    }
    fn read(from: &mut Reader<'_>) -> Option<Self> {
        let count = from.count()?;
        T::from_bytes(from.raw(count)?).map(Self)
    }
}

/// A computation answers from its input alone.
struct Computation(&'static str);

impl MeasuredContent for Computation {
    fn state(&self) -> ContentDigest {
        ContentDigest::of(self.0)
    }
    fn object(&self, _: &ObjectId) -> ContentDigest {
        self.state()
    }
    fn every(&self) -> ContentDigest {
        self.state()
    }
    fn apart(&self, _: &Apart) -> bool {
        false
    }
    fn ask_again(&self, _: Asked<'_>) {}
}

/// What `compute` makes of `input` alone: kept as measurements are, and
/// reused wherever the input is the same to the bit, whatever object, model
/// or rule it came from (#686). A search for a place on a free floor is one:
/// a limit that leaves the floor as it was asks for no other search.
///
/// `input` has to state everything the computation reads, the kernel's and
/// the crate's `version` aside, and `compute` must read nothing else: no
/// geometry set, no request. It returns `None` for a refusal, which is not
/// kept in words: the caller asks again to word it.
///
/// `question` is what it is counted under ([`KeptMeasurements::statistics`]).
pub fn kept_computation<T: Nameless>(
    question: (&'static str, &'static str),
    version: &'static str,
    input: impl FnOnce() -> ContentDigest,
    compute: impl FnOnce() -> Option<T>,
) -> Option<T> {
    if !keeping() {
        return compute();
    }
    let question = Question {
        computed: true,
        ..question.into()
    };
    kept(question, Some(&Computation(version)), &input(), || {
        compute().map(Computed)
    })
    .map(|computed| computed.0)
}

fn reuse<T: Kept>(
    question: Question,
    content: Option<&dyn MeasuredContent>,
    (request, list): (&dyn Debug, Option<&[ObjectId]>),
    (answering, keeping): (impl Fn(&T) -> T, impl FnOnce(&T) -> T),
    measure: impl FnOnce() -> T,
) -> T {
    let measure = || timing::host(question.service, measure);
    let Some(content) = content else {
        // What it reads is unknown to whatever is being recorded.
        note_unknown();
        return measure();
    };
    let Some(store) = CURRENT.with(|current| current.borrow().store.clone()) else {
        return measure();
    };
    let content = Content::new(content, &store);
    let key = {
        let mut hasher = ContentHasher::default();
        hasher.shown(&(question.service, question.asked));
        hasher.digest(content.state());
        let named = content.named();
        hasher.shown(request);
        drop(named);
        hasher.finish()
    };
    let named = list.unwrap_or_default();
    let answers = store.answers(key);
    let (own, others): (Vec<_>, Vec<_>) =
        answers.into_iter().partition(|entry| entry.is_of(&content));
    for entry in own {
        if let Some(answer) = entry.answer.get::<T>()
            && entry.holds(&content, named)
        {
            entry.ask_again(content.of, named);
            store.read(key, &entry);
            store.count(question, |counts| counts.reused += 1);
            return answering(answer);
        }
    }
    for entry in others {
        if let Some((entry, reordered)) =
            entry.renumbered::<T>(&content, question.order_free.is_some())
            && entry.holds(&content, named)
            && let Some(answer) = entry.answer.get::<T>()
        {
            entry.ask_again(content.of, named);
            let answer = answering(answer);
            store.carry::<T>(key, entry, list.is_some());
            store.count(question, |counts| {
                counts.reused += 1;
                counts.carried += 1;
                counts.reordered += u64::from(reordered);
            });
            return answer;
        }
    }
    let (answer, reads) = recorded(measure);
    note_value(reads.as_ref());
    let is_kept = reads.is_some_and(|reads| {
        let answer = keeping(&answer);
        let mut reads = reads.flat();
        if question.computed {
            // It rests on its input. An object it looked at on the way is
            // the caller's, whose next one may bear another id.
            reads = Flat {
                unknown: reads.unknown,
                steps: reads.steps,
                notes: reads.notes,
                ..Flat::default()
            };
        }
        // What was worded on the way and is no part of the answer is not
        // kept: a scene of many obstacles words something about each.
        reads.notes = reads
            .notes
            .map(|notes| notes.of(texts_of(&answer).iter().map(String::as_str)));
        store.keep((key, question, request, list), answer, reads, &content)
    });
    store.count(question, |counts| {
        counts.measured += 1;
        counts.unkept += u64::from(!is_kept);
    });
    answer
}

#[cfg(test)]
mod tests;
