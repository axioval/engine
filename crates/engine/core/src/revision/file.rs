//! Kept measurements in a file, for the next process (#689, #699).
//!
//! The file is a log. It begins with [`MAGIC`] and the version of the engine
//! that wrote it, and goes on with frames, each with its length and a digest:
//!
//! ```text
//! frame: length u32 | check 16 bytes | writer u64 | kind u8 | payload
//! ```
//!
//! - **An entry never changes**, since its key names the question and
//!   everything the answer rests on. So the file is only appended to, and an
//!   answer is written when it is measured: a check that is stopped keeps what
//!   it paid for.
//! - **Objects, digests, lists and names are written once** by each writer
//!   ([`DEFINED`]) and named by their number after that. The numbers are the
//!   writer's own, so several processes append to one file, and the frames of
//!   two files are those of one.
//! - **Answers are read when they are asked for** ([`ANSWER`], [`PACKED`]): opening the file
//!   reads what is defined and of each answer its key alone.
//! - **What does not check is not there.** A torn end is cut off, an answer whose
//!   digest does not match is measured again, and of a writer whose definitions
//!   are damaged nothing after them is read.
//!
//! Past its limit the file is written anew when it is closed, without what was
//! read longest ago.
//!
//! The digests find damage, not forgery. The file holds shapes and distances
//! of the model, which is as confidential as the model is.

use std::collections::{HashMap, HashSet};
use std::fs::{File, OpenOptions};
use std::io::{self, BufReader, Read as _, Seek as _, SeekFrom, Write as _};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use axioval_ir::ObjectId;
use axioval_ir::renumbering::Identities;
use flate2::Compression;
use flate2::read::DeflateDecoder;
use flate2::write::DeflateEncoder;
use sha2::{Digest as _, Sha256};

use super::{Boxed, ContentDigest, Entry, Noted, Refusal, Region};
use crate::written::{Reader, Writer, Written, lasting};

const MAGIC: &[u8; 16] = b"axioval-kept-2\r\n";

/// The engine whose answers a file holds: another may measure otherwise.
const ENGINE: &str = env!("CARGO_PKG_VERSION");

/// Objects, digests, lists and names, numbered as they come.
const DEFINED: u8 = 1;
/// An answer: its key, what it rests on, and itself.
const ANSWER: u8 = 2;
/// The same, all after its key deflated.
const PACKED: u8 = 3;
/// What an adapter prepared, under a key of its own: it knows what the bytes
/// rest on, and the file only holds them to their digest.
const PREPARED: u8 = 4;
/// The same, all after its key deflated.
const PACKED_PREPARED: u8 = 5;

/// From how many bytes on an answer is deflated: the edges of a building's
/// guards take 25 MB and one in twenty of that, a distance is not worth the
/// time.
const LARGE: usize = 2048;

/// The bytes of a frame before its payload.
const HEAD: usize = 4 + CHECK + 8 + 1;
const CHECK: usize = 16;

/// How much is gathered before it is written.
const GATHERED: usize = 1 << 18;

/// The largest frame read: a damaged length must not ask for all memory.
const MOST: u32 = 1 << 30;

type Key = [u8; 32];
const KEY: i64 = 32;

fn check(writer: u64, kind: u8, payload: &[u8]) -> [u8; CHECK] {
    let mut hasher = Sha256::new();
    hasher.update(writer.to_le_bytes());
    hasher.update([kind]);
    hasher.update(payload);
    let digest: [u8; 32] = hasher.finalize().into();
    std::array::from_fn(|at| digest[at])
}

/// An answer as bytes, with the objects it names by number.
#[derive(Clone)]
pub(super) struct Bytes {
    pub(super) answer: Arc<[u8]>,
    pub(super) objects: Arc<[Arc<ObjectId>]>,
}

/// What one process defined.
#[derive(Default)]
struct Defined {
    objects: Vec<Arc<ObjectId>>,
    digests: Vec<ContentDigest>,
    lists: Vec<Arc<[Arc<ObjectId>]>>,
    names: Vec<Arc<Identities>>,
    texts: Vec<Arc<str>>,
    /// Something of it is damaged: nothing after it can be told.
    broken: bool,
}

