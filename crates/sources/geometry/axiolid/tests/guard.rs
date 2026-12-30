//! Guard edges measured from real geometry.

use axiolid_core::Point3;
use axiolid_mesh::TriMesh;
use axioval_axiolid::{AxiolidGeometry, AxiolidGuardService};
use axioval_engine::{
    GuardCandidate, GuardEdge, GuardEvidence, GuardSearch, GuardService, GuardSide,
};
use axioval_ir::{ObjectId, SourceId};

fn source() -> SourceId {
    SourceId::new("cad", "model").expect("valid source")
}

fn id(local: &str) -> ObjectId {
    ObjectId::new(source(), local).expect("valid id")
}

/// A box spanning `x0..x1`, `y0..y1`, `z0..z1`.
fn body(x0: f64, x1: f64, y0: f64, y1: f64, z0: f64, z1: f64) -> TriMesh {
    TriMesh::new(
        vec![
            Point3::new(x0, y0, z0),
            Point3::new(x1, y0, z0),
            Point3::new(x1, y1, z0),
            Point3::new(x0, y1, z0),
            Point3::new(x0, y0, z1),
            Point3::new(x1, y0, z1),
            Point3::new(x1, y1, z1),
            Point3::new(x0, y1, z1),
        ],
        vec![0, 1, 2, 0, 2, 3, 4, 5, 6, 4, 6, 7],
    )
}

/// Everything any stretch of the measured surfaces' edges has beside it.
fn whole(evidence: &GuardEvidence) -> GuardEdge {
    let edges = evidence.edges();
    let all = |of: fn(&GuardEdge) -> &[GuardCandidate]| {
        let mut found: Vec<GuardCandidate> = Vec::new();
        for candidate in edges.iter().flat_map(of) {
            if !found
                .iter()
                .any(|seen| seen.element() == candidate.element())
            {
                found.push(candidate.clone());
            }
        }
        found
    };
    GuardEdge::new(
        edges[0].surface().clone(),
        all(GuardEdge::barriers),
        all(GuardEdge::landings),
        edges
            .iter()
            .flat_map(|edge| edge.climbables().iter())
            .cloned()
            .collect::<Vec<_>>(),
    )
}

fn search() -> GuardSearch {
    GuardSearch::try_new(0.5, 0.1).expect("valid search")
}

/// A railing above the deck is a barrier; the sign of its top offset is what
/// distinguishes it from something to step down onto.
#[test]
fn an_element_above_the_surface_is_a_barrier() {
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("deck"), body(0.0, 4.0, 0.0, 4.0, 0.0, 0.2))
        // A railing standing on the deck's north edge, 1 m tall.
        .with_mesh(id("railing"), body(0.0, 4.0, 3.95, 4.05, 0.2, 1.2));
    let service = AxiolidGuardService::new(geometry, source()).with_walking_surface(id("deck"));
    let evidence = service.measure_guard_edges(search()).expect("measurable");

    assert_eq!(evidence.evaluated_surfaces(), 1);
    let edge = &whole(&evidence);
    assert_eq!(edge.barriers().len(), 1, "the railing is a barrier");
    assert!(edge.landings().is_empty(), "nothing to step down onto");
    let barrier = &edge.barriers()[0];
    assert_eq!(barrier.element(), &id("railing"));
    assert!(
        barrier.top_offset_metres() > 0.0,
        "a barrier stands above the walking surface, got {}",
        barrier.top_offset_metres()
    );
}

/// A terrace below the deck is a landing, not a barrier.
#[test]
fn an_element_below_the_surface_is_a_landing() {
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("deck"), body(0.0, 4.0, 0.0, 4.0, 1.0, 1.2))
        // A wide step just below the deck's edge.
        .with_mesh(id("terrace"), body(0.0, 4.0, 3.9, 5.0, 0.0, 0.9));
    let service = AxiolidGuardService::new(geometry, source()).with_walking_surface(id("deck"));
    let evidence = service.measure_guard_edges(search()).expect("measurable");
    let edge = &whole(&evidence);

    assert_eq!(edge.landings().len(), 1, "the terrace is a landing");
    assert!(edge.barriers().is_empty(), "nothing stands above the deck");
    assert!(
        edge.landings()[0].top_offset_metres() < 0.0,
        "a landing sits below the walking surface"
    );
}

/// A railing along one side of a deck stands at that side's stretch, which
/// it covers whole, and leaves the others an edge of their own.
#[test]
fn a_barrier_covers_only_the_edge_it_runs_along() {
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("deck"), body(0.0, 4.0, 0.0, 4.0, 0.0, 0.2))
        .with_mesh(id("railing"), body(0.0, 4.0, 3.95, 4.05, 0.2, 1.2));
    let service = AxiolidGuardService::new(geometry, source()).with_walking_surface(id("deck"));
    let evidence = service.measure_guard_edges(search()).expect("measurable");
    let (guarded, open): (Vec<_>, Vec<_>) = evidence
        .edges()
        .iter()
        .partition(|edge| !edge.barriers().is_empty());
    assert!(!guarded.is_empty() && !open.is_empty());
    for edge in guarded {
        assert_eq!(edge.barriers()[0].edge_interval(), [0.0, 1.0]);
    }
}

/// A crate beside a railing is a climbable, reported against that barrier.
#[test]
fn an_object_beside_a_barrier_is_reported_as_climbable() {
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("deck"), body(0.0, 4.0, 0.0, 4.0, 0.0, 0.2))
        .with_mesh(id("railing"), body(0.0, 4.0, 3.95, 4.05, 0.2, 1.2))
        // A planter pushed up against the railing, inside the deck.
        .with_mesh(id("planter"), body(1.0, 1.6, 3.3, 3.9, 0.2, 0.8));
    let service = AxiolidGuardService::new(geometry, source()).with_walking_surface(id("deck"));
    let evidence = service.measure_guard_edges(search()).expect("measurable");
    let edge = &whole(&evidence);

    let climbable = edge
        .climbables()
        .iter()
        .find(|c| c.element() == &id("planter"))
        .expect("the planter is a climbing aid");
    assert_eq!(
        climbable.barrier(),
        &id("railing"),
        "a climbable is measured against the barrier it would defeat"
    );
    assert!(climbable.distance_to_barrier_metres() >= 0.0);
}

/// A surface with no geometry contributes no edge rather than a fake one.
#[test]
fn a_surface_without_geometry_yields_no_edge() {
    let service = AxiolidGuardService::new(AxiolidGeometry::new(), source())
        .with_walking_surface(id("ghost"));
    let evidence = service.measure_guard_edges(search()).expect("measurable");
    assert_eq!(evidence.evaluated_surfaces(), 0);
    assert!(evidence.edges().is_empty());
}

