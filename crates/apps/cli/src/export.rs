//! `export --profile`: a ruleset written as another format through its
//! export profile, every loss listed. `ids export` is this command with the
//! `ids` profile.

use std::{
    error::Error,
    path::{Path, PathBuf},
};

use axioval::binary::BinaryProfile;
use axioval::engine::PackageFiles;
use axioval::{icdd::IcddProfile, ir::RuleSetPackage};
use axioval_export::{ExportProfile, LossKind};
use axioval_ids::IdsProfile;
use axioval_mcs::McsProfile;
use clap::Args;

/// The profiles this frontend offers, by id. The packages at `paths` may name
/// files, which lie beside each.
fn profiles(paths: &[&Path]) -> Result<Vec<Box<dyn ExportProfile>>, Box<dyn Error>> {
    Ok(vec![
        Box::new(IdsProfile),
        Box::new(IcddProfile::new("axioval")),
        Box::new(McsProfile::new(PackagesFiles::of(paths)?)),
        Box::new(BinaryProfile),
    ])
}

/// The files of several packages, each looked for in every one of them.
struct PackagesFiles(Vec<Box<dyn PackageFiles>>);

impl PackagesFiles {
    fn of(paths: &[&Path]) -> Result<Self, Box<dyn Error>> {
        paths
            .iter()
            .map(|path| crate::package_files(path))
            .collect::<Result<_, _>>()
            .map(Self)
    }
}

impl PackageFiles for PackagesFiles {
    fn read(&self, path: &str) -> Result<Vec<u8>, String> {
        let mut why = "no package holds it".to_owned();
        for files in &self.0 {
            match files.read(path) {
                Ok(bytes) => return Ok(bytes),
                Err(error) => why = error,
            }
        }
        Err(why)
    }
}

#[derive(Args)]
pub(crate) struct ProfileExportArgs {
    /// The export profile, by id: `ids` (a buildingSMART IDS 1.0
    /// document), `mcs` (an MCS archive, with the definition packages the
    /// ruleset does not pin), `icdd` (an ISO 21597-1 container of the
    /// packages, whole) or `axioval-binary` (the open binary interchange
    /// format, whole).
    #[arg(long, value_name = "ID")]
    profile: String,
    #[command(flatten)]
    export: ExportArgs,
}

impl ProfileExportArgs {
    /// Runs the export; see [`export_command`].
    pub(crate) fn run(&self) -> Result<bool, Box<dyn Error>> {
        export_command(&self.profile, &self.export)
    }
}

#[derive(Args)]
pub(crate) struct ExportArgs {
    /// A definition package the ruleset uses (JSON, or an MCS `definitions`
    /// archive); repeat for several. A ruleset archive carries its own.
    #[arg(long = "definitions", value_name = "FILE")]
    definitions: Vec<PathBuf>,
    /// The ruleset to export: JSON, or an MCS `ruleset` archive.
    #[arg(long, value_name = "FILE")]
    ruleset: PathBuf,
    /// Where to write the exported document.
    #[arg(long, value_name = "FILE")]
    out: PathBuf,
}

/// Writes the artifact of the profile `id`, and lists every loss on
/// stderr. `Ok(false)` when anything was lost; nothing is written when no
/// rule is exported.
pub(crate) fn export_command(id: &str, args: &ExportArgs) -> Result<bool, Box<dyn Error>> {
    let paths: Vec<&Path> = std::iter::once(&args.ruleset)
        .chain(&args.definitions)
        .map(PathBuf::as_path)
        .collect();
    let profiles = profiles(&paths)?;
    let Some(profile) = profiles.iter().find(|profile| profile.id() == id) else {
        let known: Vec<&str> = profiles.iter().map(|profile| profile.id()).collect();
        return Err(format!(
            "unknown export profile {id:?}; known profiles: {}",
            known.join(", ")
        )
        .into());
    };
    let (definitions, rulesets) =
        crate::packages(&args.definitions, std::slice::from_ref(&args.ruleset))?;
    let [ruleset]: [RuleSetPackage; 1] = rulesets
        .try_into()
        .map_err(|_| "expected exactly one ruleset")?;
    let outcome = profile.export(&definitions, &ruleset);
    let shown = args.ruleset.display();
    for loss in &outcome.losses {
        match loss.kind {
            LossKind::Refused => eprintln!(
                "{id}: {shown}: rule {} is not exported: {}",
                loss.path, loss.reason
            ),
            LossKind::Degraded => {
                eprintln!("{id}: {shown}: {} is degraded: {}", loss.path, loss.reason);
            }
        }
    }
    let refused = outcome.refused().count();
    let Some(artifact) = &outcome.artifact else {
        return Err(format!(
            "{shown}: no rule can be exported as {}; {refused} rule(s) not exported",
            profile.format()
        )
        .into());
    };
    crate::write(&args.out, artifact)?;
    let contents = outcome
        .contents
        .as_ref()
        .map(|contents| format!(" as {contents}"))
        .unwrap_or_default();
    println!(
        "exported {} rule(s){contents}; {refused} rule(s) not exported",
        outcome.exported.len()
    );
    Ok(outcome.is_complete())
}
