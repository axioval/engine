//! Every word the sink writes itself, in one place.
//!
//! English, as every sink's output is. Text of the report (messages, names,
//! reasons in a message) is never here: it is copied as the report states
//! it. A translation replaces this module and the template's `lang`, and
//! touches no rendering code.

use crate::InputRole;
use axioval_ir::{NotEvaluatedReason, RuleStatus, Severity};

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
pub const NOT_RUN_LEGEND: &str =
    "These parts of the check did not run at all, so nothing in this report speaks for them.";
pub const SUPERSEDED_LEGEND: &str = "These objects were not evaluated on their own: each was declared superseded by the object evaluated in its place.";
pub const TABLES_LEGEND: &str = "A shaded value <em>a – b</em> is known only to lie between its bounds; <em>not evaluated</em> was not measured, and the rule's not-evaluated outcomes say why.";

/// The overall status: findings fail the run, anything open leaves it
/// incomplete, and both are always counted together.
pub fn status(findings: usize, open: usize, not_run: usize) -> String {
    let mut left = Vec::new();
    if open > 0 {
        left.push(format!("{open} outcome(s) not evaluated"));
    }
    if not_run > 0 {
        left.push(format!("{not_run} part(s) of the check not run"));
    }
    match (findings, left.is_empty()) {
        (0, true) => "Passed: everything was evaluated and nothing was found".to_owned(),
        (0, false) => format!("Incomplete: nothing found, but {}", left.join(" and ")),
        (_, true) => format!("Not passed: {findings} finding(s)"),
        (_, false) => format!(
            "Not passed: {findings} finding(s), and {}",
            left.join(" and ")
        ),
    }
}

/// What a passed run's rules did not check, beside the status.
pub fn vacuous(skipped: usize, nothing_selected: usize) -> Option<String> {
    let mut parts = Vec::new();
    if skipped > 0 {
        parts.push(format!("{skipped} rule(s) were skipped"));
    }
    if nothing_selected > 0 {
        parts.push(format!("{nothing_selected} rule(s) selected no object"));
    }
    (!parts.is_empty()).then(|| format!("{}.", parts.join("; ")))
}

pub fn decided(status: &str, author: &str, date: &str) -> String {
    format!("<strong>{status}</strong> by {author}, {date}")
}

pub fn assigned_to(name: &str) -> String {
    format!("assigned to {name}")
}

pub fn due(date: &str) -> String {
    format!("due {date}")
}

pub fn priority(priority: &str) -> String {
    format!("priority {priority}")
}

pub fn labelled(labels: &str) -> String {
    format!("labels {labels}")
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
        InputRole::Requirements => "Requirements",
        InputRole::Catalogue => "Catalogue entries",
        InputRole::Relation => "Relation pairs",
        InputRole::Zones => "Context zones",
        InputRole::Terrain => "Terrain",
        InputRole::PointCloud => "Point clouds",
    }
}
