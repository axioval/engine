#!/usr/bin/env python3
"""Fail closed when source/backend-specific dependencies leak into core crates."""

from __future__ import annotations

import argparse
import json
import os
import re
import subprocess
import sys
import tomllib
from pathlib import Path

import measurement_gate

# Crates that must stay source-neutral. Adapters, output sinks and the facade
# are exempt by name; everything else is core by default, so a newly added crate is guarded
# from its first commit rather than whenever someone remembers to list it.
ADAPTER_CRATES = frozenset(
    {
        "axioval-ifc",
        "axioval-city",
        "axioval-citygml",
        "axioval-cityjson",
        "axioval-pointcloud",
        "axioval-axiolid",
        "axioval-icdd",
        "axioval-bcf",
        "axioval-bcf-api",
        "axioval-bcf-snapshot",
        "axioval-xlsx",
        "axioval-html",
        "axioval",
        "axioval-cli",
        # The host layer composes adapters for hosts; see `HOST_CRATES`.
        "axioval-host-ifc-axiolid",
    }
)

# The host layer (`crates/hosts/`): libraries that compose adapters the way
# an executable does, so every host links one proven composition instead of
# copying it. Exactly these crates may depend on both the IFC side and the
# Axiolid side at runtime; every other crate, adapters and the facade's
# features included, may take one side at most (`joined_sides`). Depending
# on a host crate is not depending on either side: the join is its own.
HOST_CRATES = frozenset({"axioval-host-ifc-axiolid"})

# The two halves an adapter boundary keeps apart, by dependency name: the IFC
# adapter and the IFC libraries, and the Axiolid adapter and the kernel.
ADAPTER_SIDES: dict[str, tuple[str, ...]] = {
    "IFC": ("axioval-ifc", "ifc-", "ifc_", "openbim-ifc", "openbim_ifc"),
    "Axiolid": ("axioval-axiolid", "axiolid-", "axiolid_"),
}

# Source adapters that read a format of their own and need neither side: they
# may depend on no IFC library and on no kernel, whatever a feature is called.
# A host crate meets them with the others.
SIDELESS_ADAPTERS = frozenset(
    {"axioval-city", "axioval-citygml", "axioval-cityjson", "axioval-pointcloud"}
)

# Narrow, per-crate allowances for a core crate that must read one external
# format without adapting any source. Each entry names the exact dependencies
# the crate may take; every other forbidden coupling still fails it, and the
# listed crates stay forbidden to every other core crate.
#
# `axioval-ids` writes rule packages from buildingSMART IDS documents: it
# parses IDS with `openbim-ids` and asks `ifc-schema` which IDS classes are
# occurrences. It never reads a model, so it is a package importer, not an
# adapter, and keeps every other core boundary.
PERMITTED_COUPLINGS: dict[str, frozenset[str]] = {
    "axioval-ids": frozenset({"openbim-ids", "ifc-schema"}),
}

# Crates live in category directories (`contracts/`, `engine/`, `sources/…`),
# so the tree depth varies and a fixed `crates/*/Cargo.toml` glob would silently
# return nothing -- a green gate that checks no crate at all. Discovery is
# recursive and keyed on the manifest's declared package name, never on its
# path, so moving a crate between categories can never disable its guard.
PACKAGE_NAME = re.compile(r"^\s*name\s*=\s*\"([^\"]+)\"", re.M)


def crate_manifests(root: Path) -> tuple[tuple[str, Path], ...]:
    """Every workspace crate as `(package name, crate root)`, found by manifest."""
    found: list[tuple[str, Path]] = []
    for manifest in sorted((root / "crates").rglob("Cargo.toml")):
        text = manifest.read_text(encoding="utf-8")
        if "[package]" not in text:
            continue
        match = PACKAGE_NAME.search(text[text.index("[package]") :])
        if match:
            found.append((match.group(1), manifest.parent))
    return tuple(found)


def core_crates(root: Path) -> tuple[tuple[str, Path], ...]:
    """Every workspace crate that is not a named adapter or frontend.

    Fails closed: an empty result means discovery broke (a moved tree, a bad
    glob), not that the workspace is adapter-only. Returning nothing would
    silently pass every neutrality check in this gate.
    """
    crates = crate_manifests(root)
    if not crates:
        raise ValueError(f"no crate manifests found under {root / 'crates'}")
    core = tuple((name, path) for name, path in crates if name not in ADAPTER_CRATES)
    if not core:
        raise ValueError(f"no core crates among {[name for name, _ in crates]}")
    return core

# Public, technology-level couplings a core crate may never take on. These are
# formats and kernels, not companies, so they belong in tracked source: a public
# clone must be able to run this gate at full strength.
#
# Private downstream party names are appended from `private/forbidden-terms.json`
# when present (see `private_couplings`). Their absence weakens this gate only
# for names that can no longer appear in the tree anyway, since naming them in
# tracked source is itself the violation.
FORBIDDEN_DEPENDENCIES = ("ifc", "step", "openbim", "icdd", "axiolid", "opencascade", "cgal")
_COUPLING_ALTERNATION = "|".join(FORBIDDEN_DEPENDENCIES)
FORBIDDEN_SOURCE = (
    re.compile(rf"\b(?:use|extern\s+crate)\s+[^;]*(?:{_COUPLING_ALTERNATION})", re.I),
    re.compile(rf"\b(?:{_COUPLING_ALTERNATION})(?:_[a-z0-9_]+)?\s*::", re.I),
    re.compile(r"\b(?:IfcModel|EntityRef|IfcModelSet|StepModel)\b"),
)
ACTION_USE = re.compile(r"^\s*-?\s*uses:\s*([^\s#]+)", re.M)
# ADR 0002: an evidence service may be parameterized by geometry and identity,
# never by a rule. A `*PlanSpec` argument, or a method named after a native rule,
# means rule policy has leaked into the evidence seam -- the exact defect that
# made the legacy 43-method `GeometryProvider` unportable one rule at a time.
# An evidence seam is any trait supplying evidence to rules: Service or
# Provider. ADR 0004 applies to both -- GeometryProvider is the trait that
# grew 17 verdict-shaped methods.
SERVICE_TRAIT = re.compile(r"pub\s+trait\s+(\w*(?:Service|Provider))\b[^{]*\{", re.M)
METHOD_NAME = re.compile(r"\bfn\s+(\w+)")
PLAN_ARGUMENT = re.compile(r"\b\w*PlanSpec\b")
PLAN_METHOD = re.compile(r"fn\s+\w+\s*\((?:[^()]|\([^()]*\))*?_?plan\s*:\s*&\w*PlanSpec\b", re.S)
PLAN_METHOD_BUDGET = 17
PLAN_ALIAS = re.compile(r"^\s*(?:pub\s+)?type\s+(\w+)\s*=\s*[^;]*\w*PlanSpec\b", re.M)
RULE_SUFFIX = re.compile(r"(?:Rule|Constraint|Check)$")
CAMEL_BOUNDARY = re.compile(r"(?<!^)(?=[A-Z])")


def rule_stems(vocabulary: str) -> set[str]:
    """Snake-case stems of every rule family the evidence seam must not name.

    Reads `scripts/rule_vocabulary.json`: generic domain rule families, carrying
    no product or consumer identity, so the gate is fully reproducible from a
    public clone. Fails loudly on schema drift -- defaulting to an empty set
    would silently disable the entire rule-name half of the gate the moment a
    key is renamed, leaving a green gate that checks nothing.
    """
    document = json.loads(vocabulary)
    if not isinstance(document, dict) or not isinstance(document.get("stems"), list):
        raise ValueError("rule vocabulary must be an object with a `stems` list")
    stems = {
        CAMEL_BOUNDARY.sub("_", RULE_SUFFIX.sub("", stem)).lower()
        for stem in document["stems"]
        if isinstance(stem, str) and stem
    }
    if not stems:
        raise ValueError("rule vocabulary names no rules; the seam gate would be inert")
    return stems


