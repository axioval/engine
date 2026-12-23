# `axioval-xlsx`

Spreadsheet workbooks (`.xlsx`) of a report's findings, not-evaluated
outcomes and report tables.

- Depends on `axioval-ir`, `rust_xlsxwriter` (no default features) and
  `thiserror` only. Never the engine, a source adapter or an IFC type: the
  host names the external identity scheme (`Options::external_id_scheme`).
- Fail closed: not-evaluated outcomes are rows of the `Findings` sheet,
  never left out, and an unknown table value is a shaded blank (with
  `not evaluated` as a number's exactness), never zero or an empty string.
- `Options::names` adds the columns `rule name` and `name`; without any name
  the columns are the ones before names, so a reader of them never breaks.
- The `Not evaluated` sheet shows the causes `axioval_ir::causes` groups;
  never group outcomes here. It is there only when something was left open.
- Never collapse an interval: both bounds are written as numbers and the
  exactness column says `bounded`. Numbers are numeric cells, never text.
- Deterministic: the caller supplies the creation time, sheet names derive
  from the report alone (`sheet_names`), rows follow report order. Never
  read the clock here.
- A text longer than a cell holds is cut and says how many characters it
  leaves out (`fitting`): one long message must not cost the whole workbook.
  Write every text cell through it. A finding lists `Options::cited` related
  objects and counts the rest. Rows are never dropped: too many for a sheet
  refuse the export (`ExportError::Write`).
- Run `cargo test -p axioval-xlsx`; `tests/xlsx.rs` reads the cells back
  from the archive's XML.
