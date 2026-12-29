//! Point clouds placed beside the model and served to it (#191).
//!
//! A cloud is evidence about the bodies of a session, never objects of one.
//! Its coordinates are either the reference model's own, on the host's word
//! ([`PointCloudFrame::Model`]), or a map's ([`PointCloudFrame::Map`]): then
//! it is placed as a city model is (`city.rs`, [`super::city::on_map`]),
//! where the reference model's map conversion and the cloud's own
//! coordinate reference system name one plan system by its EPSG code, and
//! both name one height system. A deviation is one in space, so a cloud
//! whose heights are not comparable is not placed at all; the host's
//! declaration of a shared frame covers a height statement that is merely
//! missing, as for a city model.
//!
//! The files are opened before anything is meshed, so one that cannot be
//! read stops the host early, and streamed once every body is known: only
//! points near a body are kept (`axioval_pointcloud::ScanIndexBuilder`),
//! within the check's memory budget.
//!
//! What is added to a cloud's stated accuracy: the rounding of the numbers
//! its file holds, that of its map coordinates
//! ([`super::placement_rounding`]) and what the two readings of a height
//! scale differ by. A cloud that cannot be placed or held leaves every
//! comparison with the scan not evaluated, by its reason: the others alone
//! would answer for less than what was supplied.

use std::collections::BTreeMap;
use std::fs::File;
use std::path::PathBuf;
use std::sync::Arc;

use axioval_axiolid::AxiolidGeometry;
use axioval_city::CityModel;
use axioval_engine::{
    BodySurface, EvidenceSession, LocalOrigin, MemoryBudget, PointCloudError, PointCloudService,
    PointCloudServiceHandle, ScanDistanceEvidence, ScanDistanceRequest, ScanShapeEvidence,
    ScanSideEvidence, ScanSideRequest,
};
use axioval_ir::{ObjectId, SourceId};
use axioval_pointcloud::{Cloud, PointCloudFile, PointCloudFileError, ScanIndexBuilder};

use super::city::{Placement, on_map, system_named};

/// How far from a body points are kept unless the host says otherwise, in
/// metres.
pub const DEFAULT_POINT_CLOUD_REACH_METRES: f64 = 0.5;

/// The coordinates point clouds are given in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointCloudFrame {
    /// The reference model's own, in metres, as the host declares.
    Model,
    /// The map each file names, and the reference model's map conversion.
    Map,
}

/// One point cloud file.
#[derive(Clone, Debug, PartialEq)]
pub struct PointCloudInput {
    /// The name it is reported by.
    pub name: String,
    /// Where it is read from.
    pub path: PathBuf,
    /// The farthest any of its points may lie from the surface it was
    /// scanned on, in metres: the instrument, the registration of the scans
    /// and the georeferencing together. No file states it, so the host does.
    pub accuracy_metres: f64,
}

/// The point clouds a session's bodies are compared with
/// ([`super::Options::with_point_clouds`]).
#[derive(Clone, Debug)]
pub struct PointClouds {
    /// The files, together one scan.
    pub files: Vec<PointCloudInput>,
    /// The coordinates all of them are in.
    pub frame: PointCloudFrame,
    /// How far from a body points are kept, in metres; a rule asking for a
    /// farther reach is not evaluated.
    pub reach_metres: f64,
    /// The budget the points kept are held against, none for no limit.
    pub budget: Option<Arc<MemoryBudget>>,
}

