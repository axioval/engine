# Rule drafts

An editor checks a rule while it is being built, without a model: the
draft is compiled within its ruleset context exactly as `check` compiles
it, and every refusal comes back as a diagnostic the editor can place.
The library entry points are `axioval_engine::draft::validate_rule` and
`validate_expression`; the command line is `axioval validate --rule`,
`--expression` and `--serve` ([Command line](cli.md#axioval-validate)).

## Diagnostics

| Field | What it holds |
| --- | --- |
| `code` | The refusal's kind: `syntax` or `shape` for a draft that does not parse, `unknownRule` for an expression placed in no rule, else the engine's (`invalidExpression`, `unknownDefinition`, `unknownParameter`, `missingParameter`, `fixedParameter`, `invalidParameterType`, `invalidMeasured`, `invalidRuleId`, …). |
| `message` | The engine's message, as `validate` and `check` print it. |
| `rule`, `parameter` | The rule and parameter it is about. |
| `path` | The engine's path into an expression: `requirement.and[1].compare.right`. |
| `pointer` | A JSON pointer into the draft (for an expression draft, into the expression): `/parameters/requirement/value/operands/1/right`. |
| `line`, `column` | Where a draft that does not parse goes wrong. |
| `suggestion` | A fix: the nearest known definition, parameter, concept, measured value or rule for an unknown one (`did you mean `t.Cover`?`), or the parameter a rule must add, or remove when its definition fixes it. |

`DraftValidation::word` puts `message` and `suggestion` into German, from the message
catalogues and what a `Recording` held around the validation noted; `axioval validate`
does so with `--locale de`. A name that is suggested stays as it is, and so does what
the JSON reader says of a draft that does not parse, quoted within the message. A
host tells refusals apart by their `code`.

`DraftValidation::warn_of` adds `warnings`, diagnostics of a valid draft that name a
word of a format: `sourceRelationship`, with the neutral kind as `suggestion`, and
`sourceClass` ([what they mean](cli.md#rulesets-that-name-a-formats-words)).

The compiler stops at the first refusal, so a draft has at most one
diagnostic; fixing it shows the next. A refusal elsewhere in the context
is reported too, with its rule and without a pointer.

Expression paths become pointers through the catalogue's field tables
([Authoring catalogue](catalogue.md)): node kinds alternate with their
fields, and an indexed kind (`and[1]`) names an item of its list of
operands.

## Dry runs

With a model, a valid draft is run as `check` runs it, and the
`ExpressionTraces` service makes the `expression` capability record how
it judged every object it selected, passes included: the verdict and every
subexpression it evaluated, with its value, in order.

The built-in checks record what they compared in another service,
`ObjectComparisons`: for each object they judged, passes included, the verdict
and the comparison a finding would state, a value with its limits. So a host
can show how the measured values lie around a limit. Where a check judges
several places of an object, such as the treads of a stair, each has an entry
of its own. `measuredWith` names the parameters of the rule that are part of
what was measured. With another value of one of them the object has to be
measured again: a circle of 1.50 m that fits says nothing of 1.60 m, so such an
entry has no number, and one that does not fit states the largest that does. A
limit that is not named there, such as the least share of window area, is only
compared with the value.

An entry says what one comparison came to. An exception the rule grants beside it
can still leave the object without a finding. `consistent-value` records nothing:
it holds its objects to one another and not to a limit.

A run without these services records nothing and is unchanged.

## Editors

`--serve` keeps the context loaded and answers one JSON request per line,
so an editor can validate on every edit:

```json
{"rule": {"id": "cover", "definitionId": "…", "name": {"default": "Cover"}, "parameters": {…}}}
{"expression": {"kind": "compare", …}, "into": "cover", "parameter": "requirement", "locale": "de"}
```

A request's `locale` goes before the one `--locale` states.

Each answer is one line: `{"valid", "rule", "diagnostics"}`, or
`{"valid": false, "error"}` for a request that is not JSON or names
neither a rule nor an expression.
