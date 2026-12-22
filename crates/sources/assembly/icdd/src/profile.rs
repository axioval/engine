//! The `icdd` export profile: rule packages, or a report, as a container.

use axioval_export::{ExportOutcome, ExportProfile, Loss};
use axioval_ir::contract::RuleFolder;
use axioval_ir::{DefinitionPackage, Report, RuleSetPackage};
use serde::Serialize;

use crate::container::{Container, ContainerDocument, Link, LinkElement, Linkset};
use crate::report::RESULT_FILE;

/// Writes rule packages as a container: the ruleset and every definition
/// package as their normalized JSON, whole, so nothing is refused or
/// degraded, and a linkset from the ruleset to its definitions.
#[derive(Clone, Debug)]
pub struct IcddProfile {
    /// Who publishes the container. The standard requires it.
    pub publisher: String,
    /// The container's creation date, an `xsd:dateTime`. `None` states
    /// none.
    pub created: Option<String>,
}

impl IcddProfile {
    /// A profile whose containers are published by `publisher`, undated.
    #[must_use]
    pub fn new(publisher: impl Into<String>) -> Self {
        Self {
            publisher: publisher.into(),
            created: None,
        }
    }

    fn write(&self, mut container: Container) -> Result<Vec<u8>, String> {
        container.publisher = Some(self.publisher.clone());
        container.created.clone_from(&self.created);
        container.to_bytes().map_err(|error| error.to_string())
    }
}

/// `text` as one segment of a file name: every character a path or an
/// archive could misread, and a leading or trailing dot, as `_`.
#[must_use]
pub fn file_name(text: &str) -> String {
    let mut name: String = text
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
                '_'
            } else {
                c
            }
        })
        .collect();
    if name.starts_with('.') {
        name.replace_range(..1, "_");
    }
    if name.ends_with('.') || name.ends_with(' ') {
        name.pop();
        name.push('_');
    }
    if name.is_empty() {
        name.push('_');
    }
    name
}

/// A rule package as the JSON document `rules/<id>.<kind>.json`.
///
/// # Errors
///
/// When the package cannot be written as JSON.
pub fn package_document(
    id: &str,
    kind: &str,
    package: &impl Serialize,
) -> Result<ContainerDocument, serde_json::Error> {
    let mut json = serde_json::to_vec_pretty(package)?;
    json.push(b'\n');
    let filename = format!("rules/{}.{kind}.json", file_name(id));
    Ok(ContainerDocument::internal(filename, "json", "application/json", json).named(id))
}

/// The ids of a folder's rules, then of its subfolders'.
fn rule_ids(folder: &RuleFolder, ids: &mut Vec<String>) {
    ids.extend(folder.rules.iter().map(|rule| rule.id.clone()));
    for folder in &folder.folders {
        rule_ids(folder, ids);
    }
}

impl ExportProfile for IcddProfile {
    fn id(&self) -> &'static str {
        "icdd"
    }

    fn format(&self) -> &'static str {
        "ICDD"
    }

    fn export(&self, definitions: &[DefinitionPackage], ruleset: &RuleSetPackage) -> ExportOutcome {
        let mut rules = Vec::new();
        rule_ids(&ruleset.root, &mut rules);
        let written = package_document(&ruleset.package.id, "ruleset", ruleset)
            .and_then(|document| {
                let mut documents = vec![document];
                for package in definitions {
                    let document = package_document(&package.package.id, "definitions", package)?;
                    documents.push(document);
                }
                Ok(documents)
            })
            .map_err(|error| error.to_string())
            .and_then(|documents| {
                let count = documents.len();
                let to: Vec<LinkElement> = (1..count).map(LinkElement::document).collect();
                let linksets = if to.is_empty() {
                    Vec::new()
                } else {
                    vec![Linkset {
                        filename: "ruleset-definitions.rdf".into(),
                        links: vec![Link::directed(LinkElement::document(0), to)],
                    }]
                };
                let bytes = self.write(Container {
                    description: Some("A ruleset and the definition packages it uses.".into()),
                    documents,
                    linksets,
                    ..Container::default()
                })?;
                Ok((bytes, count))
            });
        match written {
            Ok((bytes, count)) => ExportOutcome {
                artifact: Some(bytes),
                exported: rules,
                losses: Vec::new(),
                contents: Some(format!("{count} document(s)")),
            },
            Err(error) => ExportOutcome {
                losses: rules
                    .into_iter()
                    .map(|rule| Loss::refused(rule, error.clone()))
                    .collect(),
                ..ExportOutcome::default()
            },
        }
    }

    /// The report alone, whole. A report states no `GlobalId`s, so its
    /// findings are not linked to a model's objects, which is a degraded
    /// loss; [`export`](crate::export) links them.
    fn export_report(&self, report: &Report) -> ExportOutcome {
        let written = serde_json::to_vec_pretty(report)
            .map_err(|error| error.to_string())
            .and_then(|mut json| {
                json.push(b'\n');
                let document =
                    ContainerDocument::internal(RESULT_FILE, "json", "application/json", json);
                self.write(Container {
                    description: Some("The report of a model check.".into()),
                    documents: vec![document],
                    ..Container::default()
                })
            });
        match written {
            Ok(bytes) => ExportOutcome {
                artifact: Some(bytes),
                losses: vec![Loss::degraded(
                    "report/findings",
                    "the report states no GlobalIds, so no finding is linked to a model",
                )],
                contents: Some("1 document(s)".into()),
                ..ExportOutcome::default()
            },
            Err(error) => ExportOutcome {
                losses: vec![Loss::refused("report", error)],
                ..ExportOutcome::default()
            },
        }
    }
}
