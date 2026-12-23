# Clash, interference and distance

Clash and distance checks are split along the ADR 0004 seam. The engine owns
the contracts and the broad-phase candidate search. A geometry adapter measures
pairs. The capabilities in `axioval-rules` decide what a measurement means
against declared tolerances.

## Broad phase: candidate search

`candidate_pairs(subjects, counterparts, margin_metres)` returns every
subject/counterpart pair whose boxes lie within the margin, in identity order.
It uses sweep-and-prune along x, and its cost is near-linear in the object
count plus the number of pairs it reports.

The search is **complete**, so a pair it does not report is proven farther
apart than the margin. Two properties make that true:

- It works on `ObjectBounds::enclosing()`: the mesh extent grown by the
  object's chord deviation. A tessellated cylinder's true surface bulges past
  its chords, so the mesh box alone could discard a real clash.
- It discards pairs by the Euclidean gap between boxes. That gap never
  exceeds the gap between the bodies inside the boxes.

Distances in a projection need their own pruning, because no projected
distance is bounded below by the box gap in space: two bodies on different
storeys can be close in plan. `projected_candidate_pairs` prunes each
projection by the gap that bounds it:

| Projection | Discarded when |
|---|---|
| `minimum_3d` | the Euclidean box gap exceeds the margin |
| `horizontal` | the plan box gap exceeds the margin |
| `plan_overlap` | the boxes do not meet in plan |
| `vertical` | the plan box gap exceeds the footprint offset, or the vertical box gap exceeds the margin |
| `vertical`, `above` | as `vertical`, with the gap from the subject's top up to the counterpart's bottom; or the counterpart's box lies wholly below the subject's |
| `vertical`, `below` | the mirror image of `above` |

A directed search keeps a pair when either orientation the groups allow
qualifies: an object in both groups is reported once, and the capability
measures the pair from each of its ends. Each rule is proven against the
exhaustive search in its tests, disjoint and overlapping groups alike.

An object may be in both groups, which is how a group is checked against
itself. It is never paired with itself, and each unordered pair is reported
once, with the lesser identity as subject whenever that orientation is allowed.
If one object is supplied twice with different extents, the search is refused.

A pair whose bodies share material is left out before the narrow phase:
`ProximityService::shares_body` says when one is a whole measured as the
union of its parts and the other one of those parts, at any depth, or two
wholes hold a part in common (see [CLI](./cli.md)). Such a pair is one body
counted twice, so no clash, containment or distance capability ever reports
or refuses it. The default answers `false`, right for a service that
measures no body through its parts.

## Narrow phase: `ProximityService`

A `ProximityService` answers two questions:

- `bounds(object)` gives an object's axis-aligned extent and its
  `GeometryFidelity`.
- `measure_proximity(request)` gives a `ProximityEvidence` for one pair:
  - the **separation** between the surfaces (zero when they meet);
  - the **plan overlap** area of the two footprints, `None` when the
    service could not measure it (no clash class rests on it, so an
    unmeasured plan overlap leaves the pair measured);
  - the witnessed **penetration** depth;
  - an optional **containment** (`BodyContainment`), when one body lies
    inside the other without their surfaces meeting: wholly, or, for a body
    of several items, with some of them (`SubjectPartInsideCounterpart`,
    `CounterpartPartInsideSubject`);
  - the **overlap extents**: how far the intersection reaches along x, y
    and z (`OverlapExtents`), with `horizontal()` the narrower plan axis and
    `vertical()` the z extent;
  - the **Hausdorff distance** between the two surfaces: the farthest any
    point of either surface lies from the other, zero exactly when they
    coincide;
  - the **intersection volume** (`IntersectionVolume`): the volume the two
    closed bodies share, with each body's own volume.

The service measures and never decides. Two limits of the measurement are
explicit in the contract:

- **Zero separation is ambiguous.** A slab resting on a wall and a pipe
  through it both have surfaces that meet. Penetration tells them apart. It is
  the depth of the deepest point the adapter found inside the other body: a
  lower bound on the true depth, never an overestimate. Only a closed solid
  has an inside. A sheet entering a wall is measured against the wall, since a
  surface has no volume of its own. Two open surfaces report `None` rather
  than zero.
