//! The spaces beside a separating element: `adjacent-across`.
//!
//! A separating element is a straight wall or a flat slab. A body lower than
//! it is wide is a slab or nothing, and one higher than wide a wall or
//! nothing: neither is ever read as the other (#527).
//!
//! A wall's faces are the two long, parallel sides of its plan, one thickness
//! apart, and a space lies beside one when the part of its body within the
//! height the two share comes within the tolerance of the face along at
//! least the overlap, counted along that face's own length: a mitred end
//! leaves the two faces of different lengths (#521). A slab's faces are
//! its top and its bottom, and a space lies beside one when the part of its
//! body within the tolerance of the face shares at least the overlap
//! squared of footprint with the slab.
//!
//! A flat slab is told by its faces, not by where its vertices lie: its top
//! and its bottom, the plan regions where its surface lies on its highest
//! and lowest plane, each cover more than half of its footprint. Points on
//! its side faces, a rebate or a chamfered edge do not matter. Where one of
//! the faces leaves footprint uncovered, a space anywhere over that part and
//! above the slab's underside (below its top) may be beside the surface
//! there, so it counts towards the outer bracket and never the inner one.
//!
//! Every measurement is bracketed: an inner band, shrunk by the margin,
//! shows a space surely beside a face; an outer band, grown by it, shows it
//! surely not. The margin is the overlay's rounding plus the chord
//! deviations of both bodies, so a tessellation is never decided closer
//! than its deviation. A space between the two brackets is undecided, and
//! so is an element that is neither a straight wall nor a flat slab.

use axiolid_core::{Point2, Vec2};
use axiolid_mesh::{TriMesh, TriangleMeshView};

use axioval_ir::ObjectId;

use crate::derived_relationships::{convex_hull, span, thin_axis};
use crate::geometry::mesh_extent;
use crate::planar::{ring_area, ring_perimeter};
use crate::walkable::{Plan, band_footprint, intersect, polygon, subtract};

/// The overlay's rounding and the snapping of its output, in metres: no
/// band edge is trusted closer than this.
const ROUNDING: f64 = 1e-6;

/// A straight wall: its plan lies between two parallel long faces, one
/// thickness apart, and is closed at both ends by whatever cut.
#[derive(Clone, Debug)]
pub(crate) struct Wall {
    /// Unit plan normal through the thickness; the `+` face lies along it.
    normal: Vec2,
    /// Unit plan direction along the wall.
    along: Vec2,
    /// The `-` and the `+` face.
    faces: [WallFace; 2],
    bottom: f64,
    top: f64,
}

/// One long face of a wall.
#[derive(Clone, Copy, Debug)]
struct WallFace {
    /// Its position along the wall's normal.
    at: f64,
    /// Its own two ends, as positions along the wall.
    ends: [f64; 2],
    /// How far each end moves along the wall when the wall's surface moves
    /// by one across it: one more than the cut's run over its rise, so 1
    /// for a square end and 2 for a mitre at 45 degrees.
    drift: [f64; 2],
}

impl WallFace {
    /// The stretch of the wall the face covers, shrunk (`by` negative) or
    /// grown by a move of the surface.
    fn stretch(&self, by: f64) -> (f64, f64) {
        (
            self.ends[0] - by * self.drift[0],
            self.ends[1] + by * self.drift[1],
        )
    }
}

/// A flat slab: a plate between two horizontal planes.
#[derive(Clone, Debug)]
pub(crate) struct Slab {
    bottom: f64,
    top: f64,
    footprint: Plan,
    /// The top and the bottom face.
    faces: [SlabFace; 2],
}

/// One horizontal face of a slab.
#[derive(Clone, Debug)]
struct SlabFace {
    /// The part of the footprint the face covers.
    covered: Plan,
    /// The part it does not cover: a rebate, a chamfer.
    uncovered: Plan,
    /// The area of what neither names, slivers of the overlay's rounding.
    unnamed: f64,
}

/// A separating element ready to be measured against spaces.
#[derive(Clone, Debug)]
pub(crate) enum Separator {
    Wall(Wall),
    Slab(Slab),
}

impl Separator {
    /// How the evidence writes the `+` face's direction.
    pub(crate) fn normal_text(&self) -> String {
        match self {
            Self::Wall(wall) => format!(
                "({:.6},{:.6},0.000000)",
                wall.normal.x + 0.0,
                wall.normal.y + 0.0
            ),
            Self::Slab(_) => "(0.000000,0.000000,1.000000)".into(),
        }
    }
}

