//! City models placed beside the IFC models and meshed (#192).
//!
//! A city model, `CityJSON` or `CityGML`, states its geometry in map
//! coordinates, an IFC model in its own. The two meet only on the map: a city
//! model is placed where the IFC model's map conversion and the reference
//! system the city model names are one plan system by its EPSG code, and nowhere else. No coordinate is
//! converted from one reference system into another.
//!
//! **Placement.** A map point `(E, N, H)` is the reference model's
//! `(x, y, z)` with `E = E0 + s (a x - b y)`, `N = N0 + s (b x + a y)` and
//! `H = z + H0` ([`MapPlacement`], as the terrain and the context zones read
//! it), so a vertex is turned and scaled back into the model's coordinates,
//! about the local origin the bodies are measured in. The difference between
//! vertex and origin is taken on decimals and rounded once
//! ([`CityModel::shape`]), and every body is then declared within
//! [`super::placement_rounding`] of the map coordinate's magnitude: the
//! origin on the map, and the offsets the file states, are doubles of that
//! magnitude. Whether a conversion's scale applies to heights is read both
//! ways, so a body is declared within what the two differ at its height.
//!
//! **Heights.** Plan and height systems are compared apart. Where both
//! sources surely state one height system, the bodies are measured in space.
//! Where the systems differ, or either is unstated or unknown, where a body
//! stands in plan is known and how high is not: it is unmeasured for
//! everything that may need a height, within its plan box at any height, and
//! only plan distances of it are measured
//! ([`AxiolidGeometry::with_plan_bodies`]).
//!
//! **Bodies.** Each solid of the level of detail taken is a mesh of its
//! own. A face whose corners leave its plane makes the body tessellated
//! within the slab the corners span, which holds every reading of the face.
//! A body whose surfaces do not close is no solid: it is declared within a
//! distance that covers what may be missing ([`open_reach`]). A building
//! without a body of its own is the union of its parts. Rooms and stretches
//! of land occupy no material, so they are registered as voids are: measured
//! where a rule names them, an obstacle to nothing. A room whose surfaces
//! close has a shape of its own besides, which a rule about the room itself
//! measures (#707).

use crate::library::Worded as _;
use std::collections::{BTreeMap, BTreeSet};

use axiolid_core::Vec3;
use axiolid_mesh::{PolygonFace, PolygonMesh, TriMesh, audit_mesh};
use axiolid_model::{GeometryGraphBuilder, GeometryNode};
use axioval_axiolid::AxiolidGeometry;
use axioval_city::{CityModel, CityPiece, CityRole, LodChoice, Unshaped};
use axioval_engine::{
    CoordinateSystemServiceHandle, EvidenceSession, HeightsUnknown, LocalOrigin, MapPlacement,
    ReferenceSystem,
};
use axioval_ir::{ObjectId, SourceId};

use super::{
    Compiler, EXACT_REACH, Fit, GeometryReport, ModelBytes, ModelData, ON_SURFACE, OPEN_SURFACE,
    TOLERANCE, compile, kept_mesh,
};

/// A city model placed beside the reference model
/// ([`GeometryReport::placed_sources`]).
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct PlacedSource {
    /// The city model.
    pub source: SourceId,
    /// The model whose coordinates its bodies are measured in.
    pub reference: SourceId,
    /// The EPSG code of the plan system both name.
    pub plan_system: u32,
    /// The EPSG code of the height system both name; `None` where they do
    /// not surely name one, so only plan distances are measured.
    pub height_system: Option<u32>,
    /// Why the heights are not compared, or were only on the host's
    /// declaration.
    pub heights: Option<String>,
}

/// No height on Earth, in any height system, lies farther from its zero
/// than this many metres.
const ANY_HEIGHT: f64 = 1e5;

/// Whether `bytes` are a city model of any format read.
pub(super) fn is_city(bytes: &[u8]) -> bool {
    axioval_cityjson::is_city_json(bytes) || axioval_citygml::is_city_gml(bytes)
}

/// Every city model among `models`, read once.
pub(super) fn read(models: &ModelBytes) -> Result<BTreeMap<SourceId, CityModel>, String> {
    models
        .iter()
        .filter(|(_, bytes)| is_city(bytes))
        .map(|(source, bytes)| {
            let city = if axioval_cityjson::is_city_json(bytes) {
                axioval_cityjson::read_city_json(bytes).map_err(|error| error.to_string())
            } else {
                axioval_citygml::read_city_gml(bytes).map_err(|error| error.to_string())
            };
            city.map(|city| (source.clone(), city))
                .map_err(|error| message!("{document}: {error}", document = source.document, error))
        })
        .collect()
}

