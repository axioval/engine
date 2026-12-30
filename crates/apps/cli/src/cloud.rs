//! `check --point-cloud`: scans of what was built, compared with the
//! model's bodies.
//!
//! Each argument states a cloud's accuracy, which no file format states,
//! and its LAS, LAZ or E57 file; `--point-cloud-in` says whether the clouds
//! are in the first model's own coordinates or on the map both name. The
//! geometry bridge reads them (`geometry::PointClouds`), and only for rules
//! that compare something with a scan.

use axioval::ir::contract::TestPointCloud;
use axioval::ir::message;
use std::path::{Path, PathBuf};

use axioval::engine::{ExecutionPlan, POINT_CLOUD_LOCATOR_PREFIX, reads_point_clouds};
use axioval::ifc_geometry as geometry;

use crate::CheckArgs;
use crate::digest::{GeometryRecord, IntegrityRecord, PointCloudRecord};

/// One `--point-cloud` argument.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PointCloudArg {
    accuracy_metres: f64,
    path: PathBuf,
}

/// The coordinates `--point-cloud` files are given in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum PointCloudIn {
    /// The first model's own coordinates.
    Model,
    /// The map the first model's conversion and each cloud name.
    Map,
}

/// Parses `ACCURACY=FILE`: the accuracy in metres (a trailing `m` allowed)
/// and the file.
pub(crate) fn point_cloud_arg(value: &str) -> Result<PointCloudArg, String> {
    let refused = || {
        "expected ACCURACY=FILE: ACCURACY the farthest, in metres, any point may lie from the \
         surface it was scanned on (no file states it), more than 0"
            .to_owned()
    };
    let (accuracy, file) = value.split_once('=').ok_or_else(refused)?;
    let accuracy = accuracy.strip_suffix('m').unwrap_or(accuracy);
    let accuracy_metres: f64 = accuracy.trim().parse().map_err(|_| refused())?;
    if !(accuracy_metres.is_finite() && accuracy_metres > 0.0) || file.is_empty() {
        return Err(refused());
    }
    Ok(PointCloudArg {
        accuracy_metres,
        path: PathBuf::from(file),
    })
}

/// `options` with the clouds a package test states, their files below
/// `folder`.
pub(crate) fn of_test(
    options: geometry::Options,
    clouds: &[TestPointCloud],
    folder: &Path,
) -> geometry::Options {
    if clouds.is_empty() {
        return options;
    }
    let files = clouds.iter().map(|cloud| {
        let cloud = PointCloudArg {
            accuracy_metres: cloud.accuracy_metres,
            path: folder.join(&cloud.path),
        };
        geometry::PointCloudInput {
            name: name(&cloud),
            path: cloud.path,
            accuracy_metres: cloud.accuracy_metres,
        }
    });
    options.with_point_clouds(geometry::PointClouds {
        files: files.collect(),
        frame: geometry::PointCloudFrame::Model,
        reach_metres: geometry::DEFAULT_POINT_CLOUD_REACH_METRES,
        budget: None,
    })
}

/// Parses `--point-cloud-reach`.
pub(crate) fn reach_arg(value: &str) -> Result<f64, String> {
    value
        .parse::<f64>()
        .ok()
        .filter(|reach| reach.is_finite() && *reach > 0.0)
        .ok_or_else(|| message!("`{value}` is no positive length in metres", value))
}

