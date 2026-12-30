# `axioval-axiolid`

Geometry evidence for any source, measured with the Axiolid kernel.

- `src/geometry.rs` holds `AxiolidGeometry`, the host-supplied mesh store shared
  by every service here. It is a handle over one `Arc<GeometryData>`
  (#450): a clone is shallow, so a host hands one set to all its services
  and holds each mesh once, and every `with_` method changes it through
  `data_mut` (`Arc::make_mut`), which copies the set first only when a
  clone or a key still shares it. Never give `GeometryData` interior
  mutability or a `with_` method that writes through `self.data`, and never
  hold geometry behind another `Arc` in a key: derivation keys over a set
  compare what its clones share (`derivations::OverGeometry`), so services
  over clones of one set share entries, and a clone changed after cloning
  is another set. `with_extent_bounds` takes host-certified bounds
  on a tessellated body's extent (the CLI passes
  `ExactBoundary::extent_bounds`: each item's subject in closed form
  outside, the built vertices less the body's widening inside), and
  `with_vertical_extent_bounds` takes `VerticalExtentBounds` (#393; the
  CLI passes `certified_vertical_extent`, and `with_composed_body` a
  whole's from its parts' vertical bounds), ignored unless it agrees with
  the registered mesh within its deviation. Both are kept as elevations
  only and combined (outer intersected, inner hulled), never replaced;
  `vertical_bounds` reads them, never for an exact mesh. It also builds a whole's body from its registered
  parts (`compose`, `ComposedBody`, `with_composed_body`): the parts' meshes
  side by side (unwelded, so each stays a closed solid), exact only when every
  part is, else declared within the largest part deviation, with
  `ExactBody::union` where every meshed part has an exact body. It fails
  closed on the first unmeasured or stateless part in identity order and
  never treats an unknown part as bodiless. `shares_body` (a common piece)
  is what `AxiolidProximityService::shares_body` answers, and `body_note`
  is the locator suffix proximity, distance, volume, triangle-count and
  vertical-extent evidence carry: `;union:<whole>=<n>-parts` for a whole,
  and `;applied-openings:<host>=<opening>+...` for a host whose registered
  body already carries those openings' voids (`with_applied_openings`; the
  host states which and why, nothing is subtracted here), and `;whole-openings:<body>=<opening>+...` for a body the host subtracted wholes' openings from (`with_whole_openings`: a part cut by its whole's opening and each whole holding it; again nothing is subtracted here). Volumes of a
  whole are bounded piece by piece in `proximity.rs` (`union_volume`,
  `composed_intersection`), never on the concatenated mesh, which would
  count overlaps twice. A whole's `union_volume` (a boolean per two of its
  pieces) is taken once per service and cached, never per pair it is in. `tests/composed_bodies.rs`,
  `tests/applied_openings.rs` and `tests/exact_bodies.rs` pin it.
