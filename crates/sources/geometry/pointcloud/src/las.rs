//! LAS 1.0 to 1.4, and LAZ through the `laz` decompressor.
//!
//! The header and the records before the points are read here, so every
//! count, length and offset is held against the file's length before it is
//! used, and nothing is allocated by a number the file states. Of a point,
//! its coordinates, flags and class are read; the rest is skipped.

use std::io::{Read, Seek, SeekFrom};

use laz::{LasZipDecompressor, LazVlr};

use crate::crs::{Stated, from_geo_keys, from_text};
use crate::error::{PointCloudFileError, invalid, unsupported};
use crate::file::{Bytes, PointTally, Take};

/// The least record length of each point format.
const RECORD_LENGTHS: [u16; 11] = [20, 28, 26, 34, 57, 63, 30, 36, 38, 59, 67];
/// Points read at once.
const BLOCK: usize = 1 << 14;
/// More points a byte of a compressed file than any real one holds: a scan
/// takes bytes a point.
const MOST_POINTS_A_BYTE: u64 = 1 << 10;
/// The longest record before the points kept in memory (their lengths are
/// two bytes, except those after the points).
const LONGEST_RECORD: u64 = 1 << 20;

/// An opened LAS or LAZ file.
pub(crate) struct Las {
    bytes: Bytes,
    points_at: u64,
    count: u64,
    format: u8,
    record: u16,
    scale: [f64; 3],
    offset: [f64; 3],
    compression: Option<LazVlr>,
}

struct Header([u8; 375]);

impl Header {
    fn array<const N: usize>(&self, at: usize) -> [u8; N] {
        let mut out = [0; N];
        out.copy_from_slice(&self.0[at..at + N]);
        out
    }
    fn u16(&self, at: usize) -> u16 {
        u16::from_le_bytes(self.array(at))
    }
    fn u32(&self, at: usize) -> u32 {
        u32::from_le_bytes(self.array(at))
    }
    fn u64(&self, at: usize) -> u64 {
        u64::from_le_bytes(self.array(at))
    }
    fn f64s(&self, at: usize) -> [f64; 3] {
        [0, 8, 16].map(|more| f64::from_le_bytes(self.array(at + more)))
    }
}

