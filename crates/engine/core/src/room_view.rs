//! What a room sees through its windows (#654): how wide the view is, how far
//! it reaches, and from which part of the floor the sky is seen.
//!
//! The floor is the faces of the room looking down, its walls the edges only one
//! of them has. A window belongs to the wall it stands closest behind, and one
//! looks through two openings of its size: one in the wall's inner face, one at
//! the window's outer face. Seen from a place, both are rectangles in the
//! plane of the outer one, and so is what lies before them: every face outside
//! casts a shadow there, and the walls of the room do. The sky is seen where any
//! part above the eye stays out of all shadows.
//!
//! Over a piece of the floor nothing is sampled. From a place moved by `r` an
//! edge of a shadow moves by no more than a margin that grows with `r`. So where
//! the opening grown by it lies in shadow from the middle, it does from
//! everywhere, and where a clear spot is wider than it, so it stays. Pieces
//! neither tells are halved.

use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap, VecDeque};

use crate::facing::{NO_AREA, P2, P3, area, clip, middle, without};

type Face = [P3; 3];

/// The farthest a window stands behind its wall's inner face, and the thickest
/// it is, in metres.
const DEEP: f64 = 1.0;

/// The most pieces of floor looked at, and cuts of shadows.
const PIECES: usize = 60_000;
const CUTS: usize = 40_000_000;

/// How closely an angle is found, in radians.
const CLOSE: f64 = 1.0e-4;

/// A wall of the room in plan, the room to its left.
type Wall = [P2; 2];

fn less(a: P2, b: P2) -> P2 {
    [a[0] - b[0], a[1] - b[1]]
}

fn dot(a: P2, b: P2) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

fn far(a: P2, b: P2) -> f64 {
    let by = less(a, b);
    by[0].hypot(by[1])
}

/// How far a place lies from a stretch.
fn from_wall(place: P2, [a, b]: Wall) -> f64 {
    let along = less(b, a);
    let square = dot(along, along);
    let share = if square > 0.0 {
        (dot(less(place, a), along) / square).clamp(0.0, 1.0)
    } else {
        0.0
    };
    far(
        place,
        [0, 1].map(|axis| along[axis].mul_add(share, a[axis])),
    )
}

/// A window as the room sees it: in the frame of its wall, along it, out of the
/// room and up.
#[derive(Clone, Debug, PartialEq)]
pub struct RoomWindow {
    from: P2,
    along: P2,
    /// Out of the room.
    out: P2,
    /// Its sides, and its lower and upper edge.
    across: (f64, f64),
    up: (f64, f64),
    /// How far its outer face lies behind the wall's inner one.
    deep: f64,
}

impl RoomWindow {
    fn place(&self, place: P2) -> P2 {
        let by = less(place, self.from);
        [dot(by, self.along), dot(by, self.out)]
    }

    /// The least distance in plan from the window to what stands before it at a
    /// height and can be seen through it from the room; `None` where nothing
    /// does.
    #[must_use]
    pub fn clear_before(&self, faces: &[Face], height: f64) -> Option<f64> {
        let (left, right) = self.across;
        let deep = self.deep.max(1.0e-6);
        let wide = right - left;
        // Past the lines through opposite corners of both openings nothing is
        // seen.
        let sides = |p: &P2| -> [f64; 3] {
            let spread = (p[1] - deep) * wide / deep;
            [p[1] - deep, p[0] - left + spread, right + spread - p[0]]
        };
        let mut least: Option<f64> = None;
        for face in faces {
            let Some(mut ends) = slice(face, height).map(|ends| ends.map(|end| self.place(end)))
            else {
                continue;
            };
            let mut seen = true;
            for side in 0..3 {
                let (a, b) = (sides(&ends[0])[side], sides(&ends[1])[side]);
                if a < 0.0 && b < 0.0 {
                    seen = false;
                    break;
                }
                if (a < 0.0) != (b < 0.0) {
                    let share = a / (a - b);
                    let cut = [0, 1]
                        .map(|axis| (ends[1][axis] - ends[0][axis]).mul_add(share, ends[0][axis]));
                    ends[usize::from(b < 0.0)] = cut;
                }
            }
            if seen {
                let opening = [[left, self.deep], [right, self.deep]];
                let apart = from_wall(ends[0], opening)
                    .min(from_wall(ends[1], opening))
                    .min(from_wall(opening[0], ends))
                    .min(from_wall(opening[1], ends));
                least = Some(least.map_or(apart, |least: f64| least.min(apart)));
            }
        }
        least
    }
}

