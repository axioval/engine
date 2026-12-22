//! Files written by other code, read back; and files that lie.
#![allow(missing_docs)]

mod common;

use std::io::Cursor;

use axioval_pointcloud::{PointCloudFile, PointCloudFileError, PointCloudFormat, PointTally};
use common::{Las, Stored, e57, e57_stating};

type Read = (PointCloudFormat, Vec<[f64; 3]>, PointTally);

fn read(bytes: Vec<u8>) -> Result<Read, PointCloudFileError> {
    let file = PointCloudFile::open(Cursor::new(bytes))?;
    let format = file.format();
    let mut points = Vec::new();
    let tally = file.read(|point| {
        points.push(point);
        Ok(())
    })?;
    Ok((format, points, tally))
}

/// Points along a spiral, more than are read at once.
fn spiral(count: u32) -> Vec<[f64; 3]> {
    (0..count)
        .map(|index| {
            let at = f64::from(index);
            [
                (at * 0.01).cos() * 5.0,
                (at * 0.01).sin() * 5.0,
                at * 0.000_1,
            ]
        })
        .collect()
}

fn near(read: &[[f64; 3]], written: &[[f64; 3]], within: f64) {
    assert_eq!(read.len(), written.len());
    for (read, written) in read.iter().zip(written) {
        for axis in 0..3 {
            let off = (read[axis] - written[axis]).abs();
            assert!(off <= within, "{read:?} is not {written:?}");
        }
    }
}

#[test]
fn las_and_laz_hold_the_same_points() {
    let points = spiral(40_000);
    for compressed in [false, true] {
        let las = Las {
            compressed,
            offset: [100.0, -200.0, 3.0],
            ..Las::of(&points)
        };
        let (format, found, tally) = read(las.write()).unwrap();
        assert_eq!(
            format,
            if compressed {
                PointCloudFormat::Laz
            } else {
                PointCloudFormat::Las
            }
        );
        near(&found, &points, 0.000_050_001);
        assert_eq!((tally.points, tally.skipped), (40_000, 0));
        // Half a step on each axis.
        assert!((tally.rounding_metres - 0.000_05 * 3.0_f64.sqrt()).abs() < 1e-12);
        let none = Las {
            compressed,
            ..Las::of(&[])
        };
        assert_eq!(read(none.write()).unwrap().1, Vec::<[f64; 3]>::new());
    }
}

#[test]
fn a_point_marked_as_no_measurement_is_left_out_and_counted() {
    let points = spiral(6);
    // Ground, low noise, high noise, synthetic, withheld, a key point.
    let marks = [2, 7, 18, 0x20 | 2, 0x80 | 2, 0x40 | 2];
    let (_, found, tally) = read(
        Las {
            marks: &marks,
            ..Las::of(&points)
        }
        .write(),
    )
    .unwrap();
    near(&found, &[points[0], points[5]], 0.000_050_001);
    assert_eq!((tally.points, tally.skipped), (2, 4));
}

#[test]
fn an_e57_file_is_read_with_its_clouds_where_they_stand() {
    let points = spiral(30_000);
    let (cos, sin) = (0.6, 0.8);
    // Half the angle whose cosine is 0.6.
    let half = [0.8_f64.sqrt(), 0.2_f64.sqrt()];
    let to = [2_600.0, -140.0, 7.5];
    let placed: Vec<[f64; 3]> = points
        .iter()
        .map(|[x, y, z]| {
            [
                cos * x - sin * y + to[0],
                sin * x + cos * y + to[1],
                z + to[2],
            ]
        })
        .collect();
    for (stored, within) in [
        (Stored::Double, 1e-10),
        (Stored::Single, 1e-6),
        (Stored::Scaled(0.001), 0.001),
    ] {
        let bytes = e57(
            &[(&points, None), (&points, Some((half, to)))],
            stored,
            Some("EPSG:25832+7837"),
        );
        let file = PointCloudFile::open(Cursor::new(bytes.clone())).unwrap();
        assert_eq!(file.stated_points(), 60_000);
        assert_eq!(file.reference_system(), Ok(Some("EPSG:25832+7837")));
        let (format, found, tally) = read(bytes).unwrap();
        assert_eq!(format, PointCloudFormat::E57);
        near(&found[..30_000], &points, within);
        near(&found[30_000..], &placed, within);
        // What the file rounds is stated, and no less than it moved them.
        let moved = found
            .iter()
            .zip(points.iter().chain(&placed))
            .map(|(a, b)| (a[0] - b[0]).hypot(a[1] - b[1]).hypot(a[2] - b[2]))
            .fold(0.0, f64::max);
        assert!(moved <= tally.rounding_metres && tally.rounding_metres <= within);
    }
}

fn refusal(bytes: Vec<u8>) -> String {
    match read(bytes) {
        Ok((_, points, _)) => panic!("read {} points", points.len()),
        Err(error) => error.to_string(),
    }
}

