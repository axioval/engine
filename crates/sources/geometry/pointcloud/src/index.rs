//! The points of the clouds near a model's bodies, held in cubes.
//!
//! A cloud has far more points than a check needs, so the cubes near the
//! bodies' surfaces are marked first and only points in them are kept, each
//! as three single-precision offsets from its cube's corner: 12 bytes, exact
//! to a ten-millionth of a metre. What is held is counted as it grows; past
//! the limit the clouds are refused, whatever the order of their points.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::sync::{Arc, OnceLock};

use axioval_engine::memory::Held;
use axioval_engine::{
    Apart, Asked, BodySurface, ContentDigest, ContentHasher, MeasuredContent, MemoryBudget,
    POINT_CLOUD_LOCATOR_PREFIX, PointCloudError, PointCloudService, ScanDistanceEvidence,
    ScanDistanceRequest, ScanShapeEvidence, ScanSideEvidence, ScanSideRequest,
};

use axioval_ir::ObjectId;

use crate::error::{PointCloudFileError, invalid};
use crate::triangle::{Vector, distance};

type Key = [i32; 3];
type Cubes = HashMap<Key, Vec<[f32; 3]>, foldhash::fast::FixedState>;

/// Bytes a cube takes beside its points: its key, its list and the table's
/// spare room.
const CUBE_BYTES: u64 = 72;
const POINT_BYTES: u64 = 12;

/// What every measurement adds to a cloud's error for the arithmetic done
/// on a point: its offset stored in single precision (half of 2^-24 m an
/// axis) and the rounding of sums of coordinates of a local frame.
const ARITHMETIC: f64 = 1e-6;

/// One cloud of an index: which file it is, and how far any of its points
/// may lie from the surface it was scanned on, everything included.
#[derive(Clone, Debug, PartialEq)]
pub struct Cloud {
    /// The SHA-256 of its file.
    pub sha256: String,
    /// Its error, in metres: the stated accuracy, the file's rounding and
    /// its placement's.
    pub error_metres: f64,
}

/// Collects the points near bodies.
pub struct ScanIndexBuilder {
    reach: f64,
    edge: f64,
    cubes: Cubes,
    bytes: u64,
    budget: Option<Arc<MemoryBudget>>,
    /// The largest coordinate of a point kept.
    farthest: f64,
    kept: u64,
}

impl ScanIndexBuilder {
    /// An index of the points within `reach_metres` of the surfaces to be
    /// named, held against `budget`.
    ///
    /// # Errors
    ///
    /// A reach that is not a positive length.
    pub fn new(
        reach_metres: f64,
        budget: Option<Arc<MemoryBudget>>,
    ) -> Result<Self, PointCloudFileError> {
        if !(reach_metres.is_finite() && reach_metres > 0.0) {
            return Err(invalid(message!(
                "a reach of {reach_metres} m is no positive length",
                reach_metres
            )));
        }
        Ok(Self {
            reach: reach_metres,
            edge: reach_metres.clamp(0.1, 1.0),
            cubes: Cubes::default(),
            bytes: 0,
            budget,
            farthest: 0.0,
            kept: 0,
        })
    }

    /// Keeps the points near `surface` too.
    ///
    /// # Errors
    ///
    /// The cubes near the surfaces alone pass the budget.
    pub fn near(&mut self, surface: &BodySurface) -> Result<(), PointCloudFileError> {
        for triangle in surface.triangles() {
            let corners = triangle.map(|index| surface.positions()[index as usize]);
            let ends = |pick: fn(f64, f64) -> f64, grow: f64| {
                [0, 1, 2].map(|axis| {
                    let most = pick(pick(corners[0][axis], corners[1][axis]), corners[2][axis]);
                    key((most + grow) / self.edge)
                })
            };
            let (low, high) = (ends(f64::min, -self.reach), ends(f64::max, self.reach));
            self.mark(low, high, corners)?;
        }
        Ok(())
    }

    /// Marks the cubes from `low` to `high` within reach of the triangle,
    /// halving the box until it is one cube or out of reach.
    fn mark(
        &mut self,
        low: Key,
        high: Key,
        corners: [Vector; 3],
    ) -> Result<(), PointCloudFileError> {
        let half = [0, 1, 2]
            .map(|axis| (f64::from(high[axis]) - f64::from(low[axis]) + 1.0) * self.edge / 2.0);
        let middle = [0, 1, 2].map(|axis| f64::from(low[axis]).mul_add(self.edge, half[axis]));
        let corner = half[0].hypot(half[1]).hypot(half[2]);
        if distance(middle, corners) > self.reach + corner + ARITHMETIC {
            return Ok(());
        }
        let widest = (0..3)
            .max_by_key(|axis| i64::from(high[*axis]) - i64::from(low[*axis]))
            .unwrap_or(0);
        if low[widest] == high[widest] {
            if let std::collections::hash_map::Entry::Vacant(cube) = self.cubes.entry(low) {
                cube.insert(Vec::new());
                self.count(CUBE_BYTES)?;
            }
            return Ok(());
        }
        let split = low[widest] + (high[widest] - low[widest]) / 2;
        let (mut below, mut above) = (high, low);
        below[widest] = split;
        above[widest] = split + 1;
        self.mark(low, below, corners)?;
        self.mark(above, high, corners)
    }

