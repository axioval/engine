//! A shortest walk taken apart into its legs
//! ([`MetricRoutingService::route_legs`](axioval_engine::MetricRoutingService::route_legs),
//! #634).
//!
//! The walk is the one [`climb`](super::climb) finds: level walks and climbs,
//! hop by hop. A level walk is cut where it passes a portal's mid-line, where
//! it leaves the footprint of one surface for another's and, where asked,
//! where it has turned. Nothing is sampled.
//!
//! **One way.** At any point of a level walk, the line across it from
//! boundary to boundary divides the level's free region or does not. It
//! divides it only where both its ends lie on one ring of the boundary;
//! which side a point lies on is then read from the part of the ring between
//! them. Whether the walk's start still gets to a target without crossing
//! that line follows from the parts of all the levels and the connectors
//! joining them. The line changes what it divides only where it sweeps past
//! a corner, a target or a landing, so one line is tried between every two
//! of those, from the end of the walk backwards; the first that cuts the
//! start off from every target ends the part leading one way. A climb does
//! where the start gets nowhere without its connector.

use std::sync::Arc;

use axiolid_core::{Point2, Vec2};
use axiolid_overlay::{Polygon, Ring};
use axioval_engine::{
    LegEntrance, LengthInterval, MetricPoint, RouteLeg, RouteLegs, RouteLegsRequest,
};
use axioval_ir::ObjectId;

use super::climb::{Across, Found, Link, Node};
use super::{LENGTH_ROUNDING, Level, Prepared, Routing, Walks, holder, plan};
use crate::connector::Passable;
use crate::narrow_way::shape::{Point, Shape};
use crate::planar::ring_area;
use crate::walkable::{
    Clearance, ON_SURFACE, Plan, PortalFrame, contains, crosses_mid_line, line_intervals, mid_line,
    point_segment_distance,
};

/// How far the length of the walk found may exceed the least there can be
/// for its legs to be those of a shortest one, in metres.
const SETTLED: f64 = 0.01;

/// Shorter pieces are none, in metres.
const NOTHING: f64 = 1.0e-7;

/// How much of a plan's detail may be left out to divide it, as for narrow
/// ways.
const HAIRS: [f64; 2] = [1.0e-5, 1.0e-4];

/// How many times as long as the way is wide a line square to the walk may be
/// and still run across the way, not along another the walk comes out on: a
/// walk may lead through a way at up to 60 degrees to it.
const ACROSS: f64 = 2.0;

/// The clear width at the narrowest place passed, none where there is none,
/// or why it is not known.
type Width = Result<Option<(f64, f64)>, String>;

/// A straight piece of a level walk over one surface, or in a wall between
/// two.
struct Piece {
    from: Point2,
    to: Point2,
    floor: Option<usize>,
    /// The portal whose mid-line the piece starts on.
    by: Option<usize>,
}

impl Piece {
    fn length(&self) -> f64 {
        (self.to - self.from).length()
    }

    fn direction(&self) -> Vec2 {
        (self.to - self.from) / self.length()
    }
}

/// A leg being walked.
struct Open {
    object: ObjectId,
    climbs: bool,
    entrance: Option<LegEntrance>,
    length: LengthInterval,
    /// The walk's length before it and after it.
    walked: [f64; 2],
    plan_length: f64,
    width: Width,
    turn: f64,
    heading: Vec2,
    last: Vec2,
    start: [f64; 3],
    end: [f64; 3],
}

/// The legs told so far.
struct Telling {
    legs: Vec<Open>,
    walked: f64,
}

/// The angle between two directions.
fn between(a: Vec2, b: Vec2) -> f64 {
    a.perp_dot(b).abs().atan2(a.dot(b))
}

fn measured(length: f64) -> Result<LengthInterval, String> {
    LengthInterval::try_new(
        length * (1.0 - LENGTH_ROUNDING),
        length * (1.0 + LENGTH_ROUNDING) + f64::EPSILON,
    )
    .map_err(|error| error.to_string())
}

