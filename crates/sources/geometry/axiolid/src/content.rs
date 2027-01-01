//! What a geometry set holds of each object, digested (#409): a run that
//! keeps measurements for the next revision of its model
//! ([`axioval_engine::KeptMeasurements`]) reuses one only where every
//! object it read has the digest it had.
//!
//! The digest is over everything the set holds for the object's id, taken
//! apart field by field: a fact added to the set later does not compile
//! until it is digested here.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock, PoisonError};

use axiolid_brep::ExactBRep;
use axiolid_mesh::TriMesh;
use axioval_engine::{Apart, Asked, Boxed, ContentDigest, ContentHasher};
use axioval_ir::renumbering::{Named, naming};
use axioval_ir::{ObjectId, SourceId};

use crate::derivations::KERNELS;
use crate::exact_boundary::ExactBody;
use crate::geometry::{AxiolidGeometry, Composition, Enclosure, Extent, GeometryData, extent_gap};

/// The digests taken of a set so far, shared by its clones and dropped
/// when it changes.
#[derive(Debug, Default)]
pub(crate) struct Contents {
    objects: Mutex<HashMap<ObjectId, Known>>,
    every: OnceLock<ContentDigest>,
    /// Each meshed object with the box its body lies in, `None` where
    /// nothing bounds it, in [`AxiolidGeometry::objects`]' order.
    boxes: OnceLock<Vec<(ObjectId, Option<Extent>)>>,
}

/// What a host declared to a service beside its geometry, and its digest,
/// taken once and again after any change.
#[derive(Clone, Debug, Default)]
pub(crate) struct Declared<T> {
    value: T,
    digest: OnceLock<ContentDigest>,
}

impl<T: std::fmt::Debug> Declared<T> {
    /// The digest of the declarations as they show themselves, by a derived
    /// [`Debug`](std::fmt::Debug) form ([`ContentHasher::shown`]).
    pub(crate) fn digest(&self) -> ContentDigest {
        *self.digest.get_or_init(|| ContentDigest::of(&self.value))
    }
}

impl<T> Declared<T>
where
    for<'a> &'a T: IntoIterator<Item: std::fmt::Debug>,
{
    /// The digest of the declarations whatever order their objects have: for
    /// a map or set only ever looked up by object, never gone through, so
    /// that ids ordered anew by an export leave it as it is (#566).
    pub(crate) fn digest_looked_up(&self) -> ContentDigest {
        *self.digest.get_or_init(|| unordered(&self.value))
    }
}

impl<T> Declared<T> {
    /// The digest `take` takes of the declarations, taken once: a service
    /// asks for its declarations' digest in one way only.
    pub(crate) fn digest_by(&self, take: impl FnOnce(&T) -> ContentDigest) -> ContentDigest {
        *self.digest.get_or_init(|| take(&self.value))
    }
}

/// The digest of `items` whatever order they come in.
pub(crate) fn unordered(items: impl IntoIterator<Item: std::fmt::Debug>) -> ContentDigest {
    let mut each: Vec<ContentDigest> = items
        .into_iter()
        .map(|item| ContentDigest::of(&item))
        .collect();
    each.sort_unstable();
    ContentDigest::of(&each)
}

impl<T> std::ops::Deref for Declared<T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.value
    }
}

impl<T> std::ops::DerefMut for Declared<T> {
    fn deref_mut(&mut self) -> &mut T {
        self.digest = OnceLock::new();
        &mut self.value
    }
}

/// What is known of one object of a set.
#[derive(Clone, Copy, Debug)]
struct Known {
    digest: ContentDigest,
    /// Its measured body's extent grown by its deviation, where it surely
    /// occupies that and nothing else ([`AxiolidGeometry::occupied`]).
    occupied: Option<Extent>,
}

