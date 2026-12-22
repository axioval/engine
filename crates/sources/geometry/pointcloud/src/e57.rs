//! E57 files (ASTM E2807) through the `e57` crate.
//!
//! The crate reads the file's pages, metadata and packets. What a hostile
//! file could still do with it is bounded here: the metadata's length is
//! refused before it is read, a cloud whose records take no bits (points
//! without bytes, as many as it likes) is refused, and the bytes read are
//! held against the points they gave ([`Metered`]), since the crate queues
//! what one attribute's stream holds ahead of another's.
//!
//! The standard states no accuracy of a cloud, so none is read. What the
//! stored numbers round is: a scaled integer half its scale, a
//! single-precision number half its last place.

use std::io::{Read, Seek, SeekFrom};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use ::e57::{E57Reader, PointCloud, Record, RecordDataType, RecordName, RecordValue, Transform};

use crate::crs::{Stated, from_text};
use crate::error::{PointCloudFileError, invalid, unsupported};
use crate::file::{Bytes, PointTally, Take};

/// The longest metadata read, in bytes.
const LONGEST_XML: u64 = 1 << 24;
/// Bytes read ahead of the points they give, at most.
const AHEAD: u64 = 1 << 20;

/// Reads through to the file until more was read than allowed.
pub(crate) struct Metered {
    bytes: Bytes,
    allowance: Arc<AtomicU64>,
}

impl Read for Metered {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        let read = self.bytes.read(buffer)?;
        self.allowance
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |left| {
                left.checked_sub(read as u64)
            })
            .map(|_| read)
            .map_err(|_| std::io::Error::other("its packets hold far more bytes than points"))
    }
}

impl Seek for Metered {
    fn seek(&mut self, to: SeekFrom) -> std::io::Result<u64> {
        self.bytes.seek(to)
    }
}

/// An opened E57 file.
pub(crate) struct E57 {
    reader: E57Reader<Metered>,
    allowance: Arc<AtomicU64>,
    clouds: Vec<Layout>,
}

/// One cloud of a file, and where its coordinates stand in a record.
struct Layout {
    cloud: PointCloud,
    kind: Coordinates,
    at: [usize; 3],
    invalid: Option<usize>,
    /// The most bytes a point may take of the file, its packets included.
    bytes_a_point: u64,
    pose: Pose,
}

#[derive(Clone, Copy, PartialEq)]
enum Coordinates {
    Cartesian,
    Spherical,
}

impl E57 {
    pub(crate) fn open(mut bytes: Bytes) -> Result<(Self, Stated), PointCloudFileError> {
        let mut header = [0; 48];
        bytes
            .read_exact(&mut header)
            .map_err(|_| invalid("its E57 header is cut short"))?;
        bytes.seek(SeekFrom::Start(0))?;
        let mut length = [0; 8];
        length.copy_from_slice(&header[32..40]);
        if u64::from_le_bytes(length) > LONGEST_XML {
            return Err(unsupported("its E57 metadata is over 16 MiB"));
        }
        let allowance = Arc::new(AtomicU64::new(u64::MAX));
        let reader = E57Reader::new(Metered {
            bytes,
            allowance: Arc::clone(&allowance),
        })
        .map_err(|error| refused(&error))?;
        let stated = from_text(reader.coordinate_metadata().unwrap_or_default());
        let clouds = reader
            .pointclouds()
            .into_iter()
            .map(Layout::of)
            .collect::<Result<Vec<_>, _>>()?;
        Ok((
            Self {
                reader,
                allowance,
                clouds,
            },
            stated,
        ))
    }

    pub(crate) fn count(&self) -> u64 {
        self.clouds
            .iter()
            .fold(0, |sum, layout| sum.saturating_add(layout.cloud.records))
    }

    pub(crate) fn read(mut self, take: &mut Take<'_>) -> Result<PointTally, PointCloudFileError> {
        let mut tally = PointTally::default();
        for layout in &self.clouds {
            self.allowance.store(AHEAD, Ordering::Relaxed);
            let points = self
                .reader
                .pointcloud_raw(&layout.cloud)
                .map_err(|error| refused(&error))?;
            for values in points {
                let values = values.map_err(|error| refused(&error))?;
                self.allowance
                    .try_update(Ordering::Relaxed, Ordering::Relaxed, |left| {
                        Some(left.saturating_add(layout.bytes_a_point))
                    })
                    .ok();
                match layout.point(&values)? {
                    Some((at, rounding)) => {
                        tally.points += 1;
                        tally.rounding_metres = tally.rounding_metres.max(rounding);
                        take(at)?;
                    }
                    None => tally.skipped += 1,
                }
            }
        }
        Ok(tally)
    }
}

