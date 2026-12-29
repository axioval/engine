//! Which parts of a body lightning may strike past the air terminals (#656).
//!
//! A sphere rolled over the building touches a place with its centre away from it
//! by its own radius, in a direction in which the body lies behind: one
//! direction inside a plane face, an arc of them on an edge, a cone at a corner.
//! Where nothing lies nearer to that centre it touches the body there, and where
//! something does in every direction, a terminal, a parapet, another building or
//! the ground, it never gets there. That is one distance for each place and
//! direction, and it changes by no more than the centre moves. An edge or a
//! corner may be touched from the side where both faces beside it are safe.
//!
//! Under a protection angle a place lies safe where a terminal rises over it
//! steeply enough: in the cone below any point of one.
//!
//! Faces, edges, arcs and cones are halved until each piece surely lies on one
//! side.

use std::collections::{BTreeMap, VecDeque};

use crate::facing::P3;
use crate::junction::{between, to_face};

type Face = [P3; 3];

/// What tells a place that is safe from one that is not.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum StrikeRule {
    /// A sphere of this radius rolled over everything, in metres.
    Sphere(f64),
    /// The cone below a terminal, by its half angle in radians.
    Cone(f64),
}

/// What of a body's surface a sphere touches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StruckKind {
    Face,
    Edge,
    Corner,
}

/// A part of a body lightning may strike: of one plane face, of one edge, or a
/// corner.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Struck {
    pub kind: StruckKind,
    /// Whether any of it surely is struck.
    pub certain: bool,
    /// The area of a face and the length of an edge, what surely is struck and
    /// the most that may be; nothing for a corner.
    pub size: (f64, f64),
    /// A place that is, or may be.
    pub at: P3,
}

/// The most pieces looked at for one face, edge or corner.
const PIECES: usize = 100_000;

/// Pieces over which the centre moves less than this stay open, in metres.
const SMALL: f64 = 1.0e-3;

/// How far before a face something has to lie not to be part of it.
const BEFORE: f64 = 1.0e-5;

/// What share of a struck face or edge may stay open.
const CLOSE: f64 = 1.0e-3;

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

fn size(a: P3) -> f64 {
    dot(a, a).sqrt()
}

/// How far a point lies from a face.
fn apart(point: P3, face: &Face) -> f64 {
    (0..3)
        .map(|index| between([point; 2], [face[index], face[(index + 1) % 3]]))
        .fold(to_face(point, face), f64::min)
}

/// A piece of a face, or of the directions of a corner.
#[derive(Clone, Copy)]
struct Piece {
    corners: Face,
}

impl Piece {
    fn middle(&self) -> P3 {
        std::array::from_fn(|axis| {
            self.corners.iter().map(|corner| corner[axis]).sum::<f64>() / 3.0
        })
    }

    fn area(&self) -> f64 {
        let [a, b, c] = self.corners;
        0.5 * size(cross(less(b, a), less(c, a)))
    }

    /// How far its corners lie from its middle.
    fn round(&self) -> f64 {
        let middle = self.middle();
        self.corners
            .iter()
            .map(|corner| size(less(*corner, middle)))
            .fold(0.0, f64::max)
    }

    fn halves(&self) -> [Self; 2] {
        let long = (0..3)
            .max_by(|&a, &b| {
                let side =
                    |index: usize| size(less(self.corners[(index + 1) % 3], self.corners[index]));
                side(a).total_cmp(&side(b))
            })
            .unwrap_or(0);
        let [a, b, c] = [0, 1, 2].map(|by| self.corners[(long + by) % 3]);
        let half = std::array::from_fn(|axis| f64::midpoint(a[axis], b[axis]));
        [[a, half, c], [half, b, c]].map(|corners| Self { corners })
    }
}

/// Everything a sphere may meet, in boxes for looking near a place.
struct Near<'f> {
    faces: Vec<&'f Face>,
    boxes: Vec<[P3; 2]>,
}

impl<'f> Near<'f> {
    fn new(faces: impl Iterator<Item = &'f Face>) -> Self {
        let faces: Vec<&Face> = faces.collect();
        let boxes = faces
            .iter()
            .map(|face| {
                [
                    std::array::from_fn(|axis| {
                        face.iter().map(|c| c[axis]).fold(f64::INFINITY, f64::min)
                    }),
                    std::array::from_fn(|axis| {
                        face.iter()
                            .map(|c| c[axis])
                            .fold(f64::NEG_INFINITY, f64::max)
                    }),
                ]
            })
            .collect();
        Self { faces, boxes }
    }

