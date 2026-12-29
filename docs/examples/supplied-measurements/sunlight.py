#!/usr/bin/env python3
"""Hours of direct sunlight on each window of an IFC file: an example of a
program that supplies a measurement the engine does not make.

    python3 sunlight.py model.ifc --day 01-17 > sunlight.json

The engine never runs this. It reads the file written, and a rule reads the
results from it (see README.md).

It is as simple as an example may be. The sun follows Cooper's formula for the
declination in solar time; the ground is flat. A window looks against the y
axis of its placement, and only walls and proxies extruded from a rectangle
stand in the light. What it cannot tell, it says: a window that fills no
opening is not measured. The light is looked at every five minutes, so each time
it comes or goes is known only that closely, and the result is an interval.
"""

import argparse
import datetime
import hashlib
import json
import math
import re
import sys
from pathlib import Path

VERSION = "1.0.0"
STEP_MINUTES = 5
MEASUREMENT = "axioval:example.sunlight-hours"


# The IFC file ----------------------------------------------------------------


def records(text):
    """The entities of a STEP file: their type and their raw arguments."""
    found = {}
    for number, kind, rest in re.findall(r"#(\d+)\s*=\s*([A-Z0-9]+)\s*\((.*?)\)\s*;", text, re.S):
        found[int(number)] = (kind, split(rest))
    return found


def split(text):
    """The arguments of one entity, lists as lists, references as numbers."""
    tokens = iter(re.findall(r"'(?:[^']|'')*'|[(),]|[^(),]+", text))

    def items():
        out, current = [], None
        for token in tokens:
            token = token.strip()
            if token == "(":
                current = items()
            elif token in ")," :
                out.append(current)
                current = None
                if token == ")":
                    return out
            elif token:
                current = value(token)
        out.append(current)
        return out

    return items()


def value(token):
    if token.startswith("#"):
        return Reference(token[1:])
    if token.startswith("'"):
        return token[1:-1]
    try:
        return float(token)
    except ValueError:
        return None


class Reference(int):
    """The number of another entity."""


class Model:
    def __init__(self, text):
        self.all = records(text)

    def of(self, *kinds):
        return [(number, args) for number, (kind, args) in self.all.items() if kind in kinds]

    def args(self, reference):
        return self.all[reference][1]

    def direction(self, reference, otherwise):
        return self.args(reference)[0] if reference is not None else otherwise

    def frame(self, reference):
        """An IfcAxis2Placement3D: its origin and its x, y and z axes."""
        point, axis, along = self.args(reference)
        z = unit(self.direction(axis, [0.0, 0.0, 1.0]))
        x = self.direction(along, [1.0, 0.0, 0.0])
        x = unit([a - dot(x, z) * b for a, b in zip(x, z)])
        return self.args(point)[0], (x, cross(z, x), z)

    def placement(self, reference):
        """An IfcLocalPlacement in the coordinates of the model."""
        above, own = self.args(reference)
        frame = self.frame(own)
        return frame if above is None else within(self.placement(above), frame)

    def boxes(self):
        """What stands in the light: frames and half sizes."""
        for _, args in self.of("IFCWALL", "IFCBUILDINGELEMENTPROXY"):
            for shape in self.args(args[6])[2]:
                for solid in self.args(shape)[3]:
                    kind, (profile, position, _, depth) = self.all[solid]
                    if kind != "IFCEXTRUDEDAREASOLID":
                        sys.exit(f"#{solid} is no plain extrusion")
                    _, _, centre, width, length = self.args(profile)
                    centre = self.args(self.args(centre)[0])[0]
                    base, axes = within(self.placement(args[5]), self.frame(position))
                    middle = [
                        b + x * centre[0] + y * centre[1] + z * depth / 2
                        for b, x, y, z in zip(base, *axes)
                    ]
                    yield middle, axes, (width / 2, length / 2, depth / 2)


def dot(a, b):
    return sum(x * y for x, y in zip(a, b))


def cross(a, b):
    return [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]


def unit(a):
    length = math.sqrt(dot(a, a))
    return [x / length for x in a]


