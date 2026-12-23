# Contributing

See the repository [contributor guide](https://github.com/axioval/engine/blob/main/CONTRIBUTING.md).

The shortest acceptable loop is RED–GREEN–REFACTOR followed by `./scripts/check.sh`. Where [cargo-nextest](https://nexte.st) is installed, its `test` section runs the workspace's test binaries in parallel with it (doctests still through `cargo test --doc`); without it, and on CI, it uses `cargo test`. The `dev` and `test` profiles compile dependencies at `opt-level = 2` (debug assertions and overflow checks stay on), so the geometry tests, which spend their time in the axiolid kernels, stay short; the workspace's own crates stay unoptimized. Architecture-boundary changes require an ADR or an architecture-document update and a test that proves the forbidden dependency gate can fail.

Use scoped Conventional Commits on linear `main`. Keep logical changes atomic so `git revert` is a safe rollback mechanism.

Before a release, commit the candidate and run `./scripts/package.sh`. It packages and verifies every workspace crate through Cargo's temporary local registry, including unpublished intra-workspace dependencies. Push the candidate and run `./scripts/release-gate.sh` on it where nothing else builds: it runs the [template benchmark gate](./performance.md#where-the-gate-runs) and records its verdict as the commit status `template-gate`, which a `publish` run of the `Release` workflow requires to be `success`.

Crates reach crates.io only through the `Release` workflow (`.github/workflows/release.yml`), started by hand. `verify-only` tests the release tooling, prints the publication order, and verifies every archive. `publish` then runs in the `crates.io` environment: it scans every archive for the private forbidden terms, read from the environment secret `AXIOVAL_FORBIDDEN_TERMS_JSON`, and publishes the workspace with `scripts/publish-workspace.py` in dependency order. The upload uses a short-lived crates.io token that GitHub OIDC exchanges per attempt. No registry token is stored anywhere. A version already on crates.io is skipped, so a rerun resumes an interrupted release. A crate's first publish must also name this workflow and environment as its trusted publisher on crates.io.

## Layering a new check

A requirement is built in layers, so every rule a capability decides can
also be stated by an author, and a capability is a
[template](./templates.md) over the same parts
([ADR 0005](./adr-0005.md)):

- **Measurement in a measured value.** A quantity read through a service
  (a distance, a share, a count of what a search found) is registered in
  `axioval_ir::measured` and answered by a `MeasuredProvider`, usually a
  `measured.rs` beside the capability, reusing the capability's own code.
- **Decision in an expression or a generic judge.** Comparing a measurement
  with a limit, a band or a table row is an expression (or a shared judge
  such as `keyed-limit`), never new code per requirement.
- **Search-only logic in a capability.** A capability keeps what no single
  value states: routes, pairings, sight lines, the candidates a search
  narrows.

The architecture gate (`scripts/architecture.py`, mutation-proven by its
`--self-test`) holds this, call site by call site
(`scripts/measurement_gate.py`):

- **Service traits mark their measuring methods.** Every method of a
  `pub trait …Service` in a core crate carries a marker comment:
  `// gate: measures <kinds>` when it returns a measured quantity
  (`length`, `area`, `volume`, `plane_angle`, `number`, `truth`), or
  `// gate: reads` when it returns stated facts, identities, relations or
  configuration. A method without a marker fails, and one named `measure_*`
  cannot be marked `reads`. The gate reads the set of measuring methods from
  these markers, not from method names, so renaming a method does not hide
  it.
- **Every call site is in the ledger.** Each call of a measuring method (by
  name and arity, or as a `…Service::method` path) and each piece of inline
  geometry (`hypot`, `sqrt`, `atan2`, trigonometry) in the rules crate,
  outside a file that only implements registered `MeasuredProvider`s, is a
  call site keyed `module::function::method` in
  `scripts/measurement_ledger.json`, with the number of such calls in that
  function. A new call, in a new function or beside an existing one, fails
  until it is mapped, and an entry for a call that is gone is stale.
- **`providedBy` must match.** It names the registered measured values or
  member lists that expose the quantity. Each must be in the authoring
  catalogue (`crates/engine/rules/tests/golden/catalogue.json`), list the
  called method's service among its `services`, and have a dimension the
  method's marker declares (a plain number, a count or share, may be taken
  from any).
- **`searchOnly` is reviewed.** It names one kind from the closed vocabulary
  `SEARCH_KINDS` in the gate (`candidate-filter`, `pairing`, `route-search`,
  `obstruction-search`, `description`, `classification`,
  `revision-comparison`, `derivation` for inline arithmetic only, and
  `unregistered`), with a reason of at least four words. Adding a kind is a
  change to the gate. `unregistered` marks a measurement no value exposes
  yet: its reason names the issue that registers it, and their number is
  capped by `UNREGISTERED_BUDGET`, which only falls.

The gate also fails a capability without labels and help in
`crates/engine/rules/src/catalogue_texts.rs`; see the
[authoring catalogue](./catalogue.md).

**One implementation per quantity.** A measured value reproducing a
capability's measurement calls the capability's own function (or both call
one in the service contract), never a copy: a copy drifts apart the day
one side changes. The gate catches the simplest copy, a tolerance defined
twice: every `const <NAME>: f64 = <value>;` in `crates/engine/*/src` whose
name holds `EPSILON`, `TOLERANCE`, `SLACK` or `EPS` as a word is defined
once per name and value (values compared as numbers, so `1e-8` and
`1.0e-8` agree). One name with two meanings, or two names for one value,
passes; import the constant or call the function applying it instead of
repeating it.

## Messages

Every text that can reach a finding or a not-evaluated outcome is worded
with `message!` instead of `format!`, each value named:
`message!("{object} has no {what}", object, what = label)`. Numbers with a
unit come from `wording::quantity`, intervals from `wording::interval`,
lists from `.listed(", ")` instead of `.join(", ")`, and a text put together
of others from `wording::concat` or `append`. A constant text needs no
macro. Error types word their variants alike:
`#[error("{}", message!("no rail beside {tread}", tread = _0))]`. Wrap words
of the model or of a package that stand without backticks in
`wording::Verbatim`.

An evidence locator is no message. In a geometry adapter it is written with
`locator!`, which takes its values the same way
(`locator!("plan-span:{first}:{second}", first, second)`), so a store of
measurements knows the objects it names. Its parts are put together like a
message's: `locator!`, `.listed(",")`, `wording::append` and
`wording::concat`, and an object's local id alone is
`wording::LocalId(&object)`. A part written with `format!` must name no
object.

The errors of a library an adapter calls are worded by variant, where the
library has variants: the adapter's `library.rs` says each one in the
library's own words (`error.worded()`), and `wording::debugged` names an
error by its `Debug` text, whose variant has an entry (`ZeroArea`: „Ring
ohne Fläche“). Where a library gives only a text, a German message quotes it
and says whose it is: `„invalid header“ (Meldung der Programmbibliothek)`.
`message!` does so by itself for an argument whose type is a library's
error; an error passed on as text goes through `wording::quoted`.

Code written with `format!`, or rebased from before the catalogues, is
converted and catalogued with

```sh
scripts/messages.py && cargo fmt --all
AXIOVAL_BLESS=1 cargo test -p axioval-cli --test messages
```

The script (`--help`) converts every crate with a catalogue, or the files
named; `--check` only prints what it would change. The test gives each new
text a code in the crate's `messages/en.json`, drops the entries no text has
any more, and names the codes without a German text: write those into
`messages/de.json` in the words of the
[glossary](./message-glossary.md), and run it again without
`AXIOVAL_BLESS`. When you only reword an English text, edit its entry
instead, so the code stays. A literal of several words that is no message
(an evidence locator, a cache key) goes into
`crates/apps/cli/tests/messages/not-messages.json`.

A message that leaves an outcome open because other objects cannot be
measured says so with `wording::because_of(message!(…), objects)`: the text
stays as it is, and the outcome counts under why those objects cannot be
measured. Why they cannot be is noted by the geometry host
(`wording::note_cause`).

In `axioval-ids` and the command line, most literals are no message (usage
errors, file formats, generated definitions). There only a `message!` needs
an entry, the script leaves the files alone, and a constant text that a
report shows is entered by hand. The command line prints its notes with
`wordings::tell` and puts texts into a result with `wordings::said`.

A new crate whose texts can reach a report takes a catalogue of its own:
`messages/en.json` and `de.json`, `pub const MESSAGES`, `#[macro_use(message)]
extern crate axioval_ir;`, a line in `axioval::messages()` and one in the
gate's `CRATES`. The adapters of city models and point clouds have one,
since why a file states no body or no point becomes why a rule is not
evaluated. Crates whose errors only stop a command have none: `axioval-mcs`,
`axioval-icdd`, `axioval-binary`, the codecs and the sinks.

What stays English in a German report:

- the text of a library where it is quoted as such, codes, and words of the
  model or of a package;
- the errors that end a command before it checks anything (a file that
  cannot be read, a wrong option), unlike an IDS document its audit refuses;
- a BCF topic's type, priority, status and labels, on purpose: other tools
  filter by them and an import reads them back;
- a rule author's own `message`, on purpose.

What the message gate does not see:

- a new single word passed as an argument (`left`, `door`): it needs an
  entry written by hand, and only the test over the public reports can catch
  one, as far as those reports say it;
- a text put together with `push_str` or a `format!` of placeholders alone:
  each part has its entry, but the whole is not known. The same test finds
  it where a public report says it;
- a name of the model that stands unquoted, is not `Verbatim` and equals a
  catalogued word: it would be translated. Its type does not tell, since a
  message worded before it is a string too. `german.rs` checks every public
  case twice instead, with each name of the model the word `door` and with
  it a word no catalogue has, and fails where the messages differ; a name no
  public report says is not covered.

`crates/apps/cli/tests/german.rs` looks for common English words in what a
German check prints: on both streams, in the HTML report and in the
listings of the saved result, over an IDS document of every facet, and with
the public models (`AXIOVAL_PARITY_MODELS`, `IDS_TEST_CASES`) over every
parity case and IDS test case.
