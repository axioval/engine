//! Why outcomes were not evaluated, summed up by cause.
//!
//! A check of a large model leaves thousands of outcomes open for a few
//! dozen causes. [`causes`] groups them, so a reader learns what to do about
//! them; every sink and host shows the same groups.
//!
//! The cause is the innermost message a refusal passes on: `proximity to #7
//! could not be measured: #7 has no shape representation` counts under the
//! latter, whichever rule and object it left open. It is read from the
//! outcome's [`Wording`], by code, with the objects and numbers among its
//! arguments left out. An outcome without one is grouped by its text with
//! ids and numbers taken out.
//!
//! No outcome is left out or counted twice: the [`Cause::outcomes`] add up
//! to the outcomes the report holds.

use std::collections::{BTreeMap, BTreeSet};

use crate::wording::{
    AUTHORED, Argument, Catalogue, Gaps, Locale, Message, Recording, UNCATALOGUED, Wording,
};
use crate::{NotEvaluated, ObjectId, Report};

/// What stands in a cause's text where its outcomes differ: an object, a
/// number.
pub const ANY: &str = "…";

/// One cause, and what it leaves open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cause {
    /// What it is, in the language asked for, [`ANY`] for each object and
    /// number its outcomes do not share.
    pub text: String,
    /// The code of its message, when it was noted.
    pub code: Option<String>,
    /// How many outcomes it leaves open.
    pub outcomes: usize,
    /// How many objects those are about; an outcome about no object counts
    /// none.
    pub objects: usize,
    /// The rules they are of, by id as the report states it.
    pub rules: BTreeSet<String>,
    /// Whether the host knows it for a fact about the model data, which its
    /// author can put right. `false` says only that it is not known for one.
    pub model_data: bool,
    /// The index in [`Report::not_evaluated`] of the first outcome.
    pub first: usize,
}

/// What an outcome is judged by when a host tells whether its cause is model
/// data.
#[derive(Debug)]
pub struct Blame<'a> {
    /// The outcome.
    pub outcome: &'a NotEvaluated,
    /// The cause in English, its objects and numbers as stated.
    pub cause: &'a str,
    /// The messages that pass it on, the outcome's own first, and the cause
    /// itself last, in English.
    pub messages: &'a [String],
    /// The objects the cause names, or the nearest message around it that
    /// names any. Empty when the outcome has no wording.
    pub objects: BTreeSet<&'a ObjectId>,
}

/// The causes a sink shows for `report`: the ones its host summed up, where
/// they account for every outcome, or else its own, so no table of causes
/// ever hides an outcome.
#[must_use]
pub fn accounted(report: &Report, summed: &[Cause]) -> Vec<Cause> {
    let outcomes: usize = summed.iter().map(|cause| cause.outcomes).sum();
    if outcomes == report.not_evaluated().len() {
        summed.to_vec()
    } else {
        causes(report, None, |_| false)
    }
}

/// The words causes are told in.
#[derive(Clone, Copy, Debug)]
pub struct Words<'a> {
    /// The catalogue the messages have their codes from.
    pub catalogue: &'a Catalogue,
    /// The recording held while the report was computed, for one whose
    /// outcomes carry no [`Wording`].
    pub recording: Option<&'a Recording>,
    /// The language of [`Cause::text`].
    pub locale: Locale,
}

