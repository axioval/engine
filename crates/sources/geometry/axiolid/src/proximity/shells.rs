//! Bodies made of several closed shells that overlap one another.
//!
//! A product's body is often several closed items in one representation:
//! the legs, seat and back of a chair, the carcass and doors of a cabinet.
//! Each item is a closed solid, the body is their union, and the items may
//! overlap (a leg runs into the seat) or touch. Meshed side by side they make
//! one mesh that is closed, but whose triangles cross where the items meet,
//! so the volume kernel refuses it as self-intersecting and no volume of the
//! body, or shared with it, is measured.
//!
//! Each shell, though, is a closed solid the kernel measures. From them:
//!
//! - the body's volume is at least its largest shell's and at most the sum
//!   of all of theirs;
//! - the volume it shares with another closed body is at least the largest
//!   shell's shared volume and at most the sum of theirs;
//! - the volume it has outside the other body is at most the sum of each
//!   shell's volume outside it (a point of the union outside the other body
//!   lies in some shell, outside the other body), and at least the largest
//!   of them.
//!
//! The last bounds the share of the smaller body
//! ([`IntersectionVolume::with_subject_outside`]): a chair whose every
//! shell lies inside a room lies wholly inside it, however much its shells
//! overlap, and one with a shell surely sticking out of the room by more
//! than the ratio allows does not.
//!
//! The body's own volume is bounded closer (#525, [`union_bounds`]), from
//! what every two of its shells share. A point of the union in `k` shells
//! is counted `k` times by the sum of their volumes. It lies in
//! `k (k - 1) / 2 >= k - 1` pairs, so the sum less every pair's shared
//! volume is no more than the union (Bonferroni); and any forest over the
//! shells has at most `k - 1` edges among those `k`, so the sum less the
//! shared volumes of a forest's pairs is no less than it (Hunter). Both are
//! the union itself where no three shells share material and the overlapping
//! pairs close no ring: touching stretches, two items running into each
//! other, a chain of them. Shells wound against one another are no such
//! union (one may bound a cavity of another) and are not split.
//!
//! The shared and outside volumes are read of exact meshes are read this way: a
//! tessellation's chord band would have to widen every shell, and none is
//! needed on the corpus behind #312. The body's own volume needs none: the
//! caller widens it by the band round the whole mesh, outside which the
//! true body and the union of the meshed shells are the same.

use axiolid_core::Point3;
use axiolid_inspect::{OverlapError, enclosed_volume, intersection_volume};
use axiolid_mesh::{TriMesh, audit_mesh};
use axioval_engine::{IntersectionVolume, VolumeInterval};

use super::tolerance;

/// A relative margin on sums of certified bounds, so their rounding never
/// tightens them.
const SUM_MARGIN: f64 = 1e-12;

/// One closed shell of a body: its own mesh, enclosed volume and box.
#[derive(Debug)]
pub(crate) struct Shell {
    mesh: TriMesh,
    /// Certified `(lower, upper)` enclosed volume.
    volume: (f64, f64),
    min: [f64; 3],
    max: [f64; 3],
}

impl Shell {
    /// The bytes the shell holds: its mesh's corners and triangles.
    pub(crate) fn bytes(&self) -> usize {
        self.mesh.positions.len() * std::mem::size_of::<axiolid_core::Point3>()
            + self.mesh.indices.len() * std::mem::size_of::<u32>()
            + std::mem::size_of::<Self>()
    }

    /// Whether its box and `other`'s lie apart.
    fn apart(&self, other: &Self) -> bool {
        (0..3).any(|axis| self.max[axis] < other.min[axis] || other.max[axis] < self.min[axis])
    }

    /// Its certified `(lower, upper)` enclosed volume.
    #[cfg(test)]
    pub(crate) fn volume(&self) -> (f64, f64) {
        self.volume
    }
}

