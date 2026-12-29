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
| Fire safety | 40 | 30 | 6 | 2 | 2 | 0 |
| Workplaces | 14 | 12 | 0 | 1 | 1 | 0 |
| Areas | 8 | 7 | 1 | 0 | 0 | 0 |
| Parking | 8 | 6 | 2 | 0 | 0 | 0 |
| Planning law | 17 | 13 | 3 | 0 | 1 | 0 |
| Roof and envelope | 22 | 15 | 3 | 0 | 4 | 0 |
| Building services | 32 | 23 | 9 | 0 | 0 | 0 |
| Structure and civil works | 31 | 24 | 4 | 2 | 1 | 0 |
| Information | 31 | 21 | 10 | 0 | 0 | 0 |
| Judgement | 6 | 0 | 0 | 0 | 0 | 6 |
| **All** | 261 | 199 | 40 | 5 | 11 | 6 |

239 of the 244 requirements of the sample that a model can answer can be composed,
40 of them only with the blocks added in #587 to #593 and #597 to #602. The other
five were listed as covered until the third sample showed they are not: the width
of a corridor or way is not measured ([#633](https://github.com/axioval/engine/issues/633)), and the depth under supplied terrain
is known only against its mean ([#637](https://github.com/axioval/engine/issues/637)).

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
of them can be composed. The others need one of 29 primitives, each with an issue
under [#631](https://github.com/axioval/engine/issues/631). As the sample was made to find gaps, that is
no measure of how much of the standards is covered.

The first and the third sample were also grouped by the
[composite](./terms.md) each requirement needs. The 71 built-in ones cover 34 % of
the 801. With 104 more it is 90 %, with 157 more 99 %. They are listed in
[axioval/library#7](https://github.com/axioval/library/issues/7).

## Requirements

A name with `@` is an expression operator or a selector, any other a measured
value, a list or a capability.

### Access and use

| Document | Requirement | Status | Blocks |
|---|---|---|---|
| State building codes | A habitable room is at least 2.40 m high | covered | `clear_height` |
| State building codes | An attic room has its clear height over half its floor | covered since [#590](https://github.com/axioval/engine/issues/590) | `floor_area_by_height` |
| State building codes | A storey counts as full with a stated height over a share of its area | covered since [#590](https://github.com/axioval/engine/issues/590) | `floor_area_by_height`, `zone_area` |
| State building codes | Windows of a room amount to an eighth of its floor area | covered | `area`, `light_area`, `@aggregate` |
| State building codes | A flat has a bathroom and a kitchen | covered | `group-composition` |
| State building codes | A storage room of a stated size belongs to every flat | covered | `group-composition`, `plan_area` |
| State building codes | Buildings above a height of the top floor need a lift | covered | `above_terrain`, `object-count` |
| State building codes | One lift reaches every storey and holds a stretcher | covered | `related-count`, `free-floor-rectangle` |
| State building codes | The building class follows from height, units and areas | covered | `above_terrain`, `plan_area`, `@classification` |
| State building codes | Handrails are present on stairs | covered | `handrails`, `stair-geometry` |
| State building codes | Guards of 0.90 m, 1.10 m above a fall height of 12 m | covered | `guard_edges`, `horizontal-guard` |
| State building codes | Window sills lie at a minimum height above the floor where one may fall | covered | `sill_height`, `above_terrain` |
| State building codes | Glazed doors down to the floor are marked | outside the model |  |
| State building codes | Waste containers stand within reach of the flats | covered | `travel_distance`, `space-distance` |
| State building codes | A play area is provided above a number of flats | covered | `object-count`, `relative-count` |
| State building codes | Bicycle spaces by the size of the flats | covered | `relative-count`, `@lookup` |

### Accessibility

| Document | Requirement | Status | Blocks |
|---|---|---|---|
| DIN 18040-2 | Doors have a clear width of 0.90 m | covered | `door_clear_width` |
| DIN 18040-2 | Movement area of 1.50 m by 1.50 m in front of fixtures | covered | `component-clearance` |
| DIN 18040-1 | A turning area lies in every accessible room | covered | `free-floor-circle` |
| DIN 18040-1 | Thresholds are at most 20 mm high | covered | `threshold_step` |
| DIN 18040-1 | Ramps slope at most 6 percent | covered | `ramp-geometry`, `slope` |
| DIN 18040-1 | Ramps have a landing after 6 m | covered | `landing_count`, `landings`, `runs` |
| DIN 18040-1 | Corridors are 1.50 m wide with passing places | covered | `local-circulation`, `clear_width` |
| DIN 18040-1 | A step-free way leads from the entrance to every public room | covered | `accessible-route` |
| DIN 18040-1 | Transfer areas beside the toilet | covered | `component-clearance` |
| DIN 18040-1 | The toilet reaches 0.70 m deep and stands 46 to 48 cm high | covered | `extent`, `height_above_surface` |
| DIN 18040-1 | Doors of toilets open outward | covered | `door-swing` |
| DIN 18040-1 | Controls lie 0.85 m above the floor | covered | `bottom_above_level` |
| DIN 18040-1 | Controls keep 0.50 m from corners | covered | `distance` |
| DIN 18040-1 | Handrails run on past the first and last step by 0.30 m | covered | `rail_extensions` |
| DIN 18040-1 | The ends of handrails are led down or to the side, not left in the air | covered | `handrail_ends` |
| DIN 18040-1 | Tactile strips lie before the stairs | covered | `tactile_strips`, `missing_tactile_strips` |
| DIN 18040-1 | Door signs contrast with their background | outside the model |  |
| DIN 18040-1 | Lift cars are at least 1.10 m by 1.40 m | covered | `free-floor-rectangle` |
| DIN 18040-1 | A waiting area of 1.50 m by 1.50 m lies before the lift | covered | `component-clearance` |
| DIN 18040-1 | Cross fall of ways is at most 2.5 percent | covered | `cross_fall` |
| DIN 18040-3 | Crossings have kerbs of a stated height | covered | `height_above_surface` |
| DIN 18040-3 | Resting places lie at stated intervals | covered | `line_spacing`, `travel_distance` |
| DIN 32984 | Guiding strips lead without a gap to the entrance | covered | `parallel_pairs`, `distance` |

### Stairs and doors

| Document | Requirement | Status | Blocks |
|---|---|---|---|
| DIN 18065 | Riser and going keep the step length of 59 to 65 cm | covered | `steps`, `stair-geometry` |
| DIN 18065 | Risers of one flight differ by at most 5 mm | covered | `steps`, `@pairs` |
| DIN 18065 | Headroom above the walking line is 2.00 m | covered | `headroom` |
| DIN 18065 | A landing follows after 18 risers | covered | `flight_rise`, `steps`, `landings` |
| DIN 18065 | The clear width suits the kind of building | covered | `flight_width`, `@lookup` |
| DIN 18065 | Winders keep a going at the narrow end | covered | `steps` |
| DIN 18065 | Openings between treads stay below 12 cm | covered | `steps` |
| DIN 18065 | The handrail lies 80 to 115 cm above the nosing | covered | `rail_heights` |
| DIN 18065 | The gap between flight and wall is at most 6 cm | covered | `distance` |
| DIN 18065 | Guard bars are at most 12 cm apart | covered | `line_spacing`, and for a railing of one body `barrier_openings` |
| DIN 18065 | Doors do not swing over a landing's needed width | covered | `landing_door_conflicts`, `landing_swings` |
| ASR A1.7 | Powered gates state their safety devices | covered | `property-required` |
| DIN EN 16005 | Automatic doors keep a safe distance from walls when open | covered | `swing_spaces`, `distance` |

### Fire safety

| Document | Requirement | Status | Blocks |
|---|---|---|---|
| State building codes | Escape routes are at most 35 m long | covered | `travel_distance`, `escape-route` |
| State building codes | Every storey with habitable rooms has two independent escape routes | covered | `escape-route` |
| State building codes | Stairs needed for escape lead directly outside | covered | `space-connection` |
| State building codes | Fire walls stand at most 40 m apart | covered | `wall-spacing`, `extent` |
| State building codes | Fire walls rise 0.30 m above the roof | covered | `height_above_surface` |
| State building codes | Openings lie 1.25 m from a fire wall in the roof | covered | `distance` |
| State building codes | Doors in rated walls carry a rating | covered | `property-required`, `property-comparison` |
| State building codes | A rating written REI 90 is at least 60 minutes | covered since [#588](https://github.com/axioval/engine/issues/588) | `@extract`, `@toNumber` |
| State building codes | The rating of a door follows from that of its wall | covered since [#588](https://github.com/axioval/engine/issues/588) | `@extract`, `@toNumber`, `property-comparison` |
| State building codes | Fire compartments stay below a stated area | covered | `plan_area`, `@derivedGroup` |
| State building codes | Rescue windows are at least 0.90 m by 1.20 m clear | covered | `light_size`, `light_area` |
| State building codes | Rescue windows have a sill of at most 1.20 m | covered | `sill_height` |
| State building codes | Rescue windows lie within reach of the ladder | covered | `above_terrain` |
| State building codes | Facades meeting in an inner corner have closed parts near it | covered | `angle_to`, `distance` |
| State building codes | Buildings keep 5 m apart on one plot | covered | `distance` |
| Fire brigade areas guideline | Access ways are 3 m wide and 3.50 m high | in part, open [#633](https://github.com/axioval/engine/issues/633) | `clear_width`, `headroom` |
| Fire brigade areas guideline | Curves of access ways suit the outer radius of the engine | covered since [#597](https://github.com/axioval/engine/issues/597) | `edge_curves`, `drivable_targets` |
| Fire brigade areas guideline | Set-up areas lie 3 to 9 m from the wall | covered | `distance` |
| Fire brigade areas guideline | Set-up areas slope at most 5 percent | covered | `slope` |
| Fire brigade areas guideline | Ramps of access ways keep 8 m from curves | covered since [#597](https://github.com/axioval/engine/issues/597) | `edge_curves`, `distance`, where the curves are objects of their own |
| Assembly places guideline | Escape widths of 1.20 m for each 200 people | covered | `escape-route`, `@ceil` |
| Assembly places guideline | At most 10 seats lie between two aisles | covered | `parallel_pairs`, `object-count` |
| High-rise guideline | Fire brigade lifts lie at most 50 m from every point | covered | `travel_distance` |
| High-rise guideline | Safety stairs have a lobby | covered | `space-connection` |
| School buildings guideline | Corridors have a clear width by the number of pupils | in part, open [#633](https://github.com/axioval/engine/issues/633) | `clear_widths`, `@lookup` |
| Industrial buildings guideline | Fire compartment area by fire load and extinguishing system | outside the model | `keyed-limit` |
| Industrial buildings guideline | Smoke outlets amount to a share of the floor area | covered | `area-ratio` |
| Garage regulation | Garages above 1000 m² have two exits | covered | `escape-route`, `plan_area` |
| DIN 14676 | A smoke detector is in every bedroom and corridor | covered | `related-count`, `group-composition` |
| DIN VDE 0833-2 | A detector covers at most a stated area | covered | `effective-coverage` |
| DIN VDE 0833-2 | Detectors keep 0.50 m from walls | covered | `distance` |
| DIN EN 12845 | Sprinklers are at most 4 m apart | covered | `distance`, `line_spacing` |
| DIN EN 12845 | Sprinklers keep free space below them | covered | `component-clearance` |
| ASR A2.2 | An extinguisher lies within 20 m on foot | covered | `travel_distance`, `sum_within` |
| ASR A2.2 | Extinguishing units suit the area | covered | `sum_within`, `@interpolate` |
| MLAR | Penetrations of rated walls carry a rated seal | covered | `related-count`, `property-comparison` |
| MLAR | Seals keep a distance to one another | covered | `distance` |
| MLAR | A penetration refers to an approval still valid | covered since [#593](https://github.com/axioval/engine/issues/593) | `documents`, `approvals` |
| Building products | A fire door refers to its certificate | covered since [#593](https://github.com/axioval/engine/issues/593) | `documents` |
| Performance-based design | Smoke stays above a layer height for the time of escape | outside the model |  |

### Workplaces

| Document | Requirement | Status | Blocks |
|---|---|---|---|
| ASR A1.2 | A room holds 8 m² for the first workplace and 6 m² for each other | covered | `keyed-limit`, `relative-count` |
| ASR A1.2 | The clear height follows from the floor area | covered | `clear_height`, `@lookup` |
| ASR A1.2 | Air volume of 12 m³ for each person | covered | `volume`, `relative-count` |
| ASR A1.2 | A movement area of 1.50 m² lies at the desk | covered | `component-clearance` |
| ASR A1.8 | Ways are wide enough for the number of users | in part, open [#633](https://github.com/axioval/engine/issues/633) | `local-circulation`, `@lookup` |
| ASR A2.3 | Escape doors open in the direction of escape | covered | `door-swing`, `escape-route` |
| ASR A3.4 | Windows amount to a tenth of the floor area | covered | `area`, `light_area` |
| ASR A3.4 | A workplace has a view outside | covered | `component-visibility` |
| ASR A3.4 | Illuminance suits the task | outside the model | `property-value` |
| ASR A4.1 | Toilets by the number of staff | covered | `relative-count`, `@lookup` |
| ASR A4.1 | Toilets lie within 50 m and one storey | covered | `travel_distance`, `space-distance` |
| ASR A4.2 | A break room holds 1 m² for each person | covered | `relative-count`, `plan_area` |
| ASR A4.3 | A first-aid room is present above a number of staff | covered | `object-count` |
| ASR A2.1 | Falls above 1 m are guarded | covered | `horizontal-guard` |

### Areas

| Document | Requirement | Status | Blocks |
|---|---|---|---|
| Living area regulation | Floor under 1 m counts nothing, up to 2 m half | covered since [#590](https://github.com/axioval/engine/issues/590) | `floor_area_by_height` |
| Living area regulation | Balconies count a quarter | covered | `plan_area`, `@lookup` |
| DIN 277 | Gross area is the sum of net and construction area | covered | `plan_area`, `zone_area`, `property-comparison` |
| DIN 277 | Every room has a use category | covered | `property-required`, `unclassified-object` |
| DIN 277 | Stated areas agree with the geometry | covered | `property-comparison`, `area` |
| Room programmes | Each kind of room is present in number and size | covered | `table-allocation` |
| Room programmes | Rooms of one department lie together | covered | `space-connection`, `space-distance` |
| DIN 13080 | Hospital functions are adjacent as planned | covered | `space-connection` |

### Parking

| Document | Requirement | Status | Blocks |
|---|---|---|---|
| Garage regulation | Bays are 2.50 m wide, wider beside a wall | covered | `parking-bay`, `obstructed_end_spaces` |
| Garage regulation | Aisles suit the angle and width of the bays | covered | `parking-bay`, `zone_checks` |
| Garage regulation | Ramps slope at most 15 percent | covered | `ramp-geometry` |
| Garage regulation | Curved ramps keep an inner radius of 5 m | covered since [#597](https://github.com/axioval/engine/issues/597) | `edge_curves` |
| Garage regulation | The clear height is 2 m | covered | `headroom`, `clear_height` |
| Garage regulation | Flat stretches lie before steep ramps | covered | `runs`, `@pairs` |
| EAR | Cars can turn into every bay | covered since [#597](https://github.com/axioval/engine/issues/597) | `drivable_targets` |
| Municipal statutes | Parking spaces by floor area and use | covered | `relative-count`, `@ceil`, `@lookup` |

### Planning law

| Document | Requirement | Status | Blocks |
|---|---|---|---|
| Land use ordinance | Footprints cover at most a share of the plot | covered | `zone_footprint_area`, `zone_area` |
| Land use ordinance | Floor area over plot area stays within the ratio | covered | `zone_floor_area`, `zone_area` |
| Land use ordinance | Built volume over plot area stays within the ratio | covered | `envelope_volume`, `zone_area` |
| Land use ordinance | The number of full storeys is limited | covered since [#590](https://github.com/axioval/engine/issues/590) | `floor_area_by_height` |
| State building codes | Setbacks of 0.4 of the wall height, at least 3 m | covered | `setback_depth`, `setback_outside_area` |
| State building codes | Setback areas do not overlap | covered | `setback_overlap_area` |
| State building codes | Dormers and bays stay small enough not to count | covered | `setback_area`, `extent` |
| Zoning plan | Buildings stay within the building line | covered | `zone_outside_area` |
| Zoning plan | Buildings stand on the building line | covered | `zone_distance` |
| Zoning plan | Eaves and ridge height above the reference point | covered | `above_terrain`, `roof_features` |
| Zoning plan | Eaves height as an absolute height above sea level | covered since [#598](https://github.com/axioval/engine/issues/598) | `elevation_above_datum` |
| Zoning plan | Roof pitch between stated bounds | covered | `slope`, `zone_angle` |
| Zoning plan | The ridge runs as drawn | covered | `zone_angle`, `bearing` |
| Zoning plan | Flat roofs are planted | covered | `slope`, `property-value` |
| Zoning plan | Trees to be kept lie clear of the pit | covered | `zone_distance` |
| Flood protection | Floors lie above the flood level stated above sea level | covered since [#598](https://github.com/axioval/engine/issues/598) | `elevation_above_datum` |
| Neighbour law | Shadows of the building on neighbours stay below stated hours | outside the model |  |

### Roof and envelope

| Document | Requirement | Status | Blocks |
|---|---|---|---|
| Roofing trade rules | Roof pitch suits the covering | covered | `slope`, `@lookup` |
| Roofing trade rules | Flat roofs fall at least 2 percent | covered | `slope`, `undrained_area` |
| Roofing trade rules | Upstands rise 15 cm above the surface | covered | `height_above_surface` |
| Roofing trade rules | Water reaches an outlet from every point | covered | `undrained_area`, `drainage_path` |
| Roofing trade rules | Outlets keep 30 cm from upstands | covered | `distance` |
| Roofing trade rules | Overlap of tiles by pitch | outside the model |  |
| DIN 18531 | Two outlets or an emergency overflow for each roof area | covered | `related-count`, `object-count` |
| DIN 1986-100 | The outflow of a roof area by rain intensity | covered since [#587](https://github.com/axioval/engine/issues/587) | `@power`, `zone_value` |
| Building energy act | U-values stay below their limits | covered | `layers`, `@catalogue` |
| Building energy act | The surface to volume ratio is computed | covered | `compactness`, `envelope_area` |
| Building energy act | Window share of a facade by orientation | covered | `azimuth`, `envelope_area` |
| Building energy act | Primary energy demand stays below the reference | outside the model | `@catalogue` |
| DIN 4108-3 | The vapour barrier lies on the warm side | covered | `layers`, `@pairs` |
| DIN 4108-2 | Solar gain by window area, orientation and shading | covered | `azimuth`, `light_area`, `@lookup` |
| DIN 4109 | A separating wall reaches its sound reduction | covered | `property-comparison` |
| DIN 4109 | The resulting sound reduction of a composed facade | covered since [#587](https://github.com/axioval/engine/issues/587) | `@log10`, `@power` |
| DIN 4109 | Sound levels of several sources add up | covered since [#587](https://github.com/axioval/engine/issues/587) | `@log10`, `@power` |
| DIN 4109 | Quiet rooms do not adjoin loud ones | covered | `space-connection` |
| DIN EN 17037 | A room sees the sky over a share of its floor | outside the model |  |
| DIN EN 17037 | A room has a stated number of hours of sun | outside the model |  |
| DIN 5034 | Obstruction angles before windows stay low | covered | `obstruction_angle` |
| DIN 18008 | Glazing above head height is laminated | covered | `height_above_surface`, `property-value` |

### Building services

| Document | Requirement | Status | Blocks |
|---|---|---|---|
| DVGW W 551 | At most 3 litres stand between heater and tap | covered since [#592](https://github.com/axioval/engine/issues/592) | `network_volume` |
| DVGW W 551 | Circulation reaches the last tap within a stated length | covered since [#592](https://github.com/axioval/engine/issues/592) | `network_length` |
| DIN 1988-200 | Hot and cold pipes keep apart | covered | `distance` |
| DIN 1988-200 | Pipes in outer walls are avoided | covered | `clash_pairs`, `declared_external` |
| DIN EN 12056-2 | Branch pipes fall at least 1 percent | covered | `fall_in_flow` |
| DIN EN 12056-2 | An unventilated branch is at most 4 m long | covered since [#592](https://github.com/axioval/engine/issues/592) | `network_length` |
| DIN EN 12056-2 | An unventilated branch has at most three bends | covered since [#592](https://github.com/axioval/engine/issues/592) | `network_count` |
| DIN EN 12056-2 | The diameter suits the connected units | covered | `@aggregate`, `@lookup` |
| DIN EN 12056-2 | The flow of a pipe follows from its slope and diameter | covered since [#587](https://github.com/axioval/engine/issues/587) | `@power`, `fall_in_flow` |
| DIN EN 12056-2 | Every fixture reaches a stack | covered | `@aggregate` |
| DIN 1986-100 | Cleaning openings lie at stated intervals | covered since [#592](https://github.com/axioval/engine/issues/592) | `network_length` |
| DIN 1986-100 | Fixtures below the backflow level are protected | covered since [#598](https://github.com/axioval/engine/issues/598) | `elevation_above_datum` |
| DIN 1946-6 | Extract air for bathrooms and kitchens | covered | `related-count`, `property-value` |
| DIN EN 16798-3 | Air speed in a duct stays below a limit | covered | `section_area`, `property-comparison` |
| VDI 6022 | Intakes keep 3 m above the ground | covered | `above_terrain` |
| VDI 6022 | Intakes and exhausts keep apart | covered | `distance` |
| VDI 6022 | Inspection openings are reachable | covered | `component-clearance` |
| DIN EN 12237 | Ducts have at most a number of fittings to the outlet | covered since [#592](https://github.com/axioval/engine/issues/592) | `network_count` |
| Building energy act | Pipe insulation by diameter | covered | `@lookup`, `property-comparison` |
| VDI 2050 | Plant rooms leave room for service and removal | covered | `component-clearance`, `free-floor-rectangle` |
| VDI 3805 | Equipment names its maker and type | covered | `property-required` |
| DIN VDE 0100-701 | Sockets keep 0.60 m from the shower | covered | `distance` |
| DIN 18015-1 | Sockets and lights for each kind of room | covered | `table-allocation`, `related-count` |
| DIN 18015-3 | Cables run in their zones of the wall | covered | `bottom_above_level`, `distance` |
| DIN VDE 0100-520 | Power and data cables keep apart | covered | `distance` |
| DIN VDE 0100-520 | Voltage drop along the longest circuit | covered since [#592](https://github.com/axioval/engine/issues/592) | `network_sum` |
| DIN 18017-3 | Shafts are continuous and large enough | covered | `light-well`, `well_section_area` |
| Coordination | Services have openings where they pass walls | covered | `clash_pairs`, `related-count` |
| Coordination | Openings are larger than the service by an allowance | covered | `containment`, `extent` |
| Coordination | No service crosses a beam | covered | `clash` |
| Boiler rooms | A chimney rises 0.40 m above the ridge | covered | `roof_features`, `distance_to_feature` |
| Refrigerants | Charge of a system for its room volume | covered | `@aggregate`, `volume` |

### Structure and civil works

| Document | Requirement | Status | Blocks |
|---|---|---|---|
| DIN EN 1992-1-1 | Concrete cover by exposure class | covered | `cover`, `@lookup` |
| DIN EN 1992-1-1 | Bars keep their spacing | covered | `line_spacing` |
| DIN EN 1992-1-1 | Reinforcement ratio lies between bounds | covered | `volume`, `area-ratio` |
| DIN EN 1992-1-1 | Slab depth for its span | covered | `thickness`, `distance` |
| DIN EN 1992-1-1 | Bars overlap by the lap length | covered since [#601](https://github.com/axioval/engine/issues/601) | `parallel_runs`, `@lookup` |
| DIN EN 1993-1-1 | Sections come from the agreed list | covered | `allowed-profile` |
| DIN EN 1993-1-8 | Bolts keep edge distances | covered | `distance` |
| DIN EN 1996-1-1 | Masonry walls have a least thickness | covered | `thickness` |
| DIN EN 1996-1-1 | Chases stay shallow enough | covered | `recess-width`, `recesses` |
| DIN 4172 | Dimensions follow the module | covered | `@round`, `extent` |
| Structural design | Columns stand on grid crossings | covered since [#591](https://github.com/axioval/engine/issues/591) | `grid_distance` |
| Structural design | Bearing walls run along grid axes | covered since [#591](https://github.com/axioval/engine/issues/591) | `grid_axes` |
| Structural design | Columns stand above one another | covered | `plan_overlap`, `stack_distance` |
| Structural design | Load effects stay below resistance | outside the model | `@catalogue` |
| DIN 1054 | Foundations lie below frost depth | in part, open [#637](https://github.com/axioval/engine/issues/637) | `above_terrain` |
| DIN 4124 | Pits have slopes by soil class | covered | `slope`, `@lookup` |
| RAL | Curve radii of roads suit the design class | covered | `alignment_radius` |
| RAL | Consecutive radii stand in a stated ratio | covered | `alignment_elements`, `@pairs` |
| RAL | Gradients stay below a limit | covered | `alignment_gradient` |
| RAL | Crests and sags keep their radii | covered | `alignment_vertical_radius` |
| RAL | Stopping sight distance is available | covered | `available_sight_distance` |
| RAL | Superelevation changes slowly enough | covered | `rate_along`, `cross_fall` |
| RASt | Junctions leave lorries room to turn | covered since [#597](https://github.com/axioval/engine/issues/597) | `drivable_targets` |
| RASt | Footways are 2.50 m wide | in part, open [#633](https://github.com/axioval/engine/issues/633) | `clear_width`, `station_section_thickness` |
| ZTV-ING | Decks fall towards the drains | covered | `cross_fall`, `undrained_area` |
| RE-ING | Clearance profile below a bridge is free | covered | `envelope_intrusions`, `height_above_gradient` |
| RE-ING | Parapets have a stated height | covered | `height_above_surface`, `guard_edges` |
| Rail guidelines | Cant and its change stay below limits | covered | `alignment_cant`, `rate_along` |
| Rail guidelines | The structure gauge is free | covered | `envelope_intrusions` |
| Rail guidelines | Platforms lie at a stated distance and height | covered | `offset`, `height_above_gradient` |
| Tunnels | Emergency exits lie at stated intervals | covered | `station`, `@pairs` |

### Information

| Document | Requirement | Status | Blocks |
|---|---|---|---|
| DIN EN ISO 19650 | Files are named by the convention | covered | `@compare` |
| DIN EN ISO 19650 | Every element has its agreed properties | covered | `property-requirements` |
| DIN EN ISO 7817-1 | Properties by phase of the project | covered | `property-requirements`, `@lookup` |
| VDI 2552 | Elements carry a classification | covered | `classification` |
| DIN 276 | Elements carry a cost group that fits their kind | covered | `classification`, `selector-conformance` |
| Exchange requirements | The project uses the agreed length unit | covered since [#599](https://github.com/axioval/engine/issues/599) | `@source` |
| Exchange requirements | The file follows the agreed view definition | covered since [#599](https://github.com/axioval/engine/issues/599) | `@source` |
| Exchange requirements | The schema version is as agreed | covered | `@source` |
| Exchange requirements | The file stays below a size | covered since [#599](https://github.com/axioval/engine/issues/599) | `@source` |
| Exchange requirements | The coordinate reference system is EPSG:25832 | covered since [#598](https://github.com/axioval/engine/issues/598) | `@source` |
| Exchange requirements | All models share one origin | covered | `coordinate-consistency` |
| Exchange requirements | Elements are assigned to their storey | covered | `related-count`, `bottom_above_level` |
| Exchange requirements | Storeys are named and ordered | covered | `name-sequence`, `level-spacing` |
| Exchange requirements | Room numbers start with the storey's number | covered since [#588](https://github.com/axioval/engine/issues/588) | `@extract`, `@toNumber` |
| Exchange requirements | Room numbers are unique | covered | `unique-value` |
| Exchange requirements | Spaces fill the storey without overlap | covered | `space-validation`, `unallocated_share` |
| Exchange requirements | No element is there twice | covered | `clash`, `duplicate_count` |
| Exchange requirements | Elements lie on the agreed layers | covered | `property-value` |
| Exchange requirements | Disciplines have their agreed colours | covered since [#600](https://github.com/axioval/engine/issues/600) | `property-value` |
| Exchange requirements | Walls end at each storey | covered | `bottom_above_level`, `level_height` |
| Exchange requirements | No proxies are used | covered | `object-count` |
| Exchange requirements | Bodies are swept solids where possible | covered | `property-value` |
| Exchange requirements | Bodies stay light | covered | `triangle-count` |
| Exchange requirements | Every element belongs to a system | covered | `related-count` |
| Exchange requirements | External elements are marked as such | covered | `external-wall-validation` |
| Handover | Equipment has a maintenance manual with a location | covered since [#593](https://github.com/axioval/engine/issues/593) | `documents` |
| Handover | Inspections are at most two years old | covered since [#589](https://github.com/axioval/engine/issues/589) | `@addMonths` |
| Handover | Warranties run at least five years | covered since [#589](https://github.com/axioval/engine/issues/589) | `@addMonths`, `@daysBetween` |
| Handover | Serial numbers are stated and unique | covered | `property-required`, `unique-value` |
| Scheduling | Every element belongs to a task | covered | `related-count` |
| Scheduling | Tasks start and end within the milestones | covered since [#602](https://github.com/axioval/engine/issues/602) | `@compare` |

### Judgement

| Document | Requirement | Status | Blocks |
|---|---|---|---|
| State building codes | The building does not disfigure its surroundings | judgement |  |
| State building codes | Escape routes are clearly recognisable | judgement |  |
| Workplace ordinance | The lighting is adequate | judgement |  |
| State building codes | Traffic safety is ensured | judgement |  |
| Heritage law | Alterations respect the monument | judgement |  |
| Contract terms | Work follows the recognised rules of the trade | judgement |  |
