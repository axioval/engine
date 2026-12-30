//! What a check asked and was answered, for a host to read (#690).
//!
//! The store holds the answers to the questions rules asked and to no other: a
//! question that is not here was not asked, which says nothing about the
//! model. An answer goes with the revision it was measured on, so a host reads
//! those given since a [`KeptMark`] it set before that revision's check.

use std::any::Any;
use std::collections::BTreeMap;
use std::fmt::Display;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use axioval_ir::contract::ScalarValue;
use axioval_ir::{Evidence, ObjectId};
use serde_json::{Map, json};

use super::{Entry, KeptMeasurements, lock};
use crate::barrier::BarrierEvidence;
use crate::boundary_coverage::BoundaryCoverage;
use crate::circulation::CirculationMap;
use crate::contact::ContactEvidence;
use crate::corridor_end::CorridorEnds;
use crate::coverage::CoverageEvidence;
use crate::derived_relationships::DerivedEdges;
use crate::driving::{Drive, DrivingOutcome};
use crate::facade_area::{EnclosedVolume, FacadeArea, FacadeFaces};
use crate::farthest_place::FarthestPlace;
use crate::free_space::{
    ClearanceOutcome, ContainmentOutcome, FreeAreaEvidence, FreeFloorEvidence, LargestDiscEstimate,
    PlacementOutcome, SupportCoverageOutcome,
};
use crate::guard::GuardEvidence;
use crate::linear_quantity::LinearQuantityEvidence;
use crate::local_height::LocalHeights;
use crate::metric_routing::{
    FarthestPointOutcome, ForcedWalkOutcome, LengthInterval, MetricRouteOutcome,
    NearestTargetOutcome, PathTrace,
};
use crate::narrow_way::NarrowWays;
use crate::plan_area::{ElevationCover, FootprintOutline, FootprintPerimeter, PlanArea};
use crate::plan_span::{
    PlanCentre, PlanLength, PlanOutline, PlanRecesses, PlanRectangle, PlanSection,
};
use crate::point_cloud::{ScanDistanceEvidence, ScanShapeEvidence, ScanSideEvidence};
use crate::proximity::{
    BodyVolume, DrainageEvidence, DrainagePath, FaceDistanceEvidence, HeightAbove,
    HeightAboveEvidence, LineDistanceEvidence, OverlapAlongEvidence, ProjectedDistanceEvidence,
    ProximityEvidence, RegionDistanceEvidence, VolumeInterval,
};
use crate::rail_ends::RailEndsEvidence;
use crate::region_cover::RegionCover;
use crate::route_legs::RouteLegs;
use crate::setback::SetbackArea;
use crate::side_distance::{SideDistances, SidePresence};
use crate::sight::{SightEvidence, SightView, SkyObstruction};
use crate::space::{
    BoundaryGap, CapCoverage, ClearHeightEvidence, FloorAreaByHeight, SpaceOverlap, SupportCounts,
    UnallocatedRegion,
};
use crate::walkability::WalkabilitySnapshot;
use crate::walking_surface::{
    ClearWidthEvidence, ClearanceBelow, HandrailEvidence, Headroom, LandingClearWidthEvidence,
    LandingEvidence, MeasuredInterval, SlopedSurface, TreadFlight,
};
use crate::zone_area::ZoneArea;
use crate::{
    BarrierError, BoundaryCoverageError, ComputedBy, ContactError, DrivingError, FacadeAreaError,
    FaceDistanceError, FreeSpaceError, GuardError, LinearQuantityError, MetricRoutingError,
    PlanAreaError, PlanSpanError, PointCloudError, ProximityError, SightError, SpaceError,
    WalkabilityError, WalkingSurfaceError,
};

/// A moment in the life of a store ([`KeptMeasurements::mark`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct KeptMark(u64);

/// What a number of an answer is counted in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[non_exhaustive]
pub enum KeptUnit {
    /// Metres.
    Metre,
    /// Square metres.
    SquareMetre,
    /// Cubic metres.
    CubicMetre,
    /// Radians.
    Radian,
    /// A share, from none at 0 to all at 1.
    Share,
}

