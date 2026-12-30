//! Clearances as values: headroom above a walking surface, the clearance
//! below a flight or ramp, the clear width along it, and a space's clear
//! height, each as the walking-surface or space service measures it for
//! `stair-geometry`, `ramp-geometry` and `space-validation`.
//!
//! The obstacles are the project's objects of the named source kinds,
//! subtypes included, never a package's code.

use axioval_ir::measured::{CLEAR_HEIGHT, CLEAR_WIDTH, CLEARANCE_BELOW, HEADROOM, MeasuredCall};
use axioval_ir::wording::Listed as _;
use axioval_ir::{ObjectId, QuantityDimension};

use super::{Answer, MeasuredArgument, Measures};
use crate::properties::PropertyResolutionError;
use crate::walking_surface::{
    ClearWidthRequest, ClearanceBelowRequest, HeadroomRequest, MeasuredInterval, WalkingStretch,
};

/// The headroom, clearance below, clear width or clear height of `object`.
pub(super) const NAMES: &[&str] = &[CLEAR_HEIGHT, CLEAR_WIDTH, CLEARANCE_BELOW, HEADROOM];

impl Measures {
    /// The objects of the selection `key` names, or of the kinds it names,
    /// subtypes included where the
    /// source declares a type hierarchy; a source without one has no
    /// subtypes, so its kinds match exactly.
    pub(super) fn of_kinds(
        &self,
        call: &MeasuredCall,
        key: &str,
        object: &ObjectId,
    ) -> Result<Vec<ObjectId>, PropertyResolutionError> {
        self.named_by(call, key, object, false)
    }

    /// [`Self::of_kinds`], `object` included where it is one of them.
    pub(super) fn of_kinds_and_itself(
        &self,
        call: &MeasuredCall,
        key: &str,
        object: &ObjectId,
    ) -> Result<Vec<ObjectId>, PropertyResolutionError> {
        self.named_by(call, key, object, true)
    }

    fn named_by(
        &self,
        call: &MeasuredCall,
        key: &str,
        object: &ObjectId,
        itself: bool,
    ) -> Result<Vec<ObjectId>, PropertyResolutionError> {
        let name = call.name();
        let kinds = match call.argument(key) {
            Some(MeasuredArgument::SourceKind(kinds)) => kinds,
            Some(MeasuredArgument::Objects(selection)) => {
                // A value they bound was split before it came here.
                let mut undecided = selection.undecided.iter();
                if let Some(open) = undecided.find(|open| itself || *open != object) {
                    return Err(Self::unavailable(
                        name,
                        object,
                        &message!("whether {opening} is selected is undecided", opening = open),
                    ));
                }
                let mut found: Vec<ObjectId> = selection.matched.iter().cloned().collect();
                found.retain(|found| itself || found != object);
                return Ok(found);
            }
            _ => return Err(PropertyResolutionError::InvalidRequest),
        };
        let kinds: Vec<&str> = kinds.split(',').map(str::trim).collect();
        let mut found = Vec::new();
        for candidate in self.kinds.keys() {
            if !itself && candidate == object {
                continue;
            }
            let held = self.kinds.get(candidate).map_or("", String::as_str);
            for kind in &kinds {
                let matched = held.eq_ignore_ascii_case(kind)
                    || (self.hierarchy.is_some()
                        && self
                            .is_kind(candidate, kind)
                            .map_err(|error| Self::unavailable(name, object, &error))?);
                if matched {
                    found.push(candidate.clone());
                    break;
                }
            }
        }
        Ok(found)
    }

