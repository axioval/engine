//! A report with findings, a not-evaluated outcome and two tables written
//! as a workbook and read back from its archive.
#![allow(missing_docs)]

use std::io::{Cursor, Read as _};

use axioval_ir::causes::Cause;
use axioval_ir::contract::LocalizedText;
use axioval_ir::names::Names;
use axioval_ir::wording::Locale;
use axioval_ir::{
    ExternalId, Finding, NotEvaluated, NotEvaluatedReason, Object, ObjectId, Project,
    QuantityDimension, Report, ReportColumn, ReportTable, ReportValue, RuleId, Scope, Severity,
    SourceId,
};
use axioval_xlsx::{Options, export, sheet_names};

fn wall(n: u32) -> ObjectId {
    ObjectId::new(SourceId::new("ifc", "model.ifc").unwrap(), format!("#{n}")).unwrap()
}

fn project() -> Project {
    Project::new(vec![
        Object::new(wall(1), "IfcWall")
            .with_external_id(ExternalId::new("ifc-globalid", "0000000000000000000001").unwrap()),
        Object::new(wall(2), "IfcWall"),
    ])
    .unwrap()
}

/// `takeoff` of rule `walls`: an exact count, a bounded area and an
/// unknown area; `levels` of rule `storeys`: one text column, unknown.
fn report() -> Report {
    let rule = RuleId::new("walls").unwrap();
    let mut takeoff = ReportTable::grouped(
        rule.clone(),
        "takeoff",
        vec!["storey".to_owned()],
        vec![
            ReportColumn::number("count"),
            ReportColumn::quantity("sum_area", QuantityDimension::Area),
        ],
    )
    .unwrap();
    takeoff
        .push_group_row(
            Scope::Project,
            vec!["EG".to_owned()],
            vec![
                ReportValue::exact(2.0),
                ReportValue::measured(2.999_999, 3.000_001),
            ],
        )
        .unwrap();
    takeoff
        .push_group_row(
            Scope::Project,
            vec!["OG".to_owned()],
            vec![ReportValue::exact(1.0), ReportValue::Unknown],
        )
        .unwrap();
    let mut levels = ReportTable::new(
        RuleId::new("storeys").unwrap(),
        "levels",
        vec![ReportColumn::text("name")],
    )
    .unwrap();
    levels
        .push_row(wall(1), vec![ReportValue::Unknown])
        .unwrap();
    levels
        .push_row(wall(2), vec![ReportValue::text("W2")])
        .unwrap();
    Report {
        findings: vec![
            Finding::new(rule.clone(), wall(1), Severity::Error, "too thin")
                .with_related([wall(2)]),
        ],
        not_evaluated: vec![NotEvaluated {
            explanation: None,
            wording: None,
            rule_id: rule,
            scope: wall(2).into(),
            reason: NotEvaluatedReason::MissingService,
            message: "no geometry".to_owned(),
            location: None,
        }],
        tables: vec![takeoff, levels],
        ..Report::default()
    }
}

fn options() -> Options {
    Options {
        external_id_scheme: Some("ifc-globalid".to_owned()),
        ..Options::new(1_790_416_800)
    }
}

fn entry(bytes: &[u8], name: &str) -> String {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut text = String::new();
    archive
        .by_name(name)
        .unwrap()
        .read_to_string(&mut text)
        .unwrap();
    text
}

/// The `<c>` element of `cell` in `sheet`.
fn cell<'a>(sheet: &'a str, cell: &str) -> &'a str {
    let start = sheet
        .find(&format!("<c r=\"{cell}\""))
        .unwrap_or_else(|| panic!("no cell {cell} in {sheet}"));
    let rest = &sheet[start..];
    let open = rest.find('>').unwrap();
    if rest[..open].ends_with('/') {
        return &rest[..=open];
    }
    &rest[..rest.find("</c>").unwrap() + 4]
}

