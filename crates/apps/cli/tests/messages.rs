//! The message gate: every text the engine may put in a report is in its
//! crate's catalogue, in every language, and every catalogue entry is a text
//! the engine still has.
//!
//! `messages/en.json` of a crate gives each English text its code,
//! `messages/de.json` the German text of the code. The gate reads the
//! crates' sources: every pattern of a `message!` and every other string
//! literal of several words needs an entry, but one in a test, an attribute
//! or a panic, or listed in `tests/messages/not-messages.json` (locators,
//! cache keys, texts of a file format).
//!
//! `AXIOVAL_BLESS=1 cargo test -p axioval-cli --test messages` adds an
//! entry with a code for each new text to `en.json` and drops the entries
//! no text has any more; the German text is written by hand.
//!
//! `every_message_of_the_public_reports_is_worded_from_its_structure` runs
//! where `AXIOVAL_PARITY_MODELS` names the public models: it words every
//! message of every parity case again from its code and arguments.
#![allow(missing_docs)]

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

use axioval::ir::Report;
use axioval::ir::causes::{Words, causes};
use axioval::ir::wording::{
    Argument, Catalogue, CatalogueFiles, Locale, UNCATALOGUED, Wording, catalogued,
};

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../..");
const NOT_MESSAGES: &str = include_str!("messages/not-messages.json");
/// The codes that need no German text yet. Keep it empty.
const UNTRANSLATED: &str = include_str!("messages/untranslated.json");

const CRATES: [(&str, CatalogueFiles); 12] = [
    ("contracts/ir", axioval::ir::wording::MESSAGES),
    ("engine/core", axioval::engine::MESSAGES),
    ("engine/rules", axioval::rules::MESSAGES),
    ("sources/geometry/axiolid", axioval::axiolid::MESSAGES),
    ("sources/semantic/ifc", axioval::ifc::MESSAGES),
    ("hosts/ifc-axiolid", axioval::ifc_geometry::MESSAGES),
    ("sources/semantic/city", axioval::city::MESSAGES),
    ("sources/semantic/citygml", axioval::citygml::MESSAGES),
    ("sources/semantic/cityjson", axioval::cityjson::MESSAGES),
    ("sources/geometry/pointcloud", axioval::pointcloud::MESSAGES),
    ("packages/ids", axioval_ids::MESSAGES),
    ("apps/cli", OWN),
];

/// The command line's own messages, which only its binary holds.
const OWN: CatalogueFiles = CatalogueFiles {
    owner: "axioval-cli",
    en: include_str!("../messages/en.json"),
    de: include_str!("../messages/de.json"),
};

/// The crates most of whose literals are no message (file formats, usage
/// errors, generated definitions): only a `message!` needs an entry there,
/// and the constants a report shows are entered by hand.
const PATTERNS_ONLY: [&str; 2] = ["packages/ids", "apps/cli"];

/// Sources without a message: the retired implementations parity compares
/// with, the authoring catalogue (translated in place) and test helpers.
const NO_MESSAGES: [&str; 14] = [
    "/tests/",
    "/tests.rs",
    "/reference.rs",
    "/reference/",
    "/parity.rs",
    "/catalogue_texts.rs",
    "/catalogue.rs",
    "/blocks.rs",
    "/schema.rs",
    "/wording.rs",
    "/measured/labels.rs",
    "/measured/registry.rs",
    "/measured/members",
    "ir/src/measured/domain.rs",
];

// --- Reading the sources ---------------------------------------------------

/// A string literal: where it starts and ends.
struct Literal {
    start: usize,
    end: usize,
}