def strip_noise(source: str) -> str:
    """Blank out comments and string literals, preserving byte offsets.

    The brace matcher below counts `{`/`}` to find a trait body. A brace inside
    a doc comment or string would close the body early and hide every violation
    after it, so those regions are neutralised first.
    """
    out = list(source)
    index, size = 0, len(source)
    while index < size:
        pair = source[index : index + 2]
        if pair in ("//", "/*"):
            terminator, skip = ("\n", 1) if pair == "//" else ("*/", 2)
            stop = source.find(terminator, index + 2)
            stop = size if stop < 0 else stop + skip
            for position in range(index, stop):
                if out[position] != "\n":
                    out[position] = " "
            index = stop
            continue
        if source[index] == '"':
            index += 1
            while index < size and source[index] != '"':
                index += 2 if source[index] == "\\" else 1
                out[index - 1] = " "
            index += 1
            continue
        index += 1
    return "".join(out)


def trait_bodies(source: str) -> list[tuple[str, str]]:
    """(trait name, body) for each public service trait, brace-matched."""
    scan = strip_noise(source)
    bodies: list[tuple[str, str]] = []
    for match in SERVICE_TRAIT.finditer(scan):
        depth, index = 1, match.end()
        while index < len(scan) and depth:
            depth += {"{": 1, "}": -1}.get(scan[index], 0)
            index += 1
        bodies.append((match.group(1), scan[match.end() : index - 1]))
    return bodies


def method_signatures(body: str) -> list[tuple[str, str, str]]:
    """(name, signature, return type) per method, tolerating generics."""
    signatures: list[tuple[str, str, str]] = []
    for match in METHOD_NAME.finditer(body):
        open_paren = body.find("(", match.end())
        if open_paren < 0:
            continue
        depth, index = 1, open_paren + 1
        while index < len(body) and depth:
            depth += {"(": 1, ")": -1}.get(body[index], 0)
            index += 1
        # Return type: everything up to the method terminator, so a
        # verdict-shaped result is visible to ADR 0004.
        tail = body[index:]
        stop = min((x for x in (tail.find(chr(59)), tail.find(chr(123))) if x >= 0), default=len(tail))
        signatures.append((match.group(1), body[open_paren:index], tail[:stop]))
    return signatures


# ADR 0004: a service returns what was MEASURED; a capability decides what it
# means. A return type naming a finding/violation/compliance verdict means rule
# policy was computed behind the evidence seam -- the defect that made 17 of 23
# plan-shaped provider methods unportable one rule at a time.
VERDICT_RETURN = re.compile(r"\b\w*(?:Finding|Violation|Compliance|Verdict)\w*\b")


def verdict_return_violations(source: str) -> list[str]:
    """Service methods returning a decided verdict rather than a measurement."""
    failures: list[str] = []
    for trait, body in trait_bodies(source):
        for method, _signature, ret in method_signatures(body):
            for verdict in sorted(set(VERDICT_RETURN.findall(ret))):
                failures.append(
                    f"service `{trait}::{method}` returns verdict `{verdict}`"
                )
    return failures


def service_seam_violations(source: str, stems: set[str]) -> list[str]:
    """Reject rule policy embedded in an evidence-service interface."""
    aliases = set(PLAN_ALIAS.findall(source))
    plan_types = PLAN_ARGUMENT
    failures: list[str] = []
    for trait, body in trait_bodies(source):
        for method, signature, _ret in method_signatures(body):
            plans = set(plan_types.findall(signature))
            plans |= {alias for alias in aliases if re.search(rf"\b{alias}\b", signature)}
            for plan in sorted(plans):
                failures.append(f"service `{trait}::{method}` takes rule plan `{plan}`")
            # Token containment, not prefix-strip: `get_stair`, `stair_lookup`
            # and `resolve_stair` are the same leak wearing different verbs.
            tokens = set(method.split("_"))
            for stem in sorted(stems):
                parts = stem.split("_")
                if set(parts) <= tokens and "_".join(parts) in method:
                    failures.append(
                        f"service `{trait}::{method}` is named after rule `{stem}`"
                    )
                    break
    return failures


# ADR 0003: an adapter must mint `ObjectId` from a source-stable identifier.
# A per-model arena index or parse position is not durable identity: it does not
# survive reparse or a differing importer, so findings keyed by it cannot be
# compared across runs. Minting from an index-typed local id is rejected.
ARENA_IDENTITY = re.compile(
    r"ObjectId::new\s*\(.*?,\s*(?:[\w.]*\.)?\b(?:"
    r"(?:entity|element|node|item|slot)(?:_?(?:ref|idx|index|pos|position|offset))?"
    r")\b\s*(?:\.to_string\(\)|\.0\b|as\s+u(?:32|64)|\.index\(\))",
    re.S | re.I,
)


def arena_identity_violations(source: str) -> list[str]:
    """Reject ObjectId minted from an in-memory index rather than a stable id."""
    code = strip_noise(source)
    return [
        match.group(0).split("(")[0].strip()
        for match in ARENA_IDENTITY.finditer(code)
    ]


# Code only the parity references read is compiled with the feature
# (`#[cfg(feature = "parity-reference")]`) or lives in the capability's
# `reference.rs`. An allowance switched by the feature would build it into
# every binary with its warnings silenced, so none is accepted.
CFG_ATTR = re.compile(r"#!?\[\s*cfg_attr\s*\(")
SILENCED_LINTS = re.compile(r"\b(?:allow|expect)\s*\(([^)]*)\)")
HIDDEN_LINT = re.compile(r"\b(?:dead_code|unused(?:_[a-z_]+)?)\b")
REFERENCE_FEATURE = "parity-reference"


def reference_allowance_violations(source: str) -> list[str]:
    """Allowances of dead or unused code switched by the parity references' feature."""
    code = strip_noise(source)
    failures: list[str] = []
    for match in CFG_ATTR.finditer(code):
        depth, index = 1, match.end()
        while index < len(code) and depth:
            depth += {"(": 1, ")": -1}.get(code[index], 0)
            index += 1
        # Strings are blanked in `code`; the feature's name is read from the
        # source at the same offsets, the lints from the blanked code.
        if REFERENCE_FEATURE not in source[match.end() : index]:
            continue
        lints = [
            lint
            for silenced in SILENCED_LINTS.finditer(code[match.end() : index])
            for lint in HIDDEN_LINT.findall(silenced.group(1))
        ]
        if lints:
            line = code.count("\n", 0, match.start()) + 1
            failures.append(
                f"line {line}: `{REFERENCE_FEATURE}` switches an allowance of "
                f"{', '.join(lints)}; compile the code with the feature or move it into "
                "the capability's reference.rs"
            )
    return failures


