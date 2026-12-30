# Third sample

557 requirements a model can answer, and 6 it cannot, written to find what
[requirement coverage](./requirement-coverage.md) still lacks. They come from
general knowledge of the documents named, in our own words, and were not compared
with the texts. Figures are left out. Take none of them for a rule.

- **Composed of** names catalogue entries that fit, read from the catalogue
  (1.12.0). Rules were run only where it was doubtful whether they fit. A name
  without code marks is a primitive that does not exist yet.
- **Composite** is the check the requirement would be an instance of. One in bold
  is built in, any other is a template of the
  [library](https://github.com/axioval/library/blob/main/packages/templates/COMPOSITES.md),
  and `–` stands for an expression of its own.
- **Open** links the primitive it waits on, or says since which issue it can be
  composed.


## Access and use

| Document | Requirement | Composed of | Composite | Open |
|---|---|---|---|---|
| Model building code | A needed corridor is wide enough for the people it serves | `narrowest_width`, `@lookup` | clear-way-width | since [#633](https://github.com/axioval/engine/issues/633) |
| Model building code | The parts of a corridor behind smoke doors stay below a stated length | `route_legs` | corridor-length-limit | since [#634](https://github.com/axioval/engine/issues/634) |
| Model building code | A corridor with one direction of escape stays below a shorter length | `route_legs` | corridor-length-limit | since [#634](https://github.com/axioval/engine/issues/634) |
| Model building code | A needed stair runs through all storeys it serves in one stairwell | `@aggregate`, `spans-level` | **related-count** |  |
| Model building code | Each storey of a stairwell has a window that opens, of a stated size | `light_area`, `@aggregate` | opening-per-storey |  |
| Model building code | A stairwell has a smoke outlet at its top | `top`, `@aggregate` | position-in-room-height |  |
| Model building code | Building parts in front of the outer wall reach out no further than stated | `uncovered_area` | projection-limit |  |
| Model building code | Building parts in front of the wall take up at most a third of its width | `joined_outline` | projection-limit | since [#647](https://github.com/axioval/engine/issues/647) |
| Model building code | Bathrooms without a window have a vent | `@aggregate` | **related-count** |  |
| Model building code | Rooms below ground are habitable only where the ground beside the windows lies low enough | `terrain_distances` | height-to-terrain-at-every-place | since [#637](https://github.com/axioval/engine/issues/637) |
| Model building code | A light shaft before a cellar window reaches wide enough | `distance`, `extent` | **distance** |  |
| Model building code | Guards at windows with a low sill | `sill_height`, `@aggregate` | guard-by-fall-height |  |
| Model building code | The guard height depends on the fall height | `guard_edges`, `@lookup` | guard-by-fall-height | since [#632](https://github.com/axioval/engine/issues/632) |
| Model building code | A flat's rooms are closed off from other flats and have their own entrance | `adjacent-space`, `@aggregate` | **space-connection** |  |
| Model building code | Buildings of a class have an accessible storey | `above_terrain`, `@aggregate` | **related-count** |  |
| Model building code | A pram and bicycle room is reached step-free | `threshold_step` | **accessible-route** |  |
| Model building code | Lifts hold a wheelchair, and in tall buildings a stretcher | `extent`, `above_terrain` | lift-size |  |
| Model building code | A lift shaft has a vent of a stated share of its plan | `area`, `@aggregate` | **area-ratio** |  |
| Model building code | A stairwell serves no more than a stated number of flats on a storey | `reached_spaces`, `@aggregate` | units-served | since [#643](https://github.com/axioval/engine/issues/643) |
| Model building code | Bathrooms with a floor-level shower have the free area next to it | `clearance_checks` | **component-clearance** |  |
| Model hotel regulation | Every guest room lies on two escape routes | `escape_verdicts` | **escape-route** |  |
| Model hotel regulation | Corridors with a dead end stay below a stated length | `route_legs` | corridor-length-limit | since [#634](https://github.com/axioval/engine/issues/634) |
| Model hotel regulation | Room doors carry a rating and close by themselves | `@property` | **property-requirements** |  |
| Model hotel regulation | A share of the beds lies in accessible rooms | `@aggregate`, `@divide` | share-of-population |  |
| School buildings guideline | Classrooms reach two stairwells or one and the outside | `escape_verdicts` | **escape-route** |  |
| School buildings guideline | Stair width follows the number of pupils in steps | `flight_width`, `reached_spaces`, `@lookup` | stair-dimension-by-table | since [#643](https://github.com/axioval/engine/issues/643) |
| School buildings guideline | Halls crossing storeys have closed parts between them | `@aggregate` | **counterpart-coverage** |  |
| School buildings | The room is no deeper from the board than stated | `farthest_distance` | seat-to-target-view | since [#639](https://github.com/axioval/engine/issues/639) |
| School buildings | Every seat looks at the board within a stated angle | `x`, `y`, `bearing`, `@atan2` | seat-to-target-view |  |
| School buildings | Classroom size by the number of pupils | `area`, `@divide` | area-per-person |  |
| Day-care guidelines | Group rooms hold a stated area for each child | `area`, `@divide` | area-per-person |  |
| Day-care guidelines | Stairs have a second handrail at child height | `rail_heights` | handrail-height-and-count |  |
| Day-care guidelines | Openings in guards hold no child's head | `barrier_openings` | barrier-opening-limit |  |
| Day-care guidelines | Guards offer no footholds | `footholds` | barrier-foothold |  |
| Day-care guidelines | Glazing within reach of children is safety glass | `bottom_above_level`, `@property` | property-by-height |  |
| Assembly places guideline | A row of seats is wide enough between backs and seats | `parallel_pairs` | **wall-spacing** |  |
| Assembly places guideline | Steps of stands keep a stated rise | `steps` | **stair-geometry** |  |
| Assembly places guideline | Stands above a stated step height have guards | `guard_edges` | **horizontal-guard** |  |
| Assembly places guideline | Seats are grouped in blocks of at most a number of rows | `@aggregate`, `@derivedGroup` | **group-composition** |  |
| Assembly places guideline | Wheelchair places by the number of visitors | `@aggregate`, `@ceil` | **relative-count** |  |
| Assembly places guideline | Toilets for visitors by number in steps | `@aggregate`, `@lookup` | count-by-stepped-table | since [#632](https://github.com/axioval/engine/issues/632) |
| Assembly places guideline | Each part of the audience has its own exits by its size | `reached_spaces`, `@lookup` | route-width | since [#643](https://github.com/axioval/engine/issues/643) |
| Assembly places guideline | Stage and hall are divided by a rated wall | `adjacent-across` | separation-between-uses |  |
| Assembly places guideline | An escape route leads through at most one other room | `route_legs` | route-through-spaces | since [#634](https://github.com/axioval/engine/issues/634) |
| Assembly places guideline | The way keeps its width in the direction of escape | `route_legs` | route-width | since [#634](https://github.com/axioval/engine/issues/634) |
| Assembly places guideline | Spectators see over the heads of the row in front | `z`, `x`, `@pairs` | sightline-over-rows |  |
| Sales premises regulation | Main aisles are wide enough | `narrowest_width` | clear-way-width | since [#633](https://github.com/axioval/engine/issues/633) |
| Sales premises regulation | Every point of the sales room lies near a main aisle | `effective_share` | **effective-coverage** |  |
| Sales premises regulation | Exits together are wide enough for the area | `area`, `@aggregate` | route-width |  |
| Sales premises regulation | Smoke sections have a stated area by sprinkler protection | `plan_area`, `@lookup` | **keyed-limit** |  |
| High-rise guideline | Parapets between storeys are high enough against fire spread | `distance` | **distance** |  |
| High-rise guideline | The fire brigade lift car is large enough and stops at each storey | `extent`, `@aggregate` | lift-size |  |
| High-rise guideline | A lobby lies before every fire brigade lift, of a stated area | `area`, `@aggregate` | **space-connection** |  |
| High-rise guideline | Dry risers have an outlet on each storey | `@aggregate` | **related-count** |  |
| High-rise guideline | A stairwell keeps a stated distance between lobby door and stair door | `distance` | **distance** |  |
| Hospital guidelines | Corridors let two beds pass | `narrowest_width` | clear-way-width | since [#633](https://github.com/axioval/engine/issues/633) |
| Hospital guidelines | Beds can be turned from the corridor into the room | `drivable_targets` | vehicle-reaches-target |  |
| Hospital guidelines | Beds keep a stated distance from walls and one another | `distance` | **distance** |  |
| Hospital guidelines | Wards divide into two smoke sections, each able to take the other's beds | `@aggregate`, `@derivedGroup` | capacity-against-demand |  |
| Hospital guidelines | A lift for beds serves every ward | `reached_spaces` | units-served | since [#643](https://github.com/axioval/engine/issues/643) |
| Hospital guidelines | The nurses' station sees the ward corridor | `sight_view` | **component-visibility** |  |
| Temporary structures guideline | Tents keep a stated distance from buildings | `distance` | **distance** |  |

## Accessibility

| Document | Requirement | Composed of | Composite | Open |
|---|---|---|---|---|
| DIN 18040-1 | Doors of large glass carry marks at two heights | `@aggregate`, `bottom_above_level` | **related-count** |  |
| DIN 18040-1 | Marks, signs and door frames contrast in luminance with what is around them | `luminance` | luminance-contrast | since [#668](https://github.com/axioval/engine/issues/668) |
| DIN 18040-1 | Door handles lie at a stated height | `bottom_above_level` | mounting-height |  |
| DIN 18040-1 | Corridors keep their width where doors stand open | `narrowest_width` | clear-way-width | since [#633](https://github.com/axioval/engine/issues/633) |
| DIN 18040-1 | A short stretch of a corridor may be narrower | `narrow_places` | clear-way-width | since [#633](https://github.com/axioval/engine/issues/633) |
| DIN 18040-1 | Objects reaching into a way start low enough for the cane | `bottom_above_level`, `intersects` | mounting-height |  |
| DIN 18040-1 | Counters have a lowered part with room for the knees | `clearance_checks` | **component-clearance** |  |
| DIN 18040-1 | Assembly rooms have wheelchair places with a free area beside | `clearance_checks` | **component-clearance** |  |
| DIN 18040-1 | Ramps have wheel guards of a stated height at both sides | `height_above_surface` | height-above-surface-limit |  |
| DIN 18040-1 | Ramps are followed by no downward stair | `distance` | **distance** |  |
| DIN 18040-1 | The first and last step are marked over their width | `@property`, `@aggregate` | **related-count** |  |
| DIN 18040-2 | A balcony is reached without a step from the flat | `threshold_step` | **keyed-limit** |  |
| DIN 18040-2 | One window of a room can be looked out of while seated | `sill_height` | **keyed-limit** |  |
| DIN 18040-2 | Free area beside one long side of the bed and another at the other | `clearance_checks` | **component-clearance** |  |
| DIN 18040-2 | Handles of windows lie in reach | `bottom_above_level` | mounting-height |  |
| DIN 18040-3 | Footways fall sideways and along by no more than stated | `slope_along`, `slope` | slope-and-cross-fall |  |
| DIN 18040-3 | Footways keep a free width beside poles and trees | `narrowest_width` | clear-way-width | since [#633](https://github.com/axioval/engine/issues/633) |
| DIN 18040-3 | Free headroom above footways | `headroom` | headroom-above-way |  |
| DIN 18040-3 | Steep ways have a level resting area at stated intervals | `runs`, `@pairs` | rest-area-interval |  |
| DIN 18040-3 | Crossings have a lowered and a tactile kerb of stated heights | `height_above_surface` | height-above-surface-limit |  |
| DIN 18040-3 | Boarding platforms suit the floor height of the vehicle | `height_above_gradient` | offset-from-alignment |  |
| DIN 32984 | Attention fields before stairs are deep enough and as wide as the stair | `missing_tactile_strips` | **stair-geometry** |  |
| DIN 32984 | Guiding strips keep a stated distance from fixed objects | `distance` | **distance** |  |
| DIN 32984 | Guiding strips turn at a field, never in the open | `count_within` | connected-ends |  |
| DIN 32975 | Letters are high enough for the reading distance | `farthest_distance` | sign-size-by-distance | since [#639](https://github.com/axioval/engine/issues/639) |
| DIN 32975 | Signs contrast in luminance | `luminance` | luminance-contrast | since [#668](https://github.com/axioval/engine/issues/668) |
| DIN 18041 | Reverberation follows from the volume and the absorbing surfaces | `volume`, `boundary_area`, `@catalogue` | absorption-by-volume |  |
| DIN 18041 | Absorbing surfaces lie on the ceiling and the rear wall | `boundary_area` | **related-count** |  |
| DIN EN 81-70 | Lift buttons lie in reach and away from the corner | `opening_placements` | placement-in-host |  |
| DIN EN 81-70 | The lift car has a handrail and a mirror | `@aggregate` | **related-count** |  |
| DIN EN 81-70 | The lift door is wide enough | `door_clear_width` | **keyed-limit** |  |
| DIN EN 17210 | An accessible toilet lies on each floor within a stated walk | `travel_distance` | **space-distance** |  |

## Stairs, guards, ladders

| Document | Requirement | Composed of | Composite | Open |
|---|---|---|---|---|
| DIN 18065 | The clear profile of the stair may be cut only at its lower corners | `clear_widths` | **stair-geometry** |  |
| DIN 18065 | The walking line of a winding stair has a least radius and stays in its zone | `steps`, `@divide` | – |  |
| DIN 18065 | Handrail and wall keep a gap for the hand | `distance` | **distance** |  |
| DIN 18065 | The handrail is of a graspable size | `profile_dimension` | profile-size |  |
| DIN 18065 | Space-saving stairs only lead to rooms not habitable | `adjacent-space` | **space-connection** |  |
| DIN 18065 | Going changes evenly over the winders | `steps`, `@pairs` | even-change-along-steps |  |
| DIN 18065 | The stair's last tread meets the floor finish | `contact_gap` | **slab-contact** |  |
| DIN 18799 | Rungs of a fixed ladder keep their spacing | `ladder_rungs` | ladder-geometry | since [#648](https://github.com/axioval/engine/issues/648) |
| DIN 18799 | A fixed ladder keeps a distance from the wall behind it | `distance` | **distance** |  |
| DIN 18799 | Above a stated climb a ladder has a cage or a rail | `ladder_rungs` | ladder-geometry | since [#648](https://github.com/axioval/engine/issues/648) |
| DIN 18799 | A resting platform follows after a stated climb | `ladder_rungs`, `@pairs` | ladder-geometry | since [#648](https://github.com/axioval/engine/issues/648) |
| DIN 14094 | Rescue ladders reach a platform beside the window | `ladder_rungs`, `distance` | ladder-geometry | since [#648](https://github.com/axioval/engine/issues/648) |
| DIN EN ISO 14122 | Platforms of plant are wide enough and have toe boards | `narrowest_width`, `height_above_surface` | clear-way-width | since [#633](https://github.com/axioval/engine/issues/633) |
| DIN EN ISO 14122 | Stairs of plant keep their own rise and going | `steps` | **stair-geometry** |  |
| DIN EN ISO 14122 | Guards of plant have a middle rail | `barrier_openings` | barrier-opening-limit |  |
| DIN EN 13374 | Side protection has three parts at stated heights | `barrier_openings`, `guard_edges` | barrier-opening-limit |  |
| DIN 18008-4 | Glass that guards against falls is of a stated kind | `guard_edges`, `@property` | property-by-height |  |
| ASR A2.1 | Skylights near a way on the roof are guarded or walk-on | `distance`, `@property` | **horizontal-guard** |  |
| ASR A2.1 | A work place keeps two metres from the edge or has a guard | `distance` | **distance** |  |
| ASR A1.8 | Loading ramps are wide enough and have a way up near the end | `extent`, `distance` | **distance** |  |
| ASR A1.8 | Ways for vehicles keep a margin on both sides of the load | `narrowest_width` | clear-way-width | since [#633](https://github.com/axioval/engine/issues/633) |
| ASR A1.8 | Ways keep a distance from doors and stair exits | `distance` | **distance** |  |

## Fire safety

| Document | Requirement | Composed of | Composite | Open |
|---|---|---|---|---|
| Model building code | Openings of superposed storeys keep a stated height between them | `distance` | **distance** |  |
| Model building code | Windows over a lower roof keep a stated distance, or the roof is rated | `distance`, `@property` | distance-or-rating |  |
| Model building code | The fire wall may be offset at a floor only where the floor is rated | `plan_overlap`, `@property` | stacked-separation |  |
| Model building code | A fire wall runs through all storeys above one another | `counterpart_uncovered_share` | stacked-separation |  |
| Model building code | No open joint remains between fire wall and facade | `facing_gaps` | joint-width | since [#649](https://github.com/axioval/engine/issues/649) |
| Model building code | Fire wall in an inner corner keeps a stated distance from it | `angle_to`, `distance` | corner-distance |  |
| Model building code | Walls of the stairwell are rated by building class | `above_terrain`, `@lookup` | requirement-by-building-class | since [#632](https://github.com/axioval/engine/issues/632) |
| Model building code | Loadbearing parts are rated by building class and storey | `above_terrain`, `@lookup` | requirement-by-building-class | since [#632](https://github.com/axioval/engine/issues/632) |
| Model building code | Separating walls reach the raw floor above or the roof | `contact_share` | **slab-contact** |  |
| Model building code | Cladding in the stairwell does not burn | `layers`, `@property` | layer-material-rule |  |
| Model building code | Combustible insulation of the facade is broken by barriers at stated heights | `layer_junctions` | facade-fire-barrier | since [#640](https://github.com/axioval/engine/issues/640) |
| Model building code | Ventilated facades have barriers in the gap at every second storey | `layer_junctions` | facade-fire-barrier | since [#640](https://github.com/axioval/engine/issues/640) |
| Model building code | Solar panels keep a stated distance from the fire wall | `distance` | **distance** |  |
| Industrial buildings guideline | A fire section is no wider than stated | `joined_outline` | extent-of-group | since [#647](https://github.com/axioval/engine/issues/647) |
| Industrial buildings guideline | Section area by safety category, rating and storeys | `plan_area`, `@lookup` | **keyed-limit** |  |
| Industrial buildings guideline | Every place lies within a stated straight distance of an exit | `effective_share` | **effective-coverage** |  |
| Industrial buildings guideline | A main aisle is reached within a stated walk | `travel_distance` | walk-to-target |  |
| Industrial buildings guideline | Large buildings have a way around for the fire brigade | `drivable_targets` | vehicle-reaches-target |  |
| Industrial buildings guideline | Water for fire fighting is held back by the floor's basin | `water_basins` | basin-capacity | since [#641](https://github.com/axioval/engine/issues/641) |
| Garage regulation | Fire sections of a closed garage stay below a stated area | `plan_area` | **keyed-limit** |  |
| Garage regulation | Openings for natural ventilation lie opposite each other and near enough | `azimuth`, `distance`, `area` | cross-ventilation-openings |  |
| Garage regulation | Openings amount to a stated area for each bay | `area`, `@aggregate` | **relative-count** |  |
| Garage regulation | Every bay lies within a stated walk of an exit | `travel_distance` | walk-to-target |  |
| MLAR | Cables in an escape way have a ceiling of their own rated from both sides | `distance`, `@property` | enclosed-by-rated-parts |  |
| MLAR | Fire load of cables in an escape way for each square metre | `@aggregate`, `@divide` | load-per-area |  |
| MLAR | A pipe's insulation is continued a stated length beyond the wall | `embedded_stretches` | run-length-in-and-beside-host | since [#638](https://github.com/axioval/engine/issues/638) |
| MLAR | The gap around a pipe in the wall is no wider than stated | `facing_gaps` | joint-width | since [#649](https://github.com/axioval/engine/issues/649) |
| MLAR | Single cables pass only in a stated thickness of wall | `clash_pairs`, `thickness` | host-thickness-at-penetration |  |
| MLAR | Shafts for pipes end in a rated cover | `contact_share` | enclosed-by-rated-parts |  |
| Duct fire guideline | A fire damper sits in the wall's plane | `embedded_stretches` | device-at-penetration | since [#638](https://github.com/axioval/engine/issues/638) |
| Duct fire guideline | A fire damper lies where a duct passes a rated part | `clash_pairs`, `@aggregate` | device-at-penetration |  |
| Duct fire guideline | Ducts keep a distance from combustible parts | `distance`, `@property` | **distance** |  |
| Duct fire guideline | Exhaust of a kitchen is led outside on its own | `flow`, `@aggregate` | network-reaches |  |
| Timber construction guideline | Element joints are offset or covered | `layer_junctions` | – | since [#640](https://github.com/axioval/engine/issues/640) |
| Timber construction guideline | Joints between fire barriers are hardly open | `facing_gaps` | joint-width | since [#649](https://github.com/axioval/engine/issues/649) |
| Timber construction guideline | The cladding has the stated thickness in every layer | `layers` | layer-material-rule |  |
| Fire brigade areas guideline | A passage to the yard is straight, wide and high enough | `narrowest_width`, `headroom` | clear-way-width | since [#633](https://github.com/axioval/engine/issues/633) |
| Fire brigade areas guideline | Set-up areas carry the axle load | outside the model | | |
| Fire brigade areas guideline | Nothing stands between the set-up area and the wall | `clearance_checks` | **component-clearance** |  |
| Fire brigade areas guideline | Set-up areas for the ladder reach every rescue window | `distance`, `extent` | **distance** |  |
| DIN 14090 | Movement areas for vehicles by number in steps | `area`, `@lookup` | count-by-stepped-table | since [#632](https://github.com/axioval/engine/issues/632) |
| DIN 14461 | Hose cabinets reach every point by hose length | `travel_distance` | walk-to-target |  |
| DIN 14462 | Riser outlets lie at a stated height | `bottom_above_level` | mounting-height |  |
| DIN 18232-2 | Smoke outlets lie in the upper part of the room and inlets in the lower | `top`, `bottom`, `@aggregate` | position-in-room-height |  |
| DIN 18232-2 | Smoke sections stay below a stated area and length | `plan_area`, `plan_diameter` | area-and-length-limit |  |
| DIN 18232-2 | Smoke outlets keep a distance from one another and from walls | `distance` | **distance** |  |
| DIN EN 12101-6 | Pressurised stairs have an outlet by volume flow | outside the model | | |
| DIN EN 1838 | Escape signs are seen from every point of the way | `effective_share` | **effective-coverage** |  |
| DIN EN 1838 | Escape signs are large enough for the viewing distance | `farthest_distance` | sign-size-by-distance | since [#639](https://github.com/axioval/engine/issues/639) |
| DIN EN 1838 | Emergency lights lie at each change of direction or level | `route_legs`, `distance` | device-along-route | since [#644](https://github.com/axioval/engine/issues/644) |
| DIN VDE 0833-2 | Detectors lie a stated depth below the ceiling by room height | `distance`, `@lookup` | depth-below-ceiling | since [#632](https://github.com/axioval/engine/issues/632) |
| DIN VDE 0833-2 | Joist bays deeper than stated have a detector each | `parallel_pairs`, `@aggregate` | device-per-bay |  |
| DIN VDE 0833-2 | Manual call points lie at the exits and at a stated height | `route_legs`, `bottom_above_level` | device-along-route | since [#634](https://github.com/axioval/engine/issues/634) |
| DIN VDE 0833-2 | Raised floors higher than stated have detectors | `extent`, `@aggregate` | device-if-size |  |
| DIN VDE 0833-2 | Detectors are not placed in the air stream of an outlet | `distance` | **distance** |  |
| DIN EN 12845 | Sprinklers keep a stated depth below the ceiling | `distance` | depth-below-ceiling |  |
| DIN EN 12845 | A beam beside a sprinkler lies high enough for its distance | `distance`, `@lookup` | clearance-by-distance-table | since [#644](https://github.com/axioval/engine/issues/644) |
| DIN EN 12845 | Sidewall sprinklers wet the room in front of them | `effective_share` | sector-coverage | since [#650](https://github.com/axioval/engine/issues/650) |
| DIN EN 12845 | Storage keeps a stated height below the sprinklers | `distance` | **distance** |  |
| DIN EN 12845 | One valve set serves no more than a stated area | `flow`, `@aggregate` | network-served-sum |  |
| DIN 4102-4 | Rated walls have a least thickness by load and rating | `thickness`, `@lookup` | **keyed-limit** |  |
| DIN 4102-4 | Columns have a least side and cover by rating | `rectangle_side`, `cover` | **keyed-limit** |  |
| DIN EN 1125 | Doors for the public have a panic bar over a share of their width | `extent`, `@divide` | share-of-host-size |  |

## Workplaces

| Document | Requirement | Composed of | Composite | Open |
|---|---|---|---|---|
| ASR A1.2 | A room is wide enough beside the furniture | `narrow_places` | clear-way-width | since [#633](https://github.com/axioval/engine/issues/633) |
| ASR A1.3 | Signs are large enough for the distance they are seen from | `farthest_distance` | sign-size-by-distance | since [#639](https://github.com/axioval/engine/issues/639) |
| ASR A1.5 | Floors have no trips above a stated height | `threshold_step`, `surface_distances` | **keyed-limit** |  |
| ASR A1.6 | Glass walls beside ways are marked or safe | `distance`, `@property` | distance-or-rating |  |
| ASR A1.7 | Doors in ways of vehicles have a way for people beside them | `distance`, `@aggregate` | device-near-each |  |
| ASR A1.7 | Swing doors let one see through | `leaf_glazing` | **keyed-limit** |  |
| ASR A1.8 | Width of ways by the number of people in steps | `narrowest_width`, `@lookup` | clear-way-width | since [#633](https://github.com/axioval/engine/issues/633) |
| ASR A2.3 | Escape width by the number of people in steps | `route_legs`, `@lookup` | route-width | since [#643](https://github.com/axioval/engine/issues/643) |
| ASR A2.3 | The straight distance to an exit is no more than stated, and the walk no more than a factor of it | `travel_distance`, `distance` | **escape-route** |  |
| ASR A2.3 | Escape ways have no steps, or slopes, in single places | `route_legs` | route-without-steps | since [#634](https://github.com/axioval/engine/issues/634) |
| ASR A2.3 | A safe place outside is large enough for the people | `area`, `@divide` | area-per-person |  |
| ASR A3.4 | Glare from windows is avoided at screens | `azimuth`, `bearing` | orientation-to-window |  |
| ASR A3.4 | A line of sight outside from every work place | `sight_view` | **component-visibility** |  |
| ASR A3.5 | Heated rooms by use reach a stated temperature | `@property` | **keyed-limit** |  |
| ASR A3.6 | Rooms aired from one side are not deeper than a multiple of their height | `farthest_distance` | room-depth-by-height | since [#639](https://github.com/axioval/engine/issues/639) |
| ASR A3.6 | Window area for airing by people and depth | `light_area`, `@divide` | area-per-person |  |
| ASR A3.7 | Work places lie at a stated sound level | outside the model | | |
| ASR A4.1 | Washbasins and showers by number in steps | `@aggregate`, `@lookup` | count-by-stepped-table | since [#632](https://github.com/axioval/engine/issues/632) |
| ASR A4.1 | Toilets have a lobby before a work room | `space_connections` | **space-connection** |  |
| ASR A4.1 | Cubicles are large enough by the way their door opens | `rectangle_side`, `swings_into` | size-by-door-swing |  |
| ASR A4.3 | The first-aid room lies on the ground floor near the way for the ambulance | `level_index`, `distance` | **space-distance** |  |
| ASR A4.4 | Lodging has a stated area for each bed | `area`, `@divide` | area-per-person |  |
| ASR V3a.2 | Door handles, switches and signs in reach | `bottom_above_level` | mounting-height |  |
| DGUV Rule 108-003 | Kitchens keep ways between counters | `narrow_places` | clear-way-width | since [#633](https://github.com/axioval/engine/issues/633) |
| TRBS 2121-1 | Scaffolds stand near enough to the wall or have an inner guard | `distance` | **distance** |  |
| TRBS 2121-1 | Scaffold bays have a way up at stated distances | `line_spacing` | spacing-along-line | since [#636](https://github.com/axioval/engine/issues/636) |
| DIN EN 12811-1 | Scaffold decks are wide enough by class | `rectangle_side`, `@lookup` | **keyed-limit** |  |
| DIN 4420 | Protection scaffolds lie no lower than stated below the edge | `guard_edges` | **horizontal-guard** |  |
| DGUV Regulation 38 | Ways on the site are wide enough and guarded above a height | `narrowest_width`, `guard_edges` | clear-way-width | since [#633](https://github.com/axioval/engine/issues/633) |
| DGUV Regulation 38 | Floor openings are covered or guarded | `opening_area`, `guard_edges` | **horizontal-guard** |  |
| DGUV Information 208-016 | Ladders on platforms stand out by a stated length | `height_above_surface` | height-above-surface-limit |  |
| TRGS 510 | Gas cylinders keep a stated distance from fire loads | `distance` | **distance** |  |
| TRGS 510 | Storage of flammables has a basin for its largest container | `water_basins` | basin-capacity | since [#641](https://github.com/axioval/engine/issues/641) |
| TRBS 3145 | Zones around gas cylinders hold no pits or drains | `distance` | **distance** |  |

## Areas and volumes

| Document | Requirement | Composed of | Composite | Open |
|---|---|---|---|---|
| DIN 277 | The volume above ground and below ground are stated apart | `volume_between`, `volume_above_ground` | volume-by-level | since [#645](https://github.com/axioval/engine/issues/645) |
| DIN 277 | Areas are told apart by the slope of the floor and the kind of enclosure | `slope`, `@property` | area-by-class |  |
| DIN 277 | Construction area is the gross less the net area for each storey | `plan_area`, `@aggregate` | **property-comparison** |  |
| Living area regulation | Winter gardens and pools count half | `plan_area`, `@lookup` | area-by-class |  |
| Living area regulation | Columns and chimneys above a size are taken off | `area`, `extent_z`, `@aggregate` | area-by-class |  |
| Living area regulation | Niches reaching to the floor count from a stated depth | `recesses` | **recess-width** |  |
| DIN 276 | Quantities by cost group are taken from the model | `@aggregate` | **quantity-takeoff** |  |
| Rental area guideline | Areas used alone and together are told apart | `@classification` | area-by-class |  |
| Workplace design | The share of ways in a storey stays below a stated value | `area`, `@divide` | **area-ratio** |  |
| Land use ordinance | Built volume above ground over the plot | `volume_between`, `volume_above_ground`, `zone_area` | volume-by-level | since [#645](https://github.com/axioval/engine/issues/645) |

## Parking and private traffic

| Document | Requirement | Composed of | Composite | Open |
|---|---|---|---|---|
| EAR | Bays along a wall or column are wider by the place of the column | `obstruction_count` | **parking-bay** |  |
| EAR | Columns stand back from the aisle | `distance` | **distance** |  |
| EAR | Ramps have a kerb or a footway at the side | `distance`, `extent` | **distance** |  |
| EAR | A ramp has a less steep stretch at its top and bottom | `runs` | ramp-transition |  |
| EAR | Ramps lie a stated length away from the public road | `distance`, `slope` | **distance** |  |
| EAR | One sees the footway before leaving the garage | `sight_field_bodies` | sight-field-free | since [#646](https://github.com/axioval/engine/issues/646) |
| EAR | Lanes at barriers are wide enough and straight before them | `narrowest_width` | clear-way-width | since [#633](https://github.com/axioval/engine/issues/633) |
| EAR | Storage length before the barrier by traffic | outside the model | | |
| Municipal statutes | Bicycle stands keep a spacing and a way between them | `parallel_pairs`, `line_spacing` | **wall-spacing** |  |
| Municipal statutes | A tree stands for every stated number of bays | `@aggregate`, `@ceil` | **relative-count** |  |
| Charging infrastructure act | A share of the bays has a charging point | `@aggregate` | **relative-count** |  |
| Garage regulation | Women's and accessible bays lie near the exit | `travel_distance` | walk-to-target |  |
| Garage regulation | Pits for lifts have a guard and a way out | `guard_edges` | **horizontal-guard** |  |

## Planning law

| Document | Requirement | Composed of | Composite | Open |
|---|---|---|---|---|
| Land use ordinance | Buildings in open construction are no longer than stated | `joined_outline` | extent-of-group | since [#647](https://github.com/axioval/engine/issues/647) |
| Land use ordinance | Building parts may cross the building line by a small depth | `overhangs` | projection-limit | since [#651](https://github.com/axioval/engine/issues/651) |
| Land use ordinance | Garages and paved areas count with a share | `zone_footprint_area` | plot-ratio |  |
| Land use ordinance | Underground parts are covered with a stated depth of soil | `terrain_distances` | height-to-terrain-at-every-place | since [#637](https://github.com/axioval/engine/issues/637) |
| State building codes | Buildings at the boundary have a stated length and mean height | `joined_outline`, `above_terrain` | extent-of-group | since [#647](https://github.com/axioval/engine/issues/647) |
| State building codes | The roof counts towards the height by its pitch | `slope`, `@lookup` | setback-check | since [#632](https://github.com/axioval/engine/issues/632) |
| State building codes | Fences and walls at the boundary stay below a height at every place | `terrain_distances` | height-to-terrain-at-every-place | since [#637](https://github.com/axioval/engine/issues/637) |
| State building codes | Digging and filling beside the boundary stay below a stated height | `terrain_distances`, `surface_distances` | cut-and-fill | since [#645](https://github.com/axioval/engine/issues/645) |
| State building codes | Not built areas of a plot are green | `zone_footprint_area` | plot-ratio |  |
| State building codes | A storey counts as underground where its ceiling lies low over the ground | `above_terrain` | storey-above-ground |  |
| Zoning plan | The facade is divided at stated lengths | `recesses` | facade-articulation |  |
| Zoning plan | Dormers together are no wider than a share of the roof | `extent`, `roof_features` | share-of-roof-length |  |
| Zoning plan | Dormers keep a distance from verge, ridge and eaves | `distance_to_feature` | distance-to-roof-line |  |
| Zoning plan | Top storeys step back by a stated depth | `overhangs` | projection-limit | since [#651](https://github.com/axioval/engine/issues/651) |
| Zoning plan | Main roof covering has a listed colour | `@property` | **property-value** |  |
| Zoning plan | One tree for every stated plot area | `count_within`, `zone_area` | **relative-count** |  |
| Zoning plan | Windows of bedrooms do not face the road noise | `azimuth`, `adjacent-space` | orientation-of-openings |  |
| Water resources act | Volume taken from a flood plain is made up for | `volume_between`, `volume_above_ground` | volume-by-level | since [#645](https://github.com/axioval/engine/issues/645) |
| Water resources act | Buildings keep off the bank of a water | `zone_distance` | zone-distance-limit |  |
| Road law | Buildings keep off the edge of main roads | `zone_distance` | zone-distance-limit |  |
| Air traffic act | Buildings stay below the sloping surfaces around an airfield | `distance`, `elevation_above_datum` | height-under-sloping-surface |  |
| Monument and tree statutes | Digging keeps off the trunk by crown size | `distance`, `extent` | **distance** |  |
| Nature protection | Large glass areas carry bird marks | `leaf_glazing`, `@property` | property-by-size |  |
| Neighbour law | Hedges and trees keep a distance by height | `zone_distance`, `@lookup` | distance-by-height | since [#632](https://github.com/axioval/engine/issues/632) |
| Neighbour law | Windows keep a distance from the boundary | `zone_distance` | zone-distance-limit |  |
| Wind turbines | Height sets the distance to dwellings | `distance`, `@multiply` | distance-by-height | since [#644](https://github.com/axioval/engine/issues/644) |

## Roof and envelope

| Document | Requirement | Composed of | Composite | Open |
|---|---|---|---|---|
| DIN 18531 | Upstands at doors may be lower with a drain before them | `height_above_surface`, `distance` | height-above-surface-limit |  |
| DIN 18531 | Penetrations keep a distance from one another and edges for the flashing | `distance` | **distance** |  |
| DIN 18531 | Parapets are higher above a stated building height | `height_above_surface`, `@lookup` | height-above-surface-limit | since [#632](https://github.com/axioval/engine/issues/632) |
| DIN 1986-100 | Each outlet drains no more roof than it can take | `area`, `undrained_area` | outlet-capacity-by-catchment |  |
| DIN 1986-100 | Water stands no higher than stated before the emergency overflow works | `water_basins` | ponding-depth | since [#641](https://github.com/axioval/engine/issues/641) |
| DIN 1986-100 | Rain beyond the design is held on the plot | `water_basins` | basin-capacity | since [#641](https://github.com/axioval/engine/issues/641) |
| DIN 1986-100 | Emergency overflows let the water fall free | `clearance_below` | **component-clearance** |  |
| DIN 18533 | Waterproofing ends a stated height above the ground all round | `terrain_distances` | height-to-terrain-at-every-place | since [#637](https://github.com/axioval/engine/issues/637) |
| DIN 18533 | Waterproofing under walls joins that of the slab | `layer_junctions` | layer-continuity | since [#640](https://github.com/axioval/engine/issues/640) |
| DIN 18533 | Water exposure class follows from the ground water level | `elevation_above_datum`, `@zone` | exposure-class-by-situation |  |
| DIN 18534 | Waterproofing in wet rooms rises to a stated height by the shower | `layers`, `distance` | height-above-surface-limit |  |
| DIN 18535 | The basin's waterproofing rises above the water level | `top` | height-above-surface-limit |  |
| DIN 68800-2 | Wood keeps a stated height above the ground | `terrain_distances` | height-to-terrain-at-every-place | since [#637](https://github.com/axioval/engine/issues/637) |
| DIN 68800-2 | A roof overhang shelters the wooden wall | `overhangs` | projection-limit | since [#651](https://github.com/axioval/engine/issues/651) |
| DIN 68800-2 | Layers let vapour out by their resistance | `layers`, `@catalogue` | – |  |
| DIN 4108-2 | The R-value of parts reaches a least value | `layers`, `@catalogue` | thermal-transmittance |  |
| DIN 4108-2 | Shading is given where the window share of a room is above a limit | `light_area`, `area`, `@lookup` | device-if-size |  |
| DIN 4108-2 | A projection above shades the window by an angle | `obstruction_angle` | shading-angle |  |
| DIN 4108 supplement 2 | Insulation runs on without a gap at junctions | `layer_junctions` | layer-continuity | since [#640](https://github.com/axioval/engine/issues/640) |
| DIN 4108-7 | The airtight layer is closed and lies inside | `layer_junctions` | layer-continuity | since [#640](https://github.com/axioval/engine/issues/640) |
| DIN 4108-3 | A roof space under the covering has vents at eaves and ridge | `roof_features`, `area` | roof-ventilation |  |
| DIN 4109-2 | Flanking walls are heavy enough | `layers`, `@catalogue` | mass-per-area |  |
| DIN 4109 | A floating floor has no contact with the wall | `distance`, `layers` | decoupling-gap |  |
| DIN 18542 | A joint is as wide as its sealing tape allows at every place | `facing_gaps` | joint-width | since [#649](https://github.com/axioval/engine/issues/649) |
| DIN 4109 | Pipes keep off walls of quiet rooms | `contact_area`, `adjacent-across` | decoupling-gap |  |
| DIN 18008-2 | Panes are no larger than stated by thickness | `extent`, `layers`, `@lookup` | **keyed-limit** |  |
| DIN 18008-3 | Point fixings keep a distance from the edge of the pane | `opening_placements` | placement-in-host |  |
| DIN 18008-5 | Walk-on glass has a stated build-up | `layers` | layer-material-rule |  |
| DIN 5034-1 | Windows together are a stated share of the room's width | `extent`, `rectangle_side`, `@aggregate` | share-of-host-size |  |
| DIN 5034-1 | The top of the window lies high enough above the floor | `top`, `adjacent-space` | sill-and-head-height |  |
| DIN EN 17037 | The view outside is wide enough seen from the depth of the room | `view_angle`, `window_views`, `sky_share` | view-and-sky | since [#654](https://github.com/axioval/engine/issues/654) |
| DIN EN 17037 | The view reaches a stated distance outside | `view_angle`, `window_views`, `sky_share` | view-and-sky | since [#654](https://github.com/axioval/engine/issues/654) |
| DIN EN 17037 | A share of the floor sees the sky | `view_angle`, `window_views`, `sky_share` | view-and-sky | since [#654](https://github.com/axioval/engine/issues/654) |
| DIN EN 17037 | Daylight factor over the floor | outside the model | | |
| FLL green roof guideline | A strip without plants lies along edges and openings | `distance` | **distance** |  |
| FLL green roof guideline | The substrate has the depth for the plants | `layers`, `@lookup` | layer-material-rule |  |
| FLL green roof guideline | Roofs steeper than stated have a hold against sliding | `slope`, `@aggregate` | device-if-size |  |
| Roofing trade rules | Roof hooks and steps lie at stated intervals | `line_spacing` | spacing-along-line | since [#636](https://github.com/axioval/engine/issues/636) |
| Roofing trade rules | Snow guards run along the eaves over ways | `parallel_runs`, `roof_features` | line-device-along-edge |  |
| Roofing trade rules | Underlay by pitch and covering | `slope`, `@lookup` | layer-material-rule | since [#632](https://github.com/axioval/engine/issues/632) |
| Roofing trade rules | Windows in the roof keep off valleys and ridge | `distance_to_feature` | distance-to-roof-line |  |
| DIN EN 62305-3 | Air terminals protect every point of the roof | `strike_places` | lightning-protection | since [#656](https://github.com/axioval/engine/issues/656) |
| DIN EN 62305-3 | Down conductors stand at stated distances round the building | `line_spacing` | spacing-along-line | since [#636](https://github.com/axioval/engine/issues/636) |
| DIN EN 62305-3 | The mesh on the roof is no wider than stated by class | `strike_places` | closed-loop | since [#656](https://github.com/axioval/engine/issues/656) |
| DIN EN 62305-3 | Conductors keep the separation distance from metal parts | `distance`, `@multiply` | distance-by-height |  |
| DIN 18014 | The foundation earth electrode forms closed loops no larger than stated | `count_within`, `perimeter` | closed-loop |  |
| Building energy act | Pipes in cold rooms are insulated | `contained-in-space`, `layers` | insulation-by-place |  |
| Building energy act | Roofs carry solar panels over a share of their area | `area`, `azimuth`, `@aggregate` | share-of-host-size |  |
| DIN EN 1991-1-4 | Wind zones of a facade by its edges | `distance` | zone-by-edge-distance |  |

## Building services

| Document | Requirement | Composed of | Composite | Open |
|---|---|---|---|---|
| DIN 1988-200 | Cold water pipes lie below hot ones | `parallel_runs`, `z` | order-of-parallel-runs |  |
| DIN 1988-200 | Water meter, valves and filter follow in their order | `flow`, `network_count` | network-order |  |
| DIN 1988-200 | Pipes are fixed at stated distances | `line_spacing` | spacing-along-line | since [#636](https://github.com/axioval/engine/issues/636) |
| DIN 1988-300 | Pipe sizes by the flow they serve | `@aggregate`, `@interpolate` | size-by-served-load |  |
| DIN EN 806-4 | Pipes in the ground keep off drains and lie above them | `distance` | **distance** |  |
| DIN EN 1717 | A tap ends above the rim of its basin | `distance` | **distance** |  |
| DIN EN 1717 | A backflow preventer sits before equipment of a class | `network_count`, `@lookup` | network-device-between |  |
| VDI 6003 | Hot water comes within a stated time | `network_volume`, `@divide` | network-limit |  |
| VDI 6023 | No dead legs longer than a multiple of the pipe size | `network_length` | network-limit |  |
| VDI 6000 | Sanitary objects keep stated distances from one another and walls | `distance` | **distance** |  |
| DIN EN 12056-2 | A change of direction uses bends of stated angles | `angle_to` | bend-angle-limit |  |
| DIN EN 12056-2 | A stack ending in a horizontal pipe has two bends and a straight between | `network_routes`, `angle_to` | bend-angle-limit |  |
| DIN EN 12056-2 | Branches joining a stack opposite one another keep a height apart | `z`, `distance` | **distance** |  |
| DIN EN 12056-2 | Pipes do not get smaller in flow direction | `flow`, `@property` | network-size-monotone |  |
| DIN EN 12056-2 | Vent pipes end above the roof away from windows | `height_above_surface`, `distance` | terminal-above-roof |  |
| DIN 1986-100 | Pipes in the ground have at least a stated cover | `terrain_distances` | height-to-terrain-at-every-place | since [#637](https://github.com/axioval/engine/issues/637) |
| DIN EN 1610 | Trenches are wide enough by pipe size and depth | `extent`, `@lookup` | trench-width | since [#632](https://github.com/axioval/engine/issues/632) |
| DIN EN 1610 | Pipes lie on a bed of a stated thickness | `surface_distances` | **distance** |  |
| DIN EN 752 | Manholes stand at each change and at stated intervals | `network_length`, `angle_to` | network-limit |  |
| DVGW W 400-1 | Water mains lie below frost depth along their run | `terrain_distances` | height-to-terrain-at-every-place | since [#637](https://github.com/axioval/engine/issues/637) |
| DVGW W 400-1 | Mains keep a distance from buildings and cables | `distance` | **distance** |  |
| DVGW W 400-1 | High points have a vent and low points a drain | `flow`, `z` | device-at-high-point |  |
| DVGW GW 125 | Pipes keep a distance from trees | `distance` | **distance** |  |
| DVGW W 405 | Hydrants lie within a stated distance of the building | `distance`, `sum_within` | **distance** |  |
| DVGW G 600 | Room volume by the power of the gas heater | `volume`, `@aggregate` | volume-per-load |  |
| DVGW G 600 | Rooms joined for combustion air have openings of a stated size | `space_connections`, `area` | volume-per-load |  |
| DVGW G 600 | Flue outlets keep off windows by distance and height | `distance` | terminal-above-roof | since [#644](https://github.com/axioval/engine/issues/644) |
| DVGW G 459 | Gas entries lie a stated distance from other services | `distance` | **distance** |  |
| Heating regulation | Heating rooms have doors opening outward and vents | `swings_into`, `area` | count-by-stepped-table |  |
| Heating regulation | Flues rise above the ridge by pitch | `distance_to_feature`, `slope` | terminal-above-roof |  |
| Heating regulation | Fuel is stored in a room of its own above a stated amount | `@aggregate`, `@compare` | device-if-size |  |
| DIN EN 12828 | Nothing closes the way between boiler and safety valve | `network_count` | network-device-between |  |
| DIN EN 12828 | High points of the heating have vents | `flow`, `z` | device-at-high-point |  |
| VDI 2035 | Heating volume sets the water treatment | `@aggregate`, `@compare` | network-served-sum |  |
| DIN 1946-4 | Air flows from clean to less clean rooms | `adjacent-space`, `@property` | property-order-across-doors |  |
| DIN 1946-6 | Overflow openings join rooms with supply and extract | `space_connections` | **space-connection** |  |
| DIN EN 16798-3 | Air volume by people and area | `area`, `@property` | area-per-person |  |
| VDI 6022 | A straight run lies before a filter or coil | `network_length` | network-straight-before-device |  |
| VDI 6022 | Intakes lie off roofs and streets by a height | `height_above_surface` | height-above-surface-limit |  |
| VDI 6022 | Access panels lie at stated intervals and changes | `network_length` | network-limit |  |
| VDI 2052 | Hoods reach out beyond the kitchen equipment | `overhangs` | projection-limit | since [#651](https://github.com/axioval/engine/issues/651) |
| DIN EN 378 | Volume of the smallest room by refrigerant charge | `volume`, `@aggregate` | volume-per-load |  |
| DIN VDE 0100-701 | Areas around the bath hold only listed devices | `distance`, `z` | **distance** |  |
| DIN VDE 0100-520 | Cables bend no tighter than a multiple of their size | `bends` | bend-radius | since [#657](https://github.com/axioval/engine/issues/657) |
| DIN VDE 0100-520 | Cables are fixed at stated distances | `line_spacing` | spacing-along-line | since [#636](https://github.com/axioval/engine/issues/636) |
| DIN VDE 0100-520 | Trays are filled to a share of their section | `section_area`, `@aggregate` | fill-ratio |  |
| DIN VDE 0100-520 | Cables in the ground lie at a stated depth | `terrain_distances` | height-to-terrain-at-every-place | since [#637](https://github.com/axioval/engine/issues/637) |
| DIN VDE 0100-710 | Medical rooms have outlets by group | `@aggregate`, `@lookup` | count-by-stepped-table |  |
| DIN VDE 0100-729 | Ways before switchboards are wide and high enough | `narrowest_width` | clear-way-width | since [#633](https://github.com/axioval/engine/issues/633) |
| DIN VDE 0100-729 | Ways before switchboards longer than stated have two exits | `length`, `@aggregate` | **escape-route** |  |
| DIN 18012 | The service room holds the free area before the boards | `clearance_checks` | **component-clearance** |  |
| DIN 18012 | Walls for boards are long enough by the number of flats | `extent`, `@lookup` | **keyed-limit** |  |
| DIN 18015-1 | Boards sit at a height between stated bounds | `bottom_above_level` | mounting-height |  |
| DIN 18015-2 | Outlets and circuits by room and size | `@aggregate`, `@lookup` | count-by-stepped-table | since [#632](https://github.com/axioval/engine/issues/632) |
| DIN 18015-3 | Sockets and switches sit in zones beside doors and corners | `opening_placements` | placement-in-host |  |
| DIN 18015-3 | Cables run upright or level in the wall | `inclination` | direction-of-object |  |
| DIN EN 50173 | A link is no longer than stated | `network_length` | network-limit |  |
| DIN EN 50174-2 | Data cables keep off power cables by length of run | `parallel_runs`, `@lookup` | separation-of-runs |  |
| DIN EN 12464-1 | Lights have a stated spacing to height | `line_spacing`, `distance` | spacing-to-height |  |
| DIN EN 12464-1 | Lights do not dazzle within a stated angle of view | `x`, `y`, `z`, `@atan2` | – |  |
| DIN EN 12464-1 | Illuminance and uniformity by task | outside the model | | |
| DIN EN 62676-4 | Cameras see the area they watch | `effective_share` | sector-coverage | since [#650](https://github.com/axioval/engine/issues/650) |
| DIN EN 62676-4 | Cameras show a face with a stated resolution | `farthest_distance` | seat-to-target-view | since [#639](https://github.com/axioval/engine/issues/639) |
| DIN EN 50131 | Motion detectors cover the room with their field | `effective_share` | sector-coverage | since [#650](https://github.com/axioval/engine/issues/650) |
| DIN EN 60849 | Loudspeakers reach every place | `effective_share` | sector-coverage | since [#650](https://github.com/axioval/engine/issues/650) |
| DIN EN 81-20 | Pit depth and headroom by speed | `extent`, `@lookup` | lift-size |  |
| DIN EN 81-20 | Two lift doors lie no further apart than stated or have an emergency door | `z`, `@pairs` | **level-spacing** |  |
| DIN EN 81-20 | The machine room has a clear height and way | `clear_height`, `narrowest_width` | clear-way-width | since [#633](https://github.com/axioval/engine/issues/633) |
| DIN EN 115-1 | Escalators keep a free height and room at their ends | `headroom`, `end_spaces` | **component-clearance** |  |
| DIN EN 115-1 | Handrails of escalators keep off walls | `distance` | **distance** |  |
| VDI 4640 | Ground probes keep a distance from one another and the boundary | `distance`, `zone_distance` | **distance** |  |
| AwSV | A basin holds the content of the tank within it | `water_basins` | basin-capacity | since [#641](https://github.com/axioval/engine/issues/641) |
| AwSV | Tanks keep a distance from the wall of the basin | `distance` | **distance** |  |
| DIN 18017-3 | Rooms without windows are aired by a shaft | `@aggregate` | **related-count** |  |
| VDI 2050 | Plant rooms are high enough and reached by a way for the largest part | `clear_height`, `drivable_targets` | vehicle-reaches-target |  |
| VDI 3810 | Valves and dampers can be reached to work on them | `clearance_checks` | **component-clearance** |  |
| Coordination | Pipes keep room for insulation and fitting | `distance` | **clash** |  |
| Coordination | Slab openings keep off columns | `distance` | **distance** |  |
| Coordination | Every unconnected pipe end has a cap | `flow`, `@aggregate` | connected-ends |  |
| DIN EN 12237 | Supports of ducts keep their spacing | `line_spacing` | spacing-along-line | since [#636](https://github.com/axioval/engine/issues/636) |

## Structure

| Document | Requirement | Composed of | Composite | Open |
|---|---|---|---|---|
| DIN EN 1992-1-1 | Bars reach into the support by the anchorage length | `embedded_stretches` | run-length-in-and-beside-host | since [#638](https://github.com/axioval/engine/issues/638) |
| DIN EN 1992-1-1 | Bars bend round a mandrel of a stated size | `bends` | bend-radius | since [#657](https://github.com/axioval/engine/issues/657) |
| DIN EN 1992-1-1 | Stirrups lie closer near the support | `line_spacing` | spacing-along-line | since [#636](https://github.com/axioval/engine/issues/636) |
| DIN EN 1992-1-1 | A column has a bar in each corner and a least number | `@aggregate` | **related-count** |  |
| DIN EN 1992-1-1 | Reinforcement of a column lies between shares of its section | `section_area`, `@aggregate` | fill-ratio |  |
| DIN EN 1992-1-1 | Least dimensions of columns, walls and slabs | `rectangle_side`, `thickness` | **keyed-limit** |  |
| DIN EN 1992-1-1 | Openings near a column shorten the punching perimeter | `distance`, `@multiply` | distance-by-height |  |
| DIN EN 1992-1-1 | Laps of neighbouring bars are staggered | `parallel_runs` | lap-offset |  |
| DIN EN 1992-1-1 | Embedded pipes stay small beside the slab's thickness | `extent`, `thickness` | share-of-host-size |  |
| DIN EN 1992-4 | Anchors keep off edges and one another by their depth | `opening_placements`, `embedded_stretches` | placement-in-host | since [#638](https://github.com/axioval/engine/issues/638) |
| DIN 1045-3 | Joints of a wall lie at stated distances | `line_spacing` | spacing-along-line |  |
| Watertight concrete guideline | Walls and slabs have a least thickness by use and exposure | `thickness`, `@lookup` | **keyed-limit** |  |
| Watertight concrete guideline | Joint tapes run round without an end | `count_within` | closed-loop |  |
| DIN EN 1993-1-8 | Bolts keep distances along and across the force from edge and next bolt | `opening_placements`, `line_spacing` | placement-in-host | since [#636](https://github.com/axioval/engine/issues/636) |
| DIN EN 1993-1-8 | Welds are thick enough for the plates they join | `@property`, `thickness` | share-of-host-size |  |
| DIN EN 1993-1-8 | Bolt length fits what it clamps | `embedded_stretches` | run-length-in-and-beside-host | since [#638](https://github.com/axioval/engine/issues/638) |
| DIN EN 1993-1-1 | Members are not more slender than stated | `length`, `@property` | slenderness-limit |  |
| DIN EN 1995-1-1 | Nails and screws keep distances along and across the grain | `opening_placements`, `line_spacing` | placement-in-host | since [#636](https://github.com/axioval/engine/issues/636) |
| DIN EN 1995-1-1 | Screws reach a stated depth into the second part | `embedded_stretches` | run-length-in-and-beside-host | since [#638](https://github.com/axioval/engine/issues/638) |
| DIN EN 1995-1-1 | Holes in beams stay small and off supports | `zone_checks` | **opening-zone** |  |
| DIN EN 1995-1-1 | Notches at a support stay below a share of the height | `recesses` | share-of-host-size |  |
| DIN EN 1995-1-1 | Studs of a panel keep their spacing | `line_spacing` | spacing-along-line |  |
| DIN EN 1996-1-1 | Lintels rest a stated length on the wall | `contact_area`, `rectangle_side` | bearing-length |  |
| DIN EN 1996-1-1 | Masonry walls are not higher than a multiple of their thickness | `extent_z`, `thickness` | slenderness-limit |  |
| DIN EN 1996-1-1 | Walls are held by cross walls at stated distances | `line_spacing` | spacing-along-line |  |
| DIN EN 1996-1-1 | A slab rests on a stated share of the wall's thickness | `contact_share` | bearing-length |  |
| DIN EN 1996-1-1 | Upright chases by wall thickness | `recesses`, `@lookup` | **keyed-limit** |  |
| DIN EN 1996-3 | Simple rules hold below stated spans and heights | `extent_z`, `distance` | **keyed-limit** |  |
| DIN EN 1996-2 | Ties of a cavity wall by number for each square metre | `@aggregate`, `face_area` | **relative-count** |  |
| DIN EN 1996-2 | Expansion joints of outer leaves by side and material | `line_spacing`, `azimuth` | spacing-along-line | since [#636](https://github.com/axioval/engine/issues/636) |
| DIN EN 1998-1 | The plan is regular: pockets stay small beside the whole | `joined_outline` | plan-regularity | since [#652](https://github.com/axioval/engine/issues/652) |
| DIN EN 1998-1 | Centre of mass and centre of stiffness lie near one another | `centroid` | plan-regularity | since [#652](https://github.com/axioval/engine/issues/652) |
| DIN EN 1998-1 | Stiff walls run through all storeys to the foundation | `plan_overlap` | stacked-separation |  |
| DIN EN 1998-1 | Storeys step back by no more than a share | `uncovered_area` | projection-limit |  |
| DIN EN 1998-1 | A gap parts neighbouring buildings by their height | `distance`, `@multiply` | distance-by-height |  |
| DIN EN 1997-1 | A foundation is not undercut by a deeper one beside it | `distance`, `bottom` | foundation-depth-offset | since [#644](https://github.com/axioval/engine/issues/644) |
| DIN EN 1997-1 | Foundations lie below frost depth at every place | `terrain_distances` | height-to-terrain-at-every-place | since [#637](https://github.com/axioval/engine/issues/637) |
| DIN EN 1536 | Piles keep axis distances by size | `parallel_runs` | **distance** |  |
| DIN EN 1536 | Piles reach a stated depth into the bearing ground | `embedded_stretches` | run-length-in-and-beside-host | since [#638](https://github.com/axioval/engine/issues/638) |
| DIN 1054 | Excentricity of a column on its foundation stays small | `centre_distance` | plan-eccentricity | since [#652](https://github.com/axioval/engine/issues/652) |
| DIN 4123 | Digging beside a foundation goes only in short sections above its base | `distance`, `bottom` | foundation-depth-offset | since [#644](https://github.com/axioval/engine/issues/644) |
| DIN 4124 | A strip beside the pit bears no load | `distance` | **distance** |  |
| DIN 4124 | There is room to work between slope and building | `distance` | **distance** |  |
| DIN 4124 | Berms lie at stated heights in a slope | `face_pieces` | – |  |
| DIN 18202 | Built surfaces are flat within a gauge length | `scan_flatness`, `scan_lean` | built-tolerance | since [#658](https://github.com/axioval/engine/issues/658) |
| DIN 18202 | Built walls stand upright within a tolerance by height | `scan_flatness`, `scan_lean` | built-tolerance | since [#658](https://github.com/axioval/engine/issues/658) |
| DIN 18202 | Clear sizes of openings as built | `scan_deviation` | built-tolerance |  |
| Precast concrete | Parts stay below the size and weight for transport | `extent`, `volume`, `@catalogue` | size-and-mass-limit |  |
| Precast concrete | Lifting anchors lie on both sides of the centre of gravity | `centroid` | plan-eccentricity | since [#652](https://github.com/axioval/engine/issues/652) |
| Structural design | A beam rests on something at both ends | `count_within` | connected-ends |  |
| Structural design | Bearing walls stand on walls or beams below | `counterpart_uncovered_share` | **counterpart-coverage** |  |
| Structural design | Every column stands on a foundation | `contact_share` | **slab-contact** |  |

## Roads, rail, bridges

| Document | Requirement | Composed of | Composite | Open |
|---|---|---|---|---|
| RAL | Roads cross at nearly right angles | `alignment_crossings` | alignment-crossing | since [#653](https://github.com/axioval/engine/issues/653) |
| RAL | The junction keeps an approach sight field free | `sight_field_bodies` | sight-field-free | since [#646](https://github.com/axioval/engine/issues/646) |
| RAL | Crests do not hide the start of a bend | `alignment_pieces` | combined-alignment | since [#635](https://github.com/axioval/engine/issues/635) |
| RAL | Where superelevation turns, the lengthwise fall keeps water running | `alignment_pieces` | combined-alignment | since [#635](https://github.com/axioval/engine/issues/635) |
| RAL | Straights have a least and greatest length | `alignment_elements` | alignment-value-limit |  |
| RAL | Transition curves lead into tight bends | `alignment_elements`, `@pairs` | alignment-element-sequence |  |
| RAL | Radius and superelevation belong together | `alignment_pieces` | combined-alignment | since [#635](https://github.com/axioval/engine/issues/635) |
| RAL | The lane is wider in tight bends | `sections_along`, `alignment_pieces` | width-along-alignment | since [#642](https://github.com/axioval/engine/issues/642) |
| RAL | The cross-section has lanes, strips and verges of stated widths | `sections_along` | width-along-alignment | since [#642](https://github.com/axioval/engine/issues/642) |
| RAA | Emergency bays lie at stated intervals | `station`, `@pairs` | interval-along-alignment |  |
| RAA | Ramps of junctions have speed lanes of a stated length | `body_station` | length-along-alignment |  |
| RAA | The sight distance holds along the whole road | `sight_distances` | sight-distance-along | since [#635](https://github.com/axioval/engine/issues/635) |
| RASt | Sight triangles at junctions are free of parking and plants | `sight_field_bodies` | sight-field-free | since [#646](https://github.com/axioval/engine/issues/646) |
| RASt | Bus stops have a stated length and a straight kerb | `body_station`, `alignment_elements` | length-along-alignment |  |
| RASt | Refuges are deep enough for a wheelchair or bicycle | `rectangle_side` | **keyed-limit** |  |
| RASt | Lanes keep their width along the street | `sections_along` | width-along-alignment | since [#642](https://github.com/axioval/engine/issues/642) |
| RASt | Turning places suit the vehicle | `drivable_targets` | vehicle-reaches-target |  |
| ERA | Cycle ways are wide enough by kind | `narrowest_width`, `@lookup` | clear-way-width | since [#633](https://github.com/axioval/engine/issues/633) |
| ERA | Cycle ways keep a safety strip beside parked cars | `distance` | **distance** |  |
| ERA | Cycle ways have curves of a stated radius | `edge_curves` | curve-radius-limit |  |
| EFA | Footways keep room beside shop fronts and lights | `narrowest_width` | clear-way-width | since [#633](https://github.com/axioval/engine/issues/633) |
| R-FGÜ | Pedestrians waiting are seen from a stated distance | `sight_field_bodies` | sight-field-free | since [#646](https://github.com/axioval/engine/issues/646) |
| RiLSA | Signal heads hang at a stated height and off the kerb | `height_above_surface`, `distance` | height-above-surface-limit |  |
| RPS | Barriers guard fixed objects within a stated distance of the road | `distance`, `@property` | distance-or-rating |  |
| RPS | Barriers begin a stated length before the danger | `alignment_distances` | length-along-alignment |  |
| RPS | Barriers are longer than the least length | `body_station` | length-along-alignment |  |
| RPS | The ends of barriers are led down or tied in | `member_ends` | connected-ends | since [#655](https://github.com/axioval/engine/issues/655) |
| REwS | The fall along gutters and pipes keeps water running | `fall_in_flow`, `max_along` | fall-limit |  |
| REwS | Gullies stand so that each drains no more than a stated area | `area`, `undrained_area` | outlet-capacity-by-catchment |  |
| REwS | Ditches have a stated depth and slope | `surface_distances`, `slope` | slope-by-class |  |
| REwS | A basin holds a stated volume below its spillway | `water_basins` | basin-capacity | since [#641](https://github.com/axioval/engine/issues/641) |
| RStO | Pavement is thick enough by load and frost | `layers`, `@lookup` | layer-material-rule |  |
| ZTV E-StB | Slopes are no steeper than stated by height | `slope`, `@lookup` | slope-by-class | since [#632](https://github.com/axioval/engine/issues/632) |
| ZTV E-StB | Cut and fill balance on the site | `earthwork_volume` | cut-and-fill | since [#645](https://github.com/axioval/engine/issues/645) |
| ZTV-ING | Bridge drains stand at stated distances by fall | `station`, `@pairs` | interval-along-alignment |  |
| ZTV-ING | Joints of the deck do not lie at the lowest point | `alignment_pieces` | place-along-alignment | since [#635](https://github.com/axioval/engine/issues/635) |
| RE-ING | Bearings can be reached and changed | `clearance_checks` | **component-clearance** |  |
| RE-ING | Hollow boxes are high enough to walk in and have hatches | `clear_height`, `line_spacing` | interval-along-alignment |  |
| RE-ING | Free height below a bridge holds over the whole road beneath | `alignment_crossings`, `alignment_pieces` | clearance-gauge | since [#653](https://github.com/axioval/engine/issues/653) |
| RE-ING | Deck thickness along the bridge | `sections_along` | width-along-alignment | since [#642](https://github.com/axioval/engine/issues/642) |
| RE-ING | Piers keep off the road or are made for impact | `offset`, `distance` | distance-or-rating |  |
| Road tunnel guideline | Cross passages lie at stated distances | `station`, `@pairs` | interval-along-alignment |  |
| Road tunnel guideline | Tunnel slope stays below a limit | `max_along` | alignment-value-limit |  |
| Road tunnel guideline | Hydrants and niches repeat at stated distances | `station`, `@pairs` | interval-along-alignment |  |
| Railway regulations | Tracks keep their distance from one another | `alignment_spacing` | alignment-spacing | since [#653](https://github.com/axioval/engine/issues/653) |
| Railway regulations | The clearance gauge widens in bends and tilts with cant | `envelope_intrusions` | clearance-gauge | since [#659](https://github.com/axioval/engine/issues/659) |
| Railway regulations | Speed, radius and cant belong together | `alignment_pieces` | combined-alignment | since [#635](https://github.com/axioval/engine/issues/635) |
| Railway regulations | Platforms are as long as the trains | `body_station` | length-along-alignment |  |
| Railway regulations | The gap from platform to track widens in bends | `alignment_pieces`, `offset` | offset-from-alignment | since [#635](https://github.com/axioval/engine/issues/635) |
| Railway regulations | Platforms are wide enough beside stairs | `narrowest_width` | clear-way-width | since [#633](https://github.com/axioval/engine/issues/633) |
| Railway regulations | Points do not lie in a transition curve or vertical curve | `alignment_pieces` | place-along-alignment | since [#635](https://github.com/axioval/engine/issues/635) |
| Railway regulations | Signals are seen from a stated distance | `available_sight_distance` | **component-visibility** |  |
| Railway regulations | Level crossings meet at a stated angle and have sight fields | `alignment_crossings` | alignment-crossing | since [#646](https://github.com/axioval/engine/issues/646) |
| Railway regulations | Masts keep a distance from the track axis | `offset` | offset-from-alignment |  |
| Railway regulations | The contact wire hangs at a stated height along the track | `sections_along` | width-along-alignment | since [#642](https://github.com/axioval/engine/issues/642) |
| Railway regulations | Tracks in stations have little slope | `max_along` | alignment-value-limit |  |
| Tram regulations | Stops have a platform of stated width and height | `height_above_gradient`, `rectangle_side` | offset-from-alignment |  |
| Tram regulations | A safe space lies beside the track | `envelope_intrusions` | clearance-gauge | since [#659](https://github.com/axioval/engine/issues/659) |
| Road works guideline | Work areas keep a side distance from moving traffic | `distance` | **distance** |  |
| Road works guideline | Remaining lanes are wide enough | `sections_along` | width-along-alignment | since [#642](https://github.com/axioval/engine/issues/642) |
| Hydraulic structures | The dam's crest lies above the water by a freeboard | `elevation_above_datum` | zone-level-limit |  |
| Hydraulic structures | Dams have a crest width and slopes as stated | `rectangle_side`, `slope` | slope-by-class |  |
| Bridge inspection | Hatches and ladders reach each part to be looked at | `route_verdicts` | **accessible-route** |  |

## Sports, play, outdoor

| Document | Requirement | Composed of | Composite | Open |
|---|---|---|---|---|
| DIN EN 1176-1 | Equipment has a fall space by its height | `clearance_checks`, `@lookup` | clearance-by-height | since [#632](https://github.com/axioval/engine/issues/632) |
| DIN EN 1176-1 | Soft ground reaches as far as the fall space | `uncovered_area` | support-under-area |  |
| DIN EN 1176-1 | Openings do not trap head or fingers | `barrier_openings` | barrier-opening-limit |  |
| DIN EN 1176-1 | Platforms have guards by their height | `guard_edges`, `@lookup` | guard-by-fall-height | since [#632](https://github.com/axioval/engine/issues/632) |
| DIN 18034 | A playground has a stated size and lies near the flats | `plan_area`, `distance` | **space-distance** |  |
| DIN 18032-1 | Sports halls have a free height over the field | `headroom` | **component-clearance** |  |
| DIN 18032-1 | Walls of a sports hall are flat up to a stated height | `uncovered_area` | projection-limit |  |
| DIN 18032-1 | Fields have free strips round them | `clearance_checks` | **component-clearance** |  |
| DIN 18032-1 | Doors of the hall open outward and lie flush | `swings_into` | **door-swing** |  |
| DIN 18035 | Fields lie north to south | `bearing` | direction-of-object |  |
| DIN EN 13200-1 | Every seat sees the edge of the field | `z`, `distance`, `@pairs` | sightline-over-rows |  |
| DIN EN 15288-1 | Ways round a pool are wide enough | `narrowest_width` | clear-way-width | since [#633](https://github.com/axioval/engine/issues/633) |
| DIN EN 15288-1 | The depth of the pool changes no steeper than stated | `slope`, `surface_distances` | slope-and-cross-fall |  |
| DIN EN 15288-1 | Diving boards have a depth and room before and beside them | `surface_distances`, `clearance_checks` | **component-clearance** |  |
| DIN 18920 | Work keeps off the root area | `distance` | **distance** |  |
| FLL tree guideline | A planting pit holds a stated volume of soil | `volume` | **keyed-limit** |  |
| Waste collection | A lorry reaches the bins without backing up | `drivable_targets` | vehicle-reaches-target |  |
| Waste collection | The way from the bins to the lorry is short and level | `travel_distance`, `slope` | walk-to-target |  |

## Health and special uses

| Document | Requirement | Composed of | Composite | Open |
|---|---|---|---|---|
| DIN 18040-1 | Changing places have a hoist and a bed with room round it | `clearance_checks` | **component-clearance** |  |
| Pharmacy regulation | Rooms are present with stated sizes and joined | `allocations` | **table-allocation** |  |
| Laboratory rules | Benches keep a stated distance and ways | `parallel_pairs` | **wall-spacing** |  |
| Laboratory rules | An emergency shower lies within a stated walk | `travel_distance` | walk-to-target |  |
| Laboratory rules | Laboratories have two exits, one into the open or a rated corridor | `escape_verdicts` | **escape-route** |  |
| Explosion protection | Zones around sources hold no ignition source | `distance` | **distance** |  |
| Cold rooms | Doors open from inside and have an alarm | `@property`, `swings_into` | **property-requirements** |  |
| Prisons and secure rooms | Openings let no person through | `barrier_openings`, `light_size` | barrier-opening-limit |  |
| DIN 13080 | Clean and unclean ways do not cross | `passing_routes` | route-through-spaces | since [#662](https://github.com/axioval/engine/issues/662) |
| Archives | Shelves are no longer than stated without a cross way | `length` | **keyed-limit** |  |

## Information

| Document | Requirement | Composed of | Composite | Open |
|---|---|---|---|---|
| VDI 2552-4 | Bodies are closed solids without faults | `body_quality` | sound-bodies | since [#660](https://github.com/axioval/engine/issues/660) |
| VDI 2552-4 | Each object holds one body, not several apart | `body_quality` | sound-bodies | since [#660](https://github.com/axioval/engine/issues/660) |
| Modelling guidelines | Walls join at their ends | `member_ends` | connected-ends | since [#655](https://github.com/axioval/engine/issues/655) |
| Modelling guidelines | Beams and walls end at one another without a small gap | `member_ends` | connected-ends | since [#655](https://github.com/axioval/engine/issues/655) |
| Modelling guidelines | Pipes and ducts are joined, with no open end | `flow`, `@aggregate` | connected-ends |  |
| Modelling guidelines | Objects are not turned by tiny angles from the grid | `grid_axes` | direction-of-object |  |
| Modelling guidelines | Objects lie near the project's origin | `x`, `y` | **keyed-limit** |  |
| Modelling guidelines | Objects lie within the site | `zone_outside_area` | zone-distance-limit |  |
| Modelling guidelines | No bodies of nearly no volume | `volume` | **keyed-limit** |  |
| Modelling guidelines | Objects are named after a scheme from their properties | `@concat`, `@compare` | **expression** |  |
| Modelling guidelines | Openings are filled or named as voids | `@aggregate` | **related-count** |  |
| Modelling guidelines | Objects of a type share size and properties | `@aggregate` | **consistent-value** |  |
| Modelling guidelines | Floors are modelled with raw slab and build-up apart | `contact_share` | **slab-contact** |  |
| Modelling guidelines | Rooms reach from floor to ceiling | `cap_coverage` | **space-validation** |  |
| Modelling guidelines | No room is left without a door | `adjacent-space` | **related-count** |  |
| Exchange requirements | Every discipline delivers a model | `@source` | **object-count** |  |
| Exchange requirements | Property values come from the agreed list | `@oneOf` | **property-value** |  |
| Exchange requirements | Objects changed since the last delivery are named | model comparison | **model-comparison** |  |
| Exchange requirements | Each storey has a stated height reference | `@property` | **property-required** |  |
| Exchange requirements | Rooms carry their number, use and area | `@property` | **property-requirements** |  |
| Exchange requirements | Classification codes exist in the agreed edition | `@catalogue` | code-in-catalogue |  |
| Exchange requirements | Property values have the agreed unit and type | `@property` | **property-data-type** |  |
| Exchange requirements | The model's date fits the milestone | `@source`, `@daysBetween` | **expression** |  |
| DIN EN 17412-1 | Level of information by object and phase | `@lookup` | **property-requirements** |  |
| DIN 18290 | Structural axes are in the model | `grid_axes` | **object-count** |  |
| Handover | Rooms and equipment agree with the inventory list | `@catalogue` | code-in-catalogue |  |
| Handover | Each device names the circuit it hangs on | `flow` | **related-count** |  |
| Quantities | Stated quantities agree with the body | `volume`, `area` | **body-extent** |  |
| Circular building passport | Materials have a mass and a class of reuse | `layers`, `@catalogue` | mass-per-area |  |