/// The plain string literals of `source`, and `source` with every literal
/// and comment blanked, byte for byte.
fn lexed(source: &str) -> (Vec<Literal>, Vec<u8>) {
    let bytes = source.as_bytes();
    let mut code = bytes.to_vec();
    let mut literals = Vec::new();
    let mut at = 0;
    let find = |from: usize, needle: &str| {
        source[from..]
            .find(needle)
            .map_or(bytes.len(), |found| from + found)
    };
    while at < bytes.len() {
        let rest = &bytes[at..];
        let word = at > 0 && (bytes[at - 1].is_ascii_alphanumeric() || bytes[at - 1] == b'_');
        let raw = rest
            .strip_prefix(b"r")
            .filter(|_| !word || bytes[at - 1] == b'b')
            .map(|rest| rest.iter().take_while(|byte| **byte == b'#').count())
            .filter(|hashes| rest.get(1 + hashes) == Some(&b'"'));
        let end = if rest.starts_with(b"//") {
            find(at, "\n")
        } else if rest.starts_with(b"/*") {
            find(at, "*/") + 2
        } else if let Some(hashes) = raw {
            let close = format!("\"{}", "#".repeat(hashes));
            find(at + hashes + 2, &close) + close.len()
        } else if rest[0] == b'"' {
            let mut end = at + 1;
            while bytes[end] != b'"' {
                end += if bytes[end] == b'\\' { 2 } else { 1 };
            }
            literals.push(Literal {
                start: at,
                end: end + 1,
            });
            end + 1
        } else if rest[0] == b'\'' {
            // A character, or a lifetime.
            let mut chars = source[at + 1..].char_indices();
            match chars.next() {
                Some((_, '\\')) => find(at + 3, "'") + 1,
                Some((_, _)) if chars.next().is_some_and(|(_, next)| next == '\'') => {
                    find(at + 1, "'") + 1
                }
                _ => at + 1,
            }
        } else {
            at += 1;
            continue;
        };
        let end = end.min(bytes.len());
        for byte in &mut code[at..end] {
            if *byte != b'\n' {
                *byte = b' ';
            }
        }
        at = end;
    }
    (literals, code)
}

/// The end of the bracket opened at `open`.
fn closed(code: &[u8], open: usize) -> usize {
    let mut depth = 0_i32;
    for (at, byte) in code.iter().enumerate().skip(open) {
        match byte {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth -= 1,
            _ => {}
        }
        if depth == 0 {
            return at;
        }
    }
    code.len()
}

/// The items compiled only for tests or the parity references.
fn conditional(code: &str) -> Vec<(usize, usize)> {
    let mut spans = Vec::new();
    for (start, _) in code.match_indices("#[cfg(") {
        let attribute = closed(code.as_bytes(), start + 1);
        let condition = &code[start + 6..attribute];
        if !["test", "any(test", "all(test", "feature ="]
            .iter()
            .any(|known| condition.starts_with(known))
        {
            continue;
        }
        // The item's block, unless the attribute is on a field, a statement
        // or an argument, which end before one opens.
        let bytes = code.as_bytes();
        let (mut at, mut depth) = (attribute + 1, 0_i32);
        while at < bytes.len() {
            match bytes[at] {
                b'#' if bytes.get(at + 1) == Some(&b'[') => at = closed(bytes, at + 1),
                b'(' | b'[' | b'<' => depth += 1,
                b'>' if matches!(bytes[at - 1], b'-' | b'=') => {}
                b')' | b']' | b'>' => {
                    depth -= 1;
                    if depth < 0 {
                        break;
                    }
                }
                b'{' if depth == 0 => {
                    spans.push((start, closed(bytes, at)));
                    break;
                }
                b',' | b';' | b'}' if depth == 0 => break,
                _ => {}
            }
            at += 1;
        }
    }
    spans
}

/// A literal's text, its escapes read.
fn text(literal: &str) -> String {
    let mut out = String::new();
    let mut chars = literal[1..literal.len() - 1].chars().peekable();
    while let Some(next) = chars.next() {
        if next != '\\' {
            out.push(next);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('0') => out.push('\0'),
            Some('\n') => while chars.next_if(|next| next.is_whitespace()).is_some() {},
            Some('u') => {
                let code: String = chars
                    .by_ref()
                    .skip(1)
                    .take_while(|next| *next != '}')
                    .collect();
                out.extend(u32::from_str_radix(&code, 16).ok().and_then(char::from_u32));
            }
            Some(other) => out.push(other),
            None => {}
        }
    }
    out
}

/// The macro or method the text at `before`'s end is an argument of.
fn called<'c>(before: &'c str, names: &[&'c str]) -> bool {
    let mut depth = 0_i32;
    for (at, byte) in before.bytes().enumerate().rev() {
        match byte {
            b')' | b']' => depth += 1,
            b'(' | b'[' if depth > 0 => depth -= 1,
            b'(' => {
                return names.iter().any(|name| before[..at].ends_with(name));
            }
            b'[' | b';' | b'{' | b'}' => return false,
            _ => {}
        }
    }
    false
}

