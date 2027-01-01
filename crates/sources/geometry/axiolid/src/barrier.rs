//! What one barrier leaves open along its length (#628, #623): its largest
//! openings, the parts to stand on and the gap beneath it.
//!
//! The barrier may be one body or many: only where its material lies is
//! read. Its plan is told apart into straight runs ([`runs`]), and each run is
//! looked at from the side, along the run and up:
//!
//! - **Openings.** A ball passes straight across where its disc is free of all
//!   the run's material seen from the side: that proves a diameter. A ball
//!   that gets through at all, however it winds, has its middle in the upright
//!   plane along the run at some moment, and is then free of the material in
//!   space: the greatest ball with its middle in that plane bounds every one.
//!   Bars in one plane give the same number twice; louvres and bars set off
//!   from one another give bounds.
//! - **Beneath and above.** The surfaces' tops run on beneath the barrier from
//!   where they end, up to `reach` beside it. Upwards an opening ends at the
//!   barrier's top, or, where it falls to less than half its height, at the
//!   height it has to either side.
//! - **Footholds.** The faces looking up, joined over their shared edges, less
//!   where something stands within the room a foot needs.
//! - **Underside.** The lowest material at each place over the surface.
//!
//! All of it is measured along the barrier's own lines, so no answer depends
//! on how the building is turned.

use axiolid_core::Point3;
use axioval_engine::{
    BarrierError, BarrierEvidence, BarrierFindings, BarrierGap, BarrierOpening, BarrierQuestion,
    BarrierRequest, BarrierRun,
};
use axioval_ir::{Evidence, ObjectId};

use crate::geometry::{AxiolidGeometry, Triangle, triangles};
use crate::shell::{Piece, pieces};

mod foothold;
mod free;
mod profile;
mod runs;
mod underside;

use free::{Closed, Largest, Place, Plane, Shape, beyond};
use profile::{Line, Profile, highest, highest_below, lowest, over, places, uncovered};
use runs::{Run, THICK, runs};

/// Openings no ball of this diameter passes are joints between parts, in
/// metres.
const JOINT: f64 = 2.0e-3;

/// Breaks between surfaces up to this long are passed over, in metres.
const SEAM: f64 = 0.1;

/// How finely the surface beside a barrier is looked for, in metres.
const BESIDE: f64 = 0.02;

/// A surface lies at least this far below the barrier's top, in metres.
const BELOW: f64 = 0.1;

/// How far to either side of the plane a ball is followed.
const THROUGH: f64 = THICK + 0.05;

/// How much of what lies past a corner is looked at.
const PAST: f64 = 1.0;

type Corners = [[f64; 3]; 3];

/// The barrier and the surfaces about a corner of it.
struct Scene {
    about: [f64; 2],
    barrier: Vec<Triangle>,
    parts: Vec<Piece>,
    welded: Vec<[u32; 3]>,
    /// The surfaces' faces looking up.
    surfaces: Vec<Triangle>,
    /// How far the barrier, and the surfaces, may lie off.
    off: f64,
    surface_off: f64,
}

/// One run seen from the side.
struct Stretch {
    run: Run,
    /// The barrier's triangles near the run, in its frame, with their number.
    near: Vec<(usize, Corners)>,
    /// What of them lies within [`THROUGH`] of the plane, seen across.
    seen: Vec<Vec<Place>>,
    top: Profile,
    under: Profile,
    floor: Profile,
    /// The part looked at.
    from: f64,
    to: f64,
}

fn unavailable(why: impl Into<String>) -> BarrierError {
    BarrierError::Unavailable(why.into())
}

