//! `--icdd`: a result with the models, rule packages and issues it speaks
//! of as one ICDD container (ISO 21597-1); a result read back out of one;
//! and `axioval icdd read`.

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::path::{Path, PathBuf};

use axioval::icdd::{self, Container, ContainerDocument};
use axioval::ir::{DefinitionPackage, Project, Report, RuleSetPackage, SourceId};
use axioval::{bcf, citygml, cityjson, engine::QUALIFIED_RULE_SEPARATOR, ifc};
use clap::{Args, Subcommand};

/// The ontology files of the standard a container may hold copies of.
const ONTOLOGIES: [(&str, &str); 2] = [
    ("Container.rdf", icdd::vocab::CONTAINER_ONTOLOGY),
    ("Linkset.rdf", icdd::vocab::LINKSET_ONTOLOGY),
];

/// How `--icdd` writes a container.
#[derive(Args)]
pub(crate) struct IcddArgs {
    /// Also write the result as an ICDD container (ISO 21597-1): the JSON
    /// result, the BCF archive, the models and the rule packages as
    /// checked, and the `--xlsx` and `--html` documents, with every finding
    /// linked to its IFC objects by `GlobalId`, its BCF topic and its rule.
    /// Dated as the BCF topics are. `axioval report` reads it back.
    #[arg(long = "icdd", value_name = "FILE", group = "issues")]
    pub path: Option<PathBuf>,
    /// Who publishes the container, which the standard requires.
    #[arg(
        long = "icdd-publisher",
        value_name = "NAME",
        default_value = "axioval",
        requires = "path"
    )]
    publisher: String,
    /// A directory holding the standard's `Container.rdf` and `Linkset.rdf`
    /// as published on standards.iso.org, copied into the container. They
    /// are not shipped with this program, whose licence cannot cover them;
    /// without them the container names the ontologies by address alone.
    #[arg(long = "icdd-ontologies", value_name = "DIR", requires = "path")]
    ontologies: Option<PathBuf>,
    /// `--icdd-ontologies`, read before the run by [`IcddArgs::prepare`].
    #[arg(skip)]
    copies: BTreeMap<String, Vec<u8>>,
}

impl IcddArgs {
    /// Reads `--icdd-ontologies`, so a missing or wrong file fails before
    /// any work.
    pub(crate) fn prepare(&mut self) -> Result<(), Box<dyn Error>> {
        let Some(folder) = &self.ontologies else {
            return Ok(());
        };
        for (name, ontology) in ONTOLOGIES {
            let path = folder.join(name);
            let bytes = read(&path)?;
            if !icdd::declares_ontology(&bytes, ontology) {
                return Err(
                    format!("{}: it is not the ontology <{ontology}>", path.display()).into(),
                );
            }
            self.copies.insert(name.to_owned(), bytes);
        }
        Ok(())
    }
}

/// What a container holds beside the result, its issues and reports.
#[derive(Default)]
pub(crate) struct Parts {
    /// The models checked.
    models: Vec<(SourceId, ContainerDocument)>,
    /// The rulesets, each with the prefix the report qualifies its rule ids
    /// with.
    rulesets: Vec<(String, ContainerDocument)>,
    /// The definition packages and the IDS document.
    others: Vec<ContainerDocument>,
}

impl Parts {
    /// The packages of a check, and the IDS document they come from, when
    /// `args` ask for a container; nothing otherwise.
    pub(crate) fn of_check(
        args: &IcddArgs,
        definitions: &[DefinitionPackage],
        rulesets: &[RuleSetPackage],
        ids: Option<&Path>,
    ) -> Result<Self, Box<dyn Error>> {
        let mut parts = Self::default();
        if args.path.is_some() {
            parts.packages(definitions, rulesets)?;
            ids.map(|path| parts.requirements(path)).transpose()?;
        }
        Ok(parts)
    }

    /// Adds the models `args` ask for: each source's bytes as read, in
    /// `folder` below `models`.
    pub(crate) fn add_models(
        &mut self,
        args: &IcddArgs,
        folder: Option<&str>,
        models: BTreeMap<SourceId, Vec<u8>>,
    ) {
        if args.path.is_some() {
            for (source, content) in models {
                self.model(folder, &source, content);
            }
        }
    }