fn sources(directory: &Path, into: &mut Vec<PathBuf>) {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(directory)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            sources(&path, into);
        } else if path.extension().is_some_and(|ending| ending == "rs") {
            into.push(path);
        }
    }
}

/// What a crate's sources say: the texts that need an entry, each with where
/// it stands, and every literal.
struct Said {
    needed: BTreeMap<String, String>,
    literals: HashSet<String>,
}

fn said(directory: &str) -> Said {
    const PANICS: [&str; 10] = [
        "expect",
        "unreachable!",
        "panic!",
        "assert!",
        "assert_eq!",
        "assert_ne!",
        "debug_assert!",
        "debug_assert_eq!",
        "debug_assert_ne!",
        "todo!",
    ];
    let not_messages: BTreeSet<String> = serde_json::from_str(NOT_MESSAGES).unwrap();
    let mut files = Vec::new();
    sources(
        &Path::new(ROOT).join("crates").join(directory).join("src"),
        &mut files,
    );
    let mut said = Said {
        needed: BTreeMap::new(),
        literals: HashSet::new(),
    };
    for path in files {
        let shown = path.to_string_lossy().replace('\\', "/");
        let skipped = NO_MESSAGES.iter().any(|known| shown.contains(known));
        let source = std::fs::read_to_string(&path).unwrap();
        let (literals, code) = lexed(&source);
        let code = String::from_utf8_lossy(&code).into_owned();
        let conditional = conditional(&code);
        for literal in literals {
            let text = catalogued(&text(&source[literal.start..literal.end]));
            said.literals.insert(text.clone());
            if skipped
                || conditional
                    .iter()
                    .any(|(start, end)| (*start..*end).contains(&literal.start))
            {
                continue;
            }
            let before = &code[..literal.start];
            let worded = before.trim_end().ends_with("message!(");
            let words = text.contains(' ')
                && text
                    .as_bytes()
                    .windows(2)
                    .any(|pair| pair.iter().all(u8::is_ascii_lowercase));
            let attribute = before
                .rfind("#[")
                .is_some_and(|open| closed(code.as_bytes(), open + 1) > literal.start)
                && !before.trim_end().ends_with("#[error(");
            if !(worded
                || !PATTERNS_ONLY.contains(&directory)
                    && words
                    && !attribute
                    && !called(before, &PANICS)
                    && !not_messages.contains(&text))
            {
                continue;
            }
            let line = source[..literal.start].matches('\n').count() + 1;
            let place = shown.split("/crates/").last().unwrap_or(&shown);
            said.needed
                .entry(text)
                .or_insert_with(|| format!("crates/{place}:{line}"));
        }
    }
    if directory == "engine/rules" {
        // A template form of the engine words some texts itself.
        let engine: HashSet<String> = entries("engine/core", Locale::En).into_values().collect();
        for (text, place) in template_texts() {
            said.literals.insert(text.clone());
            if !not_messages.contains(&text) && !engine.contains(&text) {
                said.needed.entry(text).or_insert(place);
            }
        }
    }
    said
}

/// The texts the built-in templates word outcomes with, as they are built:
/// a template may put one together of several literals.
fn template_texts() -> BTreeMap<String, String> {
    // The fields holding nothing but a message's text, a single word too.
    const TEXTS: [&str; 5] = ["fail", "undecided", "message", "text", "refused"];
    fn walk(value: &serde_json::Value, key: &str, found: &mut dyn FnMut(&str, &str)) {
        match value {
            serde_json::Value::String(text) => found(key, text),
            serde_json::Value::Array(values) => {
                for value in values {
                    walk(value, key, found);
                }
            }
            serde_json::Value::Object(fields) => {
                for (key, value) in fields {
                    walk(value, key, found);
                }
            }
            _ => {}
        }
    }
    let registry = axioval::default_registry().unwrap();
    let mut texts = BTreeMap::new();
    let mut templates = 0;
    for (id, template) in registry.templates() {
        templates += 1;
        walk(
            &serde_json::to_value(template).unwrap(),
            "",
            &mut |key, text| {
                let lower = |pair: &[u8]| pair.iter().all(u8::is_ascii_lowercase);
                let outside: String = text
                    .split('{')
                    .map(|part| part.rsplit('}').next().unwrap())
                    .collect();
                if (outside.contains(' ') && outside.as_bytes().windows(2).any(lower))
                    || (TEXTS.contains(&key) && outside.contains(char::is_alphabetic))
                {
                    texts.insert(text.to_owned(), format!("the template of {id}"));
                }
            },
        );
    }
    assert!(templates > 50, "{templates}");
    texts
}