/// The names of the revisions in a file, each once whoever wrote them, by
/// their digest.
type AllNames = HashMap<ContentDigest, Arc<Identities>, foldhash::fast::FixedState>;

/// Where an answer stands.
#[derive(Clone, Copy)]
struct Place {
    at: u64,
    length: u32,
    writer: u64,
}

/// What this process defined, by its number.
#[derive(Default)]
struct Defining {
    objects: HashMap<ObjectId, u64>,
    digests: HashMap<ContentDigest, u64>,
    lists: HashMap<Arc<[Arc<ObjectId>]>, u64>,
    names: Vec<Arc<Identities>>,
    texts: HashMap<Arc<str>, u64>,
    /// The definitions not written yet.
    new: Writer,
}

pub(super) struct KeptFile {
    path: PathBuf,
    file: File,
    limit: u64,
    /// This process among those that wrote.
    writer: u64,
    /// The answers not read yet, by their key.
    answers: HashMap<Key, Vec<Place>, foldhash::fast::FixedState>,
    /// Where what an adapter prepared stands, the last written under a key.
    prepared: HashMap<Key, Place, foldhash::fast::FixedState>,
    defined: HashMap<u64, Defined>,
    names: AllNames,
    defining: Defining,
    /// Frames not written yet.
    gathered: Vec<u8>,
    /// The keys read or written since it was opened.
    touched: HashSet<Key, foldhash::fast::FixedState>,
    /// Why nothing more is written.
    failed: Option<io::Error>,
}

/// An answer of the file, with the entry it is read into.
pub(super) struct Found {
    pub(super) entry: Entry,
}

impl KeptFile {
    /// Opens the file at `path`, or makes one: past `limit` bytes it is written
    /// anew when it is closed.
    pub(super) fn open(path: &Path, limit: u64) -> io::Result<Self> {
        let mut file = OpenOptions::new()
            .read(true)
            .append(true)
            .create(true)
            .open(path)?;
        file.lock()?;
        let opened = Self::begin(&mut file).and_then(|()| {
            let mut opened = Self::of(path, file.try_clone()?, limit);
            let sound = opened.scan()?;
            if sound < opened.file.metadata()?.len() {
                // What a stopped process left half written.
                opened.file.set_len(sound)?;
            }
            Ok(opened)
        });
        file.unlock()?;
        opened
    }

