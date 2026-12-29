//! How far apart two bodies' faces stand where they face each other (#649).
//!
//! From each place of a body's face one looks straight out from it. Where the
//! first face met is the other body's, turned towards it, the way there is the
//! gap at that place. Over two plane faces the gap changes evenly, so it is
//! least and greatest at a corner of the part where they face each other. What
//! stands in between is cut out of that part.

pub(crate) type P2 = [f64; 2];
pub(crate) type P3 = [f64; 3];
type Face = [P3; 3];

/// Faces turned to one another by less than this cosine face each other: at
/// most 60 degrees from opposite.
const OPPOSITE: f64 = -0.5;

/// Lengths below this are none, in metres.
const NOTHING: f64 = 1.0e-6;

/// Parts smaller than this are none, in square metres.
pub(crate) const NO_AREA: f64 = 1.0e-10;

/// What one plane face of a body faces of another.
#[derive(Clone, Debug, PartialEq)]
pub struct FacingPart {
    /// The way out of the face.
    pub out: P3,
    /// The least gap and the place of the face it is at.
    pub least: (f64, P3),
    /// The greatest.
    pub greatest: (f64, P3),
    /// How much of the face it is over, in square metres.
    pub area: f64,
    /// The longer side of the least rectangle about that part, in metres.
    pub length: f64,
}

fn less(a: P3, b: P3) -> P3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: P3, b: P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: P3, b: P3) -> P3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn unit(a: P3) -> Option<P3> {
    let size = dot(a, a).sqrt();
    (size > 0.0).then(|| a.map(|part| part / size))
}

/// A face's outward direction; `None` for one without area.
fn normal([a, b, c]: Face) -> Option<P3> {
    unit(cross(less(b, a), less(c, a)))
}

/// A plane with its own axes; a point is placed along the two and out of it.
struct Plane {
    at: P3,
    axes: [P3; 3],
}

impl Plane {
    fn of(at: P3, out: P3) -> Self {
        // Any direction not along `out` gives a first axis.
        let aside = if out[0].abs() < 0.8 {
            [1.0, 0.0, 0.0]
        } else {
            [0.0, 1.0, 0.0]
        };
        let u = unit(cross(aside, out)).unwrap_or([1.0, 0.0, 0.0]);
        Self {
            at,
            axes: [u, cross(out, u), out],
        }
    }

    fn place(&self, p: P3) -> P3 {
        let off = less(p, self.at);
        self.axes.map(|axis| dot(off, axis))
    }

    fn back(&self, [u, v]: P2) -> P3 {
        [0, 1, 2].map(|axis| self.at[axis] + u * self.axes[0][axis] + v * self.axes[1][axis])
    }
}

/// The part of a convex outline where `height` is at least zero, `height`
/// changing evenly.
pub(crate) fn clip<const N: usize>(
    ring: &[[f64; N]],
    height: impl Fn(&[f64; N]) -> f64,
) -> Vec<[f64; N]> {
    let mut kept = Vec::new();
    for index in 0..ring.len() {
        let (a, b) = (&ring[index], &ring[(index + 1) % ring.len()]);
        let (from, to) = (height(a), height(b));
        if from >= 0.0 {
            kept.push(*a);
        }
        if (from > 0.0 && to < 0.0) || (from < 0.0 && to > 0.0) {
            let share = from / (from - to);
            kept.push(std::array::from_fn(|axis| {
                (b[axis] - a[axis]).mul_add(share, a[axis])
            }));
        }
    }
    kept
}

/// How far to the left of an edge a point lies.
fn left([a, b]: [P2; 2], p: P2) -> f64 {
    let way = [b[0] - a[0], b[1] - a[1]];
    (way[0] * (p[1] - a[1]) - way[1] * (p[0] - a[0])) / way[0].hypot(way[1])
}

pub(crate) fn area(ring: &[P2]) -> f64 {
    let doubled: f64 = (0..ring.len())
        .map(|index| {
            let (a, b) = (ring[index], ring[(index + 1) % ring.len()]);
            a[0] * b[1] - a[1] * b[0]
        })
        .sum();
    0.5 * doubled
}

/// A convex ring turned anticlockwise.
pub(crate) fn turned(mut ring: Vec<P2>) -> Vec<P2> {
    if area(&ring) < 0.0 {
        ring.reverse();
    }
    ring
}

pub(crate) fn edges(ring: &[P2]) -> impl Iterator<Item = [P2; 2]> + '_ {
    (0..ring.len())
        .map(|index| [ring[index], ring[(index + 1) % ring.len()]])
        .filter(|[a, b]| (a[0] - b[0]).hypot(a[1] - b[1]) > 0.0)
}

pub(crate) fn both(one: &[P2], other: &[P2]) -> Vec<P2> {
    edges(other).fold(one.to_vec(), |ring, edge| clip(&ring, |p| left(edge, *p)))
}

