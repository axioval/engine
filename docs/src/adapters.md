# Independent adapters

Adapters are peers around the source-neutral engine. No adapter receives special privileges.

## IFC

`axioval-ifc` provides a production IFC2X3, IFC4 and IFC4X3 STEP path for exact direct properties:
strict bytes become a SHA-256 fingerprinted `EvidenceSession`; IFC objects become
source-qualified Axioval objects; and `ifc-properties::exact_property` backs the
session's property service with occurrence/type provenance and exact absence.
The service asks `ifc-properties`' `PropertyIndex` (0.8.1, openbimrs/ifc#352),
built once per session on the first request: it validates every property
relationship once and answers exactly what the free functions answer,
refusals included, so resolving a property of every object is linear in
objects plus relationships instead of their product (3,000 walls with one
property set each: 4.4 s before, 42 ms after).
The property resolver owns and declares the same source/revision/fingerprint/schema
snapshot registered by the session; mismatched service composition is rejected.
Parser diagnostics, unsupported schemas, malformed traversal, conflicts, and
unsupported values fail closed.

STEP is read strictly (`ifc-step` 0.5): a malformed record refuses the whole
file. The one tolerance is a REAL written without the decimal point ISO
10303-21 requires (`1E-05`, `-2E3`), which common exporters write and whose
meaning is not in doubt. It is read as the real it spells, so no record is
dropped, and every such token is reported as a
`step.real-without-decimal-point` integrity warning located by its byte
offsets. A token that is not a number (`1E`, `1EE2`) is still a parse error.
`read_ifc_step` gives the model the session reads, for hosts (the CLI's
geometry bridge, `axioval-host-ifc-axiolid`) that read the bytes again.