/// A space surely beside one face, and the least overlap it surely has.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Beside {
    /// `+1` beside the `+` face, `-1` beside the `-` face.
    pub(crate) sign: f64,
    /// The overlap's lower bound: a length along a wall, an area under a
    /// slab.
    pub(crate) overlap: f64,
}

/// The separating element `element` with body `mesh`, whose surface lies
/// within `deviation` metres of the mesh.
///
/// # Errors
///
/// An element that is neither a flat slab (lower than it is wide, its top
/// and bottom faces covering its footprint, [`slab`]) nor a straight wall
/// (higher than it is wide, its plan between two parallel long faces with a
/// single narrowest direction, [`long_faces`]).
pub(crate) fn separator(element: &ObjectId, mesh: &TriMesh) -> Result<Separator, String> {
    let (min, max) =
        mesh_extent(mesh).ok_or_else(|| format!("element {element} has an empty mesh"))?;
    let (bottom, top) = (min[2], max[2]);
    let positions: Vec<_> = (0..mesh.position_count())
        .map(|index| mesh.position(index))
        .collect();
    let plan: Vec<Point2> = positions.iter().map(|p| Point2::new(p.x, p.y)).collect();
    let hull = convex_hull(&plan);
    if hull.len() < 3 {
        return Err(format!("element {element} has no plan area"));
    }
    let (height, width) = (top - bottom, least_width(&hull));
    if (height - width).abs() <= ROUNDING {
        return Err(format!(
            "element {element} is neither a flat slab nor a wall: it is as high as it is wide"
        ));
    }
    if height < width {
        return slab(element, mesh, (bottom, top)).map(Separator::Slab);
    }
    let axis = thin_axis(&plan).ok_or_else(|| {
        format!("element {element} is neither a flat slab nor a wall with one direction across it")
    })?;
    let along = axis.normal.perp();
    let footprint = band_footprint(element, mesh, bottom, top)?;
    let faces = long_faces(
        &footprint,
        (axis.normal, along),
        span(&hull, axis.normal),
        ROUNDING,
    )
    .map_err(|why| format!("wall {element} is not a straight wall of one thickness: {why}"))?;
    Ok(Separator::Wall(Wall {
        normal: axis.normal,
        along,
        faces,
        bottom,
        top,
    }))
}

/// An end cut may run along the wall at most this many times as far as it
/// runs across it (about 14 degrees off the long faces). A flatter edge, one
/// parallel to the long faces above all, is a stretch of another thickness.
const FLATTEST_CUT: f64 = 4.0;

