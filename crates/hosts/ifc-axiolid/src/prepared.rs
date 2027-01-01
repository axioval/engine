//! What meshing one object needs of its own model alone, prepared on
//! several threads and kept from one [`super::attach`] to the next (#679).
//!
//! An object's body, its opening's void, or why it has neither reads the
//! records of its own model and nothing else: no other object's body and no
//! other source. So bodies are prepared in any order and merged in the
//! objects' order, as one thread after the other would. What an object's
//! body means among the others (a whole of its parts, a group, an opening a
//! whole's parts are cut by) is decided after every one is prepared.
//!
//! A kept body is reused for a source whose bytes, local origin and wish for
//! exact boundaries are what it was prepared from ([`KeptBodies`]). In a
//! model that changed, a body is reused where the records it was prepared from
//! are the same ([`Records`], #688).

use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use axioval_axiolid::ExactBoundary;
use axioval_engine::{ContentDigest, KeptMeasurements, LocalOrigins, Parallelism};
use axioval_ir::wording::{self, Noted};
use axioval_ir::{ObjectId, SourceId};
use ifc_model::EntityId;
use sha2::{Digest as _, Sha256};

use super::prepared_bytes::{read, written};
use super::records::{Content, Records};
use super::{
    Bodiless, Body, Boundary, Compiler, Extent, Meshed, ModelBytes, NetOptions, Parsed, TOLERANCE,
    Void, applied, authored_faces, enclosure, entity_id, gross_bound, lowered_less, mesh,
    mesh_less, outer_bound, reference_void, stated_box,
};

/// Bodies a host keeps from one [`super::attach`] to the next, so that a
/// check of several models of which one changed meshes what changed in that
/// one alone ([`super::Options::with_kept_bodies`]).
///
/// A clone shares the store. It holds the bodies of the sources of the last
/// `attach` it was handed to and lets the others go, so it takes about the
/// memory their meshes take. It never changes a report: a body is reused
/// only where its source's bytes, or the records it is prepared from, and all
/// it was prepared under are the same.
#[derive(Clone, Default)]
pub struct KeptBodies(Arc<Store>);

#[derive(Default)]
struct Store {
    sources: Mutex<BTreeMap<SourceId, OfSource>>,
    /// How many of the last `attach`'s were reused.
    reused: AtomicUsize,
}

impl std::fmt::Debug for KeptBodies {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("KeptBodies").field(&self.len()).finish()
    }
}

impl KeptBodies {
    /// A store holding nothing.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// How many bodies, voids and reasons for having none it holds.
    #[must_use]
    pub fn len(&self) -> usize {
        self.held().values().map(|source| source.made.len()).sum()
    }

    /// Whether it holds nothing.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// How many the last `attach` it was handed to reused.
    #[must_use]
    pub fn reused(&self) -> usize {
        self.0.reused.load(Ordering::Relaxed)
    }

    fn held(&self) -> std::sync::MutexGuard<'_, BTreeMap<SourceId, OfSource>> {
        // Nothing panics while it is held.
        self.0
            .sources
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

/// All a source's bodies are prepared from beside the program itself: its
/// bytes, the local origin taken out of its placements (by its bits), and
/// whether exact boundaries are built.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Basis {
    bytes: [u8; 32],
    frame: [u64; 2],
    boundaries: bool,
}

struct OfSource {
    from: Basis,
    made: BTreeMap<Wanted, Arc<Made>>,
    /// What was made for the source as it was before it changed, by the
    /// records it was prepared from; let go once this `attach` is through.
    before: HashMap<[u8; 32], Arc<Made>>,
}

/// What was prepared, and how the messages worded doing so are composed;
/// `None` where nobody asked.
struct Made {
    prepared: Prepared,
    notes: Option<Noted>,
    /// The records it was prepared from.
    from: Content,
}

/// What is asked of one object of a source.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Wanted {
    /// The void of an opening.
    Void(EntityId),
    /// The body of a product net of its own openings.
    Body(EntityId),
    /// That body less further openings: those of a whole it is a part of.
    Cut(EntityId, Vec<EntityId>),
    /// The exact boundary of that body, less further openings if any.
    Boundary(EntityId, Vec<EntityId>),
}

