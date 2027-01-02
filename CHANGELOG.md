# Changelog

All notable changes are documented here. This project follows Semantic Versioning and Keep a Changelog.

## [Unreleased]

**Breaking for hosts**: see the entries marked so below. Packages are read as before.

### Where a finding is

- Evidence can say where in the model it was measured: `Evidence::place`, a point, a
  segment or a walk in model coordinates (#705, #706). Absent where nothing was measured,
  so other evidence is written as before. **Breaking** for hosts that build an `Evidence`
  by its fields.
- `escape-route` states the walk that is too long, from the farthest point or the door to
  the exit, and the point that is cut off where there is no walk; an exit too narrow and a
  door too low on the route state where they are. `space-distance` states the walk it
  measured (#705).
- `stair-geometry` states where each step stands that decides a finding: the riser, the
  going from nosing to nosing, or the nosing (#706). Each is evidence of its own, so a
  decision carried over to such a finding is flagged once as decided on other evidence.
- `--bcf-frame-witness` frames and lists these places as it does a witness.

### Scans of walls in layers and with mitred ends

- `scan_deviation`, `scan_coverage`, `scan_flatness` and `scan_lean` measure a body made
  of touching parts as one piece: surfaces that lie on one another within it are no side
  (#712). Such a wall was refused before.
- Where a surface facing the other way stands within twice the reach of a part of a side,
  only that part is left open, no longer the whole object; so is a surface at 45 degrees
  beside others that face the side. Coverage is an interval there (#712).

### City models

- A room, storey or unit of a city model is measured as an `IfcSpace` is, where a rule
  asks for its clear height, area, perimeter or volume (#707). It still obstructs
  nothing, and one whose surfaces do not close is not evaluated, with the reason.
  **Results change**: such rules were not evaluated. `SpaceError` has a new variant,
  `Unshaped`. **Breaking** for hosts that match it.

## [0.15.0] - 2027-01-01

A model that never states what a role rests on no longer passes the rules on that role.
Checking again is faster: `check --keep` keeps the bodies too and knows a model file that
was renamed, and every check skips exact boundaries no question asks for. What a check
measured can be read as JSON.

**Results change** for models that leave a role unsaid. **Breaking for hosts**: see the
entries marked so below. Packages are read as before.

### What a model does not say

- A rule whose applicability names a role and selects nothing in a model, some objects
  only because the model does not state what the role rests on, is not evaluated there,
  once for the rule and model (#708). Before, a model that marks no fire compartment
  passed every rule on them. **Results change** for such models: `check` ends with 4
  where it ended with 0.
- `RoleCount` has `silent` and `not_stated`, `RecognisedRole` `silent`: the objects that
  do not have a role only because the model does not say. `axioval roles` prints them,
  and exits with 4 where a role has no object for that reason. **Breaking** for hosts
  that build a `RoleCount`.
- The selector `certain` around a role leaves an object open that the role's mapping
  left out for want of a statement.

### Checking again

- A model file that was renamed is measured as the revision it is, known by its objects
  (#710): `check --keep` does so, and a host by `Options::with_kept_measurements` or
  `KeptMeasurements::recognise`. `Runtime::kept_measurements` gives the store back. Files
  written before are begun anew.

- `check --keep` keeps the bodies of the models in its file too, so that the next process
  meshes only what changed (#709); a host by `Options::with_kept_measurements`. Adapters
  read and write there by `KeptMeasurements::prepared` and `keep_prepared`.
- Exact boundaries of planar bodies are built only where a tessellated body has one, as
  only then a question asks for them (#709): a check of a house of 2.6 MB takes 2.2 s
  instead of 5.2 s.
- Fixed: what `KeptMeasurements::answers_since` lists as read could name an object by the
  number it had before the file was numbered anew. No result was affected.
- `check --measured FILE` writes what the check measured as JSON: each question its rules
  asked of the geometry, with the numbers of the answer and their bounds or why there is
  none, also of what passed (#711).

## [0.14.0] - 2026-12-31

Rules can say what they mean by their objects, such as a load-bearing wall, and leave to
a mapping how a format, an office or a project states it. A check can keep what it
measured in a file, and a later one measures only what changed. Packages may use format
0.4.0 of the Model Checking Specification.

**Breaking for hosts**: see the entries marked so below. Packages of 0.1.0 to 0.3.0
are read as before.

### Rules that name no format

A rule may say what it means, such as a load-bearing wall, and leave to a mapping
supplied with the models how one is stated. See
[Roles and mappings](docs/src/roles.md) and [ADR 0010](docs/src/adr-0010.md).

- Definition packages declare `roles`, and the selector `role` picks their objects. A
  package of `mappings` recognises them by a selector for each type system and reads
  properties without external names by an expression. `check --mapping` and
  `ExecutionPlan::supply_mapping` supply them, a format's, an office's and a project's
  in this order (#693, #694).
- `axioval roles` tells what each role finds and which objects have none, without any
  rule. Results and HTML and XLSX reports list the mappings and what each role found
  (#695).
- A role tells measured values the kind of an object the source leaves open, such as a
  proxy's (#698).
- Every parameter of a measured value that names objects takes a selector, `@name`, as
  well as class names: `alignment`, `levels`, `roof`, `outline`, `spaces`, `hosts`,
  `rails`, `landing` and the others that took only classes (#696). `sourceKind` is no
  kind of parameter any more: **Breaking** for hosts that match
  `MeasuredParameterKind::SourceKind`.
- `axioval validate` warns where a ruleset names a word of a format: a relationship,
  with the neutral kind that says the same, a class in a measured value, or a concept
  bound to its names. `--neutral` refuses it. Validated drafts carry the same as
  `warnings` (#697).
- Packages may state `schemaVersion` 0.4.0 of the Model Checking Specification.
- The selector `objectKind` picks the objects of a neutral kind, such as every physical
  element, without a class or a role (#704). `Selector` has a variant `ObjectKind`.
- `Runtime::recognise_session` and `axioval roles --objects` tell which objects each
  role recognised and by which mapping, which cannot be told and why, and all without a
  role (#702).
- **Breaking** for Rust hosts that build them field by field: `DefinitionPackage` has
  `roles` and `mappings`, `PackageTest` `mappings`, `Report` `roles` and
  `without_role`, `Names` `roles`, and `Selector` a variant `Role`.

### Checking again

- `check --keep FILE` keeps what a check measures in a file, and a later check of the
  same or a changed model, with these rules or others, measures only what no check
  before it did (#689, #699). `--keep-limit` bounds it. `KeptMeasurements::in_file`,
  `save` and `absorb` do the same for hosts. The file is as confidential as the models.
  See [Kept measurements](docs/src/kept-measurements.md).
- A host can read what a check asked and was answered: `KeptMeasurements::answers_since`
  gives each question with its numbers and their bounds or why there is none, its
  evidence and the objects it was measured from (#690). `KeptExport` writes a number of
  them as supplied measurements for another check.
- An answer is reused under another memory budget wherever that budget admits its steps.
  Before, any other budget measured everything again.
- The digest of a whole that is made of parts no longer depends on which question asked
  for it first, so more is reused.
- A changed limit costs less where a host keeps measurements (#686). The range of a
  view, the height of a free floor and the size of a circle no longer measure again
  what they do not shape; see [a changed limit](docs/src/performance.md#a-changed-limit).
  The largest shape that fits is found by sizes that rest on no limit. The bracket a
  finding states for it is about as narrow as before and may end at other
  millimetres, which gives such a finding another id.
- Narrow ways, drives, the legs of a walk, farthest places, derived relationships and
  measurements against point clouds are kept as well (#687). ADR 0008 names every
  measurement that is not, with the reason, and a gate holds the list to the code.
- `KeptBodies` reuses the bodies of a model that changed wherever the records they are
  meshed from are the same, also in a file numbered anew (#688).
- The driving service is timed like the others (#687).
- The guards of a building's slabs take far less memory and time (#691): on a house of
  2.4 MB about 0.5 GB instead of 6.8 GB, and a fifth of the time, or a sixtieth where
  the measurements are kept. The step is admitted
  to the memory budget by what it holds.
- `axioval_engine::kept_computation` keeps what an adapter computes of an input alone, in
  a file only where the type of the answer has a written form (`Nameless`).
- **Breaking** for hosts that build guard evidence: `GuardEdge::climbables` returns
  `Climbables`, which edges share and `Climbables::sift` tells one by one,
  `GuardEvidence::retain` replaces `GuardEdge::retain`, candidates take their objects
  shared or not, and `GuardEvidence::into_edges` is gone.

### What was compared

- A dry run records what the built-in checks compared for every object they judged,
  passes included, and which parameters are part of what was measured: the host service
  `ObjectComparisons`, and `comparisons` in the answer of `axioval validate` (#701).
- A finding of `free-floor-circle` and `free-floor-rectangle` states its comparison as
  data: the largest shape that fits and the size asked for.
- The parameter `overall` of a measured value is called "Overall size" and no longer
  "Overall height": it is a width in `door_clear_width` (#700).

## [0.13.0] - 2026-12-30

A finding says as data what was measured, which limit it missed and which edges or
other members decided it, the longest first. Much more can be measured: ways and
their narrow places, sides of flights, railings, ladders, water, earthworks, views,
sight distances and results another program supplies. Packages may use format 0.3.0 of
the Model Checking Specification, and the bodies of a model are prepared on several
threads.

**Breaking for hosts**: see the entries marked so below. Packages of 0.1.0 and 0.2.0
are read as before.

### Selectors that do not pass over what is missing

- A `certain` selector leaves an object undecided where a statement its source
  does not make could change whether it is selected (#620). Selectors without it
  answer as before.
- `axioval_rules::explain_selector` states the facts a selector's verdict rests
  on, and `decided_by_missing_statements` the objects a selector decides only
  because a statement is missing (#620).
- **Breaking.** `axioval_ir::causes::Cause` states its outcomes: `members` holds
  their indices in `Report::not_evaluated` (#618).

### Package format 0.3.0

- Packages may state `schemaVersion` 0.3.0 of the Model Checking Specification,
  which has everything below that a rule can name. Packages of 0.1.0 and 0.2.0
  are read as before.

### Added

- `guard_edges`, `flight_sides` and `horizontal-guard` name the bodies that keep them from
  measuring, each with why, in place of "guard measurement is unavailable" (#683).
  **Breaking**: `GuardError` has `Unplaced` and `Unbounded` and is no longer `Copy`.
- `flight_sides` lists the sides of a stair flight, or of each run of a ramp, straight or
  winding: how high barriers guard each above the pitch line, the share they run along,
  the fall beside it and where it lies. A guard service measures them with
  `GuardService::measure_guard_sides`, which refuses by default (#678).
- The explanation of a finding names the members of a measured list that decided it,
  such as the edges without a guard, the longest first and what goes on in a straight line
  as one: where each lies, how long it is, its lasting key and the comparison it failed.
  HTML and BCF reports show them (#676, #682).
- A finding carries the value it compared and the limit as data (`Finding::comparison`):
  what was measured, its interval and unit, the limits and the parameters they come
  from. `RuleCapability::states_comparison` tells which checks do (#677, #680). **Breaking**
  for Rust hosts that build a `Finding` or an `ExplanationEntry` field by field.
- The IFC geometry bridge prepares bodies on several threads
  (`Options::with_parallelism`; `check` passes its `--threads`) and keeps them for
  a host that checks again (`Options::with_kept_bodies`, `KeptBodies`): of several
  models, only those whose bytes changed are meshed again. The report stays the
  same (#679).
- An expression node's `label` takes a text with translations as well as one text.
  Findings and explanations use the name in the language asked for, else the one
  there is. **Breaking** for Rust hosts: a label is a `contract::Label`, and
  `wording::Argument` has a `Named` (#672).
- The catalogue states the `unit` a measured value's parameter is in: `m`, `m2`,
  `m3` or `deg`. Angles, areas, volumes and shares were listed as lengths
  or plain numbers; they have their own kind now, and `references` follows it. An
  angle parameter takes a rule's plain number as degrees, beside a quantity (#671).
- A definition package declares measurements the engine does not make
  (`measurements`), and `check --measurements FILE` supplies the results another
  program computed: per object a value, an interval or why there is none. Rules read
  them in the set `axioval:supplied`. Results on another revision of the model, or
  with other arguments than declared, leave the object not evaluated. The result
  records each file and its program, the evidence is never exact, and the authoring
  catalogue marks the declaration as supplied. The engine starts no program. Hosts
  supply them with `ExecutionPlan::supply_measurements` (ADR 0009, #627).
- `unitDimension` may be `time`.
- `luminance` measures how light the colours of an object are, from 0 to 1, so that a
  rule can ask for a contrast with what is around it (#668).
- A package test states the `terrain`, the context `zones` and the `pointClouds` beside
  its models, so that `axioval test` runs rules on heights above the ground, plots,
  zoning areas and what was built (#670).
- A rule names the clearance profile and the direction of a measured value: `@name` in
  place of a `polygon` or a `vector` takes a `string` parameter (#674). **Breaking for
  hosts**: `MeasuredParameterKind::reference` always names a kind of parameter.
- A sloping round handrail cut square at its ends is measured between them; without a
  level piece at either end it was left undecided (#675).
- `height_above_surface` measures an edge with a corner on the line two triangles of the
  surface share, which it refused (#673).
- A body swept from a disk states its section, a circle or a ring, so that
  `profile_dimension` and `allowed-profile` read the diameter of a handrail, a pipe or a
  bar (#669).
- An opening drawn as a free polygon that is a rectangle along its host's axes has exact
  distances in `opening_placements` and `opening-zone`, as one stated as a rectangle (#667).
- `line_spacing` places members along the object itself with `along`: an axis of its
  placement, the longer side of its footprint, its outline all round or the axis it
  is swept along; and states where each stands (`x`, `y`). `together` makes one row of
  members side by side. `direction` alone took one
  direction of the model, so walls at different angles needed a rule each (#636).
- `terrain_distances` measures the top or the underside of an object against the
  supplied terrain at every place of its plan, or all round its outline: the least
  and the greatest height, and where. `above_terrain` knew only a mean and one point.
  Hosts answer `TerrainService::measure_gap`, which refuses by default (#637).
- `bends` lists the bends and corners of a pipe, a cable or a bar with their radius,
  angle and the straight lengths beside them (#657).
- An aggregate ranges over the objects a measured member names, `{"kind": "member",
  "field": "other"}`, so a rule reads the spaces a route passes or the element a layer
  meets (#666).
- An expression reads the property, ranges over the objects and walks the path its rule
  states: `@name` in place of a property, an object type or a step of a path names a
  parameter of the definition, so one template serves any of them (#665).
- A draft's diagnostics can be had in German: `DraftValidation::word`, and
  `axioval validate --locale de` or a served request's `locale` (#663).
- The catalogue labels every parameter of a measured value or list and every option of a
  choice in English and German (`label`, `optionLabels`), the options of the expression
  kinds' choices included (#664).
- `strike_places` lists the faces, edges and corners a rolling sphere touches past the air
  terminals, or that lie outside every protection angle (#656).
- `view_angle` is the horizontal angle the windows of a space open to an eye, `sky_share`
  the share of its floor from which some sky is seen, and `window_views` lists how far
  each window looks (#654).
- `envelope_intrusions` takes a `widening` table by radius and `cant=true`, so that one
  rule sweeps a clearance gauge through straights, transitions and bends. Hosts say
  with `AlignmentService::envelopes_follow` that they honour it (#659).
- `sight_field_bodies` lists what stands in the sight field where an alignment crosses
  another, seen from a stated distance before the crossing. Hosts answer
  `AlignmentService::measure_sight_field`, which refuses by default (#646).
- `layer_junctions` tells whether chosen layers of an element run on into each element it
  meets: the gap between them and over how much of the junction they touch (#640).
- `reached_spaces` lists every space one gets to from a space, a door, a stair or a lift
  through doors and openings, ending at what `stop` names and, on request, staying on
  its storeys (#643).
- `sections_along` follows a body in every section along an alignment: its least and
  greatest width, height, area and underside, and where. Hosts answer
  `AlignmentService::measure_alignment_body`, which refuses by default (#642).
- `water_basins` lists the water a floor, a roof or a tray holds with what stands round
  it, up to where it first runs over: its volume, depth, level and area (#641).
- `volume_between` measures how much of a body lies between two heights,
  `volume_below_ground` and `volume_above_ground` split it at the supplied terrain, and
  `earthwork_volume` is what is dug or filled between the original and the finished
  one. Hosts answer `TerrainService::measure_volume` and `surface_over`, which refuse
  by default (#645).
- `scan_flatness` and `scan_lean` read from a point cloud how large the gap beneath a
  straight edge laid on a side is and how far the side leans out of plumb. Hosts answer
  `PointCloudService::measure_scanned_shape`, which refuses by default (#658).
- `facing_gaps` lists how far apart two bodies stand where they face each other, at the
  narrowest and the widest place and over which length, in any direction (#649).
- `member_ends` lists both ends of a wall, a beam, a barrier or a pipe with what each
  meets straight on and beside it and how large the gap is, as `handrail_ends` does for
  handrails (#655).
- `ladder_rungs` lists the rungs of a ladder with their spacing, clear width and depth,
  read from one body or from its parts (#648).
- `passing_routes` lists at a space, a door or a stair the walks of other spaces that
  pass it, so that a rule tells where two kinds of ways meet (#662).
- `alignment_crossings` lists where alignments cross in plan, at which stations and
  angle and how much higher the other lies, and `alignment_spacing` how near and how
  far apart they run. Hosts answer `AlignmentService::measure_alignment_pair`, which
  refuses by default (#653).
- Walks are measured past bodies known only within bounds: `travel_distance`,
  `escape-route`, `route_legs` and walks across levels refused a whole model for one
  body that could not be meshed, one round column in the walking band or one mesh
  that does not close. The distance is now an interval where such a body may stand in
  the way, and as exact as before where none can (#661).
- `overhangs` lists how far an object reaches beyond each side of others or of a
  context zone, or stays behind it: eaves, stepped-back storeys, hoods, bays across a
  building line (#651).
- The `effective_…` values know devices that do not reach all round: with
  `field_angle` (or `field_angle_property`), `field_axis`, `field_turn_property` and
  `least_range` a camera, a sidewall sprinkler or a motion detector covers a field in
  front of it, in the modes `disc` and `visible`. Hosts are asked through
  `CoverageRequest::with_fields` and must not ignore it (#650).
- `body_quality` tells whether a body is closed and in one piece: its open edges, the
  parts that do not touch, faces that cross and faces without area. Until now such a
  body only left other values not evaluated. Hosts answer
  `TriangleCountService::inspect_body`, which refuses by default (#660).
- `joined_outline` measures several objects as one: a row of houses, the rooms of a
  fire section or the members of a derived group have one length, width, diagonal,
  perimeter, area, convex area and height. A rule could only measure each alone (#647).
- `centroid` states where a footprint or a body centres and `centre_distance` how far
  a column stands off the middle of its footing, whatever their placements are. Hosts
  answer `ProximityService::measure_body_centre`, which refuses by default (#652).
- `to=@selector` and `to=@anchor` for `distance`, `count_within`, `sum_within` and the
  other values within a radius, and the same for every value that took only source
  kinds for what it is measured against (`headroom`, `clear_width`, `plan_overlap`,
  `uncovered_area`, `envelope_intrusions`, `line_spacing` and more): a neighbour's
  distance to the object checked can be read beside its own height or rating. An
  object a selection leaves open widens the value or leaves it not evaluated (#644).
- `farthest_distance` measures how far the farthest place of a room lies from the
  nearest window, exit or sign, straight or round what stands in the way, and
  `farthest_place` where that is. Hosts answer
  `PlanSpanService::measure_farthest_place`, which refuses by default (#639).
- `embedded_stretches` tells how long a bar, a pipe or a pile runs inside other
  objects and beside them, along its own axis (#638).
- The axis of a beam, a pile or a post of any section with stated measures is known,
  not only that of round ones; `parallel_runs` reads them too (#638).
- **Breaking.** `MemberAxis` states its whole `course` and its `bends`;
  `MemberAxis::straight` makes one without any (#636, #657).
- `narrowest_width` measures the least clear width of the way over a corridor, a
  pavement or any other surface one walks on, between what stands in it and doors
  standing open, and `narrow_places` lists every place narrower than asked with how
  long it stays so, where it lies and whether another way as wide leads round it.
  Until now a corridor with a narrow stretch was not evaluated. Hosts answer
  `DrivingService::narrow_ways`, which refuses by default (#633).
- `route_legs` lists what the shortest walk out of a space passes: the rooms, stairs
  and ramps in walking order, the door each is entered by, its length, clear width,
  step, slope and turn, and how much of it leads one way only. Rules on dead ends, on
  routes through other rooms and on single steps compose from it. Hosts answer
  `MetricRoutingService::route_legs`, which refuses by default (#634).
- `alignment_pieces` cuts an alignment wherever one of its laws changes and states
  curvature, gradient, vertical curvature, cant and height of the same place
  together, so a formula on several of them is judged along the whole line.
  `sight_distances` states the least sight distance over every stretch of a road, and
  `available_sight_distance` takes `over`, how far on the eye may stand; both hold for
  every place, not only where one looked. `max_along` and `min_along` read `height`.
  Hosts say by `AlignmentService::sights_over_stretches` that they measure over a
  stretch, which none does by default (#635).
- A `lookup` reads tables stated in steps: `steps` says of a numeric key column
  that its rows apply `upTo`, `below`, `from` or `above` the number in the cell.
  The nearest step counts, together with the exact keys of other columns, and a
  blank cell is the open end. A key interval across a step gives every value the
  rows state. **Breaking** for other adapters of the expression evaluator:
  `ExpressionContext::lookup` takes the steps (#632).
- The `counterpart_…` coverage values take `shared_with=<objects>`: the whole is
  then the region the object shares with those, where they overlap in plan or,
  with `meeting=face`, where parallel faces look at each other from within
  `gap`; with `between=true` only what lies between the two covers it. A rule
  can so ask for a net under the 3 m two workplaces overlap over, or for
  cladding running on behind a whole junction of walls. Hosts answer
  `PlanAreaService::measure_region_cover` (#625).
- `body_station;alignment=…;end=low|high` measures the least or the greatest
  station of an object's body along an alignment, and the member list
  `alignment_distances;alignment=…;to=…` the clear distance along it to every
  other object's body, positive ahead and negative behind in the direction of
  the alignment, so a rule can ask for a protecting vehicle 75 m of road ahead
  of a work area, on a curve too. A body over the alignment's end is not
  evaluated. Hosts answer `AlignmentService::measure_alignment_span` (#624).
- The member lists `barrier_openings` and `footholds` read a railing or parapet by
  where its material lies, whether one body or many: for each straight run the
  largest sphere that passes within a height band, with the clear width between
  the bars and its place, and the parts one can stand on, by height and depth.
  Panels and glass have no opening. Other adapters answer `measure_barrier` of
  the guard service, which refuses by default (#628).
- The member list `underside_gaps` tells how far a railing's underside lies above
  the surface beneath, without the posts, and `surface_distances` the vertical
  distance between two surfaces at every place: least, greatest, and the length or
  plan area where it lies in a band. Other adapters answer `measure_local_heights`
  of the proximity service (#623).
- `handrail_ends` lists each end of a handrail, whatever solids its body is made
  of and however many objects it goes on in: where it is, where it points, and
  the distance to the first wall, floor or post straight on and to the nearest in
  any direction, with a lasting `key`. What cannot be told, or bounded, is not
  evaluated; a rounded end that a post or baluster close by may hide is listed as
  uncertain (#626).
- Members of measured lists say where they lie in the model, in metres:
  `guard_edges`, `steps` and `runs` by `start_x` … `end_z`, `edge_curves` and
  `rail_gaps` in plan, `rail_extensions` by `x` and `y`; `guard_edges` and
  `steps` also by their `length`. `guard_edges;corner=…` ends an edge at every
  corner of the outline and gives each a `key` it keeps when the model is
  delivered again, as `edge_curves` does without a parameter. The catalogue
  states per list whether its members have such a key and what it is derived
  from (`lastingKey`). Without `corner` the edges are those there were (#621).
- `barrier_openings`, `footholds`, `underside_gaps`, `surface_distances`,
  `landings` and `clear_widths` also say where they lie: the middle of an
  opening, where a foothold is deepest, where a distance is least and greatest,
  where a landing begins and where a width is narrowest. `barrier_openings`,
  `footholds` and `steps` give their members a lasting `key` (#621).

### Fixed

- The plan overlay returns only regions it accepts itself (axiolid-overlay
  0.4.14), so a footprint is no longer refused for a rounding in its own result
  and none is united at a coarser tolerance. A gap whose corners all lie within
  the tolerance of the outline stays open where it was filled (#619).

## [0.12.0] - 2026-12-28

Rule packages have a format of their own, which the
[Model Checking Specification](https://axioval.github.io/mcs/) (MCS) states and
the engine follows. A rule set can say exactly which library it was written for,
a result says exactly what it was computed with, and a package carries its own
tests. Many more things of a model can be checked: grids, networks, documents,
schedules, colours, lanes and laps.

**Results that change**, on the same model with the same rules:

- `horizontal-guard` and `guard_edges` look at every stretch of an edge, and
  count a barrier only as high as it is closed. Open edges that passed are
  found (#604, #606).
- Rules left open for a relationship that is not defined for an object, such as
  the spaces beside a door exchanged as a proxy, no longer find something (#611).
- Doors without panel properties, walls whose thickness changes, and property
  sets sharing a name with a quantity set are read, so rules on them decide
  (#420, #424, #594).

**Breaking for rule sets**

- Packages that state `schemaVersion` 0.1.0 are still read. Refused when
  compiled are ids without a scheme (`t.Wall` instead of `t:Wall`), and
  references that name nothing, such as a requirement of a target group the rule
  does not have (#612).
- A definition package given twice with different content is refused unless the
  rule set pins one of them (#614).

**Breaking for hosts**: see the entries marked so below.

### The package format is the one MCS states

The [Model Checking Specification](https://github.com/axioval/mcs) owns the
format of rule packages. The engine embeds its contract, version 0.2.0, and is
held to its 758 package and 76 archive conformance cases (`fixtures/mcs`,
#612, #613). See [MCS package archives](docs/src/mcs-archives.md).

- Packages state in `schemaVersion` the lowest format version they need, and
  every version up to 0.2.0 is read (#615). A later one is refused by its version
  before anything else is looked at.
- A ruleset pins a definition package by id, version and digest and accepts no
  other content. Several versions may be given; the pinned one is used. Rulesets
  of one run may not use different versions of one package (#614).
- Every result records the packages it was computed with, by version and digest:
  `packages` in the JSON result, the cover of an HTML report, and the sheet
  `Packages` of a workbook (#614).
- `axioval test` runs the tests a package carries: models with the objects each
  rule must find or leave open (#617).
- Archives of layout 0.2.0 are read and written, and those of 0.1.0 still read
  (#616): `axioval export --profile mcs`, and as a library `axioval_mcs::Package`.
  A read archive converts into one, which also brings old archives up to date.
- `axioval validate` checks definition packages without a ruleset.
- Refused now, having been accepted and never worked: a requirement of a target
  group the rule does not have, a citation of an undeclared source, an image
  whose name and media type disagree, a default outside `allowedValues`, a text
  pattern over a number, and references that name nothing (#612).
- **Breaking.** `RuleSetPackage::definition_packages` holds `UsedDefinitions`.
  `SUPPORTED_SCHEMA_VERSION` is `FormatVersion::SUPPORTED`.
  `CheckedDefinitions`/`CheckedRuleSet` describe `ExecutionPlan::packages`.
  Compiling refuses a package whose ids, versions or texts the format does not
  allow, such as an id without a scheme. `axioval_mcs::resolve_definitions` no
  longer fails: the compiler refuses packages that differ. `values::derived_value`
  takes the `RuleContext`. A concept is found by its external name only, no
  longer by an id that happens to be a source's own name, such as `Elevation`.
- `unitDimension` may be the QUDT quantity kind of a length, area, volume or plane
  angle, so such properties are type checked too.

### Added

- The member list `drivable_targets` tells what a vehicle of stated dimensions
  gets to from an object over given surfaces, up ramps and between obstacles:
  true where a way with a clear swept area is found, false where not even a
  disc as wide as the vehicle gets through, otherwise not evaluated. Hosts
  register `DrivingServiceHandle` (#597).
- The member list `edge_curves;chord=…` measures how tightly the edges of a
  footprint curve, on the inside and the outside of a bend, so a rule can ask
  for the least radius of a curved ramp or lane. The radius is an interval
  taken from the edge's bulge over a chord, so it also holds for a tessellated
  body; other adapters answer `measure_outline` (#597).
- Expressions compute powers and logarithms: `power(base, exponent)`, `exp`,
  `ln` and `log10`, in the tree and in the text form. Results are intervals
  that hold the exact value and are the same on every platform. A quantity is
  raised to a literal exponent that leaves whole unit exponents; a logarithm of
  what may be zero or below is not evaluated (#587).
- Expressions read a part of a text (`extract`, by a regular expression with one
  group) and the number a text states (`toNumber`, with a decimal point or
  comma), so `REI 90` is compared by its minutes and a room number with its
  storey. A text that states no number is not evaluated, naming it (#588).
- Expressions compute with dates: `daysBetween` counts whole days, and
  `addMonths` moves a date by calendar months, so a rule can bound the age of an
  inspection or the length of a warranty. There is no "today": a rule states its
  reference date (#589).
- The measured value `floor_area_by_height;from=…;to=…` is the plan area of a
  space's floor whose clear height lies in a band, so living area under a sloped
  roof, full storeys and habitable attic rooms can be checked. Of a tessellated
  space it is an interval; a body that is not closed is not evaluated (#590).
- `network_volume`, `network_length`, `network_sum` and `network_count` measure
  along one route through a distribution network, such as the water between a
  heater and the farthest tap, and `network_routes` lists the routes. Undecided
  flow directions widen the value; a mesh with too many routes is not evaluated
  (#592).
- The member lists `documents` and `approvals` hold the documents and approvals
  an object or its type refers to, with their numbers, locations, status and
  dates, so a rule can ask for a manual, or for a certificate valid on a stated
  day. The IFC adapter reads them from IFC2X3, IFC4 and IFC4X3; other adapters
  answer `DocumentServiceHandle`. Member fields may be dates (#593).
- Structural grids are read: `grid_distance` is how far an object lies from the
  nearest grid axis or crossing, `grid_axes` and `grid_crossings` list them with
  distance, angle and name, so a rule can ask that columns stand on crossings
  and walls run along axes. The IFC adapter reads `IfcGrid`, straight and
  circular axes; other adapters answer `StructuralGridServiceHandle` (#591).

- The body of an `IfcSite` is measured like that of any product, so it may be a
  counterpart of distances and free volumes and a landing of `guard_edges`; it
  is the finished terrain of `above_terrain`, `mean_terrain_height` and the
  setbacks unless a file supplies one. One that cannot be measured is listed as
  unmeasured. `TerrainServiceHandle::over` layers two terrains (#607).
- `axioval:source`, `source` selectors and `--discipline-map` read the view
  definitions, the length, area and volume units, the authors, the
  organisations and the size of the file a source came from, so a rule can ask
  for `ReferenceView_V1.2` or metres (#599).
- `axioval:presentation` answers `Colour`, the surface colours of an object as
  `#RRGGBB`, and their components `Red`, `Green` and `Blue`, with the precedence
  `Transparency` follows (#600).
- `axioval:source` answers the values of a source's georeference
  (`coordinateReferenceSystem`, `geodeticDatum`, `verticalDatum`, `eastings`,
  `northings`, `originHeight`, `mapScale`, `mapRotation`), and
  `elevation_above_datum` measures an object's elevation above the vertical
  datum, above sea level, say, so floors can be held above a flood level (#598).
- `axioval:task` answers the scheduled and actual start and finish of a task as
  dates, its durations in days and its completion, from `IfcTaskTime` or, in
  IFC2X3, `IfcScheduleTimeControl`; with a path over `IfcRelSequence` a rule
  holds tasks in order (#602).
- `check --geometry` warns (`models-apart`) of a model whose bodies all lie
  apart from the first model's, and from every model overlapping it, though both
  state one frame: a clash or clearance between them finds nothing (#584).
- The member list `parallel_runs` measures how far other members run side by
  side with a bar in space, and where along it, so a rule can hold laps of
  reinforcement to a length by diameter. A new `MemberAxisServiceHandle` states
  the axes of swept disks and round extrusions (#601).

### Fixed

- Fewer rooms are left open by a free-floor check because the plan overlay
  refuses a footprint it built itself: such a union is tried again at slightly
  coarser tolerances, far below the margin every shape placed keeps.
- A derived relationship asked of an object it is not defined for is not
  evaluated, saying so: `adjacent-space` of a door exchanged as a proxy
  answered that no space lies beside it, and a rule counting them found it.
  The same holds for `contained-in-space`, `adjacent-across`,
  `overlapping-group-space` and `spans-level`, in either direction. In a
  selector, and after the first step of a path, such an object still has no
  relatives (#611). `RelationshipSelectionError` has a new case, `NotDefined`.
- `horizontal-guard` and `guard_edges` keep the measured edges once rather than
  twice, which halves their peak memory on models with many edge stretches.
- A value of the ruleset (`values`) may list other objects: an aggregate,
  `argmin`, `argmax` or `pairs` in one is evaluated wherever the value is read,
  as the same expression inline is. The ruleset loaded, but every object reading
  such a value was not evaluated (#609).
- Measuring a stair flight in several pieces over a finely meshed floor no
  longer grows until memory runs out: what the floor leaves open of a tread was
  cut again along every floor triangle, also those beside it. This concerns every
  value and capability that reads a flight, `handrails` among them (#610).
- `axioval:derived.adjacent-across` reads a straight wall whose thickness
  changes along it (a pier, a niche, a lining): each side has one face per
  stretch, and a space's overlaps with the faces of a side add up. Such a wall
  was refused, and every space beside it stayed open (#594).
- A body whose coordinates carry a micrometre of rounding is measured within
  bounds by `contact_gap`, `contact_area` and `rectangle_side`; it was refused
  as a tessellation of curved faces (#595).
- A door that states an operation type but no panel properties is read: its
  leaves follow from the operation type and the width, and the evidence says
  so. This covers single and double swing doors; a leaf's thickness stays
  unknown (#424).
- A property set and a quantity set of one name on one object are told apart by
  which of them holds the property asked for. Only a name both hold is refused
  (#420).
- A free floor beside a finely meshed curved wall is measured where the wall's
  mesh stands a few micrometres off plumb; the plan overlay refused such
  strips.
- A measured value reading a property of other objects (`sum_within;value=…`)
  reads one the ruleset computes or the engine measures. It was looked up in the
  source instead, which stopped a debug build and found nothing in a release
  build. A computed value reading itself that way is refused when the ruleset
  compiles (#596).
- `guard_edges` and `horizontal-guard` measure what stands at each stretch of a
  walking surface's edge. A railing touching the corner where the outline
  starts, one body on several sides, a railing low in part, and railings
  elsewhere than around an opening made whole open sides pass; long walls and
  wide ground beside an edge were missed. Every stretch is now an edge of its
  own, openings in the surface have edges, a landing falls as deep as it lies
  at the edge and is as wide as it runs on, and the slab next door is a
  landing. A hole in a barrier is reported as the stretch it leaves open
  (`missing_barrier` or what is wrong with the landing there) rather than as
  `hole_in_barrier`. Expect other findings than before (#604).
- A barrier counts only as high as it is closed from the walking surface up:
  the wall of the storey above, or a lintel over an opening down to the floor,
  made an open edge pass. The new optional `maximum_barrier_opening_metres` of
  `horizontal-guard` and `barrier_opening` of `guard_edges` state the widest
  opening below or within a barrier, 1.5 m unless stated (#606).

### Changed

- `MeasuredMember::fields` is a `MemberFields`, read as the map it replaces:
  one sorted run rather than a tree, which takes a third of the memory. A
  provider builds it from an array, an iterator or a `BTreeMap` (#466).
- axiolid-overlay 0.4.13, which takes thin strips it refused before.
- Real zoning plans are read (`check --zones` on XPlanGML): versions 5.0 to
  6.1, arcs, the answers of feature services, and the class names of the
  standard (`BP_BauGrenze`, `BP_BauLinie`). Every published plan tried was
  refused before, for a feature that states no zone; those are now counted in
  `passed_over` of the result's `zone_files`. A feature that does not bind, or
  holds for other levels or some storeys only, is no zone, and a value that
  does not hold outright is not evaluated. The reader moved out of the engine
  core: `axioval_citygml::read_zoning_plan` replaces
  `ContextZones::read_xplan_gml`, and `ContextZones::read_gml` is gone; use
  `read_cadastre_gml` for a cadastre (#603).
- The IFC and geometry libraries are updated (openbim-ifc 0.44, ifc-geometry
  0.35, axiolid-mesh-compile 0.3.69), and only one version of each is built
  (#585). Bodies with elliptical cuts are measured, and a curved wall with a
  flush niche is decided where it was left open.
- `guard_edges` and `horizontal-guard` no longer refuse every edge of a model
  for one body that is curved or could not be meshed. Such a body leaves open
  only the stretches it may reach, in the roles the rule admits it to, and is
  named; a curved surface is judged within its deviation. `GuardEdge::at_most`
  is what may stand at an edge, and `GuardEvidence::refusal` why one surface
  was not measured (#605).

## [0.11.0] - 2026-12-23

More of a real model is decided, clashes that were missed are found, and a
revision is checked again in a fraction of the time. On 15 real models the
inventory rule set left 10,858 outcomes not evaluated in October and 2,228 in
its last full run. The proof of clash depths (#572) came after that run: it
leaves about 1,200 pairs open there that passed unproven before.

**New**

- Reports in German (`--locale de`), with the names of rules and objects, and
  with a table of what was not evaluated by its cause.
- Checking a revised model again measures only what the revision changed, also
  where an export numbers its instances anew.
- CityGML and CityJSON models as sources, point clouds as evidence of what was
  built, an ICDD container of the whole result (`--icdd`), and a binary format
  for rule packages and reports.
- Levels in `dB`, temperatures in `°C`, illuminance in `lx`.

**Results that change**, on the same model with the same rules:

- `clash` finds overlaps deeper than the tolerance that no tried point had
  hit, and leaves a pair open whose depth is not bounded. Pairs at exactly the
  tolerance are no clash (#572).
- `slab-contact` measures the share of the slab's side that touches, not of
  its whole surface. **Raise a minimum that was lowered to fit the old share**
  (#565, #567).
- `space-validation` judges many spaces that were open, so it reports many
  more findings; a gap is no longer covered by a wall merely in line with it
  (#559, #564).
- A value exactly at its limit meets it, whatever the last digits of its
  coordinates (#369, #560, #561).
- `distance` in space counts a solid inside another as 0 m apart.

**Breaking for rule sets**

- A rule asking for a value without any of its sources, such as
  `door_clear_height` without `stated` or `overall`, is refused when it is
  compiled. Before, it was accepted and judged nothing (#528).

**Breaking for reports and decisions**

- Findings of `unique-value`, `consistent-value` and `numbering-consistency`
  in groups of more than 21 objects have new ids, and so have findings whose
  ids repeated in one report. Decisions on them have to be made again (#579,
  #580).
- The workbook has a new second sheet, and the columns `rule name` and `name`
  beside the ids: read sheets and columns by name (#570, #571).
- `check` and `compare` end with status 1 when an output could not be
  written, and write all the others (#581).

**Breaking for hosts:** several error types and enums have new variants, some
are no longer `Copy`, and the `Options` of the HTML and spreadsheet sinks have
new fields. A host's own proximity, space or contact service has to state more
than before, or pairs stay open (#564, #565, #572). Each entry below says what
to change.

### Security

- The lock moves `serde_json` to 1.0.157, past RUSTSEC-2026-0649, -0650
  (parsing a `Value` from untrusted input can overflow the stack) and -0659.

### Added

- Point clouds (LAS, LAZ, E57) as evidence of what was built, in the new
  crate `axioval-pointcloud` (facade feature `pointcloud`) and never as
  objects: `check --point-cloud ACCURACY=FILE --point-cloud-in model|map`.
  Three measured values compare a modelled object with the scan:
  `scan_deviation`, how far a side of it lies at the most from the scanned
  surface; `scan_coverage`, how much of the side was scanned; and
  `scan_distance`, the least distance to anything scanned. Each is an
  interval from the stated accuracy and the density of the points around the
  place measured; a place without points is not evaluated. A cloud stands in
  the model's own coordinates on the caller's word, or is placed on the map as
  a city model is. Its points near the model count against the memory budget.
  The result's additive `geometry.point_clouds` records each file. New:
  `PointCloudService` and its requests, `reads_point_clouds`,
  `Runtime::memory_budget`, `Options::with_point_clouds`,
  `GeometryReport::point_clouds` and `InputRole::PointCloud`
  ([#191](https://github.com/axioval/engine/issues/191)).
- Messages in German, and by code. `check --locale de` words every finding
  and not-evaluated outcome in German in the summary, the HTML, spreadsheet
  and BCF outputs, and beside the English `message` in the JSON result;
  `--wordings` states each message's stable code and typed arguments
  (numbers with units, intervals, objects, nested causes, lists) without a
  language; `axioval report --locale` words a saved result. Hosts hold an
  `axioval_ir::wording::Recording` and call `Report::word` with
  `axioval::messages()`. Without either the output is byte-identical to
  before. The catalogues are `messages/en.json` and `de.json` of each crate,
  and a text without an entry fails the message gate. `Finding` and
  `NotEvaluated` gain `wording` and `shown_message()`; the BCF, spreadsheet
  and HTML options gain `locale`, and HTML templates `{{lang}}`.
  **Breaking:** struct literals of these types name the new fields
  ([#193](https://github.com/axioval/engine/issues/193)).
- Checking a revised model again measures only what the revision changed:
  a host hands every run one store, `Runtime::with_kept_measurements`
  (`KeptMeasurements`), and a geometry service's answer from an earlier run
  is reused where the bodies it was measured from are unchanged. The report
  is a full run's, byte for byte; rules are still judged in full. Covered are
  the free-space, proximity, contact, sight, plan-area, plan-span and space
  services. A service states what it measures from in the new method
  `content` (`MeasuredContent`); one that does not is asked again in every
  run. See ADR 0008. A second check in one process words its messages with
  `--locale` and `--wordings` as the first did, reused answers and kept
  plans included
  ([#409](https://github.com/axioval/engine/issues/409)).
- A check with `--locale de` is German throughout: the steps of
  explanations, integrity records, geometry notes, what an IDS document left
  unchecked and why, the listings of `axioval report` and the notes on
  stderr, beside the messages. The errors of the libraries adapters call are
  worded by variant, or quoted as the library's. With `--locale` or
  `--wordings` the JSON result states a `wording` for these too; without,
  it is unchanged. New for hosts: `Argument::Quoted`, `wording::quoted`,
  `debugged` and `library`, `ExplanationEntry::shown`,
  `axioval::message_files` and `axioval_ids::MESSAGES`. **Breaking:**
  struct literals of `ExplanationEntry` name `wording`
  ([#550](https://github.com/axioval/engine/issues/550)).
- `check --timings` names the subject a long rule is on: a rule running for
  10 seconds, 20, 40 and so on prints the object it is judging and since
  when, and an object that took 10 seconds or more its own time, so a slow
  rule is told from a stuck one. New for hosts:
  `Runtime::with_subject_observer` and `progress::subject`
  ([#515](https://github.com/axioval/engine/issues/515)).
- HTML and spreadsheet reports call rules and objects by their names, with
  the ids beside them. `axioval check` takes a rule's name from its ruleset,
  in the language of `--locale` where it has that language, and an object's
  from the model; `compare` names the objects. The workbook gains the
  columns `rule name` and `name`. For hosts: `axioval_ir::names::Names` in
  the new `names` option of both sinks, `ruleset_names` and
  `axioval_ifc::object_names`; without names both write the same bytes as
  before, and the JSON report is unchanged. **Breaking:** struct literals of
  the sinks' `Options` name `names`
  ([#570](https://github.com/axioval/engine/issues/570)).
- HTML and spreadsheet reports sum up what was not evaluated by its cause,
  the most frequent first: how many outcomes and objects a cause leaves open,
  which rules, and whether it is a fact about the model data. Thousands of
  outcomes come down to a few dozen causes; the counts add up to the outcomes
  not evaluated. `--html-not-evaluated folded|left-out` folds the list of the
  outcomes or leaves it out, and says so; by default it is as before. The
  workbook gains the sheet `Not evaluated`. For hosts:
  `axioval_ir::causes::causes`, `causes` in the options of both sinks,
  `axioval_html::OutcomeList` and
  `axioval_host_ifc_axiolid::ModelDataCauses`. **Breaking:** struct literals
  of the sinks' `Options` name the new fields
  ([#571](https://github.com/axioval/engine/issues/571)).
- HTML and spreadsheet reports list the first 20 objects and pieces of
  evidence a finding cites and count the rest (`and 1711 more`), the ones of
  the subject itself first; `--cited N` and `Options::cited` of both sinks
  change the limit. A value shared by 1,700 objects no longer makes a page of
  more than a gigabyte. A finding citing more than 20 reads differently than
  before, also without names; the JSON result holds them all. A text longer
  than a cell holds is cut and says so, where it failed the whole workbook
  before. **Breaking:** struct literals of the sinks' `Options` name `cited`
  ([#577](https://github.com/axioval/engine/issues/577)).
- Findings about a large group cite it once instead of with each member. A
  finding of `unique-value`, `consistent-value` or `numbering-consistency`
  cites its own evidence and the first 20 others; its message still counts
  all of them, and `consistent-value` names the first 20 of the other values
  and how many more. The finding on the group's first object cites the whole
  group and is reached from every other one
  ([Large groups](docs/src/capabilities.md#large-groups)); values
  `unique-value` compares under a tolerance are no group, so there is the full
  count alone. 3,000 walls sharing a name
  made a JSON report of 4.2 GB at a peak of 7.5 GB of memory; now it has 32 MB
  at 156 MB. BCF descriptions list the first 20 related objects and pieces of
  evidence and count the rest (`--cited N`, `Options::cited`), and a viewpoint
  shows the subject and at most 100 related objects (`--bcf-viewed N`,
  `Options::viewed`); the description counts the others. **Breaking:** the
  findings of groups of more than 21 objects get new identities, except the
  ones that cite the whole group, so decisions on them have to be made again
  and their BCF topics get new GUIDs; smaller groups keep theirs. Struct
  literals of `axioval_bcf::Options` name `cited` and `viewed`. New for sinks:
  `axioval_ir::names::listed_evidence`
  ([#579](https://github.com/axioval/engine/issues/579)).
- The causes of what was not evaluated name the model that is off and stand in
  one row each. A model whose coordinate system differs from the first one's is
  named with it and the distance, `` `ifc-step:mep.ifc` is not in the coordinate
  system of `ifc-step:arc.ifc` (world frame moved by 18.8507 m) ``, and marked as
  model data; the reason its objects are unmeasured for reads so too. An
  outcome open for objects that cannot be measured, a counterpart's extent, ten
  obstacles, the slabs around a space, counts under why they cannot be; where
  they have several causes it stays one of its own. What differs only in
  objects, numbers or how its message is put together is one cause, and
  whether it is model data no longer splits it: a cause open partly for the
  model data says how many of its outcomes are. New for hosts:
  `wording::note_cause` and `because_of`, and the argument `because`
  (`wording::BECAUSE`) of a message left open for other objects
  ([#578](https://github.com/axioval/engine/issues/578)).
- An object added to a revision or deleted from it no longer has every
  placement, clearance and circulation search measured again, only
  those it is near ([#549](https://github.com/axioval/engine/issues/549)).
- Walkability, metric routing, walking surfaces, boundary coverage, facades,
  guards and shelf lengths are measured again only where what they read
  changed too, and what bounds, overlaps, duplicates and caps a space only
  where a body beside it did
  ([#549](https://github.com/axioval/engine/issues/549)).
- Kept measurements survive an export that numbers its instances anew: an
  object is known again by its GlobalId and class, and an answer about it is
  written with its new number. Where the new numbers order the objects of an
  answer differently it is measured again, but for distances, clash pairs and
  plan overlaps. New: `axioval_ir::renumbering`, `axioval_ifc::identities`,
  `AxiolidGeometry::with_identities`, `MeasuredContent::identities` and
  `KeptStatistics::{carried, reordered, order_free}`
  ([#566](https://github.com/axioval/engine/issues/566)).
- `locator!` in `axioval-ir` writes an evidence locator as `format!` does and
  notes the objects it names for whoever collects them. No locator changes
  ([#566](https://github.com/axioval/engine/issues/566)).
- The views of a survey of sight are kept one by one, and measured again only
  where a body near the line of sight changed; what lies beside an object only
  where a candidate within reach did. A body standing outside what an eye sees
  a target through is not read any more. New: `SightService::views`
  ([#549](https://github.com/axioval/engine/issues/549)).
- `check --icdd FILE` and `compare --icdd FILE` write the result as one ICDD
  container (ISO 21597-1): the JSON result, the BCF issues, the models and
  the rule packages, with every finding linked to its IFC objects by
  `GlobalId`, its topic and its rule. `axioval report`, `decide` and `bcf`
  read the result back out of one, `axioval icdd read` lists what any
  container holds, and `export --profile icdd` writes the rule packages as
  one. `axioval-icdd` gains `Container` (bounded reader and deterministic
  writer), `export`, `IcddProfile` and `ContainerReader`. **Breaking:**
  `UnavailableIcddContainerReader` and
  `ICDDAssemblyError::IntegrationUnavailable` are gone
  ([#200](https://github.com/axioval/engine/issues/200)).
- CityGML 2.0 and 3.0 city models as sources of a check, in the new crate
  `axioval-citygml` (facade feature `citygml`), read into the same objects,
  attributes, relations and shapes as CityJSON, so a neighbour gives the same
  distances and findings in either. References between surfaces, implicit
  geometries and measures with units are read. A document that declares a
  document type, mixes reference systems or holds a reference leading back to
  itself is refused by name. `ReferenceSystem` reads the German surveying
  authorities' names of ETRS89 / UTM
  ([#543](https://github.com/axioval/engine/issues/543)).
- CityJSON 1.1 and 2.0 city models as sources of a check, in the new crate
  `axioval-cityjson` (facade feature `cityjson`), over `axioval-city`, which
  every city model format shares: city objects with their
  attributes, parents and children, given to `check --model` like an IFC file.
  With `--geometry` a city model is placed beside the IFC model where both
  name one plan system by its EPSG code, applying the map conversion's offset,
  turn and scale, so a building's distance to its neighbours is measured. No
  coordinate is converted between systems; without one map its objects are
  unmeasured with the reason, and where the height systems differ or are
  unstated only plan distances are measured. `--city-lod` picks the level of
  detail, and the result's additive `geometry.placed_sources` records each
  placement. New: `ReferenceSystem`, `MapConversion::heights`,
  `with_height_reference` and `with_source_unit`,
  `EvidenceSession::with_placed_sources`, `ProximityService::bounds_in_plan`,
  `AxiolidGeometry::with_plan_bodies`, `Options::with_city_lod` and
  `GeometryReport::placed_sources`
  ([#192](https://github.com/axioval/engine/issues/192)).
- A map conversion whose scale only converts units, such as 0.001 from a
  model in millimetres to a map in metres, places context zones, the terrain
  and city models; it was refused before
  ([#192](https://github.com/axioval/engine/issues/192)).
- An open [binary interchange format](docs/src/binary.md) for rule packages,
  reports, tables and meshes, lossless for everything the JSON contracts
  carry: deterministic CBOR in their own `serde` form and aligned
  little-endian mesh arrays in one checksummed container, of which a
  report's summary or one mesh is read alone. `check --binary FILE` and
  `compare --binary FILE` write the result (`--binary-meshes` adds the
  meshed bodies), `report`, `decide` and `bcf` read it, `axioval binary`
  lists a file and converts to and from JSON, and `export --profile
  axioval-binary` writes rule packages. New crates `axioval-binary` (also
  `axioval::binary`, feature `binary`) and `axioval-cbor`
  ([#201](https://github.com/axioval/engine/issues/201)).
- `axioval:capability.reach-overlap`: objects whose reaches overlap in plan
  keep a least difference in elevation, such as tower cranes whose jibs
  cross. A reach is the disc of a stated radius about the placement point,
  decided from centres and radii alone; the elevation is stated or the
  body's measured top. An undecided overlap passes only where the difference
  is surely enough. It is composed of two new measured values any expression
  may read: `stated_length`, and the list `reach_overlaps`
  ([#483](https://github.com/axioval/engine/issues/483)).
- `distance` measures a side by the disc of a radius its objects state about
  their placement points: `subject_extent` or `counterpart_extent` `disc`,
  with `subject_radius_property` or `counterpart_radius_property`, against
  bodies, door swings and other discs, in plan. The distance is the centre's
  less the radius, without polygons. A subject stating no radius is a
  `missing value:` finding
  ([#482](https://github.com/axioval/engine/issues/482)).
- `effective-coverage` reads each source's own range with `range_property`,
  in every mode, in place of the one `range`: the broad phase, the measured
  effect and its evidence locator follow it. A source stating none is one
  `missing value:` finding at the source, one whose range is no length is not
  evaluated, and either may cover any element. New:
  `CoverageRequest::with_ranges`, `has_ranges` and `range_of`, and the
  measured list `effective_ranges`. `range` is no longer required, one of
  the two is; a definition that still requires `range` stays valid
  ([#484](https://github.com/axioval/engine/issues/484)).
- `effective-coverage` has the mode `disc`: a source covers the disc of its
  range about its placement point, whatever its body is. New:
  `EffectReach::Disc`, `CoverageRequest::with_centres` and `centre_of`, and
  `ConvexPlanRegion::distance_to`. A plan-area service not knowing the reach
  must refuse it. **Breaking** for code matching `EffectReach` exhaustively
  ([#482](https://github.com/axioval/engine/issues/482)).
- The HTML report shows each finding's evidence locators with their
  exactness, the superseded objects, and on its cover the rulesets with
  their versions and the supplied files with their SHA-256. Its layout is
  reworked for screen and print, with numbered pages.
  `axioval_html::Options` gains `inputs` and `not_run`, **breaking** for
  code building it without `Options::new`
  ([#178](https://github.com/axioval/engine/issues/178)).
- `--html-date` states the date an HTML report shows
  ([#178](https://github.com/axioval/engine/issues/178)).
- `ProximityService::enclosing_boxes`: boxes a body surely lies within,
  measured or not; the default answers a measured body's enclosing box
  ([#507](https://github.com/axioval/engine/issues/507)).
- `thickness;direction=across|along` and `length;axis=along|across` follow
  the body itself, the short and the long axis of its footprint's least-area
  rectangle, whatever its placement states. A rule on a wall's thickness
  should state `across`
  ([#522](https://github.com/axioval/engine/issues/522)).
- `ContactEvidence::try_bounded`, with `whole_area_bounds`,
  `contact_area_bounds` and `nearest_distance_bounds`: a contact known within
  intervals. The existing accessors state its sure side: the least contact,
  the most face, the most distance
  ([#523](https://github.com/axioval/engine/issues/523)).
- `FacadeFace::with_undecided_by` and `undecided_by` name the unmeasured
  objects that leave open whether a face looks outside
  ([#507](https://github.com/axioval/engine/issues/507)).
- Levels in decibels: `dB` is a unit symbol of a dimension of its own
  (`QuantityDimension::Level`, `level` on the wire), compared, taken by
  `min` and `max` and looked up, and refused beside a plain number or
  another quantity, in a compound unit, and wherever it would be added,
  scaled or averaged. The IFC adapter reads `IfcSoundPressureLevelMeasure`
  and `IfcSoundPowerLevelMeasure` as such levels and refuses an assigned
  unit that is no decibel, naming it. **Breaking** for code matching
  `QuantityDimension` exhaustively or building a `UnitSymbol` (new field
  `level`); no value written before reads differently
  ([#498](https://github.com/axioval/engine/issues/498)).
- A quantity literal, a table cell and a catalogue column may be stated in
  `°C` (`degC` in ASCII), read in kelvin with the offset, so `18 °C`
  compares with a temperature however a model states it. In a compound
  unit, a power or `inUnit`, and where a difference may be meant (`5 °C`
  beside `T₁ − T₂`, added or scaled), it is refused naming `K`. A model's
  degrees Celsius read as the double their kelvins are written as.
  **Breaking** for code matching `TypeErrorKind` exhaustively (new variant
  `Undefined`) or building a `UnitSymbol` (new field `offset`)
  ([#499](https://github.com/axioval/engine/issues/499)).
- `lx` and `lm` are unit symbols, so a rule states an illuminance limit as
  `300 lx` or `300 lm/m²`, and `inUnit` restates one in `lx`. The steradian
  counts as 1, so an illuminance and a luminance stay one dimension
  ([#500](https://github.com/axioval/engine/issues/500)).
- The catalogue (1.9.0) states the one-of parameter groups of measured
  values and member lists as `oneOf`, such as `[["direction"], ["face"]]`
  of `thickness`, and `validate` refuses a request that states none or
  several of the alternatives, naming them. Before, only the `zone_*` and
  `*_within` values were refused; `thickness`, `extent`, `storey_end`,
  `effective_capacity`, `effective_unread`, `shelf_length`,
  `shelf_clear_height`, `door_clear_width`, `door_clear_height`,
  `light_area`, `light_size`, `light_step` and `guard_surfaces`, and eight
  member lists, validated and were then not evaluated on every object.
  **Breaking** for rule sets: one asking for such a value without any of its
  alternatives, `door_clear_height` without `stated` or `overall`, say, is
  refused when it is compiled; before, it was accepted and judged nothing.
  **Breaking** for code matching `MeasuredError` exhaustively: it has a new
  variant, `MissingOneOf`
  ([#528](https://github.com/axioval/engine/issues/528)).
- `EnvelopeMembershipEvidence::with_undecided`, `undecided` and
  `undecided_membership` carry the objects geometry leaves open, each with
  its cause (`UndecidedMembership`, `EnvelopeUndecidedCause`)
  ([#509](https://github.com/axioval/engine/issues/509)).
- `EnvelopeMembershipRequest::with_spaces`, `spaces` and `elements` state
  which bounding objects are, or may be, spaces and which are elements, and
  `AxiolidEnvelopeMembershipService::with_separating_element` which elements
  close spaces off ([#535](https://github.com/axioval/engine/issues/535)).
- The catalogue (1.10.0) states which parameters of a measured value are
  taken only with another as `needs`, such as `outline_path` with `outline`
  or `roof` with `roof_share`, and `validate` refuses a request stating one
  without the other, naming both. Such requests of `above_terrain`,
  `mean_terrain_height`, the `setback_*` and `light_*` values, `distance`,
  `threshold_step` and `travel_distance` validated and were then not
  evaluated on every object.
- The catalogue (1.10.0) states which objects each measured value and
  member list is defined for as `definedFor`: `any`, `body` or kinds listed
  in the new `objectKinds`, with `definedForWith` where a parameter widens
  it. New in the source-neutral contract: `MeasuredDomain`, `ObjectKind` and
  `TypeHierarchyService::object_kind`, which the IFC adapter answers; its
  default leaves a kind open, so an adapter without it is refused nothing
  its `nature` does not rule out
  ([#501](https://github.com/axioval/engine/issues/501)).
- `accessible-route` takes `surface_step_metres`, the highest step between
  the floors of two route spaces that touch or that a portal joins; a higher
  one is passed only by a stair, ramp or lift, and a finding names both
  floors and the step. **The parameter is optional and additive: without it
  a step of any height joins them, as before**, and the passage's evidence
  states the step (`:step=`). A definition package may leave the parameter
  out; its rules then cannot state it. The measured list `route_verdicts` takes it
  too. New: `WalkabilityRequest::with_surface_step`, `WalkableRise` and
  `VerifiedWalkablePassage::step`
  ([#532](https://github.com/axioval/engine/issues/532)).

### Changed

- `component-visibility` and `exit-separation` no longer run without end on
  ordinary residential models, with the same outcomes. A target's cover is
  searched by the adapter with the kernel's exact arguments, stopping at a
  point no blocker covers instead of cutting around it 50,000 times, and
  each blocker is read once for all targets of one eye. A footprint is
  united and indexed once per check, a pair of exits measured once per rule,
  and a plan distance starts from triangles near each other. 60 walls and 40
  pieces of furniture take 16 s on one thread, where 30 minutes did not do;
  7 finely faceted doors take 0.4 s in place of 27 s. New:
  `SightSurvey` and `SightService::survey_sights`, which defaults to one
  `assess_sight` per target
  ([#515](https://github.com/axioval/engine/issues/515)).
- A subject of `component-visibility` or `exit-separation` whose search
  takes more than 500 million steps is not evaluated as `resource_limit`,
  with the sight or separation budget named, and every other subject is
  still judged. Steps are counted, never timed, and count alike whatever
  was kept, so reports stay the same on any machine and with any number of
  threads. New: `SightError::OverBudget`, `ProximityError::OverBudget` and
  `ProximityService::measure_distance_within`, whose default counts one
  step. **Breaking** for code matching either error exhaustively
  ([#515](https://github.com/axioval/engine/issues/515)).
- A definition may declare a parameter required that its capability leaves
  optional; its rules must then state it. It was refused, so a capability
  making a parameter optional broke every package that declared it
  ([#486](https://github.com/axioval/engine/issues/486)).
- The HTML report no longer reads the clock: without `--html-date` or
  `SOURCE_DATE_EPOCH` it shows no date, so the same inputs write the same
  bytes ([#178](https://github.com/axioval/engine/issues/178)).
- **Breaking:** `EnvelopeMembershipError` has a new variant, `Unbounded`,
  naming the object nothing bounds, and is no longer `Copy`
  ([#509](https://github.com/axioval/engine/issues/509)).
- A measured value read on an object it is not defined for is not evaluated,
  naming the value, the object's kind and the kinds it is defined for.
  `clear_height` and `space_height` answered a wall's, a door's or a
  flight's own height, `level_index` a wall's place among the walls,
  `level_height` none and `unallocated_share` zero for what is no storey,
  and the other space values any body's they were asked for, so rules passed
  or failed such objects on a number that is not the value's. A rule selecting objects
  of several kinds may now end not evaluated where it passed or failed;
  select the kinds the value is defined for. `door-swing` on what is no door
  or window, `stair-geometry` on what is no stair and `ramp-geometry` on what
  is no ramp stay not evaluated, for the new reason
  ([#501](https://github.com/axioval/engine/issues/501)).
- A disc is searched on free floors of up to 200,000 corners, up from
  100,000, and the search's cost estimate no longer takes time growing with
  the square of a toothed wall's corners: a floor of 100,000 corners with
  deep teeth is refused in 1.7 s where it took 48 s
  ([#455](https://github.com/axioval/engine/issues/455)).
- Certified distances are the kernel's own interval widened by the bodies'
  perturbation alone. `axiolid-measure` 0.3.15 covers the rounding of its
  witness points, so the adapter's margin of 16 ulps of their coordinates,
  about 2e-8 m at georeferenced coordinates, is gone
  ([#479](https://github.com/axioval/engine/issues/479)).
- **`stair-geometry` and the flight measured values count the last riser up to
  the floor a flight leads to**, where its body ends on its last tread. The
  slab surface or space floor beyond that tread's back edge, else the storey's
  elevation, is read as the floor a stair in parts starts from: a step above,
  it is one more riser in the riser bounds, their tolerance, the count,
  `maximum_rise`, `flight_rise` and `stair_rise`, and the landing and handrail
  extension at the top are placed at it. So a rule may now find a last step
  higher than the others, one riser more, or a higher rise, where it passed
  before. Where the floor cannot be told (several disagree, one was not
  measured, or none lies there in a model with slabs or spaces), what that
  riser decides is not evaluated and says why; measured misses stay findings.
  In a model without any slab or space the last tread stays the top step, and
  the evidence says `last-riser-to=no-floor-modelled`. No outcome of the public
  parity cases changes. A tolerance over measured numbers (`Spread`) now finds
  what the known ones already miss when another is not known.
  `TreadFlight` gains `arrival`, `open_end`, `arrives_at` and `rise_is_exact`,
  `AxiolidWalkingSurfaceService` `with_stair` and `with_storey`, and the lists
  `flights` and `stairs` the fields `ended` and `open_end`. A check of any
  stair now meshes the model's slabs, spaces and stairs
  ([#533](https://github.com/axioval/engine/issues/533)).
- **Raised `openbim-ifc` to 0.42, `ifc-geometry` to 0.34.1 and the
  `ifc-*` crates they require** (`ifc-model` 0.4.8, `ifc-step` 0.6.5,
  `ifc-schema` 0.3.7, `ifc-properties` 0.10.7, `ifc-georef` 0.8.3,
  `ifc-material` 0.6.4, `ifc-style` 0.7.0), so the build links one
  `ifc-style` ([#485](https://github.com/axioval/engine/issues/485)).
  `ifc-geometry` 0.34 describes a swept solid that a mapping scales or
  mirrors instead of refusing it
  ([openbimrs/ifc#640](https://github.com/openbimrs/ifc/issues/640)); the
  adapter still refuses such a body for every `axioval:body` name, never
  answering `Kind = extrusion` without its profile and placement. A swept
  disk with a non-positive radius, a bore as wide as its radius, a half-open
  range or a non-positive fillet
  ([openbimrs/ifc#661](https://github.com/openbimrs/ifc/issues/661)) is
  refused with the disk named. `ifc-style` 0.7 names a colour the materials
  of a layer, profile or constituent set agree on `MaterialSet`; a kept
  mesh's colour carries no source, so it reads as before. The door-items
  derivation key names `ifc-geometry` 0.34.1.
- With `axiolid-mesh-compile` 0.3.50, a curved operand that a plane face cuts
  obliquely is meshed more finely, so the cut stays within the chord budget:
  such a body has more triangles (axiolid/kernel#380).
- With `axiolid-mesh-compile` 0.3.47, a boolean whose mesh has more shells
  than its exact result is unmeasured by that name, where it was bounded
  without checking them, and a section run along a curve whose frame is read
  by quadrature is measured once a fold is excluded exactly: a deck beside
  the mitre of an offset by distances along an ellipse is now measured.
- The plan overlay is `axiolid-overlay` 0.4 (with `axiolid-route` 0.4 and
  `axiolid-construct` 0.4): a region refuses rings that cross, naming the
  refusal `HoleOutsideOuter`, `HolesOverlap` or `PolygonsOverlap`, and a
  report names them like the other overlay errors (#480).

### Fixed

- A check that finds nothing ends with status 0 when `--bcf` or `--icdd` is
  asked for, where the BCF writer refused an archive without topics and the
  command ended with status 1. It writes a valid archive without topics, over an
  earlier one of that name, and `--decisions-from` reads one as deciding
  nothing. A writable output file in a folder that takes no new file, such as
  one mounted into a container on its own, is overwritten in place
  ([#582](https://github.com/axioval/engine/issues/582)).
- `check` and `compare` write every output that can be written, the JSON
  result first. A BCF archive that was refused, or a target in a missing
  folder, lost all the others and with them the result of the whole check. Each
  output that is not written is named on stderr with its reason, and the
  command ends with status 1 whatever was found, as before. Every file is
  written beside its target and put in its place, so none is left half-written
  ([#581](https://github.com/axioval/engine/issues/581)).
- Two findings of one report no longer share an identity where their objects
  share a `GlobalId`: a `unique-value` rule across models on the `GlobalId` of
  a building both hold gave its two findings one id, a decision on one applied
  to the other, and `--bcf` refused the archive. Only identities that repeated
  change, those of findings and of not-evaluated outcomes; a decision on such
  a pair has to be made again
  ([#580](https://github.com/axioval/engine/issues/580)).
- `stair-geometry` tells a floor raised over a slab from the slab, and from the
  floor of the space they are in: a stair starts from the raised floor its body
  stands on, and a flight leads to the one that a riser as high as its own
  climbs to with the others hidden under it. Both were left open as more than
  one floor ([#574](https://github.com/axioval/engine/issues/574)).
- A plan footprint is united from half the faces of each closed piece of a
  body, those looking up or those looking down, which cover the same on their
  own; a piece with an open edge keeps them all. The overlay of a finely
  triangulated body no longer runs out of its memory budget for its own
  footprint or its overlap with another
  ([#573](https://github.com/axioval/engine/issues/573)).
- A layer whose doorway is already cut a fraction of a millimetre off the
  opening its wall states is measured where that opening cannot be subtracted
  from it: every point the two may share is shown to lie within a stated
  distance both of the outside and of material that stays, which is the
  layer's deviation, at most 1 mm. A sheet of overlap inside a layer, a needle
  or a fin taken whole stays unmeasured
  ([#575](https://github.com/axioval/engine/issues/575)).
- `slab-contact` says that the rounding of the bodies' coordinates leaves a
  share near its minimum open, with the share's bounds, where it named a
  counterpart selection undecided for 0 objects and printed the share and the
  minimum alike ([#568](https://github.com/axioval/engine/issues/568)).
- **Breaking:** the contact of `slab-contact`, `contact_area` and
  `contact_share` is the plan area where the two facing sides lie within
  `maximum_gap_metres` of each other vertically and reach at most
  `maximum_intersection_metres` into each other. A counterpart coming that near
  anywhere counted with all it covers in plan: a slab touching along one edge
  or resting on one step was wholly in contact, and the intersection was not
  read. A spot over two counterparts counts once, and a beam in a pocket of a
  wall lies on the wall. Bodies with triangles without area, whose contact was
  unavailable, are measured, and finely triangulated ones in a second instead
  of minutes ([#567](https://github.com/axioval/engine/issues/567)).
- **Breaking:** `slab-contact` and `contact_share` divide the contact by the
  subject's area in plan, that of its upper or lower side, instead of its whole
  surface with top, bottom and edges. A solid slab wholly on its supports has a
  share of 1, where 0.46 was the most one of 5 x 5 x 0.2 m could reach and a
  minimum of 0.5 found every slab. A minimum lowered to fit the old share has
  to be raised, or it passes slabs hardly supported; a finding's graded
  severity changes with the share. An upright sheet, which has no such side, is
  not evaluated. A host's own `ContactService` states that area as the whole
  ([#565](https://github.com/axioval/engine/issues/565)).
- Measured shares and angles state how far the rounding of the coordinates
  behind them may move them, and expressions carry it through arithmetic. With
  coordinates written to nine decimals, a face drawn exactly at a fall of
  2 %, a panel 30 mm thick covered by exactly half, a footprint's bearing, a
  quotient such as `rise / length` and the volume ratio of `containment`
  (compared without any rounding) were findings at their limit. The value
  reported is the same, and one beyond its limit by more than the rounding is
  a finding as before. `property-predicate` and selectors allow it too.
  **Breaking** for code measuring or reading values: `Measurement` has the new
  variant `Within`, `MeasuredRead::Value` a third field, `Property` the field
  `rounding` (left out of JSON where none is stated), and `Value::from_read`
  takes it
  ([#561](https://github.com/axioval/engine/issues/561)).
- What the items of one body share with one another is measured once for all
  the bodies it is paired with, not again for each: a clash rule over bodies
  of many overlapping items spent most of its time there. A body's own volume,
  and a mesh the volume kernel refuses, are read once too, and a point of a
  body shared by several of its triangles is tried once for the depth it
  reaches into another. What each item shares with a body of one solid gives
  both the volume shared and the volume outside. No outcome changes.
- The free floor named beside a failed placement reads its obstacles united
  from the scene that was searched, where it united them again. No outcome
  changes.
- A slope, an angle or a ratio carries the rounding of the lengths it was
  computed from instead of a share of its value. With coordinates written to
  nine decimals, `ramp-geometry` reported runs drawn exactly at a
  `slope_limits` row and equal runs under `slope_tolerance: 0`, and
  `stair-geometry` straight treads and winders exactly at their limit; it now
  allows a step length the rounding of three lengths and a spread that of
  two. `area-ratio` carries the rounding of the areas it measures, and
  `plan-area` and `shelf-capacity` judge an area and a length as what they
  are, not as a plain number. A run or nosing of a few millimetres near a
  limit is not evaluated. The `steps` list states `winder_rounding`.
  **Breaking** for code building templates: `Every::zero` is a truth, and
  `Allowance` has the new variant `Rounding`, and
  `Derived::Ratio` names in `stated` what the source states
  ([#560](https://github.com/axioval/engine/issues/560)).
- A measured value defined for some kinds of objects asks the source what a
  kind is once, not again for every object: `door-swing` over 400 walls takes
  about half the instructions
  ([#365](https://github.com/axioval/engine/issues/365)).
- `stair-geometry` and `horizontal-guard` count the rounding of measured
  values once. A winder angle meets its limit within `1e-8` of itself: a
  maximum allowed 1e-9 rad more, a minimum only that. The gaps, widths and
  climbing distances by which `horizontal-guard` picks what guards an edge
  meet their bounds within its micrometre and the 2 nm of a measured length,
  as the heights it judges do
  ([#557](https://github.com/axioval/engine/issues/557)).
- A wall far away but in line with a side of a space no longer counts as
  covering it, so a gap in a space's boundary that passed is now found. A wall
  flush with a side covers it however the building is turned: rounding could
  leave it uncovered before. Which bodies an unallocated floor region names
  follows the same measurement
  ([#559](https://github.com/axioval/engine/issues/559)).
- `opening-zone` counts the rounding of placed coordinates once: a distance
  meets a bound within the 2 nm of every measured length, not within a
  nanometre more. An opening surely 2.09 nm short of a required distance is a
  finding, which was not evaluated
  ([#556](https://github.com/axioval/engine/issues/556)).
- The surface distance between two exactly meshed bodies is taken between the
  meshes where that between their exact boundaries comes back wider: a wall
  moved by less than a micrometre was known to lie only within 0.16 m of its
  other revision, which left `geometry: mesh` undetermined
  ([#554](https://github.com/axioval/engine/issues/554)).
- `model-comparison` and `compare_sessions` compare measured values by their
  bounds. A value known only within bounds has changed only where the bounds
  lie apart: overlapping ones were reported as a change, and equal ones passed
  as unchanged. Now the property is not compared, naming both, unless the
  certified surface distance shows the two bodies to be the same. Exact
  values within the rounding of their coordinates are no change, so a
  re-export differing in the last digits reports none. The length tolerance
  (`length_tolerance`, `--length-tolerance`, the new
  `ComparisonRequest::with_measured_tolerance`) applies to measured values
  too: a body whose certified surface distance is within it keeps its own
  measures, and a distance or clearance is unchanged within twice it
  ([#554](https://github.com/axioval/engine/issues/554)).
- `light-well` cites a gap between two spaces as exact evidence only where
  every space of the well is measured exactly: that no other space lies
  between them rests on them all. A well as high as a row of `requirements`
  reaches, but for the last digits of its elevations, takes that row instead
  of the next. The reference its template is held to judges gaps and widths
  within that rounding too, which made its generated test fail now and then
  ([#553](https://github.com/axioval/engine/issues/553)).
- `component-visibility` finds a target hidden by several blockers together,
  such as two walls standing end to end; it was left undecided. A finding
  names the first three blockers (`1 hidden by …`). A target in view only by a strip no spread point hits is seen by
  the middle of what the blockers leave. The same holds for the sight
  distance along an alignment. An eye known only within a bound still needs
  one blocker face or solid for every part of the target
  ([#555](https://github.com/axioval/engine/issues/555)).
- `unique-value` no longer reads a value known only within bounds by its text:
  two objects both measured to 2.9 to 3.1 m were duplicates, and overlapping
  bounds distinct. Bounds lying apart are distinct; else the objects are not
  evaluated, naming each other. Values measured exactly repeat within the
  rounding of their coordinates. The same holds where `consistent-value` and
  `relative-count` group by such a value, where a clash is excluded by a value
  two systems share (equal bounds hid the clash), and in what the copies of a
  duplicate differ in. **Breaking** for code building `Unique`,
  `ProportionGroups` or `ConsistentMessages`, which have the new messages
  `overlaps` and `open_key`, and for `Decision::Consistent`, whose
  `consistent` is boxed
  ([#551](https://github.com/axioval/engine/issues/551)).
- `accessible-route` judges each passage once per rule and compares each
  door's reach once, with the same outcomes: 120 spaces take 7 s, where they
  took 230 s. The proofs of a rule's walks take at most 4 billion steps,
  counted and never timed; past them a destination neither proven reachable
  nor cut off is not evaluated, with the budget named: `resource_limit` where
  only untried walks keep a route from being proven. New:
  `VerifiedWalkablePassage::with_untried_walk`, `is_untried` and
  `WalkabilitySnapshot::awaits_untried_walks`
  ([#552](https://github.com/axioval/engine/issues/552)).
- `property-predicate` judges a value known only within bounds, such as an
  area measured on a tessellated body: it passes or is a finding where the
  whole interval lies on one side of the target, and is not evaluated where it
  straddles it. Every such value was a finding, 2.4 to 2.5 m² for "at least
  1 m²" too. `consistent-value` without a tolerance reported overlapping
  intervals as differing and passed equal ones; they are not evaluated now,
  and values lying apart are findings as before. `property-comparison` compares
  and sums plain numbers known within bounds, and `keyed-limit`'s `property`
  quantity takes them, which left objects not evaluated. **Breaking** for code
  building `ConsistentMessages`: it has a new message, `overlaps`
  ([#547](https://github.com/axioval/engine/issues/547)).
- Turned bodies whose faces lie in one plane, such as two walls in line with a
  gap between them, are as far apart as the gap. The kernel's triangle
  distance could take such faces for crossing and measure 0 m, a false finding
  for a minimum distance, a clearance or a contact. Since axiolid-measure
  0.3.16 a zero counts only where the triangles meet by exact orientation
  signs ([axiolid/kernel#517](https://github.com/axiolid/kernel/issues/517)).
- Bodies and measurements depend less on how a model is turned and where it
  stands: a hole tangent to a flange or a door flush with its wall is cut in
  the body's own frame (axiolid-mesh-compile 0.3.54, axiolid/kernel#458,
  axiolid/kernel#504), and curved bodies' overlap in plan is decided at site
  coordinates as at the origin (axiolid-measure 0.3.16, axiolid/kernel#440).
  Meshes cut by turned openings differ in their last bits.
- `space-distance` with `measure: walking`, `escape-route`, walked `distance`
  values and `component-visibility` start from a centre known only within a
  rounding bound, where they left the object open as "known only within 0 m":
  the walk is bounded, and a target in view or hidden, for every position the
  centre may have, and refused where the surroundings are not proven free.
  Bounds in messages keep two digits however small they are. New:
  `MetricPoint::within`, `MetricRoutingService::bounds_points`,
  `SightRequest::with_eye_within`, `SightSurvey::with_eye_within` and
  `SightService::bounds_eyes`; a service that does not declare the two is
  asked about exact points only
  ([#544](https://github.com/axioval/engine/issues/544)).
- `space-distance` with `measure: walking` and `escape-route` no longer
  measure a level's free floor, its erosion for the body and a map of the
  destinations again for every space, with the same outcomes: 24 spaces walk
  in 14 s, where 10 minutes did not do, and the escape routes of 120 spaces
  take 17 s in place of 108 s. The least distance between finely faceted
  bodies starts from triangles near each other. One walking query takes at
  most 4 billion steps, counted and never timed; a space past them is not
  evaluated as `resource_limit`, with the budget named. New:
  `MetricRoutingError::OverBudget`, **breaking** for code matching the error
  exhaustively ([#546](https://github.com/axioval/engine/issues/546)).
- No capability compares a measured value with a stated limit by its last
  digits any more. `distance`, with its measured value and counts, found walls
  exactly at a minimum, maximum or reach, left them open or missed them in a
  count, by where they stood; so could the widths and lengths of
  `accessible-route`, `escape-route` and `local-circulation`, the reaches of
  `parking-bay`, `effective-coverage`, `component-visibility`, `wall-spacing`,
  `corridor-end-openings` and the stairs' neighbours, the area rows of
  `table-allocation`, the spread of `consistent-value`, the tolerances of
  `coordinate-consistency` and of comparing revisions. An occupant load, or
  `ceil` and `floor` in an expression, no longer counts one more for an area a
  rounding past a whole number. A search for neighbours within a limit reaches
  4 nm past it. `scripts/architecture.py` refuses a new bare comparison
  ([#369](https://github.com/axioval/engine/issues/369)).
- `clash` and `clash-matrix` pass a pair only where no shared point is shown to
  lie deeper than the tolerance. The depth was that of the points tried, and a
  pair passed where none of them hit the deep spot: 128 of 1,815 invented pairs
  a little too deep. Such a pair is a clash now, and one whose depth lies
  between what is witnessed and what is bounded is not evaluated and names both
  ends. **Breaking** for other proximity services: without
  `ProximityEvidence::with_penetration_bound` every pair that is not surely apart
  stays open. New: `ProximityRequest::with_penetration_limit`,
  `penetration_limit`, `ProximityEvidence::penetration_upper_metres`
  ([#572](https://github.com/axioval/engine/issues/572)).
- A door's clear width stated in millimetres passes a body of the same width: a
  width that lost its last digit when scaled to metres was too narrow for the
  walkability and routing services
  ([#369](https://github.com/axioval/engine/issues/369)).
- `clash` and `clash-matrix` rest no verdict on the last digits of a measure:
  two bodies drawn to overlap by exactly `penetration_tolerance_metres`, or to
  stand apart by exactly `clearance_metres`, were a finding or none by where
  they stood. The other tolerances, the severity grades and the tolerance cases
  are judged alike, within the rounding every measured value has. A pair up to
  2 nm beyond a tolerance is no longer a finding
  ([#369](https://github.com/axioval/engine/issues/369)).
- `distance`, its measured value and the counts within a reach leave out an
  unmeasured counterpart whose certified box lies beyond the reach: one wall
  that could not be cut left every column of a model not evaluated. Within
  reach, or without a box, it keeps the outcome open as before, also as the
  nearest that a maximum asks for. A whole that could not be composed is
  enclosed in its parts' bodies, so the free-floor search judges beside it.
  New: `AxiolidGeometry::parts_enclosure`
  ([#569](https://github.com/axioval/engine/issues/569)).
- `space-validation` and `intersection_count` tell an overlap from contact
  beside a body known only within a deviation: a wall flush with a space, its
  faces warped by nanometres or its curves meshed within 1 mm, left every such
  space not evaluated. The shared height, area and depth are bounded for every
  true shape within the deviation, and only what lies that near the tolerance
  stays open. New: `SpaceOverlap::with_height_bounds`, `height_bounds`,
  `with_clearance` and `clearance_bounds`
  ([#564](https://github.com/axioval/engine/issues/564)).
- An overlap no higher than `tolerance_metres` at a space's floor or ceiling is
  contact also where one body's plan holds the other's: a slab reaching a
  rounding into the space above it was a `contained_body` finding at any
  height. A body as thin that hangs clear of both is no contact, and one
  crossing into the space there is now a finding. This changes findings of
  `space-validation` and `intersection_count` on exact bodies too. A space
  service states how far an overlap stays clear of floor and ceiling; without
  that a thin one is undecided, **breaking** for other services
  ([#564](https://github.com/axioval/engine/issues/564)).
- A space or placement refused because a shape is not exact names the objects,
  what is open and how loosely they are known: `whether … and … overlap or
  only touch is open: … is known within 2.00 mm`. A footprint the overlay
  refuses is told in words, and a space boundary stated narrower than the
  1 mm it is meshed within as such. `SpaceError::Approximate` and
  `FreeSpaceError::ApproximatePlacement` are new, **breaking** for code
  matching these errors exhaustively
  ([#563](https://github.com/axioval/engine/issues/563)).
- A layer part beside an opening of the wall it belongs to is measured where
  its faces are warped by the rounding of their corners, by nanometres to
  micrometres: whether the opening cuts it was undecided, which left the part
  and the wall unmeasured. The part's mesh now decides it within that
  deviation, and where it cannot, the opening is subtracted. An opening or a
  part of several solids is subtracted solid by solid, which was refused
  ([#562](https://github.com/axioval/engine/issues/562)).
- `clash`, `distance` and every other rule measuring proximity name the object
  they cannot measure and why: `its openings remove its whole body: …`, `the
  model states no body for …`, the mesh compiler's refusal. They said only
  that the measurement was unavailable for the requested object.
  `ProximityError` and `FaceDistanceError` gain `Unmeasured`, which carries
  the cause, and are no longer `Copy`, **breaking** for code matching them
  exhaustively or copying them
  ([#558](https://github.com/axioval/engine/issues/558)).
- The mesh of a planar boolean, such as a wall less its openings, is proven to
  be the boolean before it counts as exact. Nothing checked it, so material
  left in a cut or a missing part was measured as exact. A mesh that is not
  proven is declared within the mesh compiler's own report or refused by
  name. A skin up to a nanometre thick that an opening leaves across a doorway
  by starting that much inside the wall's face is taken out, and a layer of
  which only such a skin is left counts as removed by its openings
  ([#548](https://github.com/axioval/engine/issues/548)).
- A mesh is measured only where the compiler certifies its deviation both
  ways, not just that the body lies near the mesh. A disk swept along an
  ellipse, a B-spline or an elevated or banked curve, and one mitred beside
  an arc, are certified one way and are now unmeasured by that name, within
  the box of their mesh. A surface model's planar face whose lobes' areas
  cancel, which the mesh lacks, no longer passes unnoticed; the body is
  unmeasured too. A cut element with a warped face is also measured where the
  exact compiler settled its boolean. Booleans with a round result, a round
  window or a beam's hole, are certified both ways, those with an elliptical or
  B-spline face (an elliptical window, a slab's oblique round shaft) one way
  and unmeasured. A mesh that keeps material in a round cut, such as skins
  across a niche flush with a curved wall's face, is declared within it.
  Moves to axiolid-mesh-compile 0.3.53, axiolid-construct 0.4.1 and
  axiolid-overlay 0.4.3
  ([#413](https://github.com/axioval/engine/issues/413)).
- `check --geometry` no longer runs every rule twice for a distance to a
  tessellated body without an exact boundary (a body of a city model, a door
  with a swept handle): that it has none is known without the bodies the
  check left out. `--timings` ends with how often the rules were run. New:
  `AxiolidGeometry::with_exact_bodies_settled`
  ([#545](https://github.com/axioval/engine/issues/545)).
- `component-visibility` no longer takes a target as hidden by a convex
  blocker standing behind it: the kernel's `line_of_sight` counts a target
  past the plane of any one visible face of a box as behind the box, which
  showed where all but a sliver of the target was hidden before it. It is
  now undecided there
  ([#515](https://github.com/axioval/engine/issues/515)).
- The JSON contracts read every double back bit for bit in any host. That
  hung on another crate turning on `serde_json`'s `float_roundtrip`: a host
  using `axioval-ir` without the geometry kernel read some values one step
  off ([#201](https://github.com/axioval/engine/issues/201)).
- `axioval:derived.contained-in-space` and
  `axioval:derived.overlapping-group-space` decide elements and spaces that are
  tessellations, or whose corners rounded, within what they are known by. Only
  a point that near a space's surface, an offset or a covered share that near
  its limit, or two spaces that may be equally near or large refuse, naming
  the space and the bound
  ([#541](https://github.com/axioval/engine/issues/541)).
- `effective-coverage` and the `effect_*` values measure rooms, blockers,
  connections and sources whose corners rounded, that lie far from the origin
  or are tessellations, within bounds, instead of refusing the room or leaving
  the source unmeasured. A room surely reached whole has a share of 1 whatever
  its area is known within (`CoverageEvidence::with_most_uncovered` and
  `least_share`). Travel spends its budget on the widest open cells first:
  the bounds of a room turned against the axes were metres apart
  ([#541](https://github.com/axioval/engine/issues/541)).
- Recesses, plan sections and corridor ends are measured for footprints whose
  corners rounded, for bodies far from the origin and for tessellations, as
  intervals within what they are known by. Only what that leaves open refuses
  or stays undecided: whether a pier parts two recesses, whether two
  tessellated spaces share a section, whether an edge is a chord of a curved
  end wall. A pocket no deeper than a tessellation is known by is an
  uncertain member of `recesses`
  ([#541](https://github.com/axioval/engine/issues/541)).
- A minimum distance in space is not kept by a solid inside another: a pipe
  in the middle of a wall is 0 m from it, as in plan, and the finding says
  that it lies inside. It passed when enough wall surrounded it. A largest
  distance is kept there. A body in a space or an opening keeps its distance
  to the surface; where the source does not say what the objects are, or
  whether one lies inside the other could not be told (an open surface, a
  tessellation within its deviation), only what holds either way is decided.
  The measured values `distance`, `count_within` and the values within a
  radius, `space-distance`'s `closest`, an opening's supports and joined
  handrails read it alike. **Breaking** for proximity services:
  `ProjectedDistanceEvidence` in space is undecided about an enclosing body
  (`Enclosure::UNSTATED`) until `with_enclosure` states it
  ([#542](https://github.com/axioval/engine/issues/542)).
- A body of several items is inside another by each of its items, not by the
  first vertex of its mesh: a clash with a body of which only one item lies in
  the other, clear of its surface, was missed or not evaluated, and is an
  intersection now. **Breaking** for code matching `BodyContainment`
  exhaustively (new variants `SubjectPartInsideCounterpart` and
  `CounterpartPartInsideSubject`)
  ([#542](https://github.com/axioval/engine/issues/542)).
- `axioval:derived.adjacent-space` decides openings and spaces that are
  tessellations within their deviations, instead of refusing every one of
  them: only an opening at the end of a space's face, two spaces beginning
  together, or a reach ending at a face stays undecided. So `area-ratio` with
  `light-area`, sill heights and thresholds run on models whose spaces are
  meshes, without stated boundaries. An opening whose corners rounded has a
  direction through it
  ([#506](https://github.com/axioval/engine/issues/506)).
- A footprint, contact or extent that cannot be measured names its cause: the
  object without a measured body and why, the overlay's refusal, the curved
  body whose contact is unknown. An object without any representation reads
  `the model states no body for …`. `ContactError` gains `Unmeasured` and
  `Approximate`, which carry the cause, and is no longer `Copy`, **breaking**
  for code matching it exhaustively or copying it
  ([#510](https://github.com/axioval/engine/issues/510)).
- `contact_gap`, `contact_area`, `contact_share` and `slab-contact` measure
  faces whose corners rounded by nanometres, as intervals within that
  rounding, and count ends that near as level
  ([#510](https://github.com/axioval/engine/issues/510)).
- `centre_line_distance` and `centre-line-distance` read only the walls whose
  plan box can reach the object, and need no wall's united footprint: one
  that cannot be measured far off no longer leaves every space open
  ([#510](https://github.com/axioval/engine/issues/510)).
- `axioval:derived.intersects` decides products measured through their parts
  that only touch: layered walls standing on one another or meeting end to
  end share no volume. Each pair of parts decides as two single products
  would, and two bodies reaching into one another by no more than the
  rounding of their coordinates touch
  ([#518](https://github.com/axioval/engine/issues/518)).
- `area`, `plan_area`, `perimeter`, a plan overlap and a zone's area are
  measured for bodies whose corners rounded by nanometres, whose footprint
  the plan overlay refused: as intervals holding the value meant, also where
  the coordinates as written had one. `thickness` across a straight wall is
  measured between its two long faces: a mitred end no longer makes it reach
  down to zero, while a niche, a step or a taper still counts
  ([#540](https://github.com/axioval/engine/issues/540)).
- No verdict rests on the last digits a turned or moved body leaves in a
  measured value. A wall exactly 2.5 m high under `at most 2.5 m`, or a slab
  of exactly the least area, was a finding or not evaluated depending on
  where it stood (three in four of 96 boxes for `plan_area equals`). Measured
  values within the rounding of placed coordinates of a limit, or of each
  other, are now equal to it: 2 nm for a length, a tenth of a square
  millimetre for 1 m². They meet *at most* and *at least* and pass neither
  strict comparison, so a rule asking for `more than` a limit no longer
  passes a value beyond it by less than that. Stated values compare exactly
  as before. The contract of exact evidence now states this rounding
  (`comparison::SURFACE_ROUNDING`). New: `Tolerance::measured` and
  `and_measured`, `Unit::of_measured` and `is_measured`, `Value::measured`
  and `from_read`, `expression::from_geometry`
  ([#369](https://github.com/axioval/engine/issues/369)).
- A wall, slab or any other body stated as an `IfcPolygonalFaceSet` with a
  face warped off its plane by less than 1 mm was measured as exact although
  another reading of that face differs by up to the warp. It is declared
  within the width its corners span, with openings too, so its values are
  intervals holding every reading, and a limit inside one is not evaluated.
  A warp that rounding the corners to single precision explains, at most a
  micrometre, leaves the body exact. New: `coordinate_rounding` and
  `MOST_ROUNDING` in `axioval_axiolid::walking_surface`
  ([#537](https://github.com/axioval/engine/issues/537)).
- `on_envelope` and `external-wall-validation` no longer call outer walls off
  the envelope around spaces that stop at the walls' inner faces. Beside such
  a space an object is not evaluated, naming the space, whether it covers
  none of the region or reaches an outline that is no wall's outer face.
  Around spaces drawn to the outer faces every answer stays
  ([#535](https://github.com/axioval/engine/issues/535)).
- The HTML report of a check that left an IDS specification out (exit
  status 4) no longer says `Passed`: it reads `Incomplete` and lists the
  specification with its reasons. A failed run's status line counts the
  outcomes not evaluated beside its findings
  ([#178](https://github.com/axioval/engine/issues/178)).
- `opening_area`, `opening_count`, `opening_section_area` and
  `middle_face_area`, and with them `opening-area` and `empty-host`, measure
  a host made of several straight extrusions: the layer parts of a wall with
  no body of its own, or a body of several items. They were not evaluated
  ("the host has no body", "the host's body has 3 items"). The items are read
  as one plate, its middle plane halfway through their combined thickness,
  and an opening voiding the whole counts once. Items turned against one
  another, a gap between layers, an opening some layer does not hold whole,
  and for the face's area layers that end apart are refused by name. So is a
  part voided by an opening of its own that no opening of the whole takes in,
  which would otherwise read as no opening
  ([#538](https://github.com/axioval/engine/issues/538)). The IFC
  adapter states the items of such a wall's parts as `axioval:body.Parts.`
  facts ([#508](https://github.com/axioval/engine/issues/508)).
- Around building elements as `bounding`, `on_envelope` and
  `external-wall-validation` no longer call outer walls off the envelope for
  being among them or for standing under eaves, nor an inner wall on it for a
  hole in the region. Elements alone leave every bounding and separating
  element not evaluated, saying what to select; beside spaces they decide
  only what the spaces leave open. What the model declares of a bounding
  element is read, so a model whose walls bound the envelope is no longer
  said to declare none
  ([#539](https://github.com/axioval/engine/issues/539)).
- Envelope membership (`on_envelope`, `envelope_size`,
  `external-wall-validation`) is derived per object: a curved or unmeasured
  body, a footprint that cannot be computed or the overlay budget leaves
  open only the objects it reaches in plan, each naming the body and the
  cause. One such body left the whole building open. A bounding object
  without a body or a certified bound still refuses the derivation, now by
  name. No overlay is built of an object's own footprint any more, so a
  five-storey building with gratings that took three minutes takes a second.
  `on_envelope` of an object whose body could not be measured is not
  evaluated; it read as 0
  ([#509](https://github.com/axioval/engine/issues/509)).
- A body with a warped face beside a planar cut whose mesh the compiler
  measures away from the cut's exact result is declared within that
  distance too, not within the warp alone
  ([#413](https://github.com/axioval/engine/issues/413)).
- An element with an opening and a faceted face warped by a small width is
  measured instead of left unmeshed. Its body is declared within the mesh
  compiler's two-sided distance from its mesh to the exact boolean plus how
  far any other surface spanning the warped face's outline may move the
  result, about twice the warp and a micrometre at least. Where that is not
  bounded (an opening ending in the warped face may or may not leave a skin
  there) the body stays unmeasured, naming the place and printing the width
  as `10.0 nm` rather than `0.000 m`; its `extent_x`, `extent_y`,
  `extent_z`, `bottom` and `top` are still given where corners no opening
  comes near fix them. New: `AxiolidGeometry::with_unmeasured_points`
  ([#526](https://github.com/axioval/engine/issues/526)).
- The volume two bodies share, read by `containment`, `clash` and
  `intersects`, counts once what two closed items of one body both fill. An
  item lying inside another of its body was counted twice, so a containment
  ratio came out too high; items running into each other only gave a wide
  interval. Pairs in which both bodies have several such items, and
  tessellated ones, are now measured too
  ([#536](https://github.com/axioval/engine/issues/536)).
- `volume` of an element whose body is several closed items that touch or
  overlap is the volume of their union, as for a whole built from parts,
  instead of not evaluated ("the volume kernel refused a self-intersecting
  mesh"). An item lying wholly inside another is no longer counted twice, and
  a whole one of whose parts has several items is measured too. The upper
  bound of a union, a whole's included, is now less what the overlapping
  pieces surely share, so two overlapping pieces are measured as narrowly as
  one ([#525](https://github.com/axioval/engine/issues/525)).
- `axioval:derived.adjacent-across` tells a flat slab by its top and bottom
  faces instead of by every vertex lying on them. A slab with one more point
  on a side face, a rebate or a chamfered edge was read as a wall as thick
  as the slab is wide, and the spaces above and below it were left out
  without a word. A body lower than it is wide is now a slab or not
  evaluated, never a wall
  ([#527](https://github.com/axioval/engine/issues/527)).
- `axioval:derived.adjacent-across` reads a straight wall with mitred or
  otherwise cut ends: its two long faces are found as parallel lines one
  thickness apart, and a space's overlap is counted along each face's own
  length. Only an exact rectangle was read, so one mitre left every space
  beside the wall not evaluated. A recess, a gap or a taper stays refused,
  now saying which ([#521](https://github.com/axioval/engine/issues/521)).
- `axioval:derived.adjacent-across` reads a turned wall or slab whose
  coordinates carry a few nanometres of rounding. A body refused as written
  is read as one whose corners were rounded to single precision about
  itself (up to `D / 2²³` for the diagonal `D` of its box, at most 1 µm),
  and the brackets widen by that rounding and the tilt it leaves the faces.
  Noise beyond it, such as a micrometre on a 4 m wall, stays not evaluated
  ([#524](https://github.com/axioval/engine/issues/524)).
- `thickness`, `contact_area`, `contact_gap`, `contact_share` and
  `rectangle_side` of a model hundreds of kilometres from the origin are
  those of the same model at the origin, within the rounding of its
  coordinates there (tens of nanometres), whether the offset is written in
  the coordinates or in a storey's placement. A thickness widened by a part
  in a billion of the distance, ±5.7 mm at 5,650 km; the others were refused,
  a planar body whose coordinates rounded being taken for a tessellated one.
  Contact of such bodies is stated within bounds, never as exact, and a
  `gap` finer than twice their rounding is read as that much
  ([#523](https://github.com/axioval/engine/issues/523)).
- `thickness` and `length` along `own_x` or `own_y` are not evaluated where
  that axis of the placement is proven to be none of the body's own, naming
  the angle between them. A wall whose coordinates are written turned under
  a placement that is not was reported `t / cos a` thick. The axes keep
  their meaning, and existing rules keep every value on bodies drawn along
  their placement, tapered or irregular ones included; a rule that has to
  hold for turned coordinates too states `across` or `along`. The rectangle
  they follow, and `rectangle_side`, are read past a few nanometres of
  rounding in the corners, as flights are, and from the corners alone: a
  footprint whose union cannot be computed has its sides, so `parking-bay`
  and `wall-spacing` judge bodies they left not evaluated
  ([#522](https://github.com/axioval/engine/issues/522)).
- `area`, `perimeter`, `uncovered_area` and `plan_overlap` of an object
  without a footprint, such as an opening, are not evaluated, as its
  `plan_area` is. They read as 0, so an upper limit passed every such object
  ([#502](https://github.com/axioval/engine/issues/502)).
- Where the plan overlay refuses to build the proof of one walk, only that
  passage of the walkability snapshot stays unproven; the refusal took every
  route of the model with it.
- A slab selected both as a walkable surface and as an obstacle stays an
  obstacle for every surface but itself. It was dropped, so a route under a
  gallery 1.8 m up passed for a body 2 m high. One that ends inside the
  headroom might be stood on instead and only leaves the route undecided; a
  slab level with the floor of the room on it does not obstruct the room
  ([#531](https://github.com/axioval/engine/issues/531)).
- A slab's walking floor is its top. The walkability snapshot read every
  surface at its underside, so a door standing on a slab joined nothing and
  `accessible-route` could report no route between connected rooms. Now only
  a declared volume (`AxiolidWalkabilityService::with_volume`; every
  `IfcSpace` from IFC) is read at its underside, any other surface at its
  top, with its headroom above it. A slab thinning over a recess is decided
  by its flat top. A slab may run through under walls and doors: rooms on it
  are joined by the doors between them and separated by the walls selected
  as obstacles. A slab has no height of its own, so without
  `clear_height_metres` it is undecided. **A host that hands its rooms to the
  service must declare them volumes.** New:
  `VerifiedWalkablePassage::with_doubt` and
  `WalkabilitySnapshot::doubts_between`, by which an undecided route names a
  sill or a floor lying off its slab
  ([#530](https://github.com/axioval/engine/issues/530)).
- One walkable surface whose floor is not known exactly no longer fails the
  whole walkability snapshot, which left every `accessible-route` subject
  not evaluated: a tessellated landing, a slab whose underside steps over a
  recess, an open mesh, or an unmeasured surface the host bounds. The
  snapshot is built from the exact surfaces, and the other one only adds
  possible passages, within its certified deviation. A route over exact
  surfaces passes, one that would not exist even with that surface walkable
  all over is a finding, and only what could use it stays not evaluated,
  naming it and why. Selected as an obstacle too, it still takes headroom
  from what lies below, as a possible obstacle. New:
  `WalkabilitySnapshot::with_undecided_surfaces`, `undecided_surfaces` and
  `undecided_surfaces_between`, and `AxiolidWalkabilityService::with_volume`,
  by which a host declares the surfaces that are volumes walked in; the IFC
  host declares every `IfcSpace`
  ([#514](https://github.com/axioval/engine/issues/514)).
- One `IfcRelSpaceBoundary` without its required `RelatedBuildingElement` no
  longer leaves every wall undecided under `axioval:derived.adjacent-across`.
  An element is answered from its own stated boundaries, or from geometry
  where it states none, unless it may be the missing end: a `VIRTUAL`
  boundary is given by a virtual element or an opening only, never by a wall
  or slab, and any other by an element that does not bound the space already
  and whose body is not surely more than 2 m (or the tolerance, if greater)
  from it. Those elements, and a space that may lack one walked `backward`,
  stay not evaluated, naming the instance; instances passed over are cited.
  Strict requests for the stated relationship itself refuse as before. New
  in the source-neutral contract, with defaults that keep an adapter as it
  was: `RelationshipSelectionService::incomplete_edges` (`IncompleteEdge`,
  `EdgeEnd`) and `DerivedRelationshipService::enclosing_box`
  ([#505](https://github.com/axioval/engine/issues/505)).
- A concept bound to a class the model's IFC release lacks, while another
  supported release declares it (`IfcDuctSegment` in an IFC2X3 model), selects
  nothing from that source instead of leaving every object of it invalid
  evidence, and a counterpart selector naming it no longer invalidates every
  subject. Each rule naming it with its subtypes, itself or through a classification, grouping,
  relation or value it reads, reports it once per source as an unbound
  concept naming the class and release, so its status is never `passed`; its
  verdicts about other objects stand, and `not` of the class holds. A name no
  supported release declares stays refused per object. In the source-neutral
  contract the new `TypeHierarchyError::OtherReleaseAncestor` carries the
  difference (breaking for a match over the enum)
  ([#512](https://github.com/axioval/engine/issues/512)).
- One unmeasured body no longer leaves `facade_area`, `azimuth` and `tilt`
  unreadable for every element. Where the host certifies a bound of the
  body, only the faces it could cover or hide the view of stay open: they
  widen the facade area, and the direction faced is not evaluated, naming
  the body, only where they could change it. An unmeasured body without a
  bound still refuses every facade
  ([#507](https://github.com/axioval/engine/issues/507)).
- `axioval:derived.intersects` no longer refuses every object of a model
  with one unmeasured body: a body whose certified bound lies apart from
  another shares nothing with it, and only the objects the bound may reach
  stay undecided, naming the body
  ([#507](https://github.com/axioval/engine/issues/507)).
- `stack_distance`, `stack_prevailing` and `slab-stack-spacing` no longer
  leave every slab open for one slab without an extent. Where its body
  surely lies within stated boxes, it leaves open only the slabs it may
  come next to and the stacks it may belong to, naming it
  ([#507](https://github.com/axioval/engine/issues/507)).
- `obstruction_angle` is measured beside an unmeasured obstacle whose
  certified bound stays behind the object, outside the sector or below the
  greatest angle measured; one that may rise higher is still refused by
  name ([#507](https://github.com/axioval/engine/issues/507)).
- `stair-geometry` and the flight measured values read a stair in several
  pieces (one decomposed into tread, stringer and landing parts). The level
  faces wide enough to walk on are its treads, told from stringers, riser
  boards, rails and posts by geometry; anything that may be either refuses by
  name. The first riser starts at the slab or space floor under the lowest
  tread, else at the storey's elevation, and the evidence says which
  (`:first-riser-from=floor:…`, `:first-riser-from=storey-elevation:…`); floors
  that disagree, or none, refuse. Such a stair's headroom counts from its
  treads, no longer from its rails.
  `AxiolidWalkingSurfaceService` gains `with_slab`, `with_space` and
  `with_storey_elevation`, which the IFC host fills; a check of such stairs
  meshes the model's slabs and spaces
  ([#517](https://github.com/axioval/engine/issues/517)).
- A turning flight's walking line runs midway across a winder whose mesh is
  split along the very chord it is measured on. Which of the two triangles the
  chord lay in was lost in rounding, so its vertex, and the goings beside it,
  could be off by centimetres (found with
  [#517](https://github.com/axioval/engine/issues/517)).
- A stair flight whose mesh carries rounding of a few nanometres keeps its
  width, and one whose treads are off level by it keeps every measure. Where
  the strict reading refuses the flight or leaves a tread without sides, it is
  read again as rounded to single precision (`D / 2²³` per corner, `D` the
  diagonal of the flight's box, at most 1 µm; never the precision the model
  states), and its goings, widths, landings and handrails widen by that bound,
  so none is exact and a tread skewed by more still has no width
  ([#516](https://github.com/axioval/engine/issues/516)).
- A rule definition may leave out an optional parameter of its capability,
  such as `message` of `selector-conformance`; it was refused with
  `parameter count differs`. A definition whose parameters do differ is
  refused naming the rule, the capability and each missing or extra
  parameter ([#486](https://github.com/axioval/engine/issues/486)).
- `levels_above`, `levels_below` and `storey_end` (and `slab-contact`'s
  storey skipping) read the storeys' `Elevation` attribute through the
  property concept whose external name is `Elevation`, as rule properties
  resolve, so a definition package that prefixes its ids (`t.Elevation`)
  works; a concept with the id `Elevation` is still taken first. No such
  concept, or several, is an invalid declaration naming the requirement,
  never a guess ([#511](https://github.com/axioval/engine/issues/511)).
- `axioval:derived.spans-level` no longer leaves every space of a model
  undecided when storeys share an elevation. Storeys at one elevation share
  one band, up to the next greater elevation; a space whose extent cannot
  reach that band is decided as before, and one that may reach it stays not
  evaluated, naming that another storey shares its elevation
  ([#513](https://github.com/axioval/engine/issues/513)).
- `opening-zone` and `opening_placements` decide the openings of a Reference
  View export, authored as a closed `Reference` face set with no `Body`,
  instead of answering "the opening has no body". The body set describes such
  an `IfcOpeningElement` by its one `Reference` representation (every other
  product keeps its facts), and an opening that is not one straight extrusion
  is placed from its measured void, projected onto the host's own axes. Its
  extents decide distances from ends and edges both ways; what depends on the
  box around it (spacing, a mitred outline, supports) can only pass, unless
  the void is shown to be that box. This holds for a `Body` face set or B-rep
  too, and needs geometry.
  `opening-area` and `empty-host` still need a stated section
  ([#473](https://github.com/axioval/engine/issues/473)).
- `opening-zone` and `opening_placements` read a host authored as a face set or
  B-rep, as Reference View exports write walls, from its measured body
  instead of refusing it. Its axes come from its faces, never from its
  placement alone. A host shown to fill its box but for its openings, cut out
  of the mesh or not, is judged as the extrusion it stands for; of any other
  only the box is used, which finds an opening outside it or too near its end
  but passes none. A rule without a `host_selector` now has an unbounded
  geometry reach ([#534](https://github.com/axioval/engine/issues/534)).
- `rectangle_side` (length and width) reads a plain rectangular space in a
  building turned against the project's axes. The turned placement rounds the
  rectangle's corners, so the orientations along two neighbouring edges tied
  exactly (or differed in the last digits) and the space was refused as having
  several least-area orientations. Orientations whose area is within the
  rounding bound of the least and whose rectangles agree within it are now one,
  the sides widened by that bound (`64 ε M` of the largest coordinate, four
  times the placement rounding); a footprint with truly different least-area
  rectangles, rounded or not, stays tied and refused
  ([#519](https://github.com/axioval/engine/issues/519)).
- A space whose extruded profile has a corner next to collinear ones reads as
  a closed solid, so containment and adjacency read it (`axiolid-mesh-compile`
  0.3.47, #477).

## [0.10.0] - 2026-11-16

Geometry measures more of a real model and says why when it does not:

- A federated check measures the sources that have IFC bytes and reports
  the others unmeasured.
- A product with no shape no longer blocks free space, and a metric route
  passes an unmeasured obstacle that is bounded.
- An opening authored only as a closed `Reference` is measured as its void.
- Nanometre slivers no longer refuse a footprint's union.
- Rounding is bounded from the whole placement chain.
- A kept mesh carries its product's colour, or the reason it has none.
- Revolving doors, openings and curved recesses used as entrances are
  reached, bracketed by their chord deviation.
- A space that is not a closed solid refuses only the reads near it.
- Turned walls with flush openings or slots are measured.

Breaking: the BCF crates move to openbim-bcf 0.7.2.

### Added

- **An opening authored only as a `Reference` representation is measured as
  its void** ([#473](https://github.com/axioval/engine/issues/473)). An
  `IfcOpeningElement` with no `Body` whose `Reference` representation is a
  closed tessellation (an `IfcPolygonalFaceSet` of a Reference View export)
  is measured as the solid of that void, as one with a `Body` is (#383):
  `distance`, `containment` and the extents read it, and
  `GeometryReport::voids` counts it. An open `Reference` is refused as
  unmeasured, as is an opening with neither, naming what is missing.
- **`attach` accepts a federated session with byte-less sources**
  ([#431](https://github.com/axioval/engine/issues/431)). A source with no
  entry in `ModelBytes` (one from another adapter, say) no longer fails
  `ifc_geometry::attach`. The sources with bytes are meshed as before and
  the services stay bound to every snapshot; each object of the other is
  unmeasured with "source `<document>` has no geometry input", and its
  storeys, space boundaries, openings and glazing are refusals, as for a
  source whose units do not resolve. The first source with bytes is the
  reference frame. `attach` still errors when no source has bytes or bytes
  do not parse.
- **Kept meshes carry the product's colour**
  ([#380](https://github.com/axioval/engine/issues/380)). With
  `Options::keep_meshes`, `KeptMesh::colour` gives the product's surface
  colour and transparency (`KeptColour`), as `openbim-ifc`'s
  `ColourResolver::product_colour` resolves it: the styled item, else the
  presentation layer, else the material. It is `None`, never a guess, when
  nothing colours the product, its items state different colours, it is a
  composed whole, its material is ambiguous (most layered walls and slabs
  without item styles), or the resolver fails for its source (one malformed
  style leaves every mesh of that source without colour). `KeptMesh` has
  private fields, so the new one is not a breaking change.
- **The report says why a kept mesh has no colour**
  ([#472](https://github.com/axioval/engine/issues/472)).
  `GeometryReport::colour_unreadable_sources` lists each source whose colour
  resolver refused it, with the reason, and `colour_refused` each kept mesh
  whose product the resolver refused (items stating different colours, an
  ambiguous material), with the reason, both sorted. A product that states
  no colour has no entry, so a host can tell "unstyled" from "unreadable".

### Changed

- `keyed-limit` and `clash-matrix` compile a rule's wildcard patterns once per
  process in the template's argument check and evaluation
  (`TextPattern::kept`), as `table-allocation` does; the check no longer
  compiles them a second time beside the evaluation (#466). Outcomes and
  messages are unchanged.

- **An opening used as an entrance is reached through its void**
  ([#475](https://github.com/axioval/engine/issues/475)). An opening has
  no body (#383), so an entrance reach or circulation map it served was
  refused with "has no body". It now meets a path where a door filling it
  would, through the void it keeps free. An unmeasured void refuses with
  the host's reason; a curved one is bracketed by its chord deviation, as
  a tessellated subject is.
- **A tessellated entrance or circulation subject is bracketed, not refused**
  ([#475](https://github.com/axioval/engine/issues/475)). A revolving door
  or round fitting used to refuse every entrance reach and circulation map
  it served as `InexactPlacementEvidence`. It is now bracketed by its chord
  deviation as a tessellated obstacle is: possibly where its mesh footprint
  grown by the deviation lies, surely where a column of height twice the
  deviation about its middle lies in the mesh, eroded by the deviation. The
  evidence stays exact and its locator names the subject
  (`:within-chord-deviation=`); what the deviation leaves open is still
  refused.

- **More tessellated bodies state their height**
  ([#475](https://github.com/axioval/engine/issues/475)).
  `certified_vertical_extent` now reads, beside #393's extrusions with
  horizontal caps: an extrusion whose profile plane is tilted (a pipe lying
  down, a profile stood upright) within the elevations of its profile's box
  (a rectangle or ellipse about its origin, a circle, a contour of
  polylines and arcs, their placements and collections); a triangulated or
  polygonal mesh, or a B-rep with no curved edge or face, by the vertices
  its faces use. A face set or faceted B-rep less a round opening is thus
  bounded as a difference within its subject. A body whose profile is a
  section family, a centre line or has any other contour segment, a
  revolution, a swept disk, a tapered extrusion, a primitive and a curved
  B-rep keep refusing. A tessellated entrance (a revolving door, say) is
  still refused as `InexactPlacementEvidence` by the entrance reach and the
  circulation map; heights do not bracket its footprint, which #475 keeps
  open.
- **Slivers a few nanometres wide no longer refuse a footprint's union**
  ([#377](https://github.com/axioval/engine/issues/377)). A curved face
  that stands upright up to rounding leaves a plan strip a few times wider
  than the overlay's tolerance: it passes the overlay's ring tests, and the
  union of footprints holding it failed (`SelfIntersection`), leaving the
  space not evaluated. Such strips (under 0.1 µm across their longest edge)
  are now left out of what a footprint surely covers and boxed into what it
  may cover, for scopes, entrances, components, containment and the band
  footprints of obstacles, so the verdict can only lose certainty,
  never gain it. A curved, tessellated space over a curved slab decides a
  circle both ways, with or without exact boundaries (the host certifies
  the slab's height since #393).
  The objects a free-floor finding names as "perhaps also taken by" are
  those whose possible footprint shares more than 1 mm² with the room less
  1 µm, so a wall flush with a bracketed scope is not named for its boxes.
  A sliver's box that the overlay cannot take refuses only what needs the
  outer footprint: containment tries `Inside` first.
- **axiolid-mesh-compile 0.3.41**
  ([#469](https://github.com/axioval/engine/issues/469)). A solid less a
  revolved tool whose region the kernel's boolean left undecided, such as a
  box less a torus, is now built exactly.

- **Placement rounding is bounded from the placement chain**
  ([#369](https://github.com/axioval/engine/issues/369)). A chain that
  cancels large translations (a site at +5.6e6 m, a building at -5.6e6 m
  beneath it) rounds at the scale of the intermediate ones while the wall it
  places lies near the origin, so bounding the rounding from the final
  coordinates alone (#368) claimed such a wall exact. The host now carries
  the largest magnitude met along each body's placement chain (the sum of
  the lengths of its local placements' locations) and declares the mesh
  within 16 machine epsilons of the larger of that and its largest
  coordinate. A chain that stays within 4096 m changes nothing.
- **Metric routes pass an unmeasured obstacle within its bound**
  ([#430](https://github.com/axioval/engine/issues/430)). A route
  (`accessible-route` with passing-space parameters) refused whenever any
  body was unmeasured, so routes the walkability snapshot proves stayed not
  evaluated. An unmeasured obstacle the host bounds is now a possible
  obstacle as in the snapshot (#422): the walk avoids its bound, neither the
  lower bound nor a blocked verdict rests on it, and the route's locator
  ends in `:bounded-not-measured=<ids>`. A route clear of every bound is
  decided; one that cannot avoid them is not evaluated, never blocked. An
  obstacle without a bound still refuses, as do the other metric queries.

- **A product with no shape representation obstructs no free space**
  ([#458](https://github.com/axioval/engine/issues/458)). A physical product
  with no representation and no parts (the `shape.no-representation`
  warning) kept every clearance, free-floor and placement query it could
  reach not evaluated, as `FreeSpaceError::UnmeasuredObstacles`. Now
  `AxiolidGeometry::with_shapeless` marks it: as an obstacle it obstructs
  nothing, the free-space, placement, walkability and metric-routing
  obstacle loops skip it, and the evidence locator names it as
  `:skipped-no-shape-representation=`. It is still unmeasured, never
  bodiless (#219): clash, containment, extent and every other measurement of
  the product itself are not evaluated as before.
- **`component-clearance` accepts a device whose local Z is horizontal**
  ([#459](https://github.com/axioval/engine/issues/459)). A wall-hosted
  device that its exporter places with local Z out of the wall was refused
  as tilted. A frame turned a quarter about a horizontal axis (local Z
  horizontal within 1e-9) is measured now, as the upright frame it turns
  back to about the horizontal axis across its local Z: `front_axis`
  `forward` and `right` name that frame's axes, and the height runs along
  world Z. Any other tilt is still not evaluated with the same message, and
  upright frames are measured as before.

- **Breaking: openbim-bcf 0.7.2**
  ([#464](https://github.com/axioval/engine/issues/464)). The last
  AGPL-only crate in the graph moves to its dual-licensed release, so every
  dependency now carries `AGPL-3.0-or-later OR LicenseRef-Commercial` or a
  permissive licence. `axioval_bcf_api::Client::pull` and
  `axioval_bcf::import_topics` take and return openbim-bcf 0.7 types. BCF
  export, import and snapshots behave as before.

- **axiolid-mesh-compile 0.3.40**
  ([#468](https://github.com/axioval/engine/issues/468)). The deviation of
  a boolean the exact boolean builds is certified with revolution operands
  too, and a refused operand is named by its family. The public parity
  models measure as before.

### Fixed

- **One space that is not a closed solid no longer refuses every
  containment and adjacency read** ([#478](https://github.com/axioval/engine/issues/478)).
  A declared space with an open mesh, degenerate triangles, no body or an
  unmeasured one is kept as an unknown with its reason and the extent its
  mesh may occupy (widened by its chord deviation). A contained-in-space,
  adjacent-space, adjacent-across or overlapping-group-space read is decided
  from the other spaces when its object, widened by the read's tolerances,
  lies apart from every unknown space, and otherwise refuses naming it. A
  space with no mesh has no extent and still refuses every such read.
- Walls turned in plan with openings or slots flush with their faces are
  measured instead of refused as self-intersecting: the volume kernel's
  triangle test now decides near-coplanar triangles exactly
  (axiolid-heal 0.3.3). (#373)

### Documentation

- **Wall-mounted devices and `contained-in-space`**
  ([#426](https://github.com/axioval/engine/issues/426)). A rule over
  wall-mounted or flush devices must state `horizontal`, since the centre of
  such a device lies outside every space: 0.2 m covers the 0.168 m observed
  at most. The default offsets stay 0, so nothing is related by reach unless
  a rule asks for it. A regression test covers it across an IFC2X3 and an
  IFC4 model.

## [0.9.0] - 2026-10-28

Axioval moves to openbim-ifc 0.39.0, ifc-geometry 0.32.0 and ifc-alignment
0.11.0, which no longer read a model without a resolvable length unit in
metres: such a model has nothing measured from it and its geometric checks
are not evaluated. Breaking: the IFC and geometry types in the API move to
these minor versions. rheonda now holds the copyright.

### Changed

- **Breaking: openbim-ifc 0.39.0, ifc-geometry 0.32.0 and ifc-alignment
  0.11.0** ([#467](https://github.com/axioval/engine/issues/467)). A model
  with no declared length unit, or an unreadable or ambiguous one, is no
  longer read in metres: every bodied object of its source is unmeasured
  with the reason, and its opening voids, space boundaries, storey heights,
  placements and alignments are refused with it. Its other models keep their
  local origin; a first model like that gives none. A model with no
  plane-angle unit refuses what depends on an angle, which for a body that
  holds one is the whole body. The IFC types in the API move to these minor
  versions.
- **rheonda holds the copyright.** `LICENSE` names rheonda as the copyright
  holder, and the contributor licence terms in `CONTRIBUTING.md` grant their
  licence to rheonda. The licence expression is unchanged.

## [0.8.0] - 2026-10-28

Every crate is dual-licensed `AGPL-3.0-or-later OR LicenseRef-Commercial`,
and so is every IFC crate it depends on, now that it is on openbim-ifc 0.38.2,
ifc-geometry 0.31.2 and ifc-step 0.6.2 with openbim-step 0.11.2. A check
builds each derivation once in a shared store, runs independent rules at
once, and works within a memory budget. Spaces touching a wall within the
tolerance no longer intersect it, and a clearance volume is decided beside
objects that could not be measured. Breaking: `SpaceOverlap::intersects`
gives way to `reading` and `intersections` and `OverlapRequest` is no longer
`Eq` (#425), `FreeSpaceError` gains `UnmeasuredObstacles` (#423), the IFC
and geometry types in the API move to their new minor versions, and the
minimum Rust version is 1.99.

### Added

- **The facade re-exports the MCS archive reader**
  ([#461](https://github.com/axioval/engine/issues/461)). Feature `mcs`
  of `axioval` exposes `axioval-mcs` as `axioval::mcs`, so a host reading
  `.mcs` packages gets archive types built on the facade's own
  `axioval-ir` and cannot drift from it.

- **Independent rules run at once**
  ([#406](https://github.com/axioval/engine/issues/406)).
  `Runtime::with_rules_at_once` evaluates as many of a plan's rules at
  once as the runtime's parallelism, each once every rule it reads (gates,
  `ruleOutcome` selectors, severity overrides) has finished, the first in
  the plan's order among those ready. Rules and the subjects each judges
  share one pool of the run's threads: a running rule holds one, and
  `Parallelism::map_ordered` starts a worker only on a thread no rule or
  worker holds, so no pool is nested and no more threads are busy than
  asked for. What each rule reports is merged in the plan's order; each
  rule keeps its own `MeasuredMemo::of_rule` table, spends its own
  evaluation budget share and is refused by the backstop in the plan's
  order whatever order rules finish in; a derivation kind is released once
  no rule still to finish may ask its services. Reports, rule summaries
  and recorded outcomes are the serial run's byte for byte. `check` runs
  rules at once on more than one thread unless `--serial-rules`; the
  determinism gate runs both. On four threads an escape-route set over a
  private model went from 48.6 s to 19.0 s, an openings set from 31.8 s
  to 25.5 s, and free-floor and clash rules over m07 from 7.3 s to 3.5 s
  (see [Template performance](docs/src/performance.md#independent-rules-at-once)).
  `check --timings` times each rule from its own start; the rule observer
  is called on the thread running each rule, so with rules at once starts
  and finishes interleave.

- **Exact and Fast derivations kept apart**
  ([#438](https://github.com/axioval/engine/issues/438),
  [ADR 0006](docs/src/adr-0006.md#precision-classes)). A geometric
  derivation's key carries its precision class (`Precision`: Exact, or
  Fast with its budget), which the kind states
  (`DerivationKind::precision`), and a Fast value carries its excess
  (`DerivationKind::excess`). The store hands a read only a value its class
  holds and refuses any other (`DerivationError::Precision`), so the same
  question asked Exact and Fast is two entries and an Exact read never
  receives the Fast one. The Axiolid adapter's placement scenes and indexed
  bodies key their class; a Fast scene runs its bracketing morphology in
  the overlay's fast mode, and an Exact scene's memo never keeps a region
  stating an excess. `KeyCompleteness::precision` asks a kind's key in
  another class, a kind keying one must, and the architecture gate refuses
  a kind whose impl states no class. Every request still asks Exact:
  reports are unchanged.

- **A bounded geometry reach for every built-in geometric capability**
  ([#448](https://github.com/axioval/engine/issues/448),
  [ADR 0006](docs/src/adr-0006.md)). Clash, clash-matrix, containment,
  distance, component-clearance and every other built-in capability now
  state in `geometry_reach` the selectors whose bodies they measure and the
  service handles they ask (through `reach::selected`), so `check
  --geometry` meshes only those bodies and the run releases what a service
  built after the last rule that may ask it: a check of free-floor and
  clash rules releases its placement scenes after the last free-floor
  rule. A capability that may ask anything states why: for every rule in
  the new `axioval_rules::reach::UNBOUNDED_REACH` (escape-route,
  external-wall-validation, horizontal-guard, level-spacing, light-well,
  space-distance, space-validation), for some rules in `CONDITIONAL_REACH`
  (a free-floor or local-circulation rule without `obstacles`, a plan-area
  or area-ratio rule measuring a facade, a slab-contact rule without
  `counterparts`, …); `reach::unbounded_reason` reads both. A test fails
  any registered capability neither bounded nor recorded, and every rules
  test fixture of a bounded capability fails when it asks a service its
  reach leaves out. Reports are byte-identical.

- **Derivations released after their last reader and within the memory
  budget** ([#440](https://github.com/axioval/engine/issues/440),
  [ADR 0006](docs/src/adr-0006.md)). A derivation kind names the service
  handles its values are read through (`DerivationKind::read_through`; the
  Axiolid adapter's placement scenes the free-space service, its indexed
  bodies the proximity service and the derived relationships), and the
  runtime releases a kind's values before the first rule after the last
  one that may ask any of those services, as `services_asked` reads the
  rules' `geometry_reach` (`DerivationStore::release_unread`). The store
  now evicts across kinds, the values read least recently first, whenever
  what it keeps and the running steps' admissions would pass the check's
  memory budget, and a step that does not fit beside kept values has them
  released before it waits (`MemoryBudget::reclaim_from`, `Reclaim`,
  `MemoryUsage::reclaimed`). `DerivationStore::keeping` and
  `Runtime::with_kept_derivations` bound a store's bytes, all kinds
  together; the determinism gate runs every case with a one-byte bound
  (the hidden `check --keep-derivations`), and reports stay byte-identical.
  `check --stats` counts a release after the last reader as `released`
  and one to keep within a bound or the budget as `evicted`, and
  `check --timings` prints the memory released for steps.

- **`axioval check --stats`: a check's reuse per derivation kind**
  ([#442](https://github.com/axioval/engine/issues/442),
  [ADR 0006](docs/src/adr-0006.md#the-reuse-report)). At the end of the
  check it prints on stderr a header and one tab-separated line per
  derivation kind (and per table of the measurement memo): its version,
  hits, builds, waits, the seconds its builds took, the most bytes held at
  once, and the values released and evicted. `DerivationStatistics` gains
  `version`, `build_time`, `peak_bytes` and `evicted` (values released to
  keep within `keep_bytes`, which `released` counted before; it now counts
  releases by name only). The result is byte-identical with and without
  it, which `tests/check.rs` pins with its fields.

- **Every derivation key held to all of its inputs**
  ([#439](https://github.com/axioval/engine/issues/439),
  [ADR 0006](docs/src/adr-0006.md#complete-keys)). `DerivationKind` gains
  a required `VERSION` (`DerivationVersion`: a revision bumped whenever
  the same key could build another value, and the `Kernel` crates the
  build calls), which keys every value of the kind beside its key; the
  adapter's `PlacementScenes` and `IndexedBodies` state theirs in place of
  the `version` fields of their keys. `KeyCompleteness::<Kind, _>` tests a
  kind's key: each input changed in turn must change the key, and where it
  affects the value, the value too, compared by a fingerprint; it also
  holds the kernels named to the workspace's `Cargo.lock`. The
  architecture gate refuses a `DerivationKind` in a crate's `src/` that no
  such test of its crate names, and a kind keyed by a formatted string.
  The scene and body index tests now build values and show each input
  that changes them. An indexed body is audited at its key's tolerance
  rather than the module's, which is the same today.

- **A determinism gate** ([#441](https://github.com/axioval/engine/issues/441),
  [ADR 0006](docs/src/adr-0006.md)). `crates/apps/cli/tests/determinism.rs`
  runs the parity cases whose rules share the most (`floors`, `counts`,
  `coverage`, `spans`, `judges`) in six variants: the plan's order,
  reversed and two seeded shuffles, on one and on four threads, keeping
  what is built and keeping nothing; every result must be the first's,
  byte for byte. It runs over a generated building in every gate and over
  the public parity models with `AXIOVAL_PARITY_MODELS` (the gate's `test`
  section and CI's `parity` job). The variants come from
  `ExecutionPlan::evaluate_in` (`RuleOrder::Plan`, `Reversed`,
  `Shuffled(seed)`: each rule still after the rules it reads),
  `Runtime::without_reuse` (`DerivationStore::forgetful`, a store that
  builds every read and keeps nothing, the memo's tables included) and
  the bridge's `Options::with_reuse` (the free-space service keeps no
  placement scene, footprint or column, `AxiolidFreeSpaceService::with_reuse`),
  through the hidden `check` switches `--rule-order` and `--no-reuse`.

- **A derivation store that builds each key once**
  ([#437](https://github.com/axioval/engine/issues/437)), the foundation of
  [ADR 0006](docs/src/adr-0006.md). `axioval_engine::derivation` states
  expensive, reusable work as a `DerivationKind`: a key, a value and a pure
  build that reads only its key, other derivations (`Inputs::derive`) and
  the check's services, never a rule. Every run installs one empty
  `DerivationStore` in its services, so the engine and geometry adapters
  reach it like any other service. It keeps values by kind and key behind
  `Arc`, keys compared field by field and hashed with `foldhash`, and
  builds a key at most once at a time: a second caller waits for the first
  build and reads its value, and no lock is held while building, so a
  build may read other derivations. A build that would wait on itself,
  directly, through other threads' waits or on a worker of the thread
  building it, returns `DerivationError::Cycle` instead of hanging; a build
  that panics leaves nothing behind and its waiters build the key
  themselves. `DerivationStore::statistics` counts each kind's entries,
  hits, builds, waits, releases and the bytes its `size_hint` states, and
  `release` drops a value, for the reuse report (#442) and planned release
  (#440) to come. `MeasuredMemo`'s shared table is now a view of the
  run's store (`MeasuredMemo::on`, `MeasuredMemo::store`), so two threads
  asking for one measurement take it once; a measurement needing itself
  panics with the cycle rather than recursing. Its keys must now be
  `Sync`; reports are unchanged.

- **A check's memory budget, and memory returned between steps**
  ([#407](https://github.com/axioval/engine/issues/407)). A host states
  how much memory a check's heavy geometry steps may take at once
  (`axioval_engine::MemoryBudget`, `Runtime::with_memory_budget`; one
  budget may be shared by the checks a host runs at once), and the CLI
  takes `--memory-budget SIZE` (else `AXIOVAL_MEMORY_BUDGET`, else half
  the memory the system reports available, at least 6 GiB). The Axiolid
  adapter estimates each overlay and morphology from its counted pairs of
  meeting edges and asks to be admitted before building it, on whichever
  thread runs it: a step that would pass the budget beside the running
  ones waits, one alone always runs, and only a step whose own estimate is
  past the whole budget is refused, by name, the same on any number of
  threads. Reports are byte-identical under any budget that refuses no
  step and any number of threads; the determinism gate (#441) runs every
  case on four threads under a 64M budget too, which makes steps wait. A
  circle search's disc morphologies are
  now charged to the search's budgets like a rectangle's, their pairs
  counted with the notches the fast mode fills left out: a 12 m circle
  among a storey's walls that built one morphology past 20 GB is refused
  by the disc budget instead. `MemoryBudget::hold` and `headroom` let a
  derivation store count what it keeps (#440). The `axioval` binary uses
  mimalloc as its global allocator, which returns freed pages; no library
  sets one. On a private sample with four free-floor rules, a check on
  four threads that was killed at a 20 GB limit after 72 s now finishes in
  269 s at an 8.8 GiB peak, 4.8 GiB steady and 1.2 GiB at the end
  (5.4 GiB peak with `--memory-budget 4G`, 588 s); the system allocator
  held 8.5 GiB steady and 2.4 GiB at the end. On the 157-space sample's
  circle rule, one thread takes 89.4 s and 2.2 GiB (99.2 s and 2.3 GiB
  before), four threads 33.0 s and 3.3 GiB (40.3 s and 3.2 GiB), 2.7 GiB
  steady (3.0 GiB), the reports unchanged.

- **A rule's spaces and objects are evaluated in parallel**
  ([#405](https://github.com/axioval/engine/issues/405)). A template judging
  objects one by one (free floor, clearance, clash and most built-in
  capabilities) and an `expression` rule judge their subjects on several
  threads, merged in the selection's order, so reports are byte-identical
  to a serial run; a panic surfaces as the serial run's would, and a run
  whose expression budget runs out is run again serially. `axioval check`
  takes `--threads N` (else `AXIOVAL_THREADS`, else the machine's available
  parallelism, up to 4); `Runtime::with_parallelism` sets it for a library host,
  which stays serial unless it does. The free-space service keeps its two
  placement scenes per searching thread. A free-floor rule over 157 spaces
  of a 29 MB model took 78.5 s on one thread, 24.6 s on four, 14.3 s on
  eight and 8.7 s on twenty, its report the same byte for byte; peak memory
  rose from 2.4 GB to 3.4, 4.7 and 8.3 GB.

- **Proximity findings say where they happen**
  ([#388](https://github.com/axioval/engine/issues/388)). A clash,
  clearance or distance finding named its two objects and a locator, so a
  viewer framed a 15 m wall rather than the duct through it. The evidence
  of a measurement in space now carries its `witness`
  (`axioval_ir::Witness`): `kind` `separation` with the closest pair of the
  two surfaces, or `penetration_into_counterpart` /
  `penetration_into_subject` with the deepest point of one body found
  inside the other and the nearest point of the other's surface; `point_a`
  on the subject's side and `point_b` on the counterpart's, each in model
  coordinates (metres) with the `deviation_metres` the true geometry may
  lie from it (zero for exact bodies, the chord deviation for a
  tessellation); and for bodies sharing anything the `extent` of the
  shared region as a bracket, an `outer` box sure to contain it and an
  `inner` box spanned by points witnessed in it. Two walls 0.2 m thick
  crossing at right angles report `point_a` `[2.0, -0.1, 1.5]`, `point_b`
  `[2.1, -0.1, 1.5]` and the box `[1.9, -0.1, 0.0]`..`[2.1, 0.1, 3.0]`,
  exact. `ProximityEvidence::with_witness` and
  `ProjectedDistanceEvidence::with_witness` refuse a witness the
  measurement does not support (a pair not as far apart as the value it
  witnesses, to `WITNESS_ROUNDING_METRES` and its deviations, an extent of
  bodies sharing nothing); the Axiolid service finds it in the
  measurement's own pass and leaves it out where it cannot (a zero-area
  triangle nearest), never estimating one. The field is additive and
  omitted when absent, so reports without a witness serialize as before;
  `Evidence::new` builds evidence without one. **Breaking** for code
  building `Evidence` with a struct literal, which now names `witness`.
  `--bcf-frame-witness` (`axioval_bcf::Options::frame_witness`) frames a
  witnessed finding's BCF viewpoints at the spot instead of its objects'
  bounds and lists each witness in its description; off by default, so
  archives stay byte-identical.

### Changed

- **Dual licence.** Every crate is now licensed
  `AGPL-3.0-or-later OR LicenseRef-Commercial`. The AGPL terms are
  unchanged; `LicenseRef-Commercial` states that commercial licences are
  available from the copyright holder. Contributions are accepted under the
  contributor licence terms in `CONTRIBUTING.md`, which let the holder offer
  both licences.

- Moved to openbim-ifc 0.38.2 and the dual-licensed ifc-* releases
  (ifc-geometry 0.31.2, ifc-model 0.4.2, ifc-schema 0.3.5, ifc-step 0.6.2
  with openbim-step 0.11.2, and the rest), so the IFC stack carries
  `AGPL-3.0-or-later OR LicenseRef-Commercial` as well
  ([#464](https://github.com/axioval/engine/issues/464)). openbim-bcf
  follows once its dual-licensed release is out.

- **Minimum supported Rust version raised to 1.99**
  ([#462](https://github.com/axioval/engine/issues/462)). The workspace
  builds and tests on Rust 1.99.1 (pinned in `rust-toolchain.toml` and CI)
  and declares `rust-version = "1.99"`; a consumer on an older compiler
  must upgrade. No behaviour changes.

- **Breaking: overlaps carry a contact width and a measured depth**
  ([#425](https://github.com/axioval/engine/issues/425)).
  `OverlapRequest::with_contact_width` states the tolerance the overlaps are
  read at; `SpaceOverlap::try_new` takes the plan area as bounds and an
  optional `PlanDepth` (whether the shared plan region holds a disc wider
  than the width); `SpaceOverlap::intersects` is replaced by `reading`
  (`OverlapReading`: intersection, contact or undecided) and
  `SpaceOverlap::intersections`, which refuses what is undecided
  (`UNDECIDED_OVERLAP`). `OverlapRequest` is no longer `Eq`. A `SpaceService` implementation
  must give a partial overlap taller than the contact width, whose upper
  area reaches `OVERLAP_AREA_EPSILON_M2`, a `PlanDepth` measured at that
  width; one it leaves without reads as undecided. A space with an
  undecided overlap is not evaluated, nor is its `intersection_count` or
  `space_overlaps`. Findings state an overlap's area with the `m2` format
  (`0.00002 m²`, or a range) instead of four decimals.

- **Facade areas beside bodies warped within a small width**
  ([#454](https://github.com/axioval/engine/issues/454)). The facade-area
  service no longer refuses because another body within reach is a
  tessellation, as a body with a face warped off its plane by a slab `w`
  wide is since #452. That body lies within its deviation `d` of its mesh
  (`w` for a warp), so only a sample whose probe comes within `d` of the
  mesh can read it otherwise: its start, or its ray before the first exact
  body met where meeting the tessellation would change what it sees (a
  space met, or another body hiding a space or the object). Such a sample
  is undecided and its face counts as possibly facade, widening the upper
  bound only; every other sample reads the true body as its mesh, and the
  area stays exact where none is undecided. A tessellated subject still
  widens by `2·P·d + π·d²`, at least `d` times each facade face's
  perimeter. The outward faces and enclosed volumes, which close an
  envelope across their neighbours, still refuse a tessellation within
  reach. Unallocated regions beside a tessellated storey body are now
  refused by name, as incomplete evidence, instead of as inexact
  evidence: a region's area is a point, and a deviation can join or part
  regions, which no band bounds. On the public IFC2X3 structural model,
  beside a chimney warped 3.4e-7 m, the wall facades (45.26 m² behind the
  chimney), the storey's facade area (116.83 m²) and its window-to-wall
  ratio are values again, exactly as before #452, and the six facade
  divergences #452 recorded are gone. Space validation is not evaluated
  as incomplete evidence again, as it was then; its divergence is
  narrowed to the message, which now names why. Every other public report
  is byte for byte unchanged.

- **The kernel's re-based volume properties and certified faceted faces**
  ([#452](https://github.com/axioval/engine/issues/452),
  axiolid/kernel#343). The workspace moves to axiolid-measure 0.3.11,
  which sums `exact_properties` and `mesh::second_moments` about a point
  of the body, and axiolid-mesh-compile 0.3.31, which reports a faceted
  face without a surface `Certified` with its slab width unless its
  corners are exactly coplanar, within the tolerance too. A faceted B-rep
  whose face is warped within the tolerance is now declared within that
  width instead of exact (a 1 m quad with a corner lifted 0.5 mm: within
  0.25 mm); a width no larger than the 1 nm the services read as one
  point (a planar face a turned placement rounded) stays rounding, and
  the body exact, as a snapped operand's move does. The engine calls
  neither re-based measurement outside its tests. ifc-geometry 0.30.1,
  which requires these releases, comes with them: partial B-spline and
  polyline edges compile (openbimrs/ifc#525), and planar and curved faces
  sharing straight edges compile watertight (openbimrs/ifc#528). On the public IFC2X3
  structural model one body has a face whose corners span 3.4e-7 m about
  its plane: it is now a tessellation, so the facade areas, the
  window-to-wall ratio and the space validation that rested on it being
  exact are left open (not evaluated) instead of judged; the parity cases
  record these divergences. Every other public model reports as before.

- Moved to openbim-ifc 0.37.0, ifc-geometry 0.30.0, ifc-properties 0.9.0,
  ifc-schema 0.3.3 and ifc-style 0.5.1. Product curves skip text and fill items,
  and IFC4X3_TC1/ADD1 files are recognised as unpublished releases rather than
  read as ADD2. Door items name the new ifc-geometry version, so none is read
  across the upgrade.

- Moved to axiolid-overlay 0.3.19, axiolid-mesh-compile 0.3.30 and
  axiolid-construct 0.3.20: a circumscribed grown soup's overlay now costs about
  its outline, rings are validated through a box tree and once per produced
  region, and more flat walls and swept edges are certified. Kept
  derivations that call these crates are rebuilt under their new versions.
- **Plan overlays are bounded by the kernel's memory budget**
  ([#433](https://github.com/axioval/engine/issues/433),
  [adapters](docs/src/adapters.md), [memory](docs/src/memory.md)). The
  Axiolid adapter builds every plan overlay and ring-soup union through
  axiolid-overlay's `overlay_within` and `union_soup_within`, under a
  memory budget of 1 GiB or the check's memory budget where that is
  smaller: the subdivision charges what it is about to hold before
  allocating it, and past the budget the measurement is refused by name
  (`the plan overlay was not built: its subdivision needs more than the
  overlay memory budget of 1.0 GiB (…)`), read as a resource limit, an
  uncovered area first measured again over the united footprints. The
  edge-pair budget of these calls went from 4,000,000 to 50,000,000
  pairs: it now bounds only what the kernel does not charge (the snap to
  its grid, the chain reduction and the box pairs it tests), at about
  0.2 µs a pair. Region booleans and disc morphologies, which the kernel
  has no budgeted call for, keep their pair budgets (4,000,000 and
  16,000,000). A 6 m beam of 128 facets under another is now measured
  triangle by triangle, exactly (0.78 m², 4.2 s, 167 MB), where it was
  past the pair budget and bracketed over the united footprints; one of
  256 facets needs 1.35 GB and is still bracketed (3.3 s); #419's
  crossing combs are refused by the kernel after 3.1 s and 0.73 GB
  instead of by their pairs after 1.4 s. A refusal depends on the
  operands and the check's memory budget alone: a first attempt under a
  smaller budget refuses only what the cap would, with the same charge.
  Reports are unchanged on the public parity models and on m07's and
  m13's clashes, furniture and every-physical-element checks, whose run
  times and peaks moved within noise
  ([performance](docs/src/performance.md#plan-overlays-under-the-kernels-memory-budget)).
- **One geometry set for every service**
  ([#450](https://github.com/axioval/engine/issues/450),
  [performance](docs/src/performance.md#one-geometry-set-for-every-service)).
  `AxiolidGeometry` is a handle over data its clones share, so a clone no
  longer copies every mesh, and the IFC-Axiolid host, which hands each of
  its geometry services a clone, holds each mesh once instead of 19 times.
  A `with_` method on a clone others still share copies the set first and
  leaves them as they were. Derivation keys over a set (indexed bodies,
  plan footprints, shared plan areas, body shells, union volumes) compare
  the identity of the shared data, so services over clones of one set
  read one entry for one body. m13's clashes peak at 1285 MiB instead of
  1869 MiB, 18 copies of its 32.4 MiB of meshes; run times and every
  report are unchanged.

- **Adapter caches live in the derivation store**
  ([#443](https://github.com/axioval/engine/issues/443),
  [ADR 0006](docs/src/adr-0006.md#adapter-caches-on-the-store)). What the
  Axiolid adapter's services, the IFC-Axiolid host and the IFC adapter
  kept of their own for a session's life is now a derivation kind of the
  check's store, each with a complete key, a version naming its kernels,
  a precision class, a key-completeness test and the services it is read
  through: the free-space service's obstacle footprints and columns
  (`band footprint`, `solid column`), the space service's footprints and
  shared areas (`plan footprint`, `shared plan area`), the proximity
  service's shells and composed volumes (`body shells`, `union volume`),
  the derived relationships' space bodies, edges and pairs (`space
  bodies`, `derived edges`, `intersecting pair`; the space bodies were
  read again for every request), metric routing's prepared floors and
  portals (`prepared routes`), doors' glazing items (`door items`) and the
  relationship service's universes read by entity (`universe entities`,
  where a ring of four found a universe only by identity). They are built
  once at a time, held against the memory budget and released after the
  last rule asking their service, and `check --stats` prints a line for
  each. `CandidateUniverse` is `Hash`, by its objects' hash taken once,
  so equal universes built apart are one key. The derived-relationship
  service no longer copies the whole geometry for its proximity
  measurements. What stays with a service is part of the source (the IFC
  adapter's indexes of its model, a parsed schema, an index of the
  geometry) and is recorded so. Reports are byte-identical before and
  after on every set measured
  ([Template performance](docs/src/performance.md#adapter-caches-on-the-store)).

- **A class the source's schema lacks bounds the geometry demand**
  ([#449](https://github.com/axioval/engine/issues/449)). The type
  hierarchy now tells an unknown requested class from an unknown object
  kind: `TypeHierarchyService::is_a` refuses an ancestor the source's
  schema does not declare, for a kind it does, with the new
  `TypeHierarchyError::UnknownAncestor` (breaking for a match over the
  enum), and keeps `UnknownType` for a kind it cannot place. The IFC
  adapter answers so, checking the kind first: IFC4's `IfcDuctSegment`
  asked of an IFC2X3 model is an unknown ancestor. The geometry demand
  (`geometry_demand`) reads that refusal as "no object of this source
  is one", where it read every refusal as "may be", so a clash rule
  written for IFC4 no longer meshes every body of an IFC2X3 model; an
  object of an unknown kind still may be selected. A rule's selection
  reports both refusals as before (invalid evidence, the same message):
  reports are byte-identical.

- **The expression evaluation budget refuses alike in any rule order**
  ([#447](https://github.com/axioval/engine/issues/447),
  [ADR 0006](docs/src/adr-0006.md#the-expression-evaluation-budget)).
  `Runtime::with_evaluation_budget` now gives each rule a share of its own
  of that many nodes instead of one count for the whole run, so a rule is
  never left open because the rules before it spent the budget. A ruleset
  value, and a value or selection the run's memo keeps, is built in a
  share of its own and charged to every reader as if built for it
  (`axioval_engine::expression::budget`: `EvaluationBudget`, `Cost`,
  `built`, `charge`), whether it was built or kept. The same number bounds
  the run: once the rules before a rule in plan order spent more, the rule
  is refused whole (one project-wide `resource_limit` outcome) where it
  would spend any node or reads a rule refused so, the same rules whatever
  order they ran in (`ExecutionPlan::evaluate_in`). A rule whose share ran
  out on several threads is judged again on one, its subjects in their
  order; a run on several threads is no longer run again serially when the
  budget runs out, and the derivation observer is told once. The
  `EvaluationBudget` service is gone: the runtime enters each rule's
  budget on its thread and `Parallelism::map_ordered` on every worker,
  where `budget::spend` reads it. A spent budget's reason now reads "the
  rule's expression evaluation budget is spent". With the default budget
  nothing changes: no public parity model comes near it. The determinism
  gate runs its checks again under a budget of 10 nodes in four variants
  (the hidden `check --evaluation-budget`), and requires a rule refused
  part way and rules refused whole, alike in each.

- **`check --timings` prints no derivation lines**
  ([#442](https://github.com/axioval/engine/issues/442)). It keeps to
  phases; how the check reused its derivations is `--stats`', with more
  fields.

- **Placement scenes and body indexes are built once per check**
  ([#408](https://github.com/axioval/engine/issues/408),
  [ADR 0006](docs/src/adr-0006.md) stage 1). A space's placement scene is
  a derivation of the check's store (`PlacementScenes`), read by circle
  and rectangle searches, largest-disc estimates and circulation maps of
  every rule and thread over the same space, obstacles, swept doors and
  band, in place of the two scenes each searching thread kept
  (`KEPT_SCENES`). Every body a clash, clearance or distance pair reads is
  indexed once (`IndexedBodies`) instead of once per pair. Each key holds
  every input its value is built from, with a test changing each. A
  geometry service reaches the store as the thread's current one
  (`derivation::current`, `DerivationStore::derive_current`), entered by
  the runtime and on every worker. Kept values are held against the memory
  budget (`MemoryBudget::hold`, `DerivationStore::resize`), and a kind may
  bound what the store keeps of it (`DerivationKind::keep_bytes`, the
  adapter's kinds a quarter of the budget each), releasing the values read
  least recently; releasing after a value's last reader is #440.
  `Runtime::with_derivation_observer` reports each kind's builds, hits,
  waits, releases and bytes, which `check --stats` prints (#442). On a private
  sample of 157 spaces, two circles and two rectangles among every physical
  element build 157 scenes for 1146 reads, and the check takes 1621 s
  instead of 1712 s at the same peak (3.4 GiB); on a private house's six
  clash rules 588 bodies are indexed for 30,815 reads, 7% of the rules'
  time. Reports are byte-identical before and after on every set measured
  ([Template performance](docs/src/performance.md#scenes-and-body-indexes-built-once-per-check)).

- **Budgets charge a reused value as if built** (#441). A circle search
  over a placement scene that kept its clear parts, their largest discs
  or its simplified regions from an earlier search is charged the overlay
  that built the clear part, as one over the scene as built is; it spent
  nothing before, though no decision changed. A relationship walk charges
  a query answered from its memo with the answer's citations too, as when
  it was asked, so a walk from several starts needs exactly the budget
  the walks from each start need together.

- **`slab-contact` and `effective-coverage` are back under the template
  budget, and every release runs the template gate**
  ([#446](https://github.com/axioval/engine/issues/446)). Two changes to
  shared code moved three inputs over 1.25 times their replaced
  implementation's run time with no template changed: sharing relationship
  candidate universes (#429) made `slab-contact`'s reference on the infra
  road faster, and bounding plan overlays (#419) lifted
  `effective-coverage`'s reference on the architecture models above the
  benchmark's 100 µs floor, where its template, 1.4 to 1.5 times as slow
  all along, was judged alone. Their providers keyed each measurement by
  arguments formatted with `Debug` at every read; they now key by values
  and selection identities, borrow the bound selection and word a
  locator once. A run finds a measured value's provider through an index
  the registry builds as providers are registered instead of asking every
  provider for its names at each read, a prepared read hashes its key with
  `foldhash`, and `ContactEvidence::into_touching_and_evidence` hands over
  what a caller keeps. Run time over the reference's, judged by the gate
  (99% interval): `slab-contact` on the infra road 1.306 (1.279 to 1.333)
  to 1.199 (1.192 to 1.206), `effective-coverage` on the IFC4 architecture
  model 1.387 (1.359 to 1.417) to 1.216 (1.209 to 1.224) and on the IFC4x3
  one 1.389 (1.374 to 1.405) to 1.215 (1.206 to 1.223); reports are
  byte-identical. Nothing had caught it, since CI only reports the bench:
  a shared runner's ratios move with the runner (one reference took 84 µs
  on one run and 120 µs on the next, for the same code), so a CI gate
  would fail and pass a commit by chance. `scripts/release-gate.sh` runs
  the gate on the pushed release commit under the build lock and records
  its verdict as the commit status `template-gate`, and the `Release`
  workflow publishes only a commit where it is `success`.

- **Repeated relationship steps ask each chain once**
  ([#428](https://github.com/axioval/engine/issues/428)). A path step with
  `+` mixing relationships (`A|B+`) asked each relationship's chain again
  from every object the walk reached, and a step after a first one walked
  from every object of its frontier alone, so a step reaching the objects
  of a model asked each chain from each of them and read the square of
  them. An `escape-route` rule whose `exit_path` repeated steps took
  minutes where the same exits spelled out took seconds, with no time in
  host services. A relationship service may now declare the chains of a
  relationship closed (`RelationshipSelectionService::closes_chains`,
  default `false`): a chain asked from what a chain answer reached adds
  nothing to it. The IFC adapter declares it for every relationship, a
  federation where all its members do; derived identities, declared
  relations, groups and the flow never do. A walk
  (`PathSegment::walk_from_each`, which every step of a rule's
  relationship path now takes) then asks no chain from an object a chain of the same relationship
  reached and walks from no start another start's walk reached, and
  answers each request once. A federation looks a universe's part up
  before scanning it, and the stated-first `adjacent-across` builds the
  universe it looks through once per answer rather than per step. A walk
  whose answers hold more than `axioval_engine::WALK_BUDGET` (5,000,000
  objects and citations, each query counting one more) is refused with the
  step named (`RelationshipSelectionError::OverBudget`, not evaluated as
  `resource_limit`), never walked on. On four generated federated models
  of about 5,500 objects with 17 rooms (one thread, release, three runs
  each), an exit path mixing aggregation and containment either way with
  `+` took 61.1 to 61.4 s and now 0.54 to 0.57 s, one climbing aggregation
  with `+` and descending with `+` 3.1 to 3.2 s and now 0.66 s,
  and the same exits spelled out 0.38 to 0.39 s and now 0.37 to 0.38 s;
  the whole check 65.1 to 65.4 s and now 2.0 s. Reports are byte-identical,
  pinned against the earlier binary's report in `tests/check.rs`.
  **Breaking** for code matching `RelationshipSelectionError` exhaustively.

- **`check --geometry` meshes only what the rules can ask about**
  ([#410](https://github.com/axioval/engine/issues/410)). Each capability
  states what its rules may ask of geometry
  (`RuleCapability::geometry_reach`: nothing, the bodies of what some of
  their selectors select through named services, or anything, the
  default), and `axioval_engine::geometry_demand` joins them over the
  plan; a measured value or derived relationship named anywhere in the
  plan asks for everything, and so do `--zones`, `--locate geometry`,
  `--derived-from` and `--bcf-snapshots`. Rules reading properties only (property,
  count, classification, conformance, numbering and expression
  capabilities) attach no geometry at all; a `free-floor-circle` or
  `free-floor-rectangle` rule selecting its `obstacles` (without
  `merge_path` or `access_path`) meshes its spaces, those obstacles and
  the doors and openings it selects, with what measuring them as among all
  the others needs (`axioval_host_ifc_axiolid::Options::with_only`: wholes
  and their parts, a whole's openings, an opening's element). Every other
  rule meshes every body as before. The check watches what it left out
  (`ServiceRegistry::watch`, `AxiolidGeometry::with_left_out`) and, when a
  rule asks for a service or body it left out after all, notes it on
  stderr and checks again with every body, so the report, the BCF archive
  and the exit status are byte-identical to a check meshing everything;
  `--mesh-all` restores that. The result's `geometry` record counts the
  bodies left out as the additive `not_meshed`, and model-data warnings
  cover only the meshed bodies. Release build, one run each, before
  (6c2b0776) and after; reports byte-identical on all 170 parity runs
  (17 cases over the 10 public models), the property-only and
  accessibility-like sets on the public and private models, and the
  broad inventory set:

  | Model | Set | Attach | Peak RSS | Wall |
  |---|---|---|---|---|
  | 15 MB private | property-only | 0.60 s -> 0 s | 347 -> 156 MB | 1.4 -> 0.8 s |
  | 29 MB private | property-only | 2.4 s -> 0 s | 980 -> 365 MB | 5.6 -> 2.8 s |
  | 66 MB private | property-only | 3.0 s -> 0 s | 1671 -> 839 MB | 9.4 -> 5.4 s |
  | 29 MB private, heavy meshing | property-only | 41.2 s -> 0 s | 6232 -> 1782 MB | 164.8 -> 113.4 s |
  | 29 MB private | accessibility-like | 2.4 -> 1.3 s | 2951 -> 2695 MB | 84.6 -> 77.9 s |
  | 15 MB private | accessibility-like | 0.53 -> 0.33 s | 1219 -> 1155 MB | 3.7 -> 3.4 s |
  | 29 MB private, heavy meshing, one thread | accessibility-like | 39.0 -> 16.5 s | 8254 -> 6295 MB | 930 -> 884 s |
  | 15 MB private | inventory (everything) | 0.53 -> 0.51 s | 2213 -> 2215 MB | 18.6 -> 18.5 s |
  | 10 public models | property-only | 0.054 -> 0 s | 40 -> 29 MB | 0.25 -> 0.18 s |

  The accessibility-like set is the public `floors` case's four free-floor
  rules with selected obstacles (furniture, and walls for one) and door
  swings; on the heavy model it meshes 10,746 of 29,137 bodies. Its
  free-floor searches, not meshing, dominate there, and a 66 MB model ran
  out of memory with four threads before and after alike (#407).

- **Relationship walks share their candidate universe**
  ([#429](https://github.com/axioval/engine/issues/429)). A `related`
  selector tested on each object asked the relationship service over a
  fresh copy of every object of the project, and each layer below copied
  it again: the walk per hop, a federation narrowing it to the anchor's
  model, and the IFC adapter reading it by entity. An `object-count` of
  the elements placed in the spatial structure, limited to one discipline,
  and a `related-count` whose related selector is itself `related` were
  quadratic in the project's size, with no time in host services.
  `axioval_engine::CandidateUniverse` is now built once (the project's per
  run) and shared by every request bound to it
  (`RelationshipSelectionRequest::within`, `PathSegment::walk_within`); a
  federation keeps its part per member with it, and the IFC adapter reads
  the last four universes by entity once each. `RelationshipSelectionRequest::try_new`,
  `candidate_universe` and `PathSegment::walk` keep their signatures.
  On four generated federated models of about 6,000 objects (one thread,
  release, three runs each), the discipline-limited `object-count` over
  1,500 objects took 3.5 to 4.9 s and now 7 to 8 ms, and the
  `related-count` of the typed outlets of 34 spaces 11.2 to 13.3 s and now
  26 to 28 ms; the whole check 14.9 to 17.0 s and now 0.11 to 0.12 s.
  Reports are byte-identical, pinned against the earlier binary's report in
  `tests/check.rs`.

- **Free-floor rectangles are searched faster around curved furniture**
  ([#427](https://github.com/axioval/engine/issues/427)). A rectangle's
  angle search summed every sure obstacle with the rectangle once per
  angle interval to prove it absent there, and a piece of curved
  furniture tessellated into some 280 edges of a few millimetres took the
  overlay more than half a second per sum. Each interval's absence, and
  the proofs over every angle at once, are now asked first over the
  obstacles simplified on the side the proof may use them (corners within
  1 mm of their neighbours' chord, where that leaves at most three
  quarters of them), and over the regions as built only where that proves
  nothing; witnesses are sought over the regions as built, as before. A
  scene also keeps each rectangle's configuration space (250,000 corners
  at most), so a space searched with an entrance path and without asks
  the overlay once per angle. Reports are byte-identical. On a private
  four-model house of 17 spaces on one thread, a 1.8 × 1.8 m rectangle
  at any orientation with a 0.9 m entrance path took 24.1 s (443 ms per
  search) before and 15.2 s (280 ms) after, a 2.4 × 1.2 m one 19.1 s
  (352 ms) and 11.5 s (211 ms); the two spaces furnished with such a
  piece went from 6.6 s to 2.3 s per first search. The first interval's
  witness and mapping the path remain.

- **Free-floor rectangles learn which steps cannot change a search**
  ([#427](https://github.com/axioval/engine/issues/427)). Most of a
  rectangle search among every physical element went to bracketing the
  largest rectangle of a space that no rectangle of the size asked fits,
  and most of that to searches running out of their 512 angle intervals
  near an angle where the rectangle neither fits nor is excluded; nearly
  all of each was the overlay's Minkowski sum of tessellated furniture
  with the rectangle, once or thrice per interval. A scene now keeps
  every rectangle search asked of it, by its sizes, reached pieces and
  starting work, and the coarse proofs' centres; and after its first
  interval a search without a path learns within itself: a centre where
  an interval's shrunk rectangle stands with 0.01 mm to spare (tested
  edge by edge, no overlay), or centres left among the sure obstacles
  simplified from around, show its absence unprovable without the sums,
  and an interval whose shrunk rectangle has no witness centres holds no
  witness at any rotation, so none is sought there. Each decides only
  what the step it spares would have, and witnesses are found over the
  regions as built as before: reports are byte-identical. A spared step
  is not charged to the search's budget. On m13 (157 spaces) among every
  physical element the check took 1712 s and now 489 s on four threads
  (4220 s and 1191 s on one); on m07 (17 spaces) 100.1 s and 24.8 s on
  one thread, 85.1 s and 20.8 s on four.

- **Free floors of up to 20,000 corners are searched for a disc**
  ([#414](https://github.com/axioval/engine/issues/414)). The disc search
  refused a free floor past 5,000 corners, since a disc morphology along
  dense teeth round a hole still cost about 17 s and 300 MB at 5,000
  corners and minutes at 10,000. It now moves to axiolid-overlay 0.3.18
  and takes its fast mode with a 1 mm budget: a notch within it is filled
  by a chord, each result stays on the side the search asks of it (inner
  within the exact one for a witness, outer around it for an absence), so
  every verdict holds as before and a circle within the excess of fitting
  is undecided rather than misjudged. Where no notch lies within the
  budget the morphology is the exact one bit for bit. Around a 1 x 1
  column toothed 0.5 mm deep, an erosion by a 0.4 m disc took 14 to 36 s
  and 7.5 GB at 10,000 corners and now 0.04 s; 0.08 s at 20,000 and 0.2 s
  at 50,000 (release). A whole search, both verdicts, takes 0.5 s at
  10,000 corners, 3.6 s and 100 MB at 20,000, and 21 s and 250 MB at
  50,000, where the simplified regions now cost most, so the bound is
  raised to 20,000 corners and a larger floor is still refused by name.
  Reports are byte-identical.

- **Free floors of up to 50,000 corners are searched for a disc**
  ([#435](https://github.com/axioval/engine/issues/435)). Past 20,000
  corners a whole disc search spent most of its time simplifying the
  regions it erodes, about 12 s at 50,000 corners to leave out 16 of
  them. A region whose simplification would keep more than three quarters
  of its corners is now searched as built at once, as the rectangle
  search's coarse proofs already were, counted before anything is built.
  Where the room is the scope and every obstacle sure, both sides' free
  floor is one difference, and a witness is checked against the obstacles
  only where one lies within a millimetre of it. Round a 1 x 1 column
  toothed 0.5 mm deep, a whole search (radii 0.4, 1.0 and 1.6 m, release)
  took up to 0.46 s at 10,000 corners, 3.6 s at 20,000 and 21 s and
  250 MB at 50,000, and now 0.3 s, 0.9 s and 60 MB, and 4.5 s and 130 MB;
  a toothed room, whose witness check holds its 50,000-corner floor,
  still takes 0.2 s, 0.7 s and 4.1 s. The bound is raised to 50,000
  corners: at 100,000 a search takes 16 to 18 s, the overlay checking
  each large ring against itself once per difference or witness check,
  and a larger floor is still refused by name. Where a simplification is
  skipped the search reaches the verdicts it reached over the simplified
  regions; reports are byte-identical.

- **Free floors of up to 100,000 corners are searched for a disc**
  ([#445](https://github.com/axioval/engine/issues/445)). axiolid-overlay
  0.3.19 checks each ring against itself once, in time about its
  corners, instead of with every difference or witness check, in time
  growing with their square. A whole disc search (radii 0.4, 1.0 and
  1.6 m, release) round a 1 x 1 column toothed 0.5 mm deep took 4.5 s
  and 130 MB at 50,000 corners and 18 s at 100,000, and takes 0.55 s and
  120 MB, 1.1 s and 230 MB, and 2.3 s and 440 MB at 200,000; in a
  3 x 3 room toothed so, 4.1 s and 16 s before, 0.42 s and 210 MB at
  100,000 now. A disc wider than the floor it would erode, across the
  narrowest direction of the floor's convex hull, is no longer eroded:
  both erosions are empty, so the step is charged as before and taken
  empty. The overlay built such an erosion of a toothed room from nearly
  every tooth, in time and memory the search's budget does not count:
  7.3 s and 0.9 GB for a 1.6 m disc at 100,000 corners, 89 s and 16 GB
  for a 10 m one at 50,000. The bound is raised to 100,000 corners
  rather than removed: past some 50,000 corners the overlay's erosion of
  a room toothed along its walls, by a disc whose radius exceeds a third
  of its width, still builds from nearly every tooth (up to 7.7 s and
  0.9 GB at 100,000 corners, 15 s and 4.2 GB at 150,000 to 200,000), and a
  larger floor is still refused by name. Reports are byte-identical.

- **Findings name the facet an IDS states, and every property by the names
  it binds to** ([#375](https://github.com/axioval/engine/issues/375)).
  With `check --ids`, findings named the concepts the translation
  generated: `property ids:library.attribute-1 is "X1053", which
  matches no required pattern`, for what the IDS calls the attribute
  `Tag`. `property-exists`, `property-required`, `property-data-type`,
  `property-value`, the exact rows of `property-requirements` and the
  values `selector-conformance` names now show a property by the set and
  name it binds to in the checked object's source, and a property of a
  reserved set as the field it is: `attribute Tag is "X1053", …`,
  `property Custom_Model.Basis is "guessed", not one of the
  required values`, ``material [`Concrete`]`` (`attribute`, `type attribute`,
  `material <name>`, and `material` for `axioval:material.Names`). This
  holds for every definition package, not only IDS translations
  (`property axioval:example.ifc.Span` reads `property Pset_Kinds.Span`).
  `classification` names the requirement and what the object carries
  (`no classification meets the requirement (system Uniclass, code
  EF_30); classified as Uniclass EF_25_10`, `the object has no
  classification; required: …`). The IDS translation words its own
  messages and rule names as the facet: an enumeration as `one of Beton,
  Stahl`, an entity as `entity IFCWALL with predefined type SHEAR`. Rule
  ids (`spec<n>.facet<k>`), concept ids and every rule parameter are
  unchanged, so tools keyed on them keep working and a translation exports
  as before. Since a finding's identity is derived from its message, the
  findings whose text changed get new identities: BCF topics and decisions
  recorded against them before do not carry over and are listed as
  unmatched. The parity recordings of the `judges` case carry the new
  messages; only their `message` fields changed. See [IDS findings](docs/src/ids.md#findings) and
  [Names in messages](docs/src/concept-binding.md#names-in-messages).

- Moved to axiolid-mesh-compile 0.3.29 (with axiolid-brep-boolean 0.1.11
  and axiolid-reference 0.3.9) and axiolid-evaluate 0.3.17. The mesh compiler now bounds runs of
  sections whose frames it reads by quadrature (axiolid/kernel#316): a
  deck sectioned along an offset beside a polyline, or along an offset
  beside an ellipse, is measured where it was unmeasured with "certifies
  no bound". A deck along offsets by distances beside an ellipse is still
  unmeasured, now for the cell beside the mitre its widening offset makes
  (`stationed sections: a cell beside a mitred seam on a curved piece`),
  no longer for uncertified frames.

- Moved to ifc-geometry 0.29.0 and openbim-ifc 0.36.0, which builds on it.
  An `IfcEdgeCurve` without a p-curve is trimmed at its vertices and one
  whose `SameSense` is `.F.` runs from its end to its start
  (openbimrs/ifc#509), so an advanced B-rep whose line, circle or ellipse
  edges cover only part of their curve is compiled; B-spline and polyline
  edge curves that do not run vertex to vertex stay refused by name
  (openbimrs/ifc#525, axiolid/kernel#333). Trimmed, composite, offset and
  intrinsic curves come back as certified polylines (openbimrs/ifc#506).
  The engine named neither removed item (`GeometryError::PolylineUnsupported`,
  `compile::UnpolylinedCurve`); a remaining polyline refusal is
  `CompilationRefused` with the kernel's reason.

### Fixed

- **A clearance volume is decided beside objects that could not be measured**
  ([#423](https://github.com/axioval/engine/issues/423)).
  The Axiolid clearance assessment refused the whole volume as soon as any listed obstacle lacked a mesh,
  wherever it stands. It now leaves out an unmeasured obstacle whose
  declared bound or enclosing solid (grown by its deviation) is apart from
  the volume, as a placement search already did, reports a measured
  blocker whatever else is unmeasured, and otherwise refuses naming every
  unmeasured obstacle that could reach it and why. The placement scene names
  them all too, rather than the first. The rules map it to
  `IncompleteEvidence`, not `BackendUnavailable`. An object with no geometry
  at all and no declared reason still refuses as missing geometry.
  Recorded parity outcomes naming such an obstacle change: some become
  findings the refusal had masked. **Breaking** for code matching
  `FreeSpaceError` exhaustively: `FreeSpaceError` gains the variant
  `UnmeasuredObstacles`, carrying the new `UnmeasuredObstacles` struct
  (the objects the host declared unmeasured, each with its reason, in
  identity order, once each).

- **Spaces touching a wall are not reported as intersecting it**
  ([#425](https://github.com/axioval/engine/issues/425)).
  A partial overlap is an intersection only when its shared plan region
  holds a disc wider than the tolerance, so a hair-thin overlap along a tall
  wall reads as contact and no longer reports `over 0.0000 m2`.

- **Sums of coordinate products run about the body, not the world origin**
  ([#452](https://github.com/axioval/engine/issues/452)). The signed
  volume whose sign tells a closed body's outward faces (thickness, facade
  faces, height above, face distance, walking surfaces, drainage tops, a
  whole's opening pieces), the shoelace areas of plan pieces, hulls and
  polygons (vertical surfaces, walking surfaces, height above, convex
  plan regions, door leaves and swings, ramp ends) and the first moments
  behind plan centres (`polygon_moments`, walkable regions, placement
  seeds) summed `a · (b × c)` or `x₁y₂ − x₂y₁` about the world origin. At
  site coordinates (10⁵–10⁶ m) those terms reach 10¹² m² and 10¹⁸ m³, and
  their rounding exceeds a small body's area or volume, so a sign could
  flip and a centre leave its polygon. Each sum now runs about a corner
  of the body and moves a position back; a box of 4e-4 m³ and a plan of
  1e-3 m² 1e6 m and 5.6e6 m out keep their orientation and their volume
  and area within the rounding of placing their corners there. Reports on
  the public parity models and under the determinism gate are unchanged;
  one generated test building's report changes only where a room's
  farthest point is a tie between two corners equally far from its exits
  (3.5347 to 3.5446 m either way): plan centres now round differently, and
  the report names the corner at (37.50, 5.00) instead of (37.50, 0.00).

- **The measurement memo keeps its tables in the run's derivation store**
  ([#451](https://github.com/axioval/engine/issues/451)). Installing the
  measured-value providers gave a run's `MeasuredMemo` a second, fresh
  `DerivationStore` and put it in the run's services in place of the
  run's own, so measured values were kept for the whole run past
  `--keep-derivations` (`Runtime::with_kept_derivations`) and the memory
  budget's reclaiming, and `check --stats` (the derivation observer)
  listed none of them. The runtime now installs the memo over the store
  it enters, bounds, budgets and reports; `CapabilityRegistry::install_measured`
  outside a run still gives the memo a store of its own. Reports are
  unchanged byte for byte (the determinism gate, generated building and
  public models). Wall time and peak memory are unchanged within run to
  run noise on four threads: free-floor and clash rules over m07 4.3 to
  5.5 s and 0.93 to 0.98 GiB either way, over m13 30 to 34 s and 1.2 GiB;
  the routes case over m07 5.5 to 6.8 s and 0.4 GiB, over m13 23 to 25 s
  and 1.3 GiB.

- **Every plan overlay the Axiolid adapter builds is held to the overlay
  budget** ([#432](https://github.com/axioval/engine/issues/432), after
  #419). Walkable plans and band footprints, containment and support
  coverage, shelf lengths, envelope membership, plan sections,
  space-boundary coverage, effective coverage, circulation contacts and
  walkability's possible pieces and portal zones handed the overlay their
  operands directly, so an input of the same kind could still ask for
  gigabytes and abort the host. Their booleans and ring-soup unions now
  count the pairs of meeting edge boxes against the 4,000,000 of a plan
  overlay, and their disc morphologies against the 16,000,000 of a disc
  step, each admitted against the check's memory budget: past either, the
  measurement is refused by name before anything is built and the object
  is not evaluated. `LinearQuantityError` and `EnvelopeMembershipError`
  gain `OverBudget`, which rules read as `resource_limit`; measured
  values carry it as the new `PropertyResolutionError::ResourceLimit`,
  so a rule's expression form reads a resource limit as its capability
  does, never as an unavailable backend. A refusal
  depends on the operands alone, never on what was kept, and reports
  within the budgets are unchanged.

- **Geometry a plan names without the measured set is seen** (#448). An
  aggregate over a measured list (`{"kind": "measured"}`) and a grouping
  by compartments now make a plan's geometry demand everything, and
  `services_asked` any service, as a measured value does; before, an
  expression over a measured list, or a rule beside compartments, was
  checked again with every body, and could release a value its rules
  still read. `free-floor-circle` and `free-floor-rectangle` state the
  object frames their door swings read.

- **The Axiolid adapter asks about one object where it means one**
  (#448). A service asking whether one object's body is unmeasured asks
  about that object, never about every one, and
  `exact_boundary` asks about the object alone once the host registered
  an exact body, so a check meshing only its rules' bodies is no longer
  checked again with every body for those questions.

- **One unmeasured obstacle no longer takes the whole walkability
  snapshot down** ([#422](https://github.com/axioval/engine/issues/422)).
  An obstacle whose face cannot be triangulated (its boundary crosses
  itself) refused the snapshot, so `accessible-route` left every
  destination not evaluated (*no walkability snapshot*). An unmeasured
  obstacle the host bounds, by the closed solid it lies within or by the
  boxes of its authored corners, is now a possible obstacle inside that
  bound: sweeps avoid it, but no width bound or separation rests on it.
  A route that may pass through it is not evaluated, its reason naming
  the obstacle, and every other destination is decided as usual. Only an
  obstacle with no bound still refuses the snapshot. The snapshot names
  these obstacles (`WalkabilitySnapshot::possible_obstacles`, declared by
  a backend with `with_possible_obstacles`) and its locator ends in
  `:bounded-not-measured=<ids>`.

- **Curved walls whose openings abut are measured**
  ([#417](https://github.com/axioval/engine/issues/417)). A curved wall
  whose openings abut each other, one side reaching micrometres to just
  under a millimetre past its neighbour's, or reach just past the wall's
  ends, was unmeasured ("exact boolean with a point too close to a face
  boundary to classify"), so rooms beside it were left not evaluated by
  the turning-circle and free-floor rules, or decided around its uncut
  body. With axiolid-mesh-compile 0.3.28 the exact boolean is cut again
  at a finer tolerance and classifies such points exactly
  (axiolid/kernel#332), and the wall is measured within its certified
  deviation, under 1 mm.

- **A plan overlay too large to build is refused by name, never aborting
  the host** ([#419](https://github.com/axioval/engine/issues/419)).
  `counterpart-coverage` grew each cover triangle by a disc and handed the
  overlay the fans: a finely faceted beam's shadows, long and thin, then
  lie over one another along its whole length, and one sample's walls,
  beams and building element parts asked for 15 GB, whose failed
  allocation aborted the process and every check in it. Every plan
  overlay the Axiolid adapter's plan helpers build (footprints, overlaps,
  uncovered areas, elevations, zones and setbacks) now counts the pairs
  of edges whose boxes meet before it is built, and past 4,000,000 pairs
  it is not built. An uncovered area past the budget is measured again
  over the united footprints, the cover's union grown edge by edge, with
  the bracket widened by the overlay's snapping (locator `;united`): a
  6 m beam of 256 facets over another, which aborted at 4.5 GB, is
  measured in 0.1 s and 12 MB. Past the budget there too, the element is
  not evaluated, the reason naming the edges, the pairs and the budget,
  and every other element and rule keeps running. Grown triangles are
  handed over as fans from each corner, with fewer long edges, which
  halves the overlay's time and memory where it is still built.

- **A free-floor search too large to build is refused by name, never
  exhausting the host's memory**
  ([#434](https://github.com/axioval/engine/issues/434)). A
  free-floor-rectangle rule over a 116-space, 7-storey sample, densely
  tessellated obstacles in its spaces and an access path through the space
  beside each, ran for more than two hours on one core and grew to 29.7 GB
  until the kernel killed the host, losing every other rule's results. Each
  rectangle's Minkowski sum or erosion hands the overlay one hull per
  obstacle edge, and along a tessellated body every hull meets every other
  within the rectangle's reach: dense round tables in a 20 m hall eroded
  by a 1.8 m rectangle took 20 s and 9.7 GB for a single angle, and an
  angle search asks for one per interval. The Axiolid placement search
  now counts, before each step is built, the pairs of edges whose boxes
  meet in what that step hands the overlay: the hulls of a Minkowski sum
  or erosion by the rectangle or an octagon (past 2,000,000 pairs, about
  2 GB and 4 s), the 64-gon's hulls of the path's disc morphology, which
  maps the reach from the entrances and a circulation map's pieces (past
  16,000,000 pairs, whose hulls the overlay trims to about a tenth, about
  1 GB and 4 s), and the overlays between them (past 4,000,000 pairs, as
  in #419). A search also spends at most what 100 such steps would
  together, so a search whose every step passes cannot run for hours; a
  region the scene keeps is charged as it was when built, so what a
  search may spend depends on its request alone. Past either budget the
  space is not evaluated, its reason naming the step, its pairs and the
  budget, and every other space and rule keeps running: the hall above is
  refused in milliseconds. The public parity models and two private
  houses of 17 and 157 spaces are decided as before, byte for byte, their
  heaviest search spending 42 of the 100 steps.

### Security

- Moved to zip 9, rust_xlsxwriter 0.100 and openbim-bcf 0.6.1, past RUSTSEC-2026-0367, -0368
  and -0369 in zip 8's `extract`, which the engine does not call. An entry
  name that does not decode is now an unreadable archive.

## [0.7.0] - 2026-10-16

Clipped and curved bodies are measured. Every polygonal bounded half-space
clip is cut through the whole body it clips, whether aligned with or
oblique to its plane and for any boundary, and a curved wall with an
opening flush with its curved face is measured within a certified bound,
so the rooms beside it are decided. Free floors of up to 5,000 corners are
searched for a disc. The release moves to ifc-geometry 0.28 and the
matching Axiolid crates, whose types appear in the geometry API, hence
the minor version.

### Fixed

- **Space footprints that overlay 0.3.16 refused as zero-area are measured
  again** ([#415](https://github.com/axioval/engine/issues/415)).
  axiolid-overlay 0.3.16 refused some tessellated spaces with a corner an
  ulp off the chord across it (`free-space query unavailable: bracketed
  footprint: ZeroArea`), so free-floor and turning-circle checks on them
  went undecided. axiolid-overlay 0.3.17 skips a chord whose trimmed hulls
  would be zero-area slivers (axiolid/kernel#331) and gives 0.3.15's
  results bit for bit on those footprints, keeping 0.3.16's speed-ups.
  `tests/free_floor.rs` pins synthetic wedges of that kind as measured,
  with a bracketed area and a placed circle.

- **Bodies clipped by a polygonal bounded half-space oblique to its plane
  are measured, for any boundary**
  ([#404](https://github.com/axioval/engine/issues/404)). ifc-geometry 0.28
  lowers every `IfcPolygonalBoundedHalfSpace` to one clip along its
  `Position`'s Z (openbimrs/ifc#515), which the mesh and exact compilers
  both build (axiolid/kernel#321). A wall clipped under a sloped plane by a
  non-convex boundary, or by one with a circular arc, was refused as "not
  yet interpreted" and left unmeasured; it is now measured, the arc's
  cylinder wall within a certified bound. The gable wall of
  openbimrs/ifc#515 measures 49.999912042537 m³. The kernel still refuses
  by name a `Position` whose Z lies in the clip's plane, and a clip used as
  a union's operand, a boolean's first operand or a body's root. On the
  not-evaluated inventory corpus only one model holds polygonal clips
  (68): none of its bodies was refused for this reason before or after,
  and its report is byte-identical.

- **Bodies clipped by a polygonally bounded half-space are measured with
  the clip cut through the whole body**
  ([#412](https://github.com/axioval/engine/issues/412)). The mesh compiler
  cut an aligned `IfcPolygonalBoundedHalfSpace` only as deep as twice its
  boundary's extent, so a tall wall clipped within a small boundary was
  measured with a strip metres high that the clip removes, and a deviation
  that understated it. With axiolid-mesh-compile 0.3.27 the clip is sized
  from the solid it clips (axiolid/kernel#322, #325): such bodies, and
  opening voids, space-boundary surfaces and glazing items holding such a
  clip, are measured exactly as their clipped shape, for polyline,
  composite, indexed and arc boundaries alike.

- **Curved walls with openings flush with a curved face are measured**
  ([#403](https://github.com/axioval/engine/issues/403)). A curved wall
  less a niche flush with its inner face, an opening through its whole
  thickness, or one a unit in the last place off the face was unmeasured
  ("exact boolean whose kept faces do not sew into a solid"), leaving rooms
  beside it undecided or bounded by its uncut body. With
  axiolid-mesh-compile 0.3.27 the exact boolean reads the coincident faces
  as one surface within tolerance and reports that move
  (axiolid/kernel#324), and the wall is measured within its certified
  deviation.

### Changed

- **Free floors of up to 5,000 corners are searched for a disc again**
  ([#402](https://github.com/axioval/engine/issues/402)). axiolid-overlay
  0.3.16 erodes and dilates a region without building one hull per edge
  against every neighbour (axiolid/kernel#323): a toothed floor of 1,202
  corners takes about 0.3 s instead of 4.4 s and 1.7 GB. The disc-search
  corner bound of 0.6.1 is raised from 1,000 to 5,000 corners and kept
  only as a safety net, since a hole lined by dense sub-millimetre teeth
  still takes about 17 s at 5,000 corners; past it the search is refused,
  naming the count, as before. Free-floor circles, and the largest disc,
  on floors between the two bounds are decided rather than not evaluated.
  The overlay now drops vertices lying exactly between their neighbours
  from eroded and dilated regions; the point sets are unchanged.

- Moved to axiolid-model 0.3.14, axiolid-construct 0.3.19,
  axiolid-overlay 0.3.17 and axiolid-mesh-compile 0.3.27 (with
  axiolid-brep-boolean 0.1.10). The new
  `SolidOperation::BoundedHalfSpaceAlongZ` (axiolid/kernel#321) is read
  like a bounded half-space wherever the engine reads one.
- Moved to ifc-geometry 0.28.0 and openbim-ifc 0.35.0, which re-exports
  it. Its lowered graphs holding a polygonal clip are Axiolid wire format
  1.4; the engine leaves the wire format off and records no format
  version.

## [0.6.1] - 2026-10-16

Free-floor speed and coverage. The largest-shape bracket of 0.6.0 starts
from an estimate and takes two or three searches, disc searches run first
over regions simplified on their safe side, and a disc erosion past 1,000
corners is refused instead of exhausting memory: `free-floor-circle` is
again faster than in 0.5.0 and bounded in memory. Obstacles that cannot be
measured but have a certified enclosing bound (open meshes, bodies whose
openings the exact boolean refuses) count as possible obstacles instead of
leaving the space undecided. Additive only.

### Changed

- **Free-floor searches bound obstacles they cannot measure instead of
  leaving the space undecided**
  ([#401](https://github.com/axioval/engine/issues/401)). An obstacle with
  a certified enclosing bound is a possible obstacle within it: a witness
  avoids the bound, an absence is proven without it, and the locator names
  it (`:bounded-not-measured=<object>,…`). An open mesh whose pieces reach
  from the floor into the band (a sanitary terminal authored as an open
  shell) is bounded by the hull of its vertices, computed so that no vertex
  falls outside it, grown by its deviation and the coordinates' rounding;
  its closed pieces still surely occupy what they do. An unmeasured body
  is bounded by the closed solid the host encloses it in
  (`AxiolidGeometry::with_unmeasured_enclosure`): the CLI encloses a body
  whose difference the mesh compiler refuses (a curved wall less openings
  the exact boolean cannot cut) in the first subject of its differences it
  measures (`difference_subjects`; the gross body before its openings), and
  a part a whole's opening cannot be subtracted from in its uncut body. A
  search the bounds leave undecided says which obstacles were bounded
  rather than measured, and a failed free-floor finding lists them as
  perhaps taking floor. Without a certified bound the space stays not
  evaluated, as before. On a private multi-family house federated with its
  building-services model (116 spaces, meshed obstacles) not evaluated fell
  from 77 to 60 (8 spaces pass, 9 fail), and on a 157-space model from 34
  to 17 (all pass); the rule takes longer where it now searches (64 s to
  91 s, 66 s to 92 s). The public parity models are unchanged.

- **Free-floor circles are searched in a fraction of the time and
  memory** ([#400](https://github.com/axioval/engine/issues/400),
  [#394](https://github.com/axioval/engine/issues/394)). The bracket of
  the largest shape (#391) bisected the shape with up to 24 searches per
  failing space, each as costly as the decision. The free-space service
  now estimates the largest disc of a request's free floor
  (`FreeSpaceService::estimate_largest_disc`, `LargestDiscEstimate`; a
  hint, never evidence, refused by default), and the capabilities search
  the sizes it suggests first, so a bracket usually closes after two or
  three searches; at most 10 are asked. The Axiolid service estimates it
  as the pole of inaccessibility of the scene's clear floor, verifies a
  disc fitting there directly, asks the absence first where no disc of
  the radius is expected, and erodes regions simplified on the side each
  search may use them (sub-millimetre corners cut off for a witness,
  filled for an absence) before the regions as built. A disc morphology
  is refused by name past 1,000 corners instead of exhausting memory. On a
  private multi-family house federated with its building-services model
  (116 spaces, physical obstacles) the run fell from 322 s and 6.4 GB to
  64 s and 2.7 GB (0.5.0 ran out of 20 GB), on a 157-space model from
  144 s to 63 s (0.5.0: 108 s), and the house alone with default
  obstacles, out of memory at 16 GB before, now finishes in 86 s within
  5.9 GB. Fit and no-fit outcomes are unchanged; brackets move by a
  millimetre or two within their certified width.

## [0.6.0] - 2026-10-16

Federation, free floor and packages. A host can declare that one federated
model is derived from another, and the objects it copies are then
evaluated once: superseded objects are neither rule subjects nor clash
counterparts, and the report lists them. The geometry host matches copies
by GlobalId and certified surface distance. A failed free-floor shape now
names what blocks it, and how large a shape does fit; free-floor
obstacles default to physical objects, and tessellated bodies resting on
the floor no longer leave the rooms above unevaluated. Rule definitions
may fix parameters. The new `axioval-mcs` crate reads MCS package
archives, template libraries included. Units accept a parenthesised
denominator. The catalogue marks definitions that cannot compile. The
release is breaking for the engine, host and catalogue APIs.

### Changed

- **Faster free-floor searches over large scenes**
  ([#393](https://github.com/axioval/engine/issues/393)). A circle among
  more than 500 obstacle corners erodes the scope less the obstacles by the
  disc instead of dilating the obstacles by exact arcs, as rectangles do
  since #359, and the Axiolid free-space service keeps the last two
  placement scenes, so a space's repeated searches (undecided obstacles,
  entrance paths, the largest-shape bracket of #391) build them once. A
  157-space architecture model's `free-floor-circle` rule took 531 s with #391's
  bracket and takes 128 s (79 s before #391), outcomes unchanged. Tests pin
  that a large room with curved, tessellated furniture holds a shape with
  room to spare: a witness stands when its clearance to every tessellated
  body exceeds the body's chord deviation.

- **Free-floor rules without `obstacles` take only physical objects as
  obstacles** ([#392](https://github.com/axioval/engine/issues/392)).
  `free-floor-circle`, `free-floor-rectangle` and `free_placements` took
  every other object, so a space over the same floor (a gross-area or zone
  space, a duplicate) filled the band and failed nearly every room. The
  default is now the project's physical objects, as each source's type
  hierarchy maps its kinds: `TypeHierarchyService::nature` answers an
  `ObjectNature` (`Physical`, `Spatial`, `Void`, `Virtual`, `Abstract`),
  refusing by default (`TypeHierarchyError::Unmapped`); the IFC adapter maps
  every `IfcElement` but openings, recesses and `IfcVirtualElement` as
  physical, and spatial elements as spatial. An object whose nature cannot
  be told is an undecided obstacle: a witness stands, a proof of absence
  must hold without it. A rule with `obstacles` is unchanged.

### Added

- **The catalogue marks definitions that cannot compile**
  ([#398](https://github.com/axioval/engine/issues/398)). `axioval
  catalogue --definitions` listed a definition naming a capability this
  engine does not register as if it could be used, while `compile`
  refused it. Each listed definition now carries `available` (catalogue
  schema 1.8.0): `false` with `"unavailable": {"reason":
  "unknownCapability", "message": …}` for an unknown capability, or
  `signatureMismatch` for parameters that are not the capability's
  signature, decided by the same check `compile` binds a rule with. The
  definition is still listed and the rest of the library is unaffected, so
  a host disables it instead of offering a template that can never
  compile. The MCS `fixed-parameter` fixture in the golden catalogue is
  listed as unavailable: it leaves out the expression capability's
  optional `deviation` and `message`, which the engine's signature check
  requires.

- **Units in SI notation with a parenthesised denominator**
  ([#397](https://github.com/axioval/engine/issues/397)). `parse_unit`
  reads `W/(m·K)`, `W/(m²·K)` and `kg/(m·s²)` as the units `W/m·K`,
  `W/m²·K` and `kg/m·s²`, so a package writing a catalogue, table or
  literal unit as SI does compiles. Every form accepted before is
  unchanged; a repeated solidus (also inside the group), an unclosed,
  empty or nested group, a parenthesis anywhere but around the whole
  denominator and anything after the closing one are refused, naming the
  character's position. The unit grammar is documented under
  [Written units](docs/src/expressions.md#written-units).

- **A rule definition may fix parameters its instances may not override**
  ([#387](https://github.com/axioval/engine/issues/387), mirroring
  axioval/mcs#11). `ParameterDefinition::fixed` keeps every instance on the
  parameter's `defaultValue`, so a definition can carry its logic, such as
  an `expression` requirement reading the definition's other parameters,
  while instances state only values. A fixed parameter without a default
  fails compilation (`FixedWithoutDefault`), its default binds it whatever
  `required` says, and a rule instance stating it is refused
  (`FixedParameter`, `fixedParameter` in draft diagnostics, pointing at the
  parameter) with the MCS binder's message: `parameters [...] are fixed by
  definition '...'; instances may not state them, and changing them means
  forking the definition`. A fork, a definition under a new id, may change
  or unfix it. The flag is omitted when false, so existing packages bind
  and serialize byte-identically; the definitions JSON Schema gains the
  field. The authoring catalogue (schema 1.7.0) lists it with each
  package's definitions, so editors show such parameters read-only.
  `fixtures/fixed-parameter` holds the MCS contract's own example.
- **MCS package archives, template libraries included**
  ([#395](https://github.com/axioval/engine/issues/395)). The new crate
  `axioval-mcs` reads `.mcs` archives as the MCS reader does
  (axioval/mcs#12): the canonical ZIP container, the inventory, the archived
  manifest and the normalized packages, returned as the IR's packages with
  their table files loaded from the archive. The kind comes from the
  manifest: a `ruleset` archive carries its rule set and the definitions it
  binds, a `definitions` archive (a template library) carries definitions
  only, and its manifest's identity is that of exactly one of them. Refused,
  each as its own `McsError`: a definitions archive carrying a rule set, a
  ruleset archive without one, metadata naming another package than the
  manifest, unsafe, duplicate or oversized members, and any member the
  inventory does not state. `resolve_definitions` joins the definitions a
  rule-set archive carries with those a host supplies, refusing two
  different packages of one ID; an ID neither gives fails in the compiler as
  before. The CLI reads an archive (`.mcs`, or the ZIP magic) wherever it
  takes `--ruleset` or `--definitions`, so `check --ruleset rules.mcs
  --definitions library.mcs` reports what the same check with the JSON the
  archives carry reports; `--definitions` is no longer required, since a
  ruleset archive carries its own.

- **A failed free-floor shape says what blocks it and how far it misses**
  ([#391](https://github.com/axioval/engine/issues/391)). A
  `free-floor-circle` or `free-floor-rectangle` finding relates the
  obstacles and swept doors surely taking the space's floor, names those
  that may (`; perhaps also taken by …`), and reports the largest shape of
  the declared proportions the search can place, bracketed between a size
  placed (with its centre in model coordinates) and one proven absent, and
  the free floor's area: `NO_FREE_FLOOR_SPACE_FOR_CIRCLE: the largest free
  circle is between 1.117 m and 1.12 m across, centred at (…); required
  1.5 m; the free floor is 6.08 m²`. Each value is cited at full precision
  as exact evidence (`axioval:free-floor:<space>:largest=…`, `…:area=…`).
  `FreeSpaceService::measure_free_floor` (`FreeFloorEvidence`, refusing by
  default) measures the floor; the Axiolid service answers it from the
  placement scene. `free_floor_fit` gains the fields `obstacles`,
  `possible_obstacles`, `largest`, `largest_width`, `largest_length`,
  `centre_x`, `centre_y`, `centre_z` and `free_area`. Spaces that fit or
  are left open report as before. The free-floor region itself is not
  reported: the IR has no geometry a finding could carry it in.

- **Objects a federated source copies from another are evaluated once**
  ([#390](https://github.com/axioval/engine/issues/390)). A host declares
  objects superseded with `EvidenceSession::with_superseded`
  (`axioval_ir::Superseded`: object, superseding object of another source,
  and a `SupersessionReason`: a stable kind, `by-id`, `by-geometry` or
  `declared` for the host's own judgement, and its text, reported
  verbatim). A run evaluates a superseded object only through the object
  superseding it: it is no rule's subject or counterpart, rule summaries
  and the BCF, spreadsheet and HTML outputs count only evaluated objects,
  and `Report::superseded` lists each with its superseding object and the
  reason. The declaration fails closed (unknown objects, an object
  superseding itself or one of its own source, an object superseded twice,
  chains and cycles are refused). Without one a report is byte-identical.
  `axioval-host-ifc-axiolid` matches derived sources for it:
  `Options::with_derived_from(derived, original)` with
  `with_derived_matching` (`Matching::ById`, by `GlobalId` and class with
  the body confirmed, or `Matching::ByIdOrGeometry`, which also pairs an
  object by its body alone when exactly one object of each side matches)
  and `with_derived_tolerance` (1 mm by default). Bodies are compared in
  the shared world frame by bounds, area and certified volume within the
  tolerance and each mesh's deviation as a pre-filter, and confirmed only
  by the surfaces' certified Hausdorff distance within the tolerance: the
  geometry service's between exact bodies, otherwise the kernel's
  certified mesh distance widened by both chord deviations; never by
  representation or triangles. An object whose identity cannot be
  established stays evaluated. `GeometryReport::superseded` names each pair
  and how it was matched (`by-id`, `by-geometry`), and
  `GeometryReport::derived_unmatched` counts the rest by cause. The CLI
  takes `check --derived-from DERIVED=ORIGINAL`, `--derived-match` and
  `--derived-tolerance`, and shows both in the result and the summary.

### Changed

- `axioval-host-ifc-axiolid`'s `Options` is no longer `Copy`: it holds the
  derived-source declarations. Clone it to attach twice.

### Fixed

- **MCS member names collide exactly as the MCS reader folds them**
  ([#395](https://github.com/axioval/engine/issues/395)). `axioval-mcs`
  approximated `str.casefold()` by upper- then lowercasing, so `STRAẞE.txt`
  and `strasse.txt` did not collide; it now applies full Unicode default case
  folding after NFC (`caseless`, Unicode 16), which agrees with Python 3.13's
  `casefold()` on every code point Unicode 15.1 assigns.

- **Curved slabs whose top is a floor no longer leave the rooms above
  undecided** ([#393](https://github.com/axioval/engine/issues/393)). A
  tessellated body's flat top was read as possibly its chord deviation
  higher unless its exact boundary was certified, so a curved building's
  floor slab, or a round column or wall of the storey below, reached 1 mm
  into every room's free-floor band and left the room not evaluated as
  "placement evidence is not exact and reviewable". The geometry bridge
  now certifies every tessellated body's height where its construction
  states it exactly, whatever its plan outline
  (`axioval_axiolid::certified_vertical_extent`): an extrusion whose
  profile plane is horizontal after its placements spans its two caps,
  a difference or clip lies within its subject's, a union spans its
  members' and a whole its parts'. `AxiolidGeometry::with_vertical_extent_bounds`
  registers it where it agrees with the mesh, combined with the exact
  boundary's extent bounds (`with_extent_bounds` now combines rather than
  replaces). A body whose certified top is at or below the floor is out of
  the band; a duct or stair crossing up through the floor still blocks
  within its own footprint; a body whose height nothing certifies (a
  horizontal pipe's round top on the floor, without its exact boundary)
  stays undecided as before.

## [0.5.0] - 2026-10-15

Context and measurement. Rules can now read location-dependent context
(terrain, zoning plans, cadastral parcels, design data, results of
external calculations) as traceable stated values, and new measured
values, measured members and expressions cover roofs, networks, drainage,
material layers, setbacks and walks up to an object. The IFC geometry
bridge is published as a host library (`axioval-host-ifc-axiolid`, through
the facade's `ifc-geometry` feature), with a declared shared frame for
federated models; openings are measured as the solids of their voids; a
run can report how long each rule took; and `keyed-limit` judges at a
bound without moving nearby values onto it, converting stated units as
the decimals they state. The release is breaking for the engine,
adapter and report APIs.

### Added

- **How long each rule took**: with `Runtime::with_rule_timings()`
  (implying `with_rule_summaries()`), every rule summary of a rule that
  ran carries a `timing` (`axioval_ir::RuleTiming`): the wall time spent
  evaluating the rule and the part of it spent in the host services it
  called, per service with its calls (`ServiceTiming`: proximity, metric
  routing, free space, plan area and every other geometry service, timed
  at the service handle). The object count is the summary's `checked`.
  Timings are diagnostics: the field is absent without the option, and
  `RuleSummary` equality and ordering ignore it, so findings, identities
  and reports compare equal with or without them. The CLI's
  `check --rule-timings` writes them into the result and lists the slowest
  rules in the summary; `--timings` stays on stderr
  ([#389](https://github.com/axioval/engine/issues/389)).

- **A declared shared frame for federated models**: a host can declare
  that every model shares the first model's frame as delivered
  (`axioval-host-ifc-axiolid`'s `Options::with_declared_shared_frame`, the
  CLI's `check --geometry --declare-shared-frame`). A model whose file
  states no frame to compare (only a `Plan` or `Design` context, or a map
  conversion on one side only) or states it ambiguously is then measured in
  the first model's frame instead of left unmeasured. Models whose stated
  frames differ beyond the tolerance, or whose coordinate systems cannot be
  read or compared, stay unmeasured: the declaration covers missing
  statements, never contradicting ones. `GeometryReport` and the result's
  `geometry` record name every model measured on the declaration
  (`declared_frame_sources`, additive), stderr notes each and the summary
  counts them, so the alignment reads as declared, not read. Off by
  default, with results unchanged
  ([#382](https://github.com/axioval/engine/issues/382)).
- **Openings measured as the solids of their voids**: an opening occupies
  no material and stays bodiless, so it never clashes, supports, obstructs,
  bounds a space, faces outside or blocks a route. Where a rule names it,
  it is now measured as the solid of its void: `distance` and
  `containment` measure their subjects and counterparts through the
  proximity handle's new view measuring voids
  (`ProximityServiceHandle::with_voids` and `measuring_voids`), so a duct
  crossing an opening is at distance zero from it, one beside it at its
  separation from the void, and a duct is contained in an opening by the
  volume it shares with the void; `extent_z`, `extent_x`, `extent_y`,
  `bottom`, `top` and `body-extent` of an opening are its void's, so
  provisions for voids can be selected by size. `clash`, `clash-matrix`
  and every other capability keep refusing an opening as occupying no
  material. The Axiolid adapter registers voids beside bodies
  (`AxiolidGeometry::with_void`, `with_tessellated_void`,
  `with_unmeasured_void`, `AxiolidProximityService::measuring_voids`),
  evidence about one carries `;void:<opening>`, and the IFC geometry
  bridge registers every opening's void it already meshed
  (`GeometryReport::voids`). In the public parity corpus the one opening,
  #80 of `bs-ifc4-wall-with-opening-and-window.ifc`, is now decided by
  `containment-cover` (its void lies in no wall's material), so its wall
  #45 holds no inner element and fails the rule instead of being not
  evaluated ([#383](https://github.com/axioval/engine/issues/383)).
- **The IFC geometry bridge as a library for hosts**: the bridge
  `check --geometry` runs, which meshes IFC bodies with `ifc-geometry` and
  registers them as the Axiolid geometry services of an IFC session, is the
  new crate `axioval-host-ifc-axiolid` in a host layer (`crates/hosts/`),
  instead of private code in the CLI. Its API is `attach(session, &models,
  options)`, with `Options`, `ModelBytes`, `GeometryReport` and `ModelData`
  as the CLI used them: one model or several federated ones (one geometry
  set, services bound to every snapshot, each source's coordinate system
  checked against the first's) and models placed far out measured about a
  local origin ([#372](https://github.com/axioval/engine/issues/372)). With
  `Options::keep_meshes`, `GeometryReport::meshes` holds each meshed
  object's triangles in model coordinates (`KeptMesh`) for a viewer to
  reuse. The facade's new `ifc-geometry` feature re-exports it as
  `axioval::ifc_geometry` (with `ifc`), so a host takes one dependency and
  inherits the pinned Axiolid and IFC geometry versions. The CLI is its
  first consumer, with unchanged results; its unit tests moved with it. The
  architecture gate allows exactly the host layer to depend on both the IFC
  and the Axiolid side
  ([#376](https://github.com/axioval/engine/issues/376)).
- **Glazing ratio per door leaf, from geometry**: `keyed-limit`'s
  `glazing-ratio` takes `glazing_ratio_per` (`door`, the default, or
  `leaf`). Per leaf, a fraction the door states is still its one value;
  otherwise each leaf's share is measured from the door's body, the items
  styled as or associated with a transparent or glass material assigned
  to the leaf whose extent along the door's width holds them, over the
  leaf's width times the body's height, and every failing leaf is named in
  one finding (`glazing ratio of leaf 2 of 2 (measured) is 0; required at
  least 0.2 …`). Only a door stating nothing to measure (no leaves, no
  body) takes its type's default. A leaf whose glazing cannot be told
  apart from the frame, or a pane straddling its edge, is not evaluated,
  never read as unglazed. New: the engine's `LeafGlazingService`
  (`DoorGlazing`, `LeafGlazing`), `AxiolidLeafGlazingService` over
  host-supplied `GlazingItems`, the IFC adapter's `GlazingReader`
  (`ItemGlazing`) and the measured member list `leaf_glazing`; with
  `--geometry` the CLI reads a door's body items on its first request. The
  capability's outside contract gains the optional parameter, and
  `limited_values` lists the `object-frame` and `leaf-glazing` services
  ([#205](https://github.com/axioval/engine/issues/205)).
- **Walks up to an object**: `MetricRouteRequest::approaching` asks for a
  walk up to the destination's object rather than onto its point, which
  may lie inside the object's own body (a wall-hung extinguisher): the
  body's walk to where it stands next to it plus the straight reach from
  there to the point. Its lower bound and a `Blocked` verdict are measured
  with the object's own body left out of the obstacles, so `Blocked`
  still means no such walk exists. A backend answers it only if
  `approaches_objects()` says so (the default refuses);
  `AxiolidMetricRoutingService` does, on one level. The walking reach of
  `sum_within`, `min_within`, `max_within` and `mean_within`
  (`measure=walking`) walks up to every counterpart, so an extinguisher
  hung on a wall 12 m along a corridor counts surely within a 15 m walk
  and surely not within a 10 m one, where it stayed undecided before
  ([#361](https://github.com/axioval/engine/issues/361)).
- **Location-dependent design data as context**: a GeoJSON zone's
  feature states values under `properties.values` (text, a plain number
  or `{"value", "unit"}` quantity; the zoning plan's neutral keys keep
  their dimension; `ZoneValue::Text` and `ZoneValue::Quantity`), so a snow
  or wind load zone map is a zone file of one kind. The expression node
  `zone` (`zone` or `standsIn`, optional `value`) reads what the zone
  named, or the zone of the kind the object stands in, states, of any
  type and cited as the zone's statement (without `value`, the zone's
  id), so a zone map's class is a `lookup` key; an object that may stand
  in several zones or in none is not evaluated. A catalogue declaring
  `ranges` (`CatalogueRanges`: its `from` and `to` columns) states its
  entries per range of a position, such as a design speed per station
  range of an alignment, and the `catalogue` node reads one `at` a
  position (`Catalogues::read_at`), composing with the measured
  `station`: a station reaching ranges of different values, or no range,
  is not evaluated, never the nearest range's value
  ([#324](https://github.com/axioval/engine/issues/324)).
- **Results of external calculations as traceable stated values**: a
  catalogue whose declaration adds `results` (`CalculationResults`:
  the `method`, `report`, `date` and `revision` columns) holds the results
  an external calculation computed, such as R'w per wall keyed by its
  `GlobalId`, and is supplied and read like any catalogue. An entry is
  read only where it states all four and its revision names the checked
  model's: the SHA-256 of the model file (`sha256:<hex>`) or a revision
  the host states (`ModelRevision`, `ExecutionPlan::supply_model_revision`,
  `check --model-revision [DOCUMENT=]REVISION`). A result computed on
  another revision is stale and one without provenance untraceable:
  reading either is not evaluated, never a value of another model, and
  `ExecutionPlan::stale_results` lists them, which `check` reports as the
  integrity warnings `calculation-result-stale` and
  `calculation-result-untraceable`. A value read cites its provenance
  (`…#entry=<key>;method=…;report=…;date=…;revision=…`)
  ([#323](https://github.com/axioval/engine/issues/323)).
- **Drainage to outlets**: `undrained_area;outlets=<objects>[;
  minimum_fall=<ratio>]` is the plan area of an object's top whose water
  reaches none of the outlets (drains, gutters), 0 m² where it drains, and
  `drainage_path` the longest path water runs along the surface to an
  outlet's footprint, `null` where nothing drains.
  `ProximityService::measure_drainage` (`DrainageRequest`,
  `DrainageEvidence`, `DrainagePath`) refuses by default; the Axiolid
  adapter traces water down each face's steepest descent, along valleys
  and on from vertices, keeping every way it may take where a direction is
  undecided, until an outlet's convex footprint takes it, it leaves over
  the border or it rests in a hollow, on a level edge or on a face falling
  less than the minimum. Undecided faces and tessellations widen the
  undrained area's upper bound, never the drained part. A roof falling to
  two drains with a dished area between them reports the 40 m² dish; the
  same falls without it drain
  ([#335](https://github.com/axioval/engine/issues/335)).
- **Zoning plans as context**: `ContextZones::read_xplan_gml` (through
  `read_gml` for a document rooted in `XPlanAuszug`, so `check --zones
  0.05=plan.gml`) reads the regulating areas and lines of an XPlanGML
  subset: `BP_BaugebietsTeilFlaeche` as `use-area`,
  `BP_UeberbaubareGrundstuecksFlaeche` as `buildable-area`,
  `BP_BaugrenzeLinie` as `building-limit` and `BP_BaulinieLinie` as
  `building-line`, passing over the plan, its sections and presentation
  objects and refusing any other feature by name. Areas carry their stated
  values (`ZoneValue`, `ContextZone::values`) by neutral keys: the
  least and greatest coverage ratio (GRZ) and floor area ratio (GFZ), the
  full storeys, the roof pitch and the eaves, ridge and top heights above
  the terrain, each required, least or greatest. The measured values
  `zone_value`, `zone_length` and `zone_angle` (`zone=<id>` or
  `stands_in=<kind>`, `value=<key>`) read them as stated and cited
  (`…;value=<key>;stated=<element>`): a value the plan does not state is
  `null`, one stated above another height reference or twice differently
  is not evaluated, never defaulted. A building's GRZ on its own parcel
  compares with the one the use area it stands in states
  ([#321](https://github.com/axioval/engine/issues/321)).
- **Cadastral parcels as context**: `ContextZones::read_cadastre_gml`
  (and `read_gml`) reads the parcels and public traffic areas of a
  cadastral GML subset as context zones: `AX_Flurstueck` as `parcel` by
  its `flurstueckskennzeichen`, `AX_Strassenverkehr`, `AX_Weg` and
  `AX_Platz` as `street`, `way` and `square` by `gml:id`, each its
  `position` area, over a GML 3 geometry subset of straight segments in a
  reference system read easting first (ETRS89 / UTM or `axioval:model`).
  Every other feature, geometry or reference system is refused by name,
  never skipped or approximated, and the accuracy is the caller's:
  `check --zones 0.05=alkis.xml`. The zone values of an object
  (`zone_area`, `zone_inside_area`, `zone_outside_area`, `zone_distance`,
  `setback_outside_area`) take `stands_in=<kind>` in place of
  `zone=<id>`: the one area of that kind the object surely stands in,
  never picked where it straddles, stands in several or in none. The
  member list `zone_neighbours` lists the areas beside such a zone
  (`zone`, `kind`, `area`), sure where their stated boundaries share a
  stretch. `check` records per model whether each file's reference system
  and coordinates match it (`zone_files[].placements`, warnings
  `zone-reference-mismatch` and `zones-apart-from-model`) and warns of a
  kind no file states (`zone-kind-not-supplied`). `ContextZone::try_new`,
  `ContextZones::format`, `placed_extent`, `SuppliedZones::of_kind` and
  `all` are public; `ZoneReads::kinds` lists the kinds read
  ([#319](https://github.com/axioval/engine/issues/319)).
- **Material layers**: the member list `layers;spaces=<kinds>` lists a
  wall's, roof's or slab's material layers as its source states them,
  inside first, each with `layer`, `index` (the source's order),
  `position` (from the inside), `material`, `layer_name`,
  `layer_category`, `thickness`, `from_inside`, `ventilated` and
  `priority`. The inside is the face beside which spaces of the named
  kinds lie when none lies beside the other, placed by geometry
  (`axioval:derived.adjacent-across`), and the layers' stated direction
  decides which layer faces it; a partition with rooms on both faces, a
  wall beside no room or a layer set without a usage leaves `position`
  and `from_inside` not evaluated with the reason, never ordered by a
  guess, while every stated field stands. A sum of `thickness / λ` with λ
  from a catalogue gives the U-value with Rsi and Rse as rule parameters:
  15 mm lime plaster, 175 mm clay brick and 140 mm foam board read
  0.2269 W/(m²·K), and a layer whose material the catalogue lacks leaves
  it not evaluated. `MaterialLayerService` (`MaterialLayers`,
  `MaterialLayer`, `LayerDirection`, `LayerAxis`, `LayerSense`,
  `MaterialLayerError`) states the layers, routed by source in a
  federation; the IFC adapter answers it from `IfcMaterialLayerSetUsage`
  and `IfcMaterialLayerSet` and refuses any other material by name.
  `across_face` reads an `adjacent-across` edge's face with its outward
  normal. `axioval:material` is unchanged
  ([#334](https://github.com/axioval/engine/issues/334)).
- **Setback areas**: the measured values `setback_depth`, `setback_area`,
  `setback_outside_area` (`zone=<id>`) and `setback_overlap_area`
  (`others=<objects>`) of a wall, each taking
  `terrain=original|finished;factor=<n>[;minimum=<m>][;roof=<kinds>;roof_share=<n>]`.
  The depth is `factor` × the wall's top above the mean terrain along its
  outline, plus `roof_share` of the rise of the `roof` objects standing
  over it, at least `minimum`: an interval, the terrain's accuracy
  widening it. The setback is the wall's footprint swept straight out by
  the depth along every plan direction its steep faces look outside, less
  the footprint; its part outside a context zone holds every boundary the
  zone's accuracy allows, and its overlap with other walls' setbacks
  (other buildings' included) names the walls overlapping. A wall whose
  outward side is undecided, a tessellated wall, no terrain or an
  unplaced zone leave the value not evaluated; an internal wall has no
  setback, exactly. Of a building 6 m high on a terrain known to 5 cm,
  the south wall's setback reaching 6 m crosses its parcel's edge 5 m in
  front and is found with 10 ± 0.5 m² beyond it; a second building 8 m
  away overlaps it by 24 ± 0.6 m², found on both walls.
  `PlanAreaService::measure_setback` (`SetbackRequest`, `SetbackStrip`,
  `SetbackDirection`, `SetbackOther`, `SetbackArea`) refuses by default;
  the Axiolid adapter sweeps the plan triangles and answers with the plan
  overlay. A check reading a setback value warns `terrain-not-supplied`
  for a ground no `--terrain` supplies
  ([#326](https://github.com/axioval/engine/issues/326)).
- **Context zones**: parcels, zoning areas, building limits and building
  lines supplied beside the model (`check --zones zones.geojson`, a
  GeoJSON feature collection naming its reference system, each zone with
  an id, a kind, a stated accuracy and a polygon or line; recorded in the
  result's `zone_files`). A zone stated in a map system is placed through
  the model's map conversion only where the transform is established, else
  not evaluated. The measured values `zone_inside_area` and
  `zone_outside_area` measure an object's footprint inside and outside a
  zone, `zone_distance` its least plan distance to a zone's line or
  boundary, `zone_area` the zone's area, and the project values
  `zone_footprint_area` and `zone_floor_area` the union and the sum of
  selected elements' footprints in it, for GRZ and GFZ. Areas hold every
  boundary the zone's accuracy allows, so a footprint straddling it is
  never surely inside. A building crossing its building limit by 0.3 m
  along 8 m measures 2.4 m² outside; two buildings of 80 and 30 m² on a
  600 m² parcel give a GRZ of 0.18. `PlanAreaService::measure_zone_area`
  (`ZoneAreaRequest`, `ZoneArea`, `PlanPolygon`) refuses by default; the
  Axiolid adapter answers it with the plan overlay. The integrity warnings
  `zones-not-supplied` and `zone-not-supplied` name zones the rules read
  and no file states
  ([#327](https://github.com/axioval/engine/issues/327)).
- **Measured values**: `above_terrain;terrain=original|finished;of=point|bottom|top|level`
  is the height of an object's placement origin, lowest or highest point,
  or level above the mean terrain along an outline (`reference=mean`, the
  default) or above the terrain beneath the point (`reference=beneath`,
  `of=point` only), and
  `mean_terrain_height;terrain=…[;outline=<kinds>][;outline_path=<steps>]`
  the mean terrain elevation along the outline of the object's footprint,
  or of the union of the outline objects' footprints. Both are intervals
  including the terrain's stated accuracy. On a terrain rising 10 %, stated
  to 0.05 m, a building's highest floor level 106.5 m stands 6 ± 0.05 m
  above the mean of 100.5 m along its slab's outline; a building beyond the
  terrain is not evaluated, naming the point outside it, and so is a
  ground not supplied. A terrain in map coordinates is placed through the
  source's map conversion through `MapPlacement` (`MapPlacement::of`,
  `MapPlacementRefusal`, `same_reference_system`), which context zones now
  share: refused where the source states none, states its map unit
  inexactly, does not state its world frame as the identity, scales by
  more than 0.1 %, or maps onto another named reference system.
  `PlanAreaService::measure_footprint_outline` (`FootprintOutline`) traces
  the outline, refused by default; Axiolid answers it from the overlay's
  union. `terrain_kinds_read` lists the grounds a plan reads, and
  `check` warns of one not supplied (`terrain-not-supplied`)
  ([#325](https://github.com/axioval/engine/issues/325)).
- **Terrain as context**: a terrain surface is read beside the model, the
  original and the finished ground each served on its own.
  `TerrainService` (`surfaces`, `measure_elevation`,
  `measure_mean_elevation`, the latter refused by default) answers
  `TerrainPointRequest`s and `TerrainOutlineRequest`s with
  `TerrainElevation` intervals widened by the surface's stated vertical
  accuracy, which the handle holds every answer to; a plan point outside a
  surface is refused by name (`TerrainError::Outside`) and one it folds
  over (`Folded`), never answered from the nearest edge. `TinTerrain`
  serves triangulated `TerrainSurface`s, which
  `TerrainSurface::read_landxml` reads from LandXML (one `TIN` surface,
  `northing easting elevation` points, invisible faces left out, the stated
  linear unit, the named coordinate system); LandXML states no accuracy,
  so the caller must, and none is ever assumed. `Runtime::with_terrain`
  installs a terrain in every run. `check --terrain
  KIND@ACCURACY=FILE[#SURFACE] --terrain-in model|map` supplies one per
  ground and records each in the result's additive `terrain_files`
  ([#320](https://github.com/axioval/engine/issues/320)).

- **Measured values**: `alignment_vertical_curvature` and
  `alignment_vertical_radius` read the gradient line's curvature in its
  vertical plane (`z'' / (1 + z'^2)^(3/2)`, positive in a sag) and its
  unsigned radius at an object's station, and `max_along`, `min_along` and
  `rate_along` take `of=vertical_curvature`. A crest of R = 5000 m
  measures 5000 m at its midpoint within the bound of the located
  station. A constant gradient is exactly zero and its radius not
  evaluated, as `alignment_radius` is on a straight.
  `AlignmentParameter` gains `VerticalCurvature`; the CLI bounds it from
  the elevation laws the profiles read
  ([#337](https://github.com/axioval/engine/issues/337)).
- **Measured members**: `alignment_elements;layout=horizontal|vertical`
  lists an alignment's plan or gradient-line elements in order, each with
  its `index`, `kind` (`straight`, `arc`, `clothoid`, `transition`,
  `parabola`, `other`), `type`, stations, length, curvature and radius at
  both ends, one `radius`, a clothoid's `clothoid_parameter`
  (`A^2 = L / |k_end - k_start|`) and a vertical element's gradients, so
  `pairs` by `index` relates consecutive elements: a clothoid from
  straight into 500 m over 100 m has A = 223.6 m. A straight end's radius
  and every value derived from an end the source states no curvature for
  (a vertical clothoid) are not evaluated, never defaulted.
  `AlignmentService::measure_alignment_elements`
  (`AlignmentElementsRequest`, `AlignmentElements`, `AlignmentElement`,
  `ElementEnd`) refuses by default; the CLI reads the IFC4X3 layouts' segments
  ([#337](https://github.com/axioval/engine/issues/337)).
- **Expressions**: material and product catalogues are read as stated
  values. A ruleset declares a catalogue's shape under `catalogues`
  (`CatalogueDefinition`: a text `key` column and the file's columns, as
  a table file declares them); the host supplies its entries at check
  time, a CSV file or an xlsx sheet with the catalogue's version
  (`ExecutionPlan::supply_catalogue`, `SuppliedCatalogue`, `check
  --catalogue CATALOGUE[@VERSION]=FILE[#SHEET]`, recorded in the result's
  `catalogue_files`). The expression node `catalogue` reads the `column`
  value of the entry whose key equals its text `key` exactly, such as a
  material's λ by its name, typed by the column's declaration and cited
  as the catalogue's statement (`axioval:catalogue;id=…;version=…;
  sha256=…#entry=…`), never the model's. An empty cell and a `null` key
  are `null`; a key no entry has, and a catalogue given no entries, are
  not evaluated, the reason naming the key, never defaulted
  (`catalogue-not-supplied` in the CLI's integrity). The authoring
  catalogue lists the node (schema 1.5.0)
  ([#322](https://github.com/axioval/engine/issues/322)).
- **Measured values**: `available_sight_distance;station=<m>;eye_height=<m>;
  target_height=<m>[;eye_offset=<m>][;target_offset=<m>];range=<m>[;step=<m>]
  [;obstacles=<kinds>]` is how far ahead along an alignment, in plan
  distance up to `range`, a target stays in view from an eye at a station:
  the sight line to every nearer target must stay above the gradient line
  in the developed profile and clear of the selected bodies. It is proven
  clear up to its lower bound and proven blocked at its upper one; an
  obstruction neither cleared nor proven blocking widens it, and an
  unmeasured obstacle refuses it. Terrain counts only as a selected body.
  On a parabolic crest of radius 3000 m an eye 1 m and a target 0.15 m
  high measure the closed-form 107.46 m; a wall inside a curve ends the
  view at its nearest corner. `AlignmentService::measure_sight_distance`
  (`SightDistanceRequest`, `SightDistance`, `SightObstruction`) refuses by
  default; the CLI answers it, and the Axiolid adapter's `SightObstacles`
  clears or proves blocked a sight line between two points
  ([#340](https://github.com/axioval/engine/issues/340)).
- **Measured values**: `height_above_surface;surface=<objects>[;edge=top|bottom]`
  is the least vertical distance from an object's faces looking up (or
  down) to the nearest selected surface beneath them, over the whole
  edge: a level upstand 0.15 m above a sloped roof at one end and 0.12 m
  at the other measures 0.12 m. No surface beneath, or part of the edge
  over none, an undecided object that may lie beneath and a tessellated
  body are not evaluated. `ProximityService::measure_height_above`
  (`HeightAboveRequest`, `HeightAboveEvidence`, `HeightAbove`) measures
  it; Axiolid clips the surfaces' faces to the edge's in plan and checks
  their plan cover with the overlay
  ([#331](https://github.com/axioval/engine/issues/331)).
- **Measured values**: `cover;host_path=<steps>[;faces=top,side,bottom]`
  is the least distance from an embedded object, over its whole body, to
  the chosen faces of the one host the path reaches (a bar's concrete
  cover to its slab), from the proximity service's signed face distance;
  leaving a class of faces out ignores those the object passes through.
  A bar 35 mm above the soffit measures 35 mm, one falling to 25 mm at
  its end the 25 mm. No host is `null`; several hosts, a body not wholly
  inside its host (never a negative cover) and a tessellated host are not
  evaluated ([#341](https://github.com/axioval/engine/issues/341)).
- **Measured values**: `envelope_area;elements=<objects>[;toward=north|
  east|south|west]` is the project's envelope area, the summed area of the
  elements' faces looking outside, all of them or those looking within
  45° of a compass direction from true north; by element kind it is, say,
  the window area facing south. `envelope_volume` is the volume those
  faces enclose together, by the divergence theorem, refused where they do
  not close (every stretch of every edge must meet a face beyond it);
  `compactness` is A/V, per metre. A box building 10 × 8 × 4 m measures
  304 m², 320 m³ and 0.95 per metre, its two south windows 6 m².
  `FacadeAreaService::measure_enclosed_volume` (`EnclosedVolume`) refuses
  by default; the Axiolid adapter answers it
  ([#333](https://github.com/axioval/engine/issues/333)).
- **Measured values**: `azimuth` and `tilt` read which way an object
  faces: the compass direction of the outward normals of its faces
  looking outside, clockwise from true north as the source states it (or
  `reference=project_north`), and their angle from straight up, of the
  one direction surely holding the most area. `obstruction_angle;
  obstacles=<objects>[;sector=<degrees>]` is the greatest elevation above
  the horizon of the obstacles strictly in front of those faces' centroid
  within the sector: a south-facing window measures an azimuth of 180°, a
  tilt of 90°, and 26.57° to a block rising 10 m above it 20 m in front.
  An object looking out both ways (no room declared behind a window) is
  not evaluated with the reason, and so is a level face's azimuth.
  `FacadeAreaService::measure_facade_faces` lists an object's outward
  faces of any slope (`FacadeFaces`, `FacadeFace`, `FacadeFaceSide`), and
  `SightService::measure_sky_obstruction` measures the elevation
  (`SkyObstructionRequest`, `SkyObstruction`); both refuse by default,
  and the Axiolid adapter answers both
  ([#332](https://github.com/axioval/engine/issues/332)).
- **Measured values**: `rate_along` reads how fast `of` changes along an
  alignment per metre of plan length: the derivative at `station` (both
  one-sided derivatives where two laws meet there), or with `over` the
  change to the station that much further on over the plan length
  between. `max_along` and `min_along` take `rate=true` for the steepest
  and flattest rate over a range, the pieces whose rate may reach it named
  as the stations. A linear cant transition from 2.5 % to 6 % over 50 m
  measures 0.07 % per metre; `AlignmentProfile` gains `rates`,
  `difference_rate` and `rate_extreme`
  ([#338](https://github.com/axioval/engine/issues/338)).
- **Measured values**: `max_along` and `min_along` read the greatest or
  least `gradient`, `curvature`, `cant` or `cant_ratio` of an alignment
  from station `from` to `to` (all of it without them). They read a
  station profile, `AlignmentService::measure_alignment_profile`: pieces
  stating their values at both ends and a rate interval holding every
  derivative between, the certificate that bounds the value between
  samples. Where the rate keeps one sign (linear gradients over parabolic
  vertical curves, clothoids, every cant transition) the extreme is read at
  a piece's end exactly; elsewhere it is bounded where the rate lines from
  both ends meet, `step` sampling the law more finely. The evidence names
  the stations where the extreme may be attained: a 6.2 % gradient peak is
  0.062 at its station. A law without a rate bound is refused by name,
  never sampled. The CLI reads the profiles from IFC4X3 alignments'
  laws, and `alignment_cant_ratio` is the cant over the rail head
  distance at an object's station; `AlignmentParameter` gains
  `CantRatio`
  ([#339](https://github.com/axioval/engine/issues/339)).
- **Networks**: the measured value `fall_in_flow` is how far a run falls
  in flow direction per metre of plan length, a ratio, from the placement
  of its inlet (`sink`) port to its outlet (`source`) port as the
  distribution network states them: positive where it falls, negative
  where it is laid against the flow. An element without one inlet and one
  outlet, with a connection of undecided direction or on a cycle of flow,
  and a plumb run are not evaluated with the reason. The least fall along
  a path is an aggregate's `min` over `axioval:derived.flow:forward+`: of
  three pipes falling 2 %, rising 1 % and falling 1 %, the one against
  the flow measures -1 % and is the least fall downstream of the basin
  ([#345](https://github.com/axioval/engine/issues/345)).
- **Networks**: the derived relationship `axioval:derived.flow` walks the
  connected building services network a source states through its ports:
  `forward` downstream, `backward` upstream, `either` every connected
  element, `+` along the chain, so an aggregate over
  `axioval:derived.flow:backward+` sums the fixture units upstream of each
  pipe and a count over `axioval:derived.flow:forward+` finds a fixture
  reaching no collector. Adapters list ports, their flow directions and
  connections through the new `DistributionNetworkServiceHandle`
  (`axioval_ir::DistributionNetwork`); the IFC adapter reads
  `IfcDistributionPort`s nested in (`IfcRelNests`) or connected to
  (`IfcRelConnectsPortToElement`) their elements and joined by
  `IfcRelConnectsPorts`. A connection whose ports state no single
  direction, and flow in a cycle, leave directed reads reaching them not
  evaluated, naming them; a port connected to an unattached port leaves
  every read through its element open; reachability `either` way is
  answered regardless; an open port is cited, never guessed connected.
  The catalogue lists the flow under `relationships.flow`; its schema
  version is 1.4.0
  ([#344](https://github.com/axioval/engine/issues/344)).
- **Expressions**: `floor` and `ceil` take an optional `step`, of the
  operand's unit, and round down or up to its multiples as norms prescribe
  the direction: `ceil(4.2, 1)` is 5, `floor(0.987 m, 0.01 m)` is
  `0.98 m`, and an interval's bounds go outward, `[4.0, 4.2]` rounded up
  being `[4, 5]`. A decimal step stands for its decimal as in `round`. The
  text form takes `floor(value, step)` and `ceil(value, step)`. Without a
  step, documents serialize and evaluate as before; the catalogue's schema
  version is 1.3.0
  ([#349](https://github.com/axioval/engine/issues/349)).
- **Expressions**: `interpolate` reads a table parameter between its rows:
  the `column` cell at a key of a numeric `keyColumn`, interpolated
  linearly between the two rows whose keys bracket it, as norm tables
  state values at grid points (rows 2.0 → 10 and 3.0 → 20 give 14 at
  2.4). A key interval gives every value its keys allow, `[2.4, 2.6]`
  giving `[14, 16]`, and the hull holds any row value it crosses. A key
  beyond the rows is not evaluated, never extrapolated, unless `clamp`
  declares that the nearest end row applies. Units are checked as in
  arithmetic, and a missing cell, repeated keys or a keyless row leave
  the object not evaluated with their own reason
  ([#347](https://github.com/axioval/engine/issues/347)).
- **Expressions**: `lookup2` reads a two-key table parameter, one cell
  per row, at a row key and a column key, each matched exactly or, with
  `interpolateRow` or `interpolateColumn`, interpolated linearly in its
  numeric key column with the interval semantics of `interpolate`
  (bilinear in both). The grid lines are every key a column states, so a
  cell no row states is not evaluated, its reason naming the keys, and is
  never borrowed from a farther row
  ([#348](https://github.com/axioval/engine/issues/348)).
- **Expressions**: `argmin` and `argmax` read a `value` of the member whose
  `by` is least or greatest, among the members an aggregate would range
  over (`over`, `where`), so a rule refers to the decisive member: the
  steepest roof face, the longest route. Where intervals overlap every
  member that may be the extreme is chosen (faces of 20°, 35° and
  [34°, 36°] choose the second and the third), their values must agree
  (numbers of one unit give the interval holding each), and a finding
  names and relates them. An undecided member may be chosen but bounds no
  other, a `by` not evaluated is always possible, and a sure member's
  `null` `by` makes the value `null`. `ExpressionContext` gains
  `ranked_members` and `chosen`, both defaulted, and `Reason` gains
  `UndecidedExtreme`
  ([#352](https://github.com/axioval/engine/issues/352)).
- **Measured values**: `sum_within`, `min_within`, `max_within` and
  `mean_within` aggregate a plain number the counterparts within a radius
  state (`value=<property>`), over the counterparts `count_within` counts:
  four extinguishers of 2, 2, 6 and 6 units, two of them within 15 m of a
  point, sum 8 units there. A counterpart whose distance straddles the
  radius adds its value or nothing, so the sum is an interval and the mean
  is not evaluated; one surely within stating no value makes the value
  `null`, one only possibly within leaves it not evaluated
  ([#351](https://github.com/axioval/engine/issues/351)).
- **Measured values**: with `measure=walking` and a walking profile
  (`walking_radius`, `walking_height`, `walking_step`, `walking_slope`),
  `sum_within`, `min_within`, `max_within` and `mean_within` reach the
  counterparts within a walk of `radius` instead: the shortest route
  between the representative points, as `space-distance` walks it. A walk
  straddling the radius, or one the route service cannot bound, adds its
  value or nothing; a counterpart is surely beyond only where its plan
  distance exceeds the radius or the route service proves it unreachable
  ([#351](https://github.com/axioval/engine/issues/351)).
- **Measured values**: with `group=<grouping>` in place of `radius`,
  `sum_within`, `min_within`, `max_within` and `mean_within` reach the
  counterparts sharing the object's derived group, or the members of the
  group it is: the extinguisher units per fire compartment. Where a
  group's members are not all known, a counterpart whose membership is
  undecided, or which belongs to another group not known completely, adds
  its value or nothing
  ([#351](https://github.com/axioval/engine/issues/351)).
- **Expressions**: `pairs` relates consecutive members of an ordered
  sequence: an aggregate `function` over each member, ordered by `by`
  (a station, an elevation, a sequence number), and the one before it,
  `value` evaluated per pair with the later member in scope; `previous`
  and `next` read the earlier and the later member within it. Risers of
  172, 175 and 181 mm with a 5 mm limit on consecutive differences fail at
  the pair 175 → 181, and the finding names and relates both risers. An
  order the intervals of `by` leave undecided is never guessed: its pairs
  are not evaluated (`Reason::UndecidedOrder`), never a pass. A member of
  undecided membership makes the pairs around it and the pair bridging it
  possible, a `by` not evaluated leaves the result not evaluated, and a
  sure member's `null` `by` makes it `null`. `ExpressionContext` gains
  `sequenced_members`, `pair_value` and `neighbour`, all defaulted
  ([#350](https://github.com/axioval/engine/issues/350)).
- **Measured members**: `line_spacing` lists the members an object
  reaches (expansion joints, fixings, studs, bollards) along a straight
  line through it in a world `direction`, placed by their directional
  extents and ordered by station: each with its `station`, `from` and
  `to`, the `gap` from the member before it (between centres, or with
  `gap=clear` between faces), and on the first and the last the gap from
  the object's ends. Five posts with gaps of 2.0, 2.0, 2.4 and 2.0 m list
  those gaps; `pairs` by `station` relates them, its `max` the largest gap
  of 2.4 m. Two members whose stations may come either way round leave the
  gap between them undecided. Along an alignment, `pairs` by the `station`
  measured value gives the gaps as station differences
  ([#342](https://github.com/axioval/engine/issues/342)).
- **Roofs**: the measured member list `roof_features` lists the lines
  where a roof body's upper faces meet or end, each a `ridge`, `hip`,
  `valley`, `eaves`, `verge` or `abutment`, classified from the faces'
  normals, the convexity between them and whether the line is level,
  three-valued over sound intervals, with its `length` and the heights of
  its lowest and highest point (`low`, `high`) above the source's zero or
  the level `level_path` reaches; `feature` lists one class. A line two
  faces meet at within `tolerance` (default 2°) of flat, or a level line
  along a face within it of level, is undecided, a possible member of
  every class it might have, never guessed. The vertical-extent service
  gains `measure_face_edges` (`FaceEdges`, `FaceEdge`, `EdgeSide`,
  `PointBox`), defaulted to refusing, which the Axiolid adapter answers
  from the pieces it tells apart, merging collinear segments
  ([#329](https://github.com/axioval/engine/issues/329)).
- **Roofs**: the measured value `distance_to_feature` is the least
  distance from an object (a skylight, a chimney, a dormer) to the nearest
  roof feature line of a `feature` class on the `roofs`, in space (along
  the roof plane for an object lying in it) or with `projection=plan` in
  plan, over the lines surely of the class; one that may be of the class
  and may lie nearer leaves it not evaluated, and roofs without such a line
  have none. A skylight 0.4 m up the slope from a valley measures 0.4 m and
  misses a 0.5 m minimum. The proximity service gains
  `measure_line_distance` (`LineDistanceRequest`, `LineDistanceEvidence`,
  `LineProjection`), defaulted to refusing, which the Axiolid adapter
  answers from the body's triangles or footprint
  ([#330](https://github.com/axioval/engine/issues/330)).
- **Context zones**: with `zone=<id>` in place of `radius`,
  `count_within`, `sum_within`, `min_within`, `max_within` and
  `mean_within` reach the counterparts lying in a context zone: the trees
  on a parcel. Each is located by its footprint (surely in where some of
  it is surely inside and none possibly outside, surely out where none is
  possibly inside) or, with no footprint of any area, by its placement
  point beyond the zone's accuracy from its boundary. One straddling the
  boundary, or which neither locates, adds its value or nothing, so a
  parcel of three trees with a fourth on its boundary counts 3 to 4. An
  unsupplied, unknown or line zone is not evaluated, never zero; exactly
  one of `radius`, `group` and `zone` is stated
  ([#360](https://github.com/axioval/engine/issues/360)).

### Changed

- **`ifc-geometry` 0.27.1**: a polygonal bounded half space whose prism is
  oblique to its plane is refused, so the body it clips is left unmeasured
  instead of measured uncut; a bounded half space whose normal is against
  its prism's direction no longer mirrors its footprint.
- **IFC**: moved to `openbim-ifc` 0.34 and `ifc-geometry` 0.27, which
  compile curved advanced B-rep faces bounded by edge curves alone (ifc#454)
  and mesh a body that mixes curves with solids (ifc#458). The public
  models' outcomes are unchanged.
- **Geometry**: moved to `axiolid-mesh-compile` 0.3.26, `axiolid-overlay`
  0.3.15, `axiolid-evaluate` 0.3.16 and `axiolid-mesh-compile-contract`
  0.3.4.
  - **Slender overlaps:** the overlay unions and intersects overlapping
    slender regions about ten times faster, with identical output
    (axiolid/kernel#315, #371).
  - **Placed bounds:** a placed body's bound includes the rounding of its
    placement (axiolid/kernel#295), and booleans of flat-faced bodies are
    bounded at rounding scale (axiolid/kernel#314). The public models'
    outcomes are unchanged.
- **IFC geometry**: moved to `ifc-geometry` 0.26.1, which lowers stations
  on bases offset at stations (ifc#443). Their deviation stays unbounded
  until the kernel certifies the frame law's derivatives
  (axiolid/kernel#316), so their checks are unchanged.
- **IFC**: moved to `openbim-ifc` 0.33. The engine uses none of the
  authoring or named-attribute APIs it changes, so checks are unchanged.
- **Geometry**: moved to `axiolid-mesh-compile` 0.3.25, `axiolid-inspect`
  0.3.6, `axiolid-evaluate` 0.3.15 and `axiolid-mesh-boolean-boolmesh`
  0.3.6.
  - **Openings near a face:** openings a rounding error short of a
    georeferenced host's face are snapped onto it, so the host's volume is
    measured (axiolid/kernel#312, #306).
  - **Shared volumes:** volumes shared by bodies flush within rounding are
    bounded tightly (axiolid/kernel#313). On the public models, 12
    furniture and cover containments that were not evaluated now decide,
    and 8 touching clash pairs are graded `info` by their certified zero
    shared volume instead of `error` for an undecided one.
  - **Sections along an ellipse:** they now have certified lengths
    (axiolid/kernel#307), and stop at the mesh compiler's missing frame
    bound.
- **Space validation runs faster on large models**: the space service
  measures each object's plan footprint and each space and candidate's
  shared plan area once and keeps them, where it measured them again for
  every space beside them and in every aspect, and reads the candidates'
  boxes once. Outcomes are unchanged. On a large georeferenced model
  measured without the rounding of its map coordinates, the rule ran in
  about a quarter of its time (#371).
- **Free floor at any orientation**: the angle search proves over every
  angle at once what it would otherwise prove interval by interval. After
  the first interval, a room whose clear part holds no octagon inside every
  first interval's shrunk rectangle has none of them fit, and a search with
  no witness at any angle, where the rectangle at the period's end fits
  clear of the sure obstacles, spends its budget at once. Later intervals
  take the absence proof first and skip the witness it rules out, and the
  scope less the obstacles is taken once per scene, not once per angle.
  Verdicts, messages and evidence are unchanged: on a large georeferenced
  model every one of the rule's 449 findings and 670 not-evaluated
  outcomes is the same, and the rule took 1,505 s instead of 4,160 s
  ([#371](https://github.com/axioval/engine/issues/371)).
- **IFC**: moved to `openbim-ifc` 0.32, `ifc-geometry` 0.26, `ifc-alignment`
  0.9, `ifc-georef` 0.7, `ifc-style` 0.5, `ifc-systems` 0.5 and `ifc-spatial`
  0.5.1. An IFC2X3 model's map conversion and projected CRS are now read
  from `ePSet_MapConversion` and `ePSet_ProjectedCRS` (openbimrs/ifc#451),
  where IFC2X3 georeferencing was refused. No geometry lowering changed.
- **Geometry**: moved to `axiolid-mesh-compile` 0.3.24, `axiolid-construct`
  0.3.18, `axiolid-overlay` 0.3.14, `axiolid-evaluate` 0.3.14 and
  `axiolid-mesh-boolean-boolmesh` 0.3.5.
  - **Sectioned solids:** an `IfcSectionedSolidHorizontal` or
    `IfcSectionedSurface` along a line, polyline, circle or a curve elevated
    over one is now measured within a certified deviation
    (axiolid/kernel#247). Along offsets, spirals, B-splines and ellipses,
    and beside a mitre with a changing section, it stays unmeasured by
    name.
  - **Swept disks:** a disk swept along a closed polyline sweeps as a loop,
    and a corner beside an arc is mitred, both measured
    (axiolid/kernel#248).
  - **Booleans:** a boolean of authored-mesh or flat-faced B-rep operands
    reports a certified bound against the exact boolean of its operands
    where it was unbounded (axiolid/kernel#266).
  - **Overlay:** exact overlay booleans run about three times faster, with
    identical output (axiolid/kernel#218).
- **IFC**: moved to `ifc-geometry` 0.25.1, which resolves stations on
  B-splines trimmed by points in the kernel (openbimrs/ifc#439).
- **IFC**: moved to `openbim-ifc` 0.31 and `ifc-geometry` 0.25. Sections
  along an `IfcOffsetCurveByDistances` beside an ellipse, spiral, B-spline
  or gradient curve now lower with seam windows (openbimrs/ifc#443); along
  an ellipse or B-spline the kernel cannot yet certify the varying offset's
  length (axiolid/kernel#307), so such a solid is unmeasured with that
  reason. An offset of an offset as a station basis is refused by its own
  name (axiolid/kernel#289) instead of a wrong one.
- **IFC**: moved to `openbim-ifc` 0.30 and `ifc-geometry` 0.24, with
  `axiolid-model` 0.3.13, `axiolid-curve` 0.3.9, `axiolid-evaluate` 0.3.13
  and `axiolid-mesh-compile` 0.3.23. An `IfcOffsetCurveByDistances` along
  an offset of a gradient, spiral, B-spline or elliptical basis now lowers
  as a curve, continued to its basis's ends, which the kernel measures
  (openbimrs/ifc#433); a sectioned solid along one stays refused by name.
  Linear placements derived on ellipses or B-splines trimmed at interior
  parameters, by points or by arc length, work through bounded path pieces
  (openbimrs/ifc#436). Every graph that lowered before lowers unchanged.
- **IFC**: moved to `openbim-ifc` 0.29 and `ifc-geometry` 0.23. Sectioned
  runs along offsets of gradient, spiral, B-spline and elliptical bases now
  lower with seam windows (openbimrs/ifc#429), so such a deck reaches the
  mesh compiler and is unmeasured only for want of a bound between stations;
  linear placements derived on those bases work through open-ended path
  pieces (openbimrs/ifc#427). Runs of offsets by distances along them stay
  refused (openbimrs/ifc#433).
- **Geometry**: moved to `axiolid-mesh-compile` 0.3.22 and through it
  `axiolid-triangulate` 0.3.4, which covers the exact convex hull
  (axiolid/kernel#299) and merges coincident input points instead of
  leaving zero-area triangles (#300); triangles come in a different,
  still deterministic order. `axiolid-evaluate` 0.3.12, `axiolid-curve`
  0.3.8, `axiolid-model` 0.3.11 and `axiolid-reference` 0.3.8 come along
  in the lockfile.
- **Geometry**: moved to `axiolid-overlay` 0.3.13 (exact edge contact),
  `axiolid-mesh-compile` 0.3.21 (a stretched instance's deviation within
  budget) and through it `axiolid-triangulate` 0.3.3, which triangulates in
  near-linear time with identical output.
- **IFC**: moved to `openbim-ifc` 0.28, `ifc-geometry` 0.22, `axiolid-evaluate`
  0.3.11 and `axiolid-mesh-compile` 0.3.20. A single station on an offset of
  a gradient, spiral, B-spline or ellipse basis lowers, snapped onto the
  kernel's certified joint; runs of sections along such bases and linear
  placements derived on them stay refused by name.
- **IFC**: moved to `openbim-ifc` 0.27 and `ifc-geometry` 0.21. Lowering is
  unchanged; the new opt-in Axiolid wire format (openbimrs/ifc#367) stays off.
- **IFC**: moved to `openbim-ifc` 0.26, `ifc-geometry` 0.20 and
  `ifc-alignment` 0.8.1. Stations lower on offset bases beside lines,
  polylines and in-plane circles, which were refused by name, and a linear
  placement on a composite, trimmed or offset basis derives its frame
  through the curve evaluator's paths. Offsets of gradient, spiral or
  B-spline bases stay refused by name.

- **Geometry**: moved to `axiolid-mesh-compile` 0.3.19 (through
  `axiolid-brep-boolean` 0.1.9), `axiolid-overlay` 0.3.12,
  `axiolid-evaluate` 0.3.10 and `axiolid-curve` 0.3.6. The exact boolean
  cuts tilted elliptical-cylinder walls (axiolid/kernel#287), so a slab
  less an oblique round shaft or rounded opening, cut up through it or
  down from above it, and an oblique rounded member clipped by a
  half-space are certified and measured, where they were unmeasured as
  `exact boolean over a curve or surface it cannot evaluate`
  ([#317](https://github.com/axioval/engine/issues/317)). An oblique
  ellipse is still refused by the kernel by name. Minkowski sums and
  erosions take memory linear in their pieces, with identical results
  (axiolid/kernel#292); the free-space search keeps eroding the free part
  of a scene with many obstacle corners
  ([#359](https://github.com/axioval/engine/issues/359)).
- **Free space**: a placement search whose obstacle footprints hold more
  than 500 corners erodes the scope less the obstacles by the shape
  instead of summing the obstacles with it, which on a large floor of one
  model built an arrangement of more than 12 GB. Results agree up to
  centres at which the shape only touches an obstacle; every witness is
  still verified by overlap
  ([#359](https://github.com/axioval/engine/issues/359)).
- **Geometry**: moved to `axiolid-mesh-compile` 0.3.18 and
  `axiolid-brep-boolean` 0.1.8. The compiler's operand snap closes rounding
  residues only, and a snapped boolean that is refused or pinches falls back
  to the unsnapped operands. Hosts whose openings leave a skin of 1 µm to
  1 mm are measured with that skin again, and a downward-extruded slab with
  flush openings is no longer refused as touching itself
  ([#356](https://github.com/axioval/engine/issues/356)). An opening that
  stops a rounding residue short of its host's face still leaves no skin,
  so an element standing in it does not clash with the host: before
  mesh-compile 0.3.16 such a skin witnessed a penetration of half the
  element's thickness. A CLI test now holds this.

- **IFC**: moved to `openbim-ifc` 0.25, `ifc-geometry` 0.19 and
  `ifc-alignment` 0.8. A linear placement on a seam between two basis
  segments takes the incoming segment's tangent, and its cached position is
  checked against that frame. A Viennese cant bend that rotates about a held
  rail lowers to the banked curve.

- **Geometry**: a physical product with no body and no parts is unmeasured
  as `no shape representation` when it has no representation at all, and as
  `no body representation; it has Axis, FootPrint` (naming the identifiers
  it has) when none of its representations is a body. The first is model
  data and is also listed once per object as the integrity warning
  `shape.no-representation`; its outcomes stay not evaluated. The
  not-evaluated inventory groups them as two causes and labels the first
  `unmeasured (model data)`
  ([#219](https://github.com/axioval/engine/issues/219)).
- **Geometry**: a product unmeasured because the mesh compiler refuses a
  face whose boundary crosses itself or runs back along itself (`profile
  outer ring intersects itself`, `folds back on itself at vertex <n>`) is
  also listed once per object as the integrity warning
  `shape.self-intersecting-face`, as model data; its outcomes stay not
  evaluated and its reason is unchanged. The not-evaluated inventory labels
  these reasons `unmeasured (model data)`. Faces the compiler should accept
  are filed upstream: a ring whose lowest corner has a `-0.0` twin
  (axiolid/kernel#269) and a hole joined to its outer boundary by a seam
  (axiolid/kernel#270)
  ([#298](https://github.com/axioval/engine/issues/298)).
- **Geometry**: a host whose openings remove its whole body, where its
  body before the openings meshes, is unmeasured as `its openings remove
  its whole body: nothing is left once the <n> opening(s) voiding it are
  subtracted` instead of `mesh compilation produced no triangles`, and
  listed once per object as the integrity warning `shape.voided-body`, as
  model data; its outcomes stay not evaluated. The not-evaluated inventory
  labels the reason `unmeasured (model data)`
  ([#310](https://github.com/axioval/engine/issues/310)).
- **Geometry**: a product whose geometry `ifc-geometry` refuses as
  geometrically invalid (`#<id> (<TYPE>) is geometrically invalid: …`,
  such as a half-space boundary that does not close) is listed once per
  object as the integrity warning `shape.invalid-geometry`, as model data.
  A whole measured through its parts and unmeasured only because parts are
  unmeasured for model data is listed with the code of the part its reason
  names. Reasons and outcomes are unchanged; the not-evaluated inventory
  labels both `unmeasured (model data)`
  ([#357](https://github.com/axioval/engine/issues/357)).
- **Geometry**: more unmeasured products are bounded for the space and
  free-floor searches, so a search apart from them decides: a boolean
  difference or half-space clip by its first operand, a faceted or
  tessellated body refused for a face by its authored vertices, an
  extrusion along its profile's plane by its profile swept along it, each item
  by its own mesh where it compiles, placements applied; a whole is then
  bounded by its parts. Anything that cannot be bounded soundly stays
  unbounded and refuses every search it could reach
  ([#358](https://github.com/axioval/engine/issues/358)).
- **Geometry**: an unmeasured whole is bounded by the union of its parts'
  bounds, and an unmeasured body by the union of its items' bounds, each
  box kept apart, rather than by the one box around them. A space or
  free-floor search between two parts of a long railing, or two items of
  one body, is no longer refused by the box spanning both; it is refused
  only where one of the boxes reaches. `AxiolidGeometry` gains
  `with_unmeasured_bounds` (several boxes; one invalid box, or none,
  declares no bound, and more than 256 are joined into one) and
  `parts_bounds`; `with_unmeasured_bound` and `parts_bound` keep their
  meaning ([#358](https://github.com/axioval/engine/issues/358)).
- **Containment**: a body of several closed shells that overlap or touch,
  which the volume kernel refuses as one self-intersecting mesh, is
  measured shell by shell against a closed body: its volume between its
  largest shell's and their sum, and what it has outside the other body
  bounded too (`IntersectionVolume::with_subject_outside`,
  `with_counterpart_outside`), which narrows `ratio_of_smaller`. A pair
  still measured without a shared volume names each body whose own volume
  the service refuses and why
  ([#312](https://github.com/axioval/engine/issues/312)).
- **Geometry**: a measured product whose mesh is no closed solid because
  its `Body` items' faces, as authored, leave edges bounding one face only
  (an `IfcOpenShell`, a face set left open or with a hole) is listed once
  per object as the integrity warning `shape.open-surface`, as model data,
  with the number of open edges; its outcomes are unchanged. The
  not-evaluated inventory labels an outcome refused for bodies that are
  not closed solids `<reason> (model data)` when every body it rests on
  carries the warning
  ([#311](https://github.com/axioval/engine/issues/311)).
- **Geometry**: free-floor placements and space measurements near a
  tessellated body are bracketed by its certified chord deviation instead of
  refused as not exact: a verdict is given where every body within that
  deviation agrees, and a case it could tip stays not evaluated. Bodies
  without a certified bound still refuse. Clear height and cap coverage
  evidence are intervals (`ClearHeightEvidence::try_bracketed`,
  `CapCoverage::try_bracketed`; the point getters return the lower bound),
  and `space-validation` reports a height or cap that straddles its limit
  with its own message. Overlay inputs far from the origin are computed in
  a local frame
  ([#302](https://github.com/axioval/engine/issues/302),
  [#305](https://github.com/axioval/engine/issues/305)).

### Fixed

- **`keyed-limit` no longer moves a value onto a bound it lies near**:
  `clear-width`, `clear-height`, `glazing-ratio`, `measured` and
  `threshold-step` (and `local-circulation`'s entrance widths) read any
  interval end within four units in the last place of a bound as the
  bound, so a door whose overall width is a unit in the last place short
  of 1 m, less 0.1 m, passed `≥ 0.9 m`, and a geometric step a rounding
  step above its maximum passed. Every quantity is now judged as derived
  or measured: below a minimum fails however close, and an interval
  reaching across a bound is not evaluated. The cases the snap served
  decide from the stated decimals instead: a clear width from the lining
  and leaves is the exact decimal difference of the overall width, the
  lining at each jamb and each open leaf, as the overall width less the
  deduction already was (#379); and a length stated in a decimal unit
  (`mm`, `cm`, `km`) converts as the decimal it states to the double
  nearest it, in the IFC adapter's measures and door thicknesses, in rule
  parameters and in expression literals alike (the new
  `axioval_engine::decimal`, `stated`, `coherent` and `in_unit`), so a
  source's `950 mm` is the same double as a rule's `0.95 m` rather than a
  rounding step above it. In the public parity corpus no outcome changes;
  the slabs of `bs-ifc4-infra-road.ifc` stating 395.814 mm now read as
  `0.395814 m` instead of `0.39581400000000005 m` in the messages of
  `slab-depth`, `cv-slab-type-depth` and `pv-slab-depth-digits` (6 digits,
  not 17) ([#385](https://github.com/axioval/engine/issues/385)).
- **Door values derived from stated lengths are the stated decimals'
  difference**: `door_clear_width` with `overall` and `deduction` read a
  door stating `OverallWidth` 1000 mm less 0.1 m as the interval
  `0.8999999999999999..0.9 m`, so an `expression` comparing it with
  `≥ 0.9 m` left the door not evaluated where `keyed-limit`'s `clear-width`
  passed it. The overall width less the deduction, and the overall height
  less its lining and threshold (`door_clear_height`, `clear-height`), is
  now the difference of the decimals stated, where each length is the
  double nearest a decimal of at most fifteen places and digits: a point at
  the double nearest it, the double its literal is, so 1 m less 0.1 m is
  0.9 m and meets the bound without rounding. Any other value keeps the
  outward interval of the binary difference. No tolerance is added to a
  comparison: a width a unit in the last place below its bound fails, and
  one straddling it stays open
  ([#379](https://github.com/axioval/engine/issues/379)).
- **One coordinate system from several root model contexts stating the
  same frame**: an IFC file with several root `Model` representation
  contexts (as IFC2X3 exports write a `Body` and a `BoundingBox` context on
  one placement) was refused as ambiguous, so in a federation every other
  model was left unmeasured against it. Such contexts now state one
  coordinate system when each states the same: world frames equal as
  resolved (one placement, or placements stating the same numbers,
  compared exactly), the same true north and the same map conversion or
  none; their precisions may differ. Contexts stating different frames stay
  ambiguous, and the reason names them and what differs (world coordinate
  systems, true norths, map conversions). The evidence locator names every
  context joined by `+`
  ([#381](https://github.com/axioval/engine/issues/381)).
- **Openings flush on their host's face within the cut test's depth**:
  `opening-zone` reported a door whose bottom a placement rounds 1 µm below
  its wall's as lying partly outside its host (`along its height it spans
  -0.000001 m to 2.100002 m, the host 0 m to 2.85 m`). An opening reaching
  past a face of its host's box by no more than 10 µm, the depth within
  which the geometry's cut test takes an opening as touching its host,
  now lies flush on that face: inside, its extent taken to end on the face,
  so its distance from that edge is 0 m. One reaching surely further still
  lies outside (a door 5 mm below its wall's bottom), and one past the face
  by 10 µm within the rounding of placements is not evaluated rather than
  failed ([#384](https://github.com/axioval/engine/issues/384)).
- **A door's clear width from a single leaf stated without its place**:
  `door_clear_width;from_leaves=passage` (and `widest-leaf`, and
  `keyed-limit`'s `clear_width_from_leaves`) left every door not evaluated
  whose one swinging panel is narrower than the opening at `MIDDLE` or
  `NOTDEFINED`, as IFC2X3 exports commonly state it
  (`UnplacedPanel`). Neither width depends on where the one leaf stands,
  so such a door is now measured as a placed one: the overall width less
  both linings and the open leaf, or the leaf (`PanelWidth` × the overall
  width) less both linings and its thickness. The engine's new
  `DoorLeavesError::Unplaced` carries an `UnplacedLeaf` (overall width,
  lining, width, thickness, exact evidence) and reads as the refusal it
  was everywhere the place matters, so swings and clearances stay not
  evaluated. Sliding and rolling panels, several panels without a place
  and a `PanelWidth` above 1 stay refused, and a refusal still never falls
  through to the overall width less the deduction
  ([#378](https://github.com/axioval/engine/issues/378)).
- **Free floor in rooms whose walls stand upright up to rounding**: a space
  whose upper corners a host's placement rounds some ulps off its lower
  ones in plan projects each wall to a sliver the plan overlay refuses, so
  every free-floor, local-circulation and component-clearance search over
  it was not evaluated (`free-space query unavailable: footprint:
  RepeatedVertex`, and `overlay: RepeatedVertex` for containment). Such a
  sliver's corners are not one point, so it is not cleaned away: the
  scope's footprint is bracketed around it instead, the sliver left out of
  where a witness may stand and taken as a box grown by 10 nm into where an
  absence is proven, and containment reads `Inside` against the kept
  shadows and `Outside` against them and the boxes. On the public
  building-architecture models (IFC2X3, IFC4, IFC4X3) the 1.5 m circle
  among furniture, the merged and door-swing variants and the rectangle now
  pass, the 12 m circle and the circle reached from an entrance are
  findings, and `lc-entrances` and `cc-left-within` decide their last
  space; `ff-circle` itself now stops at an unmeasured element instead. A
  curved, tessellated space decides a circle both ways where its host
  certifies its floor; without that the slab under it may reach into the
  band and the search still refuses
  ([#377](https://github.com/axioval/engine/issues/377)).
- **Georeferenced models are measured exactly again**: since #368 every
  body of a model placed in map coordinates (its site 5600 km out) was
  declared within the rounding of its coordinates, so services needing
  exact evidence refused it; on a large private model space validation fell
  from 12,592 findings and 355 not evaluated to 967 and 2,447. The CLI now
  measures such a model about a local origin, the plan position of its
  outermost placement, subtracted from every placement relative to nothing
  before anything is composed, so meshes are built at small coordinates
  and are exact where their construction is; heights never move. Object
  frames and door leaves are answered in the same frame
  (`EvidenceSession::with_local_origins`, `LocalOrigins`), context zones
  are placed into it (`ContextZone::place_in`), and the terrain, the `x`,
  `y` and `body_position` values, positions in messages and evidence, the
  zones' placement check and BCF cameras and snapshots read model
  coordinates. A model deriving placements from curves, stating a rotated
  world coordinate system or placing a body nowhere is measured as before;
  `compare` always is. The result names the origin
  (`geometry.local_origin`). On that model space validation reports 12,592
  findings and 370 not evaluated: two landing slabs whose authored face
  runs back along itself, accepted while rounding 5600 km out hid it, are
  now refused as model data (`shape.self-intersecting-face`), as at the
  origin ([#372](https://github.com/axioval/engine/issues/372)).

- **Bodies placed in map coordinates are no longer exact**: a planar body
  (a wall less its openings) placed by its world placement far from the
  origin has its mesh's coordinates rounded there, about 1e-9 m at 5600
  km, so the mesh is not the solid. It was still measured as exact: the
  #303 wall's volume came out 2.2075750000614 m3, marked exact, an interval
  excluding its true 2.207575. The CLI now declares a mesh whose
  coordinates reach beyond 4096 m within the rounding of its largest
  coordinate (16 machine epsilons of it, about 2e-8 m at 5600 km), added
  to any bound its construction carries, so every value read from it is
  widened as a tessellation's is; within that reach a body stays exact.
  `AxiolidProximityService` widens an exact body's own volume by the band
  of its coordinates' rounding, so the interval holds the solid's volume
  wherever it lies. The public parity models keep every recorded outcome
  ([#368](https://github.com/axioval/engine/issues/368)).
- **Context zones**: a tessellated footprint's chord band no longer widens a side of a
  context zone it cannot reach: where every projected triangle lies
  farther than its deviation plus the zone's accuracy band from the
  boundary, `measure_zone_area` in the Axiolid adapter reports exactly no
  area on a side no triangle lies on. A round trunk 1 m inside a parcel
  has exactly nothing outside and `count_within;zone=` counts it surely;
  one touching the boundary still straddles it
  ([#364](https://github.com/axioval/engine/issues/364)).
- **Envelope volume across recessed windows**: `envelope_volume` and
  `compactness` close the envelope across the reveals between a wall's
  outer face and a window or door set back from it, where the outward
  faces left a gap and the volume was not evaluated. The Axiolid adapter
  cuts each face that does not wholly look outside along the faces in its
  plane, and a group of pieces looking into their own wall joins the
  envelope only where every open edge of it closes an open edge of the
  outward faces; the reveal on the room's side closes nothing and stays
  out, and an envelope missing a wall still refuses. A face looking along
  its normal meets its own body at any distance, so a wide opening's
  reveals are never outward faces and add no `envelope_area`. The box
  building of #333 with its windows 0.1 m back measures 304 m², 319.1 m³
  and an A/V of 0.953 per metre
  ([#362](https://github.com/axioval/engine/issues/362)).
- **Geometry**: moves to openbim-ifc 0.24, ifc-geometry 0.18 and
  ifc-alignment 0.7.2. Stations on a plain `IfcCompositeCurve`, an
  `IfcTrimmedCurve` or a station-placed composite basis lower, one on a
  joint reading the incoming segment, and so do sectioned and offset runs
  across a joint (openbimrs/ifc#346), where they were refused by name; an
  `IfcCurveSegment` placed by an `IfcAxis2PlacementLinear` lowers onto
  its station (openbimrs/ifc#311).
- **Geometry**: moves to axiolid-mesh-compile 0.3.17 (with
  axiolid-brep-boolean 0.1.7, axiolid-evaluate 0.3.9, axiolid-curve 0.3.5),
  which sews booleans cut by the cylinder, sphere, cone or torus wall of a
  mirrored (downward) construction instead of refusing them as `kept faces
  do not sew into a solid` (axiolid/kernel#288). A slab with round or
  round-cornered openings cut down from its top is measured.
- **Geometry**: ifc-geometry 0.17 and later
  lower a polygonal half-space boundary with circular-arc segments (an
  `IfcCompositeCurve` of trimmed circles, an `IfcIndexedPolyCurve` with an
  `IfcArcIndex`) exactly as a contour of lines and arcs (openbimrs/ifc#398,
  axiolid/kernel#277): a wall clipped within such a boundary is measured
  ([#307](https://github.com/axioval/engine/issues/307)). A self-crossing
  arc boundary and a boundary circle placed in 3D are still refused by name.
- **Free floor**: an obstacle whose plan box is apart from the searched
  space's is left out of the space's placement search before its band
  footprint and chord-deviation bracketing are built. It cannot meet a
  shape inside the space, and building them for every tessellated body on
  the floor made one space search of a 76 MB model take minutes. An
  unmeasured obstacle the host bounds apart from the space no longer
  refuses it either.
- **Clash**: a tessellated pair whose exact boundaries touch or cross is
  certified in microseconds instead of refining round the contact
  (axiolid-measure 0.3.10, axiolid/kernel#273), and the proximity
  evidence names the contact the kernel witnesses (`:contact=(x,y,z)` in
  its locator) ([#300](https://github.com/axioval/engine/issues/300)).
- **Space**: plan rings far from the origin keep their area and winding:
  the adapter's shoelace is summed about a ring's first vertex, and
  axiolid-overlay 0.3.11 decides orientation and `ZeroArea` relative to a
  vertex (axiolid/kernel#274), so a 1e-4 m² footprint at georeferenced
  coordinates is measured where the overlay refused it. Hull fan triangles
  the overlay would refuse as degenerate are left out of grown covers and
  cuts, as tiny ones were
  ([#304](https://github.com/axioval/engine/issues/304)).
- **Geometry**: a faceted body whose planar face has a corner a fraction of
  a micrometre off the line through its neighbours is meshed as the closed
  solid it is authored as, where the corner was dropped from one face and
  the body measured as an open surface (axiolid-mesh-compile 0.3.16,
  axiolid/kernel#278) ([#314](https://github.com/axioval/engine/issues/314)).
- **Geometry**: a host whose openings stop a rounding error short of its
  face (an opening exported `0.124999999999995` m deep in a wall
  `0.125` m thick) is measured at georeferenced coordinates: since
  axiolid-mesh-compile 0.3.16 the compiler snaps the opening onto the face
  instead of leaving a skin that thin, which self-intersected once placed
  and left the host's volume refused (axiolid/kernel#276). Where a
  deviation report is taken (curved bodies, planar ones with warped faces)
  a snap above 1e-9 m (`operands snapped onto each other within
  tolerance`) is declared with the body; planar booleans are meshed
  without a report, as before, since it would measure every one against
  the exact compiler's result
  ([#306](https://github.com/axioval/engine/issues/306)).
- **Geometry**: moves to axiolid-construct 0.3.16, axiolid-mesh-compile
  0.3.15 and their contracts. Faces the mesh compiler refused are measured:
  a ring whose lowest corner has a `-0.0` twin, which "found no ear"
  (axiolid/kernel#269), and a hole joined to its outer boundary by a seam
  (a keyhole) in a face set or surface model (axiolid/kernel#270; in an
  extruded profile it is refused by name, `... runs along a seam both ways
  ...`) ([#299](https://github.com/axioval/engine/issues/299)). A boolean
  with an extrusion against its profile normal (`ExtrudedDirection (0, 0,
  -1)`, an opening cut down from a slab's top) is certified against the
  exact boolean and measured, where it was unmeasured as `... (non-forward
  planar extrusion)` (axiolid/kernel#275,
  [#301](https://github.com/axioval/engine/issues/301)). Rings touching
  inside a shared edge are welded, so such a B-rep closes; a declared solid
  whose mesh does not close is measured as an open surface and refused as
  a boolean operand by name (axiolid/kernel#265).
- **Geometry**: moves to axiolid-construct 0.3.17 and axiolid-mesh-compile
  0.3.16, which build an extrusion oblique to its profile's normal, of a
  profile with arcs or a circle, with exact elliptical-cylinder walls
  (axiolid/kernel#280) and refuse a direction within tolerance of the
  profile plane by name in the mesh compiler too (#281). The engine asks
  the kernel first and no longer refuses either itself
  ([#317](https://github.com/axioval/engine/issues/317)): an oblique round
  column or rounded member is measured and has an exact boundary; an
  oblique ellipse gets none (`oblique ellipse extrusion`); a body with an
  extrusion in its profile plane is unmeasured as `mesh compilation
  refused: ... extrusion direction in the profile plane`. A clip of, or a
  difference with, an oblique extrusion with arcs (a slab less an oblique
  round opening) is still unmeasured, now with the kernel's own reason
  (`exact boolean over a curve or surface it cannot evaluate`,
  axiolid/kernel#287).
- **Geometry**: a product without a `Box` representation whose openings
  leave it unmeasured is bounded, for the space service, by its gross body
  before the openings are subtracted, when that is measured: one such slab
  refuses only the space measurements its gross body reaches, not every
  space of the model
  ([#301](https://github.com/axioval/engine/issues/301)).
- **Clash**: a penetration is witnessed only at a point of the body it
  reaches from. A closed body's vertex centroid and the midpoints of the
  chords its largest triangle's normal cuts through it are taken only where
  the body's own winding number places them inside it, clear of its
  surface; before, the centroid was always taken, and a body with a hole
  (a wall with a door hole already cut) reached into whatever filled the
  hole. A door or window filling its wall's hole is no longer a hard clash,
  the derived `intersects` relation reports the pair as touching, and
  containment adjacency no longer reads such a pair as crossing. A
  duplicate of a ring, whose centroid lies in both holes, is now witnessed
  through its thickness, and a chord through a body may witness a
  penetration its surface points miss, so some pairs are now hard clashes
  or report a greater depth. Public parity: `clashes` on
  `bs-ifc4-wall-with-opening-and-window.ifc`, rules `clash-clearance` and
  `matrix-selectors`, window `#102` against wall `#45` is a clearance clash
  (separation 0 below 0.05 m) instead of a hard clash of 0.1 m
  ([#315](https://github.com/axioval/engine/issues/315)).
- **Geometry**: an opening voiding a whole measured through its parts (a
  door in a wall of `IfcBuildingElementPart` layers voided on the wall) is
  subtracted from each part whose material it reaches into deeper than
  10 µm (decided cell by convex cell of the opening for exact bodies, by
  the certified shared volume otherwise), so the composed wall no longer
  fills the door and a pipe through it no longer clashes. Parts already cut by it (a Reference View
  export) only touch it and are unchanged; an opening stated only as
  `Reference` in an IFC4 or IFC4X3 file is taken as applied to the whole.
  A part whose cut cannot be decided or made, or that lies wholly within
  the opening, is unmeasured naming the opening, and so is the whole; a
  whole whose opening has no body to compare is unmeasured naming it. The
  result's additive `geometry.whole_openings` lists each such opening with
  the parts it was subtracted from, and evidence names them
  (`;whole-openings:<body>=<opening>+...`, `AxiolidGeometry::
  with_whole_openings`)
  ([#223](https://github.com/axioval/engine/issues/223)).
- **Geometry**: a whole's opening that is neither convex nor an extrusion
  (a rebated window written as one faceted Brep) is decided cell by convex
  cell of the planes its own faces lie on, so an opening flush with the
  holes its parts already carry is clear of them within 10 µm, as a box or
  prism opening is, instead of falling back to the shared volume, whose
  rounding (a few 1e-12 m³ far from the origin) left the parts and their
  whole unmeasured. The shared volume now cuts only beyond a layer 10 µm
  thick over the opening's faces where the two can meet, and stays clear
  only within the rounding of touching bodies; a pair between the two is
  unmeasured naming the opening, never cut on rounding. Corpus m13: its 38
  parts and 14 walls left unmeasured are measured again, four openings
  no longer cut the parts they were flush with, and its unmeasured objects
  and not-evaluated outcomes are those before #223
  ([#316](https://github.com/axioval/engine/issues/316)).
- **Geometry**: a mesh whose faces repeat their corners (a face set written
  for flat shading, each face with its own copies of its corners) is
  registered with equal corners sharing one index when that makes it a
  closed two-manifold, so it is measured as the closed solid it is: a clash
  between two such bodies is decided instead of "neither body is a closed
  solid", and so are the services that need a closed body (walkable
  floors, flights, containment). Coordinates and triangles are unchanged;
  a corner off by a rounding error stays a different point. Items closed
  by their own indices are never merged, nor shells that a merge would
  join along an edge or at a corner, so touching items stay shells
  measured one by one
  ([#308](https://github.com/axioval/engine/issues/308)).
- **Geometry**: a free-floor obstacle needs to be closed only in the pieces
  that reach from below the headroom band into it (and the sure core of a
  tessellated one in the pieces standing across its column): a body of a
  closed item on the floor and an open item higher up is measured, the
  open item by its surface. A piece is closed when its triangles use every
  edge as often one way as the other, corners with equal coordinates taken
  as one and zero-area triangles counted, as clash has done since #221. An
  open piece reaching the floor still refuses with the same message
  ([#309](https://github.com/axioval/engine/issues/309)).
- **Geometry**: products clipped by an `IfcPolygonalBoundedHalfSpace`
  whose boundary is an `IfcCompositeCurve` or `IfcIndexedPolyCurve` of
  straight edges are measured like those bounded by an `IfcPolyline`. The
  IFC crates move to `openbim-ifc` 0.20 and `ifc-geometry` 0.14
  (openbimrs/ifc#393). A boundary with a circular-arc segment is still
  refused by name and leaves its product unmeasured
  ([#307](https://github.com/axioval/engine/issues/307)).
- **Geometry**: an `IfcIndexedPolyCurve` arc whose three points are
  collinear is lowered as straight segments instead of refused. The IFC
  crates move to `openbim-ifc` 0.21 and `ifc-geometry` 0.15
  (openbimrs/ifc#396).
- **Geometry**: walls whose openings are exactly as deep as the wall is
  thick, flush with both faces, are measured in georeferenced models. The
  IFC crates move to `openbim-ifc` 0.19, `ifc-geometry` 0.13 and
  `ifc-alignment` 0.7; `ifc-geometry` now subtracts openings in their
  host's frame and places the result once (openbimrs/ifc#388), where it
  subtracted them in world coordinates, 5600 km out on such a site, and
  the mesh compiler refused the result as touching itself along the
  openings' edges. Net bodies are otherwise the same up to rounding, and
  their evidence is unchanged. An opening that stops a few 1e-15 m short of
  a face, as exported, leaves a skin that thin: the host is meshed, but its
  volume is refused as self-intersecting once placed that far out. With the
  same upgrade, products placed by an `IfcGridPlacement`, or relative to
  one, are meshed (#362, #363 there); object frames still refuse a chain
  through a grid or linear placement as unsupported. Profile boundaries given as an
  `IfcIndexedPolyCurve` are meshed (#335 there), and an open one is refused
  as degenerate instead of closed implicitly
  ([#303](https://github.com/axioval/engine/issues/303)).
- **IDS**: an IFC2X3 specification requiring a class of the occurrence/type
  mapping table of the applicable occurrence class (applying to
  `IFCFLOWTERMINAL`, requiring `IFCAIRTERMINAL`) is translated instead of
  refused: `openbim-ids` 0.2.2 maps IFC2X3 names in its
  `entity-requirement-contradicts-applicability` audit check
  ([#215](https://github.com/axioval/engine/issues/215)).
- Clash, containment and distance pairs are no longer left unmeasured when
  a mesh holds a zero-area triangle (#221), the fourth cause of the
  not-evaluated inventory, mostly bodies with warped faces measured since
  #213. The proximity adapter measures such a triangle as the segment it
  is: the distance to it is the distance to its edges, and an edge of the
  other body meets it only where it comes within the contact tolerance of
  one of them. A mesh closed only with zero-area triangles (a T-junction
  closed by a sliver) is a closed solid, its winding number taken without
  them and bounded for the area left out, so its penetration and
  containment are measured as well. Remaining refusals name their cause
  (`ProximityError::Refused`): the volume kernel's reason, an open surface
  asked for its volume, a mesh of zero-area triangles only, a triangle
  whose corner lies off its longest edge beyond the tolerance.

- **Geometry**: space duplicates, overlaps and cap coverage are no longer
  refused, or passed, when the plan overlay refuses a sliver of a space's
  footprint ([#217](https://github.com/axioval/engine/issues/217)). The
  space adapter read the refusal as "unavailable" for the shared area and as
  a zero plan area for the space itself, which cap coverage rejected as an
  invalid quantity and the duplicate check read as "not mutually contained",
  reporting no duplicate. It now measures plan areas as clash pairs do since
  [#210](https://github.com/axioval/engine/issues/210): the slivers are left
  out and their area bounds what they could add, a duplicate, an overlap or
  a covering element is decided only where that bound cannot change it, and
  a refused plan area is never read as zero. A cap covered over its whole
  area that the overlay's snapping measures a hair larger is fully covered.
  A refusal is `SpaceError::Refused` with its reason, the overlay's error by
  name, and is incomplete evidence like `Unavailable`. **Breaking:**
  `SpaceError` gains the variant `Refused(&'static str)`.

## [0.4.0] - 2026-10-07

Composable rules ([#225](https://github.com/axioval/engine/issues/225)).
Rules are now built from shared parts: **measured values** registered with
typed descriptors, a total and pure **expression** language over intervals
with Kleene three-valued truth, selectors, and **generic judges**. 58 of the
70 built-in capabilities, every generic judge and every geometric and
search capability among them, run as **templates**: each a preconfigured composition of those parts behind
an unchanged outside contract, pinned by a descriptor golden and held to the
implementation it replaced by a differential parity harness on fixtures,
generated inputs and pinned public IFC models, and by a benchmark judged
with a 99% interval. Searches (routes, pairings, free-floor fits, sight
lines) stay in Rust and are judged as measured lists. Editors get a
versioned, localized authoring catalogue, JSON Schemas of the package
contract, draft validation with positioned diagnostics, an editor-neutral
block mapping and forks of a template into an editable `expression` rule.
Beside that work, this release adds IDS export, BCF import and BCF API
exchange, HTML and spreadsheet reports, exact boundaries for curved and
boolean IFC bodies, alignment measurements, derived groups, classes and
relations, and moves to the current IFC and Axiolid crates.

**Breaking changes** (details in the entries below):

- *Package contract.* `Selector` gains `Expression`, `DerivedGroup` and
  `DerivedClass`; `ParameterValue` gains `Expression` and `TableFile`;
  `ParameterKind` gains `Expression`; `RuleSetPackage` gains `values`,
  `relations` and `groupings`; `ClassificationDefinition` gains `classes`;
  `RuleFolder` gains `annotations`; `PropertyValue::Measured`'s
  `dimension` becomes optional. None of these enums is `#[non_exhaustive]`,
  so exhaustive matches and struct literals must be updated.
- *Engine API.* `EngineError` gains `InvalidExpression`, `InvalidMeasured`,
  `InvalidValue`, `InvalidProvider`, `InvalidTableFile`, `InvalidGrouping`
  and `InvalidRelation`; a malformed `axioval:measured` name now fails
  compilation with `InvalidMeasured`, not `UnknownConcept` (#239).
  `ParameterType` gains `Expression` and `NumberExpression`, and
  `ParameterDescriptor` the public fields `per_object` and
  `expression_text`. `Finding` and `NotEvaluated` gain the public field
  `explanation`. `ReportColumn` gains the public fields `unit` and
  `exactness`. `Derivation` gains `AdjacentAcross`; the comparison's
  `Measure` gains `Mesh` and `Boundary`, and `Measurement` the field
  `witness`.
- *Service and adapter API.* `ProximityError` gains `Refused`, and
  `ProximityEvidence::try_new` and `plan_overlap_square_metres` take and
  return `Option<f64>` (#210). `SpaceError` gains `Unmeasured` and is no
  longer `Copy` (#212). The Axiolid adapter's exact boundary is an
  `ExactBody`: `AxiolidGeometry::exact_boundary` returns one,
  `ExactBoundary::brep` returns `Option`, and `ExactBoundary::into_brep`
  is replaced by `into_body`. `IfcSessionError` gains `Xml`.
- *IDS, BCF and decisions.* `axioval_ids::translate` returns
  `TranslateError` and refuses a whole document that fails the schema
  audit; `Export::to_xml` returns `DocumentError`; `Options` gains `filter`
  and is no longer `Eq`. `Decision::comment` and `FindingDecision::comment`
  become `comments`, both gain public review fields, `DecisionError` gains
  `Blank`, `axioval_bcf::import` and `import_topics` take `rule_labels`,
  and the BCF `Export` gains `unrendered`.
- *Removed.* `axioval_rules::GuardDiagnosis` is removed (`GuardDefect`
  stays), and `axioval-spec` is retired (see Removed).
- *Capability signatures.* A definitions package that declares a
  capability's signature by hand must declare its new optional parameters:
  `model-comparison` (`geometry`, `tolerance_metres`,
  `compare_relationships`), `ramp-geometry` (four), `stair-geometry`
  (`landing_clear_width_minimum`, `total_clear_width_minimum`),
  `opening-zone`, `local-circulation`, `component-clearance`,
  `keyed-limit` (`pair_key`, `door_type_defaults`, the `limits` column
  `other_side`), `quantity-takeoff`, `name-sequence`,
  `property-comparison` and `consistent-value`. Since #278 the
  descriptors are pinned (`crates/engine/rules/tests/golden/descriptors.json`),
  and no template changed one.
- *Outcomes of built-in capabilities.* `property-comparison` compares a
  stated `-0` equal to `0` (D20, #287). A range bound that is no number
  leaves the interval undecided instead of passing it (#287). Templates
  fail closed where a selection they bind cannot be listed whole, where
  the capability judged the objects it could list: `plan-coverage` (D23),
  `component-visibility` (D29), `external-wall-validation` (D30),
  `exit-separation` (D31), `numbering-consistency` (D33), `wall-spacing`
  (D34), `parking-bay` (D35), `distance` (D36), `containment` (D37),
  `clash` and `clash-matrix` (D38, which also refuse an empty
  `system_path`). `counterpart-coverage` and `effective-coverage` count
  every near counterpart of the subject's own kind (D27). Smaller scope,
  wording, rounding and evidence differences are recorded as D19, D21,
  D22, D24 to D26, D28, D32, D39 and D40 in the parity chapter.
- *Measured values.* A point a measurement answers is no longer exact by
  default: every value states the exactness of its evidence, so a point
  measured on a tessellation is cited inexact, and `boundary_area` and
  `bottom_above_level` round outward (#271).
- *Geometry and sources.* A curved mesh whose deviation the mesh compiler
  does not certify is unmeasured instead of judged on an unproven 1 mm; a
  warped authored face is no longer exact (#213); federated models that do
  not share the first model's frame are unmeasured instead of combined;
  derived linear placements follow IFC4.3 (a positive `OffsetLateral` lies
  left); an unstated `MapUnit` is the project length unit; ifcXML in the
  codec's own layout refuses positional attribute names; an IFC4X1 or
  IFC4X2 header is refused as unsupported. Exported IDS documents change
  byte-wise (the `openbim-ids` writer).

### Added

- **Expressions** (#226 to #238). `axioval_ir::contract::Expression` is a
  typed tree tagged by `kind` (unknown kinds and fields refused, every node
  optionally labelled): literals and `null`; property, parameter, derived,
  measured and table `lookup` reads; `not`, `and`, `or`, `implies`, `xor`;
  `compare`, `between`, `oneOf`, `noneOf`, `isDefined`, `isUndefined`;
  `if`, `coalesce`; arithmetic, `abs`, `min`, `max`, `round`, `floor`,
  `ceil`, `sqrt`, trigonometry, `convertSlope`, `inUnit`; text functions;
  `aggregate`; `ruleOutcome`, `selected`, `findingCount` and `deviation`.
  The language is total: no loops, recursion, user-defined functions or
  package code. `axioval_engine::expression` type and unit checks a tree
  when the ruleset is compiled (`EngineError::InvalidExpression` naming
  the path) and evaluates it per object: numbers are intervals with units,
  rounded outward where a float operation rounds; a straddling comparison,
  or an `if` on an undecided condition whose branches disagree, is not
  evaluated, named by its path; every leaf read is cited as evidence. The
  unit algebra and interval type are shared with takeoff. A decimal
  quantity literal is the double nearest the decimal it states (`30 mm`
  equals a stated `0.030 m`), and `round` with a decimal step yields the
  double nearest the decimal multiple.
  - **Truth** is Kleene's three-valued logic over true, false and `null`,
    with not evaluated kept apart and outranking `null` (#269): a
    comparison with `null` is `null`, so `not(x == 5)`, `x != 5` and
    `between` are `null` for an object stating no `x`; `null` stays `null`
    through `not`, `and`, `or`, `implies` and `xor`; an `if` on a `null`
    condition is `null` unless its branches agree; `noneOf` is `not oneOf`
    in every state; `any`, `all` and `none` read a `null` member as
    unknown, and `sum`, `min`, `max`, `average` and `distinctCount` are
    `null` when a member's value is. An expression requirement that is
    `null` is a missing-information finding (`requirement cannot be
    confirmed: … is null`), never a pass; a selector expression that is
    `null` selects nothing. `selected(r)` states whether another rule
    selected the object, so `implies(selected(r), ruleOutcome(r))` guards
    a rule's `null` outcome instead of passing vacuously; `coalesce(x,
    false)` or an `isDefined` guard states where `null` means false. The
    book's Expressions chapter has the truth table of every operator.
  - **Comparisons** decide through the one comparison every rule uses
    (#287, see Changed): dates on XML Schema's timeline
    (`2026-09-28+12:00` equals `2026-09-27-12:00`; a zoned and an unzoned
    date within 14 hours differ while their order is not evaluated), and
    case-insensitive `like` and `matches` fold case in the pattern, so
    `\D` stays a non-digit.
  - **Units.** `inUnit` restates a value in a written unit of its
    dimension (`{"kind": "inUnit", "operand": …, "unit": "mm"}`): the value
    is unchanged in coherent units and shown in that unit in explanations
    and in a message's `{label}` (`0.3 m` shows `300 mm`); a unit of
    another dimension (`UnitMismatch`, "it restates …") or one that does not
    parse is refused, and an operand known only when read is checked when
    evaluated. `%` is a unit symbol (scale 0.01, a plain number). A `sum`
    over no member is 0 in the unit its members' value is typed in, so
    `sum(…) ≤ 3 m²` holds with 0 m² for a wall without openings (#277):
    the compiled plan carries the ruleset's declared property and
    derived-value types (`expression::DeclaredTypes`), which the runtime
    installs for every run; only a value no declaration types sums to a
    plain 0.
  - **The `expression` capability** (`axioval:capability.expression`,
    #229, #235, #236) evaluates its `requirement` per selected object:
    true passes, false is a finding naming the failing subexpression and
    every value read with its interval, not evaluated leaves the object
    open with the reason and path. It takes an optional `deviation` (a
    plain number graded by the rule's severity bands) and a `message`
    whose `{label}` placeholders show labelled subexpressions, and takes
    the parameters its definition declares (`takes_authored_parameters`:
    scalars, string lists and tables with declared columns, read through
    `parameter` and `lookup`). Findings and not-evaluated outcomes carry an
    optional `explanation` (absent on the wire for every other rule): the
    subexpressions evaluated, each with its path, kind, label and value or
    reason, the deciding path always kept and at most 64 other steps; the
    HTML report and BCF topics show it.
  - **Derived values** (#230): a ruleset's `values` name expressions
    evaluated at most once per object and read as the reserved set
    `axioval:value` by selectors, expressions, property capabilities,
    takeoff columns, groupings and classifications; the compiler orders
    them and refuses an undeclared reference or a cycle.
  - **Expression selectors** (#231): `{"kind": "expression"}` selects the
    objects a truth expression holds for; `false` and `null` do not select,
    an undecidable one leaves the object not evaluated in every rule using
    it. It reads properties, measured and derived values, but no rule
    parameter.
  - **Computed parameters** (#232): a parameter a capability declares
    `per_object` may be an expression of its kind, and a per-object table
    may hold expression cells; the shared dispatch groups objects whose
    computed literals agree and runs the capability once per group. An
    object whose parameters cannot be computed, or compute an interval, is
    not evaluated. `property-predicate`, `distance`, `keyed-limit` and
    `stair-geometry` take computed bounds. `CapabilityRegistry::ids` and
    `CapabilityEvaluation::absorb` serve hosts.
  - **Aggregates** (#233): `count`, `sum`, `min`, `max`, `average`,
    `distinctCount`, `any`, `all` and `none` over the objects a
    relationship path, a derived group, a selector or a measured member
    list reaches, filtered by `where`, with `of: subject` reading the
    rule's checked object. An undecided member is never dropped: counts,
    sums and extrema widen to intervals, quantifiers hold or fail only when
    every possible membership agrees, averages are not evaluated.
  - **Other rules' outcomes** (#234): `ruleOutcome`, `findingCount` and
    `deviation` read how another rule judged the object (`null` where it did
    not select it, not evaluated where it left it open), ordered and
    cycle-checked as `ruleOutcome` selectors are.
  - **Text form** (#237): `parse_text` reads the canonical text form
    (arithmetic, comparisons, `and`, `or`, `not`, text literals, `if`,
    `coalesce`, `abs`, `sqrt`, `floor`, `ceil`, `round`). Takeoff's
    computed columns are parsed into the tree, or given as one, and checked
    and evaluated by the engine, so they may branch and read properties,
    derived classes and values, and aggregates; takeoff's own parser and
    evaluator are gone, every takeoff test passing unchanged. A descriptor
    marks a string parameter holding an expression's text
    (`expression_text`).
  - **Limits** (#238): a tree of more than 2048 nodes, aggregates nested
    more than two deep or excessive depth is refused; a run's expressions
    share an evaluation budget (`Runtime::with_evaluation_budget`, 100
    million nodes by default), after which every further expression leaves
    its object not evaluated as a resource limit. Seeded fuzz tests run the
    parser, checker and evaluator over thousands of random inputs: no
    panic, no reversed or infinite interval.

- **Measured values** (#239 to #255, #275, #289). `axioval_ir::measured`
  registers every `axioval:measured` name once: typed parameters,
  dimension and unit, the services it needs, its exactness, what leaves it
  not evaluated, whose value it is (`subject`: each object's, each
  source's or the project's) and English and German labels. Values are
  answered by trusted `MeasuredProvider`s (a capability's `measured.rs`,
  reusing the capability's own code) beside the registered capabilities;
  `measured_value` reads one outside a run and
  `CapabilityRegistry::measured_providers` lists what each measures. The
  registry now holds, among others, slopes, falls and tilts (`slope`,
  `slope_along`, `cross_fall`, `gradient_direction`, `inclination`, each
  per face piece or filtered by `face=facing`), angles (`angle_to`,
  `skew`, `bearing`), dimensions (`extent`, `length`, `thickness`,
  `perimeter`), clearances (`headroom`, `clearance_below`,
  `clear_width`, `clear_height`), distances (`distance`,
  `count_within`), areas, shares and coverage, door and window values
  (`door_clear_width`, `sill_height`, `threshold_step`, `swing_area`, …),
  profile dimensions and sections, space aspects, plan spans, levels
  (`level_elevation`, `level_index`, `height_above_ground`), stacks,
  shelving, coordinate systems, building envelopes, search results
  (`travel_distance`, `free_placements`, `plan_coverage`, …) and alignment
  stations and sections (below). **Measured member lists** (`steps`,
  `runs`, `guard_edges`, `face_pieces`, `recesses`, `axes_within`, …)
  are ranged over by an aggregate `over` a `measured` list and read their
  typed fields in `axioval:member`. A parameter may name the reading
  rule's parameters (`doors=@door_selector`, property references, tables,
  numbers, truths, angles) or the anchor (`@anchor`), bound once per rule
  before anything is measured (#289); `MeasuredParameterKind` gains
  `Choice`, `Choices`, `Vector`, `Polygon`, `Table`, `Number`, `Truth` and
  `Angle`. The reserved set `axioval:source` states a session's
  declared discipline and source metadata. A run memoizes measurements in
  a `MeasuredMemo` and reads values in batches
  (`MeasuredProvider::measure_batch`); `Measurement::Rounded` cites an
  exactly measured interval holding only rounding as exact,
  `Measurement::Approximate` an approximation as inexact even where it is a
  point, and `Citation` what a value was measured against. `axes_within` members state `centre_angle`, the angle `parking-bay`
  infers a bay's orientation by (#273). A value never states an undecided
  handrail side, landing depth or width as definite, and profile section
  values widen an unset fillet, flange edge or corner radius over every
  radius the family allows; an I-section stating no flange slope is not
  evaluated (#270). Measuring stays
  in built-in code: a package only names values. The Derived properties
  chapter lists every name; `tests/measured_exactness.rs` holds every
  provider to approximate evidence.

- **Capability templates** (#278, #280 to #287, #289 to #291). A built-in
  capability is defined as data, `axioval_engine::template::Template`: its
  outside contract (id, parameter descriptor, defaults) beside a
  composition of declaration checks in the capability's order and words,
  the host services it needs, message texts with placeholders, forms of
  values read by the shared evaluator, and a decision by a generic judge:
  `Within` (the range judge), `Compare`, `Unique`, `Consistent`,
  `Conforms`, `Proportion`, `Facets`, `Requirements`, `Compared`, `Each`,
  `Near`, `Items` (the items of a measured list), `Parts`, `Joined`,
  `Holds` (a composed truth) and `Pairs` (pairs by class), with group and
  scope forms (per source, per project, over members, two populations
  and derived ratios, graded findings). `RuleCapability::template`
  exposes it; `axioval_rules::templates` binds a rule into a flat plan
  and runs it. 58 capabilities run as templates: the generic judges
  (`object-count`, `related-count`, `unique-value`, `consistent-value`,
  `selector-conformance`, `relative-count`, `property-value`,
  `property-requirements`, `property-comparison`, `property-predicate`)
  and the capabilities of the rebuild issues: stairs and ramps (#280),
  doors, windows and openings (#281), plan, area, level and extent checks
  (#282), plan spans, distances and layouts (#283), guards and spaces
  (#284), clashes (#285), and the decision part of the search capabilities
  (#286), whose searches stay in built-in code and state their answers as
  measured lists (`free_floor_fit`, `route_verdicts`,
  `escape_verdicts`, `circulation_verdicts`, `allocations`, …). The
  remaining twelve (`expression`, `quantity-takeoff`, `model-comparison`,
  `manual-issue` and the simple property, profile, classification and
  container checks) are implementations as before. A golden test pins the outside
  contract of all 70 (`crates/engine/rules/tests/golden/descriptors.json`:
  id, parameter names, kinds, requirement, per-object and expression-text
  flags, table columns, grading and authored parameters). The catalogue
  lists each template with every form as one expression and its block
  tree (**expand**), and `axioval_rules::templates::fork` copies a rule
  bound to a template into the `expression` rule it composes (**fork**),
  carrying the rule parameters its measured values name; forms deciding
  per scope, per group or over a search's answer are not forked
  (`ForkError::Inexpressible`). A rule bound to a template exports exactly
  as before; a forked rule exports only where a profile states every node.
  The replaced implementations are kept as `axioval_rules::reference::*`,
  compiled only with the rules crate's `parity-reference` feature.

- **Parity harness** (#256, #276). `axioval_rules::parity` runs a
  capability and its re-expression over one model and lines their outcomes
  up per object, source and project: verdicts, severities, evidence
  exactness, finding counts, categories, rule summaries and measured
  values within a declared rounding, and for a template its messages,
  related objects and graded deviations too (`Parity::contract()`).
  `Runtime::run_recorded` and `run_session_recorded` return each rule's
  `RuleRecord` with its selection, so an object a rule passed is told from
  one it never selected (`RuleRecord::object_verdict`). Every template is
  held to its replaced implementation on every fixture, on generated
  inputs and on the outcomes recorded before its switch on ten pinned
  buildingSMART sample models (`fixtures/parity/models.json`, CC BY 4.0,
  fetched by `scripts/parity_models.py` into a cache outside tmpfs and kept
  only at their pinned SHA-256); CI runs that in its own `parity` job,
  which `check` requires. Private cases run under `AXIOVAL_PARITY_CASES`
  and fail closed once it is set. Every accepted divergence is classified
  in the book (D1 to D40) with its reason and decision, and a recorded one
  no longer shown fails.

- **Template benchmark** (#279, #292 to #294, #296).
  `crates/apps/cli/benches/templates.rs` runs each template against its
  replaced implementation on a generated fixture and every public model of
  its case, interleaved, and `scripts/bench.py` judges the records against
  `scripts/bench_budget.json`: at most 1.25 times the run time and 1.5
  times the peak heap per input, judged by Student's t interval at 99%
  over rounds of the bench at planned looks (2, 3 and 20 rounds), an input
  still undecided at the last look failing; inputs whose reference takes
  under 100 µs are judged together with 50 µs of slack each, and the heap
  with 64 KiB. The runner keeps a template's fixed cost close to the
  capability's: plans bound once per rule, measurements memoized per run,
  values read in batches, selections shared between rules, nothing
  formatted that a run does not show. Ten inputs hold a recorded exception
  with its own ceiling: `triangle-count` (1.6×) and `property-predicate`
  (1.45×) on the generated fixture, and eight known misses of 1.25 to
  1.30× accepted on 2026-10-07 with ceilings of 1.35× (1.4×) and tracked
  for removal in #296 (`door-swing` on the fixture, `keyed-limit` on the
  wall model, `space-validation` on three architecture models,
  `table-allocation` on three small models). CI runs the benchmark as a
  report; the gate is run locally under the build lock.

- **Authoring** (#261 to #265, #266, #268).
  - `axioval catalogue` (`axioval::catalogue`,
    `axioval_rules::catalogue::catalogue`) emits one deterministic JSON
    document a rule editor is generated from: every registered capability
    with its parameters and template, the measured values and member
    lists, expression node kinds with their fields and result rules,
    comparison operators, aggregate functions and sources, slope forms,
    selector kinds, relationships, units and the concepts of the
    definition packages given (`--definitions`). Every entry is labelled
    and explained in English and German; `--locale de`
    (`catalogue::localized`) writes one language, falling back to English
    deterministically and listing what fell back, and refuses an
    unsupported locale. The document carries `schemaVersion` (1.2.0 in this
    release) with stated compatibility rules; the engine refuses to build a
    catalogue missing a text, and a golden copy makes every change visible
    in review.
  - JSON Schemas of the package contract (#262): `definitions.schema.json`
    and `ruleset.schema.json` (draft 2020-12), generated from the
    `axioval-ir` types by `axioval_ir::schema` behind the opt-in `schema`
    feature, published with the documentation under `schema/` and
    versioned with the crate. A test regenerates them byte for byte and
    validates every package and expression fixture against them.
  - Rule drafts (#263): `draft::validate_rule` and `validate_expression`
    compile one rule, or one expression placed into a rule, in its ruleset
    context exactly as a check does, and report a refusal as a diagnostic:
    a stable code, the message, the expression path, a JSON pointer, line
    and column for a draft that does not parse, and the nearest known name
    for an unknown one. `axioval validate --rule`/`--expression` print them
    as JSON, `--serve` answers drafts as JSON lines, and with `--model` a
    valid draft is dry-run, the opt-in `ExpressionTraces` service recording
    every object's verdict and trace.
  - Block editors (#264): `axioval_ir::blocks` maps expressions, selectors,
    aggregate sources and canonical measured reads onto an editor-neutral
    block tree (`to_blocks`, `from_blocks`, driven by the catalogue's
    field tables, malformed trees refused with the block path). A generator
    emits rule JSON or `.mcs` only, never code.
  - IDS and export profiles (#266): profiles declare the expression node
    kinds they state (`ExportProfile::expression_kinds`, default none), and
    `axioval_export::precheck::unsupported_expression_node` names the first
    node one leaves out. IDS import writes an `expression` rule for a
    `totalDigits` or `fractionDigits` facet on an integer attribute
    (formerly a gap), and IDS export states such a rule as the facet it
    came from and refuses every other expression rule with
    `Refusal::Expression { path, kind, why }`; the conformance round trip
    stays 307 of 307.
  - The Pkl schema and `.mcs` of `axioval/mcs` mirror expressions and
    derived values (axioval/mcs#7).
  - The book's Composing rules chapter (#268) walks through four worked
    examples, each a tracked package under `docs/examples/composing` that
    `tests/composing_examples.rs` runs.

- **Architecture gates** (#267, #272, #274, #295). `scripts/architecture.py`
  (mutation-proven by `--self-test`) fails a capability without catalogue
  texts and holds the layering call site by call site: service trait
  methods are marked `// gate: measures <kinds>` or `// gate: reads`, and
  every call of a measuring method or piece of inline geometry in the
  rules crate is keyed in `scripts/measurement_ledger.json` to the
  registered values that provide it or to a reviewed search kind;
  `unregistered` entries are capped by a budget that only falls, now
  zero. It refuses a tolerance constant defined twice with one name and
  value across the engine crates, and a `cfg_attr` allowing dead or unused
  code under `parity-reference`; the lint section also runs clippy on the
  libraries and binaries without that feature, as a release builds them.

- **Alignments** (#252, #253). The measured values `station`,
  `offset[;side=left|right]` and `height_above_gradient`
  (`;alignment=<kinds>[;path=<steps>]`) locate an object's reference point
  along an alignment: the plan distance to its foot labelled through the
  alignment's station equations, its signed plan offset (left positive,
  IFC4.3's tangent, left, up) and its height above the gradient line, each
  an interval sure to hold the exact value. `alignment_curvature`,
  `alignment_radius`, `alignment_gradient` and `alignment_cant` read the
  alignment at that station; an alignment stating no cant has none.
  `station_section_area` and
  `station_section_thickness[;direction=up|lateral]` (with `;station=<m>`)
  measure the object's body in the vertical section normal to the
  alignment, as intervals derived in the engine from the section's
  interval region (the mesh's oriented cut, the band of mesh pieces within
  the deviation and the frame's error of the plane, and that radius), and
  `envelope_intrusions;bodies=<kinds>;envelope=<lateral:up,…>;from=<m>;to=<m>;step=<m>`
  counts the bodies reaching into a clearance envelope swept along a
  station range, from the sure to the possible intrusions. The sweep is
  sound between its samples: each step bounds how far the envelope moves
  from the centreline's certified derivative bounds and tests the meshes
  in 3D against the envelope grown by that bound, so a body crossing the
  envelope between two samples is found or left possible with the reason,
  never passed. They are answered by the new source-neutral
  `AlignmentService` (`AlignmentRequest`, `AlignmentPosition`,
  `AlignmentParameterRequest`, `AlignmentParameterValue`,
  `measure_section`, `measure_envelope`, `SectionRequest`, `Section`,
  `BodySection`, `SectionAxis`, `SectionPolygon`, `EnvelopeRequest`,
  `EnvelopeSweep`, `Intrusion`), whose parameter, section and envelope
  methods refuse by default. A foot before the start or beyond the end is
  not evaluated as off the alignment's range, never clamped; feet that
  cannot be told apart are ambiguous; several alignments selected are
  refused; none is an exact absence; without the service the values are a
  missing service. With `--geometry` the CLI registers an IFC
  implementation over each `IfcAlignment`'s centreline (its `Axis` curve,
  or the gradient curve `ifc-alignment` 0.6 composes), certifying the foot
  of the plan perpendicular with `axiolid-evaluate`'s derivative bounds,
  reading stationing from `Pset_Stationing` referents and cant from
  `IfcAlignmentCant`, and cutting the bridge's closed meshes; an unmeasured
  or open body, a body measured through its parts (for a section) and an
  alignment placed off the identity (openbimrs/ifc#357) are refused by
  name.

- **Products along alignments are placed by their linear placement**
  (#224). With `--geometry`, an `IfcLinearPlacement` is derived from its
  basis curve through `ifc-geometry` 0.10's evaluator-taking lowering
  (openbimrs/ifc#353) with the Axiolid reference curve evaluator, so a
  product placed by distance alone is measured instead of unmeasured. A
  cached `CartesianPosition` is checked against the derived position
  (`CachedPositionPolicy::Verify`): one farther than the model's precision
  leaves the product unmeasured with both positions named. An
  `IfcParameterValue` along an alignment stays refused by name; where the
  derivation would ignore a stated frame, a `PlacementRelTo` or an
  alignment placed off the identity (openbimrs/ifc#357), the product is
  unmeasured with that reason, never misplaced.

- **Hosts of Reference View openings are measured** (#218). With
  `--geometry`, an `IfcOpeningElement` whose every representation is
  `Reference` is taken as already applied to its host in an IFC4 or
  IFC4X3 file (`ifc-geometry` 0.10, openbimrs/ifc#351), as IFC4 states such
  a representation "is not subtracted": the host is measured from its
  `Body` as authored, and the opening's `Reference` solid is its void. The
  result's additive `geometry.openings_taken_as_applied` lists each host,
  opening and reason, and the evidence of every measurement of the host
  names the openings (`;applied-openings:<host>=<opening>+...`,
  `AxiolidGeometry::with_applied_openings`). An opening with no
  representation or another beside `Reference`, and any such opening in an
  IFC2X3 file, still leaves its host unmeasured.

- **Wholes measured through their parts** (#211). With `--geometry`, a
  physical product with no `Body` of its own that is decomposed into parts
  (`IfcRelAggregates` at any depth: stairs into flights and landings,
  roofs into slabs, curtain walls into members and plates, walls into
  layers, element assemblies) is measured as the union of its parts'
  bodies. It is exact when every part is, tessellated within the largest
  deviation of its parts otherwise, and has an exact body where every part
  has one (`AxiolidGeometry::compose`, `ComposedBody`,
  `with_composed_body`, `ExactBody::union`). Any unmeasured part leaves the
  whole unmeasured with a reason naming it; a product with neither body
  nor parts stays `no body representation`. Evidence states it
  (`;union:<whole>=<n>-parts`), volumes are bounded piece by piece so
  overlapping parts are never counted twice, and the result's additive
  `geometry.composed` counts the wholes. A whole and its own parts share
  material (`ProximityService::shares_body`, default `false`), so `clash`,
  `clash-matrix`, `containment` and `distance` never pair them.

- **Not-evaluated inventory** (#186). `scripts/not_evaluated_inventory.py`
  ranks the causes of not-evaluated outcomes and unmeasured objects across
  saved check results, attributing an outcome to the unmeasured object it
  involves, deterministically; `scripts/inventory/` holds a broad
  geometric rule set bound to IFC2X3, IFC4 and IFC4X3. The book's
  not-evaluated inventory ranks 14 real models and, after #210 to #214,
  each cause before and after: 3,424 outcomes on 13 models instead of
  28,631 on 14, with the new top causes filed (#217, #218, #219, #221,
  #222) and the two models over the time limit (#220).
- **Geometry comparison between exact boundaries.** (Refs #163) The mesh
  mode of model comparison (`geometry: mesh`, `axioval compare
  --geometry-mode mesh`) now measures a body between the two revisions'
  exact boundaries where both have one, with axiolid-measure's certified
  `boundary_hausdorff_distance`, whatever the meshes' fidelity: a round
  column, whose tessellated mesh was never compared, is now unchanged when
  re-exported and changed when moved beyond the tolerance. Such a distance
  is the new measure `boundary`, its finding citing both boundaries as
  exact evidence (`comparison:exact-boundary:<object>`) beside the witness
  (`comparison:witness:boundary:…`). Boundaries the kernel cannot match
  face to face may come back wider than asked; the interval is sound and
  judged as every measure is (changed above the tolerance, unchanged
  within it, not evaluated when it straddles it), never by its width. Bodies
  without a boundary on both sides are measured on their meshes as before.
  The proximity contract gains `ExactBoundaryHandle` (an opaque boundary a
  `BodySurface` may carry, `with_exact_boundary`), `SurfaceBasis` and
  `SurfaceDistanceEvidence::try_from_boundaries`/`basis`; the Axiolid
  adapter hands out registered boundaries with each surface. `axioval
  compare --geometry-mode mesh` now builds exact boundaries as `check
  --geometry` does; `--no-exact-boundaries` meshes only.
  **Breaking:** `Measure` gains the variant `Boundary`.
- **Exact boundaries for IFC bodies.** (Closes #195; axiolid/kernel#223,
  #228, #229, #230, #234, #236, #237, #243, #244, #251) `axioval check
  --geometry` builds the exact boundary of every body whose construction is
  exact and registers it beside the mesh, so distances between curved
  bodies are certified on IFC models: a round column 0.8 m from a wall, or
  a tilted round member, clears a 0.79999 m minimum that its mesh, within
  1 mm, leaves open. The new `axioval_axiolid::exact_boundary` builds the
  solid from the same Axiolid geometry graph the mesh is compiled from:
  extrusions of rectangle, circle, ellipse, section and line-and-arc
  profiles with any number of voids, revolutions of the same profiles (an
  ellipse excepted), and disks swept along one segment or one arc (the
  directrix read with the kernel's public `exact_directrix`), under any
  rigid placement (tilted, horizontal, turned, mirrored, mapped items
  composed), placed once with the kernel's `ExactBRep::transformed`. A
  scale or shear, an ellipse revolved and a directrix with corners keep
  their mesh alone, with the reason.
  - **Bodies of several items** (a column on its footing) are built item by
    item in their own frame with the placement above kept apart
    (`ExactBody`, `AxiolidGeometry::with_exact_body`), measured with the
    kernel's `body_boundary_distance` and, between revisions,
    `one_sided_body_boundary_hausdorff_with_budget`, and certified in plan
    over every item pair (`body_plan_boundary_distance`,
    `body_plan_boundary_clearance`, `body_plan_overlap`). Items the kernel
    cannot unite (overlapping, nearly sharing a face, touching on a plane no
    axis is normal to) keep the mesh for the surface distance.
  - **Booleans.** A difference of placed extrusions (`IfcOpeningElement`
    voids, `IfcBooleanResult` differences, several nested) and a clip by a
    half-space, bounded by a polygon or not (`IfcBooleanClippingResult` of
    `IfcHalfSpaceSolid` or `IfcPolygonalBoundedHalfSpace`), in any order
    with the body's openings, are built with the kernel's
    `ReferenceExactCompiler` and its `BooleanReport`; a clipped body's
    extent is read from its edges, so a clipped wall's agrees with its mesh.
    A boolean is first built at no tolerance and, where that is refused (a
    contact that holds only up to rounding), within a micrometre. An empty
    report is the exact boolean of the operands as given, so a wall less
    openings placed along the axes, or crossing a turned wall's faces, a
    round hole touching a planar face (a web hole touching an I-beam's
    flange, root fillets included; a window touching a wall's top) and I
    sections of decimal (IPE, HEA) sizes are exact (a round hole under a general placement is perturbed
    by the reported `PlaneTouchesCylinder` reading, its mesh certified, so
    such a beam is measured and its openings decided); exact bodies certify
    plan overlaps and are compared between their boundaries. A non-empty report
    marks the body perturbed (`ExactBody::perturbation_metres`) by at least
    the reported magnitudes (a few femtometres for an opening flush with a
    turned wall's face), even where every magnitude is zero
    (`ExactBody::with_perturbation` marks a body inexact whatever the
    value): every certified distance on it is widened by that, it never
    certifies a plan overlap, and a comparison measures its meshes instead.
    Every boolean body also carries the kernel's reported rounding floor
    per boolean (`BooleanReport::rounding_floor`,
    `ExactBody::rounding_metres`, `widening_metres`), which widens its
    certified distances and leaves it exact. Unions, intersections and
    operands that are no extrusions are refused by name. `axioval check
    --geometry` certifies a pipe's distance through a window that its mesh
    leaves open.

  `AxiolidGeometry::check_exact_boundary` refuses a boundary whose
  closed-form extent differs from the mesh's by more than its chord
  deviation. A boundary is registered only when some tessellated body has
  one. `--no-exact-boundaries` meshes only; the result's additive
  `geometry.exact_boundaries` counts them. `axioval-axiolid` now depends on
  `axiolid-construct`, `axiolid-curve`, `axiolid-evaluate`, `axiolid-model`
  and `axiolid-profile`.
  **Breaking** for the adapter's API: an exact boundary is an `ExactBody`
  (items, placement, perturbation); `AxiolidGeometry::exact_boundary`
  returns one, `ExactBoundary::brep` returns the solid of a one-item body
  only (`Option`), and `ExactBoundary::into_brep` is replaced by
  `into_body` for `AxiolidGeometry::with_exact_body`.
  `with_exact_boundary` still registers one exact solid.
- **Ramp rails that obstruct an adjoining accessible surface.** (Closes #154)
  `ramp-geometry` gains `check_rails_obstruction` with
  `accessible_surface_selector`: the ramp's rails (those measured along
  its runs and selected pieces touching them) whose plan footprint
  overlaps a selected surface's, by the proximity service's plan overlap
  as `distance` with `projection: plan_overlap` measures it, are a
  finding. A tessellated overlap left open is not evaluated.
  **Breaking:** the capability's signature gains two optional parameters.
- **Ramp handrail continuity across intermediate landings.** (Closes #153)
  `ramp-geometry` gains `check_continuous_handrails` and
  `handrail_continuity_tolerance` (defaulting to
  `handrail_gap_maximum`, else none): across each landing between
  consecutive runs, the last rail piece along a side of the lower run and
  the first along the same side of the upper one must be joined by
  selected rails each within the tolerance of the next, measured in space
  by the proximity service, as a stair's handrail across its landings
  (the stair's judgement, now shared). Rails stopping 0.4 m short of each
  other fail a 0.1 m tolerance; a gap straddling it is not evaluated.
  **Breaking:** the capability's signature gains two optional parameters.
- **Stair landing clear width and the least clear width of a stair.** (Closes #155)
  `stair-geometry` gains `landing_clear_width_minimum`: the landing
  at each end of a flight (in whole-stair mode, each landing between
  flights) is measured across the direction leaving the flight between
  the `clear_width_obstacles` bounding it, within the clear-width band
  above its level; a landing a side of which no selected obstacle
  reaches is not evaluated. `total_clear_width_minimum` bounds the
  least of the flight's and its landings' clear widths, or in whole-stair
  mode the least over the stair's flights and intermediate landings, on
  the stair; an unmeasured width leaves a pass not evaluated. Both need
  `landing_objects` and the clear-width obstacles and band.
  `WalkingSurfaceService` gains the defaulted `measure_landing_clear_width`
  (`LandingClearWidthRequest`, `LandingClearWidthEvidence`,
  `LandingClearWidth`), answered by the Axiolid adapter. **Breaking:** the
  capability's signature gains two optional parameters.
- **Relation pairs supplied beside the model.** (Closes #181)
  A relation `by: {kind: "supplied"}` (optional `columns` naming the
  `from`/`to` headers, optional `scheme`) takes its pairs from the host at
  check time, so one rule package serves every project:
  `SuppliedPairs::read` reads them from a CSV file or an xlsx sheet with
  the table-file reader and `ExecutionPlan::supply_relation` hands them to
  the run; `axioval check --relations <id>=<file.csv|file.xlsx#sheet>`
  (repeatable) does both and records each file's SHA-256 in the result's
  `relation_files`, every pair's evidence citing it. A file for an
  undeclared relation, or one that cannot be read or has other columns,
  fails before checking; a supplied relation given no file is never an
  empty relation: every rule walking it is not evaluated and `check`
  warns `relation-pairs-not-supplied`. Unknown objects are reported as
  for listed pairs.
  **Breaking:** `RelationKey` gains the variant `Supplied`.
- **User-defined relations between objects.** (Refs #181)
  A ruleset's `relations` declare relations the model does not state,
  such as the pumps serving each room: `from` and `to` selectors and
  pairs either listed (a `table` or `tableFile` of `from`/`to` text cells
  naming objects by identity or by an external id `scheme`) or matched by
  equal property values. The relationship
  `axioval:derived.relation;id=<id>` follows them in every relationship
  path, `related` selector, `property-comparison` and takeoff `related`
  column. An unreadable selection or key leaves the pairs it could change
  undecided; a listed pair naming an unknown object is never dropped: it
  undecides its other end, `unknown_relation_objects` lists it and
  `axioval check` reports it as the integrity issue
  `relation-object-unknown`.
  BREAKING CHANGE: `RuleSetPackage` gains `relations` and `EngineError`
  the variant `InvalidRelation`.
- **Rule parameter tables from data files in the package.** (Refs #180)
  A `table` parameter may name a CSV file, or a named sheet of an xlsx
  workbook, shipped in the package (`{"type": "tableFile", "path",
  "sheet", "sha256", "columns"}`), its columns declared with their
  headers, kinds and a quantity's unit. `load_table_files` and
  `load_definition_table_files` read the files through `PackageFiles`
  (`PackageDirectory`) and refuse an unsafe path, another SHA-256, a
  missing or undeclared column and any cell not of its column's kind; a
  formula cell is refused, never read from its cached value. The binder
  checks the declared columns against the parameter's table and binds the
  rows exactly as the same rows written inline. The CLI reads table files
  beside each package file.
  BREAKING CHANGE: `ParameterValue` gains `TableFile` and `EngineError`
  `InvalidTableFile`.
- **HTML reports of a check run, from templates.** (Refs #178)
  The new sink `axioval-html` (facade feature `html`) renders a report as
  one self-contained HTML file: a cover with the overall status, the
  summary, rules, categories, findings with their objects, locations and
  decisions, not-evaluated outcomes, stale decisions and report tables,
  with inline print-ready style (A4 pages, repeated table headers) and no
  external resource or script. Templates are data: HTML with placeholders
  (`{{summary}}`, `{{tables}}`, ...) and nothing else, so a custom
  template reorders, restyles or leaves out sections but runs nothing; one
  that leaves out `{{summary}}` or `{{not-evaluated}}` is refused. Numbers
  are never rounded, so an interval shows both bounds. `axioval check` and
  `compare` write it with `--html FILE`, `--html-template FILE` and
  `--html-title TEXT`, dated `SOURCE_DATE_EPOCH` when set. PDF is left to
  printing the HTML in a browser.
- **Spreadsheet output for findings and takeoff tables.** (Closes #177)
  The new sink `axioval-xlsx` (facade feature `xlsx`) writes a report as
  an `.xlsx` workbook through `rust_xlsxwriter`: a `Findings` sheet with
  every finding and then every not-evaluated outcome, and one sheet per
  report table. A table's numbers are numeric cells in the unit its
  header names, an interval is written as its two bounds and never
  collapsed, and each number's exactness (`exact`, `bounded`, `not
  evaluated`) is written beside it; an unknown value is a shaded blank.
  The caller supplies the creation time, so identical input writes
  identical bytes. `axioval check` and `compare` write it with
  `--xlsx FILE`, created at `SOURCE_DATE_EPOCH` when set.
- **ifcXML models.** (Closes #190) `import_ifc_xml_session` reads an
  ifcXML document through `ifc-xml` 0.4 into the model its STEP form parses
  to and binds it by the STEP reader's own session path, so it answers
  every rule, and is meshed, as the STEP file is; `read_ifc_xml` and
  `is_ifc_xml` serve hosts, and `axioval check` reads ifcXML models with
  the source `ifc-xml:<file>`. Both the buildingSMART XSD configuration
  (IFC4 ADD2 TC1 and IFC4X3 ADD2, objects numbered in document order) and
  the codec's own layout are read. The codec's own layout is read
  schema-strict: a value is typed from its attribute's declaration, never
  its text, so `Name="1"` is the label `1`; positional attribute names
  (`a0`, ...) are refused, since they do not say which attribute a value
  is. A document in another arrangement is refused
  (`IfcSessionError::Xml`), never misread, and a start tag of more than
  256 attributes or 8 namespace declarations is refused before the codec
  parses it. **Breaking:** `IfcSessionError` gains the variant `Xml`.
- A REAL written without the decimal point ISO 10303-21 requires (`1E-05`),
  common in real exports, is read as the real it spells instead of
  refusing the file, and each such token is reported as a
  `step.real-without-decimal-point` integrity warning
  (`REAL_WITHOUT_DECIMAL_POINT`). Every other malformed record still
  refuses the file. `read_ifc_step` reads a STEP file into the model the
  session reads; the CLI's geometry bridge uses it.
- **Coordinate consistency across federated models.** (Closes #194)
  The new `coordinate-consistency` capability compares every source's
  coordinate system with a reference source's (`reference`, a discipline,
  or the first source): world frame, true north, map conversion (target
  system, offset in metres, rotation, scale) and site placement, within
  `length_tolerance`, `angle_tolerance` and `scale_tolerance`. A source that
  differs is a finding naming it and every difference; a statement only one
  side makes, an unknown site or map unit and an unreadable system are not
  evaluated; a source without a map conversion is not evaluated
  (`NotRecorded`), or a finding with `require_map_conversion`.
  `compare_coordinate_systems`, `CoordinateConsistency` (with
  `shares_frame`), `CoordinateAspect` and `CoordinateTolerance` expose the
  comparison to hosts. `SourceCoordinateSystem` gains the site placement
  (`SitePlacement`, `with_site`, `site`), unknown unless the service states
  it; the IFC adapter reads the one `IfcSite`'s placement, and its
  coordinate-system evidence locator gains `:site:#<id>`. Federated geometry
  is never re-aligned: `axioval check --geometry` declares every physical
  object of a model that does not share the first model's frame (world
  frame and map conversion), or whose coordinate system cannot be read,
  unmeasured with the reason, so a clash with it is not evaluated rather
  than measured in the wrong place. Models without a project length unit
  state no exact frame, so their geometry is no longer combined with
  another model's.
- **Derived fire compartments.** (Closes #184) A grouping
  `by: {kind: compartment, separators, boundary, tolerance, overlap}`
  derives the connected regions of its members not separated by a
  `boundary` element: members join across a separator `boundary` does not
  select when they lie on its opposite faces (`adjacent-across`), and where
  they touch without a boundary element between them. Each region is a
  derived group keyed by its least member, measured as the union of its
  members' footprints, so `keyed-limit` with `plan-area` bounds the
  compartments' area: two rooms separated by an EI 90 wall form two
  compartments, joined by a plain wall one. A join that may or may not
  hold leaves the compartments it could merge undecided, and faces that
  cannot be read leave every compartment undecided. **Breaking:**
  `GroupingKey` gains the variant `Compartment`.
- **Derived groups by property value or classification.** (Closes #183)
  A ruleset's `groupings` group selected `members` by equal values of a
  property (`by: {kind: property}`, a derived class included) or equal
  codes in a classification system (`by: {kind: classification}`). Each
  group is a derived object `axioval:group/<grouping>/<value>`, selected
  by the new `derivedGroup` selector, reached from its members through
  `axioval:derived.group;by=<grouping>`, stating its `key` and `members`
  count in the reserved set `axioval:group`, and measured (`area`,
  `plan-area`) as the union of its members' footprints. Rooms with flat
  number 1, 1 and 2 form two flats, and `group-composition` checks each
  flat's rooms and reports a room without a number through
  `ungrouped_selector`. A member whose value cannot be read leaves every
  group of its source undecided, never ungrouped. `keyed-limit` keys and
  `plan-area` property sums now read resource objects and derived groups
  too. **Breaking:** `RuleSetPackage` gains `groupings`, `Selector` the
  variant `DerivedGroup`, `EngineError` the variant `InvalidGrouping`,
  `ResourceObjects` the method `with_groups`, and `OutcomeRefiner` the
  defaulted method `read_property`; `is_derived_set` holds for
  `axioval:group`.
- **Spaces adjacent across a wall or slab without stated boundaries.**
  (Closes #160) The derived relationship
  `axioval:derived.adjacent-across;tolerance=<m>;overlap=<m>` (defaults
  0.05 and 0.3) relates a separating element to every space within the
  tolerance of one of its faces: along at least `overlap` metres of a
  straight wall, in the height the two share, or over at least `overlap`²
  square metres of a flat slab's footprint. Each edge records the face
  (`across_side`), so spaces adjacent across the element are those on
  opposite faces; a wall with a room on one side only relates to that room
  and records its other face as `none`. The pair is three-valued: a room
  straddling the tolerance (exactly at it, or a tessellation within its
  chord deviation of it) refuses the answer, never counted either way.
  Stated space boundaries win: the session answers an element from its
  `axioval:relationship.space-boundary` edges wherever it has any
  (`across_stated`) and asks geometry only about the others.
  `AxiolidDerivedRelationshipService::with_separating_element` declares
  walls and slabs; the CLI declares every `IfcWall` and `IfcSlab`.
  **Breaking:** `Derivation` gains the variant `AdjacentAcross`.
- **Geometry differences by certified surface distance.** (Closes #163)
  `model-comparison` gains `geometry` (`bounds` or `mesh`) and
  `tolerance_metres`: with `geometry: mesh` each matched pair is compared by
  the certified two-sided Hausdorff distance between the two bodies'
  surfaces in world coordinates, so a wall whose opening moved 0.5 m inside
  unchanged bounds has changed geometry, and a re-exported identical wall is
  unchanged. A distance straddling the tolerance is not evaluated, a
  tessellated body is refused (not evaluated, never unchanged), and a
  change carries its witness points as evidence
  (`comparison:witness:mesh:…`). `ComparisonRequest::with_mesh_geometry`,
  `GeometryMode`, `Measure::Mesh` and `Witness` expose it to hosts, and
  `axioval compare --geometry --geometry-mode mesh` runs it over two files,
  recording each change's `witness` and the comparison's `geometry_mode`.
  The proximity contract gains `body_surface` and `measure_surface_distance`
  (`BodySurface`, `SurfaceDistanceRequest`, `SurfaceDistanceEvidence`,
  `DirectedDistance`, `SurfaceDirection`), defaulting to `Unavailable`, so
  one session's service can measure its body against another session's;
  `AxiolidProximityService` answers them with axiolid-measure's
  `hausdorff_distance` for exact meshes only. **Breaking:** definitions
  bound to `model-comparison` must declare the optional parameters
  `geometry` (`string`) and `tolerance_metres` (`number`); `Measurement`
  gains the public field `witness` and `Measure` the variant `Mesh`.
- **Opening distance from supports scaled by the beam.** (Closes #156)
  `opening-zone` gains `support_distance_ratio` and
  `support_distance_reference` (`span` or `depth`): the distance an opening
  keeps from each support is `max(support_distance, ratio × reference)`,
  measured per beam from its body's extent along `length_axis` (span) or
  `height_axis` (depth). With `max(0.5 × depth, 0.25 m)`, a 0.60 m deep beam
  requires 0.30 m and a 0.40 m deep one 0.25 m; the finding names both.
  The requirement is an interval holding the exact product, and a distance
  it straddles is not evaluated. A fixed `support_distance` alone behaves
  as before. **Breaking:** definitions bound to `opening-zone` must declare
  the optional parameters `support_distance_ratio` (`number`) and
  `support_distance_reference` (`string`).
- **Entrance checks in local circulation.** (Closes #152)
  `local-circulation` gains two space-level checks, both off by default so
  existing rules are unchanged. `require_entrances` makes a space no door
  or opening reaches along `access_path` a finding on the space, even when
  it holds no component. `check_entrance_width` judges each entrance's
  clear width against `width_metres`: a 0.80 m door into a room whose path
  must be 0.90 m wide is a finding relating the door. The width is read
  through the same steps as `keyed-limit`'s `clear-width`
  (`clear_width_property`, `clear_width_from_leaves`, `overall_width` with
  `width_deduction`). An undecided entrance, an unreadable width or one
  straddling the path width leaves the space not evaluated.
  **Breaking:** definitions bound to `local-circulation` must declare the
  optional parameters `require_entrances` and `check_entrance_width`
  (`boolean`), `clear_width_property` and `overall_width`
  (`propertyReference`), `clear_width_from_leaves` (`string`) and
  `width_deduction` (`quantity`).
- **Clear area in front of a door sized by its clear width.** (Closes #151)
  `component-clearance` gains `depth_mode` `less_clear_width`: the depth
  is `max(depth_minimum, depth - clear width)` (at most `depth_maximum`),
  so with a 1.50 m total and a 1.20 m minimum a 0.90 m door needs 1.20 m
  and a 0.20 m door 1.30 m. The clear width is read as `keyed-limit`'s
  `clear-width` reads it (`clear_width_property`, `clear_width_from_leaves`,
  `overall_width`, `width_deduction`). A width known only as an interval
  gives a depth interval, decided only where the deepest and the
  shallowest area agree; an unreadable width is not evaluated, and every
  outcome names where the depth came from. `keyed-limit`'s `clear-width`
  and the entrance widths of `local-circulation` also accept a stated
  clear width given as a measured interval of lengths, judged only where
  every width in it agrees.
  **Breaking:** definitions bound to `component-clearance` must declare the
  optional parameters `clear_width_property` and `overall_width`
  (`propertyReference`), `clear_width_from_leaves` (`string`) and
  `width_deduction` (`quantity`).
- **Default door dimensions per door type.** (Refs #150) `keyed-limit`
  gains `door_type_defaults`, a table of defaults per door type: a row
  applies by the operation type the door's leaves state (`operation`, a
  text pattern) and an `applies_to` selector, the first matching row being
  the door's type, and gives a `width_deduction`, a `height_deduction`, a
  `threshold_height` and a `glazing_ratio`. A default is used only where
  the door states no value: `clear-width` takes the overall width less the
  type's deduction (before the rule's `width_deduction`), `clear-height`
  a head lining or threshold the door does not state, `threshold-step` a
  threshold it does not state, and the new quantity `glazing-ratio` (a
  stated fraction such as `Pset_DoorCommon.GlazingAreaFraction`) the
  type's ratio. Every finding names the defaults it used and cites each by
  an inexact `axioval:default.door-type` evidence entry; a stated value
  that cannot be read is never replaced, and an undecided type row leaves
  the door not evaluated. `overall_width` now needs `width_deduction`,
  `door_type_defaults` or both. IFC records no glazing per panel, so a
  leaf's own glazing ratio is not derived.
  **Breaking:** definitions bound to `keyed-limit` must declare the
  optional table parameter `door_type_defaults` with the columns
  `operation` (`textPattern`), `applies_to` (`selector`),
  `width_deduction`, `height_deduction`, `threshold_height` (`quantity`)
  and `glazing_ratio` (`number`).
- **Door and window limits per pair of space types.** (Closes #149)
  `keyed-limit` gains `pair_key`, naming a key read as the unordered pair
  of the space types on either face of the object along
  `axioval:derived.adjacent-space` (alone, forward), and the `limits`
  column `other_side`. A row names one side in `key_<n>` and the other in
  `other_side`, either blank or `*` for any, and applies in either order:
  an `office` / `corridor` row takes a door between a corridor and an
  office whichever side is which. Rows rank by how many sides they name
  first, so a door between two offices takes `office` / `office` over
  `office` / `*`; equally specific rows apply only when their bounds agree
  and otherwise leave the object not evaluated. A face that opens to the
  outside is the reserved key `exterior` (a door reaching no space is
  `exterior` and `exterior`), and a space stating `exterior` itself is
  unknown. Every quantity uses it, so a window between two differently
  typed spaces is judged by its pair row instead of being not evaluated.
  Without `pair_key` nothing changes. **Breaking:** definitions bound to
  `keyed-limit` must declare the optional `string` parameter `pair_key`
  and the optional `textPattern` column `other_side` of `limits`.
- **Computed takeoff columns.** (Closes #176) A `quantity-takeoff`
  column of kind `computed` derives its values from other columns of the
  same member with `measure_<n>_expression`: `+`, `-`, `×`, `÷`, `min`,
  `max`, parentheses, and number and quantity literals (`42.5 EUR/m²`).
  The expression is parsed and unit-checked when the rule is bound, never
  run as code: an unknown name or unit, mixing dimensions in `+`, `-`,
  `min` or `max` (a length plus an area), two currencies or a result in no
  reportable dimension are invalid declarations. A `property` or `related`
  column declares the unit its values are stated in with
  `measure_<n>_unit` (a value in another dimension is unreadable; a
  `related` column with a unit sums to an exact zero over no object
  reached). Values are computed per member over intervals and aggregated
  like any column, so `cost = area × 42.5 EUR/m²` fills per member and sums
  per group; a missing input gives no value, never zero, and a divisor
  whose interval holds zero gives none. A number column counting a
  currency carries its unit: `ReportColumn` has `unit: Option<String>`
  (`ReportColumn::amount`, `ReportColumn::unit_symbol`), written on the
  wire only for such a column and shown in summaries and CSV headers.
  **Breaking:** `ReportColumn` has a public `unit` field, which a struct
  literal must name; `quantity-takeoff` declares the new optional
  parameters `measure_<n>_expression` and `measure_<n>_unit`.
- **Takeoff column kinds.** (Closes #175) A `quantity-takeoff` column
  declares its kind with `measure_<n>_kind`: `property` (the default, as
  before), `related` (a property of the objects a relationship path
  reaches, `measure_<n>_path` in the selector path grammar: numbers of one
  dimension summed, texts listed, so a door's storey name reads through
  `IfcRelContainedInSpatialStructure:backward`), `boundary_area` (the area
  of a space's declared boundaries whose bounding element
  `measure_<n>_bounding` selects, measured by the space-boundary coverage
  service within `boundary_plane_tolerance`), `property_set` (every
  property of `measure_<n>_property_set`, one column per property found, in
  property-name order) and `profile` (the body's swept profile as
  `allowed-profile` reads it: type, name and every dimension found). A
  takeoff declares up to eight columns (`measure_1` to `measure_8`). The
  new aggregate `values` lists a column's distinct values (`F30, F90`),
  counting a possible member's value only where it is listed already, and
  is the default for `related`, `property_set` and `profile`. Undecided
  bounding elements widen a boundary area and leave the space not
  evaluated; an absent value is never zero. Every takeoff column states its
  exactness: `ReportColumn` has `exactness: Option<ColumnExactness>`
  (`exact` or `bounded`, written on the wire only when stated). The table
  name and the existing column ids are unchanged.
  **Breaking:** `ReportColumn` has a public `exactness` field, which a
  struct literal must name; `quantity-takeoff` declares new optional
  parameters, so a definition package declaring its signature by hand must
  add them.
- **Export profiles, shared by every target.** (Closes #197) The new core
  crate `axioval-export` holds the `ExportProfile` trait (an open string
  id, `export(definitions, ruleset) -> ExportOutcome`, and optional report,
  takeoff and classification exports that default to unsupported), the
  `ExportOutcome { artifact, exported, losses, contents }` and `Loss {
  path, kind, reason }` with two kinds: `Refused` (the item's checking
  meaning cannot be expressed, so it is left out) and `Degraded` (structure
  or presentation reduced, every verdict unchanged). Anything that would
  change a check's result is refused, never degraded, pinned by an API
  test. The rule comparator (`canonical`, `substitute`,
  `first_difference`) and the gate, grading, severity and group pre-checks
  moved out of the IDS exporter into `axioval_export::compare` and
  `axioval_export::precheck`, so every profile judges exactness alike; the
  IDS export is unchanged and its corpus round trip stays 307 of 307.
  `axioval_ids::IdsProfile` (id `ids`) is the IDS export as a profile, and
  `axioval export --profile ids --definitions … --ruleset … --out …`
  behaves exactly like `axioval ids export`, which stays as an alias. A
  host application implements its own format's profile out of tree,
  depending on `axioval-export` and `axioval-ir` only.
- **Hierarchical classifications.** (Closes #198) A ruleset classification
  may declare `classes`: a tree of classes with an id, an optional code, a
  localized name and an optional parent, the roots at level 1. Rows then
  assign declared classes, leaves or inner ones. The class at a level of
  the tree reads as `<id>;level=<n>` in `axioval:classification` (an object
  classified above the level has no class there), so `quantity-takeoff`
  groups by any level with no new parameter or column. The new
  `derivedClass` selector selects a derived class, with
  `includeDescendants` together with every class below it. Compilation
  refuses blank or repeated class ids and codes, undeclared parents,
  cyclic parents, rows assigning undeclared classes, levels beyond the
  tree and a `derivedClass` naming an undeclared class
  (`axioval_ir::contract::ClassTree` checks the tree). A classification
  without `classes` is flat and behaves and serializes as before.
  **Breaking:** `ClassificationDefinition` has a `classes` field, which a
  struct literal must name, and `Selector` has the variant `DerivedClass`,
  which an exhaustive match must handle.
- **Java object serialization stream codec.** (Closes #199)
  The new crate `axioval-java-stream`, in the new `crates/codecs/` group,
  reads and writes Java object serialization streams. It is written from
  the public *Java Object Serialization Specification* and knows no
  application's classes. It covers every `TC_*` record, including class,
  proxy and enum descriptors, handles and back-references, resets, block
  data and aborted writes, and every `SC_*` flag, with strings kept as
  modified UTF-8. `read` returns a graph of records, and
  `Stream::to_bytes` writes it back byte for byte, handle order included.
  Custom `writeObject` and `writeExternal` data stays ordered opaque block
  data and objects. A builder (`Stream::add`, `push`) writes new graphs,
  and the writer assigns their handles. On untrusted input, the reader
  never panics, checks every length before allocating, and enforces
  `Limits` on depth, handles, array and string length and total memory.
  Tests cover streams a Java program writes over its own test classes
  (committed with its source), streams built by hand, and truncated,
  corrupted and random input. The one refusal is externalizable data
  written with protocol version 1, which only its class can delimit.
- **Exporting rules as IDS.** (Closes #196; with it #165)
  `axioval_ids::export` and `axioval ids export --definitions d.json
  --ruleset r.json --out rules.ids` write the rules IDS 1.0 states exactly
  as an IDS document: entity with predefined type, attribute, property
  (required, value, data type, prohibited, with patterns, enumerations and
  bounds), classification, material and part-of facets, and `object-count`
  as the applicability's cardinality. A rule is exported only when
  translating the specification it reads as gives the rule again, concept
  for concept; every other rule (a clash, a distance, a gated or warning
  rule) is listed with a `Refusal`, and the command exits 4, or 1 when
  nothing is exportable. A translated package re-exports the specifications
  it came from: every folder `translate` writes keeps its specification as
  IDS XML in the `ids:specification` annotation, the root keeps the
  document's `<info>` under `ids:info.*`, and a complete specification
  without rules now writes an empty folder. All 307 buildingSMART test
  cases that translate without a gap round-trip to the same
  specifications, packages and findings, and validate against `ids.xsd`.
  Documents are written by the `openbim-ids` writer (see Changed).
  **Breaking:** `RuleFolder` has an `annotations` field (namespaced keys,
  text values, omitted when empty), which a struct literal must name; the
  engine never reads it.
- **Certified distance for curved bodies.** (Closes #187) A host registers
  an object's exact B-rep beside its mesh with
  `AxiolidGeometry::with_exact_boundary`. For a tessellated pair whose
  objects both have one, the Axiolid proximity service bounds the distance
  in space with the certified `boundary_distance` of `axiolid-measure` 0.3.2
  (`exact` feature, axiolid/kernel#174) to a micrometre, and reports its
  intersection with the chord-widened interval; boundary and mesh that
  disagree refuse the pair. `ProximityEvidence::with_certified_separation`
  carries the interval, `separation_interval_metres` returns it, and the
  `Minimum3d` distance is narrowed the same way. `clash` judges a clearance
  on a certified separation as an interval (a clash below, a pass above,
  not evaluated when it straddles), and `distance` decides bounds the
  certified interval clears: a round column 0.8 m from a wall is judged
  against 0.799 m and 0.8005 m, which its chord mesh leaves open.
- **Certified plan relations for curved bodies.** (Refs #185) The same
  pairs are certified in plan with `axiolid-measure` 0.3.4
  (axiolid/kernel#217): a `Horizontal` distance by `plan_boundary_distance`,
  a plan overlap and the footprint relation of a `Vertical` distance by
  `plan_overlap` (`Undecided` keeps the chord-widened relation), and a
  positive footprint offset by `plan_boundary_clearance`. Each is
  intersected with the chord-widened answer, a contradiction refuses the
  pair, and exact pairs are left uncertified. Two round columns whose axes
  stand 1 m apart are 0.6 m apart in plan to a micrometre whatever their
  heights, so `distance` with `projection: horizontal` judges 0.5995 m and
  0.6005 m, which their chord meshes leave open; a column 3 mm off a
  slab's edge is certainly beside it. A sliver of overlap narrower than the
  chord deviation stays open: the kernel shows overlap only from planar
  patches it isolates.
- **Site geometry presence.** (Closes #161) Whether a site has geometry is
  decided by `property-required` on `axioval:body.Count` over the sites: a
  site whose representations state no body (none at all, or only a
  footprint or an axis) is a finding, and one whose body is stated but
  cannot be read is not evaluated. The adapter already stated that absence
  exactly; tests now pin it for sites, and the migration table no longer
  lists it as undecidable.
- **Storey name sequence by placement height.** (Closes #159)
  `name-sequence` takes `order_fallback: placement_height`: a member whose
  order value is absent or null is ordered by the height of its placement
  origin from the object-frame service, so storeys without `Elevation`
  are ordered where they stand. A member with neither stays not evaluated,
  and without the service it is a missing service. Without the parameter
  the behaviour is unchanged. **Breaking:** a definition bound to
  `name-sequence` declares `order_fallback` (`string`) beside its other
  optional parameters.
- **Date windows in property comparison.** (Closes #157)
  `property-comparison`'s `between` takes date and date-time bounds
  (`minimum_date`, `maximum_date`, `minimum_date_time`,
  `maximum_date_time`) and bounds read from the checked object
  (`minimum_property`, `maximum_property`), compared in the XML Schema
  temporal order the other date comparisons use. A value outside either
  bound is outside the range; one whose order against a bound is
  undetermined (a zoned date within 14 hours of an unzoned bound) is
  otherwise not evaluated. Constant bounds of mixed kinds are refused at
  binding. **Breaking:** a definition bound to `property-comparison`
  declares the six new optional parameters.
- **Consistent values within a tolerance.** (Closes #158)
  `consistent-value` takes `tolerance` (a number, applied to numbers and
  to quantities in SI units) or `tolerance_quantity` (a quantity, applied
  to quantities of its dimension). Numeric values of a group agree when
  its range is within the tolerance; a measured interval counts with its
  full width, and a range that may lie on either side of the tolerance
  leaves the group not evaluated. A group beyond it reports the members
  farther than the tolerance from its median. **Breaking:** a definition
  bound to `consistent-value` declares `tolerance` (`number`) and
  `tolerance_quantity` (`quantity`) beside its other optional parameters.
- **ifcZIP.** (Closes #189) The IFC adapter reads the one `.ifc` member of an
  ifcZIP archive (`read_ifc_zip`, `import_ifc_zip_session`, `is_ifc_zip`)
  with the same session as a plain file. Member paths are checked, and an
  archive with no model, several, or only an IFC-XML one is refused. The
  source is named by the archive and the member
  (`model.ifczip/model.ifc`). `axioval check --model` and `axioval compare`
  accept archives; a zipped model gives the plain file's report apart from
  the source name. `zip` 8 becomes a normal dependency of the adapter
  (`deflate` only).
- **IDS on the command line.** (Closes #166) `axioval check --ids
  rules.ids` translates an IDS document in memory and runs it, and `axioval
  ids translate` writes its definition package and ruleset. Only complete
  specifications run: one with a gap runs none of its rules and is listed
  with its gaps on stderr and in the result's additive `ids` field, and the
  check then never exits 0. The CLI depends on `axioval-ids`.
- **IDS prefilter.** (Closes #167) `axioval_ids::Options::filter` restricts
  every specification to part of the model: a selector in IFC names, bound
  to concepts per specification and combined with its applicability through
  `allOf`. `Options::new` and `Options::with_filter` construct options; a
  `ruleOutcome` prefilter is refused. The CLI takes it as `--ids-filter
  selector.json` for `check --ids` and `ids translate`. Without a
  prefilter translations are unchanged.
  **Breaking:** `axioval_ids::Options` gains the public field `filter` and
  is no longer `Eq`; construct it with `Options::new`, or add
  `filter: None`.
- **BCF import.** (Closes #169) `axioval_bcf::import` reads a BCF 2.1 or
  3.0 archive back and maps each topic whose GUID is a finding's identity
  onto a review decision: a closed, resolved, done or accepted topic
  accepts the finding, a rejected one rejects it, and a commented topic of
  another status is open; its comments are carried, and author and
  date come from the export's decision comment, the topic's modification,
  its last comment or its creation. An untouched topic decides nothing.
  Topics that decide no current finding are listed in `Import::unmatched`
  (no finding, not-evaluated outcome, no GUID, unreadable), never dropped.
  `import_topics` maps topics already read. `axioval check
  --decisions-from ARCHIVE` applies them and lists the unmatched ones in
  the result's additive `unmatched_topics` field and the
  `unmatched-topics` report section. An imported archive is read within
  `IMPORT_LIMITS`.
- **Review metadata.** (Closes #170) A decision records an optional
  assignee, due date, priority and labels (`Decision::assigned_to`,
  `due_date`, `priority`, `labels`, with `with_assignee`, `with_due_date`,
  `with_priority`, `with_labels`); `Report::apply_decisions` carries them to
  `FindingDecision`. A decisions file or report without them serializes
  byte-identically. The BCF export writes a decision's assignee and due
  date as the topic's `AssignedTo` and `DueDate` (openbim-bcf 0.6), its
  priority in place of the severity's and its labels after the topic's;
  `import` reads `AssignedTo`, `DueDate`, a priority other than the
  severity's and labels the export does not write (it takes the
  `rule_labels` the archive was exported with), so a decision with an
  assignee and due date round-trips through BCF unchanged. `axioval decide` takes `--assign-to`, `--due`,
  `--priority` and `--label`, and keeps them across later decisions.
  **Breaking:** `Decision` and `FindingDecision` gain public fields,
  `DecisionError` gains `Blank`, and `import`
  and `import_topics` take `rule_labels`.
- **Comment threads.** (Closes #171) A decision holds an ordered thread of
  comments (`Decision::comments`, `FindingDecision::comments`, each a
  `DecisionComment` with author, date, text and an optional tracker `id`;
  `with_reply` adds one). A thread of one comment by the decider at the
  decision's date is still written as the single `comment`, so old
  decisions files and reports read and serialize byte-identically; any
  other thread is `comments`, and both at once are refused. The BCF export
  writes the whole thread after the decision's own comment, under stable
  GUIDs (a comment's own `id`, else UUIDv5 over its content), and import
  reads every comment back in order. `axioval decide --comment` continues a
  finding's thread instead of replacing it, and listings show the latest
  comment and how many came before. **Breaking:** `Decision::comment` and
  `FindingDecision::comment` become `comments`.
- **BCF snapshots.** (Closes #172) `axioval_bcf::export_with_snapshots`
  asks a host's `SnapshotRenderer` for a PNG of every viewpoint with a
  camera, given a `SnapshotView` (camera, subject and related objects,
  colours, isolation, clipping planes), and writes it through
  `openbim-bcf` 0.6. A topic with a snapshot ends its description with
  `SNAPSHOT_NOTE`: illustrative, never evidence. Declined viewpoints are
  listed in `Export::unrendered`. The new `axioval-bcf-snapshot` crate is
  a pure-Rust renderer over triangle meshes (z-buffered, flat-shaded,
  clipped, deterministic PNG through `flate2`); the facade gains
  `bcf-snapshot`, and `axioval check` and `compare` take `--bcf-snapshots`
  with `--geometry`. `export` is unchanged, so archives without snapshots
  are byte-identical. **Breaking:** `Export` gains `unrendered`.
- **BCF API servers.** (Closes #173) The new `axioval-bcf-api` crate is a
  BCF API 3.0 client: `Client::connect` checks the server's versions and
  signs in with a bearer token, OAuth2 client credentials or the OAuth2
  device flow; `Client::push` creates a report's topics, comments and
  viewpoints as `axioval_bcf::export` maps them and updates existing
  topics under their GUIDs instead of duplicating them, keeping review
  state the report did not decide; `Client::pull` reads topics and
  comments back as markups for `axioval_bcf::import_topics`. Assignee and
  due date travel over the API. Credentials never leave `Auth` and
  `Client`. HTTP through `ureq` without TLS by default; the `native-tls`
  feature adds HTTPS. The facade gains `bcf-api` and `bcf-api-tls`, and
  the CLI `axioval bcf push` and `axioval bcf pull` (with a `tls`
  feature).
- **Relationship differences in model comparison.** (Closes #164)
  `axioval_engine::RelationshipKind` names eight source-neutral kinds of
  stated relationship (`containment`, `aggregation`, `voids`, `fills`,
  `space-boundary`, `type`, `group`, `connection`), answered under the
  identities `axioval:relationship.<kind>` through the existing
  relationship-selection service, so a kind is also a `related` selector
  or traversal `path` step. The service gains `edges`
  (`RelationshipEdgesRequest`, `CompleteRelationshipEdges`,
  `RelationshipEdge`): every stated edge among a universe of objects in one
  answer; its default refuses, federation lists each member's part, and
  derived relationships are not listed. The IFC adapter maps each kind onto
  one relationship type of every release (`IfcRelContainedInSpatialStructure`,
  `IfcRelAggregates`, `IfcRelVoidsElement`, `IfcRelFillsElement`,
  `IfcRelSpaceBoundary`, `IfcRelDefinesByType`, `IfcRelAssignsToGroup`,
  `IfcRelConnectsElements`) and lists edges from the same index and with the
  same refusals as a selection. `ComparisonRequest::with_relationships()`
  compares each matched object's related objects per kind, mapped through
  the matching: `containment -[S1] +[S2]` for a door moved to another storey,
  `fills -[O1] +[O2]` for a window moved into another wall's opening. A
  related object that is itself added or removed, or whose match is
  undecided, is never a change: the kind is reported not evaluated beyond
  the matched related objects, naming it. `axioval compare` compares
  relationship kinds always, and `model-comparison` with
  `compare_relationships`.
  **Breaking:** a definition bound to `model-comparison` must declare the
  new optional parameter `compare_relationships`.

### Changed

- **One comparison for every rule** (#287). `axioval_engine::comparison`
  decides numbers (intervals, exact or under a declared `Tolerance`, decided
  only where every pair of values agrees), integers, truths, text (folded
  and trimmed as declared), whole-value `like` and `matches` patterns and
  dates on XML Schema's timeline (`temporal_order`, `temporal_holds`) for
  the expression evaluator, the property selectors, `property-predicate`,
  `property-comparison`, `property-value`, `property-requirements` and
  the range judge behind `Decision::Within` and every capability judging a
  measured interval (`plan_area::judge`). `Tolerance`, `round_decimal`,
  `interval_verdict`, `exact_f64` and the temporal helpers move there from
  the rules crate's `support` module, which re-exports them. Messages are
  unchanged, and the IDS conformance corpus reports every case word for
  word as before. **Behaviour:** `property-comparison` compares a stated
  `-0` equal to `0`, as every other rule does (it ordered exact numbers by
  their bit pattern, D20); a range bound that is no number leaves the
  interval undecided instead of passing it. The range judge's bound
  arithmetic stays plain binary, as the capabilities computed it.

- **Templates' outcomes** (#280 to #287, #291). A rebuilt capability keeps
  its descriptor, declaration checks, findings, wording, related objects
  and grades; the parity chapter records every accepted difference.
  **Behaviour:** where a selection a template binds into a measured value
  cannot be listed whole (its source's resource objects cannot be listed),
  the template leaves the objects it could change open, worded ``the
  objects `@<parameter>` selects cannot all be listed: …``, where the
  capability judged the objects it could list: `plan-coverage` (D23),
  `component-visibility` (D29), `external-wall-validation` (D30),
  `exit-separation` (D31), `numbering-consistency` (D33), `wall-spacing`
  (D34), `parking-bay` (D35), `distance` (D36), `containment` (D37) and
  `clash`/`clash-matrix` (D38); `ramp-geometry`, `stair-geometry` (D24),
  `slab-contact` (D25), `centre-line-distance` (D28) and `name-sequence`
  (D32) fail closed as before, worded so. `counterpart-coverage` and
  `effective-coverage` count every counterpart (or source) whose plan box
  lies near each element, where one broad phase reported a pair of two
  checked elements only from the lesser (D27). `clash-matrix` refuses an
  empty `system_path` while `exclude_same_system` is off, and a clash
  finding cites what its pair was measured from (D38). `slab-contact`'s
  share is the sound interval of contact over face, so a quotient within a
  unit in the last place of a bound is left open (D25), and
  `slab-stack-spacing` cites the prevailing distance it compared with,
  inexactly between tessellated slabs (D26). `plan-area` member sums and
  `area-ratio` areas are exact intervals one unit in the last place wider
  than a rounded sum, `area-ratio` showing a sum on a message's rounding
  midpoint as its interval (D19, D21), and an `area-ratio` anchor reaching
  no member needs no area service (D22). `component-clearance` with
  `front_axis` `against-wall` on a host without the plan-span service
  leaves each component open rather than the rule (D39), and
  `group-composition` over derived groups whose membership cannot be read
  leaves the rule open for the project (D40). A template's boolean or
  integer parameter stated as another kind is refused in the capability's
  words, as before.

- **Measured exactness is stated, never inferred from a point** (#271).
  Every measurement states its exactness: the engine's own values carry
  their service evidence's (a thickness square to a face also its
  normals'), and a provider states it by the variant it answers
  (`Measurement::Value` never exact, `Rounded` always, `Cited` as stated, a
  member's fields as the member states). Sums, differences and shares
  round outward instead of claiming a float result exact: `boundary_area`,
  a total `plan_overlap`, boundary-gap totals, cap coverage and
  unallocated shares, contact and effect shares and `bottom_above_level`,
  and in built-in code well heights and gaps, leaf width totals, opening
  area sums and coordinate departures. **Behaviour:** a measured point on
  a tessellation is cited inexact where it was an exact quantity, and a
  ruleset value computed from an approximate read is a measured value.
  The audit of every site citing a value exact is in the Derived
  properties chapter. The space contract owns the overlap epsilon and the
  storey share (`SpaceOverlap::intersects`,
  `UnallocatedRegion::storey_share`, summed and divided outward), so
  `space-validation` leaves a share only rounding straddles not evaluated
  (#272).

- **Behaviour:** derived linear placements follow IFC4.3 (`ifc-geometry`
  0.10, openbimrs/ifc#355): a positive `OffsetLateral` lies to the left of
  the basis curve's direction and the product's local Z is up, with an
  explicit `Axis`/`RefDirection` composed in that frame. Products placed by
  a cached `CartesianPosition` are now placed at the derived position when
  the two agree and unmeasured when they do not.

- **IFC crates.** The IFC adapter moves to the 0.3 line of the IFC crates
  and then to `openbim-ifc` 0.16, `ifc-geometry` 0.10, `ifc-alignment`
  0.6, `ifc-step` 0.5 (on `openbim-step` 0.11), `ifc-xml` 0.4.1,
  `ifc-spatial` 0.5, `ifc-properties` 0.8.1, `ifc-classification` 0.4,
  `ifc-material` 0.5, `ifc-systems` 0.4, `ifc-style` 0.4, `ifc-georef` 0.6,
  `ifc-model` 0.3.1 and `ifc-schema` 0.3.2 (`openbim-ifc`'s `authoring`
  feature stays off), with `axiolid-curve` 0.3.3. Models read as before.
  - The crates link only the release tables a build names; the workspace
    names IFC2X3, IFC4 and IFC4X3, the releases the adapter reads. A header
    declaring IFC4X1 or IFC4X2, which the schema crate bundles, is refused
    as an unsupported schema like any release no reader here is verified
    against.
  - The property service resolves through `ifc-properties`'
    `PropertyIndex` (openbimrs/ifc#352), built once per session, instead of
    free functions validating every property relationship on each call:
    the same answers and refusals, linear instead of quadratic over a model
    (one property of each of 3,000 walls: 4.4 s before, 42 ms after).
  - IFC4X3 geometry: alignment and gradient curves (`CUBIC` transitions,
    vertical circular arcs and clothoids included), open cross profiles
    and triangulated irregular networks are measured. Stations
    (`IfcPointByDistanceExpression`, `IfcAxis2PlacementLinear` with `Axis`
    and `RefDirection`), `IfcOffsetCurveByDistances`,
    `IfcSectionedSolidHorizontal` and `IfcSectionedSurface` lower exactly
    onto stations (openbimrs/ifc#307); a sectioned solid's body is a
    `sectioned-spine` item and stays unmeasured, the mesh compiler
    certifying no bound between stations. A station given as
    `IfcParameterValue`, on a tangent discontinuity of its basis or on a
    plain `IfcCompositeCurve` basis, and segmented reference curves, are
    refused by name (openbimrs/ifc#346, #347); a solid swept along a
    gradient curve is measured.
  - The integrity scan's spatial-containment warnings are read with the
    IFC4X3 table for IFC4X3 files, and the scan reports itself unavailable
    rather than silently empty should the systems reader refuse the header.
  - The adapter's own ifcXML pre-scan and type check are gone, now that
    the codec refuses such documents itself, and so is the `ifc-validate`
    dependency; the ifcXML tests round-trip a STEP model through the XSD
    configuration `ifc-xml` writes.

- **Map conversions** are read by `ifc-georef` (without its `transform`
  feature, so no Axiolid crate is linked) instead of the adapter's own
  reader. **Behaviour:** an unstated `MapUnit` is the project length unit,
  as IFC prescribes, so such a georeference is compared instead of not
  evaluated; `MapConversion::with_map_unit_by_default` and
  `map_unit_by_default` mark it, its evidence locator carries
  `map-unit-project-default`, and the `coordinate-consistency` finding
  names it (`map offset moved by 1.0000 m (this source's map unit is the
  standard's default, not stated)`). What `ifc-georef` refuses (a
  dangling, mistyped or shared `SourceCRS`, a stated `MapUnit` it cannot
  resolve, an IFC4 `IfcProjectedCRS` without a name) makes the coordinate
  system unreadable with its reason. IFC4X3 `IfcMapConversionScaled`
  (equal factors fold into the scale; unequal ones are refused by name)
  and `IfcRigidOperation` with length coordinates are read and compared.

- **IDS** is read and written with `openbim-ids` 0.2.1 and audited against
  the IFC schemas of its listed releases on import and export (its
  `audit-schema` feature, which embeds no template data, so `cargo deny` is
  unchanged). **Breaking:** `axioval_ids::translate` returns
  `TranslateError` (`Options`, or `Invalid` with every audit finding) and
  refuses the whole document on any audit error: an entity a release does
  not define, a mixed-case entity name, an attribute the entity lacks, a
  value no IFC value of its type could equal, requirements on a prohibited
  specification and the rest of the buildingSMART `invalid-` cases, all 27
  of which are now refused. Audit warnings refuse nothing and come in
  `Translation::warnings`; `axioval_ids::audit` runs the audit alone.
  `check --ids` and `ids translate` exit 1 and list every finding;
  warnings are listed on stderr and in the `ids` field's additive
  `warnings`. Documents are written by the upstream writer, which writes
  IDS 1.0 valid against `ids.xsd`, and the stand-in writer is gone:
  exported documents change byte-wise (two-space indentation, `minOccurs`
  and `maxOccurs` only where they differ from 1) and read back to the same
  specifications, the corpus round trip staying 307 of 307 with identical
  findings. The `ids:specification` annotation is the element as the
  upstream writer writes it; annotations the stand-in wrote still read. On
  export, a specification the writer refuses (a restriction without
  facets) is `Refusal::Unwritable` with its location, its translated
  folder keeping `ids:unwritable`; a rule or folder that reads as a
  specification the audit refuses is not exported (`Refusal::Invalid`);
  `Export::to_xml` returns `DocumentError` (`Write`, or `Invalid` when the
  whole document fails the audit) and never writes an invalid IDS. A rule
  read as one specification lists its applicability facets in the
  schema's order, and a rule over a class one release lacks is no longer
  exported on its own (#216). An IFC2X3 document requiring a mapped class
  (`IFCAIRTERMINAL`) of the applicable occurrence class
  (`IFCFLOWTERMINAL`) is refused until the audit maps IFC2X3 names (#215).

- **Breaking:** space measurements refuse only for the unmeasured objects
  that could change them, and name them (#212). One unmeasured slab or roof
  anywhere used to refuse every space measurement of the model with
  "unavailable for the requested aspect". `SpaceError` gains
  `Unmeasured(UnmeasuredObjects)` (the `SpaceAspect` and the objects, its
  message naming five and counting the rest) and is no longer `Copy`.
  `AxiolidGeometry::with_unmeasured_bound` states a box an unmeasured body
  lies within; `AxiolidSpaceService` then refuses a space's overlaps,
  duplicates, caps and boundary gaps only for unmeasured candidates whose
  box reaches the space (its cap plane for caps, its plan extent for
  boundary gaps), and the clear height only for the space itself. An object
  without a box may be anywhere and still refuses every space. Support
  counts read no body and no longer refuse. The CLI bounds each unmeasured
  product for the space service: a whole whose parts could not be composed
  by its parts' boxes and bounds (`AxiolidGeometry::parts_bound`, none if
  any part is unbounded), otherwise by the box its `Box` representation
  states, placed like its body.

- **Geometry kernel crates.** Geometry moves to `axiolid-mesh-compile`
  0.3.14, `axiolid-construct` 0.3.15, `axiolid-measure` 0.3.9,
  `axiolid-brep-boolean` 0.1.5, `axiolid-model` 0.3.5, `axiolid-evaluate`
  0.3.6, `axiolid-reference` 0.3.7, `axiolid-contracts` 0.3.3,
  `axiolid-mesh-boolean-boolmesh` 0.3.4, `axiolid-overlay` 0.3.10 and
  `axiolid-route` 0.3.7. The engine sets no memory budget, so boolmesh's
  per-worker scratch bound changes nothing here.
  - **Curved meshes carry a certified deviation.** `axioval check
    --geometry` declares every curved mesh with the deviation the mesh
    compiler certifies for it (`compile_mesh_with_deviation`,
    axiolid/kernel#232) instead of the 1 mm budget everywhere: the budget
    where the construction proves it (cylinders, cones, revolutions tapered
    too, spheres, tori, and pipes along segments, arcs, composites,
    filleted polylines and `IfcGradientCurve` directrices), the computed
    bound otherwise (curved B-rep faces, sweeps along B-splines and
    ellipses, ellipse and spline profiles). Revolutions and disks swept
    along one circle or ellipse arc keep every surface point within the
    1 mm declared (axiolid/kernel#231), and a body whose turn needs more
    than 4096 steps is refused by the kernel and reported unmeasured with a
    reason naming the tolerance and the exhausted budget. A boolean's mesh
    is measured against the exact compiler's result (axiolid/kernel#235),
    so a wall with a round window, a beam cut by round holes and a
    roof-clipped wall with one are tessellated within the bound it returns;
    booleans the exact compiler refuses stay unmeasured with that reason.
    A disk swept round a sharp polyline corner without a fillet radius is
    mitred and certified within the chord budget (axiolid/kernel#245),
    with a fillet radius (`IfcSweptDiskSolidPolygonal`) each corner is a
    tangent arc; a closed polyline, a fillet radius equal to the disk
    radius, a corner beside an arc and a mitre past its leg are refused by
    name. Planar bodies are meshed without a deviation report, and a
    polygonally bounded half-space with a polyline boundary counts as
    planar, so walls clipped by one are exact. Opening voids and
    space-boundary surfaces are declared the same way. **Behaviour:** a
    curved mesh the compiler certifies no bound for (a tapered extrusion, a
    sectioned spine) is unmeasured with the paths it names, so its
    measurements are not evaluated where they were judged on an unproven
    1 mm.
  - **Faces are triangulated by the kernel's certified ear clipper**
    instead of earcut (#260): triangle sets differ, areas, closure and
    deviations do not, and rings that bound no region (folding back,
    crossing by rounding, overlapping trims), which earcut covered partly
    without a word, are refused by name, so such a body is unmeasured with
    the reason. A ring touching another at a vertex is accepted in a face
    (#262); where the touching vertex lies inside a neighbouring face's
    edge the mesh keeps a T-junction there, and the mesh audit every
    service reads counts the body an open surface. Space boundaries whose
    curve-bounded plane is bounded by a composite or trimmed curve are
    meshed and measured (#255, closes #214). Plan regions are unchanged:
    the engine never hands overlay output to the kernel's ring
    triangulator, whose plain `triangulate` refuses pinched rings (#253),
    and free floor and unallocated floor whose pieces touch at a point are
    measured (tests pin two rooms meeting at a corner, an L round a column
    and a corridor narrowed to a point).
  - **Plan relations.** `plan_overlap` shows a level face over part of
    another's shadow, so a round column reaching a sliver over a slab's
    edge is certified over it where the relation stayed open. Overlay
    0.3.9 and later fix collinear rings left out of every boolean
    (axiolid/kernel#219), and 0.3.10 cuts coverage through an opening and
    cost regions flush with a turned wall correctly. As defence in depth the
    Axiolid adapter leaves plan shadows without area (every vertex on one
    line, up to the rounding of the coordinates, such as a vertical
    face's) out of every footprint, coverage and space-boundary union
    (`planar::collinear`).
- Comparing exact boundaries is bounded per pair. A moved copy is matched
  as a translate (axiolid/kernel#227) and closes to the accuracy asked: a
  round column moved by 1 mm measures 1 mm to within a micrometre instead
  of 1.0 to 1.6 mm, and in milliseconds instead of a minute (debug build).
  A turned copy, which closes only at first order, now stops after 4096
  splits a direction (`proximity::BOUNDARY_HAUSDORFF_SPLITS`) with a sound,
  wider interval judged by the straddle rule, instead of the kernel's whole
  budget of 200,000.

- **BCF.** The BCF sink and the CLI move to `openbim-bcf` 0.6, which reads
  and writes through zip 8, so the workspace carries a single zip version.
  Archives written without the new writer fields are byte-identical to
  those written before.

### Removed

- **Breaking:** `axioval-spec` is retired and no longer a workspace member.
  No crate depended on it; its types duplicated the package contracts of
  `axioval-ir`, and its closed list of export targets and its
  classification settings were shaped after particular host applications,
  which a source-neutral engine cannot carry. Its fidelity idea lives on as
  the two loss kinds of `axioval-export`. The name now serves a retirement
  notice (`axioval-spec` 0.4.0, `attic/axioval-spec-notice`) pointing at
  `axioval-ir` and `axioval-export`; 0.3.0 stays the last release with code
  and is not yanked.
- **Breaking:** `axioval_rules::GuardDiagnosis` is removed; `GuardDefect`
  stays. The implementations the templates replaced are no longer built
  into release binaries: they are kept as `axioval_rules::reference::*`,
  compiled only with the rules crate's `parity-reference` feature, which
  the crate's own tests turn on (#295).
- Takeoff's own expression parser and evaluator are gone: computed columns
  are parsed, checked and evaluated by the engine's expression language
  (#237).

### Fixed

- A faceted B-rep or polygon face set whose authored faces leave their
  plane by more than the 1 mm tolerance is no longer declared exact (#213).
  With `--geometry` such a body is tessellated and declared within the
  width of the slab the warped face's corners span about its fit plane,
  which `axiolid-mesh-compile` 0.3.14 reports for polygon mesh and faceted
  B-rep faces alike (axiolid/kernel#254, #257, #261) and which holds every
  reading of the face: a quad with one corner lifted 5 cm is declared
  within about 2.5 cm, the gap between its two triangulations, and a
  saddle with corners at `±h` within `2 h`. The CLI declares that reported
  bound instead of computing twice the largest corner distance itself. A
  body in which such a face is an operand of a boolean is unmeasured, with
  the reason, since the compiler bounds no boolean of a polygon mesh or
  B-rep.
- Clash and containment pairs between two meshed bodies are no longer left
  unmeasured when the plan overlay refuses a sliver of their footprints
  (#210), the most frequent not-evaluated case of the inventory. The
  near-vertical faces of modelled walls and slabs cast slivers in plan
  with two corners within the overlay's tolerance (`RepeatedVertex`),
  and one such ring made the overlay refuse the pair's plan overlap and
  the adapter the whole measurement. No clash class rests on the plan
  overlap, so `ProximityEvidence::plan_overlap_square_metres` is now
  optional and `measure_proximity` leaves it `None` instead. The
  `PlanOverlap` projection and the footprint relation of `Vertical`
  leave the slivers out of the overlay and bound the overlap by their
  area (`planar::bounded_plan_overlap`): related only above the overlap
  tolerance without them, unrelated only below it with them, and an exact
  pair they could tip is refused with that reason. A measurement the
  overlay still refuses is `ProximityError::Refused` with the overlay's
  error in the outcome's message, never "unavailable for the requested
  object". **Breaking:** `ProximityError` gains the variant
  `Refused(&'static str)`, and `ProximityEvidence::try_new` and
  `plan_overlap_square_metres` take and return `Option<f64>`.

### Security

- The BCF reader parses with quick-xml 0.42 (`openbim-bcf` 0.6), which
  fixes RUSTSEC-2026-0194 and RUSTSEC-2026-0195, so `deny.toml` no longer
  ignores either advisory. The lockfile moves `yoke-derive` off the yanked
  0.8.3.

## [0.3.0] - 2026-09-28

### Added

- A manual `Release` workflow publishes the workspace to crates.io by trusted
  publishing through the `crates.io` environment, in dependency order and
  resumable, after a forbidden-term scan of every archive.
- **Material property sets.** (Closes #116) The IFC adapter reads the
  properties of a material resource object through `ifc-properties` 0.5.3
  (openbimrs/ifc#218): in IFC4 and IFC4X3 the `IfcMaterialProperties` of
  any `IfcMaterialDefinition` (an unnamed set keyed
  `IfcMaterialProperties`), in IFC2X3 an `IfcMaterial`'s
  `IfcExtendedMaterialProperties` by name and its typed material property
  sets by entity. Resolution, enumeration and empty sets work as for
  objects, with `material:<id>` provenance. The refusal of every material
  in a model holding material property sets is gone; a material without
  sets still carries no property, exactly, and any other resource object
  stays refused. The buildingSMART cases
  `pass-material_properties_are_supported_under_ifc4_via_ifcmaterialproperties`
  and `..._ifc2x3_via_extendedmaterialproperties` pass, so the corpus
  checks every case: 187 exactly, 120 failures caught, none not evaluated.

- **Complex properties.** (Refs #116) `PropertyValue::Complex`
  (`{"type": "complex"}`) is a property grouping named members that is no
  value of its own. It is present and not empty and declares no type: the
  property handle refuses a typed one and one inside another value.
  `property-exists` and `property-required` are met; `property-data-type`
  and every type or value constraint of `property-value` fail;
  `property-predicate`, `property-comparison` and `property-value-equals`
  never pass it (a finding, never not evaluated); a property selector
  comparing its value leaves the object undecided. The IFC adapter reads
  an `IfcComplexProperty` or `IfcPhysicalComplexQuantity` as it
  (`ifc-properties` 0.5.2, openbimrs/ifc#208) where it refused one, in
  resolution and enumeration alike; members holding each other are
  refused. The buildingSMART case
  `fail-complex_properties_are_not_supported_1_2` is caught, which leaves
  two cases of the corpus not evaluated (material property sets). The
  openbimrs crates move to their latest patch releases (`ifc-geometry`
  0.4.4, `ifc-schema` 0.2.4, `ifc-spatial` 0.2.4, `ifc-systems` 0.2.3).
  **Breaking:** `PropertyValue` gains the variant.

- **Declared types of unreadable values.** (Refs #116) A property whose
  value a source cannot read exactly, but whose declared type it states,
  is answered as `PropertyResolutionError::UnreadableValue` (an
  `UnreadableValue`: the request, the declared type, exact evidence and
  the reason) instead of a bare refusal. The handle binds it to the
  request and checks its evidence. `property-exists` and
  `property-required` count it as present and not empty;
  `property-data-type` judges its type; `property-value` fails a
  `data_type` it does not declare and leaves every value constraint not
  evaluated; every other consumer reports it not evaluated as before, with
  the same message. The IFC adapter answers it for a single measure whose
  unit does not resolve and for an `IfcDateTime` without an offset, so the
  buildingSMART case
  `fail-measures_are_used_to_specify_an_ifc_data_type_1_2`
  (`IFCMASSMEASURE(2.)` in a model without a mass unit, required as
  `IFCTIMEMEASURE`) is caught. The corpus now checks 185 cases exactly and
  catches 119 failures; the three cases left not evaluated wait on the IFC
  property library (complex properties, material property sets).
  **Breaking:** `PropertyResolutionError` gains the variant.

- **Logical property values.** (Refs #116) The IFC adapter reads an
  `IFCLOGICAL` property: true and false are booleans, and the unknown
  (`.U.`), which states no truth value, is a present property holding no
  value (null) with its declared type `IFCLOGICAL`, exactly as `$` and as
  an attribute's `.U.`, which is an exact absence. All three were refused
  as inexact before. An unknown inside a list, bounded or table value
  stays refused. The buildingSMART case
  `fail-a_logical_unknown_is_considered_false_and_will_not_pass` is
  caught.

- **Dates with a time zone.** (Refs #116) `Date` may carry the time zone
  it was stated in, as the `xs:date` lexical space allows: `2022-01-01Z`,
  `2022-01-01+01:00` (`Date::with_offset`, `Date::offset_minutes`,
  `Date::calendar_day`). A date without one keeps its wire form byte for
  byte. Comparisons follow XML Schema (`Date::cmp_timeline`): zoned dates
  compare the instants their days begin, and a zoned and an unzoned date
  are ordered only more than 14 hours apart, otherwise incomparable, so
  never equal and, for an order, not evaluated. `day` precision reads a
  zoned date as the day it states. The IFC adapter reads a zoned `IfcDate`
  (`'2022-01-01+00:00'`) exactly, in property sets and attributes alike,
  where it was an invalid value, so the IDS rule "dates are compared as
  written" holds without comparing text: the buildingSMART cases
  `fail-dates_are_treated_as_strings_1_2` and `_2_2` are caught.
  **Breaking:** `Date` gains a field, so its derived order (still
  structural) now places a zoned date after the unzoned one of its day;
  package date literals may state a zone.
- **Weighted travel across levels.** (#147) The Axiolid backend answers
  weighted nearest-target and farthest-point requests that climb
  connectors, which it refused before. Each reached level is weighted by
  its own cost regions, only from costs whose object lies in the storey of
  one of its surfaces, and its walks are weighted brackets; the farthest
  point's sources are seeded with the weighted walks beyond them
  (`weighted_distance_map_seeded`, `axiolid-route` 0.3.5). A climb counts
  its measured length once in the lower bound and times the largest
  factor of a cost meeting its connector in the upper bound, so a cost on
  a stair raises only the climb's upper bound. A cost whose level cannot
  be resolved, and a body with a radius, are refused.
- **Weighted escape travel across levels.** (#147) `escape-route` asks the
  weighted walk and farthest point with its selected stairs, ramps and
  lifts too, instead of keeping only the plain walk times the largest
  factor for a walk that may climb: a room upstairs whose travel exceeds
  the maximum only because of a section's factor is now found, and one
  within it at its weighted cost passes.

- **`axioval-ids` is published.** (Refs #116) The IDS package importer
  graduates from `staging/ids` to `crates/packages/ids`, a workspace member
  published at the workspace version, now that `openbim-ids` 0.1.3 carries
  the reader (`openbim_ids::read`). It reads it from crates.io instead of a
  pinned git revision. The architecture gate treats it as a core crate with
  one narrow exemption (`PERMITTED_COUPLINGS`): it alone may depend on
  `openbim-ids` and `ifc-schema`. `cargo deny` allows path-only
  dev-dependencies (`allow-wildcard-paths`), so its tests keep running
  translated rules through the facade, and `./scripts/check.sh test` runs
  the buildingSMART conformance corpus when `IDS_TEST_CASES` is set.

- **IDS applicabilities on resources.** (Refs #116) The IDS importer
  translates an entity facet naming a class whose instances are no
  objects (`IFCMATERIAL`, `IFCTASKTIME`, `IFCSURFACESTYLEREFRACTION`,
  `IFCRELCONNECTSPATHELEMENTS`) into its `entityType` selector, which
  selects the model's resource objects of that class, instead of reporting
  `NotAnObject`. `Reason::NotAnObject` now names only a part-of whole no
  traversal reaches. The buildingSMART corpus checks 185 cases exactly and
  catches 115 failures, without a gap.

- **Resource objects.** (Refs #116) A source's instances that are not its
  objects (in IFC every instance that is no occurrence, context or type
  object: materials, classifications, relationships, task times, surface
  styles) are resource objects: a separate population, never in the
  project, so every rule over all objects, object counts, geometry, BCF
  viewpoints and existing reports are unchanged. A rule reaches them only
  through an `entityType` selector naming their class in its applicability
  (`allOf`/`anyOf` reach what an operand reaches, `ruleOutcome` what the
  named rule judged); a class selects either objects or resource objects,
  never both, so the MCS selector contract is unchanged. The engine adds
  `ResourceService`, `ResourceServiceHandle` (routed by source in a
  federation), `ResourceRequest`, `ResourceError`, and `ResourceObjects`
  with `Reached`, which the runtime installs before any rule runs from the
  classes the rules name, bound per source; a class no rule names is never
  listed. Findings on resource objects are object findings, and the report
  carries the resource objects it names in the new `Report::resources`
  (`Report::resource`, `Report::object`), omitted when empty; finding
  identities key them by alias or identity like objects. A resource object
  has no location and is never a BCF component (listed in
  `Export::unanchored`); the CLI labels it in `objects`. The IFC session
  registers the service: instances by STEP id with their GlobalId alias
  where they are an `IfcRoot`. A resource object is classified through
  `IfcExternalReferenceRelationship` (IFC4 onwards) and
  `IfcMaterialClassificationRelationship`, and a material in a model
  holding no `IfcMaterialProperties` carries no property (exactly absent);
  one in a model holding some is refused, since `ifc-properties` reads no
  material property set. **Breaking:** `Report` gains a public field.

- **References and empty attribute values.** (Refs #116)
  `PropertyValue::Reference(ObjectId)` names another instance of the same
  source (`{"type": "reference", ...}`): the IFC adapter answers an
  attribute referencing an entity (a select naming a colour, a
  relationship's `RelatingElement`) with it instead of refusing. It is set
  for `property-required` and `exists`, never compared with a literal
  (`property-value` is not evaluated), and the property handle refuses one
  naming another source. An empty aggregate (`()`) and a logical unknown
  (`.U.`) are exact absences instead of refusals, as IDS requires.
  **Breaking:** `PropertyValue` gains a variant.

- **Table column types.** (Refs #116) `Property` gains `column_types`
  (`PropertyColumnTypes`, `with_column_types`, `column_types()`): a table
  value's defining and defined column types as the source declares them,
  which `data_type` cannot state when they differ. The IFC adapter reports
  them for every `IfcPropertyTableValue`. `property-value` with a
  `data_type` judges only the cells of the columns declaring it, and
  `property-data-type` accepts either column's type, so an IDS `dataType`
  on such a table is decided (the buildingSMART "any matching value in a
  table property" cases) instead of not evaluated; no column of the type
  is a finding. **Breaking:** `Property` gains a public field, and
  `IrError` the variant `ColumnTypesWithoutTable`; the wire format is
  unchanged when no column types are reported.

- **IFC2X3 classes of the IDS type mapping table.** (Refs #116) The staging
  IDS importer translates an IFC2X3 class the IDS IFC2X3 occurrence and
  type mapping table renames (`IFCAIRTERMINAL`) instead of reporting a
  `TypeMapped` gap: it selects its occurrence class typed, through
  `IfcRelDefinesByType`, by a type object of its type class
  (`IfcFlowTerminal` by `IfcAirTerminalType`), both exactly, now that type
  objects are session objects. The predefined type is the type object's.
  A specification listing another release too matches the class itself
  there and the mapped objects only in an IFC2X3 source. `ApplicableOccurrence`
  is never read. `Reason::TypeMapped` is gone.

- **Type objects are checked objects.** (Refs #116) An IFC session's
  objects are now every `IfcObject`, every `IfcContext` and every
  `IfcTypeObject` (`IfcWallType`, IFC2X3 `IfcDoorStyle`, ...), with their
  source-qualified identity, their class as kind and their GlobalId alias.
  A type object answers its own `HasPropertySets` with `type:` provenance
  (`ifc-properties` 0.5.1), its own attributes, classifications and
  materials, and is an end of `IfcRelDefinesByType` and the other
  relationships it takes part in; its type attributes are absent, and door
  and window leaves call it no door. The staging IDS importer checks type
  object classes as themselves (their predefined type is their own, or
  their element, process or resource type when user-defined) and treats
  an abstract class, which has no instances, as matching nothing, so a
  part-of whole given as a pattern no longer stops at
  `IFCOBJECTDEFINITION`. **Breaking:** a rule over every object, or one
  selecting only by a classification, a property, a material or a
  relationship, now includes type objects, so it may report them, and
  object counts, model comparisons and the geometry's bodiless objects
  count them. Rules selecting an occurrence class are unchanged.

- **IFC4X3 classifications.** (Refs #116) An IFC4X3 session answers
  classifications: `ifc-classification` 0.2.2 reads IFC4X3 with its own
  table (openbimrs/ifc#194), so the adapter no longer refuses them and a
  classification selector over an IFC4X3 model is decided, IFC4X3-only
  elements such as `IfcRoad` included. The adapter still refuses should
  the library bind another release than the session's. Zones, read by
  `ifc-systems` 0.2.2 with the IFC4X3 table as well, raise
  `ZONE_MEMBER_NOT_SPATIAL` on IFC4X3 models.

- **BCF colouring.** (#109) `axioval_bcf::Options` gains `colors`: every
  viewpoint colours the finding's subject in `Colors::subject` and its
  related objects in `Colors::related`, by default opaque red
  (`SUBJECT_COLOR`) and blue (`RELATED_COLOR`). `Color` is ARGB, parsed
  from 6 or 8 hex digits and written as 8 uppercase ones, valid in BCF 2.1
  and 3.0. `None` writes no colouring, byte-identical to before. `check`
  and `compare` colour viewpoints with `--geometry`, take
  `--bcf-subject-color` and `--bcf-related-color` (which colour without
  geometry too) and `--bcf-no-color`. The sink now builds on
  `openbim-bcf` 0.4. **Breaking:** `Options` gains a field.
- **BCF isolated viewpoints.** (#109) `axioval_bcf::Options` gains
  `isolate`: every viewpoint then hides the model but the objects it
  selects (`DefaultVisibility` false, subject and related objects as
  exceptions). Off by default, so the whole model stays visible as before.
  `check` and `compare` take `--bcf-isolate`. **Breaking:** `Options` gains
  a field.
- **BCF section boxes.** (#109) `axioval_bcf::Options` gains
  `section_box`: every viewpoint with a fitted camera is cut by six
  outward clipping planes boxing its objects' bounds, grown by
  `SECTION_BOX_MARGIN_METRES` (0.5 m). A viewpoint without a camera is
  never clipped. Off by default. `check` and `compare` take
  `--bcf-section-box`, effective with `--geometry`. **Breaking:** `Options`
  gains a field.

- **Weighted escape travel and walks forced through passages.** (#89)
  Nearest-target and farthest-point requests take `with_costs`
  (`TravelCost`: an object and a factor of at least one), answered only by
  a backend whose `weighs_travel()` is true; `forced_walk`
  (`ForcedWalkRequest`, `ForcedWalkOutcome`) brackets the shortest walk to
  a target that enters an object. The Axiolid backend answers both with
  `axiolid-route` 0.3.4 (axiolid/kernel#195, #196): exact costed
  footprints cut to the free region, and forced walks on a closed level
  with every target placed. `escape-route` asks the weighted walk and
  farthest point as well: over every possible section for the upper
  bound, over the sure ones (surely picked, not shared) for the lower
  bound, so a room whose farthest point exceeds the travel only because of
  a stair's factor is found. A walked passage whose forced walk is longer
  than the plain walk is proven off every shortest walk, and a space
  measured from its farthest point that reaches no door walks its passages
  from there. A climbing walk, a tessellated section or a refusing backend
  keeps the earlier bounds. **Breaking:** `MetricRoutingError` gains
  `InvalidCostFactor`, and `NearestTargetRequest` and
  `FarthestPointRequest` gain costs, compared by `PartialEq`.
- **Farthest points across levels converge with several sources.** (#117)
  The Axiolid backend brackets the farthest point of a region whose level
  holds several sources (its exits and stair landings, each weighted by the
  walk beyond it) with `axiolid-route` 0.3.4's weighted-target maps
  (axiolid/kernel#197): one map seeded with the walks' lower bounds for the
  lower bound, one with their upper bounds for the upper bound. The bracket
  is no longer the unweighted map's shifted by the least and largest
  weights, so it converges to the tolerance.
- **Stable finding identities and review decisions.** (#94) A finding may
  carry `id`, a `FindingId`: UUIDv5 over its rule, its objects' aliases in a
  host-named stable scheme and its message, the key the BCF sink has always
  derived its topic GUIDs from (`axioval_ir::finding_ids`,
  `Report::identify_findings`). `Decisions` record, per finding identity, a
  status (`accepted`, `rejected`, `open`), author, date, comment and the
  finding's basis (rule, message, severity, evidence counts).
  `Report::apply_decisions` marks each finding a decision names
  (`Finding::decision`), flags one whose severity or evidence counts changed
  since (`evidence: changed` with each change; `unknown` without a basis;
  evidence locators are not compared, since they renumber on every export),
  and lists decisions naming no finding in `Report::stale_decisions`.
  Decisions never remove a finding, change a severity or touch a
  not-evaluated outcome. The BCF sink takes its GUIDs from these identities
  and writes a decided finding's topic with status `Accepted` or `Rejected`,
  the decision as a comment, and the label `Decision changed` when it
  changed (#109). Unset, all three fields are absent, so reports and
  archives are byte-identical. **Breaking:** `Finding` gains `id` and
  `decision` and `Report` gains `stale_decisions`, so struct literals must
  set them.
- **Review decisions on the command line.** (#94) `check` writes every
  finding's `id` and takes `--decisions FILE`, carrying the decisions over
  to the findings with the same identity and listing stale ones in the
  report; the BCF archive writes them as topic status and comment. `axioval
  decide RESULT --decisions FILE --finding ID --status
  accepted|rejected|open --author A [--comment C] [--date D]` records them
  with each finding's basis. `report` prints ids and decisions, counts them
  in the summary, lists `--section stale-decisions` and filters by
  `--decision`. The exit status is unchanged by decisions.
- **Model comparison without stable identities, with timestamps and kinds
  of move.** (#108) `Matcher` gains the pairwise `Geometry` (coinciding
  surfaces by the certified Hausdorff distance), `Placement` (and placed
  alike), `Overlap` (a shared volume of the larger body) and `Related` (a
  door through its matched or coinciding opening), for two sources of one
  session; `model-comparison` names them in `match_by` with
  `match_length_tolerance`, `match_angle_tolerance`,
  `minimum_overlap_ratio` and `match_path`, and restricts the revised model
  with `revised_selector`. A candidate a measurement cannot decide, or
  several sure ones, leave every object involved undecided. The header
  timestamp is the source fact `timestamp` (`SourceField::Timestamp`; the
  IFC adapter reads `FILE_NAME.time_stamp`), and `compare_timestamps`
  (`with_timestamps`, `axioval compare --timestamps`) reports a revised
  model written before its base as an error finding. The placement facet
  tells a mirroring from a rotation by the body fact `axioval:body.Mirrored`,
  and a property set on one side only is one `property set … added` or
  `removed` difference. **Breaking:** `model-comparison` gains six optional
  parameters, so a definition bound to it must declare them; `Difference`
  gains `PropertySet` and `OlderTimestamp`, `Facet` `Timestamp`,
  `ComparisonError` `InvalidRatio` and `EmptyPath`, `SourceField`
  `Timestamp`; the placement facet reads `axioval:body.Mirrored` through
  the property resolver, so a session without one leaves `mirroring`
  unresolved; and `axioval-spec` drops `ModelComparisonPlanSpec` and its
  `CheckSemantics::ModelComparison` variant.

- **Model comparison as a rule.** (#107) The `model-comparison` capability
  compares the two models of a run named by the disciplines `base` and
  `revised` (`--model a.ifc:base --model b.ifc:revised`), so a comparison
  runs in a ruleset beside other rules and reports its added, removed and
  changed objects as the rule's findings. The rule's selector restricts the
  objects compared; objects are matched by `identity_scheme`, by
  `identity_property` (read as `revised_identity_property` on the revised
  model), or both in the order `match_by` names. `properties`,
  `property_sets` and `all_property_sets` compare named properties and whole
  sets, the sets listed through property enumeration. `ComparisonRequest`
  gains `matching` with `Matcher::Scheme` and `Matcher::Property`,
  `with_property_set` and `with_all_property_sets`, and `axioval compare`
  `--property-set` and `--all-property-sets`. A property identity that
  cannot be read leaves its object and every object it may match undecided
  (`ModelComparison::undecided`), never added or removed. **Breaking:**
  `ComparedObject` and `AmbiguousIdentity` gain a `matcher` field,
  `ComparisonError` a `NoMatcher` variant, and `ComparisonRequest::scheme`
  gives way to `matchers`.
- **IFC2X3 type-mapped classes in IDS.** (Refs #116) The staging IDS
  importer carries the IDS IFC2X3 occurrence and type mapping table and
  reports a facet naming one of its classes for IFC2X3 (`IFCAIRTERMINAL`,
  an `IfcFlowTerminal` typed by an `IfcAirTerminalType`) as a
  `TypeMapped` gap, in the applicability and as a requirement. It
  previously refused such an applicability as an unknown class, and would
  have failed every object of such an entity requirement. The corpus stays
  at 143 exact passes, 35 sound passes, 89 caught fails, 22 unjudged fails
  and 18 not evaluated, with no mismatch.

- **IFC4X3 ADD2 models.** (Refs #116) The IFC adapter no longer refuses
  `IFC4X3_ADD2` files: `ifc-properties` 0.4.1 resolves their properties
  exactly. A session binds to the IFC4X3 table and declares
  `IFC4X3_TYPE_SYSTEM` (the bSDD `ifc/4.3` dictionary), so IFC4X3-only
  entities (`IfcBridge`, `IfcBuiltElement`) have their own ancestry.
  Classifications are read too since `ifc-classification` 0.2.2 (see
  *IFC4X3 classifications*). The staging IDS importer
  translates `IFC4X3_ADD2` specifications.

- **IFC4 contexts are checked objects.** (Refs #116) An IFC session's
  objects are every `IfcObject` and now every `IfcContext`: an IFC4
  `IfcProject` or `IfcProjectLibrary` answers its properties, attributes,
  classifications and relationships as the IFC2X3 `IfcProject` (an
  `IfcObject`) already did, so a rule over every object, an object count
  and a comparison now include it. Type objects stay outside the session:
  `ifc-properties` 0.4.1 refuses a type object's own property sets as a
  query, so every property rule a type fell under would leave it not
  evaluated; a property request naming one is refused as unavailable,
  never absent. Resources are not objects. The staging IDS importer
  translates facets on an IFC4 `IFCPROJECT`; the corpus moves to 143 exact
  passes, 35 sound passes, 89 caught fails, 22 unjudged fails and 18 not
  evaluated, with no mismatch.

- **Relationship alternation in path steps.** (Refs #116) A step of a
  `related` selector, a traversal `path` or a measured
  `bottom_above_level` path may name several relationships separated by
  `|`, with one direction after the last applying to all:
  `IfcRelFillsElement|IfcRelVoidsElement:backward+`. The step takes any of
  them; with `+` it mixes them along the chain, hopping between project
  objects. `PathSegment` in `axioval-engine` is the one parser all three
  share; an empty or repeated alternative, or a direction inside one, is
  an invalid declaration. The staging IDS importer translates a part-of
  facet without a relation (all six relations IDS names) and through
  `IFCRELVOIDSELEMENT IFCRELFILLSELEMENT` with it.

- **IDS property, classification, material and attribute facets in the
  applicability, and prohibited values.** (Refs #116) The staging IDS
  importer checks a facet no selector states exactly with an auxiliary
  rule over the rest of the applicability, and applies the
  specification's rules to the objects it passed: a property facet (its
  literal cast to each property's type by `property-value`), an attribute
  a selector cannot compare (a real, a measure, a date, a select, a
  reference, an aggregate), a classification system given as a pattern,
  and a material value restricted by several facets. A classification
  with a literal system becomes a `classification` selector with a code, a
  `codePattern`, or the system alone. A prohibited property with a value
  or a data type, and any prohibited facet no capability negates, becomes
  an auxiliary rule checking it as required and a rule failing every
  object that one passed. A material value restricted by several facets
  one name must meet together becomes `property-value` over
  `axioval:material.Names` with `quantifier` `any`. The corpus is
  unchanged at 141 exact passes, 37 sound passes, 88 caught fails, 23
  unjudged fails and 18 not evaluated, with no mismatch: its remaining
  gaps are type objects and resources a model session does not check.

- **Auxiliary rules.** (Refs #116) A rule instance declares `auxiliary:
  true` to run only for the rules that read its outcome through a gate or a
  `ruleOutcome` selector: it chooses the objects they check, and reports no
  findings, tables, not-evaluated outcomes or summary of its own. What it
  leaves undecided stays not evaluated in its readers. Compilation refuses
  an auxiliary rule no enabled rule reads (`InvalidDependency`), and
  `ExecutionPlan::is_auxiliary` names them. This selects by a requirement
  no selector states exactly, and prohibits one: select what the auxiliary
  rule passed and fail every object.

- **Report tables as CSV.** (#106) `axioval report RESULT --csv` prints
  the one table `--rule` and `--table` select as CSV: `scope`, the group
  columns, and each numeric column as `<id>_lower` and `<id>_upper` with
  its unit; selecting none or several tables fails with the candidates.
  The summary and listing show a grouped table's group columns and each
  row's group values.
- **Information takeoff.** (#106) `quantity-takeoff` counts the rule's
  selection per group and aggregates stated or measured quantities into the
  grouped report table `takeoff`: up to three group keys (`group_<n>`, a
  property read on the object or, with `group_<n>_path`, on the objects a
  path reaches such as the storey; a derived classification is a key too)
  and up to four measures (`measure_<n>`, aggregated by `sum`, `min`, `max`
  or `mean`), per source or `across_sources`. Values are intervals: a
  tessellated footprint sums to an interval, an object of undecided
  selection or group widens every group it may belong to and is reported
  not evaluated, and a member without the quantity makes its group's
  aggregate unknown.
- **Report-table rows keyed by a group.** (#106) `ReportTable::grouped`
  declares group columns and keys each row by its scope and its group, one
  text value per group column (`push_group_row`, `group_row`,
  `ReportRow::group`); rows are ordered by scope, then group. On the wire a
  grouped table writes `group_by` and each row its `group`; ungrouped
  tables serialize byte for byte as before, and readers written before
  groups existed reject a grouped table.
- **Accessible routes with tolerances, measured connectors and located
  blocks.** (#123) `accessible-route` takes `obstruction_depth_metres`
  (obstacles within that depth of a route space's boundary, a 5 mm
  skirting say, do not block it) and `surface_gap_metres` (route spaces
  that far apart are joined across the gap). A ramp or stair that states
  no clear width is judged by its width as `ramp-geometry` and
  `stair-geometry` measure it. A block inside a route space is reported
  where it lies: `too narrow near (x, y, z)`, `obstructed near … by` its
  obstacles, or `too low near …: the headroom under` its obstacles, the
  finding relating the space and those obstacles. **Breaking:** the
  capability gains two optional parameters, so a definition bound to it
  must declare them.
- **Walkability tolerances and located stretches.** (#123)
  `WalkabilityRequest` takes an obstruction depth
  (`with_obstruction_depth`: obstacles within that distance of a surface's
  boundary, a skirting say, do not obstruct it) and a surface gap
  (`with_surface_gap`: surfaces at most that far apart are joined across
  the gap). A passage inside one surface that no body of the width passes
  may carry a `WalkableStretch`: where it lies, and whether the surface is
  too narrow there, obstructed, or too low under overhead obstacles
  (`StretchLimit`), with the obstacles it depends on and, when low, the
  headroom. The Axiolid backend honours both tolerances with one-sided
  erosions and dilations, and joins the pieces of a split surface by such
  located stretches instead of passages of width zero. **Breaking:**
  `WalkabilityError` gains `InvalidTolerance` and `InvalidStretch`.
- **Penetrations without voids.** (#140) The derived relationship
  `axioval:derived.intersects` runs both ways between two bodies sharing
  volume, so a duct reaches the beam or wall it passes through when no
  opening is modelled. The Axiolid adapter decides it pair by pair from
  its proximity measurement: containment, a witness deeper than the chord
  deviations or a certified shared volume; bodies that only touch share
  nothing, and an unmeasured body or an undecided pair refuses the answer.
  `opening-zone` places an element in every host it reaches and judges it
  in each, so with `host_path: ["axioval:derived.intersects"]` a duct is
  checked in every beam it crosses; an element reaching several hosts is no
  longer not evaluated. **Breaking:** `Derivation` gains `Intersects`.
- **Allowed opening zones.** (#140) `opening-zone` takes `zones`, a table
  of allowed zones: per row, insets from both ends, the bottom and the top,
  each the larger of a fraction of the host's span or depth and a minimum
  length, so asymmetric and one-sided insets are rows too. Rows combine as
  a union; an opening outside every zone is found, named and graded by the
  zone it misses least. `opening-zone` now grades its distance findings by
  severity bands. **Breaking:** the capability gains the optional `zones`,
  so a definition bound to it must declare it.
- **Wall dimensioning tables.** (#140) `opening-zone` takes `dimensions`:
  rows from the openings a `source` selector picks to the nearest other
  opening a `target` selector picks, or to the host's `top`, `bottom` or
  `side`, along the face's `length` or `height`, with a `minimum`,
  `maximum` or `fixed` distance, a `tolerance` and, for targets, `overlap`
  across the direction. Misses are graded findings relating the target.
  **Breaking:** the capability gains the optional `dimensions`, so a
  definition bound to it must declare it.
- **Empty walls.** (#140) The new `empty-host` capability reports a host
  whose openings void its whole face, less `area_tolerance`: a wall that is
  one opening. It places and sums openings as `opening-area` does, small
  ones left out below `minimum_opening_area`; the face is the host's box,
  or its free outline's chord at the middle plane times its height. The
  structural-member mapping of "empty wall" now names it, and
  `property-required` on `axioval:body.Count` checks a wall without a body.
- **Small openings ignored.** (#140) `opening-zone` and `opening-area`
  take `minimum_opening_area`: an opening whose area in the face is below
  it is ignored, neither judged, nor a neighbour or target, nor summed. An
  opening not extruded through its host is known small only when the box
  its extents span is; otherwise it is not evaluated. **Breaking:** both
  capabilities gain the optional parameter, so a definition bound to either
  must declare it.
- **L and non-uniform L hosts.** (#140) `opening-zone` reads an L section
  as its polygon: a parameterised one with straight edges, or a free
  outline of six axis-parallel vertices with legs of any thickness. Its web
  is the leg spanning the whole height and `zone` `web` the height beside
  the notch, clear of the ledge; an opening through the web leaves the host
  where the web ends instead of crossing its outline.
- **Values measured from geometry as properties.** (#100) The reserved set
  `axioval:measured` (`MEASURED_SET`) answers `extent_x`, `extent_y`,
  `extent_z`, `bottom`, `top`, `area` and `volume` from the host's
  vertical-extent, plan-area and proximity services, through the property
  resolver the runtime installs in every run. An exact measurement is a
  quantity; anything coarser the new `PropertyValue::Measured` interval
  with inexact evidence, which property selectors and `property-comparison`
  compare three-valued: an interval straddling the bound is not evaluated
  (`incomplete_evidence`). Without the service, the resolver answers the
  new `PropertyResolutionError::MissingService`, and the runtime collapses
  object-level missing-service outcomes once per rule and source.
  **Breaking:** `PropertyValue` and `PropertyResolutionError` gain
  variants, and object-level `missing_service` outcomes are reported per
  source. The set also answers `x`, `y` and `z` (the placement origin),
  `bottom_above_level;path=<steps>` (the bottom above the level a
  rule-stated containment path reaches), `boundary_area;kind=<kind>` (a
  space's boundary area per kind of bounding element) and `level_height`,
  a storey's height to the next storey, which the IFC adapter states.

- **Classifications derived by a ruleset.** (#99) A ruleset declares
  `classifications`: ordered rows of a selector and a class name, first
  match (the default) or all match. Every selector, property reference,
  table key and category reads an object's class as the property `<id>` in
  the reserved set `axioval:classification` (`CLASSIFICATION_SET`,
  `is_derived_set`): a string, a list for all match, an exact absence for an
  object no row matches, and not evaluated when a deciding row is
  undecided. The runtime classifies every object before any rule runs,
  through the outcome refiner, and answers the set through the property
  resolver (`Classifications`, `ClassOutcome`). The new capability
  `unclassified-object` reports objects a classification leaves
  unclassified. Malformed or cyclic classifications fail compilation
  (`EngineError::InvalidClassification`), and so does a reference to an
  undeclared one. **Breaking:** `RuleSetPackage` gains `classifications`,
  `EngineError` a variant, and `is_reserved_set` covers the derived sets.

- **Rules gated on other rules' outcomes.** (#98) A rule instance or rule
  folder declares a `gate`: another rule of its ruleset and `allIfPassed`,
  `allIfFailed`, `passedObjects` or `failedObjects`. The new
  `ruleOutcome` selector (`passed` or `failed`) selects by another rule's
  per-object outcome anywhere a selector goes. The plan runs every rule after
  the rules it reads (`ExecutionPlan::rules` is in dependency order, then
  by id), and the runtime installs `RuleOutcomes` before each rule. What
  the other rule left undecided stays undecided: an undecided status leaves
  a whole-rule gate's rule not evaluated, an undecided object is not
  evaluated by the gated rule. A closed gate skips its rule, reported as
  `RuleStatus::Skipped`. Unknown references, self references and cycles
  fail compilation (`EngineError::InvalidDependency`); a rule reading a
  disabled rule is not evaluated. `OutcomeRefiner::evaluate_selector`
  (default: undecided) records the other rule's selection. **Breaking:**
  `Selector`, `RuleStatus` and `EngineError` gain variants, and
  `RuleInstance` and `RuleFolder` gain `gate`.
- **Metric routes across levels.** (#117) Route, nearest-target and
  farthest-point requests take `with_connectors(ConnectorRouting)`: the
  vertical connectors a route may climb and a `ClimbLength`, the climb
  counted along the slope (`StairLength::Slope`) or as its horizontal length
  plus its rise times a vertical factor (`HorizontalPlusVertical`). The
  handle refuses such a request unless the backend `climbs_connectors()`.
  The Axiolid metric-routing service walks through straight stairs and
  one-run ramps measured exactly from their bodies, between landings at
  their walking line's ends, joining per-level distance maps in a graph; a
  connector too narrow or too low for the body is no way, and one it cannot
  measure or prove passable leaves routes through it undecided. **Breaking:**
  `MetricRoutingError` gains `InvalidClimb` and `ConflictingConnector`.
- **Escape routes and walking distances across storeys.** (#117)
  `escape-route` and `space-distance` take `stair_selector`,
  `ramp_selector`, `lift_selector`, `stair_length` (`slope` or
  `horizontal-plus-vertical`) and `vertical_factor`, and walk through the
  selected connectors, so a second-floor room's travel is measured down its
  stair to a ground-floor exit and a walking distance reaches another
  storey without `same_storey`. An escape walk that climbs is never traced
  over sections or passages. `accessible-route` proves a route through a
  measured ramp or stair, or a lift ride, where walkability proves it.
  **Breaking:** `escape-route` and `space-distance` gain five optional
  parameters, so a definition bound to either must declare them.
- **Definite climbs and rides in walkability.** (#117) The Axiolid
  walkability service makes a stair or ramp passage definite between the
  surfaces its landings stand on when the flight or run is wide enough for
  the body, the headroom above it clears the band, and the sweeps from and
  to both hubs are proven; its width is the flight's or run's. A lift
  carries a body between two surfaces within its height range when the
  body at the first one's hub lies inside the lift's plan and the walk on
  from there to the second hub is proven.
- **Separate area measures and the unallocated share.** (#115)
  `area-ratio` takes `numerator_measure` and `denominator_measure`, so a
  storey's external-wall ratio divides its walls' facade area by its gross
  footprint in one rule. `space-validation` takes
  `maximum_unallocated_share`, the largest share of a storey's gross floor
  area its unallocated regions may cover together, graded by severity
  bands; `UnallocatedRegion` states that gross area (`with_floor_area`,
  `floor_area_square_metres`), which the Axiolid space service now
  reports. **Breaking:** `area-ratio` gains two optional
  parameters and `space-validation` one, so a definition bound to either
  must declare them.
- **Spaces in every storey their height spans.** (#114) The derived
  relationship `axioval:derived.spans-level;overlap=<m>` (default 1) runs
  from a space to every level whose height band its vertical extent reaches
  at least `overlap` metres into, or half its own height into, so a storey's
  areas walked `backward` count a two-storey atrium in both storeys. The
  Axiolid adapter takes levels with their bands (`with_level`,
  `with_unmeasured_level`) and widens a tessellated space's extent by its
  chord deviation; a straddling extent refuses the answer. The CLI declares
  every `IfcBuildingStorey` a level, its band up to the next storey of the
  same parent. **Breaking:** `Derivation` gains `SpansLevel`.
- **Keyed limits on summed member areas.** (#113) `keyed-limit` takes the
  quantity `member-plan-area`: the summed footprints of the members
  `member_selector` picks among the objects each object reaches through the
  traversal parameters, as `plan-area` sums them. One table of storey
  patterns and area ranges judges every storey, and a storey without a row
  is "no limit defined". **Breaking:** the capability gains the optional
  `member_selector` and traversal parameters (`relationship`, `direction`,
  `follow_chain`, `path`, `skip_absent_relationship_ends`), so a definition
  bound to it must declare them.
- **Required groups missing from the model.** (#112) `group-composition`
  takes `report_absent_groups`: each requirement row no group in the model
  matches is a project finding, "not in model", such as a required
  apartment type or storey; a group whose selection or key cannot be read
  leaves the rows it might match not evaluated. Groups are keyed by up to
  three properties, `group_key_1` (the older `group_key` still works) to
  `group_key_3`, over the `group`, `group_2` and `group_3` cells.
  **Breaking:** the `requirements` table gains `group_2` and `group_3`, and
  the capability `group_key_1`, `group_key_2`, `group_key_3` and
  `report_absent_groups`, so a definition bound to it must declare them.
- **Table allocation per anchor, a fourth key, relative tolerances and
  per-object areas.** (#111) `table-allocation` rows take an `anchor`
  pattern over the anchor's `anchor_key` value, so one rule states
  different rows per storey; `key_4`; an `area_tolerance_ratio` column (a
  share of `area`); and `area_mode` `each`, under which a row's area is a
  match condition on each object's own area, so a row of 12 m² ± 10 %
  takes an 11 m² space but not a 10 m² one. **Breaking:** the `rows` table
  gains `key_4`, `anchor` and `area_tolerance_ratio`, and the capability the
  optional `key_4`, `anchor_key` and `area_mode`, so a definition bound to
  it must declare them.
- **Exclusive and date bounds, and measured volume and face divisors, in
  property requirements.** (#110) `property-requirements` rows take
  `minimum_exclusive` and `maximum_exclusive`, so `> 0` fails on 0; date
  bounds `minimum_date`/`maximum_date` and `minimum_date_time`/
  `maximum_date_time` with an optional `precision` `day`, compared as every
  date comparison is; and `per` `measured-volume` (the certified volume of
  the closed body) and `measured-face-area` (its largest plane face, such
  as a wall's side). Table parameters take `date` and `dateTime` columns
  (`ColumnKind::Date`, `ColumnKind::DateTime`). `ProximityService` gains
  `measure_body_volume` (`BodyVolume`) and `FacadeAreaService`
  `measure_face_area`, both refusing by default; the Axiolid adapter
  answers the volume from `enclosed_volume` widened by the chord band, and
  the face area exactly from exact meshes only. **Breaking:** the
  `requirements` table gains seven optional columns, so a definition
  bound to `property-requirements` must declare them.
- **Categories as data and BCF category labels.** (#109) A finding
  carries `categories`, the nested category levels its rule read,
  outermost first, beside the bracketed headings in its message; empty and
  absent on the wire without categories. BCF topics are labelled
  `Category: F90 / Office` after the rule's labels. **Breaking:** `Finding`
  gains `categories`.
- **BCF labels from rulesets.** (#109) `axioval_bcf::Options` gains
  `rule_labels`, labels written after each topic's rule id, and
  `ruleset_labels` derives them from a ruleset: `Folder: <path>` for a rule
  in folders, then its tags. `check --bcf` labels every topic this way,
  qualified by package with several rulesets; GUIDs are unchanged.
  **Breaking:** `Options` gains a field.
- **Spaces of a storey share their elevation; openings stay near an
  edge.** (#141) `level-spacing` takes `space_elevation` (`bottom`, `top`
  or `both`): the spaces a level reaches must share that elevation within
  `space_tolerance`, each judged against the prevailing exact one, so a
  floor 0.3 m below the others is found and one within the tolerance is
  not; `space_height: false` leaves the space-height comparison out.
  `opening-zone` takes `edge_distance_maximum` and `maximum_edges`
  (`top`, `bottom`, `both`): a window whose head is 0.6 m below the wall
  top fails a 0.5 m maximum. **Breaking:** definitions bound to
  `level-spacing` or `opening-zone` must declare the new optional
  parameters.
- **Allowed profiles read every profile dimension, and list values per
  dimension.** (#139) `allowed-profile` gains columns for ellipse
  semi-axes (`semi_axis_1`, `semi_axis_2`), a trapezium's top
  (`top_width`, `top_offset`), an asymmetric I-section's separate top
  flange (`top_width`, `top_flange_thickness`, `top_fillet_radius`,
  `top_edge_radius`, `top_flange_slope`; `width`, `flange_thickness`
  and `fillet_radius` are its bottom flange's), edge radii
  (`edge_radius`, `web_edge_radius`, `outer_fillet_radius`) and slopes
  (`flange_slope`, `leg_slope`, `web_slope`, judged within the new
  `angle_tolerance`). With `match: per_dimension`, each dimension may take
  any value the rows of its type list, so 5 widths by 6 depths need 6 rows,
  not 30. The IFC adapter already stated every one of these attributes.
  **Breaking:** definitions bound to `allowed-profile` must declare the
  new optional parameters `angle_tolerance` and `match` and the new table
  columns.
- **External-wall validation finds a model declaring no envelope, and
  disagreeing derivations.** (#138) When no selected object of a source is
  declared external, `external-wall-validation` reports one `error` finding
  against the source instead of one finding per object on the envelope; a
  selected object of unknown declaration leaves the source not evaluated.
  With both derivations measured, an object on one derived envelope and
  not the other is reported against itself, whatever it declares, read
  from the new `EnvelopeMembershipEvidence::on_envelope`.
- **Space validation chooses its bounding and intersecting elements, and
  judges each unallocated region.** (#137) `space-validation` takes
  `boundary_elements` and `intersection_elements` selectors, carried in the
  new `BoundaryRequest` and `OverlapRequest` like the cap selectors in
  `CapRequest`: a space enclosed only by furniture has an uncovered
  boundary unless furniture is selected. A selection of nothing skips the
  sub-check; an undecided one leaves it not evaluated. Unallocated floor is
  reported per connected region (`UnallocatedRegion`, relating the bodies
  around it) and each region is judged on its own, so two 0.5 m² shafts
  pass a 1 m² allowance that a 20 m² hole beside them fails; the finding's
  deviation is the region's excess, so severity bands grade it.
  **Breaking:** definitions bound to `space-validation` must declare the two
  new optional parameters; `SpaceService::measure_boundary_gaps` and
  `measure_overlaps` take a request, and `measure_storey_residuals`
  (`StoreyResidual`) is replaced by `measure_unallocated_regions`
  (`UnallocatedRegion`).
- **Distances between chosen surfaces, at overlapping heights, within a
  kind of container.** (#134) `distance` takes `subject_surface` (`top`,
  `bottom`) and `counterpart_surface` (`top`, `bottom`, `nearest`) for the
  `vertical` projection: `nearest` is the counterpart's surface directly
  over or under the subject's footprint, so a sprinkler is measured to the
  sloped slab underside right above it. `elevation_overlap` `overlapping`
  (with `elevation_offset_metres`) relates a `horizontal` distance only to
  counterparts at the subject's heights, so one on another storey is
  ignored. `container_selector` keeps only reached containers of the given
  kind, so two sprinklers sharing only a zone of another type are not
  paired. Findings report how far the named distance misses its bound.
  `ProximityProjection::Vertical` gains `surfaces`
  (`VerticalSurfaces::Extents` or `Between` a `SubjectSurface` and a
  `CounterpartSurface`), measured by the Axiolid adapter; `Nearest` takes
  no footprint offset. **Breaking:** `ProximityProjection::Vertical` has a
  new field, and definitions bound to `distance` must declare the five new
  optional parameters.
- **Counterpart coverage in the element's elevation, and frame infill.**
  (#133) `counterpart-coverage` takes `measure`: with `elevation`, plan
  and height are one check, the share of the element's projection onto the
  vertical plane along its long axis that the counterparts leave uncovered,
  each counted within the element's depth widened by the horizontal
  tolerance and grown by it along the axis and by the vertical tolerance in
  height. A wall under a full-height counterpart on one half and a
  half-height one on the other passes plan and height but fails in
  elevation. `infill_counterparts` (columns, beams) cover by the convex
  hull of their projections once more than `infill_above` (half by
  default) is uncovered, so a wall filling a column-and-beam bay passes.
  Findings now report their deviation from the lowest threshold, so rules
  may grade them with severity bands. `PlanAreaService` gains
  `measure_elevation_cover` (`ElevationRequest`, `ElevationCover`), refused
  by default; the Axiolid adapter measures it exactly for exact bodies seen
  along a coordinate axis, cutting cover bodies to the element's depth
  with their cross-sections. **Breaking:** definitions bound to
  `counterpart-coverage` must declare the three new optional parameters.
- **Escape routes load the doors on the way.** (#119) `escape-route`
  takes `route_door_selector`: the doors a space's walks rely on are
  derived as walked passages are, and each carries the summed occupants
  of every space routed through it against the new `widths` column
  `door_width`, kept apart from `passage_width`; a corridor door carrying
  120 occupants from three rooms needs the width for 120. The new column
  `total_door_width` asks a space's own doors together to be that wide for
  its load. **Breaking:** definitions bound to `escape-route` must declare
  `route_door_selector`, and its `widths` table the optional columns
  `door_width` and `total_door_width`.

- **Escape travel counts the common path.** (#119) `escape-route` takes
  `common_path_factor`: the stretch one space's routes share before they
  part counts that many times, derived from the traces of the walks from
  a door to each exit over the passages; a shared 10 m corridor with a
  factor of 2 lifts the travel's upper bound by 10 m. Like the sections,
  it bounds the travel from above only. **Breaking:** definitions bound to
  `escape-route` must declare the new optional parameter.

- **Escape routes judge the doors and heights along the way.** (#119)
  `escape-route` takes `route_door_direction` (every single-swing door the
  walk from a space's doors crosses must open along it, read from where
  the walk crosses the closed leaf; a door whose leaves the source does not
  state opens in an undefined direction) and `minimum_clear_height` with the
  `clear-height` quantity's properties (`clear_height_property`,
  `overall_height`, `lining_thickness`, `threshold_thickness`; every door, opening and space on the walk lower
  than the minimum is a finding of its own, while the travel is still
  judged). A failure is a finding only when the walk around the object is
  longer than the named walk, so tied shortest walks leave it not
  evaluated. **Breaking:** definitions bound to `escape-route` must
  declare the six new optional parameters.

- **Escape routes count independent routes.** (#119) `escape-route`
  takes `exit_count: routes`: `exits` then counts routes to distinct
  exits (and doors out of the compartment), walked from the space, two
  routes sharing a passage counting once. Two exits at the end of one
  dead-end corridor are one route: the walk around the corridor reaches no
  exit. A passage selector without `passage_width` then only traces
  routes. **Breaking:** definitions bound to `escape-route` must declare
  `exit_count`.

- **BCF cameras and BCF 3.0.** (#109) `axioval_bcf::Options` gains
  `bounds`, each object's measured `Bounds`, and `version`
  (`Version::V2_1` or `Version::V3_0`). A topic whose objects are all
  bounded gets a perspective and an orthogonal viewpoint, both framing the
  union of their bounds from above; a missing bound leaves the viewpoint
  without a camera and lists the object in `Export::unframed`. BCF 3.0 is
  written when every viewpoint has a camera and refused with
  `ExportError::MissingCamera` otherwise. Without bounds the archive is
  byte-identical. Visibility and colouring are not written yet.
  `check` and `compare` pass bounds with `--geometry` and take
  `--bcf-version 2.1|3.0`; unmeasured objects are named on stderr.
  **Breaking:** `Options` and `Export` gain fields, `Options` is no longer
  `Eq`, and `ExportError` gains `MissingCamera`.
- **BCF priority from severity.** (#109) A finding's topic carries
  `Priority` `High`, `Normal` or `Low` for an error, warning or info
  finding (`PRIORITY_HIGH`, `PRIORITY_NORMAL`, `PRIORITY_LOW`). A
  not-evaluated outcome's topic has none: no severity was decided. Every
  archive with findings gains the element; GUIDs are unchanged.
- **Parking-bay states as filters, a mid-side zone and neighbour
  orientation.** (#127) `parking-bay` takes `applies_when`: with `filter`,
  orientation and obstruction states select the bays the size bounds apply
  to, as sets `orientations` (`parallel`, `perpendicular`, `angled`,
  `unclear`), `end_states` and `side_states` (`none`, `one`, `both`), so
  one rule checks perpendicular bays against 5 m and ignores parallel ones.
  Without `aisles`, `neighbour_reach` infers a bay's orientation from the
  neighbouring bays parallel to it. `side_zone_length` counts a side
  obstruction only within the side's central stretch, so a corner column
  outside it is none. A state left open keeps a pass and leaves a failure
  not evaluated. **Breaking:** definitions bound to `parking-bay` must
  declare the six new optional parameters.
- **Effective coverage through connected spaces, per-source multipliers,
  stated areas and missing values.** (#126) `effective-coverage` in
  `travel` and `visible` takes `access_path` with `door_selector`,
  `opening_selector` and `space_selector` (as `space-connection` reads
  them): effects continue through the element's doors and openings into
  the spaces they join, clipped to the element. `CoverageRequest` gains
  `with_connections` (connected spaces and passages, each certain or not);
  the Axiolid adapter joins their footprints, a bodiless opening's through
  the void `AxiolidPlanAreaService::with_opening_void` registers, to the
  free region, and the CLI registers the exact voids of opening elements.
  A room covered only by a sprinkler in the next room through an open
  doorway passes. `capacity_multiplier_property` reads each source's own
  multiplier, `area_property` the element's area instead of its
  footprint's, and a value not stated is a finding of its own starting
  `missing value:`. **Breaking:** definitions bound to `effective-coverage`
  must declare the six new optional parameters; a source stating no
  capacity is now also a `missing value:` finding.
- **Exit-separation flags read from several places in order.** (#121)
  `exit-separation` takes `flag_sources`, a table of property (with its
  set) and path rows read in order (the space, then its storey, then its
  building), and `flag_default`. The first source that states a value
  decides; only an exact absence moves on, and nothing stated anywhere
  takes the default. A space without its own value whose storey states
  `true` gets the flagged fraction. **Breaking:** definitions bound to
  `exit-separation` must declare the two new optional parameters.
- **Closest distance between space bodies.** (#120) A `space-distance`
  row's `measure` takes `closest`: the shortest distance between the two
  spaces' bodies through the proximity service (`minimum_3d`), judged pair
  by pair as `straight` is. Two long rooms side by side, their centres 8 m
  apart and their bodies 0.2 m, meet a 1 m maximum.
- **Rule status.** (#95) With `Runtime::with_rule_summaries()` a report
  holds one `RuleSummary` per rule (`Report::rules`): the decided selection
  size, the objects found and not evaluated, and a `RuleStatus` (`passed`,
  `failed`, `not_evaluated`, `nothing_selected`), so a rule that selected
  nothing is told from one that passed. `check --rule-status` records them
  and `--summary` lists them. Without the option reports are unchanged.
  **Breaking:** `Report` gains `rules`, and `OutcomeRefiner` gains
  `selected`, which counts a rule's decided selection.
- **Locations.** (#93) Findings and not-evaluated outcomes carry an
  optional `location`: the storeys and spaces their objects lie in, each
  with its name, and why part of it could not be derived (`unresolved`).
  The host chooses the method (`Runtime::with_locations(LocationPolicy)`):
  storeys, or storeys and spaces, up the stated containment, or spaces
  from `axioval:derived.contained-in-space`. The CLI takes `check --locate
  storeys|containers|geometry` and `report --location NAME`, listings print
  the place, and BCF topics are labelled `Storey: …` and `Space: …` under
  unchanged GUIDs. Without a method, reports are byte-identical.
  **Breaking:** `Finding` and `NotEvaluated` gain `location`, `EngineError`
  gains `MissingRefiner`, and `OutcomeRefiner::refine` takes `Refining`
  (the rule's refinement and the host's location policy).
- **Nested categories.** (#92) A rule instance may declare `categories`:
  properties read on each finding's subject, or along a `path` on the
  objects it reaches (a window's adjacent spaces), heading the message
  outermost first, `[F90] [Office] ...`. Several reached values share one
  heading, no value is `[-]`, and an unreadable category leaves the
  finding not evaluated. They apply to every capability through the
  outcome refiner; the shared `category_prefix` helper grows into
  `category_headings`. **Breaking:** `RuleInstance` and `RuleRefinement`
  gain `categories` (omitted when empty).
- **Severity overrides.** (#91) A rule instance may declare
  `severityOverrides`: selectors, each with a severity, tried in order
  against a finding's subject and related objects; the first that holds
  decides, and the facts it read are cited. An override that cannot be
  decided and could change the severity leaves the finding not
  evaluated, never defaulted. Overrides are applied by the new
  `OutcomeRefiner` hook (`CapabilityRegistry::with_refiner`), which
  `register_builtins` installs as `axioval_rules::Refiner`; compiling a
  rule with overrides needs one. **Breaking:** `RuleInstance` gains
  `severity_overrides` (omitted when empty), `RuleRefinement` gains
  `severity_overrides`, and `CapabilityEvaluation` gains `take_findings`
  and `push_not_evaluated_about` for refiners.
- **Escape travel ends at the fire-compartment boundary, and zones are
  kept in order.** (#118) `escape-route` takes `compartment_selector` with
  `compartment_path` (from a space to its compartments) or
  `compartment_overlap` (the share of a space's footprint a compartment
  must cover, 0.8 say): travel then ends at the nearest exit or door out
  of the start's compartment, found by walking the compartment's spaces
  through their doors and back from each door to the spaces it connects,
  so a room 40 m from the building exit but 18 m from the fire door out of
  its compartment passes a 30 m limit. A door is a routing target standing
  in its portal, so no metric-routing contract changes. A project without
  any compartment is an inadequate-information finding per source. `zones`
  ranks objects (the first row picking each); every walk keeps out of
  what ranks above the start, through the avoided objects. **Breaking:**
  definitions bound to `escape-route` must declare `compartment_selector`,
  `compartment_path`, `compartment_overlap` and `zones`.
- **Escape routes keep out of doors not used for escape.** (#119)
  `escape-route` takes `no_escape_selector`: what it picks (a locked or
  staff-only door) is no exit and no start door, and every walk keeps out
  of it through the metric-routing service's avoided objects, so a locked
  door on the short way forces the longer walk. An undecided pick is a
  possible exit only, and avoided by the upper bound's walk only; a backend
  that cannot walk around objects leaves such travel not evaluated. The
  farthest point, measured on the plain walk, keeps its upper bound only
  where every avoided object lies beyond its reach. **Breaking:**
  definitions bound to `escape-route` must declare the new optional
  parameter.

- **Clash tolerance cases along the elements' own axes.** (#135)
  `ProximityService::measure_overlap_along` answers the extents of two
  bodies' intersection along stated directions (`OverlapAlongRequest`,
  `OverlapAlongEvidence`), refused by default; the Axiolid adapter
  measures them from the same witnesses as the world-axis extents, the
  upper bound the overlap of the bodies' own ranges, widening every
  projection off a coordinate axis by its rounding. `clash` and
  `clash-matrix` take `tolerance_cases`: rows of a case
  (`horizontal_orthogonal`, `vertical_orthogonal`,
  `horizontal_protrusion`, `vertical_protrusion`), two component filters
  and a tolerance, measured along the second element's or the first
  element's placement axes from the object-frame service. A slab edge sunk
  10 mm into a wall standing at 30° passes a 20 mm orthogonal case and is
  a hard clash without it. An undecided filter, frame or extent leaves the
  pair not evaluated. **Breaking:** definitions bound to `clash` or
  `clash-matrix` must declare the new optional parameter;
  `ProximityService` gains a defaulted method.
- **Local circulation options.** (#125) `local-circulation` takes
  `merge_path` (the spaces it reaches are mapped with the selected one as
  one walkable area, their entrances and components counting too;
  `CirculationRequest::with_merged_scopes`), `band_from_metres` (the
  obstacle band starts above the floor, so a skirting below it is
  ignored; `CirculationRequest::with_band_from`), `end_exempt_selector`
  with `end_exempt_reach_metres` (a path end within reach of a selected
  object's footprint, measured with the proximity service from a square
  two sample spacings around the end node, needs no free area), and
  `component_mode` `link_sets` with `partner_selector` (every component
  must be linked with one of the partners of its space). The Axiolid map
  searches the merged floors together and names them in its locator.
  **Breaking:** definitions bound to `local-circulation` must declare the
  five new optional parameters; `CirculationRequest` equality now covers
  merged scopes and the band start.
- **Free floor reached from the entrances.** (#124) `free-floor-circle`
  and `free-floor-rectangle` take `entrance_path_width` (with
  `entrance_tolerance_metres`, default 0.05 m) and the entrance
  declaration of `local-circulation` (`access_path`, `door_selector`,
  `opening_selector`, `space_selector`): the shape must meet a piece of
  the free area, eroded by half the path's width, that comes near one of
  the space's entrances. `PlacementRequest::with_entrance_reach`
  (`EntranceReach`) carries the entrances and the path; the entrances are
  walked through, never obstacles. The Axiolid search maps the reached
  pieces from both sides as a circulation map does and intersects the
  configuration space with their Minkowski sum with the shape (a disc
  dilation for a circle); a witness is re-verified by overlap, an absence
  holds against the possibly reached pieces grown by 1 µm. A turning
  circle that fits only behind a bed leaving 0.8 m beside it is a finding
  for a 1.2 m path, worded `…: the shape fits only where no path 1.2 m
  wide from an entrance reaches it`. **Breaking:** definitions bound to
  either capability must declare the six new optional parameters.
- **Door swings as obstacles.** (#122) `free-floor-circle`,
  `free-floor-rectangle`, `local-circulation` and `accessible-route` take
  `subtract_door_swings`: the floor the selected doors' hinged leaves
  sweep is an obstacle too, read from the object-frame service's leaves
  (`SweptDoor`, `SweptDoor::of`) and sent with the placement, circulation
  and walkability requests (`with_swept_doors`). Backends bracket each
  sector with `SwingSector::plan_bounds`: a witness, piece or definite
  passage keeps clear of the circumscribed polygon, a proof of absence,
  possible piece or separation holds against the inscribed one. A sector
  counts on a floor its hinge stands on (at most
  `SWEPT_FLOOR_REACH_METRES`, 0.5 m, below it), never on another storey.
  An entrance is walked through: a circulation request drops its own
  swing, and walkability never counts a portal's swing against a passage
  through it. A room whose path to a WC is crossed by a cupboard door
  standing open is cut off; a corridor narrowed by an open leaf blocks the
  room beyond it. The Axiolid walkability backend now splits a surface
  touching no other surface into its possible pieces (the footprint
  eroded from outside by half the width, less the obstacles and inscribed
  swings grown from inside), so a gap narrower than the body inside such
  a surface proves a route `Unreachable` rather than leaving it
  `Indeterminate`. **Breaking:** definitions bound to any of the four
  capabilities must declare `subtract_door_swings`; `FreeSpaceError` and
  `WalkabilityError` gain `ConflictingSweptDoors`; a walkability snapshot
  may map one surface to several regions (`surface:{id}#{k}`).
- **Clash severities by class and size.** (#97) `clash` and
  `clash-matrix` take `severity_by_class` (a severity per class:
  duplicate, containment, intersection, clearance) and grade
  intersections by their smallest extent or shared volume (`grade_by`,
  `severity_grades`): an intersection past a grade's `above` takes the
  highest such grade's severity, so a 10 mm sliver can be graded below a
  300 mm intersection. A straddling or unmeasured measure takes the most
  severe grade it may reach, and the message says so. A matrix cell's own
  severity wins over the class's; a grade wins over both. A duplicate's
  finding names what the copies differ in: their types, their measured
  volumes, and the quantities `duplicate_quantities` names, an unreadable
  one named as unknown. **Breaking:** definitions bound to `clash` or
  `clash-matrix` must declare the four new optional parameters, and every
  duplicate finding's message gains the comparison.
- **Grouped clash findings.** (#96) `clash` and `clash-matrix` take
  `group_by`: `subject` (every pair of one subject), `type_pair` (every
  pair of the same two object types) or `similar` (pairs of one class and
  the same two types, and values of `group_property`, whose intersection
  extents round alike to `group_tolerance_metres`), with `per_storey` and
  `storey_path` keeping storeys apart. Each group is one finding on the
  object most of its pairs involve, relating every other object, at its
  most severe severity, carrying each pair's evidence: a duct through
  five identical walls on one storey is one finding relating six objects
  with five evidence entries. A pair whose key cannot be read is reported
  on its own with the reason; a matrix never groups across cells. Without
  `group_by` the output is unchanged. **Breaking:** definitions bound to
  `clash` or `clash-matrix` must declare the five new optional
  parameters.
- **Clash exclusions across federated models.** (#136) `clash` and
  `clash-matrix` take `exclude_target_property`: the targets an exclusion
  path (or the matrix's `system_path`) reaches from the two members also
  meet when they state the same value of that property, so a duct and a
  pipe in two models, assigned to systems both named `SUP-01`, are one
  system. Only reached targets are compared, never the members; an
  unreadable value that could match leaves the pair not evaluated.
  `exclude_same_layer` now holds only within one model: the same layer
  name in two models no longer excludes a pair. **Breaking:** definitions
  bound to `clash` or `clash-matrix` must declare the new optional
  parameter.

- **Severity bands.** (#90) A rule instance may declare `severityBands`:
  ascending thresholds of the relative deviation `|value - bound| /
  |bound|`, each with a severity, the rule's own severity standing beyond
  the last. The runtime grades every finding a capability reports with its
  deviation (`CapabilityEvaluation::push_graded_finding`,
  `axioval_engine::Deviation`); a deviation interval straddling bands
  takes the most severe band it may reach and says so in its message.
  `plan-area`, `area-ratio`, `related-count`, `keyed-limit`,
  `table-allocation`, `space-distance`, `stair-geometry` and
  `ramp-geometry` report deviations. Compilation refuses bands on a
  capability that reports none (`RuleCapability::grades_deviation`) or
  bands that do not ascend. **Breaking:** `RuleInstance` gains
  `severity_bands` (omitted when empty, so packages are unchanged),
  `EngineError` gains `InvalidRefinement`, and
  `ExecutionPlan::refinement` exposes what a rule declares.
- **Storeys of several models matched as one level.** (#105) The derived
  relationship `axioval:derived.same-level` (`LevelMatch`) matches
  containers of different sources as one federated level, by elevation
  within a `tolerance` (default) or by name (`;by=name`), from what each
  source states (`LevelMatch::same` over `LevelFacts`). `property-comparison`'s
  container modes and `same-container` take it as `container_relationship`
  with a `level_property` naming the compared property, so an MEP duct and
  the architecture slab on the matching storey are same-level candidates.
  A container is always on its own level and never shares one with another
  container of its source; an unstated level property leaves the pair
  undecided, never another level. **Breaking:** definitions bound to
  `property-comparison` or `same-container` must declare the optional
  `container_relationship` (`string`) and `level_property`
  (`propertyReference`).
- **Object counts among the sources of a discipline.** (#104)
  `object-count` takes `disciplines`, a string list: only the sources
  playing one of them are counted, so a per-source duct count limited to
  `mep` over an architecture model and two MEP models reports only the MEP
  model without ducts. A source declaring no discipline is not evaluated
  per source, and its matching objects are undecided across sources; no
  source playing a listed discipline leaves the rule not evaluated.
  `SourceDisciplines::new` is public for capability tests. **Breaking:**
  definitions bound to `object-count` must declare the optional
  `disciplines` (`stringList`).
- **Several rulesets in one check.** (#103) `compile_rulesets` compiles
  several rulesets into one plan, each against its own definition packages
  exactly as `compile` compiles it, and qualifies every rule id by its
  ruleset's package id (`package-id/rule-id`), so two rulesets may both
  define `r1` and report both findings under distinct ids, grouped by
  package in rule id order. One ruleset keeps its ids. The CLI's `check`
  and `validate` take `--ruleset` repeatedly. Two rulesets sharing a
  package id are refused (`EngineError::DuplicateRuleSet`), as is an empty
  list (`EngineError::NoRuleSet`).
- **Disciplines from source metadata.** (#102) A `DisciplineMap` of
  ordered wildcard rules over a source metadata field
  (`EvidenceSession::with_discipline_map`) assigns a discipline to each
  source that declares none: the first rule matching one of the field's
  values wins, a declared discipline is never replaced, and a source whose
  field a rule reads was never stated keeps none. The session records each
  assignment (`DisciplineOrigin::Mapped`: rule and value), readable through
  `SourceDisciplines::origin`, and the `discipline` selector cites it as
  inexact evidence. The CLI takes repeatable `--discipline-map
  FIELD:PATTERN=DISCIPLINE` (`application:*Architecture*=architecture`)
  and lists every source with its discipline and its origin in the
  result's new `sources` field. The `like` wildcard translation moved to
  `axioval_engine::wildcard_regex`. **Breaking:** `SourceDisciplines` is
  a struct of disciplines and origins.
- **Empty and not-empty, classification patterns, source metadata.** (#101)
  Selectors gain the operators `isEmpty` (present but null, blank or a
  list of nothing else) and `isNotEmpty` (present with a value), with the
  meaning `property-requirements` gives `presence` `empty` and
  `not-empty`; an absent property is neither. A `classification` selector
  takes `codePattern`, an XML Schema pattern over the whole code
  (`Ss_25_.*`), and without `code` or `codePattern` selects any
  classification in its system. A new `source` selector compares a
  source's metadata (`fileName`, `application`, `schema`, `project`) as a
  property selector compares a value, so `application like
  "*Architecture*"` selects the objects of the models an architecture
  application wrote; a field never read is not evaluated, once per source.
  `EvidenceSession::with_source_metadata` states `SourceMetadata` field by
  field and the runtime installs it per run as `SourceMetadataIndex`. The
  IFC adapter reads the authoring applications (`IfcOwnerHistory`'s
  `OwningApplication`) and the project names; the CLI states each model's
  file name. **Breaking:** `Selector::Classification`'s `code` is an
  `Option` beside the new `code_pattern`; `Selector` gains `Source`,
  `ComparisonOperator` gains `IsEmpty` and `IsNotEmpty`, and
  `EvidenceSessionError` gains `ConflictingMetadata`.
- **Clearances sized from the component, up to a datum, floating away,
  on any side and supported.** (#129) `component-clearance` sizes each of
  width, depth and height `fixed`, `component_plus` or
  `component_clamped` (`*_mode`, `*_minimum`, `*_maximum`) from the
  component's own extents across and along the side and its height, each
  an interval; starts the volume at the component's face or midline
  (`depth_from`); takes an independent top (`top_datum`, `top_offset`:
  floor, the component's bottom or top) instead of a height; floats away
  from the component (`depth_slide_from`, `depth_slide_to`), alone or with
  the sideways slide; checks several `sides` with `quantifier` `all` or
  `any` (one free side is enough); and, with `support_selector` and
  `support_tolerance`, requires the volume's plan to lie on the tops of
  the selected bodies near its base, so an external door's clear area
  overhanging the slab edge is found. `FreeSpaceService` gains
  `assess_support_coverage` (`SupportCoverageRequest`,
  `SupportCoverageOutcome`, `SupportCoverageEvidence`); the default
  refuses, and the Axiolid free-space service answers it from the
  supports' upward faces in the band. **Breaking:** `side` and `height`
  are now optional (`sides` or `top_datum` replace them), and definitions
  bound to `component-clearance` must declare the new optional
  parameters.

- **Centre lines beside walls.** (#130) The capability
  `centre-line-distance` judges the distance from the centre line of a
  footprint's least-area rectangle (its `long` or `short` axis, or
  `against-wall`, from the wall the component stands against to its
  front) to the nearest `wall_selector` wall beside it, within `reach`:
  the nearer of the two sides (`nearest`) or each side (`both`), against
  `minimum` and `maximum`. Results are "too close", "too far" and "no
  wall nearby"; a straddling interval is not evaluated. It reads the
  walls through `PlanSpanService::measure_side_distances`.

- **A front against the wall.** (#128) `component-clearance` takes
  `front_axis` `against-wall`, with `wall_selector`, `wall_reach` and
  `wall_inset`: the sides are those of the footprint's least-area
  rectangle, the side whose nearest wall (from the side) is surely nearer
  than every other side's is the back, and the front faces away from it,
  so one rule serves fixtures whose placements are turned any way. A tie,
  or no wall within reach, is not evaluated (`front not decided`), never
  guessed; the derived front is cited as inexact evidence naming the
  wall. `PlanSpanService` gains `measure_side_distances`
  (`SideDistanceRequest`, `SideDistances`, `SideDistance`,
  `RectangleSide`, `SidePresence`): per side of the least-area rectangle,
  every candidate that may lie in the strip beside it, surely or possibly,
  with its least distance from the centre line as an interval; the
  default refuses. The Axiolid plan-span service answers it from the
  candidates' plan triangles, never exactly. **Breaking:** definitions
  bound to `component-clearance` must declare the optional parameters
  `wall_selector`, `wall_reach` and `wall_inset`.
- **Clear widths of stairs and ramps.** (Closes #132) The walking-surface
  service gains `measure_clear_width`: a `ClearWidthRequest` names a flight
  or a ramp's run, the obstacles and a band above its pitch line, and
  `ClearWidthEvidence` answers with the narrowest free width across the
  stretch the obstacles leave within the band (the walking surface's own
  side where none reaches in) and the obstacles bounding it; the method
  refuses by default. The Axiolid adapter clips each obstacle's triangles
  to the band, one convex piece per pitch-line segment, and evaluates the
  width at the clipped vertices and the ends, as an interval: the lower
  bound grows the band and tessellated obstacles, the upper bound shrinks
  the band and leaves them out. `stair-geometry` and `ramp-geometry` gain
  `clear_width_minimum`, `clear_width_obstacles`, `clear_width_band_from`
  and `clear_width_band_to`: a 1.2 m flight with 0.1 m rails inside both
  sides fails a 1.1 m clear width. **Breaking:** definitions bound to
  `stair-geometry` or `ramp-geometry` must declare the four new optional
  parameters.

- **Tactile strips at stairs.** (Refs #132) `stair-geometry` takes
  `tactile_objects`, `tactile_offset` and `tactile_depth`: a strip that
  deep, starting that far before the first riser and beyond the last,
  across the flight, must be covered by a selected object lying on the
  level there, read through the plan-span service's least-area rectangle
  and the plan-area service's footprint area. A missing or narrow strip is
  a finding; objects that may cover it together, or cannot be placed,
  leave it not evaluated. In whole-stair mode the landings between flights
  need strips only with `tactile_on_intermediate_landings`. **Breaking:**
  definitions bound to `stair-geometry` must declare the new optional
  parameters `tactile_objects`, `tactile_offset`, `tactile_depth` and
  `tactile_on_intermediate_landings`.

- **Whole stairs.** (Refs #132) `stair-geometry` gains a whole-stair mode:
  with `stair_path` the rule selects stairs, reaches their parts, and
  checks the parts `stair_flights` picks as flights (each once) and the
  stair as a whole: `maximum_total_rise` from its lowest flight's base to
  its highest flight's top, and with `handrail_continuous_across_landings`
  the handrail along each side joined across every landing between
  consecutive flights by selected rails touching one another (within
  `handrail_gap_maximum`), measured by the proximity service in space. A
  two-flight stair whose inner rail stops at the landing is a finding,
  unless a `handrail_break_doors` door stands there (in the column
  `landing_door_height` high over the landing grown by the rails' reach).
  **Breaking:** definitions bound to `stair-geometry` must declare the new
  optional parameters `stair_path`, `stair_flights`, `maximum_total_rise`,
  `handrail_continuous_across_landings` and `handrail_break_doors`.

- **Stair end spaces and the remaining handrail, winder and ramp
  landing options.** (Refs #132) `stair-geometry` takes `end_space_depth`,
  `end_space_width`, `end_space_height` and `end_space_obstacles`: a free
  box before the first riser and beyond the last, placed along the
  direction and arrival line of the flight's end as the landing
  measurement gives them, so a cupboard 1 m before the bottom riser
  obstructs a 1.5 m end space. `handrail_extension_maximum` bounds how far
  a handrail reaches beyond each end (stairs and ramps), and
  `handrail_extension_from` `riser` measures a flight's extensions from its
  first and last riser, read from its riser closures and nosings.
  `winder_angle_minimum` requires every winder (an angle not surely zero)
  to turn at least that far. `ramp-geometry`'s `end_landing_depth_minimum`
  and `end_landing_width_minimum` judge the landings at its two ends
  instead of the general landing minimums. **Breaking:** definitions
  bound to `stair-geometry` must declare the new optional parameters
  `end_space_depth`, `end_space_width`, `end_space_height`,
  `end_space_obstacles`, `winder_angle_minimum`,
  `handrail_extension_maximum` and `handrail_extension_from`; definitions
  bound to `ramp-geometry` the new optional parameters
  `handrail_extension_maximum`, `end_landing_depth_minimum` and
  `end_landing_width_minimum`.

- **Door heights, measured thresholds, widest leaves and revolving
  doors.** (Closes #131) `keyed-limit` gains two quantities. `clear-height`
  is a stated clear height, else `overall_height` less the head lining
  (`lining_thickness`) and the threshold (`threshold_thickness`) the door
  states; a declared thickness the door does not state is unknown, never
  zero, so only a door too low even without it is found. `threshold-step`
  measures `|door bottom + threshold − floor|` from geometry on each side
  `floor_path` reaches: a sill 4 cm above the corridor's floor fails a 2 cm
  maximum with no property stated, and with `ramp_selector` and
  `ramp_reach` a selected ramp within reach of the door in plan and over
  the space is that side's floor, at its top; a ramp that only may be
  there leaves both floors possible. `clear_width_from_leaves` is now a
  string: `passage` as before, or `widest-leaf`, the widest hinged leaf
  less the lining at its jamb and its own thickness (cited as
  `…:step=widest-leaf`). `related-count` gains `same_ends`: a related
  object counts only when that path reaches the same objects from it as
  from the anchor, so a revolving door whose only swing door leads to
  another space is a finding. **Breaking:** definitions bound to
  `keyed-limit` must declare `clear_width_from_leaves` as a `string`
  (it was a `boolean`; `true` is now `passage`) and the new optional
  parameters `overall_height`, `lining_thickness`, `threshold_thickness`,
  `ramp_selector` and `ramp_reach`; definitions bound to `related-count`
  the new optional parameter `same_ends`.

- **Window leaves.** (#36) `ObjectFrameService::leaves` answers a window's
  panels as leaves, as it answers a door's: the IFC adapter derives them
  with `openbim-ifc`'s `window_operation` (openbimrs/ifc#170) from the
  window's placement, partitioning (IFC2X3 `IfcWindowStyle`), panel
  properties and lining offsets. A side-hung casement swings like a door
  leaf, in the plane of its bottom edge; each panel states its height,
  and a top-, bottom-hung or tilt-and-turn panel its tilt sector
  (`DoorLeaf::tilt`). `distance`'s swing extent is now `leaf_swing`,
  measuring a door's or window's swing footprint, a tilting panel's plan
  rectangle included; `door_swing` still works. **Breaking:**
  `LeafMotion` gains `TiltAndTurn`, `Tilt` and `Removable`, and
  `LeafPosition` gains `Bottom` and `Top`; `LeafMotion::is_hinged` holds
  for tilt-and-turn panels, and a sliding leaf may slide along its height.
- **Openings in free outlines.** (#65) The body set states an arbitrary
  profile's outline as `Profile.OutlineX` and `Profile.OutlineY`, lists of
  vertex coordinates in the profile's plane, and each void's as
  `Profile.Void<n>.OutlineX` and `.OutlineY`; the IFC adapter reads them
  through `ifc-geometry`'s `profile_outline` (openbimrs/ifc#166) from
  polylines and line-only indexed poly curves, and refuses them for an
  outline with an arc. `opening-zone` and `opening-area` read hosts,
  openings and supports of such outlines exactly: an opening's extent is
  its outline's reach, its area the outline's less its voids, and against
  a host of a free outline (a wall mitred at its end) an opening must lie
  inside the outline over the depth at which it passes through, its
  distance from the ends and edges measured to the outline there. Only an
  opening extruded straight through the host is placed there exactly;
  another can pass but never be found. An outline that is not one region,
  or states no vertices because an edge is curved, is not evaluated.
- **Openings beside supports, and gross against net wall area.** (#65)
  `opening-zone` finds each host's supports and connecting members by
  `support_path` (with IFC, `IfcRelConnectsElements:either`, which takes
  in `IfcRelConnectsPathElements`) and by contact through the proximity
  service (`support_gap`), among the `support_selector` objects, and
  requires each opening to keep `support_distance` from every support
  along the host and `support_clearance` from every footprint in its
  face. Supports are read from the body set: a straight extrusion of any
  bounded section, its extent along a face axis an inner and an outer
  interval, the same where its outline is exact. A finding needs the
  inner one, a pass the outer; a position in between, an unreadable
  support, or an undecided contact, relationship or selection that may
  come too close leaves the opening not evaluated. The new
  `opening-area` requires the openings a wall hosts to cover its stated
  gross side area less its net side area (`gross_area`, `net_area`, such
  as `Qto_WallBaseQuantities`) within `area_tolerance`, each counting the
  exact area of its section where it crosses the wall's middle plane. A
  wall with an opening it cannot place, openings that may overlap, or
  only one area stated is not evaluated; one stating neither is not
  checked. **Breaking:**
  definitions bound to `opening-zone` must declare the new optional
  parameters `support_path`, `support_selector`, `support_gap`,
  `support_distance` and `support_clearance`.
- **Openings in members and walls.** (#65) `opening-zone` places each
  opening in its host's face (`host_path`, `host_selector`; the face
  spanned by `length_axis` and `height_axis`, two of `extrusion`,
  `profile-x`, `profile-y`) and requires it to lie within the host, and
  optionally `end_distance` from the host's ends, `edge_distance` from its
  edges or (with `zone` `web`) its flanges, and `opening_spacing` clear of
  the other openings of the host. It reads both bodies from the reserved
  body set: an opening's extent is the exact reach of its rectangle,
  rounded rectangle, circle or ellipse swept along its extrusion; a host
  must be a straight extrusion of a bounded section. Spacing is exact
  between axis-aligned rectangles extruded through the host and otherwise
  only passes. Anything it cannot place soundly is not evaluated.
- **Allowed profiles.** (#64) `allowed-profile` requires each member's
  body to be one swept solid whose profile is a row of a `profiles` table:
  its family (`type`), its name where the row states one (`HEA*`), and
  every dimension the row states (`width`, `depth`, `web_thickness`,
  `flange_thickness`, `thickness`, `wall_thickness`, `radius`, `girth`,
  `fillet_radius`, named alike across families) within the rule's or the
  row's `tolerance`. Findings tell wrong geometry (no body, several items,
  no swept profile), an arbitrary profile and a profile no row fits apart,
  and the last names the nearest row and each dimension it is off in. It
  reads the reserved body set and needs no geometry service. A refused
  dimension leaves the member not evaluated unless another row fits; a
  derived profile is not evaluated, a mirrored one is judged by its parent.
- **How a body is modelled.** (#40) The reserved `axioval:body` set
  (`BODY_SET`) states, from the body representation a source authors and
  never from a mesh, the number of geometric items (`Count`), their kinds
  (`Kinds`, and `Item<n>.Kind`: `extrusion`, `brep`, `csg`,
  `tessellation` and so on) and whether they are mapped (`Mapped`), and
  for each swept-area item its profile (`Profile.Type`, `Profile.Name`,
  the family's dimensions such as `Profile.OverallDepth` in metres, and
  its position), its placement (`Placement.Origin…`, `Placement.XAxis…`)
  and its path (`Extrusion.Depth`, `Extrusion.Direction…`,
  `Extrusion.Inclination`; `Revolution.…`). Names without `Item<n>.` read
  the only item and are a conflict on a body of several. Every property
  capability and selector reads them, so a column's section depth or a
  wall's extrusion direction is an ordinary property rule. The IFC adapter
  answers the set through `ifc-geometry`'s `body_description`
  (openbimrs/ifc#147), mapped items resolved, in the project's exact units
  and world coordinates, with a locator naming the representation, the
  mapped items followed, the item and the profile. A body it cannot
  describe exactly is refused for every name, never answered in part; an
  object without a body, an unset optional attribute and another family's
  parameter are exact absences.
- **IDS property facets named by pattern, and composite values.** (Closes
  #44) A rule naming its sets by pattern needs a match in every set the
  pattern matches that holds a property, as IDS requires:
  `property-value` with `property_set_pattern` reports each such set
  without a match, and an included `property-requirements` row naming its
  set reports the first one as a `missing property`. The staging IDS
  translator enumerates property facets whose set or name is an
  `xs:pattern` or an enumeration of several names (an escaped alternation;
  an enumeration narrowed by patterns is its matching names): a value
  becomes `property-value` with the pattern parameters, a required
  presence a `property-requirements` row with the pattern columns, and a
  prohibited one an excluded `not-empty` pattern row. Every property value
  is judged under `quantifier` `any`, or `all` for a range restriction,
  with `si_units`. Its corpus moves from ExactPass 127, SoundPass 42,
  CaughtFail 81, UnjudgedFail 26, NotEvaluated 31 to ExactPass 141,
  SoundPass 37, CaughtFail 88, UnjudgedFail 23, NotEvaluated 18, with 0
  mismatches. The name-pattern and name-enumeration gaps are gone;
  applicability property facets and prohibited facets with a value stay
  gaps. A matching set holding no property is invisible to enumeration, so
  a required facet does not fail on it where IDS would.

- **Property sets and properties named by pattern.** (Refs #44) The
  property service enumerates an object's properties:
  `PropertyResolutionService::enumerate` answers a
  `PropertyEnumerationRequest` (a `NameMatch` for the set and for the
  property: `Any`, `Exact` or a whole-name `NamePattern`) with a
  `PropertyEnumeration`: every selected property, sorted and distinct,
  each with exact evidence, and exact evidence that there is no other, so
  an empty one proves absence. The trait's default refuses; reserved sets
  are never enumerated; the handle binds the answer to its request and
  federation routes it by source. The IFC adapter enumerates through
  `ifc-properties`' `exact_properties_where` (openbimrs/ifc#78), with the
  traversal and refusals of `exact_property`; an unselected complex
  property no longer refuses an answer about its neighbours. Rules name
  sets and properties by XML Schema pattern, matched against the names the
  source states and never bound as concepts: the new `propertyPattern`
  selector compares every matching property under `matched` (`any` or
  `all`), no match being no match; `property-value` takes
  `property_pattern` and `property_set_pattern` instead of `property`,
  each matching property meeting the constraints and one having to match
  unless optional; `property-requirements` reads wildcards in its
  `property_set` and `property` cells and XML Schema patterns in the new
  `property_set_pattern` and `property_pattern` columns, checks an included
  statement against every match and an excluded one against none (so a
  forbidden pattern is decided), and answers set-only rows by whether the
  set holds a property. A required property whose named set holds no
  property is reported as `missing property set`, and a forbidden set
  present as `forbidden property set present`; a source that cannot
  enumerate leaves pattern and set rows not evaluated per object instead
  of once per rule.
  **Breaking:** `Selector` has the variant `PropertyPattern`;
  `PropertyEnumeration`, `PropertyEnumerationRequest`, `NameMatch` and
  `NamePattern` are new, and `axioval-engine` depends on `regex`.
  Definitions bound to `property-value` must declare `property` as
  optional and the optional `property_set_pattern` and `property_pattern`
  (`string`); definitions bound to `property-requirements` must declare the
  optional columns `property_set_pattern` and `property_pattern`
  (`string`). A required property missing together with its whole set now
  reads `missing property set: <set> is absent` where the source can
  enumerate. The MCS schema does not yet declare `propertyPattern`.

- **Enumerated, list, bounded and table property values.** (Refs #44)
  `PropertyValue` gains `Bounded { lower, upper, set_point }` (a range, each
  part an optional scalar, at least one stated, an unstated bound leaving
  the range open) and `Table` (rows of a `defining` and a `defined` value,
  `PropertyTableRow`). `PropertyValue::stated_values` lists the scalars a
  list, bounded value or table states, and `is_scalar` tells a scalar from
  null and the composites; the property handle refuses a range without a
  part or of mixed kinds, an empty table, and a non-scalar part or cell.
  The IFC adapter maps the values `ifc-properties` 0.4.1 reads
  (openbimrs/ifc#150): an `IfcPropertyEnumeratedValue` is its selected item,
  a list of them when several are selected and null when none is; an
  `IfcPropertyListValue` a list; an `IfcPropertyBoundedValue` a bounded
  value; an `IfcPropertyTableValue` a table, each column in its own unit.
  Every scalar is read as a single value of its declared type (measures in
  SI through the unit the kind states), and the declared type is reported
  when every scalar shares it. A predefined set's enumeration attribute is
  its constant as text, typed by its enumeration, and an unset optional
  attribute is null with its declared type. `IfcPropertyReferenceValue`,
  entity-valued attributes and complex properties stay refused.
  `property-value` takes `quantifier` (`any` or `all`), which judges a
  list, bounded value or table by its stated values (a range under `all`
  also by its open ends, which fail every bound on their side), and
  `si_units`, which reads numeric literals compared with a quantity in the
  coherent SI unit of its dimension; without them such values stay not
  evaluated. Property selectors quantify over a bounded value's or a
  table's stated values as over a list's, and `property-requirements`
  judges them the same way, a range open on a required bound's side being
  a `wrong value`. `property-value` also reads an empty list as missing.
  **Breaking:** `PropertyValue` has two more variants; definitions bound to
  `property-value` must declare the optional parameters `quantifier`
  (`string`) and `si_units` (`boolean`). Previously refused IFC values
  (enumerated, list, bounded and table values, enumeration and unset
  predefined attributes) now resolve.

- **Turning flights' landings and handrails.** (Closes #85) A turning
  flight's landing is placed along its end tread's direction, square to
  that tread's nosing, in plan positions rather than arc lengths, and
  `landing_at_least_walking_width` compares it with that tread's width; an
  end on a winder stays refused. Its handrails are measured in its
  straight parts: `HandrailEvidence::try_in_parts` takes `StretchPart`s
  (direction and sides) and each `RailMeasurement` is measured `in_part`;
  sides come from the rail's part, the extension beyond an end only from a
  rail along the part holding it, and a side's pieces are ordered part by
  part. The Axiolid adapter gives consecutive treads whose nosings are
  parallel within their uncertainty one frame, assigns each rail to the one
  part it runs straight along on one side, and measures its height above
  the nosings' ends on that side; around a turn the pitch line is bounded
  by the neighbouring treads' elevations. A rail at an angle to every part,
  over the middle, or along a tessellated turning flight whose parts turn
  with its chords refuses. **Breaking:**
  `HandrailEvidence::bottom_extension` and `top_extension` return an
  `Option`; `WalkingEnd::FlightBottom` and `FlightTop` and
  `WalkingStretch::Flight` cover turning flights.
- **Handrails in pieces.** (Refs #85) The rails along one side of a flight
  or run are the pieces of one handrail: `HandrailEvidence::side_rail`
  puts them in order from the bottom (each starting and ending decidably
  further along than the one before, otherwise refused with their names)
  and `HandrailEvidence::gap` bounds the plan gap between two pieces.
  `stair-geometry` and `ramp-geometry` take the extension from the first
  piece at the bottom and the last at the top, check heights per piece, and
  gain `handrail_gap_maximum`: a gap between consecutive pieces larger than
  allowed is a finding relating both. Pieces that cannot be put in order
  leave the side's extension and gaps not evaluated; a rail reaching over
  the middle that falls short may be a piece, so it is not evaluated; an
  undecided rail may continue a short extension or bridge a gap.
  **Breaking:** definitions bound to `stair-geometry` or `ramp-geometry`
  must declare the new optional parameter `handrail_gap_maximum`.
- **Doors on and over stair landings.** (Refs #85) `stair-geometry` gains
  `landing_doors`, `landing_door_height` and `landing_door_swing`, as
  ramps have them: no selected door may stand in the column over the
  landing at either end of a flight (its base at the bottom, its top at
  the top), nor with `landing_door_swing` swing over it, judged as for a
  ramp's landings. **Breaking:** definitions bound to `stair-geometry` must
  declare the three new optional parameters.
- **Doors swinging over ramp landings.** (Refs #85) `ramp-geometry` gains
  `landing_door_swing`: no `landing_doors` door may swing over a landing at
  a run's end. A hinged leaf's sector overlapping the landing's rectangle
  in plan, for a door reaching into the column over it, is a finding; a
  door surely above or below the column is skipped, and unknown leaves, an
  unknown height or a swing that only may overlap leave the landing not
  evaluated. **Breaking:** definitions bound to `ramp-geometry` must
  declare the new optional parameter `landing_door_swing`.
- **Escape routes: passages from the walked route, and multiplied travel
  split per section.** (Closes #79) Metric routing gains two default
  methods. `NearestTargetRequest::with_avoided` asks for the nearest target
  by walks keeping out of named objects, answered only by a backend whose
  `avoids_objects()` is true (the handle refuses it otherwise); its lower
  bound beyond the plain walk's upper bound, or an unreachable verdict,
  proves every shortest walk enters one of them, ties included.
  `trace_path` (`PathTraceRequest`, `PathTrace`) measures how much of a
  polyline lies over each object's plan footprint, as an interval, the
  handle checking one answer per object and none longer than the path.
  The Axiolid backend answers both: avoided bodies join the obstacles, and
  a trace cuts each segment at the footprint's boundary (a tessellation's
  plan box bounds only from above). `escape-route` with the new
  `walked_passages` derives each space's passages from the walks out of
  its doors: surely a passage the walk round which is longer than the
  plain walk from every door, perhaps any passage not ruled off every
  shortest walk by plan distances, so a passage carries its sure loads at
  least and its possible ones at most, and is found too narrow only with
  one space surely relying on it. Declared passages stay. From a door, the
  multiplied travel is bounded from above by the answer's own walk traced
  over the sections (plain upper bound plus, per section, its length times
  its factor less one) where that is tighter than the largest factor; the
  farthest point keeps the old bound.
  **Fixed:** the Axiolid nearest-target lower bound on a level that is not
  closed (an unmeasured surface or portal, a connector leaving it) is the
  straight line, not the map's distance, which may miss a shortcut.
  **Breaking:** definitions bound to `escape-route` must declare the new
  optional parameter `walked_passages`.
- **Exit doors open in the direction of escape.** (Refs #79)
  `escape-route` gains `exit_door_direction`: every exit door `exit_path`
  reaches must open out of the checked space. Its leaves come from the
  object-frame service and the side the space lies on from the free-space
  service's containment probes, as for `door-swing`. An exit door swinging
  into the space is a finding; one opening away or double-acting passes; an
  exit that is no door is skipped; a door without a hinged leaf, unknown
  leaves or a space beside neither side leave the space not evaluated.
  **Breaking:** definitions bound to `escape-route` must declare the new
  optional parameter `exit_door_direction`.
- **Door swing.** (Closes #82, Closes #74) `door-swing` requires each
  selected door to swing into (`swing_into`) or not into
  (`swing_not_into`) the spaces `space_path` reaches from it, from its
  leaves as the object-frame service states them. Which side of the door a
  space lies on is asked of the free-space service at two small probes per
  hinged leaf, on its swing side and behind it; a double-acting leaf swings
  into both sides, a space neither probe lies in decides nothing, and a
  door without a hinged leaf is not evaluated. It maps the opening
  direction relative to the space type (a WC door opens outward) and the
  door swing model check. No breaking change: the capability is new.
- **Door clear widths from the lining and leaves, and door clearances by
  swing side.** (Refs #82) `keyed-limit`'s `clear-width` gains a step
  between the stated width and the rule's deduction:
  with `clear_width_from_leaves` `passage`, the overall width less the
  lining on both jambs and every hinged leaf's thickness, as the door's leaves state
  them (with IFC, `LiningThickness` and `PanelDepth`), cited as the inexact
  `…:step=lining-and-leaves`. It moves on when the source states no leaves
  or thicknesses or a leaf does not swing. `component-clearance` takes
  `front_axis` `swing` (the side a door's hinged leaves open into) and
  `-swing`, and `align` `handle` and `hinge` (flush with the edge of a
  single hinged leaf's handle or hinge), so the clear areas in front of,
  behind and beside a door are rules; a double-acting, sliding or
  multi-leaf door leaves what it cannot place not evaluated. A threshold is
  the lining's `ThresholdThickness`, read as any property.
  **Breaking:** definitions bound to `keyed-limit` must declare the new
  optional `string` parameter `clear_width_from_leaves`.
- **Distances to door swings.** (Closes #60) `distance` gains
  `subject_extent` and `counterpart_extent`: `door_swing` measures that side
  by the floor sectors its doors' hinged leaves sweep instead of its body,
  in plan (`projection` `horizontal` only). Each sector is bracketed between
  an inscribed and a circumscribed polygon, so the distance is an interval;
  a door without a hinged leaf sweeps nothing, and one whose leaves cannot
  be read is not evaluated or unknown. `ProximityService` gains
  `measure_region_distance` (refusing by default): the plan distance from a
  `ConvexPlanRegion` to an object's footprint as a `RegionDistanceEvidence`,
  answered by the Axiolid adapter from the same 2D closest points as
  `Horizontal`. `ConvexPlanRegion::separation` measures two regions without
  geometry. **Breaking:** definitions bound to `distance` must declare the
  two new optional parameters.
- **Door leaves.** (Refs #36) `ObjectFrameService::leaves` (refusing
  by default with `DoorLeavesError::Unsupported`, forwarded by federation)
  answers a door's `DoorLeaves`: the operation type as the source names
  it, the overall width, the lining thickness where stated, and per
  `DoorLeaf` its closed position, width direction, opening direction and
  up axis (orthonormal, possibly mirrored), thickness where stated, motion
  (`Swing`, `DoubleSwing`, `Slide`, `RollUp`, `Fixed`), and for a hinged
  leaf its `HingeSide` seen from above along the opening direction and its
  `SwingSector` (a quarter disc, a half disc when double-acting;
  `plan_bounds` brackets its footprint between two convex polygons). The
  IFC adapter derives them with `openbim-ifc` 0.7.0's `door_operation`
  (openbimrs/ifc#148; `geometry-select` and `properties` only, no codec or
  geometry kernel) from the placement, `OperationType` and
  `IfcDoorPanelProperties`, and reads `LiningThickness` and each panel's
  `PanelDepth` in metres. A door turned over (`Axis` (0,0,-1)) hangs its
  hinge on the other side. Missing inputs are `NotStated`, refused or
  contradictory operations `Refused`, never defaulted. Window leaves are
  not read: no published crate derives them. No breaking change: the
  trait method has a default.
- **Winders, turning flights, open risers and tessellated flights.**
  (Refs #85) `WalkingSurfaceService::measure_tread_flight` takes a
  `TreadFlightRequest` saying where a turning flight's walking line runs
  (`WalkingLinePlacement`: its centre line, or a distance from the side it
  turns towards), and a `TreadFlight` climbs along a `WalkingLine`:
  `Straight` (a direction) or `Turning` (a plan polyline with a vertex on
  every tread, positions being arc lengths along it). A `Tread` may carry
  its nosing (`PlanSegment`) and whether the riser below it is closed
  (`RiserClosure`); the contract derives winder angles
  (`TreadFlight::winder_angles`) and every riser's closure
  (`riser_closures`). A turning flight's tread states its sides across its
  own direction, square to its nosing; a winder tapers and states none, so
  a flight with winders has no width. `AxiolidWalkingSurfaceService` now
  finds treads with plane detection (`axiolid-inspect` 0.3.2,
  `detect_planes`, axiolid/kernel#131): it measures winders and turning
  flights along a walking line through each tread (along the nosing of a
  tread with parallel edges, along the bisector of a winder's), open
  risers (the tread below ending in a face falling away), and tessellated
  flights with every position widened by the chord deviation (a
  tessellated tread's rectangle is proven within twice it). A turning
  flight's landings and handrails are refused, since they are placed along
  one direction; its headroom above and below is measured as any flight's.
  `stair-geometry` gains `walking_line_offset`, `winder_angle_maximum` (a
  plane angle) and `forbid_open_risers`; its `width_minimum` and
  `width_maximum` leave a flight with winders not evaluated, as they do its
  landing and handrail checks on a turning flight.
  **Breaking:** `measure_tread_flight` takes a `TreadFlightRequest` instead
  of an `ObjectId`; `TreadFlight::try_new` takes the request and a
  `WalkingLine` instead of an `ObjectId` and a direction, and
  `TreadFlight::direction` is replaced by `walking_line`; definitions bound
  to `stair-geometry` must declare the three new optional parameters
  `walking_line_offset`, `winder_angle_maximum` and `forbid_open_risers`;
  the workspace requires `axiolid-inspect` 0.3.2.
- **Openings at corridor ends.** `corridor-end-openings` finds windows (any
  opening `opening_selector` picks among those `opening_path` reaches, such
  as `axioval:derived.adjacent-space:backward`) in the wall a selected
  corridor ends at: within `wall_depth` (0.5 m by default) of the end wall
  and facing more than `facing` (0.1 m) of it, so a window in a side wall
  beside the corner is not one. `PlanSpanService::measure_corridor_ends`
  (refusing by default) answers a `CorridorEndRequest` with `CorridorEnds`:
  each `CorridorEnd`'s point, certified clearance and `EndWall`, either
  `Decided` (the boundary segment and a `WallContact` per subject, with the
  plan gap to the segment and the length faced as `PlanLength` intervals)
  or `Undecided` with its reason. The ends come from an approximate
  skeleton, so their evidence is never exact; an undecided wall or a
  straddling gap or facing leaves the opening not evaluated. The Axiolid
  adapter builds the skeleton with `axiolid-route` 0.3.3, decides a wall
  only when the path stops at it and rays within 20° of the path's
  direction all meet it, and refuses a tessellated space. No breaking change: the trait method
  has a default and the capability is new. (#86)
- **Local circulation within rooms.** `local-circulation` requires, within
  each selected space, a path `width_metres` wide from the entrances
  (`access_path`, such as `axioval:derived.adjacent-space`, with
  `door_selector` or `opening_selector`) to the components
  (`component_selector`, placed in spaces by `space_path`), free up to
  `clear_height_metres` of what `obstacles` occupy. A component the path
  cannot reach is a finding (`no entrance of … reaches it on a path … wide`);
  with `component_mode` `link` the components must be linked with one
  another instead. Every skeleton end of the path must offer a free area
  `end_width_metres` by `end_length_metres` within `end_reach_metres`,
  unless its branch is shorter than `short_end_metres` or its free width
  narrower than `narrow_end_metres`; the `passing_*` parameters require
  passing spaces along the path from each entrance to each component, as
  on accessible routes. `tolerance_metres` (default 0.05 m) says how close
  the path must pass an entrance or component. Door swings are not
  subtracted: sources state none. Three-valued throughout. It rests on a
  new free-space measurement, `FreeSpaceService::map_circulation`
  (`CirculationRequest`, `CirculationMap`; the default refuses): pieces of
  the free area eroded by half the width from inside, which prove a path,
  possible pieces from outside, which prove there is none, which pieces
  come near each entrance and component, and the skeleton of the pieces
  with proven half widths. The Axiolid adapter answers it with one-sided
  disc morphology and `axiolid_route::skeleton`; the workspace now requires
  `axiolid-route` 0.3.3 and resolves `axiolid-triangulate` and
  `axiolid-predicates` 0.3.1. `passing_spaces` judges any polyline in one
  space. (#78)
- **Space-boundary coverage.** (Refs #74) `BoundaryCoverageService`
  answers a `BoundaryCoverageRequest` (a space and a plane tolerance) with
  a request-bound `BoundaryCoverage`: the space body's surface area, the
  covered, uncovered and overlapping areas as `SurfaceAreaInterval`s,
  every declared boundary as a `MeasuredBoundary` (`OnSurface` with its
  area, or `OffSurface`) and the overlapping pairs (`BoundaryOverlap`).
  The contract derives the covered share; evidence is exact only when
  every interval is a point, and the method refuses by default.
  `AxiolidBoundaryCoverageService` groups the body's faces by plane,
  assigns boundary triangles to the face plane they lie on within the
  tolerance, and bounds the areas with overlay `Region` union,
  intersection and difference; a plane off the coordinate axes widens by
  its projection's rounding and the overlay's grid snapping, a
  tessellated boundary by its chord deviation, and a curved body or an
  unreadable boundary refuses. The capability `space-boundary-coverage`
  judges `minimum_covered_share`, `maximum_uncovered_area` and
  `maximum_overlap_area` (with `plane_tolerance`) per space, and always
  reports a boundary lying on no face of the body. With `--geometry` the
  CLI lowers each `IfcRelSpaceBoundary` connection surface
  (`IfcCurveBoundedPlane`, `IfcFaceSurface`, `IfcAdvancedFace`,
  `IfcFaceBasedSurfaceModel`) in its space's frame and meshes it.

- **Stair and ramp handrails, ramp end spaces and landing doors.** (Refs
  #85) `WalkingSurfaceService::measure_handrails` answers a
  `HandrailRequest` (subject, `WalkingStretch`, the rails a rule selects,
  how far outside the sides and above the pitch line a rail may lie, and
  an extension length) with `HandrailEvidence`: the pitch line's ends and
  the walking surface's sides, and per rail a `RailMeasurement` of its
  positions along and across, the least and greatest height of its top
  above the pitch line (a flight's nosing line, a run's surface) and how
  much its top rises over the extension beyond each end. The contract
  derives each extension and the `RailSide` a rail runs along; the
  method refuses by default. `AxiolidWalkingSurfaceService` requires a
  rail's upward faces to fill one rectangle along the walking direction
  (any other rail refuses), bounds its top by the upper envelope of its
  edge lines with a numerical margin, and widens a tessellated rail by
  its chord deviation. `stair-geometry` and `ramp-geometry` take
  `handrail_objects`, `handrail_reach_across`, `handrail_reach_above`,
  `handrail_height_minimum`, `handrail_height_maximum`,
  `handrail_extension_minimum` (the rail reaching that far beyond each
  end, level there) and `handrail_sides` (`one` or `both`, with
  `handrail_both_sides_above_width` for both on wider flights and runs).
  `ramp-geometry` also takes `landings_required` (a landing at both ends
  of every run), `end_space_depth`, `end_space_width`, `end_space_height`
  and `end_space_obstacles` (a free box in front of the lowest and beyond
  the highest run, through the free-space service), and `landing_doors`
  with `landing_door_height` (no door standing on a landing at a run's
  end). A stair near a ramp is a `distance` rule in `nearest` mode.
  **Breaking:** definitions bound to `stair-geometry` must declare the
  eight new optional handrail parameters, those bound to `ramp-geometry`
  those eight and `landings_required`, `end_space_depth`,
  `end_space_width`, `end_space_height`, `end_space_obstacles`,
  `landing_doors` and `landing_door_height`.
- **Escape routes: multiplied sections and passage widths.**
  `escape-route` takes a `sections` table (`objects`, `factor` of at least
  one, optional `shared_by` and `label`): a metre walked on those objects
  counts `factor` times, and with `shared_by` only where at least that many
  checked spaces reach the section along `section_path`. Metric routing
  answers the plain walk, so the multiplied travel is bracketed between the
  plain walk's lower bound and its upper bound times the largest factor of
  a section the walk may cross; a section whose horizontal distance from
  the start surely exceeds that bound is left out. Travel within the
  maximum only unmultiplied is not evaluated, never a pass. With
  `passage_selector`, passages (reached along `passage_path`, or the space
  itself) must be as wide as the new `widths` column `passage_width` for
  the summed load of every checked space relying on them: a stated
  `passage_width_property` decides both ways, the shorter side of the
  least-area rectangle enclosing the footprint only a failure, and a space
  of unknown load leaves the passage not evaluated. Exit door opening
  direction stays open (openbimrs/ifc#148). **Breaking:** definitions bound
  to `escape-route` must declare the new optional parameters `sections`,
  `section_path`, `passage_path`, `passage_selector` and
  `passage_width_property`, and the new `widths` column `passage_width`.
  (#79)

- **Stair and ramp widths, landings and headroom below.** (Refs #85) A
  `Tread` and a `SlopedRun` may carry the positions of their sides across
  the walking direction (`with_sides`, along `across`), stated only where
  the surface fills that rectangle; `TreadFlight::width` is the narrowest
  tread's. `WalkingSurfaceService::measure_landing` answers a
  `LandingRequest` (subject, `WalkingEnd`, the candidates a rule selects)
  with `LandingEvidence`: the direction leaving the end, its arrival line
  (the first riser, the last riser, a run's end) and the `Landing` a
  candidate's level surface carries there, with its far side and sides
  when it is a rectangle, so depth and width are derived as sure intervals.
  `measure_clearance_below` answers a `ClearanceBelowRequest` with the
  least height of the subject's underside above the floors of the spaces a
  rule selects, leaving out where it rests on them. Both default to a
  refusal. `AxiolidWalkingSurfaceService` proves rectangles from the
  boundary edges of the faces and their area, finds one landing surface
  per end within `LANDING_REACH` (several are refused, never merged; a
  ramp may carry its own landings, a flight's top tread is no landing) and
  measures the clearance below with a numerical margin, never exactly.
  `stair-geometry` and `ramp-geometry` take `width_minimum` and
  `width_maximum` (the flight's or each run's width), `landing_objects`
  with `landing_depth_minimum`, `landing_width_minimum` and
  `landing_at_least_walking_width` (the landing at least as deep and wide
  as the flight or run), and `minimum_headroom_below` with
  `headroom_below_spaces`; `stair-geometry` also takes `landings_required`
  (a selected slab or landing meets both ends). A landing that fills no
  rectangle, or an end the selection leaves undecided, is not evaluated.
  **Breaking:** definitions bound to `stair-geometry` must declare the nine
  new optional parameters, those bound to `ramp-geometry` the eight.
- **Surface transparency.** `axioval:presentation.Transparency`
  (`axioval_ir::PRESENTATION_TRANSPARENCY`) lists every distinct
  transparency of an object's styled body surfaces, ascending, from `0.0`
  (opaque) to `1.0`, so a selector can leave see-through objects out of a
  view's blockers: `not` `Transparency` `greaterThanOrEquals 0.5` with
  `quantifier: all` keeps opaque and unstyled objects and drops glazing.
  The IFC adapter reads it through `ifc-style` 0.3.0: an item's own
  `IfcStyledItem`, else its `IfcPresentationLayerWithStyle`, is
  authoritative; mapped representations are followed; an item with no
  surface style of its own is drawn with the styles of its object's
  material (`IfcMaterialDefinitionRepresentation`). An unset
  `Transparency` is opaque, as the schema states. An object without a
  styled surface is exactly absent; a surface style without shading, and
  two styled items on one item, are refused. (#71)
- **Footprints with their own axes.** `PlanSpanService::measure_rectangle`
  answers the rectangle of least area enclosing a footprint as a
  `PlanRectangle`: centre and radius, two unit axes and how far they may be
  turned, and the half extents as intervals. `RectangleOrientation` says
  whether the axes are the footprint's own (`Unique`), one of several
  least-area orientations (`Tied`) or unproven on a tessellation;
  `width_and_length` answers only for a unique orientation, `long_axis`
  also needs one side surely longer (a square has none), and
  `long_axis_angle` bounds the acute angle between two long axes. The
  default refuses. The Axiolid service measures it with the overlay's exact
  rotating calipers (axiolid-overlay 0.3.2, now the workspace's minimum),
  widened by the kernel's rounding bound, and exactly from the extreme
  coordinates when the rectangle lies along the coordinate axes.
  `PlanAreaService::measure_outside_bands` measures a footprint's area
  outside a set of `PlanBand`s, each the convex hull of two footprints cut
  to the stretch along a direction that both reach; the default refuses,
  and the Axiolid service brackets each computed cut inwards and outwards
  and refuses a band bounded by a tessellated footprint. (#87, #61)
- **Parking bays.** `parking-bay` checks each selected bay along its own
  axes, never its bounding box: `min_width`, `max_width`, `min_length`,
  `max_length`, `min_height` and `max_height`; with `aisles`,
  `orientation` (`parallel`, `perpendicular` or `angled`) and
  `angle_tolerance`, its long axis against an aisle within `aisle_reach`;
  with `obstacles`, `obstruction_reach`, `end_obstructions` and
  `side_obstructions` (`none`, `one`, `both`), how many ends and sides
  objects within reach obstruct, from their extents along the bay's axes.
  A bay turned 45 degrees whose box is long enough but which is itself too
  short is found. A bay without a unique orientation, or a square one
  where its ends matter, is not evaluated. (#87)
- **Wall spacing.** `wall-spacing` judges the parallel walls or beams a
  storey reaches along `member_path`: pairs whose long axes lie within
  `angle_tolerance` of parallel and that face each other must stand at
  least `minimum` apart in plan, and with `maximum`, `footprints`,
  `footprint_path` and `uncovered_above`, the bands between pairs at most
  `maximum` apart must cover each footprint object up to that area. Sure
  and possible pairs bound the uncovered area from above and below. (#61)
- **Axis-compatible counterparts.** `counterpart-coverage` takes an
  optional `axis_tolerance`: only counterparts whose long axis lies within
  it of parallel to the element's count, one surely at another angle is
  left out, and one whose angle or axes are undecided is a possible cover
  only. **Breaking:** definitions bound to `counterpart-coverage` must
  declare the new optional parameter `axis_tolerance`. (#63)
- **Containment and cover.** The new capability `containment` checks that
  the selected inner elements (columns, reinforcement) lie in
  `counterparts` (walls, concrete bodies): their certified shared volume is
  at least `minimum_volume_ratio` of the smaller body's, judged on the
  interval, and with `combine_adjacent` outer elements whose surfaces meet
  count together, the combined volume bounded by inclusion and exclusion. A
  `cover` table bounds the signed distance from the inner body to one class
  of the outer element's faces (`top`, `side`, `bottom`, `any`) from
  `inside` (a cover) or `outside` (a protrusion) between a minimum and a
  maximum; `minimum_count` and `maximum_count` bound the inner elements per
  outer element, and `report_orphans` reports one lying in none. Undecided
  containments, straddling intervals and counts the undecided elements
  could change are not evaluated. The proximity contract gains
  `measure_face_distance` (`FaceDistanceRequest`, `FaceClass`,
  `FaceDistanceEvidence`, `FaceDistanceError`), a signed distance positive
  inside the host and negative outside, refused by default; the Axiolid
  adapter answers it exactly for a body wholly inside an exact planar host
  and with sound bounds otherwise, refusing a tessellated or open host. (#59)
- **Intersection volume and a volume tolerance.** `ProximityEvidence`
  carries an optional `IntersectionVolume`: the certified volume two closed
  bodies share and each body's own, as `VolumeInterval`s
  (`with_intersection_volume`, `intersection_volume`,
  `ratio_of_smaller`). The Axiolid adapter measures it with
  `axiolid-inspect`'s certified volume integrals, exactly zero for bodies
  apart, unmeasured for open or refused meshes, and widened for a
  tessellation by the volume within its chord deviation. `clash` and the
  `clash-matrix` cells take `volume_tolerance_cubic_metres`: an
  intersection counts only when its shared volume exceeds it, a straddling
  or unmeasured volume leaving the pair not evaluated. **Breaking:**
  definitions bound to `clash` must declare the new optional parameter, and
  `clash-matrix` definitions the new optional `cells` column. (#57)

- **Escape routes.** The new capability `escape-route` checks each space
  against the first row of a `uses` table whose `spaces` selector picks it:
  `maximum_travel` from the farthest point of its walkable area
  (`route_start: farthest-point`, the default) or from each of its doors
  (`door`, through `door_path` and `door_selector`) to the nearest exit,
  the number of `exits`, and, with `area_per_occupant`, exit widths for
  the occupant load (footprint over area per occupant, rounded up) from a
  `widths` table (`occupants`, `width` per exit, optional `total_width`).
  Exits are the `exit_selector` objects `exit_path` reaches, as for
  `exit-separation`. Widths are stated clear widths
  (`clear_width_property`); without one, an exit whose whole footprint is
  narrower than required is a finding and anything else is not evaluated.
  Travel follows a point's walking line (`walking_height`,
  `walking_step`) and is bounded through the sure exits from above and
  every possible exit from below; part of a space that reaches no exit is
  a finding. Stair and shared-section multipliers, passage widths and exit
  door opening direction (door leaves, openbimrs/ifc#148) are not checked.
  (#79)
- **Nearest targets and farthest points in metric routing.**
  `MetricRoutingService` gains `nearest_target` (`NearestTargetRequest`,
  `NearestTargetOutcome`: the distance from one point to the nearest of
  several targets, or complete evidence that none is reachable) and
  `farthest_point` (`FarthestPointRequest`, `FarthestPointOutcome`: a
  certified interval on the largest distance from any point of a region to
  its nearest target, with a witness point and convergence against a
  tolerance, or a point of the region no target reaches). Both default to a
  refusal; the handle binds every answer to its request.
  `AxiolidMetricRoutingService` answers them with one `axiolid-route`
  distance map per query: targets may stand in a portal, so exit doors
  (also to the outside) are targets; the upper bound holds on any level and
  the lower bound and unreachable verdicts need a closed one with every
  target placed; farthest points are for a point body only.
  `space-distance` now walks with two nearest-target queries (sure and
  possible destinations) instead of one route per pair, so a body sweep is
  proven to one destination only. **Breaking:** `MetricRoutingError` gains
  `NoTargets`, `InvalidTolerance` and `InconsistentResponse`; the workspace
  requires `axiolid-route` 0.3.2. (#79)
- **Floating clearance volumes and size modes.** `component-clearance`
  takes `slide_from` and `slide_to`: the volume floats and is free when it
  is free at some offset between the two across the side. It is decided by
  the placement search in the spaces `space_path` reaches, with a
  frame-offset domain anchored on the component where `align` and
  `lateral_offset` put the volume and the obstacle band from its base up by
  its height; a witness for the volume grown by its position interval
  passes, a proof that the shrunk volume fits at no offset is a finding
  relating the spaces, anything else is not evaluated. `size_mode`
  (`minimum`, the default, `maximum` or `fixed`) and `size_tolerance`
  bound the size: a minimum is checked less the tolerance, a maximum is
  exceeded when the volume one tolerance larger in any one dimension is
  free, fixed or floating. The largest fitting volume is not measured.
  **Breaking:** definitions bound to `component-clearance` must declare the
  new optional parameters `slide_from`, `slide_to`, `size_mode` and
  `size_tolerance`. (#83)
- **Passing spaces on accessible routes.** `accessible-route` takes
  `passing_width_metres`, `passing_length_metres`,
  `passing_spacing_metres` and `passing_reach_metres`: every proven route
  must offer a free box that size, `clear_height_metres` high, at most every
  `passing_spacing_metres` along it, its ends counting as passing spaces.
  The route is the metric-routing polyline between the start's and the
  destination's representative points; it is searched in tiles no longer
  than half the spacing, segment by segment, with frame-offset placement
  domains anchored on the segments in the route spaces it crosses. A
  witness in every interior tile passes, a run of tiles proven empty longer
  than the spacing is a finding relating the start, and anything else is
  not evaluated, as is a destination without the metric-routing, plan-span,
  vertical-extent or free-space service. **Breaking:** definitions bound
  to `accessible-route` must declare the four new optional parameters.
  (#77)
- **Free floor space options.** `free-floor-circle` and
  `free-floor-rectangle` take an `obstacles` selector (default: every other
  object, as before), an elevation band `band_from_metres` /
  `band_to_metres` above the floor in which obstacles count (default: the
  floor up by `height_metres`), and a `merge_path` whose spaces are searched
  together with the selected one, such as a derived
  `overlapping-group-space` or a stated grouping. An obstacle the selection
  cannot decide can only keep a proof of absence open: the proof is asked
  again without it and stands only if it still holds. Merged spaces are
  never obstacles, are related to the finding, and make the request
  unconstrained instead of supported by one space. `PlacementRequest`
  gains `with_band` (`ElevationBand`) and `with_merged_scopes`; a
  frame-offset anchor may be grounded on another object than the scope,
  such as a door, and `FrameOffsetPlacement::contains_frame` is public. The
  Axiolid placement search clips obstacles to the band, searches the union
  of merged scopes on one floor, and answers frame-offset domains: the
  configuration space intersected with the box of admitted offsets, exact
  for fixed orientations, with absence proven against the box grown by
  1 µm. Its witness search now also tries slab midpoints, so a free region
  around a column is no longer refused. A free corridor width is left out:
  deciding whether an eroded region connects two sides is not sound yet.
  **Breaking:** definitions bound to either capability must declare the
  new optional parameters `obstacles`, `band_from_metres`,
  `band_to_metres` and `merge_path`; `FreeSpaceError` gains
  `InvalidElevationBand` and `MergedScopeConflict`; a frame-offset anchor
  grounded on another object is no longer refused as
  `PlacementScopeMismatch`. (#84)
- **Shelf capacity measures a real layout.** `shelf-capacity` no longer
  bounds shelving by the footprint's bounding box with a lower bound of zero,
  which no room could pass. The Axiolid adapter lays parallel bands
  `shelf_depth_metres` deep across the footprint, a band against a wall, an
  aisle `horizontal_spacing_metres` wide, two bands back to back, and so on,
  each band served by the aisle along one side; a band carries shelving where
  its whole depth lies on the floor outside every door clearance and its
  aisle on the floor. A door's swing is unknown, so its clearance is every
  point within `door_clearance_metres` of its footprint, measured from the
  room's side of the wall. Bands run along both axes of the footprint's and
  every door's least-area rectangle, anchored at either wall, and the
  longest layout counts, stacked in whole tiers up to the lower of the top
  elevation and the clear height. The interval holds the layout's length on
  the true geometry, so a compliant room passes: a 6 × 4 m room with one 1 m
  door holds 84 m in the documented arrangement. A space whose clear height
  lies below `top_elevation_metres` is a new finding, `space too low for the
  shelving`. Doors and openings are the rule's selection: `access_path`
  (required), `door_selector`, `opening_selector` and `space_selector` read
  them as `space-connection` does (`axioval:derived.adjacent-space`, or a
  stated relationship), and they travel in the request. Findings take the
  rule's severity and relate the doors. **Breaking:** definitions bound to
  `shelf-capacity` must declare the four new parameters, `access_path`
  required; `horizontal_spacing_metres` is now the aisle between bands, not
  the pitch of uprights, and `door_clearance_metres` the clearance's reach,
  not wall length per doorway. `AxiolidGeometry::with_doorways` and
  `doorway_count` are removed, and the CLI no longer counts doorways from
  space boundaries; `LinearQuantityRequest` gains `with_doors` and `doors`,
  `LinearQuantityEvidence` `with_clear_height` and `clear_height`, and
  `AxiolidLinearQuantityService` takes opening voids. The bands follow the
  same least-area rectangles `measure_rectangle` answers; any orientation,
  tied or unproven, only proposes a layout. (#55)
- **Building envelope: recesses and light wells.** `recess-width` requires
  every recess of a footprint, a pocket between its outer boundary and its
  convex hull, to be as wide at its mouth as the first row of a
  `requirements` table keyed by depth demands (`minimum_depth_metres`,
  `maximum_depth_metres`, `minimum_width_metres`,
  `minimum_width_per_depth`). The convex hull is the reference because it is
  orientation-free and each of its pockets is a genuine indentation; a
  minimum-area rectangle would also report the corners of a trapezoidal room.
  `light-well` judges the spaces `member_path` reaches from each well: no
  vertical gap above `gap_tolerance_metres`, a shared plan section (the
  intersection of their footprints) that is not empty, and that section's
  area and width, the short side of its least-area rectangle, against the
  first row of `requirements` whose `maximum_height_metres` the well's
  height does not exceed. `PlanSpanService` gains `measure_recesses`
  (`PlanRecesses`, `PlanRecess`) and `measure_section` (`PlanSection`), both
  refused by default; the Axiolid adapter measures them on exact footprints
  and refuses tessellated ones. A section's sides come from the same
  least-area rectangle as `PlanRectangle` and only for a unique orientation:
  a tied section is refused and its well not evaluated. Adjacency to a wall declared external is a
  `distance` rule (`counterparts` the walls with `IsExternal` true,
  `nearest`, `horizontal`, `maximum_metres`), documented with an end-to-end
  test; it needs no capability of its own. (#67)
- **Component visibility.** `component-visibility` requires targets within
  a `radius` of an eye `eye_height` above each component's base, over its
  footprint centre, to be in view past the `blockers` selection: at least
  `minimum` of them (`mode: at-least`, default 1) or none (`mode: none`).
  The new line-of-sight contract (`SightService`, `SightServiceHandle`,
  `SightRequest`, `SightEvidence`, `SightOutcome`) answers `Visible` with a
  witness point, `Hidden` with the occluders, which must be requested
  blockers, or `Undecided`, and bounds the distance to the target so a
  target surely beyond the range is not looked at. The Axiolid adapter
  (`AxiolidSightService`) answers with the kernel's certified
  `line_of_sight`: a target covered only where two separate blockers meet
  stays undecided, and tessellated targets in range or blockers that may
  matter refuse. Undecided targets, straddling distances and undecided
  blockers decide only what they cannot change. The CLI registers the
  service with `--geometry`. See-through blockers are left out by the
  `blockers` selection, through `axioval:presentation.Transparency`. (#71)
- **Effective coverage.** `effective-coverage` requires the union of the
  `sources`' effect areas, clipped to each element's footprint, to cover at
  least `minimum_ratio` of it. An effect reaches `range` as `mode` says:
  the source's footprint grown (`grown`), grown but only for sources
  touching the element within `touch_tolerance` (`touching`), the points
  within that travel distance of the source's centre (`travel`), or the
  points its centre sees (`visible`), travel and sight going round the
  `blockers`' footprints. With `capacity_property` and
  `capacity_multiplier`, the summed property of the sources reaching the
  element times the multiplier must also reach its area. The plan-area
  contract gains `measure_coverage` (`CoverageRequest`, `Participant`,
  `EffectReach`, `CoverageEvidence`, `EffectMeets`; the default refuses): the
  covered area is an interval from the certain sources' inner bounds to
  every source's outer bound, whole when an effect cannot be measured, and
  each source's effect is reported as meeting the footprint surely,
  possibly, not or unmeasured. The Axiolid adapter dilates footprints with a
  stated side (`Region::dilate_inner`, `dilate_outer`), cuts the exact
  visibility polygon to discs inscribed in and circumscribing the range, and
  judges convex cells of the free region by the kernel's travel-distance
  map. Uncertain sources raise only the upper bound, uncertain blockers
  narrow only the lower. Effects propagating into connected spaces and an
  area taken from a property wait. (#72)
- **Above or below in vertical distances.** `distance` takes a
  `vertical_direction` (`either`, the default, `above` or `below`) with the
  `vertical` projection, so a rule can require a sprinkler at most 0.5 m
  below the ceiling (`nearest`, `maximum_metres` 0.5, `above`) or nothing
  above within 2 m (`none_closer_than`, `above`). A counterpart is above
  unless it lies lower at both ends of its vertical extent, below unless it
  lies higher at both; the distance is the one-sided gap, zero when the
  extents overlap. `ProximityProjection::Vertical` carries a
  `VerticalDirection`; `projected_candidate_pairs` prunes each direction by
  its one-sided box gap and drops counterparts whose box lies wholly on the
  other side, keeping a pair when either orientation the groups allow
  qualifies. The Axiolid adapter measures directions exactly on planar
  meshes and leaves the side open where a tessellated end lies within the
  combined chord deviation of the subject's. **Breaking:** definitions bound
  to `distance` must declare the new optional parameter
  `vertical_direction`; `ProximityProjection::Vertical` gains the
  `direction` field, so code constructing or matching it must name it. Door
  swing footprints as distance sources wait on door leaves
  (openbimrs/ifc#148). (#60)
- **Report tables.** A report carries named tables of measured values
  beside its findings (`Report::tables`, `axioval_ir::ReportTable`): per
  rule, typed columns (`quantity` with its SI dimension, `number`, `text`)
  and one row per scope, keyed like findings (`object_id`, `source`, or
  neither for the project), with `exact`, `interval` or `unknown` numbers
  and text. Tables are ordered by rule and name, rows by scope; names,
  row widths and values are validated when built and when read. The
  field is omitted when empty, so a report without tables serializes byte
  for byte as before. Capabilities add tables with
  `CapabilityEvaluation::push_table`; the runtime binds each to its
  compiled rule and fails the run (`EngineError::DuplicateReportTable`)
  when a rule reports one name twice. `level-spacing` reports `levels`
  (`elevation`, `height`) and, with `space_selector`, `spaces` (`level`,
  `height`, `level_height`); `plan-area` reports `areas` (`plan_area` or
  `facade_area`); `area-ratio` reports `ratios` (`numerator_area`,
  `denominator_area`, `ratio`). They report every measured value, passing
  or not, and need no new parameter. `axioval report` summarizes each
  table as a group (rows, columns, example objects) and lists its rows
  with `--section tables`, filtered by `--rule` and `--object`; BCF export
  ignores tables. Space height against its storey's height stays with
  `level-spacing` (`space_selector`), now visible per space in `spaces`.
  **Breaking:** `Report` gains the public field `tables`, so a struct
  literal must set it; `EngineError` gains a variant; a report containing
  tables needs a reader of this version, since older readers reject the
  unknown field. (#56)

- **Accessible route.** `accessible-route` requires each selected
  destination to be reachable from a start point through the route spaces
  for a mobility profile (`width_metres`, `clear_height_metres`), through
  the selected portals and the lifts, ramps and stairs selected by kind.
  Portals must be at least `door_width_metres` wide, ramps and stairs
  `ramp_width_metres` and `stair_width_metres`, read from
  `clear_width_property` where the model states them and from the
  geometry's upper bound otherwise; `forbid_stairs` (the default) makes a
  room reached by stairs only a finding. A proven route passes, a proven
  block is a finding that relates the blocking doors, stairs or rooms, and
  anything else is not evaluated. Stated door widths go into the
  walkability request, so a model that states them lets the geometry prove
  a door passable. (#77)
- **Rule judgement of walkable passages.**
  `WalkabilitySnapshot::route_between_admitting` routes with a
  `PassageAdmission` (`Admitted`, `Undecided`, `Refused`) per passage on
  top of its width, and `blocking_passages` returns the cut of passages
  that blocks an unreachable route. `WalkabilityRequest::with_stated_clear_widths`
  carries clear widths a rule reads from its source; `AxiolidWalkabilityService`
  treats them as host-stated ones (the narrower wins) and bounds even an
  opening's crossing by them. `WalkabilityError` gains
  `InvalidStatedClearWidth`; matching it exhaustively is a breaking change.
  (#77)
- **Door clear widths in `keyed-limit`.** The new `quantity` `clear-width`
  limits a door's clear width per door type: the length
  `quantity_property` states, else, when that is exactly absent, the length
  the new parameter `overall_width` states (with IFC,
  `axioval:attributes.OverallWidth`) less the new `width_deduction`, a
  non-negative length the rule states for frame and lining. The deduction
  is the rule author's declared approximation: the finding says so and cites
  the inexact evidence entry
  `axioval:derived.clear-width:<door>:step=overall-width-less-deduction;deduction=<metres>`.
  A stated value that is null, not a length or not positive, an absent
  overall width and a deduction leaving no width are not evaluated, never
  replaced by the next step. Widths are read as the decimals they display,
  so a 1 m door less 0.1 m meets a 0.9 m minimum. The capability model's
  new "Doors" section maps every door-accessibility sub-check to a rule:
  clear width, threshold height and glazing ratio as stated values, the
  distance between doors through `distance` (`none_closer_than`,
  `horizontal`), and the clear areas beside the leaf and the opening
  direction as not yet decidable (door leaves, openbimrs/ifc#148; lining
  and panel properties, openbimrs/ifc#149; rectangles fixed to the door,
  #18). **Breaking:** definitions bound to `keyed-limit` must declare the
  new optional parameters `overall_width` and `width_deduction`. (#82)
- **Distances and connections between spaces.** Two capabilities.
  `space-connection` checks each space against the rows of a `connections`
  table whose `from` selector picks it: direct access to a space `to` picks
  `allowed`, `required` or `forbidden`, through `any` door or opening, only
  `doors` or only `openings`, and a direct exit to the outside likewise.
  `space-distance` checks the nearest destination a row of its `distances`
  table names (`to`, optionally on the same storey and with direct access)
  against a `minimum` and a `maximum`, in a straight line between the
  footprints' centroids or walking the metric route between them. Doors
  (`door_selector`) and openings (`opening_selector`) reach their spaces
  through `access_path`: with `axioval:derived.adjacent-space` two spaces
  must lie on opposite faces and a face entering no space is the outside;
  a stated relationship such as `IfcRelSpaceBoundary` connects spaces but
  cannot show an exit. A walk starts at a space's centroid on its floor and
  refuses a space whose centroid lies outside its footprint. Everything is
  three-valued: an element of undecided type or unreadable spaces, a refused
  route or an undecided destination leaves only what it could change not
  evaluated; a blocked route is no destination. Each pair is routed on its
  own until a many-target search exists (axiolid/kernel#186). (#80)
- **Footprint centres.** `PlanSpanService::measure_centre` (default: refuse)
  returns a `PlanCentre`: the centroid the `centres` span measures from, the
  radius the true one lies within, and a `CentrePlacement` (`Inside`,
  `Outside`, `Undecided`); the handle refuses a centre of another object.
  `AxiolidPlanSpanService` places it against the measured footprint, off
  every edge by more than its radius plus the chord deviation. (#80)
- **Free space around components.** The new capability
  `component-clearance` requires a fixed box (`width`, `depth`) or cylinder
  (`radius`), `height` high, on a stated `side` (`front`, `back`, `left`,
  `right`, optionally `both_sides`) of each selected component, placed in
  its placement frame. The rule states which axis is the front
  (`front_axis`: `forward`, `-forward`, `right`, `-right`, or `stated` for a
  front the source states); none is inferred. The volume starts at the
  component's outermost point on that side plus `offset`, is centred on it
  or flush with an edge (`align`, `lateral_offset`), and rises from the
  floor of the spaces `space_path` reaches or the component's bottom or top
  (`height_reference`, `vertical_offset`). `obstacles` less
  `allowed_intruders` may obstruct it; `protrusion` lets them reach that far
  in through any plan side; `within_space` also requires its plan inside the
  (merged) spaces. Measured positions are intervals: the union of every
  position must be clear, or their common part obstructed, otherwise the
  side is not evaluated; undecided obstacles can only obstruct. A sliding
  (floating) volume waits for the placement search. (#83)
- **Clearance containment.** `FreeSpaceService::assess_containment` answers
  a `ContainmentRequest` (a clearance frame and shape and the scopes it must
  lie in) with `ContainmentOutcome::Inside` or `Outside`, exact and bound to
  the request; the default implementation refuses. `AxiolidFreeSpaceService`
  implements it from the overlay difference of the footprint's bounds less
  the scopes' footprints, refusing a cylinder whose band straddles a scope
  boundary and a scope without a mesh or tessellated. The clearance frame's
  origin is documented as the centre of the volume's base. (#83)
- **Walkability and metric routing from geometry.** `axioval-axiolid` now
  implements both contracts, and `--geometry` registers them.
  `AxiolidWalkabilityService` builds a region per selected surface (its floor
  footprint minus the obstacles' parts inside the headroom band) and two per
  selected entrance, one per face. A portal crossing's width is at most the
  longest free interval of its mid-line (and a stated clear width), so a door
  narrower than the route width makes the route `Unreachable` with complete
  evidence; a crossing is definite only when a sweep of the body from
  landing to landing is proven inside the free region with exact booleans
  and the leaf and lining admit it (a bodiless opening, or a door whose clear
  width the host states). `AxiolidMetricRoutingService` routes on the
  origin's level over host-declared surfaces, portals and connectors, every
  other body obstructing between the maximum step and the clear height: a
  proven sweep gives `Reachable` with its length as the upper bound and the
  exact point shortest path (narrow portals cut) as the lower bound; a level
  that the points or narrow portals separate, with no vertical connector
  touching it, is `Blocked`. A gap narrower than the body inside a room is
  refused rather than reported blocked until one-sided erosion is published
  (axiolid-overlay 0.3.1). The CLI declares every `IfcSpace` a surface,
  every `IfcDoor` and opening element a portal and every stair, ramp and
  transport element a connector, and states no clear widths. Passage and
  route evidence cites the measured object's own source, so it stays right
  with several models; both services are bound to every snapshot. New
  dependency:
  `axiolid-route` 0.3.0. (#76)
- **Typed vertical connectors.** `VerticalConnector` pairs an object with a
  `VerticalConnectorKind` (`Lift`, `Ramp`, `Stair`);
  `WalkabilityRequest::with_connectors` selects them and
  `VerifiedWalkablePassage::with_connector` marks a climb, which the snapshot
  accepts only for a requested connector of the same kind.
  `WalkabilitySnapshot::route_between_avoiding` routes without the forbidden
  kinds, so a stairs-only connection is `Unreachable` once stairs are
  forbidden. `WalkabilityError` gains `ConflictingConnector`,
  `PortalConnectorPassage`, `ForbiddenConnectorPassage` and
  `Unavailable(String)` (a backend refusal); matching it exhaustively is a
  breaking change. (#76)
- **Clash matrix.** The new capability `clash-matrix` judges each candidate
  pair with the tolerance profile and severity of one row of its `cells`
  table. A cell keys both sides of the pair (`subject_*`, `counterpart_*`)
  by a pattern over the discipline the object's source plays, patterns over
  the text properties `key_1` to `key_3` name, and a selector (an entity
  class), and gives `clash`'s tolerances and class switches as columns, with
  an optional `severity` and `label`. The single most specific cell applies:
  the one keying the most categories, then the one with the most literal
  pattern characters; cells cover a pair either way round unless
  `symmetric` is false. Tied cells or an unreadable category leave the pair
  not evaluated; a pair no cell covers is ignored or, with
  `report_unmatched`, reported. Same-system exclusion is on by default and
  needs `system_path` (or `exclude_same_system: false`); same-layer
  exclusion is off by default; `exclude_paths` works as for `clash`. The pair
  judgement, measurement and exclusions are shared with `clash`, so a cell
  means exactly what a `clash` rule with its values means. (#58)
- **Clash classes, axis tolerances and pair exclusions.** `clash` now puts
  each pair in one class: a **duplicate** (the two surfaces lie within
  `duplicate_tolerance_metres` of each other, default zero), one body
  **inside** the other, or an **intersection**, which counts only when its
  extent exceeds `horizontal_tolerance_metres` along both plan axes and
  `vertical_tolerance_metres` in height. `report_duplicates`,
  `report_containment` and `report_intersections` switch each class off; a
  switched-off class is not reported as another. `exclude_paths` skips pairs
  whose objects reach a shared target, or each other, through a relationship
  path (`IfcRelAssignsToGroup:backward` for the same system,
  `IfcRelAggregates:backward` for the same parent element, a port path for
  connected elements), and `exclude_same_layer` pairs on a shared
  presentation layer. Every comparison is on an interval: a straddling
  tolerance or an exclusion that cannot be decided leaves a pair not
  evaluated unless it is a finding either way. The contract gains
  `OverlapExtents` (the intersection's extent along x, y and z as intervals)
  and the Hausdorff distance between two surfaces on `ProximityEvidence`
  (`with_overlap_extents`, `with_hausdorff`); `AxiolidProximityService`
  measures both, witnessing the intersection's vertices from edge crossings
  and inside vertices and bounding the Hausdorff distance per triangle. The
  intersection volume, and a volume tolerance, wait on a certified mesh
  boolean (axiolid/kernel#183). **Breaking:** definitions bound to `clash`
  must declare the eight new optional parameters; a service that measures
  no Hausdorff distance leaves touching pairs not evaluated while duplicates
  are reported. (#57)
- **Counterpart coverage.** The new capability `counterpart-coverage` checks
  that each selected element is covered by the objects `counterparts` picks,
  typically another discipline's elements (a `discipline` selector with an
  entity type), in plan and in height: the share of its footprint outside
  the union of the counterparts' footprints grown by the horizontal
  tolerance, and the share of its vertical extent outside the vertical
  extents, grown by the vertical tolerance, of the counterparts overlapping
  it in plan. Coverage declares one `tolerance`, conformity
  `horizontal_tolerance` and `vertical_tolerance`; a negative tolerance
  switches its check off. `info_above`, `warning_above` and `error_above`
  grade the uncovered share into severities. Shares are intervals: one
  straddling the lowest threshold is not evaluated, and undecided or
  unmeasurable counterparts leave only a pass standing. Counterparts are not
  filtered by axis yet. (#63)
- **Uncovered areas and vertical differences.** `PlanAreaService` gains
  `measure_uncovered_area`: an object's footprint outside the union of a
  cover's footprints grown by a stated length, refused by default.
  `AxiolidPlanAreaService` measures it exactly for planar meshes where the
  growth is zero or the grown corners lie outside the element, and otherwise
  brackets the grown disc between an inscribed and a circumscribed 16-gon and
  widens by the chord deviations. `VerticalExtent` gains `height_metres` and
  `uncovered_height`, the height of an extent outside a set of grown extents
  as sure bounds.
- **Stair and ramp geometry.** (Refs #85) A new `WalkingSurfaceService`
  (`WalkingSurfaceServiceHandle`) measures a straight stair flight's base,
  top and treads (elevation, nosing and back edge along the direction it
  climbs), a ramp's sloped runs, and the headroom above a walking surface to
  the obstacles a request names. Risers, goings, nosings, rises, run lengths
  and slopes are derived in the contract as intervals sure to hold the exact
  value. `AxiolidWalkingSurfaceService` measures exact, closed, outward
  meshes: treads are upward level faces, the walking direction comes from
  the treads' centres, runs are planar upward faces flatter than 45°;
  tessellations, winders and turning flights, flights in several pieces and
  warped runs are refused. The CLI registers it with `--geometry`. Two
  capabilities judge it: `stair-geometry` (riser, going, `2r + g`, nosing
  ranges, riser count, flight rise, riser and going uniformity, headroom)
  and `ramp-geometry` (`slope_limits` rows of maximum slope with optional
  maximum run length and rise, equal slopes, headroom). Winders, open
  risers, headroom under a flight, landing sizes, clear width, handrails and
  the slab connection remain open.
- **IDS translation of every facet a capability decides exactly.** (#50)
  The staging IDS importer (`staging/ids`) now translates entity predefined
  types (resolved as IDS resolves them: type object first, user-defined
  element, process and object types, `NOTDEFINED` deferring), attribute,
  classification, material and part-of facets in the applicability and as
  requirements, entity requirements for other classes, class patterns,
  prohibited properties and attributes without a value
  (`property-requirements` rows excluding `not-empty`, one per enumerated
  name), prohibited material, part-of and attribute facets
  (`selector-conformance` with the negated selector), classification
  requirements through the new `classification` capability (a system
  alone, patterns, optional and prohibited), material values against
  `axioval:material.Names`, `totalDigits` and
  `fractionDigits`, and specification cardinality (`object-count` per
  source, so a required specification reports a model without applicable
  objects and a prohibited one a model with any). What no capability
  decides exactly stays a reported gap: applicability property facets,
  property name patterns (openbimrs/ifc#78) and enumerations outside a
  prohibited facet, prohibited property values, material values
  restricted by several facets at once, applicability classifications
  without a value or given as patterns, part-of without a relation, through
  voids and fills, or to a type object, and requirements on a prohibited
  specification. The buildingSMART corpus runs without a mismatch (126
  exact passes, 42 sound passes, 80 caught fails). See the new "IDS
  import" page.
- **`classification` requirements.** The `classification` capability
  requires what a `classification` selector cannot state: `systems` and
  `codes` as literals, `system_patterns` and `code_patterns` as XML Schema
  patterns, a system alone, `optional` (holds for an object without any
  classification, must be met by one with any) and `prohibited`. It reads
  the classification service and decides as the selector does: one
  assignment meets the system and the code together, a code matches the
  assigned item or any ancestor, and an assignment without a stated system
  is not evaluated when it could decide the verdict.
- **Chained relationship steps.** A `path` step ending in `+`, such as
  `IfcRelAggregates:backward+`, is taken one or more times, in `related`
  selectors and every capability that takes a `path`.
- **Digit limits in `property-value`.** `total_digits` and `fraction_digits`
  bound a number's digits as XML Schema counts them; a decimal is counted on
  its shortest round-trip decimal. Text, booleans and dates are an invalid
  declaration. **Breaking:** definitions bound to `property-value` must
  declare the two new optional parameters.
- `axioval_rules::translate_xsd_pattern` exposes the XML Schema pattern
  translation behind `property-value` for `matches` selectors.

- **Exit separation.** The new capability `exit-separation` requires each
  selected space's exits, reached through `exit_path` (such as
  `axioval:derived.adjacent-space:backward`) and filtered by
  `exit_selector`, to lie at least `fraction` (one half by default) of the
  space's longest plan diagonal apart, or `flagged_fraction` when the boolean
  `flag`, read on the space or through `flag_path` (its storey, its
  building), is true: a third when sprinklered. `separation` measures between
  closest points (the proximity service's `horizontal` distance), `centres`
  or `farthest` points; `pairs` `any` (the default) needs one pair far
  enough apart, `all` every pair; `minimum_exits` makes too few exits a
  finding. Lengths are intervals: a straddling pair is not evaluated, an
  unknown flag widens the requirement to both fractions, and an exit the
  selector cannot decide leaves a verdict it could change not evaluated.
  (#81)
- **Plan spans.** A new `PlanSpanService` (`PlanSpanServiceHandle`) measures
  an object's longest plan diagonal and the centre-to-centre and
  farthest-point distances between two footprints as `PlanLength`
  intervals. `AxiolidPlanSpanService` measures them from convex-hull vertices
  and the overlay centroid of the plan-area footprints, exactly for planar
  meshes and within a derived bound for tessellated ones; the CLI registers
  it with `--geometry`.
- **Model quality checks.** (#74) Three capabilities, mapped per sub-check
  in the capability docs' "Model quality" section:
  - `body-extent` measures each object's body along one of its own
    placement axes (`axis` `right`, `forward` or `up`) and compares it with a
    stated length (`target_property`, within a `tolerance`) or a
    `minimum`/`maximum`. With `forward` and the material set's
    `TotalThickness` it checks a wall's layer thickness against its body.
    The extent is the whole body's depth along the axis, so it is the
    thickness only of a straight wall; intervals straddling the target are
    not evaluated, an absent target is a finding.
  - `triangle-count` limits the triangles of each object's mesh. The count
    is of the mesh the host produced, not a source fact; a tessellation of
    curved faces is counted with approximate evidence and its finding says
    the count depends on the tessellation.
  - `same-container` requires an object to lie in the same nearest
    containers as every counterpart a path reaches from it: a door or window
    on another storey than its host wall. Undecided containers or
    counterparts are not evaluated.

  The vertical-extent seam gains `DirectionalExtent`
  (`measure_directional_extent`, refused by default), which the Axiolid
  service answers exactly along coordinate axes and as a rounding-widened
  interval along any other direction. A new `TriangleCountService`
  (`TriangleCountServiceHandle`) is implemented by
  `AxiolidTriangleCountService` and registered by the CLI with
  `--geometry`. Space-boundary coverage stays open: no service measures the
  boundaries' connection geometry. Door swing direction waits on door
  leaves (openbimrs/ifc#148).
- **Model comparison on the command line, with placement, geometry and
  coordinate-system facets.** `axioval compare --base A.ifc --revised B.ifc`
  compares two revisions of one model, matched by `GlobalId`, on kind,
  classifications, relationships, each `--property SET.NAME`, placement and
  coordinate system, and with `--geometry` each object's measured bounds.
  Lengths and angles are judged against `--length-tolerance` (default
  0.005 m) and `--angle-tolerance` (default 0.01°); a tessellated difference
  straddling the tolerance is undetermined, never rounded. The result has
  the shape of a check's, so `--report`, `--summary`, `--bcf` and
  `axioval report` work unchanged, plus a `comparison` field listing every
  added, removed, changed and incomplete identity with its differences per
  facet, the counts, unidentified and ambiguous objects, and the coordinate
  systems. Exit status as for `check`: 0 identical, 3 differences, 4
  incomplete. Two files with one name become the sources `name@base` and
  `name@revised`. In `axioval-rules`, `ComparisonRequest` gains
  `with_placement`, `with_geometry` and `with_coordinate_systems`, each
  with a `ComparisonTolerance`: placement compares object frames (origin
  distance, axis rotation), geometry compares bounds widened by both chord
  deviations, and coordinate systems compare each pair of sources (the only
  one per side, else one per declared discipline). A comparison is a host
  entry point, not a registered capability, since it needs two sessions.
  A certified mesh difference (two-sided Hausdorff distance) waits on
  axiolid/kernel#148; until then geometry compares bounds only.
  **Breaking:** `ObjectChange::Matched` gains `undetermined`, `Unresolved`
  names its `Facet` and `subject`, `Difference` gains `Measured` and
  `Stated`, `ComparisonError` gains `InvalidTolerance`, and
  `ModelComparison::report` gives each entry a rule id per facet
  (`RULE.added`, `RULE.removed`, `RULE.property`, `RULE.placement`, ...,
  `RULE.identity`) and one finding per changed facet. (#73)
- **Source coordinate systems.** A new `CoordinateSystemService`
  (`CoordinateSystemServiceHandle`) states per source its world frame
  (`CoordinateFrame`, in metres), true north and map conversion
  (`MapConversion`: target system, offset, rotation, scale, and the map unit
  when known exactly), each `None` when unstated. The IFC session registers
  it from the model context's `WorldCoordinateSystem` and `TrueNorth` and an
  IFC4 `IfcMapConversion`; ambiguous statements are refused. Federated
  sessions route it by source.
- **Bodiless is not unmeasured in proximity.** `ProximityError::NoBody`
  reports an object declared to occupy no material; Axiolid proximity
  returns it for host-declared bodiless objects instead of `Unavailable`.
  Clash and distance treat it as before. **Breaking:** `ProximityError`
  gains a variant.

- **Sill heights in `keyed-limit`.** The new `quantity` `sill-height`
  limits each object's bottom elevation above the floor of every object the
  new parameter `floor_path` reaches from it, through the vertical-extent
  service: with `floor_path` and `key_1_path` set to
  `axioval:derived.adjacent-space`, one table bounds window sills per space
  type. Each reached floor is judged on its own, so a window between spaces
  with different floor elevations is found when it is too high above either;
  the finding names and relates that space. Sill heights are intervals that
  always hold the exact difference; one straddling a bound, an unmeasurable
  floor (unless another floor fails) or window, and a path reaching nothing
  are not evaluated. Windows at corridor ends are not decided yet: that needs
  a corridor axis no service provides. **Breaking:** definitions bound to
  `keyed-limit` must declare the new optional parameter `floor_path`. (#86)
- **Manual checks on an empty selection.** `manual-issue` raises its check
  once for the project when the selection decidedly picks nothing, instead
  of raising nothing.
- **Object frames.** A new `ObjectFrameService` (`ObjectFrameServiceHandle`)
  supplies an object's placement frame as a `MetricFrame` grounded on the
  object, in canonical metres with right-handed right, forward and up axes,
  and an `ObjectFront` that is `Stated` only where the source states one. The
  handle refuses uncovered sources and frames of another object; evidence
  must be exact and reviewable. The IFC session registers it without
  geometry: frames compose the `IfcLocalPlacement` chain through
  `ifc-geometry`'s placement resolver and convert the origin through the
  exact project length unit. IFC states no front, so every IFC frame reports
  `NotStated`; unplaced objects are `NotPlaced`, and `IfcGridPlacement` and
  unresolvable length units are refused. Door leaves are still to come. (#36)
- **Several models in one check, with a discipline per source.**
  `axioval check` takes `--model` repeatedly; each file is one source of one
  session, under source-qualified identities, and `--model PATH:DISCIPLINE`
  declares the discipline it plays (`arch.ifc:architecture`). With
  `--geometry` every model is meshed into one geometry set bound to all
  snapshots, so a clash between two files is an ordinary pair. Two models
  with one file name are refused, and an invalid discipline is a usage
  error. Summaries over several documents name objects `arch.ifc/#42`, and
  `report --object` now accepts that form. `EvidenceSession::federate`
  combines sessions over disjoint sources and routes each semantic service
  (properties, relationships, type hierarchy, classifications, integrity,
  object frames) to the member owning the request's source, refusing an
  uncovered source
  and a member holding a service it cannot route (`UnfederableService`).
  `EvidenceSession::with_discipline` declares a source's `Discipline` (a
  lowercase token, new in `axioval-ir`), kept beside the snapshot rather
  than in its identity; the runtime installs the declarations per run as
  `SourceDisciplines`. The new `discipline` selector
  (`{"kind": "discipline", "value": "structure"}`) selects every object of
  the sources playing that discipline; an object whose source declares none
  is not evaluated, once per rule and source, never a non-match. Axiolid
  contact, facade-area, vertical-extent, shelf-length, clear-height and
  derived-relationship evidence now cites the measured object's source.
  **Breaking:** `Selector` and `IrError` gain the `Discipline` and
  `InvalidDiscipline` variants, `EvidenceSessionError` gains `UnknownSource`,
  `DuplicateDiscipline` and `UnfederableService`;
  `TypeHierarchyServiceHandle` is no longer a tuple struct;
  `AxiolidContactService::new`, `AxiolidDerivedRelationshipService::new`,
  `AxiolidFacadeAreaService::new`, `AxiolidLinearQuantityService::new` and
  `AxiolidVerticalExtentService::new` no longer take a `SourceId`; the CLI's
  `--model` value is parsed as `PATH[:DISCIPLINE]`. The MCS package schema
  needs the matching `discipline` selector. (#28)

- **Derived light-opening area in `area-ratio`.** With
  `numerator_derivation` `light-area`, each numerator member's area is its
  light-transmitting area from the first step that produces one: the area
  `numerator_property` states, else the most specific `light_area_table` row
  keyed on a `type` name pattern (`light_type`, optionally via
  `light_type_path`) and the member's `overall_width` × `overall_height`
  (within `light_size_tolerance`), else width × height less the frame
  allowance 2·(W+H)·`frame_width`. A step is skipped only when its input is
  exactly absent, never on a wrong-typed value, an unknown type name or tied
  rows; a member no step gives an area leaves its anchor not evaluated. Each
  area carries an `axioval:derived.light-area:<member>:step=<step>` evidence
  entry and findings count the areas per step. A stated light area larger
  than the member's overall area is a finding against the member (its anchor
  is not evaluated), and `empty_numerator_finding` reports an anchor that
  reaches no numerator object, such as a space with no window, instead of a
  ratio of 0. `measure: facade` with `light-area` is an invalid
  declaration. **Breaking:** definitions bound to `area-ratio` must declare
  the new optional parameters `numerator_derivation`,
  `empty_numerator_finding`, `overall_width`, `overall_height`,
  `light_area_table`, `light_type`, `light_type_path`,
  `light_size_tolerance` and `frame_width`. (#54)
- **Envelope bounding spaces come from the rule.** `external-wall-validation`
  takes `derivations`, a list of `all-spaces` and `gross-area-groups`, and
  runs each on its own in one rule; every finding and not-evaluated outcome
  names its derivation. `all-spaces` is bounded by the objects
  `bounding_selector` selects, `gross-area-groups` by the members of the
  groups `gross_area_group_selector` selects, reached along
  `gross_area_group_path` (with IFC, `IfcRelAssignsToGroup:forward`). The
  resolved set travels in the `EnvelopeMembershipRequest` and the Axiolid
  adapter derives around exactly those objects. A derivation without its
  bounding input is an invalid declaration; an undecided selection, an empty
  one, groups with no member or a refused relationship answer leave that
  derivation not evaluated while the other still runs. A bounding object
  without a mesh (bodiless, unmeasured or undescribed) makes the derivation
  unavailable instead of being skipped, and a bounding object's own
  declaration no longer takes part in the comparison. The CLI registers the
  envelope service with `--geometry` alone. **Breaking:** the
  `envelope_derivation` parameter is replaced by `derivations`, and
  definitions must declare the three new optional parameters;
  `EnvelopeMembershipRequest::new` takes the bounding objects, the request is
  no longer `Copy` and `EnvelopeMembershipEvidence::request` returns a
  reference; `AxiolidEnvelopeMembershipService::with_space` and
  `with_gross_area_space` are removed; the CLI's `--envelope-zone` is
  removed (a usage error, status 2), since a rule states the same zone with
  `gross_area_group_selector` and `gross_area_group_path`.
- **Distance modes, projections and scoping.** `distance` takes a `mode`:
  `nearest` (the default, as before), `none_closer_than` (no counterpart
  closer than `minimum_metres`) or `at_least` (at least `count`
  counterparts within `maximum_metres`, and no nearer than
  `minimum_metres` when declared, so N within a range). A `projection`
  measures the distance in space (`minimum_3d`, the default), in plan
  between footprints (`horizontal`), between the vertical extents of bodies
  above one another (`vertical`, related when their footprints overlap or,
  with `footprint_offset_metres`, come closer than the offset), or as
  overlapping footprints (`plan_overlap`). The traversal parameters
  (`relationship` or `path`, as elsewhere) scope counterparts to those
  sharing a container with the subject, declared or derived
  (`axioval:derived.contained-in-space`). Every distance is judged as an
  interval: undecided counterparts (a straddling interval, an unmeasured
  distance or extent, an undecided container) count as unknown, and a
  verdict is given only when they cannot change it. `ProximityRequest`
  carries a `ProximityProjection` (`ProximityRequest::projected`),
  `ProximityService::measure_distance` returns a
  `ProjectedDistanceEvidence` interval (exact evidence is a point;
  infinite bounds say the bodies are unrelated in the projection), and
  `projected_candidate_pairs` keeps the broad phase complete in each
  projection. The Axiolid adapter measures horizontal distance exactly over
  the projected triangles, non-convex footprints and edge-on sheets
  included, and widens every projection on tessellated geometry by the
  chord deviation; it asserts a tessellated plan overlap only from a
  witness point deeper than the deviations, and leaves it open otherwise.
  Door-swing footprints as sources wait on object frames (#36).
  **Breaking:** definitions bound to `distance` must declare the new
  optional parameters (`mode`, `count`, `projection`,
  `footprint_offset_metres` and the traversal parameters); `distance`
  judges tessellated measurements by their interval, so one straddling a
  bound is now not evaluated rather than decided on the mesh value;
  `ProximityError` has the new variant `UnsupportedProjection`,
  `ProximityRequest` a projection field, and `ProximityEvidence::try_new`
  refuses a request in any projection but `minimum_3d`.
- **Date and date-time values.** `PropertyValue::Date` is a calendar day
  (`{"type": "date", "value": "2026-09-27"}`) and `PropertyValue::DateTime`
  an instant with the UTC offset it was stated in
  (`{"type": "dateTime", "value": "2026-09-27T10:00:00+02:00"}`), both
  validated ISO 8601 (`axioval_ir::temporal`, no new dependency). A
  date-time without an offset is not representable. Packages state `date`
  and `dateTime` literals (`ParameterValue`, `ParameterKind`,
  `PropertyValueKind` and `ParameterType` variants); one that is no real
  day, or a date-time without an offset, is refused when the package is
  read. Dates compare by day and date-times as instants whatever their
  offsets; a date-time compares with a date only when the rule states
  `precision` `day`, which reads it as the calendar day it states in its own
  offset. `property-predicate` takes `date` and `date_time` targets and
  `precision`, `property-comparison` `target_date`, `target_date_time` and
  `precision`, `property-value` casts literals to dates and takes
  `precision`, and property selectors take `date` and `dateTime` values with
  an optional `precision: day` (lists under a `quantifier` too); `between`
  ranges and table columns do not take dates yet. Without day precision a
  date-time against a date is not evaluated, never guessed. `unique-value` and
  `consistent-value` treat one instant in two offsets as one value. The IFC
  adapter reads `IfcDate` as a date, `IfcDateTime` with an offset and
  `IfcTimeStamp` (UTC) as date-times, in property sets and attributes; an
  `IfcDateTime` without an offset is refused as incomplete, and text that is
  not the type's ISO 8601 form is an invalid value. **Breaking:**
  `PropertyValue`, `ParameterValue`, `ParameterKind`, `PropertyValueKind`
  and `ParameterType` have new variants; `Selector::Property` has the new
  field `precision` (omitted when unset, so existing packages read and write
  unchanged); definitions bound to `property-predicate`,
  `property-comparison` and `property-value` must declare the new optional
  parameters; IFC date and time properties, previously text or integers,
  are now dates, so a text or integer rule over them is not evaluated or
  fails as a type mismatch; `PropertyResolutionError::InvalidValue` now
  reads "property value is invalid for its type".
- **Property requirement tables.** The new capability
  `property-requirements` checks each selected object against every row of
  a `requirements` table that applies to it (`applies_to`, a selector such
  as one exact class or a class with its subtypes). A row names a property
  by `property_set` and `property`, marks it `required`, `optional` or
  `forbidden`, and may constrain its value with `value_like` (a wildcard
  pattern), `one_of` (`|`-separated values) and a `minimum`/`maximum` range
  in `unit`, optionally divided `per` the object's measured plan area or
  its stated area (`area_property`) or volume (`volume_property`). Each
  failing row is a finding whose message names its result: missing
  property, missing value, forbidden property present, forbidden value or
  wrong value. Property set and property names are resolved exactly: the
  property service cannot list an object's properties, so a row with a
  wildcard name or a set without a property is reported not evaluated for
  the rule while the other rows are checked.
- **Filtered requirement templates in `property-requirements`.** A row may
  now carry a `state` instead of a `requirement`: its statement must hold
  (`include`), must not hold (`exclude`) or is skipped (`ignore`, also on a
  `requirement` row, which then is neither checked nor refused). The
  statement is a `presence` (`defined`, `undefined`, `empty`, `not-empty`)
  or value conditions, which gain `one_of_like` (`|`-separated wildcard
  patterns), `contains` (a substring of text, an element of a list) and
  `decimals` (round a ranged value in the row's unit before bounding it).
  The rule's selector is the template's element filter and `applies_to` its
  class. With the new `group_by_value`, findings of one row, result and
  value found are one finding naming the count and relating the objects;
  with the new `category_property`, findings start with the object's
  category in brackets, as in `property-comparison`, and groups split by it.
  Rows without the new columns behave as before. **Breaking:** the
  `requirements` table has the new optional columns `state`, `presence`,
  `one_of_like`, `contains` and `decimals`, and `requirement` is now
  optional; the capability has the new optional parameters `group_by_value`
  and `category_property`. A definition bound to `property-requirements`
  must declare them.
- **Keyed limit tables.** The new capability `keyed-limit` checks a
  quantity of each selected object against the single applicable row of a
  `limits` table: a fire compartment's area limit by its building's fire
  class, its use class, and whether its storey is sprinklered. Up to four
  keys `key_1` … `key_4` are property references, each read from the
  object or, with `key_<n>_path`, from the objects a relationship path
  reaches from it; rows key them with text patterns, and the most specific
  matching row applies. `quantity` is `plan-area` (the measured footprint,
  three-valued as in `plan-area`) or `property` (`quantity_property`, in SI
  units), bounded by the row's `minimum` and `maximum`. No matching row is a
  "no limit defined" finding; a row without bounds sets no limit; a key
  that is missing or disagrees across reached objects, when a row testing
  it could apply, and rows tied for most specific are not evaluated.

- **Doors, windows and openings connect the spaces their wall calls for.**
  The new capability `opening-spaces` requires each selected element to
  relate to two spaces, one on each side, when its host wall is internal,
  and to one space with the other side outside when it is external. The host
  is reached through `host_path` (fills and voids) among `host_selector`
  objects, and its exposure is the boolean `external_property` (such as
  `IsExternal`) resolved through the property service; an undeclared,
  null or non-boolean value leaves the element not evaluated. The spaces are
  reached through `space_path`, a stated relationship such as
  `IfcRelSpaceBoundary` or the derived `axioval:derived.adjacent-space`,
  whose recorded sides must be opposite: two spaces on the same face are a
  finding. A source in which no host wall is declared external is reported
  against the source. The engine exports `AdjacentSide` and
  `adjacent_side`, which read the side an adjacency evidence locator
  records, and documents that locator form as the provider contract.
- **Storey metrics.** `level-spacing` measures the highest level from
  geometry with `content_path` (and optionally `content_selector`): the
  highest top of the contents the path reaches, through the vertical-extent
  service, less the level's elevation, judged as an interval. With
  `space_selector`, `space_path` and `space_tolerance`, each level's spaces
  must be as high as the level. A new facade-area service
  (`FacadeAreaService`, `FacadeArea`, `FacadeAreaServiceHandle`) measures an
  object's outward-facing surface, with an Axiolid implementation
  (`AxiolidFacadeAreaService`) that the CLI registers with every `IfcSpace` as
  the interior; `area-ratio` and `plan-area` take `measure: facade` to judge
  facade areas instead of footprints, which gives the facade area per storey
  and the window-to-wall ratio per storey and per building. Net-to-gross and
  empty-area ratios, storeys without elements and compartment-to-group areas
  are compositions of existing capabilities, documented under "Storey
  metrics". A tabular report beside the findings is not part of this change.
  **Breaking:** the `level-spacing`, `area-ratio` and `plan-area` signatures
  gain optional parameters, so definitions bound to them must declare them.

- **Selecting objects by related objects.** The new selector kind
  `related` follows a relationship `path` from each candidate (steps
  `Relationship` or `Relationship:direction`, as in the `path` parameter)
  and tests the reached objects against a nested `selector` under a
  `quantifier`: `any` (the default, omitted when serialized), `all` (at
  least one reached, and every one matches) or `none`. Fire-wall doors are
  doors whose wall, reached through `IfcRelFillsElement` then
  `IfcRelVoidsElement` backwards, states `Compartmentation` true. A refused
  relationship answer or a reached object the nested selector cannot decide
  leaves the candidate not evaluated unless the others settle the verdict.
  **Breaking:** `Selector` has the new variant `Related`, beside the new
  enum `RelatedQuantifier`; existing packages serialize unchanged.
- **Table allocation.** The new capability `table-allocation` assigns each
  selected object to exactly one row of a `rows` table, by the first or the
  most specific matching row (`mode`), and checks each row per anchor
  (`anchor_selector` and the traversal parameters, such as per storey), per
  source or across the project: exactly `count` objects, and a summed plan
  area within `area` ± `area_tolerance` square metres, measured or stated
  by `area_property`. Rows key on text patterns over up to three properties
  the rule declares as `key_1` to `key_3`. Objects no row matches and rows
  that matched nothing are findings; ties, undecided keys and straddling
  areas are not evaluated.
- **Group composition.** The new capability `group-composition` requires
  each selected group to hold the members a `requirements` table lists:
  entries keyed by text patterns over up to three member properties
  (`key_1` to `key_3`, as in `table-allocation`), each taking `count`
  members. Members are reached through the (required) traversal parameters
  and restricted by `member_selector`. A member may fit several entries but
  fills one place: members are allocated by a maximum bipartite matching,
  not in declared order. Per group, entries every maximum allocation leaves
  short are findings, jointly when competing entries could each be the short
  one; members beyond the places they fit, and members fitting no entry, are
  surplus findings. With `group_key`, rows with a `group` pattern apply only
  to matching groups, and a group no such row matches is a finding. With
  `ungrouped_selector`, objects no group reaches are findings. An undecided
  membership, member key or group key leaves the group not evaluated.
- **Every presentation layer of an object, and models without layers.**
  `axioval:presentation.Layer` now lists all distinct layers of an object,
  sorted by name, as the new `PropertyValue::List` (scalar elements only;
  the resolver rejects a null or nested element). Property selectors take a
  `quantifier`: `any` or `all` elements must satisfy the operator, a scalar
  counts as a list of one, and `all` never holds for an empty list. "Every
  layer is agreed" is `oneOf` with `quantifier: all`, "at least one layer is
  agreed" the same with `any`. A source that records a kind of fact for no
  object answers `PropertyResolutionError::NotRecorded`, reported as the new
  `NotEvaluatedReason::NotRecorded` once per rule and source like an unbound
  concept: the IFC adapter answers so for a model without any
  `IfcPresentationLayerAssignment`, so a layer rule over it is not
  applicable rather than a pass or a "no value" finding per object.
  **Breaking:** an object on several layers is no longer a conflict; its
  layer is a list, which a selector without `quantifier` leaves not
  evaluated, so existing layer rules must add one. `Selector::Property` has
  the new field `quantifier` (omitted from serialized packages when unset),
  and `PropertyValue`, `PropertyResolutionError` and `NotEvaluatedReason`
  each have a new variant. `property-value` does not evaluate a list.
- **Plan area ranges.** The new capability `plan-area` requires each
  selected object's measured footprint to lie within `minimum` and
  `maximum` square metres (a space area range, a fire compartment's area
  limit), or, with `member_selector`, the summed footprints of the members
  each anchor reaches through the declared traversal (the space area of each
  storey). Tessellated areas are intervals, and one straddling a bound is not
  evaluated; an object without a body, or an anchor with such a member, is
  not evaluated. Undecided members can only add area, so only an excess
  over the maximum stands.
- **Table-valued rule parameters.** A `table` parameter declares named
  `columns`, each with a kind (`string`, `textPattern`, `number`,
  `quantity`, `integer`, `boolean`, `selector` or `reference`) and whether
  it is required; its value is a list of rows mapping column IDs to cells of
  those kinds. Capabilities declare the columns with
  `ParameterType::Table(&[TableColumn])`, and the binder requires the
  definition to declare the same columns and every row to fit them: an
  unknown column, a cell of another kind, a missing required cell or a
  malformed text pattern fails compilation with
  `EngineError::InvalidTableRow`. `axioval-rules` gains a shared row
  matcher (first match, most specific match, all matches) that fails closed
  on undecided rows and reports ties. **Breaking:** `ParameterKind`,
  `ParameterValue`, `ParameterType` and `EngineError` have new variants, and
  `ParameterDefinition` has a `columns` field; it is omitted when empty, so
  existing packages read and write unchanged.
- **Relationships derived from geometry.** Checks that relate components to
  the space they stand in, doors and openings to the spaces they connect, or
  rooms to a larger group space no longer need the model to state those
  relationships. `DerivedRelationshipServiceHandle` answers the same
  relationship-selection requests for three identities,
  `axioval:derived.contained-in-space`, `axioval:derived.adjacent-space` and
  `axioval:derived.overlapping-group-space`, with their tolerances as
  `;key=value` parameters and the derivation named in every evidence locator.
  `EvidenceSession::with_derived_relationships` routes those identities to it
  and every other one to the semantic service, so every capability taking a
  `relationship` or `path` (`related-count`, `property-comparison`'s
  `same_space`, and the rest) uses them unchanged.
  `AxiolidDerivedRelationshipService` derives them: containment by winding
  number with a nearest-space fallback, per-side adjacency by a probe swept
  from each face of the opening (an external door relates to one space and
  records the outside side), and footprint-overlap grouping. Unmeasured or
  bodiless spaces, points on a boundary, ties and tessellated geometry near
  the decision refuse. `axioval check --geometry` declares every `IfcSpace`,
  `IfcDoor`, `IfcWindow` and `IfcOpeningElement`, meshing opening voids for
  the derivation alone.
- **Property comparison along paths, within spaces and buildings.**
  `property-comparison` takes a relationship `path` in `related` mode, and
  new `same_space` and `same_building` modes compare with the objects that
  share a nearest `container_selector` object, climbed to through the
  relationship service along the declared steps. New operators, named as in
  property selectors: `like` (whole-value wildcards `*` and `?`, `\`
  escapes), `matches` (a regular expression anchored to the whole value),
  `contains` over a text list, `is_defined` and `is_undefined`, and
  `between` for an inclusive range, which gives `count` and `sum` a minimum
  and maximum in one rule. `case_sensitive` relaxes text comparison, and
  `category_property` prefixes each finding with a property value of the
  checked object. The geometric same-space variant is not included. Invalid
  declarations now say what is wrong. **Breaking:** a definition bound to
  `property-comparison` must declare the new optional parameters `path`,
  `container_selector`, `case_sensitive`, `minimum_number`,
  `maximum_number`, `minimum_quantity`, `maximum_quantity` and
  `category_property`.
- **A zone's footprint is the union of its members.** A bodiless group, such
  as an `IfcZone` modelling a fire compartment, measured a zero plan
  footprint, so `plan-coverage` and area limits against it could never pass.
  `AxiolidGeometry::with_group` declares a group's members and
  `with_undecided_group` a membership the host could not decide;
  `AxiolidPlanAreaService` then measures the group as the union of its
  members' footprints, nested groups included. A member without a body, an
  unmeasured or undescribed member, an empty or self-containing group and an
  undecided membership make the footprint unavailable, never zero; a
  tessellated member makes it approximate. `axioval check --geometry` reads
  every `IfcGroup`'s members from `IfcRelAssignsToGroup` and declares them.
- **Materials.** The reserved `axioval:material` set (`MATERIAL_SET`) names
  the material an object is made of: its `Kind`, `Name` and `Category`, a
  layer set's `TotalThickness`, the member `Count`, and numbered members
  such as `Layer1.Material` and `Layer1.Thickness`, and `Names`, a list of
  every name and category the material, its members and their materials go
  by (`MATERIAL_NAMES`), which a selector with `quantifier: any` matches
  without enumerating members. Every property capability and selector
  reads them. The IFC adapter answers them from
  `IfcRelAssociatesMaterial` through `ifc-material`, on the object or
  else its type object: single materials, layer sets (directly or through
  a usage), constituent sets, profile sets and material lists, thicknesses
  in metres with exact provenance; a unit the file does not resolve refuses
  that measure alone. An object without material is an exact absence; two
  assignments conflict.
- **Property selectors on par with `property-predicate`.** Selectors take
  the operators `like` (wildcards `*` and `?`, `\` escapes), `contains`,
  `oneOf` and `noneOf` (a string list), and the options `caseSensitive`
  (default `true`) and `trim` (default `false`) for text comparisons.
  Quantities compare in SI with a quantity of the same dimension, so
  `2400 mm` selects a length of `2.4 m`. `Selector::property` builds a
  selector with the default options. **Breaking:** `Selector::Property`
  has the two new fields; they are omitted from serialized packages when
  default, so existing packages read and write unchanged. `matches` now
  matches the whole value, as in `property-predicate`: `EI\d+` no longer
  selects `EI30-T1` (write `EI\d+.*`). A value of another type than the
  selector compares (text against a number, a quantity against a unit-less
  number or another dimension) makes the object not evaluated instead of
  silently dropping it from the selection, `notEquals` included. A value
  that does not fit its operator is an invalid declaration.
- **Findings about a source or the whole project.** A finding or
  not-evaluated outcome now has a `Scope`: one object, one source, or the
  project. "The model has no building" is a finding against the source
  instead of nothing, which read as a pass. Scoped findings carry exact
  evidence and related objects like object findings; the runtime orders
  project, then sources, then objects. `CapabilityEvaluation` gains
  `push_source_not_evaluated`, and an unbound concept, already reported once
  per source, is now scoped to that source. **Breaking:** `Finding::object_id`
  and `NotEvaluated::object_id` are replaced by `scope`, with `object_id()`
  accessors; `Finding::new` and `with_evidence` build one. The serialized
  form of object findings and rule-level outcomes is unchanged, but a report
  with scoped entries (a finding without `object_id`, or with `source`) needs
  a reader of this version.
- **Existence and cardinality checks.** `object-count` requires the rule's
  selection to hold between `minimum` and `maximum` objects (at least one
  by default) per source, or in the project with `across_sources`, and
  reports an empty selection as "no object matches the selection" against
  that source or the project.
- **Model-level BCF topics and CLI entries.** A source or project finding
  becomes a BCF topic without a viewpoint or component, whose GUID does not
  depend on the source's file name; object and rule-level topics keep their
  GUIDs. `axioval report` lists such an entry with `scope` in place of
  `object`, and `--object` accepts a source document name.
- **Relative counts by group, for small counts and at table edges.**
  `relative-count` takes `group_property` to count per property value (a
  location code, say) instead of per anchor, within one source unless
  `across_sources`; a group with required objects and no provided object is
  reported as present only in the required set. In ratio mode,
  `small_required_below` and `small_provided` state the requirement for
  small nonzero required counts explicitly. Below a table's first row the
  anchor or group is now skipped; it was extrapolated from zero with the
  increments.
- **Numeric tolerance and rounding.** `unique-value`, `property-comparison`
  and `property-predicate` take optional `tolerance` (absolute),
  `relative_tolerance` (a fraction of the larger magnitude) or `decimals`
  (round half away from zero, as the value is displayed) for numbers and
  quantities, quantities in SI units. Within the tolerance two values are
  equal, boundary included, and only beyond it greater or less. Rounding
  groups `unique-value` keys into classes; a tolerance is not transitive, so
  `unique-value` judges it pair by pair and each finding names exactly the
  objects within the tolerance of its own value. Findings state the
  tolerance used. **Breaking:** a definition bound to one of these
  capabilities must declare the three new optional parameters.
- **Slab stack spacing.** `slab-stack-spacing` pairs slabs whose footprints
  overlap by at least a declared share of the smaller one, orders each stack
  by top elevation, and checks consecutive top-to-top, bottom-to-bottom and
  top-to-underside distances against optional bands, optionally requiring
  them equal within a tolerance. Elevations come from the new source-neutral
  `VerticalExtentService` (bottom and top as intervals with evidence),
  implemented by `AxiolidVerticalExtentService` and registered by
  `axioval check --geometry`. A tessellated slab's elevations are never
  exact; a distance, overlap or order its intervals leave open is not
  evaluated.
- **Numbering consistency.** `numbering-consistency` reads a number from
  each value through a pattern with one captured group and requires the
  numbers of one scope (a source, or a storey reached through a relationship)
  to share a leading prefix and, optionally, to leave no gaps. A value the
  pattern does not number is not evaluated, never passed.
- **Slab-contact scope.** `slab-contact` takes an optional `counterparts`
  selector, and `ContactRequest` now carries the resolved candidates
  (`ContactRequest::new` takes them; a breaking change). The Axiolid adapter
  measures only those and refuses only when one of them is unmeasured or
  undescribed, not when any object anywhere is. Evidence naming an object
  outside the candidates is refused (`ContactError::UnrequestedCandidate`).
  `skip_top_storey` and `skip_bottom_storey` leave out subjects on the
  highest or lowest `storey_selector` object, ordered by the `Elevation`
  attribute; an unknown elevation or storey assignment is not evaluated.

- **Unbound concepts are reported once.** A package concept the source's
  declared vocabulary cannot express is now `NotEvaluatedReason::UnboundConcept`
  (it was `InvalidDeclaration`) and is reported once per rule, source and
  cause, with the number of affected objects and a few examples, instead of
  once per object. A 2,040-object IFC2X3 model checked against an IFC4-only
  package now yields one outcome and one BCF topic, not 2,040.
- **Geometry for `axioval check`.** `--geometry` meshes the model's net
  bodies (openings subtracted) with `ifc-geometry` and registers the Axiolid
  contact, free-space, space and proximity services, so clash, distance,
  contact, space and free-space rules run on real IFC files. Each body is
  exact (planar faces), tessellated (within 1 mm), without body, or
  unmeasured. Unmeasured bodies are listed in the result's new `geometry`
  field and make the measurements they could affect not evaluated. On a real
  6 MiB model, 951 bodies mesh exactly, 20 as tessellations and none fail.
- **Host-built services.** `EvidenceSession::with_host_service` registers a
  service the host built from the session's own source, bound to the
  snapshots the host names and checked like any other binding.
- **Bodiless and unmeasured objects.** `AxiolidGeometry::with_no_body` and
  `with_unmeasured` let a host say that an object occupies no volume, or that
  its body exists but could not be meshed. Free-space checks skip bodiless
  candidates instead of refusing them. Contact and space measurements refuse
  while an unmeasured object could change them, where they previously
  measured as if it were not there.
- **Bounded views of a check result.** `axioval check --summary` prints one
  line per rule, not-evaluated reason and integrity code, with counts, the
  most frequent message, example objects and the next command to run.
  `axioval report <result.json>` reads a saved result back as that summary,
  or with `--rule`, `--code`, `--object` or `--section` as a paged listing.
  Results now carry an `objects` index (kind and GlobalId of every object the
  report names). On a real model the summary is 712 bytes against 271 KB of
  JSON, so an agent can read the shape first and fetch entries on demand.
- **Declared property types.** `Property::data_type` carries the value's type
  as the source declares it, and the IFC session reports it (`IFCLABEL`,
  `IFCBOOLEAN`, ...). Unreported is `None` and serializes as before. This is a
  breaking change for code that builds `Property` with a struct literal.
- **`axioval:capability.property-data-type`.** A required, non-empty
  property whose declared type equals `data_type`. Another type is a finding;
  an unreported type is not evaluated. Measure-typed IFC values
  (`IFCLENGTHMEASURE`, ...) stay not evaluated while the adapter refuses them
  pending unit handling.
- **`axioval:capability.property-value`.** Values, XML Schema patterns,
  numeric bounds and lengths, written as lexical strings and cast to the
  resolved value's kind; decimals compare with the IDS tolerance, bounds
  exactly. An `optional` rule passes absent and `null` properties. Anything
  that cannot be applied to a value is not evaluated.
- **More IFC property types.** The IFC session carries every value whose
  defined type is `STRING`-, `INTEGER`- or `NUMBER`-based (`IfcDate`,
  `IfcDuration`, `IfcTimeStamp`, `IfcCountMeasure`, ...) with its declared type,
  instead of refusing it. Unit-bearing real measures are still refused.
- **`axioval check`.** Runs a ruleset over an IFC2X3 or IFC4 model and writes
  the report and the model's integrity issues as JSON, and optionally a BCF
  2.1 archive (`--bcf`). Exit status separates a clean pass (0), findings (3)
  and an incomplete check (4), so a check that could not evaluate something
  never exits 0. `SOURCE_DATE_EPOCH` makes BCF output reproducible.
- **Clash and distance checks.** New capabilities
  `axioval:capability.clash` (hard clashes beyond a penetration tolerance,
  containment, optional clearance) and `axioval:capability.distance` (the
  nearest counterpart within a minimum and/or maximum). They are built on a new
  engine contract, `ProximityService` / `ProximityServiceHandle`, and a
  complete sweep-and-prune broad phase, `candidate_pairs`. A pair the broad
  phase drops is proven farther apart than the margin, tessellation deviation
  included. `AxiolidProximityService` measures separation with
  `closest_points_on_triangles`, plan overlap with `axiolid-overlay`, and
  penetration by testing sampled points against winding numbers. A pair with
  one closed solid is measured, including a sheet crossing a wall; only two
  open surfaces report no penetration. Curved parts
  registered with `AxiolidGeometry::with_tessellated_mesh` produce approximate
  evidence, which is never marked exact.
- **Model comparison.** `compare_sessions` diffs two evidence sessions matched
  by an external identity scheme, such as IFC GlobalIds. It covers kind,
  classifications, carried and requested properties, and relationships named
  by target identity. Unidentified objects, ambiguous identities and facets
  that cannot be read are reported, never dropped. `ModelComparison::report`
  projects the result into a `Report` for any sink.

- **BCF export.** New crate `axioval-bcf` (facade feature `bcf`) writes a
  report as a BCF 2.1 archive through `openbim-bcf` 0.3: one topic per finding
  and per not-evaluated outcome, viewpoints selecting objects by GlobalId, and
  topic GUIDs that survive re-export of the model. It depends on `axioval-ir`
  only. See the *Report sinks* page.
- **Attribute sets.** Two reserved property sets,
  `axioval:attributes` (`ATTRIBUTE_SET`) and `axioval:type-attributes`
  (`TYPE_ATTRIBUTE_SET`), read an object's own attributes and those of its
  type object through the property resolver. They bind to themselves in
  every source, so packages reference them without declaring a concept. The
  IFC adapter answers them from the entity and from its
  `IfcRelDefinesByType` type object: a space's number (`Name`), name
  (`LongName`) and type name. Measures such as a storey's `Elevation` are
  refused until units are converted.
- **Quantity sets.** With `ifc-properties` 0.4.0, `IfcElementQuantity`
  members resolve like properties and convert to SI:
  `Qto_SpaceBaseQuantities.NetFloorArea` is an area quantity. Complex
  quantities, and a property set and a quantity set sharing a name, are
  refused, never answered as absent.
- **Measured values in SI.** `ifc-properties` 0.3.0 resolves a measure's
  effective unit exactly. The IFC adapter converts measure-typed property
  values and attributes to SI quantities, or refuses when no unit applies.
  `QuantityDimension` gains `PlaneAngle` and `Other { exponents }`, which is a
  breaking change for exhaustive matches.
- **Presentation layers.** The reserved `axioval:presentation` set's `Layer`
  is the presentation layer of an object's shape. The IFC adapter reads it
  through representations, items and mapped representations.
- **Plan areas.** `PlanAreaService` measures footprints and footprint
  overlaps as intervals; `AxiolidPlanAreaService` implements it. The
  capabilities `area-ratio` and `plan-coverage` judge them, and
  `level-spacing` checks storey heights from elevations.
- **Relationship paths and relative-count tables.** Relationship-scoped
  capabilities accept a `path` of relationship steps. `relative-count`
  gains a table mode.
- **Semantic capabilities.** These read exact properties, classifications
  and relationships and need no geometry:
  - `selector-conformance` checks agreed value lists.
  - `unique-value` checks identifiers per source or per related scope.
  - `consistent-value` checks that objects sharing a key share a value.
  - `related-count` and `relative-count` check absolute and relative counts
    of related objects.
  - `name-sequence` checks consecutive numbering in a declared order.
  - `manual-issue` records checks owed by hand.
- **`property-predicate`** compares text (`equal`, `not_equal`, `contains`,
  whole-value regex `matches`), text lists (`one_of`, `none_of`), numbers,
  booleans and presence (`is_defined`, `is_undefined`), with optional case
  folding. `value` became optional beside the new target parameters, so a
  definition declaring it required no longer matches; integer rules behave
  as before. Findings now name the actual
  value.
- **`property-comparison`** accepts constant targets (`target_number`,
  `target_text`, `target_texts`, `target_boolean`), `one_of`/`none_of`, and
  the `count` and `sum` quantifiers. `target_property` and
  `compared_property` are now optional parameters: a definition package
  declaring them required no longer matches the signature.

- **External identities.** `ExternalId` (scheme plus value) lets an object
  carry aliases beside its source-qualified `ObjectId`, read with
  `Object::external_id`. `Project::new` rejects an object with two ids in one
  scheme and two objects of one source sharing an id. This is a breaking change
  for code that builds `Object` with a struct literal; serialized objects
  without aliases keep their shape.
- **IFC GlobalId aliases.** The IFC session attaches each object's
  `IfcRoot.GlobalId` in the `ifc-globalid` scheme (`IFC_GLOBAL_ID`). An unset,
  malformed or out-of-range GlobalId (`identity.invalid-global-id`) and one
  claimed by several `IfcRoot` instances (`identity.duplicate-global-id`) are
  integrity warnings, and no object carries them. On three real exports
  (3,578 objects), every object carries its alias and no warning is raised.
- **Classification service.** `ClassificationService` /
  `ClassificationServiceHandle` let a source state which classifications an
  object carries, each as a system plus its code chain from the assigned item
  to the root. The IFC session registers one backed by
  `ifc-classification` 0.2.1: direct assignments and those inherited from the
  object's type, read per release (IFC2X3 `ItemReference`, IFC4
  `Identification`). An assignment whose system the file does not state, such
  as an IFC2X3 notation or a reference with no `ReferencedSource`, makes a
  system-qualified selector not evaluated rather than a mismatch.
- **Cardinality warnings.** The IFC integrity scan reports
  `spatial.contained-twice` (an element named by two
  `IfcRelContainedInSpatialStructure`) and `zone.member-not-spatial` (an
  `IfcZone` grouping something other than zones, spaces and spatial zones),
  both from `ifc-systems` 0.2.1. On one real IFC2X3 model the scan reports
  29 elements contained twice, matching an independent count of the file.
- **IFC2X3 support.** `import_ifc_session` accepts IFC2X3 TC1 as well as IFC4
  ADD2 TC1. The header's release is decided once (`IfcRelease`) and every
  service reads that release's schema: property resolution
  (`ifc-properties` 0.2.1), entity inheritance, relationship end slots and
  integrity. The snapshot declares `IFC2X3_TYPE_SYSTEM`, so a package binds
  on IFC2X3 data only through IFC2X3 external names. IFC4X3, several
  releases, or none are still refused. On six real models (one IFC4, five
  IFC2X3), 4,378 relationship answers match `ifc-spatial`'s independent
  reader. Of 22,392 real property assignments, every one is either resolved
  or refused for a stated reason; the 636 refusals are measure-typed values
  (`IFCAREAMEASURE`, `IFCENERGYMEASURE`, ...) the adapter does not yet map.
- **IFC2X3 materials.** (Closes #38) `ifc-material` 0.3.0 reads every
  material slot in the release the file declares (openbimrs/ifc#77), so the
  IFC adapter answers `axioval:material` for IFC2X3 files as for IFC4
  instead of refusing them: an `IfcMaterialLayerSetUsage`, a layer set, a
  single material and a material list. An attribute IFC2X3 does not
  declare (a material's category, a layer's name and category) is absent,
  since the file cannot state it. The IFC2X3 transparency fallback to a
  material's styles now answers as well.
- **Predefined property sets.** With `ifc-properties` 0.4.1
  (openbimrs/ifc#149), attributes of `IfcDoorLiningProperties`,
  `IfcDoorPanelProperties`, their window counterparts and every other
  predefined set resolve like properties, found by the set's `Name` or its
  entity name, measures in SI: a door's `Lining.LiningDepth` is a length.
  An unset, enumerated or referencing attribute is still refused, as are
  the enumerated, list, bounded, table and reference values `ifc-properties`
  now reads (openbimrs/ifc#150).

### Fixed

- **Weighted travel stays sound at an angle.** The Axiolid backend moves to
  `axiolid-route` 0.3.5 (axiolid/kernel#198), inheriting its soundness
  fix: on cost edges at an angle, 0.3.4 decided interval sides and
  blocking on points interpolated off the edge by rounding, which could
  put a weighted map's lower bound above the true weighted distance.
  A costed footprint cut flush with a wall at an angle is now weighed
  instead of refused, and one whose cut vertex rounded a hair inside such
  a wall no longer leaves a sliver along it at factor 1, which let 0.3.4
  bound the weighted walk below its true cost from both sides.

- **A reference value referencing nothing is no value.** (Refs #116) The
  IFC adapter read every `IfcPropertyReferenceValue` as unreadable, so a
  required property holding one was not evaluated. One whose
  `PropertyReference` is `$` (optional since IFC4) states no value and is
  now `null` with no declared type, as an enumerated value selecting
  nothing is, so a required property or IDS facet over it fails. One
  referencing an entity is still refused.

- **A required property fails on an empty matching set.** (Refs #116) A
  property set or quantity set whose members are `()` or `$` left no trace
  in an enumeration, and the IFC adapter refused the whole answer, so a
  required property or IDS facet over it was not evaluated. The IFC
  adapter lists such sets through `ifc-properties`'
  `exact_property_sets_where`: `PropertyEnumeration` gains `empty_sets`
  (`with_empty_sets`, additive), `property-value` and
  `property-requirements` count them among the sets that need a match, and
  a property named in one is absent, so the rule fails as IDS requires. An
  empty set sharing its name with one that holds members is still
  refused, and a property named in an empty set is a `missing property`,
  not a missing set.

- **Mirroring is read for mapped items of every kind.** (Refs #108) The IFC
  adapter's `axioval:body.Mirrored` refused a body with a mapped item that
  is not a swept solid, so model comparison left its `mirroring`
  unresolved. It is now the sign of the determinant of each item's frame
  (`ifc-geometry` 0.4.3 `BodyItem::item_world`, every mapping composed): a
  mapped B-rep whose operator's `Axis2` opposes `Axis3 × Axis1` is
  mirrored. A degenerate frame refuses the fact, and a body whose items are
  mirrored in part is a conflict.

- **The staging IDS importer no longer built.** (Refs #116) It wrote its
  rule definitions' parameters by hand, so the new `gate`, `classifications`
  and `property-requirements` columns left it uncompilable and its
  definitions refused. It now reads every definition's parameters and table
  columns from the capability it selects, and takes the merged
  `openbim-ids` reader from `main` pinned to the merge of openbimrs/ids#5,
  whose branch no longer exists.

- **A clearance volume could be obstructed by a body that never entered
  it.** `AxiolidFreeSpaceService::assess_clearance` named an obstacle as a
  blocker when its height range overlapped the volume's band and its plan
  outline overlapped the volume's footprint, tested separately, so an
  L-shaped body with a low foot under the volume and a tall column beside
  it, or a table whose top overhangs the volume above its band, was
  reported `Obstructed` with exact evidence. An obstacle now obstructs only
  when its solid shares interior with the volume: one of its triangles
  meets the volume shrunk by 1 µm (the triangle's part inside the height
  band, compared with the footprint in plan), or the volume's centre lies
  inside it. Contact with a face stays clear. A cylinder keeps its
  inscribed and circumscribed 64-gons, now as prisms. An obstacle whose
  mesh box reaches the volume must be a closed, consistently and outward
  wound surface, or the request is refused: an open or inward-facing mesh
  bounds no solid to decide either way. `component-clearance` inherits the
  fix. (#88)
- **Breaking. A model with no objects could not be checked, and would have
  passed an existence rule.** `EvidenceSession::try_new` refused a snapshot
  whose source contributes no object, so an IFC file holding only
  presentation data failed with "snapshot source is not present in the
  project". Such a snapshot is now an empty source of the session, also as a
  federation member. `EvidenceSessionError::UnexpectedSource` is removed:
  an empty source is legitimate input, and a snapshot without objects cannot
  be told apart from one. `MissingSource` and `DuplicateSource` are kept.
  The runtime installs the run's sources per run as `SessionSources`
  (replacing any host copy, like `SourceDisciplines`), listing every
  snapshot's source, or the sources a bare project's objects name.
  `object-count` and `table-allocation` (without `anchor_selector`) form one
  scope per listed source, so an empty source reports "no object matches the
  selection in source …" and each row it cannot meet, instead of never
  being judged. Other capabilities judge only sources holding a selected
  object, so an empty source is to them what a source without a match is.
- **A derived relationship was unusable as a `path` step.** A step was split
  at its first colon, so `axioval:derived.adjacent-space` read as the
  relationship `axioval` with the direction `derived.adjacent-space` and was
  an invalid declaration. A derived step now ends only at a trailing
  `:forward`, `:backward` or `:either`.
- **Tessellated parts were measured as exact.** Axiolid contact, envelope,
  free-space, guard and space evidence is exact by contract, but it was
  reported for curved parts registered as tessellations. Each service now
  refuses with its inexact-evidence error when a tessellation could change
  its answer, and only then. Shelf length widens its upper bound by the chord
  deviation instead.
- **Closed solids lost their footprint in plan.** The Axiolid free-space,
  space, envelope-membership and guard services, and the new proximity service,
  projected triangles without orienting them. A closed, outward-oriented
  body's top and bottom faces project with opposite windings, and the non-zero
  overlay cancelled them to no area. Free area read zero, coincident spaces were
  not duplicates, a wall overlapping a space was not on the envelope, and a
  closed deck had no edges to guard. Existing tests used same-winding caps and
  never saw it; each service now has a closed-body regression test.
- **A quantity was reported as an exact absence.** `ifc-properties` resolves
  `IfcPropertySet` members only and skips quantity sets
  (`IfcElementQuantity`) and predefined property sets
  (`IfcDoorLiningProperties`, ...), yet the IFC property service turned its
  "absent" into complete absence evidence. A rule requiring `Foo` in a
  quantity set `Foo_Bar` therefore reported a wall as missing a quantity it
  carried. Absence is now refused as incomplete (not evaluated) when the
  requested set is one of those definitions, or, for an unqualified request,
  when one of them has a member of that name. The check is model-wide, so it
  can only turn an absence into not evaluated. Found by running translated
  buildingSMART IDS test cases.
  `ifc-properties` 0.4.0 resolves quantity sets itself (openbimrs/ifc#66),
  so this local guard is gone: see *Quantity sets* above.
- **Classification selectors silently passed over sources.** A
  `classification` selector read the project's inline classification list,
  which no production adapter fills. Over an IFC model every classification
  rule selected nothing and returned an empty report. It now asks the
  classification service, and a session without one reports each object as
  not evaluated (`MissingService`). **Breaking:** hosts that relied on inline
  `Object::classifications` must register a `ClassificationService`.
- **Package concepts were never bound to source data, so a checker could
  report a false pass.** A ruleset names canonical concepts
  (`axioval:fire.ifc4.wall`); the engine compared them verbatim with source
  kinds (`IFCWALL`) and property names (`Reference`). Nothing matched, the
  selector selected nothing, and the report came back empty: zero findings,
  zero not-evaluated. The compiler now builds a concept catalog, and every
  entity-type selector and property reference is translated per source through
  an external name in the type system that source's snapshot declares. A
  concept that cannot bind, binds ambiguously, or names a source with no
  declared type system is reported as not evaluated, never skipped.
- `includeSubtypes` was ignored: an `IfcWallStandardCase` was never selected
  by a wall rule. Subtype membership now comes from a
  `TypeHierarchyServiceHandle`; without one, a different kind is not evaluated
  rather than treated as a non-member.
- The package contract drifted from MCS `0.1.0` normalized output: localized
  package names, source catalogs, citations, requirements, target-group
  applicability, parameter citations and explanatory images were rejected, so
  every published Axioval package failed to load. The IR now accepts the
  complete contract, and the compatibility fixture is regenerated from the
  current MCS `minimal` example.

### Added

- `axioval-ifc` registers an exact `RelationshipSelectionService` over the
  model's objectified relationships (containment, aggregation, voids, fills,
  space boundaries, type and group assignment, and any other IFC4
  relationship with object ends). Relationship identities are IFC4 entity
  names; supertypes include every subtype. Checked against `ifc-spatial`'s
  independent spatial tree on a real IFC4 model: 323 containment answers, all
  equal.
  IFC2X3 sources are refused until upstream exact property resolution
  supports them (openbimrs/ifc#48).
- `RelationshipSelectionService::source_snapshots`, so a relationship service
  can be bound to an `EvidenceSession`.
- `AbsentEndPolicy` and `RelationshipSelectionRequest::with_absent_ends`: a
  relationship instance that leaves a schema-required end empty refuses the
  answer by default; `Skip` answers from the existing edges and cites each
  skipped instance. `property-comparison` exposes it as the optional
  `skip_absent_relationship_ends` parameter (default `false`). On the IFC4
  reference model, 98 virtual space boundaries without a
  `RelatedBuildingElement` previously made every space-boundary query refuse.
- `SourceIntegrityService` / `SourceIntegrityServiceHandle`, `IntegrityIssue`
  and `IntegritySeverity`: a channel for source irregularities that are
  neither findings nor not-evaluated outcomes. `axioval-ifc` reports absent
  required relationship ends as warnings (`ABSENT_REQUIRED_END`) and malformed
  relationships as errors (`MALFORMED_RELATIONSHIP`).
- `ConceptCatalog`, `ConceptBindings` and `BindingError`; the compiler rejects
  references to concepts no loaded definition package declares.
- `SourceSnapshot::with_type_system`, and `TypeHierarchyService` /
  `TypeHierarchyServiceHandle`.
- Target-group applicability: one group compiles as its selector; several
  groups are carried in `ExecutionPlan::deferred` and reported as not
  evaluated, because a one-selector capability cannot evaluate them.
- `axioval-ifc` declares the IFC4 type system (`IFC4_TYPE_SYSTEM`) and
  registers IFC4 entity inheritance from the bundled normative schema. An
  entity the schema does not declare is an error, not a non-member.

### Changed

- **A travel cost weighs only its object's level.** (#147) A `TravelCost`
  now weighs walks only on the level its object lies in, or on every
  level it spans, never on a floor above or below it; before, a costed
  footprint weighed whatever walk crossed it in plan, which could raise
  the lower bound of a walk on another floor above its true cost. The
  Axiolid backend takes a walkable surface's storey from the top of the
  surface below it (at most 1 m under its floor) to its top, and refuses a
  cost whose object lies in no storey over a walked level. **Breaking:**
  a cost on another level no longer weighs a walk on one level, and a
  cost whose level cannot be resolved is refused.

- **No snapping of costed footprints.** (Refs axiolid/kernel#198) The
  Axiolid backend no longer moves a costed footprint's cut vertices within
  1 µm of an axis-parallel wall onto it: `axiolid-route` 0.3.5 takes a
  cost region meeting the free region's boundary up to rounding as
  touching it, at any angle.

- **IDS `ifcVersion` is metadata.** (Refs #116) The staging IDS importer
  names every concept in the type systems of all three IFC releases IDS
  names, whichever a specification lists, so an `IFC2X3` specification
  checks an `IFC4` model as IDS does (the buildingSMART case
  "specification version is purely metadata"), instead of leaving it not
  evaluated as an unbound concept. A class some release lacks matches
  nothing in its models; one no release defines is still a gap
  (`Reason::UnknownEntity` now carries the class only). The IFC2X3 type
  mapping applies to every specification, in IFC2X3 sources only.
  Concepts are shared across specifications whatever releases they list.

- **Breaking:** the workspace requires `ifc-properties` 0.5.1,
  `ifc-classification` 0.2.2, `ifc-systems` 0.2.2 and `openbim-ifc` 0.8.1.
  A property request naming a type object (`IfcWallType`, IFC2X3
  `IfcDoorStyle`, ...) now resolves the type object's own
  `HasPropertySets` with `type:` provenance (openbimrs/ifc#193), where it
  was refused as unavailable. Door and window leaves given a type object
  refuse it as not a door. (Refs #116)
- **Breaking:** the workspace requires `ifc-properties` 0.5.0,
  `openbim-ifc` 0.8.0, `ifc-geometry` 0.4.3 and `ifc-spatial` 0.2.3, so a
  host linking `axioval-ifc` or `axioval-cli` beside these crates must move
  with them. A quantity whose value is `$`, not a number, or cut off by a
  truncated record (upstream's new `Quantity::Unresolved`) is refused when
  resolved or enumerated, so a rule over it is not evaluated; it is never
  read as 0 and never as absent. `IfcNumericMeasure`, the measure of IFC4X3
  `IfcQuantityNumber` (`QuantityKind::Number`), is a plain number. IFC4X3
  sessions stay refused. The spatial tree no longer places declared types
  in the project or coverings in a space (`IfcRelDeclares`,
  `IfcRelCoversSpaces`) and treats IFC4X3 facilities as containers; no
  storey or space assignment the engine reports changed.
- The workspace requires `ifc-geometry` 0.4.1 and `openbim-ifc` 0.7.2.
  Space-boundary coverage lowers each connection surface in the space
  body's frame from `ifc-geometry`'s `product_representation_frame`
  (openbimrs/ifc#164) instead of rebuilding the context's world
  coordinate system and moving the mesh afterwards: a curve-bounded plane
  under a non-identity frame now keeps its boundaries in the plane's
  parameters (openbimrs/ifc#163). Measurements are unchanged. (Refs #74)
- **Breaking.** The workspace requires `ifc-geometry` 0.4.0, `ifc-material`
  0.3.0, `ifc-properties` 0.4.1 and `ifc-spatial` 0.2.2. The CLI reads a
  space boundary's `ConnectionGeometry` through `ifc-spatial`'s
  `SpaceBoundary::connection_geometry` (openbimrs/ifc#156) and lowers it
  with `ifc-geometry`'s `lower_connection_surface`, so a face surface
  (`IfcFaceSurface`, `IfcAdvancedFace`) is measured for space-boundary
  coverage instead of leaving its space not evaluated (openbimrs/ifc#155).
  Compiled bodies change with the new geometry release: a B-rep's voids
  are meshed as cavities, every solid of a multi-solid B-rep is meshed,
  and an `IfcBlock` sits at its `Position` corner rather than half its
  size away. (Refs #74)
- The workspace requires `axiolid-overlay` 0.3.3, which settles
  `union_soup` output and accepts holes touching their outer ring, so
  every overlay output is a valid operand again (axiolid/kernel#191).
  Coverage now builds its effects as regions (a travel effect is the
  union of its reached cells) and unites and clips them with region
  operations instead of handing the overlay convex pieces, and the
  walkable plans of walkability and metric routing go back to the overlay
  as they are instead of re-cut into trapezoids. Measurements, bounds and
  refusals are unchanged.
- Dependencies: `axiolid-mesh-compile` 0.3.4 (curve-bounded planes,
  axiolid/kernel#192) as a direct dependency of the CLI, and
  `axiolid-overlay` 0.3.3.
- **Steel sections are meshed.** (Refs #65, #140) The workspace requires
  `axiolid-mesh-compile` 0.3.5 (with `axiolid-construct` 0.3.5 in the
  lock). Every parameterised section (I, asymmetric I, L, T, U, C, Z,
  trapezium) now meshes from its exact contour, fillets chorded within
  the chord budget and straight edges exact; a rounded rectangle keeps its
  radii (axiolid/kernel#193). A void tangent to its host's face meshes
  cleanly, or the compiler refuses it and the object is unmeasured, never
  a non-manifold mesh (axiolid/kernel#194). `check --geometry` counts a
  section without fillets or rounded edges as exact, so an HEB column
  under an I-beam touches it at distance 0 and is a support by contact, and
  a duct through an I-beam's web without a void is judged in the beam.
  Meshed circles turn half a chord step: the same chord count and
  deviation at different vertex angles.

- **Breaking.** Semantic capability results are closer to what a reviewer
  acts on. `manual-issue` raises one finding per rule, against the first
  selected object and relating the others, instead of one per object.
  `selector-conformance` separates an object with no value for any consulted
  property from one with values the agreed list does not know, and reports
  each unknown combination of values once, relating every object holding it;
  `message` is now followed by those values. `consistent-value` groups
  objects without a key together and reports a missing key only when those
  objects disagree, instead of always. `name-sequence` reports a number
  below `first` as "is below the start" and no longer treats it as the
  member below the next one, so it no longer causes an order finding there.
- **Breaking.** `RuleInstance::applicability` is `RuleApplicability`, and
  `PackageMetadata::name`/`description` are `LocalizedText`.
- **Breaking.** `Runtime::run` over a bare `Project` declares no type systems,
  so a compiled package's concepts bind to nothing there; run an
  `EvidenceSession` to evaluate packages.

### Removed

- **Breaking.** `axioval-spec` drops the rule plans that registered
  capabilities now express, together with their `CheckSemantics` variants:
  `RelativeCountPlanSpec` (`rule::aggregate`, now `relative-count`),
  `PropertyComparisonPlanSpec` (`rule::comparison`, now
  `property-comparison`), `ManualIssuePlanSpec` (`rule::manual_issue`, now
  `manual-issue`), `LayerAgreementPlanSpec` (`rule::layer_agreement`, now
  `selector-conformance` over presentation layers),
  `ModelArchitecturePlanSpec` (`rule::model_architecture`, now one rule per
  sub-check), `BuildingStoreyPlanSpec` (`rule::building_storey`, now the
  storey-metric compositions), and from `rule::model`
  `RequiredComponentsPlanSpec` (`object-count`),
  `SpacesInDerivedGroupsPlanSpec` and `SpaceGroupContainmentPlanSpec`
  (`group-composition`), `FireCompartmentAreaPlanSpec` (`keyed-limit`) and
  `StoreyNameSequencePlanSpec` (`name-sequence`), with their row and enum
  types. Nothing in the engine consumed them. `ModelSelectionSpec` remains.
  The "Retired rule plans" table on the capability migration page maps each
  plan's fields to capability parameters. (#41)
- **Breaking.** `axioval-spec` drops `ComponentContainmentPlanSpec` (the
  `rule::containment` module with `HostSurface`, `SurfaceSide` and
  `DimensionBandSpec`) and its `CheckSemantics::ComponentContainment`
  variant, now expressed by `containment`; the migration page maps its
  fields. (#59)

## [0.2.0] - 2026-09-24

A minor release rather than 0.1.19: the dependency upgrade changes a public
signature. Under Cargo's 0.x rules `cargo update` would pull a patch release
into every `axioval = "0.1"` build, breaking any consumer that builds its own
meshes with `axiolid-mesh` 0.1.

### Changed

- **Breaking.** `AxiolidGeometry::with_mesh` and `AxiolidGeometry::mesh` take
  and return `axiolid_mesh::TriMesh` from `axiolid-mesh` 0.3. A consumer that
  builds meshes with `axiolid-mesh` 0.1 gets a type mismatch; move both
  `axioval` and `axiolid-mesh` together. Verified: a 0.1 mesh fails to compile
  against this release, and the same scenario built on 0.3 produces output
  identical to 0.1.18.
- Axiolid dependencies move from 0.1 to 0.3 (`axiolid-core`, `-mesh`,
  `-measure`, `-overlay`) and IFC dependencies from 0.1 to 0.2
  (`ifc-model` 0.2.2, `ifc-schema` 0.2.2, `ifc-step` 0.2.1,
  `ifc-properties` 0.2.0). No other Axioval API changes; `axioval-ifc`
  exposes no upstream types. The IFC crates bring the STEP parser
  `openbim-step` with them, transitively, from 0.4.0 to 0.5.1.
- IFC error enums upstream are now `#[non_exhaustive]`. Unrecognised property
  errors, including the new `AuthoringInvalid`, resolve to
  `PropertyResolutionError::Unavailable`, so a new upstream failure mode can
  never pass as evidence.
- `CC0-1.0` is allowed in `deny.toml`. It reaches the tree through
  `tiny-keccak` <- `const-random` <- `ahash`, now used by both upstreams.
  Entity iteration order is unaffected: `ifc-model` iterates an explicit
  insertion-order vector, not its hash map.

## [0.1.18] - 2026-09-07

### Added

- `AxiolidGuardService` measures guard edges: what stands above a walking
  surface's exposed edge (barriers), what lies below it (landings), and what
  sits beside a barrier low enough to climb it. Edge coverage is reported as a
  parameterised interval so a policy can union overlapping protection.
- `AxiolidFreeSpaceService` measures clearance and free floor area. `Clear` is
  returned only when every named obstacle was measured and none intersects, so
  the completeness claim is earned rather than assumed.
- `SpaceService::measure_boundary_gaps` is now implemented. Unioning the
  triangle soup collapses interior edges, leaving the real perimeter to walk;
  previously this aspect reported `Unavailable`.
- Internal `planar::boundary_rings`, `ring_segments` and `ring_perimeter`,
  shared by the services that walk a footprint edge.

### Changed

- Guard proximity is measured between plan footprints, not between vertices.
  Two boxes whose faces are 50 mm apart have corner vertices a metre apart, so
  vertex distance put a touching climbing aid outside a 0.5 m search radius.
- An object can be both a barrier and a climbing aid for a taller barrier. The
  climbable pass previously excluded everything already classed as a barrier,
  which hid the classic defeat case of a low parapet beside a tall railing.

### Not implemented

- `FreeSpaceService::find_placement` returns `Unavailable`. `NoPlacement`
  asserts an exhaustive search proving the shape fits nowhere; a sampled sweep
  can only fail to find a witness, which is a weaker claim. Returning it would
  launder "did not find" into "does not exist".


### Changed

- The retired `axioval-openbim` name now carries a deprecation notice on
  crates.io, published as `0.2.0`. It contains no functionality and points at
  `axioval-ifc`.

  Released as `0.2.0` rather than `0.1.12` deliberately: under Cargo's semver
  rules a `0.1.12` would be selected automatically by anyone depending on
  `"0.1"`, turning a routine update into an empty crate. Verified against the
  live registry -- a `"0.1"` dependency still resolves to `0.1.11`.

  `0.1.11` is intentionally not yanked. Yanking would break existing lockfiles
  while explaining nothing about where the code went.


## [0.1.17] - 2026-09-07

### Added

- `AxiolidSpaceService` measures all seven space aspects from supplied geometry:
  duplicates, clear height, boundary gaps, overlaps, cap coverage, storey
  residuals and support counts. Each aspect fails independently, so an
  unmeasurable clear height no longer hides a measurable overlap.
- `AxiolidGeometry` gained storey assignment and element roles (space, slab,
  roof), declared by the host rather than inferred from a mesh.

### Removed

- The cap-coverage clamp `covered.min(whole)`. Coverage is the intersection of
  the merged cap elements with the space footprint, so it is bounded by that
  footprint by construction; the clamp could never change a result.


## [0.1.16] - 2026-09-07

### Added

- `AxiolidEnvelopeMembershipService` derives building-envelope membership from
  geometry: an object bounds the envelope when its plan footprint meets a
  declared bounding space. Both `EnvelopeDerivation` variants are served from
  separate declared space sets, so a model can be checked against all spaces or
  against gross-area groups only.

### Changed

- Plan-projection helpers moved to an internal `planar` module shared by the
  services, and the mesh/triangle vocabulary moved to `geometry`. No public API
  changed; `AxiolidGeometry` gains `with_space` and `with_gross_area_space`.

### Removed

- A redundant empty-envelope guard in the envelope derivation. An empty
  bounding set always produced empty bounding geometry, which the following
  guard already rejected with the same error, so the branch could never be
  observed to matter. Proven by a mutant that no test could kill until the
  duplicate was removed.

## [0.1.15] - 2026-09-07

### Added

- `AxiolidGeometry` is `Clone`, so one geometry set can be registered with
  several services. Found by an application registering contact and
  linear-quantity services over the same model: without it every consumer has
  to rebuild the store, which is how two services end up measuring different
  geometry.

## [0.1.14] - 2026-09-07

### Added

- `axioval-axiolid` implements `LinearQuantityService`, measuring shelf running
  length from an object's footprint, ceiling height and declared doorways. The
  `shelf-capacity` capability now runs against real geometry.
- `AxiolidGeometry::with_doorways` records how many openings interrupt an
  object's perimeter. Openings are a semantic fact a mesh does not carry, so
  the host declares them rather than the adapter inferring them.

### Changed

- The mesh store moved from `contact` to a shared `geometry` module and is now
  `AxiolidGeometry`: it was never contact-specific, and a second service needs
  the same lookup. `AxiolidContactGeometry` is renamed accordingly.
- Shelf length is reported as an upper-bounded interval rather than an exact
  value, because it derives from a bounding footprint. The capability already
  fails closed on an interval that straddles its minimum.

## [0.1.13] - 2026-09-07

### Added

- `axioval-axiolid` implements the engine's `ContactService` over the published
  Axiolid kernel (`axiolid-mesh`, `axiolid-measure`, `axiolid-overlay`). An
  application can now measure real contact from meshes using published crates
  only -- previously every geometry service had to be supplied by the host.
  Hosts register a `TriMesh` per `ObjectId`, so proprietary CAD sources use this
  without any IFC dependency.

  Contact area is measured in plan by intersecting projected geometry, and the
  nearest separation stays a 3D measurement.


## [0.1.12] - 2026-09-07

### Changed

- **Renamed `axioval-openbim` to `axioval-ifc`**, and the facade's `openbim`
  feature to `ifc`. The crate adapts IFC specifically -- it never covered the
  rest of the OpenBIM ecosystem -- so it was named for a dependency family
  rather than its content. Migration: replace the dependency name, the
  `openbim` feature with `ifc`, and `axioval::openbim` with `axioval::ifc`.
  `axioval-openbim` is discontinued at 0.1.11 and will not receive updates.
- Crates are now grouped by role: `contracts/`, `engine/`, `sources/`,
  `facade/`, and `apps/`. Published crate names are unchanged apart from the
  rename above, so this is a source-tree change only. A new geometry backend
  or source format is a sibling directory under `sources/` and needs no change
  to the engine or contracts.

### Fixed

- The architecture gate discovers crates recursively by declared package name
  rather than by a fixed `crates/*` glob, and fails closed when discovery
  returns nothing. The previous glob would have silently passed every
  neutrality check under the nested layout.

## [0.1.11] - 2026-09-07

### Fixed

- A barrier is treated as present on an edge only when it runs along more than
  half of it, matching the native gate. A stub of railing beside a long open
  edge now reports `missing_barrier` rather than `hole_in_barrier`: the first
  tells a reviewer the railing was never built, the second sends them looking
  for a gap to close.

## [0.1.10] - 2026-09-07

### Fixed

- Horizontal guard reports every distinct defect on a surface instead of only
  the worst one. Edges are sample points along a boundary, so a slab with a
  short rail on one side and no rail on another has two separate problems and
  a reviewer must see both. Findings are grouped by surface and defect, and
  the elements responsible are merged and sorted across the edges that share
  a defect.

## [0.1.9] - 2026-09-07

### Changed

- The horizontal-guard capability names which fall-protection defect an edge has
  instead of reporting one generic verdict. Nine diagnoses are distinguished,
  ordered worst-first, and a surface reports its worst defect rather than one
  finding per edge. Findings carry the barrier, landing or climbable object
  responsible.

### Fixed

- A barrier that is only tall enough when measured from its curb is reported as
  `barrier_too_low_due_to_curb` rather than the generic `barrier_too_low`. The
  curb reason was previously unreachable.
- Landing shortfalls name their own cause (`landing_too_low`,
  `landings_too_small`, `landing_too_far_away`) instead of collapsing into
  `insufficient_landings`.

## [0.1.8] - 2026-09-07

### Fixed

- Space-validation findings carry their related objects: the body a space
  overlaps, the elements along an uncovered boundary run, and the elements
  covering a cap. Only duplicate findings did before, so the rest said
  something was wrong without saying where.

## [0.1.7] - 2026-09-07

### Fixed

- `CapCoverage` normalises negative zero. A geometry kernel can return `-0.0`
  for an empty intersection; it compares equal to zero and so passed every
  guard, but rendered as `-0.0`, reporting an uncovered cap as
  "bottom cap only -0.0% covered".

### Added

- `EnvelopeDerivation` derives `Hash`, so it can key a `HashMap` in an adapter.

## [0.1.6] - 2026-09-07

### Added

- `Finding::related` carries the other objects that participate in a finding --
  the slab a wall rests on, the spaces a body duplicates. A finding a reviewer
  cannot act on is a finding that gets ignored: "insufficient contact" is only
  useful alongside what the face fails to rest on. `Finding::with_related`
  sorts, deduplicates, and drops the subject, so ordering never depends on the
  order an adapter walked the model.
- Slab contact reports the touching surfaces; space validation reports
  coincident space bodies and the body a space overlaps.

### Compatibility

- `related` is `#[serde(default)]` and omitted when empty, so existing payloads
  deserialize unchanged.

## [0.1.5] - 2026-09-07

### Added

- `ContactService` and the `axioval:capability.slab-contact` capability: how
  much of a face rests on another element is measured; whether that suffices
  is decided by policy. The measurement is exact, so a ratio can no longer be
  rounded across a declared minimum.
- `EnvelopeMembershipService` and `axioval:capability.external-wall-validation`:
  declared and derived envelope sets are compared per element. Applicability
  is not carried as evidence, and one request names one derivation.
- `SpaceService` and `axioval:capability.space-validation`: duplicates, clear
  height, boundary gaps, overlaps, cap coverage and storey residuals are
  measured independently, so one unavailable aspect no longer sinks the rest.
- `GuardService` and `axioval:capability.horizontal-guard`: exposed edges and
  nearby barriers, landings and climbable objects are measured; search radii
  travel with the request. Edge coverage unions intervals rather than summing
  them, so overlapping rails cannot fake a guarded edge.

## [0.1.4] - 2026-09-07

### Fixed

- Published crates no longer name a downstream vendor or internal repository
  path. `0.1.3` shipped 36 such references across 21 files, including every
  crate README, and is yanked; `0.1.0`-`0.1.2` carry the same leak.
- Doc comments that explained the neutral model by reference to one vendor now
  attribute it to "a source format", matching the source-neutrality these
  crates claim. The reasoning is retained, not deleted.

### Changed

- `check_package_contents.py` reads every shipped text member of every `.crate`
  and rejects forbidden vendor terms, so the check runs against what a registry
  would actually receive.

## [0.1.3] - 2026-09-07

### Added

- Source-neutral `LinearQuantityService`: adapters report a measured
  `LinearInterval` plus supporting evidence, never a verdict (ADR 0004).
- `ShelfCapacity` capability compares a measured shelf run against a declared
  minimum. A measurement spanning the minimum is reported as incomplete
  evidence rather than a violation, because it has not been shown to fail.

### Changed

- `reviewable_exact_evidence` now has a single owner in `services`, so every
  evidence service applies the same admission test.

## [0.1.2] - 2026-09-01

### Added

- Immutable `EvidenceSession` snapshots bind each project source to revision,
  fingerprint, optional schema, and a session-authoritative service registry;
  registration rejects unbound or stale service snapshot identities.
- Production IFC4 STEP import in `axioval-openbim`, with exact direct-property
  presence/absence, occurrence/type provenance, and fingerprint-bound evidence.

### Changed

- Direct-property failures now preserve incomplete and conflicting source states;
  exact evidence from a different source is rejected.
- Integer property predicates now support evidence-preserving `not_equal` directly.
- Relationship property completeness remains deliberately unavailable and
  fail-closed in production IFC sessions.
- Cargo-deny narrowly ignores RUSTSEC-2025-0141 for `ifc-schema`'s bundled
  `bincode 2.0.1` decoder; the advisory is project discontinuation, not a vulnerability.

## [0.1.1] - 2026-09-01

### Added

- Source-neutral `axioval:capability.property-required`, with exact absence/null/blank findings and fail-closed property-resolution errors.

## [0.1.0] - 2026-08-31

### Added

- Initial source-neutral engine workspace and architecture contract.
- Fail-closed runtime registry-drift and duplicate package rejection.
- Dependency-policy, canonical snapshot identity, and workspace package-verification gates.
- Exact source-neutral connectivity graphs with deterministic width-constrained traversal.
- Backend-neutral metric-routing requests, bounded shortest-distance evidence, and request-bound blocked verdicts.
- Backend-neutral free-area, directional-clearance, and constrained placement-search evidence contracts.
- Complete walkable-region snapshots with deterministic three-valued width-constrained routing.
- Explicit deterministic report outcomes for missing services, backend outages, incomplete/invalid evidence, and resource limits.
- Exact grounded free-floor circle and rectangle capabilities backed by the source-neutral free-space service.
- Exact property-to-property comparison capability slice with independent candidate selectors, request-bound relationship selection, target factors, `each` / `at_least_one`, and evidence-backed missing-information behavior.
- Exact request-bound property resolution for both present values and conclusive absence evidence, including cross-object substitution rejection, finite numeric validation, and fail-closed property selector evaluation.
- Source-neutral canonical SI quantity dimensions, boxed selector-valued parameters, and exact relationship-selection requests bound to a checked object and complete candidate universe.

### Fixed

- Placement offset bounds no longer admit tolerance-expanded witnesses; supported found placements now require exact frame-bound whole-base support evidence.

[Unreleased]: https://github.com/axioval/engine/compare/v0.15.0...HEAD
[0.15.0]: https://github.com/axioval/engine/compare/v0.14.0...v0.15.0
[0.14.0]: https://github.com/axioval/engine/compare/v0.13.0...v0.14.0
[0.13.0]: https://github.com/axioval/engine/compare/v0.12.0...v0.13.0
[0.12.0]: https://github.com/axioval/engine/compare/v0.11.0...v0.12.0
[0.11.0]: https://github.com/axioval/engine/compare/v0.10.0...v0.11.0
[0.10.0]: https://github.com/axioval/engine/compare/v0.9.0...v0.10.0
[0.9.0]: https://github.com/axioval/engine/compare/v0.8.0...v0.9.0
[0.8.0]: https://github.com/axioval/engine/compare/v0.7.0...v0.8.0
[0.7.0]: https://github.com/axioval/engine/compare/v0.6.1...v0.7.0
[0.6.1]: https://github.com/axioval/engine/compare/v0.6.0...v0.6.1
[0.6.0]: https://github.com/axioval/engine/compare/v0.5.0...v0.6.0
[0.5.0]: https://github.com/axioval/engine/compare/v0.4.0...v0.5.0
[0.4.0]: https://github.com/axioval/engine/compare/v0.3.0...v0.4.0
[0.3.0]: https://github.com/axioval/engine/compare/v0.1.2...v0.3.0
[0.1.2]: https://github.com/axioval/engine/compare/v0.1.1...v0.1.2
[0.1.1]: https://github.com/axioval/engine/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/axioval/engine/releases/tag/v0.1.0