/// What of a convex ring lies outside another, as convex rings.
pub(crate) fn without(ring: &[P2], other: &[P2]) -> Vec<Vec<P2>> {
    let mut rest = ring.to_vec();
    let mut parts = Vec::new();
    for edge in edges(other) {
        let outside = clip(&rest, |p| -left(edge, *p));
        if area(&outside) > NO_AREA {
            parts.push(outside);
        }
        rest = clip(&rest, |p| left(edge, *p));
        if area(&rest) <= NO_AREA {
            break;
        }
    }
    parts
}

/// A face seen from a plane: its outline there and how far out it lies, as an
/// even function of the place.
struct Seen {
    ring: Vec<P2>,
    out: [f64; 3],
}

impl Seen {
    /// The part of `face` between `from` and `to` out of the plane; `None` where
    /// it is seen edge on, or not at all.
    fn of(plane: &Plane, face: &Face, (from, to): (f64, f64)) -> Option<Self> {
        let placed = face.map(|corner| plane.place(corner));
        let [a, b, c] = placed;
        let way = cross(less(b, a), less(c, a));
        let size = dot(way, way).sqrt();
        if size <= 0.0 || way[2].abs() <= 1.0e-9 * size {
            return None;
        }
        let part = clip(&clip(&placed, |p| p[2] - from), |p| to - p[2]);
        let ring = turned(part.iter().map(|p| [p[0], p[1]]).collect());
        let out = [
            -way[0] / way[2],
            -way[1] / way[2],
            a[2] + (way[0] * a[0] + way[1] * a[1]) / way[2],
        ];
        (area(&ring) > NO_AREA).then_some(Self { ring, out })
    }

    fn at(&self, [u, v]: P2) -> f64 {
        self.out[0] * u + self.out[1] * v + self.out[2]
    }
}

pub(crate) fn middle(ring: &[P2]) -> P2 {
    #[allow(clippy::cast_precision_loss)] // A handful of corners.
    let count = ring.len() as f64;
    [0, 1].map(|axis| ring.iter().map(|p| p[axis]).sum::<f64>() / count)
}

/// The outward direction of a face and how far along it its plane lies, by
/// which faces of one plane are told.
type Level = (P3, f64);

fn same_plane(a: &Level, b: &Level) -> bool {
    dot(a.0, b.0) > 1.0 - 1.0e-9 && (a.1 - b.1).abs() <= NOTHING
}

/// What of `part`, seen as `seen` tells, no blocker stands before.
fn unhidden<'s>(
    part: Vec<P2>,
    seen: &Seen,
    blockers: impl Iterator<Item = &'s Seen>,
) -> Vec<Vec<P2>> {
    let mut parts = vec![part];
    for blocker in blockers {
        parts = parts
            .into_iter()
            .flat_map(|part| {
                let shared = both(&part, &blocker.ring);
                let hides = area(&shared) > NO_AREA && {
                    let at = middle(&shared);
                    blocker.at(at) < seen.at(at) - NOTHING
                };
                if hides {
                    without(&part, &blocker.ring)
                } else {
                    vec![part]
                }
            })
            .collect();
    }
    parts.retain(|part| area(part) > NO_AREA);
    parts
}

/// What the faces in one plane of a body face so far.
struct Facet {
    level: Level,
    plane: Plane,
    part: FacingPart,
    rings: Vec<Vec<P2>>,
}

impl Facet {
    fn new((level, plane): (Level, Plane)) -> Self {
        let at = plane.at;
        Self {
            level,
            part: FacingPart {
                out: level.0,
                least: (f64::INFINITY, at),
                greatest: (f64::NEG_INFINITY, at),
                area: 0.0,
                length: 0.0,
            },
            plane,
            rings: Vec::new(),
        }
    }

    /// Adds a part facing what `seen` tells.
    fn add(&mut self, ring: Vec<P2>, seen: &Seen) {
        for corner in &ring {
            let gap = seen.at(*corner).max(0.0);
            if gap < self.part.least.0 {
                self.part.least = (gap, self.plane.back(*corner));
            }
            if gap > self.part.greatest.0 {
                self.part.greatest = (gap, self.plane.back(*corner));
            }
        }
        self.part.area += area(&ring);
        self.rings.push(ring);
    }
}