/// What an object's own model says of its body.
#[derive(Clone, Debug)]
pub(super) enum Prepared {
    Void(Void),
    /// A body, and how many edges its authored faces leave open where its
    /// mesh is not closed.
    Body(Box<Body>, Option<usize>),
    /// No body: why, and the box its `Box` representation states.
    Bodiless(Bodiless, Option<Extent>),
    /// A body nothing measures.
    Unmeasured(Box<Unmeasured>),
    /// The body less further openings.
    Cut(Box<Meshed>),
    /// The exact boundary, where there is one.
    Boundary(Option<Box<ExactBoundary>>),
}

/// Why a body is unmeasured, and what is known of it all the same.
#[derive(Clone, Debug)]
pub(super) struct Unmeasured {
    pub(super) reason: String,
    /// The boxes it lies within.
    pub(super) bounds: Option<Vec<Extent>>,
    /// The solid it lies within, with the corners of it the body keeps.
    pub(super) enclosure: Option<(Body, Vec<[f64; 3]>)>,
}

/// Prepares what is asked of the objects of `parsed`.
pub(super) struct Preparing<'a> {
    pub(super) backend: &'a Compiler,
    pub(super) parsed: &'a BTreeMap<SourceId, Parsed>,
    pub(super) boundaries: bool,
    pub(super) threads: Parallelism,
    kept: Option<KeptBodies>,
    /// The store with a file the bodies are kept in for the next process.
    file: Option<&'a KeptMeasurements>,
    /// The digest of each source's file, and its records once asked for.
    records: BTreeMap<SourceId, ([u8; 32], OnceLock<Records<'a>>)>,
}

impl Drop for Preparing<'_> {
    /// Lets go what the sources' earlier files had and these have not.
    fn drop(&mut self) {
        if let Some(kept) = &self.kept {
            for source in kept.held().values_mut() {
                source.before = HashMap::new();
            }
        }
    }
}

