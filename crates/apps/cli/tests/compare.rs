//! `axioval compare` end to end: the real binary over two revisions of one
//! IFC model.
//!
//! The revisions are exported with different entity numbers, as every
//! re-export renumbers, so matching must follow the `GlobalId`. Exit status and
//! output shape are automation contracts, so every case asserts the status
//! first.
#![allow(missing_docs)]

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::Value;

/// One element of a revision.
struct Element {
    entity: &'static str,
    global_id: &'static str,
    /// Placement origin, in metres.
    at: [f64; 3],
    /// Box size, in metres.
    size: [f64; 3],
    fire_rating: Option<&'static str>,
}

const fn element(
    entity: &'static str,
    global_id: &'static str,
    at: [f64; 3],
    fire_rating: Option<&'static str>,
) -> Element {
    Element {
        entity,
        global_id,
        at,
        size: [4.0, 0.2, 3.0],
        fire_rating,
    }
}

/// A revision: every element placed by its own `IfcLocalPlacement`, with an
/// extruded box body and, when given, a `Pset_WallCommon.FireRating`.
/// `first` offsets every entity number, so two revisions of one model number
/// their entities differently. `world` is the model context's origin.
fn revision(first: u32, world: [f64; 3], elements: &[Element]) -> String {
    let mut data = String::new();
    for (index, element) in elements.iter().enumerate() {
        let base = first + 20 * u32::try_from(index).unwrap();
        let [
            origin,
            frame,
            placement,
            p,
            pos,
            profile,
            solid,
            shape,
            definition,
            object,
        ] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9].map(|offset| base + offset);
        let [x, y, z] = element.at;
        let [length, width, depth] = element.size;
        let _ = write!(
            data,
            "#{origin}=IFCCARTESIANPOINT(({x:.3},{y:.3},{z:.3}));\n\
             #{frame}=IFCAXIS2PLACEMENT3D(#{origin},$,$);\n\
             #{placement}=IFCLOCALPLACEMENT($,#{frame});\n\
             #{p}=IFCCARTESIANPOINT(({:.3},{:.3}));\n\
             #{pos}=IFCAXIS2PLACEMENT2D(#{p},$);\n\
             #{profile}=IFCRECTANGLEPROFILEDEF(.AREA.,$,#{pos},{length:.3},{width:.3});\n\
             #{solid}=IFCEXTRUDEDAREASOLID(#{profile},#2,#4,{depth:.3});\n\
             #{shape}=IFCSHAPEREPRESENTATION(#5,'Body','SweptSolid',(#{solid}));\n\
             #{definition}=IFCPRODUCTDEFINITIONSHAPE($,$,(#{shape}));\n\
             #{object}={}('{}',$,$,$,$,#{placement},#{definition},$,$);\n",
            length / 2.0,
            width / 2.0,
            element.entity,
            element.global_id,
        );
        if let Some(rating) = element.fire_rating {
            let [value, set, relation] = [10, 11, 12].map(|offset| base + offset);
            let _ = write!(
                data,
                "#{value}=IFCPROPERTYSINGLEVALUE('FireRating',$,IFCLABEL('{rating}'),$);\n\
                 #{set}=IFCPROPERTYSET('{set:022}',$,'Pset_WallCommon',$,(#{value}));\n\
                 #{relation}=IFCRELDEFINESBYPROPERTIES('{relation:022}',$,$,$,(#{object}),#{set});\n"
            );
        }
    }
    let [wx, wy, wz] = world;
    format!(
        "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION((''),'2;1');\nFILE_NAME('n','t',(''),(''),'p','o','a');\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n\
         #1=IFCCARTESIANPOINT((0.,0.,0.));\n\
         #2=IFCAXIS2PLACEMENT3D(#1,$,$);\n\
         #3=IFCCARTESIANPOINT(({wx:.3},{wy:.3},{wz:.3}));\n\
         #4=IFCDIRECTION((0.,0.,1.));\n\
         #5=IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.E-05,#6,$);\n\
         #6=IFCAXIS2PLACEMENT3D(#3,$,$);\n\
         #7=IFCSIUNIT(*,.LENGTHUNIT.,$,.METRE.);\n\
         #8=IFCUNITASSIGNMENT((#7));\n\
         #9=IFCPROJECT('0000000000000000000009',$,'P',$,$,$,$,(#5),#8);\n\
         {data}ENDSEC;\nEND-ISO-10303-21;\n"
    )
}

const MOVED: &str = "0000000000000000000A01";
const RATED: &str = "0000000000000000000A02";
const REMOVED: &str = "0000000000000000000A03";
const KEPT: &str = "0000000000000000000A04";
const ADDED: &str = "0000000000000000000A05";

