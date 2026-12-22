# Architecture

## Workspace layout

Crates are grouped by the role they play, never by the dependency they wrap.
The directory says what a crate may do; the name says what it contains.

```text
crates/
  contracts/ir                 source-neutral vocabulary
  engine/{core,rules}          capability execution
  sources/semantic/ifc         one adapter per format
  sources/geometry/axiolid     one adapter per kernel
  sources/assembly/icdd        one adapter per container
  sinks/{bcf,bcf-api,bcf-snapshot,html,xlsx}
                               one writer per exchange or report format
  packages/export              the export framework every target shares
  packages/ids                 one importer per rule format
  packages/binary              the binary interchange format, both ways
  codecs/{cbor,java-stream}    one standalone codec per wire format
  facade/axioval               feature-gated re-exports
  hosts/ifc-axiolid            compositions of adapters, for every host
  apps/cli                     executables
```

Adding a geometry backend (CGAL, manifold3d) means a new sibling under
`sources/geometry/` and a feature on the facade. Nothing in `contracts/` or
`engine/` changes, because neither may name a source.

## Dependency direction

```text
contracts/ir
    ^
engine/core  <-  engine/rules
    ^                 ^
    |                 |
    +- sources/semantic/ifc
    +- sources/geometry/axiolid
    +- sources/assembly/icdd
              ^
    hosts/ifc-axiolid  (sources/semantic/ifc + sources/geometry/axiolid)
              ^
        facade/axioval

contracts/ir  <-  sinks/{bcf, html, xlsx}  <-  sinks/{bcf-api, bcf-snapshot}

contracts/ir  <-  packages/export

contracts/ir, engine/core, engine/rules, packages/export  <-  packages/ids

contracts/ir, packages/export, codecs/cbor  <-  packages/binary

codecs/{cbor, java-stream}   (depend on nothing in this tree)
```

