//! A check with `--locale de` prints no English but what stands on purpose:
//! codes, words of the model or of a package, and texts quoted in „…“ or
//! backticks (#550).
//!
//! The first test runs everywhere, over one small model. The second runs
//! where `AXIOVAL_PARITY_MODELS` names the public models, over every parity
//! case, and with `IDS_TEST_CASES` naming buildingSMART's IDS test cases
//! over those too.
#![allow(missing_docs)]

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../..");

/// Common English words that are no German ones.
const ENGLISH: [&str; 44] = [
    "the",
    "of",
    "is",
    "not",
    "and",
    "are",
    "cannot",
    "with",
    "which",
    "its",
    "to",
    "has",
    "have",
    "from",
    "than",
    "that",
    "this",
    "or",
    "but",
    "be",
    "by",
    "no",
    "for",
    "each",
    "where",
    "without",
    "between",
    "outside",
    "only",
    "more",
    "other",
    "any",
    "could",
    "does",
    "because",
    "required",
    "missing",
    "unknown",
    "found",
    "evaluated",
    "measured",
    "stated",
    "value",
    "failed",
];

/// Whether `word` of a line is an English one.
fn is_english(word: &str) -> bool {
    // The last word of a line cut short may be the start of any.
    if word.ends_with('…') {
        return false;
    }
    let word = word.trim_matches(|next: char| !next.is_alphanumeric());
    ENGLISH.contains(&word.to_ascii_lowercase().as_str())
}

fn has_english(text: &str) -> bool {
    text.split_whitespace().any(is_english)
}

/// `line` without what stands quoted in it.
fn unquoted(line: &str) -> String {
    let mut text = line.to_owned();
    for (open, close) in [('„', '“'), ('`', '`'), ('"', '"'), ('\'', '\'')] {
        while let Some(start) = text.find(open) {
            let within = start + open.len_utf8();
            let end = match text[within..].find(close) {
                Some(length) => within + length + close.len_utf8(),
                // A quote the summary cut short.
                None if text.ends_with('…') => text.len(),
                None => break,
            };
            text.replace_range(start..end, " ");
        }
    }
    text
}

/// `line` without the `authored` words, each at its length or cut short.
fn without(line: &str, authored: &BTreeSet<String>) -> String {
    let mut text = line.to_owned();
    for words in authored {
        let head: String = words.chars().take(12).collect();
        while let Some(start) = text.find(&head) {
            let same: usize = text[start..]
                .chars()
                .zip(words.chars())
                .take_while(|(said, word)| said == word)
                .map(|(said, _)| said.len_utf8())
                .sum();
            text.replace_range(start..start + same, " ");
        }
    }
    text
}

/// The lines of `html` a browser shows.
fn shown(html: &str) -> String {
    let mut text = String::new();
    let mut rest = html;
    while let Some(open) = rest.find('<') {
        text.push_str(&rest[..open]);
        text.push('\n');
        rest = &rest[open..];
        let end = ["style", "script"]
            .iter()
            .find(|tag| rest[1..].starts_with(**tag))
            .and_then(|tag| rest.find(&format!("</{tag}>")));
        rest = &rest[end.unwrap_or(0)..];
        rest = rest.find('>').map_or("", |close| &rest[close + 1..]);
        if end.is_some() {
            rest = rest.find('>').map_or("", |_| rest);
        }
    }
    text.push_str(rest);
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&")
}

/// Every string of a JSON file or a model that has an English word in it.
fn authored(paths: &[&Path]) -> BTreeSet<String> {
    fn walk(value: &serde_json::Value, into: &mut BTreeSet<String>) {
        match value {
            serde_json::Value::String(text) => {
                into.insert(text.clone());
            }
            serde_json::Value::Array(values) => values.iter().for_each(|value| walk(value, into)),
            serde_json::Value::Object(fields) => {
                for (key, value) in fields {
                    into.insert(key.clone());
                    walk(value, into);
                }
            }
            _ => {}
        }
    }
    let mut found = BTreeSet::new();
    for path in paths {
        let text = String::from_utf8_lossy(&std::fs::read(path).unwrap()).into_owned();
        match path.extension().and_then(|ending| ending.to_str()) {
            Some("json") => walk(&serde_json::from_str(&text).unwrap(), &mut found),
            // Between the tags, and in the attributes.
            Some("ids") => found.extend(
                text.split(['<', '>', '"'])
                    .map(|part| part.trim().to_owned()),
            ),
            _ => found.extend(text.split('\'').map(str::to_owned)),
        }
    }
    found.retain(|text| text.chars().count() > 1 && has_english(text));
    found
}

