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
//! leaves the two faces of different lengths (#521). A wall that is thicker
//! over part of its length, by a pier, a niche or a lining, has several faces
//! on that side, one per stretch (#594), and a space lies beside the side when
//! it does so along at least the overlap of them together. A slab's faces are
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
//! A body is read strictly first: its corners are where the mesh puts them.
//! Where that refuses it, it is read again as a body whose corners were
//! rounded to single precision before they were written (#524), each up to
//! [`coordinate_rounding`] off, a bound taken from the body itself: the two
//! long faces of a turned wall are then parallel, a slab's top level, only
//! within it. The planes standing for the faces may lie off the ones meant
//! by that bound and by the tilt it leaves open over the wall's length, and
//! a corner off the plane it was read on by its distance, so the margin
//! below grows by all of them.
//!
//! Every measurement is bracketed: an inner band, shrunk by the margin,
//! shows a space surely beside a face; an outer band, grown by it, shows it
//! surely not. The margin is the overlay's rounding plus the chord
//! deviations of both bodies, so a tessellation is never decided closer
//! than its deviation. A space between the two brackets is undecided, and
//! so is an element that is neither a straight wall nor a flat slab.

use std::borrow::Cow;

use axiolid_core::{Point2, Tolerance, Vec2};
use axiolid_mesh::{TriMesh, TriangleMeshView};

use axioval_ir::ObjectId;

use crate::derived_relationships::{convex_hull, span};
use crate::geometry::mesh_extent;
use crate::planar::{plan_frame, plan_overlay, ring_area, ring_perimeter};
use crate::walkable::{Plan, band_footprint, intersect, polygon, subtract};
use crate::walking_surface::coordinate_rounding;
use axiolid_overlay::{FillRule, OverlayInput, OverlayOperation, Polygon, Ring};

/// The overlay's rounding and the snapping of its output, in metres: no
/// band edge is trusted closer than this.
const ROUNDING: f64 = 1e-6;

/// Hull edges no longer than this have no direction, in metres.
const ON_SURFACE: f64 = 1e-9;

/// A straight wall: its plan lies between long faces parallel to one
/// another, one on each side or, where its thickness changes along it, one
/// per stretch, and is closed at both ends by whatever cut.
#[derive(Clone, Debug)]
pub(crate) struct Wall {
    /// Unit plan normal through the thickness; the `+` face lies along it.
    normal: Vec2,
    /// Unit plan direction along the wall.
    along: Vec2,
    /// The faces of the `-` and of the `+` side, in order along the wall.
    faces: [Vec<WallFace>; 2],
    /// The edges of its plan's outline that close its two ends.
    cuts: Vec<(Point2, Point2)>,
    bottom: f64,
    top: f64,
    /// What the corners' departure from the faces adds to the margin.
    departure: f64,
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
    /// What the corners' departure from the faces adds to the margin.
    departure: f64,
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
pub(crate) struct Separator {
    shape: Shape,
    /// The plan point the shape is stated about ([`local`]).
    origin: [f64; 2],
}

#[derive(Clone, Debug)]
enum Shape {
    Wall(Wall),
    Slab(Slab),
}

/// Coordinates from which bodies are measured about a plan point of their
/// own: a hundred kilometres out, where a coordinate's last place exceeds
/// 1e-11 m and the overlay fails to link corners a few of them apart, as in
/// [`band_footprint`].
const LOCAL_FROM: f64 = 1.0e5;

/// `mesh` moved by `-origin` in plan: exact for every point within a factor
/// of two of it (Sterbenz), rounded in its last place otherwise.
fn local(mesh: &TriMesh, origin: [f64; 2]) -> Cow<'_, TriMesh> {
    if origin == [0.0, 0.0] {
        return Cow::Borrowed(mesh);
    }
    let mut moved = mesh.clone();
    for point in &mut moved.positions {
        point.x -= origin[0];
        point.y -= origin[1];
    }
    Cow::Owned(moved)
}

