//! City models placed beside IFC models (#192), swept: invented buildings
//! stated in both formats, at turns, scales and offsets far from the origin,
//! each distance compared with one computed apart from the bridge, in map
//! coordinates on whole millimetres.
#![allow(missing_docs, clippy::many_single_char_names, clippy::float_cmp)]

use std::fmt::Write as _;

use axioval_engine::{
    CoordinateSystemServiceHandle, EvidenceSession, MapPlacement, ProximityProjection,
    ProximityRequest, ProximityServiceHandle,
};
use axioval_host_ifc_axiolid::{GeometryReport, ModelBytes, Options, attach};
use axioval_ir::{ObjectId, SourceId};
use serde_json::{Value, json};

/// A small generator, so every run sweeps the same buildings.
struct Random(u64);

impl Random {
    #[allow(clippy::cast_precision_loss)]
    fn between(&mut self, low: f64, high: f64) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        let unit = (self.0 >> 33) as f64 / (1_u64 << 31) as f64;
        low + unit * (high - low)
    }
}

/// A box turned in plan: its centre, half sides, turn and heights.
#[derive(Clone, Copy, Debug)]
struct Block {
    centre: [f64; 2],
    half: [f64; 2],
    turn: f64,
    z: [f64; 2],
}

impl Block {
    fn corners(&self) -> [[f64; 2]; 4] {
        let (sin, cos) = self.turn.sin_cos();
        [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]].map(|[a, b]| {
            let (x, y) = (a * self.half[0], b * self.half[1]);
            [
                self.centre[0] + cos * x - sin * y,
                self.centre[1] + sin * x + cos * y,
            ]
        })
    }
}

/// How an IFC model stands on the map.
#[derive(Clone, Copy, Debug)]
struct Map {
    offset: [f64; 3],
    axis: [f64; 2],
    scale: f64,
    /// Whether the model is drawn in map coordinates itself.
    drawn: bool,
}

/// An IFC4 file of `blocks` as walls `#100`, `#200`, ..., on `map`.
fn ifc(blocks: &[Block], map: Map) -> String {
    let [e, n, h] = map.offset;
    let (origin, offset) = if map.drawn {
        ([e, n], [0.0, 0.0, h])
    } else {
        ([0.0, 0.0], [e, n, h])
    };
    let [a, b] = map.axis;
    let mut data = format!(
        "#1=IFCCARTESIANPOINT((0.,0.,0.));\n\
         #2=IFCAXIS2PLACEMENT3D(#1,$,$);\n\
         #3=IFCCARTESIANPOINT(({:?},{:?},0.));\n\
         #4=IFCDIRECTION((0.,0.,1.));\n\
         #5=IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.E-05,#2,$);\n\
         #6=IFCSIUNIT(*,.LENGTHUNIT.,$,.METRE.);\n\
         #7=IFCUNITASSIGNMENT((#6));\n\
         #8=IFCPROJECT('0000000000000000000008',$,'P',$,$,$,$,(#5),#7);\n\
         #9=IFCAXIS2PLACEMENT3D(#3,$,$);\n\
         #10=IFCLOCALPLACEMENT($,#9);\n\
         #11=IFCPROJECTEDCRS('EPSG:25832',$,$,'DHHN2016',$,$,#6);\n\
         #12=IFCMAPCONVERSION(#5,#11,{:?},{:?},{:?},{a:?},{b:?},{:?});\n",
        origin[0], origin[1], offset[0], offset[1], offset[2], map.scale
    );
    for (index, block) in blocks.iter().enumerate() {
        let id = 100 * (index + 1);
        let at = |k: usize| id + k;
        let ([x, y], [low, high]) = (block.centre, block.z);
        let (sin, cos) = block.turn.sin_cos();
        let _ = write!(
            data,
            "#{}=IFCCARTESIANPOINT(({x:?},{y:?},{low:?}));\n\
             #{}=IFCDIRECTION(({cos:?},{sin:?},0.));\n\
             #{}=IFCAXIS2PLACEMENT3D(#{},#4,#{});\n\
             #{}=IFCRECTANGLEPROFILEDEF(.AREA.,$,$,{:?},{:?});\n\
             #{}=IFCEXTRUDEDAREASOLID(#{},#{},#4,{:?});\n\
             #{}=IFCSHAPEREPRESENTATION(#5,'Body','SweptSolid',(#{}));\n\
             #{}=IFCPRODUCTDEFINITIONSHAPE($,$,(#{}));\n\
             #{id}=IFCWALL('{id:0>22}',$,$,$,$,#10,#{},$,$);\n",
            at(1),
            at(2),
            at(3),
            at(1),
            at(2),
            at(4),
            2.0 * block.half[0],
            2.0 * block.half[1],
            at(5),
            at(4),
            at(3),
            high - low,
            at(6),
            at(5),
            at(7),
            at(6),
            at(7),
        );
    }
    format!(
        "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION((''),'2;1');\nFILE_NAME('n','t',(''),(''),'p','o','a');\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n{data}ENDSEC;\nEND-ISO-10303-21;\n"
    )
}