/// The local origin a city model placed far out is measured about when it
/// is the reference itself: whole metres beside its first vertex.
pub(super) fn origin(city: &CityModel) -> Option<LocalOrigin> {
    let [x, y, _] = city
        .anchor()
        .filter(|_| city.reach().is_none_or(|reach| reach > EXACT_REACH))?;
    LocalOrigin::new([x.floor(), y.floor()])
}

/// How map coordinates become the reference model's, less its local origin:
/// a city model's, and a point cloud's (`cloud.rs`).
pub(super) struct Placement {
    /// The local origin on the map, and the model's zero height.
    pub(super) base: [f64; 3],
    /// The map direction of the model's x axis.
    axis: [f64; 2],
    scale: f64,
    /// The largest magnitude met on the way, `0` where nothing far out is
    /// subtracted but whole metres.
    pub(super) reach: f64,
    /// Why heights are not comparable, if they are not.
    heights: Option<String>,
}

impl Placement {
    /// Of coordinates that are the reference model's own, measured about
    /// `origin`.
    pub(super) fn about(origin: LocalOrigin) -> Self {
        let [x, y] = origin.metres();
        Self {
            base: [x, y, 0.0],
            axis: [1.0, 0.0],
            scale: 1.0,
            reach: x.abs().max(y.abs()),
            heights: None,
        }
    }

    pub(super) fn apply(&self, [x, y, z]: [f64; 3]) -> Vec3 {
        let [cos, sin] = self.axis;
        #[allow(clippy::float_cmp)] // As stated, the identity rounds nothing.
        if self.axis == [1.0, 0.0] && self.scale == 1.0 {
            return Vec3::new(x, y, z);
        }
        Vec3::new(
            x.mul_add(cos, y * sin) / self.scale,
            y.mul_add(cos, -(x * sin)) / self.scale,
            z,
        )
    }

    /// How far apart the two readings of a height lie, one scaling it with
    /// the plan and one not, for a body reaching `height` metres from the
    /// model's zero.
    pub(super) fn height_slack(&self, height: f64) -> f64 {
        height * (1.0 / self.scale - 1.0).abs()
    }
}

/// The plan system a city model names, in easting and northing metres.
fn plan_system(city: &CityModel) -> Result<ReferenceSystem, String> {
    let name = city
        .reference_system()
        .ok_or("it states no coordinate reference system, so where it stands is unknown")?;
    system_named(name)
}

/// The system `name` names, in easting and northing metres.
pub(super) fn system_named(name: &str) -> Result<ReferenceSystem, String> {
    let system = ReferenceSystem::parse(name).ok_or_else(|| {
        message!(
            "its coordinate reference system `{name}` names no EPSG code that can be read",
            name
        )
    })?;
    if system.metres_per_unit().is_none() {
        return Err(message!(
            "its coordinate reference system `{name}` is none known to state easting before northing in metres",
            name
        ));
    }
    Ok(system)
}

/// Whether two sources' heights are in one system: its code, or why not and
/// whether only a missing statement leaves it open.
fn one_height(
    city: &ReferenceSystem,
    other: Result<u32, HeightsUnknown>,
    reference: &SourceId,
) -> Result<u32, (String, bool)> {
    match (city.height(), other) {
        (Some(own), Ok(other)) if own == other => Ok(own),
        (Some(own), Ok(other)) => Err((
            message!(
                "its heights are in EPSG:{own}, those of `{reference}` in EPSG:{other}",
                own,
                reference,
                other
            ),
            false,
        )),
        (None, Ok(_) | Err(HeightsUnknown::Unstated)) => Err((
            "its coordinate reference system names no height system".into(),
            true,
        )),
        (Some(_), Err(why @ HeightsUnknown::Unstated)) => {
            Err((message!("`{reference}` {why}", reference, why), true))
        }
        (_, Err(why)) => Err((message!("`{reference}` {why}", reference, why), false)),
    }
}

/// Why the heights of two sources are not surely in one system, and whether
/// only a missing statement leaves it open; else that system's code, `None`
/// where a source is compared with itself.
pub(super) type OneHeight = Result<Option<u32>, (String, bool)>;

