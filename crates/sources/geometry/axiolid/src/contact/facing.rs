//! Where the facing sides of two bodies lie within a clearance of each other
//! (#567).
//!
//! The faces of a subject looking to the requested side and those of a
//! counterpart looking back are paired triangle by triangle, found through
//! the bodies' indexes. Over the part of plan both triangles cover, both are
//! planar, so the vertical clearance between them, positive apart and
//! negative where they reach into each other, is linear: the part of it
//! within a band is cut out by two half planes. The union of what every pair
//! leaves is where the sides are in contact, a spot covered by several pairs
//! or counterparts once.
//!
//! A closed body's faces look the way its signed volume says. An open
//! surface has no outside: each of its faces looks both up and down.

use std::sync::Arc;

use axiolid_core::Point3;
use axioval_engine::{Bounds3, ContactSide};

use crate::geometry::Triangle;
use crate::height_above::plan_of;
use crate::plan_area::rounded;
use crate::planar::{PlanarRefusal, measured_overlap_area, refused_ring};
use crate::proximity::LINEAR_TOLERANCE;
use crate::proximity::bodies::IndexedBody;
use crate::vertical_surface::{clip, height_at, over, plan_area};

/// Plan area below which two triangles only touch.
const TOUCH_AREA: f64 = 1e-12;

/// How far a face's normal may lie from level, as a share of its length,
/// for the face to stand upright: what the rounding of coordinates to single
/// precision leans a face.
const UPRIGHT: f64 = 1e-7;

/// A body's faces looking one way.
pub(super) struct Looking {
    body: Arc<IndexedBody>,
    /// By triangle, how steep it is, metres of height per metre of plan;
    /// `None` where it looks another way or stands upright.
    steepness: Vec<Option<f64>>,
}

impl Looking {
    /// The faces of `body` looking up, or down. One leaning so little that
    /// its plan is no wider than twice `deviation`, how far its corners may
    /// lie off, stands upright: what it covers lies along the body's outline.
    pub(super) fn new(body: Arc<IndexedBody>, up: bool, deviation: f64) -> Self {
        let outward = if body.solid {
            crate::face_normals::signed_volume(&body.soup.items)
        } else {
            0.0
        };
        let steepness = body
            .soup
            .items
            .iter()
            .zip(&body.soup.boxes)
            .map(|([a, b, c], bounds)| {
                let normal = (*b - *a).cross(*c - *a);
                let (level, length) = (normal.z.abs(), normal.length());
                let lean = level / length;
                let height = bounds.max()[2] - bounds.min()[2];
                let upright = lean.is_nan()
                    || lean <= UPRIGHT
                    || (lean < 0.1 && lean * height <= 2.0 * deviation);
                let looks = outward == 0.0 || (normal.z * outward > 0.0) == up;
                (looks && !upright).then(|| normal.x.hypot(normal.y) / level)
            })
            .collect();
        Self { body, steepness }
    }

    fn steepest(&self) -> f64 {
        self.steepness.iter().flatten().fold(0.0, |a, b| a.max(*b))
    }
}

/// The part of plan two facing triangles share.
pub(super) struct Piece {
    /// Its corners, with the clearance there as their `z`.
    corners: Vec<Point3>,
    /// How steep the subject's triangle and the counterpart's are.
    pub(super) steepness: [f64; 2],
}

impl Piece {
    /// The least and the greatest clearance over it.
    pub(super) fn clearance(&self) -> (f64, f64) {
        self.corners
            .iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), corner| {
                (low.min(corner.z), high.max(corner.z))
            })
    }

    /// The part of it whose clearance lies within `band`.
    fn within(&self, (low, high): (f64, f64)) -> Vec<Point3> {
        let above = clip(&self.corners, |corner| corner.z - low);
        clip(&above, |corner| high - corner.z)
    }

    /// The plan area of that part.
    pub(super) fn area_within(&self, band: (f64, f64)) -> f64 {
        plan_area(&self.within(band))
    }
}

