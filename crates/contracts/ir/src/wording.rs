//! What a message says, apart from the language it says it in.
//!
//! Every message the engine words is a pattern of a catalogue with its
//! placeholders filled: [`message!`](crate::message) words one, a template's
//! texts are worded alike, and [`shown`] and [`Listed`] word the numbers and
//! lists within them. The result is the English text, a `String` as any
//! other. While a [`Recording`] is held each also notes which pattern and
//! arguments a text came of, keyed by the text itself, so a message that was
//! passed on, cut out of another or nested in one is still known by what it
//! says. A [`Report`] is worded from those notes
//! ([`Report::word`]): each outcome gains its [`Wording`], a stable code and
//! typed arguments, and, for a [`Locale`], the text in that language.
//!
//! Without a recording nothing is noted: a message costs its formatting and
//! one relaxed load.
//!
//! The notes are the process's, not a thread's: a refusal is worded by an
//! adapter while a model is read and reported by a rule on another thread.
//! Runs sharing them never disturb each other, since a note says how a text
//! is composed, whoever words it. ADR 0007 records the design.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::{self, Display};
use std::str::FromStr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::contract::Label;
use crate::renumbering::Renumbering;
use crate::{Date, DateTime, ObjectId, Report, RuleId, SourceId};

/// The code of a message a rule's author wrote: its one argument, `text`,
/// is that message, in the language the author chose.
pub const AUTHORED: &str = "authored";
/// The code of an English text no catalogue knows, `text` its argument.
pub const UNCATALOGUED: &str = "uncatalogued";
/// The argument of [`AUTHORED`] and [`UNCATALOGUED`].
const TEXT: &str = "text";

/// A language messages are worded in.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Locale {
    /// English: the canonical text of every message.
    En,
    /// German, numbers with a decimal comma.
    De,
}

impl Locale {
    /// Every language a catalogue holds.
    pub const ALL: [Self; 2] = [Self::En, Self::De];

    /// The language's BCP 47 tag, `en` or `de`.
    #[must_use]
    pub const fn tag(self) -> &'static str {
        match self {
            Self::En => "en",
            Self::De => "de",
        }
    }

    /// A number written with a decimal point, as the language writes it.
    pub(crate) fn number(self, value: &str) -> String {
        match self {
            Self::En => value.to_owned(),
            Self::De => value.replace('.', ","),
        }
    }

    /// What stands between a number and its unit.
    fn before_unit(self, unit: &str) -> &'static str {
        match (self, unit) {
            (_, "°") | (Self::En, "%") => "",
            _ => " ",
        }
    }

    fn quantity(self, value: &str, unit: Option<&str>) -> String {
        let value = self.number(value);
        match unit {
            Some(unit) => format!("{value}{}{unit}", self.before_unit(unit)),
            None => value,
        }
    }
}

impl Display for Locale {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.tag())
    }
}

/// A language no catalogue holds.
#[derive(Clone, Debug, Error, PartialEq, Eq)]
#[error("no messages in the language `{0}`: use `en` or `de`")]
pub struct UnknownLocale(String);

impl FromStr for Locale {
    type Err = UnknownLocale;
    fn from_str(tag: &str) -> Result<Self, UnknownLocale> {
        Self::ALL
            .into_iter()
            .find(|locale| locale.tag() == tag)
            .ok_or_else(|| UnknownLocale(tag.to_owned()))
    }
}

/// One argument of a [`Wording`].
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum Argument {
    /// A number with the digits the English text shows, a decimal point
    /// before its decimals, and its unit if it has one.
    Number {
        value: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        unit: Option<String>,
    },
    /// A value known only to lie between two bounds.
    Interval {
        lower: String,
        upper: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        unit: Option<String>,
    },
    /// An object, by its identity.
    Object { object: ObjectId },
    /// Words of the model, of a package or of a host, or a name the engine
    /// gives a parameter: never translated.
    Text { text: String },
    /// A name a package's author gives in several languages: `text` as the
    /// English message shows it, `translations` by language tag. A message
    /// in a language none of them is in shows `default`, the text in the
    /// package's own language.
    Named {
        text: String,
        default: String,
        translations: BTreeMap<String, String>,
    },
    /// What a library the engine calls says, in that library's words: a
    /// translation quotes it and says so.
    Quoted { text: String },
    /// A message within the message, such as the cause of a refusal.
    Message(Message),
    /// Several arguments, `separator` between them.
    List {
        items: Vec<Argument>,
        separator: String,
    },
}

/// A code of the catalogues and the arguments its placeholders take, by
/// name.
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Message {
    pub code: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub arguments: BTreeMap<String, Argument>,
}

impl Message {
    fn of_text(code: &str, text: &str) -> Self {
        Self {
            code: code.to_owned(),
            arguments: BTreeMap::from([(
                TEXT.to_owned(),
                Argument::Text {
                    text: text.to_owned(),
                },
            )]),
        }
    }
}

/// What an outcome's message says: its code and arguments, and its text in
/// the language a host asked for.
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Wording {
    /// The pattern's stable code in the catalogues.
    pub code: String,
    /// What fills the pattern's placeholders, by name.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub arguments: BTreeMap<String, Argument>,
    /// The text in another language, when the host asked for one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub translation: Option<Translation>,
}

/// A message's text in one language.
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Translation {
    pub locale: Locale,
    pub message: String,
}

// ---------------------------------------------------------------------------
// Wording a message
// ---------------------------------------------------------------------------

/// Words a message: the pattern with its placeholders filled, as `format!`
/// writes it, noted while a [`Recording`] is held.
///
/// The pattern is the English text of the crate's message catalogue
/// (`messages/en.json`), which gives it its code; `messages/de.json` holds
/// its German text. Every placeholder is named and its value listed, as
/// `name = value`, or `name` alone for a variable of that name:
///
/// ```
/// let (length, floor) = (0.75, "slab-1");
/// let text = axioval_ir::message!("{length} m above {floor}", length, floor);
/// assert_eq!(text, "0.75 m above slab-1");
/// ```
///
/// A number, an object or a source is noted as what it is; any other value
/// as its text, which is looked up again when the report is worded, so a
/// nested message keeps its own code. A placeholder between backticks or
/// quotes is taken literally and never looked up; so is a value wrapped in
/// [`Verbatim`](crate::wording::Verbatim): use it for words of the model
/// that stand unquoted.
#[macro_export]
macro_rules! message {
    (@value $name:ident) => { $name };
    (@value $name:ident $value:expr) => { $value };
    ($pattern:literal $(, $name:ident $(= $value:expr)?)* $(,)?) => {
        if $crate::wording::recording() {
            #[allow(unused_imports)]
            use $crate::wording::{ByDisplay as _, ByShown as _};
            $crate::wording::record(
                $pattern,
                ::std::vec![$((
                    ::std::stringify!($name),
                    (&&$crate::wording::Probe(&$crate::message!(@value $name $($value)?)))
                        .raw($crate::wording::precision($pattern, ::std::stringify!($name))),
                )),*],
            )
        } else {
            ::std::format!($pattern $(, $name = $crate::message!(@value $name $($value)?))*)
        }
    };
}

/// Writes an evidence locator, or a part of one, as `format!` does, noted
/// with the objects it names as identities while what is measured is
/// collected ([`Collecting`]): a store may then write it again for a
/// revision that numbers its objects anew.
///
/// The pattern and its values are listed as for
/// [`message!`](crate::message). A locator is an identifier, not words: it
/// has no code, no catalogue holds it and no report says how it is composed.
/// A value that is a text is looked up as a part noted before, so write a
/// part naming an object by this macro, [`Listed`], [`append`] or an
/// object's own `Display`, and a local id alone as [`LocalId`].
///
/// ```
/// let (faces, area) = (3, 0.5);
/// let locator = axioval_ir::locator!("faces={faces}:area={area:.6}", faces, area);
/// assert_eq!(locator, "faces=3:area=0.500000");
/// ```
#[macro_export]
macro_rules! locator {
    ($pattern:literal $(, $name:ident $(= $value:expr)?)* $(,)?) => {
        if $crate::wording::recording() {
            #[allow(unused_imports)]
            use $crate::wording::{ByDisplay as _, ByShown as _};
            let text = $crate::wording::locate(
                $pattern,
                ::std::vec![$((
                    ::std::stringify!($name),
                    (&&$crate::wording::Probe(&$crate::message!(@value $name $($value)?)))
                        .raw($crate::wording::precision($pattern, ::std::stringify!($name))),
                )),*],
            );
            ::std::debug_assert_eq!(
                text,
                ::std::format!($pattern $(, $name = $crate::message!(@value $name $($value)?))*)
            );
            text
        } else {
            ::std::format!($pattern $(, $name = $crate::message!(@value $name $($value)?))*)
        }
    };
}

/// An object's local id alone, as some locators cite the object asked about,
/// noted as the object.
#[derive(Clone, Copy, Debug)]
pub struct LocalId<'a>(pub &'a ObjectId);