impl Las {
    // One header, checked field by field in its order.
    #[allow(clippy::too_many_lines)]
    pub(crate) fn open(mut bytes: Bytes) -> Result<(Self, Stated), PointCloudFileError> {
        let length = bytes.seek(SeekFrom::End(0))?;
        bytes.seek(SeekFrom::Start(0))?;
        let mut header = Header([0; 375]);
        let short = |_| invalid("its LAS header is cut short");
        bytes.read_exact(&mut header.0[..227]).map_err(short)?;
        let (major, minor) = (header.0[24], header.0[25]);
        if major != 1 || minor > 4 {
            return Err(unsupported(message!(
                "LAS {major}.{minor} is not read, only 1.0 to 1.4",
                major,
                minor
            )));
        }
        let size = u64::from(header.u16(94));
        let least = match minor {
            4 => 375,
            3 => 235,
            _ => 227,
        };
        let points_at = u64::from(header.u32(96));
        if size < least || points_at < size || points_at > length {
            return Err(invalid(
                "its LAS header states sizes that do not fit the file",
            ));
        }
        if minor == 4 {
            bytes.read_exact(&mut header.0[227..]).map_err(short)?;
        }
        let compressed = header.0[104] & 0x80 != 0;
        let format = header.0[104] & 0x3f;
        let record = header.u16(105);
        let least = RECORD_LENGTHS.get(usize::from(format)).ok_or_else(|| {
            unsupported(message!("LAS point format {format} is not read", format))
        })?;
        if record < *least {
            return Err(invalid(message!(
                "its points of format {format} are {record} bytes long, less than {least}",
                format,
                record,
                least
            )));
        }
        let count = match (minor, header.u32(107)) {
            (4, legacy) => {
                let count = header.u64(247);
                if legacy != 0 && u64::from(legacy) != count {
                    return Err(invalid("its LAS header states two numbers of points"));
                }
                count
            }
            (_, count) => u64::from(count),
        };
        let (scale, offset) = (header.f64s(131), header.f64s(155));
        if scale
            .iter()
            .any(|scale| !(scale.is_finite() && *scale > 0.0))
            || !offset.iter().all(|offset| offset.is_finite())
        {
            return Err(invalid(
                "its LAS header states a scale that is not positive or an offset that is no number",
            ));
        }
        let data = length - points_at;
        if compressed {
            if count > data.saturating_mul(MOST_POINTS_A_BYTE) {
                return Err(invalid(message!(
                    "it states {count} compressed points in {data} bytes",
                    count,
                    data
                )));
            }
        } else if count
            .checked_mul(u64::from(record))
            .is_none_or(|needed| needed > data)
        {
            return Err(invalid(message!(
                "it states {count} points of {record} bytes in {data} bytes",
                count,
                record,
                data
            )));
        }
        let mut records = Records::default();
        records.before_points(&mut bytes, (size, points_at), header.u32(100))?;
        if minor == 4 {
            records.after_points(
                &mut bytes,
                (header.u64(235), length),
                u64::from(header.u32(243)),
            )?;
        }
        let compression = match (compressed, records.laszip) {
            (false, _) => None,
            (true, None) => return Err(invalid("its points are compressed, and nothing says how")),
            (true, Some(record_data)) => Some(record_data),
        };
        if let Some(vlr) = &compression
            && vlr.items_size() != u64::from(record)
        {
            return Err(invalid(
                "its compressed points are of another length than it states",
            ));
        }
        let stated = match (records.text, records.keys) {
            (Some(text), _) => from_text(&text),
            (None, Some(keys)) => from_geo_keys(&keys),
            (None, None) => Stated::Nothing,
        };
        Ok((
            Self {
                bytes,
                points_at,
                count,
                format,
                record,
                scale,
                offset,
                compression,
            },
            stated,
        ))
    }

    pub(crate) fn is_compressed(&self) -> bool {
        self.compression.is_some()
    }

    pub(crate) fn count(&self) -> u64 {
        self.count
    }

    pub(crate) fn read(mut self, take: &mut Take<'_>) -> Result<PointTally, PointCloudFileError> {
        let half = self.scale.map(|scale| scale / 2.0);
        let mut tally = PointTally {
            rounding_metres: (half[0].hypot(half[1])).hypot(half[2]),
            ..PointTally::default()
        };
        self.bytes.seek(SeekFrom::Start(self.points_at))?;
        let record = usize::from(self.record);
        let mut buffer = vec![0; record * BLOCK];
        let mut left = self.count;
        let point = Point {
            format: self.format,
            scale: self.scale,
            offset: self.offset,
        };
        let mut source: Box<Source> = if let (Some(vlr), 1..) = (self.compression, self.count) {
            let mut points = LasZipDecompressor::new(self.bytes, vlr)
                .map_err(|error| invalid(message!("its points cannot be read: {error}", error)))?;
            Box::new(move |block| points.decompress_many(block))
        } else {
            let mut bytes = self.bytes;
            Box::new(move |block| bytes.read_exact(block))
        };
        while left > 0 {
            let points = usize::try_from(left).unwrap_or(BLOCK).min(BLOCK);
            let block = &mut buffer[..points * record];
            source(block).map_err(|error| {
                invalid(message!(
                    "its points end after {left} of {count}: {error}",
                    left = self.count - left,
                    count = self.count,
                    error
                ))
            })?;
            for bytes in block.chunks_exact(record) {
                match point.of(bytes) {
                    Some(at) => {
                        tally.points += 1;
                        take(at)?;
                    }
                    None => tally.skipped += 1,
                }
            }
            left -= points as u64;
        }
        Ok(tally)
    }
}

/// Fills a block with the next points' records.
type Source = dyn FnMut(&mut [u8]) -> std::io::Result<()>;

