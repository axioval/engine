//! `coordinate-consistency`: the sources of a federation share one
//! coordinate system.
//!
//! Discipline models are coordinated in one frame: the same map conversion,
//! true north, world frame and site. This capability compares every source's
//! coordinate system ([`CoordinateSystemServiceHandle`]) with one reference
//! source's, within explicit tolerances, and reports each source that differs
//! as a finding against that source.
//!
//! Nothing a source leaves unstated is assumed to agree. A source without a
//! map conversion is not georeferenced: unless the rule requires one
//! (`require_map_conversion`, then a finding), it is not evaluated, since
//! whether it shares the reference's georeference is unknown. The same
//! comparison decides whether a host may put several sources' geometry into
//! one frame ([`CoordinateConsistency::shares_frame`]).

use axioval_ir::wording::Listed as _;
use std::sync::LazyLock;

use axioval_engine::template::Template;
use axioval_engine::{
    CapabilityEvaluation, CompiledRule, CoordinateFrame, MapConversion, NotEvaluatedReason,
    ParameterDescriptor, RuleCapability, RuleContext, SitePlacement, SourceCoordinateSystem,
    SourceDisciplines,
};
use axioval_ir::SourceId;

mod measured;
#[cfg(feature = "parity-reference")]
pub(crate) mod reference;
mod template;

pub(crate) use measured::CoordinateMeasures;

use crate::comparison::{distance, plan_angle, rotation};
use crate::limits::{longer, wider};
use crate::support::{Unavailable, sources};

/// How far two coordinate systems may differ and still agree.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CoordinateTolerance {
    length_metres: f64,
    angle_radians: f64,
    scale: f64,
}

impl Default for CoordinateTolerance {
    /// One millimetre, a hundredth of a degree, and an identical scale.
    fn default() -> Self {
        Self {
            length_metres: 0.001,
            angle_radians: 0.01_f64.to_radians(),
            scale: 0.0,
        }
    }
}

impl CoordinateTolerance {
    /// Tolerances for lengths (metres), angles (radians) and the map scale
    /// (absolute difference).
    ///
    /// # Errors
    ///
    /// A tolerance that is negative or not finite.
    pub fn try_new(length_metres: f64, angle_radians: f64, scale: f64) -> Result<Self, String> {
        for (name, value) in [
            ("length", length_metres),
            ("angle", angle_radians),
            ("scale", scale),
        ] {
            if !value.is_finite() || value < 0.0 {
                return Err(message!(
                    "the {name} tolerance must be finite and not negative",
                    name
                ));
            }
        }
        Ok(Self {
            length_metres,
            angle_radians,
            scale,
        })
    }
}

/// One statement of a coordinate system.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum CoordinateAspect {
    /// The frame model coordinates are stated in.
    WorldFrame,
    /// The plan direction of true north.
    TrueNorth,
    /// The map conversion and its target system.
    MapConversion,
    /// The site's placement.
    Site,
}

impl CoordinateAspect {
    /// Whether geometry stated in two sources' coordinates is in one frame
    /// only when this aspect agrees.
    #[must_use]
    pub fn places_geometry(self) -> bool {
        matches!(self, Self::WorldFrame | Self::MapConversion)
    }
}

/// How one source's coordinate system relates to a reference's.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CoordinateConsistency {
    /// Statements that surely differ beyond the tolerance, described.
    pub differences: Vec<(CoordinateAspect, String)>,
    /// Statements that cannot be compared, with the reason.
    pub unknown: Vec<(CoordinateAspect, String)>,
    /// Whether the reference and the other source state a map conversion.
    pub georeferenced: (bool, bool),
}