    /// Those that reach into a cube about a point.
    fn about(&self, point: P3, by: f64) -> impl Iterator<Item = &'f Face> + '_ {
        self.faces
            .iter()
            .zip(&self.boxes)
            .filter(move |(_, [low, high])| {
                (0..3).all(|axis| low[axis] <= point[axis] + by && high[axis] >= point[axis] - by)
            })
            .map(|(face, _)| *face)
    }
}

/// What of a face lies before a plane, as faces.
fn before(face: &Face, on: P3, normal: P3) -> Vec<Face> {
    let ring = crate::facing::clip(face, |corner| dot(less(*corner, on), normal) - BEFORE);
    (2..ring.len())
        .map(|index| [ring[0], ring[index - 1], ring[index]])
        .collect()
}

/// By how much the way in plan from a place to a face exceeds what a cone below
/// it covers, `slope` metres to the side for one down.
fn beyond(place: P3, face: &Face, slope: f64) -> f64 {
    let over = |q: P3| (q[0] - place[0]).hypot(q[1] - place[1]) - slope * (q[2] - place[2]);
    // It changes evenly but for the way in plan, so it is least straight over
    // the place or on an edge.
    let mut least = f64::INFINITY;
    for index in 0..3 {
        let (a, b) = (face[index], face[(index + 1) % 3]);
        // Along the edge the way in plan is that to a line, so where it grows as
        // fast as the cone widens is known.
        let way = [b[0] - a[0], b[1] - a[1]];
        let long = way[0].hypot(way[1]);
        let mut ends = a;
        if long > 1.0e-12 {
            let off = [place[0] - a[0], place[1] - a[1]];
            let foot = (off[0] * way[0] + off[1] * way[1]) / long;
            let aside = (off[0] * way[1] - off[1] * way[0]).abs() / long;
            let climb = slope * (b[2] - a[2]) / long;
            let further = if climb.abs() < 1.0 {
                aside * climb / (1.0 - climb * climb).sqrt()
            } else {
                f64::INFINITY * climb
            };
            let share = ((foot + further) / long).clamp(0.0, 1.0);
            ends = std::array::from_fn(|axis| (b[axis] - a[axis]).mul_add(share, a[axis]));
        }
        least = least.min(over(a)).min(over(ends));
    }
    let [a, b, c] = *face;
    let normal = cross(less(b, a), less(c, a));
    if normal[2].abs() > 1.0e-12 {
        let up = a[2] - (normal[0] * (place[0] - a[0]) + normal[1] * (place[1] - a[1])) / normal[2];
        let straight = [place[0], place[1], up];
        let within = [(a, b), (b, c), (c, a)].iter().all(|(p, q)| {
            let side = (q[0] - p[0]) * (straight[1] - p[1]) - (q[1] - p[1]) * (straight[0] - p[0]);
            side * normal[2] >= 0.0
        });
        if within {
            least = least.min(over(straight));
        }
    }
    least
}

/// The whole a sphere rolls over.
struct Rolled<'f> {
    everything: Near<'f>,
    radius: f64,
    ground: f64,
    /// How far everything may lie from where it is drawn, both ways together.
    off: f64,
}

/// What halving found of a part.
struct Found {
    hit: f64,
    open: f64,
    at: Option<P3>,
    may: Option<P3>,
}

