#![allow(clippy::doc_markdown)]

//! Spreadsheet workbooks (Office Open XML, `.xlsx`) from Axioval reports.
//!
//! An output sink, not a source adapter: it reads a finished [`Report`] and
//! the [`Project`] it was computed over, and depends on nothing else in the
//! engine. [`export`] writes one workbook:
//!
//! - the [`FINDINGS_SHEET`], one row per finding and then one per
//!   not-evaluated outcome, in report order. A workbook that listed only
//!   findings would read as "everything else passed" when it did not, so
//!   every row states its `outcome` ([`FINDING`] or [`NOT_EVALUATED`]);
//! - the [`CAUSES_SHEET`], when anything was not evaluated: one row per
//!   cause, with how many outcomes and objects it leaves open, and which
//!   rules;
//! - one sheet per [report table](axioval_ir::ReportTable), in report
//!   order (by rule, then table name);
//! - the [`ROLES_SHEET`], where rules name roles: what the mappings recognised
//!   for each in each source;
//! - the [`PACKAGES_SHEET`], when the host names them: the rulesets checked
//!   and the definition packages they used, by version and content.
//!
//! # Table cells
//!
//! A table sheet starts with a title row naming the rule and the table,
//! then a header row, then one row per table row. Group and text columns
//! are one text column each. A numeric column is three: `<id> lower
//! [<unit>]`, `<id> upper [<unit>]` and `<id> exactness`, the numbers
//! written as numeric cells in the column's unit:
//!
//! | Value | lower, upper | exactness |
//! |---|---|---|
//! | exact | the value twice | [`EXACT`] |
//! | interval | its bounds, never collapsed to one number | [`BOUNDED`] |
//! | unknown | blank, shaded | [`NOT_EVALUATED`] |
//!
//! An unknown text value is a blank, shaded cell, never an empty string:
//! the shading tells it from a value stated as empty.
//!
//! # Determinism
//!
//! The caller supplies the creation time ([`Options::created`]); nothing
//! reads the clock, sheet names are derived from the report alone, and the
//! archive's entries carry a fixed date, so identical input writes
//! identical bytes for a given build.

use std::borrow::Cow;
use std::collections::BTreeSet;

use axioval_ir::causes::{Cause, accounted};
use axioval_ir::names::{CITED, Names};
use axioval_ir::wording::Locale;
use axioval_ir::{
    CheckedMapping, CheckedRuleSet, EvidenceCheck, Finding, Location, NotEvaluated,
    NotEvaluatedReason, ObjectId, Project, Report, ReportColumn, ReportColumnKind, ReportTable,
    ReportValue, RuleId, Scope, Severity,
};
use rust_xlsxwriter::{
    Color, DocProperties, ExcelDateTime, Format, FormatPattern, Workbook, Worksheet, XlsxError,
};
use thiserror::Error;

/// Name of the sheet listing findings and not-evaluated outcomes.
pub const FINDINGS_SHEET: &str = "Findings";
/// Name of the sheet summing up what was not evaluated by cause.
pub const CAUSES_SHEET: &str = "Not evaluated";
/// The `outcome` of a finding row.
pub const FINDING: &str = "finding";
/// The `outcome` of a not-evaluated row, and the exactness of an unknown
/// table value.
pub const NOT_EVALUATED: &str = "not evaluated";
/// The exactness of an exact table value.
pub const EXACT: &str = "exact";
/// The exactness of a table value known only within bounds.
pub const BOUNDED: &str = "bounded";

/// Excel's limit on the length of a sheet name, in characters.
const SHEET_NAME_LIMIT: usize = 31;
/// The most UTF-16 code units a cell holds.
const CELL_LIMIT: usize = 32_767;
/// The widest column fitting the contents may make, in pixels.
const MAX_COLUMN_PIXELS: u32 = 480;

