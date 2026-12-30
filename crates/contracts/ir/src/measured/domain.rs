//! Which objects each measured value and member list is defined for, as
//! data.
//!
//! The authoring catalogue lists the table, so an editor offers a value only
//! where it means something, and the engine leaves an object the source says
//! is of another kind not evaluated by the same table, naming the value, the
//! object's kind and the kinds it is defined for, instead of answering a
//! number that is not the value's (a wall's own height for `clear_height`).
//!
//! A domain is narrower than "any object" only where the value says nothing
//! true of the others: where the measuring service would answer another
//! object with a number of something else, or never answers it. What a rule
//! names itself (the kinds of its levels, the path to its members) needs no
//! domain, and a doubtful value has the wider one.

use crate::wording::Listed as _;
use std::collections::HashMap;
use std::sync::LazyLock;

use serde::{Deserialize, Serialize, Serializer};

use super::{LocalizedText, MeasuredCall, MeasuredDescriptor, en_de};

/// What an object is, in source-neutral terms: the kinds measured values
/// are defined for, as an adapter maps its own vocabulary.
///
/// The first five divide every object; the others are finer, each within
/// one of those ([`Self::within`]). An adapter answers the finest it can
/// tell, and none where its own kind leaves open which it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum ObjectKind {
    /// A physical element: built, installed or placed, occupying space.
    Physical,
    /// A spatial element: a site, building, storey, space or zone.
    Spatial,
    /// A void another element is cut by: an opening or a recess.
    Void,
    /// A virtual element: a boundary drawn where nothing is built.
    Virtual,
    /// Anything else: a group, a system, a grid, an annotation, a type.
    Abstract,
    /// A space or a zone of space: a volume of air, indoors or outdoors.
    Space,
    /// A storey of a building.
    Storey,
    /// A door or gate.
    Door,
    /// A window.
    Window,
    /// A whole stair, or one modelled as a single body.
    Stair,
    /// One flight of a stair.
    StairFlight,
    /// A whole ramp, or one modelled as a single body.
    Ramp,
    /// One flight of a ramp.
    RampFlight,
    /// A slab, or a layer or plate laid as one: a floor, a landing, a
    /// pavement, a ramp or flight modelled as a slab.
    Slab,
    /// An alignment of a road or railway.
    Alignment,
}

/// Kinds of objects, in the order the catalogue lists them.
pub const OBJECT_KINDS: &[ObjectKind] = &[
    ObjectKind::Physical,
    ObjectKind::Spatial,
    ObjectKind::Void,
    ObjectKind::Virtual,
    ObjectKind::Abstract,
    ObjectKind::Space,
    ObjectKind::Storey,
    ObjectKind::Door,
    ObjectKind::Window,
    ObjectKind::Stair,
    ObjectKind::StairFlight,
    ObjectKind::Ramp,
    ObjectKind::RampFlight,
    ObjectKind::Slab,
    ObjectKind::Alignment,
];

impl ObjectKind {
    /// The kind it is a finer kind of; `None` for the five every object is
    /// one of.
    #[must_use]
    pub const fn within(self) -> Option<Self> {
        match self {
            Self::Physical | Self::Spatial | Self::Void | Self::Virtual | Self::Abstract => None,
            Self::Space | Self::Storey => Some(Self::Spatial),
            Self::Door
            | Self::Window
            | Self::Stair
            | Self::StairFlight
            | Self::Ramp
            | Self::RampFlight
            | Self::Slab => Some(Self::Physical),
            Self::Alignment => Some(Self::Abstract),
        }
    }

    /// Whether an object of this kind is one of `kind`.
    #[must_use]
    pub fn is(self, kind: Self) -> bool {
        self == kind || self.within() == Some(kind)
    }