// --- The catalogues --------------------------------------------------------

fn file(directory: &str, locale: Locale) -> PathBuf {
    Path::new(ROOT)
        .join("crates")
        .join(directory)
        .join("messages")
        .join(format!("{locale}.json"))
}

fn entries(directory: &str, locale: Locale) -> BTreeMap<String, String> {
    let path = file(directory, locale);
    let text = std::fs::read_to_string(&path).unwrap();
    let entries: BTreeMap<String, String> =
        serde_json::from_str(&text).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    assert_eq!(
        text,
        serde_json::to_string_pretty(&entries).unwrap() + "\n",
        "{}: keep one entry per code, in the codes' order, two spaces before each",
        path.display()
    );
    entries
}

/// A code for `text`, its first words, unlike any of `taken`.
fn code_for(text: &str, taken: &BTreeSet<String>) -> String {
    let mut plain = String::new();
    let mut within = false;
    for next in text.chars() {
        match next {
            '{' => within = true,
            '}' => {
                within = false;
                plain.push(' ');
            }
            _ if within => {}
            '\'' => {}
            other => plain.push(other.to_ascii_lowercase()),
        }
    }
    let words: Vec<&str> = plain
        .split(|next: char| !next.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
        .take(8)
        .collect();
    // A text of placeholders alone is named by them.
    let names: Vec<String> = axioval::ir::wording::placeholders(text)
        .iter()
        .map(|name| name.to_ascii_lowercase().replace(['_', ':', '.'], "-"))
        .collect();
    let base = match (words.is_empty(), names.is_empty()) {
        (false, _) => words.join("-"),
        (true, false) => names.join("-"),
        (true, true) => "words".to_owned(),
    };
    let mut code = base.clone();
    let mut count = 2;
    while taken.contains(&code) {
        code = format!("{base}-{count}");
        count += 1;
    }
    code
}

fn bless() {
    let mut codes: BTreeMap<String, String> = BTreeMap::new();
    for (directory, _) in CRATES {
        for (code, text) in entries(directory, Locale::En) {
            codes.insert(text, code);
        }
    }
    let mut taken: BTreeSet<String> = codes.values().cloned().collect();
    // A text two crates share is one message: its German text too.
    let mut translated: BTreeMap<String, String> = BTreeMap::new();
    for (directory, _) in CRATES {
        for (code, text) in entries(directory, Locale::De) {
            translated.entry(code).or_insert(text);
        }
    }
    for (directory, _) in CRATES {
        let said = said(directory);
        let mut english = entries(directory, Locale::En);
        english.retain(|_, text| text == "{value}" || said.literals.contains(text));
        for text in said.needed.keys() {
            let code = codes
                .entry(text.clone())
                .or_insert_with(|| code_for(text, &taken))
                .clone();
            taken.insert(code.clone());
            english.insert(code, text.clone());
        }
        let mut german = entries(directory, Locale::De);
        german.retain(|code, _| english.contains_key(code));
        for code in english.keys() {
            if let Some(text) = translated.get(code) {
                german.entry(code.clone()).or_insert_with(|| text.clone());
            }
        }
        for (locale, texts) in [(Locale::En, &english), (Locale::De, &german)] {
            std::fs::write(
                file(directory, locale),
                serde_json::to_string_pretty(texts).unwrap() + "\n",
            )
            .unwrap();
        }
    }
}

#[test]
fn every_text_has_an_entry_and_every_entry_a_text() {
    if std::env::var_os("AXIOVAL_BLESS").is_some() {
        bless();
    }
    let mut problems = String::new();
    for (directory, _) in CRATES {
        let said = said(directory);
        let english = entries(directory, Locale::En);
        let known: HashSet<&str> = english.values().map(String::as_str).collect();
        assert_eq!(
            known.len(),
            english.len(),
            "{directory}: one text, two codes"
        );
        for (text, place) in &said.needed {
            if !known.contains(text.as_str()) {
                let _ = writeln!(
                    problems,
                    "{place}: no entry in crates/{directory}/messages/en.json for\n    {text:?}"
                );
            }
        }
        for (code, text) in &english {
            if text != "{value}" && !said.literals.contains(text) {
                let _ = writeln!(
                    problems,
                    "crates/{directory}/messages/en.json: `{code}` is no text of the crate any more\n    {text:?}"
                );
            }
        }
    }
    assert!(
        problems.is_empty(),
        "{problems}\nA text that reaches a report is worded with `message!` and has a code in its \
         crate's messages/en.json and a German text in messages/de.json. `AXIOVAL_BLESS=1 cargo \
         test -p axioval-cli --test messages` writes the English entries; a changed text keeps \
         its code if you edit its entry by hand instead. A literal that is no message (a locator, \
         a key) goes into crates/apps/cli/tests/messages/not-messages.json."
    );
}

#[test]
fn every_entry_is_translated_with_its_placeholders() {
    let untranslated: BTreeSet<String> = serde_json::from_str(UNTRANSLATED).unwrap();
    let names = |text: &str| axioval::ir::wording::placeholders(text);
    let mut problems = String::new();
    let mut open = untranslated.clone();
    for (directory, _) in CRATES {
        let english = entries(directory, Locale::En);
        let german = entries(directory, Locale::De);
        for (code, text) in &english {
            let Some(translated) = german.get(code) else {
                if !open.remove(code) && !untranslated.contains(code) {
                    let _ = writeln!(
                        problems,
                        "crates/{directory}/messages/de.json: no German text for `{code}`\n    {text:?}"
                    );
                }
                continue;
            };
            if names(text) != names(translated) {
                let _ = writeln!(
                    problems,
                    "crates/{directory}/messages/de.json: `{code}` has other placeholders than the English text\n    {text:?}\n    {translated:?}"
                );
            }
            let outer = |text: &str| {
                (
                    text.starts_with(char::is_whitespace),
                    text.ends_with(char::is_whitespace),
                )
            };
            if outer(text) != outer(translated) {
                let _ = writeln!(
                    problems,
                    "crates/{directory}/messages/de.json: `{code}` differs from the English text in its outer spaces\n    {text:?}\n    {translated:?}"
                );
            }
        }
        for code in german.keys().filter(|code| !english.contains_key(*code)) {
            let _ = writeln!(
                problems,
                "crates/{directory}/messages/de.json: `{code}` has no English text"
            );
        }
    }
    for code in open {
        let _ = writeln!(
            problems,
            "tests/messages/untranslated.json: `{code}` is translated, or no code"
        );
    }
    assert!(
        problems.is_empty(),
        "{problems}\nWrite the German text, with every `{{placeholder}}` of the English one; \
         `{{count|Objekt|Objekte}}` chooses a word by a number."
    );
}

#[test]
fn the_catalogues_of_all_crates_agree() {
    let catalogue = Catalogue::compile(&CRATES.map(|(_, files)| files)).unwrap();
    assert!(catalogue.texts(Locale::De).count() > 4000);
}

// --- The public reports ----------------------------------------------------

/// The report of a parity case over `model`, with `arguments` besides.
fn check(case: &Path, models: &[&Path], arguments: &[&str]) -> Report {
    let settings: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(case.join("parity.json")).unwrap()).unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_axioval"));
    command.arg("check").args(arguments);
    if settings["geometry"].as_bool() != Some(false) {
        command.arg("--geometry");
    }
    for model in models {
        command.arg("--model").arg(model);
    }
    let output = command
        .arg("--definitions")
        .arg(case.join("definitions.json"))
        .arg("--ruleset")
        .arg(case.join("ruleset.json"))
        .output()
        .unwrap();
    assert!(
        matches!(output.status.code(), Some(0 | 3 | 4)),
        "{} over {models:?}:\n{}",
        case.display(),
        String::from_utf8_lossy(&output.stderr)
    );
    let output: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    serde_json::from_value(output["report"].clone()).unwrap()
}