    /// Counts `bytes` more, against the budget.
    fn count(&mut self, bytes: u64) -> Result<(), PointCloudFileError> {
        self.bytes += bytes;
        if let Some(budget) = &self.budget
            && budget.check(self.bytes).is_err()
        {
            return Err(PointCloudFileError::TooLarge(message!(
                "the points within {reach} m of the model's bodies take more than the check's memory budget of {limit}",
                reach = self.reach,
                limit = size(budget.limit())
            )));
        }
        Ok(())
    }

    /// Keeps `point`, in the coordinates of the surfaces, if it lies near
    /// one.
    ///
    /// # Errors
    ///
    /// The points kept pass the budget.
    pub fn push(&mut self, point: [f64; 3]) -> Result<(), PointCloudFileError> {
        let at = point.map(|part| key(part / self.edge));
        let Some(cube) = self.cubes.get_mut(&at) else {
            return Ok(());
        };
        let before = cube.capacity();
        cube.push(offset(point, at, self.edge));
        let grown = (cube.capacity() - before) as u64;
        self.kept += 1;
        self.farthest = point
            .iter()
            .fold(self.farthest, |most, part| most.max(part.abs()));
        if grown > 0 {
            self.count(grown * POINT_BYTES)?;
        }
        Ok(())
    }

    /// How many points are kept.
    #[must_use]
    pub fn kept(&self) -> u64 {
        self.kept
    }

    /// The largest coordinate of a point kept, in metres.
    #[must_use]
    pub fn farthest_metres(&self) -> f64 {
        self.farthest
    }

    /// The index of what was kept, of the clouds `clouds`.
    ///
    /// # Errors
    ///
    /// No cloud, or one whose error is not a length.
    pub fn finish(mut self, clouds: &[Cloud]) -> Result<ScanIndex, PointCloudFileError> {
        let error = clouds
            .iter()
            .fold(0.0_f64, |most, cloud| most.max(cloud.error_metres));
        if clouds.is_empty()
            || !clouds
                .iter()
                .all(|cloud| cloud.error_metres.is_finite() && cloud.error_metres >= 0.0)
        {
            return Err(invalid("a point cloud needs an accuracy that is a length"));
        }
        let mut bytes = self.cubes.len() as u64 * CUBE_BYTES;
        for cube in self.cubes.values_mut() {
            cube.shrink_to_fit();
            bytes += cube.capacity() as u64 * POINT_BYTES;
        }
        let mut locator = String::from(POINT_CLOUD_LOCATOR_PREFIX);
        for cloud in clouds {
            let _ = write!(locator, ";sha256={}", cloud.sha256);
        }
        Ok(ScanIndex {
            reach: self.reach,
            edge: self.edge,
            // Far out, coordinates themselves round to more.
            error: error + ARITHMETIC + 16.0 * f64::EPSILON * self.farthest,
            cubes: self.cubes,
            kept: self.kept,
            bytes,
            locator,
            digest: OnceLock::new(),
            _held: self.budget.map(|budget| budget.hold(bytes)),
        })
    }
}

/// The points of some clouds near a model's bodies, measured against as the
/// engine's [`PointCloudService`].
pub struct ScanIndex {
    reach: f64,
    edge: f64,
    error: f64,
    cubes: Cubes,
    kept: u64,
    bytes: u64,
    locator: String,
    /// The digest of all it answers from, taken once.
    digest: OnceLock<ContentDigest>,
    _held: Option<Held>,
}

/// It names no object: a request states the body, and the answer rests on
/// that and the points held.
impl MeasuredContent for ScanIndex {
    fn state(&self) -> ContentDigest {
        *self.digest.get_or_init(|| {
            // The points of the files within these cubes, whichever bodies
            // the cubes were marked for.
            let mut cubes: Vec<Key> = self.cubes.keys().copied().collect();
            cubes.sort_unstable();
            let mut hasher = ContentHasher::default();
            hasher.shown(&("point-cloud", env!("CARGO_PKG_VERSION"), &self.locator));
            hasher.shown(&(self.reach, self.edge, self.error, self.kept));
            hasher.number(cubes.len() as u64);
            hasher.indices(cubes.iter().flatten().map(|at| at.cast_unsigned()));
            hasher.finish()
        })
    }
    fn object(&self, _: &ObjectId) -> ContentDigest {
        self.state()
    }
    fn every(&self) -> ContentDigest {
        self.state()
    }
    fn apart(&self, _: &Apart) -> bool {
        false
    }
    fn ask_again(&self, _: Asked<'_>) {}
}

impl ScanIndex {
    /// How many points it holds.
    #[must_use]
    pub fn points(&self) -> u64 {
        self.kept
    }

