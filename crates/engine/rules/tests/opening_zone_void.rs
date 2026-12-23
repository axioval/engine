//! `opening-zone` on openings whose body is not one straight extrusion (a
//! face set, as a Reference View authors them, #473): placed from their
//! measured void, held to the same openings stated as extrusions and to
//! distances worked out from the invented sizes.
#![allow(missing_docs)]

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use axioval_engine::{
    BodySurface, CapabilityEvaluation, CapabilityRegistry, GeometryFidelity, LocalOrigin,
    LocalOrigins, Measurement, MemberValue, MetricDirection, MetricFrame, MetricPoint,
    ObjectBounds, ObjectFrame, ObjectFrameError, ObjectFrameService, ObjectFrameServiceHandle,
    ObjectFront, ProximityError, ProximityEvidence, ProximityRequest, ProximityService,
    ProximityServiceHandle, ServiceRegistry, SourceSnapshot, measured_members,
};
use axioval_ir::contract::{ParameterValue, TableRow};
use axioval_ir::{
    BODY_SET, Evidence, NotEvaluatedReason, ObjectId, PropertyValue, QuantityDimension,
};
use axioval_rules::OpeningZone;
use common::{Model, findings, id, kind, rule, selector, source, string, strings, unevaluated};

const ID: &str = "axioval:capability.opening-zone";

/// `opening-zone` as it runs, held to its reference on every evaluation.
static HELD: common::Held = common::Held(&OpeningZone, &axioval_rules::reference::OpeningZone);

type Vector = [f64; 3];
type Parameter = (&'static str, ParameterValue);

/// The wall's height and thickness, and its length on the face y = 0.
const HEIGHT: f64 = 3.0;
const THICK: f64 = 0.2;
const LENGTH: f64 = 5.0;

/// A closed surface and how true it is.
type Surface = (Vec<Vector>, Vec<[u32; 3]>, GeometryFidelity);

/// The surfaces a host measured, each object's own; as its voids alone when
/// `voids`, as the bridge registers openings.
#[derive(Clone, Default)]
struct Surfaces {
    bodies: BTreeMap<ObjectId, Surface>,
    /// The wall's own, material in either view.
    wall: Option<Surface>,
    voids: bool,
}

impl ProximityService for Surfaces {
    fn bounds(&self, _: &ObjectId) -> Result<ObjectBounds, ProximityError> {
        Err(ProximityError::Unavailable)
    }

    fn measure_proximity(&self, _: &ProximityRequest) -> Result<ProximityEvidence, ProximityError> {
        Err(ProximityError::Unavailable)
    }

    fn body_surface(&self, object: &ObjectId) -> Result<BodySurface, ProximityError> {
        let surface = match &self.wall {
            Some(wall) if object.local_id == "w" => Some(wall),
            _ if !self.voids => return Err(ProximityError::NoBody),
            _ => self.bodies.get(object),
        };
        let (positions, triangles, fidelity) = surface.ok_or(ProximityError::Unavailable)?;
        BodySurface::try_new(
            object.clone(),
            positions.clone(),
            triangles.clone(),
            *fidelity,
        )
    }
}

/// Frames for every object but those named.
struct Frames {
    snapshots: Vec<SourceSnapshot>,
    refused: Vec<&'static str>,
}

impl ObjectFrameService for Frames {
    fn source_snapshots(&self) -> &[SourceSnapshot] {
        &self.snapshots
    }

    fn object_frame(&self, object: &ObjectId) -> Result<ObjectFrame, ObjectFrameError> {
        if self.refused.contains(&object.local_id.as_str()) {
            return Err(ObjectFrameError::Unsupported("placed along a curve".into()));
        }
        let axis = |vector| MetricDirection::try_new(vector).unwrap();
        ObjectFrame::try_new(
            object.clone(),
            MetricFrame::try_new(
                MetricPoint::try_new(object.clone(), [0.0; 3]).unwrap(),
                axis([1.0, 0.0, 0.0]),
                axis([0.0, 1.0, 0.0]),
                axis([0.0, 0.0, 1.0]),
            )
            .unwrap(),
            ObjectFront::NotStated,
            Evidence::exact(source(), format!("placement:{object}")),
        )
    }
}

/// Where the wall stands: a turn about the vertical, a tilt about its own
/// length, and its origin.
#[derive(Clone, Copy, Debug)]
struct Site {
    turn: (f64, f64),
    tilt: (f64, f64),
    origin: Vector,
    /// Whether the host measures it about a local origin near it.
    local: bool,
    /// Whether the file rounds its face sets' points to the micrometre.
    rounded: bool,
}

const HERE: Site = Site {
    turn: (0.0, 1.0),
    tilt: (0.0, 1.0),
    origin: [0.0; 3],
    local: false,
    rounded: false,
};

impl Site {
    /// The wall's axes: along it, through it and up it.
    fn axes(self) -> [Vector; 3] {
        let ((s, c), (t, u)) = (self.turn, self.tilt);
        [[c, s, 0.0], [-s * u, c * u, t], [s * t, -c * t, u]]
    }

    fn turned(self, [x, y, z]: Vector) -> Vector {
        let [along, through, up] = self.axes();
        [0, 1, 2].map(|i| along[i] * x + through[i] * y + up[i] * z)
    }

    fn world(self, point: Vector) -> Vector {
        let turned = self.turned(point);
        [0, 1, 2].map(|i| self.origin[i] + turned[i])
    }

    /// The origin the host measures about: whole metres near the wall.
    fn local_origin(self) -> [f64; 2] {
        if self.local {
            [self.origin[0].round(), self.origin[1].round()]
        } else {
            [0.0; 2]
        }
    }

    /// A wall point as the host's mesh holds it.
    fn meshed(self, point: Vector) -> Vector {
        let [east, north] = self.local_origin();
        let origin = [
            self.origin[0] - east,
            self.origin[1] - north,
            self.origin[2],
        ];
        let turned = self.turned(point);
        [0, 1, 2].map(|i| {
            let value = origin[i] + turned[i];
            if self.rounded {
                (value * 1e6).round() / 1e6
            } else {
                value
            }
        })
    }

    /// How the geometry host declares a planar mesh there.
    fn fidelity(self) -> GeometryFidelity {
        let reach = self
            .meshed([0.0; 3])
            .iter()
            .fold(0.0_f64, |most, value| most.max(value.abs()));
        if reach > 4096.0 {
            GeometryFidelity::tessellated(16.0 * f64::EPSILON * (reach + 10.0)).unwrap()
        } else {
            GeometryFidelity::Exact
        }
    }
}

/// An opening through the wall: a convex outline in its face, anticlockwise,
/// and the depths it runs between.
#[derive(Clone, Debug)]
struct Prism {
    outline: Vec<[f64; 2]>,
    depth: (f64, f64),
}

fn rectangle(x: (f64, f64), z: (f64, f64)) -> Prism {
    Prism {
        outline: vec![[x.0, z.0], [x.1, z.0], [x.1, z.1], [x.0, z.1]],
        depth: (-0.1, 0.3),
    }
}

impl Prism {
    fn spans(&self) -> [(f64, f64); 2] {
        [0, 1].map(|axis| {
            self.outline
                .iter()
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), point| {
                    (low.min(point[axis]), high.max(point[axis]))
                })
        })
    }

    /// Its closed surface, each face a fan.
    fn surface(&self, site: Site) -> (Vec<Vector>, Vec<[u32; 3]>) {
        let count = u32::try_from(self.outline.len()).unwrap();
        let positions = [self.depth.0, self.depth.1]
            .into_iter()
            .flat_map(|y| self.outline.iter().map(move |[x, z]| [*x, y, *z]))
            .map(|point| site.meshed(point))
            .collect();
        let mut triangles = Vec::new();
        for i in 1..count - 1 {
            triangles.push([0, i, i + 1]);
            triangles.push([count, count + i + 1, count + i]);
        }
        for i in 0..count {
            let next = (i + 1) % count;
            triangles.push([i, count + i, next]);
            triangles.push([next, count + i, count + next]);
        }
        (positions, triangles)
    }
}