fn axioval(directory: &Path, arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_axioval"))
        .current_dir(directory)
        .env_remove("SOURCE_DATE_EPOCH")
        .args(arguments)
        .output()
        .unwrap()
}

/// The English lines a German check with `arguments` prints: on both
/// streams, in its HTML report and in the listings of its saved result.
fn english(directory: &Path, arguments: &[&str], inputs: &[&Path]) -> BTreeSet<String> {
    let _ = std::fs::remove_dir_all(directory);
    std::fs::create_dir_all(directory).unwrap();
    let mut texts = Vec::new();
    let mut keep = |output: Output| {
        texts.push(String::from_utf8(output.stdout).unwrap());
        texts.push(String::from_utf8(output.stderr).unwrap());
        output.status.code()
    };
    let check = |extra: &[&str]| {
        axioval(
            directory,
            &[&["check", "--locale", "de"], arguments, extra].concat(),
        )
    };
    let ended = keep(check(&[
        "--summary",
        "--html",
        "a.html",
        "--report",
        "a.json",
    ]));
    if ended == Some(1) && texts[1].contains("kann so nicht funktionieren") {
        // The audit refused the document, so nothing was checked.
        return texts[1]
            .lines()
            .filter(|line| has_english(&unquoted(line)))
            .map(str::to_owned)
            .collect();
    }
    assert!(
        matches!(ended, Some(0 | 3 | 4)),
        "{arguments:?}:\n{}",
        texts.concat()
    );
    // Without a summary each record stands on stderr by itself.
    let output = check(&["--report", "b.json"]);
    texts.push(String::from_utf8(output.stderr).unwrap());
    for section in [
        "findings",
        "not-evaluated",
        "integrity",
        "geometry",
        "tables",
        "stale-decisions",
        "unmatched-topics",
    ] {
        let output = axioval(
            directory,
            &[
                "report",
                "a.json",
                "--locale",
                "de",
                "--limit",
                "100000",
                "--section",
                section,
            ],
        );
        assert!(output.status.success(), "{section}");
        texts.push(String::from_utf8(output.stdout).unwrap());
        texts.push(String::from_utf8(output.stderr).unwrap());
    }
    let html = std::fs::read_to_string(directory.join("a.html")).unwrap();
    texts.push(shown(&html));
    let mut authored = authored(inputs);
    // The report names a file by its path.
    authored.extend(inputs.iter().map(|path| path.display().to_string()));
    let lines: BTreeSet<&str> = texts
        .iter()
        .flat_map(|text| text.lines())
        // The locator of a measurement's evidence is a code.
        .filter(|line| !line.trim().starts_with("axioval:measured/"))
        .collect();
    let _ = std::fs::remove_dir_all(directory);
    lines
        .into_iter()
        .filter(|line| has_english(&unquoted(line)))
        .filter(|line| has_english(&unquoted(&without(line, &authored))))
        .map(|line| line.trim().to_owned())
        .collect()
}

#[test]
fn the_detector_sees_english_and_not_what_is_quoted() {
    let authored = BTreeSet::from(["Doors of the storey".to_owned()]);
    let seen = |line: &str| has_english(&unquoted(&without(line, &authored)));
    assert!(seen("Warnung: the door is not read"));
    assert!(!seen("die Tür ist unbekannt: „not a door“, `of the`"));
    assert!(!seen("Doors of the storey: 3 Befunde"));
    assert!(!seen("Doors of the s…"));
    assert!(!seen("die Fläche ist nicht messbar: „the door of…"));
    assert!(!seen("die Fläche is…"));
    assert_eq!(
        shown("<style>a of b</style><p title=\"of\">x &amp; <b>y</b></p>")
            .split_whitespace()
            .collect::<Vec<_>>(),
        ["x", "&", "y"]
    );
}

