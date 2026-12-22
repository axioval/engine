//! How long a large cloud takes and how much memory (`docs/src/point-clouds.md`):
//! `AXIOVAL_POINTS=100000000 cargo test --release -p axioval-pointcloud --test
//! scale -- --ignored --nocapture`. Writes a file of 20 bytes a point beside
//! the test's others.
#![allow(missing_docs)]

mod common;

use std::io::{BufWriter, Seek as _, SeekFrom, Write as _};
use std::sync::Arc;
use std::time::Instant;

use axioval_engine::{BodySurface, GeometryFidelity, PointCloudService, ScanSideRequest};
use axioval_ir::{ObjectId, SourceId};
use axioval_pointcloud::{Cloud, PointCloudFile, ScanIndexBuilder};
use common::Las;

/// The walls of a building: 40 of them, 10 m by 3 m, 4 m apart.
const WALLS: u32 = 40;
const LONG: f64 = 10.0;
const HIGH: f64 = 3.0;

fn wall(index: u32) -> Arc<BodySurface> {
    let y = f64::from(index) * 4.0;
    let corner = |at: u32| {
        [
            f64::from(at & 1) * LONG,
            y + f64::from(at >> 1 & 1) * 0.24,
            f64::from(at >> 2) * HIGH,
        ]
    };
    let quads = [
        [0, 2, 3, 1],
        [4, 5, 7, 6],
        [0, 1, 5, 4],
        [2, 6, 7, 3],
        [0, 4, 6, 2],
        [1, 3, 7, 5],
    ];
    let source = SourceId::new("test", "a").unwrap();
    Arc::new(
        BodySurface::try_new(
            ObjectId::new(source, index.to_string()).unwrap(),
            (0..8).map(corner).collect(),
            quads
                .iter()
                .flat_map(|[a, b, c, d]| [[*a, *b, *c], [*a, *c, *d]])
                .collect(),
            GeometryFidelity::Exact,
        )
        .unwrap(),
    )
}

/// The most memory the process held, in MiB.
fn peak() -> f64 {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    status
        .lines()
        .find_map(|line| line.strip_prefix("VmHWM:"))
        .and_then(|rest| {
            rest.trim()
                .trim_end_matches(" kB")
                .trim()
                .parse::<f64>()
                .ok()
        })
        .map_or(f64::NAN, |kib| kib / 1024.0)
}

#[test]
#[ignore = "writes gigabytes; run by hand"]
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
fn a_large_cloud_is_streamed_into_its_index() {
    let points: u32 = std::env::var("AXIOVAL_POINTS")
        .ok()
        .and_then(|points| points.parse().ok())
        .unwrap_or(10_000_000);
    let path = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("scale.las");
    // The fronts of the walls, evenly, and a tenth of the points in the
    // rooms between, far from any.
    let mut file = BufWriter::with_capacity(1 << 20, std::fs::File::create(&path).unwrap());
    let head = Las::of(&[]).write();
    file.write_all(&head).unwrap();
    let mut state = 191_u64;
    let mut unit = || {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (state >> 33) as f64 / (1_u64 << 31) as f64
    };
    for index in 0..points {
        let off = if (index / WALLS).is_multiple_of(10) {
            2.0
        } else {
            0.004 * unit() - 0.002
        };
        let at = [
            unit() * LONG,
            f64::from(index % WALLS) * 4.0 - off,
            unit() * HIGH,
        ];
        let mut record = [0; 20];
        for axis in 0..3 {
            let stored = (at[axis] / 0.0001).round() as i32;
            record[axis * 4..axis * 4 + 4].copy_from_slice(&stored.to_le_bytes());
        }
        file.write_all(&record).unwrap();
    }
    file.seek(SeekFrom::Start(107)).unwrap();
    file.write_all(&points.to_le_bytes()).unwrap();
    drop(file);

    let clock = Instant::now();
    let opened = PointCloudFile::open(std::fs::File::open(&path).unwrap()).unwrap();
    let hashed = clock.elapsed();
    let mut builder = ScanIndexBuilder::new(0.5, None).unwrap();
    let walls: Vec<_> = (0..WALLS).map(wall).collect();
    for wall in &walls {
        builder.near(wall).unwrap();
    }
    let sha256 = opened.sha256().to_owned();
    let tally = opened.read(|point| builder.push(point)).unwrap();
    let index = builder
        .finish(&[Cloud {
            sha256,
            error_metres: 0.003 + tally.rounding_metres,
        }])
        .unwrap();
    let read = clock.elapsed();
    println!(
        "{points} points: hashed {hashed:.1?}, read {read:.1?}, {} kept in {:.0} MiB, peak {:.0} \
         MiB",
        index.points(),
        index.bytes() as f64 / f64::from(1 << 20),
        peak()
    );
    let clock = Instant::now();
    for wall in &walls {
        let request = ScanSideRequest::try_new(wall.clone(), [0.0, -1.0, 0.0], 0.05, 0.02).unwrap();
        let side = index.measure_scanned_side(&request).unwrap();
        assert!(side.share().0 >= 0.5, "{side:?}");
    }
    println!(
        "{WALLS} walls of {} m2 compared at 20 mm: {:.1?}, peak {:.0} MiB",
        LONG * HIGH,
        clock.elapsed(),
        peak()
    );
    std::fs::remove_file(&path).unwrap();
}