# No verdict rests on the last digits of a measured value (#369): a body moved
# or turned has other ones. A measure meets a limit the rule states only through
# `comparison::numbers` (in the rules crate, `limits.rs`), which knows its
# rounding; a bare `<` decides by where the model stands. Both sides are told by
# name, so this finds the comparisons written as such, not every one: a measured
# accessor or bound on one side, a stated limit on the other.
MEASURED_OPERAND = (
    r"(?:\b(?:\w+(?:\(\))?\.)+\w*_(?:metres|radians|degrees)\(\)(?:\.[01])?"
    r"|\*?\b(?:\w+\.)?(?:lower|upper|low|high|least|most|near|far|depth|separation|total"
    r"|moved|turned|shift|turn|distance|height|angle|area|width|gap)\b(?!\())"
)
STATED_LIMIT = (
    r"\*?\b(?:\w+\.)*\w*(?:minimum|maximum|tolerance|threshold|clearance|required|radius"
    r"|reach|spacing|offset|limit|margin|touch|ratio|share)\w*(?:\.[01]|\.\w+\(\))?\b(?!\()"
)
BARE_LIMIT = re.compile(
    rf"(?<![\w.])(?:{MEASURED_OPERAND}\s*(?:<=|>=|<|>)\s*{STATED_LIMIT}"
    rf"|{STATED_LIMIT}\s*(?:<=|>=|<|>)\s*{MEASURED_OPERAND})"
)
# Comparisons the names mistake, by file and text, with why they are sound.
NOT_A_MEASURED_LIMIT = {
    ("escape_route.rs", "most < required"): "routes counted",
    ("escape_route.rs", "least >= required"): "routes counted",
    ("escape_route.rs", "distance.interval_metres().0 > reach"): "two measures",
    ("exit_separation/measured.rs", "total < minimum"): "exits counted",
    ("local_circulation.rs", "far > tolerance"): "drops points of a drawn line",
    ("plan_area.rs", "upper < minimum"): "how far a failed value misses",
    ("plan_area.rs", "lower > maximum"): "how far a failed value misses",
    ("plan_coverage/measured.rs", "found.upper >= minimum"): "both ends give the minimum",
    ("roof_features.rs", "cosine.upper < tolerance"): "two certified intervals",
    ("roof_features.rs", "cosine.lower >= tolerance"): "two certified intervals",
    ("stair_geometry/tactile.rs", "margin > upper"): "the rounding is added",
    ("stair_geometry/tactile.rs", "margin > lower"): "the rounding is added",
    ("templates.rs", "judged.lower > maximum"): "of a value judged beyond a bound",
    ("templates/groups.rs", "distance > tolerance"): "the members' rounding is added",
    ("templates/items.rs", "most < minimum"): "items counted",
    ("templates/items.rs", "most > maximum"): "items counted",
}


def bare_limit_violations(path: str, source: str) -> list[str]:
    """Measured values the rules compare with a stated limit by a bare operator."""
    tests = re.search(r"#\[cfg\((?:all\()?test\b", source)
    code = strip_noise(source[: tests.start()] if tests else source)
    failures: list[str] = []
    for match in BARE_LIMIT.finditer(code):
        text = " ".join(match.group(0).split())
        if (path, text) not in NOT_A_MEASURED_LIMIT:
            line = code.count("\n", 0, match.start()) + 1
            failures.append(
                f"line {line}: `{text}` compares a measured value with a limit by its last "
                "digits; ask `crate::limits`, or name it in NOT_A_MEASURED_LIMIT with why "
                "it is none"
            )
    return failures


IMMUTABLE_ACTION = re.compile(r"^[^@]+@[0-9a-f]{40}$")
DEPENDENCY_AUDIT_MARKER = "AXIOVAL_DEPENDENCY_AUDIT_COMPLETE"
CARGO_DENY_ACTION = re.compile(
    r"uses:\s*EmbarkStudios/cargo-deny-action@[0-9a-f]{40}", re.I
)


def dependency_names(manifest: str) -> set[str]:
    data = tomllib.loads(manifest)
    names: set[str] = set()
    sections = ("dependencies", "dev-dependencies", "build-dependencies")
    for section in sections:
        for name, declaration in data.get(section, {}).items():
            names.add(name)
            if isinstance(declaration, dict) and "package" in declaration:
                names.add(declaration["package"])
    for target in data.get("target", {}).values():
        for section in sections:
            for name, declaration in target.get(section, {}).items():
                names.add(name)
                if isinstance(declaration, dict) and "package" in declaration:
                    names.add(declaration["package"])
    return names


def manifest_violations(manifest: str, permitted: frozenset[str] = frozenset()) -> list[str]:
    return sorted(
        name
        for name in dependency_names(manifest)
        if name not in permitted
        and any(token in name.casefold() for token in FORBIDDEN_DEPENDENCIES)
    )


def adapter_side(name: str) -> str | None:
    """The side of the adapter boundary dependency `name` is on, if any."""
    if name in HOST_CRATES:
        return None
    for side, prefixes in ADAPTER_SIDES.items():
        for prefix in prefixes:
            exact = not prefix.endswith(("-", "_"))
            if name == prefix if exact else name.startswith(prefix):
                return side
    return None


def taken_sides(manifest: str) -> list[str]:
    """The dependencies of `manifest` on either adapter side, tests included."""
    return sorted(name for name in dependency_names(manifest) if adapter_side(name))


def joined_sides(manifest: str, crate: str) -> list[str]:
    """Each way `manifest` joins the IFC and the Axiolid side at runtime.

    Runtime dependencies only (normal, build and target-specific): a test
    may read a model through either side, and nothing it links ships. The
    always-on dependencies are one set; each feature adds the optional
    dependencies it enables, through other features too, so a facade
    feature combining both adapters fails like a manifest naming both. A
    crate of `HOST_CRATES` is exempt; any other crate joining them fails.
    """
    if crate in HOST_CRATES:
        return []
    data = tomllib.loads(manifest)
    always: set[str] = set()
    optional: set[str] = set()
    tables = [data] + list(data.get("target", {}).values())
    for table in tables:
        for section in ("dependencies", "build-dependencies"):
            for name, declaration in table.get(section, {}).items():
                names = {name}
                if isinstance(declaration, dict) and "package" in declaration:
                    names.add(declaration["package"])
                if isinstance(declaration, dict) and declaration.get("optional", False):
                    optional.update(names)
                else:
                    always.update(names)
    features: dict[str, list[str]] = dict(data.get("features", {}))
    explicit = {
        entry.removeprefix("dep:")
        for entries in features.values()
        for entry in entries
        if entry.startswith("dep:")
    }
    # An optional dependency never named as `dep:` is its own feature.
    for name in optional - explicit:
        features.setdefault(name, [f"dep:{name}"])

    def enabled(feature: str, seen: set[str]) -> set[str]:
        if feature in seen:
            return set()
        seen.add(feature)
        found: set[str] = set()
        for entry in features.get(feature, []):
            if "?/" in entry:
                continue
            name = entry.removeprefix("dep:").split("/", 1)[0]
            if entry.startswith("dep:") or (name in optional and name not in features):
                found.add(name)
            elif name in features:
                found |= enabled(name, seen)
        return found

    failures: list[str] = []
    for label, names in [("dependencies", always)] + [
        (f"feature {feature!r}", always | enabled(feature, set())) for feature in sorted(features)
    ]:
        sides: dict[str, list[str]] = {}
        for name in sorted(names):
            side = adapter_side(name)
            if side:
                sides.setdefault(side, []).append(name)
        if len(sides) > 1:
            failures.append(
                f"{label} join the IFC and Axiolid adapter sides "
                f"({', '.join(sides['IFC'])} with {', '.join(sides['Axiolid'])}); "
                "only a host crate may (HOST_CRATES)"
            )
    return failures


def without_permitted_paths(code: str, permitted: frozenset[str]) -> str:
    """Remove imports from, and paths into, the permitted crates only.

    A `use` of a permitted crate is dropped whole, so the items it imports
    (an `IfcVersion` enum of the IDS reader) do not trip the import pattern;
    any other `use` naming a forbidden crate in the same file still does.
    """
    roots = sorted(name.replace("-", "_") for name in permitted)
    if not roots:
        return code
    alternation = "|".join(re.escape(root) for root in roots)
    code = re.sub(rf"\buse\s+(?:{alternation})\s*::[^;]*;", "", code)
    return re.sub(rf"\b(?:{alternation})\s*::", "", code)


