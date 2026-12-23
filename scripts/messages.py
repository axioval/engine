#!/usr/bin/env python3
"""Convert `format!` texts that reach a report to `message!`.

Usage:
  scripts/messages.py [FILE...]          convert the files, or every crate
                                         with a message catalogue
  scripts/messages.py --check [FILE...]  only print what would change

A finding, a refusal and an error a report may show are worded with
`message!`, which names every value, so the text keeps its code and
arguments (docs/src/adr-0007.md, docs/src/contributing.md). This script does
the mechanical part after a rebase or for new code:

  format!("{} is {x}", a.b())      message!("{b} is {x}", b = a.b(), x)
  write!(f, "{x} m", ..)           write!(f, "{}", message!("{x} m", x))
  #[error("no {0}")]               #[error("{}", message!("no {value}", value = _0))]
  parts.join(", ")                 parts.listed(", ")

It takes a literal holding a placeholder and a space, or a separator holding
a space, for a message's; tests, the parity references and the literals of
crates/apps/cli/tests/messages/not-messages.json are left alone. Nothing it
has converted before changes again. Review the names it chose. Then run

  cargo fmt --all
  AXIOVAL_BLESS=1 cargo test -p axioval-cli --test messages

which gives each new text a code and names those without a German text.
"""

from __future__ import annotations

import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
NOT_MESSAGES = ROOT / "crates/apps/cli/tests/messages/not-messages.json"
# As `NO_MESSAGES` of crates/apps/cli/tests/messages.rs.
SKIPPED = (
    "/tests/",
    "/tests.rs",
    "/reference.rs",
    "/reference/",
    "/parity.rs",
    "/derivation/key.rs",
    "/catalogue_texts.rs",
    "/catalogue.rs",
    "/blocks.rs",
    "/schema.rs",
    "/wording.rs",
    "/measured/registry.rs",
    "/measured/members",
    "ir/src/measured/domain.rs",
)
# Converted by hand, for most of their texts are no message.
BY_HAND = ("/packages/ids/src/", "/apps/cli/src/")
TOKEN = re.compile(
    r"//[^\n]*"
    r"|/\*.*?\*/"
    r"|(?<![A-Za-z0-9_])b?r(?P<hashes>#*)\".*?\"(?P=hashes)"
    r'|"(?:\\.|[^"\\])*"'
    r"|'(?:\\[^']+|\\'|[^'\\])'",
    re.S,
)
PLACEHOLDER = re.compile(r"\{\{|\}\}|\\u\{[^}]*\}|\\.|\{([^{}]*)\}", re.S)
CALL = re.compile(r"(?<!\w)(format|write)!\(|#\[error\(")
JOIN = re.compile(r"\.join\(")
CONDITIONAL = re.compile(r"#\[cfg\((?:test|any\(test|all\(test|feature = )")
KEYWORDS = set(
    "as async await box break const continue crate do dyn else enum extern false final fn for gen if"
    " impl in let loop macro match mod move mut override priv pub ref return self static struct super"
    " trait true try type typeof unsafe unsized use virtual where while yield abstract become".split()
)
# Names that say nothing of the value they name.
PLAIN = set(
    "abs as_deref as_ref as_str clone collect count default display first format get into iter last"
    " len listed local_id map map_or map_or_else max message min new round shown sum to_degrees"
    " to_owned to_string unwrap unwrap_or unwrap_or_default".split()
)


def masked(source: str) -> str:
    """`source` with every literal and comment blanked, its length kept."""
    return TOKEN.sub(lambda token: re.sub(r"[^\n]", " ", token.group()), source)


def closing(code: str, opening: int) -> int:
    """Where the bracket opened at `opening` closes."""
    depth = 0
    for at in range(opening, len(code)):
        if code[at] in "([{":
            depth += 1
        elif code[at] in ")]}":
            depth -= 1
            if depth == 0:
                return at
    raise ValueError("unbalanced brackets")


