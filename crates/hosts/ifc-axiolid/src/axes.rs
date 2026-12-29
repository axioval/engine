//! The axes long round members follow (#601): reinforcing bars, pipes and
//! round posts, one per geometric item of the body.
//!
//! The axis of a swept disk is its directrix, trimmed as the sweep trims it
//! and placed in the model; that of an extruded parametric section runs from
//! where the section is placed, which is the middle of the box about it, along
//! the extrusion. A body holding any other item states no axis:
//! where the middle of its section lies is not guessed.
//!
//! The kernel samples a directrix as a polyline. A straight part of it is one
//! edge however finely it is sampled, and a bend is not, so the edges two
//! samplings share are the straight stretches. A bend so flat that one chord
//! stands for it at the finer sampling counts as straight, off by no more than
//! that. The corners of an `IfcSweptDiskSolidPolygonal` are cut back by its
//! fillet, which the directrix leaves out.

use crate::library::Worded as _;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use axiolid_core::{Point3, Tolerance, Vec3};
use axioval_engine::{
    AxisBend, AxisStretch, MemberAxes, MemberAxis, MemberAxisError, MemberAxisService,
};
use axioval_ir::{Evidence, ObjectId, SourceId};
use ifc_geometry::{BodyItem, ProfileParameters, SweepPath};
use ifc_model::Model;

use super::{Parsed, entity_id};

/// The two chord tolerances a directrix is sampled at, in metres.
const COARSE: f64 = 1e-5;
const FINE: f64 = 1e-6;

/// Two samplings' vertices this close are one, in metres.
const SAME: f64 = 1e-9;

/// Two arcs running into one another whose radii differ by less than this
/// factor are chords of one curve that is no arc.
const GRADUAL: f64 = 1.25;

type Read = Result<MemberAxes, MemberAxisError>;

pub(super) struct Axes {
    parsed: Arc<BTreeMap<SourceId, Parsed>>,
    /// Why a source's bodies are measured in no common frame.
    unaligned: BTreeMap<SourceId, String>,
    /// Read from the models alone, so kept with them.
    read: Mutex<BTreeMap<ObjectId, Read>>,
}

impl Axes {
    pub(super) fn new(
        parsed: Arc<BTreeMap<SourceId, Parsed>>,
        unaligned: BTreeMap<SourceId, String>,
    ) -> Self {
        Self {
            parsed,
            unaligned,
            read: Mutex::new(BTreeMap::new()),
        }
    }

    fn read(&self, object: &ObjectId) -> Result<(Vec<MemberAxis>, f64), String> {
        if let Some(why) = self.unaligned.get(&object.source) {
            return Err(why.clone());
        }
        let parsed = self
            .parsed
            .get(&object.source)
            .ok_or_else(|| message!("no model for source `{source}`", source = object.source))?;
        let entity = entity_id(object).ok_or_else(|| "not a STEP instance id".to_owned())?;
        if let Some(reason) = parsed.linear.refusal(&parsed.model, entity) {
            return Err(reason);
        }
        let body = ifc_geometry::body_description(&parsed.model, parsed.units()?, entity)
            .map_err(|error| {
                message!(
                    "the body cannot be described: {error}",
                    error = error.worded()
                )
            })?
            .filter(|body| !body.items.is_empty())
            .ok_or("it has no body")?;
        let mut axes = Vec::with_capacity(body.items.len());
        let mut off = 0.0_f64;
        for item in &body.items {
            let (read, bent) = item_axis(&parsed.model, item)?;
            let size = read
                .stretches
                .iter()
                .flat_map(|stretch| stretch.from.into_iter().chain(stretch.to))
                .fold(0.0_f64, |size, value| size.max(value.abs()));
            // A placement's few operations round by a few ulps.
            off = off.max(if bent { FINE } else { 0.0 } + 16.0 * f64::EPSILON * size);
            axes.push(read);
        }
        Ok((axes, off))
    }
}