fn refused(error: &::e57::Error) -> PointCloudFileError {
    invalid(message!("its E57 data cannot be read: {error}", error))
}

/// The bits a record of the type takes.
fn bits(kind: &RecordDataType) -> u64 {
    match kind {
        RecordDataType::Single { .. } => 32,
        RecordDataType::Double { .. } => 64,
        RecordDataType::ScaledInteger { min, max, .. } | RecordDataType::Integer { min, max } => {
            let range = i128::from(*max) - i128::from(*min);
            range.checked_ilog2().map_or(0, |bits| u64::from(bits) + 1)
        }
    }
}

impl Layout {
    fn of(cloud: PointCloud) -> Result<Self, PointCloudFileError> {
        let position = |name: &RecordName| {
            cloud
                .prototype
                .iter()
                .position(|record: &Record| record.name == *name)
        };
        let all = |names: [RecordName; 3]| -> Option<[usize; 3]> {
            Some([
                position(&names[0])?,
                position(&names[1])?,
                position(&names[2])?,
            ])
        };
        let cartesian = all([
            RecordName::CartesianX,
            RecordName::CartesianY,
            RecordName::CartesianZ,
        ]);
        let spherical = all([
            RecordName::SphericalRange,
            RecordName::SphericalAzimuth,
            RecordName::SphericalElevation,
        ]);
        let (kind, at, invalid_state) = match (cartesian, spherical) {
            (Some(at), _) => (
                Coordinates::Cartesian,
                at,
                RecordName::CartesianInvalidState,
            ),
            (None, Some(at)) => (
                Coordinates::Spherical,
                at,
                RecordName::SphericalInvalidState,
            ),
            (None, None) => {
                return Err(invalid("one of its E57 clouds states no coordinates"));
            }
        };
        let taken: u64 = cloud
            .prototype
            .iter()
            .map(|record| bits(&record.data_type))
            .sum();
        if taken == 0 && cloud.records > 0 {
            return Err(invalid(
                "one of its E57 clouds states points that take no bytes",
            ));
        }
        for record in &cloud.prototype {
            if let RecordDataType::ScaledInteger { scale, offset, .. } = record.data_type
                && !(scale.is_finite() && offset.is_finite())
            {
                return Err(invalid(
                    "one of its E57 clouds states a scale or offset that is no number",
                ));
            }
        }
        // A packet holding one point: its header, a length a stream, a byte
        // begun in each and its alignment; a page's checksum on top.
        let streams = cloud.prototype.len() as u64;
        let packet = taken / 8 + 3 * streams + 6 + 4;
        Ok(Self {
            kind,
            at,
            invalid: position(&invalid_state),
            bytes_a_point: 2 * packet,
            pose: Pose::of(cloud.transform.as_ref())?,
            cloud,
        })
    }

