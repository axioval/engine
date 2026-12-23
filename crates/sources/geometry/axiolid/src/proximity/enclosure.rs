//! Whether one body lies inside another whose surface it does not meet
//! (#542): what a distance between surfaces does not say.
//!
//! **Pieces.** Two bodies whose surfaces are apart share material exactly
//! when a whole connected piece of one's surface lies inside the other: the
//! boundary of what they share is made of points of either surface inside
//! the other body, and a connected piece that never meets a surface stays on
//! one side of it. So one point decides a piece, and every piece is asked: a
//! body of several items may have one of them inside a wall and the rest
//! beside it, whatever its first vertex says.
//!
//! **Inside** is inside the material, by winding number: a cavity's surface,
//! wound against the body around it, brings the number back to zero there,
//! and items running into one another only raise it. A whole measured
//! through its parts is asked part by part, as the union it is, so a part
//! wound the other way round than its neighbour is no cavity of it. An open
//! surface has no inside, and does not say there is none: a piece standing
//! within its box is undecided.
//!
//! **Tessellations.** The true surfaces lie within the pair's combined
//! deviation `d` of the meshes, together. Moving a closed surface by at most
//! `d` changes which side a point is on only within `d` of it. So a vertex
//! farther than `d` from the other mesh is on the same side of the true
//! surface, and so is the true point it stands for. Where the meshes are
//! farther apart than `d`, any vertex decides its piece; where they are not,
//! a vertex that is far enough does, and a piece without one is undecided.
//!
//! **Cost.** A piece whose box does not lie in the other body's box is not
//! inside it. Only what passes that asks for a winding number, one per piece
//! and body around it.

use std::sync::OnceLock;

use axiolid_core::Point3;
use axiolid_mesh::TriMesh;
use axioval_engine::{BodyContainment, Bounds3, Enclosure, ProximityError};

use super::zero_area::{Surface, TOO_NEAR, zero_area};
use super::{Body, LINEAR_TOLERANCE, Winding, surface_distance};

/// The body around a piece leaves its surface open.
const OPEN: &str = "the body around is an open surface, which has no inside to be in";

/// Every vertex of a piece lies within the deviations of the other surface.
const WITHIN_DEVIATION: &str =
    "the surfaces are no farther apart than their tessellations may be off";

/// How many vertices of a piece are asked, one after the other, where
/// zero-area triangles left out of the winding number are too near.
const ASKED: usize = 8;

/// The connected pieces of a body's surface, found when first asked for.
#[derive(Default)]
pub(crate) struct Pieces(OnceLock<Option<Split>>);

struct Split {
    pieces: Vec<Piece>,
    /// The box around the open pieces; `None` where every piece is closed.
    open: Option<Bounds3>,
    /// The closed pieces alone, where there are open ones too.
    closed: Option<Surface>,
}

struct Piece {
    /// Its triangles, as the body indexes them.
    triangles: Vec<usize>,
    bounds: Bounds3,
}

impl Pieces {
    /// The split of `body`, whose pieces these are.
    fn of<'b>(body: &'b Body<'_>) -> Result<&'b Split, ProximityError> {
        body.pieces
            .0
            .get_or_init(|| split(body))
            .as_ref()
            .ok_or_else(|| {
                ProximityError::Unmeasured(message!(
                    "the mesh of {object} cannot be split into its pieces",
                    object = body.key.object
                ))
            })
    }
}

/// The least box around `boxes`; `None` for none.
fn around(boxes: impl Iterator<Item = Bounds3>) -> Option<Bounds3> {
    boxes.reduce(|a, b| {
        let (mut min, mut max) = (a.min(), a.max());
        for axis in 0..3 {
            min[axis] = min[axis].min(b.min()[axis]);
            max[axis] = max[axis].max(b.max()[axis]);
        }
        Bounds3::try_new(min, max)
            .unwrap_or_else(|_| unreachable!("the box around two boxes is well-formed"))
    })
}

fn split(body: &Body<'_>) -> Option<Split> {
    let mut pieces = Vec::new();
    let mut open = Vec::new();
    let mut closed = Vec::new();
    for piece in crate::shell::pieces(body.mesh)? {
        // Zero-area triangles alone bound nothing and hold nothing.
        if piece
            .triangles
            .iter()
            .all(|triangle| zero_area(&body.soup.items[*triangle]))
        {
            continue;
        }
        let bounds = around(piece.triangles.iter().map(|at| body.soup.boxes[*at]))?;
        if !body.solid {
            if piece.closed {
                closed.extend(
                    piece
                        .triangles
                        .iter()
                        .flat_map(|at| &body.mesh.indices[3 * at..3 * at + 3]),
                );
            } else {
                open.push(bounds);
            }
        }
        pieces.push(Piece {
            triangles: piece.triangles,
            bounds,
        });
    }
    let closed = (!closed.is_empty())
        .then(|| Surface::without_zero_area(&TriMesh::new(body.mesh.positions.clone(), closed)));
    Some(Split {
        pieces,
        open: around(open.into_iter()),
        closed,
    })
}

/// Whether `inner` lies in `outer` grown by `margin`.
fn holds(outer: &Bounds3, inner: &Bounds3, margin: f64) -> bool {
    (0..3).all(|axis| {
        outer.min()[axis] - margin <= inner.min()[axis]
            && inner.max()[axis] <= outer.max()[axis] + margin
    })
}

/// Where a piece, or a body, lies against another one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Place {
    /// All of it inside.
    Inside,
    /// Some pieces of it inside, not all.
    Partly,
    Outside,
    Undecided(&'static str),
}

/// How far apart two bodies' meshes lie, and how far the true surfaces may
/// lie from them, together.
#[derive(Clone, Copy)]
pub(super) struct Apart {
    pub(super) separation: f64,
    pub(super) deviation: f64,
}