/// The axis of one item, and whether it bends.
fn item_axis(model: &Model, item: &BodyItem) -> Result<(MemberAxis, bool), String> {
    let label = item.item;
    if (item.item_world.determinant().abs() - 1.0).abs() > 1e-9 {
        return Err(message!("its item {label} is scaled by a mapping", label));
    }
    if let Some(disk) = &item.swept_disk {
        let sampled = |tolerance: f64| {
            let tolerance = Tolerance::new(tolerance, 1e-9).map_err(|error| error.to_string())?;
            ifc_geometry::compile::compile_sweep_directrix(
                model,
                item.item,
                item.item_world,
                tolerance,
            )
            .map(|polyline| polyline.points)
            .map_err(|error| {
                message!(
                    "the directrix of its item {label} cannot be read: {error}",
                    label,
                    error = error.worded()
                )
            })
        };
        let (coarse, fine) = (sampled(COARSE)?, sampled(FINE)?);
        let bent = coarse.len() != fine.len();
        let mut stretches = straight(&coarse, &fine);
        let mut line: Vec<P3> = fine.iter().map(|p| [p.x, p.y, p.z]).collect();
        if let Some(fillet) = disk.fillet_radius {
            let left = filleted(&stretches, fillet)
                .ok_or_else(|| message!("the fillets of its item {label} meet", label))?;
            line = rounded(&stretches, &left, fillet);
            stretches = left;
        }
        return Ok((
            MemberAxis {
                bends: bends(&line, &stretches),
                course: line,
                stretches,
                radius: Some(disk.radius),
            },
            bent || disk.fillet_radius.is_some(),
        ));
    }
    if let Some(swept) = &item.swept
        && let SweepPath::Extrusion {
            direction_world,
            depth,
            ..
        } = &swept.path
        && let Some(radius) = middle(&swept.profile.parameters)
        && swept.end_profile.is_none()
    {
        let [x, y] = swept
            .profile
            .position
            .as_ref()
            .map_or([0.0, 0.0], |position| position.origin);
        let from = swept.placement_world.apply([x, y, 0.0]);
        let to = [0, 1, 2].map(|axis| depth.mul_add(direction_world[axis], from[axis]));
        return Ok((MemberAxis::straight(from, to, radius), false));
    }
    Err(message!(
        "its item {label} ({type_name}) is neither a swept disk nor an extruded section whose middle is stated",
        label,
        type_name = item.type_name.clone()
    ))
}

/// The radius of a round section, or none of another whose middle its own
/// position states, as that of every parametric one does; `None` for a section
/// drawn freely, where the middle would be a guess.
#[allow(clippy::option_option)] // No middle is not a middle without a radius.
fn middle(section: &ProfileParameters) -> Option<Option<f64>> {
    match section {
        ProfileParameters::Circle { radius, .. }
        | ProfileParameters::CircleHollow { radius, .. } => Some(Some(*radius)),
        ProfileParameters::Rectangle { .. }
        | ProfileParameters::RoundedRectangle { .. }
        | ProfileParameters::RectangleHollow { .. }
        | ProfileParameters::Ellipse { .. }
        | ProfileParameters::IShape { .. }
        | ProfileParameters::AsymmetricIShape { .. }
        | ProfileParameters::LShape { .. }
        | ProfileParameters::TShape { .. }
        | ProfileParameters::UShape { .. }
        | ProfileParameters::CShape { .. }
        | ProfileParameters::ZShape { .. } => Some(None),
        _ => None,
    }
}

fn apart(a: &Point3, b: &Point3) -> f64 {
    (*a - *b).length()
}

/// The edges of `fine` that `coarse` has too, each with where on the
/// polyline it begins; neighbours on one line are one stretch.
#[allow(clippy::float_cmp)] // A vertex two edges share is the same point.
fn straight(coarse: &[Point3], fine: &[Point3]) -> Vec<AxisStretch> {
    let mut found: Vec<AxisStretch> = Vec::new();
    let mut at = 0.0;
    let mut place = 0;
    for pair in fine.windows(2) {
        let length = apart(&pair[0], &pair[1]);
        // Both run through the same vertices in one order.
        let held = coarse[place..].windows(2).position(|edge| {
            apart(&edge[0], &pair[0]) <= SAME && apart(&edge[1], &pair[1]) <= SAME
        });
        if let Some(offset) = held.filter(|_| length > SAME) {
            place += offset + 1;
            let [from, to] = [pair[0], pair[1]].map(|point| [point.x, point.y, point.z]);
            match found.last_mut() {
                Some(last)
                    if last.to == from && {
                        let start = Point3::new(last.from[0], last.from[1], last.from[2]);
                        apart(&start, &pair[1]) >= apart(&start, &pair[0]) + length - SAME * SAME
                    } =>
                {
                    last.to = to;
                }
                _ => found.push(AxisStretch { from, to, at }),
            }
        }
        at += length;
    }
    found
}

