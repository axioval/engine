//! The bodies in the sight field of a crossing (#646).
//!
//! From an eye on one line at a stated distance before it crosses another, the
//! places along a stretch of the other line are seen over a field: in plan the
//! triangles from the eye to each piece of the other line, in height a band
//! above the plane through the eye's and the piece's own heights. Each piece is
//! straight but for its sag, so the field is made of prisms, and a face of a
//! body is cut by their sides: what is left of it lies in the field. The outer
//! sides are moved out by every error for a body that surely stands clear, and
//! in for one that surely does not.

use axioval_engine::{
    AlignmentError, SightField, SightFieldBody, SightFieldRequest, SightFieldView,
};

use super::pair::{Line, Pair};
use super::section::{Solid, solid};
use super::{Centreline, IfcAlignmentService, evidence, slack, stations};

/// How far a piece of the other line may leave its straight one, in metres.
const SAG: f64 = 1.0e-3;

/// How much of a line may lie beyond a crossing without being a way to it.
const STUB: f64 = 1.0;

/// The most pieces a stretch is taken in.
const MOST: usize = 20_000;

type P3 = [f64; 3];

/// Where `normal · p <= at`.
struct Side {
    normal: P3,
    at: f64,
    /// Whether nothing of the field lies beyond it.
    outer: bool,
}

/// A piece of the field.
struct Prism {
    sides: Vec<Side>,
    /// The height of its lower side over a place.
    floor: [f64; 3],
}

