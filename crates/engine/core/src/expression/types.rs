//! Type and unit checking of an [`Expression`] before it is evaluated.
//!
//! Every node's type is inferred bottom up. Units combine through
//! arithmetic (`m × m = m²`, `m ÷ m` is a plain number); `+`, `−`,
//! comparisons, `min`, `max`, `round`, and the branches of `if` and
//! `coalesce` need one unit, and a quantity never meets a plain number.
//! A leaf whose type is known only when read is [`Type::Any`]: it passes
//! here and is checked when evaluated, where a mismatch is not evaluated.
//! An error names the subexpression by the same path the evaluator uses.
use axioval_ir::wording::Listed as _;
use std::collections::BTreeMap;
use std::fmt;

use axioval_ir::contract::{
    AggregateSource, Expression, ExpressionComparison, ScalarValue, SlopeForm,
};

use super::unit::{Unit, parse_unit, parse_whole_unit};

/// The type of an expression's value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Type {
    /// A truth.
    Boolean,
    /// A whole plain number.
    Integer,
    /// A number of `unit`; [`Unit::NONE`] for a plain number.
    Number(Unit),
    /// Text.
    Text,
    /// A value of an enumeration, of these values when they are declared.
    Enum(Option<Vec<String>>),
    /// A calendar date.
    Date,
    /// A date-time.
    DateTime,
    /// Only `null`: the literal `null`.
    Null,
    /// Known only when read; checked when evaluated.
    Any,
}

impl Type {
    /// A plain number.
    pub const NUMBER: Self = Self::Number(Unit::NONE);

    fn is_numeric(&self) -> bool {
        matches!(
            self,
            Self::Integer | Self::Number(_) | Self::Null | Self::Any
        )
    }

    fn unit(&self) -> Option<Unit> {
        match self {
            Self::Integer => Some(Unit::NONE),
            Self::Number(unit) => Some(unit.clone()),
            _ => None,
        }
    }

    fn is_textual(&self) -> bool {
        matches!(self, Self::Text | Self::Enum(_) | Self::Null | Self::Any)
    }

    fn is_loose(&self) -> bool {
        matches!(self, Self::Null | Self::Any)
    }
}

impl fmt::Display for Type {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Boolean => f.write_str("a truth"),
            Self::Integer => f.write_str("an integer"),
            Self::Number(unit) if unit.is_plain() => f.write_str("a number"),
            Self::Number(unit) => write!(f, "{}", message!("a quantity in {unit}", unit)),
            Self::Text => f.write_str("text"),
            Self::Enum(_) => f.write_str("an enumeration value"),
            Self::Date => f.write_str("a date"),
            Self::DateTime => f.write_str("a date-time"),
            Self::Null => f.write_str("null"),
            Self::Any => f.write_str("a value of unknown type"),
        }
    }
}

/// What a type error is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TypeErrorKind {
    /// A property, parameter, derived value, table or column that does not
    /// exist, or a measured name the registry refuses.
    Unknown(String),
    /// A truth is needed.
    NotBoolean(Type),
    /// A number or quantity is needed.
    NotNumeric(Type),
    /// Text is needed.
    NotText(Type),
    /// A date or a date-time is needed.
    NotTemporal(Type),
    /// A plane angle is needed.
    NotAngle(Type),
    /// Two units that must be one differ; a plain number is unit `1`.
    UnitMismatch {
        /// What combines them: `adds`, `subtracts`, `compares`, `combines`.
        operation: &'static str,
        /// The first operand's unit.
        left: Unit,
        /// The other's.
        right: Unit,
    },
    /// Two values that must be of one type are not.
    Mismatch {
        /// The first operand's type.
        left: Type,
        /// The other's.
        right: Type,
    },
    /// An operation its operands' unit does not define, though both are of
    /// it: a temperature stated in `°C` added, scaled or compared with a
    /// difference, or a level in `dB` added, scaled or averaged.
    Undefined(String),
    /// A unit has no square root (`m³`).
    NoSquareRoot(Unit),
    /// A literal unit does not parse.
    InvalidUnit(String),
    /// A literal pattern does not compile.
    InvalidPattern(String),
    /// The value is not of the type its place needs: a requirement must be
    /// a truth, a parameter of its declared kind.
    Expected {
        /// The type needed.
        expected: Type,
        /// The type found.
        found: Type,
    },
}

impl fmt::Display for TypeErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unknown(what) => f.write_str(what),
            Self::NotBoolean(found) => {
                write!(f, "{}", message!("a truth is needed, not {found}", found))
            }
            Self::NotNumeric(found) => {
                write!(f, "{}", message!("a number is needed, not {found}", found))
            }
            Self::NotText(found) => write!(f, "{}", message!("text is needed, not {found}", found)),
            Self::NotTemporal(found) => write!(
                f,
                "{}",
                message!("a date or a date-time is needed, not {found}", found)
            ),
            Self::NotAngle(found) => write!(
                f,
                "{}",
                message!("a plane angle is needed, not {found}", found)
            ),
            // As takeoff columns have always worded it: the added unit first.
            Self::UnitMismatch {
                operation,
                left,
                right,
            } => write!(
                f,
                "{}",
                message!(
                    "it {operation} {right} and {left}, which differ",
                    operation,
                    right,
                    left
                )
            ),
            Self::Mismatch { left, right } => {
                write!(
                    f,
                    "{}",
                    message!("it combines {left} and {right}, which differ", left, right)
                )
            }
            Self::NoSquareRoot(unit) => {
                write!(f, "{}", message!("{unit} has no square root", unit))
            }
            Self::Undefined(why) | Self::InvalidUnit(why) | Self::InvalidPattern(why) => {
                f.write_str(why)
            }
            Self::Expected { expected, found } => write!(
                f,
                "{}",
                message!("{expected} is needed, not {found}", expected, found)
            ),
        }
    }
}

/// A type error at a subexpression.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{}", message!("`{path}`: {kind}", path, kind))]
pub struct TypeError {
    /// Where, such as `requirement.and[2].compare.left`.
    pub path: String,
    /// What is wrong.
    pub kind: TypeErrorKind,
}

/// The types of the leaves an expression may read.
pub trait TypeEnvironment {
    /// A property's type; [`Type::Any`] when only a read can tell.
    ///
    /// # Errors
    ///
    /// Why the property cannot be read here.
    fn property(&self, set: Option<&str>, name: &str) -> Result<Type, String>;

