//! `axioval validate`: bind rulesets, or check one rule or expression draft
//! within them with positioned diagnostics, optionally dry-running it on a
//! model, once or as a long-lived JSON-lines process for editors.

use std::error::Error;
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};

use axioval::engine::draft::{
    DraftValidation, ExpressionTraces, validate_expression, validate_rule,
};
use axioval::engine::neutrality::words_of_a_source;
use axioval::engine::{
    CapabilityRegistry, ObjectComparisons, Runtime, check_definitions, compile_rulesets,
};
use axioval::ir::wording::{Catalogue, Locale, Recording};
use axioval::ir::{DefinitionPackage, RuleSetPackage};
use clap::Args;
use serde_json::{Value, json};

use crate::wordings::catalogue;
use crate::{ModelArg, Outcome, model_arg, packages};

#[derive(Args)]
pub(crate) struct ValidateArgs {
    /// A definition package (JSON, or an MCS `definitions` archive); repeat
    /// for several. A ruleset archive carries its own.
    #[arg(long)]
    definitions: Vec<PathBuf>,
    /// A ruleset (JSON, or an MCS `ruleset` archive); repeat to bind
    /// several together, as `check` does. With a draft, they are its
    /// context. Without one, the definition packages are checked alone.
    #[arg(long = "ruleset", required_unless_present = "definitions")]
    rulesets: Vec<PathBuf>,
    /// A rule draft (one rule as a ruleset writes it, JSON; `-` reads
    /// standard input): it replaces the context's rule of the same id or
    /// joins the first ruleset. Prints its diagnostics as JSON. Exit
    /// status: 0 valid, 3 refused, 1 the context cannot be read.
    #[arg(long, value_name = "FILE", requires = "rulesets", conflicts_with_all = ["expression", "serve"])]
    rule: Option<PathBuf>,
    /// An expression draft (JSON; `-` reads standard input), checked as
    /// the `--parameter` of the context's rule `--into`.
    #[arg(long, value_name = "FILE", requires = "into", conflicts_with = "serve")]
    expression: Option<PathBuf>,
    /// The context's rule an expression draft is placed in.
    #[arg(long, value_name = "RULE")]
    into: Option<String>,
    /// The parameter an expression draft is placed as.
    #[arg(long, value_name = "NAME", default_value = "requirement")]
    parameter: String,
    /// Serve drafts as JSON lines: each line read is `{"rule": …}` or
    /// `{"expression": …, "into": "rule", "parameter": "requirement"}`,
    /// each answered by one line of diagnostics, until standard input ends.
    #[arg(long, requires = "rulesets")]
    serve: bool,
    /// Dry-run a valid draft on this model (`PATH[:DISCIPLINE]`, as for
    /// `check`; repeat for several): print how the drafted rule judged
    /// each object, with every expression's trace.
    #[arg(long = "model", value_name = "PATH[:DISCIPLINE]", value_parser = model_arg)]
    models: Vec<ModelArg>,
    /// With `--model`, mesh the model's bodies so geometric values answer.
    #[arg(long, requires = "models")]
    geometry: bool,
    /// Say what is wrong with a draft in this language, `en` or `de`. With
    /// `--serve`, for the requests that state no `locale` of their own.
    #[arg(long, value_name = "LANG", conflicts_with = "models")]
    locale: Option<Locale>,
    /// Refuse rulesets that name a word of a format: a relationship or class
    /// of its schema, or a concept bound to its names instead of a role.
    /// Without it, each is a warning.
    #[arg(long, requires = "rulesets", conflicts_with_all = ["rule", "expression", "serve"])]
    neutral: bool,
}

fn read(path: &Path) -> Result<String, Box<dyn Error>> {
    if path == Path::new("-") {
        let mut text = String::new();
        std::io::Read::read_to_string(&mut std::io::stdin(), &mut text)?;
        return Ok(text);
    }
    std::fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()).into())
}

/// One draft's answer, without a dry run.
fn answer(validation: &DraftValidation) -> Value {
    let mut answer = json!({
        "valid": validation.diagnostics.is_empty(),
        "rule": validation.rule,
        "diagnostics": validation.diagnostics,
    });
    if !validation.warnings.is_empty() {
        answer["warnings"] = json!(validation.warnings);
    }
    answer
}