impl Display for LocalId<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0.local_id)
    }
}
impl Shown for LocalId<'_> {
    fn shown_as(&self, _: Option<usize>) -> Raw {
        Raw::Local(self.0.clone())
    }
}

/// A value of [`message!`](crate::message) as it is noted. An implementation
/// detail of the macro.
#[doc(hidden)]
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
pub enum Raw {
    /// Known for what it is.
    Known(Argument),
    /// An object by its local id alone ([`LocalId`]).
    Local(ObjectId),
    /// Why each of these objects cannot be measured ([`because_of`]).
    Causes(BTreeSet<ObjectId>),
    /// A text that may be a message itself, looked up when a report is
    /// worded.
    Loose(String),
    /// What a library's error says, read by [`Catalogue::foreign`].
    Foreign(String),
    List(Vec<Raw>, String),
}

impl Raw {
    fn english(&self) -> String {
        match self {
            Self::Known(argument) => simple(argument, Locale::En),
            Self::Local(object) => object.local_id.clone(),
            Self::Causes(_) => String::new(),
            Self::Loose(text) | Self::Foreign(text) => text.clone(),
            Self::List(items, separator) => items
                .iter()
                .map(Self::english)
                .collect::<Vec<_>>()
                .join(separator),
        }
    }
}

/// A value [`message!`](crate::message) notes as what it is.
#[doc(hidden)]
pub trait Shown {
    fn shown_as(&self, precision: Option<usize>) -> Raw;
}

/// Finds how a value is noted: as [`Shown`] states, or by its text, the
/// error of a library as [`Quoted`]. An
/// implementation detail of [`message!`](crate::message).
#[doc(hidden)]
pub struct Probe<'a, T: ?Sized>(pub &'a T);

#[doc(hidden)]
pub trait ByShown {
    fn raw(&self, precision: Option<usize>) -> Raw;
}
impl<T: Shown + ?Sized> ByShown for &Probe<'_, T> {
    fn raw(&self, precision: Option<usize>) -> Raw {
        self.0.shown_as(precision)
    }
}
#[doc(hidden)]
pub trait ByDisplay {
    fn raw(&self, precision: Option<usize>) -> Raw;
}
impl<T: Display + ?Sized> ByDisplay for Probe<'_, T> {
    fn raw(&self, precision: Option<usize>) -> Raw {
        let text = match precision {
            Some(places) => format!("{:.places$}", self.0),
            None => self.0.to_string(),
        };
        if foreign::<T>() {
            Raw::Foreign(text)
        } else {
            Raw::Loose(text)
        }
    }
}

/// The argument of a message that names what is to blame for it, beside those
/// its text shows: the causes of the objects [`because_of`] states.
pub const BECAUSE: &str = "because";

/// Notes why `object` cannot be measured, once for whatever is left open for
/// it: a message that says only that it is ([`because_of`]) then carries
/// `reason`, itself a message.
pub fn note_cause(object: &ObjectId, reason: &str) {
    if recording() {
        note(
            cause_key(object),
            Note::Value(Raw::Loose(reason.to_owned())),
        );
    }
}

/// No text a report states starts with a NUL.
fn cause_key(object: &ObjectId) -> String {
    format!("\0{}", written(object))
}

/// `text`, a message just worded, noted as left open because of `objects`: a
/// reader of its [`Wording`] finds under [`BECAUSE`] why each of them cannot
/// be measured ([`note_cause`]), each reason once, and an object nobody
/// knows a reason of as itself. The text stays as it is.
#[must_use]
pub fn because_of<'a>(text: String, objects: impl IntoIterator<Item = &'a ObjectId>) -> String {
    if recording() {
        let objects = objects.into_iter().cloned().collect();
        note(text.clone(), Note::Because(objects));
    }
    text
}

/// Whether `T` is an error of a library, by its name: its text is that
/// library's, not one of ours.
fn foreign<T: ?Sized>() -> bool {
    let name = std::any::type_name::<T>().trim_start_matches('&');
    let (path, last) = name
        .split('<')
        .next()
        .unwrap_or(name)
        .rsplit_once("::")
        .unwrap_or(("", name));
    last.contains("Error") && !path.starts_with("axioval")
}

fn number(value: String, unit: Option<&str>) -> Raw {
    Raw::Known(Argument::Number {
        value,
        unit: unit.map(str::to_owned),
    })
}

macro_rules! shown_numbers {
    ($($number:ty),*) => {$(
        impl Shown for $number {
            fn shown_as(&self, precision: Option<usize>) -> Raw {
                number(
                    match precision {
                        Some(places) => format!("{self:.places$}"),
                        None => self.to_string(),
                    },
                    None,
                )
            }
        }
    )*};
}
shown_numbers!(
    f32, f64, i8, i16, i32, i64, i128, isize, u8, u16, u32, u64, u128, usize
);

macro_rules! shown_texts {
    ($($text:ty),*) => {$(
        impl Shown for $text {
            fn shown_as(&self, _: Option<usize>) -> Raw {
                Raw::Known(Argument::Text { text: self.to_string() })
            }
        }
    )*};
}
shown_texts!(SourceId, RuleId, Date, DateTime);

impl Shown for ObjectId {
    fn shown_as(&self, _: Option<usize>) -> Raw {
        Raw::Known(Argument::Object {
            object: self.clone(),
        })
    }
}

impl<T: Shown + ?Sized> Shown for &T {
    fn shown_as(&self, precision: Option<usize>) -> Raw {
        (**self).shown_as(precision)
    }
}

/// Words of the model, a package or a host within a message: noted
/// literally and never translated.
#[derive(Clone, Copy, Debug)]
pub struct Verbatim<T>(pub T);

impl<T: Display> Display for Verbatim<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}
impl<T: Display> Shown for Verbatim<T> {
    fn shown_as(&self, _: Option<usize>) -> Raw {
        Raw::Known(Argument::Text {
            text: self.0.to_string(),
        })
    }
}

/// The text `translations` hold in `locale`: under its own tag, or else
/// under that of a region (`de-AT` for German).
fn translated(translations: &BTreeMap<String, String>, locale: Locale) -> Option<&str> {
    let tag = locale.tag();
    let language = |stated: &str| stated.split('-').next().unwrap_or_default().to_owned();
    translations
        .iter()
        .find(|(stated, _)| stated.eq_ignore_ascii_case(tag))
        .or_else(|| {
            translations
                .iter()
                .find(|(stated, _)| language(stated).eq_ignore_ascii_case(tag))
        })
        .map(|(_, text)| text.as_str())
}

/// An author's name for something as a message states it, `around` it on both
/// sides in every language.
fn named(label: &Label, around: &str) -> Argument {
    let whole = |text: &str| format!("{around}{text}{around}");
    let translations: BTreeMap<String, String> = label
        .translations()
        .map(|(tag, text)| (tag.to_owned(), whole(text)))
        .collect();
    let default = whole(label.text());
    if translations.is_empty() {
        return Argument::Text { text: default };
    }
    Argument::Named {
        text: translated(&translations, Locale::En)
            .unwrap_or(&default)
            .to_owned(),
        default,
        translations,
    }
}

/// `label` between backticks, noted as what it is in each language.
#[must_use]
pub fn ticked(label: &Label) -> String {
    shown(named(label, "`"))
}

/// In English where the author translated it, else in the package's own
/// language.
impl Display for Label {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&simple(&named(self, ""), Locale::En))
    }
}
impl Shown for Label {
    fn shown_as(&self, _: Option<usize>) -> Raw {
        Raw::Known(named(self, ""))
    }
}

/// What a library says within a message, such as the geometry kernel's own
/// error, noted as quoted: for an error whose variants are not worded here.
#[derive(Clone, Copy, Debug)]
pub struct Quoted<T>(pub T);

impl<T: Display> Display for Quoted<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}
impl<T: Display> Shown for Quoted<T> {
    fn shown_as(&self, _: Option<usize>) -> Raw {
        Raw::Known(Argument::Quoted {
            text: self.0.to_string(),
        })
    }
}

/// The text of a library's `error`, noted as [`Quoted`]: what the
/// catalogues have no words for.
pub fn quoted(error: &(impl Display + ?Sized)) -> String {
    shown(Argument::Quoted {
        text: error.to_string(),
    })
}

/// A library's `error` by its `Debug` text, `NonFinitePoint` or
/// `UnknownPrefix { unit: #3 }`: the catalogue may name the variant, as an
/// entry of that text, and what else it says is quoted.
pub fn debugged(error: &(impl fmt::Debug + ?Sized)) -> String {
    let text = format!("{error:?}");
    if recording() {
        note(text.clone(), Note::Value(Raw::Foreign(text.clone())));
    }
    text
}

/// The text of a library's `error`, whose variants `words` says in the
/// library's own words by [`message!`](crate::message). The text is always
/// the library's: where `words` says anything else, as after an update of the
/// library, it is noted as [`Quoted`].
pub fn library(error: &(impl Display + ?Sized), words: impl FnOnce() -> String) -> String {
    let text = error.to_string();
    if recording() && words() != text {
        note(
            text.clone(),
            Note::Value(Raw::Known(Argument::Quoted { text: text.clone() })),
        );
    }
    text
}