fn mesh(hasher: &mut ContentHasher, mesh: &TriMesh) {
    let TriMesh {
        positions,
        indices,
        normals,
        attributes,
    } = mesh;
    hasher.floats(positions.iter().flat_map(|p| [p.x, p.y, p.z]));
    hasher.indices(indices.iter().copied());
    hasher.shown(normals);
    hasher.shown(attributes);
}

/// An exact solid through its accessors: it keeps some of itself in hash
/// maps, which show in an order of their own.
fn solid(hasher: &mut ContentHasher, solid: &ExactBRep) {
    let topology = solid.topology();
    hasher.shown(topology);
    hasher.shown(solid.curves3());
    hasher.shown(solid.curves2());
    hasher.shown(solid.surfaces());
    for index in 0..topology.edges().len() {
        if let Some(edge) = topology.edge_id_at(index) {
            hasher.shown(&(solid.edge_interval(edge), solid.edge_name(edge)));
        }
    }
    for (index, wire) in topology.loops().iter().enumerate() {
        if let Some(id) = topology.loop_id_at(index) {
            for at in 0..wire.edges.len() {
                hasher.shown(&solid.pcurve_interval(id, at));
            }
        }
    }
    for index in 0..topology.faces().len() {
        if let Some(face) = topology.face_id_at(index) {
            hasher.shown(&solid.face_name(face));
        }
    }
}

fn exact(hasher: &mut ContentHasher, body: &ExactBody) {
    hasher.number(body.items().len() as u64);
    for item in body.items() {
        solid(hasher, item);
    }
    hasher.shown(&(
        body.placement(),
        body.is_exact(),
        body.perturbation_metres(),
        body.rounding_metres(),
    ));
}

/// Adds whether there is a value, and the value.
fn optional<T>(
    hasher: &mut ContentHasher,
    value: Option<T>,
    add: impl FnOnce(&mut ContentHasher, T),
) {
    hasher.number(u64::from(value.is_some()));
    if let Some(value) = value {
        add(hasher, value);
    }
}

/// Everything `data` holds for `object`.
fn digest(data: &GeometryData, object: &ObjectId) -> ContentDigest {
    let GeometryData {
        meshes,
        chord_deviations,
        bodiless,
        unmeasured,
        shapeless,
        unmeasured_bounds,
        enclosures,
        unmeasured_points,
        extent_bounds,
        groups,
        boundaries,
        boundless,
        compositions,
        applied_openings,
        whole_openings,
        // Every service's state ([`AxiolidGeometry::state`]).
        origins: _,
        voids,
        rooms,
        plan_bodies,
        left_out,
    } = data;
    let mut hasher = ContentHasher::default();
    optional(&mut hasher, meshes.get(object), mesh);
    hasher.shown(&(
        chord_deviations.get(object),
        bodiless.contains(object),
        unmeasured.get(object),
        shapeless.contains(object),
        unmeasured_bounds.get(object),
        unmeasured_points.get(object),
        extent_bounds.get(object),
        groups.get(object),
    ));
    hasher.shown(&(
        // Sets, named in the order of their ids by a locator alone, whose
        // note keeps that order.
        applied_openings.get(object).map(unordered),
        whole_openings.get(object).map(unordered),
        rooms.get(object),
        boundless.contains(object),
        left_out
            .as_ref()
            .is_some_and(|left_out| left_out.holds(object)),
    ));
    optional(&mut hasher, enclosures.get(object), |hasher, enclosure| {
        let Enclosure {
            mesh: solid,
            deviation,
            height,
        } = &**enclosure;
        mesh(hasher, solid);
        hasher.shown(&(deviation, height));
    });
    optional(&mut hasher, boundaries.get(object), |hasher, body| {
        exact(hasher, body);
    });
    optional(&mut hasher, compositions.get(object), |hasher, whole| {
        let Composition { parts, pieces } = &**whole;
        hasher.shown(&(parts, pieces));
    });
    optional(&mut hasher, voids.get(object), |hasher, void| match void {
        Ok((solid, deviation)) => {
            mesh(hasher, solid);
            hasher.shown(deviation);
        }
        Err(reason) => hasher.shown(reason),
    });
    // What the set placed in plan alone holds of it, where it holds any.
    let in_plan = plan_bodies.as_ref().and_then(|bodies| {
        let held = bodies.digest_of(object);
        (held != digest(&GeometryData::default(), object)).then_some(held)
    });
    optional(&mut hasher, in_plan, ContentHasher::digest);
    hasher.finish()
}