fn length(metres: f64) -> PropertyValue {
    PropertyValue::Quantity {
        value: metres,
        dimension: QuantityDimension::Length,
    }
}

fn lengths(values: impl Iterator<Item = f64>) -> PropertyValue {
    PropertyValue::List(values.map(length).collect())
}

/// `local` as the body set states a straight extrusion along `axes[2]`.
fn extrusion(
    mut model: Model,
    local: &str,
    object_kind: &str,
    origin: Vector,
    axes: [Vector; 3],
    depth: f64,
    outline: &[[f64; 2]],
) -> Model {
    model = model
        .object(local, object_kind)
        .value(local, BODY_SET, "Count", PropertyValue::Integer(1))
        .text(local, BODY_SET, "Kind", "extrusion")
        .text(local, BODY_SET, "Profile.Type", "arbitrary-closed")
        .value(
            local,
            BODY_SET,
            "Profile.OutlineX",
            lengths(outline.iter().map(|p| p[0])),
        )
        .value(
            local,
            BODY_SET,
            "Profile.OutlineY",
            lengths(outline.iter().map(|p| p[1])),
        )
        .value(local, BODY_SET, "Extrusion.Depth", length(depth));
    for (i, axis) in ["X", "Y", "Z"].iter().enumerate() {
        model = model.value(
            local,
            BODY_SET,
            &format!("Placement.Origin{axis}"),
            length(origin[i]),
        );
        for (name, vector) in [
            ("Placement.XAxis", axes[0]),
            ("Placement.YAxis", axes[1]),
            ("Placement.ZAxis", axes[2]),
            ("Extrusion.Direction", axes[2]),
        ] {
            model = model.value(
                local,
                BODY_SET,
                &format!("{name}{axis}"),
                PropertyValue::Decimal(vector[i]),
            );
        }
    }
    model
}

/// Wall `w` in `site`: a rectangle in plan, or `mitred` at its far end, 0.2 m
/// longer on its far face; and column `c` connected to it, 0.3 m square at x
/// 2.6 to 2.9, as high as it.
fn wall(site: Site, mitred: bool) -> Model {
    let far = if mitred { LENGTH + THICK } else { LENGTH };
    let model = extrusion(
        Model::default(),
        "w",
        "wall",
        site.world([0.0; 3]),
        site.axes(),
        HEIGHT,
        &[[0.0, 0.0], [LENGTH, 0.0], [far, THICK], [0.0, THICK]],
    );
    let model = extrusion(
        model,
        "c",
        "column",
        site.world([0.0; 3]),
        site.axes(),
        HEIGHT,
        &[[2.6, 0.0], [2.9, 0.0], [2.9, 0.3], [2.6, 0.3]],
    )
    .edge("connects", "w", "c");
    if mitred {
        return model;
    }
    // A rectangle is centred on its position.
    model
        .text("w", BODY_SET, "Profile.Type", "rectangle")
        .value("w", BODY_SET, "Profile.XDim", length(LENGTH))
        .value("w", BODY_SET, "Profile.YDim", length(THICK))
        .value("w", BODY_SET, "Profile.PositionX", length(LENGTH / 2.0))
        .value("w", BODY_SET, "Profile.PositionY", length(THICK / 2.0))
}

/// The opening `prism` as an extrusion through the wall.
fn stated(model: Model, site: Site, local: &str, prism: &Prism) -> Model {
    let [along, through, up] = site.axes();
    let model = extrusion(
        model,
        local,
        "opening",
        site.world([0.0, prism.depth.0, 0.0]),
        [along, up, through],
        prism.depth.1 - prism.depth.0,
        &prism.outline,
    )
    .edge("voids", "w", local);
    let [x, z] = prism.spans();
    if prism.outline != rectangle(x, z).outline {
        return model;
    }
    model
        .text(local, BODY_SET, "Profile.Type", "rectangle")
        .value(local, BODY_SET, "Profile.XDim", length(x.1 - x.0))
        .value(local, BODY_SET, "Profile.YDim", length(z.1 - z.0))
        .value(
            local,
            BODY_SET,
            "Profile.PositionX",
            length(f64::midpoint(x.0, x.1)),
        )
        .value(
            local,
            BODY_SET,
            "Profile.PositionY",
            length(f64::midpoint(z.0, z.1)),
        )
}

/// An opening the body set states only as a face set.
fn face_set(model: Model, local: &str) -> Model {
    model
        .object(local, "opening")
        .value(local, BODY_SET, "Count", PropertyValue::Integer(1))
        .text(local, BODY_SET, "Kind", "tessellation")
        .edge("voids", "w", local)
}

fn metres(value: f64) -> ParameterValue {
    ParameterValue::Quantity {
        value,
        unit: "m".into(),
    }
}

fn evaluate(
    model: Model,
    extra: Vec<Parameter>,
    services: impl FnOnce(&mut ServiceRegistry),
) -> CapabilityEvaluation {
    let mut parameters = vec![
        ("host_path", strings(&["voids:backward"])),
        ("host_selector", selector(kind("wall"))),
        ("length_axis", string("profile-x")),
        ("height_axis", string("extrusion")),
    ];
    parameters.extend(extra);
    model.evaluate_with(&HELD, &rule(ID, kind("opening"), parameters), services)
}

/// Registers what a host measured: `surfaces` as voids, and frames for all
/// but `refused`.
fn register(
    services: &mut ServiceRegistry,
    site: Site,
    surfaces: Surfaces,
    refused: Vec<&'static str>,
) {
    let voids = Surfaces {
        voids: true,
        ..surfaces.clone()
    };
    services
        .register(ProximityServiceHandle::new(Arc::new(surfaces)).with_voids(Arc::new(voids)))
        .unwrap();
    services
        .register(ObjectFrameServiceHandle::new(Arc::new(Frames {
            snapshots: vec![SourceSnapshot::try_new(source(), "r1", "sha256:1").unwrap()],
            refused,
        })))
        .unwrap();
    services
        .register(LocalOrigins::new([(
            source(),
            LocalOrigin::new(site.local_origin()).unwrap(),
        )]))
        .unwrap();
}

/// The openings `prisms`, named `o0`, `o1`, …, judged as stated extrusions
/// and from their measured voids.
fn both(
    site: Site,
    mitred: bool,
    prisms: &[Prism],
    extra: &[Parameter],
) -> [CapabilityEvaluation; 2] {
    let mut extruded = wall(site, mitred);
    let mut meshed = wall(site, mitred);
    let mut surfaces = Surfaces::default();
    for (index, prism) in prisms.iter().enumerate() {
        let local = format!("o{index}");
        extruded = stated(extruded, site, &local, prism);
        meshed = face_set(meshed, &local);
        let (positions, triangles) = prism.surface(site);
        surfaces
            .bodies
            .insert(id(&local), (positions, triangles, site.fidelity()));
    }
    [
        evaluate(extruded, extra.to_vec(), |_| {}),
        evaluate(meshed, extra.to_vec(), |services| {
            register(services, site, surfaces, Vec::new());
        }),
    ]
}

fn sorted(evaluation: &CapabilityEvaluation) -> Vec<(String, String)> {
    let mut found = findings(evaluation);
    found.sort();
    found
}