impl KeptUnit {
    /// The unit as packages and files of results write it; `None` for a plain
    /// number.
    #[must_use]
    pub fn symbol(self) -> Option<&'static str> {
        match self {
            Self::Metre => Some("m"),
            Self::SquareMetre => Some("m2"),
            Self::CubicMetre => Some("m3"),
            Self::Radian => Some("rad"),
            Self::Share => None,
        }
    }
}

/// A number of an answer: sure to lie between two bounds, which are the same
/// where it is known exactly.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct KeptQuantity {
    /// What it is, such as `width`.
    pub name: &'static str,
    /// Of which object, where an answer tells of several.
    pub object: Option<ObjectId>,
    /// The least it can be.
    pub lower: f64,
    /// The most it can be.
    pub upper: f64,
    /// What both are counted in.
    pub unit: KeptUnit,
}

/// One question a check asked, and its answer
/// ([`KeptMeasurements::answers_since`]).
#[derive(Clone)]
pub struct KeptAnswer(Arc<Entry>, Told);

impl std::fmt::Debug for KeptAnswer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("KeptAnswer")
            .field("service", &self.service())
            .field("question", &self.question())
            .field("asked", &self.asked().collect::<Vec<_>>())
            .field("quantities", &self.quantities())
            .field("refusal", &self.refusal())
            .finish_non_exhaustive()
    }
}

impl KeptAnswer {
    /// The service that was asked, as
    /// [`KeptStatistics::service`](super::KeptStatistics::service) names it.
    #[must_use]
    pub fn service(&self) -> &'static str {
        self.0.question.0
    }

    /// What it was asked, as
    /// [`KeptStatistics::question`](super::KeptStatistics::question) names it.
    #[must_use]
    pub fn question(&self) -> &'static str {
        self.0.question.1
    }

    /// The request with everything it states, in the words of the engine's
    /// source; `{0}` stands for the first of [`Self::asked`]. For a person to
    /// read: it may be worded otherwise in another version.
    #[must_use]
    pub fn request(&self) -> &str {
        &self.0.request
    }

    /// The objects the request names, in its order. A list to be searched, such
    /// as every wall for the obstacles of a room, is left out here and in
    /// [`Self::request`] and [`Self::answer`]: the answer holds for other lists
    /// too, and [`Self::read`] tells which of them it was measured from.
    pub fn asked(&self) -> impl Iterator<Item = &ObjectId> {
        self.0.asked.iter().map(AsRef::as_ref)
    }

    /// The objects whose geometry it was measured from. Where
    /// [`Self::read_everything`], every other object was looked at as well.
    pub fn read(&self) -> impl Iterator<Item = &ObjectId> {
        self.0.objects.iter().map(|(object, _)| object.as_ref())
    }

    /// Whether it was measured from the geometry as a whole.
    #[must_use]
    pub fn read_everything(&self) -> bool {
        self.0.every.is_some()
    }

    /// The numbers of the answer, none where it is a place, an outline or a
    /// choice: [`Self::answer`] has those.
    #[must_use]
    pub fn quantities(&self) -> &[KeptQuantity] {
        &self.1.quantities
    }

    /// Why it could not be measured, where it could not.
    #[must_use]
    pub fn refusal(&self) -> Option<&str> {
        self.1.refusal.as_deref()
    }

    /// The evidence the answer states.
    #[must_use]
    pub fn evidence(&self) -> &[Evidence] {
        &self.1.evidence
    }

    /// The answer itself, `None` where it is no `T`: the type the service's
    /// handle returns, such as `Result<ClearWidthEvidence,
    /// WalkingSurfaceError>`.
    #[must_use]
    pub fn answer<T: 'static>(&self) -> Option<&T> {
        self.0.answer.any()?.downcast_ref()
    }
}

/// Results for a rule to read in another check, of a measurement a definition
/// package declares ([ADR 0009]).
///
/// [ADR 0009]: https://github.com/axioval/engine/blob/main/docs/src/adr-0009.md
#[derive(Clone, Debug)]
pub struct KeptExport<'a> {
    /// The id the measurement is declared by.
    pub measurement: &'a str,
    /// The arguments it is declared with.
    pub arguments: &'a BTreeMap<String, ScalarValue>,
    /// The host.
    pub computed_by: &'a ComputedBy,
    /// The day of the check, `YYYY-MM-DD`.
    pub date: &'a str,
    /// The models checked: `sha256:` and the digest of each file.
    pub models: &'a [String],
    /// The quantity, by its [name](KeptQuantity::name).
    pub quantity: &'a str,
}

