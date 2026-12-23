//! Adjacency through an opening to spaces known within a deviation (#506).
//!
//! An opening's probe runs from the middle of each of its two faces out to
//! the reach, and the space it first enters is beside that face. Where the
//! opening or a space near it is a tessellation, or the opening's corners
//! rounded, the true probe is not the measured one and the true space not
//! the measured one, but each lies near it, and the answer is decided where
//! neither could change it.
//!
//! **The probe.** Every point of the true opening lies within its deviation
//! `o` of the measured one. Its least width is then within `2o` of the
//! measured least width `w`, and so, in the true direction through it, is
//! the measured width within `4o` of `w`. Every direction in which the
//! measured plan is that narrow lies within an angle `a` of the measured one
//! ([`Probe::of`]), so the true direction does. The middle of the opening
//! along and across it moves by at most `o + R a` each, `R` the farthest
//! plan corner from it, its elevation and its half thickness `w / 2` by `o`
//! each, and a point of the probe a length `t` from the face by `a t` more.
//! Each point of the true probe thus lies within
//! `r = √2 (o + R a) + 2 o + a (w / 2 + reach)` of the measured one.
//!
//! **The space.** The surface of a true space lies within its deviation `s`
//! of its mesh. A point farther than `s` from the mesh is inside the true
//! space exactly where it is inside the mesh. So where a point of the
//! measured probe lies farther than `d = r + s` from the mesh, the true
//! probe's point is inside the true space if the measured one is inside the
//! mesh, and outside it if not.
//!
//! The distance from a point moving along a line to a triangle is convex, so
//! the probe is within `d` of each triangle over one interval, and of the
//! mesh over the union of them ([`near`]). Between those intervals inside
//! and outside are certain ([`passage`]): the true probe enters the space no
//! later than the first certain stretch inside begins, and no earlier than
//! the first point that near or inside. A space entered for certain, before
//! any other possibly is, is the one beside the face. Whatever else may come
//! first leaves the face undecided: above all a probe that runs within `d`
//! of the space's sides all along, at an opening that near a face's end.

use axiolid_core::{Point2, Point3, Vec2, Vec3};
use axiolid_measure::closest_point_on_triangle;
use axiolid_mesh::TriMesh;

use super::{ON_SURFACE, PROBE_OFFSET, convex_hull, inside, span};
use crate::geometry::{Extent, Triangle};

/// The most, in radians, the direction through an opening may be open by:
/// past it the opening has no single one.
const MOST_TURN: f64 = 0.1;

/// Halvings and thirdings of a stretch of a probe: far past the last place
/// of a length in metres.
const STEPS: usize = 100;

/// An opening's probes, one from each face, and how far the true ones may
/// lie from them.
pub(super) struct Probe {
    pub(super) normal: Vec2,
    /// Where the probe towards `normal`, and the one against it, starts.
    pub(super) starts: [(f64, Point3); 2],
    /// `r` in the module's documentation.
    pub(super) radius: f64,
}

impl Probe {
    /// The probes of the opening with plan points `plan` between two
    /// elevations, every point of it within `deviation` of the true one's;
    /// `None` where it has no single direction through its thickness.
    ///
    /// The width of the plan's hull in the direction `t` runs, between two
    /// neighbouring directions square to a hull edge, along one cosine and
    /// is concave there. Where it is above `w + 4o` at two points of such a
    /// stretch it is so between them. For an angle `e` with the width above
    /// that at `e` inside both ends of every stretch longer than `2e`, every
    /// direction as narrow lies within `2e` of one square to an edge that
    /// is; `e` is sought by quarters of itself, up to [`MOST_TURN`].
    pub(super) fn of(
        plan: &[Point2],
        (bottom, top): (f64, f64),
        deviation: f64,
        reach: f64,
    ) -> Option<Self> {
        use std::f64::consts::{FRAC_PI_2, PI};
        let hull = convex_hull(plan);
        if hull.len() < 3 {
            return None;
        }
        let width = |angle: f64| {
            let (low, high) = span(&hull, Vec2::new(angle.cos(), angle.sin()));
            high - low
        };
        let mut angles: Vec<f64> = (0..hull.len())
            .map(|index| hull[(index + 1) % hull.len()] - hull[index])
            .filter(|edge| edge.length() > ON_SURFACE)
            .map(|edge| (edge.y.atan2(edge.x) + FRAC_PI_2).rem_euclid(PI))
            .collect();
        angles.sort_by(f64::total_cmp);
        let chosen = *angles
            .iter()
            .min_by(|a, b| width(**a).total_cmp(&width(**b)))?;
        let thickness = width(chosen);
        let most = thickness + 4.0 * deviation + ON_SURFACE;
        if thickness <= 2.0 * deviation + ON_SURFACE {
            return None;
        }
        let clear = |by: f64| {
            (0..angles.len()).all(|index| {
                let start = angles[index];
                let end = angles.get(index + 1).copied().unwrap_or(angles[0] + PI);
                end - start <= 2.0 * by || (width(start + by) > most && width(end - by) > most)
            })
        };
        let mut by = 1e-9;
        while !clear(by) {
            by *= 1.25;
            if by > MOST_TURN {
                return None;
            }
        }
        let turn = 2.0 * by
            + angles
                .iter()
                .filter(|angle| width(**angle) <= most)
                .map(|angle| {
                    let off = (angle - chosen).rem_euclid(PI);
                    off.min(PI - off)
                })
                .fold(0.0, f64::max);
        if turn > MOST_TURN {
            return None;
        }
        let mut normal = Vec2::new(chosen.cos(), chosen.sin());
        if normal.x < -ON_SURFACE || (normal.x.abs() <= ON_SURFACE && normal.y < 0.0) {
            normal = -normal;
        }
        let along = normal.perp();
        let middle = |direction: Vec2| {
            let (low, high) = span(&hull, direction);
            f64::midpoint(low, high)
        };
        let centre = normal * middle(normal) + along * middle(along);
        let farthest = hull
            .iter()
            .map(|point| {
                let off = *point - Point2::new(centre.x, centre.y);
                off.length()
            })
            .fold(0.0, f64::max);
        let elevation = f64::midpoint(bottom, top);
        let out = 0.5 * thickness + PROBE_OFFSET;
        let starts = [1.0, -1.0].map(|sign| {
            let start = centre + normal * (sign * out);
            (sign, Point3::new(start.x, start.y, elevation))
        });
        let radius = std::f64::consts::SQRT_2.mul_add(
            turn.mul_add(farthest, deviation),
            turn.mul_add(out + reach, 2.0 * deviation),
        );
        Some(Self {
            normal,
            starts,
            radius,
        })
    }
}