/// Words a number, an interval or another value of a message, noted while a
/// [`Recording`] is held: what a function writing a value's text calls.
#[must_use]
pub fn shown(argument: Argument) -> String {
    let text = simple(&argument, Locale::En);
    if recording() {
        note(text.clone(), Note::Value(Raw::Known(argument)));
    }
    text
}

/// A number, a space and its unit, `0.75 m`, noted as [`shown`].
pub fn quantity(value: impl Display, unit: impl Display) -> String {
    let (value, unit) = (value.to_string(), unit.to_string());
    if Locale::En.before_unit(&unit).is_empty() {
        // `5 %` where a number and its unit usually stand together.
        return message!(
            "{value} {unit}",
            value = Decimal(&value),
            unit = Verbatim(unit)
        );
    }
    shown(Argument::Number {
        value,
        unit: Some(unit),
    })
}

/// A number and its unit without a space, `87.29%` or `45°`, noted as
/// [`shown`].
#[must_use]
pub fn attached(value: impl Display, unit: &'static str) -> String {
    debug_assert!(Locale::En.before_unit(unit).is_empty(), "{unit}");
    shown(Argument::Number {
        value: value.to_string(),
        unit: Some(unit.to_owned()),
    })
}

/// A number already written out.
struct Decimal<'a>(&'a str);

impl Display for Decimal<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}
impl Shown for Decimal<'_> {
    fn shown_as(&self, _: Option<usize>) -> Raw {
        number(self.0.to_owned(), None)
    }
}

/// A number without a unit, noted as [`shown`]: for one written into a text
/// that is an argument itself.
pub fn number_text(value: impl Display) -> String {
    shown(Argument::Number {
        value: value.to_string(),
        unit: None,
    })
}

/// A value known to lie between two bounds, `between 0.7 m and 0.8 m`, or
/// the one number where both show alike, noted as [`shown`].
pub fn interval(lower: impl Display, upper: impl Display, unit: Option<&str>) -> String {
    let (lower, upper) = (lower.to_string(), upper.to_string());
    let unit = unit.map(str::to_owned);
    shown(if lower == upper {
        Argument::Number { value: lower, unit }
    } else {
        Argument::Interval { lower, upper, unit }
    })
}

/// A rule author's own words as a message, noted as such ([`AUTHORED`])
/// unless the engine worded them, as it does the rules it translates from
/// another format.
#[must_use]
pub fn authored(text: String) -> String {
    if recording() {
        note(text.clone(), Note::Authored);
    }
    text
}

/// An object's identity as it displays, without noting it.
fn written(object: &ObjectId) -> String {
    format!("{}/{}", object.source, object.local_id)
}

/// Notes an object's identity as the object it names.
pub(crate) fn note_object(object: &ObjectId) {
    note(
        written(object),
        Note::Value(Raw::Known(Argument::Object {
            object: object.clone(),
        })),
    );
}

/// Joins the parts of a message as `[_]::join` does, noted as a list while a
/// [`Recording`] is held, each part looked up as a message of its own.
pub trait Listed {
    /// The parts with `separator` between them.
    fn listed(&self, separator: &str) -> String;
}

impl<S: std::borrow::Borrow<str>> Listed for [S] {
    fn listed(&self, separator: &str) -> String {
        let text = self.join(separator);
        if recording() && self.len() > 1 {
            let items = self
                .iter()
                .map(|item| Raw::Loose(item.borrow().to_owned()))
                .collect();
            note(
                text.clone(),
                Note::Value(Raw::List(items, separator.to_owned())),
            );
        }
        text
    }
}

/// Notes `text` as `parts` written one after another, each looked up as a
/// message of its own: for a message another was appended to.
pub fn composed(text: &str, parts: &[&str]) {
    if !recording() {
        return;
    }
    let parts: Vec<Raw> = parts
        .iter()
        .filter(|part| !part.is_empty())
        .map(|part| Raw::Loose((*part).to_owned()))
        .collect();
    if parts.len() > 1 {
        note(
            text.to_owned(),
            Note::Value(Raw::List(parts, String::new())),
        );
    }
}

/// `parts` written one after another, noted as [`composed`].
#[must_use]
pub fn concat(parts: &[&str]) -> String {
    let text = parts.concat();
    composed(&text, parts);
    text
}

/// Appends `words` to `message`, noted as [`composed`].
pub fn append(message: &mut String, words: &str) {
    if recording() {
        let whole = format!("{message}{words}");
        composed(&whole, &[message, words]);
        *message = whole;
    } else {
        message.push_str(words);
    }
}

/// What [`fill`] puts in a placeholder's place: words that may be a message
/// of their own, or, `verbatim`, words of the model or of a package.
#[derive(Clone, Debug)]
pub struct Filled {
    pub text: String,
    pub verbatim: bool,
}

impl From<String> for Filled {
    fn from(text: String) -> Self {
        Self {
            text,
            verbatim: false,
        }
    }
}

/// `pattern` with each placeholder filled by what `value` answers for its
/// name, its format included (`{extent:length}` asks for `extent:length`),
/// one it does not know left as written. The pattern is data, such as a
/// template's text, and is noted as [`message!`](crate::message) notes its
/// own.
pub fn fill<F: Into<Filled>>(pattern: &str, mut value: impl FnMut(&str) -> Option<F>) -> String {
    let noted = recording();
    let mut arguments: Vec<(&str, Raw)> = Vec::new();
    let mut out = String::with_capacity(pattern.len() * 2);
    let mut rest = pattern;
    while let Some(open) = rest.find('{') {
        let Some(close) = rest[open..].find('}') else {
            break;
        };
        out.push_str(&rest[..open]);
        let key = &rest[open + 1..open + close];
        let Filled { text, verbatim } = value(key).map_or_else(
            || Filled {
                text: rest[open..=open + close].to_owned(),
                verbatim: true,
            },
            Into::into,
        );
        out.push_str(&text);
        if noted {
            let raw = if verbatim {
                Raw::Known(Argument::Text { text })
            } else {
                Raw::Loose(text)
            };
            arguments.push((key, raw));
        }
        rest = &rest[open + close + 1..];
    }
    out.push_str(rest);
    // A pattern that is one placeholder says nothing its argument does not.
    if noted && !arguments.is_empty() && out != pattern_argument(&arguments) {
        let _ = compose(pattern, arguments);
    }
    out
}

/// The one argument's text, or nothing.
fn pattern_argument(arguments: &[(&str, Raw)]) -> String {
    match arguments {
        [(_, raw)] => raw.english(),
        _ => String::new(),
    }
}

// ---------------------------------------------------------------------------
// The notes
// ---------------------------------------------------------------------------

/// How a text is composed.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
enum Note {
    Value(Raw),
    Pattern(String, Vec<(String, Raw)>),
    /// A locator's pattern ([`locator!`](crate::locator)), which no report
    /// says.
    Locator(String, Vec<(String, Raw)>),
    /// By a rule's author.
    Authored,
    /// Objects to blame for a message noted before ([`because_of`]), kept as
    /// its argument [`BECAUSE`] and never by itself.
    Because(BTreeSet<ObjectId>),
}

impl Note {
    /// Takes out the objects the note blames for its message.
    fn take_blamed(&mut self) -> BTreeSet<ObjectId> {
        match self {
            Self::Because(objects) => std::mem::take(objects),
            Self::Pattern(_, arguments) => arguments
                .iter()
                .position(|(name, _)| name == BECAUSE)
                .map(|at| arguments.remove(at))
                .and_then(|(_, raw)| match raw {
                    Raw::Causes(objects) => Some(objects),
                    _ => None,
                })
                .unwrap_or_default(),
            _ => BTreeSet::new(),
        }
    }

    fn blame(&mut self, objects: BTreeSet<ObjectId>) {
        if let Self::Pattern(_, arguments) = self
            && !objects.is_empty()
        {
            arguments.push((BECAUSE.to_owned(), Raw::Causes(objects)));
        }
    }

    /// Which of two notes of one text is kept, whichever came first: a
    /// value, else the pattern stating most of the text itself, so what a
    /// report says never depends on the order threads word in.
    fn precedes(&self, other: &Self) -> bool {
        let rank = |note: &Self| match note {
            Self::Value(_) => (0, 0),
            Self::Pattern(pattern, _) => (
                1,
                usize::MAX - pieces(pattern).iter().map(Piece::literal).sum::<usize>(),
            ),
            Self::Authored => (2, 0),
            Self::Locator(..) => (3, 0),
            Self::Because(_) => (4, 0),
        };
        match rank(self).cmp(&rank(other)) {
            std::cmp::Ordering::Less => true,
            std::cmp::Ordering::Greater => false,
            std::cmp::Ordering::Equal => match (self, other) {
                (Self::Value(new), Self::Value(old)) => new < old,
                (Self::Pattern(new, with), Self::Pattern(old, had))
                | (Self::Locator(new, with), Self::Locator(old, had)) => (new, with) < (old, had),
                _ => false,
            },
        }
    }
}