/// How coordinates in the system `own` become those of `reference`, less
/// `origin`, and whether their heights are in one system. `same` says that
/// the coordinates are `reference`'s own.
pub(super) fn on_map(
    session: &EvidenceSession,
    cities: &BTreeMap<SourceId, CityModel>,
    (own, same): (&ReferenceSystem, bool),
    reference: &SourceId,
    origin: LocalOrigin,
) -> Result<(Placement, OneHeight), String> {
    let other_plan = |plan: u32| {
        if plan == own.plan() {
            Ok(())
        } else {
            Err(message!(
                "its coordinates are in EPSG:{plan_2}, those of `{reference}` in EPSG:{plan}, and none are converted",
                plan_2 = own.plan(),
                reference,
                plan
            ))
        }
    };
    let [x, y] = origin.metres();
    if let Some(host) = cities.get(reference) {
        let system =
            plan_system(host).map_err(|why| message!("`{reference}`: {why}", reference, why))?;
        other_plan(system.plan())?;
        let heights = if same {
            // Its own heights are one system, whatever it is called.
            Ok(own.height())
        } else {
            let other = system.height().ok_or(HeightsUnknown::Unstated);
            one_height(own, other, reference).map(Some)
        };
        let placement = Placement {
            base: [x, y, 0.0],
            axis: [1.0, 0.0],
            scale: 1.0,
            reach: 0.0,
            heights: None,
        };
        return Ok((placement, heights));
    }
    let system = session
        .service::<CoordinateSystemServiceHandle>()
        .ok_or("no coordinate-system service states where the models stand")?
        .coordinate_system(reference)
        .map_err(|error| {
            message!(
                "the coordinate system of `{reference}` cannot be read: {error}",
                reference,
                error
            )
        })?;
    let map = system.map().ok_or_else(|| {
        message!(
            "`{reference}` states no map conversion, so where it stands is unknown",
            reference
        )
    })?;
    let target = map
        .target()
        .and_then(ReferenceSystem::parse)
        .ok_or_else(|| {
            message!(
                "the map conversion of `{reference}` names {name}",
                reference,
                name = map.target().map_or_else(
                    || "no reference system".into(),
                    |name| message!("`{name}`, no EPSG code that can be read", name)
                )
            )
        })?;
    other_plan(target.plan())?;
    let conversion = MapPlacement::of(&system, None).map_err(|refusal| {
        message!(
            "`{reference}` cannot be placed on the map: {refusal}",
            reference,
            refusal
        )
    })?;
    let [east, north] = conversion.to_map([x, y]);
    let [east_0, north_0, height] = conversion.offset_metres();
    let placement = Placement {
        base: [east, north, height],
        axis: conversion.x_axis(),
        scale: conversion.scale(),
        reach: [east_0, north_0, height, east, north, x, y]
            .into_iter()
            .fold(0.0, |most, value| most.max(value.abs())),
        heights: None,
    };
    Ok((
        placement,
        one_height(own, map.heights(), reference).map(Some),
    ))
}

/// Places `source` in the coordinates of `reference`, less `origin`.
fn place(
    session: &EvidenceSession,
    cities: &BTreeMap<SourceId, CityModel>,
    (source, reference): (&SourceId, &SourceId),
    origin: LocalOrigin,
    declared: bool,
) -> Result<(Placement, PlacedSource), String> {
    let city = &cities[source];
    let own = plan_system(city)?;
    let (mut placement, heights) = on_map(
        session,
        cities,
        (&own, source == reference),
        reference,
        origin,
    )?;
    // Among city models nothing far out is subtracted but whole metres.
    if !cities.contains_key(reference) {
        let reach = city
            .reach()
            .ok_or("its coordinates are out of the range measured in")?;
        placement.reach = placement.reach.max(reach);
    }
    let mut placed = PlacedSource {
        source: source.clone(),
        reference: reference.clone(),
        plan_system: own.plan(),
        height_system: None,
        heights: None,
    };
    match heights {
        Ok(system) => placed.height_system = system,
        Err((why, true)) if declared => {
            placed.heights = Some(message!("{why}; taken as one as declared", why));
        }
        Err((why, _)) => {
            placed.heights = Some(why.clone());
            placement.heights = Some(why);
        }
    }
    Ok((placement, placed))
}