    /// Writes the beginning of an empty file, or of one another version wrote.
    /// A file that is none of the kind is refused and left as it is.
    fn begin(file: &mut File) -> io::Result<()> {
        let mut head = Vec::new();
        file.seek(SeekFrom::Start(0))?;
        io::Read::by_ref(file)
            .take((MAGIC.len() + 1 + ENGINE.len()) as u64)
            .read_to_end(&mut head)?;
        if head == beginning() {
            return Ok(());
        }
        // A shorter one is a beginning a stopped process left half written.
        let magic = &MAGIC[..head.len().min(MAGIC.len())];
        if !head.starts_with(magic) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "it holds no kept measurements",
            ));
        }
        file.set_len(0)?;
        file.write_all(&beginning())
    }

    /// Reads what is defined and where each answer stands, and tells up to
    /// where the file is sound.
    fn scan(&mut self) -> io::Result<u64> {
        let length = self.file.metadata()?.len();
        let mut from = BufReader::with_capacity(1 << 20, self.file.try_clone()?);
        let mut at = beginning().len() as u64;
        from.seek(SeekFrom::Start(at))?;
        while length - at >= HEAD as u64 {
            let mut head = [0; HEAD];
            from.read_exact(&mut head)?;
            let Some(frame) = Head::read(&head) else {
                break;
            };
            let next = at + HEAD as u64 + u64::from(frame.length);
            if next > length {
                break;
            }
            match frame.kind {
                DEFINED => {
                    let mut payload = vec![0; frame.length as usize];
                    from.read_exact(&mut payload)?;
                    let sound = check(frame.writer, frame.kind, &payload) == frame.check;
                    let defined = self.defined.entry(frame.writer).or_default();
                    defined.broken |= !sound || defined.read(&payload, &mut self.names).is_none();
                }
                ANSWER | PACKED if frame.length as usize >= size_of::<Key>() => {
                    let mut key = Key::default();
                    from.read_exact(&mut key)?;
                    from.seek_relative(i64::from(frame.length) - KEY)?;
                    if !self.defined.get(&frame.writer).is_none_or(|by| by.broken) {
                        self.answers.entry(key).or_default().push(Place {
                            at,
                            length: frame.length,
                            writer: frame.writer,
                        });
                    }
                }
                PREPARED | PACKED_PREPARED if frame.length as usize >= size_of::<Key>() => {
                    let mut key = Key::default();
                    from.read_exact(&mut key)?;
                    from.seek_relative(i64::from(frame.length) - KEY)?;
                    let place = Place {
                        at,
                        length: frame.length,
                        writer: frame.writer,
                    };
                    self.prepared.insert(key, place);
                }
                // Of no kind known: its length may be as wrong.
                _ => break,
            }
            at = next;
        }
        Ok(at)
    }

    /// Takes over the answers of the file at `other`, which is left as it is,
    /// but those that rest on the same as one this file has.
    pub(super) fn absorb(&mut self, other: &Path) -> io::Result<usize> {
        let mut from = Self::reading(other)?;
        from.scan()?;
        self.write();
        let mut own = Self::reading(&self.path)?;
        own.scan()?;
        let unnamed = Arc::default();
        let mut places: Vec<(Key, Place)> = from
            .answers
            .iter()
            .flat_map(|(key, places)| places.iter().map(|place| (*key, *place)))
            .collect();
        places.sort_unstable_by_key(|(_, place)| place.at);
        let mut known: HashMap<Key, Vec<Entry>> = HashMap::new();
        let mut taken = 0;
        for (key, place) in places {
            let Some(Found { entry }) = from.read(place, &unnamed) else {
                continue;
            };
            let known = known.entry(key).or_insert_with(|| {
                let held = own.take(ContentDigest(key), &unnamed).into_iter();
                held.map(|found| found.entry).collect()
            });
            if known.iter().any(|held| held.rests_on_the_same(&entry)) {
                continue;
            }
            if let Some(written) = entry.answer.written() {
                self.append(ContentDigest(key), &entry, &written);
                known.push(entry);
                taken += 1;
            }
        }
        let mut prepared: Vec<(Key, Place)> = from
            .prepared
            .iter()
            .filter(|(key, _)| !own.prepared.contains_key(*key))
            .map(|(key, place)| (*key, *place))
            .collect();
        prepared.sort_unstable_by_key(|(_, place)| place.at);
        for (key, place) in prepared {
            if let Some(bytes) = from.frame_at(place).and_then(Frame::prepared) {
                self.append_prepared(ContentDigest(key), &bytes);
            }
        }
        self.write();
        Ok(taken)
    }

    /// The file at `path` to be read alone.
    fn reading(path: &Path) -> io::Result<Self> {
        let mut file = File::open(path)?;
        let mut head = vec![0; beginning().len()];
        if file.read_exact(&mut head).is_err() || head != beginning() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "it holds no measurements this version keeps",
            ));
        }
        Ok(Self::of(path, file, u64::MAX))
    }

    fn of(path: &Path, file: File, limit: u64) -> Self {
        Self {
            path: path.to_owned(),
            file,
            limit,
            writer: new_writer(),
            answers: HashMap::default(),
            prepared: HashMap::default(),
            defined: HashMap::new(),
            names: AllNames::default(),
            defining: Defining::default(),
            gathered: Vec::new(),
            touched: HashSet::default(),
            failed: None,
        }
    }

    /// How many answers were not read yet.
    pub(super) fn waiting(&self) -> usize {
        self.answers.values().map(Vec::len).sum()
    }

    /// The names of the objects of each revision an answer was measured of.
    pub(super) fn names(&self) -> impl Iterator<Item = &Arc<Identities>> {
        self.names.values()
    }

    /// The answers under `key`, the one written last first, each once: from
    /// here on they are the store's.
    pub(super) fn take(&mut self, key: ContentDigest, unnamed: &Arc<Identities>) -> Vec<Found> {
        let Some(places) = self.answers.remove(&key.0) else {
            return Vec::new();
        };
        self.touched.insert(key.0);
        let places = places.into_iter().rev();
        places
            .filter_map(|place| self.read(place, unnamed))
            .collect()
    }

    fn read(&mut self, place: Place, unnamed: &Arc<Identities>) -> Option<Found> {
        let frame = self.frame_at(place)?;
        let after = frame.sound()?;
        let defined = self.defined.get(&place.writer)?;
        let entry = if frame.head.kind == PACKED {
            decode(&inflated(after)?, defined, unnamed)
        } else {
            decode(after, defined, unnamed)
        };
        entry.map(|entry| Found { entry })
    }

    /// The frame at `place`, not held to its digest yet.
    fn frame_at(&mut self, place: Place) -> Option<Frame> {
        let mut head = [0; HEAD];
        self.file.seek(SeekFrom::Start(place.at)).ok()?;
        self.file.read_exact(&mut head).ok()?;
        let mut payload = vec![0; place.length as usize];
        self.file.read_exact(&mut payload).ok()?;
        Some(Frame {
            head: Head::read(&head)?,
            payload,
        })
    }

    /// What was prepared under `key`, as its frame: to be unpacked when the
    /// file is free for others again.
    pub(super) fn prepared(&mut self, key: ContentDigest) -> Option<Frame> {
        let place = *self.prepared.get(&key.0)?;
        self.touched.insert(key.0);
        self.frame_at(place)
    }

    /// Writes what was prepared under `key`.
    pub(super) fn append_prepared(&mut self, key: ContentDigest, bytes: &[u8]) {
        self.touched.insert(key.0);
        if self.failed.is_some() {
            return;
        }
        let payload = [&key.0, bytes].concat();
        match deflated(&payload) {
            Some(packed) => self.frame(PACKED_PREPARED, &packed),
            None => self.frame(PREPARED, &payload),
        }
        if self.gathered.len() >= GATHERED {
            self.write();
        }
    }

    /// Writes `entry` under `key`, its answer as `written`.
    pub(super) fn append(&mut self, key: ContentDigest, entry: &Entry, written: &Bytes) {
        self.touched.insert(key.0);
        if self.failed.is_some() {
            return;
        }
        let payload = self.defining.encode(key, entry, written, &mut self.names);
        let new = std::mem::take(&mut self.defining.new.bytes);
        if !new.is_empty() {
            self.frame(DEFINED, &new);
        }
        match deflated(&payload) {
            Some(packed) => self.frame(PACKED, &packed),
            None => self.frame(ANSWER, &payload),
        }
        if self.gathered.len() >= GATHERED {
            self.write();
        }
    }

    fn frame(&mut self, kind: u8, payload: &[u8]) {
        let Ok(length) = u32::try_from(payload.len()) else {
            return;
        };
        self.gathered.extend(length.to_le_bytes());
        self.gathered.extend(check(self.writer, kind, payload));
        self.gathered.extend(self.writer.to_le_bytes());
        self.gathered.push(kind);
        self.gathered.extend(payload);
    }

    /// Appends what is gathered, whole frames at a time.
    fn write(&mut self) {
        if self.gathered.is_empty() || self.failed.is_some() {
            return;
        }
        let gathered = std::mem::take(&mut self.gathered);
        let written = self.file.lock().and_then(|()| {
            let before = self.file.metadata().map(|file| file.len());
            let written = self.file.write_all(&gathered);
            if let (Err(_), Ok(before)) = (&written, before) {
                // Nothing half written is left for others to append to.
                let _ = self.file.set_len(before);
            }
            self.file.unlock().and(written)
        });
        self.failed = written.err();
    }

    /// Writes what is left, and the file anew where it is past its limit.
    pub(super) fn close(&mut self) -> io::Result<()> {
        self.write();
        if let Some(failed) = &self.failed {
            return Err(io::Error::new(failed.kind(), failed.to_string()));
        }
        if self.file.metadata()?.len() > self.limit {
            self.shorten()?;
        }
        Ok(())
    }

    /// Writes the file anew: what was read or written last, up to three
    /// quarters of the limit.
    fn shorten(&mut self) -> io::Result<()> {
        self.file.lock()?;
        let shortened = self.shortened();
        self.file.unlock()?;
        shortened
    }

    fn shortened(&mut self) -> io::Result<()> {
        // As the file stands, with what others appended.
        let mut all = Self::reading(&self.path)?;
        all.scan()?;
        let mut places: Vec<(bool, Key, Place)> = all
            .answers
            .iter()
            .flat_map(|(key, places)| places.iter().map(|place| (*key, *place)))
            .chain(all.prepared.iter().map(|(key, place)| (*key, *place)))
            .map(|(key, place)| (self.touched.contains(&key), key, place))
            .collect();
        // Those read or written last are kept first, the newest before all.
        places.sort_unstable_by_key(|(touched, _, place)| std::cmp::Reverse((*touched, place.at)));
        // What the answers name takes room beside them, in about the share it
        // had.
        let length = all.file.metadata()?.len().max(1);
        let answers: u64 = places
            .iter()
            .map(|(_, _, place)| HEAD as u64 + u64::from(place.length))
            .sum();
        let room = u128::from(self.limit / 4 * 3) * u128::from(answers) / u128::from(length);
        let (mut kept, mut size) = (Vec::new(), 0);
        for (_, key, place) in places {
            size += HEAD as u128 + u128::from(place.length);
            if size > room {
                break;
            }
            kept.push((key, place));
        }
        // In the order they had, the oldest first.
        kept.reverse();
        let anew = self
            .path
            .with_extension(format!("{:016x}.part", self.writer));
        let unnamed = Arc::default();
        let written = (|| {
            let mut to = Self::open(&anew, u64::MAX)?;
            for (key, place) in kept {
                if all.prepared.get(&key).is_some_and(|of| of.at == place.at) {
                    if let Some(bytes) = all.frame_at(place).and_then(Frame::prepared) {
                        to.append_prepared(ContentDigest(key), &bytes);
                    }
                } else if let Some(Found { entry }) = all.read(place, &unnamed)
                    && let Some(written) = entry.answer.written()
                {
                    to.append(ContentDigest(key), &entry, &written);
                }
            }
            to.close()?;
            to.file.sync_all()?;
            std::fs::rename(&anew, &self.path)
        })();
        if written.is_err() {
            let _ = std::fs::remove_file(&anew);
        }
        written
    }
}