/// The facing faces of a subject and one counterpart that come within reach
/// of each other.
pub(super) struct Meeting {
    pub(super) pieces: Vec<Piece>,
    /// The faces the pieces are of, the subject's and the counterpart's.
    faces: [Vec<Triangle>; 2],
}

impl Meeting {
    /// Pairs the faces of `subject` looking to `side` with those of
    /// `counterpart` looking back whose clearance may be within
    /// `[-into - deviation, gap + deviation]`, the deviation grown by how
    /// steep they are, in plan about `origin`.
    pub(super) fn of(
        subject: &Looking,
        counterpart: &Looking,
        side: ContactSide,
        (into, gap): (f64, f64),
        deviation: f64,
        origin: [f64; 2],
    ) -> Self {
        let slack = if deviation > 0.0 {
            deviation * (1.0 + subject.steepest() + counterpart.steepest())
        } else {
            0.0
        };
        let (into, gap) = (into + slack, gap + slack);
        // How far below and above a face its counterpart may lie.
        let (below, above) = match side {
            ContactSide::Below => (gap, into),
            ContactSide::Above => (into, gap),
        };
        let local = |triangle: &Triangle| {
            triangle.map(|p| Point3::new(p.x - origin[0], p.y - origin[1], p.z))
        };
        let mut pieces = Vec::new();
        let mut met = vec![false; counterpart.steepness.len()];
        let mut own = Vec::new();
        for (index, steep) in subject.steepness.iter().enumerate() {
            let Some(steep) = *steep else { continue };
            let bounds = &subject.body.soup.boxes[index];
            let (mut min, mut max) = (bounds.min(), bounds.max());
            min[2] -= below;
            max[2] += above;
            let Ok(probe) = Bounds3::try_new(min, max) else {
                continue;
            };
            let face = local(&subject.body.soup.items[index]);
            let mut meets = false;
            for other in counterpart.body.soup.near(&probe) {
                let Some(other_steep) = counterpart.steepness[other] else {
                    continue;
                };
                let facing = local(&counterpart.body.soup.items[other]);
                let mut corners = over(&face, &plan_of(&facing));
                if corners.len() < 3 || plan_area(&corners) <= TOUCH_AREA {
                    continue;
                }
                for corner in &mut corners {
                    let height = height_at(&facing, corner.x, corner.y).unwrap_or(f64::NAN);
                    corner.z = match side {
                        ContactSide::Below => corner.z - height,
                        ContactSide::Above => height - corner.z,
                    };
                }
                if corners.iter().any(|corner| !corner.z.is_finite()) {
                    continue;
                }
                (meets, met[other]) = (true, true);
                pieces.push(Piece {
                    corners,
                    steepness: [steep, other_steep],
                });
            }
            if meets {
                own.push(face);
            }
        }
        let theirs = met
            .iter()
            .zip(&counterpart.body.soup.items)
            .filter(|(met, _)| **met)
            .map(|(_, triangle)| local(triangle))
            .collect();
        Self {
            pieces,
            faces: [own, theirs],
        }
    }

    /// The least and the greatest clearance any two of its faces could have,
    /// whichever lie over one another, and the steepest of either side.
    pub(super) fn span(&self, side: ContactSide) -> Option<((f64, f64), [f64; 2])> {
        let heights = |faces: &[Triangle]| {
            faces.iter().flatten().map(|point| point.z).fold(
                None,
                |range: Option<(f64, f64)>, z| {
                    let (low, high) = range.unwrap_or((z, z));
                    Some((low.min(z), high.max(z)))
                },
            )
        };
        let (own, theirs) = (heights(&self.faces[0])?, heights(&self.faces[1])?);
        let steepest = self.pieces.iter().fold([0.0_f64; 2], |[a, b], piece| {
            [a.max(piece.steepness[0]), b.max(piece.steepness[1])]
        });
        Some((
            match side {
                ContactSide::Below => (own.0 - theirs.1, own.1 - theirs.0),
                ContactSide::Above => (theirs.0 - own.1, theirs.1 - own.0),
            },
            steepest,
        ))
    }