/// The straight parts left between corners rounded by `fillet`; `None` where
/// a leg is shorter than what its fillets take.
fn filleted(legs: &[AxisStretch], fillet: f64) -> Option<Vec<AxisStretch>> {
    let direction = |leg: &AxisStretch| {
        let length = leg_length(leg);
        [0, 1, 2].map(|axis| (leg.to[axis] - leg.from[axis]) / length)
    };
    // How much each corner takes of both its legs, and the arc it puts there.
    let corners: Vec<(f64, f64)> = legs
        .windows(2)
        .map(|pair| {
            let (u, v) = (direction(&pair[0]), direction(&pair[1]));
            let cosine: f64 = (0..3).map(|axis| u[axis] * v[axis]).sum();
            let turn = cosine.clamp(-1.0, 1.0).acos();
            (fillet * (turn / 2.0).tan(), fillet * turn)
        })
        .collect();
    let mut at = 0.0;
    let mut found = Vec::with_capacity(legs.len());
    for (index, leg) in legs.iter().enumerate() {
        let before = index
            .checked_sub(1)
            .and_then(|index| corners.get(index))
            .map_or(0.0, |corner| corner.0);
        let (after, arc) = corners.get(index).copied().unwrap_or((0.0, 0.0));
        let left = leg_length(leg) - before - after;
        if !left.is_finite() || left < -SAME {
            return None;
        }
        let u = direction(leg);
        if left > SAME {
            found.push(AxisStretch {
                from: [0, 1, 2].map(|axis| leg.from[axis] + before * u[axis]),
                to: [0, 1, 2].map(|axis| leg.to[axis] - after * u[axis]),
                at,
            });
        }
        at += left.max(0.0) + arc;
    }
    Some(found)
}

type P3 = [f64; 3];

fn vector(a: P3, b: P3) -> Vec3 {
    Vec3::new(b[0] - a[0], b[1] - a[1], b[2] - a[2])
}

/// The course of `legs` whose corners a fillet rounds, `left` being what it
/// leaves of them: the arcs between, sampled as finely as a directrix.
fn rounded(legs: &[AxisStretch], left: &[AxisStretch], fillet: f64) -> Vec<P3> {
    let mut course: Vec<P3> = Vec::new();
    let mut add = |point: P3| {
        if course
            .last()
            .is_none_or(|last| vector(*last, point).length() > SAME)
        {
            course.push(point);
        }
    };
    let Some(first) = legs.first() else {
        return course;
    };
    add(first.from);
    for pair in legs.windows(2) {
        let corner = pair[0].to;
        let u = vector(pair[0].from, pair[0].to).normalize();
        let v = vector(pair[1].from, pair[1].to).normalize();
        let turn = u.cross(v).length().atan2(u.dot(v));
        let cut = fillet * (turn / 2.0).tan();
        let shifted = |p: P3, by: Vec3| [p[0] + by.x, p[1] + by.y, p[2] + by.z];
        let start = shifted(corner, u * -cut);
        // Square to the leg, towards the inside of the corner.
        let inward = v - u * u.dot(v);
        if inward.length() <= SAME {
            add(corner);
            continue;
        }
        let inward = inward.normalize();
        let count = (turn / (8.0 * FINE / fillet).sqrt()).ceil().max(2.0);
        let mut part = 0.0;
        while part <= count {
            let angle = turn * part / count;
            add(shifted(
                start,
                u * (fillet * angle.sin()) + inward * (fillet * (1.0 - angle.cos())),
            ));
            part += 1.0;
        }
    }
    if let Some(last) = left.last().filter(|_| legs.len() == left.len()) {
        add(last.to);
    }
    add(legs[legs.len() - 1].to);
    course
}

/// The centre and the radius of the circle through three points, `None` on a
/// line.
#[allow(clippy::many_single_char_names)] // The usual names of three points.
fn circle(a: P3, b: P3, c: P3) -> Option<(Vec3, f64)> {
    let (u, v) = (vector(a, b), vector(a, c));
    let normal = u.cross(v);
    let square = normal.length_squared();
    if square <= 1e-24 * u.length_squared() * v.length_squared() {
        return None;
    }
    // From `a`: (|u|² (v × n) + |v|² (n × u)) / 2|n|².
    let to_centre = (v.cross(normal) * u.length_squared() + normal.cross(u) * v.length_squared())
        / (2.0 * square);
    Some((Vec3::new(a[0], a[1], a[2]) + to_centre, to_centre.length()))
}

