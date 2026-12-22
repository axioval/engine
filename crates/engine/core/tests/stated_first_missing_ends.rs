//! `adjacent-across` where space boundaries omit an end the schema requires
//! (#505): only the answers the missing end may change are refused.
//!
//! The model is a row of unit cubes along x: spaces `s*`, walls `w*` and a
//! virtual element `v`. Geometry places a space beside a wall when they lie
//! within 0.05 m of each other.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use axioval_engine::{
    AbsentEndPolicy, Bounds3, CompleteRelationshipSelection, Derivation,
    DerivedRelationshipService, DerivedRelationshipServiceHandle, EdgeEnd, EvidenceSession,
    IncompleteEdge, RelationshipQuery, RelationshipSelectionError, RelationshipSelectionRequest,
    RelationshipSelectionService, RelationshipSelectionServiceHandle, SemanticRelationship,
    SourceSnapshot, TraversalDirection,
};
use axioval_ir::{Evidence, Object, ObjectId, Project, SourceId};

const VIRTUAL: &str = "v";

fn source() -> SourceId {
    SourceId::new("test", "model").unwrap()
}

fn id(local: &str) -> ObjectId {
    ObjectId::new(source(), local).unwrap()
}

fn snapshot() -> SourceSnapshot {
    SourceSnapshot::try_new(source(), "revision-1", "sha256:01").unwrap()
}

/// A boundary omitting an end: the space and element it states, and whether
/// it is a virtual one, which only [`VIRTUAL`] gives.
#[derive(Clone, Debug)]
struct Missing {
    space: Option<&'static str>,
    element: Option<&'static str>,
    virtual_: bool,
}

fn physical(space: &'static str) -> Missing {
    Missing {
        space: Some(space),
        element: None,
        virtual_: false,
    }
}

fn virtual_(space: &'static str) -> Missing {
    Missing {
        virtual_: true,
        ..physical(space)
    }
}

#[derive(Clone, Debug, Default)]
struct World {
    /// Each object's cube, from `x` to `x + 1`.
    at: BTreeMap<&'static str, f64>,
    /// Objects whose place geometry cannot state.
    unplaced: BTreeSet<&'static str>,
    /// Stated boundaries, space and element.
    stated: Vec<(&'static str, &'static str)>,
    missing: Vec<Missing>,
    /// Whether the source tells which objects its missing ends may be.
    silent: bool,
}

fn is_space(local: &str) -> bool {
    local.starts_with('s')
}

impl World {
    fn new(at: &[(&'static str, f64)]) -> Self {
        Self {
            at: at.iter().copied().collect(),
            ..Self::default()
        }
    }

    fn gap(&self, a: &str, b: &str) -> f64 {
        ((self.at[a] - self.at[b]).abs() - 1.0).max(0.0)
    }

    fn spaces(&self) -> impl Iterator<Item = &'static str> {
        self.at.keys().copied().filter(|local| is_space(local))
    }

    fn elements(&self) -> impl Iterator<Item = &'static str> {
        self.at.keys().copied().filter(|local| !is_space(local))
    }

    fn beside(&self) -> Vec<(&'static str, &'static str)> {
        self.elements()
            .filter(|element| *element != VIRTUAL)
            .flat_map(|element| self.spaces().map(move |space| (element, space)))
            .filter(|(element, space)| self.gap(element, space) <= 0.05)
            .collect()
    }

    fn session(&self) -> EvidenceSession {
        let world = Arc::new(Service(self.clone(), vec![snapshot()]));
        let objects = self
            .at
            .keys()
            .map(|local| Object::new(id(local), "THING"))
            .collect();
        EvidenceSession::try_new(Project::new(objects).unwrap(), [snapshot()])
            .unwrap()
            .with_service(RelationshipSelectionServiceHandle::new(world.clone()))
            .unwrap()
            .with_derived_relationships(DerivedRelationshipServiceHandle::new(world), &[snapshot()])
            .unwrap()
    }

    fn ask(
        &self,
        anchor: &str,
        direction: TraversalDirection,
        policy: AbsentEndPolicy,
    ) -> Result<CompleteRelationshipSelection, RelationshipSelectionError> {
        self.ask_in(&self.session(), anchor, direction, policy)
    }