/// `(object, message)` of every not-evaluated outcome.
fn open(evaluation: &CapabilityEvaluation) -> Vec<(String, String)> {
    evaluation
        .not_evaluated_outcomes()
        .iter()
        .map(|outcome| {
            (
                outcome
                    .object_id()
                    .map_or_else(|| "-".to_owned(), |object| object.local_id.clone()),
                outcome.message().to_owned(),
            )
        })
        .collect()
}

/// The turns, tilts and places the sweep stands walls at.
fn sites() -> Vec<Site> {
    let turn = |degrees: f64| degrees.to_radians().sin_cos();
    let mut sites = Vec::new();
    for (angle, tilt) in [
        ((0.0, 1.0), (0.0, 1.0)),
        (turn(30.0), (0.0, 1.0)),
        ((0.6, 0.8), (0.0, 1.0)),
        (turn(-107.3), (0.0, 1.0)),
        (turn(77.7), turn(12.5)),
    ] {
        for (origin, local) in [
            ([0.0; 3], false),
            ([812.37, -1433.91, 6.2], false),
            ([643_692.128_713, 5_649_156.756_632, 204.15], false),
            ([643_692.128_713, 5_649_156.756_632, 204.15], true),
        ] {
            sites.push(Site {
                turn: angle,
                tilt,
                origin,
                local,
                rounded: false,
            });
        }
    }
    sites
}

#[test]
fn a_reference_view_window_is_judged_as_the_extrusion_it_stands_for() {
    // Two windows 0.2 m apart, one 0.1 m from the wall's end; a door whose
    // side is flush with the far end; one reaching past it.
    let prisms = [
        rectangle((0.1, 1.1), (1.0, 2.2)),
        rectangle((1.3, 2.3), (1.0, 2.2)),
        rectangle((4.0, 5.0), (0.0, 2.1)),
        rectangle((4.5, 5.5), (2.2, 2.9)),
    ];
    for site in sites() {
        let [extruded, meshed] = both(
            site,
            false,
            &prisms,
            &[
                ("end_distance", metres(0.3)),
                ("opening_spacing", metres(0.3)),
                ("edge_distance", metres(0.05)),
            ],
        );
        assert!(
            unevaluated(&meshed).is_empty(),
            "{site:?}: {:?}",
            open(&meshed)
        );
        assert_eq!(sorted(&meshed), sorted(&extruded), "{site:?}");
        assert!(
            sorted(&meshed).contains(&(
                "o3".into(),
                "opening lies partly outside its host w: along its length it spans 2 m to 3 m, \
                 the host -2.5 m to 2.5 m"
                    .into()
            )),
            "{:?}",
            sorted(&meshed)
        );
    }
}

/// Every other requirement: the far edges, zones, the dimensioning table and
/// the minimum area.
#[test]
fn every_requirement_reads_a_measured_box_as_the_extrusion() {
    let table = |rows: Vec<Vec<(&str, ParameterValue)>>| ParameterValue::Table {
        value: rows
            .into_iter()
            .map(|cells| {
                cells
                    .into_iter()
                    .map(|(column, value)| (column.to_owned(), value))
                    .collect::<TableRow>()
            })
            .collect(),
    };
    let prisms = [
        rectangle((0.4, 1.4), (1.0, 2.2)),
        rectangle((1.6, 2.6), (0.7, 2.5)),
        // 0.01 m2, below the minimum area.
        rectangle((2.65, 2.75), (1.0, 1.1)),
        rectangle((3.4, 4.1), (1.0, 2.7)),
    ];
    let area = |value| ParameterValue::Quantity {
        value,
        unit: "m2".into(),
    };
    for mitred in [false, true] {
        for site in sites() {
            let [extruded, meshed] = both(
                site,
                mitred,
                &prisms,
                &[
                    ("edge_distance_maximum", metres(0.6)),
                    ("maximum_edges", string("top")),
                    ("minimum_opening_area", area(0.05)),
                    (
                        "zones",
                        table(vec![vec![
                            ("name", string("clear")),
                            ("end_minimum", metres(0.5)),
                            ("top_minimum", metres(0.4)),
                        ]]),
                    ),
                    (
                        "dimensions",
                        table(vec![
                            vec![
                                ("name", string("apart")),
                                ("source", selector(kind("opening"))),
                                ("target", selector(kind("opening"))),
                                ("direction", string("length")),
                                ("overlap", ParameterValue::Boolean { value: true }),
                                ("minimum", metres(0.5)),
                            ],
                            vec![
                                ("name", string("side")),
                                ("source", selector(kind("opening"))),
                                ("edge", string("side")),
                                ("maximum", metres(0.8)),
                            ],
                        ]),
                    ),
                ],
            );
            assert!(
                unevaluated(&meshed).is_empty(),
                "{site:?}: {:?}",
                open(&meshed)
            );
            assert_eq!(sorted(&meshed), sorted(&extruded), "{site:?}");
            assert!(sorted(&meshed).len() > 4, "{:?}", sorted(&meshed));
            assert!(sorted(&meshed).iter().all(|(object, _)| object != "o2"));
        }
    }
}

/// The host's supports, along it and in its face: one opening 0.2 m beside
/// the column, one overlapping it by 0.1 m, one well clear.
#[test]
fn supports_are_kept_clear_of_a_measured_box_as_of_the_extrusion() {
    let prisms = [
        rectangle((1.4, 2.4), (1.0, 2.2)),
        rectangle((2.8, 3.2), (1.0, 2.2)),
        rectangle((3.9, 4.4), (1.0, 2.2)),
    ];
    for site in sites() {
        let [extruded, meshed] = both(
            site,
            false,
            &prisms,
            &[
                ("support_path", strings(&["connects:either"])),
                ("support_selector", selector(kind("column"))),
                ("support_distance", metres(0.5)),
                ("support_clearance", metres(0.1)),
            ],
        );
        assert!(
            unevaluated(&meshed).is_empty(),
            "{site:?}: {:?}",
            open(&meshed)
        );
        // Known within the rounding far out, a distance reads `at most`.
        let plain = |evaluation: &CapabilityEvaluation| -> Vec<(String, String)> {
            sorted(evaluation)
                .into_iter()
                .map(|(object, message)| {
                    let message = message.replace("at most ", "").replace("at least ", "");
                    (object, message)
                })
                .collect()
        };
        assert_eq!(plain(&meshed), plain(&extruded), "{site:?}");
        assert_eq!(plain(&meshed).len(), 3, "{:?}", sorted(&meshed));
    }
}

/// A pointed opening's box is not the opening: what the box alone would
/// find stays not evaluated, naming why, and what its extents attain is
/// decided either way.
#[test]
fn a_void_that_does_not_fill_its_box_passes_by_it_but_is_never_found_by_it() {
    let pointed = |x: f64| Prism {
        outline: vec![[x, 1.0], [x + 1.0, 1.0], [x + 0.5, 2.0]],
        depth: (-0.1, 0.3),
    };
    let site = sites()[5];
    // Their extents are 0.2 m apart, and so are they, at the foot; the box
    // alone does not show it.
    let [_, near] = both(
        site,
        false,
        &[pointed(1.0), pointed(2.2)],
        &[("opening_spacing", metres(0.3))],
    );
    assert!(findings(&near).is_empty());
    assert_eq!(unevaluated(&near).len(), 2, "{:?}", open(&near));
    let [_, clear] = both(
        site,
        false,
        &[pointed(1.0), pointed(2.2)],
        &[("opening_spacing", metres(0.19))],
    );
    assert!(findings(&clear).is_empty());
    assert!(unevaluated(&clear).is_empty(), "{:?}", open(&clear));
    // Its foot is 0.1 m from the end: its own point, whatever fills the box.
    let [_, end] = both(
        site,
        false,
        &[pointed(0.1)],
        &[("end_distance", metres(0.3))],
    );
    assert_eq!(
        sorted(&end),
        [(
            "o0".to_owned(),
            "opening is 0.1 m from an end of its host w; 0.3 m required".to_owned()
        )]
    );
    // Through a mitre, its box may cross where it does not.
    let [_, mitred] = both(site, true, &[pointed(4.1)], &[]);
    assert!(findings(&mitred).is_empty());
    let left = open(&mitred);
    assert_eq!(left.len(), 1, "{left:?}");
    assert!(
        left[0].1.contains(
            "it is placed from its measured void, which is not shown to be a box along its \
             host's axes"
        ),
        "{left:?}"
    );
    // The box that is filled does cross.
    let [_, box_] = both(site, true, &[rectangle((4.1, 5.1), (1.0, 2.0))], &[]);
    assert_eq!(
        sorted(&box_),
        [(
            "o0".to_owned(),
            "opening lies partly outside its host w: it crosses the edge of the host's outline"
                .to_owned()
        )]
    );
}

