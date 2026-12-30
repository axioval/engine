//! Evaluating an [`Expression`] for one object: values are intervals with
//! units, truth is three-valued, and `null` is never "not evaluated".
//!
//! - A value is [`Value`]: `null` (the source states none), a truth, a
//!   number as an [`Interval`] in coherent units with its [`Unit`], text,
//!   an enumeration value, a date or a date-time.
//! - Not evaluated is [`NotEvaluated`]: a value could not be read or
//!   measured, or a result cannot be decided. It names the subexpression by
//!   its path (`requirement.and[2].compare.left`) and carries a reason.
//! - Truth is Kleene's over true, false and `null`, with not evaluated
//!   apart: `and` is false when any operand is false and `or` true when
//!   any is true, whatever the others; otherwise the first not-evaluated
//!   operand decides, then `null`. A comparison with `null` is `null`, and
//!   `null` in a truth's place stays `null`: missing information, never
//!   false and never a pass.
//! - A comparison of intervals is decided only when every value they allow
//!   gives the same answer; a straddling one is not evaluated.
use axioval_ir::wording;
use std::collections::BTreeMap;
use std::fmt;

use axioval_ir::contract::{
    AggregateFunction, AggregateSource, Branch, Expression, ExpressionComparison, KeySide, Label,
    PropertyScope, ScalarValue, Selector, SlopeForm, TableRow,
};
use axioval_ir::{
    Comparison, Date, DateTime, Evidence, Explanation, ExplanationEntry, MAX_EXPLANATION_ENTRIES,
    PropertyValue, QuantityDimension,
};

use super::compared;
use super::interval::{Interval, IntervalFailure};
use super::unit::{Unit, parse_unit, parse_whole_unit};

/// One value of an expression.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    /// The source states no value.
    Null,
    /// A truth.
    Boolean(bool),
    /// A number in coherent units: a plain number, or a quantity of `unit`.
    Number {
        /// Every value it may be; a point when known exactly.
        value: Interval,
        /// Its unit; [`Unit::NONE`] for a plain number.
        unit: Unit,
    },
    /// Text.
    Text(String),
    /// A value of an enumeration.
    Enum(String),
    /// A calendar date.
    Date(Date),
    /// A date and time with its offset.
    DateTime(DateTime),
}

impl Value {
    /// A plain number known exactly.
    #[must_use]
    pub fn number(value: f64) -> Self {
        Self::Number {
            value: Interval::point(value),
            unit: Unit::NONE,
        }
    }

    /// A quantity of `dimension` within `value`, in its SI unit.
    #[must_use]
    pub fn quantity(value: Interval, dimension: QuantityDimension) -> Self {
        Self::Number {
            value,
            unit: Unit::of(Some(dimension)),
        }
    }

    /// The value a literal states.
    ///
    /// # Errors
    ///
    /// A quantity whose unit does not parse.
    pub fn from_literal(literal: &ScalarValue) -> Result<Self, String> {
        Ok(match literal {
            ScalarValue::Boolean { value } => Self::Boolean(*value),
            ScalarValue::Integer { value } => Self::integer(*value),
            ScalarValue::Number { value } => Self::number(*value),
            ScalarValue::Quantity { value, unit } => {
                let written = parse_whole_unit(unit)?;
                let coherent = written.coherent(*value);
                if !coherent.is_finite() {
                    return Err(message!("`{value}` overflows in coherent units", value));
                }
                Self::Number {
                    value: Interval::point(coherent),
                    unit: written.unit().clone(),
                }
            }
            ScalarValue::String { value } => Self::Text(value.clone()),
            ScalarValue::Enum { value } => Self::Enum(value.clone()),
            ScalarValue::Date { value } => Self::Date(*value),
            ScalarValue::DateTime { value } => Self::DateTime(*value),
        })
    }

    /// An integer, widened where it has no exact binary value.
    #[must_use]
    #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
    pub fn integer(value: i64) -> Self {
        let float = value as f64;
        let interval = if float as i64 == value && float.abs() < 9.0e15 {
            Interval::point(float)
        } else {
            Interval {
                lower: float.next_down(),
                upper: float.next_up(),
            }
        };
        Self::Number {
            value: interval,
            unit: Unit::NONE,
        }
    }

    /// The value a source states.
    ///
    /// # Errors
    ///
    /// A value that is no single scalar: a list, a bounded value, a table,
    /// a reference or a complex property.
    pub fn from_property(value: &PropertyValue) -> Result<Self, String> {
        Ok(match value {
            PropertyValue::Null => Self::Null,
            PropertyValue::Boolean(value) => Self::Boolean(*value),
            PropertyValue::Integer(value) => Self::integer(*value),
            PropertyValue::Decimal(value) => Self::number(*value),
            PropertyValue::Quantity { value, dimension } => {
                Self::quantity(Interval::point(*value), *dimension)
            }
            PropertyValue::Measured {
                lower,
                upper,
                dimension,
            } => Self::Number {
                value: Interval::new(*lower, *upper).ok_or("a measured interval is not ordered")?,
                unit: Unit::of(*dimension),
            },
            PropertyValue::String(value) => Self::Text(value.clone()),
            PropertyValue::Date(value) => Self::Date(*value),
            PropertyValue::DateTime(value) => Self::DateTime(*value),
            PropertyValue::List(_) => return Err("a list is no single value".into()),
            PropertyValue::Bounded { .. } => {
                return Err("a bounded value is no single value".into());
            }
            PropertyValue::Table(_) => return Err("a table value is no single value".into()),
            PropertyValue::Reference(_) => {
                return Err("a reference to another instance is no value".into());
            }
            PropertyValue::Complex => return Err("a complex property is no value".into()),
        })
    }

    /// The value of the property `name` of `set`, marked measured
    /// ([`Self::measured`]) where the engine measures it from geometry
    /// ([`axioval_ir::MEASURED_SET`]) rather than reads what the source
    /// states, within the `rounding` the measurement states, if any.
    ///
    /// # Errors
    ///
    /// As [`Self::from_property`].
    pub fn from_read(
        set: Option<&str>,
        name: &str,
        value: &PropertyValue,
        rounding: Option<f64>,
    ) -> Result<Self, String> {
        let read = Self::from_property(value)?;
        Ok(if from_geometry(set, name) {
            read.measured_within(rounding)
        } else {
            read
        })
    }

    /// The value as measured from placed geometry: a comparison allows for
    /// the rounding of its coordinates ([`Unit::of_measured`]). Anything but
    /// a number is itself.
    #[must_use]
    pub fn measured(self) -> Self {
        match self {
            Self::Number { value, unit } => Self::Number {
                value,
                unit: unit.of_measured(),
            },
            other => other,
        }
    }

    /// The value as measured from placed geometry whose coordinates'
    /// rounding moves it by no more than `rounding` ([`Unit::within`]); by
    /// what its dimension allows ([`Self::measured`]) where none is stated.
    #[must_use]
    pub fn measured_within(self, rounding: Option<f64>) -> Self {
        match (self, rounding) {
            (Self::Number { value, unit }, Some(rounding)) => Self::Number {
                value,
                unit: unit.within(rounding),
            },
            (other, _) => other.measured(),
        }
    }

    /// The kind of value, for messages.
    #[must_use]
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Null => "null",
            Self::Boolean(_) => "a truth",
            Self::Number { unit, .. } if unit.is_plain() => "a number",
            Self::Number { .. } => "a quantity",
            Self::Text(_) => "text",
            Self::Enum(_) => "an enumeration value",
            Self::Date(_) => "a date",
            Self::DateTime(_) => "a date-time",
        }
    }
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Null => f.write_str("null"),
            Self::Boolean(value) => write!(f, "{value}"),
            Self::Number { value, unit } => {
                if wording::recording() {
                    let (lower, upper) = (value.lower, value.upper);
                    return f.write_str(&match (value.is_point(), unit.is_plain()) {
                        (true, true) => wording::number_text(lower),
                        (true, false) => wording::quantity(lower, unit),
                        (false, true) => message!("{lower}..{upper}", lower, upper),
                        (false, false) => {
                            message!("{lower}..{upper} {unit}", lower, upper, unit)
                        }
                    });
                }
                if value.is_point() {
                    write!(f, "{}", value.lower)?;
                } else {
                    write!(f, "{}..{}", value.lower, value.upper)?;
                }
                if !unit.is_plain() {
                    write!(f, "{}", message!(" {unit}", unit))?;
                }
                Ok(())
            }
            Self::Text(value) | Self::Enum(value) => write!(f, "`{value}`"),
            Self::Date(value) => write!(f, "{value}"),
            Self::DateTime(value) => write!(f, "{value}"),
        }
    }
}

/// Why an expression, or one of its subexpressions, is not evaluated.
#[derive(Clone, Debug, PartialEq)]
pub enum Reason {
    /// A property, parameter, derived value or table cell could not be
    /// read or measured.
    Unreadable(String),
    /// A comparison's operands allow values that answer it both ways.
    Straddles {
        /// The left operand.
        left: Box<Value>,
        /// The right operand.
        right: Box<Value>,
    },
    /// An `if` condition is not evaluated and the branches it chooses
    /// between do not agree.
    UndecidedCondition(Box<NotEvaluated>),
    /// A divisor may be zero.
    ZeroDivisor,
    /// A result is not finite.
    Overflow,
    /// An operand lies outside a function's domain.
    Domain,
    /// The operand of a logarithm may be zero or below.
    LogarithmNotPositive,
    /// A base that may be negative has an exponent that is, or may be, no
    /// whole number.
    NegativeBase,
    /// A value is not of the kind the operation needs: a property whose
    /// type is only known when read, or units that differ.
    Mismatch(String),
    /// A text pattern does not compile.
    InvalidPattern(String),
    /// This text states no number.
    NoNumber(String),
    /// The rule's evaluation budget is spent (#447).
    BudgetExhausted,
    /// An aggregate's result depends on members whose membership cannot
    /// be decided, this many.
    UndecidedMembers(usize),
    /// This many members of an `argmin` or `argmax` may be the extreme,
    /// and their values differ.
    UndecidedExtreme(usize),
    /// The order of a pair of a `pairs` is undecided: the intervals of
    /// `by` let another member come between the two members named, or
    /// either come first.
    UndecidedOrder(String, String),
}