impl CoordinateConsistency {
    /// Whether geometry stated in the two sources' model coordinates lies in
    /// one frame: their world frames and map conversions agree, or neither
    /// states a map conversion and their world frames agree. Otherwise, why
    /// not.
    ///
    /// Two sources without a map conversion are taken to share their model
    /// coordinates; true north and the site do not move geometry.
    ///
    /// # Errors
    ///
    /// Why the frames are not known to be one, every reason joined.
    pub fn shares_frame(&self) -> Result<(), String> {
        let blocking: Vec<&str> = self
            .differences
            .iter()
            .chain(&self.unknown)
            .filter(|(aspect, _)| aspect.places_geometry())
            .map(|(_, reason)| reason.as_str())
            .collect();
        if !blocking.is_empty() {
            return Err(blocking.listed("; "));
        }
        match self.georeferenced {
            (true, false) => Err("only the reference states a map conversion".into()),
            (false, true) => Err("only this source states a map conversion".into()),
            _ => Ok(()),
        }
    }
}

/// How one statement of two coordinate systems compares.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Compared<T> {
    /// Both state it: how far apart they are.
    Both(T),
    /// Neither states it, and that is no unknown.
    Neither,
    /// It cannot be compared, and why.
    Unknown(String),
}

/// How far apart two frames are: the shift of their origins in metres and
/// the turn of their axes in radians.
fn frame_apart(a: &CoordinateFrame, b: &CoordinateFrame) -> (f64, f64) {
    (
        distance(a.origin_metres(), b.origin_metres()),
        rotation(a.axes(), b.axes()),
    )
}

/// The world frames' shift and turn; one or neither stated is unknown.
pub(crate) fn world_frames(
    reference: &SourceCoordinateSystem,
    other: &SourceCoordinateSystem,
) -> Compared<(f64, f64)> {
    match (reference.world(), other.world()) {
        (Some(a), Some(b)) => Compared::Both(frame_apart(a, b)),
        (a, b) => Compared::Unknown(message!(
            "the world frame is {is_some}",
            is_some = one_sided(a.is_some(), b.is_some())
        )),
    }
}

/// The turn of true north; neither stating it is no unknown.
pub(crate) fn true_norths(
    reference: &SourceCoordinateSystem,
    other: &SourceCoordinateSystem,
) -> Compared<f64> {
    match (reference.true_north(), other.true_north()) {
        (Some(a), Some(b)) => Compared::Both(plan_angle(a, b)),
        (None, None) => Compared::Neither,
        (a, b) => Compared::Unknown(message!(
            "true north is {is_some}",
            is_some = one_sided(a.is_some(), b.is_some())
        )),
    }
}

/// The site placements' shift and turn; both stating none is no unknown.
pub(crate) fn sites(
    reference: &SourceCoordinateSystem,
    other: &SourceCoordinateSystem,
) -> Compared<(f64, f64)> {
    match (reference.site(), other.site()) {
        (SitePlacement::Stated(a), SitePlacement::Stated(b)) => Compared::Both(frame_apart(a, b)),
        (SitePlacement::Absent, SitePlacement::Absent) => Compared::Neither,
        (SitePlacement::Unknown(reason), _) => Compared::Unknown(message!(
            "the reference's site placement is unknown: {reason}",
            reason
        )),
        (_, SitePlacement::Unknown(reason)) => {
            Compared::Unknown(message!("the site placement is unknown: {reason}", reason))
        }
        (a, _) => Compared::Unknown(message!(
            "a site is {matches}",
            matches = one_sided(
                matches!(a, SitePlacement::Stated(_)),
                !matches!(a, SitePlacement::Stated(_))
            )
        )),
    }
}

/// How two map conversions compare.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct MapsCompared {
    /// Whether their target systems differ.
    pub(crate) target_differs: bool,
    /// The shift of their offsets in metres, or why it cannot be measured.
    pub(crate) shift: Compared<f64>,
    /// The turn of their map x axes, in radians.
    pub(crate) turn: f64,
    /// The absolute difference of their scales.
    pub(crate) scale: f64,
}