    /// Whether the members of `over` can be reached here at all: its path,
    /// its grouping, its selector or its measured list is one the ruleset
    /// can name.
    ///
    /// # Errors
    ///
    /// Why they cannot.
    fn members(&self, over: &AggregateSource) -> Result<(), String> {
        let _ = over;
        Ok(())
    }

    /// A rule parameter's type.
    ///
    /// # Errors
    ///
    /// The parameter is not declared.
    fn parameter(&self, name: &str) -> Result<Type, String>;

    /// A derived value's type.
    ///
    /// # Errors
    ///
    /// The derived value is not declared.
    fn derived(&self, name: &str) -> Result<Type, String> {
        Err(message!("no derived value `{name}` is declared", name))
    }

    /// The types of a table parameter's key columns and of `column`.
    ///
    /// # Errors
    ///
    /// The table or the column is not declared.
    fn lookup(&self, table: &str, column: &str) -> Result<(BTreeMap<String, Type>, Type), String> {
        let _ = column;
        Err(message!("no table `{table}` is declared", table))
    }

    /// The type of the column `column` of the catalogue `catalogue`.
    ///
    /// # Errors
    ///
    /// The catalogue or the column is not declared, or the column is the
    /// key.
    fn catalogue(&self, catalogue: &str, column: &str) -> Result<Type, String> {
        let _ = column;
        Err(message!(
            "no catalogue `{catalogue}` is declared",
            catalogue
        ))
    }

    /// The type of the positions the ranges of the catalogue `catalogue`
    /// state (#324), `None` for a catalogue of one entry per key.
    ///
    /// # Errors
    ///
    /// The catalogue is not declared.
    fn catalogue_ranges(&self, catalogue: &str) -> Result<Option<Type>, String> {
        Err(message!(
            "no catalogue `{catalogue}` is declared",
            catalogue
        ))
    }
}

/// The types of a catalogue's value columns, by column id, the key
/// column's excluded: what a `catalogue` node reads of it.
pub type CatalogueTypes = BTreeMap<String, Type>;

/// The type of a `catalogue` node reading `column` of `catalogue` among
/// `catalogues`.
///
/// # Errors
///
/// The catalogue or the value column is not declared.
pub fn catalogue_column(
    catalogues: &BTreeMap<String, CatalogueTypes>,
    catalogue: &str,
    column: &str,
) -> Result<Type, String> {
    catalogues
        .get(catalogue)
        .ok_or_else(|| message!("the ruleset declares no catalogue `{catalogue}`", catalogue))?
        .get(column)
        .cloned()
        .ok_or_else(|| {
            message!(
                "catalogue `{catalogue}` has no value column `{column}`",
                catalogue,
                column
            )
        })
}

/// The type of a measured value of `axioval:measured`, from the registry.
///
/// # Errors
///
/// The registry's message for an unknown name or a wrong parameter.
pub fn measured_type(name: &str) -> Result<Type, String> {
    let call = axioval_ir::measured::parse(name).map_err(|error| error.to_string())?;
    Ok(Type::Number(Unit::of(call.dimension())))
}

/// The type of the member field `name` of `member`'s list.
fn member_type(
    member: Option<&'static axioval_ir::measured::MemberDescriptor>,
    name: &str,
) -> Result<Type, String> {
    use axioval_ir::measured::MemberFieldKind;
    let member = member.ok_or_else(|| {
        message!(
            "`{value}` `{name}` is read only inside an aggregate over measured members",
            value = axioval_ir::MEMBER_SET,
            name
        )
    })?;
    let field = member.field(name).ok_or_else(|| {
        message!(
            "`{list}` members state no `{name}`; they state {field}",
            list = member.list.name,
            name,
            field = member
                .fields
                .iter()
                .map(|field| format!("`{}`", field.name))
                .collect::<Vec<_>>()
                .listed(", ")
        )
    })?;
    Ok(match field.kind {
        MemberFieldKind::Number { dimension } => Type::Number(Unit::of(dimension)),
        MemberFieldKind::Truth => Type::Boolean,
        MemberFieldKind::Date => Type::Date,
        MemberFieldKind::Text | MemberFieldKind::Objects => Type::Text,
    })
}

/// The types a compiled ruleset declares for what its expressions read: its
/// vocabulary's properties, by property ID, and its derived values, by
/// name. The runtime installs them for every run (as
/// `Arc<DeclaredTypes>`), so an evaluation types a value as the compiler
/// did where no value read tells: a sum over no member.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DeclaredTypes {
    properties: BTreeMap<String, Type>,
    values: BTreeMap<String, Type>,
    catalogues: BTreeMap<String, CatalogueTypes>,
    ranges: BTreeMap<String, Type>,
}

impl DeclaredTypes {
    /// The declared types of `properties` and derived `values`.
    #[must_use]
    pub fn new(properties: BTreeMap<String, Type>, values: BTreeMap<String, Type>) -> Self {
        Self {
            properties,
            values,
            catalogues: BTreeMap::new(),
            ranges: BTreeMap::new(),
        }
    }

    /// These types, and the value columns' of `catalogues`, by id.
    #[must_use]
    pub fn with_catalogues(mut self, catalogues: BTreeMap<String, CatalogueTypes>) -> Self {
        self.catalogues = catalogues;
        self
    }

    /// These types, and the types of the positions the ranges of the
    /// catalogues stating their entries per range state, by id (#324).
    #[must_use]
    pub fn with_catalogue_ranges(mut self, ranges: BTreeMap<String, Type>) -> Self {
        self.ranges = ranges;
        self
    }

    /// The type of the positions the ranges of `catalogue` state: `None`
    /// for a declared catalogue of one entry per key, [`Type::Any`] for one
    /// not declared.
    #[must_use]
    pub fn catalogue_ranges(&self, catalogue: &str) -> Option<Type> {
        match self.ranges.get(catalogue) {
            Some(found) => Some(found.clone()),
            None if self.catalogues.contains_key(catalogue) => None,
            None => Some(Type::Any),
        }
    }

    /// The type of the value column `column` of `catalogue`;
    /// [`Type::Any`] when unknown.
    #[must_use]
    pub fn catalogue(&self, catalogue: &str, column: &str) -> Type {
        catalogue_column(&self.catalogues, catalogue, column).unwrap_or(Type::Any)
    }