/// How many outcomes of `report` its causes leave open, together. No two of
/// them read alike, in either language.
fn summed_up(report: &Report, catalogue: Option<&Catalogue>) -> usize {
    let count = |locale| {
        let words = catalogue.map(|catalogue| Words {
            catalogue,
            recording: None,
            locale,
        });
        let causes = causes(report, words, |_| false);
        let texts: BTreeSet<&str> = causes.iter().map(|cause| cause.text.as_str()).collect();
        assert_eq!(texts.len(), causes.len(), "{causes:#?}");
        assert!(!texts.contains(""));
        causes.iter().map(|cause| cause.outcomes).sum()
    };
    let counted = count(Locale::En);
    assert_eq!(counted, count(Locale::De));
    counted
}

/// The English text and the wording of every outcome of `report` and of every
/// step of its explanation, taken out of it.
fn taken_wordings(report: &mut Report) -> Vec<(String, Option<Box<Wording>>)> {
    let mut wordings = Vec::new();
    let mut explanations = Vec::new();
    for finding in &mut report.findings {
        wordings.push((finding.message.clone(), finding.wording.take()));
        explanations.extend(&mut finding.explanation);
    }
    for open in &mut report.not_evaluated {
        wordings.push((open.message.clone(), open.wording.take()));
        explanations.extend(&mut open.explanation);
    }
    for entry in explanations
        .into_iter()
        .flat_map(|explanation| &mut explanation.entries)
    {
        wordings.push((entry.describe(), entry.wording.take()));
    }
    wordings
}