impl Separator {
    /// How the evidence writes the `+` face's direction.
    pub(crate) fn normal_text(&self) -> String {
        match &self.shape {
            Shape::Wall(wall) => format!(
                "({:.6},{:.6},0.000000)",
                wall.normal.x + 0.0,
                wall.normal.y + 0.0
            ),
            Shape::Slab(_) => "(0.000000,0.000000,1.000000)".into(),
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

/// The separating element `element` with body `mesh`, read strictly, else as
/// a body of rounded corners (see the module's documentation).
///
/// # Errors
///
/// An element that is neither a flat slab (lower than it is wide, its top
/// and bottom faces covering its footprint, [`slab`]) nor a straight wall
/// (higher than it is wide, its plan between two parallel long faces with a
/// single narrowest direction, [`long_faces`]).
pub(crate) fn separator(element: &ObjectId, mesh: &TriMesh) -> Result<Separator, String> {
    let (min, max) = mesh_extent(mesh)
        .ok_or_else(|| message!("element {element} has an empty mesh", element))?;
    let (bottom, top) = (min[2], max[2]);
    let origin = if min[0].abs().max(min[1].abs()) >= LOCAL_FROM {
        [min[0].floor(), min[1].floor()]
    } else {
        [0.0, 0.0]
    };
    let mesh = local(mesh, origin);
    let read = |rounding: f64| shape(element, &mesh, (bottom, top), rounding);
    // A body refused either way is refused for what the strict reading saw.
    let shape = read(0.0)
        .or_else(|refused| read(coordinate_rounding(mesh.positions.iter())).map_err(|_| refused))?;
    Ok(Separator { shape, origin })
}

/// [`separator`] in the element's own frame, for corners each within
/// `rounding` of where they were meant; zero reads strictly.
fn shape(
    element: &ObjectId,
    mesh: &TriMesh,
    (bottom, top): (f64, f64),
    rounding: f64,
) -> Result<Shape, String> {
    // Two corners of one face fix its plane within twice their rounding
    // over half the wall's length, so its other corners lie within four
    // times it of the plane.
    let close = ROUNDING.max(4.0 * rounding);
    let positions: Vec<_> = (0..mesh.position_count())
        .map(|index| mesh.position(index))
        .collect();
    let plan: Vec<Point2> = positions.iter().map(|p| Point2::new(p.x, p.y)).collect();
    let hull = convex_hull(&plan);
    if hull.len() < 3 {
        return Err(message!("element {element} has no plan area", element));
    }
    let (height, width) = (top - bottom, least_width(&hull));
    if (height - width).abs() <= close {
        return Err(message!(
            "element {element} is neither a flat slab nor a wall: it is as high as it is wide",
            element
        ));
    }
    if height < width {
        return slab(element, mesh, (bottom, top), rounding).map(Shape::Slab);
    }
    let normal = across(&hull, rounding).map_err(|why| {
        message!(
            "element {element} is neither a flat slab nor a wall with one direction across it{why}",
            element,
            why
        )
    })?;
    let along = normal.perp();
    let sides = span(&hull, normal);
    let footprint = band_footprint(element, mesh, bottom, top)?;
    let (faces, cuts) = long_faces(&footprint, (normal, along), sides, close)
        .map(|(faces, cuts)| (faces.map(|face| vec![face]), cuts))
        .or_else(|why| {
            // Refused for what the reading as one strip saw.
            stepped_faces(&footprint, (normal, along), sides, close)
                .map(|faces| (faces, Vec::new()))
                .ok_or(why)
        })
        .map_err(|why| {
            message!(
                "wall {element} is not a straight wall of one thickness: {why}",
                element,
                why
            )
        })?;
    let lines: Vec<f64> = faces.iter().flatten().map(|face| face.at).collect();
    Ok(Shape::Wall(Wall {
        normal,
        along,
        faces,
        cuts,
        bottom,
        top,
        departure: departure(plan.iter().map(|point| point.dot(normal)), &lines, close)
            + 5.0 * rounding,
    }))
}

/// How far any corner on one of the faces at `lines` lies off its plane: the
/// farthest of `positions` along their normal from the nearest of them, of
/// those within `close` of one.
fn departure(positions: impl Iterator<Item = f64>, lines: &[f64], close: f64) -> f64 {
    positions
        .map(|position| {
            lines
                .iter()
                .map(|line| (position - line).abs())
                .fold(f64::INFINITY, f64::min)
        })
        .filter(|off| *off <= close)
        .fold(0.0, f64::max)
}

/// The unit normal across a wall: the direction in which its plan hull is
/// narrowest, by rotating calipers over the hull's edges, or why there is no
/// one such direction.
///
/// Corners up to `rounding` off the wall's faces give the two faces' edges
/// slightly different directions of slightly different widths. So every
/// edge direction as narrow as the narrowest within twice that counts, and
/// they are one direction where none turns the wall's length away by more
/// than eight times it: two edges over at least half the length each turn
/// it by at most four. A plan as deep as it is wide has two directions a
/// quarter turn apart and none across it, and faces running apart further
/// than rounding explains have none either.
///
/// Of one direction's edges the longest is taken. For a rounded body it must
/// run over half the wall's length, so that its two ends, each `rounding`
/// off, leave its direction open by no more than `4 * rounding / length`:
/// over the length, that is the tilt the margin holds. A strict reading
/// allows the rounding of the projections only ([`ON_SURFACE`]).
///
/// The normal points along `x`, or along `y` where it stands square to `x`.
fn across(hull: &[Point2], rounding: f64) -> Result<Vec2, &'static str> {
    let close = rounding.max(ON_SURFACE);
    let mut edges: Vec<(f64, f64, Vec2)> = Vec::new();
    for index in 0..hull.len() {
        let edge = hull[(index + 1) % hull.len()] - hull[index];
        let length = edge.length();
        if length > ON_SURFACE {
            let normal = Vec2::new(-edge.y, edge.x) / length;
            let (low, high) = span(hull, normal);
            edges.push((high - low, length, normal));
        }
    }
    let least = edges
        .iter()
        .map(|edge| edge.0)
        .min_by(f64::total_cmp)
        .ok_or("")?;
    edges.retain(|(width, _, _)| *width - least <= 2.0 * close);
    let &(_, longest, normal) = edges.iter().max_by(|a, b| a.1.total_cmp(&b.1)).ok_or("")?;
    let (start, end) = span(hull, normal.perp());
    let length = end - start;
    if least <= close || (rounding > 0.0 && 2.0 * longest < length) {
        return Err("");
    }
    let turn = edges
        .iter()
        .map(|(_, _, other)| normal.perp_dot(*other).abs())
        .fold(0.0, f64::max);
    if turn * length > 8.0 * close {
        // Up to a quarter turn apart they are other sides of the plan.
        return Err(if turn < 0.1 {
            ": its long sides are not parallel"
        } else {
            ""
        });
    }
    let turned = normal.x < -ON_SURFACE || (normal.x.abs() <= ON_SURFACE && normal.y < 0.0);
    let normal = if turned { -normal } else { normal };
    // Adding zero turns a negative zero positive.
    Ok(Vec2::new(normal.x + 0.0, normal.y + 0.0))
}

/// An end cut may run along the wall at most this many times as far as it
/// runs across it (about 14 degrees off the long faces). A flatter edge, one
/// parallel to the long faces above all, is a stretch of another thickness.
const FLATTEST_CUT: f64 = 4.0;

/// A wall's `-` and `+` face and the edges of its outline that end it.
type LongFaces = ([WallFace; 2], Vec<(Point2, Point2)>);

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
/// outline, are left out, spikes of the outline among them.
fn long_faces(
    footprint: &Plan,
    (normal, along): (Vec2, Vec2),
    (low, high): (f64, f64),
    close: f64,
) -> Result<LongFaces, String> {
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
    let outline = without_spikes(&ring.points, close);
    let corners: Vec<(f64, f64, i8)> = outline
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
            return Err(message!(
                "its plan runs on at another thickness for {run:.6} m along it",
                run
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
    let faces = [(low, minus), (high, plus)].map(|(at, ends)| WallFace { at, ends, drift });
    let lines: Vec<i8> = corners.iter().map(|corner| corner.2).collect();
    Ok((faces, end_cuts(&outline, &lines, close)))
}

/// The faces of the `-` and of the `+` side of a wall whose thickness changes
/// along it (#594), each in order along the wall; `None` where its plan is no
/// such wall.
///
/// The plan is one outline without holes. Each of its edges runs along the
/// wall, on a line parallel to the others, or across it ([`FLATTEST_CUT`]):
/// the edges running one way make one side and those running back the other,
/// each side once and in order, so the wall is solid from side to side
/// everywhere along it. Where the two sides stand over one another they are
/// thicker apart than their lines are uncertain, and each side is at least as
/// long as the wall is thick.
///
/// Slivers of the overlay's rounding, smaller than `close`, are left out as in
/// [`long_faces`].
#[allow(clippy::too_many_lines)] // One walk round the outline, then its checks.
fn stepped_faces(
    footprint: &Plan,
    (normal, along): (Vec2, Vec2),
    (low, high): (f64, f64),
    close: f64,
) -> Option<[Vec<WallFace>; 2]> {
    let [polygon] = footprint.polygons() else {
        return None;
    };
    if polygon
        .holes
        .iter()
        .any(|ring| ring_area(ring).abs() > close * ring_perimeter(ring))
    {
        return None;
    }
    let mut corners: Vec<(f64, f64)> = without_spikes(&polygon.outer.points, close)
        .iter()
        .map(|point| (point.dot(along), point.dot(normal)))
        .collect();
    let count = corners.len();
    let area: f64 = (0..count)
        .map(|index| {
            let (a, b) = (corners[index], corners[(index + 1) % count]);
            a.0 * b.1 - b.0 * a.1
        })
        .sum();
    // The `-` side then runs forward along the wall, the `+` side back.
    if area < 0.0 {
        corners.reverse();
    }
    // Every edge along the wall, with its side and how the edges before and
    // after it, running across, are cut.
    let mut longs: Vec<(usize, WallFace)> = Vec::new();
    let mut before = 1.0_f64;
    // Start behind an edge across, so no face is split at the start.
    let across = |from: (f64, f64), to: (f64, f64)| {
        (to.0 - from.0).abs() <= FLATTEST_CUT * ((to.1 - from.1).abs() + close)
    };
    let start = (0..count).find(|&index| {
        let (from, to) = (corners[index], corners[(index + 1) % count]);
        across(from, to) && (to.1 - from.1).abs() > close
    })?;
    for step in 0..=count {
        let (from, to) = (
            corners[(start + step) % count],
            corners[(start + step + 1) % count],
        );
        let (run, rise) = (to.0 - from.0, (to.1 - from.1).abs());
        if across(from, to) {
            if rise > close {
                let drift = 1.0 + (run.abs() / rise).min(FLATTEST_CUT);
                if let Some((side, face)) = longs.last_mut()
                    && before == 0.0
                {
                    face.drift[usize::from(*side == 0)] = drift;
                }
                before = drift;
            }
            continue;
        }
        if step == count {
            break;
        }
        // Along the wall: on a line parallel to it.
        if rise > close {
            return None;
        }
        let side = usize::from(run < 0.0);
        let ends = [from.0.min(to.0), from.0.max(to.0)];
        let at = f64::midpoint(from.1, to.1);
        match longs.last_mut() {
            // The same face, running on past a corner on it.
            Some((held, face)) if before == 0.0 => {
                if *held != side || (face.at - at).abs() > close {
                    return None;
                }
                face.ends = [face.ends[0].min(ends[0]), face.ends[1].max(ends[1])];
            }
            _ => {
                let mut drift = [1.0; 2];
                drift[side] = before;
                longs.push((side, WallFace { at, ends, drift }));
            }
        }
        before = 0.0;
    }
    // One side, then the other, round the outline once.
    let turns = (0..longs.len())
        .filter(|&index| longs[index].0 != longs[(index + 1) % longs.len()].0)
        .count();
    if turns != 2 {
        return None;
    }
    let mut sides = [0, 1].map(|side| {
        let mut faces: Vec<WallFace> = longs
            .iter()
            .filter(|(held, _)| *held == side)
            .map(|(_, face)| *face)
            .collect();
        faces.sort_by(|a, b| a.ends[0].total_cmp(&b.ends[0]));
        faces
    });
    let ordered = sides.iter().all(|faces| {
        faces
            .windows(2)
            .all(|pair| pair[0].ends[1] <= pair[1].ends[0] + close)
    });
    let long = sides.iter().all(|faces| {
        faces
            .iter()
            .map(|face| face.ends[1] - face.ends[0])
            .sum::<f64>()
            >= high - low
    });
    let solid = sides[0].iter().all(|minus| {
        sides[1].iter().all(|plus| {
            minus.ends[1].min(plus.ends[1]) - minus.ends[0].max(plus.ends[0]) <= close
                || plus.at - minus.at > 4.0 * close
        })
    });
    // The outermost faces lie on the lines the wall's direction was read on.
    for (faces, line) in sides.iter_mut().zip([low, high]) {
        for face in faces {
            if (face.at - line).abs() <= close {
                face.at = line;
            }
        }
    }
    (ordered && long && solid).then_some(sides)
}

/// The straight stretches of `outline` that run off both long faces' lines:
/// `lines` names the line each corner lies on, zero for none, and corners
/// within `close` of the stretch through them, where edges a few nanometres
/// apart cross, are none of its ends.
fn end_cuts(outline: &[Point2], lines: &[i8], close: f64) -> Vec<(Point2, Point2)> {
    let count = outline.len();
    let Some(start) = lines.iter().position(|line| *line != 0) else {
        return Vec::new();
    };
    let mut cuts = Vec::new();
    let mut run: Vec<Point2> = Vec::new();
    for step in 0..count {
        let (from, to) = ((start + step) % count, (start + step + 1) % count);
        if lines[from] == lines[to] && lines[from] != 0 {
            continue;
        }
        let end = outline[to];
        if let Some(first) = run.first().copied()
            && run.last() == Some(&outline[from])
            && lines[from] == 0
            && run
                .iter()
                .all(|point| off_segment(*point, first, end) <= close)
        {
            run.push(end);
            cuts.pop();
        } else {
            run = vec![outline[from], end];
        }
        cuts.push((run[0], end));
    }
    cuts
}

/// A straight wall's two long faces and the cuts that end it, for what is
/// measured between the faces: its thickness.
pub(crate) struct Ends {
    /// The `-` and the `+` face's position along the direction asked.
    faces: [f64; 2],
    cuts: Vec<(Point2, Point2)>,
    origin: [f64; 2],
    /// How far a corner of either may lie off it.
    close: f64,
}

impl Ends {
    /// The ends of the body `mesh` read as a straight wall ([`separator`])
    /// whose thickness runs along `direction`; `None` for any other body or
    /// direction, or a wall whose ends are both square.
    ///
    /// A direction square to the wall's faces within `t` moves a point of a
    /// face by at most `t` times the wall's length along it, which may not
    /// exceed what tells a corner on a face.
    pub(crate) fn of(object: &ObjectId, mesh: &TriMesh, direction: [f64; 3]) -> Option<Self> {
        let Separator {
            shape: Shape::Wall(wall),
            origin,
        } = separator(object, mesh).ok()?
        else {
            return None;
        };
        let across = Vec2::new(direction[0], direction[1]);
        // Several faces on a side leave no one thickness between two.
        let ([minus], [plus]) = (wall.faces[0].as_slice(), wall.faces[1].as_slice()) else {
            return None;
        };
        let (minus, plus) = (*minus, *plus);
        let length = plus.ends[1].max(minus.ends[1]) - plus.ends[0].min(minus.ends[0]);
        let tilt = across.dot(wall.along).abs() + direction[2].abs() * (wall.top - wall.bottom);
        if tilt * length > ROUNDING
            || wall
                .cuts
                .iter()
                .all(|(from, to)| (*to - *from).dot(wall.along).abs() <= ROUNDING)
        {
            return None;
        }
        let sign = across.dot(wall.normal).signum();
        let mut faces = [minus, plus].map(|face| sign * face.at);
        faces.sort_by(f64::total_cmp);
        Some(Self {
            faces,
            cuts: wall.cuts,
            origin,
            close: 4.0 * (ROUNDING + wall.departure),
        })
    }

    /// Whether the position `at`, along the direction asked from the plan
    /// origin, is one long face's (0 the `-` one's, 1 the `+` one's).
    pub(crate) fn on_face(&self, at: f64, direction: [f64; 3]) -> Option<usize> {
        let at = at - self.origin[0] * direction[0] - self.origin[1] * direction[1];
        (0..2).find(|&face| (self.faces[face] - at).abs() <= self.close)
    }

    /// Whether the face through `corners` is one of an end: its shadow lies
    /// on a cut of the plan's outline, so the body lies on one side of it
    /// only and nothing of the wall beyond it.
    pub(crate) fn holds(&self, corners: &[[f64; 3]; 3]) -> bool {
        self.cuts.iter().any(|(from, to)| {
            corners.iter().all(|corner| {
                let point = Point2::new(corner[0] - self.origin[0], corner[1] - self.origin[1]);
                off_segment(point, *from, *to) <= self.close
            })
        })
    }
}

/// The corners of a ring without its spikes: a corner where the outline
/// turns back along itself, one neighbour within `close` of the edge to the
/// other, only bounds a sliver that thin, as the union of faces a few
/// nanometres apart leaves along their common side. A corner the outline
/// runs on through is never left out, however slight its bend, or a curve
/// of many of them would come out straight.
fn without_spikes(ring: &[Point2], close: f64) -> Vec<Point2> {
    let mut kept: Vec<Point2> = ring.to_vec();
    let mut index = 0;
    let mut settled = 0;
    while kept.len() > 3 && settled < kept.len() {
        let count = kept.len();
        let (before, after) = (kept[(index + count - 1) % count], kept[(index + 1) % count]);
        let tip = kept[index];
        if (tip - before).dot(after - tip) < 0.0
            && off_segment(before, tip, after).min(off_segment(after, tip, before)) <= close
        {
            kept.remove(index);
            // Its neighbours may now be a spike's.
            index = (index + count - 1) % count % (count - 1);
            settled = 0;
        } else {
            index = (index + 1) % count;
            settled += 1;
        }
    }
    kept
}

/// The flat slab `mesh` is, between its lowest and highest elevation.
///
/// Each face is the plan of the body's part within [`ROUNDING`] of its
/// plane (within what a rounded body's corners may depart from it): there
/// the surface lies on the plane but for that much, which the margin of
/// every bracket covers.
fn slab(
    element: &ObjectId,
    mesh: &TriMesh,
    (bottom, top): (f64, f64),
    rounding: f64,
) -> Result<Slab, String> {
    let sharp = ROUNDING.max(4.0 * rounding);
    let heights = (0..mesh.position_count()).map(|index| mesh.position(index).z);
    let departure = departure(heights, &[bottom, top], sharp) + rounding;
    let footprint = band_footprint(element, mesh, bottom, top)?;
    if footprint.is_empty() {
        return Err(message!("slab {element} has no footprint", element));
    }
    let (area, perimeter, _) = measure(&footprint);
    let face = |name: &str, (low, high): (f64, f64)| {
        let covered = band_footprint(element, mesh, low, high)?;
        let left = (area - covered.area()).max(0.0);
        if left >= 0.5 * area {
            return Err(message!(
                "element {element} is neither a flat slab nor a wall: it is lower than it is wide, but its {name} face covers {area:.0} % of its footprint",
                element,
                name,
                area = 100.0 * covered.area() / area
            ));
        }
        if left <= sharp * perimeter {
            return Ok(SlabFace {
                covered: footprint.clone(),
                uncovered: Plan::empty(),
                unnamed: left,
            });
        }
        let (uncovered, _) = overlay(&footprint, &covered, OverlayOperation::Difference)?;
        Ok(SlabFace {
            unnamed: (left - uncovered.area()).max(0.0),
            covered,
            uncovered,
        })
    };
    let faces = [
        face("top", (top - sharp, top))?,
        face("bottom", (bottom, bottom + sharp))?,
    ];
    Ok(Slab {
        bottom,
        top,
        footprint,
        faces,
        departure,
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
    let mesh = &*local(mesh, separator.origin);
    match &separator.shape {
        Shape::Wall(wall) => {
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
        Shape::Slab(slab) => {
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
    let margin = ROUNDING + deviation + wall.departure;
    let (min, max) =
        mesh_extent(mesh).ok_or_else(|| message!("space {space} has an empty mesh", space))?;
    let (low, high) = (wall.bottom.max(min[2]), wall.top.min(max[2]));
    let shared = high - low;
    if shared + deviation <= ROUNDING {
        return Ok(());
    }
    // A height that thin may be the rounding of coordinates that meant to
    // touch.
    if shared - deviation <= ROUNDING + 2.0 * coordinate_rounding(mesh.positions.iter()) {
        return Err(message!(
            "whether space {space} shares any height with wall {element} is undecided: they share {shared:.6} m within a deviation of {deviation:.6} m",
            space,
            element,
            shared,
            deviation
        ));
    }
    let region = band_footprint(space, mesh, low, high)?;
    for sign in [1.0, -1.0] {
        // Its faces lie side by side along the wall, so what a space has of
        // each adds up.
        let mut upper = None;
        let mut lower = None;
        for long in &wall.faces[usize::from(sign > 0.0)] {
            let face = long.at;
            let shared = |band: Option<Plan>| -> Result<Option<f64>, String> {
                Ok(band
                    .map(|band| overlay(&region, &band, OverlayOperation::Intersection))
                    .transpose()?
                    .and_then(|(hit, _)| extent_along(&hit, wall.along)))
            };
            let outer = shared(wall_band(
                wall,
                (face - sign * margin, face + sign * (tolerance + margin)),
                long.stretch(margin),
            ))?;
            if let Some(length) = outer {
                upper = Some(upper.unwrap_or(0.0) + length + 2.0 * space_deviation);
            }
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
            if let Some(length) = shared(inner)? {
                lower = Some(lower.unwrap_or(0.0) + (length - 2.0 * space_deviation).max(0.0));
            }
        }
        decide(sign, lower, upper, overlap, found).map_err(|(lower, upper)| {
            message!("whether space {space} lies within {tolerance} m of the {sign} face of wall {element} along at least {overlap} m is undecided: it does along between {lower:.6} and {upper:.6} m", space, tolerance, sign = if sign > 0.0 { '+' } else { '-' }, element, overlap, lower, upper)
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
    let margin = ROUNDING + deviation + slab.departure;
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
        let grown = |plan: &Plan, snapped: f64| {
            let deviation = deviation + snapped;
            let (area, perimeter, vertices) = measure(plan);
            area + deviation * perimeter + std::f64::consts::PI * deviation * deviation * vertices
        };
        let (hit, snapped) = overlay(
            &band_footprint(space, mesh, outer.0, outer.1)?,
            &slab.footprint,
            OverlayOperation::Intersection,
        )?;
        let mut upper = (!hit.is_empty()).then(|| grown(&hit, snapped) + face.unnamed);
        if !face.uncovered.is_empty() {
            let (hit, snapped) = overlay(
                &band_footprint(space, mesh, deep.0, deep.1)?,
                &face.uncovered,
                OverlayOperation::Intersection,
            )?;
            if !hit.is_empty() {
                upper = Some(upper.unwrap_or(face.unnamed) + grown(&hit, snapped));
            }
        }
        let lower = if inner.1 - inner.0 > 0.0 {
            let (hit, snapped) = overlay(
                &band_footprint(space, mesh, inner.0, inner.1)?,
                &face.covered,
                OverlayOperation::Intersection,
            )?;
            (!hit.is_empty()).then(|| {
                let (area, perimeter, _) = measure(&hit);
                area - (deviation + snapped) * perimeter
            })
        } else {
            None
        };
        decide(sign, lower, upper, need, found).map_err(|(lower, upper)| {
            message!("whether space {space} lies within {tolerance} m of the {sign} of slab {element} over at least {need} m² is undecided: it does over between {lower:.6} and {upper:.6} m²", space, tolerance, sign = if sign > 0.0 { "top" } else { "bottom" }, element, need, lower, upper)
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

/// The snapping an overlay is asked again with where it refuses corners
/// nanometres apart, in metres, finest first: each a tenth of [`ROUNDING`]
/// at most, which every band's margin holds.
const SNAPS: [f64; 3] = [1e-9, 1e-8, 1e-7];

/// The intersection or the difference of two regions, and how far their
/// outlines may have been moved for it: zero but where the overlay refuses
/// them as they are.
///
/// The union of faces that nearly coincide, as a body with rounded
/// coordinates has, leaves outlines with corners, spikes and holes
/// nanometres wide, which the overlay may refuse as an operand. It is then
/// asked again over the outlines [`tidied`] of them, as long as that moves
/// none by more than [`ROUNDING`].
fn overlay(a: &Plan, b: &Plan, operation: OverlayOperation) -> Result<(Plan, f64), String> {
    let refused = match operation {
        OverlayOperation::Difference => subtract(a, b),
        _ => intersect(a, b),
    };
    let refused = match refused {
        Ok(plan) => return Ok((plan, 0.0)),
        Err(refused) => refused,
    };
    for snap in SNAPS {
        let ((first, moved), (second, other)) = (tidied(a, snap), tidied(b, snap));
        let moved = moved.max(other) + snap;
        if moved > ROUNDING {
            continue;
        }
        let tolerance = Tolerance::new(snap, snap).map_err(|_| "invalid tolerance".to_owned())?;
        match plan_overlay(&first, &second, operation, FillRule::NonZero, tolerance) {
            Ok(result) => return Ok((Plan::of(&result.polygons), moved)),
            // A coarser snapping hands the overlay the same edges.
            Err(refusal) if refusal.is_budget() => break,
            Err(_) => {}
        }
    }
    Err(refused)
}

/// `plan` without the corners within `snap` of the line between their
/// neighbours, without the spikes and holes that thin, and how far the
/// outline may have moved, slivers that thin aside: `snap` for every corner
/// left out of one ring, since each is judged against the ring as it is by
/// then.
fn tidied(plan: &Plan, snap: f64) -> (OverlayInput, f64) {
    let mut most = 0_usize;
    let mut ring = |ring: &Ring| {
        let mut kept = ring.points.clone();
        let (mut index, mut settled) = (0, 0);
        while kept.len() > 3 && settled < kept.len() {
            let count = kept.len();
            let (before, after) = (kept[(index + count - 1) % count], kept[(index + 1) % count]);
            if off_segment(kept[index], before, after) <= snap || (after - before).length() <= snap
            {
                kept.remove(index);
                index = (index + count - 1) % count % (count - 1);
                settled = 0;
            } else {
                index = (index + 1) % count;
                settled += 1;
            }
        }
        most = most.max(ring.points.len() - kept.len());
        Ring { points: kept }
    };
    let polygons = plan
        .polygons()
        .iter()
        .map(|polygon| Polygon {
            outer: ring(&polygon.outer),
            holes: polygon
                .holes
                .iter()
                .filter(|hole| ring_area(hole).abs() > snap * ring_perimeter(hole))
                .map(&mut ring)
                .collect(),
        })
        .collect();
    #[allow(clippy::cast_precision_loss)]
    let moved = most as f64 * snap;
    (
        OverlayInput {
            frame: plan_frame(),
            polygons,
        },
        moved,
    )
}

/// How far `point` lies from the segment from `start` to `end`.
fn off_segment(point: Point2, start: Point2, end: Point2) -> f64 {
    let along = end - start;
    let length = along.length_squared();
    let at = if length > 0.0 {
        ((point - start).dot(along) / length).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (point - (start + along * at)).length()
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
