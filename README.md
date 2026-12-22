# Axioval Engine

A source-neutral, pure-Rust rule engine for validating federated engineering and construction data.

Axioval Engine compiles portable [Axioval MCS](https://github.com/axioval/mcs) packages into deterministic execution plans. Rules operate on an engine-specific semantic IR rather than IFC, STEP, ICDD, or a geometry-kernel object model.

## Design boundaries

- **Source neutral:** IFC/OpenBIM is one adapter; proprietary CAD and future layered formats are peers.
- **Geometry neutral:** Axiolid is the default pure-Rust geometry adapter, not part of the engine IR.
- **Federation neutral:** ICDD assembles current multi-model projects; future IFCX/layered compositions map to the same project-view contract.
- **Fail closed:** missing capabilities, incomplete evidence, invalid bindings, and backend failures are explicit outcomes—not implicit passes.
- **Deterministic:** stable ordering, source-qualified identities, and reproducible diagnostics are public contracts.
- **Trusted code boundary:** packages select registered capability IDs; package-authored executable code never runs in the checker.

There is deliberately no combined OpenBIM–Axiolid adapter. `axioval-ifc` maps semantic model data, while `axioval-axiolid` supplies geometry capabilities for any source that can provide Axiolid geometry handles.

## Workspace

| Crate | Responsibility |
|---|---|
| `axioval-ir` | Stable project/object IDs, semantic values, selectors, provenance, evidence and findings |
| `axioval-rules` | Reusable built-in capability implementations |
| `axioval-ifc` | Independent IFC semantic source adapter |
| `axioval-city` | City models as evidence: what the city-model adapters share |
| `axioval-citygml` | Independent CityGML city-model source adapter |
| `axioval-cityjson` | Independent CityJSON city-model source adapter |
| `axioval-pointcloud` | Independent point cloud evidence adapter (LAS, LAZ, E57) |
| `axioval-axiolid` | Independent Axiolid geometry evidence adapter |
| `axioval-icdd` | ISO 21597-1 (ICDD) containers: a result with its models, rules and issues, linked, written and read |
| `axioval-bcf` | BCF 2.1 and 3.0 issue archives from validation reports |
| `axioval-xlsx` | Spreadsheet workbooks of findings and report tables |
| `axioval-html` | Self-contained HTML reports of a check run, from templates |
| `axioval-ids` | Rule packages from buildingSMART IDS documents |
| `axioval-export` | Export profiles: rule packages written as other formats, every loss stated |
| `axioval-mcs` | MCS package archives (`.mcs`), rule sets and template libraries, read fail closed |
| `axioval-binary` | Open binary interchange files of rule packages, reports, tables and meshes, lossless and checked |
| `axioval-cbor` | Deterministic CBOR of the JSON data model for serde, strict and bounded reading |
| `axioval-java-stream` | Java object serialization stream codec, byte-exact round trips |
| `axioval` | Batteries-included facade; features `mcs` and `binary` re-export `axioval-mcs` and `axioval-binary` as `axioval::mcs` and `axioval::binary` |
| `axioval-cli` | Portable command-line runner |

## Usage

```bash
axioval check --model building.ifc \
  --definitions definitions.json --ruleset ruleset.json \
  --bcf issues.bcfzip > result.json
```

Exit status 0 means every rule ran and found nothing, 3 means findings, and 4
means part of the check could not be evaluated. See the command-line page of
the book for the full contract.

## Development

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-features
cargo doc --workspace --no-deps
mdbook build docs
```

See [PLAN.md](PLAN.md), [architecture](docs/src/architecture.md), and the [contributor guide](CONTRIBUTING.md).

## Status

Capability compatibility is tracked capability-by-capability in [the migration ledger](docs/src/migration.md). A capability is not marked migrated until a downstream host consumes the Axioval implementation and parity gates pass.

The published facade contains the bounded property-comparison slice and `axioval:capability.property-required`, which treats exact absence, null, and blank text as violations while preserving adapter failures as not-evaluated. Required-property remains unmigrated until its production cutover is certified.

## License

`AGPL-3.0-or-later OR LicenseRef-Commercial`: Axioval is free software under the GNU Affero General Public License, version 3 or later, and commercial licences are available from the copyright holder (see [LICENSE](LICENSE)). Dependencies and adapters retain their own licenses; Axiolid is MPL-2.0.

Contributions are accepted under the [contributor licence terms](CONTRIBUTING.md#contributor-licence-terms).