/// Texts of the public reports that are English words and stay so: a rule
/// author's `message`.
const NOT_OURS: [&str; 1] = ["is not agreed"];

/// The words among the arguments of the message `code` that no catalogue
/// knows: a part of a message its site did not word as one. What stands
/// quoted, there or in the text itself, is the model's.
fn unknown_words(
    (code, arguments): (&str, &BTreeMap<String, Argument>),
    english: &BTreeMap<&str, &str>,
    found: &mut BTreeSet<String>,
) {
    fn walk(
        argument: &Argument,
        quoted: bool,
        english: &BTreeMap<&str, &str>,
        found: &mut BTreeSet<String>,
    ) {
        match argument {
            Argument::Text { text } => {
                let words = text
                    .split(' ')
                    .filter(|word| {
                        word.len() > 1 && word.bytes().all(|byte| byte.is_ascii_lowercase())
                    })
                    .count();
                if words > 1
                    && !quoted
                    && !text.starts_with(['`', '"', '['])
                    && !NOT_OURS.iter().any(|known| text.starts_with(known))
                {
                    found.insert(text.clone());
                }
            }
            Argument::Message(message) => {
                unknown_words((&message.code, &message.arguments), english, found);
            }
            Argument::List { items, .. } => {
                for item in items {
                    walk(item, quoted, english, found);
                }
            }
            _ => {}
        }
    }
    let pattern = english.get(code).copied().unwrap_or_default();
    for (name, argument) in arguments {
        let quoted = [("`", "`"), ("[", "]")]
            .iter()
            .any(|(open, close)| pattern.contains(&format!("{open}{{{name}}}{close}")));
        walk(argument, quoted, english, found);
    }
}

#[test]
#[ignore = "runs where AXIOVAL_PARITY_MODELS names the public models"]
fn every_message_of_the_public_reports_is_worded_from_its_structure() {
    let models = PathBuf::from(
        std::env::var_os("AXIOVAL_PARITY_MODELS")
            .expect("AXIOVAL_PARITY_MODELS names the models scripts/parity_models.py fetch wrote"),
    );
    let listed = |directory: &Path, keep: &dyn Fn(&Path) -> bool| {
        let mut paths: Vec<PathBuf> = std::fs::read_dir(directory)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| keep(path))
            .collect();
        paths.sort();
        paths
    };
    let cases = listed(
        &Path::new(ROOT).join("fixtures/parity/cases"),
        &Path::is_dir,
    );
    let models = listed(&models, &|path| {
        path.extension().is_some_and(|ending| ending == "ifc")
    });
    assert!(!cases.is_empty() && !models.is_empty());
    let catalogue = axioval::messages().unwrap();
    let english_texts: BTreeMap<&str, &str> = catalogue.texts(Locale::En).collect();
    let jobs: Vec<(&PathBuf, &PathBuf)> = cases
        .iter()
        .flat_map(|case| models.iter().map(move |model| (case, model)))
        .collect();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let problems = std::sync::Mutex::new(BTreeSet::new());
    let messages = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                while let Some((case, model)) =
                    jobs.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed))
                {
                    let mut worded = check(case, &[model], &["--locale", "de"]);
                    let open = worded.not_evaluated.len();
                    assert_eq!(summed_up(&worded, Some(&catalogue)), open);
                    for (message, wording) in &taken_wordings(&mut worded) {
                        messages.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        let wording = wording.as_deref().expect("every outcome is worded");
                        let mut untranslated = BTreeSet::new();
                        let english = catalogue.text(
                            &wording.code,
                            &wording.arguments,
                            Locale::En,
                            &mut untranslated,
                        );
                        let german = catalogue.text(
                            &wording.code,
                            &wording.arguments,
                            Locale::De,
                            &mut untranslated,
                        );
                        assert_eq!(german, wording.translation.as_ref().unwrap().message);
                        let mut problems = problems.lock().unwrap();
                        if english != *message {
                            problems.insert(format!("worded {english:?}, not {message:?}"));
                        }
                        if wording.code == UNCATALOGUED {
                            problems.insert(format!("no code: {message:?}"));
                        }
                        let mut unknown = BTreeSet::new();
                        unknown_words(
                            (&wording.code, &wording.arguments),
                            &english_texts,
                            &mut unknown,
                        );
                        problems.extend(
                            unknown
                                .into_iter()
                                .map(|words| format!("no code: {words:?} in {message:?}")),
                        );
                    }
                    // Without its wordings by its texts.
                    assert_eq!(summed_up(&worded, None), open);
                    // Asking for the wordings changes nothing else.
                    assert_eq!(worded, check(case, &[model], &[]), "{}", case.display());
                }
            });
        }
    });
    let problems = problems.into_inner().unwrap();
    assert!(messages.into_inner() > 1000);
    assert!(
        problems.is_empty(),
        "{} problem(s):\n{}",
        problems.len(),
        problems.into_iter().take(60).collect::<Vec<_>>().join("\n")
    );
}

