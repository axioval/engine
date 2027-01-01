//! The ends of a handrail and what each meets (#626).
//!
//! `trace` finds the ends on the rail's body; here the distances from each
//! are measured on the meshes themselves, never on samples but for a rounded
//! end. A body known within a deviation widens a distance by it, one that
//! was not measured may stand anywhere the host could not exclude, and an
//! object that may be a wall may be the nearest one.

mod trace;

use axiolid_core::{Point3, Vec3};
use axiolid_mesh::TriMesh;
use axioval_engine::{
    RailEnd, RailEndsEvidence, RailEndsRequest, RailGap, RailTarget, RailTargets,
    WalkingSurfaceError,
};
use axioval_ir::wording::Listed as _;
use axioval_ir::{Evidence, ObjectId};

use self::trace::{Face, Tip};
use super::AxiolidWalkingSurfaceService;
use crate::derived_relationships::{first_hit, inside};
use crate::geometry::{Extent, Triangle, extent_gap, mesh_extent, triangles};
use crate::proximity::{point_triangle_distance, triangle_pair_distance};

/// How far rounding moves a coordinate or a distance, in metres.
const ROUNDING: f64 = 1e-6;

/// Where an object that an end may meet lies.
enum Body<'g> {
    Mesh {
        mesh: Option<&'g TriMesh>,
        faces: Vec<Triangle>,
        extent: Extent,
        off: f64,
    },
    /// Somewhere in these boxes.
    Boxes(Vec<Extent>),
    Anywhere,
}

/// An object an end may meet.
struct Candidate<'g> {
    target: Option<RailTarget>,
    object: ObjectId,
    /// Whether it surely is such a target.
    sure: bool,
    body: Body<'g>,
}

/// The distances one candidate may lie at; the greater infinite for one that
/// may not be there at all.
struct Found {
    metres: [f64; 2],
    target: Option<RailTarget>,
    object: ObjectId,
}

impl AxiolidWalkingSurfaceService {
    /// The ends of the request's rail.
    pub(super) fn rail_ends(
        &self,
        request: &RailEndsRequest,
    ) -> Result<RailEndsEvidence, WalkingSurfaceError> {
        let subject = request.subject();
        let (own, off) = self.rail_body(subject)?;
        let (mut others, mut piece_off) = (Vec::new(), 0.0_f64);
        for piece in request.pieces() {
            if self.geometry.has_no_body(piece) || self.geometry.is_shapeless(piece) {
                continue;
            }
            let (faces, off) = self.rail_body(piece)?;
            others.extend(faces);
            piece_off = piece_off.max(off);
        }
        if own.is_empty() {
            return Err(WalkingSurfaceError::Unavailable(message!(
                "{subject} has no body to find the ends of",
                subject
            )));
        }
        let trace = trace::trace(&own, &others, request.thickness(), request.joint()).ok_or_else(
            || {
                WalkingSurfaceError::Unsupported(message!(
                    "the body of {subject} is too large to look for ends a joint of {joint} m apart",
                    subject,
                    joint = request.joint()
                ))
            },
        )?;
        let mut candidates: Vec<Candidate<'_>> = Vec::new();
        for target in RailTarget::ALL {
            if let Some(targets) = request.targets(target) {
                self.candidates(Some(target), targets, &mut candidates);
            }
        }
        for post in &trace.posts {
            candidates.push(Candidate {
                target: Some(RailTarget::Post),
                object: subject.clone(),
                sure: true,
                body: Body::Mesh {
                    mesh: None,
                    extent: extent_of(&post.faces),
                    faces: post.faces.clone(),
                    off: off.max(piece_off),
                },
            });
        }
        let mut pieces = Vec::new();
        self.candidates(
            None,
            &RailTargets::new(request.pieces().iter().cloned(), []),
            &mut pieces,
        );
        let ends = trace
            .tips
            .iter()
            .map(|tip| {
                End {
                    request,
                    tip,
                    off,
                    spacing: trace.spacing,
                }
                .measured(&candidates, &pieces)
            })
            .collect::<Vec<_>>();
        let exact = off <= 0.0 && ends.iter().all(|end| end.exact);
        RailEndsEvidence::try_new(
            request.clone(),
            ends,
            Evidence {
                source: subject.source.clone(),
                locator: locator!("rail-ends:{subject}", subject),
                exact,
                witness: None,
                place: None,
            },
        )
    }