#[test]
fn two_tables_write_two_sheets_with_numeric_cells() {
    let bytes = export(&report(), &project(), &options()).unwrap();
    let workbook = entry(&bytes, "xl/workbook.xml");
    for name in ["Findings", "Not evaluated", "takeoff", "levels"] {
        assert!(workbook.contains(&format!("name=\"{name}\"")), "{workbook}");
    }
    assert_eq!(workbook.matches("<sheet ").count(), 4, "{workbook}");

    let strings = entry(&bytes, "xl/sharedStrings.xml");
    for text in [
        "sum_area lower [m²]",
        "sum_area upper [m²]",
        "sum_area exactness",
        "count lower",
        "bounded",
        "exact",
        "not evaluated",
        "0000000000000000000001",
        "missing_service",
    ] {
        assert!(strings.contains(text), "{text}: {strings}");
    }

    // Row 3 is EG: scope, kind, GlobalId, storey, then count and area.
    let takeoff = entry(&bytes, "xl/worksheets/sheet3.xml");
    assert_eq!(cell(&takeoff, "E3"), "<c r=\"E3\"><v>2</v></c>");
    assert_eq!(cell(&takeoff, "F3"), "<c r=\"F3\"><v>2</v></c>");
    // The interval keeps both bounds as numbers.
    assert_eq!(cell(&takeoff, "H3"), "<c r=\"H3\"><v>2.999999</v></c>");
    assert_eq!(cell(&takeoff, "I3"), "<c r=\"I3\"><v>3.000001</v></c>");
    // The unknown area is two shaded blanks and a `not evaluated` marker.
    assert!(!cell(&takeoff, "H4").contains("<v>"), "{takeoff}");
    assert!(cell(&takeoff, "H4").contains(" s=\""), "{takeoff}");
    assert!(cell(&takeoff, "J4").contains("t=\"s\""), "{takeoff}");

    // An unknown text value is a shaded blank, not an empty string.
    let levels = entry(&bytes, "xl/worksheets/sheet4.xml");
    assert!(!cell(&levels, "D3").contains("<v>"), "{levels}");
    assert!(cell(&levels, "D3").contains(" s=\""), "{levels}");
    assert!(cell(&levels, "D4").contains("t=\"s\""), "{levels}");

    let findings = entry(&bytes, "xl/worksheets/sheet1.xml");
    assert!(findings.contains("<c r=\"A3\""), "{findings}");
}

#[test]
fn the_same_report_writes_the_same_bytes() {
    let first = export(&report(), &project(), &options()).unwrap();
    let second = export(&report(), &project(), &options()).unwrap();
    assert_eq!(first, second);
    let core = entry(&first, "docProps/core.xml");
    assert!(core.contains("2026-09-26T"), "{core}");
}

#[test]
fn tables_sharing_a_name_are_told_apart_by_rule() {
    let table = |rule: &str| {
        ReportTable::new(
            RuleId::new(rule).unwrap(),
            "takeoff",
            vec![ReportColumn::number("count")],
        )
        .unwrap()
    };
    let long = "a".repeat(40);
    let names = sheet_names(&[
        table("walls"),
        table("doors"),
        ReportTable::new(
            RuleId::new(&long).unwrap(),
            "findings",
            vec![ReportColumn::number("count")],
        )
        .unwrap(),
    ]);
    assert_eq!(names, ["walls takeoff", "doors takeoff", "findings (2)"]);
}

/// The texts of the cells of `row` in `sheet`, a blank one left out.
fn row(bytes: &[u8], sheet: &str, row: u32) -> Vec<(String, String)> {
    let strings = entry(bytes, "xl/sharedStrings.xml");
    let strings: Vec<&str> = strings
        .split("<si>")
        .skip(1)
        .map(|item| {
            let text = &item[item.find("<t").unwrap()..];
            &text[text.find('>').unwrap() + 1..text.find("</t>").unwrap()]
        })
        .collect();
    let sheet = entry(bytes, sheet);
    let start = sheet.find(&format!("<row r=\"{row}\"")).unwrap();
    let cells = &sheet[start..start + sheet[start..].find("</row>").unwrap()];
    cells
        .split("<c r=\"")
        .skip(1)
        // A text is an index among the shared ones; a number is itself.
        .filter(|cell| cell.contains("t=\"s\""))
        .filter_map(|cell| {
            let index: usize = cell.split("<v>").nth(1)?.split('<').next()?.parse().ok()?;
            let place = cell.split('"').next()?.trim_end_matches(char::is_numeric);
            Some((place.to_owned(), strings[index].to_owned()))
        })
        .collect()
}