/// `options` with the clouds `args` name, held against the check's memory
/// budget; unchanged where `plan` compares nothing with a scan.
pub(crate) fn with_point_clouds(
    options: geometry::Options,
    args: &CheckArgs,
    plan: &ExecutionPlan,
    budget: Option<&std::sync::Arc<axioval::engine::MemoryBudget>>,
) -> geometry::Options {
    // `clap` requires the frame with a cloud.
    let Some(within) = args.point_cloud_in else {
        return options;
    };
    if args.point_clouds.is_empty() || !reads_point_clouds(plan) {
        return options;
    }
    options.with_point_clouds(geometry::PointClouds {
        files: args
            .point_clouds
            .iter()
            .map(|cloud| geometry::PointCloudInput {
                name: name(cloud),
                path: cloud.path.clone(),
                accuracy_metres: cloud.accuracy_metres,
            })
            .collect(),
        frame: match within {
            PointCloudIn::Model => geometry::PointCloudFrame::Model,
            PointCloudIn::Map => geometry::PointCloudFrame::Map,
        },
        reach_metres: args.point_cloud_reach,
        budget: budget.cloned(),
    })
}

fn name(cloud: &PointCloudArg) -> String {
    cloud.path.file_name().map_or_else(
        || cloud.path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

fn warning(code: &str, message: String, locator: String) -> IntegrityRecord {
    IntegrityRecord {
        wording: None,
        code: code.into(),
        severity: "warning".into(),
        message,
        locator,
    }
}

/// A warning where `plan` compares with a scan and none was supplied
/// (`point-cloud-not-supplied`), and where one was and nothing reads it
/// (`point-cloud-not-read`).
pub(crate) fn supplied(plan: &ExecutionPlan, args: &CheckArgs) -> Vec<IntegrityRecord> {
    match (args.point_clouds.is_empty(), reads_point_clouds(plan)) {
        (true, true) => vec![warning(
            "point-cloud-not-supplied",
            "the rules compare objects with a scan, and none was supplied (`--point-cloud \
             ACCURACY=FILE`); every such value is not evaluated"
                .into(),
            POINT_CLOUD_LOCATOR_PREFIX.into(),
        )],
        (false, false) => vec![warning(
            "point-cloud-not-read",
            "a point cloud was supplied, and no rule compares anything with a scan; it was not \
             read"
                .into(),
            POINT_CLOUD_LOCATOR_PREFIX.into(),
        )],
        _ => Vec::new(),
    }
}

/// A warning for each cloud nothing is compared with
/// (`point-cloud-not-compared`), by its reason.
pub(crate) fn refused(geometry: &GeometryRecord) -> Vec<IntegrityRecord> {
    geometry
        .point_clouds
        .iter()
        .filter_map(|record| {
            let why = record.refused.as_ref()?;
            Some(warning(
                "point-cloud-not-compared",
                message!("`{file}` was not compared with, so every value read against the scan is not evaluated: {why}", file = record.file, why),
                format!("{POINT_CLOUD_LOCATOR_PREFIX};sha256={}", record.sha256),
            ))
        })
        .collect()
}

/// What became of each cloud, as the result records it.
pub(crate) fn records(clouds: Vec<geometry::PointCloudRecord>) -> Vec<PointCloudRecord> {
    clouds
        .into_iter()
        .map(|cloud| PointCloudRecord {
            file: cloud.name,
            format: cloud.format.to_owned(),
            sha256: cloud.sha256,
            accuracy_metres: cloud.accuracy_metres,
            points: cloud.points,
            skipped: cloud.skipped,
            kept: cloud.kept,
            plan_system: cloud.plan_system,
            height_system: cloud.height_system,
            heights: cloud.heights,
            refused: cloud.refused,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cloud_states_its_accuracy_and_none_is_assumed() {
        assert_eq!(
            point_cloud_arg("0.004=scan.e57"),
            Ok(PointCloudArg {
                accuracy_metres: 0.004,
                path: PathBuf::from("scan.e57"),
            })
        );
        assert_eq!(
            point_cloud_arg("0.01m=dir/a=b.laz").unwrap().path,
            PathBuf::from("dir/a=b.laz")
        );
        for refused in [
            "scan.e57",
            "=scan.e57",
            "0=a.las",
            "-1=a.las",
            "inf=a.las",
            "0.1=",
        ] {
            assert!(point_cloud_arg(refused).is_err(), "{refused}");
        }
    }
}
