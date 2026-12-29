# Terms: primitives, composites, rules

A rule is built in steps, much as matter is: particles make atoms, and atoms
make molecules.

| Term | Also called | What it is | In the picture |
| --- | --- | --- | --- |
| **Primitive** | building block | The smallest part a rule is composed of: it reads, measures, picks or combines, and judges nothing by itself. `slope`, `steps`, `lookup` | particle |
| **Composite** | capability | A reusable check with typed parameters, built into the engine or published in a package. `axioval:capability.accessible-route` | atom |
| **Rule template** | rule definition | A composite with its parameters named and explained, some with defaults or [fixed](./capabilities.md#fixed-parameters), the values left open | a formula |
| **Rule** | rule instance | A template with its values, the objects it applies to and a severity | molecule |
| **Ruleset** | rulebook | Rules that belong together, published as a package | material |

*Primitive* and *building block* mean the same in this book, and so do
*composite* and *capability*. Identifiers keep their names: a package writes
`"capability": "axioval:capability.distance"`, and the catalogue lists
composites under `capabilities`.

## Primitives

The [authoring catalogue](./catalogue.md) lists every primitive:

- [measured values](./derived.md), one answer for an object, a source or the
  project, and measured member lists, whose items have fields;
- [expression kinds](./expressions.md), with their comparisons and aggregates;
- selector kinds, with their comparisons;
- relationships a path can follow.

New measurements are built into the engine. A package names primitives and
never brings its own.

## Composites

Most composites are primitives put together as data, a
[capability template](./templates.md). That is the inside of a composite, not a
rule template. A few run as code of their own, such as `model-comparison`.

One composite is open: `expression` takes any composition of primitives as its
`requirement`. A rule template that fixes that requirement is a composite too. It
needs no new engine: a package such as the
[library](https://github.com/axioval/library) publishes it.

## From composites to a rule

A rule rests on one or more composites:

- Its template names exactly one, in `capability`.
- An `expression` rule combines the results of others: it reads
  [other rules' outcomes](./expressions.md#other-rules-outcomes) of the same
  ruleset, each with a composite of its own.
- A [gate](./gates.md) runs a rule only where another one passed or failed.

A template that names several composites directly is not part of the format.
