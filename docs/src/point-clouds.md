# Point clouds beside a model

Whether something was built as modelled, and whether something new clears
what already stands, is answered by a scan. The engine reads **LAS** (1.0 to
1.4), **LAZ** and **E57** point clouds as evidence beside the models:

```bash
axioval check --model building.ifc --geometry \
  --point-cloud 0.006=ground-floor.e57 --point-cloud-in model \
  --definitions d.json --ruleset as-built.json
```

A cloud is **never an object**. No rule selects one, nothing of it is
counted, listed or reported, and it is no source of the check. It is
something an object is measured against, as a [terrain](./terrain.md) is.

## What points prove

A point is a sample with an error. The two directions of a statement about
it are not alike, and the engine never confuses them.

| Statement | Proven by | Needs |
|---|---|---|
| Something stands within `d + e` of here | a point at distance `d` | the accuracy `e` |
| Nothing scanned stands nearer than `d - g - e` | no point nearer than `d` | the accuracy, and that the place was scanned with gaps no wider than `g` |
| Nothing stands here | nothing | no scan shows it |

- **An upper bound on a distance needs only points and their accuracy.**
  Within the accuracy of every point lies a real surface.
- **A lower bound needs density.** A surface nearer than the nearest point
  would have left a point only where the place was sampled closely enough.
  The density is read from the points around the place measured, never
  averaged over the cloud, and a place too sparse for the spacing asked is
  not sampled at all.
- **No points show nothing.** A place without points may be a hole in the
  wall, a mirror, a cupboard in the way or a room nobody entered. It is
  never read as "no wall", nor as "no deviation": what needs it is not
  evaluated.

The *scanned surface* the values below speak of is therefore the part of
what was built that the points sample, and nothing else.

### What the scanner could not see

A scanner sees surfaces from where it stood. Of a wall scanned from one room
the scan holds one side. That side can be compared; the other side, the
wall's thickness and whether the two sides are parallel cannot, and no value
here claims them: `side=both` is not evaluated, and `side=seen` answers for
the side that was seen and says so in its evidence.

What stands before a wall hides it. A cupboard 5 cm before a wall is, within
a reach of 10 cm, the nearest scanned surface to the wall behind it, and is
measured as such: 5 cm of deviation. Within a reach of 3 cm the wall behind
the cupboard is without points. The reach is the rule's statement of what
may still be the wall; keep it as small as the largest deviation worth
telling apart.

Clutter close to a face (a skirting board, a picture) is taken for the
face. So are points that belong to nothing (between two edges, off a glass
pane): the accuracy stated has to hold for them too, or they have to be
removed or classed as noise before.

## The values

A wall as built is no object, so there is no counterpart for a rule to
select. The scan is asked about through **measured values of the modelled
object**, read by expressions, tables, aggregations and templates like
every other one ([Derived properties and measured
values](./derived.md)):

```text
scan_deviation;direction=own_y;side=seen;reach=0.05;spacing=0.02
scan_coverage;direction=own_y;side=seen;reach=0.05;spacing=0.02
scan_distance;reach=0.5;surroundings_spacing=0.02
```

### `scan_deviation`

How far a side of the object lies from the scanned surface, at the place of
the side that lies farthest from it. It is an interval in metres; "the wall
stands at most 15 mm from where it was drawn" is

```json
{"kind": "compare", "operator": "lessThanOrEquals",
 "left": {"kind": "property", "propertySet": "axioval:measured",
          "property": "scan_deviation;direction=own_y;side=seen;reach=0.05;spacing=0.01"},
 "right": {"kind": "literal", "value": {"type": "quantity", "value": 15, "unit": "mm"}}}
```

- `direction` and `side` pick the surfaces: those whose outward normal lies
  within 45 degrees of the axis (`front`) or against it (`back`), each of
  `both`, or those the scan has points of (`seen`). `across` is the axis
  across a wall's footprint, whatever its placement.