def source_violations(source: str, permitted: frozenset[str] = frozenset()) -> list[str]:
    code = "\n".join(line for line in source.splitlines() if not line.lstrip().startswith("//"))
    code = without_permitted_paths(code, permitted)
    return [pattern.pattern for pattern in FORBIDDEN_SOURCE if pattern.search(code)]


def shell_commands(source: str) -> list[str]:
    """The workflow's lines, with backslash-continued lines joined."""
    return source.replace("\\\n", " ").splitlines()


def downloads(command: str) -> bool:
    """Whether `command` fetches something to disk or into a shell.

    A `curl` writing a file (`-o`/`--output` other than `/dev/null`,
    `-O`/`--remote-name`) or piped into a shell, and any `wget`, downloads.
    A `curl` whose body only feeds the step, such as a registry API call,
    does not.
    """
    if re.search(r"\bwget\b", command):
        return True
    if not re.search(r"\bcurl\b", command):
        return False
    if re.search(r"\|\s*(?:sudo\s+)?(?:ba|z)?sh\b", command):
        return True
    if re.search(r"(?:^|\s)(?:-O|--remote-name(?:-all)?)(?:\s|$)", command):
        return True
    return any(
        target != "/dev/null"
        for target in re.findall(r"(?:^|\s)(?:-o|--output)[\s=]+(\S+)", command)
    )


def workflow_violations(source: str) -> list[str]:
    failures: list[str] = []
    for action in ACTION_USE.findall(source):
        if not action.startswith("./") and not IMMUTABLE_ACTION.fullmatch(action):
            failures.append(f"mutable action reference {action!r}")
    if any(downloads(command) for command in shell_commands(source)) and (
        "sha256sum --check --strict" not in source
    ):
        failures.append("download executes without SHA-256 verification")
    if DEPENDENCY_AUDIT_MARKER in source:
        marker_offset = source.index(DEPENDENCY_AUDIT_MARKER)
        if not CARGO_DENY_ACTION.search(source[:marker_offset]):
            failures.append("dependency-audit marker lacks a preceding pinned cargo-deny action")
    return failures


