//! When a task takes place, read as properties in
//! [`TASK_SET`](axioval_ir::TASK_SET) (#602).
//!
//! From IFC4 on an `IfcTask` refers to its `IfcTaskTime`; in IFC2X3 an
//! `IfcRelAssignsTasks` assigns an `IfcScheduleTimeControl` to it, whose dates
//! are entities. Dates are calendar days, the time of day left out. Durations
//! are days of 24 hours: an ISO 8601 duration in years or months has no fixed
//! length and is refused, and an IFC2X3 one is in the project's time unit, the
//! second unless it states another it can resolve.

use std::collections::BTreeMap;
use std::sync::OnceLock;

use axioval_engine::PropertyResolutionError;
use axioval_ir::{
    PropertyValue, TASK_ACTUAL_DURATION, TASK_ACTUAL_FINISH, TASK_ACTUAL_START, TASK_COMPLETION,
    TASK_SCHEDULED_DURATION, TASK_SCHEDULED_FINISH, TASK_SCHEDULED_START,
};
use ifc_model::{EntityId, Model, Value};

use crate::attributes::AttributeValue;
use crate::instance::Instance;
use crate::release::Release;

const SECONDS_PER_DAY: f64 = 86_400.0;

/// What an attribute of a task's time holds.
#[derive(Clone, Copy)]
enum Kind {
    Date,
    Duration,
    Share,
}

/// Each fact, the attribute stating it and what that holds.
const FACTS: [(&str, &str, Kind); 7] = [
    (TASK_SCHEDULED_START, "ScheduleStart", Kind::Date),
    (TASK_SCHEDULED_FINISH, "ScheduleFinish", Kind::Date),
    (TASK_SCHEDULED_DURATION, "ScheduleDuration", Kind::Duration),
    (TASK_ACTUAL_START, "ActualStart", Kind::Date),
    (TASK_ACTUAL_FINISH, "ActualFinish", Kind::Date),
    (TASK_ACTUAL_DURATION, "ActualDuration", Kind::Duration),
    (TASK_COMPLETION, "Completion", Kind::Share),
];

/// IFC2X3: task -> the time controls assigned to it.
type Controls = BTreeMap<EntityId, Vec<EntityId>>;

/// Answers [`TASK_SET`](axioval_ir::TASK_SET) requests for one model.
pub(crate) struct Tasks {
    release: Release,
    /// Read from the model alone, so kept with it.
    controls: OnceLock<Result<Controls, String>>,
}

impl Tasks {
    pub(crate) fn new(release: Release) -> Self {
        Self {
            release,
            controls: OnceLock::new(),
        }
    }

    /// The fact `name` of `object`; `None` where it states none, and for
    /// what is no task.
    pub(crate) fn resolve(
        &self,
        model: &Model,
        object: EntityId,
        name: &str,
    ) -> Result<Option<AttributeValue>, PropertyResolutionError> {
        let Some((fact, attribute, kind)) = FACTS
            .iter()
            .find(|(fact, _, _)| fact.eq_ignore_ascii_case(name))
        else {
            return Ok(None);
        };
        self.read(model, object, attribute, *kind)
            .map(|read| {
                read.map(|(value, time)| AttributeValue {
                    value,
                    detail: format!("task:{object}:{time}:{fact}"),
                })
            })
            .map_err(PropertyResolutionError::Incomplete)
    }

    fn read(
        &self,
        model: &Model,
        object: EntityId,
        attribute: &str,
        kind: Kind,
    ) -> Result<Option<(PropertyValue, EntityId)>, String> {
        let task = Instance::of(self.release, model, object)?;
        if !self.release.schema.is_a(&task.entity.type_name, "IfcTask") {
            return Ok(None);
        }
        let time = if task.declares("TaskTime") {
            task.reference("TaskTime")?
        } else {
            match self.controls(model)?.get(&object).map(Vec::as_slice) {
                None | Some([]) => None,
                Some([control]) => Some(*control),
                Some(several) => {
                    return Err(message!(
                        "{count} time controls are assigned to the task {object}",
                        count = several.len(),
                        object
                    ));
                }
            }
        };
        let Some(time) = time else {
            return Ok(None);
        };
        let stated = Instance::of(self.release, model, time)?;
        let value = match kind {
            Kind::Date => stated
                .date(self.release, model, attribute)?
                .map(PropertyValue::Date),
            Kind::Duration => match stated.value(attribute) {
                None => None,
                Some(value) => Some(PropertyValue::Decimal(self.days(model, value).ok_or_else(
                    || {
                        message!(
                            "{attribute} of {time} is no duration of a fixed number of days",
                            attribute,
                            time
                        )
                    },
                )?)),
            },
            Kind::Share => match stated.value(attribute).map(real) {
                None => None,
                Some(Some(share)) if share >= 0.0 => Some(PropertyValue::Decimal(share)),
                Some(_) => {
                    return Err(message!(
                        "{attribute} of {time} is no share",
                        attribute,
                        time
                    ));
                }
            },
        };
        Ok(value.map(|value| (value, time)))
    }