/// An answer's `payload` with all after its key deflated; `None` where that is
/// not worth it.
fn deflated(payload: &[u8]) -> Option<Vec<u8>> {
    if payload.len() < LARGE {
        return None;
    }
    let (key, after) = payload.split_at_checked(size_of::<Key>())?;
    let mut to = DeflateEncoder::new(key.to_vec(), Compression::fast());
    to.write_all(after).ok()?;
    let packed = to.finish().ok()?;
    (packed.len() < payload.len()).then_some(packed)
}

fn inflated(packed: &[u8]) -> Option<Vec<u8>> {
    let mut after = Vec::new();
    DeflateDecoder::new(packed)
        .take(u64::from(MOST))
        .read_to_end(&mut after)
        .ok()?;
    Some(after)
}

fn beginning() -> Vec<u8> {
    let mut head = MAGIC.to_vec();
    head.push(u8::try_from(ENGINE.len()).unwrap_or(u8::MAX));
    head.extend(ENGINE.as_bytes());
    head
}

/// A number no other process has: the hasher's keys are random.
fn new_writer() -> u64 {
    use std::hash::{BuildHasher as _, RandomState};
    RandomState::new().hash_one((std::process::id(), std::time::SystemTime::now()))
}

struct Head {
    length: u32,
    check: [u8; CHECK],
    writer: u64,
    kind: u8,
}