impl<'a> Preparing<'a> {
    /// Prepares from `parsed`, read from `models` and moved to `origins`,
    /// reusing what `kept` holds of the same.
    pub(super) fn new(
        backend: &'a Compiler,
        parsed: &'a BTreeMap<SourceId, Parsed>,
        boundaries: bool,
        threads: Parallelism,
        (kept, file): (Option<&KeptBodies>, Option<&'a KeptMeasurements>),
        (models, origins): (&ModelBytes, &LocalOrigins),
    ) -> Self {
        let file = file.filter(|store| store.has_file() && program().is_some());
        // What is read from the file is held by its records as well.
        let kept = kept
            .cloned()
            .or_else(|| file.map(|_| KeptBodies::default()));
        let mut records = BTreeMap::new();
        if let Some(kept) = &kept {
            let sources: Vec<(&SourceId, &Vec<u8>)> = models.iter().collect();
            let digests = threads.map_ordered(&sources, |(_, bytes)| Sha256::digest(bytes).into());
            let mut held = kept.held();
            let mut before = std::mem::take(&mut *held);
            kept.0.reused.store(0, Ordering::Relaxed);
            for ((source, _), bytes) in sources.into_iter().zip(digests) {
                records.insert(source.clone(), (bytes, OnceLock::new()));
                let from = Basis {
                    bytes,
                    frame: origins.of(source).metres().map(f64::to_bits),
                    boundaries,
                };
                let was = before.remove(source).filter(|was| {
                    // The frame is taken out of the records themselves.
                    (was.from.frame, was.from.boundaries) == (from.frame, from.boundaries)
                });
                let (made, before) = match was {
                    Some(was) if was.from == from => (was.made, HashMap::new()),
                    Some(was) => {
                        let made = was.made.into_values();
                        let before = made.map(|made| (made.from.shape, made)).collect();
                        (BTreeMap::new(), before)
                    }
                    None => Default::default(),
                };
                let source = source.clone();
                held.insert(source, OfSource { from, made, before });
            }
        }
        Self {
            backend,
            parsed,
            boundaries,
            threads,
            kept,
            file,
            records,
        }
    }

    /// What `wanted` of an object of `source` is prepared from.
    fn content(&self, source: &SourceId, wanted: &Wanted) -> Option<Content> {
        let model = &self.parsed.get(source)?.model;
        let (file, records) = self.records.get(source)?;
        let records = records.get_or_init(|| Records::new(model, *file));
        Some(records.content(wanted))
    }

    /// What is `asked`, in that order. An object whose source is not read,
    /// or whose units do not resolve, is not to be asked about: it is `None`.
    pub(super) fn all(&self, asked: &[(ObjectId, Wanted)]) -> Vec<Option<Prepared>> {
        let Some(kept) = &self.kept else {
            return self
                .threads
                .map_ordered(asked, |(id, wanted)| self.one(id, wanted));
        };
        let known: Vec<Option<Arc<Made>>> = {
            let held = kept.held();
            asked
                .iter()
                .map(|(id, wanted)| held.get(&id.source)?.made.get(wanted).cloned())
                .collect()
        };
        let asked: Vec<_> = asked.iter().zip(known).collect();
        let made = self.threads.map_ordered(&asked, |((id, wanted), known)| {
            // Worded while nobody asked how, and somebody does now.
            let worded = |made: &Made| made.notes.is_some() || !wording::recording();
            let reused = |made: Arc<Made>| {
                if let Some(notes) = &made.notes {
                    notes.renote();
                }
                kept.0.reused.fetch_add(1, Ordering::Relaxed);
                Some(made)
            };
            if let Some(known) = known.as_ref().filter(|known| worded(known)) {
                return reused(known.clone());
            }
            let from = self.content(&id.source, wanted)?;
            let before = {
                let held = kept.held();
                let source = held.get(&id.source);
                source.and_then(|source| source.before.get(&from.shape).cloned())
            };
            // A text naming a record holds where the numbers are the same.
            let before = before.filter(|made| {
                worded(made) && (made.from == from || !names_records(&made.prepared))
            });
            if let Some(made) = before {
                return reused(if made.from == from {
                    made
                } else {
                    Arc::new(Made {
                        prepared: made.prepared.clone(),
                        notes: made.notes.clone(),
                        from,
                    })
                });
            }
            let key = self.file.and_then(|_| self.key(&id.source, &from));
            if let Some((store, key)) = self.file.zip(key) {
                let read = store.prepared(key).and_then(|bytes| {
                    let (prepared, notes) = read(&bytes, id, &from)?;
                    let prepared = self.with_boundary(id, wanted, prepared)?;
                    Some(Made {
                        prepared,
                        notes,
                        from,
                    })
                });
                let read = read.filter(worded);
                store.count_prepared(read.is_some());
                if let Some(made) = read {
                    return reused(Arc::new(made));
                }
            }
            let (prepared, notes) = wording::collected(|| self.one(id, wanted));
            let made = Made {
                prepared: prepared?,
                notes,
                from,
            };
            if let Some((store, key)) = self.file.zip(key)
                && let Some(bytes) = written(&made.prepared, made.notes.as_ref(), id, &from)
            {
                store.keep_prepared(key, &bytes);
            }
            Some(Arc::new(made))
        });
        let mut held = kept.held();
        for (((id, wanted), _), made) in asked.iter().zip(&made) {
            if let (Some(source), Some(made)) = (held.get_mut(&id.source), made) {
                source.made.insert(wanted.clone(), made.clone());
            }
        }
        drop(held);
        made.into_iter()
            .map(|made| made.map(|made| made.prepared.clone()))
            .collect()
    }

    /// What is prepared from `from` goes by in a file: the records, all a
    /// source's bodies are prepared from beside them, and the program.
    fn key(&self, source: &SourceId, from: &Content) -> Option<ContentDigest> {
        let held = self.kept.as_ref()?.held();
        let Basis {
            bytes: _,
            frame,
            boundaries,
        } = held.get(source)?.from;
        Some(ContentDigest::of(&(
            program()?,
            frame,
            boundaries,
            from.shape,
        )))
    }

    /// `prepared` as it was read, with the exact boundary it had: that has no
    /// written form and is built again, without the mesh.
    fn with_boundary(
        &self,
        id: &ObjectId,
        wanted: &Wanted,
        (mut prepared, built): (Prepared, bool),
    ) -> Option<Prepared> {
        if !built {
            return Some(prepared);
        }
        let (entity, openings) = match wanted {
            Wanted::Body(entity) => (*entity, Vec::new()),
            Wanted::Cut(entity, openings) => (*entity, openings.clone()),
            Wanted::Void(_) | Wanted::Boundary(..) => return None,
        };
        let again = self.one(id, &Wanted::Boundary(entity, openings))?;
        let Prepared::Boundary(Some(boundary)) = again else {
            return None;
        };
        let body = match &mut prepared {
            Prepared::Body(body, _) => Some(&mut **body),
            Prepared::Cut(cut) => cut.as_mut().as_mut().ok().and_then(Option::as_mut),
            _ => None,
        };
        body?.boundary = Boundary::Built(boundary);
        Some(prepared)
    }

    fn one(&self, id: &ObjectId, wanted: &Wanted) -> Option<Prepared> {
        let source = self.parsed.get(&id.source)?;
        let units = source.units.as_ref().ok()?;
        Some(match wanted {
            Wanted::Void(entity) => Prepared::Void(self.void(source, units, *entity)),
            Wanted::Body(entity) => self.body(source, units, id, *entity),
            Wanted::Boundary(entity, openings) => Prepared::Boundary(
                lowered_less(
                    self.backend,
                    &source.model,
                    units,
                    &source.linear,
                    *entity,
                    source.net,
                    openings,
                )
                .ok()
                .flatten()
                .and_then(|(graph, root, _)| axioval_axiolid::exact_boundary(&graph, root).ok())
                .map(Box::new),
            ),
            Wanted::Cut(entity, openings) => Prepared::Cut(Box::new(
                mesh_less(
                    self.backend,
                    &source.model,
                    units,
                    &source.linear,
                    *entity,
                    self.boundaries,
                    source.net,
                    openings,
                )
                .and_then(|body| applied(id, body)),
            )),
        })
    }

    fn void(
        &self,
        source: &Parsed,
        units: &ifc_geometry::units::UnitScale,
        opening: EntityId,
    ) -> Void {
        let (model, linear) = (&source.model, &source.linear);
        let net = NetOptions::default();
        match mesh(self.backend, model, units, linear, opening, false, net)? {
            Some(body) => Ok((body.mesh, body.fit)),
            // No `Body`: the void is its `Reference` solid, when that is
            // closed (#473).
            None => reference_void(self.backend, model, units, linear, opening).map_err(|reason| {
                message!(
                    "no body representation, and no closed Reference: {reason}",
                    reason
                )
            }),
        }
    }

    fn body(
        &self,
        source: &Parsed,
        units: &ifc_geometry::units::UnitScale,
        id: &ObjectId,
        entity: EntityId,
    ) -> Prepared {
        let (backend, model, linear, net) =
            (self.backend, &source.model, &source.linear, source.net);
        let meshed = mesh(backend, model, units, linear, entity, self.boundaries, net)
            .and_then(|body| applied(id, body));
        match meshed {
            Ok(Some(body)) => {
                let open = (!axiolid_mesh::audit_mesh(&body.mesh, TOLERANCE)
                    .is_closed_two_manifold())
                .then(|| authored_faces::open_edges(model, entity))
                .flatten()
                .filter(|open| *open > 0);
                Prepared::Body(Box::new(body), open)
            }
            Ok(None) => Prepared::Bodiless(
                Bodiless::of(model, entity),
                // Kept for the whole in case its parts cannot measure it.
                stated_box(model, units, linear, entity),
            ),
            Err(reason) => Prepared::Unmeasured(Box::new(Unmeasured {
                reason,
                bounds: stated_box(model, units, linear, entity)
                    .or_else(|| gross_bound(backend, model, units, linear, entity, net))
                    .map(|bound| vec![bound])
                    .or_else(|| outer_bound::outer_bound(backend, model, units, linear, entity)),
                enclosure: enclosure(backend, model, units, linear, entity, net),
            })),
        }
    }
}

/// Whether `prepared` may name a record of the file: a reason does, and an
/// opening taken as applied is named by its number.
pub(super) fn names_records(prepared: &Prepared) -> bool {
    match prepared {
        Prepared::Void(void) => void.is_err(),
        Prepared::Body(body, _) => !body.applied.is_empty(),
        Prepared::Bodiless(..) | Prepared::Boundary(_) => false,
        Prepared::Unmeasured(_) => true,
        Prepared::Cut(cut) => cut.as_ref().as_ref().map_or(true, |body| {
            body.as_ref().is_some_and(|body| !body.applied.is_empty())
        }),
    }
}

/// `id`'s record, or why there is none to ask about.
pub(super) fn record(id: &ObjectId) -> Result<EntityId, String> {
    entity_id(id).ok_or_else(|| "not a STEP instance id".to_owned())
}

/// What tells this program from another: a body rests on every crate that
/// lowers and meshes, whose versions nothing states at run time. So another
/// build meshes anew. `None` where the program's file cannot be told.
fn program() -> Option<(u64, std::time::SystemTime)> {
    static PROGRAM: OnceLock<Option<(u64, std::time::SystemTime)>> = OnceLock::new();
    *PROGRAM.get_or_init(|| {
        let file = std::fs::metadata(std::env::current_exe().ok()?).ok()?;
        Some((file.len(), file.modified().ok()?))
    })
}