    /// The name of its objects, in the plural.
    #[must_use]
    pub const fn label(self) -> [LocalizedText; 2] {
        match self {
            Self::Physical => en_de("Physical elements", "Bauteile"),
            Self::Spatial => en_de("Spatial elements", "Räumliche Elemente"),
            Self::Void => en_de("Openings", "Öffnungen"),
            Self::Virtual => en_de("Virtual elements", "Virtuelle Elemente"),
            Self::Abstract => en_de("Abstract objects", "Abstrakte Objekte"),
            Self::Space => en_de("Spaces", "Räume"),
            Self::Storey => en_de("Storeys", "Geschosse"),
            Self::Door => en_de("Doors", "Türen"),
            Self::Window => en_de("Windows", "Fenster"),
            Self::Stair => en_de("Stairs", "Treppen"),
            Self::StairFlight => en_de("Stair flights", "Treppenläufe"),
            Self::Ramp => en_de("Ramps", "Rampen"),
            Self::RampFlight => en_de("Ramp flights", "Rampenläufe"),
            Self::Slab => en_de("Slabs", "Decken und Platten"),
            Self::Alignment => en_de("Alignments", "Achsen"),
        }
    }

    /// The name of its objects within a message.
    const fn plural(self) -> &'static str {
        match self {
            Self::Physical => "physical elements",
            Self::Spatial => "spatial elements",
            Self::Void => "openings",
            Self::Virtual => "virtual elements",
            Self::Abstract => "abstract objects",
            Self::Space => "spaces",
            Self::Storey => "storeys",
            Self::Door => "doors",
            Self::Window => "windows",
            Self::Stair => "stairs",
            Self::StairFlight => "stair flights",
            Self::Ramp => "ramps",
            Self::RampFlight => "ramp flights",
            Self::Slab => "slabs",
            Self::Alignment => "alignments",
        }
    }

    /// What its objects are.
    #[must_use]
    pub const fn help(self) -> [LocalizedText; 2] {
        match self {
            Self::Physical => en_de(
                "A physical element: built, installed or placed, occupying space, such as a \
                 wall, a column, furniture or a duct.",
                "Ein Bauteil: gebaut, eingebaut oder aufgestellt, das Raum einnimmt, etwa eine \
                 Wand, eine Stütze, Möbel oder ein Kanal.",
            ),
            Self::Spatial => en_de(
                "A spatial element: a site, building, storey, space or zone.",
                "Ein räumliches Element: ein Grundstück, Gebäude, Geschoss, Raum oder eine Zone.",
            ),
            Self::Void => en_de(
                "A void another element is cut by: an opening or a recess.",
                "Ein Hohlraum, um den ein Bauteil ausgeschnitten ist: eine Öffnung oder Nische.",
            ),
            Self::Virtual => en_de(
                "A virtual element: a boundary drawn where nothing is built.",
                "Ein virtuelles Element: eine Grenze, wo nichts gebaut ist.",
            ),
            Self::Abstract => en_de(
                "Anything else: a group, a system, a grid, an annotation, a type.",
                "Alles andere: eine Gruppe, ein System, ein Raster, eine Beschriftung, ein Typ.",
            ),
            Self::Space => en_de(
                "A space or a zone of space, indoors or outdoors.",
                "Ein Raum oder eine räumliche Zone, innen oder außen.",
            ),
            Self::Storey => en_de("A storey of a building.", "Ein Geschoss eines Gebäudes."),
            Self::Door => en_de("A door or gate.", "Eine Tür oder ein Tor."),
            Self::Window => en_de("A window.", "Ein Fenster."),
            Self::Stair => en_de(
                "A whole stair, or one modelled as a single body.",
                "Eine ganze Treppe, auch eine als ein Körper modellierte.",
            ),
            Self::StairFlight => en_de("One flight of a stair.", "Ein Lauf einer Treppe."),
            Self::Ramp => en_de(
                "A whole ramp, or one modelled as a single body.",
                "Eine ganze Rampe, auch eine als ein Körper modellierte.",
            ),
            Self::RampFlight => en_de("One flight of a ramp.", "Ein Lauf einer Rampe."),
            Self::Slab => en_de(
                "A slab, or a layer or plate laid as one: a floor, a landing, a pavement, a ramp \
                 or flight modelled as a slab.",
                "Eine Decke oder Platte oder eine wie sie verlegte Schicht: ein Boden, ein \
                 Podest, eine Fahrbahn, eine als Platte modellierte Rampe oder ein Lauf.",
            ),
            Self::Alignment => en_de(
                "An alignment of a road or railway.",
                "Eine Achse einer Straße oder Bahnstrecke.",
            ),
        }
    }
}