/// How many recordings are held.
static HELD: AtomicUsize = AtomicUsize::new(0);
/// How many threads collect what they note.
static COLLECTING: AtomicUsize = AtomicUsize::new(0);
static NOTES: Mutex<Option<HashMap<String, Note>>> = Mutex::new(None);

fn notes() -> MutexGuard<'static, Option<HashMap<String, Note>>> {
    NOTES.lock().unwrap_or_else(PoisonError::into_inner)
}

fn note(text: String, new: Note) {
    COLLECTED.with(|collected| {
        if let Some(Collecting(collected)) = &*collected.borrow() {
            let mut collected = collected.lock().unwrap_or_else(PoisonError::into_inner);
            hold(&mut collected.0, text.clone(), new.clone());
        }
    });
    if matches!(new, Note::Locator(..)) || !held() {
        return;
    }
    if let Some(notes) = notes().as_mut() {
        hold(notes, text, new);
    }
}

/// Holds `new` for `text`, unless the note held for it precedes it. Whatever
/// objects either blames for the message stay with it, so one text worded
/// for different objects names them all.
fn hold(notes: &mut HashMap<String, Note>, text: String, new: Note) {
    match notes.entry(text) {
        std::collections::hash_map::Entry::Vacant(entry) => {
            if !matches!(new, Note::Because(_)) {
                entry.insert(new);
            }
        }
        std::collections::hash_map::Entry::Occupied(mut entry) => {
            let held = entry.get_mut();
            let (mut new, mut blamed) = (new, BTreeSet::new());
            blamed.append(&mut new.take_blamed());
            blamed.append(&mut held.take_blamed());
            if new.precedes(held) {
                *held = new;
            }
            held.blame(blamed);
        }
    }
}

/// How the messages worded during one step are composed: what a store keeps
/// beside an answer reused in a later check, whose [`Recording`] never saw
/// them worded.
///
/// Its serialized form is for a store of the same version of the engine to
/// read back, no contract.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Noted(HashMap<String, Note>);

impl Noted {
    /// How many texts are noted.
    #[must_use]
    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// Whether none is.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Adds `other`'s.
    pub fn extend(&mut self, other: &Self) {
        for (text, note) in &other.0 {
            hold(&mut self.0, text.clone(), note.clone());
        }
    }

    /// The notes `texts` are composed of and nothing else that was noted
    /// meanwhile.
    #[must_use]
    pub fn of<'a>(&self, texts: impl IntoIterator<Item = &'a str>) -> Self {
        fn named<'r>(raw: &'r Raw, open: &mut Vec<&'r str>) {
            match raw {
                Raw::Loose(text)
                | Raw::Foreign(text)
                | Raw::Known(Argument::Text { text } | Argument::Quoted { text }) => {
                    open.push(text);
                }
                Raw::List(items, _) => items.iter().for_each(|item| named(item, open)),
                Raw::Known(_) | Raw::Local(_) | Raw::Causes(_) => {}
            }
        }
        let mut of = HashMap::new();
        for text in texts {
            let mut open = vec![text];
            while let Some(text) = open.pop() {
                let Some(note) = self.0.get(text) else {
                    continue;
                };
                if of.contains_key(text) {
                    continue;
                }
                of.insert(text.to_owned(), note.clone());
                match note {
                    Note::Value(raw) => named(raw, &mut open),
                    Note::Pattern(_, arguments) | Note::Locator(_, arguments) => {
                        for (_, raw) in arguments {
                            named(raw, &mut open);
                        }
                    }
                    Note::Authored | Note::Because(_) => {}
                }
            }
        }
        Self(of)
    }

    /// The same notes as another revision would take them, its objects'
    /// ids in each text's place, and what each text noted here reads there.
    /// A text that mentions an object numbered anew without its note saying
    /// where is left out of both.
    #[must_use]
    pub fn renumbered(&self, to: &Renumbering) -> (Self, HashMap<String, String>) {
        let mut done = Rewritten::new();
        for text in self.0.keys() {
            self.rewrite(text, to, &mut done);
        }
        let mut notes = HashMap::new();
        let mut texts = HashMap::new();
        for (text, written) in done {
            if let Some((new, note)) = written {
                if let Some(note) = note {
                    hold(&mut notes, new.clone(), note);
                }
                texts.insert(text, new);
            }
        }
        (Self(notes), texts)
    }

    /// What `text` reads in the other revision, by its note, or as it is
    /// where that holds there.
    fn rewrite(&self, text: &str, to: &Renumbering, done: &mut Rewritten) -> Option<String> {
        if let Some(written) = done.get(text) {
            return written.as_ref().map(|(text, _)| text.clone());
        }
        // A text made of itself is made of nothing known.
        done.insert(text.to_owned(), None);
        let written = match self.0.get(text) {
            Some(Note::Value(raw)) => self.rewrite_raw(raw, to, done).map(|raw| {
                let text = raw.english();
                (text, Some(Note::Value(raw)))
            }),
            Some(Note::Pattern(pattern, arguments)) => {
                self.rewrite_all(arguments, to, done).map(|arguments| {
                    let (text, arguments) = filled(pattern, arguments);
                    (text, Some(Note::Pattern(pattern.clone(), arguments)))
                })
            }
            Some(Note::Locator(pattern, arguments)) => {
                self.rewrite_all(arguments, to, done).map(|arguments| {
                    let (text, arguments) = filled(pattern, arguments);
                    (text, Some(Note::Locator(pattern.clone(), arguments)))
                })
            }
            Some(Note::Because(_)) => None,
            Some(Note::Authored) => to
                .keeps(text)
                .then(|| (text.to_owned(), Some(Note::Authored))),
            None => to.keeps(text).then(|| (text.to_owned(), None)),
        };
        done.insert(text.to_owned(), written.clone());
        written.map(|(text, _)| text)
    }

    /// The object `raw` is, where it is one and nothing else.
    fn object_of<'a>(&'a self, raw: &'a Raw) -> Option<&'a ObjectId> {
        match raw {
            Raw::Known(Argument::Object { object }) | Raw::Local(object) => Some(object),
            Raw::Loose(text) => match self.0.get(text)? {
                Note::Value(Raw::Known(Argument::Object { object })) => Some(object),
                _ => None,
            },
            _ => None,
        }
    }

    fn rewrite_all<'a>(
        &self,
        arguments: &'a [(String, Raw)],
        to: &Renumbering,
        done: &mut Rewritten,
    ) -> Option<Vec<(&'a str, Raw)>> {
        arguments
            .iter()
            .map(|(name, raw)| Some((name.as_str(), self.rewrite_raw(raw, to, done)?)))
            .collect()
    }

    fn rewrite_raw(&self, raw: &Raw, to: &Renumbering, done: &mut Rewritten) -> Option<Raw> {
        Some(match raw {
            Raw::Known(Argument::Object { object }) => Raw::Known(Argument::Object {
                object: to.object(object)?,
            }),
            Raw::Local(object) => Raw::Local(to.object(object)?),
            Raw::Causes(objects) => Raw::Causes(
                objects
                    .iter()
                    .map(|object| to.object(object))
                    .collect::<Option<_>>()?,
            ),
            Raw::Known(argument) => {
                if !to.keeps(&simple(argument, Locale::En)) {
                    return None;
                }
                raw.clone()
            }
            Raw::Foreign(text) => {
                if !to.keeps(text) {
                    return None;
                }
                raw.clone()
            }
            Raw::Loose(text) => Raw::Loose(self.rewrite(text, to, done)?),
            Raw::List(items, separator) => {
                // Objects listed in the order of their ids stand in another
                // order where the new ids have one.
                let listed: Vec<(&ObjectId, ObjectId)> = items
                    .iter()
                    .filter_map(|item| self.object_of(item))
                    .map(|object| Some((object, to.object(object)?)))
                    .collect::<Option<_>>()?;
                if listed
                    .windows(2)
                    .any(|pair| pair[0].0.cmp(pair[1].0) != pair[0].1.cmp(&pair[1].1))
                {
                    return None;
                }
                Raw::List(
                    items
                        .iter()
                        .map(|item| self.rewrite_raw(item, to, done))
                        .collect::<Option<_>>()?,
                    separator.clone(),
                )
            }
        })
    }

    /// Notes them again, as wording the messages now would.
    pub fn renote(&self) {
        if recording() {
            for (text, new) in &self.0 {
                note(text.clone(), new.clone());
            }
        }
    }
}

/// What each text reads in another revision and how it is composed there;
/// `None` for one that cannot be told, or is being told.
type Rewritten = HashMap<String, Option<(String, Option<Note>)>>;

/// Collects what the threads working for one step note ([`Self::enter`]),
/// beside what any [`Recording`] held notes of the whole process.
#[derive(Clone, Debug, Default)]
pub struct Collecting(Arc<Mutex<Noted>>);

thread_local! {
    static COLLECTED: RefCell<Option<Collecting>> = const { RefCell::new(None) };
}