impl Map {
    /// The city file's translation: whole metres near the offset, so what
    /// the test computes stays small.
    fn translate(&self) -> [f64; 3] {
        self.offset.map(f64::floor)
    }

    /// A model point on the map, less [`Self::translate`].
    fn small(&self, [x, y]: [f64; 2]) -> [f64; 2] {
        let [a, b] = self.axis;
        let [e, n, _] = self.offset;
        [
            (e - e.floor()) + self.scale * (a * x - b * y),
            (n - n.floor()) + self.scale * (b * x + a * y),
        ]
    }
}

#[allow(clippy::cast_possible_truncation)]
fn millimetres(metres: f64) -> i64 {
    (metres * 1000.0).round() as i64
}

/// The eight vertices of `block` on `map`, in whole millimetres.
fn vertices(block: &Block, map: Map) -> Vec<[i64; 3]> {
    let rise = map.offset[2] - map.offset[2].floor();
    let plan = block
        .corners()
        .map(|corner| map.small(corner).map(millimetres));
    block
        .z
        .iter()
        .flat_map(|z| plan.map(|[x, y]| [x, y, millimetres(rise + z)]))
        .collect()
}

const FACES: [[u32; 4]; 6] = [
    [0, 3, 2, 1],
    [4, 5, 6, 7],
    [0, 1, 5, 4],
    [1, 2, 6, 5],
    [2, 3, 7, 6],
    [3, 0, 4, 7],
];

/// A city model of buildings over `bodies`' vertices: building `n<i>` a
/// solid, and `o<i>` the same without the faces `missing` of it, as loose
/// surfaces.
fn city(bodies: &[Vec<[i64; 3]>], missing: &[&[usize]], map: Map) -> String {
    let mut objects = serde_json::Map::new();
    for (index, _) in bodies.iter().enumerate() {
        let first = u32::try_from(8 * index).unwrap();
        let face = |face: &[u32; 4]| json!([face.map(|corner| first + corner)]);
        let shell: Vec<Value> = FACES.iter().map(face).collect();
        objects.insert(
            format!("n{index}"),
            json!({"type": "Building", "geometry": [
                {"type": "Solid", "lod": "1", "boundaries": [shell]}]}),
        );
        if let Some(missing) = missing.get(index) {
            let open: Vec<Value> = FACES
                .iter()
                .enumerate()
                .filter(|(index, _)| !missing.contains(index))
                .map(|(_, corners)| face(corners))
                .collect();
            objects.insert(
                format!("o{index}"),
                json!({"type": "Building", "geometry": [
                    {"type": "MultiSurface", "lod": "1", "boundaries": open}]}),
            );
        }
    }
    json!({
        "type": "CityJSON", "version": "2.0",
        "transform": {"scale": [0.001, 0.001, 0.001], "translate": map.translate()},
        "metadata": {"referenceSystem": "EPSG:25832+7837"},
        "CityObjects": objects,
        "vertices": bodies.concat(),
    })
    .to_string()
}