impl KeptExport<'_> {
    /// The file of results `answers` make, as
    /// [`MeasurementResults::read`](crate::MeasurementResults::read) takes it,
    /// each object under the key `key` gives it. An answer that was refused is
    /// stated as not measured, with its reason. An answer without the quantity,
    /// and one about no object or several, is left out.
    ///
    /// # Errors
    ///
    /// Two answers about one object differ: the caller has to choose by what
    /// was [asked](KeptAnswer::request). Or the quantity comes in two units.
    pub fn write<'b>(
        &self,
        answers: impl IntoIterator<Item = &'b KeptAnswer>,
        key: impl Fn(&ObjectId) -> String,
    ) -> Result<String, String> {
        let mut results = Map::new();
        let mut unit = None;
        for answer in answers {
            for (object, result) in self.results(answer) {
                let stated = match result {
                    Err(refusal) => json!({"notMeasured": refusal}),
                    Ok(quantity) => {
                        if *unit.get_or_insert(quantity.unit) != quantity.unit {
                            return Err(message!(
                                "`{quantity}` comes in several units",
                                quantity = self.quantity
                            ));
                        }
                        json!({"lower": quantity.lower, "upper": quantity.upper})
                    }
                };
                let key = key(object);
                let same = results.get(&key).is_none_or(|held| *held == stated);
                if !same {
                    return Err(message!(
                        "`{key}` has several answers with `{quantity}`",
                        key = key,
                        quantity = self.quantity
                    ));
                }
                results.insert(key, stated);
            }
        }
        let mut file = json!({
            "format": "axioval.measurements",
            "formatVersion": "0.1.0",
            "measurement": self.measurement,
            "arguments": self.arguments,
            "computedBy": {
                "name": self.computed_by.name,
                "version": self.computed_by.version,
            },
            "date": self.date,
            "models": self.models,
            "results": results,
        });
        if let Some(sha256) = &self.computed_by.sha256 {
            file["computedBy"]["sha256"] = json!(sha256);
        }
        if let Some(symbol) = unit.and_then(KeptUnit::symbol) {
            file["unit"] = json!(symbol);
        }
        serde_json::to_string_pretty(&file).map_err(|error| error.to_string())
    }

    /// What `answer` says of the quantity, by object.
    fn results<'b>(
        &self,
        answer: &'b KeptAnswer,
    ) -> Vec<(&'b ObjectId, Result<&'b KeptQuantity, &'b str>)> {
        let mut asked = answer.asked();
        let alone = asked.next().filter(|_| asked.next().is_none());
        if let Some(refusal) = answer.refusal() {
            return alone
                .map(|object| (object, Err(refusal)))
                .into_iter()
                .collect();
        }
        let of = answer.quantities().iter();
        of.filter(|quantity| quantity.name == self.quantity)
            .filter_map(|quantity| Some((quantity.object.as_ref().or(alone)?, Ok(quantity))))
            .collect()
    }
}

impl KeptMeasurements {
    /// This moment. A host sets one before a check and then reads what the
    /// check asked with [`Self::answers_since`].
    #[must_use]
    pub fn mark(&self) -> KeptMark {
        KeptMark(lock(&self.0.state).clock)
    }

    /// Every question answered since `mark`, measured or reused, once each,
    /// by service, question and request. Nothing is measured for it.
    ///
    /// These are the answers the checks since then asked for, of the revision
    /// each of them checked. What no rule asked is not among them, and no
    /// answer here means that it was not asked, not that there is none.
    /// An answer that could not be kept is missing too
    /// ([`KeptStatistics::unkept`](super::KeptStatistics::unkept)), and so is
    /// one the store dropped for want of room.
    #[must_use]
    pub fn answers_since(&self, mark: KeptMark) -> Vec<KeptAnswer> {
        let mut entries: Vec<Arc<Entry>> = lock(&self.0.state)
            .entries
            .values()
            .flatten()
            .filter(|entry| entry.answered.load(Ordering::Relaxed) > mark.0)
            .map(Arc::clone)
            .collect();
        entries.retain(|entry| !entry.request.is_empty());
        entries.sort_by(|a, b| {
            (a.question, &a.asked, &a.request, &a.list)
                .cmp(&(b.question, &b.asked, &b.request, &b.list))
        });
        entries
            .into_iter()
            .map(|entry| {
                let told = told(&entry);
                KeptAnswer(entry, told)
            })
            .collect()
    }
}

