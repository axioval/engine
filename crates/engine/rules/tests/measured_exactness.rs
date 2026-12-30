//! Every built-in measured-value provider is held to tessellated evidence:
//! a value or member measured from approximate evidence is never exact,
//! however its interval looks. Exactness is the provider's statement, never
//! inferred from a point (`axioval_engine::Measurement`).
//!
//! Each provider's exact path is exercised where its fixtures live; this
//! table names the test that does it, and fails for a provider it does not
//! name, so a new provider cannot be registered without one.
#![allow(missing_docs)]

mod common;

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Arc;

use axioval_engine::{
    CapabilityRegistry, PropertyRequest, PropertyResolution, PropertyResolutionError,
    PropertyResolutionService, PropertyResolutionServiceHandle, ResolvedProperty,
};
use axioval_ir::{Evidence, Property, PropertyValue, QuantityDimension};

/// Where a provider's exact path meets approximate evidence: one name or
/// member list the provider measures, the test file (from this crate's
/// root) and the test.
const COVERED: &[(&str, &str, &str)] = &[
    (
        "alignment_elements",
        "tests/alignment_elements.rs",
        "elements_labelled_with_rounded_stations_are_inexact",
    ),
    (
        "containment_items",
        "tests/containment.rs",
        "a_cover_measured_on_a_tessellation_is_inexact",
    ),
    (
        "distance_items",
        "tests/distance.rs",
        "a_distance_measured_on_a_tessellation_is_inexact",
    ),
    (
        "parking_bay",
        "../../facade/axioval/tests/axiolid_bays_and_spacing.rs",
        "a_bay_measured_on_a_tessellation_is_inexact",
    ),
    (
        "wall_spacing",
        "../../facade/axioval/tests/axiolid_bays_and_spacing.rs",
        "a_spacing_measured_on_a_tessellation_is_inexact",
    ),
    (
        "numbering",
        "tests/semantic.rs",
        "a_gap_and_a_different_prefix_are_reported_per_storey",
    ),
    (
        "line_spacing",
        "tests/line_spacing.rs",
        "a_spacing_measured_on_a_tessellation_is_inexact",
    ),
    (
        "distance_to_feature",
        "tests/roof_features.rs",
        "a_distance_to_a_feature_on_a_tessellation_is_inexact",
    ),
    (
        "roof_features",
        "tests/roof_features.rs",
        "a_feature_measured_on_a_tessellation_is_inexact",
    ),
    (
        "name_sequence",
        "tests/semantic.rs",
        "members_without_an_order_value_are_ordered_by_their_placement_height",
    ),
    (
        "exit_separation",
        "tests/exit_separation.rs",
        "a_separation_measured_approximately_is_inexact",
    ),
    (
        "clash_pairs",
        "tests/clash.rs",
        "pairs_measured_on_tessellated_geometry_are_inexact",
    ),
    (
        "sight_view",
        "tests/component_visibility.rs",
        "a_view_measured_approximately_is_inexact",
    ),
    (
        "face_pieces",
        "tests/face_pieces.rs",
        "pieces_measured_from_approximate_normals_are_inexact",
    ),
    (
        "distance",
        "tests/distance.rs",
        "tessellated_counterparts_measure_inexactly",
    ),
    (
        "sill_height",
        "tests/keyed_limit.rs",
        "a_sill_height_measured_on_a_tessellation_is_inexact",
    ),
    (
        "limited_values",
        "tests/keyed_limit.rs",
        "a_judged_sill_height_on_a_tessellation_is_inexact",
    ),
    (
        "leaf_glazing",
        "tests/keyed_limit.rs",
        "leaf_glazing_measured_on_a_tessellation_is_inexact",
    ),
    (
        "corridor_end_openings",
        "tests/corridor_end_openings.rs",
        "openings_searched_at_approximate_ends_are_never_exact",
    ),
    (
        "swing_spaces",
        "tests/door_swing.rs",
        "spaces_probed_approximately_are_never_exact",
    ),
    (
        "space_connections",
        "tests/space_connection.rs",
        "connections_read_from_approximate_adjacency_are_never_exact",
    ),
    (
        "connected_spaces",
        "tests/opening_spaces.rs",
        "connected_spaces_read_from_approximate_adjacency_are_never_exact",
    ),
    (
        "section_area",
        "tests/allowed_profile.rs",
        "an_unset_fillet_radius_widens_the_section_area",
    ),
    (
        "flight_width",
        "tests/stair_geometry.rs",
        "a_tessellated_flight_measures_inexactly",
    ),
    (
        "run_count",
        "tests/stair_geometry.rs",
        "a_tessellated_ramps_items_measure_inexactly",
    ),
    // A side its flight states within a bound leaves what guards it an
    // interval.
    (
        "flight_sides",
        "../../sources/geometry/axiolid/tests/guard.rs",
        "a_side_known_within_a_bound_leaves_its_rail_an_interval",
    ),
    (
        "guard_edges",
        "tests/horizontal_guard.rs",
        "approximate_guard_edges_are_never_measured",
    ),
    (
        "space_height",
        "tests/space_validation.rs",
        "space_aspects_measured_approximately_are_inexact",
    ),
    (
        "boundary_coverage_share",
        "tests/space_boundary_coverage.rs",
        "coverage_measured_approximately_is_never_exact",
    ),
    (
        "plan_diameter",
        "../../facade/axioval/tests/axiolid_bays_and_spacing.rs",
        "values_measured_on_tessellations_are_never_exact",
    ),
    (
        "travel_distance",
        "tests/escape_route.rs",
        "a_travel_distance_walked_on_a_tessellation_is_inexact",
    ),
    (
        "free_placements",
        "tests/free_floor_circle.rs",
        "only_a_placement_found_exactly_is_exact",
    ),
    (
        "allocations",
        "tests/table_allocation.rs",
        "an_area_summed_over_tessellated_footprints_is_cited_inexactly",
    ),
    (
        "clearance_checks",
        "../../facade/axioval/tests/axiolid_component_clearance.rs",
        "a_turned_component_measures_its_volume_as_an_interval",
    ),
    (
        "escape_verdicts",
        "tests/escape_route.rs",
        "a_travel_finding_on_a_tessellation_is_left_open",
    ),
    (
        "circulation_verdicts",
        "tests/local_circulation.rs",
        "a_component_cut_off_is_found_only_on_an_exact_map",
    ),
    (
        "route_verdicts",
        "tests/accessible_route.rs",
        "a_route_blocked_by_a_tessellated_ramp_is_cited_inexactly",
    ),
    (
        "compositions",
        "tests/group_composition.rs",
        "a_composition_never_cites_an_approximate_answer",
    ),
    (
        "distance_rows",
        "tests/space_distance.rs",
        "a_distance_between_tessellated_bodies_is_cited_inexactly",
    ),
    (
        "free_floor_fit",
        "tests/free_floor_circle.rs",
        "a_fit_is_exact_only_where_its_answer_rests_on_exact_evidence",
    ),
    (
        "rectangle_side",
        "../../facade/axioval/tests/axiolid_bays_and_spacing.rs",
        "values_measured_on_tessellations_are_never_exact",
    ),
    (
        "band_uncovered_area",
        "../../facade/axioval/tests/axiolid_bays_and_spacing.rs",
        "values_measured_on_tessellations_are_never_exact",
    ),
    (
        "level_rise",
        "tests/level_spacing_geometry.rs",
        "a_rise_measured_on_a_tessellation_is_inexact",
    ),
    (
        "shelf_length",
        "tests/shelf_capacity.rs",
        "an_estimated_run_is_never_measured_exactly",
    ),
    (
        "stack_distance",
        "tests/slab_stack.rs",
        "a_distance_to_a_tessellated_slab_is_inexact",
    ),
    (
        "triangle_count",
        "tests/triangle_count.rs",
        "a_tessellated_count_is_measured_inexactly",
    ),
    (
        "body_extent",
        "tests/body_extent.rs",
        "an_extent_measured_on_a_tessellation_is_inexact",
    ),
    (
        "plan_area",
        "tests/plan_area.rs",
        "an_area_measured_on_a_tessellation_is_inexact",
    ),
    (
        "plan_coverage",
        "tests/plan_area.rs",
        "an_area_measured_on_a_tessellation_is_inexact",
    ),
    (
        "ratio_area",
        "tests/plan_area.rs",
        "an_area_measured_on_a_tessellation_is_inexact",
    ),
    (
        "counterpart_uncovered_share",
        "tests/counterpart_coverage.rs",
        "a_share_measured_on_a_tessellation_is_inexact",
    ),
    (
        "effective_share",
        "tests/effective_coverage.rs",
        "an_effect_measured_inexactly_is_inexact",
    ),
    (
        "coordinate_shift",
        "tests/coordinate_consistency.rs",
        "a_departure_is_exact_only_as_stated_and_rounded_outward",
    ),
    // The elevations compared are the bodies' tops; the radii and the
    // placements are stated.
    (
        "reach_overlaps",
        "tests/reach_overlap.rs",
        "an_elevation_measured_on_a_tessellation_is_inexact",
    ),
    // Measured from stated facts only (body facts, storey elevations, an
    // opening's stated light area and size; `opening_placements` below also
    // from a measured void, cited approximate), which reach a provider only
    // exactly: the property service refuses a stated value cited
    // approximate.
    (
        "light_area",
        "tests/measured_exactness.rs",
        "a_stated_value_cited_approximate_is_refused",
    ),
    (
        "opening_area",
        "tests/measured_exactness.rs",
        "a_stated_value_cited_approximate_is_refused",
    ),
    (
        "opening_placements",
        "tests/opening_zone_void.rs",
        "a_placement_read_from_a_measured_void_is_inexact",
    ),
    // Placed from the same stated bodies and measured voids; a support's
    // contact cites the proximity service's evidence on the item as it
    // states it.
    (
        "zone_checks",
        "tests/opening_zone_void.rs",
        "an_opening_placed_from_its_measured_void_is_inexact",
    ),
    (
        "levels_above",
        "tests/measured_exactness.rs",
        "a_stated_value_cited_approximate_is_refused",
    ),
    // A centre known only within a bound gives no exact distance.
    (
        "grid_distance",
        "tests/grid_position.rs",
        "a_distance_from_an_approximate_centre_is_inexact",
    ),
    // As exact as the service knows the bodies; a part it tells nothing of is
    // never exact.
    (
        "barrier_openings",
        "tests/barrier.rs",
        "openings_are_as_exact_as_the_bodies",
    ),
    (
        "footholds",
        "tests/barrier.rs",
        "footholds_are_read_with_their_heights_and_doubt",
    ),
    (
        "underside_gaps",
        "tests/barrier.rs",
        "a_run_not_measured_is_a_possible_member_that_says_why",
    ),
    (
        "surface_distances",
        "tests/barrier.rs",
        "local_distances_are_one_member",
    ),
    // A way found is not the shortest: its length never is exact.
    (
        "drivable_targets",
        "tests/drivable_targets.rs",
        "each_target_is_reached_not_reached_or_open_and_never_exact",
    ),
    (
        "alignment_pieces",
        "tests/alignment_pieces.rs",
        "pieces_are_cut_where_a_law_changes_and_as_exact_as_the_laws",
    ),
    (
        "sight_distances",
        "tests/alignment_pieces.rs",
        "every_place_of_the_road_is_looked_from_and_a_refused_sight_stays_open",
    ),
    // A course that is not exact is refused by the service's own contract.
    (
        "bends",
        "tests/bends.rs",
        "a_bend_states_its_radii_and_a_free_one_only_its_angle",
    ),
    (
        "earthwork_volume",
        "tests/ground_volumes.rs",
        "what_is_dug_is_as_exact_as_both_grounds",
    ),
    (
        "volume_above_ground",
        "tests/ground_volumes.rs",
        "volumes_beside_the_ground_are_as_exact_as_it_and_the_body",
    ),
    (
        "volume_below_ground",
        "tests/ground_volumes.rs",
        "volumes_beside_the_ground_are_as_exact_as_it_and_the_body",
    ),
    (
        "volume_between",
        "tests/ground_volumes.rs",
        "a_volume_between_heights_is_as_exact_as_the_body",
    ),
    (
        "terrain_distances",
        "tests/terrain_distances.rs",
        "the_distances_are_as_exact_as_the_body_and_the_terrain",
    ),
    (
        "embedded_stretches",
        "tests/embedded_stretches.rs",
        "the_stretches_are_as_exact_as_the_surface_they_meet",
    ),
    (
        "farthest_distance",
        "tests/farthest_distance.rs",
        "the_distance_is_as_exact_as_measured_and_a_bracket_is_no_rounding",
    ),
    (
        "farthest_place",
        "tests/farthest_distance.rs",
        "the_distance_is_as_exact_as_measured_and_a_bracket_is_no_rounding",
    ),
    (
        "centre_distance",
        "tests/joined.rs",
        "the_distance_between_centres_is_as_exact_as_measured",
    ),
    (
        "centroid",
        "tests/joined.rs",
        "a_centre_is_as_exact_as_measured",
    ),
    (
        "joined_outline",
        "tests/joined.rs",
        "a_joined_outline_is_as_exact_as_what_it_joins",
    ),
    (
        "body_quality",
        "tests/triangle_count.rs",
        "a_body_s_quality_is_as_exact_as_its_mesh",
    ),
    (
        "overhangs",
        "tests/joined.rs",
        "an_overhang_is_as_exact_as_both_outlines",
    ),
    (
        "alignment_crossings",
        "tests/alignment_pieces.rs",
        "two_alignments_are_as_exact_as_compared",
    ),
    (
        "reached_spaces",
        "tests/reached_spaces.rs",
        "a_space_is_reached_only_through_doors_known_exactly",
    ),
    (
        "layer_junctions",
        "tests/layer_junctions.rs",
        "a_junction_is_as_exact_as_both_bodies",
    ),
    (
        "sight_field_bodies",
        "tests/alignment_pieces.rs",
        "a_sight_field_is_as_exact_as_the_bodies_in_it",
    ),
    (
        "view_angle",
        "tests/window_views.rs",
        "an_angle_of_view_is_as_exact_as_the_room_and_its_windows",
    ),
    (
        "sky_share",
        "tests/window_views.rs",
        "the_share_seeing_the_sky_is_told_within_a_hundredth",
    ),
    (
        "window_views",
        "tests/window_views.rs",
        "a_view_reaches_as_exactly_as_what_stands_there_is_drawn",
    ),
    (
        "strike_places",
        "tests/strike_places.rs",
        "what_is_struck_is_as_exact_as_the_bodies",
    ),
    (
        "sections_along",
        "tests/alignment_pieces.rs",
        "a_body_is_followed_as_exactly_as_it_is_drawn",
    ),
    (
        "alignment_spacing",
        "tests/alignment_pieces.rs",
        "two_alignments_are_as_exact_as_compared",
    ),
    (
        "water_basins",
        "tests/water_basins.rs",
        "a_basin_is_as_exact_as_the_bodies_round_it",
    ),
    (
        "facing_gaps",
        "tests/member_ends.rs",
        "a_gap_is_as_exact_as_both_bodies",
    ),
    (
        "ladder_rungs",
        "tests/member_ends.rs",
        "rungs_are_as_exact_as_the_body",
    ),
    (
        "member_ends",
        "tests/member_ends.rs",
        "an_end_is_as_exact_as_the_bodies_there",
    ),
    (
        "passing_routes",
        "tests/route_legs.rs",
        "the_ways_passing_are_as_exact_as_the_walks",
    ),
    (
        "route_legs",
        "tests/route_legs.rs",
        "each_leg_states_what_it_passes_as_exactly_as_the_walk",
    ),
    (
        "narrowest_width",
        "tests/narrow_way.rs",
        "the_width_is_as_exact_as_the_measurement_and_asked_for_as_stated",
    ),
    (
        "narrow_places",
        "tests/narrow_way.rs",
        "the_width_is_as_exact_as_the_measurement_and_asked_for_as_stated",
    ),
    (
        "alignment_distances",
        "tests/alignment_distances.rs",
        "distances_are_signed_and_as_inexact_as_the_bodies",
    ),
    // Axes are stated: the service's evidence must be exact.
    (
        "parallel_runs",
        "tests/parallel_run.rs",
        "a_lap_is_known_as_well_as_the_axes_are",
    ),
    // Documents are stated: the service's evidence must be exact.
    (
        "documents",
        "tests/documents.rs",
        "documents_cited_approximate_are_refused",
    ),
    // Material layers are stated: the service's evidence must be exact
    // and reviewable, and the adjacency deciding the inside is.
    (
        "layers",
        "tests/material_layers.rs",
        "layers_cited_approximate_are_refused",
    ),
    // A contact stated as points must be exact and reviewable: one cited
    // approximate is refused before it reaches a value, and one stated
    // within bounds (#523) is cited as approximate as its evidence.
    (
        "contact_share",
        "tests/slab_contact.rs",
        "a_contact_cited_approximate_is_refused",
    ),
    // An envelope service's evidence must be exact and reviewable: one
    // cited approximate is refused before it reaches a value.
    (
        "on_envelope",
        "tests/external_wall_validation.rs",
        "an_envelope_cited_approximate_is_refused",
    ),
    // A tessellated bar's cover is widened and cited approximate; a
    // tessellated host is refused.
    (
        "cover",
        "../../facade/axioval/tests/axiolid_cover_and_height.rs",
        "a_cover_measured_on_a_tessellation_is_inexact",
    ),
    // The faces of a tessellated edge or surface are not its true faces,
    // so the service refuses it.
    (
        "height_above_surface",
        "../../facade/axioval/tests/axiolid_cover_and_height.rs",
        "a_height_measured_on_a_tessellation_is_refused",
    ),
    // Outward faces listed off a tessellation give an inexact azimuth and
    // tilt, and no obstruction angle.
    (
        "azimuth",
        "tests/facade_orientation.rs",
        "an_orientation_measured_on_a_tessellation_is_inexact",
    ),
    // Envelope areas, volumes and their ratio over a tessellation are
    // inexact.
    (
        "envelope_area",
        "tests/envelope_area.rs",
        "an_envelope_measured_on_a_tessellation_is_inexact",
    ),
    // A drainage traced over a tessellation is inexact, and so is a path
    // whose bounds differ.
    (
        "undrained_area",
        "tests/drainage.rs",
        "a_drainage_measured_on_a_tessellation_is_inexact",
    ),
    // Footprints inside and outside a context zone, and their sums over a
    // parcel, over a tessellation are inexact.
    (
        "zone_area",
        "tests/context_zones.rs",
        "a_zone_measured_on_a_tessellation_is_inexact",
    ),
    // A setback's depth, area and parts over a terrain known only to its
    // accuracy are inexact.
    (
        "setback_area",
        "tests/setback.rs",
        "a_setback_measured_over_an_approximate_terrain_is_inexact",
    ),
    // A port placement must be stated exactly: one cited approximate is
    // refused before it reaches a fall.
    (
        "fall_in_flow",
        "tests/fall_in_flow.rs",
        "a_placement_cited_approximate_is_refused",
    ),
    // A sum along a route over a connection that may pass flow either way.
    (
        "network_count",
        "tests/network_route.rs",
        "an_undecided_connection_widens_what_it_can_change",
    ),
    // A colour is stated, never measured on a body: a value not read as a
    // share is refused.
    (
        "luminance",
        "tests/luminance.rs",
        "an_object_of_no_colour_has_none_and_a_wrong_one_is_refused",
    ),
    // Counted over a selection, which nothing measures.
    (
        "undecided_count",
        "tests/measured_exactness.rs",
        "an_undecided_count_is_counted_exactly",
    ),
];

