#![allow(clippy::doc_markdown)]

//! Self-contained HTML reports of a check run, from a template.
//!
//! An output sink, not a source adapter: it reads a finished [`Report`] and
//! the [`Project`] it was computed over, and depends on nothing else in the
//! engine. [`render`] fills a [`Template`] with the run's sections: a cover,
//! a summary, the rules, the findings' categories, the findings with their
//! locations and decisions, the not-evaluated outcomes, stale decisions and
//! the report tables. The result is one HTML file with its style inline and
//! no external resource, laid out for screen and print (numbered A4
//! pages, table headers repeated), so a browser prints it as a
//! PDF.
//!
//! # Templates are data
//!
//! A template is HTML text with placeholders, `{{summary}}`, and nothing
//! else: no conditions, loops, expressions or includes. Rendering replaces
//! each placeholder with its [`Slot`]'s content and copies everything else
//! unchanged, so a template can reorder, wrap or leave out sections and
//! restyle them, but never run anything. The sink executes no code from a
//! template or a rule package. [`DEFAULT_TEMPLATE`] is built in; a custom
//! one is parsed with [`Template::parse`].
//!
//! Fail closed: a template must place [`Slot::Summary`] and
//! [`Slot::NotEvaluated`], so no report hides that the run was incomplete,
//! and an unknown or repeated section placeholder is refused rather than
//! left in the output.
//!
//! # Determinism
//!
//! The caller supplies the date ([`Options::date`]) or leaves it out;
//! nothing reads the clock. Sections follow report order, rules and categories are sorted,
//! and every number is written with its shortest exact representation, so
//! identical input renders identical bytes.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use axioval_ir::causes::{Cause, accounted};
use axioval_ir::names::{CITED, Names, listed_evidence};
use axioval_ir::wording::Locale;
use axioval_ir::{
    DecisionStatus, Evidence, EvidenceCheck, Finding, FindingDecision, Location, NotEvaluated,
    ObjectId, Project, Report, ReportColumnKind, ReportTable, ReportValue, RuleStatus, Scope,
    Severity, SourceId,
};
use thiserror::Error;

mod labels;

/// The built-in template: every section, in the order of [`Slot::SECTIONS`].
pub const DEFAULT_TEMPLATE: &str = include_str!("templates/report.html");

/// The built-in style sheet the [`Slot::Style`] placeholder inserts.
pub const DEFAULT_STYLE: &str = include_str!("templates/report.css");

/// What a placeholder is replaced with.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Slot {
    /// `{{title}}`: [`Options::title`], escaped.
    Title,
    /// `{{date}}`: [`Options::date`], escaped; nothing when it is empty.
    Date,
    /// `{{lang}}`: the language tag of [`Options::locale`], such as `en`.
    Language,
    /// `{{style}}`: [`DEFAULT_STYLE`], for inside a `<style>` element.
    Style,
    /// `{{cover}}`: title, date, overall status with its counts, the
    /// sources checked and the inputs the host states.
    Cover,
    /// `{{summary}}`: counts of findings by severity, not-evaluated
    /// outcomes, tables and decisions.
    Summary,
    /// `{{rules}}`: one row per rule with its status and counts.
    Rules,
    /// `{{categories}}`: findings counted per rule and category.
    Categories,
    /// `{{findings}}`: every finding per rule, with its object, evidence,
    /// location and decision.
    Findings,
    /// `{{not-evaluated}}`: the causes of what was not evaluated and what
    /// each leaves open, then every such outcome per rule and why (see
    /// [`Options::not_evaluated`]), the parts of the check that did not run ([`Options::not_run`]) and
    /// the superseded objects.
    NotEvaluated,
    /// `{{stale-decisions}}`: decisions naming no finding of this run.
    StaleDecisions,
    /// `{{tables}}`: every report table, such as each takeoff.
    Tables,
}

impl Slot {
    /// Every slot, in the order the default template places them.
    pub const ALL: [Self; 12] = [
        Self::Title,
        Self::Date,
        Self::Language,
        Self::Style,
        Self::Cover,
        Self::Summary,
        Self::Rules,
        Self::Categories,
        Self::Findings,
        Self::NotEvaluated,
        Self::StaleDecisions,
        Self::Tables,
    ];
    /// The sections: slots placed at most once, each its own `<section>`
    /// (the cover a `<header>`).
    pub const SECTIONS: [Self; 8] = [
        Self::Cover,
        Self::Summary,
        Self::Rules,
        Self::Categories,
        Self::Findings,
        Self::NotEvaluated,
        Self::StaleDecisions,
        Self::Tables,
    ];
    /// The sections every template must place.
    pub const REQUIRED: [Self; 2] = [Self::Summary, Self::NotEvaluated];

    /// The placeholder's name, as written between the braces.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Title => "title",
            Self::Date => "date",
            Self::Language => "lang",
            Self::Style => "style",
            Self::Cover => "cover",
            Self::Summary => "summary",
            Self::Rules => "rules",
            Self::Categories => "categories",
            Self::Findings => "findings",
            Self::NotEvaluated => "not-evaluated",
            Self::StaleDecisions => "stale-decisions",
            Self::Tables => "tables",
        }
    }

    fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|slot| slot.name() == name)
    }

    fn is_section(self) -> bool {
        Self::SECTIONS.contains(&self)
    }
}

/// Why a template was refused.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum TemplateError {
    /// `{{` without a closing `}}` on the same line.
    #[error("line {line}: `{{{{` is not closed by `}}}}`")]
    Unclosed {
        /// The line, from 1.
        line: usize,
    },
    /// A placeholder naming no [`Slot`].
    #[error("line {line}: unknown placeholder `{{{{{name}}}}}`; known: {known}")]
    UnknownSlot {
        /// The line, from 1.
        line: usize,
        /// The name between the braces.
        name: String,
        /// Every slot's name, comma-separated.
        known: String,
    },
    /// A section placed twice.
    #[error("line {line}: section `{{{{{name}}}}}` is placed twice", name = .slot.name())]
    Repeated {
        /// The line of the second placement, from 1.
        line: usize,
        /// The section.
        slot: Slot,
    },
    /// A required section the template does not place.
    #[error("the template does not place `{{{{{name}}}}}`, which every report must show", name = .0.name())]
    Missing(Slot),
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Part {
    Text(String),
    Slot(Slot),
}