/// Compares two map conversions statement by statement.
pub(crate) fn map_conversions(a: &MapConversion, b: &MapConversion) -> MapsCompared {
    let shift = match (a.offset_metres(), b.offset_metres()) {
        (Some(x), Some(y)) => Compared::Both(distance(x, y)),
        // Identical statements in one unit are equal whatever the unit.
        #[allow(clippy::float_cmp)] // Identical statements, not measurements.
        _ if a.offset() == b.offset() && a.metres_per_map_unit() == b.metres_per_map_unit() => {
            Compared::Both(0.0)
        }
        _ => Compared::Unknown(
            "the map unit is not stated exactly, so the map offsets cannot be compared in metres"
                .into(),
        ),
    };
    MapsCompared {
        target_differs: a.target() != b.target(),
        shift,
        turn: plan_angle(a.x_axis(), b.x_axis()),
        scale: (a.scale() - b.scale()).abs(),
    }
}

/// Compares `other`'s coordinate system with `reference`'s, statement by
/// statement, within `tolerance`. A difference is reported only when it
/// exceeds the tolerance; a statement one side makes and the other does not
/// is unknown, never agreement or difference, except the map conversion,
/// whose presence is reported in [`CoordinateConsistency::georeferenced`].
pub fn compare_coordinate_systems(
    reference: &SourceCoordinateSystem,
    other: &SourceCoordinateSystem,
    tolerance: CoordinateTolerance,
) -> CoordinateConsistency {
    let mut result = CoordinateConsistency {
        georeferenced: (reference.map().is_some(), other.map().is_some()),
        ..CoordinateConsistency::default()
    };
    frames(
        CoordinateAspect::WorldFrame,
        "world frame",
        world_frames(reference, other),
        tolerance,
        &mut result,
    );
    match true_norths(reference, other) {
        Compared::Both(angle) if beyond(wider, angle, tolerance.angle_radians) => {
            result.differences.push((
                CoordinateAspect::TrueNorth,
                message!("true north turned by {angle}", angle = degrees(angle)),
            ));
        }
        Compared::Unknown(reason) => result.unknown.push((CoordinateAspect::TrueNorth, reason)),
        _ => {}
    }
    if let (Some(a), Some(b)) = (reference.map(), other.map()) {
        maps(a, b, tolerance, &mut result);
    }
    frames(
        CoordinateAspect::Site,
        "site placement",
        sites(reference, other),
        tolerance,
        &mut result,
    );
    result
}

/// Whether `value` surely lies beyond `limit`, as `compared` compares them.
fn beyond(compared: fn((f64, f64), f64) -> Option<bool>, value: f64, limit: f64) -> bool {
    compared((value, value), limit) == Some(true)
}

fn one_sided(reference: bool, other: bool) -> &'static str {
    match (reference, other) {
        (true, false) => "stated only by the reference",
        (false, true) => "stated only by this source",
        _ => "stated by neither source",
    }
}

fn metres(value: f64) -> String {
    axioval_ir::wording::quantity(format!("{value:.4}"), "m")
}

fn degrees(radians: f64) -> String {
    axioval_ir::wording::attached(format!("{:.4}", radians.to_degrees()), "°")
}

fn frames(
    aspect: CoordinateAspect,
    name: &str,
    compared: Compared<(f64, f64)>,
    tolerance: CoordinateTolerance,
    result: &mut CoordinateConsistency,
) {
    let (shift, turn) = match compared {
        Compared::Both(apart) => apart,
        Compared::Neither => return,
        Compared::Unknown(reason) => {
            result.unknown.push((aspect, reason));
            return;
        }
    };
    if beyond(longer, shift, tolerance.length_metres) {
        result.differences.push((
            aspect,
            message!("{name} moved by {shift}", name, shift = metres(shift)),
        ));
    }
    if beyond(wider, turn, tolerance.angle_radians) {
        result.differences.push((
            aspect,
            message!("{name} turned by {turn}", name, turn = degrees(turn)),
        ));
    }
}