const FINDINGS: &str = "xl/worksheets/sheet1.xml";

#[test]
fn rules_and_objects_have_a_column_for_their_names() {
    let bytes = |names: Names, locale| {
        let options = Options {
            names,
            locale,
            ..options()
        };
        export(&report(), &project(), &options).unwrap()
    };
    let names = Names {
        rules: [(
            "walls".to_owned(),
            LocalizedText {
                default: "Walls & <b>".to_owned(),
                translations: [("de".to_owned(), "Wände & <b>".to_owned())].into(),
            },
        )]
        .into(),
        objects: [(wall(1), "door <1>".to_owned())].into(),
        ..Names::default()
    };
    for (locale, walls, headings) in [
        (
            Locale::En,
            "Walls &amp; &lt;b&gt;",
            ["rule", "rule name", "kind", "name"],
        ),
        (
            Locale::De,
            "Wände &amp; &lt;b&gt;",
            ["Regel", "Name der Regel", "Art", "Name"],
        ),
    ] {
        let bytes = bytes(names.clone(), locale);
        let has = |sheet: &str, line: u32, place: &str, text: &str| {
            let cells = row(&bytes, sheet, line);
            assert!(
                cells.contains(&(place.to_owned(), text.to_owned())),
                "{place}{line} {text}: {cells:?}"
            );
        };
        for (place, heading) in ["C", "D", "H", "I"].into_iter().zip(headings) {
            has(FINDINGS, 1, place, heading);
        }
        has(FINDINGS, 2, "C", "walls");
        has(FINDINGS, 2, "D", walls);
        has(FINDINGS, 2, "H", "IfcWall");
        has(FINDINGS, 2, "I", "door &lt;1&gt;");
        has(FINDINGS, 2, "J", "0000000000000000000001");
        // The wall that was not evaluated has no name.
        assert!(
            !row(&bytes, FINDINGS, 3)
                .iter()
                .any(|(place, _)| place == "I")
        );
        has("xl/worksheets/sheet4.xml", 2, "C", headings[3]);
        has("xl/worksheets/sheet4.xml", 3, "C", "door &lt;1&gt;");
    }
    // Without names the columns are the ones there were before names.
    let bytes = bytes(Names::default(), Locale::En);
    let headings: Vec<String> = row(&bytes, FINDINGS, 1)
        .into_iter()
        .map(|(_, heading)| heading)
        .collect();
    assert_eq!(
        headings,
        [
            "outcome",
            "id",
            "rule",
            "severity",
            "reason",
            "scope",
            "kind",
            "ifc-globalid",
            "categories",
            "message",
            "related",
            "storeys",
            "spaces",
            "location unresolved",
            "decision",
            "decided by",
            "decided at",
            "assigned to",
            "due",
            "priority",
            "labels",
            "since the decision",
        ]
    );
}

