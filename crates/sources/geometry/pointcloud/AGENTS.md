# `axioval-pointcloud`

LAS, LAZ and E57 point clouds as geometry evidence (#191).

- A cloud is evidence, never objects: no source, session, object or finding.
  The adapter takes a body as the engine's `BodySurface` and answers the
  engine's `PointCloudService`. No IFC crate and no kernel
  (`SIDELESS_ADAPTERS` in `scripts/architecture.py`).
- `src/file.rs` opens a file by its signature and hashes it. `src/las.rs`
  reads LAS headers, records and points itself, and hands LAZ points to
  `laz`; `src/e57.rs` reads through `e57`. Hold every count, length and
  offset against the file's length before using it, and allocate nothing by a
  number a file states. `Metered` bounds what the `e57` crate queues; keep it
  under any new way of reading a cloud. The release binary aborts on a panic,
  so a panic in a decoder is a bug to refuse before it (`tests/read.rs`,
  `damaged_files_are_read_or_refused`, `AXIOVAL_SWEEP=<rounds>` further).
- `src/crs.rs` reads a coordinate reference system by its EPSG codes only,
  never by a name or parameters, and refuses another unit than metres.
- `src/index.rs` keeps the points in cubes near the bodies, 12 bytes each,
  against the check's memory budget. Nothing may depend on the order of the
  points: capacities, ties and refusals included.
- `src/side.rs` and `src/distance.rs` state in their module documentation
  which bound rests on what. An upper bound uses a point and its error, and no
  claim. A lower bound uses the density around the place it is taken at, never
  an average and never a place without points; or, for a distance, the
  request's claim. Change neither without changing the argument, and let
  `tests/sweep.rs` prove it (`AXIOVAL_SWEEP=400`, some ten minutes): it
  compares every interval with the distance to the surfaces the points were
  taken of. `an_error_the_same_at_every_point_is_held_by_both_bounds` is the
  test that fails when a bound forgets the error.
- `src/cover.rs` tells which places of a side a point can speak for, for both
  `side.rs` and `shape.rs`. What it cannot tell is unsure, which claims
  nothing; never widen `Within` or `Clear` by a guess.
- `tests/scale.rs` (ignored) measures time and memory for the numbers in
  `docs/src/point-clouds.md`. `tests/common/mod.rs` writes the test files;
  the command line's tests include it by path.
