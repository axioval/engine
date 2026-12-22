# `axioval-city`

What every city model format shares (#543): the checked model, the vocabulary
of city objects, their shapes per level of detail and the evidence services.
Not an adapter: it reads no format. Each format's adapter fills `CityParts`.

- `CityModel::new` (`src/model.rs`) refuses dangling and cyclic families and
  indices past their lists. No recursion over parents or children: a file may
  chain them as long as it is.
- `src/services.rs` answers properties, relationships (`children`, the
  source-neutral `aggregation` and `group`; any other is refused, never
  empty), types with their abstract classes, the coordinate system (the
  identity onto the system the file names), no resources, and integrity. An
  extension's type (`+Name`) may be of any class: never answer "no" for it.
- `src/kinds.rs` is the one vocabulary, CityJSON's names. An adapter of
  another format maps its types onto them, so one rule package and one
  building read alike in every format.
- `CityModel::shape` states an object's surfaces at one level of detail as
  polygons over positions less a base, each coordinate computed on decimals
  and rounded once (`src/decimal.rs`). Level 0 is a footprint: the shape of
  land, never of something standing. A level chosen and not stated is a
  refusal, never another level.
- No IFC crate, no geometry kernel, no meshing, no reference system
  arithmetic (`SIDELESS_ADAPTERS` in `scripts/architecture.py`): placing and
  meshing are the host's (`crates/hosts/ifc-axiolid/src/city.rs`).

Run `cargo test -p axioval-city -p axioval-cityjson`.