/// The bends of `course` between its straight `stretches`, and the corners two
/// of them meet in: every run of points on one circle is a bend.
fn bends(course: &[P3], stretches: &[AxisStretch]) -> Vec<AxisBend> {
    let mut places = vec![0.0];
    for pair in course.windows(2) {
        let last = places[places.len() - 1];
        places.push(last + vector(pair[0], pair[1]).length());
    }
    let end = places[places.len() - 1];
    let mut found = Vec::new();
    let mut from = 0.0;
    for (index, stretch) in stretches.iter().enumerate() {
        if stretch.at - from > SAME {
            bent(course, &places, (from, stretch.at), &mut found);
        } else if index > 0 {
            let before = stretches[index - 1];
            let (u, v) = (
                vector(before.from, before.to),
                vector(stretch.from, stretch.to),
            );
            found.push(AxisBend {
                at: stretch.at,
                length: 0.0,
                angle: u.cross(v).length().atan2(u.dot(v)),
                radius: Some(0.0),
                middle: stretch.from,
            });
        }
        from = stretch.at + leg_length(stretch);
    }
    if end - from > SAME {
        bent(course, &places, (from, end), &mut found);
    }
    found
}

/// The bends of the points of `course` between two `places` of it.
fn bent(course: &[P3], places: &[f64], (from, to): (f64, f64), found: &mut Vec<AxisBend>) {
    let first = places.partition_point(|&at| at < from - SAME);
    let last = places.partition_point(|&at| at <= to + SAME) - 1;
    let before = found.len();
    let mut start = first;
    while start < last {
        // As far as the points stay on the circle the first three lie on.
        let begun = (start + 2 <= last)
            .then(|| circle(course[start], course[start + 1], course[start + 2]))
            .flatten();
        let on = |centre: Vec3, radius: f64, p: P3| {
            ((Vec3::new(p[0], p[1], p[2]) - centre).length() - radius).abs()
                <= 1e-3 * FINE + 1e-6 * radius
        };
        let mut stop = start + 2;
        if let Some((centre, radius)) = begun {
            while stop < last && on(centre, radius, course[stop + 1]) {
                stop += 1;
            }
        }
        // The circle again from its far ends, which tells it best, and only
        // where all that lies between is on it.
        let arc = (begun.is_some() && stop >= start + 2)
            .then(|| {
                circle(
                    course[start],
                    course[usize::midpoint(start, stop)],
                    course[stop],
                )
            })
            .flatten()
            .filter(|&(centre, radius)| {
                course[start..=stop].iter().all(|&p| on(centre, radius, p))
            });
        // What is no circle is one bend up to its end.
        let stop = if arc.is_some() { stop } else { last };
        let part = &course[start..=stop];
        let angle: f64 = match arc {
            Some((centre, _)) => part
                .windows(2)
                .map(|pair| {
                    let [u, v] = [pair[0], pair[1]].map(|p| Vec3::new(p[0], p[1], p[2]) - centre);
                    u.cross(v).length().atan2(u.dot(v))
                })
                .sum(),
            None => part
                .windows(3)
                .map(|three| {
                    let (u, v) = (vector(three[0], three[1]), vector(three[1], three[2]));
                    u.cross(v).length().atan2(u.dot(v))
                })
                .sum(),
        };
        found.push(AxisBend {
            at: places[start],
            length: arc.map_or(places[stop] - places[start], |(_, radius)| radius * angle),
            angle,
            radius: arc.map(|(_, radius)| radius),
            middle: course[usize::midpoint(start, stop)],
        });
        start = stop;
    }
    // A curve bending ever tighter looks like arc after arc, each a little
    // tighter than the last: it is one bend, and no arc.
    let gradual = found[before..]
        .windows(2)
        .any(|pair| match (pair[0].radius, pair[1].radius) {
            (Some(a), Some(b)) => a.max(b) < GRADUAL * a.min(b),
            _ => true,
        });
    if gradual {
        let bend = AxisBend {
            at: places[first],
            length: places[last] - places[first],
            angle: found[before..].iter().map(|bend| bend.angle).sum(),
            radius: None,
            middle: course[usize::midpoint(first, last)],
        };
        found.truncate(before);
        found.push(bend);
    }
}

fn leg_length(leg: &AxisStretch) -> f64 {
    let [x, y, z] = [0, 1, 2].map(|axis| leg.to[axis] - leg.from[axis]);
    x.hypot(y).hypot(z)
}

