# Kept measurements

A check spends nearly all its time measuring. What one check measured can serve
the next: of the same model, of one that changed since, with the same rules or
others, in the same process or another one. The result is that of a check without
it, byte for byte. [ADR 0008](./adr-0008.md) says how that is made sure of; this
page says how to use it and what to expect.

## On the command line

```sh
axioval check --geometry --model house.ifc --definitions definitions.json \
  --ruleset ruleset.json --keep house.kept
```

`--keep` names a file. It is made where there is none, every measurement is added
to it, and the next check with the same file reuses what still holds. One file can
serve any number of models and rulesets. `--keep-limit` bounds it (`1G` unless
given): past it, what was read longest ago is left out. `--timings` ends with how
many measurements were reused and which were taken.

**The file is as confidential as the models.** It holds distances, outlines and
places of their objects and the objects' ids. Do not pass it on where you would not
pass on the model.

It may be deleted at any time; the next check then takes longer. A file of another
version of the program is begun anew, since that version may measure otherwise.
Whatever is damaged or cut off is measured again. A file that is none of the kind is
refused and left as it is.

## In a host

```rust,ignore
let kept = KeptMeasurements::in_file(Path::new("house.kept"), 1 << 30)?;
let mark = kept.mark();
let report = Runtime::new(registry).with_kept_measurements(kept.clone())
    .run_session(&session, plan)?;
for answer in kept.answers_since(mark) { /* what the check asked */ }
kept.save()?;
```

`KeptMeasurements::new` keeps them in memory alone. Several processes may use one
file at once. `absorb` adds what another file holds, such as one from another
machine.

### Reading what was measured

`answers_since` lists the questions the checks since a mark asked, each with

- the service, the question and the request in words, and the objects it names;
- the numbers of the answer, each between two bounds with its unit, or why there is
  none;
- the evidence, and the objects it was measured from;
- the answer itself, by its type.

**It holds what rules asked for and nothing else.** A way no rule asked about is not
in it, and that says nothing about the way. The answers go with the revision that was
checked, so set a mark before each check and read them after it. Nothing is measured
for the list.

