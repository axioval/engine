//! A finished check as a container: the report beside the models, the
//! issues and the rule packages it speaks of, and its findings linked to
//! the elements in them.

use std::collections::{BTreeMap, BTreeSet};

use axioval_ir::{
    Evidence, IdentityError, ObjectId, Project, Report, Scope, SourceId, finding_ids,
};
use thiserror::Error;

use crate::container::{Container, ContainerDocument, Link, LinkElement, Linkset};

/// File name of the result in a container [`export`] built. Reading takes
/// the result by it.
pub const RESULT_FILE: &str = "axioval-result.json";

/// The field a link element's identifier names an IFC object by.
pub const GLOBAL_ID_FIELD: &str = "GlobalId";
/// The field it names a finding of the result, or a rule of a rule package,
/// by.
pub const ID_FIELD: &str = "id";
/// The field it names a BCF topic by.
pub const TOPIC_FIELD: &str = "Guid";

/// Linkset from each finding to the object, model or models it is about.
pub const SCOPE_LINKS: &str = "finding-scope";
/// Linkset from each finding to the objects it relates its scope to.
pub const RELATED_LINKS: &str = "finding-related";
/// Linkset from each finding to the objects its evidence was read from.
pub const EVIDENCE_LINKS: &str = "finding-evidence";
/// Linkset from each finding to its BCF topic.
pub const TOPIC_LINKS: &str = "finding-topic";
/// Linkset from each finding to the rule that made it.
pub const RULE_LINKS: &str = "finding-rule";

/// Link elements one linkset file holds at most before the links go on in
/// a further file, so a large report stays within what one file may hold.
const ELEMENTS_PER_FILE: usize = 20_000;

/// What goes into a report's container beside the report.
#[derive(Clone, Debug)]
pub struct Contents {
    /// Who publishes the container. The standard requires it.
    pub publisher: String,
    /// The container's creation date, an `xsd:dateTime`. Never read from
    /// the clock.
    pub created: Option<String>,
    /// The external id scheme whose values are IFC `GlobalId`s.
    pub global_id_scheme: String,
    /// The result as the host saves it, holding the report; stored as
    /// [`RESULT_FILE`], byte for byte.
    pub result: Vec<u8>,
    /// Every model checked, by its source.
    pub models: Vec<(SourceId, ContainerDocument)>,
    /// The report as a BCF archive whose topics are named by the findings'
    /// identities.
    pub issues: Option<ContainerDocument>,
    /// The rule packages checked with, each with the prefix the report
    /// qualifies its rules' ids with (empty for none).
    pub rulesets: Vec<(String, ContainerDocument)>,
    /// Further documents, linked to nothing.
    pub others: Vec<ContainerDocument>,
    /// Copies of the standard's ontologies, by file name.
    pub ontologies: BTreeMap<String, Vec<u8>>,
}

/// A report's container, and what of it could not be linked.
#[derive(Clone, Debug)]
pub struct Export {
    /// The container, ready to write.
    pub container: Container,
    /// Objects a finding names that have no `GlobalId`, or lie in a source
    /// that is no model of the container. A finding about one is linked to
    /// the model alone, or not at all. Sorted, each once.
    pub unlinked: Vec<ObjectId>,
}

/// Why a report's container could not be built.
#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum ExportError {
    /// The report was not computed over the project.
    #[error(transparent)]
    Identity(#[from] IdentityError),
}

