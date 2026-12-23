//! A check with `--locale de` prints no English but what stands on purpose:
//! codes, words of the model or of a package, and texts quoted in „…“ or
//! backticks (#550).
//!
//! Nor does it translate a name of the model that happens to be a word of
//! the catalogues. The types cannot tell such a name from a message: both
//! are strings, so the test checks each model twice, with its names one such
//! word and with them another word, and compares what is said.
//!
//! Both run over one small model everywhere, and where
//! `AXIOVAL_PARITY_MODELS` names the public models over every parity case,
//! with `IDS_TEST_CASES` naming buildingSMART's IDS test cases over those
//! too.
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

/// How many outcomes the causes `html` lists leave open, together.
fn summed_up(html: &str) -> usize {
    let Some((_, table)) = html.split_once("<table class=\"fixed causes\">") else {
        return 0;
    };
    let table = table.split("</table>").next().unwrap();
    table
        .split("<tr><td>")
        .skip(1)
        .map(|row| {
            let (_, count) = row.split_once("<td class=\"number\">").unwrap();
            count.split('<').next().unwrap().parse::<usize>().unwrap()
        })
        .sum()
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
/// `apart` checks a second time without a summary, where every record stands
/// on stderr by itself.
fn english(
    directory: &Path,
    arguments: &[&str],
    inputs: &[&Path],
    apart: bool,
) -> BTreeSet<String> {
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
    if apart {
        let output = check(&["--report", "b.json"]);
        texts.push(String::from_utf8(output.stderr).unwrap());
    }
    let result = std::fs::read_to_string(directory.join("a.json")).unwrap();
    let result: serde_json::Value = serde_json::from_str(&result).unwrap();
    let filled = |pointer: &str| {
        result
            .pointer(pointer)
            .and_then(serde_json::Value::as_array)
            .is_some_and(|entries| !entries.is_empty())
    };
    for (section, pointer) in [
        ("findings", "/report/findings"),
        ("not-evaluated", "/report/not_evaluated"),
        ("integrity", "/integrity"),
        ("geometry", "/geometry/unmeasured"),
        ("tables", "/report/tables"),
    ] {
        if !filled(pointer) {
            continue;
        }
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
    let open = result.pointer("/report/not_evaluated").unwrap();
    assert_eq!(
        summed_up(&html),
        open.as_array().unwrap().len(),
        "{arguments:?}: the causes do not account for every outcome"
    );
    texts.push(shown(&html));
    let authored = std::cell::LazyCell::new(|| {
        let mut authored = authored(inputs);
        // The report names a file by its path.
        authored.extend(inputs.iter().map(|path| path.display().to_string()));
        authored
    });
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
        true,
    );
    assert!(found.is_empty(), "{found:#?}");
    let arguments = ["--ids".to_owned(), rules.display().to_string()];
    let named = translated_names(&directory.join("names"), &arguments, &model).unwrap();
    assert!(named > 0);
}

/// A word every crate's catalogue may have, and one like it that none has.
const NAMES: [&str; 2] = ["door", "dooq"];

/// `model` with every name, and every text its properties state, `word`.
/// Property sets and relationships keep theirs, for rules to find them by.
fn renamed(model: &str, word: &str) -> String {
    let (header, data) = model.split_at(model.find("DATA;").unwrap());
    let mut text = header.to_owned();
    for line in data.split_inclusive('\n') {
        let entity = line.split_once('=').map_or("", |(_, entity)| entity.trim());
        let is = |kinds: &[&str]| kinds.iter().any(|kind| entity.starts_with(kind));
        let mut parts = line.split('\'');
        let first = parts.next().unwrap_or_default();
        let all = is(&[
            "IFCMATERIAL",
            "IFCPRESENTATIONLAYER",
            "IFCCLASSIFICATIONREF",
        ]);
        // An object states its GlobalId first.
        let rooted = first.ends_with('(')
            && line.split('\'').nth(1).is_some_and(|id| id.len() == 22)
            && !is(&["IFCREL", "IFCPROPERTY", "IFCELEMENTQUANTITY", "IFCPROJECT("]);
        text.push_str(first);
        let mut before = first;
        for (index, part) in parts.enumerate() {
            text.push('\'');
            let names = all
                || rooted && index > 0
                || ["IFCLABEL(", "IFCTEXT(", "IFCIDENTIFIER("]
                    .iter()
                    .any(|value| before.ends_with(value));
            // Every other part stands between quotes.
            text.push_str(if index % 2 == 0 && names { word } else { part });
            before = part;
        }
    }
    text
}

/// How many German messages a check of `model` words with a name of the
/// model, or the first that words it otherwise when the name is a word of
/// the catalogues.
fn translated_names(directory: &Path, arguments: &[String], model: &Path) -> Result<usize, String> {
    fn translations(value: &serde_json::Value, into: &mut Vec<String>) {
        match value {
            serde_json::Value::Array(values) => {
                for value in values {
                    translations(value, into);
                }
            }
            serde_json::Value::Object(fields) => {
                if let Some(text) = value.pointer("/translation/message") {
                    into.push(text.as_str().unwrap().to_owned());
                }
                for value in fields.values() {
                    translations(value, into);
                }
            }
            _ => {}
        }
    }
    let source = String::from_utf8_lossy(&std::fs::read(model).unwrap()).into_owned();
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    let [mut known, mut other] = NAMES.map(|word| {
        let _ = std::fs::remove_dir_all(directory);
        std::fs::create_dir_all(directory).unwrap();
        std::fs::write(directory.join("model.ifc"), renamed(&source, word)).unwrap();
        let check = [
            "check",
            "--locale",
            "de",
            "--model",
            "model.ifc",
            "--html",
            "a.html",
        ];
        let output = axioval(directory, &[&check[..], &arguments].concat());
        let mut texts = Vec::new();
        // Nothing where an audit refused the IDS document.
        if output.status.code() != Some(1) {
            translations(&serde_json::from_slice(&output.stdout).unwrap(), &mut texts);
            // What the page calls the rules and objects.
            let html = std::fs::read_to_string(directory.join("a.html")).unwrap();
            let names = html.split("<bdi class=\"name\">").skip(1);
            texts.extend(names.map(|name| name.split("</bdi>").next().unwrap().to_owned()));
        }
        texts
    });
    let _ = std::fs::remove_dir_all(directory);
    let named = other.iter().filter(|text| text.contains(NAMES[1])).count();
    for text in &mut other {
        *text = text.replace(NAMES[1], NAMES[0]);
    }
    known.sort();
    other.sort();
    match known
        .iter()
        .zip(&other)
        .find(|(known, other)| known != other)
    {
        Some((known, other)) => Err(format!("{known}\n    not {other}")),
        None if known.len() == other.len() => Ok(named),
        None => Err(format!("{} messages, not {}", known.len(), other.len())),
    }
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

/// One check of the public cases.
struct Job {
    /// What to check with; the model is `model`.
    arguments: Vec<String>,
    /// The rules' files.
    rules: Vec<PathBuf>,
    model: PathBuf,
    /// The first case of a model: checked without a summary too.
    apart: bool,
}

fn jobs() -> Vec<Job> {
    let models = PathBuf::from(
        std::env::var_os("AXIOVAL_PARITY_MODELS")
            .expect("AXIOVAL_PARITY_MODELS names the models scripts/parity_models.py fetch wrote"),
    );
    let models = files(&models, "ifc");
    let mut jobs = Vec::new();
    for settings in files(&Path::new(ROOT).join("fixtures/parity/cases"), "json") {
        if !settings.ends_with("parity.json") {
            continue;
        }
        let case = settings.parent().unwrap().canonicalize().unwrap();
        let rules = vec![case.join("definitions.json"), case.join("ruleset.json")];
        let apart = jobs.is_empty();
        jobs.extend(models.iter().map(|model| Job {
            arguments: vec![
                "--geometry".to_owned(),
                "--definitions".to_owned(),
                rules[0].display().to_string(),
                "--ruleset".to_owned(),
                rules[1].display().to_string(),
            ],
            rules: rules.clone(),
            model: model.clone(),
            apart,
        }));
    }
    if let Some(cases) = std::env::var_os("IDS_TEST_CASES") {
        jobs.extend(
            files(Path::new(&cases), "ids")
                .into_iter()
                .map(|rules| (rules.with_extension("ifc"), rules))
                .filter(|(model, _)| model.exists())
                .map(|(model, rules)| Job {
                    arguments: vec!["--ids".to_owned(), rules.display().to_string()],
                    rules: vec![rules],
                    model,
                    apart: false,
                }),
        );
    }
    assert!(jobs.len() > 100);
    jobs
}

/// The problems `work` finds in each of `jobs`, each worker in a directory of
/// its own.
fn in_parallel(
    jobs: &[Job],
    name: &str,
    work: impl Fn(&Path, &Job) -> BTreeSet<String> + Sync,
) -> BTreeSet<String> {
    let next = AtomicUsize::new(0);
    let problems = Mutex::new(BTreeSet::new());
    let workers = std::thread::available_parallelism().map_or(4, usize::from);
    std::thread::scope(|scope| {
        for worker in 0..workers.min(16) {
            let (next, problems, work) = (&next, &problems, &work);
            scope.spawn(move || {
                let directory =
                    Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}-{worker}"));
                while let Some(job) = jobs.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let found = work(&directory, job);
                    problems.lock().unwrap().extend(found);
                }
            });
        }
    });
    problems.into_inner().unwrap()
}