/// Answers `request` over `geometry`.
pub(crate) fn measure(
    geometry: &AxiolidGeometry,
    request: &BarrierRequest,
) -> Result<BarrierEvidence, BarrierError> {
    let scene = scene(geometry, request)?;
    let found = runs(&scene.barrier);
    if found.runs.is_empty() {
        return Err(unavailable(
            "the barrier runs along no straight line that could be followed",
        ));
    }
    let mut gaps = Vec::new();
    if let Some(point) = found.left.first() {
        gaps.push(BarrierGap {
            why: "a part of the barrier stands apart from its runs and is too short to be one"
                .to_owned(),
            at: scene.world([point[0], point[1], 0.0]),
        });
    }
    let mut openings = Vec::new();
    let mut footholds = Vec::new();
    let mut undersides = Vec::new();
    for run in found.runs {
        let stretch = scene.stretch(run, request, &mut gaps);
        if stretch.floor.is_empty() {
            continue;
        }
        match request.question {
            BarrierQuestion::Openings => openings.push(scene.opening(&stretch, request)),
            BarrierQuestion::Footholds {
                room,
                depth,
                steepest,
            } => {
                footholds.extend(foothold::footholds(
                    &scene,
                    &stretch,
                    request.band,
                    (room, depth, steepest),
                ));
            }
            BarrierQuestion::Underside { supports, bridged } => {
                undersides.extend(underside::underside(
                    &scene,
                    &stretch,
                    request.band,
                    (supports, bridged),
                    &mut gaps,
                ));
            }
        }
    }
    Ok(BarrierEvidence {
        request: request.clone(),
        found: match request.question {
            BarrierQuestion::Openings => BarrierFindings::Openings(openings),
            BarrierQuestion::Footholds { .. } => BarrierFindings::Footholds(footholds),
            BarrierQuestion::Underside { .. } => BarrierFindings::Underside(undersides),
        },
        gaps,
        within: scene.off,
        evidence: Evidence {
            source: request.barrier.source.clone(),
            locator: locator!("axiolid:barrier:{barrier}", barrier = request.barrier),
            exact: scene.off + scene.surface_off <= 0.0,
            witness: None,
            place: None,
        },
    })
}

/// A body: its triangles about a corner, their parts and shared corners, and
/// how far it may lie off them.
struct Body {
    soup: Vec<Triangle>,
    parts: Vec<Piece>,
    welded: Vec<[u32; 3]>,
    off: f64,
    about: [f64; 2],
}

/// The triangles of `object` about `about` and how far its body may lie off
/// them.
fn body(
    geometry: &AxiolidGeometry,
    object: &ObjectId,
    about: Option<[f64; 2]>,
) -> Result<Body, BarrierError> {
    let refused = |why: String| unavailable(message!("{object}: {why}", object, why));
    let mesh = geometry
        .mesh(object)
        .ok_or_else(|| refused(geometry.why_no_mesh(object)))?;
    let off = geometry
        .deviation(object)
        .ok_or_else(|| refused("nothing bounds how far the body lies from its mesh".to_owned()))?;
    let (Some(parts), Some(welded)) = (pieces(mesh), crate::shell::welded_corners(mesh)) else {
        return Err(refused("its mesh is not one of finite points".to_owned()));
    };
    let mut soup = triangles(mesh);
    let about = about.unwrap_or_else(|| {
        soup.first()
            .map_or([0.0; 2], |triangle| [triangle[0].x, triangle[0].y])
    });
    for point in soup.iter_mut().flatten() {
        point.x -= about[0];
        point.y -= about[1];
    }
    Ok(Body {
        soup,
        parts,
        welded,
        off,
        about,
    })
}

/// How far a face's normal rises, for its length one, outward from a closed
/// part and either way from an open one.
fn rise(triangle: &Triangle, outward: Option<f64>) -> f64 {
    let [a, b, c] = triangle;
    let normal = (*b - *a).cross(*c - *a);
    let up = normal.z / normal.length();
    match outward {
        _ if !up.is_finite() => 0.0,
        Some(sign) => up * sign,
        None => up.abs(),
    }
}

/// Which way the triangles of `part` are wound: outward, inward, or neither.
fn outward(soup: &[Triangle], part: &Piece) -> Option<f64> {
    let own: Vec<Triangle> = part.triangles.iter().map(|index| soup[*index]).collect();
    let volume = crate::face_normals::signed_volume(&own);
    (part.closed && volume != 0.0).then(|| volume.signum())
}

fn scene(geometry: &AxiolidGeometry, request: &BarrierRequest) -> Result<Scene, BarrierError> {
    let Body {
        soup: barrier,
        parts,
        welded,
        off,
        about,
    } = body(geometry, &request.barrier, None)?;
    if barrier.is_empty() {
        return Err(unavailable("the barrier has no body"));
    }
    let mut surfaces = Vec::new();
    let mut surface_off = 0.0_f64;
    for object in &request.surfaces {
        let Body {
            soup, parts, off, ..
        } = body(geometry, object, Some(about))?;
        surface_off = surface_off.max(off);
        for part in &parts {
            let outward = outward(&soup, part);
            surfaces.extend(
                part.triangles
                    .iter()
                    .map(|index| soup[*index])
                    .filter(|triangle| rise(triangle, outward) > 0.5),
            );
        }
    }
    Ok(Scene {
        about,
        barrier,
        parts,
        welded,
        surfaces,
        off,
        surface_off,
    })
}

