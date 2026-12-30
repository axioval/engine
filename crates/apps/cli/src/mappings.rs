//! `check --mapping` and `axioval roles`: how the models state the roles rules
//! name (ADR 0010).

use std::collections::BTreeMap;
use std::error::Error;
use std::path::PathBuf;

use axioval::engine::{ExecutionPlan, Runtime};
use axioval::ir::{CheckedMapping, Report, RoleCount, WithoutRole, message};
use clap::Args;
use serde::Serialize;

use crate::{ModelArg, Outcome, geometry, load_definitions, model_arg};

/// Supplies `plan` with the mappings of each package file, in order.
///
/// # Errors
///
/// A file that cannot be read, and what refuses a package
/// ([`ExecutionPlan::supply_mapping`]).
pub(crate) fn supply(plan: &mut ExecutionPlan, files: &[PathBuf]) -> Result<(), Box<dyn Error>> {
    for path in files {
        for package in load_definitions(path)? {
            plan.supply_mapping(&package)
                .map_err(|error| format!("--mapping {}: {error}", path.display()))?;
        }
    }
    Ok(())
}

#[derive(Args)]
pub(crate) struct RolesArgs {
    /// The model to read (`PATH[:DISCIPLINE]`, as for `check`). Repeat for
    /// several.
    #[arg(long = "model", required = true, value_name = "PATH[:DISCIPLINE]", value_parser = model_arg)]
    models: Vec<ModelArg>,
    /// A definition package that declares roles: JSON, or an MCS
    /// `definitions` archive. Repeat for several.
    #[arg(long, required = true, value_name = "FILE")]
    definitions: Vec<PathBuf>,
    /// A package of mappings, as for `check`: the format's first, then an
    /// office's and the project's.
    #[arg(long = "mapping", value_name = "FILE")]
    mappings: Vec<PathBuf>,
    /// Mesh the models' bodies, for mappings that measure.
    #[arg(long)]
    geometry: bool,
    /// Print the result as JSON.
    #[arg(long)]
    json: bool,
}

/// What `axioval roles --json` prints.
#[derive(Serialize)]
struct Recognised<'a> {
    mappings: &'a [CheckedMapping],
    roles: &'a [RoleCount],
    without_role: &'a [WithoutRole],
}

/// Tells what each role found. The outcome is passed where every role is
/// stated for every source and nothing is undecided.
pub(crate) fn run(args: &RolesArgs) -> Result<Outcome, Box<dyn Error>> {
    let mut vocabulary = Vec::new();
    for path in &args.definitions {
        vocabulary.extend(load_definitions(path)?);
    }
    let registry = axioval::default_registry()?;
    let mut plan = axioval::engine::recognition_plan(&registry, &vocabulary)?;
    supply(&mut plan, &args.mappings)?;
    let (mut session, bytes) = crate::sources(&args.models)?;
    if args.geometry {
        (session, _) = geometry::attach(session, &bytes, geometry::Options::meshes(false))
            .map_err(|error| format!("geometry: {error}"))?;
    }
    let mappings = plan.mappings().packages().to_vec();
    let names: BTreeMap<String, String> = plan
        .mappings()
        .roles()
        .iter()
        .map(|(id, role)| (id.clone(), role.name.default.clone()))
        .collect();
    let report = Runtime::new(registry).run_session(&session, plan)?;
    if args.json {
        println!(
            "{}",
            serde_json::to_string_pretty(&Recognised {
                mappings: &mappings,
                roles: &report.roles,
                without_role: &report.without_role,
            })?
        );
    } else {
        print(&report, &names);
    }
    let open = report
        .roles
        .iter()
        .any(|count| !count.stated || count.undecided > 0);
    Ok(if open {
        Outcome::Incomplete
    } else {
        Outcome::Passed
    })
}

fn print(report: &Report, names: &BTreeMap<String, String>) {
    let mut source = None;
    let mut counts: Vec<&RoleCount> = report.roles.iter().collect();
    counts.sort_by_key(|count| (&count.source, &count.role));
    for count in counts {
        if source != Some(&count.source) {
            println!("{}", count.source);
            source = Some(&count.source);
        }
        let name = names.get(&count.role).unwrap_or(&count.role);
        let found = if !count.stated {
            message!("no mapping states it")
        } else if count.undecided > 0 {
            message!(
                "{objects} object(s), {undecided} undecided",
                objects = count.objects,
                undecided = count.undecided
            )
        } else {
            message!("{objects} object(s)", objects = count.objects)
        };
        println!("  {name} ({}): {found}", count.role);
        for why in &count.why {
            println!("    {why}");
        }
        if !count.other_kind.is_empty() {
            let objects: Vec<String> = count.other_kind.iter().map(ToString::to_string).collect();
            println!(
                "    {}",
                message!(
                    "of another kind by the model: {objects}",
                    objects = objects.join(", ")
                )
            );
        }
    }
    if report.without_role.is_empty() {
        return;
    }
    println!("{}", message!("Physical objects without a role:"));
    for group in &report.without_role {
        let examples: Vec<String> = group.examples.iter().map(ToString::to_string).collect();
        println!(
            "  {} {}: {}",
            group.objects,
            group.kind,
            examples.join(", ")
        );
    }
}