    /// [`Self::ask`] in a session already built.
    fn ask_in(
        &self,
        session: &EvidenceSession,
        anchor: &str,
        direction: TraversalDirection,
        policy: AbsentEndPolicy,
    ) -> Result<CompleteRelationshipSelection, RelationshipSelectionError> {
        let request = RelationshipSelectionRequest::try_new(
            id(anchor),
            self.at.keys().map(|local| id(local)).collect(),
            RelationshipQuery::Related {
                relationship: SemanticRelationship::try_new("axioval:derived.adjacent-across")
                    .unwrap(),
                direction,
                follow_chain: false,
            },
        )
        .unwrap()
        .with_absent_ends(policy);
        session
            .service::<RelationshipSelectionServiceHandle>()
            .unwrap()
            .select(&request)
    }

    fn forward(&self, anchor: &str) -> Result<Vec<String>, String> {
        names(self.ask(anchor, TraversalDirection::Forward, AbsentEndPolicy::Refuse))
    }

    fn backward(&self, anchor: &str) -> Result<Vec<String>, String> {
        names(self.ask(
            anchor,
            TraversalDirection::Backward,
            AbsentEndPolicy::Refuse,
        ))
    }
}

fn names(
    answer: Result<CompleteRelationshipSelection, RelationshipSelectionError>,
) -> Result<Vec<String>, String> {
    answer
        .map(|selection| {
            selection
                .candidates()
                .iter()
                .map(|candidate| candidate.local_id.clone())
                .collect()
        })
        .map_err(|error| error.to_string())
}

/// The world's stated boundaries and geometry.
struct Service(World, Vec<SourceSnapshot>);

fn walk(
    edges: &[(&str, &str)],
    request: &RelationshipSelectionRequest,
    mut evidence: Vec<Evidence>,
    locator: &str,
) -> Result<CompleteRelationshipSelection, RelationshipSelectionError> {
    let RelationshipQuery::Related { direction, .. } = request.query() else {
        panic!("a related query expected");
    };
    let anchor = request.anchor().local_id.as_str();
    let mut reached: Vec<ObjectId> = edges
        .iter()
        .filter_map(|(from, to)| match direction {
            TraversalDirection::Forward => (*from == anchor).then(|| id(to)),
            _ => (*to == anchor).then(|| id(from)),
        })
        .collect();
    reached.sort();
    reached.dedup();
    evidence.push(Evidence::exact(source(), format!("{locator}:{anchor}")));
    CompleteRelationshipSelection::try_new(request.clone(), reached, evidence)
}

impl RelationshipSelectionService for Service {
    fn source_snapshots(&self) -> &[SourceSnapshot] {
        &self.1
    }

    fn select(
        &self,
        request: &RelationshipSelectionRequest,
    ) -> Result<CompleteRelationshipSelection, RelationshipSelectionError> {
        if !self.0.missing.is_empty() && request.absent_ends() == AbsentEndPolicy::Refuse {
            return Err(RelationshipSelectionError::Unavailable(
                "a boundary omits an end".into(),
            ));
        }
        let skipped = (0..self.0.missing.len())
            .map(|index| Evidence::exact(source(), format!("skipped:{index}")))
            .collect();
        walk(&self.0.stated, request, skipped, "stated")
    }

    fn incomplete_edges(
        &self,
        _: &SemanticRelationship,
        _: &SourceId,
    ) -> Option<Arc<[IncompleteEdge]>> {
        if self.0.silent {
            return None;
        }
        let end = |stated: Option<&str>, omitted: &Arc<[ObjectId]>| match stated {
            Some(local) => EdgeEnd::Stated(vec![id(local)]),
            None => EdgeEnd::Omitted(Arc::clone(omitted)),
        };
        let spaces: Arc<[ObjectId]> = self.0.spaces().map(id).collect();
        let elements: Arc<[ObjectId]> = self.0.elements().map(id).collect();
        let only: Arc<[ObjectId]> = self
            .0
            .elements()
            .filter(|local| *local == VIRTUAL)
            .map(id)
            .collect();
        Some(
            self.0
                .missing
                .iter()
                .enumerate()
                .map(|(index, missing)| IncompleteEdge {
                    instance: format!("boundary {index} omits an end"),
                    relating: end(missing.space, &spaces),
                    related: end(
                        missing.element,
                        if missing.virtual_ { &only } else { &elements },
                    ),
                })
                .collect(),
        )
    }
}

impl DerivedRelationshipService for Service {
    fn source_snapshots(&self) -> &[SourceSnapshot] {
        &self.1
    }

    fn derive(
        &self,
        derivation: &Derivation,
        request: &RelationshipSelectionRequest,
    ) -> Result<CompleteRelationshipSelection, RelationshipSelectionError> {
        walk(
            &self.0.beside(),
            request,
            Vec::new(),
            &format!("{derivation}:geometry"),
        )
    }