[`crates/apps/cli/examples/clear_widths.rs`](https://github.com/axioval/engine/blob/main/crates/apps/cli/examples/clear_widths.rs)
is a small host that lists the clear widths of a model's ways this way.

`KeptExport` writes one number of such answers, such as the width of each way, as a
file of [measurements you supply](./supplied-measurements.md), which another check or
another program can read. It takes answers about one object each, and refuses two
different answers about one object: the caller chooses by what was asked. A supplied
value is never exact, whatever it was when it was measured.

## How the file is made

It is a log of entries, each with a digest of its own. An entry never changes: its
key names the question with every parameter, the version of the program and of the
geometry kernels, and it carries the digest of everything it was measured from. So
nothing has to be updated, only added.

Objects, digests, lists and names are written once by each process and named by
number after that. An answer is read when it is asked for, so opening a file reads
the keys alone. Answers from 2 KB on are deflated.

The rest of this page answers the questions that were open before the form was
chosen ([#699](https://github.com/axioval/engine/issues/699)), with measurements on
two public houses of 2.4 MB (290 bodies, "Duplex") and 2.6 MB (107 bodies with
exact boundaries, "FZK-Haus"). The rules are the public parity rulesets, 250 rules
in 17 rulesets, on one thread of a busy machine: read the seconds as orders of
magnitude, the counts are exact.

### What it saves, and what stays

Every ruleset in a process of its own, one after the other:

| | Duplex | FZK-Haus |
|---|---:|---:|
| without a file | 217 s | 192 s |
| the first time with one | 215 s | 183 s |
| again | 64 s | 119 s |
| measurements taken, reused again | 27,752, all | 2,757, all |
| the file | 26.6 MB | 2.4 MB |

Every report was the same in all three. On Duplex the 17 checks again took 31 s to mesh
the bodies, 10 s to read and parse the model and 17 s to judge the rules. That is the
floor: a process begins with the model, and [the bodies a host
keeps](./performance.md#preparing-bodies) are kept in memory alone. FZK-Haus has exact
boundaries to build, 7 s in each of its processes, so more of it stays.

### How it grows

The rules that measure anything (113 and 97 of the 250), each in a process of its own,
in random orders with one file. The share of the questions of a rule that no rule
before it had asked, by tenths of the order:

| | 1st | 2nd | 3rd | 4th | 5th | 6th | 7th | 8th | 9th | 10th |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| Duplex, 5 orders | 99 % | 95 % | 94 % | 89 % | 91 % | 84 % | 89 % | 84 % | 87 % | 84 % |
| FZK-Haus, 3 orders | 98 % | 98 % | 90 % | 82 % | 79 % | 75 % | 40 % | 39 % | 72 % | 57 % |

These rules were written to exercise different functions, so they ask little in
common. Rules of one subject overlap far more: eight checks on protection against
falls ask only 29 % different questions. By question it differs as much. Of one
object alone, much is asked again: a footprint, a centre, a facade's area or the
farthest place in a room is new in 33 to 48 % of the cases. A place for a shape or a
distance between two objects is nearly always new.

Over revisions of a model a file pays much more. With all rulesets after each of 16
random edits of ten public models, 6 to 19 % of the questions were measured again, and
about 40 % on two models of a few dozen questions.

### Questions that run out

A distance, a width or an area is asked without the limit it is held to, so one answer
serves every limit. What has to fit somewhere is asked with its size: each new size
is a new question, and those never run out.
[A changed limit](./adr-0008.md#a-changed-limit) says which are which.

### What is worth keeping

| Question | Measuring one | Keeping it | Reusing it |
|---|---:|---:|---:|
| the edges of a building's guards | 5 to 14 s | 15 ms to 1.3 s | |
| a storey's walkable surfaces | 0.3 to 1.3 s | 1 to 15 ms | |
| the farthest place in a room | 210 to 330 ms | 0.6 to 2.8 ms | 0.4 to 3 ms |
| a place for a shape | 40 to 70 ms | 0.2 to 0.8 ms | 0.1 ms |
| a distance | 0.4 to 5.6 ms | 0.04 to 0.08 ms | 0.02 to 0.09 ms |
| a clearance at a door | 0.3 ms | 0.5 ms | |

Keeping all of Duplex's answers took 7.6 s of 229 s measuring, and reusing 3,500 of
them 1 s. A few questions cost as much to keep as to measure, all together less than
half a second. So there is no rule by cost: which answers are kept is decided by
[question](./adr-0008.md#what-is-covered), with the reasons there.

### Size

| Question | Answers on Duplex | Bytes each |
|---|---:|---:|
| distances | 12,043 | 791 |
| views | 4,074 | 1,020 |
| spans in plan | 3,343 | 662 |
| clashes | 1,611 | 1,204 |
| guards' edges | 2 | 1.7 MB (25 MB before deflating) |

The objects, digests, lists and names all of them refer to take 1.4 MB. Three things
were compared before the form was settled:

- **Names once for each process** instead of once for each answer: necessary. Without it
  every answer would carry the ids and digests of all it read.
- **Deflating each answer**: 78 MB came to 27 MB, nearly all of it in the guards. Below
  2 KB it saves little, since what repeats stands in other answers.
- **Deflating the file as a whole** would leave a third of it, and nothing could be
  added to it or read by itself any more. Whoever stores such a file away can still
  compress it.

A general format, or columns for each type of answer, would save part of that third and
need a description of each of some 70 types beside the code. The fields are written in
the order the type states them, from the same list the renaming of objects uses.

### Interrupted, damaged, merged

Answers are written whenever 256 KB of them have gathered, whole entries at a time under
a lock on the file, so a check that is stopped keeps what it paid for but the last of
them. A torn end is cut off when the file is next opened. Each answer is held to its
digest when it is read. Tests cut a file and change a byte of it at every seventh place:
each time what is read is what was written, or it is measured again.

Two files can be joined: the entries of one are added to the other, but those that rest
on the same as one already there.