/// The objects a measured value is defined for. Written in the catalogue as
/// a list of words: `any`, `body`, or its kinds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MeasuredDomain {
    /// Every object: the value reads what any object has or states, or
    /// says in its own terms that an object has none.
    AnyObject,
    /// Every object with a body: the value measures the body, whatever the
    /// object is, and an object without one is not evaluated for that.
    AnyBody,
    /// The objects of these kinds. An object of another kind is not
    /// evaluated.
    Kinds(&'static [ObjectKind]),
}

/// The word for [`MeasuredDomain::AnyObject`].
pub const ANY_OBJECT: &str = "any";
/// The word for [`MeasuredDomain::AnyBody`].
pub const ANY_BODY: &str = "body";

impl MeasuredDomain {
    /// Whether an object of `kind` is in the domain, as far as its kind
    /// says: one with no body is found when it is measured.
    #[must_use]
    pub fn holds(&self, kind: ObjectKind) -> bool {
        match self {
            Self::AnyObject | Self::AnyBody => true,
            Self::Kinds(kinds) => kinds.iter().any(|held| kind.is(*held)),
        }
    }

    /// Whether an object only known to be of `kind` may be in the domain:
    /// it is, or a finer kind `kind` leaves open is.
    #[must_use]
    pub fn may_hold(&self, kind: ObjectKind) -> bool {
        self.holds(kind)
            || matches!(self, Self::Kinds(kinds) if kinds.iter().any(|held| held.is(kind)))
    }

    /// The domain of the measured value or member list `name`, without
    /// parameters ([`MeasuredDescriptor::defined_for`]); every object for a
    /// name not registered.
    #[must_use]
    pub fn of(name: &str) -> Self {
        BY_NAME.get(name).copied().unwrap_or(Self::AnyObject)
    }

    /// The objects of the domain in English, as a refusal names them:
    /// `doors, windows and openings`.
    #[must_use]
    pub fn described(&self) -> String {
        let kinds = match self {
            Self::AnyObject => return "every object".to_owned(),
            Self::AnyBody => return "every object with a body".to_owned(),
            Self::Kinds(kinds) => kinds,
        };
        let names: Vec<&str> = kinds.iter().map(|kind| kind.plural()).collect();
        match names.as_slice() {
            [] => String::new(),
            [one] => (*one).to_owned(),
            [first @ .., last] => message!("{first} and {last}", first = first.listed(", "), last),
        }
    }
}

impl Serialize for MeasuredDomain {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::AnyObject => [ANY_OBJECT].serialize(serializer),
            Self::AnyBody => [ANY_BODY].serialize(serializer),
            Self::Kinds(kinds) => kinds.serialize(serializer),
        }
    }
}

/// A wider domain a value has once a parameter is stated: a value of the
/// object's own level is one of any object once a `path` leads to the level.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DomainWith {
    /// The parameter, by its key.
    pub parameter: &'static str,
    /// What the value is defined for where it is stated.
    pub defined_for: MeasuredDomain,
}

