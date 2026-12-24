//! The greatest and the least sum of a value along one route through a
//! network ([`FlowGraph::routes`]).
//!
//! A route runs from one element to an end and passes no element twice; its
//! sum is over the elements strictly between the two. Which routes exist
//! follows `axioval:derived.flow`: a connection in the direction asked for
//! is surely passable, one whose direction is undecided (its ports state
//! none, or flow runs in a cycle there) only possibly, and a connection
//! leading to no known element, reached by a possible route, refuses.
//!
//! **Bounds.** Every surely passable route is a route, and every route is a
//! possible one. So the greatest sum lies between the greatest of the lower
//! bounds over the sure routes and the greatest of the upper bounds over the
//! possible ones, and the least likewise; each sum rounds towards the side
//! its bound may err to. An element whose value is unknown makes a possible
//! route unbounded, never a guess.
//!
//! **Search.** The greatest sum over routes passing nothing twice is NP-hard
//! where the network has loops, so the search is split where a route has no
//! choice. A route passes the strongly connected parts of the network in one
//! order and never returns to one, so the best sum is carried from part to
//! part; within a part, a route passes its biconnected blocks along the one
//! chain between its two ends, each through the cut elements it shares. Only
//! within a block that holds a loop is every route tried, at most
//! [`ROUTE_BOUND`] steps per bound; past that the search refuses. Where no
//! element of the block lowers the cost, the cheapest walk repeats nothing
//! and is found directly, whatever the block's size.

use std::cell::RefCell;
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap, HashMap};

use axioval_ir::wording::Listed as _;
use axioval_ir::{Evidence, ObjectId};

use super::{FLOW_RELATIONSHIP, Flow, FlowGraph, components};
use crate::expression::{Interval, add_bounds};
use crate::relationships::TraversalDirection;

/// How many connections one bound of [`FlowGraph::routes`] may try within
/// loops before it refuses.
pub const ROUTE_BOUND: usize = 200_000;

/// What [`FlowGraph::routes`] is asked.
#[derive(Clone, Copy, Debug)]
pub struct RouteQuery<'a> {
    /// The element the routes start at; never an end itself.
    pub from: &'a ObjectId,
    /// With the flow, against it, or along any connection.
    pub direction: TraversalDirection,
    /// Whether the greatest sum is asked for, or the least.
    pub greatest: bool,
    /// The elements surely ends.
    pub ends: &'a BTreeSet<ObjectId>,
    /// The elements that may be ends.
    pub possible_ends: &'a BTreeSet<ObjectId>,
}

/// The greatest or least sum along one route to one end.
#[derive(Clone, Debug, PartialEq)]
pub struct EndRoute {
    /// The end.
    pub end: ObjectId,
    /// Whether it surely is an end and surely is reached.
    pub certain: bool,
    /// The least the sum may be, if the end is one and reached; negative
    /// infinity where nothing bounds it.
    pub lower: f64,
    /// The greatest the sum may be, alike; infinity where nothing bounds it.
    pub upper: f64,
    /// The elements between, in the order passed, of a route attaining the
    /// bound a surely passable route gives (or of a possible route, where
    /// none is sure).
    pub via: Vec<ObjectId>,
    /// The connections that route passes, and their ports.
    pub evidence: Vec<Evidence>,
    /// Why it is only possibly reached; `None` where it surely is.
    pub doubt: Option<String>,
    /// The elements of unknown value that leave a bound infinite.
    pub unknown: Vec<ObjectId>,
}

/// The ends reached, sorted by identity.
#[derive(Clone, Debug, PartialEq)]
pub struct Routes {
    /// Every end a route may reach.
    pub ends: Vec<EndRoute>,
    /// Whether every connection on a way to an end is surely passable, so
    /// the intervals hold only what the values themselves leave open.
    pub decided: bool,
    /// The network's completeness proof and, where no end is reached, the
    /// open ends met.
    pub evidence: Vec<Evidence>,
}

/// Why the routes cannot be measured.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RouteRefusal {
    /// Where a connection leads is unknown, for this reason.
    Undecided(String),
    /// The loops hold more routes than the search tries, for this reason.
    TooMany(String),
}

/// The connections of a network as positions in a sorted list of elements,
/// each with whether it is surely passable, by direction.
#[derive(Debug)]
pub(super) struct RouteIndex {
    nodes: Vec<ObjectId>,
    forward: Arcs,
    backward: Arcs,
    either: Arcs,
}

type Arcs = Vec<Vec<(usize, bool)>>;

