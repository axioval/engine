//! The axes long members follow, and how far two of them run side by side.
//!
//! A bar, a pipe or a round post follows a line through the middle of its
//! section; a member may hold several (a layer of reinforcement drawn as one
//! object). An axis is stated by its straight stretches, in order, each with
//! where on the axis it begins; what lies between them is a bend
//! ([`AxisBend`]), and the course of all of it is a polyline ([`MemberAxis::course`]).
//! Coordinates are the source's model coordinates, in metres.
//!
//! Two axes run side by side where a straight stretch of each points the same
//! way, or the opposite, within an angle, and the points beside one another lie
//! within a distance ([`MemberAxis::beside`]). What the coordinates round moves
//! the ends of such a run by no more than twice that, and where the lines draw
//! apart it is measured with the distance less and more by it.

use std::sync::Arc;

use axioval_ir::{Evidence, ObjectId};
use thiserror::Error;

use crate::services::reviewable_exact_evidence;

type P3 = [f64; 3];

/// Why the axes of a member are not known.
#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum MemberAxisError {
    /// The object follows no axis the service can read, or it cannot be read
    /// exactly.
    #[error("{}", message!("the axis of {object} is not known: {why}", object, why))]
    Unknown {
        /// The object.
        object: ObjectId,
        /// Why, in plain words.
        why: String,
    },
    /// An axis states a length, a radius or a point that is none, or its
    /// evidence is not exact and reviewable.
    #[error("{}", message!("the axis stated for {value} is invalid", value = _0))]
    Invalid(ObjectId),
}

/// A straight part of an axis.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AxisStretch {
    /// Where it begins.
    pub from: P3,
    /// Where it ends.
    pub to: P3,
    /// How far along the axis it begins.
    pub at: f64,
}

/// One bend of an axis, or a corner without any.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AxisBend {
    /// How far along the axis it begins, and how long it is; a corner has no
    /// length.
    pub at: f64,
    pub length: f64,
    /// By how much it turns, in radians.
    pub angle: f64,
    /// The radius of the axis, zero at a corner; `None` where the bend is no
    /// one arc of a circle.
    pub radius: Option<f64>,
    /// The middle of it.
    pub middle: P3,
}

/// One axis of a member.
#[derive(Clone, Debug, PartialEq)]
pub struct MemberAxis {
    /// The points it runs through from its beginning to its end; straight
    /// between two of them but for the chords of a bend, which lie off it by no
    /// more than the axes' coordinates do.
    pub course: Vec<P3>,
    /// Its bends and corners, in order.
    pub bends: Vec<AxisBend>,
    /// Its straight stretches, in order; none where it bends all along.
    pub stretches: Vec<AxisStretch>,
    /// The radius of the round section about it, where it has one.
    pub radius: Option<f64>,
}

/// Where one axis runs beside another.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Beside {
    /// How much of the axis has the other beside it, least and greatest.
    pub length: (f64, f64),
    /// Where on the axis that begins and ends; `None` with none.
    pub span: Option<(f64, f64)>,
    /// How near the two come: over that part, or anywhere without one.
    pub distance: f64,
}

/// The axes of one member.
#[derive(Clone, Debug, PartialEq)]
pub struct MemberAxes {
    object: ObjectId,
    axes: Vec<MemberAxis>,
    off: f64,
    evidence: Evidence,
}

fn less(a: P3, b: P3) -> P3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn along(from: P3, by: f64, direction: P3) -> P3 {
    [0, 1, 2].map(|axis| by.mul_add(direction[axis], from[axis]))
}

