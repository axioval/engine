//! What an IFC file states about itself as a whole: the applications that
//! wrote it, the project it describes and when it was written.
//!
//! The view definitions are those the header's `FILE_DESCRIPTION` lists as
//! `ViewDefinition [A, B]`; the author and the organisation are the header's
//! `FILE_NAME` ones. The units are the project's, by the names the schema
//! gives them (`millimetre`, `square metre`) or, for a conversion based unit,
//! its own name in lower case (`foot`).
//!
//! The time is the header's `FILE_NAME.time_stamp`, as written; a blank one
//! states none.
//!
//! The authoring application is `IfcOwnerHistory.OwningApplication`, an
//! `IfcApplication` whose `ApplicationFullName` names it; the project is
//! `IfcProject.Name`. Every owner history and project of the file is read,
//! so the values are complete: a file without owner histories states no
//! application. A reference that does not lead to an `IfcApplication`, or a
//! name that is not text, leaves the field unread rather than dropping the
//! value, so a `source` selector over it is not evaluated, never a non-match.
//! The schema comes from the snapshot and the file name from the host.

use ifc_model::{Entity, Model, Value};

use axioval_engine::SourceMetadata;
use axioval_ir::contract::SourceField;

use crate::release::Release;

/// The metadata the file states: every field it reads exactly.
pub(crate) fn read(release: Release, model: &Model) -> SourceMetadata {
    let mut metadata =
        SourceMetadata::new().with(SourceField::Timestamp, [model.header().time_stamp.clone()]);
    let header = model.header();
    metadata = metadata
        .with(SourceField::ViewDefinition, views(&header.description))
        .with(SourceField::Author, header.author.clone())
        .with(SourceField::Organization, header.organization.clone());
    for (field, kind) in [
        (SourceField::LengthUnit, "LENGTHUNIT"),
        (SourceField::AreaUnit, "AREAUNIT"),
        (SourceField::VolumeUnit, "VOLUMEUNIT"),
    ] {
        if let Some(units) = units(release, model, kind) {
            metadata = metadata.with(field, units);
        }
    }
    if let Some(applications) = applications(release, model) {
        metadata = metadata.with(SourceField::Application, applications);
    }
    if let Some(projects) = projects(release, model) {
        metadata = metadata.with(SourceField::Project, projects);
    }
    metadata
}

/// The view definitions among the header's descriptions, written
/// `ViewDefinition [A, B]` as the implementers' agreements state it, the
/// keyword in any case.
fn views(descriptions: &[String]) -> Vec<String> {
    const KEYWORD: &str = "viewdefinition";
    descriptions
        .iter()
        .filter_map(|text| {
            let text = text.trim();
            let head = text.get(..KEYWORD.len())?;
            let rest = text[KEYWORD.len()..].trim_start();
            head.eq_ignore_ascii_case(KEYWORD)
                .then(|| rest.strip_prefix('['))
                .flatten()?
                .split(']')
                .next()
        })
        .flat_map(|listed| listed.split(','))
        .map(|view| view.trim().to_owned())
        .collect()
}

/// The units of `kind` every project assigns; `None` when one cannot be
/// read exactly.
pub(crate) fn units(release: Release, model: &Model, kind: &str) -> Option<Vec<String>> {
    let context = slot(release, "IfcProject", "UnitsInContext")?;
    let assigned = slot(release, "IfcUnitAssignment", "Units")?;
    let mut names = Vec::new();
    for (_, project) in model.iter() {
        if !release.schema.is_a(&project.type_name, "IFCPROJECT") {
            continue;
        }
        let assignment = match project.attribute(context) {
            None | Some(Value::Null) => continue,
            Some(Value::Ref(assignment)) => model.get(*assignment)?,
            Some(_) => return None,
        };
        let Some(Value::List(units)) = assignment.attribute(assigned) else {
            return None;
        };
        for unit in units {
            let Value::Ref(unit) = unit else {
                return None;
            };
            let unit = model.get(*unit)?;
            // Derived and monetary units are of no named kind.
            if !release.schema.is_a(&unit.type_name, "IFCNAMEDUNIT") {
                continue;
            }
            let of = slot(release, &unit.type_name, "UnitType")?;
            if !matches!(unit.attribute(of), Some(Value::Enum(value)) if value.eq_ignore_ascii_case(kind))
            {
                continue;
            }
            names.push(unit_name(release, unit)?);
        }
    }
    Some(names)
}

/// A named unit's name: a prefix joined to the base unit it scales
/// (`MILLI` and `SQUARE_METRE` are `square millimetre`).
fn unit_name(release: Release, unit: &Entity) -> Option<String> {
    let named = slot(release, &unit.type_name, "Name");
    if !release.schema.is_a(&unit.type_name, "IFCSIUNIT") {
        return Some(text(unit.attribute(named?)?)?.trim().to_lowercase());
    }
    let word = |slot: usize| match unit.attribute(slot) {
        Some(Value::Enum(value)) => Some(value.to_lowercase()),
        _ => None,
    };
    let name = word(named?)?.replace('_', " ");
    let Some(prefix) = word(slot(release, "IfcSIUnit", "Prefix")?) else {
        return Some(name);
    };
    Some(match name.rsplit_once(' ') {
        Some((power, base)) => format!("{power} {prefix}{base}"),
        None => format!("{prefix}{name}"),
    })
}

fn slot(release: Release, entity: &str, attribute: &str) -> Option<usize> {
    release
        .schema
        .attribute_names(entity)
        .iter()
        .position(|name| *name == attribute)
}

/// Every owner history's owning application, by full name; `None` when one
/// cannot be read exactly.
fn applications(release: Release, model: &Model) -> Option<Vec<String>> {
    let owning = slot(release, "IfcOwnerHistory", "OwningApplication")?;
    let full_name = slot(release, "IfcApplication", "ApplicationFullName")?;
    let mut names = Vec::new();
    for (_, history) in model.iter() {
        if !release.schema.is_a(&history.type_name, "IFCOWNERHISTORY") {
            continue;
        }
        let Some(Value::Ref(application)) = history.attribute(owning) else {
            return None;
        };
        let application = model.get(*application)?;
        if !release
            .schema
            .is_a(&application.type_name, "IFCAPPLICATION")
        {
            return None;
        }
        names.push(text(application.attribute(full_name)?)?);
    }
    Some(names)
}

/// Every project's name; an unset name states none. `None` when a name is
/// not text.
fn projects(release: Release, model: &Model) -> Option<Vec<String>> {
    let name = slot(release, "IfcProject", "Name")?;
    let mut names = Vec::new();
    for (_, project) in model.iter() {
        if !release.schema.is_a(&project.type_name, "IFCPROJECT") {
            continue;
        }
        match project.attribute(name) {
            None | Some(Value::Null) => {}
            Some(value) => names.push(text(value)?),
        }
    }
    Some(names)
}

/// A label's text, bare or wrapped in its defined type.
fn text(value: &Value) -> Option<String> {
    match value {
        Value::Text(text) => Some(text.to_string()),
        Value::Typed { value, .. } => text(value),
        _ => None,
    }
}