impl RouteIndex {
    pub(super) fn of(graph: &FlowGraph) -> Self {
        let nodes: Vec<ObjectId> = graph.edges.keys().cloned().collect();
        let place = |id: &ObjectId| nodes.binary_search(id).ok();
        let decided: Vec<Vec<usize>> = nodes
            .iter()
            .map(|node| {
                graph.edges[node]
                    .iter()
                    .filter(|edge| edge.flow == Flow::Out)
                    .filter_map(|edge| place(&edge.other))
                    .collect()
            })
            .collect();
        // The cycle of flow each element lies on, by its number.
        let mut cycle = vec![None; nodes.len()];
        for (number, members) in components(&decided).into_iter().enumerate() {
            if members.len() > 1 {
                for member in members {
                    cycle[member] = Some(number);
                }
            }
        }
        let arcs = |passable: &dyn Fn(&Flow, bool) -> Option<bool>| -> Arcs {
            nodes
                .iter()
                .enumerate()
                .map(|(here, node)| {
                    let mut out: BTreeMap<usize, bool> = BTreeMap::new();
                    for edge in &graph.edges[node] {
                        let Some(there) = place(&edge.other).filter(|there| *there != here) else {
                            continue;
                        };
                        let turning = cycle[here].is_some() && cycle[here] == cycle[there];
                        if let Some(sure) = passable(&edge.flow, turning) {
                            *out.entry(there).or_default() |= sure;
                        }
                    }
                    out.into_iter().collect()
                })
                .collect()
        };
        // Within a cycle of flow no direction is taken for sure.
        let along = |with: &Flow, flow: &Flow, turning: bool| match flow {
            _ if turning => Some(false),
            Flow::Undecided(_) => Some(false),
            flow => (flow == with).then_some(true),
        };
        Self {
            forward: arcs(&|flow, turning| along(&Flow::Out, flow, turning)),
            backward: arcs(&|flow, turning| along(&Flow::In, flow, turning)),
            either: arcs(&|_, _| Some(true)),
            nodes,
        }
    }
}

/// One way to an element: the cost of the elements between it and the
/// start, and the last of them in the trail.
type Way = (f64, Option<usize>);

/// `a + b` rounded up or down to a bound of the exact sum; one infinite
/// operand decides it.
fn add(a: f64, b: f64, up: bool) -> f64 {
    let sum = add_bounds(a, b);
    match (up, a.is_finite() && b.is_finite()) {
        (true, true) => sum.upper.max(f64::MIN),
        (false, true) => sum.lower.min(f64::MAX),
        (_, false) => a + b,
    }
}

/// The search for the cheapest route from `start` to each wanted element,
/// over `out`, the elements a route passes costing what `cost` says.
struct Search<'a> {
    out: Vec<Vec<usize>>,
    start: usize,
    wanted: &'a [bool],
    cost: &'a dyn Fn(usize) -> f64,
    /// Whether a sum rounds up: a bound a sure route attains.
    up: bool,
    steps: usize,
    /// The elements passed, each after the one before it.
    trail: Vec<(usize, Option<usize>)>,
    /// An element of the block whose routes were too many.
    exhausted: Option<Vec<usize>>,
}

/// The nodes `start` reaches over `out`.
fn reached(out: &[Vec<usize>], starts: impl IntoIterator<Item = usize>) -> Vec<bool> {
    let mut seen = vec![false; out.len()];
    let mut stack: Vec<usize> = starts.into_iter().collect();
    for start in &stack {
        seen[*start] = true;
    }
    while let Some(node) = stack.pop() {
        for next in &out[node] {
            if !seen[*next] {
                seen[*next] = true;
                stack.push(*next);
            }
        }
    }
    seen
}

impl<'a> Search<'a> {
    /// Restricts `out` to the elements on a walk from `start` to a wanted
    /// one, never back into `start`.
    fn new(
        out: &[Vec<usize>],
        start: usize,
        wanted: &'a [bool],
        cost: &'a dyn Fn(usize) -> f64,
        up: bool,
    ) -> Self {
        let count = out.len();
        let ahead = reached(out, [start]);
        let mut back = vec![Vec::new(); count];
        for (node, next) in out.iter().enumerate().filter(|(node, _)| ahead[*node]) {
            for next in next.iter().filter(|next| **next != start) {
                back[*next].push(node);
            }
        }
        let ends = (0..count).filter(|node| wanted[*node] && ahead[*node] && *node != start);
        let leads = reached(&back, ends);
        let out = out
            .iter()
            .enumerate()
            .map(|(node, next)| {
                if !(ahead[node] && leads[node]) {
                    return Vec::new();
                }
                next.iter()
                    .copied()
                    .filter(|next| *next != start && leads[*next])
                    .collect()
            })
            .collect();
        Self {
            out,
            start,
            wanted,
            cost,
            up,
            steps: 0,
            trail: Vec::new(),
            exhausted: None,
        }
    }

    /// What leaving `node` adds: nothing at the start.
    fn leaving(&self, node: usize) -> f64 {
        if node == self.start {
            0.0
        } else {
            (self.cost)(node)
        }
    }

    /// The way to what lies beyond `node`, reached by `way`.
    fn beyond(&mut self, node: usize, (cost, before): Way) -> Way {
        if node == self.start {
            return (cost, before);
        }
        self.trail.push((node, before));
        (
            add(cost, self.leaving(node), self.up),
            Some(self.trail.len() - 1),
        )
    }

    fn passed(&self, way: Way) -> Vec<usize> {
        let mut passed = Vec::new();
        let mut at = way.1;
        while let Some(step) = at {
            passed.push(self.trail[step].0);
            at = self.trail[step].1;
        }
        passed.reverse();
        passed
    }

