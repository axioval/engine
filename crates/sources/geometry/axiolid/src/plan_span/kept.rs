//! What a span reads of one footprint, as a derivation of the check's store
//! (ADR 0006): its hull and, where asked, its centre. An exit is in as many
//! pairs as there are other exits, in every space reaching it, and each
//! took a union of its triangles (#515).

use std::any::TypeId;
use std::sync::Arc;

use axioval_engine::{
    DerivationError, DerivationKind, DerivationStore, DerivationVersion, Inputs, PlanSpanError,
    PlanSpanServiceHandle, Precision,
};
use axioval_ir::ObjectId;

use super::{AxiolidPlanSpanService, Point};
use crate::derivations::{self, AXIOLID_CORE, AXIOLID_MESH, AXIOLID_OVERLAY, OverGeometry};
use crate::geometry::AxiolidGeometry;
use crate::plan_area::AxiolidPlanAreaService;

/// What spans read of a footprint.
#[derive(Debug)]
pub(crate) struct Shape {
    /// The footprint's convex hull, or why it has none.
    pub(crate) hull: Result<Vec<Point>, PlanSpanError>,
    pub(crate) deviation: f64,
    /// The centroid and how far the true one may lie from it, where asked.
    centre: Option<Result<(Point, f64), PlanSpanError>>,
}

impl Shape {
    pub(crate) fn centre(&self) -> Result<(Point, f64), PlanSpanError> {
        self.centre
            .clone()
            .unwrap_or(Err(PlanSpanError::InvalidMeasurement))
    }
}

/// Everything a shape is measured from (#439): the geometry (by identity:
/// its meshes, groups and deviations), the object, whether the centre is
/// measured, and the precision class (#438); the kind's version
/// ([`PlanShapes::VERSION`]) beside it. The footprint is
/// [`AxiolidPlanSpanService::footprint`]'s, about the geometry's own origin
/// and of material alone: corners rounded apart are settled there, and what
/// that leaves open is in [`Shape::deviation`]. A shape about another
/// origin, or of a void, would need either in the key. The overlay is
/// exact, so every reader asks Exact.
#[derive(Clone, PartialEq, Eq, Hash)]
pub(crate) struct ShapeKey {
    pub(crate) geometry: OverGeometry,
    pub(crate) object: ObjectId,
    pub(crate) centred: bool,
    pub(crate) precision: Precision,
}

impl ShapeKey {
    pub(crate) fn new(geometry: &AxiolidGeometry, object: &ObjectId, centred: bool) -> Self {
        Self {
            geometry: OverGeometry(geometry.clone()),
            object: object.clone(),
            centred,
            precision: Precision::Exact,
        }
    }

    fn measure(&self) -> Result<Arc<Shape>, PlanSpanError> {
        let service =
            AxiolidPlanSpanService::new(self.geometry.0.clone(), self.object.source.clone());
        let footprint = service.footprint(&self.object)?;
        let hull = AxiolidPlanSpanService::hull(&self.object, &footprint);
        let centre = match (&hull, self.centred) {
            (Ok(hull), true) => Some(AxiolidPlanSpanService::centre(
                &self.object,
                &footprint,
                hull,
            )),
            _ => None,
        };
        Ok(Arc::new(Shape {
            hull,
            deviation: footprint.deviation,
            centre,
        }))
    }
}

/// The derivation kind of the shapes spans read.
pub(crate) struct PlanShapes;

impl DerivationKind for PlanShapes {
    const NAME: &'static str = "plan shape";
    /// Bumped whenever the same key could measure another shape: the
    /// footprint, the hull or the overlay changing what they return.
    const VERSION: DerivationVersion =
        DerivationVersion::new(1, &[AXIOLID_CORE, AXIOLID_MESH, AXIOLID_OVERLAY]);
    type Key = ShapeKey;
    /// A footprint that cannot be measured is refused alike for every pair.
    type Value = Result<Arc<Shape>, PlanSpanError>;

    fn build(key: &ShapeKey, _: &Inputs<'_>) -> Result<Self::Value, DerivationError> {
        Ok(key.measure())
    }

    fn precision(key: &ShapeKey) -> Option<Precision> {
        Some(key.precision)
    }

    fn size_hint(value: &Self::Value) -> Option<usize> {
        let corners = value
            .as_ref()
            .ok()
            .and_then(|shape| shape.hull.as_ref().ok())
            .map_or(0, Vec::len);
        Some(std::mem::size_of::<Shape>() + corners * std::mem::size_of::<Point>())
    }