/// A frame as it was read.
pub(super) struct Frame {
    head: Head,
    payload: Vec<u8>,
}

impl Frame {
    /// Its payload after the key, where it is as it was written.
    fn sound(&self) -> Option<&[u8]> {
        let Head {
            writer,
            kind,
            check: held,
            ..
        } = &self.head;
        (check(*writer, *kind, &self.payload) == *held)
            .then(|| self.payload.get(size_of::<Key>()..))
            .flatten()
    }

    /// What an adapter prepared.
    pub(super) fn prepared(self) -> Option<Vec<u8>> {
        let after = self.sound()?;
        match self.head.kind {
            PREPARED => Some(after.to_vec()),
            PACKED_PREPARED => inflated(after),
            _ => None,
        }
    }
}

impl Head {
    fn read(bytes: &[u8]) -> Option<Self> {
        let (length, rest) = bytes.split_first_chunk::<4>()?;
        let (check, rest) = rest.split_first_chunk::<CHECK>()?;
        let (writer, rest) = rest.split_first_chunk::<8>()?;
        let length = u32::from_le_bytes(*length);
        (length <= MOST).then_some(Self {
            length,
            check: *check,
            writer: u64::from_le_bytes(*writer),
            kind: *rest.first()?,
        })
    }
}

const OBJECT: u8 = 0;
const DIGEST: u8 = 1;
const LIST: u8 = 2;
const NAMES: u8 = 3;
/// Names another process wrote, by their digest.
const KNOWN_NAMES: u8 = 4;
/// A request in words.
const TEXT: u8 = 5;