/// Where a face lies at a height.
fn slice(face: &Face, height: f64) -> Option<[P2; 2]> {
    let mut ends: Vec<P2> = Vec::new();
    for index in 0..3 {
        let (a, b) = (face[index], face[(index + 1) % 3]);
        if (a[2] < height) != (b[2] < height) {
            let share = (height - a[2]) / (b[2] - a[2]);
            ends.push([0, 1].map(|axis| (b[axis] - a[axis]).mul_add(share, a[axis])));
        }
    }
    (ends.len() == 2).then(|| [ends[0], ends[1]])
}

/// A room by its floor.
#[derive(Clone, Debug, PartialEq)]
pub struct RoomFloor {
    pieces: Vec<[P2; 3]>,
    walls: Vec<Wall>,
    /// The heights the room lies between.
    heights: (f64, f64),
}

/// Why a window cannot be looked through.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoWindow {
    /// It stands at no wall of the room.
    Elsewhere,
    /// It stands in the room's ceiling or slants.
    NotUpright,
}

/// A piece of floor by its middle and how far its corners lie from it.
#[derive(Clone, Copy)]
struct Piece {
    corners: [P2; 3],
    middle: P2,
    round: f64,
}

impl Piece {
    fn new(corners: [P2; 3]) -> Self {
        let middle = middle(&corners);
        let round = corners
            .iter()
            .map(|corner| far(*corner, middle))
            .fold(0.0, f64::max);
        Self {
            corners,
            middle,
            round,
        }
    }

    fn halves(&self) -> [Self; 2] {
        let long = (0..3)
            .max_by(|&a, &b| {
                let size = |index: usize| far(self.corners[index], self.corners[(index + 1) % 3]);
                size(a).total_cmp(&size(b))
            })
            .unwrap_or(0);
        let [a, b, c] = [0, 1, 2].map(|by| self.corners[(long + by) % 3]);
        let half = [0, 1].map(|axis| f64::midpoint(a[axis], b[axis]));
        [Self::new([a, half, c]), Self::new([half, b, c])]
    }
}

/// A piece by the least angle there may be, the smallest first.
struct Hopeful(f64, Piece);

impl PartialEq for Hopeful {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for Hopeful {}

impl PartialOrd for Hopeful {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Hopeful {
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .0
            .total_cmp(&self.0)
            .then(self.1.round.total_cmp(&other.1.round))
            .then(other.1.middle[0].total_cmp(&self.1.middle[0]))
            .then(other.1.middle[1].total_cmp(&self.1.middle[1]))
    }
}

/// Whether the sky is seen from a piece of the floor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Sky {
    Seen,
    Hidden,
    Open,
}

/// The opening of a window from a place, in the plane of its outer face.
struct Opening {
    outer: [P2; 2],
    /// The inner opening as it is seen there, and how far each of its sides may
    /// move for places near by.
    inner: [P2; 2],
    moves: [P2; 2],
    /// How far the place lies before the plane.
    before: f64,
    across: f64,
    /// How far the shadow of what stands outside may move, across and up: the
    /// eye stays at its height, so up only by coming nearer.
    shadows_move: P2,
}

impl Opening {
    /// Its lower left and upper right corner: what is surely open for `by` of
    /// -1, what may be for 1.
    fn sides(&self, by: f64) -> [P2; 2] {
        [
            [0, 1].map(|axis| {
                self.outer[0][axis].max(self.inner[0][axis] - by * self.moves[0][axis])
            }),
            [0, 1].map(|axis| {
                self.outer[1][axis].min(self.inner[1][axis] + by * self.moves[1][axis])
            }),
        ]
    }
}