fn maps(
    a: &MapConversion,
    b: &MapConversion,
    tolerance: CoordinateTolerance,
    result: &mut CoordinateConsistency,
) {
    let aspect = CoordinateAspect::MapConversion;
    let compared = map_conversions(a, b);
    if compared.target_differs {
        let name = |map: &MapConversion| map.target().unwrap_or("(unnamed)").to_owned();
        result.differences.push((
            aspect,
            message!(
                "map target `{name}` instead of `{name_2}`",
                name = name(b),
                name_2 = name(a)
            ),
        ));
    }
    match compared.shift {
        Compared::Both(shift) if beyond(longer, shift, tolerance.length_metres) => {
            // A unit the source did not state is named as the default
            // it is, never presented as stated.
            let default = match (a.map_unit_by_default(), b.map_unit_by_default()) {
                (false, false) => "",
                (true, true) => " (both map units are the standard's default, not stated)",
                (true, false) => {
                    " (the reference's map unit is the standard's default, not stated)"
                }
                (false, true) => " (this source's map unit is the standard's default, not stated)",
            };
            result.differences.push((
                aspect,
                message!(
                    "map offset moved by {shift}{default}",
                    shift = metres(shift),
                    default
                ),
            ));
        }
        Compared::Unknown(reason) => result.unknown.push((aspect, reason)),
        _ => {}
    }
    if beyond(wider, compared.turn, tolerance.angle_radians) {
        result.differences.push((
            aspect,
            message!(
                "map rotation turned by {turn}",
                turn = degrees(compared.turn)
            ),
        ));
    }
    if beyond(wider, compared.scale, tolerance.scale) {
        result.differences.push((
            aspect,
            message!(
                "map scale {scale} instead of {scale_2}",
                scale = b.scale(),
                scale_2 = a.scale()
            ),
        ));
    }
}

/// Requires every source of the run to share the reference source's
/// coordinate system.
///
/// The reference is the one source of discipline `reference`, or, without
/// it, the first source in identity order. Each other source's world frame,
/// true north, map conversion (target system, offset, rotation and scale)
/// and site placement are compared with the reference's within
/// `length_tolerance` (metres, default 0.001), `angle_tolerance` (degrees,
/// default 0.01) and `scale_tolerance` (default 0); a source that differs is
/// a finding naming it and every difference. A statement only one of the two
/// makes, a map unit that is not known exactly and an unreadable coordinate
/// system leave the source not evaluated. A source without a map conversion
/// is a finding with `require_map_conversion`, and not evaluated otherwise.
///
/// It runs as a template ([`axioval_engine::template`]): the reference read
/// once per rule (`coordinate_reference`), then each source judged by the
/// differences its coordinate system shows (`coordinate_differences`),
/// their words joined into one finding.
pub struct CoordinateConsistencyCheck;

static TEMPLATE: LazyLock<Template> = LazyLock::new(template::template);

/// The plans of the rules bound to it, kept across runs.
static PLANS: crate::templates::Plans = crate::templates::Plans::new();