/// A low parapet beside a tall railing is BOTH a barrier and a climbing aid.
///
/// Being a barrier in its own right does not stop an object helping defeat a
/// taller one -- that is the classic defeat case, and excluding barriers from
/// the climbable pass hid it entirely.
#[test]
fn a_low_barrier_can_still_be_a_climbing_aid_for_a_taller_one() {
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("deck"), body(0.0, 4.0, 0.0, 4.0, 0.0, 0.2))
        .with_mesh(id("railing"), body(0.0, 4.0, 3.95, 4.05, 0.2, 1.2))
        .with_mesh(id("parapet"), body(1.0, 1.6, 3.3, 3.9, 0.2, 0.8));
    let service = AxiolidGuardService::new(geometry, source()).with_walking_surface(id("deck"));
    let evidence = service.measure_guard_edges(search()).expect("measurable");
    let edge = &whole(&evidence);

    assert!(
        edge.barriers()
            .iter()
            .any(|b| b.element() == &id("parapet")),
        "the parapet stands above the deck, so it is a barrier"
    );
    assert!(
        edge.climbables()
            .iter()
            .any(|c| c.element() == &id("parapet") && c.barrier() == &id("railing")),
        "and it is also a step up to the taller railing"
    );
    assert!(
        !edge
            .climbables()
            .iter()
            .any(|c| c.element() == &id("railing") && c.barrier() == &id("parapet")),
        "but the taller railing is not a climbing aid for the shorter parapet"
    );
}

/// Proximity is measured between footprints, not between vertices.
///
/// Two boxes whose faces are 50 mm apart have corner vertices a metre apart.
/// Measuring vertex-to-vertex put a touching climbing aid outside a 0.5 m
/// search radius, so nothing was ever reported.
#[test]
fn proximity_is_measured_between_footprints_not_vertices() {
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("deck"), body(0.0, 4.0, 0.0, 4.0, 0.0, 0.2))
        .with_mesh(id("railing"), body(0.0, 4.0, 3.95, 4.05, 0.2, 1.2))
        // 0.05 m from the railing face, but ~1 m corner-to-corner.
        .with_mesh(id("crate-box"), body(1.0, 1.6, 3.3, 3.9, 0.2, 0.5));
    let service = AxiolidGuardService::new(geometry, source()).with_walking_surface(id("deck"));
    let evidence = service.measure_guard_edges(search()).expect("measurable");
    let edge = &whole(&evidence);

    let aid = edge
        .climbables()
        .iter()
        .find(|c| c.element() == &id("crate-box"))
        .expect("a box 50 mm from the railing is within a 0.5 m search");
    assert!(
        aid.distance_to_barrier_metres() < 0.1,
        "the measured gap is the face separation, got {}",
        aid.distance_to_barrier_metres()
    );
}

/// An object far from the barrier is not a climbing aid.
///
/// The search radius is what bounds the measurement: without it every object
/// in the model is reported against every barrier, and a reviewer is handed
/// furniture on the far side of the building as a climbing risk.
#[test]
fn a_distant_object_is_not_a_climbing_aid() {
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("deck"), body(0.0, 4.0, 0.0, 4.0, 0.0, 0.2))
        .with_mesh(id("railing"), body(0.0, 4.0, 3.95, 4.05, 0.2, 1.2))
        // Well beyond the 0.5 m search radius from the railing.
        .with_mesh(id("far-crate"), body(0.5, 1.1, 0.2, 0.8, 0.2, 0.6));
    let service = AxiolidGuardService::new(geometry, source()).with_walking_surface(id("deck"));
    let evidence = service.measure_guard_edges(search()).expect("measurable");
    let edge = &whole(&evidence);

    assert!(
        !edge
            .climbables()
            .iter()
            .any(|c| c.element() == &id("far-crate")),
        "an object 3 m from the railing is not a step up to it"
    );
}

/// A closed, outward-oriented box, as real exports produce.
fn closed_box(x0: f64, x1: f64, y0: f64, y1: f64, z0: f64, z1: f64) -> TriMesh {
    TriMesh::new(
        vec![
            Point3::new(x0, y0, z0),
            Point3::new(x1, y0, z0),
            Point3::new(x1, y1, z0),
            Point3::new(x0, y1, z0),
            Point3::new(x0, y0, z1),
            Point3::new(x1, y0, z1),
            Point3::new(x1, y1, z1),
            Point3::new(x0, y1, z1),
        ],
        vec![
            0, 2, 1, 0, 3, 2, 4, 5, 6, 4, 6, 7, 0, 1, 5, 0, 5, 4, 3, 7, 6, 3, 6, 2, 0, 4, 7, 0, 7,
            3, 1, 2, 6, 1, 6, 5,
        ],
    )
}

/// A closed deck slab still has an edge. Its caps project with opposite
/// windings, and cancelling them would leave no boundary to guard.
#[test]
fn a_closed_deck_has_edges() {
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("deck"), closed_box(0.0, 4.0, 0.0, 4.0, 0.0, 0.2))
        .with_mesh(id("railing"), closed_box(0.0, 4.0, 3.95, 4.05, 0.2, 1.2));
    let service = AxiolidGuardService::new(geometry, source()).with_walking_surface(id("deck"));
    let evidence = service.measure_guard_edges(search()).expect("measurable");
    assert_eq!(evidence.evaluated_surfaces(), 1);
    assert_eq!(whole(&evidence).barriers().len(), 1);
}

/// A surface the request names is measured without a host declaration, so
/// the ruleset's selection decides which edges are checked.
#[test]
fn requested_surfaces_are_measured() {
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("deck"), body(0.0, 4.0, 0.0, 4.0, 0.0, 0.2))
        .with_mesh(id("railing"), body(0.0, 4.0, 3.95, 4.05, 0.2, 1.2));
    let service = AxiolidGuardService::new(geometry, source());
    let evidence = service
        .measure_guard_edges(search().with_surfaces(vec![id("deck")]))
        .expect("measurable");
    assert_eq!(evidence.evaluated_surfaces(), 1);
    let edge = whole(&evidence);
    assert_eq!(edge.surface(), &id("deck"));
    assert_eq!(edge.barriers()[0].element(), &id("railing"));
}

/// A body that could not be meshed may be the rail guarding an edge, so the
/// measurement refuses rather than report the edge unguarded.
#[test]
fn an_unmeasured_body_refuses_the_measurement() {
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("deck"), body(0.0, 4.0, 0.0, 4.0, 0.0, 0.2))
        .with_unmeasured(id("railing"), "no body representation");
    let service = AxiolidGuardService::new(geometry, source());
    // It names the body and says why it is not measured (#683).
    let refused = service
        .measure_guard_edges(search().with_surfaces(vec![id("deck")]))
        .unwrap_err();
    assert_eq!(
        refused.to_string(),
        format!(
            "any edge may be guarded or not: 1 body or bodies cannot be measured: {} (no body \
             representation)",
            id("railing")
        )
    );
}