def self_test() -> None:
    assert manifest_violations('[dependencies]\nopenbim-ifc = "1"\n') == ["openbim-ifc"]
    assert manifest_violations(
        '[dependencies]\nmodel = { package = "openbim-ifc", version = "1" }\n'
    ) == ["openbim-ifc"]
    assert source_violations("use openbim_ifc::Model;")
    assert source_violations("fn leak(model: ifc::Model) {}")
    assert source_violations("fn leak(model: step::Model) {}")
    assert source_violations("fn leak(_: IfcModel<'_>) {}")
    assert workflow_violations("- uses: actions/checkout@v4")
    assert not workflow_violations(
        "- uses: actions/checkout@11d5960a326750d5838078e36cf38b85af677262"
    )
    assert workflow_violations("run: curl https://example.invalid/tool | sh")
    assert workflow_violations("run: curl -sSfL https://example.invalid/t -o tool")
    assert workflow_violations(
        "run: |\n  curl --location https://example.invalid/t \\\n    --output tool.tar.gz"
    )
    assert workflow_violations("run: curl -O https://example.invalid/tool")
    assert workflow_violations("run: wget https://example.invalid/tool")
    assert not workflow_violations(
        "run: curl -sSfL https://example.invalid/t -o tool\n"
        "run: echo 'x  tool' | sha256sum --check --strict"
    )
    # An API call feeding the step downloads nothing to run.
    assert not workflow_violations(
        'run: |\n  token="$(curl -sSf -X POST "$ENDPOINT" | jq -r .token)"\n'
        '  curl -sS -o /dev/null -X DELETE "$ENDPOINT"'
    )
    assert workflow_violations(
        "env:\n  AXIOVAL_DEPENDENCY_AUDIT_COMPLETE: '1'\nrun: ./scripts/check.sh"
    )
    assert not workflow_violations(
        "- uses: EmbarkStudios/cargo-deny-action@"
        "3c6349835b2b7b196a839186cb8b78e02f7b5f25\n"
        "- env:\n    AXIOVAL_DEPENDENCY_AUDIT_COMPLETE: '1'\n"
    )
    assert not manifest_violations('[dependencies]\nserde = "1"\n')
    # A permitted coupling is exempt by exact name, for its crate alone.
    ids = PERMITTED_COUPLINGS["axioval-ids"]
    assert not manifest_violations(
        '[dependencies]\nopenbim-ids = "0.1"\nifc-schema = "0.2"\n', ids
    )
    assert manifest_violations(
        '[dependencies]\nopenbim-ids = "0.1"\nopenbim-ifc = "0.8"\n', ids
    ) == ["openbim-ifc"]
    assert manifest_violations('[dependencies]\nopenbim-ids = "0.1"\n') == ["openbim-ids"]
    assert not source_violations(
        "use ifc_schema::{Schema, TypeKind};\n"
        "use openbim_ids::{Ids, IfcVersion};\n"
        "fn f() -> ifc_schema::Schema { openbim_ids::read(x) }\n",
        ids,
    )
    assert source_violations("use openbim_ids::{Ids, IfcVersion};\nuse openbim_ifc::Model;", ids)
    assert source_violations("fn leak(m: openbim_ifc::Model) {}", ids)
    assert source_violations("fn leak(_: IfcModel<'_>) {}", ids)
    assert source_violations("use openbim_ids::Ids;")
    assert "axioval-ids" not in ADAPTER_CRATES
    assert not source_violations("/// IFC is an adapter, not the IR.\npub struct Project;")
    # Only the host layer joins the IFC and the Axiolid side; an adapter
    # depending on the other, a crate naming both and a facade feature
    # enabling both are rejected mutations.
    both = '[dependencies]\naxioval-ifc = "0.4"\naxioval-axiolid = "0.4"\n'
    assert not joined_sides(both, "axioval-host-ifc-axiolid")
    assert joined_sides(both, "axioval-cli")
    assert joined_sides('[dependencies]\naxioval-engine = "0.4"\naxioval-axiolid = "0.4"\n'
                        'ifc-geometry = "0.27"\n', "axioval-axiolid")
    assert joined_sides('[dependencies]\naxioval-ifc = "0.4"\naxiolid-mesh = "0.3"\n', "axioval-ifc")
    assert joined_sides(
        '[dependencies]\nmesh = { package = "axiolid-mesh", version = "0.3" }\n'
        'openbim_ifc = { package = "openbim-ifc", version = "0.34" }\n',
        "axioval-ifc",
    )
    assert joined_sides(
        '[target.\'cfg(unix)\'.dependencies]\naxiolid-core = "0.3"\n'
        '[dependencies]\nifc-model = "0.3"\n',
        "axioval-ifc",
    )
    facade = (
        '[dependencies]\naxioval-ifc = { version = "0.4", optional = true }\n'
        'axioval-axiolid = { version = "0.4", optional = true }\n'
        'axioval-host-ifc-axiolid = { version = "0.4", optional = true }\n'
        '[features]\nifc = ["dep:axioval-ifc"]\naxiolid = ["dep:axioval-axiolid"]\n'
        'ifc-geometry = ["ifc", "dep:axioval-host-ifc-axiolid"]\n'
    )
    assert not joined_sides(facade, "axioval")
    assert joined_sides(facade + 'both = ["ifc", "axiolid"]\n', "axioval") == [
        "feature 'both' join the IFC and Axiolid adapter sides (axioval-ifc with "
        "axioval-axiolid); only a host crate may (HOST_CRATES)"
    ]
    assert joined_sides(facade + 'mixed = ["dep:axioval-ifc", "axioval-axiolid"]\n', "axioval")
    assert joined_sides(
        '[dependencies]\naxioval-ifc = "0.4"\naxioval-axiolid = { version = "0.4", optional = true }\n',
        "axioval",
    )
    # A test may read a model through either side: nothing it links ships.
    assert not joined_sides(
        '[dependencies]\naxioval-axiolid = "0.4"\n[dev-dependencies]\nifc-step = "0.5"\n',
        "axioval-axiolid",
    )
    assert "axioval-host-ifc-axiolid" in HOST_CRATES and len(HOST_CRATES) == 1
    # An adapter of a format of its own takes no side at all.
    assert not taken_sides('[dependencies]\naxioval-engine = "0.4"\nserde = "1"\n')
    assert taken_sides('[dependencies]\naxiolid-core = "0.3"\n') == ["axiolid-core"]
    assert taken_sides('[dev-dependencies]\nifc-step = "0.5"\n') == ["ifc-step"]
    assert SIDELESS_ADAPTERS <= ADAPTER_CRATES
    # Composability: each bypass of the measurement gate is a rejected mutation.
    measurement_gate.self_test()
    # A capability without catalogue texts fails.
    capability = {
        "gauge.rs": 'fn id(&self) -> &\'static str {\n    "axioval:capability.gauge"\n}'
    }
    assert catalogue_violations(capability, '    id: "axioval:capability.gauge",\n') == []
    assert catalogue_violations(capability, '    id: "axioval:capability.other",\n')

    # A tolerance copied into a second module is a rejected mutation; one
    # name with two meanings, or two names for one value, is not.
    measured = "const OVERLAP_AREA_EPSILON_M2: f64 = 1.0e-8;\n"
    capability = "/// Contact.\nconst OVERLAP_AREA_EPSILON_M2: f64 = 1e-8;\n"
    assert duplicated_tolerances({"space.rs": measured, "rules.rs": capability}) == [
        "tolerance `OVERLAP_AREA_EPSILON_M2 = 1e-08` is defined 2 times "
        "(rules.rs, space.rs); define it once and share it"
    ]
    assert duplicated_tolerances(
        {"a.rs": "fn f() {\n    const SLACK: f64 = 1.0e-3;\n}", "b.rs": "const SLACK: f64 = 1e-3_f64;"}
    )
    assert not duplicated_tolerances(
        {"a.rs": "const TOLERANCE: f64 = 0.05;", "b.rs": "const TOLERANCE: f64 = 1.0e-9;"}
    )
    assert not duplicated_tolerances(
        {"a.rs": "const EPSILON_M: f64 = 1.0e-6;", "b.rs": "const EPSILON: f64 = 1.0e-6;"}
    )
    # Not a tolerance by name, or only quoted in a comment: not counted.
    assert not duplicated_tolerances(
        {
            "a.rs": "const REQUIRED_COVERAGE: f64 = 0.5;\nconst EPSILON: f64 = 1.0;",
            "b.rs": "const REQUIRED_COVERAGE: f64 = 0.5;\n// const EPSILON: f64 = 1.0;",
        }
    )
    assert duplicated_tolerances({"a.rs": "fn f() {}"}), "an empty scan must fail"

    # ADR 0006 (#439): every derivation kind has a key-completeness test in
    # its crate; a kind without one, or keyed by a formatted string, is a
    # rejected mutation. A kind only quoted in a comment is none.
    kind = (
        "impl DerivationKind for Scenes {\n    type Key = SceneKey;\n"
        "    fn precision(key: &SceneKey) -> Option<Precision> { Some(key.precision) }\n}\n"
    )
    tested = "KeyCompleteness::<Scenes, _>::new(key, print).check();\n"
    assert derivation_kind_violations({"c": {"src/a.rs": kind, "tests/k.rs": tested}}) == []
    assert derivation_kind_violations({"c": {"src/a.rs": kind + "#[cfg(test)]\n" + tested}}) == []
    assert derivation_kind_violations({"c": {"src/a.rs": kind}}) == [
        "c/src/a.rs: derivation kind `Scenes` has no key-completeness test "
        "(`KeyCompleteness::<Scenes, _>`) in its crate"
    ]
    # Another crate's test, a test only in a comment, or of a kind whose
    # name merely starts alike, holds nothing.
    assert derivation_kind_violations(
        {"c": {"src/a.rs": kind}, "d": {"tests/k.rs": tested}}
    ) == ["c/src/a.rs: derivation kind `Scenes` has no key-completeness test "
          "(`KeyCompleteness::<Scenes, _>`) in its crate"]
    assert derivation_kind_violations({"c": {"src/a.rs": kind + "// " + tested}})
    assert derivation_kind_violations(
        {"c": {"src/a.rs": kind, "tests/k.rs": "KeyCompleteness::<ScenesOld, _>::new(k, p);"}}
    )
    assert derivation_kind_violations(
        {"c": {"src/a.rs": "impl axioval_engine::DerivationKind for Scenes {}", "tests/k.rs": ""}}
    )
    assert derivation_kind_violations(
        {"c": {"src/a.rs": "impl DerivationKind for Named {\n    type Key = String;\n"
                           "    fn precision(_: &String) -> Option<Precision> { None }\n}\n"
                           "fn t() { KeyCompleteness::<Named, _>::new(k, p); }"}}
    ) == ["c/src/a.rs: derivation kind keyed by a formatted string (`type Key = String`); "
          "key it by its fields"]
    # #438: a kind states its precision class in its own impl; one stated
    # only in a comment, or by another kind's impl after it, is none.
    silent = "impl DerivationKind for Silent {\n    type Key = u8;\n}\n"
    silent_tested = "KeyCompleteness::<Silent, _>::new(key, print).check();\n"
    assert derivation_kind_violations({"c": {"src/a.rs": silent, "tests/k.rs": silent_tested}}) == [
        "c/src/a.rs: derivation kind `Silent` states no precision class (`fn precision`, #438)"
    ]
    assert derivation_kind_violations(
        {"c": {"src/a.rs": silent.replace("}", "    // fn precision(k: &u8)\n}") + kind,
               "tests/k.rs": silent_tested + tested}}
    ) == ["c/src/a.rs: derivation kind `Silent` states no precision class (`fn precision`, #438)"]
    # A kind in a test is the store's own fixture, not a derivation.
    assert derivation_kind_violations({"c": {"tests/k.rs": kind}}) == []
    # A doc comment's example is no kind either.
    assert derivation_kind_violations({"c": {"src/a.rs": "/// " + kind.replace("\n", "\n/// ")}}) == []

    vocabulary = '{"stems": ["StairRule", "free_floor_space"]}'
    stems = rule_stems(vocabulary)
    assert stems == {"stair", "free_floor_space"}
    assert service_seam_violations(
        "pub trait StairService {\n    fn resolve_stair(&self, plan: &StairPlanSpec) -> u8;\n}", stems
    ) == [
        "service `StairService::resolve_stair` takes rule plan `StairPlanSpec`",
        "service `StairService::resolve_stair` is named after rule `stair`",
    ]
    assert service_seam_violations(
        "pub trait FreeSpaceService {\n    fn free_floor_space(&self, o: ObjectId) -> u8;\n}", stems
    ) == ["service `FreeSpaceService::free_floor_space` is named after rule `free_floor_space`"]
    # Neutral evidence: parameterized by identity and geometry, not by a rule.
    assert not service_seam_violations(
        "pub trait FreeSpaceService {\n    fn largest_inscribed_circle(&self, o: ObjectId) -> u8;\n}",
        stems,
    )
    # ADR 0003: identity must come from a stable source id, not an arena index.
    assert arena_identity_violations(
        'ObjectId::new(source.clone(), entity.to_string())'
    ) == ["ObjectId::new"]
    # The real legacy sidecar shape: multi-line, field-qualified arena index.
    assert arena_identity_violations(
        "ObjectId::new(\n"
        "    SourceId::new(IFC_STEP_SYSTEM, entity.model_id.clone()).ok()?,\n"
        "    entity.entity.to_string(),\n"
        ")"
    ) == ["ObjectId::new"]
    assert arena_identity_violations("ObjectId::new(src, element_index.to_string())")
    assert arena_identity_violations("ObjectId::new(src, node_ref.0)")
    assert arena_identity_violations("ObjectId::new(src, slot as u32)")
    assert arena_identity_violations("ObjectId::new(src, item.index())")
    # A STEP entity id or GlobalId is a stable source identifier.
    assert not arena_identity_violations("ObjectId::new(source.clone(), id.to_string())")
    assert not arena_identity_violations("ObjectId::new(src, global_id.to_string())")
    assert not arena_identity_violations("// ObjectId::new(src, entity.to_string())")

    # Reference-only code is compiled with `parity-reference`, never kept in
    # every build with its warnings silenced: each such allowance is a
    # rejected mutation, however it is written.
    assert reference_allowance_violations(
        '#[cfg_attr(not(feature = "parity-reference"), allow(dead_code))]\nfn f() {}'
    ) == [
        "line 1: `parity-reference` switches an allowance of dead_code; compile the code "
        "with the feature or move it into the capability's reference.rs"
    ]
    assert reference_allowance_violations(
        "//! Stairs.\n\n"
        '#![cfg_attr(not(feature = "parity-reference"), allow(dead_code, unused_imports))]\n'
    ) == [
        "line 3: `parity-reference` switches an allowance of dead_code, unused_imports; "
        "compile the code with the feature or move it into the capability's reference.rs"
    ]
    assert reference_allowance_violations(
        "struct S {\n    #[cfg_attr(\n        not(feature = \"parity-reference\"),\n"
        "        expect(unused_variables)\n    )]\n    x: u8,\n}"
    )
    assert reference_allowance_violations(
        '#[cfg_attr(feature = "parity-reference", allow(clippy::x, unused))]\nfn f() {}'
    )
    # Gating the code itself, another lint, another condition, or the
    # attribute quoted in a comment is not an allowance of reference code.
    assert not reference_allowance_violations(
        '#[cfg(feature = "parity-reference")]\nfn f() {}\n'
        '#[cfg_attr(not(feature = "parity-reference"), allow(clippy::too_many_lines))]\n'
        "fn g() {}\n"
        "#[cfg_attr(test, allow(dead_code))]\nfn h() {}\n"
        '// #[cfg_attr(not(feature = "parity-reference"), allow(dead_code))]\n'
    )

    # A measure beside a stated limit, whichever side it is on and however it
    # is reached; two measures, a literal and a call into `limits` are not one.
    for bare in (
        "if gap.upper_metres() <= margins.wall_tolerance {}",
        "if measured.interval_metres().0 > reach {}",
        "Some(depth) if depth > self.penetration_tolerance => {}",
        "let open = *minimum > upper;",
        "|(lower, _)| lower\n < minimum",
    ):
        assert bare_limit_violations("x.rs", bare), bare
    for sound in (
        "if longer(measured.interval_metres(), reach) == Some(true) {}",
        "if first.lower_metres() > second.upper_metres() {}",
        "if lower > 0.0 {}",
        "// lower > maximum",
        "#[cfg(test)]\nmod tests { fn f() { lower > maximum; } }",
    ):
        assert not bare_limit_violations("x.rs", sound), sound
    assert not bare_limit_violations("templates/items.rs", "most < minimum")

    # A capability may name a rule -- policy belongs in `axioval-rules`.
    assert not service_seam_violations(
        "pub trait RuleCapability {\n    fn resolve_stair(&self, plan: &StairPlanSpec) -> u8;\n}", stems
    )

    # Core membership is derived, not listed: a new crate is guarded on arrival.
    root = Path(__file__).resolve().parents[1]
    derived = {name for name, _ in core_crates(root)}
    assert "axioval-export" in derived, derived
    assert "axioval-mcs" in derived, derived
    assert "axioval-engine" in derived, derived
    assert "axioval-ifc" not in derived, derived
    assert "axioval-cli" not in derived, derived
    assert "axioval-host-ifc-axiolid" not in derived, derived
    # The real tree joins the two sides in the host layer alone.
    for name, path in crate_manifests(root):
        joined = joined_sides((path / "Cargo.toml").read_text(encoding="utf-8"), "")
        assert bool(joined) == (name in HOST_CRATES), (name, joined)

    # Discovery is recursive and name-keyed: crates nested in category
    # directories are still found, and a core crate cannot escape the guard by
    # moving. A flat-glob implementation would return nothing here.
    discovered = {name for name, _ in crate_manifests(root)}
    assert "axioval-ifc" in discovered, discovered
    assert "axioval-engine" in discovered, discovered
    for name, path in crate_manifests(root):
        assert (path / "Cargo.toml").is_file(), (name, path)


    # --- regressions for reviewed bypasses (deleg_a59d2236, task 2) ---

    # 1. Unlisted verb prefix must not launder a rule-named method.
    for name in ("get_stair", "fetch_stair", "stair_lookup"):
        assert service_seam_violations(
            f"pub trait S Service {{\n    fn {name}(&self, o: ObjectId) -> u8;\n}}".replace(
                "S Service", "StairService"
            ),
            stems,
        ), name

    # 2. A brace inside a doc comment must not close the trait body early.
    assert service_seam_violations(
        "pub trait StairService {\n"
        "    /// e.g. HashMap::from([(\"k\", 1)]) }\n"
        "    fn resolve_stair(&self, plan: &StairPlanSpec) -> u8;\n}",
        stems,
    )

    # 3. A type alias must not hide the plan argument.
    assert service_seam_violations(
        "type StairArgs = StairPlanSpec;\n"
        "pub trait StairService {\n    fn evidence(&self, plan: &StairArgs) -> u8;\n}",
        stems,
    ) == ["service `StairService::evidence` takes rule plan `StairArgs`"]

    # 4. Generic parameters must not skip the method entirely.
    assert service_seam_violations(
        "pub trait StairService {\n"
        "    fn resolve_stair<T: Send>(&self, plan: &StairPlanSpec) -> T;\n}",
        stems,
    )

    # 5. Vocabulary schema drift must fail loudly, never silently disarm the gate.
    for broken in ('{"rules": []}', '{"stems": {}}', '{"stems": []}', '{"stems": [""]}', "[]"):
        try:
            rule_stems(broken)
        except ValueError:
            continue
        raise AssertionError(f"vocabulary drift accepted: {broken}")

    # The shipped vocabulary must itself bind: an empty or renamed file would
    # leave the seam gate inert while still reporting success.
    _shipped = rule_stems(
        (Path(__file__).resolve().parent / "rule_vocabulary.json").read_text(encoding="utf-8")
    )
    assert len(_shipped) >= 60, f"rule vocabulary shrank to {len(_shipped)} stems"

    # Neutral evidence with an incidental substring stays clean.
    assert not service_seam_violations(
        "pub trait FreeSpaceService {\n    fn staircase_free_area(&self, o: ObjectId) -> u8;\n}",
        {"stair"},
    )


    # ADR 0004: the real GeometryProvider shape. The provider decided the
    # verdict, so the rule layer had nothing portable to stand on.
    assert verdict_return_violations(
        "pub trait GeometryProvider {\n    fn resolve_stair(&self, plan: &StairPlanSpec) -> QueryOutcome<ResolvedStairFinding>;\n}"
    ) == [
        "service `GeometryProvider::resolve_stair` returns verdict `ResolvedStairFinding`",
    ]
    # A service that returns a measurement is exactly what ADR 0004 wants.
    assert not verdict_return_violations(
        "pub trait FreeSpaceService {\n    fn measure_free_area(&self, r: &FreeAreaRequest) -> Result<FreeAreaEvidence, E>;\n}"
    )
    # ADR 0004 ratchet: an unavailable source is not a violation (CI), but
    # a source over budget is. Proven against the real 23-method provider.
    assert not source_ratchet(None, 23)
    assert not source_ratchet(Path("/nonexistent/extraction/source"), 23)
    _real_source = extraction_source()
    if _real_source and (_real_source / "crates/rules/src/evidence/core/source.rs").is_file():
        assert not source_ratchet(_real_source, PLAN_METHOD_BUDGET)
        assert source_ratchet(_real_source, PLAN_METHOD_BUDGET - 1)