/// The part of a convex polygon where `side` is not negative.
fn clip(polygon: &[[f64; 3]], side: impl Fn([f64; 3]) -> f64) -> Vec<[f64; 3]> {
    let points: Vec<Point3> = polygon.iter().map(|p| Point3::from(*p)).collect();
    crate::vertical_surface::clip(&points, |point| side(point.to_array()))
        .iter()
        .map(Point3::to_array)
        .collect()
}

/// The lines along the edges of `polygons`.
fn edges(polygons: &[Vec<Place>], (from, to): (f64, f64)) -> Vec<Line> {
    polygons
        .iter()
        .flat_map(|polygon| {
            (0..polygon.len()).filter_map(|index| {
                Line::between(polygon[index], polygon[(index + 1) % polygon.len()])
            })
        })
        .filter_map(|line| {
            let (a, b) = (line.a.max(from), line.b.min(to));
            (b - a > profile::ROUNDING).then(|| line.cut(a, b))
        })
        .collect()
}

impl Scene {
    fn world(&self, [x, y, z]: [f64; 3]) -> [f64; 3] {
        [x + self.about[0], y + self.about[1], z]
    }

    fn place(&self, run: &Run, at: [f64; 3]) -> [f64; 3] {
        self.world(run.world(at))
    }

    /// The part of the run looked at, in plan.
    fn run(&self, stretch: &Stretch) -> BarrierRun {
        let run = &stretch.run;
        BarrierRun {
            ends: [stretch.from, stretch.to].map(|s| {
                let [x, y, _] = self.place(run, [s, 0.0, 0.0]);
                [x, y]
            }),
            length: stretch.to - stretch.from,
            within: self.off * run.spread[0].max(run.spread[1]),
        }
    }

    fn stretch(&self, run: Run, request: &BarrierRequest, gaps: &mut Vec<BarrierGap>) -> Stretch {
        let (from, to) = (run.from, run.to);
        let near: Vec<(usize, Corners)> = self
            .barrier
            .iter()
            .enumerate()
            .map(|(index, triangle)| (index, triangle.map(|point| run.local(&point))))
            .filter(|(_, corners)| {
                corners.iter().any(|corner| corner[0] >= from - PAST)
                    && corners.iter().any(|corner| corner[0] <= to + PAST)
                    && corners.iter().any(|corner| corner[1] >= -PAST)
                    && corners.iter().any(|corner| corner[1] <= PAST)
            })
            .collect();
        let seen: Vec<Vec<Place>> = near
            .iter()
            .map(|(_, corners)| {
                clip(&clip(corners, |p| p[1] + THROUGH), |p| THROUGH - p[1])
                    .iter()
                    .map(|p| [p[0], p[2]])
                    .collect::<Vec<_>>()
            })
            .filter(|polygon| polygon.len() >= 2)
            .collect();
        let lines = edges(&seen, (from, to));
        let top = highest(lines.clone());
        let under = lowest(&lines);
        let floor = self.floor(&run, &top, request.reach);
        let mut stretch = Stretch {
            run,
            near,
            seen,
            top,
            under,
            floor,
            from,
            to,
        };
        stretch.trim(request.overhang);
        for (a, b) in uncovered(&stretch.floor, stretch.from, stretch.to) {
            let middle = f64::midpoint(a, b);
            let z = over(&stretch.top, middle).map_or(0.0, |line| line.at(middle));
            gaps.push(BarrierGap {
                why: message!(
                    "no selected surface lies beneath or within {reach} m beside {length:.2} m of the barrier",
                    reach = request.reach,
                    length = b - a
                ),
                at: self.place(&stretch.run, [middle, 0.0, z]),
            });
        }
        stretch
    }