/// Why a workbook could not be written.
#[derive(Debug, Error)]
pub enum ExportError {
    /// The creation time is outside the range a workbook can state.
    #[error("creation time {0} s is outside 1900-01-01 to 9999-12-31")]
    Created(i64),
    /// The writer refused the workbook: more rows than a sheet holds.
    #[error("{0}")]
    Write(#[from] XlsxError),
}

/// Name of the sheet naming the rule packages that were checked.
pub const PACKAGES_SHEET: &str = "Packages";
/// Name of the sheet counting what each role the rules name found.
pub const ROLES_SHEET: &str = "Roles";

/// How a workbook is written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Options {
    /// The workbook's creation time, seconds since the Unix epoch, UTC.
    pub created: i64,
    /// An external identity scheme (such as the IFC GlobalId scheme the
    /// source adapter attaches): when set, every object column is followed
    /// by one stating each object's alias in it, headed by the scheme.
    pub external_id_scheme: Option<String>,
    /// What people call the rules and objects. With any, the columns
    /// `rule name` and `name` follow `rule` and `kind`, blank where nothing
    /// is named; without, the workbook has neither.
    pub names: Names,
    /// What was not evaluated, by cause ([`axioval_ir::causes::causes`]),
    /// for the [`CAUSES_SHEET`]. A host has the catalogue to tell a cause by;
    /// without causes, or with ones that miss an outcome, the sink sums up
    /// the report itself.
    pub causes: Vec<Cause>,
    /// The rulesets the report was computed from
    /// (`axioval_engine::ExecutionPlan::packages`), for the
    /// [`PACKAGES_SHEET`]. Without any the workbook has none.
    pub packages: Vec<CheckedRuleSet>,
    /// The mappings the models were read with
    /// (`axioval_engine::Mappings::packages`), listed on the same sheet.
    pub mappings: Vec<CheckedMapping>,
    /// How many of the objects a finding relates its subject to are listed
    /// ([`CITED`] by default); the rest is counted. The JSON report holds all.
    pub cited: usize,
    /// The workbook's title property.
    pub title: String,
    /// The language of the sheet name, the headings and the words the sink
    /// writes itself. The messages follow the report's own wordings
    /// ([`axioval_ir::Report::word`]).
    pub locale: Locale,
}

impl Options {
    /// Options for a workbook created at `created`, titled `Check report`,
    /// without an external identity column.
    #[must_use]
    pub fn new(created: i64) -> Self {
        Self {
            created,
            external_id_scheme: None,
            names: Names::default(),
            causes: Vec::new(),
            packages: Vec::new(),
            mappings: Vec::new(),
            cited: CITED,
            title: "Check report".to_owned(),
            locale: Locale::En,
        }
    }
}

/// The cell formats every sheet shares.
struct Formats {
    title: Format,
    header: Format,
    unknown: Format,
}

impl Formats {
    fn new() -> Self {
        Self {
            title: Format::new().set_bold(),
            header: Format::new()
                .set_bold()
                .set_pattern(FormatPattern::Solid)
                .set_background_color(Color::RGB(0x00DD_E4EE)),
            unknown: Format::new()
                .set_italic()
                .set_pattern(FormatPattern::Solid)
                .set_background_color(Color::RGB(0x00E0_E0E0)),
        }
    }
}

/// Writes `report` as a workbook: the [`FINDINGS_SHEET`], the
/// [`CAUSES_SHEET`] and one sheet per report table.
///
/// # Errors
///
/// [`ExportError::Created`] for a creation time a workbook cannot state;
/// [`ExportError::Write`] when a sheet exceeds the format's limits.
pub fn export(
    report: &Report,
    project: &Project,
    options: &Options,
) -> Result<Vec<u8>, ExportError> {
    let created = ExcelDateTime::from_timestamp(options.created)
        .map_err(|_| ExportError::Created(options.created))?;
    let mut workbook = Workbook::new();
    workbook.set_properties(
        &DocProperties::new()
            .set_title(&options.title)
            .set_creation_datetime(&created),
    );
    let formats = Formats::new();
    workbook.push_worksheet(findings_sheet(report, project, options, &formats)?);
    if !report.not_evaluated().is_empty() {
        workbook.push_worksheet(causes_sheet(report, options, &formats)?);
    }
    let taken = [FINDINGS_SHEET, CAUSES_SHEET, PACKAGES_SHEET, ROLES_SHEET]
        .map(|name| say(options.locale, name));
    let names = sheet_names_beside(report.tables(), taken);
    for (table, name) in report.tables().iter().zip(names) {
        workbook.push_worksheet(table_sheet(
            report, project, options, &formats, table, &name,
        )?);
    }
    if !options.packages.is_empty() || !options.mappings.is_empty() {
        workbook.push_worksheet(packages_sheet(options, &formats)?);
    }
    if !report.roles.is_empty() {
        workbook.push_worksheet(roles_sheet(report, options, &formats)?);
    }
    Ok(workbook.save_to_buffer()?)
}

