# `axioval-cityjson`

CityJSON 1.1 and 2.0 read into `axioval-city`'s model (#192).

- `read_city_json` (`src/json.rs`, `src/model.rs`) reads a whole file or
  refuses it, naming where: size limit, version, duplicate ids and keys,
  index bounds, array depth, positive scales. `CityModel::new` checks the
  families.
- Vertices stay whole steps with their transform (`Vertices::Grid`). Never
  write `translate + v * scale` in floating point.
- Textures and materials are noted as not read. What a city model means
  (types, levels of detail, services) belongs in `axioval-city`, never here.
- No IFC crate, no geometry kernel (`SIDELESS_ADAPTERS` in
  `scripts/architecture.py`).

Run `cargo test -p axioval-cityjson`. With `CITYJSON_EXAMPLES` naming a
directory of checkouts (`cityjson/specs`, `cityjson/themotherofallfiles`,
`cityjson/cjval`), `cargo test -p axioval-cityjson -- --ignored corpus` also
reads every example published there.
