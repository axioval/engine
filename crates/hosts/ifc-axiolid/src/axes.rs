//! The axes long round members follow (#601): reinforcing bars, pipes and
//! round posts, one per geometric item of the body.
//!
//! The axis of a swept disk is its directrix, trimmed as the sweep trims it
//! and placed in the model; that of an extruded circle runs from the circle's
//! centre along the extrusion. A body holding any other item states no axis:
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

use axiolid_core::{Point3, Tolerance};
use axioval_engine::{AxisStretch, MemberAxes, MemberAxis, MemberAxisError, MemberAxisService};
use axioval_ir::{Evidence, ObjectId, SourceId};
use ifc_geometry::{BodyItem, ProfileParameters, SweepPath};
use ifc_model::Model;

use super::{Parsed, entity_id};

/// The two chord tolerances a directrix is sampled at, in metres.
const COARSE: f64 = 1e-5;
const FINE: f64 = 1e-6;

/// Two samplings' vertices this close are one, in metres.
const SAME: f64 = 1e-9;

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
        if let Some(fillet) = disk.fillet_radius {
            stretches = filleted(&stretches, fillet)
                .ok_or_else(|| message!("the fillets of its item {label} meet", label))?;
        }
        return Ok((
            MemberAxis {
                stretches,
                radius: Some(disk.radius),
            },
            bent,
        ));
    }
    if let Some(swept) = &item.swept
        && let SweepPath::Extrusion {
            direction_world,
            depth,
            ..
        } = &swept.path
        && let ProfileParameters::Circle { radius, .. }
        | ProfileParameters::CircleHollow { radius, .. } = &swept.profile.parameters
        && swept.end_profile.is_none()
    {
        let [x, y] = swept
            .profile
            .position
            .as_ref()
            .map_or([0.0, 0.0], |position| position.origin);
        let from = swept.placement_world.apply([x, y, 0.0]);
        let to = [0, 1, 2].map(|axis| depth.mul_add(direction_world[axis], from[axis]));
        return Ok((
            MemberAxis {
                stretches: vec![AxisStretch { from, to, at: 0.0 }],
                radius: Some(*radius),
            },
            false,
        ));
    }
    Err(message!(
        "its item {label} ({type_name}) is neither a swept disk nor an extruded circle",
        label,
        type_name = item.type_name.clone()
    ))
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
    }
}
