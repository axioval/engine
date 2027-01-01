# City models beside a model

Planning checks ask what stands around a building: how far the neighbours
are, whether a crane reaches over them, how a parcel lies. The surroundings
come as a city model, so the engine reads **CityJSON** 1.1 and 2.0 and
**CityGML** 2.0 and 3.0 files as sources of a check, beside the IFC models:

```bash
axioval check --model building.ifc:architecture --model district.city.json:context \
  --definitions d.json --ruleset planning.json --geometry
```

Every city object (a building, a building part, a parcel, a road) is an
object of its own source, `cityjson:district.city.json/<id>` or
`citygml:district.gml/<id>`, and rules select, read and measure it as any
other. The two formats state one conceptual model, so a building is the same
object with the same measurements in either; what differs is told under
[CityGML](#citygml).

## What an object states

- Its **kind** is its CityJSON type (`Building`, `LandUse`). A package binds
  concepts to types and attributes in the type system
  `https://www.cityjson.org/schemas/cityobjects`, one for every format and
  version, which name the same objects. The abstract classes `AbstractCityObject`,
  `AbstractBuilding`, `AbstractBridge`, `AbstractTunnel` and
  `AbstractTransportationSpace` select their subtypes. What an extension's
  type (`+NoiseBarrier`) is of is unknown, so a selection by class leaves it
  not evaluated.
- Its **attributes** are properties of the set `attributes`: text, numbers,
  booleans and lists of them, with their JSON type as data type. An attribute
  stating an object is present and holds no value of its own. A number has no
  unit, since the file states none.
- Its **parents and children** are the relationship `children`, which the
  source-neutral `aggregation` (a building to its parts) and `group` (a
  `CityObjectGroup` to its members) split.

A rule written for IFC alone names nothing in a city model's type system, and
is then not evaluated for that source, once per rule (see [Concept
binding](./concept-binding.md)). Declare disciplines, as above, and scope the
rule to its own.

A malformed CityJSON file is refused as a whole, by name and place: more than
256 MiB, another version, two objects with one id, a parent or child that is no
object, an object that is its own ancestor, an index past the vertices, a
ring of fewer than three vertices, a scale that is not positive.

## CityGML

A CityGML 2.0 or 3.0 document is read into the same objects, named as CityJSON
names them (`Room` is a `BuildingRoom`, `HollowSpace` a `TunnelHollowSpace`, an
interior installation a `BuildingInstallation`). Types CityJSON has no name for
keep their own: `ReliefFeature`, `Track`, `TransportationComplex`,
`GenericUnoccupiedSpace` and `GenericLogicalSpace`.

- **Bounding surfaces.** Walls, roofs, doors, windows and traffic areas are no
  objects. Their faces are the object's at their level of detail, unless a
  geometry of its own already states them, as a solid does that refers to its
  walls.
- **Spaces.** Version 3.0 states objects as spaces with boundaries: the
  boundaries are the bounding surfaces above, whether a building's walls or
  the traffic areas of a road's sections. The volume of a traffic space is
  the air over the road, no part of it, and is not read.
- **References.** `xlink:href` is followed within the document. A group's
  members and a part stated elsewhere are related as if nested.
- **Attributes.** Simple properties are attributes under their local names,
  repeated ones a list. `measuredHeight` and every other measure is a quantity
  in its `uom`, `storeysAboveGround` and `yearOfConstruction` are whole
  numbers. A generic attribute goes by its `name`, one in a
  `genericAttributeSet` in the property set of that name. A measure in an
  unknown unit is not evaluated, never read as a number.
- **Identity.** An object goes by its `gml:id`. One without is named by its
  place in the document (`/cityObjectMember[3]/Building[1]`), and `integrity`
  warns of it (`citygml.object-without-id`): another export may number it
  differently.
- **Versions.** The versions of an object that version 3.0's versioning
  states are each an object, and a time series changes no attribute;
  `integrity` names what is not read of them (`citygml.feature-not-read`).
- **Not read:** a shape in a library file, a ring of curves or one that does
  not end where it starts, geometry an extension states in its own terms.
  Such an object is unmeasured. Of a
  terrain, only the `TINRelief` is read (`citygml.relief-not-read`).

A document is refused as a whole, by name, when it declares a document type
(so no entity is ever declared, fetched or expanded), nests elements more than
256 deep, states two reference systems, refers to an element that is not there
or to another file, or holds a reference leading back to itself, two elements
with one id, a position that is no three finite numbers, or references that
would multiply its faces beyond eight for each of its elements.

## Where it stands

With `--geometry`, a city model is placed in the coordinates of the first IFC
model. The two meet on the map, and only there: the IFC model's map
conversion (`IfcMapConversion` onto an `IfcProjectedCRS`) and the reference
system the city model states (CityJSON's `referenceSystem`, CityGML's
`srsName`) must both name **one plan system by its EPSG code**. A
compound code is read as the systems it joins, so `EPSG:7415` and
`EPSG:28992` name one plan. The German surveying authorities' names of ETRS89
/ UTM (`urn:adv:crs:ETRS89_UTM32*DE_DHHN2016_NH`) are read as the codes they
stand for. The conversion's offset, turn and scale are
applied. No coordinate is converted from one reference system into another.

The city model is not placed, and all its objects are unmeasured with the
reason, when

- either source names no reference system, or one that is no EPSG code;
- the codes differ;
- the system is not known to state easting before northing in metres (the
  codes known are the UTM zones of ETRS89, WGS 84 and ED50 and a number of
  national grids; Gauss-Krüger codes that state northing first are not);
- the IFC model's conversion cannot place it: a world frame that is not the
  identity, or a scale more than 0.1 % from one that is no conversion between
  the model's and the map's units.

**Heights** are compared apart from the plan. A height system is stated by a
compound reference system (`EPSG:5555`, `EPSG:25832+7837`) or, in an IFC
model, by `IfcProjectedCRS.VerticalDatum`, as an EPSG code or a common name
(`DHHN2016`, `NAP`). Where both sources state one, bodies are measured in
space. Where the systems differ, or either is unstated or not known, only
**plan distances** are measured (`projection` `horizontal`, and the distances
of discs and door swings); a distance in space, an elevation, a clash is not
evaluated. `--declare-shared-frame` takes the heights as one where a
statement is merely missing, never where two differ.

The result's `geometry.placed_sources` records each city model placed: the
model it stands beside, the plan system, the height system, or why the
heights are not compared.

Map coordinates are millions of metres, where a number rounds to about a
nanometre. The vertices are computed exactly, as decimals, less the model's
origin; every body is declared within the rounding of the origin itself,
about 2e-8 m, so a distance that close to a limit is not evaluated. Whether a
conversion's scale applies to heights is read both ways, and a body is
declared within the difference.

After a city model is placed, its coordinate system in the check is the one
it was placed in, so context zones and the terrain are found for its objects.

## What is measured

- **Level of detail.** Each object is measured at the highest level it states
  a surface at, or at the one `--city-lod` picks: `2` the finest of level 2,
  `2.2` exactly that. An object stating none of it is unmeasured, never
  measured at another. Level 0 is a footprint: the shape of a parcel, never of
  a building.
- **Bodies.** Solids and composite solids are measured as solids, and surfaces
  that close as the solid they bound. Templates are placed. A face whose
  corners leave its plane has no one surface, and its body is declared within
  the slab the corners span.
- **Open surfaces.** A building whose surfaces do not close is no solid: a face
  is missing. It is declared within a distance covering any that would close
  it (half the diagonal of the box round the open edges), so what is measured
  of it is an interval, decided only clear of it, and `integrity` lists
  `shape.open-surface`. What needs an inside, such as a clash, is not
  evaluated. A corner all of whose faces are missing is stated nowhere, so a
  roof left out with its ridge is not known to be missing higher than its
  eaves.
- **Parts.** A building without a body of its own is the union of its parts,
  installations and constructive elements. One with a body of its own is that
  body; its installations are objects of their own.
- **Land and rooms** occupy no material. Parcels, roads, water and the
  terrain, and rooms, storeys and units, are measured by a distance or
  containment rule that names them and obstruct nothing.
- **A room itself.** A rule about a room, storey or unit whose surfaces close
  measures it as it does an `IfcSpace`: `clear_height`, `area`, `perimeter`,
  `floor_area_by_height`, `volume` and what else is taken from its plan. One
  whose surfaces do not close is not evaluated, and the message says so.
  What compares a room with the bodies around it (overlaps, duplicates,
  space boundaries) is not evaluated in a city model.
- **Nothing stated.** An object with points, lines or a footprint only has no
  body: unmeasured, and as an obstacle passed over and named, as an IFC
  product without a shape is.

Textures and materials, points and lines (terrain intersections among them)
and semantic surfaces are not read; `integrity` warns of the first two
(`cityjson.appearance-not-read`, `cityjson.points-and-lines-not-read`), of an
extension's types (`cityjson.extension-type`), and of a parent and child only
one of which names the other (`cityjson.one-sided-relation`). A CityGML
source's codes begin with `citygml.` instead.