/// The first revision.
fn base() -> String {
    revision(
        100,
        [0.0; 3],
        &[
            element("IFCWALL", MOVED, [0.0, 0.0, 0.0], Some("EI30")),
            element("IFCWALL", RATED, [0.0, 5.0, 0.0], Some("EI30")),
            element("IFCWALL", REMOVED, [0.0, 10.0, 0.0], None),
            element("IFCSLAB", KEPT, [0.0, 15.0, 0.0], None),
        ],
    )
}

/// The second revision, renumbered: the first wall moved half a metre, the
/// second rerated, the third removed, and a column added.
fn revised() -> String {
    revision(
        500,
        [0.0; 3],
        &[
            element("IFCSLAB", KEPT, [0.0, 15.0, 0.0], None),
            element("IFCWALL", RATED, [0.0, 5.0, 0.0], Some("EI60")),
            element("IFCWALL", MOVED, [0.5, 0.0, 0.0], Some("EI30")),
            element("IFCCOLUMN", ADDED, [8.0, 0.0, 0.0], None),
        ],
    )
}

struct Case {
    dir: PathBuf,
}

impl Case {
    fn new(name: &str) -> Self {
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("compare-{name}"));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("r1")).unwrap();
        std::fs::create_dir_all(dir.join("r2")).unwrap();
        Self { dir }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.join(name)
    }

    fn write(&self, name: &str, contents: &str) -> PathBuf {
        let path = self.path(name);
        std::fs::write(&path, contents).unwrap();
        path
    }

    fn compare(&self, base: &Path, revised: &Path, extra: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_axioval"))
            .current_dir(&self.dir)
            .arg("compare")
            .arg("--base")
            .arg(base)
            .arg("--revised")
            .arg(revised)
            .args(extra)
            .env("SOURCE_DATE_EPOCH", "1790416800")
            .output()
            .unwrap()
    }
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn object<'a>(comparison: &'a Value, identity: &str) -> &'a Value {
    comparison["objects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|object| object["identity"] == identity)
        .unwrap_or_else(|| panic!("{identity} is listed: {comparison:#}"))
}

/// `(rule id, local id)` of every finding, in report order.
fn findings(result: &Value) -> Vec<(String, String)> {
    result["report"]["findings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|finding| {
            (
                finding["rule_id"].as_str().unwrap().to_owned(),
                finding["object_id"]["local_id"]
                    .as_str()
                    .unwrap_or("-")
                    .to_owned(),
            )
        })
        .collect()
}

/// Compares the two revisions on every facet, saving the result and a BCF
/// archive in `case`.
fn compare_revisions(case: &Case) -> (Value, PathBuf, PathBuf) {
    let before = case.write("r1/model.ifc", &base());
    let after = case.write("r2/model.ifc", &revised());
    let saved = case.path("comparison.json");
    let bcf = case.path("changes.bcfzip");
    let output = case.compare(
        &before,
        &after,
        &[
            "--property",
            "Pset_WallCommon.FireRating",
            "--geometry",
            "--report",
            saved.to_str().unwrap(),
            "--bcf",
            bcf.to_str().unwrap(),
        ],
    );
    assert_eq!(output.status.code(), Some(3), "{}", stderr(&output));
    let result: Value = serde_json::from_str(&std::fs::read_to_string(&saved).unwrap()).unwrap();
    (result, saved, bcf)
}

/// #581: as `check` does, `compare` writes the others where one is refused.
#[test]
fn a_refused_archive_keeps_the_comparison_from_nothing_but_itself() {
    let case = Case::new("refused-archive");
    let before = case.write("r1/model.ifc", &base());
    let after = case.write("r2/model.ifc", &revised());
    let (saved, bcf) = (case.path("comparison.json"), case.path("changes.bcfzip"));
    let output = case.compare(
        &before,
        &after,
        &[
            "--report",
            saved.to_str().unwrap(),
            "--bcf",
            bcf.to_str().unwrap(),
            "--bcf-version",
            "3.0",
        ],
    );
    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    assert!(
        stderr(&output).contains("changes.bcfzip is not written: "),
        "{}",
        stderr(&output)
    );
    assert!(saved.exists() && !bcf.exists());
}