/// The city models of a session, placed.
pub(super) struct Cities {
    models: BTreeMap<SourceId, CityModel>,
    placements: BTreeMap<SourceId, Result<Placement, String>>,
    lod: LodChoice,
}

/// An object's body as measured.
struct Body {
    mesh: TriMesh,
    fit: Fit,
    /// Edges that bound one face only, where its surfaces do not close.
    open: usize,
    /// Whether it occupies material.
    material: bool,
}

/// Why an object has no body measured.
enum NoBody {
    /// The file states none.
    Shapeless(String),
    /// It cannot be measured; within the box given, if any.
    Unmeasured(String, Option<super::Extent>),
}

impl Cities {
    /// Places every model of `models` in the coordinates of `reference`
    /// less `origin`; notes each on `report`.
    pub(super) fn place(
        session: &EvidenceSession,
        models: BTreeMap<SourceId, CityModel>,
        (reference, origin): (&SourceId, LocalOrigin),
        (lod, declared): (LodChoice, bool),
        report: &mut GeometryReport,
    ) -> Self {
        let mut placements = BTreeMap::new();
        for source in models.keys() {
            let placement = place(session, &models, (source, reference), origin, declared);
            if let Ok((_, placed)) = &placement
                && source != reference
            {
                report.placed_sources.push(placed.clone());
            }
            placements.insert(source.clone(), placement.map(|(placement, _)| placement));
        }
        Self {
            models,
            placements,
            lod,
        }
    }

    /// The models, by their sources.
    pub(super) fn models(&self) -> &BTreeMap<SourceId, CityModel> {
        &self.models
    }

    pub(super) fn holds(&self, source: &SourceId) -> bool {
        self.models.contains_key(source)
    }

    /// `objects` with the parts of every city object among them, whose body
    /// may be theirs.
    pub(super) fn with_parts(&self, objects: &BTreeSet<ObjectId>) -> BTreeSet<ObjectId> {
        let mut all = objects.clone();
        let mut open: Vec<ObjectId> = objects
            .iter()
            .filter(|id| self.holds(&id.source))
            .cloned()
            .collect();
        while let Some(id) = open.pop() {
            for part in self.parts(&id) {
                if all.insert(part.clone()) {
                    open.push(part);
                }
            }
        }
        all
    }

    fn parts(&self, id: &ObjectId) -> Vec<ObjectId> {
        self.models[&id.source]
            .parts(&id.local_id)
            .into_iter()
            .map(|part| ObjectId {
                source: id.source.clone(),
                local_id: part.to_owned(),
            })
            .collect()
    }

    /// The object's own body, placed.
    fn body(&self, backend: &Compiler, id: &ObjectId) -> Result<Body, NoBody> {
        let city = &self.models[&id.source];
        let placement = match &self.placements[&id.source] {
            Ok(placement) => placement,
            Err(why) => return Err(NoBody::Unmeasured(why.clone(), None)),
        };
        let role = city.role(&id.local_id).unwrap_or(CityRole::Material);
        let shape =
            city.shape(&id.local_id, self.lod, placement.base)
                .map_err(|why| match why {
                    Unshaped::NoBody(why) => NoBody::Shapeless(why),
                    Unshaped::OtherLod(why) | Unshaped::Unreadable(why) => {
                        NoBody::Unmeasured(why, None)
                    }
                })?;
        let has_solid = shape.pieces.iter().any(|piece| piece.solid);
        let mut meshes = Vec::new();
        let mut deviation: Option<f64> = None;
        let mut open = 0;
        let mut closed_solid = false;
        let mut boxed: Option<super::Extent> = None;
        let refused = |why: String, boxed: Option<super::Extent>| NoBody::Unmeasured(why, boxed);
        let placed: Vec<(CityPiece, Vec<Vec3>)> = shape
            .pieces
            .into_iter()
            .map(|piece| {
                let points = piece
                    .positions
                    .iter()
                    .map(|point| placement.apply(*point))
                    .collect();
                (piece, points)
            })
            .collect();
        for point in placed.iter().flat_map(|(_, points)| points) {
            let point = [point.x, point.y, point.z];
            let (min, max) = boxed.get_or_insert((point, point));
            for axis in 0..3 {
                min[axis] = min[axis].min(point[axis]);
                max[axis] = max[axis].max(point[axis]);
            }
        }
        let slack = boxed.map_or(0.0, |(min, max)| {
            placement.height_slack(min[2].abs().max(max[2].abs()))
        });
        // Of a body refused below, whose stated faces lie within the box.
        let bound = boxed.map(|(min, max)| {
            let grow = slack + super::placement_rounding(placement.reach);
            (min.map(|v| v - grow), max.map(|v| v + grow))
        });
        for (piece, points) in &placed {
            let width = widest_slab(piece, points);
            let (mesh, fit) = compiled(backend, piece, points, placement.reach)
                .map_err(|why| refused(why, bound))?;
            let mut within = match fit {
                Fit::Exact => 0.0,
                Fit::Within(bound) => bound,
            }
            .max(if width > ON_SURFACE {
                width + super::placement_rounding(placement.reach)
            } else {
                0.0
            }) + slack;
            let closed = audit_mesh(&mesh, TOLERANCE).is_closed_two_manifold();
            closed_solid |= piece.solid && closed;
            // Land is its surface. Loose surfaces beside a closed solid (an
            // overhang, a dish) are surfaces of a body that is there.
            if role != CityRole::Land && !closed && (piece.solid || !closed_solid) {
                let (edges, reach) = open_reach(piece, points);
                open += edges;
                within += reach;
            }
            if within > 0.0 {
                deviation = Some(deviation.unwrap_or(0.0).max(within.next_up()));
            }
            meshes.push(mesh);
        }
        let mesh = match meshes.len() {
            1 => meshes.remove(0),
            _ => axiolid_mesh::compose(&meshes),
        };
        Ok(Body {
            mesh,
            fit: deviation.map_or(Fit::Exact, Fit::Within),
            open,
            material: match role {
                CityRole::Material => true,
                CityRole::Land => has_solid,
                CityRole::Space | CityRole::Group => false,
            },
        })
    }