/// How a probe passes a space, in metres from its start.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Passage {
    /// It surely stays outside.
    Outside,
    /// It may enter it, no earlier than this, or may not.
    Possible(f64),
    /// It surely enters it, no earlier than the first and no later than the
    /// second; `(0, 0)` where it surely starts inside.
    Sure(f64, f64),
}

impl Passage {
    /// The earliest it may be inside.
    pub(super) fn earliest(self) -> Option<f64> {
        match self {
            Self::Outside => None,
            Self::Possible(earliest) | Self::Sure(earliest, _) => Some(earliest),
        }
    }
}

/// The stretch of the probe within `distance` of `triangle`.
///
/// The distance is convex along the probe: its least is found by thirds,
/// and where it passes `distance` on either side of that by halves.
fn near(
    triangle: &Triangle,
    (start, direction, reach): (Point3, Vec3, f64),
    distance: f64,
) -> Result<Option<(f64, f64)>, String> {
    let off = |at: f64| -> Result<f64, String> {
        let point = start + direction * at;
        closest_point_on_triangle(point, *triangle)
            .map(|closest| (closest - point).length())
            .map_err(|error| {
                message!(
                    "closest point unavailable: {error}",
                    error = axioval_ir::wording::debugged(&error)
                )
            })
    };
    let (mut low, mut high) = (0.0, reach);
    for _ in 0..STEPS {
        let third = (high - low) / 3.0;
        if off(low + third)? <= off(high - third)? {
            high -= third;
        } else {
            low += third;
        }
    }
    let least = f64::midpoint(low, high);
    if off(least)? > distance {
        return Ok(None);
    }
    let edge = |mut outer: f64| -> Result<f64, String> {
        if off(outer)? <= distance {
            return Ok(outer);
        }
        let mut inner = least;
        for _ in 0..STEPS {
            let middle = f64::midpoint(outer, inner);
            if off(middle)? <= distance {
                inner = middle;
            } else {
                outer = middle;
            }
        }
        // Outside the stretch, so that what lies beyond is surely off it.
        Ok(outer)
    };
    Ok(Some((edge(0.0)?, edge(reach)?)))
}

/// How the probe from `start` along the unit `direction` passes the space
/// with the closed `mesh`, whose `triangles` it is, when points within
/// `distance` of its surface may be on either side.
pub(super) fn passage(
    (start, direction, reach): (Point3, Vec3, f64),
    mesh: &TriMesh,
    triangles: &[Triangle],
    distance: f64,
) -> Result<Passage, String> {
    let end = start + direction * reach;
    let probe: Extent = (start.min(end).to_array(), start.max(end).to_array());
    let mut stretches = Vec::new();
    for triangle in triangles {
        let [a, b, c] = triangle;
        let extent: Extent = (a.min(*b).min(*c).to_array(), a.max(*b).max(*c).to_array());
        if super::extent_gap(&probe, &extent, false) > distance {
            continue;
        }
        stretches.extend(near(triangle, (start, direction, reach), distance)?);
    }
    stretches.sort_by(|a, b| a.0.total_cmp(&b.0));
    // The certain stretches between them, by where each begins, up to the
    // first inside.
    let mut at = 0.0_f64;
    let mut earliest: Option<f64> = None;
    let certainly_inside = |from: f64, to: f64| {
        Ok::<_, String>(
            to > from + ON_SURFACE && inside(mesh, start + direction * f64::midpoint(from, to))?,
        )
    };
    for (from, to) in stretches {
        if certainly_inside(at, from)? {
            return Ok(Passage::Sure(earliest.unwrap_or(at), at));
        }
        earliest.get_or_insert(from);
        at = at.max(to);
    }
    if certainly_inside(at, reach)? {
        return Ok(Passage::Sure(earliest.unwrap_or(at), at));
    }
    Ok(earliest.map_or(Passage::Outside, Passage::Possible))
}
