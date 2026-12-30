#!/usr/bin/env python3
"""Hold the engine to the package contract of the Model Checking Specification.

MCS (axioval/mcs) owns the package format: one JSON Schema of the normalized
documents and the registries of checks and measured values, in its `contract/`,
and the conformance cases an engine must decide as stated, in `conformance/`.
`fixtures/mcs/` is a copy of both, pinned to one MCS commit. The engine's own
statement of the same things is generated from its types: the JSON Schemas in
`docs/src/schema/` and the golden authoring catalogue.

    python3 scripts/mcs_contract.py check
        Compare the two, and check that the compact contract the engine
        embeds is the pinned one. The gate runs this.

    python3 scripts/mcs_contract.py propose ../mcs
        Write what the engine has and the contract lacks into the `contract/`
        of an MCS checkout, marked with its version, for MCS to review,
        describe, add conformance cases for and commit. What MCS adds to the
        engine's statement (descriptions, patterns, defaults) is kept, and
        what the engine no longer has is only named.

    python3 scripts/mcs_contract.py pin ../mcs
        Copy the contract and the cases of an MCS checkout's committed HEAD
        here, and write the compact contract.
"""

from __future__ import annotations

import json
import subprocess
import sys
from pathlib import Path
from typing import Any

ROOT = Path(__file__).resolve().parents[1]
PINNED = ROOT / "fixtures/mcs"
COMPACT = ROOT / "crates/engine/core/src/format/contract.json"
SCHEMAS = ROOT / "docs/src/schema"
CATALOGUE = ROOT / "crates/engine/rules/tests/golden/catalogue.json"
#: The documents, by the generated schema that states each.
DOCUMENTS = {
    "RuleSetPackage": "ruleset.schema.json",
    "DefinitionPackage": "definitions.schema.json",
    "PackageTest": "test.schema.json",
}
SCHEMA, CHECKS, MEASURED = "mcs.schema.json", "checks.json", "measured.json"
RELATIONSHIPS = "relationships.json"
#: Annotations that say nothing about which documents are valid.
WORDS = {"description", "title", "$comment", "$id", "$schema", "x-since", "x-optional-since", "x-references-since", "format"}
#: Constraints on a value of a type, which the engine's types do not state.
LIMITS = {
    "pattern", "minItems", "minLength", "minProperties", "minimum", "exclusiveMinimum",
    "uniqueItems", "propertyNames", "x-keyed-by", "x-unique-by", "default",
}


def read(path: Path) -> Any:
    return json.loads(path.read_text(encoding="utf-8"))


# The engine's statement -----------------------------------------------------


def generated_types() -> dict[str, Any]:
    """The types the engine's JSON Schemas state, the two documents included."""
    types: dict[str, Any] = {}
    for document, file in DOCUMENTS.items():
        schema = read(SCHEMAS / file)
        types.update(schema["$defs"])
        types[document] = {
            key: schema[key]
            for key in ("type", "properties", "required", "additionalProperties", "description")
        }
    return types


def _texts(entry: dict[str, Any]) -> dict[str, Any]:
    return {
        key: {text["language"]: text["text"] for text in entry[key]}
        for key in ("label", "help")
        if key in entry
    }


def _parameter(parameter: dict[str, Any]) -> dict[str, Any]:
    stated = {
        "name": parameter.get("name") or parameter["key"],
        "kind": parameter["kind"],
        "required": parameter["required"],
    }
    if "unit" in parameter:
        stated["unit"] = parameter["unit"]
    stated.update({key: True for key in ("perObject", "expressionText") if parameter.get(key)})
    for key in ("expressionType", "default", "references", "columns"):
        if key in parameter:
            stated[key] = parameter[key]
    return stated | _texts(parameter)


def generated_registries() -> dict[str, dict[str, list[dict[str, Any]]]]:
    """The engine's checks and measured values, as MCS states them."""
    catalogue = read(CATALOGUE)
    checks = []
    for capability in catalogue["capabilities"]:
        entry = {"id": capability["id"], **_texts(capability)}
        entry.update(
            {key: True for key in ("gradesDeviation", "takesAuthoredParameters") if capability[key]}
        )
        entry["parameters"] = [_parameter(p) for p in capability["parameters"]]
        checks.append(entry)

    def measured(section: str) -> list[dict[str, Any]]:
        entries = []
        for value in catalogue[section]:
            entry = {"name": value["name"], **_texts(value)}
            entry.update(
                {key: value[key] for key in ("subject", "unit", "dimension", "oneOf") if key in value}
            )
            if "fields" in value:
                entry["fields"] = [{**field, **_texts(field)} for field in value["fields"]]
            entry["parameters"] = [_parameter(p) for p in value["parameters"]]
            entries.append(entry)
        return entries

    def relationship(entry: dict[str, Any]) -> dict[str, Any]:
        stated = {"id": entry["id"], **_texts(entry)}
        if entry.get("parameters"):
            stated["parameters"] = [
                {
                    "name": parameter["key"],
                    "default": parameter["default"],
                    **({"positive": True} if parameter["positive"] else {}),
                    **_texts(parameter),
                }
                for parameter in entry["parameters"]
            ]
        return stated

    stated = catalogue["relationships"]
    return {
        CHECKS: {"checks": checks},
        MEASURED: {
            "values": measured("measuredValues"),
            "members": measured("measuredMembers"),
        },
        RELATIONSHIPS: {
            "kinds": [relationship(entry) for entry in stated["stated"]],
            "derived": [relationship(entry) for entry in [*stated["derived"], stated["flow"]]],
        },
    }