fn dot(a: P3, b: P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn norm(a: P3) -> f64 {
    dot(a, a).sqrt()
}

fn cross(a: P3, b: P3) -> P3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

impl AxisStretch {
    fn length(&self) -> f64 {
        norm(less(self.to, self.from))
    }

    fn direction(&self) -> P3 {
        let length = self.length();
        less(self.to, self.from).map(|part| part / length)
    }

    /// The part of this stretch, from its beginning, with `other` beside it
    /// within `reach`, and how near they come there. `None` where they point
    /// apart by more than an angle of sine `sine`, or none is.
    #[allow(clippy::many_single_char_names)] // The usual names of a line's parts.
    fn beside(&self, other: &Self, sine: f64, reach: f64) -> Option<((f64, f64), f64)> {
        let (u, v) = (self.direction(), other.direction());
        let turn = dot(u, v);
        if norm(cross(u, v)) > sine || turn == 0.0 {
            return None;
        }
        // The point of the other beside `t` lies apart by `p + t q`.
        let start = dot(less(other.from, self.from), u);
        let q = less(v.map(|part| part / turn), u);
        let p = less(along(other.from, -start / turn, v), self.from);
        let ends = [start, turn.mul_add(other.length(), start)];
        let low = ends[0].min(ends[1]).max(0.0);
        let high = ends[0].max(ends[1]).min(self.length());
        let (a, b, c) = (dot(q, q), dot(p, q), dot(p, p));
        let apart = |t: f64| a.mul_add(t * t, 2.0 * b * t + c).max(0.0);
        let (mut low, mut high) = (low, high);
        // Lines that draw apart are within reach between two points.
        if apart(low).max(apart(high)) > reach * reach {
            let root = b * b - a * (c - reach * reach);
            if a <= 0.0 || root < 0.0 {
                return None;
            }
            low = low.max((-b - root.sqrt()) / a);
            high = high.min((-b + root.sqrt()) / a);
        }
        if high <= low {
            return None;
        }
        let nearest = if a > 0.0 {
            (-b / a).clamp(low, high)
        } else {
            low
        };
        Some(((low, high), apart(nearest).sqrt()))
    }

    /// How near two stretches come.
    #[allow(clippy::many_single_char_names)] // The closest points of two segments.
    fn distance(&self, other: &Self) -> f64 {
        let (d1, d2) = (less(self.to, self.from), less(other.to, other.from));
        let r = less(self.from, other.from);
        let (a, e, f) = (dot(d1, d1), dot(d2, d2), dot(d2, r));
        let (b, c) = (dot(d1, d2), dot(d1, r));
        let bend = a * e - b * b;
        let mut s = if bend > 0.0 {
            ((b * f - c * e) / bend).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let mut t = (b * s + f) / e;
        if t < 0.0 {
            t = 0.0;
            s = (-c / a).clamp(0.0, 1.0);
        } else if t > 1.0 {
            t = 1.0;
            s = ((b - c) / a).clamp(0.0, 1.0);
        }
        norm(less(along(self.from, s, d1), along(other.from, t, d2)))
    }
}

impl MemberAxis {
    /// An axis straight between two points.
    #[must_use]
    pub fn straight(from: P3, to: P3, radius: Option<f64>) -> Self {
        Self {
            course: vec![from, to],
            bends: Vec::new(),
            stretches: vec![AxisStretch { from, to, at: 0.0 }],
            radius,
        }
    }

    /// How long it is, along its course.
    #[must_use]
    pub fn length(&self) -> f64 {
        self.course
            .windows(2)
            .map(|pair| norm(less(pair[1], pair[0])))
            .sum()
    }

    /// How far `other` runs beside this axis, pointing the same way or the
    /// opposite within `angle` radians and lying within `reach`, where the
    /// coordinates may round by `off`; `None` where the two come nowhere so
    /// near.
    #[must_use]
    pub fn beside(&self, other: &Self, angle: f64, reach: f64, off: f64) -> Option<Beside> {
        let sine = angle.sin() + 1e-9;
        let measured = |reach: f64| {
            let mut distance = f64::INFINITY;
            let mut parts: Vec<(f64, f64)> = Vec::new();
            for own in &self.stretches {
                for its in &other.stretches {
                    if let Some(((low, high), near)) = own.beside(its, sine, reach) {
                        distance = distance.min(near);
                        parts.push((own.at + low, own.at + high));
                    }
                }
            }
            parts.sort_by(|a, b| a.0.total_cmp(&b.0));
            let (mut length, mut until) = (0.0, f64::NEG_INFINITY);
            for (low, high) in &parts {
                length += (high - low.max(until)).max(0.0);
                until = until.max(*high);
            }
            let span = parts.first().map(|first| (first.0, until));
            (length, span, distance, parts.len())
        };
        let (most, span, near, count) = measured(reach + off);
        if span.is_some() {
            let (least, ..) = measured((reach - off).max(0.0));
            #[allow(clippy::cast_precision_loss)] // A few stretches.
            let ends = 2.0 * off * count as f64;
            return Some(Beside {
                length: ((least - ends).max(0.0), most + ends),
                span,
                distance: near,
            });
        }
        let nearest = self
            .stretches
            .iter()
            .flat_map(|own| other.stretches.iter().map(|its| own.distance(its)))
            .fold(f64::INFINITY, f64::min);
        (nearest <= reach + off).then_some(Beside {
            length: (0.0, 0.0),
            span: None,
            distance: nearest,
        })
    }
}

impl MemberAxes {
    /// The axes of `object`, their coordinates off by no more than `off`
    /// from what the source states, and the exact, reviewable evidence.
    ///
    /// # Errors
    ///
    /// [`MemberAxisError::Invalid`] for a stretch without length, a value
    /// that is not finite, a radius not above zero, or evidence that is not
    /// exact, reviewable and of the object's source.
    pub fn try_new(
        object: ObjectId,
        axes: Vec<MemberAxis>,
        off: f64,
        evidence: Evidence,
    ) -> Result<Self, MemberAxisError> {
        let sound = |axis: &MemberAxis| {
            axis.radius
                .is_none_or(|radius| radius.is_finite() && radius > 0.0)
                && axis.course.len() > 1
                && axis.course.iter().flatten().all(|value| value.is_finite())
                && axis.bends.iter().all(|bend| {
                    let known = [bend.at, bend.length, bend.angle, bend.radius.unwrap_or(0.0)];
                    known.iter().all(|value| value.is_finite() && *value >= 0.0)
                })
                && axis.stretches.iter().all(|stretch| {
                    stretch.at.is_finite()
                        && stretch.at >= 0.0
                        && stretch.length().is_finite()
                        && stretch.length() > 0.0
                })
        };
        if !axes.iter().all(sound)
            || !off.is_finite()
            || off < 0.0
            || !reviewable_exact_evidence(&evidence)
            || evidence.source != object.source
        {
            return Err(MemberAxisError::Invalid(object));
        }
        Ok(Self {
            object,
            axes,
            off,
            evidence,
        })
    }

    /// The member.
    #[must_use]
    pub fn object(&self) -> &ObjectId {
        &self.object
    }

    /// Its axes, in the source's order.
    #[must_use]
    pub fn axes(&self) -> &[MemberAxis] {
        &self.axes
    }

    /// How far a coordinate may lie from the one stated.
    #[must_use]
    pub fn off(&self) -> f64 {
        self.off
    }

    /// What they rest on.
    #[must_use]
    pub fn evidence(&self) -> &Evidence {
        &self.evidence
    }
}

/// Trusted seam stating the axes of members.
pub trait MemberAxisService: Send + Sync + 'static {
    /// The axes `object` follows.
    ///
    /// # Errors
    ///
    /// [`MemberAxisError::Unknown`] for an object whose axes are not known,
    /// never an empty list.
    // gate: measures length
    fn member_axes(&self, object: &ObjectId) -> Result<MemberAxes, MemberAxisError>;
}

/// Registry handle for a [`MemberAxisService`].
#[derive(Clone)]
pub struct MemberAxisServiceHandle(Arc<dyn MemberAxisService>);

impl MemberAxisServiceHandle {
    /// Wraps a trusted service.
    #[must_use]
    pub fn new(service: Arc<dyn MemberAxisService>) -> Self {
        Self(service)
    }

    /// The axes `object` follows; an answer about another is refused.
    ///
    /// # Errors
    ///
    /// The service's own, and [`MemberAxisError::Invalid`] for an answer
    /// about another object.
    pub fn member_axes(&self, object: &ObjectId) -> Result<MemberAxes, MemberAxisError> {
        let axes = self.0.member_axes(object)?;
        if axes.object != *object {
            return Err(MemberAxisError::Invalid(object.clone()));
        }
        Ok(axes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn axis(points: &[P3]) -> MemberAxis {
        let mut at = 0.0;
        let stretches = points
            .windows(2)
            .map(|pair| {
                let stretch = AxisStretch {
                    from: pair[0],
                    to: pair[1],
                    at,
                };
                at += stretch.length();
                stretch
            })
            .collect();
        MemberAxis {
            course: points.to_vec(),
            bends: Vec::new(),
            stretches,
            radius: Some(0.008),
        }
    }

    /// `points` turned about two axes and moved far out.
    #[allow(clippy::many_single_char_names)]
    fn turned(points: &[P3]) -> Vec<P3> {
        let (s, c) = 0.7_f64.sin_cos();
        let (t, d) = (-0.4_f64).sin_cos();
        points
            .iter()
            .map(|[x, y, z]| {
                let (x, y) = (c * x - s * y, s * x + c * y);
                let (y, z) = (d * y - t * z, t * y + d * z);
                [x + 700.0, y - 300.0, z + 40.0]
            })
            .collect()
    }

    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn parallel_bars_run_beside_one_another_over_their_lap() {
        let bar = [[0.0, 0.0, 0.0], [5.0, 0.0, 0.0]];
        for (other, length, distance) in [
            // Lapped by 0.8 m, drawn either way.
            ([[4.2, 0.02, 0.0], [9.0, 0.02, 0.0]], Some(0.8), 0.02),
            ([[9.0, 0.02, 0.0], [4.2, 0.02, 0.0]], Some(0.8), 0.02),
            // End to end, and beside it all along.
            ([[5.0, 0.0, 0.0], [9.0, 0.0, 0.0]], Some(0.0), 0.0),
            ([[1.0, 0.0, 0.05], [2.0, 0.0, 0.05]], Some(1.0), 0.05),
            // Crossing square, near and far.
            ([[2.0, -1.0, 0.02], [2.0, 1.0, 0.02]], Some(0.0), 0.02),
            ([[2.0, -1.0, 0.3], [2.0, 1.0, 0.3]], None, 0.0),
            ([[4.2, 0.2, 0.0], [9.0, 0.2, 0.0]], None, 0.0),
        ] {
            for place in [|points: &[P3]| points.to_vec(), turned] {
                let found = axis(&place(&bar)).beside(&axis(&place(&other)), 0.01, 0.1, 0.0);
                match length {
                    None => assert_eq!(found, None, "{other:?}"),
                    Some(length) => {
                        let found = found.unwrap();
                        assert!(near(found.length.0, length), "{found:?}");
                        assert!(near(found.length.1, length), "{found:?}");
                        assert!(near(found.distance, distance), "{found:?}");
                    }
                }
            }
        }
    }

    /// A bar bent up at its end laps the leg it points along with, and a
    /// stretch two legs lie beside counts once.
    #[test]
    fn a_bent_bar_is_measured_along_its_legs() {
        let bent = [[0.0, 0.0, 0.0], [2.0, 0.0, 0.0], [2.0, 0.0, 1.0]];
        let upright = [[2.03, 0.0, 0.4], [2.03, 0.0, 3.0]];
        let found = axis(&turned(&bent))
            .beside(&axis(&turned(&upright)), 0.01, 0.1, 0.0)
            .unwrap();
        assert!(near(found.length.1, 0.6), "{found:?}");
        let (from, to) = found.span.unwrap();
        assert!(near(from, 2.4) && near(to, 3.0), "{found:?}");
        let hairpin = [
            [0.0, 0.02, 0.0],
            [2.0, 0.02, 0.0],
            [2.0, -0.02, 0.0],
            [0.0, -0.02, 0.0],
        ];
        let straight = [[0.5, 0.0, 0.0], [1.5, 0.0, 0.0]];
        let found = axis(&straight)
            .beside(&axis(&hairpin), 0.01, 0.1, 0.0)
            .unwrap();
        assert!(near(found.length.1, 1.0), "{found:?}");
    }

    /// Lines drawing apart are beside one another as far as they are within
    /// reach; rounding widens the length by where that ends.
    #[test]
    fn lines_drawing_apart_are_cut_at_the_reach() {
        let bar = axis(&[[0.0, 0.0, 0.0], [10.0, 0.0, 0.0]]);
        let other = axis(&[[0.0, 0.05, 0.0], [10.0, 0.15, 0.0]]);
        let found = bar.beside(&other, 0.02, 0.1, 0.0).unwrap();
        assert!((found.length.1 - 5.0).abs() < 1e-3, "{found:?}");
        assert!(near(found.distance, 0.05), "{found:?}");
        let loose = bar.beside(&other, 0.02, 0.1, 1e-3).unwrap();
        assert!(loose.length.0 < 4.91 && loose.length.1 > 5.09, "{loose:?}");
        assert_eq!(bar.beside(&other, 0.005, 0.1, 0.0).unwrap().span, None);
    }
}
