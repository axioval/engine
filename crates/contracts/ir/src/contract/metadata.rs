#![allow(missing_docs)]
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct LocalizedText {
    pub default: String,
    #[serde(default)]
    pub translations: BTreeMap<String, String>,
}

impl LocalizedText {
    /// Text with no translations.
    #[must_use]
    pub fn plain(text: impl Into<String>) -> Self {
        Self {
            default: text.into(),
            translations: BTreeMap::new(),
        }
    }
}

/// What an author calls a node of an expression: one text, or a text with
/// translations.
///
/// One text is written as it is, so a document that states no translation
/// keeps its bytes and its digest.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(untagged)]
pub enum Label {
    /// One text for every language.
    Text(String),
    /// A text in the package's own language, with translations: boxed, so an
    /// expression's nodes stay as small as one text leaves them.
    Localized(Box<LocalizedText>),
}

impl Label {
    /// The text in the package's own language: the name a message template
    /// calls the node by (`{clear width}`).
    #[must_use]
    pub fn text(&self) -> &str {
        match self {
            Self::Text(text) => text,
            Self::Localized(text) => &text.default,
        }
    }

    /// The translations it states, by language tag, a blank one being none.
    pub fn translations(&self) -> impl Iterator<Item = (&str, &str)> {
        let stated = match self {
            Self::Text(_) => None,
            Self::Localized(text) => Some(&text.translations),
        };
        stated
            .into_iter()
            .flatten()
            .map(|(tag, text)| (tag.as_str(), text.as_str()))
            .filter(|(_, text)| !text.trim().is_empty())
    }

    /// Whether it calls the node nothing.
    pub(crate) fn is_blank(&self) -> bool {
        self.text().trim().is_empty()
    }
}

impl From<String> for Label {
    fn from(text: String) -> Self {
        Self::Text(text)
    }
}

impl From<&str> for Label {
    fn from(text: &str) -> Self {
        Self::Text(text.to_owned())
    }
}

impl From<LocalizedText> for Label {
    fn from(text: LocalizedText) -> Self {
        Self::Localized(Box::new(text))
    }
}

/// Package identity and presentation metadata.
///
/// `name` and `description` are localized in the normalized MCS contract.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct PackageMetadata {
    pub id: String,
    pub name: LocalizedText,
    pub version: String,
    pub description: Option<LocalizedText>,
    pub repository: Option<String>,
    pub license: Option<String>,
    #[serde(default)]
    pub authors: Vec<String>,
}

/// One external-schema name for a canonical concept.
///
/// `type_system` is the release-bound semantic identity the source adapter
/// declares, for example `https://identifier.buildingsmart.org/uri/buildingsmart/ifc/4`.
/// Binding a concept to source data requires an exact match on it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct ExternalName {
    #[serde(rename = "typeSystem")]
    pub type_system: String,
    pub name: String,
}

/// A bibliographic source a package may cite. Provenance only: it never changes
/// selection, evidence, or outcomes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Source {
    pub id: String,
    pub kind: String,
    pub designation: String,
    pub title: LocalizedText,
    pub publisher: Option<String>,
    pub edition: Option<String>,
    pub publication_date: Option<String>,
    pub url: Option<String>,
}

/// One pinpoint within a cited source.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Locator {
    pub kind: String,
    pub value: String,
}

/// A reference to one package source.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Citation {
    pub id: String,
    pub source_id: String,
    #[serde(default)]
    pub locators: Vec<Locator>,
    pub note: Option<LocalizedText>,
}