/// A parsed template: literal text and placeholders.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Template {
    parts: Vec<Part>,
}

impl Default for Template {
    /// The parsed [`DEFAULT_TEMPLATE`].
    fn default() -> Self {
        Self::parse(DEFAULT_TEMPLATE).expect("the built-in template is valid")
    }
}

impl Template {
    /// Parses `text`: every `{{name}}` (spaces inside the braces allowed)
    /// must name a [`Slot`], each section at most once, and the
    /// [`Slot::REQUIRED`] sections must appear.
    ///
    /// # Errors
    ///
    /// [`TemplateError`] naming the line of the first problem.
    pub fn parse(text: &str) -> Result<Self, TemplateError> {
        let mut parts = Vec::new();
        let mut placed = BTreeSet::new();
        let mut rest = text;
        let mut line = 1;
        while let Some(open) = rest.find("{{") {
            let (literal, tail) = rest.split_at(open);
            line += literal.matches('\n').count();
            if !literal.is_empty() {
                parts.push(Part::Text(literal.to_owned()));
            }
            let tail = &tail[2..];
            let close = tail
                .find("}}")
                .filter(|close| !tail[..*close].contains('\n'))
                .ok_or(TemplateError::Unclosed { line })?;
            let name = tail[..close].trim();
            let slot = Slot::named(name).ok_or_else(|| TemplateError::UnknownSlot {
                line,
                name: name.to_owned(),
                known: Slot::ALL.map(Slot::name).join(", "),
            })?;
            if slot.is_section() && !placed.insert(slot) {
                return Err(TemplateError::Repeated { line, slot });
            }
            parts.push(Part::Slot(slot));
            rest = &tail[close + 2..];
        }
        if !rest.is_empty() {
            parts.push(Part::Text(rest.to_owned()));
        }
        if let Some(missing) = Slot::REQUIRED
            .into_iter()
            .find(|slot| !placed.contains(slot))
        {
            return Err(TemplateError::Missing(missing));
        }
        Ok(Self { parts })
    }

    /// The slots the template places, in order.
    pub fn slots(&self) -> impl Iterator<Item = Slot> + '_ {
        self.parts.iter().filter_map(|part| match part {
            Part::Slot(slot) => Some(*slot),
            Part::Text(_) => None,
        })
    }
}

/// What an [`Input`] is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[non_exhaustive]
pub enum InputRole {
    /// A ruleset package.
    Ruleset,
    /// A definition package a ruleset uses.
    Definitions,
    /// A package of mappings the models were read with.
    Mapping,
    /// A document of requirements translated into rules.
    Requirements,
    /// Entries supplied to a catalogue.
    Catalogue,
    /// Results supplied of a measurement the engine does not make.
    Measurement,
    /// Pairs supplied to a relation.
    Relation,
    /// Context zones beside the model.
    Zones,
    /// A terrain surface beside the model.
    Terrain,
    /// A scan the model's bodies were compared with.
    PointCloud,
}

/// A file or package the run was given beside the models.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Input {
    /// What it is; inputs of one role are listed together, in the order of
    /// [`InputRole`].
    pub role: InputRole,
    /// Its name or id.
    pub name: String,
    /// Its version, when it states one.
    pub version: Option<String>,
    /// The digest of its bytes (`sha256:<hex>`, say), when the host
    /// recorded one. Never computed here.
    pub digest: Option<String>,
}

/// A part of the check that did not run, so no outcome speaks for it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotRun {
    /// The part, such as a specification's name.
    pub name: String,
    /// Why it did not run, one line each.
    pub reasons: Vec<String>,
}

/// How the list of the outcomes not evaluated is shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum OutcomeList {
    /// Every outcome in a row.
    #[default]
    Full,
    /// The same, folded: a browser opens it on demand, and prints it only
    /// when it is open.
    Folded,
    /// Not at all; the report says so, and how many outcomes it leaves out.
    LeftOut,
}

/// What a report says about the run beyond its outcomes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Options {
    /// The report's title.
    pub title: String,
    /// When the report was made, as the host states it (an ISO 8601
    /// date-time, say). Written as given; empty leaves the date out.
    pub date: String,
    /// An external identity scheme (such as the IFC GlobalId scheme the
    /// source adapter attaches): when set, every object is shown with its
    /// alias in it.
    pub external_id_scheme: Option<String>,
    /// What people call the rules and objects. A name stands ahead of its
    /// id, escaped, as the host states it; without one the id stands alone,
    /// as in a report without names.
    pub names: Names,
    /// The rulesets and supplied files of the run, listed on the cover.
    pub inputs: Vec<Input>,
    /// What was not evaluated, by cause ([`axioval_ir::causes::causes`]):
    /// the table ahead of the list. A host has the catalogue to tell a cause
    /// by; without causes, or with ones that miss an outcome, the sink sums
    /// up the report itself.
    pub causes: Vec<Cause>,
    /// How many of the related objects, and of the pieces of evidence, a
    /// finding cites are listed ([`CITED`] by default). The rest is counted,
    /// and the evidence that is not exact among it. The JSON report holds all.
    pub cited: usize,
    /// How the list of the outcomes not evaluated is shown. Its counts and
    /// causes are always shown.
    pub not_evaluated: OutcomeList,
    /// The parts of the check that did not run. With any, the report never
    /// reads as passed.
    pub not_run: Vec<NotRun>,
    /// The language of the headings, labels and legends, and of `{{lang}}`.
    /// The messages follow the report's own wordings
    /// ([`axioval_ir::Report::word`]).
    pub locale: Locale,
}

impl Options {
    /// Options titled `Check report`, dated `date`, without an external
    /// identity, inputs or parts left out.
    #[must_use]
    pub fn new(date: impl Into<String>) -> Self {
        Self {
            title: "Check report".to_owned(),
            date: date.into(),
            external_id_scheme: None,
            names: Names::default(),
            inputs: Vec::new(),
            causes: Vec::new(),
            cited: CITED,
            not_evaluated: OutcomeList::Full,
            not_run: Vec::new(),
            locale: Locale::En,
        }
    }
}

/// Renders `report` through `template` as one HTML document, in time and
/// size linear in the report (up to the lookup of each object).
#[must_use]
pub fn render(
    report: &Report,
    project: &Project,
    template: &Template,
    options: &Options,
) -> String {
    let view = View {
        report,
        project,
        options,
    };
    let mut html = String::new();
    for part in &template.parts {
        match part {
            Part::Text(text) => html.push_str(text),
            Part::Slot(slot) => view.slot(*slot, &mut html),
        }
    }
    html
}