/// Sheet names for `tables`, in order: the table's name when no other table
/// shares it, else its rule id and name, each made a valid sheet name and
/// unique (case-insensitively, as spreadsheet applications compare them)
/// among themselves, the [`FINDINGS_SHEET`], the [`CAUSES_SHEET`], the
/// [`PACKAGES_SHEET`] and the [`ROLES_SHEET`].
#[must_use]
pub fn sheet_names(tables: &[ReportTable]) -> Vec<String> {
    sheet_names_beside(
        tables,
        [FINDINGS_SHEET, CAUSES_SHEET, PACKAGES_SHEET, ROLES_SHEET],
    )
}

/// [`sheet_names`] beside the sheets named `taken`.
fn sheet_names_beside(tables: &[ReportTable], taken: [&str; 4]) -> Vec<String> {
    let mut taken: BTreeSet<String> = taken.map(str::to_lowercase).into();
    tables
        .iter()
        .map(|table| {
            let shared = tables
                .iter()
                .filter(|other| other.name() == table.name())
                .count()
                > 1;
            let base = if shared {
                sanitize(&format!("{} {}", table.rule_id(), table.name()))
            } else {
                sanitize(table.name())
            };
            let mut name = base.clone();
            let mut n = 2;
            while taken.contains(&name.to_lowercase()) {
                let suffix = format!(" ({n})");
                let keep = SHEET_NAME_LIMIT - suffix.chars().count();
                name = base.chars().take(keep).collect::<String>() + &suffix;
                n += 1;
            }
            taken.insert(name.to_lowercase());
            name
        })
        .collect()
}

/// `name` as a sheet name: the characters a sheet name cannot hold replaced
/// by `_`, no leading or trailing apostrophe, at most 31 characters, and
/// never `History`, which spreadsheet applications reserve.
fn sanitize(name: &str) -> String {
    let replaced: String = name
        .chars()
        .map(|c| {
            if matches!(c, '[' | ']' | ':' | '*' | '?' | '/' | '\\') {
                '_'
            } else {
                c
            }
        })
        .collect();
    let trimmed = replaced.trim_matches('\'');
    let mut name: String = trimmed.chars().take(SHEET_NAME_LIMIT).collect();
    if name.is_empty() {
        "table".clone_into(&mut name);
    }
    if name.eq_ignore_ascii_case("history") {
        name.push_str(" table");
    }
    name
}

/// `text` as a cell holds it: a longer one is cut, and says how many
/// characters it leaves out.
fn fitting(locale: Locale, text: &str) -> Cow<'_, str> {
    // Room for the note.
    const ROOM: usize = 60;
    if text.len() <= CELL_LIMIT || text.encode_utf16().count() <= CELL_LIMIT {
        return Cow::Borrowed(text);
    }
    let mut units = 0;
    let end = text
        .char_indices()
        .find(|(_, next)| {
            units += next.len_utf16();
            units > CELL_LIMIT - ROOM
        })
        .map_or(text.len(), |(at, _)| at);
    let more = text[end..].chars().count();
    Cow::Owned(match locale {
        Locale::En => format!("{}… (+{more} characters)", &text[..end]),
        Locale::De => format!("{}… (+{more} Zeichen)", &text[..end]),
    })
}

/// Writes one row of text cells starting at column 0.
fn text_row(
    locale: Locale,
    sheet: &mut Worksheet,
    row: u32,
    cells: &[String],
    format: Option<&Format>,
) -> Result<(), XlsxError> {
    for (column, text) in (0u16..).zip(cells) {
        let text = fitting(locale, text);
        match format {
            Some(format) => sheet.write_string_with_format(row, column, text, format)?,
            None => sheet.write_string(row, column, text)?,
        };
    }
    Ok(())
}

