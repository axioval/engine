//! Geometry an application supplies for its model objects.
//!
//! Shared by every service in this crate: the store maps a source-qualified
//! object to its mesh and knows nothing about what will be measured from it.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use axiolid_brep::ExactBRep;
use axiolid_core::Point3;
use axiolid_mesh::{TriMesh, TriangleMeshView};
use axioval_engine::{
    Apart, Boxed, GeometryFidelity, LocalOrigin, LocalOrigins, ProximityError, revision,
};
use axioval_ir::renumbering::Identities;
use axioval_ir::wording::{Listed as _, append};
use axioval_ir::{ObjectId, SourceId};

use crate::content::{Contents, may_meet};
use crate::exact_boundary::ExactBody;

/// Geometry for one object, keyed by the identity the engine uses.
///
/// Holding meshes by `ObjectId` is what keeps this adapter source-neutral:
/// the host decides how its native elements map onto identities.
///
/// Besides a mesh, the host can state two facts about an object. It has **no
/// body** ([`Self::with_no_body`]): a storey or a zone occupies no volume, so
/// it obstructs nothing. Or its body is **unmeasured**
/// ([`Self::with_unmeasured`]): it exists but could not be meshed. The two
/// must not be confused. Treating an unmeasured slab as bodiless would let a
/// wall above it look unsupported, or a room look free where it is not, and
/// still report the result as exact. Services therefore refuse whenever an
/// unmeasured object could have changed their answer.
///
/// A set is shared, not copied: every clone of it reads the same meshes
/// (#450), so a host hands one set to all its services and holds each mesh
/// once. Registering anything on a clone (the `with_` methods) leaves the
/// others as they were: the clone then copies the set before changing it,
/// and is a set of its own from then on. Derivations over a set are keyed
/// by the identity of what its clones share, so every service over one set
/// reads one entry for one body.
#[derive(Clone, Default)]
pub struct AxiolidGeometry {
    data: Arc<GeometryData>,
    /// Digests taken of `data` ([`crate::content`]), never of what it was
    /// before a change.
    contents: Arc<Contents>,
    /// By which names a source numbering its objects anew knows them
    /// ([`Self::with_identities`]).
    identities: Option<Arc<Identities>>,
}

impl std::fmt::Debug for AxiolidGeometry {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.data.fmt(formatter)
    }
}

/// What every clone of an [`AxiolidGeometry`] shares.
#[derive(Clone, Debug, Default)]
pub(crate) struct GeometryData {
    pub(crate) meshes: BTreeMap<ObjectId, TriMesh>,
    pub(crate) chord_deviations: BTreeMap<ObjectId, f64>,
    pub(crate) bodiless: BTreeSet<ObjectId>,
    pub(crate) unmeasured: BTreeMap<ObjectId, String>,
    /// The unmeasured objects that state no shape at all
    /// ([`Self::with_shapeless`]); a subset of `unmeasured`.
    pub(crate) shapeless: BTreeSet<ObjectId>,
    /// The boxes an unmeasured object's body lies within the union of
    /// ([`Self::with_unmeasured_bounds`]); never empty.
    pub(crate) unmeasured_bounds: BTreeMap<ObjectId, Vec<Extent>>,
    /// The closed solid an unmeasured object's body lies within
    /// ([`Self::with_unmeasured_enclosure`]).
    pub(crate) enclosures: BTreeMap<ObjectId, Arc<Enclosure>>,
    /// Points an unmeasured object's body surely reaches
    /// ([`Self::with_unmeasured_points`]).
    pub(crate) unmeasured_points: BTreeMap<ObjectId, Vec<[f64; 3]>>,
    /// Host-certified bounds on a tessellated body's true vertical extent
    /// ([`Self::with_extent_bounds`], [`Self::with_vertical_extent_bounds`]),
    /// every certificate given for it combined.
    pub(crate) extent_bounds: BTreeMap<ObjectId, VerticalExtentBounds>,
    pub(crate) groups: BTreeMap<ObjectId, Result<Vec<ObjectId>, String>>,
    pub(crate) boundaries: BTreeMap<ObjectId, Arc<ExactBody>>,
    /// The objects without an exact body whatever else is measured
    /// ([`Self::with_exact_bodies_settled`]).
    pub(crate) boundless: BTreeSet<ObjectId>,
    /// Wholes measured through their parts ([`Self::with_composed_body`]).
    pub(crate) compositions: BTreeMap<ObjectId, Arc<Composition>>,
    /// Hosts whose registered body already carries some openings' voids
    /// ([`Self::with_applied_openings`]).
    pub(crate) applied_openings: BTreeMap<ObjectId, Vec<ObjectId>>,
    /// Bodies the host subtracted some wholes' openings from
    /// ([`Self::with_whole_openings`]).
    pub(crate) whole_openings: BTreeMap<ObjectId, Vec<ObjectId>>,
    /// The local frames the host states sources' meshes in
    /// ([`Self::with_local_origins`]).
    pub(crate) origins: LocalOrigins,
    /// The voids of bodiless objects ([`Self::with_void`]): each mesh and
    /// its chord deviation (`None` when exact), or why it is unmeasured.
    pub(crate) voids: BTreeMap<ObjectId, Result<(TriMesh, Option<f64>), String>>,
    /// The bodiless objects that are rooms ([`Self::with_room`]), each with
    /// why its own shape is not known, where it is not.
    pub(crate) rooms: BTreeMap<ObjectId, Option<String>>,
    /// The bodies whose heights are not comparable with the others'
    /// ([`Self::with_plan_bodies`]), a set of their own.
    pub(crate) plan_bodies: Option<AxiolidGeometry>,
    /// The objects the host left out ([`Self::with_left_out`]), shared by
    /// every copy.
    pub(crate) left_out: Option<Arc<LeftOut>>,
}

/// The greatest deviation, in metres, a mesh is still measured within as a
/// shape whose coordinates rounded, not refused as a chord approximation
/// (#523). A host declares a planar body placed in map coordinates within the
/// rounding its placement leaves, 2e-8 m at 5,600 km, and one whose authored
/// faces are warped within the slab their corners span: corners moved by a
/// micrometre along each axis span up to `2 * sqrt(3)` of them, 3.5 µm
/// (#595). The bounds taken from it hold for any
/// deviation; the limit keeps them too narrow to matter, and curved bodies
/// refused as they were.
pub(crate) const ROUNDED_WITHIN: f64 = 5e-6;

/// Objects a host left out of a geometry set because no rule of its check
/// could ask about them (#410), and whether a service asked after all.
#[derive(Debug)]
pub(crate) struct LeftOut {
    objects: BTreeSet<ObjectId>,
    /// Set once the host has built every service ([`LeftOutWatch::arm`]):
    /// only questions asked afterwards are a rule's.
    armed: AtomicBool,
    reached: AtomicBool,
}

impl LeftOut {
    /// Whether `object` was left out.
    pub(crate) fn holds(&self, object: &ObjectId) -> bool {
        self.objects.contains(object)
    }

    /// The objects left out.
    pub(crate) fn objects(&self) -> &BTreeSet<ObjectId> {
        &self.objects
    }
}

/// What became of the objects a host left out of a geometry set
/// ([`AxiolidGeometry::with_left_out`]): whether any service asked about
/// one, or about every object at once, after the host armed it.
///
/// A left-out object is neither measured, bodiless nor unmeasured: the set
/// simply has nothing about it, so a service asking about it would answer
/// as if it were not there. The host therefore arms the watch once its
/// services are built and, when a rule's question reached a left-out
/// object, discards the run's answers and runs again with every object.
#[derive(Clone, Debug)]
pub struct LeftOutWatch(Arc<LeftOut>);

impl LeftOutWatch {
    /// Counts every later question about a left-out object, or about every
    /// object at once, as reaching one.
    pub fn arm(&self) {
        self.0.armed.store(true, Ordering::Relaxed);
    }

    /// Whether a question asked since [`Self::arm`] reached a left-out
    /// object, or every object at once.
    #[must_use]
    pub fn reached(&self) -> bool {
        self.0.reached.load(Ordering::Relaxed)
    }

    /// How many objects were left out.
    #[must_use]
    pub fn len(&self) -> usize {
        self.0.objects.len()
    }

    /// Whether none was.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.objects.is_empty()
    }
}

/// How a whole's body is built from its parts.
#[derive(Debug)]
pub(crate) struct Composition {
    /// The parts stated for the whole, in identity order.
    pub(crate) parts: Vec<ObjectId>,
    /// The objects whose own bodies make up the whole: its parts, and the
    /// parts of any part measured through its parts in turn.
    pub(crate) pieces: BTreeSet<ObjectId>,
}

/// A whole's body as the union of its parts' bodies, built by
/// [`AxiolidGeometry::compose`] from the parts already registered, and
/// registered with [`AxiolidGeometry::with_composed_body`].
///
/// The mesh is the parts' meshes side by side, unwelded, so each stays the
/// closed solid it was. Its surface therefore includes the faces where parts
/// meet, and a point inside the whole near such a face measures its depth to
/// that face: a lower bound, as every witnessed depth is. A distance from
/// outside the whole is the least distance to any part, which is exactly the
/// distance to their union.
#[derive(Clone, Debug)]
pub struct ComposedBody {
    parts: Vec<ObjectId>,
    pieces: BTreeSet<ObjectId>,
    mesh: TriMesh,
    /// The largest chord deviation of a tessellated part; `None` when every
    /// part is exact.
    deviation: Option<f64>,
    exact: Option<ExactBody>,
    /// The union's elevations, from its parts' vertical bounds; `None`
    /// when some part's are unbounded.
    height: Option<VerticalExtentBounds>,
}