/// A void meshed within 2 mm of the true one is decided clear of that doubt
/// and refused within it.
#[test]
fn a_tessellated_void_is_judged_within_its_deviation() {
    let judged = |required: f64| {
        let (positions, triangles) = rectangle((0.3, 1.3), (1.0, 2.0)).surface(HERE);
        let surfaces = Surfaces {
            bodies: BTreeMap::from([(
                id("o0"),
                (
                    positions,
                    triangles,
                    GeometryFidelity::tessellated(0.002).unwrap(),
                ),
            )]),
            ..Surfaces::default()
        };
        let evaluation = evaluate(
            face_set(wall(HERE, false), "o0"),
            vec![("end_distance", metres(required))],
            |services| register(services, HERE, surfaces, Vec::new()),
        );
        (findings(&evaluation).len(), unevaluated(&evaluation).len())
    };
    assert_eq!(judged(0.297), (0, 0));
    assert_eq!(judged(0.299), (0, 1));
    assert_eq!(judged(0.301), (0, 1));
    assert_eq!(judged(0.303), (1, 0));
}

/// A placement read from a measured void is known within bounds, so its
/// evidence is never exact.
#[test]
fn an_opening_placed_from_its_measured_void_is_inexact() {
    let [extruded, meshed] = both(
        HERE,
        false,
        &[rectangle((0.1, 1.1), (1.0, 2.0))],
        &[("end_distance", metres(0.3))],
    );
    let exact = |evaluation: &CapabilityEvaluation| {
        evaluation.findings()[0]
            .evidence
            .iter()
            .all(|evidence| evidence.exact)
    };
    assert!(exact(&extruded));
    assert!(!exact(&meshed));
}

/// An `opening_placements` item read from a measured void states its margins
/// as the extrusion's, known within bounds and never exact.
#[test]
fn a_placement_read_from_a_measured_void_is_inexact() {
    let window = rectangle((0.1, 1.1), (1.0, 2.0));
    let (positions, triangles) = window.surface(HERE);
    let surfaces = Surfaces {
        bodies: BTreeMap::from([(id("o0"), (positions, triangles, GeometryFidelity::Exact))]),
        ..Surfaces::default()
    };
    let (project, mut services) = face_set(wall(HERE, false), "o0").services();
    register(&mut services, HERE, surfaces, Vec::new());
    axioval_rules::register_builtins(CapabilityRegistry::new())
        .unwrap()
        .install_measured(&mut services, &project);
    let items = measured_members(
        &services,
        &id("o0"),
        "opening_placements;host_path=voids:backward;length_axis=profile-x;height_axis=extrusion",
    )
    .unwrap();
    assert_eq!(items.len(), 1);
    assert!(!items[0].exact);
    let margin = |field: &str| match &items[0].fields[field] {
        MemberValue::Measured(Measurement::Value { lower, upper, .. }) => (*lower, *upper),
        other => panic!("{field} is {other:?}"),
    };
    for (field, expected) in [
        ("end_distance", 0.1),
        ("edge_distance", 1.0),
        ("bottom_distance", 1.0),
        ("top_distance", 1.0),
    ] {
        let (lower, upper) = margin(field);
        assert!(
            lower <= expected && expected <= upper,
            "{field}: {lower} to {upper}"
        );
        assert!(upper - lower < 1e-9, "{field}: {lower} to {upper}");
    }
}

/// What cannot be placed names the body and what is missing.
#[test]
fn a_void_that_cannot_be_placed_says_why() {
    let window = rectangle((1.0, 2.0), (1.0, 2.0));
    let (positions, triangles) = window.surface(HERE);
    let surfaces = |triangles: Vec<[u32; 3]>| Surfaces {
        bodies: BTreeMap::from([(
            id("o0"),
            (positions.clone(), triangles, GeometryFidelity::Exact),
        )]),
        ..Surfaces::default()
    };
    let model = || face_set(wall(HERE, false), "o0");
    let refusal = |services: &dyn Fn(&mut ServiceRegistry)| {
        let evaluation = evaluate(model(), Vec::new(), services);
        assert!(findings(&evaluation).is_empty());
        let open = open(&evaluation);
        assert_eq!(open.len(), 1, "{open:?}");
        open[0].1.clone()
    };
    let named = "the opening's body is a `tessellation`, not a straight extrusion, and its void \
                 cannot be ";
    assert_eq!(
        refusal(&|_| {}),
        format!("{named}measured: no proximity service is registered")
    );
    assert_eq!(
        refusal(&|services| register(services, HERE, Surfaces::default(), Vec::new())),
        format!("{named}measured: proximity measurement is unavailable for the requested object")
    );
    assert_eq!(
        refusal(&|services| register(
            services,
            HERE,
            surfaces(triangles[1..].to_vec()),
            Vec::new()
        )),
        format!("{named}measured: its surface is not closed")
    );
    // The body set and the geometry may place a body along a curve apart.
    let framed = |refused| {
        refusal(&|services| {
            register(services, HERE, surfaces(triangles.clone()), vec![refused]);
        })
    };
    assert!(framed("o0").starts_with(&format!("{named}placed: ")));
    assert!(framed("w").starts_with("it cannot be placed in its host "));
    // An opening with no body at all is refused as before.
    let bodiless = wall(HERE, false)
        .object("o0", "opening")
        .edge("voids", "w", "o0");
    let evaluation = evaluate(bodiless, Vec::new(), |_| {});
    assert_eq!(
        open(&evaluation),
        [("o0".to_owned(), "the opening has no body".to_owned())]
    );
    assert_eq!(
        unevaluated(&evaluation),
        [("o0".to_owned(), NotEvaluatedReason::IncompleteEvidence)]
    );
}

/// An invented number sequence, the same on every run.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: u32) -> u32 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        u32::try_from(self.0 >> 33).unwrap() % sides
    }

    /// A length in `[low, low + steps * step)`.
    fn length(&mut self, low: f64, step: f64, steps: u32) -> f64 {
        low + step * f64::from(self.roll(steps))
    }
}

/// An opening of random shape, place and depth, some reaching past the wall
/// or flush with it.
fn any_prism(dice: &mut Dice) -> Prism {
    let (x, z) = (dice.length(-0.2, 0.05, 105), dice.length(-0.1, 0.05, 55));
    let (width, height) = (dice.length(0.1, 0.1, 12), dice.length(0.1, 0.1, 14));
    let outline = match dice.roll(6) {
        0..3 => rectangle((x, x + width), (z, z + height)).outline,
        // The box less a corner, a triangle, and a box turned in the face.
        3 => vec![
            [x, z],
            [x + width, z],
            [x + width, z + height * 0.6],
            [x + width * 0.4, z + height],
            [x, z + height],
        ],
        4 => vec![[x, z], [x + width, z], [x, z + height]],
        _ => {
            let (sin, cos) = 0.3_f64.sin_cos();
            [[0.0, 0.0], [width, 0.0], [width, height], [0.0, height]]
                .map(|[a, b]| [x + a * cos - b * sin, z + a * sin + b * cos])
                .to_vec()
        }
    };
    let depth = match dice.roll(4) {
        0 => (0.0, THICK),
        1 => (0.1, 0.35),
        2 => (-0.05, 0.12),
        _ => (-0.1, 0.3),
    };
    Prism { outline, depth }
}