impl fmt::Display for Reason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unreadable(why) => write!(f, "{}", message!("cannot be read: {why}", why)),
            Self::Straddles { left, right } => {
                write!(
                    f,
                    "{}",
                    message!("{left} and {right} allow both answers", left, right)
                )
            }
            Self::UndecidedCondition(why) => {
                write!(
                    f,
                    "{}",
                    message!("the branches disagree and the condition {why}", why)
                )
            }
            Self::ZeroDivisor => f.write_str("the divisor may be zero"),
            Self::Overflow => f.write_str("the result is not finite"),
            Self::Domain => f.write_str("the operand lies outside the function's domain"),
            Self::LogarithmNotPositive => {
                f.write_str("the operand of a logarithm may be zero or below")
            }
            Self::NegativeBase => {
                f.write_str("a base that may be negative has an exponent that is no whole number")
            }
            Self::Mismatch(why) => f.write_str(why),
            Self::NoNumber(text) => {
                write!(
                    f,
                    "{}",
                    message!("the text `{text}` states no number", text)
                )
            }
            Self::InvalidPattern(why) => {
                write!(f, "{}", message!("the pattern is invalid: {why}", why))
            }
            Self::BudgetExhausted => {
                f.write_str("the rule's expression evaluation budget is spent")
            }
            Self::UndecidedMembers(count) => write!(
                f,
                "{}",
                message!(
                    "it depends on {count} member(s) whose membership cannot be decided",
                    count
                )
            ),
            Self::UndecidedExtreme(count) => write!(
                f,
                "{}",
                message!(
                    "{count} members may be the extreme, and their values differ",
                    count
                )
            ),
            Self::UndecidedOrder(earlier, later) => write!(
                f,
                "{}",
                message!(
                    "whether {earlier} and {later} follow each other is undecided by their order",
                    earlier,
                    later
                )
            ),
        }
    }
}

/// A subexpression that is not evaluated, by its path, and why.
#[derive(Clone, Debug, PartialEq)]
pub struct NotEvaluated {
    /// Where in the expression, such as `requirement.and[2].compare.left`.
    pub path: String,
    /// The node's author label, if it carries one.
    pub label: Option<Label>,
    /// Why.
    pub reason: Reason,
}

impl fmt::Display for NotEvaluated {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.label {
            Some(label) => write!(
                f,
                "{}",
                message!(
                    "`{label}` ({path}) {reason}",
                    label,
                    path = self.path,
                    reason = self.reason
                )
            ),
            None => write!(
                f,
                "{}",
                message!("`{path}` {reason}", path = self.path, reason = self.reason)
            ),
        }
    }
}

/// What a leaf of an expression reads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    /// A property of the object in scope.
    Property {
        /// Its set, if named.
        set: Option<String>,
        /// Its name.
        name: String,
    },
    /// A parameter of the rule.
    Parameter(String),
    /// A derived value of the ruleset.
    Derived(String),
    /// The members of an aggregate.
    Aggregate(AggregateFunction),
    /// The members of an `argmin` (`greatest` false) or `argmax`, and how
    /// each it chose is named: every member that may be the extreme.
    Extreme {
        /// Whether the greatest `by` was sought.
        greatest: bool,
        /// The members chosen, named.
        chosen: Vec<String>,
    },
    /// The consecutive pairs of a `pairs`, and the pairs that decide it,
    /// named `earlier → later`: those failing an `all`, holding an `any`,
    /// holding a `none` that fails, or that may be the least or greatest.
    Pairs {
        /// The function over the pairs.
        function: AggregateFunction,
        /// The deciding pairs, named.
        chosen: Vec<String>,
    },
    /// A value read of the earlier (`previous`) or later member of a pair.
    Neighbour {
        /// Whether the earlier member was read.
        previous: bool,
    },
    /// Another rule's outcome about the object in scope.
    Rule {
        /// The rule.
        rule: String,
        /// What was read of it.
        read: RuleRead,
    },
    /// A cell of a table parameter.
    Lookup {
        /// The table parameter.
        table: String,
        /// The column read.
        column: String,
    },
    /// A value a catalogue states for one of its entries, never the
    /// model's: its evidence cites the catalogue, its version and the
    /// entry.
    Catalogue {
        /// The catalogue.
        catalogue: String,
        /// The entry's key, as the expression computed it.
        key: String,
        /// The column read.
        column: String,
        /// The position its range was read at, for a catalogue stating
        /// its entries per range (#324).
        at: Option<String>,
    },
    /// A value a context zone supplied beside the model states (#324),
    /// never the model's: its evidence cites the zone's file and feature.
    Zone {
        /// The zone, by id.
        zone: String,
        /// The key read; `None` for the zone's id.
        value: Option<String>,
    },
}

/// How a `zone` expression names its zone (#324).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ZoneNamed<'a> {
    /// By its id.
    Id(&'a str),
    /// As the zone of this kind the object in scope stands in.
    StandsIn(&'a str),
}

impl fmt::Display for ZoneNamed<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Id(id) => write!(f, "{}", message!("context zone `{id}`", id)),
            Self::StandsIn(kind) => write!(
                f,
                "{}",
                message!("the context zone of kind `{kind}` it stands in", kind)
            ),
        }
    }
}

/// A leaf's answer: its value, or why it has none, and the evidence it
/// rests on.
#[derive(Clone, Debug, PartialEq)]
pub struct Leaf {
    /// The value read, or why none could be.
    pub value: Result<Value, String>,
    /// The evidence of the read.
    pub evidence: Vec<Evidence>,
}

impl Leaf {
    /// A value read without evidence of its own (a rule parameter).
    #[must_use]
    pub fn stated(value: Value) -> Self {
        Self {
            value: Ok(value),
            evidence: Vec::new(),
        }
    }

    /// No value, and why.
    #[must_use]
    pub fn unreadable(why: impl Into<String>) -> Self {
        Self {
            value: Err(why.into()),
            evidence: Vec::new(),
        }
    }
}

/// One leaf the evaluation read, in reading order.
#[derive(Clone, Debug, PartialEq)]
pub struct Read {
    /// Where in the expression.
    pub path: String,
    /// What was read.
    pub source: Source,
    /// The leaf's answer.
    pub leaf: Leaf,
}

/// What an expression reads of another rule's outcome about the object
/// in scope.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RuleRead {
    /// Whether it passed the object: true, false when it reported a
    /// finding, `null` when it did not select it.
    Outcome,
    /// Whether it selected the object: true or false.
    Selected,
    /// How many findings it reported about the object.
    FindingCount,
    /// The greatest graded deviation of its findings about the object.
    Deviation,
}

/// One member of an aggregate: whether it surely is one, and its value
/// with that member in scope.
#[derive(Clone, Debug, PartialEq)]
pub struct Member {
    /// Whether the member surely belongs; `false` when its path or filter
    /// could not decide it.
    pub certain: bool,
    /// Its value: `null` for a count, which reads none.
    pub value: Result<Value, NotEvaluated>,
    /// The evidence of its membership and its value.
    pub evidence: Vec<Evidence>,
}

/// One member of an `argmin` or `argmax`: whether it surely is one, its
/// `by` and its `value` with it in scope, and how a finding names it.
#[derive(Clone, Debug, PartialEq)]
pub struct Ranked {
    /// Whether the member surely belongs; `false` when its path or filter
    /// could not decide it.
    pub certain: bool,
    /// What ranks it.
    pub by: Result<Value, NotEvaluated>,
    /// What is read of it where it is chosen.
    pub value: Result<Value, NotEvaluated>,
    /// The evidence of its membership and its `by`, cited whether or not
    /// it is chosen: it decides which members are.
    pub evidence: Vec<Evidence>,
    /// The evidence of its `value`, cited only where it is chosen.
    pub value_evidence: Vec<Evidence>,
    /// Words naming it: its identity, or a measured member's words.
    pub name: String,
}

/// One member of a `pairs`: whether it surely is one, what orders it,
/// and how a finding names it.
#[derive(Clone, Debug, PartialEq)]
pub struct Sequenced {
    /// Whether the member surely belongs; `false` when its path or filter
    /// could not decide it.
    pub certain: bool,
    /// What orders it, with it in scope.
    pub by: Result<Value, NotEvaluated>,
    /// The evidence of its membership and its `by`.
    pub evidence: Vec<Evidence>,
    /// Words naming it: its identity, or a measured member's words.
    pub name: String,
}

/// A value read with a member of a pair in scope, and its evidence.
pub type PairRead = (Result<Value, NotEvaluated>, Vec<Evidence>);

/// Answers an expression's leaves for one object in scope.
pub trait ExpressionContext {
    /// Spends the work of evaluating one node; false once the budget is
    /// spent, which leaves the expression not evaluated. The runtime's
    /// contexts spend the calling thread's budget ([`super::budget::spend`]).
    fn spend(&mut self) -> bool {
        true
    }

    /// A property of the object, `set` and `name` as the expression names
    /// them.
    fn property(&mut self, set: Option<&str>, name: &str) -> Leaf;

    /// A property of the rule's checked object (`of: subject`): the object
    /// in scope, except inside an aggregate's member scope.
    fn subject_property(&mut self, set: Option<&str>, name: &str) -> Leaf {
        self.property(set, name)
    }

    /// A parameter of the rule.
    fn parameter(&mut self, name: &str) -> Leaf;

    /// A derived value of the ruleset.
    fn derived(&mut self, name: &str) -> Leaf {
        Leaf::unreadable(message!("no derived value `{name}` is declared", name))
    }

    /// The `column` cell of the most specific row of the table parameter
    /// `table` whose key columns match `keys`, those named in `steps` by
    /// their steps.
    fn lookup(
        &mut self,
        table: &str,
        keys: &BTreeMap<String, Value>,
        steps: &BTreeMap<String, KeySide>,
        column: &str,
    ) -> Leaf {
        let _ = (keys, steps, column);
        Leaf::unreadable(message!("table `{table}` cannot be looked up here", table))
    }

    /// The rows of the table parameter `table`, handed to `read`, whose
    /// answer is the leaf's: `interpolate` and `lookup2` read a table
    /// through it.
    fn table(&mut self, table: &str, read: &mut dyn FnMut(&[TableRow]) -> Leaf) -> Leaf {
        let _ = read;
        Leaf::unreadable(message!("table `{table}` cannot be read here", table))
    }

    /// The `column` value of the entry of the catalogue `catalogue` whose
    /// key is `key`, as the catalogue states it, cited with the catalogue,
    /// its version and the entry: `null` for an empty cell, unreadable
    /// (naming the key) where no entry has it.
    fn catalogue(&mut self, catalogue: &str, key: &str, column: &str) -> Leaf {
        let _ = (key, column);
        Leaf::unreadable(message!(
            "catalogue `{catalogue}` cannot be read here",
            catalogue
        ))
    }

    /// The `column` value of the entry of the catalogue `catalogue` whose
    /// key is `key` and whose range holds the position `at` (#324), as
    /// [`ExpressionContext::catalogue`] reads one entry.
    fn catalogue_at(&mut self, catalogue: &str, key: &str, at: &Value, column: &str) -> Leaf {
        let _ = (key, at, column);
        Leaf::unreadable(message!(
            "catalogue `{catalogue}` cannot be read here",
            catalogue
        ))
    }

    /// The value the context zone `zone` names states under `value` (its
    /// id without one), and the zone's id (#324): `zone` names it by id
    /// or by the kind the object in scope stands in.
    ///
    /// # Errors
    ///
    /// Why the zone cannot be named; its value's own refusal is in the
    /// leaf.
    fn zone(
        &mut self,
        zone: &ZoneNamed<'_>,
        value: Option<&str>,
    ) -> Result<(String, Leaf), String> {
        let _ = value;
        Err(message!("{zone} cannot be read here", zone))
    }

