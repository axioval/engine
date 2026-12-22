//! `--binary`: a result, and its meshes when asked, in the binary
//! interchange format of `axioval-binary`; a result read back out of one;
//! and `axioval binary`, which lists a file and converts to and from JSON.

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

use axioval::binary::{Colour, Container, Contents, Exactness, Kind, MAGIC, Mesh, Section, cbor};
use axioval::icdd::file_name;
use axioval::ifc_geometry::KeptMesh;
use axioval::ir::ObjectId;
use clap::{Args, Subcommand};
use serde::Serialize;

use crate::CheckOutput;

/// How `--binary` writes a file.
#[derive(Args)]
pub(crate) struct BinaryArgs {
    /// Also write the result in the open binary interchange format: the
    /// same as the JSON result, bit for bit, smaller and with its summary
    /// readable on its own. `axioval report` reads it back and `axioval
    /// binary to-json` writes it as JSON again.
    #[arg(long, value_name = "FILE")]
    pub binary: Option<PathBuf>,
    /// Put every meshed body into the `--binary` file: its vertices in
    /// model metres and its triangles, each mesh readable on its own. Needs
    /// `--geometry`, and meshes every body.
    #[arg(long, requires_all = ["binary", "geometry"])]
    pub binary_meshes: bool,
}

impl BinaryArgs {
    /// The meshes of `kept` the file holds, taken out of it unless
    /// `needed` elsewhere; none without `--binary-meshes`.
    pub(crate) fn meshes(
        &self,
        kept: &mut BTreeMap<ObjectId, KeptMesh>,
        needed: bool,
    ) -> Vec<Mesh> {
        if !self.binary_meshes {
            return Vec::new();
        }
        let kept = if needed {
            kept.clone()
        } else {
            std::mem::take(kept)
        };
        kept.into_iter().map(mesh).collect()
    }

    /// The path and bytes of the file `--binary` asks for.
    pub(crate) fn build(
        &self,
        output: &CheckOutput,
        mut meshes: Vec<Mesh>,
    ) -> Result<Option<crate::Document>, Box<dyn Error>> {
        let Some(path) = &self.binary else {
            return Ok(None);
        };
        // Two revisions' meshes come one after the other.
        meshes.sort_by(|a, b| a.object.cmp(&b.object));
        let bytes = Contents::of_result(output)
            .and_then(|contents| Contents { meshes, ..contents }.to_bytes())
            .map_err(|error| format!("{}: {error}", path.display()))?;
        Ok(Some((path.clone(), bytes)))
    }
}

/// The bridge gives meshes in the model's own coordinates and does not say
/// how far each is from its body.
fn mesh((object, kept): (ObjectId, KeptMesh)) -> Mesh {
    let colour = kept.colour().map(|colour| Colour {
        rgb: colour.rgb,
        transparency: colour.transparency,
    });
    let (positions, triangles) = kept.into_parts();
    Mesh {
        object,
        exactness: Exactness::Unstated,
        origin: [0.0; 3],
        colour,
        positions,
        triangles,
    }
}

/// The result in the binary file at `path`; `None` when it is a file of
/// another format.
pub(crate) fn result(path: &Path) -> Result<Option<CheckOutput>, Box<dyn Error>> {
    let shown = path.display();
    let refused = |error: &dyn std::fmt::Display| format!("{shown}: {error}");
    let mut file = File::open(path).map_err(|error| refused(&error))?;
    let mut start = Vec::new();
    file.by_ref()
        .take(MAGIC.len() as u64)
        .read_to_end(&mut start)
        .map_err(|error| refused(&error))?;
    if start != MAGIC {
        return Ok(None);
    }
    // The meshes, which a result does not need, are not read.
    let container = Container::open(file).map_err(|error| refused(&error))?;
    let result = container.result().map_err(|error| refused(&error))?;
    let result = result.ok_or_else(|| refused(&"the file holds no check result"))?;
    Ok(Some(result))
}

