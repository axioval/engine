# `axioval-binary`

The open binary interchange format of rule packages, reports, tables and
meshes, and the export profile of the same name. `docs/src/binary.md` is
the specification and comes first: change it with any change here, and
write `tests/reader.py` from the page, never from the Rust code.

- `container.rs` is the framing, `contents.rs` the documents, `mesh.rs` the
  arrays, `profile.rs` the export profile.
- One file per contents: `Contents::from_bytes` and `to_bytes` are inverse,
  and every byte is under a checksum or checked to be zero. The reader
  compares offsets with the only possible layout; keep it that way instead
  of accepting others.
- No second schema. Documents are the `serde` form of the `axioval-ir`
  types; never add a wire struct for one. The mesh list and the summary are
  this crate's own and specified on the page.
- Nothing is dropped silently: a document holding a member its type does not
  keep is refused (`from_slice_exact`), an unknown section is refused or kept
  in `Contents::unknown`.
- Depends on `axioval-ir`, `axioval-export` and `axioval-cbor`. The check
  record belongs to the program that wrote it and stays opaque here.
- Format version 1 is fixed. `tests/data/everything.axb` pins its bytes; a
  contract or fixture that changed is recorded anew with
  `AXIOVAL_BINARY_RECORD=1 cargo test -p axioval-binary --test independent`,
  a change of the framing or the encoding is a new version instead.
- `tests/independent.rs` runs `python3` (standard library only) on the
  golden file and on thousands of changed ones: both readers accept and
  refuse the same.
- Run `cargo test -p axioval-binary`; `cargo bench -p axioval-binary`
  compares size and time with JSON.