/// A cupboard standing along the edge is as close and as tall as a railing,
/// but it is not protection when the ruleset names only the railing as a
/// barrier. Nor is it a climbing aid unless the climbable set admits it.
#[test]
fn a_body_outside_the_barrier_set_is_not_a_barrier() {
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("deck"), body(0.0, 4.0, 0.0, 4.0, 0.0, 0.2))
        .with_mesh(id("railing"), body(0.0, 4.0, 3.95, 4.05, 0.2, 1.2))
        // A full-height cupboard along the south edge.
        .with_mesh(id("cupboard"), body(0.0, 4.0, -0.05, 0.05, 0.2, 2.2))
        // A low stool beside the railing.
        .with_mesh(id("stool"), body(1.0, 1.6, 3.3, 3.9, 0.2, 0.8));
    let service = AxiolidGuardService::new(geometry, source()).with_walking_surface(id("deck"));

    let open = service.measure_guard_edges(search()).expect("measurable");
    assert!(
        whole(&open)
            .barriers()
            .iter()
            .any(|b| b.element() == &id("cupboard")),
        "without a barrier set any nearby body is a candidate"
    );

    let restricted = service
        .measure_guard_edges(
            search()
                .with_barrier_candidates(vec![id("railing")])
                .with_climbable_candidates(Vec::new()),
        )
        .expect("measurable");
    let edge = &whole(&restricted);
    let barriers: Vec<&ObjectId> = edge
        .barriers()
        .iter()
        .map(GuardCandidate::element)
        .collect();
    assert_eq!(barriers, [&id("railing")], "the cupboard is not a barrier");
    assert!(
        edge.climbables().is_empty(),
        "an empty climbable set admits no climbing aid"
    );
}

/// The questions of #604: a deck 4 m by 4 m, 3 m above a ground slab, and
/// what stands on it, judged as a rule would.
mod stretches {
    use super::*;

    const HIGH: f64 = 0.9;
    const FALL: f64 = 1.0;
    const WIDE: f64 = 0.5;
    const GAP: f64 = 0.3;

    type Corners<'a> = &'a [[f64; 2]];