const SPACE: MeasuredDomain = MeasuredDomain::Kinds(&[ObjectKind::Space]);
const STOREY: MeasuredDomain = MeasuredDomain::Kinds(&[ObjectKind::Storey]);
const SPATIAL: MeasuredDomain = MeasuredDomain::Kinds(&[ObjectKind::Spatial]);
/// A physical element: what stands, is walked on, or holds openings.
const PHYSICAL: MeasuredDomain = MeasuredDomain::Kinds(&[ObjectKind::Physical]);
/// An element or the opening it leaves.
const FILLING: MeasuredDomain = MeasuredDomain::Kinds(&[ObjectKind::Physical, ObjectKind::Void]);
/// What has leaves.
const LEAVES: MeasuredDomain = MeasuredDomain::Kinds(&[ObjectKind::Door, ObjectKind::Window]);
/// What is passed through, an opening without a door included.
const PASSAGE: MeasuredDomain =
    MeasuredDomain::Kinds(&[ObjectKind::Door, ObjectKind::Window, ObjectKind::Void]);
/// What is climbed by treads: often modelled as a stepped slab. The
/// walking-surface service refuses a body without a flight's treads.
const FLIGHT: MeasuredDomain =
    MeasuredDomain::Kinds(&[ObjectKind::Stair, ObjectKind::StairFlight, ObjectKind::Slab]);
/// What is climbed by sloped runs: often modelled as a sloped slab.
const RAMP: MeasuredDomain =
    MeasuredDomain::Kinds(&[ObjectKind::Ramp, ObjectKind::RampFlight, ObjectKind::Slab]);
/// A flight or a ramp.
const CLIMB: MeasuredDomain = MeasuredDomain::Kinds(&[
    ObjectKind::Stair,
    ObjectKind::StairFlight,
    ObjectKind::Ramp,
    ObjectKind::RampFlight,
    ObjectKind::Slab,
]);
const ALIGNMENT: MeasuredDomain = MeasuredDomain::Kinds(&[ObjectKind::Alignment]);