fn opening(window: &RoomWindow, place: P2, eye: f64, round: f64) -> Option<Opening> {
    let [across, out] = window.place(place);
    let inner = -out;
    let near = inner - round;
    if near <= 1.0e-6 {
        return None;
    }
    let before = inner + window.deep;
    let from = [across, eye];
    let outer = [
        [window.across.0, window.up.0],
        [window.across.1, window.up.1],
    ];
    let steep = [0, 1].map(|axis| {
        let widest = (outer[0][axis] - from[axis])
            .abs()
            .max((outer[1][axis] - from[axis]).abs());
        widest / (near + window.deep)
    });
    Some(Opening {
        inner: outer.map(|corner| {
            [0, 1].map(|axis| (corner[axis] - from[axis]).mul_add(before / inner, from[axis]))
        }),
        moves: outer.map(|corner| {
            [0, 1].map(|axis| {
                round * window.deep / near * (1.0 + (corner[axis] - from[axis]).abs() / near)
            })
        }),
        outer,
        before,
        across,
        shadows_move: [round * (1.0 + steep[0]), round * steep[1]],
    })
}

impl RoomFloor {
    /// The floor of a room given by the faces of its body, turned outwards;
    /// `None` where none looks down.
    #[must_use]
    pub fn of(faces: &[Face]) -> Option<Self> {
        let mut heights = (f64::INFINITY, f64::NEG_INFINITY);
        for corner in faces.iter().flatten() {
            heights = (heights.0.min(corner[2]), heights.1.max(corner[2]));
        }
        let mut pieces = Vec::new();
        for face in faces {
            let plan = face.map(|corner| [corner[0], corner[1]]);
            // Turned outwards, a face looking down runs clockwise from above.
            if area(&plan) < -NO_AREA {
                pieces.push([plan[0], plan[2], plan[1]]);
            }
        }
        if pieces.is_empty() {
            return None;
        }
        let key = |p: P2| p.map(f64::to_bits);
        let mut edges: Vec<(Wall, bool)> = Vec::new();
        let mut known: HashMap<[[u64; 2]; 2], usize> = HashMap::new();
        for piece in &pieces {
            for index in 0..3 {
                let (a, b) = (piece[index], piece[(index + 1) % 3]);
                if let Some(back) = known.remove(&[key(b), key(a)]) {
                    edges[back].1 = false;
                } else {
                    known.insert([key(a), key(b)], edges.len());
                    edges.push(([a, b], true));
                }
            }
        }
        Some(Self {
            pieces,
            walls: edges
                .into_iter()
                .filter(|(_, wall)| *wall)
                .map(|(edge, _)| edge)
                .collect(),
            heights,
        })
    }

    /// How high the floor lies.
    #[must_use]
    pub fn level(&self) -> f64 {
        self.heights.0
    }

    /// How large the floor is.
    #[must_use]
    pub fn area(&self) -> f64 {
        self.pieces.iter().map(|piece| area(piece)).sum()
    }

    /// Whether a place lies on the floor.
    #[must_use]
    pub fn holds(&self, place: P2) -> bool {
        self.pieces.iter().any(|[a, b, c]| {
            [[a, b], [b, c], [c, a]].iter().all(|[p, q]| {
                let (way, by) = (less(**q, **p), less(place, **p));
                way[0] * by[1] - way[1] * by[0] >= 0.0
            })
        })
    }

    /// The window a body is in a wall of the room.
    ///
    /// # Errors
    ///
    /// [`NoWindow`] where it is none.
    pub fn window(&self, faces: &[Face]) -> Result<RoomWindow, NoWindow> {
        let mut up = (f64::INFINITY, f64::NEG_INFINITY);
        for corner in faces.iter().flatten() {
            up = (up.0.min(corner[2]), up.1.max(corner[2]));
        }
        if up.1 <= self.heights.0 || up.0 >= self.heights.1 + DEEP {
            return Err(NoWindow::Elsewhere);
        }
        let mut best: Option<(f64, RoomWindow)> = None;
        for &[a, b] in &self.walls {
            let size = far(a, b);
            if size <= 1.0e-6 {
                continue;
            }
            let along = less(b, a).map(|part| part / size);
            let mut window = RoomWindow {
                from: a,
                along,
                out: [along[1], -along[0]],
                across: (f64::INFINITY, f64::NEG_INFINITY),
                up,
                deep: 0.0,
            };
            let mut out = (f64::INFINITY, f64::NEG_INFINITY);
            for corner in faces.iter().flatten() {
                let [across, by] = window.place([corner[0], corner[1]]);
                window.across = (window.across.0.min(across), window.across.1.max(across));
                out = (out.0.min(by), out.1.max(by));
            }
            let wide = window.across.1 - window.across.0;
            let shared = window.across.1.min(size) - window.across.0.max(0.0);
            let near = out.0 > -0.5 && out.1 > 0.0 && out.0 < DEEP;
            if near && wide > 0.0 && shared > 0.5 * wide {
                window.deep = out.1;
                let thick = out.1 - out.0;
                if best.as_ref().is_none_or(|(least, _)| thick < *least) {
                    best = Some((thick, window));
                }
            }
        }
        match best {
            Some((thick, window)) if thick <= 0.5 && window.deep <= DEEP + 0.5 => Ok(window),
            Some(_) => Err(NoWindow::NotUpright),
            None => {
                let over = faces
                    .iter()
                    .any(|face| self.holds(middle(&face.map(|corner| [corner[0], corner[1]]))));
                Err(if over {
                    NoWindow::NotUpright
                } else {
                    NoWindow::Elsewhere
                })
            }
        }
    }