/// What became of one point cloud
/// ([`super::GeometryReport::point_clouds`]).
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct PointCloudRecord {
    /// Its name.
    pub name: String,
    /// `LAS`, `LAZ` or `E57`.
    pub format: &'static str,
    /// The SHA-256 of its bytes.
    pub sha256: String,
    /// The accuracy the host stated, in metres.
    pub accuracy_metres: f64,
    /// How many points the file says it holds.
    pub points: u64,
    /// Points left out as marked by the file: noise, withheld, synthetic or
    /// invalid.
    pub skipped: u64,
    /// Points near a body, which are kept.
    pub kept: u64,
    /// The EPSG code of the plan system both name, for a cloud on the map.
    pub plan_system: Option<u32>,
    /// The EPSG code of the height system both name.
    pub height_system: Option<u32>,
    /// That the heights were taken as comparable only on the host's
    /// declaration, and why that was needed.
    pub heights: Option<String>,
    /// Why nothing is compared with the scan, where this cloud is the
    /// reason.
    pub refused: Option<String>,
}

/// The clouds of a host, opened.
pub(super) struct Opened {
    clouds: PointClouds,
    files: Vec<(PointCloudFile, PointCloudRecord)>,
}

/// Opens every file of `clouds`, reading what each states but no point.
///
/// # Errors
///
/// No file, an accuracy that is no positive length, and a file that cannot
/// be read.
pub(super) fn open(clouds: PointClouds) -> Result<Opened, String> {
    if clouds.files.is_empty() {
        return Err("no point cloud is named".into());
    }
    let files = clouds
        .files
        .iter()
        .map(|input| {
            let refuse =
                |why: &dyn std::fmt::Display| message!("{name}: {why}", name = input.name, why);
            if !(input.accuracy_metres.is_finite() && input.accuracy_metres > 0.0) {
                return Err(refuse(&"its accuracy is no positive length"));
            }
            let bytes = File::open(&input.path).map_err(|error| refuse(&error))?;
            let file = PointCloudFile::open(bytes).map_err(|error| refuse(&error))?;
            let record = PointCloudRecord {
                name: input.name.clone(),
                format: file.format().name(),
                sha256: file.sha256().to_owned(),
                accuracy_metres: input.accuracy_metres,
                points: file.stated_points(),
                skipped: 0,
                kept: 0,
                plan_system: None,
                height_system: None,
                heights: None,
                refused: None,
            };
            Ok((file, record))
        })
        .collect::<Result<_, String>>()?;
    Ok(Opened { clouds, files })
}

/// Answers every comparison with why there is none.
struct Refused(String);

impl PointCloudService for Refused {
    fn measure_scanned_side(
        &self,
        _: &ScanSideRequest,
    ) -> Result<ScanSideEvidence, PointCloudError> {
        Err(PointCloudError::Unavailable(self.0.clone()))
    }

    fn measure_scanned_distance(
        &self,
        _: &ScanDistanceRequest,
    ) -> Result<ScanDistanceEvidence, PointCloudError> {
        Err(PointCloudError::Unavailable(self.0.clone()))
    }

    fn measure_scanned_shape(
        &self,
        _: &ScanSideRequest,
        _: f64,
    ) -> Result<ScanShapeEvidence, PointCloudError> {
        Err(PointCloudError::Unavailable(self.0.clone()))
    }
}

/// Where the clouds stand: the session, its city models, the reference
/// model, its local origin and whether the host declares one shared frame.
pub(super) struct Beside<'a> {
    pub(super) session: &'a EvidenceSession,
    pub(super) cities: &'a BTreeMap<SourceId, CityModel>,
    pub(super) reference: &'a SourceId,
    pub(super) origin: LocalOrigin,
    pub(super) declared: bool,
}

impl Beside<'_> {
    /// How `file`'s coordinates become those the bodies are measured in.
    fn place(
        &self,
        file: &PointCloudFile,
        frame: PointCloudFrame,
        record: &mut PointCloudRecord,
    ) -> Result<Placement, String> {
        if frame == PointCloudFrame::Model {
            if file.states_other_unit() {
                return Err("its coordinates are stated in another unit than metres".into());
            }
            return Ok(Placement::about(self.origin));
        }
        let name = file.reference_system()?.ok_or(
            "it states no coordinate reference system, so where it stands is unknown; declare it \
             in the model's own coordinates if it is",
        )?;
        let own = system_named(name)?;
        let (placement, heights) = on_map(
            self.session,
            self.cities,
            (&own, false),
            self.reference,
            self.origin,
        )?;
        record.plan_system = Some(own.plan());
        match heights {
            Ok(system) => record.height_system = system,
            Err((why, true)) if self.declared => {
                record.heights = Some(message!("{why}; taken as one as declared", why));
            }
            Err((why, _)) => return Err(message!("its heights cannot be compared: {why}", why)),
        }
        Ok(placement)
    }
}