/// The clear distance between two convex outlines, zero where they meet.
fn apart(a: &[[f64; 2]], b: &[[f64; 2]]) -> f64 {
    let edges = |ring: &[[f64; 2]]| -> Vec<([f64; 2], [f64; 2])> {
        (0..ring.len())
            .map(|i| (ring[i], ring[(i + 1) % ring.len()]))
            .collect()
    };
    let side = |(p, q): ([f64; 2], [f64; 2]), r: [f64; 2]| {
        (q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0])
    };
    // Convex outlines are apart only where an edge of one has the other on
    // its far side.
    let split = |ring: &[[f64; 2]], other: &[[f64; 2]]| {
        edges(ring)
            .into_iter()
            .any(|edge| other.iter().all(|point| side(edge, *point) <= 0.0))
    };
    if !split(a, b) && !split(b, a) {
        return 0.0;
    }
    let near = |ring: &[[f64; 2]], other: &[[f64; 2]]| {
        let mut least = f64::INFINITY;
        for (p, q) in edges(ring) {
            let along = [q[0] - p[0], q[1] - p[1]];
            for r in other {
                let t = ((r[0] - p[0]) * along[0] + (r[1] - p[1]) * along[1])
                    / (along[0] * along[0] + along[1] * along[1]);
                let t = t.clamp(0.0, 1.0);
                least = least.min((r[0] - p[0] - t * along[0]).hypot(r[1] - p[1] - t * along[1]));
            }
        }
        least
    };
    near(a, b).min(near(b, a))
}

/// What the invented sizes say of one opening: each requirement's distance
/// less what is required, below zero where it is missed.
struct Truth {
    /// How far it stays within the wall, or past what lies flush.
    within: f64,
    end: f64,
    edge: f64,
    spacing: f64,
}

const END: f64 = 0.3;
const EDGE: f64 = 0.25;
const SPACING: f64 = 0.35;

fn truth(prisms: &[Prism], index: usize, mitred: bool) -> Truth {
    let [x, z] = prisms[index].spans();
    // The wall is shortest at the least depth the opening reaches in it.
    let depth = prisms[index].depth.0.clamp(0.0, THICK);
    let far = if mitred { LENGTH + depth } else { LENGTH };
    let end = x.0.min(far - x.1);
    let edge = z.0.min(HEIGHT - z.1);
    let spacing = prisms
        .iter()
        .enumerate()
        .filter(|(other, _)| *other != index)
        .map(|(_, other)| apart(&prisms[index].outline, &other.outline))
        .fold(f64::INFINITY, f64::min);
    // Only the wall's box takes an overhang as flush, not its mitre.
    let flush = if mitred && far - x.1 < x.0.min(edge) {
        0.0
    } else {
        1e-5
    };
    Truth {
        within: end.min(edge) + flush,
        end: end - END,
        edge: edge - EDGE,
        spacing: spacing - SPACING,
    }
}

/// Openings of random shapes judged as extrusions and from their voids, in
/// walls turned, tilted and placed far out: whatever the void decides
/// agrees with the extrusion and with the invented sizes, and a box is
/// decided wherever it lies clear of a bound.
#[test]
fn measured_voids_agree_with_extrusions_wherever_the_wall_stands() {
    let mut dice = Dice(473);
    let sites = sites();
    let extra = [
        ("end_distance", metres(END)),
        ("edge_distance", metres(EDGE)),
        ("opening_spacing", metres(SPACING)),
    ];
    // Clear of what rounding may turn, 1e-9 of it a rule's own allowance.
    let (mut decided, mut boxes, mut open_boxes) = (0, 0, 0);
    for case in 0..CASES {
        let site = Site {
            rounded: case % 7 == 0,
            ..sites[case % sites.len()]
        };
        let settled = |margin: f64| margin.abs() > if site.rounded { 5e-6 } else { 1e-7 };
        let mitred = dice.roll(3) == 0;
        let prisms: Vec<Prism> = (0..=dice.roll(3)).map(|_| any_prism(&mut dice)).collect();
        let what = format!("case {case}: {site:?}, mitred {mitred}, {prisms:?}");
        let [extruded, meshed] = both(site, mitred, &prisms, &extra);
        let left: BTreeSet<String> = unevaluated(&meshed).into_iter().map(|(o, _)| o).collect();
        for index in 0..prisms.len() {
            let local = format!("o{index}");
            let truth = truth(&prisms, index, mitred);
            let mine = |evaluation: &CapabilityEvaluation| -> Vec<String> {
                sorted(evaluation)
                    .into_iter()
                    .filter(|(object, _)| *object == local)
                    .map(|(_, message)| message)
                    .collect()
            };
            let (stated, measured) = (mine(&extruded), mine(&meshed));
            let left = left.contains(&local);
            let inside = truth.within > 0.0;
            for (words, margin, judged) in [
                ("lies partly outside", truth.within, true),
                ("from an end", truth.end, inside),
                ("from an edge", truth.edge, inside),
                ("clear of another opening", truth.spacing, true),
            ] {
                if !settled(margin) || !settled(truth.within) || !judged {
                    continue;
                }
                let found = measured.iter().any(|message| message.contains(words));
                assert!(
                    !found || margin < 0.0,
                    "a false `{words}` ({margin}) on {local} in {what}: {measured:?}"
                );
                assert!(
                    found || left || margin > 0.0,
                    "a missed `{words}` ({margin}) on {local} in {what}"
                );
            }
            let clear = [truth.within, truth.end, truth.edge, truth.spacing]
                .into_iter()
                .all(settled);
            if clear {
                for message in measured.iter().filter(|_| !site.rounded) {
                    // A box turned in the face, or no box, may be stated
                    // exactly by the extrusion only.
                    assert!(
                        stated.iter().any(|other| alike(message, other))
                            || message.contains("another opening"),
                        "{message:?} on {local} is not the extrusion's {stated:?} in {what}"
                    );
                }
                decided += usize::from(!left);
                let aligned = |prism: &Prism| {
                    let [x, z] = prism.spans();
                    prism.outline == rectangle(x, z).outline
                };
                if prisms.iter().all(aligned) {
                    boxes += 1;
                    open_boxes += usize::from(left);
                    assert!(
                        measured.len() == stated.len()
                            && (site.rounded
                                || measured.iter().zip(&stated).all(|(a, b)| alike(a, b))),
                        "{local} in {what}: {measured:?} is not {stated:?}, {:?}",
                        open(&meshed)
                    );
                }
            }
        }
    }
    assert!(decided > CASES / 3, "only {decided} openings were decided");
    assert!(boxes > CASES / 5, "only {boxes} boxes were compared");
    assert_eq!(open_boxes, 0, "a box clear of every bound was left open");
}

/// Whether two findings say the same, their lengths within the micrometre
/// they are shown to.
fn alike(a: &str, b: &str) -> bool {
    let (a, b): (Vec<&str>, Vec<&str>) = (a.split(' ').collect(), b.split(' ').collect());
    a.len() == b.len()
        && a.iter()
            .zip(b)
            .all(|(a, b)| match (a.parse::<f64>(), b.parse::<f64>()) {
                (Ok(a), Ok(b)) => (a - b).abs() < 1.5e-6,
                _ => *a == b,
            })
}

/// How many walls the sweep judges.
const CASES: usize = 240;

