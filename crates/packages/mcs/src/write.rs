//! Writing archives of container format 0.2.0.

use std::collections::BTreeMap;

use axioval_engine::{conforming_definitions, conforming_ruleset, conforming_test};
use axioval_ir::contract::{DefinitionPackage, PackageTest, RuleSetPackage};
use serde_json::json;
use sha2::{Digest as _, Sha256};

use crate::v0_2::{ABOUT, FILES, TESTS, definition_member, named_files};
use crate::{
    Archive, FORMAT, FORMAT_VERSION, MEDIA_TYPE, METADATA, McsError, PackageKind, RULESET_MEMBER,
    container, hex, read,
};

/// A package to write as an archive.
///
/// The documents are written in their normal form, whatever form they were
/// read in, so an archive's bytes depend on what the package says and not on
/// who wrote it down.
#[derive(Clone, Debug)]
pub struct Package {
    ruleset: Option<RuleSetPackage>,
    /// The definition packages carried; in a definitions package the first
    /// is the one it is named by.
    definitions: Vec<DefinitionPackage>,
    files: BTreeMap<String, Vec<u8>>,
    about: BTreeMap<String, Vec<u8>>,
    tests: Vec<PackageTest>,
    test_files: BTreeMap<String, Vec<u8>>,
}

impl Package {
    /// A rule set with the definition packages it carries. Every other one
    /// it uses must be pinned.
    #[must_use]
    pub fn of_ruleset(ruleset: RuleSetPackage, carried: Vec<DefinitionPackage>) -> Self {
        Self {
            ruleset: Some(ruleset),
            definitions: carried,
            files: BTreeMap::new(),
            about: BTreeMap::new(),
            tests: Vec::new(),
            test_files: BTreeMap::new(),
        }
    }

    /// A library of definitions, identified by `library`, with any other
    /// definition packages it is published together with.
    #[must_use]
    pub fn of_definitions(library: DefinitionPackage, with: Vec<DefinitionPackage>) -> Self {
        let mut definitions = vec![library];
        definitions.extend(with);
        Self {
            ruleset: None,
            definitions,
            files: BTreeMap::new(),
            about: BTreeMap::new(),
            tests: Vec::new(),
            test_files: BTreeMap::new(),
        }
    }

    /// The paths of the images and table files its documents name, which
    /// [`Self::with_file`] must be given.
    #[must_use]
    pub fn named_files(&self) -> Vec<String> {
        named_files(self.ruleset.as_ref(), &self.definitions)
            .into_keys()
            .collect()
    }

    /// With the content of a file a document names, by its path in the
    /// package.
    #[must_use]
    pub fn with_file(mut self, path: impl Into<String>, content: Vec<u8>) -> Self {
        self.files.insert(path.into(), content);
        self
    }

    /// With a readme, licence or notice: `README`, `LICENSE` or `NOTICE`
    /// with any ending.
    #[must_use]
    pub fn with_about(mut self, name: impl Into<String>, content: Vec<u8>) -> Self {
        self.about.insert(name.into(), content);
        self
    }

    /// With a test and its files (models, terrain, zones), each by the path
    /// the test names it by.
    #[must_use]
    pub fn with_test(
        mut self,
        test: PackageTest,
        files: impl IntoIterator<Item = (String, Vec<u8>)>,
    ) -> Self {
        self.tests.push(test);
        self.test_files.extend(files);
        self
    }

