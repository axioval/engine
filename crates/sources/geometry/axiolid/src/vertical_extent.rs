//! Bottom and top elevations of a registered mesh.
//!
//! ADR 0004: this module measures elevations; whether stacked slabs are
//! spaced correctly is a rule's decision.
//!
//! A planar mesh is the object's shape, so its lowest and highest points
//! measure exactly. A tessellated mesh lies within its declared chord
//! deviation `d` of the true surface, so each elevation is reported as the
//! interval `[z - d, z + d]` with approximate evidence, never as a point.
//!
//! The extent along any other direction projects the same positions onto
//! it; see [`VerticalExtentService::measure_directional_extent`] below.
//!
//! An object declared bodiless whose void the host registered (an opening,
//! [`AxiolidGeometry::with_void`]) is measured as the solid of its void for
//! both extents, its evidence noting `;void:<object>` on the vertical one:
//! an opening's height is its void's. Its thickness, faces and edges are
//! still refused as of an object with no body: they describe material.

use axiolid_core::{Point3, Tolerance};
use axiolid_mesh::{TriMesh, audit_mesh};
use axioval_engine::{
    DirectionalExtent, ElevationInterval, FaceEdges, FaceNormals, FacePieceSet, FacePieces,
    GeometryFidelity, MetricDirection, SurfaceFace, Thickness, VerticalExtent, VerticalExtentError,
    VerticalExtentService,
};
use axioval_ir::{Evidence, ObjectId};

use crate::adjacent_across;
use crate::geometry::{AxiolidGeometry, Triangle, triangles};

/// Mesh audit tolerance, as tight as the other services'.
const LINEAR_TOLERANCE: f64 = 1e-9;
const ANGULAR_TOLERANCE: f64 = 1e-9;

/// Measures vertical extents of registered meshes using Axiolid.
#[derive(Debug)]
pub struct AxiolidVerticalExtentService {
    geometry: AxiolidGeometry,
}

impl AxiolidVerticalExtentService {
    /// Creates a service over the supplied geometry.
    #[must_use]
    pub fn new(geometry: AxiolidGeometry) -> Self {
        Self { geometry }
    }
}

/// The triangles of a measurable mesh, and its chord deviation when it is
/// a tessellation.
struct Body {
    soup: Vec<Triangle>,
    tessellation: Option<f64>,
    /// Whether the mesh closes a volume, so its faces have an outside.
    closed: bool,
}

impl AxiolidVerticalExtentService {
    /// The object's body, or with `voids` the solid of a bodiless
    /// object's registered void ([`AxiolidGeometry::with_void`]).
    fn body(&self, object: &ObjectId, voids: bool) -> Result<Body, VerticalExtentError> {
        // A bodiless object has no bottom or top; an unmeasured one has
        // elevations nobody knows. Neither is zero.
        if self.geometry.has_no_body(object) {
            return match self.geometry.void(object).filter(|_| voids) {
                Some(Ok(mesh)) => {
                    let fidelity = self
                        .geometry
                        .void_fidelity(object)
                        .map_err(|_| VerticalExtentError::InvalidMeasurement)?;
                    Self::measurable(object, mesh, fidelity)
                }
                Some(Err(reason)) => Err(VerticalExtentError::Unavailable(message!(
                    "{object} has a void that was not measured: {reason}",
                    object,
                    reason
                ))),
                None => Err(VerticalExtentError::Unavailable(message!(
                    "{object} is declared to have no body",
                    object
                ))),
            };
        }
        if self.geometry.is_unmeasured(object) {
            return Err(VerticalExtentError::Unavailable(
                self.geometry.why_no_mesh(object),
            ));
        }
        let mesh = self
            .geometry
            .mesh(object)
            .ok_or_else(|| VerticalExtentError::UnknownObject(object.clone()))?;
        let fidelity = self
            .geometry
            .fidelity(object)
            .map_err(|_| VerticalExtentError::InvalidMeasurement)?;
        Self::measurable(object, mesh, fidelity)
    }

    /// A mesh's triangles, if it can be measured at all.
    fn measurable(
        object: &ObjectId,
        mesh: &TriMesh,
        fidelity: GeometryFidelity,
    ) -> Result<Body, VerticalExtentError> {
        let tolerance = Tolerance::new(LINEAR_TOLERANCE, ANGULAR_TOLERANCE)
            .map_err(|_| VerticalExtentError::Unavailable("invalid audit tolerance".into()))?;
        // Only positions a triangle uses belong to the body; a mesh with bad
        // indices or non-finite positions has no trustworthy extent.
        let soup = triangles(mesh);
        let health = audit_mesh(mesh, tolerance);
        if soup.is_empty() || !health.is_surface_usable() {
            return Err(VerticalExtentError::Unavailable(message!(
                "the mesh of {object} cannot be measured",
                object
            )));
        }
        // A tessellation is never exact, even with a zero declared deviation.
        let tessellation = (!fidelity.is_exact()).then(|| fidelity.deviation_metres());
        Ok(Body {
            soup,
            tessellation,
            closed: health.is_closed_two_manifold(),
        })
    }
}