    /// Why the heights of `id`'s model are not comparable, if they are not.
    fn no_height(&self, id: &ObjectId) -> Option<&str> {
        self.placements[&id.source]
            .as_ref()
            .ok()
            .and_then(|placement| placement.heights.as_deref())
    }

    /// Meshes every city object of `objects` and registers it on
    /// `geometry`; those not in `wanted` are left to `left_out`.
    pub(super) fn register(
        &self,
        backend: &Compiler,
        objects: &[&ObjectId],
        (wanted, left_out): (Option<&BTreeSet<ObjectId>>, &mut BTreeSet<ObjectId>),
        geometry: AxiolidGeometry,
        (report, keep): (&mut GeometryReport, bool),
        fingerprint: impl Fn(&SourceId) -> String,
    ) -> AxiolidGeometry {
        let mut sets = Sets {
            space: geometry,
            plan: None,
        };
        // Objects without a body of their own, whose parts may give one.
        let mut wholes: Vec<(&ObjectId, String)> = Vec::new();
        for &id in objects.iter().filter(|id| self.holds(&id.source)) {
            let city = &self.models[&id.source];
            let role = city.role(&id.local_id).unwrap_or(CityRole::Material);
            if role == CityRole::Group {
                let members: Vec<ObjectId> = city
                    .children(&id.local_id)
                    .map(|member| ObjectId {
                        source: id.source.clone(),
                        local_id: member.to_owned(),
                    })
                    .collect();
                sets.change(|set| set.with_no_body(id.clone()).with_group(id.clone(), members));
                report.no_body += 1;
                continue;
            }
            if wanted.is_some_and(|wanted| !wanted.contains(id)) {
                left_out.insert(id.clone());
                continue;
            }
            match self.body(backend, id) {
                Ok(body) => {
                    if body.open > 0 {
                        report
                            .model_data
                            .push(self.open_surface(id, &body, &fingerprint));
                    }
                    let open = (body.open > 0).then(|| {
                        message!(
                            "its surfaces do not close into a solid ({open} edge(s) bound one face only)",
                            open = body.open
                        )
                    });
                    let height = self.no_height(id);
                    sets.add(id, body, height, self.zero(id), (report, keep));
                    if role == CityRole::Space {
                        sets.change(|set| match open {
                            Some(why) => set.with_unshaped_room(id.clone(), why),
                            None => set.with_room(id.clone()),
                        });
                    }
                }
                Err(NoBody::Shapeless(why)) if role == CityRole::Material => {
                    wholes.push((id, why));
                }
                Err(NoBody::Shapeless(why) | NoBody::Unmeasured(why, _))
                    if role != CityRole::Material =>
                {
                    sets.change(|set| {
                        let set = set.with_unmeasured_void(id.clone(), why);
                        if role == CityRole::Space {
                            set.with_room(id.clone())
                        } else {
                            set
                        }
                    });
                    report.no_body += 1;
                }
                Err(NoBody::Shapeless(why)) => {
                    sets.unmeasured(id, why, None, report);
                }
                Err(NoBody::Unmeasured(why, bound)) => {
                    let bound = bound.map(|bound| match self.no_height(id) {
                        Some(_) => any_height(bound, self.zero(id)),
                        None => bound,
                    });
                    sets.unmeasured(id, why, bound.map(|bound| vec![bound]), report);
                }
            }
        }
        for (id, why) in self.inner_first(wholes) {
            let parts = self.parts(id);
            if parts.is_empty() {
                report.unmeasured.push((id.clone(), why.clone()));
                sets.change(|set| set.with_shapeless(id.clone(), why));
                continue;
            }
            sets.compose(
                (id, &why),
                &parts,
                self.no_height(id),
                self.zero(id),
                (report, keep),
            );
        }
        sets.finish()
    }

