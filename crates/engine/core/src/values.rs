//! Values a ruleset derives per object from expressions
//! ([`axioval_ir::contract::ValueDefinition`]), answered as the reserved set
//! [`axioval_ir::VALUE_SET`].
//!
//! Each value is evaluated at most once per object in a run and cached. It
//! reads properties through the run's own resolver, so a value may read
//! stated, measured, classified and other derived values; compilation
//! refuses a cycle. Its evidence cites every read it was computed from.

use axioval_ir::wording::Listed as _;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};

use axioval_ir::contract::{AggregateSource, Expression, ValueDefinition};
use axioval_ir::measured::{MeasuredArgument, MeasuredCall, MeasuredError};
use axioval_ir::{
    Evidence, MAPPED_SET, MEASURED_SET, ObjectId, Property, PropertyValue, VALUE_SET,
};

use crate::concepts::ConceptBindings;
use crate::expression::{ExpressionContext, Leaf, Value, budget, evaluate};
use crate::properties::{
    CompletePropertyAbsenceEvidence, PropertyRequest, PropertyResolution, PropertyResolutionError,
    ResolvedProperty,
};
use crate::{EngineError, OutcomeRefiner, RuleContext};

/// The derived value a measured value or member list named `name` reads of
/// other objects through a property argument (`value=axioval:value/water`).
fn read_by(call: Result<MeasuredCall, MeasuredError>) -> Vec<String> {
    call.map(|call| {
        call.arguments
            .into_values()
            .filter_map(|argument| match argument {
                MeasuredArgument::Property {
                    set: Some(set),
                    name,
                } if set == VALUE_SET => Some(name),
                _ => None,
            })
            .collect()
    })
    .unwrap_or_default()
}

/// The derived values `expression` reads of other objects through the
/// arguments of the measured values and lists it names: read there, so a
/// value reaching itself this way would never end.
fn through_measured(expression: &Expression) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    let mut pending = vec![expression];
    while let Some(node) = pending.pop() {
        match node {
            Expression::Property {
                property_set: Some(set),
                property,
                ..
            } if set == MEASURED_SET => {
                names.extend(read_by(axioval_ir::measured::parse(property)));
            }
            Expression::Aggregate {
                over: AggregateSource::Measured { name },
                ..
            } => names.extend(read_by(axioval_ir::measured::parse_members(name))),
            _ => {}
        }
        pending.extend(node.children());
        if let Some(filter) = node.member_filter() {
            pending.extend(filter.expressions());
        }
    }
    names
}

/// The names of the derived values `expression` reads, as `derived` nodes
/// or properties of [`VALUE_SET`].
#[must_use]
pub(crate) fn references(expression: &Expression) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    let mut pending = vec![expression];
    while let Some(node) = pending.pop() {
        match node {
            Expression::Derived { name, .. } => {
                names.insert(name.clone());
            }
            Expression::Property {
                property_set: Some(set),
                property,
                ..
            } if set == VALUE_SET => {
                names.insert(property.clone());
            }
            _ => {}
        }
        pending.extend(node.children());
        if let Some(filter) = node.member_filter() {
            pending.extend(filter.expressions());
        }
    }
    names
}

/// The ruleset's values in an order where each follows the values it reads.
///
/// # Errors
///
/// [`EngineError::InvalidValue`] for a value reading an undeclared value,
/// or for a cycle, naming it (`a → b → a`).
pub(crate) fn order(
    values: &BTreeMap<String, ValueDefinition>,
) -> Result<Vec<String>, EngineError> {
    fn visit(
        name: &str,
        values: &BTreeMap<String, ValueDefinition>,
        path: &mut Vec<String>,
        done: &mut BTreeSet<String>,
        ordered: &mut Vec<String>,
    ) -> Result<(), EngineError> {
        if done.contains(name) {
            return Ok(());
        }
        if let Some(start) = path.iter().position(|seen| seen == name) {
            let mut cycle: Vec<&str> = path[start..].iter().map(String::as_str).collect();
            cycle.push(name);
            return Err(EngineError::InvalidValue {
                value: path[start].clone(),
                detail: message!(
                    "the values read one another: {cycle}",
                    cycle = cycle.listed(" → ")
                ),
            });
        }
        let definition = &values[name];
        path.push(name.to_owned());
        for read in references(&definition.expression) {
            if !values.contains_key(&read) {
                return Err(EngineError::InvalidValue {
                    value: name.to_owned(),
                    detail: message!(
                        "it reads `{read}`, which the ruleset does not declare",
                        read
                    ),
                });
            }
            visit(&read, values, path, done, ordered)?;
        }
        // One not declared is not evaluated where it is read, as before.
        for read in through_measured(&definition.expression) {
            if values.contains_key(&read) {
                visit(&read, values, path, done, ordered)?;
            }
        }
        path.pop();
        done.insert(name.to_owned());
        ordered.push(name.to_owned());
        Ok(())
    }
    let mut ordered = Vec::new();
    let mut done = BTreeSet::new();
    for name in values.keys() {
        visit(name, values, &mut Vec::new(), &mut done, &mut ordered)?;
    }
    Ok(ordered)
}