    /// The cheapest way to each wanted element; `None` where the loops hold
    /// too many.
    fn run(&mut self) -> Option<Vec<Option<Way>>> {
        let mut best: Vec<Option<Way>> = vec![None; self.out.len()];
        // Ways into a part from the parts before it.
        let mut entry: Vec<Option<Way>> = vec![None; self.out.len()];
        entry[self.start] = Some((0.0, None));
        // Tarjan's algorithm lists a part after every part it leads to.
        let mut parts = components(&self.out);
        parts.reverse();
        let mut part = vec![0; self.out.len()];
        for (number, members) in parts.iter().enumerate() {
            for member in members {
                part[*member] = number;
            }
        }
        for (number, mut members) in parts.into_iter().enumerate() {
            members.sort_unstable();
            let leaving: Vec<usize> = members
                .iter()
                .copied()
                .filter(|node| {
                    self.wanted[*node] || self.out[*node].iter().any(|next| part[*next] != number)
                })
                .collect();
            for &from in &members {
                let Some(way) = entry[from] else { continue };
                improve(&mut best[from], way);
                if members.len() > 1 {
                    self.within(from, way, number, &part, &leaving, &mut best)?;
                }
            }
            for &node in &members {
                let Some(way) = best[node] else { continue };
                let next: Vec<usize> = self.out[node]
                    .iter()
                    .copied()
                    .filter(|next| part[*next] != number)
                    .collect();
                if next.is_empty() {
                    continue;
                }
                let way = self.beyond(node, way);
                for next in next {
                    improve(&mut entry[next], way);
                }
            }
        }
        Some(best)
    }

    /// Improves `best` by the ways entering part `number` at `from`: block
    /// by block along the chains of cut elements from it.
    fn within(
        &mut self,
        from: usize,
        entered: Way,
        number: usize,
        part: &[usize],
        leaving: &[usize],
        best: &mut [Option<Way>],
    ) -> Option<()> {
        let mut linked: HashMap<usize, BTreeSet<usize>> = HashMap::new();
        let mut pending = vec![from];
        let mut seen = BTreeSet::from([from]);
        while let Some(node) = pending.pop() {
            for &next in self.out[node].iter().filter(|next| part[**next] == number) {
                linked.entry(node).or_default().insert(next);
                linked.entry(next).or_default().insert(node);
                if seen.insert(next) {
                    pending.push(next);
                }
            }
        }
        let blocks = blocks(from, &linked);
        // A block matters where a way leaves the part at or beyond it.
        let mut needed: BTreeSet<usize> = leaving.iter().copied().collect();
        let matters: Vec<bool> = blocks
            .iter()
            .map(|(top, others)| {
                let matters = others.iter().any(|node| needed.contains(node));
                if matters {
                    needed.insert(*top);
                }
                matters
            })
            .collect();
        let mut ways: HashMap<usize, Way> = HashMap::from([(from, entered)]);
        for ((top, others), _) in blocks
            .iter()
            .zip(matters)
            .rev()
            .filter(|(_, matters)| *matters)
        {
            let Some(way) = ways.get(top).copied() else {
                continue;
            };
            for (node, way) in self.block(*top, others, way, &needed)? {
                ways.insert(node, way);
            }
        }
        for node in leaving {
            if let Some(way) = ways.get(node) {
                improve(&mut best[*node], *way);
            }
        }
        Some(())
    }

    /// The cheapest way from `top`, itself reached by `way`, to each needed
    /// element of its block.
    fn block(
        &mut self,
        top: usize,
        others: &[usize],
        way: Way,
        needed: &BTreeSet<usize>,
    ) -> Option<Vec<(usize, Way)>> {
        if let [only] = others {
            return Some(if self.out[top].contains(only) {
                vec![(*only, self.beyond(top, way))]
            } else {
                Vec::new()
            });
        }
        let members: BTreeSet<usize> = others.iter().copied().chain([top]).collect();
        if others.iter().all(|node| self.leaving(*node) >= 0.0) && self.leaving(top) >= 0.0 {
            return Some(self.cheapest(top, way, &members));
        }
        let mut found: BTreeMap<usize, (f64, Vec<usize>)> = BTreeMap::new();
        let mut on_route = BTreeSet::from([top]);
        let mut route: Vec<(usize, usize, f64)> =
            vec![(top, 0, add(way.0, self.leaving(top), self.up))];
        while let Some((node, tried, beyond)) = route.last_mut() {
            let (node, beyond) = (*node, *beyond);
            let Some(&next) = self.out[node].get(*tried) else {
                route.pop();
                on_route.remove(&node);
                continue;
            };
            *tried += 1;
            self.steps += 1;
            if self.steps > ROUTE_BOUND {
                self.exhausted = Some(members.into_iter().collect());
                return None;
            }
            if !members.contains(&next) || !on_route.insert(next) {
                continue;
            }
            if needed.contains(&next) && found.get(&next).is_none_or(|(cost, _)| beyond < *cost) {
                let passed = route.iter().map(|(node, ..)| *node).collect();
                found.insert(next, (beyond, passed));
            }
            route.push((next, 0, add(beyond, self.leaving(next), self.up)));
        }
        Some(
            found
                .into_iter()
                .map(|(node, (cost, passed))| {
                    let mut last = way.1;
                    for passed in passed.into_iter().filter(|passed| *passed != self.start) {
                        self.trail.push((passed, last));
                        last = Some(self.trail.len() - 1);
                    }
                    (node, (cost, last))
                })
                .collect(),
        )
    }