/// Whether a report's rule id is the drafted rule's, qualified or not.
fn is_rule(reported: &str, drafted: &str) -> bool {
    reported == drafted
        || reported
            .strip_suffix(drafted)
            .is_some_and(|package| package.ends_with('/'))
}

/// The catalogue and the language diagnostics are worded in.
struct Words {
    catalogue: Catalogue,
    /// Where a request states none.
    locale: Locale,
}

impl Words {
    /// What `validate` answers, worded in `locale`.
    fn of<E>(
        &self,
        locale: Locale,
        validate: impl FnOnce() -> Result<DraftValidation, E>,
    ) -> Result<DraftValidation, E> {
        if locale == Locale::En {
            return validate();
        }
        // Held for one draft, so that a served process keeps no notes.
        let recording = Recording::start();
        let mut validation = validate()?;
        validation.word(&recording, &self.catalogue, locale);
        Ok(validation)
    }

    /// The language a request asks for.
    fn asked(&self, request: &Value) -> Result<Locale, String> {
        match request.get("locale") {
            None => Ok(self.locale),
            Some(tag) => tag
                .as_str()
                .and_then(|tag| tag.parse().ok())
                .ok_or_else(|| format!("`locale` is `en` or `de`, not {tag}")),
        }
    }
}

struct Context {
    registry: CapabilityRegistry,
    definitions: Vec<DefinitionPackage>,
    rulesets: Vec<RuleSetPackage>,
}

impl Context {
    fn validate(&self, request: &Value) -> Result<DraftValidation, String> {
        if let Some(rule) = request.get("rule").filter(|rule| rule.is_object()) {
            return Ok(validate_rule(
                &self.registry,
                &self.definitions,
                &self.rulesets,
                &rule.to_string(),
            )
            .warn_of(&axioval::source_words(), &rule.to_string()));
        }
        let expression = request
            .get("expression")
            .ok_or("a request states `rule` (an object) or `expression`")?;
        let into = request
            .get("into")
            .and_then(Value::as_str)
            .ok_or("an expression request states `into`, the rule it goes in")?;
        let parameter = request
            .get("parameter")
            .and_then(Value::as_str)
            .unwrap_or("requirement");
        Ok(validate_expression(
            &self.registry,
            &self.definitions,
            &self.rulesets,
            into,
            parameter,
            &expression.to_string(),
        )
        .warn_of(&axioval::source_words(), &expression.to_string()))
    }
}

fn serve(context: &Context, words: &Words) -> Result<Outcome, Box<dyn Error>> {
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout().lock();
    for line in stdin.lock().lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let response = match serde_json::from_str::<Value>(&line) {
            Ok(request) => match words
                .asked(&request)
                .and_then(|locale| words.of(locale, || context.validate(&request)))
            {
                Ok(validation) => answer(&validation),
                Err(why) => json!({"valid": false, "error": why}),
            },
            Err(error) => {
                json!({"valid": false, "error": format!("the request is not JSON: {error}")})
            }
        };
        writeln!(stdout, "{response}")?;
        stdout.flush()?;
    }
    Ok(Outcome::Passed)
}

/// How the drafted rule judged each object of the models.
fn dry_run(args: &ValidateArgs, validation: DraftValidation) -> Result<Value, Box<dyn Error>> {
    let (Some(plan), Some(rule)) = (validation.plan, validation.rule) else {
        return Err("only a valid draft runs".into());
    };
    let (session, bytes) = crate::sources(&args.models)?;
    let session = if args.geometry {
        crate::geometry::attach(session, &bytes, crate::geometry::Options::meshes(false))
            .map_err(|error| format!("geometry: {error}"))?
            .0
    } else {
        session
    };
    let recorder = ExpressionTraces::new();
    let comparisons = ObjectComparisons::new();
    let snapshots: Vec<_> = session.snapshots().cloned().collect();
    let session = session
        .with_host_service(recorder.clone(), &snapshots)?
        .with_host_service(comparisons.clone(), &snapshots)?;
    let report = Runtime::new(axioval::default_registry()?).run_session(&session, plan)?;
    let traced: Vec<_> = recorder
        .take()
        .into_iter()
        .filter(|trace| is_rule(&trace.rule, &rule))
        .collect();
    let findings: Vec<_> = report
        .findings()
        .iter()
        .filter(|finding| is_rule(&finding.rule_id.to_string(), &rule))
        .collect();
    let not_evaluated: Vec<_> = report
        .not_evaluated()
        .iter()
        .filter(|outcome| is_rule(&outcome.rule_id.to_string(), &rule))
        .collect();
    let mut compared = comparisons.take();
    compared.retain(|one| is_rule(&one.rule, &rule));
    Ok(json!({
        "traces": traced,
        "comparisons": compared,
        "findings": findings,
        "notEvaluated": not_evaluated,
    }))
}