/// A structural model beside the architecture's, its world frame 18.85 m
/// away: whatever stays open for its objects, on distances, views, clashes
/// or free floor, is one cause that names both models.
#[test]
#[ignore = "runs where AXIOVAL_PARITY_MODELS names the public models"]
fn whatever_a_moved_model_leaves_open_is_one_cause_naming_both_models() {
    let models = PathBuf::from(
        std::env::var_os("AXIOVAL_PARITY_MODELS")
            .expect("AXIOVAL_PARITY_MODELS names the models scripts/parity_models.py fetch wrote"),
    );
    let architecture = models.join("bs-ifc4-building-architecture.ifc");
    let directory = Path::new(env!("CARGO_TARGET_TMPDIR")).join("moved");
    std::fs::create_dir_all(&directory).unwrap();
    let moved = directory.join("moved.ifc");
    let source = std::fs::read_to_string(models.join("bs-ifc4-building-structural.ifc")).unwrap();
    // The model is in millimetres.
    let context = "IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,0.001,#7,$)";
    assert!(source.contains(context));
    let source = source
        .replace(context, &context.replace("#7", "#990001"))
        .replace(
            "ENDSEC;\nEND-ISO",
            "#990001=IFCAXIS2PLACEMENT3D(#990002,$,$);\n\
             #990002=IFCCARTESIANPOINT((18850.,0.,0.));\nENDSEC;\nEND-ISO",
        );
    assert!(source.contains("#990002=IFC"));
    std::fs::write(&moved, source).unwrap();

    let catalogue = axioval::messages().unwrap();
    let known = axioval::ifc_geometry::ModelDataCauses::default();
    let cases = Path::new(ROOT).join("fixtures/parity/cases");
    for case in ["proximity", "clashes", "floors", "routes"] {
        let report = check(&cases.join(case), &[&architecture, &moved], &["--wordings"]);
        assert_eq!(
            summed_up(&report, Some(&catalogue)),
            report.not_evaluated.len()
        );
        let words = Words {
            catalogue: &catalogue,
            recording: None,
            locale: Locale::En,
        };
        let summed = causes(&report, Some(words), |blame| known.explain(blame));
        let named: Vec<_> = summed
            .iter()
            .filter(|cause| cause.text.contains("moved.ifc"))
            .collect();
        let [cause] = named[..] else {
            panic!("{case}: {named:#?}");
        };
        assert_eq!(
            cause.text,
            "`ifc-step:moved.ifc` is not in the coordinate system of \
             `ifc-step:bs-ifc4-building-architecture.ifc` (world frame moved by 18.8500 m)"
        );
        assert_eq!(cause.model_data, cause.outcomes, "{case}");
        assert!(cause.outcomes > 1, "{case}: {cause:?}");
    }
}
