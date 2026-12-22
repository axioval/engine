//! The `axioval-binary` export profile.

use axioval_export::{ExportOutcome, ExportProfile, Loss};
use axioval_ir::contract::RuleFolder;
use axioval_ir::{DefinitionPackage, Report, ReportTable, RuleSetPackage};

use crate::{Contents, Error};

/// The profile's id.
pub const PROFILE_ID: &str = "axioval-binary";

/// Writes rule packages, a report or takeoff tables in this format, whole:
/// there is never a degraded loss, and a refused one only when nothing can
/// be written at all.
#[derive(Clone, Copy, Debug, Default)]
pub struct BinaryProfile;

/// The ids of a folder's rules, then of its subfolders'.
fn rule_ids(folder: &RuleFolder, ids: &mut Vec<String>) {
    ids.extend(folder.rules.iter().map(|rule| rule.id.clone()));
    for folder in &folder.folders {
        rule_ids(folder, ids);
    }
}

fn outcome(written: Result<Vec<u8>, Error>, items: Vec<String>, holds: String) -> ExportOutcome {
    match written {
        Ok(bytes) => ExportOutcome {
            artifact: Some(bytes),
            exported: items,
            losses: Vec::new(),
            contents: Some(holds),
        },
        Err(error) => ExportOutcome {
            losses: items
                .into_iter()
                .map(|item| Loss::refused(item, error.to_string()))
                .collect(),
            ..ExportOutcome::default()
        },
    }
}

impl ExportProfile for BinaryProfile {
    fn id(&self) -> &'static str {
        PROFILE_ID
    }

    fn format(&self) -> &'static str {
        "axioval binary"
    }

    fn export(&self, definitions: &[DefinitionPackage], ruleset: &RuleSetPackage) -> ExportOutcome {
        let mut rules = Vec::new();
        rule_ids(&ruleset.root, &mut rules);
        let contents = Contents {
            definitions: definitions.to_vec(),
            rulesets: vec![ruleset.clone()],
            ..Contents::default()
        };
        let holds = format!("{} package(s)", definitions.len() + 1);
        outcome(contents.to_bytes(), rules, holds)
    }

    fn export_report(&self, report: &Report) -> ExportOutcome {
        let contents = Contents {
            report: Some(report.clone()),
            ..Contents::default()
        };
        let mut outcome = outcome(
            contents.to_bytes(),
            vec!["report".into()],
            "1 report".into(),
        );
        // `exported` lists rules, and a report exports none.
        outcome.exported.clear();
        outcome
    }

    fn export_takeoff(&self, tables: &[ReportTable]) -> ExportOutcome {
        let contents = Contents {
            tables: Some(tables.to_vec()),
            ..Contents::default()
        };
        let holds = format!("{} table(s)", tables.len());
        let mut outcome = outcome(contents.to_bytes(), vec!["takeoff".into()], holds);
        outcome.exported.clear();
        outcome
    }
}