def left_out(code: str) -> list[tuple[int, int]]:
    """The items compiled only for tests or the parity references."""
    spans = []
    for attribute in CONDITIONAL.finditer(code):
        at, depth = closing(code, attribute.start() + 1) + 1, 0
        while at < len(code):
            char = code[at]
            if code.startswith("#[", at):
                at = closing(code, at + 1)
            elif char in "([<":
                depth += 1
            elif char in ")]" or (char == ">" and code[at - 1] not in "-="):
                depth -= 1
                if depth < 0:
                    break
            elif depth == 0 and char == "{":
                spans.append((attribute.start(), closing(code, at)))
                break
            elif depth == 0 and char in ",;}":
                break
            at += 1
    return spans


def arguments(source: str, code: str) -> list[str]:
    """The arguments of a call, cut at its top-level commas."""
    parts, depth, start = [], 0, 0
    for at, char in enumerate(code):
        if char in "([{":
            depth += 1
        elif char in ")]}":
            depth -= 1
        elif char == "," and depth == 0:
            parts.append(source[start:at].strip())
            start = at + 1
    parts.append(source[start:].strip())
    return [part for part in parts if part]


def named(value: str, taken: set[str]) -> str:
    """A name for `value`: the last word of it that says something."""
    words = [
        word
        for word in re.findall(r"(?<![A-Za-z0-9_])[a-z_][a-z0-9_]*(?![A-Za-z0-9_])", masked(value))
        if word not in KEYWORDS and word.strip("_") and not re.fullmatch(r"_\d+", word)
    ]
    telling = [word for word in words if word not in PLAIN and len(word) > 1]
    base = (telling or words or ["value"])[-1].strip("_")
    name, count = base, 2
    while name in taken or name in KEYWORDS:
        name, count = f"{base}_{count}", count + 1
    return name


def message(parts: list[str], fields: bool) -> str:
    """The `message!` of a call's pattern and values; `fields` for an
    `#[error]`, whose values are the variant's."""
    pattern = re.sub(r"\\\n\s*", "", parts[0])
    known: dict[str, str] = {}
    listed: list[str] = []
    for part in parts[1:]:
        if fields:
            part = re.sub(r"(?<![\w)\]])\.(?=(\d*))", lambda dot: "_" if dot[1] else "", part)
        stated = re.match(r"([a-z_]\w*)\s*=(?!=)\s*(.*)", part, re.S)
        if stated:
            known[stated[1]] = stated[2]
        else:
            listed.append(part)
    taken = set(known)
    for hole in PLACEHOLDER.finditer(pattern):
        if hole[1] and not hole[1][0].isdigit():
            taken.add(hole[1].split(":")[0])
    values: dict[str, str] = {}
    names: dict[tuple[int, str], str] = {}
    read: set[int] = set()
    position = 0

    def placeholder(hole: re.Match[str]) -> str:
        nonlocal position
        if hole[1] is None:
            return hole[0]
        name, _, spec = hole[1].partition(":")
        if "$" in spec or "*" in spec:
            raise ValueError(f"write the width of `{hole[0]}` by hand")
        written = bool(spec) and not re.fullmatch(r"\.\d+", spec)
        if name == "" or name.isdigit():
            if fields and name and listed:
                raise ValueError(f"name the field of `{hole[0]}` by hand")
            index = int(name) if name else position
            position += name == ""
            read.add(index)
            value = f"_{index}" if fields and index >= len(listed) else listed[index]
            key = (index, spec if written else "")
            if key not in names:
                names[key] = named(value, taken)
                taken.add(names[key])
            name = names[key]
        else:
            value = known.get(name, name)
        if written:
            value, spec = f'format!("{{:{spec}}}", {value})', ""
        values.setdefault(name, value)
        return "{" + name + (f":{spec}" if spec else "") + "}"

    pattern = PLACEHOLDER.sub(placeholder, pattern)
    if not fields and read != set(range(len(listed))):
        raise ValueError("a value is not shown")
    stated = [name if name == value else f"{name} = {value}" for name, value in values.items()]
    return f"message!({', '.join([pattern, *stated])})"