/// Escapes text for an HTML element or a quoted attribute. A control
/// character, which HTML cannot hold, becomes U+FFFD, so it stays visible.
#[must_use]
pub fn escape(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&#39;"),
            '\t' | '\n' => escaped.push(c),
            c if c.is_control() => escaped.push(char::REPLACEMENT_CHARACTER),
            c => escaped.push(c),
        }
    }
    escaped
}

/// A number with its shortest exact representation: never rounded, so an
/// interval's two bounds never read as one value.
fn number(value: f64) -> String {
    format!("{value}")
}

/// An HTML fragment id from a prefix and the ids it names. Injective: every
/// character but ASCII letters, digits, `-` and `.` is written as its code
/// point between underscores, so two rules never share an anchor.
fn anchor(prefix: &str, ids: &[&str]) -> String {
    let mut anchor = prefix.to_owned();
    for id in ids {
        anchor.push(':');
        for c in id.chars() {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '.') {
                anchor.push(c);
            } else {
                let _ = write!(anchor, "_{:x}_", u32::from(c));
            }
        }
    }
    anchor
}

/// A header row: each column's label and class.
fn header(html: &mut String, columns: &[(&str, &str)]) {
    html.push_str("<thead><tr>");
    for (label, class) in columns {
        if class.is_empty() {
            let _ = write!(html, "<th scope=\"col\">{label}</th>");
        } else {
            let _ = write!(html, "<th scope=\"col\" class=\"{class}\">{label}</th>");
        }
    }
    html.push_str("</tr></thead>\n<tbody>\n");
}

fn open_section(html: &mut String, slot: Slot, title: &str) {
    let _ = write!(html, "<section id=\"{}\">\n<h2>{title}</h2>\n", slot.name());
}

const END_TABLE: &str = "</tbody>\n</table>\n";
const END_SECTION: &str = "</section>\n";

fn empty(html: &mut String, text: &str) {
    let _ = writeln!(html, "<p class=\"empty\">{text}</p>");
}

fn legend(html: &mut String, text: &str) {
    let _ = writeln!(html, "<p class=\"legend\">{text}</p>");
}

/// Entries by rule, in report order within each.
fn by_rule<T>(entries: &[T], rule: impl Fn(&T) -> String) -> BTreeMap<String, Vec<(usize, &T)>> {
    let mut grouped: BTreeMap<String, Vec<(usize, &T)>> = BTreeMap::new();
    for (index, entry) in entries.iter().enumerate() {
        grouped
            .entry(rule(entry))
            .or_default()
            .push((index + 1, entry));
    }
    grouped
}

/// Per-rule counts.
#[derive(Default)]
struct RuleCounts {
    findings: usize,
    not_evaluated: usize,
    tables: usize,
}

struct View<'a> {
    report: &'a Report,
    project: &'a Project,
    options: &'a Options,
}

