# Derived properties

Some values a check needs are not stated by any source: a class a ruleset
assigns by its own rules, a group its members imply, or a size measured
from an object's body. The engine derives them and answers them as
properties of reserved sets, through the same property resolver as stated
properties, so every selector, property reference, table key and category
reads them unchanged. Their names are the engine's or the ruleset's own and
bind to no concept.

## Classifications

A ruleset declares `classifications`, by id: ordered rows, each a selector
and the class name it assigns.

```json
"classifications": {
  "space-use": {
    "id": "space-use",
    "name": {"default": "Space use", "translations": {}},
    "mode": "firstMatch",
    "rows": [
      {"selector": {"kind": "property", "property": "t.Name", "operator": "like",
                    "value": {"type": "string", "value": "Office*"}}, "class": "office"},
      {"selector": {"kind": "property", "property": "t.Name", "operator": "like",
                    "value": {"type": "string", "value": "*Lab*"}}, "class": "lab"}
    ]
  }
}
```

Every object is read as the property `space-use` in the set
`axioval:classification` (`axioval_ir::CLASSIFICATION_SET`):

- `firstMatch` (the default): the class of the first matching row, a string.
  A row decides only once every row before it surely does not match.
- `allMatch`: every matching row's class, distinct, in row order, a list of
  strings; every row must be decided.
- An object no row matches has no value, an exact absence: `exists` is false
  and a keyed table finds no key.
- An object whose deciding row cannot be decided (its property unreadable,
  its concept unbound) cannot be read: every rule reading it leaves it not
  evaluated, never unclassified.

```json
"key_1": {"type": "propertyReference", "propertySet": "axioval:classification",
          "property": "space-use"}
```

### Class trees

A classification may declare `classes`: a tree of classes, each with an
`id`, an optional `code`, a localized `name` and an optional `parent`. A
class without a parent is a root, at level 1; every other class is one
level below its parent. Every row then assigns a declared class id, a
leaf or an inner class, as far as its selector can tell. Without
`classes` a classification is flat, its classes the names its rows
assign, and it behaves and serializes exactly as before.

```json
"cost-group": {
  "id": "cost-group",
  "name": {"default": "Cost group", "translations": {}},
  "classes": [
    {"id": "kg-300", "code": "300", "name": {"default": "Building construction", "translations": {}}},
    {"id": "kg-330", "code": "330", "name": {"default": "External walls", "translations": {}}, "parent": "kg-300"},
    {"id": "kg-331", "code": "331", "name": {"default": "Load-bearing external walls", "translations": {}}, "parent": "kg-330"}
  ],
  "rows": [
    {"selector": {"kind": "property", "property": "t.LoadBearing", "operator": "equals",
                  "value": {"type": "boolean", "value": true}}, "class": "kg-331"},
    {"selector": {"kind": "entityType", "objectType": "t.Wall"}, "class": "kg-330"}
  ]
}
```

A hierarchical classification reads in `axioval:classification` as:

- `cost-group`: the class a row assigned, as for a flat one (`kg-331`).
- `cost-group;level=<n>`: the class at level `n` on the way from the
  assigned class to its root: the class itself at its own level, an
  ancestor above it (`kg-300` at level 1). An object whose class lies above
  the level (an inner class at level 2 read at level 3) has no class there,
  an exact absence, as an unclassified object has none. An all-match
  classification lists the distinct classes at that level, in row order.

`n` is a positive integer written without leading zeros, at most the
tree's depth; any other parameter, and a level on a flat classification,
is an unknown concept. The value is the class id, so a takeoff grouped by
`cost-group;level=1` has one group per root.

A `derivedClass` selector selects the objects a classification assigns a
class, or with `includeDescendants` that class or any below it, as the
`classification` selector's `includeDescendants` does for a source's
classification codes:

```json
{"kind": "derivedClass", "classification": "cost-group", "class": "kg-330",
 "includeDescendants": true}
```

An all-match classification's object is selected when any class it
assigns is. An unclassified object is not selected, and one whose class
cannot be derived is not evaluated. The class must be declared (for a
flat classification, assigned by a row, and it has no descendants), or
compilation refuses it as an unknown concept (kind
`axioval:classification class`, concept `<classification>/<class>`). The
selector reads its classification, so a classification's rows may use it
on another classification, never in a cycle.

### Deriving and compiling

The runtime classifies every object before any rule runs, each
classification after those its rows read; its rows are evaluated by the
host's outcome refiner. `axioval:capability.unclassified-object` (parameter
`classification`, the id) reports every selected object a classification
leaves unclassified. `axioval:capability.quantity-takeoff` groups
quantities by the class ([Information takeoff](./capabilities.md#information-takeoff)).

Compilation refuses (`EngineError::InvalidClassification`) a classification
declared under another key than its id, without rows, with a blank class,
with a row reading a rule's outcome (classes are derived before any rule
runs), classifications reading one another in a cycle, a classification
declared by two rulesets compiled together with different rows or classes,
declared classes with a blank or repeated id or code, a parent that is not
declared, parents forming a cycle, a row assigning an undeclared class
(all checked by `axioval_ir::contract::ClassTree::of`), and any
classification when the host registered no outcome refiner. A reference to
an undeclared classification is an unknown concept
(`EngineError::UnknownConcept`, kind `axioval:classification`).

## Derived groups

Groups such as flats, departments or zones are often implied by a value
every member states (a flat number on every room) rather than stated as
groups. A ruleset declares `groupings`, by id: the objects grouped
(`members`, a selector) and what they are grouped `by`.

```json
"groupings": {
  "flats": {
    "id": "flats",
    "name": {"default": "Flats", "translations": {}},
    "members": {"kind": "entityType", "objectType": "t.Space"},
    "by": {"kind": "property", "propertySet": "t.Pset", "property": "t.FlatNumber"}
  }
}
```

- `{"kind": "property", "propertySet": …, "property": …}` groups by equal
  values of one property, read as a property selector reads it: text as
  stated (case and spaces count), an integer, a boolean or a number. A
  derived class is read in the set `axioval:classification`, so rooms are
  grouped by their space use with `"propertySet": "axioval:classification",
  "property": "space-use"`.
- `{"kind": "classification", "system": "Uniclass"}` groups by the code the
  member's assignment in that system carries, as its source states it.

- `{"kind": "compartment", "separators": …, "boundary": …}` forms
  compartments, below.

Members of one source sharing a value form one group. Each group is a
derived object, never a model object: its identity is
`axioval:group/<grouping>/<value>` in its members' source, its kind
`axioval:group`, and it states nothing a source states.

- A `derivedGroup` selector selects a grouping's groups, `{"kind":
  "derivedGroup", "grouping": "flats"}`. Only it reaches them, as only an
  `entityType` selector reaches resource objects, so no rule written before
  groupings existed selects a group. A report carries the groups its
  outcomes name in `resources`.
- The relationship `axioval:derived.group;by=<grouping>` runs from each
  member to its group, so `backward` from a group reaches its members, and
  a shared-group query from a member reaches the others of its group.
  `group-composition` checks each flat's rooms with `relationship`
  `axioval:derived.group;by=flats`, `direction` `backward`, and reports the
  rooms in no flat through `ungrouped_selector`.
- The reserved set `axioval:group` states a group's `key` (the value its
  members share, as text) and `members` (how many, an integer); no other
  object has either. `axioval:measured` `area` is the union of its members'
  footprints, each overlap counted once, so `keyed-limit` with `plan-area`
  bounds a flat's area.

A selected object without a value (absent, null or blank text, or no code
in the system) is ungrouped: a member of no group. One whose selection or
value cannot be read (an unreadable or undecided property, a list or a
quantity, several codes in the system, an assignment naming no system)
could belong to any group of its source, or to one not listed: every group
of that source is then undecided (its members, its count and its area are
not evaluated), and the source's list of groups is incomplete, so a rule
selecting them is not evaluated for that source as a whole.

### Compartments

Fire compartments are often implied by fire-rated walls and slabs rather
than stated as zones. A `compartment` grouping derives them: the connected
regions of its members not separated by an element `boundary` selects.

```json
"by": {
  "kind": "compartment",
  "separators": {"kind": "anyOf", "operands": [
    {"kind": "entityType", "objectType": "t.Wall"},
    {"kind": "entityType", "objectType": "t.Slab"}]},
  "boundary": {"kind": "property", "propertySet": "t.Pset_WallCommon",
               "property": "t.FireRating", "operator": "matches",
               "value": {"type": "string", "value": "EI ?(60|90|120)"}},
  "tolerance": 0.05,
  "overlap": 0.3
}
```

- Two members join across a `separators` element that `boundary` surely
  does not select when they lie on opposite faces of it, by the geometric
  adjacency `axioval:derived.adjacent-across;tolerance=…;overlap=…`
  (defaults 0.05 and 0.3; see [Relationships derived from
  geometry](./capabilities.md#relationships-derived-from-geometry)). Two
  members on the same face are not joined by it. Compartments read the
  geometry's faces directly, since stated space boundaries record none.
- Two members also join where they touch (within `tolerance`, by the
  proximity service) without lying on opposite faces of a boundary element,
  so an open-plan zone modelled as several spaces is one compartment.
- Each connected region is a group, keyed by its least member's identity
  (`axioval:group/<grouping>/<least member>`); a member joined to nothing is
  a compartment of its own. Its `area` is the union of its members'
  footprints, so `keyed-limit` with `plan-area` bounds the compartments'
  area, and every member lies in exactly one compartment.

Nothing undecided is assumed. A join that may or may not hold (an element
whose selection by `separators` or `boundary` is undecided, a contact the
measurement cannot settle, a contact beside a boundary element whose faces
are unknown) leaves the compartments it could merge undecided. An element
that may join members whose faces cannot be read (a room straddling the
tolerance, an element neither a straight wall nor a flat slab), a member
whose extent cannot be measured, and a missing derived-relationship or
proximity service leave every compartment undecided. A tolerance must be
finite and at least zero and an overlap finite and positive, or the
grouping is invalid.

The runtime derives the groupings after the classifications and before any
rule runs. Compilation refuses (`EngineError::InvalidGrouping`) a grouping
declared under another key than its id, an id that is blank or holds `:`,
`;`, `|`, `/` or whitespace, members reading a rule's outcome or a derived
group, a key in the set `axioval:group`, a blank system, a grouping two
rulesets compiled together declare differently, and any grouping when the
host registered no outcome refiner. A classification row reading derived
groups is refused too (`InvalidClassification`), and a `derivedGroup`
selector naming an undeclared grouping is an unknown concept (kind
`axioval:grouping`).

## Declared relations

Users often relate objects the model does not relate: this pump serves
that room, this detail belongs to that wall. A ruleset's `relations`
declare such relations, by id, so rules can follow them like any
relationship the model states:

```json
"relations": {
  "serves": {
    "id": "serves",
    "name": {"default": "Serves", "translations": {}},
    "from": {"kind": "entityType", "objectType": "ex.pump", "includeSubtypes": true},
    "to": {"kind": "entityType", "objectType": "ex.room", "includeSubtypes": true},
    "by": {"kind": "pairs", "scheme": "ifc-globalid", "pairs": {
      "type": "tableFile", "path": "serves.csv", "sha256": "…",
      "columns": [
        {"id": "from", "header": "pump", "kind": "string"},
        {"id": "to", "header": "room", "kind": "string"}
      ]}}
  }
}
```

The relationship `axioval:derived.relation;id=<id>` runs from each object
`from` selects to the objects `to` selects that `by` pairs it with, and
`backward` from a to-object to its from-objects. It is usable wherever a
relationship is: a traversal `relationship` or `path` (so
`property-comparison` compares each pump's capacity with the requirement of
the rooms it serves), a `related` selector, takeoff `related` columns and
categories. An object is never related to itself, and `follow_chain` (or a
`+` step) follows the relation transitively.

`by` pairs objects in one of three ways:

- `pairs`: a `table` or `tableFile` value (see
  [Tables from data files](./capabilities.md#tables-from-data-files)) with
  the required text columns `from` and `to`, one pair per row. Without
  `scheme` each cell names an object by its identity as reports write it
  (`<system>:<document>/<local id>`, such as
  `ifc-step:model.ifc/#4711`); with `scheme` by the external id the object
  carries in that scheme (such as `ifc-globalid`). A blank cell or a cell
  of another kind is refused when the package is bound.
- `supplied`: pairs the host supplies at check time, beside the model,
  so the rule package stays the same for every project. The rows name
  objects as `pairs` rows do (with the optional `scheme` alike) and are
  read from a CSV file or one sheet of an xlsx workbook, by the table file
  rules (header row, blank rows skipped, every header declared). The
  optional `columns` declare the text columns `from` and `to` and their
  headers as a `tableFile`'s do; omitted, the headers are `from` and `to`.
  The package states no pairs and no digest itself:

  ```json
  "by": {"kind": "supplied", "scheme": "ifc-globalid", "columns": [
    {"id": "from", "header": "pump", "kind": "string"},
    {"id": "to", "header": "room", "kind": "string"}
  ]}
  ```

  A host reads a file with `SuppliedPairs::read` (or builds rows it read
  itself with `SuppliedPairs::new`) and hands them to
  `ExecutionPlan::supply_relation` before the run; `axioval check` does
  this for each `--relations <id>=<file>` (see [the CLI](./cli.md)). Every
  pair's evidence cites the SHA-256 of the file it was read from
  (`axioval:derived.relation;id=<id>:pairs;sha256=<digest>#row=<n>:…`), so
  a run is reproducible. Supplying pairs to a relation no ruleset
  declares, to one that states its own pairs, twice, or rows that are not
  non-blank text `from` and `to` cells is refused
  (`EngineError::InvalidRelation`). A supplied relation given no pairs is
  never an empty relation: every object's partners are undecided, so
  every rule walking it is not evaluated with the reason. Supplied pairs
  naming unknown objects behave exactly as listed ones (below).
- `property`: equal values. A from-object relates to every to-object whose
  `to` property states the value of its `from` property, read as a grouping
  key is (text as stated, an integer, a boolean or a number), across
  sources. An object without a value relates to none.

Nothing undecided is guessed. A from-object whose selection or key cannot
be read could relate to any to-object: its own partners and every
to-object's from-objects are then undecided (and the other way round), so
the rules walking them are not evaluated. A listed pair naming an object
the model does not hold, an identity several objects carry, or an object
the end's selector does not select leaves the other end's partners
undecided (every answer, when neither end names a single object); it is
never dropped. `axioval_engine::unknown_relation_objects` lists every end
of a listed pair naming no single object, and `axioval check` reports each
as an integrity issue `relation-object-unknown`.

The runtime derives the relations after the groupings and before any rule
runs; their selectors may read classifications and groups. Compilation
refuses (`EngineError::InvalidRelation`) a relation declared under another
key than its id, an id that is blank or holds `:`, `;`, `|`, `/` or
whitespace, selectors reading a rule's outcome or walking a declared
relation, undeclared property concepts, pairs that are not a table of
non-blank text `from` and `to` cells, supplied `columns` other than the
text columns `from` and `to` with distinct headers, a blank `scheme`, a
relation two
rulesets compiled together declare differently, and any relation when the
host registered no outcome refiner. The listing of every edge
(`RelationshipSelectionService::edges`) is refused for declared relations,
as for every derived relationship.

## Distribution networks