/// Every measured value and member list, by the objects it is defined for.
/// Each name stands once; a test refuses a registered name without a domain.
const DOMAINS: &[(MeasuredDomain, &[&str])] = &[
    // Read from what any object states, from its placement, from what a
    // path or a group reaches from it, or of its source or the project.
    (
        MeasuredDomain::AnyObject,
        &[
            "above_terrain",
            "alignment_cant",
            "alignment_cant_ratio",
            "alignment_curvature",
            "alignment_gradient",
            "alignment_radius",
            "alignment_vertical_curvature",
            "alignment_vertical_radius",
            "allocations",
            "any_external",
            "approvals",
            "band_uncovered_area",
            "bearing",
            "bounds_envelope",
            "clash_matrix_pairs",
            "clash_pairs",
            "compactness",
            "compositions",
            "connected_spaces",
            "containment_counts",
            "coordinate_differences",
            "coordinate_reference",
            "coordinate_shift",
            "coordinate_turn",
            "count_within",
            "declared_external",
            "distance_open",
            "documents",
            "effective_area",
            "effective_capacity",
            "effective_covered",
            "effective_missing",
            "effective_ranges",
            "effective_reaching",
            "effective_share",
            "effective_unread",
            "elevation_above_datum",
            "end_walls",
            "envelope_area",
            "envelope_size",
            "envelope_volume",
            "external_declarations",
            "grid_axes",
            "grid_crossings",
            "grid_distance",
            "guard_surfaces",
            "height_above_gradient",
            "host_walls",
            "inclination",
            "joined_outline",
            // The rule names the kinds of its levels; any other object is
            // answered to be no level of its anchor.
            "level_rise",
            "levels_above",
            "levels_below",
            "limit_row",
            "limited_values",
            "line_spacing",
            "map_conversion",
            "map_scale_change",
            "map_target_change",
            "max_within",
            "mean_terrain_height",
            "mean_within",
            "min_within",
            "name_sequence",
            "numbering",
            "offset",
            "on_envelope",
            "parallel_pairs",
            "possible_hosts",
            "prevailing_rise",
            "ratio_area",
            "reach_overlaps",
            "space_supports",
            "stated_length",
            "station",
            "storey_end",
            "sum_within",
            // The model's slabs or roofs, whatever object reads it.
            "support_count",
            // An object without a body has no triangle.
            "triangle_count",
            "unallocated_regions",
            "unallocated_storeys",
            "undecided_count",
            "undeclared_hosts",
            "wall_spacing",
            "well_gap",
            "well_gaps",
            "well_height",
            "well_requirements",
            "well_section_area",
            "well_section_width",
            "x",
            "y",
            "z",
            "zone_angle",
            "zone_area",
            "zone_floor_area",
            "zone_footprint_area",
            "zone_length",
            "zone_neighbours",
            "zone_value",
        ],
    ),
    // Measured of the body alone, or judged of it by a capability whose
    // rule selects its subjects.
    (
        MeasuredDomain::AnyBody,
        &[
            "alignment_distances",
            "angle_to",
            "area",
            "axes_within",
            "azimuth",
            "barrier_openings",
            "bends",
            "body_quality",
            "centre_distance",
            "centroid",
            "earthwork_volume",
            "embedded_stretches",
            "body_extent",
            "body_position",
            "body_station",
            "bottom",
            "bottom_above_level",
            "centre_line_distance",
            "centre_line_sides",
            "circulation_verdicts",
            "clearance_checks",
            "contact_area",
            "contact_gap",
            "contact_share",
            "containment_items",
            "corridor_end_openings",
            "counterpart_covering",
            "counterpart_infill",
            "counterpart_uncovered",
            "counterpart_uncovered_share",
            "counterpart_whole",
            "cover",
            "cross_fall",
            "distance",
            "distance_items",
            "distance_rows",
            "distance_to_feature",
            "drainage_path",
            "drivable_targets",
            "edge_curves",
            "effect_covered_area",
            "effect_covered_share",
            "escape_verdicts",
            "exit_pairs",
            "exit_separation",
            "extent",
            "extent_x",
            "extent_y",
            "extent_z",
            "face_area",
            "face_pieces",
            "facade_area",
            "facing_gaps",
            "farthest_distance",
            "farthest_place",
            "footholds",
            "free_floor_fit",
            "free_placements",
            "gradient_direction",
            "guard_edges",
            "height_above_surface",
            "ladder_rungs",
            "length",
            "luminance",
            "member_ends",
            "narrow_places",
            "narrowest_width",
            "obstruction_angle",
            "obstruction_count",
            "overhangs",
            "parallel_runs",
            "parking_bay",
            "perimeter",
            "plan_area",
            "plan_coverage",
            "plan_diameter",
            "plan_overlap",
            "reached_spaces",
            "strike_places",
            "volume_above_ground",
            "volume_below_ground",
            "volume_between",
            "water_basins",
            // The most spaces of its level, whatever object reads it: the
            // rule names the path and the kinds compared.
            "prevailing_elevation",
            "profile_dimension",
            "profile_slope",
            "passing_routes",
            "recesses",
            "rectangle_side",
            "roof_features",
            "route_legs",
            "route_verdicts",
            "scan_coverage",
            "scan_deviation",
            "scan_distance",
            "scan_flatness",
            "scan_lean",
            "section_area",
            "section_modulus",
            "sections_along",
            "sight_view",
            "sill_height",
            "skew",
            "slope",
            "slope_along",
            "space_connections",
            "stack_distance",
            "stack_prevailing",
            "station_section_area",
            "station_section_thickness",
            "surface_distances",
            "terrain_distances",
            "thickness",
            "tilt",
            "top",
            "uncovered_area",
            "underside_gaps",
            "undrained_area",
            "volume",
            "zone_checks",
            "zone_distance",
            "zone_inside_area",
            "zone_outside_area",
        ],
    ),
    // The space service measures any body it is asked for as if it were the
    // air inside one.
    (
        SPACE,
        &[
            "boundary_area",
            "boundary_coverage_off",
            "boundary_coverage_overlap",
            "boundary_coverage_share",
            "boundary_coverage_surface",
            "boundary_coverage_uncovered",
            "boundary_covered_share",
            "boundary_gap",
            "boundary_off_surface_count",
            "boundary_overlap_area",
            "boundary_uncovered_area",
            "cap_coverage",
            "clear_height",
            "duplicate_count",
            "floor_area_by_height",
            "intersection_count",
            "shelf_clear_height",
            "shelf_length",
            "sky_share",
            "space_cap",
            "space_duplicates",
            "space_height",
            "space_intersections",
            "space_overlaps",
            "space_uncovered_boundary",
            "travel_distance",
            "view_angle",
            "window_views",
        ],
    ),
    // Any other object has no unallocated floor, read as zero, and no
    // storey above it, read as the highest storey's.
    (
        STOREY,
        &[
            "largest_unallocated_region",
            "level_height",
            "unallocated_share",
        ],
    ),
    // The object's own level, counted among the objects of its kind: a
    // wall would be counted among the walls. See `WITH` for a level reached.
    (
        SPATIAL,
        &["height_above_ground", "level_elevation", "level_index"],
    ),
    // The free height above what is walked on, or below what is walked
    // over: a space's upper faces are its ceiling. The element, not its
    // opening or its space, is a host, a facade, or part of a network.
    (
        PHYSICAL,
        &[
            "clearance_below",
            "clearances",
            "fall_in_flow",
            "handrail_ends",
            "headroom",
            "layer_junctions",
            "layers",
            "middle_face_area",
            "network_count",
            "network_length",
            "network_routes",
            "network_sum",
            "network_volume",
            "opening_area",
            "opening_count",
            "setback_area",
            "setback_depth",
            "setback_outside_area",
            "setback_overlap_area",
        ],
    ),
    (
        FILLING,
        &[
            "light_area",
            "light_size",
            "light_step",
            "opening_placements",
            "opening_section_area",
        ],
    ),
    (
        LEAVES,
        &[
            "hinged_leaves",
            "leaf_count",
            "leaf_glazing",
            "leaf_width",
            "swing_area",
            "swing_spaces",
            "swings_into",
        ],
    ),
    (
        PASSAGE,
        &["door_clear_height", "door_clear_width", "threshold_step"],
    ),
    (
        FLIGHT,
        &[
            "end_width",
            "flight_rise",
            "flight_width",
            "flights",
            "landing_clear_width",
            "missing_tactile_strips",
            "stair_clear_widths",
            "stair_continuity",
            "stair_rise",
            "stairs",
            "steps",
            "tactile_strips",
            "walking_line_turns",
        ],
    ),
    (
        RAMP,
        &[
            "rail_continuity",
            "rail_obstructions",
            "rails_over_surfaces",
            "run_count",
            "runs",
        ],
    ),
    (
        CLIMB,
        &[
            "clear_width",
            "clear_widths",
            "end_spaces",
            "flight_sides",
            "handrail_breaks",
            "handrail_stretches",
            "handrails",
            "landing_count",
            "landing_depth",
            "landing_door_conflicts",
            "landing_doors",
            "landing_swings",
            "landing_width",
            "landings",
            "obstructed_end_spaces",
            "rail_extensions",
            "rail_gaps",
            "rail_heights",
        ],
    ),
    (
        ALIGNMENT,
        &[
            "alignment_crossings",
            "alignment_elements",
            "alignment_pieces",
            "alignment_spacing",
            "available_sight_distance",
            "envelope_intrusions",
            "max_along",
            "min_along",
            "rate_along",
            "sight_distances",
            "sight_field_bodies",
        ],
    ),
];

