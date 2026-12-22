//! Small point clouds written for tests: LAS by hand, LAZ through `laz`,
//! E57 through `e57`. Read by this crate's tests and the command line's.
#![allow(dead_code)]

use std::io::Cursor;

use e57::{
    E57Writer, Quaternion, Record, RecordDataType, RecordName, RecordValue, Transform, Translation,
};
use laz::{LasZipCompressor, LazItemRecordBuilder, LazVlr};

/// What a LAS file is written of.
pub struct Las<'a> {
    pub points: &'a [[f64; 3]],
    /// Each point's flags and class, `0` for all where shorter.
    pub marks: &'a [u8],
    /// The stored coordinates' step and offset.
    pub scale: f64,
    pub offset: [f64; 3],
    /// Well-known text, stated in a record before the points.
    pub text: Option<&'a str>,
    /// `GeoTIFF` keys as (key, value).
    pub keys: &'a [(u16, u16)],
    pub compressed: bool,
}

impl<'a> Las<'a> {
    pub fn of(points: &'a [[f64; 3]]) -> Self {
        Self {
            points,
            marks: &[],
            scale: 0.0001,
            offset: [0.0; 3],
            text: None,
            keys: &[],
            compressed: false,
        }
    }

    /// The file: LAS 1.2, points of format 0.
    #[allow(clippy::cast_possible_truncation)]
    pub fn write(&self) -> Vec<u8> {
        let mut records: Vec<(&str, u16, Vec<u8>)> = Vec::new();
        if let Some(text) = self.text {
            records.push(("LASF_Projection", 2112, text.as_bytes().to_vec()));
        }
        if !self.keys.is_empty() {
            let head = [1, 1, 0, self.keys.len() as u16];
            let entries = self
                .keys
                .iter()
                .flat_map(|(key, value)| [*key, 0, 1, *value]);
            records.push((
                "LASF_Projection",
                34735,
                head.into_iter()
                    .chain(entries)
                    .flat_map(u16::to_le_bytes)
                    .collect(),
            ));
        }
        let vlr = LazVlr::from_laz_items(
            LazItemRecordBuilder::default_for_point_format_id(0, 0).unwrap(),
        );
        if self.compressed {
            let mut data = Vec::new();
            vlr.write_to(&mut data).unwrap();
            records.push(("laszip encoded", 22204, data));
        }
        let start = 227
            + records
                .iter()
                .map(|(.., data)| 54 + data.len())
                .sum::<usize>();
        let mut file = vec![0; 227];
        file[..4].copy_from_slice(b"LASF");
        file[24] = 1;
        file[25] = 2;
        file[94..96].copy_from_slice(&227_u16.to_le_bytes());
        file[96..100].copy_from_slice(&(start as u32).to_le_bytes());
        file[100..104].copy_from_slice(&(records.len() as u32).to_le_bytes());
        file[104] = if self.compressed { 0x80 } else { 0 };
        file[105..107].copy_from_slice(&20_u16.to_le_bytes());
        file[107..111].copy_from_slice(&(self.points.len() as u32).to_le_bytes());
        for axis in 0..3 {
            let at = 131 + axis * 8;
            file[at..at + 8].copy_from_slice(&self.scale.to_le_bytes());
            let at = 155 + axis * 8;
            file[at..at + 8].copy_from_slice(&self.offset[axis].to_le_bytes());
        }
        for (user, id, data) in records {
            let mut head = [0; 54];
            head[2..2 + user.len()].copy_from_slice(user.as_bytes());
            head[18..20].copy_from_slice(&id.to_le_bytes());
            head[20..22].copy_from_slice(&(data.len() as u16).to_le_bytes());
            file.extend(head);
            file.extend(data);
        }
        let mut points = Vec::with_capacity(self.points.len() * 20);
        for (index, point) in self.points.iter().enumerate() {
            let mut record = [0; 20];
            for axis in 0..3 {
                let stored = ((point[axis] - self.offset[axis]) / self.scale).round() as i32;
                record[axis * 4..axis * 4 + 4].copy_from_slice(&stored.to_le_bytes());
            }
            record[15] = self.marks.get(index).copied().unwrap_or(0);
            points.extend(record);
        }
        if self.compressed && !self.points.is_empty() {
            let mut out = Cursor::new(file);
            out.set_position(start as u64);
            let mut compressor = LasZipCompressor::new(out, vlr).unwrap();
            compressor.compress_many(&points).unwrap();
            compressor.done().unwrap();
            compressor.into_inner().into_inner()
        } else {
            file.extend(points);
            file
        }
    }
}

/// How an E57 file stores its coordinates.
#[derive(Clone, Copy)]
pub enum Stored {
    Double,
    Single,
    /// Integers of this step.
    Scaled(f64),
}

/// A cloud's points, and its pose.
pub type Placed<'a> = (&'a [[f64; 3]], Option<([f64; 2], [f64; 3])>);

/// An E57 file of `clouds`: each its points, and where it stands in the
/// file: turned by `(w, z)` about the upright, then moved.
pub fn e57(clouds: &[Placed<'_>], stored: Stored, system: Option<&str>) -> Vec<u8> {
    e57_stating(clouds, stored, system, |xml| xml)
}

/// The same, its metadata changed by `state` before it is written.
pub fn e57_stating(
    clouds: &[Placed<'_>],
    stored: Stored,
    system: Option<&str>,
    state: impl Fn(String) -> String,
) -> Vec<u8> {
    let mut bytes = Cursor::new(Vec::new());
    let mut writer = E57Writer::new(&mut bytes, "file").unwrap();
    writer.set_coordinate_metadata(system.map(str::to_owned));
    for (points, pose) in clouds {
        let data_type = match stored {
            Stored::Double => RecordDataType::Double {
                min: None,
                max: None,
            },
            Stored::Single => RecordDataType::Single {
                min: None,
                max: None,
            },
            Stored::Scaled(scale) => RecordDataType::ScaledInteger {
                min: -(1 << 40),
                max: 1 << 40,
                scale,
                offset: 0.0,
            },
        };
        let mut prototype: Vec<Record> = [
            RecordName::CartesianX,
            RecordName::CartesianY,
            RecordName::CartesianZ,
        ]
        .into_iter()
        .map(|name| Record {
            name,
            data_type: data_type.clone(),
        })
        .collect();
        prototype.push(Record {
            name: RecordName::CartesianInvalidState,
            data_type: RecordDataType::Integer { min: 0, max: 2 },
        });
        let mut cloud = writer.add_pointcloud("cloud", prototype).unwrap();
        cloud.set_transform(pose.map(|([w, z], [x, y, up])| Transform {
            rotation: Quaternion {
                w,
                x: 0.0,
                y: 0.0,
                z,
            },
            translation: Translation { x, y, z: up },
        }));
        for point in *points {
            let mut values: Vec<RecordValue> = point
                .iter()
                .map(|part| match stored {
                    Stored::Double => RecordValue::Double(*part),
                    #[allow(clippy::cast_possible_truncation)]
                    Stored::Single => RecordValue::Single(*part as f32),
                    #[allow(clippy::cast_possible_truncation)]
                    Stored::Scaled(scale) => {
                        RecordValue::ScaledInteger((part / scale).round() as i64)
                    }
                })
                .collect();
            values.push(RecordValue::Integer(0));
            cloud.add_point(values).unwrap();
        }
        cloud.finalize().unwrap();
    }
    writer
        .finalize_customized_xml(|xml| Ok(state(xml)))
        .unwrap();
    drop(writer);
    bytes.into_inner()
}