impl MemberAxisService for Axes {
    fn member_axes(&self, object: &ObjectId) -> Read {
        if let Ok(read) = self.read.lock()
            && let Some(held) = read.get(object)
        {
            return held.clone();
        }
        let answer = self
            .read(object)
            .map_err(|why| MemberAxisError::Unknown {
                object: object.clone(),
                why,
            })
            .and_then(|(axes, off)| {
                MemberAxes::try_new(
                    object.clone(),
                    axes,
                    off,
                    Evidence::exact(object.source.clone(), format!("member-axis:{object}")),
                )
            });
        if let Ok(mut read) = self.read.lock() {
            read.insert(object.clone(), answer.clone());
        }
        answer
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn points(points: &[[f64; 3]]) -> Vec<Point3> {
        points
            .iter()
            .map(|[x, y, z]| Point3::new(*x, *y, *z))
            .collect()
    }

    #[test]
    fn the_edges_two_samplings_share_are_the_straight_stretches() {
        let coarse = points(&[
            [0.0, 0.0, 0.0],
            [0.5, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.1, 0.1, 0.0],
            [1.1, 2.0, 0.0],
        ]);
        let fine = points(&[
            [0.0, 0.0, 0.0],
            [0.5, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.07, 0.03, 0.0],
            [1.1, 0.1, 0.0],
            [1.1, 2.0, 0.0],
        ]);
        let found = straight(&coarse, &fine);
        assert_eq!(found.len(), 2, "{found:?}");
        assert_eq!((found[0].from, found[0].to), ([0.0; 3], [1.0, 0.0, 0.0]));
        assert_eq!(found[1].from, [1.1, 0.1, 0.0]);
        let bend = 0.07_f64.hypot(0.03) + 0.03_f64.hypot(0.07);
        assert!((found[1].at - 1.0 - bend).abs() < 1e-12);
    }

    #[test]
    fn a_fillet_takes_its_part_of_both_legs() {
        let legs = straight(
            &points(&[[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0]]),
            &points(&[[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0]]),
        );
        let found = filleted(&legs, 0.1).unwrap();
        assert!((found[0].to[0] - 0.9).abs() < 1e-12);
        assert!((found[1].from[1] - 0.1).abs() < 1e-12);
        let arc = 0.1 * std::f64::consts::FRAC_PI_2;
        assert!((found[1].at - 0.9 - arc).abs() < 1e-12);
        assert!(filleted(&legs, 1.1).is_none());
        let course = rounded(&legs, &found, 0.1);
        let [bend] = bends(&course, &found)[..] else {
            panic!("{course:?}")
        };
        assert!((bend.radius.unwrap() - 0.1).abs() < 1e-8, "{bend:?}");
        assert!((bend.angle - std::f64::consts::FRAC_PI_2).abs() < 1e-6);
        assert!((bend.at - 0.9).abs() < 1e-9 && (bend.length - arc).abs() < 1e-7);
    }

    /// Two arcs of different radius running into one another are two bends, a
    /// corner one without a radius, and a curve that is no arc says so.
    #[test]
    fn a_course_is_told_bend_by_bend() {
        let arc = |centre: [f64; 2], radius: f64, from: f64, to: f64| {
            (0..=400).map(move |step| {
                let angle = from + (to - from) * f64::from(step) / 400.0;
                [
                    radius.mul_add(angle.cos(), centre[0]) + 8000.0,
                    radius.mul_add(angle.sin(), centre[1]) - 3000.0,
                    12.0,
                ]
            })
        };
        let quarter = std::f64::consts::FRAC_PI_2;
        // Right round (0, 0) by 0.5 m, then on by 0.2 m the other way.
        let mut course: Vec<P3> = arc([0.0, 0.0], 0.5, 0.0, quarter).collect();
        course.extend(arc([0.0, 0.7], 0.2, -quarter, -2.0 * quarter).skip(1));
        let found = bends(&course, &[]);
        let radii: Vec<f64> = found.iter().map(|bend| bend.radius.unwrap()).collect();
        assert!(radii.len() == 2 && (radii[0] - 0.5).abs() < 1e-6 && (radii[1] - 0.2).abs() < 1e-6);
        assert!(found.iter().all(|bend| (bend.angle - quarter).abs() < 1e-6));

        let corner = [[0.0; 3], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0]];
        let legs = straight(&points(&corner), &points(&corner));
        let [sharp] = bends(&corner, &legs)[..] else {
            panic!()
        };
        assert_eq!((sharp.radius, sharp.length), (Some(0.0), 0.0));
        assert!((sharp.angle - quarter).abs() < 1e-12);

        let parabola: Vec<P3> = (0..=300)
            .map(|step| f64::from(step) / 300.0)
            .map(|x| [x, x * x, 0.0])
            .collect();
        let [free] = bends(&parabola, &[])[..] else {
            panic!()
        };
        assert_eq!(free.radius, None);
        assert!((free.angle - 2.0_f64.atan()).abs() < 0.01);
    }
}
