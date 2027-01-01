//! An opening whose body is not one straight extrusion (a face set, as a
//! Reference View exports its openings), placed from its measured void
//! (#473).
//!
//! The body set states such a body's kind but no profile or placement, so
//! the opening is read from the proximity service's surface of it
//! (`ProximityServiceHandle::measuring_voids`, `body_surface`): the corners
//! projected onto the host's own axes, so a turned host is judged as one
//! square to the world.
//!
//! What each judgement rests on:
//!
//! - **Extents.** A closed planar surface's extent along any axis is that of
//!   its corners, and both ends are attained by points of the body. A
//!   distance along one axis from them (an end, an edge, a flange, the
//!   host's box) is therefore the opening's own, within [`Void::slack`],
//!   and decides both ways whatever the shape.
//! - **The box around it.** What depends on two axes at once (a clear
//!   distance in the face between openings, where a free outline passes, a
//!   support's footprint, the area in the face) is known of the box the
//!   extents span only one way: the box holds the opening, so a box clear
//!   of something proves the opening clear, while a box too close or
//!   crossing proves nothing.
//! - **A box shown to be filled.** Where the surface is shown to be that box
//!   ([`Void::is_box`]), the opening holds the box shrunk by the doubt and
//!   lies in the one grown by it, and both ways hold.
//!
//! The surface may stand off the true one: by its fidelity's deviation, and
//! by the rounding of the placements that put it and the host's stated
//! section into the world. Every extent is an interval widened by both.

use std::collections::BTreeMap;

use axioval_engine::{
    LocalOrigin, NotEvaluatedReason, ObjectFrameServiceHandle, ProximityError,
    ProximityServiceHandle, RuleContext,
};
use axioval_ir::{Evidence, Object, ObjectId};

use super::face::{Extent, FLUSH, Span, Vector, dot, minus};
use super::{Laid, metres};
use crate::body_extent::frame_error;
use crate::support::{Unavailable, local_origin};

/// How far a corner may lie off a side of the box around the void and be
/// taken as on it: far above the decimals a file rounds its points to. How
/// far each lies off is counted, so the value only decides which surfaces
/// are compared with their box, never how exactly.
pub(super) const ON_SIDE: f64 = 1e-4;

/// A bound on how far placements round a point whose coordinates reach
/// `magnitude`: 16 machine epsilons of it, as the geometry host bounds the
/// vertices of a mesh it places.
fn rounding(magnitude: f64) -> f64 {
    16.0 * f64::EPSILON * magnitude
}

/// The closed surface of a measured body or void, in its source's local
/// frame.
pub(super) struct Surface {
    pub(super) corners: Vec<Vector>,
    pub(super) triangles: Vec<[usize; 3]>,
    pub(super) origin: LocalOrigin,
    /// How far the true surface may lie from this one.
    deviation: f64,
}

impl Surface {
    /// The surface of `object`'s void, or of its material; an error says
    /// why it cannot be measured.
    pub(super) fn measured(
        context: &RuleContext<'_>,
        object: &ObjectId,
        void: bool,
    ) -> Result<Self, Unavailable> {
        let incomplete = |cause: &str| (NotEvaluatedReason::IncompleteEvidence, cause.to_owned());
        let service = context
            .services
            .get::<ProximityServiceHandle>()
            .ok_or_else(|| incomplete("no proximity service is registered"))?;
        let service = if void {
            service.measuring_voids()
        } else {
            service
        };
        let surface = service.body_surface(object).map_err(|error| {
            let reason = match error {
                ProximityError::Unavailable
                | ProximityError::Unmeasured(_)
                | ProximityError::Refused(_)
                | ProximityError::NoBody => NotEvaluatedReason::IncompleteEvidence,
                _ => NotEvaluatedReason::InvalidEvidence,
            };
            (reason, error.to_string())
        })?;
        let (corners, triangles) = welded(surface.positions(), surface.triangles());
        if !closed(&triangles) {
            return Err(incomplete("its surface is not closed"));
        }
        Ok(Self {
            corners,
            triangles,
            origin: local_origin(context, &object.source),
            deviation: surface.fidelity().deviation_metres(),
        })
    }