/// Writes `text` unless it is empty, so an absent value stays a blank cell.
fn optional(
    locale: Locale,
    sheet: &mut Worksheet,
    row: u32,
    column: u16,
    text: &str,
) -> Result<(), XlsxError> {
    if !text.is_empty() {
        sheet.write_string(row, column, fitting(locale, text))?;
    }
    Ok(())
}

/// Freezes the rows down to `header_row`, filters the header row and
/// fits the columns.
fn finish(
    sheet: &mut Worksheet,
    header_row: u32,
    last_row: u32,
    columns: usize,
) -> Result<(), XlsxError> {
    let last_column =
        u16::try_from(columns.saturating_sub(1)).map_err(|_| XlsxError::RowColumnLimitError)?;
    sheet.set_freeze_panes(header_row + 1, 0)?;
    sheet.autofilter(header_row, 0, last_row.max(header_row), last_column)?;
    sheet.set_autofit_max_width(MAX_COLUMN_PIXELS).autofit();
    Ok(())
}

/// A word this sink writes, in the workbook's language.
fn say(locale: Locale, word: &'static str) -> &'static str {
    match locale {
        Locale::En => word,
        Locale::De => GERMAN
            .iter()
            .find(|(english, _)| *english == word)
            .map_or(word, |(_, german)| german),
    }
}

const GERMAN: &[(&str, &str)] = &[
    ("Findings", "Befunde"),
    ("Not evaluated", "Nicht ausgewertet"),
    ("Packages", "Pakete"),
    ("package", "Paket"),
    ("version", "Version"),
    ("used by", "genutzt von"),
    ("pinned", "festgelegt"),
    ("mapping", "Zuordnung"),
    ("Roles", "Rollen"),
    ("role", "Rolle"),
    ("source", "Quelle"),
    ("undecided", "nicht zu entscheiden"),
    ("stated", "angegeben"),
    ("no", "nein"),
    ("format", "Format"),
    ("digest", "Prüfwert"),
    ("cause", "Ursache"),
    ("outcomes", "Ergebnisse"),
    ("objects", "Objekte"),
    ("rules", "Regeln"),
    ("rule names", "Namen der Regeln"),
    ("model data", "Modelldaten"),
    ("yes", "ja"),
    ("code", "Code"),
    ("example", "Beispiel"),
    ("finding", "Befund"),
    ("not evaluated", "nicht ausgewertet"),
    ("exact", "exakt"),
    ("bounded", "begrenzt"),
    ("outcome", "Ergebnis"),
    ("id", "Kennung"),
    ("rule", "Regel"),
    ("rule name", "Name der Regel"),
    ("name", "Name"),
    ("severity", "Schweregrad"),
    ("reason", "Grund"),
    ("scope", "Geltungsbereich"),
    ("kind", "Art"),
    ("categories", "Kategorien"),
    ("message", "Meldung"),
    ("related", "weitere Objekte"),
    ("storeys", "Geschosse"),
    ("spaces", "Räume"),
    ("location unresolved", "Ort nicht bestimmt"),
    ("decision", "Entscheidung"),
    ("decided by", "entschieden von"),
    ("decided at", "entschieden am"),
    ("assigned to", "zugewiesen an"),
    ("due", "fällig"),
    ("priority", "Priorität"),
    ("labels", "Kennzeichnungen"),
    ("since the decision", "seit der Entscheidung"),
    ("error", "Fehler"),
    ("warning", "Warnung"),
    ("info", "Hinweis"),
    ("missing_service", "fehlender Dienst"),
    ("backend_unavailable", "Rechenkern nicht verfügbar"),
    ("incomplete_evidence", "unvollständiger Nachweis"),
    ("invalid_evidence", "ungültiger Nachweis"),
    ("invalid_declaration", "ungültige Deklaration"),
    ("resource_limit", "Ressourcengrenze"),
    ("unbound_concept", "nicht zugeordnetes Konzept"),
    ("not_recorded", "nicht erfasst"),
    ("open", "offen"),
    ("accepted", "akzeptiert"),
    ("rejected", "abgelehnt"),
    ("unchanged", "unverändert"),
    ("changed", "geändert"),
    ("unknown", "unbekannt"),
    ("undecided", "ohne Entscheidung"),
    ("model does not say", "Modell sagt nichts"),
    ("lower", "untere Grenze"),
    ("upper", "obere Grenze"),
    ("exactness", "Genauigkeit"),
];

fn findings_sheet(
    report: &Report,
    project: &Project,
    options: &Options,
    formats: &Formats,
) -> Result<Worksheet, ExportError> {
    let mut sheet = Worksheet::new();
    sheet.set_name(say(options.locale, FINDINGS_SHEET))?;
    let named = !options.names.is_empty();
    let mut header: Vec<String> = ["outcome", "id", "rule"]
        .into_iter()
        .chain(named.then_some("rule name"))
        .chain(["severity", "reason"])
        .map(|text| say(options.locale, text).to_owned())
        .collect();
    header.extend(subject_header(options));
    header.extend(
        [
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
        .map(|text| say(options.locale, text).to_owned()),
    );
    text_row(
        options.locale,
        &mut sheet,
        0,
        &header,
        Some(&formats.header),
    )?;
    let mut row = 0;
    for finding in report.findings() {
        row += 1;
        let cells = finding_cells(report, project, options, finding);
        write_cells(options.locale, &mut sheet, row, &cells)?;
    }
    for outcome in report.not_evaluated() {
        row += 1;
        let cells = not_evaluated_cells(report, project, options, outcome);
        write_cells(options.locale, &mut sheet, row, &cells)?;
    }
    finish(&mut sheet, 0, row, header.len())?;
    Ok(sheet)
}

/// What was not evaluated, one row per cause: what it is, how many outcomes
/// and objects it leaves open as numbers, the rules, `yes` for a fact about
/// the model data, the code of its message, and the message of its first
/// outcome.
fn causes_sheet(
    report: &Report,
    options: &Options,
    formats: &Formats,
) -> Result<Worksheet, ExportError> {
    let mut sheet = Worksheet::new();
    sheet.set_name(say(options.locale, CAUSES_SHEET))?;
    let named = !options.names.is_empty();
    let header: Vec<String> = ["cause", "outcomes", "objects", "rules"]
        .into_iter()
        .chain(named.then_some("rule names"))
        .chain(["model data", "code", "example"])
        .map(|text| say(options.locale, text).to_owned())
        .collect();
    text_row(
        options.locale,
        &mut sheet,
        0,
        &header,
        Some(&formats.header),
    )?;
    let mut row = 0;
    for cause in accounted(report, &options.causes) {
        row += 1;
        optional(options.locale, &mut sheet, row, 0, &cause.text)?;
        for (column, count) in [(1, cause.outcomes), (2, cause.objects)] {
            // A report holds far fewer than 2^53 outcomes.
            #[allow(clippy::cast_precision_loss)]
            sheet.write_number(row, column, count as f64)?;
        }
        let rules: Vec<&str> = cause.rules.iter().map(String::as_str).collect();
        let mut texts = vec![rules.join(", ")];
        if named {
            let called: Vec<&str> = rules
                .iter()
                .filter_map(|rule| options.names.rule(rule, options.locale))
                .collect();
            texts.push(called.join(", "));
        }
        let model_data = match (options.locale, cause.model_data) {
            (_, 0) => String::new(),
            (locale, known) if known == cause.outcomes => say(locale, "yes").to_owned(),
            (Locale::En, known) => format!("{known} of {}", cause.outcomes),
            (Locale::De, known) => format!("{known} von {}", cause.outcomes),
        };
        texts.push(model_data);
        texts.push(cause.code.unwrap_or_default());
        let first = report.not_evaluated().get(cause.first);
        texts.push(first.map_or_else(String::new, |outcome| outcome.shown_message().to_owned()));
        for (column, text) in (3u16..).zip(&texts) {
            optional(options.locale, &mut sheet, row, column, text)?;
        }
    }
    finish(&mut sheet, 0, row, header.len())?;
    Ok(sheet)
}

/// The packages that decided the report, one row each: a ruleset, then the
/// definition packages it uses, with `used by` naming the ruleset and
/// `pinned` whether it pins the version.
fn packages_sheet(options: &Options, formats: &Formats) -> Result<Worksheet, ExportError> {
    let locale = options.locale;
    let mut sheet = Worksheet::new();
    sheet.set_name(say(locale, PACKAGES_SHEET))?;
    let header = [
        "package", "version", "used by", "pinned", "format", "digest",
    ]
    .map(|text| say(locale, text).to_owned());
    text_row(locale, &mut sheet, 0, &header, Some(&formats.header))?;
    let rows = options.packages.iter().flat_map(|ruleset| {
        let own = [
            ruleset.id.as_str(),
            &ruleset.version,
            "",
            "",
            &ruleset.schema_version,
            &ruleset.digest,
        ];
        let used = ruleset.definitions.iter().map(|definitions| {
            [
                definitions.id.as_str(),
                &definitions.version,
                &ruleset.id,
                if definitions.pinned {
                    say(locale, "yes")
                } else {
                    ""
                },
                &definitions.schema_version,
                &definitions.digest,
            ]
        });
        std::iter::once(own).chain(used)
    });
    let mappings = options.mappings.iter().map(|mapping| {
        [
            mapping.id.as_str(),
            &mapping.version,
            say(locale, "mapping"),
            "",
            &mapping.schema_version,
            &mapping.digest,
        ]
    });
    let rows = rows.chain(mappings);
    let mut last = 0;
    for (row, cells) in (1..).zip(rows) {
        for (column, text) in (0u16..).zip(cells) {
            optional(locale, &mut sheet, row, column, text)?;
        }
        last = row;
    }
    finish(&mut sheet, 0, last, header.len())?;
    Ok(sheet)
}

/// What each role found in each source, one row each.
#[allow(clippy::cast_precision_loss)] // Counts of objects, far below 2^53.
fn roles_sheet(
    report: &Report,
    options: &Options,
    formats: &Formats,
) -> Result<Worksheet, ExportError> {
    let locale = options.locale;
    let mut sheet = Worksheet::new();
    sheet.set_name(say(locale, ROLES_SHEET))?;
    let header = [
        "role",
        "name",
        "source",
        "stated",
        "objects",
        "undecided",
        "reason",
        "model does not say",
    ]
    .map(|text| say(locale, text).to_owned());
    text_row(locale, &mut sheet, 0, &header, Some(&formats.header))?;
    let mut last = 0;
    for (row, count) in (1..).zip(&report.roles) {
        let cells = [
            count.role.as_str(),
            options.names.role(&count.role, locale).unwrap_or_default(),
            &count.source.to_string(),
            say(locale, if count.stated { "yes" } else { "no" }),
        ]
        .map(ToOwned::to_owned);
        write_cells(locale, &mut sheet, row, &cells)?;
        sheet.write_number(row, 4, count.objects as f64)?;
        sheet.write_number(row, 5, count.undecided as f64)?;
        optional(locale, &mut sheet, row, 6, &count.why.join("; "))?;
        sheet.write_number(row, 7, count.silent as f64)?;
        last = row;
    }
    finish(&mut sheet, 0, last, header.len())?;
    Ok(sheet)
}

fn write_cells(
    locale: Locale,
    sheet: &mut Worksheet,
    row: u32,
    cells: &[String],
) -> Result<(), XlsxError> {
    for (column, text) in (0u16..).zip(cells) {
        optional(locale, sheet, row, column, text)?;
    }
    Ok(())
}

/// The headings of what [`subject`] states.
fn subject_header(options: &Options) -> Vec<String> {
    let named = !options.names.is_empty();
    let mut header: Vec<String> = ["scope", "kind"]
        .into_iter()
        .chain(named.then_some("name"))
        .map(|text| say(options.locale, text).to_owned())
        .collect();
    header.extend(options.external_id_scheme.clone());
    header
}

/// The id of an outcome's rule and, where anything is named, its name.
fn rule(options: &Options, rule: &RuleId) -> Vec<String> {
    let id = rule.to_string();
    let name = (!options.names.is_empty()).then(|| {
        options
            .names
            .rule(&id, options.locale)
            .unwrap_or_default()
            .to_owned()
    });
    std::iter::once(id).chain(name).collect()
}

/// The scope, kind, name (where anything is named) and (with a scheme)
/// external id of an outcome's subject.
fn subject(report: &Report, project: &Project, options: &Options, scope: &Scope) -> Vec<String> {
    let object = scope.object().and_then(|id| report.object(project, id));
    let mut cells = vec![
        scope.to_string(),
        object.map(|object| object.kind.clone()).unwrap_or_default(),
    ];
    if !options.names.is_empty() {
        let name = scope.object().and_then(|id| options.names.object(id));
        cells.push(name.unwrap_or_default().to_owned());
    }
    if let Some(scheme) = &options.external_id_scheme {
        cells.push(
            object
                .and_then(|object| object.external_id(scheme))
                .unwrap_or_default()
                .to_owned(),
        );
    }
    cells
}

/// The first [`Options::cited`] ids joined by `, `, and how many more there
/// are.
fn objects(options: &Options, ids: &[ObjectId]) -> String {
    let mut shown: Vec<String> = ids
        .iter()
        .take(options.cited)
        .map(ToString::to_string)
        .collect();
    let more = ids.len().saturating_sub(options.cited);
    if more > 0 {
        shown.push(match options.locale {
            Locale::En => format!("and {more} more"),
            Locale::De => format!("und {more} weitere"),
        });
    }
    shown.join(", ")
}

/// The storeys, the spaces (each by name, else by id) and why the location
/// is unresolved.
fn location(location: Option<&Location>) -> [String; 3] {
    let Some(location) = location else {
        return Default::default();
    };
    let places = |places: &[axioval_ir::Place]| {
        places
            .iter()
            .map(|place| place.name.clone().unwrap_or_else(|| place.id.to_string()))
            .collect::<Vec<_>>()
            .join(", ")
    };
    [
        places(&location.storeys),
        places(&location.spaces),
        location.unresolved.clone().unwrap_or_default(),
    ]
}

/// `error`, `warning` or `info`.
fn severity(severity: &Severity) -> &'static str {
    match severity {
        Severity::Error => "error",
        Severity::Warning => "warning",
        Severity::Info => "info",
    }
}

/// The reason as written on the wire, such as `missing_service`.
fn reason(reason: &NotEvaluatedReason) -> &'static str {
    match reason {
        NotEvaluatedReason::MissingService => "missing_service",
        NotEvaluatedReason::BackendUnavailable => "backend_unavailable",
        NotEvaluatedReason::IncompleteEvidence => "incomplete_evidence",
        NotEvaluatedReason::InvalidEvidence => "invalid_evidence",
        NotEvaluatedReason::InvalidDeclaration => "invalid_declaration",
        NotEvaluatedReason::ResourceLimit => "resource_limit",
        NotEvaluatedReason::UnboundConcept => "unbound_concept",
        NotEvaluatedReason::NotRecorded => "not_recorded",
    }
}