/// The closed shells of `mesh`: its triangles grouped by the corner indices
/// they share. `None` unless there are at least two and each is a closed,
/// consistently wound two-manifold whose volume the kernel certifies; a
/// single shell is the whole mesh the kernel already refused. `None` too
/// where some are wound outward and others inward: one may be the cavity of
/// another, which their union would fill.
pub(crate) fn shells(mesh: &TriMesh) -> Option<Vec<Shell>> {
    let positions = mesh.positions.len();
    let mut parent: Vec<usize> = (0..positions).collect();
    let corners: Vec<[usize; 3]> = mesh
        .indices
        .as_chunks::<3>()
        .0
        .iter()
        .map(|corner| [corner[0] as usize, corner[1] as usize, corner[2] as usize])
        .collect();
    if corners.iter().flatten().any(|&index| index >= positions) {
        return None;
    }
    for &[a, b, c] in &corners {
        let first = root(&mut parent, a);
        for other in [b, c] {
            let other = root(&mut parent, other);
            if other != first {
                parent[other] = first;
            }
        }
    }
    // Shells in the order of their first triangle, so the result does not
    // depend on the union's choice of roots.
    let mut groups: Vec<Vec<[usize; 3]>> = Vec::new();
    let mut slot = vec![usize::MAX; positions];
    for triangle in &corners {
        let shell = root(&mut parent, triangle[0]);
        if slot[shell] == usize::MAX {
            slot[shell] = groups.len();
            groups.push(Vec::new());
        }
        groups[slot[shell]].push(*triangle);
    }
    if groups.len() < 2 {
        return None;
    }
    let tolerance = tolerance().ok()?;
    let mut outward = None;
    groups
        .into_iter()
        .map(|triangles| {
            let mut renumbered = vec![u32::MAX; positions];
            let mut points = Vec::new();
            let mut indices = Vec::with_capacity(triangles.len() * 3);
            for index in triangles.into_iter().flatten() {
                if renumbered[index] == u32::MAX {
                    renumbered[index] = u32::try_from(points.len()).ok()?;
                    points.push(mesh.positions[index]);
                }
                indices.push(renumbered[index]);
            }
            let shell = TriMesh::new(points, indices);
            if !audit_mesh(&shell, tolerance).is_closed_two_manifold() {
                return None;
            }
            let volume = enclosed_volume(&shell).ok()?;
            let wound =
                crate::face_normals::signed_volume(&crate::geometry::triangles(&shell)) > 0.0;
            if *outward.get_or_insert(wound) != wound {
                return None;
            }
            let (mut min, mut max) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
            for point in &shell.positions {
                for (axis, value) in point.to_array().into_iter().enumerate() {
                    min[axis] = min[axis].min(value);
                    max[axis] = max[axis].max(value);
                }
            }
            Some(Shell {
                mesh: shell,
                volume: (volume.lower, volume.upper),
                min,
                max,
            })
        })
        .collect()
}

/// The root of `at`'s set, halving the path on the way.
fn root(parent: &mut [usize], mut at: usize) -> usize {
    while parent[at] != at {
        parent[at] = parent[parent[at]];
        at = parent[at];
    }
    at
}

/// Certified bounds wider than this, in cubic metres, are sought again with
/// one mesh moved aside ([`shared_volume`]).
const WIDE_VOLUME: f64 = 1e-9;

/// Two shifts, in metres, far beyond the rounding of building coordinates
/// and far below any length read of them. No plane of a building is likely
/// to hold both.
const ASIDE: [[f64; 3]; 2] = [[0.41e-9, 0.67e-9, 0.53e-9], [-0.73e-9, 0.37e-9, 0.47e-9]];