#[test]
fn two_revisions_report_a_moved_a_changed_an_added_and_a_removed_element() {
    let case = Case::new("revisions");
    let (result, _, _) = compare_revisions(&case);
    let comparison = &result["comparison"];

    // Both files are called model.ifc; the sources stay two.
    assert_eq!(comparison["base"], "ifc-step:model.ifc@base");
    assert_eq!(comparison["revised"], "ifc-step:model.ifc@revised");
    assert_eq!(comparison["scheme"], "ifc-globalid");
    assert_eq!(
        comparison["facets"],
        serde_json::json!([
            "kind",
            "classifications",
            "property",
            "relationship",
            "placement",
            "geometry",
            "coordinate-system"
        ])
    );
    assert_eq!(
        comparison["counts"],
        serde_json::json!({"added": 1, "removed": 1, "changed": 2, "unchanged": 2,
                           "incomplete": 0, "unidentified": 0, "ambiguous": 0})
    );

    let moved = object(comparison, MOVED);
    assert_eq!(moved["state"], "changed");
    assert_eq!(moved["kind"], "IFCWALL");
    // Matched by GlobalId across renumbering: #109 before, #549 after.
    assert_eq!(moved["base"]["local_id"], "#109");
    assert_eq!(moved["revised"]["local_id"], "#549");
    let changes: Vec<(&str, &str, f64)> = moved["changes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|change| {
            (
                change["facet"].as_str().unwrap(),
                change["measure"].as_str().unwrap(),
                change["upper"].as_f64().unwrap(),
            )
        })
        .collect();
    assert_eq!(changes.len(), 2, "{moved:#}");
    assert_eq!((changes[0].0, changes[0].1), ("placement", "origin"));
    assert!((changes[0].2 - 0.5).abs() < 1e-9);
    assert_eq!((changes[1].0, changes[1].1), ("geometry", "bounds"));
    assert!((changes[1].2 - 0.5).abs() < 1e-9);
    assert_eq!(moved["changes"][0]["unit"], "m");

    let rated = object(comparison, RATED);
    assert_eq!(rated["state"], "changed");
    assert_eq!(
        rated["changes"][0]["detail"],
        "property Pset_WallCommon.FireRating \"EI30\" -> \"EI60\""
    );
    assert_eq!(object(comparison, REMOVED)["state"], "removed");
    let added = object(comparison, ADDED);
    assert_eq!(
        (&added["state"], &added["kind"]),
        (&"added".into(), &"IFCCOLUMN".into())
    );
    assert!(
        comparison["objects"]
            .as_array()
            .unwrap()
            .iter()
            .all(|object| object["identity"] != KEPT),
        "unchanged objects are only counted"
    );
    let systems = comparison["coordinate_systems"].as_array().unwrap();
    assert_eq!(systems.len(), 1);
    assert!(systems[0].get("changes").is_none(), "{systems:#?}");
}