    /// The city model's zero height in the reference's coordinates.
    fn zero(&self, id: &ObjectId) -> f64 {
        self.placements[&id.source]
            .as_ref()
            .map_or(0.0, |placement| -placement.base[2])
    }

    /// `wholes`, each after every whole among its parts.
    fn inner_first<'a>(&self, wholes: Vec<(&'a ObjectId, String)>) -> Vec<(&'a ObjectId, String)> {
        let mut open: BTreeMap<&ObjectId, String> = wholes.into_iter().collect();
        let mut ordered = Vec::with_capacity(open.len());
        while let Some((&start, _)) = open.first_key_value() {
            // Parents never lead back to a child, so this ends.
            let mut path = vec![start];
            while let Some(&at) = path.last() {
                let inner = self
                    .parts(at)
                    .into_iter()
                    .find_map(|part| open.get_key_value(&part).map(|(id, _)| *id));
                if let Some(inner) = inner {
                    path.push(inner);
                } else {
                    path.pop();
                    if let Some(why) = open.remove(at) {
                        ordered.push((at, why));
                    }
                }
            }
        }
        ordered
    }

    fn open_surface(
        &self,
        id: &ObjectId,
        body: &Body,
        fingerprint: &impl Fn(&SourceId) -> String,
    ) -> ModelData {
        let within = match body.fit {
            Fit::Exact => 0.0,
            Fit::Within(within) => within,
        };
        let kind = self.models[&id.source]
            .kind(&id.local_id)
            .unwrap_or_default();
        ModelData {
            code: OPEN_SURFACE,
            message: message!(
                "`{id}` {kind} has surfaces that do not close into a solid ({open} edge(s) bound one face only), so its body is known within {within:.2} m of them",
                id = id.local_id,
                kind,
                open = body.open,
                within
            ),
            locator: format!(
                "{}:{}:open-surface:{}",
                self.models[&id.source].format().key,
                fingerprint(&id.source),
                id.local_id
            ),
        }
    }
}

/// The geometry set being filled, and the bodies placed in plan alone.
struct Sets {
    space: AxiolidGeometry,
    plan: Option<AxiolidGeometry>,
}

impl Sets {
    fn change(&mut self, change: impl FnOnce(AxiolidGeometry) -> AxiolidGeometry) {
        self.space = change(std::mem::take(&mut self.space));
    }

    /// Registers a body, in space or, where `no_height` says why its height
    /// is unknown, in plan alone.
    fn add(
        &mut self,
        id: &ObjectId,
        body: Body,
        no_height: Option<&str>,
        zero: f64,
        (report, keep): (&mut GeometryReport, bool),
    ) {
        if let Some(why) = no_height {
            self.change(|set| no_heights(set, id, &body, zero, why, report));
            self.plan = Some(add(self.plan.take().unwrap_or_default(), id, body));
            return;
        }
        count(report, &body);
        if keep {
            self.keep(id, &body.mesh, report);
        }
        self.change(|set| add(set, id, body));
    }

    fn keep(&self, id: &ObjectId, mesh: &TriMesh, report: &mut GeometryReport) {
        if let Some(kept) = kept_mesh(mesh, self.space.local_origin(&id.source)) {
            report.meshes.insert(id.clone(), kept);
        }
    }

