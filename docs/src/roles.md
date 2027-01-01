# Roles and mappings

A rule says *load-bearing wall*. How a model states one is somebody else's word:
an IFC class and a property, a classification code, a category of an authoring
tool. [ADR 0010](./adr-0010.md) keeps the two apart.

| | Says | Supplied with |
| --- | --- | --- |
| **Role** | what a rule means by an object | the vocabulary a ruleset uses |
| **Mapping** | how models of a type system state it | the models |

A rule on roles checks a model of any format there is a mapping for, and is
unchanged when another is added.

## Declaring roles

A definition package declares them, beside the properties rules read of their
objects. Neither names a format:

```json
"roles": {
  "ex:wall": {"id": "ex:wall", "name": {"default": "Wall"}, "objectKind": "physical"},
  "ex:bearing-wall": {"id": "ex:bearing-wall", "name": {"default": "Load-bearing wall"},
                      "kindOf": ["ex:wall"]}
},
"properties": {
  "ex:rating": {"id": "ex:rating", "name": {"default": "Fire rating"}, "valueKind": "string"}
}
```

- **`kindOf`**: every load-bearing wall is a wall. An object of a narrower role has
  the broader ones too.
- **A property without external names** is read as a mapping states it. One with
  names binds as [ever](./concept-binding.md), and no mapping may state it.
- **`objectKind`** tells [measured values](./derived.md) what the object is where the
  source leaves that open, as it does for a proxy: a gate modelled as one is asked
  as a door and never as a stair. Over what the source says it has no say.

A rule selects by the role wherever a selector stands, a parameter and `@name` in a
measured value included:

```json
{"kind": "role", "role": "ex:bearing-wall"}
```

## A neutral kind

Some rules mean every physical element: whatever stands in the way, or may clash with a
duct. The selector `objectKind` picks the objects of a kind every format has, finer
kinds included:

```json
{"kind": "objectKind", "objectKind": "physical"}
```

The kinds are those [measured values are defined for](./catalogue.md). The source tells
the kind of an object by its class. Where the class leaves it open, as a proxy's does, a
role with an `objectKind` tells. An object whose kind neither tells is not evaluated.
A mapping may use the selector too, but reads there what the source tells alone. What a
kind holds is the format's word: a building is a space that others lie in for IFC and a
body for a city model.

A role would not do for this. If every element had one, `axioval roles` could no longer
show which objects a mapping has missed.

## Stating them for a format

A mapping is a definition package of its own, with its own concepts:

```json
"mappings": [{
  "typeSystems": ["https://identifier.buildingsmart.org/uri/buildingsmart/ifc/4"],
  "roles": {
    "ex:wall": {"selector": {"kind": "entityType", "objectType": "map:wall"}},
    "ex:bearing-wall": {"selector": {"kind": "certain", "operand": {"kind": "allOf",
      "operands": [{"kind": "role", "role": "ex:wall"},
                   {"kind": "property", "property": "map:load-bearing",
                    "propertySet": "map:wall-common", "operator": "equals",
                    "value": {"type": "boolean", "value": true}}]}}}
  },
  "properties": {
    "ex:rating": {"expression": {"kind": "property", "property": "map:fire-rating",
                                 "propertySet": "map:wall-common"}}
  }
}]
```

- **A selector** may read anything of the model: classes, properties,
  classifications, relationships, names by a pattern, measured values. It reads no
  rule's outcome and nothing a ruleset derives. It selects objects of the project,
  never [resource objects](./adapters.md).
- **`certain`** leaves a wall open that does not say whether it bears load. Without
  it, silence would mean no, and the rule would pass over the wall.
- **A role in a selector** is read with its narrower ones. A role that is broader
  than the one being stated is read as the mappings state it themselves, so that a
  load-bearing wall can be told among the walls.
- **An expression** may read a property of another name, set or unit, or translate it
  by an `if` or a comparison. Its type has to be the property's. `null` is absent.

## Supplying them

```bash
axioval check --model house.ifc --definitions vocabulary.json --ruleset rules.json \
  --mapping ifc.json --mapping office.json --mapping project.json
```

Mappings apply in this order. The last that states a role for a source's type system
decides for its objects. One that states `"adds": true` adds its objects to those of
the mappings before it instead.

A project may say what a single object is, by the id it has outside its file:

```json
"objects": {"2O2Fr$t4X7Zf8NOew3FLOH": {"has": ["ex:bearing-wall"], "hasNot": ["ex:door"]}}
```

That goes before what selectors tell, and `hasNot` holds until a later mapping states
the role again. It ties the package to the models of one project, so it does not
belong into a mapping for others.

A package is refused before any model is read when it has no mappings, is supplied
twice, names a concept it does not declare, gives a concept other names than a
package before it, or recognises roles by one another. A ruleset cannot use a
mapping: it would decide how a model is written.

Hosts supply them with `ExecutionPlan::supply_mapping`. The tests a package carries
name theirs in `mappings`, which is also how a ruleset recommends some.

## What a check does with them

- A role that no mapping states for a source leaves each rule naming it not
  evaluated there, once, with the reason `unbound_concept`.
- An object whose role cannot be told is not evaluated by the rule.
- A mapping may take silence as no, as most models mark only what has a mark: no
  `certain`. Where a rule on such a role then selects nothing in a source, and some
  object only because the source does not say, the rule is not evaluated there, once,
  with how many objects and what is not said. A model that marks no compartment
  boundary at all does not pass a rule on them. One that says no of every wall does.
  A rule whose applicability names no role is not asked.
- Each object's roles are derived once, before any rule runs, for the roles the rules
  name and those these are told from.
- The evidence of a selected object names the role and the mapping
  (`axioval:role;id=…;mapping=package@version`), that of a property its mapping and
  where the source states it.
- The result lists the mappings by version and digest (`mappings`) and, for each role
  and source, whether it is stated, how many objects have it and how many cannot be
  told (`roles`). `silent` counts those that do not have it only because the source
  does not say, `not_stated` names what of the first. HTML and XLSX reports show all.

## Seeing what a mapping recognises

A rule on a role nothing has finds nothing, and that looks like a pass. So look
first; no ruleset is needed:

```bash
axioval roles --model house.ifc --definitions vocabulary.json --mapping ifc.json
```

It prints for each model and role how many objects have it, how many cannot be told
and why, how many are taken not to have it since the model does not say, objects the model says are of another kind, and the physical objects without
any role by what the model calls them, which is where the next entry of a mapping is
to be found. `--json` prints it as data, `--geometry` measures bodies for mappings
that ask about them. `--objects` adds the objects behind the counts: each that has a
role with the mapping that says so, each that cannot be told with the reason, and all
without a role.

Hosts build the plan with `recognition_plan` and read `Report::roles` and
`Report::without_role`. `Runtime::recognise_session` gives them the objects
(`Recognised`), of that plan or of the one a check runs, for every role the packages
declare, whether or not a rule names it. No rule runs for it, and the lists are not
part of the report: they are as long as the model.