/// What `report` did not evaluate, by cause: the one leaving the most
/// outcomes open first, then the one leaving the most objects, then by text.
/// `model_data` says what the host knows for a fact about the model data;
/// causes it tells apart are listed apart.
///
/// Without `words` a cause still counts by code where its outcomes carry a
/// [`Wording`], but is told by the whole message of its first one.
#[must_use]
pub fn causes(
    report: &Report,
    words: Option<Words<'_>>,
    model_data: impl Fn(&Blame<'_>) -> bool,
) -> Vec<Cause> {
    let sources = sources(report);
    let mut groups: BTreeMap<(Key, bool), Group<'_>> = BTreeMap::new();
    for (index, outcome) in report.not_evaluated().iter().enumerate() {
        let wording = wording(outcome, words);
        let message = wording.as_deref().and_then(message);
        let (key, exact, blamed) = match &message {
            Some(message) => {
                let chain = chain(message, words.map(|words| words.catalogue));
                let innermost = chain.last().copied().unwrap_or(message);
                let messages: Vec<String> = words.map_or_else(
                    || vec![outcome.message.clone()],
                    |words| {
                        chain
                            .iter()
                            .map(|message| words.text(message, Locale::En))
                            .collect()
                    },
                );
                let blame = Blame {
                    outcome,
                    cause: messages.last().map_or("", String::as_str),
                    messages: &messages,
                    objects: chain
                        .iter()
                        .rev()
                        .map(|message| named(message))
                        .find(|named| !named.is_empty())
                        .unwrap_or_default(),
                };
                let blamed = model_data(&blame);
                (
                    Key::Message(blank(innermost, &sources)),
                    Exact::Message(innermost.clone()),
                    blamed,
                )
            }
            None => (
                Key::Text(without_ids(&outcome.message, &sources)),
                Exact::Text(outcome.message.clone()),
                model_data(&Blame {
                    outcome,
                    cause: &outcome.message,
                    messages: std::slice::from_ref(&outcome.message),
                    objects: BTreeSet::new(),
                }),
            ),
        };
        let group = groups.entry((key, blamed)).or_insert_with(|| Group {
            exact: Some(exact.clone()),
            outcomes: 0,
            objects: BTreeSet::new(),
            rules: BTreeSet::new(),
            first: index,
        });
        if group.exact.as_ref() != Some(&exact) {
            group.exact = None;
        }
        group.outcomes += 1;
        group.objects.extend(outcome.scope.object());
        group.rules.insert(outcome.rule_id.to_string());
    }
    let mut causes: Vec<Cause> = groups
        .into_iter()
        .map(|((key, model_data), group)| {
            let first = &report.not_evaluated()[group.first];
            let whole = || match group.exact {
                Some(_) => first.shown_message().to_owned(),
                None => without_ids(first.shown_message(), &sources),
            };
            let text = match (&group.exact, &key, words) {
                (Some(Exact::Message(message)), _, Some(words))
                | (None, Key::Message(message), Some(words)) => words.text(message, words.locale),
                _ => whole(),
            };
            Cause {
                text,
                code: match key {
                    Key::Message(message) => Some(message.code),
                    Key::Text(_) => None,
                },
                outcomes: group.outcomes,
                objects: group.objects.len(),
                rules: group.rules,
                model_data,
                first: group.first,
            }
        })
        .collect();
    causes.sort_by(|one, other| {
        (other.outcomes, other.objects, &one.text, one.first).cmp(&(
            one.outcomes,
            one.objects,
            &other.text,
            other.first,
        ))
    });
    causes
}

impl Words<'_> {
    fn text(&self, message: &Message, locale: Locale) -> String {
        self.catalogue.text(
            &message.code,
            &message.arguments,
            locale,
            &mut BTreeSet::new(),
        )
    }
}

/// What outcomes of one cause share.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Key {
    Message(Message),
    Text(String),
}

/// What an outcome's cause says exactly.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Exact {
    Message(Message),
    Text(String),
}

struct Group<'a> {
    /// What every outcome so far says alike.
    exact: Option<Exact>,
    outcomes: usize,
    objects: BTreeSet<&'a ObjectId>,
    rules: BTreeSet<String>,
    first: usize,
}

/// The outcome's wording, or the one the recording has for it.
fn wording<'a>(
    outcome: &'a NotEvaluated,
    words: Option<Words<'_>>,
) -> Option<std::borrow::Cow<'a, Wording>> {
    if let Some(wording) = &outcome.wording {
        return Some(std::borrow::Cow::Borrowed(wording));
    }
    let words = words?;
    let recording = words.recording?;
    let wording = words
        .catalogue
        .word(recording, &outcome.message, None, &mut Gaps::default());
    Some(std::borrow::Cow::Owned(wording))
}

/// What `wording` says, unless nobody noted how its text is composed.
fn message(wording: &Wording) -> Option<Message> {
    (!matches!(wording.code.as_str(), UNCATALOGUED | AUTHORED)).then(|| Message {
        code: wording.code.clone(),
        arguments: wording.arguments.clone(),
    })
}

/// Placeholders that hold why what stands before them is so.
const WHY: [&str; 7] = [
    "cause", "detail", "error", "message", "reason", "refusal", "why",
];