/// The volume two closed meshes share, certified, as `(lower, upper)`.
///
/// Faces of one plane that a turned placement rounded a few units in the
/// last place apart cross along a line the kernel cannot place, so it bounds
/// what they enclose by all they might: items flush with one another came
/// out sharing anything from nothing to all they do. Moved aside by a
/// nanometre ([`ASIDE`]) they are plainly apart. Moving each corner of a
/// closed surface by at most `d` changes which side a point lies on only
/// within `d` of it, so the volume shared then is the one shared before to
/// within the volume that close to the moved mesh. Every reading so widened
/// is certified, and the narrower one is taken.
pub(crate) fn shared_volume(first: &TriMesh, second: &TriMesh) -> Result<(f64, f64), OverlapError> {
    let volume = intersection_volume(first, second)?;
    let (mut lower, mut upper) = (volume.lower, volume.upper);
    for by in ASIDE {
        if upper - lower <= WIDE_VOLUME {
            break;
        }
        let by = Point3::from_array(by);
        let mut moved = 0.0_f64;
        let mut aside = second.clone();
        for (to, from) in aside.positions.iter_mut().zip(&second.positions) {
            *to = *from + by;
            moved = moved.max((*to - *from).length());
        }
        if let Ok(volume) = intersection_volume(first, &aside) {
            let within = super::tube(&crate::geometry::triangles(second), moved * (1.0 + 1e-9));
            let narrowed = (
                lower.max(volume.lower - within),
                upper.min(volume.upper + within),
            );
            if narrowed.0 <= narrowed.1 {
                (lower, upper) = narrowed;
            }
        }
    }
    Ok((lower, upper))
}

/// Bounds of the volume of a union of closed bodies of the given `volumes`,
/// from the volumes `shared` by pairs of them (a pair left out shares
/// nothing), each a certified `(lower, upper)`: the sum less every pair's
/// upper bound, and no less than the largest body, to the sum less the
/// lower bounds of a forest of the pairs, the heaviest one (module
/// documentation).
pub(crate) fn union_bounds(
    volumes: &[(f64, f64)],
    shared: &[(usize, usize, (f64, f64))],
) -> (f64, f64) {
    let sum = volumes.iter().fold((0.0, 0.0), |sum, volume| {
        (sum.0 + volume.0, sum.1 + volume.1)
    });
    let largest = volumes.iter().map(|volume| volume.0).fold(0.0, f64::max);
    let overlaps: f64 = shared.iter().map(|(.., shared)| shared.1).sum();
    let mut heaviest: Vec<&(usize, usize, (f64, f64))> = shared
        .iter()
        .filter(|(.., shared)| shared.0 > 0.0)
        .collect();
    heaviest.sort_by(|a, b| b.2.0.total_cmp(&a.2.0));
    let mut parent: Vec<usize> = (0..volumes.len()).collect();
    let mut forest = 0.0;
    for &&(first, second, (lower, _)) in &heaviest {
        let (first, second) = (root(&mut parent, first), root(&mut parent, second));
        if first != second {
            parent[second] = first;
            forest += lower;
        }
    }
    // The sums round; what is subtracted is as large as the sum at most.
    let margin = if forest > 0.0 {
        sum.1 * SUM_MARGIN
    } else {
        0.0
    };
    let upper = (sum.1 - forest + margin).min(sum.1).max(largest);
    ((sum.0 - overlaps).max(largest).min(upper), upper)
}

/// The volume of the union of `shells`, bounded through what every two of
/// them share. `None` where the kernel refuses a pair.
pub(crate) fn enclosed(shells: &[Shell]) -> Option<(f64, f64)> {
    let volumes: Vec<(f64, f64)> = shells.iter().map(|shell| shell.volume).collect();
    let mut shared = Vec::new();
    for (index, first) in shells.iter().enumerate() {
        for (second, other) in shells.iter().enumerate().skip(index + 1) {
            if !first.apart(other) {
                let volume = shared_volume(&first.mesh, &other.mesh).ok()?;
                shared.push((index, second, volume));
            }
        }
    }
    Some(union_bounds(&volumes, &shared))
}

