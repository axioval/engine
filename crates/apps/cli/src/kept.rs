//! `check --keep`: measurements in a file, from one check to the next (#689).

use std::path::PathBuf;

use axioval::engine::{KeptMeasurements, memory};
use clap::Args;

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
}

impl KeepArgs {
    /// The store in the file named, if one is.
    pub(crate) fn open(&self) -> Result<Option<KeptMeasurements>, String> {
        let Some(path) = &self.keep else {
            return Ok(None);
        };
        KeptMeasurements::in_file(path, self.keep_limit)
            .map(Some)
            .map_err(|error| format!("--keep {}: {error}", path.display()))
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
        }
        if let Err(error) = kept.save() {
            eprintln!("warning: --keep {}: {error}", path.display());
        }
    }
}
