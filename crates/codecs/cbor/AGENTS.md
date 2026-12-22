# `axioval-cbor`

Deterministic CBOR (RFC 8949, section 4.2.1) of the JSON data model, as a
`serde` format. The encoding is specified in `docs/src/binary.md`,
"Documents"; the page, this crate and `packages/binary/tests/reader.py` must
say the same.

- One encoding per value. The reader refuses every other one by name
  (`Problem`): never accept and normalize. `tests/hostile.rs` asserts that
  whatever reads writes back to the same bytes.
- The JSON data model and nothing beyond: no byte strings, tags or
  non-finite numbers, map keys are text. A type's form here must be its form
  in `serde_json`; `tests/encoding.rs` (`agrees`) compares them. Only a
  non-finite number differs: refused here, `null` there.
- An integer never becomes a floating value or the reverse.
- Untrusted input: no panics, no `unsafe`, every count checked against the
  bytes left before anything is allocated, `Limits` on depth and items.
- `from_slice` lets a type ignore members, as `serde` does.
  `from_slice_exact` refuses that; contracts are read with it.
- Depends on `serde` and `thiserror` only, on nothing in this tree. No crate
  in the registry both writes this encoding and refuses all others.
- Run `cargo test -p axioval-cbor`.