/// The values whose domain is wider once a parameter is stated.
const WITH: &[(&[&str], DomainWith)] = &[(
    &["height_above_ground", "level_elevation", "level_index"],
    DomainWith {
        parameter: "path",
        defined_for: MeasuredDomain::AnyObject,
    },
)];

/// [`DOMAINS`] by name: every measured read looks one up.
static BY_NAME: LazyLock<HashMap<&'static str, MeasuredDomain>> = LazyLock::new(|| {
    DOMAINS
        .iter()
        .flat_map(|(domain, names)| names.iter().map(|name| (*name, *domain)))
        .collect()
});

impl MeasuredDescriptor {
    /// The objects the value is defined for, where the request states no
    /// parameter widening it ([`Self::defined_for_with`]). A value of a
    /// source or of the project is read on any object.
    #[must_use]
    pub fn defined_for(&self) -> MeasuredDomain {
        MeasuredDomain::of(self.name)
    }

    /// The parameter that widens the value's domain, and to what.
    #[must_use]
    pub fn defined_for_with(&self) -> Option<DomainWith> {
        WITH.iter()
            .find(|(names, _)| names.contains(&self.name))
            .map(|(_, with)| *with)
    }
}

impl MeasuredCall {
    /// The objects the value is defined for with the parameters the call
    /// states.
    #[must_use]
    pub fn defined_for(&self) -> MeasuredDomain {
        self.descriptor
            .defined_for_with()
            .filter(|with| self.arguments.contains_key(with.parameter))
            .map_or_else(|| self.descriptor.defined_for(), |with| with.defined_for)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::super::{MEASURED_MEMBERS, MEASURED_VALUES, parse};
    use super::*;

    fn descriptors() -> impl Iterator<Item = &'static MeasuredDescriptor> {
        MEASURED_VALUES
            .iter()
            .chain(MEASURED_MEMBERS.iter().map(|members| &members.list))
    }