impl Rolled<'_> {
    /// How far the centre stays clear of everything, less the radius: what lies
    /// behind the body's own planes left out. `behind` tells that of a face.
    fn clear(&self, centre: P3, room: f64, parts: impl Fn(&Face) -> Vec<Face>) -> f64 {
        let mut by = centre[2] - self.ground - self.radius;
        for face in self.everything.about(centre, self.radius + room) {
            if by < -room {
                break;
            }
            for part in parts(face) {
                by = by.min(apart(centre, &part) - self.radius);
            }
        }
        by
    }

    fn centre(&self, place: P3, way: P3) -> P3 {
        std::array::from_fn(|axis| way[axis].mul_add(self.radius, place[axis]))
    }

    /// What of plane faces looking one way it touches.
    fn face(&self, faces: &[Face], normal: P3) -> Found {
        halved(
            faces
                .iter()
                .map(|corners| Piece { corners: *corners })
                .collect(),
            Piece::area,
            |piece| {
                let place = piece.middle();
                let room = piece.round() + self.off;
                let centre = self.centre(place, normal);
                let by = self.clear(centre, room, |face| before(face, place, normal));
                (by, room, place)
            },
            Piece::halves,
        )
    }

    /// What of an edge it touches from any direction between two.
    fn edge(&self, ends: [P3; 2], ways: [P3; 2]) -> Found {
        let turn = angle(ways[0], ways[1]);
        let long = size(less(ends[1], ends[0]));
        let at = |share: f64| -> P3 {
            std::array::from_fn(|axis| {
                (ends[1][axis] - ends[0][axis]).mul_add(share, ends[0][axis])
            })
        };
        let way = |share: f64| -> P3 {
            let (one, other) = ((turn * (1.0 - share)).sin(), (turn * share).sin());
            unit(std::array::from_fn(|axis| {
                one.mul_add(ways[0][axis], other * ways[1][axis])
            }))
        };
        // Own faces, and all else behind both planes, are behind every one
        // between.
        let ahead = |face: &Face| {
            let behind = ways.iter().all(|way| {
                ends.iter().all(|end| {
                    face.iter()
                        .all(|corner| dot(less(*corner, *end), *way) <= BEFORE)
                })
            });
            if behind { Vec::new() } else { vec![*face] }
        };
        halved(
            VecDeque::from([(0.0_f64, 1.0_f64)]),
            |(from, to)| (to - from) * long,
            |&(from, to)| {
                let place = at(f64::midpoint(from, to));
                let half = 0.5 * (to - from) * long;
                // Any direction that is clear over the whole piece strikes it.
                let mut pending = vec![(0.0_f64, 1.0_f64)];
                let mut best = f64::NEG_INFINITY;
                let mut open = false;
                while let Some((low, high)) = pending.pop() {
                    let turned = 0.5 * (high - low) * turn * self.radius;
                    let room = half + turned + self.off;
                    let centre = self.centre(place, way(f64::midpoint(low, high)));
                    let by = self.clear(centre, room, ahead);
                    best = best.max(by);
                    if by >= half + self.off && by > 0.0 {
                        return (by, half + self.off, place);
                    }
                    if by >= -room {
                        if turned > half.max(SMALL) {
                            let middle = f64::midpoint(low, high);
                            pending.extend([(low, middle), (middle, high)]);
                        } else {
                            open = true;
                        }
                    }
                }
                if open {
                    (best.min(0.0), half + self.off, place)
                } else {
                    (f64::NEG_INFINITY, half + self.off, place)
                }
            },
            |&(from, to)| {
                let middle = f64::midpoint(from, to);
                [(from, middle), (middle, to)]
            },
        )
    }

    /// Whether it touches a corner, by the directions its edges lie behind.
    fn corner(&self, place: P3, ways: Vec<Face>) -> Found {
        halved(
            ways.into_iter().map(|corners| Piece { corners }).collect(),
            |_| 1.0,
            |piece| {
                let way = unit(piece.middle());
                let turned = piece
                    .corners
                    .iter()
                    .map(|corner| angle(way, unit(*corner)))
                    .fold(0.0, f64::max);
                let room = turned * self.radius + self.off;
                let by = self.clear(self.centre(place, way), room, |face| {
                    let behind = piece.corners.iter().all(|way| {
                        let way = unit(*way);
                        face.iter()
                            .all(|corner| dot(less(*corner, place), way) <= BEFORE)
                    });
                    if behind { Vec::new() } else { vec![*face] }
                });
                // One direction that is clear strikes it.
                if by > self.off {
                    (f64::INFINITY, room, place)
                } else {
                    (by, room, place)
                }
            },
            Piece::halves,
        )
    }
}

fn unit(a: P3) -> P3 {
    let size = size(a);
    a.map(|part| part / size)
}

fn angle(a: P3, b: P3) -> f64 {
    size(cross(a, b)).atan2(dot(a, b))
}

/// Halves pieces until each surely is struck or surely not: `look` tells by how
/// much one is, how far that may be off within it, and where it looked.
fn halved<P>(
    mut pending: VecDeque<P>,
    size: impl Fn(&P) -> f64,
    look: impl Fn(&P) -> (f64, f64, P3),
    halves: impl Fn(&P) -> [P; 2],
) -> Found {
    let whole: f64 = pending.iter().map(&size).sum();
    let mut found = Found {
        hit: 0.0,
        open: 0.0,
        at: None,
        may: None,
    };
    let mut most = f64::NEG_INFINITY;
    let (mut left, mut looked) = (whole, 0);
    while let Some(piece) = pending.pop_front() {
        let own = size(&piece);
        let (by, room, place) = look(&piece);
        looked += 1;
        if by >= room {
            found.hit += own;
            left -= own;
            if by > most {
                most = by;
                found.at = Some(place);
            }
        } else if by < -room {
            left -= own;
        } else {
            found.may.get_or_insert(place);
            if room > SMALL && looked < PIECES {
                pending.extend(halves(&piece));
            }
        }
        if found.hit > 0.0 && left <= CLOSE * whole {
            break;
        }
    }
    found.open = left.max(0.0);
    if found.open <= 1.0e-9 * whole {
        found.may = None;
    }
    found
}

