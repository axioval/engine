//! Every word the sink writes itself, in one place.
//!
//! English, and in German through [`say`] and the `locale` each sentence
//! takes. Text of the report (messages, names, reasons in a message) is
//! never here: it is copied as the report states it.

use crate::InputRole;
use axioval_ir::wording::Locale;
use axioval_ir::{DecisionStatus, NotEvaluatedReason, RuleStatus, Severity};

pub const SUMMARY: &str = "Summary";
pub const RULES: &str = "Rules";
pub const CATEGORIES: &str = "Categories";
pub const FINDINGS: &str = "Findings";
pub const NOT_EVALUATED: &str = "Not evaluated";
pub const STALE_DECISIONS: &str = "Stale decisions";
pub const TABLES: &str = "Tables";
pub const NOT_RUN: &str = "Not run";
pub const SUPERSEDED: &str = "Superseded objects";

pub const SOURCES: &str = "Sources";
pub const NONE: &str = "none";
pub const RULE: &str = "Rule";
pub const STATUS: &str = "Status";
pub const CHECKED: &str = "Checked";
pub const CATEGORY: &str = "Category";
pub const NUMBER: &str = "No.";
pub const SEVERITY: &str = "Severity";
pub const OBJECT: &str = "Object";
pub const FINDING: &str = "Finding";
pub const LOCATION: &str = "Location";
pub const DECISION: &str = "Decision";
pub const REASON: &str = "Reason";
pub const MESSAGE: &str = "Message";
pub const SCOPE: &str = "Scope";
pub const DECIDED_BY: &str = "By";
pub const DECIDED_AT: &str = "At";
pub const SUPERSEDED_BY: &str = "Evaluated in its place";
pub const PART: &str = "Part of the check";

pub const ERRORS: &str = "Errors";
pub const WARNINGS: &str = "Warnings";
pub const INFORMATION: &str = "Information";
pub const RULES_LISTED: &str = "Rules with outcomes or tables";
pub const REPORT_TABLES: &str = "Report tables";
pub const ACCEPTED: &str = "Findings accepted";
pub const REJECTED: &str = "Findings rejected";
pub const UNDECIDED_FINDINGS: &str = "Findings open or undecided";

pub const RELATED: &str = "Related";
pub const EVIDENCE: &str = "Evidence";
pub const EXACT: &str = "exact";
pub const INEXACT: &str = "not exact";
pub const FINDING_ID: &str = "Id";
pub const STOREY: &str = "Storey";
pub const SPACE: &str = "Space";
pub const UNRESOLVED: &str = "unresolved";
pub const UNDECIDED: &str = "undecided";
pub const CHANGED: &str = "changed since the decision";
pub const UNKNOWN: &str = "not evaluated";
pub const REPORTED_TABLE: &str = "reported a table";
pub const VERSION: &str = "version";

pub const NO_RULE: &str = "No rule reported an outcome or a table.";
pub const NO_CATEGORY: &str = "No finding is categorised.";
pub const NO_FINDING: &str = "No finding.";
pub const ALL_EVALUATED: &str = "Every outcome was evaluated.";
pub const NO_STALE: &str = "Every decision carried over names a finding of this run.";
pub const NO_TABLE: &str = "No rule reported a table.";
pub const RULES_LEGEND: &str = "This run recorded no rule statuses: a rule that reported nothing is not listed, and this report does not say whether it checked anything.";
pub const NOT_EVALUATED_LEGEND: &str = "These were neither passed nor found: the run did not decide them, and the model has not passed them.";
pub const BY_CAUSE: &str = "By cause";
pub const BY_CAUSE_LEGEND: &str = "Every outcome counts under one cause: the innermost reason its message gives, whichever rule and object it left open. … stands for an object or a number that differs.";
pub const MODEL_DATA_LEGEND: &str = "What is marked as model data is a fact about the model as it was written, for its author to put right.";
pub const CAUSE: &str = "Cause";
pub const ROLES: &str = "Roles";
pub const ROLES_LEGEND: &str = "What the mappings recognised for each role the rules name. A rule checks nothing where its role found no object.";
pub const ROLE: &str = "Role";
pub const MODEL: &str = "Model";
pub const UNDECIDED_OBJECTS: &str = "Cannot be told";
/// Objects that do not have a role only because the model does not say.
pub const SILENT_OBJECTS: &str = "Model does not say";
pub const NOT_STATED: &str = "no mapping states it";
pub const OUTCOMES: &str = "Outcomes";
pub const OBJECTS: &str = "Objects";
pub const MODEL_DATA: &str = "Model data";
pub const YES: &str = "yes";
pub const NOT_RUN_LEGEND: &str =
    "These parts of the check did not run at all, so nothing in this report speaks for them.";