- **A pair passes only where its depth is bounded.** The witnessed depth is
  that of the points tried, so a deeper spot between them would pass unseen. The
  clash rules therefore ask the service about their tolerance
  (`ProximityRequest::with_penetration_limit`), and it answers an upper end of
  the depth (`penetration_upper_metres`, #572). A pair whose upper end is within
  the tolerance passes, one witnessed beyond it is a clash, and one between is
  not evaluated and names both ends. A service that states no upper end leaves
  every pair open that is not surely apart. An overlap thin along some direction
  bounds nothing: a plate through a wall shares a region as thin as itself, deep
  in the wall. The Axiolid adapter bounds the depth in two steps:
  - along the axes and the normals of both bodies' greatest faces, a shared
    point leaves a body no later than at the whole body's end;
  - else everything straight above or below a face within the tolerance is taken
    out of the region the ranges leave. What is left over and holds both bodies
    is a deeper witness; what holds one alone shares nothing. It is halved up to
    a budget, past which the pair stays open.

  Bodies known within a deviation are held to the tolerance less both
  deviations, so one meeting it that closely is open. A face between two items of
  one body, a micrometre apart or less, is no surface of it: a pipe's end is as
  deep in a wall of thin layers as it reaches, not as it is from the next joint.
- **A limit is met within the rounding.** The capabilities compare a depth, a
  separation, an extent, a surface distance or a shared volume with its limit
  as every measured value is compared (see
  [Expressions](./expressions.md)): a depth within 2 nm of
  `penetration_tolerance_metres` is at the tolerance and does not exceed it, and
  a separation within 2 nm of `clearance_metres` keeps it. Bodies drawn to
  overlap by exactly the tolerance are thus no clash wherever they stand.
- **Tessellation is approximate.** A mesh registered as a tessellation of
  curved faces carries a chord deviation. The evidence for a pair combines the
  deviations of both bodies, sets `Evidence::exact` to `false`, and offers
  `separation_interval_metres()`: the range the true separation can lie in.
  `ProximityEvidence::try_new` refuses evidence whose exactness disagrees with
  the fidelity, so a tessellation cannot be presented as fact.
- **Exact boundaries certify the separation.** A service that also measured
  the bodies' exact boundaries attaches a certified interval with
  `with_certified_separation`. `separation_interval_metres()` is then its
  intersection with the fidelity's interval, and `certified_separation()`
  returns it; an interval missing the fidelity's is refused. The evidence
  stays approximate: only the separation is narrowed.
- **Shape comparisons are intervals.** Overlap extents and the Hausdorff
  distance are `LengthInterval`s the true values lie in, attached with
  `with_overlap_extents` and `with_hausdorff`. They are not points even for
  exact geometry: an extent's lower bound is witnessed and its upper bound
  proven. Extents need a penetration measurement (two open surfaces share no
  volume), and bodies apart at the surface that do not contain one another
  report an empty intersection. A Hausdorff distance below the separation is
  refused. Both are optional: a service that does not measure them leaves
  the questions they answer open.

- **Volumes are certified.** The shared volume and both bodies' volumes
  are `VolumeInterval`s in cubic metres, sure to contain the true values,
  attached with `with_intersection_volume`. The shared volume never
  exceeds either body's; open surfaces enclose none, so a pair without a
  penetration measurement cannot carry one; bodies apart at the surface
  and not holding one another share none; and a body said to lie inside
  the other shares its whole volume with it. `ratio_of_smaller()` bounds
  the shared volume's share of the smaller body, rounded outward. A
  service that does not measure volumes leaves them `None`.
  A volume may also carry bounds on what one body has outside the other
  (`with_subject_outside`, `with_counterpart_outside`). They narrow the
  share where the bodies' own volumes are known only roughly: the share is
  at least one less the outside volume's upper bound over the smaller
  body's lower bound, and, where that body is surely the smaller one, at
  most one less the outside volume's lower bound over its own upper bound.
  The Axiolid service attaches them for an exact body of several closed
  items against one closed solid: a chair whose legs run into its seat,
  which the volume kernel refuses as one self-intersecting mesh, or a body
  with one item inside another, which it would count twice. What lies
  outside the other body is between the largest item's outside part and the
  sum of them (#312).

The volume two bodies of several items share is bounded as the union of what
each item of one shares with each item of the other (#536), as a body's own
volume is: material two items of one body both fill counts once. It is exact
for an item inside another and for convex items running into each other in a
chain, and an interval where three or more fill one place or an overlap of
curved or hollow items is cut through.

### Where a pair meets

A finding naming two objects and a locator does not say where they meet:
a viewer framing a 15 m wall and the duct through it frames the wall. So
the evidence of a measurement in space may carry its **witness**
(`Evidence::witness`, an `axioval_ir::Witness`, #388), and every finding
citing that evidence (a clash, a clearance shortfall, a distance) carries
it in its report:

- `kind` says what the two points stand for. `separation` is the closest
  pair of the measured surfaces, `point_a` on the subject and `point_b` on
  the counterpart, as far apart as the measured separation.
  `penetration_into_counterpart` is the deepest point of the subject found
  inside the counterpart (`point_a`) and the nearest point of the
  counterpart's surface (`point_b`), where the subject leaves it;
  `penetration_into_subject` the same the other way round, `point_a` still
  on the subject's side. Their distance is the witnessed depth, a lower
  bound on the true one. Bodies sharing volume are witnessed by their
  penetration, bodies apart (or merely touching) by their closest pair.
- Each point carries `deviation_metres`: the true geometry it stands for
  lies within that distance of it. Zero for exact bodies (up to the
  rounding of the coordinates, as every exact value), the body's chord
  deviation for a tessellation, widened by the rounding of the conversion
  into model coordinates.
- `extent`, for bodies sharing anything, brackets the box of the shared
  region: `outer` is sure to contain it (the overlap of the bodies' own
  boxes), `inner` is spanned by points witnessed in it (where an edge of
  either crosses the other's surface, vertices of either inside the other),
  shrunk by the deviations, so the region's own box contains it. For
  polyhedra the two coincide; an `inner` box nothing was witnessed for is
  left out, never guessed.

Coordinates are the source's model coordinates in metres, as every
position the engine reports: a [local frame](./adapters.md#axiolid) the bodies
were measured in has been undone. The closest pair of two parallel faces
is not unique, so a witness is one pair realizing the value, not the only
one. In a report:

```json
"witness": {
  "kind": "penetration_into_counterpart",
  "point_a": {"metres": [2.0, -0.1, 1.5], "deviation_metres": 0.0},
  "point_b": {"metres": [2.1, -0.1, 1.5], "deviation_metres": 0.0},
  "extent": {
    "inner": {"min": [1.9, -0.1, 0.0], "max": [2.1, 0.1, 3.0]},
    "outer": {"min": [1.9, -0.1, 0.0], "max": [2.1, 0.1, 3.0]}
  }
}
```

(two walls 0.2 m thick crossing at right angles, over their 3 m height).

A witness is geometry evidence and is checked against the measurement it
witnesses. `ProximityEvidence::with_witness` refuses a pair not as far
apart as the separation or witnessed depth (to `WITNESS_ROUNDING_METRES`,
a micrometre, and the points' deviations), a separation witness of bodies
sharing volume, a penetration witness without a positive depth, an extent
of bodies sharing nothing, and an outer box narrower or an inner box wider
than the measured `OverlapExtents`; evidence handed to `try_new` with a
witness already on it is refused, so none escapes the check.
`ProjectedDistanceEvidence::with_witness` takes only a closest pair, only
for `Minimum3d`, and only one inside the distance interval;
`from_proximity` keeps a separation witness. No other projection's
distance is witnessed by a pair of points in space, so it carries none.
A service that cannot find the spot leaves the witness out: the
measurement stands, the spot is never estimated.

### Extents along the bodies' own axes

`measure_overlap_along(request)` answers what world axes cannot: how far the
intersection reaches along stated directions, such as each body's placement
axes. An `OverlapAlongRequest` names the two bodies and one to six unit
directions; `OverlapAlongEvidence` holds one `LengthInterval` per direction,
in request order, witnessed below and proven above like `OverlapExtents`,
and exact exactly when the geometry is. The default method refuses with
`UnsupportedProjection`, and the handle refuses evidence for another
request, so a service that does not measure them fails closed.

### Distance to a class of faces

`measure_face_distance(request)` answers what cover and protrusion checks
ask: how far a body lies from one class of another body's (the host's)
faces. A `FaceDistanceRequest` names the body, the host and a `FaceClass`:

| Class | Host faces whose outward normal |
|---|---|
| `top` | points upwards within 45° of vertical (z component at least √½) |
| `bottom` | points downwards within 45° of vertical |
| `side` | lies between: walls' faces and ends |
| `any` | every face |

The answer is a signed distance. With `F` the selected faces, each point of
the body counts `+d(p, F)` when it lies in the host (boundary included) and
`-d(p, F)` when it lies outside; the body's distance is the least of them.
Positive is a cover (the whole body inside, that far from the faces),
negative a protrusion (part of the body outside, the farthest of it that far
from the faces), zero a body reaching the faces. It is a
`SignedDistanceInterval` sure to hold the true value, a point only when the
measurement proves one. The default method refuses with
`FaceDistanceError::Unsupported`, so a service that does not measure face
distances fails closed.

### Distances in a projection

`measure_distance(request)` answers a narrower question than
`measure_proximity`: the distance between two bodies in the request's
`ProximityProjection`, as a `ProjectedDistanceEvidence` interval.

| Projection | Distance |
|---|---|
| `Minimum3d` | shortest distance between the surfaces in space, also for a body [inside another](#a-body-inside-another) |
| `Horizontal` | plan distance between the footprints; zero when they meet |
| `Vertical { footprint_offset_metres, direction, surfaces }` | gap between the vertical extents (bottom to top) of bodies above one another, one-sided with a direction; with `surfaces` `Between`, from the subject's top or bottom to the counterpart's top, bottom or nearest surface over the subject's footprint |
| `PlanOverlap` | zero when the footprints overlap with positive area |

#### A body inside another

A distance in space is measured between **surfaces**. A pipe run in the
middle of a wall 0.5 m thick is 0.2 m from the wall's surface and in the
middle of its material, and which of the two a check needs depends on what
the objects are. So a `Minimum3d` distance carries both: the interval is the
surfaces' distance, and `ProjectedDistanceEvidence::enclosure()` (#542) says
whether either body lies inside the other clear of its surface:

| `Enclosure` | Meaning | Taken as solids |
|---|---|---|
| `Outside` | neither lies inside the other; also where the surfaces meet or cross | the surface distance |
| `Inside(BodyContainment)` | one body, or a part of it, surely lies inside the other | 0 m |
| `Undecided(why)` | it could not be told | 0 m or the surface distance |

Inside means inside the material: a body in the cavity of another, or in the
room a ring of walls encloses, is `Outside`. Evidence built without
`with_enclosure` is `Undecided` for any distance above zero: a service that
does not look has not shown that there is no enclosing body. Every other
projection already measures zero there and is always `Outside`.

A capability reads the pair by what its source's vocabulary says the objects
are (`TypeHierarchyService::nature`):

- **Two physical objects**, one inside the other, are 0 m apart.
- Where **either is spatial, a void or virtual** (a space, an opening), the
  surface distance stays: how far a device is from the walls of its room.
- Where a nature is **not known** (a group, a kind the source does not map,
  no hierarchy), or the enclosure is undecided between two objects that may
  be solids, both readings stand and a check is decided only where they
  agree. A pipe 0.2 m inside something unknown keeps no 0.3 m either way, and
  is not evaluated against 0.1 m, naming both objects and what is not known.

Every reader of a distance in space reads it so:

| Reader | Reading |
|---|---|
| `distance` with `minimum_3d` (`distance_items`) | by nature |
| the measured values `distance`, `count_within`, `sum_within`, `min_within`, `max_within`, `mean_within`, and every rule judging them | by nature |
| `space-distance` with `closest` (`distance_rows`) | by nature: spaces keep the surface distance |
| `opening-zone` with `support_gap` | as solids: a support let into the host touches it |
| `stair-geometry` and `ramp-geometry`, rails joined end to end | as solids: a rail within another is joined to it |

The readers of the full measurement (`measure_proximity`) keep both apart
themselves. `clash` and `clash-matrix` put a pair into the containment class
before they look at a clearance, and derived relationships read the
containment first. Compartments joining spaces, `containment` joining outer
elements that meet, and a comparison's coinciding surfaces ask for the
surfaces.

`measure_region_distance(request)` measures from a stated region instead of
a body: the plan distance from a `ConvexPlanRegion` (a convex polygon in
canonical metres, anticlockwise) to the counterpart's footprint, zero when
they meet, as a `RegionDistanceEvidence` interval bound to its
`RegionDistanceRequest`. It is exact exactly when the counterpart is, and
its evidence cites the counterpart's source. The trait's default refuses
with `UnsupportedProjection`. `ConvexPlanRegion::separation` measures two
regions against each other without geometry: their distance apart, or minus
their depth of overlap. Capabilities use regions for door swings, bracketing
each sector between an inscribed and a circumscribed polygon. The Axiolid
adapter folds 2D closest points between the region's fan triangles and the
counterpart's projected triangles, as for `Horizontal`, and widens a
tessellated counterpart by its chord deviation.

`Vertical` and `PlanOverlap` relate only some pairs. Vertical bodies are
related when their footprints overlap with positive area, or, with a positive
offset, when the counterpart's footprint comes closer than the offset to the
subject's: the subject's footprint grown by the offset. The vertical distance
is the gap between the two bodies' whole vertical extents, not their extents
over the overlap. An unrelated pair has no distance, reported as an infinite
interval.

A `VerticalDirection` narrows the vertical projection to one side, comparing
the two extents end by end:

| Direction | Related when the counterpart | Distance |
|---|---|---|
| `Either` | lies anywhere | gap between the extents |
| `Above` | is not lower at both ends (top below the subject's top and bottom below its bottom) | subject's top up to the counterpart's bottom |
| `Below` | is not higher at both ends | subject's bottom down to the counterpart's top |

Both distances are zero when the extents overlap. A riser passing a
sprinkler is therefore above and below it at zero; a pendant reaching down
past the sprinkler's top is above it, at zero, and not below. Every
counterpart is above or below, so `Either` is the lesser of the two
distances. Seen from the counterpart, above is below.

Exact evidence is a point, related or not. A tessellation widens each
distance by the combined chord deviation and may leave the relation open: its
interval then reaches infinity. Between bodies with certified boundaries, a
`Minimum3d` distance is narrowed as the separation is, and a `Horizontal`
distance, a plan overlap and the footprint relation of a `Vertical`
distance by the certified plan measurements. A direction is open in the same way when
either end of the counterpart lies within the combined deviation of the
subject's and no end is decided beyond it. `measure_proximity` refuses a projected
request, and the default `measure_distance` answers `Minimum3d` from the full
measurement and refuses every other projection with `UnsupportedProjection`,
so a service that does not measure projections fails closed.

## Axiolid measurement

`AxiolidProximityService` builds every measurement from published Axiolid
primitives:

- **Separation** folds `closest_points_on_triangles` over triangle pairs. It
  skips pairs whose triangle boxes are already farther apart than the best
  distance found, a skip that loses nothing. The first pair found at the
  separation gives its [witness](#where-a-pair-meets), the kernel's closest
  points on those two triangles, in the same pass; a pair including a
  zero-area triangle, measured as its edges, leaves the witness out.
  Whether an edge of one triangle pierces the other is decided by exact
  orientation signs since axiolid-measure 0.3.16 (axiolid/kernel#517), so
  turned faces flush with one another and apart in their plane do not read
  as touching.
- **Plan overlap** intersects the projected, uniformly oriented triangle soups
  with `axiolid-overlay`. The overlay refuses a whole input over one ring
  with two corners within its tolerance or an area within its square, and
  the near-vertical faces of modelled walls and slabs cast such slivers
  after rounding. In `measure_proximity` a refused overlay leaves the plan
  overlap `None`; separation, penetration and everything else are still
  measured, and the clash is decided on them.
  For the `PlanOverlap` projection and the footprint relation of a
  `Vertical` one, the slivers are left out of the overlay and their area,
  rounding included, kept as a bound: leaving shadows out only shrinks the
  overlap, so the true overlap lies between the overlay's and that plus the
  slivers' area. An exact pair is related when the overlap without the
  slivers exceeds the overlap tolerance and unrelated when it does not
  even with them; anything between is refused with that reason, since an
  exact answer is a point. A tessellated pair's deep witness point is one
  of the whole overlap as well. When the overlay still refuses, the
  measurement is refused with `ProximityError::Refused` and the overlay's
  reason (`RepeatedVertex`, `SelfIntersection`, …), which the outcome's
  message carries, never as `Unmeasured`, which means a body that could
  not be read.
- **Penetration** samples points of each body and tests them against the
  other's winding number. Every sample is a point of the body it reaches
  from, so the depth reported (its distance to the other surface) is a lower
  bound on how far that body reaches into the other. Surface samples are
  vertices, edge and face centres, and the midpoints between the points where
  each edge crosses the other surface (found with `axiolid-ray-mesh`). A pipe
  through a wall has no vertex inside the wall, but the midpoint of each long
  edge's crossings lies half a wall deep. An exact duplicate has every
  surface point on the other's surface, so a closed body also offers two
  interior candidates: its vertex centroid, and the midpoints of the chords
  its largest triangle's normal cuts through it. Neither need lie in the
  body (the centroid of a wall with a door hole lies in the hole, inside the
  door), so each is taken only when the body's own winding number places it
  inside, clear of its surface by more than rounding. A door filling a hole
  already cut in its wall therefore only touches it, and a duplicate ring is
  witnessed half its thickness deep. The deepest sample found inside, with
  the nearest point of the other surface to it, is the penetration's
  witness; the subject's side wins a tie.

- **Containment** is decided piece by piece. Bodies whose surfaces are
  apart share material exactly when a connected piece of one's surface lies
  inside the other, and a piece that meets no surface lies wholly inside or
  wholly outside, so one of its points decides it. Every piece is asked, so
  a device of two items with one of them in a wall is partly inside it,
  whichever item its mesh lists first. The winding number tells the inside,
  and brings a point in a cavity back to outside; a whole measured through
  its parts is asked part by part. A piece whose box does not lie in the
  other body's box is not inside it, so the winding number is taken only
  where the surfaces are apart and one box holds the other.
  For a distance's enclosure, the true surfaces lie within the pair's
  combined deviation of the meshes, and moving a closed surface that far
  changes which side a point is on only within that distance of it. So a
  vertex farther than the deviation from the other mesh is on the same side
  of the true surface; a piece without such a vertex is undecided. An open
  surface has no inside and does not show that there is none: a piece
  standing in its box is undecided.

- **Overlap extents** span points witnessed in both bodies: every point
  where an edge of either body crosses the other's surface, and the
  vertices of either that lie inside the other. For polyhedra those include
  every vertex of the intersection, so the lower bound is the true extent
  wherever the crossings are found; the upper bound is the overlap of the
  bodies' boxes. Inside vertices are tried outermost first on each side of
  each axis, and a side stops at the first vertex inside or the first that
  would not widen the box, so the winding test runs only where it can move
  the answer. A tessellation lowers the witnessed extent by twice the
  combined deviation and grows each box by its own deviation. The same
  spans give the witness's `extent`: the witnessed box, each side moved in
  by the combined deviation, and the overlap of the bodies' grown boxes.
- **Extents along stated directions** reuse the same witnesses: each
  crossing and inside vertex is projected onto the direction, and the upper
  bound is the overlap of the two bodies' own ranges along it (the
  intersection lies in both). Along a coordinate axis a projection reads one
  coordinate exactly; along any other every projection widens by a bound on
  the dot product's rounding. Two open surfaces share no volume and are
  refused.
- **Hausdorff distance** is bounded below by the farthest any vertex lies
  from the other surface. Above, it is bounded per triangle: the distance to
  one triangle is convex, so the farthest point of a triangle from it is a
  vertex, and the least over the other body's triangles of that farthest
  vertex distance bounds the whole triangle. A triangle whose bound exceeds
  the largest distance already known is split in four, twice at most.
  Identical meshes come out exactly zero; a tessellation widens both bounds
  by the combined deviation.

- **Intersection volume** comes from `axiolid-inspect`'s certified volume
  integrals (`intersection_volume`, `enclosed_volume`): no boolean mesh is
  built, and every value is an interval sure to hold the true one. Only two
  closed solids have one. Bodies apart at the surface and not holding one
  another share exactly nothing without integrating. A mesh the kernel
  refuses (open, self-intersecting, enclosing no volume) leaves the volume
  unmeasured, not the whole measurement. A tessellated body's true surface
  lies within its chord deviation of the mesh, so its volumes widen by an
  upper bound on the volume within that band: per triangle
  `2·d·A + (π/2)·P·d² + (4/3)·π·d³` (Steiner's formula for a flat convex set
  of area `A` and perimeter `P`).
- **Face distance** reads each host triangle's class from its outward
  normal, the outward side taken from the host's signed volume so either
  winding reads alike. A body wholly inside the host (every vertex inside
  by winding number, its surface clear of the host's) has its distance
  exactly: the least triangle-to-triangle distance to the selected faces,
  exact for planar meshes. Otherwise the distance is bounded: above by each
  vertex clear of the host surface, signed by its side, by zero where the
  body reaches the faces and by the body's distance to them; below by minus
  the farthest the part outside the host can lie from the faces. That part
  lies in the hull of the body's vertices not proven inside, the points
  where the two surfaces cross and the host's vertices near the body, and
  the distance to one face is convex, so its farthest vertex bounds it; the
  least of those over the faces bounds every point. The bound is exact when
  the outside part lies over one face triangle and may be wider over
  several. The host must be an exact closed solid (a tessellation's chords
  do not state its faces' normals); a triangle within rounding of 45°
  refuses a class it might or might not belong to; a tessellated body
  widens both bounds by its chord deviation.

Both bodies are indexed with an `axiolid-spatial` bounding-volume hierarchy,
so each query touches only nearby triangles. Samples are ranked by their
distance to the other surface and tested deepest first; the first one inside is
the deepest witness. On two 18,816-triangle columns, a full measurement takes
0.26 s, and separation alone 0.8 ms against 140 s for the exhaustive scan.

Projected distances reuse the same pieces:

- **Horizontal** distance folds 2D closest points over the projected
  triangles through the same indexed search. A footprint is the union of its
  projected triangles, and the distance between two unions is the least
  distance between their parts, so a non-convex footprint (an L-shaped room,
  the notch of a stair) is measured exactly without a polygon
  boundary-distance primitive. A triangle standing edge-on projects to a
  segment, so an open vertical sheet has a footprint too.
- **Vertical** distance is the gap between the meshes' vertical extents,
  one-sided with a direction. Plan overlap decides whether exact bodies are
  related, the plan distance whether they come within a footprint offset,
  and the mesh ends which side a counterpart lies on. For a tessellation an
  end difference within the combined deviation decides no side.
- **Tessellated** footprints may lie anywhere within their chord deviation of
  the mesh footprint. Overlap is asserted only from a witness point inside the
  meshes' overlap farther than the deviations from its boundary (the overlap's
  centroid and the centroids of its fan triangles are tried), and denied only
  when the plan distance exceeds the combined deviation. Anything between is
  reported open. Exact boundaries narrow each of these (see **Certified
  plan relations** below).

Points are tested only against closed two-manifold meshes. A pair needs at
least one of them to report a penetration.

**Repeated corners.** The mesh audit reads a mesh's topology from its
indices. A face set written for flat shading repeats each corner once per
face, so its faces share no index and the audit finds every edge open,
although the faces close up. Positions with equal coordinates are one
point (`-0.0` and `0.0` included), so the geometry store registers such a
mesh with them sharing one index when that makes it a closed two-manifold
(#308); its coordinates and triangles are unchanged. A corner off by a
rounding error is a different point and keeps the edge open. Items closed
by their own indices are never merged, and a merge that would join shells
along an edge (four triangles on it) or at a corner (two fans of
triangles round it) is not kept, so bodies of touching closed items stay
shells that are measured one by one (#312). Bodies
whose faces, as authored, leave edges bounding one face only (an
`IfcOpenShell`, a face set left open) remain open surfaces; the CLI names
them as model data (`shape.open-surface`, #311).

**Shells stated open.** Closure is read from the mesh, never from the
entity that states the body. An `IfcOpenShell` whose faces close up into a
consistently wound two-manifold is measured as the solid it is, whichever
way its faces look (the kernel takes either winding); nothing marks it. One
that leaves edges bounding one face only stays an open surface, as an
exporter's tube without end caps does, and its pairs stay not evaluated
(#421): capping it would be inventing geometry.

**Zero-area triangles.** A mesh may hold triangles whose corners lie on one
line: a warped face's triangulation leaves them, and so does a T-junction
closed with a sliver. The kernel's triangle primitives refuse such a
triangle and the winding number refuses a mesh holding one, so before #221
the whole pair was reported unmeasured. A zero-area triangle adds no
surface: all of its points lie on its edges, which cover its longest edge.
So the distance to it is the distance to its edges, never less, and an edge
of the other body meets it only where it comes within the contact
tolerance (1 nm) of one of them. The triangle never decides a distance
beyond what its segment allows: where the segment is an edge of the
remaining faces, every distance and crossing is the one the faces give. A
triangle the kernel reads as zero-area whose corner lies off its longest
edge by more than the contact tolerance (rounding of very large
coordinates) is refused by name.

Such a mesh is still a closed solid when its triangles, the zero-area ones
counted, use every edge exactly twice, once each way: a T-junction closed
by a sliver bounds a solid. Its winding number is taken without the
zero-area triangles (the audit's: doubled area at most the square of the
tolerance). Area `A` left out at distance at least `d` moves the winding
number by at most `A / (4π d²)`; a point for which that reaches a quarter
witnesses no penetration, and a containment it would decide is refused by
name. The certified volume integrals refuse such a mesh, which leaves the
intersection volume unmeasured, never zero.

Every refusal of the measurement now names its cause with
`ProximityError::Refused`: the volume kernel's (`NotClosed`,
`SelfIntersecting`, `NoVolume`) or an open surface asked for its volume. An
object without a readable mesh is refused with `ProximityError::Unmeasured`,
which names it and why (#558): the host's reason for a body it could not
mesh, `the model states no body for …` for an object without any
representation, or a mesh whose every triangle has zero area. Hosts declare curved parts with
`AxiolidGeometry::with_tessellated_mesh(object, mesh, chord_deviation_metres)`.
A mesh registered with `with_mesh` asserts planar faces.

**Certified distance in space.** A host that also has an object's exact
B-rep registers it with `AxiolidGeometry::with_exact_boundary(object,
brep)`, beside the mesh. For a tessellated pair whose objects both have one,
the separation and the `Minimum3d` distance are also measured with
`axiolid-measure`'s certified `boundary_distance`: branch and bound over the
exact faces and edges, its lower bound from bounding spheres on the exact
surfaces and its upper bound the distance between two points certified on
the boundaries. It is refined to `CERTIFIED_ACCURACY_METRES` (a micrometre)
and widened by a bound on the rounding of those points. Both it and the
chord-widened interval hold the true distance, so the pair reports their
intersection; an empty intersection refuses the pair, since mesh and
boundary then describe different bodies. A boundary the kernel cannot bound
leaves the chord-widened interval. Like the mesh separation, it is the
distance between the surfaces: a body inside another is apart from it, and
whether it is inside is [stated beside it](#a-body-inside-another). A round column of radius 0.2 m
whose axis stands 1 m from a wall is 0.8 m from it; its 16-chord mesh
leaves that within about 4 mm, the certified distance within a
micrometre, so a bound of 0.799 m or 0.8005 m is judged instead of left
open. An exact pair is already a point and is not certified. Boundaries
that touch or cross are shown to meet early since axiolid-measure 0.3.10
(axiolid/kernel#273): the search stops at a point of a line edge and a
point of a line edge or planar face that the two share, `[0, d]` with `d`
within rounding, where it refined round the contact before (a wall on a
slab took about 0.3 s, now some 30 µs; contacts along curved faces or
circle edges only are still refined). The proximity evidence's locator
then names the contact as `:contact=(x,y,z)`, the midpoint of the two
witness points.

**Exact boundaries from IFC bodies.** A host that meshes an Axiolid
geometry graph can have the same graph node's exact solid built with
`axioval_axiolid::exact_boundary`, so boundary and mesh share one placement.
It is built only where the construction is exact:

- an extrusion of a rectangle (sharp, rounded or hollow), circle (filled or
  hollow), ellipse, structural section or contour of lines and arcs, with
  any number of voids, along the profile normal or against it;
- a revolution of the same profiles (an ellipse excepted) about the
  profile's local y axis, a full turn clear of the axis or part of one;
- a disk, solid or bored, swept along one straight segment or one circular
  arc (a pipe, a bar, a handrail bend);
- a difference of placed extrusions: a wall or slab less its openings,
  perpendicular to its extrusion (doors, windows) or parallel to it
  (shafts), with rectangle, circle and line-and-arc profiles, several per
  body, or an `IfcBooleanResult` difference (axiolid/kernel#228);
- a clip of such a body by a half-space, bounded by a polygon in its plane
  or not: a wall under its roof planes, an `IfcBooleanClippingResult` of
  `IfcHalfSpaceSolid` or `IfcPolygonalBoundedHalfSpace`, in any order with
  its openings (axiolid/kernel#234), a polygonal prism oblique to its plane
  included (axiolid/kernel#321, engine#404);
- several such items in one body, a column on its footing say
  (axiolid/kernel#229).

The solid is built in its own coordinates and placed once with the
kernel's rigid placement of exact solids (`ExactBRep::transformed`,
axiolid/kernel#223): the placements down to it (mapped items included) are
composed into one transform, so tilted and horizontal bodies, turns and
mirroring are all exact, each coordinate rounded once. A scale or shear has
no exact rigid copy and is refused. Everything else keeps its mesh alone,
with the reason: an ellipse revolved, a directrix with corners or curved
other than by a circle, tapered sweeps and sweeps of a profile along a
directrix, unions, intersections other than with a half-space, and
operands the exact compiler does not build, each named by its family (such
as a tapered revolution) since axiolid-mesh-compile 0.3.40.

A difference or clip is built by the kernel's own exact compiler, which
reports what its general boolean decided within the tolerance it is given
(axiolid/kernel#236). It is first built with no tolerance at all, and only
where that is refused within a micrometre: a contact that holds only up
to rounding (an opening flush with a turned wall's face, a round hole
touching a turned beam's flange) needs a reading within tolerance, which
the kernel never takes at no tolerance (axiolid/kernel#251, so an empty
report at no tolerance always means exact). An **empty report** means the
result is the exact boolean of the operands as given: openings placed by
axis matrices (flush, through or blind) and openings crossing a turned
wall's faces transversally are exact, and so are the roof clips above. The
body is exact: it certifies plan overlaps and feeds a comparison's surface
distance. Where the report is not empty (an opening flush with a turned
wall's face, which agrees with it only up to rounding), the result is the
exact boolean of operands moved and turned by at most the reported
magnitudes, and the body is **perturbed** by the linear one plus the
angular one over its extent, never less than its rounding below (a few
femtometres for that flush window, never more than the micrometre
tolerance). Any report that is not empty perturbs the body, even one
whose magnitudes are zero: the report's magnitudes are not the test of
exactness, its emptiness is. Every certified distance
measured on it is widened by that on both sides, it never certifies a plan
overlap (a shared patch or a gap that narrow may not be the model's), and
a comparison measures its meshes instead, since a surface distance must be
measured on exact surfaces. Either way the boolean merges constructed
points closer than its rounding floor (2^-40 of its operands' largest
coordinate, which the kernel's report states, axiolid/kernel#244) without
a report, so every distance on such a body is also widened by that floor
per boolean (about 1e-10 m for a wall 100 m from the origin), which leaves it
exact. A pipe passing 0.25 m above a window's sill is certified to within
a few micrometres, where its 1 mm mesh leaves a 0.24999 m minimum open, and
so is a pipe over a roof-clipped wall's slope.

A body of several items keeps each item's solid in the body's own frame,
under the placements below the collection, and the placement above it
apart, as the kernel's body measurements take them. Its distance in space
is the least over the items (`body_boundary_distance`, which needs no
layout of the items); between revisions the kernel measures the boundary
of the items' union (`one_sided_body_boundary_hausdorff_with_budget`),
which it forms only for items shown apart, touching without a shared
patch, or sharing a face on a plane normal to a coordinate axis in the
body's frame. Items overlapping, nearly sharing a face, or touching on a
turned plane are refused by name, and the comparison measures the meshes.
Its plan relations are measured over every item pair
(`body_plan_boundary_distance`, `body_plan_boundary_clearance`,
`body_plan_overlap`, axiolid-measure 0.3.9, axiolid/kernel#237), as below.
`AxiolidGeometry::check_exact_boundary` compares the solid's extent,
computed in closed form from the construction and its placement (arc,
cylinder and torus extremes included; a difference or clip from its
edges, whose faces lie on planes and cylinders, so a clipped wall's
extent is its ridge's), with the mesh's within its chord deviation and
rounding; a boundary that fails is never registered. A
swept disk's directrix is read by the kernel's own `exact_directrix`, the
reading its mesh compiler uses, so the boundary and the mesh follow the
same curve. The kernel keeps every point of a revolution (a revolved
circle, a torus), a sphere and a disk swept along one arc within the chord
budget of its mesh (axiolid/kernel#231), so such a body is checked against
the 1 mm it is declared with; a turn that would need more than 4096 steps
is refused and its body is unmeasured, never meshed coarser. Every curved
mesh is declared with the deviation the compiler certifies for it
(axiolid/kernel#232). A curved boolean (a wall with a round window, a beam
cut by round holes, a roof-clipped wall with one) is certified by
measuring its mesh against the exact compiler's result (axiolid/kernel#235),
and one the exact compiler refuses (a union, a hole a fraction of the
tolerance off a turned beam's filleted flange, which it reads as touching
the flange and then cannot place on the fillets) is unmeasured rather than
declared within the budget. A round hole touching a planar face (a web
hole touching an I-beam's flange, root fillets included, a round window
touching a wall's top) is built since axiolid-mesh-compile 0.3.13
(axiolid/kernel#243, #249): exact with an empty report where the contact
is exact (axis matrices, dyadic sizes), perturbed by the reported
`PlaneTouchesCylinder` reading under a general placement, and its mesh
certified either way. I sections of decimal (IPE, HEA) sizes are built at
no tolerance since axiolid-construct 0.3.14 (axiolid/kernel#250). A disk
swept along an elevated directrix (an `IfcGradientCurve`) is certified
against the exact tube since axiolid-mesh-compile 0.3.14
(axiolid/kernel#252), from the tube to its mesh only, so it is unmeasured
([Command line](./cli.md#axioval-check), #413); its exact boundary is built only where
`exact_directrix` reads the directrix as one segment or arc (a straight
plan under a constant grade). A faceted face
warped off its plane is declared within the width of the slab its corners
span about its fit plane, which the same release reports for authored
polygon and faceted B-rep faces alike (axiolid/kernel#257, #261), and
such a face under a boolean leaves its body unmeasured. Faces are
triangulated by the kernel's certified ear clipper (#260); a face whose
ring touches another inside a neighbouring face's edge leaves a
T-junction there, which the mesh audit reads as an open edge, so the body
is treated as an open surface, never as a closed solid.
`axioval check
--geometry` does all this by default (see [CLI](./cli.md)).

**Certified plan relations.** The same pairs are certified in plan by
`axiolid-measure`'s plan measurements, the same branch and bound with every
gap, direction and enclosing disc horizontal. A solid's shadow on the XY
plane is its boundary's, so they measure between footprints whatever the
heights, and are zero when the shadows overlap, also when one body stands
inside the other's footprint. The rules are those of the distance in space:
each certified answer is intersected with the chord-widened one, a
contradiction refuses the pair, and a kernel refusal or an undecided answer
keeps the chord-widened one.

- **Horizontal** distance is also measured with `plan_boundary_distance`
  to `CERTIFIED_ACCURACY_METRES`, widened by the rounding of its witness
  points. Two round columns of radius 0.2 m whose axes stand 1 m apart are
  0.6 m apart in plan, even on different storeys; their 16-chord meshes
  leave that within about 8 mm, the certificate within a micrometre.
- **Plan overlap**, and the footprint relation of a `Vertical` distance
  with no offset, also asks `plan_overlap`. It shows overlap from two
  planar faces, not vertical, sharing an open patch in plan (a column's
  base over a slab), and shows the shadows apart by a certified gap; a gap
  within rounding (and the bodies' boolean rounding) decides nothing. Its
  search depends on the order of the two bodies, so an undecided order is
  asked the other way round. It never shows overlap between curved faces
  alone. Since axiolid-measure 0.3.9 it also shows a level face lying over
  only part of another's shadow, so a round column reaching a few
  millimetres over a slab's edge, a sliver its mesh leaves open, is
  certainly over it, and so is one reaching half a millimetre over a
  shaft's edge in a slab less its shaft. A column standing 3 mm off a
  slab's edge is certainly beside it, not over it.
- With a positive footprint offset, the relation comes from
  `plan_boundary_clearance` against the offset, intersected with the
  chord-widened plan distance: two columns 0.6 m apart in plan are
  related within an offset of 0.605 m and not within 0.595 m, both of which
  their meshes leave open.

`Vertical`'s `Nearest` surface is still found on the meshes, as are the
vertical extents and the side a counterpart lies on.

The other Axiolid services only produce exact evidence, so they refuse when a
tessellation could change their answer. That is the case when the subject is
tessellated, or when a tessellated part's enclosing box comes within the
measurement's reach: the contact gap, the guard radius, or the clearance
volume. A curved part elsewhere in the model does not block anything. Shelf
length is an upper bound, so it widens by the deviation instead of refusing.

## Openings as voids

An opening (an `IfcOpeningElement`) occupies no material, so it is no body:
it never clashes, supports, obstructs, bounds a space, faces outside or
blocks a route, and no capability iterating bodies ever sees it. It is
still a solid of space, the void it keeps free, and a rule may ask about
that solid by name: is a duct passing through it, how far is the nearest
service, how tall is it. **An opening is measured as the solid of its
void** where a rule names it in its own right (#383):

- `distance` and `containment` measure their subjects and counterparts
  through the proximity handle's view measuring voids
  (`ProximityServiceHandle::measuring_voids`): a duct crossing an opening
  is at distance zero from it, one beside it at its separation from the
  void (not from the wall's remaining material), and a duct is contained in
  an opening by the volume it shares with the void. A body wholly inside
  the void is at its surface distance from the void's faces, its margin to
  the rim.
- The vertical and directional extents measure the void, so `extent_z`,
  `extent_x`, `extent_y`, `bottom` and `top` of an opening, and
  `body-extent`, are its void's. Its thickness, faces and edges stay
  refused: they describe material.
- `clash`, `clash-matrix` and every other capability keep the material
  view: an opening they select is not evaluated as occupying no material,
  as before, so a material clash never pairs an opening.

The void is the opening's own `Body`; an opening with no `Body` has its
`Reference` solid (as a Reference View export authors it, #473) when that
is closed (the mesh audit says so, never the representation's label), and
an open one is refused as unmeasured. Both are exact or tessellated within the
compiler's certified deviation like any body; evidence about it carries
`;void:<opening>`. An opening whose void could not be meshed is not
evaluated as unmeasured, never as having no void. The opening's host is
still measured net of it, so a void and its host's material only touch:
an opening is not contained in the wall it voids.

## Capabilities

`clash` and `clash-matrix` run as [templates](./templates.md#clash): the
broad phase, the exclusions, a matrix's cell search and each pair's one
proximity measurement are the measured member lists `clash_pairs` and
`clash_matrix_pairs`, which list every candidate pair with its
separation, penetration, containment, overlap extents and shared volume
beside the tolerances that judge it; the classes below, the switches,
severities, grades and groups are the template's data
(`Decision::Pairs`). An expression rule may read the same lists.

`axioval:capability.clash` checks the rule's selected subjects against a
`counterparts` selector. It takes these parameters:

| Parameter | Type | Meaning |
|---|---|---|
| `counterparts` | selector | the objects checked against |
| `penetration_tolerance_metres` | number, required | overlap accepted at joints |
| `clearance_metres` | number, optional | minimum separation; positive |
| `duplicate_tolerance_metres` | number, optional | surfaces this close are duplicates; default zero |
| `horizontal_tolerance_metres` | number, optional | an intersection must reach further along both plan axes; default zero |
| `vertical_tolerance_metres` | number, optional | an intersection must reach further in height; default zero |
| `volume_tolerance_cubic_metres` | number, optional | an intersection must share more volume; default zero |
| `report_duplicates` | boolean, optional | report duplicates; default true |
| `report_containment` | boolean, optional | report bodies inside others; default true |
| `report_intersections` | boolean, optional | report intersections; default true |
| `exclude_paths` | string list, optional | relationship paths; pairs reaching a shared target are skipped |
| `exclude_target_property` | property, optional | reached targets also meet when they state the same value of it |
| `exclude_same_layer` | boolean, optional | skip pairs of one model sharing a presentation layer; default false |
| `group_by`, `per_storey`, `storey_path`, `group_property`, `group_tolerance_metres` | optional | group reported pairs into issues, see [Grouping findings](#grouping-findings) |
| `severity_by_class`, `grade_by`, `severity_grades`, `duplicate_quantities` | optional | severities by class and size, and what duplicates are compared by, see [Severities and duplicates](#severities-and-duplicates) |
| `tolerance_cases` | table, optional | intersections excused along the elements' own axes, see [Tolerance cases](#tolerance-cases) |

Each pair falls into the first class that holds:

1. **Duplicate**: the Hausdorff distance between the surfaces is within
   `duplicate_tolerance_metres`.
2. **Containment**: one body lies wholly inside the other. A body of several
   items of which some lie inside the other and some beside it is an
   intersection.
3. **Intersection**: a witnessed penetration deeper than the penetration
   tolerance, whose intersection reaches further than the horizontal
   tolerance along both x and y (the narrower plan axis decides) and further
   than the vertical tolerance in z, whose certified volume exceeds the
   volume tolerance, and that no [tolerance case](#tolerance-cases)
   excuses. A zero tolerance asks nothing of its axis or of the
   volume. A duct sunk 5 mm into a slab is wide in plan but 5 mm high, so a
   10 mm vertical tolerance lets it pass; a volume tolerance lets small
   overlaps at joints pass however they are shaped.
4. **Clearance**: a separation below the clearance, when no class above
   holds. A certified separation is judged as an interval: a clash when all
   of it lies below the clearance, a pass when none does, and not evaluated
   when it straddles the clearance.

A class switched off is not reported, and its pairs are not reported as
anything else: a duplicate is not also an intersection. Surfaces that meet
with no penetration measurement are reported as not evaluated. Axis
extents are taken along the world axes, so an intersection with a wall at an
angle reaches further along x and y than its depth into the wall; the
penetration tolerance still bounds that depth.

**Judging intervals.** A class holds when the whole measured interval says
so and fails when none of it does. When a Hausdorff distance, an extent or
the shared volume straddles its tolerance, the pair is judged both ways: it is reported when
both readings are findings (with the finding that holds either way) and
passes when both pass; otherwise it is not evaluated. A service that
measures no Hausdorff distance therefore leaves touching pairs open while
duplicates are reported, and an unmeasured volume (an open surface, a mesh
the kernel refuses) leaves an intersection open under a volume tolerance.

**Exclusions.** Each `exclude_paths` entry is a relationship path, its
steps separated by spaces and written like the `path` of the distance
traversal (`Relationship` or `Relationship:direction`). A pair is skipped
when the objects reached from its two members through the same path meet,
counting each member as reaching itself, so a path from one member to the
other excludes it too. In IFC:

| Exclusion | Path |
|---|---|
| same system | `IfcRelAssignsToGroup:backward` |
| same parent element | `IfcRelAggregates:backward` |
| connected ports | `IfcRelConnectsPortToElement:backward IfcRelConnectsPorts:either IfcRelConnectsPortToElement:forward` |

Federated models split one system into a system object per model, so no
target is ever shared between them. With `exclude_target_property`, the
targets reached from the two members also meet when they state the same
value of that property: a duct in the ventilation model and a pipe in the
plumbing model, each assigned to a system named `SUP-01`, are excluded with
the path `IfcRelAssignsToGroup:backward` and the property
`axioval:attributes.Name`. Only reached targets are compared, never the
members themselves: two walls of one name are not one system. An absent,
null or blank value matches nothing; a value that cannot be read leaves
the exclusion undecided when a target on the other side could match it.
The property needs an exclusion path; alone it is an invalid declaration.

`exclude_same_layer` skips pairs of one model whose
`axioval:presentation.Layer` lists share a name; an object on no layer
shares none. Layers are named per model, so the same name in two models is
no shared layer and never excludes a pair. An exclusion is decided
before measuring, so an excluded pair costs no narrow phase. One that cannot
be decided (a relationship the source refuses, a source recording no layers)
never hides a pair and never reports one: a pair that would be reported is
not evaluated instead, and one that passes stays passed.

### Tolerance cases

Axis tolerances are measured along the world axes, so they misjudge an
element at an angle: a slab edge sunk 10 mm into a wall standing at 30°
reaches metres along x and y. `tolerance_cases` excuses such intersections
along the elements' own placement axes. Each row names a case, two
component filters and a tolerance:

| Column | Kind | Meaning |
|---|---|---|
| `case` | string, required | `horizontal_orthogonal`, `vertical_orthogonal`, `horizontal_protrusion` or `vertical_protrusion` |
| `first_selector`, `second_selector` | selector | the first and the second element of the pair, either way round; blank accepts any |
| `tolerance_metres` | number, required | the extent the case accepts; not negative |

| Case | The intersection's extent along |
|---|---|
| `horizontal_orthogonal` | the second element's plan axes (its placement's right and forward), the lesser |
| `vertical_orthogonal` | the second element's up axis |
| `horizontal_protrusion` | the first element's plan axes, the lesser |
| `vertical_protrusion` | the first element's up axis |

An orthogonal case measures how far the first element reaches into the
second across the second's own axes (the slab edge through the wall's
thickness); a protrusion how far the first element sticks out along its
own. The axes are the placement frames the object-frame service states
(`ObjectFrameServiceHandle`), and the extents come from
`measure_overlap_along`, one request per pair for both bodies' axes. A case
is asked only for a pair that would otherwise be an intersection. The slab
in the 30° wall, with `first_selector` the slabs, `second_selector` the
walls and a 20 mm `horizontal_orthogonal` case, passes; without the case it
is a hard clash.

A case excuses a pair when its filters surely match and the whole extent
lies within the tolerance, and does not when a filter surely fails or the
whole extent lies beyond. Anything else is open: a filter the selection
cannot decide, a straddling extent, a missing object-frame service or
frame, a measurement the proximity service refuses. An open case never
hides and never reports the intersection; the pair is not evaluated, and
says which case is open. A finding that a case did not excuse carries the
frames and the measurement as evidence.

### Clash matrix

`axioval:capability.clash-matrix` gives each pair of categories its own
tolerance profile and severity. Pairs are proposed as for `clash` (the rule's
subjects against `counterparts`), within the widest clearance any cell
declares. It is a capability of its own rather than a mode of `clash`,
because a matrix moves every tolerance into the table: a `clash` rule's
flat parameters would all be meaningless beside it. The pair judgement is
shared: a cell means exactly what a `clash` rule with the same values means,
classes, switches, interval handling and exclusions included.

| Parameter | Type | Meaning |
|---|---|---|
| `counterparts` | selector | the objects checked against |
| `cells` | table, required | one row per cell, columns below |
| `key_1` … `key_3` | property, optional | the text properties the `*_key_<n>` columns match |
| `case_sensitive` | boolean, optional | whether patterns match case; default true |
| `symmetric` | boolean, optional | a cell covers a pair either way round; default true |
| `report_unmatched` | boolean, optional | report a pair no cell covers; default false |
| `exclude_same_system` | boolean, optional | skip pairs in one system; default true |
| `system_path` | string, optional | the relationship path from an object to its system |
| `exclude_paths` | string list, optional | further exclusion paths, as for `clash` |
| `exclude_target_property` | property, optional | as for `clash`, over `system_path` and `exclude_paths` |
| `exclude_same_layer` | boolean, optional | skip pairs of one model sharing a presentation layer; default false |
| `group_by`, `per_storey`, `storey_path`, `group_property`, `group_tolerance_metres` | optional | as for `clash`; a group never spans two cells |
| `severity_by_class`, `grade_by`, `severity_grades`, `duplicate_quantities` | optional | as for `clash`; a cell's `severity` wins over the class's |
| `tolerance_cases` | table, optional | as for `clash`, for every cell |

Each cell keys both sides of the pair: `subject_*` and `counterpart_*`.

| Column | Kind | Meaning |
|---|---|---|
| `*_discipline` | pattern | the discipline the object's source plays |
| `*_selector` | selector | a selector the object must match, such as an entity type |
| `*_key_1` … `*_key_3` | pattern | the value of the property `key_<n>` names |
| `penetration_tolerance_metres` | number, required | as for `clash` |
| `clearance_metres`, `duplicate_tolerance_metres`, `horizontal_tolerance_metres`, `vertical_tolerance_metres`, `volume_tolerance_cubic_metres` | number | as for `clash` |
| `report_duplicates`, `report_containment`, `report_intersections` | boolean | as for `clash`; default true |
| `severity` | string | `error`, `warning` or `info`; default the rule's |
| `label` | string | names the cell in findings |

Patterns are whole-value wildcards (`*`, `?`), read as `like` reads them. A
blank column accepts any object; an absent property matches no pattern. A
cell for `architecture` against `mep` and one for `architecture` against
`structure`, each with its own penetration tolerance, check both pairs in
one run:

```json
"cells": { "type": "table", "value": [
  { "subject_discipline": { "type": "string", "value": "architecture" },
    "counterpart_discipline": { "type": "string", "value": "structure" },
    "penetration_tolerance_metres": { "type": "number", "value": 0.01 },
    "severity": { "type": "string", "value": "error" } },
  { "subject_discipline": { "type": "string", "value": "architecture" },
    "counterpart_discipline": { "type": "string", "value": "mep" },
    "penetration_tolerance_metres": { "type": "number", "value": 0.05 },
    "severity": { "type": "string", "value": "warning" } } ] }
```

**Choosing the cell.** Each pair is judged with its single most specific
cell, through `support::table`'s row matching. A cell keying more categories
is more specific, whatever its patterns; among cells keying as many, the one
with more literal pattern characters is. With `symmetric` a cell covers a
pair when it matches either way round, at the more specific orientation.
The broad phase reports a pair of one group once, with the lesser identity
as subject, so an ordered matrix (`symmetric: false`) is meaningful only
between disjoint groups.

- **Tie.** Cells tied for most specific leave the pair not evaluated
  (`invalid-declaration`), naming the cells; declaration order never breaks
  the tie.
- **Unknown category.** A category that cannot be read (a property the
  source cannot answer, a selector it cannot decide, a source declaring no
  discipline) leaves the pair not evaluated when a cell testing it could
  apply. A source declaring no discipline is reported once per source.
- **Unmatched.** A pair no cell covers is ignored, or, with
  `report_unmatched`, a finding naming both objects' categories. It is not
  measured either way.
- **Switched off.** A cell with every class off and no clearance covers its
  pairs without checking them: they are neither measured nor unmatched.

**Exclusions** apply to the whole matrix and are decided before a cell is
chosen. Same-system exclusion is on unless switched off, and then needs
`system_path` (in IFC, `IfcRelAssignsToGroup:backward`): the engine names no
source's relationships, so a matrix without the path and without
`exclude_same_system: false` is an invalid declaration. Same-layer
exclusion is off unless switched on.

A finding carries its cell's severity, ends with the cell it was judged by
(``(clash matrix cell 0 `architecture x structure`)``), and carries the
evidence of the category values read to choose it.

### Severities and duplicates

A clash rule's findings need not share the rule's severity. Both `clash`
and `clash-matrix` take:

| Parameter | Type | Meaning |
|---|---|---|
| `severity_by_class` | table, optional | rows of `class` (`duplicate`, `containment`, `intersection`, `clearance`) and `severity`; each class once |
| `grade_by` | string, optional | `smallest_extent` or `volume`: what intersections are graded by; required with `severity_grades` |
| `severity_grades` | table, optional | rows of `above` (metres, or cubic metres for `volume`; not negative, each once) and `severity` |
| `duplicate_quantities` | table, optional | rows of `property` and an optional `property_set`: quantities duplicates are compared by |

A finding's severity is, in order: its grade, for an intersection whose
measure exceeds a grade's `above` (the highest such grade); a clash matrix
cell's own `severity`; its class's in `severity_by_class`; the rule's. The
smallest extent is the least of the intersection's x, y and z extents, the
volume the certified volume the bodies share. With grades above 25 mm
(`warning`) and 200 mm (`error`), and `info` for intersections, a 10 mm
sliver is `info` and a 300 mm intersection an `error`. The message ends
with the grade and the measure (`, graded error by its smallest extent of
0.3000 m`).

Measures are intervals. One straddling a grade's bound, or an unmeasured
one, takes the most severe severity it may reach, and says so: a clash is
never reported milder than it may be.

A duplicate's finding also says what the copies differ in: their types,
their measured volumes when the two intervals are apart, and each quantity
`duplicate_quantities` names, read from the source (`; the copies differ
in type (IFCWALL and IFCSLAB), Qto_WallBaseQuantities.NetSideArea (12.5 and
12)`), or what they agree in. A quantity read on one copy and absent on the
other differs. One that cannot be read, or a volume the measurement cannot
separate, is named as unknown (`; whether they differ in … is unknown`),
never as the same. The quantities read are evidence of the finding.

### Grouping findings

`clash` and `clash-matrix` report one finding per pair, so a duct through
forty identical walls is forty findings about one problem. `group_by` turns
the pairs sharing a key into one finding:

| `group_by` | Pairs grouped together |
|---|---|
| `subject` | every pair of one subject |
| `type_pair` | every pair between the same two object types, either way round |
| `similar` | pairs of one class (duplicate, containment, intersection, clearance) between the same two object types, whose intersection extents round to the same multiples of `group_tolerance_metres` |

| Parameter | Type | Meaning |
|---|---|---|
| `group_by` | string, optional | `subject`, `type_pair` or `similar`; without it every pair is its own finding |
| `group_tolerance_metres` | number | the rounding step of `similar` extents; required for `similar`, refused otherwise |
| `group_property` | property, optional | `similar` pairs must also agree on its value on both sides |
| `per_storey` | boolean, optional | also key groups by storey; default false |
| `storey_path` | string | the relationship path from an object to its storey; required with `per_storey` |

`similar` compares the narrower and the wider plan extent and the height of
the intersection, so a wall along x and one along y alike are similar. With
`per_storey`, a pair's storeys are those `storey_path` reaches from its two
members together (in IFC, `IfcRelContainedInSpatialStructure:backward`), so
the same duct through walls on two storeys is two issues. A clash matrix
never groups pairs judged by different cells. Any grouping parameter without
`group_by`, or `per_storey` without a path, is an invalid declaration.

A group of several pairs is one finding on the object most of them involve
(the first in identity order on a tie), relating every other object, at the
most severe severity among its pairs, carrying each pair's evidence in turn.
Its message counts the pairs, names the types and storeys, and lists each
pair's own message after its subject, such as `5 similar intersection
clashes of duct with wall on storey-1: [duct] hard clash with wall-1: …; …`.
A group of one pair is that pair's own finding.

Grouping arranges findings and never decides one. A pair whose key cannot be
read is reported on its own and says why (`(not grouped: …)`): a storey walk
the source refuses, an unreadable `group_property`, intersection extents that
were not measured or straddle a rounding step. Not-evaluated pairs are
reported per subject, as without grouping.

### Containment and cover

`axioval:capability.containment` checks that the rule's selected inner
elements (columns, reinforcement, fixings) lie in `counterparts` (walls,
slabs, concrete bodies), keep their cover to the outer element's faces, and
are held in the declared numbers.

| Parameter | Type | Meaning |
|---|---|---|
| `counterparts` | selector | the outer elements |
| `minimum_volume_ratio` | number, required | the share of the smaller body the two must share; above zero, at most one |
| `combine_adjacent` | boolean, optional | also take outer elements whose surfaces meet together; default false |
| `cover` | table, optional | bands on the distance to a class of faces, columns below |
| `minimum_count`, `maximum_count` | integer, optional | how many inner elements each outer element holds |
| `report_orphans` | boolean, optional | report an inner element that lies in no outer element; default false |

| Column | Kind | Meaning |
|---|---|---|
| `faces` | string, required | `top`, `side`, `bottom` or `any` |
| `side` | string | `inside` (the default): the cover the body keeps inside the faces; `outside`: how far it reaches past them |
| `minimum_metres`, `maximum_metres` | number | the band; at least one |

A rule must declare a cover band, a count or `report_orphans`; one
`(faces, side)` pair per row.

**Contained.** An inner element lies in an outer one when their certified
shared volume is at least `minimum_volume_ratio` of the smaller body's
volume. The ratio is an interval: contained when its lower bound reaches
the ratio, not contained when its upper bound falls short, undecided
otherwise. Certified intervals rarely prove an exact ratio of one, so ask
for slightly less (0.99) where "wholly inside" is meant. A pair measured
without a shared volume stays undecided, and when the service refuses the
inner or the outer element's own volume by name (an open surface, a mesh
the volume kernel refuses) the outcome names each such body and why
(#312). With
`combine_adjacent`, an inner element in no single outer element may lie in
several whose surfaces meet, taken together: the column at a wall junction.
The combined shared volume is bounded by the sum of the shares less what
the outer elements share with one another (never below the largest share),
and the combined body likewise. An adjacency the measurement cannot decide
is read both ways: a combination holds when it holds of surely adjacent
members and fails only when it fails however the undecided ones are read.

**Cover.** For each outer element an inner one surely lies in, each band
judges the face distance of the inner body to that class of the outer
element's faces: an `inside` band the signed distance itself, an `outside`
band its negation. A finding needs the whole interval beyond a bound; one
straddling a bound is not evaluated. The faces of a combination are not one
body's (their junction would count as a face), so an inner element held only
by a combination has its cover reported not evaluated; so does its cover to
an outer element it may or may not lie in.

**Counts.** Each outer element counts the inner elements that surely lie
in it (alone, or as a member of a combination it shares volume with) and
those that may: an undecided containment, and every inner element whose
extent could not be read. A minimum fails when even the possible ones fall
short, a maximum when the sure ones exceed it; anything between is not
evaluated. The finding is the outer element's and names the inner elements
it surely holds.

**Orphans.** With `report_orphans`, an inner element lying in no outer
element, alone or combined, is a finding, but only when every containment
was decided and every outer element measured; otherwise it is not
evaluated.

In IFC, "columns inside walls with at least 40 mm side cover" is a rule
over `IfcColumn` with `counterparts` selecting `IfcWall`,
`minimum_volume_ratio` 0.99 and one `cover` row `side`, minimum 0.04.

### Distance

`axioval:capability.distance` requires each subject's counterparts to keep a
declared distance. It takes these parameters:

| Parameter | Type | Meaning |
|---|---|---|
| `counterparts` | selector | the objects measured against |
| `mode` | string, optional | `nearest` (default), `none_closer_than` or `at_least` |
| `minimum_metres` | number, optional | lower bound |
| `maximum_metres` | number, optional | upper bound |
| `count` | integer, optional | how many counterparts `at_least` requires |
| `projection` | string, optional | `minimum_3d` (default), `horizontal`, `vertical`, `plan_overlap` |
| `footprint_offset_metres` | number, optional | grows the subject's footprint for `vertical` |
| `vertical_direction` | string, optional | `either` (default), `above` or `below`: where a counterpart must lie for `vertical` |
| `subject_extent`, `counterpart_extent` | string, optional | `body` (default), `leaf_swing` (also `door_swing`) or `disc`: what each side is measured by |
| `subject_radius_property`, `counterpart_radius_property` | propertyReference, optional | with `disc` on that side: the radius each of its objects states, a length |
| `subject_surface`, `counterpart_surface` | string, optional | `vertical` only, declared together: `top` or `bottom` of the subject to `top`, `bottom` or `nearest` of the counterpart |
| `elevation_overlap` | string, optional | `any` (default) or `overlapping`: `horizontal` only relates counterparts at the subject's heights |
| `elevation_offset_metres` | number, optional | with `overlapping`, the height gap a counterpart must stay under (zero: the heights overlap) |
| `relationship`, `direction`, `follow_chain`, `path`, `skip_absent_relationship_ends` | optional | the container traversal |
| `container_selector` | selector, optional | with a traversal, only reached objects it picks are containers |

The modes:

- `nearest`: the nearest counterpart lies within the bounds. At least one
  bound must be declared, and the minimum must not exceed the maximum. That is
  no counterpart closer than the minimum and at least one within the maximum.
- `none_closer_than`: no counterpart lies closer than a positive
  `minimum_metres`; a maximum is refused. The finding names every
  counterpart that is certainly too close.
- `at_least`: at least `count` counterparts lie within `maximum_metres`,
  and no nearer than `minimum_metres` when one is declared: N within a
  range.

**A solid inside another.** A distance in space is 0 between two solids of
which one lies inside the other, as in plan, however much material surrounds
the inner one. The finding says so: "nearest counterpart … is at distance
0.0000 m, closer than the required 0.1000 m; the object lies inside it, their
surfaces 0.2000 m apart". A maximum is therefore met by such a pair: "a
sleeve within 0.1 m of a wall" is not missed by the sleeve in the middle of a
thick wall, and nothing is nearer to the wall than what is in it. In a range
beginning above zero it does not count. Against a space or an opening the
distance is to its surface, and where the source does not say which the
objects are, only what holds either way is decided
([A body inside another](#a-body-inside-another)).

With `plan_overlap`, a distance is zero or none, so `none_closer_than` with
any positive minimum forbids overlapping footprints and `at_least` with any
maximum requires them.

With `vertical`, `vertical_direction` counts only counterparts above the
subject or only those below it, as the vertical projection defines them.
"A sprinkler at most 0.5 m below the ceiling" is `nearest` with
`maximum_metres` 0.5 and `above` (the ceiling lies above the sprinkler);
"nothing above within 2 m" is `none_closer_than` with `minimum_metres` 2
and `above`. A direction or an offset with another projection is an
invalid declaration.

**Surfaces.** The plain vertical distance is the gap between two extents.
`subject_surface` and `counterpart_surface` choose the surfaces instead: the
subject's `top` or `bottom` level, and the counterpart's `top` or `bottom`
level (the difference of the two levels in the direction, for bodies whose
footprints are related) or its `nearest` surface, the part of it directly
over or under the subject's footprint nearest to the subject's level. The
six pairs a check commonly chooses among are all spelled this way: a
sprinkler's top to the nearest surface above is the sloped slab's underside
right above it, not the slab's lowest point elsewhere. `nearest` takes no
`footprint_offset_metres`. A tessellated nearest surface has an upper bound
only from a witness well inside the footprint, so a shortfall may be left
not evaluated.

**Heights.** A `horizontal` distance ignores heights: a counterpart one
storey up can be close in plan. With `elevation_overlap` `overlapping` only
counterparts whose vertical extent overlaps the subject's count, or with
`elevation_offset_metres` those whose height gap is below it (a band around
the subject's heights). A counterpart whose extent cannot be read, or whose
gap straddles the offset, is unknown; the subject's own unreadable extent
leaves it not evaluated. It needs the vertical-extent service.

**Scoping.** With a traversal declared, only counterparts sharing a container
with the subject are measured: the objects the traversal reaches from each,
through declared relationships or derived ones such as
`axioval:derived.contained-in-space`. An object reaching no container shares
none. A subject whose containers cannot be decided is not evaluated; a
counterpart whose containers cannot be decided is undecided. With
`container_selector` only the reached objects it picks are containers, so
sprinklers reaching both a fire zone and a lighting zone are scoped to the
fire zone alone: two sharing only the lighting zone are not paired. A
reached object the selector cannot decide may be a shared container, so the
pair is undecided unless a surely picked one is shared.

**Judging intervals.** A counterpart counts within a range only when its whole
interval lies inside, and breaks a minimum only when its whole interval lies
below. A counterpart whose interval straddles a bound, whose distance or
extent could not be measured, or whose container is undecided is **unknown**.
A verdict is given only when the unknowns cannot change it: a count is met by
certain counterparts alone, and a shortfall stands only when even counting
every unknown falls short. A certain violation stands whatever else is
unknown. When nothing lies within a maximum, that is a finding: the broad
phase is complete, so a pair it does not report is farther apart than the
margin.

**Door and window swings.** With `subject_extent` or `counterpart_extent`
`leaf_swing` (`door_swing` is the same extent under its older name), that
side is measured by its swing footprint instead of its body: the plan
sectors its side-hinged leaves sweep (a door's leaves, a window's
casements), and the rectangle each tilting window panel sweeps out to its
height along its opening direction, as the object-frame service states
them (`ObjectFrameService::leaves`). Only `horizontal` is
allowed, since a footprint is a plan shape; anything else is an invalid
declaration. Each sector is bracketed between an inscribed and a
circumscribed convex polygon (64 per quarter turn, a radial gap under
0.12 mm per metre of leaf), so the distance is the interval from the
circumscribed polygons' distance to the inscribed ones'. A swing measured
against a body goes through `measure_region_distance`; two swings are
measured against each other without geometry. A door or window whose
leaves neither swing nor tilt (sliding, rolling, fixed) sweeps nothing and
has no distance to anything. One whose leaves cannot be read, or an object
that is neither a door nor a window, is not evaluated as a subject and
unknown as a counterpart. A window panel tilting in a plane that is not
vertical (a skylight) is not evaluated. The broad phase is the
plan gap between the footprint's box and the counterpart's box grown by its
chord deviation, which bounds the distance from below. "No column within
0.5 m of a door's swing" is `none_closer_than` with `subject_extent`
`leaf_swing`; "no door swing within 0.5 m of another" declares both sides,
and "no casement opening over a walkway" selects the windows.

**Reach discs.** With `subject_extent` or `counterpart_extent` `disc`, that
side is measured by the disc of the radius its objects state under
`subject_radius_property` or `counterpart_radius_property`, about their
placement points: the origin the source places the object at, never its
footprint's centre, so a turned placement or a jib drawn in some slew
position changes nothing. Only `horizontal` is allowed, as for swings. The
distance needs no polygon: it is the plan distance from the centre, to a
body's footprint (`measure_line_distance`), to a door's swing or to another
disc's centre, less the radius or both radii, and zero where that is
negative. Its rounding is bracketed, and a radius measured to an interval
widens it. A radius is a length: a bare number states no unit and leaves the
object not evaluated, as a negative one does. A subject stating no radius
(absent, null or blank) is one finding, `missing value: its
Pset.CounterJibLength is not stated`, and nothing else of it is judged; a
counterpart stating none is as unknown as one whose extent cannot be read.
"Containers keep 2 m from the circle a counter jib sweeps" is
`none_closer_than` with `counterpart_extent` `disc` and
`counterpart_radius_property` the jib's length.

These capabilities fail closed:

- A missing service or an invalid declaration refuses every subject.
- An object whose extent cannot be read is reported not evaluated, because
  pairs involving it were never checked.
- A failed pair measurement leaves its subject not evaluated.
- For `distance`, an unmeasured counterpart leaves a subject not evaluated
  whenever that counterpart could change the verdict: it might break a minimum
  or complete an unmet count. A count already met by measured counterparts
  stays met.
- A projection the service does not measure leaves every subject not
  evaluated.

A finding names its counterpart in `related` and carries the measurement's
evidence. A finding measured on tessellated geometry says so in its message,
and its evidence is not exact.