/// A plane of a body: which way it looks, how far out it lies, and its faces.
type Plane = (P3, f64, Vec<Face>);

/// An edge of a body by the bits of its ends.
type Edge = [[u64; 3]; 2];

fn planes(body: &[Face]) -> Vec<Plane> {
    let mut found: Vec<Plane> = Vec::new();
    for face in body {
        let across = cross(less(face[1], face[0]), less(face[2], face[0]));
        if size(across) <= 1.0e-12 {
            continue;
        }
        let normal = unit(across);
        let far = dot(face[0], normal);
        match found
            .iter_mut()
            .find(|(its, at, _)| dot(*its, normal) > 1.0 - 1.0e-9 && (at - far).abs() < BEFORE)
        {
            Some((_, _, faces)) => faces.push(*face),
            None => found.push((normal, far, vec![*face])),
        }
    }
    found
}

/// The edges a body bends outwards at, with the normals beside them.
fn edges(planes: &[Plane]) -> Vec<([P3; 2], [P3; 2])> {
    let mut known: BTreeMap<Edge, Vec<([P3; 2], P3, P3)>> = BTreeMap::new();
    for (normal, _, faces) in planes {
        for face in faces {
            for index in 0..3 {
                let ends = [face[index], face[(index + 1) % 3]];
                let mut key = ends.map(|end| end.map(f64::to_bits));
                key.sort_unstable();
                known
                    .entry(key)
                    .or_default()
                    .push((ends, *normal, face[(index + 2) % 3]));
            }
        }
    }
    known
        .into_values()
        .filter_map(|beside| {
            let [(ends, one, _), (_, other, apex)] = beside[..] else {
                return None;
            };
            let bends = dot(less(apex, ends[0]), one) < -BEFORE && angle(one, other) > 1.0e-6;
            bends.then_some((ends, [one, other]))
        })
        .collect()
}

/// The corners of a body and the directions all its edges there lie behind.
fn corners(planes: &[Plane]) -> Vec<(P3, Vec<Face>)> {
    let mut known: BTreeMap<[u64; 3], (P3, Vec<P3>)> = BTreeMap::new();
    for face in planes.iter().flat_map(|(_, _, faces)| faces) {
        for index in 0..3 {
            let place = face[index];
            let (_, along) = known
                .entry(place.map(f64::to_bits))
                .or_insert((place, Vec::new()));
            along.extend([1, 2].map(|by| unit(less(face[(index + by) % 3], place))));
        }
    }
    known
        .into_values()
        .filter_map(|(place, along)| {
            let mut ways: Vec<Face> = Vec::new();
            for signs in 0..8_u8 {
                let axis = |bit: u8, at: usize| {
                    let mut way = [0.0; 3];
                    way[at] = if signs & bit == 0 { 1.0 } else { -1.0 };
                    way
                };
                let mut ring = vec![axis(1, 0), axis(2, 1), axis(4, 2)];
                for edge in &along {
                    ring = crate::facing::clip(&ring, |way| -dot(*way, *edge));
                }
                ways.extend((2..ring.len()).map(|index| [ring[0], ring[index - 1], ring[index]]));
            }
            ways.retain(|ways| Piece { corners: *ways }.area() > 1.0e-9);
            (!ways.is_empty()).then_some((place, ways))
        })
        .collect()
}