- `reach` is how far before or behind the side a point is still its. It is at
  most half the distance to an opposite side, or a point could be of either;
  a wall 10 cm thick takes a reach of 5 cm. A wall built farther off than
  the reach has no points and is not evaluated.
  Only the places where the body is thinner than that are left open, such as
  the last centimetres of a wall cut at a slant: they count as neither sampled
  nor unsampled, so `scan_coverage` is an interval there. A body that is
  thinner everywhere is refused.
- A body made of touching parts, such as a wall measured as the union of its
  layers, is measured as one piece: where two parts lie on one another, up to a
  millimetre apart, neither surface is a side.
- A surface at 45 degrees beside others that face the side, such as the
  mitred end of a wall, is left open in the same way: it faces the next side as
  much, and the points at its edge are of the surface beside it.
- `spacing` is how near a point must lie to a place, along the side, for the
  place to count as sampled: about twice the scan's own spacing there.
- `coverage` is the share of each side that must be sampled, all of it by
  default. Sides are rarely scanned whole: other walls and slabs run into
  them, furniture stands before them. With `coverage=0.8` the deviation is
  that of the sampled part, at least four fifths of the side, and the rest
  is not spoken for. The share is in the evidence.

The distance is taken *from the side to the scan*, not from the points to
the model. What else was scanned nearby, such as the floor at the wall's
foot, can then never enlarge it.

The interval is as wide as twice the accuracy and about the gap between
points. Where the limit lies inside it, the rule is not evaluated. A denser
scan and a smaller `spacing` narrow it.

The lower bound makes one claim, stated here because points cannot prove it:
*a surface near a sampled place is scanned as densely as that place*. It is
made only of the places around the one the bound is taken at, and never of
one without points: near a hole, or near the end of the scan, what may be
there unseen counts, and the lower bound falls, to 0 if need be.

### `scan_flatness` and `scan_lean`

Tolerances for surfaces are stated for the surface itself: how large the gap beneath a
straight edge of a stated length may be, and how far a wall may lean over its height.
Both are read from what was scanned on a side, whatever the model says of it.

`scan_flatness` takes `direction`, `side`, `reach`, `spacing` and `coverage` as
`scan_deviation` does, and `edge`, the length of the straight edge. The points over
each square of the side, a `spacing` wide, are averaged. The edge is laid along the
side, across it and diagonally between any two squares no farther apart than it is
long. Over a hollow the gap is beneath it; over a bulge it rests on the crown and
stands off at both ends. "No gap beneath a two-metre edge is larger than 5 mm":

```json
{"kind": "compare", "operator": "lessThanOrEquals",
 "left": {"kind": "property", "propertySet": "axioval:measured",
          "property": "scan_flatness;direction=own_y;side=front;reach=0.05;spacing=0.05;edge=2;coverage=0.9"},
 "right": {"kind": "literal", "value": {"type": "quantity", "value": 0.005, "unit": "m"}}}
```

`scan_lean` is how far the plane that fits the squares best leans out of plumb over the
height of the side, forwards or backwards. A side that does not stand upright has none.

Each point may be off by the scan's stated accuracy. A gap is therefore known within
twice of it, a lean within up to about three times of it: a scan accurate to 1 mm
decides a tolerance of 5 mm, one accurate to 5 mm does not.

### `scan_coverage`

The share of the side that is sampled, from 0 to 1, of several sides the
least. It says where the scan can be read. A rule that asks for a scan
before anything is judged by it uses this value; a low share is no
finding about the building.

### `scan_distance`

The least distance between the object's body and anything scanned, 0 where
something scanned lies in the body. It answers clearance to what already
stands: a new duct and the scanned beams.

Points alone prove what is too near. That *nothing* is too near they
cannot, so without more the lower bound is 0: a clearance is found violated,
or it is not evaluated, never found kept. `surroundings_spacing` is the
rule's claim that everything within the reach was scanned with no gap wider
than that. With it the distance has a lower bound. The claim is the
author's; the engine only refuses it where the nearest point stands alone.

### Beside `distance`

