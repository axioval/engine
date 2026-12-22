//! `reach-overlap`: objects whose reaches overlap in plan keep a least
//! difference in elevation, such as tower cranes whose jibs cross.

use std::sync::LazyLock;

use axioval_engine::template::Template;
use axioval_engine::{
    CapabilityEvaluation, CompiledRule, ParameterDescriptor, RuleCapability, RuleContext,
};

mod measured;
mod template;

pub(crate) use measured::ReachMeasures;

/// Requires every counterpart whose reach overlaps a selected object's in
/// plan to differ from it in elevation by at least
/// `minimum_difference_metres`.
///
/// An object's reach is the disc of the radius it states under
/// `reach_property` about its placement point; its
/// elevation is the length it states under `elevation_property`
/// (`elevation` `property`) or its body's measured top (`top`). Two discs
/// overlap where their centres lie closer than the sum of their radii;
/// touching is no overlap.
///
/// A pair surely overlapping whose elevations surely differ by less is a
/// finding, graded by how much it misses. A pair passes where the discs
/// surely do not overlap, or the elevations surely differ enough, whatever
/// is undecided about the overlap. Anything else is not evaluated: an
/// overlap or a difference straddling its bound, a counterpart the
/// selection leaves undecided, and one whose reach, placement or elevation
/// cannot be read, never passed.
///
/// An object stating no radius or elevation (absent, null or blank) is one
/// `missing value:` finding, checked no further.
///
/// It runs as a template ([`axioval_engine::template`]) over the measured
/// `stated_length` of its own values and the measured list
/// `reach_overlaps`, one item per counterpart whose disc may overlap.
pub struct ReachOverlap;

static TEMPLATE: LazyLock<Template> = LazyLock::new(template::template);

/// The plans of the rules bound to it, kept across runs.
static PLANS: crate::templates::Plans = crate::templates::Plans::new();

impl RuleCapability for ReachOverlap {
    /// The frames of its subjects and counterparts, and the tops of their
    /// bodies.
    fn geometry_reach(&self, rule: &CompiledRule) -> axioval_engine::GeometryReach {
        crate::reach::selected(
            rule,
            &["counterparts"],
            crate::reach::of![ObjectFrameServiceHandle, VerticalExtentServiceHandle],
        )
    }

    fn id(&self) -> &'static str {
        template::ID
    }

    fn parameters(&self) -> Vec<ParameterDescriptor> {
        TEMPLATE.parameters.clone()
    }

    fn grades_deviation(&self) -> bool {
        TEMPLATE.grades
    }

    fn evaluate(&self, context: &RuleContext<'_>, rule: &CompiledRule) -> CapabilityEvaluation {
        crate::templates::run((&TEMPLATE, &PLANS), context, rule)
    }

    fn template(&self) -> Option<&Template> {
        Some(&TEMPLATE)
    }
}