const MODEL: &str = "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION((''),'2;1');\nFILE_NAME('n','t',(''),(''),'p','o','a');\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n\
    #1=IFCWALL('0000000000000000000001',$,'W1',$,$,$,$,$,$);\n\
    #2=IFCWALL('not a GlobalId',$,'W2',$,$,$,$,$,$);\n\
    #20=IFCBUILDINGSTOREY('0000000000000000000020',$,'Level 1',$,$,$,$,$,.ELEMENT.,0.);\n\
    #30=IFCRELCONTAINEDINSPATIALSTRUCTURE('0000000000000000000030',$,$,$,(#1,#2),#20);\n\
    #40=IFCPROPERTYSINGLEVALUE('FireRating',$,IFCLABEL('EI 90'),$);\n\
    #41=IFCPROPERTYSET('0000000000000000000041',$,'Pset_WallCommon',$,(#40));\n\
    #42=IFCRELDEFINESBYPROPERTIES('0000000000000000000042',$,$,$,(#1),#41);\n\
    ENDSEC;\nEND-ISO-10303-21;\n";

/// A specification of walls, or of `applicable`, with `requirements`.
fn specification(name: &str, occurs: &str, applicable: &str, requirements: &str) -> String {
    format!(
        "<specification name=\"{name}\" ifcVersion=\"IFC4\"><applicability {occurs}>{applicable}\
         </applicability><requirements>{requirements}</requirements></specification>"
    )
}

/// An IDS document of every facet, met and unmet, required, optional and
/// prohibited, and with a specification that is not translated.
fn requirements() -> String {
    const ANY: &str = "minOccurs=\"0\" maxOccurs=\"unbounded\"";
    const WALL: &str = "<entity><name><simpleValue>IFCWALL</simpleValue></name></entity>";
    let simple =
        |tag: &str, value: &str| format!("<{tag}><simpleValue>{value}</simpleValue></{tag}>");
    let property = |attributes: &str, name: &str, value: &str| {
        format!(
            "<property {attributes}>{}{}{value}</property>",
            simple("propertySet", "Pset_WallCommon"),
            simple("baseName", name)
        )
    };
    let rating = simple("value", "EI 30");
    let mut specifications = Vec::new();
    for cardinality in ["required", "optional", "prohibited"] {
        let attribute = format!("cardinality=\"{cardinality}\"");
        for (facet, words) in [
            ("P", property(&attribute, "FireRating", "")),
            ("V", property(&attribute, "FireRating", &rating)),
            (
                "L",
                property(
                    &format!("{attribute} dataType=\"IFCLABEL\""),
                    "FireRating",
                    &rating,
                ),
            ),
            (
                "A",
                format!(
                    "<attribute {attribute}>{}{}</attribute>",
                    simple("name", "Name"),
                    simple("value", "X")
                ),
            ),
            (
                "C",
                format!(
                    "<classification {attribute}>{}{}</classification>",
                    simple("value", "12"),
                    simple("system", "S")
                ),
            ),
            (
                "M",
                format!("<material {attribute}>{}</material>", simple("value", "M")),
            ),
            (
                "O",
                format!(
                    "<partOf {attribute} relation=\"IFCRELAGGREGATES\"><entity>{}</entity></partOf>",
                    simple("name", "IFCBUILDING")
                ),
            ),
        ] {
            // A facet without a value cannot be optional, nor can part-of.
            if cardinality == "optional" && matches!(facet, "P" | "O") {
                continue;
            }
            specifications.push(specification(
                &format!("{facet}-{cardinality}"),
                ANY,
                WALL,
                &words,
            ));
        }
    }
    let pattern = |pattern: &str| {
        format!(
            "<value><xs:restriction base=\"xs:string\"><xs:pattern value=\"{pattern}\"/></xs:restriction></value>"
        )
    };
    let entity = |name: &str| format!("<entity>{}</entity>", simple("name", name));
    specifications.extend([
        // A pattern the audit warns about.
        specification(
            "N1",
            ANY,
            WALL,
            &property("", "FireRating", &pattern(r"\i\c*")),
        ),
        // Facets that apply beside, or without, an entity.
        specification(
            "N2",
            ANY,
            &property("", "FireRating", ""),
            &property("", "IsExternal", ""),
        ),
        specification(
            "N3",
            "minOccurs=\"1\" maxOccurs=\"unbounded\"",
            &entity("IFCDOOR"),
            &property("", "FireRating", ""),
        ),
        specification("N4", "minOccurs=\"0\" maxOccurs=\"0\"", WALL, ""),
    ]);
    format!(
        "<ids xmlns=\"http://standards.buildingsmart.org/IDS\" xmlns:xs=\"http://www.w3.org/2001/XMLSchema\" \
         xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" \
         xsi:schemaLocation=\"http://standards.buildingsmart.org/IDS http://standards.buildingsmart.org/IDS/1.0/ids.xsd\">\
         <info><title>T</title></info><specifications>{}</specifications></ids>",
        specifications.concat()
    )
}