    /// Every registered value and list has one domain, and nothing else.
    #[test]
    fn every_registered_name_has_one_domain() {
        let mut named = BTreeSet::new();
        for name in DOMAINS.iter().flat_map(|(_, names)| names.iter()) {
            assert!(named.insert(*name), "`{name}` has two domains");
        }
        let registered: BTreeSet<&str> = descriptors().map(|value| value.name).collect();
        let without: Vec<_> = registered.difference(&named).collect();
        assert!(without.is_empty(), "no domain is stated for {without:?}");
        let unknown: Vec<_> = named.difference(&registered).collect();
        assert!(unknown.is_empty(), "not registered: {unknown:?}");
    }

    /// No object is measured of a source or the project, so none is out of
    /// its domain.
    #[test]
    fn a_value_of_no_object_is_defined_for_any() {
        for value in descriptors().filter(|value| !value.subject.is_object()) {
            assert_eq!(
                value.defined_for(),
                MeasuredDomain::AnyObject,
                "{}",
                value.name
            );
        }
    }

    #[test]
    fn a_parameter_widens_a_domain_it_is_optional_for() {
        for (names, with) in WITH {
            for name in *names {
                let value = descriptors().find(|value| value.name == *name).unwrap();
                assert!(!value.parameter(with.parameter).unwrap().required);
                assert_ne!(value.defined_for(), with.defined_for);
            }
        }
        let own = parse("level_index").unwrap();
        assert!(!own.defined_for().holds(ObjectKind::Physical));
        assert!(own.defined_for().holds(ObjectKind::Storey));
        let reached = parse("level_index;path=contains:backward").unwrap();
        assert_eq!(reached.defined_for(), MeasuredDomain::AnyObject);
    }

    #[test]
    fn a_finer_kind_is_one_of_the_kind_it_is_within() {
        for kind in OBJECT_KINDS {
            assert!(kind.is(*kind));
            if let Some(whole) = kind.within() {
                assert_eq!(whole.within(), None);
                assert!(kind.is(whole) && !whole.is(*kind));
            }
            assert!(!kind.label()[1].text.is_empty() && !kind.help()[1].text.is_empty());
        }
        assert!(PHYSICAL.holds(ObjectKind::Door) && !SPACE.holds(ObjectKind::Spatial));
        assert!(SPACE.may_hold(ObjectKind::Spatial) && !SPACE.may_hold(ObjectKind::Physical));
        assert!(!SPACE.may_hold(ObjectKind::Storey) && PHYSICAL.may_hold(ObjectKind::Door));
        assert_eq!(PASSAGE.described(), "doors, windows and openings");
    }
}
