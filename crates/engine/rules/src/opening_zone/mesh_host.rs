//! A host whose body is not one straight extrusion (a face set or a B-rep),
//! read from its measured surface (#534).
//!
//! The body set states such a host's kind but no section, so three things
//! are read from the surface:
//!
//! - **Its axes** ([`body_axes`]): the directions most of its faces look
//!   along, never its placement's, which a file may leave unturned under a
//!   turned body. The placement only settles which of them a rule's axis
//!   names, and only where it runs along one.
//! - **The box around it**, along those axes. Its sides are attained, so an
//!   opening past one lies outside, and one too near a side is too near the
//!   host's end, which is there or nearer. An opening cut out of the mesh
//!   may have taken a whole end with it; then the host is refused
//!   ([`own_ends`]).
//! - **Whether it fills that box**, its openings aside ([`filled`]). Only
//!   then does lying inside the box, or far from its sides, say the same of
//!   the host. A host shown to fill it is judged as the extrusion it stands
//!   for; of any other only the box is known, used the one way it proves
//!   something ([`super::face::Measured::loose`]).

use axioval_engine::{NotEvaluatedReason, ObjectFrameServiceHandle, RelationshipKind, RuleContext};
use axioval_ir::{Evidence, Object, ObjectId};

use super::face::{Axis, FaceAxes, Host, Measured, Span, Vector, dot, minus};
use super::void::{ON_SIDE, Surface, cited, off_box};
use crate::body_facts::BodyFacts;
use crate::support::{Traversal, Unavailable};

/// How nearly two directions of faces must agree to be one, as the cosine of
/// about 1e-4 rad.
const ALONG: f64 = 1.0 - 5e-9;

/// How much longer one side of a host must be than another for their
/// lengths to tell which is which.
const LONGER: f64 = 1.5;

/// How much more area the faces along a host's axes must have than those
/// along any other set, the faces along both left out.
const CLEARER: f64 = 1.25;

/// The cosine of the most a host may lean and still have an upright axis:
/// 30 degrees.
const UPRIGHT: f64 = 0.866;

/// How many directions faces may look in before a body counts as curved.
const DIRECTIONS: usize = 256;

/// Why `host` is not read as the straight extrusion the body set states;
/// `None` where it is one, or its body cannot be read at all, for the reader
/// of the body set to say.
pub(super) fn unswept(
    context: &RuleContext<'_>,
    host: &ObjectId,
) -> Option<(String, Vec<Evidence>)> {
    let object = context.project.object(host)?;
    let mut facts = BodyFacts::of(context, object).ok()?;
    let why = super::face::unswept(&mut facts, "host").ok()??;
    Some((why, facts.into_evidence()))
}

/// The openings the source states of a host, and of each whether the rule
/// may measure it; or why they are not known.
#[derive(Clone, Hash, PartialEq, Eq)]
pub(super) struct Openings(Result<Vec<(ObjectId, bool)>, String>);

impl Openings {
    pub(super) fn of(
        context: &RuleContext<'_>,
        host: &ObjectId,
        may_measure: impl Fn(&Object) -> bool,
    ) -> Self {
        let voids = format!(
            "{}:forward",
            RelationshipKind::Voids.relationship().as_str()
        );
        let universe: Vec<&Object> = context.project.objects().collect();
        Self(
            Traversal::path(&[voids])
                .and_then(|path| path.related(context, host, &universe))
                .map(|(openings, _)| {
                    openings
                        .into_iter()
                        .filter_map(|id| context.project.object(&id))
                        .map(|opening| (opening.id.clone(), may_measure(opening)))
                        .collect()
                })
                .map_err(|(_, why)| why),
        )
    }
}

