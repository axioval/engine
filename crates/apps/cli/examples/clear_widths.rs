//! Lists the clear widths of a model's ways after a check, from what the check
//! measured (#690):
//!
//! ```sh
//! cargo run --example clear_widths -- model.ifc definitions.json ruleset.json
//! ```
//!
//! Nothing is measured for the list. It holds the ways the rules asked about,
//! so a way that is missing was not asked about.

use std::error::Error;
use std::fmt::Write as _;
use std::fs;

use axioval::engine::{KeptAnswer, KeptMeasurements, Runtime, compile_rulesets};
use axioval::ifc_geometry as geometry;

/// The questions whose answers tell how wide a way is, and by which name.
const WIDTHS: [(&str, &str, &str); 5] = [
    ("walking-surface", "clear-width", "clear-width"),
    ("walking-surface", "landing-clear-width", "clear-width"),
    ("walkability", "snapshot", "clear-width"),
    ("metric-routing", "route-legs", "width"),
    ("driving", "narrow-ways", "narrowest"),
];

/// Checks `model` and tells the clear widths the check measured, a line each.
///
/// # Errors
///
/// The model or a package cannot be read, or the check cannot run.
pub fn clear_widths(
    model: &[u8],
    definitions: &str,
    ruleset: &str,
    kept: &KeptMeasurements,
) -> Result<String, Box<dyn Error + Send + Sync>> {
    let session = axioval::ifc::import_ifc_session("model.ifc", model)?;
    let sources = session.snapshots().map(|one| one.source().clone());
    let bytes: geometry::ModelBytes = sources.map(|source| (source, model.to_vec())).collect();
    let (session, _) = geometry::attach(session, &bytes, geometry::Options::meshes(false))?;
    let registry = axioval::default_registry()?;
    let definitions = [serde_json::from_str(definitions)?];
    let rulesets = [serde_json::from_str(ruleset)?];
    let plan = compile_rulesets(&registry, &definitions, &rulesets)?;

    let mark = kept.mark();
    Runtime::new(registry)
        .with_kept_measurements(kept.clone())
        .run_session(&session, plan)?;
    let mut lines = String::new();
    for answer in kept.answers_since(mark) {
        list(&answer, &mut lines)?;
    }
    Ok(lines)
}

fn list(answer: &KeptAnswer, lines: &mut String) -> Result<(), std::fmt::Error> {
    let asked = (answer.service(), answer.question());
    let Some((.., name)) = WIDTHS
        .iter()
        .find(|(service, question, _)| (*service, *question) == asked)
    else {
        return Ok(());
    };
    let subject = answer.asked().next();
    let subject = subject.map_or_else(|| "the model".to_owned(), ToString::to_string);
    if let Some(refusal) = answer.refusal() {
        return writeln!(lines, "{subject}: not measured, {refusal}");
    }
    let from = match answer.read().count() {
        _ if answer.read_everything() => "all objects".to_owned(),
        count => format!("{count} objects"),
    };
    for width in answer.quantities().iter().filter(|one| one.name == *name) {
        let of = width.object.as_ref().map(ToString::to_string);
        let evidence = answer.evidence().first();
        writeln!(
            lines,
            "{}: {:.3} to {:.3} m clear, measured from {from}; {}",
            of.as_ref().unwrap_or(&subject),
            width.lower,
            width.upper,
            evidence.map_or("", |evidence| &evidence.locator),
        )?;
    }
    Ok(())
}

#[allow(dead_code)] // The test calls the function above.
fn main() -> Result<(), Box<dyn Error + Send + Sync>> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let [model, definitions, ruleset] = &arguments[..] else {
        return Err("name a model, a definition package and a ruleset".into());
    };
    let kept = KeptMeasurements::new();
    let widths = clear_widths(
        &fs::read(model)?,
        &fs::read_to_string(definitions)?,
        &fs::read_to_string(ruleset)?,
        &kept,
    )?;
    print!("{widths}");
    Ok(())
}