    /// The cheapest ways from `top` within a block none of whose elements
    /// costs less than nothing: Dijkstra's, whose walks repeat nothing.
    fn cheapest(&mut self, top: usize, way: Way, members: &BTreeSet<usize>) -> Vec<(usize, Way)> {
        /// A cost, ordered: never not a number.
        #[derive(PartialEq)]
        struct Cost(f64);
        impl Eq for Cost {}
        impl PartialOrd for Cost {
            fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
                Some(self.cmp(other))
            }
        }
        impl Ord for Cost {
            fn cmp(&self, other: &Self) -> std::cmp::Ordering {
                self.0.total_cmp(&other.0)
            }
        }
        let mut ways: BTreeMap<usize, Way> = BTreeMap::from([(top, way)]);
        let mut settled = BTreeSet::new();
        let mut open = BinaryHeap::from([Reverse((Cost(way.0), top))]);
        while let Some(Reverse((_, node))) = open.pop() {
            if !settled.insert(node) {
                continue;
            }
            let beyond = self.beyond(node, ways[&node]);
            for &next in &self.out[node] {
                if !members.contains(&next) || settled.contains(&next) {
                    continue;
                }
                if ways.get(&next).is_none_or(|known| beyond.0 < known.0) {
                    ways.insert(next, beyond);
                    open.push(Reverse((Cost(beyond.0), next)));
                }
            }
        }
        ways.remove(&top);
        ways.into_iter().collect()
    }
}

fn improve(best: &mut Option<Way>, way: Way) {
    if best.is_none_or(|known| way.0 < known.0) {
        *best = Some(way);
    }
}

/// The biconnected blocks of the undirected graph `linked`, each as the
/// element it hangs from, seen from `root`, and its others: a block after
/// every block hanging from it (Hopcroft and Tarjan's, iteratively).
fn blocks(root: usize, linked: &HashMap<usize, BTreeSet<usize>>) -> Vec<(usize, Vec<usize>)> {
    let next = |node: usize| -> Vec<usize> {
        linked
            .get(&node)
            .map(|next| next.iter().copied().collect())
            .unwrap_or_default()
    };
    let mut found = Vec::new();
    let mut depth: HashMap<usize, usize> = HashMap::from([(root, 0)]);
    let mut low: HashMap<usize, usize> = HashMap::from([(root, 0)]);
    let mut stack: Vec<usize> = Vec::new();
    let mut work = vec![(root, next(root), 0usize)];
    while let Some((node, links, at)) = work.last_mut() {
        let node = *node;
        if let Some(&other) = links.get(*at) {
            *at += 1;
            if let Some(&seen) = depth.get(&other) {
                let least = low[&node].min(seen);
                low.insert(node, least);
            } else {
                let level = depth.len();
                depth.insert(other, level);
                low.insert(other, level);
                stack.push(other);
                work.push((other, next(other), 0));
            }
            continue;
        }
        work.pop();
        let Some(&(parent, ..)) = work.last() else {
            break;
        };
        let reach = low[&node];
        if reach >= depth[&parent] {
            let mut others = Vec::new();
            while let Some(member) = stack.pop() {
                others.push(member);
                if member == node {
                    break;
                }
            }
            others.sort_unstable();
            found.push((parent, others));
        }
        let least = low[&parent].min(reach);
        low.insert(parent, least);
    }
    found
}

/// The cheapest way to each wanted element, as the elements passed.
type Found = BTreeMap<usize, (f64, Vec<usize>)>;