/// `message` and the messages it passes on, each the cause of the one before.
fn chain<'a>(message: &'a Message, catalogue: Option<&Catalogue>) -> Vec<&'a Message> {
    let mut chain = vec![message];
    loop {
        let message = chain[chain.len() - 1];
        let pattern = catalogue.and_then(|catalogue| catalogue.english(&message.code));
        let causes = message.arguments.iter().filter_map(|(name, argument)| {
            let passed_on = WHY.contains(&name.as_str())
                || pattern.is_some_and(|pattern| {
                    pattern
                        .split_once(&format!("{{{name}}}"))
                        .is_some_and(|(before, after)| {
                            (before.is_empty() || before.ends_with(": "))
                                && (after.is_empty() || after.starts_with([';', '{']))
                        })
                });
            let cause = only_message(argument, catalogue)?;
            // One word is a value (`absent`), and what starts with a colon
            // or a comma part of a sentence; neither is a cause.
            let sentence = catalogue
                .and_then(|catalogue| catalogue.english(&cause.code))
                .is_none_or(|text| {
                    text.starts_with('{')
                        || text.contains(' ') && !text.starts_with([' ', ':', ';', ',', '('])
                });
            (passed_on && sentence).then_some(cause)
        });
        // Several causes are one of their own.
        let Some(cause) = only(causes) else {
            return chain;
        };
        chain.push(cause);
    }
}

/// The one message `argument` is or lists beside objects and numbers. What
/// starts with a colon ([`after_colon`]) stands for the message it passes on,
/// also where it ends a sentence, as `no route is proven` and `: {causes}` do
/// written one after the other.
fn only_message<'a>(argument: &'a Argument, catalogue: Option<&Catalogue>) -> Option<&'a Message> {
    match argument {
        Argument::Message(message) => match after_colon(message, catalogue) {
            Some(passed_on) => only_message(passed_on, catalogue),
            None => Some(message),
        },
        Argument::List { items, .. } => {
            if let Some(item) = only(items.iter().filter(|item| !is_any(item))) {
                return only_message(item, catalogue);
            }
            match items.last()? {
                Argument::Message(last) => only_message(after_colon(last, catalogue)?, catalogue),
                _ => None,
            }
        }
        _ => None,
    }
}

/// The one argument of a message such as `: {why}`.
fn after_colon<'a>(message: &'a Message, catalogue: Option<&Catalogue>) -> Option<&'a Argument> {
    catalogue?
        .english(&message.code)?
        .starts_with(": {")
        .then(|| only(message.arguments.values()))?
}

/// The item of `items` where there is one alone.
fn only<T>(mut items: impl Iterator<Item = T>) -> Option<T> {
    items.next().filter(|_| items.next().is_none())
}

/// Whether `argument` says only which object or how much.
fn is_any(argument: &Argument) -> bool {
    match argument {
        Argument::Number { .. } | Argument::Interval { .. } | Argument::Object { .. } => true,
        Argument::List { items, .. } => items.iter().all(is_any),
        _ => false,
    }
}

/// The objects `message` names itself, not in a message it passes on.
fn named(message: &Message) -> BTreeSet<&ObjectId> {
    fn walk<'a>(argument: &'a Argument, named: &mut BTreeSet<&'a ObjectId>) {
        match argument {
            Argument::Object { object } => {
                named.insert(object);
            }
            Argument::List { items, .. } => {
                for item in items {
                    walk(item, named);
                }
            }
            _ => {}
        }
    }
    let mut named = BTreeSet::new();
    for argument in message.arguments.values() {
        walk(argument, &mut named);
    }
    named
}

/// `message` with [`ANY`] for each object and number.
fn blank(message: &Message, sources: &[String]) -> Message {
    Message {
        code: message.code.clone(),
        arguments: message
            .arguments
            .iter()
            .map(|(name, argument)| (name.clone(), blanked(argument, sources)))
            .collect(),
    }
}