    /// The point `values` states, in the file's coordinates, with how far
    /// it may lie from the one stored before rounding; none where the file
    /// marks it as invalid or as a direction only.
    fn point(
        &self,
        values: &[RecordValue],
    ) -> Result<Option<([f64; 3], f64)>, PointCloudFileError> {
        let kind = |index: usize| &self.cloud.prototype[index].data_type;
        if let Some(index) = self.invalid
            && values[index]
                .to_i64(kind(index))
                .map_err(|error| refused(&error))?
                != 0
        {
            return Ok(None);
        }
        let mut stored = [0.0; 3];
        let mut rounding = [0.0; 3];
        for axis in 0..3 {
            let index = self.at[axis];
            stored[axis] = values[index]
                .to_f64(kind(index))
                .map_err(|error| refused(&error))?;
            if !stored[axis].is_finite() {
                return Err(invalid(
                    "one of its points has a coordinate that is no number",
                ));
            }
            rounding[axis] = match kind(index) {
                RecordDataType::Single { .. } => stored[axis].abs() * f64::from(f32::EPSILON) / 2.0,
                RecordDataType::Double { .. } => stored[axis].abs() * f64::EPSILON,
                RecordDataType::ScaledInteger { scale, .. } => scale.abs() / 2.0,
                RecordDataType::Integer { .. } => 0.5,
            };
        }
        let (local, off) = match self.kind {
            Coordinates::Cartesian => (stored, rounding[0].hypot(rounding[1]).hypot(rounding[2])),
            Coordinates::Spherical => {
                let [range, azimuth, elevation] = stored;
                let level = range * elevation.cos();
                (
                    [
                        level * azimuth.cos(),
                        level * azimuth.sin(),
                        range * elevation.sin(),
                    ],
                    // An angle's error moves the point along an arc.
                    range
                        .abs()
                        .mul_add(rounding[1] + rounding[2] + 8.0 * f64::EPSILON, rounding[0]),
                )
            }
        };
        let (placed, moved) = self.pose.apply(local);
        Ok(Some((placed, off + moved)))
    }
}

/// Where a cloud stands in its file: turned, then moved.
struct Pose {
    rows: [[f64; 3]; 3],
    translation: [f64; 3],
}

impl Pose {
    fn of(transform: Option<&Transform>) -> Result<Self, PointCloudFileError> {
        let Some(Transform {
            rotation,
            translation,
        }) = transform
        else {
            return Ok(Self {
                rows: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
                translation: [0.0; 3],
            });
        };
        let quaternion = [rotation.w, rotation.x, rotation.y, rotation.z];
        let length = quaternion
            .iter()
            .fold(0.0_f64, |sum, part| sum.hypot(*part));
        let translation = [translation.x, translation.y, translation.z];
        if (length - 1.0).abs() > 1e-3 || !length.is_finite() {
            return Err(invalid(
                "the pose of one of its E57 clouds is no rotation: its quaternion is not of \
                 length 1",
            ));
        }
        if !translation.iter().all(|part| part.is_finite()) {
            return Err(invalid(
                "the pose of one of its E57 clouds moves it by what is no number",
            ));
        }
        let [w, x, y, z] = quaternion.map(|part| part / length);
        Ok(Self {
            rows: [
                [
                    1.0 - 2.0 * (y * y + z * z),
                    2.0 * (x * y - w * z),
                    2.0 * (x * z + w * y),
                ],
                [
                    2.0 * (x * y + w * z),
                    1.0 - 2.0 * (x * x + z * z),
                    2.0 * (y * z - w * x),
                ],
                [
                    2.0 * (x * z - w * y),
                    2.0 * (y * z + w * x),
                    1.0 - 2.0 * (x * x + y * y),
                ],
            ],
            translation,
        })
    }

    /// The point placed, and how far rounding may have moved it.
    fn apply(&self, [x, y, z]: [f64; 3]) -> ([f64; 3], f64) {
        let mut placed = [0.0; 3];
        for (axis, [a, b, c]) in self.rows.into_iter().enumerate() {
            placed[axis] = a.mul_add(x, b.mul_add(y, c * z)) + self.translation[axis];
        }
        let far = [x, y, z]
            .iter()
            .chain(&self.translation)
            .fold(0.0_f64, |most, part| most.max(part.abs()));
        (placed, 32.0 * f64::EPSILON * far)
    }
}

#[cfg(test)]
mod tests {
    use std::io::{BufReader, Cursor};

    use super::*;

    /// One attribute's stream far ahead of another's would be queued
    /// without end: the bytes read are held against the points they gave.
    #[test]
    fn no_more_is_read_than_the_points_allow() {
        let allowance = Arc::new(AtomicU64::new(100));
        let mut metered = Metered {
            bytes: BufReader::new(Box::new(Cursor::new(vec![0; 1000]))),
            allowance: Arc::clone(&allowance),
        };
        let mut buffer = [0; 60];
        assert!(metered.read_exact(&mut buffer).is_ok());
        let refused = metered.read_exact(&mut buffer).unwrap_err();
        assert!(refused.to_string().contains("more bytes than points"));
        allowance.store(1000, Ordering::Relaxed);
        assert!(metered.read_exact(&mut buffer).is_ok());
    }
}