    fn enclosing_box(&self, object: &ObjectId) -> Option<Bounds3> {
        let local = object.local_id.as_str();
        if self.0.unplaced.contains(local) {
            return None;
        }
        let x = self.0.at[local];
        Bounds3::try_new([x, 0.0, 0.0], [x + 1.0, 1.0, 1.0]).ok()
    }
}

/// Space `s1` between walls `w1` and `w2`, `s2` beyond `w2`, and wall `w3`
/// 10 m off; `w1` and `w2` state their boundaries.
fn building() -> World {
    let mut world = World::new(&[
        ("w1", 0.0),
        ("s1", 1.0),
        ("w2", 2.0),
        ("s2", 3.0),
        ("w3", 14.0),
        ("s3", 15.0),
    ]);
    world.stated = vec![("s1", "w1"), ("s1", "w2"), ("s2", "w2")];
    world
}

fn list(locals: &[&str]) -> Vec<String> {
    locals.iter().map(|local| (*local).to_owned()).collect()
}

#[test]
fn a_virtual_boundary_without_an_element_leaves_every_wall_decided() {
    let mut world = building();
    world.missing = vec![virtual_("s1"), virtual_("s2")];
    assert_eq!(world.forward("w1"), Ok(list(&["s1"])));
    assert_eq!(world.forward("w2"), Ok(list(&["s1", "s2"])));
    // `w3` states no boundary: geometry answers.
    assert_eq!(world.forward("w3"), Ok(list(&["s3"])));
    assert_eq!(world.backward("s1"), Ok(list(&["w1", "w2"])));
    // Every instance passed over is cited, as when a rule skips them.
    let answer = world
        .ask("w1", TraversalDirection::Forward, AbsentEndPolicy::Refuse)
        .unwrap();
    for skipped in ["skipped:0", "skipped:1"] {
        assert!(answer.evidence().iter().any(|item| item.locator == skipped));
    }
}

#[test]
fn a_virtual_element_near_the_space_may_be_the_missing_end() {
    let mut world = building();
    world.at.insert(VIRTUAL, 1.5);
    world.missing = vec![virtual_("s1")];
    assert_eq!(world.forward("w1"), Ok(list(&["s1"])));
    let refused = world.forward(VIRTUAL).unwrap_err();
    assert!(refused.contains("boundary 0 omits an end"), "{refused}");
    assert!(world.backward("s1").is_err());
    // Stated to bound the space already, it lacks nothing.
    world.stated.push(("s1", VIRTUAL));
    assert_eq!(world.forward(VIRTUAL), Ok(list(&["s1"])));
    assert_eq!(world.backward("s1"), Ok(list(&[VIRTUAL, "w1", "w2"])));
}

#[test]
fn a_physical_boundary_without_an_element_refuses_only_the_walls_near_its_space() {
    let mut world = building();
    world.missing = vec![physical("s2")];
    // `w1` lies 2 m from `s2`, not surely farther: it may be the end.
    let refused = world.forward("w1").unwrap_err();
    assert!(refused.contains("boundary 0 omits an end"), "{refused}");
    assert!(
        refused.contains("w1") && refused.contains("s2"),
        "{refused}"
    );
    // `w2` bounds `s2` already, `w3` is 10 m off.
    assert_eq!(world.forward("w2"), Ok(list(&["s1", "s2"])));
    assert_eq!(world.forward("w3"), Ok(list(&["s3"])));
    // `s2` may be bounded by `w1` too; `s1` and `s3` lack nothing.
    assert!(world.backward("s2").is_err());
    assert_eq!(world.backward("s1"), Ok(list(&["w1", "w2"])));
    assert_eq!(world.backward("s3"), Ok(list(&["w3"])));
    // Just beyond the reach it is no candidate.
    world.at.insert("w1", -0.01);
    assert_eq!(world.forward("w1"), Ok(list(&["s1"])));
    assert_eq!(world.backward("s2"), Ok(list(&["w2"])));
    // A wall whose place is unknown may be anywhere.
    world.unplaced.insert("w1");
    assert!(world.forward("w1").is_err());
    assert!(world.backward("s2").is_err());
}

#[test]
fn a_boundary_without_a_space_refuses_the_element_it_names() {
    let mut world = building();
    world.missing = vec![Missing {
        space: None,
        element: Some("w1"),
        virtual_: false,
    }];
    assert!(world.forward("w1").is_err());
    assert_eq!(world.forward("w2"), Ok(list(&["s1", "s2"])));
    assert!(world.backward("s2").is_err());
    assert_eq!(world.backward("s1"), Ok(list(&["w1", "w2"])));
    // It states a boundary, so geometry must not answer for it even where
    // every space is out of reach.
    world.missing[0].element = Some("w3");
    world.at.insert("w3", 30.0);
    assert!(world.forward("w3").is_err());
}