#[test]
fn a_las_file_whose_statements_do_not_fit_it_is_refused_by_name() {
    let points = spiral(50);
    let good = Las::of(&points).write();
    let set = |at: usize, with: &[u8]| {
        let mut bytes = good.clone();
        bytes[at..at + with.len()].copy_from_slice(with);
        bytes
    };
    for (bytes, expected) in [
        (b"solid".to_vec(), "too short"),
        (b"ISO-10303-21;HEADER;".to_vec(), "no LAS, LAZ or E57"),
        (good[..200].to_vec(), "cut short"),
        (good[..good.len() - 1].to_vec(), "50 points of 20 bytes"),
        (set(25, &[5]), "LAS 1.5"),
        (set(107, &u32::MAX.to_le_bytes()), "4294967295 points"),
        (set(96, &u32::MAX.to_le_bytes()), "sizes that do not fit"),
        (set(94, &10_u16.to_le_bytes()), "sizes that do not fit"),
        (set(100, &u32::MAX.to_le_bytes()), "overrun"),
        (set(104, &[11]), "format 11"),
        (set(104, &[0x80]), "nothing says how"),
        (set(105, &3_u16.to_le_bytes()), "3 bytes long"),
        (set(131, &0.0_f64.to_le_bytes()), "scale"),
        (set(155, &f64::NAN.to_le_bytes()), "scale"),
    ] {
        let why = refusal(bytes);
        assert!(why.contains(expected), "{expected}: {why}");
    }
    let mut laz = Las {
        compressed: true,
        ..Las::of(&points)
    }
    .write();
    laz[107..111].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(refusal(laz).contains("compressed points in"));
}

#[test]
fn an_e57_file_that_does_not_hold_what_it_states_is_refused_by_name() {
    // Points without a byte: as many as it likes.
    let points = spiral(20);
    let nothing = r#"type="Integer" minimum="0" maximum="0""#;
    let none = e57_stating(&[(&points, None)], Stored::Double, None, |xml| {
        let stated = ["X", "Y", "Z", "InvalidState"]
            .iter()
            .fold(xml, |xml, tag| {
                let start = xml.find(&format!("<cartesian{tag} ")).unwrap();
                let end = start + xml[start..].find('>').unwrap();
                format!("{}<cartesian{tag} {nothing}{}", &xml[..start], &xml[end..])
            });
        assert!(stated.matches(nothing).count() >= 4, "{stated}");
        stated
    });
    let why = refusal(none);
    assert!(why.contains("no bytes"), "{why}");
    // Metadata nested as deep as it likes.
    let deep = e57_stating(&[(&points, None)], Stored::Double, None, |xml| {
        let nested = "<a>".repeat(1_000_000);
        xml.replace("</e57Root>", &format!("{nested}</e57Root>"))
    });
    assert!(refusal(deep).contains("E57"));
    let good = e57(&[(&points, None)], Stored::Double, None);
    assert_eq!(read(good.clone()).unwrap().1.len(), 20);
    // Damage anywhere is caught by the pages' checksums.
    let mut damaged = good.clone();
    damaged[60] ^= 1;
    assert!(refusal(damaged).contains("checksum"));
    assert!(refusal(good[..good.len() - 1024].to_vec()).contains("E57"));
    // Metadata longer than any file needs.
    let mut long = good;
    long[32..40].copy_from_slice(&(1_u64 << 40).to_le_bytes());
    assert!(refusal(long).contains("over 16 MiB"));
}

/// Bytes changed at random: every such file is read or refused, never a
/// panic, never more points than it could hold.
#[test]
fn damaged_files_are_read_or_refused() {
    let points = spiral(3_000);
    let laz = Las {
        compressed: true,
        text: Some(r#"PROJCS["x",UNIT["metre",1],AUTHORITY["EPSG","25832"]]"#),
        ..Las::of(&points)
    }
    .write();
    let las = Las::of(&points).write();
    let mut state = 7_u64;
    let mut next = |below: usize| {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        usize::try_from(state >> 33).unwrap() % below
    };
    let rounds = std::env::var("AXIOVAL_SWEEP")
        .ok()
        .and_then(|rounds| rounds.parse().ok())
        .unwrap_or(300);
    for round in 0..rounds {
        for file in [&laz, &las] {
            let mut bytes = file.clone();
            // Mostly in the statements, now and then in the points.
            let within = if round % 3 == 0 { bytes.len() } else { 600 };
            for _ in 0..=next(6) {
                let at = next(within);
                bytes[at] = u8::try_from(next(256)).unwrap();
            }
            if round % 7 == 0 {
                bytes.truncate(next(file.len()));
            }
            let most = bytes.len() * 1024;
            if let Ok((_, found, _)) = read(bytes) {
                assert!(found.len() <= most);
            }
        }
    }
}