fn narrower(a: Option<(f64, f64)>, b: Option<(f64, f64)>) -> Option<(f64, f64)> {
    match (a, b) {
        (Some(a), Some(b)) => Some((a.0.min(b.0), a.1.min(b.1))),
        (a, b) => a.or(b),
    }
}

impl Telling {
    fn open(&mut self, leg: Open) {
        self.walked = leg.walked[1];
        self.legs.push(leg);
    }

    /// The turn into `direction` from where the walk went last.
    fn turn(&self, direction: Vec2) -> f64 {
        self.legs
            .last()
            .map_or(0.0, |leg| between(leg.last, direction))
    }

    fn climb(&mut self, link: &Link, end: usize) {
        let (from, to) = (link.landings[1 - end], link.landings[end]);
        let plan_length = (to - from).length();
        let direction = (to - from) / plan_length;
        let z = |end: usize| link.climb.ends[end].z;
        self.open(Open {
            object: link.climb.id.clone(),
            climbs: true,
            entrance: None,
            length: link.length,
            walked: [self.walked, self.walked + link.length.upper_metres()],
            plan_length,
            width: Ok(Some(link.climb.width)),
            turn: self.turn(direction),
            heading: direction,
            last: direction,
            start: [from.x, from.y, z(1 - end)],
            end: [to.x, to.y, z(end)],
        });
    }

    /// Adds a level walk's pieces, each with how narrow the way is on it.
    fn level(
        &mut self,
        prepared: &Prepared,
        pieces: Vec<(Piece, Width)>,
        entrance: impl Fn(usize, Point2) -> LegEntrance,
        turn: Option<f64>,
    ) -> Result<(), String> {
        let mut fresh = true;
        let mut by: Option<LegEntrance> = None;
        // Pieces past a portal whose surface is not reached yet.
        let mut held: Vec<Piece> = Vec::new();
        for (piece, width) in pieces {
            if let Some(portal) = piece.by {
                by = Some(entrance(portal, piece.from));
                fresh = true;
            }
            if piece.length() < NOTHING {
                continue;
            }
            let Some(floor) = piece.floor.map(|floor| &prepared.floors[floor]) else {
                match self.legs.last_mut().filter(|_| !fresh) {
                    Some(leg) => leg.goes(&piece, &mut self.walked)?,
                    None => held.push(piece),
                }
                continue;
            };
            let direction = piece.direction();
            let goes_on = !fresh
                && self.legs.last().is_some_and(|leg| {
                    leg.object == floor.id
                        && turn.is_none_or(|turn| between(leg.heading, direction) < turn - 1.0e-9)
                });
            if !goes_on {
                let first = held.first().unwrap_or(&piece);
                let start = [first.from.x, first.from.y, floor.z0];
                let leg = Open {
                    object: floor.id.clone(),
                    climbs: false,
                    entrance: by.take(),
                    length: measured(0.0)?,
                    walked: [self.walked; 2],
                    plan_length: 0.0,
                    width: Ok(None),
                    turn: self.turn(direction),
                    heading: direction,
                    last: direction,
                    start,
                    end: start,
                };
                self.open(leg);
                fresh = false;
            }
            let leg = self.legs.last_mut().ok_or("a walk has no leg")?;
            for earlier in held.drain(..) {
                leg.goes(&earlier, &mut self.walked)?;
            }
            leg.goes(&piece, &mut self.walked)?;
            leg.width = match (std::mem::replace(&mut leg.width, Ok(None)), width) {
                (Ok(a), Ok(b)) => Ok(narrower(a, b)),
                (Err(why), _) | (_, Err(why)) => Err(why),
            };
        }
        // The end of a walk inside a wall belongs to what it left.
        for piece in held {
            match self.legs.last_mut() {
                Some(leg) => leg.goes(&piece, &mut self.walked)?,
                None => return Err(message!("the walk leads over no surface")),
            }
        }
        Ok(())
    }
}