/// The `-` and the `+` face of the wall with plan `footprint`, between the
/// positions `low` and `high` along `normal`.
///
/// The plan's outline must run once along the `+` line, cross over by an end
/// cut, run once along the `-` line and cross back: `close` tells a corner
/// on a line. Between the two runs the outline has no edge, so the wall is
/// solid from one face to the other over the stretch both cover, but for a
/// notch its end cuts make. An edge within the cuts running along the wall
/// ([`FLATTEST_CUT`]), a cut longer than that many thicknesses, a second run
/// along a line (a recess, a gap) or a face shorter than the wall is thick
/// refuse, saying which.
///
/// Slivers of the overlay's rounding, smaller than `close` along the
/// outline, are left out.
fn long_faces(
    footprint: &Plan,
    (normal, along): (Vec2, Vec2),
    (low, high): (f64, f64),
    close: f64,
) -> Result<[WallFace; 2], String> {
    let thickness = high - low;
    if thickness <= 4.0 * close {
        return Err("it is too thin to tell its two faces apart".into());
    }
    let (_, perimeter, _) = measure(footprint);
    let ring = footprint
        .polygons()
        .iter()
        .map(|polygon| &polygon.outer)
        .max_by(|a, b| ring_area(a).abs().total_cmp(&ring_area(b).abs()))
        .ok_or("it has no plan area")?;
    // Every other piece and every hole is a sliver, or the plan is in parts.
    if (ring_area(ring).abs() - footprint.area()).abs() > close * perimeter
        || footprint
            .polygons()
            .iter()
            .flat_map(|polygon| {
                polygon.holes.iter().chain(
                    (!std::ptr::eq(&raw const polygon.outer, ring)).then_some(&polygon.outer),
                )
            })
            .any(|ring| ring_area(ring).abs() > close * ring_perimeter(ring))
    {
        return Err("its plan is in several parts or has holes".into());
    }
    // Which line each corner lies on: 1 the `+` face's, -1 the `-` face's.
    let corners: Vec<(f64, f64, i8)> = ring
        .points
        .iter()
        .map(|point| {
            let (u, v) = (point.dot(along), point.dot(normal));
            let line = if high - v <= close {
                1
            } else if v - low <= close {
                -1
            } else {
                0
            };
            (u, v, line)
        })
        .collect();
    let count = corners.len();
    let runs = |line: i8| {
        (0..count)
            .filter(|&index| corners[index].2 == line && corners[(index + 1) % count].2 != line)
            .count()
    };
    if runs(1) != 1 || runs(-1) != 1 {
        return Err("its long sides are not two parallel lines, each running through once".into());
    }
    let ends = |line: i8| {
        corners.iter().filter(|corner| corner.2 == line).fold(
            [f64::INFINITY, f64::NEG_INFINITY],
            |[first, last], corner| [first.min(corner.0), last.max(corner.0)],
        )
    };
    let (minus, plus) = (ends(-1), ends(1));
    if (minus[1] - minus[0]).min(plus[1] - plus[0]) < thickness {
        return Err("one of its long sides is shorter than it is thick".into());
    }
    // Each end's cut: the outline's edges off both lines. An edge belongs to
    // the end its middle is nearer to.
    let middle = 0.25 * (minus[0] + minus[1] + plus[0] + plus[1]);
    let mut drift = [1.0_f64; 2];
    let mut reach = [
        [minus[0].min(plus[0]), minus[0].max(plus[0])],
        [minus[1].min(plus[1]), minus[1].max(plus[1])],
    ];
    for index in 0..count {
        let (from, to) = (corners[index], corners[(index + 1) % count]);
        if from.2 == to.2 && from.2 != 0 {
            continue;
        }
        let (run, rise) = ((to.0 - from.0).abs(), (to.1 - from.1).abs());
        if run > FLATTEST_CUT * (rise + close) {
            return Err(format!(
                "its plan runs on at another thickness for {run:.6} m along it"
            ));
        }
        let end = usize::from(f64::midpoint(from.0, to.0) > middle);
        for u in [from.0, to.0] {
            reach[end] = [reach[end][0].min(u), reach[end][1].max(u)];
        }
        if run > close {
            drift[end] = drift[end].max(1.0 + (run / rise).min(FLATTEST_CUT));
        }
    }
    if reach
        .iter()
        .any(|[first, last]| last - first > FLATTEST_CUT * thickness + close)
    {
        return Err("an end cut runs too far along it".into());
    }
    Ok([(low, minus), (high, plus)].map(|(at, ends)| WallFace { at, ends, drift }))
}

/// The flat slab `mesh` is, between its lowest and highest elevation.
///
/// Each face is the plan of the body's part within [`ROUNDING`] of its
/// plane: there the surface lies on the plane but for that much, which the
/// margin of every bracket covers.
fn slab(element: &ObjectId, mesh: &TriMesh, (bottom, top): (f64, f64)) -> Result<Slab, String> {
    let footprint = band_footprint(element, mesh, bottom, top)?;
    if footprint.is_empty() {
        return Err(format!("slab {element} has no footprint"));
    }
    let (area, perimeter, _) = measure(&footprint);
    let face = |name: &str, (low, high): (f64, f64)| {
        let covered = band_footprint(element, mesh, low, high)?;
        let left = (area - covered.area()).max(0.0);
        if left >= 0.5 * area {
            return Err(format!(
                "element {element} is neither a flat slab nor a wall: it is lower than it is \
                 wide, but its {name} face covers {:.0} % of its footprint",
                100.0 * covered.area() / area
            ));
        }
        if left <= ROUNDING * perimeter {
            return Ok(SlabFace {
                covered: footprint.clone(),
                uncovered: Plan::empty(),
                unnamed: left,
            });
        }
        let uncovered = subtract(&footprint, &covered)?;
        Ok(SlabFace {
            unnamed: (left - uncovered.area()).max(0.0),
            covered,
            uncovered,
        })
    };
    let faces = [
        face("top", (top - ROUNDING, top))?,
        face("bottom", (bottom, bottom + ROUNDING))?,
    ];
    Ok(Slab {
        bottom,
        top,
        footprint,
        faces,
    })
}