Drainage, ventilation and supply rules apply along a connected network: the
fixture units upstream of a pipe, whether every outlet reaches a collector,
the length of a duct run. A source states such a network through ports: each
belongs to one element, states the direction flow takes through it
(`source`, flow leaves the element; `sink`, flow enters it;
`source-and-sink`; or a direction it does not define), and is connected to
another element's port. A source adapter lists them through
`DistributionNetworkServiceHandle` as an `axioval_ir::DistributionNetwork`
per source (see [Services](./services.md)); the IFC adapter reads them from
`IfcDistributionPort`s (see [the IFC adapter](./adapters.md#distribution-networks)).

The engine joins them into a graph of elements, `FlowGraph`: two elements
whose ports are connected are neighbours, through the element realizing the
connection where the source names one (a fitting), and flow runs from the
element whose port is a `source` to the one whose port is a `sink`. The
relationship `axioval:derived.flow` walks it:

- `forward` from an element reaches the elements its flow passes to
  (downstream), `backward` those whose flow reaches it (upstream), and
  `either` every element connected to it, whatever the direction;
- a `+` step (or `follow_chain`) follows the chain, so
  `axioval:derived.flow:backward+` is everything upstream and
  `axioval:derived.flow:either+` the connected network the element belongs
  to.

It is usable wherever a relationship is: an aggregate's `path` (the
fixture units upstream of each pipe are a `sum` over
`axioval:derived.flow:backward+` of the terminals' `FixtureUnits`), a
`related` selector, takeoff columns. The path between two members is a
composition: the elements downstream of one that themselves reach the other
downstream (`where` a `related` selector whose `path` is
`axioval:derived.flow+` and whose `selector` selects the other).
Which system an element belongs to is a stated relationship of its own
(`axioval:relationship.group`, `IfcRelServicesBuildings`), read beside it.

```json
{"kind": "aggregate", "function": "sum", "label": "upstream fixture units",
 "over": {"kind": "path", "path": ["axioval:derived.flow:backward+"]},
 "where": {"kind": "entityType", "objectType": "ex:sanitary-terminal",
           "includeSubtypes": true},
 "value": {"kind": "property", "propertySet": "ex:drainage",
           "property": "ex:fixture-units"}}
```

Nothing is guessed about a direction:

- A connection whose ports state no single direction (a port stating none,
  one passing flow either way or not defining it, or two ports facing the
  same way) is undecided. A `forward` or `backward` read that reaches an
  element holding such a connection is not evaluated, naming the ports and
  what they state: the connection could carry flow either way.
- Flow running in a cycle (each element of the cycle reached from the next
  in flow direction) leaves every directed read reaching the cycle not
  evaluated, naming its elements.
- A port connected to a port that belongs to no element, or to several,
  leaves every read through its element not evaluated, `either` included:
  where the connection leads is unknown.

An `either` read needs no direction and is answered across undecided
connections and cycles. A port connected to nothing is an open end: the
source states that nothing is connected there, so nothing is reached
through it, and every answer reaching its element cites it
(`axioval:derived.flow:open-end:<port>`). A fixture whose outlet is open
reaches no collector: a finding, not an undecided read. An element without
ports belongs to no network and reaches nothing.

Every answer cites the network's completeness proof (for IFC
`network-scan:ports=<n>:…`), each connection it passed and its ports. Without a
network service every read of `axioval:derived.flow` is not evaluated, never
an empty network; a network the source cannot read exactly (a connection
naming an absent port, a direction outside the four) is refused as a whole.
The flow takes no parameters; `axioval:derived.flow;…` is an invalid
request. Its edges are not listed, as for every derived relationship.

### Fall in flow direction

`fall_in_flow` is how far a run falls in flow direction per metre of plan
length, a plain ratio (`0.01` is 1 %): the elevation of the placement of
the port flow enters it by (its one `sink` port) above that of the port
flow leaves it by (its one `source` port), divided by the plan distance
between them. It is positive where the run falls in flow direction and
negative where it is laid against the flow, so a minimum fall is
`fall_in_flow ≥ 0.005` and a counter-fall fails it. The placements are the
ports' own (`ObjectFrameService`), stated exactly or refused, and the value
is exact, widened only by the arithmetic's rounding.

The direction is the network's, never a guess: an element that states
other than one inlet and one outlet (a port passing flow either way or
stating none, a junction of several inlets), that holds a connection of
undecided direction or lies on a cycle of flow is not evaluated, naming
the ports; so is a run whose inlet lies plumb above or below its outlet,
which has no fall, and every element when no network service is
registered. The least fall along a path is an aggregate's `min` over the
path:

```json
{"kind": "aggregate", "function": "min", "label": "least fall",
 "over": {"kind": "path", "path": ["axioval:derived.flow:forward+"]},
 "where": {"kind": "entityType", "objectType": "ex:pipe-segment",
           "includeSubtypes": true},
 "value": {"kind": "property", "propertySet": "axioval:measured",
           "property": "fall_in_flow"}}
```

read on a fixture, the least fall of every pipe downstream of it. A pipe
whose fall is not evaluated leaves the least fall not evaluated with its
reason.

### Along one route

An aggregate over `axioval:derived.flow:forward+` adds every branch together.
Some rules ask about one route: the water between the heater and the farthest
tap, the longest run from a fixture to the stack, the fittings between a fan and
an outlet. `network_volume`, `network_length` and `network_sum` (a plain number)
are the greatest sum of `value` along one route from the element measured to an
element `to` names, `network_count` the greatest number of elements passed.

- `direction` is `downstream` unless `upstream` or `either` is stated, and
  `measure=least` asks for the least sum instead.
- `elements` says which elements on the way count, such as the pipes; the others
  add nothing. Neither the element measured nor the end counts.
- A route passes no element twice. It may pass one end on its way to another.
- Where no end is reached the value is `null`, not zero.

At most three litres between a heater and any tap, each pipe's content computed
from its bore and length as a value of the ruleset:

```json
{"values": {"water": {
   "name": {"default": "Water content", "translations": {}},
   "expression": {"kind": "multiply",
     "left": {"kind": "literal", "value": {"type": "number", "value": 0.7853981633974483}},
     "right": {"kind": "multiply",
       "left": {"kind": "power",
                "base": {"kind": "property", "propertySet": "ex:pipe", "property": "ex:bore"},
                "exponent": {"kind": "literal", "value": {"type": "integer", "value": 2}}},
       "right": {"kind": "property", "propertySet": "ex:pipe", "property": "ex:length"}}}}}}
```

```json
{"kind": "compare", "operator": "lessThanOrEquals",
 "left": {"kind": "property", "propertySet": "axioval:measured",
          "property": "network_volume;to=IfcSanitaryTerminal;elements=IfcPipeSegment;value=axioval:value/water"},
 "right": {"kind": "literal", "value": {"type": "quantity", "value": 3, "unit": "l"}}}
```

Nothing is guessed:

- A connection of undecided direction, or one on a cycle of flow, may be on a
  route or not. The value is then an interval holding both, and not evaluated
  where that leaves open whether any end is reached. `either` needs no
  direction.
- An element that may lie on a route and whose value is missing or cannot be
  read leaves the sum not evaluated, naming the element. One off every route
  changes nothing.
- A network of trees and of rings joined at single elements is measured whatever
  its size. In a mesh, the greatest sum has to try every route: past
  `ROUTE_BOUND` (200 000) steps it is not evaluated and names the loops. The
  least sum of values that are not negative has no such bound.

The list `network_routes`, with the same parameters, has one member per end that
may be reached: `end`, the `elements` between, the `route` in words, and the sum
as `count`, `sum`, `length` or `volume`. An `argmax` over it relates the farthest
end and the elements on the way, so a viewer shows the route:

```json
{"kind": "argmax",
 "over": {"kind": "measured",
          "name": "network_routes;to=IfcSanitaryTerminal;elements=IfcPipeSegment;value=ex:pipe/ex:length"},
 "by": {"kind": "property", "propertySet": "axioval:member", "property": "length"},
 "value": {"kind": "property", "propertySet": "axioval:member", "property": "length"}}
```

## Measured values

The set `axioval:measured` (`axioval_ir::MEASURED_SET`) holds values the
host's geometry services measure, by the engine's own names (matched
ignoring ASCII case):

| Name | Value | Service |
|---|---|---|
| `extent_x`, `extent_y` | the body's extent along the world x or y axis, a length | `VerticalExtentService::measure_directional_extent` |
| `extent_z` | its height, a length | `VerticalExtentService` |
| `bottom`, `top` | the elevation of its lowest and highest point, a length | `VerticalExtentService` |
| `area` | its footprint area, overlaps counted once | `PlanAreaService::measure_footprint` |
| `volume` | its enclosed volume, of the union of its closed items or parts | `ProximityService::measure_body_volume` |
| `volume_between[;from=<m>][;to=<m>]` | how much of its volume lies between two heights of the model | built in, over the body |
| `view_angle;windows=<windows>[;at=<objects>][;height=<m>][;inset=<m>]` | of a space: the horizontal angle its windows open to an eye, at the place where it is the least ([Views through windows](#views-through-windows)) | built in, over the bodies |
| `sky_share;windows=<windows>[;obstacles=<objects>][;height=<m>]` | of a space: the share of its floor from which some sky is seen through its windows | built in, over the bodies |
| `volume_below_ground;terrain=original\|finished`, `volume_above_ground;terrain=…` | how much of its volume lies below the supplied terrain and above it ([Volumes above and below a height or the ground](#volumes-above-and-below-a-height-or-the-ground)) | `TerrainService::measure_volume` |
| `earthwork_volume;side=cut\|fill` | what is dug or filled between the original and the finished terrain over the object's footprint | `TerrainServiceHandle::measure_earthworks` |
| `x`, `y`, `z` | the world coordinates of its placement origin, a length, always exact | `ObjectFrameService` |
| `bottom_above_level;path=<steps>` | its bottom above the one level the path reaches | `RelationshipSelectionService`, `ObjectFrameService`, `VerticalExtentService` |
| `boundary_area;kind=<kind>[;plane=<m>]` | a space's summed boundary area against elements of one kind | `BoundaryCoverageService`, `TypeHierarchyService` |
| `level_height` | a storey's height to the next storey, a length | the source's property resolver |
| `slope[;face=top\|bottom\|facing;direction=<x,y,z>;tolerance=<degrees>]` | a face's steepest gradient, an angle | `VerticalExtentService::measure_face_normals`, `measure_face_pieces` for `facing` |
| `slope_along;direction=x\|y\|own_x\|own_y[;face=…]` | a face's signed gradient in a plan direction, an angle | `VerticalExtentService::measure_face_normals`, `ObjectFrameService` for own axes |
| `cross_fall;axis=x\|y\|own_x\|own_y[;face=…]` | a face's unsigned gradient across a plan axis, an angle | as `slope` |
| `gradient_direction[;face=…]` | the plan bearing of a face's steepest descent, an angle | as `slope` |
| `inclination;axis=own_x\|own_y\|own_z` | the tilt of one of the placement's axes, an angle | `ObjectFrameService` |
| `extent;axis=own_x\|own_y\|own_z\|x\|y\|z` or `extent;direction=<x,y,z>` | the body's extent along an axis or direction, a length | `VerticalExtentService::measure_directional_extent`, `ObjectFrameService` for own axes |
| `length[;axis=own_x\|own_y\|own_z\|along\|across]` | a member's extent along its own sweep axis (`own_x` by default) or along or across its footprint, a length | as `extent`, `PlanSpanService::measure_rectangle` for `along` and `across` |
| `thickness;direction=across\|along\|own_x\|own_y\|own_z\|x\|y\|z` or `thickness;face=top\|bottom` | every local thickness along an axis or square to a planar face, a length; across a straight wall that between its two long faces, a mitred end left out | `VerticalExtentService::measure_thickness`, `PlanSpanService::measure_rectangle` for `across` and `along` |
| `perimeter` | the length of the footprint's boundary, holes included | `PlanAreaService::measure_footprint_perimeter` |
| `farthest_distance;from=<objects>[;blockers=<objects>]` | how far the farthest place of the footprint lies from the nearest of others, straight or round what is in the way | `PlanSpanService::measure_farthest_place` |
| `centroid;axis=<x\|y\|z>[;of=footprint\|body]` | a coordinate of the centre of the footprint or of the enclosed volume | `PlanSpanService::measure_centre`, `ProximityService::measure_body_centre` |
| `centre_distance;to=<objects>[;mode=nearest\|farthest]` | the plan distance between the footprints' centres | `PlanSpanService::measure_span` |
| `headroom;obstacles=<objects>` | the least vertical clearance above a walking surface | `WalkingSurfaceService::measure_headroom` |
| `clearance_below;spaces=<objects>` | the least clearance below a flight or ramp over the floors beneath | `WalkingSurfaceService::measure_clearance_below` |
| `clear_width;obstacles=<objects>;band_to=<m>[;band_from=<m>][;along=flight\|runs]` | the narrowest clear width along a flight or a ramp's runs | `WalkingSurfaceService::measure_clear_width` |
| `clear_height` | a space's clear height | `SpaceService::measure_clear_height` |
| `floor_area_by_height[;from=<m>][;to=<m>]` | the plan area of a space's floor with a clear height from `from` up to, but not at, `to` | `SpaceService::measure_floor_area_by_height` |
| `distance;to=<objects>[;mode=nearest\|farthest][;projection=…][;direction=…][;subject_surface=…;counterpart_surface=…][;within=<m>]` | the nearest or farthest counterpart's distance, as `distance` measures it | built in, over `ProximityService` |
| `stated_length;property=<set/name>` | the length the object states under a property; `null` where it is absent, null or blank, not evaluated where it is no length (a bare number states no unit) | built in, over the object's properties |
| `distance_to_feature;feature=<class>;roofs=<objects>\|@<selector>[;projection=space\|plan][;tolerance=<degrees>]` | the least distance to the nearest roof feature line of the class on the roofs ([Roof feature lines](#roof-feature-lines)) | built in, over `ProximityService::measure_line_distance` and `VerticalExtentService::measure_face_edges` |
| `count_within;to=<objects>;radius=<m>[;from=<m>][;projection=…][;direction=…]` | how many counterparts lie within a radius, a plain number | built in, over `ProximityService` |
| `sum_within`, `min_within`, `max_within`, `mean_within` `;to=<objects>;value=<property>;radius=<m>[;from=<m>][;projection=…][;direction=…]` | the sum, least, greatest or mean of a plain number the counterparts within a radius state | built in, over `ProximityService` and the counterparts' properties |
| the same `;to=<objects>;value=<property>;radius=<m>[;from=<m>];measure=walking;walking_radius=<m>;walking_height=<m>;walking_step=<m>[;walking_slope=…]` | the same over the counterparts within a walk of `radius` | built in, over `ProximityService` (plan), `PlanSpanService`, `VerticalExtentService` and `MetricRoutingService::route` |
| the same `;to=<objects>;value=<property>;group=<grouping>` | the same over the counterparts sharing the object's derived group, or the members of the group it is | built in, over the run's [derived groups](#derived-groups) |
| `count_within`, `sum_within`, `min_within`, `max_within`, `mean_within` `;to=<objects>[;value=<property>];zone=<id>` | the count, sum, least, greatest or mean over the counterparts lying in a [context zone](./context-zones.md) | built in, over `PlanAreaService::measure_zone_area`, `ObjectFrameService` for a counterpart without a footprint of any area, `CoordinateSystemService` for a zone stated in a map system |
| `duplicate_count`, `boundary_gap[;at_least=<m>][;measure=total\|longest][;elements=<objects>]`, `intersection_count[;tolerance=<m>][;elements=<objects>]`, `cap_coverage;cap=top\|bottom[;elements=<objects>]`, `support_count[;of=slabs\|roofs]` | a space's `space-validation` aspects | `SpaceService` |
| `largest_unallocated_region`, `unallocated_share` | a storey's floor no space covers | `SpaceService::measure_unallocated_regions` |
| `facade_area`, `face_area` | the facade area, or the largest plane face's area | `FacadeAreaService` |
| `plan_overlap;with=<objects>[;measure=largest\|total]`, `uncovered_area;by=<objects>[;growth=<m>]` | the footprint's overlap with, or the area left uncovered by, objects of kinds | `PlanAreaService` |
| `contact_area`, `contact_share` `[;with=<objects>][;side=below\|above][;gap=…;intersection=…;polygon=…]` | the plan area of the object's upper or lower side lying within `gap` of the facing sides of the objects named, and reaching at most `intersection` into them (kinds or `@` a selector parameter; every other object without `with`), or its share of the object's footprint; objects the selector cannot decide may add contact, up to the whole face | built in, over `ContactService` |
| `effect_covered_area`, `effect_covered_share` `;sources=<objects>[;blockers=<objects>][;reach=grown\|travel\|visible][;range=<m>]` | the part of the footprint the sources' effect areas cover, or its share | `PlanAreaService::measure_coverage` |
| `boundary_covered_share`, `boundary_uncovered_area`, `boundary_overlap_area` `[;plane=<m>]` | a space's declared boundaries over its body's surface | `BoundaryCoverageService` |
| `boundary_off_surface_count[;plane=<m>]` | how many of a space's declared boundaries lie on no face of its body, a plain number | `BoundaryCoverageService` |
| `counterpart_uncovered_share;by=<objects>[;measure=plan\|height\|elevation\|plan_and_height][;horizontal=<m>][;vertical=<m>][;axis_tolerance=<degrees>][;frame=<objects>][;infill_above=<share>]` | the share of the footprint, height or elevation outside every counterpart, as `counterpart-coverage` measures it (kinds, or `@` a selector parameter, whose undecided objects may cover) | built in, over `PlanAreaService`, `ProximityService`, `VerticalExtentService`, `PlanSpanService` |
| `counterpart_uncovered`, `counterpart_whole` (the same arguments) | the part left uncovered and the whole it is a share of: an area in plan and in the elevation, a height for `height` | the same |
| the same five with `;shared_with=<objects>[;meeting=plan\|face][;gap=<m>][;between=true\|false]` | the same of the region the object shares with those objects, not of the object: where the footprints overlap, or where parallel faces look at each other from within `gap`; with `between`, only what lies between the two covers | built in, over `PlanAreaService`, `ProximityService` |
| `counterpart_covering` (the same arguments) | how many counterparts cover part of the element, from those surely covering to every one that may, those that cannot be read included | the same |
| `effective_reaching`, `effective_area`, `effective_covered`, `effective_share`, `effective_capacity`, `effective_unread` `;sources=<objects>[;blockers=<objects>][;mode=grown\|touching\|travel\|visible\|disc];range=<m>\|range_property=<set/name>[;field_angle=<degrees>\|field_angle_property=<set/name>;field_axis=own_x\|…\|minus_z][;field_turn_property=<set/name>][;least_range=<m>][;touch_tolerance=<m>][;area_property=<set/name>][;access_path=<steps>;door_selector=…;opening_selector=…;space_selector=…][;capacity_property=<set/name>;capacity_multiplier=<n>\|capacity_multiplier_property=<set/name>]` | as `effective-coverage` measures an element: how many sources reach it (stated absent where it states no area under `area_property`), the area the cover is a share of, the part covered and its share (citing the sources surely contributing, noting why it may be covered more), the summed capacity over the contributions read and how many cannot be read | built in, over `PlanAreaService::measure_coverage`, `ProximityService` and, for `disc`, `ObjectFrameService` |
| `distance_items` (every `distance` parameter under its own name, `selection`) | what `distance` judges of a subject: one item | `missing` (true, and nothing else judged, for a subject measured by a disc stating no radius), `missing_words`; `apart_checked`, `apart` (undecided for why it is open, the item's `reason` stating why where not incomplete evidence), `apart_words`, `apart_related`; `reach_checked`, `reach`, `reach_words`, `reach_related`, `none_within`; `count_checked`, `count`, `count_words`, `count_related` |
| `distance_open` (the same arguments; of the project) | each object `distance`'s selections and broad phase leave open beyond its subjects | `object`; `open` (undecided for why), `reason` |
| `effective_missing` (members, the same arguments) | each surely contributing source stating no capacity or multiplier: its `source`, the `property` and `missing` | the same |
| `effective_ranges` (members of the project; `sources`, `range_property`) | each source surely picked whose range is not stated, or cannot be read as a length: its `source`, `missing` (undecided for why it cannot be read) and `reason` | built in, over the sources' properties |
| `counterpart_infill` (the same arguments) | in the elevation, whether the frame's infill covers: 1, 0, or between where undecided; it cites the frame's members | the same |
| `opening_area;path=<steps>[;length_axis=…;height_axis=…][;minimum=<m²>][;openings=<objects>\|@selector]` | the summed section areas of a host's openings on its middle plane (among `openings`, every object where unstated; one reached that they cannot decide leaves it not evaluated), citing every opening reached | built in, over the body facts |
| `opening_section_area;host_path=<steps>[;length_axis=…;height_axis=…]` | one opening's section area on its host's middle plane | built in, over the body facts |
| `opening_count;path=<steps>[;length_axis=…;height_axis=…][;minimum=<m²>][;openings=…]`, `middle_face_area[;length_axis=…;height_axis=…]` | how many openings take area from a host's middle plane (citing them), and that face's area, as `empty-host` compares them; both opening values place a host's openings once per run. A host made of several extrusions, its parts' where it has no body of its own, is read as one plate, as [`opening-area`](./capabilities.md) says | built in, over the body facts |
| `door_clear_width[;stated=<set/name>][;from_leaves=passage\|widest-leaf][;overall=<set/name>;deduction=<m>]`, `door_clear_height[;stated=…][;overall=…][;lining=…][;threshold=…]` | a door's clear width or height, as `keyed-limit` reads it | built in, over the door's properties and leaves |
| `sill_height;floor_path=<steps>[;measure=greatest\|least]`, `threshold_step;floor_path=<steps>[;threshold=<set/name>][;ramps=<objects>;ramp_reach=<m>][;measure=…]` | above the floors a path reaches | built in, over `VerticalExtentService` (and `ProximityService` for ramps) |
| `leaf_count`, `leaf_width[;measure=widest\|narrowest\|total]`, `swing_area`, `swings_into;path=<steps>` | a door's or window's leaves and swing | built in, over `ObjectFrameService::leaves` and `FreeSpaceService` |
| `hinged_leaves` | how many hinged leaves a door or window has; refused for an object with none, so a template guards a check of its swing with it | built in, over `ObjectFrameService::leaves` |
| `profile_dimension;name=<column>`, `profile_slope;name=<column>` | a dimension or slope of the member's swept profile, by `allowed-profile`'s column names | built in, over the body set |
| `section_area`, `section_modulus[;axis=strong\|weak]` | the profile's section area and elastic section modulus, where its family defines them | built in, over the body set |
| `angle_to;path=<steps>[;between=axis\|face_normal]` | the angle to the objects a path reaches, an angle | `PlanSpanService::measure_rectangle` or `VerticalExtentService::measure_face_normals`, `RelationshipSelectionService` |
| `skew;path=<steps>` | how far the long axis is from square to the reached objects', an angle | `PlanSpanService::measure_rectangle`, `RelationshipSelectionService` |
| `bearing;axis=own_x\|own_y\|long[;reference=project_north\|true_north]` | an axis's plan bearing clockwise from north, an angle | `ObjectFrameService` or `PlanSpanService`, `CoordinateSystemService` for true north |
| `azimuth[;reference=true_north\|project_north]`, `tilt` | the compass direction the object's outward faces look, clockwise from true north (by default) or the plan's y axis, and their angle from straight up, each an angle (see [Orientation and obstruction](#orientation-and-obstruction)) | built in, over `FacadeAreaService::measure_facade_faces`, `CoordinateSystemService` for true north |
| `envelope_area;elements=<objects>[;toward=north\|east\|south\|west][;reference=…]`, `envelope_volume;elements=<objects>`, `compactness;elements=<objects>` | of the project: the summed area of the elements' faces looking outside, or of those looking towards one compass direction; the volume they enclose together; and their ratio A/V, per metre (see [The envelope as a whole](#the-envelope-as-a-whole)) | built in, over `FacadeAreaService::measure_facade_faces` and `measure_enclosed_volume`, `CoordinateSystemService` for true north |
| `zone_inside_area`, `zone_outside_area`, `zone_distance`, `zone_area`, each `;zone=<id>` or `;stands_in=<kind>` | the object's footprint inside and outside a [context zone](./context-zones.md) supplied beside the model (named by id, or [the zone of a kind it stands in](./context-zones.md#the-zone-an-object-stands-in)), its least plan distance to the zone's line or boundary, and the zone's own area, each under every boundary the zone's accuracy allows | built in, over `PlanAreaService::measure_zone_area` and `ProximityService::measure_line_distance`, `CoordinateSystemService` for a zone stated in a map system |
| `zone_value`, `zone_length`, `zone_angle`, each `;zone=<id>` or `;stands_in=<kind>` and `;value=<key>` | a plain number, length or angle the [context zone](./context-zones.md#stated-values) states, such as a use area's greatest coverage ratio (`coverage_ratio_max`) or eaves height (`eaves_height_max`): as stated, `null` where the zone states none | built in, over the supplied zones; `PlanAreaService::measure_zone_area` to find the zone of a kind an object stands in |
| `zone_footprint_area;zone=<id>;elements=<objects>`, `zone_floor_area;zone=<id>;elements=<objects>` | of the project: the union of the elements' footprints inside the zone (GRZ over `zone_area`), and the sum of each element's (GFZ) | built in, over `PlanAreaService::measure_zone_area` |
| `setback_depth;terrain=<ground>;factor=<n>[;minimum=<m>][;roof=<kinds>;roof_share=<n>]`, `setback_area;…`, `setback_outside_area;…;zone=<id>`, `setback_overlap_area;…;others=<objects>` | a wall's [setback](./setbacks.md): its depth, `factor` × the wall's height above the terrain (with a share of a roof's rise), at least `minimum`; the area its footprint sweeps out along its outward directions by that depth; the part outside a context zone; and the part other walls' setbacks overlap | built in, over `above_terrain` and `top`, `FacadeAreaService::measure_facade_faces` and `PlanAreaService::measure_setback` (and `measure_plan_overlap` for roofs) |
| `obstruction_angle;obstacles=<objects>[;sector=<degrees>]` | how high the obstacles rise above the horizon in front of the object's outward faces, an angle | built in, over `FacadeAreaService::measure_facade_faces` and `SightService::measure_sky_obstruction` |
| `rectangle_side;side=width\|length` | the shorter or longer side of the footprint's least-area rectangle, a length | `PlanSpanService::measure_rectangle` |
| `obstruction_count;obstacles=<objects>;reach=<m>;at=ends\|sides\|within[;side_zone=<m>]` | how many ends or sides of that rectangle obstacles obstruct, or how many stand within it, a plain number | built in, over `PlanSpanService`, `ProximityService`, `VerticalExtentService` |
| `band_uncovered_area;members=<objects>;member_path=<steps>;angle_tolerance=<degrees>;maximum=<m>;footprints=<objects>;footprint_path=<steps>` | the largest area of a reached footprint outside every band between parallel members at most `maximum` apart | built in, over `PlanSpanService`, `ProximityService`, `VerticalExtentService`, `PlanAreaService::measure_outside_bands` |
| `plan_area[;measure=footprint\|facade]` | the object's own area as `plan-area` measures it, an empty footprint refused | built in, over `PlanAreaService` or `FacadeAreaService` |
| `contact_gap[;with=<objects>][;side=…;gap=…;intersection=…;polygon=…]` | the distance to the nearest object named the contact service reports, none where it reports none; refused while the selection leaves an object undecided | built in, over `ContactService` |
| `cover;host_path=<steps>[;faces=top,side,bottom]` | the least distance from an embedded object, over its whole body, to the chosen faces of the one host the path reaches; none where it reaches none | built in, over `ProximityService::measure_face_distance` and `RelationshipSelectionService` |
| `luminance[;colour=darkest\|lightest]` | how light the colours are the model shows the object in, from 0 for black to 1 for white, a plain number | built in, over the presentation set |
| `height_above_surface;surface=<objects>[;edge=top\|bottom]` | the least vertical distance from the object's top (or bottom) faces down to the nearest selected surface beneath them, over the whole edge | built in, over `ProximityService::measure_height_above` |
| `undrained_area;outlets=<objects>[;minimum_fall=<ratio>]`, `drainage_path;outlets=<objects>[;minimum_fall=<ratio>]` | the plan area of the object's top whose water reaches none of the outlets, zero where it drains; and the longest path water runs to one, `null` where none drains (see [Drainage to outlets](#drainage-to-outlets)) | built in, over `ProximityService::measure_drainage` |
| `above_terrain;terrain=original\|finished;of=point\|bottom\|top\|level[;reference=mean\|beneath][;path=<steps>][;outline=<kinds>][;outline_path=<steps>]` | the height of the object's placement origin, lowest or highest point, or level above the mean terrain along its outline, or above the terrain beneath the point (see [Heights above the terrain](#heights-above-the-terrain)) | built in, over `TerrainService`, `PlanAreaService::measure_footprint_outline`, `ObjectFrameService`, `VerticalExtentService`, `CoordinateSystemService` for a map terrain |
| `elevation_above_datum;of=point\|bottom\|top\|level[;path=<steps>][;datum=<height system>]` | the elevation of the object's placement origin, lowest or highest point or level above the vertical datum of its source's map conversion ([Heights above the terrain](#heights-above-the-terrain)); `null` without a conversion | the coordinate system and the vertical extents |
| `mean_terrain_height;terrain=original\|finished[;outline=<kinds>][;outline_path=<steps>]` | the mean terrain elevation along the outline of the object's footprint, or of the outline's objects united | the same |
| `scan_deviation;direction=<axis>;side=front\|back\|both\|seen;reach=<m>;spacing=<m>[;coverage=<share>]`, `scan_coverage;direction=…;side=…;reach=…;spacing=…` | how far a side of the object lies, at most, from the surface a point cloud samples; and the share of the side sampled (see [Point clouds beside a model](./point-clouds.md)) | built in, over `PointCloudService`, `ProximityService::body_surface`, `ObjectFrameService` or `PlanSpanService` for the axis |
| `scan_flatness;direction=…;side=…;reach=…;spacing=…;edge=<m>[;coverage=<share>]`, `scan_lean;direction=…;side=…;reach=…;spacing=…[;coverage=<share>]` | the greatest gap between what was scanned on the side and a straight edge laid on it, and how far it leans over the side's height, whatever the model says ([Point clouds](./point-clouds.md#scan_flatness-and-scan_lean)) | `PointCloudService::measure_scanned_shape` |
| `scan_distance;reach=<m>[;surroundings_spacing=<m>]` | the least distance between the object's body and anything scanned | built in, over `PointCloudService` and `ProximityService::body_surface` |
| `level_rise;levels=<kinds>;order=<set/name>[;anchor=<steps>][;path=<steps>][;lowest=…][;highest=…][;contents=<steps>;content_kinds=<kinds>]`, `prevailing_rise;…[;tolerance=<m>]` | a level's rise to the next one up, and the prevailing rise among its anchor's levels, as `level-spacing` measures them | built in, over the order property and `VerticalExtentService` |
| `prevailing_elevation;side=bottom\|top;spaces=<steps>[;kinds=<objects>][;tolerance=<m>]` | the prevailing bottom or top elevation among the spaces of the space's level | built in, over `VerticalExtentService` |
| `levels_above`, `levels_below` `;levels=<kinds>;path=<steps>` | how many storeys of the source lie above or below the object's one storey by their `Elevation` attribute | built in, over the property and relationship services |
| `storey_end;end=top\|bottom;storeys=<objects>[;relationship=…;direction=…\|path=<steps>][;follow_chain=…][;skip_absent_relationship_ends=…]` | 1 where the object's one storey is the highest or lowest of its source by the storeys' `Elevation` attribute, 0 where not, as `slab-contact` leaves it out | built in, over the property and relationship services |
| `undecided_count[;objects=<objects>]` | how many objects other than this one a selection cannot decide; none without `objects` | built in, over the rule's selection |
| `stack_distance;measure=top_to_top\|bottom_to_bottom\|top_to_bottom;slabs=<objects>;ratio=<share>` | the distance to the next slab up in the slab's stack, none where none stacks above | built in, over `VerticalExtentService`, `PlanAreaService` |
| `stack_prevailing;measure=…;slabs=<objects>;ratio=<share>[;tolerance=<m>]` | the distance the consecutive slabs of the slab's stack prevailingly share within the tolerance, none where it has none above, its stack fewer than two pairs or none prevails | built in, over `VerticalExtentService`, `PlanAreaService` |
| `shelf_length`, `shelf_clear_height` `;depth=…;horizontal=…;vertical=…;bottom=…;top=…;clearance=…;access=<steps>[;doors=<objects>][;openings=<objects>][;spaces=<objects>]` | a space's running metres of shelving and its clear height, as `shelf-capacity` measures them | built in, over `LinearQuantityService` |
| `body_extent;axis=right\|forward\|up` | the body's depth along one of its own placement axes, as `body-extent` measures it | built in, over `ObjectFrameService`, `VerticalExtentService` |
| `body_position;axis=right\|forward\|up;end=low\|high` | where the body begins or ends along one of its own placement axes, from the origin of the coordinates along it | built in, over `ObjectFrameService`, `VerticalExtentService` |
| `triangle_count` | how many triangles the host's mesh of the body holds | built in, over `TriangleCountService` |
| `grid_distance[;to=axis\|crossing][;grid=<name>][;of=centre\|placement]` | how far the object lies in plan from the nearest axis or crossing of the structural grids of its source (see [Structural grids](#structural-grids)) | built in, over `StructuralGridService` and `PlanSpanService` or `ObjectFrameService` |
| `network_volume;to=<objects>;value=<set/name>[;direction=downstream\|upstream\|either][;measure=greatest\|least][;elements=<objects>]`, `network_length`, `network_sum`, and `network_count` without `value` | the greatest or least sum along one route through the distribution network (see [Along one route](#along-one-route)) | built in, over `FlowGraphs` and property resolution |
| `fall_in_flow` | how far a run falls in flow direction per metre of plan length, from its inlet port to its outlet port (see [Distribution networks](#distribution-networks)) | built in, over `FlowGraphs` and `ObjectFrameService` |
| `coordinate_shift;of=world\|site\|map`, `coordinate_turn;of=world\|site\|north\|map`, `map_scale_change`, `map_target_change`, `map_conversion[;of=own\|reference]` `[;reference=<discipline>]` | of a source: how its coordinate system departs from the reference source's | built in, over `CoordinateSystemService` |
| `coordinate_reference[;reference=<discipline>]` | of the project: how many sources are compared with the reference source, which it cites | built in, over `SourceDisciplines` |
| `envelope_size;derivation=all-spaces\|gross-area-groups[;bounding=<objects>][;groups=<objects>;group_path=<steps>]` | of the project: how many objects the derivation places on the building envelope, up to those it leaves open | built in, over `EnvelopeMembershipService` |
| `on_envelope`, `declared_external`, `bounds_envelope` `;derivation=…[;bounding=…][;groups=…;group_path=…]` | whether the derivation places the object on the envelope, whether the model declares it external, whether the envelope is derived around it | built in, over `EnvelopeMembershipService` |
| `external_declarations;derivations=<derivations>[;bounding=…][;groups=…;group_path=…];objects=<objects>` | of a source: how many of its objects the model declares external in any derivation, up to those of unknown declaration | built in, over `EnvelopeMembershipService` |
| `any_external;host_selector=<objects>;external_property=<set/name>`, `host_walls`, `undeclared_hosts`, `possible_hosts` (the same arguments) | of a source, as `opening-spaces` reads it: whether any of its walls declares itself external (1, 0, or between where a wall declaring nothing or an object that may be a wall could; read in identity order up to the first that does); how many walls it holds; how many declare nothing usable where none declares itself external; how many more objects may be walls. `any_external` cites the walls where none does | built in, over the property resolution |
| `station`, `offset[;side=left\|right]`, `height_above_gradient` `;alignment=<kinds>[;path=<steps>]` | the reference point's station along an alignment, its signed plan offset from it and its height above the gradient line, each a length | `AlignmentService::measure_alignment_position`, `TypeHierarchyService`, `RelationshipSelectionService` for a path |
| `body_station;alignment=<kinds>[;path=<steps>];end=low\|high` | the least or the greatest station any point of the object's body stands at along an alignment, a length | `AlignmentService::measure_alignment_span`, `TypeHierarchyService`, `RelationshipSelectionService` for a path |
| `alignment_curvature`, `alignment_radius`, `alignment_gradient`, `alignment_cant`, `alignment_cant_ratio`, `alignment_vertical_curvature`, `alignment_vertical_radius` `;alignment=<kinds>[;path=<steps>]` | the alignment's plan curvature (per metre) and radius, gradient, cant, cant over the rail head distance, and the gradient line's curvature and radius in its vertical plane at the reference point's station | `AlignmentService::measure_alignment_parameter` |
| `max_along`, `min_along` `;of=gradient\|curvature\|cant\|cant_ratio\|vertical_curvature\|height[;from=<m>][;to=<m>][;step=<m>][;rate=true]` | of an alignment: the greatest or least value of `of` (with `rate=true` its rate of change per metre) from station `from` to `to`, the stations where it may be attained in the evidence | `AlignmentService::measure_alignment_profile` |
| `rate_along;of=…;station=<m>[;over=<m>]` | of an alignment: how fast `of` changes per metre at a station, or over `over` metres from it | `AlignmentService::measure_alignment_profile` |
| `station_section_area`, `station_section_thickness[;direction=lateral\|up]` `;alignment=<kinds>[;path=<steps>];station=<m>` | the area and the vertical or horizontal reach of the object's own body in the section normal to the alignment at a station | `AlignmentService::measure_section` |
| `envelope_intrusions;bodies=<objects>;envelope=<lateral:up,…>;from=<m>;to=<m>;step=<m>[;widening=@table][;cant=true]` | of an alignment: how many bodies of the kinds reach into a clearance envelope swept along it, a count from the sure to the possible intrusions | `AlignmentService::measure_envelope`, `TypeHierarchyService` |
| `available_sight_distance;station=<m>;eye_height=<m>;target_height=<m>[;eye_offset=<m>][;target_offset=<m>];range=<m>[;step=<m>][;over=<m>][;obstacles=<objects>]` | of an alignment: how far ahead, in plan distance up to `range`, a target stays in view from the eye at a station, past the gradient line and the bodies of the kinds, a length | `AlignmentService::measure_sight_distance`, `TypeHierarchyService` |

### Names with parameters

Several names take `;`-separated `key=value` parameters, part of the property
name so that every selector, property reference and table key can carry
them unchanged. Keys are matched ignoring ASCII case.

### Rule parameters and the anchor as arguments

A rule's expression may hand a measured value its own parameters instead
of literals: `@name` in a parameter's place names the reading rule's
parameter `name`, and `@anchor` the object the rule checks (the anchor
whose members an aggregate reads a value on, otherwise the object itself).
This is how a measurement receives what a selector picks, or is taken
between two objects:

```json
{"kind": "property", "propertySet": "axioval:measured",
 "property": "shelf_length;depth=@shelf_depth_metres;horizontal=0.3;vertical=0.35;bottom=0.1;top=2;clearance=0.9;access=@access_path;doors=@door_selector"}
```

Which parameters take a reference, and of which kind, is the registry's
(`MeasuredParameterKind::reference`, listed in the catalogue as each
parameter's `references`):

| Measured parameter | `@name` names a rule parameter that is |
| --- | --- |
| `length` | a `number` or `integer` of metres, or a `quantity` of length, at least the parameter's minimum |
| `path` | a `stringList` of steps |
| `paths` | a `stringList` of paths, each its steps separated by spaces; an empty list names none |
| `choices` | a `stringList` of its options, each once |
| `choice`, `text`, `sourceKind` | a `string` (a choice among its options) |
| `vector`, `polygon` | a `string`, read as it would be written there: `x,y,z`, or `lateral:up` vertices |
| `objects` | a `selector`; or `@anchor` |
| `property` | a `propertyReference` |
| `table` | a `table`, its rows as stated; a `table` parameter is written only as a reference |
| `number` | a `number` or `integer`, at least the parameter's minimum |
| `area` | a `number` or `integer` of square metres, or a `quantity` of area, at least the parameter's minimum |
| `truth` | a `boolean` |

Only an `objects` parameter takes `@anchor`. An `objects` parameter (the objects a value is
measured against) also still takes source kinds, `,`-separated, all of
them surely picked, written there or in a `string` parameter it names. The object measured is never counted among its own
counterparts.

What a selection leaves open leaves the value open, no further than it must:
`distance` and the values within a radius count such an object as one that may
be there, and a clear width, a headroom, an overlap, an uncovered area, the
intrusions into an envelope and the available sight distance lie between what
they are without it and with it. The other values and the member lists refuse
it.

**Binding.** The compiler type-checks every reference against the rule's
parameters (`EngineError::InvalidExpression` at the read: a parameter the
rule does not state, or of another kind); a selector and a derived value
name none. A member list names them as a measured value does
(`clearances;obstacles=@headroom_obstacles`), bound for each object before
it is measured. An expression rule declares the parameters its
measured values read as authored parameters of its definition, a
`selector` among them. When the rule runs, the reference is bound before
anything is measured (`MeasuredCall::bind`): a selector to the objects it
picks (`MeasuredSelection`: those surely picked and those it cannot
decide, each sorted by source-qualified identity, read once per rule
through the run's one selection), the anchor to itself, a length, path,
text, property reference, table, number or truth to the value stated. The provider receives the bound call, never the
selector, and decides what undecided objects leave (`shelf_length` leaves a
space open where an undecided door may reach it). A reference that cannot
be bound (a parameter of another kind or not realisable, a selection whose
objects cannot all be listed) leaves the value not evaluated for its
reason, an invalid declaration for the parameter's own fault, never a
default. A bound read is measured once per run for its object, its name as
written and its bound arguments (the run's `MeasuredMemo`), so two rules
naming the same selection share it; a template reads one naming no anchor
for a chunk of objects together, bound once per rule
(`MeasuredValues::read_bound_batch`).

**What it was measured against.** A provider may cite the objects a value
was measured against and the evidence that reached them
(`MeasuredProvider::measure_cited`, `Citation`); a value read with bound
arguments (`MeasuredValues::read_bound_batch`) carries them, so an
expression rule's finding relates them and a template's `related` names
them.

### The registry

Every measured name is declared once, in `axioval_ir::measured`
(`MEASURED_VALUES`, sorted by name). A descriptor states the name, its
typed parameters (`path`, `paths` (several paths, `,`-separated, each
its steps separated by spaces), a `sourceKind`, a `length` with a minimum, a
`choice`, `choices` (several options, `,`-separated, each once), a
`vector`, a `property`, a `text`, such as a discipline, or a
`polygon` of `lateral:up` vertices, `,`-separated, at least three and never
crossing or touching itself;
required or with a default), the dimension and SI unit of the value, the
services a run needs, its exactness (`stated` or `measured`), its subject
(`subject`: `source` or `project`, each object's where left out; see
[Subjects](#subjects)), what leaves it not evaluated, and an English and
German label and help text. Editors
and catalogues read the same descriptors; a new measured value is
registered there, never parsed anywhere else.

`axioval_ir::measured::parse` reads a name against the registry, and the
engine resolves only what it accepts. Compilation refuses a rule reading
an unknown name, an undeclared or repeated parameter, a missing required
one or a value of the wrong kind with `EngineError::InvalidMeasured`,
whose detail is the registry's message:

```text
rule `r` reads measured value `boundary_area;kind=wall;depth=1`:
`boundary_area` takes no parameter `depth`; it takes `kind`, `plane`
```

- `bottom_above_level;path=<steps>`: the containment path is the rule's to
  state, never a host default, because only the package knows which
  relationship places its objects on a level (an IFC element in its storey
  is `IfcRelContainedInSpatialStructure:backward`, a space
  `IfcRelAggregates:backward`). Steps are `,`-separated and written as a
  `related` selector's steps (`Relationship[|Relationship…][:forward|backward|either][+]`),
  walked one after another over the whole project. The level's elevation
  is its placement origin's `z`. No level reached is an exact absence (a
  loose object has no storey), several levels at different elevations are
  a conflict, and a path the relationship service cannot answer leaves the
  object not evaluated. The bottom keeps its interval.
- `boundary_area;kind=<kind>[;plane=<metres>]`: the area of every declared
  space boundary on the space body's face planes (within `plane`, default
  0) whose bounding element is of the source kind `kind` or a subtype
  (`IfcWall` includes `IfcWallStandardCase`, through the source's type
  hierarchy). The kind is the source's own vocabulary, as a host's location
  policy names storeys. A boundary naming no element may be of the kind,
  so it leaves the space not evaluated, and so does a subtype question
  without a type-hierarchy service.

### Objects a value is defined for

Some measured values mean nothing of most objects: a wall has a height, but
no clear height. The registry states for every value and member list which
objects it is defined for (`MeasuredDescriptor::defined_for`, a
`MeasuredDomain`), and the authoring catalogue lists it as
[`definedFor`](./catalogue.md#objects-a-value-is-defined-for):

| Defined for | Values |
| --- | --- |
| any object | What is read of a placement, a stated property, a path, a group, a source or the project: `x`, `station`, `ratio_area`, `effective_share`, `max_within`, `levels_above`, `well_height` |
| any object with a body | What measures the body, whatever it is: `area`, `top`, `extent`, `slope`, `volume`, `distance`, `contact_area`, `sill_height`, `profile_dimension` |
| spaces | `clear_height`, `floor_area_by_height`, `space_*`, `boundary_*`, `cap_coverage`, `duplicate_count`, `intersection_count`, `shelf_*`, `travel_distance` |
| storeys | `level_height`, `largest_unallocated_region`, `unallocated_share` |
| spatial elements | `level_index`, `level_elevation` and `height_above_ground` of the object itself; with a `path` to its level, any object |
| physical elements | `headroom`, `clearance_below`, `middle_face_area`, `opening_area`, `opening_count`, `setback_*`, `fall_in_flow`, `network_*` |
| physical elements and openings | `light_*`, `opening_section_area` |
| doors and windows | `leaf_count`, `leaf_width`, `hinged_leaves`, `swing_area`, `swings_into`; openings too: `door_clear_width`, `door_clear_height`, `threshold_step` |
| stairs, their flights and slabs | `flight_rise`, `flight_width`, `end_width`, `stair_rise`, `walking_line_turns`, `landing_clear_width`, `missing_tactile_strips` |
| ramps, their flights and slabs | `run_count`, `rails_over_surfaces` |
| all of these | `clear_width`, `landing_*`, `handrail_breaks`, `obstructed_end_spaces` |
| alignments | `max_along`, `min_along`, `rate_along`, `available_sight_distance`, `envelope_intrusions`, `alignment_elements`, `alignment_pieces`, `sight_distances` |

A slab counts among flights and ramps because either is often modelled as
one; the walking-surface service still refuses a slab that has neither
treads nor sloped runs.

An object outside is not evaluated (`invalid_declaration`), naming the
value, the object's kind and the kinds the value is defined for, before
anything is measured:

```text
`axioval:measured` value `clear_height` of ifc-step:model.ifc/#106:
`clear_height` is defined for spaces only, and the object is of kind `IFCWALL`
```

What an object is, the source's type hierarchy says
([Object kinds](./concept-binding.md#object-kinds)). A kind that leaves it
open, such as a proxy, is refused only for what it cannot be (a proxy is no
space, and may be a stair), and a source that maps no vocabulary, or a run
without a type hierarchy, is measured as asked.

Validation reads no model, and a selector's class says which kinds it may
reach only through the source's schema, so `axioval validate` accepts a value
under any selector; a program composing rules knows the kinds from the
catalogue.

### Slopes, falls and tilts

The slope family measures a face of the body from the normals the
vertical-extent service certifies for each planar piece of it
(`FaceNormals`: a box per piece sure to hold its normal). `face=top`, the
default, is the pieces looking up and `face=bottom` those looking down, on
a closed body by its outward normal (a mesh wound inside out is read by the
sign of its volume); an open surface, such as a terrain sheet, is both.
Vertical sides belong to neither face.

`face=facing;direction=<x,y,z>;tolerance=<degrees>` (not taken by
`slope_along`, whose `direction` is a plan axis) is the pieces of a closed
body's whole boundary (`VerticalExtentService::measure_face_pieces` with
`FacePieceSet::Boundary`) whose outward normal lies within the tolerance,
at most 180°, of the direction: a batter facing east is
`direction=1,0,0;tolerance=60`. A piece faces the direction when the
normal box of every part of it surely does, judged with sound interval
arithmetic against the cosine of the tolerance; a part surely outside
leaves the piece out. A piece that may or may not face the direction
leaves the value not evaluated, and so does a body with no piece facing
it or an open surface, which has no outside. `direction` and `tolerance`
are stated with `face=facing` and with nothing else, or the name is
refused.

Every value is an angle, in radians, computed with the expression
language's sound interval arithmetic, and is the hull over the face's
pieces. A curved or warped face therefore gives the range of its slopes,
never one triangle's. A level piece of exactly stated vertices has an exact
zero slope, and `convertSlope` turns an angle into a ratio or percent.

- `slope` is each piece's steepest gradient, in `[0, π/2)`.
- `slope_along;direction=…` is the gradient along a plan direction, rising
  positive: world `x` or `y`, or the object's own `own_x` or `own_y`
  projected to plan.
- `cross_fall;axis=…` is the magnitude of the gradient a quarter turn from
  the axis, taken per piece, so a crowned face falling equally to both
  sides measures that one fall.
- `gradient_direction` is the compass bearing of steepest descent,
  clockwise from plan north (the y axis); its interval's midpoint lies in
  `[0, 2π)`, so a face descending about north may read `[-0.1, 0.1]`.
- `inclination;axis=own_z` is the own z axis's tilt from the vertical;
  `own_x` and `own_y` are measured from the horizontal, unsigned.

The values above are the hull over the whole face: a single-body fill
whose top is a level crest between two batters measures a `slope` from
zero to the batters' fall, and every limit between stays undecided. The
member list `face_pieces[;face=…]` lists the face's pieces one by one, so
an aggregate judges each ([Measured members](#measured-members)): `max`
of their `slope` is the steepest piece, decided where its own interval
is, and `all(implies(area > 1 m², slope ≤ limit))` judges every piece but
the small ones. A piece is planar, or smooth across the triangles of a
tessellation whose normals may be one surface's; where the pieces part is
the service's, and any partition is sound, since a piece's values hold
over all of its parts. With `face=facing` a piece whose facing cannot be
decided is a possible member. Its `slope` is the hull over its parts in
`[0, π/2]` (`π/2` where a part may stand vertical), its `area` the
service's interval, and its `gradient_direction` as above, `null` for a
piece lying exactly level and undecided where it may be level or vertical.

A face that may stand vertical somewhere has no gradient there, and
`gradient_direction` has no answer when a piece is level or the pieces
descend more than a half turn apart: each leaves the object not
evaluated, as does a body without the face asked for.

On a mesh the pieces are its triangles. The Axiolid adapter boxes each
cross product by a bound on its rounding, so exactly stated vertices give
exact normals. A tessellated mesh lies within its chord deviation `d` of
the true surface, so its normal over a triangle may lean by about `2d / h`
for the triangle's least height `h`. Each box widens by that much, and a
triangle too small for its deviation leaves the face unmeasured. On a
ramp, the steepest piece of the top face is the run that
`WalkingSurfaceService::measure_sloped_runs` measures, and the landings
are level.

#### Which slope a value reads

The engine has two slope definitions, and each reader takes one on
purpose:

| Reader | Slope | Form |
| --- | --- | --- |
| `slope`, `slope_along`, `cross_fall`, `face_pieces`' `slope` | the face's normals, per piece (`measured/surface.rs`) | an angle, the hull over the pieces |
| `ramp-geometry`'s `slope_limits` and `slope_tolerance`, the `runs` list's `slope` | the run's rise over its horizontal length (`SlopedRun::slope`) | a ratio, one per run |

A ramp is judged on its runs because what a ramp rule bounds is a run: the
gradient between two landings, together with that run's length and rise
in the same `slope_limits` row, and the spread between runs. The
walking-surface service decides where a run ends and a landing begins, and
the run's slope is derived from its end positions over its whole length,
so a tessellation's chord deviation `d` costs about `d / length`, where the
normals of a mesh triangle of least height `h` lean by about `2d / h`. On
a planar run whose direction is its steepest ascent (as the service
measures it) the two agree: the run's ratio is the tangent of its piece's
`slope`. They differ where they should: a run that also falls across has
a steeper face `slope` than its run slope, and a warped run's face `slope`
is the range over its pieces.

The face slopes read any face of any body, with no walking direction and
no runs: a roof, a batter, a cross fall, a terrain sheet. Use `runs` (or
`ramp-geometry`) to judge a ramp's gradient, and `slope` or `cross_fall`
for a face's steepest or sideways fall, including a ramp's cross fall.

### Orientation and obstruction

Which way an object faces is read from its faces that look outside, as
the facade-area service classifies them
(`FacadeAreaService::measure_facade_faces`: every face of any slope a probe
just outside it finds outside, neither held against another body nor
looking into a declared space or the object itself, each with its outward
normal box, area and centroid). Faces whose normals may be parallel make
one direction, and the object faces the one direction whose area surely
exceeds every other's, a partly covered face counting only towards the
most it may hold: a window's outer face over its frame's edges, a wall's
external side over its free ends, a roof's top over its eaves.

- `azimuth` is the plan bearing of that direction's outward normals,
  clockwise from true north as the source states it (`reference`
  `true_north`, the default; a source stating none leaves it not
  evaluated) or from the plan's y axis (`project_north`), in `[0, 2π)`: a
  window facing south measures 180°. A level face, a flat roof, faces no
  compass direction and is not evaluated.
- `tilt` is the angle of those normals from straight up, in `[0, π]`: 0 for
  a flat roof, 90° for an upright facade, 30° for a roof pitched at 30°.
- `obstruction_angle;obstacles=<objects>[;sector=<degrees>]` is the
  greatest elevation above the horizon of any point of the obstacles seen
  from the area-weighted centroid of the direction's faces (those wholly
  outside, where it has any), strictly in front along the direction's plan
  bearing and within the sector centred on it (`sector`, its whole width,
  `0` by default for the vertical plane straight out, below 180°), as the
  line-of-sight service measures it (`SightService::measure_sky_obstruction`).
  It is zero where nothing rises above the horizon. A block rising 10 m
  above a window's centre with its face 20 m in front of it measures
  `atan(10 / 20)`, 26.57°. The obstacles are kinds, or `@` a selector
  parameter whose undecided objects may obstruct: they raise only the
  upper bound, and the value cites the obstacles that may rise highest.

An object whose faces look out both ways, such as a window with no room
declared behind it, has no outward side: its values are not evaluated
with that reason, and so are those of an object looking out in several
directions none of which surely holds the most area. Every value is the
hull over the direction's faces, rounded outward, and exact only where the
faces are of the object's exact shape; the obstruction angle of a
tessellation is not evaluated, since the direction it looks along is
approximate.

An unmeasured body with a certified bound leaves open only the faces it may
cover or stand before ([the adapter](./adapters.md) says which). Such a
face counts only towards the most its direction may hold, so `azimuth` and
`tilt` are decided wherever one direction holds the most area either way.
`obstruction_angle` also needs every face of that direction decided, since
the centroid it looks from would move. Otherwise the value is not evaluated
and names the unmeasured objects.

### The envelope as a whole

Three values of the project measure the building envelope its elements
make together, the `elements` named by kind (`IfcWall,IfcSlab,IfcWindow`)
or `@` a selector parameter.

- `envelope_area` is the summed area of the elements' faces looking
  outside, of any slope: a wall's external side, a window's outer face, a
  roof's top, a ground slab's underside and the slabs' edges. With
  `toward` it is the area of the faces looking within 45° of a compass
  direction (north from 315° up to 45°, east from 45° up to 135°, and so
  on), clockwise from true north as the source states it (`reference`, as
  for `azimuth`); a face tilted less than a nanoradian from level looks in
  none, so a flat roof counts in no direction. Grouped by element kind
  (`elements=IfcWindow;toward=south`) it is the window area facing south.
  A face counts towards the least area only where the selection surely
  picks its element, all of it looks outside and it surely looks that way;
  one that may adds only to the most.
- `envelope_volume` is the volume the elements' faces looking outside
  enclose together (`FacadeAreaService::measure_enclosed_volume`): the sum
  of the signed tetrahedra over the faces, by the divergence theorem, and
  only where the faces close, every stretch of every edge met by a face
  beyond it (T-junctions included, edges meeting within a nanometre). The
  reveals between a wall's outer face and a window or door set back from
  it close the envelope: the volume leaves out the recess in front of the
  window. A reveal looks into its own wall, so it adds no area to
  `envelope_area`; the window's outer face stands in for the hole in the
  wall's. A face only partly looking outside, an element the selection
  leaves undecided, or an envelope with a hole (the windows left out of
  `elements`, or a wall) leaves it not evaluated.
- `compactness` is `envelope_area` over `envelope_volume` of the same
  elements, per metre: A/V.

A box building 10 × 8 m in plan and 4 m high has an envelope of 304 m²
(160 m² of slabs, 80 m² facing south and north, 64 m² facing east and
west) enclosing 320 m³, an A/V of 0.95 per metre; with two 3 m² windows
facing south and one facing east, `envelope_area;elements=IfcWindow;
toward=south` is 6 m² and `toward=east` 3 m². With those windows set
0.1 m back from the walls' outer faces the area stays 304 m², the volume
is 320 m³ less the three recesses of 2 × 1.5 × 0.1 m, 319.1 m³, and A/V
is 304 / 319.1 = 0.953 per metre.

### Dimensions

`extent` is the body's depth along an axis: its highest less its lowest
point projected onto it, as `body-extent` measures it. The axis is an own
axis of the placement (`own_x`, `own_y`, `own_z`), a world axis, or a
stated direction `x,y,z`; exactly one of `axis` and `direction` is stated.
`length` is the extent along a member's own sweep axis: `own_x` unless
stated, `own_z` for a column.

`thickness` is an interval holding every local thickness of the body
along a direction: the length inside the body of each line along it,
between the faces looking along it (within 60°) and those looking back.
The body's steeper sides are not crossed. A tapered member therefore
spans its thinnest and thickest, and a sloped slab measured square to its
top (`face=top`, whose pieces must share one normal) is as thick
everywhere. The body must be closed. Exactly one of `direction` and `face`
is stated. The interval holds the rounding of the body's coordinates too:
nanometres near the origin, tens of them in map coordinates.

`across` and `along` are the body's own axes, the short and the long one of
its footprint's least-area rectangle, whose sides `rectangle_side` measures:
a rule on *the wall's thickness* states `thickness;direction=across`, one on
its length `length;axis=along`. They do not depend on the placement. A
footprint without one long axis (a round column, a square pier) is not
evaluated.

`own_x`, `own_y` and `own_z` are the placement's axes. A tool may write a
body's coordinates turned under a placement that is not, and an own axis
then runs obliquely through the wall, along which it is `t / cos a` thick.
`thickness` and `length` along a level own axis are not evaluated, naming
the angle and the choice to state instead, where that is proven: the
footprint's rectangle has one orientation, the axis runs more than 0.05° off
both its axes, and more of the body's upright faces look along the
rectangle's axes than along the placement's. A tapered body drawn along its
placement therefore keeps its values, and so does one that proves nothing (a
round column). `extent` and the world axes are always measured as asked.

`perimeter` is the length of the footprint's boundary in plan, holes
included.

An object whose footprint is empty, such as an opening, has no body in plan:
its `area`, `perimeter`, `uncovered_area` and `plan_overlap` are not
evaluated, as its `plan_area` is, never 0.

### Clearances

`headroom`, `clearance_below` and `clear_width` ask the walking-surface
service exactly what `stair-geometry` and `ramp-geometry` ask it, so the
value is the one they judge. `clear_height` asks the space service what
`space-validation` asks it.

The obstacles (or, for `clearance_below`, the spaces whose floors lie
below) are the project's objects of the source kinds named,
`,`-separated: `obstacles=IfcBeam,IfcDuctSegment`. Subtypes are included
where the source declares a type hierarchy; a source without one has no
subtypes, and its kinds match exactly. Headroom with nothing selected
above is an exact absence, and so is a flight standing above no selected
floor.

`clear_width` is measured between two heights above the pitch line
(`band_from`, default 0, and `band_to`, in metres) along a stair flight,
or with `along=runs` along each of a ramp's runs, the least over them.

### Cover

`cover;host_path=<steps>[;faces=…]` is how far an embedded object (a
reinforcing bar, a duct, an anchor) keeps from its host's surface: the
least distance from any point of its body to the host's faces, as the
proximity service's signed face distance measures it. The host is the one
object the path reaches, as the package states which relationship embeds
its objects (an IFC bar aggregated to its slab is
`IfcRelAggregates:backward`). `faces` names the host's faces measured to by
the direction they look, `top` (within 45° of up), `side` and `bottom`,
`,`-separated and every face by default; leaving a class out ignores the
faces the object is meant to pass through, and several classes measure to
their union, the least of each class's distance. So a bar 35 mm above a
slab's soffit measures 35 mm, and one falling from there to 25 mm at its
far end measures the 25 mm.

- A path reaching no host is an exact absence (`null`); one reaching
  several leaves the value not evaluated, since the host is unknown.
- Only a body proven wholly inside its host has a cover. One reaching out
  of it (through a face left out too) is not evaluated with
  `invalid_evidence`, naming how far it reaches, never a negative cover;
  one whose side the service cannot decide (touching the faces within its
  rounding) with `incomplete_evidence`.
- The host must be an exact closed solid: a tessellated host's faces are
  not its true faces, and the service refuses it. A tessellated embedded
  body is measured, widened by its chord deviation and cited inexact.

### Heights above surfaces

`height_above_surface;surface=<objects>[;edge=top|bottom]` is how high an
object's edge stands above the surface beneath it: an upstand's crest
above a roof or terrace, a threshold above a balcony, a sill's underside
above a floor. The edge is the object's faces looking up (`top`, the
default: within 45° of up) or down (`bottom`); the surfaces are the faces
looking up of the objects `surface` names (kinds or `@` a selector). Over
every point of the edge the surface beneath is the nearest such face at
or below it, and the value is the least vertical distance between them
over the whole edge, so a sloping surface is measured where it runs
highest under the edge: a level upstand 0.15 m above a roof at one end
and 0.12 m at the other measures 0.12 m.

- The surfaces asked about are the selected objects whose extent overlaps
  the object's in plan and reaches no higher than its top. None, or a part
  of the edge with positive plan area over no selected surface (past the
  roof's edge, over an opening), leaves the value not evaluated, naming
  that area; it is never measured to the surfaces beside it. Selecting the
  next surface down too (a floor below) measures to it where nothing
  nearer lies beneath.
- An object the selection cannot decide that may lie beneath, or whose
  extent cannot be read, leaves the value open, since it may be the
  nearest surface.
- Every body must be an exact closed solid: the service refuses a
  tessellation, whose chords do not state its true faces, and a face
  within rounding of 45°. The value is exact, widened only by the
  clipping's rounding.

### Luminance of colours

`luminance` is the relative luminance of the surface colours the model
shows an object in (`axioval:presentation.Red`, `Green` and `Blue`): 0 for
black, 1 for white, by the sRGB transfer function of IEC 61966-2-1 and the
weights of ITU-R BT.709. The contrast between an object and what is around
it is then an expression, such as
`(L1 - L2) / (L1 + L2)`.

An object may have several colours. The value covers them all, so a
contrast holds or fails only where it does for each of them and is
undecided otherwise; `colour=darkest` and `colour=lightest` pick one. An
object without a colour has none.

It is the luminance of the model's colour. Whether the built material
reflects as much light is for its data sheet to say.

### Drainage to outlets

`undrained_area;outlets=<objects>[;minimum_fall=<ratio>]` is the plan
area of the object's top whose water reaches none of the outlets the
objects `outlets` names (drains, gutters: kinds or `@` a selector); the
surface drains where it is 0 m². `drainage_path` with the same arguments
is the longest path water runs along the surface to an outlet. The
proximity service traces them (`measure_drainage`):

- The top is the faces looking up, joined where they share an edge. Water
  runs down each face's steepest descent; over an edge into the face
  beyond, or, where both faces drain into it, along the edge (a valley) to
  its lower end; from a vertex down any way that may be the steepest.
- It is taken where it reaches an outlet's footprint in plan (the convex
  hull of the outlet's body). It is lost where it runs over the top's
  border, and held where it comes to rest: in a hollow no way leads down
  from, on a level edge, or on a face falling less than `minimum_fall`
  (rise over run, 0.02 for 2 %; 0 by default).
- The lower bound is the area of the faces surely not draining (and of
  faces that would hold their water but for an outlet over them, less
  where that outlet may take it); the upper bound every face not surely
  draining. A face level within rounding, a flow whose direction is
  undecided or a tessellation (whose chords may hide a hollow anywhere)
  widens the upper bound and never counts as draining. An outlet the
  selection leaves undecided counts for the lower bound only.
- The path's upper bound follows every way water may take, its run inside
  a face taken from the face's corners and from where the flow line
  through a corner comes in, and on along a valley to its lower end; its
  lower bound is the decided run to the first edge and on along a valley,
  never less than the plan distance to the nearest outlet. A run ends
  where it reaches an outlet's footprint. Where no point drains the path
  is `null`; where it cannot be bounded (a tessellation, a cycle of
  undecided ways) it is not evaluated.

A roof 24 x 10 m falling 0.15 m from its edges to two drains, with a
dished area 4 m wide between them whose middle no drain takes, has an
undrained area of 40 m²; the same falls without the dish measure 0 m²,
and its longest path runs from a corner down the valley to the drain's
footprint, 4.85√2 = 6.86 m in plan.

### Heights above the terrain

`above_terrain` and `mean_terrain_height` measure against the terrain a
check is given beside the model ([Terrain as context](./terrain.md)).
`terrain` names the ground, `original` or `finished`, and is required: a
ground not supplied leaves the value not evaluated (`no finished terrain is
supplied`), never measured against the other one. With geometry, the body of a
model's `IfcSite` is the `finished` ground where no file supplies one: what
faces up of it, off by the deviation of a curved body. A site whose body
cannot be measured leaves the value not evaluated with the reason.

`elevation_above_datum;of=point|bottom|top|level` needs no terrain: it is the
same height above the vertical datum the model's map conversion states, `H = z +
H0`, such as an eaves height or a floor above a flood level stated above sea
level. `datum=DHHN2016` (or `EPSG:7837`) asks for one height system: a model
stating another, or none, is not evaluated. A map scale other than one leaves
the interval between the unscaled and the scaled height. A model without a map
conversion has none (`null`), never its height above its own origin.

`mean_terrain_height` is the mean terrain elevation along an outline,
weighted by length, in the model's heights. The outline is the outer
boundary of the object's footprint (holes left out), or, with `outline`,
of the union of the footprints of the objects of those kinds that
`outline_path` reaches from the object (all of them in the object's source
without a path, and the object itself where it is of those kinds).
`above_terrain;of=…` is the height above the terrain of:

- `point`: the object's placement origin;
- `bottom`, `top`: its lowest or highest point, as `bottom` and `top`
  measure them;
- `level`: the elevation of its level, the object itself or the one level
  `path` reaches, as `level_elevation` reads it; none where the path
  reaches no level.

The terrain height it is measured from is the mean terrain height along
the outline (`reference=mean`, the default), or, for `of=point`, the
terrain directly beneath the point (`reference=beneath`, which takes no
outline). A building class's "floor level of the highest storey above the
mean terrain" is `above_terrain;terrain=original;of=level;outline=IfcSlab`
on the highest storey, its outline the slabs of its source (or, with
`outline_path`, of the building the storey belongs to): on a terrain
rising 10 % across a 10 m square building, stated to 0.05 m, a storey at
106.5 m stands 6 ± 0.05 m above the mean of 100.5 m.

- Every value is an interval: the terrain's elevation widened by its
  stated accuracy (and an outline's chord deviation times the steepest
  gradient it crosses), against the object's, rounded outward. It is exact
  only for a terrain stated exact and an exact object and outline.
- A plan point, or a part of the outline, outside the terrain surface
  leaves the value not evaluated naming the point, in the terrain's
  coordinates, and the surface; so does a
  surface folding over it. A building beyond the terrain is never
  measured from the nearest edge.
- A terrain in map coordinates is reached through the stated map
  conversion of the object's source: `E = E0 + s (a x - b y)`,
  `N = N0 + s (b x + a y)` and `H = z + H0` in metres, `(a, b)` the map
  direction of the source's x axis and `s` its scale, heights unscaled,
  as context zones are placed. A source stating no map conversion, its map
  unit inexactly, a world frame not stated as the identity or a scale more
  than 0.1 % from one (which may convert units), or one mapping onto
  another coordinate reference system than the terrain names (`EPSG:25832`
  against `EPSG:25833`), leaves the value not evaluated.
- An outline whose objects have no footprint the plan-area service can
  trace (bodiless, unmeasured, none selected) leaves it not evaluated.

#### At every place

A mean passes a pipe that comes too near the surface at one end. The member list
`terrain_distances;terrain=original|finished[;edge=bottom|top][;along=footprint|outline]`
measures one side of an object against the terrain at every place of its plan and
has one member:

| Field | Meaning |
| --- | --- |
| `least`, `greatest` | the least and the greatest height of the side above the ground, negative below it |
| `whole` | whether the terrain reaches beneath all of the object; what lies beyond it is not measured, so a rule on every place asks for this, too |
| `least_x`, `least_y`, `greatest_x`, `greatest_y` | where |

The side is what one sees of the object straight from above (`edge=top`) or from
below (`edge=bottom`, the default); parts hidden behind others do not count. It is
taken against the terrain's triangles exactly, never at samples. So a pipe has 0.8 m
of cover all along where the `greatest` of its `top` is at most -0.8 m, and a wall
stays below 2 m at every place where the `greatest` of its `top` is at most 2 m:

```json
{"kind": "aggregate", "function": "all",
 "over": {"kind": "measured", "name": "terrain_distances;terrain=finished;edge=top"},
 "value": {"kind": "and", "operands": [
   {"kind": "property", "propertySet": "axioval:member", "property": "whole"},
   {"kind": "compare", "operator": "lessThanOrEquals",
    "left": {"kind": "property", "propertySet": "axioval:member", "property": "greatest"},
    "right": {"kind": "literal", "value": {"type": "quantity", "value": -0.8, "unit": "m"}}}]}}
```

With `along=outline` only the ground all round the object counts, read 0.01 mm inside
its outline: the ground beside a building rather than that beneath it. The terrain's
stated accuracy widens the distances, and so does the deviation of a tessellated
object, more over steep ground. Ground modelled as a body gives the same distances
as a terrain file: a site's body is served as the finished terrain where none is
supplied. The measurement comes from `TerrainServiceHandle::measure_gap`
(see [Typed host services](./services.md)).

### Doors and windows

The door values take `keyed-limit`'s steps:

- `door_clear_width` is the clear width the door states (`stated`, a
  property written `set/name`), else the clear width from its leaves
  (`from_leaves`), else the overall width less `deduction`. Each step is
  taken only after an exact absence. The overall width less the deduction
  is the difference of the decimals stated, a point at the double nearest
  it, so a door stating 1000 mm less `deduction=0.1` is 0.9 m and meets
  `≥ 0.9 m` without rounding; a length that is no decimal of at most
  fifteen places and digits keeps the outward interval of the binary
  difference.
- `door_clear_height` is the stated clear height, else the overall height
  less its head lining and threshold, the stated decimals' difference as
  for the width. A thickness the door does not state leaves only an upper
  bound.
- `sill_height` and `threshold_step` are measured above each floor the
  path reaches: the greatest by default, the least with `measure=least`.
  The threshold step adds a stated threshold. With `ramps` and
  `ramp_reach`, a ramp of those kinds surely within reach of the door and
  surely over a space is that side's floor, measured at its top; one that
  only may be leaves both floors possible, so the side's step is any of
  theirs. A floor that cannot be measured leaves the value unknown.

Each is cited as the capability cites it: exact where its evidence is (a
stated width, exact extents), inexact where it rests on the rule's
deduction or a derivation from the door's statements, even when the
interval is a point (`Measurement::Cited` with `exact: false`).

`keyed-limit`'s `quantity: measured` reads any of them, and judges each
fixture as the built-in quantity does. So does an `expression` rule: the
limit table becomes a `lookup` of the row the door's own keys select (a
`row` column telling a row without bounds from no row) and each bound a
comparison of the value rounded to a micrometre; a key reached along a path
becomes one conjunct per row, applying where every reached object has the
row's key. The parity harness holds on the clear-width, clear-height,
sill-height and threshold-step fixtures, ramps included, but where a path
key cannot be read as one value (the reached objects disagree, or there are
none), which the capability leaves open and the expression finds without a
row, and where one floor cannot be measured beside a failing one, which the
capability finds and the expression leaves open. The door-type defaults table is a
rule's and stays with the built-in quantities; a measured value reads what
the door states. A glazing ratio is a stated property and is read as one.

`leaf_count` and `leaf_width` read the door's leaves. `swing_area` is the
plan area they sweep, bracketed by inscribed and circumscribed polygons.
`swings_into` counts the spaces the path reaches that a leaf swings into,
probed as `door-swing` probes them. The `swing_spaces` members state per
space whether the door swings into it and whether it surely swings away
from it, so `door-swing` is an expression: `swing_not_into` is `none` of
the picked spaces swung `into`, `swing_into` the negation of `all` of them
swung `away` (a space neither probe lies in decides nothing).

### Profiles

A member's swept profile is read as `allowed-profile` reads it: one item,
a mirrored profile followed to its parent, a derived one refused. Its type
and name are stated (`axioval:body` `Profile.Type` and `Profile.Name`) and
are read as properties; each dimension and slope is a measured value under
the column names `allowed-profile` uses for every family, with none when
the family has no such dimension or the source leaves it unset. A profile
table is therefore an expression: an `or` over its rows, each an `and` of
the type, a `like` on the name and every dimension within the tolerance.

`section_area` is defined for rectangles, hollow rectangles (inner and
outer fillets counted), circles, hollow circles, ellipses and I-sections
with parallel flanges (fillets and flange edge radii counted);
`section_modulus` for rectangles and solid and hollow circles. Any other
family leaves it not evaluated. Both are computed over intervals rounded
outward from the stated dimensions, so they hold the exact value and cite
exact evidence. A radius the formula reads but the source leaves unset is
unknown, never zero: the value widens over every radius the family
allows (a fillet from none up to the smaller of the flange's outstand and
half the web's clear height, a flange edge up to the outstand and the
flange's thickness, a hollow rectangle's corners up to half its narrower
side), and its evidence is no longer exact. An I-section stating no flange
slope may taper, so its area is not evaluated.

### Areas, shares and coverage

Each area capability's numerator and denominator is a measured value from
the same request, so its verdict is an expression ratio:

| Capability | As measured values |
|---|---|
| `plan-area` | `plan_area` (`measure=facade`), or an `aggregate` `sum` of it over the member path, filtered by the member selector |
| `area-ratio` | the `divide` of two `aggregate` `sum`s of `area`, `facade_area` or a stated area, each filtered by its selector, or over `plan_area` or a stated area of the anchor |
| light area | `area-ratio`'s light-area numerator is an expression over the stated sizes: a `lookup` of the light area table, or `W × H − 2(W + H) × frame` |
| `plan-coverage` | `plan_overlap;with=<objects>` over `plan_area` |
| `opening-area` | `opening_area;path=…` against the stated gross less net area, or an `aggregate` `sum` of each opening's `opening_section_area` over the path |
| `empty-host` | `opening_count;path=…` above zero and `opening_area;path=…` not short of `middle_face_area` by more than the tolerance |
| `slab-contact` | `contact_share;with=<objects>;side=…` against the minimum ratio, one rule per severity band over `contact_area`, `contact_gap` and the share's part of the minimum, and `levels_above` or `levels_below` 0 for a top or bottom storey left out |
| `counterpart-coverage` | `counterpart_uncovered_share;by=<objects>;measure=…` at most each band's threshold, one rule per band at its severity (in plan alone, also `uncovered_area;by=<objects>;growth=<tolerance>` over `area`) |
| `effective-coverage` | `effect_covered_share;sources=<objects>;reach=…;range=…` against the minimum |
| `space-boundary-coverage` | `boundary_covered_share`, `boundary_uncovered_area` and `boundary_overlap_area` against their bounds, and `boundary_off_surface_count = 0` |

The objects a capability selects are named here by source kind. A
capability's undecided members widen or leave open what a measured value
over the kinds' objects decides; an off-surface space boundary, which
`space-boundary-coverage` always reports, is no area but is counted by
`boundary_off_surface_count`.

`counterpart_uncovered_share` is measured by the built-in code of
`counterpart-coverage`: the cover from the plan broad phase, the least
cover (sure counterparts surely overlapping) bounding the share from above
and the most (possible ones too) from below, a counterpart without a
readable extent dropping the lower bound to zero, only axis-compatible
counterparts with `axis_tolerance`, and in the elevation a frame's infill
above `infill_above`. For `height`, `horizontal` is the growth by which a
counterpart overlaps in plan; a negative growth switches its check off,
as the capability's tolerances do (nothing grows, and the switched-off
check's share is refused). `plan_and_height` measures as `plan` and needs
the vertical-extent service where `vertical` is not negative: what a
coverage rule declaring both checks needs, read once for both. The share
cites the counterparts that surely cover part of the element, and notes
why it may be covered more (a counterpart whose extent cannot be read,
one whose cover cannot be measured, axes that are not proven). Each
element's cover is measured once per run, its counterparts' extents once
per selection, for every value and rule reading them.
Measured from exact evidence, it is cited exact, as the capability cites
it. One expression rule per band, `share <= threshold` at the band's
severity, reaches the capability's grades on its fixtures, except where a
share above the lowest threshold straddles a higher one: the capability
grades it by the band its upper bound reaches, the band rules by the band
it surely exceeds.

With `shared_with` the whole is the region the element shares with other
objects (#625). Two workplaces above one another need a net where they
overlap, not under all of the lower one:
`counterpart_uncovered_share;by=<nets>;shared_with=<workplaces>;between=true`.
Where a wall joins another, the cladding has to run on behind the whole
junction, with `gap` the thickness of the layer between the two:
`counterpart_uncovered_share;by=<claddings>;shared_with=<walls>;meeting=face;gap=0.0125;between=true`.
A region between faces is seen square to them, so it does not matter how the
walls stand; faces reaching up to 1 mm into each other still meet, and faces
up to 10° from parallel may be meant to, so they widen the bounds. The
regions with several others are one in plan, and add up over the faces.
`counterpart_whole` is the area of the region, zero where there is none:
compare it to tell whether a requirement applies, since the share is then
`null`. With `shared_with` it and `counterpart_uncovered` are areas (m²).

An object that may be one of the others, and one that may cover, widen the
values: the uncovered area reaches from the sure others under every possible
cover to all possible others under the sure covers alone. An other without a
readable extent, a possible region that is not a sure one (for the share)
and curved faces with `meeting=face` leave the values not evaluated.

`space-validation` grades its aspects with fixed severities (a duplicate
or an intersection is an error, a low or uncovered boundary a warning, a
cap shortfall an error below 1 %, a warning up to 15 % and informational
below 98 %), so its rewrite is one expression rule per severity, each the
conjunction of the aspects graded at it. Its values read a refusal of the
space service as the capability does: unavailable, refused or
unmeasured is incomplete evidence.

`opening_area` and `empty-host`'s values reach those capabilities'
verdicts on every fixture through the parity harness, but one: a wall
stating only one of its side areas, which `opening-area` leaves open,
reads the missing side as `null` in an expression, so the comparison is
`null`, a missing-information finding. The summed `opening_section_area` checks no two openings
against each other and knows no minimum area.

Expressions over these values reach `plan-area`'s, `area-ratio`'s,
`plan-coverage`'s and `slab-contact`'s verdicts on their fixtures, check by
check: own and summed footprints and facade areas within a range, ratios
of measured, facade and stated areas over a relationship or a path, an
anchor reaching no numerator object (a `count` of at least one), the
largest overlap's share of the footprint, the graded shortfall and absence
of contact, and the top or bottom storey left out. Ratios are rounded to
`1e-9` before they are compared, as the capability compares the quotient
the literal bound names. A sum over no member is 0 in its members' unit,
so a sum of areas divided by `1 m²` is a plain 0. These differ:

- an `area-ratio` member stating no area leaves its anchor open; in an
  aggregate it makes the sum `null`, so the rewrite requires every member
  to state one (`all` of `isDefined`) and finds the anchor instead;
- `plan-area` leaves an anchor with undecided members open unless its sum
  already exceeds the maximum; the aggregate measures the undecided members
  too, so a sum that stays within the bounds either way passes;
- `slab-contact` counterparts named by more than a kind need the rule's
  selector (`with=@counterparts`, as the template binds it): an undecided
  one leaves a shortfall open in the capability, while a rewrite naming
  kinds sends every object of them and finds it;
- `area-ratio`'s light-area numerator (a stated light area, else a size
  table row by type pattern, else a frame allowance, with an oversized
  member reported on its own) stays with the capability.

### Space aspects

Each aspect `space-validation` judges is a value from the same space
service request, so a comparison reproduces its verdict:

| Aspect | Measured value and comparison |
|---|---|
| duplicate bodies | `duplicate_count = 0` |
| clear height | `clear_height >= required` |
| uncovered boundary | `boundary_gap;at_least=<segment> = 0` (the total of gaps at least the segment long; `measure=longest` for the longest) |
| containment and intersection | `intersection_count = 0`: bodies containing or contained by the space, or partly overlapping it by area (at least 1e-8 m²), higher than `tolerance` (default 5 mm) and sharing a plan region that holds a disc wider than `tolerance`; an undecided overlap refuses the space |
| cap coverage | `cap_coverage;cap=top >= 0.98`, a share from 0 to 1 |
| unallocated region | `largest_unallocated_region <= allowance`, on the storey |
| unallocated share | `unallocated_share <= maximum`, on the storey |

`elements` names the element kinds a request counts, as the capability's
element selectors do; without it the service's default applies.
`cap_coverage` with `elements` naming no existing object is an exact
absence, as the capability skips that cap. `support_count` counts the
model's slabs or roofs.

### Floor area by clear height

`clear_height` is one number per space. Under a sloped roof the height changes
from place to place, and rules ask how much floor has enough of it.
`floor_area_by_height;from=<metres>;to=<metres>` is the plan area of the floor
above which the clear height is at least `from` and less than `to`. Either end
may be left out; without both it is the space's whole floor area, and bands that
share out all heights add up to it.

At each plan point the clear height is the distance from the lowest point of the
space's own body up to where the body first ends. What lies above a dropped
ceiling does not count, a raised floor is measured from where it is, and parts
of a body that touch are one. Objects standing in the space do not count: the
value reads the space's body, as `clear_height` does.

Living area, counting floor from 1 m to 2 m by half and from 2 m in full:

```json
{"kind": "add",
 "left": {"kind": "property", "propertySet": "axioval:measured",
          "property": "floor_area_by_height;from=2"},
 "right": {"kind": "multiply",
           "left": {"kind": "literal", "value": {"type": "number", "value": 0.5}},
           "right": {"kind": "property", "propertySet": "axioval:measured",
                     "property": "floor_area_by_height;from=1;to=2"}}}
```

A storey is a full one where a stated height is reached over a stated share of
its floor, here 2.3 m over two thirds. Asked of one space:

```json
{"kind": "compare", "operator": "greaterThanOrEquals",
 "left": {"kind": "divide",
          "left": {"kind": "property", "propertySet": "axioval:measured",
                   "property": "floor_area_by_height;from=2.3"},
          "right": {"kind": "property", "propertySet": "axioval:measured",
                    "property": "floor_area_by_height"}},
 "right": {"kind": "divide",
           "left": {"kind": "literal", "value": {"type": "number", "value": 2}},
           "right": {"kind": "literal", "value": {"type": "number", "value": 3}}}}
```

For a storey, both areas are sums over its spaces (an aggregate over the
containment path). An attic room 2.2 m high over half its floor is the same
expression with `from=2.2` and a share of 0.5.

The value is an interval from the area certainly in the band to the area
possibly in it. Of a body meshed exactly the two differ by rounding only; a
level ceiling within rounding of a limit is at the limit. Of a tessellated body
they differ by strips along the outline and along the line where the ceiling
passes a limit, about as wide as the chord deviation, wider the flatter the
ceiling. In a tessellated body of several overlapping parts, a face steeper than
45° inside another part widens it further. A body that is not closed, or whose
parts are wound against one another, has no inside and is not evaluated.

### Distances

`distance`, `count_within` and the values within a radius below are
measured by the built-in code of the
`distance` capability: its broad phase, projections, surfaces and
counting of undecided counterparts. A comparison of the value therefore
reaches the capability's verdicts:

- `at_least` is `count_within` at least the count;
- `none_closer_than` is the nearest `distance` at least the minimum, none
  within it holding;
- `nearest` with a maximum is the nearest `distance` at most it, none
  within it failing.

In space a solid inside another is 0 m from it, a body in a space or an
opening as far as from its surface, and either where the source does not say
which they are ([A body inside another](./clash.md#a-body-inside-another)).

The counterparts are the objects `to` names: source kinds, `@` a selector
parameter, or `@anchor`, the object checked. Read at each neighbour in an
aggregate over a selector, `distance;to=@anchor` stands beside the neighbour's
own height or rating. The
search runs within `within` (default 1000 m) or the `radius`, so a
counterpart beyond it is proven out of reach, and none within it is an
exact absence. An undecided counterpart widens the value towards the
bound it could move: one whose distance could not be read, or whose
interval straddles. The nearest distance's lower bound is the least any
counterpart may come, and its upper bound the least of those surely
counted. `count_within` runs from those surely within to those possibly
within, and a decided count is an integer; it is cited exact when every
counterpart that may count was measured exactly, as `distance` cites a
shortfall.

`sum_within`, `min_within`, `max_within` and `mean_within` aggregate the
plain number `value` (a property, `set/name` or `name`) over the same
counterparts `count_within` counts, so fire extinguisher units within
15 m of a point are
`sum_within;to=IfcFireSuppressionTerminal;value=Pset_Extinguisher/Units;radius=15`.
A counterpart surely within adds its value; one that only may be within
(its distance straddles `radius` or `from`, or its distance or scope is
undecided) adds its value or nothing, never the one or the other:

- `sum_within` is an interval holding both, and zero where none is within;
- `min_within` and `max_within` move only where such a counterpart may
  lower (raise) them, and are not evaluated while every counterpart only
  may be within, since there may be none;
- `mean_within` is not evaluated while any counterpart only may be within.

A counterpart surely within that states no value (absent or `null`) makes
the value `null`, as a member stating none makes an aggregate `null`; one
that only may be within and states none leaves it not evaluated, never
skipped. A value that is not a plain number (text, or a quantity of a
unit) or cannot be read leaves it not evaluated. `min_within`,
`max_within` and `mean_within` over no counterpart within are `null`.
Each is cited exact when every counterpart that may count was measured
exactly and every value read is stated exactly.

With `measure=walking` (the default `closest` measures between the bodies
under `projection`), the reach is a walk: the shortest route the
metric-routing service finds from the object's representative point up
to each counterpart (`MetricRouteRequest::approaching`), the
representative points being those `space-distance` walks between (the
centre of the footprint, which must lie inside it, on the bottom of the
vertical extent; one known only within a bound is walked from and to within
it). A counterpart whose own body stands in the walking band
(a wall-hung extinguisher, a cabinet) is walked up to: the walk ends where
the body stands next to it and adds the straight reach from there to its
representative point, so its centre inside its own body no longer leaves
it undecided. The body is the one `walking_radius`, `walking_height`,
`walking_step` and `walking_slope` (level by default) state. Walking takes no
`projection` or `direction`, and no other measure takes the profile. So
the toilets the sanitary rooms within a 50 m walk of each room state are
`sum_within;to=SanitaryRoom;value=Toilets;radius=50;measure=walking;walking_radius=0.3;walking_height=2;walking_step=0.02`.

- No walk is shorter than the plan distance between the bodies its ends
  stand in, so only the counterparts the plan broad phase proposes within
  `radius` are walked to; one surely farther in plan is surely beyond.
- A walk the service bounds counts as a measured distance does: surely
  within where its whole interval lies in `[from, radius]`, possibly where
  it straddles either.
- A walk the service proves blocked is surely beyond: no walk up to the
  counterpart exists even with its own body left out of the way. One it
  refuses (an end on no walkable surface, or inside another body in the
  way), and a counterpart without a representative point (its centre
  outside its footprint), may or may not be within: it adds its value or
  nothing, as a straddling distance does, never skipped.
- An object without a representative point, or a missing route, plan-span
  or vertical-extent service, leaves the value not evaluated.

A walk stays on the object's level; it climbs no stairs or lifts.

With `group=<grouping>` in place of `radius`, the reach is a derived
group: the counterparts sharing the object's group of that grouping, or,
where the object is a group of it, its members. So the extinguisher units
per fire compartment are
`sum_within;to=IfcFireSuppressionTerminal;value=Pset_Extinguisher/Units;group=compartments`,
read of each room, or of each compartment (a `derivedGroup` selector),
where the grouping's members hold the extinguishers too. A group reaches
at no distance: it takes no `from`, `projection`, `direction`, `measure`
or walking profile, and either `radius` or `group` is stated.

- A member of the group surely shares it.
- Where the group's members are not all known (a member's key cannot be
  read, or a join may make it one compartment with another), a
  counterpart of its source whose own membership is undecided, or which
  belongs to another group not known completely, may or may not share it:
  it adds its value or nothing, as a straddling distance does. One of a
  group known completely never counts.
- An object of no group shares none (a sum of zero, no least, greatest or
  mean). One whose own membership is undecided, a grouping the run does
  not derive, and a value read outside a run leave the value not
  evaluated.

With `zone=<id>` in place of `radius`, the reach is a
[context zone](./context-zones.md) supplied beside the model: the
counterparts lying in it. So the trees on a parcel are
`count_within;to=IfcGeographicElement;zone=P1` and their stated values
`sum_within;to=IfcGeographicElement;value=Pset_Tree/Value;zone=P1`, read
of any object (the site); `count_within` takes a zone too. A zone reaches
at no distance: it takes no `from`, `projection`, `direction`, `measure`
or walking profile, and exactly one of `radius`, `group` and `zone` is
stated. Each counterpart is located against the zone placed in its own
source:

- By its footprint (`PlanAreaService::measure_zone_area`): surely in
  where some of it is surely inside and none of it possibly outside,
  surely out where none of it is possibly inside, straddling otherwise.
  A footprint within the zone's accuracy of its boundary, or a
  tessellated one whose chord band reaches across it, straddles.
- A counterpart with no geometry, a declared bodiless one, or a body
  whose footprint encloses no area (a tree stated as a point or a
  vertical plane) is never read as outside for having no area inside: it
  is located by its placement point (`ObjectFrameService`), surely in or
  out where the point lies farther than the zone's accuracy from its
  boundary, straddling otherwise.
- A straddling counterpart, and one neither its footprint nor its
  placement locates (a body that could not be measured, such as an IFC
  product with no shape representation, whose extent is unknown), may or
  may not lie in the zone: it adds its value or nothing, as a straddling
  distance does, and the value cites why it could not be located.
- An unsupplied, unknown or unplaceable zone, a line zone, and a missing
  plan-area service (or object-frame service, where a placement is read)
  leave the value not evaluated, never zero.

A parcel holding three trees, with a fourth straddling its boundary,
counts 3 to 4 trees, and their values 2, 3 and 4 with the fourth's 5 sum
to 9 to 14.

A measured value without a dimension, such as a count, is a plain
number. Known only to an interval, it is a `measured` value without a
`dimension`:

```json
{"type": "measured", "value": {"lower": 2, "upper": 3}}
```

### Measured by built-in code

Some measured values reuse a capability's own measurement, such as a
distance in a mode or a clear width with its deductions, so the value and
the capability never disagree. They are measured by trusted built-in code
(`MeasuredProvider`) that a host registers with the capabilities:
`CapabilityRegistry::register_measured` refuses a name the registry does
not list, one the engine measures itself, and one another provider
measures. A run installs the providers. `CapabilityRegistry::install_measured`
installs them for `axioval_engine::measured_value` outside a run. Reading
a name no provider measures leaves the object not evaluated: a missing
service, never a value.

### Exactness of built-in measurements

A provider states each value's exactness ([Stated rather than
measured](#stated-rather-than-measured) explains the variants) from the
evidence it measured from, never from the value. Every provider
(`CapabilityRegistry::measured_providers` lists them) is held to
approximate evidence by a test that `axioval-rules`'
`tests/measured_exactness.rs` names; a provider without one fails it. The
sites that cite a value exact:

| Provider | Exact when | The interval holds |
| --- | --- | --- |
| `distance`, `count_within` | every counterpart that may be the nearest (farthest) or may count was measured exactly (by zone: located against a zone stated exactly) | the undecided counterparts, as `distance` cites them (`Cited`) |
| `stated_length` | the property is stated exactly | nothing |
| `distance_to_feature` | the body, the nearest lines' ends and the roofs' edges are exact | rounding; a line that may be of the class and may lie nearer leaves it not evaluated |
| `sum_within`, `min_within`, `max_within`, `mean_within` | every counterpart that may count was measured (walking: walked, and both ends placed; by group: its membership cited; by zone: located against a zone stated exactly) exactly and states its value exactly | the undecided counterparts' values or nothing, summed and divided outward |
| `door_clear_width`, `door_clear_height`, `sill_height`, `threshold_step` | every extent, leaf and stated value read is exact | rounding of the differences, widened outward |
| `leaf_count`, `leaf_width`, `swings_into`, `hinged_leaves` | the leaves (stated, exact by contract) and every probe are exact | a total width summed outward |
| `swing_spaces` (members) | the leaves and every containment probe are exact (both exact by contract) | nothing |
| `connected_spaces` (members) | the hosts' declarations and the spaces' relationship evidence are exact (an inexact one is refused) | nothing |
| `zone_checks` (members) | every body read is stated exactly (an inexact one is refused), and the proximity service's contact evidence a support cites is exact | nothing; a distance to a free outline known only from below reaches up to infinity |
| `leaf_glazing` (members) | the leaves are stated, and the body is the door's exact shape on axes the coordinate axes hold | the chord deviation and a projection's rounding, as the band of the glazed outline and of the body's height |
| `limit_row`, `limited_values` (members) | every key, extent, leaf and stated value read is exact; a sill height or step cites its floor's extent on its own item | rounding of the differences, widened outward; a member area with undecided members, from its lower end up |
| `space_connections` (members) | the relationship evidence of every link and element read is exact (refused otherwise, which leaves the link undecided) | nothing |
| `profile_dimension`, `profile_slope`, `section_area`, `section_modulus` | every dimension the formula reads is stated | rounding, π included; an unset radius widens the value and makes it inexact |
| `flight_*`, `landing_*`, `stair_rise`, `end_width`, `walking_line_turns` | the flight's, run's or landing's evidence is exact | rounding of derived positions |
| `steps`, `runs`, `handrails` (members) | the flight's, runs' and landings' evidence is (handrails never are) | rounding |
| `flight_sides` (members) | the flight or ramp, and every body that may stand along the side, is known exactly | what may stand there beside what surely does; undecided where only that gives a value |
| `guard_edges` (members) | every body that may stand at the stretch, and the surface, is known exactly | what may stand there beside what surely does; undecided where only that gives a value |
| `barrier_openings`, `footholds`, `underside_gaps`, `surface_distances` (members) | the bodies of the object and of every surface are known exactly | the bodies' deviations; for openings also what bars set off from one another leave open |
| `plan_diameter`, `well_*`, `centre_line_distance`, `edge_curves`, `recesses`, `end_walls`, `exit_pairs` | the plan-span, section or extent evidence (and for the centre line its rectangle and side distances) is exact | differences rounded outward; the centre line's walls that may lie nearer |
| `travel_distance` | walked with exact evidence | the possible exits, as `escape-route` cites them (`Cited`) |
| `free_placements` (members) | a placement is surely found (exact witness and support by contract) | nothing; an open search's placement is never exact |
| `distance_rows` (members) | every measurement the bounding destination's distance rests on is exact, and so is what qualified it (storeys, direct access) | the destinations that might qualify, down to zero for one unmeasured; up to infinity where no sure destination bounds it |
| `route_verdicts` (members) | the snapshot and every width a block rests on are exact | nothing; a width known only as an interval decides only where it cannot change the verdict |
| `route_legs` (members) | the walk is | nothing: a door's leaf nobody measured leaves its `entrance_width` an interval, and an undecided target `one_way` |
| `passing_routes` (members) | the walk is; one not known is listed as uncertain | nothing |
| `bends` (members) | always: an axis that is not exact is refused | nothing |
| `body_quality` (members) | the mesh is the body's exact shape | what faces drawn in chords leave open |
| `embedded_stretches` (members) | the other object's body is | its deviation, more where the axis meets it at a flat angle |
| `facing_gaps` (members) | both bodies are | both bodies' deviations |
| `water_basins` (members) | every body named is | the bodies' deviation over the water's area and round its edge |
| `strike_places` (members) | every body is | a thousandth of a face or an edge, and the bodies' deviation |
| `window_views` (members) | the space, its windows and the obstacles are | the bodies' deviation |
| `layer_junctions` (members) | both bodies are | both bodies' deviations |
| `reached_spaces` (members) | always; a door known only roughly refuses the list | `doors` is a range where a shorter way may be open |
| `farthest_distance`, `farthest_place` (members) | every footprint read is | twice the greatest deviation; round `blockers` also half the spacing of the places a way may end at |
| `joined_outline` (members), `centroid`, `centre_distance` | every footprint or body read is | what the greatest deviation can move each measure by |
| `ladder_rungs`, `member_ends` (members) | every body read is, and so the axis | the deviations of the bodies a length lies between |
| `overhangs` (members) | both outlines are, and the zone is stated exactly | both outlines' deviations, the zone's accuracy, and more on a slanting edge |
| `terrain_distances` (members) | the body is exact and the terrain's accuracy is zero | the terrain's accuracy, and the body's deviation along the steepest ground |
| `volume_between`, `volume_below_ground`, `volume_above_ground`, `earthwork_volume` | the body is and the terrain's accuracy is zero | what the body's volume is known within, and the terrain's accuracy over its footprint |
| `view_angle` | the space and its windows are | a ten-thousandth of a radian, and the bodies' deviation |
| `sky_share` | never | the part of the floor left open, at most a hundredth unless many bodies stand outside |
| `escape_verdicts` (members) | every walk, area and width an answer rests on is exact (a walk over a tessellation decides nothing) | nothing |
| `circulation_verdicts` (members) | the circulation map and every placement an answer rests on are exact (a map on inexact evidence decides nothing) | nothing |
| `clearance_checks` (members) | the component's placement, extents and every service answer a finding rests on are exact | the volume's positions, from the union to the common part |
| `allocations`, `compositions` (members, of the project) | every key, relationship and area read is exact (an approximate relationship answer is refused) | the objects that may still belong to a row, counted from those surely assigned |
| `free_floor_fit` (members) | the fit is found, or proven absent on exact evidence (the proof, the merged spaces, the swings and the entrances read) | nothing; an open search is never exact |
| `rectangle_side`, `obstruction_count`, `axes_within` | the rectangles and every obstacle measured are exact | the undecided obstacles |
| `band_uncovered_area`, `parallel_pairs` | every pair and area is exact and every member was read | the possible bands |
| `reach_overlaps` (members) | the radii, the placements and the elevations compared are exact | rounding |
| `line_spacing` (members) | the object's and the members' directional extents are exact | rounding |
| `alignment_elements` (members) | every station is a point (the service reads stated parameters exactly) | rounding |
| `alignment_pieces` (members) | every law read is | what a law's certified rate bounds between the ends of a piece |
| `alignment_crossings`, `alignment_spacing` (members) | both centrelines are | a millionth of a metre at a crossing, a tenth of a millimetre for a distance |
| `sections_along` (members) | the body is | a hundredth of a millimetre, and the body's deviation |
| `sight_field_bodies` (members) | every body looked for is | a millimetre, and the body's deviation |
| `sight_distances` (members) | the sight distance is a point, the range | the search for the least distance |
| `body_station`, `alignment_distances` (members) | every end of the bodies is a point, which a search for a foot practically never finds | the deviation of a tessellated body and the search |
| `roof_features` (members) | the body's edges (and a level's placement) are exact | rounding |
| `level_rise`, `prevailing_rise`, `prevailing_elevation` | the heights' or extent's evidence is exact (points decide the prevailing value, as `level-spacing` decides it) | rounding |
| `shelf_length`, `shelf_clear_height` | always: the linear-quantity service refuses inexact evidence | nothing |
| `levels_above`, `levels_below`, `storey_end` | always: counted over stated elevations, which the property service answers exactly | nothing |
| `contact_area`, `contact_gap`, `contact_share` | the contact service's evidence is: always for exact bodies, never for bodies whose coordinates rounded, far out (#523) or before they were written (#510); a curved body is refused | the share's division, rounded outward; the bodies' rounding; the contact undecided candidates may add |
| `undecided_count` | always: counted over the selection | nothing |
| `cover` | the face distances are (a host is exact or refused; a tessellated body's are not) | the body's chord deviation |
| `height_above_surface` | always: the proximity service refuses tessellated bodies | the clipping's rounding, sixteen ulps of the largest coordinate |
| `grid_distance` | the centre of the footprint is, or the placement is asked for | the rounding of the source's coordinates, larger where a grid stands far from the origin |
| `network_volume`, `network_length`, `network_sum`, `network_count` | every connection on a way to an end has a decided direction, every end and counting element is decided, and every value read is exact | the sums' rounding, outward |
| `fall_in_flow` | always: the object-frame service refuses inexact placements | the arithmetic's rounding, eight ulps of the quotient outward |
| `undrained_area`, `drainage_path` | the surface and every outlet are exact, every face's fate is decided and every outlet selected surely; the path also needs its bounds to meet | the areas' sums rounded outward; a flow within 1e-12 of an edge's direction runs along it |
| `envelope_area`, `envelope_volume`, `compactness` | every face is of its element's exact shape, wholly outside and surely in the direction asked, and the selection decides every element | the sums and the quotient rounded outward; the enclosed volume by its rounding and a nanometre's seam along every edge |
| `zone_inside_area`, `zone_outside_area`, `zone_distance`, `zone_area`, `zone_footprint_area`, `zone_floor_area`, `zone_neighbours` (members) | the zone (and a neighbour) is stated in the model's coordinates with no tolerance, every footprint (or line distance) is exact and the selection decides every element | the zone's area and the sums rounded outward |
| `zone_value`, `zone_length`, `zone_angle` | always: the value is the zone's statement | an angle stated in degrees, converted to radians and rounded outward |
| `setback_depth`, `setback_area`, `setback_outside_area`, `setback_overlap_area` | the wall's height above the terrain is exact (a terrain stated with no tolerance), every roof surely stands over the wall or surely not, the faces are of the wall's exact shape, the zone is stated exactly and every compared wall is surely compared | the depth's arithmetic rounded outward; the swept polygons as the overlay rounds them |
| `scan_deviation`, `scan_coverage`, `scan_distance`, `scan_flatness`, `scan_lean` | never: every point has an error | the scan's accuracy, the gaps between its points and the body's chord deviation |
| `azimuth`, `tilt`, `obstruction_angle` | the outward faces are of the object's exact shape (and true north is stated exactly); for the obstruction angle also every obstacle is measured exactly and none is undecided | the hull over the faces' normal boxes, rounded outward; 1e-9 rad around the elevation; undecided obstacles raise only the upper bound |
| `stack_distance`, `stack_prevailing`, `body_extent`, `plan_area`, `triangle_count` | every extent, frame, area or count is exact (for `stack_prevailing`, the prevailing pair's) | rounding |
| `counterpart_uncovered_share`, `counterpart_uncovered`, `counterpart_whole` | every evidence is exact and every counterpart that may cover was read | the undecided cover, as `counterpart-coverage` cites it (`Cited`) |
| `counterpart_covering`, `counterpart_infill` | always: counted over what was read | the undecided cover, or whether the infill applies |
| `effective_area`, `effective_covered`, `effective_share`, `effective_capacity` | the area's, the coverage's or the sum's evidence is exact (a stated value is) | the undecided cover or contributions (`Cited`) |
| `effective_reaching`, `effective_unread`, `effective_missing`, `effective_ranges` | always: counted over what was read; a missing value as exactly as its absence was read | nothing |
| `coordinate_*`, `map_*` | always: coordinate systems are exact by contract | the arithmetic's rounding, widened by a bound on it |
| `opening_area`, `opening_count`, `opening_section_area`, `middle_face_area`, `opening_placements` | the body facts read are exact (they are, unless a source cites an estimate) | a sum of areas widened by its rounding; a single area's own arithmetic is not widened, which the capability's rounding allowance covers |
| missing-tactile and other defect counts | every finding's evidence is exact and nothing is open | the open checks |

The engine's own values follow the service's evidence the same way; a
`boundary_area`, a total `plan_overlap`, a `boundary_gap` total and the
space shares sum and divide outward, and `bottom_above_level` subtracts
outward.

### Angles between objects

`angle_to`, `skew` and `bearing` measure an object against other objects
or a reference direction. Every value is an angle in radians, rounded
outward.

- `angle_to;path=<steps>` (`between=axis`, the default) is the acute angle
  in plan between the long axes of the object's footprint and of each
  object the path reaches, in `[0, π/2]`. The long axes are those of each
  footprint's least-area rectangle, the axes `parking-bay` and
  `wall-spacing` judge, so the measured angle and a capability's
  alignment agree.
- `between=face_normal` measures between the top faces' normals instead,
  each turned to look up, in `[0, π]`: the hull over every pair of pieces,
  at most 250 000 pairs.
- `skew;path=<steps>` is how far the long axis is from square to the
  reached objects' long axes, `π/2` less their angle: a pier's skew to the
  deck it carries.

The path is written and walked as for `bottom_above_level`. Several
objects reached give the hull over them; none reached is an exact
absence. A footprint without a long axis of its own leaves the object not
evaluated: a square, a tie between least-area orientations, or a
tessellation, whose orientation is unproven.

`bearing;axis=…` is the plan bearing of an axis, clockwise from north:

- `own_x` or `own_y` is the placement's axis projected to plan, its
  midpoint in `[0, 2π)`;
- `long` is the footprint's long axis, which has no direction, its
  midpoint in `[0, π)`.

`reference=project_north`, the default, is the plan y axis.
`reference=true_north` is north as the source's coordinate system states
it, and a source stating none leaves the object not evaluated.

`axioval_engine::measured_value` reads one measured value of one object
with a run's services, outside a run, for a host previewing a value or a
test comparing it with a capability's judgement.

### Stairs and ramps

`flight_rise` and `flight_width` are a stair flight's rise and width,
`walking_line_turns` whether it turns (1) or is straight (0), and
`stair_rise` a whole stair's rise from its lowest flight's base to its
highest flight's top. The rise reaches the floor the flight leads to; where
that cannot be told, both are intervals from the measured rise up to 0.5 m
more, and the locator ends in `last-riser-to=unknown`. `landing_depth`, `landing_width` and
`landing_clear_width` (between two heights above it, among the `obstacles`)
are the landing at an `end` (`bottom` or `top`, a ramp's with `of=ramp`)
among the objects of the `landing` kinds, none when none carries one;
`landing_count` is 1 or 0, and `end_width` the width such a landing is
compared with (the flight's, or a turning flight's tread meeting it).

The checks that are fixed-size searches count what they find:
`obstructed_end_spaces`, `landing_door_conflicts` (with `swing=yes` doors
swinging over too), `missing_tactile_strips` (on a whole stair's flights
with `within`, the path to it), `handrail_breaks` across a whole stair's or
a ramp's landings, and `rails_over_surfaces`. Each sums the items of the
search's list (`end_spaces`, `landing_doors` and `landing_swings`,
`rail_continuity`, `rail_obstructions`, below) with the sizes and kinds the
value states: an item found is a sure defect, one left undecided a
possible one, so the count is an interval from what was found to what was
found or left open, and `= 0` holds, fails or is not evaluated exactly as
the check does. `run_count` is how many sloped runs the service measures
of a ramp, cited as the service cites them. They are measured through the walking-surface
service as `stair-geometry` and `ramp-geometry` measure them, each a
flight measured first; the steps, runs and handrails are measured members
(below). Headroom, the clearance below and the clear width are
[clearances](#clearances).

### Plan spans

`centre_line_distance` is how far the centre line of a footprint's
least-area rectangle (`centre_line` `long`, `short` or `against-wall`) lies
from the nearest wall of the `walls` kinds beside it, square to it, within
`reach` and with the strip narrowed by `inset`: the nearer of the two
sides, or with `side=farther` the farther (every side has its wall within
it). Its interval runs from every wall that may lie there to the nearest
sure one, just past `reach` where a wall may but need not lie, and it is
none where none may. `plan_diameter` is the footprint's longest diagonal.
A light well's stacked spaces (the `members` path) give
`well_section_area` and `well_section_width` (the shared section, the
width none for an empty one), `well_height` and `well_gap`, the largest
gap between consecutive spaces. Recesses, corridor end walls and exit pairs
are measured members (below). Each is measured as `centre-line-distance`,
`exit-separation`, `recess-width`, `light-well` and
`corridor-end-openings` measure it, and expressions over them reach those
capabilities' verdicts on their fixtures (a recess whose depth straddles a
row boundary but is wide enough under either row passes as an expression,
where the capability leaves it open).

### Searches

Searches that must stay algorithms answer values the decision is taken
over. `travel_distance` is the longest walk from a start (`start`
`farthest-point`, or each of the `doors` of the `door_kinds`) to the
nearest exit (the `exits` path, of the `kinds`), along a walking profile
(`walking_height`, `walking_step`), walked exactly as `escape-route` walks
it: from the sure starts' least walk to every start's greatest, at most
`f64::MAX` where a walk is unbounded, and none where the space has no exit
or a start reaches none; walked with exact evidence, it is cited exact, as
`escape-route` cites it. "At most 20 m for offices, 35 m for labs" is one
expression rule per use row (or one `if`), and reaches `escape-route`'s
verdicts on its fixtures. Multiplied sections, common paths, compartments
and passages stay in the capability.

Whether a shape fits is `count` of the measured `free_placements` at least
1: the free-space service searches exactly as `free-floor-circle` and
`free-floor-rectangle` do, with their obstacles, band, merged spaces, door
swings and entrance path, and a search the selections leave open is one
undecided member, so the count straddles 1 and the fit is not evaluated.
Both lists and both capabilities' templates read one search
(`free_floor::Search::place`), which answers found, proven absent or open
with its reason; `free_floor_fit` is its answer under the capabilities' own
parameter names.

### Measured members

Some measurements are many per object: a flight's steps, a ramp's runs, the
rails along either. An aggregate over a measured member list ranges over
them ([Expressions](./expressions.md#aggregates)); its `value` reads each
member's fields in `axioval:member` (`axioval_ir::MEMBER_SET`). The lists,
`axioval_ir::measured::MEASURED_MEMBERS`, are written like measured values
and declare their parameters and typed fields:

| List | Members | Fields |
| --- | --- | --- |
| `steps` (`walking_line_offset`) | one per riser of a flight, bottom to top | `riser`, `going`, `step_length` (`2r + g`), `nosing`, `winder_angle`, `winder_rounding`, `open_riser`; `start_x` … `end_z`, `length` of its nosing, `key` |
| `runs` (`landing`) | a ramp's sloped runs, lowest first | `run`, `slope`, `length`, `rise`, `width`, and with `landing` `bottom_landing`, `top_landing` and their `_depth` and `_width`; `start_x` … `end_z` of its middle |
| `flight_sides` (`barriers`, `landings`, `barrier_gap`, `platform_gap`, `landing_gap`, `landing_width`, `barrier_opening`, `of`, `walking_line_offset`) | each side of a flight, or of each run of a ramp ([Sides of a flight](#sides-of-a-flight)) | `run`, `left`, `guarded_height`, `barrier_share`, `tallest_barrier`, `tallest`, `partial_height`, `landing_fall`, and where it lies: `start_x` to `end_z`, `length`, `key` |
| `handrails` (`rails`, `reach_across`, `reach_above`, `level_over`, `from`, `of`) | each rail along a flight or each run of a ramp | `run`, `left`, `right`, `height_lowest`, `height_highest`, `extension_bottom`, `extension_top`, `bottom_rise`, `top_rise`, `first_on_side`, `last_on_side`, `gap_after` |
| `face_pieces` (`face`, `direction`, `tolerance`) | the planar or smooth pieces of a face of the body, as the vertical-extent service lists them; with `face=facing`, a piece whose facing is undecided is a possible member | `slope`, `area`, `gradient_direction` |
| `edge_curves` (`chord`, `corner`) | the edges of a footprint that curve, each with its tightest curve to either side (below) | `side` (`inner` for the inside of a bend, `outer`), `radius`, `length` of the whole edge, `place`; `start_x`, `start_y`, `end_x`, `end_y`, `key` |
| `recesses` (`requirements`) | the pockets between a footprint's boundary and its convex hull | `place`, `width`, `depth`, and with `requirements` the first row whose depth range holds the recess (`row`, `null` for none, undecided where the depth straddles a row's bound) and the width it requires (`required`) |
| `wall_spacing` (every `wall-spacing` parameter under its own name) | what `wall-spacing` judges of a storey | `close`, `distance`, `apart`, `pair` (a pair surely parallel and facing); `doubt`, `spacing` (undecided, why some pair may stand closer); `cover`, `uncovered` (undecided for why it cannot be measured), `what`, `unknown`, `related` (a footprint) |
| `well_gaps` (`members`) | each pair of consecutive spaces of a light well, ordered by their bottoms | `gap` (none below zero), `below`, `above`, `members` |
| `well_requirements` (`members`, `requirements`) | one item: the plan section a light well's spaces share and the row of `requirements` its height selects | `count`, `area` (`null` for no shared section), `width`, `height`, `row`, `required_area`, `required_width`, `members` |
| `centre_line_sides` (`walls`, `centre_line`, `sides`, `reach`, `inset`) | each side of the centre line a `centre-line-distance` rule judges, or the nearer of the two | `label`, `distance` (from every wall that may lie there to the nearest sure one, or just past `reach`; `null` for none within it), `lower`, `sure`, `wall` |
| `sight_view` (`targets`, `blockers`, `eye_height`, `radius`) | one item: the targets within the radius in view from an eye above the component, as `component-visibility` sees them | `visible` (from those surely in view to every one that may be), `sure`, `hidden`, `seen`, `found`, `within`, `undecided` |
| `containment_counts` (every `containment` parameter under its own name, `selection`; of the project) | each outer element's count where the rule bounds counts, and each object `containment` leaves open beyond its inner elements | `count_checked`, `object`, `count`, `held`, `may`, `related`; `open_checked`, `open` (undecided for why), `reason` |
| `containment_items` (the same arguments) | what `containment` reads of an inner element, ordered as it reported what it left open | `orphan_checked`, `orphan` (undecided for why), `orphan_words`; `band_checked`, `distance` (undecided for why it could not be measured), `low`, `high`, `below_words`, `above_words`, `straddle_words`, `related`; `open_checked`, `open` |
| `coordinate_differences` (`reference`, `length`, `angle`, `scale`, `require_map`), of a source | each statement in which the source's coordinate system departs from the reference's, or cannot be compared, then the georeference ([Coordinate systems](#coordinate-systems)) | `found`, `finding`, `recorded` |
| `end_walls` (`corridor`, `kinds`) | the walls the ends of the corridors an opening faces run into | `gap`, `facing` |
| `exit_pairs` (`exits`, `kinds`, `between`) | every pair of a space's exits | `separation` |
| `exit_separation` (every `exit-separation` parameter under its own name) | an item counting a space's exits (with `minimum_exits`) and one with the separation of their pairs, as `exit-separation` measures them | `counted`, `exits`, `sure`, `possible`, `relation`, `undecided`, `named`; `separated`, `separation` (the greatest or least pair, `null` where none is measured), `required` (an interval over both shares where the flag is unknown), `short`, `undecided_fail`, `undecided_pass`, `open`, `requirement`, `failed`, `related` |
| `name_sequence` (every `name-sequence` parameter under its own name) | the members an anchor reaches, in order, as `name-sequence` reads them | `member`, `shown`, `set`, `whole`, `value` (`null` where it states none), `previous` (`null` for the first), `expected`, `above`, `below` |
| `numbering` (every `numbering-consistency` parameter under its own name, `selection`) | what `numbering-consistency` judges of an object's number among those of its scope | `unread`, `number` (refused, for why it cannot be read), `prefixed`, `lead`, `departs`, `stepped`, `step`, `fillable`, `shown`, `below`, `missing`, `related` |
| `free_placements` (`shape`, `diameter`, `width`, `length`, `height`, `obstacles`, `band_from`, `band_to`, `merge`, `swings`, `entrance_width`, `access`, `doors`, `openings`) | a placement of the shape on a space's free floor: one found, none possible, or one undecided | none |
| `distance_rows` (every parameter of `space-distance` under its own name) | one item per row of `distances` whose `from` picks the space, in the table's order | `row`, `nearest` (from every destination that might qualify to the sure ones, infinite where nothing bounds it; undecided where the destinations cannot be listed), `minimum`, `maximum`, `above_words`, `above_related`, `below_words`, `below_related`, `open_words`, `reason` |
| `allocations` (every parameter of `table-allocation` under its own name, `selection`), of the project | one item per extra object, object or group left open, and per row of a group its count and, apart, its summed area, each naming where its outcome goes (`at`) | `at`, `extra`, `keys`, `open`, `name`, `place`, `related`, `found`, `count`, `empty`, `open_count`, `sum`, `low`, `high`, `required`, `more`, `reason` |
| `clearance_checks` (every parameter of `component-clearance` under its own name) | one item per side and question `component-clearance` asks, in its order, or one for every side under `quantifier` `any` | `label`, `met` (undecided with why where the positions or selections leave it open), `words`, `related`, `reason` |
| `route_verdicts` (every parameter of `accessible-route` under its own name, `selection`) | one item per destination: whether some start reaches it, as `accessible-route` walks it | `reached` (undecided with why), `words`, `related`, `reason` |
| `route_legs` (`to`, `doors`, `door_path`, `stairs`, `ramps`, `stair_length`, `turn`, `walking_height`, `walking_step`) | the legs of the shortest walk out of a space ([The legs of a walked route](#the-legs-of-a-walked-route)) | `route`, `leg`, `last`, `object`, `own`, `climbs`, `entrance`, `entrance_width`, `length`, `walked`, `one_way`, `width`, `step`, `rise`, `slope`, `turn`, `start_x` … `end_z` |
| `passing_routes` (`from` and those of `route_legs`) | the walks of other spaces that lead over or through the object ([The legs of a walked route](#the-legs-of-a-walked-route)) | `start`, `route`, `leg`, `through`, `walked` |
| `escape_verdicts` (every parameter of `escape-route` under its own name, `selection`), of each selected space | one item per answer the escape search gives about the space, and with the first space's, about a passage, a door on a route or a source, placed on it (`at`); the search runs once over every selected space | `at`, `met` (undecided with why), `words`, `related`, `reason` |
| `circulation_verdicts` (every parameter of `local-circulation` under its own name, `selection`), of each selected space | one item per answer the circulation search gives about the space or one of its components, placed on it (`at`); the search runs once over every selected space, and an answer about no one space comes with the first space's | `at`, `met` (undecided with why), `words`, `related`, `reason` |
| `compositions` (every parameter of `group-composition` under its own name, `selection`), of the project | one item per part every maximum matching leaves short or with a surplus, group no row matches, row no group matches, object no group reaches, and group or object left open | `at`, `open`, `unmatched`, `absent`, `ungrouped`, `keys`, `name`, `subject`, `filled`, `places`, `missing`, `found`, `surplus`, `unfit`, `entries`, `verb`, `via`, `related`, `reason` |
| `free_floor_fit` (`shape` and every parameter of `free-floor-circle` and `free-floor-rectangle` under its own name) | one item: whether the shape fits on the space's free floor, searched as the capabilities search it; a search refused for another reason than the selections refuses the list | `fits` (undecided where only what the selections cannot decide stands in its way), `related` (merged spaces and entrances), `unreached` (it fits where no path from an entrance reaches it) |
| `guard_edges` (`barrier_gap`, `platform_gap`, `landing_gap`, `landing_width`, `climb_distance`, `climb_side`, `measure_from` or `from_curb`, `climb_height`, `barrier_opening`, `barriers`, `landings`, `climbables`, `surfaces`) | the exposed edges of a walking surface, as the guard service samples them; with `surfaces`, measured together with the others in one request | `guarded_height`, `tallest_barrier`, `tallest`, `tallest_top`, `partial_height`, `barrier_share`, `landing_fall`, `nearest_gap`, `nearest_fall`, `nearest_width`, `nearest`, `climbable_height`, `climbable` |
| `barrier_openings` (`over`, `from`, `to`, `reach`, `overhang`) | the largest opening of each straight run of a railing or parapet ([Barriers and local distances](#barriers-and-local-distances)) | `sphere`, `width`, `height`, `run_length`, `place`; `x`, `y`, `z` of the middle of the opening; `start_x`, `start_y`, `end_x`, `end_y`, `key` of the run |
| `footholds` (`over`, `from`, `to`, `depth`, `clear`, `slope`, `reach`, `overhang`) | the parts of a railing or parapet to stand on | `height`, `height_highest`, `depth`, `length`, `slope`, `place`; `x`, `y`, `z` where it is deepest; `start_x` … `end_z`, `key` |
| `underside_gaps` (`over`, `from`, `to`, `support_width`, `bridge`, `reach`, `overhang`) | the gap beneath each straight run of a railing or parapet | `least`, `greatest`, `length`, `band_length`, `least_place`, `greatest_place`; `least_x` … `least_z`, `greatest_x` … `greatest_z`; `start_x`, `start_y`, `end_x`, `end_y` of the run |
| `surface_distances` (`surface`, `edge`, `from`, `to`) | one item: the vertical distance between two surfaces at every place both lie at | `least`, `greatest`, `area`, `band_area`, `uncovered_area`, `least_place`, `greatest_place`; `least_x` … `least_z`, `greatest_x` … `greatest_z` |
| `terrain_distances` (`terrain`, `edge`, `along`) | one item: how far a side of the object lies above the supplied terrain ([At every place](#at-every-place)) | `least`, `greatest`, `whole`, `least_x`, `least_y`, `greatest_x`, `greatest_y` |
| `guard_edges` (`barrier_gap`, `platform_gap`, `landing_gap`, `landing_width`, `climb_distance`, `climb_side`, `measure_from` or `from_curb`, `climb_height`, `barrier_opening`, `barriers`, `landings`, `climbables`, `surfaces`, `corner`) | the exposed edges of a walking surface, as the guard service samples them; with `surfaces`, measured together with the others in one request | `guarded_height`, `tallest_barrier`, `tallest`, `tallest_top`, `partial_height`, `barrier_share`, `landing_fall`, `nearest_gap`, `nearest_fall`, `nearest_width`, `nearest`, `climbable_height`, `climbable`; `start_x` … `end_z`, `length`, `key` |
| `axes_within` (`of`, `reach`) | the objects of the kinds named within reach of the footprint in plan | `angle`, `centre_angle` |
| `parking_bay` (every `parking-bay` parameter under its own name, `selection`) | what `parking-bay` judges of a bay, in its order | `counting`, `count`, `allowed`, `found_words`, `open_words`, `related`; `sized`, `size` (undecided for why it cannot be measured), `measured`, `low`, `high`, `suffix`, `doubtful`, `applies_why`, `later`; `judged`, `found`, `message` |
| `parallel_pairs` (`members`, `member_path`, `angle_tolerance`, `reach`) | the parallel pairs of members the object reaches, as `wall-spacing` pairs them | `distance` |
| `alignment_elements` (`layout`) | of an alignment: the elements of its plan or gradient line, in order ([Alignment elements](#alignment-elements)) | `index`, `kind`, `type`, `element`, `from`, `to`, `length`, `start_curvature`, `end_curvature`, `start_radius`, `end_radius` (not evaluated where straight), `radius` (`null` for a transition), `clothoid_parameter` (`null` but for a clothoid), `start_gradient`, `end_gradient` (`null` in plan) |
| `alignment_pieces` (`from`, `to`, `step`) | of an alignment: the stretches over which none of its laws changes ([An alignment piece by piece](#an-alignment-piece-by-piece)) | `index`, `from`, `to`, `length`; `curvature`, `gradient`, `vertical_curvature`, `cant`, `cant_ratio`, `height`, each with `_start` and `_end` |
| `alignment_crossings` (`with`, `from`, `to`) | where the alignment crosses others in plan ([Alignments beside one another](#alignments-beside-one-another)) | `other`, `station`, `other_station`, `angle`, `height`, `x`, `y` |
| `alignment_spacing` (`with`, `from`, `to`) | how far the alignment runs from each other one ([Alignments beside one another](#alignments-beside-one-another)) | `other`, `least`, `least_station`, `greatest`, `greatest_station` |
| `sections_along` (`alignment`, `from`, `to`, `inset`) | the object's body in every section along the alignment, one member a stretch ([Sections along an alignment](#sections-along-an-alignment)) | `along`, `start`, `end`, and for `width`, `height`, `area` and `underside`: `least_…`, `least_…_station`, `greatest_…`, `greatest_…_station` |
| `sight_field_bodies` (`with`, `bodies`, `back`, `reach`, `low`, `high`) | what stands in the sight field where the alignment crosses another ([Sight fields of crossings](#sight-fields-of-crossings)) | `body`, `along`, `station`, `eye_station`, `above` |
| `sight_distances` (`every`, `from`, `to` and the parameters of `available_sight_distance` but `station`) | of an alignment: the least sight distance over each stretch ([Sight distances along alignments](#sight-distances-along-alignments)) | `index`, `from`, `to`, `length`, `distance`, `ahead` |
| `alignment_distances` (`alignment`, `path`, `to`) | each other object, with the clear distance along the alignment between its body and the object's ([Alignments](#alignments)) | `distance` (positive ahead, negative behind, zero side by side), `beside`, `other` |
| `layers` (`spaces`) | an element's material layers as its source states them, inside first where the inside is decided ([Material layers](#material-layers)) | `layer`, `index`, `position` (not evaluated where the inside is not decided), `material` (`null` for none), `layer_name`, `layer_category`, `thickness`, `from_inside` (not evaluated where the inside is not decided), `ventilated`, `priority` |
| `zone_neighbours` (`zone` or `stands_in`, `kinds`) | the supplied areas beside a [context zone](./context-zones.md#neighbouring-zones), in the order supplied: sure where their stated boundaries share a stretch, uncertain where they only come within their accuracies | `zone`, `kind`, `area` |
| `reach_overlaps` (`counterparts`, `reach`, `elevation`, `elevation_property`) | each counterpart whose reach, the disc of the radius it states about its placement point, may overlap the object's in plan ([Overlapping reaches](./capabilities.md#overlapping-reaches)) | `counterpart`, `overlaps` (undecided where the radii, the selection or an unreadable value leave it open), `doubt` (why), `depth`, `difference` (of the two elevations; `null` where none is asked for), `rounding`, `reason` |
| `line_spacing` (`members`, `member_path`, `direction` or `along`, `together`, `gap`) | the members the object reaches along a straight line through it, its outline or its axis, ordered by station ([Spacing along a line](#spacing-along-a-line)) | `member`, `what`, `station`, `from`, `to`, `gap` (`null` on the first), `start_gap`, `end_gap` (`null` but on the first and the last), `first`, `last`, `x`, `y` |
| `bends` | the bends of a swept body ([Bends of a swept body](#bends-of-a-swept-body)) | `index`, `axis`, `radius`, `inside_radius`, `section_radius`, `angle`, `length`, `station`, `before`, `after`, `x`, `y`, `z` |
| `body_quality` | whether the body is closed and in one piece ([Stacks, shelving, extents and meshes](#stacks-shelving-extents-and-meshes)) | `closed`, `open_edges`, `pieces`, `crossings`, `flat_faces` |
| `embedded_stretches` (`in`) | the stretches of a member's axis inside other objects and outside them ([A member inside and beside others](#a-member-inside-and-beside-others)) | `other`, `inside`, `axis`, `length`, `before`, `after`, `reach`, `first`, `last`, `start_x` … `end_z` |
| `facing_gaps` (`to`, `reach`, `from`) | how far apart the object and others stand where they face each other ([Gaps between facing faces](#gaps-between-facing-faces)) | `other`, `least`, `greatest`, `length`, `area`, `x`, `y`, `z` |
| `water_basins` (`with`, `level`, `joint`) | the water standing on the object with what stands round it ([Water a surface holds](#water-a-surface-holds)) | `volume`, `depth`, `level`, `area`, `runs_over`, `x`, `y` |
| `strike_places` (`terminals`, `others`, `radius` or `angle`, `ground`) | what of the object's surface the air terminals leave open to lightning ([Places lightning may strike](#places-lightning-may-strike)) | `part`, `area`, `length`, `x`, `y`, `z` |
| `window_views` (`windows`, `obstacles`, `height`) | the windows of a space and how far off what stands before them is ([Views through windows](#views-through-windows)) | `window`, `distance`, `nearest` |
| `layer_junctions` (`with`, `layer`, `whole`, `joint`, `reach`) | whether chosen layers of the element run on into each element it meets ([Layers where elements meet](#layers-where-elements-meet)) | `other`, `layer`, `other_layer`, `touches`, `gap`, `length`, `junction` |
| `reached_spaces` (`through`, `spaces`, `stop`, `path`, `from`, `storey`) | the spaces one gets to from the object through doors and openings ([Spaces reached through doors](#spaces-reached-through-doors)) | `space`, `doors`, `last`, `stops`, `storeys` |
| `farthest_place` (`from`, `blockers`) | the place of the object's footprint farthest from the nearest of others ([The farthest place of a room](#the-farthest-place-of-a-room)) | `distance`, `x`, `y` |
| `joined_outline` (`of`, `path`) | what several objects measure as one ([Several objects as one](#several-objects-as-one)) | `length`, `width`, `diagonal`, `perimeter`, `outer_area`, `convex_area`, `pieces`, `bottom`, `top`, `height` |
| `ladder_rungs` (`pieces`) | the rungs of a ladder from below ([Rungs of a ladder](#rungs-of-a-ladder)) | `rung`, `height`, `spacing`, `clear_width`, `depth`, `above`, `last`, `x`, `y`, `z` |
| `member_ends` (`with`, `along`, `reach`) | both ends of a wall, beam, barrier or pipe ([Ends of a member](#ends-of-a-member)) | `end`, `ahead`, `ahead_gap`, `beside`, `beside_gap`, `free`, `slope`, `x`, `y`, `z` |
| `overhangs` (`over` or `zone` or `stands_in`, `reference`) | how far the object reaches beyond each side of others or a zone ([How far it reaches beyond a side](#how-far-it-reaches-beyond-a-side)) | `least`, `greatest`, `along`, `beyond`, `azimuth`, `start_x`, `start_y`, `end_x`, `end_y` |
| `roof_features` (`feature`, `tolerance`, `level_path`) | the lines where a roof body's upper faces meet or end, classified ([Roof feature lines](#roof-feature-lines)) | `feature` (undecided where it cannot be told), `what`, `length`, `low`, `high` |
| `swing_spaces` (`path`, `kinds`) | the spaces a door opens onto, probed as `door-swing` probes them | `into`, `away` |
| `connected_spaces` (`host_path`, `host_selector`, `external_property`, `space_path`, `space_selector`) | one item: an element's host walls and their exposure, how many spaces it relates to against how many the exposure needs, and whether the derived adjacency places them on the faces it needs, as `opening-spaces` reads them | `relates`, `count`, `possible`, `expected`, `known`, `sides`, `placed`, `wall`, `hosts`, `requirement`, `related` |
| `zone_checks` (every `opening-zone` parameter by its own name, `openings`) | what `opening-zone` checks of an opening in each host its path reaches, in its order, host by host: the placement, the allowed zone it misses least, each row of `dimensions`, each requirement on the supports, and the nearest other opening closer than `opening_spacing` | `check`, `placed`, `host`, `inside`, `outside`, `end`, `edge`, `bottom`, `top`, `far_open`, `zone`, `needed`, `distance`, `minimum`, `maximum`, `slack`, `words`, `required`, `label`, `open`, `fails`, `message`, `spacing`, `related`, `reason` and the words findings show |
| `leaf_glazing` | one item per leaf of a door or window, in its source's order: the glazed area (the body's items styled as or associated with a transparent or glass material, each assigned to the leaf whose extent along the door's width holds it, projected onto the leaf's plane) and the leaf's area (its width times the body's height); undecided for a leaf an item it cannot tell apart from the frame, or assign to one leaf, reaches into | `leaf`, `glazed_area`, `leaf_area`, `ratio` |
| `limit_row` (`limits`, `key_1`…`key_4` and their paths, `pair_key`, `case_sensitive`) | one item: the row of `limits` the object's keys select, as `keyed-limit` selects it, or that none matches; refused where the keys cannot decide it or rows tie | `listed`, `row`, `keys`, `related` |
| `limited_values` (the row's arguments, `quantity` and every parameter a quantity reads) | what the row bounds, with its bounds: one value of the object, the sill height above each floor beside a window, the glazing ratio of each leaf of a door (`glazing_ratio_per` `leaf`), or the step onto each floor a side of a door may step onto; none where no row with a bound applies | `what`, `unit`, `value`, `row`, `keys`, `minimum`, `maximum`, `side`, `sure`, `named`, `related` |
| `space_connections` (`connections`, `access_path`, `door_selector`, `opening_selector`, `space_selector`) | each requirement of each row of `connections` whose `from` picks the space, its access then its exit, as `space-connection` reads them | `row`, `access`, `required`, `kind`, `via`, `links`, `linked`, `related` |
| `opening_placements` (`host_path`, `hosts`, `length_axis`, `height_axis`, `zone`, `minimum`) | an opening's placement in each host its path reaches, as `opening-zone` places it, from its measured void, and its host from its measured body, where either is no straight extrusion | `inside`, `end_distance`, `edge_distance`, `bottom_distance`, `top_distance` |
| `clearances` (`of`, `side`, `obstacles`) | the headroom above a flight or ramp, or the clearance below it over the floors of the spaces `obstacles` names: one item | `clearance` (`null` where nothing governs it), `governing`, `noun` |
| `landings` (`of`, `walking_line_offset`, `landing`) | the landing at each end of a flight, or at both ends of each of a ramp's runs | `label`, `noun`, `present`, `depth`, `width`, `carrier`, `carriers`, `walking`, `outermost`, `scale`; `x`, `y`, `z` of the middle of the line it begins at, stated where no landing is found too |
| `clear_widths` (`of`, `walking_line_offset`, `obstacles`, `band_from`, `band_to`, `landing`, `ends`, `stretch`) | the clear width of a flight and the landings at its ends, or of each of a ramp's runs | `label`, `above`, `width`, `governing`, `place`; `x`, `y`, `z` where it is narrowest, on the pitch line or at the landing's level |
| `handrail_stretches`, `rail_heights`, `rail_extensions`, `rail_gaps` (`of`, `walking_line_offset`, `rails`, `reach_across`, `reach_above`, `level_over`, `from`) | each stretch (a flight, or a ramp's run) and the sides its rails run along; each rail's height; each end extension of the handrail along a side and of each rail over the middle; each gap between consecutive pieces | `stretch`, `label`; `measured`, `sides`, `side`, `on_sides`, `width`; `rail`, `rails`, `lowest`, `highest`; `end`, `other`, `from`, `place`, `reach`, `rise`, `over_middle`, `x`, `y`; `pair`, `gap`, `start_x`, `start_y`, `end_x`, `end_y`; `scale` |
| `handrail_ends` (`walls`, `floors`, `posts`, `pieces`, `thickness`, `joint`, `reach`), of the rail itself | each end of the handrail ([Ends of a handrail](#ends-of-a-handrail)) | `x`, `y`, `z`, `direction_x` … `direction_z`; `ahead`, `ahead_kind`, `ahead_objects`; `nearest`, `nearest_kind`, `nearest_objects`; `wall`, `floor`, `post`, `piece`; `lower`, `doubt`, `key` |
| `end_spaces` (`of`, `obstacles`, `depth`, `width`, `height`), `landing_doors`, `landing_swings` (`of`, `landing`, `doors`, `height`), `rail_continuity` (`rails`, reaches, `tolerance`, `gap`), `rail_obstructions` (`rails`, `surfaces`, reaches) | one search per end, per landing, per broken side or per rail over a surface | `found`, `finding`, `objects`, `label` |
| `flights` (`walking_line_offset`) | the flight itself | `rise`, `width`, `scale`, `turning` |
| `tactile_strips` (`walking_line_offset`, `tactiles`, `offset`, `depth`, `stair`, `path`, `flights`) | one search per end of a flight | `found`, `finding`, `objects`, `label`, `intermediate` (the end lies between two of the stair's flights) |
| `stairs`, `stair_continuity`, `stair_clear_widths` (`walking_line_offset`, `path`, `flights`, …) | a whole stair: itself; each side broken across a landing between its flights; each flight's and intermediate landing's clear width | `rise`, `scale`, `missing`, `complete`; the search's fields; `width`, `owned`, `governing`, `owner` |

#### Where a member lies

A list whose members describe a place names its coordinates alike, in metres
and the coordinates of the model: `start_x`, `start_y`, `start_z` and `end_x`,
`end_y`, `end_z` for what runs from one point to another, `x`, `y`, `z` for a
point, and `length` where it has one. A list that knows a place in plan only
leaves the height out. A coordinate of a body known within a deviation is the
interval the true one lies in.

Where a value is as great at several places, such as the width between two
straight walls or the openings between equal bars, one of them is stated.

A member's number in its list is no name for it: the next delivery of the
model may list it elsewhere. `lastingKey` of the
[catalogue](./catalogue.md#keys-that-last) says which lists give their members
a `key` that lasts, and what it is made of. It is made of coordinates only, each
to the millimetre, never of the object or of an entity's number; it is unique
among the members of one object, so name the object beside it. Two deliveries
that differ by less than a micrometre give the same keys. Where a coordinate
lies that close to where one millimetre becomes the next (0.37 mm past a whole
one, off what models are drawn to), the key is not evaluated. A place moved by a
millimetre or more has another key, and so has a stretch that begins or ends
elsewhere because something else stands there now.

`barrier_openings` keeps the key of the run, not of the opening: which of many
equal gaps is the largest may change with a rounding. `footholds` keeps where the
foothold begins and ends, and `steps` the ends of the nosing. These three depend
on the parameters of the list as its members do, so compare keys of the same
request only.

The key of `guard_edges` needs `corner`, the angle in degrees above which a bend
of the outline ends an edge. Without it an edge runs on around corners, as it
always did, and begins wherever the outline of the export does. With it a
rectangular slab nothing stands at has four edges, and moving one side changes
the keys of that side and of the two it meets:

```json
{"kind": "aggregate", "function": "all",
 "over": {"kind": "measured", "name": "guard_edges;corner=30;…"},
 "value": {"kind": "or", "operands": [
   {"kind": "compare", "operator": "greaterThanOrEquals",
    "left": {"kind": "property", "propertySet": "axioval:member", "property": "guarded_height"},
    "right": {"kind": "literal", "value": {"type": "quantity", "value": 1.0, "unit": "m"}}},
   {"kind": "compare", "operator": "equals",
    "left": {"kind": "property", "propertySet": "axioval:member", "property": "key"},
    "right": {"kind": "literal", "value": {"type": "string", "value": "edge:0,0,3000/6000,0,3000"}}}]}}
```

An edge ends where a body comes within the gaps the list states, not where the
body itself ends: beside a railing 2 m long it is up to twice the greatest gap
longer.

#### Sides of a flight

`flight_sides` says of each side of a stair flight, or of each run of a ramp (`of=ramp`), what stands along it and how far it is down beside it. It is `guard_edges` for a slope: `barriers` names what guards, heights count from the pitch line straight below them, and `guarded_height` is the greatest height the barriers reach along the whole side.

A side runs straight through the ends of the nosings. It begins at the first nosing and ends where a straight flight meets the floor it leads to, or at the last nosing of a turning flight. A side without a length, as at a newel, is left out. A flight or run that fills no rectangle, such as one with a slanting side, is not evaluated.

A barrier counts up to `platform_gap` or `barrier_gap` beyond its end, the greater of both, as along a level edge. A side is open where its fall is too great and no barrier is high enough:

```json
{"kind": "aggregate", "function": "all",
 "over": {"kind": "measured", "name": "flight_sides;barriers=IfcWall,IfcRailing;landings=IfcSlab;barrier_gap=0.12;platform_gap=0.1;landing_gap=0.3;landing_width=0.3"},
 "value": {"kind": "or", "operands": [
   {"kind": "compare", "operator": "lessThanOrEquals",
    "left": {"kind": "coalesce", "operands": [
      {"kind": "property", "propertySet": "axioval:member", "property": "landing_fall"},
      {"kind": "literal", "value": {"type": "quantity", "value": 100.0, "unit": "m"}}]},
    "right": {"kind": "literal", "value": {"type": "quantity", "value": 1.0, "unit": "m"}}},
   {"kind": "compare", "operator": "greaterThanOrEquals",
    "left": {"kind": "coalesce", "operands": [
      {"kind": "property", "propertySet": "axioval:member", "property": "guarded_height"},
      {"kind": "literal", "value": {"type": "quantity", "value": 0.0, "unit": "m"}}]},
    "right": {"kind": "literal", "value": {"type": "quantity", "value": 0.9, "unit": "m"}}}]}}
```

A fall that is `null` is not a small one: no floor was found below, so the example takes it for 100 m.

#### Ends of a handrail

`handrail_ends` reads the body of the rail alone, so it answers the same for a
rail in one solid with its posts, one of several solids and one of several
objects (`pieces`). Parts up to `joint` apart are one; a part up to `thickness`
across is a rail. An end is where such a part goes on one way only:

- an end returned to the wall lies at the wall, not at the bend;
- a rail led down, or standing on a post at its very end, ends at the foot; a post
  the rail passes or runs past by more than `thickness` is no end but
  something an end may meet (`post`);
- a bracket up to 0.4 m long, and what rises from the rail, are no ends;
- a part wider than `thickness`, the corner of a panel say, an end beside a gap
  about as wide as `joint`, and a rounded end close to a post or baluster are
  uncertain members, with why in `doubt`.

`ahead` is measured on the line from the centre of the end in the direction it
points, `nearest`, `wall`, `floor`, `post` and `piece` from its end face in any
direction. Zero is touching or run into. `null` says that surely nothing lies within
`reach`; a role the list does not name, or an object without a measured body that
may stand there, leaves the distance not evaluated or an interval. A rail that is
bent or tapers where it ends points in no one direction. A rounded end is known to
half a `thickness`.

Where something branches off within twice `thickness` of an end that is not flat,
the end is an uncertain member, since a bend with a branch looks much alike. That
near a branch such an end is not found at all if it is thicker than the rail
behind it (a ball), if the rail is bent there, or if it reaches past the branch by
no more than `joint`. A bracket that near an end is taken for one.

"Every handrail end meets a wall, the floor or a post within 2 cm":

```json
{"kind": "aggregate", "function": "all",
 "over": {"kind": "measured", "name": "handrail_ends;walls=IfcWall;floors=IfcSlab,IfcStairFlight"},
 "value": {"kind": "and", "operands": [
   {"kind": "isDefined", "operand": {"kind": "property", "propertySet": "axioval:member", "property": "ahead"}},
   {"kind": "compare", "operator": "lessThanOrEquals",
    "left": {"kind": "property", "propertySet": "axioval:member", "property": "ahead"},
    "right": {"kind": "literal", "value": {"type": "quantity", "value": 0.02, "unit": "m"}}}]}}
```

The stair and ramp lists are what `stair-geometry` and `ramp-geometry`
judge item by item ([Capability templates](./templates.md)). A text field
(`label`, `carrier`) words the item as a message names it, and an objects
field (`governing`, `carriers`, `objects`) names the objects a finding on
the item relates; read in an expression, either is text, the objects'
identities joined by `, `. `scale` is the largest magnitude among the
positions measured, which the binary rounding of their coordinates grows
with. The runs' `slope_rounding` and the steps' `winder_rounding` are how
far the rounding of the lengths behind them may move the slope and the
angle ([What exact evidence means](#what-exact-evidence-means)). A search's item states `found` true with what it found
(`finding`), false, or undecided with why; a search over a selection that
leaves objects undecided treats them as possible finds. A list that names
the rule's selectors and lengths (`@landing_objects`) is measured once per
object, however many checks read it.

Step `j` climbs riser `j` onto tread `j`; its `going`, `nosing` and
`winder_angle` are measured from the tread below, so the first step and a
final riser have none (`null`), which an expression guards with
`isDefined` where it should skip them. A field the measurement cannot decide (an
unmeasured winder angle, whether a riser is closed, the order of pieces
lying beside one another) leaves an expression reading it not evaluated.
So does a rail that may reach over the middle of the walking surface or lie
wholly in either half: its `left`, `right`, `first_on_side`,
`last_on_side` and `gap_after` are undecided, never false or none. Only a
rail surely over the middle runs along neither side (`false`, and no gap).
A `runs` list without `landing` kinds leaves every landing field
undecided, its depth and width too.
Built-in code registered beside the capabilities measures each list
(`MeasuredProvider::member_lists`), never a package. An aggregate over a list cites the measurement the list comes from
(`MeasuredProvider::members_cited`), even when it lists none. A member states
whether the measurement it comes from is exact: its fields' evidence is
then exact, an interval holding only the rounding of exact arithmetic, as
the capability measuring it cites it.

`opening-zone`'s margins are one `none` over `opening_placements`: no
placement outside its host, or inside it nearer an end or edge than
`end_distance` and `edge_distance` (zero with `zone=web`, below which an
opening reaches into a flange) or farther from an edge than
`edge_distance_maximum`. A distance measured to a free outline from the
box an opening may lie in is a lower bound and is stated as the interval
up to the host's extent, so it passes but never finds; a placement that
may be below `minimum`, or a host among several whose body cannot be read,
states every field undecided, and an opening none of whose placements can
be read is not measured. These reach the capability's verdicts on every
margin fixture; spacing, zones, dimensions and supports relate an opening
to others and are not fields of one placement.

"Every riser at most 0.19 m, and risers within 5 mm of one another":

```json
{"kind": "and", "operands": [
  {"kind": "aggregate", "function": "all", "over": {"kind": "measured", "name": "steps"},
   "value": {"kind": "compare", "operator": "lessThanOrEquals",
     "left": {"kind": "round", "operand": {"kind": "property", "propertySet": "axioval:member", "property": "riser"},
              "step": {"kind": "literal", "value": {"type": "quantity", "value": 0.001, "unit": "m"}}},
     "right": {"kind": "literal", "value": {"type": "quantity", "value": 0.19, "unit": "m"}}}},
  {"kind": "compare", "operator": "lessThanOrEquals",
   "left": {"kind": "subtract",
     "left": {"kind": "aggregate", "function": "max", "over": {"kind": "measured", "name": "steps"},
              "value": {"kind": "property", "propertySet": "axioval:member", "property": "riser"}},
     "right": {"kind": "aggregate", "function": "min", "over": {"kind": "measured", "name": "steps"},
               "value": {"kind": "property", "propertySet": "axioval:member", "property": "riser"}}},
   "right": {"kind": "literal", "value": {"type": "quantity", "value": 0.005, "unit": "m"}}}]}
```

An exposed edge's fields leave out the thresholds a standard varies by
use: `guarded_height` is the greatest height such that barriers at least
that tall (within the gaps) cover the whole edge, and `landing_fall` the
least fall such that landings no deeper (wide and close enough) cover it.
The geometry adapter splits the outline of a surface, and of every opening in
it, into stretches along each of which the same bodies stand at the same
height, and lists each stretch as an edge of its own. So "every edge is
guarded" asks it of every stretch, and a stair arriving between two railings
needs none where it arrives. A landing is as wide as its top runs on from the
edge without a drop or rise of more than 0.25 m; across an opening no wider
than `landing_gap` the surface itself is the landing. A barrier is as high as
it is closed from the walking level up, across openings no wider than
`barrier_opening` (1.5 m unless stated), bodies standing on one another
together: neither the wall of the storey above nor a lintel guards an edge,
and with `barrier_opening=0.12` a handrail on posts does not either.
`horizontal-guard` finds an edge guarded exactly when `guarded_height`
reaches the barrier height and no `climbable_height` is low enough to
defeat it, or else, with barriers reaching at most half of it
(`barrier_share`), when `landing_fall` is within the fall allowed; an
expression over the edges states that per use class and reaches the
capability's verdicts on its fixtures.

Expressions over these values reach `stair-geometry`'s and
`ramp-geometry`'s verdicts on their fixtures, check by check: risers,
goings, step lengths, the riser count and spread, the rise, the width,
landings, winders, open risers, ramp slope limits and spread, handrail
heights, extensions, gaps and sides.

### Material layers

U-values and layer rules read a wall's, roof's or slab's material layers
in order from the inside out: the minimum insulation thickness, the
vapour barrier on the warm side, `U = 1 / (Rsi + Σ d/λ + Rse)`. The
member list `layers;spaces=<kinds>` lists them as the element's source
states them (`MaterialLayerServiceHandle`, see
[Typed host services](./services.md)), each with:

| Field | Value |
|---|---|
| `layer` | its identity in the source and its material, as findings name it (`layer #305 (ex-lime-plaster)`) |
| `index` | its place in the source's order, from 1 |
| `position` | its place counted from the inside, from 1 |
| `material` | the name of its material; `null` for a layer stating none, such as an air gap |
| `layer_name`, `layer_category` | its own name and its category (its role in the set); `null` where unstated |
| `thickness` | its stated thickness |
| `from_inside` | the summed thickness of the layers between the inner face and it; zero for the innermost |
| `ventilated` | whether it is a ventilated air gap; `null` where the source states neither, or that it is unknown |
| `priority` | its stated priority at connections; `null` where unstated |

The inside is decided from the spaces the element bounds, never guessed
from its type, its name or the order the source happens to list. The
source states the direction its layers stack in (an IFC
`IfcMaterialLayerSetUsage`: `LayerSetDirection` an axis of the element's
placement, `DirectionSense` along or against it, from the first layer to
the last). Geometry places each object of the `spaces` kinds in the
element's source beside a face of it, as `axioval:derived.adjacent-across`
with its default tolerances (0.05 m, along at least 0.3 m) does, asked of
the derived service directly, since only geometry records which face a
space lies on. The inside is the face beside which such spaces lie when
none lies beside the other. Where the layers stack away from that face the
first layer is the innermost; where they stack towards it, the last; where
they run along the faces (more than 45° from the face's normal) nothing is
decided. A partition with rooms on both faces, a wall beside no room, a
layer set without a usage, an element whose frame cannot be read, a run
without geometry and a list without `spaces` leave the inside undecided:
the layers are listed in the source's order, every stated field stands,
and `position` and `from_inside` are not evaluated with the reason. So an
order-dependent rule (the innermost layer, consecutive layers by
`position`) is not evaluated there, while a sum over the layers, which no
order enters, is judged.

An element without material lists no layers. A material that is not a
layer set (a single material, a constituent set, a profile set, a list) is
refused by name, so the list and every expression reading it are not
evaluated; its parts have no order or thickness. A thickness stated in a
unit the source cannot resolve leaves that layer's `thickness`, and the
`from_inside` of every layer outside it, not evaluated.

The U-value folds the layers with a [catalogue](./expressions.md#catalogues)'s
thermal conductivities, joined by each layer's material, the surface
resistances `rsi` and `rse` declared as rule parameters (a definition's
authored parameters):

```json
{"kind": "divide",
 "left": {"kind": "literal", "value": {"type": "number", "value": 1}},
 "right": {"kind": "add",
   "left": {"kind": "add", "left": {"kind": "parameter", "name": "rsi"},
     "right": {"kind": "aggregate", "function": "sum",
       "over": {"kind": "measured", "name": "layers;spaces=IfcSpace"},
       "value": {"kind": "divide",
         "left": {"kind": "property", "propertySet": "axioval:member", "property": "thickness"},
         "right": {"kind": "catalogue", "catalogue": "materials", "column": "lambda",
                   "key": {"kind": "property", "propertySet": "axioval:member", "property": "material"}}}}},
   "right": {"kind": "parameter", "name": "rse"}}}
```

A wall of 15 mm lime plaster (λ = 0.70 W/(m·K)), 175 mm clay brick (0.81)
and 140 mm foam board (0.035), with Rsi = 0.13 and Rse = 0.04 m²·K/W,
reads 1 / (0.13 + 0.0214 + 0.2160 + 4.0 + 0.04) = 0.2269 W/(m²·K). A layer
whose material the catalogue has no entry for leaves the U-value not
evaluated, naming the material; one without material reads a `null` λ, so
the U-value is `null`, which the author guards where an air gap belongs
in the sum. `null` and not evaluated never mix.

### Structural grids

Columns stand on the crossings of a structural grid and load-bearing walls run
along its axes. A source lists its grids through `StructuralGridServiceHandle`
(see [Typed host services](./services.md)); an axis is a straight or circular
line in plan, as long as it is drawn: beyond its ends there is no axis.

`grid_distance` is how far an object lies from the nearest axis or, with
`to=crossing`, from the nearest crossing of two axes of different families. It
is measured from the `centre` of the object's footprint, or with `of=placement`
from its placement's origin, which needs no geometry. `grid=<name>` keeps one
grid of several. "Every column stands on a crossing":

```json
{"kind": "compare", "operator": "lessThanOrEquals",
 "left": {"kind": "property", "propertySet": "axioval:measured",
          "property": "grid_distance;to=crossing"},
 "right": {"kind": "literal", "value": {"type": "quantity", "value": 10, "unit": "mm"}}}
```

The list `grid_axes` holds every axis with its `tag`, `family` (`u`, `v` or
`w`), `grid`, `distance`, the `angle` between the long axis of the object's
footprint and the axis where it is nearest, and the `offset`, the signed distance
to the line it follows. "The wall runs along an axis" asks for one that is both
near and parallel; the nearest axis alone would not do, since a wall whose middle
lies on a crossing is equally near two:

```json
{"kind": "aggregate", "function": "any",
 "over": {"kind": "measured", "name": "grid_axes"},
 "value": {"kind": "and", "operands": [
   {"kind": "compare", "operator": "lessThanOrEquals",
    "left": {"kind": "property", "propertySet": "axioval:member", "property": "distance"},
    "right": {"kind": "literal", "value": {"type": "quantity", "value": 10, "unit": "mm"}}},
   {"kind": "compare", "operator": "lessThanOrEquals",
    "left": {"kind": "property", "propertySet": "axioval:member", "property": "angle"},
    "right": {"kind": "literal", "value": {"type": "quantity", "value": 0.5, "unit": "deg"}}}]}}
```

The spacing of parallel axes is the difference of their offsets. The list
`grid_crossings` holds every crossing with its name `crossing` (`B/3`), the tags
of its `first` and `second` axis, its `grid` and the `distance`. An `argmin` by
`distance` names the nearest; where an object is equally near two, the name is not
evaluated.

A source without a grid gives `null` and empty lists, never a distance. Left open,
with the axis named: an axis along any other curve, which might be the nearest;
two axes that touch without crossing; a grid that is not level.

### Members side by side

Reinforcing bars overlap by a lap length, and neighbouring laps keep a
distance. `parallel_runs;with=<objects>;distance=<metres>` lists every other
member that comes within `distance` of the object, axis to axis in space, with

- `overlap`: the length along which the two run side by side, whichever way
  they point (within `angle` degrees, 1 unless stated); zero where they meet
  end to end or cross;
- `axis_distance` and `clear_distance`, which leaves out both radii;
- `from` and `to`: where on the object's own axis the overlap lies, so the
  distance to the next lap is a difference of two;
- `axis`: which bar of an object drawn as several, from 1; and `other`.

The axes come from `MemberAxisServiceHandle` (see
[Typed host services](./services.md)). The bends of a bent bar run beside
nothing; its straight stretches each count. "Every bar laps another by the
length its diameter asks for", the lengths a table of the rule by the bar's
diameter:

```json
{"kind": "aggregate", "function": "any",
 "over": {"kind": "measured", "name": "parallel_runs;with=IfcReinforcingBar;distance=0.1"},
 "value": {"kind": "compare", "operator": "greaterThanOrEquals",
           "left": {"kind": "property", "propertySet": "axioval:member", "property": "overlap"},
           "right": {"kind": "lookup", "table": "lap_lengths", "column": "length",
                     "keys": {"diameter": {"kind": "property", "of": "subject",
                       "propertySet": "axioval:attributes", "property": "ex:nominal-diameter"}}}}}
```

A bar whose axis is not known (its body is no swept disk and no extruded circle)
is not evaluated, and leaves open the bars its body comes near.

### Curves and vehicles

`edge_curves;chord=<metres>` lists the edges of an object's footprint that
curve, each with its tightest curve to either side: `side` (`inner` for the
inside of a bend, `outer` for its outside), `radius`, the `length` of the whole
edge and the `place`. An edge runs from corner to corner, a corner being where
the outline turns by more than `corner` degrees (45 unless stated) at one point.

The radius is read from how far the edge bulges off a chord of the stated
length, `r = c² / 8s + s / 2`, as curves are surveyed, because a body known
within a millimetre does not say how it curves at a point. It is an interval that
holds the true value: with a chord of 2 m, a radius of 5 m is known within
about 4 %, with one of 5 m within 1 %. Take the chord no longer than twice the
least radius asked for, since a tighter bend has no lower bound. "A curved ramp
keeps an inner radius of 5 m":

```json
{"kind": "aggregate", "function": "none",
 "over": {"kind": "measured", "name": "edge_curves;chord=5"},
 "value": {"kind": "and", "operands": [
   {"kind": "compare", "operator": "equals",
    "left": {"kind": "property", "propertySet": "axioval:member", "property": "side"},
    "right": {"kind": "literal", "value": {"type": "string", "value": "inner"}}},
   {"kind": "compare", "operator": "lessThan",
    "left": {"kind": "property", "propertySet": "axioval:member", "property": "radius"},
    "right": {"kind": "literal", "value": {"type": "quantity", "value": 5, "unit": "m"}}}]}}
```

`drivable_targets` lists every object of `to` with whether a vehicle gets there
from the object over the surfaces `over` (`reached`) and how far it drives on the
way found (`way_length`, not the shortest there is). The vehicle is given by its
`length`, `width`, `wheelbase`, `front_overhang` and `turning_radius` (of the
circle its outer front wheel runs on), and by the clear `height` it needs. It
starts with its middle over the object, facing any way, and arrives when its
middle lies over the target; it drives backwards only with `reversing=true`.

- `reached` is true where a way is found whose whole swept area lies on the
  surfaces and off the obstacles. The proof covers the area between the
  positions tried, too.
- It is false where not even a disc as wide as the vehicle gets through.
- Everything between is not evaluated: a search that finds no way does not show
  that there is none. A curve too tight for the vehicle but wider than it is
  such a case.

Only the obstacles named are looked at, so name everything that may stand there.
Surfaces join where they lie within `step` (3 cm unless stated) of the same
height; joints up to 2 cm wide are driven over. This is looked at every 25 cm
along their edges, and the way found is followed up slopes of up to three in ten.
A surface lying above itself, such as a spiral ramp drawn as one object, is not
evaluated; draw each turn as its own. Spaces are driven on their lower side with
`on=floor`. The measurements come from `DrivingServiceHandle` (see
[Typed host services](./services.md)).

### How narrow a way is

`narrowest_width` is the least clear width of the way over a corridor, a
pavement, a platform or any other surface one walks on, and `narrow_places` lists
every place narrower than `below`. What narrows it is named by `obstacles`,
counted from `band_from` to `band_to` above the surface, and by `open_doors`, which
are taken to stand open anywhere in what their leaves sweep. A slab, a ramp or a
pavement is walked on its top, a space on its lower side with `on=floor`. "A
corridor is 1.5 m wide where people walk, whatever stands in it":

```json
{"kind": "compare", "operator": "greaterThanOrEquals",
 "left": {"kind": "property", "propertySet": "axioval:measured",
          "property": "narrowest_width;on=floor;band_to=2;obstacles=IfcFurniture,IfcColumn;open_doors=IfcDoor"},
 "right": {"kind": "literal", "value": {"type": "quantity", "value": 1.5, "unit": "m"}}}
```

The width at a place is the diameter of the circle that touches both sides of the
way there and holds nothing else.

- **A bend** is as wide as the legs it joins: the circle in the corner itself is
  larger. A curved way is as wide as its radii differ.
- **Beside a column** the wider side is the way. The gap on the other side is
  *bypassed*: `narrowest_width` leaves it out, and `narrow_places` lists it with
  `bypassed` true. Where the two are as wide, one of them is. So a ring of ways
  round a block of shelves is as wide as its second narrowest one; to ask that
  every one is wide enough, judge all of `narrow_places`.
- **A recess** is no way, nor is a corner of a room. A place counts only where the
  surface goes on beyond it on both sides at least as far as the way is wide
  there. `recess` states another depth. So a last stretch shorter than it is wide
  does not count, even where a door leads on from it: state a smaller `recess` if
  it should.
- **A gap behind something** is no way either. A place counts only where whoever
  uses the way fits beyond it on both sides: a circle of `user_width`, 0.6 m
  unless stated. The 5 cm between a cupboard and a wall lead nowhere, while 5 cm
  between two halves of a corridor are its narrowest place. For a corridor, state
  the width of a wheelchair or a bed; dead ends narrower than that are left out.
- **Walls running towards each other** by up to 15 degrees narrow the way as far
  as it goes on; sharper ones form a corner.
- **A room** without such a place is as wide as the largest circle in it, known
  within half a millimetre.
- **A way that is closed** is zero wide: what stands there divides the surface into
  parts, more than one of which whoever uses the way fits in.

A pavement drawn in pieces is one way with `with`, which names the surfaces it may
go on over: those meeting it at the same height within 5 cm, with joints of up to
2 cm. Each piece then tells the places that lie over it.

`narrow_places` states the `width` of each place, its `length`, whether it is
`bypassed`, where its middle lies (`x`, `y`, `z`) and a `key` that lasts. The length
is how far, straight on, the gap stays narrower than `below`, measured square to
the way, so a rule can allow a short stretch: "where a corridor is narrower than 1.6 m,
it is so for 1.2 m at most". A stretch narrow throughout is one place, told
where it is narrowest.

An object a selection leaves undecided may stand in the way or not: both are
measured, the width then holds both answers, and a place only one of them has is
not certain. Up to four such objects are tried in every combination; with more,
nothing is evaluated. Bodies in the way are read as the free-floor search reads
them: round ones and door leaves are held from both sides of their outline, open
shells take at most the hull of their corners, and a body that cannot be measured
leaves the way not evaluated unless its bounds lie apart from it. So does a door
whose leaves cannot be read, where one of its size might reach the way. The
measurements come from `DrivingServiceHandle`
(see [Typed host services](./services.md)).

### The legs of a walked route

`route_legs` lists what the shortest walk out of a space passes, leg by leg in
walking order. `to` names where it leads; it ends at the nearest of them. The walk
starts at the point of the space farthest from there or, with `doors` and
`door_path`, at each of the space's doors, one `route` per door. "A corridor
leading one way only does so for 15 m at most", from every door of the corridor:

```json
{"kind": "aggregate", "function": "all",
 "over": {"kind": "measured", "name": "route_legs;to=@exits;doors=IfcDoor;door_path=IfcRelSpaceBoundary:forward;walking_height=2;walking_step=0.02"},
 "value": {"kind": "compare", "operator": "lessThanOrEquals",
           "left": {"kind": "property", "propertySet": "axioval:member", "property": "one_way"},
           "right": {"kind": "literal", "value": {"type": "quantity", "value": 15, "unit": "m"}}}}
```

A leg ends where the walk

- passes a door or an opening, also a smoke door within a corridor modelled as one
  space, whose two sides are then two legs;
- steps onto another space, or onto a stair or ramp that `stairs` and `ramps` name.
  It climbs no other connector and rides no lift: where a way out leads only over
  one not named, there is none;
- has turned by `turn` degrees from the direction the leg set out in, where that is
  stated. The walk is a point's, so it hugs corners.

| Field | Meaning |
| --- | --- |
| `route`, `leg`, `last` | which walk, which leg of it, and whether it is the last |
| `object`, `own`, `climbs` | the space, stair or ramp it leads over, whether that is the checked space, whether it is a stair or ramp |
| `entrance`, `entrance_width` | the door or opening it is entered by and how wide that is: as stated, or a bare opening's width; a door stating none is at most as wide as its opening, which decides only what is too narrow |
| `length`, `walked` | how long the leg is, and how far the walk has led at its end |
| `one_way` | how much of the leg leads one way only |
| `width` | the clear width at the narrowest place the leg passes ([How narrow a way is](#how-narrow-a-way-is)) or of the stair or ramp; `null` where it passes none |
| `step`, `rise`, `slope` | how much higher it starts than the leg before ended, how much higher it ends than it starts, and its slope |
| `turn` | how much the walk turns into it from the leg before |
| `start_x` … `end_z` | where it starts and ends |

**One way.** From some point on there is another way to one of the targets. The walk
leads one way up to the last line across it that every walk from its start to any
target crosses: in a corridor's dead end, up to where it meets the corridor. Passing
a column on either side is no second way, a ring round a core is one from the start.
Two exits side by side at the end of a corridor count as one way until just before
them. A line counts only where it runs across the way, no more than twice as long as
the way is wide there. With one target, all of the walk leads one way.

So a route through other rooms counts the legs that are neither `own` nor `climbs`,
a single step is a leg with a `step`, and a way growing narrower towards the exit is
a comparison of neighbouring legs with [`pairs`](#members-side-by-side) in the order
of `leg`.

Of several walks as short, one is told. Nothing is evaluated where no walk leads to
a target, where a shorter one than the walk found is not ruled out by more than a
centimetre, and where whether a nearer target, a door or a stair is selected is
undecided. An undecided target farther away leaves only `one_way` open, between its
length with it and without. The legs come from `MetricRoutingServiceHandle::route_legs`
(see [Metric routing](./metric-routing.md#the-legs-of-a-walk)).

**Ways that meet.** Read at a space, a door, an opening or a stair,
`passing_routes;from=<objects>;to=<objects>;…`, with the same parameters, lists the
walks of the spaces `from` names that lead over it or `through` it: the `start` they
come from, which `route` and `leg` of it, and how far it has `walked` before. So
clean and unclean ways do not meet where one of two such lists is empty:

```json
{"kind": "not", "operand": {"kind": "and", "operands": [
  {"kind": "compare", "operator": "greaterThan",
   "left": {"kind": "aggregate", "function": "sum",
            "over": {"kind": "measured", "name": "passing_routes;from=@clean;to=@clean-lift;walking_height=2;walking_step=0.02"},
            "value": {"kind": "literal", "value": {"type": "number", "value": 1}}},
   "right": {"kind": "literal", "value": {"type": "number", "value": 0}}},
  {"kind": "compare", "operator": "greaterThan",
   "left": {"kind": "aggregate", "function": "sum",
            "over": {"kind": "measured", "name": "passing_routes;from=@unclean;to=@unclean-lift;walking_height=2;walking_step=0.02"},
            "value": {"kind": "literal", "value": {"type": "number", "value": 1}}},
   "right": {"kind": "literal", "value": {"type": "number", "value": 0}}}]}}
```

A walk that is not known may lead over any object, so it is a member of every list
that may or may not belong.

### The farthest place of a room

`farthest_distance;from=<objects>[;blockers=<objects>]` is how far, in plan, the
farthest place of an object's footprint lies from the nearest of the objects `from`
names: how deep a room is from its windows, or, with `from=@anchor` read at the room
a sign hangs in, from how far away the sign is read. "A room aired from one side is
no deeper than 2.5 times its height":

```json
{"kind": "compare", "operator": "lessThanOrEquals",
 "left": {"kind": "property", "propertySet": "axioval:measured",
          "property": "farthest_distance;from=IfcWindow"},
 "right": {"kind": "multiply",
           "left": {"kind": "property", "propertySet": "axioval:measured", "property": "clear_height"},
           "right": {"kind": "literal", "value": {"type": "number", "value": 2.5}}}}
```

Every place of the footprint counts, not only its corners, and the distance runs
straight, walls or not. With `blockers` it leads round their footprints, whatever
their height, to where the free floor comes nearest to a window and straight on to
it; it is then known within about a centimetre. Where a blocker cuts a part of the
room off, nothing is evaluated. An object of `from` that a selection leaves open
widens the distance to both answers, an open one of `blockers` refuses it. The
member list `farthest_place`, with the same parameters, has one member with that
`distance` and the place (`x`, `y`). The measurement comes from
`PlanSpanServiceHandle::measure_farthest_place`
(see [Typed host services](./services.md)).

### Effects in front of a device

A camera, a sidewall sprinkler, a motion detector or a loudspeaker does not reach all
round. With `mode=disc` or `mode=visible` the effect of each source of the
`effective_…` values may lie in a field in front of it: `field_angle` is how far it
opens in all, in degrees, half to either side of `field_axis`, an axis of the
source's placement seen in plan (`own_x`, `own_y`, `own_z`, or its opposite,
`minus_x`, `minus_y`, `minus_z`). `field_angle_property` reads the angle on each
source, and `field_turn_property` by how much it is turned from that axis,
anticlockwise from above. Nearer than `least_range` a source has no effect. "Every
place is seen by a camera within 15 m":

```json
{"kind": "property", "propertySet": "axioval:measured",
 "property": "effective_share;sources=@cameras;mode=visible;blockers=@walls;range=15;field_angle=80;field_axis=own_x"}
```

Which axis a device looks along is a convention of whoever modelled it; a model does
not state one, so the rule must. A source whose axis points up or down, or which does
not state its angle, may cover any place within its range and surely covers none, and
the value says why.

### Alignments beside one another

`alignment_crossings;with=<objects>[;from=<m>][;to=<m>]` lists every place where an
alignment crosses another in plan between two of its stations, or meets the other's
end: `station` and `other_station`, the acute `angle`, by how much the other lies
higher (`height`, negative below) and where (`x`, `y`). "A level crossing meets the
track at 60 degrees or more":

```json
{"kind": "compare", "operator": "greaterThanOrEquals",
 "left": {"kind": "aggregate", "function": "min",
          "over": {"kind": "measured", "name": "alignment_crossings;with=@tracks"},
          "value": {"kind": "property", "propertySet": "axioval:member", "property": "angle"}},
 "right": {"kind": "literal", "value": {"type": "quantity", "value": 60, "unit": "deg"}}}
```

A place where the two only come within rounding of one another, or run along one
another, may or may not be a crossing. `alignment_spacing`, with the same
parameters, has one member for each other alignment: the `least` and the `greatest`
distance in plan from a place of the alignment to the nearest of the other, each
with a station where it is so. Both come from
`AlignmentServiceHandle::measure_alignment_pair`, which bounds them everywhere
between the stations, not at sampled ones.

### Sections along an alignment

`station_section_thickness` cuts a body at one station. The narrowest place of a lane
or the thinnest of a deck may lie anywhere:
`sections_along;alignment=<alignments>[;from=<m>][;to=<m>][;inset=<m>]` follows the
object's body in every section square to an alignment, one member for each stretch it
lies beside without a break, from `start` to `end`. Each states the `least_width` and
the `greatest_width`, and likewise `height` (from the underside to the top), `area` and
`underside` (how high above the alignment the lowest place of the section lies), each
with a station where it is so, as `least_width_station`. "The lane is at least 3.25 m
wide everywhere":

```json
{"kind": "aggregate", "function": "all",
 "over": {"kind": "measured", "name": "sections_along;alignment=IfcAlignment"},
 "value": {"kind": "compare", "operator": "greaterThanOrEquals",
           "left": {"kind": "property", "propertySet": "axioval:member", "property": "least_width"},
           "right": {"kind": "literal", "value": {"type": "quantity", "value": 3.25, "unit": "m"}}}}
```

Nothing is sampled: between two corners of the body the section changes one way only,
so a notch a few millimetres long is found like any other place. Along a bend the
width is measured square to it. `inset`, 10 mm unless stated, leaves out either end of
a stretch, as a skew end narrows to nothing. The height is that of the whole section,
crossfall included; divide the area by the width for a mean thickness. An `all` over no member is
false, so an object that lies beside no part of the alignment breaks such a rule. It comes from `AlignmentServiceHandle::measure_alignment_body`; an
alignment that turns on the spot, and a body reaching the centre of a bend, leave it
not evaluated.

### Layers where elements meet

`layer_junctions;with=<elements>;layer=<pattern>[;whole=<objects>][;joint=<m>][;reach=<m>]`
tells whether insulation, an airtight layer or waterproofing runs on where an element
meets another: one member for each layer of the element whose category, name or
material `layer` matches, and each other element within `reach` (20 mm unless stated).
`other_layer` is the nearest such layer of the other, `gap` how far apart the two lie,
`touches` whether that is no more than `joint` (1 mm unless stated), `length` over how
much of the `junction` they touch. Layers that match and lie side by side are one.
"Insulation runs on without a gap over the whole junction":

```json
{"kind": "aggregate", "function": "all",
 "over": {"kind": "measured", "name": "layer_junctions;with=@elements;whole=@windows;layer=.*nsulation.*"},
 "value": {"kind": "compare", "operator": "greaterThanOrEquals",
           "left": {"kind": "property", "propertySet": "axioval:member", "property": "length"},
           "right": {"kind": "multiply",
                     "left": {"kind": "literal", "value": {"type": "number", "value": 0.99}},
                     "right": {"kind": "property", "propertySet": "axioval:member", "property": "junction"}}}}
```

A layer lies in the body as deep as it is stated, so the body has to be as thick as
its layers together (within a millimetre), and they have to state the direction they
stack in; otherwise where they lie is unknown and the fields stay undecided. `whole`
names what is such a layer itself: a layer modelled as a part of its own, or a window
the insulation ends at. Where the other element has no such layer, `other_layer` and
`gap` are `null` and `touches` is false.

### Sight fields of crossings

`sight_field_bodies;with=<alignments>;bodies=<objects>;back=<m>;reach=<m>;low=<m>;high=<m>`,
on an alignment, lists what stands in the sight field where it crosses another: the
eye stands `back` before the crossing, on either side one comes from, and looks over
the other alignment for `reach` to both sides. In height the field lies between `low`
and `high` above the plane through the two. "The approach sight field is free between
0.8 m and 2.5 m":

```json
{"kind": "compare", "operator": "equals",
 "left": {"kind": "aggregate", "function": "sum",
          "over": {"kind": "measured",
                   "name": "sight_field_bodies;with=@priority;bodies=@obstacles;back=3;reach=70;low=0.8;high=2.5"},
          "value": {"kind": "literal", "value": {"type": "number", "value": 1}}},
 "right": {"kind": "literal", "value": {"type": "number", "value": 0}}}
```

The field follows the bends of the other alignment and ends where it does. A side
road, a drive over a footway and a pedestrian crossing are each an alignment here,
the way that waits, and it is looked from the side it comes from. Each member names
the `body`, the alignment looked `along`, the `station` of the crossing, the
`eye_station` and how high `above` the lower side of the field the body reaches in it.
A body only within reach of rounding is a possible member. An alignment that ends
between the crossing and the eye is not evaluated. It comes from
`AlignmentServiceHandle::measure_sight_field`.

### Gaps between facing faces

`distance` tells the nearest place alone: two parts 10 mm apart at one end and 60 mm
at the other are 10 mm apart. `facing_gaps;to=<objects>;reach=<m>[;from=<m>]` lists,
for each plane face of the object and each other body it faces within `reach`, the
`least` and the `greatest` gap between them, square to the face, whatever way it
looks. "A joint is 20 mm wide at most, everywhere":

```json
{"kind": "compare", "operator": "lessThanOrEquals",
 "left": {"kind": "aggregate", "function": "max",
          "over": {"kind": "measured", "name": "facing_gaps;to=@facade;reach=0.2"},
          "value": {"kind": "property", "propertySet": "axioval:member", "property": "greatest"}},
 "right": {"kind": "literal", "value": {"type": "quantity", "value": 0.02, "unit": "m"}}}
```

`length` and `area` say over how much of the face the two face each other, `x`, `y`
and `z` where the gap is widest. With `from` only the part counts where the gap is at
least that wide. Faces turned more than 60 degrees from opposite do not face each
other, and neither do those with something of either body in between. A curved face has
one member for each chord it is drawn in, so a ring round a pipe has as many as its
opening has sides. A gap wider than `reach` is no member: state one well beyond what
is allowed.

### Spaces reached through doors

`reached_spaces;through=<doors>[;spaces=<spaces>][;stop=<objects>][;storey=<path>][;from=<path>][;path=<path>]`
lists every space one gets to from a space, a door, a stair or a lift through doors and
openings, however many: what a stair or a lift serves. A space starts in itself, a door
on either side, and `from` leads from any other object to where it starts, as from a
stair to its stairwell with `axioval:derived.contained-in-space`. `path` leads from a
door to the spaces it joins, `axioval:derived.adjacent-space` unless stated.

`stop` ends the way: a door it names is not passed, a space it names is reached but not
walked on from. With `storey`, the steps from a space to its storeys, the way stays in
spaces that share one with where it starts. "A stairwell leads to no more than four
flats' front rooms on a storey":

```json
{"kind": "compare", "operator": "lessThanOrEquals",
 "left": {"kind": "aggregate", "function": "sum",
          "over": {"kind": "measured",
                   "name": "reached_spaces;through=@doors;stop=@front_rooms;storey=axioval:derived.spans-level"},
          "value": {"kind": "if",
                    "branches": [{"when": {"kind": "property", "propertySet": "axioval:member",
                                           "property": "stops"},
                                  "then": {"kind": "literal", "value": {"type": "number", "value": 1}}}],
                    "else": {"kind": "literal", "value": {"type": "number", "value": 0}}}},
 "right": {"kind": "literal", "value": {"type": "number", "value": 4}}}
```

Each member names its `space`, the fewest `doors` passed on the way, the `last` of
them, whether it `stops` the way and its `storeys`. Two stairs reaching one corridor
both reach its rooms. What only lies past a door that may not be one, or may be a
`stop`, is a possible member. A door whose spaces cannot be read may lead anywhere, so
nothing is evaluated; name it in `stop` to leave it out.

### Views through windows

Three measurements of a space tell what is seen through its windows. A window belongs
to the space where it stands in one of its walls; one looks through its outline twice,
in the wall's inner face and at the window's outer one, so a thick wall narrows the
view from the side. No daylight is simulated.

- `view_angle;windows=<windows>[;at=<objects>][;height=<m>][;inset=<m>]` is the
  horizontal angle all windows together open to an eye `height` above the floor
  (1.2 m unless stated), at the place where it is the least: of the middles of the
  objects `at` names, such as desks, or of every place of the floor at least `inset`
  (0.5 m) from its walls.
- `window_views;windows=<windows>[;obstacles=<objects>][;height=<m>]` lists the windows,
  each with the `distance` in plan to the `nearest` obstacle that can be seen through
  it at that height, `null` where nothing stands there.
- `sky_share;windows=<windows>[;obstacles=<objects>][;height=<m>]` is the share of the
  floor from which some sky is seen past the obstacles, looked for `height` above it
  (0.85 m).

"The sky is seen from half the floor, and the view reaches 20 m through some window":

```json
{"kind": "and", "operands": [
  {"kind": "compare", "operator": "greaterThanOrEquals",
   "left": {"kind": "property", "propertySet": "axioval:measured",
            "property": "sky_share;windows=IfcWindow;obstacles=@surroundings"},
   "right": {"kind": "literal", "value": {"type": "number", "value": 0.5}}},
  {"kind": "aggregate", "function": "any",
   "over": {"kind": "measured", "name": "window_views;windows=IfcWindow;obstacles=@surroundings"},
   "value": {"kind": "compare", "operator": "greaterThanOrEquals",
             "left": {"kind": "coalesce", "operands": [
               {"kind": "property", "propertySet": "axioval:member", "property": "distance"},
               {"kind": "literal", "value": {"type": "quantity", "value": 1000, "unit": "m"}}]},
             "right": {"kind": "literal", "value": {"type": "quantity", "value": 20, "unit": "m"}}}}]}
```

The floor is not sampled: it is halved until less than a hundredth of it is left open,
so `sky_share` is always a small range. Name the building's own walls and balconies
among the obstacles where they stand before a window; a window looked through is
never one. A roof window or a slanted one of the space leaves the values not
evaluated.

### Places lightning may strike

`strike_places;terminals=<objects>;radius=<m>[;others=<objects>][;ground=<m>]` lists
what of the object's surface a sphere of that radius touches as it is rolled over the
building, with the air terminals in its way: each plane face with the `area` touched,
each edge with the `length`, each corner, and `x`, `y` and `z` of one place on it. The
sphere rests against `others`, the parts beside and other buildings, and on level
`ground` at that height of the model. "Everything on the roof is protected":

```json
{"kind": "compare", "operator": "equals",
 "left": {"kind": "aggregate", "function": "sum",
          "over": {"kind": "measured",
                   "name": "strike_places;terminals=@terminals;others=@building;radius=45;ground=0"},
          "value": {"kind": "literal", "value": {"type": "number", "value": 1}}},
 "right": {"kind": "literal", "value": {"type": "number", "value": 0}}}
```

An edge or a corner may be struck from the side where the faces beside it are safe, so
each is a `part` of its own. With `angle` in place of `radius` a face is struck where it
lies in no cone below a terminal, that many degrees wide to the vertical; edges and
corners then follow from the faces. How wide the mesh of conductors is need not be
asked: the sphere sinks between them as far as it does. Without `ground` a sphere comes
from below as well, so state it. A part that may not be struck is a possible member.
Each body has to be a closed solid; a terminal given as a line alone is none.

### Water a surface holds

`water_basins;with=<objects>[;level=<m>][;joint=<m>]` lists each place water stands on
a floor, a roof, a yard or a tray together with what stands round it and on it: walls,
kerbs, parapets, tanks. Each member is one body of water, filled up to where it first
runs over: its `volume`, its greatest `depth`, the height of its `level`, the `area` it
covers, and `x` and `y` of the place it runs over. "The basin holds what the largest
tank does":

```json
{"kind": "compare", "operator": "greaterThanOrEquals",
 "left": {"kind": "aggregate", "function": "sum",
          "over": {"kind": "measured", "name": "water_basins;with=@around"},
          "value": {"kind": "property", "propertySet": "axioval:member", "property": "volume"}},
 "right": {"kind": "parameter", "name": "largest_tank"}}
```

A door without a sill empties the basin, one with a sill lets it fill up to there, and
so does an emergency overflow in a parapet: the `depth` of the water is then how high
it stands before the overflow works. An outlet in the floor counts as closed. What
stands in the water takes its place, and so does what hangs into it, a tank on feet
included. With `level`, a height of the model, the water rises no higher than that, and
`runs_over` says whether it would. A gap between two parts is tight up to `joint`,
1 mm unless stated; a wider one lets the water out.

Every body named has to be a closed solid. Whether a wall is selected must be decided,
or nothing is evaluated: one wall fewer empties the basin. The ground itself is no
surface here; draw the yard or the hollow as a body.

### Ends of a member

`member_ends;with=<objects>[;along=long|axis][;reach=<m>]` lists both ends of a wall, a
beam, a barrier or a pipe: where each lies and what it meets. `along=long` runs along
the longer side of the footprint, `along=axis` along the line the section is swept
along, as of a column, a sloping beam or a rail with bends. "No end of a
beam stops short of what it is meant to reach by a gap of up to a decimetre":

```json
{"kind": "aggregate", "function": "all",
 "over": {"kind": "measured", "name": "member_ends;with=IfcWall;reach=0.1"},
 "value": {"kind": "or", "operands": [
   {"kind": "property", "propertySet": "axioval:member", "property": "free"},
   {"kind": "not", "operand": {"kind": "isDefined",
     "operand": {"kind": "property", "propertySet": "axioval:member", "property": "ahead_gap"}}},
   {"kind": "compare", "operator": "lessThanOrEquals",
    "left": {"kind": "property", "propertySet": "axioval:member", "property": "ahead_gap"},
    "right": {"kind": "literal", "value": {"type": "quantity", "value": 0.001, "unit": "m"}}}]}}
```

An end is the last stretch of the member, as long as it is thick, so a mitre is all of
it. The nearest object beyond its face is `ahead`, with the gap to it, zero where it
touches or the end stands in it; the nearest one before the face is `beside`: a wall
that ends on its side there, a bracket under a beam. A wall touched by two others at
one corner has one end `free`. `slope` is the angle an end points up by, negative
where a barrier is led down.

### Rungs of a ladder

`ladder_rungs[;pieces=<steps>]` lists the rungs, steps or treads of a ladder from
below, read from its body: the plane down the middle between its stiles cuts nothing
but rungs, whether it stands upright or leans and whichever way it is turned. A ladder
whose rungs and stiles are objects of their own is read along `pieces`
(`IfcRelAggregates:forward`).

| Field | Meaning |
| --- | --- |
| `rung`, `last` | its number from 1, and whether it is the highest |
| `height` | its top above the foot of the ladder |
| `spacing` | its top above that of the rung below, or of the first above the foot |
| `clear_width` | how far the stiles stand apart just above it; `null` without two |
| `depth` | its extent in the direction one climbs from, of a round one its diameter |
| `above` | how far the ladder reaches above it: at the last one, what there is to hold on to |
| `x`, `y`, `z` | the middle of its top |

### Volumes above and below a height or the ground

`volume_between[;from=<m>][;to=<m>]` is how much of the object's body lies between two
heights of the model, either of which may be left out: what a flood up to a height
takes in. `volume_below_ground;terrain=original|finished` and `volume_above_ground`
split it where the supplied [terrain](./terrain.md) meets it, whatever way the ground
falls; together they are the whole. "At most a third of the building lies below
ground":

```json
{"kind": "compare", "operator": "lessThanOrEquals",
 "left": {"kind": "divide",
          "left": {"kind": "property", "propertySet": "axioval:measured",
                   "property": "volume_below_ground;terrain=finished"},
          "right": {"kind": "property", "propertySet": "axioval:measured", "property": "volume"}},
 "right": {"kind": "literal", "value": {"type": "number", "value": 0.333}}}
```

A building is as many bodies as it is modelled in; sum the values over them, or over
its rooms. `earthwork_volume;side=cut|fill` is what is dug or filled between the
original and the finished terrain over the footprint of the object: a building, a road
body or a slab drawn as the plot.

Nothing is sampled: a body and the ground are cut along each other's edges. A
terrain's accuracy widens each volume by as much as the ground may lie higher or
lower, over the whole footprint. Where the terrain does not reach under all of the
object nothing is evaluated. The ground measurements come from
`TerrainServiceHandle::measure_volume` and `measure_earthworks`.

### Several objects as one

`joined_outline[;of=<objects>][;path=<steps>]` has one member: what several objects
measure together. They are those `of` names, those `path` reaches from the object
(only the ones `of` names too, with both), or without either the members of a
derived group, and any other object alone. "No building in a row is longer than
50 m":

```json
{"kind": "aggregate", "function": "all",
 "over": {"kind": "measured", "name": "joined_outline;of=@row"},
 "value": {"kind": "compare", "operator": "lessThanOrEquals",
           "left": {"kind": "property", "propertySet": "axioval:member", "property": "length"},
           "right": {"kind": "literal", "value": {"type": "quantity", "value": 50, "unit": "m"}}}}
```

`length` and `width` are the sides of the enclosing rectangle of least area, at any
angle; an outline two such rectangles fit, or one known within a tolerance that lets
another fit, has sides between theirs. `diagonal` is the longest distance between two
of its points, `perimeter` its length all round and `outer_area` the area within,
both without courtyards, `convex_area` the area with every pocket filled, `pieces`
how many parts do not touch, and `bottom`, `top` and `height` reach from the lowest
to the highest of all. An object alone has the same measures, so a plan is regular
where `outer_area` is at least a share of `convex_area`.

Where it is open whether an object belongs, each measure holds what it is with and
without it; with more than six such objects nothing is evaluated.

`centroid;axis=<x|y|z>[;of=footprint|body]` is a coordinate of the centre of the
footprint or of the volume the body encloses, its centre of gravity if it is of one
material; `x`, `y` and `z` are its placement's, which may lie anywhere.
`centre_distance;to=<objects>[;mode=nearest|farthest]` is how far the footprint's
centre lies in plan from the nearest or farthest other's, so a column stands off the
middle of its footing by `centre_distance;to=IfcFooting`. A curved body in chords
has its centre within a bound; one that is not closed has none.

### How far it reaches beyond a side

`overhangs;over=<objects>`, or `;zone=<id>` or `;stands_in=<kind>` for a
[context zone](./context-zones.md) such as a building window, lists each straight
side of the others' outline, taken as one, that the object stands at: how far a roof
reaches beyond the walls, a hood beyond the stoves, a bay beyond the building line.
The depth is measured square to the side, `least` and `greatest` along it, and is
negative where the object stays behind, as a top storey stepping back does. "The top
storey steps back by a metre and a half on every side":

```json
{"kind": "aggregate", "function": "all",
 "over": {"kind": "measured", "name": "overhangs;over=@storey-below"},
 "value": {"kind": "compare", "operator": "lessThanOrEquals",
           "left": {"kind": "property", "propertySet": "axioval:member", "property": "greatest"},
           "right": {"kind": "literal", "value": {"type": "quantity", "value": -1.5, "unit": "m"}}}}
```

`along` is how much of the side the object stands at and `beyond` how much of it it
reaches beyond. `azimuth` is where the side faces, clockwise from north
(`reference=true_north` or `project_north`), so a rule can ask for the weather side
alone. A side the object does not stand at is not listed, a hole in the others'
outline has none, and a zone that is a line has no outside. A curved outline is told
chord by chord, and stretches shorter than four times what the outlines are known
within are left out.

### Barriers and local distances

Railings are often modelled as one body, so the gap between two bars is no
distance between two objects. `barrier_openings`, `footholds` and
`underside_gaps` read a railing or parapet by where its material lies, whether it
is one body or many. Each tells it per straight run, from corner to corner, along
its own lines, so nothing depends on how the building is turned. Heights are
taken above the surfaces `over`, at the same place along the run: beneath it, or
where they end up to `reach` beside it (0.3 m unless stated). On a stair they are
the treads.

`barrier_openings` holds the largest opening of each run that reaches into the
band from `from` to `to`: the diameter of the largest `sphere` that passes, the
clear `width` along the run and the clear `height` at that place. Glass, panels
and walls have a sphere of zero, a perforated panel or a mesh its own; joints of
up to 2 mm are closed. A handrail reaching past the last post by up to `overhang`
is no part of the opening. "No sphere of 12 cm passes":

```json
{"kind": "aggregate", "function": "none",
 "over": {"kind": "measured", "name": "barrier_openings;over=IfcSlab,IfcStairFlight;to=0.9"},
 "value": {"kind": "compare", "operator": "greaterThan",
   "left": {"kind": "property", "propertySet": "axioval:member", "property": "sphere"},
   "right": {"kind": "literal", "value": {"type": "quantity", "value": 0.12, "unit": "m"}}}}
```

The sphere is an interval. Its lower end passes straight across; no sphere above
its upper end gets through, however it winds. For bars in one plane both are the
same number. For louvres, bars set off from one another and corners without a
post they lie apart, and a limit between them is not evaluated.

`footholds` lists the parts within the band one can stand on: faces no steeper
than `slope` (45 degrees), at least `depth` deep (1 cm) and with `clear` (5 cm)
free above. `height` is the least height above the surface and `height_highest`
the greatest, `depth` that across the barrier where it is deepest. A round rail
is as deep as it is thick, as far as its upper side is no steeper along the run.
A ledge parted by bars is listed once per part.

`underside_gaps` tells how far a run's underside lies above the surface: `least`,
`greatest` and the `band_length` over which the distance lies between `from` and
`to`. Parts standing on the surface over no more than `support_width`, the posts,
are left out, and breaks of up to `bridge`, between bars, passed over. Neither is
unless stated. "The infill ends at most 12 cm above the floor":

```json
{"kind": "aggregate", "function": "none",
 "over": {"kind": "measured", "name": "underside_gaps;over=IfcSlab;support_width=0.1;bridge=0.12"},
 "value": {"kind": "compare", "operator": "greaterThan",
   "left": {"kind": "property", "propertySet": "axioval:member", "property": "greatest"},
   "right": {"kind": "literal", "value": {"type": "quantity", "value": 0.12, "unit": "m"}}}}
```

A part of a barrier that was not measured, because no surface lies beneath it or
nothing of it lies above the surface, is a possible member whose fields say why, so
a rule over the list is not evaluated rather than passed. Curved railings are read
as short straight runs, with wider bounds or left open. The gap sideways between
a slab's edge and a railing in front of it is not measured.

`surface_distances` measures from an object's top (or its underside with
`edge=bottom`) down to the nearest top of the objects of `surface`, at every place
of plan both lie at, or without `surface` to the object's own underside. Under
falling ground and over a falling floor, the depth of a trench is `least` at one end
and `greatest` at the other, and `band_area` the plan area where it lies between
`from` and `to`. Where nothing lies beneath, nothing is measured: `uncovered_area`
tells how much that is, so compare it too where all of the object must be covered.
An open surface, such as a terrain, is read as well as a solid. Tessellated bodies
are not evaluated, as for `height_above_surface`.

### Documents and approvals

Handover requirements ask that equipment carries its papers: a maintenance
manual for every pump, a valid approval for every fire door. The member lists
`documents` and `approvals` hold what an object or its type refers to, as the
source states it (`DocumentServiceHandle`, see
[Typed host services](./services.md)). No document is opened, and no location is
tried.

| List | Fields |
|---|---|
| both | `citation` (its identity in the source and its number or name, as findings name it), `identification`, `name`, `description`, `status`, `from_type` (whether the object's type refers to it) |
| `documents` | `location`, `revision`, `purpose`, `format`, and the dates `valid_from` and `valid_until` |
| `approvals` | `level`, `qualifier`, and the date `approved_on` |

A field the source does not state is `null`. The object's own come first, and
one both the object and its type refer to is listed once, as the object's. "Every
fire door has a certificate valid on the day of handover":

```json
{"kind": "aggregate", "function": "any",
 "over": {"kind": "measured", "name": "documents"},
 "value": {"kind": "and", "operands": [
   {"kind": "compare", "operator": "like",
    "left": {"kind": "property", "propertySet": "axioval:member", "property": "identification"},
    "right": {"kind": "literal", "value": {"type": "string", "value": "Z-*"}}},
   {"kind": "compare", "operator": "greaterThanOrEquals",
    "left": {"kind": "property", "propertySet": "axioval:member", "property": "valid_until"},
    "right": {"kind": "parameter", "name": "handover"}}]}}
```

An object referring to no document has an empty list, so `any` fails it. A date
that is stated and is none (`30.06.2030`) leaves what reads it not evaluated and
says so; a malformed document leaves open the objects referring to it.

### Parking bays

A bay's own measurements are measured by `parking-bay`'s own code, so the
values and the capability never disagree:

- `rectangle_side;side=width|length` is the shorter or longer side of the
  footprint's least-area rectangle; its height is `extent_z`. A footprint
  with several least-area rectangles, or a tessellated one, is not
  evaluated.
- `obstruction_count;obstacles=<objects>;reach=<m>;at=…` counts, among the
  objects of the kinds within `reach` of the footprint in plan, how many of
  the two `ends` (across the long axis) or the two `sides` (along it) they
  obstruct, or how many obstacles stand `within` the rectangle, past none of
  its edges. With `side_zone=<m>` a side counts only when an obstacle
  overlaps its central stretch that long. The count is an interval from the
  edges surely obstructed to those possibly obstructed; an obstacle that
  cannot be placed may obstruct any edge. A rectangle without a long axis
  (a square) has no ends or sides once an obstacle is near.
- `axes_within;of=<kinds>[;reach=<m>]` lists the objects of the kinds within
  `reach` of the footprint in plan (default 0, meeting it), each with the
  acute `angle` between the long axes and the `centre_angle` between the
  footprint's long axis and the direction to the member's centre, both in
  `[0, π/2]`; one only possibly within reach is an undecided member, one
  without a readable extent or long axis has undecided angles, and centres
  too close to tell a direction leave `centre_angle` undecided.

The orientation to an aisle is then an expression with a tolerance:
"perpendicular to an aisle" is `any` over `axes_within;of=aisle` of
`angle ≥ 85°`, parallel `angle ≤ 5°`, angled both strictly between; a size
bound for perpendicular bays only is an `implies` whose antecedent is `all`
over the same list. Expressions over these values reach `parking-bay`'s
verdicts on its fixtures, check by check: width, length and height bounds,
the orientation to the aisle within a reach, obstructed ends and sides
with and without a side zone, an obstacle within a bay, and size bounds
filtered by orientation or obstructed sides. A bay's orientation inferred
from neighbouring bays (`neighbour_reach`) reads both angles, as
`parking-bay` does: a neighbour counts when its long axis is parallel
(`angle ≤ 5°`), and its `centre_angle` gives the state, perpendicular for a
neighbour beside the bay (`≥ 85°`), parallel for one end to end (`≤ 5°`);
the bay is in a state when some counted neighbour gives it and none gives
another. The long-axis `angle` cannot tell the two apart, since both
neighbours of a row and of a line are parallel to the bay.

### Parallel members

`parallel_pairs;members=<objects>;member_path=<steps>;angle_tolerance=<degrees>;reach=<m>`
lists the pairs of members a storey reaches along `member_path` whose long
axes lie within `angle_tolerance` degrees (below 45) of parallel and that
face each other, exactly as `wall-spacing` pairs them, among the pairs
within `reach` of each other in plan (at least the widest spacing judged).
Each pair's `distance` is its plan distance, closest points to closest
points. A pair only possibly parallel or facing is an undecided member, and
a member whose extent cannot be read is an undecided member of undecided
distance, so `none` of the pairs closer than a minimum is a pass only when
no undecided pair may be.

`band_uncovered_area;…;maximum=<m>;footprints=<objects>;footprint_path=<steps>`
takes the same members and the bands between parallel pairs at most
`maximum` apart, and measures the largest area of a footprint the storey
reaches along `footprint_path` that lies outside every band: at most what
the sure bands leave, at least what every possible band leaves, and at
least nothing while a member is undecided. A storey reaching no footprint
is not evaluated. Expressions over both reach `wall-spacing`'s minimum
spacing and coverage verdicts on its fixtures.

### Spacing along a line

`line_spacing;members=<objects>;member_path=<steps>;direction=<x,y,z>|along=<line>[;together=<m>][;gap=centre|clear]`
lists the members of the source kinds `members` an object (a fence, a
kerb, a wall, a rafter plate) reaches along `member_path`, placed along a
straight line through it in `direction` by the vertical-extent service's
directional extents, and ordered by station: expansion joints, fixings,
studs, rafters, bollards or lights. A station runs from where the object
begins along the direction (the low end of its own extent) to a member's
centre (the middle of its extent); `from` and `to` are where the member
begins and ends. Each member states the `gap` from the member before it
(`null` on the first): between centres, or with `gap=clear` between the
faces its extent and the previous one's bound. The first states the
`start_gap` from where the object begins, the last the `end_gap` to where
it ends (to the centre, or with `gap=clear` the face); both are `null` on
the other members. Five posts with gaps of 2.0, 2.0, 2.4 and 2.0 m list
those gaps, and the largest is 2.4 m.

The gaps compose with [`pairs`](./expressions.md#consecutive-members) by
`station`, so a consecutive pair whose order is undecided stays undecided
in both: "no gap between consecutive posts exceeds 2.2 m", and the
largest gap and the gap at the start:

```json
{"kind": "pairs", "function": "all",
 "over": {"kind": "measured", "name": "line_spacing;members=IfcMember;member_path=IfcRelAggregates:forward;direction=1,0,0"},
 "by": {"kind": "property", "propertySet": "axioval:member", "property": "station"},
 "value": {"kind": "compare", "operator": "lessThanOrEquals",
           "left": {"kind": "property", "propertySet": "axioval:member", "property": "gap"},
           "right": {"kind": "literal", "value": {"type": "quantity", "value": 2.2, "unit": "m"}}}}
```

`pairs` with `max` of `gap` is the largest gap; `argmin` by `station` of
`start_gap` (`argmax` of `end_gap`) the gap at an end. Each value is an
interval holding the exact one, rounded outward, exact only where every
extent it comes from is. Two members are consecutive only where every
order their station intervals allow keeps them so (as `pairs` decides
it); otherwise the later's `gap` is undecided, and so are `first`, `last`
and the end gaps of a member not surely at an end. An object or member
whose extent cannot be measured, or a path the source cannot answer,
refuses the list. Along a curved alignment, read the `station` measured
value of each member ([Alignments](#alignments)) as the `by` of a
`pairs` instead; its gaps are station differences between centres.

**Along the object itself.** In place of `direction`, `along` names a line of the
object's own, so one rule serves walls at any angle:

- `own_x`, `own_y`, `own_z`: an axis of its placement;
- `long`: the longer side of the rectangle about its footprint; not evaluated where
  neither side surely is;
- `outline`: the outline of its footprint, all round. It has no ends: the first
  member listed follows the last, `start_gap` and `end_gap` are `null`, `first` and
  `last` are false. Stations run counter-clockwise from the outline's westernmost
  corner. A footprint in several parts has no one outline, and a hole is left out;
- `axis`: the axis a pipe, a cable or a bar is swept along, round its bends.

On an outline or an axis a member's station is the foot of its centre, the nearest
place of the line; as near to two walls of an inner corner, it may be either. `from`,
`to` and clear gaps are told where the line runs straight past all of the member, and
not evaluated where it turns beside it. "Down conductors stand no more than 20 m
apart round the building":

```json
{"kind": "aggregate", "function": "all",
 "over": {"kind": "measured", "name": "line_spacing;along=outline;members=IfcMember;member_path=IfcRelAggregates:forward"},
 "value": {"kind": "compare", "operator": "lessThanOrEquals",
           "left": {"kind": "property", "propertySet": "axioval:member", "property": "gap"},
           "right": {"kind": "literal", "value": {"type": "quantity", "value": 20, "unit": "m"}}}}
```

Members standing side by side, such as the bolts of a plate in rows, have no order
along the line. With `together=<m>`, those no farther apart along it are one row: its
`member` names all of them, and gaps run from row to row.

`x` and `y` are where a member stands: on a straight line its centre in plan, on an
outline or an axis the place of the line beside it.

### Bends of a swept body

`bends` lists every bend of a pipe, a cable, a conduit or a reinforcing bar along the
axis it is swept along, and every corner of it: the `radius` of the axis, the
`inside_radius` (less that of the round section, `section_radius`; a bar is bent round
a mandrel of twice this), the `angle` it turns by, its `length`, the `station` it begins
at, how long the body runs straight `before` and `after` it, and where its middle lies
(`x`, `y`, `z`). "Cables bend no tighter than eight times their diameter" compares
`radius` with 16 times `section_radius` for all of them.

A corner without a bend has radius zero, a straight body has no bends, and two arcs
running into one another are two bends. A curve bending ever tighter is one bend whose
radii are not evaluated. So is every body that is no swept disk or extruded section with stated measures.
The axes come from `MemberAxisServiceHandle`
(see [Typed host services](./services.md)).

### A member inside and beside others

How deep a bar is anchored, how far a pipe is continued beyond a wall and how long a
pile stands in the bearing layer are lengths along the member's own axis.
`embedded_stretches;in=<objects>` lists, for every object of `in` that the axis runs
through, each stretch of the axis inside it and each outside, in order. "A bar
reaches 0.3 m into the column":

```json
{"kind": "aggregate", "function": "any",
 "over": {"kind": "measured", "name": "embedded_stretches;in=IfcColumn"},
 "value": {"kind": "and", "operands": [
   {"kind": "property", "propertySet": "axioval:member", "property": "inside"},
   {"kind": "compare", "operator": "greaterThanOrEquals",
    "left": {"kind": "property", "propertySet": "axioval:member", "property": "length"},
    "right": {"kind": "literal", "value": {"type": "quantity", "value": 0.3, "unit": "m"}}}]}}
```

| Field | Meaning |
| --- | --- |
| `other`, `inside` | the object, and whether the stretch runs inside it |
| `length` | how long it is along the axis; a bent bar counts round its bends |
| `before`, `after` | how far along the axis it begins, and how far the axis runs on beyond it |
| `reach` | how far the farther of its ends lies from the object's surface: how far a pipe reaches square out of an oblique wall, or how deep the tip of a bar lies |
| `first`, `last` | whether the member begins or ends with it; a stretch inside that is neither passes through |
| `axis`, `start_x` … `end_z` | which of the member's axes, and where the stretch starts and ends |

An object the axis does not enter has no stretches, so a rule asking for one is
`null` there; `coalesce` with false makes it fail. The axis is that of a swept disk, or
of an extruded section with stated measures (a circle, a rectangle, an I, L, T, U, C
or Z), through the middle of the box about it. A section drawn freely has none, and
the member is not evaluated. A stretch running along the very surface of the object is
neither inside nor outside, and `inside` is not evaluated. A tessellated object moves
each place the axis meets it by its deviation, more where they meet at a flat angle.

### Roof feature lines

`roof_features[;feature=ridge|hip|valley|eaves|verge|abutment][;tolerance=<degrees>][;level_path=<steps>]`
lists the lines where a roof body's upper faces meet each other or end,
as the vertical-extent service's `measure_face_edges` gives them (the
edges between the body's planar or smooth pieces, merged into straight
lines), each classified from the faces beside it. A face is an upper face
where its normal leans less than `90°` less `tolerance` (default 2°) from
the vertical; a steeper one is a wall.

| Faces beside the line | Line | Class |
| --- | --- | --- |
| two upper faces, convex | level | `ridge` |
| two upper faces, convex | sloped | `hip` |
| two upper faces, concave | either | `valley` |
| an upper face and a wall, concave (a wall or a dormer's cheek rising from the roof) | either | `abutment` |
| an upper face and a wall or the underside, convex, or an open surface's border | sloped | `verge` |
| the same | level, the face rising away from it | `eaves` |
| the same | level, the face falling away from it (a mono-pitch roof's top) | `ridge` |
| no upper face | | no roof feature, not listed |

A line is level where it leans no more than `tolerance` from the
horizontal. Each predicate (upper face, convex, level, the face's run
away from the line) is decided by sound interval arithmetic over the
service's normal and end boxes, three-valued, and a line is classified
only where every assignment the undecided ones allow gives one class.
Two faces meeting within `tolerance` of flat, and a level line along a
face within `tolerance` of level (a flat roof's edge), are never
classified: such a line is listed with its `feature` undecided and the
reason, a possible member of every list it might belong to, so an
aggregate over it is not evaluated, never passed. A tessellation's boxes
widen, so its lines are classified only where the widened boxes still
decide them, and its values are never exact.

Each line states its `length` and the heights of its lowest and highest
point, `low` and `high`: above the source's zero, or with `level_path`
above the elevation of the level that path reaches (its placement, stated
exactly; a path reaching no level or levels at different elevations
refuses the list). `what` names the line by its class and ends. A ridge
height limit of 9 m above the ground floor:

```json
{"kind": "compare", "operator": "lessThanOrEquals",
 "left": {"kind": "aggregate", "function": "max",
          "over": {"kind": "measured", "name": "roof_features;feature=ridge;level_path=IfcRelContainedInSpatialStructure:backward"},
          "value": {"kind": "property", "propertySet": "axioval:member", "property": "high"}},
 "right": {"kind": "literal", "value": {"type": "quantity", "value": 9.0, "unit": "m"}}}
```

The eaves height is `min` of `low` over `feature=eaves`. A gable roof
with a dormer lists its ridge, its eaves, its four verges and the
dormer's ridge, eaves, verges, two valleys and the two abutments of its
cheeks, each at its height. A body whose edges cannot be read (an edge of
a closed body not shared by two faces, an open surface standing vertical)
refuses the list.

`distance_to_feature;feature=<class>;roofs=<objects>|@<selector>[;projection=space|plan]`
is the least distance from an object (a skylight, a chimney, a dormer) to
the nearest line of the class on the roofs `roofs` names, classified as
`roof_features` classifies it under the same `tolerance`: in space
(`space`, the default; for an object lying in the roof plane, the distance
along it) or between the object's footprint and the line's plan (`plan`).
The proximity service measures the body to each line
(`measure_line_distance`), widened by the line's end boxes and the body's
chord deviation. The nearest is taken over the lines surely of the class,
from the least lower bound to the least upper bound; a line that may be of
the class but is not surely one (or a line of a roof that may be
selected) and may lie nearer leaves the distance not evaluated, and so
does one where no line surely is. Roofs without a line of the class have
no distance (`null`). A skylight lying 0.4 m up the slope from a valley
measures 0.4 m, and a 0.5 m minimum from the valley is a finding:

```json
{"kind": "compare", "operator": "greaterThanOrEquals",
 "left": {"kind": "property", "propertySet": "axioval:measured",
          "property": "distance_to_feature;feature=valley;roofs=IfcRoof"},
 "right": {"kind": "literal", "value": {"type": "quantity", "value": 0.5, "unit": "m"}}}
```

### Levels

`level_elevation`, `level_index` and `height_above_ground` place an object
among its source's levels. The level is the object itself, or the one level
its `path` reaches (a space up its aggregating storey,
`["IfcRelAggregates:backward"]`); a path reaching levels at different
elevations is a conflict, and one reaching none has no value. A source's
levels are its objects of that level's kind, at the elevations of their
placement origins, read through the object-frame service. The ground level
is the lowest at or above `datum` (default `0`, the source's own zero): its
`level_index` is 0, the levels above count up and those below count down
(levels at one elevation share an index), and `height_above_ground` is the
level's elevation above it. Each model of a federation counts its own
levels, so "on storeys more than 7 m above ground" is one expression,
`height_above_ground;path=IfcRelAggregates:backward > 7 m`, over every
model; restricted to one discipline it reads the source's
`axioval:source` `discipline` (see [Source facts](#source-facts)).

Level heights are measured as `level-spacing` measures them.
`level_rise;levels=<kinds>;order=<set/name>` is a level's rise to the next
level up: its `order` length (`Levels/Elevation`) less the next one's, among
the levels of its anchor (the one object the `anchor` path, a building to
its storeys, reaches back from the level) or, without `anchor`, of its
source. The object is the level, or the one its `path` reaches. With
`lowest=ignored` the lowest level has no rise; the highest has none with
`highest=ignored`, is measured from the highest top of what its `contents`
path reaches (of the `content_kinds`) less its order, and is left open
otherwise. `prevailing_rise` (same parameters, and `tolerance`, default
1 mm) is the rise most of the anchor's checked levels share, the lowest of
equally common ones, from exact rises only; none with fewer than two.
`prevailing_elevation;side=bottom|top;spaces=<steps>` is the bottom or top
elevation most spaces of a space's level share (the level its `spaces` path
reaches back from the space, the spaces of the `kinds` it reaches), from
exact elevations only, within `tolerance`; none for fewer than two spaces.
Expressions over them reach `level-spacing`'s verdicts on its fixtures: a
bounded rise, `abs(rise - prevailing_rise)` within the tolerance, each
space's `extent_z` against its level's rise (`path` up to the level), and
each space's `bottom` or `top` against the prevailing elevation, storeys and
spaces each judged by a rule of their own. A level whose anchor's levels
cannot be ordered is open in the rewrite, where the capability leaves the
anchor open.

`levels_above` and `levels_below` (`levels=<kinds>;path=<steps>`) count the
storeys of the object's source above and below its one storey by their
`Elevation` attribute, as `slab-contact` leaves out the top or bottom
storey: 0 on the top or bottom one. An object on no storey or several, or a
storey without a length elevation, is open. `storey_end` orders storeys the
same way.

The attribute is read through the property concept named `Elevation`, found
as a rule's properties are: the concept whose id is `Elevation`, else the one
property concept whose external name in a type system the source declares is
`Elevation`, so a package may prefix its ids (`t.attr.Elevation`). Where no
concept carries the name, or several do and none has the id `Elevation`, every
object is open as an invalid declaration naming the requirement (and the
concepts), never one picked.

### Stacks, shelving, extents and meshes

`stack_distance;measure=…;slabs=<objects>;ratio=<share>` pairs the slabs of
the kinds as `slab-stack-spacing` does (stacked when their footprints
overlap by at least `ratio` of the smaller, ordered by their tops) and
measures the rise from top to top, bottom to bottom, or the clear gap from
the slab's top to the next one's underside; none where nothing stacks above.
Whether two slabs stack, or which is the next one up, left open by the
intervals, and any slab of the kinds without an extent leave it open. A
slab without an extent whose body surely lies within stated boxes
(`ProximityService::enclosing_boxes`) leaves open only the slabs whose next
one up it may be, and `stack_prevailing` in the stacks whose plan it may
overlap. A
bound on it, rounded to the micrometre, reaches each of the capability's
thresholds on its fixtures; consistency within a stack stays with the
capability.

`shelf_length` and `shelf_clear_height` are the running metres of shelving
the arrangement (`depth`, `horizontal`, `vertical`, `bottom`, `top`,
`clearance`, in metres) fits into a space, and the space's clear height,
from one request carrying the doors and openings the `access` path reaches
the space from among the `spaces` (every object without it), as
`shelf-capacity` measures them. `doors`, `openings` and `spaces` are source
kinds or a rule's selectors (`doors=@door_selector`); an element that may
reach the space unreadably, or whose kind the selector cannot decide,
leaves both open. Both cite the doors and openings sent. `shelf_clear_height`
at least `top` and `shelf_length` at least the minimum reach the
capability's verdicts on its fixtures.

`body_extent;axis=right|forward|up` is the body's depth along one of its own
placement axes, refused as `body-extent` refuses it (an unplaced object is
incomplete evidence), and cited as exactly as its frame and extent are.
`abs(body_extent - thickness)`, rounded to the micrometre, within a
tolerance, or the extent within a range, reaches the capability's verdicts
on its fixtures; a stated length that is absent fails, one that is no
length is invalid evidence.

`body_position;axis=…;end=low|high` is the position of the body's lowest
or highest point projected onto the same axis, measured with the extent and
refused for the same reasons. `body_extent` is the high less the low end;
the positions are the magnitudes the binary rounding of that difference
scales with, which the `body-extent` template's rounding allowance reads
(see [Capability templates](./templates.md)).

`triangle_count` is the host's count of the body's mesh. A count of a
tessellation is a point whose evidence is not exact
(`Measurement::Cited` with `exact: false`), as the capability cites it, so at most the
maximum reaches `triangle-count`'s verdicts and evidence.

`body_quality` has one member telling whether the object's body is closed and in one
piece, and none without a body. A body that is no closed solid leaves its volume,
contacts and thickness not evaluated; this makes it a finding of its own:

```json
{"kind": "aggregate", "function": "all",
 "over": {"kind": "measured", "name": "body_quality"},
 "value": {"kind": "and", "operands": [
   {"kind": "property", "propertySet": "axioval:member", "property": "closed"},
   {"kind": "compare", "operator": "equals",
    "left": {"kind": "property", "propertySet": "axioval:member", "property": "pieces"},
    "right": {"kind": "literal", "value": {"type": "number", "value": 1}}}]}}
```

`open_edges`, `crossings` and `flat_faces` count edges, pairs of faces and faces of
the mesh the host made: how many there are depends on it, that there are none does
not. An edge is open where no other face carries on from it, or only one the wrong
way round. Faces of two items that touch do not cross, and the items are one piece; a
hollow within one is none of its own. Two faces on one another facing the same way,
as of an item drawn twice, count as crossing. Of a curved body, whose faces are drawn
in chords, `crossings` and `pieces` hold what the chords leave open.

### Subjects

A measured value is each object's own, unless the registry declares it a
source's or the project's (`MeasuredSubject`, the descriptor's `subject`):

- **A source's** value (`coordinate_shift`, `external_declarations`,
  `any_external`, `host_walls`, `undeclared_hosts`, `possible_hosts`,
  the member list `coordinate_differences`) read on an object is the value of
  the object's source, measured for the source
  (`MeasuredProvider::measure_source`, `members_of_source`) however many
  of its objects read it, and identified by the source's
  source-qualified identity. A template judging the sources themselves
  reads it for every source of the session in identity order, one holding
  no object included ([Capability templates](./templates.md)).
- **The project's** value (`coordinate_reference`, `envelope_size`) is
  one value of the run (`MeasuredProvider::measure_project`): read on an
  object, it is the same for every object, and a template reads it once
  per rule, its refusal leaving the whole rule open.

A provider may cite the sources a value was measured against
(`Citation::sources`: the reference source), which a template's message
names (`{reference:source}`). Since no object is measured, a value of a
source or the project never takes `@anchor`: the registry refuses it when
the name is read (`EngineError::InvalidMeasured` at compilation and in a
draft's diagnostics).

### Coordinate systems

The coordinate system of an object's source is compared with the reference
source's (the one of the discipline `reference` names, or the first in
identity order) as `coordinate-consistency` compares them:
`coordinate_shift` and `coordinate_turn` `of` the `world` frame or the
`site` placement, `coordinate_turn;of=north` for true north, and
`coordinate_shift`, `coordinate_turn` `of` the `map` conversion with
`map_scale_change` and `map_target_change` (1 where the target systems
differ). A statement only one source makes is open as incomplete evidence,
and so is a map offset in an inexact unit; a site or true north neither
states has no value; map comparisons with a source stating no map
conversion are open as not recorded. `map_conversion` is 1 where the source
(or, `of=reference`, the reference) states one. Every comparison within its
tolerance, the map comparisons last (so a missing map conversion is not
recorded only when nothing else is unknown), and with a required map
conversion `map_conversion` 1 and the map comparisons only where the
reference states one, reach the capability's verdicts on its fixtures; the
capability judges a source, the rewrite each object of it. Each is a value
of a source: read on an object it is its source's, and a template judges
the sources themselves.

`coordinate_reference` is the project's: how many sources are compared
with the reference source (the one of the discipline `reference` names,
or the first in identity order), which it cites. Fewer than two sources, a
discipline no source or several declare, or sources declaring none, leave
it not evaluated, as `coordinate-consistency` words them. The member list
`coordinate_differences` (`reference`, `length` in metres, `angle` in
degrees, `scale`, `require_map`) lists of a source each statement in which
its coordinate system departs from the reference's beyond the tolerances
(`found` true, its words `finding`: `map offset moved by 1.0000 m`) or
cannot be compared (`found` undecided, why), as `compare_coordinate_systems`
reports them and in its order, then the georeference: a missing map
conversion `require_map` asks for is a difference (`states no map
conversion`), and otherwise one only the reference or the source states,
or neither, is undecided and not `recorded`. The reference itself lists
only its own missing map conversion `require_map` asks for, and nothing
where its coordinate system cannot be read.

### Building envelopes

`envelope_size`, `on_envelope`, `declared_external` and `bounds_envelope`
read one derivation of the building envelope (`derivation`: `all-spaces`
around the `bounding` objects, `gross-area-groups` around the members the
`groups` reach along `group_path`), asked of the envelope-membership
service once per run for its bounding objects (`EnvelopeMembershipRequest`).

An object is on the envelope when its plan footprint covers part of the
region the bounding objects cover and also leaves that region or reaches its
outline. The region is read in plan, all storeys together: a front set back
over a wider storey below lies inside it, and a court or light well is part
of the outline as long as no bounding object covers it on any storey.

Bounding *spaces* (objects the source calls spatial, or whose nature it does
not tell) must therefore be drawn to the outer faces of the walls. Around net
rooms, which stop at the inner faces, no wall covers any of the region, so
its place alone does not say whether it closes the building off. A stretch of
a space's outline counts as the building's only where separating elements
(with IFC walls, curtain walls, windows, doors, slabs and roofs) fill the
space's whole height just inside it, along the whole straight edge, and it
faces no gap to another room. Beside any other stretch (within 2 m, the reach
a missing space boundary is given) an object is not evaluated, naming the
space: an outer wall, and an inner one just as well. Cladding before a wall
that lines a gross space is off the envelope, as before. The remedy is to
select spaces drawn to the outer faces.

Building elements selected as `bounding` do not say on which side of them the
building ends: a roof overhangs the walls, a floor ends at either face of
them, and the rooms are holes of a region of walls. So around elements alone
every bounding element, and every separating one wherever it stands, is not
evaluated and says to select spaces drawn to the outer faces; other objects,
such as furniture, are off the envelope only farther than 2 m from the
elements' outline.

Beside selected spaces an object is judged by the spaces alone first. Where
they leave it open, elements that bound with them can still decide it: it is
on the envelope where it closes off a space and reaches an element's face
that a wall of full height ends at and nothing stands before, and off it
where it stands between spaces only. A bounding *space* is never on the
envelope; a bounding element is judged as any other object.

Whether one object is on the envelope depends only on the bounding objects
that come within two micrometres of it in plan, so what is not known about
one body leaves open only the objects it reaches:

| Input | What the derivation needs of it |
|---|---|
| a bounding object | a measured body that is not tessellated. An unmeasured one within a certified bound leaves open the objects its bound reaches; one tessellated within `d`, those within `d` of its outline; one whose footprint cannot be computed, those its box reaches. One without a body and without a bound may lie anywhere: the derivation is refused, naming it |
| the object judged | the same. A tessellated one, or an unmeasured one within a bound, is still off the envelope where all of it lies clear of the outline, inside or outside |
| any other object | nothing: furniture, coverings or walls never change another object's answer, however they are modelled |

An object lying wholly inside what the exactly measured bounding objects
cover is off the envelope whatever the others are, and one that surely
covers part of the region and surely leaves it, or reaches its outline clear
of every unknown body, is on it. The region is united per connected part
(bounding objects whose plan boxes meet). A part past the
[overlay budget](./adapters.md) leaves the other parts decided, and each
object beside it is read against the bounding objects beside itself.

An open object's `on_envelope` is not evaluated and names the body and the
cause; `envelope_size` runs from the objects surely on the envelope up to
those and the open ones. A bounding selection that leaves an object undecided or picks none, groups
reaching no member, and a service refusing the derivation leave each value
not evaluated, as `external-wall-validation` words them.
`envelope_size` (the project's) counts the objects placed on the
envelope; `on_envelope` is 1 where geometry places the object on it
whatever the model declares, `declared_external` 1 where the model
declares it external (not evaluated where it states neither external nor
internal, or its body could not be measured) and `bounds_envelope` 1
where the envelope is derived around it; both are read whether or not the
object's own membership is open. `external_declarations` (a
source's) counts the source's `objects` (those surely picked) declared
external in any of `derivations` that can be derived: an interval up to
those whose declaration is unknown in one.

### Alignments

Infrastructure limits are stated against an alignment: a pier within a
station range, a mast far enough from the track axis, a soffit high enough
above the gradient line. `station`, `offset` and `height_above_gradient`
locate an object's reference point, its placement origin, along an
alignment through `AlignmentServiceHandle::measure_alignment_position`
(`AlignmentRequest`: the object and the alignment, never the same object).
The alignment is a 3D centreline: a plan measured by its own length from
its start and a gradient line giving the height along it. The point's
**foot** is where the plan perpendicular from it meets the plan curve, the
nearest one where there are several:

- `station` is the label of the plan distance from the start to the foot,
  through the station equations the alignment states (the distance itself
  where it states none);
- `offset` is the plan distance from the foot to the point, positive to
  the left of the direction of travel (the lateral axis of the section
  frame: tangent, left, up); `side=right` counts the right positive;
- `height_above_gradient` is the point's elevation above the gradient line
  at the foot.

`alignment` names the alignment's source kinds (`IfcAlignment`; subtypes
match). The alignment is the one object of those kinds that `path` reaches
from the object or, without a path, the one in the object's source. None
selected is an exact absence; several are refused, never picked from.

A reference point says nothing of how long an object is. `body_station`
reads the ends of its body instead: `end=low` the least station any of its
points stands at, `end=high` the greatest. `alignment_distances` lists the
objects `to` names (source kinds, or `@` a selector) with the clear
`distance` along the alignment between the two bodies: from the object's far
end to the other's near end where the other lies ahead in the direction of
the alignment (positive), and the other way round where it lies behind
(negative); zero where the two lie side by side, over the length `beside`.
It is measured along the plan curve and never between station labels, which a
station equation makes jump. A protecting vehicle stands 75 m ahead of every
work area:

```json
{"kind": "aggregate", "function": "all",
 "over": {"kind": "measured",
          "name": "alignment_distances;alignment=IfcAlignment;to=@work-areas"},
 "value": {"kind": "compare", "operator": "greaterThanOrEquals",
           "left": {"kind": "property", "propertySet": "axioval:member", "property": "distance"},
           "right": {"kind": "literal", "value": {"type": "quantity", "value": 75.0, "unit": "m"}}}}
```

A body reaching before the alignment's start or beyond its end, part of which
is as near to one place of the alignment as to another, or which cannot be
measured, is not evaluated: as the object it leaves the value or the list
open, as one of `to` its own fields. So does an alignment whose plan turns a
corner beside the body. Without exactly one alignment the list is not
evaluated, never empty. Along a plan of straights, arcs and transitions the
ends are certified, whichever way the model is turned
(`AlignmentServiceHandle::measure_alignment_span`, `AlignmentSpan`; refused by
default).

The parameters read the alignment at the stretch of plan distances the
foot may lie in (`AlignmentParameterRequest`,
`AlignmentServiceHandle::measure_alignment_parameter`): `alignment_curvature`
is the plan's signed curvature per metre (positive turning left, zero on a
straight), `alignment_radius` its unsigned inverse (a length, refused
where the alignment may run straight there, since the radius is then
unbounded), `alignment_gradient` the gradient line's rise over plan run
(positive rising in the direction of travel), `alignment_cant` how far
one rail head stands above the other, unsigned, and `alignment_cant_ratio`
that cant over the rail head distance (the sine of the bank angle, a plain
number). An alignment stating no cant has none: an exact absence, never a
zero.

`alignment_vertical_curvature` is the curvature of the gradient line in
its vertical plane (plan distance against height), per metre:
`z'' / (1 + z'^2)^(3/2)`, positive in a sag, negative on a crest and
exactly zero on a constant gradient. `alignment_vertical_radius` is its
unsigned inverse, a length, refused where the gradient line may run at a
constant gradient there, as `alignment_radius` is refused on a straight:
a straight has zero curvature and no radius, never an infinite or a
defaulted one. A vertical circular arc has its radius throughout, so a
crest of R = 5000 m measures 5000 m at its midpoint within the bound of
the station the object is located at. A parabolic vertical curve's stated
radius (its parameter, `L / (g2 - g1)`) is its radius of curvature only at
its vertex, where its gradient is zero; elsewhere the measured radius is
larger by `(1 + g^2)^(3/2)`. Rules on a parabola's design radius read the
element list below. The trait's
`measure_alignment_parameter` refuses by default, so a service that reads
no parameters never answers with a straight, level, uncanted line.

Every value is an interval sure to hold the exact one (`AlignmentInterval`),
and its evidence is exact exactly when every interval is a point; locating
a point on a curve is a numerical search, so a position practically never
is. The handle refuses an answer about another request. A position is not
evaluated with the service's reason when:

- the point's nearest foot lies before the alignment's start or beyond its
  end (`AlignmentError::OffRange`): it is off the range, never clamped to
  an end;
- two feet are equally near within the measurement's bounds, or the
  nearest cannot be decided (`Ambiguous`), such as a point at the centre
  of an arc;
- the object has no reference point the service holds (`UnknownObject`),
  the object named is no alignment (`NotAlignment`), or the alignment, its
  stationing or the point's placement cannot be read (`Unavailable`).

Without an alignment service the values are a missing service, reported
once per rule and source. The CLI's IFC implementation is described under
[Geometry](./cli.md#geometry).

#### Values along a station range

Limits often apply to the worst point of a stretch: the steepest gradient
of a ramp, the greatest cant of a curve. `max_along` and `min_along` are
measured on an alignment and read a **station profile** of the parameter
`of` names (`gradient`, `curvature`, `cant`, `cant_ratio` or
`vertical_curvature`, as the values above define them, or `height`, the gradient
line's height in the model) from station `from` to station `to`, the alignment's
start and end where either is not stated. A route is an alignment: without
`from` and `to` the value is read along all of it.

`AlignmentServiceHandle::measure_alignment_profile` answers an
`AlignmentProfileRequest` (the alignment, the parameter, the stations, an
optional `step`) with an `AlignmentProfile`: pieces laid end to end along
plan distance (`ProfilePiece`), each stating its value at its start and at
its end and a **rate**, an interval holding every derivative of the value
along plan distance over the piece, and the station labelling its start.
The rate is the sampling certificate: between its ends the value can move
no faster, so over a piece of width `w`

```text
v(a + t) <= min(v(a) + rate.upper * t, v(b) - rate.lower * (w - t))
```

and the greatest value is bounded where those two lines meet. Where the
rate keeps one sign over a piece (a linear gradient over a parabolic
vertical curve, a clothoid's curvature, every cant transition) the extreme
is one of its ends and is exact as the law states it; elsewhere it is an
interval from the greatest value surely attained to that bound, and
`step` splits each piece of the law into stretches at most that long to
narrow it. A service states no piece whose rate it cannot bound: it
refuses the profile with the reason, so a value is never sampled without
a bound and called exact. The unsigned cant is the magnitude of the signed
one, split where it crosses zero; the stretch the crossing may lie in
takes every rate of either sign.

The value is the extreme, a plain number in the unit of `of` (metres for
`cant`). Its evidence names the stations where it may be attained (every
point where it is lies in one of them; a constant value held over a
stretch names the stretch), the first five of them. An alignment stating
no cant has none (an exact absence), a range running backwards, a station
no distance or several distances carry, one beyond the alignment's end or
a law without a rate bound leave the value not evaluated with the reason.
The trait's `measure_alignment_profile` refuses by default.

Rates of change along the alignment read the same profile, per metre of
plan length (the cant ramp of a transition, the change of gradient):

- `rate_along;of=…;station=<m>` is the derivative at the station: the
  rate of the piece holding it, and where two laws meet there the hull of
  both one-sided derivatives, which never claims a derivative the value
  does not have;
- `rate_along;of=…;station=<m>;over=<m>` is the change from the station to
  the station `over` further on, over the plan length between them (the
  same length unless a station equation lies between);
- `max_along` and `min_along` with `rate=true` are the greatest and least
  rate over a range: at most the greatest upper bound of any piece's rate
  and at least every piece's lower bound and mean slope, with the pieces
  whose rate may reach it as the stations.

A linear cant transition from 2.5 % to 6 % over 50 m changes by 0.07 % per
metre, within the rounding of its values. The vertical curvature at a
station is `max_along;of=vertical_curvature;from=<m>;to=<m>` with both
stations the same; `min_along` over a range is its tightest crest.

#### An alignment piece by piece

A limit on several values together, such as speed, radius and cant, has to hold at
every station, with the values of the same place. The member list
`alignment_pieces` cuts the alignment (from station `from` to station `to`, all of it
without them) wherever the law of its curvature, gradient, vertical curvature or
cant changes, where a cant turns over, and at station equations. Each piece states,
for `curvature`, `gradient`, `vertical_curvature`, `cant`, `cant_ratio` and `height`

- under that name every value it takes over the piece, as an interval;
- under `…_start` and `…_end` the value at either end, on this side of it: where an
  arc begins without a transition, the piece before ends straight and the arc's
  begins curved;

with `index`, the stations `from` and `to` and its `length`. "Where the
superelevation turns, water still runs off, at 0.5 % at least": the gradient and the
cant ratio, squared and added, are at least 0.005² over every piece and at its ends.

A formula on the intervals holds at every place of the piece where it holds at all;
where it fails at an end, it surely fails. Between, it stays open while the interval
is too wide to tell: `step` then cuts the pieces shorter, and each value is bounded
by how fast its law changes over the short piece, never interpolated. The interval is
therefore no rounding: its evidence is as exact as the law, its width is what is not
decided. An alignment stating no cant has `null` there; a law the service cannot
bound (a sinusoidal spiral, a vertical clothoid) leaves its own fields not evaluated
and the others as they are.

#### Alignment elements

Design guidelines relate consecutive elements: a clothoid's parameter to
the radius it leads into, one arc's radius to the next. The member list
`alignment_elements;layout=horizontal|vertical`, measured on an alignment
(`AlignmentServiceHandle::measure_alignment_elements`,
`AlignmentElementsRequest`), lists the elements of its plan or of its
gradient line in their order along it, each with:

| Field | Value |
|---|---|
| `index` | its place in the layout, from 1 |
| `kind` | `straight` (a line, a constant gradient), `arc`, `clothoid`, `transition` (another transition family), `parabola` or `other` |
| `type`, `element` | its type as the source names it (`CLOTHOID`), and its identity and type, as findings name it |
| `from`, `to`, `length` | the stations it runs between and its stated length (plan distance for a vertical element) |
| `start_curvature`, `end_curvature` | the signed curvature it states at each end, per metre: positive turning left in plan, in a sag in the vertical; zero where straight |
| `start_radius`, `end_radius` | the unsigned radius at each end; not evaluated where straight |
| `radius` | its one radius where both ends state the same (an arc, a parabola's parameter); `null` for a transition; not evaluated for a straight |
| `clothoid_parameter` | a clothoid's `A`, `A^2 = L / \|k_end - k_start\|`; `null` for any other kind |
| `start_gradient`, `end_gradient` | a vertical element's gradients; `null` in plan |

An element states its curvature at each end (`ElementEnd`): straight, a
signed radius, or none the service can read, with the reason. Curvatures,
radii and the clothoid parameter are derived from it in the engine
(`AlignmentElement`), never accepted from a service, each an interval
holding the exact value; an unread end leaves every field derived from it
not evaluated, never a straight or a default. The list's evidence is exact
exactly when every station is a point. Relate consecutive elements with
[`pairs`](./expressions.md#consecutive-members) by `index`: "a clothoid's
parameter is at least a third of the radius it leads into" is

```json
{"kind": "pairs", "function": "all",
 "over": {"kind": "measured", "name": "alignment_elements;layout=horizontal"},
 "by": {"kind": "property", "propertySet": "axioval:member", "property": "index"},
 "value": {"kind": "implies",
   "antecedent": {"kind": "compare", "operator": "equals",
     "left": {"kind": "previous", "operand": {"kind": "property", "propertySet": "axioval:member", "property": "kind"}},
     "right": {"kind": "literal", "value": {"type": "string", "value": "clothoid"}}},
   "consequent": {"kind": "compare", "operator": "greaterThanOrEquals",
     "left": {"kind": "previous", "operand": {"kind": "property", "propertySet": "axioval:member", "property": "clothoid_parameter"}},
     "right": {"kind": "divide",
       "left": {"kind": "property", "propertySet": "axioval:member", "property": "radius"},
       "right": {"kind": "literal", "value": {"type": "number", "value": 3}}}}}}
```

and a finding names the pair (`pairs #103 (CLOTHOID) → #105 (CIRCULARARC)`).
A clothoid from straight into a radius of 500 m over 100 m has
`A = sqrt(100 * 500) = 223.6 m`. An object that is no alignment, or an
alignment whose layout cannot be read, refuses the list with the reason;
the trait's `measure_alignment_elements` refuses by default.

#### Sections and clearance envelopes

Clearance profiles, member thickness at a station and cover in a section
are checked in the plane normal to an alignment. The **section** at a
station is the vertical plane through the centreline point normal to the
alignment's plan there; its coordinates are `lateral`, horizontal and
positive to the left of the direction of travel, and `up`, vertical, from
the gradient line, so a point of the section at `(lateral, up)` has that
`offset` and that `height_above_gradient`. Cant does not turn the frame:
an envelope that tilts with the cant is stated tilted.

`AlignmentServiceHandle::measure_section` answers a `SectionRequest` (the
alignment, a station, the bodies, never the alignment itself) with one
`BodySection` per body, an **interval region**: the oriented segments of
the body's mesh cut by the computed plane (the region to their left), the
band of every piece of the mesh within `radius` of the plane projected onto
it, and that `radius`, which covers the mesh's certified deviation and the
plane's numerical error. A point lies **surely** in the section when it is
in the cut and farther than the radius from the band, **possibly** when it
is in the cut or within the radius of the band. The engine derives the
area (`area`: the cut's area less or plus the band grown by the radius)
and the reach along `lateral` or `up` (`extent`: from the spread of points
proven inside to the spread of everything possibly inside) from that
region, never accepted from an adapter; a plane missing the body surely has
no extent. Evidence is exact exactly when every radius is zero.

- `station_section_area;alignment=<kinds>[;path=<steps>];station=<m>` is
  the area of the object's own body in the section at the station (an
  area; zero where the plane misses it);
- `station_section_thickness;…;station=<m>[;direction=up|lateral]` is how
  far that section reaches vertically (the default) or horizontally; none
  where the plane misses the body.

The station is the alignment's label; the service carries it to a plan
distance through the station equations, and a station no stretch or
several stretches carry is refused, as is one before the start or beyond
the end. A body that is unmeasured, whose mesh is no closed solid, or that
is measured through its parts (whose overlaps a cut would count twice) is
refused with the reason.

`envelope_intrusions;bodies=<objects>;envelope=<polygon>;from=<m>;to=<m>;step=<m>[;widening=@table][;cant=true]`
is measured on an alignment. The **clearance envelope** is a simple
polygon in section coordinates (`SectionPolygon`), for example
`envelope=-2:0,2:0,2:5,-2:5`, and swept from station `from` to station
`to` it is the volume of every point at `(lateral, up)` in it in the
section at any distance in between. The bodies are the objects of the
`bodies` kinds in the alignment's source (subtypes match).
`AlignmentServiceHandle::measure_envelope` answers an `EnvelopeRequest`
with one `Intrusion` per body: `Sure` with the distance where a point of
the body was proven inside the envelope, `Clear` when the body was proven
out of the whole swept volume, `Possible` with the stretch and reason
otherwise. The value is the count from the sure to the possible
intrusions, so a rule `envelope_intrusions… = 0` fails on a sure intrusion,
is not evaluated while one is only possible, and passes only when every
body is proven clear. The evidence names the intruding and the undecided
bodies (the first five of each). No body of the kinds is a count of zero; an
unmeasured body or one that is no closed solid refuses the value with the
reason, since it could hide an intrusion.

A clearance gauge follows the track. `widening=@table` moves the sides out in bends:
each row states a `radius` and by how much the `inner` and the `outer` side of the
bend move, and holds from its radius up to the next. The greatest radius holds for a
straight as well, so its two sides are alike, usually nothing; a radius below the
smallest stated is refused. `cant=true` turns the envelope and lifts it with the two
rails, by the cant the alignment states at each station. A service answers both only
where `envelopes_follow` says so. "Nothing stands in the gauge":

```json
{"kind": "compare", "operator": "equals",
 "left": {"kind": "property", "propertySet": "axioval:measured",
          "property": "envelope_intrusions;bodies=@obstacles;envelope=-1.9:0.8,1.9:0.8,1.9:4.7,-1.9:4.7;from=0;to=400;step=1;widening=@widening;cant=true"},
 "right": {"kind": "literal", "value": {"type": "number", "value": 0}}}
```

The sweep is sound between its samples: `step` is the declared plan
distance between sampled sections, but between two of them the service
bounds how far any point of the envelope can move and tests the body's
mesh in 3D against the envelope grown by that bound over the step, so a
body crossing the envelope between two samples, however thin, is found or
left possible, never passed. A step too coarse to decide is halved a
bounded number of times; what stays undecided leaves the body possible with
the reason. The trait's `measure_section` and `measure_envelope` refuse by
default, so a service that cuts nothing never answers with empty sections
or clear envelopes.

#### Sight distances along alignments

`available_sight_distance;station=<m>;eye_height=<m>;target_height=<m>[;eye_offset=<m>][;target_offset=<m>];range=<m>[;step=<m>][;obstacles=<objects>]`
is measured on an alignment (`sight_distance.rs` in the engine). The eye
stands in the section at `station`, `eye_offset` metres to the left of the
centreline (negative to the right) and `eye_height` above the gradient
line; the target stands in the section at the plan distance `d` further
along, at `target_offset` and `target_height`. The **available sight
distance** is the greatest `d`, up to `range`, for which the straight sight
line to every target up to `d` is clear of

- **the gradient line**, the road surface as the developed longitudinal
  profile states it: drawn over plan distance against height, the sight
  line stays strictly above the gradient line between eye and target, as
  the closed-form crest formula `sqrt(2 R) (sqrt(h_e) + sqrt(h_t))` takes
  it. Cross-fall, cant and the plan's curvature neither raise nor lower
  it, and the offsets do not enter this test;
- **the selected bodies**, in space: the objects of the `obstacles` kinds
  in the alignment's source (subtypes match), none without it.

`d` is plan distance along the alignment, not a station difference.
**Terrain** counts only as a selected body. A model whose ground is no
body (the usual case until terrain is read as a surface of its own) states
no terrain to this measurement, so the value says nothing about the ground
beside the road; the evidence says what the sight line was measured
against. Read it as the sight distance the gradient line and the selected
bodies leave, an upper bound on what terrain and vegetation not in the
model may leave.

`AlignmentServiceHandle::measure_sight_distance` answers a
`SightDistanceRequest` with a `SightDistance`: an interval sure to hold the
value and what was proven to block the sight line at its upper bound
(`SightObstruction::GradientLine` or `Body`). The sight line is **proven
clear** to every target up to the lower bound and **proven blocked** at
the upper bound, which is `range` when no blocked target was found before
it: the measure is capped at `range` by definition, so a clear view is the
exact value `range`. An obstruction that can be neither cleared nor proven
to block (a body grazing the sight line, a tessellated body, whose mesh
can clear but never prove a block, a gradient line within the evaluation's
error of the sight line) leaves the interval open between the last clear
and the first blocked target, never a clear sight line that was not proven
so. A range reaching past the alignment's end leaves the value open from
the end to `range`, said in the evidence. An eye station off the
alignment, an unreadable alignment, a gradient law without a certified
bound and an unmeasured obstacle refuse the value with the reason. The
handle refuses an answer about another request or naming a body the
request did not send, and the trait's method refuses by default.

Targets are looked at in steps of at most `step` (10 m by default), and
between two targets the sight line is bounded, never interpolated. Every
target of a step lies within `h (B1 + |u| B2 / speed)` of the one at its
middle (as for the clearance envelope), so the bodies are cleared for a
step when none comes that near the sight line to the middle target. For
the gradient line, moving the target by `δ` changes the height of the
sight line at a share `t` of the way by at most `t δ Δg`, where `Δg` is
the spread of the gradient over the stretch looked over, and the sight
line's clearance above the gradient line is bounded piece by piece from
the law's certified gradient. A step not proven clear is halved; the last
clear and the first blocked target are brought within a millimetre where
the proofs allow. On a synthetic parabolic crest of radius 3000 m, an eye
1 m and a target 0.15 m high measure 107.46 m, the closed form; a wall on
the inside of a level curve of radius 100 m ends the view where the chord
to the target passes its nearest corner.

**Along a whole road.** With `over=<m>` the eye may stand anywhere from the station to
that far on, and the value is the least of all their sight distances: a sight line
is called clear only where every one of them is, bounded by how far the eye and the
target move and how much the gradient varies between, and the stretch is halved
where that is not enough. The member list
`sight_distances;every=<m>[;from=<m>][;to=<m>];…`, with the other parameters as
above, cuts the road into stretches no longer than `every` and states each one's
`distance` so, with `index`, `from`, `to`, `length` and `ahead`, how far the road goes on
beyond it. No sight is measured past the road's end, so a rule asks for the lesser of
the stopping distance and `ahead`:

```json
{"kind": "aggregate", "function": "all",
 "over": {"kind": "measured", "name": "sight_distances;every=25;eye_height=1;target_height=0.5;range=200"},
 "value": {"kind": "compare", "operator": "greaterThanOrEquals",
           "left": {"kind": "property", "propertySet": "axioval:member", "property": "distance"},
           "right": {"kind": "min", "operands": [
             {"kind": "literal", "value": {"type": "quantity", "value": 120, "unit": "m"}},
             {"kind": "property", "propertySet": "axioval:member", "property": "ahead"}]}}}
```

The view is measured in the direction of the alignment. A service states by
`sights_over_stretches` that it honours a stretch; the handle refuses the request to
one that does not.

### What exact evidence means

Exact evidence states a measured value as the number computed, a point. It
says that the value carries no error of tessellation, modelling or
measuring: only the rounding of coordinates in double precision. Every
surface the value was measured from lies within 1 nm
(`axioval_engine::comparison::SURFACE_ROUNDING`) of where the source puts
it, so a length lies within 2 nm of the exact one. A turn or a move of a body
within 4096 m of the origin rounds its corners by about `1.5e-11` m, and a
body reaching farther is never measured exactly
([Command line](./cli.md#axioval-check)); the rest is what adapters read as
touching. A point is therefore no proof of the last digits: a wall 5 m long
turned by 30° may measure 5.000000000000001 m. The one exception to the
nanometre is a face set whose faces rounded corners bend by up to a
micrometre: it is measured as the corners it states.

No verdict rests on those digits. Two numbers of which one was measured on
geometry, or computed from one that was, are equal within the rounding, and
an equal value meets *at most* and *at least* and passes neither *less than*
nor *more than* (`Tolerance::measured`, in the one comparison every rule
uses). The rounding allowed is

| Value | Rounding | |
| --- | --- | --- |
| length `l` | 2 nm | a surface at either end |
| area `A` | `1e-7 m · √A`: 0.1 mm² for 1 m² | an outline of up to `100 √A`, a strip 2,500 times as long as wide |
| volume `V` | `2e-7 m · V^(2/3)`: 0.2 cm³ for 1 m³ | a surface of up to `200 V^(2/3)`, a plate a thousand times as wide as thick |
| share, angle, any other unit | `1e-8` of the larger number | two lengths from 0.4 m divided by each other |

A share of the value is right for a ratio or an angle only where the lengths
behind it are long enough, which the value does not tell. So whoever measures
or computes one states how far its lengths may move it, and that takes the
place of the share:

| Value | Rounding |
| --- | --- |
| a share of a measured area, length or volume: `plan_coverage`, `counterpart_uncovered_share`, `effective_share`, `effect_covered_share`, `boundary_covered_share`, `cap_coverage`, `unallocated_share`, `contact_share`, and the volume ratio of `containment` | that of the whole from the table above on either side of the quotient; at most `1e-6` for a whole of 1 cm² or 1 cm³ and more, whose outline is no strip |
| an angle of a face: `slope`, `slope_along`, `cross_fall`, `gradient_direction`, `tilt`, `azimuth`, `angle_to` between faces, and the pieces of `face_pieces` | what a nanometre at its corners turns the face: 2 nm over the least height of the triangle that turns least, more where a steep or a gentle face makes the angle change faster |
| the direction of a footprint: `bearing` of the long axis, `angle_to`, `skew` | 2 nm over the short side of its rectangle, of either footprint |
| the direction of an axis or of true north, in `bearing` and `azimuth` | 2 nrad, as finely as its components are written |
| `compactness`, `area-ratio`, a stated value per measured area or volume | the areas' and volumes' own, carried through the quotient; what the source states adds none |
| a run's slope, rise over length `l` (`slope_limits`) | `2 nm · (1 + slope) / l`: 1.4e-8 at 0.15 m, 2e-9 at 1 m |
| a winder angle between two nosings (`winder_angle_*`) | 2 nm over each nosing's length, added |
| a step length `2r + g` | 6 nm, three lengths |
| the spread of risers, goings (`riser_tolerance`, `going_tolerance`) or run slopes (`slope_tolerance`) | twice that of one |
| a value an expression computes | what the arithmetic makes of its operands' roundings: a sum adds them, a quotient of 2 nm lengths is off as a slope is, a function by its slope, the least of several by the most of any |

The value itself is reported as computed, never widened by its rounding, and
is exact as before. A service states the rounding of a face's direction with
its normals (`FaceNormal::turned_by`), built-in code that of any value it
measures (`Measurement::within`); a property resolved carries it
(`Property::rounding`). A value without a statement is judged by the first
table.

A value whose rounding is more than `1e-6` of it, or of one (a run, a nosing or
a face of a few millimetres), cannot be told from its neighbours: near a limit
it is not evaluated.

Some values state none. Counts and what the source states (`inclination` and
the coordinates of a placement, `opening_area`, profile dimensions) carry no
rounding. `scan_coverage` holds the scan's accuracy in its interval, which is
far wider. `obstruction_angle` keeps the share of its value, which covers its
2 nm where the obstacle rises 0.2 m or more above the point looked from,
however far away it stands. A comparison of coordinate systems and of parking
bays allows an angle the tolerance its rule declares. Where a rule groups
objects by a value or compares two properties (`unique-value`,
`consistent-value`, `property-comparison`, clash labels), a share or an angle
is still equal to another within `1e-8` of itself.

It widens equality only. A value beyond a limit by more than the rounding
never meets it, and an interval reaching beyond it on both sides of a limit
still straddles. What the source states (`stated_length`, a property, a
literal) takes none: `0.95 m` and a value one digit in the last place away
differ, as the decimals they are read from do.

The rule holds wherever a rule compares through that comparison: in an
expression, a selector, a property comparison and the bounds a capability
judges its values and items by. Four kinds of question are answered on the
computed number: which band of a table or catalogue a measured value falls
in, `floor`, `ceil` and `round` of one, which member is the least or
greatest, and what a provider decides while measuring (whether a counterpart
lies within a radius, whether a route is wide enough), by the allowances its
section states.

### Stated rather than measured

`level_height` is a storey's height to the next storey of the same spatial
parent, which the IFC adapter states: storey elevations are the world
heights of their placements (in metres through the project's length unit),
siblings are the storeys the same `IfcRelAggregates` parent aggregates, and
the highest storey has none (an exact absence). A tilted storey, a sibling
at the same elevation or unreadable, and a storey aggregated twice are
refused. The engine forwards the name to the host's property resolver.

Exactness is stated by the measurement, never inferred from a point: a
tessellation measures points too. A value the engine measures itself is
exact exactly when the geometry service's evidence is (and, for a thickness
square to a face, the face's normals'). Built-in code states it by the
variant it answers (within `Measurement::Within`, where it states a rounding
too): `Measurement::Value` is never exact, a point included;
`Measurement::Rounded` is exact, its interval holding only the rounding of
exact arithmetic; `Measurement::Cited` is exact as its `exact` says, as the
capability measuring it cites its own evidence; and a member is exact as
its `exact` says, unless a field is cited inexact itself. An exact point is
a quantity (or a number) with exact evidence. Anything else is a `measured`
value, an interval sure to hold the exact value, its evidence exact only
where the measurement states it. Sums, differences and shares of measured
values round outward, so the interval holds the exact result; a sum of
float lengths is never a point claimed exact. A count found on inexact
evidence is cited as such:

```json
{"type": "measured", "value": {"lower": 0.045, "upper": 0.055, "dimension": "length"}}
```

A property selector or `property-comparison` compares an interval with its
bound only where every value it may take gives one answer; one that
straddles the bound leaves the object not evaluated
(`incomplete_evidence`). `extent_z < 0.05 m` selects a 40 mm pipe, not a
100 mm one, and leaves a mesh between 45 and 55 mm undecided. A comparison
of two measured values (a door's `bottom` against its space's) takes every
pair the intervals allow. `exists` and `isNotEmpty` hold for any measured
value. Other capabilities reading values (`property-value` literals, sums)
leave an interval not evaluated rather than pick a point in it.

Without the service a value needs, the resolver answers
`PropertyResolutionError::MissingService`, the same for every object; the
runtime reports it once per rule and source (`missing_service`), as it
collapses every object-level missing service. A body the service cannot
measure is unavailable for that object.

## Source facts

The set `axioval:source` (`axioval_ir::SOURCE_SET`) states what an evidence
session knows about an object's source, as text (several values as a list):
`discipline` (`SOURCE_DISCIPLINE`), the discipline the session declares for
the source, and the metadata the `source` selector reads, `fileName`,
`application`, `schema`, `project`, `timestamp`, `viewDefinition`,
`lengthUnit`, `areaUnit`, `volumeUnit`, `fileSize` (a whole number of bytes),
`author` and `organization`. The values of the source's georeference are
there too: `coordinateReferenceSystem`, `geodeticDatum` and `verticalDatum` as
the source names them, `eastings`, `northings` and `originHeight` as lengths,
`mapScale` as stated and `mapRotation`, the direction of the model's x axis on
the map anticlockwise from east; a source stating no map conversion has none of
them (an exact absence). A source with no declared
discipline has none (an exact absence); a metadata field the source never
records is not recorded. Outside an evidence session the set is a missing
service. Any other name in the set is refused when the ruleset compiles.
Expressions read it like any property, so a rule over a federation can
judge each discipline on its own:

```json
{"kind": "implies",
 "antecedent": {"kind": "compare", "operator": "equals",
                "left": {"kind": "property", "propertySet": "axioval:source", "property": "discipline"},
                "right": {"kind": "literal", "value": {"type": "string", "value": "architecture"}}},
 "consequent": "…"}
```

## Derived values

A ruleset's `values` name expressions once ([Expressions](./expressions.md)), evaluated for every object, and every reader reads them like a property of the reserved set `axioval:value` (`axioval_ir::VALUE_SET`): selectors, expressions (also as a `derived` node), `property-predicate` and the other property capabilities, takeoff columns, grouping keys and classification rows.

```json
{"values": {
  "margin": {"name": {"default": "Cover margin", "translations": {}},
             "expression": {"kind": "subtract",
               "left": {"kind": "property", "propertySet": "Pset_Concrete", "property": "Cover"},
               "right": {"kind": "literal", "value": {"type": "quantity", "value": 30.0, "unit": "mm"}}}},
  "short": {"name": {"default": "Cover too short", "translations": {}},
            "expression": {"kind": "compare", "operator": "lessThan",
              "left": {"kind": "derived", "name": "margin"},
              "right": {"kind": "literal", "value": {"type": "quantity", "value": 0.0, "unit": "m"}}}}}}
```

- A value may read stated, measured, classified and other derived values. Compilation orders them so each follows those it reads, and refuses one reading an undeclared value or a cycle, naming it: `value `a`: the values read one another: a → b → c → a`. It type checks each value as it would a requirement, and the types reach every expression that reads them.
- A value reads no rule parameter: it is the ruleset's, not one rule's.
- A value may list other objects (an aggregate, `argmin`, `argmax`, `pairs`), and answers as the same expression written into the rule does. It reads those objects' own values too, as long as no value reaches itself that way.
- The engine evaluates each value at most once per object in a run and caches it. Classifications and groupings derived before the rules read the values as far as they are derived then; rules read the final ones.
- A number with a unit is a quantity: exact when it is a point computed from exact reads only, otherwise a `measured` interval (a point computed from an approximation included), whose evidence is never exact. Text, enumeration values, truths, dates and date-times are themselves, and `null` is an exact absence. An interval of plain numbers is read only by expressions; anywhere else it cannot be read. A value that cannot be computed leaves its reader not evaluated with the reason.
- Its evidence is located at `axioval:value/<name>` and cites the locators of every read it was computed from.

A decimal literal states a value as a source does: `30 mm` is the double nearest 0.030 m, the same one a source stating `0.030` holds, so a cover of exactly 30 mm meets a 30 mm bound rather than straddling it.
