# Walkability topology

`WalkabilityService` converts a complete geometry scene into a source-neutral graph of derived walkable regions. Axiolid or another trusted geometry backend owns free-space extraction, obstacle subtraction, portal verification, and region decomposition.

The request supplies deterministic source-qualified sets of:

- walkable surface objects;
- entrance or portal objects;
- obstacle objects;
- the required clear width and optional elevation band;
- verified-portal and moving-envelope policy;
- typed vertical connectors (`VerticalConnector`: an object and its
  `VerticalConnectorKind`, `Lift`, `Ramp` or `Stair`), given with
  `WalkabilityRequest::with_connectors`;
- optionally, stated clear widths of entrances
  (`WalkabilityRequest::with_stated_clear_widths`): what the rule reads from
  its source as the width a door's leaf and lining leave. Each must be
  finite, positive and name a requested entrance once, or the request is
  refused (`InvalidStatedClearWidth`);
- optionally, swept doors (`WalkabilityRequest::with_swept_doors`): the
  doors whose leaves' swing sectors are obstacles (see
  [Door swings as obstacles](./free-space.md#door-swings-as-obstacles));
- optionally, an obstruction depth (`with_obstruction_depth`, metres):
  whatever an obstacle occupies within that distance of a surface's plan
  boundary does not obstruct it, so a skirting or a pipe along the wall
  leaves the width between the walls;
- optionally, a surface gap (`with_surface_gap`, metres): surfaces whose
  plans lie at most that far apart at overlapping heights are joined as if
  they touched, the gap walkable unless an obstacle fills it. Both
  tolerances default to zero and must be finite and non-negative
  (`InvalidTolerance`);
- optionally, a surface step (`with_surface_step`, metres): the highest step
  a body takes between the floors of two surfaces that touch or that a
  portal joins. Without one, the default, a step of any height joins them.

Semantic selectors run before this service. IFC placements, meshes, B-reps, and native kernel types never enter the request.

## Snapshot guarantees

A `WalkabilitySnapshot` is accepted only when it carries complete exact provenance. A backend may declare requested obstacles it bounded rather than measured (`with_possible_obstacles`, any other object is `UnexpectedMappedObject`); no passage is proven through them and no upper bound rests on them, so a route they may block is at most `Indeterminate`. It may likewise declare requested surfaces whose floor it does not know exactly, each with why (`with_undecided_surfaces`, any other object is `UnexpectedMappedObject`); no passage is proven over them and every connection they could give is a possible one. `undecided_surfaces_between` names those a possible route between two objects could use. Every passage must have exact reviewable evidence, declared endpoints, and a conservative clear-width interval. Duplicate passages, unrequested object mappings, and portals outside the request policy are rejected.

Object-to-region membership lets reusable capabilities ask whether selected spaces, entrances, or components share traversable free space without exposing backend cells as model objects.

A passage inside one surface that no body of the request's width can pass
may carry a `WalkableStretch` (`VerifiedWalkablePassage::with_stretch`):
the surface, a position (plan coordinates and the floor's elevation, in the
model's coordinates), what limits it (`StretchLimit`: `Narrow` when the
surface's own shape does, `Obstructed` when obstacles standing on the floor
or swung doors do, `Low` when obstacles hanging in the headroom band do),
the obstacles found there that the limit depends on, and for a low stretch
the headroom they leave. The snapshot accepts a stretch only on a passage
that names no portal or connector, whose upper width bound lies below the
request's width, on a requested surface, relating requested obstacles or
swept doors (`InvalidStretch`). The position locates the stretch for a
reviewer; it is never a measurement.

## Three-valued routes

For the request minimum width, the engine evaluates two deterministic graphs:

1. **definite graph:** passage lower bound meets the width;
2. **possible graph:** passage upper bound meets the width.

A passage that climbs through a connector names it
(`VerifiedWalkablePassage::with_connector`); a passage names a portal or a
connector, never both, and the snapshot accepts a connector passage only for a
requested connector of the same kind. `route_between_avoiding` evaluates both
graphs without the passages of the forbidden kinds, so a rule that forbids
`Stair` sees a stairs-only connection as `Unreachable`.

A route in the definite graph is `Reachable`. No route in the possible graph is `Unreachable`. A route only in the possible graph is `Indeterminate`. Approximate width evidence therefore cannot become a pass or a false negative.

A rule can judge passages itself on top of their widths with
`route_between_admitting`: a `PassageAdmission` per passage, `Admitted`,
`Undecided` or `Refused`. The definite graph keeps only admitted passages and
the possible graph drops only refused ones, so a passage the rule cannot
decide (a door whose required width it cannot read) can only make a route
`Indeterminate`. `route_between_avoiding` is the admission that refuses the
forbidden connector kinds.

When a route is `Unreachable`, `blocking_passages` names what blocks it: the
passages leaving the regions the possible graph reaches from the origin
that lead, widths and admission ignored, towards the destination without
re-entering those regions. Every route crosses one of them after it last
leaves the reached regions, so they form a cut; a block that only guards
some other region is left out. The list is empty when nothing joins the
two at all.

## The Axiolid backend

`AxiolidWalkabilityService` (in `axioval-axiolid`) implements this contract
over host-supplied meshes. Surfaces, entrances, obstacles and connectors are
the request's; the host declares only what a mesh cannot show: the void of a
bodiless opening and, optionally, a door's clear width. A clear width the
request states counts as one the host states; where both do, the narrower
counts, and a stated width bounds even an opening's void from above.

- **Surfaces.** A surface the host declares a volume (a room;
  `AxiolidWalkabilityService::with_volume`, every `IfcSpace` from IFC) is
  walked in: its floor is its underside. Any other is a solid walked on (a
  slab, a landing): its floor is its top (#530). Either must be one
  horizontal plane of an exact closed body, else the surface is undecided
  (below). A mesh does not show which of the two a body is: a room whose
  floor steps under a flat ceiling has the shape of a slab thinning over a
  recess. A read surface's free region is its plan footprint
  minus, for every obstacle, the plan projection of the part of the obstacle
  inside the headroom band: the request's band measured from the floor, or
  a room's own height without one. A slab has no height of its own, so
  without a stated clear height it is undecided. An obstacle touching the band only at
  its ends does not obstruct, so a lintel at the band's top leaves the door
  open.
- **Portals.** A portal's corridor is its plan extent along the wall,
  extruded through its thickness until the first selected surface on each
  side (within 1 m), minus the obstacles in the band above its own sill. The
  portal's own body is open: its leaf and lining are not obstacles. A
  selected room or entrance never obstructs, even when the obstacle selection
  also picks it.
- **Slabs as obstacles.** A slab the request selects as a surface and as an
  obstacle obstructs every surface but itself (#531). Where its body reaches
  through the upper end of a headroom band it surely blocks it, a gallery
  1.8 m over a floor for a body 2 m high. Where it ends inside the band a
  body might stand on it instead, so it only keeps the walk below from being
  proven. A slab whose top lies level with a room's floor or a portal's sill
  touches the band and does not reach into it. Over a stair or ramp it can
  keep the climb from being proven, never refuse it, since a flight's body
  often reaches into the slab it ends at.
- **Slabs under rooms.** A slab joins what overlaps the clear height above
  its floor, so a room on it touches it at its top. It may run through under
  walls and doors: a portal standing on it is cut out of its free region and
  passed only as a portal. A portal opens onto a room before the slab that
  carries it, and of slabs equally near onto the one nearest its sill; the
  same slab may lie on both sides. What a slab's headroom reaches is joined
  for certain only at its own level (within 1 µm) or where its body overlaps
  another slab's in height, as two slabs always were, or holds the sill;
  anything further off, a
  sill above the slab or a ledge, stays possible, and the passage says how
  far off (`VerifiedWalkablePassage::doubt`). So does a portal whose face
  the slab only begins off, farther than the surface gap: nothing carries a
  body over the stretch between. Nothing shows that a room is
  open towards the slab beyond its edge, so a walk between the two is proven
  only within the room.
- **Budget.** The proofs of a snapshot's walks take at most 4 billion steps
  together, counted and never timed. Past them no walk is tried: its passage
  is possible at most, marked untried, and its doubt names the budget; widths, separations and
  what was proven before stand
  ([Accessible routes](./performance.md#accessible-routes)).
- **Regions.** `surface:{id}` per surface and `portal:{id}:-`,
  `portal:{id}:+` per entrance, mapped to their objects. Each surface stands
  for a hub where the body provably fits; each portal face for the landing
  in front of it.
- **Passages.** A *spoke* joins a surface to the portal face opening onto
  it. A *crossing* joins a portal's two faces and names it; its width is at
  most the longest free interval of the portal's mid-line, since a crossing
  body covers a chord of its own diameter there, and at most a stated clear
  width. Surfaces and portal faces that touch in plan at overlapping heights
  are joined without a width bound, and a connector joins every pair of
  surfaces whose floor lies within 1 m of its height range and plan.
- **Climbs and rides.** A stair or ramp is measured as for metric routing
  (see [Across levels in the Axiolid backend](./metric-routing.md#across-levels-in-the-axiolid-backend)):
  an exact straight flight or one-run ramp whose ends fill a rectangle,
  its landings half the width plus 1 mm outside its walking line's ends,
  each on the one joined surface whose footprint holds it and whose floor
  lies at the end's elevation (within 1 µm), a room before its slab. The passage between those two
  surfaces is bounded above by the flight's or run's narrowest width, and
  from below by it when the width admits the body, the walking-surface
  headroom above it against the request's obstacles clears the band's top
  (the lower surface's own height without a band), and the sweeps from the
  lower hub to the lower landing and from the upper landing to the upper
  hub are proven. Headroom surely too low bounds it at zero. A lift rides
  between two joined surfaces within its height range when the body at
  the first one's hub lies inside the lift's exact plan and a sweep from
  that point to the second one's hub is proven on it: a definite passage
  of the request width. Every other connector passage has no lower bound.
- **Definite passages.** A passage's lower bound is the request width only
  when the sweep of the body along a witness path (hub to landing, or
  landing to mid-line to landing) is proven inside the free region, and, for
  a crossing, the leaf and lining admit the body: a bodiless opening does, a
  door only through a stated clear width. Otherwise the lower bound is zero.
  Every definite passage ends where the next begins, so a definite route
  concatenates proven sweeps.
- **Proof without one-sided erosion.** `axiolid-overlay` 0.3.0 erodes by a
  round-joined approximation of a disc without stating on which side of the
  exact erosion it lies, so the backend does not use it. Paths are proposed
  by `axiolid-route` through the free region less an enclosure of its
  boundary's disc sweep, which lies inside the exact erosion, and only
  proposed. A path is a witness once an outer
  polygon enclosing its exact sweep (segment rectangles, polygons
  circumscribing the discs at its vertices, all grown by 0.1 mm) leaves
  nothing outside the free region under exact booleans.
- **Evidence.** Every passage cites the source of the object it measures (the
  surface of a spoke or surface pair, the portal of a crossing or portal
  face, the connector of a climb), so in a set federating several files it
  names that object's own file. The snapshot's completeness is set-level and
  cites the source the host gave the service.
- **Door swings.** The request's swept doors (`with_swept_doors`, see
  [Door swings as obstacles](./free-space.md#door-swings-as-obstacles)) are
  obstacles on every surface a sector stands on. Hubs stand clear of every
  swing's circumscribed polygon; a portal's landings, spokes and crossing
  are proven clear of every swing but the portal's own, which the body
  walks through. Mid-line width bounds ignore swings, so they stay upper
  bounds.
- **Pieces.** A surface that touches no other selected surface and that no
  connector joins is split into its possible pieces: its footprint eroded
  from outside (`Region::erode_outer`) by half the width less 0.1 mm, less
  the obstacles' band footprint and every swing's inscribed polygon grown
  from inside by as much. Every centre of the body clear of walls,
  obstacles and swings lies in one piece with a 0.1 mm disc around it.
  `surface:{id}` is the piece holding the hub (the first when there is no
  hub) and `surface:{id}#{k}` every other one, all mapped to the surface. A
  body leaves the surface only through a portal's half on that side or the
  portal's own swing, so a portal face is joined to each piece within half
  the width (and 0.1 mm) of them, grown from outside, and to the hub's piece
  always, with no width (`:separated` in its locator) when it is not within
  reach. Two faces whose such zones meet are joined without a width bound,
  since a body may pass between them without standing wholly on the
  surface. A surface touching another, or joined by a connector, stays one
  region, unless one of them is a slab.
- **Pieces with a slab.** The surfaces joined to a slab, directly or through
  others, are split together: their union (closed by 0.05 mm, an undecided
  surface counted as floor all over) less the portals standing on a slab,
  the swings standing on every one of them and what obstacles surely occupy
  in the band common to all their floors, eroded as above. Whatever level it
  stands at, a body's centre lies in one piece. Each surface has the pieces
  it meets (`surface:{id}#{k}`), and two surfaces are joined piece by piece.
  Portal faces, connectors (within 1 m and half the width of the box around
  one) and undecided surfaces are joined to the pieces in their reach. So a
  wall between two rooms on one slab separates them, and a door in it joins
  them by its own width. Past a budget the group stays whole.
- **Stretches.** Two pieces lying in one polygon of the surface's footprint
  are joined by floor too narrow for the body. Each such pair is joined by
  a passage with an upper width bound of the width less 0.2 mm (the pieces
  are separated at half the width less 0.1 mm) and a stretch: where the
  footprint that bodies centred in neither piece cover (each piece grown
  from outside by half the width) comes next to both pieces, or, failing
  that, where the pieces come closest. The limit is `Low` when the pieces
  merge once the obstacles hanging above the floor are left out, else
  `Obstructed` when they merge without any obstacle or swing, else
  `Narrow`; the stretch relates the obstacles (and, when obstructed, the
  swung doors) of that kind meeting its area, and a low one the headroom
  under the lowest of them. The hub's piece is then joined to a portal face
  only through the stretches, not by a passage of width zero. A face whose
  zone reaches no piece at all keeps its passage of width zero to the hub's
  piece, with a stretch in front of the face classified the same way
  (`:separated:<limit>` in its locator).
- **Obstruction depth.** An obstacle's band footprint counts on a surface
  only beyond the depth from the footprint's boundary. Where that lies is
  bracketed by the one-sided erosions of the footprint: witnesses are
  proven against what lies beyond `erode_outer` (tolerating less than the
  exact depth), while mid-line width bounds and possible pieces use what
  lies beyond `erode_inner` (tolerating more). Portal corridors are not
  tolerated.
- **Surface gap.** Surfaces within the gap of each other at overlapping
  heights are joined as touching surfaces are, and stay whole. The points
  within the gap of both footprints (`dilate_inner` of each, intersected)
  are floor for the witness between their hubs, less what any obstacle
  occupies there (obstacles are gathered over each floor grown by the gap,
  nothing tolerated) and every circumscribed swing; the passage's locator
  says `gap<=`.
- **Steps.** A passage between two floors at different levels states the step
  (`VerifiedWalkablePassage::step`, `:step=<metres>` in its locator), with or
  without a limit (#532). Two surfaces further apart in height than the
  request's step are not joined: a passage of width zero names them, and only
  a connector joins them. A portal is crossed for certain where its sill lies
  within the step of the floor on each side, and surely not where no floor on
  one side lies within it of any on the other, directly or over the sill
  (where the nearest side lies a step too far off the sill, every floor within
  1 m and a step of the sill counts); in
  between, or where an undecided surface or another portal reaches the face,
  the crossing stays open. A slab selected as an obstacle too surely
  obstructs a floor it rises above by more than the step. Heights compare
  within 1 nm.
- **Bounded obstacles.** An obstacle that could not be measured (a face
  whose boundary crosses itself, say) but whose body the host bounds, by a
  closed solid it lies within or by boxes it lies within the union of, is
  a possible obstacle inside that bound (#422): its band footprint (the
  enclosing solid's, or the plan boxes reaching into the band) is avoided
  by every witness, landing, hub and portal sweep, but never enters the
  sure obstacles, the possible pieces or a crossing's mid-line bound. A
  route through the bound is therefore at most `Indeterminate`, never
  `Unreachable` because of it, and every route clear of it is decided as
  usual. The snapshot names these obstacles
  (`WalkabilitySnapshot::possible_obstacles`) and its locator ends in
  `:bounded-not-measured=<ids>`.
- **Undecided surfaces.** A surface that is a tessellation, is not closed,
  whose floor steps or slopes, or that was not measured but is bounded leaves the
  snapshot standing (#514): the snapshot is built from the others, and the
  undecided one, `surface:{id}`, only adds possible passages, without a
  width bound, to whatever it may join. Its plan lies in its mesh's plan
  grown by the certified deviation (else in the box around it), its
  elevations within its certified extent. It joins the surfaces within the
  surface gap of that plan, the portal faces it touches or could be the
  nearest side of, and the connectors its floor may lie within 1 m of. A
  room it may touch stays one region (with a slab they are split together);
  a portal face it may lie before
  the nearest side of is *contested*: neither its spoke nor its crossing is
  proven, and the crossing's upper bound takes the whole undecided plan as
  free. A climb whose landing it may hold is unmeasured.

  So a definite route uses exact surfaces only and is a real one, and a
  route absent from the possible graph would not exist with the undecided
  surface walkable all over. The evidence locator lists the surfaces
  (`:undecided-surfaces=<ids>`).

  An undecided volume joins what overlaps its own height range and
  obstructs nothing. An undecided slab joins what lies up to the clear
  height (at least 1 m) above where its upward faces may lie; and where the
  request selects it as an obstacle too, it is a possible obstacle in every
  headroom band it may reach into, below it or beside it, and over a stair.
- **Refusals.** `WalkabilityError::Unavailable` for moving envelopes (use
  swept doors instead), unmeasured obstacles or surfaces without a bound,
  undescribed obstacles or surfaces, tessellated portals or obstacles inside
  a band, portals without a single through-direction and
  portals opening onto two surfaces at the same distance.

Verdicts available today: `Reachable` wherever a sweep is proven;
`Unreachable` where every connection needs a portal narrower than the width
(geometrically or by a stated clear width), a forbidden connector kind, or
nothing joins the surfaces at all; `Indeterminate` otherwise, notably for a
door whose clear width is not stated, a crossing whose landing is obstructed,
and a route through a connector that is not measured as above. A gap narrower than the width inside a
surface that touches no other surface splits it into pieces, so a route
needing that gap is `Unreachable`, its cut the located stretch between the
pieces (or, in front of a face where the body fits nowhere, the stretch
there); inside surfaces that touch, or that the surface gap joins, such a
gap is still not detected and can only make a route `Indeterminate`.

The `accessible-route` capability (see [capabilities](./capabilities.md#accessible-route)) is built on this contract: one snapshot for its mobility profile, its own admission per passage, and the blocking passages as the related elements of a finding.

Corridor metric lengths remain owned by the separate metric-routing service. End-clearance placement remains owned by the free-space placement service.