    /// A stated duration in days.
    fn days(&self, model: &Model, value: &Value) -> Option<f64> {
        if let Value::Text(text) = value {
            return iso_days(text);
        }
        // Without a time unit of its own, a project counts in seconds.
        let seconds = match ifc_properties::exact_unit(model, "IfcTimeMeasure", None) {
            Ok(unit) if unit.offset == 0.0 => unit.scale,
            Ok(_) => return None,
            Err(_) => crate::metadata::units(self.release, model, "TIMEUNIT")
                .is_some_and(|units| units.is_empty())
                .then_some(1.0)?,
        };
        Some(real(value)? * seconds / SECONDS_PER_DAY)
    }

    fn controls(&self, model: &Model) -> Result<&Controls, String> {
        self.controls
            .get_or_init(|| {
                let mut found = Controls::new();
                for assignment in model.ids_of_type("IfcRelAssignsTasks") {
                    let read = Instance::of(self.release, model, *assignment)?;
                    let Some(control) = read.reference("TimeForTask")? else {
                        continue;
                    };
                    for task in read.references("RelatedObjects")? {
                        let held = found.entry(task).or_default();
                        if !held.contains(&control) {
                            held.push(control);
                        }
                    }
                }
                Ok(found)
            })
            .as_ref()
            .map_err(Clone::clone)
    }
}

fn real(value: &Value) -> Option<f64> {
    match value {
        Value::Real(value) => Some(*value),
        #[allow(clippy::cast_precision_loss)] // Seconds far below 2^53.
        Value::Integer(value) => Some(*value as f64),
        _ => None,
    }
}

/// An ISO 8601 duration in days: `P5D`, `P1W`, `P2DT12H`. `None` for any
/// other text, and for one in years or months unless they are zero.
fn iso_days(text: &str) -> Option<f64> {
    let rest = text.trim().strip_prefix('P')?;
    let (dates, times) = match rest.split_once('T') {
        Some((_, "")) => return None,
        Some((dates, times)) => (dates, times),
        None => (rest, ""),
    };
    if rest.is_empty() {
        return None;
    }
    let sum = |mut part: &str, designators: &[(char, f64)]| -> Option<f64> {
        let mut total = 0.0;
        let mut order = designators.iter();
        while !part.is_empty() {
            let end = part.find(|c: char| !(c.is_ascii_digit() || c == '.' || c == ','))?;
            let number: f64 = part[..end].replace(',', ".").parse().ok()?;
            let designator = part[end..].chars().next()?;
            let (_, days) = order.find(|(known, _)| *known == designator)?;
            // A year and a month have no fixed number of days.
            if days.is_nan() && number != 0.0 {
                return None;
            }
            if !days.is_nan() {
                total += number * days;
            }
            part = &part[end + 1..];
        }
        Some(total)
    };
    let dates = sum(
        dates,
        &[('Y', f64::NAN), ('M', f64::NAN), ('W', 7.0), ('D', 1.0)],
    )?;
    let times = sum(times, &[('H', 3600.0), ('M', 60.0), ('S', 1.0)])?;
    Some(dates + times / SECONDS_PER_DAY)
}

#[cfg(test)]
mod tests {
    use super::iso_days;

    #[test]
    fn durations_of_a_fixed_length_are_days() {
        for (text, days) in [
            ("P5D", Some(5.0)),
            ("P2W", Some(14.0)),
            ("P1DT12H", Some(1.5)),
            ("PT36H", Some(1.5)),
            ("PT90M", Some(0.0625)),
            ("P0Y0M3DT0H0M0S", Some(3.0)),
            ("P1.5D", Some(1.5)),
            ("P1M", None),
            ("P1Y", None),
            ("P", None),
            ("P1DT", None),
            ("5D", None),
            ("P5", None),
            ("P1D2W", None),
        ] {
            assert_eq!(iso_days(text), days, "{text}");
        }
    }
}