    fn unmeasured(
        &mut self,
        id: &ObjectId,
        why: String,
        bounds: Option<Vec<super::Extent>>,
        report: &mut GeometryReport,
    ) {
        report.unmeasured.push((id.clone(), why.clone()));
        self.change(|set| {
            let set = set.with_unmeasured(id.clone(), why);
            match bounds {
                Some(bounds) => set.with_unmeasured_bounds(id.clone(), bounds),
                None => set,
            }
        });
    }

    /// Registers an object without a body of its own, for the reason
    /// `why`, as the union of its `parts`.
    fn compose(
        &mut self,
        (id, why): (&ObjectId, &str),
        parts: &[ObjectId],
        no_height: Option<&str>,
        zero: f64,
        (report, keep): (&mut GeometryReport, bool),
    ) {
        let union = match no_height {
            None => self.space.compose(parts),
            // Parts that are not in plan either are unmeasured in space, for
            // the reason worth reading.
            Some(_) => match &self.plan {
                Some(plan) => plan.compose(parts),
                None => self.space.compose(parts),
            },
        };
        let whole = match union {
            Ok(whole) => whole,
            Err(reason) => {
                let bounds = self.space.parts_bounds(parts);
                return self.unmeasured(
                    id,
                    message!("{why}, and {reason}", why, reason),
                    bounds,
                    report,
                );
            }
        };
        report.composed += 1;
        if let Some(reason) = no_height {
            let body = Body {
                mesh: whole.mesh().clone(),
                fit: Fit::Within(whole.deviation_metres()),
                open: 0,
                material: true,
            };
            self.change(|set| no_heights(set, id, &body, zero, reason, report));
            let plan = self.plan.take().unwrap_or_default();
            self.plan = Some(plan.with_composed_body(id.clone(), whole));
            return;
        }
        if whole.is_exact() {
            report.exact += 1;
        } else {
            report.tessellated += 1;
        }
        if keep {
            self.keep(id, whole.mesh(), report);
        }
        self.change(|set| set.with_composed_body(id.clone(), whole));
    }

    fn finish(self) -> AxiolidGeometry {
        match self.plan {
            Some(plan) => self.space.with_plan_bodies(plan),
            None => self.space,
        }
    }
}

fn count(report: &mut GeometryReport, body: &Body) {
    if !body.material {
        report.no_body += 1;
        report.voids += 1;
    } else if body.fit == Fit::Exact {
        report.exact += 1;
    } else {
        report.tessellated += 1;
    }
}

fn add(geometry: AxiolidGeometry, id: &ObjectId, body: Body) -> AxiolidGeometry {
    let (id, mesh) = (id.clone(), body.mesh);
    match (body.material, body.fit) {
        (true, Fit::Exact) => geometry.with_mesh(id, mesh),
        (true, Fit::Within(deviation)) => geometry.with_tessellated_mesh(id, mesh, deviation),
        (false, Fit::Exact) => geometry.with_void(id, mesh),
        (false, Fit::Within(deviation)) => geometry.with_tessellated_void(id, mesh, deviation),
    }
}

/// `(min, max)` at any height a body of the city model may stand at, its
/// zero at `zero`.
fn any_height((mut min, mut max): super::Extent, zero: f64) -> super::Extent {
    min[2] = zero - ANY_HEIGHT;
    max[2] = zero + ANY_HEIGHT;
    (min, max)
}

/// Declares `id` placed in plan but at no known height.
fn no_heights(
    geometry: AxiolidGeometry,
    id: &ObjectId,
    body: &Body,
    zero: f64,
    why: &str,
    report: &mut GeometryReport,
) -> AxiolidGeometry {
    let reason = message!(
        "its height is unknown, and only plan distances of it are measured: {why}",
        why
    );
    if !body.material {
        report.no_body += 1;
        return geometry.with_unmeasured_void(id.clone(), reason);
    }
    report.unmeasured.push((id.clone(), reason.clone()));
    let geometry = geometry.with_unmeasured(id.clone(), reason);
    let grow = match body.fit {
        Fit::Exact => 0.0,
        Fit::Within(deviation) => deviation,
    };
    match super::mesh_box(&body.mesh) {
        Some((min, max)) => {
            let (min, max) = any_height((min.map(|v| v - grow), max.map(|v| v + grow)), zero);
            geometry.with_unmeasured_bound(id.clone(), min, max)
        }
        None => geometry,
    }
}