impl ComposedBody {
    /// The parts stated for the whole, in identity order.
    #[must_use]
    pub fn parts(&self) -> &[ObjectId] {
        &self.parts
    }

    /// The union's mesh.
    #[must_use]
    pub fn mesh(&self) -> &TriMesh {
        &self.mesh
    }

    /// Whether every part is exact, so the union is too.
    #[must_use]
    pub fn is_exact(&self) -> bool {
        self.deviation.is_none()
    }

    /// The deviation the union is declared within: the largest of its
    /// tessellated parts', zero when every part is exact.
    #[must_use]
    pub fn deviation_metres(&self) -> f64 {
        self.deviation.unwrap_or(0.0)
    }

    /// Whether every part had an exact body, so the union has one too.
    #[must_use]
    pub fn has_exact_body(&self) -> bool {
        self.exact.is_some()
    }
}

impl AxiolidGeometry {
    /// Creates an empty geometry set.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// What this set's clones share, for changing: copied first when
    /// another clone reads it too, so they keep what they had.
    fn data_mut(&mut self) -> &mut GeometryData {
        self.contents = Arc::default();
        Arc::make_mut(&mut self.data)
    }

    /// What the set holds, for digesting it: no question about any object.
    pub(crate) fn facts(&self) -> &GeometryData {
        &self.data
    }

    /// The digests taken of the set so far.
    /// Names the objects by what lasts from one revision of the model to the
    /// next, for a host keeping measurements
    /// ([`axioval_engine::KeptMeasurements`]): one numbered anew is then
    /// known again, and its measurements hold while its content does.
    #[must_use]
    pub fn with_identities(mut self, identities: Arc<Identities>) -> Self {
        // Digests are of names.
        self.contents = Arc::default();
        self.identities = Some(identities);
        self
    }

    pub(crate) fn identities(&self) -> Option<&Arc<Identities>> {
        self.identities.as_ref()
    }

    pub(crate) fn contents(&self) -> &Contents {
        &self.contents
    }

    /// The local frames of the sources: a part of every service's state,
    /// not of any object.
    pub(crate) fn origins(&self) -> &LocalOrigins {
        &self.data.origins
    }