    /// Adds another ruleset's declarations.
    pub fn extend(&mut self, other: &Self) {
        self.properties.extend(
            other
                .properties
                .iter()
                .map(|(id, found)| (id.clone(), found.clone())),
        );
        self.values.extend(
            other
                .values
                .iter()
                .map(|(name, found)| (name.clone(), found.clone())),
        );
        self.catalogues.extend(
            other
                .catalogues
                .iter()
                .map(|(id, columns)| (id.clone(), columns.clone())),
        );
        self.ranges.extend(
            other
                .ranges
                .iter()
                .map(|(id, found)| (id.clone(), found.clone())),
        );
    }

    /// The type of the property `set`/`name` as the compiler types it:
    /// a measured value's from the registry, a derived value's, a
    /// vocabulary property's declared kind; [`Type::Any`] for one known
    /// only when read.
    #[must_use]
    pub fn property(&self, set: Option<&str>, name: &str) -> Type {
        if set == Some(axioval_ir::MEASURED_SET) {
            return measured_type(name).unwrap_or(Type::Any);
        }
        if set == Some(axioval_ir::VALUE_SET) {
            return self.derived(name);
        }
        if set.is_some_and(axioval_ir::is_derived_set) {
            return Type::Any;
        }
        self.properties.get(name).cloned().unwrap_or(Type::Any)
    }

    /// The type of the derived value `name`; [`Type::Any`] when unknown.
    #[must_use]
    pub fn derived(&self, name: &str) -> Type {
        self.values.get(name).cloned().unwrap_or(Type::Any)
    }
}

/// The unit the members' `value` of an aggregate over `over` is typed in,
/// as the compiler types it from `declared` (literals, `inUnit`, measured
/// values and member fields, declared properties and derived values, and
/// arithmetic over them). `None` when only a read can tell.
#[must_use]
pub(super) fn member_value_unit(
    over: &AggregateSource,
    value: &Expression,
    declared: Option<&DeclaredTypes>,
) -> Option<Unit> {
    /// The declared types, every parameter known only when read.
    struct Declared<'d>(Option<&'d DeclaredTypes>);
    impl TypeEnvironment for Declared<'_> {
        fn property(&self, set: Option<&str>, name: &str) -> Result<Type, String> {
            Ok(match self.0 {
                Some(declared) => declared.property(set, name),
                None if set == Some(axioval_ir::MEASURED_SET) => {
                    measured_type(name).unwrap_or(Type::Any)
                }
                None => Type::Any,
            })
        }

        fn parameter(&self, _: &str) -> Result<Type, String> {
            Ok(Type::Any)
        }

        fn derived(&self, name: &str) -> Result<Type, String> {
            Ok(self.0.map_or(Type::Any, |declared| declared.derived(name)))
        }

        fn catalogue(&self, catalogue: &str, column: &str) -> Result<Type, String> {
            Ok(self
                .0
                .map_or(Type::Any, |declared| declared.catalogue(catalogue, column)))
        }

        fn catalogue_ranges(&self, catalogue: &str) -> Result<Option<Type>, String> {
            Ok(self.0.map_or(Some(Type::Any), |declared| {
                declared.catalogue_ranges(catalogue)
            }))
        }
    }
    let unread = Declared(declared);
    let member = match over {
        AggregateSource::Measured { name } => axioval_ir::measured::parse_members(name)
            .ok()
            .and_then(|call| axioval_ir::measured::members_of(&call)),
        _ => None,
    };
    let checker = Checker {
        environment: &unread,
        member,
    };
    match checker.check(value, "value").ok()? {
        Type::Number(unit) => Some(unit),
        Type::Integer => Some(Unit::NONE),
        _ => None,
    }
}

/// Infers the type of `expression`, whose path is `root`.
///
/// # Errors
///
/// The first type error found, depth first.
pub fn check(
    expression: &Expression,
    root: &str,
    environment: &dyn TypeEnvironment,
) -> Result<Type, TypeError> {
    Checker {
        environment,
        member: None,
    }
    .check(expression, root)
}

/// Checks that `expression` is of type `expected` (a truth for a
/// requirement, a parameter's kind for a parameter expression).
///
/// # Errors
///
/// A type error inside, or a value of another type.
pub fn check_as(
    expression: &Expression,
    root: &str,
    expected: &Type,
    environment: &dyn TypeEnvironment,
) -> Result<(), TypeError> {
    let found = check(expression, root, environment)?;
    if join(expected, &found).as_ref() == Some(expected) || found.is_loose() {
        return Ok(());
    }
    Err(TypeError {
        path: root.to_owned(),
        kind: TypeErrorKind::Expected {
            expected: expected.clone(),
            found,
        },
    })
}

/// The one type two values of types `left` and `right` share, if any: the
/// type of an `if` or a `coalesce` over them.
fn join(left: &Type, right: &Type) -> Option<Type> {
    use Type as T;
    Some(match (left, right) {
        (T::Any, _) | (_, T::Any) => T::Any,
        (T::Null, other) | (other, T::Null) => other.clone(),
        (T::Integer, T::Integer) => T::Integer,
        (T::Integer, T::Number(unit)) | (T::Number(unit), T::Integer) if unit.is_plain() => {
            T::NUMBER
        }
        (T::Number(left), T::Number(right)) if left == right => {
            T::Number(left.compared(right).ok()?)
        }
        (T::Enum(left), T::Enum(right)) => T::Enum(match (left, right) {
            (Some(left), Some(right)) => {
                let mut values: Vec<String> = left.iter().chain(right).cloned().collect();
                values.sort();
                values.dedup();
                Some(values)
            }
            _ => None,
        }),
        (T::Enum(_) | T::Text, T::Enum(_) | T::Text) => T::Text,
        (left, right) if left == right => left.clone(),
        _ => return None,
    })
}

struct Checker<'e> {
    environment: &'e dyn TypeEnvironment,
    /// The measured member list whose fields `axioval:member` reads: inside
    /// an aggregate over it, none elsewhere.
    member: Option<&'static axioval_ir::measured::MemberDescriptor>,
}