/// Reads `host`, whose stated body `why` it is no straight extrusion names,
/// from its measured surface.
pub(super) fn read(
    context: &RuleContext<'_>,
    host: &ObjectId,
    why: &str,
    faces: FaceAxes,
    openings: &Openings,
    mut evidence: Vec<Evidence>,
) -> Result<Host, Unavailable> {
    let refused = |reason: NotEvaluatedReason, cause: String| {
        (
            reason,
            message!("host {host}: {why}, and {cause}", host, why, cause),
        )
    };
    let surface = Surface::measured(context, host, false).map_err(|(reason, cause)| {
        refused(
            reason,
            message!("its body cannot be measured: {cause}", cause),
        )
    })?;
    let stated = context
        .services
        .get::<ObjectFrameServiceHandle>()
        .and_then(|frames| frames.object_frame(host).ok())
        .map(|frame| {
            let frame = frame.frame();
            [frame.right(), frame.forward(), frame.up()].map(|axis| axis.components())
        });
    let axes = body_axes(&surface, stated, faces)
        .map_err(|cause| refused(NotEvaluatedReason::IncompleteEvidence, cause))?;
    let base = surface.corners[0];
    let (_, spans) = surface.along(base, axes);
    // As an extrusion states it: from its foot, about its section's middle.
    let starts = [
        spans[0].0,
        f64::midpoint(spans[1].0, spans[1].1),
        f64::midpoint(spans[2].0, spans[2].1),
    ];
    let origin =
        [0, 1, 2].map(|i| base[i] + (0..3).map(|axis| axes[axis][i] * starts[axis]).sum::<f64>());
    let slack = surface.slack(origin);
    let (placed, spans) = surface.along(origin, axes);
    let frame = (origin, axes);
    let voids = stated_voids(context, openings, frame)
        .and_then(|voids| own_ends(&voids, spans).map(|()| voids))
        .map_err(|cause| refused(NotEvaluatedReason::IncompleteEvidence, cause))?;
    let (off, loose) = match filled(&surface, &placed, spans, slack, &voids) {
        Ok(off) => (off, None),
        Err(cause) => (
            0.0,
            Some(message!(
                "its host's body is read from its mesh, of which only the box around it is known: {cause}",
                cause
            )),
        ),
    };
    evidence.push(cited(host));
    let kind = BodyFacts::of(
        context,
        context.project.object(host).ok_or_else(|| {
            refused(
                NotEvaluatedReason::IncompleteEvidence,
                "it is not in the project".to_owned(),
            )
        })?,
    )
    .and_then(|mut facts| facts.text("Kind"))
    .ok()
    .flatten()
    .unwrap_or_else(|| "body of several items".to_owned());
    Ok(Host::measured(
        surface.origin.point_to_model(origin),
        axes,
        spans,
        kind,
        Measured {
            doubt: slack + off,
            loose,
        },
        evidence,
    ))
}