    /// The surface along a run: beneath it, else the nearest beside it.
    fn floor(&self, run: &Run, top: &Profile, reach: f64) -> Profile {
        // Higher than the barrier, it is the next storey's.
        let ceiling = bridged(top, f64::INFINITY);
        let cuts = places(&ceiling);
        let below = |s: f64| ceiling_at(&ceiling, s) - BELOW;
        let faces: Vec<Corners> = self
            .surfaces
            .iter()
            .map(|triangle| triangle.map(|point| run.local(&point)))
            .filter(|corners| {
                corners.iter().any(|corner| corner[0] >= run.from)
                    && corners.iter().any(|corner| corner[0] <= run.to)
                    && corners.iter().any(|corner| corner[1] >= -reach)
                    && corners.iter().any(|corner| corner[1] <= reach)
            })
            .collect();
        let mut found = Profile::new();
        let mut beside = 0.0;
        loop {
            let missing = uncovered(&found, run.from, run.to);
            if missing.is_empty() {
                break;
            }
            let lines = [beside, -beside]
                .into_iter()
                .take(if beside > 0.0 { 2 } else { 1 })
                .flat_map(|y| faces.iter().filter_map(move |face| cut(face, y)))
                .filter_map(|line| {
                    let (a, b) = (line.a.max(run.from), line.b.min(run.to));
                    (b - a > profile::ROUNDING).then(|| line.cut(a, b))
                })
                .collect();
            for line in highest_below(lines, &cuts, below) {
                for (from, to) in &missing {
                    let (a, b) = (line.a.max(*from), line.b.min(*to));
                    if b - a > profile::ROUNDING {
                        found.push(line.cut(a, b));
                    }
                }
            }
            found.sort_by(|p, q| p.a.total_cmp(&q.a));
            if beside >= reach {
                break;
            }
            beside = (beside + BESIDE).min(reach);
        }
        let mut found = bridged(&found, SEAM);
        // The surface may end within reach of the barrier's own end.
        if let Some(first) = found.first().copied()
            && first.a - run.from > profile::ROUNDING
            && first.a - run.from <= reach.max(SEAM)
        {
            found.insert(0, level(run.from, first.a, first.za));
        }
        if let Some(last) = found.last().copied()
            && run.to - last.b > profile::ROUNDING
            && run.to - last.b <= reach.max(SEAM)
        {
            found.push(level(last.b, run.to, last.zb));
        }
        found
    }

    /// The closed parts of the barrier in the frame of `run`.
    fn closed(&self, run: &Run) -> Vec<Closed> {
        self.parts
            .iter()
            .filter(|part| part.closed)
            .map(|part| {
                let triangles: Vec<Corners> = part
                    .triangles
                    .iter()
                    .map(|index| self.barrier[*index].map(|point| run.local(&point)))
                    .collect();
                let bound = |pick: fn(f64, f64) -> f64, start: f64| {
                    [0, 1, 2].map(|axis| {
                        let along = triangles.iter().flatten().map(|corner| corner[axis]);
                        along.fold(start, pick)
                    })
                };
                Closed {
                    low: bound(f64::min, f64::INFINITY),
                    high: bound(f64::max, f64::NEG_INFINITY),
                    triangles,
                }
            })
            .collect()
    }