    /// What the rule `rule` of the ruleset concluded about the object in
    /// scope, as `read` asks.
    fn rule(&mut self, rule: &str, read: RuleRead) -> Leaf {
        let _ = read;
        Leaf::unreadable(message!(
            "the outcomes of rule `{rule}` are not available here",
            rule
        ))
    }

    /// The members `over` reaches from the object in scope that `filter`
    /// selects, each with `value` evaluated with it in scope (none for a
    /// count), the subexpression's path `path`.
    ///
    /// # Errors
    ///
    /// Why the members cannot be listed: a path the source cannot answer.
    fn members(
        &mut self,
        over: &AggregateSource,
        filter: Option<&Selector>,
        value: Option<&Expression>,
        path: &str,
    ) -> Result<Vec<Member>, String> {
        let _ = (over, filter, value, path);
        Err("aggregates cannot be listed here".into())
    }

    /// [`Self::members`] for an aggregate that a member whose value cannot
    /// be read leaves unreadable as a whole (a sum, a minimum, a maximum, a
    /// mean): a context may stop listing after the first such member, which
    /// decides the aggregate as listing every member would. By default
    /// every member is listed.
    ///
    /// # Errors
    ///
    /// As [`Self::members`].
    fn members_until_unreadable(
        &mut self,
        over: &AggregateSource,
        filter: Option<&Selector>,
        value: Option<&Expression>,
        path: &str,
    ) -> Result<Vec<Member>, String> {
        self.members(over, filter, value, path)
    }

    /// The members `over` reaches from the object in scope that `filter`
    /// selects, for an `argmin` or `argmax`: each with `by` and `value`
    /// evaluated with it in scope, at the paths given beside them.
    ///
    /// # Errors
    ///
    /// Why the members cannot be listed: a path the source cannot answer.
    fn ranked_members(
        &mut self,
        over: &AggregateSource,
        filter: Option<&Selector>,
        by: (&Expression, &str),
        value: (&Expression, &str),
    ) -> Result<Vec<Ranked>, String> {
        let _ = (over, filter, by, value);
        Err("`argmin` and `argmax` cannot list members here".into())
    }

    /// The members of the listing [`Self::ranked_members`] last answered
    /// that an `argmin` or `argmax` chose, by their index in it: a context
    /// relates them to a finding, and takes over why their values were
    /// not evaluated. Called for every evaluation, with none chosen where
    /// the result is `null` or not evaluated.
    fn chosen(&mut self, chosen: &[usize]) {
        let _ = chosen;
    }

    /// The members `over` reaches from the object in scope that `filter`
    /// selects, for a `pairs`: each with `by` evaluated with it in scope,
    /// at the path given beside it. The listing is kept for
    /// [`Self::pair_value`] and [`Self::chosen`].
    ///
    /// # Errors
    ///
    /// Why the members cannot be listed: a path the source cannot answer.
    fn sequenced_members(
        &mut self,
        over: &AggregateSource,
        filter: Option<&Selector>,
        by: (&Expression, &str),
    ) -> Result<Vec<Sequenced>, String> {
        let _ = (over, filter, by);
        Err("`pairs` cannot list members here".into())
    }

    /// `value` (at the path given beside it) of the pair of members
    /// `earlier` and `later` of the listing [`Self::sequenced_members`]
    /// last answered, by their index in it: evaluated with `later` in
    /// scope, its `previous` reading `earlier` and its `next` `later`.
    fn pair_value(&mut self, earlier: usize, later: usize, value: (&Expression, &str)) -> PairRead {
        let _ = (earlier, later);
        (
            Err(NotEvaluated {
                path: value.1.to_owned(),
                label: value.0.label().cloned(),
                reason: Reason::Unreadable("pairs cannot be read here".into()),
            }),
            Vec::new(),
        )
    }

    /// `operand` (at the path given beside it) with the earlier
    /// (`previous`) or the later member of the pair in scope: answered only
    /// within [`Self::pair_value`].
    fn neighbour(&mut self, previous: bool, operand: (&Expression, &str)) -> PairRead {
        let _ = operand.0;
        (
            Err(NotEvaluated {
                path: operand.1.to_owned(),
                label: None,
                reason: Reason::Unreadable(message!(
                    "`{previous}` is read only within the value of a `pairs`",
                    previous = if previous { "previous" } else { "next" }
                )),
            }),
            Vec::new(),
        )
    }

    /// The types the compiled ruleset declares, which type a sum over no
    /// member as the compiler did; none outside a run.
    fn declared_types(&self) -> Option<&super::DeclaredTypes> {
        None
    }

    /// The evidence of the listing [`Self::members`] last answered beyond
    /// its members' own: the measurement a measured member list comes
    /// from, cited even when it lists none.
    fn listing_evidence(&mut self) -> Vec<axioval_ir::Evidence> {
        Vec::new()
    }
}

/// A comparison of two numbers within an expression.
#[derive(Clone, Debug, PartialEq)]
pub struct Held {
    /// Where in the expression, such as `requirement.and[1]`.
    pub path: String,
    /// Whether it held; `None` where that is undecided.
    pub held: Option<bool>,
    /// What it compared.
    pub comparison: Comparison,
}

/// An expression's value for one object, and every leaf it read.
#[derive(Clone, Debug, PartialEq)]
pub struct Evaluation {
    /// The value, or the subexpression that is not evaluated.
    pub outcome: Result<Value, NotEvaluated>,
    /// The leaves read, in order, with their evidence.
    pub reads: Vec<Read>,
    /// The value of every labelled subexpression evaluated, by label: the
    /// first, where a label repeats.
    pub labelled: BTreeMap<String, Value>,
    /// Every subexpression evaluated, operands before the node they feed.
    pub trace: Vec<ExplanationEntry>,
    /// Every comparison of two numbers that did not hold, and with
    /// [`evaluate_compared`] those that did.
    pub compared: Vec<Held>,
}

impl Evaluation {
    /// The explanation of a verdict decided at `deciding` (the path of the
    /// subexpression that failed or was not evaluated): every step on its
    /// path from the root and below it, then the other steps in evaluation
    /// order while [`MAX_EXPLANATION_ENTRIES`] allows.
    #[must_use]
    pub fn explain(&self, deciding: &str) -> Explanation {
        let on_path = |path: &str| {
            let within = |outer: &str, inner: &str| {
                inner == outer
                    || inner
                        .strip_prefix(outer)
                        .is_some_and(|rest| rest.starts_with(['.', '[']))
            };
            within(path, deciding) || within(deciding, path)
        };
        let deciding_steps = self.trace.iter().filter(|step| on_path(&step.path)).count();
        let mut room = MAX_EXPLANATION_ENTRIES.saturating_sub(deciding_steps);
        let mut truncated = false;
        let steps = self
            .trace
            .iter()
            .filter_map(|step| {
                let deciding = on_path(&step.path);
                if !deciding {
                    if room == 0 {
                        truncated = true;
                        return None;
                    }
                    room -= 1;
                }
                Some(ExplanationEntry {
                    wording: None,
                    deciding,
                    ..step.clone()
                })
            })
            .collect();
        Explanation {
            entries: steps,
            truncated,
        }
    }
}

/// Evaluates `expression`, whose path is `root` (`requirement`).
pub fn evaluate(
    expression: &Expression,
    root: &str,
    context: &mut dyn ExpressionContext,
) -> Evaluation {
    evaluate_with(expression, root, context, (true, false))
}

/// [`evaluate`] without the explanation: the same value and reads, an
/// empty [`Evaluation::trace`]. For a caller that never explains a verdict
/// from the trace, such as a template reading its values, so no step is
/// rendered as text.
pub fn evaluate_untraced(
    expression: &Expression,
    root: &str,
    context: &mut dyn ExpressionContext,
) -> Evaluation {
    evaluate_with(expression, root, context, (false, false))
}

/// [`evaluate`], [`Evaluation::compared`] holding every comparison made and
/// not only those that did not hold: for a caller explaining why something
/// is true.
pub fn evaluate_compared(
    expression: &Expression,
    root: &str,
    context: &mut dyn ExpressionContext,
) -> Evaluation {
    evaluate_with(expression, root, context, (true, true))
}

fn evaluate_with(
    expression: &Expression,
    root: &str,
    context: &mut dyn ExpressionContext,
    (traced, every): (bool, bool),
) -> Evaluation {
    let mut evaluator = Evaluator {
        context,
        reads: Vec::new(),
        labelled: BTreeMap::new(),
        trace: Vec::new(),
        compared: Vec::new(),
        traced,
        every,
    };
    let outcome = evaluator.eval(expression, root);
    Evaluation {
        outcome,
        reads: evaluator.reads,
        labelled: evaluator.labelled,
        trace: evaluator.trace,
        compared: evaluator.compared,
    }
}

type Outcome = Result<Value, NotEvaluated>;

struct Evaluator<'c> {
    context: &'c mut dyn ExpressionContext,
    reads: Vec<Read>,
    labelled: BTreeMap<String, Value>,
    trace: Vec<ExplanationEntry>,
    compared: Vec<Held>,
    /// Whether each step is recorded in `trace`.
    traced: bool,
    /// Whether a comparison that holds is kept, too.
    every: bool,
}

/// `parts` joined into one string allocated at its exact length. The
/// evaluator builds a path for every node it evaluates, so it skips the
/// formatting machinery, which grows a string piece by piece (#363).
fn joined(parts: &[&str]) -> String {
    let mut text = String::with_capacity(parts.iter().map(|part| part.len()).sum());
    for part in parts {
        text.push_str(part);
    }
    text
}

/// `index` in decimal, written into `buffer`.
fn decimal(mut index: usize, buffer: &mut [u8; 20]) -> &str {
    let mut start = buffer.len();
    loop {
        start -= 1;
        // A digit, below ten.
        #[allow(clippy::cast_possible_truncation)]
        let digit = (index % 10) as u8;
        buffer[start] = b'0' + digit;
        index /= 10;
        if index == 0 {
            break;
        }
    }
    std::str::from_utf8(&buffer[start..]).unwrap_or_default()
}

fn fail(expression: &Expression, path: &str, reason: Reason) -> NotEvaluated {
    NotEvaluated {
        path: path.to_owned(),
        label: expression.label().cloned(),
        reason,
    }
}

pub(super) fn interval_reason(failure: IntervalFailure) -> Reason {
    match failure {
        IntervalFailure::ZeroDivisor => Reason::ZeroDivisor,
        IntervalFailure::Overflow => Reason::Overflow,
        IntervalFailure::Domain => Reason::Domain,
        IntervalFailure::LogarithmNotPositive => Reason::LogarithmNotPositive,
        IntervalFailure::NegativeBase => Reason::NegativeBase,
    }
}

/// A truth in a truth's place: true, false, `null` (`None`: a value is
/// stated absent, so the truth is unknown), or not evaluated.
type Truth = Result<Option<bool>, NotEvaluated>;