    /// How far a corner's position against `host`, a host's section origin
    /// in the local frame, may lie from the true one along any axis: the
    /// surface's own deviation, and the rounding of a stated position,
    /// composed at model coordinates. A surface its host declares off by
    /// rounding alone was placed through coordinates that large (even where
    /// they cancel), and so was the host around it.
    pub(super) fn slack(&self, host: Vector) -> f64 {
        let [east, north] = self.origin.metres();
        let magnitude = self
            .corners
            .iter()
            .chain([&host])
            .flatten()
            .fold(0.0_f64, |largest, value| largest.max(value.abs()))
            + east.abs().max(north.abs());
        let placed = if self.deviation <= FLUSH {
            self.deviation
        } else {
            0.0
        };
        self.deviation + rounding(magnitude).max(placed)
    }

    /// The corners from `origin` along `axes`, and the span they reach
    /// along each.
    pub(super) fn along(&self, origin: Vector, axes: [Vector; 3]) -> (Vec<Vector>, [Span; 3]) {
        let placed: Vec<Vector> = self
            .corners
            .iter()
            .map(|corner| axes.map(|axis| dot(axis, minus(*corner, origin))))
            .collect();
        let spans = [0, 1, 2].map(|axis| {
            placed
                .iter()
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), corner| {
                    (low.min(corner[axis]), high.max(corner[axis]))
                })
        });
        (placed, spans)
    }
}

/// What a position read from `object`'s surface cites: known within bounds
/// only, so never exact.
pub(super) fn cited(object: &ObjectId) -> Evidence {
    Evidence {
        source: object.source.clone(),
        locator: format!("measured-surface:{object}"),
        exact: false,
        witness: None,
        place: None,
    }
}

/// An opening's measured void.
pub(super) struct Void {
    surface: Surface,
    evidence: Vec<Evidence>,
}

impl Void {
    /// Measures the void of `object`, whose stated body `why` it is not
    /// placed from the body set names.
    pub(super) fn read(
        context: &RuleContext<'_>,
        object: &Object,
        why: &str,
        mut evidence: Vec<Evidence>,
    ) -> Result<Self, Unavailable> {
        let surface = Surface::measured(context, &object.id, true).map_err(|(reason, cause)| {
            (
                reason,
                message!(
                    "{why}, and its void cannot be measured: {cause}",
                    why,
                    cause
                ),
            )
        })?;
        stated_as_measured(context, &object.id).map_err(|(reason, cause)| {
            (
                reason,
                message!("{why}, and its void cannot be placed: {cause}", why, cause),
            )
        })?;
        evidence.push(cited(&object.id));
        Ok(Self { surface, evidence })
    }

    pub(super) fn evidence(&self) -> &[Evidence] {
        &self.evidence
    }

    /// Lays the void against a host's `axes` (its length, its height and
    /// through it) from its section origin `host` in model coordinates.
    pub(super) fn lay(&self, host: Vector, axes: [Vector; 3]) -> Laid {
        let host = self.surface.origin.point_to_local(host);
        let slack = self.surface.slack(host);
        let (placed, spans) = self.surface.along(host, axes);
        let off = off_box(&placed, &self.surface.triangles, spans, slack);
        let shrunk = off.unwrap_or([0.0; 3]);
        let [length, height, through] = [0, 1, 2].map(|axis| {
            let (low, high) = spans[axis];
            let doubt = slack + shrunk[axis];
            Extent {
                inner: (low + doubt, high - doubt),
                outer: (low - slack, high + slack),
            }
        });
        let area = |pick: fn(&Extent) -> Span| {
            let side = |extent: &Extent| pick(extent).1 - pick(extent).0;
            side(&length) * side(&height)
        };
        let filled = off.is_some();
        Laid {
            area: filled.then(|| (area(|extent| extent.inner), area(|extent| extent.outer))),
            length,
            height,
            through,
            exact: filled,
            section_exact: filled,
            meshed: Some(if filled {
                message!(
                    "it is placed from its measured void, known within {outer}",
                    outer = metres(length.inner.0 - length.outer.0)
                )
            } else {
                "it is placed from its measured void, which is not shown to be a box along \
                 its host's axes"
                    .to_owned()
            }),
        }
    }
}