    /// An upright prism over a convex plan outline, or over several.
    fn prism(outlines: &[Corners<'_>], z0: f64, z1: f64) -> TriMesh {
        let (mut points, mut faces) = (Vec::new(), Vec::new());
        for outline in outlines {
            let first = u32::try_from(points.len()).unwrap();
            let count = u32::try_from(outline.len()).unwrap();
            for z in [z0, z1] {
                points.extend(outline.iter().map(|[x, y]| Point3::new(*x, *y, z)));
            }
            for index in 1..count - 1 {
                faces.extend([first, first + index + 1, first + index]);
                faces.extend([first, first + index, first + index + 1].map(|at| at + count));
            }
            for index in 0..count {
                let next = (index + 1) % count;
                faces.extend([index, next, next + count].map(|at| at + first));
                faces.extend([index, next + count, index + count].map(|at| at + first));
            }
        }
        TriMesh::new(points, faces)
    }

    fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> [[f64; 2]; 4] {
        [[x0, y0], [x1, y0], [x1, y1], [x0, y1]]
    }

    fn boxes(rects: &[[f64; 4]], z0: f64, z1: f64) -> TriMesh {
        let outlines: Vec<_> = rects
            .iter()
            .map(|[a, b, c, d]| rect(*a, *b, *c, *d))
            .collect();
        let outlines: Vec<Corners<'_>> = outlines.iter().map(<[_; 4]>::as_slice).collect();
        prism(&outlines, z0, z1)
    }

    /// Two bodies as one.
    fn both(first: &TriMesh, second: &TriMesh) -> TriMesh {
        let offset = u32::try_from(first.positions.len()).unwrap();
        TriMesh::new(
            [&first.positions[..], &second.positions[..]].concat(),
            first
                .indices
                .iter()
                .copied()
                .chain(second.indices.iter().map(|at| at + offset))
                .collect(),
        )
    }

    /// A flight rising from 0 at `x0` to 3 at `x1`.
    fn flight(x0: f64, x1: f64, y0: f64, y1: f64) -> TriMesh {
        let corners = [
            [x0, y0, 0.0],
            [x1, y0, 3.0],
            [x1, y1, 3.0],
            [x0, y1, 0.0],
            [x0, y0, -0.0001],
            [x1, y0, 2.8],
            [x1, y1, 2.8],
            [x0, y1, -0.0001],
        ];
        TriMesh::new(
            corners
                .iter()
                .map(|[x, y, z]| Point3::new(*x, *y, *z))
                .collect(),
            vec![
                0, 1, 2, 0, 2, 3, 7, 6, 5, 7, 5, 4, 0, 4, 5, 0, 5, 1, 1, 5, 6, 1, 6, 2, 2, 6, 7, 2,
                7, 3, 3, 7, 4, 3, 4, 0,
            ],
        )
    }

    const SOUTH: [f64; 4] = [0.0, 0.0, 4.0, 0.05];
    const EAST: [f64; 4] = [3.95, 0.0, 4.0, 4.0];
    const NORTH: [f64; 4] = [0.0, 3.95, 4.0, 4.0];
    const WEST: [f64; 4] = [0.0, 0.0, 0.05, 4.0];
    const SIDES: [[f64; 4]; 4] = [SOUTH, EAST, NORTH, WEST];
    /// The deck around an opening from (1, 1) to (3, 2).
    const HOLED: [[f64; 4]; 4] = [
        [0.0, 0.0, 4.0, 1.0],
        [0.0, 2.0, 4.0, 4.0],
        [0.0, 1.0, 1.0, 2.0],
        [3.0, 1.0, 4.0, 2.0],
    ];

    struct Case {
        geometry: AxiolidGeometry,
        barriers: Vec<ObjectId>,
        landings: Vec<ObjectId>,
        climbables: Vec<ObjectId>,
        opening: f64,
    }

    /// Whether every stretch surely is guarded, or whether that is open.
    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Verdict {
        Guarded,
        Open,
        Undecided,
    }

    impl Case {
        fn over(deck: TriMesh) -> Self {
            Self {
                geometry: AxiolidGeometry::new().with_mesh(id("deck"), deck),
                barriers: Vec::new(),
                landings: Vec::new(),
                climbables: Vec::new(),
                opening: 1.5,
            }
        }
        fn deck() -> Self {
            Self::over(boxes(&[[0.0, 0.0, 4.0, 4.0]], 2.8, 3.0)).ground()
        }
        fn holed() -> Self {
            Self::over(boxes(&HOLED, 2.8, 3.0)).ground()
        }
        fn ground(self) -> Self {
            self.landing(boxes(&[[-10.0, -10.0, 14.0, 14.0]], -0.2, 0.0))
        }
        fn landing(mut self, mesh: TriMesh) -> Self {
            let name = id(&format!("landing-{}", self.landings.len()));
            self.geometry = self.geometry.with_mesh(name.clone(), mesh);
            self.landings.push(name);
            self
        }
        fn barrier(mut self, mesh: TriMesh) -> Self {
            let name = id(&format!("barrier-{}", self.barriers.len()));
            self.geometry = self.geometry.with_mesh(name.clone(), mesh);
            self.barriers.push(name);
            self
        }
        fn railings(self, rects: &[[f64; 4]]) -> Self {
            rects
                .iter()
                .fold(self, |case, rect| case.barrier(boxes(&[*rect], 3.0, 4.1)))
        }
        fn opening(mut self, opening: f64) -> Self {
            self.opening = opening;
            self
        }
        fn guarded(self) -> bool {
            let verdict = self.verdict();
            assert_ne!(verdict, Verdict::Undecided);
            verdict == Verdict::Guarded
        }
        fn verdict(self) -> Verdict {
            let search = GuardSearch::try_new(0.5, 0.1)
                .unwrap()
                .with_reaches(vec![GAP])
                .with_barrier_opening(self.opening)
                .with_surfaces(vec![id("deck")])
                .with_barrier_candidates(self.barriers)
                .with_landing_candidates(self.landings)
                .with_climbable_candidates(self.climbables);
            let evidence = AxiolidGuardService::new(self.geometry, source())
                .measure_guard_edges(search)
                .expect("measurable");
            assert!(!evidence.edges().is_empty());
            let near = |candidate: &&GuardCandidate| candidate.horizontal_gap_metres() <= GAP;
            let holds = |edge: &GuardEdge| {
                edge.barriers()
                    .iter()
                    .filter(near)
                    .any(|barrier| barrier.top_offset_metres() >= HIGH)
                    || edge.landings().iter().filter(near).any(|landing| {
                        -landing.top_offset_metres() <= FALL
                            && landing.landing_width_metres() >= WIDE
                    })
            };
            let climbed = |edge: &GuardEdge| {
                edge.climbables().iter().any(|aid| {
                    aid.distance_to_barrier_metres() <= 0.5 && aid.top_offset_metres() <= 0.6
                })
            };
            let mut verdict = Verdict::Guarded;
            for edge in evidence.edges() {
                let most = edge.at_most().unwrap_or_else(|| edge.clone());
                if !holds(&most) || climbed(edge) {
                    return Verdict::Open;
                }
                if !holds(edge) || climbed(&most) {
                    assert!(!edge.because().is_empty());
                    verdict = Verdict::Undecided;
                }
            }
            verdict
        }
        fn curved(mut self, mesh: TriMesh, role: fn(&mut Self) -> &mut Vec<ObjectId>) -> Self {
            let name = id("curved");
            self.geometry = self
                .geometry
                .with_tessellated_mesh(name.clone(), mesh, 0.001);
            role(&mut self).push(name);
            self
        }
        fn unmeasured(
            mut self,
            bound: ([f64; 3], [f64; 3]),
            role: fn(&mut Self) -> &mut Vec<ObjectId>,
        ) -> Self {
            let name = id("unmeasured");
            self.geometry = self
                .geometry
                .with_unmeasured(name.clone(), "not meshed")
                .with_unmeasured_bound(name.clone(), bound.0, bound.1);
            role(&mut self).push(name);
            self
        }
    }

    /// A body no role admits, and one apart from every edge, leave nothing
    /// open, curved or unmeasured (#605).
    #[test]
    fn a_body_elsewhere_or_in_no_role_leaves_nothing_open() {
        let column = || boxes(&[[1.8, 1.8, 2.2, 2.2]], 3.0, 6.0);
        let mut other = Case::deck().railings(&SIDES);
        other.geometry = other
            .geometry
            .with_tessellated_mesh(id("column"), column(), 0.001)
            .with_unmeasured(id("lamp"), "no body");
        assert_eq!(other.verdict(), Verdict::Guarded);
        let railed = || Case::deck().railings(&SIDES);
        assert_eq!(
            railed()
                .curved(column(), |case| &mut case.barriers)
                .verdict(),
            Verdict::Guarded
        );
        let far = ([20.0, 20.0, 3.0], [21.0, 21.0, 4.0]);
        assert_eq!(
            railed()
                .unmeasured(far, |case| &mut case.barriers)
                .verdict(),
            Verdict::Guarded
        );
        let bare = || Case::deck().railings(&SIDES[..3]);
        assert_eq!(
            bare().unmeasured(far, |case| &mut case.barriers).verdict(),
            Verdict::Open
        );
    }

    /// An unmeasured railing leaves its own side open and no more; a curved
    /// one is judged within its deviation.
    #[test]
    fn a_railing_not_known_exactly_is_bracketed() {
        let bare = || Case::deck().railings(&SIDES[..3]);
        let west = ([0.0, 0.0, 3.0], [0.05, 4.0, 4.1]);
        assert_eq!(
            bare().unmeasured(west, |case| &mut case.barriers).verdict(),
            Verdict::Undecided
        );
        // Along half of it only, the rest is surely open.
        let half = ([0.0, 0.0, 3.0], [0.05, 2.0, 4.1]);
        assert_eq!(
            bare().unmeasured(half, |case| &mut case.barriers).verdict(),
            Verdict::Open
        );
        // Too low wherever in its box it is.
        let low = ([0.0, 0.0, 3.0], [0.05, 4.0, 3.5]);
        assert_eq!(
            bare().unmeasured(low, |case| &mut case.barriers).verdict(),
            Verdict::Open
        );
        for (top, verdict) in [
            (4.1, Verdict::Guarded),
            (3.9, Verdict::Undecided),
            (3.8, Verdict::Open),
        ] {
            let rail = boxes(&[WEST], 3.0, top);
            assert_eq!(
                bare().curved(rail, |case| &mut case.barriers).verdict(),
                verdict,
                "{top}"
            );
        }
    }

    /// A landing or something to climb that is not known exactly leaves
    /// open what it could change.
    #[test]
    fn landings_and_climbing_aids_not_known_exactly_are_bracketed() {
        let deck = || Case::over(boxes(&[[0.0, 0.0, 4.0, 4.0]], 2.8, 3.0));
        let ground = |low: f64, high: f64| ([-10.0, -10.0, low], [14.0, 14.0, high]);
        assert_eq!(
            deck()
                .unmeasured(ground(1.0, 2.9), |case| &mut case.landings)
                .verdict(),
            Verdict::Undecided
        );
        assert_eq!(
            deck()
                .unmeasured(ground(0.0, 1.5), |case| &mut case.landings)
                .verdict(),
            Verdict::Open
        );
        let curved = |top: f64| boxes(&[[-10.0, -10.0, 14.0, 14.0]], top - 0.2, top);
        assert_eq!(
            deck()
                .curved(curved(2.5), |case| &mut case.landings)
                .verdict(),
            Verdict::Guarded
        );
        assert_eq!(
            deck()
                .curved(curved(1.5), |case| &mut case.landings)
                .verdict(),
            Verdict::Open
        );
        let crate_at = |z: f64| ([0.2, 1.0, z], [0.6, 1.4, z + 0.4]);
        let railed = || Case::deck().railings(&SIDES);
        assert_eq!(
            railed()
                .unmeasured(crate_at(3.0), |case| &mut case.climbables)
                .verdict(),
            Verdict::Undecided
        );
        assert_eq!(
            railed()
                .unmeasured(crate_at(3.7), |case| &mut case.climbables)
                .verdict(),
            Verdict::Guarded
        );
    }

    /// A surface with a curved side is judged as its outline may lie.
    #[test]
    fn a_curved_surface_is_judged_within_its_deviation() {
        let deck = |sides: &[[f64; 4]]| {
            let mut case = Case::deck();
            case.geometry = AxiolidGeometry::new().with_tessellated_mesh(
                id("deck"),
                boxes(&[[0.0, 0.0, 4.0, 4.0]], 2.8, 3.0),
                0.001,
            );
            case.landings.clear();
            case.railings(sides)
        };
        assert_eq!(deck(&SIDES).verdict(), Verdict::Guarded);
        assert_eq!(deck(&SIDES[..3]).verdict(), Verdict::Open);
    }

    #[test]
    fn a_deck_is_guarded_by_railings_on_every_side_only() {
        assert!(Case::deck().railings(&SIDES).guarded());
        assert!(!Case::deck().guarded());
        for index in 0..4 {
            assert!(
                !Case::deck().railings(&SIDES[index..=index]).guarded(),
                "only {index}"
            );
            let mut others = SIDES.to_vec();
            others.remove(index);
            assert!(!Case::deck().railings(&others).guarded(), "all but {index}");
            // The same three as one body.
            assert!(
                !Case::deck().barrier(boxes(&others, 3.0, 4.1)).guarded(),
                "one body {index}"
            );
        }
    }

    /// Where the outline starts, and points along a straight side, change
    /// nothing.
    #[test]
    fn the_outline_may_start_and_be_divided_anywhere() {
        let corners = [
            [0.0, 0.0],
            [2.0, 0.0],
            [4.0, 0.0],
            [4.0, 4.0],
            [1.0, 4.0],
            [0.0, 4.0],
        ];
        for start in 0..corners.len() {
            let mut outline = corners;
            outline.rotate_left(start);
            let deck = || Case::over(prism(&[&outline], 2.8, 3.0)).ground();
            assert!(deck().railings(&SIDES).guarded(), "start {start}");
            for index in 0..4 {
                let mut others = SIDES.to_vec();
                others.remove(index);
                assert!(
                    !deck().railings(&others).guarded(),
                    "start {start} side {index}"
                );
            }
            let corner = boxes(&[[0.0, 0.0, 0.3, 0.05], [0.0, 0.0, 0.05, 0.3]], 3.0, 4.1);
            assert!(
                !deck().railings(&[NORTH]).barrier(corner).guarded(),
                "start {start}"
            );
        }
    }

    #[test]
    fn a_body_guards_where_it_stands_as_high_as_it_is_there() {
        let three = [SOUTH, EAST, WEST];
        let gap = boxes(&[[0.0, 3.95, 1.0, 4.0], [3.0, 3.95, 4.0, 4.0]], 3.0, 4.1);
        assert!(!Case::deck().railings(&three).barrier(gap).guarded());
        // One body, half of it 0.4 m high.
        let joined = both(
            &boxes(&[[0.0, 3.95, 2.0, 4.0]], 3.0, 4.1),
            &boxes(&[[2.0, 3.95, 4.0, 4.0]], 3.0, 3.4),
        );
        assert!(!Case::deck().railings(&three).barrier(joined).guarded());
    }

    #[test]
    fn an_opening_is_guarded_by_what_stands_around_it() {
        assert!(!Case::holed().railings(&SIDES).guarded());
        let around = [
            [1.0, 0.95, 3.0, 1.0],
            [1.0, 2.0, 3.0, 2.05],
            [0.95, 1.0, 1.0, 2.0],
            [3.0, 1.0, 3.05, 2.0],
        ];
        assert!(Case::holed().railings(&SIDES).railings(&around).guarded());
        // A stair arriving at the opening's east side: its sides stay open.
        let stair = || flight(1.0, 3.0, 1.0, 2.0);
        assert!(!Case::holed().railings(&SIDES).landing(stair()).guarded());
        // With railings on the other three it needs none where it arrives.
        let rest = &around[..3];
        assert!(
            Case::holed()
                .railings(&SIDES)
                .railings(rest)
                .landing(stair())
                .guarded()
        );
        assert!(!Case::holed().railings(&SIDES).railings(rest).guarded());
    }

    /// An opening no wider than the landing gap is stepped across.
    #[test]
    fn a_narrow_opening_needs_no_guard() {
        let around = |x: f64| {
            boxes(
                &[
                    [0.0, 0.0, 4.0, 1.0],
                    [0.0, 1.0 + x, 4.0, 4.0],
                    [0.0, 1.0, 1.0, 1.0 + x],
                    [1.0 + x, 1.0, 4.0, 1.0 + x],
                ],
                2.8,
                3.0,
            )
        };
        assert!(Case::over(around(0.2)).ground().railings(&SIDES).guarded());
        assert!(!Case::over(around(0.8)).ground().railings(&SIDES).guarded());
    }

    #[test]
    fn a_stair_in_a_notch_leaves_the_notch_open() {
        let notched = boxes(
            &[
                [0.0, 1.0, 4.0, 4.0],
                [0.0, 0.0, 1.0, 1.0],
                [3.0, 0.0, 4.0, 1.0],
            ],
            2.8,
            3.0,
        );
        let front = [[0.0, 0.0, 1.0, 0.05], [3.0, 0.0, 4.0, 0.05]];
        assert!(
            !Case::over(notched)
                .ground()
                .railings(&[EAST, NORTH, WEST])
                .railings(&front)
                .landing(flight(1.0, 3.0, 0.0, 1.0))
                .guarded()
        );
    }

    /// A body reaches an edge with its faces, however far its corners are.
    #[test]
    fn long_bodies_are_seen_beside_an_edge() {
        let walls = [
            [-10.0, 0.0, 14.0, 0.2],
            [-10.0, 3.8, 14.0, 4.0],
            [0.0, -10.0, 0.2, 14.0],
            [3.8, -10.0, 4.0, 14.0],
        ];
        let deck = || Case::over(boxes(&[[0.0, 0.0, 4.0, 4.0]], 2.8, 3.0));
        assert!(
            walls
                .iter()
                .fold(deck().ground(), |c, w| c.barrier(boxes(&[*w], 3.0, 5.8)))
                .guarded()
        );
        let wide = [-10.0, -10.0, 14.0, 14.0];
        assert!(deck().landing(boxes(&[wide], 2.3, 2.5)).guarded());
        assert!(!deck().landing(boxes(&[wide], 1.7, 1.9)).guarded());
        // 3 m below at the edge, 0.5 m below six metres away.
        let high = both(
            &boxes(&[wide], -0.2, 0.0),
            &boxes(&[[-10.0, 10.0, 14.0, 14.0]], 0.0, 2.5),
        );
        assert!(!deck().landing(high).guarded());
    }

    /// Ground as deep as a step is no landing where it falls away behind.
    #[test]
    fn a_ledge_is_as_wide_as_it_runs_on() {
        let deck = || Case::over(boxes(&[[0.0, 0.0, 4.0, 4.0]], 2.8, 3.0));
        let around = |w: f64| boxes(&[[-w, -w, 4.0 + w, 4.0 + w]], 2.3, 2.5);
        assert!(deck().landing(around(0.6)).guarded());
        assert!(!deck().landing(around(0.4)).guarded());
    }

    /// The slab next door, level or two centimetres higher, is walked onto.
    #[test]
    fn a_neighbouring_slab_guards_the_shared_edge() {
        for rise in [-0.02, 0.0, 0.02] {
            let next = boxes(&[[4.0, 0.0, 8.0, 4.0]], 2.8 + rise, 3.0 + rise);
            let case = || Case::deck().landing(next.clone());
            assert!(case().railings(&[SOUTH, NORTH, WEST]).guarded(), "{rise}");
            assert!(!case().railings(&[SOUTH, WEST]).guarded(), "{rise}");
        }
        // The slab a storey up is not.
        let above = boxes(&[[0.0, 0.0, 4.0, 4.0]], 5.8, 6.0);
        assert!(!Case::deck().landing(above).guarded());
    }

    /// What stands only overhead guards nothing (#606): the walls of the
    /// storey above, or a lintel over an opening down to the floor.
    #[test]
    fn a_barrier_reaches_down_to_the_walking_level() {
        let above = |z: f64| {
            SIDES.iter().fold(Case::deck(), |case, side| {
                case.barrier(boxes(&[*side], z, z + 2.8))
            })
        };
        assert!(above(3.0).guarded());
        assert!(!above(6.0).guarded());
        let jambs = [[0.0, 3.95, 1.0, 4.0], [3.0, 3.95, 4.0, 4.0]];
        let north = both(
            &boxes(&jambs, 3.0, 5.8),
            &boxes(&[[1.0, 3.95, 3.0, 4.0]], 5.1, 5.8),
        );
        assert!(
            !Case::deck()
                .railings(&[SOUTH, EAST, WEST])
                .barrier(north)
                .guarded()
        );
        // A window in the wall, from 1 m up.
        let sill = both(
            &boxes(&jambs, 3.0, 5.8),
            &both(
                &boxes(&[[1.0, 3.95, 3.0, 4.0]], 3.0, 4.0),
                &boxes(&[[1.0, 3.95, 3.0, 4.0]], 5.1, 5.8),
            ),
        );
        assert!(
            Case::deck()
                .railings(&[SOUTH, EAST, WEST])
                .barrier(sill)
                .opening(0.5)
                .guarded()
        );
    }

    /// A railing's openings are measured from the floor up, and what stands
    /// on a parapet counts with it.
    #[test]
    fn a_barrier_is_closed_across_no_wider_opening_than_allowed() {
        // Rails 0.1 m thick, from 0.1 m up, 0.4 m apart, to 1.1 m.
        let rails = |side: [f64; 4]| {
            [3.1, 3.6]
                .into_iter()
                .fold(boxes(&[side], 4.0, 4.1), |body, z| {
                    both(&body, &boxes(&[side], z, z + 0.1))
                })
        };
        let deck = |opening: f64| {
            SIDES
                .iter()
                .fold(Case::deck(), |case, side| case.barrier(rails(*side)))
                .opening(opening)
        };
        assert!(deck(0.41).guarded());
        assert!(!deck(0.3).guarded());
        let on = |parapet: bool| {
            SIDES.iter().fold(Case::deck().opening(0.12), |case, side| {
                let case = case.barrier(boxes(&[*side], 3.5, 4.1));
                if parapet {
                    case.barrier(boxes(&[*side], 3.0, 3.5))
                } else {
                    case
                }
            })
        };
        assert!(on(true).guarded());
        assert!(!on(false).guarded());
    }

    /// Bars side by side close the openings between them within the gap; a
    /// long wall's upright faces, split along their diagonals, have none.
    #[test]
    fn upright_faces_and_bars_leave_no_opening() {
        let mut bars = Vec::new();
        for step in 0..=33 {
            let at = f64::from(step) * 0.12;
            bars.push([at, 0.0, at + 0.02, 0.02]);
            bars.push([at, 3.98, at + 0.02, 4.0]);
            bars.push([0.0, at, 0.02, at + 0.02]);
            bars.push([3.98, at, 4.0, at + 0.02]);
        }
        assert!(
            Case::deck()
                .barrier(boxes(&bars, 3.0, 4.1))
                .opening(0.12)
                .guarded()
        );
        let long = [
            [-10.0, 0.0, 14.0, 0.2],
            [-10.0, 3.8, 14.0, 4.0],
            [0.0, -10.0, 0.2, 14.0],
            [3.8, -10.0, 4.0, 14.0],
        ];
        assert!(
            long.iter()
                .fold(Case::deck(), |case, wall| case.barrier(boxes(
                    &[*wall],
                    3.0,
                    5.8
                )))
                .opening(0.0)
                .guarded()
        );
    }
}

/// Where the edges of a turned and moved deck lie (#621).
mod places {
    use super::*;