#[derive(Subcommand)]
pub(crate) enum BinaryCommand {
    /// List what a binary interchange file holds, every byte of it checked.
    ///
    /// Exit status: 0 everything was understood; 4 it holds sections this
    /// version does not know, which are listed; 1 the file is refused; 2
    /// invalid usage.
    Read(ReadArgs),
    /// Write what a binary interchange file holds as JSON, one file each:
    /// the result exactly as `check --report` wrote it, a bare report, each
    /// rule package, and tables.
    ///
    /// Exit status: 0 everything was written; 4 the file holds what JSON has
    /// no form for (meshes, sections not known), which is listed; 1 nothing
    /// was written; 2 invalid usage.
    ToJson(ToJsonArgs),
    /// Write a JSON result and rule packages as one binary interchange file.
    ///
    /// Exit status: 0 written; 1 nothing was written; 2 invalid usage.
    FromJson(FromJsonArgs),
}

#[derive(Args)]
pub(crate) struct ReadArgs {
    /// The binary interchange file.
    file: PathBuf,
}

#[derive(Args)]
pub(crate) struct ToJsonArgs {
    /// The binary interchange file.
    file: PathBuf,
    /// The directory to write into, made if it is not there. Files are named
    /// `result.json`, `report.json`, `<id>.definitions.json`,
    /// `<id>.ruleset.json` and `tables.json`.
    #[arg(long, value_name = "DIR")]
    out: PathBuf,
}

#[derive(Args)]
#[command(group(clap::ArgGroup::new("input").required(true).multiple(true)))]
pub(crate) struct FromJsonArgs {
    /// A result saved by `check --report` or `compare --report`.
    #[arg(long, value_name = "FILE", group = "input")]
    result: Option<PathBuf>,
    /// A definition package (JSON, or an MCS `definitions` archive); repeat
    /// for several.
    #[arg(long = "definitions", value_name = "FILE", group = "input")]
    definitions: Vec<PathBuf>,
    /// A ruleset (JSON, or an MCS `ruleset` archive, whose definitions are
    /// taken along); repeat for several.
    #[arg(long = "ruleset", value_name = "FILE", group = "input")]
    rulesets: Vec<PathBuf>,
    /// Where to write the binary interchange file.
    #[arg(long, value_name = "FILE")]
    out: PathBuf,
}

/// Runs `axioval binary`; whether everything was understood and written.
pub(crate) fn run(command: &BinaryCommand) -> Result<bool, Box<dyn Error>> {
    match command {
        BinaryCommand::Read(args) => read(args),
        BinaryCommand::ToJson(args) => to_json(args),
        BinaryCommand::FromJson(args) => from_json(args).map(|()| true),
    }
}

fn bytes(path: &Path) -> Result<Vec<u8>, Box<dyn Error>> {
    Ok(std::fs::read(path).map_err(|error| format!("{}: {error}", path.display()))?)
}

fn read(args: &ReadArgs) -> Result<bool, Box<dyn Error>> {
    let shown = args.file.display();
    let bytes = bytes(&args.file)?;
    let container = Container::read(&bytes).map_err(|error| format!("{shown}: {error}"))?;
    let contents = container
        .contents()
        .map_err(|error| format!("{shown}: {error}"))?;
    println!(
        "format version {}.{}, {} bytes",
        axioval::binary::MAJOR,
        container.minor(),
        bytes.len()
    );
    let listed = |section: &&Section| {
        !matches!(
            Kind::from_code(section.kind),
            Some(Kind::Positions | Kind::Triangles)
        )
    };
    for section in container.sections().iter().filter(listed) {
        println!("  {}: {} bytes", section.name(), section.length);
    }
    if let Some(summary) = container
        .summary()
        .map_err(|error| format!("{shown}: {error}"))?
    {
        println!(
            "report: {} finding(s), {} not evaluated, {} rule(s), {} table(s)",
            summary.outcomes.findings,
            summary.outcomes.not_evaluated,
            summary.rules.len(),
            summary.tables
        );
    }
    for package in &contents.definitions {
        println!(
            "definitions: {:?} {}",
            package.package.id, package.package.version
        );
    }
    for ruleset in &contents.rulesets {
        println!(
            "ruleset: {:?} {}",
            ruleset.package.id, ruleset.package.version
        );
    }
    if !contents.meshes.is_empty() {
        let count = |of: fn(&Mesh) -> usize| contents.meshes.iter().map(of).sum::<usize>();
        println!(
            "meshes: {}, {} vertices, {} triangles",
            contents.meshes.len(),
            count(|mesh| mesh.positions.len()),
            count(|mesh| mesh.triangles.len())
        );
    }
    if !contents.unknown.is_empty() {
        println!("{} section(s) not understood", contents.unknown.len());
    }
    Ok(contents.unknown.is_empty())
}