/// The least and the greatest of some projections, each an interval.
type Ends = ((f64, f64), (f64, f64));

/// The ends of `points` along `axis`: the lowest and the highest
/// projection, each widened by its rounding.
fn ends(points: impl Iterator<Item = [f64; 3]>, axis: [f64; 3]) -> Ends {
    // A unit direction with one non-zero component is exactly a coordinate
    // axis: its products and sums are exact.
    let on_axis = axis.iter().filter(|component| **component != 0.0).count() == 1;
    // Each position's projection lies in `[p - r, p + r]`, so the lowest
    // lies in `[min(p - r), min(p + r)]` and the highest likewise.
    let mut lowest = (f64::INFINITY, f64::INFINITY);
    let mut highest = (f64::NEG_INFINITY, f64::NEG_INFINITY);
    for p in points {
        let terms = [p[0] * axis[0], p[1] * axis[1], p[2] * axis[2]];
        let projected = terms[0] + terms[1] + terms[2];
        // Three products and two sums: the result lies within 3u·Σ|terms|
        // of the exact dot product (u = ε/2); 2ε covers it and the rounding
        // of the bound itself.
        let rounding = if on_axis {
            0.0
        } else {
            2.0 * f64::EPSILON * terms.iter().map(|term| term.abs()).sum::<f64>()
        };
        let (low, high) = (projected - rounding, projected + rounding);
        lowest = (lowest.0.min(low), lowest.1.min(high));
        highest = (highest.0.max(low), highest.1.max(high));
    }
    (lowest, highest)
}

impl AxiolidVerticalExtentService {
    /// The ends along `axis` of an unmeasured body, where they need no
    /// shape of it (#526): it lies within a solid the host measured, and
    /// surely reaches some points of it
    /// ([`AxiolidGeometry::with_unmeasured_points`]). Its lowest point lies
    /// no lower than the solid's and no higher than the lowest of those, its
    /// highest likewise, each to within the solid's deviation. `None` unless
    /// the points reach as far as the solid both ways: anything less bounds
    /// the extent from above only, and is refused with the body's reason
    /// rather than given as a wide interval.
    fn uncut(&self, object: &ObjectId, axis: [f64; 3]) -> Option<Ends> {
        let (solid, points, deviation) = self.geometry.reached(object)?;
        let outer = ends(
            triangles(solid).iter().flatten().map(Point3::to_array),
            axis,
        );
        let inner = ends(points.iter().copied(), axis);
        let near = 2.0 * deviation + LINEAR_TOLERANCE;
        let reached = inner.0.1 - outer.0.0 <= near && outer.1.1 - inner.1.0 <= near;
        reached.then_some((
            (outer.0.0 - deviation, inner.0.1 + deviation),
            (inner.1.0 - deviation, outer.1.1 + deviation),
        ))
    }
}

/// Evidence of an extent read off the uncut body.
fn uncut_evidence(object: &ObjectId, locator: &str) -> Evidence {
    Evidence {
        source: object.source.clone(),
        locator: format!("{locator};uncut:{object}"),
        exact: false,
        witness: None,
        place: None,
    }
}

/// `[value - margin, value + margin]`, or the point `value` without a
/// margin. A margin is widened to at least one ulp-scale step so a widened
/// value is never a point, even for a declared zero deviation.
fn widened(value: f64, margin: Option<f64>) -> Result<ElevationInterval, VerticalExtentError> {
    match margin {
        None => ElevationInterval::exact(value),
        Some(margin) => {
            let margin = margin.max(f64::EPSILON * value.abs().max(1.0));
            ElevationInterval::try_new(value - margin, value + margin)
        }
    }
}