    /// Whether `other` is this set or a clone of it, sharing every mesh
    /// and fact: what a derivation key over a set compares
    /// ([`crate::derivations::OverGeometry`]).
    pub(crate) fn same(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.data, &other.data)
    }

    /// The address of what this set's clones share, hashed by a
    /// derivation key over it.
    pub(crate) fn address(&self) -> *const () {
        Arc::as_ptr(&self.data).cast()
    }

    /// States that the meshes of each source `origins` names are in its
    /// local frame (#372): its model coordinates less the origin. Services
    /// measure in it as given and report positions (in evidence and
    /// reasons) back in model coordinates ([`Self::local_origin`]).
    #[must_use]
    pub fn with_local_origins(mut self, origins: LocalOrigins) -> Self {
        self.data_mut().origins = origins;
        self
    }

    /// Declares `objects` left out (#410): the host measured nothing about
    /// them, neither a body, a void, nor that they have none, because no
    /// rule of its check can ask about them. Asking about one afterwards,
    /// or about every object at once, is noted on [`Self::left_out`]'s
    /// watch once armed, and answered as if the object were not there, so
    /// the host must not keep such an answer. An empty set declares
    /// nothing.
    #[must_use]
    pub fn with_left_out(mut self, objects: BTreeSet<ObjectId>) -> Self {
        self.data_mut().left_out = (!objects.is_empty()).then(|| {
            Arc::new(LeftOut {
                objects,
                armed: AtomicBool::new(false),
                reached: AtomicBool::new(false),
            })
        });
        self
    }

    /// The watch over the objects left out ([`Self::with_left_out`]),
    /// `None` when none was.
    #[must_use]
    pub fn left_out(&self) -> Option<LeftOutWatch> {
        self.data.left_out.clone().map(LeftOutWatch)
    }

    /// Registers the bodies of objects the host placed in plan but not in
    /// height, because their source's height reference is another one or
    /// unknown (#192), as a set of their own: its meshes' plan coordinates
    /// are this set's, their elevations are in the other reference.
    ///
    /// Each of these objects must be declared unmeasured here
    /// ([`Self::with_unmeasured`], [`Self::with_unmeasured_void`]) with that
    /// reason, so every measurement that could need a height refuses it.
    /// Only the proximity service's plan distances read this set: how far
    /// two bodies stand apart in plan depends on no elevation.
    #[must_use]
    pub fn with_plan_bodies(mut self, bodies: AxiolidGeometry) -> Self {
        self.data_mut().plan_bodies = Some(bodies);
        self
    }

    /// The set placed in plan alone ([`Self::with_plan_bodies`]).
    pub(crate) fn plan_bodies(&self) -> Option<&AxiolidGeometry> {
        self.data.plan_bodies.as_ref()
    }

    /// Whether this set describes `object`'s body or void at all.
    fn describes(&self, object: &ObjectId) -> bool {
        self.data.meshes.contains_key(object) || self.data.voids.contains_key(object)
    }

    /// The set a plan distance reads `object` from: the one placed in plan
    /// alone where it holds the object, this one otherwise.
    pub(crate) fn in_plan(&self, object: &ObjectId) -> &Self {
        revision::note_object(object);
        self.plan_bodies()
            .filter(|bodies| bodies.describes(object))
            .unwrap_or(self)
    }

    /// Notes a question about `object`: on what is being measured for a
    /// later revision (#409) and on the left-out watch.
    pub(crate) fn ask(&self, object: &ObjectId) {
        revision::note_object(object);
        self.watch(object);
    }

    /// Notes a question about `object` on the left-out watch.
    pub(crate) fn watch(&self, object: &ObjectId) {
        if let Some(left_out) = &self.data.left_out
            && left_out.armed.load(Ordering::Relaxed)
            && left_out.objects.contains(object)
        {
            left_out.reached.store(true, Ordering::Relaxed);
        }
    }

    /// Notes a question about every object at once, as [`Self::ask`].
    fn ask_all(&self) {
        revision::note_every();
        self.watch_all();
    }

    /// Notes a question about every object at once, or one whose answer
    /// depends on the whole set, on the left-out watch.
    pub(crate) fn watch_all(&self) {
        if let Some(left_out) = &self.data.left_out
            && left_out.armed.load(Ordering::Relaxed)
        {
            left_out.reached.store(true, Ordering::Relaxed);
        }
    }

    /// The origin of the local frame `source`'s meshes are stated in, zero
    /// when they are in its model coordinates.
    #[must_use]
    pub fn local_origin(&self, source: &SourceId) -> LocalOrigin {
        self.data.origins.of(source)
    }

    /// Declares that an object occupies no volume, e.g. a storey or a zone.
    ///
    /// Services skip it where they would otherwise need its mesh, such as
    /// when every other object is a candidate obstacle.
    #[must_use]
    pub fn with_no_body(mut self, object: ObjectId) -> Self {
        self.data_mut().shapeless.remove(&object);
        self.data_mut().bodiless.insert(object);
        self
    }

    /// Registers the void of an object that occupies no material, such as
    /// an opening: the solid of space it keeps free, every face planar so
    /// the mesh is its exact shape.
    ///
    /// The object is declared bodiless ([`Self::with_no_body`]) and stays
    /// so: no service iterating bodies (obstacles, clash candidates,
    /// supports, space boundaries, facades, routes) ever sees a void, and
    /// [`Self::mesh`] answers `None` for it. Only a service built to
    /// measure voids, asked about the object by name, measures it as the
    /// solid of its void ([`Self::void`]): the proximity service's void view
    /// ([`crate::AxiolidProximityService::measuring_voids`]) and the
    /// vertical and directional extents. Repeated corners are shared as in
    /// [`Self::with_mesh`].
    #[must_use]
    pub fn with_void(mut self, object: ObjectId, mesh: TriMesh) -> Self {
        self.data_mut().bodiless.insert(object.clone());
        self.data_mut()
            .voids
            .insert(object, Ok((crate::shell::welded_where_closed(mesh), None)));
        self
    }

    /// Registers the void of a bodiless object as a tessellation of curved
    /// faces within `chord_deviation_metres` of the true void, as
    /// [`Self::with_void`] and [`Self::with_tessellated_mesh`].
    #[must_use]
    pub fn with_tessellated_void(
        mut self,
        object: ObjectId,
        mesh: TriMesh,
        chord_deviation_metres: f64,
    ) -> Self {
        self.data_mut().bodiless.insert(object.clone());
        self.data_mut().voids.insert(
            object,
            Ok((
                crate::shell::welded_where_closed(mesh),
                Some(chord_deviation_metres),
            )),
        );
        self
    }

    /// Declares that a bodiless object has a void this host could not
    /// mesh, with the reason: a service measuring voids refuses it as
    /// unmeasured, never as an object without a void.
    #[must_use]
    pub fn with_unmeasured_void(mut self, object: ObjectId, reason: impl Into<String>) -> Self {
        self.data_mut().bodiless.insert(object.clone());
        self.data_mut().voids.insert(object, Err(reason.into()));
        self
    }

    /// Declares that a bodiless object is a room whose void
    /// ([`Self::with_void`]) is its own shape: what a rule asks of the room
    /// itself (its area in plan, its clear height, its volume) is measured
    /// on it, as on a space that has a body. It obstructs nothing all the
    /// same, and no service iterating bodies sees it.
    #[must_use]
    pub fn with_room(mut self, object: ObjectId) -> Self {
        self.data_mut().rooms.insert(object, None);
        self
    }

    /// Declares that a bodiless object is a room whose own shape is not
    /// known, and why: what a rule asks of the room itself is refused with
    /// that reason. Its void, where one is registered, still bounds how far
    /// it lies from anything.
    #[must_use]
    pub fn with_unshaped_room(mut self, object: ObjectId, reason: impl Into<String>) -> Self {
        self.data_mut().rooms.insert(object, Some(reason.into()));
        self
    }

    /// The shape of a bodiless room ([`Self::with_room`]) and how far its
    /// true one may lie from it, or why it is not known; `None` for an object
    /// that is no such room.
    pub(crate) fn room(&self, object: &ObjectId) -> Option<Result<(&TriMesh, f64), String>> {
        self.ask(object);
        let why = self.data.rooms.get(object)?;
        if let Some(why) = why {
            return Some(Err(why.clone()));
        }
        Some(match self.data.voids.get(object) {
            Some(Ok((mesh, deviation))) => Ok((mesh, deviation.unwrap_or(0.0))),
            Some(Err(why)) => Err(why.clone()),
            None => Err(self.why_no_void(object)),
        })
    }

    /// The void registered for a bodiless object ([`Self::with_void`]), or
    /// why it is unmeasured; `None` for an object with no declared void.
    #[must_use]
    pub fn void(&self, object: &ObjectId) -> Option<Result<&TriMesh, &str>> {
        self.ask(object);
        self.data.voids.get(object).map(|void| match void {
            Ok((mesh, _)) => Ok(mesh),
            Err(reason) => Err(reason.as_str()),
        })
    }

    /// How faithfully a registered void's mesh represents it, as
    /// [`Self::fidelity`] for a body.
    ///
    /// # Errors
    ///
    /// Returns [`ProximityError::Unmeasured`] when the object has no
    /// measured void, and an error when its declared chord deviation is
    /// negative or non-finite.
    pub fn void_fidelity(&self, object: &ObjectId) -> Result<GeometryFidelity, ProximityError> {
        self.ask(object);
        match self.data.voids.get(object) {
            Some(Ok((_, None))) => Ok(GeometryFidelity::Exact),
            Some(Ok((_, Some(deviation)))) => GeometryFidelity::tessellated(*deviation),
            _ => Err(ProximityError::Unmeasured(self.why_no_void(object))),
        }
    }

    /// How many voids are registered with a mesh.
    #[must_use]
    pub fn measured_voids(&self) -> usize {
        self.ask_all();
        self.data.voids.values().filter(|void| void.is_ok()).count()
    }

    /// Declares that an object has a body this host could not mesh.
    ///
    /// Its extent is unknown, so any measurement it could affect is refused
    /// rather than taken as if the object were not there.
    #[must_use]
    pub fn with_unmeasured(mut self, object: ObjectId, reason: impl Into<String>) -> Self {
        self.data_mut().unmeasured.insert(object, reason.into());
        self
    }

    /// Declares that an object states no shape: no representation and no
    /// parts (#458). It is unmeasured with `reason`, so every measurement
    /// whose subject it is refuses as for [`Self::with_unmeasured`]; it is
    /// never bodiless (#219: nothing is measured as empty). As an *obstacle*
    /// it obstructs nothing, since it states no body to obstruct with, and
    /// free-space services leave it out and say so
    /// ([`Self::is_shapeless`]).
    #[must_use]
    pub fn with_shapeless(mut self, object: ObjectId, reason: impl Into<String>) -> Self {
        self.data_mut().shapeless.insert(object.clone());
        self.with_unmeasured(object, reason)
    }

    /// Whether the host declared the object to state no shape
    /// ([`Self::with_shapeless`]); still unmeasured as a subject.
    #[must_use]
    pub fn is_shapeless(&self, object: &ObjectId) -> bool {
        self.ask(object);
        self.data.shapeless.contains(object)
    }

    /// Every object declared to state no shape, in identity order
    /// ([`Self::with_shapeless`]).
    pub(crate) fn shapeless(&self) -> impl Iterator<Item = &ObjectId> {
        self.ask_all();
        self.data.shapeless.iter()
    }

    /// Why an object has no mesh to measure, naming it: a sentence for the
    /// refusal of whatever needs its body. An object that states no shape is
    /// told as the model data it is, never as a body the engine missed.
    pub(crate) fn why_no_mesh(&self, object: &ObjectId) -> String {
        if let Some((_, reason)) = self.unmeasured_of(object) {
            return if self.is_shapeless(object) {
                message!(
                    "the model states no body for {object}: {reason}",
                    object,
                    reason
                )
            } else {
                message!(
                    "{object} has a body that was not measured: {reason}",
                    object,
                    reason
                )
            };
        }
        if self.has_no_body(object) {
            message!("{object} has no body", object)
        } else {
            message!("{object} has no described geometry", object)
        }
    }

    /// Why an object has no void to measure, naming it, as
    /// [`Self::why_no_mesh`] for a body.
    pub(crate) fn why_no_void(&self, object: &ObjectId) -> String {
        match self.void(object) {
            Some(Err(reason)) => message!(
                "{object} has a void that was not measured: {reason}",
                object,
                reason
            ),
            _ => message!("{object} has no described void", object),
        }
    }

    /// Declares a box an unmeasured object's body is known to lie within,
    /// in world metres, such as one the source states beside the body it
    /// could not mesh.
    ///
    /// The body stays unmeasured; the box only lets a service tell where it
    /// cannot be, so a measurement far from it need not refuse. A box that
    /// is not finite or whose minimum exceeds its maximum is ignored: an
    /// object without a bound may be anywhere.
    #[must_use]
    pub fn with_unmeasured_bound(self, object: ObjectId, min: [f64; 3], max: [f64; 3]) -> Self {
        self.with_unmeasured_bounds(object, vec![(min, max)])
    }

    /// Declares boxes an unmeasured object's body is known to lie within
    /// the union of, in world metres: a whole within its parts' bounds, or
    /// a body within its items' bounds, each a box of its own.
    ///
    /// As [`Self::with_unmeasured_bound`], the body stays unmeasured, and
    /// a measurement apart from every box need not refuse. If any box is
    /// not finite or has a minimum above its maximum, or there is none, no
    /// bound is declared: the object may then be anywhere. More than 256
    /// boxes are joined into the one box around them, which still holds
    /// the body.
    #[must_use]
    pub fn with_unmeasured_bounds(mut self, object: ObjectId, boxes: Vec<Extent>) -> Self {
        let valid = !boxes.is_empty()
            && boxes.iter().all(|(min, max)| {
                min.iter()
                    .zip(max)
                    .all(|(low, high)| low.is_finite() && high.is_finite() && low <= high)
            });
        if valid {
            let boxes = if boxes.len() > MAX_BOUND_BOXES {
                vec![hull(&boxes)]
            } else {
                boxes
            };
            self.data_mut().unmeasured_bounds.insert(object, boxes);
        } else {
            self.data_mut().unmeasured_bounds.remove(&object);
        }
        self
    }

    /// The boxes an unmeasured object's body lies within the union of,
    /// when the host declared them; `None` for a measured object or one
    /// that may be anywhere.
    pub(crate) fn unmeasured_bound(&self, object: &ObjectId) -> Option<&[Extent]> {
        self.ask(object);
        if !self.is_unmeasured(object) {
            return None;
        }
        self.data.unmeasured_bounds.get(object).map(Vec::as_slice)
    }

    /// Declares a closed solid an unmeasured object's body is certified to
    /// lie within (#401), as `mesh` stands for it: exactly when `deviation`
    /// is `None`, else within that chord deviation, and between the
    /// elevations `height` certifies where given (the solid's, read as
    /// [`fn@crate::certified_vertical_extent`] reads them). A body refused
    /// as a difference lies within its subject
    /// ([`fn@crate::difference_subjects`]): a curved wall less openings
    /// the exact boolean cannot cut lies within the uncut wall.
    ///
    /// The body stays unmeasured. A free-floor search and a clearance
    /// assessment read the enclosure (a clearance only to leave
    /// the body out where its solid, grown by the deviation, is apart from
    /// the volume), as a possible obstacle: witnesses avoid the enclosure,
    /// absence is proven without it. A facade measurement reads it to tell
    /// which faces the body cannot reach (#507), and every reader of the
    /// certified boxes its box. An empty mesh, a deviation that bounds
    /// nothing, or a call for an object not declared unmeasured declares
    /// nothing; a `height` that is not finite, is reversed or contradicts
    /// the mesh by more than its deviation is ignored.
    #[must_use]
    pub fn with_unmeasured_enclosure(
        mut self,
        object: ObjectId,
        mesh: TriMesh,
        deviation: Option<f64>,
        height: Option<VerticalExtentBounds>,
    ) -> Self {
        let deviation = deviation.unwrap_or(0.0);
        let Some((min, max)) = mesh_extent(&mesh) else {
            return self;
        };
        if !self.is_unmeasured(&object)
            || !deviation.is_finite()
            || deviation < 0.0
            || min.iter().chain(&max).any(|value| !value.is_finite())
        {
            return self;
        }
        // The mesh's lowest and highest points lie within the deviation of
        // the solid's, which lie within the certified elevations.
        let height = height.filter(|height| {
            let (low, high) = height.outer;
            low.is_finite()
                && high.is_finite()
                && low <= high
                && low - deviation <= min[2]
                && max[2] <= high + deviation
        });
        self.data_mut().enclosures.insert(
            object,
            Arc::new(Enclosure {
                mesh,
                deviation,
                height,
            }),
        );
        self
    }

    /// States points that the body of `object`, declared unmeasured within an
    /// enclosing solid ([`Self::with_unmeasured_enclosure`]), surely
    /// reaches, in world metres: each lies within the enclosure's deviation
    /// of the body (#526). Corners of an uncut wall no opening comes near
    /// stay corners of the cut one, though the cut itself is refused.
    ///
    /// The body stays unmeasured. Its extents alone read them: along a
    /// direction in which the points reach as far as the enclosure does, the
    /// body reaches that far too. For an object with no enclosure, or with a
    /// point that is not finite, nothing is stated.
    #[must_use]
    pub fn with_unmeasured_points(mut self, object: ObjectId, points: Vec<[f64; 3]>) -> Self {
        if !points.is_empty()
            && points.iter().flatten().all(|value| value.is_finite())
            && self.is_unmeasured(&object)
            && self.data.enclosures.contains_key(&object)
        {
            self.data_mut().unmeasured_points.insert(object, points);
        }
        self
    }

    /// The corners of the solid an unmeasured object's body lies within, the
    /// points of it the body surely reaches, and the deviation of both;
    /// `None` where the host stated no such points.
    pub(crate) fn reached(&self, object: &ObjectId) -> Option<(&TriMesh, &[[f64; 3]], f64)> {
        let enclosure = self.enclosure(object)?;
        let points = self.data.unmeasured_points.get(object)?;
        Some((&enclosure.mesh, points, enclosure.deviation))
    }

    /// The closed solid an unmeasured object's body lies within, when the
    /// host declared one; `None` for a measured object.
    pub(crate) fn enclosure(&self, object: &ObjectId) -> Option<&Enclosure> {
        self.ask(object);
        if !self.is_unmeasured(object) {
            return None;
        }
        self.data.enclosures.get(object).map(AsRef::as_ref)
    }

    /// The boxes an unmeasured object's body surely lies within the union
    /// of, from everything the host certified about it: its declared boxes,
    /// each cut to the box of its enclosing solid grown by the solid's
    /// deviation, or that box alone. `None` for a measured object and for
    /// one that may be anywhere.
    ///
    /// The body lies in the union and in the solid, so it lies in the union
    /// of the boxes each cut to the solid's box. Where that leaves nothing
    /// (the two apart, by rounding or a contradiction) the declared boxes
    /// stand as they are.
    pub(crate) fn certified_boxes(&self, object: &ObjectId) -> Option<Vec<Extent>> {
        let solid = self.enclosure(object).and_then(|enclosure| {
            let (min, max) = mesh_extent(&enclosure.mesh)?;
            let d = enclosure.deviation;
            Some((min.map(|v| v - d), max.map(|v| v + d)))
        });
        let Some(boxes) = self.unmeasured_bound(object) else {
            return solid.map(|solid| vec![solid]);
        };
        let Some((low, high)) = solid else {
            return Some(boxes.to_vec());
        };
        let cut: Vec<Extent> = boxes
            .iter()
            .map(|(min, max)| -> Extent {
                (
                    std::array::from_fn(|axis| min[axis].max(low[axis])),
                    std::array::from_fn(|axis| max[axis].min(high[axis])),
                )
            })
            .filter(|(min, max)| min.iter().zip(max).all(|(low, high)| low <= high))
            .collect();
        Some(if cut.is_empty() { boxes.to_vec() } else { cut })
    }

    /// Certifies bounds on the extent of a tessellated object's true body,
    /// in world metres, beside its chord deviation: the body lies within
    /// `outer`, and, where `inner` is given, reaches out to it along every
    /// axis (its lowest point lies at or below `inner`'s minimum, its
    /// highest at or above its maximum). An exact boundary's
    /// [`ExactBoundary::extent_bounds`](crate::ExactBoundary::extent_bounds)
    /// gives both, from the construction rather than the mesh.
    ///
    /// The deviation alone leaves every face of the body free to move by
    /// it, so a slab whose top meets a floor could rise into the room
    /// above. These bounds pin the extent closer where they are tighter:
    /// services read them through the body's vertical bounds only, and only
    /// for a tessellated body (an exact mesh is its own extent), combined
    /// with any certified before ([`Self::with_vertical_extent_bounds`]).
    /// Bounds that are not finite, are reversed or whose `inner` leaves
    /// `outer` are ignored.
    #[must_use]
    pub fn with_extent_bounds(
        self,
        object: ObjectId,
        outer: ([f64; 3], [f64; 3]),
        inner: Option<([f64; 3], [f64; 3])>,
    ) -> Self {
        let finite = |(min, max): &Extent| {
            min.iter()
                .zip(max)
                .all(|(low, high)| low.is_finite() && high.is_finite() && low <= high)
        };
        let within = |(min, max): &Extent| {
            (0..3).all(|k| {
                min[k].is_finite()
                    && max[k].is_finite()
                    && outer.0[k] <= min[k]
                    && max[k] <= outer.1[k]
            })
        };
        if finite(&outer) && inner.as_ref().is_none_or(within) {
            self.extent_bounds_tightened(
                object,
                VerticalExtentBounds {
                    outer: (outer.0[2], outer.1[2]),
                    inner: inner.map(|(min, max)| (min[2], max[2])),
                },
            )
        } else {
            self
        }
    }

    /// Certifies bounds on the elevations of a tessellated object's true
    /// body, in world metres, beside its chord deviation: it lies between
    /// `bounds.outer`, and, where `bounds.inner` is given, its lowest point
    /// lies at or below `inner`'s low end and its highest at or above its
    /// high end. [`fn@crate::certified_vertical_extent`] reads them from the
    /// graph the mesh is compiled from, where the construction states the
    /// height exactly (an extrusion of any profile whose caps are
    /// horizontal, or whose profile and tilt are read; a mesh or straight
    /// B-rep by its vertices).
    ///
    /// They narrow the body's vertical bounds as
    /// [`Self::with_extent_bounds`]' do, and every certificate given for
    /// the body is kept: the tightest of each reading holds. Bounds that
    /// are not finite or are reversed, whose `inner` leaves `outer`, or
    /// that contradict the object's registered mesh by more than its chord
    /// deviation are ignored, so the body keeps the extent its deviation
    /// alone gives. Register the mesh first.
    #[must_use]
    pub fn with_vertical_extent_bounds(
        self,
        object: ObjectId,
        bounds: VerticalExtentBounds,
    ) -> Self {
        let (low, high) = bounds.outer;
        let valid = low.is_finite()
            && high.is_finite()
            && low <= high
            && bounds.inner.is_none_or(|(bottom, top)| {
                bottom.is_finite()
                    && top.is_finite()
                    && low <= bottom
                    && bottom <= high
                    && low <= top
                    && top <= high
            });
        if !valid || !self.data.meshes.contains_key(&object) {
            return self;
        }
        let kept = self.data.extent_bounds.get(&object).copied();
        let mut tightened = self.extent_bounds_tightened(object.clone(), bounds);
        if tightened.vertical_bounds(&object).is_none() {
            match kept {
                Some(kept) => tightened.data_mut().extent_bounds.insert(object, kept),
                None => tightened.data_mut().extent_bounds.remove(&object),
            };
        }
        tightened
    }

    /// `bounds` combined with those already certified for `object`.
    fn extent_bounds_tightened(mut self, object: ObjectId, bounds: VerticalExtentBounds) -> Self {
        let combined = match self.data.extent_bounds.get(&object) {
            None => bounds,
            Some(kept) => VerticalExtentBounds {
                outer: (
                    kept.outer.0.max(bounds.outer.0),
                    kept.outer.1.min(bounds.outer.1),
                ),
                inner: match (kept.inner, bounds.inner) {
                    (Some(a), Some(b)) => Some((a.0.min(b.0), a.1.max(b.1))),
                    (one, None) | (None, one) => one,
                },
            },
        };
        self.data_mut().extent_bounds.insert(object, combined);
        self
    }

    /// The chord deviation of an object's mesh: zero for an exact one,
    /// `None` for a declared deviation that bounds nothing (negative or not
    /// finite).
    pub(crate) fn deviation(&self, object: &ObjectId) -> Option<f64> {
        self.fidelity(object)
            .ok()
            .map(|fidelity| fidelity.deviation_metres())
    }

    /// Where an object's true body may begin and end vertically: its mesh's
    /// lowest and highest points, each widened by its chord deviation and
    /// narrowed by the bounds the host certified
    /// ([`Self::with_extent_bounds`]). Points for an exact mesh. `None`
    /// without a mesh, with a deviation that bounds nothing, or where the
    /// certified bounds contradict the mesh.
    pub(crate) fn vertical_bounds(&self, object: &ObjectId) -> Option<VerticalBounds> {
        self.ask(object);
        let (min, max) = mesh_extent(self.data.meshes.get(object)?)?;
        let deviation = self.deviation(object)?;
        let mut bounds = VerticalBounds {
            bottom: (min[2] - deviation, min[2] + deviation),
            top: (max[2] - deviation, max[2] + deviation),
        };
        if deviation > 0.0
            && let Some(certified) = self.data.extent_bounds.get(object)
        {
            bounds.bottom.0 = bounds.bottom.0.max(certified.outer.0);
            bounds.top.1 = bounds.top.1.min(certified.outer.1);
            if let Some((bottom, top)) = certified.inner {
                bounds.bottom.1 = bounds.bottom.1.min(bottom);
                bounds.top.0 = bounds.top.0.max(top);
            }
            if bounds.bottom.0 > bounds.bottom.1 || bounds.top.0 > bounds.top.1 {
                return None;
            }
        }
        Some(bounds)
    }

    /// Declares a bodiless group (a zone, say) and the objects it groups.
    ///
    /// Membership is a semantic fact a mesh cannot show, so the host states
    /// it. A group has no body of its own, so it is also declared bodiless:
    /// it obstructs nothing. Its plan footprint is the union of its members'
    /// footprints; a member may itself be a declared group.
    #[must_use]
    pub fn with_group(
        mut self,
        group: ObjectId,
        members: impl IntoIterator<Item = ObjectId>,
    ) -> Self {
        let mut members: Vec<ObjectId> = members.into_iter().collect();
        members.sort();
        members.dedup();
        self.data_mut().bodiless.insert(group.clone());
        self.data_mut().groups.insert(group, Ok(members));
        self
    }

    /// Declares a bodiless group whose membership the host could not decide.
    ///
    /// Measurements that need its members refuse with `reason`, rather than
    /// take the group as empty.
    #[must_use]
    pub fn with_undecided_group(mut self, group: ObjectId, reason: impl Into<String>) -> Self {
        self.data_mut().bodiless.insert(group.clone());
        self.data_mut().groups.insert(group, Err(reason.into()));
        self
    }

    /// A declared group's members in identity order, or the reason its
    /// membership is undecided; `None` when the object is no declared group.
    #[must_use]
    pub fn group_members(&self, group: &ObjectId) -> Option<Result<&[ObjectId], &str>> {
        revision::note_object(group);
        self.data.groups.get(group).map(|members| match members {
            Ok(members) => Ok(members.as_slice()),
            Err(reason) => Err(reason.as_str()),
        })
    }

    /// Whether the host declared the object bodiless.
    #[must_use]
    pub fn has_no_body(&self, object: &ObjectId) -> bool {
        self.ask(object);
        self.data.bodiless.contains(object)
    }

    /// Whether the host declared the object's body unmeasured.
    #[must_use]
    pub fn is_unmeasured(&self, object: &ObjectId) -> bool {
        self.ask(object);
        self.data.unmeasured.contains_key(object)
    }

    /// `object` and the host's reason, when its body could not be measured:
    /// a question about that object alone, never about the whole set
    /// ([`Self::unmeasured`]).
    pub(crate) fn unmeasured_of(&self, object: &ObjectId) -> Option<(&ObjectId, &str)> {
        self.ask(object);
        self.data
            .unmeasured
            .get_key_value(object)
            .map(|(object, reason)| (object, reason.as_str()))
    }

    /// Every object whose body could not be measured, with the host's reason.
    pub fn unmeasured(&self) -> impl Iterator<Item = (&ObjectId, &str)> {
        self.ask_all();
        self.data
            .unmeasured
            .iter()
            .map(|(object, reason)| (object, reason.as_str()))
    }

    /// Registers one object's mesh, asserting every face is planar so the
    /// mesh is the object's exact shape. Curved parts belong in
    /// [`Self::with_tessellated_mesh`].
    ///
    /// A mesh whose faces repeat their corners (equal coordinates under
    /// different indices) and that is a closed two-manifold once equal
    /// positions are taken as one is registered with them shared, so it is
    /// measured as the closed solid it is. Its coordinates and triangles are
    /// unchanged; any other mesh is registered as given.
    #[must_use]
    pub fn with_mesh(mut self, object: ObjectId, mesh: TriMesh) -> Self {
        self.data_mut().chord_deviations.remove(&object);
        self.data_mut().shapeless.remove(&object);
        self.data_mut()
            .meshes
            .insert(object, crate::shell::welded_where_closed(mesh));
        self
    }

    /// Registers one object's mesh as a tessellation of curved faces.
    ///
    /// `chord_deviation_metres` bounds how far the true surface may lie from
    /// the mesh. Measurements that honour fidelity report such an object as
    /// approximate, never exact. An invalid deviation is kept and refused when
    /// measured, so it cannot silently become exact. Repeated corners are
    /// shared as in [`Self::with_mesh`].
    #[must_use]
    pub fn with_tessellated_mesh(
        mut self,
        object: ObjectId,
        mesh: TriMesh,
        chord_deviation_metres: f64,
    ) -> Self {
        self.data_mut()
            .chord_deviations
            .insert(object.clone(), chord_deviation_metres);
        self.data_mut().shapeless.remove(&object);
        self.data_mut()
            .meshes
            .insert(object, crate::shell::welded_where_closed(mesh));
        self
    }

    /// Registers the exact boundary of an object whose mesh is registered
    /// too, typically a tessellated one.
    ///
    /// The mesh stays the basis of every measurement. The boundary only
    /// narrows proximity between two objects that both have one
    /// ([`crate::AxiolidProximityService`]): the kernel's certified
    /// `boundary_distance` bounds the distance in space, and its plan
    /// measurements (`plan_boundary_distance`, `plan_boundary_clearance`,
    /// `plan_overlap`) the horizontal distance, plan overlap and the
    /// footprint relation of vertical distances, where the chord deviation
    /// would leave them wide or open. The surface distance between two
    /// revisions is measured between their boundaries where both have one
    /// (`one_sided_boundary_hausdorff_with_budget` each way). The host asserts that boundary and
    /// mesh describe one body; a pair whose certified answer contradicts the
    /// mesh's widened one refuses.
    ///
    /// The solid is one item in world coordinates, exactly the model's;
    /// [`Self::with_exact_body`] takes several items, a placement and a
    /// perturbation.
    #[must_use]
    pub fn with_exact_boundary(self, object: ObjectId, boundary: ExactBRep) -> Self {
        self.with_exact_body(object, ExactBody::new(boundary))
    }

    /// Registers the exact body of an object whose mesh is registered too:
    /// one or more items in the body's frame and their placement
    /// (axiolid/kernel#229), as [`fn@crate::exact_boundary`] builds it.
    ///
    /// Several items are measured by the kernel's body queries
    /// (`body_boundary_distance`, `one_sided_body_boundary_hausdorff` and
    /// the plan queries `body_plan_*`), which certify the distance in
    /// space, the surface distance and the plan relations. A perturbed body
    /// ([`ExactBody::perturbation_metres`]) widens every distance measured
    /// on it by its perturbation, never certifies a plan overlap and is not
    /// used for a surface distance (which needs exact surfaces); a
    /// boolean's rounding ([`ExactBody::rounding_metres`]) widens every
    /// distance too, but the body stays exact.
    #[must_use]
    pub fn with_exact_body(mut self, object: ObjectId, body: ExactBody) -> Self {
        self.data_mut().boundaries.insert(object, Arc::new(body));
        self
    }

    /// Declares that of the objects with a mesh here only `candidates` could
    /// have an exact body among every object of the model: the host tried to
    /// build one of each other and could not, or its source states none (a
    /// city model). A question whether such an object has one is then a
    /// question about it alone, though the host registered none at all
    /// ([`Self::with_left_out`], #545).
    #[must_use]
    pub fn with_exact_bodies_settled(mut self, candidates: &BTreeSet<ObjectId>) -> Self {
        let meshed = |data: &GeometryData| -> Vec<ObjectId> {
            data.meshes
                .keys()
                .filter(|id| !candidates.contains(*id))
                .cloned()
                .collect()
        };
        let mut boundless = meshed(&self.data);
        if let Some(plan) = self.plan_bodies() {
            boundless.extend(meshed(&plan.data));
        }
        self.data_mut().boundless.extend(boundless);
        self
    }

    /// The exact bodies of a pair of objects, when both have one: a pair of
    /// which either surely has none is asked nothing more.
    pub(crate) fn exact_boundary_pair(
        &self,
        first: &ObjectId,
        second: &ObjectId,
    ) -> Option<(&ExactBody, &ExactBody)> {
        if self.is_boundless(first) || self.is_boundless(second) {
            return None;
        }
        self.exact_boundary(first).zip(self.exact_boundary(second))
    }

    fn is_boundless(&self, object: &ObjectId) -> bool {
        revision::note_object(object);
        self.data.boundless.contains(object) && !self.data.boundaries.contains_key(object)
    }

    /// The exact body registered for an object.
    #[must_use]
    pub fn exact_boundary(&self, object: &ObjectId) -> Option<&ExactBody> {
        self.ask_boundary(object);
        self.data.boundaries.get(object).map(Arc::as_ref)
    }

    /// Notes a question about `object`'s exact body. The host registers
    /// exact bodies only when some tessellated body of the set it meshed
    /// has one: once it registered any, each object's answer is its own,
    /// as among every object; while it registered none, the bodies left
    /// out might have made it register some, so the answer depends on
    /// every object, except of one that surely has none
    /// ([`Self::with_exact_bodies_settled`]).
    fn ask_boundary(&self, object: &ObjectId) {
        if self.data.boundaries.is_empty() && !self.is_boundless(object) {
            // The answer is the object's own; only what the host would have
            // registered depends on the others.
            revision::note_object(object);
            revision::note_registered();
            self.watch_all();
        } else {
            self.ask(object);
        }
    }

    /// The exact body registered for an object, shared, to hand out beside
    /// its surface.
    pub(crate) fn shared_exact_boundary(&self, object: &ObjectId) -> Option<Arc<ExactBody>> {
        self.ask_boundary(object);
        self.data.boundaries.get(object).cloned()
    }

    /// How faithfully an object's mesh represents it.
    ///
    /// # Errors
    ///
    /// Returns an error when the declared chord deviation is negative or
    /// non-finite.
    pub fn fidelity(&self, object: &ObjectId) -> Result<GeometryFidelity, ProximityError> {
        self.ask(object);
        self.data
            .chord_deviations
            .get(object)
            .map_or(Ok(GeometryFidelity::Exact), |deviation| {
                GeometryFidelity::tessellated(*deviation)
            })
    }

    /// Returns the mesh registered for an object.
    #[must_use]
    pub fn mesh(&self, object: &ObjectId) -> Option<&TriMesh> {
        self.ask(object);
        self.data.meshes.get(object)
    }

    /// Whether an object's mesh was registered as a tessellation.
    pub(crate) fn is_tessellated(&self, object: &ObjectId) -> bool {
        self.ask(object);
        self.data.chord_deviations.contains_key(object)
    }

    /// An object's mesh extent grown by its chord deviation, so it encloses
    /// the true body. `None` without a mesh or with an invalid deviation.
    pub(crate) fn enclosing_extent(&self, object: &ObjectId) -> Option<Extent> {
        self.ask(object);
        self.enclosing(object)
    }

    /// [`Self::enclosing_extent`], noting nothing.
    pub(crate) fn enclosing(&self, object: &ObjectId) -> Option<Extent> {
        let (min, max) = mesh_extent(self.data.meshes.get(object)?)?;
        let deviation = match self.data.chord_deviations.get(object) {
            Some(deviation) => GeometryFidelity::tessellated(*deviation)
                .ok()?
                .deviation_metres(),
            None => 0.0,
        };
        Some((min.map(|v| v - deviation), max.map(|v| v + deviation)))
    }

    /// The extent of `object`'s mesh, noting nothing: whoever reads it notes
    /// what it found of the object ([`Self::lies_apart`]).
    pub(crate) fn extent_unnoted(&self, object: &ObjectId) -> Option<Extent> {
        mesh_extent(self.data.meshes.get(object)?)
    }

    /// The meshed objects whose bodies may share a point with `region`, in
    /// plan when `plan` is set, in [`Self::objects`]' order: all a search of
    /// the region reads of the set, so an answer kept for a later revision
    /// holds whatever stands elsewhere ([`revision::note_within`], #549).
    pub(crate) fn within(&self, region: &Extent, plan: bool) -> Vec<(&ObjectId, &TriMesh)> {
        revision::note_within(*region, plan);
        // A body the host left out might have been among them.
        revision::note_registered();
        self.watch_all();
        self.data
            .meshes
            .iter()
            .zip(self.boxes())
            .filter(|(_, (_, held))| may_meet(held.as_ref(), region, plan))
            .map(|((object, mesh), _)| {
                revision::note_object(object);
                (object, mesh)
            })
            .collect()
    }

    /// [`Self::unmeasured`], read as an `aspect` of the set the service
    /// asking digests itself ([`revision::note_aspect`]).
    pub(crate) fn unmeasured_as(
        &self,
        aspect: &'static str,
    ) -> impl Iterator<Item = (&ObjectId, &str)> {
        revision::note_aspect(aspect);
        revision::note_registered();
        self.watch_all();
        self.data
            .unmeasured
            .iter()
            .map(|(object, reason)| (object, reason.as_str()))
    }

    /// Whether `object`'s declared deviation is no more than the rounding of
    /// coordinates ([`ROUNDED_WITHIN`]): the mesh is the shape but for it.
    pub(crate) fn is_rounded(&self, object: &ObjectId) -> bool {
        self.fidelity(object)
            .is_ok_and(|fidelity| fidelity.deviation_metres() <= ROUNDED_WITHIN)
    }

    /// The first of `candidates`, by identity, that is a tessellated object
    /// and could change a measurement taken around `probe`: its enclosing
    /// extent lies within `reach` of it, in plan when `plan` is set.
    /// Candidates `skip` accepts are ignored, and an invalid declared
    /// deviation counts as near, since nothing bounds it.
    ///
    /// Services that report exact evidence refuse when this finds anything:
    /// a chord approximation near the measurement makes the result an
    /// estimate, and presenting it as exact would launder it into fact.
    pub(crate) fn tessellated_among<'a>(
        &self,
        candidates: impl IntoIterator<Item = &'a ObjectId>,
        probe: &Extent,
        reach: f64,
        plan: bool,
        skip: impl Fn(&ObjectId) -> bool,
    ) -> Option<&'a ObjectId> {
        candidates
            .into_iter()
            .filter(|object| {
                self.is_tessellated(object)
                    && !skip(object)
                    && self
                        .enclosing_extent(object)
                        .is_none_or(|extent| extent_gap(probe, &extent, plan) <= reach)
            })
            .min()
    }

    /// The box a measured body surely lies in, grown by its deviation, and
    /// [`NOWHERE`] for an object declared to have no body: it takes part in
    /// no search. `None` for one with a mesh all the same or no shape, one
    /// without a mesh and one whose deviation bounds nothing. Notes
    /// nothing.
    pub(crate) fn occupied(&self, object: &ObjectId) -> Option<Extent> {
        let data = &self.data;
        if data.bodiless.contains(object) && !data.meshes.contains_key(object) {
            return Some(NOWHERE);
        }
        if data.bodiless.contains(object) || data.shapeless.contains(object) {
            return None;
        }
        self.enclosing(object)
    }

    /// Those of the objects `listed` a request names to be searched that do
    /// not lie apart from the `region` searched ([`Self::lies_apart`]).
    ///
    /// For a list read through this alone: a measurement kept for a later
    /// revision (#549) then answers the same request naming further objects
    /// apart from the region, or without some that were.
    pub(crate) fn near<'a>(
        &self,
        listed: &'a [ObjectId],
        region: &Extent,
        plan: bool,
    ) -> Vec<&'a ObjectId> {
        revision::note_listed(*region, plan);
        listed
            .iter()
            .filter(|object| !self.lies_apart(object, region, plan))
            .collect()
    }

    /// The objects of `listed`, a request's whole list, that do not lie
    /// apart from every one of `regions`, each a part of what is searched.
    /// The others are read by that alone, which is noted once for the list
    /// ([`revision::note_searched`]).
    pub(crate) fn near_any<'a>(
        &self,
        listed: &'a [ObjectId],
        regions: &[Extent],
    ) -> Vec<&'a ObjectId> {
        let regions: Vec<Boxed> = regions.iter().map(|region| (*region, false)).collect();
        revision::note_searched(&regions);
        listed
            .iter()
            .filter(|object| {
                let apart = self.is_apart_from_all(object, &regions);
                if apart {
                    self.watch(object);
                } else {
                    self.ask(object);
                }
                !apart
            })
            .collect()
    }

    /// Whether `object`'s measured body, grown by its deviation, lies
    /// strictly apart from `region`, in plan when `plan` is set: an obstacle
    /// that takes no part in a search of the region, whatever else it is.
    ///
    /// A search skipping such an obstacle reads nothing else of it, so a
    /// measurement kept for a later revision (#409) depends on it only
    /// lying apart still ([`revision::note_apart`]). Any other is noted as
    /// read. An obstacle without a measured body is never apart here,
    /// whatever its bounds.
    pub(crate) fn lies_apart(&self, object: &ObjectId, region: &Extent, plan: bool) -> bool {
        let apart = self
            .occupied(object)
            .is_some_and(|occupied| extent_gap(&occupied, region, plan) > 0.0);
        if apart {
            revision::note_apart(Apart::new(object.clone(), *region, plan));
            self.watch(object);
        } else {
            self.ask(object);
        }
        apart
    }

    /// The body of a whole with no body of its own, built from its parts'
    /// registered bodies, or why it cannot be.
    ///
    /// Fails closed. The parts are taken in identity order, and the first
    /// that is unmeasured, or has neither a mesh nor a declared lack of body,
    /// leaves the whole unmeasured with a reason naming it. A part declared
    /// bodiless ([`Self::with_no_body`]) occupies no material and adds
    /// nothing; a whole none of whose parts occupies material has no body to
    /// measure either. The union is exact when every part is, and otherwise
    /// tessellated within the largest deviation its parts carry (an invalid
    /// one kept, so it is refused when measured). It has an exact body when
    /// every part with a mesh has one registered ([`Self::with_exact_body`]):
    /// their items side by side in the world, perturbed and rounded as the
    /// most perturbed and rounded part.
    ///
    /// A part may itself be a whole measured through its parts: register
    /// the inner whole first.
    ///
    /// # Errors
    ///
    /// Returns the reason the whole stays unmeasured.
    #[allow(clippy::too_many_lines)]
    pub fn compose(&self, parts: &[ObjectId]) -> Result<ComposedBody, String> {
        for part in parts {
            self.ask(part);
        }
        let mut parts = parts.to_vec();
        parts.sort();
        parts.dedup();
        let stated = parts.len();
        let union = |rest: String| {
            if stated == 1 {
                message!(
                    "its body is the union of its {stated} part, and {rest}",
                    stated,
                    rest
                )
            } else {
                message!(
                    "its body is the union of its {stated} parts, and {rest}",
                    stated,
                    rest
                )
            }
        };
        if parts.is_empty() {
            return Err("it states no parts to measure it by".to_owned());
        }
        let mut meshed: Vec<&ObjectId> = Vec::new();
        for part in &parts {
            if let Some(reason) = self.data.unmeasured.get(part) {
                return Err(union(message!(
                    "part {part} is unmeasured: {reason}",
                    part,
                    reason
                )));
            }
            if self.data.meshes.contains_key(part) {
                meshed.push(part);
            } else if !self.data.bodiless.contains(part) {
                return Err(union(message!("part {part} has no measured body", part)));
            }
        }
        if meshed.is_empty() {
            return Err(union("none of them occupies material".to_owned()));
        }

        let mut positions = Vec::new();
        let mut indices = Vec::new();
        let mut deviation: Option<f64> = None;
        let mut pieces = BTreeSet::new();
        for part in &meshed {
            let mesh = &self.data.meshes[*part];
            let offset = u32::try_from(positions.len())
                .map_err(|_| union("their meshes hold too many positions".to_owned()))?;
            positions.extend(mesh.positions.iter().copied());
            for index in &mesh.indices {
                indices.push(
                    index
                        .checked_add(offset)
                        .ok_or_else(|| union("their meshes hold too many positions".to_owned()))?,
                );
            }
            if let Some(part_deviation) = self.data.chord_deviations.get(*part) {
                // An invalid (NaN) deviation is kept, so it is refused when
                // measured rather than lost to a comparison.
                deviation = Some(match deviation {
                    Some(held) if held.is_nan() || held >= *part_deviation => held,
                    _ => *part_deviation,
                });
            }
            match self.data.compositions.get(*part) {
                Some(inner) => pieces.extend(inner.pieces.iter().cloned()),
                None => {
                    pieces.insert((*part).clone());
                }
            }
        }
        let exact = meshed
            .iter()
            .map(|part| self.data.boundaries.get(*part).map(Arc::as_ref))
            .collect::<Option<Vec<&ExactBody>>>()
            .and_then(|bodies| ExactBody::union(bodies).ok());
        // The union's lowest point is its lowest part's, and its highest its
        // highest part's, each within that part's vertical bounds.
        let height = meshed
            .iter()
            .map(|part| self.vertical_bounds(part))
            .collect::<Option<Vec<VerticalBounds>>>()
            .map(|bounds| {
                let least = |pick: fn(&VerticalBounds) -> f64| {
                    bounds.iter().map(pick).fold(f64::INFINITY, f64::min)
                };
                let most = |pick: fn(&VerticalBounds) -> f64| {
                    bounds.iter().map(pick).fold(f64::NEG_INFINITY, f64::max)
                };
                VerticalExtentBounds {
                    outer: (least(|b| b.bottom.0), most(|b| b.top.1)),
                    inner: Some((least(|b| b.bottom.1), most(|b| b.top.0))),
                }
            });
        Ok(ComposedBody {
            parts,
            pieces,
            mesh: TriMesh::new(positions, indices),
            deviation,
            exact,
            height,
        })
    }

    /// The box enclosing a whole whose body is the union of `parts` but
    /// could not be composed, in world metres: the box around
    /// [`Self::parts_bounds`]. `None` when they give none.
    #[must_use]
    pub fn parts_bound(&self, parts: &[ObjectId]) -> Option<([f64; 3], [f64; 3])> {
        self.parts_bounds(parts).map(|boxes| hull(&boxes))
    }

    /// The boxes a whole whose body is the union of `parts` but could not
    /// be composed lies within the union of, in world metres: each meshed
    /// part's mesh box grown by its chord deviation and each unmeasured
    /// part's declared boxes ([`Self::with_unmeasured_bounds`]); a bodiless
    /// part adds nothing.
    ///
    /// `None` when any part is unbounded (unmeasured without a bound,
    /// undescribed, or with an invalid deviation) or none occupies
    /// material: the whole may then be anywhere. Hand the result to
    /// [`Self::with_unmeasured_bounds`] for the whole.
    #[must_use]
    pub fn parts_bounds(&self, parts: &[ObjectId]) -> Option<Vec<([f64; 3], [f64; 3])>> {
        for part in parts {
            self.ask(part);
        }
        let mut boxes = Vec::new();
        for part in parts {
            if self.data.meshes.contains_key(part) {
                boxes.push(self.enclosing_extent(part)?);
            } else if self.is_unmeasured(part) {
                boxes.extend_from_slice(self.unmeasured_bound(part)?);
            } else if !self.data.bodiless.contains(part) {
                return None;
            }
        }
        (!boxes.is_empty()).then_some(boxes)
    }

    /// The closed solid a whole whose body is the union of `parts` but could
    /// not be composed lies within, and its chord deviation, `None` when exact
    /// (#569): each meshed part's body and each unmeasured part's enclosure
    /// ([`Self::with_unmeasured_enclosure`]), side by side as a composed
    /// body's are, within the largest deviation of theirs. A bodiless part adds
    /// nothing.
    ///
    /// `None` when any part has neither, has an open mesh or an invalid
    /// deviation, or none occupies material. Hand the result to
    /// [`Self::with_unmeasured_enclosure`] for the whole.
    #[must_use]
    pub fn parts_enclosure(&self, parts: &[ObjectId]) -> Option<(TriMesh, Option<f64>)> {
        let tolerance = axiolid_core::Tolerance::new(1.0e-9, 1.0e-9).ok()?;
        let (mut positions, mut indices) = (Vec::new(), Vec::new());
        let mut deviation = 0.0_f64;
        for part in parts {
            self.ask(part);
            let (mesh, d) = if let Some(mesh) = self.data.meshes.get(part) {
                (mesh, self.deviation(part)?)
            } else if let Some(enclosure) = self.enclosure(part) {
                (&enclosure.mesh, enclosure.deviation)
            } else if self.data.bodiless.contains(part) {
                continue;
            } else {
                return None;
            };
            if !axiolid_mesh::audit_mesh(mesh, tolerance).is_closed_two_manifold() {
                return None;
            }
            let offset = u32::try_from(positions.len()).ok()?;
            positions.extend(mesh.positions.iter().copied());
            for index in &mesh.indices {
                indices.push(index.checked_add(offset)?);
            }
            deviation = deviation.max(d);
        }
        (!indices.is_empty()).then(|| {
            let deviation = (deviation > 0.0).then_some(deviation);
            (TriMesh::new(positions, indices), deviation)
        })
    }

    /// Registers a whole with no body of its own, measured as the union of
    /// its parts ([`Self::compose`]): its mesh, exactness, exact body and
    /// vertical bounds are the union's, and its identity stays its own.
    ///
    /// The whole and each of its parts (at any depth) then share material,
    /// so they never form a pair ([`Self::shares_body`]).
    #[must_use]
    pub fn with_composed_body(mut self, whole: ObjectId, body: ComposedBody) -> Self {
        self.data_mut().unmeasured.remove(&whole);
        self.data_mut().shapeless.remove(&whole);
        self.data_mut().bodiless.remove(&whole);
        self = match body.deviation {
            None => self.with_mesh(whole.clone(), body.mesh),
            Some(deviation) => {
                let tessellated = self.with_tessellated_mesh(whole.clone(), body.mesh, deviation);
                // Parts certified closer than the largest deviation keep
                // the union's extent as close.
                match body.height {
                    Some(height) => tessellated.with_vertical_extent_bounds(whole.clone(), height),
                    None => tessellated,
                }
            }
        };
        if let Some(exact) = body.exact {
            self = self.with_exact_body(whole.clone(), exact);
        }
        self.data_mut().compositions.insert(
            whole,
            Arc::new(Composition {
                parts: body.parts,
                pieces: body.pieces,
            }),
        );
        self
    }

    /// The parts a whole measured through its parts was registered with,
    /// in identity order; `None` for any other object.
    #[must_use]
    pub fn parts_of(&self, whole: &ObjectId) -> Option<&[ObjectId]> {
        self.ask(whole);
        self.data
            .compositions
            .get(whole)
            .map(|composition| composition.parts.as_slice())
    }

    /// The objects whose own bodies make up `object`: its pieces when it is
    /// measured through its parts, the object itself otherwise.
    pub(crate) fn pieces<'a>(&'a self, object: &'a ObjectId) -> Vec<&'a ObjectId> {
        self.ask(object);
        match self.data.compositions.get(object) {
            Some(composition) => composition.pieces.iter().collect(),
            None => vec![object],
        }
    }

    /// Declares that `host`'s registered body already carries the voids of
    /// `openings`, as the source states, so nothing was subtracted for them.
    ///
    /// The body is measured as registered; this records only how it was
    /// obtained, for the evidence of every measurement of it (the locator
    /// suffix `;applied-openings:<host>=<opening>+...`). The source's
    /// reason is the host's to report. An empty list records nothing.
    #[must_use]
    pub fn with_applied_openings(mut self, host: ObjectId, mut openings: Vec<ObjectId>) -> Self {
        openings.sort();
        openings.dedup();
        if openings.is_empty() {
            self.data_mut().applied_openings.remove(&host);
        } else {
            self.data_mut().applied_openings.insert(host, openings);
        }
        self
    }

    /// The openings whose voids `host`'s body already carries, in identity
    /// order ([`Self::with_applied_openings`]); `None` when none was
    /// declared.
    #[must_use]
    pub fn applied_openings(&self, host: &ObjectId) -> Option<&[ObjectId]> {
        self.ask(host);
        self.data.applied_openings.get(host).map(Vec::as_slice)
    }

    /// Declares that the host subtracted `openings`, each voiding a whole
    /// measured through its parts, from `object`'s registered body: from a
    /// part's own body where the opening cuts it, and so from the body of
    /// every whole that part is a piece of.
    ///
    /// The body is measured as registered; this records only how it was
    /// obtained, for the evidence of every measurement of it (the locator
    /// suffix `;whole-openings:<object>=<opening>+...`). An empty list
    /// records nothing.
    #[must_use]
    pub fn with_whole_openings(mut self, object: ObjectId, mut openings: Vec<ObjectId>) -> Self {
        openings.sort();
        openings.dedup();
        if openings.is_empty() {
            self.data_mut().whole_openings.remove(&object);
        } else {
            self.data_mut().whole_openings.insert(object, openings);
        }
        self
    }

    /// The wholes' openings subtracted from `object`'s body, in identity
    /// order ([`Self::with_whole_openings`]); `None` when none was
    /// declared.
    #[must_use]
    pub fn whole_openings(&self, object: &ObjectId) -> Option<&[ObjectId]> {
        self.ask(object);
        self.data.whole_openings.get(object).map(Vec::as_slice)
    }

    /// The suffix an evidence locator carries about how the bodies of
    /// `objects` were obtained, empty when there is nothing to state: for
    /// each object measured as the solid of its void
    /// ([`Self::with_void`]) `;void:<object>`, for
    /// each object measured through its parts `;union:<object>=<n>-parts`,
    /// so the evidence states that its body is the union of them, and for
    /// each host whose body already carries openings
    /// `;applied-openings:<host>=<opening>+<opening>`, and for each body
    /// some wholes' openings were subtracted from
    /// `;whole-openings:<object>=<opening>+<opening>`.
    pub(crate) fn body_note(&self, objects: &[&ObjectId]) -> String {
        let mut note = String::new();
        for object in objects {
            self.ask(object);
            if self.data.voids.contains_key(*object) {
                append(&mut note, &locator!(";void:{object}", object));
            }
            if let Some(parts) = self.parts_of(object) {
                append(
                    &mut note,
                    &locator!(";union:{object}={parts}-parts", object, parts = parts.len()),
                );
            }
            if let Some(openings) = self.applied_openings(object) {
                let openings: Vec<String> = openings.iter().map(ToString::to_string).collect();
                append(
                    &mut note,
                    &locator!(
                        ";applied-openings:{object}={openings}",
                        object,
                        openings = openings.listed("+")
                    ),
                );
            }
            if let Some(openings) = self.whole_openings(object) {
                let openings: Vec<String> = openings.iter().map(ToString::to_string).collect();
                append(
                    &mut note,
                    &locator!(
                        ";whole-openings:{object}={openings}",
                        object,
                        openings = openings.listed("+")
                    ),
                );
            }
        }
        note
    }

    /// Whether two distinct objects' bodies share material: one is a whole
    /// measured through its parts and the other one of those parts, at any
    /// depth, or both are wholes holding a part in common.
    #[must_use]
    pub fn shares_body(&self, first: &ObjectId, second: &ObjectId) -> bool {
        if first == second {
            return false;
        }
        let first_pieces = self.in_plan(first).pieces(first);
        let second_pieces: BTreeSet<&ObjectId> =
            self.in_plan(second).pieces(second).into_iter().collect();
        // A part is its own only piece and an inner whole's pieces are among
        // the outer whole's, so one common piece decides every case.
        first_pieces
            .iter()
            .any(|piece| second_pieces.contains(piece))
    }

    /// Every registered object and its mesh, in identity order.
    pub(crate) fn objects(&self) -> impl Iterator<Item = (&ObjectId, &TriMesh)> {
        self.ask_all();
        self.data.meshes.iter()
    }
}