The capability and the measured value `distance` measure between objects,
and stay so: a scan is no object, has no kind or identity, and could be
selected only by making it one, with findings and counts of its own.
`scan_distance` is the same quantity against the scan (the least distance
between the two, 0 where they meet), and as an interval it is judged as
`distance` is: a limit inside it is not evaluated. The least distance is
rarely what an as-built check asks, though: a wall that leans 5 cm off at
its top still touches its scan at its foot. `scan_deviation` is the greatest
one.

## Accuracy

The accuracy is the farthest, in metres, any point may lie from the surface
it was scanned on: the instrument's error, the registration of the scans to
each other and their georeferencing together, as a bound and not as a
standard deviation. Neither LAS nor E57 has a place for it (E57 states the
sensor, its temperature and the air pressure, not its error), so
`--point-cloud` requires it for every file and none is ever assumed.

What can be read is added to it: half the step a file stores coordinates
in, the precision of single-precision numbers, and the rounding of map
coordinates. With several files the largest error holds for all.

A body that is a tessellation widens both bounds by its deviation, as in
every measurement.

## Where a cloud stands

`--point-cloud-in model` declares that the files are in the first model's
own coordinates, in metres. Nothing in a file can prove it, so it is the
caller's word; a file that states another unit is refused.

`--point-cloud-in map` places each file by the rules for [city
models](./city-models.md#where-it-stands): the first model's map conversion
and the cloud must name one plan system by its EPSG code, one known to state
easting before northing in metres, and one height system. No coordinate is
converted between systems. A cloud names its system as well-known text (LAS,
E57) or `GeoTIFF` keys (LAS); a system described without its EPSG code is
not guessed. A deviation is one in space, so without comparable heights the
cloud is not placed; `--declare-shared-frame` takes the heights as one
where a statement is merely missing.

A cloud that cannot be placed leaves **every** value read against the scan
not evaluated, with the reason, and the integrity warning
`point-cloud-not-compared`. Of several files the rest is not used alone:
it is not the scan that was supplied.

## Files

A LAS or LAZ point marked withheld or synthetic, or classed as low or high
noise (7, 18), and an E57 point marked invalid are left out: the file says
they are no measurement of a surface. How many is recorded. E57 clouds are
turned and moved by their pose; spherical coordinates are read.

A file is untrusted. Counts, lengths and offsets are held against the
file's length before they are used, nothing is allocated by a number a file
states, E57 metadata is read up to 16 MiB, and the bytes an E57 cloud takes
are held against the points it gives. A file that contradicts itself stops
the check by name, as a model does.

The result's `geometry.point_clouds` records each file: its format, SHA-256,
stated accuracy, how many points it states, leaves out and had near a body,
and how it was placed or why nothing was compared with it. The evidence of
every value names the files by their SHA-256.

## Memory

Points are streamed, and only those within `--point-cloud-reach` (0.5 m
unless given) of a body are kept, in cubes of that size, at 12 bytes a
point. A rule asking for a farther reach is not evaluated. The index counts
against the check's [memory budget](./memory.md) while it is built and while
it is held; past the budget the clouds are refused by name, whatever the
order of their points.

Measured with `tests/scale.rs` of `axioval-pointcloud` (a release build on
one thread, on a busy machine, so the times are upper ends): a LAS file of
40 walls of 30 m², nine tenths of its points on them and the rest in the
rooms between.

| Points | Kept | Index | Peak of the process | Reading | 40 sides compared at 20 mm |
|---:|---:|---:|---:|---:|---:|
| 10 million | 9 million | 105 MiB | 172 MiB | 4 s | 16 s |
| 100 million | 90 million | 1.0 GiB | 1.6 GiB | 37 s | 20 s |

While the index grows its lists hold spare room, given back when the last
point is read, so the budget has to cover about 1.5 times the index. The
time a side takes follows its area and the spacing, not the points: a side
is compared cell by cell, a third of the spacing wide, and the cells are
admitted against the same budget.