impl super::Answer {
    fn any(&self) -> Option<&(dyn Any + Send + Sync)> {
        self.made.get()?.as_deref()
    }
}

/// What an answer tells.
#[derive(Clone, Default)]
struct Told {
    quantities: Vec<KeptQuantity>,
    refusal: Option<String>,
    evidence: Vec<Evidence>,
}

impl Told {
    fn add(
        &mut self,
        name: &'static str,
        object: Option<&ObjectId>,
        (lower, upper): (f64, f64),
        unit: KeptUnit,
    ) {
        self.quantities.push(KeptQuantity {
            name,
            object: object.cloned(),
            lower,
            upper,
            unit,
        });
    }
    fn metres(&mut self, name: &'static str, bounds: impl Bounds) {
        self.add(name, None, bounds.bounds(), KeptUnit::Metre);
    }
    fn metres_of(&mut self, object: &ObjectId, name: &'static str, bounds: impl Bounds) {
        self.add(name, Some(object), bounds.bounds(), KeptUnit::Metre);
    }
    fn area(&mut self, name: &'static str, bounds: impl Bounds) {
        self.add(name, None, bounds.bounds(), KeptUnit::SquareMetre);
    }
    fn area_of(&mut self, object: &ObjectId, name: &'static str, bounds: impl Bounds) {
        self.add(name, Some(object), bounds.bounds(), KeptUnit::SquareMetre);
    }
    fn volume(&mut self, name: &'static str, bounds: impl Bounds) {
        self.add(name, None, bounds.bounds(), KeptUnit::CubicMetre);
    }
    fn angle(&mut self, name: &'static str, bounds: impl Bounds) {
        self.add(name, None, bounds.bounds(), KeptUnit::Radian);
    }
    fn share(&mut self, name: &'static str, bounds: impl Bounds) {
        self.add(name, None, bounds.bounds(), KeptUnit::Share);
    }
}

trait Bounds {
    fn bounds(self) -> (f64, f64);
}

impl Bounds for (f64, f64) {
    fn bounds(self) -> (f64, f64) {
        self
    }
}

impl Bounds for MeasuredInterval {
    fn bounds(self) -> (f64, f64) {
        (self.lower(), self.upper())
    }
}

impl Bounds for LengthInterval {
    fn bounds(self) -> (f64, f64) {
        (self.lower_metres(), self.upper_metres())
    }
}

impl Bounds for VolumeInterval {
    fn bounds(self) -> (f64, f64) {
        (self.lower_cubic_metres(), self.upper_cubic_metres())
    }
}

impl Bounds for &PlanLength {
    fn bounds(self) -> (f64, f64) {
        (self.lower_metres(), self.upper_metres())
    }
}

/// An answer that tells its numbers.
trait Telling {
    fn tell(&self, to: &mut Told);
}

impl<T: Telling, E: Display> Telling for Result<T, E> {
    fn tell(&self, to: &mut Told) {
        match self {
            Ok(answer) => answer.tell(to),
            Err(refusal) => to.refusal = Some(refusal.to_string()),
        }
    }
}

impl<T: Telling> Telling for Vec<T> {
    fn tell(&self, to: &mut Told) {
        for answer in self {
            answer.tell(to);
        }
    }
}

/// States what each type tells.
macro_rules! telling {
    ($($name:ty: |$answer:ident, $to:ident| $tell:expr;)*) => {$(
        impl Telling for $name {
            #[allow(unused_variables)]
            fn tell(&self, $to: &mut Told) {
                let $answer = self;
                $tell
            }
        }
    )*};
}