/// Every object `data` holds anything about, sorted and each once.
fn every_object(data: &GeometryData) -> Vec<&ObjectId> {
    let mut objects: Vec<&ObjectId> = data
        .meshes
        .keys()
        .chain(data.chord_deviations.keys())
        .chain(&data.bodiless)
        .chain(data.unmeasured.keys())
        .chain(&data.shapeless)
        .chain(data.unmeasured_bounds.keys())
        .chain(data.enclosures.keys())
        .chain(data.unmeasured_points.keys())
        .chain(data.extent_bounds.keys())
        .chain(data.groups.keys())
        .chain(data.boundaries.keys())
        .chain(&data.boundless)
        .chain(data.compositions.keys())
        .chain(data.applied_openings.keys())
        .chain(data.whole_openings.keys())
        .chain(data.voids.keys())
        .chain(data.rooms.keys())
        .chain(data.left_out.iter().flat_map(|left_out| left_out.objects()))
        .collect();
    objects.sort();
    objects.dedup();
    objects
}

impl AxiolidGeometry {
    /// Shows the objects by their lasting names until it is dropped.
    fn named(&self) -> Named {
        naming(self.identities().cloned().unwrap_or_default())
    }

    fn known(&self, object: &ObjectId) -> Known {
        let contents = self.contents();
        let lock = || {
            contents
                .objects
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
        };
        if let Some(known) = lock().get(object) {
            return *known;
        }
        // By the objects' names whoever asks first, since the digest is held:
        // a whole's is over the parts it names.
        let _named = self.named();
        // Digested unlocked: two threads may digest one object at once, to
        // the same digest.
        let known = Known {
            digest: digest(self.facts(), object),
            occupied: self.occupied(object),
        };
        lock().insert(object.clone(), known);
        known
    }

    /// The digest of everything the set holds about `object`.
    pub(crate) fn digest_of(&self, object: &ObjectId) -> ContentDigest {
        self.known(object).digest
    }

    /// The digest of everything the set holds.
    pub(crate) fn digest_of_every(&self) -> ContentDigest {
        *self.contents().every.get_or_init(|| {
            let _named = self.named();
            let mut hasher = ContentHasher::default();
            for object in every_object(self.facts()) {
                hasher.shown(object);
                hasher.digest(self.digest_of(object));
            }
            hasher.shown(self.origins());
            optional(&mut hasher, self.plan_bodies(), |hasher, bodies| {
                hasher.digest(bodies.digest_of_every());
            });
            hasher.finish()
        })
    }

    /// Each meshed object with the box its body lies in
    /// ([`Self::enclosing`]), noting nothing.
    pub(crate) fn boxes(&self) -> &[(ObjectId, Option<Extent>)] {
        self.contents().boxes.get_or_init(|| {
            self.facts()
                .meshes
                .keys()
                .map(|object| (object.clone(), self.enclosing(object)))
                .collect()
        })
    }

    /// [`Self::occupied`] from the boxes taken once ([`Self::boxes`]).
    fn held_box(&self, object: &ObjectId) -> Option<Extent> {
        let data = self.facts();
        if data.bodiless.contains(object) || data.shapeless.contains(object) {
            // One with a mesh besides is undecided, as `occupied` holds it.
            return self.occupied(object);
        }
        let boxes = self.boxes();
        let at = boxes.binary_search_by(|(held, _)| held.cmp(object)).ok()?;
        boxes[at].1
    }