    /// The stretches of a window's plane the walls of the room hide from a
    /// place, and how far either end may move.
    fn hidden(
        &self,
        window: &RoomWindow,
        opening: &Opening,
        (corners, round): (&[P2], f64),
    ) -> Vec<[(f64, f64); 2]> {
        let mut found = Vec::new();
        let eye = opening.before - window.deep;
        let near = round + 1.0e-6;
        for wall in &self.walls {
            let ends = wall.map(|end| window.place(end));
            let own = ends.iter().all(|end| end[1].abs() < 1.0e-6);
            let outside = ends.iter().all(|end| end[1] > -1.0e-6);
            // How far ahead of the place either end lies.
            let ahead = ends.map(|end| end[1] + eye);
            if own || outside || ahead[0].max(ahead[1]) <= -round {
                continue;
            }
            let crossing = |end: usize| {
                // Where the wall passes beside the place it hides all to that
                // side; within its round, everything.
                let other = 1 - end;
                if ahead[other] <= 2.0 * near {
                    return None;
                }
                let share = (near - ahead[end]) / (ahead[other] - ahead[end]);
                let across =
                    (ends[other][0] - ends[end][0]).mul_add(share.clamp(0.0, 1.0), ends[end][0]);
                let aside = across - opening.across;
                // No place of the floor lies beyond its wall.
                let along = less(wall[1], wall[0]);
                let within = corners.iter().all(|corner| {
                    let by = less(*corner, wall[0]);
                    along[0] * by[1] - along[1] * by[0] >= -1.0e-9
                });
                (aside.abs() > round || within && aside != 0.0)
                    .then(|| (aside.signum() * f64::INFINITY, 0.0))
            };
            let cast = |end: usize| {
                if ahead[end] <= 2.0 * near {
                    return crossing(end);
                }
                let grown = opening.before / ahead[end];
                let at = (ends[end][0] - opening.across).mul_add(grown, opening.across);
                let slant = (at - opening.across).abs() / opening.before;
                let moves = round * opening.before / (ahead[end] - round) * (1.0 + slant);
                Some((at, moves))
            };
            found.push(match (cast(0), cast(1)) {
                (Some(one), Some(other)) if one.0 <= other.0 => [one, other],
                (Some(one), Some(other)) => [other, one],
                _ => [
                    (f64::NEG_INFINITY, f64::INFINITY),
                    (f64::INFINITY, f64::INFINITY),
                ],
            });
        }
        found
    }