impl<'e> Checker<'e> {
    /// Checks the member filter of `node` at `path` (an aggregate, `argmin`
    /// or `argmax` ranging over `over`) in the outer scope, and returns the
    /// checker of its member scope: a measured list's fields readable there.
    fn members(
        &self,
        node: &Expression,
        over: &AggregateSource,
        path: &str,
    ) -> Result<Checker<'e>, TypeError> {
        let outer = Checker {
            environment: self.environment,
            member: None,
        };
        self.environment
            .members(over)
            .and_then(|()| self.named_objects(over))
            .map_err(|detail| TypeError {
                path: format!("{path}.{}.over", node.kind()),
                kind: TypeErrorKind::Unknown(detail),
            })?;
        if let Some(filter) = node.member_filter() {
            let at = format!("{path}.{}.where", node.kind());
            for nested in filter.expressions() {
                outer.boolean(nested, &at)?;
            }
        }
        Ok(Checker {
            environment: self.environment,
            member: match over {
                AggregateSource::Measured { name } => Some(
                    axioval_ir::measured::parse_members(name)
                        .ok()
                        .and_then(|call| axioval_ir::measured::members_of(&call))
                        .ok_or_else(|| TypeError {
                            path: path.to_owned(),
                            kind: TypeErrorKind::Unknown(message!(
                                "`{name}` is no measured member list",
                                name
                            )),
                        })?,
                ),
                _ => None,
            },
        })
    }

    /// Refuses the objects of a member's field where no measured member is in
    /// scope, or its list has no such field of objects.
    fn named_objects(&self, over: &AggregateSource) -> Result<(), String> {
        let AggregateSource::Member { field } = over else {
            return Ok(());
        };
        let member = self.member.ok_or_else(|| {
            message!(
                "`{field}` is a field of a measured member, and none is in scope here",
                field
            )
        })?;
        let names = member.fields.iter().any(|known| {
            known.name == field && known.kind == axioval_ir::measured::MemberFieldKind::Objects
        });
        if names {
            return Ok(());
        }
        Err(message!(
            "`{list}` has no field `{field}` that names objects",
            list = member.list.name,
            field
        ))
    }

    /// The type of `function` over members (or pairs) whose `value`, at
    /// `value_path`, this member scope checks.
    fn aggregated(
        &self,
        function: axioval_ir::contract::AggregateFunction,
        value: Option<&Expression>,
        value_path: &str,
    ) -> Result<Type, TypeError> {
        use axioval_ir::contract::AggregateFunction as F;
        Ok(match (function, value) {
            (F::Count | F::DistinctCount, value) => {
                if let Some(value) = value {
                    self.check(value, value_path)?;
                }
                Type::Integer
            }
            (F::Any | F::All | F::None, Some(value)) => {
                self.boolean(value, value_path)?;
                Type::Boolean
            }
            (F::Sum | F::Min | F::Max, Some(value)) => {
                let found = self.numeric(value, value_path)?;
                if function == F::Sum {
                    scaled(&found).map_err(|kind| TypeError {
                        path: value_path.to_owned(),
                        kind,
                    })?;
                }
                match found {
                    Type::Null => Type::Any,
                    found => found,
                }
            }
            (F::Average, Some(value)) => {
                let found = self.numeric(value, value_path)?;
                averaged(&found).map_err(|kind| TypeError {
                    path: value_path.to_owned(),
                    kind,
                })?;
                match found {
                    Type::Integer => Type::NUMBER,
                    Type::Null => Type::Any,
                    found => found,
                }
            }
            (_, None) => Type::Any,
        })
    }

    #[allow(clippy::too_many_lines)]
    fn check(&self, expression: &Expression, path: &str) -> Result<Type, TypeError> {
        let kind = expression.kind();
        let child = |field: &str| format!("{path}.{kind}.{field}");
        let item = |index: usize| format!("{path}.{kind}[{index}]");
        let here = |kind: TypeErrorKind| TypeError {
            path: path.to_owned(),
            kind,
        };
        Ok(match expression {
            Expression::Literal { value, .. } => match value {
                ScalarValue::Boolean { .. } => Type::Boolean,
                ScalarValue::Integer { .. } => Type::Integer,
                ScalarValue::Number { .. } => Type::NUMBER,
                ScalarValue::Quantity { unit, .. } => Type::Number(
                    parse_whole_unit(unit)
                        .map_err(|why| here(TypeErrorKind::InvalidUnit(why)))?
                        .unit()
                        .clone(),
                ),
                ScalarValue::String { .. } => Type::Text,
                ScalarValue::Enum { value } => Type::Enum(Some(vec![value.clone()])),
                ScalarValue::Date { .. } => Type::Date,
                ScalarValue::DateTime { .. } => Type::DateTime,
            },
            Expression::Null { .. } => Type::Null,
            Expression::Property {
                property_set,
                property,
                ..
            } if property_set.as_deref() == Some(axioval_ir::MEMBER_SET) => {
                member_type(self.member, property)
                    .map_err(|why| here(TypeErrorKind::Unknown(why)))?
            }
            Expression::Property {
                property_set,
                property,
                ..
            } => self
                .environment
                .property(property_set.as_deref(), property)
                .map_err(|why| here(TypeErrorKind::Unknown(why)))?,
            Expression::Parameter { name, .. } => self
                .environment
                .parameter(name)
                .map_err(|why| here(TypeErrorKind::Unknown(why)))?,
            Expression::Derived { name, .. } => self
                .environment
                .derived(name)
                .map_err(|why| here(TypeErrorKind::Unknown(why)))?,
            Expression::Lookup {
                table,
                keys,
                steps,
                column,
                ..
            } => {
                let (key_types, result) = self
                    .environment
                    .lookup(table, column)
                    .map_err(|why| here(TypeErrorKind::Unknown(why)))?;
                for (key, operand) in keys {
                    let key_path = format!("{path}.lookup.keys[{key}]");
                    if steps.contains_key(key) {
                        let found = self.numeric(operand, &key_path)?;
                        let declared = stepped_key(&key_types, table, key).map_err(here)?;
                        same_unit("compares", declared, &found).map_err(|kind| TypeError {
                            path: key_path,
                            kind,
                        })?;
                        continue;
                    }
                    let found = self.check(operand, &key_path)?;
                    let expected = key_types.get(key).ok_or_else(|| {
                        here(TypeErrorKind::Unknown(message!(
                            "table `{table}` has no key column `{key}`",
                            table,
                            key
                        )))
                    })?;
                    if join(expected, &found).is_none() {
                        return Err(TypeError {
                            path: key_path,
                            kind: TypeErrorKind::Expected {
                                expected: expected.clone(),
                                found,
                            },
                        });
                    }
                }
                result
            }
            Expression::Interpolate {
                table,
                key_column,
                key,
                column,
                ..
            } => {
                let (columns, result) = self
                    .environment
                    .lookup(table, column)
                    .map_err(|why| here(TypeErrorKind::Unknown(why)))?;
                let key_path = child("key");
                let found = self.numeric(key, &key_path)?;
                let declared = interpolated_key(&columns, table, key_column).map_err(here)?;
                same_unit("interpolates", declared, &found).map_err(|kind| TypeError {
                    path: key_path,
                    kind,
                })?;
                interpolated(result).map_err(here)?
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
                ..
            } => {
                let (columns, result) = self
                    .environment
                    .lookup(table, column)
                    .map_err(|why| here(TypeErrorKind::Unknown(why)))?;
                for (key_column, key, interpolate, field) in [
                    (row_key_column, row_key, *interpolate_row, "rowKey"),
                    (
                        column_key_column,
                        column_key,
                        *interpolate_column,
                        "columnKey",
                    ),
                ] {
                    let key_path = child(field);
                    if interpolate {
                        let found = self.numeric(key, &key_path)?;
                        let declared =
                            interpolated_key(&columns, table, key_column).map_err(here)?;
                        same_unit("interpolates", declared, &found).map_err(|kind| TypeError {
                            path: key_path,
                            kind,
                        })?;
                    } else {
                        let found = self.check(key, &key_path)?;
                        let expected = columns.get(key_column.as_str()).ok_or_else(|| {
                            here(TypeErrorKind::Unknown(message!(
                                "table `{table}` has no column `{key_column}`",
                                table,
                                key_column
                            )))
                        })?;
                        if join(expected, &found).is_none() {
                            return Err(TypeError {
                                path: key_path,
                                kind: TypeErrorKind::Expected {
                                    expected: expected.clone(),
                                    found,
                                },
                            });
                        }
                    }
                }
                if *interpolate_row || *interpolate_column {
                    interpolated(result).map_err(here)?
                } else {
                    result
                }
            }
            Expression::Catalogue {
                catalogue,
                key,
                column,
                at,
                ..
            } => {
                let result = self
                    .environment
                    .catalogue(catalogue, column)
                    .map_err(|why| here(TypeErrorKind::Unknown(why)))?;
                let key_path = child("key");
                let found = self.check(key, &key_path)?;
                if !found.is_textual() {
                    return Err(TypeError {
                        path: key_path,
                        kind: TypeErrorKind::NotText(found),
                    });
                }
                let ranges = self
                    .environment
                    .catalogue_ranges(catalogue)
                    .map_err(|why| here(TypeErrorKind::Unknown(why)))?;
                match (at, ranges) {
                    (Some(at), Some(position)) => {
                        let at_path = child("at");
                        let found = self.check(at, &at_path)?;
                        if !found.is_numeric() {
                            return Err(TypeError {
                                path: at_path,
                                kind: TypeErrorKind::NotNumeric(found),
                            });
                        }
                        comparable(ExpressionComparison::LessThan, &found, &position).map_err(
                            |kind| TypeError {
                                path: at_path,
                                kind,
                            },
                        )?;
                    }
                    (Some(_), None) => {
                        return Err(here(TypeErrorKind::Unknown(message!(
                            "catalogue `{catalogue}` states one entry per key, not ranges, so it is read without `at`",
                            catalogue
                        ))));
                    }
                    (None, Some(_)) => {
                        return Err(here(TypeErrorKind::Unknown(message!(
                            "catalogue `{catalogue}` states its entries per range, so it is read `at` a position",
                            catalogue
                        ))));
                    }
                    (None, None) => {}
                }
                result
            }
            // A zone's id is text; what it states is known once read.
            Expression::Zone { value, .. } => {
                if value.is_some() {
                    Type::Any
                } else {
                    Type::Text
                }
            }
            Expression::Not { operand, .. } => {
                self.boolean(operand, &child("operand"))?;
                Type::Boolean
            }
            Expression::And { operands, .. } | Expression::Or { operands, .. } => {
                for (index, operand) in operands.iter().enumerate() {
                    self.boolean(operand, &item(index))?;
                }
                Type::Boolean
            }
            Expression::Implies {
                antecedent,
                consequent,
                ..
            } => {
                self.boolean(antecedent, &child("antecedent"))?;
                self.boolean(consequent, &child("consequent"))?;
                Type::Boolean
            }
            Expression::Xor { left, right, .. } => {
                self.boolean(left, &child("left"))?;
                self.boolean(right, &child("right"))?;
                Type::Boolean
            }
            Expression::Compare {
                operator,
                left,
                right,
                case_sensitive,
                ..
            } => {
                let left_type = self.check(left, &child("left"))?;
                let right_type = self.check(right, &child("right"))?;
                comparable(*operator, &left_type, &right_type).map_err(here)?;
                if let (
                    ExpressionComparison::Matches | ExpressionComparison::Like,
                    Expression::Literal {
                        value: ScalarValue::String { value },
                        ..
                    },
                ) = (operator, right.as_ref())
                {
                    pattern(*operator, value, *case_sensitive).map_err(|why| TypeError {
                        path: child("right"),
                        kind: TypeErrorKind::InvalidPattern(why),
                    })?;
                }
                Type::Boolean
            }
            Expression::Between {
                operand, low, high, ..
            } => {
                let value = self.check(operand, &child("operand"))?;
                let low = self.check(low, &child("low"))?;
                let high = self.check(high, &child("high"))?;
                comparable(ExpressionComparison::LessThan, &low, &value).map_err(here)?;
                comparable(ExpressionComparison::LessThan, &value, &high).map_err(here)?;
                Type::Boolean
            }
            Expression::OneOf {
                operand, values, ..
            }
            | Expression::NoneOf {
                operand, values, ..
            } => {
                let value = self.check(operand, &child("operand"))?;
                for (index, candidate) in values.iter().enumerate() {
                    let candidate_path = format!("{path}.{kind}.values[{index}]");
                    let candidate = self.check(candidate, &candidate_path)?;
                    comparable(ExpressionComparison::Equals, &value, &candidate).map_err(
                        |kind| TypeError {
                            path: candidate_path.clone(),
                            kind,
                        },
                    )?;
                }
                Type::Boolean
            }
            Expression::IsDefined { operand, .. } | Expression::IsUndefined { operand, .. } => {
                self.check(operand, &child("operand"))?;
                Type::Boolean
            }
            Expression::If {
                branches,
                otherwise,
                ..
            } => {
                let mut result = Type::Null;
                for (index, branch) in branches.iter().enumerate() {
                    self.boolean(&branch.when, &format!("{path}.if.branches[{index}].when"))?;
                    let then_path = format!("{path}.if.branches[{index}].then");
                    let then = self.check(&branch.then, &then_path)?;
                    result = joined(&result, then, &then_path)?;
                }
                let else_path = format!("{path}.if.else");
                let otherwise = self.check(otherwise, &else_path)?;
                joined(&result, otherwise, &else_path)?
            }
            Expression::Coalesce { operands, .. } => {
                let mut result = Type::Null;
                for (index, operand) in operands.iter().enumerate() {
                    let found = self.check(operand, &item(index))?;
                    result = joined(&result, found, &item(index))?;
                }
                result
            }
            Expression::Add { left, right, .. } | Expression::Subtract { left, right, .. } => {
                let left = self.numeric(left, &child("left"))?;
                let right = self.numeric(right, &child("right"))?;
                if left == Type::Integer && right == Type::Integer {
                    Type::Integer
                } else {
                    summed(matches!(expression, Expression::Add { .. }), &left, &right)
                        .map_err(here)?
                }
            }
            Expression::Multiply { left, right, .. } | Expression::Divide { left, right, .. } => {
                let left = self.numeric(left, &child("left"))?;
                let right = self.numeric(right, &child("right"))?;
                let dividing = matches!(expression, Expression::Divide { .. });
                for operand in [&left, &right] {
                    scaled(operand).map_err(here)?;
                }
                match (left.unit(), right.unit()) {
                    _ if !dividing && left == Type::Integer && right == Type::Integer => {
                        Type::Integer
                    }
                    (Some(left), Some(right)) => Type::Number(
                        left.times(&right, if dividing { -1 } else { 1 })
                            .map_err(|why| here(TypeErrorKind::InvalidUnit(why)))?,
                    ),
                    _ => Type::Any,
                }
            }
            Expression::Negate { operand, .. } => {
                let value = self.numeric(operand, &child("operand"))?;
                scaled(&value).map_err(here)?;
                value
            }
            Expression::Abs { operand, .. } => {
                let value = self.numeric(operand, &child("operand"))?;
                averaged(&value).map_err(here)?;
                value
            }
            Expression::Floor { operand, step, .. } | Expression::Ceil { operand, step, .. } => {
                let value = self.numeric(operand, &child("operand"))?;
                rounded(&value).map_err(here)?;
                match step {
                    None => match value {
                        Type::Number(unit) if unit.is_plain() => Type::Integer,
                        other => other,
                    },
                    // A whole step's multiples are whole.
                    Some(step) => {
                        let step = self.numeric(step, &child("step"))?;
                        rounded(&step).map_err(here)?;
                        match same_unit("rounds", &value, &step).map_err(here)? {
                            Type::Number(unit) if unit.is_plain() && step == Type::Integer => {
                                Type::Integer
                            }
                            other => other,
                        }
                    }
                }
            }
            Expression::Min { operands, .. } | Expression::Max { operands, .. } => {
                let mut result = Type::Null;
                for (index, operand) in operands.iter().enumerate() {
                    let found = self.numeric(operand, &item(index))?;
                    result = same_unit("compares", &result, &found).map_err(|kind| TypeError {
                        path: item(index),
                        kind,
                    })?;
                }
                result
            }
            Expression::Round { operand, step, .. } => {
                let value = self.numeric(operand, &child("operand"))?;
                let step = self.numeric(step, &child("step"))?;
                for operand in [&value, &step] {
                    rounded(operand).map_err(here)?;
                }
                same_unit("rounds", &value, &step).map_err(here)?
            }
            Expression::Sqrt { operand, .. } => match self.numeric(operand, &child("operand"))? {
                Type::Integer => Type::NUMBER,
                Type::Number(unit) => Type::Number(
                    unit.sqrt()
                        .ok_or_else(|| here(TypeErrorKind::NoSquareRoot(unit)))?,
                ),
                other => other,
            },
            Expression::Power { base, exponent, .. } => {
                let found = self.numeric(base, &child("base"))?;
                self.plain(exponent, &child("exponent"))?;
                scaled(&found).map_err(here)?;
                match found {
                    Type::Integer => Type::NUMBER,
                    Type::Number(unit) if !unit.is_plain() => Type::Number(
                        unit.raised(literal_exponent(exponent))
                            .map_err(|why| here(TypeErrorKind::Undefined(why)))?,
                    ),
                    other => other,
                }
            }
            Expression::Exp { operand, .. }
            | Expression::Ln { operand, .. }
            | Expression::Log10 { operand, .. } => {
                self.plain(operand, &child("operand"))?;
                Type::NUMBER
            }
            Expression::Sin { operand, .. }
            | Expression::Cos { operand, .. }
            | Expression::Tan { operand, .. } => {
                self.angle(operand, &child("operand"))?;
                Type::NUMBER
            }
            Expression::Atan2 { y, x, .. } => {
                let y = self.numeric(y, &child("y"))?;
                let x = self.numeric(x, &child("x"))?;
                same_unit("combines", &y, &x).map_err(here)?;
                Type::Number(Unit::RADIAN)
            }
            Expression::ConvertSlope {
                operand, from, to, ..
            } => {
                if *from == SlopeForm::Angle {
                    self.angle(operand, &child("operand"))?;
                } else {
                    self.plain(operand, &child("operand"))?;
                }
                if *to == SlopeForm::Angle {
                    Type::Number(Unit::RADIAN)
                } else {
                    Type::NUMBER
                }
            }
            Expression::InUnit { operand, unit, .. } => {
                let (_, target) =
                    parse_unit(unit).map_err(|why| here(TypeErrorKind::InvalidUnit(why)))?;
                let found = self.numeric(operand, &child("operand"))?;
                if let Some(own) = found.unit()
                    && own != target
                {
                    return Err(here(TypeErrorKind::UnitMismatch {
                        operation: "restates",
                        left: target,
                        right: own,
                    }));
                }
                Type::Number(target)
            }
            Expression::Aggregate {
                function,
                over,
                value,
                ..
            } => self.members(expression, over, path)?.aggregated(
                *function,
                value.as_deref(),
                &child("value"),
            )?,
            Expression::Pairs {
                function,
                over,
                by,
                value,
                ..
            } => {
                let scoped = self.members(expression, over, path)?;
                scoped.numeric(by, &child("by"))?;
                scoped.aggregated(*function, value.as_deref(), &child("value"))?
            }
            // Within a pair's value (`Expression::validate` refuses them
            // elsewhere), read of the other member of the same list.
            Expression::Previous { operand, .. } | Expression::Next { operand, .. } => {
                self.check(operand, &child("operand"))?
            }
            Expression::Argmin {
                over, by, value, ..
            }
            | Expression::Argmax {
                over, by, value, ..
            } => {
                let scoped = self.members(expression, over, path)?;
                scoped.numeric(by, &child("by"))?;
                scoped.check(value, &child("value"))?
            }
            Expression::RuleOutcome { .. } | Expression::Selected { .. } => Type::Boolean,
            Expression::FindingCount { .. } => Type::Integer,
            Expression::Deviation { .. } => Type::NUMBER,
            Expression::Concat { operands, .. } => {
                for (index, operand) in operands.iter().enumerate() {
                    self.text(operand, &item(index))?;
                }
                Type::Text
            }
            Expression::Length { operand, .. } => {
                self.text(operand, &child("operand"))?;
                Type::Integer
            }
            Expression::Lower { operand, .. }
            | Expression::Upper { operand, .. }
            | Expression::Trim { operand, .. } => {
                self.text(operand, &child("operand"))?;
                Type::Text
            }
            Expression::Extract {
                operand,
                pattern,
                case_sensitive,
                ..
            } => {
                crate::comparison::extraction(pattern, *case_sensitive)
                    .map_err(|why| here(TypeErrorKind::InvalidPattern(why.to_string())))?;
                self.text(operand, &child("operand"))?;
                Type::Text
            }
            Expression::DaysBetween { from, to, .. } => {
                let left = self.temporal(from, &child("from"))?;
                let right = self.temporal(to, &child("to"))?;
                if matches!(
                    (&left, &right),
                    (Type::Date, Type::DateTime) | (Type::DateTime, Type::Date)
                ) {
                    return Err(here(TypeErrorKind::Mismatch { left, right }));
                }
                Type::Integer
            }
            Expression::AddMonths {
                operand, months, ..
            } => {
                let found = self.temporal(operand, &child("operand"))?;
                self.plain(months, &child("months"))?;
                found
            }
            Expression::ToNumber { operand, .. } => {
                self.text(operand, &child("operand"))?;
                Type::NUMBER
            }
        })
    }

    fn boolean(&self, expression: &Expression, path: &str) -> Result<(), TypeError> {
        match self.check(expression, path)? {
            Type::Boolean | Type::Null | Type::Any => Ok(()),
            other => Err(TypeError {
                path: path.to_owned(),
                kind: TypeErrorKind::NotBoolean(other),
            }),
        }
    }

    fn numeric(&self, expression: &Expression, path: &str) -> Result<Type, TypeError> {
        let found = self.check(expression, path)?;
        if found.is_numeric() {
            Ok(found)
        } else {
            Err(TypeError {
                path: path.to_owned(),
                kind: TypeErrorKind::NotNumeric(found),
            })
        }
    }

    /// A date or date-time, or a value whose type is known only when read.
    fn temporal(&self, expression: &Expression, path: &str) -> Result<Type, TypeError> {
        let found = self.check(expression, path)?;
        if matches!(found, Type::Date | Type::DateTime | Type::Null | Type::Any) {
            Ok(found)
        } else {
            Err(TypeError {
                path: path.to_owned(),
                kind: TypeErrorKind::NotTemporal(found),
            })
        }
    }

    /// A number without a unit, or one known only when read.
    fn plain(&self, expression: &Expression, path: &str) -> Result<Type, TypeError> {
        let found = self.numeric(expression, path)?;
        if found.unit().is_some_and(|unit| !unit.is_plain()) {
            return Err(TypeError {
                path: path.to_owned(),
                kind: TypeErrorKind::Expected {
                    expected: Type::NUMBER,
                    found,
                },
            });
        }
        Ok(found)
    }

    fn text(&self, expression: &Expression, path: &str) -> Result<(), TypeError> {
        let found = self.check(expression, path)?;
        if found.is_textual() {
            Ok(())
        } else {
            Err(TypeError {
                path: path.to_owned(),
                kind: TypeErrorKind::NotText(found),
            })
        }
    }

    fn angle(&self, expression: &Expression, path: &str) -> Result<(), TypeError> {
        match self.check(expression, path)? {
            Type::Null | Type::Any => Ok(()),
            Type::Number(unit) if unit == Unit::RADIAN => Ok(()),
            other => Err(TypeError {
                path: path.to_owned(),
                kind: TypeErrorKind::NotAngle(other),
            }),
        }
    }
}

