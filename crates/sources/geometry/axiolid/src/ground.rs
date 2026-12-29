//! The ground a model states as a body (its site's, #607), served as the
//! finished terrain.
//!
//! The surface is what faces up of the bodies: of a closed one its upward
//! faces, of an open sheet all of it but upright faces. Bodies lie in the
//! frame they are measured in, so points are moved back by the frame's
//! origin into the model's coordinates, as every terrain is asked. A
//! tessellated body's elevations are off by its deviation, more where the
//! ground is steep, which becomes the surface's stated accuracy.

use std::sync::OnceLock;

use axiolid_mesh::audit_mesh;
use axioval_engine::{
    LocalOrigin, TerrainElevation, TerrainError, TerrainFrame, TerrainGap, TerrainGapRequest,
    TerrainKind, TerrainOutlineRequest, TerrainPointRequest, TerrainService, TerrainSurface,
    TerrainSurfaceStatement, TerrainVolume, TerrainVolumeRequest, TinTerrain,
};
use axioval_ir::ObjectId;
use axioval_ir::wording::Listed as _;

use crate::geometry::{AxiolidGeometry, Triangle, triangles};

/// Serves the bodies of ground objects as the finished terrain.
#[derive(Debug)]
pub struct AxiolidGroundService {
    geometry: AxiolidGeometry,
    /// Each ground object with the origin its body is measured about.
    ground: Vec<(ObjectId, LocalOrigin)>,
    built: OnceLock<Result<(TinTerrain, f64), TerrainError>>,
}

impl AxiolidGroundService {
    /// A service over the bodies of `ground`, which the host picks, since a
    /// mesh does not say that it is ground, each with the origin of the
    /// local frame it is measured in.
    #[must_use]
    pub fn new(geometry: AxiolidGeometry, mut ground: Vec<(ObjectId, LocalOrigin)>) -> Self {
        ground.sort_by(|a, b| a.0.cmp(&b.0));
        ground.dedup_by(|a, b| a.0 == b.0);
        Self {
            geometry,
            ground,
            built: OnceLock::new(),
        }
    }

    fn name(&self) -> String {
        let named: Vec<String> = self.ground.iter().map(|(id, _)| id.to_string()).collect();
        named.listed(",")
    }

    fn locator(&self) -> String {
        locator!("axiolid:ground:{objects}", objects = self.name())
    }

    fn built(&self) -> Result<&(TinTerrain, f64), TerrainError> {
        self.built
            .get_or_init(|| self.build())
            .as_ref()
            .map_err(Clone::clone)
    }

    fn build(&self) -> Result<(TinTerrain, f64), TerrainError> {
        let (mut points, mut faces) = (Vec::new(), Vec::new());
        let mut accuracy = 0.0_f64;
        for (id, origin) in &self.ground {
            let (Some(mesh), Some(deviation)) =
                (self.geometry.mesh(id), self.geometry.deviation(id))
            else {
                if self.geometry.has_no_body(id) {
                    continue;
                }
                return Err(TerrainError::Unavailable(message!(
                    "the ground is the body of {object}, and {why}",
                    object = id,
                    why = self.geometry.why_no_mesh(id)
                )));
            };
            let soup = triangles(mesh);
            let closed = axiolid_core::Tolerance::new(1.0e-9, 1.0e-9)
                .is_ok_and(|tolerance| audit_mesh(mesh, tolerance).is_closed_two_manifold());
            // A closed body wound inside out has its outside inside.
            let outward = if closed { signed_volume(&soup) } else { 0.0 };
            for triangle in soup {
                let normal = (triangle[1] - triangle[0]).cross(triangle[2] - triangle[0]);
                let length = normal.length();
                if length <= 0.0 || (closed && normal.z * outward <= 0.0) || normal.z == 0.0 {
                    continue;
                }
                // Moved by the deviation across a slope, an elevation
                // changes by the slope's share more.
                accuracy = accuracy.max(deviation * length / normal.z.abs());
                let first = u32::try_from(points.len())
                    .map_err(|_| TerrainError::Invalid("the ground has too many points".into()))?;
                points.extend(triangle.map(|point| {
                    let [x, y] = origin.to_model([point.x, point.y]);
                    [x, y, point.z]
                }));
                faces.push([first, first + 1, first + 2]);
            }
        }
        let surface = TerrainSurface::try_new(
            TerrainKind::Finished,
            self.name(),
            TerrainFrame::Model,
            None,
            accuracy,
            (self.locator(), String::new()),
            &points,
            faces,
        )?;
        Ok((TinTerrain::try_new(vec![surface])?, accuracy))
    }

    /// `elevation` as this service cites it.
    fn cited(&self, elevation: &TerrainElevation) -> Result<TerrainElevation, TerrainError> {
        TerrainElevation::try_new(
            elevation.kind(),
            (elevation.lower_metres(), elevation.upper_metres()),
            elevation.accuracy_metres(),
            elevation.is_exact(),
            self.locator(),
        )
    }
}

/// Six times the volume the triangles enclose, by their winding, taken
/// about a corner of them.
fn signed_volume(soup: &[Triangle]) -> f64 {
    let Some(&[origin, ..]) = soup.first() else {
        return 0.0;
    };
    soup.iter()
        .map(|[a, b, c]| (*a - origin).dot((*b - origin).cross(*c - origin)))
        .sum()
}

impl TerrainService for AxiolidGroundService {
    fn surfaces(&self) -> Vec<TerrainSurfaceStatement> {
        // One that cannot be built is stated all the same, so asking it
        // says why rather than that there is none.
        let accuracy = self.built().map_or(0.0, |(_, accuracy)| *accuracy);
        TerrainSurfaceStatement::try_new(
            TerrainKind::Finished,
            self.name(),
            TerrainFrame::Model,
            None,
            accuracy,
            self.locator(),
        )
        .into_iter()
        .collect()
    }

    fn measure_elevation(
        &self,
        request: &TerrainPointRequest,
    ) -> Result<TerrainElevation, TerrainError> {
        self.cited(&self.built()?.0.measure_elevation(request)?)
    }

    fn measure_mean_elevation(
        &self,
        request: &TerrainOutlineRequest,
    ) -> Result<TerrainElevation, TerrainError> {
        self.cited(&self.built()?.0.measure_mean_elevation(request)?)
    }

    fn measure_volume(
        &self,
        request: &TerrainVolumeRequest,
    ) -> Result<TerrainVolume, TerrainError> {
        let mut found = self.built()?.0.measure_volume(request)?;
        found.locator = self.locator();
        Ok(found)
    }

    fn surface_over(
        &self,
        kind: TerrainKind,
        triangles: &[[[f64; 3]; 3]],
    ) -> Result<Vec<[[f64; 3]; 3]>, TerrainError> {
        self.built()?.0.surface_over(kind, triangles)
    }

    fn measure_gap(&self, request: &TerrainGapRequest) -> Result<TerrainGap, TerrainError> {
        let mut found = self.built()?.0.measure_gap(request)?;
        found.locator = self.locator();
        Ok(found)
    }
}