    /// Whether the sky is seen through a window from a piece of the floor, what
    /// stands outside given by its faces.
    fn sky(
        &self,
        window: &RoomWindow,
        (piece, off): (&Piece, f64),
        eye: f64,
        (outside, spent): (&[Face], &mut usize),
    ) -> Sky {
        let round = piece.round + off;
        let Some(seen) = opening(window, piece.middle, eye, round) else {
            return Sky::Open;
        };
        let walls = self.hidden(window, &seen, (&piece.corners, round));
        let ring = |by: f64| -> Vec<P2> {
            // Grown by what shadows may move, never shrunk by it here.
            let grown = if by > 0.0 {
                seen.shadows_move
            } else {
                [0.0; 2]
            };
            let [low, high] = seen.sides(by);
            let low = [low[0] - grown[0], (low[1] - grown[1]).max(eye)];
            let high = [high[0] + grown[0], high[1] + grown[1]];
            if low[0] >= high[0] || low[1] >= high[1] {
                Vec::new()
            } else {
                vec![low, [high[0], low[1]], high, [low[0], high[1]]]
            }
        };
        // What is left of the opening from the middle, grown or not.
        let mut left = |by: f64| -> Vec<Vec<P2>> {
            let mut parts = vec![ring(by)];
            parts.retain(|part| area(part) > NO_AREA);
            for wall in &walls {
                let Some((from, to)) = moved(wall, -by) else {
                    continue;
                };
                let mut kept = Vec::new();
                for part in parts {
                    for piece in [clip(&part, |p| from - p[0]), clip(&part, |p| p[0] - to)] {
                        if area(&piece) > NO_AREA {
                            kept.push(piece);
                        }
                    }
                }
                parts = kept;
            }
            for face in outside {
                if parts.is_empty() {
                    break;
                }
                let shadow = shadow(window, &seen, face, eye);
                if area(&shadow) <= NO_AREA {
                    continue;
                }
                let mut kept = Vec::new();
                for part in parts {
                    *spent += 1;
                    if clear_of(&part, &shadow) {
                        kept.push(part);
                    } else {
                        kept.extend(without(&part, &shadow));
                    }
                }
                parts = kept;
            }
            parts
        };
        if left(1.0).is_empty() {
            return Sky::Hidden;
        }
        let clear = left(-1.0).into_iter().any(|part| {
            let mut spot = part.clone();
            for index in 0..part.len() {
                let (a, b) = (part[index], part[(index + 1) % part.len()]);
                let size = far(a, b);
                if size <= 1.0e-9 {
                    continue;
                }
                let way = less(b, a).map(|by| by / size);
                let inwards =
                    way[1].abs() * seen.shadows_move[0] + way[0].abs() * seen.shadows_move[1];
                spot = clip(&spot, |p| {
                    let by = less(*p, a);
                    way[0] * by[1] - way[1] * by[0] - inwards
                });
            }
            area(&spot) > NO_AREA
        });
        if clear { Sky::Seen } else { Sky::Open }
    }

    /// The share of the floor from which some sky is seen through any of the
    /// windows, from `height` above the floor, past the faces standing outside.
    /// Pieces of the floor are told apart until those that are not make up less
    /// than `close` of it. `off` is how far any body may lie from its faces.
    #[must_use]
    pub fn sky_share(
        &self,
        windows: &[RoomWindow],
        outside: &[Face],
        height: f64,
        (close, off): (f64, f64),
    ) -> (f64, f64) {
        let eye = self.heights.0 + height;
        let whole = self.area();
        let mut pending: VecDeque<Piece> =
            self.pieces.iter().map(|piece| Piece::new(*piece)).collect();
        let (mut seen, mut hidden, mut spent, mut looked) = (0.0, 0.0, 0, 0);
        while let Some(piece) = pending.pop_front() {
            let size = area(&piece.corners);
            let mut told = Sky::Hidden;
            for window in windows {
                match self.sky(window, (&piece, off), eye, (outside, &mut spent)) {
                    Sky::Seen => {
                        told = Sky::Seen;
                        break;
                    }
                    Sky::Open => told = Sky::Open,
                    Sky::Hidden => {}
                }
            }
            match told {
                Sky::Seen => seen += size,
                Sky::Hidden => hidden += size,
                Sky::Open => pending.extend(piece.halves()),
            }
            looked += 1;
            let open = (whole - seen - hidden).max(0.0);
            if open <= close * whole || looked >= PIECES || spent >= CUTS {
                break;
            }
        }
        (
            (seen / whole).clamp(0.0, 1.0),
            (1.0 - hidden / whole).clamp(0.0, 1.0),
        )
    }