fn blanked(argument: &Argument, sources: &[String]) -> Argument {
    match argument {
        argument if is_any(argument) => Argument::Text {
            text: ANY.to_owned(),
        },
        Argument::Text { text } => Argument::Text {
            text: without_ids(text, sources),
        },
        Argument::Quoted { text } => Argument::Quoted {
            text: without_ids(text, sources),
        },
        Argument::Message(message) => Argument::Message(blank(message, sources)),
        Argument::List { items, separator } => {
            let mut items: Vec<Argument> = items
                .iter()
                .filter(|item| separator.is_empty() || !is_any(item))
                .map(|item| blanked(item, sources))
                .collect();
            if !separator.is_empty() {
                // Which of its causes comes first, or how often, says
                // nothing; parts of one sentence keep their order.
                items.sort();
                items.dedup();
            }
            Argument::List {
                items,
                separator: separator.clone(),
            }
        }
        argument => argument.clone(),
    }
}

/// The sources the report names, as they stand before an object's own id in
/// a text (`system:document/`), the longest first.
fn sources(report: &Report) -> Vec<String> {
    let mut sources: Vec<String> = report
        .not_evaluated()
        .iter()
        .filter_map(|outcome| outcome.scope.source())
        .chain(
            report
                .findings()
                .iter()
                .filter_map(|finding| finding.scope.source()),
        )
        .collect::<BTreeSet<_>>()
        .into_iter()
        .map(|source| format!("{source}/"))
        .collect();
    sources.sort_by_key(|source| std::cmp::Reverse(source.len()));
    sources
}

/// `text` with [`ANY`] for every object of `sources`, every `#12` and every
/// number that stands by itself.
fn without_ids(text: &str, sources: &[String]) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    let word = |next: char| next.is_alphanumeric() || next == '_';
    while let Some(next) = rest.chars().next() {
        let before = out.chars().next_back();
        let apart = !before.is_some_and(word);
        let length = sources
            .iter()
            .find(|source| apart && rest.starts_with(source.as_str()))
            .map(|source| {
                let id = &rest[source.len()..];
                source.len()
                    + id.find(|next: char| next.is_whitespace() || ",;:()`'\"“".contains(next))
                        .unwrap_or(id.len())
            })
            .or_else(|| {
                let id = rest.strip_prefix('#')?;
                let digits = id.bytes().take_while(u8::is_ascii_digit).count();
                (digits > 0).then_some(digits + 1)
            })
            .or_else(|| {
                // `W-12` is a name.
                let apart = apart && !matches!(before, Some('-' | '.' | '/'));
                apart.then(|| number(rest)).flatten()
            });
        let Some(length) = length else {
            out.push(next);
            rest = &rest[next.len_utf8()..];
            continue;
        };
        // `…, …` lists the same as `…`.
        let listed = out
            .strip_suffix(", ")
            .and_then(|out| out.strip_suffix(ANY))
            .map(str::len);
        out.truncate(listed.unwrap_or(out.len()));
        out.push_str(ANY);
        rest = &rest[length..];
    }
    out
}