/// The number an exponent states as a literal, or as a negated one, as the
/// text form writes `-2`; `None` for any other expression.
pub(super) fn literal_exponent(exponent: &Expression) -> Option<f64> {
    match exponent {
        Expression::Literal {
            value: ScalarValue::Number { value },
            ..
        } => Some(*value),
        // One past 2^53 leaves no unit exponent either way.
        #[allow(clippy::cast_precision_loss)]
        Expression::Literal {
            value: ScalarValue::Integer { value },
            ..
        } => Some(*value as f64),
        Expression::Negate { operand, .. } => literal_exponent(operand).map(|value| -value),
        _ => None,
    }
}

fn joined(left: &Type, right: Type, path: &str) -> Result<Type, TypeError> {
    join(left, &right).ok_or_else(|| TypeError {
        path: path.to_owned(),
        kind: match (left.unit(), right.unit()) {
            (Some(left), Some(right)) if left == right => {
                TypeErrorKind::Undefined(left.compared(&right).err().unwrap_or_else(|| {
                    message!("it combines {left} and {right}, which differ", left, right)
                }))
            }
            (Some(left), Some(right)) => TypeErrorKind::UnitMismatch {
                operation: "combines",
                left,
                right,
            },
            _ => TypeErrorKind::Mismatch {
                left: left.clone(),
                right,
            },
        },
    })
}