/// Where the faces of `own` face those of `other` with a gap between `from` and
/// `to`, for each plane of `own`. Both are closed, their faces turned outwards.
#[must_use]
pub fn facing(own: &[Face], other: &[Face], (from, to): (f64, f64)) -> Vec<FacingPart> {
    let ways: Vec<Option<P3>> = other.iter().map(|face| normal(*face)).collect();
    let mut found: Vec<Facet> = Vec::new();
    for (number, face) in own.iter().enumerate() {
        let Some(out) = normal(*face) else {
            continue;
        };
        let level = (out, dot(face[0], out));
        let place = found
            .iter()
            .position(|facet| same_plane(&facet.level, &level))
            .unwrap_or_else(|| {
                found.push(Facet::new((level, Plane::of(face[0], out))));
                found.len() - 1
            });
        let facet = &mut found[place];
        let ring = turned(
            face.iter()
                .map(|corner| {
                    let [u, v, _] = facet.plane.place(*corner);
                    [u, v]
                })
                .collect(),
        );
        // What the face looks at of the other, by its number.
        let targets: Vec<(usize, Seen, Vec<P2>)> = other
            .iter()
            .enumerate()
            .filter(|(index, _)| ways[*index].is_some_and(|way| dot(way, out) < OPPOSITE))
            .filter_map(|(index, face)| {
                let seen = Seen::of(&facet.plane, face, (from - NOTHING, to))?;
                let part = both(&seen.ring, &ring);
                (area(&part) > NO_AREA).then_some((index, seen, part))
            })
            .collect();
        if targets.is_empty() {
            continue;
        }
        let blocker = |face: &Face| {
            Seen::of(&facet.plane, face, (NOTHING, to))
                .filter(|seen| area(&both(&seen.ring, &ring)) > NO_AREA)
        };
        let theirs: Vec<Option<Seen>> = other.iter().map(blocker).collect();
        let mine: Vec<Option<Seen>> = own
            .iter()
            .enumerate()
            .map(|(index, face)| (index != number).then(|| blocker(face)).flatten())
            .collect();
        for (index, seen, part) in targets {
            let blockers = theirs
                .iter()
                .enumerate()
                .filter(|(its, _)| *its != index)
                .map(|(_, seen)| seen)
                .chain(&mine)
                .flatten();
            for part in unhidden(part, &seen, blockers) {
                facet.add(part, &seen);
            }
        }
    }
    found
        .into_iter()
        .filter(|facet| !facet.rings.is_empty())
        .map(|facet| FacingPart {
            length: crate::ladder::long_side(&facet.rings.concat()),
            ..facet.part
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(x: P2, y: P2, z: P2) -> Vec<Face> {
        let c = |index: usize| {
            let at = |bit: usize, [low, high]: P2| if index & bit == 0 { low } else { high };
            [at(1, x), at(2, y), at(4, z)]
        };
        [
            [0, 2, 3, 1],
            [4, 5, 7, 6],
            [0, 1, 5, 4],
            [2, 6, 7, 3],
            [0, 4, 6, 2],
            [1, 3, 7, 5],
        ]
        .iter()
        .flat_map(|&[a, b, d, e]| [[c(a), c(b), c(d)], [c(a), c(d), c(e)]])
        .collect()
    }

    /// A body turned about the height axis and moved.
    fn moved(faces: &[Face], degrees: f64) -> Vec<Face> {
        let (sin, cos) = degrees.to_radians().sin_cos();
        faces
            .iter()
            .map(|face| {
                face.map(|[x, y, z]| [x * cos - y * sin + 5.0, x * sin + y * cos - 2.0, z + 1.0])
            })
            .collect()
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1.0e-9
    }

    #[test]
    fn a_joint_that_widens_has_a_least_and_a_greatest_gap() {
        let own = block([0.0, 3.0], [0.0, 0.2], [0.0, 2.0]);
        // From 10 mm at one end to 60 mm at the other, seen from below.
        let mut other = block([0.0, 3.0], [0.21, 0.5], [0.0, 2.0]);
        for corner in other.iter_mut().flatten() {
            if corner[0] > 1.0 && corner[1] < 0.3 {
                corner[1] += 0.05;
            }
        }
        for degrees in [0.0, 31.0, 200.0] {
            let parts = facing(&moved(&own, degrees), &moved(&other, degrees), (0.0, 0.5));
            let [part] = &parts[..] else {
                panic!("{parts:?}")
            };
            assert!(
                close(part.least.0, 0.01) && close(part.greatest.0, 0.06),
                "{part:?}"
            );
            assert!(close(part.area, 6.0) && close(part.length, 3.0), "{part:?}");
            // Wider than 20 mm over four fifths.
            let wide = facing(&moved(&own, degrees), &moved(&other, degrees), (0.02, 0.5));
            assert!((wide[0].length - 2.4).abs() < 1.0e-3, "{wide:?}");
        }
    }

    #[test]
    fn only_what_faces_it_counts_and_nothing_behind_another() {
        let own = block([0.0, 3.0], [0.0, 0.2], [0.0, 2.0]);
        // Half as long and, before the rest, a post of the other body.
        let mut other = block([1.5, 4.5], [0.3, 0.5], [0.0, 2.0]);
        other.extend(block([2.0, 2.2], [0.25, 0.3], [0.0, 2.0]));
        let parts = facing(&own, &other, (0.0, 1.0));
        let [part] = &parts[..] else {
            panic!("{parts:?}")
        };
        assert!(
            close(part.area, 3.0) && close(part.least.0, 0.05),
            "{part:?}"
        );
        assert!(close(part.greatest.0, 0.1), "{part:?}");
        assert!(facing(&own, &block([0.0, 3.0], [0.2, 0.5], [2.0, 3.0]), (0.0, 1.0)).is_empty());
        // Against it the gap is none.
        let touching = facing(&own, &block([0.0, 3.0], [0.2, 0.5], [0.0, 2.0]), (0.0, 1.0));
        assert!(close(touching[0].greatest.0, 0.0) && close(touching[0].area, 6.0));
    }
}