impl Open {
    fn goes(&mut self, piece: &Piece, walked: &mut f64) -> Result<(), String> {
        self.plan_length += piece.length();
        self.length = measured(self.plan_length)?;
        *walked += piece.length();
        self.walked[1] = *walked;
        self.last = piece.direction();
        self.end = [piece.to.x, piece.to.y, self.end[2]];
        Ok(())
    }
}

/// Which part of a level's free region, cut by one line at most, a point
/// lies in: its polygon and the side of the line.
type Part = (usize, usize, bool);

/// The line across a level walk: the stage and polygon it divides, and the
/// outline of what lies on one side of it.
struct Line {
    stage: usize,
    polygon: usize,
    side: Vec<Point2>,
}

/// Whether a walk's start gets to a target some other way.
struct Ways<'a> {
    across: &'a Across,
    origin: (usize, Point2),
    targets: &'a [MetricPoint],
    /// Whether only the connectors surely climbed are.
    sure: bool,
}

/// How far `at` is from what of the edge lies on the side `towards` points to.
fn beside(at: Point2, towards: Vec2, (a, b): (Point2, Point2)) -> Option<f64> {
    let (from, to) = ((a - at).dot(towards), (b - at).dot(towards));
    if from < 0.0 && to < 0.0 {
        return None;
    }
    let on = a + (b - a) * (from / (from - to));
    let edge = match (from < 0.0, to < 0.0) {
        (true, _) => (on, b),
        (_, true) => (a, on),
        _ => (a, b),
    };
    Some(point_segment_distance(at, edge))
}

/// Whether `point` lies in the area `outline` encloses.
fn encloses(outline: &[Point2], point: Point2) -> bool {
    let count = outline.len();
    (0..count)
        .filter(|&at| {
            let (a, b) = (outline[at], outline[(at + 1) % count]);
            (a.y > point.y) != (b.y > point.y)
                && point.x < (b.x - a.x) * (point.y - a.y) / (b.y - a.y) + a.x
        })
        .count()
        % 2
        == 1
}