/// How long the number is that `text` starts with, unless it runs on into a
/// word: `-12`, `0.5`, `1,5`, `1e-9`.
fn number(text: &str) -> Option<usize> {
    let bytes = text.as_bytes();
    let digits = |from: usize| {
        bytes[from.min(bytes.len())..]
            .iter()
            .take_while(|byte| byte.is_ascii_digit())
            .count()
    };
    let sign = usize::from(bytes.first() == Some(&b'-'));
    let mut end = sign + digits(sign);
    if end == sign {
        return None;
    }
    while matches!(bytes.get(end), Some(b'.' | b',')) && digits(end + 1) > 0 {
        end += 1 + digits(end + 1);
    }
    if matches!(bytes.get(end), Some(b'e' | b'E')) {
        let sign = usize::from(matches!(bytes.get(end + 1), Some(b'-' | b'+')));
        let exponent = digits(end + 1 + sign);
        if exponent > 0 {
            end += 1 + sign + exponent;
        }
    }
    (!text[end..].starts_with(|next: char| next.is_alphanumeric() || next == '_')).then_some(end)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wording::CatalogueFiles;
    use crate::{NotEvaluatedReason, RuleId, Scope, SourceId};

    const FILES: CatalogueFiles = CatalogueFiles {
        owner: "test",
        en: r#"{"apart": "the frame of {object} lies {distance} m from the first",
            "proximity": "proximity is unavailable: {value}; the pair was not checked",
            "body": "{object} has a body that was not measured: {reason}",
            "shapeless": "no shape representation", "absent": "absent",
            "states": "{object} states no limit: {found}",
            "route": "no route to {object} is proven", "causes": ": {causes}", "value": "{value}",
            "kernel": "the kernel refused {object}{reason}"}"#,
        de: r#"{"apart": "das System von {object} liegt {distance} m vom ersten entfernt",
            "proximity": "der Abstand ist nicht verfügbar: {value}; das Paar wurde nicht geprüft",
            "body": "{object} hat einen nicht gemessenen Körper: {reason}",
            "shapeless": "keine Formdarstellung", "absent": "nicht vorhanden",
            "states": "{object} gibt keinen Grenzwert an: {found}",
            "route": "kein Weg nach {object} ist nachgewiesen", "causes": ": {causes}", "value": "{value}",
            "kernel": "der Rechenkern hat {object} abgelehnt{reason}"}"#,
    };

    fn object(n: u32) -> ObjectId {
        ObjectId::new(
            SourceId::new("ifc-step", "a 1.ifc").unwrap(),
            format!("#{n}"),
        )
        .unwrap()
    }

    fn report(outcomes: Vec<(&str, Scope, String)>) -> Report {
        Report {
            not_evaluated: outcomes
                .into_iter()
                .map(|(rule, scope, message)| NotEvaluated {
                    rule_id: RuleId::new(rule).unwrap(),
                    scope,
                    reason: NotEvaluatedReason::IncompleteEvidence,
                    message,
                    location: None,
                    explanation: None,
                    wording: None,
                })
                .collect(),
            ..Report::default()
        }
    }

    fn told(causes: &[Cause]) -> Vec<(&str, usize, usize, usize)> {
        causes
            .iter()
            .map(|cause| {
                (
                    cause.text.as_str(),
                    cause.outcomes,
                    cause.objects,
                    cause.rules.len(),
                )
            })
            .collect()
    }

    #[test]
    #[allow(clippy::too_many_lines)] // One case after another.
    fn an_outcome_counts_under_the_innermost_message_it_passes_on() {
        let recording = Recording::start();
        let catalogue = Catalogue::compile(&[FILES]).unwrap();
        let shapeless = || "no shape representation".to_owned();
        let unmeasured = |n| {
            crate::message!(
                "{object} has a body that was not measured: {reason}",
                object = object(n),
                reason = shapeless()
            )
        };
        let proximity = |value: String| {
            crate::message!(
                "proximity is unavailable: {value}; the pair was not checked",
                value
            )
        };
        let apart = |n, distance: f64| {
            crate::message!(
                "the frame of {object} lies {distance} m from the first",
                object = object(n),
                distance
            )
        };
        let states = |n, found: &str| {
            crate::message!(
                "{object} states no limit: {found}",
                object = object(n),
                found = found.to_owned()
            )
        };
        let of = |n| Scope::from(object(n));
        let mut report = report(vec![
            // Open for another object, for itself, and for the project.
            ("near", of(1), unmeasured(7)),
            ("near", of(2), proximity(unmeasured(8))),
            ("clash", of(2), shapeless()),
            ("count", Scope::Project, shapeless()),
            // The same distance of two objects.
            ("frame", of(1), apart(1, 18.85)),
            ("frame", of(1), apart(1, 18.85)),
            ("frame", of(2), apart(2, 18.85)),
            // One word is no cause of its own.
            ("limit", of(1), states(1, "absent")),
            (
                "text",
                of(1),
                "nobody noted #1 of ifc-step:a 1.ifc/#1".to_owned(),
            ),
            (
                "text",
                of(2),
                "nobody noted #2 of ifc-step:a 1.ifc/#2".to_owned(),
            ),
        ]);
        let words = |locale| {
            Some(Words {
                catalogue: &catalogue,
                recording: Some(&recording),
                locale,
            })
        };
        let known = |blame: &Blame<'_>| blame.cause == "no shape representation";
        let english = causes(&report, words(Locale::En), known);
        assert_eq!(
            told(&english),
            [
                ("no shape representation", 4, 2, 3),
                ("the frame of … lies … m from the first", 3, 2, 1),
                ("nobody noted … of …", 2, 2, 1),
                ("ifc-step:a 1.ifc/#1 states no limit: absent", 1, 1, 1),
            ]
        );
        assert_eq!(
            english.iter().map(|cause| cause.first).collect::<Vec<_>>(),
            [0, 4, 8, 7]
        );
        assert!(english[0].model_data && !english[1].model_data);
        let german = causes(&report, words(Locale::De), known);
        assert_eq!(
            told(&german),
            [
                ("keine Formdarstellung", 4, 2, 3),
                ("das System von … liegt … m vom ersten entfernt", 3, 2, 1),
                ("nobody noted … of …", 2, 2, 1),
                (
                    "ifc-step:a 1.ifc/#1 gibt keinen Grenzwert an: nicht vorhanden",
                    1,
                    1,
                    1
                ),
            ]
        );
        // The causes of a report worded before are the same, whoever holds
        // no recording any more.
        report.word(&recording, &catalogue, Some(Locale::De));
        drop(recording);
        let saved = Some(Words {
            catalogue: &catalogue,
            recording: None,
            locale: Locale::De,
        });
        assert_eq!(causes(&report, saved, known), german);
        // Without the catalogue they are told by a whole message.
        let untold = causes(&report, None, |_| false);
        assert_eq!(
            untold.iter().map(|cause| cause.outcomes).sum::<usize>(),
            report.not_evaluated().len()
        );
        assert!(
            untold
                .iter()
                .any(|cause| cause.code.as_deref() == Some("shapeless") && cause.outcomes == 3)
        );
    }

    /// Two parts of one sentence: what is open, and why.
    #[test]
    fn a_cause_after_a_colon_is_found_and_a_sentence_keeps_its_order() {
        use crate::wording::{Listed as _, concat};

        let recording = Recording::start();
        let catalogue = Catalogue::compile(&[FILES]).unwrap();
        let route = |n, causes: &[&str]| {
            let route = crate::message!("no route to {object} is proven", object = object(n));
            let causes = crate::message!(": {causes}", causes = causes.listed("; "));
            concat(&[&route, &causes])
        };
        let apart = "nobody noted this";
        let shapeless = "no shape representation";
        let report = report(vec![
            ("route", object(1).into(), route(1, &[shapeless])),
            ("route", object(2).into(), route(2, &[shapeless, apart])),
            ("route", object(3).into(), route(3, &[apart, shapeless])),
            // The colon belongs to what is passed on.
            (
                "kernel",
                object(4).into(),
                crate::message!(
                    "the kernel refused {object}{reason}",
                    object = object(4),
                    reason = crate::message!(": {causes}", causes = shapeless.to_owned())
                ),
            ),
        ]);
        let words = Words {
            catalogue: &catalogue,
            recording: Some(&recording),
            locale: Locale::En,
        };
        assert_eq!(
            told(&causes(&report, Some(words), |_| false)),
            [
                (
                    "no route to … is proven: nobody noted this; no shape representation",
                    2,
                    2,
                    1
                ),
                ("no shape representation", 2, 2, 2),
            ]
        );
    }

    #[test]
    fn a_report_nobody_noted_is_grouped_by_its_texts() {
        let of = |n| Scope::from(object(n));
        let say = |n: u32| format!("ifc-step:a 1.ifc/#{n} is {n}.5 m from #9, #8 (Set_1.Of2)");
        let report = report(vec![
            ("one", of(1), say(1)),
            ("two", of(2), say(2)),
            ("two", of(2), "no concept #a".to_owned()),
        ]);
        let causes = causes(&report, None, |blame| blame.cause.starts_with("no concept"));
        assert_eq!(
            told(&causes),
            [
                ("… is … m from … (Set_1.Of2)", 2, 2, 2),
                ("no concept #a", 1, 1, 1)
            ]
        );
        assert!(causes[0].code.is_none() && causes[1].model_data);
        // Causes that miss an outcome are not shown.
        assert_eq!(accounted(&report, &causes), causes);
        assert_eq!(accounted(&report, &causes[..1]).len(), 2);
    }

    #[test]
    fn numbers_are_taken_out_and_names_with_digits_stay() {
        for (text, left) in [
            ("-1.5 m, 1e-9 m², 1,5 m; Ø3", "… m, … m², … m; Ø3"),
            ("(4 of 5), 2x W-12 a_3", "(… of …), 2x W-12 a_3"),
            ("#12, #13, #14 and #a", "… and #a"),
        ] {
            assert_eq!(without_ids(text, &[]), left);
        }
    }
}