/// [`city`] as `CityGML` 2.0: the same buildings, every coordinate written
/// out and every solid's faces shared with the walls that bound the building.
fn gml(bodies: &[Vec<[i64; 3]>], missing: &[&[usize]], map: Map) -> String {
    let written = |[x, y, z]: [i64; 3]| {
        let translate = map.translate().map(millimetres);
        [x + translate[0], y + translate[1], z + translate[2]]
            .map(|mm| {
                let sign = if mm < 0 { "-" } else { "" };
                format!("{sign}{}.{:03}", mm.abs() / 1000, mm.abs() % 1000)
            })
            .join(" ")
    };
    let mut objects = String::new();
    for (index, body) in bodies.iter().enumerate() {
        let polygon = |id: &str, face: &[u32; 4]| {
            let ring: Vec<String> = [0, 1, 2, 3, 0]
                .map(|at: usize| written(body[face[at] as usize]))
                .to_vec();
            format!(
                "<gml:surfaceMember><gml:Polygon gml:id=\"{id}\"><gml:exterior><gml:LinearRing>\
                 <gml:posList>{}</gml:posList></gml:LinearRing></gml:exterior></gml:Polygon>\
                 </gml:surfaceMember>",
                ring.join(" ")
            )
        };
        let mut walls = String::new();
        let mut shell = String::new();
        for (side, face) in FACES.iter().enumerate() {
            let id = format!("n{index}f{side}");
            let _ = write!(
                walls,
                "<b:boundedBy><b:WallSurface><b:lod1MultiSurface><gml:MultiSurface>{}\
                 </gml:MultiSurface></b:lod1MultiSurface></b:WallSurface></b:boundedBy>",
                polygon(&id, face)
            );
            let _ = write!(shell, "<gml:surfaceMember xlink:href=\"#{id}\"/>");
        }
        let _ = write!(
            objects,
            "<cityObjectMember><b:Building gml:id=\"n{index}\"><b:lod1Solid><gml:Solid>\
             <gml:exterior><gml:CompositeSurface>{shell}</gml:CompositeSurface></gml:exterior>\
             </gml:Solid></b:lod1Solid>{walls}</b:Building></cityObjectMember>"
        );
        if let Some(missing) = missing.get(index) {
            let open: String = FACES
                .iter()
                .enumerate()
                .filter(|(side, _)| !missing.contains(side))
                .map(|(side, face)| polygon(&format!("o{index}f{side}"), face))
                .collect();
            let _ = write!(
                objects,
                "<cityObjectMember><b:Building gml:id=\"o{index}\"><b:lod1MultiSurface>\
                 <gml:MultiSurface>{open}</gml:MultiSurface></b:lod1MultiSurface></b:Building>\
                 </cityObjectMember>"
            );
        }
    }
    format!(
        "<CityModel xmlns=\"http://www.opengis.net/citygml/2.0\" \
         xmlns:b=\"http://www.opengis.net/citygml/building/2.0\" \
         xmlns:gml=\"http://www.opengis.net/gml\" xmlns:xlink=\"http://www.w3.org/1999/xlink\">\
         <gml:boundedBy><gml:Envelope srsName=\"urn:adv:crs:ETRS89_UTM32*DE_DHHN2016_NH\"/>\
         </gml:boundedBy>{objects}</CityModel>"
    )
}

/// A [`gml`] document in version 3.0, whose walls bound a space.
fn gml_3(document: &str) -> String {
    [
        (
            "<b:boundedBy><b:WallSurface>",
            "<boundary><con:WallSurface>",
        ),
        (
            "</b:WallSurface></b:boundedBy>",
            "</con:WallSurface></boundary>",
        ),
        ("b:lod1", "lod1"),
        ("CompositeSurface", "Shell"),
        ("citygml/2.0", "citygml/3.0"),
        (
            "building/2.0\"",
            "building/3.0\" xmlns:con=\"http://www.opengis.net/citygml/construction/3.0\"",
        ),
        ("opengis.net/gml\"", "opengis.net/gml/3.2\""),
    ]
    .iter()
    .fold(document.to_owned(), |text, (two, three)| {
        text.replace(two, three)
    })
}

fn attached(ifc: &str, city: &str) -> (EvidenceSession, GeometryReport) {
    let (system, city_session) = if city.starts_with('<') {
        (
            "citygml",
            axioval_citygml::import_city_gml_session("c.city", city.as_bytes()).unwrap(),
        )
    } else {
        (
            "cityjson",
            axioval_cityjson::import_city_json_session("c.city", city.as_bytes()).unwrap(),
        )
    };
    let members = [
        axioval_ifc::import_ifc_session("m.ifc", ifc.as_bytes()).unwrap(),
        city_session,
    ];
    let bytes: ModelBytes = [
        (SourceId::new("ifc-step", "m.ifc").unwrap(), ifc.into()),
        (SourceId::new(system, "c.city").unwrap(), city.into()),
    ]
    .into();
    attach(
        EvidenceSession::federate(members).unwrap(),
        &bytes,
        Options::meshes(false),
    )
    .unwrap()
}