    /// The faces of a rail's body and how far they may be off.
    fn rail_body(&self, rail: &ObjectId) -> Result<(Vec<Triangle>, f64), WalkingSurfaceError> {
        if let Some((_, reason)) = self.geometry.unmeasured_of(rail) {
            return Err(WalkingSurfaceError::Unavailable(message!(
                "rail {rail} has a body that was not measured: {reason}",
                rail,
                reason
            )));
        }
        if self.geometry.has_no_body(rail) {
            return Ok((Vec::new(), 0.0));
        }
        let mesh = self
            .geometry
            .mesh(rail)
            .ok_or_else(|| WalkingSurfaceError::UnknownObject(rail.clone()))?;
        let off = self.geometry.deviation(rail).ok_or_else(|| {
            WalkingSurfaceError::Unavailable(message!(
                "rail {rail} has an invalid chord deviation",
                rail
            ))
        })?;
        Ok((triangles(mesh), off))
    }

    fn candidates<'g>(
        &'g self,
        target: Option<RailTarget>,
        targets: &RailTargets,
        into: &mut Vec<Candidate<'g>>,
    ) {
        let all = targets
            .sure()
            .iter()
            .map(|object| (object, true))
            .chain(targets.possible().iter().map(|object| (object, false)));
        for (object, sure) in all {
            if self.geometry.has_no_body(object) || self.geometry.is_shapeless(object) {
                continue;
            }
            let measured = self
                .geometry
                .mesh(object)
                .zip(self.geometry.deviation(object));
            let body = match measured {
                Some((mesh, off)) => match mesh_extent(mesh) {
                    Some(extent) => Body::Mesh {
                        mesh: Some(mesh),
                        faces: triangles(mesh),
                        extent,
                        off,
                    },
                    None => continue,
                },
                None => self
                    .geometry
                    .certified_boxes(object)
                    .map_or(Body::Anywhere, Body::Boxes),
            };
            into.push(Candidate {
                target,
                object: object.clone(),
                sure,
                body,
            });
        }
    }
}

fn extent_of(faces: &[Triangle]) -> Extent {
    faces
        .iter()
        .flatten()
        .fold(crate::geometry::NOWHERE, |(low, high), corner| {
            let at = corner.to_array();
            (
                [0, 1, 2].map(|axis| f64::min(low[axis], at[axis])),
                [0, 1, 2].map(|axis| f64::max(high[axis], at[axis])),
            )
        })
}

/// One end, and what is asked about it.
struct End<'a> {
    request: &'a RailEndsRequest,
    tip: &'a Tip,
    /// How far the rail's body may be off.
    off: f64,
    spacing: f64,
}