impl FlowGraph {
    /// The greatest or least sum, along one route from an element to each
    /// of the ends it may reach, of what `value` says each element strictly
    /// between them adds: an interval sure to hold it, or `None` where it
    /// is unknown. A route passes no element twice, and may pass another
    /// end.
    ///
    /// # Errors
    ///
    /// A connection to an unknown end a route may meet, or loops holding
    /// more routes than [`ROUTE_BOUND`] tries.
    #[allow(clippy::too_many_lines)] // The search's set-up, read in order.
    pub fn routes(
        &self,
        query: &RouteQuery<'_>,
        value: &mut dyn FnMut(&ObjectId) -> Option<Interval>,
    ) -> Result<Routes, RouteRefusal> {
        let index = self.routes.get_or_init(|| RouteIndex::of(self));
        let nodes = &index.nodes;
        let mut routes = Routes {
            ends: Vec::new(),
            decided: true,
            evidence: self.evidence.clone(),
        };
        if let Some(why) = self.broken.get(query.from) {
            return Err(RouteRefusal::Undecided(why.clone()));
        }
        let Ok(first) = nodes.binary_search(query.from) else {
            self.cite_open([query.from], &mut routes.evidence);
            return Ok(routes);
        };
        let every = match query.direction {
            TraversalDirection::Forward => &index.forward,
            TraversalDirection::Backward => &index.backward,
            TraversalDirection::Either => &index.either,
        };
        // Only what a possible route meets, numbered in order of identity.
        let mut met = BTreeSet::from([first]);
        let mut pending = vec![first];
        while let Some(node) = pending.pop() {
            for (next, _) in &every[node] {
                if met.insert(*next) {
                    pending.push(*next);
                }
            }
        }
        if let Some(why) = met.iter().find_map(|node| self.broken.get(&nodes[*node])) {
            return Err(RouteRefusal::Undecided(why.clone()));
        }
        let number: HashMap<usize, usize> = met
            .iter()
            .enumerate()
            .map(|(number, node)| (*node, number))
            .collect();
        let arcs: Arcs = met
            .iter()
            .map(|node| {
                every[*node]
                    .iter()
                    .map(|(next, sure)| (number[next], *sure))
                    .collect()
            })
            .collect();
        let nodes: Vec<&ObjectId> = met.iter().map(|node| &nodes[*node]).collect();
        let start = number[&first];
        let wanted: Vec<bool> = nodes
            .iter()
            .enumerate()
            .map(|(place, node)| {
                place != start
                    && (query.ends.contains(*node) || query.possible_ends.contains(*node))
            })
            .collect();
        if !wanted.contains(&true) {
            self.cite_open(nodes.iter().copied(), &mut routes.evidence);
            return Ok(routes);
        }
        let over = |all: bool| -> Vec<Vec<usize>> {
            arcs.iter()
                .map(|out| {
                    out.iter()
                        .filter(|(_, sure)| all || *sure)
                        .map(|(next, _)| *next)
                        .collect()
                })
                .collect()
        };
        let (sure, possible) = (over(false), over(true));
        let read: RefCell<HashMap<usize, Option<Interval>>> = RefCell::default();
        let value = RefCell::new(value);
        let of = |node: usize| -> Option<Interval> {
            *read
                .borrow_mut()
                .entry(node)
                .or_insert_with(|| (value.borrow_mut())(nodes[node]))
        };
        let search = |out: &[Vec<usize>], up: bool, cost: &dyn Fn(usize) -> f64| {
            let mut search = Search::new(out, start, &wanted, cost, up);
            match search.run() {
                Some(best) => Ok(best
                    .into_iter()
                    .enumerate()
                    .filter(|(node, _)| wanted[*node])
                    .filter_map(|(node, way)| Some((node, way?)))
                    .map(|(node, way)| (node, (way.0, search.passed(way))))
                    .collect::<Found>()),
                None => Err(RouteRefusal::TooMany(too_many(
                    search.exhausted.iter().flatten().map(|node| nodes[*node]),
                ))),
            }
        };
        // The cost of an element, least first: its value, or for the
        // greatest its value reversed; one of unknown value may cost
        // anything (`outer`), or is no way to prove a bound.
        let highest = |node| of(node).map_or(f64::INFINITY, |value| value.upper);
        let lowest = |node| of(node).map_or(f64::NEG_INFINITY, |value| value.lower);
        let (proven, outer, opposite) = if query.greatest {
            (
                search(&sure, true, &|node| -lowest(node))?,
                search(&possible, false, &|node| -highest(node))?,
                // The least any possible route sums to.
                Box::new(|| search(&possible, false, &lowest)) as Box<dyn Fn() -> _>,
            )
        } else {
            (
                search(&sure, true, &highest)?,
                search(&possible, false, &lowest)?,
                Box::new(|| search(&possible, false, &|node| -highest(node))) as Box<dyn Fn() -> _>,
            )
        };
        let sign = if query.greatest { -1.0 } else { 1.0 };
        let mut other: Option<Found> = None;
        for (&node, (bound, passed)) in &outer {
            let known = proven.get(&node);
            let far = sign * bound + 0.0;
            let near = if let Some((cost, _)) = known {
                sign * cost + 0.0
            } else {
                if other.is_none() {
                    other = Some(opposite()?);
                }
                let cost = other.as_ref().and_then(|other| other.get(&node));
                -sign * cost.map_or(f64::NEG_INFINITY, |(cost, _)| *cost) + 0.0
            };
            let (lower, upper) = if query.greatest {
                (near, far)
            } else {
                (far, near)
            };
            let via = known.map_or(passed, |(_, passed)| passed);
            let whole = |via: &[usize]| -> Vec<usize> {
                [start]
                    .into_iter()
                    .chain(via.iter().copied())
                    .chain([node])
                    .collect()
            };
            let end = nodes[node].clone();
            let mut unknown: Vec<ObjectId> = passed
                .iter()
                .chain(via)
                .filter(|node| of(**node).is_none())
                .map(|node| nodes[*node].clone())
                .collect();
            unknown.sort();
            unknown.dedup();
            routes.ends.push(EndRoute {
                certain: known.is_some() && query.ends.contains(&end),
                lower,
                upper,
                evidence: self.connections(&whole(via), &nodes),
                via: via.iter().map(|node| nodes[*node].clone()).collect(),
                doubt: known
                    .is_none()
                    .then(|| self.doubt(&whole(passed), &nodes, &arcs)),
                unknown,
                end,
            });
        }
        // Whether what is only possible lies on a way to an end.
        let ways = Search::new(&possible, start, &wanted, &|_| 0.0, false).out;
        routes.decided = ways.iter().enumerate().all(|(node, next)| {
            next.iter()
                .all(|next| arcs[node].binary_search(&(*next, true)).is_ok())
        });
        Ok(routes)
    }

    /// Cites the ports connected to nothing of `met`.
    fn cite_open<'n>(
        &self,
        met: impl IntoIterator<Item = &'n ObjectId>,
        evidence: &mut Vec<Evidence>,
    ) {
        for node in met {
            for (port, cited) in self.open.get(node).into_iter().flatten() {
                evidence.push(Evidence::exact(
                    port.source.clone(),
                    format!("{FLOW_RELATIONSHIP}:open-end:{port}"),
                ));
                evidence.extend(cited.iter().cloned());
            }
        }
    }

    /// The evidence of the connections `route` passes, each once.
    fn connections(&self, route: &[usize], nodes: &[&ObjectId]) -> Vec<Evidence> {
        let mut cited = BTreeSet::new();
        let mut evidence = Vec::new();
        for pair in route.windows(2) {
            let edges = &self.edges[nodes[pair[0]]];
            for item in edges
                .iter()
                .filter(|edge| edge.other == *nodes[pair[1]])
                .flat_map(|edge| &edge.evidence)
            {
                if cited.insert((item.source.clone(), item.locator.clone())) {
                    evidence.push(item.clone());
                }
            }
        }
        evidence
    }

    /// Why `route` is no sure one: its first connection of undecided
    /// direction.
    fn doubt(&self, route: &[usize], nodes: &[&ObjectId], arcs: &Arcs) -> String {
        for pair in route.windows(2) {
            if arcs[pair[0]].contains(&(pair[1], true)) {
                continue;
            }
            let (current, other) = (nodes[pair[0]], nodes[pair[1]]);
            let why = self.edges[current]
                .iter()
                .filter(|edge| edge.other == *other)
                .find_map(|edge| match &edge.flow {
                    Flow::Undecided(why) => Some(why),
                    _ => None,
                });
            if let Some(why) = why {
                return message!(
                    "the flow direction between {current} and {other} is undecided: {why}",
                    current,
                    other,
                    why
                );
            }
            if let Some(why) = self.cyclic.get(current) {
                return message!(
                    "the flow direction at {current} is undecided: {why}",
                    current,
                    why
                );
            }
        }
        String::new()
    }
}

