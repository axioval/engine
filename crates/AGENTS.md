# Crates

Grouped by **role**, not by the dependency a crate happens to wrap. The
directory a crate lives in tells you what it is allowed to do; its name tells
you what it contains.

```
contracts/   source-neutral vocabulary — depends on nothing else in this tree
engine/      capability execution over those contracts
sources/     adapters that feed the engine, one directory per port kind
sinks/       writers that turn a finished report into an exchange format
packages/    importers and exporters between rule packages and other formats
packages/    importers that write rule packages from other rule formats
codecs/      standalone wire-format codecs, no engine or source types
facade/      feature-gated re-export surface
hosts/       compositions of several adapters that every host links
apps/        executables
```

## contracts/

- `ir` (`axioval-ir`) — source-neutral data and normalized package contracts.

## engine/

- `core` (`axioval-engine`) — compiler, trusted registry, services, runtime.
- `rules` (`axioval-rules`) — reusable capability policy and algorithms.

## sources/

One subdirectory per **kind of port** the engine exposes. A new backend is a
new sibling directory — nothing outside it changes.

- `semantic/ifc` (`axioval-ifc`) — IFC semantic source adapter.
- `semantic/city` (`axioval-city`) — what the city model adapters share, no
  adapter itself: objects, attributes, parents and children, and their
  surfaces as polygons for a host to mesh; no IFC crate and no kernel
  (`SIDELESS_ADAPTERS`).
- `semantic/citygml` (`axioval-citygml`) and `semantic/cityjson`
  (`axioval-cityjson`) — CityGML and CityJSON city models read into it.
- `geometry/axiolid` (`axioval-axiolid`) — Axiolid geometry adapter.
- `geometry/pointcloud` (`axioval-pointcloud`) — LAS, LAZ and E57 point
  clouds, and bodies measured against them; evidence without objects, no IFC
  crate and no kernel (`SIDELESS_ADAPTERS`).
- `assembly/icdd` (`axioval-icdd`) — ISO 21597-1 containers, read and
  written: a report's container and its links, the project assembly in one
  and the `icdd` export profile. Reader and writer are one crate, because
  what it writes must read back equal.

Adapters are peers. Formats of one model share a library beside them, as the
city models do `axioval-city`. They must not depend on each other: a combined
`ifc`-plus-`axiolid` adapter would re-couple the two halves this layout
separates. The host composes them.

## sinks/

One subdirectory per exchange format. A sink reads `axioval-ir` reports and
projects only: never the engine, never a source adapter. It must not depend on
an adapter at runtime; agreeing on an alias scheme is pinned by a test instead.

- `bcf` (`axioval-bcf`) — BCF 2.1 and 3.0 issue archives, and decisions
  read back from them.
- `bcf-api` (`axioval-bcf-api`) — BCF API 3.0 client; maps topics through
  `axioval-bcf`, never a second way.
- `bcf-snapshot` (`axioval-bcf-snapshot`) — illustrative PNG snapshots of
  BCF viewpoints from meshes, through the sink's `SnapshotRenderer`; no
  source or kernel types.
- `xlsx` (`axioval-xlsx`) — spreadsheet workbooks of findings,
  not-evaluated outcomes and report tables, through `rust_xlsxwriter`.
- `html` (`axioval-html`) — self-contained HTML reports from templates
  that are data (placeholders only); PDF is the host's print step.

## packages/

One subdirectory per rule format a package is imported from, beside the
export framework every target shares. An importer
writes `axioval-ir` definition packages and rulesets and never reads a model,
so it adapts no source and depends on no adapter. It is core to the
architecture gate: only the libraries named for it in `PERMITTED_COUPLINGS`
of `scripts/architecture.py` are exempted, and only for that crate.

- `export` (`axioval-export`) — export profiles, losses (refused or
  degraded) and the shared rule comparator; depends on `axioval-ir` only.
- `ids` (`axioval-ids`) — rule packages from buildingSMART IDS documents, and exported back to them (the `ids` export profile).
- `mcs` (`axioval-mcs`) — MCS package archives (`.mcs`) of both kinds,
  read fail closed into the IR's packages; the engine's own transport.
- `binary` (`axioval-binary`) — the open binary interchange format: rule
  packages, reports, tables and meshes, written and read, and the
  `axioval-binary` export profile. One crate for all of them, because one
  file holds them all; its encoding is the codec `axioval-cbor`.

`axioval-spec` is retired: its notice lives in `attic/axioval-spec-notice`.

## codecs/

One subdirectory per wire format. A codec reads and writes its format byte
for byte and depends on no crate of this tree: it knows the format's
grammar, never an application's classes, and is core to the architecture
gate with no exemption. See `codecs/AGENTS.md`.

- `cbor` (`axioval-cbor`) — deterministic CBOR of the JSON data model, for
  `serde`.
- `java-stream` (`axioval-java-stream`) — Java object serialization
  streams, from the public specification.

## hosts/

One subdirectory per composition, named for the adapters it joins. A host
crate composes adapters the way an executable does, so every host links one
proven composition instead of copying it. It is the only layer allowed to
depend on two adapters at once: `HOST_CRATES` in `scripts/architecture.py`
names its crates, and the gate fails any other crate, adapters and facade
features included, whose runtime dependencies join the IFC and the Axiolid
side. A host crate maps nothing into the IR, depends on no sink and owns no
command-line concern. Its package name says it is a host
(`axioval-host-…`), so the gate's name-keyed exemption can never be mistaken
for a combined adapter.

- `ifc-axiolid` (`axioval-host-ifc-axiolid`) — the IFC→Axiolid geometry
  bridge (`attach`): IFC bodies meshed and registered as the Axiolid
  geometry services of an IFC session, and CityJSON models placed beside
  them through the map (`src/city.rs`), and point clouds compared with the
  bodies (`src/cloud.rs`).

## facade/ and apps/

- `axioval` — feature-gated facade. One feature per source adapter or sink,
  named for the format or library it adapts (`ifc`, `citygml`, `cityjson`,
  `axiolid`, `pointcloud`, `icdd`, `bcf`,
  `bcf-api`, `bcf-snapshot`, `xlsx`, `html`), and one per host crate, named
  for what it gives a host (`ifc-geometry`).
- `cli` (`axioval-cli`) — command-line frontend; takes the geometry bridge
  through `ifc-geometry`.

## Adding a source adapter or sink

1. Create `sources/<port-kind>/<content-name>/` or `sinks/<format>/` — name
   it for the format or library, never for the ecosystem it was found in.
2. Add a matching optional dependency and same-named feature to
   `facade/axioval/Cargo.toml`, and a `#[cfg(feature = "…")]` re-export.
3. Add the crate name to `ADAPTER_CRATES` in `scripts/architecture.py` and to
   `EXPECTED` in `scripts/check_package_contents.py`, and bump
   `EXPECTED_MEMBERS` in `scripts/staging_isolation.py`.

A host crate follows the same three steps under `hosts/<adapters>/`, and is
also added to `HOST_CRATES`.

Crates not listed in `ADAPTER_CRATES` are treated as core and must stay
source-neutral; the architecture gate enforces that by package name, so a crate
cannot escape the guard by moving between directories.