impl Collecting {
    /// Collects the calling thread's notes in `collecting`, or in none,
    /// until the guard is dropped.
    pub fn enter(collecting: Option<Self>) -> Collected {
        if collecting.is_some() {
            COLLECTING.fetch_add(1, Ordering::Relaxed);
        }
        Collected(COLLECTED.with(|held| std::mem::replace(&mut *held.borrow_mut(), collecting)))
    }

    /// What was collected, leaving nothing.
    #[must_use]
    pub fn take(&self) -> Noted {
        std::mem::take(&mut *self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

/// What `work` answers, and how the messages it words on this thread are
/// composed, where a [`Recording`] is held: for a value a process keeps
/// between checks, such as a bound plan or the refusal to bind one, whose
/// next reader has to note them again ([`Noted::renote`]).
pub fn collected<T>(work: impl FnOnce() -> T) -> (T, Option<Noted>) {
    if !recording() {
        return (work(), None);
    }
    let collecting = Collecting::default();
    let answer = {
        let _collected = Collecting::enter(Some(collecting.clone()));
        work()
    };
    let noted = collecting.take();
    // For whatever collects around this.
    noted.renote();
    (answer, Some(noted))
}

/// The calling thread's notes are collected while this is held
/// ([`Collecting::enter`]).
#[derive(Debug)]
#[must_use = "notes are collected only while this is held"]
pub struct Collected(Option<Collecting>);

impl Drop for Collected {
    fn drop(&mut self) {
        let outer = self.0.take();
        let inner = COLLECTED.with(|held| std::mem::replace(&mut *held.borrow_mut(), outer));
        if inner.is_some() {
            COLLECTING.fetch_sub(1, Ordering::Relaxed);
        }
    }
}

/// Whether what this thread words is being noted: by a [`Recording`] or for
/// what collects its notes.
#[inline]
#[must_use]
pub fn recording() -> bool {
    held()
        || (COLLECTING.load(Ordering::Relaxed) > 0
            && COLLECTED.with(|collected| collected.borrow().is_some()))
}

/// Whether a [`Recording`] is held: a host asks how messages are composed.
#[inline]
#[must_use]
pub fn held() -> bool {
    HELD.load(Ordering::Relaxed) > 0
}

/// Notes how every message worded while it is held is composed.
///
/// Hold it from before the model is read until the report is worded: a
/// cause worded earlier, or by a service kept from an earlier check, is not
/// known and is reported as [`UNCATALOGUED`] unless it is a constant text.
/// The notes are dropped with the last recording held.
#[derive(Debug)]
#[must_use = "messages are noted only while this is held"]
pub struct Recording(());

impl Recording {
    /// Starts noting.
    pub fn start() -> Self {
        let mut notes = notes();
        notes.get_or_insert_with(HashMap::new);
        HELD.fetch_add(1, Ordering::Relaxed);
        Self(())
    }

    /// Whether how `text` is composed was noted.
    #[must_use]
    pub fn knows(&self, text: &str) -> bool {
        notes()
            .as_ref()
            .is_some_and(|notes| notes.contains_key(text))
    }
}

impl Drop for Recording {
    fn drop(&mut self) {
        let mut notes = notes();
        if HELD.fetch_sub(1, Ordering::Relaxed) == 1 {
            *notes = None;
        }
    }
}

/// The decimals a placeholder's format asks for, `{length:.3}`.
#[doc(hidden)]
#[must_use]
pub fn precision(pattern: &str, name: &str) -> Option<usize> {
    let mut rest = pattern;
    while let Some(open) = rest.find('{') {
        rest = &rest[open + 1..];
        if let Some(spec) = rest
            .strip_prefix(name)
            .and_then(|rest| rest.strip_prefix(":."))
        {
            return spec.split('}').next()?.parse().ok();
        }
    }
    None
}

/// Words and notes a message: what [`message!`](crate::message) calls while
/// a [`Recording`] is held.
#[doc(hidden)]
#[must_use]
pub fn record(pattern: &str, arguments: Vec<(&str, Raw)>) -> String {
    compose(&catalogued(pattern), arguments)
}

/// `pattern` with each placeholder filled by the argument of its name,
/// noted while a [`Recording`] is held: for a pattern that is data, such as
/// a template's text.
#[doc(hidden)]
#[must_use]
pub fn compose(pattern: &str, arguments: Vec<(&str, Raw)>) -> String {
    let (text, arguments) = filled(pattern, arguments);
    note(text.clone(), Note::Pattern(pattern.to_owned(), arguments));
    text
}

/// Writes and notes a locator: what [`locator!`](crate::locator) calls while
/// notes are taken.
#[doc(hidden)]
#[must_use]
pub fn locate(pattern: &str, arguments: Vec<(&str, Raw)>) -> String {
    let pattern = catalogued(pattern);
    let (text, arguments) = filled(&pattern, arguments);
    note(text.clone(), Note::Locator(pattern, arguments));
    text
}

/// `pattern` with each placeholder filled by the argument of its name, and
/// the arguments as they are noted.
fn filled(pattern: &str, arguments: Vec<(&str, Raw)>) -> (String, Vec<(String, Raw)>) {
    let pieces = pieces(pattern);
    let mut text = String::new();
    let mut quoted = BTreeSet::new();
    for (index, piece) in pieces.iter().enumerate() {
        match piece {
            Piece::Words(words) => text.push_str(words),
            Piece::Slot(name) | Piece::Plural(name, ..) => {
                if let Some((_, raw)) = arguments.iter().find(|(key, _)| key == name) {
                    text.push_str(&raw.english());
                }
                let neighbour = |piece: Option<&Piece>, last: bool| match piece {
                    Some(Piece::Words(words)) if last => words.chars().next_back(),
                    Some(Piece::Words(words)) => words.chars().next(),
                    _ => None,
                };
                let before = neighbour(index.checked_sub(1).map(|at| &pieces[at]), true);
                let after = neighbour(pieces.get(index + 1), false);
                if before == after && matches!(before, Some('`' | '"' | '\'')) {
                    quoted.insert(name.clone());
                }
            }
        }
    }
    let arguments = arguments
        .into_iter()
        .map(|(name, raw)| {
            let raw = match raw {
                Raw::Loose(text) if quoted.contains(name) => Raw::Known(Argument::Text { text }),
                raw => raw,
            };
            (name.to_owned(), raw)
        })
        .collect();
    (text, arguments)
}

/// A pattern as the catalogues write it: its placeholders without the
/// formats Rust reads (`{length:.3}` as `{length}`), which the arguments
/// already follow.
#[must_use]
pub fn catalogued(pattern: &str) -> String {
    let mut out = String::with_capacity(pattern.len());
    let mut rest = pattern;
    while let Some(open) = rest.find(":.") {
        let (head, tail) = rest.split_at(open);
        let within = head
            .rfind('{')
            .is_some_and(|brace| !head[brace..].contains('}'));
        let digits = tail[2..].bytes().take_while(u8::is_ascii_digit).count();
        if within && digits > 0 && tail[2 + digits..].starts_with('}') {
            out.push_str(head);
            rest = &tail[2 + digits..];
        } else {
            out.push_str(&rest[..open + 2]);
            rest = &rest[open + 2..];
        }
    }
    out.push_str(rest);
    out
}

// ---------------------------------------------------------------------------
// Patterns
// ---------------------------------------------------------------------------

/// A piece of a pattern.
#[derive(Clone, Debug, Eq, PartialEq)]
enum Piece {
    Words(String),
    /// `{name}`.
    Slot(String),
    /// `{name|one|other}`: words chosen by a count.
    Plural(String, String, String),
}

impl Piece {
    fn literal(&self) -> usize {
        match self {
            Self::Words(words) => words.len(),
            _ => 0,
        }
    }
}

/// `pattern` cut at its placeholders. `{{` and `}}` are braces.
fn pieces(pattern: &str) -> Vec<Piece> {
    let mut pieces = Vec::new();
    let mut words = String::new();
    let mut rest = pattern;
    while let Some(at) = rest.find(['{', '}']) {
        words.push_str(&rest[..at]);
        let tail = &rest[at..];
        if tail.starts_with("{{") || tail.starts_with("}}") {
            words.push_str(&tail[..1]);
            rest = &tail[2..];
            continue;
        }
        let Some(close) = tail.find('}').filter(|_| tail.starts_with('{')) else {
            words.push_str(&tail[..1]);
            rest = &tail[1..];
            continue;
        };
        if !words.is_empty() {
            pieces.push(Piece::Words(std::mem::take(&mut words)));
        }
        let mut parts = tail[1..close].splitn(3, '|');
        let name = parts.next().unwrap_or_default().to_owned();
        pieces.push(match (parts.next(), parts.next()) {
            (Some(one), Some(other)) => Piece::Plural(name, one.to_owned(), other.to_owned()),
            _ => Piece::Slot(name),
        });
        rest = &tail[close + 1..];
    }
    words.push_str(rest);
    if !words.is_empty() {
        pieces.push(Piece::Words(words));
    }
    pieces
}

/// The names of a pattern's placeholders.
#[must_use]
pub fn placeholders(pattern: &str) -> BTreeSet<String> {
    pieces(pattern)
        .into_iter()
        .filter_map(|piece| match piece {
            Piece::Slot(name) | Piece::Plural(name, ..) => Some(name),
            Piece::Words(_) => None,
        })
        .collect()
}

/// An argument that holds no other message, in `locale`.
fn simple(argument: &Argument, locale: Locale) -> String {
    match argument {
        Argument::Number { value, unit } => locale.quantity(value, unit.as_deref()),
        Argument::Interval { lower, upper, unit } => {
            let (lower, upper) = (
                locale.quantity(lower, unit.as_deref()),
                locale.quantity(upper, unit.as_deref()),
            );
            match locale {
                Locale::En => format!("between {lower} and {upper}"),
                Locale::De => format!("zwischen {lower} und {upper}"),
            }
        }
        Argument::Object { object } => written(object),
        Argument::Text { text } => text.clone(),
        Argument::Named { text, .. } if locale == Locale::En => text.clone(),
        Argument::Named {
            default,
            translations,
            ..
        } => translated(translations, locale)
            .unwrap_or(default)
            .to_owned(),
        Argument::Quoted { text } => match locale {
            Locale::En => text.clone(),
            Locale::De => format!("„{text}“ (Meldung der Programmbibliothek)"),
        },
        Argument::Message(message) => message.code.clone(),
        Argument::List { items, separator } => items
            .iter()
            .map(|item| simple(item, locale))
            .collect::<Vec<_>>()
            .join(separator),
    }
}

// ---------------------------------------------------------------------------
// Catalogues
// ---------------------------------------------------------------------------

/// The catalogue files of one crate: a JSON object per language, each code
/// with its text.
#[derive(Clone, Copy, Debug)]
pub struct CatalogueFiles {
    /// The crate, for errors.
    pub owner: &'static str,
    pub en: &'static str,
    pub de: &'static str,
}

/// This crate's messages.
pub const MESSAGES: CatalogueFiles = CatalogueFiles {
    owner: "axioval-ir",
    en: include_str!("../messages/en.json"),
    de: include_str!("../messages/de.json"),
};

/// Why catalogue files make no catalogue.
#[derive(Debug, Error)]
pub enum CatalogueError {
    #[error("the {locale} messages of {owner} are no JSON object of texts: {source}")]
    Unreadable {
        owner: &'static str,
        locale: Locale,
        source: serde_json::Error,
    },
    #[error("message `{code}` of {owner} has another {locale} text in another crate")]
    Conflicting {
        owner: &'static str,
        locale: Locale,
        code: String,
    },
    #[error("messages `{first}` and `{second}` have one English text")]
    Ambiguous { first: String, second: String },
}

/// The message catalogues of the crates a host links, by code.
#[derive(Clone, Debug, Default)]
pub struct Catalogue {
    codes: HashMap<String, String>,
    en: BTreeMap<String, String>,
    de: BTreeMap<String, String>,
}

impl Catalogue {
    /// The catalogue of `files`.
    ///
    /// # Errors
    ///
    /// [`CatalogueError`] where a file cannot be read or two of them
    /// disagree about a code.
    pub fn compile(files: &[CatalogueFiles]) -> Result<Self, CatalogueError> {
        let mut catalogue = Self::default();
        for file in files {
            for (locale, text, into) in [
                (Locale::En, file.en, &mut catalogue.en),
                (Locale::De, file.de, &mut catalogue.de),
            ] {
                let texts: BTreeMap<String, String> =
                    serde_json::from_str(text).map_err(|source| CatalogueError::Unreadable {
                        owner: file.owner,
                        locale,
                        source,
                    })?;
                for (code, text) in texts {
                    match into.get(&code) {
                        Some(had) if *had != text => {
                            return Err(CatalogueError::Conflicting {
                                owner: file.owner,
                                locale,
                                code,
                            });
                        }
                        Some(_) => {}
                        None => {
                            into.insert(code, text);
                        }
                    }
                }
            }
        }
        for (code, text) in &catalogue.en {
            if let Some(first) = catalogue.codes.insert(text.clone(), code.clone()) {
                return Err(CatalogueError::Ambiguous {
                    first,
                    second: code.clone(),
                });
            }
        }
        Ok(catalogue)
    }

    /// The code of an English pattern, as [`catalogued`] writes it.
    #[must_use]
    pub fn code(&self, pattern: &str) -> Option<&str> {
        self.codes.get(pattern).map(String::as_str)
    }

    /// Every code with its text in `locale`, in the code's order.
    pub fn texts(&self, locale: Locale) -> impl Iterator<Item = (&str, &str)> {
        match locale {
            Locale::En => &self.en,
            Locale::De => &self.de,
        }
        .iter()
        .map(|(code, text)| (code.as_str(), text.as_str()))
    }

    /// The English pattern of `code`.
    pub(crate) fn english(&self, code: &str) -> Option<&str> {
        self.pattern(code, Locale::En)
    }

    fn pattern(&self, code: &str, locale: Locale) -> Option<&str> {
        match locale {
            Locale::En => self.en.get(code),
            Locale::De => self.de.get(code),
        }
        .map(String::as_str)
    }

    /// The text of `code` with `arguments`, in `locale`. A code without a
    /// text there is worded in English and added to `untranslated`.
    pub fn text(
        &self,
        code: &str,
        arguments: &BTreeMap<String, Argument>,
        locale: Locale,
        untranslated: &mut BTreeSet<String>,
    ) -> String {
        if matches!(code, AUTHORED | UNCATALOGUED) {
            return arguments
                .get(TEXT)
                .map(|text| simple(text, Locale::En))
                .unwrap_or_default();
        }
        let pattern = self.pattern(code, locale).or_else(|| {
            untranslated.insert(code.to_owned());
            self.pattern(code, Locale::En)
        });
        let mut out = String::new();
        for piece in pieces(pattern.unwrap_or(code)) {
            match piece {
                Piece::Words(words) => out.push_str(&words),
                Piece::Slot(name) => {
                    if let Some(argument) = arguments.get(&name) {
                        out.push_str(&self.argument(argument, locale, untranslated));
                    }
                }
                Piece::Plural(name, one, other) => out.push_str(match arguments.get(&name) {
                    Some(Argument::Number { value, .. }) if value == "1" => &one,
                    _ => &other,
                }),
            }
        }
        out
    }

    fn argument(
        &self,
        argument: &Argument,
        locale: Locale,
        untranslated: &mut BTreeSet<String>,
    ) -> String {
        match argument {
            Argument::Message(Message { code, arguments }) => {
                self.text(code, arguments, locale, untranslated)
            }
            Argument::List { items, separator } => {
                let separator = self
                    .code(separator)
                    .and_then(|code| self.pattern(code, locale))
                    .unwrap_or(separator);
                items
                    .iter()
                    .map(|item| self.argument(item, locale, untranslated))
                    .collect::<Vec<_>>()
                    .join(separator)
            }
            argument => simple(argument, locale),
        }
    }

    /// What `english` says, by the notes of the recordings held.
    fn read(&self, notes: &Notes, english: &str, gaps: &mut Gaps) -> Message {
        match self.look_up(notes, english, usize::MAX, gaps) {
            Argument::Message(message) => message,
            Argument::Text { .. } if matches!(notes.get(english), Some(Note::Authored)) => {
                Message::of_text(AUTHORED, english)
            }
            Argument::Text { .. } => {
                gaps.uncatalogued.insert(english.to_owned());
                Message::of_text(UNCATALOGUED, english)
            }
            // A message that is one value or list throughout.
            argument => Message {
                code: VALUE.to_owned(),
                arguments: BTreeMap::from([(VALUE.to_owned(), argument)]),
            },
        }
    }

    /// Why each of `objects` cannot be measured, each reason once, and the
    /// first one without a known reason.
    fn causes(&self, notes: &Notes, objects: &BTreeSet<ObjectId>, gaps: &mut Gaps) -> Argument {
        let mut reasons = BTreeSet::new();
        let mut unknown = None;
        for object in objects {
            match notes.get(&cause_key(object)) {
                Some(Note::Value(Raw::Loose(reason))) => {
                    reasons.insert(reason.as_str());
                }
                _ => {
                    unknown.get_or_insert(object);
                }
            }
        }
        Argument::List {
            items: reasons
                .into_iter()
                .map(|reason| self.look_up(notes, reason, usize::MAX, gaps))
                .chain(unknown.map(|object| Argument::Object {
                    object: object.clone(),
                }))
                .collect(),
            separator: "; ".to_owned(),
        }
    }

    /// `text`, a part of a text of `within` bytes: a part is always the
    /// shorter, so looking up ends.
    fn look_up(&self, notes: &Notes, text: &str, within: usize, gaps: &mut Gaps) -> Argument {
        if text.len() < within {
            match notes.get(text) {
                Some(Note::Value(raw)) => return self.raw(notes, raw, text.len(), gaps),
                Some(Note::Pattern(pattern, arguments)) => {
                    if let Some(code) = self.code(pattern) {
                        return Argument::Message(Message {
                            code: code.to_owned(),
                            arguments: arguments
                                .iter()
                                .map(|(name, raw)| {
                                    (name.clone(), self.raw(notes, raw, text.len(), gaps))
                                })
                                .collect(),
                        });
                    }
                    gaps.uncatalogued.insert(pattern.clone());
                }
                // A constant of the catalogue may stand there too.
                Some(Note::Authored | Note::Locator(..) | Note::Because(_)) | None => {}
            }
        }
        // A constant text needs no note.
        match self.code(text) {
            Some(code) if placeholders(text).is_empty() => Argument::Message(Message {
                code: code.to_owned(),
                arguments: BTreeMap::new(),
            }),
            _ => Argument::Text {
                text: text.to_owned(),
            },
        }
    }

    fn raw(&self, notes: &Notes, raw: &Raw, within: usize, gaps: &mut Gaps) -> Argument {
        match raw {
            Raw::Causes(objects) => self.causes(notes, objects, gaps),
            Raw::Known(argument) => argument.clone(),
            Raw::Local(object) => Argument::Text {
                text: object.local_id.clone(),
            },
            Raw::Loose(text) => self.look_up(notes, text, within, gaps),
            Raw::Foreign(text) => match self.look_up(notes, text, within, gaps) {
                Argument::Text { text } => self.foreign(notes, &text, gaps),
                known => known,
            },
            Raw::List(items, separator) => Argument::List {
                items: items
                    .iter()
                    .map(|item| self.raw(notes, item, within, gaps))
                    .collect(),
                separator: separator.clone(),
            },
        }
    }
}

impl Catalogue {
    /// The `Debug` text of a library's error, or of one of ours: its variant
    /// by the catalogue's entry of that name, a payload in parentheses read
    /// alike, and anything else quoted.
    fn foreign(&self, notes: &Notes, text: &str, gaps: &mut Gaps) -> Argument {
        let quoted = |text: &str| Argument::Quoted {
            text: text.to_owned(),
        };
        let end = text
            .find(|next: char| !next.is_ascii_alphanumeric())
            .unwrap_or(text.len());
        let (name, rest) = text.split_at(end);
        let Some(code) = self
            .code(name)
            .filter(|_| name.starts_with(|first: char| first.is_ascii_uppercase()))
        else {
            return quoted(text);
        };
        let variant = Argument::Message(Message {
            code: code.to_owned(),
            arguments: BTreeMap::new(),
        });
        let words = |text: &str| Argument::Text {
            text: text.to_owned(),
        };
        let within = rest
            .strip_prefix('(')
            .and_then(|rest| rest.strip_suffix(')'));
        let mut items = vec![variant];
        match (rest, within) {
            ("", _) => return items.remove(0),
            (_, Some(within)) => {
                // A text without anything escaped is the text itself.
                let said = within
                    .strip_prefix('"')
                    .and_then(|rest| rest.strip_suffix('"'))
                    .filter(|said| !said.contains(['\\', '"']));
                match said {
                    Some(said) => items.extend([
                        words("(\""),
                        match self.look_up(notes, said, text.len(), gaps) {
                            Argument::Text { text } => quoted(&text),
                            known => known,
                        },
                        words("\")"),
                    ]),
                    None => {
                        items.extend([words("("), self.foreign(notes, within, gaps), words(")")]);
                    }
                }
            }
            _ => {
                let payload = rest.trim_start();
                items.extend([words(&rest[..rest.len() - payload.len()]), quoted(payload)]);
            }
        }
        Argument::List {
            items,
            separator: String::new(),
        }
    }
}

/// The code, and the argument, of a message that is a value throughout.
const VALUE: &str = "value";

type Notes = HashMap<String, Note>;

/// What the catalogues lacked when a report was worded.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Gaps {
    /// English texts and patterns without a code.
    pub uncatalogued: BTreeSet<String>,
    /// Codes without a text in the language asked for, worded in English.
    pub untranslated: BTreeSet<String>,
}

impl Gaps {
    /// Whether nothing was lacking.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.uncatalogued.is_empty() && self.untranslated.is_empty()
    }
}

impl Catalogue {
    /// What `english` says, from what `recording` noted, with its text in
    /// `locale` where one is given; what the catalogue lacked is added to
    /// `gaps`. For a text beside a report, as [`Report::word`] words those
    /// of one.
    pub fn word(
        &self,
        recording: &Recording,
        english: &str,
        locale: Option<Locale>,
        gaps: &mut Gaps,
    ) -> Wording {
        let Recording(()) = recording;
        let notes = notes();
        self.worded(
            notes.as_ref().unwrap_or(&Notes::new()),
            english,
            locale,
            gaps,
        )
    }