impl Evaluator<'_> {
    fn eval(&mut self, expression: &Expression, path: &str) -> Outcome {
        let outcome = if self.context.spend() {
            self.eval_node(expression, path)
        } else {
            Err(fail(expression, path, Reason::BudgetExhausted))
        };
        if let (Some(label), Ok(value)) = (expression.label(), &outcome) {
            self.labelled
                .entry(label.text().to_owned())
                .or_insert_with(|| value.clone());
        }
        if !self.traced {
            return outcome;
        }
        let (value, not_evaluated) = match (&outcome, expression) {
            // A value restated in a unit is shown in it.
            (Ok(Value::Number { value, .. }), Expression::InUnit { unit, .. }) => {
                (Some(restated(*value, unit)), None)
            }
            (Ok(value), _) => (Some(value.to_string()), None),
            (Err(why), _) => (None, Some(why.reason.to_string())),
        };
        self.trace.push(ExplanationEntry {
            wording: None,
            path: path.to_owned(),
            kind: expression.kind().to_owned(),
            label: expression.label().cloned(),
            value,
            not_evaluated,
            deciding: false,
            members: None,
        });
        outcome
    }

    /// Keeps the comparison at `path` where it did not hold: what a finding
    /// it decides carries.
    fn note(
        &mut self,
        path: &str,
        held: Option<bool>,
        comparison: impl FnOnce() -> Option<Comparison>,
    ) {
        if self.traced
            && (self.every || held != Some(true))
            && let Some(comparison) = comparison()
        {
            self.compared.push(Held {
                path: path.to_owned(),
                held,
                comparison,
            });
        }
    }

    #[allow(clippy::too_many_lines)]
    fn eval_node(&mut self, expression: &Expression, path: &str) -> Outcome {
        let kind = expression.kind();
        let child = |field: &str| joined(&[path, ".", kind, ".", field]);
        let item =
            |index: usize| joined(&[path, ".", kind, "[", decimal(index, &mut [0; 20]), "]"]);
        let here = |reason: Reason| fail(expression, path, reason);
        match expression {
            Expression::Literal { value, .. } => {
                Value::from_literal(value).map_err(|why| here(Reason::Mismatch(why)))
            }
            Expression::Null { .. } => Ok(Value::Null),
            Expression::Property {
                property_set,
                property,
                of,
                ..
            } => {
                let leaf = match of {
                    Some(PropertyScope::Subject) => self
                        .context
                        .subject_property(property_set.as_deref(), property),
                    None => self.context.property(property_set.as_deref(), property),
                };
                self.read(
                    expression,
                    path,
                    Source::Property {
                        set: property_set.clone(),
                        name: property.clone(),
                    },
                    leaf,
                )
            }
            Expression::Parameter { name, .. } => {
                let leaf = self.context.parameter(name);
                self.read(expression, path, Source::Parameter(name.clone()), leaf)
            }
            Expression::Derived { name, .. } => {
                let leaf = self.context.derived(name);
                self.read(expression, path, Source::Derived(name.clone()), leaf)
            }
            Expression::Lookup {
                table,
                keys,
                steps,
                column,
                ..
            } => {
                let mut values = BTreeMap::new();
                for (key, operand) in keys {
                    let value = self.eval(operand, &joined(&[path, ".lookup.keys[", key, "]"]))?;
                    values.insert(key.clone(), value);
                }
                let leaf = self.context.lookup(table, &values, steps, column);
                self.read(
                    expression,
                    path,
                    Source::Lookup {
                        table: table.clone(),
                        column: column.clone(),
                    },
                    leaf,
                )
            }
            Expression::Interpolate {
                table,
                key_column,
                key,
                column,
                clamp,
                ..
            } => {
                let key = self.eval(key, &child("key"))?;
                if key == Value::Null {
                    return Ok(Value::Null);
                }
                let axes = [super::table::Axis {
                    column: key_column,
                    key: &key,
                    interpolate: true,
                }];
                self.read_table(expression, path, table, &axes, column, *clamp)
            }
            Expression::Lookup2 {
                table,
                row_key_column,
                row_key,
                column_key_column,
                column_key,
                column,
                interpolate_row,
                interpolate_column,
                clamp,
                ..
            } => {
                let row_key = self.eval(row_key, &child("rowKey"));
                let column_key = self.eval(column_key, &child("columnKey"));
                let (row_key, column_key) = match (row_key, column_key) {
                    (Ok(Value::Null), _) | (_, Ok(Value::Null)) => return Ok(Value::Null),
                    (row_key, column_key) => (row_key?, column_key?),
                };
                let axes = [
                    super::table::Axis {
                        column: row_key_column,
                        key: &row_key,
                        interpolate: *interpolate_row,
                    },
                    super::table::Axis {
                        column: column_key_column,
                        key: &column_key,
                        interpolate: *interpolate_column,
                    },
                ];
                self.read_table(expression, path, table, &axes, column, *clamp)
            }
            Expression::Catalogue {
                catalogue,
                key,
                column,
                at,
                ..
            } => {
                let key = match self.eval(key, &child("key"))? {
                    // No key is stated, so no entry is named.
                    Value::Null => return Ok(Value::Null),
                    Value::Text(key) | Value::Enum(key) => key,
                    other => {
                        return Err(here(Reason::Mismatch(message!(
                            "a catalogue key is text, not {kind}",
                            kind = other.kind()
                        ))));
                    }
                };
                let (leaf, at) = match at {
                    None => (self.context.catalogue(catalogue, &key, column), None),
                    Some(at) => match self.eval(at, &child("at"))? {
                        // No position is stated, so no range is named.
                        Value::Null => return Ok(Value::Null),
                        position @ Value::Number { .. } => (
                            self.context
                                .catalogue_at(catalogue, &key, &position, column),
                            Some(position.to_string()),
                        ),
                        other => {
                            return Err(here(Reason::Mismatch(message!(
                                "a catalogue's position is a number, not {kind}",
                                kind = other.kind()
                            ))));
                        }
                    },
                };
                self.read(
                    expression,
                    path,
                    Source::Catalogue {
                        catalogue: catalogue.clone(),
                        key,
                        column: column.clone(),
                        at,
                    },
                    leaf,
                )
            }
            Expression::Zone {
                zone,
                stands_in,
                value,
                ..
            } => {
                let named = match (zone, stands_in) {
                    (Some(zone), None) => ZoneNamed::Id(zone),
                    (None, Some(kind)) => ZoneNamed::StandsIn(kind),
                    _ => {
                        return Err(here(Reason::Unreadable(
                            "a zone is named by exactly one of `zone` and `standsIn`".into(),
                        )));
                    }
                };
                let (id, leaf) = match self.context.zone(&named, value.as_deref()) {
                    Ok(read) => read,
                    Err(why) => (String::new(), Leaf::unreadable(why)),
                };
                self.read(
                    expression,
                    path,
                    Source::Zone {
                        zone: id,
                        value: value.clone(),
                    },
                    leaf,
                )
            }
            Expression::Not { operand, .. } => {
                let truth = self.truth(operand, &child("operand"))?;
                Ok(truth_value(truth.map(|truth| !truth)))
            }
            Expression::And { operands, .. } => {
                self.junction(operands, &item, false).map(truth_value)
            }
            Expression::Or { operands, .. } => {
                self.junction(operands, &item, true).map(truth_value)
            }
            Expression::Implies {
                antecedent,
                consequent,
                ..
            } => {
                let antecedent = self.truth(antecedent, &child("antecedent"));
                if antecedent == Ok(Some(false)) {
                    return Ok(Value::Boolean(true));
                }
                let consequent = self.truth(consequent, &child("consequent"));
                // `not antecedent or consequent`, Kleene's way.
                let negated = antecedent.map(|truth| truth.map(|truth| !truth));
                kleene(&[negated, consequent], true).map(truth_value)
            }
            Expression::Xor { left, right, .. } => {
                let left = self.truth(left, &child("left"))?;
                let right = self.truth(right, &child("right"))?;
                Ok(truth_value(
                    left.zip(right).map(|(left, right)| left != right),
                ))
            }
            Expression::Compare {
                operator,
                left,
                right,
                case_sensitive,
                ..
            } => {
                let read = (left.as_ref(), right.as_ref());
                let left = self.eval(left, &child("left"));
                let right = self.eval(right, &child("right"));
                let (left, right) = (left?, right?);
                let held = compare(*operator, &left, &right, *case_sensitive);
                self.note(path, held.as_ref().ok().copied().flatten(), || {
                    compared::compare(*operator, (read.0, &left), (read.1, &right))
                });
                held.map(truth_value).map_err(here)
            }
            Expression::Between {
                operand,
                low,
                high,
                low_inclusive,
                high_inclusive,
                ..
            } => {
                let read = (operand.as_ref(), low.as_ref(), high.as_ref());
                let value = self.eval(operand, &child("operand"));
                let low = self.eval(low, &child("low"));
                let high = self.eval(high, &child("high"));
                let (value, low, high) = (value?, low?, high?);
                let above = if *low_inclusive {
                    ExpressionComparison::GreaterThanOrEquals
                } else {
                    ExpressionComparison::GreaterThan
                };
                let below = if *high_inclusive {
                    ExpressionComparison::LessThanOrEquals
                } else {
                    ExpressionComparison::LessThan
                };
                let above = compare(above, &value, &low, true).map_err(here);
                let below = compare(below, &value, &high, true).map_err(here);
                let held = kleene(&[above, below], false);
                self.note(path, held.as_ref().ok().copied().flatten(), || {
                    compared::between(
                        (read.0, &value),
                        ((read.1, &low), *low_inclusive),
                        ((read.2, &high), *high_inclusive),
                    )
                });
                held.map(truth_value)
            }
            Expression::OneOf {
                operand,
                values,
                case_sensitive,
                ..
            }
            | Expression::NoneOf {
                operand,
                values,
                case_sensitive,
                ..
            } => {
                // `noneOf` is `not oneOf`, so the two always agree: a
                // `null` operand is `null` for both.
                let none = matches!(expression, Expression::NoneOf { .. });
                let value = self.eval(operand, &child("operand"))?;
                let mut truths = Vec::new();
                for (index, candidate) in values.iter().enumerate() {
                    let candidate = self.eval(
                        candidate,
                        &joined(&[
                            path,
                            ".",
                            kind,
                            ".values[",
                            decimal(index, &mut [0; 20]),
                            "]",
                        ]),
                    )?;
                    truths.push(
                        compare(
                            ExpressionComparison::Equals,
                            &value,
                            &candidate,
                            *case_sensitive,
                        )
                        .map_err(here),
                    );
                }
                let found = kleene(&truths, true)?;
                Ok(truth_value(if none {
                    found.map(|found| !found)
                } else {
                    found
                }))
            }
            Expression::IsDefined { operand, .. } => Ok(Value::Boolean(
                self.eval(operand, &child("operand"))? != Value::Null,
            )),
            Expression::IsUndefined { operand, .. } => Ok(Value::Boolean(
                self.eval(operand, &child("operand"))? == Value::Null,
            )),
            Expression::If {
                branches,
                otherwise,
                ..
            } => self.choose(branches, 0, otherwise, path),
            Expression::Coalesce { operands, .. } => {
                for (index, operand) in operands.iter().enumerate() {
                    let value = self.eval(operand, &item(index))?;
                    if value != Value::Null {
                        return Ok(value);
                    }
                }
                Ok(Value::Null)
            }
            Expression::Add { left, right, .. }
            | Expression::Subtract { left, right, .. }
            | Expression::Multiply { left, right, .. }
            | Expression::Divide { left, right, .. } => {
                let left = self.eval(left, &child("left"));
                let right = self.eval(right, &child("right"));
                let (left, right) = match (left, right) {
                    (Ok(Value::Null), _) | (_, Ok(Value::Null)) => return Ok(Value::Null),
                    (left, right) => (left?, right?),
                };
                arithmetic(expression, &left, &right).map_err(here)
            }
            Expression::Min { operands, .. } | Expression::Max { operands, .. } => {
                let least = matches!(expression, Expression::Min { .. });
                let mut values = Vec::new();
                for (index, operand) in operands.iter().enumerate() {
                    values.push(self.eval(operand, &item(index)));
                }
                if values.iter().any(|value| value == &Ok(Value::Null)) {
                    return Ok(Value::Null);
                }
                let mismatched = |why| here(Reason::Mismatch(why));
                let mut result: Option<(Interval, Unit)> = None;
                for value in values {
                    let (value, unit) = number(&value?).map_err(here)?;
                    result = Some(match result {
                        None => (value, unit),
                        Some((_, ref own)) if *own != unit => {
                            return Err(here(Reason::Mismatch(message!(
                                "`{kind}` compares {own} and {unit}, which differ",
                                kind,
                                own,
                                unit
                            ))));
                        }
                        Some((current, own)) => {
                            let next = if least {
                                current.min(value)
                            } else {
                                current.max(value)
                            };
                            let rounding = off(current, &own).max(off(value, &unit));
                            (
                                next,
                                stated_among(
                                    own.compared(&unit).map_err(mismatched)?,
                                    [&own, &unit],
                                    rounding,
                                ),
                            )
                        }
                    });
                }
                let (value, unit) = result.ok_or_else(|| here(Reason::Domain))?;
                Ok(Value::Number { value, unit })
            }
            Expression::Round { operand, step, .. } => {
                let value = self.eval(operand, &child("operand"));
                let step = self.eval(step, &child("step"));
                let (value, step) = match (value, step) {
                    (Ok(Value::Null), _) | (_, Ok(Value::Null)) => return Ok(Value::Null),
                    (value, step) => (value?, step?),
                };
                let (value, unit) = number(&value).map_err(here)?;
                let (step, step_unit) = number(&step).map_err(here)?;
                if unit != step_unit {
                    return Err(here(Reason::Mismatch(message!(
                        "it rounds {unit} to a step of {step_unit}, which differ",
                        unit,
                        step_unit
                    ))));
                }
                rounded(&unit, &step_unit).map_err(here)?;
                let value = value
                    .round_to(step)
                    .map_err(|failure| here(interval_reason(failure)))?;
                Ok(Value::Number { value, unit })
            }
            Expression::Floor { operand, step, .. } | Expression::Ceil { operand, step, .. } => {
                let upward = matches!(expression, Expression::Ceil { .. });
                let value = self.eval(operand, &child("operand"));
                let Some(step) = step else {
                    let value = value?;
                    if value == Value::Null {
                        return Ok(Value::Null);
                    }
                    let (value, unit) = number(&value).map_err(here)?;
                    rounded(&unit, &unit).map_err(here)?;
                    let value = settled(value, &unit, Interval::point(1.0));
                    let value = if upward { value.ceil() } else { value.floor() };
                    return Ok(Value::Number { value, unit });
                };
                let step = self.eval(step, &child("step"));
                let (value, step) = match (value, step) {
                    (Ok(Value::Null), _) | (_, Ok(Value::Null)) => return Ok(Value::Null),
                    (value, step) => (value?, step?),
                };
                let (value, unit) = number(&value).map_err(here)?;
                let (step, step_unit) = number(&step).map_err(here)?;
                if unit != step_unit {
                    let direction = if upward { "up" } else { "down" };
                    return Err(here(Reason::Mismatch(message!(
                        "it rounds {unit} {direction} to a step of {step_unit}, which differ",
                        unit,
                        direction,
                        step_unit
                    ))));
                }
                rounded(&unit, &step_unit).map_err(here)?;
                let value = settled(value, &unit, step);
                let value = if upward {
                    value.ceil_to(step)
                } else {
                    value.floor_to(step)
                }
                .map_err(|failure| here(interval_reason(failure)))?;
                Ok(Value::Number { value, unit })
            }
            Expression::Negate { operand, .. }
            | Expression::Abs { operand, .. }
            | Expression::Sqrt { operand, .. }
            | Expression::Exp { operand, .. }
            | Expression::Ln { operand, .. }
            | Expression::Log10 { operand, .. }
            | Expression::Sin { operand, .. }
            | Expression::Cos { operand, .. }
            | Expression::Tan { operand, .. }
            | Expression::ConvertSlope { operand, .. } => {
                let value = self.eval(operand, &child("operand"))?;
                if value == Value::Null {
                    return Ok(Value::Null);
                }
                let (value, unit) = number(&value).map_err(here)?;
                match expression {
                    Expression::Exp { .. } | Expression::Ln { .. } | Expression::Log10 { .. } => {
                        transcendental(expression, value, &unit)
                    }
                    _ => unary(expression, value, &unit),
                }
                .map_err(here)
            }
            Expression::InUnit { operand, unit, .. } => {
                let value = self.eval(operand, &child("operand"))?;
                if value == Value::Null {
                    return Ok(Value::Null);
                }
                let (value, own) = number(&value).map_err(here)?;
                let (_, target) = parse_unit(unit).map_err(|why| here(Reason::Mismatch(why)))?;
                if own != target {
                    return Err(here(Reason::Mismatch(message!(
                        "`inUnit` restates {own} in `{unit}`, which is {target}",
                        own,
                        unit,
                        target
                    ))));
                }
                Ok(Value::Number { value, unit: own })
            }
            Expression::Power { base, exponent, .. } => {
                let stated = super::types::literal_exponent(exponent);
                let base = self.eval(base, &child("base"));
                let exponent = self.eval(exponent, &child("exponent"));
                let (base, exponent) = match (base, exponent) {
                    (Ok(Value::Null), _) | (_, Ok(Value::Null)) => return Ok(Value::Null),
                    (base, exponent) => (base?, exponent?),
                };
                let (base, unit) = number(&base).map_err(here)?;
                let (exponent, exponent_unit) = number(&exponent).map_err(here)?;
                if !exponent_unit.is_plain() {
                    return Err(here(Reason::Mismatch(message!(
                        "an exponent is a plain number, not {exponent_unit}",
                        exponent_unit
                    ))));
                }
                let raised = unit
                    .raised(stated)
                    .map_err(|why| here(Reason::Mismatch(why)))?;
                let (base_off, exponent_off) = (off(base, &unit), off(exponent, &exponent_unit));
                let (value, rounding) = rounded_through(&|widening| {
                    let mut wide = widened(base, widening * base_off);
                    if base.lower >= 0.0 {
                        // No size measured is below zero.
                        wide.lower = wide.lower.max(0.0);
                    }
                    wide.power(widened(exponent, widening * exponent_off))
                })
                .map_err(here)?;
                Ok(Value::Number {
                    value,
                    unit: carried(raised.marked_with(&exponent_unit), rounding),
                })
            }
            Expression::Atan2 { y, x, .. } => {
                let y = self.eval(y, &child("y"));
                let x = self.eval(x, &child("x"));
                let (y, x) = match (y, x) {
                    (Ok(Value::Null), _) | (_, Ok(Value::Null)) => return Ok(Value::Null),
                    (y, x) => (y?, x?),
                };
                let (y, y_unit) = number(&y).map_err(here)?;
                let (x, x_unit) = number(&x).map_err(here)?;
                if y_unit != x_unit {
                    return Err(here(Reason::Mismatch(message!(
                        "`atan2` takes {y_unit} and {x_unit}, which differ",
                        y_unit,
                        x_unit
                    ))));
                }
                let value =
                    Interval::atan2(y, x).map_err(|failure| here(interval_reason(failure)))?;
                // A point at a distance moves the angle by at most the arc
                // sine of its own move over that; at the origin, anyhow.
                let least = |side: Interval| {
                    if side.lower <= 0.0 && side.upper >= 0.0 {
                        0.0
                    } else {
                        side.lower.abs().min(side.upper.abs())
                    }
                };
                let distance = least(y).hypot(least(x));
                let moved = off(y, &y_unit).hypot(off(x, &x_unit));
                let turned = if distance > moved {
                    (moved / distance).asin()
                } else {
                    std::f64::consts::PI
                };
                Ok(Value::Number {
                    value,
                    unit: carried(
                        Unit::RADIAN.marked_with(&y_unit).marked_with(&x_unit),
                        turned,
                    ),
                })
            }
            Expression::Aggregate {
                function,
                over,
                filter,
                value,
                ..
            } => {
                let value_path = joined(&[path, ".aggregate.value"]);
                // A numeric aggregate is unreadable at its first unreadable
                // member, so the members after it need not be read.
                let members = match function {
                    AggregateFunction::Sum
                    | AggregateFunction::Min
                    | AggregateFunction::Max
                    | AggregateFunction::Average => self.context.members_until_unreadable(
                        over,
                        filter.as_deref(),
                        value.as_deref(),
                        &value_path,
                    ),
                    _ => {
                        self.context
                            .members(over, filter.as_deref(), value.as_deref(), &value_path)
                    }
                };
                let mut evidence = self.context.listing_evidence();
                evidence.extend(
                    members
                        .iter()
                        .flatten()
                        .flat_map(|member| member.evidence.iter().cloned()),
                );
                let leaf = Leaf {
                    value: Ok(Value::Null),
                    evidence,
                };
                self.reads.push(Read {
                    path: path.to_owned(),
                    source: Source::Aggregate(*function),
                    leaf,
                });
                let members = members.map_err(|why| here(Reason::Unreadable(why)))?;
                // A sum over no member is zero of the unit its value is typed in.
                let declared = self.context.declared_types().cloned();
                let typed = || {
                    value.as_deref().and_then(|value| {
                        super::types::member_value_unit(over, value, declared.as_ref())
                    })
                };
                super::aggregate::aggregate(*function, &members, &typed).map_err(|why| match why {
                    super::aggregate::Failure::Member(inner) => inner,
                    super::aggregate::Failure::Here(reason) => here(reason),
                })
            }
            Expression::Argmin {
                over,
                filter,
                by,
                value,
                ..
            }
            | Expression::Argmax {
                over,
                filter,
                by,
                value,
                ..
            } => {
                let greatest = matches!(expression, Expression::Argmax { .. });
                let members = self.context.ranked_members(
                    over,
                    filter.as_deref(),
                    (by, &child("by")),
                    (value, &child("value")),
                );
                let mut evidence = self.context.listing_evidence();
                let outcome = members
                    .as_ref()
                    .map_err(|why| here(Reason::Unreadable(why.clone())))
                    .and_then(|members| {
                        super::extreme::extreme(greatest, members).map_err(|why| match why {
                            super::aggregate::Failure::Member(inner) => inner,
                            super::aggregate::Failure::Here(reason) => here(reason),
                        })
                    });
                let chosen = outcome
                    .as_ref()
                    .map(|(_, chosen)| chosen.clone())
                    .unwrap_or_default();
                self.context.chosen(&chosen);
                let members = members.unwrap_or_default();
                // Every member's rank decides which are chosen; only the
                // chosen ones' values are read.
                evidence.extend(
                    members
                        .iter()
                        .flat_map(|member| member.evidence.iter().cloned()),
                );
                evidence.extend(
                    chosen
                        .iter()
                        .flat_map(|index| members[*index].value_evidence.iter().cloned()),
                );
                let outcome = outcome.map(|(value, _)| value);
                self.reads.push(Read {
                    path: path.to_owned(),
                    source: Source::Extreme {
                        greatest,
                        chosen: chosen
                            .iter()
                            .map(|index| members[*index].name.clone())
                            .collect(),
                    },
                    leaf: Leaf {
                        value: outcome.clone().map_err(|why| why.reason.to_string()),
                        evidence,
                    },
                });
                outcome
            }
            Expression::Pairs {
                function,
                over,
                filter,
                by,
                value,
                ..
            } => {
                let listed =
                    self.context
                        .sequenced_members(over, filter.as_deref(), (by, &child("by")));
                let mut evidence = self.context.listing_evidence();
                evidence.extend(
                    listed
                        .iter()
                        .flatten()
                        .flat_map(|member| member.evidence.iter().cloned()),
                );
                let value_path = child("value");
                // A sum over no pair is zero of the unit its value is typed in.
                let declared = self.context.declared_types().cloned();
                let typed = || {
                    value.as_deref().and_then(|value| {
                        super::types::member_value_unit(over, value, declared.as_ref())
                    })
                };
                let outcome = match &listed {
                    Err(why) => Err(super::aggregate::Failure::Here(Reason::Unreadable(
                        why.clone(),
                    ))),
                    Ok(members) => super::sequence::pairs(members).and_then(|pairs| {
                        super::sequence::over_pairs(
                            *function,
                            (members, pairs),
                            &mut |earlier, later| match value.as_deref() {
                                None => (Ok(Value::Null), Vec::new()),
                                Some(value) => {
                                    self.context
                                        .pair_value(earlier, later, (value, &value_path))
                                }
                            },
                            (&typed, &here),
                            &mut evidence,
                        )
                    }),
                };
                let (outcome, chosen) = match outcome {
                    Ok((value, chosen)) => (Ok(value), chosen),
                    Err(super::aggregate::Failure::Member(inner)) => (Err(inner), Vec::new()),
                    Err(super::aggregate::Failure::Here(reason)) => (Err(here(reason)), Vec::new()),
                };
                let members = listed.unwrap_or_default();
                let mut related: Vec<usize> = chosen
                    .iter()
                    .flat_map(|(earlier, later)| [*earlier, *later])
                    .collect();
                related.sort_unstable();
                related.dedup();
                self.context.chosen(&related);
                self.reads.push(Read {
                    path: path.to_owned(),
                    source: Source::Pairs {
                        function: *function,
                        chosen: chosen
                            .iter()
                            .map(|(earlier, later)| {
                                message!(
                                    "{earlier} → {later}",
                                    earlier = members[*earlier].name,
                                    later = members[*later].name
                                )
                            })
                            .collect(),
                    },
                    leaf: Leaf {
                        value: outcome.clone().map_err(|why| why.reason.to_string()),
                        evidence,
                    },
                });
                outcome
            }
            Expression::Previous { operand, .. } | Expression::Next { operand, .. } => {
                let previous = matches!(expression, Expression::Previous { .. });
                let (outcome, evidence) = self
                    .context
                    .neighbour(previous, (operand, &child("operand")));
                self.reads.push(Read {
                    path: path.to_owned(),
                    source: Source::Neighbour { previous },
                    leaf: Leaf {
                        value: outcome.clone().map_err(|why| why.reason.to_string()),
                        evidence,
                    },
                });
                outcome
            }
            Expression::RuleOutcome { rule, .. }
            | Expression::Selected { rule, .. }
            | Expression::FindingCount { rule, .. }
            | Expression::Deviation { rule, .. } => {
                let read = match expression {
                    Expression::RuleOutcome { .. } => RuleRead::Outcome,
                    Expression::Selected { .. } => RuleRead::Selected,
                    Expression::FindingCount { .. } => RuleRead::FindingCount,
                    _ => RuleRead::Deviation,
                };
                let leaf = self.context.rule(rule, read);
                self.read(
                    expression,
                    path,
                    Source::Rule {
                        rule: rule.clone(),
                        read,
                    },
                    leaf,
                )
            }
            Expression::Concat { operands, .. } => {
                let mut text = String::new();
                let mut null = false;
                for (index, operand) in operands.iter().enumerate() {
                    match self.eval(operand, &item(index))? {
                        Value::Null => null = true,
                        Value::Text(part) | Value::Enum(part) => text.push_str(&part),
                        other => {
                            return Err(here(Reason::Mismatch(message!(
                                "`concat` joins text, not {kind}",
                                kind = other.kind()
                            ))));
                        }
                    }
                }
                Ok(if null { Value::Null } else { Value::Text(text) })
            }
            Expression::Length { operand, .. }
            | Expression::Lower { operand, .. }
            | Expression::Upper { operand, .. }
            | Expression::Trim { operand, .. } => {
                let Some(text) = self.operand_text(operand, &child("operand"), kind, &here)? else {
                    return Ok(Value::Null);
                };
                Ok(match expression {
                    Expression::Length { .. } => {
                        Value::integer(i64::try_from(text.chars().count()).unwrap_or(i64::MAX))
                    }
                    Expression::Lower { .. } => Value::Text(text.to_lowercase()),
                    Expression::Upper { .. } => Value::Text(text.to_uppercase()),
                    _ => Value::Text(text.trim().to_owned()),
                })
            }
            Expression::Extract {
                operand,
                pattern,
                case_sensitive,
                ..
            } => {
                let Some(text) = self.operand_text(operand, &child("operand"), kind, &here)? else {
                    return Ok(Value::Null);
                };
                let regex = crate::comparison::extraction(pattern, *case_sensitive)
                    .map_err(|why| here(Reason::InvalidPattern(why.to_string())))?;
                Ok(regex
                    .captures(&text)
                    .and_then(|captures| captures.get(1))
                    .map_or(Value::Null, |part| Value::Text(part.as_str().to_owned())))
            }
            Expression::DaysBetween { from, to, .. } => {
                let from = self.eval(from, &child("from"));
                let to = self.eval(to, &child("to"));
                let (from, to) = match (from, to) {
                    (Ok(Value::Null), _) | (_, Ok(Value::Null)) => return Ok(Value::Null),
                    (from, to) => (from?, to?),
                };
                days_between(&from, &to).map(Value::integer).map_err(here)
            }
            Expression::AddMonths {
                operand, months, ..
            } => {
                let date = self.eval(operand, &child("operand"));
                let months = self.eval(months, &child("months"));
                let (date, months) = match (date, months) {
                    (Ok(Value::Null), _) | (_, Ok(Value::Null)) => return Ok(Value::Null),
                    (date, months) => (date?, months?),
                };
                add_months(&date, &months).map_err(here)
            }
            Expression::ToNumber {
                operand,
                decimal_separator,
                ..
            } => {
                let Some(text) = self.operand_text(operand, &child("operand"), kind, &here)? else {
                    return Ok(Value::Null);
                };
                crate::comparison::stated_number(&text, *decimal_separator)
                    .map(Value::number)
                    .ok_or_else(|| here(Reason::NoNumber(text)))
            }
        }
    }

    /// The text `operand` states, `None` where it states no value.
    fn operand_text(
        &mut self,
        operand: &Expression,
        path: &str,
        kind: &str,
        here: &dyn Fn(Reason) -> NotEvaluated,
    ) -> Result<Option<String>, NotEvaluated> {
        match self.eval(operand, path)? {
            Value::Null => Ok(None),
            Value::Text(text) | Value::Enum(text) => Ok(Some(text)),
            other => Err(here(Reason::Mismatch(message!(
                "`{kind}` takes text, not {kind_2}",
                kind,
                kind_2 = other.kind()
            )))),
        }
    }

    fn read(&mut self, expression: &Expression, path: &str, source: Source, leaf: Leaf) -> Outcome {
        let outcome = leaf
            .value
            .clone()
            .map_err(|why| fail(expression, path, Reason::Unreadable(why)));
        self.reads.push(Read {
            path: path.to_owned(),
            source,
            leaf,
        });
        outcome
    }

    /// The `column` cell of the table parameter `table` at `axes`, read
    /// as a lookup is: an unreadable table or grid point is a read that
    /// failed, and a key or cell of the wrong kind or unit a mismatch.
    fn read_table(
        &mut self,
        expression: &Expression,
        path: &str,
        table: &str,
        axes: &[super::table::Axis<'_>],
        column: &str,
        clamp: bool,
    ) -> Outcome {
        let mut mismatch = None;
        let leaf = self
            .context
            .table(
                table,
                &mut |rows| match super::table::read(rows, table, axes, column, clamp) {
                    Ok(value) => Leaf::stated(value),
                    Err(Reason::Unreadable(why)) => Leaf::unreadable(why),
                    Err(other) => {
                        let leaf = Leaf::unreadable(other.to_string());
                        mismatch = Some(other);
                        leaf
                    }
                },
            );
        let source = Source::Lookup {
            table: table.to_owned(),
            column: column.to_owned(),
        };
        let outcome = self.read(expression, path, source, leaf);
        match mismatch {
            Some(reason) => Err(fail(expression, path, reason)),
            None => outcome,
        }
    }

    /// The truth of `operand`; `null` stays `null` (`None`).
    fn truth(&mut self, operand: &Expression, path: &str) -> Truth {
        match self.eval(operand, path)? {
            Value::Boolean(value) => Ok(Some(value)),
            Value::Null => Ok(None),
            other => Err(fail(
                operand,
                path,
                Reason::Mismatch(message!(
                    "a truth is needed, not {kind}",
                    kind = other.kind()
                )),
            )),
        }
    }

    /// `and` (`decisive` false) or `or` (`decisive` true), Kleene's way: a
    /// decisive operand decides and ends the evaluation; otherwise the
    /// first operand not evaluated, then any `null`.
    fn junction(
        &mut self,
        operands: &[Expression],
        item: &dyn Fn(usize) -> String,
        decisive: bool,
    ) -> Truth {
        let mut undecided = None;
        let mut null = false;
        for (index, operand) in operands.iter().enumerate() {
            match self.truth(operand, &item(index)) {
                Ok(Some(truth)) if truth == decisive => return Ok(Some(decisive)),
                Ok(Some(_)) => {}
                Ok(None) => null = true,
                Err(why) => {
                    undecided.get_or_insert(why);
                }
            }
        }
        match undecided {
            Some(why) => Err(why),
            None => Ok((!null).then_some(!decisive)),
        }
    }

    /// The value of the first branch from `from` whose condition holds. A
    /// condition that is `null` or not evaluated still decides when the
    /// branch it would take and the rest agree on one value; otherwise a
    /// `null` condition gives `null` and one not evaluated is not evaluated.
    fn choose(
        &mut self,
        branches: &[Branch],
        from: usize,
        otherwise: &Expression,
        path: &str,
    ) -> Outcome {
        let Some(branch) = branches.get(from) else {
            return self.eval(otherwise, &joined(&[path, ".if.else"]));
        };
        let index = decimal(from, &mut [0; 20]).to_owned();
        let when = joined(&[path, ".if.branches[", &index, "].when"]);
        let then = joined(&[path, ".if.branches[", &index, "].then"]);
        match self.truth(&branch.when, &when) {
            Ok(Some(true)) => self.eval(&branch.then, &then),
            Ok(Some(false)) => self.choose(branches, from + 1, otherwise, path),
            Ok(None) => {
                let taken = self.eval(&branch.then, &then);
                let rest = self.choose(branches, from + 1, otherwise, path);
                match (taken, rest) {
                    (Ok(taken), Ok(rest)) if taken == rest => Ok(taken),
                    (Err(why), _) | (_, Err(why)) => Err(why),
                    _ => Ok(Value::Null),
                }
            }
            Err(why) => {
                let taken = self.eval(&branch.then, &then);
                let rest = self.choose(branches, from + 1, otherwise, path);
                match (taken, rest) {
                    (Ok(taken), Ok(rest)) if taken == rest => Ok(taken),
                    _ => Err(NotEvaluated {
                        path: path.to_owned(),
                        label: None,
                        reason: Reason::UndecidedCondition(Box::new(why)),
                    }),
                }
            }
        }
    }
}

