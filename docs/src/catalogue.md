# Authoring catalogue

A rule editor, such as a block editor, is generated from what the engine
supports, never written by hand. The authoring catalogue is that
description: one versioned JSON document listing everything a rule may be
built from, every entry labelled and explained in English and German.

```sh
axioval catalogue > catalogue.json
axioval catalogue --definitions definitions.json --output catalogue.json
```

The library function is `axioval::catalogue(&packages)`, or
`axioval_rules::catalogue::catalogue(&registry, &packages)` for a host
registry. The engine part is `axioval_engine::catalogue::catalogue`, which
takes the host's texts for every capability it registered.

## Contents

| Field | What it lists |
| --- | --- |
| `schemaVersion` | The version of this JSON form (see below). |
| `languages` | `["en", "de"]`: every `label` and `help` states both, in this order. |
| `valueTypes` | The value types expression fields take and nodes yield. |
| `units` | The base units, every unit symbol a written unit may use (scale, exponents, aliases, and since 1.9.0 the `offset` added after scaling, which only `°C` has: such a symbol is a value's whole unit, never part of one; `level` marks `dB`, a dimension of its own whose exponents are all zero, whole too, and never compared with a plain number), and the dimensions measured values are answered in. |
| `capabilities` | Every registered capability by id: whether it grades deviations or takes authored parameters, and each parameter's package kind, requirement, whether it may be per object, the type an expression parameter must have, and a table's columns. A capability built as a [template](./templates.md) also carries `template`: its declaration checks, services, message texts and forms, and `requirements`, each form as one expression with its block tree, for an editor to expand. |
| `measuredValues` | The registry of measured values: parameters, dimension and unit, services, exactness, whose value each is (`subject`: `source` or `project`, each object's where left out; since 1.2.0), the one-of group (`oneOf`, below; since 1.9.0), the parameters taken only with another (`needs`, below; since 1.10.0), the objects it is defined for (`definedFor`, below; since 1.10.0), what leaves them not evaluated, and whether this host measures them (`available`). Each parameter has a `label` beside its `help`, and `optionLabels` for the options of a choice, each `option` with its `label` (since 1.13.0). |
| `measuredMembers` | The measured member lists with their fields, and `oneOf` and `definedFor` as a measured value's; the key its members keep (`lastingKey`, below; since 1.12.0). |
| `objectKinds` | Every word a `definedFor` names, with the kind each is `within` (since 1.10.0). |
| `expressionCategories`, `expressionKinds` | Every expression node kind: its `kind` tag, category, fields (each an expression of the value types it accepts, a list of them, a name and what it names, a choice, a flag, a selector, a path or a literal), and how its result type follows (`resultRule`). A choice has `optionLabels` as a parameter's (since 1.13.0). `floor` and `ceil` take an optional `step`, and `interpolate` and `lookup2` are listed, since 1.3.0; `catalogue`, with the names it refers to `catalogue` and `catalogueColumn`, since 1.5.0; `zone`, referring to `zone`, `zoneKind` and `zoneValue`, and the `catalogue` field `at`, since 1.6.0. |
| `expressionComparisons` | The operators of `compare`, with the value types each compares. |
| `aggregateFunctions`, `aggregateSources` | What an aggregate computes and what it ranges over. |
| `slopeForms` | How `convertSlope` states a slope. |
| `selectorKinds`, `selectorComparisons` | Every selector kind a package writes, with its fields, and the operators of `property` and `source` selectors. |
| `relationships` | Path step directions, the source-neutral stated relationships, the derived relationships with their parameters and defaults, the relation a ruleset declares, and the flow through distribution networks (`flow`, since 1.4.0). |
| `concepts` | For each `--definitions` package: its object types, property sets, properties, rule definitions and, since 1.13.0, the `measurements` it declares for whoever checks to supply, each with `"origin": "supplied"` ([Measurements you supply](./supplied-measurements.md)). Since 1.14.0 the `roles` it declares, for the selector `role` ([Roles and mappings](./roles.md)); an editor offers them before the object types of a format. A definition's parameter its instances may not state carries `"fixed": true` (since 1.7.0, [Fixed parameters](./capabilities.md#fixed-parameters)); an editor shows it read-only. Each definition carries `available` (since 1.8.0): `true` when a rule of it binds to this engine, `false` when its capability is not registered here (`"unavailable": {"reason": "unknownCapability", ...}`, a package written for another engine or version) or its parameters are not the capability's signature (`signatureMismatch`), with `message` the refusal `compile` gives. The definition is listed either way; an editor disables an unavailable one instead of offering a template that cannot compile. |

### One-of groups

Some measured values need one of several parameters, none of which is
required by itself. `oneOf` on the value lists the alternatives, each the
parameters stated together:

```json
{"name": "thickness", "oneOf": [["direction"], ["face"]]}
{"name": "effective_capacity", "oneOf": [["capacity_property", "capacity_multiplier"],
                                         ["capacity_property", "capacity_multiplier_property"]]}
```

Of all the parameters the alternatives name, a request states exactly
those of one alternative: `thickness` with `direction` and `face` is
refused as `thickness` with neither. Where parameters may stand together,
their combination is an alternative of its own (`shelf_length` takes
`doors`, `openings` or both). Any other parameter is independent of the
group. A search placing a `shape` needs the alternative of that shape.
`axioval validate` refuses a rule whose request is incomplete, naming what
is missing, by the same table.

A parameter that says nothing without another is listed in `needs` (since
1.10.0), and a request stating it alone is refused the same way:

```json
{"name": "mean_terrain_height", "needs": [{"parameter": "outline_path", "needs": "outline"}]}
{"name": "setback_depth", "needs": [{"parameter": "roof", "needs": "roof_share"},
                                    {"parameter": "roof_share", "needs": "roof"}]}
```

What only one option of another parameter takes (`direction` with
`face=facing`) is in the parameters' help.

The lists a built-in capability reads with its whole declaration
(`distance_items`, `parking_bay`, the `…_verdicts`) have no group: their
modes and rows decide what they need, and the capability checks that.

### Objects a value is defined for

`definedFor` on every measured value and member list lists the objects it is
defined for (since 1.10.0): `any`, any object; `body`, any object with a
body; or the kinds of object, each an entry of `objectKinds`:

```json
{"name": "clear_height", "definedFor": ["space"]}
{"name": "swing_area", "definedFor": ["door", "window"]}
{"name": "level_index", "definedFor": ["spatial"],
                        "definedForWith": {"parameter": "path", "definedFor": ["any"]}}
{"kind": "door", "within": "physical", "label": "Doors", "help": "A door or gate."}
```

A kind `within` another is one of it, so a value defined for `physical` is
defined for doors. `definedForWith` names the parameter that widens the
domain where the request states it. An editor offers a value only where the
rule's selection can hold such an object; a rule reading it on another
leaves that object
[not evaluated](./derived.md#objects-a-value-is-defined-for), by the same
table. A value of a source or the project is defined for `any`.

### Keys that last

`lastingKey` on every member list says whether its members have a key they keep
when the model is delivered again (since 1.12.0): the `field` that states it,
the parameter a request states to have it (`with`, left out where it needs
none) and what it is derived from, or `null` for a list whose members have none
and are told apart only by their place in the list:

```json
{"name": "guard_edges", "lastingKey": {"field": "key", "with": "corner", "derivedFrom": "…"}}
{"name": "landings", "lastingKey": null}
```

A decision about one member may be kept by such a key and the object's stable
identifier, never by the member's number
([Where a member lies](./derived.md#where-a-member-lies)).

Every list is in a stable order: capabilities by id, measured values and
member lists as their registries order them, node kinds and selector kinds
in the order of the contract, packages as given. Two runs over the same
inputs write the same bytes.

## Languages

Every built-in text is stated in English and German, and the gate refuses
a catalogue missing either. `--locale de` (or
`axioval_engine::catalogue::localized`) writes the catalogue in one
language: each list of texts becomes the text in that language, and each
package text its translation, else its default. A built-in text missing
in the locale falls back to English, deterministically, and is listed on
stderr by its JSON pointer; for the built-ins there is none. A locale
other than `en` and `de` is refused.

## Versioning

`schemaVersion` is `major.minor.patch`. A reader accepts any catalogue of
its own major version: a minor version only adds entries or optional
fields, a patch only changes texts. Removing or renaming an entry or a
field raises the major version.

## What the gate holds

The catalogue is built only when every registered capability, each of its
parameters, every measured value and member list, and each of their
parameters and fields carries texts in English and German; otherwise
`catalogue` refuses with the first one missing, so a capability is never
offered to an editor undescribed. The contract's tables fail a test when a
kind of the contract (an expression node, a selector, an operator, an
aggregate function or source, a slope form) is missing from them.

The golden copy `crates/engine/rules/tests/golden/catalogue.json` makes
every change to the catalogue visible in review; regenerate it with
`AXIOVAL_BLESS=1 cargo test -p axioval-rules --test catalogue`.
Capability texts live in `crates/engine/rules/src/catalogue_texts.rs`.