/// How a value reads a property: the run's resolver.
pub(crate) type Resolver<'a> =
    dyn Fn(&PropertyRequest) -> Result<PropertyResolution, PropertyResolutionError> + 'a;

/// A value computed for one object: the value and the evidence it rests
/// on, or why it cannot be computed.
pub(crate) type Computed = Result<(Value, Vec<Evidence>), String>;

/// Whether `expression` lists other objects, which only the outcome refiner
/// reaches, itself or in an operand (#609).
fn lists_members(expression: &Expression) -> bool {
    let mut pending = vec![expression];
    while let Some(node) = pending.pop() {
        if matches!(
            node,
            Expression::Aggregate { .. }
                | Expression::Argmin { .. }
                | Expression::Argmax { .. }
                | Expression::Pairs { .. }
        ) {
            return true;
        }
        pending.extend(node.children());
    }
    false
}

/// The run's derived values and their per-object cache.
pub(crate) struct DerivedValues {
    /// Evaluates the values that list other objects.
    refiner: Option<Arc<dyn OutcomeRefiner>>,
    definitions: Arc<BTreeMap<String, Expression>>,
    bindings: Option<ConceptBindings>,
    types: Option<Arc<crate::expression::DeclaredTypes>>,
    catalogues: Option<Arc<crate::Catalogues>>,
    /// Each value computed, with the nodes it took: charged to every
    /// reader as if built for it (#447).
    cache: Mutex<BTreeMap<(ObjectId, String), (Computed, budget::Cost)>>,
}

/// The value expressions of a plan, installed in a run's services, and what
/// evaluates those that list other objects.
#[derive(Clone, Default)]
pub(crate) struct ValueExpressions {
    pub(crate) expressions: Arc<BTreeMap<String, Expression>>,
    pub(crate) refiner: Option<Arc<dyn OutcomeRefiner>>,
}

impl DerivedValues {
    /// Values of `definitions`, binding concepts through `bindings`,
    /// typed as `types` declares and reading `catalogues`, with an empty
    /// cache.
    pub(crate) fn new(
        ValueExpressions {
            expressions: definitions,
            refiner,
        }: ValueExpressions,
        bindings: Option<ConceptBindings>,
        (types, catalogues): (
            Option<Arc<crate::expression::DeclaredTypes>>,
            Option<Arc<crate::Catalogues>>,
        ),
    ) -> Self {
        Self {
            refiner,
            definitions,
            bindings,
            types,
            catalogues,
            cache: Mutex::new(BTreeMap::new()),
        }
    }

    /// The value `name` of `object`, reading through `resolver` and, where it
    /// lists other objects, in `context`, computed
    /// once per run in a budget of its own and charged to every reader as
    /// if built for it ([`budget::built`]): a reader that cannot afford it
    /// is refused it.
    pub(crate) fn compute(
        &self,
        object: &ObjectId,
        name: &str,
        resolver: &Resolver<'_>,
        context: Option<&RuleContext<'_>>,
    ) -> Computed {
        let key = (object.clone(), name.to_owned());
        let cached = self
            .cache
            .lock()
            .ok()
            .and_then(|cache| cache.get(&key).cloned());
        let (computed, cost) = cached.unwrap_or_else(|| {
            let built = budget::built(|| self.build(object, name, resolver, context));
            // Held only to store: a value reading another computes it first.
            if let Ok(mut cache) = self.cache.lock() {
                cache.insert(key, built.clone());
            }
            built
        });
        if budget::charge(cost) {
            computed
        } else {
            Err(crate::expression::Reason::BudgetExhausted.to_string())
        }
    }