/// Kleene's `and` (`decisive` false) or `or` (`decisive` true) over truths
/// already evaluated: a decisive operand decides, then the first operand
/// not evaluated, then any `null`.
fn kleene(truths: &[Truth], decisive: bool) -> Truth {
    if truths.contains(&Ok(Some(decisive))) {
        return Ok(Some(decisive));
    }
    if let Some(why) = truths.iter().find_map(|truth| truth.clone().err()) {
        return Err(why);
    }
    Ok((!truths.contains(&Ok(None))).then_some(!decisive))
}

/// A truth as a value: `None` is `null`.
fn truth_value(truth: Option<bool>) -> Value {
    truth.map_or(Value::Null, Value::Boolean)
}

fn number(value: &Value) -> Result<(Interval, Unit), Reason> {
    match value {
        Value::Number { value, unit } => Ok((*value, unit.clone())),
        other => Err(Reason::Mismatch(message!(
            "a number is needed, not {kind}",
            kind = other.kind()
        ))),
    }
}

/// Refuses rounding a value of `unit` to a step of `step` where either is
/// no number of steps ([`Unit::rounded`]).
fn rounded(unit: &Unit, step: &Unit) -> Result<(), Reason> {
    unit.rounded()
        .and_then(|()| step.rounded())
        .map_err(Reason::Mismatch)
}