The session's objects are every `IfcObject` occurrence, every `IfcContext`
(an IFC4 `IfcProject` or `IfcProjectLibrary`; in IFC2X3 `IfcProject` is an
`IfcObject`) and every `IfcTypeObject` (`IfcWallType`, IFC2X3 `IfcDoorStyle`),
each with its entity name as kind and its GlobalId alias. Each answers its
property sets, attributes, classifications and materials, and is an end of the
relationships it takes part in. A type object answers its own
`HasPropertySets` (`ifc-properties` 0.5.1, openbimrs/ifc#193), with the same
`type:` provenance its occurrences report for those sets; it is typed by
nothing, so its `axioval:type-attributes` are absent, and it has no placement,
body or leaves (a door type is not a door). A rule selecting objects by a
classification, a property or no class at all therefore checks type objects
too. Every other instance (`IfcMaterial`, `IfcTaskTime`,
`IfcSurfaceStyleRefraction`, a relationship) is no object: it is a resource
object, which a rule checks only by naming its class (see *Resource objects*
below).

A present property reports the IFC type its value was written with (`IFCLABEL`,
`IFCBOOLEAN`, ...) as `Property::data_type`, upper case whatever the file used.
A value is carried when its defined type's base in the file's release maps without
loss: every `STRING`-based type (`IfcLabel`, `IfcDuration`, ...),
`INTEGER`- and `NUMBER`-based integers (`IfcCountMeasure`),
`IfcBoolean`, and `IfcReal` or dimensionless `NUMBER` reals. Other real-valued
measures are converted to SI through their unit (see *Measures*).

An `IfcLogical` true or false is a boolean. Its unknown (`.U.`) states no
truth value, so the property holds no value: it is present and null, exactly
as a property written `$`, with its declared type `IFCLOGICAL`, just as an
attribute's `.U.` is an exact absence (below). A required property or an
IDS facet with a value is therefore not met by it, and a prohibited one is.
An unknown inside a list, bounded or table value is refused, since an
element of a composite value is never null.

Date and time types are read as dates, in property sets and attributes alike, and
keep their declared type and the same evidence locator as any other value:
- `IfcDate` (`YYYY-MM-DD`, an `xs:date`) is a `Date`, keeping a time zone it
  states (`2022-01-01+00:00`); such a date never equals the unzoned date of
  the same day (see [Dates and date-times](./capabilities.md#dates-and-date-times));
- `IfcDateTime` is a `DateTime` when it states a UTC offset (`2026-09-27T10:00:00+02:00`
  or `...Z`). Without one its instant is unknown: the property is refused as
  incomplete (`PropertyResolutionError::Incomplete`, naming the value), never read
  in a guessed zone and never downgraded to text;
- `IfcTimeStamp` (seconds since 1970-01-01, UTC; IFC2X3 and IFC4) is a UTC `DateTime`.

Text that is not the type's ISO 8601 form, or a day that does not exist, is an
invalid value (`PropertyResolutionError::InvalidValue`).

Quantity sets (`IfcElementQuantity`) resolve like property sets
(`ifc-properties` 0.4.0, openbimrs/ifc#66): `Qto_SpaceBaseQuantities.NetFloorArea`
is an area quantity in SI. So do the attributes of predefined property sets
(`ifc-properties` 0.4.1, openbimrs/ifc#149) such as `IfcDoorLiningProperties`,
`IfcDoorPanelProperties` and their window counterparts: a set is found by its
`Name`, or by its entity name when it states none, and `LiningDepth` is a length
in SI with its declared type (`IFCPOSITIVELENGTHMEASURE`). An enumeration
attribute (`PanelOperation`) is its constant as text, typed by its
enumeration (`IFCDOORPANELOPERATIONENUM`), and an unset optional attribute is
`null` with its declared type.

The other simple property kinds (`ifc-properties` 0.4.1, openbimrs/ifc#150)
map onto the IR's composite values, every scalar in them read as a single
value of its declared type, with the unit the kind states for it:
- an `IfcPropertyEnumeratedValue` is its selected item, a `List` of them when
  several are selected, and `null` when none is;
- an `IfcPropertyListValue` is a `List`, `null` when it states no element;
- an `IfcPropertyBoundedValue` is a `Bounded` value (lower and upper bound,
  and in IFC4 the set point), `null` when it states none of them;
- an `IfcPropertyTableValue` is a `Table` of its defining and defined values,
  each column in its own unit, `null` without rows;
- an `IfcPropertyReferenceValue` whose `PropertyReference` is `$` (optional
  since IFC4) references nothing and is `null` with no declared type;
- an `IfcComplexProperty` or `IfcPhysicalComplexQuantity` (`ifc-properties`
  0.5.2, openbimrs/ifc#208) is `Complex`, present with no declared type: it
  groups its members and is no value of its own. Its members are not
  carried.

The declared type is the one every scalar of the value declares; a table
whose columns declare two types reports none, and every table reports its
columns' types as `Property::column_types`. The request is refused, never
answered as absent, when:
- two quantities carry the requested name;
- a property set and a quantity set share the requested set name;
- the requested attribute of a predefined set is an entity reference;
- the value is an `IfcPropertyReferenceValue` referencing an entity, which
  the IR cannot carry;
- a complex property's members hold each other (`ComplexCycle`), or nest
  deeper or wider than the library follows;
- a quantity's value is `$`, is not a number, or is cut off by a truncated
  record (`ifc-properties` 0.5.0, openbimrs/ifc#138): it is never read as 0
  and never as absent, so a rule over it is not evaluated.

`IfcNumericMeasure`, the measure of IFC4X3 `IfcQuantityNumber`, has no unit
and is a plain number.

Any other absence is exact.

The session also enumerates an object's properties through
`exact_properties_where` (`ifc-properties` 0.4.1, openbimrs/ifc#78): the
traversal, validation and refusals are those of `exact_property`, so an
exact set and name enumerate what they resolve, and an empty answer is a
proof. Quantities and predefined-set attributes are enumerated like
properties, an occurrence value overrides an inherited one of the same set
and name, and ambiguity is refused per source. Only selected members must
be readable: a selected reference value referencing an entity refuses the
answer, a complex property is listed as resolved. A set of a reserved name is never selected.
A selected set whose `HasProperties` or `Quantities` is `()` or `$` exists
and holds nothing: `exact_property_sets_where` (`ifc-properties` 0.5.0,
openbimrs/ifc#186) lists it, the enumeration names it in `empty_sets`, and a
property requested in it by name is absent. An empty set sharing its name
with a set that holds members is still malformed and refused.

Direct-property completeness does not imply relationship completeness. The IFC
session registers an exact relationship-selection service: a relationship
identity is the entity name, in the source's own release, of an objectified relationship type (for
example `IfcRelContainedInSpatialStructure`, `IfcRelVoidsElement`), and a
supertype such as `IfcRelConnects` covers every concrete subtype present. End
slots are read from the bundled normative schema, not a hand-written table.
Every answer carries a scan locator naming the type and instance count, which is
what makes an empty selection exact. A malformed instance, a dangling reference,
a relationship type whose ends are not object references (such as
`IfcRelDefinesByProperties`), or an object from another source refuses the whole
answer rather than dropping an edge. The adapter does not depend on Axiolid and
does not own geometry policy.

The same service answers the source-neutral relationship kinds
(`RelationshipKind`, identities `axioval:relationship.<kind>`), each mapped
onto the one objectified relationship type stating it in every release:

| Kind | IFC relationship (relating end to related ends) |
|---|---|
| `containment` | `IfcRelContainedInSpatialStructure` (spatial structure to elements) |
| `aggregation` | `IfcRelAggregates` (whole to parts) |
| `voids` | `IfcRelVoidsElement` (element to opening) |
| `fills` | `IfcRelFillsElement` (opening to filling element) |
| `space-boundary` | `IfcRelSpaceBoundary` and its subtypes (space to bounding element) |
| `type` | `IfcRelDefinesByType` (type to occurrences) |
| `group` | `IfcRelAssignsToGroup` and its subtypes (group, system or zone to members) |
| `connection` | `IfcRelConnectsElements` and its subtypes (element to element) |

A kind is an ordinary relationship identity: it is a step of a `related`
selector or traversal `path` (`axioval:relationship.fills:backward`), and it
is refused exactly as its IFC type is. Besides per-anchor selection, the
service lists every edge of a relationship among a universe of objects at
once (`RelationshipSelectionServiceHandle::edges`, a
`RelationshipEdgesRequest` answered by `CompleteRelationshipEdges`): the
same index, the same scan locator and the same refusals, so model
comparison relates every object of a revision with one request per kind.

An instance that leaves a schema-required end empty (`$`) is handled
separately, because real exporters do it routinely: second-level virtual space
boundaries often carry no `RelatedBuildingElement`. By default such an instance
also refuses the answer, since its missing edge could touch any object. A
request built with `with_absent_ends(AbsentEndPolicy::Skip)` answers from the
edges that exist instead and cites every skipped instance as
`relationship-absent-end:<instance>:<attribute>` evidence. The capability
parameter `skip_absent_relationship_ends` opts a rule in; the default stays
strict.

`RelationshipSelectionServiceHandle::incomplete_edges` lists those instances
with the objects each omitted end may be (`IncompleteEdge`), so an answer that
a missing edge cannot change need not be refused. The attribute's declared type
bounds them (`IfcElement` for `RelatedBuildingElement`), and for a space
boundary so does its `PhysicalOrVirtualBoundary`, required in every release:

| Stated | The omitted `RelatedBuildingElement` may be |
|---|---|
| `VIRTUAL` | an `IfcVirtualElement` or an opening (`IfcFeatureElementSubtraction`), as the entity's rule `CorrectPhysOrVirt` demands; never a wall, a slab or another physical element |
| `PHYSICAL`, `NOTDEFINED` or nothing readable | any `IfcElement` |

IFC4 and IFC4X3 require `RelatedBuildingElement`. IFC2X3 declares it
optional, so a boundary there leaving it `$` omits nothing and refuses nothing;
only one without its `RelatingSpace` does. `adjacent-across` reads this list
(see [typed host services](./services.md)); every other reader of the stated
relationship refuses or skips as above.

The session also registers a `SourceIntegrityServiceHandle`. Its scan uses the
same end reader, so it always lists exactly the instances a strict request
refuses on: an absent required end is a `relationship.absent-required-end`
**warning**, while a dangling or wrongly shaped end is a
`relationship.malformed` **error**. Hosts show these beside the report whether
or not any rule skipped them.

The session binds to the one release the file header declares: IFC2X3 TC1
(`IFC2X3_TYPE_SYSTEM`), IFC4 ADD2 TC1 (`IFC4_TYPE_SYSTEM`) or IFC4X3 ADD2
(`IFC4X3_TYPE_SYSTEM`, the bSDD `ifc/4.3` dictionary), whose properties
`ifc-properties` (0.4.1) resolves exactly. Classifications
(`ifc-classification` 0.3) and systems, zones and spatial placements
(`ifc-systems` 0.3) are read with the IFC4X3 table too (openbimrs/ifc#194), so an IFC4X3-only element such as
`IfcRoad` is classified; should the classification library ever bind another
release than the session's, its classifications are refused. A header naming
any other release (IFC4X1 and IFC4X2 included, which no reader here is
verified against), several releases, or none is refused rather than read with
the wrong tables. The IFC crates link only the release tables a build names
(their `ifc2x3` ... `ifc4x3` features); the workspace names IFC2X3, IFC4 and
IFC4X3, and a reader that should ever meet a release whose table is not
linked answers `UnsupportedSchema`, which the adapter refuses with its
reason, never reads as absent. The session declares that release's type system on its
snapshot, so package concepts bind to IFC names (see
[Concept binding](./concept-binding.md)), and registers that release's entity
inheritance from the bundled normative schema for `includeSubtypes`.

### Distribution networks

The session registers a `DistributionNetworkServiceHandle` stating the model's
ports: every instance of `IfcPort` or a subtype, the element nesting it
(`IfcRelNests`, IFC4 and IFC4X3) or connected to it
(`IfcRelConnectsPortToElement`, the IFC2X3 form, read wherever the release
declares it), the `FlowDirection` an `IfcDistributionPort` states
(`.SOURCE.`, `.SINK.`, `.SOURCEANDSINK.`, `.NOTDEFINED.`; `$` is none), and
the ports `IfcRelConnectsPorts` joins with its `RealizingElement`. Ends are
read by the relationship service's own reader, slots from the release's
schema. A relationship instance omitting a required end, a connection of
anything but two ports and a direction outside the enumeration refuse the
network; a port nested in no element or in several is stated so, and the
engine decides what that leaves open. The completeness proof is
`network-scan:ports=<n>:IfcRelNests=<n>,…`, each port `port:<id>` and each
relationship `relationship:<id>`. System membership
(`IfcRelAssignsToGroup` to an `IfcDistributionSystem`,
`IfcRelServicesBuildings`) is read as any stated relationship is.

### Resource objects

The session's objects are its `IfcObject` occurrences, `IfcContext`s and
`IfcTypeObject`s. Every other instance is a resource object: the session
registers a resource service that lists, for a class a rule names, every
instance of it (of its subclasses too with `includeSubtypes`), each under its
STEP instance number and with its GlobalId alias when it is an `IfcRoot` with
a valid and unique one (a relationship). An object class (`IfcWall`), a class
with object subclasses and `includeSubtypes` (`IfcRoot`), and a class the
release does not declare list none. Nothing is listed for a class no rule
names, so a model's points and loops are never read as objects.

A resource object's attributes are read as an object's are (see
*Attributes*). Its classifications come from the resource-level
relationships (see *Classifications*). Property sets are the source's only
for materials, read through `ifc-properties`' material readers
(`exact_material_property`, `exact_material_properties_where`,
`exact_material_property_sets_where`; 0.5.3, openbimrs/ifc#218) with the
values, units, refusals and empty sets of an object's:
- in IFC4 and IFC4X3, every `IfcMaterialDefinition` (a material, layer,
  layer set, profile, profile set, constituent or constituent set) carries
  the `IfcMaterialProperties` naming it (`HasProperties`); a set without a
  name is keyed `IfcMaterialProperties`. A layer's sets are its own, never
  its material's;
- in IFC2X3, an `IfcMaterial` carries its `IfcExtendedMaterialProperties`,
  keyed by `Name`, and the typed `IfcMaterialProperties` subtypes, each a
  predefined set named by its entity (`IfcMechanicalMaterialProperties`)
  whose attributes are its members, `Material` excluded.

A material without sets carries no property, an exact absence. Every
property request on any other resource object is refused, never read as
absent.

### Classifications

The session registers a classification service backed by
`ifc-classification`. For each object it returns every assignment, direct or
inherited from the object's type, as the classification system's name and
the chain of codes from the assigned item up to the root. A selector matches
the leaf code, or any code in the chain when `includeDescendants` is set;
a `codePattern` matches codes the same way, and a selector without a code
matches any assignment in its system.

A resource object is no `IfcRoot` and cannot be named by
`IfcRelAssociatesClassification`. Its classifications are the
`IfcClassificationReference` of every `IfcExternalReferenceRelationship`
naming it (IFC4 onwards, through `ifc-classification`; other external
references classify nothing) and, for a material, the classifications of
every `IfcMaterialClassificationRelationship` classifying it (through
`ifc-material`). A malformed relationship of either kind refuses every
resource object's classifications, never an object's.

IFC2X3 hierarchies are flat: a reference's `ReferencedSource` may only name
the system itself. A file that chains references anyway is refused rather
than flattened. An assignment whose system the file does not state is
neither a match nor a mismatch, and the object is reported as not evaluated.

### ifcZIP

`read_ifc_zip` reads the one model of an ifcZIP archive and
`import_ifc_zip_session` reads it into a session exactly as
`import_ifc_session` reads the plain file: the same bytes, the same
fingerprint, the same objects and answers. `is_ifc_zip` tells an archive
from a STEP file by its first bytes, which no STEP file starts with.

- Every member path is checked before anything is read: an absolute path, a
  `..` component, a backslash, a NUL or a symbolic link refuses the archive.
- A model member ends in `.ifc` or `.ifcXML`, ignoring case. Exactly one is
  read; none, several, or an IFC-XML one (not read yet) is refused with the
  members named. Any other member (a readme, a thumbnail) is ignored.
- The source document is the archive and the member,
  `building.ifczip/models/building.ifc`, so two archives holding a member of
  one name stay two sources.

### ifcXML

`import_ifc_xml_session` reads an ifcXML document into a session through the
same path as a STEP file: `ifc-xml`'s codec parses it into the model the
STEP codec would produce, and the session is bound from that model, so an
ifcXML model answers every rule as its STEP form does. `read_ifc_xml` gives
hosts the model itself (the geometry bridge meshes it), with the same refusals, and
`is_ifc_xml` tells an XML document from a STEP file by its first bytes. The
source is `ifc-xml:<document>`.

Two layouts are read, told apart by the root element:

- **The buildingSMART XSD configuration** (ISO 10303-28 as the release XSD
  declares it), for IFC4 ADD2 TC1 and IFC4X3 ADD2: a root in one of that
  release's ifcXML namespaces, without a `schema` attribute. Entities nest
  and are defined in place, `ref` references carry `xsi:nil`, subtypes are
  named by `xsi:type`, inverse attributes supply the attribute they invert,
  and typed values are `-wrapper` elements. The codec's XSD reader
  (`ifc-xml` 0.4, `XmlCodec::xsd`) numbers entities in document order, so
  object identities are `#1`, `#2`, ... in the order their start tags appear.
- **The codec's own layout**: a root naming its release in a `schema`
  attribute (IFC2X3, IFC4 or IFC4X3), attributes named by that release.
  Entity ids `i42` are the objects `#42`, so a model written to ifcXML from
  STEP keeps every identity.

Both are read schema-strict: every value is typed from its attribute's
declaration, never from its text (`Name="1"` is the label `'1'`), and the
codec refuses an entity or attribute the release does not declare, a value
its declaration does not admit (a decimal comma in a real included), and a
dangling or wrongly typed reference. Positional attribute names (`a0`,
`a1`, ...) are refused: they do not say which attribute a value is. A root
in neither layout, an ifcXML namespace of another release (IFC2X3's
included), and a release the adapter does not read are refused too. Before
the codec parses, no start tag may hold more than 256 attributes or 8
namespace declarations, so a hostile document's cost stays bounded.

Anything else is refused (`IfcSessionError::Xml`), never read in part.
Element names may be in any case and are stored upper case, as STEP writes
them. An ifcXML member of an ifcZIP archive is still refused.

### Source metadata

The session states what the file says about itself for `source` selectors
(see [Source selectors](./capabilities.md#source-selectors)): `application`,
the `ApplicationFullName` of the `IfcApplication` every `IfcOwnerHistory`
names as `OwningApplication`, and `project`, every `IfcProject.Name`. Both
are read over the whole file, so a file without owner histories states no
application, exactly. An owner history whose application is not an
`IfcApplication`, or a name that is not text, leaves the field unread, so a
selector over it is not evaluated rather than a non-match. The schema comes
from the snapshot; the file name is the host's to state.

### Attributes

The property service answers the reserved attribute sets from the entity
itself. In `axioval:attributes`, the property name is the attribute's name in
the file's release schema, matched ignoring ASCII case: `Name` is an
`IfcSpace`'s number, `LongName` its name, and `PredefinedType` its
enumeration. `axioval:type-attributes` reads the same attributes from the
type object `IfcRelDefinesByType` assigns, so `Name` there is the
construction type. The evidence locator names the instance
(`attribute:#12:LongName`), or the relationship and the type object
(`type-attribute:#40:#30:Name`).

- Text, enumeration, boolean, integer and unit-free real values are
  answered, and so is a select holding a typed value, read as that type.
- An attribute referencing another instance (a select naming an entity,
  `IfcRelConnectsPathElements.RelatingElement`) is a `Reference` value
  naming that instance; a reference to an instance the file does not hold
  is refused as incomplete.
- An unset attribute (`$`), an empty aggregate (`()`), a logical unknown
  (`.U.`, which states no truth value), an attribute the entity does not
  declare, and an object without a type are exact absences.
- An object typed by two type objects is a conflict.
- A measure such as `IfcBuildingStorey.Elevation` is converted to SI with
  the project's default unit, as described under *Measures*. Aggregates
  stating members and derived values are refused.

### Measures

A measure is a number in a unit: the explicit `Unit` of a property,
otherwise the project's default unit of its kind. Property values and
attributes of a measure type go through `ifc_properties::exact_unit`
(0.3.0). It resolves the effective unit to an exact SI scale, with an offset
for degrees Celsius, and follows conversion-based and derived units. The
value becomes a quantity in SI (`240` mm reads as `0.24` m); a ratio or
count becomes a plain decimal. A decimal prefix (milli, centi, kilo)
converts the decimal the file states exactly, to the double nearest the
converted decimal (`axioval_engine::decimal::coherent`), so `950` mm is
the same double as a rule's `0.95` m, not a rounding step above it; any
other scale multiplies. A door's lining and panel thicknesses are
converted the same way. A measure whose unit cannot be resolved is
refused rather than read as a bare number, and so is a plain scalar
(`IFCREAL`, `IFCINTEGER`) that carries a unit. Causes include no
`IfcProject`, no project unit of the needed kind, or an ambiguous
assignment. A single property value refused this way, or an `IfcDateTime`
without an offset, is still a stated value of an exactly declared type: the
property service answers it as `PropertyResolutionError::UnreadableValue`
with that type (`IFCMASSMEASURE`) and the property's locator, so its
presence and type are judged and its value is not. A composite value (list,
bounded, table) holding one stays refused as incomplete, as do attributes.

`IfcSoundPressureLevelMeasure` and `IfcSoundPowerLevelMeasure` (IFC4 and
later) are levels in decibels, `QuantityDimension::Level`. No scale into SI
exists for them, so `exact_unit` maps no unit to either and the adapter
reads the assigned one from the model: the property's own `Unit`, else the
project's `SOUNDPRESSURELEVELUNIT` or `SOUNDPOWERLEVELUNIT`. IFC names no
decibel among its SI units, so a unit is one when it is named `dB` or
`decibel` and states no dimensions, or is derived from such a unit alone.
Any other unit is refused with the reason, and a project assigning none
states decibels.

### Presentation layers

`axioval:presentation.Layer` is read from `IfcPresentationLayerAssignment`.
The adapter looks for layer assignments on:
- the object's shape representations;
- their items;
- the representations that `IfcMappedItem`s map in, which is how a type's shared geometry reaches its occurrences.

The value lists every distinct layer, sorted by name (`["A-AXIS", "A-WALL"]`). An object without a shape, or with no assigned layer, has none. A model
without any `IfcPresentationLayerAssignment` records no layers: every request is answered `NotRecorded`, never absent, so a layer rule is reported not
applicable to that source. The locator names the object and each assignment, in the order of the layers (`layer:#4:#82,#80`).

### Surface transparency

`axioval:task` is read from the `IfcTaskTime` an `IfcTask` refers to, and in IFC2X3 from the `IfcScheduleTimeControl` an `IfcRelAssignsTasks` assigns to it (several are refused). A duration is an ISO 8601 text of fixed length (`P5D`, `P1W`, `PT36H`; years and months are refused), in IFC2X3 a number in the project's time unit, seconds unless it states one. `IfcRelSequence` is a relationship like any other, so "no predecessor ends on or after a task's start" is:

```json
{"kind": "aggregate", "function": "none",
 "over": {"kind": "path", "path": ["IfcRelSequence:backward"]},
 "value": {"kind": "compare", "operator": "greaterThanOrEquals",
           "left": {"kind": "property", "propertySet": "axioval:task", "property": "ex:finish"},
           "right": {"kind": "property", "propertySet": "axioval:task", "property": "ex:start", "of": "subject"}}}
```

`axioval:presentation.Transparency`, and `Colour`, `Red`, `Green` and `Blue` from the same surfaces' `SurfaceColour`, is read from the presentation styles of the object's body through `ifc-style` (0.3.0). Only body representations count (`Body`, `Body-FallBack`, or no identifier), and within them each representation item:

- takes the styles of its own `IfcStyledItem`, or, without one, those of the `IfcPresentationLayerWithStyle`s it is on. This is the cascade of `ifc-style`'s `resolve_item_style`, applied over an index built once per model, and a test pins the two to agree;
- takes, when an `IfcMappedItem` has no surface style of its own, the styles of the items of the representation it maps in, which is how a type's shared geometry reaches its occurrences;
- is drawn with the styles of the object's material when it has no surface style of its own: each `IfcMaterial` of the material that applies (as for `axioval:material`) carries them in its `IfcMaterialDefinitionRepresentation`.

The item's own style is authoritative, as IFC defines it: a material style never overrides a styled item, it only draws the items nothing else styles. Only `IfcSurfaceStyle`s count; a curve, fill-area or text style says nothing about a surface. A surface style's transparency is the `Transparency` of its `IfcSurfaceStyleShading` or `IfcSurfaceStyleRendering`; unset, it is `0.0` (opaque), the value the schema states. IFC2X3 shading has no transparency and is opaque; its rendering has one, and its styles are unwrapped from `IfcPresentationStyleAssignment`.

The value lists every distinct transparency, ascending (`[0.2, 0.7]` for tinted glazing in a tinted frame), so a selector states whether `any` or `all` surfaces must satisfy a comparison; several styles are never averaged or picked from. An object without a body, or whose body has no styled surface and whose material carries no style, has none (an exact absence). The locator names the object and the contributing surface styles, those of the material after `material:` (`transparency:#5:material:#56`).

Refused rather than guessed:
- a surface style without a shading element (only textures, lighting, refraction, or an externally defined style): it states no transparency;
- two `IfcStyledItem`s on one item: a conflict.

An object whose styled glazing sits in an unstyled frame and has no styled material lists only the glazing: an unstyled item states nothing, and is not assumed opaque.

`GlazingReader` answers the same question item by item for a geometry host measuring the glazing of a door's leaves (`ItemGlazing`, #205): the outermost `IfcMappedItem` above the item with a surface style of its own, else the item's own style, decides it (a transparency above 0 is glazing, 0 is not, styles stating both decide nothing); an item with no style takes its product's material styles only where every material is styled and they agree. A frame and a glass constituent that disagree, an unstyled material or none leave the item undecided: IFC does not say which material an item is made of, and its shape is never read as its material.

### Materials

`axioval:material` is read from `IfcRelAssociatesMaterial` through
`ifc-material` (0.3.0), in the release the file declares (IFC2X3 or IFC4).
An association on the object wins; without one, the
association of its `IfcRelDefinesByType` type object applies, so a wall
without its own material takes the layer set of its wall type. The adapter
reads:
- an `IfcMaterial`: its name and category;
- an `IfcMaterialLayerSet`, directly or through an
  `IfcMaterialLayerSetUsage`: its name, each layer's material, thickness,
  name and category, and the total thickness (`IfcMlsTotalThickness`);
- an `IfcMaterialConstituentSet`: each constituent's material, name,
  category and fraction;
- an `IfcMaterialProfileSet`, directly or through an
  `IfcMaterialProfileSetUsage`: each profile's material, name and category;
- an `IfcMaterialList`: each material's name and category.

`Names` collects every non-empty name and category among these, and each
member material's name and category, as IDS matches a material value.

Thicknesses and fractions are converted from the project's units as
described under *Measures*, or refused. A unit the file does not resolve
refuses that measure alone: the names and members are exact without it. The locator names the object, where
the association came from, the association and the entity that holds the
value: `material:#1:type:#40:#41:#32/#20` is layer `#32`'s material `#20`,
associated by `#41` with type `#40`; a usage adds `usage:#36`. An object
with no association, directly or through its type, has no material.

- Two associations on the object, or on its type, and two type objects are
  conflicts.
- A malformed material, a lone layer, constituent or profile associated
  directly, and an `IfcMaterialProfileSetUsageTapering` (two profile sets)
  are refused.
- An attribute the file's release does not declare cannot be stated, so its
  property is absent: an IFC2X3 `IfcMaterial` has no category, and an IFC2X3
  `IfcMaterialLayer` no name or category. IFC2X3 has no constituent or
  profile sets.

The same resolved association answers the material-layer service
(`MaterialLayerServiceHandle`, `layer_sets.rs`), which the member list
`layers` reads; `axioval:material` is unchanged by it. An
`IfcMaterialLayerSet` reached through an `IfcMaterialLayerSetUsage` states
the direction its layers stack in: `LayerSetDirection` `AXIS1`, `AXIS2` or
`AXIS3` is the first, second or third axis of the element's
`ObjectPlacement` (the frame `frames.rs` answers), and `DirectionSense`
`POSITIVE` or `NEGATIVE` whether the layers run along it or against it,
the first layer at the start. A layer set associated without a usage (a
type's, with no usage on the occurrence) states no direction, so the
inside of its element is never decided. Each `IfcMaterialLayer` (and
`IfcMaterialLayerWithOffsets`) gives its material's name (none where
`Material` is `$`, an air gap), `Name`, `Category`, `LayerThickness` in
metres through the exact length unit (a unit that does not resolve refuses
that thickness alone), `IsVentilated` (`.U.` read as unstated) and
`Priority`; an attribute the release does not declare is unstated. The
evidence names the association as `axioval:material` does
(`material:#19:occurrence:#308:usage:#307:#306`). An element without
material has no layers; a single material, a constituent set, a profile
set (a tapering usage too) and a material list are refused by name, never
read as layers, and two associations are a conflict.

Structural grids (`StructuralGridServiceHandle`, `grids.rs`) are the model's
`IfcGrid`s, placed as products are, or in the model's own frame without an
`ObjectPlacement`. `UAxes`, `VAxes` and `WAxes` are the families, `AxisTag` the
tag. An axis is straight along an `IfcPolyline` or `IfcIndexedPolyCurve` whose
points lie on one line and along an `IfcLine`, circular along an `IfcCircle` or an
arc index; an `IfcTrimmedCurve` of a line or a circle and an `IfcCompositeCurve`
of one segment are read as what they hold. A trim is taken at its point where it
states one, else at its parameter in the project's angle unit, which has to be
stated. Any other curve is handed on by its entity's name.

Documents and approvals (`DocumentServiceHandle`, `documents.rs`), which the
member lists `documents` and `approvals` read, come from
`IfcRelAssociatesDocument` and `IfcRelAssociatesApproval`, of the object and of
its type. An `IfcDocumentReference` and the `IfcDocumentInformation` it points to
are one document: the information identifies and describes it, the reference's own
location comes before the information's. In IFC2X3 an information lists its
references instead (`DocumentReferences`), a location stands only on a reference
(several different ones are joined by `, `), and dates are entities. The day of
an approval is that of `TimeOfApproval` (IFC2X3 `ApprovalDateTime`).

### Bodies

`axioval:body` is read from the product's body representation (`Body`,
else `Facetation`, else one without an identifier, never an `Axis` or
`FootPrint`) through `ifc-geometry`'s `body_description` (0.4.0,
openbimrs/ifc#147), the same reader the geometry lowering is built from, so
the facts and the meshed body cannot disagree. Each geometric item is one
entry, `IfcMappedItem`s resolved: a column placed from its type's shared
geometry reads as if its extrusion were authored in place, and `Mapped`
says it was not. An element with no body of its own states the items of its
parts' bodies under `Parts.` instead (#508). For every swept-area solid the adapter states its profile
(`IfcProfileDef` families from rectangle to Z shape, with the IFC attribute
names as dimension names), the solid's placement in world coordinates, and
for an `IfcExtrudedAreaSolid` its depth and world direction. An
`IfcArbitraryClosedProfileDef` and an `IfcArbitraryProfileDefWithVoids`
state their outline and voids as vertices through `ifc-geometry`'s
`profile_outline` (0.4.1, openbimrs/ifc#166), from `IfcPolyline` and
line-only `IfcIndexedPolyCurve` boundaries in the exact length unit. An
`IfcArcIndex` segment or any other curve family refuses the outline facts
alone (`Unavailable`), never chorded; the rest of the profile stands. An
IFC4X3 `IfcSectionedSolidHorizontal` is a `sectioned-spine` item
(`ifc-geometry` 0.9, openbimrs/ifc#307), with no profile facts of its own.

Lengths go through the project's exact length unit and angles through its
plane-angle unit (`ifc_properties::exact_unit`). A length unit that does
not resolve refuses the whole body; a plane-angle unit that does not
resolve refuses only the angles the file states in it (profile slopes, a
revolution's angle), and the geometry description itself where the body
holds one. `PositionAngle`
and `Extrusion.Inclination` come from direction vectors and need no unit. The locator names the object, the representation, the mapped
items followed and the item (`body:#30:#37:#35>#33`), and for a profile
fact the profile entity (`body:#10:#19:#18:profile:#14`).

- An object that is no `IfcProduct`, or has no body representation, has
  no body: every name is absent.
- An `IfcOpeningElement` without a body representation is described by its
  `Reference` representation, the void a Reference View authors it as
  ([#473](https://github.com/axioval/engine/issues/473),
  `body_description_for`), when it has exactly one: an extrusion with its
  profile and placement, a face set as a `tessellation`. Every other
  product with a `Reference` alone has no body.
- An item family or profile family the reader does not describe, an open
  profile swept as a solid, a dangling reference, a mapping that scales or
  mirrors a swept solid, and a placement it cannot compose refuse the whole
  body.
- `Mirrored` is the sign of the determinant of each item's frame
  (`ifc-geometry` 0.4.3 `BodyItem::item_world`, openbimrs/ifc#185), every
  `IfcMappedItem`'s `MappingTarget` composed, for every item kind: a B-rep
  mapped by an operator whose `Axis2` opposes `Axis3 × Axis1` is mirrored.
  A degenerate frame refuses it, and a body whose items disagree is a
  conflict.
- An optional attribute the file leaves unset is absent even where the
  schema defines a default; the adapter reports what the file states.

### Object frames

The IFC session registers an object-frame service (`ObjectFrameServiceHandle`; see [typed host services](./services.md)) without geometry. An `IfcProduct`'s frame is its `ObjectPlacement`: the `IfcLocalPlacement` chain is composed by `ifc-geometry`'s placement resolver, the same composition that places meshed bodies, so frames and geometry agree. The slot is read from the file's release, so IFC2X3 and IFC4 are both covered.

- Each link's `IfcAxis2Placement3D` or `IfcAxis2Placement2D` gives the axes. An omitted `Axis` or `RefDirection` takes the schema default, and a `RefDirection` not perpendicular to `Axis` is projected onto the plane normal to it (`IfcBuildAxes`). Local X, Y and Z become right, forward and up.
- The composed origin is converted from the project length unit to metres through `ifc_properties::exact_unit`. A project whose length unit cannot be resolved exactly is refused, never read as metres.
- IFC placements cannot mirror: `IfcAxis2Placement3D` derives Y as Z × X, so every frame is right-handed. A component mirrored in plan by placing it with `Axis` (0,0,-1) is reported as that rotation, with up pointing down and forward along -Y. Mirroring stated in a representation (an `IfcCartesianTransformationOperator` of a mapped item) is not part of the placement and does not change the frame.
- IFC does not state a product's front. The placement's Y axis is an authoring convention, not a statement of which side a component is used from, so every IFC frame reports `ObjectFront::NotStated`.
- A product without an `ObjectPlacement`, and an object that is not a product, is `NotPlaced`. `IfcGridPlacement`, at the object or anywhere in its chain, is refused as unsupported. Cyclic, over-deep or otherwise malformed chains and parallel `Axis` and `RefDirection` are refused as unreadable.

The locator names the object and its placement chain from the object upwards: `placement:#33:#32<#24<#12`.

Door leaves come from `openbim-ifc`'s `door_operation` (0.7.0, openbimrs/ifc#148), which joins the door's placement, its `OperationType` (the occurrence's or its type's; both stated must agree) and its `IfcDoorPanelProperties` (the occurrence's own sets, else its type's), and cites the IFC4 documentation for each convention: leaves lie on the placement's x axis, partitioning `OverallWidth` by `PanelWidth`, and a swinging leaf opens towards local +y. The adapter depends on the facade with `geometry-select` and `properties` only, so no codec and no geometry kernel come with it; the derivation lives there because it joins two sibling crates.

- `SINGLE_SWING_*`, `DOUBLE_DOOR_SINGLE_SWING`, `DOUBLE_SWING_*`, `DOUBLE_DOOR_DOUBLE_SWING`, `SWING_FIXED_*`, the sliding operations and `ROLLINGUP` are placed; the hinge side is the operation's side seen from above, and the other side for a placement turned over (`Axis` (0,0,-1)).
- `NOTDEFINED`, `USERDEFINED`, revolving, folding and lifting operations, the two `DOUBLE_DOOR_SINGLE_SWING_OPPOSITE_*` operations (which do not say which leaf opens towards +y), panels contradicting the operation and conflicting operation types are refused (`Refused`); a missing operation type or `OverallWidth` is `NotStated`.
- A door without any panel set is read from its operation type where that determines the leaves: `SINGLE_SWING_LEFT` and `SINGLE_SWING_RIGHT` have one leaf as wide as `OverallWidth`, `DOUBLE_DOOR_SINGLE_SWING` and `DOUBLE_DOOR_DOUBLE_SWING` two equal ones (#424). Such leaves have no depth, and the locator says `panels=derived-from-operation-type`. Of every other operation the missing set is `NotStated`.
- The lining thickness is `IfcDoorLiningProperties.LiningThickness` and each leaf's depth its panel set's `PanelDepth`, through the exact project length unit; the occurrence's own lining set governs, else its type's, and several are refused. The panel's offset across the wall (`LiningOffset`, `LiningToPanelOffsetX`) is not applied: IFC defines it only by figures that disagree.
- The locator names the door, the operation and the sets: `door-operation:#20:SINGLE_SWING_LEFT:panels=#30:lining=#40`. Derivations are cached per door.

Window panels are leaves too, from `openbim-ifc`'s `window_operation` (0.7.2, openbimrs/ifc#170), the window counterpart of `door_operation`: it joins the window's placement, its partitioning (the occurrence's `PartitioningType` or its `IfcWindowType`'s, both stated must agree; IFC2X3 `IfcWindowStyle.OperationType`), its `IfcWindowPanelProperties` and, for a split window, the mullion and transom offsets of its `IfcWindowLiningProperties`. Panels tile the placement's XZ plane and open towards local +y. An object `door_operation` calls no door is tried as a window; one that is neither is `NotADoor`.

- Single, double and triple partitionings are placed. A side-hung panel is a `Swing` leaf, a tilt-and-turn panel a `TiltAndTurn` leaf, a top- or bottom-hung one a `Tilt` leaf, a sliding one `Slide` along its width or height, and `Removable` and `Fixed` panels neither swing nor tilt. Each leaf carries the panel's height; its swing sector lies in the plane of its bottom edge, its tilt sector in the vertical plane through the low end of its top or bottom hinge. The hinge side is the operation's hand seen from above, and the other side for a placement turned over.
- `NOTDEFINED` and `USERDEFINED` partitionings, pivot, `OTHEROPERATION` and `NOTDEFINED` panels, panels contradicting the partitioning, conflicting partitionings and a split whose offset lies outside the window are refused (`Refused`); a missing partitioning, `OverallWidth`, `OverallHeight`, panel set, lining set or offset a split needs is `NotStated`.
- The lining thickness is `IfcWindowLiningProperties.LiningThickness`, chosen as for doors, and each leaf's depth its panel set's `FrameDepth`. Lining, mullion and transom thicknesses are not applied to the panels.
- The locator names the window, the partitioning and the sets: `window-operation:#20:DOUBLE_PANEL_VERTICAL:panels=#30,#31:lining=#40`.

### Coordinate system

The IFC session registers a coordinate-system service (`CoordinateSystemServiceHandle`) without geometry. It reads the model context: the one root `IfcGeometricRepresentationContext` whose `ContextType` is `Model`.

- `WorldCoordinateSystem` is resolved by `ifc-geometry`'s axis-placement reader, the reader that places bodies, and its origin is converted through the exact project length unit, never read as metres.
- `TrueNorth` gives the plan direction of north.
- A coordinate operation whose `SourceCRS` is the model context gives the map conversion, resolved by `ifc-georef` (built without its `transform` feature, so no geometry kernel): an IFC4/IFC4X3 `IfcMapConversion`, an IFC4X3 `IfcMapConversionScaled` or an IFC4X3 `IfcRigidOperation` with length coordinates. It states `TargetCRS.Name`, `Eastings`, `Northings`, `OrthogonalHeight` (a rigid operation's `FirstCoordinate`, `SecondCoordinate` and `Height`), and `XAxisAbscissa`/`XAxisOrdinate` and `Scale`, which take the schema's stated defaults (no rotation, scale 1) when unset; a rigid operation is a translation. A scaled conversion's equal `FactorX`/`FactorY`/`FactorZ` fold into the scale; unequal ones are refused by name, since a map conversion holds one scale. The offset is in the target's `MapUnit`; an unstated one is the project length unit, as IFC prescribes, and is marked so (`MapConversion::map_unit_by_default`, evidence locator `…:#<conversion>:map-unit-project-default`), never presented as stated. Whatever `ifc-georef` refuses (a dangling, mistyped or shared `SourceCRS`, a stated `MapUnit` it cannot resolve, a plane-angle rigid operation) refuses the coordinate system with its reason.
- The site placement is the `ObjectPlacement` of the file's one `IfcSite`, composed by `ifc-geometry`'s `PlacementResolver` as object frames are, its origin in metres through the exact project length unit. A file without a site states none (`Absent`); several sites, an unset or grid placement and a placement that cannot be resolved exactly leave it `Unknown` with the reason. The evidence locator ends in `:site:#<id>` when a site is read.
- A file without a model context states no coordinate system. Several root model contexts state one coordinate system when each states the same: world frames equal as resolved (one placement, or placements stating the same numbers; compared exactly, not within the contexts' precision), the same true north, and the same map conversion or none. Model contexts stating different frames, several operations from one context, or operations only from something else are refused. IFC2X3 has no `IfcMapConversion`, so its files state no map conversion; property-set conventions for georeferencing IFC2X3 are not read.

### Integrity warnings

Besides relationship ends, the integrity scan reports two schema cardinality
violations as warnings: an element contained by more than one spatial
structure (`spatial.contained-twice`), and a zone grouping something other
than zones, spaces and spatial zones (`zone.member-not-spatial`). Both come
from `ifc-systems`; rules still see every containment the file states.
A REAL the file writes without its decimal point is a
`step.real-without-decimal-point` warning, once per token.

### GlobalId aliases

Object identity stays the STEP instance (`#42`), which is unique in a file but
renumbered by every export. Each object also carries its `IfcRoot.GlobalId` as
an external id in the `ifc-globalid` scheme (`IFC_GLOBAL_ID`), the identity
issue exchange and model comparison need.
A host keeping measurements between revisions knows an object again by it too
([ADR 0008](./adr-0008.md#identity-across-revisions)).

The alias is attached only when a consumer can trust it. A GlobalId that is
unset, not 22 characters of the IFC alphabet, or has a leading digit above `3`
(which does not fit a 128-bit UUID and would collide with another id) is
reported as `identity.invalid-global-id`. A GlobalId claimed by more than one
`IfcRoot` instance, relationships and type objects included, is reported once
as `identity.duplicate-global-id` and attached to none of its claimants. Both
are warnings: the object stays checkable and only loses its alias.

The alias is also how a host matches the copies a derived model keeps of
another model's objects (#390): the IFC to Axiolid host
(`axioval-host-ifc-axiolid`, `Options::with_derived_from`) pairs an object
of the derived source with the original's object of the same GlobalId and
class, and supersedes it only once their bodies are confirmed one in the
shared world frame. An object without a trusted alias is never matched by
id; the host may pair it by its body alone (`Matching::ByIdOrGeometry`),
only where exactly one object of each side has it. Neither adapter
matches anything: the IFC adapter states the alias, the Axiolid adapter
measures the bodies, and the host composes the two (see
[CLI](./cli.md#derived-models)).

## City models

`axioval-city` holds what every city model format shares: a checked
`CityModel`, and `session`, which binds one into an `EvidenceSession` with
city objects under their ids, attributes as properties, parents and children
as relationships, and the identity onto the reference system the file names as
coordinate system. `axioval-cityjson` reads CityJSON 1.1 and 2.0 into it
(`import_city_json_session`) and `axioval-citygml` CityGML 2.0 and 3.0
(`import_city_gml_session`), so a building is one object whichever encoding it
came in. None depends on an IFC crate or a geometry
kernel. A host that measures a city model reads the same bytes with
`read_city_json` or `read_city_gml` and takes each object's polygons at a level of detail from
`CityModel::shape`, each coordinate computed on decimals and rounded once; `axioval-host-ifc-axiolid` meshes them and places them beside
the IFC models. See [City models beside a model](./city-models.md).

## Point clouds

`axioval-pointcloud` reads LAS, LAZ and E57 point clouds and measures bodies
against them, as the engine's `PointCloudService`. It is a geometry adapter
without objects: no session, no source, and no IFC crate or geometry kernel.
A host opens each file (`PointCloudFile::open`), names the surfaces points
are wanted near (`ScanIndexBuilder::near`, which takes the `BodySurface` any
proximity service hands out), streams the points through its own placement
into the builder, and registers the finished `ScanIndex`.
`axioval-host-ifc-axiolid` does so with `Options::with_point_clouds`. See
[Point clouds beside a model](./point-clouds.md).

## Axiolid

`axioval-axiolid` supplies geometry evidence for any source capable of exposing Axiolid-compatible geometry handles. A proprietary CAD adapter can use it directly without importing OpenBIM or IFC.

A host states one of three things about each object: its mesh (`with_mesh`, or
`with_tessellated_mesh` for curved parts), that it has **no body**
(`with_no_body`, e.g. a storey or zone), or that its body is **unmeasured**
(`with_unmeasured`: it exists but could not be meshed). The last two differ on
purpose. A bodiless object is skipped wherever every other object is a
candidate obstacle. An unmeasured one has an unknown extent, so contact
refuses while one of the request's candidates is unmeasured, space
measurements refuse while one exists that could affect them, and
free-space checks refuse it as an obstacle. Treating an unmeasured slab as
absent would make a wall above it look unsupported, exactly.

The contact of a body is where, in plan, one of its faces looking to the side
asked and one of a counterpart's looking back lie within the request's gap of
each other, measured vertically, and reach no farther into each other than its
intersection (#567). Each pair of facing triangles has a clearance linear over
the plan both cover, so the part within both limits is cut out exactly, and the
union of the parts counts a spot once. The area it is a share of is the body's
own footprint, which its faces looking up, or down, cover (#565); an upright
sheet has none and refuses. An open surface has no outside, so its faces look
both ways, and it lies on the side asked where it reaches beyond the subject.

A refused contact, footprint or proximity measurement names its cause: the
object without a measured body and the host's reason, the curved body whose
touching part is unknown, or what the overlay or the mesh's audit refused. An
object declared with `with_shapeless` reads `the model states no body for …`, a
fact about the model and not a limit of the engine.

Bodies whose corners were rounded by nanometres before they were written keep
a contact (#510). It is measured as written first; where the overlay refuses
faces that near, where the nearest distance is positive but within both
bodies' rounding to single precision, or where a counterpart misses the side
asked by no more than that, it is measured within bounds that hold the
contact meant, never as exact: the least area lies within the limits whatever
the deviations, the greatest may. So is a side sloping against its counterpart
where the rounding of a length moves the line at which it leaves the limits by
more than the share is judged to. Ends no farther apart than the rounding are
level, and a level counterpart is on the side asked.

A bodiless object may carry a **void** (`with_void`,
`with_tessellated_void`, or `with_unmeasured_void` with the reason it could
not be meshed): the solid of space an opening keeps free. It stays bodiless,
so no service iterating bodies sees it and `mesh` answers `None` for it.
`AxiolidProximityService::measuring_voids` is the view of the same geometry
that measures it as the solid of its void (a host registers it with
`ProximityServiceHandle::with_voids`), and the vertical extent service
measures its vertical and directional extents; its evidence carries
`;void:<object>` (see [Openings as voids](./clash.md#openings-as-voids)).

A whole with no body of its own is measured as the union of its parts'
registered bodies (`compose`, `with_composed_body`); evidence about it
ends in `;union:<whole>=<n>-parts`. How a body was obtained is the host's
to state, and the adapter carries it into the evidence of every
measurement of it: `with_applied_openings` for a host whose body already
carries some openings' voids (`;applied-openings:<host>=<opening>+...`),
and `with_whole_openings` for a body the host subtracted some wholes'
openings from, a part cut by an opening voiding its whole and each whole
composed from it (`;whole-openings:<body>=<opening>+...`). Nothing is
subtracted in the adapter: the IFC host decides which parts an opening
cuts and meshes them cut (see [the CLI](./cli.md)).

A host may also state a box an unmeasured body lies within
(`with_unmeasured_bound`, in world metres), or several boxes it lies within
the union of (`with_unmeasured_bounds`), such as `parts_bounds` of a whole
whose parts could not be composed (`parts_bound` is the one box around
them). The body stays unmeasured; the boxes only say where it cannot be,
and a measurement is refused only where one of them reaches. One invalid
box, or none, is no bound; more than 256 are joined into one. `AxiolidSpaceService` refuses a space's
measurement only for the unmeasured objects that could change it, each
refusal (`SpaceError::Unmeasured`) naming the aspect and those objects:

| Aspect | Unmeasured objects that refuse it |
|---|---|
| clear height | the space itself |
| duplicates | spaces whose box meets the space's extent |
| overlaps | the request's elements (every declared object without one) whose box meets the space's extent |
| top or bottom cap coverage | the cap's elements whose box comes within 1 µm of that cap's plane over the space's plan extent |
| boundary gaps | the bounding elements whose box meets the space's plan extent (coverage is judged in plan) |
| unallocated regions | any declared space, slab, roof or storey member |

A boundary stretch is covered where the point halfway along it stands on a
bounding element's footprint, within a nanometre and the rounding of the
coordinates, so a wall flush with the side covers it. An upright face covers
only the points on it, not those in line with it, and a point too near that
reach to tell is refused.

Boxes are judged with a 1 µm margin for the rounding of placing them; an
object bounded by several boxes counts where any one of them does. An
unmeasured object without a box, or with one that is not finite or is
inverted, may be anywhere and refuses every space as before.
`AxiolidProximityService::enclosing_boxes` answers the boxes an unmeasured
body lies within (cut to its enclosing solid's), so a rule can leave out a
body that cannot matter; they never say the body reaches them. The support
counts read no body, so they count an unmeasured slab and never refuse.

Duplicates, overlaps and cap coverage rest on plan areas from the plan
overlay, which refuses a whole input over one sliver: the shadow of a
near-vertical face whose corners lie within its tolerance
(`RepeatedVertex`, `ZeroArea`). As for clash pairs, those slivers are
left out (`planar::bounded_plan_overlap`, `bounded_footprint`) and their
area, rounding included, bounds what they could add, counting only the
slivers whose box meets the other footprint's. Each decision holds for
every area the bound allows or is refused: a duplicate needs mutual
containment at both ends, an overlap's inclusion, containment class and
`SpaceOverlap::reading` must agree at both ends (one that is dust either way
and never an intersection is left out), and a cap element is cited only
where it surely covers more than dust. A reported area must not move by
more than the overlay's own grid snapping of the space's footprint
(`planar::snapping_area`, axiolid/kernel#173), and a cap measured
covered a hair past its own area within that snapping is fully covered.
A partial overlap that is higher than the request's contact width, or that
wide clear of the space's floor and ceiling, and whose upper
area reaches `OVERLAP_AREA_EPSILON_M2` also carries a `PlanDepth` (#425): whether the shared plan
region holds a disc wider than `OverlapRequest::contact_width_metres`.
A region whose upper area is below that of such a disc is not deeper
without any work; otherwise the region is eroded by a disc of half the
width (`planar::morphology`, held to the disc budget): the inscribed
erosion leaving anything is deeper, the circumscribed one leaving
nothing is not, and the two disagreeing is refused. Slivers left out, of an
area `a` together, reach no point of a disc farther than `t` from the
region, `a = 1.2 t²`, so the region grown by `t` must erode to nothing too,
or it is refused (#564). The reading is taken at the requested width,
never `NEG_INFINITY`, and an overlap that stays undecided is refused. A
negative or non-finite width is `SpaceError::InvalidQuantity`.
A refused plan area is never read as zero. Every such refusal, and every
overlay refusal left after the slivers are out, is
`SpaceError::Refused` with its reason (the overlay's error by name), not
the bare `Unavailable` of a body that could not be read.

A tessellated space or candidate is bracketed by its chord deviation `d`
(#305), never refused for being near. Its vertical bounds are its mesh's
lowest and highest points widened by `d`, narrowed by extent bounds the
host certifies (`with_extent_bounds` from an exact boundary,
`with_vertical_extent_bounds` from the construction's stated height,
`certified_vertical_extent`; combined where both are given): a slab
whose certified top is the floor stays out of the space. A plan area widens by the band its outline
may move, `2·d·ℓ + π·d²` per outline edge of length `ℓ` (for a shared
area only the edges within the other footprint's box). Clear height of a
tessellated space is the interval of its vertical bounds
(`ClearHeightEvidence::try_bracketed`), and cap coverage brackets both
areas (`CapCoverage::try_bracketed`): covered at least by the elements
surely at the cap's plane, their outlines moved in, at most by every
element possibly there, moved out. `space-validation` decides a height
or a cap grade only where both ends agree and otherwise leaves the space
not evaluated. Duplicates are decided where containment and the 1 µm
span match hold or fail at both ends of the bracket. The overlap of a
tessellated pair is stated within bounds (#564): its height between the
least and the most the vertical bounds allow, its area widened by the band,
its class by the widened areas or by one outline lying within the other
farther than both deviations, how far it stays clear of the space's floor
and ceiling, and its depth at the contact width `w` by the
meshes' shared region at two others. A disc of `w` in the true region leaves
one of `w - 2d` in the meshes', and the other way round, so no disc of
`w - 2d` is contact and one wider than `w + 2d` an intersection. Between, as
where the height or the clearance straddles `w`, the overlap is refused, naming both bodies
and their deviations.
A boundary point is covered by a tessellated element only farther than
its deviation inside its outline, missed only farther outside; between,
with no other element covering it, the gaps are refused, and so are a
tessellated space's own (its boundary is chords). What a deviation could
tip stays refused by name (`SpaceError::Approximate`); a deviation that bounds nothing
refuses. Unallocated regions beside any tessellated storey body, a body
curved or with a face warped off its plane, are refused by name
(`SpaceError::Refused`, incomplete evidence, #454): a region states its
area as a point, and the deviation can join two regions closer than `2·d`
or part one at a neck narrower than that, which no band on an area
bounds. Evidence stays exact, since every decision holds for every body
within the deviation; a bracketed clear height names the space in its
locator (`:within-chord-deviation=`).

`AxiolidPlanAreaService` measures plan footprints and footprint overlaps
through the same plan overlay. A planar mesh measures exactly. A tessellated
mesh with chord deviation `d` and footprint perimeter `P` measures within
`2·P·d + π·d²`, the area of the band where the true and meshed boundaries can
differ.

The corners of a body written turned and rounded lie nanometres off one
another in plan. Its footprint is then read as one whose corners each lie
within the rounding of coordinates to single precision, `D / 2²³` for a body
`D` across and at most 1 µm, of where they were meant: corners within twice
that of one another are one, and what both leave open counts as deviation.
Such a footprint's area and perimeter are intervals holding the ones meant,
never exact, also where the overlay could unite the coordinates as they are.
A slit no wider than twice the rounding is none; one hardly wider leaves the
perimeter unavailable. Recesses, sections and corridor ends are read of the
same footprint, about a point of its own where it lies far out (#541).

An uncovered area is the footprint less its overlap with the union of the
cover's footprints grown by a radius `r`. A disc has no exact polygon, so each
projected cover triangle is grown by a regular 16-gon inside the disc and by
one around it (the convex hull of the triangle's vertices moved to the
polygon's vertices): the true area lies between the two results. Both
polygons reach exactly `r` along the plan axes, so only the rounded corners
of a grown cover can differ, and they do not where the corner lies outside
the element. A tessellated cover with deviation `d` is bracketed between
growth by `r − d` and `r + d`; when `r < d` the inner growth is the measured
cover widened by its band. The element's own band widens both ends. The
evidence is exact exactly when the two ends coincide. A cover member that is
unmeasured, undescribed or a group that cannot give a footprint refuses the
measurement, never zero. The 0.3.0 overlay's region dilation is not used: it
does not state on which side of the true offset its polygon lies.

Every plan overlay the adapter's shared plan helpers build (footprints,
overlaps, uncovered areas, elevations, zones and setbacks) is held to two
**overlay budgets** (#419, #433). The kernel builds it under a memory
budget of its own (axiolid-overlay 0.3.19, `overlay_within`): 1 GiB, or
the check's memory budget where that is smaller. Its subdivision charges
what it is about to hold before allocating it, and the overlay is refused
by name as soon as the charges pass the budget. Before that, the pairs of
edges of its operands whose boxes meet are counted exactly, in
`O(n log n)` for `n` edges, and past 50,000,000 pairs the overlay is not
built: the kernel's budget does not reach the snap to its grid and the
chain reduction that run before its charges, nor the box pairs it tests
without keeping anything, whose time grows with the pairs (some 0.2 µs a
pair). Before these budgets, the shadows of a finely faceted beam grown
one by one, each a long, thin fan lying over every other along the beam,
asked for gigabytes and the allocation failure aborted the host. A grown
triangle is handed over as fans from each corner's run of hull vertices
and one fan of the runs' ends, so only a handful of its edges are as long
as the shadow. An uncovered area whose triangles are past either budget
is measured again over the united footprints: the cover's union grown edge
by edge (the union itself and each boundary edge's hull with the growth
polygon, which is the grown union exactly) against the element's union.
The overlay snaps a union by up to `δ` (`10⁻⁷` of the largest coordinate,
at least a metre), so the sure part grows the united cover by `δ` less,
the possible part by `δ` more, and both lose and gain the area the
snapping may move along the element's outline: the bracket is never a
point, and the locator ends in `;united`. Past the budgets there too, the
measurement is refused, naming the budget: the element is not evaluated,
and every other element and rule keeps running.

The kernel is first handed a smaller budget, from the overlay's edges and
pairs, so a small overlay never holds the check's memory budget for the
whole gigabyte; refused there, it is tried again under four times what
the kernel had charged, up to the cap, and one whose charge is already
past the cap is refused at once. The kernel's charges do not depend on
its budget, so whether an overlay is built, and the refusal's numbers,
depend on its operands and the cap alone, never on the attempts or on
what else runs.

Every other arrangement the adapter hands the overlay is held to a budget
as well (#432): the walkable plans and band footprints behind routes and
walkability, containment and support coverage, shelf lengths, envelope
membership, plan sections, space-boundary coverage, effective coverage,
circulation contacts and walkability's possible pieces and portal zones.
Unions of ring soups are held to both overlay budgets as plan overlays
are (`union_soup_within`). Booleans of two regions have no budgeted call
in the kernel, so they count their pairs within 4,000,000, which bounds
their memory too; one-sided disc morphologies (a footprint grown by a
range or a reach, a floor eroded by a body's radius) count the pairs of
the disc's hulls along every edge, within the 16,000,000 a placement
search's disc steps take. Each is admitted against the check's memory
budget while it builds. Past either, the measurement is refused by name
before anything is built: shelf lengths with their own `OverBudget`
error, envelope membership per object it leaves open
(`EnvelopeUndecidedCause::OverBudget`), both read as a resource limit,
every other service in its message, which names the budget. A refusal is a function
of the operands alone (and the check's memory budget), so it is the same
whether a result was kept or built again. The placement searches and
free-space scenes keep the bounds of their own (the search's step budget
and the corner limit), and coverage's visibility polygon is bounded by
its own construction, one piece per wedge between the free region's
corners.

The footprint of objects in a stated zone (`measure_zone_area`) unites the
objects' footprints as a footprint is united (slivers the overlay refuses
left out, their area bounding what they could add) and measures the part
inside the zone as the overlay's intersection with it and the part outside
as the overlay's difference, each directly, so a footprint wholly inside
has exactly no area outside. A zone stated within an accuracy `a` has a
band around its boundary: each boundary segment's hull grown by a 16-gon
around a disc of radius `a`, handed over as fan triangles. The area surely
inside is the footprint's intersection with the zone less the band, the
area possibly inside its intersection with the zone and the band, and the
area outside the other way round. A tessellated footprint widens every
bound by its band `2·P·d + π·d²`, except a side it cannot reach: where
every projected triangle of the footprint lies farther than its chord
deviation `d` plus the zone's band from the stated boundary, each lies
wholly on one side of every boundary the accuracy allows, so a side none
lies on holds exactly none of the footprint. A round trunk well inside a
parcel has exactly no area outside; one within its deviation of the
boundary still straddles it.

A wall's setback (`measure_setback`) is its footprint swept along each
outward plan direction by the depth, less the footprint: the sum of the
footprint and the segment `[0, d·n]` distributes over a union, and a plan
triangle swept along a segment is the convex hull of the triangle and its
translate, so each projected triangle is swept on its own and exactly,
handed to the overlay as fan triangles, united, and the footprint (as
`bounded_footprint` measures it) taken away. The least setback sweeps the
sure directions by the least depth, the most every direction by the most.
The part outside a zone is the least setback less the zone with its band
and the most less the zone without it (the band as above); the overlap is
the least setback's intersection with the sure other walls' least
setbacks, and the most's with every other wall's most. Every bound widens
by the band `2·P·d + π·d²` along the setbacks' perimeters for the largest
chord deviation of the walls involved, and by any slivers the footprints
left out.

An elevation cover (`measure_elevation_cover`) takes every body into the
request's frame (`s` along the plan axis, `t` across it, `z` up) and
projects onto `(s, z)`. A cover body counts within the subject's depth
across the axis, widened by the along growth: its projection there is the
projection of its surface inside that slab together with its two
cross-sections at the slab's faces. A cross-section needs no outline walk:
a point of the face plane lies inside a closed body exactly when a line from
it away from the slab crosses the surface an odd number of times, so the
cross-section is the even-odd fill of the surface beyond the plane,
projected, whatever the triangles' winding. Growth along the axis and in
height is a Minkowski sum with a rectangle, which is exact: the region with
every boundary edge swept over the rectangle. Frame members cover by the
convex hull of their projections, grown the same way. Exact bodies seen
along a coordinate axis measure exactly; a tessellated body or an axis off
the coordinate axes (rounding of the projection) is bracketed as a
tessellated plan cover is, the sure part grown by less and cut to a
narrower slab, the possible part grown by more and cut to a wider one, and
the subject's band widening both ends.

Coverage (`measure_coverage`) brackets every source's effect area between an
inner region, inside the true one, and an outer region holding it. A grown
effect is the source's footprint dilated by the range with a stated side
(`Region::dilate_inner` and `dilate_outer`, axiolid-overlay 0.3.2 or later). A visible
effect is the exact visibility polygon of the source's footprint centre in
the free region (`Region::visibility_polygon`), cut to a regular 64-gon
inscribed in the range's disc or circumscribing it. A travel effect cuts the
free region into convex cells and judges each by the shortest-path distance
at its centroid from the kernel's distance map (`axiolid-route`
`distance_map`, `DistanceMap::nearest`): within a convex cell of the free
region the distance is 1-Lipschitz, so a cell lies within range when the
centroid's distance plus the cell's radius does, and out of range when the
distance less the radius exceeds it; other cells are split, up to seven
times and 4096 queries per effect, the widest first, and the rest count towards the outer
bound only. A disc about a centre the request states (a source's placement
point) lies between the same two 64-gons, its source's body never read;
where the least radius reaches past every vertex of the footprint it covers
all of it, and where the largest reaches none of it, nothing, decided from
the distances alone. Each source has its own range where the request states
one: inner regions reach its least value, outer ones its largest.
The free region is the subject's footprint less the blockers'
footprints: all of them for inner bounds, the certain ones for outer bounds.
A request's connections join the free region first: the connected spaces'
and passages' footprints (a bodiless opening's through the void the host
registered with `with_opening_void`), the certain ones for inner bounds and
all for outer bounds. Travel is then walked over the joined region but its
cells are judged only on the subject's part of it. A connection that is
unmeasured or has neither body nor void is left out, and the
covered area's upper bound stays at the whole footprint.
A centre outside the free region reaches none of it; one on its boundary is
unmeasured. A travel effect is the union of the cells in range. Effects are
regions, united and clipped to the footprint by region operations; the
overlay takes its own output as an operand from axiolid-overlay 0.3.3 on.

A footprint known within a deviation, a tessellation or one whose corners
rounded, stands for two (#541): one inside the true footprint, less a band
that wide along its outline, and one around it, with the band. Inner bounds
take the inner ones of the room, its connections and the sources and the
outer ones of the blockers, outer bounds the reverse. Gaps the bands leave
between rounded parts that share a face are closed; tessellated rooms and
doors surely join only where they overlap. A source centre known within `e`
travels and looks through a free region shrunk or grown by `e`, `e` less or
more far. The footprint is then an interval too, and the answer states what
of it may lie uncovered, so a room surely covered whole has a share of 1. An
unmeasured source, one too small for its deviation to bound its centre, or a
bodiless one that has no centre to travel or look from, leaves its own effect
unmeasured, which keeps the upper bound at the whole footprint. A bodiless
source grows nothing.

A footprint is united from half the faces of each closed piece of a body, those
whose shadows run one way round: over any point of the plan a closed surface
turns up as often as down, so either half covers what all of it does, undercuts
and cavities too. A face within rounding of upright counts for both halves, and
a piece with an open edge keeps every face (#573).

A bodiless group, such as a zone that makes up a fire compartment, has no
mesh of its own. Membership is a semantic fact, so the host declares it:
`with_group(group, members)`, or `with_undecided_group(group, reason)` when it
could not decide it. Both also declare the group bodiless. The group's
footprint is the union of its members' footprints, with overlapping members
counted once; a member may itself be a group. A tessellated member makes the
footprint approximate, measured with the largest member deviation. The
footprint is unavailable, never zero, when a member has no body, is
unmeasured or undescribed, when the membership is undecided, when the group
groups nothing, or when it contains itself.

`AxiolidPlanSpanService` measures plan spans over the footprints the
plan-area service gathers, a declared group spanning the union of its
members. Every point of a footprint lies in the convex hull of its projected
vertices, and the distance is convex, so the longest diagonal is the largest
distance between two hull vertices and the farthest span the largest between
a hull vertex of each footprint; no boundary is walked. A centre is the
centroid of the plan overlay, overlapping parts counted once. A tessellated
mesh with chord deviation `d` widens a diagonal by `2d` and a farthest span by
both deviations. Its centroid can move only through the band of area
`b = 2·P·d + π·d²` where the true and meshed footprints differ, whose points
lie within `R + d` of the measured centroid (`R` the farthest hull vertex), so
by at most `b·(R + d) / (A − b)`; a footprint no larger than its band has no
bounded centre and is refused. A located centre lies inside (or outside)
the footprint when it lies inside (or outside) the measured one farther from
every boundary edge than its own radius plus the chord deviation, and is
undecided otherwise, on the boundary of an exact footprint included.

The service's least-area rectangle is the overlay's rotating calipers over
every plan vertex of the footprint (`minimum_area_rectangle`, axiolid-overlay
0.3.2 or later). The choice of orientation is exact, and ties between
orientations are counted; only the output is rounded, by at most the
kernel's stated error for the centre, every corner and every half extent,
which fixes each axis within `asin(e / (L − e))` for a longer half extent
`L`. A rectangle along the coordinate axes turns nothing and is taken from
the extreme coordinates, exact whenever their differences and sums are. A
tessellated footprint widens every half extent and the centre by its chord
deviation and has an unproven orientation. This is the adapter's one
rectangle: sections and the shelf layout below use the same computation.

The kernel's choice is exact over the coordinates it is given, but a building
turned against the project's axes places a plain rectangle's corners with
rounding, so the edge along one side and the one along the next, a quarter turn
on, enclose areas that differ in the last digits or tie exactly, and the
kernel counts two orientations (#519). An exact footprint's orientation is
therefore settled over every hull edge: each corner lies within 16 machine
epsilons of the largest coordinate `M` of the exact one (the placement
rounding), so two measurements of one half extent differ by at most
`e = 64 ε M`. The orientations whose area is within the area that bound moves
(`4e(h₀ + h₁ + l₀ + l₁) + 8e²`) of the least are the near-least ones. If their
half extents agree within `4e`, the most that area admits, and their axes agree
up to quarter turns within the turn `e` allows the shorter side, they are one
orientation: the half extents grow to hold them (each widened by `e`), the
centre radius by the farthest centre, and the axes' turn by the farthest axis.
Otherwise, such as a hexagon whose rectangles differ in side length, the
orientation is tied and the sides are refused, whatever the rounding.

Recesses are the pockets between a footprint's outer boundary and its convex
hull. On a simple counter-clockwise ring the ring vertices on the hull's
boundary follow the hull in order, and between two consecutive ones any
further vertices bound a pocket; its mouth joins the two, its depth is the
farthest pocket vertex from the mouth's line. Pockets shallower than 1e-6 m
are the overlay's grid rounding (axiolid/kernel#173), not recesses; holes are
not walked. The outline of a footprint known within `d`, a tessellation or
one whose corners rounded, surely comes to its hull where it is measured on
it, and surely does not where it lies more than `4d` off (#541): the width
and the depth are intervals over where the mouth may begin and end. A pocket
between the two may be none, which is what the rounding of corners makes it,
while a tessellation's is stated with a depth from zero; whether an outline
that near parts two recesses is undecided and refuses, naming the place. A
section is the overlay
intersection of the footprints, its sides those of its least-area rectangle,
bounded as above and stated only when the orientation is unique: a section
whose least-area orientation is tied may have other sides and is refused.
Footprints known within deviations are each shrunk and grown by their own:
the true section lies between the intersections of both, and its rectangle is
bounded over every shape between their hulls. Rounded footprints overlapping
by no more than their rounding share no section; a tessellation leaves that
undecided.

`AxiolidPlanAreaService` measures the area outside bands with the same
overlay: each band is the convex hull of its two footprints' vertices,
clipped to the positions along the band's direction that both reach. The
clip lines are computed, so each is moved 0.1 µm (more for large
coordinates) inwards for the surely covered part and outwards for the
possibly covered one, which also keeps a cut clear of the overlay's
tolerance around hull vertices; the area outside lies between the two. A
band bounded by a tessellated footprint is refused.

`AxiolidLinearQuantityService` lays shelving bands on a space's footprint
less the clearance of each requested door or opening: its footprint grown by
the rule's clearance plus its plan gap to the space, bracketed between a
circumscribed 16-gon (for the lower bound) and an inscribed one (for the
upper). A bodiless opening is placed through the void the host gives
(`with_opening_void`); without one, or with a door more than 1 m from the
space, the measurement refuses. Bands run along both axes of the footprint's
and every door's least-area rectangle, anchored at either wall, and the
longest layout counts; an axis only proposes a layout, so a tied or unproven
orientation proposes its axes too. Each band is found exactly between
breakpoints (a boundary vertex in its strip, an edge crossing its long
sides); the lower bound tests cross-sections grown by a margin (1e-6 m plus
the chord deviation) and shrinks the runs, the upper bound the reverse, so
the interval holds the layout's length on the true geometry. 1 mm of each
cross-section may touch the boundary: without that construction tolerance a
band against a wall rounded a hair off the layout's axis would be one point
long. The clear height is the mesh's vertical span, widened by twice the
chord deviation.
The same service finds corridor ends with the region skeleton of
`axiolid-route` 0.3.3 (`skeleton`, prune factor 1.5, which drops the spurs
into right-angled and sharper corners). Vertices on the line through their
neighbours are dropped first, so a straight wall is one edge. The boundary
spacing starts at a tenth of the footprint's narrower bounding side and is
refined to a tenth of the narrowest width the skeleton finds until it lies
below an eighth of it; a footprint needing more than 50 000 samples is
refused. Skeleton nodes lie inside the footprint and their clearances are
certified; the axis itself is approximate. An end's wall is decided only
when the path stops at it (the end lies no farther from it than its
clearance and two spacings) and rays from the end within 20° either side
of the path's direction, taken one clearance back along it, all meet the
kernel's wall first; otherwise it is undecided. A space known within `d` is
walked over its measured outline, corners within `2d` of the line through
their neighbours dropped too. An edge of a tessellation is a wall only
between two corners too sharp for an arc within `d` of its chords; any other
may be a chord of a curved wall, and its end is undecided. Each subject's
gap and facing length are measured on its own footprint, exactly for a
planar mesh; what the subject and the wall's ends are known within widens
both.

`AxiolidPlanAreaService` also measures a footprint's perimeter: the
union's boundary, holes included, exact when every segment runs along an
axis and every difference and sum is exact, otherwise widened by a bound
on its rounding. A tessellation widens it by `2πd` per ring for chord
deviation `d`, which bounds a convex ring's change.

`AxiolidVerticalExtentService` measures the lowest and highest points of a
mesh. A planar mesh measures exactly; a tessellated mesh with chord deviation
`d` reports each elevation as `[z - d, z + d]` with approximate evidence, even
for a declared zero deviation. Bodiless and unmeasured objects are refused.
The same service projects the used positions onto any direction for a
directional extent. Along a coordinate axis a planar mesh measures exactly;
along any other direction each projection is a rounded dot product, widened
by a bound on its rounding and reported as approximate. A tessellation
widens further by its chord deviation.

The same service certifies the normals of a face for the slope measures
(`measure_face_normals`). On a closed mesh, `top` and `bottom` are the
triangles whose outward normal looks up or down, the outside told by the
sign of the enclosed volume. On an open mesh, both are every triangle not
standing vertical. Each normal is its triangle's edge cross product, boxed
by a bound on the rounding; a component computed without rounding stays a
point, so exactly stated vertices give exact normals. A tessellated
triangle widens its box by `2d / h` of its normal's length, for chord
deviation `d` and least height `h`, and a triangle too small for that
refuses the face. Degenerate triangles are skipped. The same triangles
grouped into pieces answer `measure_face_pieces`: triangles sharing an
edge (by exact coordinates) join one piece when their normals agree within
a part in a billion on an exact mesh, or within both triangles' leans on a
tessellated one, so a crease between a crest and a batter always parts
them. The whole boundary (`FacePieceSet::Boundary`) holds every triangle
of a closed mesh, vertical sides included, and is refused on an open one.
A piece's area sums its triangles', boxed by their rounding; a tessellated
piece's widens by `2·P·d + π·d²` for its triangles' summed perimeter `P`
and its upper bound by the secant of its greatest lean. Pieces are exact
only for a mesh that is the exact shape. The edges where the pieces meet
answer `measure_face_edges`: every triangle edge between two pieces of a
closed mesh's boundary, and an open mesh's border, merged into straight
lines between the same two pieces where consecutive segments run straight
on without rounding. Each side keeps its triangle's normal box (on an open
mesh turned to look up, and an open mesh with a vertical triangle is
refused) and the side of the line its face lies on, read from the
triangle's winding, never from a rounded sign; an edge of a closed mesh not
shared by exactly two triangles refuses. A tessellation widens the line's
ends by its chord deviation. The proximity service measures a body's
distance to such a line (`measure_line_distance`) between the line's end
boxes' middles and the body's triangles, the line taken as a zero-area
triangle (its segment), or in plan between the footprint and the line's
plan; a closed body holding a line that crosses none of its faces is at
zero, and the distance widens by how far the ends may lie from their
middles and by the chord deviation. Thicknesses
(`measure_thickness`) are measured on a closed mesh between the triangles
looking along the direction within 60° and those looking back, at every
projected corner and every crossing of their projected edges, where the
thickness, linear between them, takes its extremes. The body is measured
about its own first corner, so nothing rounds with its distance from the
origin (#523). They are widened by a
part in a billion of the body's size and twice the chord deviation, and
are never exact. See
[Slopes, falls and tilts](./derived.md#slopes-falls-and-tilts).

`AxiolidWalkingSurfaceService` measures stair flights, ramps and headroom. Only a mesh that is closed and faces outward is measured, since whether a face looks up is read from its winding. A flight's treads are the planes plane detection finds (`axiolid_inspect::detect_planes`, axiolid-inspect 0.3.2, axiolid/kernel#131) facing up and level: each plane's certified deviation and its corners' spread in elevation stay within 64 units in the last place of the coordinates (the rounding a placement transform leaves) plus twice a tessellation's chord deviation, and a tread is measured at the interval of its corners' elevations. Planes at one elevation make one tread. A tessellated flight is measured too, every position widened by its chord deviation and never exact. A flight whose corners are a few nanometres off (tools keep meshes in single precision) is read a second time as rounded where the strict reading refuses it or leaves a tread without sides: each corner may lie `D / 2²³` off, `D` the diagonal of the flight's box (0.2 µm for a flight 1.5 m across, never more than 1 µm), which is the most single-precision rounding about the body moves it. The bound comes from the mesh and not from the precision the model states, which says what its author calls equal, a centimetre in some models. That bound, and the angle it leaves open in the walking direction over the flight, widen its goings and widths (and its elevations, where the treads are not level as written), the evidence names it, and a tread skewed by more has no width; the landings and handrails placed along such a flight widen alike, and so does a landing or rail whose own corners are rounded. The walking direction comes from the treads, never the placement: in plan from the centre of the lowest tread's bounding rectangle to the highest's. When every tread's centre lies within 1 µm (plus twice the chord deviation) of that line and further along it than the one below, the flight is straight; otherwise it turns (winders, a quarter turn) and is walked along a polyline with a vertex on each tread, midway across it or at the requested distance from the side the winders turn towards, its positions arc lengths along it: floating-point constructions widened by a relative margin over the sine of the angle at which the line crosses a tread's edge, never exact, and a grazing crossing refuses. A tread's nosing is the boundary edge the walking line climbs onto it across; the riser below it is open where the lower tread's back edge meets a face falling away, closed where every part of it meets a face rising, and the first riser closed only where faces in its nosing's vertical plane cover the strip below it to the base, otherwise not measured. A flight in one piece starts its first riser at its lowest point; one with a sloped face flatter than 45° looking up is refused. A stair in several pieces (separate treads on stringers, the usual export of a stair decomposed into parts) is walked on the level upward faces of its pieces at least 0.15 m across at their narrowest, landings among them, as in one body; faces narrower than 0.10 m are edges of stringers, riser boards and rails, and a face wholly under a walked-on one within 0.5 m carries it. Whatever is left over refuses by name rather than being dropped: a level face between 0.10 m and 0.15 m across, a wide sloped face, a plate without a level top, two pieces at one elevation, surfaces mostly over each other, and consecutive surfaces more than 0.5 m apart in height or 0.10 m in plan; overlapping treads (nosings) are ordinary. Its first riser starts at the floor under the lowest tread, at most 0.5 m below: the uppermost surface there of the slabs the host declares (`with_slab`), or the floor of a declared space (`with_space`) reaching up from it. Floors that disagree (a slab's top and a room's floor, two slabs each under part of the tread), a sloping one, a tread sunk into a slab, or a slab or space that was not measured and may lie there refuse. Where none lies there, the elevation of the stair's storey is taken (`with_storey_elevation`), and refused when unknown or no step below. The evidence says which: `:first-riser-from=floor:<object>` or `:first-riser-from=storey-elevation:<storey>`. Its last tread is its top, since rails and stringers reach past it. Its risers are open where a stretch of the nosing wider than 1 cm sees through between two heights with no piece in the way, closed where one vertical plane of faces covers the strip, not measured otherwise; a board standing on a tread ends it there. Headroom counts from the walked-on faces, never from the rails. A flight whose body ends on its last tread, in one piece or several, leads to a floor it does not carry, read the same way: the uppermost slab surface and the space floors within 0.10 m beyond the last tread's back edge. At the tread's level (from 0.05 m below to 1 mm above) the tread is the top step, as it is where a slab or space floor meets it anywhere around at that level, or another stair starts from it (`with_stair`). Up to 0.02 m above, a finish lies between: no riser, and the rise is known only up to that floor. From 0.05 m to 0.5 m above, the last riser climbs to it and counts with the others; two floors there within 0.02 m are one, known to that. Where no floor lies there, the elevations of the source's storeys (`with_storey`) are read alike. The evidence names what was found: `:last-riser-to=floor:<object>`, `storey-elevation:<storey>` or `finish:<object>`. Floors that disagree, one between a finish and a step, a sloping one, one beside the tread only, one that was not measured and may lie there, or none in a model that has slabs or spaces leave the end open (`Arrival::Open`, `:last-riser-to=unknown`): goings, widths and the measured risers stand, the rise is the measured one or up to 0.5 m more, and there may be one more riser. A model that declares no slab and no space at all shows no floor for any flight; there the last tread is taken as the top step and the evidence says `:last-riser-to=no-floor-modelled`. The last riser is closed where the slab's edge covers it, else not measured. Where an end's floor is not known, or stated by a storey only, a landing not found there refuses instead of being called missing if a candidate lies within a step of that end. A ramp is measured only from an exact planar mesh, a tessellated one refused. A ramp's runs are the connected sets of upward sloped faces flatter than 45°, each planar within 10⁻⁹ of the coordinates' magnitude (two slopes meeting without a landing are refused), climbing along the plane's steepest ascent. A direction along a coordinate axis projects exactly; any other is widened by a bound on the projection's rounding and reported as approximate. Headroom clips each walking face against each face of a requested obstacle in plan and takes the least height difference over the regions they share, widened by a numerical margin, so it is never exact. A bodiless obstacle is skipped; an unmeasured one refuses, and so does a tessellated one within the walking surface's plan box or an obstacle whose faces lie both below and above the walking surface (it crosses it). The clear width of a straight flight or a run clips each requested obstacle's triangles to the band in the stretch's frame, one convex piece per segment of the pitch line, and takes the least free width over the clipped polygons' vertices and the stretch's ends: the free width is piecewise linear in the position along, least at one of those. Its lower bound grows the band by the pitch line's uncertainty and every obstacle by the largest chord deviation; its upper bound shrinks the band and leaves tessellated obstacles out, which can only widen it; both carry a relative margin of 10⁻⁹, so the width is never exact. An obstacle reaching over the middle of the walking surface, or with no face in the band while its box holds the band's middle, refuses.

A tread's or run's sides are reported only when its faces fill a rectangle along its walking direction: every edge on the boundary of the faces (matched between faces by exact coordinates) lies on a side of the rectangle their positions span, and their plan area is the rectangle's. Along a coordinate axis that is exact; along any other direction positions and sides are widened by the projection's rounding. A tessellated tread's edges may lie within twice its chord deviation of a side, its area fall short by that band, and its sides widen by three times the deviation. A turning flight's tread walks square to its nosing, so a tread with parallel nosing and back edge states its sides across that direction; a winder tapers, fills no rectangle and states none, so a flight with winders has no width. A turning flight's end is placed along its end tread's own direction, square to its nosing, with the tread's rectangle in that frame giving the arrival line and the width; an end on a winder, which fills no rectangle, is refused. Consecutive treads whose nosings are parallel within their uncertainty share one frame. A landing is sought at an end's elevation (within the level tolerance) among the requested candidates' upward level faces, and a ramp's own, never a flight's: a connected set of them must cover part of the plan strip from where the end's walking surface stops to where its body ends, grown by `LANDING_REACH` (1 µm), across the end's width, with positive area. Several such surfaces are refused rather than merged; one is measured when it fills a rectangle along the leaving direction, and otherwise only found. A bodiless candidate is skipped, an unmeasured one refuses, and so does a tessellated one near the end. The clearance below clips each downward-facing level face of a requested space (its floor) against each downward-facing face of the subject in plan, drops the parts where a face of the subject lies flush on the floor, and takes the least height over the rest, widened by a numerical margin and never exact; a subject crossing the floor refuses.

Handrails are measured in the frame of the flight or run: the pitch line is the polyline through the treads' nosings (and the upper floor's edge where the flight ends in a riser) or the line of a run's surface. A requested rail counts when its box, grown by its chord deviation, reaches the plan strip over the pitch line within the reach across, lies no higher than the reach above the pitch line and not wholly below it; a bodiless rail is skipped and an unmeasured one refuses. Its upward-facing faces must fill one rectangle along the walking direction, as for a tread's width, or the request refuses: the rail bends, stands at an angle or carries parts outside its line. Between the positions of its corners and the pitch line's knots, the top of its body is the upper envelope of the lines its edges trace, so its least height above the pitch line lies at an end of such a piece or where two lines cross, and its greatest at an end. Heights carry a numerical margin scaled by the coordinates and the steepest line; a tessellated rail is accepted and widened by its chord deviation in every position and height. The rise over an extension is the spread of the top beyond an end over the requested length, evaluated without rounding where every line is level, so a level extension of an exact rail rises by exactly zero.

A turning flight's handrails are measured in its straight parts, its runs of consecutive treads sharing one frame; it must start and end on such treads. A rail whose box comes within the reach of a part's sides and the flight's extent along it must fill a rectangle along exactly one such part's direction, longer along it than across, on one side of its middle; otherwise the request refuses. A rail near no part but within the reach of the flight's plan box refuses too, since it might be a piece beside a winder zone; only one farther away is skipped. Its pitch line is the polyline through the ends, on its side, of the nosings lying on the part's side line (within the nosing's uncertainty and 10⁻⁹ of the coordinates), from the part's treads outwards as far as they go; ends at one position merge into one point spanning their elevations, and ends running back refuse. Before and after those points, where the side turns away, the pitch line's height lies between the last point's elevation and the next tread's, so the rail's heights there are bounds over both, measured no farther than the flight reaches. Rises are measured only beyond the flight's own ends. A tessellated flight's parts climb along directions its chords turn, so a rail straight along the true side fills no rectangle along them and is refused.

`AxiolidLeafGlazingService` measures the glazing of each leaf of a door from
the items of its body the host supplies (`GlazingItems`: each item's world
mesh, chord deviation and whether its source states it glazed, opaque or
undecided). Per leaf, each item is taken into the leaf's frame (`s` along it
from its origin, `z` up) and belongs to the leaf whose `0 ≤ s ≤ width` holds
its extent, widened by its deviation and the rounding of the projection. The
glazed area is the union of the leaf's glazed items projected onto that plane,
widened by the band `2·P·e + π·e²` of its outline; the leaf's area is its
stated width times the body's height. A glazed item reaching past the leaf's
edge, or an undecided one reaching into it, leaves the leaf undecided; opaque
items only give the height. Only a body that is exact and placed on the
coordinate axes measures exactly. The CLI supplies the items from
`ifc-geometry`'s body description, each compiled alone, with the IFC
adapter's `GlazingReader`.

`AxiolidTriangleCountService` counts the triangles of the registered mesh,
which is the host's tessellation: exact evidence for a planar mesh,
approximate for a tessellated one, zero for a bodiless object, refused for an
unmeasured one or a mesh whose indices or positions cannot be read. Like the
directional extent, each count cites the counted object's own source, so one
geometry set can hold several files.

`AxiolidBoundaryCoverageService` measures space-boundary coverage from boundary
surfaces the host registers per space (`with_space`, then `with_boundary`,
`with_tessellated_boundary` or `with_unmeasured_boundary`, keyed by space and
boundary, in the coordinates of the space's body). The body's faces are
grouped by oriented plane; each boundary triangle counts on the nearest face
plane all its corners lie within the request's tolerance of, and a boundary
with a triangle on no face plane is reported off the surface and covers
nothing. Within each plane the faces and each boundary's part are projected
into the plane and unioned as overlay regions: the uncovered area is the
faces less the boundaries' union, measured directly, and the covered area
the rest of the faces; the overlap accumulates what each boundary shares
with the union so far, so a part three boundaries cover counts once. A plane
along a coordinate axis projects by dropping that coordinate, without
rounding; any other plane widens every area by a band of the projection's
rounding and the overlay's grid snapping (axiolid/kernel#173) along the
regions' boundaries, and a tessellated boundary by its chord deviation.
Evidence is exact only when nothing widened and every boundary corner lies
exactly on its plane. A curved (tessellated), unmeasured or bodiless space
and an unmeasured boundary refuse.

`AxiolidFacadeAreaService` measures facade areas. The host declares the
spaces (`with_space`); the CLI declares every `IfcSpace`. A triangle counts
when its normal lies within 45° of horizontal and, from each of four sample
points (the centroids of its midpoint sub-triangles), a probe 1 µm outside it
lies in no other body or space (so a wall end against a neighbour, a frame in
its reveal, or a face flush with a room does not count) and a horizontal ray
meets, within 1 m, neither the object itself (a reveal) nor a declared space
first (an inner face). Meeting nothing, or another body first, is outside: a
facade across a courtyard counts. A triangle whose samples disagree is partly
covered and widens the interval by its area with approximate evidence. A
tessellated subject widens by `2·P·d + π·d²` over the facade triangles'
perimeter `P`, at least `d` times each facade face's perimeter; a body
whose only curvature is a face warped off its plane by a slab `w` wide is
such a subject within `w` (#454). Another tessellated body within reach,
declared within `d`, may lie anywhere within `d` of its mesh. A sample
whose probe it could change is undecided, and its triangle counts as
possibly facade (in the upper bound only): the probe's start lies within
`d` of that mesh (inside it or not is then open), or its ray comes within
`d` of it before the first exact body it meets (to 1 m without one) and
meeting the tessellation there would read otherwise, a declared space
being met or another body hiding a space or the object behind it. Every
other sample reads the true body as its mesh, so a facade beside a
chimney warped 0.34 µm stays exact where no probe passes within that of
it.

An unmeasured body the host bounds (`with_unmeasured_bounds`,
`with_unmeasured_enclosure`) leaves open only the faces it could change
(#507). A sample reads the bodies containing its probe's start and the
first one its ray meets within 1 m, and nothing else, so a body inside the
building or outside it matters only where it may reach a probe. Where the
probe misses the bound (every box, or the enclosing solid grown by its
deviation), or meets it only behind the first exact body, or where another
body met there reads as the outside anyway, the sample reads as it would
with the body measured. Any other is undecided, and its triangle counts as
possibly facade: in the upper bound only, the locator naming the body
(`:bounded-not-measured=`). A bound counts 0.1 µm beyond its coordinates
for the rounding of placing it. An unmeasured declared space is treated
alike, as a space. An unmeasured body without a bound, or a declared space
without a body, refuses, and so does an unmeasured subject. Walls from IFC are meshed net of
their openings, so a wall's facade excludes its windows, and a window's
facade is its own outer face.

The same service answers `measure_face_area`: the largest summed area of the
triangles lying in one plane (parallel normals, whichever way wound, every
corner within 1 nm of the plane), so a wall's side less its openings, or a
slab's top, even when the body is modelled in pieces. Only an exact mesh
answers, and exactly; a tessellated body's planes are chords of curved
faces, so it refuses, as does a bodiless or unknown object.

It also lists an object's outward faces (`measure_facade_faces`): every
triangle of a closed body, of any slope, probed as above but along its
normal turned out of the body (the sign of the volume it encloses tells
which way that is), so a roof's top and a ground slab's underside look
outside while a slab top under a declared space does not. Each listed face
carries its certified normal box and area (as the boundary pieces of
`measure_face_pieces` bound them, widened for a tessellation) and its
centroid, and is `Outside` where all four samples look outside, `Partly`
where only some do. Probed along its normal, a face meets the object itself
at any distance, not only within 1 m: a reveal looks across its opening
into its own wall however wide the opening is, so it is never listed. An
open surface has no outside and refuses, and so does a tessellated body
within reach of the object: the envelope closes across its neighbours,
and a face its deviation leaves undecided would leave that closure
unbounded. A face an unmeasured body's bound leaves undecided is listed as
`Partly` outside and names the body (`FacadeFace::undecided_by`), unless
its other samples already show it partly outside. The enclosed volume
refuses, naming the body, where a bound comes within reach of an object
asked about, since a body flush with a face would cut it.
`measure_enclosed_volume` gathers the faces looking outside of every object
asked about, wound outward, and refuses where the faces do not close: every
edge is matched against the edges on its line (within 1 nm), and each
stretch must be run as often one way as the other, which also closes
T-junctions. A face that does not wholly look outside is first cut along
the faces of the other bodies and spaces lying in its plane (a window's
side against its reveal) and each piece probed again: a piece wholly
outside joins the envelope, a piece some of whose samples look outside
while others are covered refuses, a piece covered or looking into a space
is left out, and a piece looking into its own object is a candidate. The
candidates, grouped by the edges they share, close the envelope across
the reveals in front of a window set back from the outer face: a group
joins only where it has open edges and each of them closes an open edge
of the faces gathered so far (on its lines, the open length of both
together is theirs less the group's). The reveal on the room's side of the
window, whose rim lies on the wall's inner face, closes nothing and stays
out, and so does a closed group such as a cavity. Closing the envelope over
the opening's outer outline instead would measure the recess as enclosed
and needs the opening's outline, which the meshes do not state; the reveals
are faces of the meshes, and the closure proof still decides. The volume is
then the sum of the signed tetrahedra from the first corner, widened by its
rounding and by a 1 nm strip along every edge, and for a tessellation by
its chord band over the faces; at most 30 000 edges are matched, and 12 000
edges of candidates.
`AxiolidProximityService::measure_drainage` traces water over the
surface's faces looking up as a network of faces, edges and vertices,
joined by exact coordinates. A face sheds water when its gradient exceeds
the minimum fall by more than 1e-9; its flow crosses an edge only where
its share across the edge exceeds 1e-12 (the arithmetic's rounding on
exact positions), and otherwise runs along it. Every way water may go on
is kept where a direction is undecided: into the face beyond, along a
valley to its lower end, from a vertex down any face or edge that may be
the steepest way. An outlet takes water reaching the convex hull of its
body in plan, grown by its chord deviation; a border edge loses it unless
a sliver or another border edge may continue the top there. The faces
surely draining and surely holding their water are the two least
fixpoints over the network, so a hollow, a level edge or a flat face is
reported only when no way out may exist, and anything undecided widens
the undrained area's upper bound. A tessellated surface may hide a hollow
under any chord, so it never surely drains and its path is not bounded.
`AxiolidProximityService::measure_body_volume` answers the certified
`enclosed_volume` of a closed two-manifold, widened by the chord band
(`tube_volume`) for a tessellated one and by the band of its coordinates'
rounding (16 machine epsilons of the largest) for an exact one, since the
kernel certifies the volume of the mesh as given and the mesh is the solid
only up to that rounding (#368); an open surface refuses with
that reason (`ProximityError::Refused`), and so does a kernel refusal,
with the kernel's. A body of several closed items that touch, overlap or lie
within one another, which the kernel refuses as one self-intersecting mesh
or counts twice, encloses their union (#525), bounded from what every two
items share as a whole built from parts is: at least the sum of their
volumes less every pair's shared volume (and the largest item), at most the
sum less the shared volumes of a set of pairs closing no ring. Both are the
union itself for two items and for any chain of them; where three or more
share one region the value is an interval holding it. An item that crosses
itself, or is wound against the others, still refuses.

A host may state a source's meshes in a local frame, its model coordinates
less a horizontal translation (`AxiolidGeometry::with_local_origins`, a
`LocalOrigins` from the engine), so that a model placed in map coordinates
is meshed at small coordinates and stays exact (#372). The services
measure in that frame as given: their requests (frames, zones, points)
reach them in it, since the session answers object frames there and
context zones are placed into it. Only the positions they write into
evidence and reasons (plan centres, rectangles, recesses, route witnesses,
contacts, corridor end walls, lines of sight) are moved back into model
coordinates.

`AxiolidDerivedRelationshipService` derives the relationships of the
[derived-relationship service](./services.md) from the same meshes. The host
declares which objects are spaces (`with_space`), which are doors,
windows or openings (`with_opening`), and which are walls and slabs
(`with_separating_element`); an opening the geometry declares
bodiless is probed through a void shape given with `with_opening_void`
(`with_tessellated_opening_void`, `with_unmeasured_opening_void`). Spaces must
be closed solids, since containment is a winding-number test. A declared space
that is not (an open or degenerate mesh, no body, an unmeasured one) is kept as
an unknown with its reason and the extent it may occupy, its mesh's extent
widened by its chord deviation (#478). A read is decided from the other
spaces only when it cannot meet any unknown one: an element's reference point
or the sweep of an opening's probes, widened by the read's tolerances
(`horizontal` and `vertical`, `reach`, `tolerance`) lies apart from the
unknown space's widened extent. Otherwise the read refuses with the unknown
space's reason, never as if the space did not hold it. A space with no mesh
has no extent, so it refuses every read that probes spaces.

- **contained-in-space.** The reference point is the centre of the element's
  mesh extent. It lies in every space whose winding number there reaches one
  half. Otherwise the nearest space counts when the offset to its nearest
  surface point is within both tolerances; two spaces equally near (within
  1e-9 m) refuse. A reference point within 1e-9 m of a space's surface
  refuses. A bodiless element occupies no place and lies in no space. A
  tessellated element's reference point lies within `√3` times its deviation of
  the measured one, and a tessellated space's surface within its own of its
  mesh (#541): farther than both together from the surface the point is surely
  inside or outside, and the offsets to the nearest point are intervals. A
  point nearer to the surface, an offset that may or may not be within a
  tolerance and two spaces that may be equally near refuse, naming the space
  and what it is known within.
- **adjacent-space.** The direction through the opening is the narrowest
  width of its plan footprint's convex hull (rotating calipers); a footprint
  as wide one way as the other refuses. From each face, at mid-height, a probe
  sweeps outward `reach` metres, starting 1 µm past the face so a face flush
  with a room boundary does not start on it. The side's spaces are those
  entered first; a space holding both starting points encloses the opening (a
  gross-area space) and is on neither side. Each edge's evidence records the
  side as `side=+(nx,ny)` or `side=-(nx,ny)` along the canonical normal, and a
  side that enters nothing records `outside`. An opening or a space that is a
  tessellation is probed within its deviation (#506): the true probe lies
  within a radius of the measured one taken from the opening's deviation, the
  turn that leaves open in its direction and the reach, and a point of it
  farther than that and the space's deviation from the space's mesh is surely
  inside or outside. A side's space is the one surely entered before any other
  possibly is. An opening whose middle lies within those distances of the end
  of a space's face, two spaces beginning that near one another, or a reach
  ending there stays undecided, naming the space and both deviations. An
  opening whose corners rounded has one direction through it within that
  rounding.
- **overlapping-group-space.** A space belongs to every declared space with a
  strictly larger footprint that covers at least the ratio of its own and is
  vertically within the tolerance. Footprints and overlaps come from the plan
  overlay the plan-area service uses, each within the band of what its
  footprint is known within (#541). A share or an area that leaves open
  refuses, naming both; two footprints as large as one another but for the
  rounding of their corners are equally large.
- **spans-level.** The host declares each level and its height band
  (`with_level`: its elevation and the next level's, open above for the
  highest), or a level it cannot place (`with_unmeasured_level`), which
  refuses every answer it could change. Levels sharing an elevation share one
  band, up to the next greater elevation (`with_shared_level`): a space whose
  extent cannot reach it is decided, one that may reach it refuses, naming
  the shared elevation, since which of the levels it belongs to is not
  stated. A space spans every level its mesh's
  vertical extent reaches at least `overlap` metres into, or at least half
  its own height. A tessellated space's extent is widened by its chord
  deviation at both ends, and a level it may or may not span refuses the
  answer: it accepts tessellated spaces whole, since it reads
  only their extents.
- **intersects.** Symmetric and pairwise, needing no declaration: each
  object of the request's universe is compared with the anchor (and, when
  walking on, with each object reached). Bodies whose mesh extents lie
  farther apart than their chord deviations share nothing; otherwise the
  pair is measured by the proximity service over the same geometry. One
  body inside the other, a witness point deeper inside the other than the
  combined chord deviation, or a certified shared volume above 1e-12 m³
  shares volume; bodies apart at the surface beyond rounding, or sharing
  no more than that volume, only touch. So do two bodies a plane parts but
  for the rounding of their coordinates to single precision, about a
  micrometre: whatever they share is a slab that thin. Products measured
  through their parts are decided by every pair of parts, and are undecided
  only where such a pair is and none shares volume (#518). A bodiless object
  shares nothing.
  An unmeasured body the host bounds shares nothing with a body whose
  extent (or bound, where it is unmeasured too) lies beyond rounding from
  every box of the bound (#507); a nearer one, or one without a bound,
  refuses, naming it. Two open surfaces, or a pair meeting with neither a
  deep witness nor a volume bounded away from rounding refuses the answer.
  Each pair is decided once; tessellated bodies are measured, not refused,
  and decided only beyond their deviations.
- **adjacent-across.** A declared element lower than the least width of
  its plan hull is a flat slab when its top and its bottom face each cover
  more than half of its footprint, wherever other vertices lie, and refuses
  otherwise; one higher than that width is a straight wall when its plan has one narrowest
  direction (rotating calipers) and its outline runs once along each of two
  parallel lines one thickness apart, closed at both ends by a cut of any
  shape (square, mitred, pointed) that runs along the wall at most four times
  as far as across it (#521). A wall whose thickness changes along it (a
  pier, a niche, a lining, #594) is read too when its outline has no hole and
  runs once forward and once back along lines parallel to one another, solid
  between them: each side then has one face per stretch, and a space's
  overlaps with the faces of one side add up. A gap or a taper refuses,
  naming it. Each is read strictly first; a body the strict reading refuses
  is read again as one whose corners were rounded to single precision, each
  up to `D / 2²³` off for the diagonal `D` of its box and never more than
  1 µm (the bound flights are read with), and every margin below grows by
  five times that, for the corners and for the tilt they leave the faces
  (#524). Against a wall, a space is measured in
  the height the two share (none, beyond the deviations, is not beside it):
  the plan footprint of its body within that band (the walkable band
  footprint) is intersected with a strip along each face, `tolerance` deep
  and as long as that face itself (a mitre leaves the two faces of
  different lengths), and how far the hit reaches along the wall is the
  overlap. Against a slab, the footprint of the space's body within
  `tolerance` above the top (below the bottom) is intersected with the
  slab's footprint, and the overlap is its area; over a part one of the
  faces does not cover (a rebate, a chamfer) a space may be beside the
  surface anywhere between the two planes, so it adds to the upper bound
  only (#527). Each measurement is taken
  twice: with the strip or band shrunk by a margin (1 µm of overlay rounding
  plus both chord deviations) for a lower bound, grown by it for an upper
  bound; a length is widened by twice the space's deviation and an area by
  the deviation along its perimeter. A face is decided only when both
  bounds agree with `overlap` (a slab: `overlap`²), so a room exactly at the
  tolerance, or a tessellation within its deviation of it, refuses the
  answer. Each edge records `side=±(nx,ny,nz):overlap=<lower bound>`, and a
  face beside no space records `none`.

A tessellation refuses only where its deviation leaves the answer open; one
elsewhere blocks nothing.
Answers are cached per derivation and subject, so counting per space measures
each component once.

`AxiolidSightService` answers lines of sight with the two arguments of the
kernel's certified `line_of_sight` (axiolid-inspect 0.3.11), searched by the
adapter itself (`sight::view`) in counted work (see [Lines of sight](./performance.md#lines-of-sight-and-exit-separations)). A visible answer is one ray, checked
with exact predicates, that crosses a target triangle before any blocker
triangle. A hidden answer cuts the shadow of every blocker piece from the
target, exactly, until nothing with area is left: a triangle, two coplanar
triangles of one mesh forming a convex quadrilateral (a wall face), or a
whole closed convex blocker (a column). So blockers hide a target together,
and the answer names those whose shadows took something, or one alone where
one hides a target triangle by itself
([#555](https://github.com/axioval/engine/issues/555)).
An eye known only within a bound (`SightRequest::with_eye_within`) is
looked from at the corners of a square around its positions: the eyes a convex
piece hides a point from form a convex set, so what one piece hides from
all four corners is hidden from every position between them. What lies
behind the seam of two blockers is hidden by the one from some positions and
by the other from others, which this does not prove, so it stays undecided. A target in view
from the measured eye is in view from all where no blocker comes within the
bound of the ray.
The distance to the target is the least distance from the eye to its
triangles, widened by a rounding bound (and a tessellated target's chord
deviation), so a target is left unlooked-at only when surely beyond the
range. A blocker whose box lies apart from the box holding the eye and the
target cannot meet any segment between them and is not handed over. A
tessellated target in range or tessellated blocker that may matter refuses,
since its mesh is not its shape; an unmeasured blocker refuses; a bodiless
blocker is skipped and a bodiless target refused.

The same service measures sky obstruction (`measure_sky_obstruction`): the
greatest elevation above the eye's horizontal plane of any point of the
obstacles more than 1 µm in front of the eye along the direction looked and
within the sector. Each triangle is clipped to the sector (to the vertical
plane straight ahead for a sector of no width); along any ray from the
eye's vertical, the elevation over a plane is monotone in the distance, so
the greatest lies on the clipped part's edges, at an end or where an edge's
elevation is stationary, the one root of a linear equation. The angle is
widened by 1e-9 rad for rounding, zero where nothing rises above the
horizon, and names the obstacles that may attain it. An obstacle whose box
lies wholly behind the eye is skipped; one in front that is tessellated or
unmeasured refuses, and a bodiless one is skipped. An unmeasured obstacle
the host bounds rises no higher than its bound, whose greatest elevation in
the sector lies on the boxes' top faces (grown by 0.1 µm for rounding).
Where that stays below the greatest angle measured, or below the horizon
where nothing measured rises above it, the answer is the one with the
obstacle measured, and its locator names it (`:bounded-not-measured=`);
otherwise the request refuses, naming it (#507).

`SightObstacles` tests straight sight lines between two points against a
set of bodies read once, for a host that samples many of them (the sight
distance along an alignment). `near` names the obstacles that may come
within a reach of the segment from an eye to a target: one is cleared when
every triangle of its mesh lies farther than the reach, its chord deviation
and a rounding bound from the segment (measured with `axiolid-measure`'s
triangle distance against a sliver triangle holding the segment, never
nearer than the true distance) and the eye lies outside its mesh by the
kernel's exact winding number, so every segment from the eye to a point
within the reach of the target misses it. `blocking` names the exact
obstacles the kernel's `line_of_sight` proves to hide every ray from the
eye to a small triangle across the sight line holding the target point
within its stated accuracy. An unmeasured obstacle refuses, a bodiless one
is skipped, and a tessellated one may be cleared by its deviation but
never proves a block.

`AxiolidProximityService` measures pairwise proximity for clash and distance checks. Hosts register curved parts with `with_tessellated_mesh` and a chord deviation, and measurements involving them are approximate; with `with_exact_boundary` beside the mesh, the distance in space, the horizontal distance, plan overlap and the footprint relation of vertical distances between two such objects are also certified on their exact boundaries. `exact_boundary(graph, node)` builds such a boundary from the Axiolid geometry graph a host meshes, for rigidly placed extrusions and revolutions of rectangle, circle, ellipse, section and line-and-arc profiles, disks swept along a segment or an arc, differences of placed extrusions (openings, round holes touching a beam's flange or root fillets included) and their clips by half-spaces (a wall under its roof planes), built at no tolerance first and within the kernel's tolerance only where that is refused, exact where the kernel's boolean reports no decision within its tolerance (an empty report at no tolerance always means exact, axiolid/kernel#251) and otherwise marked perturbed by what it reports (`ExactBody::perturbation_metres`), each widened by the rounding the boolean merges points within (`ExactBody::rounding_metres`), and bodies of several such items (`ExactBody`, `with_exact_body`), whose plan relations are measured over every item pair, and refuses everything else with the reason; `check_exact_boundary` compares it with the registered mesh before the host registers it. See [Clash, interference and distance](./clash.md#axiolid-measurement). Plan regions (free floor, unallocated floor, coverage, walkable plans) are overlay output and never pass through the kernel's ring triangulator, which since axiolid-construct 0.3.15 refuses rings touching at a point unless asked to accept them (axiolid/kernel#253, #262); such regions, two rooms meeting at a corner or a corridor narrowed to a point, are measured. Any mesh whose audit finds an open edge, such as the T-junction a B-rep face with touching rings can leave in its neighbour, is a surface to every service, never a closed solid. A mesh closed only with zero-area triangles (a T-junction closed by a sliver) is a closed solid to the proximity service, which measures each zero-area triangle as its edges and takes the winding number without it (#221; see [Zero-area triangles](./clash.md#axiolid-measurement)); the other services read the audit as it stands.

The same service compares two revisions of a body, possibly from two
sessions: `body_surface` hands out the registered mesh as it stands, in the
host's world coordinates, and `measure_surface_distance` measures the
service's own body against such a surface with the kernel's certified
`hausdorff_distance` (axiolid-measure 0.3.5), refined to the request's
accuracy. Both one-sided intervals come back with their witness points; a
re-export of the same shape is zero apart up to rounding. Where the subject
and the counterpart both have an exact boundary (`body_surface` hands out
the registered one beside the mesh as an `ExactBoundaryHandle`), the
distance is measured between the boundaries instead, each direction with
the kernel's certified `one_sided_boundary_hausdorff_with_budget`
(axiolid-measure 0.3.7) capped at `BOUNDARY_HAUSDORFF_SPLITS` (4096)
splits, whatever the meshes' fidelity, widened by a bound on the rounding
of its witness points and cited as `axiolid:boundary-hausdorff:…`.
Identical and translated copies close without a split; boundaries the
kernel cannot match face to face (a turned copy) close only at first order
and may come back wider than asked at the cap; the interval is sound
either way, and the caller judges it against its tolerance. Otherwise, or where the
kernel refuses the boundaries, only exact meshes are measured: a tessellated
subject or counterpart refuses (`EvidenceFidelityMismatch`), never widened
into an interval the kernel did not certify. See
[Model comparison](./comparison.md#exact-boundaries).

## ICDD

`axioval-icdd` reads and writes [ICDD containers](./icdd.md) (ISO 21597-1).
`ContainerReader` assembles a project from one: its documents with their
media types and digests, and the pairs its linksets join. It decodes no
document: a host passes a model in a container to the source adapter that
reads it. ICDD serialization types do not cross into the engine IR.

## Alternate geometry kernels

An OpenCascade or CGAL adapter may implement the same evidence traits in an external crate. Native/FFI code is never enabled by the default pure-Rust distribution.

## Conformance

Every source adapter must prove source-qualified identity, deterministic enumeration, provenance and strict malformed-data behavior. Every geometry adapter must prove exactness reporting, backend-failure propagation, transform/unit handling and cache isolation.