/// Every registered provider is named, by one of its names or lists, and
/// every name the table holds is registered.
#[test]
fn every_provider_is_held_to_tessellated_evidence() {
    let registry = axioval_rules::register_builtins(CapabilityRegistry::new()).unwrap();
    let mut measured = BTreeSet::new();
    for (names, lists) in registry.measured_providers() {
        let all: Vec<&str> = names.iter().chain(lists).copied().collect();
        assert!(
            all.iter()
                .any(|name| COVERED.iter().any(|(covered, ..)| covered == name)),
            "no test holds the provider measuring {all:?} to tessellated evidence: add one and \
             name it in COVERED"
        );
        measured.extend(all);
    }
    for (name, ..) in COVERED {
        assert!(
            measured.contains(name),
            "`{name}` is measured by no provider"
        );
    }
}

/// Every test the table names exists where it says.
#[test]
fn every_named_test_exists() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    for (name, file, test) in COVERED {
        let source = std::fs::read_to_string(root.join(file))
            .unwrap_or_else(|error| panic!("{name}: {file}: {error}"));
        assert!(
            source.contains(&format!("fn {test}(")),
            "{name}: {file} has no test `{test}`"
        );
    }
}

/// A source stating a value cited as approximate.
struct Approximate;

impl PropertyResolutionService for Approximate {
    fn resolve(
        &self,
        request: &PropertyRequest,
    ) -> Result<PropertyResolution, PropertyResolutionError> {
        let mut evidence = Evidence::exact(common::source(), "estimate");
        evidence.exact = false;
        let property = Property::new(
            request.property_set().unwrap_or("Pset"),
            request.property(),
            PropertyValue::Quantity {
                value: 0.3,
                dimension: QuantityDimension::Length,
            },
        )
        .unwrap()
        .with_evidence(evidence);
        Ok(PropertyResolution::Present(ResolvedProperty::try_new(
            request.clone(),
            property,
        )?))
    }
}

/// A stated value reaches a provider only exactly: one cited approximate
/// is refused, so nothing measured from stated facts becomes exact on an
/// estimate.
#[test]
fn a_stated_value_cited_approximate_is_refused() {
    let handle = PropertyResolutionServiceHandle::new(Arc::new(Approximate));
    let request = PropertyRequest::try_new(
        common::id("wall"),
        Some(axioval_ir::BODY_SET.to_owned()),
        "Profile.XDim",
    )
    .unwrap();
    assert_eq!(
        handle.resolve(&request).err(),
        Some(PropertyResolutionError::InexactEvidence)
    );
}

/// A count of the objects a selection cannot decide is counted, never
/// measured: exact, nothing named counting none.
#[test]
fn an_undecided_count_is_counted_exactly() {
    let project =
        axioval_ir::Project::new(vec![axioval_ir::Object::new(common::id("wall"), "wall")])
            .unwrap();
    let services = axioval_engine::ServiceRegistry::new();
    for name in ["undecided_count;objects=wall", "undecided_count"] {
        assert_eq!(
            common::measured_cited(&services, &project, &common::id("wall"), name),
            Ok(Some(((0.0, 0.0), true))),
            "{name}"
        );
    }
}
