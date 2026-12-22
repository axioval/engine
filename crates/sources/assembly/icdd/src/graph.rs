//! RDF/XML read into statements that remember whether they were understood,
//! so that whatever a reader does not take is reported.

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};

use oxrdf::{NamedNode, NamedOrBlankNode, Term, Triple};

use crate::container::{Foreign, ReadError};
use crate::vocab::{OWL_IMPORTS, OWL_INDIVIDUAL, OWL_THING, RDF_TYPE};

/// Longest replacement text of an XML entity a document may declare. RDF/XML
/// uses entities to abbreviate namespaces.
const MAX_ENTITY: usize = 1024;

enum Value {
    Node(String),
    /// The lexical form, and whether that is all the literal states (it has
    /// no language tag).
    Text(String, bool),
}

struct Statement {
    subject: String,
    predicate: String,
    value: Value,
    taken: Cell<bool>,
}

/// The statements of one RDF/XML file, in its order.
pub(crate) struct Graph {
    file: String,
    statements: Vec<Statement>,
    subjects: BTreeMap<String, Vec<usize>>,
}

/// Refuses XML entities that could expand to more than `limit` bytes: one
/// that refers to another entity, or many references to a long one.
fn check_entities(text: &str, limit: usize) -> Result<(), String> {
    if !text.contains("<!") {
        return Ok(());
    }
    let mut longest = 0;
    for declaration in text.split("<!ENTITY").skip(1) {
        let mut rest = declaration.trim_start();
        if rest.starts_with('%') {
            return Err("it declares an XML parameter entity".into());
        }
        rest = rest
            .split_once(char::is_whitespace)
            .map_or("", |(_, rest)| rest.trim_start());
        let quote = rest
            .chars()
            .next()
            .filter(|quote| matches!(quote, '"' | '\''))
            .ok_or("it declares an external or malformed XML entity")?;
        let (value, _) = rest[1..]
            .split_once(quote)
            .ok_or("it declares a malformed XML entity")?;
        if value.contains('&') || value.len() > MAX_ENTITY {
            return Err(format!(
                "it declares an XML entity that refers to another or is longer than {MAX_ENTITY} \
                 bytes"
            ));
        }
        longest = longest.max(value.len());
    }
    let references = text.bytes().filter(|byte| *byte == b'&').count();
    if references.saturating_mul(longest) > limit {
        return Err(format!("its XML entities could expand past {limit} bytes"));
    }
    Ok(())
}

fn node(term: NamedOrBlankNode, blanks: &mut BTreeMap<String, String>) -> String {
    match term {
        NamedOrBlankNode::NamedNode(node) => node.into_string(),
        // The parser names a blank node at random; its place in the file is
        // the same in every run.
        NamedOrBlankNode::BlankNode(node) => {
            let next = format!("_:b{}", blanks.len() + 1);
            blanks.entry(node.into_string()).or_insert(next).clone()
        }
    }
}

impl Graph {
    /// Parses `bytes`, the file `file` of a container, taking at most
    /// `statements` statements and expanding entities to at most
    /// `expansion` bytes.
    pub(crate) fn parse(
        file: &str,
        bytes: &[u8],
        statements: usize,
        expansion: usize,
    ) -> Result<Self, ReadError> {
        let refuse = |detail: String| ReadError::Rdf {
            file: file.to_owned(),
            detail,
        };
        let text = std::str::from_utf8(bytes)
            .map_err(|_| refuse("it is not UTF-8".into()))?
            .trim_start_matches('\u{feff}');
        check_entities(text, expansion).map_err(refuse)?;
        let mut graph = Self {
            file: file.to_owned(),
            statements: Vec::new(),
            subjects: BTreeMap::new(),
        };
        let mut blanks = BTreeMap::new();
        for triple in oxrdfxml::RdfXmlParser::new().for_slice(text.as_bytes()) {
            let Triple {
                subject,
                predicate,
                object,
            } = triple.map_err(|error| refuse(error.to_string()))?;
            if graph.statements.len() == statements {
                return Err(ReadError::Limit(format!(
                    "{file:?} brings the container over {statements} RDF statements"
                )));
            }
            let subject = node(subject, &mut blanks);
            let value = match object {
                Term::NamedNode(term) => Value::Node(term.into_string()),
                Term::BlankNode(term) => Value::Node(node(term.into(), &mut blanks)),
                Term::Literal(literal) => {
                    let plain = literal.language().is_none();
                    Value::Text(literal.value().to_owned(), plain)
                }
            };
            graph
                .subjects
                .entry(subject.clone())
                .or_default()
                .push(graph.statements.len());
            graph.statements.push(Statement {
                subject,
                predicate: predicate.into_string(),
                value,
                taken: Cell::new(false),
            });
        }
        Ok(graph)
    }