def private_terms() -> tuple[str, ...]:
    """Private party names that must never appear in tracked text, casefolded.

    Loaded from `private/forbidden-terms.json` (untracked) or the path in
    `AXIOVAL_FORBIDDEN_TERMS`. Returns empty when unavailable: a public clone
    genuinely cannot check for names it is not allowed to know, and failing the
    build there would make the repository unusable by contributors. The
    enforcing run is the maintainer's, where the file is present.
    """
    configured = os.environ.get("AXIOVAL_FORBIDDEN_TERMS", "").strip()
    path = Path(configured) if configured else Path(__file__).resolve().parents[1] / "private" / "forbidden-terms.json"
    if not path.is_file():
        return ()
    terms = json.loads(path.read_text(encoding="utf-8")).get("terms")
    if not isinstance(terms, list) or not terms:
        raise ValueError(f"{path}: `terms` must be a non-empty list")
    return tuple(term.casefold() for term in terms if isinstance(term, str) and term)


def tracked_files(root: Path) -> list[str]:
    """Files git actually tracks -- the exact set that reaches the public remote.

    Scanning the working tree instead would both miss nothing and check far too
    much (ignored `private/`, `target/`), so the tracked set is the only honest
    definition of "what we publish".
    """
    result = subprocess.run(
        ["git", "-C", str(root), "ls-files", "-z"],
        capture_output=True,
        text=True,
        check=True,
    )
    return [name for name in result.stdout.split("\0") if name]