fn arithmetic(expression: &Expression, left: &Value, right: &Value) -> Result<Value, Reason> {
    let (left, left_unit) = number(left)?;
    let (right, right_unit) = number(right)?;
    let same = || {
        if left_unit == right_unit {
            Ok(left_unit.clone())
        } else {
            Err(Reason::Mismatch(message!(
                "`{kind}` takes {left_unit} and {right_unit}, which differ",
                kind = expression.kind(),
                left_unit,
                right_unit
            )))
        }
    };
    let (off_left, off_right) = (off(left, &left_unit), off(right, &right_unit));
    let size = |value: Interval| value.lower.abs().max(value.upper.abs());
    // Each operand off by its own rounding, the result by what they make of
    // it.
    let (value, unit, rounding) = match expression {
        Expression::Add { .. } => (
            left.plus(right),
            same()?.added(&right_unit).map_err(Reason::Mismatch)?,
            off_left + off_right,
        ),
        Expression::Subtract { .. } => (
            left.minus(right),
            same()?.subtracted(&right_unit).map_err(Reason::Mismatch)?,
            off_left + off_right,
        ),
        Expression::Multiply { .. } => (
            left.times(right),
            left_unit.times(&right_unit, 1).map_err(Reason::Mismatch)?,
            size(left) * off_right + size(right) * off_left + off_left * off_right,
        ),
        _ => {
            let value = left.divided_by(right);
            let least = right.lower.abs().min(right.upper.abs());
            let rounding = value.as_ref().map_or(0.0, |value| {
                crate::rounding::of_quotient(size(*value), off_left, (least, off_right))
            });
            (
                value,
                left_unit.times(&right_unit, -1).map_err(Reason::Mismatch)?,
                rounding,
            )
        }
    };
    Ok(Value::Number {
        value: value.map_err(interval_reason)?,
        unit: carried(unit, rounding),
    })
}

