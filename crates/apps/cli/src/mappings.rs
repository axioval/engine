//! `check --mapping` and `axioval roles`: how the models state the roles rules
//! name (ADR 0010).

use std::collections::BTreeMap;
use std::error::Error;
use std::path::PathBuf;

use axioval::engine::{ExecutionPlan, Recognised, Runtime};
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
    /// Tell each object as well: those that have a role and by which mapping,
    /// those that cannot be told and why, and all without any role.
    #[arg(long)]
    objects: bool,
    /// Print the result as JSON.
    #[arg(long)]
    json: bool,
}

/// What `axioval roles --json` prints.
#[derive(Serialize)]
struct Counted<'a> {
    mappings: &'a [CheckedMapping],
    roles: &'a [RoleCount],
    without_role: &'a [WithoutRole],
    /// With `--objects` alone.
    #[serde(skip_serializing_if = "Option::is_none")]
    objects: Option<&'a Recognised>,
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
    let runtime = Runtime::new(registry);
    let recognised = args
        .objects
        .then(|| runtime.recognise_session(&session, plan.clone()))
        .transpose()?;
    let report = runtime.run_session(&session, plan)?;
    if args.json {
        println!(
            "{}",
            serde_json::to_string_pretty(&Counted {
                mappings: &mappings,
                roles: &report.roles,
                without_role: &report.without_role,
                objects: recognised.as_ref(),
            })?
        );
    } else {
        print(&report, &names);
        if let Some(recognised) = &recognised {
            print_objects(recognised);
        }
    }
    let open = report
        .roles
        .iter()
        .any(|count| !count.stated || count.undecided > 0 || unmarked(count));
    Ok(if open {
        Outcome::Incomplete
    } else {
        Outcome::Passed
    })
}

/// Whether no object has the role and the model leaves unsaid of some what it
/// rests on: nobody may have marked any.
fn unmarked(count: &RoleCount) -> bool {
    count.objects == 0 && count.silent > 0
}

fn print_objects(recognised: &Recognised) {
    for (role, found) in &recognised.roles {
        println!("{role}");
        for one in &found.objects {
            println!("  {} ({})", one.object, one.mapping);
        }
        for one in &found.undecided {
            println!("  {}: {}", one.object, one.why);
        }
        for one in &found.silent {
            println!(
                "  {}",
                message!(
                    "{object} is taken not to have it: {why}",
                    object = one.object,
                    why = one.not_stated
                )
            );
        }
    }
    for group in &recognised.without_role {
        println!("{} {}", group.source, group.kind);
        for object in &group.objects {
            println!("  {object}");
        }
    }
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
        if count.silent > 0 {
            println!(
                "    {}",
                message!(
                    "{silent} object(s) are taken not to have it, since the model does not say: {why}",
                    silent = count.silent,
                    why = count.not_stated.first().map_or("", String::as_str)
                )
            );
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