/// How many walls written as face sets it judges, each thrice the work.
const MESH_CASES: usize = 80;

/// The wall as a closed mesh: rectangular in plan and `height` high, the
/// boxes `cut` out of it. Every coordinate a box or the wall ends at cuts
/// the wall into cells; a face stands where a filled cell meets an empty one.
fn wall_mesh(site: Site, wall: Vector, cut: &[[(f64, f64); 3]]) -> Surface {
    let grid: Vec<Vec<f64>> = (0..3)
        .map(|axis| {
            let mut ends: Vec<f64> = cut
                .iter()
                .flat_map(|span| [span[axis].0, span[axis].1])
                .chain([0.0, wall[axis]])
                .map(|end| end.clamp(0.0, wall[axis]))
                .collect();
            ends.sort_by(f64::total_cmp);
            ends.dedup();
            ends
        })
        .collect();
    let filled = |cell: [isize; 3]| {
        let mut middle = [0.0; 3];
        for axis in 0..3 {
            let Ok(index) = usize::try_from(cell[axis]) else {
                return false;
            };
            let Some(end) = grid[axis].get(index + 1) else {
                return false;
            };
            middle[axis] = f64::midpoint(grid[axis][index], *end);
        }
        !cut.iter().any(|span| {
            (0..3).all(|axis| span[axis].0 < middle[axis] && middle[axis] < span[axis].1)
        })
    };
    let (mut positions, mut triangles) = (Vec::new(), Vec::new());
    let count = |axis: usize| isize::try_from(grid[axis].len()).unwrap() - 1;
    for x in 0..count(0) {
        for y in 0..count(1) {
            for z in 0..count(2) {
                let cell = [x, y, z];
                if !filled(cell) {
                    continue;
                }
                for axis in 0..3 {
                    for high in [false, true] {
                        let mut beside = cell;
                        beside[axis] += if high { 1 } else { -1 };
                        if filled(beside) {
                            continue;
                        }
                        let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
                        let first = u32::try_from(positions.len()).unwrap();
                        for (along, across) in [(0, 0), (1, 0), (1, 1), (0, 1)] {
                            let mut corner = cell;
                            corner[axis] += isize::from(high);
                            corner[u] += along;
                            corner[v] += across;
                            positions.push(
                                site.meshed([0, 1, 2].map(|axis| {
                                    grid[axis][usize::try_from(corner[axis]).unwrap()]
                                })),
                            );
                        }
                        let quad = [[0, 1, 2], [0, 2, 3]];
                        for [a, b, c] in quad {
                            let [b, c] = if high { [b, c] } else { [c, b] };
                            triangles.push([first + a, first + b, first + c]);
                        }
                    }
                }
            }
        }
    }
    (positions, triangles, site.fidelity())
}

/// The box `prism` takes, where it is one.
fn box_of(prism: &Prism) -> [(f64, f64); 3] {
    let [x, z] = prism.spans();
    [x, prism.depth, z]
}

/// The openings `prisms` in a wall the source writes as the face set
/// `surface`, each opening a face set too; `named` are those the source
/// states to void it, all of them reaching it by the rule's path.
fn in_mesh(
    site: Site,
    surface: Surface,
    prisms: &[Prism],
    extra: &[Parameter],
) -> CapabilityEvaluation {
    let mut model = Model::default()
        .object("w", "wall")
        .value("w", BODY_SET, "Count", PropertyValue::Integer(1))
        .text("w", BODY_SET, "Kind", "tessellation")
        .known(VOIDS);
    let mut surfaces = Surfaces {
        wall: Some(surface),
        ..Surfaces::default()
    };
    for (index, prism) in prisms.iter().enumerate() {
        let local = format!("o{index}");
        model = face_set(model, &local).edge(VOIDS, "w", &local);
        let (positions, triangles) = prism.surface(site);
        surfaces
            .bodies
            .insert(id(&local), (positions, triangles, site.fidelity()));
    }
    evaluate(model, extra.to_vec(), |services| {
        register(services, site, surfaces, Vec::new());
    })
}

/// The source-neutral relationship from an element to its openings.
const VOIDS: &str = "axioval:relationship.voids";

const WALL: Vector = [LENGTH, THICK, HEIGHT];

/// #534: a wall written as a face set, its openings cut out of it or not,
/// is judged as the extrusion it stands for, wherever it stands.
#[test]
fn a_wall_and_openings_as_face_sets_are_judged_as_their_extrusions() {
    let prisms = [
        rectangle((0.1, 1.1), (1.0, 2.2)),
        rectangle((1.3, 2.3), (1.0, 2.2)),
        rectangle((4.0, 4.9), (0.0, 2.1)),
        // A niche, short of the far face.
        Prism {
            depth: (-0.1, 0.12),
            ..rectangle((2.65, 3.4), (0.5, 2.9))
        },
    ];
    let cut: Vec<_> = prisms.iter().map(box_of).collect();
    let extra = [
        ("end_distance", metres(0.3)),
        ("opening_spacing", metres(0.3)),
        ("edge_distance", metres(0.2)),
    ];
    for site in sites() {
        let [extruded, _] = both(site, false, &prisms, &extra);
        for cut in [&cut[..], &[]] {
            let meshed = in_mesh(site, wall_mesh(site, WALL, cut), &prisms, &extra);
            assert!(
                unevaluated(&meshed).is_empty(),
                "{site:?}: {:?}",
                open(&meshed)
            );
            assert_eq!(sorted(&meshed), sorted(&extruded), "{site:?}");
        }
    }
}

/// Of a host with a part missing that no opening takes, only the box is
/// known: what lies past it or too near its end is found, and nothing
/// passes.
#[test]
fn a_host_known_only_by_its_box_finds_but_never_passes() {
    let site = sites()[5];
    let prisms = [
        rectangle((0.1, 0.9), (1.0, 2.2)),
        rectangle((2.0, 3.0), (1.0, 2.2)),
        rectangle((4.5, 5.5), (1.0, 2.2)),
    ];
    let mut cut: Vec<_> = prisms.iter().map(box_of).collect();
    // A corner of the wall is left out: no opening of it.
    cut.push([(4.0, 5.0), (0.0, THICK), (2.5, HEIGHT)]);
    let meshed = in_mesh(
        site,
        wall_mesh(site, WALL, &cut),
        &prisms,
        &[("end_distance", metres(0.3))],
    );
    let found = sorted(&meshed);
    assert_eq!(found.len(), 2, "{found:?}");
    assert_eq!(found[0].0, "o0");
    assert_eq!(
        found[0].1,
        "opening is between 0 m and 0.1 m from an end of its host w; 0.3 m required"
    );
    assert!(
        found[1].0 == "o2" && found[1].1.contains("lies partly outside its host w"),
        "{found:?}"
    );
    let left = open(&meshed);
    let undecided = "whether it lies inside its host w is undecided: its host's body is read from \
                     its mesh, of which only the box around it is known: it does not fill \
                     that box: a face inside belongs to none of its openings";
    assert!(
        left.iter()
            .any(|(object, why)| object == "o0" && why == undecided)
            && left
                .iter()
                .any(|(object, why)| object == "o1" && why == undecided),
        "{left:?}"
    );
}

/// An opening as high as the wall takes its end with it, so the mesh ends
/// short of where the wall did: refused, not judged by the wrong end.
#[test]
fn a_host_an_opening_took_the_end_of_is_not_evaluated() {
    let prisms = [
        rectangle((4.0, 5.0), (0.0, HEIGHT)),
        rectangle((2.9, 3.9), (1.0, 2.0)),
    ];
    let cut: Vec<_> = prisms.iter().map(box_of).collect();
    let meshed = in_mesh(
        HERE,
        wall_mesh(HERE, WALL, &cut),
        &prisms,
        &[("end_distance", metres(0.3))],
    );
    assert!(findings(&meshed).is_empty(), "{:?}", sorted(&meshed));
    assert_eq!(unevaluated(&meshed).len(), 2);
    assert!(
        open(&meshed)[1].1.ends_with(
            "its openings may have taken a whole end of it, so where it ended is not known"
        ),
        "{:?}",
        open(&meshed)
    );
}