/// Builds the container of `report`, computed over `project`.
///
/// Each finding is linked from the result, by the finding's identity, to
/// the objects it is about, relates to and rests on, by their `GlobalId`s;
/// to its topic in the BCF archive; and to its rule. A finding about a
/// whole model is linked to the model, one about the project to every
/// model, and one about an object without a `GlobalId` to the object's
/// model, the object listed in [`Export::unlinked`].
///
/// # Errors
///
/// [`ExportError::Identity`] when the report names an object the project
/// does not hold.
pub fn export(
    report: &Report,
    project: &Project,
    contents: Contents,
) -> Result<Export, ExportError> {
    let ids = finding_ids(report, project, &contents.global_id_scheme)?;
    let mut documents = vec![
        ContainerDocument::internal(RESULT_FILE, "json", "application/json", contents.result)
            .described("The check's result: findings, what was not evaluated, tables and inputs."),
    ];
    let mut place = |document: ContainerDocument| {
        documents.push(document);
        documents.len() - 1
    };
    let models: BTreeMap<SourceId, usize> = contents
        .models
        .into_iter()
        .map(|(source, document)| (source, place(document)))
        .collect();
    let issues = contents.issues.map(&mut place);
    let rulesets: Vec<(String, usize)> = contents
        .rulesets
        .into_iter()
        .map(|(prefix, document)| (prefix, place(document)))
        .collect();
    for document in contents.others {
        place(document);
    }
    let mut linker = Linker {
        report,
        project,
        scheme: &contents.global_id_scheme,
        models: &models,
        unlinked: BTreeSet::new(),
    };

    let mut sets: [(&str, Vec<Link>); 5] = [
        SCOPE_LINKS,
        RELATED_LINKS,
        EVIDENCE_LINKS,
        TOPIC_LINKS,
        RULE_LINKS,
    ]
    .map(|name| (name, Vec::new()));
    for (finding, id) in report.findings().iter().zip(ids) {
        let id = id.to_string();
        let scope = linker.scope(&finding.scope);
        let related = finding
            .related
            .iter()
            .filter_map(|object| linker.object(object))
            .collect();
        let evidence = finding
            .evidence
            .iter()
            .flat_map(|evidence| linker.evidence(evidence))
            .collect();
        let topic = issues.map(|issues| LinkElement::text(issues, TOPIC_FIELD, id.clone()));
        let rule_id = finding.rule_id.to_string();
        let rule = rulesets.iter().find_map(|(prefix, document)| {
            rule_id
                .strip_prefix(prefix.as_str())
                .map(|rule| LinkElement::text(*document, ID_FIELD, rule))
        });
        let targets: [Vec<LinkElement>; 5] = [
            scope,
            related,
            evidence,
            topic.into_iter().collect(),
            rule.into_iter().collect(),
        ];
        for ((_, links), targets) in sets.iter_mut().zip(targets) {
            let mut seen = BTreeSet::new();
            let targets: Vec<LinkElement> = targets
                .into_iter()
                .filter(|target| seen.insert(target.clone()))
                .collect();
            if !targets.is_empty() {
                let finding = LinkElement::text(0, ID_FIELD, id.clone());
                links.push(Link::directed(finding, targets));
            }
        }
    }
    let unlinked = linker.unlinked.into_iter().collect();
    let container = Container {
        description: Some("A model check: its result, the models checked, the rule packages and the issues found, linked to each other.".into()),
        publisher: Some(contents.publisher),
        created: contents.created,
        documents,
        linksets: sets
            .into_iter()
            .flat_map(|(name, links)| linksets(name, links))
            .collect(),
        ontologies: contents.ontologies,
        foreign: Vec::new(),
    };
    Ok(Export {
        container,
        unlinked,
    })
}

/// `links` as the file `name`, going on in `name-2` and so on.
fn linksets(name: &str, links: Vec<Link>) -> Vec<Linkset> {
    let mut sets: Vec<Linkset> = Vec::new();
    let mut held = 0;
    for link in links {
        let elements = link.elements().count();
        if sets.is_empty() || held + elements > ELEMENTS_PER_FILE {
            let filename = match sets.len() {
                0 => format!("{name}.rdf"),
                further => format!("{name}-{}.rdf", further + 1),
            };
            sets.push(Linkset {
                filename,
                links: Vec::new(),
            });
            held = 0;
        }
        held += elements;
        if let Some(set) = sets.last_mut() {
            set.links.push(link);
        }
    }
    sets
}