#[test]
fn a_german_check_of_an_ids_document_prints_no_english() {
    let directory = Path::new(env!("CARGO_TARGET_TMPDIR")).join("german");
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).unwrap();
    let model = directory.join("model.ifc");
    let rules = directory.join("rules.ids");
    std::fs::write(&model, MODEL).unwrap();
    std::fs::write(&rules, requirements()).unwrap();
    let found = english(
        &directory.join("run"),
        &[
            "--geometry",
            "--ids",
            rules.to_str().unwrap(),
            "--model",
            model.to_str().unwrap(),
        ],
        &[&model, &rules],
    );
    assert!(found.is_empty(), "{found:#?}");
}

fn files(directory: &Path, ending: &str) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(directory).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            found.extend(files(&path, ending));
        } else if path.extension().is_some_and(|known| known == ending) {
            found.push(path);
        }
    }
    found.sort();
    found
}

#[test]
#[ignore = "runs where AXIOVAL_PARITY_MODELS names the public models"]
fn a_german_check_of_the_public_cases_prints_no_english() {
    let models = PathBuf::from(
        std::env::var_os("AXIOVAL_PARITY_MODELS")
            .expect("AXIOVAL_PARITY_MODELS names the models scripts/parity_models.py fetch wrote"),
    );
    let models = files(&models, "ifc");
    let mut jobs: Vec<(Vec<String>, Vec<PathBuf>)> = Vec::new();
    for settings in files(&Path::new(ROOT).join("fixtures/parity/cases"), "json") {
        if !settings.ends_with("parity.json") {
            continue;
        }
        let case = settings.parent().unwrap().canonicalize().unwrap();
        let (definitions, ruleset) = (case.join("definitions.json"), case.join("ruleset.json"));
        for model in &models {
            jobs.push((
                [
                    "--geometry",
                    "--definitions",
                    definitions.to_str().unwrap(),
                    "--ruleset",
                    ruleset.to_str().unwrap(),
                    "--model",
                    model.to_str().unwrap(),
                ]
                .map(str::to_owned)
                .to_vec(),
                vec![definitions.clone(), ruleset.clone(), model.clone()],
            ));
        }
    }
    if let Some(cases) = std::env::var_os("IDS_TEST_CASES") {
        for rules in files(Path::new(&cases), "ids") {
            let model = rules.with_extension("ifc");
            if model.exists() {
                jobs.push((
                    [
                        "--ids",
                        rules.to_str().unwrap(),
                        "--model",
                        model.to_str().unwrap(),
                    ]
                    .map(str::to_owned)
                    .to_vec(),
                    vec![rules, model],
                ));
            }
        }
    }
    let next = AtomicUsize::new(0);
    let problems = Mutex::new(BTreeSet::new());
    std::thread::scope(|scope| {
        for worker in 0..4 {
            let (next, jobs, problems) = (&next, &jobs, &problems);
            scope.spawn(move || {
                let directory =
                    Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("german-{worker}"));
                while let Some((arguments, inputs)) = jobs.get(next.fetch_add(1, Ordering::Relaxed))
                {
                    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
                    let inputs: Vec<&Path> = inputs.iter().map(PathBuf::as_path).collect();
                    let found = english(&directory, &arguments, &inputs);
                    problems.lock().unwrap().extend(found);
                }
            });
        }
    });
    let problems = problems.into_inner().unwrap();
    assert!(jobs.len() > 100);
    assert!(
        problems.is_empty(),
        "{} English line(s):\n{}",
        problems.len(),
        problems
            .into_iter()
            .take(200)
            .collect::<Vec<_>>()
            .join("\n")
    );
}