    /// The horizontal angle the windows open to an eye at a height above the
    /// floor, over the places no farther than `round` from one.
    fn angle(
        &self,
        windows: &[RoomWindow],
        (corners, place): (&[P2], P2),
        eye: f64,
        round: f64,
    ) -> (f64, f64) {
        let (mut least, mut most) = (0.0, 0.0);
        for window in windows {
            if eye <= window.up.0 || eye >= window.up.1 {
                continue;
            }
            let Some(seen) = opening(window, place, eye, round) else {
                most += std::f64::consts::PI;
                continue;
            };
            let walls = self.hidden(window, &seen, (corners, round));
            let turned = |at: f64| ((at - seen.across) / seen.before).atan();
            let wide = |by: f64| -> f64 {
                // What is left between the walls' shadows.
                let [low, high] = seen.sides(by).map(|corner| corner[0]);
                let mut shadows: Vec<(f64, f64)> =
                    walls.iter().filter_map(|wall| moved(wall, -by)).collect();
                shadows.sort_by(|a, b| a.0.total_cmp(&b.0));
                let (mut reached, mut open) = (low, 0.0);
                for (from, to) in shadows.into_iter().chain([(high, high)]) {
                    let end = from.min(high);
                    if end > reached {
                        open += turned(end) - turned(reached);
                    }
                    reached = reached.max(to);
                }
                open
            };
            // From another place the plane lies otherwise turned as well.
            let near = seen
                .sides(0.0)
                .map(|corner| corner[0])
                .into_iter()
                .map(|at| (at - seen.across).hypot(seen.before))
                .fold(f64::INFINITY, f64::min);
            let turn = if near > round {
                2.0 * round / (near - round)
            } else {
                std::f64::consts::PI
            };
            least += (wide(-1.0) - turn).max(0.0);
            most += (wide(1.0) + turn).min(std::f64::consts::PI);
        }
        (least, most)
    }

    /// The horizontal angle the windows open from one place, known to `off`.
    #[must_use]
    pub fn angle_at(&self, windows: &[RoomWindow], place: P2, height: f64, off: f64) -> (f64, f64) {
        self.angle(windows, (&[place], place), self.heights.0 + height, off)
    }

    /// The least horizontal angle the windows open from any place of the floor
    /// at least `inset` from its walls, and one where it is so. `None` where no
    /// place is that far from them.
    #[must_use]
    pub fn least_angle(
        &self,
        windows: &[RoomWindow],
        height: f64,
        (inset, off): (f64, f64),
    ) -> Option<((f64, f64), P2)> {
        let eye = self.heights.0 + height;
        let clear = |place: P2| {
            self.walls
                .iter()
                .map(|wall| from_wall(place, *wall))
                .fold(f64::INFINITY, f64::min)
        };
        let mut best: Option<(f64, P2)> = None;
        let mut pending: BinaryHeap<Hopeful> = self
            .pieces
            .iter()
            .map(|piece| Hopeful(0.0, Piece::new(*piece)))
            .collect();
        let mut looked = 0;
        loop {
            // The most hopeful piece first.
            let Some(Hopeful(low, piece)) = pending.pop() else {
                return best.map(|(angle, place)| ((angle, angle), place));
            };
            looked += 1;
            if let Some((most, place)) = best
                && (low >= most - CLOSE || looked > PIECES)
            {
                return Some(((low.min(most), most), place));
            }
            if looked > 4 * PIECES {
                return None;
            }
            for half in piece.halves() {
                let room = clear(half.middle);
                if room + half.round < inset {
                    continue;
                }
                if room >= inset {
                    let (_, most) = self.angle(windows, (&[half.middle], half.middle), eye, off);
                    if best.is_none_or(|(known, _)| most < known) {
                        best = Some((most, half.middle));
                    }
                }
                let (least, _) =
                    self.angle(windows, (&half.corners, half.middle), eye, half.round + off);
                pending.push(Hopeful(least.max(low), half));
            }
        }
    }
}

/// A wall's shadow grown or, for `by` below zero, shrunk by what its ends may
/// move; `None` where nothing surely is left of it.
fn moved([(from, one), (to, other)]: &[(f64, f64); 2], by: f64) -> Option<(f64, f64)> {
    if one.is_infinite() {
        return (by > 0.0).then_some((f64::NEG_INFINITY, f64::INFINITY));
    }
    let (from, to) = (from - by * one, to + by * other);
    (from < to).then_some((from, to))
}

/// Whether one of two rings lies wholly beside the other along an axis.
fn clear_of(one: &[P2], other: &[P2]) -> bool {
    (0..2).any(|axis| {
        let reach = |ring: &[P2]| {
            ring.iter()
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), p| {
                    (low.min(p[axis]), high.max(p[axis]))
                })
        };
        let (a, b) = (reach(one), reach(other));
        a.1 <= b.0 || b.1 <= a.0
    })
}