def convert(source: str, not_messages: set[str], home: str) -> tuple[str, list[tuple[int, str]]]:
    """`source` converted, `home` being how it names `axioval_ir`, and each
    change, or what it left and why, by line."""
    code = masked(source)
    spans = left_out(code)
    told: list[tuple[int, str]] = []

    def put(start: int, end: int, text: str) -> None:
        nonlocal source, code
        source = source[:start] + text + source[end:]
        code = code[:start] + masked(text) + code[end:]

    def kept(at: int) -> bool:
        return any(start <= at < end for start, end in spans)

    listed = False
    for call in reversed(list(JOIN.finditer(code))):
        end = closing(code, call.end() - 1)
        separator = source[call.end() : end].strip()
        if not kept(call.start()) and re.fullmatch(r'"[^"\\]* [^"\\]*"', separator):
            told.append((source.count("\n", 0, call.start()) + 1, f".listed({separator})"))
            put(call.start(), call.end(), ".listed(")
            listed = True
    if listed and "wording::Listed" not in source:
        first = re.search(r"^(?:#\[[^\n]*\]\n)*use ", source, re.M)
        at = first.start() if first else 0
        put(at, at, f"use {home}::wording::Listed as _;\n")
    spans = left_out(code)
    for call in reversed(list(CALL.finditer(code))):
        if kept(call.start()):
            continue
        end = closing(code, call.end() - 1)
        parts = arguments(source[call.end() : end], code[call.end() : end])
        target = parts.pop(0) if call[1] == "write" and parts else None
        if not parts or not parts[0].startswith('"'):
            continue
        text = re.sub(r"\\\n\s*", "", parts[0])[1:-1]
        if " " not in text or not any(hole[1] is not None for hole in PLACEHOLDER.finditer(text)):
            continue
        if re.sub(r"(\{\w+):\.\d+\}", r"\1}", text.replace('\\"', '"')) in not_messages:
            continue
        line = source.count("\n", 0, call.start()) + 1
        try:
            worded = message(parts, call[1] is None)
        except (ValueError, IndexError) as why:
            told.append((line, f"LEFT ({why}): {parts[0][:70]}"))
            continue
        told.append((line, worded[:100].replace("\n", " ")))
        if call[1] == "write":
            worded = f'write!({target}, "{{}}", {worded})'
        elif call[1] is None:
            worded = f'#[error("{{}}", {worded})'
        put(call.start(), end + 1, worded)
    return source, sorted(told)


def catalogued() -> list[Path]:
    """The sources of every crate with a message catalogue."""
    files: list[Path] = []
    for catalogue in sorted((ROOT / "crates").rglob("messages/en.json")):
        files.extend(sorted((catalogue.parent.parent / "src").rglob("*.rs")))
    return files


def main(argv: list[str]) -> int:
    if any(argument in ("-h", "--help") for argument in argv):
        print(__doc__)
        return 0
    check = "--check" in argv
    files = [Path(argument).resolve() for argument in argv if argument != "--check"]
    not_messages = set(json.loads(NOT_MESSAGES.read_text(encoding="utf-8")))
    changes = 0
    for path in files or catalogued():
        if any(part in path.as_posix() for part in (*SKIPPED, *BY_HAND)):
            continue
        source = path.read_text(encoding="utf-8")
        home = "crate" if "contracts/ir/src" in path.as_posix() else "axioval_ir"
        converted, told = convert(source, not_messages, home)
        shown = path.relative_to(ROOT) if path.is_relative_to(ROOT) else path
        for line, what in told:
            print(f"{shown}:{line}: {what}")
        changes += len(told)
        if converted != source and not check:
            path.write_text(converted, encoding="utf-8")
    print(f"{changes} text(s) {'to convert' if check else 'converted or left'}")
    return 1 if check and changes else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