/// Which parts of a closed body, its faces turned outwards, lightning may strike
/// past `terminals`, with `others` standing about and the ground level at
/// `ground` where stated. `off` is how far any body may lie from its faces.
#[must_use]
pub fn strike(
    body: &[Face],
    (terminals, others): (&[Face], &[Face]),
    rule: StrikeRule,
    (ground, off): (Option<f64>, f64),
) -> Vec<Struck> {
    let planes = planes(body);
    let mut found = Vec::new();
    let mut tell = |kind: StruckKind, part: Found| {
        if let Some(at) = part.at.or(part.may) {
            found.push(Struck {
                kind,
                certain: part.at.is_some(),
                size: if kind == StruckKind::Corner {
                    (0.0, 0.0)
                } else {
                    (part.hit, part.hit + part.open)
                },
                at,
            });
        }
    };
    match rule {
        StrikeRule::Sphere(radius) => {
            let rolled = Rolled {
                everything: Near::new(body.iter().chain(terminals).chain(others)),
                radius,
                ground: ground.unwrap_or(f64::NEG_INFINITY),
                off: 2.0 * off,
            };
            for (normal, _, faces) in &planes {
                tell(StruckKind::Face, rolled.face(faces, *normal));
            }
            for (ends, ways) in edges(&planes) {
                tell(StruckKind::Edge, rolled.edge(ends, ways));
            }
            for (place, ways) in corners(&planes) {
                tell(StruckKind::Corner, rolled.corner(place, ways));
            }
        }
        StrikeRule::Cone(angle) => {
            let slope = angle.tan();
            // Nothing looking down is asked about.
            for (_, _, faces) in planes.iter().filter(|(normal, _, _)| normal[2] > -1.0e-9) {
                let part = halved(
                    faces
                        .iter()
                        .map(|corners| Piece { corners: *corners })
                        .collect(),
                    Piece::area,
                    |piece| {
                        let place = piece.middle();
                        let room = 1.0_f64.hypot(slope) * (piece.round() + 2.0 * off);
                        let low = ground.is_some_and(|ground| {
                            piece.corners.iter().all(|corner| corner[2] <= ground)
                        });
                        if low {
                            return (f64::NEG_INFINITY, room, place);
                        }
                        let by = terminals
                            .iter()
                            .map(|face| beyond(place, face, slope))
                            .fold(f64::INFINITY, f64::min);
                        (by, room, place)
                    },
                    Piece::halves,
                );
                tell(StruckKind::Face, part);
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::PI;

    fn block(x: [f64; 2], y: [f64; 2], z: [f64; 2]) -> Vec<Face> {
        let c = |index: usize| {
            let at = |bit: usize, [low, high]: [f64; 2]| if index & bit == 0 { low } else { high };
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

    /// The parts of a kind on a height.
    fn at(struck: &[Struck], kind: StruckKind, height: f64) -> Vec<&Struck> {
        struck
            .iter()
            .filter(|part| part.kind == kind && (part.at[2] - height).abs() < 1.0e-9)
            .collect()
    }

    fn roll(body: &[Face], terminals: &[Face], others: &[Face]) -> Vec<Struck> {
        strike(
            body,
            (terminals, others),
            StrikeRule::Sphere(20.0),
            (Some(0.0), 0.0),
        )
    }

    /// Around a thin mast `h` high a sphere of radius `r` leaves a circle of
    /// radius `sqrt(2 r h - h^2)` untouched.
    #[test]
    fn a_mast_keeps_a_circle_of_a_flat_roof_safe() {
        let building = block([0.0, 60.0], [0.0, 60.0], [0.0, 10.0]);
        let mast = block([29.999, 30.001], [29.999, 30.001], [10.0, 13.0]);
        let bare = roll(&building, &[], &[]);
        // The roof, its four edges and corners, and nothing of the walls, lower
        // than the radius over the ground.
        assert_eq!(bare.len(), 9, "{bare:?}");
        let roof = at(&bare, StruckKind::Face, 10.0);
        assert!((roof[0].size.0 - 3600.0).abs() < 4.0, "{roof:?}");
        let with = roll(&building, &mast, &[]);
        let size = at(&with, StruckKind::Face, 10.0)[0].size;
        let hand = 3600.0 - PI * (2.0 * 20.0 * 3.0 - 9.0);
        assert!(
            size.0 <= hand + 0.5 && size.1 >= hand - 0.5,
            "{size:?} {hand}"
        );
        assert!(size.1 - size.0 < 5.0, "{size:?}");
    }

    /// Of a building 6 m high and 9 m wide with a mast 3 m high in its middle
    /// the roof is safe to a sphere lying on it, but not its edges to one coming
    /// from the side: on the ground and against the tip it reaches in to
    /// `sqrt(2 r 9 - 81) - sqrt(2 r 6 - 36)` = 2.4 m from the mast.
    #[test]
    fn an_edge_is_struck_from_the_side_where_the_roof_is_safe() {
        let building = |half: f64| block([-half, half], [-half, half], [0.0, 6.0]);
        let mast = block([-0.001, 0.001], [-0.001, 0.001], [6.0, 9.0]);
        let wide = roll(&building(4.5), &mast, &[]);
        assert!(at(&wide, StruckKind::Face, 6.0).is_empty(), "{wide:?}");
        assert_eq!(at(&wide, StruckKind::Edge, 6.0).len(), 4, "{wide:?}");
        assert_eq!(at(&wide, StruckKind::Corner, 6.0).len(), 4, "{wide:?}");
        assert!(wide.iter().all(|part| part.certain));
        // 1.6 m to the sides its corners lie 2.26 m off, all safe.
        let slim = roll(&building(1.6), &mast, &[]);
        assert!(slim.is_empty(), "{slim:?}");
        // At 1.9 m only its corners stand out, 2.69 m off: along an edge the
        // sphere lies square to it.
        let more = roll(&building(1.9), &mast, &[]);
        assert_eq!(at(&more, StruckKind::Corner, 6.0).len(), 4, "{more:?}");
        assert_eq!(more.len(), 4, "{more:?}");
        let edges = roll(&building(2.3), &mast, &[]);
        let size = at(&edges, StruckKind::Edge, 6.0)[0].size;
        // Against the tip its centre lies sqrt(279) from the mast, and square to
        // the edge sqrt(204) beyond it.
        let hand = 2.0 * (2.3 - (279.0 - (2.3 + 204.0_f64.sqrt()).powi(2)).sqrt());
        assert!(
            size.0 <= hand + 0.01 && size.1 >= hand - 0.01,
            "{size:?} {hand}"
        );
        assert!(size.1 - size.0 < 0.05, "{size:?}");
    }

    #[test]
    fn under_a_cone_a_roof_is_safe_as_far_as_the_mast_is_high() {
        let building = block([0.0, 10.0], [0.0, 10.0], [0.0, 6.0]);
        let mast = block([4.999, 5.001], [4.999, 5.001], [6.0, 9.0]);
        // A mast 3 m high covers 3 m tan(45 degrees) round it.
        let cone = strike(
            &building,
            (&mast, &[]),
            StrikeRule::Cone(PI / 4.0),
            (Some(0.0), 0.0),
        );
        let size = at(&cone, StruckKind::Face, 6.0)[0].size;
        let hand = 100.0 - PI * 9.0;
        assert!(
            size.0 <= hand + 0.05 && size.1 >= hand - 0.05,
            "{size:?} {hand}"
        );
        let covered = strike(
            &building,
            (&mast, &[]),
            StrikeRule::Cone(70.0_f64.to_radians()),
            (Some(0.0), 0.0),
        );
        // The roof is; the walls go on below, farther than the cone widens.
        assert!(
            at(&covered, StruckKind::Face, 6.0).is_empty(),
            "{covered:?}"
        );
    }

    /// A parapet keeps a strip of the roof along it safe and is struck itself.
    #[test]
    fn a_parapet_keeps_a_strip_safe() {
        let building = block([0.0, 40.0], [0.0, 40.0], [0.0, 10.0]);
        let parapet = block([-0.2, 0.0], [-20.0, 60.0], [0.0, 11.0]);
        let with = roll(&building, &[], &parapet);
        let size = at(&with, StruckKind::Face, 10.0)[0].size;
        let hand = 1600.0 - (2.0_f64 * 20.0 - 1.0).sqrt() * 40.0;
        assert!(
            size.0 < hand + 0.5 && size.1 > hand - 0.5,
            "{size:?} {hand}"
        );
        let itself = roll(&parapet, &[], &building);
        let top = at(&itself, StruckKind::Face, 11.0)[0].size;
        assert!(top.0 > 15.9 && top.1 < 16.1, "{top:?}");
    }

    /// Beside a building 30 m higher the sphere stands off its wall by its
    /// radius, so of a lower roof the 20 m beside it are safe.
    #[test]
    fn a_higher_building_keeps_a_lower_one_beside_it_safe() {
        let low = block([0.0, 30.0], [0.0, 200.0], [0.0, 10.0]);
        let high = block([-10.0, 0.0], [-100.0, 300.0], [0.0, 40.0]);
        let with = roll(&low, &[], &high);
        let size = at(&with, StruckKind::Face, 10.0)[0].size;
        assert!(size.0 < 2001.0 && size.1 > 1999.0, "{size:?}");
        assert!(size.1 - size.0 < 15.0, "{size:?}");
    }
}