/// Names the loop whose routes are too many, by at most three elements.
fn too_many<'n>(members: impl Iterator<Item = &'n ObjectId>) -> String {
    let members: Vec<String> = members.map(ToString::to_string).collect();
    message!(
        "the loops through {members} hold more routes than the {steps} steps of the search try",
        members = members
            .iter()
            .take(3)
            .cloned()
            .collect::<Vec<_>>()
            .listed(", "),
        steps = ROUTE_BOUND
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use axioval_ir::{DistributionNetwork, FlowDirection, NetworkPort, PortConnection, SourceId};

    fn source() -> SourceId {
        SourceId::new("t", "m").unwrap()
    }

    fn id(node: usize) -> ObjectId {
        ObjectId::new(source(), format!("n{node:04}")).unwrap()
    }

    const OUT: Option<FlowDirection> = Some(FlowDirection::Source);
    const IN: Option<FlowDirection> = Some(FlowDirection::Sink);

    /// The graph of `links`, each between two elements by a port of its own
    /// on either, stating the directions given.
    fn graph(links: &[(usize, usize, Option<FlowDirection>, Option<FlowDirection>)]) -> FlowGraph {
        let port =
            |link: usize, side: &str| ObjectId::new(source(), format!("p{link:04}{side}")).unwrap();
        let mut ports = Vec::new();
        let mut connections = Vec::new();
        for (link, (from, to, first, second)) in links.iter().enumerate() {
            for (side, element, flow) in [("a", from, first), ("b", to, second)] {
                ports.push(NetworkPort {
                    port: port(link, side),
                    elements: vec![id(*element)],
                    flow: *flow,
                    evidence: vec![Evidence::exact(source(), format!("port:{link}{side}"))],
                });
            }
            connections.push(PortConnection {
                relating: port(link, "a"),
                related: port(link, "b"),
                realizing: None,
                evidence: Evidence::exact(source(), format!("connection:{link}")),
            });
        }
        let proof = vec![Evidence::exact(source(), "scan")];
        FlowGraph::build(
            &DistributionNetwork::try_new(source(), ports, connections, proof).unwrap(),
        )
    }

    /// A linear congruential generator: the same sweep on every run.
    struct Random(u64);

    impl Random {
        fn below(&mut self, count: usize) -> usize {
            self.0 = self
                .0
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            usize::try_from((self.0 >> 33) % count as u64).unwrap()
        }

        fn number(&mut self, low: i32, high: i32) -> f64 {
            f64::from(low)
                + f64::from(
                    u32::try_from(self.below(usize::try_from(high - low + 1).unwrap())).unwrap(),
                )
        }
    }

    /// Every simple route of `out` from node 0 to each node, by brute force:
    /// the greatest and the least sum of `value` over the nodes between.
    fn enumerated(out: &[BTreeSet<usize>], value: &[f64]) -> Vec<Option<(f64, f64)>> {
        fn walk(
            out: &[BTreeSet<usize>],
            value: &[f64],
            route: &mut Vec<usize>,
            found: &mut Vec<Option<(f64, f64)>>,
        ) {
            let here = *route.last().unwrap();
            for next in &out[here] {
                if route.contains(next) {
                    continue;
                }
                let sum: f64 = route[1..].iter().map(|node| value[*node]).sum();
                let (most, least) = found[*next].unwrap_or((sum, sum));
                found[*next] = Some((most.max(sum), least.min(sum)));
                route.push(*next);
                walk(out, value, route, found);
                route.pop();
            }
        }
        let mut found = vec![None; out.len()];
        walk(out, value, &mut vec![0], &mut found);
        found
    }

    /// One random network: its links, the interval each element adds (`None`
    /// where unknown), and the elements surely and possibly ends.
    #[allow(clippy::type_complexity)]
    struct Case {
        count: usize,
        links: Vec<(usize, usize, Option<FlowDirection>, Option<FlowDirection>)>,
        values: Vec<Option<Interval>>,
        ends: BTreeSet<ObjectId>,
        possible: BTreeSet<ObjectId>,
    }

    impl Case {
        fn of(random: &mut Random, doubtful: bool) -> Self {
            let count = 2 + random.below(6);
            let links = (0..=random.below(2 * count))
                .filter_map(|_| {
                    let (from, to) = (random.below(count), random.below(count));
                    let (first, second) = match random.below(if doubtful { 12 } else { 10 }) {
                        0..=4 => (OUT, IN),
                        5..=9 => (IN, OUT),
                        10 => (Some(FlowDirection::SourceAndSink), IN),
                        _ => (None, None),
                    };
                    (from != to).then_some((from, to, first, second))
                })
                .collect();
            let values = (0..count)
                .map(|_| {
                    let lower = random.number(-3, 9);
                    if !doubtful {
                        return Some(Interval::point(lower));
                    }
                    let upper = lower + random.number(0, 2);
                    (random.below(12) > 0).then_some(Interval { lower, upper })
                })
                .collect();
            let (mut ends, mut possible) = (BTreeSet::new(), BTreeSet::new());
            for node in 0..count {
                match random.below(6) {
                    0..=2 => {
                        ends.insert(id(node));
                    }
                    3 if doubtful => {
                        possible.insert(id(node));
                    }
                    _ => {}
                }
            }
            Self {
                count,
                links,
                values,
                ends,
                possible,
            }
        }

        fn routes(&self, direction: TraversalDirection, greatest: bool) -> Routes {
            graph(&self.links)
                .routes(
                    &RouteQuery {
                        from: &id(0),
                        direction,
                        greatest,
                        ends: &self.ends,
                        possible_ends: &self.possible,
                    },
                    &mut |object| self.values[object.local_id[1..].parse::<usize>().unwrap()],
                )
                .unwrap()
        }

        /// The connections a route may take in one world the network allows:
        /// one of undecided direction, or on a cycle of flow, runs one way,
        /// the other, both or neither.
        fn world(
            &self,
            direction: TraversalDirection,
            random: &mut Random,
        ) -> Vec<BTreeSet<usize>> {
            let stated = |from: Option<FlowDirection>, to: Option<FlowDirection>| match (from, to) {
                (Some(FlowDirection::Source), Some(FlowDirection::Sink)) => Some(true),
                (Some(FlowDirection::Sink), Some(FlowDirection::Source)) => Some(false),
                _ => None,
            };
            let mut flow = vec![BTreeSet::new(); self.count];
            for (from, to, first, second) in &self.links {
                match stated(*first, *second) {
                    Some(true) => flow[*from].insert(*to),
                    Some(false) => flow[*to].insert(*from),
                    None => false,
                };
            }
            let turning = |from: usize, to: usize| {
                let sums = vec![0.0; self.count];
                // Reached one from the other, both ways round.
                let reach = |start: usize, end: usize| {
                    let swap = |node: usize| match node {
                        0 => start,
                        node if node == start => 0,
                        node => node,
                    };
                    let turned: Vec<BTreeSet<usize>> = (0..self.count)
                        .map(|node| flow[swap(node)].iter().map(|next| swap(*next)).collect())
                        .collect();
                    enumerated(&turned, &sums)[swap(end)].is_some()
                };
                reach(from, to) && reach(to, from)
            };
            let mut out = vec![BTreeSet::new(); self.count];
            for (from, to, first, second) in &self.links {
                let decided = stated(*first, *second).filter(|_| !turning(*from, *to));
                let (there, back) = match (direction, decided) {
                    (TraversalDirection::Either, _) => (true, true),
                    (TraversalDirection::Forward, Some(there)) => (there, !there),
                    (TraversalDirection::Backward, Some(there)) => (!there, there),
                    (_, None) => (random.below(2) == 0, random.below(2) == 0),
                };
                if there {
                    out[*from].insert(*to);
                }
                if back {
                    out[*to].insert(*from);
                }
            }
            out
        }
    }

    const DIRECTIONS: [TraversalDirection; 3] = [
        TraversalDirection::Forward,
        TraversalDirection::Backward,
        TraversalDirection::Either,
    ];

    /// On networks whose directions, ends and values are decided, the sums
    /// are those of a brute-force enumeration of every route, to the point.
    #[test]
    fn decided_networks_give_the_enumerated_sums() {
        let mut random = Random(11);
        let mut looped = 0;
        for round in 0..6000 {
            let case = Case::of(&mut random, false);
            for direction in DIRECTIONS {
                let out = case.world(direction, &mut random);
                let value: Vec<f64> = case.values.iter().map(|v| v.unwrap().lower).collect();
                let found = enumerated(&out, &value);
                for greatest in [true, false] {
                    let routes = case.routes(direction, greatest);
                    if !routes.decided {
                        continue;
                    }
                    let ends: Vec<ObjectId> = (1..case.count)
                        .filter(|node| found[*node].is_some() && case.ends.contains(&id(*node)))
                        .map(id)
                        .collect();
                    let listed: Vec<ObjectId> =
                        routes.ends.iter().map(|route| route.end.clone()).collect();
                    assert_eq!(listed, ends, "round {round} {direction:?} {:?}", case.links);
                    for route in &routes.ends {
                        let node: usize = route.end.local_id[1..].parse().unwrap();
                        let (most, least) = found[node].unwrap();
                        looped += usize::from(most > least);
                        let expected = if greatest { most } else { least };
                        #[allow(clippy::float_cmp)] // Sums of small integers.
                        let same = route.lower == expected && route.upper == expected;
                        assert!(same && route.certain, "round {round} {route:?} {expected}");
                        let sum: f64 = route
                            .via
                            .iter()
                            .map(|via| value[via.local_id[1..].parse::<usize>().unwrap()])
                            .sum();
                        assert!((sum - expected).abs() < 1e-9, "round {round} {route:?}");
                    }
                }
            }
        }
        assert!(looped > 1000, "{looped}");
    }

    /// Whatever undecided directions, ends and values turn out to be, the
    /// interval holds the enumerated sum, an end called certain is reached,
    /// and one not listed never is.
    #[test]
    fn undecided_networks_hold_every_world_they_allow() {
        let mut random = Random(5);
        let (mut widened, mut unbounded) = (0, 0);
        for round in 0..2500 {
            let case = Case::of(&mut random, true);
            for direction in DIRECTIONS {
                let both = [true, false].map(|greatest| case.routes(direction, greatest));
                for _ in 0..6 {
                    let out = case.world(direction, &mut random);
                    let value: Vec<f64> = case
                        .values
                        .iter()
                        .map(|value| match value {
                            None => random.number(-50, 50),
                            Some(value) if random.below(2) == 0 => value.lower,
                            Some(value) => value.upper,
                        })
                        .collect();
                    let found = enumerated(&out, &value);
                    for (routes, greatest) in both.iter().zip([true, false]) {
                        for (node, found) in found.iter().enumerate().skip(1) {
                            let end = id(node);
                            let route = routes.ends.iter().find(|route| route.end == end);
                            let is_end = case.ends.contains(&end) || case.possible.contains(&end);
                            match (found, route) {
                                (Some((most, least)), Some(route)) => {
                                    let sum = if greatest { *most } else { *least };
                                    assert!(
                                        route.lower <= sum && sum <= route.upper,
                                        "round {round} {direction:?} {greatest} {sum} {route:?}"
                                    );
                                    widened += usize::from(route.lower < route.upper);
                                    if route.lower.is_infinite() || route.upper.is_infinite() {
                                        unbounded += 1;
                                        assert!(!route.unknown.is_empty(), "{route:?}");
                                    }
                                }
                                (Some(_), None) => assert!(!is_end, "round {round}: {end}"),
                                (None, Some(route)) => {
                                    assert!(!route.certain, "round {round}: {route:?}");
                                    assert!(route.doubt.as_ref().is_some_and(|w| !w.is_empty()));
                                }
                                (None, None) => {}
                            }
                        }
                    }
                }
            }
        }
        assert!(widened > 1000 && unbounded > 100, "{widened} {unbounded}");
    }

    fn all_ends(count: usize) -> BTreeSet<ObjectId> {
        BTreeSet::from([id(count)])
    }

    fn ask<'a>(
        ends: &'a BTreeSet<ObjectId>,
        from: &'a ObjectId,
        greatest: bool,
        none: &'a BTreeSet<ObjectId>,
    ) -> RouteQuery<'a> {
        RouteQuery {
            from,
            direction: TraversalDirection::Either,
            greatest,
            ends,
            possible_ends: none,
        }
    }

    /// A chain of rings is searched ring by ring, a run of thousands of
    /// elements without recursion.
    #[test]
    fn rings_in_a_row_and_long_runs_are_measured() {
        let (rings, run) = (400, 20_000);
        let mut links = Vec::new();
        for ring in 0..rings {
            let at = 3 * ring;
            // One element on one side of the ring, two on the other.
            links.extend([(at, at + 1, OUT, IN), (at + 1, at + 3, OUT, IN)]);
            links.extend([(at, at + 2, OUT, IN), (at + 2, at + 3, OUT, IN)]);
            links.push((at + 1, at + 2, OUT, IN));
        }
        for node in 0..run {
            links.push((3 * rings + node, 3 * rings + node + 1, OUT, IN));
        }
        let graph = graph(&links);
        let (ends, none, from) = (all_ends(3 * rings + run), BTreeSet::new(), id(0));
        for (greatest, per_ring) in [(true, 3.0), (false, 2.0)] {
            let routes = graph
                .routes(&ask(&ends, &from, greatest, &none), &mut |_| {
                    Some(Interval::point(1.0))
                })
                .unwrap();
            #[allow(clippy::cast_precision_loss)]
            let expected = per_ring * rings as f64 + run as f64 - 1.0;
            #[allow(clippy::float_cmp)] // Whole numbers.
            let same = routes.ends[0].lower == expected && routes.ends[0].upper == expected;
            assert!(same, "{} {}", routes.ends[0].lower, routes.ends[0].upper);
        }
    }

    /// A grid of 12 by 12 elements holds more routes than any search tries:
    /// the greatest sum refuses, naming the loops, and the least of values
    /// not negative is still found.
    #[test]
    fn a_mesh_past_the_bound_refuses_the_greatest_and_finds_the_least() {
        let size = 12;
        let mut links = Vec::new();
        for row in 0..size {
            for column in 0..size {
                let at = row * size + column;
                if column + 1 < size {
                    links.push((at, at + 1, OUT, IN));
                }
                if row + 1 < size {
                    links.push((at, at + size, OUT, IN));
                }
            }
        }
        let graph = graph(&links);
        let (ends, none, from) = (all_ends(size * size - 1), BTreeSet::new(), id(0));
        let one = &mut |_: &ObjectId| Some(Interval::point(1.0));
        let refused = graph.routes(&ask(&ends, &from, true, &none), one);
        assert!(
            matches!(&refused, Err(RouteRefusal::TooMany(why)) if why.contains("200000 steps")),
            "{refused:?}"
        );
        let least = graph.routes(&ask(&ends, &from, false, &none), one).unwrap();
        assert!((least.ends[0].upper - 21.0).abs() < 1e-9, "{least:?}");
    }
}