pub(crate) fn run(args: &ValidateArgs) -> Result<Outcome, Box<dyn Error>> {
    let (definitions, rulesets) = packages(&args.definitions, &args.rulesets)?;
    let registry = axioval::default_registry()?;
    if args.rule.is_none() && args.expression.is_none() && !args.serve {
        if !args.models.is_empty() {
            return Err("`--model` dry-runs a draft: give `--rule` or `--expression`".into());
        }
        if rulesets.is_empty() {
            let count = check_definitions(&registry, &definitions)?;
            println!("validated {count} rule definition(s)");
            return Ok(Outcome::Passed);
        }
        let plan = compile_rulesets(&registry, &definitions, &rulesets)?;
        let words = Words {
            catalogue: catalogue()?,
            locale: args.locale.unwrap_or(Locale::En),
        };
        let warnings = words.of(words.locale, || {
            Ok::<_, Box<dyn Error>>(DraftValidation {
                diagnostics: Vec::new(),
                plan: None,
                rule: None,
                warnings: words_of_a_source(&axioval::source_words(), &definitions, &rulesets),
            })
        })?;
        let warnings = warnings.warnings;
        for warning in &warnings {
            let rule = warning.rule.as_deref().map(|rule| format!("{rule}: "));
            let at = warning.pointer.as_deref().map(|at| format!(" ({at})"));
            eprintln!(
                "{}: {}{}{}",
                if args.neutral { "error" } else { "warning" },
                rule.unwrap_or_default(),
                warning.message,
                at.unwrap_or_default()
            );
        }
        println!("validated {} executable rule(s)", plan.rules().len());
        return Ok(if args.neutral && !warnings.is_empty() {
            Outcome::Findings
        } else {
            Outcome::Passed
        });
    }
    let context = Context {
        registry,
        definitions,
        rulesets,
    };
    let words = Words {
        catalogue: catalogue()?,
        locale: args.locale.unwrap_or(Locale::En),
    };
    if args.serve {
        return serve(&context, &words);
    }
    let validation = words.of(words.locale, || validated(args, &context))?;
    let mut output = answer(&validation);
    let valid = validation.diagnostics.is_empty();
    if valid && !args.models.is_empty() {
        output["dryRun"] = dry_run(args, validation)?;
    }
    let mut json = serde_json::to_string_pretty(&output)?;
    json.push('\n');
    std::io::stdout().write_all(json.as_bytes())?;
    Ok(if valid {
        Outcome::Passed
    } else {
        Outcome::Findings
    })
}

/// The one draft the arguments name.
fn validated(args: &ValidateArgs, context: &Context) -> Result<DraftValidation, Box<dyn Error>> {
    Ok(match (&args.rule, &args.expression) {
        (Some(path), _) => {
            let draft = read(path)?;
            let (registry, definitions) = (&context.registry, &context.definitions);
            validate_rule(registry, definitions, &context.rulesets, &draft)
                .warn_of(&axioval::source_words(), &draft)
        }
        (None, Some(path)) => {
            let draft = read(path)?;
            validate_expression(
                &context.registry,
                &context.definitions,
                &context.rulesets,
                args.into.as_deref().unwrap_or_default(),
                &args.parameter,
                &draft,
            )
            .warn_of(&axioval::source_words(), &draft)
        }
        (None, None) => unreachable!("handled above"),
    })
}

#[cfg(test)]
mod tests {
    use super::is_rule;

    #[test]
    fn a_qualified_rule_id_is_the_drafted_rule() {
        assert!(is_rule("r1", "r1"));
        assert!(is_rule("package/r1", "r1"));
        assert!(!is_rule("package/xr1", "r1"));
        assert!(!is_rule("r10", "r1"));
    }
}