pub const SUPERSEDED_LEGEND: &str = "These objects were not evaluated on their own: each was declared superseded by the object evaluated in its place.";
pub const TABLES_LEGEND: &str = "A shaded value <em>a – b</em> is known only to lie between its bounds; <em>not evaluated</em> was not measured, and the rule's not-evaluated outcomes say why.";

/// Whether a cause's `outcomes` are open for the model data: all, some or,
/// as far as is known, none.
pub fn model_data(locale: Locale, known: usize, outcomes: usize) -> String {
    match (locale, known) {
        (_, 0) => String::new(),
        (_, _) if known == outcomes => say(locale, YES).to_owned(),
        (Locale::En, _) => format!("{known} of {outcomes}"),
        (Locale::De, _) => format!("{known} von {outcomes}"),
    }
}

/// How many cited objects or pieces of evidence are not listed, and how many
/// of them are not exact.
pub fn more(locale: Locale, more: usize, inexact: usize) -> String {
    match (locale, inexact) {
        (Locale::En, 0) => format!("and {more} more"),
        (Locale::En, _) => format!("and {more} more, {inexact} of them not exact"),
        (Locale::De, 0) => format!("und {more} weitere"),
        (Locale::De, _) => format!("und {more} weitere, davon {inexact} nicht exakt"),
    }
}

/// The heading a folded list of outcomes shows.
pub fn folded(locale: Locale, outcomes: usize) -> String {
    match locale {
        Locale::En => format!("All {outcomes} outcome(s) by rule"),
        Locale::De => format!("Alle Ergebnisse nach Regel ({outcomes})"),
    }
}

/// What stands in place of a list of outcomes left out.
pub fn left_out(locale: Locale, outcomes: usize) -> String {
    match locale {
        Locale::En => format!(
            "The list of the {outcomes} outcome(s) not evaluated is left out of this report. \
             They are counted above by cause: the check was incomplete."
        ),
        Locale::De => format!(
            "Die Liste der nicht ausgewerteten Ergebnisse ({outcomes}) ist in diesem Bericht \
             weggelassen. Sie sind oben nach Ursache gezählt: Die Prüfung war unvollständig."
        ),
    }
}

/// The overall status: findings fail the run, anything open leaves it
/// incomplete, and both are always counted together.
pub fn status(locale: Locale, findings: usize, open: usize, not_run: usize) -> String {
    let german = locale == Locale::De;
    let mut left = Vec::new();
    if open > 0 {
        left.push(if german {
            format!(
                "{open} {} nicht ausgewertet",
                plural(open, "Ergebnis", "Ergebnisse")
            )
        } else {
            format!("{open} outcome(s) not evaluated")
        });
    }
    if not_run > 0 {
        left.push(if german {
            format!(
                "{not_run} {} der Prüfung nicht ausgeführt",
                plural(not_run, "Teil", "Teile")
            )
        } else {
            format!("{not_run} part(s) of the check not run")
        });
    }
    let left = (!left.is_empty()).then(|| left.join(if german { " und " } else { " and " }));
    let found = if german {
        format!("{findings} {}", plural(findings, "Befund", "Befunde"))
    } else {
        format!("{findings} finding(s)")
    };
    match (findings, left, german) {
        (0, None, false) => "Passed: everything was evaluated and nothing was found".to_owned(),
        (0, None, true) => "Bestanden: alles ausgewertet, kein Befund".to_owned(),
        (0, Some(left), false) => format!("Incomplete: nothing found, but {left}"),
        (0, Some(left), true) => format!("Unvollständig: kein Befund, aber {left}"),
        (_, None, false) => format!("Not passed: {found}"),
        (_, None, true) => format!("Nicht bestanden: {found}"),
        (_, Some(left), false) => format!("Not passed: {found}, and {left}"),
        (_, Some(left), true) => format!("Nicht bestanden: {found}, und {left}"),
    }
}