/// The shadow a face outside casts on a window's plane from an eye,
/// anticlockwise.
fn shadow(window: &RoomWindow, seen: &Opening, face: &Face, eye: f64) -> Vec<P2> {
    let placed: Vec<P3> = face
        .iter()
        .map(|corner| {
            let [across, out] = window.place([corner[0], corner[1]]);
            [across, out - window.deep, corner[2]]
        })
        .collect();
    let beyond = clip(&placed, |p| p[1]);
    let cast: Vec<P2> = beyond
        .iter()
        .map(|[across, out, up]| {
            let share = seen.before / (seen.before + out);
            [
                (across - seen.across).mul_add(share, seen.across),
                (up - eye).mul_add(share, eye),
            ]
        })
        .collect();
    crate::facing::turned(cast)
}

#[cfg(test)]
mod tests {
    use super::*;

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

    /// A room 4 m wide and 6 m deep, 2.8 m high, its wall towards -y 0.3 m
    /// thick with a window 2 m wide from 0.8 to 2.3 m in its outer face.
    fn room() -> (RoomFloor, RoomWindow) {
        let floor = RoomFloor::of(&block([0.0, 4.0], [0.0, 6.0], [0.0, 2.8])).unwrap();
        let window = floor
            .window(&block([1.0, 3.0], [-0.3, -0.2], [0.8, 2.3]))
            .unwrap();
        (floor, window)
    }

    fn within((low, high): (f64, f64), value: f64, by: f64) -> bool {
        low <= value + 1.0e-9 && value <= high + 1.0e-9 && high - low <= by
    }

    #[test]
    fn a_window_opens_the_angle_its_outer_face_does_from_the_depth_of_the_room() {
        let (floor, window) = room();
        assert!((floor.area() - 24.0).abs() < 1.0e-9);
        assert!((window.deep - 0.3).abs() < 1.0e-9, "{window:?}");
        let windows = [window];
        let deep = floor.angle_at(&windows, [2.0, 5.5], 1.2, 0.0);
        assert!(
            within(deep, 2.0 * (1.0_f64 / 5.8).atan(), 1.0e-9),
            "{deep:?}"
        );
        // From the side the inner opening hides the near end of the outer one.
        let side = floor.angle_at(&windows, [0.5, 2.0], 1.2, 0.0);
        let hand = (2.5_f64 / 2.3).atan() - (0.5_f64 / 2.0).atan();
        assert!(within(side, hand, 1.0e-9), "{side:?} {hand}");
        // Above the window nothing is seen level.
        assert!(floor.angle_at(&windows, [2.0, 3.0], 2.5, 0.0).1 < 1.0e-9);
        // The worst place half a metre off the walls is beside the window.
        let (least, at) = floor.least_angle(&windows, 1.2, (0.5, 0.0)).unwrap();
        let hand = (2.5_f64 / 0.8).atan() - (0.5_f64 / 0.5).atan();
        let far = (2.5_f64 / 5.8).atan() - (0.5_f64 / 5.5).atan();
        assert!(
            within(least, hand.min(far), 0.01),
            "{least:?} {hand} {far} {at:?}"
        );
    }

    #[test]
    fn a_wall_opposite_bounds_the_view_and_the_floor_that_sees_the_sky() {
        let (floor, window) = room();
        let wall = block([-50.0, 54.0], [-10.4, -10.3], [0.0, 6.0]);
        let clear = window.clear_before(&wall, 1.2);
        assert!((clear.unwrap() - 10.0).abs() < 1.0e-9, "{clear:?}");
        assert!(window.clear_before(&wall, 7.0).is_none());
        // Off to the side it is out of sight through the wall's thickness.
        let aside = block([30.0, 31.0], [-1.4, -0.4], [0.0, 6.0]);
        assert!(window.clear_before(&aside, 1.2).is_none());
        // With nothing outside, all but the two corners beside the window sees
        // the sky: up to 0.15 m deep at the wall 1 m from it.
        let all = floor.sky_share(std::slice::from_ref(&window), &[], 0.85, (0.01, 0.0));
        assert!(within(all, 1.0 - 0.15 / 24.0, 0.011), "{all:?}");
        // From 0.85 m the line over the wall's edge at (6 - 0.85) over
        // y + 10.3 passes the window's head at (2.3 - 0.85) over y + 0.3:
        // y = (1.45 * 10.3 - 5.15 * 0.3) / (5.15 - 1.45).
        let share = floor.sky_share(std::slice::from_ref(&window), &wall, 0.85, (0.01, 0.0));
        let hand = (1.45 * 10.3 - 5.15 * 0.3) / 3.7 / 6.0 - 0.15 / 24.0;
        assert!(within(share, hand, 0.011), "{share:?} {hand}");
    }

