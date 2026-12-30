# Requirement coverage

Which requirements can a rule check, and which building blocks were missing? This
study maps 261 requirements from building codes, standards and information
requirements to the [primitives and composites](./terms.md) rules are made of: measured values and lists,
relations, selectors, expression operators and the built-in capabilities.

## How it was done

The requirements are typical ones of each field, in our own words. They are a
sample to find gaps with, not a rule set:

- Only the document is named. Clauses are left out, and figures are examples that
  were not compared with the current editions. Take neither from this page into a
  rule.
- *Covered* means that the blocks named compose the requirement, provided the
  model states what they read. The names were checked against the
  [authoring catalogue](./catalogue.md); not every rule was written and run.
- *Outside the model* are requirements that need what models do not carry, or the
  result of a calculation. Where blocks are named, they judge such a result once
  it is supplied as a stated value.

## Result

| Field | Requirements | Covered before | Covered since #586 | Open | Outside the model | Judgement |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Access and use | 16 | 13 | 2 | 0 | 1 | 0 |
| Accessibility | 23 | 22 | 0 | 0 | 1 | 0 |
| Stairs and doors | 13 | 13 | 0 | 0 | 0 | 0 |
| Fire safety | 40 | 30 | 8 | 0 | 2 | 0 |
| Workplaces | 14 | 12 | 1 | 0 | 1 | 0 |
| Areas | 8 | 7 | 1 | 0 | 0 | 0 |
| Parking | 8 | 6 | 2 | 0 | 0 | 0 |
| Planning law | 17 | 13 | 3 | 0 | 1 | 0 |
| Roof and envelope | 22 | 15 | 3 | 0 | 4 | 0 |
| Building services | 32 | 23 | 9 | 0 | 0 | 0 |
| Structure and civil works | 31 | 24 | 6 | 0 | 1 | 0 |
| Information | 31 | 21 | 10 | 0 | 0 | 0 |
| Judgement | 6 | 0 | 0 | 0 | 0 | 6 |
| **All** | 261 | 199 | 45 | 0 | 11 | 6 |