- Shapeless products (#458): `with_shapeless` declares an object that states
  no shape (no representation, no parts). It is unmeasured with the host's
  reason, so every measurement of it as a subject refuses as for
  `with_unmeasured`; as an obstacle it obstructs nothing, so clearance,
  free-area, placement, walkability and metric-routing loops skip it
  (`is_shapeless`) and the evidence locator carries
  `:skipped-no-shape-representation=` (`free_space::without_shape`). Never
  declare it bodiless (#219) and never skip it where it is the subject.
- Voids (#383): `with_void`, `with_tessellated_void` and
  `with_unmeasured_void` register the solid of space a bodiless object (an
  opening) keeps free, in their own map beside `meshes`; the object stays
  in `bodiless`. Never put a void in `meshes` or `chord_deviations`: every
  service iterating bodies (`objects`, obstacles, clash
  candidates, supports, space boundaries, facades, routes) must keep not
  seeing it, and `mesh` answers `None` for it. Only two readers measure a
  void, and only for an object named in the request: the proximity
  service's view `AxiolidProximityService::measuring_voids` (sharing the
  geometry, as every clone does; `body` and `fidelity` resolve the void there,
  an unmeasured void is `Unavailable`, a bodiless object without one stays
  `NoBody`; `face_distance`, `height_above` and `drainage` read fidelity
  through the service so a void's is its own) and the vertical extent
  service's vertical and directional extents (thickness, faces and edges
  still refuse a void as bodiless). `body_note` adds `;void:<object>`.
  `tests/voids.rs` pins both views, containment, the unmeasured void and a
  tessellated one.
- `src/certified_extent.rs` (#393) reads a body's elevations from the
  geometry graph a host meshes (`certified_vertical_extent`), whatever its
  plan profile: an extrusion whose local x and y axes have no vertical
  component after the composed placements (exactly zero, never within a
  tolerance) spans its caps, reached; a difference (walked along its
  subjects, never nested) lies within its subject's and an intersection
  within its operands', neither reached; a union or collection spans its
  members' hull. An extrusion whose profile plane is tilted (#475) lies in
  the box of `u * x + v * y + 0..=along` over its profile's box (a
  rectangle or ellipse about its origin, a circle, polyline contours,
  their placements and collections), outer only, never reached; a section
  family, a centre line or a curved contour segment states no box. A
  triangulated or polygonal mesh, or a B-rep with no curved edge or face,
  spans the vertices its faces use, placed, reached. Each elevation is
  widened by `ROUNDING_ULPS` of its magnitude. Everything else refuses
  with the reason (a revolution, a swept disk, a tapered extrusion, a
  primitive, a curved B-rep), and the body keeps its deviation-widened
  extent. Add a family only where its elevations
  are stated exactly by the construction; never read them from the mesh.
  `difference_subjects` (#401) lists the subjects a difference chain lies
  within, outermost first, each with the placement above it (instances
  and one-member collections walked, a difference's left operand
  followed); a host encloses a refused body in the first it can measure
  (`with_unmeasured_enclosure`). Never follow anything but a difference's
  subject: an intersection, union or clip ends the walk.
- `src/exact_boundary.rs` builds a body's exact solid from the Axiolid
  geometry graph a host meshes (`exact_boundary`), and
  `AxiolidGeometry::check_exact_boundary` compares its extent with the
  registered mesh. Instance placements (single-child collections looked
  through) are composed into one transform and applied once with
  `ExactBRep::transformed` (axiolid-brep 0.3.3, axiolid/kernel#223) to the
  solid built in its own coordinates: an extrusion
  (`extrude_profile_exact`; against the profile normal it is built along
  it and mirrored in the profile plane, a hollow circle goes as its
  contour), a revolution (`revolve_profile_exact`) or a disk swept along
  one segment or arc (`swept_disk_along_*_exact`; the directrix read by
  axiolid-mesh-compile's public `exact_directrix`, 0.3.8,
  axiolid/kernel#230, as its compilers read it; never re-implement that
  reading here, and refuse an `ExactDirectrix` form not yet known).
  An oblique extrusion of a profile with arcs is built by the kernel with
  exact elliptical-cylinder walls (axiolid-construct 0.3.17,
  axiolid/kernel#280); an oblique ellipse and a direction in the profile
  plane are refused by the kernel by name (#281). A difference with such
  an oblique round operand is exact since axiolid-mesh-compile 0.3.19
  (#287; `tests/exact_boundary.rs`
  `a_difference_with_an_oblique_round_opening_is_exact`, upward and
  downward, against the closed-form volume). Never guard extrusions
  here before the kernel is asked (#317).
  Every other node, a scale or shear, and every kernel refusal
  refuse with the reason; never approximate a placement, an ellipse or a
  sweep. The extent is computed in closed form from the construction and
  the transform (support functions of the section, cosine ranges over
  revolution and arc angles); keep it so, never from sampling, and keep
  the reflection of a downward extrusion in both the solid's placement and
  its extent. `tests/exact_boundary.rs` checks every family against the
  kernel's own mesh of the same graph, the exact volume and certified
  distances against closed forms.
  A difference (openings, `IfcBooleanResult`) or a clip by a half-space,
  bounded or not (`IfcBooleanClippingResult`, axiolid/kernel#234), is built
  by `ReferenceExactCompiler::compile_exact_with_report`
  (axiolid-mesh-compile 0.3.13), first with `Tolerance::ZERO` and only on a
  refusal with `Tolerance::METRE`. Keep that fallback: a contact that holds
  only up to rounding (a flush window in a turned wall, a round hole
  touching a turned beam's flange, #243/#249) needs a reading within
  tolerance, which the kernel refuses at `Tolerance::ZERO`
  (`BooleanError::ToleranceExceeded`, axiolid-brep-boolean 0.1.5, #251).
  An empty `BooleanReport` (#236) is the exact boolean of the
  operands as given: the body is exact. A non-empty one perturbs the
  `ExactBody` by the reported linear magnitude plus the angular one over
  its extent, never less than its rounding; non-empty is the test, never
  a magnitude above zero (a reading within tolerance may report a zero
  magnitude), so `Decided::perturbed` carries
  `!report.is_exact()` and `ExactBody::is_exact` reads that flag, not the
  perturbation. Never register such a body as exact, never drop the
  perturbation from a certified distance (`certified` adds it), never
  certify a plan overlap or a surface distance on it. Either way the
  boolean merges constructed points closer than its rounding floor
  unreported, which the compiler's report states
  (`BooleanReport::rounding_floor`, axiolid/kernel#244, mesh-compile
  0.3.12: `2^-40` of the largest coordinate of any boolean's or clip's
  operands beneath the body, as the kernel reads it). Never mirror the
  kernel's factor or extent reading here; read the floor. The body
  carries booleans times that floor (the per-boolean count is ours: each
  boolean of a chain may merge points within it) as
  `ExactBody::rounding_metres`, which widens every certified
  distance (`widening_metres`) and plan-overlap gap but leaves the body
  exact. It is far above the `16 ε` witness rounding, so never drop it. A
  boolean item's extent is its edges' (`edge_extent`: faces on planes and
  cylinders take their extremes on edges, arcs by cosine ranges), its
  innermost subject's (`Shape::Placed`) only where another surface or edge
  family appears, so a clipped wall's extent is its ridge's. A collection
  of several solids becomes one item each
  in the body's frame, the placement above the collection kept apart
  (`ExactBody::placement`, axiolid/kernel#229); one item is placed in the
  world, as the one-solid measurements need. `tests/exact_bodies.rs` pins
  exact openings (a pipe through a window), a flush window in a turned
  wall (perturbed by its report), roof clips with a round window (a pipe
  over the slope), a bounded half-space, a column on its footing in space
  and in plan, a column over a shaft's edge, an IPE beam less a web hole
  (exact at no tolerance, #250), a root-filleted I-beam whose web hole
  touches its flange (exact under axis matrices, perturbed when turned; a
  hole half a micrometre off the flange is decided exactly at no
  tolerance, where a reading within tolerance would be refused by name)
  and the fallbacks.
- `src/ground.rs` serves the bodies a host names as ground (its sites', #607)
  as the finished terrain: upward faces only, in model coordinates, accurate
  to the body's deviation along the slope. Built on the first question, so a
  body left out of the run is noticed then.
- `src/guard.rs` implements `GuardService`: barriers, landings and climbing
  aids around a walking surface's edge. Proximity is footprint-to-footprint,
  never vertex-to-vertex. Every ring of the plan outline, openings
  included, is split into stretches with the same bodies at the same height,
  each a `GuardEdge` (#604); `src/guard/along.rs` finds, per segment, where
  each triangle is within a reach and the least height it keeps there
  (concave, so decided at the ends) and takes the upper envelope. Never
  merge a body's stretches into one interval. Each stretch says what surely
  stands there and, where a body is curved or unmeasured, what may
  (`GuardEdge::at_most`): bodies shrunk and grown by their deviation and the
  surface's, unmeasured ones anywhere in their certified boxes. Only an
  admitted body without any box refuses the whole request (#605). The
  climbing aids of a barrier are one list every edge it reaches shares
  (`Climbables`, #691): never copy them to an edge. A segment looks only at
  the bodies and faces within reach of it (`Local::apart`, `Local::near`); a
  landing's width alone reads the whole body.
- `src/barrier.rs` answers `measure_barrier` (#628, #623): one barrier told
  apart into straight runs (`barrier/runs.rs`, along its own edges, never
  along the coordinate axes) and seen from the side. `barrier/free.rs` finds
  the largest ball: the lower bound is the disc free in the projection along
  the run, the upper the ball free in space with its middle in the plane of the
  run. Never report one without the other, and never narrow the upper one by
  sampling: a square of places is only left out by a bound over all of it.
  A part without a surface or material is a `BarrierGap`, never skipped.
- `src/local_height.rs` answers `measure_local_heights` (#623): the overlay of
  the upper faces and those beneath, linear over each piece, so its bounds are
  read at corners. Tessellated bodies are refused.
- `src/plan_span/farthest.rs` answers `measure_farthest_place` (#639): over a
  triangle the distance to one convex piece is greatest at a corner, so the least
  of those over the pieces bounds it from above; never sample a region for its
  farthest place. Round blockers the map's starts stand on each source's front
  and widen the lower bound by half their spacing.
- `src/narrow_way.rs` answers `narrow_ways` of the driving service (#633): the
  free plan is built twice, from what is sure and from what may be, and once
  more for every set of the possible objects; never answer from one of them where
  they differ. `narrow_way/shape.rs` takes a plan apart exactly, without
  sampling: every circle that touches both sides of a way, the cuts between the
  points it touches, and the widest links between the pieces. The widest circle
  only prunes the search, so it must stay an upper bound.
  `the_widest_ways_are_those_a_grid_finds` holds it to a grid; run it with more
  seeds after changing any of this.
- `src/free_space.rs` implements `FreeSpaceService` for clearance, placement (#423: `assess_clearance` and the placement scene set aside every unmeasured obstacle and refuse once with `UnmeasuredObstacles`, naming each with the host's reason; a clearance leaves one out only through `unmeasured_misses`, its bound or enclosure grown by the deviation strictly apart from the volume, and a measured blocker is reported first; never refuse on the first)
  and free area. `find_placement` builds the scene (scope footprint, and each
  obstacle's `walkable::band_footprint` in the open band from the scope's
  floor up by the shape's height, never its whole projection; built once
  per service and band, cached by obstacle and the band limits' bits,
  since spaces on one floor share obstacles and a large one's footprint
  can take the overlay minutes) and hands it to
  `src/placement.rs`: the configuration space by Minkowski erosion and sum
  with the convex rectangle, one-sided disc morphology for circles, angle
  interval search for `Any` (`Scene::free_for`: the scope eroded less the
  obstacles summed, or, past `OBSTACLE_SUM_POINTS` corners, the scope less
  the obstacles eroded, #359: summing a floor's wall network outgrew 12 GB
  on m14; keep the threshold so smaller scenes stay bit-identical. The
  eroded path also admits centres where the shape only touches an
  obstacle, so it only widens what an absence must rule out, and its
  witnesses rely on the overlap check below; the difference is taken once
  per scene, `Scene::clear`). A circle takes the same eroded path past
  `OBSTACLE_SUM_POINTS` (#393: dilating the obstacles by exact arcs was
  most of a large model's search), `erode_inner` for witnesses and
  `erode_outer` of the room less the sure obstacles for an absence; keep
  the threshold so smaller scenes stay bit-identical
  (`tests/placement.rs`
  `a_circle_among_many_obstacle_corners_is_decided_both_ways`). A placement scene is a
  derivation of the check's store (`free_space/scenes.rs`,
  `PlacementScenes`, #408), read through the thread's current store
  (`DerivationStore::derive_current`) by `find_placement`,
  `estimate_largest_disc` and `circulation_map` alike: built once per
  check for every rule and thread. `SceneKey` holds everything a scene is
  built from: the service's `Measuring` state by address
  (`derivations::Over`), scope, merged scopes, obstacles (interned per
  service, `Lists`, so a key compares them by address), swept doors by
  their sectors' bits, band and tolerance bits and the precision class
  (`axioval_engine::Precision`, #438: Exact for every request; a Fast key,
  `SceneKey::at`, builds the bracketing morphology of `floor_scene` in the
  overlay's fast mode within its budget and carries the greatest
  `Region::excess` it reported, `KeptScene::excess`); never
  the shape's footprint, domain or reach, which are set on a copy. Bump
  the revision of `PlacementScenes::VERSION` whenever a key could build
  another scene, and extend `changing_any_input_of_a_scene_changes_its_key`
  (a `KeyCompleteness` test, #439; the architecture gate requires one per
  kind) with any new input, by `changes_value` wherever the fixture can
  show it. A scene keeps what its searches took (`Derived::keep`:
  clear parts, discs, simple and coarse regions, found regions) and states
  its bytes again (`DerivationStore::resize`); `KeptScene::keep` keeps
  only regions whose excess the scene's class holds (`Precision::holds`):
  never keep a fast result (the circle search's disc morphology) with an
  Exact scene, and never key a scene's class anywhere but `SceneKey`. Scenes are read through
  `FreeSpaceServiceHandle` alone (`read_through`, #440), so the run
  releases them after the last rule that may ask the free-space service;
  a new service reading scenes is added there, or its rules rebuild them.
  `AxiolidFreeSpaceService::with_reuse(false)` keeps no scene, footprint
  or column, for the determinism gate (#441); every answer must stay the
  same either way. A scene's obstacles' band footprints and sure columns
  are derivations too (`free_space/obstacles.rs`, `BandFootprints` and
  `SolidColumns`, #443), keyed over `Measuring` by address, the obstacle,
  which of its meshes is measured (`Body`: its own or its host's
  enclosure), both limits' bits and the class; `Measuring` keeps nothing
  but its interned obstacle lists.
- **No service keeps a cache of its own** (#443, ADR 0006 "Adapter caches
  on the store"). What a service measures of its geometry for more than
  one request is a derivation kind keyed over the service's state by
  address (`derivations::Over`; a service whose keys need its state holds
  it behind one `Arc`: `Measuring`, the derived relationships' `Declared`,
  metric routing's `Routing`): the space service's `PlanFootprints` and
  `SharedPlanAreas` (`space/areas.rs`), the proximity service's
  `BodyShells` and `UnionVolumes` (`proximity/kept.rs`), the derived
  relationships' `SpaceBodies`, `DerivedEdges` and `IntersectingPairs`
  (`derived_relationships/kept.rs`, which measure intersections through
  `AxiolidProximityService::over`, sharing the geometry), and metric
  routing's `PreparedRoutes`. Each has a version naming its kernels, a
  precision class, a `KeyCompleteness` test and `read_through`. Only an
  index of the geometry itself stays with a service (the space service's
  enclosing extents); a new cache is a kind, or is recorded as such an
  index.
  `Scene::inscribed` (#400) estimates the largest disc of each clear
  part in floating point (`placement::inscribed_disc`, the pole of
  inaccessibility over at most `INSCRIBED_CELLS` cells), kept with the
  scene; `estimate_largest_disc` answers it through
  `placement::searched_radii`. It is a hint only: `circle` asks the
  absence first where the witnesses' clear part holds no disc of the
  radius, and the witness after an absence not proven or refused, so the
  answer is the witness-first one (`placement::tests`
  `a_circle_asked_absence_first_gets_the_verdicts_of_the_witness_first`);
  never decide a verdict from the estimate. The circle search asks
  first over regions simplified on the side it may use them
  (`placement::simplified`, `Scene::simple`: corners within
  `SIMPLIFY_WITHIN_METRES` of their neighbours' chord cut off for a
  witness's clear part and the sure obstacles, filled for the absence's
  clear part and the obstacles, each checked on its side by the overlay,
  and none where it would keep more than three quarters of the corners,
  counted before it is built, #435: building and checking it cost 12 s
  at 50,000 corners for 16 fewer),
  and again over the regions as built only where that is undecided or
  refused; a disc morphology's cost grows faster than the edges,
  sub-millimetre ones included. Every disc morphology of the circle
  search (and `reaching_disc`) takes `placement::FAST`, the overlay's
  fast mode with a 1 mm budget (#414, 0.3.18): it keeps the side asked,
  so inner stays inner for witnesses and outer outer for absences; never
  use a fast result on the other side, nor read a distance from it
  without adding `Region::excess`. A region past `MORPHOLOGY_POINTS`
  (200,000) corners is refused by name (#394), never eroded; it is a
  safety net (#402, #414, #435, #445, #455), not a cost model, so raise it only
  with timings of a hole lined by dense teeth and of a room toothed along
  its walls, the whole search and each erosion by discs up to the room's
  half width (timings in `docs/src/performance.md`).
  Every disc erosion of the circle search goes through `eroded`, which
  builds none where `narrower_than` shows the disc wider than the
  region's convex hull (both sides empty, the step still charged); keep
  its margins (the 64-gon's apothem, the fast budget, the overlay's
  margin, `KNIFE_EDGE_METRES`). `Scene::clear` takes one difference for both
  sides where the room is the scope and every obstacle sure, and
  `Scene::fits` asks no intersection where every obstacle's box lies
  `APART_METRES` from the witness's. Keep the pole first, which
  needs no morphology. `any_rectangle` takes its first interval
  witness first, as it always did, then may end the search over every
  angle at once (#371): `Scene::fits_nowhere` (the clear part eroded by an
  octagon inside every first interval's shrunk rectangle, less
  `KNIFE_EDGE_METRES`, is empty) proves `Nowhere`, and no witness at any
  angle together with `Scene::fits_somewhere` (the rectangle at the
  period's end, grown by the margin, fits clear of the sure obstacles, so
  the depth-first descent towards it is never pruned) spends the budget.
  Later intervals take the absence first. Keep the first interval as it
  was: its refusals are what m14's not-evaluated outcomes rest on, and
  `placement::tests` compares the search with the one before it.
  Rectangle proofs are asked first over `Scene::coarse` (#427): the sure
  obstacles simplified from inside by `COARSE_WITHIN_METRES` (1 mm) for
  an interval's absence (`Scene::surely_absent`, summed or eroded as
  `free_for` would) and `fits_nowhere(true)`, the obstacles from inside
  for `fits_nowhere(false)`, the sure ones from around for
  `fits_somewhere`; each only where it keeps at most three quarters of
  the corners, and the exact proof follows wherever the coarse one
  leaves anything. Never seek a witness over a coarse region: found
  centres are reported to the bit. `Scene::found` keeps `free_for`'s
  regions by the shape's corner bits (`FOUND_POINTS` corners at most,
  kept with the scene), so the searches of one space over one scene
  share them; `placement::tests`
  `a_furnished_room_is_searched_as_over_the_regions_as_built` compares
  both with the search over the regions as built. `Scene::found` also
  keeps the coarse proofs' centres (`Centres::Coarse`, `Centres::Around`),
  and `Scene::searched` keeps every `any_rectangle` asked of the scene by
  its sizes' bits, reached pieces and starting `WorkState`, with its
  verdict and ending state (#427): asked again, it is taken as it ended
  (the bracket of the largest rectangle asks one size several times).
  Never key it by less: a search's steps depend on all three. After the
  first interval, without a reach, `angle_search` learns within one
  search (`Learnt`, never kept with the scene, so a verdict never depends
  on earlier searches): centres where an absence's shrunk rectangle
  stands with `STANDING_MARGIN_METRES` to spare (`Scene::stands`, a
  floating-point edge test against the room and the sure obstacles, no
  overlay), the coarse centres' own candidates, and centres among the
  sure obstacles simplified from around (`Scene::stands_somewhere`) show
  an absence unprovable without its Minkowski steps; and an interval
  whose shrunk rectangle has no witness centres holds no witness at any
  rotation, so none is sought in it or below (`Learnt::bare`, tried only
  under a parent with an empty witness region, backing off eightfold
  after a miss). Each decides only what the spared step would have:
  never let one decide an absence *proven*, never seek or report a
  witness from anything but `free_for` over the regions as built, and
  keep the first interval as it was. A spared step is not charged
  (`Work` bounds what is built); `placement::tests`
  `an_angle_search_learning_within_itself_decides_as_before` compares
  a search running out of its intervals, and its neighbours, with the
  search before #371.
  Every rectangle step (`free_for`, the coarse proofs, `reaching`) and
  the path's disc morphology (`circulation::eroded_free`, shared by
  `reached` and circulation maps) is charged to `Scene::work`
  (`planar::budget::Work`, #434) before it is built: its pairs of
  meeting edge boxes (`minkowski_cost`, `disc_cost`, `overlay_cost`),
  refused past `POLYGON_PAIRS`, `DISC_PAIRS` or `OVERLAY_PAIRS` per step
  and past `SEARCH_STEPS` steps at those budgets per search, by name.
  `Work` is never kept with a scene; a kept region is charged as it was
  built (`Scene::found` keeps each region's steps, `charge_once` the
  clear and coarse parts, and `charge_clear` the clear part behind a
  kept largest disc or simplified region, #441), so a search's verdict
  never depends on the searches before it. A cheap proof refused by the budget is no proof,
  never a cached `None`. Never call a Minkowski or disc operation on a
  scene's regions without charging it; raise a budget only with timings
  and peak memory (`placement::tests`
  `a_hall_crowded_with_tessellated_tables_is_refused_within_the_budget`).
  Witnesses are re-verified by direct overlap;
  `NoPlacement` needs the shape shrunk by `KNIFE_EDGE_METRES` (plus the
  rotation margin) to fit nowhere, so a fit by contact refuses. Never drop a
  margin or return `NoPlacement` from an undecided interval. Only the scope's
  own floor is searched (merged scopes must share it, and then no support
  is answered); other supports refuse. Obstacles are clipped to the
  request's `effective_band`. A frame-offset domain is a `Window`: witnesses
  from the box as computed and filtered by the contract's `contains_frame`,
  absence proven against the box grown by `KNIFE_EDGE_METRES`; never prove
  absence against the ungrown box. Witness candidates include slab
  midpoints, so a free region with a hole always offers interior points.
  Swept door sectors (`swept_rings`, `SWEEP_SEGMENTS` chords per quarter
  turn) join the scene twice: circumscribed in `Scene::obstacles`, which
  witnesses avoid, inscribed in `Scene::sure`, against which absence is
  proven; never prove absence against `obstacles` or find a witness
  against `sure`.
  An entrance reach (`Scene::reach`, built by `circulation.rs`'s
  `reached` as a map's contacts are) limits centres to where the shape
  meets the surely reached pieces (Minkowski sum, `dilate_inner` for a
  circle), re-verified by overlap with the shape or a circle's inscribed
  polygon; absence misses the possibly reached ones for the shape grown by
  `KNIFE_EDGE_METRES` (`dilate_outer` of the radius plus it). Never verify
  a reach with the circumscribed polygon.
  Tessellated scopes and obstacles are bracketed by their chord deviation
  `d` (#302): witnesses avoid the band footprint over the band widened by
  `d`, grown by `d` (`dilate_outer`); absence is proven against the sure
  core (`walkable::solid_column`, a column of height `2d` a deviation above
  the band's bottom, less the boundary's shadow within it, eroded by `d`);
  the scope is `Scene::scope` eroded and `Scene::room` grown. Never prove
  absence against the grown footprint or witness against the core. A body
  `VerticalBounds::clear_of` the band (certified by `with_extent_bounds`)
  occupies nothing. The morphology runs in a frame at the scope's corner
  (`Region::translate`): at georeferenced coordinates the overlay refuses
  its own slivers (`ZeroArea`). `Search::Undecided` with anything bracketed
  is `ApproximatePlacement` naming what is known only so well (`known_within`), never a verdict; the locator names the
  bracketed bodies (`within_deviation`). A tessellated scope's floor is
  uncertain by its deviation unless the host certifies its extent
  (`with_extent_bounds`), so the slab whose top is that floor may reach
  into the witness band and the search refuses; never narrow the floor
  from the mesh alone (`tests/tessellated_placement.rs`
  `a_curved_room_on_a_slab_is_decided_only_over_a_certified_floor`).
  Obstacles bounded rather than measured (#401, `Scene::bounded`) join
  `Scene::obstacles` within their bound and never `Scene::sure`: an
  unmeasured body with an enclosure (`AxiolidGeometry::enclosure`, the
  band footprint of its solid over the band widened by its deviation,
  grown by it; left out where its vertical bounds keep it out of the
  band), and a measured mesh whose band footprint or sure column is
  refused while some piece is open (`band_refusal` mirrors the calls
  `floor_scene` makes, after the room-box skip, so far obstacles still
  cost nothing): the hull of its vertices (`planar::enclosing_hull`, which
  drops a point only where its turn is certainly not left, grown by a square of half side
  `d + 16 ε |coordinate|`, at least `HULL_GROWTH_METRES`; the vertices'
  box where the overlay refuses the hull's ring), with only its closed
  pieces' footprint or core in `sure`. A refusal on a mesh whose pieces
  are all closed still refuses. `Search::Undecided` with anything bounded
  is `Unavailable` naming the bounded obstacles, and every locator adds
  `free_space::within_bounds` (`:bounded-not-measured=`). Never prove an
  absence against a bound, and never bound an obstacle with no enclosure
  or no open piece (`tests/tessellated_placement.rs`
  `an_open_shell_is_a_possible_obstacle_within_its_vertices_hull`,
  `an_unmeasured_obstacle_is_a_possible_obstacle_within_its_enclosure`).
  This bracketing is the clearance rule of #393: a witness stands when
  its clearance to every tessellated body exceeds that body's deviation
  (a box of the deviation, which holds its ball), so curved furniture
  with room to spare decides (`a_large_room_with_curved_furniture_holds_a_shape_with_room_to_spare`);
  a body touching the band (a tessellated slab whose certified extent is
  unknown, under the floor) has no clearance and still refuses.
  Scope footprints are `placement::bracketed_footprint` (#377): a projected
  triangle the overlay refuses (`refused_ring`: an upright wall whose top
  corners lie some ulps off its bottom ones in plan, `RepeatedVertex`;
  its corners are not one point, so no exact cleaning removes it) is left
  out of `Scene::scope` and joins `Scene::room` as a box along its longest
  edge grown by `SLIVER_MARGIN_METRES`; never drop it from the room or add
  it to the scope. `containment.rs` brackets its scopes the same way
  (`Inside` against the kept shadows, `Outside` against them and the
  boxes), and so does `circulation.rs`'s `subject_footprint` for entrances
  and components (grown from inside from the kept shadows, from outside
  around the boxes).
  A ring a few times wider than the overlay's tolerance passes its tests
  and still fails a union (`SelfIntersection`: its corners snap onto each
  other's), so `placement::sliver` takes every ring within
  `SLIVER_WIDTH_METRES` across its longest edge, not only the refused
  ones; and `placement::bracketed_rings` splits the trapezoids of an obstacle's
  band footprint the same way (the strips a curved upright face leaves,
  #377): its sure rings leave them out, its possible rings box them (a
  tessellated body's core is its section inside less its shadow around).
  The overlay refuses a thin box skew to its grid at a width that
  depends on the skew, so `placement::sliver_box` doubles the margin from
  `SLIVER_MARGIN_METRES` until the box is taken on its own, and refuses
  the footprint past `KNIFE_EDGE_METRES`.
  Placement evidence cites the scope's source. Clearance tests each obstacle's solid
  against the volume's prism shrunk by `CONTACT_TOLERANCE_M`: a triangle
  meeting it (band-clipped, then plan separating axes) or the centre inside
  (winding number) obstructs. Never go back to testing height range and
  plan outline separately: an L-shaped body satisfies both from different
  parts. Obstacles whose box reaches the prism must be closed, consistently
  and outward wound, or the request refuses.
- `measure_free_floor` (#391, `src/free_space.rs`) builds the placement
  scene with `floor_scene(.., Some(&mut taken))`, which keeps each
  obstacle's and swept door's possible and sure footprint apart
  (`Taken`, world coordinates). The area is `scope − obstacles` from below
  and `room − sure` from above; an object surely takes floor where its
  sure footprint shares more than `AREA_EPSILON_M2` with `scope`, possibly
  where its possible one shares more than `POSSIBLE_FLOOR_M2` (1 mm²) with
  `room` eroded by `KNIFE_EDGE_METRES` (so a wall flush with a scope,
  bracketed around its slivers, takes none). Never compare the sure footprint with `room` or the possible one
  with `scope`. `tests/free_floor.rs` pins a furnished room, a
  tessellated column and tessellated wedges with a corner an ulp off its
  chord, which overlay 0.3.16 refused as `ZeroArea` (#415,
  axiolid/kernel#331; measured again since 0.3.17).
- `src/circulation.rs` answers `map_circulation` for the free-space
  service: the placement scene's free area, pieces from `erode_inner` less
  `dilate_outer` (proof of connection), possible pieces from `erode_outer`
  less `dilate_inner` for half the width less `KNIFE_EDGE_METRES` (proof of
  separation; never drop the margin, or a gap exactly as wide as the path
  snaps shut and reads as blocked), contacts by footprints grown with the
  matching one-sided dilation, and `axiolid_route::skeleton` per piece.
  Merged scopes and a band start come from the request through
  `floor_scene`, as for placement.
  The skeleton is called directly (axiolid-triangulate 0.3.1 carries the
  fix for axiolid/kernel#190); a piece whose skeleton the kernel refuses is
  unmapped, never guessed. Half widths are distances to the free area widened by the grid
  snapping. Swept sectors are in the scene as for placement: pieces avoid
  the circumscribed polygons, possible pieces the inscribed ones, and a
  half width runs from the free area less the former to the free area
  less the latter.
- `src/containment.rs` answers `assess_containment` for the free-space
  service: the overlay difference of the footprint's bounds (the exact
  rectangle, or a cylinder's inscribed and circumscribed 64-gons) less the
  scopes' projected triangles, so the part outside is measured directly
  rather than as a small difference of two large areas, which rounding could
  push past the area epsilon for a box flush with a wall. A scope without a
  mesh or tessellated refuses.
- `src/space.rs` implements `SpaceService`: seven independent space
  measurements over storey-assigned, role-tagged geometry. A cap, boundary
  or overlap request naming its elements replaces the declared default,
  and an unmeasured requested element refuses. Unmeasured objects refuse a
  space's measurement only where they could change it (`complete_near`:
  the aspect's candidates one of whose host-declared boxes,
  `with_unmeasured_bounds`, meets the space's extent, its plan extent for
  boundary gaps, its cap plane for caps), and the refusal names them
  (`SpaceError::Unmeasured`). One without a bound may be anywhere and
  refuses every space; never place it by its storey, which bounds nothing.
  Unallocated regions still refuse for any unmeasured declared object,
  and by name (`TESSELLATED_REGIONS`, #454) beside any tessellated storey
  body: a region's area is a point and a deviation can join or part
  regions; never read them off the mesh without an interval contract and
  a check that no two boundaries lie within `2·d`. A boundary point is
  covered by its distance from a body's projected triangles (`stands_on`,
  #559), never by the triangles' sign test alone: an upright face projects
  to a segment, whose three signs are zero for every point in line with it. Support counts read no
  body and never refuse. Unallocated regions are the
  polygons of each storey's floor footprint less its spaces' footprint, one
  per connected region, each relating the bodies its rings touch.
  Duplicates, overlaps and cap coverage measure plan areas as clash pairs
  do (#210, #217): `plan_area` and `shared_area` are
  `planar::bounded_footprint` and `bounded_plan_overlap`, `[lower, upper]`
  with the refused slivers' area (only slivers whose box meets the other
  footprint's). A decision is taken only where both ends agree (`contains`
  for duplicates and the containment class, `SpaceOverlap::reading` at the
  request's contact width and the dust floor for overlaps), else `SpaceError::Refused`; a reported area may not
  move by more than `planar::snapping_area` of the space's footprint; a
  cap covered past its area within that snapping is the whole area
  (`within_rounding`). A partial overlap higher than the width whose upper
  area reaches `OVERLAP_AREA_EPSILON_M2` carries a `PlanDepth` from `plan_depth` (#425): the disc-area
  shortcut, then `planar::morphology` erosions at half the width of the
  shared region (inner non-empty: deeper; outer empty: not; else refused);
  never read it without the budget. Never default a refused plan area to zero (a zero
  area read "not mutually contained" and passed duplicates), and map every
  overlay refusal to `SpaceError::Refused(overlay_refusal(..))`, never
  `Unavailable`. Spans and heights are checked before any overlay runs, so
  a pair they rule out never refuses, and so is the plan box
  (`beside`: enclosing extents grown by the chord deviation): a
  candidate apart from the space is never measured, so a footprint the
  overlay refuses elsewhere refuses nothing here (#304). Each object's
  footprint (`footprint`, its `plan_area`) and each space and
  candidate's shared area (`shared`, in that order) are measured once per
  service and kept with their refusal (`Memo`, #371), never per space or
  aspect: a large model's overlay time was the same footprints again for
  every space beside them. Keep every entry a function of the bodies it
  names alone, and keep the order in which a loop asks for them, since
  the first refusal is the answer. Tessellated
  spaces and candidates are bracketed by their deviation (#305): vertical
  bounds from `AxiolidGeometry::vertical_bounds` (mesh ± `d`, narrowed by
  certified extent bounds), plan areas widened by `deviation_band` (per
  outline edge `2·d·ℓ + π·d²`, clipped to the other footprint's box);
  clear height and cap coverage are intervals (`try_bracketed`),
  duplicates decided only where both ends agree; an overlap of a tessellated
  pair is stated with its height and area bounds, its depth measured at the
  contact width less and plus `2 d` (`depth_within`) and its containment
  within them (`holds`), and refused where it reads undecided (a thin one is
  contact only at the space's floor or ceiling, `clearance`: never pass a
  plate in mid-air (#564; run
  `an_overlap_known_within_bounds_is_read_as_the_true_bodies_is` with
  `AXIOVAL_SWEEP=60000` after a change); a boundary point within a deviation of a
  tessellated outline refused (`SpaceError::Approximate`, naming both and their deviations). `tests/space.rs`
  pins a room with a leaning face (`leaning_room`) in all three aspects.
  `projected_polygons` winds each triangle by its area about a vertex
  (`triangle_area`), and `ring_area` sums about a ring's first vertex too:
  a sum over the raw coordinates swamps a thin ring's area at
  georeferenced coordinates and flips its winding (#304), as the overlay
  decides it about a vertex since 0.3.11 (axiolid/kernel#274). Hull fan
  triangles go to the overlay only through `kept_fan_triangle` (area
  above `f64::EPSILON` and not refused by `refused_ring`): their area no
  longer rounds a sliver between two hull corners a rounding apart to
  nothing, and the overlay refuses the whole soup for one
  (`RepeatedVertex`). `tests/space.rs`
  `spaces_far_from_the_origin_beside_a_curved_one_are_measured` pins a
  room and a round-cornered hall at (600 000, 5 600 000), turned.
- `src/envelope_membership.rs` derives envelope membership: an object bounds
  the envelope when its plan footprint meets a bounding space. The bounding
  spaces are the request's (the rule's selection), never host-declared; a
  bounding object without a mesh and without certified boxes refuses the
  derivation by name (`Unbounded`). Declarations are plain `ObjectId` data,
  so this stays a geometry adapter. Each object is read against the region
  within `CLEAR` of it only (#509; the module's notes hold the bound
  argument): triangle by triangle against the indexed outline
  (`envelope_membership/region.rs`), never through an overlay of the
  object's own footprint, which took minutes for a grating, except where
  slivers alone decide. The region is the whole plan's: never derive one
  storey alone, which answers another question where outlines differ. A
  bounding object not known exactly is an `Open` shape; an answer beside
  one uses only what holds for every region from `Plan::certain` up. The
  sweeps in `envelope_membership/tests.rs` hold it to a lattice count and to
  the whole region's overlay; run the ignored long ones after changing a
  bound. Where the request states spaces, an outline is the building's only
  where the host's separating elements line it
  (`envelope_membership/lining.rs`, #535): never answer 0 or 1 from a loose
  stretch, and never treat a lining, covering or slab alone as such a wall.
  Building elements alone decide no separating or bounding element (#539);
  beside spaces they only decide what the spaces alone leave open
  (`beside_elements`).
- `src/plan_area.rs` implements `PlanAreaService`: footprints and footprint overlaps from the plan overlay. A tessellated mesh widens the area by `2·P·d + π·d²`; never report it as a point. A declared group (`with_group`) measures the union of its members; a member without a body, an unmeasured member or undecided membership refuses, never zero. An uncovered area brackets the grown cover between an inscribed and a circumscribed 16-gon (growth by `r − d` and `r + d` for a tessellated cover), handed to the overlay as triangles (`clustered_fan`: a fan per corner's run of hull vertices and one over the runs' ends, so few edges are as long as the shadow): its ring check refuses a vertex on the line through a non-adjacent edge. Past the overlay budget (#419: the edge pairs, or the kernel's refusal past the overlay memory budget, #433) it is measured over the united footprints (`united_cover`: the cover's union grown edge by edge, `planar::grown_region`, by `δ = OVERLAY_SNAP` of the largest coordinate less for the sure part and more for the possible one, both moved by twice the subject's `snapping_area`, locator `;united`); past it there too it refuses with the budget's reason. Never fall back to anything unbounded. Never use the 0.3.0 overlay's `Region::dilate`, whose side of the true offset is unstated. `measure_footprint_outline` is the outer rings of the overlay's union of every requested object's plan triangles (groups through their members, holes left out), with the largest chord deviation; nothing to trace refuses, never a bounding box. A footprint the overlay refuses for corners rounded apart is measured over settled ones (`plan_area/rounded.rs`, #540, whose module comment states the bound): the rounding is part of `Footprint::deviation` and named by `Footprint::rounding`; never present it as exact, and say `Footprint::inexact()` where an inexact footprint is refused.
- `src/elevation.rs` (internal) answers `measure_elevation_cover` for the plan-area service in the request's `(s, z, t)` frame: a cover body counts by its surface clipped to the subject's widened depth slab plus its cross-sections at both slab faces (the even-odd fill of the surface beyond each face, projected; never the clipped surface alone, which loses a body passing through the slab), grown exactly by the rectangle's Minkowski sum (edges swept over it); a frame covers by the convex hull of its members' projections. Tessellation and an axis off the coordinate axes (rounding) are bracketed: less growth and a narrower slab for the sure part, more and wider for the possible, the subject's band on both ends; a growth under the uncertainty drops to zero in that direction and the sure part loses its outline's band.
- `src/region_cover.rs` (internal, #625) answers `measure_region_cover`: in plan, or in the frame of each plane of the subject's faces, the uncovered area is `|A n (B u C)| - |A n C|`, overlaps of the bodies' own triangles; never overlay a region already cut. Planes are told by how far corners lie off them, never by a sliver's normal; a facing face tilted up to 10° widens the upper bounds. `between` cuts covers by `elevation::slab`. Corners a turned frame rounds apart are settled only when the overlay refuses them. A tessellated subject or other refuses between faces.
- `src/plan_span.rs` also answers `measure_rectangle` with the overlay's exact calipers (`minimum_area_rectangle`, axiolid-overlay ≥ 0.3.2): a tessellated footprint is `Unproven`, several least-area orientations `Tied`; the kernel's `error` widens centre and half extents and turns the axes by `asin(e / (L − e))`, except along the coordinate axes, where the extremes are recomputed exactly. That computation is `least_area_rectangle`, the crate's one rectangle: sections and the shelf layout call it too, never `minimum_area_rectangle` directly. A tie of an exact footprint is read again as corners rounded within `coordinate_rounding` (`rounded_rectangle`, #522, whose doc comment proves its bounds for any shape that near); `measure_rectangle` reads corners only (`shadow`), so no overlay can refuse it. `src/plan_area.rs` measures `measure_outside_bands` as the overlay of the subject with band hulls clipped to their shared stretch, the clip moved by `CUT_MARGIN` inwards (sure) and outwards (possible); a tessellated band member refuses.
- `src/zone_area.rs` (internal) answers `measure_zone_area` for the plan-area service: the objects' footprints united by `bounded_footprint` (slivers' area to the upper bounds), the inside measured as the overlay's intersection and the outside as its difference, each directly (a footprint wholly inside has exactly zero outside; never take the outside as the footprint less the inside). A zone stated within `a` is bracketed by its boundary band (each segment's hull grown by a circumscribed 16-gon, at least `MINIMUM_BAND`, as fan triangles through `kept_fan_triangle`): sure inside against the zone less the band, possible inside against the zone with it, the outside the other way round; a tessellated footprint widens every bound by its band, except a side no projected triangle lies on when every triangle is farther than its deviation plus the zone's circumscribed band (and `SIDE_MARGIN`) from every boundary segment (`sides`, #364): that side is exactly zero. Never read a triangle's side from one corner without that clearance, and never zero a side from the overlay's pieces alone (slivers it refuses never reach them). `tests/zone_area.rs` pins inside, a 0.3 m crossing, the accuracy, a union, an L-shaped zone with a hole and tessellated round trunks deep inside, touching and beyond the boundary.
- `src/setback.rs` (internal) answers `measure_setback`: each projected plan triangle of the wall swept along a direction by the depth (the hull of the triangle and its translate, as fan triangles, the way `grown_polygons` grows), united and less the `bounded_footprint` through `zone_area::combine`; the least sweeps the sure directions by the least depth, the most every direction by the most. The zone's parts reuse `zone_area`'s band (`boundary_band`) and the overlap intersects with the sure others' least and every other's most; a wall is overlapping where its most setback meets the subject's. Every bound widens by `band(P, d)` along the setbacks' perimeters for the largest deviation, slivers to the upper bounds. Never write polygon clipping here: every boolean is the overlay's. `tests/setback.rs` pins it.
- `src/coverage.rs` answers `measure_coverage` for the plan-area service: each effect bracketed between inner and outer regions (`Region::dilate_inner`/`dilate_outer` for grown effects; the exact visibility polygon cut to inscribed and circumscribed 64-gons; convex cells of the free region judged by the distance map with the 1-Lipschitz bound `D(g) ± ρ`, split up to `MAX_DEPTH`, undecided cells outer only; the reached cells are united by `union_soup` into a region; a `Disc` about the request's centre by inscribed and circumscribed 64-gons, decided by vertex distances alone where it holds or misses the footprint). Each source's inner region reaches the least and its outer the largest of `CoverageRequest::range_of`, never the request's one range. Effects are `Region`s, united and clipped with region operations; the trapezoids only cut the free region into convex cells. A footprint known within a deviation is a pair of regions, inside and around it (`Bounds`, `planar::bracket`, #541): inner bounds take the inner one of what lets an effect through and the outer one of what stops it, outer bounds the reverse; never mix them. Gaps the bands leave between rounded parts are closed (`joined`, `without_slits`), never those of tessellated ones. A source's centre known within `e` moves the free region and the range by `e`. An unmeasured or centreless source is an unmeasured effect, never an empty one. A request's connections (`connected`, `passages`) join the free region before the blockers are taken away, certain ones in the inner region, all in the outer; a bodiless passage joins through the void registered with `AxiolidPlanAreaService::with_opening_void`. A connection that cannot be measured is left out and keeps the upper bound at the whole footprint, never ignored. With connections, travel cells are cut from the joined region's part inside the subject only (the distance map still spans the whole joined region), so the budget is not spent on cells the clip throws away.
- `src/sight.rs` implements `SightService` with the arguments of the kernel's `line_of_sight`, searched in `src/sight/view.rs` (#515), which cuts the shadows of all blocker pieces from the target (`view/cut.rs`, #555): it must decide what the kernel does, a target flush with a blocker excepted, a convex blocker's shadow lies behind every face turned to the eye, and no sampled ray may reach a hidden target; `sight/view/tests.rs` holds all of it over invented scenes; run its ignored sweep of 20,000 when the search changes. All views of one survey share `SIGHT_STEPS`; count work (`view::Steps`), never time, and count what is kept as if built. `SightObstacles` (for hosts sampling many sight lines between two points, the sight distance along an alignment) clears a segment's reach of each obstacle by `closest_points_on_triangles` against a sliver triangle holding the segment, the deviation and `DISTANCE_SLACK`, plus the eye outside by the exact winding number, and proves a target point blocked only by `line_of_sight` Hidden over exact obstacles, aiming at a small triangle across the sight line holding the target within its stated accuracy; never prove a block with a tessellated obstacle, and refuse an unmeasured one. `measure_sky_obstruction` clips each obstacle triangle to the sector (more than `IN_FRONT` ahead; the vertical plane straight ahead for no width) and takes the greatest elevation on the clipped part's edges (ends and the one stationary point); it widens by `ANGLE_SLACK`, skips obstacles whose box lies behind the eye and refuses tessellated or unmeasured ones in front, except an unmeasured one whose certified boxes (`Wedge::highest_within`, their top faces) stay below every angle that counts (#507); never widen the angle by a bound. Never sample the elevation. Blockers apart from the box of the eye and the target are not handed over; tessellated targets in range and tessellated blockers that may matter refuse; an unmeasured blocker refuses. Never merge blockers into one mesh to decide more: occluders must stay attributable.
- `src/plan_span.rs` implements `PlanSpanService` over the plan-area service's footprints: longest diagonal and farthest span from convex-hull vertices (exact because distance is convex), centres from the overlay centroid. Tessellation widens a diagonal by `2d`, a farthest span by both deviations, a centre by `b·(R + d)/(A − b)`; a footprint no larger than its band has no bounded centre and refuses. A located centre is `Inside`/`Outside` only when farther from every footprint edge than its radius plus the chord deviation; otherwise `Undecided`. Recesses are the pockets between the outer ring and its convex hull, walked between consecutive ring vertices on the hull's boundary (vertices on a hull edge count, or a niche's mouth would be the whole wall); pockets under `RECESS_RESOLUTION` are grid rounding. Sections intersect the footprints and take their sides from `least_area_rectangle` (`Enclosing::sides`), which answers only for a unique orientation: a tied section refuses. Never bound a least-area rectangle's short side by a chord band: it is not monotone. Footprints known within a deviation (`AxiolidPlanAreaService::known`: settled wherever the corners show rounding, about a point of their own far out) take `plan_span/recesses.rs` and `plan_span/section.rs` (#541), whose module comments state the bounds: never answer them exactly, never pick one structure where the two measures of the hull differ.
- `src/support_coverage.rs` answers `assess_support_coverage` for the free-space service like `containment.rs`: every support triangle facing up (positive plan orientation) is clipped to the request's elevation band and projected, and the footprint's outer bound less those tops is `Supported` when nothing is left, its inner bound `Unsupported` when something is; a support without a mesh or tessellated refuses.
- `src/side_distance.rs` (internal) answers `measure_side_distances` for the plan-span service from `measure_rectangle` and each candidate's plan triangles: each triangle is clipped, in the side's frame, to an inner rectangle (surely in the strip: sure presence, upper bound) and an outer one (possibly: lower bound), both moved by one slack covering the centre radius, the axis error over the reach, the chord deviation and rounding; the evidence is never exact. A slack above `MAXIMUM_SLACK` refuses. A candidate whose certified box lies beyond every strip is skipped before it is read (#510); one without a box still refuses. Never drop the slack or compare a strip edge exactly: a flush wall touches the neighbouring strips, which the request's inset, not a smaller slack, keeps out.
- `src/corridor_end.rs` (internal) answers `measure_corridor_ends` for the plan-span service with `axiolid_route::skeleton` (prune 1.5; spacing refined below an eighth of the narrowest width found, at most 50 000 samples). Collinear vertices are dropped first so a straight wall is one edge. A wall is `Decided` only when the end lies within its clearance plus two spacings of the kernel's wall ahead and rays within `SPREAD` (20°) of the path's direction all meet that wall first; never widen `SPREAD` or the slack to decide more walls without a proof. A space known within a deviation is walked over its settled outline (#541); an edge of a tessellation is a wall only between corners no arc could make (`cornered`), never otherwise; gap and facing widen by what the wall's ends and the subject are known within. Evidence for the ends is always approximate.
- `AxiolidDerivedRelationshipService::enclosing_box` (#505) states the box a body surely lies within, its mesh's extent widened by the chord deviation, and none for a body without a mesh; the engine rules a missing space-boundary end out by it, so it must never be smaller than the body.
- `src/adjacent_across.rs` (internal) measures `adjacent-across` for
  `derived_relationships.rs`: a declared separating element is a flat slab
  (lower than wide, its top and bottom faces covering its footprint, #527)
  or a straight wall (higher than wide, `long_faces`: its outline runs once
  along each of two parallel lines, end cuts of any shape between them,
  #521) or refuses, and a wall face counts along its own ends, never the
  hull's, their margin grown by the cut's slope (`WallFace::drift`).
  A body is read strictly first and only where that refuses it as one of
  corners rounded within `walking_surface::coordinate_rounding` (#524), the
  crate's one bound for coordinate noise: never add another, never take a
  model's stated precision for it, and keep the margin's five times. Bodies
  100 km out are measured about a point of their own (`local`), and an
  overlay refusing corners nanometres apart is asked again over tidied
  outlines (`overlay`), what that moved counted.
  Never let a body that fails one test fall through to the other; spaces are measured
  through `walkable::band_footprint` against a strip along each wall face
  (overlap along the wall) or a band above or below a slab (overlap area
  with its footprint), each twice, shrunk and grown by rounding plus both
  chord deviations. Decide a face only when both brackets agree; never
  drop the margin or decide from one bracket.
- `src/derived_relationships.rs` implements `DerivedRelationshipService`:
  element to containing (or nearest) space, opening to the spaces a probe
  first enters on each side, space to larger covering spaces, space to the
  levels it spans. Spaces, openings and levels (with their height bands) are
  host-declared `ObjectId`s; bodiless openings are probed through a
  host-supplied void. Undecided cases (unmeasured or bodiless spaces, points
  on a boundary, ties, whatever a deviation leaves open, an extent
  straddling a level's needed reach, an unmeasured level) refuse the whole
  answer. Points and footprints known within a deviation are compared by
  `derived_relationships/within.rs` (#541), whose module comment proves the
  bounds: never read the nearest mesh point's offsets as the true ones.
  Openings and spaces known within a deviation are probed by
  `derived_relationships/probe.rs` (#506), whose module comment proves the
  radius the true probe lies in: a side is decided only by stretches of the
  probe farther from the mesh than radius and deviation together, never by
  the nominal ray's hit. A
  declared space that is not a closed solid (#478) is an `UnknownSpace`
  (reason, mesh extent widened by its chord deviation, `None` without a
  mesh), never a refusal of every read: a read refuses only when it may meet
  one (`unknown_meets`: the point, probe sweep or face widened by the read's
  tolerances reaches the widened extent, or the space has no extent). Never
  treat an unknown space as not holding an object that may meet it.
  `spans-level` reads only vertical extents, so it widens a tessellated
  space by its chord deviation instead of refusing it; never decide a level
  from the mesh's own extent alone. `intersects` is symmetric and pairwise
  (`Walk::step`), over the request's universe with no declarations: a
  pair is decided once from `AxiolidProximityService::measure_proximity`
  over the same geometry (built lazily), never from extents or the mesh
  alone. Sharing volume needs containment, a witness deeper than the
  combined chord deviation or a certified shared volume above
  `TOUCHING_VOLUME`; touching bodies share nothing, and anything else
  refuses. Products measured through their parts are decided by their pairs
  of pieces, and two rounded bodies parted by a plane but for their
  coordinates' rounding only touch (`parted_within_rounding`, #518, whose
  comment states the bound); never widen that bound to a tolerance. An unmeasured body with certified boxes shares nothing with one
  whose boxes lie beyond `ON_SURFACE` from every one of them
  (`bounded_apart`, #507); nearer it refuses, never relates.
- `src/vertical_extent.rs` implements `VerticalExtentService`: bottom and top elevations of a mesh's used positions. A tessellation widens each by its chord deviation and is never exact, even at zero deviation. Directional extents project the same positions; only a coordinate axis projects exactly, any other direction widens by the dot product's rounding bound and is approximate. Face pieces (`face_normals::measure_pieces`) group the face's triangles by shared edges (exact coordinates) whose normals agree within `COPLANAR` plus both triangles' leans, so a stated crease always parts two pieces; the area widens like `facade_area`'s for a tessellation, and only a planar mesh gives exact pieces. The whole boundary is refused for an open mesh. Face edges (`face_normals::measure_edges`, `tests/face_edges.rs`) are the triangle edges between two such pieces and an open mesh's border, merged into straight lines only where segments between the same pieces run straight on without rounding (`continues`); a side's normal is kept where the segments' agree exactly, else their scaled hull (`merged`), and which side its face lies on comes from the winding, never from a rounded sign. An open mesh's triangles are turned to look up and a vertical one refuses; a closed mesh's edge not shared by exactly two triangles refuses. Never classify a line here.
- `src/walking_surface.rs` implements `WalkingSurfaceService`: ramp runs are connected planar upward faces flatter than 45° of an exact mesh; tessellated ramps, headroom subjects, landing ends and nearby tessellated obstacles refuse, and headroom is never exact. Sides and landing extents come only from `rectangle`: boundary edges (matched by exact coordinates) on the spanned rectangle's sides and the plan area equal to it, within a `slack` only for a tessellated tread (twice its chord deviation, and every side widened by it); never report a bounding box as a width. A landing is one connected level surface of one candidate (or a ramp's own, never a flight's treads) meeting the end's strip within `LANDING_REACH`; several are refused, never merged. A turning flight's end is placed in its end tread's frame (`flight::TreadFrame`, from `framed_flight`), square to its nosing, never along arc lengths; an end on a winder refuses. Its handrails are measured part by part (`handrail.rs`): a rail must fill a rectangle along exactly one part, on one side, or the request refuses; its pitch line is the nosings' ends on that side lying on the part's side line, and beyond them, around a turn, the rail is measured against both neighbouring elevations (never interpolated, never past the flight). Parts are runs of treads sharing one frame; flight.rs gives a tread the frame below when their nosings are parallel within their uncertainty, so never compare frames by tolerance elsewhere. The clearance below leaves out the plan regions where the subject lies flush on the space's floor (convex `subtract`), never the whole face pair. Handrails (`src/walking_surface/handrail.rs`) must fill one rectangle along the walking direction with their upward faces, or the request refuses; heights come from the upper envelope of the rail's edge lines between breakpoints (ends and pairwise crossings), never from sampling. Tessellated rails are measured and widened by their chord deviation; lines that do not rise are evaluated without rounding, so a level extension rises by exactly zero. Warped runs refuse. Clear widths (`src/walking_surface/clear_width.rs`) clip obstacle triangles to the band's convex pieces (one per pitch-line segment) and evaluate the free width only at clipped vertices and the ends, never by sampling; the lower bound uses the grown band with every obstacle grown by the largest chord deviation, the upper bound the shrunk band without tessellated obstacles. Keep both: dropping either direction's growth stops the interval holding the true width. An obstacle over the middle or possibly enclosing the band refuses; a turning flight refuses. A landing's clear width (`landing_clear_width`) runs the same `narrowest_over` on a level pitch line from the landing's arrival line to its far side, between its rectangle's sides, from `measure_landing`; a landing filling no rectangle refuses, and each side's `bounds` are the obstacles with a section in the grown band on that side, so a wall flush with the slab's edge bounds it and one standing off it does not.
- `src/flight.rs` (internal) measures flights of a closed, outward, one-piece mesh, exact or tessellated, from `axiolid_inspect::detect_planes`: treads are upward planes whose certified deviation and corner spread stay within `LEVEL_TOLERANCE` of the coordinates plus twice the chord deviation, and every position of a tessellated flight widens by the chord deviation. Walking directions and lines come from the treads, never the placement. A turning flight's positions are floating-point constructions widened by `MARGIN` over the crossing's sine, so never exact; grazing crossings refuse. A tread's sides come from `rectangle` along its walking direction (the flight's, or square to its nosing on a turning flight); a winder tapers and fills none, so it has no sides and its flight no width. A body in several pieces is read through `src/walking_surface/separate.rs` (#517): which level faces are walked on (`levels`), the floor under the lowest (`ground`, from the slabs, spaces and storey elevations the host declares on the service) and its risers between pieces (`riser`). Everything it cannot place refuses by name; never drop a wide face silently or widen `EDGE`/`WALKABLE` to admit one, and never pick between floors that disagree. `walking_surface::tread_flight`, which `connector.rs` reads, has no floors and still refuses such a stair. Every flight the service answers goes through `led_flight`, which reads the floor it leads to (`src/walking_surface/arrival.rs`, #533) where its body ends on its last tread: a floor a step above becomes the flight's top, anything that cannot be told `Arrival::Open`, never the last tread as top step. Only a model without any slab or space keeps that (`Arrival::Unmodelled`); never widen it to one that has floors elsewhere. Riser closure: `Open` needs a face falling away from the lower tread's back line, `Closed` a rising face along all of it; the first riser is `Closed` only when coplanar faces cover the strip below the nosing to the base, otherwise `NotMeasured`, never `Open` (a set-back riser looks the same). `measure_framed` reads a flight strictly, then, where that refuses or leaves a tread without sides, as corners rounded to single precision (`walking_surface::coordinate_rounding`, from the mesh's own box, capped at 1 µm, #516): the bound counts as deviation, and `TreadFrame::tilt` is the angle it leaves open in the direction, by which everything measured along it (`rounded_rectangle`: landings, rails) widens. Never raise that bound to a model's stated precision, and never take the rounded reading where the strict one measured as much. Test fixtures build closed meshes with `stepped` (height field over plan cells) and `voxels` in `tests/walking_surface.rs`.
- `src/boundary_coverage.rs` implements `BoundaryCoverageService` over
  host-registered boundary surfaces keyed by space and boundary. Body faces
  group by oriented plane; a boundary triangle counts on the nearest face
  plane its corners all lie within the tolerance of, and a boundary with a
  triangle on none is `OffSurface`, reported and covering nothing. Per plane,
  faces and boundary parts are overlay `Region`s (union, intersection,
  difference; overlay 0.3.3 accepts its own outputs): uncovered is the faces
  less the boundaries' union, measured directly, covered the rest of the
  faces, overlap accumulated boundary by boundary. Only an axis plane all
  face points share projects exactly; others widen by rounding plus the
  overlay's grid snapping (`OVERLAY_SNAP`, #173), tessellated boundaries by
  their deviation, both as `2·P·w + π·w²` bands. Never drop those margins:
  the turned-box test fails without them. Curved, unmeasured or bodiless
  spaces and unmeasured boundaries refuse.
- `src/leaf_glazing.rs` implements `LeafGlazingService` (#205) over items the host supplies per door (`GlazingItems`; `RegisteredGlazingItems` for fixed sets): each item's world mesh, deviation and `ItemMaterial` (glazed, opaque or undecided, a source fact the host decides, never guessed from the shape). Per leaf of the request, each item is taken into the leaf's `(s, z)` frame; an item belongs to the leaf whose `0 ≤ s ≤ width` holds its extent widened by its deviation and projection rounding. A glazed item straddling a leaf's edge, or an undecided one reaching into the leaf, makes the leaf `Undecided`, never zero; opaque items count only towards the height. Glazed area is the union of the leaf's glazed items' shadows (`footprint_measure`) widened by `band`; leaf area is the stated width times the body's height. The rounding of a projection off the coordinate axes is added to every deviation, so only an axis-aligned exact body is exact. `tests/leaf_glazing.rs` pins one glazed leaf of a double door, overlapping panes, undecided items and frames, a pane across the meeting edge, a side light, tessellation, a door off the axes and the refusals.
- `src/coverage.rs` cuts an effect to a source's field (`within_field`, #650): a centre
  known within `e` narrows the inner sector by moving its apex forward `e / sin(half
  angle)` and widens the outer one the other way; a field facing nobody knows where
  covers nothing surely and the whole disc possibly.
- `src/body_quality.rs` answers `inspect_body` (#660): faces that only touch never
  count as crossing (items standing on each other are ordinary), and a piece within
  a closed one is a hollow or material of it, not a piece of its own.
- `src/triangle_count.rs` implements `TriangleCountService`: the triangles of the registered mesh. Exact evidence only for a planar mesh; bodiless counts zero, unmeasured refuses.
- `src/facade_area.rs` implements `FacadeAreaService`: steep faces that look outside, classified at four samples each. A face held against another body or a host-declared space, or whose ray first meets itself or a space within `REACH`, is not facade; meeting nothing or another body is. A face whose samples disagree widens the interval, never a guess. Unmeasured bodies without a certified bound and bodiless declared spaces refuse. Another body that is a tessellation within `d` (curved, or warped off its plane, #454) is taken by `Faces::Steep` with its deviation (`Near::deviation`; within reach up to `REACH + PROBE_OFFSET + d`): `Scene::settled_look` leaves a sample `Look::Undecided` where its start lies within `d + ON_SURFACE` of that mesh, or its ray does before the first exact body met (`first_met_at` over exact bodies only; to `REACH` without one) and meeting the tessellation would change the reading (it is a space, or the exact meeting is a space or the object). An undecided face is possibly facade (`partial`, upper bound only), never surely; a decided sample reads every true body as its mesh. An unmeasured body with certified boxes or an enclosure (`AxiolidGeometry::certified_boxes`) is a `Bounded` (#507): `Bounded::changes` leaves a sample undecided where its start may lie in the bound, or its ray may meet it before the first exact body and that would read otherwise; the face names it (`Looked::undecided_by`, `FacadeFace::with_undecided_by`), and `envelope_part` refuses any bound within reach, since `covers` would cut faces along the body. `tests/facade_area.rs` `decided_faces_agree_with_the_fully_measured_scene` sweeps it against the measured body; an unmeasured body without a bound still refuses everything. Never decide a sample on a box alone (boxes only rule triangles out) or take a tessellated reading as certain. `Faces::All` (outward faces, envelopes) still refuses a tessellation within reach at `REACH + ON_SURFACE`. `measure_face_area` sums the triangles of each plane (parallel normals either way wound, corners within `ON_SURFACE`) and answers the largest, exactly, for exact meshes only: a tessellated body's planes are chords, so it refuses; never widen a chord plane into a face. `measure_facade_faces` classifies every triangle of a closed body (`classify` with `Faces::All`, probing along the normal turned out by the volume's sign) and pairs the triangles looking outside with `face_normals::boundary`'s certified normal boxes and areas; `measure_facade_area` keeps `Faces::Steep`, unchanged. An open mesh refuses. Under `Faces::All` a ray meets the subject itself at any distance (`first_met`), so reveals are never outward faces; `Faces::Steep` keeps `REACH` for every body. `measure_enclosed_volume` takes each object's `envelope_part`: faces wholly outside, and every other face cut (`split`, convex clipping, never the overlay, whose grid snapping would break the seam) along the coplanar triangles of other near bodies and spaces (`Scene::covers`) and its pieces probed again; a piece partly outside and partly covered refuses, one looking only into itself is a candidate. `admit` adds a group of candidates (sharing edge stretches) only when it has open edges and every one closes an open edge of the faces taken so far (`Line::open_length`: both together are theirs less the group's); never admit by a looser test, since the inner reveal and closed cavities must stay out (#362, `tests/facade_area.rs` `reveals_before_a_window_set_back_close_the_envelope`). It then proves the faces closed (`enclosed`: every stretch of every edge run as often each way along its line, within `SEAM`) before summing signed tetrahedra; never accept a closure tolerance by area or normals, which symmetric holes pass.
- `src/walkable.rs` (internal) builds walkable plan domains for the two route
  services: floors (closed exact bodies with one horizontal underside), band
  footprints (what a body occupies inside an open headroom band: the boundary
  clipped to the band plus the winding section just above its bottom), portal
  frames, sides and corridors, mid-line chord bounds, and sweep proofs.
  **Never use `Region::erode` (0.3.0)**: it does not state its side. The
  module's own `erode` removes an enclosure of the boundary's disc sweep and
  only proposes paths; `sweep_inside` proves them with an outer enclosure
  grown by `MARGIN`, which must stay above the overlay's grid snapping.
  Width upper bounds come only from chords of a portal's mid-line.
  Plans are `Plan`: overlay output, handed back to the overlay as it is
  (settled output is a valid operand from axiolid-overlay 0.3.3) and
  validated and settled with a tight tolerance, since thin slivers fail at
  `ON_SURFACE`. Band footprints hand the overlay triangle fans of the
  clipped faces (`projected_fan`, collinear ones left out), never the
  clipped polygons: a face on edge projects to a ring the overlay refuses
  as self-intersecting (#222). They are united in one overlay (crossings
  the subject, the section the clip) at `snapping_tolerances` (a few ulps
  of the coordinates, coarser up to `ON_SURFACE`), else in two steps,
  because the overlay fails to link arrangements with corners a few ulps
  apart; a refusal names the obstacle. At coordinates where eight ulps
  exceed `ON_SURFACE` (georeferenced, #304) the ladder runs from there
  up `SNAP_STEP²`, never past `SNAP_CEILING` (`MARGIN / 100`). `trapezoids` remains for convex pieces (an inner point,
  placement obstacles as rings). Test against the published crates, not a
  local kernel checkout.
- `src/walkability.rs` implements `WalkabilityService`: a region per surface
  (a hub) and per portal face (a landing). Every definite passage must end
  where the next begins, or a definite route could transit a surface without
  a proven sweep; never add a hub-like region whose passages are definite
  without a sweep from a shared point. A door's leaf and lining are unknown,
  so a crossing is definite only for a bodiless opening or a stated clear
  width (`with_clear_width`, or the request's
  `with_stated_clear_widths`; the narrower of the two counts, and a stated
  width bounds a void's crossing from above). A connector passage is
  definite only as `climbs` measures it: a stair or ramp from
  `connector.rs` between the surfaces its landings stand on, with its width
  admitting the body, headroom (`connector::Climb::passable`) against the
  request's obstacles clearing the band, and sweeps hub to lower landing and
  upper landing to hub proven; a lift (`rides`, exact bodies only) between
  two surfaces when the body at the first hub lies in the lift's plan and a
  sweep from there to the second hub is proven. Every other connector pair
  stays possible without a lower bound; never make one definite without a
  sweep from a hub. Swept sectors (`Ground`): hubs stand clear of every
  circumscribed swing, a portal's landings, spokes and crossing clear of
  every swing but its own (`Ground::past`); mid-line bounds ignore swings.
  A surface touching no other and joined by no connector is split into
  possible pieces (`Parts::split`: `erode_outer` by the radius less
  `MARGIN`, less obstacles and inscribed swings `dilate_inner`ed by as
  much); a face reaches the pieces within the radius plus `MARGIN` of its
  half band and its own swing (`dilate_outer`), and the hub's piece always,
  with width zero when out of reach, and faces whose zones meet are joined.
  Never split a surface that touches another or a connector joins: a body
  may stand across the shared boundary.
  Pieces in one footprint polygon are joined by a stretch passage (upper
  bound the width less `2·MARGIN`, a `WalkableStretch` located in the
  footprint left uncovered by both pieces' `dilate_outer` by the radius,
  else at their closest points); its limit comes from re-splitting without
  overhead obstacles (`Low`), then without any obstacle or swing
  (`Obstructed`), else `Narrow`. Such a pair's hub gets no zero-width
  spoke; a face reaching no piece keeps it, with a stretch in front of the
  face. The limit and relations only word the block; the separation is the
  proof. The obstruction depth tolerates obstacles only against the
  floor's footprint, bracketed by `erode_outer` (`Ground::plain`, witnesses)
  and `erode_inner` (`Ground::wide` and `sure`: mid-line bounds and
  pieces); never swap the two. Surfaces within the surface gap are joined
  like touching ones (and never split), the witness crossing the gap
  through the intersection of both footprints' `dilate_inner`, less
  `Ground::raw` (untolerated obstacles over the floor grown by the gap)
  and circumscribed swings.
  An unmeasured obstacle the host bounds (`walkable::bounded_obstacles`:
  its enclosure, else its `unmeasured_bound` boxes) is a possible
  obstacle (#422): its `BoundedObstacle::footprint` enters `raw`, `plain`
  and a portal's `corridor` (`Blocker::possible`), never `sure`, the
  pieces or a portal's `open` corridor, which the mid-line bounds use. So
  sweeps avoid it and no upper bound or separation rests on it; never let
  a possible blocker into `sure`. The snapshot names them
  (`with_possible_obstacles`, locator `:bounded-not-measured=`). An
  unmeasured obstacle without a bound still refuses.
  A declared volume (`with_volume`) is read at its underside
  (`walkable::floor`), any other surface at its top (`walkable::deck`,
  #530); tests and hosts declare their rooms. `Floor::solid` never comes
  before a volume as a portal's side, has the portals standing on it cut out
  (`Ground::cuts`), and is joined definitely only through `level_with` and
  to a room only within that room. A group of surfaces with a slab is split
  together (`src/walkability/shared.rs`, whose header states the bound):
  whatever a body may leave a piece through must be joined to every piece in
  its reach (`Parts::meeting`), never to the surface's name alone.
  A slab selected as an obstacle too obstructs every surface but itself
  (`hanging`, #531): surely only where it reaches through the band's upper
  end, since a body may stand on one ending inside it.
  `with_surface_step` (#532) drops a pair from `touches` before anything is
  grouped or split; a portal is closed by it only through `Faced::parted`,
  which gives up wherever a face may be reached from anything but its listed
  floors. Without a limit keep every join as it was and state the step.
  A surface that reading refuses (a tessellation, an open mesh, a
  stepped floor) or that is only bounded is `undecided`
  (`src/walkability/undecided.rs`, #514): one region with passages from zero
  to `UNBOUNDED` to everything an exact reading could join it to. Never give
  it a definite passage, never put it in `floors`, and whenever an exact
  surface gains a way to join something, add the superset of it for an
  undecided one. A portal face it may lie before the nearest side of is
  contested (`contests`): no side, no landing, no proven crossing, its half
  reaching `REACH`. An undecided solid, selected as an obstacle, is a
  possible blocker below and over climbs. `tests/walkability_undecided.rs`
  compares random buildings with their exact reading, and the exact reading
  with a walk on a grid; run both ignored long sweeps after changing any of
  this.
  Every proof of a walk goes through `Proofs` (`walks`, `sweeps`), whose
  budget is counted alike whatever was kept; an unproven passage takes its
  `doubt`. Never hold a width bound, a zone or a separation to it: leaving
  one out would change what is possible.
- `src/metric_routing.rs` implements `MetricRoutingService` on the origin's
  level. A body known only within bounds (unmeasured but bounded, #430; a
  tessellation or a mesh that does not close, #661: `Prepared::doubtful`) is a
  possible obstacle: `free` leaves it out, and `possible` is what it may
  occupy. A single-pair route subtracts that from the walk's domain only,
  never from `open`, `narrow` or the lower bound. Every other query runs
  twice (`src/metric_routing/bounded.rs`): over the routing as declared, and
  over its twin that `guards` it, whose free regions are less `possible` (the
  very same `Arc` where nothing is, so exact answers stay exact). Lower
  bounds and "unreachable" come from the first, walks and upper bounds from
  the second; never let one into the other. `Blocked` needs complete evidence (every declared surface and portal
  measured, no connector touching the level) and a separation of the free
  region less the chord-proven bands around narrow portals' mid-lines. The
  `axiolid-route` path is a lower bound only: it can cut across outside gaps
  between collinear boundary edges. `nearest_target` and `farthest_point`
  build one `distance_map` over the level, which then also holds the
  corridors of portals opening from it onto nothing else of it (exits to
  the outside); a target may stand in a portal. A target the service cannot
  place counts only by its straight line; a lower bound comes from the map
  only on a closed level with every target placed, and so does an
  unreachable verdict. Farthest points are for a point body only; never
  report the bracket for a body with a radius. Avoided objects
  (`avoids_objects` is true) join the obstacles through `obstacles` and
  the band cut, surfaces and portals included; never drop an avoided body
  that cannot be measured at all, refuse. `trace_path` measures each object's plan
  footprint (a surface's floor, a body's projected triangles, a
  tessellation's grown plan box as an upper bound only) with
  `walkable::segment_cover`: the upper bound keeps pieces within `MARGIN` of
  the boundary, the lower bound drops them. Keep the upper bound never
  short of the length along the boundary.
  A walk up to an object (`MetricRouteRequest::approaching`, #361) leaves
  the destination's own body out of `open`, where the lower bound and
  `Blocked` are measured, and walks the body through `open` less what that
  body occupies in any band of the level (`occupied`), to a
  `walkable::standing_points` place whose straight reach to the point lies
  in `open` less the narrow cuts and meets no barrier (`approached`); the
  reach is the path's last segment. Never measure the lower bound or a
  separation with the object in the way, and never prove the sweep without
  it: either would stop the interval holding the walk. Without an approach
  `open` and the walking region are one, so plain routes are unchanged.
  A point known only within a bound (`MetricPoint::within`, #544) goes
  through `src/metric_routing/within.rs`: every query's bounds are widened by
  the bounds of its ends, and a target not proven to stay in free floor
  (`unsteady`) or on its floor (`unplaced`) is never placed, only counted by
  its straight line. A new query must do both; `tests/bounded_points.rs` holds
  each to the answers for sampled positions.
  `src/metric_routing/weighted.rs` answers weighted travel (on one level
  and, through `climb.rs`, across levels) and forced walks on one level
  (`axiolid-route` 0.3.5, axiolid/kernel#195, #196, #198): costed
  objects (`Costed`, measured once per request) have exact footprints cut
  to a level's free region and handed over as cut (the kernel takes a cut
  edge meeting a wall up to rounding as touching it; never snap vertices
  here), spacing from the tolerance within `COST_POINTS`. A cost weighs
  only the levels holding a floor in whose storey (`storeys`: from the
  highest floor top below, or `REACH` under the floor, to its top, both
  open) its body lies; never apply a cost to every level, which would
  raise the lower bound of a walk on another floor. An object in no storey
  whose footprint meets a level's free region refuses there. A climb's
  upper bound counts the largest factor of a cost meeting its connector
  (`climb_factor`, boxes meeting), its lower bound factor one; never
  weight a climb's lower bound. A tessellated or bodiless costed object
  or a radius refuses, and a weighted request must never be answered with
  a plain map (a level no cost lies on is plain by definition). Forced
  walks need a closed level with every target placed; their upper bound
  only a point and an exact footprint.
  `src/metric_routing/legs.rs` takes the walk `climb.rs` finds apart into legs
  (#634): every cut and every line across the way is exact, never sampled. A line
  is one only where both ends lie on one ring of the free region and it is at most
  `ACROSS` times as long as the way is wide; "one way" ends at the last one that
  cuts the start off from every target. `src/metric_routing/sliver.rs` asks a
  farthest point again where the route crate calls a triangle without width out
  of reach (axiolid/kernel#588); drop it once that is fixed.
  A request with a `ConnectorRouting` goes to `src/metric_routing/climb.rs`:
  only its own connectors are climbed (host `with_connector`s are ignored),
  each measured by `src/connector.rs`; the levels reached through them are
  joined in a small graph of level walks (one `distance_map` per landing and
  one per level's targets) and climbs, searched on lower and on upper
  bounds. A level walk's lower bound is infinite only where `separated`
  proves it on a closed level; an unclimbed requested connector opens every
  level it touches; a connector whose passability is undecided keeps its
  lower bound and loses its upper. Farthest points weigh each landing by
  the walk beyond it and bracket with weighted-target maps
  (`distance_map_within_weighted`, axiolid/kernel#197): one seeded with the
  walks beyond bounded from below for the lower bound and the unreachable
  verdict, one seeded with those bounded from above (a source without one
  left out) for the upper bound, one map when both agree; per-source maps
  only decide which sources a map holds and bound from above when no
  weighted map can be built. Never seed a lower-bound map with upper
  weights, and never report a witness's value without taking the least over
  every source, straight lines for a source the map cannot show. With
  costs, every one of these maps is built by `seeded_map` over the stage's
  own cost regions (`Stage::regions`), weighted maps seeded
  (`weighted_distance_map_seeded`) where the plain ones were; a weighted
  map that fails for anything but a target outside refuses, never falls
  back to a plain map.
- `src/connector.rs` (internal) measures stairs and ramps for walks between
  levels: an exact straight flight whose first and last treads have sides,
  or an exact ramp of one run with sides; the walking line runs between the
  ends' midpoints, landings stand `LANDING_GAP` plus the body's radius
  outside them. `passable` refuses only a flight surely narrower than the
  body or headroom surely below its height, and leaves anything unsure
  undecided. Lifts are never measured here. It reads flights, runs and
  headroom through `walking_surface`'s `tread_flight`, `sloped_runs` and
  `headroom`, the same measurements the walking-surface service answers.
- `src/shell.rs` (internal) reads closure from positions, not indices
  (#308, #309): corners with equal coordinates (`-0.0` as `0.0`) are one
  vertex, never corners within a tolerance. `welded_where_closed` is
  applied by `with_mesh` and `with_tessellated_mesh`: it shares repeated
  corners only when that makes a mesh a closed two-manifold it was not,
  keeping positions and triangles. It never welds a mesh closed by its own
  indices, nor keeps a weld that joins shells along an edge or at a corner
  (`single_fans`): touching items would become one non-manifold shell and
  could no longer be measured shell by shell (#312). `pieces` splits a mesh into the pieces
  its surface connects; a piece is closed when its triangles, zero-area
  ones counted and those repeating a corner left out, use every edge as
  often one way as the other, so its winding number is whole off the
  surface. `walkable::band_footprint` needs that only of the pieces
  reaching from below the band into it, `solid_column` of those standing
  across its level; other pieces count by their surface. Never claim a
  piece closed from a weld within a tolerance, and never take the section
  of an open piece.
- `src/planar.rs` (internal) holds the plan-projection helpers shared by the
  services; `src/geometry.rs` holds the mesh store and triangle vocabulary.
  Every overlay there, in `elevation.rs`, `zone_area.rs` (`combine`, and so
  `setback.rs`) and the storey difference in `space.rs` goes through
  `planar::plan_overlay`, which counts the pairs of edges whose boxes meet
  (`planar/budget.rs`, exact, `O(n log n)`) and refuses past
  `OVERLAY_PAIRS` (50,000,000) with `PlanarRefusal::OverBudget`, then
  builds it through the kernel's `overlay_within` under a memory budget
  (`bounded::within`, #433): `OVERLAY_MEMORY` (1 GiB) or the check's
  memory budget where smaller, which the kernel refuses past before
  allocating (`PlanarRefusal::Subdivision`). Each is named in the refusal
  (`Display`, `reason()` where an error holds a static text, `note()`
  after a "cannot be computed" message, which names an overlay refusal's
  cause too, #510).
  `within` tries a small budget first (`Counted::attempt`), then four
  times what the kernel charged, up to the cap, and refuses at once
  where the charge is past the cap: the kernel's charges do not depend
  on its budget, so the outcome and the refusal's numbers are what the
  cap alone gives. Never pass the kernel a budget from what is free or
  held (`headroom`): a refusal would then depend on what else runs.
  The kernel's budget does not reach the snap and the chain reduction
  that run before its charges, nor the box pairs it tests without
  keeping anything (kernel ADR 0088), so `OVERLAY_PAIRS` stays as their
  time bound: raise it only with timings of soups crossing at every pair
  and of parallel slivers whose boxes all meet (#433). An overlay asking
  for gigabytes aborts the host, so never call `axiolid_overlay::overlay`
  or `union_soup` on operands whose size the request decides.
  Every other arrangement the adapter hands the overlay is held to a
  budget too (#432, `planar/bounded.rs`): `walkable.rs` (`overlay_soups`,
  `snapped_union`, which ends its snapping ladder on a budget's refusal),
  `containment.rs` and `support_coverage.rs` (`containment::outside`),
  `linear_quantity.rs`, `envelope_membership.rs` and `plan_span.rs`
  through `plan_overlay`; ring soups through `planar::soup_union`
  (`union_soup_within`, the same two budgets; walkability's `united` too);
  `Region` booleans through `planar::union`, `intersection` and
  `difference` (`admit_regions`: an empty operand builds nothing and is
  never refused), which the kernel has no budgeted call for, so they keep
  `REGION_PAIRS` (4,000,000) as their memory bound;
  and exact one-sided disc morphologies through `planar::morphology`
  (`budget::admit_step` with `disc_cost` against `DISC_PAIRS`,
  `PlanarRefusal::Morphology`) in `boundary_coverage.rs`, `coverage.rs`,
  `circulation.rs` and `walkability.rs`. Messages tell an overlay
  refusal in words with its name beside them (`PlanarRefusal`'s `Display`,
  #563) and name the budget otherwise; `LinearQuantityError`
  and `EnvelopeMembershipError` refuse with `OverBudget`, read by rules as
  `ResourceLimit`. Each refusal is a function of the operands alone (and
  the check's memory budget), never of what was kept, so a kept result
  refuses alike (ADR 0006). The placement search and free-space scenes
  keep their own bounds (`Work`, `MORPHOLOGY_POINTS`); coverage's
  visibility polygon has one of its own (one fan piece per wedge between
  the free region's corners, linear in them). Never add a direct `Region`
  boolean, `union_soup` or disc morphology outside those without a
  budget; each budgeted path has a test feeding it `planar::slivers`
  (`sliver_polygons`, `sliver_triangles`), 4,000 long, thin shadows over
  one another, past `OVERLAY_PAIRS`, and
  `the_kernel_refuses_a_subdivision_past_the_memory_budget_by_name`
  holds the kernel's refusal under a small check budget.
- `src/linear_quantity.rs` implements `LinearQuantityService`: parallel shelf
  bands on the footprint less each requested door's clearance (its footprint
  grown by clearance plus plan gap, circumscribed for the lower bound, inscribed
  for the upper), along the footprint's and every door's least-area
  rectangle (`least_area_rectangle`; any orientation, tied or unproven, only
  proposes a layout), anchored at either wall; the longest layout counts. Doors are the
  request's (the rule's selection), never host-declared; a bodiless opening
  needs its void. Bands are measured exactly between breakpoints; keep the
  lower bound's grown cross-sections and shrunk runs, and the upper bound's
  reverse, or the interval stops holding the true length. Keep the 1 mm
  `CONSTRUCTION_TOLERANCE` above twice the margin: without it a band against a
  wall starts on the boundary and the lower bound loses every wall band.
- `src/contact.rs` implements the engine's `ContactService` over `axiolid-mesh`,
  `axiolid-measure` and `axiolid-overlay`. Hosts register a `TriMesh` per
  `ObjectId`; no IFC types appear anywhere in this crate.
- **Contact area is measured in plan**, by intersecting the projected triangle
  soups (`axiolid-overlay`). Do not go back to per-triangle counting: a triangle
  spanning the whole face counts entirely as soon as any part of it approaches,
  which reported a half-supported slab as fully supported.
- Contact is read strictly first (`strict_contact`); where that shows corners
  rounded before they were written, `bounded_contact` measures it within
  `coordinate_rounding` (#510). A refusal names its object
  (`ContactError::Unmeasured`, `Approximate`, `ProximityError::Unmeasured`
  (#558), `AxiolidGeometry::why_no_mesh`, `why_no_void`);
  never answer the bare `Unavailable` for something nameable.
- **Nearest separation is a 3D question** and stays on `closest_points_on_triangles`;
  plan overlap alone would count anything passing overhead as contact.
- The area clamp against the subject's own face area is load-bearing: independent
  counterparts are measured independently and can double-count a shared region.
- A mesh whose deviation is only its coordinates' rounding
  (`AxiolidGeometry::is_rounded`, within `ROUNDED_WITHIN`, what the host
  declares far out) is measured, not refused as curved (#523): contact within
  bounds (`bounded_contact`), a rectangle by `rounded_rectangle`. Never raise
  the limit to take in chords, never state such a value exact, and take every
  tolerance about the body (its first corner), never as a share of its
  distance from the origin.
- `src/proximity.rs` implements `ProximityService` for clash and distance
  checks. Every body a pair reads is indexed once per check
  (`proximity/bodies.rs`, `IndexedBodies`, #408: triangles, boxes and
  hierarchy, solidity, zero-area surface), keyed by the geometry by the
  identity of what its clones share (`derivations::OverGeometry`, #450),
  so every service over the host's one set reads one entry, the object, whether its void is measured (only for a
  bodiless object, so both views share every other body) and the audit
  tolerance bits, which the build reads (never the module's constants),
  and the precision class (Exact; the index computes nothing fast, so a
  Fast key is another entry indexed as exactly, #438);
  bump the revision of `IndexedBodies::VERSION` whenever a key could index
  another body, and keep `changing_any_input_of_an_indexed_body_changes_its_key`
  changing every input (#439). Each kind's version names the kernel crates
  its build calls (`derivations.rs`: `AXIOLID_CORE` and the rest, at the
  versions the workspace locks; the key-completeness test fails on any
  other): on a kernel upgrade, state the new version there and bump each
  kind naming it whose results can change. Indexes are read through
  `ProximityServiceHandle` and `DerivedRelationshipServiceHandle`
  (`read_through`, #440: the derived relationships measure through a
  proximity service of their own); a new service reading them is added
  there. Measurements: separation from `closest_points_on_triangles`, which
  takes a zero for a crossing only where exact orientation signs say so since
  axiolid-measure 0.3.16 (axiolid/kernel#517), plan overlap from
  the oriented footprint overlay in `planar.rs` (only when the request asks,
  `ProximityRequest::with_plan_overlap`: an overlay per pair), and penetration witnessed by
  sampling points (including midpoints between an edge's crossings of the
  other surface, via `axiolid-ray-mesh`) against winding numbers. Only closed
  two-manifold meshes have an inside; a pair with one is measured, two open
  surfaces report no penetration. A witness must be a point of the body it
  reaches from: surface samples always are, but the interior candidates
  (vertex centroid, chord midpoints through the largest triangle) are taken
  only when the body's own winding number places them inside, clear of its
  surface. Never add a non-surface sample without that check: a body with a
  hole has its centroid in the hole (#315).
  Whether a body lies inside another is `proximity/enclosure.rs` (#542):
  every connected piece of a surface is asked, never the first vertex of
  the mesh, a whole part by part, and only where the surfaces are apart and
  the piece's box lies in the other's. `measure_distance` states it with
  the deviations (a vertex decides only farther than their sum from the
  other mesh, an open surface leaves it undecided); `measure_proximity`
  reads the meshes as they are, as every other clash measure does.
  `tests/enclosure.rs` sweeps both against the construction.
  Fidelity comes from `AxiolidGeometry::with_tessellated_mesh`. A
  host-declared bodiless object is refused with `ProximityError::NoBody`,
  never `Unavailable`, so a comparison can tell "no body" from "unmeasured".
  An overlay refusing the footprints leaves `measure_proximity`'s plan
  overlap `None`, never the pair unmeasured. The footprint relation
  (`relation`) measures `planar::bounded_plan_overlap`: shadows the overlay
  would refuse as slivers (corners within its tolerance, area within its
  square) are left out and their area, rounding included, bounds what
  they could add; an exact pair they could tip is refused with that
  reason. Every remaining overlay refusal is `ProximityError::Refused`
  with the overlay's error (`overlay_refusal`), never `Unavailable`.
  Never drop a shadow with area without counting it into that bound.
  `body_surface` hands out the registered mesh unchanged (world
  coordinates, its fidelity), and `measure_surface_distance` measures the
  service's own body against a surface from any session with the kernel's
  certified `hausdorff_distance` (axiolid-measure 0.3.5, both one-sided
  intervals with their witnesses). A tessellated subject or counterpart
  refuses (`EvidenceFidelityMismatch`): a chord deviation bounds the true
  surface from the mesh one way only, so never widen it into a surface
  distance. `tests/surface_distance.rs` measures two sessions' walls.
  `body_surface` also hands out the object's registered exact boundary
  (`ExactBoundaryHandle` over the shared `Arc<ExactBRep>`), and where the
  subject has one and the counterpart's downcasts to `ExactBRep`,
  `measure_surface_distance` measures between the boundaries first (each direction with
  `one_sided_boundary_hausdorff_with_budget`, axiolid-measure 0.3.7, or
  `one_sided_body_boundary_hausdorff_with_budget` for several items, 0.3.8,
  whose layout refusals fall back to the meshes; a perturbed body never
  takes this path, an exact boolean does, widened by its rounding,
  `Tolerance::METRE`, at most `BOUNDARY_HAUSDORFF_SPLITS` splits a side,
  each widened by `certified_directed`'s rounding bound,
  `try_from_boundaries`), whatever the meshes' fidelity; a kernel refusal
  or ill-formed interval falls back to the mesh path, never to a guess.
  Identical and translated copies close without a split, prisms from
  `boolean_arc_prisms_exact` included (axiolid/kernel#227); a turned or
  reshaped copy closes only at first order and stops at the cap with a
  sound, wider interval (a square column turned 0.01 rad: about 2 mm to
  12.6 mm, seconds in a debug build). Never narrow the interval here and
  never raise the cap to the kernel's own 200,000: the comparison judges a
  wide interval by the straddle rule. `tests/boundary_surface_distance.rs`
  measures two sessions' round columns.
  A tessellated pair whose objects both have an exact boundary
  (`AxiolidGeometry::with_exact_boundary`/`with_exact_body`) also gets the
  kernel's certified `boundary_distance` (`body_boundary_distance` over
  several items or a placed body; axiolid-measure 0.3.4/0.3.8, `exact`
  feature), widened by both bodies' perturbation and rounding, to
  `CERTIFIED_ACCURACY_METRES`, widened by a rounding bound on its witness
  points, and reports the intersection with the chord-widened interval
  (`with_certified_separation` in `measure_proximity`, the interval itself
  for `Minimum3d` in `measure_distance`); an empty intersection refuses
  (boundary and mesh disagree), a kernel refusal keeps the chord interval.
  The same pair's plan relations (`proximity::Boundaries`) are certified
  by the kernel's plan measurements under the same rules (a perturbed pair
  never by `plan_overlap`), the one-solid queries for bodies of one solid
  in the world and the `body_plan_*` ones (axiolid-measure 0.3.9,
  axiolid/kernel#237) over every item pair otherwise: `Horizontal` by
  `plan_boundary_distance`; the footprint relation of `PlanOverlap` and
  zero-offset `Vertical` (`relation`) by `plan_overlap`, asked in both
  orders because its search is order-dependent (`Undecided` keeps the
  mesh's relation, a contradiction of a decided one refuses, a gap must
  exceed rounding and the bodies' rounding); a positive offset by
  `plan_boundary_clearance`, intersected with the chord-widened plan
  distance. Never report a certified interval alone, never certify an
  exact pair (its evidence is a point), and never use the distance in space
  for a plan projection or the plan distance for one in space.
  `measure_line_distance` measures a body to a stated line between its
  end boxes' middles: in space the line as a zero-area triangle through
  `triangle_pair_distance` (a closed body holding a line that crosses no
  face is at zero, by its winding number), in plan between the footprint
  and the line's plan through `flat_distance`; it widens by the end boxes'
  reach and the chord deviation, never less (`tests/face_edges.rs`).
  `measure_region_distance` folds the same 2D closest points between a
  stated region's fan triangles and the counterpart's footprint, widened by
  the counterpart's chord deviation.
  `measure_distance` answers projections: horizontal distance folds 2D
  closest points over projected triangles (edge-on ones as segments), exact
  for non-convex footprints; vertical is the extent gap of footprint-related
  bodies (one-sided with a direction, whose side a tessellated end within the
  combined deviation leaves open); plan overlap uses the overlay. `src/vertical_surface.rs` (internal) measures `VerticalSurfaces::Between`: levels from the mesh bounds (widened by the combined deviation, the side open within it), and `Nearest` from counterpart triangles clipped in plan to each projected subject triangle, pieces of positive plan area only (a body touching the footprint's edge stands over none of it), the minimum at a piece's vertex; a tessellation takes its lower bound from the footprint grown by the deviation and its upper bound only from a witness centroid deeper than the deviation inside the footprint, never from a boundary vertex. Overlap extents span witnessed
  intersection points (edge crossings both ways, inside vertices tried
  outermost first) below and the boxes' overlap above; `measure_overlap_along` spans the same witnesses projected onto each stated direction below and the overlap of the bodies' own ranges along it above, widening every projection off a coordinate axis by its rounding bound (`along`), never reported tighter; the Hausdorff
  distance is bounded per triangle by the farthest vertex from one other
  triangle, split twice at most. Never report either as a point you did
  not bound. Intersection volumes come only from `axiolid-inspect`'s
  certified integrals (`intersection_volume`, `enclosed_volume`), for two
  closed solids; a kernel refusal leaves the volume `None`, never zero, and
  a tessellation widens it by `tube_volume`, never by nothing.
  `measure_body_volume` is one closed body's `enclosed_volume` widened
  the same way; an open surface refuses. A body of several closed shells the
  kernel refuses, or whose shells lie inside one another (`shells::nested`,
  which the kernel would count twice), and a whole of parts are bounded as a
  union by the one `shells::union_bounds` (#525): the sum less every pair's
  shared upper bound, to the sum less the lower bounds of a forest of pairs.
  Shells wound against one another (a cavity) are never split into a union. A pair the whole-mesh volume
  refuses where a body is several closed shells (index-connected, each
  closed and measured, `proximity/shells.rs`, split once per object and
  cached), or would count twice because one lies inside another
  (`Shells::nested`), is bounded item by item (#312, #536): own volumes as
  unions, the shared one as the union of what each item of one shares with
  each of the other (`proximity/shells/shared.rs`, `shared_union`, also for
  wholes of parts), and for an exact pair of which one is a single solid the
  volume outside it from the largest shell's outside part to the sum of them,
  attached with `with_subject_outside`/`with_counterpart_outside`.
  Never sum shells into the shared volume's lower bound (they may overlap),
  never take the built common part of two convex items for theirs without
  `Built`'s certified errors, and widen a tessellated pair by both bodies'
  tubes. A tessellated overlap is asserted
  only from a witness deeper than the deviations and denied only beyond the
  combined deviation; otherwise it stays open. Never decide it on the mesh.
  Zero-area triangles (#221) go through `src/proximity/zero_area.rs`:
  every distance to one (`point_triangle_distance`,
  `triangle_pair_distance`) is the distance to its edges and every edge
  crossing (`segment_hit`) meets it only within `LINEAR_TOLERANCE` of an
  edge; one whose corner lies farther than that off its longest edge is
  refused by name. Never call the kernel's triangle or ray primitives on a
  body's soup directly, and never skip such a triangle in a distance: it
  stands for its segment. A body is `solid` when its triangles, zero-area
  ones counted and those repeating an index left out, use every edge
  twice, once each way (`closed_chain`); its winding number
  (`Body::winding`) is taken without the audit's degenerate triangles, and
  a point within reach of the area left out (shift `A / (4π d²)` of a
  quarter or more) witnesses nothing and refuses a containment by name.
  Kernel refusals of the measurement are `ProximityError::Refused` with
  the kernel's reason (`volume_refusal`, `ray_refusal`); keep
  `Unavailable` for an object without a readable mesh.
- `src/proximity/depth.rs` bounds a pair's depth from above (#572): the ranges of
  both whole bodies along the axes and their faces' normals, else the faces, whose
  prisms (cut to the face, never to its plane) are taken out of the region left.
  An overlap thin along a direction bounds nothing. A joint between items is no
  surface: `Items` tells a body's items by edges two triangles share, since items
  that touch at a corner share vertices, and `show` reads what lies a micrometre
  off each side of a face. Kept in `IndexedBody`, once per body. Every change
  there runs both sweeps of `tests/penetration_bound.rs`; a face wrongly taken for
  surface passes a clash, one not shown only leaves it open.
- `src/face_distance.rs` answers `measure_face_distance` for the proximity
  service. Face classes come from outward normals (outward by the host's
  signed volume); a triangle within `CLASS_TOLERANCE` of 45° refuses the
  classes it might belong to. Only a body proven wholly inside (every vertex
  inside, surface clear of the host's) gets the exact triangle distance;
  otherwise the interval's lower bound spans the outside part (vertices not
  proven inside, surface crossings, nearby host vertices) face by face. The
  host must be an exact closed solid; a tessellated body widens both bounds
  and decides a vertex's side only beyond its deviation.
- `src/drainage.rs` answers `measure_drainage` for the proximity service: the surface's faces looking up (outward on a closed body by the signed volume, either way on an open sheet, turned up) joined by edges with exact coordinates into a network of face, edge and vertex nodes, each with every way water may go on (`Tin::nodes`) and whether an outlet must or may take it (the outlet's plan convex hull, `Hull`, grown by its chord deviation and `LINEAR`) or it must or may rest. A face falls when its gradient exceeds the minimum by more than `TURN`; a flow crosses an edge only beyond `ALONG` (1e-12, the arithmetic's rounding on exact positions; within it the flow runs along the edge, never over it). A border edge is lost unless a sliver shares it or another border edge runs along it (`unknown_borders`), then it is unknown and may drain. `fates` takes both least fixpoints by counting (surely drains, surely stays); the undrained area runs from the faces surely staying (plus a face that would hold its water but for an outlet over it, less the outlet swept back against the flow, `Tin::held`) to every face not surely draining. Never count an undecided face as draining. The path's upper bound (`Paths::upper_runs`, from faces only; a cycle among reachable nodes is `Unbounded`) takes each face's run from its corners and back-traced points (`starts`, `exits`) plus the rest, along a valley to its lower end where that is its only way; the lower bound only from faces surely draining, cut where an outlet's footprint may first take the water (`Hull::entry`). A tessellated surface is `[0, area]` and `Unbounded`; no outlets is the whole area and `NoOutlet`. `tests/drainage.rs` pins a dished roof between two drains, a falling roof (closed and as a sheet), the minimum fall, a lost edge and a gutter.
- `src/height_above.rs` answers `measure_height_above`: the edge's faces
  (looking up or down, read as face classes are, outward by the signed
  volume, refusing a face within `CLASS_TOLERANCE` of 45°) against the
  surfaces' faces looking up. Each surface triangle is clipped in plan to
  each edge triangle (`vertical_surface::over`), then to where it lies at
  or below the edge (`clip`, within `LINEAR_TOLERANCE`); the least gap is
  at a vertex of a kept piece. The kept pieces' plan union must cover the
  edge's plan (overlay, a rounding sliver allowed), else `Uncovered` with
  the area: never measure a part with no surface beneath to its
  neighbours. Every body must be exact and closed (refused otherwise);
  the value is widened by sixteen ulps of the largest coordinate.
- **Every service honours fidelity.** Proximity reports approximate evidence.
  The services whose contracts only accept exact evidence -- contact,
  envelope, clearance and free area -- refuse with their inexact-evidence
  error when a tessellation could change the answer (placement,
  circulation, space and guard bracket it instead, above): the subject itself, or a
  part whose enclosing extent (mesh box grown by its chord deviation) comes
  within the measurement's reach (`AxiolidGeometry::tessellated_among`). A
  curved part elsewhere in the model blocks nothing. Shelf length is an
  interval, so a curved space widens it by its chord deviation instead.
  `tests/fidelity.rs` pins each case and fails without the guards.
- Proximity queries go through an `axiolid-spatial` BVH per body; skips are
  exact (box gap never exceeds triangle gap), and the unit tests compare the
  indexed results with an exhaustive scan. Penetration ranks samples by
  indexed surface distance and runs the O(n) winding test deepest first,
  stopping at the first inside point. Keep that order: it is what makes a
  19k-triangle pair take 0.26 s instead of 91 s.
- `projected_polygons` winds every projected triangle counter-clockwise. A
  closed solid's top and bottom faces project with opposite windings and,
  under the non-zero fill every service uses, cancel to no footprint at all.
  Test fixtures with same-winding caps hid this; use closed, outward-oriented
  boxes when testing plan measurements. It also leaves out every shadow
  without area (`planar::collinear`: all vertices on one line up to the
  rounding of their coordinates, such as a vertical face's), and so do the
  space-boundary projection and coverage's travel cells, before any
  `union_soup`, `Region` or overlay union. Overlay 0.3.5 to 0.3.8 emptied
  whole unions over exactly collinear rings (axiolid/kernel#219, fixed in
  0.3.9), and rounded ones are rarely exact; never hand a shadow without
  area to a union.
- **A locator naming an object is written with `locator!`** (#566), its parts
  joined by `.listed`, `append` or `concat`; `format!` and `push_str` hide the
  object from a store of measurements.
- **Bodiless and unmeasured are different facts.** `with_no_body` says the
  object occupies no volume; `with_unmeasured` says it has a body the host
  could not mesh. Never let a service skip an unmeasured object as if it were
  bodiless: its extent is unknown, so a measurement it could affect refuses.
  Contact measures only the request's candidates and refuses while one of
  them is unmeasured or undescribed; space refuses while a declared role,
  storey member or requested element that could reach the space is; free
  space refuses it as an obstacle, unless its host-declared bound lies
  apart from the scope in plan or wholly at or below the band's bottom or
  at or above its top (the band is open at both ends; pinned by
  `tests/tessellated_placement.rs`
  `an_unmeasured_obstacle_bounded_elsewhere_is_left_out`), or the host
  encloses it in a closed solid (`with_unmeasured_enclosure`, #401), which
  a free-floor search takes as a possible obstacle, and the facade area as
  where the body may lie. With `with_unmeasured_points` (#526) the host
  also names points of the enclosure the body surely reaches; only
  `src/vertical_extent.rs` reads them, and answers an extent only where
  they reach as far as the enclosure both ways (`uncut`): a bound from
  above alone keeps the refusal. `certified_boxes` is the boxes and the enclosure's
  box together. A host-declared
  bound (`with_unmeasured_bound`, or several boxes the body lies within
  the union of, `with_unmeasured_bounds`, #358) only says where the body
  cannot be; an invalid box, or none, is no bound, and more than
  `MAX_BOUND_BOXES` are joined into one. A service skips such an object
  only where every box is apart (free space) and refuses where any one
  reaches (space); never read the boxes as one hull where they are apart.
  `parts_bounds` lists the boxes of a whole's parts that could not be
  composed (mesh boxes grown by deviation, declared boxes), `parts_bound`
  the hull around them; both are `None` when any part is unbounded:
  never skip an unbounded part. `parts_enclosure` puts the parts' closed
  bodies and enclosures side by side for `with_unmeasured_enclosure` (#569),
  `None` when one has neither or is open.
- A geometry set may hold several sources. Evidence about one object (contact,
  proximity, facade area, vertical and directional extent, triangle count, shelf
  length, clear height, derived relationships, a walkability passage, a
  reachable metric route's origin, a tread flight, sloped runs and the headroom
  above a subject) cites that object's source; only
  set-level measurements (a walkability snapshot, a blocked route's
  completeness) take the source given to their constructor.
- `src/lib.rs` keeps the source-scoping contracts and the in-memory conformance
  double. `UnavailableGeometryBackend` remains the explicit "no kernel linked"
  placeholder.
- This crate must remain independent of `axioval-ifc`; proprietary CAD sources are
  first-class inputs.
- Run `cargo test -p axioval-axiolid` plus strict clippy. `tests/contact.rs`
  measures real meshes through the published kernel, not a stub;
  `tests/conformance.rs` protects source scoping.
- Mutation-check decision logic with `scratch/mutate_contact.py` before changing
  how contact is measured.

## Pitfall

Sum products of coordinates about a point of the body, never the world
origin (#452). Signed volumes (`face_normals::signed_volume`, which
`thickness`, `facade_area`, `height_above`, `face_distance`,
`walking_surface` and `drainage` read for orientation), shoelace areas
(`ring_area`, `vertical_surface::plan_area`, `walking_surface`'s `area`,
`height_above`'s `signed_area`, `drainage`'s hull) and first moments and
centroids (`planar::polygon_moments`, `walkable::centroid`,
`placement`'s `centroids`) all run about a first corner and move the
result back where it is a position. About the origin each term at site
coordinates (10⁵–10⁶ m) scales with the distance's square or cube, and
its rounding exceeds a small body's area or volume and can flip its
sign. `face_normals.rs` `site_coordinate_tests` pins a box and a thin
plan 1e6 m and 5.6e6 m out; a new sum of this kind is re-based too, or
taken from the kernel (`axiolid_measure::mesh::volume_properties`).

Depend only on what the registry publishes. The workspace pins `axiolid-*`
0.3.0, except `axiolid-measure` 0.3.9 with the `exact` feature (certified
`boundary_distance` and the `body_*` measurements over several items, in
space and in plan, and the plan measurements `plan_boundary_distance`,
`plan_boundary_clearance` and `plan_overlap`, with `axiolid-brep` 0.3.3 for
the `ExactBRep` hosts register, built by `exact_boundary` with
`axiolid-construct` 0.3.14, `axiolid-curve`, `axiolid-model`,
`axiolid-profile`, `axiolid-surface` and `axiolid-mesh-compile` 0.3.13's
`ReferenceExactCompiler` with its boolean reports and rounding floors
(axiolid-brep-boolean 0.1.5); the tests compile meshes with
`axiolid-mesh-compile` and `axiolid-mesh-boolean-boolmesh`), `axiolid-overlay` 0.3.10 (`minimum_area_rectangle`, the
Minkowski and dilation family, settled `union_soup` output, fast on mesh
soups, features within the caller's tolerance snapped before the exact
arrangement), `axiolid-route`
0.3.7 (`distance_map`, `farthest_point`, weighted maps, `forced_walk`, and `skeleton` behind circulation
maps and corridor ends, with `axiolid-triangulate` 0.3.1) and
`axiolid-inspect` 0.3.2 (volumes, `line_of_sight`, `detect_planes`). Check the
registry source, not the kernel checkout, before relying on an API.

## Waiting on upstream

- axiolid/kernel#173: `overlay`/`Region` snap output to an integer grid, so
  plan areas here are off by ~1.5e-8 of the extent while reported exact.
- `plan_overlap` shows overlap only from planar faces that are not
  vertical, and its search depends on argument order, so both orders are
  asked. Since axiolid-measure 0.3.9 it finds a level face over part of
  another's shadow (a sliver over a slab's edge); overlap between curved
  faces alone is still never shown.
- One-sided disc morphology (`Region::erode_inner` and friends, #163) is
  published in axiolid-overlay 0.3.2. Walkability splits surfaces touching
  nothing into possible pieces with it; surfaces touching others stay
  whole, and metric routing still refuses routes it could report blocked.
- The single-route service still treats the kernel path as a lower bound or
  proposal only; the many-target queries of `axiolid-route` 0.3.2 use a point
  path as a witness only.
- `src/circulation.rs` builds on `axiolid_route::skeleton` (axiolid/kernel#139,
  axiolid-route 0.3.3) and needs axiolid-triangulate 0.3.1 with the fix for
  axiolid/kernel#190; it calls the skeleton directly, without a worker,
  timeout or retry spacings.
- Exact booleans (axiolid/kernel#228, #234, #236): unions, intersections
  other than a half-space clip, and operands the exact compiler does not
  build (named by their family since axiolid-mesh-compile 0.3.40,
  axiolid/kernel#378) keep the mesh alone; so do the general boolean's
  refusals. Round holes
  touching a planar face, an I-beam's root fillets included, are built
  since axiolid-mesh-compile 0.3.13 (#243, #249); a hole a fraction of the
  tolerance off a filleted flange is still refused by name when it needs
  a reading within tolerance (under axis matrices the no-tolerance run
  decides it exactly).
- Since axiolid-brep-boolean 0.1.5 (#251) a report at `Tolerance::ZERO` is
  empty or the boolean is refused (`ToleranceExceeded`). The adapter still
  treats any non-empty report as perturbed, never inferring exactness from
  a magnitude: a reading within tolerance may report a zero magnitude.
- I sections of decimal (IPE, HEA) sizes build at `Tolerance::ZERO` since
  axiolid-construct 0.3.14 (#250). The ZERO-then-METRE fallback in
  `boolean` stays for contacts that hold only up to rounding (above).
- Swept disks (axiolid/kernel#245, #248): sharp corners without a fillet
  radius are mitred again with a `Proven` bound (mesh-compile 0.3.12,
  construct 0.3.13), so such pipes are measured; since mesh-compile 0.3.24
  a corner beside an arc is mitred and a closed polyline sweeps as a loop;
  still refused by name: a fillet radius equal to the disk radius (a horn
  torus), a mitre reaching past its leg. The exact
  compiler (and so `exact_boundary`) still refuses directrices with
  corners.
- Sweeps along an `IfcGradientCurve` (axiolid/kernel#252) are built and
  certified by mesh-compile 0.3.14, from the tube to the mesh only, so the
  host refuses them (#413); a grade break inside the sweep is
  unbounded by name. `exact_boundary` builds one only where
  `exact_directrix` reads a segment or an arc.
- Warped authored faces (axiolid/kernel#254, #257, #261, engine#213):
  since mesh-compile 0.3.14 the compiler reports polygon mesh faces and
  B-rep faces without a surface by the slab width of their corners about
  the fit plane, which hosts declare as returned; a polygon mesh face only
  beyond its tolerance, so the host measures those (#537, `polygon_warp` in
  its `src/warped.rs`, exact within `walking_surface::coordinate_rounding`).
  A boolean with such an
  operand is measured against the exact boolean of its faces as
  triangulated, which says nothing of another reading of them; the host
  bounds that part (#526, its `src/warped.rs`).
- Faces are triangulated by the certified clipper (#260) under
  `PinchPolicy::Accept` (#262). A face ring touching another ring inside
  an edge a neighbouring face shares leaves a T-junction in that face; the
  mesh audit reads the edge as open, so such a body is a surface here,
  never a closed solid (`tests/proximity.rs`). Asked upstream: insert the
  touching vertex into the neighbour's edge too, so the shell closes. The
  same shell closed by a zero-area triangle along the edge is a closed
  solid to proximity (#221,
  `a_closed_box_with_a_zero_area_triangle_is_measured_as_the_box`).
- Pinched rings (axiolid/kernel#253, #262): axiolid-construct 0.3.15's
  plain `triangulate` and the extrusions refuse rings touching at a single
  point; `profile::triangulate_with(rings, PinchPolicy::Accept)` takes
  them for regions and surfaces. Nothing here hands overlay output to the
  construct triangulator: `space.rs`, `free_space.rs`, `plan_span.rs`,
  `envelope_membership.rs`, `linear_quantity.rs`, `elevation.rs`,
  `walkable.rs`, `circulation.rs` and every `Region::new` work through
  axiolid-overlay 0.3.10 (which accepts touching rings), axiolid-measure
  and axiolid-route with axiolid-triangulate, none of which depends on
  axiolid-construct (`cargo tree -i axiolid-construct`), and
  `exact_boundary.rs` extrudes only lowered profiles, which are solids and
  rightly refuse. Any future site that triangulates a region
  through `axiolid-construct` must use `PinchPolicy::Accept`.
  `tests/space.rs` (two rooms meeting at a corner, two regions of 25 m²)
  and `tests/free_space.rs` (an L round a column, a corridor narrowed to a
  point) pin it. Should a later overlay refuse touching rings too, check
  each site above against that release.
- Bodies of several items (axiolid/kernel#229): items under openings are
  cut part by part by the host's lowering (in the host's frame since
  `ifc-geometry` 0.13, openbimrs/ifc#388), so a turned
  wall of several parts touches on planes no axis is normal to and keeps
  the mesh for the surface distance.
- Certified tessellation (axiolid/kernel#231, #232, #235, mesh-compile
  0.3.10): hosts declare each mesh with `compile_mesh_with_deviation`'s
  bound, a boolean's measured against the exact compiler's result. Tapered
  extrusions, sectioned spines, composites holding other curves and the
  booleans the exact compiler refuses stay unbounded, so such a curved
  body is unmeasured at the host.
- axiolid/kernel discussion #175: winding numbers are O(n) per query; the
  deepest-first ordering in `proximity.rs` hides it in practice but not in
  the worst case.

## Objects left out (#410)

`AxiolidGeometry::with_left_out` declares objects a host did not mesh
because no rule of its check can ask about them: neither measured, bodiless
nor unmeasured. Every reader of the set notes a question about one on the
shared `LeftOutWatch` once the host armed it (`arm`, after every service is
built): a per-object reader (`mesh`, `fidelity`, `has_no_body`,
`is_unmeasured`, `void`, `enclosure`, `unmeasured_bound`, `vertical_bounds`,
`enclosing_extent`, `parts_of`, `pieces`, `applied_openings`,
`whole_openings`, `body_note`, `compose`, `parts_bounds`, `unmeasured_of`)
when the object is left out, a reader of the whole set (`objects`,
`unmeasured`, `measured_voids`) always, `exact_boundary` as a reader of
the object once the host registered any exact body and of the whole set
while it registered none (it registers them only when some tessellated
body of the set it meshed has one, so the bodies left out might have made
it register some). A service asking whether one object is unmeasured asks
`unmeasured_of`, never `unmeasured().find(…)`, which is a question about
every object and makes the host check again with every body (#448). Add
the note to every new reader; a service keeping its own copy of objects
(voids, spaces, portals) is watched by the host through the registry
instead. `tests/left_out.rs` pins it.
- `AxiolidGeometry::with_plan_bodies` (#192) holds bodies whose heights are
  not comparable with the others' as a set of their own; each is also declared
  unmeasured in the main set. Only the proximity service's horizontal and
  region distances and `bounds_in_plan` read it (`in_plan`); a new
  measurement may only where no elevation can change its answer
  (`tests/plan_bodies.rs`).
- `src/content.rs` (#409, ADR 0008) digests everything the geometry set
  holds of an object, taking `GeometryData` apart field by field, for
  measurements a host keeps between runs. `measured_content!` states a
  service's content; its `state` must hold everything the service answers
  from beside the set (extend it with any new declaration, and reset a
  digest kept in a `OnceLock` in every builder method). Every accessor of
  `AxiolidGeometry` reading a fact asks first (`ask`, `ask_all`), which also
  records it; `content::tests` `every_accessor_notes_what_it_reads` holds
  them to it. An obstacle a search skips for its box alone is skipped by
  `AxiolidGeometry::near` (`lies_apart`), before anything else of it is
  read, and the list may be read in no other way (#549), so the
  answer survives an edit to it elsewhere; use it only where being apart
  alone, by exactly that condition, leaves the answer as it is. A
  search for whatever stands in a region reads `AxiolidGeometry::within`
  (#549), never `objects()`, which makes the answer depend on every body.
  What a host declares to a service is held in `content::Declared`, which
  digests it again after any change. The space service states the role and
  storey declared of an object as part of that object's digest. Its boundary
  gaps read the bodies within `BOUND_MARGIN_M` of the space's box in plan:
  farther off nothing `stands_on` its boundary (#559). Unallocated regions
  still read every body. A search of a request's list in several boxes goes
  through `near_any`, which notes the boxes once for the list; `sight.rs`
  reads a blocker only for a view one of whose boxes (`cone`) it meets, and
  every view notes what it reads though an earlier one read the body.
  Services without a `content`
  (derived relationships, envelope membership, glazing, triangle counts,
  vertical extents) are measured again in every run.

## Time limits in tests (#576)

A test never holds its work against the wall clock, which grows with whatever
else the machine runs. Count steps where there are any (`Work::spent`,
`thinning`); otherwise take the time a core worked from
`tests/support/processor_time.rs`: `Work` for the test's own thread, `output`
for a child process with all its threads, the only one of the two that sees
work handed to other threads. The command line's tests take it from here by
path. Take the shortcut out once to see the test fail.
- `src/walking_surface/rail_ends.rs` and its `trace.rs` (#626) find a handrail's
  ends on its body and measure what each meets. `trace` samples the surface in
  each triangle's own directions (never on a grid of the model's axes: the
  answer would turn with it) and links samples up to the joint, once and again a
  spacing farther; an end found once only is uncertain. Samples only find an end:
  its place, direction and distances come from the mesh's own faces, and a
  rounded end's from samples widened by their spacing. A rounded end beside a
  branch leaves its ball more than once; `crowded` looks for it along the
  straight parts nearby and lists it as uncertain, never as sure: a bend looks
  much alike. Never take an unmeasured
  or undecided target for nothing. `tests/rail_ends.rs` pins every case at five
  turns.