impl View<'_> {
    fn slot(&self, slot: Slot, html: &mut String) {
        match slot {
            Slot::Title => html.push_str(&escape(&self.options.title)),
            Slot::Date => html.push_str(&escape(&self.options.date)),
            Slot::Language => html.push_str(self.options.locale.tag()),
            Slot::Style => html.push_str(DEFAULT_STYLE),
            Slot::Cover => self.cover(html),
            Slot::Summary => self.summary(html),
            Slot::Rules => self.rules(html),
            Slot::Categories => self.categories(html),
            Slot::Findings => self.findings(html),
            Slot::NotEvaluated => self.not_evaluated(html),
            Slot::StaleDecisions => self.stale_decisions(html),
            Slot::Tables => self.tables(html),
        }
    }

    /// The overall status as the CLI's exit status states it: findings
    /// fail the run, anything not evaluated or not run leaves it
    /// incomplete. What was left open is counted beside findings too, and
    /// rules that checked nothing are named under it.
    fn status(&self, html: &mut String) {
        let findings = self.report.findings().len();
        let open = self.report.not_evaluated().len();
        let not_run = self.options.not_run.len();
        let class = if findings > 0 {
            "failed"
        } else if open + not_run > 0 {
            "incomplete"
        } else {
            "passed"
        };
        let _ = writeln!(
            html,
            "<p class=\"status status-{class}\">{}</p>",
            labels::status(self.options.locale, findings, open, not_run)
        );
        let having = |status: RuleStatus| {
            self.report
                .rules()
                .iter()
                .filter(|rule| rule.status == status)
                .count()
        };
        if let Some(note) = labels::vacuous(
            self.options.locale,
            having(RuleStatus::Skipped),
            having(RuleStatus::NothingSelected),
        ) {
            let _ = writeln!(html, "<p>{note}</p>");
        }
    }

    fn sources(&self) -> BTreeSet<&SourceId> {
        self.project
            .objects()
            .map(|object| &object.id.source)
            .chain(
                self.report
                    .findings()
                    .iter()
                    .filter_map(|finding| finding.scope.source()),
            )
            .chain(
                self.report
                    .not_evaluated()
                    .iter()
                    .filter_map(|outcome| outcome.scope.source()),
            )
            .collect()
    }

    fn cover(&self, html: &mut String) {
        let _ = writeln!(
            html,
            "<header class=\"cover\" id=\"cover\">\n<h1>{}</h1>",
            escape(&self.options.title)
        );
        if !self.options.date.is_empty() {
            let _ = writeln!(html, "<p class=\"date\">{}</p>", escape(&self.options.date));
        }
        self.status(html);
        let _ = write!(
            html,
            "<dl>\n<dt>{}</dt>\n<dd>",
            labels::say(self.options.locale, labels::SOURCES)
        );
        let sources = self.sources();
        if sources.is_empty() {
            html.push_str(labels::say(self.options.locale, labels::NONE));
        }
        for source in sources {
            let _ = write!(html, "<p><code>{}</code></p>", escape(&source.to_string()));
        }
        html.push_str("</dd>\n");
        let roles: BTreeSet<InputRole> =
            self.options.inputs.iter().map(|input| input.role).collect();
        for role in roles {
            let _ = write!(
                html,
                "<dt>{}</dt>\n<dd>",
                labels::say(self.options.locale, labels::input_role(role))
            );
            for input in self
                .options
                .inputs
                .iter()
                .filter(|input| input.role == role)
            {
                let _ = write!(html, "<p><code>{}</code>", escape(&input.name));
                if let Some(version) = &input.version {
                    let _ = write!(
                        html,
                        " {} {}",
                        labels::say(self.options.locale, labels::VERSION),
                        escape(version)
                    );
                }
                if let Some(digest) = &input.digest {
                    let _ = write!(html, "<br><code class=\"muted\">{}</code>", escape(digest));
                }
                html.push_str("</p>");
            }
            html.push_str("</dd>\n");
        }
        for (label, count) in [
            (
                labels::say(self.options.locale, labels::FINDINGS),
                self.report.findings().len(),
            ),
            (
                labels::say(self.options.locale, labels::NOT_EVALUATED),
                self.report.not_evaluated().len(),
            ),
        ] {
            let _ = write!(html, "<dt>{label}</dt>\n<dd>{count}</dd>\n");
        }
        html.push_str("</dl>\n</header>\n");
    }

    fn summary(&self, html: &mut String) {
        let findings = self.report.findings();
        let by = |wanted: Severity| {
            findings
                .iter()
                .filter(|finding| finding.severity == wanted)
                .count()
        };
        let decided = |wanted: Option<DecisionStatus>| {
            findings
                .iter()
                .filter(|finding| finding.decision.as_ref().map(|d| d.status) == wanted)
                .count()
        };
        // The two counts that decide the status carry the same weight.
        let rows: [(&str, usize, bool); 13] = [
            (
                labels::say(self.options.locale, labels::FINDINGS),
                findings.len(),
                true,
            ),
            (
                labels::say(self.options.locale, labels::ERRORS),
                by(Severity::Error),
                false,
            ),
            (
                labels::say(self.options.locale, labels::WARNINGS),
                by(Severity::Warning),
                false,
            ),
            (
                labels::say(self.options.locale, labels::INFORMATION),
                by(Severity::Info),
                false,
            ),
            (
                labels::say(self.options.locale, labels::NOT_EVALUATED),
                self.report.not_evaluated().len(),
                true,
            ),
            (
                labels::say(self.options.locale, labels::NOT_RUN),
                self.options.not_run.len(),
                true,
            ),
            (
                labels::say(self.options.locale, labels::RULES_LISTED),
                self.rule_counts().len(),
                false,
            ),
            (
                labels::say(self.options.locale, labels::REPORT_TABLES),
                self.report.tables().len(),
                false,
            ),
            (
                labels::say(self.options.locale, labels::ACCEPTED),
                decided(Some(DecisionStatus::Accepted)),
                false,
            ),
            (
                labels::say(self.options.locale, labels::REJECTED),
                decided(Some(DecisionStatus::Rejected)),
                false,
            ),
            (
                labels::say(self.options.locale, labels::UNDECIDED_FINDINGS),
                decided(Some(DecisionStatus::Open)) + decided(None),
                false,
            ),
            (
                labels::say(self.options.locale, labels::STALE_DECISIONS),
                self.report.stale_decisions().len(),
                false,
            ),
            (
                labels::say(self.options.locale, labels::SUPERSEDED),
                self.report.superseded().len(),
                false,
            ),
        ];
        open_section(
            html,
            Slot::Summary,
            labels::say(self.options.locale, labels::SUMMARY),
        );
        self.status(html);
        html.push_str("<table class=\"counts\">\n<tbody>\n");
        for (label, count, main) in rows {
            let class = if main { " class=\"main\"" } else { "" };
            let _ = writeln!(
                html,
                "<tr{class}><th scope=\"row\">{label}</th><td class=\"number\">{count}</td></tr>"
            );
        }
        html.push_str(END_TABLE);
        self.roles(html);
        html.push_str(END_SECTION);
    }

    fn rule_counts(&self) -> BTreeMap<String, RuleCounts> {
        let mut rules: BTreeMap<String, RuleCounts> = BTreeMap::new();
        for finding in self.report.findings() {
            rules
                .entry(finding.rule_id.to_string())
                .or_default()
                .findings += 1;
        }
        for outcome in self.report.not_evaluated() {
            rules
                .entry(outcome.rule_id.to_string())
                .or_default()
                .not_evaluated += 1;
        }
        for table in self.report.tables() {
            rules.entry(table.rule_id().to_string()).or_default().tables += 1;
        }
        for summary in self.report.rules() {
            rules.entry(summary.rule_id.to_string()).or_default();
        }
        rules
    }

    fn rules(&self, html: &mut String) {
        let summaries: BTreeMap<String, _> = self
            .report
            .rules()
            .iter()
            .map(|summary| (summary.rule_id.to_string(), summary))
            .collect();
        let counts = self.rule_counts();
        open_section(
            html,
            Slot::Rules,
            labels::say(self.options.locale, labels::RULES),
        );
        if self.report.rules().is_empty() {
            legend(html, labels::say(self.options.locale, labels::RULES_LEGEND));
        }
        if counts.is_empty() {
            empty(html, labels::say(self.options.locale, labels::NO_RULE));
            html.push_str(END_SECTION);
            return;
        }
        html.push_str("<table>\n");
        header(
            html,
            &[
                (labels::say(self.options.locale, labels::RULE), ""),
                (labels::say(self.options.locale, labels::STATUS), ""),
                (labels::say(self.options.locale, labels::CHECKED), "number"),
                (labels::say(self.options.locale, labels::FINDINGS), "number"),
                (
                    labels::say(self.options.locale, labels::NOT_EVALUATED),
                    "number",
                ),
                (labels::say(self.options.locale, labels::TABLES), "number"),
            ],
        );
        for (rule, count) in &counts {
            let summary = summaries.get(rule);
            let status = match summary {
                Some(summary) => Some(summary.status),
                None if count.findings > 0 => Some(RuleStatus::Failed),
                None if count.not_evaluated > 0 => Some(RuleStatus::NotEvaluated),
                None => None,
            };
            let class = match status {
                Some(RuleStatus::Failed) => "state-failed",
                Some(RuleStatus::NotEvaluated) => "state-open",
                Some(RuleStatus::Passed) => "state-passed",
                Some(RuleStatus::NothingSelected | RuleStatus::Skipped) | None => "muted",
            };
            let status = labels::say(
                self.options.locale,
                status.map_or(labels::REPORTED_TABLE, labels::rule_status),
            );
            let checked =
                summary.map_or_else(|| "–".to_owned(), |summary| summary.checked.to_string());
            let open = if count.not_evaluated > 0 {
                "number state-open"
            } else {
                "number"
            };
            let _ = writeln!(
                html,
                "<tr><td>{}</td><td class=\"{class}\">{status}</td><td class=\"number\">{checked}</td><td class=\"number\">{}</td><td class=\"{open}\">{}</td><td class=\"number\">{}</td></tr>",
                self.rule(rule),
                count.findings,
                count.not_evaluated,
                count.tables,
            );
        }
        html.push_str(END_TABLE);
        html.push_str(END_SECTION);
    }

    fn categories(&self, html: &mut String) {
        let mut counts: BTreeMap<(String, &[String]), usize> = BTreeMap::new();
        for finding in self.report.findings() {
            if !finding.categories.is_empty() {
                *counts
                    .entry((finding.rule_id.to_string(), &finding.categories))
                    .or_default() += 1;
            }
        }
        open_section(
            html,
            Slot::Categories,
            labels::say(self.options.locale, labels::CATEGORIES),
        );
        if counts.is_empty() {
            empty(html, labels::say(self.options.locale, labels::NO_CATEGORY));
            html.push_str(END_SECTION);
            return;
        }
        html.push_str("<table>\n");
        header(
            html,
            &[
                (labels::say(self.options.locale, labels::RULE), ""),
                (labels::say(self.options.locale, labels::CATEGORY), ""),
                (labels::say(self.options.locale, labels::FINDINGS), "number"),
            ],
        );
        for ((rule, categories), count) in &counts {
            let _ = writeln!(
                html,
                "<tr><td>{}</td><td>{}</td><td class=\"number\">{count}</td></tr>",
                self.rule(rule),
                escape(&categories.join(" / ")),
            );
        }
        html.push_str(END_TABLE);
        html.push_str(END_SECTION);
    }

    /// What each role the rules name found in each model, where they name
    /// any: a rule over a role nothing has finds nothing either.
    fn roles(&self, html: &mut String) {
        if self.report.roles.is_empty() {
            return;
        }
        let say = |label| labels::say(self.options.locale, label);
        let _ = writeln!(html, "<h3>{}</h3>", say(labels::ROLES));
        legend(html, say(labels::ROLES_LEGEND));
        html.push_str("<table class=\"fixed roles\">\n");
        header(
            html,
            &[
                (say(labels::ROLE), ""),
                (say(labels::MODEL), "col-object"),
                (say(labels::OBJECTS), "number col-severity"),
                (say(labels::UNDECIDED_OBJECTS), "number col-severity"),
                (say(labels::SILENT_OBJECTS), "number col-severity"),
            ],
        );
        for count in &self.report.roles {
            let name = match self.options.names.role(&count.role, self.options.locale) {
                Some(name) => format!(
                    "<bdi class=\"name\">{}</bdi> <code class=\"muted\">{}</code>",
                    escape(name),
                    escape(&count.role)
                ),
                None => format!("<code>{}</code>", escape(&count.role)),
            };
            let _ = write!(
                html,
                "<tr><td>{name}</td><td>{}</td>",
                escape(&count.source.document)
            );
            if count.stated {
                let _ = write!(
                    html,
                    "<td class=\"number\">{}</td><td class=\"number\">{}</td><td class=\"number\">{}</td>",
                    count.objects, count.undecided, count.silent
                );
            } else {
                let _ = write!(html, "<td colspan=\"3\">{}</td>", say(labels::NOT_STATED));
            }
            html.push_str("</tr>\n");
        }
        html.push_str(END_TABLE);
    }

    /// A rule's heading, the target of the rules table's links: its name,
    /// where it has one, and its id.
    fn rule_heading(&self, html: &mut String, slot: Slot, rule: &str) {
        let locale = self.options.locale;
        let _ = write!(
            html,
            "<h3 id=\"{}\">{} ",
            anchor(slot.name(), &[rule]),
            labels::say(locale, labels::RULE),
        );
        let _ = match self.options.names.rule(rule, locale) {
            Some(name) => writeln!(
                html,
                "<bdi class=\"name\">{}</bdi> <code class=\"muted\">{}</code></h3>",
                escape(name),
                escape(rule)
            ),
            None => writeln!(html, "<code>{}</code></h3>", escape(rule)),
        };
    }

    /// A rule in a table's cell: its name, where it has one, over its id.
    fn rule(&self, rule: &str) -> String {
        match self.options.names.rule(rule, self.options.locale) {
            Some(name) => format!(
                "<bdi class=\"name\">{}</bdi><br><code class=\"muted\">{}</code>",
                escape(name),
                escape(rule)
            ),
            None => format!("<code>{}</code>", escape(rule)),
        }
    }

    /// The scope, headed by the kind, name and alias of its object when it
    /// names one.
    fn subject(&self, scope: &Scope) -> String {
        let id = escape(&scope.to_string());
        let object = scope
            .object()
            .and_then(|id| self.report.object(self.project, id));
        let name = scope
            .object()
            .and_then(|id| self.options.names.object(id))
            .map(|name| format!("<bdi class=\"name\">{}</bdi>", escape(name)));
        let Some(object) = object else {
            return match name {
                Some(name) => format!("{name}<br><code class=\"muted\">{id}</code>"),
                None => format!("<code>{id}</code>"),
            };
        };
        let mut html = format!("<span class=\"kind\">{}</span>", escape(&object.kind));
        if let Some(name) = name {
            let _ = write!(html, " {name}");
        }
        if let Some(alias) = self
            .options
            .external_id_scheme
            .as_deref()
            .and_then(|scheme| object.external_id(scheme))
        {
            let _ = write!(html, " <code>{}</code>", escape(alias));
        }
        let _ = write!(html, "<br><code class=\"muted\">{id}</code>");
        html
    }

    fn object(&self, id: &ObjectId) -> String {
        self.subject(&Scope::Object(id.clone()))
    }

    fn findings(&self, html: &mut String) {
        let findings = self.report.findings();
        open_section(
            html,
            Slot::Findings,
            labels::say(self.options.locale, labels::FINDINGS),
        );
        if findings.is_empty() {
            empty(html, labels::say(self.options.locale, labels::NO_FINDING));
        }
        // A column no finding fills is left out, so the others get its room.
        let located = findings.iter().any(|finding| finding.location.is_some());
        let decided = findings.iter().any(|finding| finding.decision.is_some());
        let mut columns = vec![
            (
                labels::say(self.options.locale, labels::NUMBER),
                "col-number",
            ),
            (
                labels::say(self.options.locale, labels::SEVERITY),
                "col-severity",
            ),
            (
                labels::say(self.options.locale, labels::OBJECT),
                "col-object",
            ),
            (labels::say(self.options.locale, labels::FINDING), ""),
        ];
        if located {
            columns.push((
                labels::say(self.options.locale, labels::LOCATION),
                "col-location",
            ));
        }
        if decided {
            columns.push((
                labels::say(self.options.locale, labels::DECISION),
                "col-decision",
            ));
        }
        for (rule, findings) in by_rule(findings, |finding| finding.rule_id.to_string()) {
            self.rule_heading(html, Slot::Findings, &rule);
            html.push_str("<table class=\"fixed\">\n");
            header(html, &columns);
            for (number, finding) in findings {
                let severity =
                    labels::say(self.options.locale, labels::severity(&finding.severity));
                let _ = write!(
                    html,
                    "<tr><td>{number}</td><td class=\"severity-{severity}\">{severity}</td><td>{}</td><td>",
                    self.subject(&finding.scope),
                );
                self.finding(html, finding);
                html.push_str("</td>");
                if located {
                    let _ = write!(
                        html,
                        "<td>{}</td>",
                        location(self.options.locale, finding.location.as_ref())
                    );
                }
                if decided {
                    let _ = write!(
                        html,
                        "<td class=\"decision\">{}</td>",
                        decision(self.options.locale, finding.decision.as_ref())
                    );
                }
                html.push_str("</tr>\n");
            }
            html.push_str(END_TABLE);
        }
        html.push_str(END_SECTION);
    }

    /// What a finding says: its categories, message and deciding path, then
    /// the related objects, the evidence and its id.
    fn finding(&self, html: &mut String, finding: &Finding) {
        if !finding.categories.is_empty() {
            let _ = write!(
                html,
                "<span class=\"muted\">{}</span><br>",
                escape(&finding.categories.join(" / "))
            );
        }
        html.push_str(&escape(finding.shown_message()));
        html.push_str(&explanation(
            finding.explanation.as_ref(),
            self.options.locale,
        ));
        if !finding.related.is_empty() {
            let _ = write!(
                html,
                "<p class=\"note\">{}:",
                labels::say(self.options.locale, labels::RELATED)
            );
            for id in finding.related.iter().take(self.options.cited) {
                let _ = write!(html, "<br>{}", self.object(id));
            }
            let more = finding.related.len().saturating_sub(self.options.cited);
            if more > 0 {
                let _ = write!(html, "<br>{}", labels::more(self.options.locale, more, 0));
            }
            html.push_str("</p>");
        }
        evidence(
            self.options.locale,
            html,
            &finding.evidence,
            &finding.scope,
            self.options.cited,
        );
        if let Some(id) = &finding.id {
            let _ = write!(
                html,
                "<p class=\"note\">{}: <code>{id}</code></p>",
                labels::say(self.options.locale, labels::FINDING_ID)
            );
        }
    }

    fn not_evaluated(&self, html: &mut String) {
        let outcomes = self.report.not_evaluated();
        let not_run = &self.options.not_run;
        open_section(
            html,
            Slot::NotEvaluated,
            labels::say(self.options.locale, labels::NOT_EVALUATED),
        );
        if !not_run.is_empty() {
            let _ = writeln!(
                html,
                "<h3>{}</h3>",
                labels::say(self.options.locale, labels::NOT_RUN)
            );
            legend(
                html,
                labels::say(self.options.locale, labels::NOT_RUN_LEGEND),
            );
            html.push_str("<table>\n");
            header(
                html,
                &[
                    (labels::say(self.options.locale, labels::PART), ""),
                    (labels::say(self.options.locale, labels::REASON), ""),
                ],
            );
            for part in not_run {
                let reasons: Vec<String> =
                    part.reasons.iter().map(|reason| escape(reason)).collect();
                let _ = writeln!(
                    html,
                    "<tr><td>{}</td><td>{}</td></tr>",
                    escape(&part.name),
                    reasons.join("<br>")
                );
            }
            html.push_str(END_TABLE);
        }
        if outcomes.is_empty() {
            // Said only when it is true of the whole check.
            if not_run.is_empty() {
                empty(
                    html,
                    labels::say(self.options.locale, labels::ALL_EVALUATED),
                );
            }
        } else {
            legend(
                html,
                labels::say(self.options.locale, labels::NOT_EVALUATED_LEGEND),
            );
            self.causes(html);
            self.outcomes(html);
        }
        self.superseded(html);
        html.push_str(END_SECTION);
    }

    /// The causes of the outcomes not evaluated, and what each leaves open.
    fn causes(&self, html: &mut String) {
        let say = |label| labels::say(self.options.locale, label);
        let causes = accounted(self.report, &self.options.causes);
        let known = causes.iter().any(|cause| cause.model_data > 0);
        let _ = writeln!(html, "<h3>{}</h3>", say(labels::BY_CAUSE));
        legend(html, say(labels::BY_CAUSE_LEGEND));
        if known {
            legend(html, say(labels::MODEL_DATA_LEGEND));
        }
        html.push_str("<table class=\"fixed causes\">\n");
        let mut columns = vec![
            (say(labels::CAUSE), ""),
            (say(labels::OUTCOMES), "number col-reason"),
            (say(labels::OBJECTS), "number col-severity"),
            (say(labels::RULES), "col-object"),
        ];
        if known {
            columns.push((say(labels::MODEL_DATA), "col-reason"));
        }
        header(html, &columns);
        for cause in &causes {
            let rules: Vec<String> = cause
                .rules
                .iter()
                .map(
                    |rule| match self.options.names.rule(rule, self.options.locale) {
                        Some(name) => format!(
                            "<bdi class=\"name\">{}</bdi> <code class=\"muted\">{}</code>",
                            escape(name),
                            escape(rule)
                        ),
                        None => format!("<code>{}</code>", escape(rule)),
                    },
                )
                .collect();
            let _ = write!(
                html,
                "<tr><td>{}</td><td class=\"number\">{}</td><td class=\"number\">{}</td><td>{}</td>",
                escape(&cause.text),
                cause.outcomes,
                cause.objects,
                rules.join(", "),
            );
            if known {
                let answer =
                    labels::model_data(self.options.locale, cause.model_data, cause.outcomes);
                let _ = write!(html, "<td>{answer}</td>");
            }
            html.push_str("</tr>\n");
        }
        html.push_str(END_TABLE);
    }

    /// Every outcome not evaluated, by rule, as [`Options::not_evaluated`]
    /// says.
    fn outcomes(&self, html: &mut String) {
        let outcomes = self.report.not_evaluated();
        match self.options.not_evaluated {
            OutcomeList::Full => {}
            OutcomeList::Folded => {
                let _ = writeln!(
                    html,
                    "<details>\n<summary>{}</summary>",
                    labels::folded(self.options.locale, outcomes.len())
                );
            }
            OutcomeList::LeftOut => {
                let _ = writeln!(
                    html,
                    "<p class=\"left-out\">{}</p>",
                    labels::left_out(self.options.locale, outcomes.len())
                );
                return;
            }
        }
        let located = outcomes.iter().any(|outcome| outcome.location.is_some());
        let mut columns = vec![
            (
                labels::say(self.options.locale, labels::NUMBER),
                "col-number",
            ),
            (
                labels::say(self.options.locale, labels::REASON),
                "col-reason",
            ),
            (
                labels::say(self.options.locale, labels::OBJECT),
                "col-object",
            ),
            (labels::say(self.options.locale, labels::MESSAGE), ""),
        ];
        if located {
            columns.push((
                labels::say(self.options.locale, labels::LOCATION),
                "col-location",
            ));
        }
        for (rule, outcomes) in by_rule(outcomes, |outcome: &NotEvaluated| {
            outcome.rule_id.to_string()
        }) {
            self.rule_heading(html, Slot::NotEvaluated, &rule);
            html.push_str("<table class=\"fixed\">\n");
            header(html, &columns);
            for (number, outcome) in outcomes {
                let _ = write!(
                    html,
                    "<tr><td>{number}</td><td class=\"reason\">{}</td><td>{}</td><td>{}{}</td>",
                    labels::say(self.options.locale, labels::reason(&outcome.reason)),
                    self.subject(&outcome.scope),
                    escape(outcome.shown_message()),
                    explanation(outcome.explanation.as_ref(), self.options.locale),
                );
                if located {
                    let _ = write!(
                        html,
                        "<td>{}</td>",
                        location(self.options.locale, outcome.location.as_ref())
                    );
                }
                html.push_str("</tr>\n");
            }
            html.push_str(END_TABLE);
        }
        if self.options.not_evaluated == OutcomeList::Folded {
            html.push_str("</details>\n");
        }
    }

    /// The objects not evaluated on their own, with the one evaluated in
    /// each one's place.
    fn superseded(&self, html: &mut String) {
        let superseded = self.report.superseded();
        if superseded.is_empty() {
            return;
        }
        let _ = writeln!(
            html,
            "<h3>{}</h3>",
            labels::say(self.options.locale, labels::SUPERSEDED)
        );
        legend(
            html,
            labels::say(self.options.locale, labels::SUPERSEDED_LEGEND),
        );
        html.push_str("<table class=\"fixed\">\n");
        header(
            html,
            &[
                (labels::say(self.options.locale, labels::OBJECT), ""),
                (labels::say(self.options.locale, labels::SUPERSEDED_BY), ""),
                (labels::say(self.options.locale, labels::REASON), ""),
            ],
        );
        for entry in superseded {
            let _ = writeln!(
                html,
                "<tr><td>{}</td><td>{}</td><td>{}</td></tr>",
                self.object(&entry.object),
                self.object(&entry.by),
                escape(&entry.reason.text),
            );
        }
        html.push_str(END_TABLE);
    }

    fn stale_decisions(&self, html: &mut String) {
        open_section(
            html,
            Slot::StaleDecisions,
            labels::say(self.options.locale, labels::STALE_DECISIONS),
        );
        let stale = self.report.stale_decisions();
        if stale.is_empty() {
            empty(html, labels::say(self.options.locale, labels::NO_STALE));
            html.push_str(END_SECTION);
            return;
        }
        html.push_str("<table>\n");
        header(
            html,
            &[
                (labels::say(self.options.locale, labels::FINDING), ""),
                (labels::say(self.options.locale, labels::DECISION), ""),
                (labels::say(self.options.locale, labels::DECIDED_BY), ""),
                (labels::say(self.options.locale, labels::DECIDED_AT), ""),
            ],
        );
        for decision in stale {
            let _ = writeln!(
                html,
                "<tr><td><code>{}</code></td><td>{}</td><td>{}</td><td>{}</td></tr>",
                decision.finding,
                decision.status.as_str(),
                escape(&decision.author),
                decision.date,
            );
        }
        html.push_str(END_TABLE);
        html.push_str(END_SECTION);
    }

    fn tables(&self, html: &mut String) {
        open_section(
            html,
            Slot::Tables,
            labels::say(self.options.locale, labels::TABLES),
        );
        if self.report.tables().is_empty() {
            empty(html, labels::say(self.options.locale, labels::NO_TABLE));
        } else {
            legend(
                html,
                labels::say(self.options.locale, labels::TABLES_LEGEND),
            );
        }
        for table in self.report.tables() {
            self.table(html, table);
        }
        html.push_str(END_SECTION);
    }

    fn table(&self, html: &mut String, table: &ReportTable) {
        let rule = table.rule_id().to_string();
        let name = self.options.names.rule(&rule, self.options.locale);
        let _ = writeln!(
            html,
            "<h3 id=\"{}\">{}<code{}>{}</code> · {}</h3>",
            anchor("table", &[&rule, table.name()]),
            name.map(|name| format!("<bdi class=\"name\">{}</bdi> ", escape(name)))
                .unwrap_or_default(),
            if name.is_some() {
                " class=\"muted\""
            } else {
                ""
            },
            escape(&rule),
            escape(table.name()),
        );
        let _ = write!(
            html,
            "<div class=\"wide\">\n<table>\n<thead><tr><th scope=\"col\">{}</th>",
            labels::say(self.options.locale, labels::SCOPE)
        );
        for group in table.group_by() {
            let _ = write!(html, "<th scope=\"col\">{}</th>", escape(group));
        }
        for column in table.columns() {
            let unit = column
                .unit_symbol()
                .map(|unit| format!(" [{}]", escape(&unit)))
                .unwrap_or_default();
            let class = if column.kind == ReportColumnKind::Text {
                ""
            } else {
                " class=\"number\""
            };
            let _ = write!(
                html,
                "<th scope=\"col\"{class}>{}{unit}</th>",
                escape(&column.id)
            );
        }
        html.push_str("</tr></thead>\n<tbody>\n");
        for row in table.rows() {
            let _ = write!(html, "<tr><td>{}</td>", self.subject(row.scope()));
            for group in row.group() {
                let _ = write!(html, "<td>{}</td>", escape(group));
            }
            for value in row.values() {
                html.push_str(&cell(self.options.locale, value));
            }
            html.push_str("</tr>\n");
        }
        html.push_str(END_TABLE);
        html.push_str("</div>\n");
    }
}