All 244 requirements of the sample that a model can answer can be composed, 45 of
them only with the blocks added since: in #587 to #593, #597 to #602,
[#633](https://github.com/axioval/engine/issues/633) and
[#637](https://github.com/axioval/engine/issues/637).

## A second sample

A second sample of 230 requirements, from freely available German building and
safety rules, was mapped to version 0.11.0. Eight had no composition then. That
first mapping was read from the catalogue; the rules for these eight were
written and run, each on models that keep the requirement and on models that do
not (`crates/apps/cli/tests/requirement_sample.rs` and `body_stations.rs`). Two
of the eight say the same in different documents, so there are seven rows here.

| Document | Requirement | Status | Blocks |
|---|---|---|---|
| ASR A2.1 | The gap between a guard and the floor is at most 0.18 m, also where the railing is one object with its posts | covered since [#623](https://github.com/axioval/engine/issues/623) | `underside_gaps` |
| DGUV Vorschrift 38, DGUV Regel 101-038 | A trench with upright, unsecured walls is at most 1.25 m deep, and nothing impairs their stability | covered since [#623](https://github.com/axioval/engine/issues/623); the stability is a stated value | `surface_distances` |
| ASR A5.2 | A protecting vehicle of at least 10 t stands at least 3 m, 10 m or 75 m ahead of a work area, by the kind of road (lighter vehicles need more) | covered since [#624](https://github.com/axioval/engine/issues/624) | `alignment_distances` |
| DGUV Vorschrift 38 | Where people work above one another at the same time, the lower workplace is protected where the two overlap | covered since [#625](https://github.com/axioval/engine/issues/625); the time is a stated value | `counterpart_uncovered_share`, `counterpart_whole` |
| MHolzBauRL | Where a wall of lower fire resistance joins, the cladding of the better one runs on behind it | covered since [#625](https://github.com/axioval/engine/issues/625) | `counterpart_uncovered_share`, `counterpart_whole` |
| MVKVO | Stairs for customers have handrails on both sides without loose ends | covered since [#626](https://github.com/axioval/engine/issues/626) | `handrail_stretches`, `handrail_ends` |
| MLAR | Combustible insulation of a pipe begins at least 500 mm from a penetration on either side | covered since [#592](https://github.com/axioval/engine/issues/592) | `network_length`, `@related`, in two rules |

What the last one needs of the model: pipes joined at ports, a segment of its own
wherever the insulation changes, and each segment's length as a stated value. The
part of the penetrating segment outside the wall is not counted, so a pipe may
be reported whose insulation just keeps the distance, but none that does not.
The sheet-steel sleeve the document allows instead is a stated value.

## A third sample

[557 further requirements](./requirement-sample-3.md) were written to look for
gaps, mostly from standards and guidelines the first two samples hardly touch. 407
of them could be composed; the others needed one of 29 primitives, each with an
issue under [#631](https://github.com/axioval/engine/issues/631). All of
these are built, so each of the 557 can be composed now. As the sample was made to
find gaps, that is no measure of how much of the standards is covered, and a model
has to state or draw what a rule reads: an alignment for a road, layers for a wall.

The first and the third sample were also grouped by the
[composite](./terms.md) each requirement needs, 801 in all:

| Composites | Requirements |
| --- | ---: |
| the 71 built in | 279 (35 %) |
| the 166 in the [template library](https://github.com/axioval/library/blob/main/packages/templates/COMPOSITES.md) | 515 (64 %) |
| none: an expression of its own | 7 (1 %) |

Each composite of the library has tests on models that keep and that break it. That a
requirement is an instance of one was read from their descriptions, not run: some need
two rules, or a value the model has to state. The third sample was made to find gaps,
so these are shares of the samples and no measure of the standards.

## Requirements

A name with `@` is an expression operator or a selector, any other a measured
value, a list or a capability. *Composite* is the check a rule would use: one in bold
is built in, any other is a template of the library, and `–` stands for an expression
of its own.

### Access and use

| Document | Requirement | Status | Blocks | Composite |
|---|---|---|---|---|
| State building codes | A habitable room is at least 2.40 m high | covered | `clear_height` | **keyed-limit** |
| State building codes | An attic room has its clear height over half its floor | covered since [#590](https://github.com/axioval/engine/issues/590) | `floor_area_by_height` | room-height-by-area |
| State building codes | A storey counts as full with a stated height over a share of its area | covered since [#590](https://github.com/axioval/engine/issues/590) | `floor_area_by_height`, `zone_area` | storey-above-ground |
| State building codes | Windows of a room amount to an eighth of its floor area | covered | `area`, `light_area`, `@aggregate` | window-to-floor-ratio |
| State building codes | A flat has a bathroom and a kitchen | covered | `group-composition` | **group-composition** |
| State building codes | A storage room of a stated size belongs to every flat | covered | `group-composition`, `plan_area` | **group-composition** |
| State building codes | Buildings above a height of the top floor need a lift | covered | `above_terrain`, `object-count` | device-if-size |
| State building codes | One lift reaches every storey and holds a stretcher | covered | `related-count`, `free-floor-rectangle` | **related-count** |
| State building codes | The building class follows from height, units and areas | covered | `above_terrain`, `plan_area`, `@classification` | – |
| State building codes | Handrails are present on stairs | covered | `handrails`, `stair-geometry` | handrail-height-and-count |
| State building codes | Guards of 0.90 m, 1.10 m above a fall height of 12 m | covered | `guard_edges`, `horizontal-guard` | guard-by-fall-height |
| State building codes | Window sills lie at a minimum height above the floor where one may fall | covered | `sill_height`, `above_terrain` | guard-by-fall-height |
| State building codes | Glazed doors down to the floor are marked | outside the model |  |  |
| State building codes | Waste containers stand within reach of the flats | covered | `travel_distance`, `space-distance` | walk-to-target |
| State building codes | A play area is provided above a number of flats | covered | `object-count`, `relative-count` | **object-count** |
| State building codes | Bicycle spaces by the size of the flats | covered | `relative-count`, `@lookup` | **relative-count** |

### Accessibility

| Document | Requirement | Status | Blocks | Composite |
|---|---|---|---|---|
| DIN 18040-2 | Doors have a clear width of 0.90 m | covered | `door_clear_width` | **keyed-limit** |
| DIN 18040-2 | Movement area of 1.50 m by 1.50 m in front of fixtures | covered | `component-clearance` | **component-clearance** |
| DIN 18040-1 | A turning area lies in every accessible room | covered | `free-floor-circle` | **free-floor-circle** |
| DIN 18040-1 | Thresholds are at most 20 mm high | covered | `threshold_step` | **keyed-limit** |
| DIN 18040-1 | Ramps slope at most 6 percent | covered | `ramp-geometry`, `slope` | **ramp-geometry** |
| DIN 18040-1 | Ramps have a landing after 6 m | covered | `landing_count`, `landings`, `runs` | **ramp-geometry** |
| DIN 18040-1 | Corridors are 1.50 m wide with passing places | covered | `local-circulation`, `clear_width` | **local-circulation** |
| DIN 18040-1 | A step-free way leads from the entrance to every public room | covered | `accessible-route` | **accessible-route** |
| DIN 18040-1 | Transfer areas beside the toilet | covered | `component-clearance` | **component-clearance** |
| DIN 18040-1 | The toilet reaches 0.70 m deep and stands 46 to 48 cm high | covered | `extent`, `height_above_surface` | mounting-height |
| DIN 18040-1 | Doors of toilets open outward | covered | `door-swing` | **door-swing** |
| DIN 18040-1 | Controls lie 0.85 m above the floor | covered | `bottom_above_level` | mounting-height |
| DIN 18040-1 | Controls keep 0.50 m from corners | covered | `distance` | **distance** |
| DIN 18040-1 | Handrails run on past the first and last step by 0.30 m | covered | `rail_extensions` | **stair-geometry** |
| DIN 18040-1 | The ends of handrails are led down or to the side, not left in the air | covered | `handrail_ends` | connected-ends |
| DIN 18040-1 | Tactile strips lie before the stairs | covered | `tactile_strips`, `missing_tactile_strips` | **stair-geometry** |
| DIN 18040-1 | Door signs contrast with their background | outside the model |  |  |
| DIN 18040-1 | Lift cars are at least 1.10 m by 1.40 m | covered | `free-floor-rectangle` | **free-floor-rectangle** |
| DIN 18040-1 | A waiting area of 1.50 m by 1.50 m lies before the lift | covered | `component-clearance` | **component-clearance** |
| DIN 18040-1 | Cross fall of ways is at most 2.5 percent | covered | `cross_fall` | slope-and-cross-fall |
| DIN 18040-3 | Crossings have kerbs of a stated height | covered | `height_above_surface` | height-above-surface-limit |
| DIN 18040-3 | Resting places lie at stated intervals | covered | `line_spacing`, `travel_distance` | rest-area-interval |
| DIN 32984 | Guiding strips lead without a gap to the entrance | covered | `parallel_pairs`, `distance` | joint-width |

### Stairs and doors

| Document | Requirement | Status | Blocks | Composite |
|---|---|---|---|---|
| DIN 18065 | Riser and going keep the step length of 59 to 65 cm | covered | `steps`, `stair-geometry` | **stair-geometry** |
| DIN 18065 | Risers of one flight differ by at most 5 mm | covered | `steps`, `@pairs` | even-change-along-steps |
| DIN 18065 | Headroom above the walking line is 2.00 m | covered | `headroom` | **stair-geometry** |
| DIN 18065 | A landing follows after 18 risers | covered | `flight_rise`, `steps`, `landings` | **stair-geometry** |
| DIN 18065 | The clear width suits the kind of building | covered | `flight_width`, `@lookup` | stair-dimension-by-table |
| DIN 18065 | Winders keep a going at the narrow end | covered | `steps` | **stair-geometry** |
| DIN 18065 | Openings between treads stay below 12 cm | covered | `steps` | **stair-geometry** |
| DIN 18065 | The handrail lies 80 to 115 cm above the nosing | covered | `rail_heights` | handrail-height-and-count |
| DIN 18065 | The gap between flight and wall is at most 6 cm | covered | `distance` | **distance** |
| DIN 18065 | Guard bars are at most 12 cm apart | covered | `line_spacing`, and for a railing of one body `barrier_openings` | barrier-opening-limit |
| DIN 18065 | Doors do not swing over a landing's needed width | covered | `landing_door_conflicts`, `landing_swings` | **stair-geometry** |
| ASR A1.7 | Powered gates state their safety devices | covered | `property-required` | **property-required** |
| DIN EN 16005 | Automatic doors keep a safe distance from walls when open | covered | `swing_spaces`, `distance` | **component-clearance** |

### Fire safety

| Document | Requirement | Status | Blocks | Composite |
|---|---|---|---|---|
| State building codes | Escape routes are at most 35 m long | covered | `travel_distance`, `escape-route` | **escape-route** |
| State building codes | Every storey with habitable rooms has two independent escape routes | covered | `escape-route` | **escape-route** |
| State building codes | Stairs needed for escape lead directly outside | covered | `space-connection` | **space-connection** |
| State building codes | Fire walls stand at most 40 m apart | covered | `wall-spacing`, `extent` | **wall-spacing** |
| State building codes | Fire walls rise 0.30 m above the roof | covered | `height_above_surface` | height-above-surface-limit |
| State building codes | Openings lie 1.25 m from a fire wall in the roof | covered | `distance` | **distance** |
| State building codes | Doors in rated walls carry a rating | covered | `property-required`, `property-comparison` | **property-required** |
| State building codes | A rating written REI 90 is at least 60 minutes | covered since [#588](https://github.com/axioval/engine/issues/588) | `@extract`, `@toNumber` | requirement-by-building-class |
| State building codes | The rating of a door follows from that of its wall | covered since [#588](https://github.com/axioval/engine/issues/588) | `@extract`, `@toNumber`, `property-comparison` | rating-compared |
| State building codes | Fire compartments stay below a stated area | covered | `plan_area`, `@derivedGroup` | **keyed-limit** |
| State building codes | Rescue windows are at least 0.90 m by 1.20 m clear | covered | `light_size`, `light_area` | **keyed-limit** |
| State building codes | Rescue windows have a sill of at most 1.20 m | covered | `sill_height` | **keyed-limit** |
| State building codes | Rescue windows lie within reach of the ladder | covered | `above_terrain` | height-to-terrain-at-every-place |
| State building codes | Facades meeting in an inner corner have closed parts near it | covered | `angle_to`, `distance` | corner-distance |
| State building codes | Buildings keep 5 m apart on one plot | covered | `distance` | **distance** |
| Fire brigade areas guideline | Access ways are 3 m wide and 3.50 m high | covered since [#633](https://github.com/axioval/engine/issues/633) | `narrowest_width` | clear-way-width |
| Fire brigade areas guideline | Curves of access ways suit the outer radius of the engine | covered since [#597](https://github.com/axioval/engine/issues/597) | `edge_curves`, `drivable_targets` | vehicle-reaches-target |
| Fire brigade areas guideline | Set-up areas lie 3 to 9 m from the wall | covered | `distance` | **distance** |
| Fire brigade areas guideline | Set-up areas slope at most 5 percent | covered | `slope` | slope-and-cross-fall |
| Fire brigade areas guideline | Ramps of access ways keep 8 m from curves | covered since [#597](https://github.com/axioval/engine/issues/597) | `edge_curves`, `distance`, where the curves are objects of their own | **distance** |
| Assembly places guideline | Escape widths of 1.20 m for each 200 people | covered | `escape-route`, `@ceil` | **escape-route** |
| Assembly places guideline | At most 10 seats lie between two aisles | covered | `parallel_pairs`, `object-count` | **wall-spacing** |
| High-rise guideline | Fire brigade lifts lie at most 50 m from every point | covered | `travel_distance` | walk-to-target |
| High-rise guideline | Safety stairs have a lobby | covered | `space-connection` | **space-connection** |
| School buildings guideline | Corridors have a clear width by the number of pupils | covered since [#633](https://github.com/axioval/engine/issues/633) | `narrowest_width`, `@lookup` | clear-way-width |
| Industrial buildings guideline | Fire compartment area by fire load and extinguishing system | outside the model | `keyed-limit` |  |
| Industrial buildings guideline | Smoke outlets amount to a share of the floor area | covered | `area-ratio` | **area-ratio** |
| Garage regulation | Garages above 1000 m² have two exits | covered | `escape-route`, `plan_area` | **escape-route** |
| DIN 14676 | A smoke detector is in every bedroom and corridor | covered | `related-count`, `group-composition` | **related-count** |
| DIN VDE 0833-2 | A detector covers at most a stated area | covered | `effective-coverage` | **effective-coverage** |
| DIN VDE 0833-2 | Detectors keep 0.50 m from walls | covered | `distance` | **distance** |
| DIN EN 12845 | Sprinklers are at most 4 m apart | covered | `distance`, `line_spacing` | **distance** |
| DIN EN 12845 | Sprinklers keep free space below them | covered | `component-clearance` | **component-clearance** |
| ASR A2.2 | An extinguisher lies within 20 m on foot | covered | `travel_distance`, `sum_within` | walk-to-target |
| ASR A2.2 | Extinguishing units suit the area | covered | `sum_within`, `@interpolate` | capacity-against-demand |
| MLAR | Penetrations of rated walls carry a rated seal | covered | `related-count`, `property-comparison` | **related-count** |
| MLAR | Seals keep a distance to one another | covered | `distance` | **distance** |
| MLAR | A penetration refers to an approval still valid | covered since [#593](https://github.com/axioval/engine/issues/593) | `documents`, `approvals` | documents-and-approvals |
| Building products | A fire door refers to its certificate | covered since [#593](https://github.com/axioval/engine/issues/593) | `documents` | documents-and-approvals |
| Performance-based design | Smoke stays above a layer height for the time of escape | outside the model |  |  |

### Workplaces

| Document | Requirement | Status | Blocks | Composite |
|---|---|---|---|---|
| ASR A1.2 | A room holds 8 m² for the first workplace and 6 m² for each other | covered | `keyed-limit`, `relative-count` | **keyed-limit** |
| ASR A1.2 | The clear height follows from the floor area | covered | `clear_height`, `@lookup` | room-height-by-area |
| ASR A1.2 | Air volume of 12 m³ for each person | covered | `volume`, `relative-count` | area-per-person |
| ASR A1.2 | A movement area of 1.50 m² lies at the desk | covered | `component-clearance` | **component-clearance** |
| ASR A1.8 | Ways are wide enough for the number of users | covered since [#633](https://github.com/axioval/engine/issues/633) | `narrowest_width`, `@lookup` | clear-way-width |
| ASR A2.3 | Escape doors open in the direction of escape | covered | `door-swing`, `escape-route` | **door-swing** |
| ASR A3.4 | Windows amount to a tenth of the floor area | covered | `area`, `light_area` | window-to-floor-ratio |
| ASR A3.4 | A workplace has a view outside | covered | `component-visibility` | **component-visibility** |
| ASR A3.4 | Illuminance suits the task | outside the model | `property-value` |  |
| ASR A4.1 | Toilets by the number of staff | covered | `relative-count`, `@lookup` | count-by-stepped-table |
| ASR A4.1 | Toilets lie within 50 m and one storey | covered | `travel_distance`, `space-distance` | walk-to-target |
| ASR A4.2 | A break room holds 1 m² for each person | covered | `relative-count`, `plan_area` | area-per-person |
| ASR A4.3 | A first-aid room is present above a number of staff | covered | `object-count` | **object-count** |
| ASR A2.1 | Falls above 1 m are guarded | covered | `horizontal-guard` | **horizontal-guard** |

### Areas

| Document | Requirement | Status | Blocks | Composite |
|---|---|---|---|---|
| Living area regulation | Floor under 1 m counts nothing, up to 2 m half | covered since [#590](https://github.com/axioval/engine/issues/590) | `floor_area_by_height` | area-by-class |
| Living area regulation | Balconies count a quarter | covered | `plan_area`, `@lookup` | area-by-class |
| DIN 277 | Gross area is the sum of net and construction area | covered | `plan_area`, `zone_area`, `property-comparison` | **property-comparison** |
| DIN 277 | Every room has a use category | covered | `property-required`, `unclassified-object` | **property-required** |
| DIN 277 | Stated areas agree with the geometry | covered | `property-comparison`, `area` | stated-against-measured |
| Room programmes | Each kind of room is present in number and size | covered | `table-allocation` | **table-allocation** |
| Room programmes | Rooms of one department lie together | covered | `space-connection`, `space-distance` | **space-connection** |
| DIN 13080 | Hospital functions are adjacent as planned | covered | `space-connection` | **space-connection** |

### Parking

| Document | Requirement | Status | Blocks | Composite |
|---|---|---|---|---|
| Garage regulation | Bays are 2.50 m wide, wider beside a wall | covered | `parking-bay`, `obstructed_end_spaces` | **parking-bay** |
| Garage regulation | Aisles suit the angle and width of the bays | covered | `parking-bay`, `zone_checks` | **parking-bay** |
| Garage regulation | Ramps slope at most 15 percent | covered | `ramp-geometry` | **ramp-geometry** |
| Garage regulation | Curved ramps keep an inner radius of 5 m | covered since [#597](https://github.com/axioval/engine/issues/597) | `edge_curves` | curve-radius-limit |
| Garage regulation | The clear height is 2 m | covered | `headroom`, `clear_height` | headroom-above-way |
| Garage regulation | Flat stretches lie before steep ramps | covered | `runs`, `@pairs` | ramp-transition |
| EAR | Cars can turn into every bay | covered since [#597](https://github.com/axioval/engine/issues/597) | `drivable_targets` | vehicle-reaches-target |
| Municipal statutes | Parking spaces by floor area and use | covered | `relative-count`, `@ceil`, `@lookup` | **relative-count** |

### Planning law

| Document | Requirement | Status | Blocks | Composite |
|---|---|---|---|---|
| Land use ordinance | Footprints cover at most a share of the plot | covered | `zone_footprint_area`, `zone_area` | plot-ratio |
| Land use ordinance | Floor area over plot area stays within the ratio | covered | `zone_floor_area`, `zone_area` | plot-ratio |
| Land use ordinance | Built volume over plot area stays within the ratio | covered | `envelope_volume`, `zone_area` | plot-ratio |
| Land use ordinance | The number of full storeys is limited | covered since [#590](https://github.com/axioval/engine/issues/590) | `floor_area_by_height` | storey-above-ground |
| State building codes | Setbacks of 0.4 of the wall height, at least 3 m | covered | `setback_depth`, `setback_outside_area` | setback-check |
| State building codes | Setback areas do not overlap | covered | `setback_overlap_area` | setback-check |
| State building codes | Dormers and bays stay small enough not to count | covered | `setback_area`, `extent` | projection-limit |
| Zoning plan | Buildings stay within the building line | covered | `zone_outside_area` | zone-distance-limit |
| Zoning plan | Buildings stand on the building line | covered | `zone_distance` | zone-distance-limit |
| Zoning plan | Eaves and ridge height above the reference point | covered | `above_terrain`, `roof_features` | building-height-limit |
| Zoning plan | Eaves height as an absolute height above sea level | covered since [#598](https://github.com/axioval/engine/issues/598) | `elevation_above_datum` | zone-level-limit |
| Zoning plan | Roof pitch between stated bounds | covered | `slope`, `zone_angle` | roof-form |
| Zoning plan | The ridge runs as drawn | covered | `zone_angle`, `bearing` | roof-form |
| Zoning plan | Flat roofs are planted | covered | `slope`, `property-value` | device-if-size |
| Zoning plan | Trees to be kept lie clear of the pit | covered | `zone_distance` | zone-distance-limit |
| Flood protection | Floors lie above the flood level stated above sea level | covered since [#598](https://github.com/axioval/engine/issues/598) | `elevation_above_datum` | zone-level-limit |
| Neighbour law | Shadows of the building on neighbours stay below stated hours | outside the model |  |  |

### Roof and envelope

| Document | Requirement | Status | Blocks | Composite |
|---|---|---|---|---|
| Roofing trade rules | Roof pitch suits the covering | covered | `slope`, `@lookup` | roof-form |
| Roofing trade rules | Flat roofs fall at least 2 percent | covered | `slope`, `undrained_area` | drainage-of-surface |
| Roofing trade rules | Upstands rise 15 cm above the surface | covered | `height_above_surface` | height-above-surface-limit |
| Roofing trade rules | Water reaches an outlet from every point | covered | `undrained_area`, `drainage_path` | drainage-of-surface |
| Roofing trade rules | Outlets keep 30 cm from upstands | covered | `distance` | **distance** |
| Roofing trade rules | Overlap of tiles by pitch | outside the model |  |  |
| DIN 18531 | Two outlets or an emergency overflow for each roof area | covered | `related-count`, `object-count` | **related-count** |
| DIN 1986-100 | The outflow of a roof area by rain intensity | covered since [#587](https://github.com/axioval/engine/issues/587) | `@power`, `zone_value` | outlet-capacity-by-catchment |
| Building energy act | U-values stay below their limits | covered | `layers`, `@catalogue` | thermal-transmittance |
| Building energy act | The surface to volume ratio is computed | covered | `compactness`, `envelope_area` | compactness-limit |
| Building energy act | Window share of a facade by orientation | covered | `azimuth`, `envelope_area` | compactness-limit |
| Building energy act | Primary energy demand stays below the reference | outside the model | `@catalogue` |  |
| DIN 4108-3 | The vapour barrier lies on the warm side | covered | `layers`, `@pairs` | layer-order |
| DIN 4108-2 | Solar gain by window area, orientation and shading | covered | `azimuth`, `light_area`, `@lookup` | – |
| DIN 4109 | A separating wall reaches its sound reduction | covered | `property-comparison` | **property-comparison** |
| DIN 4109 | The resulting sound reduction of a composed facade | covered since [#587](https://github.com/axioval/engine/issues/587) | `@log10`, `@power` | composed-sound-level |
| DIN 4109 | Sound levels of several sources add up | covered since [#587](https://github.com/axioval/engine/issues/587) | `@log10`, `@power` | composed-sound-level |
| DIN 4109 | Quiet rooms do not adjoin loud ones | covered | `space-connection` | **space-connection** |
| DIN EN 17037 | A room sees the sky over a share of its floor | outside the model |  |  |
| DIN EN 17037 | A room has a stated number of hours of sun | outside the model |  |  |
| DIN 5034 | Obstruction angles before windows stay low | covered | `obstruction_angle` | shading-angle |
| DIN 18008 | Glazing above head height is laminated | covered | `height_above_surface`, `property-value` | property-by-height |

### Building services

| Document | Requirement | Status | Blocks | Composite |
|---|---|---|---|---|
| DVGW W 551 | At most 3 litres stand between heater and tap | covered since [#592](https://github.com/axioval/engine/issues/592) | `network_volume` | network-limit |
| DVGW W 551 | Circulation reaches the last tap within a stated length | covered since [#592](https://github.com/axioval/engine/issues/592) | `network_length` | network-limit |
| DIN 1988-200 | Hot and cold pipes keep apart | covered | `distance` | **distance** |
| DIN 1988-200 | Pipes in outer walls are avoided | covered | `clash_pairs`, `declared_external` | service-in-wrong-place |
| DIN EN 12056-2 | Branch pipes fall at least 1 percent | covered | `fall_in_flow` | fall-limit |
| DIN EN 12056-2 | An unventilated branch is at most 4 m long | covered since [#592](https://github.com/axioval/engine/issues/592) | `network_length` | network-limit |
| DIN EN 12056-2 | An unventilated branch has at most three bends | covered since [#592](https://github.com/axioval/engine/issues/592) | `network_count` | network-limit |
| DIN EN 12056-2 | The diameter suits the connected units | covered | `@aggregate`, `@lookup` | size-by-served-load |
| DIN EN 12056-2 | The flow of a pipe follows from its slope and diameter | covered since [#587](https://github.com/axioval/engine/issues/587) | `@power`, `fall_in_flow` | flow-in-section |
| DIN EN 12056-2 | Every fixture reaches a stack | covered | `@aggregate` | network-reaches |
| DIN 1986-100 | Cleaning openings lie at stated intervals | covered since [#592](https://github.com/axioval/engine/issues/592) | `network_length` | network-limit |
| DIN 1986-100 | Fixtures below the backflow level are protected | covered since [#598](https://github.com/axioval/engine/issues/598) | `elevation_above_datum` | zone-level-limit |
| DIN 1946-6 | Extract air for bathrooms and kitchens | covered | `related-count`, `property-value` | **related-count** |
| DIN EN 16798-3 | Air speed in a duct stays below a limit | covered | `section_area`, `property-comparison` | flow-in-section |
| VDI 6022 | Intakes keep 3 m above the ground | covered | `above_terrain` | height-to-terrain-at-every-place |
| VDI 6022 | Intakes and exhausts keep apart | covered | `distance` | **distance** |
| VDI 6022 | Inspection openings are reachable | covered | `component-clearance` | **component-clearance** |
| DIN EN 12237 | Ducts have at most a number of fittings to the outlet | covered since [#592](https://github.com/axioval/engine/issues/592) | `network_count` | network-limit |
| Building energy act | Pipe insulation by diameter | covered | `@lookup`, `property-comparison` | insulation-by-place |
| VDI 2050 | Plant rooms leave room for service and removal | covered | `component-clearance`, `free-floor-rectangle` | **component-clearance** |
| VDI 3805 | Equipment names its maker and type | covered | `property-required` | **property-required** |
| DIN VDE 0100-701 | Sockets keep 0.60 m from the shower | covered | `distance` | **distance** |
| DIN 18015-1 | Sockets and lights for each kind of room | covered | `table-allocation`, `related-count` | **table-allocation** |
| DIN 18015-3 | Cables run in their zones of the wall | covered | `bottom_above_level`, `distance` | placement-in-host |
| DIN VDE 0100-520 | Power and data cables keep apart | covered | `distance` | **distance** |
| DIN VDE 0100-520 | Voltage drop along the longest circuit | covered since [#592](https://github.com/axioval/engine/issues/592) | `network_sum` | network-limit |
| DIN 18017-3 | Shafts are continuous and large enough | covered | `light-well`, `well_section_area` | **light-well** |
| Coordination | Services have openings where they pass walls | covered | `clash_pairs`, `related-count` | opening-allowance |
| Coordination | Openings are larger than the service by an allowance | covered | `containment`, `extent` | opening-allowance |
| Coordination | No service crosses a beam | covered | `clash` | **clash** |
| Boiler rooms | A chimney rises 0.40 m above the ridge | covered | `roof_features`, `distance_to_feature` | terminal-above-roof |
| Refrigerants | Charge of a system for its room volume | covered | `@aggregate`, `volume` | volume-per-load |

### Structure and civil works

| Document | Requirement | Status | Blocks | Composite |
|---|---|---|---|---|
| DIN EN 1992-1-1 | Concrete cover by exposure class | covered | `cover`, `@lookup` | **keyed-limit** |
| DIN EN 1992-1-1 | Bars keep their spacing | covered | `line_spacing` | spacing-along-line |
| DIN EN 1992-1-1 | Reinforcement ratio lies between bounds | covered | `volume`, `area-ratio` | fill-ratio |
| DIN EN 1992-1-1 | Slab depth for its span | covered | `thickness`, `distance` | slenderness-limit |
| DIN EN 1992-1-1 | Bars overlap by the lap length | covered since [#601](https://github.com/axioval/engine/issues/601) | `parallel_runs`, `@lookup` | lap-offset |
| DIN EN 1993-1-1 | Sections come from the agreed list | covered | `allowed-profile` | **allowed-profile** |
| DIN EN 1993-1-8 | Bolts keep edge distances | covered | `distance` | **distance** |
| DIN EN 1996-1-1 | Masonry walls have a least thickness | covered | `thickness` | **keyed-limit** |
| DIN EN 1996-1-1 | Chases stay shallow enough | covered | `recess-width`, `recesses` | **recess-width** |
| DIN 4172 | Dimensions follow the module | covered | `@round`, `extent` | grid-and-module |
| Structural design | Columns stand on grid crossings | covered since [#591](https://github.com/axioval/engine/issues/591) | `grid_distance` | grid-and-module |
| Structural design | Bearing walls run along grid axes | covered since [#591](https://github.com/axioval/engine/issues/591) | `grid_axes` | grid-and-module |
| Structural design | Columns stand above one another | covered | `plan_overlap`, `stack_distance` | grid-and-module |
| Structural design | Load effects stay below resistance | outside the model | `@catalogue` |  |
| DIN 1054 | Foundations lie below frost depth | covered since [#637](https://github.com/axioval/engine/issues/637) | `terrain_distances` | height-to-terrain-at-every-place |
| DIN 4124 | Pits have slopes by soil class | covered | `slope`, `@lookup` | slope-by-class |
| RAL | Curve radii of roads suit the design class | covered | `alignment_radius` | alignment-value-limit |
| RAL | Consecutive radii stand in a stated ratio | covered | `alignment_elements`, `@pairs` | alignment-element-sequence |
| RAL | Gradients stay below a limit | covered | `alignment_gradient` | alignment-value-limit |
| RAL | Crests and sags keep their radii | covered | `alignment_vertical_radius` | alignment-value-limit |
| RAL | Stopping sight distance is available | covered | `available_sight_distance` | sight-distance-along |
| RAL | Superelevation changes slowly enough | covered | `rate_along`, `cross_fall` | alignment-value-limit |
| RASt | Junctions leave lorries room to turn | covered since [#597](https://github.com/axioval/engine/issues/597) | `drivable_targets` | vehicle-reaches-target |
| RASt | Footways are 2.50 m wide | covered since [#633](https://github.com/axioval/engine/issues/633) | `narrowest_width` | clear-way-width |
| ZTV-ING | Decks fall towards the drains | covered | `cross_fall`, `undrained_area` | drainage-of-surface |
| RE-ING | Clearance profile below a bridge is free | covered | `envelope_intrusions`, `height_above_gradient` | clearance-gauge |
| RE-ING | Parapets have a stated height | covered | `height_above_surface`, `guard_edges` | guard-by-fall-height |
| Rail guidelines | Cant and its change stay below limits | covered | `alignment_cant`, `rate_along` | alignment-value-limit |
| Rail guidelines | The structure gauge is free | covered | `envelope_intrusions` | clearance-gauge |
| Rail guidelines | Platforms lie at a stated distance and height | covered | `offset`, `height_above_gradient` | offset-from-alignment |
| Tunnels | Emergency exits lie at stated intervals | covered | `station`, `@pairs` | interval-along-alignment |

### Information

| Document | Requirement | Status | Blocks | Composite |
|---|---|---|---|---|
| DIN EN ISO 19650 | Files are named by the convention | covered | `@compare` | code-in-catalogue |
| DIN EN ISO 19650 | Every element has its agreed properties | covered | `property-requirements` | **property-requirements** |
| DIN EN ISO 7817-1 | Properties by phase of the project | covered | `property-requirements`, `@lookup` | **property-requirements** |
| VDI 2552 | Elements carry a classification | covered | `classification` | **classification** |
| DIN 276 | Elements carry a cost group that fits their kind | covered | `classification`, `selector-conformance` | **classification** |
| Exchange requirements | The project uses the agreed length unit | covered since [#599](https://github.com/axioval/engine/issues/599) | `@source` | file-facts |
| Exchange requirements | The file follows the agreed view definition | covered since [#599](https://github.com/axioval/engine/issues/599) | `@source` | file-facts |
| Exchange requirements | The schema version is as agreed | covered | `@source` | file-facts |
| Exchange requirements | The file stays below a size | covered since [#599](https://github.com/axioval/engine/issues/599) | `@source` | file-facts |
| Exchange requirements | The coordinate reference system is EPSG:25832 | covered since [#598](https://github.com/axioval/engine/issues/598) | `@source` | file-facts |
| Exchange requirements | All models share one origin | covered | `coordinate-consistency` | **coordinate-consistency** |
| Exchange requirements | Elements are assigned to their storey | covered | `related-count`, `bottom_above_level` | element-in-storey |
| Exchange requirements | Storeys are named and ordered | covered | `name-sequence`, `level-spacing` | **name-sequence** |
| Exchange requirements | Room numbers start with the storey's number | covered since [#588](https://github.com/axioval/engine/issues/588) | `@extract`, `@toNumber` | text-pattern-from-properties |
| Exchange requirements | Room numbers are unique | covered | `unique-value` | **unique-value** |
| Exchange requirements | Spaces fill the storey without overlap | covered | `space-validation`, `unallocated_share` | **space-validation** |
| Exchange requirements | No element is there twice | covered | `clash`, `duplicate_count` | **clash** |
| Exchange requirements | Elements lie on the agreed layers | covered | `property-value` | **property-value** |
| Exchange requirements | Disciplines have their agreed colours | covered since [#600](https://github.com/axioval/engine/issues/600) | `property-value` | **property-value** |
| Exchange requirements | Walls end at each storey | covered | `bottom_above_level`, `level_height` | element-in-storey |
| Exchange requirements | No proxies are used | covered | `object-count` | **object-count** |
| Exchange requirements | Bodies are swept solids where possible | covered | `property-value` | **property-value** |
| Exchange requirements | Bodies stay light | covered | `triangle-count` | **triangle-count** |
| Exchange requirements | Every element belongs to a system | covered | `related-count` | **related-count** |
| Exchange requirements | External elements are marked as such | covered | `external-wall-validation` | **external-wall-validation** |
| Handover | Equipment has a maintenance manual with a location | covered since [#593](https://github.com/axioval/engine/issues/593) | `documents` | documents-and-approvals |
| Handover | Inspections are at most two years old | covered since [#589](https://github.com/axioval/engine/issues/589) | `@addMonths` | date-interval |
| Handover | Warranties run at least five years | covered since [#589](https://github.com/axioval/engine/issues/589) | `@addMonths`, `@daysBetween` | date-interval |
| Handover | Serial numbers are stated and unique | covered | `property-required`, `unique-value` | **property-required** |
| Scheduling | Every element belongs to a task | covered | `related-count` | **related-count** |
| Scheduling | Tasks start and end within the milestones | covered since [#602](https://github.com/axioval/engine/issues/602) | `@compare` | date-interval |

### Judgement

| Document | Requirement | Status | Blocks | Composite |
|---|---|---|---|---|
| State building codes | The building does not disfigure its surroundings | judgement |  |  |
| State building codes | Escape routes are clearly recognisable | judgement |  |  |
| Workplace ordinance | The lighting is adequate | judgement |  |  |
| State building codes | Traffic safety is ensured | judgement |  |  |
| Heritage law | Alterations respect the monument | judgement |  |  |
| Contract terms | Work follows the recognised rules of the trade | judgement |  |  |