fn wall(number: usize) -> ObjectId {
    ObjectId::new(
        SourceId::new("ifc-step", "m.ifc").unwrap(),
        format!("#{number}"),
    )
    .unwrap()
}

fn building(id: impl Into<String>) -> ObjectId {
    ObjectId::new(SourceId::new("cityjson", "c.city").unwrap(), id).unwrap()
}

fn measured(
    service: &ProximityServiceHandle,
    (from, to): (&ObjectId, &ObjectId),
    projection: ProximityProjection,
) -> (f64, f64) {
    let request = ProximityRequest::projected(from.clone(), to.clone(), projection).unwrap();
    service
        .measure_distance(&request)
        .unwrap()
        .interval_metres()
}

/// Whether both formats' session give every building the same distances to
/// wall `#100`, to the last bit.
fn alike(json: &EvidenceSession, gml: &EvidenceSession, buildings: &[String]) {
    let [json, gml] =
        [json, gml].map(|session| session.service::<ProximityServiceHandle>().unwrap());
    let written = SourceId::new("citygml", "c.city").unwrap();
    for name in buildings {
        for projection in [
            ProximityProjection::Minimum3d,
            ProximityProjection::Horizontal,
        ] {
            let one = measured(json, (&wall(100), &building(name)), projection);
            let other = ObjectId::new(written.clone(), name).unwrap();
            let two = measured(gml, (&wall(100), &other), projection);
            assert_eq!(one, two, "{name}");
        }
    }
}