/// The faces of `separator` (body deviation `element_deviation`) the space
/// `space` (body `mesh`, deviation `space_deviation`) surely lies beside.
///
/// # Errors
///
/// When whether the space lies beside a face is undecided: it may or may
/// not lie within `tolerance` of it, or share `overlap` with it, as far as
/// the margins tell; or a band could not be computed.
pub(crate) fn beside(
    element: &ObjectId,
    separator: &Separator,
    element_deviation: f64,
    space: &ObjectId,
    mesh: &TriMesh,
    space_deviation: f64,
    (tolerance, overlap): (f64, f64),
) -> Result<Vec<Beside>, String> {
    let deviation = (element_deviation, space_deviation);
    let mut found = Vec::new();
    match separator {
        Separator::Wall(wall) => {
            beside_wall(
                element,
                wall,
                space,
                mesh,
                deviation,
                (tolerance, overlap),
                &mut found,
            )?;
        }
        Separator::Slab(slab) => {
            beside_slab(
                element,
                slab,
                space,
                mesh,
                deviation,
                (tolerance, overlap),
                &mut found,
            )?;
        }
    }
    Ok(found)
}

/// [`beside`] for a wall.
fn beside_wall(
    element: &ObjectId,
    wall: &Wall,
    space: &ObjectId,
    mesh: &TriMesh,
    (element_deviation, space_deviation): (f64, f64),
    (tolerance, overlap): (f64, f64),
    found: &mut Vec<Beside>,
) -> Result<(), String> {
    let deviation = element_deviation + space_deviation;
    let margin = ROUNDING + deviation;
    let (min, max) = mesh_extent(mesh).ok_or_else(|| format!("space {space} has an empty mesh"))?;
    let (low, high) = (wall.bottom.max(min[2]), wall.top.min(max[2]));
    let shared = high - low;
    if shared + deviation <= ROUNDING {
        return Ok(());
    }
    if shared - deviation <= ROUNDING {
        return Err(format!(
            "whether space {space} shares any height with wall {element} is undecided: \
             they share {shared:.6} m within a deviation of {deviation:.6} m"
        ));
    }
    let region = band_footprint(space, mesh, low, high)?;
    for sign in [1.0, -1.0] {
        let long = &wall.faces[usize::from(sign > 0.0)];
        let face = long.at;
        let outer = wall_band(
            wall,
            (face - sign * margin, face + sign * (tolerance + margin)),
            long.stretch(margin),
        );
        let upper = outer
            .map(|band| intersect(&region, &band))
            .transpose()?
            .and_then(|hit| extent_along(&hit, wall.along))
            .map(|length| length + 2.0 * space_deviation);
        // An empty stretch or strip makes no band.
        let inner = (tolerance > 2.0 * margin)
            .then(|| {
                wall_band(
                    wall,
                    (face + sign * margin, face + sign * (tolerance - margin)),
                    long.stretch(-margin),
                )
            })
            .flatten();
        let lower = inner
            .map(|band| intersect(&region, &band))
            .transpose()?
            .and_then(|hit| extent_along(&hit, wall.along))
            .map(|length| length - 2.0 * space_deviation);
        decide(sign, lower, upper, overlap, found).map_err(|(lower, upper)| {
            format!(
                "whether space {space} lies within {tolerance} m of the {} face of wall \
                 {element} along at least {overlap} m is undecided: it does along between \
                 {lower:.6} and {upper:.6} m",
                if sign > 0.0 { '+' } else { '-' }
            )
        })?;
    }
    Ok(())
}

