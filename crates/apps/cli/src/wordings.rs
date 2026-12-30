//! The language and structure of a report's messages: `--locale` and
//! `--wordings`.

use axioval::ifc_geometry::ModelDataCauses;
use axioval::ir::Report;
use axioval::ir::causes::{Cause, Words, causes};
use axioval::ir::message;
use std::error::Error;
use std::sync::OnceLock;

use axioval::ir::wording::{Catalogue, CatalogueFiles, Gaps, Locale, Recording, Wording};

use crate::digest::CheckOutput;

/// The command line's own messages.
const MESSAGES: CatalogueFiles = CatalogueFiles {
    owner: "axioval-cli",
    en: include_str!("../messages/en.json"),
    de: include_str!("../messages/de.json"),
};

/// Every catalogue the command line words a result with: the facade's, and
/// those of the IDS translation and of the command line itself.
pub(crate) fn catalogue() -> Result<Catalogue, Box<dyn Error>> {
    let mut files = axioval::message_files();
    files.extend([axioval_ids::MESSAGES, MESSAGES]);
    Ok(Catalogue::compile(&files)?)
}

/// What the command line itself says in another language, set once.
struct Speech {
    locale: Locale,
    catalogue: Catalogue,
    recording: Recording,
}

static SPEECH: OnceLock<Speech> = OnceLock::new();

/// Has [`said`] and [`tell`] speak `locale` from here on.
fn speak(locale: Option<Locale>) -> Result<(), Box<dyn Error>> {
    if let Some(locale) = locale.filter(|locale| *locale != Locale::En)
        && SPEECH.get().is_none()
    {
        let speech = Speech {
            locale,
            catalogue: catalogue()?,
            recording: Recording::start(),
        };
        // Lost only to another thread setting the same.
        let _ = SPEECH.set(speech);
    }
    Ok(())
}

/// `text`, a message of this program, in the language asked for.
pub(crate) fn said(text: String) -> String {
    let Some(speech) = SPEECH.get() else {
        return text;
    };
    let mut gaps = Gaps::default();
    speech
        .catalogue
        .word(&speech.recording, &text, Some(speech.locale), &mut gaps)
        .translation
        .map_or(text, |translation| translation.message)
}

/// Prints `text`, a message of this program, on stderr in the language
/// asked for.
pub(crate) fn tell(text: String) {
    eprintln!("{}", said(text));
}

/// `english`, or its translation where `wording` holds one.
pub(crate) fn shown<'a>(english: &'a str, wording: Option<&'a Wording>) -> &'a str {
    wording
        .and_then(|wording| wording.translation.as_ref())
        .map_or(english, |translation| &translation.message)
}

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
    /// Notes what the run's messages say, where an argument asks for it or
    /// an output sums up `causes` by them, and
    /// has the program speak the language asked for: held from before
    /// anything is read.
    pub(crate) fn record(&self, causes: bool) -> Result<Option<Recording>, Box<dyn Error>> {
        speak(self.locale)?;
        Ok((self.asked() || causes).then(Recording::start))
    }

    /// Whether the result is to state what its messages say.
    fn asked(&self) -> bool {
        self.wordings || self.locale.is_some()
    }

    /// Why `report` left outcomes open, in the language asked for.
    pub(crate) fn causes(
        &self,
        report: &Report,
        recording: Option<&Recording>,
        known: &ModelDataCauses,
    ) -> Result<Vec<Cause>, Box<dyn Error>> {
        let catalogue = catalogue()?;
        let words = Words {
            catalogue: &catalogue,
            recording,
            locale: self.language(),
        };
        Ok(causes(report, Some(words), |blame| known.explain(blame)))
    }

    /// The language what the outputs word themselves is in.
    pub(crate) fn language(&self) -> Locale {
        self.locale.unwrap_or(Locale::En)
    }

    /// Words `output` as asked, its report and what it states beside it,
    /// telling on stderr which texts stay English.
    pub(crate) fn word(
        &self,
        output: &mut CheckOutput,
        recording: Option<&Recording>,
    ) -> Result<(), Box<dyn Error>> {
        let Some(recording) = recording.filter(|_| self.asked()) else {
            return Ok(());
        };
        let catalogue = catalogue()?;
        let mut gaps = output.report.word(recording, &catalogue, self.locale);
        for (english, wording) in output.wordings() {
            *wording = Some(catalogue.word(recording, &english, self.locale, &mut gaps));
        }
        missing(&gaps, self.locale);
        Ok(())
    }
}

/// Words a saved result in `locale`, from the wordings its check wrote.
pub(crate) fn translate(output: &mut CheckOutput, locale: Locale) -> Result<(), Box<dyn Error>> {
    speak(Some(locale))?;
    let catalogue = catalogue()?;
    let (mut unworded, mut gaps) = output.report.translate(&catalogue, locale);
    for (_, wording) in output.wordings() {
        match wording {
            Some(wording) => catalogue.translate(wording, locale, &mut gaps.untranslated),
            None => unworded = true,
        }
    }
    if unworded && locale != Locale::En {
        tell(message!(
            "warning: the result does not state what its messages say, so they stay English; check with --wordings or --locale"
        ));
    }
    missing(&gaps, Some(locale));
    Ok(())
}

fn missing(gaps: &Gaps, locale: Option<Locale>) {
    let list = |what: String, texts: &std::collections::BTreeSet<String>| {
        if texts.is_empty() {
            return;
        }
        eprintln!("{}", said(what));
        for text in texts.iter().take(NAMED) {
            eprintln!("  {text}");
        }
        if texts.len() > NAMED {
            tell(message!("  and {more} more", more = texts.len() - NAMED));
        }
    };
    list(
        message!(
            "warning: {count} message(s) have no code, so they are stated as English text:",
            count = gaps.uncatalogued.len()
        ),
        &gaps.uncatalogued,
    );
    if let Some(locale) = locale {
        list(
            message!(
                "warning: {count} message(s) have no text in `{locale}` and stay English, by code:",
                count = gaps.untranslated.len(),
                locale
            ),
            &gaps.untranslated,
        );
    }
}
