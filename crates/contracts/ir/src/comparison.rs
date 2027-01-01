//! What a finding compared, as data: a value, the limit it was held to and
//! where each comes from, beside the message that words them.

use std::cmp::Ordering;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::ObjectId;
use crate::contract::AggregateFunction;
use crate::wording::Locale;

/// The most members a [`DecidingMembers`] names; it says how many more
/// there are.
pub const MAX_DECIDING_MEMBERS: usize = 16;

/// A finite number, ordered and equal by its bits' order
/// ([`f64::total_cmp`]).
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(try_from = "f64", into = "f64")]
pub struct Figure(f64);

impl Figure {
    /// `value`, unless it is infinite or no number.
    #[must_use]
    pub fn new(value: f64) -> Option<Self> {
        // One zero, so that equal numbers are equal figures.
        value.is_finite().then_some(Self(value + 0.0))
    }

    /// The number.
    #[must_use]
    pub const fn get(self) -> f64 {
        self.0
    }
}

impl TryFrom<f64> for Figure {
    type Error = String;
    fn try_from(value: f64) -> Result<Self, String> {
        Self::new(value).ok_or_else(|| "a figure is finite".to_owned())
    }
}
impl From<Figure> for f64 {
    fn from(figure: Figure) -> Self {
        figure.0
    }
}
impl PartialEq for Figure {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other).is_eq()
    }
}
impl Eq for Figure {}
impl PartialOrd for Figure {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for Figure {
    fn cmp(&self, other: &Self) -> Ordering {
        self.0.total_cmp(&other.0)
    }
}
impl Hash for Figure {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.0.to_bits().hash(state);
    }
}

/// A number in SI units, known to lie between two bounds: one number where
/// they agree.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Amount {
    pub lower: Figure,
    pub upper: Figure,
    /// Its unit as messages write it (`m`, `m²`, `rad`), none for a plain
    /// number.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<Arc<str>>,
}

impl Amount {
    /// The amount from `lower` to `upper`; `None` where either is not
    /// finite.
    #[must_use]
    pub fn new(lower: f64, upper: f64, unit: Option<Arc<str>>) -> Option<Self> {
        Some(Self {
            lower: Figure::new(lower)?,
            upper: Figure::new(upper)?,
            unit,
        })
    }
}

/// What a comparison's value or limit was read from.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum Compared {
    /// A measured value, as the rule names it with its parameters.
    Measured { name: Box<str> },
    /// A property the source states.
    Property {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        property_set: Option<Box<str>>,
        property: Box<str>,
    },
    /// A field of a member of a measured list; `list` where the comparison
    /// chose the member itself.
    Field {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        list: Option<Box<str>>,
        field: Box<str>,
    },
    /// How many objects or members there are.
    Count,
    /// What a function makes of a value of each member.
    Aggregate { function: AggregateFunction },
    /// A parameter of the rule.
    Parameter { name: Box<str> },
    /// A value the rule derives.
    Derived { name: Box<str> },
    /// Computed from several of these.
    Computed,
}

/// A bound a value was held to.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Limit {
    pub amount: Amount,
    /// Whether the bound itself fails (`more than` in place of `at least`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub exclusive: bool,
    /// The rule's parameter that states it, where it is one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parameter: Option<Box<str>>,
}

/// A value and the limit it fails or may fail, or both ends of the range.
///
/// A report holds one for each finding, and the findings of a rule mostly
/// compare one thing with one limit: they share both ([`Self::share`]).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Comparison {
    /// What was compared.
    pub compared: Arc<Compared>,
    /// Its value.
    pub value: Amount,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at_least: Option<Arc<Limit>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at_most: Option<Arc<Limit>>,
}

impl Comparison {
    /// Takes over every part that is the same in `other`, so that both hold
    /// it once.
    pub fn share(&mut self, other: &Self) {
        fn one<T: PartialEq + ?Sized>(own: &mut Arc<T>, other: &Arc<T>) {
            if !Arc::ptr_eq(own, other) && own == other {
                *own = Arc::clone(other);
            }
        }
        one(&mut self.compared, &other.compared);
        if let (Some(own), Some(other)) = (&mut self.value.unit, &other.value.unit) {
            one(own, other);
        }
        for (own, other) in [
            (&mut self.at_least, &other.at_least),
            (&mut self.at_most, &other.at_most),
        ] {
            if let (Some(own), Some(other)) = (own, other) {
                one(own, other);
            }
        }
    }