fn finding_cells(
    report: &Report,
    project: &Project,
    options: &Options,
    finding: &Finding,
) -> Vec<String> {
    let mut cells = vec![
        say(options.locale, FINDING).to_owned(),
        finding.id.map(|id| id.to_string()).unwrap_or_default(),
    ];
    cells.extend(rule(options, &finding.rule_id));
    cells.push(say(options.locale, severity(&finding.severity)).to_owned());
    cells.push(String::new());
    cells.extend(subject(report, project, options, &finding.scope));
    cells.push(finding.categories.join(" / "));
    cells.push(finding.shown_message().to_owned());
    cells.push(objects(options, &finding.related));
    cells.extend(location(finding.location.as_ref()));
    match &finding.decision {
        Some(decision) => cells.extend([
            say(options.locale, decision.status.as_str()).to_owned(),
            decision.author.clone(),
            decision.date.to_string(),
            decision.assigned_to.clone().unwrap_or_default(),
            decision
                .due_date
                .as_ref()
                .map(ToString::to_string)
                .unwrap_or_default(),
            decision.priority.clone().unwrap_or_default(),
            decision.labels.join(", "),
            say(
                options.locale,
                match decision.evidence {
                    EvidenceCheck::Unchanged => "unchanged",
                    EvidenceCheck::Changed => "changed",
                    EvidenceCheck::Unknown => "unknown",
                },
            )
            .to_owned(),
        ]),
        None => cells.push(say(options.locale, "undecided").to_owned()),
    }
    cells
}