impl End<'_> {
    fn measured(&self, candidates: &[Candidate<'_>], pieces: &[Candidate<'_>]) -> RailEnd {
        let tip = self.tip;
        let within = tip.within + self.off;
        let doubt = if tip.wide {
            Some("the rail is wider here than `thickness`, so this may be the corner of a panel")
        } else if tip.crowded {
            Some("something branches off so near that this may be no end of the rail")
        } else if tip.sure {
            None
        } else {
            Some("whether the rail goes on here depends on a gap about as wide as `joint`")
        }
        .map(str::to_owned);
        if let (true, Some(why)) = (tip.wide, &doubt) {
            let unknown = || RailGap::Unknown(why.clone());
            return RailEnd {
                doubt: doubt.clone(),
                position: tip.at.to_array(),
                within,
                direction: None,
                lower: None,
                ahead: unknown(),
                nearest: unknown(),
                targets: [unknown(), unknown(), unknown()],
                piece: unknown(),
                exact: false,
            };
        }
        let near: Vec<Option<Found>> = candidates.iter().map(|other| self.gap(other)).collect();
        let of = |target: Option<RailTarget>| -> Vec<&Found> {
            near.iter()
                .flatten()
                .filter(|found| target.is_none() || found.target == target)
                .collect()
        };
        let own_posts = candidates
            .iter()
            .any(|other| other.object == *self.request.subject());
        let named = |target: RailTarget| self.request.targets(target).is_some();
        let targets = RailTarget::ALL.map(|target| {
            let found = of(Some(target));
            if !named(target) && found.is_empty() {
                return RailGap::Unknown(message!(
                    "the list names no `{parameter}`",
                    parameter = match target {
                        RailTarget::Wall => "walls",
                        RailTarget::Floor => "floors",
                        RailTarget::Post => "posts",
                    }
                ));
            }
            settle(&found)
        });
        let unnamed =
            || RailGap::Unknown("the list names no `walls`, `floors` or `posts`".to_owned());
        let any = own_posts || RailTarget::ALL.into_iter().any(named);
        let nearest = if any { settle(&of(None)) } else { unnamed() };
        let ahead = match tip.direction {
            _ if !any => unnamed(),
            None => RailGap::Unknown(
                "the rail is not straight where it ends, so it points in no one direction"
                    .to_owned(),
            ),
            Some((axis, slant)) => {
                let met: Vec<Found> = candidates
                    .iter()
                    .filter_map(|other| self.ahead(other, axis, slant))
                    .collect();
                settle(&met.iter().collect::<Vec<_>>())
            }
        };
        let piece = if self.request.pieces().is_empty() {
            RailGap::Unknown("the list names no `pieces`".to_owned())
        } else {
            let found: Vec<Found> = pieces.iter().filter_map(|other| self.gap(other)).collect();
            settle(&found.iter().collect::<Vec<_>>())
        };
        let known =
            |other: &Candidate<'_>| matches!(other.body, Body::Mesh { off, .. } if off <= 0.0);
        RailEnd {
            exact: doubt.is_none()
                && self.off <= 0.0
                && matches!(tip.face, Face::Flat(_))
                && tip.direction.is_some_and(|(_, slant)| slant <= ROUNDING)
                && candidates
                    .iter()
                    .zip(&near)
                    .all(|(other, near)| near.is_none() || (other.sure && known(other))),
            doubt,
            position: tip.at.to_array(),
            within,
            direction: tip.direction.map(|(axis, slant)| {
                // The faces of a body that may be off lean by as much over
                // the rail's width.
                let lean = 2.0 * self.off / self.request.thickness();
                (axis.to_array(), slant + lean + 1e-9)
            }),
            lower: tip.lower,
            ahead,
            nearest,
            targets,
            piece,
        }
    }

    /// `other` at `metres`, `None` beyond reach.
    fn found(&self, other: &Candidate<'_>, [low, high]: [f64; 2]) -> Option<Found> {
        (low <= self.request.reach()).then(|| Found {
            metres: [low.max(0.0), if other.sure { high } else { f64::INFINITY }],
            target: other.target,
            object: other.object.clone(),
        })
    }

    /// How far `other` is from the end.
    fn gap(&self, other: &Candidate<'_>) -> Option<Found> {
        let at = self.tip.at.to_array();
        let here = (at, at);
        // The end lies about its centre.
        let about = 2.0 * self.request.thickness() + self.tip.within + self.off;
        let (mesh, faces, extent, off) = match &other.body {
            Body::Anywhere => return self.found(other, [0.0, f64::INFINITY]),
            Body::Boxes(boxes) => {
                let least = boxes
                    .iter()
                    .map(|part| extent_gap(&here, part, false))
                    .fold(f64::INFINITY, f64::min);
                return self.found(other, [least - about, f64::INFINITY]);
            }
            Body::Mesh {
                mesh,
                faces,
                extent,
                off,
            } => (mesh, faces, extent, off),
        };
        if extent_gap(&here, extent, false) > self.request.reach() + about + off {
            return None;
        }
        let measured = |distance: Result<f64, _>| distance.ok();
        let least = |mut all: Box<dyn Iterator<Item = Option<f64>> + '_>| {
            all.try_fold(f64::INFINITY, |least, distance| Some(least.min(distance?)))
        };
        let (distance, coarse) = match &self.tip.face {
            Face::Flat(end) => (
                least(Box::new(end.iter().flat_map(|a| {
                    faces
                        .iter()
                        .map(move |b| measured(triangle_pair_distance(*a, *b)))
                }))),
                0.0,
            ),
            Face::Round(end) => (
                least(Box::new(end.iter().flat_map(|a| {
                    faces
                        .iter()
                        .map(move |b| measured(point_triangle_distance(*a, *b)))
                }))),
                self.spacing,
            ),
        };
        let Some(distance) = distance else {
            return self.found(other, [0.0, f64::INFINITY]);
        };
        let slack = self.off + off;
        let mut low = distance - slack - coarse;
        let mut high = distance + slack;
        // An end run into a wall lies behind its face.
        match mesh.map(|mesh| inside(mesh, self.tip.at)) {
            Some(Ok(true)) => (low, high) = (0.0, slack),
            Some(Err(_)) => low = 0.0,
            Some(Ok(false)) | None => {}
        }
        self.found(other, [low, high])
    }

    /// How far on in the end's direction it meets `other`.
    fn ahead(&self, other: &Candidate<'_>, axis: Vec3, slant: f64) -> Option<Found> {
        let at = self.tip.at;
        let reach = self.request.reach();
        let (mesh, faces, off) = match &other.body {
            Body::Anywhere => return self.found(other, [0.0, f64::INFINITY]),
            Body::Boxes(boxes) => {
                let grown = self.tip.within + self.off + reach * slant + ROUNDING;
                let least = boxes
                    .iter()
                    .filter_map(|part| enters(at, axis, part, grown))
                    .fold(f64::INFINITY, f64::min);
                return self.found(other, [least, f64::INFINITY]);
            }
            Body::Mesh {
                mesh, faces, off, ..
            } => (mesh, faces, *off),
        };
        if let Some(Ok(true)) = mesh.map(|mesh| inside(mesh, at)) {
            return self.found(other, [0.0, self.off + off]);
        }
        // The line from the end's centre is known within a narrow cone: what
        // its axis and its sides all meet is met.
        let side = if axis.z.abs() < 0.9 {
            Vec3::new(0.0, 0.0, 1.0)
        } else {
            Vec3::new(1.0, 0.0, 0.0)
        };
        let across = axis.cross(side).normalize();
        let over = axis.cross(across);
        let wide = self.tip.within + self.off + off + ROUNDING;
        let lean = slant + 2.0 * self.off / self.request.thickness();
        let start = at - axis * ROUNDING;
        let rays = [Vec3::new(0.0, 0.0, 0.0), across, -across, over, -over];
        let (mut met, mut low, mut high) = (0, f64::INFINITY, 0.0_f64);
        for ray in rays {
            let direction = (axis + ray * lean).normalize();
            match first_hit(start + ray * wide, direction, reach + wide, faces) {
                Ok(Some(way)) => {
                    met += 1;
                    low = low.min(way - ROUNDING);
                    high = high.max(way - ROUNDING);
                }
                Ok(None) => {}
                Err(_) => return self.found(other, [0.0, f64::INFINITY]),
            }
        }
        // A face may be off along the line by more than square to it.
        let slack = 3.0 * (self.off + off);
        match met {
            0 => None,
            5 => self.found(other, [low - slack, high.max(0.0) + slack]),
            _ => self.found(other, [low - slack, f64::INFINITY]),
        }
    }
}

