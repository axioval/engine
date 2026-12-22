# ICDD containers

An information container (ICDD, ISO 21597-1) is one file that holds
documents of any kind and the links between elements in them. A check
written as one travels whole: the result, the models as checked, the rule
packages and the BCF issues, each finding linked to its IFC objects, its
topic and its rule. `axioval-icdd` (`crates/sources/assembly/icdd`) writes
and reads containers of part 1 of the standard.

```bash
axioval check --model building.ifc ... --icdd check.icdd   # write one
axioval report check.icdd                                  # read the result in it
axioval icdd read check.icdd --result result.json          # list it, take the result out
axioval export --profile icdd ... --out rules.icdd         # the rule packages alone
```

See [the command line](./cli.md#icdd-containers) for the options.

## What a container holds

| Entry | Content |
|---|---|
| `index.rdf` | The container's description and every document and linkset, in the terms of the Container ontology |
| `Payload documents/axioval-result.json` | The JSON result, byte for byte as `--report` writes it |
| `Payload documents/issues.bcf` | The BCF archive, as `--bcf` writes it |
| `Payload documents/models/…` | Every model as checked, named by its source; an ifcZIP archive's model unpacked; `models/base` and `models/revised` for `compare` |
| `Payload documents/rules/<id>.ruleset.json`, `….definitions.json` | The rule packages as checked: normalized JSON with the table files they name loaded |
| `Payload documents/requirements/…` | The IDS document of `check --ids` |
| `Payload documents/report.html`, `report.xlsx` | The `--html` and `--xlsx` documents, when asked for |
| `Payload triples/finding-….rdf` | The links |
| `Ontology resources/` | Copies of the standard's ontologies, when supplied |

Files supplied with `--relations`, `--catalogue`, `--zones` and
`--terrain` are not in the container; the result names each with its
SHA-256.

Every document states its name, file type and media type and, as a
`ct:SecuredDocument`, its SHA-256. A media type is a registered one where
there is one; IFC is `application/x-extension-ifc`, as in the standard's own
example containers.

## Links

Every link starts at a finding in the result, named by its
[identity](./decisions.md#finding-identity) (field `id`), and what it leads
to depends on the linkset:

| Linkset | Leads to |
|---|---|
| `finding-scope.rdf` | the object the finding is about, by its `GlobalId`; the model, for a finding about a whole model; every model, for one about the project |
| `finding-related.rdf` | each related object, by its `GlobalId` |
| `finding-evidence.rdf` | each object an evidence locator names, by its `GlobalId`, or the model the evidence was read from where it names none |
| `finding-topic.rdf` | the finding's BCF topic, by its `Guid` |
| `finding-rule.rdf` | the rule in its rule package, by its `id` |

A `GlobalId` is a string based identifier (`ls:StringBasedIdentifier`) with
the field `GlobalId`. The standard's part 1 has one kind of link, so the
relation is told by the linkset, not by a term of our own. A set with no
link is left out, and one past 20 000 link elements goes on in
`finding-scope-2.rdf` and so on.

An object without a valid unique `GlobalId` cannot be named in a model: its
finding is linked to the model alone, and `check` counts such objects on
stderr. Evidence locators are text, and an object is read from one only in
the two forms locators name objects in, a whole object id or an IFC
statement's instance numbers; nothing is guessed from the rest, and an
instance that is no object, such as a property set, leaves the link at the
model. Outcomes
that were not evaluated have no identity in the result and are not linked;
they are in the result and, as topics, in the BCF archive.

## Terms and ontologies

Index and linksets use the terms the standard's `Container.rdf` and
`Linkset.rdf` define and no others: no class, property or namespace of ours
is in a container. The nodes are named under a `urn:uuid:` derived from the
content.

The ontology files are published at
<https://standards.iso.org/iso/21597/-1/ed-1/en/> under ISO's customer
licence, which reserves all rights and permits their use for the purposes of
the standard. That does not cover passing them on under this repository's
licence, so they are not shipped. A container names both by `owl:imports`,
which any reader can resolve. The standard's example containers hold
copies; to do the same, download both files and pass their directory with
`--icdd-ontologies`. Each is checked to declare the ontology it should and
copied unchanged.

## Reading

`Container::read` gives the same `Container` that was written, so
`write(read(x))` gives `x` byte for byte for a container written here.

A container may come from anyone, so:

- **Bounded.** `Limits` hold the number of entries, the unpacked bytes of
  each and of all, the bytes of each RDF file and the number of statements.
  No entry unpacks to more than it declares. Writing keeps the same limits,
  so nothing is written that would be refused when read.
- **No path tricks.** A name that is absolute, holds `..`, a backslash or a
  control character, two names alike but for case, an entry whose local
  header disagrees with the directory, and hidden or overlapping entries
  refuse the container. Reading writes no file from it.
- **Contradictions refuse it.** A checksum that does not match, a linkset
  that is missing, a link to a document the index does not list, two
  different names for one document.
- **Everything else is listed.** `Container::foreign` names every statement,
  entry, imported ontology and checksum that was not understood or not
  verified; a container with any is not written again, because they would be
  lost. `axioval icdd read` prints the list and exits 4.
- **Nothing in it runs.** Queries are read as text, ontologies are not
  interpreted, addresses are not fetched, and an XML entity that could
  multiply is refused.

A checksum says that a document is the one the index describes. It is no
signature: whoever can change a document can change the index too.

## In a program

```rust,ignore
let export = axioval_icdd::export(&report, session.project(), contents)?;
std::fs::write("check.icdd", export.container.to_bytes()?)?;

let container = axioval_icdd::Container::read(&std::fs::read("check.icdd")?)?;
let result = container.document(axioval_icdd::RESULT_FILE);
```

`Contents` takes the result as the host saves it, the models by source, the
BCF archive, the rule packages, the publisher (the standard requires one)
and the date; nothing reads the clock. `ContainerReader` reads a container
as a `ProjectAssembly`: its documents with media type and digest, and which
are linked. `IcddProfile` is the [`icdd` export profile](./export.md).

## Conformance

What was checked, and what was not:

- Containers written by `check` and `export` were opened with an
  independent open-source ICDD library (IIB.ICDD 0.9.10), which found every
  document, link and `GlobalId`, and passed every check of its validator.
- They keep every cardinality the Container and Linkset ontologies state,
  and use only their terms.
- Against the SHACL shapes of the standard's Annex D, two kinds of result
  remain, because those shapes contradict the ontology they belong to: they
  require a property `ct:publisher` the ontology does not define (it is
  `ct:publishedBy`; the standard's own examples fail the same way), and
  they admit no name, file type or format on a document with a checksum,
  though the ontology requires a name of every document.
- The standard's four example containers and twelve published by the
  library's authors are read, the terms of part 2 in the latter listed as
  not understood.
- The text of the standard was not at hand; its published ontologies,
  shapes and examples were. Part 2 (extended linksets) is not supported.