    fn worded(
        &self,
        notes: &Notes,
        english: &str,
        locale: Option<Locale>,
        gaps: &mut Gaps,
    ) -> Wording {
        let Message { code, arguments } = self.read(notes, english, gaps);
        let mut wording = Wording {
            code,
            arguments,
            translation: None,
        };
        if let Some(locale) = locale {
            self.translate(&mut wording, locale, &mut gaps.untranslated);
        }
        wording
    }

    /// Gives `wording` its text in `locale`; a code without one there is
    /// worded in English and added to `untranslated`.
    pub fn translate(
        &self,
        wording: &mut Wording,
        locale: Locale,
        untranslated: &mut BTreeSet<String>,
    ) {
        wording.translation = Some(Translation {
            locale,
            message: self.text(&wording.code, &wording.arguments, locale, untranslated),
        });
    }
}

impl Report {
    /// The wordings of every outcome and of every step of its explanation,
    /// each with its English text.
    fn wordings(&mut self) -> impl Iterator<Item = (String, &mut Option<Box<Wording>>)> {
        type Outcome<'a> = (
            &'a String,
            &'a mut Option<Box<Wording>>,
            &'a mut Option<crate::Explanation>,
        );
        let findings = self
            .findings
            .iter_mut()
            .map(|of| -> Outcome<'_> { (&of.message, &mut of.wording, &mut of.explanation) });
        let open = self
            .not_evaluated
            .iter_mut()
            .map(|of| -> Outcome<'_> { (&of.message, &mut of.wording, &mut of.explanation) });
        findings
            .chain(open)
            .flat_map(|(message, wording, explanation)| {
                let steps = explanation
                    .iter_mut()
                    .flat_map(|explanation| &mut explanation.entries)
                    .map(|entry| (entry.describe(), &mut entry.wording));
                std::iter::once((message.clone(), wording)).chain(steps)
            })
    }

    /// Words every outcome that has a [`Wording`] in `locale`: a report read
    /// back, worded by the check that wrote it. Answers whether any outcome
    /// lacks a wording and so stays English, beside the gaps.
    pub fn translate(&mut self, catalogue: &Catalogue, locale: Locale) -> (bool, Gaps) {
        let mut gaps = Gaps::default();
        let mut unworded = false;
        for (_, wording) in self.wordings() {
            match wording {
                Some(wording) => catalogue.translate(wording, locale, &mut gaps.untranslated),
                None => unworded = true,
            }
        }
        (unworded, gaps)
    }

    /// Gives every finding and not-evaluated outcome its [`Wording`], and
    /// every step of an expression's explanation, from what `recording`
    /// noted, its text in `locale` too where one is given. The `message` of
    /// each stays the English text, which identities and decisions are kept
    /// by.
    ///
    /// Word a report last, once nothing changes its messages any more.
    /// Answers what the catalogues lacked: such a part stays English.
    pub fn word(
        &mut self,
        recording: &Recording,
        catalogue: &Catalogue,
        locale: Option<Locale>,
    ) -> Gaps {
        let Recording(()) = recording;
        let mut gaps = Gaps::default();
        // Describing a step notes it, so every text is taken before the
        // notes are read.
        let texts: Vec<_> = self.wordings().collect();
        let notes = notes();
        let empty = Notes::new();
        let notes = notes.as_ref().unwrap_or(&empty);
        for (english, wording) in texts {
            *wording = Some(Box::new(
                catalogue.worded(notes, &english, locale, &mut gaps),
            ));
        }
        gaps
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Finding, Scope, Severity};

    const FILES: CatalogueFiles = CatalogueFiles {
        owner: "test",
        en: r#"{"above": "{height} m above {floor}: {why}", "why-open": "no floor", "within": "{length} within {count} object(s)", "and": " and ", "value": "{value}", "flat": "NotFlat"}"#,
        de: r#"{"above": "{height} m über {floor}: {why}", "why-open": "keine Decke", "within": "{length} bei {count} {count|Objekt|Objekten}", "and": " und ", "value": "{value}", "flat": "nicht eben"}"#,
    };

    fn report(messages: &[String]) -> Report {
        Report {
            findings: messages
                .iter()
                .map(|message| {
                    Finding::new(
                        RuleId::new("rule").unwrap(),
                        Scope::Project,
                        Severity::Error,
                        message.clone(),
                    )
                })
                .collect(),
            ..Report::default()
        }
    }

    /// A locator is the text `format!` writes; its parts are noted for
    /// whoever collects them, and never for a report.
    #[test]
    fn a_locator_is_noted_with_its_objects_for_a_collector_alone() {
        let source = crate::SourceId::new("cad", "locators").unwrap();
        let [wall, door] = ["#7", "#8"].map(|id| ObjectId::new(source.clone(), id).unwrap());
        let write = || {
            let openings = [door.to_string(), wall.to_string()].listed("+");
            let mut text = crate::locator!(
                "gap:{wall}:{door}:at={at:.3}:of={openings}",
                wall,
                door = LocalId(&door),
                at = 0.5_f64,
                openings
            );
            append(&mut text, &crate::locator!(";near:{door}", door));
            text
        };
        let written = write();
        assert_eq!(
            written,
            "gap:cad:locators/#7:#8:at=0.500:of=cad:locators/#8+cad:locators/#7;near:cad:locators/#8"
        );
        let recording = Recording::start();
        let (again, noted) = collected(write);
        assert_eq!(again, written);
        let noted = noted.unwrap();
        let Some(Note::Value(Raw::List(parts, _))) = noted.0.get(&written) else {
            panic!("{noted:?}");
        };
        let Raw::Loose(first) = &parts[0] else {
            panic!("{parts:?}");
        };
        let Some(Note::Locator(pattern, arguments)) = noted.0.get(first) else {
            panic!("{noted:?}");
        };
        assert_eq!(pattern, "gap:{wall}:{door}:at={at}:of={openings}");
        assert_eq!(arguments[1], ("door".to_owned(), Raw::Local(door)));
        assert!(!recording.knows(first));

        // Written again for a revision numbering the wall anew.
        let numbered = |wall: &str| {
            let object = |id: &str| ObjectId::new(source.clone(), id).unwrap();
            std::sync::Arc::new(crate::renumbering::Identities::new([
                (object(wall), Some("wall".to_owned())),
                (object("#8"), Some("door".to_owned())),
            ]))
        };
        let to = Renumbering::new(numbered("#7"), numbered("#70"));
        let (renumbered, texts) = noted.renumbered(&to);
        assert_eq!(
            texts[&written],
            "gap:cad:locators/#70:#8:at=0.500:of=cad:locators/#8+cad:locators/#70;near:cad:locators/#8"
        );
        let back = Renumbering::new(numbered("#70"), numbered("#7"));
        assert_eq!(renumbered.renumbered(&back).0.0, noted.0);
        // Listed by their ids, the two would stand the other way round.
        let turned = Renumbering::new(numbered("#7"), numbered("#9"));
        assert!(!noted.renumbered(&turned).1.contains_key(&written));
        // Gone, nothing naming it can be written.
        let gone = Renumbering::new(numbered("#7"), numbered("#8"));
        assert!(!noted.renumbered(&gone).1.contains_key(&written));
    }

    /// An author's name for a value: in the language asked for, or else in
    /// the author's own; English where it is stated, whatever is the default.
    #[test]
    fn a_name_in_several_languages_is_told_in_each() {
        let recording = Recording::start();
        let label = |default: &str, others: &[(&str, &str)]| {
            Label::from(crate::contract::LocalizedText {
                default: default.to_owned(),
                translations: others
                    .iter()
                    .map(|(tag, text)| ((*tag).to_owned(), (*text).to_owned()))
                    .collect(),
            })
        };
        let slope = label("slope", &[("de", "Neigung")]);
        let width = label("Breite", &[("en", "width"), ("fr", "largeur")]);
        let austrian = label("height", &[("de-AT", "Höhe"), ("de", " ")]);
        let plain = Label::from("cover");
        let messages: Vec<String> = [&slope, &width, &austrian, &plain]
            .map(|label| {
                message!(
                    "{height} m above {floor}: {why}",
                    height = 2,
                    floor = label,
                    why = ticked(label)
                )
            })
            .to_vec();
        assert_eq!(messages[0], "2 m above slope: `slope`");
        assert_eq!(messages[1], "2 m above width: `width`");
        let (german, _) = worded(&messages, &recording);
        assert_eq!(
            german,
            [
                "2 m über Neigung: `Neigung`",
                "2 m über Breite: `Breite`",
                "2 m über Höhe: `Höhe`",
                "2 m über cover: `cover`",
            ]
        );
    }

    fn worded(messages: &[String], recording: &Recording) -> (Vec<String>, Gaps) {
        let catalogue = Catalogue::compile(&[FILES]).unwrap();
        let mut report = report(messages);
        let gaps = report.word(recording, &catalogue, Some(Locale::De));
        for finding in &report.findings {
            let wording = finding.wording.as_ref().unwrap();
            assert_eq!(
                catalogue.text(
                    &wording.code,
                    &wording.arguments,
                    Locale::En,
                    &mut BTreeSet::new()
                ),
                finding.message
            );
        }
        (
            report
                .findings
                .iter()
                .map(|finding| finding.shown_message().to_owned())
                .collect(),
            gaps,
        )
    }

    #[test]
    fn nested_messages_numbers_and_lists_are_translated() {
        let recording = Recording::start();
        let why = "no floor".to_owned();
        let above = crate::message!(
            "{height:.2} m above {floor}: {why}",
            height = 0.5,
            floor = Verbatim("no floor"),
            why
        );
        assert_eq!(above, "0.50 m above no floor: no floor");
        let one = crate::message!(
            "{length} within {count} object(s)",
            length = interval(0.25, 0.75, Some("m")),
            count = 1,
        );
        let two = crate::message!(
            "{length} within {count} object(s)",
            length = attached(12.5, "%"),
            count = 2,
        );
        let both = [one, two].listed(" and ");
        let (texts, gaps) = worded(&[above, both], &recording);
        assert_eq!(
            texts,
            [
                "0,50 m über no floor: keine Decke",
                "zwischen 0,25 m und 0,75 m bei 1 Objekt und 12,5 % bei 2 Objekten"
            ]
        );
        assert!(gaps.is_empty() || gaps.untranslated == BTreeSet::from(["value".to_owned()]));
    }

    #[test]
    fn a_library_is_quoted_and_an_engine_text_is_no_authors() {
        let recording = Recording::start();
        let above = crate::message!(
            "{height} m above {floor}: {why}",
            height = 2,
            floor = Verbatim("slab"),
            why = Quoted("no luck")
        );
        // A rule translated from another format: its message is ours.
        let ours = authored("no floor".to_owned());
        let (texts, gaps) = worded(&[above, ours], &recording);
        assert_eq!(
            texts,
            [
                "2 m über slab: „no luck“ (Meldung der Programmbibliothek)",
                "keine Decke"
            ]
        );
        assert!(gaps.is_empty());
    }

    #[test]
    fn a_librarys_variants_are_named_and_the_rest_is_quoted() {
        let recording = Recording::start();
        let said = |text: &str| {
            crate::message!(
                "{height} m above {floor}: {why}",
                height = 2,
                floor = Verbatim("slab"),
                why = {
                    note(text.to_owned(), Note::Value(Raw::Foreign(text.to_owned())));
                    text
                }
            )
        };
        let texts = [
            "NotFlat",
            "NotFlat { by: 3 }",
            "NotFlat(NotFlat)",
            "NotFlat(\"no floor\")",
            "Odd(1)",
        ];
        let (texts, gaps) = worded(&texts.map(said), &recording);
        let why: Vec<&str> = texts
            .iter()
            .map(|text| text.split_once(": ").unwrap().1)
            .collect();
        assert_eq!(
            why,
            [
                "nicht eben",
                "nicht eben „{ by: 3 }“ (Meldung der Programmbibliothek)",
                "nicht eben(nicht eben)",
                "nicht eben(\"keine Decke\")",
                "„Odd(1)“ (Meldung der Programmbibliothek)",
            ]
        );
        assert!(gaps.is_empty());
        // A library that changed its words is quoted, never misquoted.
        let text = library("new words", || "old words".to_owned());
        assert_eq!(text, "new words");
        assert_eq!(
            worded(&[text], &recording).0,
            ["„new words“ (Meldung der Programmbibliothek)"]
        );
    }

    #[test]
    fn a_text_no_catalogue_knows_stays_and_is_told() {
        let recording = Recording::start();
        let unknown = crate::message!("unknown {thing}", thing = 3);
        let own = authored("the author's words".to_owned());
        let (texts, gaps) = worded(&[unknown.clone(), own.clone()], &recording);
        assert_eq!(texts, [unknown.clone(), own]);
        assert_eq!(
            gaps.uncatalogued,
            BTreeSet::from(["unknown {thing}".to_owned(), unknown])
        );
    }

    #[test]
    fn patterns_lose_their_formats() {
        assert_eq!(catalogued("{a:.3} of {b:length}"), "{a} of {b:length}");
        assert_eq!(catalogued("a:.3} {b}"), "a:.3} {b}");
        assert_eq!(precision("{ab:.1} {a:.3}", "a"), Some(3));
    }

    #[test]
    fn the_more_specific_pattern_is_kept_in_any_order() {
        let specific = Note::Pattern("a: {b}".into(), Vec::new());
        let general = Note::Pattern("{a}: {b}".into(), Vec::new());
        assert!(specific.precedes(&general) && !general.precedes(&specific));
    }
}