/// An axis-aligned `(min, max)` extent in metres.
pub(crate) type Extent = ([f64; 3], [f64; 3]);

/// The box of nothing: apart from every other ([`extent_gap`]).
pub(crate) const NOWHERE: Extent = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);

/// The most boxes an unmeasured object's bound keeps apart
/// ([`AxiolidGeometry::with_unmeasured_bounds`]); more are joined into one.
pub(crate) const MAX_BOUND_BOXES: usize = 256;

/// The box around `boxes`; `boxes` must not be empty.
pub(crate) fn hull(boxes: &[Extent]) -> Extent {
    boxes
        .iter()
        .skip(1)
        .fold(boxes[0], |(min, max), (low, high)| {
            (
                std::array::from_fn(|axis| min[axis].min(low[axis])),
                std::array::from_fn(|axis| max[axis].max(high[axis])),
            )
        })
}

/// A closed solid an unmeasured body lies within
/// ([`AxiolidGeometry::with_unmeasured_enclosure`]).
#[derive(Debug)]
pub(crate) struct Enclosure {
    /// The solid's mesh, within `deviation` of it.
    pub(crate) mesh: TriMesh,
    /// Zero when the mesh is the solid.
    pub(crate) deviation: f64,
    /// The solid's certified elevations, where known.
    pub(crate) height: Option<VerticalExtentBounds>,
}