#[test]
fn a_comparison_is_a_report_one_rule_per_facet_readable_and_exportable() {
    let case = Case::new("report");
    let (result, saved, bcf) = compare_revisions(&case);

    assert_eq!(
        findings(&result),
        vec![
            ("compare.added".into(), "#569".into()),
            ("compare.geometry".into(), "#549".into()),
            ("compare.placement".into(), "#549".into()),
            ("compare.property".into(), "#529".into()),
            ("compare.removed".into(), "#149".into()),
        ]
    );
    assert!(
        result["report"]["not_evaluated"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    let related = &result["report"]["findings"][2]["related"][0];
    assert_eq!(related["source"]["document"], "model.ifc@base");
    assert_eq!(result["geometry"]["exact"], 8);
    assert_eq!(
        result["objects"]["ifc-step:model.ifc@revised/#549"]["global_id"],
        MOVED
    );

    let archive = openbim_bcf::read_path(&bcf).unwrap();
    assert!(
        archive.diagnostics().is_empty(),
        "{:?}",
        archive.diagnostics()
    );
    assert_eq!(archive.topics().count(), 5);

    // The saved result reads back like a check's.
    let listing = Command::new(env!("CARGO_BIN_EXE_axioval"))
        .args([
            "report",
            saved.to_str().unwrap(),
            "--rule",
            "compare.placement",
        ])
        .output()
        .unwrap();
    assert_eq!(listing.status.code(), Some(0), "{}", stderr(&listing));
    assert!(stdout(&listing).contains("placement origin differs by 0.5000 m"));
    let summary = Command::new(env!("CARGO_BIN_EXE_axioval"))
        .args(["report", saved.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        stdout(&summary).contains("objects: 1 added · 1 removed · 2 changed · 2 unchanged"),
        "{}",
        stdout(&summary)
    );
}

#[test]
fn identical_revisions_exit_0_and_a_summary_names_the_counts() {
    let case = Case::new("identical");
    let before = case.write("r1/a.ifc", &base());
    let after = case.write(
        "r2/b.ifc",
        &revision(700, [0.0; 3], &{
            // The same elements, renumbered and reordered.
            let mut same = vec![
                element("IFCSLAB", KEPT, [0.0, 15.0, 0.0], None),
                element("IFCWALL", REMOVED, [0.0, 10.0, 0.0], None),
                element("IFCWALL", RATED, [0.0, 5.0, 0.0], Some("EI30")),
            ];
            same.push(element("IFCWALL", MOVED, [0.0, 0.0, 0.0], Some("EI30")));
            same
        }),
    );
    let output = case.compare(
        &before,
        &after,
        &["--property", "Pset_WallCommon.FireRating", "--summary"],
    );
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let text = stdout(&output);
    assert!(text.starts_with("compared: ifc-step:a.ifc -> ifc-step:b.ifc · kind, classifications, property, relationship, placement, coordinate-system\n"), "{text}");
    assert!(
        text.contains("objects: 0 added · 0 removed · 0 changed · 5 unchanged"),
        "{text}"
    );
    assert!(text.contains("status: passed"), "{text}");
}

#[test]
fn a_move_within_the_tolerance_is_no_change_and_a_moved_world_origin_is() {
    let case = Case::new("tolerance");
    let before = case.write(
        "r1/model.ifc",
        &revision(
            100,
            [0.0; 3],
            &[element("IFCWALL", MOVED, [0.0, 0.0, 0.0], None)],
        ),
    );
    // Moved 3 mm, under the default 5 mm tolerance, in a model whose world
    // origin moved 10 m east.
    let after = case.write(
        "r2/model.ifc",
        &revision(
            100,
            [10.0, 0.0, 0.0],
            &[element("IFCWALL", MOVED, [0.003, 0.0, 0.0], None)],
        ),
    );
    let output = case.compare(&before, &after, &[]);
    assert_eq!(output.status.code(), Some(3), "{}", stderr(&output));
    let result: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(
        findings(&result),
        vec![("compare.coordinate-system".into(), "-".into())]
    );
    let finding = &result["report"]["findings"][0];
    assert_eq!(finding["source"]["document"], "model.ifc@revised");
    assert!(
        finding["message"]
            .as_str()
            .unwrap()
            .contains("coordinate-system world-origin differs by 10.0000 m"),
        "{finding:#}"
    );

    // A tighter tolerance sees the 3 mm move.
    let output = case.compare(&before, &after, &["--length-tolerance", "0.001"]);
    assert_eq!(output.status.code(), Some(3), "{}", stderr(&output));
    let result: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert!(
        findings(&result).contains(&("compare.placement".into(), "#109".into())),
        "{result:#}"
    );
}

#[test]
fn unreadable_input_and_bad_tolerances_exit_1() {
    let case = Case::new("unusable");
    let before = case.write("r1/model.ifc", &base());
    let output = case.compare(&before, &case.path("r2/missing.ifc"), &[]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("missing.ifc"),
        "{}",
        stderr(&output)
    );
    let output = case.compare(&before, &before, &["--length-tolerance=-1"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(stderr(&output).contains("tolerance"), "{}", stderr(&output));
    let output = case.compare(&before, &before, &["--bcf-date", "2026-01-01T00:00:00Z"]);
    assert_eq!(output.status.code(), Some(2), "BCF options need --bcf");
}

const STOREY_1: &str = "0000000000000000000S01";
const STOREY_2: &str = "0000000000000000000S02";
const DOOR: &str = "0000000000000000000D01";
const WINDOW: &str = "0000000000000000000N01";
const OPENING_1: &str = "0000000000000000000O01";
const OPENING_2: &str = "0000000000000000000O02";

/// A building without geometry: two storeys, walls A and B in the first
/// voided by one opening each, the door in `door_storey` (`1` or `2`) and
/// the window filling opening `window_opening` (`1` or `2`). `first`
/// offsets every entity number, as a re-export renumbers.
fn building(first: u32, door_storey: u32, window_opening: u32) -> String {
    let n = |k: u32| first + k;
    let storey = |which: u32| n(2 + which);
    let opening = |which: u32| n(29 + which);
    format!(
        "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION((''),'2;1');\nFILE_NAME('n','t',(''),(''),'p','o','a');\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n\
         #{p}=IFCPROJECT('0000000000000000000P01',$,'P',$,$,$,$,$,$);\n\
         #{b}=IFCBUILDING('0000000000000000000B01',$,'B',$,$,$,$,$,$,$,$,$);\n\
         #{s1}=IFCBUILDINGSTOREY('{STOREY_1}',$,'EG',$,$,$,$,$,$,$);\n\
         #{s2}=IFCBUILDINGSTOREY('{STOREY_2}',$,'OG',$,$,$,$,$,$,$);\n\
         #{a1}=IFCRELAGGREGATES('0000000000000000000R01',$,$,$,#{p},(#{b}));\n\
         #{a2}=IFCRELAGGREGATES('0000000000000000000R02',$,$,$,#{b},(#{s1},#{s2}));\n\
         #{wa}=IFCWALL('0000000000000000000W01',$,'A',$,$,$,$,$,$);\n\
         #{wb}=IFCWALL('0000000000000000000W02',$,'B',$,$,$,$,$,$);\n\
         #{o1}=IFCOPENINGELEMENT('{OPENING_1}',$,$,$,$,$,$,$,$);\n\
         #{o2}=IFCOPENINGELEMENT('{OPENING_2}',$,$,$,$,$,$,$,$);\n\
         #{d}=IFCDOOR('{DOOR}',$,'D',$,$,$,$,$,$,$,$,$,$);\n\
         #{w}=IFCWINDOW('{WINDOW}',$,'W',$,$,$,$,$,$,$,$,$,$);\n\
         #{c1}=IFCRELCONTAINEDINSPATIALSTRUCTURE('0000000000000000000R03',$,$,$,(#{wa},#{wb}),#{s1});\n\
         #{c2}=IFCRELCONTAINEDINSPATIALSTRUCTURE('0000000000000000000R04',$,$,$,(#{d}),#{ds});\n\
         #{v1}=IFCRELVOIDSELEMENT('0000000000000000000R05',$,$,$,#{wa},#{o1});\n\
         #{v2}=IFCRELVOIDSELEMENT('0000000000000000000R06',$,$,$,#{wb},#{o2});\n\
         #{f}=IFCRELFILLSELEMENT('0000000000000000000R07',$,$,$,#{wo},#{w});\n\
         ENDSEC;\nEND-ISO-10303-21;\n",
        p = n(1),
        b = n(2),
        s1 = storey(1),
        s2 = storey(2),
        a1 = n(5),
        a2 = n(6),
        wa = n(20),
        wb = n(21),
        o1 = opening(1),
        o2 = opening(2),
        d = n(40),
        w = n(41),
        c1 = n(50),
        c2 = n(51),
        ds = storey(door_storey),
        v1 = n(52),
        v2 = n(53),
        f = n(54),
        wo = opening(window_opening),
    )
}

/// `detail` of every change of `identity`'s comparison entry.
fn details(comparison: &Value, identity: &str) -> Vec<String> {
    object(comparison, identity)["changes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|change| {
            assert_eq!(change["facet"], "relationship", "{change:#}");
            change["detail"].as_str().unwrap().to_owned()
        })
        .collect()
}

#[test]
fn a_door_moved_to_another_storey_and_a_window_to_another_wall_change_relationships() {
    let case = Case::new("relationships");
    let before = case.write("r1/model.ifc", &building(100, 1, 1));
    let after = case.write("r2/model.ifc", &building(500, 2, 2));
    let saved = case.path("comparison.json");
    let output = case.compare(&before, &after, &["--report", saved.to_str().unwrap()]);
    assert_eq!(output.status.code(), Some(3), "{}", stderr(&output));
    let result: Value = serde_json::from_str(&std::fs::read_to_string(&saved).unwrap()).unwrap();
    let comparison = &result["comparison"];
    assert_eq!(
        details(comparison, DOOR),
        vec![format!("containment -[{STOREY_1}] +[{STOREY_2}]")]
    );
    assert_eq!(
        details(comparison, WINDOW),
        vec![format!("fills -[{OPENING_1}] +[{OPENING_2}]")]
    );
    assert_eq!(
        details(comparison, STOREY_2),
        vec![format!("containment -[] +[{DOOR}]")]
    );
    assert_eq!(
        comparison["counts"],
        serde_json::json!({"added": 0, "removed": 0, "changed": 6, "unchanged": 4,
                           "incomplete": 0, "unidentified": 0, "ambiguous": 0}),
        "{comparison:#}"
    );
    let relationship_findings: Vec<(String, String)> = findings(&result)
        .into_iter()
        .filter(|(rule, _)| rule == "compare.relationship")
        .collect();
    assert_eq!(relationship_findings.len(), 6, "{result:#}");
}

#[test]
fn an_unchanged_model_reports_no_relationship_difference() {
    let case = Case::new("relationships-unchanged");
    let before = case.write("r1/model.ifc", &building(100, 1, 1));
    let after = case.write("r2/model.ifc", &building(700, 1, 1));
    let output = case.compare(&before, &after, &["--summary"]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let text = stdout(&output);
    assert!(
        text.contains("objects: 0 added · 0 removed · 0 changed · 10 unchanged"),
        "{text}"
    );
}

/// One extruded box, `size` long, wide and deep, centred in plan at `at`'s
/// `x`, `y` and resting at its `z`; `product` names `PL` and `REP`.
fn solid(
    base: u32,
    [x, y, z]: [f64; 3],
    [length, width, depth]: [f64; 3],
    product: &str,
) -> String {
    let [
        origin,
        frame,
        placement,
        centre,
        position,
        profile,
        extrusion,
        shape,
        definition,
        object,
    ] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9].map(|offset| base + offset);
    format!(
        "#{origin}=IFCCARTESIANPOINT((0.,0.,{z:.2}));\n\
         #{frame}=IFCAXIS2PLACEMENT3D(#{origin},$,$);\n\
         #{placement}=IFCLOCALPLACEMENT($,#{frame});\n\
         #{centre}=IFCCARTESIANPOINT(({x:.2},{y:.2}));\n\
         #{position}=IFCAXIS2PLACEMENT2D(#{centre},$);\n\
         #{profile}=IFCRECTANGLEPROFILEDEF(.AREA.,$,#{position},{length:.2},{width:.2});\n\
         #{extrusion}=IFCEXTRUDEDAREASOLID(#{profile},#2,#4,{depth:.2});\n\
         #{shape}=IFCSHAPEREPRESENTATION(#5,'Body','SweptSolid',(#{extrusion}));\n\
         #{definition}=IFCPRODUCTDEFINITIONSHAPE($,$,(#{shape}));\n\
         #{object}={};\n",
        product
            .replace("PL", &format!("#{placement}"))
            .replace("REP", &format!("#{definition}")),
    )
}

/// Walls 4 m long, 0.2 m thick and 3 m high, each voided by a 1 m wide, 2 m
/// high opening. A wall is `(wall GlobalId, opening GlobalId, y, x,
/// opening)`: placed at `y`, starting at `x`, its opening `opening` metres
/// along it. `first` offsets every entity number.
fn walls_with_openings(first: u32, walls: &[(&str, &str, f64, f64, f64)]) -> String {
    let mut data = String::new();
    for (index, (wall, opening_id, y, x, opening)) in walls.iter().enumerate() {
        let base = first + 30 * u32::try_from(index).unwrap();
        data.push_str(&solid(
            base,
            [x + 2.0, y + 0.1, 0.0],
            [4.0, 0.2, 3.0],
            &format!("IFCWALL('{wall}',$,$,$,$,PL,REP,$,$)"),
        ));
        data.push_str(&solid(
            base + 10,
            [x + opening + 0.5, y + 0.1, 0.5],
            [1.0, 0.4, 2.0],
            &format!("IFCOPENINGELEMENT('{opening_id}',$,$,$,$,PL,REP,$,.OPENING.)"),
        ));
        let _ = writeln!(
            data,
            "#{v}=IFCRELVOIDSELEMENT('{v:022}',$,$,$,#{w},#{h});",
            v = base + 20,
            w = base + 9,
            h = base + 19,
        );
    }
    format!(
        "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION((''),'2;1');\nFILE_NAME('n','t',(''),(''),'p','o','a');\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n\
         #1=IFCCARTESIANPOINT((0.,0.,0.));\n\
         #2=IFCAXIS2PLACEMENT3D(#1,$,$);\n\
         #4=IFCDIRECTION((0.,0.,1.));\n\
         #5=IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.E-05,#2,$);\n\
         #7=IFCSIUNIT(*,.LENGTHUNIT.,$,.METRE.);\n\
         #8=IFCUNITASSIGNMENT((#7));\n\
         #9=IFCPROJECT('0000000000000000000009',$,'P',$,$,$,$,(#5),#8);\n\
         {data}ENDSEC;\nEND-ISO-10303-21;\n"
    )
}

const MOVED_OPENING: &str = "1WallMovedOpening00001";
const RE_EXPORTED: &str = "1WallReExported0000001";
const SHIFTED: &str = "1WallShifted0000000001";

#[test]
fn a_mesh_comparison_sees_a_moved_opening_inside_unchanged_bounds() {
    let case = Case::new("mesh");
    let before = case.write(
        "r1/model.ifc",
        &walls_with_openings(
            100,
            &[
                (MOVED_OPENING, "1OpeningMoved000000001", 0.0, 0.0, 1.0),
                (RE_EXPORTED, "1OpeningReExported0001", 5.0, 0.0, 1.0),
                (SHIFTED, "1OpeningShifted0000001", 10.0, 0.0, 1.0),
            ],
        ),
    );
    // Renumbered: the first opening moved 0.5 m, the second wall exported
    // again as it was, the third moved 0.25 m along itself, exactly the
    // tolerance.
    let after = case.write(
        "r2/model.ifc",
        &walls_with_openings(
            700,
            &[
                (SHIFTED, "1OpeningShifted0000001", 10.0, 0.25, 1.0),
                (RE_EXPORTED, "1OpeningReExported0001", 5.0, 0.0, 1.0),
                (MOVED_OPENING, "1OpeningMoved000000001", 0.0, 0.0, 1.5),
            ],
        ),
    );
    let saved = case.path("comparison.json");
    let output = case.compare(
        &before,
        &after,
        &[
            "--geometry",
            "--geometry-mode",
            "mesh",
            "--length-tolerance",
            "0.25",
            "--report",
            saved.to_str().unwrap(),
        ],
    );
    assert_eq!(output.status.code(), Some(3), "{}", stderr(&output));
    let result: Value = serde_json::from_str(&std::fs::read_to_string(&saved).unwrap()).unwrap();
    let comparison = &result["comparison"];
    assert_eq!(comparison["geometry_mode"], "mesh", "{comparison:#}");

    let moved = object(comparison, MOVED_OPENING);
    assert_eq!(moved["state"], "changed", "{moved:#}");
    let change = &moved["changes"][0];
    assert_eq!(
        (&change["facet"], &change["measure"]),
        (&"geometry".into(), &"mesh".into())
    );
    assert!(
        (change["lower"].as_f64().unwrap() - 0.5).abs() < 1e-3,
        "{moved:#}"
    );
    assert!(change["witness"]["from"].is_array(), "{moved:#}");

    // The re-export is unchanged, so only counted, and so is the shift by
    // the tolerance: within the rounding of its coordinates it is at it.
    for unchanged in [RE_EXPORTED, SHIFTED] {
        assert!(
            comparison["objects"]
                .as_array()
                .unwrap()
                .iter()
                .all(|object| object["identity"] != unchanged),
            "{comparison:#}"
        );
    }

    assert_eq!(
        findings(&result),
        vec![("compare.geometry".into(), "#769".into())]
    );
    let evidence = result["report"]["findings"][0]["evidence"]
        .as_array()
        .unwrap();
    assert!(
        evidence.iter().any(|entry| entry["locator"]
            .as_str()
            .unwrap()
            .starts_with("comparison:witness:mesh:")),
        "{evidence:#?}"
    );
    let gaps = result["report"]["not_evaluated"].as_array().unwrap();
    assert!(gaps.is_empty(), "{gaps:#?}");

    // Without `--geometry` a mode is a usage error.
    let output = case.compare(&before, &after, &["--geometry-mode", "mesh"]);
    assert_eq!(output.status.code(), Some(2), "{}", stderr(&output));
}

/// Round columns 0.2 m in radius and 3 m high, one per `(GlobalId, x)`,
/// standing at `x` along the x axis. `first` offsets every entity number.
fn round_columns(first: u32, columns: &[(&str, f64)]) -> String {
    let mut data = String::new();
    for (index, (column, x)) in columns.iter().enumerate() {
        let base = first + 10 * u32::try_from(index).unwrap();
        let [point, frame, placement, profile, solid, shape, definition] =
            [0, 1, 2, 3, 4, 5, 6].map(|offset| base + offset);
        let _ = write!(
            data,
            "#{point}=IFCCARTESIANPOINT(({x:.4},0.,0.));\n\
             #{frame}=IFCAXIS2PLACEMENT3D(#{point},$,$);\n\
             #{placement}=IFCLOCALPLACEMENT($,#{frame});\n\
             #{profile}=IFCCIRCLEPROFILEDEF(.AREA.,$,$,0.2);\n\
             #{solid}=IFCEXTRUDEDAREASOLID(#{profile},#2,#4,3.);\n\
             #{shape}=IFCSHAPEREPRESENTATION(#5,'Body','SweptSolid',(#{solid}));\n\
             #{definition}=IFCPRODUCTDEFINITIONSHAPE($,$,(#{shape}));\n\
             #{object}=IFCCOLUMN('{column}',$,$,$,$,#{placement},#{definition},$,$);\n",
            object = base + 7,
        );
    }
    format!(
        "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION((''),'2;1');\nFILE_NAME('n','t',(''),(''),'p','o','a');\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n\
         #1=IFCCARTESIANPOINT((0.,0.,0.));\n\
         #2=IFCAXIS2PLACEMENT3D(#1,$,$);\n\
         #4=IFCDIRECTION((0.,0.,1.));\n\
         #5=IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.E-05,#2,$);\n\
         #7=IFCSIUNIT(*,.LENGTHUNIT.,$,.METRE.);\n\
         #8=IFCUNITASSIGNMENT((#7));\n\
         #9=IFCPROJECT('0000000000000000000009',$,'P',$,$,$,$,(#5),#8);\n\
         {data}ENDSEC;\nEND-ISO-10303-21;\n"
    )
}

const MOVED_COLUMN: &str = "1ColumnMovedMillimetre";
const SAME_COLUMN: &str = "1ColumnReExported00001";

/// A round column's mesh is a tessellation, so its surface distance is
/// certified only between the two revisions' exact boundaries: a column
/// moved by a millimetre has changed against a half-millimetre tolerance, a
/// re-exported one is unchanged, and without the boundaries both are
/// left open.
#[test]
fn a_mesh_comparison_measures_curved_bodies_between_exact_boundaries() {
    let case = Case::new("mesh-boundaries");
    let before = case.write(
        "r1/model.ifc",
        &round_columns(100, &[(MOVED_COLUMN, 0.0), (SAME_COLUMN, 5.0)]),
    );
    let after = case.write(
        "r2/model.ifc",
        &round_columns(500, &[(SAME_COLUMN, 5.0), (MOVED_COLUMN, 0.001)]),
    );
    let run = |extra: &[&str]| {
        let saved = case.path("comparison.json");
        let mut args = vec![
            "--geometry",
            "--geometry-mode",
            "mesh",
            "--length-tolerance",
            "0.0005",
            "--report",
            saved.to_str().unwrap(),
        ];
        args.extend_from_slice(extra);
        let output = case.compare(&before, &after, &args);
        let result: Value =
            serde_json::from_str(&std::fs::read_to_string(&saved).unwrap()).unwrap();
        (output, result)
    };

    let (output, result) = run(&[]);
    assert_eq!(output.status.code(), Some(3), "{}", stderr(&output));
    assert_eq!(result["geometry"]["tessellated"], 4, "{result:#}");
    assert_eq!(result["geometry"]["exact_boundaries"], 4, "{result:#}");
    let comparison = &result["comparison"];
    let moved = object(comparison, MOVED_COLUMN);
    assert_eq!(moved["state"], "changed", "{moved:#}");
    // Its placement moved too; the geometry is measured between boundaries.
    let change = moved["changes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|change| change["facet"] == "geometry")
        .unwrap_or_else(|| panic!("a geometry change: {moved:#}"));
    assert_eq!(change["measure"], "boundary", "{moved:#}");
    let (lower, upper) = (
        change["lower"].as_f64().unwrap(),
        change["upper"].as_f64().unwrap(),
    );
    // The moved boundary is matched as a translate (axiolid/kernel#227):
    // the interval closes to the micrometre asked.
    assert!(
        lower > 0.000_998 && lower <= 0.001 && (0.001..0.001_002).contains(&upper),
        "{moved:#}"
    );
    assert!(
        comparison["objects"]
            .as_array()
            .unwrap()
            .iter()
            .all(|object| object["identity"] != SAME_COLUMN),
        "{comparison:#}"
    );
    let geometry = result["report"]["findings"]
        .as_array()
        .unwrap()
        .iter()
        .find(|finding| finding["rule_id"] == "compare.geometry")
        .unwrap_or_else(|| panic!("a geometry finding: {result:#}"));
    let evidence = geometry["evidence"].as_array().unwrap();
    for prefix in ["comparison:witness:boundary:", "comparison:exact-boundary:"] {
        assert!(
            evidence
                .iter()
                .any(|entry| entry["locator"].as_str().unwrap().starts_with(prefix)),
            "{prefix}: {evidence:#?}"
        );
    }

    // Meshes alone certify nothing about either column's geometry; the
    // moved one's placement still changed.
    let (output, result) = run(&["--no-exact-boundaries"]);
    assert_eq!(output.status.code(), Some(3), "{}", stderr(&output));
    assert_eq!(
        result["geometry"].get("exact_boundaries"),
        None,
        "{result:#}"
    );
    assert_eq!(
        findings(&result),
        vec![("compare.placement".into(), "#517".into())]
    );
    let comparison = &result["comparison"];
    for (column, state) in [(MOVED_COLUMN, "changed"), (SAME_COLUMN, "incomplete")] {
        let open = object(comparison, column);
        assert_eq!(open["state"], state, "{open:#}");
        assert_eq!(open["unresolved"][0]["facet"], "geometry", "{open:#}");
        assert!(
            open["unresolved"][0]["detail"]
                .as_str()
                .unwrap()
                .contains("is a tessellation"),
            "{open:#}"
        );
    }

    // The option belongs to `--geometry`.
    let output = case.compare(&before, &after, &["--no-exact-boundaries"]);
    assert_eq!(output.status.code(), Some(2), "{}", stderr(&output));
}

#[test]
fn every_property_set_is_listed_and_compared_on_request() {
    let case = Case::new("revisions-property-sets");
    let before = case.write("r1/model.ifc", &base());
    let after = case.write("r2/model.ifc", &revised());
    let saved = case.path("comparison.json");
    let run = |extra: &[&str]| {
        let mut args = vec!["--report", saved.to_str().unwrap()];
        args.extend_from_slice(extra);
        let output = case.compare(&before, &after, &args);
        let result: Value =
            serde_json::from_str(&std::fs::read_to_string(&saved).unwrap()).unwrap();
        (output, result)
    };
    for extra in [
        &["--all-property-sets"][..],
        &["--property-set", "Pset_WallCommon"],
    ] {
        let (output, result) = run(extra);
        assert_eq!(output.status.code(), Some(3), "{}", stderr(&output));
        let rated = object(&result["comparison"], RATED);
        assert_eq!(rated["state"], "changed", "{result:#}");
        assert!(
            rated["changes"][0]["detail"]
                .as_str()
                .unwrap()
                .contains("Pset_WallCommon.FireRating"),
            "{result:#}"
        );
    }
}