fn not_evaluated_cells(
    report: &Report,
    project: &Project,
    options: &Options,
    outcome: &NotEvaluated,
) -> Vec<String> {
    let mut cells = vec![say(options.locale, NOT_EVALUATED).to_owned(), String::new()];
    cells.extend(rule(options, &outcome.rule_id));
    cells.push(String::new());
    cells.push(say(options.locale, reason(&outcome.reason)).to_owned());
    cells.extend(subject(report, project, options, &outcome.scope));
    cells.push(String::new());
    cells.push(outcome.shown_message().to_owned());
    cells.push(String::new());
    cells.extend(location(outcome.location.as_ref()));
    cells
}

/// The header cells of one table column: one for text, three for numbers.
fn column_header(locale: Locale, column: &ReportColumn) -> Vec<String> {
    if column.kind == ReportColumnKind::Text {
        return vec![column.id.clone()];
    }
    let unit = column
        .unit_symbol()
        .map(|unit| format!(" [{unit}]"))
        .unwrap_or_default();
    vec![
        format!("{} {}{unit}", column.id, say(locale, "lower")),
        format!("{} {}{unit}", column.id, say(locale, "upper")),
        format!("{} {}", column.id, say(locale, "exactness")),
    ]
}

/// What a table sheet's first row says: its rule, by name too where it has
/// one, and the table.
fn table_title(options: &Options, table: &ReportTable) -> String {
    let id = table.rule_id().to_string();
    let rule = match options.names.rule(&id, options.locale) {
        Some(name) => format!("{name} ({id})"),
        None => id,
    };
    let table = table.name();
    match options.locale {
        Locale::En => format!("Rule {rule} · table {table} · shaded cells were not evaluated"),
        Locale::De => {
            format!("Regel {rule} · Tabelle {table} · schattierte Zellen wurden nicht ausgewertet")
        }
    }
}