fn json(value: &impl Serialize) -> Result<Vec<u8>, serde_json::Error> {
    let mut json = serde_json::to_vec_pretty(value)?;
    json.push(b'\n');
    Ok(json)
}

fn to_json(args: &ToJsonArgs) -> Result<bool, Box<dyn Error>> {
    let shown = args.file.display();
    let bytes = bytes(&args.file)?;
    let refused = |error: axioval::binary::Error| format!("{shown}: {error}");
    let container = Container::read(&bytes).map_err(refused)?;
    let contents = container.contents().map_err(refused)?;
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    match (
        container.result::<CheckOutput>().map_err(refused)?,
        &contents.report,
    ) {
        (Some(result), _) => files.push(("result.json".into(), json(&result)?)),
        (None, Some(report)) => files.push(("report.json".into(), json(report)?)),
        (None, None) => {}
    }
    for package in &contents.definitions {
        let name = file_name(&package.package.id);
        files.push((format!("{name}.definitions.json"), json(package)?));
    }
    for ruleset in &contents.rulesets {
        let name = file_name(&ruleset.package.id);
        files.push((format!("{name}.ruleset.json"), json(ruleset)?));
    }
    if let Some(tables) = &contents.tables {
        files.push(("tables.json".into(), json(tables)?));
    }
    // Ids alike but for case, or for what a file name takes.
    let mut taken = BTreeSet::new();
    for (name, _) in &files {
        if !taken.insert(name.to_lowercase()) {
            return Err(format!("{shown}: two of its packages would both be {name:?}").into());
        }
    }
    let directory = args.out.display();
    std::fs::create_dir_all(&args.out).map_err(|error| format!("{directory}: {error}"))?;
    for (name, bytes) in &files {
        let path = args.out.join(name);
        crate::write(&path, bytes)?;
        println!("{}", path.display());
    }
    let (meshes, unknown) = (contents.meshes.len(), contents.unknown.len());
    if meshes > 0 {
        eprintln!("warning: {meshes} mesh(es) are not written: JSON has no form for them");
    }
    if unknown > 0 {
        eprintln!("warning: {unknown} section(s) this version does not know are not written");
    }
    Ok(meshes == 0 && unknown == 0)
}

fn from_json(args: &FromJsonArgs) -> Result<(), Box<dyn Error>> {
    let mut contents = match &args.result {
        Some(path) => {
            let shown = path.display();
            let refused = |error: &dyn std::fmt::Display| format!("{shown}: {error}");
            let output = crate::load_result(path)?;
            if !bytes(path)?.starts_with(&MAGIC) {
                // Every member of the document, not only those `output`
                // knows, or none.
                let text = crate::icdd::result_bytes(path)?;
                let value: serde_json::Value = crate::parse(path, &text)?;
                let document = cbor::to_vec(&value).map_err(|error| refused(&error))?;
                cbor::from_slice_exact::<CheckOutput>(&document, cbor::Limits::default())
                    .map_err(|error| refused(&error.problem))?;
            }
            Contents::of_result(&output).map_err(|error| refused(&error))?
        }
        None => Contents::default(),
    };
    (contents.definitions, contents.rulesets) = crate::packages(&args.definitions, &args.rulesets)?;
    let shown = args.out.display();
    let bytes = contents
        .to_bytes()
        .map_err(|error| format!("{shown}: {error}"))?;
    crate::write(&args.out, &bytes)
}