    const DECK: [[f64; 2]; 6] = [
        [0.0, 0.0],
        [6.0, 0.0],
        [6.0, 4.0],
        [2.0, 4.0],
        [2.0, 3.0],
        [0.0, 3.0],
    ];
    const TURNS: [f64; 5] = [0.0, 0.3, 1.0, std::f64::consts::FRAC_PI_2, 3.9];

    fn turned([x, y]: [f64; 2], turn: f64) -> [f64; 2] {
        let (sin, cos) = turn.sin_cos();
        [x * cos - y * sin + 7.0, x * sin + y * cos - 11.0]
    }

    /// Upright prisms over the rectangles `rects`, turned, their triangles
    /// in the other order and their points numbered anew where `again`.
    fn prisms(rects: &[[f64; 4]], (z0, z1): (f64, f64), turn: f64, again: bool) -> TriMesh {
        let mut triangles: Vec<[[f64; 3]; 3]> = Vec::new();
        for [x0, y0, x1, y1] in rects {
            let ring = [[*x0, *y0], [*x1, *y0], [*x1, *y1], [*x0, *y1]].map(|at| turned(at, turn));
            let at = |index: usize, z: f64| [ring[index % 4][0], ring[index % 4][1], z];
            for first in [0, 2] {
                triangles.push([at(first, z1), at(first + 1, z1), at(first + 2, z1)]);
                triangles.push([at(first, z0), at(first + 2, z0), at(first + 1, z0)]);
            }
            for side in 0..4 {
                triangles.push([at(side, z0), at(side + 1, z0), at(side + 1, z1)]);
                triangles.push([at(side, z0), at(side + 1, z1), at(side, z1)]);
            }
        }
        if again {
            triangles.reverse();
            for triangle in &mut triangles {
                triangle.rotate_left(1);
            }
        }
        let points: Vec<Point3> = triangles
            .iter()
            .flatten()
            .map(|[x, y, z]| Point3::new(*x, *y, *z))
            .collect();
        let count = u32::try_from(points.len()).unwrap();
        TriMesh::new(points, (0..count).collect())
    }