impl Apart {
    /// How far from the other mesh a vertex must lie to be surely on the
    /// same side of the true surface.
    pub(super) fn margin(self) -> f64 {
        if self.deviation > 0.0 {
            self.deviation + LINEAR_TOLERANCE
        } else {
            0.0
        }
    }
    /// Whether every point of either surface does.
    fn clear(self) -> bool {
        self.separation > self.margin()
    }
}

/// Where `inner` lies against the union of `outer`, the parts of one body,
/// which it is `apart` from.
fn place(inner: &Body<'_>, outer: &[Body<'_>], apart: Apart) -> Result<Place, ProximityError> {
    let slack = if apart.clear() { 0.0 } else { apart.margin() };
    let mut around: Vec<Around<'_>> = Vec::new();
    for part in outer {
        if part.soup.bounds.gap(&inner.soup.bounds) <= slack {
            around.push(Around {
                body: part,
                winding: None,
            });
        }
    }
    if around.is_empty() {
        return Ok(Place::Outside);
    }
    let pieces = &Pieces::of(inner)?.pieces;
    let (mut inside, mut undecided) = (0_usize, None);
    for piece in pieces {
        let mut open = None;
        let mut held = false;
        for part in &mut around {
            match part.place(inner, piece, apart, slack)? {
                Place::Inside => {
                    held = true;
                    break;
                }
                Place::Undecided(why) => open = open.or(Some(why)),
                Place::Partly | Place::Outside => {}
            }
        }
        if held {
            inside += 1;
        } else {
            undecided = undecided.or(open);
        }
    }
    Ok(match (inside, undecided) {
        (0, Some(why)) => Place::Undecided(why),
        (0, None) => Place::Outside,
        (count, _) if count == pieces.len() => Place::Inside,
        _ => Place::Partly,
    })
}

/// One part of the body around, its winding number prepared when first
/// asked for.
struct Around<'a> {
    body: &'a Body<'a>,
    winding: Option<Winding<'a>>,
}

impl<'a> Around<'a> {
    /// The winding number of the part's closed pieces; `None` where it has
    /// none.
    fn winding(&mut self) -> Result<Option<&Winding<'a>>, ProximityError> {
        if self.winding.is_none() {
            self.winding = if self.body.solid {
                Some(self.body.winding()?)
            } else if let Some(surface) = &Pieces::of(self.body)?.closed {
                Some(Winding::prepare(surface.mesh(), surface.omitted_area())?)
            } else {
                None
            };
        }
        Ok(self.winding.as_ref())
    }

    /// Where `piece` of `inner` lies against this part.
    fn place(
        &mut self,
        inner: &Body<'_>,
        piece: &Piece,
        apart: Apart,
        slack: f64,
    ) -> Result<Place, ProximityError> {
        if !holds(&self.body.soup.bounds, &piece.bounds, slack) {
            return Ok(Place::Outside);
        }
        if !self.body.solid
            && Pieces::of(self.body)?
                .open
                .is_some_and(|open| holds(&open, &piece.bounds, slack))
        {
            return Ok(Place::Undecided(OPEN));
        }
        let body = self.body;
        let Some(winding) = self.winding()? else {
            return Ok(Place::Outside);
        };
        let decided = |inside: bool| {
            if inside {
                Place::Inside
            } else {
                Place::Outside
            }
        };
        let vertices = || {
            piece
                .triangles
                .iter()
                .flat_map(|triangle| inner.soup.items[*triangle])
        };
        if apart.clear() {
            for point in vertices().take(ASKED) {
                if let Some(inside) = winding.inside(point, || surface_distance(point, body))? {
                    return Ok(decided(inside));
                }
            }
            return Ok(Place::Undecided(TOO_NEAR));
        }
        let mut last: Option<Point3> = None;
        for point in vertices() {
            if last == Some(point) {
                continue;
            }
            last = Some(point);
            let depth = surface_distance(point, body)?;
            if depth > apart.margin()
                && let Some(inside) = winding.inside(point, || Ok(depth))?
            {
                return Ok(decided(inside));
            }
        }
        Ok(Place::Undecided(WITHIN_DEVIATION))
    }
}

/// Whether either of two bodies lies inside the other, each given whole and
/// as the parts it holds the other in (none for a body that is not asked).
/// The subject is asked first; a whole body inside goes before a part, and
/// both before an open question.
pub(super) fn enclosure(
    (subject, subject_parts): (&Body<'_>, &[Body<'_>]),
    (counterpart, counterpart_parts): (&Body<'_>, &[Body<'_>]),
    apart: Apart,
) -> Result<Enclosure, ProximityError> {
    // A measurement the kernel refuses leaves the question open, and the
    // distance as it was measured.
    let place = |inner: &Body<'_>, outer: &[Body<'_>]| match place(inner, outer, apart) {
        Err(ProximityError::Refused(why)) => Ok(Place::Undecided(why)),
        other => other,
    };
    let of_subject = place(subject, counterpart_parts)?;
    if of_subject == Place::Inside {
        return Ok(Enclosure::Inside(BodyContainment::SubjectInsideCounterpart));
    }
    Ok(match (of_subject, place(counterpart, subject_parts)?) {
        (_, Place::Inside) => Enclosure::Inside(BodyContainment::CounterpartInsideSubject),
        (Place::Partly, _) => Enclosure::Inside(BodyContainment::SubjectPartInsideCounterpart),
        (_, Place::Partly) => Enclosure::Inside(BodyContainment::CounterpartPartInsideSubject),
        (Place::Undecided(why), _) | (_, Place::Undecided(why)) => Enclosure::Undecided(why),
        _ => Enclosure::Outside,
    })
}