def disclosure_violations(root: Path) -> list[str]:
    """Tracked files naming a private downstream party.

    The repository is public. A vendor name reaching `main` is disclosed the
    moment it is pushed and survives in history even after deletion, so this is
    checked on every run rather than at release time.
    """
    terms = private_terms()
    if not terms:
        return []
    failures: list[str] = []
    for name in tracked_files(root):
        path = root / name
        if not path.is_file() or path.is_symlink():
            continue
        try:
            body = path.read_text(encoding="utf-8").casefold()
        except (UnicodeDecodeError, OSError):
            continue
        if any(term in body for term in terms):
            failures.append(f"{name}: names a private downstream party")
    return failures


def extraction_source() -> Path | None:
    """Private downstream checkout the ADR 0004 ratchet guards, or `None`.

    Supplied via `AXIOVAL_EXTRACTION_SOURCE` so the path to a private consumer
    is never written into this public repository. Absent means "not available
    here" (the CI case), which is not a violation; the ratchet below is a
    regression guard on a source only maintainers can see.
    """
    configured = os.environ.get("AXIOVAL_EXTRACTION_SOURCE", "").strip()
    return Path(configured) if configured else None


def source_ratchet(source_root: Path | None, budget: int) -> list[str]:
    # Guard the extraction SOURCE against regression. ADR 0004 gates the
    # destination, but nothing stopped the downstream source growing a 24th
    # plan-shaped provider method. This is a one-way ratchet: the count
    # may fall as methods are decomposed, never rise.
    if source_root is None:
        return []
    provider = source_root / "crates/rules/src/evidence/core/source.rs"
    if not provider.is_file():
        return []
    found = len(PLAN_METHOD.findall(provider.read_text(encoding="utf-8")))
    if found > budget:
        return [
            f"plan-shaped provider methods rose to {found} (budget {budget}); "
            "ADR 0004 decomposes these into measurement plus policy"
        ]
    return []




# Composability (#225, #274): every measurement a capability takes is
# exposed as a registered measured value, call site by call site. The check
# lives in `measurement_gate.py`: service traits mark their measuring methods,
# and `scripts/measurement_ledger.json` maps each call site to the value that
# provides it or to a reviewed search kind.
CAPABILITY_ID = re.compile(r"fn id\(&self\) -> &'static str \{\s*\"(axioval:capability\.[a-z0-9-]+)\"")
CATALOGUED_ID = re.compile(r"^\s*id: \"(axioval:capability\.[a-z0-9-]+)\",", re.M)


# One tolerance, one definition (#272): a tolerance copied into a second
# module (a capability and the measured value reproducing it) drifts apart
# the day one copy changes. Every `const <NAME>: f64 = <value>;` in the
# engine crates whose name is a tolerance (`EPSILON`, `TOLERANCE`, `SLACK`,
# `EPS` as a word of it) is defined once per name and value; a second user
# imports the first or calls the function that applies it.
TOLERANCE_CONST = re.compile(r"\bconst\s+([A-Z][A-Z0-9_]*)\s*:\s*f64\s*=\s*([^;]+);")
TOLERANCE_NAME = re.compile(r"(?:^|_)(?:EPSILON|TOLERANCE|SLACK|EPS)(?:_|$)")


def tolerance_value(literal: str) -> str:
    """A constant's value, normalised so `1e-8`, `1.0e-8` and `1.0E-8_f64` agree."""
    text = re.sub(r"\s+|_", "", literal).removesuffix("f64")
    try:
        return repr(float(text))
    except ValueError:
        return text


def duplicated_tolerances(files: dict[str, str]) -> list[str]:
    """Tolerance constants defined more than once with one name and value."""
    defined: dict[tuple[str, str], list[str]] = {}
    for path, text in sorted(files.items()):
        for match in TOLERANCE_CONST.finditer(strip_noise(text)):
            name, value = match.group(1), tolerance_value(match.group(2))
            if TOLERANCE_NAME.search(name):
                defined.setdefault((name, value), []).append(path)
    if not defined:
        return ["no tolerance constant found in the engine crates; the duplicate check is inert"]
    return [
        f"tolerance `{name} = {value}` is defined {len(paths)} times "
        f"({', '.join(paths)}); define it once and share it"
        for (name, value), paths in sorted(defined.items())
        if len(paths) > 1
    ]


def catalogue_violations(files: dict[str, str], texts: str) -> list[str]:
    """Capabilities without catalogue labels and help."""
    catalogued = set(CATALOGUED_ID.findall(texts))
    failures: list[str] = []
    for path, text in sorted(files.items()):
        for capability in CAPABILITY_ID.findall(text):
            if capability not in catalogued:
                failures.append(
                    f"crates/engine/rules/src/{path}: capability `{capability}` has no "
                    "entry in catalogue_texts.rs"
                )
    return failures


# Complete keys (ADR 0006, #439): an input missing from a derivation's key
# hands one question's answer to another, the one way reuse can change a
# verdict. Every `DerivationKind` a crate's `src/` implements is named by a
# key-completeness test (`KeyCompleteness::<Kind`) somewhere in that crate,
# its unit tests or its `tests/`, and no kind is keyed by a formatted
# string. Every such kind states its precision class (#438: `fn precision`
# in its impl, `None` only for a kind that is not geometric), which its
# key-completeness test then has to change (`KeyCompleteness::precision`).
# Kinds of `tests/` are the store's own fixtures.
DERIVATION_KIND = re.compile(r"\bimpl\s+(?:[A-Za-z_]\w*::)*DerivationKind\s+for\s+([A-Za-z_]\w*)")
STATES_PRECISION = re.compile(r"\bfn\s+precision\s*\(")
FORMATTED_KEY = re.compile(
    r"\btype\s+Key\s*=\s*(String|&'static\s+str|Box<str>|Arc<str>|Rc<str>|Cow<[^>]*str>)\s*;"
)