    #[test]
    fn a_second_window_opens_another_angle_and_lets_more_floor_see_the_sky() {
        let (floor, window) = room();
        let other = floor
            .window(&block([-0.2, -0.1], [4.0, 5.0], [0.8, 2.3]))
            .unwrap();
        let wall = block([-50.0, 54.0], [-10.4, -10.3], [0.0, 6.0]);
        let both = [window.clone(), other.clone()];
        let place = [2.0, 4.5];
        let one = floor
            .angle_at(std::slice::from_ref(&window), place, 1.2, 0.0)
            .0;
        let more = floor.angle_at(&[other], place, 1.2, 0.0).0;
        let together = floor.angle_at(&both, place, 1.2, 0.0).0;
        assert!((together - one - more).abs() < 1.0e-9 && more > 0.3);
        let single = floor.sky_share(&[window], &wall, 0.85, (0.01, 0.0));
        let share = floor.sky_share(&both, &wall, 0.85, (0.01, 0.0));
        assert!(share.0 > single.1 + 0.1, "{share:?} {single:?}");
    }

    /// Round a corner the window is not seen.
    #[test]
    fn a_wing_round_a_corner_sees_nothing() {
        // A wing off to the side behind: 4 to 8 m along x, 3 to 6 m deep, joined
        // by a floor over the corner.
        let floor_at = |x: [f64; 2], y: [f64; 2]| {
            [
                [[x[0], y[0], 0.0], [x[1], y[1], 0.0], [x[1], y[0], 0.0]],
                [[x[0], y[0], 0.0], [x[0], y[1], 0.0], [x[1], y[1], 0.0]],
            ]
        };
        let mut faces: Vec<Face> = Vec::new();
        faces.extend(floor_at([0.0, 4.0], [0.0, 3.0]));
        faces.extend(floor_at([0.0, 4.0], [3.0, 6.0]));
        faces.extend(floor_at([4.0, 8.0], [3.0, 6.0]));
        faces.push([[0.0, 0.0, 2.8], [4.0, 0.0, 2.8], [4.0, 3.0, 2.8]]);
        let floor = RoomFloor::of(&faces).unwrap();
        let window = floor
            .window(&block([1.0, 3.0], [-0.3, -0.2], [0.8, 2.3]))
            .unwrap();
        let windows = [window];
        assert!(floor.angle_at(&windows, [7.5, 3.5], 1.2, 0.0).1 < 1.0e-9);
        assert!(floor.angle_at(&windows, [2.0, 5.5], 1.2, 0.0).0 > 0.3);
        // From (7, 6) past the corner at (4, 3) one looks to (1, 0).
        let past = floor.angle_at(&windows, [6.0, 6.0], 1.2, 0.0);
        assert!(past.0 > 0.0 && past.1 < 0.3, "{past:?}");
        let share = floor.sky_share(&windows, &[], 0.85, (0.02, 0.0));
        assert!(share.0 > 0.6 && share.1 < 0.95, "{share:?}");
    }

    #[test]
    fn a_window_of_another_room_or_in_the_ceiling_is_none() {
        let (floor, _) = room();
        let other = block([10.0, 12.0], [-0.3, -0.2], [0.8, 2.3]);
        assert_eq!(floor.window(&other), Err(NoWindow::Elsewhere));
        let above = block([1.0, 2.0], [2.0, 3.0], [2.8, 2.9]);
        assert_eq!(floor.window(&above), Err(NoWindow::NotUpright));
        let upstairs = block([1.0, 3.0], [-0.3, -0.2], [3.9, 5.3]);
        assert_eq!(floor.window(&upstairs), Err(NoWindow::Elsewhere));
    }
}
