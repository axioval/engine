# `axioval-html`

Self-contained HTML reports of a check run, rendered from a template.

- Depends on `axioval-ir` and `thiserror` only. Never the engine, a source
  adapter, an IFC type or a template engine: the host names the external
  identity scheme (`Options::external_id_scheme`).
- Templates are data. `Template::parse` knows placeholders (`{{slot}}`)
  and literal text, nothing else: never add conditions, loops,
  expressions, includes or any way for a template or a rule package to run
  code. A template that leaves out `summary` or `not-evaluated`, repeats a
  section or names an unknown slot is refused.
- Self-contained: the style is inline (`DEFAULT_STYLE`), and the output
  references no external resource and holds no script. Escape every text
  taken from a report or a project (`escape`).
- Fail closed: not-evaluated outcomes always have their section, an
  unknown table value reads `not evaluated`, and an interval shows both
  bounds with full precision; never round a bound or collapse an
  interval into one number.
- The status line counts what was not evaluated and not run beside the
  findings, on the cover too: `Options::not_run` (a part of the check the
  report knows nothing of) keeps a clean report from reading as passed.
  Superseded objects are listed under the not-evaluated outcomes.
- Every word the sink writes is in `src/labels.rs`, so a translation
  touches nothing else. Never inline a label in the rendering code.
- Names are the host's words too (`Options::names`): escape them, never
  translate them, always show the id beside one, and write the same bytes as
  before without any. The style sheet is part of those bytes: a name is a
  `<bdi>`, which needs no rule of its own.
- What was not evaluated is summed up by cause ahead of its list, by
  `axioval_ir::causes` and nowhere else: never group outcomes here. Show the
  causes and every count whatever `Options::not_evaluated` does to the list,
  and take a host's causes only where they account for every outcome
  (`causes::accounted`).
- A finding may cite thousands of objects and pieces of evidence, and as many
  findings may cite them: list `Options::cited` and count the rest, the
  evidence that is not exact among it, and put nothing together that is not
  shown. What is about the subject itself is listed first.
- Inputs and digests are the host's words (`Options::inputs`); never
  compute a digest here.
- Deterministic: the caller supplies the date; never read the clock.
  Sections follow report order; rules and categories are sorted.
- PDF is the host's step: printing this HTML through a browser. Never add
  a browser or a PDF writer here.
- Run `cargo test -p axioval-html`; `tests/html.rs` renders the default
  and custom templates and hostile text in every field.
  `tests/golden/report.html` is the default page: rewrite it with
  `AXIOVAL_BLESS=1` only for a change meant to alter it, and look at the
  page in a browser, on screen and printed.
