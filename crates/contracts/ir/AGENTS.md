# `axioval-ir`

Source-neutral identities, values, selectors, provenance, evidence, findings, and normalized package contracts.

Keep this crate serializable and deterministic. It must not depend on a source format, federation format, geometry backend, or executable rule implementation.

- `catalogue.rs` holds the authoring vocabulary the catalogue emits: every
  expression node kind, operator, aggregate function and source, slope form
  and selector kind, with fields and labels in English and German. Adding a
  kind to the contract fails its tests until it is catalogued here; never
  hand-maintain a list an editor reads anywhere else.
- `blocks.rs` maps expressions onto the editor-neutral block tree
  (`to_blocks`/`from_blocks`), driven by the catalogue's field tables:
  `FieldKind` decides field or input, so a new kind needs no code here.
  The mapping is lossless both ways and never rewrites a measured name (a
  non-canonical one stays a `property`/`source.measured` block). Every
  catalogued kind needs a pair in `tests/blocks` (bless with
  `AXIOVAL_BLESS=1 cargo test -p axioval-ir --test blocks`); keep
  `docs/src/block-editors.md` in step. A block tree is data: never map a
  block onto anything that runs code.

- `witness.rs` holds where a measurement between two bodies happens
  (`Evidence::witness`, #388): witness points with their deviation and the
  bracket of an overlap's box, in model coordinates. Every part is
  validated on construction and on reading (`try_from` wires), so its `Eq`
  is sound; the engine checks a witness against its measurement. Never add
  a witness to an identity or decision key.
- `identity.rs` derives `FindingId`s: UUIDv5 over rule, the objects' aliases
  in a host-named stable scheme (source-qualified id without one), scope kind
  and message, qualified by sources only when a key repeats. The BCF sink's
  topic GUIDs are these identities, and users' decisions are keyed by them:
  the key layout and `NAMESPACE` are a compatibility contract. Never add
  location, evidence or severity to the key.
- `decision.rs` owns decisions. They only mark findings (`Finding::decision`)
  and list stale ones (`Report::stale_decisions`); they never remove a
  finding, change a severity or touch a not-evaluated outcome. Change is
  judged from the recorded basis only (rule, message, severity, evidence
  counts); never compare evidence locators, which renumber on re-export.
  A missing basis is `unknown`, never `unchanged`.
- `Finding::id`, `Finding::decision` and `Report::stale_decisions` are absent
  on the wire when unset, so reports serialize as before. So are a
  decision's `assigned_to`, `due_date`, `priority` and `labels`; blank ones
  are refused (`DecisionError::Blank`), and `FindingDecision` carries them
  unchanged.
- `RuleFolder::annotations` is provenance only (namespaced keys, text
  values, omitted when empty): nothing in the engine may read it or let it
  change a selection, evidence or outcome. `axioval-ids` keeps an IDS
  specification's origin there so it can be exported again. The MCS rule
  folder must mirror this field.
- `RuleSetPackage::groupings` (`GroupingDefinition`: `members` selector
  and a `GroupingKey`, `property`, `classification` or `compartment` with
  its separators, boundary and optional adjacency tolerances) and
  `Selector::DerivedGroup` are omitted when empty / absent so rulesets
  serialize as before; `GROUP_SET` is a derived set (`is_derived_set`).
  The MCS ruleset and selector schemas must mirror them.
- `RuleSetPackage::relations` (`RelationDefinition`: `from` and `to`
  selectors and a `RelationKey`, `property` with a `RelationProperty` per
  end, `pairs`, a table value of text `from`/`to` cells with an optional
  external id `scheme`, or `supplied`, pairs the host supplies at check
  time with optional `TableFileColumn`s and `scheme`, never listed in the
  package) is omitted when empty, so rulesets serialize as before. The
  MCS ruleset schema must mirror it.
- `ParameterValue::TableFile` names a table parameter's rows in a package
  data file (`path`, optional xlsx `sheet`, `sha256`, declared
  `TableFileColumn`s with optional `header` and a quantity's `unit`). Its
  loaded `rows` are `#[serde(skip)]`: the wire form is the reference only,
  so loading never changes how a package serializes. The MCS parameter
  value schema must mirror the reference.
- `ClassificationDefinition::classes` makes a classification hierarchical
  (ids, optional codes, localized names, optional parents); empty is
  omitted, so flat classifications serialize byte-identically. Keep tree
  validation, levels and ancestry in `contract::ClassTree` and the
  `<id>;level=<n>` name in `contract::ClassificationProperty`, the one
  place each is decided. The MCS classification and the `derivedClass`
  selector must mirror these fields.
- A decision's `comments` is a thread. Its wire form is a compatibility
  contract: exactly one comment by the decision's author at its date and
  without `id` is written as the legacy `comment` string, anything else as
  `comments`; `comment` and `comments` together are refused. Keep
  `thread_to_wire`/`thread_from_wire` the only place that decides this.
- Resource objects (instances outside the object population) are never in
  a `Project`. A report carries the ones its outcomes name in
  `Report::resources`, sorted, omitted when empty; resolve an outcome's
  object with `Report::object`, never `Project::object` alone, wherever a
  report may name one (identities, sinks, hosts).
- `Report::superseded` (`Superseded`: object, `by`, `SupersessionReason`
  of a stable `SupersessionKind` (`by-id`, `by-geometry`, `declared`) and
  the host's text, reported verbatim; never add a kind for a match that is
  not one body, which a host declares as `declared`, #390) lists
  the objects a federated session evaluated only through another, sorted
  by object; omitted when empty, so a report without a declaration
  serializes as before. `Project::without` is the only way to drop
  objects from a project; it cannot make one ambiguous.
- `ParameterDefinition::fixed` (axioval/mcs#11) keeps every instance on
  the parameter's default; it is omitted when false, so packages that fix
  nothing serialize byte-identically. The binder, not this crate, refuses
  a fixed parameter without a default and an instance stating one. The
  MCS parameter definition must mirror it.
- `PropertyValue::Reference` names another instance of the same source. It
  is never compared with a literal and never read as text or a number.
- `PropertyValue::Complex` is a property grouping members, present and no
  value of any type: not scalar, never inside another value, never typed
  (the engine's property handle refuses either), never compared as one of
  its members.
- `contract::Expression` is the expression contract: tagged by `kind`,
  `deny_unknown_fields`, literals only of `ScalarValue` kinds. Add a kind
  to `Expression::KINDS`, `kind()`, `children()` and a golden fixture in
  `tests/fixtures/expression` together; never add a loop, recursion, a
  user-defined function or anything that runs package code. The MCS
  expression schema must mirror it.
- `schema.rs` (feature `schema`) generates the published JSON Schemas of
  the package contract from the types; never edit
  `docs/src/schema/*.schema.json` by hand. Every serde type a package
  reaches derives `JsonSchema` under the feature; a custom wire form
  (`Date`, `DateTime`, `Discipline`) states it in a manual impl. After a
  contract change or a version bump, regenerate with `AXIOVAL_BLESS=1
  cargo test -p axioval-ir --features schema --test json_schema`.
- `measured.rs` is the registry of `axioval:measured` values: one
  `MeasuredDescriptor` per name, sorted, labelled in English and German.
  Register a new measured value there (and nowhere else), with its
  parameters, dimension, services, exactness and not-evaluated causes.
  A `polygon` parameter (`lateral:up` vertices) is checked by
  `polygon_problem` when the name is parsed, so a self-crossing or
  arealess envelope fails compilation; the engine reuses the same check.
  A parameter whose kind takes one (`MeasuredParameterKind::reference`)
  may name the reading rule's parameter, `@name`, and an `objects`
  parameter the anchor, `@anchor`; they parse as
  `MeasuredArgument::Parameter`/`Anchor` and are bound by the rule
  (`MeasuredCall::bind`, `MeasuredSelection` for objects), never here.
  Parameters a request needs one of are a group in `measured/alternatives.rs`
  (`MeasuredDescriptor::one_of`), and one taken only with another is in
  `needs` there: the tables the parser, the engine and
  the catalogue read. A provider refusing a request for lacking one of
  several parameters, or one beside another, needs an entry there; `measured_one_of.rs` of the rules
  crate holds the two to each other. A
  member list takes none.
  Which lists give their members a key that lasts, and from what, is
  `measured/members/places.rs` (`MemberDescriptor::lasting_key`), with the
  fields a place is stated in; a list without an entry has none.
  Which objects a value or list is defined for is `measured/domain.rs`
  (`MeasuredDescriptor::defined_for`), the one table the engine refuses an
  object by and the catalogue lists; every registered name needs an entry.
  Narrow a domain only after reading what the service answers other objects
  with, and take the wider one in doubt. The finer `ObjectKind`s are
  answered by the adapter (`TypeHierarchyService::object_kind`): add one only
  where a domain needs it.
- `RuleSetPackage::values` (`ValueDefinition`: localized name, optional
  description, expression) is omitted when empty so rulesets serialize as
  before; `VALUE_SET` is a derived set. The MCS ruleset schema must mirror
  it.
- `RuleSetPackage::catalogues` (`CatalogueDefinition`: localized name,
  optional description, the text `key` column and the file's
  `TableFileColumn`s) is omitted when empty so rulesets serialize as
  before; the entries are never in the package, the host supplies them.
  `Expression::Catalogue` (`catalogue`, `key`, `column`) reads one entry's
  value. The MCS ruleset and expression schemas must mirror both.
  `CatalogueDefinition::results` (`CalculationResults`: the `method`,
  `report`, `date` and `revision` column ids, #323) marks a catalogue of
  external calculation results; omitted when absent, so catalogues
  serialize as before. The MCS catalogue schema must mirror it.
  `CatalogueDefinition::ranges` (`CatalogueRanges`: `from` and `to`
  column ids, #324) states the entries per range of a position, read by
  `Expression::Catalogue`'s optional `at`; `Expression::Zone` (`zone` or
  `standsIn`, exactly one, `ExpressionError::ZoneNamed` otherwise, and an
  optional `value`) reads what a context zone states. All are omitted when
  absent; the MCS ruleset and expression schemas must mirror them.
- `Finding::explanation` and `NotEvaluated::explanation` (`explanation.rs`)
  are absent on the wire unless an expression rule set them, so reports
  serialize as before. An explanation keeps its deciding path whole and at
  most `MAX_EXPLANATION_ENTRIES` other steps, in evaluation order; never
  sort or drop deciding steps.
- `causes.rs` groups what was not evaluated by cause, for every sink and
  host. Its counts add up to the report's outcomes: never drop or cap a group.
  It knows no cause for model data itself; a host tells it, and that never
  splits a group. A cause is its English words without objects and figures:
  never group by how a message is nested. An outcome open for other objects
  finds their cause through the argument `because` (`wording::because_of`),
  which changes no text.
- `names.rs` holds what people call rules and objects (`Names`), handed to
  the sinks beside the report. Never put a name on `Report`, an outcome or
  `Object`: it is presentation, and a host may know a better one. It also
  holds how much of what a finding cites the sinks for people list (`CITED`,
  `listed_evidence`: the subject's own evidence first).
- `network.rs` holds the source-neutral distribution network an adapter
  states (`DistributionNetwork`: ports with their elements and
  `FlowDirection`, port connections, completeness evidence). It records
  what the source states, `None` for an unstated direction; it never
  decides a direction or a graph, which is the engine's.