    /// The value `name` of `object`, computed now.
    fn build(
        &self,
        object: &ObjectId,
        name: &str,
        resolver: &Resolver<'_>,
        context: Option<&RuleContext<'_>>,
    ) -> Computed {
        match self.definitions.get(name) {
            None => Err(message!("the ruleset declares no value `{name}`", name)),
            Some(expression) => {
                let mut leaves = ObjectReads {
                    values: self,
                    object,
                    resolver,
                    context,
                };
                let path = format!("values.{name}");
                let listed = lists_members(expression)
                    .then(|| {
                        let context = context?;
                        let object = context.project.object(object)?;
                        self.refiner
                            .as_ref()?
                            .evaluate_value(context, expression, &path, object)
                    })
                    .flatten();
                let evaluation = listed.unwrap_or_else(|| evaluate(expression, &path, &mut leaves));
                let evidence = evaluation
                    .reads
                    .iter()
                    .flat_map(|read| read.leaf.evidence.iter().cloned())
                    .collect();
                evaluation
                    .outcome
                    .map(|value| (value, evidence))
                    .map_err(|why| why.to_string())
            }
        }
    }

    /// Answers a request in [`VALUE_SET`].
    pub(crate) fn resolve(
        &self,
        request: &PropertyRequest,
        resolver: &Resolver<'_>,
        context: Option<&RuleContext<'_>>,
    ) -> Result<PropertyResolution, PropertyResolutionError> {
        let origin = format!("{VALUE_SET}/{}", request.property());
        self.answer(request, (request.property(), &origin), (resolver, context))
    }

    /// Answers a request in [`MAPPED_SET`]: the property as the mapping for
    /// the object's source reads it.
    pub(crate) fn resolve_mapped(
        &self,
        request: &PropertyRequest,
        resolver: &Resolver<'_>,
        context: Option<&RuleContext<'_>>,
    ) -> Result<PropertyResolution, PropertyResolutionError> {
        let property = request.property();
        let place = self
            .bindings
            .as_ref()
            .and_then(|bindings| bindings.mapped(property, &request.object_id().source))
            .ok_or(PropertyResolutionError::InvalidRequest)?
            .map_err(|error| PropertyResolutionError::NotRecorded(error.to_string()))?;
        let package = self
            .bindings
            .as_ref()
            .and_then(|bindings| bindings.mapping_at(place));
        let origin = package.map_or_else(
            || format!("{MAPPED_SET}/{property}"),
            |package| {
                format!(
                    "{MAPPED_SET}/{property};mapping={}@{}",
                    package.id, package.version
                )
            },
        );
        let name = crate::roles::mapped_name(place, property);
        self.answer(request, (&name, &origin), (resolver, context))
    }

    /// Answers `request` with the value `name`, whose evidence starts with
    /// `origin`.
    fn answer(
        &self,
        request: &PropertyRequest,
        (name, origin): (&str, &str),
        (resolver, context): (&Resolver<'_>, Option<&RuleContext<'_>>),
    ) -> Result<PropertyResolution, PropertyResolutionError> {
        let object = request.object_id();
        let set = request.property_set().unwrap_or(VALUE_SET);
        let shown = request.property();
        let refused = |why: String| {
            PropertyResolutionError::Incomplete(message!(
                "`{set}` value `{name}` of {object}: {why}",
                set,
                name = shown,
                object,
                why
            ))
        };
        let (value, read) = self
            .compute(object, name, resolver, context)
            .map_err(refused)?;
        let mut locators: Vec<String> = read
            .iter()
            .map(|evidence| evidence.locator.clone())
            .collect();
        locators.sort();
        locators.dedup();
        let locator = [origin, &locators.listed("; ")].join(": ");
        let mut evidence = Evidence::exact(object.source.clone(), locator);
        // A number is exact only where everything it was computed from is:
        // a point computed from an approximation is as approximate as an
        // interval, never inferred exact from its being a point.
        let measured_exactly = read.iter().all(|evidence| evidence.exact);
        let value = match property_value(&value, measured_exactly) {
            Ok(Some(value)) => value,
            Ok(None) => {
                return Ok(PropertyResolution::Absent(
                    CompletePropertyAbsenceEvidence::try_new(request.clone(), evidence)?,
                ));
            }
            Err(why) => return Err(refused(why)),
        };
        // Exact when the value is certain: an interval, or a point computed
        // from an approximation, never is.
        evidence.exact = !matches!(value, PropertyValue::Measured { .. });
        let property = Property::new(set, shown, value)
            .map_err(|_| PropertyResolutionError::InvalidRequest)?
            .with_evidence(evidence);
        Ok(PropertyResolution::Present(ResolvedProperty::try_new(
            request.clone(),
            property,
        )?))
    }
}