/// The declared type of the key column `key` of `table` whose rows state
/// steps: a number.
fn stepped_key<'t>(
    columns: &'t BTreeMap<String, Type>,
    table: &str,
    key: &str,
) -> Result<&'t Type, TypeErrorKind> {
    match columns.get(key) {
        None => Err(TypeErrorKind::Unknown(message!(
            "table `{table}` has no key column `{key}`",
            table,
            key
        ))),
        Some(found @ (Type::Integer | Type::Number(_) | Type::Any)) => Ok(found),
        Some(other) => Err(TypeErrorKind::NotNumeric(other.clone())),
    }
}

/// The type of `+`, `−`, `min`, `max` or `round` over two numeric types,
/// `operation` naming it in an error.
/// The declared type of the key column `key_column` of `table` that a key
/// is interpolated along: a number.
fn interpolated_key<'t>(
    columns: &'t BTreeMap<String, Type>,
    table: &str,
    key_column: &str,
) -> Result<&'t Type, TypeErrorKind> {
    match columns.get(key_column) {
        None => Err(TypeErrorKind::Unknown(message!(
            "table `{table}` has no column `{key_column}`",
            table,
            key_column
        ))),
        Some(found @ (Type::Integer | Type::Number(_) | Type::Any)) => {
            averaged(found)?;
            Ok(found)
        }
        Some(other) => Err(TypeErrorKind::NotNumeric(other.clone())),
    }
}