/// Whether `object`'s stated body and its measured surface stand in one
/// frame. The body set places a body by the frame its source caches, the
/// geometry by the one it derives; they are one for a chain of plain local
/// placements, which are the ones the object-frame service answers for. A
/// placement along a curve may state a cache turned against the derived
/// frame, so what the service refuses is refused here.
pub(super) fn stated_as_measured(
    context: &RuleContext<'_>,
    object: &ObjectId,
) -> Result<(), Unavailable> {
    context
        .services
        .get::<ObjectFrameServiceHandle>()
        .ok_or_else(|| {
            (
                NotEvaluatedReason::MissingService,
                "no object-frame service states that measured and stated positions share a \
                 frame"
                    .to_owned(),
            )
        })?
        .object_frame(object)
        .map(|_| ())
        .map_err(|error| frame_error(&error))
}

/// The surface's corners, those at one position made one, and its
/// triangles by them, one collapsed to a line or point left out.
fn welded(positions: &[Vector], triangles: &[[u32; 3]]) -> (Vec<Vector>, Vec<[usize; 3]>) {
    let mut known: BTreeMap<[u64; 3], usize> = BTreeMap::new();
    let mut corners = Vec::new();
    let mut corner = |index: u32| {
        // The surface's own check holds every index within its positions;
        // adding zero makes the two zeros one.
        let position = positions[index as usize].map(|value| value + 0.0);
        *known.entry(position.map(f64::to_bits)).or_insert_with(|| {
            corners.push(position);
            corners.len() - 1
        })
    };
    let triangles = triangles
        .iter()
        .map(|triangle| triangle.map(&mut corner))
        .filter(|[a, b, c]| a != b && b != c && c != a)
        .collect();
    (corners, triangles)
}

/// Whether the triangles are a closed oriented surface: every edge is run
/// through as often one way as the other.
fn closed(triangles: &[[usize; 3]]) -> bool {
    let mut edges: BTreeMap<(usize, usize), i64> = BTreeMap::new();
    for [a, b, c] in triangles {
        for (from, to) in [(a, b), (b, c), (c, a)] {
            *edges.entry((*from.min(to), *from.max(to))).or_default() +=
                if from < to { 1 } else { -1 };
        }
    }
    !triangles.is_empty() && edges.values().all(|balance| *balance == 0)
}