    /// The archive's bytes: the same for the same package.
    ///
    /// # Errors
    ///
    /// Every refusal of [`read`]: what this writes is read back before it is
    /// handed out.
    pub fn write(&self) -> Result<Vec<u8>, McsError> {
        let mut members: BTreeMap<String, (&str, Vec<u8>)> = BTreeMap::new();
        let mut newest: Option<axioval_engine::FormatVersion> = None;
        let mut noted = |stated: &str| newest = newest.max(stated.parse().ok());
        let refused = |member: &str, error: axioval_engine::EngineError| McsError::Package {
            member: member.to_owned(),
            detail: error.to_string(),
        };
        for package in &self.definitions {
            let member = definition_member(&package.package.id);
            let normal =
                conforming_definitions(package).map_err(|error| refused(&member, error))?;
            noted(&package.schema_version);
            if members
                .insert(member, ("definition", normal.to_bytes()))
                .is_some()
            {
                return Err(McsError::Binding(format!(
                    "duplicate definition package {:?}",
                    package.package.id
                )));
            }
        }
        if let Some(ruleset) = &self.ruleset {
            let normal =
                conforming_ruleset(ruleset).map_err(|error| refused(RULESET_MEMBER, error))?;
            noted(&ruleset.schema_version);
            members.insert(RULESET_MEMBER.into(), ("ruleset", normal.to_bytes()));
        }
        for test in &self.tests {
            let member = format!("{TESTS}/{}.json", test.id);
            let normal = conforming_test(test).map_err(|error| refused(&member, error))?;
            noted(&test.schema_version);
            members.insert(member, ("test", normal.to_bytes()));
        }
        for (folder, role, files) in [
            (FILES, "file", &self.files),
            (ABOUT, "about", &self.about),
            (TESTS, "testFile", &self.test_files),
        ] {
            for (path, content) in files {
                members.insert(format!("{folder}/{path}"), (role, content.clone()));
            }
        }
        let (kind, identity) = match (&self.ruleset, self.definitions.first()) {
            (Some(ruleset), _) => (PackageKind::RuleSet, &ruleset.package),
            (None, Some(library)) => (PackageKind::Definitions, &library.package),
            (None, None) => return Err(McsError::RuleSetMissing),
        };
        let inventory: Vec<_> = members
            .iter()
            .map(|(path, (role, content))| {
                json!({
                    "path": path,
                    "role": role,
                    "size": content.len(),
                    "sha256": hex(&Sha256::digest(content)),
                })
            })
            .collect();
        let metadata = json!({
            "format": FORMAT,
            "formatVersion": FORMAT_VERSION,
            "mediaType": MEDIA_TYPE,
            "package": {
                "kind": kind.to_string(),
                "id": identity.id,
                "version": identity.version,
                "schemaVersion": newest.map(|version| version.to_string()).unwrap_or_default(),
            },
            "inventory": inventory,
        });
        let mut archive = vec![
            ("mimetype".to_owned(), MEDIA_TYPE.as_bytes().to_vec()),
            (
                METADATA.to_owned(),
                serde_json::to_vec(&metadata)
                    .map_err(|error| McsError::Metadata(error.to_string()))?,
            ),
        ];
        archive.extend(
            members
                .into_iter()
                .map(|(path, (_, content))| (path, content)),
        );
        let bytes = container::write(&archive)?;
        read(&bytes)?;
        Ok(bytes)
    }
}

/// A read package, to change it or to write it in the current format. The
/// author's sources stay behind: they would no longer be what it was made
/// from.
impl From<Archive> for Package {
    fn from(archive: Archive) -> Self {
        let Archive {
            identity,
            ruleset,
            mut definitions,
            files,
            about,
            tests,
            test_files,
            ..
        } = archive;
        if ruleset.is_none() {
            // A library is named by its first package.
            let named = definitions
                .iter()
                .position(|d| d.package.id == identity.id && d.package.version == identity.version);
            if let Some(index) = named {
                definitions[..=index].rotate_right(1);
            }
        }
        let files_named = named_files(ruleset.as_ref(), &definitions);
        let files = files
            .members
            .into_iter()
            .filter_map(|(member, content)| {
                let path = member.strip_prefix(&files.root)?.strip_prefix('/')?;
                files_named
                    .contains_key(path)
                    .then(|| (path.to_owned(), content))
            })
            .collect();
        Self {
            ruleset,
            definitions,
            files,
            about,
            tests,
            test_files,
        }
    }
}