    /// The largest opening of `stretch` reaching into the band.
    fn opening(&self, stretch: &Stretch, request: &BarrierRequest) -> BarrierOpening {
        let lid = stretch.lid();
        let up = {
            let every = stretch.floor.iter().chain(&lid);
            every.fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), line| {
                (
                    low.min(line.za).min(line.zb),
                    high.max(line.za).max(line.zb),
                )
            })
        };
        let along = (stretch.from, stretch.to);
        // What bounds the plane whatever the barrier: the surface, the top,
        // and the barrier's free ends.
        let mut frame: Vec<Shape> = stretch
            .floor
            .iter()
            .map(|line| beyond(line, false))
            .chain(lid.iter().map(|line| beyond(line, true)))
            .collect();
        for (end, (a, b)) in [(along.0 - PAST, along.0), (along.1, along.1 + PAST)]
            .into_iter()
            .enumerate()
        {
            if !stretch.run.corner[end] {
                frame.push(Shape::Flat(vec![
                    [a, up.0 - 5.0],
                    [b, up.0 - 5.0],
                    [b, up.1 + 5.0],
                    [a, up.1 + 5.0],
                ]));
            }
        }
        let seen = {
            let mut shapes = frame.clone();
            shapes.extend(stretch.seen.iter().cloned().map(Shape::Flat));
            // Past a corner the surface and the top run on, and where no
            // surface was found nothing is proven to pass.
            let ends = [(&stretch.floor, false), (&lid, true)];
            for (profile, up) in ends {
                if let (Some(first), Some(last)) = (profile.first(), profile.last()) {
                    shapes.push(beyond(&level(first.a - PAST, first.a, first.za), up));
                    shapes.push(beyond(&level(last.b, last.b + PAST, last.zb), up));
                }
            }
            for (a, b) in uncovered(&stretch.floor, along.0, along.1) {
                shapes.push(beyond(&level(a, b, up.1), false));
            }
            Plane::new(
                shapes,
                (along, up),
                (&stretch.floor, request.band),
                (&[], 0.0),
            )
        };
        let sure = seen.largest(JOINT / 2.0, f64::INFINITY);
        let closed = self.closed(&stretch.run);
        let mut may: Option<(Plane<'_>, Largest)> = None;
        for across in stretch.planes(&closed) {
            let mut shapes = frame.clone();
            shapes.extend(stretch.near.iter().map(|(_, corners)| {
                Shape::Solid(corners.map(|corner| [corner[0], corner[1] - across, corner[2]]))
            }));
            // Two planes set off from the middles do not meet at the corner.
            let past = 3.0 * across.abs();
            let along = (
                along.0 - if stretch.run.corner[0] { past } else { 0.0 },
                along.1 + if stretch.run.corner[1] { past } else { 0.0 },
            );
            let plane = Plane::new(
                shapes,
                (along, up),
                (&stretch.floor, request.band),
                (&closed, across),
            );
            let largest = plane.largest(
                JOINT / 2.0,
                may.as_ref().map_or(f64::INFINITY, |(_, held)| held.most),
            );
            if may
                .as_ref()
                .is_none_or(|(_, held)| largest.most < held.most)
            {
                may = Some((plane, largest));
            }
            if may
                .as_ref()
                .is_some_and(|(_, held)| held.most <= sure.most + 1.0e-9)
            {
                break;
            }
        }
        self.opened(stretch, (&seen, &sure), may.as_ref())
    }

    /// The bounds the two planes give.
    fn opened(
        &self,
        stretch: &Stretch,
        (seen, sure): (&Plane<'_>, &Largest),
        may: Option<&(Plane<'_>, Largest)>,
    ) -> BarrierOpening {
        let off = self.off + self.surface_off;
        let run = stretch.to - stretch.from;
        let closed = JOINT / 2.0;
        let some = |radius: f64| if radius > closed { 2.0 * radius } else { 0.0 };
        let low = (some(sure.least) - 2.0 * off).max(0.0);
        let high = may.map_or(f64::MAX, |(_, may)| some(may.most.max(sure.least))) + 2.0 * off;
        let clear = |axis: usize| {
            let whole = if axis == 0 { run } else { f64::INFINITY };
            let most = |plane: &Plane<'_>, places: &[Place], sign: f64| {
                widely(places)
                    .into_iter()
                    .map(|at| {
                        // A body off by a little may have its bars there.
                        let tried = if off > 0.0 {
                            &[-1.0, 0.0, 1.0][..]
                        } else {
                            &[0.0][..]
                        };
                        tried
                            .iter()
                            .map(|share| {
                                let mut at = at;
                                at[1 - axis] += share * off;
                                sign * plane.clear(at, axis)
                            })
                            .fold(f64::NEG_INFINITY, f64::max)
                            * sign
                    })
                    .reduce(f64::max)
            };
            let sure = most(seen, &sure.places, -1.0).map(|clear| (clear - 2.0 * off).max(0.0));
            let may = may.map(|(plane, may)| {
                if may.most <= closed {
                    return 0.0;
                }
                most(plane, &may.places, 1.0).map_or(whole, |clear| clear + 2.0 * off)
            });
            let low = sure.unwrap_or(0.0);
            (low, low.max(may.unwrap_or(whole)))
        };
        let (width, mut height) = (clear(0), clear(1));
        if !height.1.is_finite() {
            height.1 = height.0.max(seen.height());
        }
        let at = sure
            .places
            .first()
            .or_else(|| may.and_then(|(_, may)| may.places.first()))
            .copied()
            .unwrap_or_else(|| {
                let s = f64::midpoint(stretch.from, stretch.to);
                [s, over(&stretch.top, s).map_or(0.0, |line| line.at(s))]
            });
        BarrierOpening {
            sphere: (low, high.max(low)),
            width,
            height,
            run: self.run(stretch),
            at: self.place(&stretch.run, [at[0], 0.0, at[1]]),
        }
    }
}