    /// Whether every two of its faces have a clearance within `band`.
    pub(super) fn lies_within(&self, side: ContactSide, band: (f64, f64)) -> bool {
        self.span(side)
            .is_some_and(|((low, high), _)| band.0 <= low && high <= band.1)
    }

    /// The faces the pieces are of: where all of them are in contact, their
    /// overlap is the region, measured from the corners as they are.
    pub(super) fn faces(&self) -> (&[Triangle], &[Triangle]) {
        (&self.faces[0], &self.faces[1])
    }

    /// The area of plan both sides' faces cover.
    pub(super) fn overlap(&self, tolerance: axiolid_core::Tolerance) -> Result<f64, PlanarRefusal> {
        measured_overlap_area(&self.faces[0], &self.faces[1], tolerance)
    }

    /// The parts of the pieces within the band `band` gives each, as plan
    /// triangles that may lie over one another.
    pub(super) fn within(
        &self,
        tolerance: axiolid_core::Tolerance,
        band: impl Fn(&Piece) -> (f64, f64),
    ) -> Vec<Triangle> {
        self.pieces
            .iter()
            .flat_map(|piece| fan(&piece.within(band(piece)), tolerance))
            .collect()
    }
}

/// A convex plan polygon as triangles about its first corner. Corners the
/// overlay takes for one are one, and a triangle it refuses is left out:
/// neither moves the outline by more than its tolerance.
fn fan(corners: &[Point3], tolerance: axiolid_core::Tolerance) -> Vec<Triangle> {
    let mut kept: Vec<Point3> = Vec::with_capacity(corners.len());
    let apart = |a: &Point3, b: &Point3| (a.x - b.x).hypot(a.y - b.y) > 2.0 * LINEAR_TOLERANCE;
    for corner in corners {
        let corner = Point3::new(corner.x, corner.y, 0.0);
        if kept.last().is_none_or(|last| apart(last, &corner)) {
            kept.push(corner);
        }
    }
    while kept.len() > 1 && !apart(&kept[0], &kept[kept.len() - 1]) {
        kept.pop();
    }
    let Some((&apex, rest)) = kept.split_first() else {
        return Vec::new();
    };
    rest.windows(2)
        .map(|pair| [apex, pair[0], pair[1]])
        .filter(|triangle| {
            let ring = axiolid_overlay::Ring {
                points: triangle
                    .iter()
                    .map(|p| axiolid_core::Point2::new(p.x, p.y))
                    .collect(),
            };
            plan_area(triangle) > TOUCH_AREA && !refused_ring(&ring, tolerance)
        })
        .collect()
}

/// A region of plan measured: its area, the length of its outline and how
/// far settling its corners may have moved it.
pub(super) struct Measured {
    pub(super) area: f64,
    pub(super) perimeter: f64,
    pub(super) rounding: f64,
}

/// The union of plan triangles.
pub(super) fn united(
    soup: Vec<Triangle>,
    tolerance: axiolid_core::Tolerance,
) -> Result<Measured, PlanarRefusal> {
    let measured = rounded::footprint(soup, tolerance)?;
    Ok(Measured {
        area: measured.area(),
        perimeter: measured.perimeter(),
        rounding: measured.rounding,
    })
}

/// Whether some two of the regions may share a spot: their boxes meet.
pub(super) fn overlapping(regions: &[Vec<Triangle>]) -> bool {
    let boxes: Vec<[f64; 4]> = regions
        .iter()
        .filter(|soup| !soup.is_empty())
        .map(|soup| {
            soup.iter().flatten().fold(
                [
                    f64::INFINITY,
                    f64::INFINITY,
                    f64::NEG_INFINITY,
                    f64::NEG_INFINITY,
                ],
                |[x0, y0, x1, y1], p| [x0.min(p.x), y0.min(p.y), x1.max(p.x), y1.max(p.y)],
            )
        })
        .collect();
    boxes.iter().enumerate().any(|(index, a)| {
        boxes[index + 1..]
            .iter()
            .any(|b| a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3])
    })
}