impl Ways<'_> {
    fn region(&self, stage: usize) -> &Plan {
        &self.across.tour.stages[stage].domain
    }

    /// The polygon of a stage's free region holding a point, the nearest one
    /// for a point on its edge.
    fn polygon(&self, stage: usize, point: Point2) -> Option<usize> {
        let polygons = self.region(stage).polygons();
        if polygons.len() == 1 {
            return Some(0);
        }
        polygons
            .iter()
            .position(|polygon| contains(&Plan::piece(polygon.clone()), point))
    }

    fn part(&self, line: Option<&Line>, stage: usize, point: Point2) -> Option<Part> {
        let polygon = self.polygon(stage, point)?;
        let side = line
            .filter(|line| line.stage == stage && line.polygon == polygon)
            .is_some_and(|line| encloses(&line.side, point));
        Some((stage, polygon, side))
    }

    /// Whether the start gets to a target without crossing `line` or
    /// climbing `without`.
    fn leads_on(&self, line: Option<&Line>, without: Option<usize>) -> bool {
        self.reached(line, without, 1) == 1
    }

    /// How many targets, `most` at most, the start gets to without crossing
    /// `line` or climbing `without`. A point in no part of its level leaves
    /// it open and counts as `most`.
    fn reached(&self, line: Option<&Line>, without: Option<usize>, most: usize) -> usize {
        let tour = &self.across.tour;
        let Some(start) = self.part(line, self.origin.0, self.origin.1) else {
            return most;
        };
        let mut climbs = Vec::new();
        for (index, link) in tour.links.iter().enumerate() {
            if Some(index) == without || self.sure && link.passable != Passable::Proven {
                continue;
            }
            let part = |end: usize| self.part(line, tour.at[index][end], link.landings[end]);
            match (part(0), part(1)) {
                (Some(low), Some(high)) => climbs.push((low, high)),
                _ if self.sure => {}
                _ => return most,
            }
        }
        let mut ends = Vec::new();
        for (stage, placed) in self.across.placed.on.iter().enumerate() {
            for &target in placed {
                match self.part(line, stage, plan(&self.targets[target])) {
                    Some(part) => ends.push(part),
                    None => return most,
                }
            }
        }
        let mut seen = vec![start];
        let (mut next, mut found) = (0, 0);
        while let Some(&part) = seen.get(next) {
            found += ends.iter().filter(|&&end| end == part).count();
            if found >= most {
                return most;
            }
            next += 1;
            for &(low, high) in &climbs {
                for (from, to) in [(low, high), (high, low)] {
                    if from == part && !seen.contains(&to) {
                        seen.push(to);
                    }
                }
            }
        }
        found
    }

    /// The line across the walk at `at`, square to `along`, where it divides
    /// the free region.
    fn line(&self, stage: usize, at: Point2, along: Vec2) -> Option<Line> {
        let number = self.polygon(stage, at)?;
        let polygon = &self.region(stage).polygons()[number];
        let rings: Vec<&Ring> = std::iter::once(&polygon.outer)
            .chain(&polygon.holes)
            .collect();
        let across = Vec2::new(-along.y, along.x);
        // Where the line meets each ring: how far off, the ring, the edge.
        let mut met: Vec<(f64, usize, usize)> = Vec::new();
        for (index, ring) in rings.iter().enumerate() {
            let count = ring.points.len();
            for edge in 0..count {
                let (a, b) = (ring.points[edge], ring.points[(edge + 1) % count]);
                let (from, to) = ((a - at).dot(along), (b - at).dot(along));
                if (from > 0.0) != (to > 0.0) {
                    let share = from / (from - to);
                    met.push(((a + (b - a) * share - at).dot(across), index, edge));
                }
            }
        }
        let piece = Plan::piece(polygon.clone());
        let end = |sign: f64| {
            let mut ahead: Vec<(f64, usize, usize)> = met
                .iter()
                .map(|&(off, ring, edge)| (off * sign, ring, edge))
                .filter(|(off, _, _)| *off >= -NOTHING)
                .collect();
            ahead.sort_by(|a, b| a.0.total_cmp(&b.0));
            // A walk along a wall starts on it: the wall ends the line on its
            // own side only.
            ahead
                .iter()
                .enumerate()
                .find(|(index, (off, _, _))| {
                    let past = ahead.get(index + 1).map_or(off + 1.0, |next| next.0);
                    let middle = at + across * (sign * f64::midpoint(*off, past));
                    past - off > NOTHING && !contains(&piece, middle)
                })
                .map(|(_, found)| *found)
        };
        let ((up, ring, first), (down, other, second)) = (end(1.0)?, end(-1.0)?);
        if ring != other || first == second {
            return None;
        }
        let reach = |sign: f64| {
            rings
                .iter()
                .flat_map(|ring| {
                    let count = ring.points.len();
                    (0..count).map(move |edge| (ring.points[edge], ring.points[(edge + 1) % count]))
                })
                .filter_map(|(a, b)| beside(at, across * sign, (a, b)))
                .fold(f64::INFINITY, f64::min)
        };
        if up + down > ACROSS * (reach(1.0) + reach(-1.0)) + NOTHING {
            return None;
        }
        let points = &rings[ring].points;
        let count = points.len();
        let part = |from: usize, start: Point2, to: usize, end: Point2| {
            let mut outline = vec![start];
            let mut corner = (from + 1) % count;
            loop {
                outline.push(points[corner]);
                if corner == to {
                    break;
                }
                corner = (corner + 1) % count;
            }
            outline.push(end);
            outline
        };
        let (top, bottom) = (at + across * up, at - across * down);
        let one = part(first, top, second, bottom);
        // The line across a bay of a hole cuts off the bay, not the hole with
        // it: the smaller of the two outlines.
        let side = if ring == 0 {
            one
        } else {
            let other = part(second, bottom, first, top);
            let area = |points: &[Point2]| {
                ring_area(&Ring {
                    points: points.to_vec(),
                })
                .abs()
            };
            if area(&one) <= area(&other) {
                one
            } else {
                other
            }
        };
        Some(Line {
            stage,
            polygon: number,
            side,
        })
    }

    /// How far the walk leads one way: up to the last line across it, or the
    /// last climb, that every way to a target passes. `hops` are the walk's
    /// level walks, with their stage, and climbs in order.
    fn one_way(&self, hops: &[Hop]) -> f64 {
        let mut after: f64 = hops.iter().map(Hop::length).sum();
        // With one way out, no line has to be found.
        if self.reached(None, None, 2) < 2 {
            return after;
        }
        for hop in hops.iter().rev() {
            match hop {
                Hop::Climb(link, length) => {
                    if !self.leads_on(None, Some(*link)) {
                        return after;
                    }
                    after -= length;
                }
                Hop::Walk(stage, path) => {
                    let region = self.region(*stage);
                    let tour = &self.across.tour;
                    let landings = tour.links.iter().enumerate().flat_map(|(index, link)| {
                        (0..2)
                            .filter(move |&end| tour.at[index][end] == *stage)
                            .map(|end| link.landings[end])
                    });
                    let mut turning: Vec<Point2> = region
                        .polygons()
                        .iter()
                        .flat_map(|polygon| std::iter::once(&polygon.outer).chain(&polygon.holes))
                        .flat_map(|ring| ring.points.iter().copied())
                        .chain(landings)
                        .collect();
                    turning.extend(
                        self.across.placed.on[*stage]
                            .iter()
                            .map(|&target| plan(&self.targets[target])),
                    );
                    for pair in path.windows(2).rev() {
                        let length = (pair[1] - pair[0]).length();
                        after -= length;
                        if length < NOTHING {
                            continue;
                        }
                        let along = (pair[1] - pair[0]) / length;
                        let mut stops: Vec<f64> = turning
                            .iter()
                            .map(|&point| (point - pair[0]).dot(along))
                            .filter(|&off| off > 0.0 && off < length)
                            .chain([0.0, length])
                            .collect();
                        stops.sort_by(f64::total_cmp);
                        for stop in stops.windows(2).rev() {
                            if stop[1] - stop[0] < NOTHING {
                                continue;
                            }
                            let at = pair[0] + along * f64::midpoint(stop[0], stop[1]);
                            if let Some(line) = self.line(*stage, at, along)
                                && !self.leads_on(Some(&line), None)
                            {
                                return after + stop[1];
                            }
                        }
                    }
                }
            }
        }
        0.0
    }
}