impl Enclosure {
    /// Where the solid's lowest and highest points lie: the mesh's,
    /// widened by its deviation and narrowed by the certified elevations.
    pub(crate) fn vertical_bounds(&self) -> Option<VerticalBounds> {
        let (min, max) = mesh_extent(&self.mesh)?;
        let d = self.deviation;
        let mut bounds = VerticalBounds {
            bottom: (min[2] - d, min[2] + d),
            top: (max[2] - d, max[2] + d),
        };
        if let Some(height) = self.height {
            bounds.bottom.0 = bounds.bottom.0.max(height.outer.0);
            bounds.top.1 = bounds.top.1.min(height.outer.1);
        }
        Some(bounds)
    }
}

/// Certified bounds on the elevations of a tessellated body's true solid,
/// in world metres, for [`AxiolidGeometry::with_vertical_extent_bounds`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VerticalExtentBounds {
    /// `(low, high)`: the solid lies at or above `low` and at or below
    /// `high`.
    pub outer: (f64, f64),
    /// `(bottom, top)`, where known: the solid's lowest point lies at or
    /// below `bottom` and its highest at or above `top`.
    pub inner: Option<(f64, f64)>,
}

/// Where a body's true lowest (`bottom`) and highest (`top`) points lie,
/// each as `(low, high)` elevations in metres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct VerticalBounds {
    pub(crate) bottom: (f64, f64),
    pub(crate) top: (f64, f64),
}