#[test]
fn what_was_not_evaluated_has_a_sheet_by_cause() {
    const CAUSES: &str = "xl/worksheets/sheet2.xml";
    let open = |n: u32, message: String| NotEvaluated {
        message,
        scope: wall(n).into(),
        ..report().not_evaluated.remove(0)
    };
    let mut report = report();
    report.not_evaluated = vec![
        open(1, "no geometry".to_owned()),
        open(1, "it lies 3 m away".to_owned()),
        open(2, "it lies 4 m away".to_owned()),
    ];
    let bytes = export(&report, &project(), &options()).unwrap();
    assert!(entry(&bytes, "xl/workbook.xml").contains("name=\"Not evaluated\""));
    let texts = |bytes: &[u8], line| {
        row(bytes, CAUSES, line)
            .into_iter()
            .map(|(place, text)| format!("{place} {text}"))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        texts(&bytes, 1),
        [
            "A cause",
            "B outcomes",
            "C objects",
            "D rules",
            "E model data",
            "F code",
            "G example",
        ]
    );
    assert_eq!(
        texts(&bytes, 2),
        ["A it lies … m away", "D walls", "G it lies 3 m away"]
    );
    let sheet = entry(&bytes, CAUSES);
    for (place, count) in [("B2", 2), ("C2", 2), ("B3", 1), ("C3", 1)] {
        assert!(
            cell(&sheet, place).ends_with(&format!("<v>{count}</v></c>")),
            "{place}: {sheet}"
        );
    }
    // The host's causes, where they account for every outcome.
    let options = Options {
        causes: vec![Cause {
            text: "Modell <lose>".to_owned(),
            code: Some("apart".to_owned()),
            outcomes: 3,
            objects: 2,
            rules: ["walls".to_owned()].into(),
            model_data: 2,
            first: 1,
            members: vec![1, 2, 3],
        }],
        locale: Locale::De,
        ..options()
    };
    let bytes = export(&report, &project(), &options).unwrap();
    assert!(entry(&bytes, "xl/workbook.xml").contains("name=\"Nicht ausgewertet\""));
    assert_eq!(
        texts(&bytes, 2),
        [
            "A Modell &lt;lose&gt;",
            "D walls",
            "E 2 von 3",
            "F apart",
            "G it lies 3 m away",
        ]
    );
    // A report that left nothing open has no such sheet.
    report.not_evaluated.clear();
    let bytes = export(&report, &project(), &options).unwrap();
    assert!(!entry(&bytes, "xl/workbook.xml").contains("Nicht ausgewertet"));
}

#[test]
fn a_cell_holds_what_fits_and_says_what_it_leaves_out() {
    let mut report = report();
    // Every character two UTF-16 units, as Excel counts them.
    let long = "\u{1f6aa}".repeat(40_000);
    report.findings[0].message.clone_from(&long);
    report.findings[0].related = (2..5_002).map(wall).collect();
    report.findings[0].categories = vec!["x".repeat(32_767)];
    report.not_evaluated[0].message = "y".repeat(32_768);
    report.tables[1] = {
        let mut levels = ReportTable::new(
            RuleId::new("storeys").unwrap(),
            "levels",
            vec![ReportColumn::text("name")],
        )
        .unwrap();
        levels
            .push_row(wall(1), vec![ReportValue::text(long.clone())])
            .unwrap();
        levels
    };
    let at = |bytes: &[u8], line, place: &str| {
        row(bytes, FINDINGS, line)
            .into_iter()
            .find(|(at, _)| at == place)
            .unwrap_or_else(|| panic!("no {place}{line}"))
            .1
    };
    let written = export(&report, &project(), &options()).unwrap();
    // The longest text a cell holds is whole.
    assert_eq!(at(&written, 2, "I").len(), 32_767);
    let message = at(&written, 2, "J");
    assert!(message.encode_utf16().count() <= 32_767);
    let shown = message.matches('\u{1f6aa}').count();
    assert!(
        message.ends_with(&format!("\u{1f6aa}… (+{} characters)", 40_000 - shown)),
        "{shown}"
    );
    assert!(shown > 16_000, "{shown}");
    assert!(at(&written, 3, "J").ends_with(" characters)"));
    // The first objects, and how many more.
    let related = at(&written, 2, "K");
    assert!(
        related.starts_with("ifc:model.ifc/#2, ")
            && related.ends_with("ifc:model.ifc/#21, and 4980 more"),
        "{related}"
    );
    let german = Options {
        cited: 1,
        locale: Locale::De,
        ..options()
    };
    let written = export(&report, &project(), &german).unwrap();
    assert_eq!(at(&written, 2, "K"), "ifc:model.ifc/#2, und 4999 weitere");
    assert!(at(&written, 2, "J").ends_with(" Zeichen)"));
}