/// `places` without those beside or above another of them: every opening
/// keeps one.
fn widely(places: &[Place]) -> Vec<Place> {
    let mut kept: Vec<Place> = Vec::new();
    for at in places {
        if kept.len() < 256
            && !kept
                .iter()
                .any(|held| (held[0] - at[0]).abs() < 1.0e-3 || (held[1] - at[1]).abs() < 1.0e-3)
        {
            kept.push(*at);
        }
    }
    kept
}

fn level(a: f64, b: f64, z: f64) -> Line {
    Line { a, b, za: z, zb: z }
}

/// Where a face passes the upright plane at `y`, seen across.
fn cut(face: &Corners, y: f64) -> Option<Line> {
    let mut ends: Vec<Place> = Vec::with_capacity(4);
    for index in 0..3 {
        let (p, q) = (face[index], face[(index + 1) % 3]);
        let (from, to) = (p[1] - y, q[1] - y);
        if from == 0.0 {
            ends.push([p[0], p[2]]);
        }
        if (from < 0.0 && to > 0.0) || (from > 0.0 && to < 0.0) {
            let share = from / (from - to);
            ends.push([p[0] + (q[0] - p[0]) * share, p[2] + (q[2] - p[2]) * share]);
        }
    }
    let first = ends.iter().min_by(|p, q| p[0].total_cmp(&q[0]))?;
    let last = ends.iter().max_by(|p, q| p[0].total_cmp(&q[0]))?;
    Line::between(*first, *last)
}

/// How high the barrier is about `s`: where it is lower than to either side,
/// a kerb between two panels, as high as the lower of the two.
fn ceiling_at(top: &Profile, s: f64) -> f64 {
    let (mut before, mut after) = (f64::NEG_INFINITY, f64::NEG_INFINITY);
    for line in top {
        if line.a <= s {
            before = before.max(line.za).max(line.at(s.min(line.b)));
        }
        if line.b >= s {
            after = after.max(line.zb).max(line.at(s.max(line.a)));
        }
    }
    if before.is_finite() && after.is_finite() {
        before.min(after)
    } else {
        before.max(after)
    }
}

/// `profile` carried on straight over breaks no longer than `most`.
fn bridged(profile: &Profile, most: f64) -> Profile {
    let mut found = Profile::with_capacity(profile.len());
    for line in profile {
        if let Some(last) = found.last().copied()
            && line.a - last.b > profile::ROUNDING
            && line.a - last.b <= most
        {
            found.push(Line {
                a: last.b,
                b: line.a,
                za: last.zb,
                zb: line.za,
            });
        }
        found.push(*line);
    }
    found
}

impl Stretch {
    /// The parts of the run between changes of any of its profiles, each with
    /// its middle.
    fn steps(&self) -> Vec<(f64, f64)> {
        places(self.top.iter().chain(&self.under).chain(&self.floor))
            .windows(2)
            .map(|pair| (pair[0], pair[1]))
            .filter(|(a, b)| a + profile::ROUNDING >= self.from && b - profile::ROUNDING <= self.to)
            .collect()
    }

    /// How high the top and the underside are above the surface in the
    /// middle of a step.
    fn heights(&self, (a, b): (f64, f64)) -> Option<(f64, f64)> {
        let s = f64::midpoint(a, b);
        let floor = over(&self.floor, s)?.at(s);
        Some((
            over(&self.top, s)?.at(s) - floor,
            over(&self.under, s)?.at(s) - floor,
        ))
    }