impl Opened {
    /// Streams the clouds past the bodies of `geometry` among `objects` and
    /// serves what is near them; with a record of each.
    ///
    /// # Errors
    ///
    /// Points that cannot be read, or a reach that is no positive length.
    pub(super) fn serve(
        self,
        beside: &Beside<'_>,
        geometry: &AxiolidGeometry,
        objects: &[&ObjectId],
    ) -> Result<(PointCloudServiceHandle, Vec<PointCloudRecord>), String> {
        let refused = |why: String| PointCloudServiceHandle::new(Arc::new(Refused(why)));
        let mut placed = Vec::new();
        let mut records = Vec::new();
        for (file, mut record) in self.files {
            match beside.place(&file, self.clouds.frame, &mut record) {
                Ok(placement) => placed.push((file, placement, records.len())),
                Err(why) => record.refused = Some(why),
            }
            records.push(record);
        }
        // One left out, the rest is not the scan supplied.
        let missing = records.iter().find_map(|record: &PointCloudRecord| {
            Some(message!(
                "`{name}`: {refused}",
                name = record.name,
                refused = record.refused.as_ref()?
            ))
        });
        if let Some(why) = missing {
            return Ok((refused(why), records));
        }
        let mut builder =
            ScanIndexBuilder::new(self.clouds.reach_metres, self.clouds.budget.clone())
                .map_err(|error| error.to_string())?;
        for id in objects {
            let Some(surface) = surface(geometry, id) else {
                continue;
            };
            if let Err(error) = builder.near(&surface) {
                let why = error.to_string();
                for record in &mut records {
                    record.refused = Some(why.clone());
                }
                return Ok((refused(why), records));
            }
        }
        let mut clouds = Vec::new();
        for (file, placement, at) in placed {
            let before = builder.kept();
            let read = file.read(|point| {
                let from = [0, 1, 2].map(|axis| point[axis] - placement.base[axis]);
                let at = placement.apply(from);
                builder.push([at.x, at.y, at.z])
            });
            let record = &mut records[at];
            let tally = match read {
                Ok(tally) => tally,
                Err(error @ PointCloudFileError::TooLarge(_)) => {
                    let why = error.to_string();
                    record.refused = Some(why.clone());
                    return Ok((refused(why), records));
                }
                Err(error) => {
                    return Err(message!("{name}: {error}", name = record.name, error));
                }
            };
            record.skipped = tally.skipped;
            record.kept = builder.kept() - before;
            let farthest = builder.farthest_metres();
            clouds.push(Cloud {
                sha256: record.sha256.clone(),
                error_metres: record.accuracy_metres
                    + tally.rounding_metres
                    + placement.height_slack(farthest)
                    + super::placement_rounding(placement.reach + farthest),
            });
        }
        let index = builder.finish(&clouds).map_err(|error| error.to_string())?;
        Ok((PointCloudServiceHandle::new(Arc::new(index)), records))
    }
}

/// The surface of `id`'s body as the proximity service hands it out.
fn surface(geometry: &AxiolidGeometry, id: &ObjectId) -> Option<BodySurface> {
    let mesh = geometry.mesh(id)?;
    BodySurface::try_new(
        id.clone(),
        mesh.positions
            .iter()
            .map(|point| [point.x, point.y, point.z])
            .collect(),
        mesh.indices.as_chunks::<3>().0.to_vec(),
        geometry.fidelity(id).ok()?,
    )
    .ok()
}