impl VerticalBounds {
    /// Whether the body surely stays out of the open band `low < z < high`,
    /// up to `slack` at either limit: it ends at or below `low`, or begins
    /// at or above `high`, whichever reading of its bounds is true.
    pub(crate) fn clear_of(&self, low: f64, high: f64, slack: f64) -> bool {
        self.top.1 <= low + slack || self.bottom.0 >= high - slack
    }
}

/// The extent of a mesh's positions; `None` for an empty mesh.
pub(crate) fn mesh_extent(mesh: &TriMesh) -> Option<Extent> {
    let mut positions = (0..mesh.position_count()).map(|i| mesh.position(i));
    let first = positions.next()?;
    let (min, max) = positions.fold((first, first), |(min, max), p| (min.min(p), max.max(p)));
    Some((min.to_array(), max.to_array()))
}

/// Euclidean gap between two extents, over x and y only when `plan` is set.
pub(crate) fn extent_gap(a: &Extent, b: &Extent, plan: bool) -> f64 {
    let axes = if plan { 2 } else { 3 };
    (0..axes)
        .map(|axis| {
            let gap = (b.0[axis] - a.1[axis]).max(a.0[axis] - b.1[axis]).max(0.0);
            gap * gap
        })
        .sum::<f64>()
        .sqrt()
}

/// A triangle as three points, the form the geometry primitives consume.
pub(crate) type Triangle = [axiolid_core::Point3; 3];

/// The triangles of a mesh as coordinate triples.
pub(crate) fn triangles(mesh: &TriMesh) -> Vec<Triangle> {
    (0..mesh.triangle_count())
        .map(|index| {
            let [a, b, c] = mesh.triangle(index);
            // Indices come from a foreign mesh, so a value that cannot be a
            // position index is a corrupt mesh, not something to truncate.
            [a, b, c].map(|index| {
                usize::try_from(index)
                    .ok()
                    .filter(|i| *i < mesh.position_count())
                    .map_or(Point3::ZERO, |i| mesh.position(i))
            })
        })
        .collect()
}