fn assert_none(problems: BTreeSet<String>, what: &str) {
    assert!(
        problems.is_empty(),
        "{} {what}:\n{}",
        problems.len(),
        problems
            .into_iter()
            .take(200)
            .collect::<Vec<_>>()
            .join("\n")
    );
}

#[test]
#[ignore = "runs where AXIOVAL_PARITY_MODELS names the public models"]
fn a_german_check_of_the_public_cases_prints_no_english() {
    let problems = in_parallel(&jobs(), "german", |directory, job| {
        let model = job.model.to_str().unwrap();
        let mut arguments: Vec<&str> = job.arguments.iter().map(String::as_str).collect();
        arguments.extend(["--model", model]);
        let mut inputs: Vec<&Path> = job.rules.iter().map(PathBuf::as_path).collect();
        inputs.push(&job.model);
        english(directory, &arguments, &inputs, job.apart)
    });
    assert_none(problems, "English line(s)");
}

#[test]
#[ignore = "runs where AXIOVAL_PARITY_MODELS names the public models"]
fn a_name_of_the_public_models_is_never_translated() {
    let named = AtomicUsize::new(0);
    let problems = in_parallel(&jobs(), "names", |directory, job| {
        match translated_names(directory, &job.arguments, &job.model) {
            Ok(count) => {
                named.fetch_add(count, Ordering::Relaxed);
                BTreeSet::new()
            }
            Err(problem) => BTreeSet::from([problem]),
        }
    });
    assert_none(problems, "translated name(s); wrap each in `Verbatim`");
    assert!(named.into_inner() > 500);
}