impl VerticalExtentService for AxiolidVerticalExtentService {
    fn measure_vertical_extent(
        &self,
        object: &ObjectId,
    ) -> Result<VerticalExtent, VerticalExtentError> {
        if let Some((bottom, top)) = self.uncut(object, [0.0, 0.0, 1.0]) {
            return VerticalExtent::try_new(
                object.clone(),
                ElevationInterval::try_new(bottom.0, bottom.1)?,
                ElevationInterval::try_new(top.0, top.1)?,
                uncut_evidence(object, &format!("vertical-extent:{object}")),
            );
        }
        let Body {
            soup, tessellation, ..
        } = self.body(object, true)?;
        let (bottom, top) =
            soup.iter()
                .flatten()
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), point| {
                    let z = point.to_array()[2];
                    (low.min(z), high.max(z))
                });
        let evidence = Evidence {
            source: object.source.clone(),
            locator: format!(
                "vertical-extent:{object}{}",
                self.geometry.body_note(&[object])
            ),
            exact: tessellation.is_none(),
            witness: None,
            place: None,
        };
        VerticalExtent::try_new(
            object.clone(),
            widened(bottom, tessellation)?,
            widened(top, tessellation)?,
            evidence,
        )
    }

    /// Positions are the used mesh positions projected onto `direction`.
    ///
    /// Along a coordinate axis the projection reads one coordinate, so a
    /// planar mesh measures exactly. Along any other direction each
    /// projection is a rounded dot product: it is widened by a bound on
    /// that rounding and reported as approximate, never as a point it
    /// cannot vouch for. A tessellation widens further by its chord
    /// deviation, since the true surface lies within it of the mesh.
    fn measure_directional_extent(
        &self,
        object: &ObjectId,
        direction: MetricDirection,
    ) -> Result<DirectionalExtent, VerticalExtentError> {
        let axis = direction.components();
        let located = format!(
            "directional-extent:{object}:[{},{},{}]",
            axis[0], axis[1], axis[2]
        );
        if let Some((lowest, highest)) = self.uncut(object, axis) {
            return DirectionalExtent::try_new(
                object.clone(),
                direction,
                ElevationInterval::try_new(lowest.0, lowest.1)?,
                ElevationInterval::try_new(highest.0, highest.1)?,
                uncut_evidence(object, &located),
            );
        }
        let Body {
            soup, tessellation, ..
        } = self.body(object, true)?;
        let on_axis = axis.iter().filter(|component| **component != 0.0).count() == 1;
        let (lowest, highest) = ends(soup.iter().flatten().map(Point3::to_array), axis);
        let margin = match (tessellation, on_axis) {
            (None, true) => None,
            (deviation, _) => Some(deviation.unwrap_or(0.0)),
        };
        let widen = |(low, high): (f64, f64)| match margin {
            None => ElevationInterval::exact(low),
            Some(margin) => {
                // Never a point, even with no deviation and no rounding.
                let margin = margin.max(f64::EPSILON * low.abs().max(high.abs()).max(1.0));
                ElevationInterval::try_new(low - margin, high + margin)
            }
        };
        let evidence = Evidence {
            source: object.source.clone(),
            locator: located,
            exact: margin.is_none(),
            witness: None,
            place: None,
        };
        DirectionalExtent::try_new(
            object.clone(),
            direction,
            widen(lowest)?,
            widen(highest)?,
            evidence,
        )
    }

    /// The least and greatest length inside the body of a line along
    /// `direction`, between the faces looking along it and back.
    fn measure_thickness(
        &self,
        object: &ObjectId,
        direction: MetricDirection,
    ) -> Result<Thickness, VerticalExtentError> {
        let Body {
            soup,
            tessellation,
            closed,
        } = self.body(object, false)?;
        let ends = || {
            let mesh = self.geometry.mesh(object)?;
            self.geometry
                .is_rounded(object)
                .then(|| adjacent_across::Ends::of(object, mesh, direction.components()))
                .flatten()
        };
        crate::thickness::measure(object, direction, &soup, tessellation, closed, ends)
    }

    /// The certified normals of the face's triangles: chosen by their
    /// outward normal on a closed mesh, each boxed by its rounding and widened
    /// by a tessellation's chord deviation.
    fn measure_face_normals(
        &self,
        object: &ObjectId,
        face: SurfaceFace,
    ) -> Result<FaceNormals, VerticalExtentError> {
        let Body {
            soup,
            tessellation,
            closed,
        } = self.body(object, false)?;
        crate::face_normals::measure(object, face, &soup, tessellation, closed)
    }

    /// The face's triangles grouped into planar or smooth pieces, each with
    /// its normal boxes and area.
    fn measure_face_pieces(
        &self,
        object: &ObjectId,
        set: FacePieceSet,
    ) -> Result<FacePieces, VerticalExtentError> {
        let Body {
            soup,
            tessellation,
            closed,
        } = self.body(object, false)?;
        crate::face_normals::measure_pieces(object, set, &soup, tessellation, closed)
    }

    /// The edges where the body's pieces meet, and an open surface's
    /// border, merged into straight lines with the normal boxes beside
    /// them.
    fn measure_face_edges(&self, object: &ObjectId) -> Result<FaceEdges, VerticalExtentError> {
        let Body {
            soup,
            tessellation,
            closed,
        } = self.body(object, false)?;
        crate::face_normals::measure_edges(object, &soup, tessellation, closed)
    }
}