def within(outer, inner):
    """`inner`, stated in the frame `outer`, in the coordinates of `outer`."""
    origin, axes = outer
    turned = lambda v: [sum(v[i] * axes[i][k] for i in range(3)) for k in range(3)]
    return [o + p for o, p in zip(origin, turned(inner[0]))], tuple(map(turned, inner[1]))


# The sun ---------------------------------------------------------------------


def sun(latitude, day_of_year, minute):
    """Towards the sun: east, north and up, at a minute of solar time."""
    declination = math.radians(23.45) * math.sin(math.tau * (284 + day_of_year) / 365)
    hour = math.radians((minute / 60 - 12) * 15)
    return [
        -math.cos(declination) * math.sin(hour),
        math.cos(latitude) * math.sin(declination)
        - math.sin(latitude) * math.cos(declination) * math.cos(hour),
        math.sin(latitude) * math.sin(declination)
        + math.cos(latitude) * math.cos(declination) * math.cos(hour),
    ]


def blocked(start, towards, boxes):
    """Whether a ray meets one of the boxes."""
    for middle, axes, half in boxes:
        off = [m - s for m, s in zip(middle, start)]
        low, high = 1e-6, math.inf
        for axis, reach in zip(axes, half):
            place, speed = dot(off, axis), dot(towards, axis)
            if abs(speed) < 1e-12:
                if abs(place) > reach:
                    low, high = 1.0, 0.0
                continue
            near, far = sorted(((place - reach) / speed, (place + reach) / speed))
            low, high = max(low, near), min(high, far)
        if low < high:
            return True
    return False


def sunlight(window, boxes, latitude, day_of_year):
    """The least and the most hours the sun may reach the window's middle."""
    (origin, (x, y, z)), width, height = window
    outside = [-c for c in y]
    # A hand's breadth before the glass, clear of the wall's own face.
    start = [o + a * width / 2 + b * height / 2 + c * 0.5 for o, a, b, c in zip(origin, x, z, outside)]

    def lit(minute):
        towards = sun(latitude, day_of_year, minute)
        return towards[2] > 0 and dot(towards, outside) > 0 and not blocked(start, towards, boxes)

    seen = [lit(minute) for minute in range(0, 24 * 60 + 1, STEP_MINUTES)]
    pairs = list(zip(seen, seen[1:]))
    hours = STEP_MINUTES / 60
    return sum(a and b for a, b in pairs) * hours, sum(a or b for a, b in pairs) * hours


# The results file --------------------------------------------------------------


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("model", type=Path)
    parser.add_argument("--day", default="01-17", help="month and day")
    asked = parser.parse_args()
    data = asked.model.read_bytes()
    model = Model(data.decode("utf-8"))

    degrees = model.of("IFCSITE")[0][1][9]
    latitude = math.radians(sum(part / 60**at for at, part in enumerate(degrees[:3])))
    month, day = map(int, asked.day.split("-"))
    day_of_year = datetime.date(2027, month, day).timetuple().tm_yday
    boxes = list(model.boxes())
    filling = {args[5] for _, args in model.of("IFCRELFILLSELEMENT")}

    results = {}
    for number, args in model.of("IFCWINDOW"):
        if number not in filling:
            results[args[0]] = {"notMeasured": "the window fills no opening of a wall"}
            continue
        window = model.placement(args[5]), args[9], args[8]
        lower, upper = sunlight(window, boxes, latitude, day_of_year)
        results[args[0]] = (
            {"value": round(lower, 4)}
            if lower == upper
            else {"lower": round(lower, 4), "upper": round(upper, 4)}
        )
    json.dump(
        {
            "format": "axioval.measurements",
            "formatVersion": "0.1.0",
            "measurement": MEASUREMENT,
            "arguments": {"day": {"type": "string", "value": asked.day}},
            "computedBy": {
                "name": "sunlight.py",
                "version": VERSION,
                "sha256": hashlib.sha256(Path(__file__).read_bytes()).hexdigest(),
            },
            "date": datetime.date.today().isoformat(),
            "models": ["sha256:" + hashlib.sha256(data).hexdigest()],
            "unit": "h",
            "results": results,
        },
        sys.stdout,
        indent=2,
    )
    print()


if __name__ == "__main__":
    main()
