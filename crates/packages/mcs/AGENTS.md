# `axioval-mcs`

Reads and writes MCS package archives (`.mcs`): the canonical ZIP container, its
metadata, the normalized packages as the IR's `RuleSetPackage` and
`DefinitionPackage` with the files they name, and their tests. See
`docs/src/mcs-archives.md`.

- The contract is axioval/mcs's, never this crate's: its `contract/` and
  `docs/mcs-format.md`. The conformance cases pinned in `fixtures/mcs` say what
  to accept and refuse; a rule changes there first, with a case.
- `src/v0_1.rs` and `src/v0_2.rs` read one layout each, `src/write.rs` writes the
  newest. What is written is read back before it is handed out.
- Fail closed, one `McsError` variant per refusal a host acts on. The
  container is parsed byte by byte (`src/container.rs`) before anything is
  inflated; never hand it to a lenient ZIP reader first.
- Never evaluate Pkl sources, and never run anything from an archive.
- Core to the architecture gate: it reads packages, never a model, and
  depends on `axioval-ir`, `axioval-engine` (`PackageFiles`, the table-file
  loaders) and format-neutral libraries (`flate2`, `sha2`,
  `unicode-normalization`, `caseless`). `axioval-rules` is a path-only dev-dependency; the facade re-exports this crate, so it is never one.
- `fixtures/mcs-v0.1.0` holds real output of the packer of layout 0.1.0; tests change one thing in an unpacked copy
  (`tests/support`) and assert the exact refusal. Never edit a fixture
  archive by hand.
- Run `cargo test -p axioval-mcs`.