# Comparing ------------------------------------------------------------------


def branches(schema: dict[str, Any]) -> list[dict[str, Any]] | None:
    """The alternatives of a union, an enumeration one for each of its values."""
    if "enum" in schema:
        return [{"const": value} for value in schema["enum"]]
    found = schema.get("oneOf", schema.get("anyOf"))
    if found is None:
        return None
    return [inner for branch in found for inner in ([branch] if "enum" not in branch else branches(branch))]


def tag(branch: dict[str, Any]) -> str | None:
    """What tells a branch of a union: its constant, or that of its tag."""
    if "const" in branch:
        return branch["const"]
    for name in ("kind", "type"):
        constant = branch.get("properties", {}).get(name, {}).get("const")
        if constant is not None:
            return constant
    return None


def structure(schema: Any, types: dict[str, Any]) -> Any:
    """What a schema says about shape alone.

    Descriptions and limits are dropped, a type that only limits a string
    counts as a string, and alternatives are keyed by what tells them apart.
    """
    if schema is True or type(schema) is not dict:
        return schema
    if "$ref" in schema:
        name = schema["$ref"].rsplit("/", 1)[1]
        target = types[name]
        if target.get("type") == "string" and branches(target) is None:
            return {"type": ["string"]}
        return {"$ref": name}
    found = branches(schema)
    if found is not None:
        tags = [tag(branch) for branch in found]
        if None not in tags:
            return {"one of": {t: structure(b, types) for t, b in zip(tags, found, strict=True)}}
        shapes = [structure(branch, types) for branch in found]
        plain = sorted({t for shape in shapes for t in shape.get("type", ()) if len(shape) == 1})
        rest = [shape for shape in shapes if not (len(shape) == 1 and "type" in shape)]
        if not rest:
            return {"type": plain}
        return {"any of": sorted(rest, key=lambda s: json.dumps(s, sort_keys=True)), "or": plain}
    out: dict[str, Any] = {}
    for key, value in schema.items():
        if key in WORDS or key in LIMITS:
            continue
        if key == "properties":
            out[key] = {name: structure(part, types) for name, part in value.items()}
        elif key in ("items", "additionalProperties"):
            out[key] = structure(value, types)
        elif key == "required":
            out[key] = sorted(value)
        elif key == "type":
            out[key] = sorted([value] if type(value) is str else value)
        else:
            out[key] = value
    return {"const": out["const"]} if "const" in out else out


def bare(value: Any) -> Any:
    """An entry of a registry without its texts and versions. A text the
    engine words anew takes effect with the next proposal, not before."""
    if type(value) is dict:
        return {k: bare(v) for k, v in value.items() if k not in ("x-since", "x-references-since", "label", "help")}
    return [bare(item) for item in value] if type(value) is list else value


def differences(ours: Any, theirs: Any, path: str) -> list[str]:
    """Where the engine's statement (`ours`) and the contract differ."""
    if type(ours) is dict and type(theirs) is dict:
        found = [f"{path}.{key}: the engine has it, MCS does not" for key in ours.keys() - theirs.keys()]
        found += [f"{path}.{key}: MCS has it, the engine does not" for key in theirs.keys() - ours.keys()]
        for key in ours.keys() & theirs.keys():
            found += differences(ours[key], theirs[key], f"{path}.{key}")
        return sorted(found)
    if ours != theirs:
        return [f"{path}: the engine says {json.dumps(ours)[:160]}, MCS {json.dumps(theirs)[:160]}"]
    return []