impl Defining {
    fn object(&mut self, object: &ObjectId) -> u64 {
        if let Some(number) = self.objects.get(object) {
            return *number;
        }
        let number = self.objects.len() as u64;
        self.objects.insert(object.clone(), number);
        self.new.raw(&[OBJECT]);
        self.new.text(&object.source.system);
        self.new.text(&object.source.document);
        self.new.text(&object.local_id);
        number
    }

    fn digest(&mut self, digest: ContentDigest) -> u64 {
        if let Some(number) = self.digests.get(&digest) {
            return *number;
        }
        let number = self.digests.len() as u64;
        self.digests.insert(digest, number);
        self.new.raw(&[DIGEST]);
        self.new.raw(&digest.0);
        number
    }

    fn list(&mut self, list: &Arc<[Arc<ObjectId>]>) -> u64 {
        if let Some(number) = self.lists.get(list) {
            return *number;
        }
        let objects: Vec<u64> = list.iter().map(|object| self.object(object)).collect();
        let number = self.lists.len() as u64;
        self.lists.insert(Arc::clone(list), number);
        self.new.raw(&[LIST]);
        self.new.number(objects.len() as u64);
        for object in objects {
            self.new.number(object);
        }
        number
    }

    fn text(&mut self, text: &Arc<str>) -> u64 {
        if let Some(number) = self.texts.get(text) {
            return *number;
        }
        let number = self.texts.len() as u64;
        self.texts.insert(Arc::clone(text), number);
        self.new.raw(&[TEXT]);
        self.new.text(text);
        number
    }

    /// The number of `names`, one more than their place; none for a source
    /// whose ids last.
    fn names(&mut self, names: &Arc<Identities>, all: &mut AllNames) -> u64 {
        if names.is_empty() {
            return 0;
        }
        if let Some(at) = self.names.iter().position(|held| Arc::ptr_eq(held, names)) {
            return at as u64 + 1;
        }
        self.names.push(Arc::clone(names));
        let told = names.told();
        let digest = digest_of(names);
        if all.contains_key(&digest) {
            self.new.raw(&[KNOWN_NAMES]);
            self.new.raw(&digest.0);
            return self.names.len() as u64;
        }
        all.insert(digest, Arc::clone(names));
        let told: Vec<(u64, Option<&str>)> = told
            .into_iter()
            .map(|(object, name)| (self.object(object), name))
            .collect();
        self.new.raw(&[NAMES]);
        self.new.number(told.len() as u64);
        for (object, name) in told {
            self.new.number(object);
            self.new.text(name.unwrap_or_default());
        }
        let renamed: Vec<_> = names.renamed_sources().collect();
        self.new.number(renamed.len() as u64);
        for (source, first) in renamed {
            source.write(&mut self.new);
            first.write(&mut self.new);
        }
        self.names.len() as u64
    }

