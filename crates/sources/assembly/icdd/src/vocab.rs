//! The terms of the two ontologies of ISO 21597-1 this crate reads and
//! writes, as `Container.rdf` and `Linkset.rdf` publish them. Nothing here
//! is a term of our own: a container states what it holds in the standard's
//! terms alone.

/// The Container ontology's IRI, which `index.rdf` imports.
pub const CONTAINER_ONTOLOGY: &str = "https://standards.iso.org/iso/21597/-1/ed-1/en/Container";
/// The Linkset ontology's IRI, which every linkset imports.
pub const LINKSET_ONTOLOGY: &str = "https://standards.iso.org/iso/21597/-1/ed-1/en/Linkset";
/// The value of `ct:conformanceIndicator` of a container of part 1.
pub const CONFORMANCE_INDICATOR: &str = "ICDD-Part1-Container";

pub(crate) const RDF_TYPE: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#type";
pub(crate) const OWL_ONTOLOGY: &str = "http://www.w3.org/2002/07/owl#Ontology";
pub(crate) const OWL_IMPORTS: &str = "http://www.w3.org/2002/07/owl#imports";
pub(crate) const OWL_INDIVIDUAL: &str = "http://www.w3.org/2002/07/owl#NamedIndividual";
pub(crate) const OWL_THING: &str = "http://www.w3.org/2002/07/owl#Thing";

/// A term of the Container ontology.
pub(crate) fn ct(term: &str) -> String {
    format!("{CONTAINER_ONTOLOGY}#{term}")
}

/// A term of the Linkset ontology.
pub(crate) fn ls(term: &str) -> String {
    format!("{LINKSET_ONTOLOGY}#{term}")
}