/// How a point record is read.
struct Point {
    format: u8,
    scale: [f64; 3],
    offset: [f64; 3],
}

impl Point {
    /// The point's coordinates, unless it is marked as no measurement of a
    /// surface: synthetic, withheld, or classed as low (7) or high (18)
    /// noise.
    fn of(&self, bytes: &[u8]) -> Option<[f64; 3]> {
        let (synthetic, withheld, class) = if self.format >= 6 {
            (bytes[15] & 1 != 0, bytes[15] & 4 != 0, bytes[16])
        } else {
            (
                bytes[15] & 0x20 != 0,
                bytes[15] & 0x80 != 0,
                bytes[15] & 0x1f,
            )
        };
        if synthetic || withheld || matches!(class, 7 | 18) {
            return None;
        }
        let axis = |axis: usize| {
            let at = axis * 4;
            let stored =
                i32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]);
            f64::from(stored).mul_add(self.scale[axis], self.offset[axis])
        };
        Some([axis(0), axis(1), axis(2)])
    }
}

/// The records beside the points that are read.
#[derive(Default)]
struct Records {
    laszip: Option<LazVlr>,
    text: Option<String>,
    keys: Option<Vec<u8>>,
}

impl Records {
    fn before_points(
        &mut self,
        bytes: &mut Bytes,
        (mut at, end): (u64, u64),
        count: u32,
    ) -> Result<(), PointCloudFileError> {
        for _ in 0..count {
            let mut head = [0; 54];
            if at + 54 > end {
                return Err(invalid("its records before the points overrun them"));
            }
            bytes.seek(SeekFrom::Start(at))?;
            bytes.read_exact(&mut head)?;
            let length = u64::from(u16::from_le_bytes([head[20], head[21]]));
            at += 54 + length;
            if at > end {
                return Err(invalid("its records before the points overrun them"));
            }
            self.take(bytes, &head[2..20], length)?;
        }
        Ok(())
    }

    fn after_points(
        &mut self,
        bytes: &mut Bytes,
        (mut at, end): (u64, u64),
        count: u64,
    ) -> Result<(), PointCloudFileError> {
        for _ in 0..count {
            let mut head = [0; 60];
            let overrun = || invalid("its records after the points overrun the file");
            if at.checked_add(60).is_none_or(|next| next > end) {
                return Err(overrun());
            }
            bytes.seek(SeekFrom::Start(at))?;
            bytes.read_exact(&mut head)?;
            let mut length = [0; 8];
            length.copy_from_slice(&head[20..28]);
            let length = u64::from_le_bytes(length);
            at = (at + 60)
                .checked_add(length)
                .filter(|next| *next <= end)
                .ok_or_else(overrun)?;
            self.take(bytes, &head[2..20], length)?;
        }
        Ok(())
    }

    /// Reads the record `name` (its user and number) where it is one of
    /// those needed.
    fn take(
        &mut self,
        bytes: &mut Bytes,
        name: &[u8],
        length: u64,
    ) -> Result<(), PointCloudFileError> {
        let user = name[..16]
            .split(|byte| *byte == 0)
            .next()
            .unwrap_or_default();
        let id = u16::from_le_bytes([name[16], name[17]]);
        let wanted = matches!(
            (user, id),
            (b"laszip encoded", 22204) | (b"LASF_Projection", 2112 | 34735)
        );
        if !wanted {
            return Ok(());
        }
        if length > LONGEST_RECORD {
            return Err(invalid(message!("its record {id} is over 1 MiB", id)));
        }
        let mut data = Vec::new();
        bytes.by_ref().take(length).read_to_end(&mut data)?;
        match id {
            22204 => {
                self.laszip = Some(LazVlr::read_from(data.as_slice()).map_err(|error| {
                    invalid(message!("how its points are compressed: {error}", error))
                })?);
            }
            2112 => self.text = Some(String::from_utf8_lossy(&data).into_owned()),
            _ => self.keys = Some(data),
        }
        Ok(())
    }
}