/// Whether a shell of `shells` shares material with one whose box holds its
/// box. The volume kernel tells crossing triangles, not a shell lying whole
/// inside another, which it counts twice: such a body is measured shell by
/// shell.
pub(crate) fn nested(shells: &[Shell]) -> bool {
    let within = |inner: &Shell, outer: &Shell| {
        (0..3).all(|axis| outer.min[axis] <= inner.min[axis] && inner.max[axis] <= outer.max[axis])
    };
    shells.iter().enumerate().any(|(index, first)| {
        shells[index + 1..].iter().any(|second| {
            (within(first, second) || within(second, first))
                && intersection_volume(&first.mesh, &second.mesh)
                    .is_ok_and(|shared| shared.lower > 0.0)
        })
    })
}

/// The closed meshes whose union a body is: its `shells`, else its `whole`
/// mesh.
pub(crate) fn meshes<'a>(shells: Option<&'a [Shell]>, whole: &'a TriMesh) -> Vec<&'a TriMesh> {
    shells.map_or_else(
        || vec![whole],
        |shells| shells.iter().map(|shell| &shell.mesh).collect(),
    )
}

/// The volume two bodies given as unions of closed meshes share: at least
/// the most a mesh of one shares with a mesh of the other, at most the sum
/// of all of those. `None` where the kernel refuses a pair.
pub(crate) fn shared(first: &[&TriMesh], second: &[&TriMesh]) -> Option<(f64, f64)> {
    let mut shared = (0.0_f64, 0.0_f64);
    for one in first {
        for other in second {
            let (lower, upper) = shared_volume(one, other).ok()?;
            shared = (shared.0.max(lower), shared.1 + upper);
        }
    }
    Some((shared.0, shared.1 * (1.0 + SUM_MARGIN)))
}

/// The volume a body of overlapping `shells` shares with the closed body
/// `other` (its mesh, certified volume and box), bounded shell by shell,
/// with what the shells have outside it; `shells_are_subject` orients the
/// result. `disjoint` bodies share nothing. `None` where the kernel refuses
/// a shell against `other`.
pub(crate) fn intersection(
    shells: &[Shell],
    other: &TriMesh,
    other_volume: (f64, f64),
    other_box: ([f64; 3], [f64; 3]),
    disjoint: bool,
    shells_are_subject: bool,
) -> Option<IntersectionVolume> {
    let mut own = (0.0_f64, 0.0_f64);
    let mut shared = (0.0_f64, 0.0_f64);
    let mut outside = (0.0_f64, 0.0_f64);
    for shell in shells {
        own = (own.0.max(shell.volume.0), own.1 + shell.volume.1);
        let apart = (0..3)
            .any(|axis| shell.max[axis] < other_box.0[axis] || other_box.1[axis] < shell.min[axis]);
        let (lower, upper) = if disjoint || apart {
            (0.0, 0.0)
        } else {
            let volume = intersection_volume(&shell.mesh, other).ok()?;
            (volume.lower, volume.upper)
        };
        shared = (shared.0.max(lower), shared.1 + upper);
        outside = (
            outside.0.max(shell.volume.0 - upper),
            outside.1 + (shell.volume.1 - lower).max(0.0),
        );
    }
    own.1 *= 1.0 + SUM_MARGIN;
    outside.1 *= 1.0 + SUM_MARGIN;
    let upper = (shared.1 * (1.0 + SUM_MARGIN))
        .min(own.1)
        .min(other_volume.1);
    let lower = if disjoint {
        0.0
    } else {
        shared.0.max((own.0 - outside.1) * (1.0 - SUM_MARGIN))
    };
    if lower > upper {
        return None;
    }
    let interval = |(lower, upper): (f64, f64)| VolumeInterval::try_new(lower, upper).ok();
    let (own, other) = (interval(own)?, interval(other_volume)?);
    let outside = interval((outside.0.max(0.0).min(outside.1), outside.1))?;
    let shared = interval((lower, upper))?;
    Some(if shells_are_subject {
        IntersectionVolume::try_new(shared, own, other)
            .ok()?
            .with_subject_outside(outside)
    } else {
        IntersectionVolume::try_new(shared, other, own)
            .ok()?
            .with_counterpart_outside(outside)
    })
}