fn dot(a: P3, b: P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

impl Prism {
    /// From the eye to the piece from `a` to `b` of the other line, between
    /// `low` and `high` above the plane through the three. `None` where they
    /// lie on one line in plan.
    fn new(eye: P3, [a, b]: [P3; 2], (low, high): (f64, f64), ends: [bool; 2]) -> Option<Self> {
        let (u, v) = (
            [a[0] - eye[0], a[1] - eye[1], a[2] - eye[2]],
            [b[0] - eye[0], b[1] - eye[1], b[2] - eye[2]],
        );
        let turn = u[0] * v[1] - u[1] * v[0];
        if turn.abs() <= 1.0e-9 {
            return None;
        }
        // The plane's height is `x · dx + y · dy + rest`.
        let dx = (u[2] * v[1] - v[2] * u[1]) / turn;
        let dy = (v[2] * u[0] - u[2] * v[0]) / turn;
        let rest = eye[2] - dx * eye[0] - dy * eye[1];
        let steep = (1.0 + dx * dx + dy * dy).sqrt();
        let mut sides = vec![
            Side {
                normal: [dx / steep, dy / steep, -1.0 / steep],
                at: -(rest + low) / steep,
                outer: true,
            },
            Side {
                normal: [-dx / steep, -dy / steep, 1.0 / steep],
                at: (rest + high) / steep,
                outer: true,
            },
        ];
        for (from, to, outer) in [(eye, a, ends[0]), (a, b, true), (b, eye, ends[1])] {
            let way = [to[0] - from[0], to[1] - from[1]];
            let size = way[0].hypot(way[1]);
            if size <= 1.0e-9 {
                return None;
            }
            let sign = turn.signum();
            let normal = [sign * way[1] / size, -sign * way[0] / size, 0.0];
            sides.push(Side {
                normal,
                at: dot(normal, from),
                outer,
            });
        }
        Some(Self {
            sides,
            floor: [dx, dy, rest + low],
        })
    }

    /// What of a face lies in the piece, its outer sides moved out by `by`.
    fn cut(&self, face: &[P3; 3], by: f64) -> Vec<P3> {
        let mut ring = face.to_vec();
        for side in &self.sides {
            let at = side.at + if side.outer { by } else { 0.0 };
            let inside = |p: &P3| at - dot(side.normal, *p);
            let mut kept = Vec::with_capacity(ring.len() + 1);
            for index in 0..ring.len() {
                let (p, q) = (ring[index], ring[(index + 1) % ring.len()]);
                let (from, to) = (inside(&p), inside(&q));
                if from >= 0.0 {
                    kept.push(p);
                }
                if (from > 0.0 && to < 0.0) || (from < 0.0 && to > 0.0) {
                    let share = from / (from - to);
                    kept.push(std::array::from_fn(|axis| {
                        (q[axis] - p[axis]).mul_add(share, p[axis])
                    }));
                }
            }
            ring = kept;
            if ring.is_empty() {
                break;
            }
        }
        ring
    }

    fn above(&self, p: P3) -> f64 {
        p[2] - self.floor[0] * p[0] - self.floor[1] * p[1] - self.floor[2]
    }

    fn middle(&self, eye: P3, [a, b]: [P3; 2], high: f64) -> P3 {
        let [x, y] = [0, 1].map(|axis| (eye[axis] + a[axis] + b[axis]) / 3.0);
        [
            x,
            y,
            self.floor[0] * x + self.floor[1] * y + self.floor[2] + 0.5 * high,
        ]
    }
}

/// The field from one eye.
struct Field {
    prisms: Vec<(Prism, P3)>,
    /// How far any of its sides may be off.
    off: f64,
}

impl Field {
    /// The pieces of the field from an eye to the straight pieces between
    /// `ends`, each with a place in its middle.
    fn prisms(eye: P3, ends: &[P3], band: (f64, f64)) -> Vec<(Prism, P3)> {
        // Whether the pieces about an end turn the same way round the
        // eye; where not, the field ends there.
        let turns: Vec<f64> = ends
            .windows(2)
            .map(|two| {
                let [a, b] = [0, 1].map(|end: usize| [two[end][0] - eye[0], two[end][1] - eye[1]]);
                (a[0] * b[1] - a[1] * b[0]).signum()
            })
            .collect();
        let edge = |index: usize| {
            index == 0 || index == turns.len() || (turns[index - 1] - turns[index]).abs() > 0.5
        };
        ends.windows(2)
            .enumerate()
            .filter_map(|(index, two)| {
                let piece = [two[0], two[1]];
                let ends = [edge(index), edge(index + 1)];
                let prism = Prism::new(eye, piece, band, ends)?;
                let middle = prism.middle(eye, piece, band.1 - band.0);
                Some((prism, middle))
            })
            .collect()
    }

    /// How high above the field's lower side a body reaches in it, where it
    /// does: the least it surely does, and the most it may.
    fn reached(&self, solid: &Solid) -> Option<(Option<f64>, f64)> {
        let by = self.off + solid.deviation;
        let mut sure: Option<f64> = None;
        let mut most: Option<f64> = None;
        let higher = |known: &mut Option<f64>, ring: &[P3], prism: &Prism| {
            for p in ring {
                let above = prism.above(*p);
                *known = Some(known.map_or(above, |high| high.max(above)));
            }
        };
        for (prism, middle) in &self.prisms {
            for face in &solid.triangles {
                let may = prism.cut(face, by);
                if may.is_empty() {
                    continue;
                }
                higher(&mut most, &may, prism);
                higher(&mut sure, &prism.cut(face, -by), prism);
            }
            // No face, but the field may lie within the body.
            if most.is_none() && solid.winding(*middle) != 0 {
                let top = prism.above(*middle) * 2.0;
                return Some((Some(top), top));
            }
        }
        let most = most?;
        Some((sure.map(|high| (high - by).max(0.0)), most + by))
    }
}

/// The straight pieces of the other line from `from` to `to`, by their ends.
fn pieces(line: &Line<'_>, (from, to): (f64, f64)) -> Result<Vec<P3>, String> {
    let mut pending = line.whole(from, to)?;
    pending.reverse();
    let mut ends = Vec::new();
    let place = |at: f64| -> Result<P3, String> {
        let seen = line.see(at)?;
        Ok([seen.at[0], seen.at[1], seen.height])
    };
    ends.push(place(from)?);
    while let Some(stretch) = pending.pop() {
        if stretch.sag() > SAG + line.slack() {
            let [one, other] = line.halves(&stretch)?;
            pending.push(other);
            pending.push(one);
            continue;
        }
        ends.push(place(stretch.end())?);
        if ends.len() > MOST {
            return Err(message!(
                "the other alignment bends too much to be followed over [{from}, {to}] m",
                from,
                to
            ));
        }
    }
    Ok(ends)
}

impl IfcAlignmentService {
    /// The bodies in the sight fields where an alignment crosses another.
    pub(super) fn sight_field(
        &self,
        request: &SightFieldRequest,
    ) -> Result<SightField, AlignmentError> {
        let unavailable = AlignmentError::Unavailable;
        let own = self.centreline(&request.alignment)?;
        let other = self.centreline(&request.other)?;
        let mut pair = Pair::new(own, other);
        let met = pair.crossings(0.0, own.length).map_err(unavailable)?;
        let bodies = request
            .bodies
            .iter()
            .map(|object| {
                let solid = solid(&self.geometry, own, object).map_err(|reason| {
                    AlignmentError::Unavailable(message!("{object}: {reason}", object, reason))
                })?;
                Ok((object, solid))
            })
            .collect::<Result<Vec<_>, AlignmentError>>()?;
        let label = |line: &Centreline, at: f64| -> Result<(f64, f64), AlignmentError> {
            let stationing = line
                .stationing
                .as_ref()
                .map_err(|why| unavailable(why.clone()))?;
            stations(stationing.as_ref(), (at, at)).map_err(unavailable)
        };
        let local = |p: P3| own.to_local(p);
        let mut views = Vec::new();
        for met in met {
            let (at, its) = (
                f64::midpoint(met.own.0, met.own.1),
                f64::midpoint(met.other.0, met.other.1),
            );
            let (at, its) = (at.clamp(0.0, own.length), its.clamp(0.0, other.length));
            for (way, room) in [(-1.0, at), (1.0, own.length - at)] {
                if room < request.back {
                    if room <= STUB {
                        continue;
                    }
                    return Err(unavailable(message!(
                        "the alignment runs only {room} m on one side of the crossing at {at} m, nearer than the eye",
                        room = format!("{room:.2}"),
                        at = format!("{at:.2}")
                    )));
                }
                let stands = at + way * request.back;
                let eye = pair.own.see(stands).map_err(unavailable)?;
                let eye = local([eye.at[0], eye.at[1], eye.height]);
                let stretch = (
                    (its - request.reach).max(0.0),
                    (its + request.reach).min(other.length),
                );
                let ends: Vec<P3> = pieces(&pair.other, stretch)
                    .map_err(unavailable)?
                    .into_iter()
                    .map(local)
                    .collect();
                let prisms = Field::prisms(eye, &ends, (request.low, request.high));
                let missed = (met.own.1 - met.own.0).max(met.other.1 - met.other.0);
                let field = Field {
                    prisms,
                    off: SAG
                        + 2.0 * (pair.own.slack() + pair.other.slack())
                        + if met.certain { missed } else { 0.0 }
                        + slack(own.length + other.length),
                };
                let mut found = Vec::new();
                for (object, solid) in &bodies {
                    if let Some((sure, most)) =
                        solid.as_ref().and_then(|solid| field.reached(solid))
                    {
                        found.push(SightFieldBody {
                            object: (*object).clone(),
                            certain: sure.is_some(),
                            above: (sure.unwrap_or(0.0).min(most), most),
                        });
                    }
                }
                views.push(SightFieldView {
                    certain: met.certain,
                    crossing: label(own, at)?,
                    eye: label(own, stands)?,
                    bodies: found,
                });
            }
        }
        let locator = [own.locator.clone(), other.locator.clone()].join(":sight-field:");
        let exact = bodies
            .iter()
            .all(|(_, solid)| solid.as_ref().is_none_or(|solid| solid.deviation <= 0.0));
        Ok(SightField {
            request: request.clone(),
            views,
            evidence: evidence(&request.alignment.source, locator, exact),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::section::tests::{cuboid, curved, id, straight};
    use super::super::tests::centreline;
    use super::*;
    use axiolid_curve::CurvatureLaw;
    use axiolid_mesh::TriMesh;
    use axioval_axiolid::AxiolidGeometry;
    use axioval_engine::AlignmentService as _;
    use ifc_geometry::Transform;
    use std::collections::BTreeMap;

    /// A side road along `y` ending on the main one at x = 50, both at 10 m.
    fn side_road() -> Centreline {
        let mut line = centreline(CurvatureLaw::Constant { curvature: 0.0 }, 40.0, 0.0);
        line.frame = Some(Transform {
            basis: [[0.0, 1.0, 0.0], [-1.0, 0.0, 0.0], [0.0, 0.0, 1.0]],
            origin: [50.0, 0.0, 0.0],
        });
        line
    }

    /// The bodies seen in the field 10 m before the main road, 30 m of it to
    /// either side, between 0.8 m and 2.5 m.
    fn ask(main: Centreline, side: Centreline, bodies: &[(&str, TriMesh)]) -> Vec<SightFieldView> {
        let mut geometry = AxiolidGeometry::new();
        for (local, mesh) in bodies {
            geometry = geometry.with_mesh(id(local), mesh.clone());
        }
        let service = IfcAlignmentService {
            points: BTreeMap::new(),
            alignments: BTreeMap::from([(id("main"), Ok(main)), (id("side"), Ok(side))]),
            layouts: BTreeMap::new(),
            geometry,
        };
        let request = SightFieldRequest {
            alignment: id("side"),
            other: id("main"),
            back: 10.0,
            reach: 30.0,
            low: 0.8,
            high: 2.5,
            bodies: bodies.iter().map(|(local, _)| id(local)).collect(),
        };
        service.measure_sight_field(&request).unwrap().views
    }

    #[test]
    fn a_parked_car_stands_in_the_field_and_a_crown_above_does_not() {
        // At y = 5, half way, the field is 30 m wide about x = 50.
        let found = ask(
            straight(),
            side_road(),
            &[
                ("car", cuboid([40.0, 4.0, 10.0], [44.0, 6.0, 11.5])),
                ("crown", cuboid([40.0, 4.0, 12.6], [44.0, 6.0, 16.0])),
                ("hedge", cuboid([40.0, 4.0, 10.0], [44.0, 6.0, 10.7])),
                ("wall", cuboid([20.0, 8.0, 10.0], [30.0, 8.2, 13.0])),
                ("edge", cuboid([30.0, 5.0, 10.0], [35.0005, 5.2, 13.0])),
            ],
        );
        let [view] = &found[..] else {
            panic!("{found:?}")
        };
        assert!(
            view.certain && (view.eye.0 - 10.0).abs() < 1.0e-6,
            "{view:?}"
        );
        let seen: Vec<(&str, bool)> = view
            .bodies
            .iter()
            .map(|body| (body.object.local_id.as_str(), body.certain))
            .collect();
        assert_eq!(seen, [("car", true), ("edge", false)]);
        let above = view.bodies[0].above;
        assert!(
            above.0 < 0.7 && above.1 > 0.7 && above.1 - above.0 < 0.02,
            "{above:?}"
        );
    }

    /// Seen from within the bend, the field ends at the bend and not at the
    /// straight on.
    #[test]
    fn the_field_follows_a_bend_of_the_other_line() {
        // Main from the origin turning left about (0, 50); the side road comes
        // from the north and ends on it.
        let mut side = centreline(CurvatureLaw::Constant { curvature: 0.0 }, 40.0, 0.0);
        side.frame = Some(Transform {
            basis: [[0.0, 1.0, 0.0], [-1.0, 0.0, 0.0], [0.0, 0.0, 1.0]],
            origin: [20.0, 50.0 - 2100.0_f64.sqrt(), 0.0],
        });
        let post = |x: f64, y: f64| cuboid([x, y, 10.0], [x + 0.2, y + 0.2, 13.0]);
        // At x = 36 the bend lies at y = 15.3 and the straight on at 11.2.
        let found = ask(
            curved(),
            side,
            &[("bend", post(36.0, 18.0)), ("straight", post(36.0, 12.5))],
        );
        assert_eq!(found.len(), 1);
        let seen: Vec<&str> = found[0]
            .bodies
            .iter()
            .map(|body| body.object.local_id.as_str())
            .collect();
        assert_eq!(seen, ["bend"], "{found:?}");
    }
}