/// A computed value as a property states it; `None` for `null`. A number
/// is a quantity or a decimal only where it is a point computed exactly.
fn property_value(value: &Value, exact: bool) -> Result<Option<PropertyValue>, String> {
    Ok(Some(match value {
        Value::Null => return Ok(None),
        Value::Boolean(value) => PropertyValue::Boolean(*value),
        Value::Text(value) | Value::Enum(value) => PropertyValue::String(value.clone()),
        Value::Date(value) => PropertyValue::Date(*value),
        Value::DateTime(value) => PropertyValue::DateTime(*value),
        Value::Number { value, unit } => match unit.dimension()? {
            Some(dimension) if exact && value.is_point() => PropertyValue::Quantity {
                value: value.lower,
                dimension,
            },
            None if exact && value.is_point() => PropertyValue::Decimal(value.lower),
            // A number known only to an interval, or approximately.
            dimension => PropertyValue::Measured {
                lower: value.lower,
                upper: value.upper,
                dimension,
            },
        },
    }))
}

/// Answers a value's leaves for one object through the run's resolver.
struct ObjectReads<'a> {
    values: &'a DerivedValues,
    object: &'a ObjectId,
    resolver: &'a Resolver<'a>,
    context: Option<&'a RuleContext<'a>>,
}

impl ExpressionContext for ObjectReads<'_> {
    fn spend(&mut self) -> bool {
        budget::spend()
    }

    fn property(&mut self, set: Option<&str>, name: &str) -> Leaf {
        if set == Some(VALUE_SET) {
            return self.derived(name);
        }
        let request = match crate::concepts::bind_request(
            self.values.bindings.as_ref(),
            self.object,
            set,
            name,
        ) {
            Ok(request) => request,
            Err((_, why)) => return Leaf::unreadable(why),
        };
        match (self.resolver)(&request) {
            Ok(PropertyResolution::Present(resolved)) => Leaf {
                value: Value::from_read(
                    set,
                    name,
                    &resolved.property().value,
                    resolved.property().rounding,
                ),
                evidence: resolved.property().evidence.iter().cloned().collect(),
            },
            Ok(PropertyResolution::Absent(proof)) => Leaf {
                value: Ok(Value::Null),
                evidence: vec![proof.evidence().clone()],
            },
            Err(error) => Leaf::unreadable(error.to_string()),
        }
    }

    fn parameter(&mut self, name: &str) -> Leaf {
        Leaf::unreadable(message!(
            "a value reads no rule parameter, not `{name}`",
            name
        ))
    }

    fn declared_types(&self) -> Option<&crate::expression::DeclaredTypes> {
        self.values.types.as_deref()
    }

    fn catalogue(&mut self, catalogue: &str, key: &str, column: &str) -> Leaf {
        match &self.values.catalogues {
            Some(catalogues) => catalogues.read(catalogue, key, column, &self.object.source),
            None => Leaf::unreadable(message!(
                "catalogue `{catalogue}` cannot be read here",
                catalogue
            )),
        }
    }

    fn catalogue_at(&mut self, catalogue: &str, key: &str, at: &Value, column: &str) -> Leaf {
        match &self.values.catalogues {
            Some(catalogues) => catalogues.read_at(catalogue, key, at, column, &self.object.source),
            None => Leaf::unreadable(message!(
                "catalogue `{catalogue}` cannot be read here",
                catalogue
            )),
        }
    }

    fn derived(&mut self, name: &str) -> Leaf {
        match self
            .values
            .compute(self.object, name, self.resolver, self.context)
        {
            Ok((value, evidence)) => Leaf {
                value: Ok(value),
                evidence,
            },
            Err(why) => Leaf::unreadable(why),
        }
    }
}

/// The derived value `name` of `object` in the run of `context`, as an expression reads it: the value with its evidence, computed at
/// most once per run.
pub fn derived_value(context: &RuleContext<'_>, object: &ObjectId, name: &str) -> Leaf {
    let services = context.services;
    let (Some(values), Some(resolver)) = (
        services.get::<Arc<DerivedValues>>(),
        services.get::<crate::PropertyResolutionServiceHandle>(),
    ) else {
        return Leaf::unreadable(message!("the run derives no value `{name}`", name));
    };
    match values.compute(
        object,
        name,
        &|request: &PropertyRequest| resolver.resolve(request),
        Some(context),
    ) {
        Ok((value, evidence)) => Leaf {
            value: Ok(value),
            evidence,
        },
        Err(why) => Leaf::unreadable(why),
    }
}