/// `value` with each bound that lies within its rounding of a multiple of
/// `step` at that multiple, before it is rounded up or down: a measured area
/// a digit past ten times the step holds it ten times, not eleven.
fn settled(value: Interval, unit: &Unit, step: Interval) -> Interval {
    let off = off(value, unit);
    if off <= 0.0 {
        return value;
    }
    let settle = |bound: f64| match Interval::point(bound).round_to(step) {
        Ok(at) if at.is_point() && (at.lower - bound).abs() <= off => at.lower,
        _ => bound,
    };
    Interval {
        lower: settle(value.lower),
        upper: settle(value.upper),
    }
}

/// How far the rounding of what `value` was measured from may move it: none
/// where it was not.
pub(super) fn off(value: Interval, unit: &Unit) -> f64 {
    crate::comparison::Tolerance::measured(unit)
        .rounding_of(value.lower.abs().max(value.upper.abs()))
}

/// `unit` of a value that is one of others of `units`: off by `rounding`, the
/// most any of them is, where one states its own; by its dimension where none
/// does.
pub(super) fn stated_among<const N: usize>(unit: Unit, units: [&Unit; N], rounding: f64) -> Unit {
    if units.iter().any(|unit| unit.stated_rounding().is_some()) {
        carried(unit, rounding)
    } else {
        unit
    }
}

/// `unit` of a value computed from measured ones, off by `rounding`; as it
/// is where none was measured.
pub(super) fn carried(unit: Unit, rounding: f64) -> Unit {
    if unit.is_measured() {
        unit.within(rounding)
    } else {
        unit
    }
}

/// The whole days from one date to another, or between two date-times.
fn days_between(from: &Value, to: &Value) -> Result<i64, Reason> {
    match (from, to) {
        (Value::Date(from), Value::Date(to)) => from.days_until(*to).ok_or_else(|| {
            Reason::Mismatch(
                "a date stating a time zone and one stating none lie an unknown time apart".into(),
            )
        }),
        (Value::DateTime(from), Value::DateTime(to)) => Ok(from.days_until(*to)),
        _ => Err(Reason::Mismatch(message!(
            "`daysBetween` takes two dates or two date-times, not {from} and {to}",
            from = from.kind(),
            to = to.kind()
        ))),
    }
}

/// `date` so many calendar months later.
fn add_months(date: &Value, months: &Value) -> Result<Value, Reason> {
    let (count, unit) = number(months)?;
    // Past this no year is left, so the cast below is exact.
    let whole = count.is_point() && count.lower.fract() == 0.0 && count.lower.abs() < 1e6;
    if !unit.is_plain() || !whole {
        return Err(Reason::Mismatch(message!(
            "`addMonths` takes a whole number of months, not {months}",
            months
        )));
    }
    #[allow(clippy::cast_possible_truncation)]
    let count = count.lower as i64;
    let later = match date {
        Value::Date(date) => date.plus_months(count).map(Value::Date),
        Value::DateTime(instant) => instant.plus_months(count).map(Value::DateTime),
        _ => {
            return Err(Reason::Mismatch(message!(
                "`addMonths` takes a date or a date-time, not {kind}",
                kind = date.kind()
            )));
        }
    };
    later.ok_or_else(|| {
        Reason::Mismatch(message!(
            "{date} and {count} months leave the years 0000 to 9999",
            date,
            count
        ))
    })
}

/// `value` by `by` to either side.
fn widened(value: Interval, by: f64) -> Interval {
    if by > 0.0 {
        Interval {
            lower: value.lower - by,
            upper: value.upper + by,
        }
    } else {
        value
    }
}

/// `function` of its operands as they are (0) and, how far its bounds move,
/// of its operands widened by their rounding (1). One the rounding takes out
/// of the function's domain has no value.
fn rounded_through(
    function: &dyn Fn(f64) -> super::interval::IntervalResult,
) -> Result<(Interval, f64), Reason> {
    let value = function(0.0).map_err(interval_reason)?;
    let wide = function(1.0).map_err(interval_reason)?;
    let moved = (value.lower - wide.lower).max(wide.upper - value.upper);
    Ok((value, moved.max(0.0)))
}

/// `exp`, `ln` or `log10` of a plain number.
fn transcendental(expression: &Expression, value: Interval, unit: &Unit) -> Result<Value, Reason> {
    if !unit.is_plain() {
        return Err(Reason::Mismatch(message!(
            "`{kind}` takes a plain number, not {unit}",
            kind = expression.kind(),
            unit
        )));
    }
    let own = off(value, unit);
    let (value, rounding) = rounded_through(&|widening| {
        let wide = widened(value, widening * own);
        match expression {
            Expression::Exp { .. } => wide.exp(),
            Expression::Ln { .. } => wide.ln(),
            _ => wide.log10(),
        }
    })?;
    Ok(Value::Number {
        value,
        unit: carried(Unit::NONE.marked_with(unit), rounding),
    })
}