/// Where the evidence lies and whether it is exact, `limit` pieces of it; its
/// source is named when it is not the subject's own.
fn evidence(locale: Locale, html: &mut String, evidence: &[Evidence], scope: &Scope, limit: usize) {
    if evidence.is_empty() {
        return;
    }
    let subject = scope.source();
    let listed = listed_evidence(evidence, scope, limit);
    let inexact =
        |entries: &mut dyn Iterator<Item = &Evidence>| entries.filter(|entry| !entry.exact).count();
    let more = evidence.len() - listed.len();
    let more_inexact = inexact(&mut evidence.iter()) - inexact(&mut listed.iter().copied());
    let _ = write!(
        html,
        "<p class=\"note\">{}:",
        labels::say(locale, labels::EVIDENCE)
    );
    for entry in listed {
        html.push_str("<br>");
        if subject != Some(&entry.source) {
            let _ = write!(html, "<code>{}</code> ", escape(&entry.source.to_string()));
        }
        let exactness = if entry.exact {
            labels::say(locale, labels::EXACT)
        } else {
            labels::say(locale, labels::INEXACT)
        };
        let _ = write!(
            html,
            "<code>{}</code> ({exactness})",
            escape(&entry.locator)
        );
    }
    if more > 0 {
        let _ = write!(html, "<br>{}", labels::more(locale, more, more_inexact));
    }
    html.push_str("</p>");
}