    /// How many statements it holds.
    pub(crate) fn len(&self) -> usize {
        self.statements.len()
    }

    fn refused(&self, detail: &str) -> ReadError {
        ReadError::Invalid(format!("{}: {detail}", self.file))
    }

    fn of<'a>(
        &'a self,
        subject: &str,
        predicate: &'a str,
    ) -> impl Iterator<Item = &'a Statement> + 'a {
        self.subjects
            .get(subject)
            .into_iter()
            .flatten()
            .map(|index| &self.statements[*index])
            .filter(move |statement| statement.predicate == predicate)
    }

    /// The subjects of one of `classes`, in file order.
    pub(crate) fn of_class(&self, classes: &[String]) -> Vec<&str> {
        let mut seen = BTreeSet::new();
        self.statements
            .iter()
            .filter(|statement| {
                statement.predicate == RDF_TYPE
                    && matches!(&statement.value, Value::Node(class) if classes.contains(class))
            })
            .map(|statement| statement.subject.as_str())
            .filter(|subject| seen.insert(*subject))
            .collect()
    }

    /// Whether `subject` is of `class`, taking the statement.
    pub(crate) fn is(&self, subject: &str, class: &str) -> bool {
        let mut found = false;
        for statement in self.of(subject, RDF_TYPE) {
            if matches!(&statement.value, Value::Node(stated) if stated == class) {
                statement.taken.set(true);
                found = true;
            }
        }
        found
    }

    /// The nodes `subject` relates to by `predicate`, in file order, each
    /// once.
    pub(crate) fn nodes(&self, subject: &str, predicate: &str) -> Result<Vec<String>, ReadError> {
        let mut nodes: Vec<String> = Vec::new();
        let mut seen = BTreeSet::new();
        for statement in self.of(subject, predicate) {
            let Value::Node(node) = &statement.value else {
                return Err(self.refused(&format!(
                    "<{predicate}> of <{subject}> is a text where a node is due"
                )));
            };
            statement.taken.set(true);
            if seen.insert(node) {
                nodes.push(node.clone());
            }
        }
        Ok(nodes)
    }

    /// The one node `subject` relates to by `predicate`, if any.
    pub(crate) fn node(&self, subject: &str, predicate: &str) -> Result<Option<String>, ReadError> {
        let mut nodes = self.nodes(subject, predicate)?;
        if nodes.len() > 1 {
            return Err(self.refused(&format!("<{subject}> has several <{predicate}>")));
        }
        Ok(nodes.pop())
    }

    /// The one text `subject` states for `predicate`, if any. Several
    /// different ones are refused: which holds is not ours to choose.
    pub(crate) fn text(&self, subject: &str, predicate: &str) -> Result<Option<String>, ReadError> {
        let mut found: Option<&str> = None;
        for statement in self.of(subject, predicate) {
            let Value::Text(text, whole) = &statement.value else {
                return Err(self.refused(&format!(
                    "<{predicate}> of <{subject}> is a node where a text is due"
                )));
            };
            if found.is_some_and(|found| found != text) {
                return Err(self.refused(&format!("<{subject}> has several <{predicate}>")));
            }
            // A language tag is not kept, so the statement stays reported.
            statement.taken.set(*whole);
            found = Some(text);
        }
        Ok(found.map(str::to_owned))
    }

    /// Takes the ontology headers importing only `known` ontologies, which
    /// say nothing a reader of the format does not know.
    pub(crate) fn take_imports(&self, known: &[&str]) {
        for statement in &self.statements {
            let of_header = match &statement.value {
                Value::Node(node) if statement.predicate == OWL_IMPORTS => {
                    // Some tools import the file, not the ontology.
                    known.contains(&node.strip_suffix(".rdf").unwrap_or(node))
                }
                Value::Node(node) if statement.predicate == RDF_TYPE => {
                    [crate::vocab::OWL_ONTOLOGY, OWL_INDIVIDUAL, OWL_THING].contains(&node.as_str())
                }
                _ => false,
            };
            if of_header {
                statement.taken.set(true);
            }
        }
    }

    /// Everything no reader took, grouped by what it states.
    pub(crate) fn untaken(&self) -> Vec<Foreign> {
        let mut groups: BTreeMap<String, usize> = BTreeMap::new();
        for statement in &self.statements {
            if statement.taken.get() {
                continue;
            }
            let what = match &statement.value {
                Value::Node(class) if statement.predicate == RDF_TYPE => {
                    format!("a node is a <{class}>")
                }
                Value::Node(target) if statement.predicate == OWL_IMPORTS => {
                    format!("it imports <{target}>")
                }
                _ => format!("a node has <{}>", statement.predicate),
            };
            *groups.entry(what).or_default() += 1;
        }
        groups
            .into_iter()
            .map(|(what, count)| {
                Foreign::new(&self.file, format!("{count} statement(s) that {what}"))
            })
            .collect()
    }
}