fn plural(count: usize, one: &'static str, other: &'static str) -> &'static str {
    if count == 1 { one } else { other }
}

/// What a passed run's rules did not check, beside the status.
pub fn vacuous(locale: Locale, skipped: usize, nothing_selected: usize) -> Option<String> {
    let mut parts = Vec::new();
    if skipped > 0 {
        parts.push(match locale {
            Locale::En => format!("{skipped} rule(s) were skipped"),
            Locale::De => format!(
                "{skipped} {} übersprungen",
                plural(skipped, "Regel", "Regeln")
            ),
        });
    }
    if nothing_selected > 0 {
        parts.push(match locale {
            Locale::En => format!("{nothing_selected} rule(s) selected no object"),
            Locale::De => format!(
                "{nothing_selected} {} kein Objekt aus",
                plural(nothing_selected, "Regel wählte", "Regeln wählten")
            ),
        });
    }
    (!parts.is_empty()).then(|| format!("{}.", parts.join("; ")))
}

pub fn decided(locale: Locale, status: DecisionStatus, author: &str, date: &str) -> String {
    match locale {
        Locale::En => format!("<strong>{}</strong> by {author}, {date}", status.as_str()),
        Locale::De => {
            let status = match status {
                DecisionStatus::Open => "offen",
                DecisionStatus::Accepted => "akzeptiert",
                DecisionStatus::Rejected => "abgelehnt",
            };
            format!("<strong>{status}</strong> von {author}, {date}")
        }
    }
}

pub fn assigned_to(locale: Locale, name: &str) -> String {
    match locale {
        Locale::En => format!("assigned to {name}"),
        Locale::De => format!("zugewiesen an {name}"),
    }
}

pub fn due(locale: Locale, date: &str) -> String {
    match locale {
        Locale::En => format!("due {date}"),
        Locale::De => format!("fällig {date}"),
    }
}

pub fn priority(locale: Locale, priority: &str) -> String {
    match locale {
        Locale::En => format!("priority {priority}"),
        Locale::De => format!("Priorität {priority}"),
    }
}

pub fn labelled(locale: Locale, labels: &str) -> String {
    match locale {
        Locale::En => format!("labels {labels}"),
        Locale::De => format!("Kennzeichnungen {labels}"),
    }
}

pub fn severity(severity: &Severity) -> &'static str {
    match severity {
        Severity::Error => "error",
        Severity::Warning => "warning",
        Severity::Info => "info",
    }
}

pub fn reason(reason: &NotEvaluatedReason) -> &'static str {
    match reason {
        NotEvaluatedReason::MissingService => "missing service",
        NotEvaluatedReason::BackendUnavailable => "backend unavailable",
        NotEvaluatedReason::IncompleteEvidence => "incomplete evidence",
        NotEvaluatedReason::InvalidEvidence => "invalid evidence",
        NotEvaluatedReason::InvalidDeclaration => "invalid declaration",
        NotEvaluatedReason::ResourceLimit => "resource limit",
        NotEvaluatedReason::UnboundConcept => "unbound concept",
        NotEvaluatedReason::NotRecorded => "not recorded",
    }
}

pub fn rule_status(status: RuleStatus) -> &'static str {
    match status {
        RuleStatus::Passed => "passed",
        RuleStatus::Failed => "failed",
        RuleStatus::NotEvaluated => "not evaluated",
        RuleStatus::NothingSelected => "nothing selected",
        RuleStatus::Skipped => "skipped",
    }
}

pub fn input_role(role: InputRole) -> &'static str {
    match role {
        InputRole::Ruleset => "Rulesets",
        InputRole::Definitions => "Definition packages",
        InputRole::Mapping => "Mappings",
        InputRole::Requirements => "Requirements",
        InputRole::Catalogue => "Catalogue entries",
        InputRole::Measurement => "Supplied measurements",
        InputRole::Relation => "Relation pairs",
        InputRole::Zones => "Context zones",
        InputRole::Terrain => "Terrain",
        InputRole::PointCloud => "Point clouds",
    }
}