fn table_sheet(
    report: &Report,
    project: &Project,
    options: &Options,
    formats: &Formats,
    table: &ReportTable,
    name: &str,
) -> Result<Worksheet, ExportError> {
    let mut sheet = Worksheet::new();
    sheet.set_name(name)?;
    sheet.write_string_with_format(
        0,
        0,
        fitting(options.locale, &table_title(options, table)),
        &formats.title,
    )?;
    let mut header = subject_header(options);
    header.extend(table.group_by().iter().cloned());
    for column in table.columns() {
        header.extend(column_header(options.locale, column));
    }
    text_row(
        options.locale,
        &mut sheet,
        1,
        &header,
        Some(&formats.header),
    )?;
    let mut row = 1;
    for table_row in table.rows() {
        row += 1;
        let mut column = 0u16;
        let mut cells = subject(report, project, options, table_row.scope());
        cells.extend(table_row.group().iter().cloned());
        for text in &cells {
            optional(options.locale, &mut sheet, row, column, text)?;
            column += 1;
        }
        for (declared, value) in table.columns().iter().zip(table_row.values()) {
            let numeric = declared.kind != ReportColumnKind::Text;
            match value {
                ReportValue::Text { value } => {
                    sheet.write_string(row, column, fitting(options.locale, value))?;
                    column += 1;
                }
                ReportValue::Exact { value } => {
                    sheet.write_number(row, column, *value)?;
                    sheet.write_number(row, column + 1, *value)?;
                    sheet.write_string(row, column + 2, say(options.locale, EXACT))?;
                    column += 3;
                }
                ReportValue::Interval { lower, upper } => {
                    sheet.write_number(row, column, *lower)?;
                    sheet.write_number(row, column + 1, *upper)?;
                    sheet.write_string(row, column + 2, say(options.locale, BOUNDED))?;
                    column += 3;
                }
                ReportValue::Unknown if numeric => {
                    sheet.write_blank(row, column, &formats.unknown)?;
                    sheet.write_blank(row, column + 1, &formats.unknown)?;
                    sheet.write_string_with_format(
                        row,
                        column + 2,
                        say(options.locale, NOT_EVALUATED),
                        &formats.unknown,
                    )?;
                    column += 3;
                }
                ReportValue::Unknown => {
                    sheet.write_blank(row, column, &formats.unknown)?;
                    column += 1;
                }
            }
        }
    }
    finish(&mut sheet, 1, row, header.len())?;
    Ok(sheet)
}
