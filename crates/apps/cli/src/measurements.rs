//! `check --measurements`: the results of measurements the engine does not
//! make, which another program computed (#627, ADR 0009).
//!
//! A definition package the rulesets use declares the measurement, and the
//! file names it. Every file is read before any model is; one that is refused
//! stops the check. The engine starts no program.

use std::error::Error;
use std::fs;
use std::path::PathBuf;

use axioval::engine::{
    ExecutionPlan, MEASUREMENTS_LIMIT_BYTES, MeasurementResults, SUPPLIED_LOCATOR_PREFIX,
};
use axioval::ir::message;

use crate::digest::{IntegrityRecord, MeasurementFileRecord};

/// Reads each file and supplies its results to `plan`.
///
/// # Errors
///
/// A file that cannot be read, is too large or is refused, and one of a
/// measurement no definition package declares, in a unit of another dimension
/// or on a model an earlier file has results for.
pub(crate) fn supply(
    plan: &mut ExecutionPlan,
    files: &[PathBuf],
) -> Result<Vec<MeasurementFileRecord>, Box<dyn Error>> {
    let mut records = Vec::new();
    for path in files {
        let shown = path.display();
        let refuse = |detail: String| format!("--measurements {shown}: {detail}");
        let size = fs::metadata(path)
            .map_err(|error| refuse(error.to_string()))?
            .len();
        if size > MEASUREMENTS_LIMIT_BYTES {
            return Err(refuse(message!(
                "the file is larger than {MEASUREMENTS_LIMIT_BYTES} bytes",
                MEASUREMENTS_LIMIT_BYTES
            ))
            .into());
        }
        let bytes = fs::read(path).map_err(|error| refuse(error.to_string()))?;
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| refuse("the file name is not UTF-8".into()))?;
        let results = MeasurementResults::read(&bytes, name).map_err(refuse)?;
        let program = results.computed_by();
        records.push(MeasurementFileRecord {
            measurement: results.measurement().to_owned(),
            file: name.to_owned(),
            sha256: results.sha256().to_owned(),
            program: program.name.clone(),
            version: program.version.clone(),
            program_sha256: program.sha256.clone(),
            date: results.date().to_string(),
            models: results.models().to_vec(),
            entries: results.entries(),
        });
        plan.supply_measurements(results)
            .map_err(|error| refuse(error.to_string()))?;
    }
    Ok(records)
}

fn locator(measurement: &str) -> String {
    format!("{SUPPLIED_LOCATOR_PREFIX};id={measurement}")
}

/// Every measurement a rule names and no file supplies, as an integrity
/// warning.
pub(crate) fn unsupplied(plan: &ExecutionPlan) -> Vec<IntegrityRecord> {
    plan.unsupplied_measurements()
        .into_iter()
        .map(|definition| IntegrityRecord {
            wording: None,
            code: "measurement-not-supplied".into(),
            severity: "warning".into(),
            message: message!("the engine does not make the measurement `{id}`, and no results of it were supplied (`--measurements FILE`); every object a rule reads it of is not evaluated", id = definition.id),
            locator: locator(&definition.id),
        })
        .collect()
}

/// Every supplied file no checked object can read, as an integrity warning:
/// computed on another model or with other arguments. Asked once the models'
/// revisions are known.
pub(crate) fn unread(plan: &ExecutionPlan) -> Vec<IntegrityRecord> {
    plan.unread_measurements()
        .into_iter()
        .map(|unread| IntegrityRecord {
            wording: None,
            code: "measurement-not-read".into(),
            severity: "warning".into(),
            message: message!(
                "the results of `{measurement}` in `{file}` are not read, being {why}",
                measurement = unread.measurement,
                file = unread.origin,
                why = unread.why
            ),
            locator: locator(&unread.measurement),
        })
        .collect()
}