/// The type of a value interpolated in a column of `declared` type: a
/// number of its unit, whole numbers included.
fn interpolated(declared: Type) -> Result<Type, TypeErrorKind> {
    match declared {
        Type::Integer => Ok(Type::NUMBER),
        Type::Number(_) | Type::Any => {
            averaged(&declared)?;
            Ok(declared)
        }
        other => Err(TypeErrorKind::NotNumeric(other)),
    }
}

/// The type of a sum (`adding`) or difference of two numeric types.
fn summed(adding: bool, left: &Type, right: &Type) -> Result<Type, TypeErrorKind> {
    let found = same_unit(if adding { "adds" } else { "subtracts" }, left, right)?;
    // An operand known only when read is of the other's unit.
    let known = |own: &Type, other: &Type| {
        own.unit()
            .or_else(|| other.unit().map(Unit::dimensional))
            .filter(|_| found.unit().is_some())
    };
    let (Some(left), Some(right)) = (known(left, right), known(right, left)) else {
        return Ok(found);
    };
    let unit = if adding {
        left.added(&right)
    } else {
        left.subtracted(&right)
    }
    .map_err(TypeErrorKind::Undefined)?;
    Ok(match found {
        Type::Number(_) => Type::Number(unit),
        other => other,
    })
}

/// Refuses a value no product, negation or sum over members takes
/// ([`Unit::scaled`]).
fn scaled(value: &Type) -> Result<(), TypeErrorKind> {
    defined(value, Unit::scaled)
}