#[test]
fn a_service_that_cannot_tell_refuses_and_a_request_that_skips_is_answered() {
    let mut world = building();
    world.missing = vec![physical("s2")];
    let skipped = world.ask("w1", TraversalDirection::Forward, AbsentEndPolicy::Skip);
    assert_eq!(names(skipped), Ok(list(&["s1"])));
    world.silent = true;
    assert!(world.forward("w2").is_err());
    assert!(world.backward("s1").is_err());
}

/// A repeatable stream of pseudo-random numbers below `n`.
struct Draw(u64);

impl Draw {
    fn below(&mut self, n: u64) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) % n
    }

    fn pick<T: Copy>(&mut self, items: &[T]) -> T {
        items[usize::try_from(self.below(items.len() as u64)).unwrap()]
    }
}

/// Every complete world `world` may stand for: each missing end filled by
/// any object its boundary allows within two metres of the other end, or by
/// none of the source's.
fn completions(world: &World) -> Vec<World> {
    let mut worlds = vec![World {
        missing: Vec::new(),
        ..world.clone()
    }];
    for missing in &world.missing {
        let mut filled = Vec::new();
        for known in &worlds {
            if missing.element.is_none() {
                filled.push(known.clone());
            }
            for space in world
                .spaces()
                .filter(|s| missing.space.is_none_or(|m| m == *s))
            {
                for element in world.elements().filter(|e| {
                    missing
                        .element
                        .map_or(!missing.virtual_ || *e == VIRTUAL, |m| m == *e)
                }) {
                    if world.gap(space, element) <= 2.0 {
                        let mut known = known.clone();
                        known.stated.push((space, element));
                        filled.push(known);
                    }
                }
            }
        }
        worlds = filled;
    }
    worlds
}

/// Over many small random buildings, an answer given is the answer of every
/// complete model the incomplete one may stand for.
#[test]
#[allow(clippy::cast_precision_loss)]
fn an_answer_given_holds_however_the_missing_ends_are_filled() {
    const SPACES: [&str; 3] = ["s1", "s2", "s3"];
    const ELEMENTS: [&str; 4] = [VIRTUAL, "w1", "w2", "w3"];
    let mut draw = Draw(505);
    let (mut decided, mut refused, mut changing) = (0, 0, 0);
    for _ in 0..500 {
        let mut world = World::default();
        for local in SPACES.into_iter().chain(ELEMENTS) {
            // Half metres from 0 to 11.5.
            world.at.insert(local, draw.below(24) as f64 / 2.0);
            if draw.below(12) == 0 {
                world.unplaced.insert(local);
            }
        }
        for _ in 0..draw.below(5) {
            world
                .stated
                .push((draw.pick(&SPACES), draw.pick(&ELEMENTS)));
        }
        for _ in 0..=draw.below(2) {
            let omits = draw.below(6);
            world.missing.push(Missing {
                space: (omits != 0).then(|| draw.pick(&SPACES)),
                element: (omits == 0).then(|| draw.pick(&ELEMENTS)),
                virtual_: draw.below(2) == 0,
            });
        }
        let complete: Vec<_> = completions(&world)
            .into_iter()
            .map(|world| (world.session(), world))
            .collect();
        let session = world.session();
        for anchor in SPACES.into_iter().chain(ELEMENTS) {
            for direction in [TraversalDirection::Forward, TraversalDirection::Backward] {
                let ask = |session: &EvidenceSession, world: &World| {
                    names(world.ask_in(session, anchor, direction, AbsentEndPolicy::Refuse))
                };
                let answers: BTreeSet<Vec<String>> = complete
                    .iter()
                    .map(|(session, world)| ask(session, world).unwrap())
                    .collect();
                if let Ok(answer) = ask(&session, &world) {
                    decided += 1;
                    assert!(
                        answers.iter().all(|other| *other == answer),
                        "{anchor} {direction:?} answered {answer:?}, not {answers:?}: {world:?}"
                    );
                } else {
                    refused += 1;
                    changing += usize::from(answers.len() > 1);
                }
            }
        }
    }
    // Both sides are met, and most refusals are of answers that do change.
    assert!(decided > 2000 && refused > 400, "{decided} {refused}");
    assert!(changing * 2 > refused, "{changing} of {refused}");
}
