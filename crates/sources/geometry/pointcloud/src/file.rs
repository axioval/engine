//! A point cloud file, opened: what it states, and its points one by one.

use std::io::{BufReader, Read, Seek, SeekFrom};

use sha2::{Digest, Sha256};

use crate::crs::Stated;
use crate::error::{PointCloudFileError, invalid};
use crate::{e57, las};

/// Bytes a point cloud is read from: a file, or a buffer in memory.
pub trait PointCloudBytes: Read + Seek + Send + Sync {}

impl<T: Read + Seek + Send + Sync> PointCloudBytes for T {}

pub(crate) type Bytes = BufReader<Box<dyn PointCloudBytes>>;

/// The format of a point cloud file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointCloudFormat {
    /// LAS, 1.0 to 1.4.
    Las,
    /// LAS with its points compressed.
    Laz,
    /// E57 (ASTM E2807).
    E57,
}

impl PointCloudFormat {
    /// `LAS`, `LAZ` or `E57`.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Las => "LAS",
            Self::Laz => "LAZ",
            Self::E57 => "E57",
        }
    }
}

/// How many points a file held, and how its coordinates were rounded.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PointTally {
    /// Points handed out.
    pub points: u64,
    /// Points left out because the file marks them as no measurement of a
    /// surface: withheld, synthetic or classed as noise (LAS), or invalid
    /// (E57).
    pub skipped: u64,
    /// The farthest, in metres, any coordinate handed out may lie from the
    /// one that was scanned, only because the file rounds what it stores.
    pub rounding_metres: f64,
}

/// A point, in metres, in the file's coordinates.
pub(crate) type Take<'a> = dyn FnMut([f64; 3]) -> Result<(), PointCloudFileError> + 'a;

enum Points {
    Las(las::Las),
    E57(Box<e57::E57>),
}

/// An opened LAS, LAZ or E57 file: its statements are read, its points not
/// yet.
pub struct PointCloudFile {
    format: PointCloudFormat,
    sha256: String,
    stated: Stated,
    count: u64,
    points: Points,
}

impl PointCloudFile {
    /// Opens a file by its bytes, told apart by their signature, and hashes
    /// it. Reads no point.
    ///
    /// # Errors
    ///
    /// Bytes that are no such file, or whose header contradicts itself or
    /// the bytes' length.
    pub fn open(bytes: impl PointCloudBytes + 'static) -> Result<Self, PointCloudFileError> {
        let mut bytes: Bytes = BufReader::with_capacity(1 << 18, Box::new(bytes));
        let sha256 = digest(&mut bytes)?;
        bytes.seek(SeekFrom::Start(0))?;
        let mut signature = [0; 8];
        bytes
            .read_exact(&mut signature)
            .map_err(|_| invalid("it is no LAS, LAZ or E57 file: it is too short"))?;
        bytes.seek(SeekFrom::Start(0))?;
        if &signature == b"ASTM-E57" {
            let (points, stated) = e57::E57::open(bytes)?;
            return Ok(Self {
                format: PointCloudFormat::E57,
                sha256,
                stated,
                count: points.count(),
                points: Points::E57(Box::new(points)),
            });
        }
        if signature.starts_with(b"LASF") {
            let (points, stated) = las::Las::open(bytes)?;
            return Ok(Self {
                format: if points.is_compressed() {
                    PointCloudFormat::Laz
                } else {
                    PointCloudFormat::Las
                },
                sha256,
                stated,
                count: points.count(),
                points: Points::Las(points),
            });
        }
        Err(invalid("it is no LAS, LAZ or E57 file"))
    }

    /// The file's format.
    #[must_use]
    pub fn format(&self) -> PointCloudFormat {
        self.format
    }

    /// The SHA-256 of the file's bytes, in hexadecimal.
    #[must_use]
    pub fn sha256(&self) -> &str {
        &self.sha256
    }

    /// How many points the file says it holds.
    #[must_use]
    pub fn stated_points(&self) -> u64 {
        self.count
    }

    /// The coordinate reference system the file names, by its EPSG codes in
    /// a form [`ReferenceSystem::parse`](axioval_engine::ReferenceSystem)
    /// reads; `None` when it states none.
    ///
    /// # Errors
    ///
    /// Why what it states is not read.
    pub fn reference_system(&self) -> Result<Option<&str>, &str> {
        match &self.stated {
            Stated::Nothing => Ok(None),
            Stated::Codes(name) => Ok(Some(name)),
            Stated::OtherUnit => Err("its coordinates are stated in another unit than metres"),
            Stated::Unreadable(why) => Err(why),
        }
    }

    /// Whether the file states that its coordinates are in another unit
    /// than metres, which every point is read in.
    #[must_use]
    pub fn states_other_unit(&self) -> bool {
        self.stated == Stated::OtherUnit
    }

    /// Hands every point to `take`, in metres in the file's coordinates, in
    /// the order the file holds them; a cloud's pose is applied.
    ///
    /// # Errors
    ///
    /// Points that cannot be read, and whatever `take` refuses.
    pub fn read(
        self,
        mut take: impl FnMut([f64; 3]) -> Result<(), PointCloudFileError>,
    ) -> Result<PointTally, PointCloudFileError> {
        match self.points {
            Points::Las(las) => las.read(&mut take),
            Points::E57(e57) => e57.read(&mut take),
        }
    }
}

fn digest(bytes: &mut Bytes) -> Result<String, PointCloudFileError> {
    use std::fmt::Write as _;
    let mut hash = Sha256::new();
    let mut buffer = vec![0; 1 << 18];
    loop {
        let read = bytes.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hash.update(&buffer[..read]);
    }
    let mut text = String::with_capacity(64);
    for byte in hash.finalize() {
        let _ = write!(text, "{byte:02x}");
    }
    Ok(text)
}