    /// A clearance of `object`, by `call`'s name.
    pub(super) fn clearance(
        &self,
        call: &MeasuredCall,
        object: &ObjectId,
    ) -> Result<Answer, PropertyResolutionError> {
        let name = call.name();
        let unavailable = |error: String| Self::unavailable(name, object, &error);
        let length = Some(QuantityDimension::Length);
        let value = |interval: MeasuredInterval, evidence: &axioval_ir::Evidence| {
            Answer::Value(
                interval.lower(),
                interval.upper(),
                length,
                evidence.locator.clone(),
                evidence.exact,
            )
        };
        if name == CLEAR_HEIGHT {
            let height = self
                .spaces
                .as_ref()
                .ok_or_else(|| Self::missing(name, "space"))?
                .get()
                .measure_clear_height(object)
                .map_err(|error| Self::space_refused(name, object, &error))?;
            return Ok(Answer::Value(
                height.metres(),
                height.metres(),
                length,
                height.evidence().locator.clone(),
                height.evidence().exact,
            ));
        }
        let walking = self
            .walking
            .as_ref()
            .ok_or_else(|| Self::missing(name, "walking-surface"))?;
        match name {
            HEADROOM => {
                let obstacles = self.of_kinds(call, "obstacles", object)?;
                let measured = walking
                    .measure_headroom(&HeadroomRequest::new(object.clone(), obstacles))
                    .map_err(|error| unavailable(error.to_string()))?;
                let evidence = measured.evidence();
                Ok(match measured.clearance() {
                    Some(clearance) => value(clearance, evidence),
                    None => Answer::Absent(message!(
                        "nothing selected stands above: {locator}",
                        locator = evidence.locator
                    )),
                })
            }
            CLEARANCE_BELOW => {
                let spaces = self.of_kinds(call, "spaces", object)?;
                let measured = walking
                    .measure_clearance_below(&ClearanceBelowRequest::new(object.clone(), spaces))
                    .map_err(|error| unavailable(error.to_string()))?;
                let evidence = measured.evidence();
                Ok(match measured.clearance() {
                    Some(clearance) => value(clearance, evidence),
                    None => Answer::Absent(message!(
                        "it stands above no selected floor: {locator}",
                        locator = evidence.locator
                    )),
                })
            }
            _ => self.clear_width(call, object, walking),
        }
    }

    /// The narrowest clear width along a flight or a ramp's runs.
    fn clear_width(
        &self,
        call: &MeasuredCall,
        object: &ObjectId,
        walking: &crate::walking_surface::WalkingSurfaceServiceHandle,
    ) -> Result<Answer, PropertyResolutionError> {
        let unavailable = |error: String| Self::unavailable(call.name(), object, &error);
        let length = Some(QuantityDimension::Length);
        let obstacles = self.of_kinds(call, "obstacles", object)?;
        let band = match (call.argument("band_from"), call.argument("band_to")) {
            (Some(MeasuredArgument::Length(from)), Some(MeasuredArgument::Length(to)))
                if from < to =>
            {
                (*from, *to)
            }
            _ => return Err(unavailable("the band's bottom is not below its top".into())),
        };
        let stretches = if call.choice("along") == Some("runs") {
            let runs = walking
                .measure_sloped_runs(object)
                .map_err(|error| unavailable(error.to_string()))?;
            (0..runs.runs().len()).map(WalkingStretch::Run).collect()
        } else {
            vec![WalkingStretch::Flight]
        };
        // The least over the stretches: no narrower than the least
        // lower bound, and no wider than the least upper.
        let mut least: Option<(f64, f64)> = None;
        let mut locators = Vec::new();
        let mut exact = true;
        for stretch in stretches {
            let request =
                ClearWidthRequest::try_new(object.clone(), stretch, obstacles.clone(), band)
                    .map_err(|error| unavailable(error.to_string()))?;
            let measured = walking
                .measure_clear_width(&request)
                .map_err(|error| unavailable(error.to_string()))?;
            let width = measured.width();
            least = Some(least.map_or((width.lower(), width.upper()), |(low, high)| {
                (low.min(width.lower()), high.min(width.upper()))
            }));
            locators.push(measured.evidence().locator.clone());
            exact &= measured.evidence().exact;
        }
        let (lower, upper) = least.ok_or_else(|| unavailable("it has no run to measure".into()))?;
        Ok(Answer::Value(
            lower,
            upper,
            length,
            locators.listed("; "),
            exact,
        ))
    }
}