    fn keep_bytes() -> Option<u64> {
        Some(derivations::keep_bytes())
    }

    fn read_through() -> Option<Vec<TypeId>> {
        Some(vec![TypeId::of::<PlanSpanServiceHandle>()])
    }
}

/// `object`'s shape over the geometry of `footprints`: the check's, built
/// once for every pair, rule and thread reading it; outside a check, built
/// for this read alone.
pub(crate) fn shape(
    footprints: &AxiolidPlanAreaService,
    object: &ObjectId,
    centred: bool,
) -> Result<Arc<Shape>, PlanSpanError> {
    DerivationStore::derive_current::<PlanShapes>(&ShapeKey::new(
        footprints.geometry(),
        object,
        centred,
    ))
    .map_err(|error| PlanSpanError::Unavailable(error.to_string()))?
    .as_ref()
    .clone()
}

#[cfg(test)]
mod tests {
    use super::*;
    use axiolid_core::Point3;
    use axiolid_mesh::TriMesh;
    use axioval_engine::{KeyCompleteness, PlanSpan, PlanSpanService};
    use axioval_ir::SourceId;

    fn source() -> SourceId {
        SourceId::new("cad", "m").unwrap()
    }

    fn id(local: &str) -> ObjectId {
        ObjectId::new(source(), local).unwrap()
    }

    /// A horizontal sheet from `min` to `max`.
    fn sheet(min: [f64; 2], max: [f64; 2]) -> TriMesh {
        TriMesh::new(
            vec![
                Point3::new(min[0], min[1], 0.0),
                Point3::new(max[0], min[1], 0.0),
                Point3::new(max[0], max[1], 0.0),
                Point3::new(min[0], max[1], 0.0),
            ],
            vec![0, 1, 2, 0, 2, 3],
        )
    }

    fn geometry(width: f64) -> AxiolidGeometry {
        AxiolidGeometry::new()
            .with_mesh(id("a"), sheet([0.0, 0.0], [width, 1.0]))
            .with_mesh(id("b"), sheet([4.0, 0.0], [5.0, 2.0]))
            .with_mesh(id("c"), sheet([0.0, 7.0], [1.0, 8.0]))
            .with_no_body(id("none"))
    }

    fn fingerprint(value: &Result<Arc<Shape>, PlanSpanError>) -> String {
        format!("{value:?}")
    }

    /// Every input a shape is measured from is in its key (#439).
    #[test]
    fn changing_any_input_of_a_plan_shape_changes_its_key() {
        let (one, wider) = (geometry(1.0), geometry(2.0));
        let base = ShapeKey::new(&one, &id("a"), true);
        KeyCompleteness::<PlanShapes, _>::new(base.clone(), fingerprint)
            .same("the same inputs", ShapeKey::new(&one, &id("a"), true))
            .changes_value("the geometry", ShapeKey::new(&wider, &id("a"), true))
            .changes_value("the object", ShapeKey::new(&one, &id("b"), true))
            .changes_value("the centre", ShapeKey::new(&one, &id("a"), false))
            .precision(
                "the precision class",
                ShapeKey {
                    precision: Precision::fast(1.0e-3),
                    ..base
                },
            )
            .check();
    }

    /// Each footprint is united once, however many pairs it is in, and
    /// every span reads the same kept as measured afresh.
    #[test]
    fn a_footprint_is_united_once_for_all_its_pairs() {
        let service = AxiolidPlanSpanService::new(geometry(1.0), source());
        let measure = || {
            let mut out = Vec::new();
            for between in [PlanSpan::Centres, PlanSpan::Farthest] {
                for (first, second) in [("a", "b"), ("a", "c"), ("b", "c"), ("a", "none")] {
                    out.push(service.measure_span(&id(first), &id(second), between));
                }
            }
            out.push(service.measure_diameter(&id("a")));
            out
        };
        let afresh = measure();
        assert!(afresh[3].is_err());
        let store = DerivationStore::new();
        let _entered = store.enter();
        assert_eq!(measure(), afresh);
        assert_eq!(measure(), afresh);
        let kept = store
            .statistics()
            .into_iter()
            .find(|kind| kind.kind == PlanShapes::NAME)
            .unwrap();
        // Four objects, with and without a centre.
        assert_eq!(kept.builds, 8, "{kept:?}");
    }
}
