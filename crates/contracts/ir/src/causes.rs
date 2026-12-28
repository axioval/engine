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
    AUTHORED, Argument, BECAUSE, Catalogue, Gaps, Locale, Message, Recording, UNCATALOGUED, Wording,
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
    /// How many of the outcomes the host knows to be open for a fact about the
    /// model data, which its author can put right. None says only that it is
    /// not known for one.
    pub model_data: usize,
    /// The index in [`Report::not_evaluated`] of the first outcome.
    pub first: usize,
    /// The index there of every outcome, in the report's order. The causes
    /// of a report share none and leave none out.
    pub members: Vec<usize>,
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
/// `model_data` says what the host knows for a fact about the model data; it
/// marks a cause and never splits one.
///
/// A cause is one by what it says in English: what differs only in objects,
/// in numbers or in how its message is put together is one cause. Without
/// `words` it is told, and grouped, by the whole message.
#[must_use]
pub fn causes(
    report: &Report,
    words: Option<Words<'_>>,
    model_data: impl Fn(&Blame<'_>) -> bool,
) -> Vec<Cause> {
    let sources = sources(report);
    let mut groups: BTreeMap<String, Group<'_>> = BTreeMap::new();
    for (index, outcome) in report.not_evaluated().iter().enumerate() {
        let wording = wording(outcome, words);
        let told = words.and_then(|words| {
            let message = message(wording.as_deref()?)?;
            let root = Roots {
                words,
                sources: &sources,
            }
            .root(&message);
            let messages: Vec<String> = root
                .path
                .iter()
                .map(|message| words.text(message, Locale::En))
                .collect();
            let blamed = model_data(&Blame {
                outcome,
                cause: messages.last().map_or("", String::as_str),
                messages: &messages,
                objects: root.objects,
            });
            Some((root.key, root.path.last().copied()?.clone(), blamed))
        });
        let (key, exact, blamed) = match told {
            Some((key, message, blamed)) => (key, Exact::Message(message), blamed),
            None => (
                without_ids(&outcome.message, &sources),
                Exact::Text(outcome.message.clone()),
                model_data(&Blame {
                    outcome,
                    cause: &outcome.message,
                    messages: std::slice::from_ref(&outcome.message),
                    objects: BTreeSet::new(),
                }),
            ),
        };
        let group = groups.entry(key).or_insert_with(|| Group {
            stated: exact.clone(),
            alike: true,
            outcomes: 0,
            objects: BTreeSet::new(),
            rules: BTreeSet::new(),
            model_data: 0,
            first: index,
            members: Vec::new(),
        });
        group.alike &= group.stated.text(words) == exact.text(words);
        group.outcomes += 1;
        group.members.push(index);
        group.objects.extend(outcome.scope.object());
        group.rules.insert(outcome.rule_id.to_string());
        group.model_data += usize::from(blamed);
    }
    let mut causes: Vec<Cause> = groups
        .into_values()
        .map(|group| {
            let first = &report.not_evaluated()[group.first];
            let (text, code) = match (group.stated, words) {
                (Exact::Message(message), Some(words)) => {
                    let text = if group.alike {
                        words.text(&message, words.locale)
                    } else {
                        let roots = Roots {
                            words,
                            sources: &sources,
                        };
                        words.text(&roots.core(&message), words.locale)
                    };
                    (text, Some(message.code))
                }
                _ if group.alike => (first.shown_message().to_owned(), None),
                _ => (without_ids(first.shown_message(), &sources), None),
            };
            Cause {
                text,
                code,
                outcomes: group.outcomes,
                objects: group.objects.len(),
                rules: group.rules,
                model_data: group.model_data,
                first: group.first,
                members: group.members,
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

/// What an outcome's cause says exactly.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Exact {
    Message(Message),
    Text(String),
}

impl Exact {
    /// In English.
    fn text(&self, words: Option<Words<'_>>) -> String {
        match (self, words) {
            (Self::Message(message), Some(words)) => words.text(message, Locale::En),
            (Self::Message(message), None) => message.code.clone(),
            (Self::Text(text), _) => text.clone(),
        }
    }
}

struct Group<'a> {
    /// What the first outcome says.
    stated: Exact,
    /// Whether every outcome so far says just that.
    alike: bool,
    outcomes: usize,
    objects: BTreeSet<&'a ObjectId>,
    rules: BTreeSet<String>,
    model_data: usize,
    first: usize,
    members: Vec<usize>,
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
const WHY: [&str; 12] = [
    "cause",
    "causes",
    "detail",
    "doubts",
    "error",
    "message",
    "messages",
    "reason",
    "reasons",
    "refusal",
    "undecided",
    "why",
];

/// The cause of a message: the innermost message it passes on.
struct Root<'a> {
    /// The message, those that pass the cause on, and the cause last.
    path: Vec<&'a Message>,
    /// What the cause says in English, objects and numbers left out.
    key: String,
    /// The objects it names, or the nearest message around it that names any.
    objects: BTreeSet<&'a ObjectId>,
}

/// Finds causes by the words of a catalogue.
struct Roots<'c> {
    words: Words<'c>,
    sources: &'c [String],
}

impl Roots<'_> {
    /// The cause of `message`. Several messages it passes on share theirs, as
    /// a thousand obstacles out of the same model do; causes that differ stay
    /// together a cause of their own.
    fn root<'a>(&self, message: &'a Message) -> Root<'a> {
        let own = || Root {
            path: vec![message],
            key: self.words.text(&self.core(message), Locale::En),
            objects: named(message),
        };
        let mut roots = self
            .passed_on(message)
            .into_iter()
            .map(|cause| self.root(cause));
        let Some(mut first) = roots.next() else {
            return own();
        };
        for root in roots {
            if root.key != first.key {
                return own();
            }
            first.objects.extend(root.objects);
        }
        if first.objects.is_empty() {
            first.objects = named(message);
        }
        first.path.insert(0, message);
        first
    }

    /// The messages `message` gives as why it is so; none where it gives none,
    /// or something else beside them.
    fn passed_on<'a>(&self, message: &'a Message) -> Vec<&'a Message> {
        let sentences = |argument: &'a Argument| {
            self.messages(argument).filter(|causes| {
                !causes.is_empty() && causes.iter().all(|cause| self.is_sentence(cause))
            })
        };
        // Why the objects it is open for cannot be measured, or that nobody
        // knows of one.
        if let Some(argument) = message.arguments.get(BECAUSE) {
            return match argument {
                Argument::List { items, .. }
                    if items
                        .iter()
                        .all(|item| matches!(item, Argument::Message(_))) =>
                {
                    sentences(argument).unwrap_or_default()
                }
                _ => Vec::new(),
            };
        }
        let pattern = self.words.catalogue.english(&message.code);
        // Where the placeholder of `name` stands, with nothing but a part of
        // the same kind behind it: whether `before` accepts what stands ahead.
        let stands = |name: &str, before: fn(&str) -> bool| {
            pattern.is_some_and(|pattern| {
                pattern
                    .split_once(&format!("{{{name}}}"))
                    .is_some_and(|(ahead, after)| {
                        before(ahead) && (after.is_empty() || after.starts_with([';', '{']))
                    })
            })
        };
        let causes_at = |holds: &dyn Fn(&str) -> bool| -> Vec<&Message> {
            message
                .arguments
                .iter()
                .filter(|(name, _)| holds(name))
                .filter_map(|(_, argument)| sentences(argument))
                .flatten()
                .collect()
        };
        // What opens the text is the cause only where nothing is stated as
        // one: `is 6.6 m wide; 7 m, if the bound applies to it: …` opens with
        // what was measured.
        let mut causes = causes_at(&|name| {
            WHY.contains(&name) || stands(name, |ahead: &str| ahead.ends_with(": "))
        });
        if causes.is_empty() {
            causes = causes_at(&|name| stands(name, str::is_empty));
        }
        if !causes.is_empty() {
            return causes;
        }
        // Said in passing: `0 to 6 m² of it are uncovered; 4 counterpart(s)
        // have no readable extent`.
        let mut blaming = Vec::new();
        for argument in message.arguments.values() {
            find_blaming(argument, &mut blaming);
        }
        blaming
    }

    /// What `message` says of its cause: [`ANY`] for each object and number,
    /// and no remark that only states numbers (`, reaching 0.2 m in plan`),
    /// which one outcome has and another has not.
    fn core(&self, message: &Message) -> Message {
        Message {
            code: message.code.clone(),
            arguments: message
                .arguments
                .iter()
                .map(|(name, argument)| (name.clone(), self.blanked(argument)))
                .collect(),
        }
    }

    fn blanked(&self, argument: &Argument) -> Argument {
        let text = |text: &str| Argument::Text {
            text: text.to_owned(),
        };
        match argument {
            argument if self.is_figure(argument) => text(ANY),
            argument if self.is_remark(argument) => text(""),
            Argument::Text { text: words } => text(&without_ids(words, self.sources)),
            Argument::Quoted { text } => Argument::Quoted {
                text: without_ids(text, self.sources),
            },
            Argument::Message(message) => Argument::Message(self.core(message)),
            Argument::List { items, separator } => {
                let mut items: Vec<Argument> = items
                    .iter()
                    .filter(|item| separator.is_empty() || !is_any(item))
                    .map(|item| self.blanked(item))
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

    /// Whether `argument` says only which object or how much, also as a bound
    /// in words: `between 1 m and 2 m`, `at least 3`. `use 3` is a name.
    fn is_figure(&self, argument: &Argument) -> bool {
        // The words of a bound before its figure.
        const BOUND: [&str; 10] = [
            "about", "at", "least", "most", "between", "more", "than", "under", "up", "to",
        ];
        let Argument::Message(message) = argument else {
            return is_any(argument);
        };
        let number = |argument: &Argument| match argument {
            Argument::Number { .. } | Argument::Interval { .. } => true,
            Argument::Message(_) => self.is_figure(argument),
            _ => false,
        };
        !message.arguments.is_empty()
            && message.arguments.values().all(number)
            && self
                .words
                .catalogue
                .english(&message.code)
                .is_some_and(|pattern| {
                    let mut words = pattern
                        .split_whitespace()
                        .skip_while(|word| BOUND.contains(word))
                        .peekable();
                    // Placeholders, their units and `and` or `to`.
                    words.peek().is_some_and(|word| word.starts_with('{'))
                        && words.all(|word| word.contains('{') || word.chars().count() <= 3)
                })
    }

    /// Whether `argument` is a remark after a sentence that states nothing
    /// but figures.
    fn is_remark(&self, argument: &Argument) -> bool {
        let Argument::Message(message) = argument else {
            return false;
        };
        !message.arguments.is_empty()
            && self
                .words
                .catalogue
                .english(&message.code)
                .is_some_and(|pattern| pattern.starts_with([',', ' ', '{']))
            && message
                .arguments
                .values()
                .all(|argument| self.is_figure(argument) || self.is_remark(argument))
            && self.words.text(message, Locale::En).starts_with([',', ' '])
    }

    /// Whether `message` can stand as a cause. One word is a value (`absent`),
    /// and what starts with a colon or a comma part of a sentence.
    fn is_sentence(&self, message: &Message) -> bool {
        self.words
            .catalogue
            .english(&message.code)
            .is_none_or(|text| {
                text.starts_with('{')
                    || text.contains(' ') && !text.starts_with([' ', ':', ';', ',', '('])
            })
    }

    /// The messages `argument` is or lists beside objects and numbers, and
    /// nothing where it holds anything else. What starts with a colon
    /// ([`Self::after_colon`]) stands for the messages it passes on, also where
    /// it ends a sentence, as `no route is proven` and `: {causes}` do written
    /// one after the other.
    fn messages<'a>(&self, argument: &'a Argument) -> Option<Vec<&'a Message>> {
        match argument {
            Argument::Message(message) => match self.after_colon(message) {
                Some(passed_on) => self.messages(passed_on),
                None => Some(vec![message]),
            },
            Argument::List { items, separator } => {
                let mut said = items.iter().filter(|item| !is_any(item));
                if !separator.is_empty() || said.clone().count() == 1 {
                    return said.try_fold(Vec::new(), |mut all, item| {
                        all.extend(self.messages(item)?);
                        Some(all)
                    });
                }
                match items.last()? {
                    Argument::Message(last) => self.messages(self.after_colon(last)?),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    /// The one argument of a message such as `: {why}`.
    fn after_colon<'a>(&self, message: &'a Message) -> Option<&'a Argument> {
        self.words
            .catalogue
            .english(&message.code)?
            .starts_with(": {")
            .then(|| only(message.arguments.values()))?
    }
}

/// The messages within `argument` that name objects to blame.
fn find_blaming<'a>(argument: &'a Argument, found: &mut Vec<&'a Message>) {
    match argument {
        Argument::Message(message) if message.arguments.contains_key(BECAUSE) => {
            found.push(message);
        }
        Argument::Message(message) => {
            for argument in message.arguments.values() {
                find_blaming(argument, found);
            }
        }
        Argument::List { items, .. } => {
            for item in items {
                find_blaming(item, found);
            }
        }
        _ => {}
    }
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
            "clash": "whether the overlap with {object} exceeds {limit} m cannot be decided{reach}{note}",
            "reach": ", reaching {depth} in plan", "between": "between {low} m and {high} m",
            "note": " (within {deviation} m)", "left": "{count} obstacle(s) may stand anywhere",
            "view": "{share} of it is in view{notes}", "notes": "; {note}",
            "route": "no route to {object} is proven", "causes": ": {causes}", "value": "{value}",
            "kernel": "the kernel refused {object}{reason}",
            "wide": "is {width} m wide", "bay": "{measured}; {bound} m, if the bound applies to it: {applies}",
            "open": "{open}; the longest measured is {longest} m",
            "volume": "the volume of {object} is unavailable: {error}", "why": ": {why}",
            "shared": "the volume shared with {outer} is not measured{why}",
            "refused": "the volume kernel refused the mesh"}"#,
        de: r#"{"apart": "das System von {object} liegt {distance} m vom ersten entfernt",
            "proximity": "der Abstand ist nicht verfügbar: {value}; das Paar wurde nicht geprüft",
            "body": "{object} hat einen nicht gemessenen Körper: {reason}",
            "shapeless": "keine Formdarstellung", "absent": "nicht vorhanden",
            "states": "{object} gibt keinen Grenzwert an: {found}",
            "clash": "ob die Überschneidung mit {object} {limit} m überschreitet, ist offen{reach}{note}",
            "reach": ", im Grundriss {depth} tief", "between": "zwischen {low} m und {high} m",
            "note": " (auf {deviation} m)", "left": "{count} Hindernisse können überall stehen",
            "view": "{share} davon sind sichtbar{notes}", "notes": "; {note}",
            "route": "kein Weg nach {object} ist nachgewiesen", "causes": ": {causes}", "value": "{value}",
            "kernel": "der Rechenkern hat {object} abgelehnt{reason}",
            "wide": "ist {width} m breit", "bay": "{measured}; {bound} m, falls die Grenze gilt: {applies}",
            "open": "{open}; die längste gemessene ist {longest} m",
            "volume": "das Volumen von {object} ist nicht verfügbar: {error}", "why": ": {why}",
            "shared": "das mit {outer} geteilte Volumen ist nicht gemessen{why}",
            "refused": "der Volumenkern hat das Netz abgelehnt"}"#,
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
        assert_eq!((english[0].model_data, english[1].model_data), (4, 0));
        // Every outcome is in exactly one cause, the one that counts it.
        assert_eq!(
            english
                .iter()
                .map(|cause| cause.members.clone())
                .collect::<Vec<_>>(),
            [vec![0, 1, 2, 3], vec![4, 5, 6], vec![8, 9], vec![7]]
        );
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
        assert!(
            untold
                .iter()
                .all(|cause| cause.outcomes == cause.members.len()
                    && cause.members.first() == Some(&cause.first))
        );
        let mut members: Vec<usize> = untold
            .iter()
            .flat_map(|cause| cause.members.iter().copied())
            .collect();
        members.sort_unstable();
        assert_eq!(
            members,
            (0..report.not_evaluated().len()).collect::<Vec<_>>()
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

    /// What opens a text is its cause only where the text states none after a
    /// colon: what was measured is none.
    #[test]
    fn what_was_measured_is_no_cause_beside_a_stated_one() {
        let recording = Recording::start();
        let catalogue = Catalogue::compile(&[FILES]).unwrap();
        let shapeless = || "no shape representation".to_owned();
        let report = report(vec![
            (
                "bays",
                object(1).into(),
                crate::message!(
                    "{measured}; {bound} m, if the bound applies to it: {applies}",
                    measured = crate::message!("is {width} m wide", width = 2.4),
                    bound = 2.5,
                    applies = shapeless()
                ),
            ),
            (
                "routes",
                object(2).into(),
                crate::message!(
                    "{open}; the longest measured is {longest} m",
                    open = shapeless(),
                    longest = 12.5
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
            [("no shape representation", 2, 2, 2)]
        );
    }

    /// Both volumes of a pair can be refused, for one reason or for two.
    #[test]
    fn two_refusals_are_one_cause_where_they_give_one_reason() {
        use crate::wording::Listed as _;

        let recording = Recording::start();
        let catalogue = Catalogue::compile(&[FILES]).unwrap();
        let shared = |n: u32, refused: &[(u32, &str)]| {
            let refused: Vec<String> = refused
                .iter()
                .map(|(n, error)| {
                    crate::message!(
                        "the volume of {object} is unavailable: {error}",
                        object = object(*n),
                        error = (*error).to_owned()
                    )
                })
                .collect();
            crate::message!(
                "the volume shared with {outer} is not measured{why}",
                outer = object(n),
                why = crate::message!(": {why}", why = refused.listed("; "))
            )
        };
        let shapeless = "no shape representation";
        let report = report(vec![
            ("in", object(1).into(), shared(5, &[(1, shapeless)])),
            (
                "in",
                object(2).into(),
                shared(6, &[(2, shapeless), (6, shapeless)]),
            ),
            // Mending one body would leave this open for the other.
            (
                "in",
                object(3).into(),
                shared(
                    7,
                    &[(3, shapeless), (7, "the volume kernel refused the mesh")],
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
                ("no shape representation", 2, 2, 1),
                (
                    "the volume shared with ifc-step:a 1.ifc/#7 is not measured: the volume of \
                     ifc-step:a 1.ifc/#3 is unavailable: \
                     no shape representation; the volume of ifc-step:a 1.ifc/#7 is unavailable: the volume kernel \
                     refused the mesh",
                    1,
                    1,
                    1
                ),
            ]
        );
    }

    /// Objects that cannot be measured bring their own cause along, however
    /// many stand behind one count; an object without one, or two causes,
    /// leave the outcome a cause of its own.
    #[test]
    fn an_outcome_open_for_other_objects_counts_under_their_cause() {
        use crate::wording::{because_of, note_cause};

        let recording = Recording::start();
        let catalogue = Catalogue::compile(&[FILES]).unwrap();
        let shapeless = "no shape representation";
        let moved = crate::message!(
            "the frame of {object} lies {distance} m from the first",
            object = object(90),
            distance = 18.85
        );
        for n in 10..20 {
            note_cause(&object(n), &moved);
        }
        note_cause(&object(20), shapeless);
        let left = |count: u32, objects: &[u32]| {
            let objects: Vec<ObjectId> = objects.iter().copied().map(object).collect();
            because_of(
                crate::message!("{count} obstacle(s) may stand anywhere", count),
                &objects,
            )
        };
        let view = |note: String| {
            crate::message!(
                "{share} of it is in view{notes}",
                share = 0.5,
                notes = crate::message!("; {note}", note)
            )
        };
        let ten: Vec<u32> = (10..20).collect();
        let report = report(vec![
            ("one", object(1).into(), left(10, &ten)),
            ("two", object(2).into(), view(left(1, &[11]))),
            // Another cause among them, and nobody knows why.
            ("one", object(3).into(), left(2, &[12, 20])),
            ("one", object(4).into(), left(3, &[12, 30])),
        ]);
        let words = Words {
            catalogue: &catalogue,
            recording: Some(&recording),
            locale: Locale::En,
        };
        let causes = causes(&report, Some(words), |blame| blame.cause.contains("18.85"));
        assert_eq!(
            told(&causes),
            [
                (
                    "the frame of ifc-step:a 1.ifc/#90 lies 18.85 m from the first",
                    2,
                    2,
                    2
                ),
                ("… obstacle(s) may stand anywhere", 2, 2, 1),
            ]
        );
        assert_eq!((causes[0].model_data, causes[1].model_data), (2, 0));
        // What an outcome is open for is stated to a host, too.
        let wording = catalogue.word(&recording, &left(1, &[11]), None, &mut Gaps::default());
        assert!(wording.arguments.contains_key(BECAUSE), "{wording:?}");
        assert_eq!(wording.code, "left");
    }

    /// What differs in figures alone is one cause, however they are put and
    /// whatever the host knows of either.
    #[test]
    fn a_cause_told_with_other_figures_is_one() {
        let recording = Recording::start();
        let catalogue = Catalogue::compile(&[FILES]).unwrap();
        let clash = |n, reach: String, note: String| {
            crate::message!(
                "whether the overlap with {object} exceeds {limit} m cannot be decided{reach}{note}",
                object = object(n),
                limit = 0.1,
                reach,
                note
            )
        };
        let reach = |depth: String| crate::message!(", reaching {depth} in plan", depth);
        let between = crate::message!("between {low} m and {high} m", low = 1, high = 2);
        let note = crate::message!(" (within {deviation} m)", deviation = 0.01);
        let report = report(vec![
            (
                "clash",
                object(1).into(),
                clash(2, String::new(), String::new()),
            ),
            ("clash", object(2).into(), clash(3, reach(between), note)),
            (
                "clash",
                object(3).into(),
                clash(4, reach("0.3 m".to_owned()), String::new()),
            ),
        ]);
        let words = Words {
            catalogue: &catalogue,
            recording: Some(&recording),
            locale: Locale::De,
        };
        let causes = causes(&report, Some(words), |blame| blame.cause.contains("#2"));
        assert_eq!(
            told(&causes)[0],
            (
                "ob die Überschneidung mit … … m überschreitet, ist offen",
                2,
                2,
                1
            )
        );
        assert_eq!(causes[0].model_data, 1);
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
        assert!(causes[0].code.is_none() && causes[1].model_data == 1);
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
