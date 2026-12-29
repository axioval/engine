# A measurement the engine does not make

An example of [measurements you supply](../../src/supplied-measurements.md): the
hours of sunlight a window has on 17 January.

| File | What it is |
|---|---|
| `model.ifc` | four windows, two walls and a neighbour's building |
| `sunlight.py` | a small program, Python alone, that computes the hours from the model |
| `sunlight.json` | what it computed |
| `definitions.json` | the package declaring the measurement |
| `ruleset.json` | a rule: at least an hour and a half |

```sh
python3 sunlight.py model.ifc > sunlight.json
axioval check --model model.ifc --definitions definitions.json \
  --ruleset ruleset.json --measurements sunlight.json
```

| Window | Result | The rule |
|---|---|---|
| South window | 5.33 to 5.5 h | passes |
| North window | 0 h | fails |
| Window behind the neighbour | 1.42 to 1.58 h | not evaluated: 1.5 h lies between |
| Window without an opening | not measured | not evaluated, with the program's reason |

The program is an example, not a daylight calculation: it reads only what this
model holds and says in its header what it leaves out.