/// [`beside`] for a slab.
fn beside_slab(
    element: &ObjectId,
    slab: &Slab,
    space: &ObjectId,
    mesh: &TriMesh,
    (element_deviation, space_deviation): (f64, f64),
    (tolerance, overlap): (f64, f64),
    found: &mut Vec<Beside>,
) -> Result<(), String> {
    let deviation = element_deviation + space_deviation;
    let margin = ROUNDING + deviation;
    let need = overlap * overlap;
    for sign in [1.0, -1.0] {
        // Where the face leaves footprint uncovered, the surface lies
        // somewhere between the slab's two planes (`deep`).
        let (face, outer, inner, deep) = if sign > 0.0 {
            (
                &slab.faces[0],
                (slab.top - margin, slab.top + tolerance + margin),
                (slab.top + margin, slab.top + tolerance - margin),
                (slab.bottom + margin, slab.top + tolerance + margin),
            )
        } else {
            (
                &slab.faces[1],
                (slab.bottom - tolerance - margin, slab.bottom + margin),
                (slab.bottom - tolerance + margin, slab.bottom - margin),
                (slab.bottom - tolerance - margin, slab.top - margin),
            )
        };
        let grown = |plan: &Plan| {
            let (area, perimeter, vertices) = measure(plan);
            area + deviation * perimeter + std::f64::consts::PI * deviation * deviation * vertices
        };
        let hit = intersect(
            &band_footprint(space, mesh, outer.0, outer.1)?,
            &slab.footprint,
        )?;
        let mut upper = (!hit.is_empty()).then(|| grown(&hit) + face.unnamed);
        if !face.uncovered.is_empty() {
            let hit = intersect(
                &band_footprint(space, mesh, deep.0, deep.1)?,
                &face.uncovered,
            )?;
            if !hit.is_empty() {
                upper = Some(upper.unwrap_or(face.unnamed) + grown(&hit));
            }
        }
        let lower = if inner.1 - inner.0 > 0.0 {
            let hit = intersect(
                &band_footprint(space, mesh, inner.0, inner.1)?,
                &face.covered,
            )?;
            (!hit.is_empty()).then(|| {
                let (area, perimeter, _) = measure(&hit);
                area - deviation * perimeter
            })
        } else {
            None
        };
        decide(sign, lower, upper, need, found).map_err(|(lower, upper)| {
            format!(
                "whether space {space} lies within {tolerance} m of the {} of slab \
                 {element} over at least {need} m² is undecided: it does over between \
                 {lower:.6} and {upper:.6} m²",
                if sign > 0.0 { "top" } else { "bottom" }
            )
        })?;
    }
    Ok(())
}

/// Records a face the space is surely beside; `Err` with both bounds when
/// it may or may not be.
fn decide(
    sign: f64,
    lower: Option<f64>,
    upper: Option<f64>,
    need: f64,
    found: &mut Vec<Beside>,
) -> Result<(), (f64, f64)> {
    match (lower, upper) {
        (Some(lower), _) if lower >= need => {
            found.push(Beside {
                sign,
                overlap: lower,
            });
            Ok(())
        }
        (_, None) => Ok(()),
        (_, Some(upper)) if upper < need => Ok(()),
        (lower, Some(upper)) => Err((lower.unwrap_or(0.0).max(0.0), upper)),
    }
}

/// The plan rectangle across `across` and along `along` a wall, as
/// positions along its normal and its length.
fn wall_band(wall: &Wall, across: (f64, f64), along: (f64, f64)) -> Option<Plan> {
    let (v0, v1) = (across.0.min(across.1), across.0.max(across.1));
    let (u0, u1) = along;
    if v1 <= v0 || u1 <= u0 {
        return None;
    }
    let at = |u: f64, v: f64| {
        let point = wall.along * u + wall.normal * v;
        Point2::new(point.x, point.y)
    };
    polygon(vec![at(u0, v0), at(u1, v0), at(u1, v1), at(u0, v1)]).map(Plan::piece)
}

/// How far a plan region reaches along `direction`, `None` when it is empty.
fn extent_along(plan: &Plan, direction: Vec2) -> Option<f64> {
    let (low, high) = plan
        .polygons()
        .iter()
        .flat_map(|polygon| &polygon.outer.points)
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), point| {
            let at = point.x * direction.x + point.y * direction.y;
            (low.min(at), high.max(at))
        });
    (high >= low).then_some(high - low)
}

/// A region's area, perimeter and number of vertices.
#[allow(clippy::cast_precision_loss)]
fn measure(plan: &Plan) -> (f64, f64, f64) {
    let rings = plan
        .polygons()
        .iter()
        .flat_map(|polygon| std::iter::once(&polygon.outer).chain(&polygon.holes));
    let (perimeter, vertices) = rings.fold((0.0, 0.0), |(length, count), ring| {
        (
            length + ring_perimeter(ring),
            count + ring.points.len() as f64,
        )
    });
    (plan.area(), perimeter, vertices)
}

/// The least width of a convex hull over every direction, found by
/// rotating calipers over its edges.
fn least_width(hull: &[Point2]) -> f64 {
    (0..hull.len())
        .filter_map(|index| {
            let edge = hull[(index + 1) % hull.len()] - hull[index];
            let length = edge.length();
            (length > ROUNDING).then(|| {
                let normal = Vec2::new(-edge.y, edge.x) / length;
                let (low, high) = span(hull, normal);
                high - low
            })
        })
        .fold(f64::INFINITY, f64::min)
}
