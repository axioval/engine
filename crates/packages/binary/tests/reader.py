#!/usr/bin/env python3
"""An independent reader of the axioval binary interchange format.

Written from docs/src/binary.md alone, with the standard library alone, to
prove that the page is enough to write one: it shares nothing with the Rust
crates and accepts and refuses the same files. `tests/independent.rs` runs it.

    reader.py FILE          the file as one JSON document on stdout
    reader.py --verdicts    for each file on stdin (its length as eight bytes,
                            little-endian, then its bytes) one line: `ok`, or
                            `refused: ` and why; meshes and documents are
                            checked as far as the encoding goes
"""

import json
import math
import struct
import sys
import zlib

MAGIC = b"\x89AXB\r\n\x1a\n"
MAX_DEPTH = 128
SUMMARY, REPORT, CHECK, DEFINITIONS, RULESET, TABLES, MESHES, POSITIONS, TRIANGLES = range(1, 10)
NAMES = {
    SUMMARY: "summary",
    REPORT: "report",
    CHECK: "check",
    DEFINITIONS: "definitions",
    RULESET: "rulesets",
    TABLES: "tables",
    MESHES: "meshes",
}
REPEATED = {DEFINITIONS, RULESET, POSITIONS, TRIANGLES}


class Refused(Exception):
    pass


def require(condition, why):
    if not condition:
        raise Refused(why)


def shortest(value):
    """The widths' initial byte for the shortest form of a finite number."""
    for initial, form in ((0xF9, ">e"), (0xFA, ">f")):
        try:
            packed = struct.pack(form, value)
        except OverflowError:
            continue
        if struct.pack(">d", struct.unpack(form, packed)[0]) == struct.pack(">d", value):
            return initial
    return 0xFB


class Cbor:
    def __init__(self, data):
        self.data = data
        self.at = 0

    def take(self, count):
        require(count <= len(self.data) - self.at, "the document ends early")
        self.at += count
        return self.data[self.at - count : self.at]

    def argument(self, initial):
        short = initial & 0x1F
        if short < 24:
            return short
        require(short < 28, "an initial byte without a meaning")
        width = 1 << (short - 24)
        value = int.from_bytes(self.take(width), "big")
        least = 24 if width == 1 else 1 << (4 * width)
        require(value >= least, "a number longer than it needs to be")
        return value

    def item(self, depth=0):
        initial = self.take(1)[0]
        major = initial >> 5
        if major == 0:
            return self.argument(initial)
        if major == 1:
            value = self.argument(initial)
            require(value < 1 << 63, "an integer below -2^63")
            return -1 - value
        if major == 3:
            try:
                return self.take(self.argument(initial)).decode("utf-8")
            except UnicodeDecodeError:
                raise Refused("text is not UTF-8") from None
        if major == 4:
            count = self.argument(initial)
            require(depth < MAX_DEPTH, "nested too deep")
            require(count <= len(self.data) - self.at, "an array longer than the document")
            return [self.item(depth + 1) for _ in range(count)]
        if major == 5:
            count = self.argument(initial)
            require(depth < MAX_DEPTH, "nested too deep")
            require(2 * count <= len(self.data) - self.at, "a map longer than the document")
            result, last = {}, None
            for _ in range(count):
                start = self.at
                key = self.item(depth + 1)
                require(isinstance(key, str), "a key is not text")
                encoded = self.data[start : self.at]
                require(last is None or last < encoded, "keys are out of order or repeated")
                last = encoded
                result[key] = self.item(depth + 1)
            return result
        if initial in (0xF4, 0xF5):
            return initial == 0xF5
        if initial == 0xF6:
            return None
        forms = {0xF9: ">e", 0xFA: ">f", 0xFB: ">d"}
        require(initial in forms, "an item the format does not use")
        form = forms[initial]
        value = struct.unpack(form, self.take(struct.calcsize(form)))[0]
        require(math.isfinite(value), "a number is not finite")
        require(shortest(value) == initial, "a number longer than it needs to be")
        return value


def decode(data):
    cbor = Cbor(data)
    value = cbor.item()
    require(cbor.at == len(data), "bytes follow the value")
    return value