    /// The model `content` read as `source`, in `folder` below `models`.
    fn model(&mut self, folder: Option<&str>, source: &SourceId, content: Vec<u8>) {
        let (filetype, format) = if citygml::is_city_gml(&content) {
            ("gml", "application/gml+xml")
        } else if ifc::is_ifc_xml(&content) {
            ("ifcxml", "application/xml")
        } else if cityjson::is_city_json(&content) {
            ("cityjson", "application/city+json")
        } else {
            // As the standard's own example containers state it.
            ("ifc", "application/x-extension-ifc")
        };
        let taken: BTreeSet<String> = self
            .models
            .iter()
            .map(|(_, document)| document.location().to_lowercase())
            .collect();
        let name = match folder {
            // `compare` marks a name both revisions share.
            Some(_) => source
                .document
                .trim_end_matches("@base")
                .trim_end_matches("@revised"),
            None => &source.document,
        };
        let name = icdd::file_name(name);
        let mut filename = match folder {
            Some(folder) => format!("models/{folder}/{name}"),
            None => format!("models/{name}"),
        };
        if taken.contains(&filename.to_lowercase()) {
            // Two names alike but for case, or for what a file name takes.
            filename = format!("models/{}/{name}", self.models.len() + 1);
        }
        let document = ContainerDocument::internal(filename, filetype, format, content)
            .named(&source.document);
        self.models.push((source.clone(), document));
    }

    /// The rule packages as checked: normalized, with the table files they
    /// name loaded.
    fn packages(
        &mut self,
        definitions: &[DefinitionPackage],
        rulesets: &[RuleSetPackage],
    ) -> Result<(), Box<dyn Error>> {
        for ruleset in rulesets {
            let id = &ruleset.package.id;
            let prefix = if rulesets.len() > 1 {
                format!("{id}{QUALIFIED_RULE_SEPARATOR}")
            } else {
                String::new()
            };
            let document = icdd::package_document(id, "ruleset", ruleset)?;
            self.rulesets.push((prefix, document));
        }
        for package in definitions {
            let id = &package.package.id;
            self.others
                .push(icdd::package_document(id, "definitions", package)?);
        }
        Ok(())
    }

    /// The IDS document at `path` the rulesets were translated from.
    fn requirements(&mut self, path: &Path) -> Result<(), Box<dyn Error>> {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let filename = format!("requirements/{}", icdd::file_name(&name));
        self.others.push(
            ContainerDocument::internal(filename, "ids", "application/xml", read(path)?)
                .named(name),
        );
        Ok(())
    }
}

/// The `--xlsx` workbook, a ZIP archive, or the `--html` report.
fn report_document(bytes: Vec<u8>) -> ContainerDocument {
    if bytes.starts_with(b"PK") {
        let format = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet";
        ContainerDocument::internal("report.xlsx", "xlsx", format, bytes)
    } else {
        ContainerDocument::internal("report.html", "html", "text/html", bytes)
    }
}

/// The bytes of the container `--icdd` writes, and how many objects its
/// links could not name.
pub(crate) fn build<'a>(
    args: &IcddArgs,
    (report, project): (&Report, &Project),
    parts: Parts,
    (result, issues, date): (&str, &[u8], &str),
    reports: impl IntoIterator<Item = &'a (PathBuf, Vec<u8>)>,
) -> Result<(Vec<u8>, usize), Box<dyn Error>> {
    // BCF archives have no registered media type; they are ZIP archives.
    let issues =
        ContainerDocument::internal("issues.bcf", "bcf", "application/zip", issues.to_vec())
            .described("The findings and what was not evaluated, as BCF topics.");
    let mut others = parts.others;
    others.extend(
        reports
            .into_iter()
            .map(|(_, bytes)| report_document(bytes.clone())),
    );
    let export = icdd::export(
        report,
        project,
        icdd::Contents {
            publisher: args.publisher.clone(),
            created: Some(date.to_owned()),
            global_id_scheme: bcf::IFC_GLOBAL_ID_SCHEME.to_owned(),
            result: result.as_bytes().to_vec(),
            models: parts.models,
            issues: Some(issues),
            rulesets: parts.rulesets,
            others,
            ontologies: args.copies.clone(),
        },
    )?;
    Ok((export.container.to_bytes()?, export.unlinked.len()))
}