/// A label of this module in the report's language; one it does not know
/// stays as it is.
pub fn say(locale: Locale, label: &'static str) -> &'static str {
    match locale {
        Locale::En => label,
        Locale::De => GERMAN
            .iter()
            .find(|(english, _)| *english == label)
            .map_or(label, |(_, german)| german),
    }
}

const GERMAN: &[(&str, &str)] = &[
    ("By cause", "Nach Ursache"),
    (
        BY_CAUSE_LEGEND,
        "Jedes Ergebnis zählt unter einer Ursache: dem innersten Grund, den seine Meldung nennt, \
         gleich welche Regel und welches Objekt er offen ließ. … steht für ein Objekt oder eine \
         Zahl, in der sich die Meldungen unterscheiden.",
    ),
    (
        MODEL_DATA_LEGEND,
        "Was als Modelldaten gekennzeichnet ist, liegt am Modell, wie es geschrieben wurde, und \
         ist von seinem Verfasser zu beheben.",
    ),
    ("Cause", "Ursache"),
    ("Outcomes", "Ergebnisse"),
    ("Objects", "Objekte"),
    ("Model data", "Modelldaten"),
    ("yes", "ja"),
    ("Summary", "Zusammenfassung"),
    ("Rules", "Regeln"),
    ("Categories", "Kategorien"),
    ("Findings", "Befunde"),
    ("Not evaluated", "Nicht ausgewertet"),
    ("Stale decisions", "Veraltete Entscheidungen"),
    ("Tables", "Tabellen"),
    ("Not run", "Nicht ausgeführt"),
    ("Superseded objects", "Ersetzte Objekte"),
    ("Sources", "Quellen"),
    ("none", "keine"),
    ("Rule", "Regel"),
    ("Status", "Status"),
    ("Checked", "Geprüft"),
    ("Category", "Kategorie"),
    ("No.", "Nr."),
    ("Severity", "Schweregrad"),
    ("Object", "Objekt"),
    ("Finding", "Befund"),
    ("Location", "Ort"),
    ("Decision", "Entscheidung"),
    ("Reason", "Grund"),
    ("Message", "Meldung"),
    ("Scope", "Geltungsbereich"),
    ("By", "Von"),
    ("At", "Am"),
    ("Evaluated in its place", "Stattdessen ausgewertet"),
    ("Part of the check", "Teil der Prüfung"),
    ("Errors", "Fehler"),
    ("Warnings", "Warnungen"),
    ("Information", "Hinweise"),
    (
        "Rules with outcomes or tables",
        "Regeln mit Ergebnissen oder Tabellen",
    ),
    ("Report tables", "Berichtstabellen"),
    ("Findings accepted", "Befunde akzeptiert"),
    ("Findings rejected", "Befunde abgelehnt"),
    (
        "Findings open or undecided",
        "Befunde offen oder ohne Entscheidung",
    ),
    ("Related", "Weitere Objekte"),
    ("Evidence", "Nachweis"),
    ("exact", "exakt"),
    ("not exact", "nicht exakt"),
    ("Id", "Kennung"),
    ("Storey", "Geschoss"),
    ("Space", "Raum"),
    ("unresolved", "nicht bestimmt"),
    ("undecided", "ohne Entscheidung"),
    (
        "changed since the decision",
        "seit der Entscheidung geändert",
    ),
    ("not evaluated", "nicht ausgewertet"),
    ("reported a table", "Tabelle erstellt"),
    ("version", "Version"),
    (
        "No rule reported an outcome or a table.",
        "Keine Regel meldete ein Ergebnis oder eine Tabelle.",
    ),
    (
        "No finding is categorised.",
        "Kein Befund hat eine Kategorie.",
    ),
    ("No finding.", "Kein Befund."),
    (
        "Every outcome was evaluated.",
        "Alle Ergebnisse wurden ausgewertet.",
    ),
    (
        "Every decision carried over names a finding of this run.",
        "Jede übernommene Entscheidung gehört zu einem Befund dieses Laufs.",
    ),
    (
        "No rule reported a table.",
        "Keine Regel erstellte eine Tabelle.",
    ),
    (
        "This run recorded no rule statuses: a rule that reported nothing is not listed, and this report does not say whether it checked anything.",
        "Dieser Lauf hat keinen Regelstatus aufgezeichnet: Eine Regel ohne Meldung ist nicht aufgeführt, und dieser Bericht sagt nicht, ob sie etwas geprüft hat.",
    ),
    (
        "These were neither passed nor found: the run did not decide them, and the model has not passed them.",
        "Diese Prüfungen sind weder bestanden noch Befunde: Der Lauf hat sie nicht entschieden, und das Modell hat sie nicht bestanden.",
    ),
    (
        "These parts of the check did not run at all, so nothing in this report speaks for them.",
        "Diese Teile der Prüfung liefen gar nicht; dieser Bericht sagt nichts über sie aus.",
    ),
    (
        "These objects were not evaluated on their own: each was declared superseded by the object evaluated in its place.",
        "Diese Objekte wurden nicht für sich ausgewertet: Jedes wurde als ersetzt durch das stattdessen ausgewertete Objekt erklärt.",
    ),
    (
        "A shaded value <em>a – b</em> is known only to lie between its bounds; <em>not evaluated</em> was not measured, and the rule's not-evaluated outcomes say why.",
        "Ein schattierter Wert <em>a – b</em> liegt bekanntermaßen nur zwischen seinen Grenzen; <em>nicht ausgewertet</em> wurde nicht gemessen, den Grund nennen die nicht ausgewerteten Ergebnisse der Regel.",
    ),
    ("error", "Fehler"),
    ("warning", "Warnung"),
    ("info", "Hinweis"),
    ("missing service", "fehlender Dienst"),
    ("backend unavailable", "Rechenkern nicht verfügbar"),
    ("incomplete evidence", "unvollständiger Nachweis"),
    ("invalid evidence", "ungültiger Nachweis"),
    ("invalid declaration", "ungültige Deklaration"),
    ("resource limit", "Ressourcengrenze"),
    ("unbound concept", "nicht zugeordnetes Konzept"),
    ("not recorded", "nicht erfasst"),
    ("passed", "bestanden"),
    ("failed", "nicht bestanden"),
    ("nothing selected", "nichts ausgewählt"),
    ("skipped", "übersprungen"),
    ("Rulesets", "Regelwerke"),
    ("Definition packages", "Definitionspakete"),
    ("Mappings", "Zuordnungen"),
    (ROLES, "Rollen"),
    (
        ROLES_LEGEND,
        "Was die Zuordnungen für jede Rolle erkannt haben, die die Regeln nennen. Wo eine Rolle kein Objekt gefunden hat, prüft ihre Regel nichts.",
    ),
    (ROLE, "Rolle"),
    (MODEL, "Modell"),
    (UNDECIDED_OBJECTS, "Nicht zu entscheiden"),
    (SILENT_OBJECTS, "Modell sagt nichts"),
    (NOT_STATED, "keine Zuordnung gibt sie an"),
    ("Requirements", "Anforderungen"),
    ("Catalogue entries", "Katalogeinträge"),
    ("Supplied measurements", "Gelieferte Messungen"),
    ("Relation pairs", "Beziehungspaare"),
    ("Context zones", "Kontextzonen"),
    ("Terrain", "Gelände"),
    ("Point clouds", "Punktwolken"),
];

#[cfg(test)]
mod tests {
    use super::*;

    /// Every label of this module has a German one.
    #[test]
    fn every_label_is_translated() {
        let source = include_str!("labels.rs");
        let labels = source.split("const GERMAN").next().unwrap();
        let mut checked = 0;
        for line in labels.lines().map(str::trim) {
            let text = line
                .strip_prefix("pub const ")
                .and_then(|line| line.split_once(": &str = \""))
                .or_else(|| line.split_once("=> \""))
                .and_then(|(_, text)| text.split_once('"'));
            if let Some((text, _)) = text
                && !text.is_empty()
                && (line.starts_with("pub const ") || line.contains("::"))
                && !line.contains("Locale::")
                && !line.contains("DecisionStatus::")
            {
                checked += 1;
                assert!(GERMAN.iter().any(|(english, _)| *english == text), "{text}");
            }
        }
        assert!(checked > 70, "{checked}");
    }
}