/// One hop of the walk, in walking direction.
enum Hop {
    /// A connector and the length its climb counts.
    Climb(usize, f64),
    /// A stage and the walk on it.
    Walk(usize, Vec<Point2>),
}

impl Hop {
    fn length(&self) -> f64 {
        match self {
            Self::Climb(_, length) => *length,
            Self::Walk(_, path) => super::length(path),
        }
    }
}

/// Whether a point lies in a portal's own depth.
fn inside(frame: &PortalFrame, point: Point2) -> bool {
    let off = point - frame.centre;
    let (along, across) = (off.dot(frame.along), off.dot(frame.normal));
    along >= frame.u0 - NOTHING
        && along <= frame.u1 + NOTHING
        && across.abs() <= frame.half + NOTHING
}

/// How narrow the way is on each piece of a walk through `domain`.
fn widths(domain: &Plan, pieces: &[Piece], frames: &[&PortalFrame]) -> Vec<Width> {
    let point = |p: Point2| -> Point { [p.x, p.y] };
    let found = || -> Result<Vec<(usize, f64, f64, f64)>, String> {
        // The walk stays in one part of the plan; an end or a corner of it may
        // lie a rounding off.
        let holds = |polygon: &Polygon| {
            let part = Plan::piece(polygon.clone());
            pieces
                .iter()
                .filter(|piece| contains(&part, piece.from + (piece.to - piece.from) * 0.5))
                .count()
        };
        let Some(polygon) = domain
            .polygons()
            .iter()
            .map(|polygon| (holds(polygon), polygon))
            .filter(|(count, _)| *count > 0)
            .max_by_key(|(count, _)| *count)
            .map(|(_, polygon)| polygon)
        else {
            return Err(message!("the walk leaves the free floor it was found on"));
        };
        let ring = |ring: &Ring, anticlockwise: bool| -> Vec<Point> {
            let mut points: Vec<Point> = ring.points.iter().map(|&p| point(p)).collect();
            if (ring_area(ring) > 0.0) != anticlockwise {
                points.reverse();
            }
            points
        };
        let mut rings = vec![ring(&polygon.outer, true)];
        rings.extend(polygon.holes.iter().map(|hole| ring(hole, false)));
        let shape = Shape::new(&rings).ok_or_else(|| message!("the free floor has no area"))?;
        let mut walk: Vec<Point> = pieces.iter().map(|piece| point(piece.from)).collect();
        walk.extend(pieces.last().map(|piece| point(piece.to)));
        let (passed, off) = match shape.passed(&walk) {
            Ok(passed) => (passed, 0.0),
            Err(why) => HAIRS
                .iter()
                .find_map(|&hair| Some((shape.simplified(hair)?.passed(&walk).ok()?, 2.0 * hair)))
                .ok_or(why)?,
        };
        Ok(passed
            .into_iter()
            .map(|(piece, share, width)| (piece, share, width, off))
            .collect())
    };
    let found = match found() {
        Ok(found) => found,
        Err(why) => return pieces.iter().map(|_| Err(why.clone())).collect(),
    };
    let mut widths = vec![None; pieces.len()];
    for (index, share, width, off) in found {
        let piece = &pieces[index];
        let at = piece.from + (piece.to - piece.from) * share;
        // How wide a portal is, is told of the entrance.
        if piece.floor.is_none() || frames.iter().any(|frame| inside(frame, at)) {
            continue;
        }
        widths[index] = narrower(widths[index], Some(((width - off).max(0.0), width + off)));
    }
    widths.into_iter().map(Ok).collect()
}