/// Whether the closed surface `triangles` over `corners` is the boundary of
/// the box `spans`, and then how far along each axis a corner taken as on a
/// side lies off it; `None` where it is not shown to be.
///
/// Take each corner within [`ON_SIDE`] of a side onto it. If every triangle
/// then lies in one side of the box, the moved surface is a closed surface
/// within the box's boundary, a sphere, so it covers that boundary some
/// whole number `k` of times and encloses `k` times the box's volume: a
/// volume that is not zero shows that it covers all of it. Each triangle
/// moved only near its side, so a point of the box farther from every side
/// than the corners moved is enclosed by the true surface as by the moved
/// one, `k` times and not at all by none: the opening holds the box shrunk
/// by the returned distances. Collapsed or subdivided sides, overlapping
/// triangles and the surface's orientation do not matter.
pub(super) fn off_box(
    corners: &[Vector],
    triangles: &[[usize; 3]],
    spans: [Span; 3],
    slack: f64,
) -> Option<[f64; 3]> {
    // Each side needs room to tell its two ends apart and to be shrunk.
    if spans
        .iter()
        .any(|(low, high)| high - low <= 4.0 * (ON_SIDE + slack))
    {
        return None;
    }
    let mut off = [0.0_f64; 3];
    // Each corner within the unit box: 0 and 1 are its sides.
    let moved: Vec<Vector> = corners
        .iter()
        .map(|corner| {
            [0, 1, 2].map(|axis| {
                let (low, high) = spans[axis];
                let (from_low, from_high) = (corner[axis] - low, high - corner[axis]);
                if from_low <= ON_SIDE {
                    off[axis] = off[axis].max(from_low);
                    0.0
                } else if from_high <= ON_SIDE {
                    off[axis] = off[axis].max(from_high);
                    1.0
                } else {
                    from_low / (high - low)
                }
            })
        })
        .collect();
    let mut volume = 0.0;
    for triangle in triangles {
        let [a, b, c] = triangle.map(|corner| moved[corner]);
        #[allow(clippy::float_cmp)]
        let in_side = (0..3).any(|axis| {
            (a[axis] == 0.0 || a[axis] == 1.0) && a[axis] == b[axis] && b[axis] == c[axis]
        });
        if !in_side {
            return None;
        }
        volume += a[0] * (b[1] * c[2] - b[2] * c[1])
            + a[1] * (b[2] * c[0] - b[0] * c[2])
            + a[2] * (b[0] * c[1] - b[1] * c[0]);
    }
    // Six times the enclosed volume, a multiple of six in the unit box.
    (volume.abs() > 3.0).then_some(off)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The unit cube's corners, each bit of the index one coordinate.
    fn cube() -> Vec<Vector> {
        (0..8_u8)
            .map(|index| [0, 1, 2].map(|axis| f64::from((index >> axis) & 1)))
            .collect()
    }

    /// The cube's twelve triangles, facing out.
    fn sides() -> Vec<[usize; 3]> {
        [
            [0, 4, 6, 2],
            [1, 3, 7, 5],
            [0, 1, 5, 4],
            [2, 6, 7, 3],
            [0, 2, 3, 1],
            [4, 5, 7, 6],
        ]
        .into_iter()
        .flat_map(|[a, b, c, d]| [[a, b, c], [a, c, d]])
        .collect()
    }

    const UNIT: [Span; 3] = [(0.0, 1.0); 3];

    #[test]
    fn a_box_is_shown_however_it_is_wound_and_a_corner_off_it_is_counted() {
        assert!(closed(&sides()));
        assert_eq!(off_box(&cube(), &sides(), UNIT, 0.0), Some([0.0; 3]));
        let inward: Vec<_> = sides().into_iter().map(|[a, b, c]| [a, c, b]).collect();
        assert_eq!(off_box(&cube(), &inward, UNIT, 0.0), Some([0.0; 3]));
        let mut nudged = cube();
        nudged[7][0] -= 5e-5;
        let off = off_box(&nudged, &sides(), UNIT, 0.0).unwrap();
        assert!((off[0] - 5e-5).abs() < 1e-12, "{off:?}");
        nudged[7][0] -= 1e-3;
        assert_eq!(off_box(&nudged, &sides(), UNIT, 0.0), None);
    }

    #[test]
    fn a_solid_between_the_boxs_corners_that_does_not_fill_it_is_no_box() {
        // A wedge: the cube less the half beyond a diagonal plane.
        let wedge = [
            [0, 4, 6],
            [0, 6, 2],
            [0, 1, 5],
            [0, 5, 4],
            [0, 2, 1],
            [4, 5, 6],
            [1, 2, 6],
            [1, 6, 5],
        ];
        assert!(closed(&wedge));
        assert_eq!(off_box(&cube(), &wedge, UNIT, 0.0), None);
        // A sheet run both ways covers one side and encloses nothing.
        let sheet = [[0, 4, 6], [0, 6, 4]];
        assert!(closed(&sheet));
        assert_eq!(off_box(&cube(), &sheet, UNIT, 0.0), None);
    }

    #[test]
    fn a_missing_side_leaves_the_surface_open() {
        assert!(!closed(&sides()[2..]));
        assert!(!closed(&[]));
    }

    #[test]
    fn corners_at_one_position_are_one() {
        let soup: Vec<Vector> = sides()
            .iter()
            .flatten()
            .map(|corner| cube()[*corner])
            .collect();
        let triangles: Vec<[u32; 3]> = (0..12).map(|i| [3 * i, 3 * i + 1, 3 * i + 2]).collect();
        let (corners, triangles) = welded(&soup, &triangles);
        assert_eq!(corners.len(), 8);
        assert!(closed(&triangles));
    }
}