    /// The comparison that holds exactly where this one does not: what a rule
    /// asks for that lets none of its members do this. `None` for a range,
    /// whose contrary is no range.
    #[must_use]
    pub fn contrary(self) -> Option<Self> {
        let turned = |limit: Arc<Limit>| {
            let limit = Arc::unwrap_or_clone(limit);
            Arc::new(Limit {
                exclusive: !limit.exclusive,
                ..limit
            })
        };
        let (at_least, at_most) = match (self.at_least, self.at_most) {
            (Some(least), None) => (None, Some(turned(least))),
            (None, Some(most)) => (Some(turned(most)), None),
            _ => return None,
        };
        Some(Self {
            at_least,
            at_most,
            ..self
        })
    }

    /// How far the value misses the limit it fails, or may miss it: from
    /// zero where it may just meet it, `None` where it surely meets both.
    #[must_use]
    pub fn missing(&self) -> Option<Amount> {
        let (value, unit) = (&self.value, &self.value.unit);
        let miss = |least: f64, most: f64| {
            (most > 0.0)
                .then(|| Amount::new(least.max(0.0), most, unit.clone()))
                .flatten()
        };
        let short = self.at_least.as_ref().and_then(|limit| {
            miss(
                limit.amount.lower.get() - value.upper.get(),
                limit.amount.upper.get() - value.lower.get(),
            )
        });
        short.or_else(|| {
            let limit = self.at_most.as_ref()?;
            miss(
                value.lower.get() - limit.amount.upper.get(),
                value.upper.get() - limit.amount.lower.get(),
            )
        })
    }
}

/// The members of a list that decided what an aggregate over it came to.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DecidingMembers {
    /// At most [`MAX_DECIDING_MEMBERS`] of them, the most telling first: those
    /// with a length by it, the longest first, then the others in the list's
    /// order.
    pub members: Vec<DecidingMember>,
    /// How many more decided it alike.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub more: usize,
    /// How many members the list has.
    pub of: usize,
}

impl DecidingMembers {
    /// One line for each member named, and one saying how many more there
    /// are: figures and signs alone, numbers as `locale` writes them, for a
    /// report a person reads.
    ///
    /// `7/25 · 0.9 m (≥ 1 m) · (0; 5; 3) → (4; 5; 3) · 4 m`
    #[must_use]
    pub fn lines(&self, locale: Locale) -> Vec<String> {
        let mut lines: Vec<String> = self
            .members
            .iter()
            .map(|member| member.line(self.of, locale))
            .collect();
        if self.more > 0 {
            lines.push(format!("… +{}", self.more));
        }
        lines
    }
}

/// `value` to `places` decimals, none of them a trailing zero.
fn rounded(value: Figure, places: usize, locale: Locale) -> String {
    let text = format!("{:.places$}", value.get());
    let text = text.trim_end_matches('0').trim_end_matches('.');
    locale.number(if text == "-0" { "0" } else { text })
}

impl Amount {
    fn shown(&self, locale: Locale) -> String {
        let (lower, upper) = (
            rounded(self.lower, 6, locale),
            rounded(self.upper, 6, locale),
        );
        let number = if lower == upper {
            lower
        } else {
            format!("{lower}..{upper}")
        };
        match &self.unit {
            Some(unit) => [number.as_str(), unit].join(" "),
            None => number,
        }
    }
}