    /// `entry` as the payload of a frame; what it is the first to name is
    /// left in [`Self::new`].
    fn encode(
        &mut self,
        key: ContentDigest,
        entry: &Entry,
        written: &Bytes,
        all: &mut AllNames,
    ) -> Vec<u8> {
        let mut to = Writer::default();
        to.raw(&key.0);
        to.text(entry.question.0);
        to.text(entry.question.1);
        to.number(self.text(&entry.request));
        to.number(entry.admitted);
        match entry.refused {
            None => to.number(0),
            Some(None) => to.number(1),
            Some(Some(limit)) => {
                to.number(2);
                to.number(limit);
            }
        }
        to.number(self.names(&entry.identities, all));
        to.number(self.list(&entry.list));
        let region = |to: &mut Writer, (low, high, plan): &Region| {
            for bound in low.iter().chain(high) {
                to.raw(&bound.to_le_bytes());
            }
            to.raw(&[u8::from(*plan)]);
        };
        let regions = |to: &mut Writer, regions: &[Region]| {
            to.number(regions.len() as u64);
            for one in regions {
                region(to, one);
            }
        };
        regions(&mut to, &entry.listed);
        let searched: Vec<Region> = entry
            .searched
            .iter()
            .map(|((low, high), plan)| (low.map(f64::to_bits), high.map(f64::to_bits), *plan))
            .collect();
        regions(&mut to, &searched);
        regions(&mut to, &entry.within);
        to.number(entry.objects.len() as u64);
        for (object, digest) in &entry.objects {
            to.number(self.object(object));
            to.number(self.digest(*digest));
        }
        to.number(entry.apart.len() as u64);
        for (of, objects) in &entry.apart {
            region(&mut to, of);
            to.number(objects.len() as u64);
            for object in objects {
                to.number(self.object(object));
            }
        }
        to.number(entry.aspects.len() as u64);
        for (aspect, digest) in &entry.aspects {
            to.text(aspect);
            to.number(self.digest(*digest));
        }
        to.number(entry.every.map_or(0, |digest| self.digest(digest) + 1));
        to.raw(&[u8::from(entry.registered)]);
        let notes = entry.notes.as_ref().map(serde_json::to_string);
        // Without them it is measured again for a host asking how its
        // messages are composed.
        to.text(&notes.and_then(Result::ok).unwrap_or_default());
        to.number(entry.asked.len() as u64);
        for object in &entry.asked {
            to.number(self.object(object));
        }
        to.number(written.objects.len() as u64);
        for object in written.objects.iter() {
            to.number(self.object(object));
        }
        to.raw(&written.answer);
        to.bytes
    }
}

impl Defined {
    /// Adds what `payload` defines.
    fn read(&mut self, payload: &[u8], all: &mut AllNames) -> Option<()> {
        let mut from = Reader::new(payload, &[]);
        while !from.is_done() {
            match *from.raw(1)?.first()? {
                OBJECT => {
                    let source = axioval_ir::SourceId::new(from.text()?, from.text()?).ok()?;
                    let object = ObjectId::new(source, from.text()?).ok()?;
                    self.objects.push(Arc::new(object));
                }
                DIGEST => {
                    let digest = from.raw(32)?.try_into().ok()?;
                    self.digests.push(ContentDigest(digest));
                }
                LIST => {
                    let count = from.count()?;
                    let list = (0..count)
                        .map(|_| self.object(&mut from))
                        .collect::<Option<_>>()?;
                    self.lists.push(list);
                }
                NAMES => {
                    let count = from.count()?;
                    let mut one = |_| {
                        let object = (*self.object(&mut from)?).clone();
                        let name = from.text()?;
                        Some((object, (!name.is_empty()).then(|| name.to_owned())))
                    };
                    let told: Vec<_> = (0..count).map(&mut one).collect::<Option<_>>()?;
                    let mut names = Identities::new(told);
                    for _ in 0..from.count()? {
                        let source = Written::read(&mut from)?;
                        names = names.with_source_known_as(source, Written::read(&mut from)?);
                    }
                    let digest = digest_of(&names);
                    let names = all.entry(digest).or_insert_with(|| Arc::new(names));
                    self.names.push(Arc::clone(names));
                }
                TEXT => self.texts.push(from.text()?.into()),
                KNOWN_NAMES => {
                    let digest = ContentDigest(from.raw(32)?.try_into().ok()?);
                    self.names.push(Arc::clone(all.get(&digest)?));
                }
                _ => return None,
            }
        }
        Some(())
    }