def impl_body(scan: str, start: int) -> str:
    """The brace-matched body of the impl whose header ends at `start`."""
    open_brace = scan.find("{", start)
    if open_brace < 0:
        return ""
    depth, index = 1, open_brace + 1
    while index < len(scan) and depth:
        depth += {"{": 1, "}": -1}.get(scan[index], 0)
        index += 1
    return scan[open_brace + 1 : index - 1]


def derivation_kind_violations(crates: dict[str, dict[str, str]]) -> list[str]:
    """Derivation kinds without a key-completeness test, or keyed by a string.

    `crates` maps each crate's directory to its Rust files, by path relative
    to it (`src/…`, `tests/…`).
    """
    failures: list[str] = []
    for crate, files in sorted(crates.items()):
        scans = {path: strip_noise(text) for path, text in files.items()}
        everything = "\n".join(scans.values())
        for path, scan in sorted(scans.items()):
            if not path.startswith("src/"):
                continue
            for match in DERIVATION_KIND.finditer(scan):
                kind = match.group(1)
                if not STATES_PRECISION.search(impl_body(scan, match.end())):
                    failures.append(
                        f"{crate}/{path}: derivation kind `{kind}` states no precision class "
                        "(`fn precision`, #438)"
                    )
                if not re.search(rf"\bKeyCompleteness\s*::\s*<\s*{kind}\b", everything):
                    failures.append(
                        f"{crate}/{path}: derivation kind `{kind}` has no key-completeness test "
                        f"(`KeyCompleteness::<{kind}, _>`) in its crate"
                    )
            for match in FORMATTED_KEY.finditer(scan):
                failures.append(
                    f"{crate}/{path}: derivation kind keyed by a formatted string "
                    f"(`type Key = {match.group(1)}`); key it by its fields"
                )
    return failures


def derivation_kinds(root: Path) -> list[str]:
    """`derivation_kind_violations` over every crate, failing an inert scan."""
    crates = {
        crate_root.relative_to(root).as_posix(): {
            source.relative_to(crate_root).as_posix(): source.read_text(encoding="utf-8")
            for directory in ("src", "tests")
            for source in sorted((crate_root / directory).rglob("*.rs"))
        }
        for _, crate_root in crate_manifests(root)
    }
    kinds = sum(
        len(DERIVATION_KIND.findall(strip_noise(text)))
        for files in crates.values()
        for path, text in files.items()
        if path.startswith("src/")
    )
    if not kinds:
        return ["no derivation kind found in any crate; the key-completeness check is inert"]
    return derivation_kind_violations(crates)


def composability(root: Path) -> list[str]:
    rules = root / "crates" / "engine" / "rules" / "src"
    files = {
        source.relative_to(rules).as_posix(): source.read_text(encoding="utf-8")
        for source in sorted(rules.rglob("*.rs"))
    }
    failures = measurement_gate.check(root, [path for _, path in core_crates(root)])
    failures.extend(catalogue_violations(files, files.get("catalogue_texts.rs", "")))
    for path, text in files.items():
        # The parity references decide as the template does, by their tests.
        if path.rsplit("/", 1)[-1] != "reference.rs":
            failures.extend(
                f"crates/engine/rules/src/{path}: {detail}"
                for detail in bare_limit_violations(path, text)
            )
    unused = {
        f"{path}: {text}"
        for path, text in NOT_A_MEASURED_LIMIT
        if text not in " ".join(strip_noise(files.get(path, "")).split())
    }
    failures.extend(f"NOT_A_MEASURED_LIMIT names a comparison gone: {name}" for name in sorted(unused))
    engine = root / "crates" / "engine"
    failures.extend(
        duplicated_tolerances(
            {
                source.relative_to(root).as_posix(): source.read_text(encoding="utf-8")
                for source in sorted(engine.glob("*/src/**/*.rs"))
            }
        )
    )
    return failures


def check(root: Path) -> list[str]:
    failures: list[str] = []
    stems = rule_stems((root / "scripts" / "rule_vocabulary.json").read_text(encoding="utf-8"))
    for crate, crate_root in core_crates(root):
        manifest = crate_root / "Cargo.toml"
        permitted = PERMITTED_COUPLINGS.get(crate, frozenset())
        for dependency in manifest_violations(manifest.read_text(encoding="utf-8"), permitted):
            failures.append(f"{manifest.relative_to(root)}: forbidden dependency {dependency!r}")
        for source in sorted((crate_root / "src").rglob("*.rs")):
            text = source.read_text(encoding="utf-8")
            for pattern in source_violations(text, permitted):
                failures.append(f"{source.relative_to(root)}: forbidden source coupling matching {pattern!r}")
            for detail in service_seam_violations(text, stems):
                failures.append(f"{source.relative_to(root)}: {detail}")
            for detail in verdict_return_violations(text):
                failures.append(f"{source.relative_to(root)}: {detail}")
    # Every crate, adapters and the facade included: only the host layer
    # joins the IFC and the Axiolid side.
    for crate, crate_root in crate_manifests(root):
        manifest = crate_root / "Cargo.toml"
        for detail in joined_sides(manifest.read_text(encoding="utf-8"), crate):
            failures.append(f"{manifest.relative_to(root)}: {detail}")
        if crate in SIDELESS_ADAPTERS:
            for dependency in taken_sides(manifest.read_text(encoding="utf-8")):
                failures.append(
                    f"{manifest.relative_to(root)}: {crate} depends on no other adapter "
                    f"side, but takes {dependency!r} (SIDELESS_ADAPTERS)"
                )
    # The repository is public: a private party named in a tracked file is
    # disclosed the moment it is pushed, and deleting it later does not undo
    # the disclosure. Checked every run, not at release time.
    failures.extend(disclosure_violations(root))
    # ADR 0004 ratchet on the extraction SOURCE. The source is a private
    # downstream checkout, so its location is supplied by the environment and
    # is never named in this repository. Optional by design: the gate runs in
    # CI where the source is absent, and a missing source is not a violation --
    # but when present it must never grow a new plan-shaped provider method.
    # Budget falls as methods are decomposed.
    failures.extend(source_ratchet(extraction_source(), PLAN_METHOD_BUDGET))
    # ADR 0003 applies to every crate: adapters are exactly where identity is
    # minted, so exempting them would exempt the only code that can violate it.
    for source in sorted((root / "crates").rglob("src/**/*.rs")):
        for detail in arena_identity_violations(source.read_text(encoding="utf-8")):
            failures.append(
                f"{source.relative_to(root)}: ObjectId minted from arena index `{detail}`"
            )
    for source in sorted((root / "crates").rglob("*.rs")):
        for detail in reference_allowance_violations(source.read_text(encoding="utf-8")):
            failures.append(f"{source.relative_to(root)}: {detail}")
    for workflow in sorted((root / ".github" / "workflows").glob("*.yml")):
        for detail in workflow_violations(workflow.read_text(encoding="utf-8")):
            failures.append(f"{workflow.relative_to(root)}: {detail}")
    failures.extend(composability(root))
    failures.extend(derivation_kinds(root))
    return failures


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--self-test", action="store_true")
    args = parser.parse_args()
    if args.self_test:
        self_test()
    root = Path(__file__).resolve().parents[1]
    failures = check(root)
    if failures:
        print("architecture boundary violations:", file=sys.stderr)
        for failure in failures:
            print(f"- {failure}", file=sys.stderr)
        return 1
    print("architecture boundaries: ok")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