    /// `DECK` as rectangles.
    const PARTS: [[f64; 4]; 2] = [[0.0, 0.0, 6.0, 3.0], [2.0, 3.0, 6.0, 4.0]];

    type Found = ([[f64; 2]; 2], (f64, f64), usize);

    fn measured(geometry: AxiolidGeometry, corner: Option<f64>) -> Vec<Found> {
        let mut search = GuardSearch::try_new(0.3, 0.1)
            .unwrap()
            .with_surfaces(vec![id("deck")])
            .with_landing_candidates(Vec::new());
        if let Some(corner) = corner {
            search = search.with_corner(corner);
        }
        AxiolidGuardService::new(geometry, source())
            .measure_guard_edges(search)
            .unwrap()
            .edges()
            .iter()
            .map(|edge| {
                let place = edge.place().unwrap();
                assert_eq!(place.level(), (3.0, 3.0));
                assert!(place.within_metres().abs() < 1e-12);
                (place.ends(), place.length(), edge.barriers().len())
            })
            .collect()
    }

    fn near(a: [f64; 2], b: [f64; 2]) -> bool {
        (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-9
    }

    /// A reach is met with a slack of a nanometre.
    fn close(a: [f64; 2], b: [f64; 2]) -> bool {
        (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-6
    }

    #[test]
    fn an_edge_starts_and_ends_at_its_corners_however_the_deck_is_turned() {
        for turn in TURNS {
            for again in [false, true] {
                let geometry = AxiolidGeometry::new()
                    .with_mesh(id("deck"), prisms(&PARTS, (2.8, 3.0), turn, again));
                let edges = measured(geometry, Some(0.5));
                assert_eq!(edges.len(), DECK.len(), "{turn}: {edges:?}");
                for index in 0..DECK.len() {
                    let ends = [DECK[index], DECK[(index + 1) % DECK.len()]];
                    let long = (ends[1][0] - ends[0][0]).hypot(ends[1][1] - ends[0][1]);
                    let ends = ends.map(|at| turned(at, turn));
                    assert!(
                        edges.iter().any(|(found, length, _)| {
                            near(found[0], ends[0])
                                && near(found[1], ends[1])
                                && (length.0 - long).abs() < 1e-9
                                && (length.1 - long).abs() < 1e-9
                        }),
                        "{turn}, {index}: {edges:?}"
                    );
                }
            }
        }
    }

    /// A railing along part of a side ends the edge where it is no longer
    /// within the search's reach.
    #[test]
    fn an_edge_ends_where_something_begins_to_stand() {
        for turn in TURNS {
            let geometry = AxiolidGeometry::new()
                .with_mesh(id("deck"), prisms(&PARTS, (2.8, 3.0), turn, false))
                .with_mesh(
                    id("railing"),
                    prisms(&[[3.0, -0.05, 5.0, 0.0]], (3.0, 4.1), turn, false),
                );
            let edges = measured(geometry, Some(0.5));
            assert_eq!(edges.len(), DECK.len() + 2, "{turn}: {edges:?}");
            let guarded: Vec<_> = edges.iter().filter(|edge| edge.2 > 0).collect();
            assert_eq!(guarded.len(), 1);
            let (ends, length, _) = guarded[0];
            assert!(close(ends[0], turned([2.7, 0.0], turn)), "{turn}: {ends:?}");
            assert!(close(ends[1], turned([5.3, 0.0], turn)), "{turn}: {ends:?}");
            assert!((length.0 - 2.6).abs() < 1e-6 && (length.1 - 2.6).abs() < 1e-6);
        }
    }

    /// Without a corner the edges are those there always were: one all
    /// around, starting and ending at one point.
    #[test]
    fn an_edge_runs_on_around_corners_where_none_is_stated() {
        let geometry =
            AxiolidGeometry::new().with_mesh(id("deck"), prisms(&PARTS, (2.8, 3.0), 0.3, false));
        let edges = measured(geometry, None);
        assert_eq!(edges.len(), 1);
        let (ends, length, _) = edges[0];
        assert!(close(ends[0], ends[1]));
        assert!((length.0 - 20.0).abs() < 1e-9 && (length.1 - 20.0).abs() < 1e-9);
    }

    /// An outline without a corner starts at its westernmost point whatever
    /// point it is listed from, and a deck known within a deviation says how
    /// far its edge may lie from where it is stated.
    #[test]
    fn a_round_deck_starts_at_one_point_and_is_as_long_as_it_may_be() {
        let ring: Vec<[f64; 2]> = (0..64)
            .map(|index| {
                let angle = std::f64::consts::TAU * f64::from(index) / 64.0;
                [2.0 * angle.cos(), 2.0 * angle.sin()]
            })
            .collect();
        let off = 2.0 * (1.0 - (std::f64::consts::PI / 64.0).cos()) + 1e-9;
        for start in [0, 7, 40] {
            let at = |index: usize| ring[(index + start) % 64];
            let mut points = Vec::new();
            for index in 1..63 {
                for [x, y] in [at(0), at(index), at(index + 1)] {
                    points.push(Point3::new(x, y, 3.0));
                }
            }
            let count = u32::try_from(points.len()).unwrap();
            let mesh = TriMesh::new(points, (0..count).collect());
            let geometry = AxiolidGeometry::new().with_tessellated_mesh(id("deck"), mesh, off);
            let evidence = AxiolidGuardService::new(geometry, source())
                .measure_guard_edges(
                    GuardSearch::try_new(0.3, 0.1)
                        .unwrap()
                        .with_surfaces(vec![id("deck")])
                        .with_corner(0.5),
                )
                .unwrap();
            assert_eq!(evidence.edges().len(), 1);
            let place = evidence.edges()[0].place().unwrap();
            assert!(near(place.ends()[0], [-2.0, 0.0]) && near(place.ends()[1], [-2.0, 0.0]));
            assert!((place.within_metres() - off).abs() < 1e-12);
            let round = std::f64::consts::TAU * 2.0;
            assert!(place.length().0 <= round && round <= place.length().1);
        }
    }
}

/// `mesh`, every point raised by `slope` for each metre along x.
fn rising(mut mesh: TriMesh, slope: f64) -> TriMesh {
    for point in &mut mesh.positions {
        point.z += slope * point.x;
    }
    mesh
}

/// `mesh` turned by `turn` about the origin and moved to `at`, and points
/// alike.
fn carried(point: [f64; 3], (turn, at): (f64, [f64; 3])) -> [f64; 3] {
    let (sin, cos) = turn.sin_cos();
    let [x, y, z] = point;
    [
        x * cos - y * sin + at[0],
        x * sin + y * cos + at[1],
        z + at[2],
    ]
}

/// #678: along a side rising 0.6 m a metre, a rail parallel to it, a level
/// parapet and a level floor are each measured straight beside it, wherever
/// the flight stands and whatever way it runs.
#[test]
fn a_sloping_side_measures_heights_above_its_own_line() {
    for place in [
        (0.0, [0.0; 3]),
        (0.7, [820.0, -310.0, 12.0]),
        (3.9, [-55.0, 7.5, -3.0]),
    ] {
        let there = |mut mesh: TriMesh| {
            for point in &mut mesh.positions {
                let [x, y, z] = carried([point.x, point.y, point.z], place);
                *point = Point3::new(x, y, z);
            }
            mesh
        };
        let geometry = AxiolidGeometry::new()
            .with_mesh(
                id("flight"),
                there(rising(body(0.0, 3.0, 0.0, 1.2, 0.0, 0.2), 0.6)),
            )
            // Along the first two thirds, its top 0.9 m above the line.
            .with_mesh(
                id("rail"),
                there(rising(body(0.0, 2.0, -0.05, 0.0, 1.0, 1.1), 0.6)),
            )
            // Along the last third, level at 3 m.
            .with_mesh(id("parapet"), there(body(2.0, 3.0, -0.05, 0.0, 0.0, 3.0)))
            .with_mesh(id("floor"), there(body(-1.0, 4.0, -3.0, 0.0, -0.2, 0.0)));
        let service = AxiolidGuardService::new(geometry, source());
        let side = |y: f64| {
            let points = [[0.0, y, 0.2], [1.5, y, 1.1], [3.0, y, 2.0]];
            GuardSide::try_new(
                id("flight"),
                points.map(|point| carried(point, place)).to_vec(),
                0.0,
            )
            .unwrap()
        };
        let search = GuardSearch::try_new(0.3, 0.1)
            .unwrap()
            .with_reaches(vec![0.1, 0.3])
            .with_barrier_candidates(vec![id("rail"), id("parapet")])
            .with_landing_candidates(vec![id("floor")]);
        let evidence = service
            .measure_guard_sides(&search, &[side(0.0), side(1.2)])
            .unwrap();
        let [open, far] = [&evidence.edges()[0], &evidence.edges()[1]];
        assert!(far.barriers().is_empty() && far.landings().is_empty());
        assert!((GuardEdge::covered_fraction(open.barriers(), 0.1) - 1.0).abs() < 1e-6);
        let of = |name: &str, all: &[GuardCandidate]| -> Vec<GuardCandidate> {
            all.iter()
                .filter(|found| found.element() == &id(name))
                .cloned()
                .collect()
        };
        let least = |all: &[GuardCandidate]| {
            all.iter()
                .map(GuardCandidate::top_offset_metres)
                .fold(f64::INFINITY, f64::min)
        };
        let rail = of("rail", open.barriers());
        assert!((least(&rail) - 0.9).abs() < 1e-6, "{rail:?}");
        let covered = GuardEdge::covered_fraction(&rail, 0.1);
        // It reaches a gap beyond its end.
        assert!(covered > 0.66 && covered < 0.71, "{covered}");
        // The parapet is lowest where the line is highest.
        let parapet = of("parapet", open.barriers());
        assert!((least(&parapet) - 1.0).abs() < 1e-6, "{parapet:?}");
        // The floor lies deepest below the top of the flight.
        let fall = -least(&of("floor", open.landings()));
        assert!((fall - 2.0).abs() < 1e-6, "{fall}");
    }
}

/// A side its flight states only within a bound leaves heights between what
/// surely stands there and what may.
#[test]
fn a_side_known_within_a_bound_leaves_its_rail_an_interval() {
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("flight"), body(0.0, 3.0, 0.0, 1.2, 0.0, 0.2))
        .with_mesh(
            id("rail"),
            rising(body(0.0, 3.0, -0.05, 0.0, 1.0, 1.1), 0.6),
        );
    let side = GuardSide::try_new(id("flight"), vec![[0.0, 0.0, 0.2], [3.0, 0.0, 2.0]], 0.01);
    let search = GuardSearch::try_new(0.3, 0.1)
        .unwrap()
        .with_reaches(vec![0.1]);
    let evidence = AxiolidGuardService::new(geometry, source())
        .measure_guard_sides(&search, &[side.unwrap()])
        .unwrap();
    let edge = &evidence.edges()[0];
    let height = |edge: &GuardEdge| {
        edge.barriers()
            .iter()
            .map(GuardCandidate::top_offset_metres)
            .fold(f64::NEG_INFINITY, f64::max)
    };
    let most = edge.at_most().expect("open");
    assert!(height(edge) < 0.9 && height(&most) > 0.9, "{edge:?}");
    assert_eq!(edge.because(), [id("flight")]);
}