/// The distance between two convex quadrilaterals, zero where they meet:
/// every corner to every side, and a side parting them.
fn plan_distance(a: &[[f64; 2]; 4], b: &[[f64; 2]; 4]) -> f64 {
    let parted = |a: &[[f64; 2]; 4], b: &[[f64; 2]; 4]| {
        (0..4).any(|i| {
            let ([x, y], [u, v]) = (a[i], a[(i + 1) % 4]);
            b.iter()
                .all(|[p, q]| (u - x) * (q - y) - (v - y) * (p - x) < 0.0)
        })
    };
    if !parted(a, b) && !parted(b, a) {
        return 0.0;
    }
    let to_side = |[p, q]: [f64; 2], [x, y]: [f64; 2], [u, v]: [f64; 2]| {
        let (dx, dy) = (u - x, v - y);
        let t = (((p - x) * dx + (q - y) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
        (p - x - t * dx).hypot(q - y - t * dy)
    };
    let mut least = f64::INFINITY;
    for i in 0..4 {
        for j in 0..4 {
            least = least.min(to_side(a[i], b[j], b[(j + 1) % 4])).min(to_side(
                b[i],
                a[j],
                a[(j + 1) % 4],
            ));
        }
    }
    least
}

const TURNS: [[f64; 2]; 4] = [
    [1.0, 0.0],
    [0.866_025_403_784_438_6, 0.5],
    [0.6, 0.8],
    [-0.28, -0.96],
];

/// The neighbours of one map: far, near, touching and overlapping ones.
fn neighbours(random: &mut Random, count: usize) -> Vec<Block> {
    (0..count)
        .map(|_| {
            let low = random.between(-20.0, 20.0);
            Block {
                centre: [random.between(-30.0, 30.0), random.between(-30.0, 30.0)],
                half: [random.between(0.5, 8.0), random.between(0.5, 8.0)],
                turn: random.between(0.0, 6.3),
                z: [low, low + random.between(2.0, 25.0)],
            }
        })
        .collect()
}

#[test]
fn every_distance_holds_the_one_computed_on_the_map() {
    let subject = Block {
        centre: [1.0, -2.0],
        half: [6.0, 4.0],
        turn: 0.0,
        z: [0.0, 9.0],
    };
    let mut random = Random(192);
    let (mut compared, mut apart, mut within) = (0, 0, 0);
    for offset in [
        [0.0, 0.0, 0.0],
        [565_000.123, 5_930_000.456_7, 12.34],
        [32_565_432.1, 5_930_000.9, 512.25],
    ] {
        for axis in TURNS {
            for (scale, drawn) in [(1.0, false), (0.9996, false), (1.0, true)] {
                if drawn && axis != TURNS[0] {
                    continue;
                }
                let map = Map {
                    offset,
                    axis,
                    scale,
                    drawn,
                };
                let blocks = neighbours(&mut random, 24);
                let bodies: Vec<Vec<[i64; 3]>> =
                    blocks.iter().map(|block| vertices(block, map)).collect();
                let mut twins = vec![subject];
                twins.extend(&blocks);
                let model = ifc(&twins, map);
                let (session, report) = attached(&model, &city(&bodies, &[], map));
                let names: Vec<String> = (0..bodies.len()).map(|i| format!("n{i}")).collect();
                let two = gml(&bodies, &[], map);
                for document in [gml_3(&two), two] {
                    let (written, again) = attached(&model, &document);
                    assert_eq!(report.unmeasured, again.unmeasured);
                    alike(&session, &written, &names);
                }
                assert_eq!(report.unmeasured, [], "{map:?}");
                assert_eq!(report.placed_sources[0].height_system, Some(7837));
                let service = session.service::<ProximityServiceHandle>().unwrap();
                let own = subject.corners().map(|corner| map.small(corner));
                let rise = offset[2] - offset[2].floor();
                for (index, vertices) in bodies.iter().enumerate() {
                    #[allow(clippy::cast_precision_loss)]
                    let metres = |mm: i64| mm as f64 / 1000.0;
                    let other: [[f64; 2]; 4] =
                        std::array::from_fn(|i| [metres(vertices[i][0]), metres(vertices[i][1])]);
                    let plan = plan_distance(&own, &other) / scale;
                    let name = building(format!("n{index}"));
                    let pair = (&wall(100), &name);
                    let (low, high) = measured(service, pair, ProximityProjection::Horizontal);
                    let what = format!("{map:?} {:?}", blocks[index]);
                    assert!(
                        low <= plan + 1e-12 && plan <= high + 1e-12,
                        "{plan} {low} {high} {what}"
                    );
                    let slack = if drawn || offset[0] > 0.0 {
                        1e-6
                    } else {
                        1e-11
                    };
                    let slack = slack + 2.0 * 50.0 * (1.0 / scale - 1.0).abs();
                    assert!(high - low <= slack, "{low} {high} {what}");
                    // The same heights read scaled, and not.
                    for stretch in [1.0, 1.0 / scale] {
                        let z = [vertices[0][2], vertices[4][2]]
                            .map(|mm| (metres(mm) - rise) * stretch);
                        let gap = (z[0] - subject.z[1]).max(subject.z[0] - z[1]).max(0.0);
                        let space = plan.hypot(gap);
                        let (low, high) = measured(service, pair, ProximityProjection::Minimum3d);
                        // One wholly within the other: the distance is the
                        // surfaces', which the IFC twin below confirms.
                        if space == 0.0 && low > 0.0 {
                            within += 1;
                            continue;
                        }
                        assert!(
                            low <= space + 1e-12 && space <= high + 1e-12,
                            "{space} {low} {high} {what}"
                        );
                        assert!(high - low <= slack, "{low} {high} {what}");
                    }
                    // The neighbour's IFC twin, unrounded, stands where the
                    // city model puts it, but for its millimetres.
                    let twin = wall(100 * (index + 2));
                    let (low, high) =
                        measured(service, (&wall(100), &twin), ProximityProjection::Minimum3d);
                    let (near, far) = measured(service, pair, ProximityProjection::Minimum3d);
                    assert!(near - 0.002 <= high && low <= far + 0.002, "{what}");
                    compared += 1;
                    apart += usize::from(plan > 0.0);
                }
            }
        }
    }
    assert!(
        compared > 600 && apart > 300 && compared - apart > 40 && within < 20,
        "{compared} {apart} {within}"
    );
}

/// A building with faces missing holds, within what it is declared, the
/// distance to the building whole: whichever faces are missing, and where
/// the other body reaches into it.
#[test]
fn an_open_buildings_distance_holds_the_whole_ones() {
    let subject = Block {
        centre: [0.0, 0.0],
        half: [2.0, 1.5],
        turn: 0.3,
        z: [0.0, 3.0],
    };
    let map = Map {
        offset: [565_000.123, 5_930_000.456, 12.5],
        axis: TURNS[2],
        scale: 1.0,
        drawn: false,
    };
    let mut random = Random(7);
    let blocks = neighbours(&mut random, 240);
    let bodies: Vec<Vec<[i64; 3]>> = blocks.iter().map(|block| vertices(block, map)).collect();
    let choices: [&[usize]; 8] = [
        &[0],
        &[1],
        &[2],
        &[3],
        &[0, 1],
        &[2, 4],
        &[0, 2, 3],
        &[1, 5],
    ];
    let missing: Vec<&[usize]> = (0..blocks.len())
        .map(|i| choices[i % choices.len()])
        .collect();
    let model = ifc(&[subject], map);
    let (session, report) = attached(&model, &city(&bodies, &missing, map));
    let names: Vec<String> = (0..bodies.len())
        .flat_map(|i| [format!("n{i}"), format!("o{i}")])
        .collect();
    let two = gml(&bodies, &missing, map);
    for document in [gml_3(&two), two] {
        alike(&session, &attached(&model, &document).0, &names);
    }
    assert_eq!(report.unmeasured, []);
    assert_eq!(
        report.model_data.len(),
        blocks.len(),
        "every open one is reported"
    );
    let service = session.service::<ProximityServiceHandle>().unwrap();
    let mut differing = 0;
    for (index, block) in blocks.iter().enumerate() {
        for projection in [
            ProximityProjection::Minimum3d,
            ProximityProjection::Horizontal,
        ] {
            let to = |id: String| measured(service, (&wall(100), &building(id)), projection);
            let (low, high) = to(format!("n{index}"));
            let (near, far) = to(format!("o{index}"));
            assert!(
                near <= low + 1e-9 && high <= far + 1e-9,
                "{low} {high} in {near} {far}: {block:?} {:?}",
                missing[index]
            );
            differing += usize::from(far > high + 0.01);
        }
    }
    assert!(differing > 100, "{differing}");
}

/// The city model's coordinate system is answered as the one its bodies were
/// moved to, so what places a measured position on the map finds it there.
#[test]
fn a_placed_model_answers_the_reference_models_conversion() {
    let block = Block {
        centre: [0.0, 0.0],
        half: [1.0, 1.0],
        turn: 0.0,
        z: [0.0, 3.0],
    };
    let map = Map {
        offset: [565_000.0, 5_930_000.0, 0.0],
        axis: TURNS[2],
        scale: 1.0,
        drawn: false,
    };
    let (session, _) = attached(
        &ifc(&[block], map),
        &city(&[vertices(&block, map)], &[], map),
    );
    let service = session.service::<CoordinateSystemServiceHandle>().unwrap();
    let system = service
        .coordinate_system(&SourceId::new("cityjson", "c.city").unwrap())
        .unwrap();
    let placed = MapPlacement::of(&system, Some("EPSG:25832")).unwrap();
    let [east, north] = placed.to_map([10.0, 0.0]);
    assert!((east - 565_006.0).abs() < 1e-6 && (north - 5_930_008.0).abs() < 1e-6);
}

/// Two city models without an IFC model between them share their map as it
/// is, measured about an origin near them.
#[test]
fn city_models_alone_are_measured_on_their_own_map() {
    let map = Map {
        offset: [565_000.0, 5_930_000.0, 0.0],
        axis: TURNS[0],
        scale: 1.0,
        drawn: false,
    };
    let block = |x: f64| Block {
        centre: [x, 0.0],
        half: [1.0, 1.0],
        turn: 0.0,
        z: [0.0, 3.0],
    };
    let file = |x: f64, crs: &str| {
        city(&[vertices(&block(x), map)], &[], map).replace("EPSG:25832+7837", crs)
    };
    let source = |name: &str| SourceId::new("cityjson", name).unwrap();
    let run = |crs: &str| {
        let files = [("a", file(0.0, "EPSG:25832+7837")), ("b", file(7.0, crs))];
        let members = files.iter().map(|(name, text)| {
            axioval_cityjson::import_city_json_session(*name, text.as_bytes()).unwrap()
        });
        let session = EvidenceSession::federate(members).unwrap();
        let bytes: ModelBytes = files
            .iter()
            .map(|(name, text)| (source(name), text.clone().into()))
            .collect();
        attach(session, &bytes, Options::meshes(false)).unwrap()
    };
    let (session, report) = run(
        "https://www.opengis.net/def/crs-compound?1=http://www.opengis.net/def/crs/EPSG/0/25832&2=http://www.opengis.net/def/crs/EPSG/0/7837",
    );
    assert_eq!((report.exact, report.unmeasured.len()), (2, 0));
    assert!(report.local_origin.is_some());
    let service = session.service::<ProximityServiceHandle>().unwrap();
    let id = |name: &str| ObjectId::new(source(name), "n0").unwrap();
    let (low, high) = measured(
        service,
        (&id("a"), &id("b")),
        ProximityProjection::Minimum3d,
    );
    assert!(
        low <= 5.0 && 5.0 <= high && high - low < 1e-12,
        "{low} {high}"
    );
    let (_, report) = run("EPSG:25833+7837");
    assert!(
        report.unmeasured[0].1.contains("none are converted"),
        "{report:?}"
    );
}

/// A building whose faces leave their planes holds the distance to every
/// reading of them: here the two solids that cut each face along one
/// diagonal or the other.
#[test]
fn a_warped_buildings_distance_holds_every_reading() {
    let subject = Block {
        centre: [0.0, 0.0],
        half: [2.0, 1.5],
        turn: 0.3,
        z: [0.0, 6.0],
    };
    let map = Map {
        offset: [565_000.123, 5_930_000.456, 0.5],
        axis: TURNS[1],
        scale: 1.0,
        drawn: false,
    };
    let mut random = Random(11);
    let blocks = neighbours(&mut random, 120);
    let mut objects = serde_json::Map::new();
    let mut bodies = Vec::new();
    for (index, block) in blocks.iter().enumerate() {
        let mut body = vertices(block, map);
        for vertex in &mut body {
            for value in vertex {
                *value += millimetres(random.between(-0.15, 0.15));
            }
        }
        bodies.push(body);
        let first = u32::try_from(8 * index).unwrap();
        let solid = |shell: Vec<Value>| {
            json!({"type": "Building", "geometry": [
                {"type": "Solid", "lod": "1", "boundaries": [shell]}]})
        };
        let face = |corners: &[u32]| {
            let corners: Vec<u32> = corners.iter().map(|corner| first + corner).collect();
            json!([corners])
        };
        objects.insert(
            format!("n{index}"),
            solid(FACES.iter().map(|corners| face(corners)).collect()),
        );
        for (name, [one, two]) in [("p", [[0, 1, 2], [0, 2, 3]]), ("q", [[0, 1, 3], [1, 2, 3]])] {
            let cut = FACES.iter().flat_map(|corners| {
                [one, two].map(|triangle| face(&triangle.map(|corner: usize| corners[corner])))
            });
            objects.insert(format!("{name}{index}"), solid(cut.collect()));
        }
    }
    let mut file: Value = serde_json::from_str(&city(&bodies, &[], map)).unwrap();
    file["CityObjects"] = objects.into();
    let (session, report) = attached(&ifc(&[subject], map), &file.to_string());
    assert_eq!(report.unmeasured, []);
    let service = session.service::<ProximityServiceHandle>().unwrap();
    let mut wide = 0;
    for index in 0..blocks.len() {
        for projection in [
            ProximityProjection::Minimum3d,
            ProximityProjection::Horizontal,
        ] {
            let to = |id: String| measured(service, (&wall(100), &building(id)), projection);
            let (near, far) = to(format!("n{index}"));
            for reading in ["p", "q"] {
                let (low, high) = to(format!("{reading}{index}"));
                assert!(high - low < 1e-6, "a triangle is planar");
                assert!(
                    near <= low + 1e-9 && high <= far + 1e-9,
                    "{reading}{index}: {low} {high} in {near} {far}"
                );
            }
            wide += usize::from(far - near > 0.05);
        }
    }
    assert!(wide > 100, "{wide}");
}