telling! {
    BoundaryCoverage: |found, to| {
        let area = |area: &crate::boundary_coverage::SurfaceAreaInterval| {
            (area.lower_square_metres(), area.upper_square_metres())
        };
        to.area("surface", area(&found.surface_area()));
        to.area("covered", area(&found.covered_area()));
        to.area("uncovered", area(&found.uncovered_area()));
        to.area("overlap", area(&found.overlap_area()));
        let share = found.covered_share();
        to.share("covered-share", (share.lower(), share.upper()));
        to.evidence.push(found.evidence().clone());
    };
    ContactEvidence: |found, to| {
        to.area("whole", found.whole_area_bounds());
        to.area("contact", found.contact_area_bounds());
        if let Some(nearest) = found.nearest_distance_bounds() {
            to.metres("nearest", nearest);
        }
        to.evidence.push(found.evidence().clone());
    };
    Drive: |found, to| {
        if let DrivingOutcome::Reached { length } = found.outcome {
            to.metres_of(&found.target, "length", (length, length));
        }
        to.evidence.push(found.evidence.clone());
    };
    NarrowWays: |found, to| {
        to.metres("narrowest", found.narrowest);
        for place in &found.places {
            to.metres("width", place.width);
            to.metres("length", place.length);
        }
        to.evidence.push(found.evidence.clone());
    };
    FacadeArea: |found, to| {
        to.area("area", (found.lower_square_metres(), found.upper_square_metres()));
        to.evidence.push(found.evidence().clone());
    };
    FacadeFaces: |found, to| {
        for face in found.faces() {
            to.area("face", face.area_square_metres());
        }
        to.evidence.push(found.evidence().clone());
    };
    EnclosedVolume: |found, to| {
        to.volume("volume", found.cubic_metres());
        to.evidence.push(found.evidence().clone());
    };
    ClearanceOutcome: |found, to| ();
    PlacementOutcome: |found, to| ();
    ContainmentOutcome: |found, to| ();
    SupportCoverageOutcome: |found, to| {
        let (Self::Supported(found) | Self::Unsupported(found)) = found;
        to.evidence.push(found.evidence().clone());
    };
    FreeAreaEvidence: |found, to| {
        let area = found.available_area();
        to.area("area", (area.lower_square_metres(), area.upper_square_metres()));
        to.evidence.push(found.evidence().clone());
    };
    FreeFloorEvidence: |found, to| {
        let area = found.area();
        to.area("area", (area.lower_square_metres(), area.upper_square_metres()));
        to.evidence.push(found.evidence().clone());
    };
    LargestDiscEstimate: |found, to| {
        to.metres("radius", (found.fits_radius_metres(), found.exceeds_radius_metres()));
    };
    CirculationMap: |found, to| to.evidence.push(found.evidence().clone());
    GuardEvidence: |found, to| to.evidence.push(found.evidence().clone());
    BarrierEvidence: |found, to| to.evidence.push(found.evidence.clone());
    LinearQuantityEvidence: |found, to| {
        let measured = found.measured();
        to.metres("length", (measured.lower_metres(), measured.upper_metres()));
        if let Some(height) = found.clear_height() {
            to.metres("clear-height", (height.lower_metres(), height.upper_metres()));
        }
        to.evidence.push(found.evidence().clone());
    };
    MetricRouteOutcome: |found, to| if let Self::Reachable(route) = found {
        to.metres("length", *route.shortest_distance());
        to.evidence.push(route.evidence().clone());
    };
    NearestTargetOutcome: |found, to| if let Self::Reached(route) = found {
        to.metres("length", *route.shortest_distance());
        to.evidence.push(route.evidence().clone());
    };
    FarthestPointOutcome: |found, to| if let Self::Bounded(point) = found {
        to.metres("length", *point.distance());
        to.evidence.push(point.evidence().clone());
    };
    ForcedWalkOutcome: |found, to| if let Self::Bounded(walk) = found {
        to.metres("length", (walk.lower_metres(), walk.upper_metres()));
        to.evidence.push(walk.evidence().clone());
    };
    RouteLegs: |found, to| {
        for leg in &found.legs {
            to.metres_of(&leg.object, "length", leg.length);
            if let Ok(Some(width)) = &leg.width {
                to.metres_of(&leg.object, "width", *width);
            }
        }
        to.evidence.push(found.evidence.clone());
    };
    PathTrace: |found, to| {
        for length in found.lengths().iter().flatten() {
            to.metres("length", *length);
        }
        to.evidence.push(found.evidence().clone());
    };
    FootprintPerimeter: |found, to| {
        to.metres("perimeter", (found.lower_metres(), found.upper_metres()));
        to.evidence.push(found.evidence().clone());
    };
    FootprintOutline: |found, to| to.evidence.push(found.evidence().clone());
    PlanArea: |found, to| {
        to.area("area", (found.lower_square_metres(), found.upper_square_metres()));
        to.evidence.push(found.evidence().clone());
    };
    CoverageEvidence: |found, to| {
        let area = |area: &PlanArea| (area.lower_square_metres(), area.upper_square_metres());
        to.area("footprint", area(found.footprint()));
        to.area("covered", area(found.covered()));
        to.evidence.extend(found.evidence().into_iter().cloned());
    };
    ElevationCover: |found, to| {
        to.area("area", found.area_square_metres());
        to.area("uncovered", found.uncovered_square_metres());
        to.evidence.push(found.evidence().clone());
    };
    RegionCover: |found, to| {
        to.area("region", found.region_square_metres());
        to.area("covered", found.covered_square_metres());
        to.area("uncovered", found.uncovered_square_metres());
        to.evidence.push(found.evidence().clone());
    };
    ZoneArea: |found, to| {
        to.area("footprint", found.footprint_square_metres());
        to.area("inside", found.inside_square_metres());
        to.area("outside", found.outside_square_metres());
        to.evidence.push(found.evidence().clone());
    };
    SetbackArea: |found, to| {
        to.area("area", found.area_square_metres());
        if let Some(outside) = found.outside_square_metres() {
            to.area("outside", outside);
        }
        if let Some(overlap) = found.overlap_square_metres() {
            to.area("overlap", overlap);
        }
        to.evidence.push(found.evidence().clone());
    };
    PlanLength: |found, to| {
        to.metres("length", found);
        to.evidence.push(found.evidence().clone());
    };
    PlanCentre: |found, to| to.evidence.push(found.evidence().clone());
    PlanRectangle: |found, to| {
        if let Ok([width, length]) = found.width_and_length() {
            to.metres("width", width);
            to.metres("length", length);
        }
        to.evidence.push(found.evidence().clone());
    };
    PlanRecesses: |found, to| {
        for recess in found.recesses() {
            to.metres("width", recess.width());
            to.metres("depth", recess.depth());
        }
        to.evidence.push(found.evidence().clone());
    };
    FarthestPlace: |found, to| {
        to.metres("distance", found.distance);
        to.evidence.push(found.evidence.clone());
    };
    PlanOutline: |found, to| to.evidence.push(found.evidence().clone());
    PlanSection: |found, to| {
        to.area("area", (found.area_lower(), found.area_upper()));
        if let (Some(width), Some(length)) = (found.width(), found.length()) {
            to.metres("width", width);
            to.metres("length", length);
        }
        to.evidence.push(found.evidence().clone());
    };
    CorridorEnds: |found, to| to.evidence.push(found.evidence().clone());
    SideDistances: |found, to| {
        let sure = found.distances().iter();
        for beside in sure.filter(|beside| beside.presence() == SidePresence::Sure) {
            to.metres_of(beside.candidate(), "distance", beside.distance());
        }
        to.evidence.push(found.evidence().clone());
    };
    ScanSideEvidence: |found, to| {
        to.share("scanned", found.share());
        if let Some(deviation) = found.deviation_metres() {
            to.metres("deviation", deviation);
        }
    };
    ScanShapeEvidence: |found, to| {
        if let Some(gap) = found.gap {
            to.metres("gap", gap);
        }
    };
    ScanDistanceEvidence: |found, to| {
        to.metres("distance", (found.lower_metres(), found.upper_metres()));
    };
    ProximityEvidence: |found, to| {
        to.metres("separation", found.separation_interval_metres());
        if let Some(volume) = found.intersection_volume() {
            to.volume("shared", volume.shared());
        }
        to.evidence.push(found.evidence().clone());
    };
    ProjectedDistanceEvidence: |found, to| {
        to.metres("distance", found.interval_metres());
        to.evidence.push(found.evidence().clone());
    };
    FaceDistanceEvidence: |found, to| {
        let signed = found.signed();
        to.metres("distance", (signed.lower_metres(), signed.upper_metres()));
        to.evidence.push(found.evidence().clone());
    };
    OverlapAlongEvidence: |found, to| {
        for extent in found.extents() {
            to.metres("extent", *extent);
        }
        to.evidence.push(found.evidence().clone());
    };
    HeightAboveEvidence: |found, to| {
        if let HeightAbove::Beneath { lower_metres, upper_metres } = found.height() {
            to.metres("height", (lower_metres, upper_metres));
        }
        to.evidence.push(found.evidence().clone());
    };
    LocalHeights: |found, to| {
        to.metres("least", found.least);
        to.metres("greatest", found.greatest);
        to.evidence.push(found.evidence.clone());
    };
    DrainageEvidence: |found, to| {
        to.area("surface", found.surface_square_metres());
        to.area("undrained", found.undrained_square_metres());
        if let DrainagePath::Bounded { lower_metres, upper_metres } = found.path() {
            to.metres("path", (lower_metres, upper_metres));
        }
        to.evidence.push(found.evidence().clone());
    };
    BodyVolume: |found, to| {
        to.volume("volume", found.volume());
        to.evidence.push(found.evidence().clone());
    };
    RegionDistanceEvidence: |found, to| {
        to.metres("distance", found.interval_metres());
        to.evidence.push(found.evidence().clone());
    };
    LineDistanceEvidence: |found, to| {
        to.metres("distance", (found.lower_metres(), found.upper_metres()));
        to.evidence.push(found.evidence().clone());
    };
    SightEvidence: |found, to| {
        to.metres_of(found.target(), "distance", found.distance_metres());
        to.evidence.push(found.evidence().clone());
    };
    SightView: |found, to| found.answer.tell(to);
    SkyObstruction: |found, to| {
        to.angle("angle", found.angle_radians());
        to.evidence.push(found.evidence().clone());
    };
    ObjectId: |found, to| ();
    ClearHeightEvidence: |found, to| {
        to.metres("clear-height", found.bounds_metres());
        to.evidence.push(found.evidence().clone());
    };
    FloorAreaByHeight: |found, to| {
        to.area("area", found.bounds_square_metres());
        to.evidence.push(found.evidence().clone());
    };
    BoundaryGap: |found, to| to.metres("gap", (found.length_metres(), found.length_metres()));
    SpaceOverlap: |found, to| {
        to.area_of(found.other(), "area", found.area_bounds());
        to.metres_of(found.other(), "height", found.height_bounds());
    };
    CapCoverage: |found, to| {
        to.area("whole", found.whole_bounds());
        to.area("covered", found.covered_bounds());
    };
    UnallocatedRegion: |found, to| {
        let area = found.area_square_metres();
        to.area_of(found.storey(), "area", (area, area));
    };
    SupportCounts: |found, to| ();
    WalkabilitySnapshot: |found, to| {
        for passage in found.passages() {
            if let Some(portal) = passage.portal() {
                to.metres_of(portal, "clear-width", passage.clear_width());
            }
        }
        to.evidence.push(found.evidence().clone());
    };
    TreadFlight: |found, to| {
        to.metres("rise", found.rise());
        if let Some(width) = found.width() {
            to.metres("width", width);
        }
        for going in found.goings() {
            to.metres("going", going);
        }
        for riser in found.risers() {
            to.metres("riser", riser);
        }
        to.evidence.push(found.evidence().clone());
    };
    SlopedSurface: |found, to| {
        for run in found.runs() {
            to.metres("rise", run.rise());
            to.metres("length", run.length());
            if let Some(width) = run.width() {
                to.metres("width", width);
            }
        }
        to.evidence.push(found.evidence().clone());
    };
    Headroom: |found, to| {
        if let Some(clearance) = found.clearance() {
            to.metres("headroom", clearance);
        }
        to.evidence.push(found.evidence().clone());
    };
    LandingEvidence: |found, to| {
        if let (Some(depth), Some(width)) = (found.depth(), found.width()) {
            to.metres("depth", depth);
            to.metres("width", width);
        }
        to.evidence.push(found.evidence().clone());
    };
    ClearanceBelow: |found, to| {
        if let Some(clearance) = found.clearance() {
            to.metres("clearance", clearance);
        }
        to.evidence.push(found.evidence().clone());
    };
    HandrailEvidence: |found, to| {
        for (rail, measured) in found.rails() {
            to.metres_of(rail, "lowest", measured.lowest());
            to.metres_of(rail, "highest", measured.highest());
        }
        to.evidence.push(found.evidence().clone());
    };
    RailEndsEvidence: |found, to| to.evidence.push(found.evidence().clone());
    ClearWidthEvidence: |found, to| {
        to.metres("clear-width", found.width());
        to.evidence.push(found.evidence().clone());
    };
    LandingClearWidthEvidence: |found, to| {
        if let Some(landing) = found.landing() {
            to.metres("clear-width", landing.width());
        }
        to.evidence.push(found.evidence().clone());
    };
    DerivedEdges: |found, to| ();
    Option<String>: |found, to| ();
    (Result<ProjectedDistanceEvidence, crate::ProximityError>, u64): |found, to| found.0.tell(to);
}

