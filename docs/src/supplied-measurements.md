# Measurements you supply

The engine measures what the [catalogue](./catalogue.md) lists. What it lacks,
another program can measure: how long the sun reaches a window, how loud a room is,
what a simulation says. A definition package declares such a measurement, you supply
its results as a file, and rules read them like any measured value.
[ADR 0009](./adr-0009.md) says why it is done this way.

The engine starts no program and vouches for none. It reads the file, records which
one, and never calls a supplied value exact.

## Declare it

A definition package says what is measured, never how:

```json
"measurements": {
  "axioval:example.sunlight-hours": {
    "id": "axioval:example.sunlight-hours",
    "name": {"default": "Hours of sunlight on 17 January"},
    "dimension": "time",
    "definedFor": {"kind": "entityType", "objectType": "axioval:example.window"},
    "arguments": {"day": {"type": "string", "value": "01-17"}}
  }
}
```

- `dimension` is `length`, `area`, `volume`, `plane_angle`, `time`, `level` or a unit
  such as `W/(m2.K)`. Without it the values are plain numbers.
- `definedFor` selects the objects the measurement is defined for. It may not read a
  rule's outcome, a derived value or a supplied measurement.
- `arguments` are what it is computed with. Results computed with others are not
  read, so two days are two measurements.

It needs package format 0.3.0, and so does a ruleset reading it.

## Read it

The reserved property set `axioval:supplied` holds the measurements by their id:

```json
{"kind": "compare", "operator": "greaterThanOrEquals",
 "left": {"kind": "property", "propertySet": "axioval:supplied",
          "property": "axioval:example.sunlight-hours"},
 "right": {"kind": "literal", "value": {"type": "quantity", "value": 1.5, "unit": "h"}}}
```

Selectors, derived values, tables and aggregates read it as any property. A rule
comparing it with a value of another dimension does not compile.

## Supply the results

```json
{
  "format": "axioval.measurements", "formatVersion": "0.1.0",
  "measurement": "axioval:example.sunlight-hours",
  "arguments": {"day": {"type": "string", "value": "01-17"}},
  "computedBy": {"name": "sunlight.py", "version": "1.0.0", "sha256": "45d481b0…"},
  "date": "2026-12-29",
  "models": ["sha256:18d67581…"],
  "unit": "h",
  "results": {
    "2sT9YdqDn0sPwvPN2dGk15": {"lower": 5.3333, "upper": 5.5},
    "2sT9YdqDn0sPwvPN2dGk23": {"value": 0.0},
    "2sT9YdqDn0sPwvPN2dGk25": {"notMeasured": "the window fills no opening of a wall"}
  }
}
```

```sh
axioval check --model model.ifc --definitions definitions.json \
  --ruleset ruleset.json --measurements sunlight.json
```

Each result is a value, an interval sure to hold it, or the reason there is none. An
object is named by its GlobalId, or by its identity in the model where it has none.
`models` names the revisions the results were computed on: `sha256:` and the digest of
the model file, or what `--model-revision` states for it. Repeat `--measurements` for
several measurements, or for one file per model.

## When a rule stays open

| What happened | What the check does |
|---|---|
| no file, or none with a result for the object | the object is not evaluated; without any file `integrity` warns `measurement-not-supplied` |
| the program could not measure the object | not evaluated, with the program's reason |
| computed on another revision, or with other arguments | not evaluated, and the warning `measurement-not-read` |
| the measurement is not defined for the object | not evaluated |
| the limit lies inside the interval | not evaluated |
| an unknown field, an object stated twice, a unit of another dimension, a measurement no package declares, more than 50 MB or a million objects | the check stops before it reads a model |

## In the report

The evidence of a supplied value names the measurement, the program and the file by
its SHA-256, and is never exact. The result's `measurement_files` records each file
with its program, the program's digest as the file states it, the date and the
models; the HTML report lists it with the inputs. The authoring catalogue lists the
declaration under its package with `"origin": "supplied"`.

## A whole example

[`docs/examples/supplied-measurements`](https://github.com/axioval/engine/tree/main/docs/examples/supplied-measurements)
holds a model of four windows, a small Python program computing their hours of
sunlight, and a rule that passes, fails and stays open on what it found.

## What it does not do yet

- A measurement belongs to an object. A storey is one, the whole project is not.
- A result is one number. Lists of members, such as every window of a room, are read
  from the objects through relationships.
- A [catalogue of results](./expressions.md#results-of-external-calculations) still
  works, for several values per object or for texts.