/// How far on a line enters a box grown by `grown`; `None` past it.
fn enters(at: Point3, axis: Vec3, (min, max): &Extent, grown: f64) -> Option<f64> {
    let (at, axis) = (at.to_array(), axis.to_array());
    let (mut first, mut last) = (0.0_f64, f64::INFINITY);
    for index in 0..3 {
        let (low, high) = (
            min[index] - grown - at[index],
            max[index] + grown - at[index],
        );
        if axis[index].abs() < 1e-12 {
            if low > 0.0 || high < 0.0 {
                return None;
            }
        } else {
            let (a, b) = (low / axis[index], high / axis[index]);
            first = first.max(a.min(b));
            last = last.min(a.max(b));
        }
    }
    (first <= last).then_some(first)
}

/// The nearest of what was found within reach.
fn settle(found: &[&Found]) -> RailGap {
    let least = |at: usize| {
        found
            .iter()
            .map(|found| found.metres[at])
            .fold(f64::INFINITY, f64::min)
    };
    let (low, high) = (least(0), least(1));
    if found.is_empty() {
        return RailGap::Nothing;
    }
    if !high.is_finite() {
        let mut objects: Vec<String> = found.iter().map(|found| found.object.to_string()).collect();
        objects.sort();
        objects.dedup();
        return RailGap::Unknown(message!(
            "it may meet what is not known to stand there: {objects}",
            objects = objects.listed(", ")
        ));
    }
    let mut near: Vec<&&Found> = found
        .iter()
        .filter(|found| found.metres[0] <= high)
        .collect();
    let as_near = |found: &Found| found.metres[1] <= high + ROUNDING;
    near.sort_by(|a, b| {
        (!as_near(a), a.target, &a.object).cmp(&(!as_near(b), b.target, &b.object))
    });
    let sure = near.iter().all(|other| {
        near.len() == 1 || (as_near(other) && other.metres[1] - other.metres[0] <= ROUNDING)
    }) || near
        .iter()
        .skip(1)
        .all(|other| other.metres[0] >= near[0].metres[1] - ROUNDING);
    let mut meets: Vec<(Option<RailTarget>, ObjectId)> = Vec::new();
    for found in near {
        let named = (found.target, found.object.clone());
        if !meets.contains(&named) {
            meets.push(named);
        }
    }
    RailGap::Within {
        metres: [low, high],
        meets,
        sure,
    }
}