def compare(contract: Path) -> list[str]:
    ours, theirs = generated_types(), read(contract / SCHEMA)["$defs"]
    found = []
    for name in sorted(ours.keys() | theirs.keys()):
        if name not in ours:
            # A type of MCS's own that only limits a string, or names the
            # values of one the engine takes as text.
            if theirs[name].get("type") == "string":
                continue
            found.append(f"{name}: MCS has it, the engine does not")
        elif name not in theirs:
            found.append(f"{name}: the engine has it, MCS does not")
        else:
            found += differences(
                structure(as_text(ours[name], theirs[name], theirs), {**theirs, **ours}),
                structure(theirs[name], theirs),
                name,
            )
    for file, sections in generated_registries().items():
        stated = read(contract / file)
        for section, entries in sections.items():
            key = "name" if file == MEASURED else "id"
            found += differences(
                {entry[key]: _by_name(bare(entry)) for entry in entries},
                {entry[key]: _by_name(bare(entry)) for entry in stated[section]},
                file.removesuffix(".json") + f".{section}",
            )
    return found


def as_text(ours: Any, theirs: Any, types: dict[str, Any]) -> Any:
    """`ours` with every plain string MCS names the values of typed as MCS does."""
    if type(ours) is not dict or type(theirs) is not dict:
        return ours
    if ours.get("type") == "string" and "$ref" in theirs and "const" not in ours:
        name = theirs["$ref"].rsplit("/", 1)[1]
        if branches(types[name]) is not None:
            return {"$ref": theirs["$ref"], **{k: v for k, v in ours.items() if k == "description"}}
    out = dict(ours)
    if "properties" in ours and "properties" in theirs:
        out["properties"] = {
            name: as_text(part, theirs["properties"].get(name), types)
            for name, part in ours["properties"].items()
        }
    if "items" in ours and "items" in theirs:
        out["items"] = as_text(ours["items"], theirs["items"], types)
    return out


def _by_name(entry: dict[str, Any]) -> dict[str, Any]:
    keyed = dict(entry)
    for section in ("parameters", "fields"):
        if section in keyed:
            keyed[section] = {item["name"]: item for item in keyed[section]}
    return keyed


# The compact contract -------------------------------------------------------


def compact(contract: Path) -> str:
    """The contract as the engine embeds it: no texts, and of the registries
    only the versions names came with."""

    def silent(value: Any) -> Any:
        if type(value) is dict:
            return {
                key: ({n: silent(p) for n, p in item.items()} if key == "properties" else silent(item))
                for key, item in value.items()
                if key != "description" or type(item) is not str
            }
        return [silent(item) for item in value] if type(value) is list else value

    def since(entries: list[dict[str, Any]], key: str) -> dict[str, Any]:
        marked = {}
        for entry in entries:
            parameters = {p["name"]: p["x-since"] for p in entry["parameters"] if "x-since" in p}
            # `key=@`: since when the parameter takes one of the rule's.
            parameters |= {
                f"{p['name']}=@": p["x-references-since"] for p in entry["parameters"] if "x-references-since" in p
            }
            if "x-since" in entry or parameters:
                marked[entry[key]] = {
                    **({"since": entry["x-since"]} if "x-since" in entry else {}),
                    **({"parameters": parameters} if parameters else {}),
                }
        return marked

    schema, checks, measured = (read(contract / name) for name in (SCHEMA, CHECKS, MEASURED))
    return (
        json.dumps(
            {
                "version": schema["x-version"],
                "types": silent(schema["$defs"]),
                "sets": schema["x-reserved-sets"],
                "references": schema["x-parameter-references"],
                "checks": since(checks["checks"], "id"),
                "values": since(measured["values"], "name"),
                "members": since(measured["members"], "name"),
            },
            ensure_ascii=False,
            sort_keys=True,
            separators=(",", ":"),
        )
        + "\n"
    )


# Commands -------------------------------------------------------------------


def check() -> list[str]:
    found = compare(PINNED / "contract")
    if not COMPACT.is_file() or COMPACT.read_text(encoding="utf-8") != compact(PINNED / "contract"):
        found.append(f"{COMPACT.relative_to(ROOT)} is not the pinned contract; run `pin` again")
    return found


def render(value: Any, indent: int = 0) -> str:
    """JSON with every entry of plain values on one line, for readable diffs."""
    pad = "  " * indent
    if type(value) is dict and (indent < 2 or any(type(v) in (dict, list) and v for v in value.values())):
        lines = ",\n".join(
            f"{pad}  {json.dumps(key)}: {render(item, indent + 1)}" for key, item in value.items()
        )
        return f"{{\n{lines}\n{pad}}}"
    if type(value) is list and any(type(item) in (dict, list) for item in value):
        return "[\n" + ",\n".join(f"{pad}  {render(item, indent + 1)}" for item in value) + f"\n{pad}]"
    return json.dumps(value, ensure_ascii=False)