impl DecidingMember {
    fn line(&self, of: usize, locale: Locale) -> String {
        let last = self.index + self.joined.max(1) - 1;
        let mut parts = vec![if last > self.index {
            format!("{}–{last}/{of}", self.index)
        } else {
            format!("{last}/{of}")
        }];
        if self.place.is_none() {
            parts.extend(self.objects.first().map(ToString::to_string));
        }
        if let Some(comparison) = &self.comparison {
            let bound = |limit: &Option<Arc<Limit>>, signs: [&str; 2]| {
                limit.as_ref().map(|limit| {
                    let sign = signs[usize::from(limit.exclusive)];
                    [sign, &limit.amount.shown(locale)].join(" ")
                })
            };
            let bounds: Vec<String> = [
                bound(&comparison.at_least, ["≥", ">"]),
                bound(&comparison.at_most, ["≤", "<"]),
            ]
            .into_iter()
            .flatten()
            .collect();
            parts.push(format!(
                "{} ({})",
                comparison.value.shown(locale),
                bounds.join("; ")
            ));
        }
        if let Some(place) = &self.place {
            let point =
                |at: &[Figure; 3]| format!("({})", at.map(|at| rounded(at, 3, locale)).join("; "));
            let start = point(&place.start);
            parts.push(match &place.end {
                Some(end) => [start, point(end)].join(" → "),
                None => start,
            });
        }
        if let Some(length) = self.length {
            parts.push(format!("{} m", rounded(length, 3, locale)));
        }
        parts.join(" · ")
    }
}

/// One member that decided an aggregate, and where it lies.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DecidingMember {
    /// The member's place in the list, from 1.
    pub index: usize,
    /// How many members in a row this is, from `index` on, where stretches
    /// that go on in a straight line and came to the same are told as one;
    /// absent for a single member.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub joined: usize,
    /// What messages call it: its words, or an object's identity.
    pub name: String,
    /// Whether it may be no member at all.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub uncertain: bool,
    /// The aggregate's value for it, rendered with its unit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    /// Why that was not evaluated, when it was not.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub not_evaluated: Option<String>,
    /// The comparison the member failed, where one did decide it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub comparison: Option<Comparison>,
    /// The key it keeps when the model is delivered again; none for several
    /// members in one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    /// Where it lies, for a member the list places.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<MemberPlace>,
    /// Its length in metres, for one that has a length.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub length: Option<Figure>,
    /// The objects it is or names.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub objects: Vec<ObjectId>,
}

/// Where a member lies in the model's coordinates, in metres: a point, or an
/// edge from `start` to `end`. Each coordinate is the middle of what is known
/// of it, to find and to mark the place, not to measure from.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MemberPlace {
    pub start: [Figure; 3],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end: Option<[Figure; 3]>,
}

/// How far apart two ends may lie that are one, in metres, and how much
/// longer the way over a point between two others may be than straight on.
const TOGETHER: f64 = 1.0e-6;

impl MemberPlace {
    /// Whether `next` is an edge that begins where this one ends and goes on in
    /// a straight line, neither aside nor back.
    #[must_use]
    pub fn leads_to(&self, next: &Self) -> bool {
        let apart = |a: &[Figure; 3], b: &[Figure; 3]| {
            let [x, y, z] = [0, 1, 2].map(|axis| a[axis].get() - b[axis].get());
            x.hypot(y).hypot(z)
        };
        let (Some(turn), Some(to)) = (&self.end, &next.end) else {
            return false;
        };
        apart(turn, &next.start) <= TOGETHER
            && apart(&self.start, turn) + apart(&next.start, to) - apart(&self.start, to)
                <= TOGETHER
    }
}

