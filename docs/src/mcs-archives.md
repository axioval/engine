# MCS package archives

The [Model Checking Specification](https://axioval.github.io/mcs/) (MCS) states
how rule packages are written down: the documents, their versions and digests,
and the `.mcs` archive that carries them. This page tells how the engine follows
it. What the format says is told there, in its
[package contract](https://axioval.github.io/mcs/package-contract/) and its
[container format](https://axioval.github.io/mcs/mcs-format/).

## One contract

The engine does not state the format a second time. `fixtures/mcs/` holds the
contract and the conformance cases of one MCS commit, named in `revision.json`,
and the engine core embeds the contract without its texts
(`crates/engine/core/src/format/contract.json`). What the contract limits is
enforced from it.

`scripts/mcs_contract.py` ties both repositories together:

| Command | Does |
| --- | --- |
| `check` | compares the contract with what the engine's types and built-ins state; part of the gate |
| `propose ../mcs` | writes what the engine has and the contract lacks into an MCS checkout |
| `pin ../mcs` | takes over the contract and cases of that checkout's commit |

So a new parameter or expression is proposed to MCS, described and given cases
there, and pinned here. Until then the gate fails.

`crates/facade/axioval/tests/mcs_conformance.rs` runs every case: a valid package
or archive is accepted with the digests the case states, every other one refused.

## Reading

```rust,ignore
let archive = axioval_mcs::read_file(path)?;      // or read(&bytes)
match archive.kind() {
    PackageKind::RuleSet => {
        let (ruleset, carried) = archive.into_ruleset()?;
        let definitions = axioval_mcs::resolve_definitions(installed, carried);
        let plan = compile(&registry, &definitions, &ruleset)?;
    }
    PackageKind::Definitions => installed.extend(archive.into_definitions()?),
}
```

Layouts 0.1.0 and 0.2.0 are read. Every refusal is its own `McsError`. The
container is checked byte by byte before anything is decompressed, documents have
to be in their normal form, and files, tests and models have to be named by a
document. Pkl sources are never evaluated and nothing from an archive is run.

Which definition package a rule set gets is the compiler's to decide:

- pinned: the given or carried one with that version and digest, or
  `OtherDefinitionPackage`;
- by id: the only one there is. Copies that say the same count as one; if they
  differ, `AmbiguousDefinitionPackage`;
- none: `MissingDefinitionPackage`.

`ExecutionPlan::packages` names what was used, by version and digest.

## Writing

`Package::of_ruleset` and `Package::of_definitions` take the documents,
`with_file`, `with_about` and `with_test` what comes along, and `write` returns
the bytes, once they read back. A read `Archive` converts into a `Package`, to
change it or to write an old archive in the current layout; its Pkl sources stay
behind. The export profile `mcs` does the same for a rule set
(`axioval export --profile mcs`).

## Not checked

That the documents are what their Pkl sources evaluate to is for the MCS tool to
verify (`mcs.pyz verify`). The engine's guarantees hold either way: it runs no
code of a package, and refuses what it cannot decide.
