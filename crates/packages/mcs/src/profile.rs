//! The `mcs` export profile: a rule set as an MCS archive.

use axioval_engine::PackageFiles;
use axioval_export::{ExportOutcome, ExportProfile, Loss};
use axioval_ir::contract::{DefinitionPackage, RuleFolder, RuleSetPackage, UsedDefinitions};

use crate::Package;

/// Writes a rule set as an [MCS archive](crate) with the definition packages
/// it uses and does not pin; a pinned one is the receiver's to install.
///
/// Nothing that decides a check is lost: a package that cannot be written as
/// it is, such as one naming a table file that is not there, is refused.
/// Only an explanatory image that is missing or no harmless picture is left
/// out, and listed.
pub struct McsProfile {
    files: Box<dyn PackageFiles>,
}

impl McsProfile {
    /// A profile reading the images and table files packages name from
    /// `files`.
    #[must_use]
    pub fn new(files: impl PackageFiles + 'static) -> Self {
        Self {
            files: Box::new(files),
        }
    }

    /// Leaves out every image that cannot come along, listing it.
    fn without_missing_images(&self, folder: &mut RuleFolder, losses: &mut Vec<Loss>) {
        for rule in &mut folder.rules {
            let id = &rule.id;
            rule.explanatory_images.retain(|image| {
                let checked = self
                    .files
                    .read(&image.path)
                    .and_then(|bytes| crate::images::check(&image.media_type, &bytes));
                match checked {
                    Ok(()) => true,
                    Err(why) => {
                        losses.push(Loss::degraded(
                            format!("{id}/explanatoryImages/{}", image.id),
                            format!("the image {:?} is left out: {why}", image.path),
                        ));
                        false
                    }
                }
            });
        }
        for inner in &mut folder.folders {
            self.without_missing_images(inner, losses);
        }
    }
}

fn rule_ids(folder: &RuleFolder, ids: &mut Vec<String>) {
    ids.extend(folder.rules.iter().map(|rule| rule.id.clone()));
    folder.folders.iter().for_each(|inner| rule_ids(inner, ids));
}

impl ExportProfile for McsProfile {
    fn id(&self) -> &'static str {
        "mcs"
    }

    fn format(&self) -> &'static str {
        "MCS"
    }

    fn export(&self, definitions: &[DefinitionPackage], ruleset: &RuleSetPackage) -> ExportOutcome {
        let mut ids = Vec::new();
        rule_ids(&ruleset.root, &mut ids);
        let mut losses = Vec::new();
        let mut ruleset = ruleset.clone();
        self.without_missing_images(&mut ruleset.root, &mut losses);
        let carried: Vec<DefinitionPackage> = ruleset
            .definition_packages
            .iter()
            .filter(|used| matches!(used, UsedDefinitions::Carried(_)))
            .filter_map(|used| {
                definitions
                    .iter()
                    .find(|package| package.package.id == used.id())
            })
            .cloned()
            .collect();
        let contents = format!("a rule set with {} definition package(s)", carried.len());
        let mut package = Package::of_ruleset(ruleset, carried);
        let written = package
            .named_files()
            .into_iter()
            .try_for_each(|path| {
                let bytes = self
                    .files
                    .read(&path)
                    .map_err(|why| format!("{path:?}: {why}"))?;
                package = package.clone().with_file(path, bytes);
                Ok(())
            })
            .and_then(|()| package.write().map_err(|error| error.to_string()));
        match written {
            Ok(artifact) => ExportOutcome {
                artifact: Some(artifact),
                exported: ids,
                losses,
                contents: Some(contents),
            },
            Err(why) => {
                losses.extend(ids.into_iter().map(|id| Loss::refused(id, why.clone())));
                ExportOutcome {
                    losses,
                    ..ExportOutcome::default()
                }
            }
        }
    }
}