/// A piece between openings that the host does not have is no part of the
/// box, though no face of the host shows it.
#[test]
fn a_part_walled_off_by_openings_and_missing_is_no_box() {
    // A frame of four openings around x 2 to 3, z 1 to 2; what they enclose
    // is cut away too, by none of them.
    let prisms = [
        rectangle((1.5, 2.0), (0.5, 2.5)),
        rectangle((3.0, 3.5), (0.5, 2.5)),
        rectangle((2.0, 3.0), (0.5, 1.0)),
        rectangle((2.0, 3.0), (2.0, 2.5)),
    ];
    let mut cut: Vec<_> = prisms.iter().map(box_of).collect();
    let whole = in_mesh(HERE, wall_mesh(HERE, WALL, &cut), &prisms, &[]);
    assert!(unevaluated(&whole).is_empty(), "{:?}", open(&whole));
    cut.push(box_of(&rectangle((2.0, 3.0), (1.0, 2.0))));
    let missing = in_mesh(HERE, wall_mesh(HERE, WALL, &cut), &prisms, &[]);
    let left = open(&missing);
    assert_eq!(left.len(), 4, "{left:?}");
    assert!(
        left[0]
            .1
            .ends_with("a part its openings do not take is missing"),
        "{left:?}"
    );
}

/// Which side of a host is its length is read from the body; where its
/// sides do not tell, the host is refused rather than judged by a guess.
#[test]
fn a_hosts_axes_that_are_not_certain_are_refused() {
    let site = sites()[8];
    let post = [0.5, 0.4, HEIGHT];
    let prisms = [rectangle((0.1, 0.2), (1.0, 2.0))];
    let meshed = in_mesh(site, wall_mesh(site, post, &[]), &prisms, &[]);
    let left = open(&meshed);
    assert_eq!(left.len(), 1, "{left:?}");
    assert!(
        left[0]
            .1
            .ends_with("which of its sides is its length is not certain"),
        "{left:?}"
    );
    // Placed square to the world, its placement tells: X runs along it.
    let told = in_mesh(HERE, wall_mesh(HERE, post, &[]), &prisms, &[]);
    assert!(unevaluated(&told).is_empty(), "{:?}", open(&told));
}

/// #556: a distance meets its bound within the 2 nm two placed surfaces may
/// be off, counted once: 1.5 nm short is met, 2.5 nm short is not, whether the
/// bound is an end distance, an edge distance, a spacing or a row of
/// `dimensions`. The template and its reference are held to each other.
#[test]
fn a_distance_is_judged_within_the_rounding_of_two_surfaces_once() {
    let ends = [("end_distance", metres(END))];
    let edges = [("edge_distance", metres(EDGE))];
    let spacing = [("opening_spacing", metres(SPACING))];
    for (short, found) in [(0.0, 0), (1.5e-9, 0), (2.5e-9, 1), (1e-3, 1)] {
        let near_end = [rectangle((END - short, 1.5), (1.0, 2.0))];
        let near_edge = [rectangle((1.0, 1.5), (EDGE - short, 2.0))];
        let near_other = [
            rectangle((1.0, 1.5), (1.0, 2.0)),
            rectangle((1.5 + SPACING - short, 2.4), (1.0, 2.0)),
        ];
        for (prisms, extra, each) in [
            (&near_end[..], &ends[..], 1),
            (&near_edge[..], &edges[..], 1),
            (&near_other[..], &spacing[..], 2),
        ] {
            let [extruded, _] = both(HERE, false, prisms, extra);
            assert_eq!(
                sorted(&extruded).len(),
                found * each,
                "{} {short}: {:?}",
                extra[0].0,
                sorted(&extruded)
            );
            assert!(unevaluated(&extruded).is_empty(), "{:?}", open(&extruded));
        }
    }
}

/// Walls of random openings as face sets, cut or not: what is decided
/// agrees with the extrusions and with the invented sizes.
#[test]
fn openings_in_mesh_hosts_agree_with_extrusions_wherever_the_wall_stands() {
    let mut dice = Dice(534);
    let sites = sites();
    let extra = [
        ("end_distance", metres(END)),
        ("edge_distance", metres(EDGE)),
        ("opening_spacing", metres(SPACING)),
    ];
    let (mut decided, mut judged) = (0, 0);
    for case in 0..MESH_CASES {
        let site = Site {
            rounded: case % 7 == 0,
            ..sites[case % sites.len()]
        };
        let settled = |margin: f64| margin.abs() > if site.rounded { 2e-5 } else { 1e-7 };
        let prisms: Vec<Prism> = (0..=dice.roll(3))
            .map(|_| {
                let [x, z] = any_prism(&mut dice).spans();
                Prism {
                    depth: any_prism(&mut dice).depth,
                    ..rectangle(x, z)
                }
            })
            .collect();
        let mut cut: Vec<_> = prisms.iter().map(box_of).collect();
        // Not cut, cut, or cut with one more hole no opening states.
        let shape = dice.roll(5);
        if shape == 0 {
            cut.clear();
        } else if shape == 1 {
            cut.push(box_of(&any_prism(&mut dice)));
        }
        let what = format!("case {case}: {site:?}, shape {shape}, {prisms:?}, cut {cut:?}");
        let [extruded, _] = both(site, false, &prisms, &extra);
        let meshed = in_mesh(site, wall_mesh(site, WALL, &cut), &prisms, &extra);
        let left: BTreeSet<String> = unevaluated(&meshed).into_iter().map(|(o, _)| o).collect();
        for index in 0..prisms.len() {
            let local = format!("o{index}");
            let truth = truth(&prisms, index, false);
            // How a finding starts: the numbers of a host known only by its
            // box are bounds.
            let kinds = |evaluation: &CapabilityEvaluation| -> BTreeSet<&str> {
                sorted(evaluation)
                    .into_iter()
                    .filter(|(object, _)| *object == local)
                    .filter_map(|(_, message)| {
                        [
                            "partly outside",
                            "from an end",
                            "from an edge",
                            "clear of another",
                        ]
                        .into_iter()
                        .find(|kind| message.contains(kind))
                    })
                    .collect()
            };
            if ![truth.within, truth.end, truth.edge, truth.spacing]
                .into_iter()
                .all(settled)
            {
                continue;
            }
            let (stated, measured) = (kinds(&extruded), kinds(&meshed));
            judged += 1;
            if left.contains(&local) {
                assert!(
                    measured.is_subset(&stated),
                    "false {measured:?}, not {stated:?}, on {local} in {what}"
                );
            } else {
                decided += 1;
                assert_eq!(measured, stated, "{local} in {what}");
            }
        }
    }
    assert!(judged > MESH_CASES, "only {judged} openings were judged");
    assert!(
        2 * decided > judged,
        "only {decided} of {judged} were decided"
    );
}