fn cross(a: Vector, b: Vector) -> Vector {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn scaled(a: Vector, by: f64) -> Vector {
    a.map(|value| value * by)
}

/// `a` with length one, and its length; `None` for none.
fn unit(a: Vector) -> Option<(Vector, f64)> {
    let length = dot(a, a).sqrt();
    (length > 0.0).then(|| (scaled(a, 1.0 / length), length))
}

/// The area vector of a triangle: its outward normal, twice its area long.
fn normal([a, b, c]: [Vector; 3]) -> Vector {
    cross(minus(b, a), minus(c, a))
}

/// The host's own axes, as a rule's `extrusion`, `profile-x` and `profile-y`
/// name them, or why they are not certain.
///
/// The three directions square to each other along which most of its faces
/// look are its axes; a set nearly as good leaves them open. An axis is then
/// what an extrusion of that body would call it:
///
/// - with `height_axis` `extrusion` (a wall raised from its plan) the
///   extrusion runs up, the length along the longer of the other two;
/// - with `length_axis` `extrusion` (a beam) it runs along the longest, the
///   height along the more upright of the others;
/// - otherwise (a slab) it runs through the thinnest; the height is the
///   upright one, and where neither is, both run along the placement's X and
///   Y.
///
/// Sides within half again of each other do not tell which is longer; the
/// placement does, where its axis runs along the longer one.
fn body_axes(
    surface: &Surface,
    placement: Option<[Vector; 3]>,
    faces: FaceAxes,
) -> Result<[Vector; 3], String> {
    let found = square_axes(surface)?;
    let (_, spans) = surface.along(surface.corners[0], found);
    let size = spans.map(|(low, high)| high - low);
    let up = |axis: usize| found[axis][2].abs();
    // The placement's axis `named` runs along `axis`.
    let stated = |named: usize, axis: usize| {
        placement.is_some_and(|frame| dot(frame[named], found[axis]).abs() >= ALONG)
    };
    // The longer of two, where that is certain.
    let longer = |a: usize, b: usize, named: usize| {
        let (long, short) = if size[a] >= size[b] { (a, b) } else { (b, a) };
        (size[long] >= LONGER * size[short] || (size[long] > size[short] && stated(named, long)))
            .then_some((long, short))
    };
    let others = |axis: usize| ((axis + 1) % 3, (axis + 2) % 3);
    let upright = (0..3).find(|axis| up(*axis) >= UPRIGHT);
    let unsure = |what: &str| message!("which of its sides is its {what} is not certain", what);
    let (length, height, through) = if faces.height == Axis::Extrusion {
        let height = upright.ok_or("no side of it runs up")?;
        let (a, b) = others(height);
        let (length, through) = longer(a, b, 0).ok_or_else(|| unsure("length"))?;
        (length, height, through)
    } else if faces.length == Axis::Extrusion {
        let length = (0..3)
            .find(|axis| {
                let (a, b) = others(*axis);
                [a, b]
                    .into_iter()
                    .all(|other| longer(*axis, other, 2).is_some_and(|(long, _)| long == *axis))
            })
            .ok_or_else(|| unsure("length"))?;
        let (a, b) = others(length);
        let (height, through) = if up(a) >= up(b) { (a, b) } else { (b, a) };
        // A sloping beam's height leans, but its breadth lies level.
        let sloping = up(height) >= 1.0 - UPRIGHT && up(through) <= 1e-3;
        if up(height) < UPRIGHT && !sloping {
            return Err(unsure("height"));
        }
        (length, height, through)
    } else {
        let through = (0..3)
            .find(|axis| {
                let (a, b) = others(*axis);
                [a, b]
                    .into_iter()
                    .all(|other| longer(*axis, other, 2).is_some_and(|(_, short)| short == *axis))
            })
            .ok_or_else(|| unsure("thickness"))?;
        let (a, b) = others(through);
        let (length, height) = if up(a) >= UPRIGHT {
            (b, a)
        } else if up(b) >= UPRIGHT {
            (a, b)
        } else {
            // `profile-x` and `profile-y` by the placement's own.
            let [x, y] = [faces.length, faces.height].map(|axis| axis.index() - 1);
            if stated(x, a) && stated(y, b) {
                (a, b)
            } else if stated(x, b) && stated(y, a) {
                (b, a)
            } else {
                return Err(message!(
                    "{unsure}: no side runs up, and its placement runs along none",
                    unsure = unsure("length")
                ));
            }
        };
        (length, height, through)
    };
    // Up, or as the placement runs, or towards higher coordinates.
    let sensed = |axis: usize, role: Axis| {
        let direction = found[axis];
        let named = match role {
            Axis::Extrusion => 2,
            Axis::ProfileX => 0,
            Axis::ProfileY => 1,
        };
        let sense = if up(axis) >= 1.0 - UPRIGHT {
            direction[2]
        } else if stated(named, axis) {
            placement.map_or(1.0, |frame| dot(frame[named], direction))
        } else {
            direction
                .into_iter()
                .reduce(|most, value| {
                    if value.abs() > most.abs() {
                        value
                    } else {
                        most
                    }
                })
                .unwrap_or(1.0)
        };
        scaled(direction, sense.signum())
    };
    let mut axes = [[0.0; 3]; 3];
    for (axis, role) in [
        (length, faces.length),
        (height, faces.height),
        (through, faces.through()),
    ] {
        axes[role.index()] = sensed(axis, role);
    }
    Ok(axes)
}

/// The three directions square to each other along which most of the
/// surface's area looks. The one reading of a body's own axes from its
/// faces; it knows nothing of a rule or a placement.
fn square_axes(surface: &Surface) -> Result<[Vector; 3], String> {
    // Each direction faces look in, either way: that of its largest
    // triangle, and the area looking along it.
    let mut directions: Vec<(Vector, f64)> = Vec::new();
    let mut looking: Vec<(Vector, f64)> = surface
        .triangles
        .iter()
        .filter_map(|triangle| unit(normal(triangle.map(|corner| surface.corners[corner]))))
        .collect();
    looking.sort_by(|a, b| b.1.total_cmp(&a.1));
    for (direction, area) in looking {
        let known = directions
            .iter()
            .position(|(known, _)| dot(*known, direction).abs() >= ALONG);
        if let Some(known) = known {
            directions[known].1 += area;
        } else if directions.len() == DIRECTIONS {
            return Err("its faces look too many ways to have axes".to_owned());
        } else {
            directions.push((direction, area));
        }
    }
    let same = |axis: Vector, axes: &[Vector; 3]| {
        axes.iter().any(|other| dot(*other, axis).abs() >= ALONG)
    };
    // The area looking along `axes`, less that looking along `but` too.
    let area = |axes: &[Vector; 3], but: Option<&[Vector; 3]>| -> f64 {
        directions
            .iter()
            .filter(|(direction, _)| {
                same(*direction, axes) && !but.is_some_and(|but| same(*direction, but))
            })
            .map(|(_, area)| area)
            .sum()
    };
    let mut sets: Vec<[Vector; 3]> = Vec::new();
    for (index, (first, _)) in directions.iter().enumerate() {
        for (other, _) in &directions[index + 1..] {
            let lean = dot(*first, *other);
            if lean.abs() > 1e-4 {
                continue;
            }
            if let Some((other, _)) = unit(minus(*other, scaled(*first, lean))) {
                sets.push([*first, other, cross(*first, other)]);
            }
        }
    }
    let best = sets
        .iter()
        .map(|axes| (*axes, area(axes, None)))
        .reduce(|best, set| if set.1 > best.1 { set } else { best })
        .map(|(axes, _)| axes)
        .ok_or("no two of its faces are square to each other")?;
    // Two sets may share a direction, a wall's face above all: what each has
    // of its own tells which is the body's.
    if sets.iter().any(|other| {
        let own = area(other, Some(&best));
        own > 0.0 && area(&best, Some(other)) < CLEARER * own
    }) {
        return Err("its faces run along more than one set of axes".to_owned());
    }
    Ok(best)
}

/// A plane by its outward unit normal and its distance along it.
#[derive(Clone, Copy)]
struct Plane {
    normal: Vector,
    distance: f64,
}

impl Plane {
    /// How far `point` lies outside.
    fn outside(&self, point: Vector) -> f64 {
        dot(self.normal, point) - self.distance
    }
}

/// The void of an opening stated of the host, in the host's axes.
struct Stated {
    opening: ObjectId,
    surface: Surface,
    corners: Vec<Vector>,
    spans: [Span; 3],
    slack: f64,
}

/// Measures every opening stated of a host, in its axes `frame`.
fn stated_voids(
    context: &RuleContext<'_>,
    openings: &Openings,
    (origin, axes): (Vector, [Vector; 3]),
) -> Result<Vec<Stated>, String> {
    let stated = openings
        .0
        .as_ref()
        .map_err(|why| message!("its openings are not known: {why}", why))?;
    stated
        .iter()
        .map(|(opening, may_measure)| {
            if !may_measure {
                return Err(message!("its opening {opening} is of a kind the rule does not select, so what it takes from the host is not measured", opening));
            }
            let surface = Surface::measured(context, opening, true)
                .map_err(|(_, why)| message!("its opening {opening} cannot be measured: {why}", opening, why))?;
            let slack = surface.slack(origin);
            let (corners, spans) = surface.along(origin, axes);
            Ok(Stated {
                opening: opening.clone(),
                surface,
                corners,
                spans,
                slack,
            })
        })
        .collect()
}

/// Whether every side of the box around the host is the host's own end: a
/// mesh whose openings are cut away ends where one took all of it, short of
/// where the host did. A side is the host's own where the openings reaching
/// past it are, by the boxes around them, too small to cover it.
fn own_ends(voids: &[Stated], spans: [Span; 3]) -> Result<(), String> {
    for axis in 0..3 {
        let others = [(axis + 1) % 3, (axis + 2) % 3];
        for high in [false, true] {
            let covered: f64 = voids
                .iter()
                .filter(|void| {
                    let past = if high {
                        void.spans[axis].1 - spans[axis].1
                    } else {
                        spans[axis].0 - void.spans[axis].0
                    };
                    past > -void.slack
                })
                .map(|void| {
                    others
                        .map(|across| {
                            let (own, whole) = (void.spans[across], spans[across]);
                            (own.1.min(whole.1) - own.0.max(whole.0) + ON_SIDE).max(0.0)
                        })
                        .iter()
                        .product::<f64>()
                })
                .sum();
            let whole: f64 = others
                .map(|across| spans[across].1 - spans[across].0)
                .iter()
                .product();
            if covered >= whole {
                return Err(
                    "its openings may have taken a whole end of it, so where it ended is not \
                     known"
                        .to_owned(),
                );
            }
        }
    }
    Ok(())
}

/// An opening's void as a convex solid in the host's axes.
struct Convex {
    faces: Vec<[Vector; 3]>,
    planes: Vec<Plane>,
    corners: Vec<Vector>,
    /// How far its corners may be off.
    slack: f64,
}

impl Convex {
    fn of(stated: &Stated) -> Result<Self, String> {
        let Stated {
            opening,
            surface,
            corners,
            slack,
            ..
        } = stated;
        let slack = *slack;
        let mut faces: Vec<[Vector; 3]> = surface
            .triangles
            .iter()
            .map(|triangle| triangle.map(|corner| corners[corner]))
            .collect();
        // Placed by axes of either hand, or wound inwards: turned outwards.
        if faces.iter().map(enclosed).sum::<f64>() < 0.0 {
            for face in &mut faces {
                face.swap(1, 2);
            }
        }
        let mut planes: Vec<Plane> = Vec::new();
        for face in &faces {
            let Some((normal, _)) = unit(normal(*face)) else {
                continue;
            };
            let distance = dot(normal, face[0]);
            if !planes.iter().any(|plane| {
                dot(plane.normal, normal) >= 1.0 - 1e-12
                    && (plane.distance - distance).abs() <= 1e-9
            }) {
                planes.push(Plane { normal, distance });
            }
        }
        let convex = planes.iter().all(|plane| {
            corners
                .iter()
                .all(|corner| plane.outside(*corner) <= slack + BULGE)
        });
        if !convex {
            return Err(message!("the void of {opening} is not convex", opening));
        }
        Ok(Self {
            faces,
            planes,
            corners: corners.clone(),
            slack,
        })
    }

    /// How far off this void's surface `face`, a face of the host looking
    /// into it, lies: `None` for one that does not lie in a face of the void.
    fn holds(&self, face: [Vector; 3], slack: f64) -> Option<f64> {
        let reach = ON_SIDE + slack + self.slack;
        let looking = normal(face);
        let twice = dot(looking, looking);
        let [a, b, c] = face;
        let longest = [minus(b, a), minus(c, b), minus(a, c)]
            .into_iter()
            .map(|edge| dot(edge, edge))
            .fold(0.0, f64::max);
        self.planes
            .iter()
            .filter(|plane| {
                // One no wider than corners may be off may look any way.
                let facing = dot(plane.normal, looking);
                facing < 0.0 && facing * facing > 0.25 * twice || twice <= reach * reach * longest
            })
            .filter_map(|plane| {
                let off = face
                    .iter()
                    .map(|corner| plane.outside(*corner).abs())
                    .chain(
                        self.planes
                            .iter()
                            .flat_map(|side| face.iter().map(|corner| side.outside(*corner))),
                    )
                    .fold(0.0, f64::max);
                (off <= reach).then_some(off)
            })
            .min_by(f64::total_cmp)
    }

    /// Whether a face of either parts the two.
    fn apart(&self, other: &Self) -> bool {
        let parts = |one: &Self, two: &Self| {
            one.planes.iter().any(|plane| {
                two.corners
                    .iter()
                    .all(|corner| plane.outside(*corner) >= -(one.slack + two.slack + BULGE))
            })
        };
        parts(self, other) || parts(other, self)
    }

    /// The volume it shares with the box `spans`.
    fn within(&self, spans: [Span; 3]) -> f64 {
        let reach = ON_SIDE + self.slack;
        // Beside the box, or touching it.
        if (0..3).any(|axis| {
            let of = |pick: fn(f64, f64) -> f64, from: f64| {
                self.corners
                    .iter()
                    .map(|corner| corner[axis])
                    .fold(from, pick)
            };
            let (low, high) = (of(f64::min, f64::INFINITY), of(f64::max, f64::NEG_INFINITY));
            high.min(spans[axis].1) - low.max(spans[axis].0) <= reach
        }) {
            return 0.0;
        }
        let sides = sides(spans);
        let middle = spans.map(|(low, high)| f64::midpoint(low, high));
        let from = |ring: Vec<Vector>| -> f64 {
            let ring: Vec<Vector> = ring.iter().map(|point| minus(*point, middle)).collect();
            (1..ring.len().max(2) - 1)
                .map(|i| enclosed(&[ring[0], ring[i], ring[i + 1]]))
                .sum()
        };
        // Its own faces inside the box, and the box's sides inside it; a face
        // in a side counts as the side's.
        let own: f64 = self
            .faces
            .iter()
            .filter(|face| {
                !sides.iter().any(|(side, _)| {
                    face.iter()
                        .all(|corner| side.outside(*corner).abs() <= reach)
                })
            })
            .map(|face| {
                from(
                    sides
                        .iter()
                        .fold(face.to_vec(), |ring, (side, _)| clipped(&ring, side)),
                )
            })
            .sum();
        let shared: f64 = sides
            .into_iter()
            .map(|(side, ring)| {
                from(
                    self.planes
                        .iter()
                        // A face of the void in this side bounds it there.
                        .filter(|plane| {
                            dot(plane.normal, side.normal) < ALONG
                                || (plane.distance - side.distance).abs() > reach
                        })
                        .fold(ring, |ring, plane| clipped(&ring, plane)),
                )
            })
            .sum();
        own + shared
    }
}

/// How far a corner of a convex void may lie outside its faces' planes.
const BULGE: f64 = 1e-6;

/// The signed volume between a triangle and the origin.
fn enclosed(face: &[Vector; 3]) -> f64 {
    dot(face[0], cross(face[1], face[2])) / 6.0
}

/// The sides of the box `spans`, each its plane and its corners, looking
/// out.
fn sides(spans: [Span; 3]) -> Vec<(Plane, Vec<Vector>)> {
    let mut sides = Vec::new();
    for axis in 0..3 {
        let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
        for (sense, at) in [(-1.0, spans[axis].0), (1.0, spans[axis].1)] {
            let mut normal = [0.0; 3];
            normal[axis] = sense;
            let corner = |a: f64, b: f64| {
                let mut point = [0.0; 3];
                (point[axis], point[u], point[v]) = (at, a, b);
                point
            };
            let mut ring = vec![
                corner(spans[u].0, spans[v].0),
                corner(spans[u].1, spans[v].0),
                corner(spans[u].1, spans[v].1),
                corner(spans[u].0, spans[v].1),
            ];
            if sense < 0.0 {
                ring.reverse();
            }
            sides.push((
                Plane {
                    normal,
                    distance: sense * at,
                },
                ring,
            ));
        }
    }
    sides
}

/// The part of a convex ring not outside `plane`.
fn clipped(ring: &[Vector], plane: &Plane) -> Vec<Vector> {
    let mut kept = Vec::with_capacity(ring.len() + 1);
    for (index, point) in ring.iter().enumerate() {
        let next = ring[(index + 1) % ring.len()];
        let (here, there) = (plane.outside(*point), plane.outside(next));
        if here <= 0.0 {
            kept.push(*point);
        }
        if (here < 0.0 && there > 0.0) || (here > 0.0 && there < 0.0) {
            let at = here / (here - there);
            kept.push([0, 1, 2].map(|i| point[i] + at * (next[i] - point[i])));
        }
    }
    kept
}

/// The most volume that may be missing between a host with its openings and
/// its box: a litre, and no more than the doubt of their surfaces explains.
const MISSING: f64 = 1e-3;

/// Shows that the host fills the box `spans` but for the voids of its
/// openings, and how far its surface may lie off that; or says why not.
///
/// An uncut host is shown to be the box itself ([`off_box`]). In a cut one,
/// some faces lie inside the box. Each must lie in a face of the void of one
/// of its openings, looking into it, the voids convex and apart. Then the
/// host's surface runs only along the box's sides and the voids' faces, so
/// each part these cut the box into, a void or a piece between them, is
/// wholly of the host or wholly not. A void a face looks into is not. The
/// volume then tells of the pieces: with the voids it makes up the box's,
/// so no piece is missing but one smaller than the doubt of that sum, itself
/// at most [`MISSING`], and walled off by openings on every side the box
/// does not close. Without the openings cut, the host was the box.
fn filled(
    surface: &Surface,
    placed: &[Vector],
    spans: [Span; 3],
    slack: f64,
    stated: &[Stated],
) -> Result<f64, String> {
    if let Some(off) = off_box(placed, &surface.triangles, spans, slack) {
        return Ok(off.into_iter().fold(0.0, f64::max));
    }
    if spans
        .iter()
        .any(|(low, high)| high - low <= 4.0 * (ON_SIDE + slack))
    {
        return Err("it is too thin to tell its sides apart".to_owned());
    }
    let mut off = 0.0_f64;
    let mut inside: Vec<[Vector; 3]> = Vec::new();
    let mut volume = 0.0;
    for triangle in &surface.triangles {
        let face = triangle.map(|corner| placed[corner]);
        volume += enclosed(&face);
        let on_side = (0..3)
            .flat_map(|axis| [(axis, spans[axis].0), (axis, spans[axis].1)])
            .map(|(axis, at)| {
                face.iter()
                    .map(|corner| (corner[axis] - at).abs())
                    .fold(0.0, f64::max)
            })
            .fold(f64::INFINITY, f64::min);
        if on_side <= ON_SIDE {
            off = off.max(on_side);
        } else {
            inside.push(face);
        }
    }
    if volume < 0.0 {
        volume = -volume;
        for face in &mut inside {
            face.swap(1, 2);
        }
    }
    let mut voids: Vec<(Convex, bool)> = Vec::new();
    let mut unread = Vec::new();
    for void in stated {
        match Convex::of(void) {
            Ok(void) => voids.push((void, false)),
            Err(why) => unread.push(why),
        }
    }
    for face in inside {
        let held = voids
            .iter()
            .enumerate()
            .filter_map(|(index, (void, _))| Some((void.holds(face, slack)?, index)))
            .min_by(|a, b| a.0.total_cmp(&b.0));
        let Some((by, index)) = held else {
            return Err(match unread.first() {
                Some(why) => message!("it does not fill that box, and {why}", why),
                None if stated.is_empty() => {
                    "it does not fill that box, and no opening is stated that takes the rest"
                        .to_owned()
                }
                None => "it does not fill that box: a face inside belongs to none of its openings"
                    .to_owned(),
            });
        };
        off = off.max(by);
        voids[index].1 = true;
    }
    let cut: Vec<&Convex> = voids
        .iter()
        .filter(|(_, cut)| *cut)
        .map(|(void, _)| void)
        .collect();
    if cut
        .iter()
        .enumerate()
        .any(|(index, void)| cut[index + 1..].iter().any(|other| !void.apart(other)))
    {
        return Err("its openings run into each other".to_owned());
    }
    let size = spans.map(|(low, high)| high - low);
    let around = 2.0 * (size[0] * size[1] + size[1] * size[2] + size[2] * size[0]);
    let taken: f64 = cut.iter().map(|void| void.within(spans)).sum();
    let missing = size[0] * size[1] * size[2] - volume - taken;
    let doubt = cut.iter().map(|void| void.slack).fold(slack, f64::max) + off + 1e-9;
    if missing.abs() > (4.0 * around * doubt).min(MISSING) {
        return Err(
            "it does not fill that box: a part its openings do not take is missing".to_owned(),
        );
    }
    Ok(off)
}