/// Statements to write, kept in the order they are made.
pub(crate) struct Statements(Vec<Triple>);

impl Statements {
    pub(crate) fn new() -> Self {
        Self(Vec::new())
    }

    /// How many there are.
    pub(crate) fn len(&self) -> usize {
        self.0.len()
    }

    pub(crate) fn node(&mut self, subject: &str, predicate: &str, object: &str) {
        self.0.push(Triple::new(
            NamedNode::new_unchecked(subject),
            NamedNode::new_unchecked(predicate),
            NamedNode::new_unchecked(object),
        ));
    }

    pub(crate) fn is(&mut self, subject: &str, class: &str) {
        self.node(subject, RDF_TYPE, class);
    }

    pub(crate) fn text(&mut self, subject: &str, predicate: &str, text: &str) {
        self.literal(subject, predicate, oxrdf::Literal::new_simple_literal(text));
    }

    pub(crate) fn typed(&mut self, subject: &str, predicate: &str, text: &str, datatype: &str) {
        let datatype =
            NamedNode::new_unchecked(format!("http://www.w3.org/2001/XMLSchema#{datatype}"));
        self.literal(
            subject,
            predicate,
            oxrdf::Literal::new_typed_literal(text, datatype),
        );
    }

    fn literal(&mut self, subject: &str, predicate: &str, literal: oxrdf::Literal) {
        self.0.push(Triple::new(
            NamedNode::new_unchecked(subject),
            NamedNode::new_unchecked(predicate),
            literal,
        ));
    }

    /// The statements as RDF/XML with absolute IRIs, in the order made.
    pub(crate) fn to_rdf_xml(&self, prefixes: &[(&str, &str)]) -> std::io::Result<Vec<u8>> {
        let mut serializer = oxrdfxml::RdfXmlSerializer::new();
        for (prefix, iri) in prefixes {
            serializer = serializer
                .with_prefix(*prefix, *iri)
                .map_err(std::io::Error::other)?;
        }
        let mut writer = serializer.for_writer(Vec::new());
        for triple in &self.0 {
            writer.serialize_triple(triple.as_ref())?;
        }
        let mut bytes = writer.finish()?;
        bytes.push(b'\n');
        Ok(bytes)
    }
}