    /// Whether `known` holds of every object [`Self::within`] finds in
    /// `region`, noting nothing.
    pub(crate) fn all_within(
        &self,
        region: &Extent,
        plan: bool,
        known: &dyn Fn(&ObjectId) -> bool,
    ) -> bool {
        self.boxes()
            .iter()
            .filter(|(_, held)| may_meet(held.as_ref(), region, plan))
            .all(|(object, _)| known(object))
    }

    /// Whether what `apart` states holds of this set, noting nothing.
    pub(crate) fn holds_apart(&self, apart: &Apart) -> bool {
        self.known(apart.object())
            .occupied
            .is_some_and(|occupied| extent_gap(&occupied, &apart.region(), apart.in_plan()) > 0.0)
    }

    /// Whether `object`'s body surely lies apart from each of `regions`,
    /// noting nothing.
    pub(crate) fn is_apart_from_all(&self, object: &ObjectId, regions: &[Boxed]) -> bool {
        self.held_box(object).is_some_and(|occupied| {
            regions
                .iter()
                .all(|(region, plan)| extent_gap(&occupied, region, *plan) > 0.0)
        })
    }

    /// The digest of the state of a service of `kind` over this set, whose
    /// evidence may name `source` and which answers from `declared` beside
    /// the set.
    pub(crate) fn state(
        &self,
        kind: &str,
        source: Option<&SourceId>,
        declared: Option<ContentDigest>,
    ) -> ContentDigest {
        ContentDigest::of(&(
            kind,
            (env!("CARGO_PKG_VERSION"), KERNELS),
            source,
            self.origins(),
            self.plan_bodies().map(Self::origins),
            declared,
        ))
    }

    /// Counts again a question a reused answer asked of the set.
    pub(crate) fn ask_again(&self, asked: Asked<'_>) {
        match asked {
            Asked::Object(object) => self.watch(object),
            Asked::Every => self.watch_all(),
        }
    }
}

/// Whether a body lying in `held` may share a point with `region`, in plan
/// when `plan` is set; one nothing bounds may.
pub(crate) fn may_meet(held: Option<&Extent>, region: &Extent, plan: bool) -> bool {
    !held.is_some_and(|held| extent_gap(region, held, plan) > 0.0)
}

/// States a service's content over the geometry set `$geometry` reaches, in
/// the state `$state` gives.
macro_rules! measured_content {
    ($service:ty, |$this:ident| $geometry:expr, $state:expr) => {
        impl axioval_engine::MeasuredContent for $service {
            fn identities(&self) -> Option<&std::sync::Arc<axioval_ir::renumbering::Identities>> {
                let $this = self;
                $geometry.identities()
            }
            fn state(&self) -> axioval_engine::ContentDigest {
                let $this = self;
                $state
            }
            fn object(&self, object: &axioval_ir::ObjectId) -> axioval_engine::ContentDigest {
                let $this = self;
                $geometry.digest_of(object)
            }
            fn every(&self) -> axioval_engine::ContentDigest {
                let $this = self;
                $geometry.digest_of_every()
            }
            fn all_within(
                &self,
                region: ([f64; 3], [f64; 3]),
                plan: bool,
                known: &dyn Fn(&axioval_ir::ObjectId) -> bool,
            ) -> bool {
                let $this = self;
                $geometry.all_within(&region, plan, known)
            }
            fn apart(&self, apart: &axioval_engine::Apart) -> bool {
                let $this = self;
                $geometry.holds_apart(apart)
            }
            fn apart_from_all(
                &self,
                object: &axioval_ir::ObjectId,
                regions: &[axioval_engine::Boxed],
            ) -> bool {
                let $this = self;
                $geometry.is_apart_from_all(object, regions)
            }
            fn ask_again(&self, asked: axioval_engine::Asked<'_>) {
                let $this = self;
                $geometry.ask_again(asked);
            }
        }
    };
}
pub(crate) use measured_content;

#[cfg(test)]
mod tests;
