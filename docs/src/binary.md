# Binary interchange format

A file format for passing rule packages, reports, tables and meshes between
applications: lossless for everything the JSON contracts carry, with parts
that are read on their own and meshes that are used in place. This page
specifies it completely, so that a reader can be written from it alone in
any language. `axioval-binary`
(`crates/packages/binary`) is the reference implementation; a second reader
in Python, written from this page with the standard library alone
(`crates/packages/binary/tests/reader.py`), is held to it by the tests.

```bash
axioval check --model building.ifc ... --binary check.axb            # write a result
axioval check ... --geometry --binary check.axb --binary-meshes      # with every meshed body
axioval report check.axb                                             # read the result in it
axioval binary read check.axb                                        # check and list a file
axioval binary to-json check.axb --out json/                         # as JSON again
axioval binary from-json --result result.json --out check.axb        # from JSON
axioval export --profile axioval-binary ... --out rules.axb          # rule packages
```

See [the command line](./cli.md#binary-interchange-files) for the options.
The file name extension is `.axb`. No media type is registered;
`application/octet-stream` applies.

## Overview

| Part | Content |
|---|---|
| Header | 32 bytes: magic number, version, section count, file length, checksums |
| Section table | 32 bytes for each section: kind, offset, length, checksum |
| Sections | CBOR documents and arrays of numbers, each at a multiple of 8 |

An application reads the header and the table, then only the sections it
needs: a report's summary without the report, or one mesh of thousands.

The words *must* and *refuse* are requirements on every reader and writer.
A reader that refuses a file reports an error and uses nothing of it. All
integers of the header, the table and the arrays are unsigned and
little-endian. Offsets count bytes from the start of the file. CRC-32 is the
common one of gzip, PNG and zlib: reflected polynomial `0xEDB88320`, initial
value and final XOR `0xFFFFFFFF` (`CRC-32("123456789") = 0xCBF43926`).

There is exactly one file for given contents: the order of everything, all
padding and every encoding are fixed below, and a reader refuses any other.
Two files with equal contents are equal byte for byte, and can be compared
and hashed as they are.

## Header

| Offset | Size | Field |
|---|---|---|
| 0 | 8 | Magic number `89 41 58 42 0D 0A 1A 0A` (`\x89AXB\r\n\x1a\n`) |
| 8 | 2 | Major version, `1` |
| 10 | 2 | Minor version, `0` |
| 12 | 4 | Number of sections *n* |
| 16 | 8 | Length of the whole file |
| 24 | 4 | CRC-32 of the section table, the bytes 32 to 32 + 32 *n* |
| 28 | 4 | CRC-32 of the bytes 0 to 28 |

A reader checks in this order: the magic number; the major version, which
it must know, because another one may lay out everything after it
differently; the header's checksum; that the length is that of the file; the
table's checksum.

## Section table

*n* entries follow the header, 32 bytes each:

| Offset | Size | Field |
|---|---|---|
| 0 | 4 | Kind |
| 4 | 4 | Ordinal |
| 8 | 8 | Offset of the section |
| 16 | 8 | Length of the section in bytes, without padding |
| 24 | 4 | CRC-32 of the section, without padding |
| 28 | 4 | Flags |

The kinds:

| Kind | Holds | Sections | Content |
|---|---|---|---|
| 1 | [Summary](#summary) | at most 1 | CBOR |
| 2 | [Report](#report) | at most 1 | CBOR |
| 3 | [Check record](#check-record) | at most 1 | CBOR |
| 4 | [Definition package](#rule-packages) | any | CBOR |
| 5 | [Ruleset](#rule-packages) | any | CBOR |
| 6 | [Tables](#tables) | at most 1 | CBOR |
| 7 | [Mesh list](#meshes) | at most 1 | CBOR |
| 8 | [Mesh positions](#meshes) | one a mesh | array |
| 9 | [Mesh triangles](#meshes) | one a mesh | array |

- Entries are ordered by kind, and those of one kind by ordinal; ordinals
  count from 0 without a gap.
- The first section starts right after the table, at 32 + 32 *n*. Every
  other one starts at the end of the one before it, rounded up to a multiple
  of 8. The file ends at the end of the last one, rounded up likewise (or,
  with no section, after the header). A section may be empty.
- The bytes a section is padded with are 0, and a reader checks them.
- Flags are 0 for the kinds above. Bit 0 (value 1) may be set only for a
  kind the table above does not have; see [Versions](#versions). All other
  bits are 0.

Every byte of a file is therefore under a checksum or required to be 0, and
no byte is left out of the table. A reader refuses an entry breaking any of
these rules. Checksums find damage, not forgery: where that matters, sign or
hash the file as a whole.

## Documents

A CBOR section holds one item in the *core deterministic encoding* of
RFC 8949, section 4.2.1, restricted to what JSON has. An item starts with
one byte: its major type in the upper three bits and, in the lower five,
the additional information *a*. The argument that belongs to it is *a*
itself below 24; the next 1, 2, 4 or 8 bytes, big-endian, for *a* = 24, 25,
26 or 27; and a reader refuses *a* above 27. An argument must be in its
shortest form: not in one byte when below 24, not in two when below 2⁸, not
in four when below 2¹⁶, not in eight when below 2³².

| Major type | Item | JSON |
|---|---|---|
| 0 | The integer that is the argument | integer |
| 1 | The integer −1 − argument; the argument is below 2⁶³ | integer |
| 3 | As many bytes of UTF-8 text as the argument states | string |
| 4 | As many items as the argument states | array |
| 5 | As many pairs of a key and a value as the argument states | object |
| 7 | By the first byte: `F4` false, `F5` true, `F6` null; `F9`, `FA`, `FB` an IEEE 754 number in the next 2, 4 or 8 bytes, big-endian | `false`, `true`, `null`, number |

Everything else is refused: byte strings (2), tags (6), other values of
major type 7, and indefinite lengths.

- **Integers** lie from −2⁶³ to 2⁶⁴ − 1. Read them as integers: a reader
  whose only number is a double rounds above 2⁵³.
- **Floating-point numbers** are finite; an infinity or a NaN is refused.
  Each is in the shortest of the three widths that gives the same value back
  bit for bit, `-0.0` included, and a longer one is refused. Read all as
  doubles. Every double survives exactly.
- **An integer is not a floating-point number**, even of the same value:
  `1` (`01`) and `1.0` (`F9 3C00`) are two values. Where a contract has a
  floating value, a whole amount is still written as one. JSON texts show
  the difference as `1` and `1.0`.
- **Keys** are text. They are in ascending bytewise order of their
  encodings, which puts a shorter key (in UTF-8 bytes) before a longer one,
  and keys of one length in bytewise order. No key is there twice.
- **Depth.** Arrays and maps nest at most 128 deep.
- Nothing follows the item.

The content of a document is the JSON contract of the same name, member for
member: the same names, the same texts for enumerations, dates and ids, and
members JSON leaves out are left out. There is no second schema. A document
becomes JSON, and JSON a document, by the table above.

### Members a reader does not know

A contract may gain an optional member in a later release. A reader that
decodes into its own types must not drop such a member in silence: it
refuses the document, naming the member. A reader that decodes generically,
into maps, may keep and pass on whatever is there. A member with a default
that a writer left out is read as that default.

The reference implementation decides this by writing what it read once more
and comparing: whatever was in the document must be in the result, unchanged.
So a document is also refused where it states a member in a form its contract
reads but does not write, such as an integer for a floating value.

## What the sections hold

### Summary

The counts of the report, written with every report and never without one:

| Member | Value |
|---|---|
| `outcomes` | `{"findings": …, "not_evaluated": …}`, all of the report's |
| `severities` | Findings by severity (`error`, `warning`, `info`), each there is |
| `reasons` | Not-evaluated outcomes by reason (`incomplete_evidence`, …), each there is |
| `rules` | For every rule id with an outcome or a rule summary, `{"findings": …, "not_evaluated": …}` |
| `tables` | The number of tables in the report |

All counts are integers. A reader of the whole file refuses one whose
summary is not that of its report; a reader of the summary alone trusts the
writer. A rule without findings has not necessarily passed: what was not
evaluated is counted beside them, and the report says which rules selected
nothing.

### Report

The report, as the member `report` of the JSON result `axioval check
--report` writes: [findings](./decisions.md#finding-identity), not-evaluated
outcomes, tables, rule summaries, stale decisions, resources and superseded
objects.

### Check record

A map of the other members of that JSON result (`integrity`, `objects`,
`geometry`, `sources`, …), belonging to the program that ran the check. It
needs a report, and has no member `report`. The JSON result is this map with
the report put back.

### Rule packages

One definition package or ruleset each, in the order the writer gives them:
the documents the [JSON Schemas](./json-schema.md) describe, each stating its
contract's version in `schemaVersion`. The table files a package names are
loaded into it when the command line writes one.

### Tables

An array of report tables that travel without a report, such as a takeoff,
each as in a report's `tables`.

### Meshes

A file with meshes has one mesh list, a document, and for the mesh at each
place *i* in the list one section of kind 8 and one of kind 9, both with
ordinal *i*. A file without meshes has none of the three. The list is an array of
maps:

| Member | Value |
|---|---|
| `object` | The object's identity, `{"source": {"system": …, "document": …}, "local_id": …}`, as in the report |
| `vertices` | Number of vertices, below 2³² |
| `triangles` | Number of triangles, below 2³² |
| `exactness` | `{"type": "exact"}`: the triangles are the shape. `{"type": "within", "deviation_metres": d}`: neither has a point farther than *d* (floating, at least 0) from the other. `{"type": "unstated"}`: the writer does not say, and a reader must not take the mesh for exact |
| `origin` | Three floating numbers: where the local frame of the positions starts, in model metres |
| `colour` | Optional. `rgb`, three floating numbers from 0 to 1, and `transparency`, optional, from 0 (opaque) to 1 |

The list is in ascending order of the identity (`system`, then `document`,
then `local_id`, each compared as UTF-8 bytes) and names no object twice.

- **Positions**: three little-endian IEEE 754 doubles for each vertex, *x*,
  *y* and *z* in metres, 24 bytes a vertex. A vertex is at `origin` plus
  position. All are finite.
- **Triangles**: three little-endian unsigned 32-bit integers for each
  triangle, 12 bytes a triangle, each the place of a vertex in the
  positions, counted from 0.

The sections are exactly as long as the list states, and every index is
below the number of vertices. Both start at a multiple of 8 in the file, so
where memory is mapped or read to such an address they can be used as they
are.

## Versions

A change that a reader of this version would misread takes a new major
version. A new minor version may add kinds of sections, and nothing else:

- A kind a reader does not know, with bit 0 of the flags set, may be passed
  over. The reader must say that the section was there, or keep it, and a
  program writing the contents on keeps it. The reference implementation
  keeps the bytes; the command line lists the section and ends with status 4.
- A kind it does not know, without the bit, makes it refuse the file.

The rule depends on the kind alone, never on the minor version stated. The
contracts change with their own versions, under the rule for [members not
known](#members-a-reader-does-not-know).

## Reading untrusted files

- Compare every count and length with the bytes that are there before
  allocating for it: an array of *n* items takes at least *n* bytes and a
  map of *n* pairs 2 *n*. The table's *n* entries take 32 *n* bytes.
- Compute offsets without overflow; those in the table are fixed by the
  lengths before them, so compare, do not trust.
- Bound what is left: `axioval-binary` accepts at most 2²¹ sections of 4 GiB
  each and 2²⁶ items a document, which its `Limits` change.

## Compression

There is none in the format: a compressed section could not be read in
place, and would have more than one encoding. Compress the file as a whole
where it is stored or sent, with `Content-Encoding: zstd` or `gzip` over
HTTP or as `.axb.zst`; offsets and checksums speak of the file as it is after
decompression. Documents repeat their member names and compress well.

## Example

A file holding a report without outcomes. All bytes are in hexadecimal:

```text
89 41 58 42 0D 0A 1A 0A  magic number
01 00 00 00              version 1.0
02 00 00 00              2 sections
C8 00 00 00 00 00 00 00  the file has 200 bytes
04 F4 F5 D7              CRC-32 of the table
57 A4 3E 5A              CRC-32 of the 28 bytes above
01 00 00 00 00 00 00 00  kind 1, the summary; ordinal 0
60 00 00 00 00 00 00 00    starts at 96
48 00 00 00 00 00 00 00    has 72 bytes
C2 68 D7 C3 00 00 00 00    CRC-32; no flags
02 00 00 00 00 00 00 00  kind 2, the report; ordinal 0
A8 00 00 00 00 00 00 00    starts at 168
1A 00 00 00 00 00 00 00    has 26 bytes
49 F8 AA 48 00 00 00 00    CRC-32; no flags
A5                       a map of 5 pairs
65 72 75 6C 65 73        "rules"
A0                         an empty map
66 74 61 62 6C 65 73     "tables"
00                         0
67 72 65 61 73 6F 6E 73  "reasons"
A0                         an empty map
68 6F 75 74 63 6F 6D 65 73  "outcomes"
A2                         a map of 2 pairs
68 66 69 6E 64 69 6E 67 73  "findings"
00                           0
6D 6E 6F 74 5F 65 76 61 6C 75 61 74 65 64  "not_evaluated"
00                           0
6A 73 65 76 65 72 69 74 69 65 73  "severities"
A0                         an empty map
A2                       a map of 2 pairs
68 66 69 6E 64 69 6E 67 73  "findings"
80                         an empty array
6D 6E 6F 74 5F 65 76 61 6C 75 61 74 65 64  "not_evaluated"
80                         an empty array
00 00 00 00 00 00        padding to 200
```

## Size and time

A report of 30,000 outcomes (half findings with two pieces of evidence each,
half not evaluated) and a mesh of 1,002,528 triangles and 502,681 vertices,
as `cargo bench -p axioval-binary` makes them:

| | Bytes | with `zstd -3` | Write | Read and check |
|---|---|---|---|---|
| Report, JSON as `--report` writes it | 22,819,246 | 726,238 | 36–51 ms | 45–65 ms |
| Report, JSON without white space | 15,184,231 | 655,328 | 19–20 ms | 29–30 ms |
| Report, binary | 13,356,272 | 646,615 | 18–22 ms | 46–58 ms |
| Its summary alone | | | | 0.01 ms |
| Mesh, JSON without white space | 51,813,686 | 9,085,121 | 73–74 ms | 102–103 ms |
| Mesh, binary | 24,094,992 | 8,250,452 | 10 ms | 5–6 ms |
| Mesh, binary, checked and used in place | | | | 0.8 ms |

The times are those of two runs on a machine that was also doing other work
(Intel Xeon w7-3565X), each the best of five; other runs there took up to
three times as long, so read them as proportions. A report is mostly text, which no
encoding shortens: the binary form of a whole report is a little smaller than
the tightest JSON and no faster to read. Part of that time is writing the
report again to make sure that no member was lost, which reading JSON does not
do. What is gained is the summary without the report, meshes, and one checked
file.

## In Rust

```rust,ignore
use axioval_binary::{Container, Contents};

// Everything, both ways.
let bytes = Contents { report: Some(report), ..Contents::default() }.to_bytes()?;
let contents = Contents::from_bytes(&bytes)?;

// One mesh of a large file, reading its header, its table, the mesh list
// and two arrays.
let container = Container::open(std::fs::File::open("check.axb")?)?;
let infos = container.meshes()?;
let place = infos.binary_search_by(|info| info.object.cmp(&wanted));
```

`Contents::of_result` takes a whole JSON result of `axioval check` apart and
`Container::result` puts it together. `BinaryProfile` is the [export
profile](./export.md) `axioval-binary`: it writes a ruleset with its
definition packages, a report, or takeoff tables, whole, so nothing is ever
refused or degraded. Classifications are concepts of the definition packages
and have no document of their own.

A host already depending on the facade takes the crate through its feature
`binary`, as `axioval::binary`.

The documents are written by `axioval-cbor` (`crates/codecs/cbor`), a
`serde` codec for the encoding above that reads nothing else: a
deterministic writer alone would leave two files for one content.