fn read(path: &Path) -> Result<Vec<u8>, Box<dyn Error>> {
    Ok(std::fs::read(path).map_err(|error| format!("{}: {error}", path.display()))?)
}

/// The JSON of the result saved at `path`: the file itself, or the result
/// an ICDD container holds. What else a container holds that was not
/// understood is counted on stderr.
pub(crate) fn result_bytes(path: &Path) -> Result<Vec<u8>, Box<dyn Error>> {
    let bytes = read(path)?;
    if !bytes.starts_with(b"PK\x03\x04") {
        return Ok(bytes);
    }
    let shown = path.display();
    let container = Container::read(&bytes).map_err(|error| format!("{shown}: {error}"))?;
    if !container.foreign.is_empty() {
        eprintln!(
            "warning: {shown} holds {} thing(s) that were not understood and are not used; \
             `axioval icdd read` lists them",
            container.foreign.len()
        );
    }
    Ok(result_in(&container)
        .ok_or_else(|| format!("{shown}: the container holds no {}", icdd::RESULT_FILE))?
        .to_vec())
}

fn result_in(container: &Container) -> Option<&[u8]> {
    container.document(icdd::RESULT_FILE)?.bytes()
}

#[derive(Subcommand)]
pub(crate) enum IcddCommand {
    /// Read an ICDD container: list its documents and links, and what it
    /// holds that was not understood.
    ///
    /// Exit status: 0 everything was understood; 4 something was not, and
    /// is listed; 1 the container is refused, or holds no result for
    /// `--result`; 2 invalid usage.
    Read(ReadArgs),
}

#[derive(Args)]
pub(crate) struct ReadArgs {
    /// The container.
    container: PathBuf,
    /// Write the check result it holds to this file, byte for byte as
    /// `check --report` wrote it.
    #[arg(long, value_name = "FILE")]
    result: Option<PathBuf>,
}

/// Runs `axioval icdd`; whether everything was understood.
pub(crate) fn run(command: &IcddCommand) -> Result<bool, Box<dyn Error>> {
    let IcddCommand::Read(args) = command;
    let shown = args.container.display();
    let container =
        Container::read(&read(&args.container)?).map_err(|error| format!("{shown}: {error}"))?;
    if let Some(path) = &args.result {
        let result = result_in(&container)
            .ok_or_else(|| format!("{shown}: the container holds no {}", icdd::RESULT_FILE))?;
        crate::write(path, result)?;
    }
    let stated = |text: &Option<String>| text.clone().unwrap_or_else(|| "not stated".into());
    println!(
        "published by {}, created {}",
        stated(&container.publisher),
        stated(&container.created)
    );
    println!("{} document(s)", container.documents.len());
    for document in &container.documents {
        let place = match &document.place {
            icdd::Place::Internal { bytes, .. } => format!("{} bytes", bytes.len()),
            icdd::Place::External { .. } => "elsewhere, not fetched".to_owned(),
            icdd::Place::Folder { files, .. } => format!("a folder of {} file(s)", files.len()),
            icdd::Place::Absent {
                requested: true, ..
            } => "requested, not in the container".to_owned(),
            icdd::Place::Absent { .. } => "not in the container".to_owned(),
            icdd::Place::Unknown => "of a kind not understood".to_owned(),
        };
        println!(
            "  {:?} ({}): {place}",
            document.location(),
            document.format.as_deref().unwrap_or("format not stated")
        );
    }
    println!("{} linkset(s)", container.linksets.len());
    for set in &container.linksets {
        println!("  {:?}: {} link(s)", set.filename, set.links.len());
    }
    if container.foreign.is_empty() {
        println!("nothing in it was left unread");
    } else {
        println!("{} thing(s) not understood", container.foreign.len());
        for foreign in &container.foreign {
            println!("  {foreign}");
        }
    }
    Ok(container.foreign.is_empty())
}