/// One piece's faces compiled into a mesh over its own positions.
fn compiled(
    backend: &Compiler,
    piece: &CityPiece,
    points: &[Vec3],
    reach: f64,
) -> Result<(TriMesh, Fit), String> {
    let mut builder = GeometryGraphBuilder::new();
    let node = builder
        .push(GeometryNode::PolygonMesh(PolygonMesh {
            positions: points.to_vec(),
            faces: piece
                .polygons
                .iter()
                .map(|polygon| PolygonFace {
                    outer: polygon.outer.clone(),
                    holes: polygon.holes.clone(),
                })
                .collect(),
        }))
        .map_err(|error| {
            message!(
                "its faces cannot be meshed: {error}",
                error = error.worded()
            )
        })?;
    let graph = builder.finish(vec![node]).map_err(|error| {
        message!(
            "its faces cannot be meshed: {error}",
            error = error.worded()
        )
    })?;
    compile(backend, &graph, node, reach)
}

/// The width of the widest slab a face's corners span about its plane (the
/// normal its rings' areas give): zero for a planar face, but for rounding.
///
/// Every reading of a face whose corners leave its plane (any triangulation
/// of its corners, the face pressed flat) lies between the slab's sides, so
/// no point of one is farther than the width from the mesh along the normal.
/// The compiler reports the same only past its tolerance.
fn widest_slab(piece: &CityPiece, points: &[Vec3]) -> f64 {
    let mut widest = 0.0_f64;
    for polygon in &piece.polygons {
        let corner = |index: u32| points[index as usize];
        let first = corner(polygon.outer[0]);
        let mut normal = Vec3::ZERO;
        for (index, &from) in polygon.outer.iter().enumerate() {
            let to = polygon.outer[(index + 1) % polygon.outer.len()];
            normal += (corner(from) - first).cross(corner(to) - first);
        }
        let length = normal.length();
        if length <= 0.0 {
            // No area: the compiler refuses the face.
            continue;
        }
        let (mut low, mut high) = (0.0_f64, 0.0_f64);
        for &index in polygon.rings().flatten() {
            let off = (corner(index) - first).dot(normal) / length;
            low = low.min(off);
            high = high.max(off);
        }
        widest = widest.max(high - low);
    }
    widest
}

/// How many edges of `piece` bound one face only, and how far from its
/// surfaces those of the body it stands for may reach.
///
/// Where surfaces do not close, a face is missing. It is planar, so it lies
/// in the convex hull of its corners, which are ends of the open edges it
/// closes. Every point of the hull of a set of points lies within the radius
/// of the least ball round them of one of them, and half the diagonal of
/// their box is no less. Which open edges one face closes is not stated, so
/// the box round all of them is taken. A corner all of whose faces are
/// missing is stated nowhere in the file, and nothing can tell it is.
///
/// Which side is inside is not stated either. No bound covers that: whatever
/// needs an inside (a volume, a containment, a clash) refuses a mesh that
/// does not close, and a distance is one between surfaces.
fn open_reach(piece: &CityPiece, points: &[Vec3]) -> (usize, f64) {
    let mut uses: BTreeMap<(u32, u32), usize> = BTreeMap::new();
    for ring in piece.polygons.iter().flat_map(axioval_city::Polygon::rings) {
        for (index, &from) in ring.iter().enumerate() {
            let to = ring[(index + 1) % ring.len()];
            *uses.entry((from.min(to), from.max(to))).or_default() += 1;
        }
    }
    let half_diagonal = |indices: &mut dyn Iterator<Item = u32>| {
        let mut bounds: Option<(Vec3, Vec3)> = None;
        for index in indices {
            let point = points[index as usize];
            let (min, max) = bounds.get_or_insert((point, point));
            *min = min.min(point);
            *max = max.max(point);
        }
        bounds.map_or(Vec3::ZERO, |(min, max)| (max - min) * 0.5)
    };
    let open: Vec<(u32, u32)> = uses
        .iter()
        .filter(|(_, uses)| *uses % 2 == 1)
        .map(|(edge, _)| *edge)
        .collect();
    let missing = half_diagonal(&mut open.iter().flat_map(|(from, to)| [*from, *to])).length();
    (open.len(), missing)
}
