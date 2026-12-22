//! The language and structure of a report's messages: `--locale` and
//! `--wordings`.

use std::error::Error;

use axioval::ir::Report;
use axioval::ir::wording::{Gaps, Locale, Recording};

/// The most missing texts named on stderr.
const NAMED: usize = 10;

/// What a report states of its messages beside the English text.
#[derive(clap::Args)]
pub(crate) struct WordingArgs {
    /// Word every message in this language too, `en` or `de`: the outputs
    /// people read (`--summary`, `--html`, `--xlsx`, `--bcf`) show it, and
    /// the JSON result carries it beside the English `message`, with the
    /// message's code and arguments as `--wordings` states them.
    #[arg(long, value_name = "LANG")]
    pub(crate) locale: Option<Locale>,
    /// State what every finding's and not-evaluated outcome's message says
    /// in the JSON result, for a program to word: a stable code and typed
    /// arguments (numbers with units, objects, nested causes).
    #[arg(long)]
    wordings: bool,
}

impl WordingArgs {
    /// Notes what the run's messages say, where an argument asks for it:
    /// held from before anything is read.
    pub(crate) fn record(&self) -> Option<Recording> {
        (self.wordings || self.locale.is_some()).then(Recording::start)
    }

    /// The language what the outputs word themselves is in.
    pub(crate) fn language(&self) -> Locale {
        self.locale.unwrap_or(Locale::En)
    }

    /// Words `report` as asked, telling on stderr which texts stay English.
    pub(crate) fn word(
        &self,
        report: &mut Report,
        recording: Option<&Recording>,
    ) -> Result<(), Box<dyn Error>> {
        if let Some(recording) = recording {
            let gaps = report.word(recording, &axioval::messages()?, self.locale);
            tell(&gaps, self.locale);
        }
        Ok(())
    }
}

/// Words a saved `report` in `locale`, from the wordings its check wrote.
pub(crate) fn translate(report: &mut Report, locale: Locale) -> Result<(), Box<dyn Error>> {
    let (unworded, gaps) = report.translate(&axioval::messages()?, locale);
    if unworded && locale != Locale::En {
        eprintln!(
            "warning: the result does not state what its messages say, so they stay English; \
             check with --wordings or --locale"
        );
    }
    tell(&gaps, Some(locale));
    Ok(())
}

fn tell(gaps: &Gaps, locale: Option<Locale>) {
    let list = |what: String, texts: &std::collections::BTreeSet<String>| {
        if texts.is_empty() {
            return;
        }
        eprintln!("warning: {} {what}", texts.len());
        for text in texts.iter().take(NAMED) {
            eprintln!("  {text}");
        }
        if texts.len() > NAMED {
            eprintln!("  and {} more", texts.len() - NAMED);
        }
    };
    list(
        "message(s) have no code, so they are stated as English text:".to_owned(),
        &gaps.uncatalogued,
    );
    if let Some(locale) = locale {
        list(
            format!("message(s) have no text in `{locale}` and stay English, by code:"),
            &gaps.untranslated,
        );
    }
}