A host composes adapters. Meshing IFC bodies with `ifc-geometry` and
registering them with the Axiolid services under the IFC session's object
identities is such a composition, which no adapter may do because neither
may depend on the other (see [host compositions](#host-compositions)).

A sink reads finished reports. It depends on the IR alone (the BCF API
client and the snapshot renderer also on the BCF sink), so any host can
write BCF, HTML or a spreadsheet from any source's report without linking
the engine or an adapter.

A package importer writes definition packages and rulesets from another rule
format. It reads the engine's capability descriptors so its definitions match
them, and never a model, so it links no source adapter.

`axioval-mcs` reads the packages' own transport, the `.mcs` archive of an
[MCS package](./mcs-archives.md): the canonical container, its inventory and
manifest, checked fail closed, and the normalized packages it carries as the
IR's. It is a packages crate, not part of the IR or the engine, so the core
crates stay free of any container format; it reads packages, never a model.

`axioval-binary` writes and reads the [binary interchange
format](./binary.md), in which applications pass packages, reports, tables and
meshes to each other. It is a packages crate too: it knows the IR's contracts
and neither a model nor a kernel. Its encoding is the codec `axioval-cbor`.

An exporter writes packages back as another format through an
[export profile](./export.md). The profile trait, the loss kinds and the
rule comparator live in `axioval-export`, which depends on the IR alone and
names no format; each target implements the profile, in this workspace
(`axioval-ids`, `axioval-binary`) or in a host's own crate. A difference that would change a
check's result is always a refused loss, never a degraded one.

A codec reads and writes one wire format, byte for byte, and depends on no
crate of this tree. It knows the format's grammar, not the classes or
records an application stores in it; the application that owns those binds
them on top ([Java serialization streams](./java-stream.md), the CBOR of
[binary interchange files](./binary.md#documents)).

`axioval-ir`, `axioval-export`, `axioval-mcs`, `axioval-binary`, `axioval-engine`, and `axioval-rules` may not import source formats, federation containers, geometry kernels, or vendor types. Adapters depend inward; core never depends outward.

## Host compositions

A composition every host needs lives once, in the host layer
(`crates/hosts/`), instead of in each executable. `axioval-host-ifc-axiolid`
is the IFC to Axiolid geometry bridge: `attach` reads each IFC source's
bytes again, meshes every product with `ifc-geometry`, and registers the
Axiolid geometry services over the session under its own object identities,
for one model or several federated ones (one geometry set, services bound to
every snapshot, each source's coordinate system checked against the first).
The command line's `--geometry` is its first consumer; a web service, a
desktop application or a batch runner calls the same `attach`, so the
geometry every host evaluates is the one the parity harness proves. With
`Options::keep_meshes`, `GeometryReport::meshes` also holds each object's
triangles in model coordinates for display, and the product's surface colour
and transparency (`KeptMesh::colour`: its styled item, else its presentation
layer, else its material; none, never a default, when the model states none,
its items disagree, it is a composed whole, its material is ambiguous (most
layered walls and slabs without item styles) or its source's styles cannot
be read). Hosts
take it through the facade's `ifc-geometry` feature, which also pins the
Axiolid and IFC geometry versions it was proven with.

Hosts that run `.mcs` packages take `axioval-mcs` through the facade's `mcs`
feature (`axioval::mcs::read`), so the archive's rule set and definitions are
built on the same `axioval-ir` the facade's engine compiles; a separate
`axioval-mcs` dependency could drift and `compile` would refuse its types.
The feature `binary` (`axioval::binary`) is there for the same reason.

A host may also declare that one source was derived from another
(`Options::with_derived_from`, #390): a discipline model exported from
another and keeping copies of its objects, or another export of one
authoring model with different exchange settings. The bridge matches each
derived object to its original and declares the matched pairs superseded
on the session (`EvidenceSession::with_superseded`), so the engine
evaluates each original once. Matching is the host's, never the core's;
see [CLI](./cli.md#derived-models) for how it is decided.

It may join the two adapters because it is not one. An adapter maps one
source or one kernel into the engine's vocabulary, and must not know the
other: a combined adapter would make IFC reading depend on a kernel and the
kernel on IFC, re-coupling the halves the engine keeps apart. A host
composition maps nothing into the IR. It holds both adapters at arm's length,
as the command line did, and consumes only their public APIs, so either
adapter can still be replaced or used alone. The architecture gate
(`scripts/architecture.py`) checks that exactly the crates of the host
layer depend on both the IFC side and the Axiolid side at runtime: an
adapter depending on the other, any other crate naming both, and a facade
feature enabling both fail it.

## Layers of a rule

A rule is data. What it is built from is layered, each layer reading only
the ones below it, and only the bottom layer touches geometry:

```text
rulesets         rule instances: a definition, parameter values, severity,
                 applicability; compiled into one ordered plan
    |
rules            a built-in capability (most of them templates) or an
                 `expression` rule; both are run by the same evaluator
    |
judges,          generic judges (range, comparison, uniqueness, facets,
expressions,     requirements tables, items of a list, ...), expressions
selectors        over intervals with three-valued truth, and selectors
    |            deciding which objects a rule applies to
    |
measured values  registered names (`slope`, `door_clear_width`, `steps`,
and stated       `route_verdicts`, ...) answered by trusted providers, and
properties       the properties a source states; each an interval with
    |            evidence and exactness
    |
host services    typed, source-neutral requests (`VerticalExtentService`,
                 `ProximityService`, `WalkingSurfaceService`, ...),
                 answered by the adapters a host registers
```

- **Measurement in measured values.** A quantity read from geometry is a
  registered measured value or member list
  ([Derived properties](./derived.md#measured-values)), answered by a
  `MeasuredProvider` in the rules crate that reuses the capability's own
  code. The registry types every name and its parameters, so compilation
  checks them.
- **Decision in expressions and generic judges.** Comparing a value with
  a limit, a band or a table row is an [expression](./expressions.md) or a
  shared judge, decided through one comparison module
  (`axioval_engine::comparison`). Values are intervals; a straddling
  comparison is not evaluated, never passed; `null` (stated absent) and
  not evaluated (could not be read) never mix.
- **Searches stay in Rust.** Routes, pairings, free-floor fits, sight lines
  and allocations are algorithms no expression states. Each stays built-in
  code and states its answer as a measured list, one three-valued item per
  searched object, which a template or an expression judges.
- **Built-in capabilities are templates.** A capability keeps its id and
  parameter descriptor, the outside contract packages, the catalogue and
  export profiles address, and is defined inside as a composition of the
  layers below ([Capability templates](./templates.md),
  [ADR 0005](./adr-0005.md)). An author can [compose](./composing-rules.md)
  the same parts into an `expression` rule, or fork a template into one.

The [architecture gate](./contributing.md#layering-a-new-check) holds the
layering call site by call site, and the
[parity harness](./parity.md) and the [benchmark](./performance.md) hold
every template to the implementation it replaced.

## Execution

1. A normalized package is deserialized under a deny-unknown-fields contract.
2. The compiler binds selectors and parameters to trusted capability
   descriptors, resolves measured names against the registry, and type and
   unit checks every expression and derived value.
3. Compilation produces an immutable ordered execution plan. Several rulesets
   compile into one plan with `compile_rulesets`: each on its own terms, its
   rule IDs qualified by its package ID (`package-id/rule-id`).
4. An `EvidenceSession` binds the project to one immutable revision,
   fingerprint, and optional schema per declared source. Every trusted evidence
   service must expose its own source snapshots; registration rejects unbound,
   duplicate, unknown, or non-identical revision/fingerprint/schema bindings.
5. A run selects that session-bound `ProjectView` and negotiates required evidence capabilities.
6. Each rule runs. A template's rule is bound once into a flat plan (its
   parameters folded into constants; the capability keeps the plans it
   bound), its values read in
   batches through the run's `MeasuredValues`, measurements memoized for
   the run in a `MeasuredMemo` (a view of the run's `DerivationStore`,
   which builds each key once, [ADR 0006](./adr-0006.md)), and selections
   shared between the rules of the run; nothing measured in one run
   answers another
   ([Template performance](./performance.md)), unless the host hands both
   one `KeptMeasurements` store: a geometry service's answer is then
   reused where the bodies it was measured from are unchanged
   ([ADR 0008](./adr-0008.md)). Other capabilities evaluate
   semantic facts and typed evidence directly.
   With `Runtime::with_parallelism` (serial unless a host sets it; the CLI's
   `--threads`), a template judging objects one by one, and an `expression`
   rule, judge their subjects on several threads
   (`Parallelism::map_ordered`): each thread takes the next chunk of
   subjects, reads its measured values ahead and judges them, so no more
   chunks are in flight than threads. Outcomes, table rows and expression
   traces are merged in the selection's order, so the report is the serial
   run's byte for byte; a panic surfaces as the serial loop's would, the
   first subject's in order once every subject before it is judged. A form
   judging members across objects stays serial. Which expression nodes the
   run's budget refuses depends on the order they are spent in, so a run on
   several threads whose budget ran out is run again serially and reports
   that run. Host services are shared between the threads (`Send + Sync`),
   their caches locked. With `Runtime::with_memory_budget` (the CLI's
   `--memory-budget`), a heavy geometry step is admitted against the
   check's memory budget before it is built, on whichever thread runs it,
   and waits while the steps already admitted would pass it together; only
   a step estimated past the whole budget is refused, by name
   ([Memory budget](./memory.md)). With `Runtime::with_rules_at_once`
   (the CLI's default on more than one thread), the plan's independent
   rules run at once too (#406): a rule starts once every rule it reads
   finished, the first in the plan's order among those ready, holding one
   of the run's threads, and its subjects are judged on the threads no
   rule holds, so rules and subjects share one pool and never nest one.
   What each rule reports is merged in the plan's order, each rule keeps
   what is its own alone (`MeasuredMemo::of_rule`), and a derivation is
   released once no rule still to finish may read it, so the report is
   the serial run's byte for byte.
7. Findings retain rule, source, object, evidence, precision and diagnostic
   provenance; an expression's findings carry an explanation of the path
   that decided them.
8. Stable ordering produces reproducible reports.

## Project model

A project is a collection of source contributions and links. A view is an immutable interpretation of that collection: one source, a raw federation, or a composed/layered result. The engine does not prescribe how the view was serialized.

Identity is always source-qualified. External IDs such as IFC GlobalId are aliases and never universal primary keys.

## Trust boundary

Rule packages contain data, not code. Capability IDs resolve only through an application-created trusted registry. Packages cannot load dynamic libraries, issue network requests, choose file paths, or instantiate arbitrary Rust types. Expressions and templates are data the engine evaluates: the expression
language is total (no loops, recursion or user-defined functions), bounded
in size, and every rule spends an evaluation budget of its own, the run
bounded by a backstop. Measured values are
answered only by providers the host registered.

## Geometry boundary

Rules request semantic evidence such as footprints, bounds, intersections, routes or clearances. The evidence provider owns backend handles and reports exactness/provenance. Axiolid is the default adapter but is not part of the public engine IR.

## Failure model

Unavailable, unsupported, invalid, budget-exceeded and backend-failure are distinct from false. A rule may only pass when its required evidence is available at the declared exactness.