/// What the answer of `entry` tells, whatever type it has.
fn told(entry: &Entry) -> Told {
    let Some(answer) = entry.answer.any() else {
        return Told::default();
    };
    let mut told = Told::default();
    /// Has the answer tell where it is one of the types; true where it is.
    macro_rules! tells {
        ($($error:ty: $($kind:ty),*;)*) => {
            $($(tell::<Result<$kind, $error>>(answer, &mut told) ||)*)*
            tell::<Vec<Result<SightEvidence, SightError>>>(answer, &mut told)
                || tell::<SightView>(answer, &mut told)
                || tell::<(Result<ProjectedDistanceEvidence, ProximityError>, u64)>(answer, &mut told)
        };
    }
    let known = tells! {
        BoundaryCoverageError: BoundaryCoverage;
        ContactError: ContactEvidence;
        DrivingError: Vec<Drive>, NarrowWays;
        FacadeAreaError: FacadeArea, FacadeFaces, EnclosedVolume;
        FreeSpaceError: ClearanceOutcome, PlacementOutcome, FreeAreaEvidence, ContainmentOutcome,
            SupportCoverageOutcome, FreeFloorEvidence, LargestDiscEstimate, CirculationMap;
        GuardError: GuardEvidence;
        BarrierError: BarrierEvidence;
        LinearQuantityError: LinearQuantityEvidence;
        MetricRoutingError: MetricRouteOutcome, NearestTargetOutcome, FarthestPointOutcome,
            ForcedWalkOutcome, RouteLegs, PathTrace;
        PlanAreaError: FootprintPerimeter, FootprintOutline, PlanArea, CoverageEvidence,
            ElevationCover, RegionCover, ZoneArea, SetbackArea;
        PlanSpanError: PlanLength, PlanCentre, PlanRectangle, PlanRecesses, FarthestPlace,
            PlanOutline, PlanSection, CorridorEnds, SideDistances;
        PointCloudError: ScanSideEvidence, ScanShapeEvidence, ScanDistanceEvidence;
        ProximityError: ProximityEvidence, ProjectedDistanceEvidence, OverlapAlongEvidence,
            HeightAboveEvidence, LocalHeights, DrainageEvidence, BodyVolume,
            RegionDistanceEvidence, LineDistanceEvidence;
        FaceDistanceError: FaceDistanceEvidence;
        SightError: SightEvidence, SkyObstruction;
        SpaceError: Vec<ObjectId>, ClearHeightEvidence, FloorAreaByHeight, Vec<BoundaryGap>,
            Vec<SpaceOverlap>, CapCoverage, Vec<UnallocatedRegion>, SupportCounts;
        WalkabilityError: WalkabilitySnapshot;
        WalkingSurfaceError: TreadFlight, SlopedSurface, Headroom, LandingEvidence,
            ClearanceBelow, HandrailEvidence, RailEndsEvidence, ClearWidthEvidence,
            LandingClearWidthEvidence;
        String: DerivedEdges, Option<String>;
    };
    // A question added to a service states here what its answers tell.
    debug_assert!(known || cfg!(test), "{:?} tells nothing", entry.question);
    told
}

fn tell<T: Telling + 'static>(answer: &(dyn Any + Send + Sync), to: &mut Told) -> bool {
    let answer = answer.downcast_ref::<T>();
    if let Some(answer) = answer {
        answer.tell(to);
    }
    answer.is_some()
}
