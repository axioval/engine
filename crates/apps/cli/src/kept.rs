//! `check --keep`: measurements in a file, from one check to the next (#689),
//! and `check --measured`: what a check asked and was answered, to read (#711).

use std::error::Error;
use std::fs;
use std::path::PathBuf;

use axioval::engine::{KeptAnswer, KeptMark, KeptMeasurements, KeptQuantity, memory};
use axioval::ir::{Evidence, ObjectId, Project};
use clap::Args;
use serde::Serialize;

use crate::bcf::IFC_GLOBAL_ID_SCHEME;

/// Where the measurements of a check are kept for the next one.
#[derive(Args)]
pub(crate) struct KeepArgs {
    /// Keep what the check measures in this file and reuse what an earlier
    /// check kept there: of the same model, of one that changed since, with
    /// the same rules or others. Only what still holds is reused, so the
    /// result is the same with the file and without it. The file is made
    /// where there is none, and may be deleted at any time. It holds shapes,
    /// distances and ids of the models, and is as confidential as they are.
    /// A file of another version of this program is begun anew.
    #[arg(long, value_name = "FILE", conflicts_with = "no_reuse")]
    keep: Option<PathBuf>,
    /// How large the file of `--keep` may grow, such as `500M` (powers of
    /// 1024): past it, what was read longest ago is left out.
    #[arg(long, value_name = "SIZE", value_parser = memory::parse_size, default_value = "1G", requires = "keep")]
    keep_limit: u64,
    /// Write what the check measured to this file as JSON: each question its
    /// rules asked of the geometry, with the objects, the numbers of the
    /// answer and their bounds, or why there is none, and the evidence. Also
    /// of what passed. It lists what was asked and nothing else, so a width
    /// that is not there was not measured; what is read off one body at a
    /// glance, such as a height, is not listed. It is as confidential as the
    /// models.
    #[arg(
        long,
        value_name = "FILE",
        requires = "geometry",
        conflicts_with = "no_reuse"
    )]
    measured: Option<PathBuf>,
}

/// What `--measured` writes.
#[derive(Serialize)]
struct Measured<'a> {
    format: &'static str,
    format_version: &'static str,
    engine_version: &'static str,
    answers: Vec<Answer<'a>>,
}

/// One question and its answer.
#[derive(Serialize)]
struct Answer<'a> {
    service: &'static str,
    question: &'static str,
    /// The request in the engine's words, `{0}` the first of `asked`.
    request: &'a str,
    asked: Vec<Named<'a>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    quantities: Vec<Quantity<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    not_measured: Option<&'a str>,
    /// Whether it was measured from the geometry as a whole.
    from_everything: bool,
    /// The objects whose geometry it was measured from.
    measured_from: Vec<Named<'a>>,
    evidence: &'a [Evidence],
}

#[derive(Serialize)]
struct Quantity<'a> {
    name: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    object: Option<Named<'a>>,
    lower: f64,
    upper: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    unit: Option<&'static str>,
}

/// An object, with the `GlobalId` that lasts through an export.
#[derive(Serialize)]
struct Named<'a> {
    #[serde(flatten)]
    id: &'a ObjectId,
    #[serde(skip_serializing_if = "Option::is_none")]
    global_id: Option<&'a str>,
}

impl<'a> Named<'a> {
    fn of(id: &'a ObjectId, project: &'a Project) -> Self {
        let object = project.object(id);
        let mut ids = object.iter().flat_map(|object| &object.external_ids);
        Self {
            id,
            global_id: ids
                .find(|id| id.scheme == IFC_GLOBAL_ID_SCHEME)
                .map(|id| id.value.as_str()),
        }
    }
}

impl<'a> Answer<'a> {
    fn of(answer: &'a KeptAnswer, project: &'a Project) -> Self {
        let quantity = |quantity: &'a KeptQuantity| Quantity {
            name: quantity.name,
            object: quantity.object.as_ref().map(|id| Named::of(id, project)),
            lower: quantity.lower,
            upper: quantity.upper,
            unit: quantity.unit.symbol(),
        };
        Self {
            service: answer.service(),
            question: answer.question(),
            request: answer.request(),
            asked: answer.asked().map(|id| Named::of(id, project)).collect(),
            quantities: answer.quantities().iter().map(quantity).collect(),
            not_measured: answer.refusal(),
            from_everything: answer.read_everything(),
            measured_from: answer.read().map(|id| Named::of(id, project)).collect(),
            evidence: answer.evidence(),
        }
    }
}

impl KeepArgs {
    /// The store in the file named, if one is.
    pub(crate) fn open(&self) -> Result<Option<KeptMeasurements>, String> {
        let Some(path) = &self.keep else {
            // What was measured is read from a store all the same.
            return Ok(self.measured.as_ref().map(|_| KeptMeasurements::new()));
        };
        KeptMeasurements::in_file(path, self.keep_limit)
            .map(Some)
            .map_err(|error| format!("--keep {}: {error}", path.display()))
    }

    /// Writes what the check since `mark` asked `kept` to the file of
    /// `--measured`, if one is named.
    pub(crate) fn list(
        &self,
        (kept, mark): (Option<&KeptMeasurements>, KeptMark),
        project: &Project,
    ) -> Result<(), Box<dyn Error>> {
        let (Some(path), Some(kept)) = (&self.measured, kept) else {
            return Ok(());
        };
        let answers = kept.answers_since(mark);
        let measured = Measured {
            format: "axioval.measured",
            format_version: "0.1.0",
            engine_version: env!("CARGO_PKG_VERSION"),
            answers: answers
                .iter()
                .map(|answer| Answer::of(answer, project))
                .collect(),
        };
        let mut text = serde_json::to_string_pretty(&measured)?;
        text.push('\n');
        fs::write(path, text).map_err(|error| format!("--measured {}: {error}", path.display()))?;
        Ok(())
    }

    /// Writes what is left of `kept`. A file that cannot be written costs the
    /// next check time and this one nothing, so it is a warning; `timed` tells
    /// how much was reused.
    pub(crate) fn close(&self, kept: Option<&KeptMeasurements>, timed: bool) {
        let (Some(path), Some(kept)) = (&self.keep, kept) else {
            return;
        };
        if timed {
            let mut all = kept.statistics();
            let reused: u64 = all.iter().map(|one| one.reused).sum();
            let taken: u64 = all.iter().map(|one| one.measured).sum();
            let unkept: u64 = all.iter().map(|one| one.unkept).sum();
            all.retain(|one| one.measured > 0);
            all.sort_by_key(|one| std::cmp::Reverse(one.measured));
            let which: Vec<String> = all
                .iter()
                .map(|one| format!("{}/{} {}", one.service, one.question, one.measured))
                .collect();
            eprintln!(
                "kept: {reused} measurements reused, {taken} taken, {unkept} of them not kept: {}",
                which.join(", ")
            );
            let (read, meshed) = kept.prepared_counts();
            if read + meshed > 0 {
                eprintln!("kept: {read} bodies read, {meshed} meshed");
            }
        }
        if let Err(error) = kept.save() {
            eprintln!("warning: --keep {}: {error}", path.display());
        }
    }
}
