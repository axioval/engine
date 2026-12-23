//! Identifiers that must not repeat within a scope.

use std::sync::LazyLock;

use axioval_engine::template::Template;
use axioval_engine::{
    CapabilityEvaluation, CompiledRule, ParameterDescriptor, RuleCapability, RuleContext,
};

use axioval_ir::wording::Listed as _;
use axioval_ir::{ObjectId, PropertyValue};

use crate::support::{and_more, display};

#[cfg(feature = "parity-reference")]
pub(crate) mod reference;
mod template;

/// Requires a property to be unique among the selected objects of one scope.
///
/// The typical use is a space number. Values are compared after trimming
/// (unless `trim` is `false`) and without regard to case (unless
/// `case_sensitive` is `true`). The scope is one source, since two models of
/// a federation number independently; `across_sources` widens it to the whole
/// project, and a declared `relationship` narrows it to the objects that
/// reach the same related objects, such as the spaces of one storey.
///
/// Numbers and quantities may be compared under a declared tolerance (see
/// `tolerance`, `relative_tolerance` and `decimals`), quantities only with
/// quantities of the same dimension. Rounding to `decimals` sorts values into
/// classes: objects whose values round alike are duplicates of each other.
/// A tolerance is not transitive, so it is judged pair by pair: an object is
/// a duplicate of every other object whose value lies within the tolerance
/// of its own, and its finding counts exactly those; `1.0` and `1.2` under a
/// tolerance of `0.1` are both near `1.1` but not near each other.
///
/// A value known only within bounds, such as an elevation measured on a
/// tessellated body, repeats another only where every value between the
/// bounds does (under a tolerance), and is another only where none does.
/// Else both objects are not evaluated, unless they surely repeat a third.
/// Values measured exactly are one value within the rounding of their
/// coordinates.
///
/// Every object sharing a value gets one finding counting the others and
/// citing the first 20 of them. The first object of a group, which every other
/// one cites first, cites them all; under a tolerance none does, since each
/// object is near others of its own. An
/// object without a value (absent, null or blank) gets a finding of its own
/// unless `require_value` is `false`, in which case it is not compared.
///
/// It runs as a template ([`axioval_engine::template`]): the stated
/// property judged by the group decision `Decision::Unique`.
pub struct UniqueValue;

/// How many objects an open outcome names before it counts the rest.
const NAMED: usize = 3;

/// The `count` objects whose value may be the one judged, each with its value.
pub(crate) fn objects<'a>(
    count: usize,
    others: impl Iterator<Item = (&'a ObjectId, &'a PropertyValue)>,
) -> String {
    let named = others
        .take(NAMED)
        .map(|(object, value)| message!("{object} ({value})", object, value = display(Some(value))))
        .collect::<Vec<_>>()
        .listed(", ");
    and_more(named, count.saturating_sub(NAMED))
}

static TEMPLATE: LazyLock<Template> = LazyLock::new(template::template);

/// The plans of the rules bound to it, kept across runs.
static PLANS: crate::templates::Plans = crate::templates::Plans::new();

impl RuleCapability for UniqueValue {
    /// Reads the model's semantics only; a selector or parameter naming a
    /// measured value or a derived relationship makes the plan's demand
    /// everything regardless (#410).
    fn geometry_reach(&self, _rule: &CompiledRule) -> axioval_engine::GeometryReach {
        axioval_engine::GeometryReach::None
    }

    fn id(&self) -> &'static str {
        template::ID
    }

    fn parameters(&self) -> Vec<ParameterDescriptor> {
        TEMPLATE.parameters.clone()
    }

    fn evaluate(&self, context: &RuleContext<'_>, rule: &CompiledRule) -> CapabilityEvaluation {
        crate::templates::run((&TEMPLATE, &PLANS), context, rule)
    }

    fn template(&self) -> Option<&Template> {
        Some(&TEMPLATE)
    }
}