impl Routing {
    /// The portals a walk on `level` may pass: those it leads through from
    /// one surface to another or out, and those standing within one, as a
    /// smoke door in a corridor modelled as a single space.
    fn doors(prepared: &Prepared, level: &Level, step: f64) -> Vec<usize> {
        let within = |index: usize| {
            let (frame, sides, _) = &prepared.portals[index];
            sides.iter().all(Option::is_none)
                && level.floors.iter().any(|&floor| {
                    let floor = &prepared.floors[floor];
                    (frame.z0 - floor.z0).abs() <= step + ON_SURFACE
                        && contains(&floor.footprint, frame.centre)
                })
        };
        let mut doors: Vec<usize> = level.crossings.iter().chain(&level.ends).copied().collect();
        doors.extend((0..prepared.portals.len()).filter(|&index| within(index)));
        doors
    }

    /// A level walk cut where it passes a portal and where it steps from one
    /// surface onto another.
    fn pieces(prepared: &Prepared, level: &Level, doors: &[usize], path: &[Point2]) -> Vec<Piece> {
        let mut pieces: Vec<Piece> = Vec::new();
        let mut on: Option<usize> = None;
        let mut passed: Option<(usize, f64)> = None;
        let mut walked = 0.0;
        for pair in path.windows(2) {
            let along = pair[1] - pair[0];
            let length = along.length();
            if length <= 0.0 {
                continue;
            }
            let mut portals: Vec<(f64, usize)> = doors
                .iter()
                .filter_map(|&index| {
                    let frame = &prepared.portals[index].0;
                    let square = along.dot(frame.normal);
                    (crosses_mid_line(frame, pair[0], pair[1]) && square.abs() > ON_SURFACE).then(
                        || {
                            let share = (frame.centre - pair[0]).dot(frame.normal) / square;
                            (share.clamp(0.0, 1.0), index)
                        },
                    )
                })
                .collect();
            portals.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
            let mut stops: Vec<f64> = level
                .floors
                .iter()
                .flat_map(|&floor| {
                    line_intervals(&prepared.floors[floor].footprint, pair[0], along, 0.0, 1.0)
                })
                .flat_map(|(from, to)| [from, to])
                .chain(portals.iter().map(|portal| portal.0))
                .chain([0.0, 1.0])
                .collect();
            stops.sort_by(f64::total_cmp);
            stops.dedup_by(|a, b| (*a - *b).abs() * length < NOTHING / 10.0);
            let mut portals = portals.into_iter().peekable();
            for stop in stops.windows(2) {
                let mut by = None;
                while let Some((share, portal)) =
                    portals.next_if(|(share, _)| (*share - stop[0]) * length < NOTHING / 10.0)
                {
                    // A walk bending on the mid-line crosses it once.
                    let here = share.mul_add(length, walked);
                    if passed.is_none_or(|(last, at)| last != portal || here - at > NOTHING) {
                        by = Some(portal);
                    }
                    passed = Some((portal, here));
                }
                let (from, to) = (pair[0] + along * stop[0], pair[0] + along * stop[1]);
                let middle = pair[0] + along * f64::midpoint(stop[0], stop[1]);
                let floor = on
                    .filter(|&floor| contains(&prepared.floors[floor].footprint, middle))
                    .or_else(|| {
                        let found = holder(prepared, level, middle)?;
                        prepared
                            .floors
                            .iter()
                            .position(|floor| floor.id == found.id)
                    });
                on = floor.or(on);
                pieces.push(Piece {
                    from,
                    to,
                    floor,
                    by,
                });
            }
            walked += length;
        }
        pieces
    }

