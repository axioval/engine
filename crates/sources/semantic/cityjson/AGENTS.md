# `axioval-cityjson`

CityJSON 1.1 and 2.0 city models as evidence sources (#192).

- `read_city_json` (`src/json.rs`, `src/model.rs`) reads a whole file or
  refuses it: size limit, version, duplicate ids and keys, dangling and
  cyclic families, index bounds, array depth, positive scales. No recursion
  over parents or children: a file may chain them as long as it is.
- `import_city_json_session` answers properties (`attributes`),
  relationships (`children`, the source-neutral `aggregation` and `group`;
  any other is refused, never empty), types with their abstract classes, the
  coordinate system (the identity onto `referenceSystem`) and integrity. An
  extension's type (`+Name`) may be of any class: never answer "no" for it.
- `CityJson::shape` states an object's surfaces at one level of detail as
  polygons over positions less a base, each coordinate computed on decimals
  and rounded once (`src/decimal.rs`). Never write
  `translate + v * scale` in floating point.
- Level 0 is a footprint: the shape of land, never of something standing.
  A level chosen and not stated is a refusal, never another level.
- What is not read (textures, points and lines, extensions) is an integrity
  warning. Semantic surfaces are not read yet.
- No IFC crate, no geometry kernel, no meshing, no reference system
  arithmetic here (`SIDELESS_ADAPTERS` in `scripts/architecture.py`): placing
  and meshing are the host's (`crates/hosts/ifc-axiolid/src/city.rs`).

Run `cargo test -p axioval-cityjson`. With `CITYJSON_EXAMPLES` naming a
directory of checkouts (`cityjson/specs`, `cityjson/themotherofallfiles`,
`cityjson/cjval`), `cargo test -p axioval-cityjson -- --ignored corpus` also
reads every example published there.