/// Refuses a value not rounded to a step ([`Unit::rounded`]).
fn rounded(value: &Type) -> Result<(), TypeErrorKind> {
    defined(value, Unit::rounded)
}

/// Refuses a value no mean and no magnitude takes ([`Unit::logarithmic`]).
fn averaged(value: &Type) -> Result<(), TypeErrorKind> {
    defined(value, Unit::logarithmic)
}

fn defined(value: &Type, operation: fn(&Unit) -> Result<(), String>) -> Result<(), TypeErrorKind> {
    match value.unit() {
        Some(unit) => operation(&unit).map_err(TypeErrorKind::Undefined),
        None => Ok(()),
    }
}

fn same_unit(operation: &'static str, left: &Type, right: &Type) -> Result<Type, TypeErrorKind> {
    match (left.unit(), right.unit()) {
        (Some(left_unit), Some(right_unit)) if left_unit != right_unit => {
            Err(TypeErrorKind::UnitMismatch {
                operation,
                left: left_unit,
                right: right_unit,
            })
        }
        // Added and subtracted units are combined by `summed`.
        (Some(left_unit), Some(right_unit)) if !matches!(operation, "adds" | "subtracts") => {
            let unit = left_unit
                .compared(&right_unit)
                .map_err(TypeErrorKind::Undefined)?;
            Ok(match join(left, right) {
                Some(Type::Number(_)) => Type::Number(unit),
                Some(joined) => joined,
                None => Type::Any,
            })
        }
        _ => Ok(match (left, right) {
            // A leaf known only when read takes the other operand's unit.
            (Type::Any, other) | (other, Type::Any) if other.unit().is_some() => other.clone(),
            _ => join(left, right).unwrap_or(Type::Any),
        }),
    }
}

/// Whether `operator` may compare values of these types.
fn comparable(
    operator: ExpressionComparison,
    left: &Type,
    right: &Type,
) -> Result<(), TypeErrorKind> {
    use ExpressionComparison as C;
    use Type as T;
    if left.is_loose() || right.is_loose() {
        return Ok(());
    }
    let mismatch = || TypeErrorKind::Mismatch {
        left: left.clone(),
        right: right.clone(),
    };
    match operator {
        C::Like | C::Matches | C::Contains => {
            if !left.is_textual() {
                return Err(TypeErrorKind::NotText(left.clone()));
            }
            if !right.is_textual() {
                return Err(TypeErrorKind::NotText(right.clone()));
            }
            Ok(())
        }
        ordered => match (left.unit(), right.unit()) {
            (Some(left), Some(right)) if left != right => Err(TypeErrorKind::UnitMismatch {
                operation: "compares",
                left,
                right,
            }),
            (Some(left), Some(right)) => left
                .compared(&right)
                .map(drop)
                .map_err(TypeErrorKind::Undefined),
            _ => match (left, right) {
                (T::Boolean, T::Boolean) if matches!(ordered, C::Equals | C::NotEquals) => Ok(()),
                (T::Date, T::Date)
                | (T::DateTime, T::DateTime)
                | (T::Text | T::Enum(_), T::Text | T::Enum(_)) => Ok(()),
                _ => Err(mismatch()),
            },
        },
    }
}

fn pattern(operator: ExpressionComparison, text: &str, case_sensitive: bool) -> Result<(), String> {
    let source = if operator == ExpressionComparison::Like {
        crate::wildcard_regex(text)?
    } else {
        format!("^(?:{text})$")
    };
    regex::RegexBuilder::new(&source)
        .case_insensitive(!case_sensitive)
        .build()
        .map(drop)
        .map_err(|error| axioval_ir::wording::quoted(&error))
}