/// The wall as a closed mesh with one convex hole through it, its face cut
/// into upright strips at the hole's corners.
#[allow(clippy::float_cmp)]
fn pierced_wall(site: Site, hole: &[[f64; 2]]) -> Surface {
    let mut stations: Vec<f64> = hole.iter().map(|point| point[0]).collect();
    stations.extend([0.0, LENGTH]);
    stations.sort_by(f64::total_cmp);
    stations.dedup();
    // The hole's span at a station, where it has one.
    let at = |x: f64| -> Option<(f64, f64)> {
        let mut heights: Vec<f64> = Vec::new();
        for (index, p) in hole.iter().enumerate() {
            let q = hole[(index + 1) % hole.len()];
            if p[0] == x {
                heights.push(p[1]);
            }
            if (p[0] < x) != (q[0] < x) && p[0] != x && q[0] != x {
                heights.push(p[1] + (x - p[0]) / (q[0] - p[0]) * (q[1] - p[1]));
            }
        }
        heights.sort_by(f64::total_cmp);
        Some((*heights.first()?, *heights.last()?))
    };
    // A strip's edge between two heights, every corner on it kept.
    let edge = |x: f64, low: f64, high: f64| -> Vec<[f64; 2]> {
        let mut heights = vec![low];
        if let Some((a, b)) = at(x) {
            heights.extend([a, b].into_iter().filter(|z| low < *z && *z < high));
        }
        heights.push(high);
        heights.dedup();
        heights.into_iter().map(|z| [x, z]).collect()
    };
    let mut flat: Vec<[[f64; 2]; 3]> = Vec::new();
    for pair in stations.windows(2) {
        let middle = at(f64::midpoint(pair[0], pair[1]));
        let parts: Vec<[(f64, f64); 2]> = match (middle, at(pair[0]), at(pair[1])) {
            (Some(_), Some(left), Some(right)) => vec![
                [(0.0, left.0), (0.0, right.0)],
                [(left.1, HEIGHT), (right.1, HEIGHT)],
            ],
            _ => vec![[(0.0, HEIGHT); 2]],
        };
        for [left, right] in parts {
            let mut ring = edge(pair[1], right.0, right.1);
            ring.extend(edge(pair[0], left.0, left.1).into_iter().rev());
            #[allow(clippy::cast_precision_loss)]
            let centre = [0, 1]
                .map(|axis| ring.iter().map(|point| point[axis]).sum::<f64>() / ring.len() as f64);
            for (index, point) in ring.iter().enumerate() {
                flat.push([centre, *point, ring[(index + 1) % ring.len()]]);
            }
        }
    }
    let mut positions = Vec::new();
    let mut face = |corners: [Vector; 3]| {
        positions.extend(corners.map(|corner| site.meshed(corner)));
    };
    let key = |point: [f64; 2]| point.map(f64::to_bits);
    let edges: BTreeSet<_> = flat
        .iter()
        .flat_map(|[a, b, c]| [(key(*a), key(*b)), (key(*b), key(*c)), (key(*c), key(*a))])
        .collect();
    for [a, b, c] in &flat {
        // Anticlockwise in X and Z looks towards -Y.
        face([a, b, c].map(|p| [p[0], 0.0, p[1]]));
        face([a, c, b].map(|p| [p[0], THICK, p[1]]));
        for (p, q) in [(a, b), (b, c), (c, a)] {
            if !edges.contains(&(key(*q), key(*p))) {
                let [near, far] = [0.0, THICK].map(|y| [p, q].map(|p| [p[0], y, p[1]]));
                face([near[0], far[0], far[1]]);
                face([near[0], far[1], near[1]]);
            }
        }
    }
    let count = u32::try_from(positions.len()).unwrap() / 3;
    let triangles = (0..count).map(|i| [3 * i, 3 * i + 1, 3 * i + 2]).collect();
    (positions, triangles, site.fidelity())
}

/// A pointed, a round and a turned opening cut out of a face set wall: the
/// wall is still shown to be a box, its hole the opening's.
#[test]
fn a_wall_pierced_by_an_opening_of_any_convex_shape_is_a_box() {
    let round: Vec<[f64; 2]> = (0..24)
        .map(|i| {
            let (sin, cos) = (f64::from(i) * std::f64::consts::TAU / 24.0).sin_cos();
            [0.7 + 0.5 * cos, 1.5 + 0.5 * sin]
        })
        .collect();
    let shapes = [
        vec![[0.2, 1.0], [1.2, 1.0], [0.7, 2.0]],
        round,
        vec![[0.7, 0.9], [1.2, 1.5], [0.7, 2.1], [0.2, 1.5]],
    ];
    for site in sites() {
        for outline in &shapes {
            let prism = Prism {
                outline: outline.clone(),
                depth: (-0.1, 0.3),
            };
            let meshed = in_mesh(
                site,
                pierced_wall(site, outline),
                std::slice::from_ref(&prism),
                &[("end_distance", metres(0.3))],
            );
            assert!(
                unevaluated(&meshed).is_empty(),
                "{site:?}: {:?}",
                open(&meshed)
            );
            assert_eq!(
                sorted(&meshed),
                [(
                    "o0".to_owned(),
                    "opening is 0.2 m from an end of its host w; 0.3 m required".to_owned()
                )],
                "{site:?}"
            );
            // A hole larger than its opening is not all the opening's.
            let smaller = Prism {
                outline: outline
                    .iter()
                    .map(|[x, z]| [0.7 + 0.9 * (x - 0.7), 1.5 + 0.9 * (z - 1.5)])
                    .collect(),
                ..prism
            };
            let loose = in_mesh(site, pierced_wall(site, outline), &[smaller], &[]);
            assert_eq!(unevaluated(&loose).len(), 1, "{site:?}");
        }
    }
}

/// A beam's length is its longest side and its height the upright one; a
/// slab's face takes the placement's X and Y, where it runs along them.
/// Flanges are never read from a mesh.
#[test]
fn a_mesh_beam_and_a_mesh_slab_are_judged_by_their_own_axes() {
    let named = |length: &str, height: &str, extra: Vec<Parameter>| -> Vec<Parameter> {
        let mut parameters = vec![
            ("length_axis", string(length)),
            ("height_axis", string(height)),
            ("end_distance", metres(0.3)),
            ("edge_distance", metres(0.15)),
        ];
        parameters.extend(extra);
        parameters
    };
    let hole = [rectangle((0.2, 0.5), (0.1, 0.3))];
    let near = [
        (
            "o0".to_owned(),
            "opening is 0.1 m from an edge of its host w; 0.15 m clear required".to_owned(),
        ),
        (
            "o0".to_owned(),
            "opening is 0.2 m from an end of its host w; 0.3 m required".to_owned(),
        ),
    ];
    let beam = [6.0, THICK, 0.4];
    for site in sites() {
        let mesh = wall_mesh(site, beam, &[box_of(&hole[0])]);
        let judged = in_mesh(
            site,
            mesh.clone(),
            &hole,
            &named("extrusion", "profile-y", Vec::new()),
        );
        assert!(unevaluated(&judged).is_empty(), "{:?}", open(&judged));
        assert_eq!(sorted(&judged), near, "{site:?}");
        let web = in_mesh(
            site,
            mesh,
            &hole,
            &named("extrusion", "profile-y", vec![("zone", string("web"))]),
        );
        assert!(
            open(&web)
                .iter()
                .any(|(_, why)| why.ends_with("whose section states no flanges")),
            "{:?}",
            open(&web)
        );
    }
    // The wall laid flat: its thickness upright.
    let flat = |turn| Site {
        turn,
        tilt: (1.0, 0.0),
        ..HERE
    };
    let slab = [5.0, THICK, 3.0];
    let judged = |site| {
        in_mesh(
            site,
            wall_mesh(site, slab, &[box_of(&hole[0])]),
            &hole,
            &named("profile-x", "profile-y", Vec::new()),
        )
    };
    assert_eq!(sorted(&judged(flat((0.0, 1.0)))), near);
    let turned = judged(flat((0.6, 0.8)));
    assert!(findings(&turned).is_empty());
    assert!(
        open(&turned)[0]
            .1
            .ends_with("no side runs up, and its placement runs along none"),
        "{:?}",
        open(&turned)
    );
}