/// One table cell: an exact number, an interval as both its bounds, text,
/// or `not evaluated`.
fn cell(locale: Locale, value: &ReportValue) -> String {
    match value {
        ReportValue::Exact { value } => {
            format!("<td class=\"number exact\">{}</td>", number(*value))
        }
        ReportValue::Interval { lower, upper } => format!(
            "<td class=\"number bounded\">{} – {}</td>",
            number(*lower),
            number(*upper)
        ),
        ReportValue::Text { value } => format!("<td>{}</td>", escape(value)),
        ReportValue::Unknown => format!(
            "<td class=\"unknown\">{}</td>",
            labels::say(locale, labels::UNKNOWN)
        ),
    }
}

/// Storeys and spaces, each by name else by id, and why the location is
/// incomplete.
fn location(locale: Locale, location: Option<&Location>) -> String {
    let Some(location) = location else {
        return String::new();
    };
    let mut lines = Vec::new();
    for (label, places) in [
        (labels::say(locale, labels::STOREY), &location.storeys),
        (labels::say(locale, labels::SPACE), &location.spaces),
    ] {
        for place in places {
            let name = place.name.clone().unwrap_or_else(|| place.id.to_string());
            lines.push(format!("{label}: {}", escape(&name)));
        }
    }
    if let Some(unresolved) = &location.unresolved {
        lines.push(format!(
            "<span class=\"muted\">{}: {}</span>",
            labels::say(locale, labels::UNRESOLVED),
            escape(unresolved)
        ));
    }
    lines.join("<br>")
}