def _add(ours: Any, theirs: Any, version: str, path: str, notes: list[str]) -> None:
    """Write into `theirs` what only `ours` has, marked with its version."""
    for name, part in ours.get("properties", {}).items():
        stated = theirs.setdefault("properties", {})
        if name not in stated:
            stated[name] = {**part, "x-since": version}
            notes.append(f"added {path}.{name}")
    found, stated = branches(ours), theirs.get("oneOf")
    if found is None or stated is None:
        return
    known = {tag(branch): branch for branch in stated}
    for branch in found:
        name = tag(branch)
        if name is None:
            continue
        if name not in known:
            stated.append({**{k: v for k, v in branch.items() if k != "type" or "const" not in branch}, "x-since": version})
            notes.append(f"added {path}.{name}")
        elif "properties" in branch:
            _add(branch, known[name], version, f"{path}.{name}", notes)


def propose(mcs: Path) -> list[str]:
    contract = mcs / "contract"
    schema = read(contract / SCHEMA)
    version, notes = schema["x-version"], []
    ours, theirs = generated_types(), schema["$defs"]
    for name, part in ours.items():
        if name in theirs:
            _add(part, theirs[name], version, name, notes)
        else:
            theirs[name] = {**part, "x-since": version}
            notes.append(f"added {name}")
    text = json.dumps(schema, indent=2, sort_keys=True, ensure_ascii=False) + "\n"
    (contract / SCHEMA).write_text(text, encoding="utf-8")
    for file, sections in generated_registries().items():
        stated = read(contract / file)
        for section, entries in sections.items():
            key = "name" if file == MEASURED else "id"
            known = {entry[key]: entry for entry in stated[section]}
            for entry in entries:
                before = known.get(entry[key])
                if before is None:
                    entry["x-since"] = version
                    notes.append(f"added {entry[key]}")
                    continue
                if "x-since" in before:
                    entry["x-since"] = before["x-since"]
                parameters = {p["name"]: p for p in before.get("parameters", ())}
                for parameter in entry.get("parameters", ()):
                    old = parameters.get(parameter["name"])
                    mark = version if old is None else old.get("x-since")
                    if mark is not None:
                        parameter["x-since"] = mark
                    if old is None:
                        notes.append(f"added {entry[key]}: {parameter['name']}")
                    elif "references" in parameter and "references" not in old:
                        parameter["x-references-since"] = version
                        notes.append(f"added {entry[key]}: {parameter['name']}=@")
                    elif "x-references-since" in old:
                        parameter["x-references-since"] = old["x-references-since"]
            stated[section] = entries
        (contract / file).write_text(render(stated) + "\n", encoding="utf-8")
    return notes + [f"left for you: {line}" for line in compare(contract)]


def _git(mcs: Path, *arguments: str) -> bytes:
    return subprocess.run(["git", "-C", str(mcs), *arguments], check=True, capture_output=True).stdout


def pin(mcs: Path) -> str:
    commit = _git(mcs, "rev-parse", "HEAD").decode().strip()
    contract = [f"contract/{name}" for name in (SCHEMA, CHECKS, MEASURED, RELATIONSHIPS)]
    files = _git(mcs, "ls-tree", "-r", "--name-only", "HEAD", "--", *contract, "conformance")
    names = [name for name in files.decode().splitlines() if name.endswith((".json", ".mcs"))]
    if not names:
        raise SystemExit(f"{mcs}: HEAD has no contract")
    for old in sorted(PINNED.rglob("*"), reverse=True):
        if old.is_file():
            old.unlink()
        else:
            old.rmdir()
    for name in names:
        target = PINNED / name
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(_git(mcs, "show", f"HEAD:{name}"))
    version = read(PINNED / "contract" / SCHEMA)["x-version"]
    revision = {"repository": "https://github.com/axioval/mcs", "commit": commit, "version": version}
    (PINNED / "revision.json").write_text(json.dumps(revision, indent=2) + "\n", encoding="utf-8")
    COMPACT.parent.mkdir(parents=True, exist_ok=True)
    COMPACT.write_text(compact(PINNED / "contract"), encoding="utf-8")
    return f"pinned MCS {version} at {commit}: {len(names)} files"


def main(arguments: list[str]) -> int:
    match arguments:
        case ["check"]:
            found = check()
            for line in found:
                print(f"mcs contract: {line}", file=sys.stderr)
            if found:
                print(
                    "The engine and the pinned MCS contract differ. Change both: propose the "
                    "engine's side with `scripts/mcs_contract.py propose ../mcs`, commit it "
                    "there, then `pin ../mcs`.",
                    file=sys.stderr,
                )
            return 1 if found else 0
        case ["propose", mcs]:
            print("\n".join(propose(Path(mcs))) or "nothing to propose")
            return 0
        case ["pin", mcs]:
            print(pin(Path(mcs)))
            return 0
        case _:
            print(__doc__, file=sys.stderr)
            return 2


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