    /// The bytes it holds them in.
    #[must_use]
    pub fn bytes(&self) -> u64 {
        self.bytes
    }

    /// How far any point may lie from the surface it was scanned on.
    pub(crate) fn error(&self) -> f64 {
        self.error
    }

    pub(crate) fn locator(&self) -> &str {
        &self.locator
    }

    /// Refuses a reach farther than points are held.
    pub(crate) fn within(&self, reach: f64) -> Result<(), PointCloudError> {
        if reach > self.reach {
            return Err(PointCloudError::Unavailable(message!(
                "their points are held within {held} m of the bodies, and {reach} m is asked",
                held = self.reach,
                reach
            )));
        }
        Ok(())
    }

    /// Hands the points of every cube between `low` and `high` that `wanted`
    /// takes, by its middle and half its diagonal, to `visit`, in no order.
    pub(crate) fn visit(
        &self,
        (low, high): (Vector, Vector),
        wanted: impl Fn(Vector, f64) -> bool,
        mut visit: impl FnMut(&mut dyn Iterator<Item = Vector>),
    ) {
        let (low, high) = (
            low.map(|part| key(part / self.edge)),
            high.map(|part| key(part / self.edge)),
        );
        let corner = self.edge * 3.0_f64.sqrt() / 2.0;
        let mut cube = |at: Key, points: &[[f32; 3]]| {
            let base = at.map(|part| f64::from(part) * self.edge);
            let middle = base.map(|part| part + self.edge / 2.0);
            if points.is_empty() || !wanted(middle, corner) {
                return;
            }
            visit(
                &mut points
                    .iter()
                    .map(|point| [0, 1, 2].map(|axis| base[axis] + f64::from(point[axis]))),
            );
        };
        let wide = |axis: usize| (i64::from(high[axis]) - i64::from(low[axis]) + 1).unsigned_abs();
        let asked = wide(0).saturating_mul(wide(1)).saturating_mul(wide(2));
        if asked > self.cubes.len() as u64 {
            for (at, points) in &self.cubes {
                if (0..3).all(|axis| (low[axis]..=high[axis]).contains(&at[axis])) {
                    cube(*at, points);
                }
            }
            return;
        }
        for x in low[0]..=high[0] {
            for y in low[1]..=high[1] {
                for z in low[2]..=high[2] {
                    if let Some(points) = self.cubes.get(&[x, y, z]) {
                        cube([x, y, z], points);
                    }
                }
            }
        }
    }
}

impl PointCloudService for ScanIndex {
    fn content(&self) -> Option<&dyn MeasuredContent> {
        Some(self)
    }

    fn measure_scanned_side(
        &self,
        request: &ScanSideRequest,
    ) -> Result<ScanSideEvidence, PointCloudError> {
        crate::side::measure(self, request)
    }

    fn measure_scanned_shape(
        &self,
        request: &ScanSideRequest,
        edge_metres: f64,
    ) -> Result<ScanShapeEvidence, PointCloudError> {
        crate::shape::measure(self, request, edge_metres)
    }

    fn measure_scanned_distance(
        &self,
        request: &ScanDistanceRequest,
    ) -> Result<ScanDistanceEvidence, PointCloudError> {
        crate::distance::measure(self, request)
    }
}

/// The cube a coordinate, in cubes, lies in; one past every cube marked for
/// what lies beyond them.
#[allow(clippy::cast_possible_truncation)] // Saturates, as meant.
fn key(cubes: f64) -> i32 {
    cubes.floor() as i32
}

#[allow(clippy::cast_possible_truncation)] // Single precision, as meant.
fn offset(point: [f64; 3], at: Key, edge: f64) -> [f32; 3] {
    [0, 1, 2].map(|axis| f64::from(at[axis]).mul_add(-edge, point[axis]) as f32)
}

/// Bytes as a budget prints them.
#[allow(clippy::cast_precision_loss)] // Printed to a tenth.
fn size(bytes: u64) -> String {
    let mebibytes = bytes as f64 / f64::from(1 << 20);
    if mebibytes < 1024.0 {
        message!("{mebibytes:.1} MiB", mebibytes)
    } else {
        message!("{mebibytes:.1} GiB", mebibytes = mebibytes / 1024.0)
    }
}