struct Linker<'a> {
    report: &'a Report,
    project: &'a Project,
    scheme: &'a str,
    models: &'a BTreeMap<SourceId, usize>,
    unlinked: BTreeSet<ObjectId>,
}

impl Linker<'_> {
    /// `object` by its `GlobalId` in its model, or the model alone.
    fn object(&mut self, object: &ObjectId) -> Option<LinkElement> {
        let model = self.models.get(&object.source).copied();
        let global_id = self
            .report
            .object(self.project, object)
            .and_then(|found| found.external_id(self.scheme));
        if model.is_none() || global_id.is_none() {
            self.unlinked.insert(object.clone());
        }
        let model = model?;
        Some(match global_id {
            Some(global_id) => LinkElement::text(model, GLOBAL_ID_FIELD, global_id),
            None => LinkElement::document(model),
        })
    }

    fn scope(&mut self, scope: &Scope) -> Vec<LinkElement> {
        match scope {
            Scope::Object(object) => self.object(object).into_iter().collect(),
            Scope::Source(source) => self
                .models
                .get(source)
                .map(|model| LinkElement::document(*model))
                .into_iter()
                .collect(),
            Scope::Project => self
                .models
                .values()
                .map(|model| LinkElement::document(*model))
                .collect(),
        }
    }

    /// The objects the evidence's locator names that have a `GlobalId`, or
    /// else the model it was read from.
    fn evidence(&self, evidence: &Evidence) -> Vec<LinkElement> {
        let named: Vec<LinkElement> = self
            .named(evidence)
            .into_iter()
            .filter_map(|object| {
                let model = *self.models.get(&object.source)?;
                let found = self.report.object(self.project, &object)?;
                let global_id = found.external_id(self.scheme)?;
                Some(LinkElement::text(model, GLOBAL_ID_FIELD, global_id))
            })
            .collect();
        if !named.is_empty() {
            return named;
        }
        self.models
            .get(&evidence.source)
            .map(|model| LinkElement::document(*model))
            .into_iter()
            .collect()
    }

    /// The objects a locator names in one of the two ways locators name
    /// them: whole (`system:document/local`, as [`ObjectId`] is written),
    /// or by local ids after the kind of statement read
    /// (`ifc:sha256:<digest>:attribute:#12:Name`). A locator is text
    /// otherwise, and nothing else in it is taken for an object.
    fn named(&self, evidence: &Evidence) -> Vec<ObjectId> {
        let locator = evidence.locator.as_str();
        let ends = |rest: &str| -> Vec<usize> {
            rest.char_indices()
                .filter(|(_, c)| matches!(c, ':' | '/' | ',' | ';' | '|' | ' ' | ')'))
                .map(|(at, _)| at)
                .chain([rest.len()])
                .collect()
        };
        let known = |source: &SourceId, local: &str| {
            let id = ObjectId::new(source.clone(), local).ok()?;
            self.report.object(self.project, &id).map(|_| id)
        };
        let mut objects = Vec::new();
        for source in self.models.keys() {
            let prefix = format!("{source}/");
            for (at, _) in locator.match_indices(&prefix) {
                let rest = &locator[at + prefix.len()..];
                objects.extend(
                    ends(rest)
                        .into_iter()
                        .rev()
                        .find_map(|end| known(source, &rest[..end])),
                );
            }
        }
        let mut parts = locator.splitn(5, ':');
        if let (Some("ifc"), Some("sha256"), Some(_), Some(_), Some(rest)) = (
            parts.next(),
            parts.next(),
            parts.next(),
            parts.next(),
            parts.next(),
        ) {
            let locals = rest.split(':').next().unwrap_or_default();
            if locals.split('/').all(|local| {
                local
                    .strip_prefix('#')
                    .is_some_and(|digits| digits.bytes().all(|b| b.is_ascii_digit()))
            }) {
                objects.extend(
                    locals
                        .split('/')
                        .filter_map(|local| known(&evidence.source, local)),
                );
            }
        }
        objects
    }
}
