# `axioval-cli`

Strict command-line entry point for normalized Axioval packages and validation runs.

CLI output and exit codes are public automation contracts. Parse packages fail closed, write diagnostics to stderr, and use non-zero status for invalid input or execution failure.

- `--ruleset` repeats for `check` and `validate`, compiled through `compile_rulesets`; qualified rule ids (`package-id/rule-id`) are a report contract.
- `check` exit status: 0 complete and clean, 3 findings, 4 not evaluated without findings, 1 failure, 2 usage (clap). Status 4 exists so an incomplete check can never exit 0; never fold it into 0.
- Every output of `check` and `compare` goes through `Outputs` in `main.rs` (`emit`): the JSON first, each built and written on its own, a refusal named on stderr with its file and the run ended with status 1, never keeping another output from being written (#581). Write files through `crate::write` or `replace`, which put a finished file in place; never `fs::write` a target.
- The CLI is the host: it may enable several facade features and compose an adapter with a sink. Libraries never do.
- Never read the clock for BCF output when `--bcf-date` or `SOURCE_DATE_EPOCH` is given.
- `src/digest.rs` owns the saved result format (`CheckOutput`) and its two views. The summary must stay bounded by distinct groups, never by entry count; the listing must page. Every "next" hint must run unchanged in a POSIX shell: quote through `shell_quote`, which quotes `#` because an unquoted `#` starts a comment.
- Report tables are the `tables` section: one summary group per table (rows counted, columns as the message, a grouped table's group columns first), one listing entry per row (a grouped row prefixed by its group values in brackets). They never affect the status. `report --csv` (`digest::table_csv`) prints exactly one table, selected by `--rule` and `--table`; its header (`scope`, group columns, `<id>_lower`/`<id>_upper` per numeric column) is a public contract, and an unknown value is empty, never zero.
- The result's `objects` field is additive (`serde(default)`), so results saved before it existed still load. It labels resource objects from `Report::resources` (`Report::object`), never from the project alone.
- `--geometry` is the host layer's IFC→Axiolid bridge, `axioval-host-ifc-axiolid` (`crates/hosts/ifc-axiolid`), taken through the facade's `ifc-geometry` feature as `geometry`. It belongs there and nowhere else: the adapters must not depend on each other, and the CLI must not fork it. Read and follow that crate's `AGENTS.md` before changing anything about meshing, the geometry services, the local frame or alignments. The CLI keeps only command-line concerns: `src/bounds.rs` (BCF cameras), `src/timings.rs` (`--timings`), `snapshot_meshes` (kept meshes for BCF snapshots), printing the `geometry` record and `compare`. `tests/check.rs` stays the bridge's end-to-end test, and its unit tests moved with it.
- Every model is read through `import` in `main.rs` (`compare` too): an ifcZIP archive (zip magic or `.ifczip`) through the adapter's `read_ifc_zip`, named `archive/member`, and the member's STEP bytes are what geometry meshes. Never unzip here. An ifcXML document (`is_ifc_xml`) is imported with `import_ifc_xml_session`, and the bridge parses its bytes with the adapter's `read_ifc_xml`, never the codec directly, so geometry sees the same proven model; STEP bytes likewise go through the adapter's `read_ifc_step` (the session's reader, which accepts a REAL without its decimal point and reports it), never `StepCodec`. `ifc-step` is a dev-dependency only.
- `--model PATH[:DISCIPLINE]` repeats: each file is imported as its own session and `EvidenceSession::federate` combines them before geometry is attached. The bridge meshes every source into one set only where it shares the first source's frame (see its `AGENTS.md`); `--declare-shared-frame` (with `--geometry`) sets `Options::with_declared_shared_frame`, and every source measured on it is named in the additive `geometry.declared_frame_sources`, noted on stderr and counted in the summary (`GeometryCounts::declared_frame`), never shown as read. Never key anything on a bare local id: two files share `#10`. Each model's file name is stated as its source's `fileName` metadata. `--discipline-map FIELD:PATTERN=DISCIPLINE` is applied after federation; the result's additive `sources` field lists each source's discipline and origin (`declared`, `mapped` with rule and value) or why the map left it without one.
- `src/compare.rs` is `axioval compare`: two single-model sessions matched by `GlobalId` through `axioval_rules::compare_sessions` (`--property-set` and `--all-property-sets` list sets through enumeration; relationship kinds always, `with_relationships`). The same comparison as a rule is the `model-comparison` capability over `check --model a.ifc:base --model b.ifc:revised`; `tests/check.rs` runs it. Its result is a `CheckOutput` with the additive `comparison` field (owned by `digest.rs`), so `report`, `--summary` and `--bcf` stay shared through `emit`; exit status as for `check`. Two files with one name become `name@base` and `name@revised`; never let the two revisions share a source id. `--geometry-mode mesh` (requires `--geometry`) compares surfaces across the two sessions' own proximity services (`with_mesh_geometry`); its records carry an additive `witness` per change and the comparison's `geometry_mode`, both omitted otherwise so bounds results stay byte-identical; a pair with exact boundaries on both sides is measured between them (measure `boundary`). `tests/compare.rs` runs it end to end, round columns between boundaries included.
- Walkability takes every role from its request; metric routing takes surfaces (`IfcSpace`), portals (`IfcDoor`, opening voids) and connectors (stairs, ramps, transport elements) from IFC classes. Never declare a door clear width from `OverallWidth`: it includes the lining, and an overstated clear width turns an undecided route into a false pass.
- BCF cameras come from `bounds::bounds` (`src/bounds.rs`): the proximity service's enclosing extent of each object the report names, only with `--geometry`. An unmeasured object is left out, never estimated; without `--geometry` pass `None` so the archive stays byte-identical. `--bcf-version 3.0` fails (status 1, nothing written) when a viewpoint has no camera.
- `check --geometry` meshes what the plan's rules can ask about (#410): `demand` (every body with `--mesh-all`, `--locate geometry`, `--derived-from`, `--bcf-snapshots` or `--zones` files, whose placement reads every body's bounds, else `axioval::engine::geometry_demand`), then `run_check`: `Nothing` attaches nothing (`geometry::unattached` for the record) and watches every `geometry::service_types()`; `Objects` attaches `Options::with_only` and watches every service type but the ones the rules named and `LocalOrigins` (the same whatever is meshed); a watched service asked for, or a left-out body reached (`GeometryReport::reached_left_out`), discards the run (`Checked::Reached`), notes it on stderr and runs again from freshly read sources with every body. Model revisions and unknown relation pairs read no body and are taken once, before; zone placements are checked against the session as kept, after. A BCF archive of a run that meshed less frames the objects its report names by a second `with_only` attach (`named_bounds`), so cameras stay byte-identical. The record's additive `not_meshed` counts the bodies left out; model-data warnings cover only meshed bodies. `tests/check.rs` `with_geometry_a_free_floor_rule_meshes_only_…` and `with_geometry_a_property_rule_meshes_nothing` hold the report to `--mesh-all`'s byte for byte. No rule shipped today reaches past its statement, so the run again is pinned below the CLI: `ServiceWatch` (core unit test) and `LeftOutWatch` (`axioval-axiolid` `tests/left_out.rs`).
- BCF colouring is on with `--geometry` or when `--bcf-subject-color`/`--bcf-related-color` is given, off with `--bcf-no-color`; without any of them and without `--geometry` pass `colors: None` so the archive stays byte-identical.
- `--bcf-isolate` sets `Options::isolate`, `--bcf-section-box` sets `Options::section_box` and `--bcf-frame-witness` sets `Options::frame_witness`; none is on by default.
- `src/ids.rs` is `check --ids` and `ids translate`: the document is translated by `axioval-ids` in memory, and a specification with any gap runs none of its rules (its folder is dropped) and is listed on stderr and in the result's additive `ids` field. A check with such a specification never exits 0 (4 without findings); `ids translate` exits 4 when it left one out. Both paths run the same packages, so `ids translate` then `check --ruleset` reports as `check --ids` does; `--ids-filter` hands a selector file to `Options::with_filter` and is recorded in the `ids` field; `tests/ids.rs` pins it, the storey prefilter included. `ids export` hands its packages to `axioval_ids::export`, lists every rule not exported on stderr, and exits 4 when it wrote the document without some, 1 (writing nothing) when none is exportable; `tests/ids.rs` pins a clash rule listed beside an exported property rule. The document is audited first (`TranslateError::Invalid`): any audit error exits 1, writes nothing and lists every finding (`digest::IdsAuditFinding`); warnings never refuse or change the status, and go to stderr and the `ids` field's additive `warnings`.
- `--bcf-snapshots` makes `geometry::attach` keep each meshed object's
  triangles (`GeometryReport::meshes`, `keep_meshes`), converted by
  `snapshot_meshes`, and exports through
  `bcf::export_with_snapshots` with `bcf_snapshot::Renderer`. Without
  `--geometry` it fails before writing anything; without the flag meshes
  are not kept and the archive is byte-identical.
- `tests/parity.rs` holds built-in capabilities to parity with their re-expressions on the pinned public models (`fixtures/parity`), through `check --geometry --rule-status`; it is ignored unless `AXIOVAL_PARITY_MODELS` names the fetched models, and then fails on any difference a case's `parity.json` does not record and on any recorded one no longer shown. Its non-ignored test compiles every case against the registry and checks every `recorded` rule has a recording for each model. A case's `recorded` rules (capabilities replaced by templates) are compared with the outcomes the replaced implementation reported, stored in `recorded/<model>.json`; `AXIOVAL_PARITY_RECORD=1` rewrites them, only before an implementation is replaced, never to make a difference disappear. Record a divergence with its reason and decision; never widen a comparison to make one disappear. A compared rule must judge something on some model: an outcome on either side, or objects its summary says it checked (a rule passing everywhere judges them, and the summaries are compared, #377); one judging nothing fails the case.
- `tests/determinism.rs` is the determinism gate (#441): each of `CASES` (parity cases' packages) over a generated building, and with `AXIOVAL_PARITY_MODELS` (its ignored test, run beside `parity`) over every public model, in every row of `VARIANTS` (the hidden `--rule-order`, `--no-reuse` and `--keep-derivations` beside `--threads`, with the rules at once and with `--serial-rules`, #406); every result must be the first's byte for byte. The checks run again in every row of `BUDGETED`, under the hidden `--evaluation-budget` small enough to run out (#447), and the fixture test requires a rule refused part way and rules refused whole by the backstop, so those rows never go inert. Keep it generic: a new switch that must not change a result is one more row. `--rule-order`, `--no-reuse`, `--keep-derivations` and `--evaluation-budget` are hidden diagnostics, never a way to change a result.
- `benches/templates.rs` is the template benchmark (#279, `docs/src/performance.md`): each `PAIRS` capability's rules run by the default registry and by one with its reference in its place (`CapabilityRegistry::replace`), on a generated fixture and the public models, meshed by the bridge the binary links (`axioval::ifc_geometry`; never fork it), held to `Parity::contract()` first. Its peak heap comes from the bench-only `peak_alloc` global allocator. `scripts/bench.py` runs and judges it; never fold it into `cargo test`. Its records list every run of both sides in order (`times_ns`, `peaks_bytes`, run `i` of each side paired) and `--only FILE` measures just the named `[capability, input]` pairs (a gate's further rounds, #293); keep both additive.
- `tests/golden/federated-counts.json` is the report of `counts_over_federated_models_keep_their_report_in_bounded_time` (#429), written by the binary before relationship universes were shared; it pins that report byte for byte and the run under a bound on its processor time (`processor_time`, #576). Rewrite it (`AXIOVAL_BLESS=1`) only for a change meant to alter the report, never for a performance change.
- `tests/golden/escape-repeated-steps.json` is the report of `escape_routes_over_repeated_steps_keep_their_report_in_bounded_time` (#428), written by the binary before closed chains were asked once; it pins escape routes whose `exit_path` repeats steps with `+` byte for byte, beside the same exits spelled out, under a bound on its processor time (`processor_time`, #576). Rewrite it only for a change meant to alter the report.
- `tests/check.rs` runs the real binary; keep a case for every exit status. Update `docs/src/cli.md` with any change to arguments, output or status.
- `check --locate` builds the IFC `LocationPolicy` (`IfcBuildingStorey`, `IfcSpace`, containment and aggregation, `Name`); `none` must leave the result byte-identical. `report --location` keeps outcomes whose location is unresolved.
- `check` identifies every finding with `Report::identify_findings` over
  `bcf::IFC_GLOBAL_ID_SCHEME`, the scheme the BCF sink keys topics by, so a
  decision and a topic GUID are one key. `--decisions` applies a decisions
  file (loaded before the run, so a bad file fails before any work);
  decisions never change the exit status. `decide` writes the decisions
  file with each finding's basis and writes nothing when any `--finding` is
  not in the result. `report` prints ids and decisions, counts them in the
  summary, lists stale ones as the `stale-decisions` section and filters by
  `--decision`.
- `check --decisions-from ARCHIVE` reads the BCF bytes before the run (a
  missing file fails before any work), imports them with `bcf::import`
  after identification and applies the decisions; it conflicts with
  `--decisions`. Unmatched topics go to the additive `unmatched_topics`
  field (`digest::UnmatchedTopicRecord`), the `unmatched-topics` section and
  one stderr warning; they never change the exit status. It imports with
  the run's `rule_labels`, so the export's own labels are not read back as
  a reviewer's.
- `decide --assign-to/--due/--priority/--label` keep their earlier values
  when a later decision does not restate them, and `--comment` appends to
  the finding's thread, never replaces it.
- `src/server.rs` is `axioval bcf push` and `pull`. It rebuilds the project
  from the result's `objects` (kind and GlobalId of every object the report
  names; resource objects stay with the report) and maps topics only
  through the sink and `axioval-bcf-api`. Credentials come from
  `AXIOVAL_BCF_TOKEN` or `AXIOVAL_BCF_CLIENT_SECRET`, never from arguments,
  and are never written. `tests/check.rs` includes the API crate's
  in-process server by path; never call a real server. HTTPS only with the
  `tls` feature.
- `--xlsx` (shared by `check` and `compare` through `OutputArgs`) writes
  `axioval-xlsx`'s workbook with the GlobalId scheme as the external
  identity column, created at `SOURCE_DATE_EPOCH` or now
  (`epoch_seconds`). It is built with every other output before anything
  is written; `tests/check.rs` reads two takeoff sheets back.
- `--icdd` (shared through `OutputArgs`, `src/icdd.rs`) writes
  `axioval-icdd`'s container: the JSON exactly as `--report`, the BCF
  archive exactly as `--bcf`, the model bytes as imported and the packages
  as loaded (`Ran::parts`, filled only with `--icdd`). The clap group
  `issues` joins `--bcf` and `--icdd`, so the `--bcf-…` options shape both.
  Results are loaded through `load_result`, which reads one out of a
  container too; never parse a result with `load`. No file but `--result`
  is ever written from a container. `tests/icdd.rs` covers it, the evidence
  locators' form (which `axioval-icdd` reads without knowing the IFC
  adapter) included.
- `--binary` and `--binary-meshes` (shared through `OutputArgs`,
  `src/binary.rs`) write `axioval-binary`'s file: `Contents::of_result` over
  the very `CheckOutput` `--report` writes, so `binary to-json` gives that
  file back byte for byte (`tests/binary.rs`). `load_result` reads a result
  out of one. The bridge's meshes are kept on `Ran::meshes` before the
  snapshot renderer takes them. `binary from-json` refuses a member
  `CheckOutput` does not keep; never convert through `load_result` alone,
  which ignores it.
- `--html` (shared through `OutputArgs`) renders `axioval-html`'s report,
  dated by `--html-date` or `SOURCE_DATE_EPOCH` and otherwise undated: it
  never reads the clock. `Ran` and `html_inputs` name the rulesets and
  supplied files on its cover, `html_not_run` every specification with a
  gap, so a check exiting 4 never shows a passed cover. `--html-template` is read and
  parsed by `OutputArgs::prepare` at the start of `check` and `compare`,
  so a missing or refused template fails (status 1) before any work.
  Never run anything from a template; never print a PDF here.
- Packages are read only through `load_ruleset` and `load_definitions` in
  `main.rs` (and `packages`, which joins them), which load the table files
  they name from the directory holding the package file; never parse a
  package with `load` alone, or a `tableFile` parameter reaches the binder
  unloaded. A `.mcs` file, or one opening with the ZIP magic, is an MCS
  archive read by `axioval_mcs` (table files from the archive): a `ruleset`
  archive only through `--ruleset`, with the definitions it carries, a
  `definitions` archive only through `--definitions`. Carried and supplied
  definitions are joined by `axioval_mcs::resolve_definitions`, never here;
  never unzip an archive in the CLI. `tests/mcs.rs` pins that archives check
  as the JSON they carry.
- `check` reports every end of a declared relation's listed pair that names
  no single object (`unknown_relation_objects`, taken before the run) as an
  integrity record `relation-object-unknown` (warning, locator
  `axioval:derived.relation;id=<id>:pairs#row=<n>`); it never changes the
  exit status, the rules it leaves undecided do.
- `check --relations RELATION=FILE[#SHEET]` (`relation_arg`,
  `supply_relations`) reads each file with `SuppliedPairs::read` and
  supplies it to the plan right after compiling, before any model is read:
  an undeclared or non-supplied relation, a second file, an unreadable,
  oversized or refused file fails with status 1 and writes nothing. Each
  file is recorded in the additive `relation_files` field
  (`digest::RelationFileRecord`: relation, file name, SHA-256, pair count),
  and a supplied relation given no file is the integrity warning
  `relation-pairs-not-supplied`; its rules are not evaluated, never run
  over an empty relation.
- `check --catalogue CATALOGUE[@VERSION]=FILE[#SHEET]` (`catalogue_arg`,
  `supply_catalogues`) is the same for a ruleset's catalogues:
  `SuppliedCatalogue::read` with the argument's version, supplied right
  after compiling, the same refusals with status 1, each file recorded in
  the additive `catalogue_files` (`digest::CatalogueFileRecord`), and a
  catalogue given no file the integrity warning `catalogue-not-supplied`
  (locator `axioval:catalogue;id=<id>`); the objects reading it are not
  evaluated, never defaulted.
- `check --measurements FILE` (`src/measurements.rs`, #627, ADR 0009) supplies
  the results of a declared measurement, read by `MeasurementResults::read`
  before any model is; each file is recorded in the additive
  `measurement_files` (`digest::MeasurementFileRecord`), one a rule reads and
  nobody supplies is the warning `measurement-not-supplied`, one no checked
  object can read `measurement-not-read`. Never start a program here.
- `check --model-revision [DOCUMENT=]REVISION` (`src/results.rs`, #323):
  once the models are read, and only when a ruleset declares a results
  catalogue, each model's revision (`ModelRevision`: the SHA-256 of its
  file as given, plus the stated revision) is supplied for every source
  read from it (`ExecutionPlan::supply_model_revision`), and every
  `ExecutionPlan::stale_results` entry is the integrity warning
  `calculation-result-stale` or `calculation-result-untraceable` (locator
  `axioval:catalogue;id=<id>#entry=<key>`). A revision naming no model,
  stated twice, or bare beside several models fails with status 1.
- `check --zones FILE` (`src/zones.rs`, repeatable) reads each GeoJSON
  file with `ContextZones::read_geojson` and supplies it to the plan right
  after compiling (`ExecutionPlan::supply_context_zones`): an unreadable,
  oversized (64 MB) or refused file, or a zone id two files state, fails
  with status 1 and writes nothing. Each file is recorded in the additive
  `zone_files` (`digest::ZoneFileRecord`: file, SHA-256, reference system,
  zone ids). A plan reading zones (`ExecutionPlan::context_zone_reads`)
  with no file is the integrity warning `zones-not-supplied`, a zone it
  names that no file states `zone-not-supplied` (locator
  `axioval:zone;id=<id>`); the values reading them are not evaluated.
  `[ACCURACY=]FILE` (`zone_arg`): a file opening with `{` is GeoJSON and
  takes no accuracy, one opening with `<` is GML (`ContextZones::read_gml`:
  an `XPlanAuszug` is a zoning plan, #321, anything else a cadastre) and
  needs it; the record adds `format` and `accuracy_metres`, and a kind
  read by `stands_in` that no file states is `zone-kind-not-supplied`.
  After the models are read (`check_placements`, before the run) each
  file's `placements` record per source whether `ContextZones::placed_extent`
  places it (`model`/`matches`/`refused`, warning `zone-reference-mismatch`)
  and whether the placed extent meets the extent of the source's measured
  bodies (`overlap`/`apart` with `gap_metres`, warning
  `zones-apart-from-model`, or `unchecked` with the reason) (#319).
- `check --terrain KIND@ACCURACY=FILE[#SURFACE]` with `--terrain-in
  model|map` (`src/terrain.rs`: `terrain_arg`, `read_terrains`) reads each
  LandXML surface with `TerrainSurface::read_landxml` before any model is
  read and gives the runtime one `TinTerrain` (`Runtime::with_terrain`).
  The accuracy is required in the argument (LandXML states none) and the
  frame by `--terrain-in`: never default either. A second file for one
  ground, an unreadable, oversized or refused file fails with status 1 and
  writes nothing; each file is recorded in the additive `terrain_files`
  (`digest::TerrainFileRecord`). A ground the plan reads
  (`terrain_kinds_read`) that no file supplies is the integrity warning
  `terrain-not-supplied`; its values are not evaluated, never measured
  against the other ground. `tests/terrain.rs` runs it end to end.
- `check --point-cloud ACCURACY=FILE --point-cloud-in model|map` (#191,
  `src/cloud.rs`) hands the clouds to the bridge
  (`Options::with_point_clouds`) with the check's memory budget, only when
  the plan reads one (`reads_point_clouds`) and never when bodies are meshed
  again for BCF cameras. The accuracy and the frame are required: never
  default either. What became of each is `geometry.point_clouds`; a cloud
  not compared with is also an integrity warning.
  `tests/point_cloud.rs` runs it end to end in all three formats, written by
  the adapter's own test writers.
- `check --threads N` runs the independent rules at once on more than one thread (`Runtime::with_rules_at_once`, #406) unless `--serial-rules`; the result is the same either way, and the determinism gate runs both.
- `check --timings` prints each phase's time on stderr as it ends (`src/timings.rs`, `Stopwatch`; the bridge's phases through `Options::with_timings`; rules through `Runtime::with_rule_observer`, each timed from its own start by rule id, since rules at once interleave) and never changes the result or status; `tests/check.rs` pins it. Envelope declarations (`IsExternal` of every meshed object) are read on the first envelope membership request (`LazyEnvelope`), never eagerly: a ruleset without an envelope rule resolves none (the same test).
- `check --stats` prints the reuse report on stderr at the end of each run (`src/stats.rs`, through `Runtime::with_derivation_observer`, #442): a `stats` header naming `stats::FIELDS`, then one tab-separated line per derivation kind or memo table. `--timings` prints no derivation lines; keep reuse in `--stats`. `tests/check.rs` (`with_geometry_stats_report_each_derivation_kind_outside_the_result`) pins the fields, not the timings, and that the result is byte-identical with and without it.
- `check --derived-from DERIVED=ORIGINAL` (#390, with `--geometry`, models by source document, resolved in `geometry_options` after the models are read) sets the bridge's `Options::with_derived_from`, with `--derived-match id|id-or-geometry` and `--derived-tolerance`. The report's `superseded`, the additive `geometry.superseded` (`digest::SupersededRecord`) and `geometry.derived_unmatched`, and the summary's `derived:` line show what was superseded and why the rest stays evaluated; the result's `objects` labels superseded objects too. Without the flag the result is unchanged; an unresolvable declaration fails with status 1 before anything is written.
- `check --rule-status` records `Report::rules`; the summary lists them bounded by `--top` (rules that did not pass first) and never changes the exit status.
- `check --rule-timings` (`Runtime::with_rule_timings`, implying `--rule-status`) adds each rule's `timing` to its summary; the summary's `slowest` lists the slowest rules bounded by `--top`. Without the `timing` fields the result equals the `--rule-status` one (`tests/check.rs` pins it); never let a timing change a finding, an identity or the exit status. `--timings` stays stderr only.
- City models (#192, #543) are `--model`s like any other, told by their
  content (`cityjson::is_city_json`, `citygml::is_city_gml` before ifcXML's
  own test), never by the file name.
  `--city-lod` picks the level of detail; `geometry.placed_sources` records
  the map both models name and whether their heights are compared
  (`tests/city.rs`).