fn unary(expression: &Expression, value: Interval, unit: &Unit) -> Result<Value, Reason> {
    let kind = expression.kind();
    let angle = || {
        if *unit == Unit::RADIAN {
            Ok(())
        } else {
            Err(Reason::Mismatch(message!(
                "`{kind}` takes a plane angle, not {unit}",
                kind,
                unit
            )))
        }
    };
    let own = off(value, unit);
    // A function turning a change of its argument into at most `slope`
    // times as large a one.
    let steep = |value: Interval, slope: f64| Value::Number {
        value,
        unit: carried(Unit::NONE.marked_with(unit), own * slope),
    };
    // The tangent's slope at the steepest the argument may be.
    let tangent = |value: Interval| {
        let steepest = value.lower.abs().max(value.upper.abs()) + own;
        steepest.mul_add(steepest, 1.0)
    };
    let same = |value: Interval| Value::Number {
        value,
        unit: unit.clone(),
    };
    Ok(match expression {
        Expression::Negate { .. } => {
            unit.scaled().map_err(Reason::Mismatch)?;
            same(value.negate())
        }
        Expression::Abs { .. } => {
            unit.logarithmic().map_err(Reason::Mismatch)?;
            same(value.abs())
        }
        Expression::Sqrt { .. } => {
            let root = value.sqrt().map_err(interval_reason)?;
            let unit = unit
                .sqrt()
                .ok_or_else(|| Reason::Mismatch(message!("{unit} has no square root", unit)))?;
            // √(v + r) − √v is at most √r, and at most r/√v.
            let rounding = if root.lower > 0.0 {
                (own / root.lower).min(own.sqrt())
            } else {
                own.sqrt()
            };
            Value::Number {
                value: root,
                unit: carried(unit, rounding),
            }
        }
        Expression::Sin { .. } => {
            angle()?;
            steep(value.sin(), 1.0)
        }
        Expression::Cos { .. } => {
            angle()?;
            steep(value.cos(), 1.0)
        }
        Expression::Tan { .. } => {
            angle()?;
            let ratio = value.tan().map_err(interval_reason)?;
            steep(ratio, tangent(ratio))
        }
        Expression::ConvertSlope { from, to, .. } => {
            let expected = if *from == SlopeForm::Angle {
                Unit::RADIAN
            } else {
                Unit::NONE
            };
            if *unit != expected {
                return Err(Reason::Mismatch(message!(
                    "a slope stated as {from} is {expected}, not {unit}",
                    from = slope_name(*from),
                    expected,
                    unit
                )));
            }
            let hundred = Interval::point(100.0);
            let (ratio, slope) = match from {
                SlopeForm::Ratio => (value, 1.0),
                SlopeForm::Percent => (value.divided_by(hundred).map_err(interval_reason)?, 0.01),
                SlopeForm::Angle => {
                    let ratio = value.tan().map_err(interval_reason)?;
                    (ratio, tangent(ratio))
                }
            };
            match to {
                SlopeForm::Ratio => steep(ratio, slope),
                SlopeForm::Percent => steep(
                    ratio.times(hundred).map_err(interval_reason)?,
                    100.0 * slope,
                ),
                // The arc tangent is nowhere steeper than its argument.
                SlopeForm::Angle => Value::Number {
                    value: ratio.atan(),
                    unit: carried(Unit::RADIAN.marked_with(unit), own * slope),
                },
            }
        }
        _ => unreachable!("only unary numeric kinds reach here"),
    })
}

/// `value`, in coherent units, as written in `unit`: `0.3 m` in `mm` is
/// `300 mm`. A decimal prefix multiplies by an exact power of ten, so a
/// value stated in the unit shows as stated.
fn restated(value: Interval, unit: &str) -> String {
    let Ok((scale, _)) = parse_unit(unit) else {
        return format!("{}..{}", value.lower, value.upper);
    };
    let shown = |coherent: f64| crate::decimal::in_unit(coherent, scale);
    let unit = unit.trim();
    if value.is_point() {
        axioval_ir::wording::quantity(shown(value.lower), unit)
    } else {
        message!(
            "{lower}..{upper} {unit}",
            lower = shown(value.lower),
            upper = shown(value.upper),
            unit
        )
    }
}

fn slope_name(form: SlopeForm) -> &'static str {
    match form {
        SlopeForm::Ratio => "a ratio",
        SlopeForm::Percent => "a percentage",
        SlopeForm::Angle => "an angle",
    }
}

/// Whether the property `name` of `set`, its parameters included, is a value
/// the engine measures on geometry ([`axioval_ir::MEASURED_SET`]) rather
/// than one a source states.
#[must_use]
pub fn from_geometry(set: Option<&str>, name: &str) -> bool {
    use axioval_ir::measured::{MEASURED_VALUES, MeasuredExactness, descriptor};
    if set != Some(axioval_ir::MEASURED_SET) {
        return false;
    }
    let name = name.split(';').next().unwrap_or(name);
    // The registry is sorted and its names are lowercase.
    MEASURED_VALUES
        .binary_search_by(|descriptor| descriptor.name.cmp(name))
        .ok()
        .map(|index| &MEASURED_VALUES[index])
        .or_else(|| descriptor(name))
        .is_some_and(|descriptor| descriptor.exactness == MeasuredExactness::Measured)
}

/// `left operator right`: `null` (`None`) when either is `null`,
/// otherwise decided only when every value the operands allow gives one
/// answer.
fn compare(
    operator: ExpressionComparison,
    left: &Value,
    right: &Value,
    case_sensitive: bool,
) -> Result<Option<bool>, Reason> {
    if *left == Value::Null || *right == Value::Null {
        return Ok(None);
    }
    decided(operator, left, right, case_sensitive).map(Some)
}

/// `left operator right` over two values that are not `null`, decided by
/// the one comparison every rule uses ([`crate::comparison`]): numbers as
/// intervals compared exactly, but for the rounding of measured ones, text and enumeration values as text, dates
/// as XML Schema orders them and date-times as instants, truths for
/// equality only.
fn decided(
    operator: ExpressionComparison,
    left: &Value,
    right: &Value,
    case_sensitive: bool,
) -> Result<bool, Reason> {
    use crate::comparison::{self as shared, Pattern, TextOptions, Undecided};
    use ExpressionComparison as C;
    let options = TextOptions::case(case_sensitive);
    let text = |value: &Value| match value {
        Value::Text(text) | Value::Enum(text) => Some(text.clone()),
        _ => None,
    };
    let mismatch = || {
        Reason::Mismatch(message!(
            "`{operator}` does not compare {kind} with {kind_2}",
            operator = operator_name(operator),
            kind = left.kind(),
            kind_2 = right.kind()
        ))
    };
    let Some(order) = shared::Order::of(operator) else {
        let (Some(subject), Some(pattern)) = (text(left), text(right)) else {
            return Err(mismatch());
        };
        return match operator {
            C::Contains => Ok(shared::contains(&subject, &options.fold(&pattern), options)),
            C::Like | C::Matches => {
                let kind = if operator == C::Like {
                    Pattern::Like
                } else {
                    Pattern::Matches
                };
                let regex = shared::pattern(kind, &pattern, case_sensitive)
                    .map_err(|error| Reason::InvalidPattern(error.to_string()))?;
                Ok(regex.is_match(&subject))
            }
            _ => unreachable!("every other operator is an order"),
        };
    };
    let temporal = |value: &Value| match value {
        Value::Date(date) => Some(PropertyValue::Date(*date)),
        Value::DateTime(instant) => Some(PropertyValue::DateTime(*instant)),
        _ => None,
    };
    match (left, right) {
        (
            Value::Number {
                value: left_value,
                unit: left_unit,
            },
            Value::Number {
                value: right_value,
                unit: right_unit,
            },
        ) => {
            if left_unit != right_unit {
                return Err(Reason::Mismatch(message!(
                    "`{operator}` compares {left_unit} with {right_unit}, which differ",
                    operator = operator_name(operator),
                    left_unit,
                    right_unit
                )));
            }
            let unit = left_unit.compared(right_unit).map_err(Reason::Mismatch)?;
            let values = [left_value, right_value].map(|value| (value.lower, value.upper));
            shared::numbers(
                order,
                values[0],
                values[1],
                &shared::between(values, [left_unit, right_unit], &unit),
            )
            .map_err(|undecided| match undecided {
                Undecided::Straddles => Reason::Straddles {
                    left: Box::new(left.clone()),
                    right: Box::new(right.clone()),
                },
                Undecided::NotFinite => Reason::Overflow,
            })
        }
        (Value::Boolean(left), Value::Boolean(right)) => {
            shared::booleans(order, *left, *right).ok_or_else(mismatch)
        }
        (Value::Date(_) | Value::DateTime(_), Value::Date(_) | Value::DateTime(_)) => {
            let (Some(left_value), Some(right_value)) = (temporal(left), temporal(right)) else {
                unreachable!("both are dates or date-times");
            };
            match shared::temporal(order, &left_value, &right_value, None) {
                Some(Ok(holds)) => Ok(holds),
                // A date against a date-time, which compare only by day.
                Some(Err(_)) if std::mem::discriminant(left) != std::mem::discriminant(right) => {
                    Err(mismatch())
                }
                // An order XML Schema leaves indeterminate: the unzoned
                // date may lie on either side of the zoned one.
                _ => Err(Reason::Straddles {
                    left: Box::new(left.clone()),
                    right: Box::new(right.clone()),
                }),
            }
        }
        _ => match (text(left), text(right)) {
            (Some(left), Some(right)) => {
                Ok(shared::texts(order, &left, &options.fold(&right), options))
            }
            _ => Err(mismatch()),
        },
    }
}

fn operator_name(operator: ExpressionComparison) -> &'static str {
    use ExpressionComparison as C;
    match operator {
        C::Equals => "equals",
        C::NotEquals => "notEquals",
        C::LessThan => "lessThan",
        C::LessThanOrEquals => "lessThanOrEquals",
        C::GreaterThan => "greaterThan",
        C::GreaterThanOrEquals => "greaterThanOrEquals",
        C::Like => "like",
        C::Matches => "matches",
        C::Contains => "contains",
    }
}

#[cfg(test)]
mod tests {
    use super::{Interval, Unit, decimal, joined, settled};
    use axioval_ir::QuantityDimension;

    /// A measured area a digit past ten times the step holds it ten times;
    /// one past it by more, or a stated one, is rounded as it is.
    #[test]
    fn a_measured_value_at_a_multiple_is_rounded_as_the_multiple() {
        let area = Unit::of(Some(QuantityDimension::Area));
        let up = |value: f64, unit: &Unit| {
            settled(Interval::point(value), unit, Interval::point(10.0))
                .ceil_to(Interval::point(10.0))
                .unwrap()
                .lower
        };
        for off in [-1e-10, 0.0, 1e-10] {
            assert!((up(100.0 + off, &area.clone().of_measured()) - 100.0).abs() < 1e-9);
        }
        assert!((up(100.001, &area.clone().of_measured()) - 110.0).abs() < 1e-9);
        assert!((up(100.000_000_1, &area) - 110.0).abs() < 1e-9);
    }

    #[test]
    fn paths_are_joined_as_formatted() {
        for index in [0, 7, 10, 99, 100, 4_096, usize::MAX] {
            assert_eq!(decimal(index, &mut [0; 20]), index.to_string());
            assert_eq!(
                joined(&["$", ".", "and", "[", decimal(index, &mut [0; 20]), "]"]),
                format!("$.and[{index}]")
            );
        }
        assert_eq!(joined(&[]), "");
    }
}