impl RuleCapability for CoordinateConsistencyCheck {
    /// Nothing of a mesh (#448): the coordinate systems are those the
    /// sources state, read through the coordinate-system service.
    fn geometry_reach(
        &self,
        _rule: &axioval_engine::CompiledRule,
    ) -> axioval_engine::GeometryReach {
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

/// The reference source of `context`'s run, and every other source, in
/// identity order: the one source of `discipline`, or, without one, the
/// first source. Fewer than two sources, a discipline no source or several
/// sources declare, and a discipline without the run's declared
/// disciplines refuse.
///
/// # Errors
///
/// Why there is no one reference, for its reason.
pub(crate) fn reference_source(
    context: &RuleContext<'_>,
    discipline: Option<&str>,
) -> Result<(SourceId, Vec<SourceId>), Unavailable> {
    let all: Vec<SourceId> = sources(context).into_iter().collect();
    if all.len() < 2 {
        return Err((
            NotEvaluatedReason::IncompleteEvidence,
            message!(
                "the run checks {all_count} source(s); coordinate consistency compares at least two",
                all_count = all.len()
            ),
        ));
    }
    let reference = match discipline {
        None => all[0].clone(),
        Some(discipline) => {
            let Some(disciplines) = context.services.get::<SourceDisciplines>() else {
                return Err((
                    NotEvaluatedReason::MissingService,
                    "source disciplines are not available outside an evidence session".into(),
                ));
            };
            let mut found = Vec::new();
            let mut undeclared = 0_usize;
            for source in &all {
                match disciplines.of(source).map(axioval_ir::Discipline::as_str) {
                    Some(declared) if declared == discipline => found.push(source.clone()),
                    Some(_) => {}
                    None => undeclared += 1,
                }
            }
            match <[SourceId; 1]>::try_from(found) {
                Ok([source]) => source,
                Err(found) if found.is_empty() && undeclared > 0 => {
                    return Err((
                        NotEvaluatedReason::NotRecorded,
                        message!(
                            "no source declares discipline `{discipline}`, and {undeclared} declare none",
                            discipline,
                            undeclared
                        ),
                    ));
                }
                Err(found) if found.is_empty() => {
                    return Err((
                        NotEvaluatedReason::IncompleteEvidence,
                        message!(
                            "no source of discipline `{discipline}` is checked",
                            discipline
                        ),
                    ));
                }
                Err(found) => {
                    return Err((
                        NotEvaluatedReason::InvalidEvidence,
                        message!(
                            "{found_count} sources declare discipline `{discipline}`; the reference is one",
                            found_count = found.len(),
                            discipline
                        ),
                    ));
                }
            }
        }
    };
    let others = all
        .into_iter()
        .filter(|source| *source != reference)
        .collect();
    Ok((reference, others))
}

#[cfg(test)]
mod tests {
    use axioval_engine::MetricDirection;
    use axioval_ir::Evidence;

    use super::*;

    fn source() -> SourceId {
        SourceId::new("test", "a").unwrap()
    }

    fn frame(origin: [f64; 3]) -> CoordinateFrame {
        let axis = |v| MetricDirection::try_new(v).unwrap();
        CoordinateFrame::try_new(
            origin,
            axis([1.0, 0.0, 0.0]),
            axis([0.0, 1.0, 0.0]),
            axis([0.0, 0.0, 1.0]),
        )
        .unwrap()
    }

    fn system(world: [f64; 3], map: Option<f64>) -> SourceCoordinateSystem {
        let map = map.map(|easting| {
            MapConversion::try_new(
                Some("EPSG:25832".into()),
                [easting, 0.0, 0.0],
                [1.0, 0.0],
                1.0,
                Some(1.0),
            )
            .unwrap()
        });
        SourceCoordinateSystem::try_new(
            source(),
            Some(frame(world)),
            None,
            map,
            Evidence::exact(source(), "crs"),
        )
        .unwrap()
        .with_site(SitePlacement::Absent)
    }

    #[test]
    fn frames_are_shared_only_when_world_frame_and_map_agree() {
        let tolerance = CoordinateTolerance::default();
        let same = compare_coordinate_systems(
            &system([0.0; 3], Some(1.0)),
            &system([0.0; 3], Some(1.0)),
            tolerance,
        );
        assert_eq!(
            same,
            CoordinateConsistency {
                georeferenced: (true, true),
                ..CoordinateConsistency::default()
            }
        );
        assert!(same.shares_frame().is_ok());
        let shifted = compare_coordinate_systems(
            &system([0.0; 3], Some(1.0)),
            &system([0.0; 3], Some(2.0)),
            tolerance,
        );
        assert_eq!(
            shifted.differences,
            vec![(
                CoordinateAspect::MapConversion,
                "map offset moved by 1.0000 m".to_owned()
            )]
        );
        assert!(shifted.shares_frame().is_err());
        let local =
            compare_coordinate_systems(&system([0.0; 3], None), &system([0.0; 3], None), tolerance);
        assert!(local.shares_frame().is_ok(), "neither is georeferenced");
        let one_sided = compare_coordinate_systems(
            &system([0.0; 3], Some(1.0)),
            &system([0.0; 3], None),
            tolerance,
        );
        assert!(one_sided.shares_frame().is_err());
    }

    #[test]
    fn a_shift_within_the_tolerance_agrees() {
        let consistency = compare_coordinate_systems(
            &system([0.0; 3], Some(1.0)),
            &system([0.0005, 0.0, 0.0], Some(1.0005)),
            CoordinateTolerance::default(),
        );
        assert!(consistency.differences.is_empty(), "{consistency:?}");
    }
}
