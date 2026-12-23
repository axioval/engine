//! What people call the rules and objects a report names by id.
//!
//! A [`Report`](crate::Report) and its JSON hold ids only: a name is
//! presentation, may change without the outcome changing, and a host may
//! know a better one than the source. So a host hands the sinks a [`Names`]
//! beside the report, and they show each name with the id it stands for.

use std::collections::BTreeMap;

use crate::ObjectId;
use crate::contract::{LocalizedText, RuleFolder, RuleSetPackage};
use crate::wording::Locale;

/// How many of the objects a finding cites a sink for people lists unless its
/// host says otherwise; it counts the rest. Findings of one value shared by
/// thousands of objects cite all the others each, so listing every one makes
/// a page that grows with their square. The report itself holds them all.
pub const CITED: usize = 20;

/// The names of rules and objects, for the sinks' options. Empty by default:
/// a sink given none writes what it wrote before names existed.
///
/// A name is the author's or the model's word. Sinks escape it and never
/// translate it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Names {
    /// The name of each rule, keyed by its id as the report states it, with
    /// its package when several rulesets run.
    pub rules: BTreeMap<String, LocalizedText>,
    /// The name of each object.
    pub objects: BTreeMap<ObjectId, String>,
}

impl Names {
    /// Whether nothing is named.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.rules.is_empty() && self.objects.is_empty()
    }

    /// The name of the rule `id` in `locale`, a translation of a region of it
    /// (`de-AT`) included, else the one its author states without a language;
    /// `None` when none is stated, or it is blank or the id again.
    #[must_use]
    pub fn rule(&self, id: &str, locale: Locale) -> Option<&str> {
        let name = self.rules.get(id)?;
        let translations = &name.translations;
        translations
            .get(locale.tag())
            .into_iter()
            .chain(translations.iter().find_map(|(tag, text)| {
                let language = tag.split(['-', '_']).next()?;
                language.eq_ignore_ascii_case(locale.tag()).then_some(text)
            }))
            .chain([&name.default])
            .find_map(|text| stated(text))
            .filter(|name| *name != id)
    }

    /// The name of `object`; `None` when it has none or it is blank.
    #[must_use]
    pub fn object(&self, object: &ObjectId) -> Option<&str> {
        stated(self.objects.get(object)?)
    }
}

fn stated(name: &str) -> Option<&str> {
    Some(name.trim()).filter(|name| !name.is_empty())
}

/// The names `ruleset` gives its rules, keyed by rule id as written in it. A
/// host running several rulesets qualifies the keys as it qualifies the rule
/// ids.
#[must_use]
pub fn ruleset_names(ruleset: &RuleSetPackage) -> BTreeMap<String, LocalizedText> {
    fn walk(folder: &RuleFolder, names: &mut BTreeMap<String, LocalizedText>) {
        for rule in &folder.rules {
            names.insert(rule.id.clone(), rule.name.clone());
        }
        for child in &folder.folders {
            walk(child, names);
        }
    }
    let mut names = BTreeMap::new();
    walk(&ruleset.root, &mut names);
    names
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rule_is_named_in_the_language_asked_for_where_it_has_it() {
        let name = |default: &str, translations: &[(&str, &str)]| LocalizedText {
            default: default.to_owned(),
            translations: translations
                .iter()
                .map(|(tag, text)| ((*tag).to_owned(), (*text).to_owned()))
                .collect(),
        };
        let names = Names {
            rules: BTreeMap::from([
                ("both".to_owned(), name("Doors", &[("de", " Türen ")])),
                ("region".to_owned(), name("Doors", &[("de-AT", "Türen")])),
                ("german".to_owned(), name("Türen", &[("en", "Doors")])),
                ("blank".to_owned(), name("Doors", &[("de", " ")])),
                ("none".to_owned(), name("", &[])),
                ("id".to_owned(), name("id", &[])),
            ]),
            ..Names::default()
        };
        let called = |id: &str| [Locale::En, Locale::De].map(|locale| names.rule(id, locale));
        assert_eq!(called("both"), [Some("Doors"), Some("Türen")]);
        assert_eq!(called("region"), [Some("Doors"), Some("Türen")]);
        assert_eq!(called("german"), [Some("Doors"), Some("Türen")]);
        assert_eq!(called("blank"), [Some("Doors"), Some("Doors")]);
        assert_eq!(called("none"), [None, None]);
        assert_eq!(called("id"), [None, None]);
        assert_eq!(called("unknown"), [None, None]);
    }
}