#[allow(clippy::trivially_copy_pass_by_ref)]
pub(crate) const fn is_zero(value: &usize) -> bool {
    *value == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn limit(value: f64) -> Limit {
        Limit {
            amount: Amount::new(value, value, Some("m".into())).unwrap(),
            exclusive: false,
            parameter: Some("minimum".into()),
        }
    }

    #[test]
    fn a_comparison_tells_how_much_is_missing_and_reads_back() {
        let mut comparison = Comparison {
            compared: Arc::new(Compared::Measured {
                name: "door_clear_width".into(),
            }),
            value: Amount::new(0.75, 0.8125, Some("m".into())).unwrap(),
            at_least: Some(Arc::new(limit(0.875))),
            at_most: None,
        };
        let missing = comparison.missing().unwrap();
        assert_eq!((missing.lower.get(), missing.upper.get()), (0.0625, 0.125));
        let text = serde_json::to_string(&comparison).unwrap();
        assert!(!text.contains("exclusive") && !text.contains("atMost"));
        assert_eq!(
            serde_json::from_str::<Comparison>(&text).unwrap(),
            comparison
        );
        // Another finding of the rule holds what is the same once.
        let mut next = serde_json::from_str::<Comparison>(&text).unwrap();
        next.value = Amount::new(0.5, 0.5, Some("m".into())).unwrap();
        next.share(&comparison);
        assert!(Arc::ptr_eq(&next.compared, &comparison.compared));
        assert!(Arc::ptr_eq(
            next.at_least.as_ref().unwrap(),
            comparison.at_least.as_ref().unwrap()
        ));
        assert_eq!(next.value.lower.get(), 0.5);
        // It may just meet its limit; then it surely does.
        comparison.at_least = Some(Arc::new(limit(0.8)));
        assert_eq!(comparison.missing().unwrap().lower.get(), 0.0);
        comparison.at_least = Some(Arc::new(limit(0.75)));
        assert_eq!(comparison.missing(), None);
        comparison.at_most = Some(Arc::new(limit(0.5)));
        assert_eq!(comparison.missing().unwrap().lower.get(), 0.25);
    }

    #[test]
    fn a_member_is_one_line_of_figures() {
        let at = |x: f64, y: f64| [x, y, 3.0].map(|value| Figure::new(value).unwrap());
        let members = DecidingMembers {
            members: vec![DecidingMember {
                index: 7,
                joined: 0,
                name: "member 7 of 25".into(),
                uncertain: false,
                value: Some("false".into()),
                not_evaluated: None,
                comparison: Some(Comparison {
                    compared: Arc::new(Compared::Field {
                        list: None,
                        field: "guarded_height".into(),
                    }),
                    value: Amount::new(0.899_999_999_9, 0.9, Some("m".into())).unwrap(),
                    at_least: Some(Arc::new(limit(1.0))),
                    at_most: None,
                }),
                key: None,
                place: Some(MemberPlace {
                    start: at(-0.000_01, 5.5),
                    end: Some(at(4.0, 5.5)),
                }),
                length: Figure::new(4.0),
                objects: Vec::new(),
            }],
            more: 2,
            of: 25,
        };
        assert_eq!(
            members.lines(Locale::En),
            [
                "7/25 · 0.9 m (≥ 1 m) · (0; 5.5; 3) → (4; 5.5; 3) · 4 m",
                "… +2"
            ]
        );
        assert_eq!(
            members.lines(Locale::De)[0],
            "7/25 · 0,9 m (≥ 1 m) · (0; 5,5; 3) → (4; 5,5; 3) · 4 m"
        );
    }

    #[test]
    fn an_edge_leads_to_the_one_that_goes_on_straight_from_its_end() {
        let at = |x: f64, y: f64| [x, y, 3.0].map(|value| Figure::new(value).unwrap());
        let edge = |from, to| MemberPlace {
            start: from,
            end: Some(to),
        };
        let first = edge(at(0.0, 0.0), at(1.0, 0.5));
        assert!(first.leads_to(&edge(at(1.0, 0.5), at(3.0, 1.5))));
        // Round a corner, back, after a gap, and to a point.
        assert!(!first.leads_to(&edge(at(1.0, 0.5), at(3.0, 0.5))));
        assert!(!first.leads_to(&edge(at(1.0, 0.5), at(0.2, 0.1))));
        assert!(!first.leads_to(&edge(at(1.2, 0.6), at(3.0, 1.5))));
        let point = MemberPlace {
            start: at(1.0, 0.5),
            end: None,
        };
        assert!(!first.leads_to(&point));
    }

    #[test]
    fn no_figure_is_infinite() {
        assert!(Amount::new(0.0, f64::INFINITY, None).is_none());
        assert_eq!(Figure::new(-0.0), Figure::new(0.0));
        assert!(serde_json::from_str::<Figure>("1e999").is_err());
    }
}