def sections(data):
    """Every section as (kind, ordinal, bytes), the framing checked."""
    require(data[:8] == MAGIC, "not this format")
    require(len(data) >= 32, "the file ends inside its header")
    major, minor, count, length, table_crc, header_crc = struct.unpack("<HHIQII", data[8:32])
    require(major == 1, f"format version {major}.{minor}")
    require(zlib.crc32(data[:28]) == header_crc, "the header is damaged")
    require(length == len(data), "the file is cut or added to")
    table = data[32 : 32 + 32 * count]
    require(len(table) == 32 * count, "the table runs past the end")
    require(zlib.crc32(table) == table_crc, "the table is damaged")
    result, at, last = [], 32 + 32 * count, (0, -1)
    for entry in struct.iter_unpack("<IIQQII", table):
        kind, ordinal, offset, size, crc, flags = entry
        same = result and kind == last[0]
        require(not result or kind >= last[0], "kinds are out of order")
        require(ordinal == (last[1] + 1 if same else 0), "ordinals are not from 0 up")
        known = SUMMARY <= kind <= TRIANGLES
        require(known or flags & 1, f"a section of kind {kind} that must not be skipped")
        require(flags == (0 if known else 1), "flags without a meaning")
        require(not known or kind in REPEATED or ordinal == 0, "a single section repeated")
        require(offset == at, "a section does not start where the last one ends")
        end = offset + size
        at = (end + 7) // 8 * 8
        require(at <= len(data), "a section runs past the end")
        body = data[offset:end]
        require(zlib.crc32(body) == crc, "a section is damaged")
        require(not any(data[end:at]), "padding is not zero")
        result.append((kind, ordinal, body))
        last = (kind, ordinal)
    require(at == len(data), "bytes follow the last section")
    return result


def meshes(infos, positions, triangles):
    require(len(infos) == len(positions) == len(triangles), "meshes differ in number")
    result, last = [], None
    for info, vertices, faces in zip(infos, positions, triangles):
        source = info["object"]["source"]
        key = tuple(
            text.encode() for text in (source["system"], source["document"], info["object"]["local_id"])
        )
        require(last is None or last < key, "meshes are out of order")
        last = key
        require(len(vertices) == 24 * info["vertices"], "a wrong number of vertices")
        require(len(faces) == 12 * info["triangles"], "a wrong number of triangles")
        rows = list(struct.iter_unpack("<3d", vertices))
        require(all(math.isfinite(c) for row in rows for c in row), "a position is not finite")
        corners = list(struct.iter_unpack("<3I", faces))
        require(all(i < len(rows) for face in corners for i in face), "a vertex that is not there")
        result.append({**info, "vertices": rows, "triangles": corners})
    return result


def read(data):
    result, arrays, unknown = {}, {POSITIONS: [], TRIANGLES: []}, []
    for kind, ordinal, body in sections(data):
        if kind in arrays:
            arrays[kind].append(body)
        elif kind not in NAMES:
            unknown.append(kind)
        elif kind in REPEATED:
            result.setdefault(NAMES[kind], []).append(decode(body))
        else:
            result[NAMES[kind]] = decode(body)
    require(("summary" in result) == ("report" in result), "a summary and a report go together")
    require("check" not in result or "report" in result, "a check record needs its report")
    if "meshes" in result or any(arrays.values()):
        require("meshes" in result, "meshes without a list")
        result["meshes"] = meshes(result["meshes"], arrays[POSITIONS], arrays[TRIANGLES])
    if unknown:
        result["unknown"] = unknown
    return result


def verdict(data):
    try:
        for kind, _, body in sections(data):
            if kind in NAMES:
                decode(body)
    except Refused as why:
        return f"refused: {why}"
    return "ok"


def main(argument):
    if argument != "--verdicts":
        with open(argument, "rb") as file:
            json.dump(read(file.read()), sys.stdout, allow_nan=False)
        return
    while length := sys.stdin.buffer.read(8):
        print(verdict(sys.stdin.buffer.read(int.from_bytes(length, "little"))))


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    try:
        main(sys.argv[1])
    except Refused as why:
        sys.exit(f"refused: {why}")
