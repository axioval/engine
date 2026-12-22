# `axioval-icdd`

ISO 21597-1 (ICDD) containers, read and written, and the project assembly
contracts. See `docs/src/icdd.md`.

- `container.rs` is the container: one `Container` type both ways.
  `read(to_bytes(x)) == x`, and the same container gives the same bytes. The
  writer holds itself to the reader's `Limits`.
- `graph.rs` is RDF/XML through `oxrdfxml`. Every statement a reader takes is
  marked; the rest is `Container::foreign`. A new reader call must take what
  it reads, and nothing may be dropped without being listed there.
- `report.rs` links a finished report's findings. An object is read from an
  evidence locator only in the two forms documented there; the CLI's
  `tests/icdd.rs` pins them against the IFC adapter, on which this crate must
  not depend.
- `profile.rs` is the `icdd` export profile.
- `vocab.rs` holds the terms, taken from the ontologies published at
  standards.iso.org. Never invent a term in their namespaces and never add
  the ontology, shape or example files to this repository: their licence
  does not permit it.
- Containers are untrusted: bound everything read, check every name, run no
  query, fetch no address, write no file.
- `openbim-icdd` would be the natural base, but 0.2.2 requires `zip` 8, which
  the advisory gate refuses; it also leaves out `ct:belongsToContainer` and
  `ct:publishedBy`, which the ontology requires. Reconsider when both are
  fixed.
- Assembly validates structure only; it must not introduce federation,
  semantic identity or checking policy. It keeps the index's order and fails
  closed for duplicate or missing documents.
- Run `cargo test -p axioval-icdd`. With `AXIOVAL_ICDD_SAMPLES` naming a
  directory of `.icdd` files, the ignored test reads containers of other
  origin.