    /// Leaves out what only reaches past the last upright by no more than
    /// `overhang`: nothing of it lies in the lower half of its height.
    fn trim(&mut self, overhang: f64) {
        let steps = self.steps();
        let mut upright = steps.iter().copied().filter(|step| {
            self.heights(*step)
                .is_some_and(|(top, under)| under <= 0.5 * top)
        });
        let Some(first) = upright.next() else {
            return;
        };
        let last = upright.next_back().unwrap_or(first);
        if !self.run.corner[0] && first.0 - self.from <= overhang + profile::ROUNDING {
            self.from = first.0;
        }
        if !self.run.corner[1] && self.to - last.1 <= overhang + profile::ROUNDING {
            self.to = last.1;
        }
        let (from, to) = (self.from, self.to);
        self.floor = self
            .floor
            .iter()
            .filter_map(|line| {
                let (a, b) = (line.a.max(from), line.b.min(to));
                (b - a > profile::ROUNDING).then(|| line.cut(a, b))
            })
            .collect();
    }

    /// How far its material reaches across it, away from its corners.
    fn half(&self) -> f64 {
        let (from, to) = (self.from + THICK / 2.0, self.to - THICK / 2.0);
        let half = self
            .near
            .iter()
            .flat_map(|(_, corners)| clip(&clip(corners, |p| p[0] - from), |p| to - p[0]))
            .map(|corner| corner[1].abs())
            .filter(|across| *across <= THICK)
            .fold(0.0_f64, f64::max);
        // Nothing but its ends: as thick as may be.
        if half > 0.0 { half } else { THICK / 2.0 }
    }

    /// Where openings end upwards: the top, or the height to either side
    /// where the barrier falls to less than half of it.
    fn lid(&self) -> Profile {
        let steps = self.steps();
        let rel: Vec<f64> = steps
            .iter()
            .map(|step| self.heights(*step).map_or(0.0, |(top, _)| top.max(0.0)))
            .collect();
        let mut beside = rel.clone();
        let mut most = 0.0_f64;
        for (held, own) in beside.iter_mut().zip(&rel) {
            most = most.max(*own);
            *held = most;
        }
        most = 0.0;
        for (held, own) in beside.iter_mut().zip(&rel).rev() {
            most = most.max(*own);
            *held = held.min(most);
        }
        let mut found = Profile::new();
        for (((a, b), own), beside) in steps.into_iter().zip(rel).zip(beside) {
            let s = f64::midpoint(a, b);
            let Some(floor) = over(&self.floor, s) else {
                continue;
            };
            let line = match over(&self.top, s) {
                Some(top) if own >= 0.5 * beside => top.cut(a, b),
                _ => {
                    let floor = floor.cut(a, b);
                    Line {
                        za: floor.za + beside,
                        zb: floor.zb + beside,
                        ..floor
                    }
                }
            };
            found.push(line);
        }
        found
    }

    /// Where across the run planes are tried: through the middles most parts
    /// share, and those of the upright edges and the run itself.
    fn planes(&self, closed: &[Closed]) -> Vec<f64> {
        let mut middles: Vec<(f64, usize)> = Vec::new();
        let mut add = |y: f64| {
            if y.abs() > THICK {
                return;
            }
            match middles.iter_mut().find(|held| (held.0 - y).abs() <= 1.0e-4) {
                Some(held) => held.1 += 1,
                None => middles.push((y, 1)),
            }
        };
        for part in closed {
            if part.high[0] >= self.from && part.low[0] <= self.to {
                add(f64::midpoint(part.low[1], part.high[1]));
            }
        }
        let upright: Vec<f64> = self
            .near
            .iter()
            .flat_map(|(_, corners)| (0..3).map(|index| (corners[index], corners[(index + 1) % 3])))
            .filter(|(p, q)| {
                let along = (q[0] - p[0]).hypot(q[1] - p[1]);
                (q[2] - p[2]).abs() > along.max(0.05)
                    && p[1].abs() <= THICK
                    && self.from + THICK.min(0.1) <= p[0]
                    && p[0] <= self.to - THICK.min(0.1)
            })
            .map(|(p, _)| p[1])
            .collect();
        if !upright.is_empty() {
            let (low, high) = upright
                .iter()
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), y| {
                    (low.min(*y), high.max(*y))
                });
            add(f64::midpoint(low, high));
        }
        middles.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
        middles.truncate(4);
        if !middles.iter().any(|(y, _)| y.abs() <= 1.0e-4) {
            middles.push((0.0, 0));
        }
        middles.into_iter().map(|(y, _)| y).collect()
    }
}