    fn object(&self, from: &mut Reader<'_>) -> Option<Arc<ObjectId>> {
        held(&self.objects, from.number()?).cloned()
    }

    fn objects(&self, from: &mut Reader<'_>) -> Option<Vec<Arc<ObjectId>>> {
        let count = from.count()?;
        (0..count).map(|_| self.object(from)).collect()
    }

    fn digest(&self, from: &mut Reader<'_>) -> Option<ContentDigest> {
        held(&self.digests, from.number()?).copied()
    }
}

/// What tells the names of two revisions apart.
fn digest_of(names: &Identities) -> ContentDigest {
    let renamed: Vec<_> = names.renamed_sources().collect();
    ContentDigest::of(&(names.told(), renamed))
}

fn held<T>(all: &[T], number: u64) -> Option<&T> {
    all.get(usize::try_from(number).ok()?)
}

fn region(from: &mut Reader<'_>) -> Option<Region> {
    let mut corner = || {
        let mut corner = [0_u64; 3];
        for bound in &mut corner {
            *bound = u64::from_le_bytes(from.raw(8)?.try_into().ok()?);
        }
        Some(corner)
    };
    let (low, high) = (corner()?, corner()?);
    Some((low, high, from.raw(1)? == [1]))
}

fn regions(from: &mut Reader<'_>) -> Option<Vec<Region>> {
    let count = from.count()?;
    (0..count).map(|_| region(from)).collect()
}

/// The entry `payload` holds after its key, as [`Defining::encode`] writes it.
fn decode(payload: &[u8], defined: &Defined, unnamed: &Arc<Identities>) -> Option<Entry> {
    let mut reader = Reader::new(payload, &[]);
    let from = &mut reader;
    let question = (lasting(from.text()?), lasting(from.text()?));
    let request = Arc::clone(held(&defined.texts, from.number()?)?);
    let admitted = from.number()?;
    let refused: Refusal = match from.number()? {
        0 => None,
        1 => Some(None),
        2 => Some(Some(from.number()?)),
        _ => return None,
    };
    let identities = match from.number()? {
        0 => Arc::clone(unnamed),
        number => Arc::clone(held(&defined.names, number - 1)?),
    };
    let list = Arc::clone(held(&defined.lists, from.number()?)?);
    let listed = regions(from)?;
    let searched: Vec<Boxed> = regions(from)?
        .into_iter()
        .map(|(low, high, plan)| ((low.map(f64::from_bits), high.map(f64::from_bits)), plan))
        .collect();
    let within = regions(from)?;
    let count = from.count()?;
    let objects = (0..count)
        .map(|_| Some((defined.object(from)?, defined.digest(from)?)))
        .collect::<Option<Vec<_>>>()?;
    let count = from.count()?;
    let apart = (0..count)
        .map(|_| Some((region(from)?, defined.objects(from)?)))
        .collect::<Option<Vec<_>>>()?;
    let count = from.count()?;
    let aspects = (0..count)
        .map(|_| Some((lasting(from.text()?), defined.digest(from)?)))
        .collect::<Option<Vec<_>>>()?;
    let every = match from.number()? {
        0 => None,
        number => Some(*held(&defined.digests, number - 1)?),
    };
    let registered = from.raw(1)? == [1];
    let notes: Option<Noted> = match from.text()? {
        "" => None,
        notes => Some(serde_json::from_str(notes).ok()?),
    };
    let asked = defined.objects(from)?;
    let named = defined.objects(from)?;
    Some(Entry {
        question,
        request,
        answer: super::Answer::written_as(Bytes {
            answer: from.rest().into(),
            objects: named.into(),
        }),
        list,
        listed,
        searched,
        objects,
        apart,
        within,
        aspects,
        every,
        registered,
        notes,
        identities,
        asked,
        admitted,
        refused,
        read: std::sync::Mutex::new(0),
        answered: std::sync::atomic::AtomicU64::new(0),
    })
}