/// A finding's decision: status, by whom and when, assignment, and its
/// thread.
fn decision(locale: Locale, decision: Option<&FindingDecision>) -> String {
    let Some(decision) = decision else {
        return format!(
            "<span class=\"muted\">{}</span>",
            labels::say(locale, labels::UNDECIDED)
        );
    };
    let mut html = format!(
        "<p>{}</p>",
        labels::decided(
            locale,
            decision.status,
            &escape(&decision.author),
            &decision.date.to_string()
        )
    );
    if decision.evidence == EvidenceCheck::Changed {
        let _ = write!(
            html,
            "<p class=\"changed\">{}</p>",
            labels::say(locale, labels::CHANGED)
        );
    }
    let mut facts = Vec::new();
    if let Some(assignee) = &decision.assigned_to {
        facts.push(labels::assigned_to(locale, &escape(assignee)));
    }
    if let Some(due) = &decision.due_date {
        facts.push(labels::due(locale, &due.to_string()));
    }
    if let Some(priority) = &decision.priority {
        facts.push(labels::priority(locale, &escape(priority)));
    }
    if !decision.labels.is_empty() {
        facts.push(labels::labelled(
            locale,
            &escape(&decision.labels.join(", ")),
        ));
    }
    if !facts.is_empty() {
        let _ = write!(html, "<p class=\"muted\">{}</p>", facts.join("; "));
    }
    for comment in &decision.comments {
        let _ = write!(
            html,
            "<p>{} ({}): {}</p>",
            escape(&comment.author),
            comment.date,
            escape(&comment.text)
        );
    }
    html
}

/// The deciding path of an expression rule's explanation, as a list under
/// the message, with the members that decided a step under it; nothing for
/// any other rule.
fn explanation(explanation: Option<&axioval_ir::Explanation>, locale: Locale) -> String {
    let Some(explanation) = explanation else {
        return String::new();
    };
    let mut html = String::from("<ol class=\"why\">");
    for step in explanation.deciding() {
        let _ = write!(html, "<li>{}", escape(&step.shown()));
        for (index, line) in step
            .members
            .iter()
            .flat_map(|members| members.lines(locale))
            .enumerate()
        {
            let open = if index == 0 { "<ul>" } else { "" };
            let _ = write!(html, "{open}<li>{}</li>", escape(&line));
        }
        if step
            .members
            .as_ref()
            .is_some_and(|members| !members.members.is_empty())
        {
            html.push_str("</ul>");
        }
        html.push_str("</li>");
    }
    html.push_str("</ol>");
    html
}