    /// The entrance through a portal at `at` on its mid-line.
    fn entrance(prepared: &Prepared, domain: &Plan, portal: usize, at: Point2) -> LegEntrance {
        let (frame, _, clearance) = &prepared.portals[portal];
        let along = (at - frame.centre).dot(frame.along);
        let free = mid_line(frame, &[domain])
            .into_iter()
            .find(|(from, to, _, _)| along >= from - NOTHING && along <= to + NOTHING)
            .map_or(0.0, |(from, to, _, _)| {
                (to.min(frame.u1) - from.max(frame.u0)).max(0.0)
            });
        LegEntrance {
            object: frame.id.clone(),
            width: match clearance {
                Clearance::Void => (free, free),
                Clearance::Stated(stated) => (free.min(*stated), free.min(*stated)),
                // A leaf and a lining nobody measured take from the opening.
                Clearance::Unstated => (0.0, free),
            },
        }
    }

    #[allow(clippy::too_many_lines)] // One pass over the hops.
    pub(super) fn legs(
        self: &Arc<Self>,
        request: &RouteLegsRequest,
        walks: &Walks,
    ) -> Result<RouteLegs, String> {
        let source = request.origin.subject().source.clone();
        let across = match self.found_across(
            &request.origin,
            &request.targets,
            request.profile,
            &[],
            &request.connectors,
            &[],
            walks,
        )? {
            Found::Reached(across) => across,
            Found::Unreachable(reason) => {
                let completeness = self.completeness(&locator!(
                    "axiolid:metric-route:legs:unreachable:{reason}",
                    reason
                ))?;
                return Ok(RouteLegs {
                    request: request.clone(),
                    target: None,
                    legs: Vec::new(),
                    evidence: completeness.evidence().clone(),
                });
            }
        };
        let (lower, upper) = across.bounds;
        if upper - lower > SETTLED {
            return Err(message!(
                "the walk found is {upper:.2} m long and one of {lower:.2} m is not ruled out, so its legs may not be those of the shortest",
                upper,
                lower
            ));
        }
        let prepared = &self.prepared();
        let mut hops = Vec::new();
        let mut telling = Telling {
            legs: Vec::new(),
            walked: 0.0,
        };
        for &(edge, from, to) in &across.hops {
            let edge = &across.edges[edge];
            let Some(stage) = edge.stage else {
                let Node::Landing(link, end) = across.nodes[to].0 else {
                    return Err(message!("a climb ends off a landing"));
                };
                let climbed = &across.tour.links[link];
                hops.push(Hop::Climb(link, climbed.length.upper_metres()));
                telling.climb(climbed, end);
                continue;
            };
            let mut path = edge
                .path
                .clone()
                .ok_or_else(|| message!("a level walk has no path"))?;
            if edge.a != from {
                path.reverse();
            }
            let domain = &across.tour.stages[stage].domain;
            let level = &across.tour.stages[stage].level;
            let doors = Self::doors(prepared, level, request.profile.maximum_step_metres());
            let pieces = Self::pieces(prepared, level, &doors, &path);
            let frames: Vec<&PortalFrame> = doors
                .iter()
                .map(|&index| &prepared.portals[index].0)
                .collect();
            let widths = widths(domain, &pieces, &frames);
            telling.level(
                prepared,
                pieces.into_iter().zip(widths).collect(),
                |portal, at| Self::entrance(prepared, domain, portal, at),
                request.turn,
            )?;
            hops.push(Hop::Walk(stage, path));
        }
        if telling.legs.is_empty() {
            return Err(message!("the walk starts where it ends"));
        }
        let origin = across.nodes[0];
        let ways = |sure: bool| Ways {
            across: &across,
            origin: (origin.1, origin.2),
            targets: &request.targets,
            sure,
        };
        let most = ways(true).one_way(&hops);
        // A connector or a surface that is not measured may be another way.
        let least = if across.closed && across.tour.undecided.is_empty() {
            ways(false).one_way(&hops)
        } else {
            0.0
        };
        let legs = told(telling.legs, (least.min(most), most))?;
        let evidence = self.exact(
            source,
            locator!(
                "axiolid:metric-route:legs:{text}:legs={count}:one-way={least:.6}..{most:.6}:\
                 lower={lower:.6}:upper={upper:.6}",
                text = across.text,
                count = legs.len(),
                least = least.min(most),
                most,
                lower,
                upper
            ),
        );
        Ok(RouteLegs {
            request: request.clone(),
            target: Some(across.target),
            legs,
            evidence,
        })
    }
}

/// The legs as told, the walk leading one way for `one_way` metres.
fn told(legs: Vec<Open>, one_way: (f64, f64)) -> Result<Vec<RouteLeg>, String> {
    let mut before: Option<f64> = None;
    legs.into_iter()
        .map(|leg| {
            let [from, to] = leg.walked;
            let part = |until: f64| -> Result<LengthInterval, String> {
                if until >= to - NOTHING {
                    Ok(leg.length)
                } else {
                    measured((until - from).max(0.0))
                }
            };
            let (least, most) = (part(one_way.0)?, part(one_way.1)?);
            let step = before.map_or(0.0, |before| leg.start[2] - before);
            before = Some(leg.end[2]);
            Ok(RouteLeg {
                one_way: LengthInterval::try_new(
                    least.lower_metres(),
                    most.upper_metres().min(leg.length.upper_metres()),
                )
                .map_err(|error| error.to_string())?,
                object: leg.object,
                climbs: leg.climbs,
                entrance: leg.entrance,
                length: leg.length,
                width: leg.width,
                step,
                rise: leg.end[2] - leg.start[2],
                plan_length: leg.plan_length,
                turn: leg.turn,
                start: leg.start,
                end: leg.end,
            })
        })
        .collect()
}
