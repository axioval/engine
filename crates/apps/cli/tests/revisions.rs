//! Checking a revision again (#409, ADR 0008): a run reusing what earlier
//! runs measured of a model's earlier revisions reports what a full run
//! reports, byte for byte.
//!
//! A model is edited at random, step by step, the way models are: a
//! property, a name or a storey changed, a corner or a depth moved, an
//! object added, deleted or stripped of its shape, a relationship changed,
//! two objects trading their ids, the whole file renumbered and reordered,
//! an earlier revision restored. After each edit every public parity
//! ruleset runs twice, over a session of its own each time: once with the
//! one store of kept measurements carried through all revisions, once with
//! none. The two reports must be the same bytes, now and then with every
//! message's code, arguments and German text.
//!
//! [`a_generated_building_is_checked_again_as_in_full`] does so over a
//! generated building in every gate. The long sweep,
//! [`public_models_are_checked_again_as_in_full`], takes the pinned public
//! models too, `AXIOVAL_REVISION_SEEDS` (default 1) sequences of
//! `AXIOVAL_REVISION_EDITS` (default 6) edits each. `AXIOVAL_REVISION_DUMP`
//! names a directory for the revision being checked and for reports that
//! differ, `AXIOVAL_REVISION_LEAVE_OUT` rules to leave out, by comma.
#![allow(missing_docs)]

mod generated;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use axioval::engine::{
    EvidenceSession, ExecutionPlan, GeometryDemand, KeptMeasurements, KeptStatistics, Parallelism,
    RuleOrder, Runtime, geometry_demand,
};
use axioval::ifc_geometry as geometry;
use axioval::ir::wording::{Locale, Recording};
use serde_json::{Value, json};

use generated::building;

const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../fixtures/parity");

/// `SplitMix64`: the edits of one seed are the same everywhere.
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn below(&mut self, bound: usize) -> usize {
        usize::try_from(self.next() % (bound.max(1) as u64)).unwrap()
    }

    fn pick<'a, T>(&mut self, items: &'a [T]) -> Option<&'a T> {
        (!items.is_empty()).then(|| &items[self.below(items.len())])
    }
}

/// A STEP file as records a test can edit.
#[derive(Clone)]
struct Model {
    header: String,
    /// In file order: the instance number, its class and its arguments.
    records: Vec<(u32, String, Vec<String>)>,
}

/// `text` split at top-level commas.
fn split(text: &str) -> Vec<String> {
    let (mut parts, mut depth, mut quoted) = (vec![String::new()], 0, false);
    for c in text.chars() {
        match c {
            '\'' => quoted = !quoted,
            '(' if !quoted => depth += 1,
            ')' if !quoted => depth -= 1,
            ',' if !quoted && depth == 0 => {
                parts.push(String::new());
                continue;
            }
            _ => {}
        }
        parts.last_mut().unwrap().push(c);
    }
    parts
}

/// `text` with every reference `#n` outside a string replaced.
fn referring(text: &str, replace: &impl Fn(u32) -> u32) -> String {
    let (mut out, mut quoted) = (String::with_capacity(text.len()), false);
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        out.push(c);
        if c == '\'' {
            quoted = !quoted;
        } else if c == '#' && !quoted {
            let mut digits = String::new();
            while let Some(digit) = chars.next_if(char::is_ascii_digit) {
                digits.push(digit);
            }
            write!(out, "{}", replace(digits.parse().unwrap())).unwrap();
        }
    }
    out
}

/// The members of a reference list `(#1,#2)`; `None` for anything else.
fn list(argument: &str) -> Option<Vec<u32>> {
    argument
        .trim()
        .strip_prefix('(')?
        .strip_suffix(')')?
        .split(',')
        .map(|member| member.trim().strip_prefix('#')?.parse().ok())
        .collect()
}

fn listed(members: &[u32]) -> String {
    let members: Vec<String> = members.iter().map(|id| format!("#{id}")).collect();
    format!("({})", members.join(","))
}

/// A STEP real, always with its point.
fn real(value: f64) -> String {
    let text = format!("{value}");
    if text.contains(['.', 'e']) {
        text
    } else {
        format!("{text}.")
    }
}

impl Model {
    fn read(text: &str) -> Self {
        // No model at hand has a comment mark in a string.
        let mut uncommented = String::with_capacity(text.len());
        for (at, part) in text.split("/*").enumerate() {
            let part = match at {
                0 => part,
                _ => part.split_once("*/").expect("a comment ends").1,
            };
            uncommented.push_str(part);
        }
        let text = uncommented.as_str();
        let at = text.find("DATA;").expect("a data section") + "DATA;".len();
        let (header, data) = text.split_at(at);
        let mut records = Vec::new();
        let (mut statement, mut quoted) = (String::new(), false);
        for c in data.chars() {
            if c == '\'' {
                quoted = !quoted;
            }
            if c != ';' || quoted {
                statement.push(c);
                continue;
            }
            let one = std::mem::take(&mut statement);
            let Some((id, record)) = one.trim().split_once('=') else {
                break;
            };
            let record = record.trim();
            let open = record.find('(').unwrap();
            records.push((
                id.trim().trim_start_matches('#').parse().unwrap(),
                record[..open].trim().to_owned(),
                split(&record[open + 1..record.len() - 1]),
            ));
        }
        Self {
            header: header.to_owned(),
            records,
        }
    }

    fn text(&self) -> String {
        let mut text = self.header.clone();
        for (id, class, arguments) in &self.records {
            write!(text, "\n#{id}={class}({});", arguments.join(",")).unwrap();
        }
        text.push_str("\nENDSEC;\nEND-ISO-10303-21;\n");
        text
    }

    /// The positions of the records `which` accepts.
    fn at(&self, which: impl Fn(&str, &[String]) -> bool) -> Vec<usize> {
        (0..self.records.len())
            .filter(|at| which(&self.records[*at].1, &self.records[*at].2))
            .collect()
    }

    /// Products with a placement and a shape, spatial elements but spaces
    /// aside.
    fn products(&self) -> Vec<usize> {
        self.at(|class, arguments| {
            arguments.len() >= 8
                && arguments[0].starts_with('\'')
                && arguments[5].starts_with('#')
                && arguments[6].starts_with('#')
                && !matches!(class, "IFCSITE" | "IFCBUILDING" | "IFCBUILDINGSTOREY")
        })
    }

    fn fresh(&self) -> u32 {
        self.records.iter().map(|(id, _, _)| *id).max().unwrap() + 1
    }

    /// Adds a copy of the product `of` where it stands, in the same
    /// relationships; the copy's number.
    fn copy(&mut self, of: u32) -> u32 {
        let found = self.records.iter().find(|(id, _, _)| *id == of);
        let mut copy = found.expect("a product to copy").clone();
        let added = self.fresh();
        copy.0 = added;
        copy.2[0] = format!("'2{added:021}'");
        for (_, class, arguments) in &mut self.records {
            let related = match class.as_str() {
                "IFCRELCONTAINEDINSPATIALSTRUCTURE" | "IFCRELDEFINESBYPROPERTIES" => 4,
                "IFCRELAGGREGATES" => 5,
                _ => continue,
            };
            if let Some(mut members) = list(&arguments[related])
                && members.contains(&of)
            {
                members.push(added);
                arguments[related] = listed(&members);
            }
        }
        self.records.push(copy);
        added
    }

    /// Removes `gone` and every mention of it: from a list, or with the
    /// relationship naming it alone.
    fn delete(&mut self, gone: u32) {
        let mut doomed = vec![gone];
        while let Some(gone) = doomed.pop() {
            self.records.retain(|(id, _, _)| *id != gone);
            for (id, class, arguments) in &mut self.records {
                for argument in arguments {
                    if *argument == format!("#{gone}") {
                        if class.starts_with("IFCREL") {
                            doomed.push(*id);
                        } else {
                            "$".clone_into(argument);
                        }
                    } else if let Some(mut members) = list(argument)
                        && members.contains(&gone)
                    {
                        members.retain(|member| *member != gone);
                        *argument = listed(&members);
                        if members.is_empty() {
                            doomed.push(*id);
                        }
                    }
                }
            }
        }
    }

    /// Moves `product` along `axis`, by a point and a frame of its own:
    /// whatever shares its old ones stays.
    fn shift(&mut self, product: u32, axis: usize, by: f64) -> Option<()> {
        let reference = |argument: &str| argument.strip_prefix('#')?.parse::<u32>().ok();
        let at = |model: &Self, id: u32| model.records.iter().position(|(held, _, _)| *held == id);
        let moving = at(self, product)?;
        let mut placement = reference(&self.records[moving].2[5])?;
        let mut placed = self.records[at(self, placement)?].clone();
        if placed.1 != "IFCLOCALPLACEMENT" {
            return None;
        }
        // A copy's placement is its original's until it moves by itself.
        let sharing = |(id, _, arguments): &(u32, String, Vec<String>)| {
            *id != product && arguments.get(5) == Some(&format!("#{placement}"))
        };
        if self.records.iter().any(sharing) {
            placement = self.fresh();
            placed.0 = placement;
            self.records[moving].2[5] = format!("#{placement}");
            self.records.push(placed.clone());
        }
        let placed = placed.2;
        let record = |id: u32| self.records.iter().find(|(held, _, _)| *held == id);
        let mut frame = record(reference(&placed[1])?)?.clone();
        let origin = record(reference(&frame.2[0])?)?;
        let mut coordinates = split(origin.2[0].trim_matches(['(', ')']));
        let coordinate = coordinates.get_mut(axis)?;
        *coordinate = real(coordinate.trim().parse::<f64>().ok()? + by);
        let fresh = self.fresh();
        self.records.push((
            fresh,
            "IFCCARTESIANPOINT".into(),
            vec![format!("({})", coordinates.join(","))],
        ));
        frame.0 = fresh + 1;
        frame.2[0] = format!("#{fresh}");
        self.records.push(frame);
        let mut records = self.records.iter_mut();
        records.find(|(id, _, _)| *id == placement)?.2[1] = format!("#{}", fresh + 1);
        Some(())
    }

    /// One edit of the kind `kind` names, where the model has something to
    /// edit; what was done.
    #[allow(clippy::too_many_lines)]
    fn edit(&mut self, kind: &str, random: &mut Random) -> Option<String> {
        let steps = [0.003, 0.12, 0.75, 6.0, -0.003, -0.4, -2.5];
        match kind {
            "property" => {
                let at = *random.pick(&self.at(|class, _| class == "IFCPROPERTYSINGLEVALUE"))?;
                let value = &mut self.records[at].2[2];
                *value = match value.as_str() {
                    text if text.contains(".T.") => text.replace(".T.", ".F."),
                    text if text.contains(".F.") => text.replace(".F.", ".T."),
                    text if text.contains('\'') => text.replace("')", " x')"),
                    "$" => "IFCLABEL('stated')".to_owned(),
                    text => {
                        let open = text.find('(')?;
                        let number: f64 = text[open + 1..text.len() - 1].parse().ok()?;
                        let changed = number + *random.pick(&steps)?;
                        if text.starts_with("IFCINTEGER") || text.starts_with("IFCCOUNT") {
                            format!("{}({})", &text[..open], changed.trunc())
                        } else {
                            format!("{}({})", &text[..open], real(changed))
                        }
                    }
                };
                Some(format!("property #{}", self.records[at].0))
            }
            "name" => {
                let at = *random.pick(&self.products())?;
                self.records[at].2[2] = format!("'Renamed {}'", random.below(9));
                Some(format!("name of #{}", self.records[at].0))
            }
            "storey" => {
                let at = *random.pick(&self.at(|class, _| class == "IFCBUILDINGSTOREY"))?;
                self.records[at].2[2] = format!("'Storey {}'", random.below(9));
                Some(format!("storey #{}", self.records[at].0))
            }
            "move" => {
                let product = self.records[*random.pick(&self.products())?].0;
                let (axis, by) = (random.below(3), *random.pick(&steps)?);
                self.shift(product, axis, by)?;
                Some(format!("#{product} moved {by} along {axis}"))
            }
            "far" => {
                // The whole model to map coordinates, where bodies are
                // measured in a local frame (#372): two such places give
                // the same bodies in two frames.
                let by = *random.pick(&[410_000.0, 410_250.0, -410_000.0])?;
                let roots =
                    self.at(|class, arguments| class == "IFCLOCALPLACEMENT" && arguments[0] == "$");
                let mut fresh = self.fresh();
                for root in roots {
                    let axes: u32 = self.records[root].2[1][1..].parse().ok()?;
                    let record = |id: u32| self.records.iter().find(|(held, _, _)| *held == id);
                    let mut frame = record(axes)?.clone();
                    let origin = record(frame.2[0][1..].parse().ok()?)?;
                    let mut coordinates = split(origin.2[0].trim_matches(['(', ')']));
                    coordinates[0] = real(coordinates[0].trim().parse::<f64>().ok()? + by);
                    self.records.push((
                        fresh,
                        "IFCCARTESIANPOINT".into(),
                        vec![format!("({})", coordinates.join(","))],
                    ));
                    frame.0 = fresh + 1;
                    frame.2[0] = format!("#{fresh}");
                    self.records.push(frame);
                    self.records[root].2[1] = format!("#{}", fresh + 1);
                    fresh += 2;
                }
                Some(format!("everything moved {by}"))
            }
            "point" => {
                let at = *random.pick(&self.at(|class, _| class == "IFCCARTESIANPOINT"))?;
                let mut coordinates = split(self.records[at].2[0].trim_matches(['(', ')']));
                let axis = random.below(coordinates.len());
                let by = *random.pick(&steps)?;
                coordinates[axis] = real(coordinates[axis].trim().parse::<f64>().ok()? + by);
                self.records[at].2[0] = format!("({})", coordinates.join(","));
                Some(format!("point #{} by {by}", self.records[at].0))
            }
            "depth" => {
                let at = *random.pick(&self.at(|class, _| class == "IFCEXTRUDEDAREASOLID"))?;
                let depth: f64 = self.records[at].2[3].trim().parse().ok()?;
                let changed = [depth * 1.05, depth * 0.5, depth + 0.01][random.below(3)];
                self.records[at].2[3] = real(changed);
                Some(format!("depth of #{}", self.records[at].0))
            }
            "shape" => {
                let at = *random.pick(&self.products())?;
                "$".clone_into(&mut self.records[at].2[6]);
                Some(format!("#{} loses its shape", self.records[at].0))
            }
            "swap shapes" => {
                let products = self.products();
                let (one, other) = (*random.pick(&products)?, *random.pick(&products)?);
                let shape = self.records[one].2[6].clone();
                self.records[one].2[6] = std::mem::replace(&mut self.records[other].2[6], shape);
                Some(format!(
                    "#{} and #{} trade shapes",
                    self.records[one].0, self.records[other].0
                ))
            }
            "add" => {
                let of = self.records[*random.pick(&self.products())?].0;
                let added = self.copy(of);
                // A copy where its original stands, then somewhere else.
                Some(format!("#{added} added, a copy of #{of}"))
            }
            "delete" => {
                let at = *random.pick(&self.products())?;
                let gone = self.records[at].0;
                self.delete(gone);
                Some(format!("#{gone} deleted"))
            }
            "relationship" => {
                let at = *random.pick(&self.at(|class, arguments| {
                    class.starts_with("IFCREL")
                        && arguments
                            .iter()
                            .any(|argument| list(argument).is_some_and(|list| list.len() > 1))
                }))?;
                let (id, class, arguments) = &mut self.records[at];
                let (related, mut members) = arguments
                    .iter()
                    .enumerate()
                    .find_map(|(at, argument)| Some((at, list(argument)?)))?;
                let member = members.remove(random.below(members.len()));
                arguments[related] = listed(&members);
                let (id, class) = (*id, class.clone());
                // To another relationship of the class, where there is one.
                let others: Vec<usize> = self
                    .at(|other, _| other == class)
                    .into_iter()
                    .filter(|other| *other != at)
                    .collect();
                if let Some(to) = random.pick(&others)
                    && let Some(mut members) = list(&self.records[*to].2[related])
                {
                    members.push(member);
                    self.records[*to].2[related] = listed(&members);
                }
                Some(format!("#{member} leaves {class} #{id}"))
            }
            "trade ids" => {
                let products = self.products();
                let one = *random.pick(&products)?;
                let alike: Vec<usize> = products
                    .into_iter()
                    .filter(|at| self.records[*at].1 == self.records[one].1 && *at != one)
                    .collect();
                let other = *random.pick(&alike)?;
                let (a, b) = (self.records[one].0, self.records[other].0);
                self.renumber(&|id| match id {
                    id if id == a => b,
                    id if id == b => a,
                    id => id,
                });
                Some(format!("#{a} and #{b} trade ids"))
            }
            "renumber" => {
                let ids: Vec<u32> = self.records.iter().map(|(id, _, _)| *id).collect();
                let mut order: Vec<u32> = (0..u32::try_from(ids.len()).unwrap()).collect();
                for at in (1..order.len()).rev() {
                    order.swap(at, random.below(at + 1));
                }
                let first = 1 + u32::try_from(random.below(5)).unwrap();
                let to: BTreeMap<u32, u32> = ids
                    .into_iter()
                    .zip(order.into_iter().map(|at| at + first))
                    .collect();
                self.renumber(&|id| to.get(&id).copied().unwrap_or(id));
                Some("renumbered".into())
            }
            "renumber in order" => {
                // As a tool that writes its objects in one order but numbers
                // them over, with gaps where it writes more or less.
                let mut ids: Vec<u32> = self.records.iter().map(|(id, _, _)| *id).collect();
                ids.sort_unstable();
                let mut next = [1, 900, 4_000][random.below(3)];
                let mut to = BTreeMap::new();
                for id in ids {
                    to.insert(id, next);
                    next += 1 + u32::try_from(random.below(12) / 10 * random.below(40)).unwrap();
                }
                self.renumber(&|id| to.get(&id).copied().unwrap_or(id));
                Some("renumbered in order".into())
            }
            "trade names" | "double name" | "lose name" => {
                let products = self.products();
                let (one, other) = (*random.pick(&products)?, *random.pick(&products)?);
                let [name, theirs] = [one, other].map(|at| self.records[at].2[0].clone());
                let (a, b) = (self.records[one].0, self.records[other].0);
                match kind {
                    "trade names" => {
                        self.records[one].2[0] = theirs;
                        self.records[other].2[0] = name;
                        Some(format!("#{a} and #{b} trade GlobalIds"))
                    }
                    "double name" => {
                        self.records[other].2[0] = name;
                        Some(format!("#{b} takes the GlobalId of #{a} too"))
                    }
                    _ => {
                        "'none'".clone_into(&mut self.records[one].2[0]);
                        Some(format!("#{a} loses its GlobalId"))
                    }
                }
            }
            "reorder" => {
                for at in (1..self.records.len()).rev() {
                    self.records.swap(at, random.below(at + 1));
                }
                Some("reordered".into())
            }
            other => panic!("no edit `{other}`"),
        }
    }

    fn renumber(&mut self, to: &impl Fn(u32) -> u32) {
        for (id, _, arguments) in &mut self.records {
            *id = to(*id);
            for argument in arguments {
                *argument = referring(argument, to);
            }
        }
    }
}

/// Every kind of edit, those that move bodies more often.
const EDITS: &[&str] = &[
    "property",
    "name",
    "storey",
    "move",
    "move",
    "move",
    "point",
    "point",
    "depth",
    "depth",
    "far",
    "shape",
    "swap shapes",
    "add",
    "delete",
    "relationship",
    "trade ids",
    "renumber",
    "renumber in order",
    "renumber in order",
    "trade names",
    "double name",
    "lose name",
    "reorder",
];

/// Each of `cases`' rulesets compiled, but the rules `left_out` names. The
/// cases share their packages' ids, so they are checks of their own.
fn plans(cases: &[String], left_out: &[&str]) -> Vec<(String, ExecutionPlan)> {
    let read = |path: PathBuf| -> serde_json::Value {
        serde_json::from_slice(&std::fs::read(&path).unwrap())
            .unwrap_or_else(|error| panic!("{}: {error}", path.display()))
    };
    let registry = axioval::default_registry().unwrap();
    cases
        .iter()
        .map(|name| {
            let case = Path::new(FIXTURES).join("cases").join(name);
            let definitions = serde_json::from_value(read(case.join("definitions.json"))).unwrap();
            let mut ruleset = read(case.join("ruleset.json"));
            ruleset["root"]["rules"]
                .as_array_mut()
                .expect("the case's rules")
                .retain(|rule| !left_out.contains(&rule["id"].as_str().unwrap_or("")));
            let ruleset = serde_json::from_value(ruleset).unwrap();
            let plan = axioval::engine::compile(&registry, &[definitions], &ruleset).unwrap();
            (name.clone(), plan)
        })
        .collect()
}

/// Rules on what no parity case asks (#687): how narrow the way through a
/// room is, whether a cart gets from the first room into the others, how far
/// the farthest place of a room lies from its furniture. `limit` is part of
/// what is asked, as the width of whoever uses the way is.
fn ways(limit: f64) -> (String, ExecutionPlan) {
    let text = |value: &str| json!({"default": value, "translations": {}});
    let space = json!({"id": "axioval:ways.space", "name": text("IfcSpace"), "citations": [],
        "externalNames": [{"typeSystem": axioval::ifc::IFC4_TYPE_SYSTEM, "name": "IfcSpace"}]});
    let measured = |name: String| json!({"kind": "property", "propertySet": "axioval:measured", "property": name});
    let member =
        |name: &str| json!({"kind": "property", "propertySet": "axioval:member", "property": name});
    let metres = |value: f64| json!({"kind": "literal", "value": {"type": "quantity", "value": value, "unit": "m"}});
    let at_least = |left: Value, right: Value| json!({"kind": "compare", "operator": "greaterThanOrEquals", "left": left, "right": right});
    let over = |name: String, value: Value| {
        json!({"kind": "aggregate", "function": "all",
               "over": {"kind": "measured", "name": name}, "value": value})
    };
    let standing = "IfcFurniture,IfcWall";
    let rules = [
        (
            "narrowest",
            at_least(
                measured(format!(
                    "narrowest_width;band_to=2;on=floor;user_width={limit};obstacles={standing}"
                )),
                metres(0.9),
            ),
        ),
        (
            "narrow-places",
            over(
                format!("narrow_places;below={limit};band_to=2;on=floor;obstacles={standing}"),
                at_least(member("width"), metres(0.6)),
            ),
        ),
        (
            "driven",
            over(
                format!(
                    "drivable_targets;to=IfcSpace;over=IfcSlab;obstacles={standing};length=1.2;\
                 width={limit};wheelbase=0.8;front_overhang=0.2;turning_radius=1.5;height=1.5"
                ),
                member("reached"),
            ),
        ),
        (
            "farthest",
            at_least(
                metres(3.0),
                measured("farthest_distance;from=IfcFurniture;blockers=IfcWall".to_owned()),
            ),
        ),
    ];
    let rules: Vec<Value> = rules
        .into_iter()
        .map(|(id, requirement)| {
            json!({"id": id, "definitionId": "axioval:ways.expression", "name": text(id),
                   "severity": "error", "citations": [], "tags": [],
                   "applicability": {"kind": "entityType", "objectType": "axioval:ways.space",
                                     "includeSubtypes": true},
                   "parameters": {"requirement": {"type": "expression", "value": requirement}}})
        })
        .collect();
    let package = |id: &str| json!({"id": id, "name": text(id), "version": "1.0.0", "authors": []});
    let definitions = json!({
        "schemaVersion": "0.3.0", "package": package("axioval:ways.definitions"),
        "objectTypes": {"axioval:ways.space": space},
        "definitions": {"axioval:ways.expression": {
            "id": "axioval:ways.expression", "name": text("expression"), "citations": [], "tags": [],
            "capability": "axioval:capability.expression",
            "parameters": {"requirement": {"id": "requirement", "name": text("requirement"),
                                           "kind": "expression", "required": true}}}}
    });
    let ruleset = json!({
        "schemaVersion": "0.3.0", "package": package("axioval:ways"),
        "definitionPackages": ["axioval:ways.definitions"],
        "root": {"id": "ways", "name": text("ways"), "rules": rules}
    });
    let registry = axioval::default_registry().unwrap();
    let definitions = serde_json::from_value(definitions).unwrap();
    let ruleset = serde_json::from_value(ruleset).unwrap();
    let plan = axioval::engine::compile(&registry, &[definitions], &ruleset).unwrap();
    ("ways".to_owned(), plan)
}

/// Every parity case, by name.
fn cases() -> Vec<String> {
    let mut cases: Vec<String> = std::fs::read_dir(Path::new(FIXTURES).join("cases"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    cases.sort();
    cases
}

/// A session over `model` with every body meshed; `None` where the edit
/// left a file the adapter refuses.
fn session(model: &str) -> Option<EvidenceSession> {
    meshed(model, geometry::Options::meshes(false)).map(|(session, _)| session)
}

fn meshed(
    model: &str,
    options: geometry::Options,
) -> Option<(EvidenceSession, geometry::GeometryReport)> {
    meshed_as("model.ifc", model, options)
}

/// The same of a file called `document`.
fn meshed_as(
    document: &str,
    model: &str,
    options: geometry::Options,
) -> Option<(EvidenceSession, geometry::GeometryReport)> {
    let bytes = model.as_bytes().to_vec();
    let session = axioval::ifc::import_ifc_session(document, &bytes).ok()?;
    let source = session.snapshots().next()?.source().clone();
    let bytes = geometry::ModelBytes::from([(source, bytes)]);
    geometry::attach(session, &bytes, options).ok()
}

/// The report of `plan` over `model` with only the bodies meshed that its
/// rules can ask about (#410), as `axioval check` does; `None` where that
/// is every body, or a rule asked for one left out, and everything is
/// meshed instead.
fn frugal(
    runtime: &Runtime,
    (document, model): (&str, &str),
    plan: &ExecutionPlan,
) -> Option<(Vec<u8>, Duration)> {
    let bare = axioval::ifc::import_ifc_session(document, model.as_bytes()).ok()?;
    let registry = axioval::default_registry().unwrap();
    let GeometryDemand::Objects { objects, .. } = geometry_demand(plan, &registry, &bare) else {
        return None;
    };
    let options = known(runtime, geometry::Options::meshes(false)).with_only(objects);
    let (session, meshing) = meshed_as(document, model, options)?;
    let report = report(runtime, &session, plan.clone());
    (!meshing.reached_left_out()).then_some(report)
}

/// `options` for a model whose file may bear another name than the one
/// `runtime` keeps measurements of (#710).
fn known(runtime: &Runtime, options: geometry::Options) -> geometry::Options {
    match runtime.kept_measurements() {
        Some(kept) => options.with_kept_measurements(kept.clone()),
        None => options,
    }
}

fn runtime(threads: usize) -> Runtime {
    Runtime::new(axioval::default_registry().unwrap())
        .with_parallelism(Parallelism::new(NonZeroUsize::new(threads).unwrap()))
        .with_rules_at_once(true)
        .with_rule_summaries()
}

/// The report's bytes, and how long the run took.
fn report(
    runtime: &Runtime,
    session: &EvidenceSession,
    plan: ExecutionPlan,
) -> (Vec<u8>, Duration) {
    let started = Instant::now();
    let report = runtime.run_session(session, plan).unwrap();
    let took = started.elapsed();
    (serde_json::to_vec(&report).unwrap(), took)
}

/// The report of `plan` over `model`, each message with its code, arguments
/// and German text, as a host words it: noted from before the model is
/// read, and nothing noted by any run before it.
fn worded(
    runtime: &Runtime,
    (document, model): (&str, &str),
    plan: ExecutionPlan,
) -> (Vec<u8>, Duration) {
    let recording = Recording::start();
    let options = known(runtime, geometry::Options::meshes(false));
    let (session, _) = meshed_as(document, model, options).unwrap();
    let started = Instant::now();
    let mut report = runtime.run_session(&session, plan).unwrap();
    let took = started.elapsed();
    let _ = report.word(&recording, &axioval::messages().unwrap(), Some(Locale::De));
    (serde_json::to_vec(&report).unwrap(), took)
}

/// Held by each test for as long as it runs: what messages say is noted for
/// the whole process, so a test beside this one would supply the notes a
/// reused answer has to bring.
fn alone() -> MutexGuard<'static, ()> {
    static RUNNING: Mutex<()> = Mutex::new(());
    RUNNING.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The first place two reports differ, with some of what surrounds it.
fn difference(full: &[u8], again: &[u8]) -> String {
    let at = full
        .iter()
        .zip(again)
        .position(|(a, b)| a != b)
        .unwrap_or(full.len().min(again.len()));
    let around = |bytes: &[u8]| {
        let end = bytes.len().min(at + 160);
        String::from_utf8_lossy(&bytes[at.saturating_sub(240).min(end)..end]).into_owned()
    };
    format!("in full: …{}…\nagain:   …{}…", around(full), around(again))
}

fn totals(statistics: &[KeptStatistics]) -> (u64, u64, u64) {
    statistics
        .iter()
        .fold((0, 0, 0), |(reused, taken, not), one| {
            (reused + one.reused, taken + one.measured, not + one.unkept)
        })
}

/// Edits `model` `edits` times from `seed`, checking every revision in full
/// and again. Every difference, by revision; and how many measurements the
/// revisions reused.
#[allow(clippy::too_many_lines)] // One revision after the other, step by step.
fn sweep(
    name: &str,
    model: &str,
    plans: &[(String, ExecutionPlan)],
    seed: u64,
    edits: usize,
) -> (Vec<String>, u64) {
    // Another sequence of edits for every model.
    let mut random = Random(name.bytes().fold(seed, |held, byte| {
        held.wrapping_mul(0x0100_0000_01B3) ^ u64::from(byte)
    }));
    // Half the revisions begin as another process would, from the file the
    // others wrote (#689).
    let shelf = std::env::temp_dir().join(format!("axioval-{}-{name}-{seed}", std::process::id()));
    let _ = std::fs::remove_file(&shelf);
    let open = || KeptMeasurements::in_file(&shelf, 1 << 32).unwrap();
    let mut kept = open();
    let bodies = geometry::KeptBodies::new();
    let mut model = Model::read(model);
    let mut earlier = vec![model.clone()];
    let mut document = "model.ifc";
    let (mut differences, mut all_reused) = (Vec::new(), 0);
    for revision in 0..=edits {
        let mut done = vec!["as given".to_owned()];
        if revision > 0 && random.below(8) == 0 {
            model = random.pick(&earlier).unwrap().clone();
            done = vec!["restored".to_owned()];
        } else if revision > 0 {
            // One edit most of the time, several at once now and then.
            done.clear();
            for _ in 0..=random.below(8) / 6 {
                let kind = *random.pick(EDITS).unwrap();
                let mut edited = model.clone();
                if let Some(what) = edited.edit(kind, &mut random) {
                    model = edited;
                    done.push(what);
                }
            }
        }
        let text = model.text();
        // Now and then the file gets another name (#710): one holds the
        // other, and a third shares nothing with them.
        if revision > 0 && random.below(4) == 0 {
            document = random
                .pick(&["model.ifc", "model.ifc.ifc", "a 2nd drop"])
                .unwrap();
            done.push(format!("called {document}"));
        }
        // The bodies an earlier revision had are kept as well (#688).
        let mut options = geometry::Options::meshes(true);
        let fresh = meshed_as(document, &text, options.clone());
        options = options
            .with_kept_bodies(bodies.clone())
            .with_kept_measurements(kept.clone());
        let (Some((first, prepared)), Some((second, kept_bodies))) =
            (fresh, meshed_as(document, &text, options))
        else {
            // Refused as in any run: nothing to compare, so it is undone.
            model = earlier.last().unwrap().clone();
            continue;
        };
        earlier.push(model.clone());
        assert!(
            format!("{prepared:?}") == format!("{kept_bodies:?}"),
            "{name} seed {seed} revision {revision} ({}): other bodies where some are kept",
            done.join("; ")
        );
        let dump = std::env::var_os("AXIOVAL_REVISION_DUMP").map(PathBuf::from);
        if let Some(directory) = &dump {
            // What a run that does not end was checking.
            std::fs::write(directory.join(format!("{name}-{seed}.ifc")), &text).unwrap();
        }
        let threads = 1 + random.below(6);
        let order = [
            RuleOrder::Plan,
            RuleOrder::Reversed,
            RuleOrder::Shuffled(seed),
        ][random.below(3)];
        let numbers: BTreeSet<u32> = model.records.iter().map(|record| record.0).collect();
        let reopened = random.below(2) == 0;
        if reopened {
            kept.save().unwrap();
            drop(kept);
            kept = open();
        }
        let in_full = runtime(6);
        let mut once_more = runtime(threads).with_kept_measurements(kept.clone());
        // What is built within a run is kept, released at once or never
        // kept: a value's reads reach its readers either way.
        match random.below(6) {
            0 => once_more = once_more.without_reuse(),
            1 => once_more = once_more.with_kept_derivations(1),
            _ => {}
        }
        let sparing = random.below(3) == 0;
        // Every third revision is worded in German too, one kept without
        // wordings before it or not.
        let wordings = random.below(3) == 0;
        let (mut took_full, mut took, mut size) = (Duration::ZERO, Duration::ZERO, 0);
        // A rule's own limit changes from time to time as well (#686).
        let limit = [0.9, 0.6, 0.9, 1.1][random.below(4)];
        let ways = ways(limit);
        let mark = kept.mark();
        for (case, plan) in plans.iter().chain([&ways]) {
            let (full, time) = if wordings {
                worded(&in_full, (document, &text), plan.clone())
            } else {
                report(&in_full, &first, plan.clone())
            };
            took_full += time;
            let plan = plan.clone().evaluate_in(order);
            let (again, time) = if wordings {
                worded(&once_more, (document, &text), plan)
            } else {
                sparing
                    .then(|| frugal(&once_more, (document, &text), &plan))
                    .flatten()
                    .unwrap_or_else(|| report(&once_more, &second, plan))
            };
            took += time;
            size += full.len();
            if full == again {
                continue;
            }
            differences.push(format!(
                "{name} seed {seed} revision {revision} ({}), {case}:\n{}",
                done.join("; "),
                difference(&full, &again)
            ));
            if let Some(directory) = &dump {
                let path = directory.join(format!("{name}-{seed}-{revision}-{case}"));
                std::fs::write(path.with_extension("ifc"), &text).unwrap();
                std::fs::write(path.with_extension("full.json"), &full).unwrap();
                std::fs::write(path.with_extension("again.json"), &again).unwrap();
            }
        }
        // What a host reads of it is of this revision, by its ids (#690).
        for answer in kept.answers_since(mark) {
            for object in answer.asked().chain(answer.read()) {
                let id = object.local_id.trim_start_matches('#').parse().unwrap();
                assert!(numbers.contains(&id), "{answer:?} names {object}");
            }
            for number in answer.quantities() {
                assert!(number.lower <= number.upper, "{answer:?}");
            }
        }
        let (reused, taken, unkept) = totals(&kept.take_statistics());
        if revision > 0 {
            all_reused += reused;
        }
        println!(
            "{name} seed {seed} revision {revision} ({}): {} of {} bodies kept, {} bytes, \
             {reused} reused, {taken} \
             measured, {unkept} not kept, in full {took_full:.2?} on 6 threads, again {took:.2?} \
             on {threads}{}",
            done.join("; "),
            bodies.reused(),
            bodies.len(),
            size,
            match (wordings, reopened) {
                (true, true) => ", worded, from the file",
                (true, false) => ", worded",
                (false, true) => ", from the file",
                (false, false) => "",
            },
        );
    }
    drop(kept);
    let _ = std::fs::remove_file(&shelf);
    (differences, all_reused)
}

/// The rules the generated building leaves out, for time: the slowest of
/// each kind of measurement, whose other rules ask the same questions.
const LEFT_OUT: &[&str] = &[
    "ff-rectangle-large",
    "ff-circle-large",
    "lc-ends",
    "lc-entrances",
    "lc-link",
    "lc-passing",
];

/// Those the random edits of the generated building leave out beside them:
/// its walls and rooms thrown together at random can keep a rectangle or
/// circulation search busy for minutes. The public models are swept with
/// every rule not left out by name.
const SEARCHES: &[&str] = &["lc-touch", "ff-rectangle", "cc-slide"];

#[test]
fn a_generated_building_is_checked_again_as_in_full() {
    let _alone = alone();
    let plans = plans(&cases(), &[LEFT_OUT, SEARCHES].concat());
    // Objects added, deleted, moved, renamed, stripped of their shape and
    // trading ids; messages worded in three revisions, two in a row.
    let (differences, reused) = sweep("generated", &building(1), &plans, 2, 6);
    assert!(differences.is_empty(), "{}", differences.join("\n"));
    assert!(reused > 0, "no revision reused a measurement");
}

/// A host words each check with a recording of its own, while its process
/// keeps the plans it bound: the second check's messages keep their codes
/// and their German text, and so do those of one following a check that
/// asked for no wordings.
#[test]
fn a_later_check_words_its_messages_as_the_first() {
    let _alone = alone();
    let cases = ["counts", "elements", "floors", "openings"].map(str::to_owned);
    let model = building(1);
    for (case, plan) in plans(&cases, &[LEFT_OUT, SEARCHES].concat()) {
        report(&runtime(1), &session(&model).unwrap(), plan.clone());
        let first = worded(&runtime(2), ("model.ifc", &model), plan.clone()).0;
        let second = worded(&runtime(2), ("model.ifc", &model), plan).0;
        assert!(first == second, "{case}: {}", difference(&first, &second));
        let text = String::from_utf8(second).unwrap();
        assert!(!text.contains("\"uncatalogued\""), "{case}");
    }
}

/// A reused refusal brings along what it says: checked again with wordings,
/// a model with objects no service can measure is worded as in full, and
/// nothing covered is measured for it.
#[test]
fn a_reused_refusal_is_worded_as_when_it_was_measured() {
    let _alone = alone();
    let mut model = Model::read(&building(1));
    // A wall, a room and a table without their shape.
    for class in ["IFCWALL", "IFCSPACE", "IFCFURNITURE"] {
        let at = model.at(|other, _| other == class)[0];
        "$".clone_into(&mut model.records[at].2[6]);
    }
    let model = model.text();
    let mut translated = 0;
    for (case, plan) in plans(&cases(), &[LEFT_OUT, SEARCHES].concat()) {
        let kept = KeptMeasurements::new();
        let keeping = || runtime(2).with_kept_measurements(kept.clone());
        worded(&keeping(), ("model.ifc", &model), plan.clone());
        let (reused, ..) = {
            kept.take_statistics();
            let again = worded(&keeping(), ("model.ifc", &model), plan.clone()).0;
            let counts = totals(&kept.take_statistics());
            assert_eq!(counts.1, 0, "{case}: measured again");
            let full = worded(&runtime(2), ("model.ifc", &model), plan).0;
            assert!(full == again, "{case}: {}", difference(&full, &again));
            translated += again
                .windows(b"nicht gemessen".len())
                .filter(|text| text == b"nicht gemessen")
                .count();
            counts
        };
        println!("{case}: {reused} reused");
    }
    assert!(translated > 0, "no refusal of a service was worded");
}

/// The requests a check of `cases` over `model` measures of each question,
/// reusing what `kept` holds, and its reports.
fn measured(
    model: &Model,
    plans: &[(String, ExecutionPlan)],
    kept: &KeptMeasurements,
) -> (BTreeMap<String, u64>, Vec<Vec<u8>>) {
    let session = session(&model.text()).unwrap();
    // On one thread, so no two rules measure one request at once.
    let runtime = runtime(1).with_kept_measurements(kept.clone());
    let reports = plans
        .iter()
        .map(|(_, plan)| report(&runtime, &session, plan.clone()).0)
        .collect();
    let counts = kept
        .take_statistics()
        .into_iter()
        .map(|one| (format!("{}/{}", one.service, one.question), one.measured))
        .collect();
    (counts, reports)
}

/// The wall south of the first three of six rooms.
const WALL: u32 = 209;

/// #409's Done-when for what is measured: moving one wall measures again
/// only what involves it. Of the pairs, exactly those naming it: as many as
/// a check of the model without it takes fewer. Of the floors, those of the
/// rooms it stands at. A change no body shares measures nothing at all.
#[test]
fn moving_one_wall_measures_only_what_involves_it() {
    let _alone = alone();
    let cases = [
        "clashes",
        "coverage",
        "floors",
        "proximity",
        "routes",
        "spaces",
    ]
    .map(str::to_owned);
    let plans = plans(&cases, LEFT_OUT);
    let given = Model::read(&building(2));
    let kept = KeptMeasurements::new();
    let (first, _) = measured(&given, &plans, &kept);

    let mut renamed = given.clone();
    let storey = renamed.at(|class, _| class == "IFCBUILDINGSTOREY")[0];
    renamed.records[storey].2[2] = "'Ground floor'".into();
    let (again, reports) = measured(&renamed, &plans, &kept);
    assert_eq!(again.values().sum::<u64>(), 0, "{again:?}");
    assert_eq!(
        reports,
        measured(&renamed, &plans, &KeptMeasurements::new()).1
    );

    let mut moved = given.clone();
    moved.shift(WALL, 1, -0.05).unwrap();
    let (again, reports) = measured(&moved, &plans, &kept);
    let (in_full, full_reports) = measured(&moved, &plans, &KeptMeasurements::new());
    assert_eq!(reports, full_reports);
    let mut without = moved;
    without.delete(WALL);
    let (others, _) = measured(&without, &plans, &KeptMeasurements::new());
    let of =
        |counts: &BTreeMap<String, u64>, question: &str| counts.get(question).copied().unwrap_or(0);
    for pairs in ["proximity/proximity", "proximity/distance"] {
        assert!(of(&again, pairs) > 0, "{again:?}");
        assert_eq!(
            of(&again, pairs),
            of(&in_full, pairs) - of(&others, pairs),
            "{pairs}: {again:?} of {in_full:?}, without the wall {others:?}"
        );
    }
    for floors in ["free-space/placement", "free-space/circulation"] {
        let (again, in_full) = (of(&again, floors), of(&in_full, floors));
        assert!(
            0 < again && again < in_full,
            "{floors}: {again} of {in_full}"
        );
    }
    // Each view and each side names every wall, and meets this one or not.
    for sides in ["sight/view", "plan-span/side-distance"] {
        let (again, in_full) = (of(&again, sides), of(&in_full, sides));
        assert!(again < in_full, "{sides}: {again} of {in_full}");
    }
    // It bounded three of six rooms and overlaps none.
    let (gaps, all_gaps) = (
        of(&again, "space/boundary-gaps"),
        of(&in_full, "space/boundary-gaps"),
    );
    assert!(0 < gaps && 2 * gaps <= all_gaps, "{gaps} of {all_gaps}");
    for spaces in ["space/overlaps", "space/cap-coverage", "space/duplicates"] {
        assert!(of(&in_full, spaces) > 0, "{in_full:?}");
        assert_eq!(of(&again, spaces), 0, "{spaces}: {again:?}");
    }
    assert!(first.values().sum::<u64>() > 4 * again.values().sum::<u64>());
    println!("first {first:?}\nin full {in_full:?}\nagain {again:?}");
}

/// A way, a drive and a farthest place are answered from what was measured
/// before where nothing near them changed (#687), and noticed where a wall
/// comes into the room.
#[test]
fn a_way_is_measured_again_only_where_something_near_it_changed() {
    let _alone = alone();
    let plans = [ways(0.9)];
    let given = Model::read(&building(3));
    let kept = KeptMeasurements::new();
    let (first, _) = measured(&given, &plans, &kept);
    let ways = "driving/narrow-ways";
    assert!(first[ways] >= 9, "{first:?}");
    // Away from every room.
    let mut away = given.clone();
    away.shift(WALL, 1, -0.05).unwrap();
    let (again, _) = measured(&away, &plans, &kept);
    assert_eq!(again[ways], 0, "{again:?}");
    // By a hand's breadth into the first row's rooms, and through them.
    let mut moved = given.clone();
    moved.shift(WALL, 1, 0.05).unwrap();
    let mut into = given.clone();
    into.shift(WALL, 1, 1.0).unwrap();
    for (what, revised) in [("moved", moved), ("into the rooms", into)] {
        let (again, reports) = measured(&revised, &plans, &kept);
        let (in_full, full) = measured(&revised, &plans, &KeptMeasurements::new());
        assert_eq!(reports, full, "{what}");
        assert!(
            0 < again[ways] && 2 * again[ways] <= in_full[ways],
            "{what}: {again:?} of {in_full:?}"
        );
        println!("{what}: {again:?} of {in_full:?}");
    }
}

/// A body that stood apart from a room and comes into it, moved there or
/// new, is noticed by what was measured of the room without it, and so is
/// one a host could not measure any more.
#[test]
fn a_body_coming_into_a_room_is_noticed() {
    // The wall north of the last of three rows of rooms.
    const NORTH: u32 = 239;
    let _alone = alone();
    let cases = ["spaces", "clashes", "proximity", "spans"].map(str::to_owned);
    let plans = plans(&cases, LEFT_OUT);
    let given = Model::read(&building(3));
    let mut moved = given.clone();
    // Through the middle of the first row's rooms.
    moved.shift(NORTH, 1, -8.0).unwrap();
    let mut added = given.clone();
    let copy = added.copy(NORTH);
    added.shift(copy, 1, -8.0).unwrap();
    let mut shapeless = given.clone();
    let at = |model: &Model| model.at(|class, _| class == "IFCWALL")[0];
    "$".clone_into(&mut shapeless.records[at(&given)].2[6]);
    for (what, revised) in [("moved", moved), ("added", added), ("shapeless", shapeless)] {
        let kept = KeptMeasurements::new();
        let (_, before) = measured(&given, &plans, &kept);
        let (counts, again) = measured(&revised, &plans, &kept);
        let (_, full) = measured(&revised, &plans, &KeptMeasurements::new());
        assert_ne!(full[0], before[0], "{what}: no rule reads it");
        for ((case, _), (full, again)) in plans.iter().zip(full.iter().zip(&again)) {
            assert!(full == again, "{what}, {case}: {}", difference(full, again));
        }
        println!("{what}: {counts:?}");
    }
}

/// The questions whose answers are said to hold however the ids of their
/// objects are ordered, by the source of the service handles.
fn order_free_questions() -> BTreeSet<String> {
    let sources = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../engine/core/src");
    let mut found = BTreeSet::new();
    for file in std::fs::read_dir(sources).unwrap() {
        let path = file.unwrap().path();
        if !path.is_file() {
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap();
        for use_of in text.split("revision::order_free(").skip(1) {
            let mut names = use_of.split('"').skip(1).step_by(2);
            let (service, question) = (names.next().unwrap(), names.next().unwrap());
            found.insert(format!("{service}/{question}"));
        }
    }
    found
}

/// #566's Done-when: a file whose objects are numbered over in the order they
/// had, with one wall moved, one added and one deleted, measures again about
/// what the same file with its old numbers does.
#[test]
fn a_file_numbered_anew_in_order_measures_as_one_with_its_numbers() {
    let _alone = alone();
    let plans = plans(&cases(), LEFT_OUT);
    let given = Model::read(&building(2));
    let mut same = given.clone();
    same.shift(WALL, 1, -0.05).unwrap();
    let copy = same.copy(WALL + 10);
    same.shift(copy, 1, -0.3).unwrap();
    same.delete(WALL + 30);
    let mut anew = same.clone();
    // Ids are texts and ordered as such: `#1011` comes before `#109`. These
    // numbers keep that order too.
    anew.renumber(&|id| 10 * id + id % 7);
    let total = |counts: &BTreeMap<String, u64>| counts.values().sum::<u64>();
    let [again, renumbered] = [&same, &anew].map(|revised| {
        let kept = KeptMeasurements::new();
        measured(&given, &plans, &kept);
        let (counts, reports) = measured(revised, &plans, &kept);
        let (_, full) = measured(revised, &plans, &KeptMeasurements::new());
        for ((case, _), (full, again)) in plans.iter().zip(full.iter().zip(&reports)) {
            assert!(full == again, "{case}: {}", difference(full, again));
        }
        counts
    });
    println!("same numbers {again:?}\nnumbered anew {renumbered:?}");
    assert!(
        total(&renumbered) <= total(&again) + total(&again) / 20,
        "{} against {}",
        total(&renumbered),
        total(&again)
    );
}

/// A file whose numbers were shuffled is checked as in full. Every question
/// said not to depend on the order of ids was carried over to an order it
/// was not measured in, or nothing here would tell whether it does.
#[test]
fn a_shuffled_file_is_checked_again_as_in_full() {
    let _alone = alone();
    let plans = plans(&cases(), LEFT_OUT);
    let kept = KeptMeasurements::new();
    let mut model = Model::read(&building(2));
    let mut random = Random(17);
    measured(&model, &plans, &kept);
    let mut reordered: BTreeMap<String, u64> = BTreeMap::new();
    for _ in 0..3 {
        model.edit("renumber", &mut random).unwrap();
        let session = session(&model.text()).unwrap();
        let again = runtime(1).with_kept_measurements(kept.clone());
        for (case, plan) in &plans {
            let full = report(&runtime(1), &session, plan.clone()).0;
            let again = report(&again, &session, plan.clone()).0;
            assert!(full == again, "{case}: {}", difference(&full, &again));
        }
        for one in kept.take_statistics() {
            let name = format!("{}/{}", one.service, one.question);
            println!("{name}: {one:?}");
            assert!(one.order_free || one.reordered == 0, "{name}");
            *reordered.entry(name).or_default() += one.reordered;
        }
    }
    let free = order_free_questions();
    assert!(!free.is_empty());
    for question in free {
        assert!(
            reordered.get(&question).is_some_and(|count| *count > 0),
            "{question} is said not to depend on the order of ids, and was never carried over to \
             another order: {reordered:?}"
        );
    }
}

/// Every pinned public model, by name.
fn public_models() -> Vec<(String, String)> {
    let directory = std::env::var_os("AXIOVAL_PARITY_MODELS")
        .expect("AXIOVAL_PARITY_MODELS names the fetched public models");
    let mut files: Vec<PathBuf> = std::fs::read_dir(directory)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "ifc"))
        .collect();
    files.sort();
    files
        .into_iter()
        .map(|file| {
            let name = file.file_stem().unwrap().to_string_lossy().into_owned();
            (name, std::fs::read_to_string(&file).unwrap())
        })
        .collect()
}

/// #549: adding or deleting a wall measures again only what involves it,
/// though every room's search names every wall.
#[test]
fn a_wall_added_or_deleted_measures_only_what_involves_it() {
    let _alone = alone();
    let cases = ["clashes", "floors", "proximity", "spaces"].map(str::to_owned);
    let plans = plans(&cases, LEFT_OUT);
    let given = Model::read(&building(2));
    let mut added = given.clone();
    let copy = added.copy(WALL);
    added.shift(copy, 1, -0.3).unwrap();
    let mut deleted = given.clone();
    deleted.delete(WALL);
    let of =
        |counts: &BTreeMap<String, u64>, question: &str| counts.get(question).copied().unwrap_or(0);
    for (what, revised) in [("added", added), ("deleted", deleted)] {
        let kept = KeptMeasurements::new();
        let (first, _) = measured(&given, &plans, &kept);
        let (again, reports) = measured(&revised, &plans, &kept);
        let (in_full, full_reports) = measured(&revised, &plans, &KeptMeasurements::new());
        assert_eq!(reports, full_reports, "{what}");
        println!("{what}: in full {in_full:?}\nagain {again:?}");
        for pairs in ["proximity/proximity", "proximity/distance"] {
            // As many pairs as there are more of, none where there are fewer.
            let more = of(&in_full, pairs).saturating_sub(of(&first, pairs));
            assert_eq!(of(&again, pairs), more, "{what}: {pairs}");
        }
        for floors in ["free-space/placement", "free-space/circulation"] {
            let (again, in_full) = (of(&again, floors), of(&in_full, floors));
            assert!(
                2 * again <= in_full,
                "{what}, {floors}: {again} of {in_full}"
            );
        }
        for sides in ["sight/view", "plan-span/side-distance"] {
            let (again, in_full) = (of(&again, sides), of(&in_full, sides));
            assert!(again < in_full, "{what}, {sides}: {again} of {in_full}");
        }
        let (gaps, all_gaps) = (
            of(&again, "space/boundary-gaps"),
            of(&in_full, "space/boundary-gaps"),
        );
        assert!(gaps < all_gaps, "{what}: {gaps} of {all_gaps}");
        let total = |counts: &BTreeMap<String, u64>| counts.values().sum::<u64>();
        assert!(3 * total(&again) < total(&in_full), "{what}");
    }
}

#[test]
#[ignore = "long; the public models where AXIOVAL_PARITY_MODELS names them"]
fn public_models_are_checked_again_as_in_full() {
    let _alone = alone();
    let setting = |name: &str, default: u64| {
        std::env::var(name).map_or(default, |text| text.parse().expect("a number"))
    };
    let seeds = setting("AXIOVAL_REVISION_SEEDS", 1);
    let first = setting("AXIOVAL_REVISION_FIRST_SEED", 0);
    let edits = usize::try_from(setting("AXIOVAL_REVISION_EDITS", 6)).unwrap();
    let only = std::env::var("AXIOVAL_REVISION_ONLY").unwrap_or_default();
    let left_out = std::env::var("AXIOVAL_REVISION_LEAVE_OUT").unwrap_or_default();
    let left_out: Vec<&str> = left_out.split(',').collect();
    let every_rule = plans(&cases(), &left_out);
    let quick_rules = plans(&cases(), &[LEFT_OUT, SEARCHES].concat());
    let mut models = vec![("generated".to_owned(), building(2))];
    models.extend(public_models());
    let mut differences = Vec::new();
    for (name, model) in models.iter().filter(|(name, _)| name.contains(&only)) {
        let plans = if name == "generated" {
            &quick_rules
        } else {
            &every_rule
        };
        for seed in first..first + seeds {
            differences.extend(sweep(name, model, plans, seed, edits).0);
        }
    }
    assert!(
        differences.is_empty(),
        "{} revision(s) differ:\n{}",
        differences.len(),
        differences.join("\n")
    );
}

/// What is left to do after one edit, by its parts: reading the file,
/// meshing it, and measuring and judging, with the requests measured again
/// by question. A wall moved, one added, one deleted, and one moved in a file
/// written with other numbers, in the order they had and shuffled. Every report is held to that of a check in full. Run
/// alone; `AXIOVAL_REVISION_ONLY`, `_CASES` and `_RUNS` as for
/// `what_moving_one_object_saves`.
#[test]
#[ignore = "a measurement; the public models where AXIOVAL_PARITY_MODELS names them"]
#[allow(clippy::too_many_lines)]
fn what_one_edit_leaves_to_do() {
    let _alone = alone();
    let runs = std::env::var("AXIOVAL_REVISION_RUNS").map_or(3, |runs| runs.parse().unwrap());
    let chosen = std::env::var("AXIOVAL_REVISION_CASES").unwrap_or_default();
    let mut cases = cases();
    cases.retain(|case| chosen.is_empty() || chosen.split(',').any(|chosen| chosen == case));
    let plans = plans(&cases, &[]);
    let mut models = vec![("generated".to_owned(), building(2))];
    models.extend(public_models());
    let only = std::env::var("AXIOVAL_REVISION_ONLY").unwrap_or_default();
    models.retain(|(name, _)| name.contains(&only));
    for (name, model) in models {
        let given = Model::read(&model);
        let classes = ["IFCWALL", "IFCWALLSTANDARDCASE", "IFCBEAM", "IFCSLAB", ""];
        let Some(wall) = classes.iter().find_map(|wanted| {
            let mut products = given.products().into_iter().map(|at| &given.records[at]);
            products
                .find(|(_, class, _)| wanted.is_empty() || class == wanted)
                .map(|(id, _, _)| *id)
        }) else {
            continue;
        };
        let mut moved = given.clone();
        let _ = moved.shift(wall, 0, 0.05);
        let mut added = given.clone();
        let copy = added.copy(wall);
        let _ = added.shift(copy, 0, 1.0);
        let mut deleted = given.clone();
        deleted.delete(wall);
        // The wall moved in a file written with other numbers: in the order
        // they had, as if fifty records came before them and one more after
        // every hundredth, and in any order.
        let mut renumbered = moved.clone();
        renumbered.renumber(&|id| id + 50 + id / 100);
        let mut shuffled = moved.clone();
        let _ = shuffled.edit("renumber", &mut Random(5));
        let before = session(&given.text()).unwrap();
        let run = |session: &EvidenceSession, runtime: &Runtime| {
            let mut took = Duration::ZERO;
            let reports: Vec<Vec<u8>> = plans
                .iter()
                .map(|(_, plan)| {
                    let (report, one) = report(runtime, session, plan.clone());
                    took += one;
                    report
                })
                .collect();
            (reports, took)
        };
        for (what, revised) in [
            ("moved", moved),
            ("added", added),
            ("deleted", deleted),
            ("moved and renumbered", renumbered),
            ("moved and shuffled", shuffled),
        ] {
            let text = revised.text();
            // Reading, meshing and registering, checking again, in full.
            let mut least = [Duration::MAX; 4];
            let mut counts: BTreeMap<String, (u64, u64)> = BTreeMap::new();
            for _ in 0..runs {
                let kept = KeptMeasurements::new();
                run(&before, &runtime(1).with_kept_measurements(kept.clone()));
                kept.take_statistics();
                let started = Instant::now();
                let bytes = text.as_bytes().to_vec();
                let read = axioval::ifc::import_ifc_session("model.ifc", &bytes).unwrap();
                let reading = started.elapsed();
                let source = read.snapshots().next().unwrap().source().clone();
                let bytes = geometry::ModelBytes::from([(source, bytes)]);
                let started = Instant::now();
                let options = geometry::Options::meshes(false).with_timings(true);
                let (session, _) = geometry::attach(read, &bytes, options).ok().unwrap();
                let meshing = started.elapsed();
                let (reports, again) =
                    run(&session, &runtime(1).with_kept_measurements(kept.clone()));
                counts = kept
                    .take_statistics()
                    .into_iter()
                    .map(|one| {
                        (
                            format!("{}/{}", one.service, one.question),
                            (one.measured, one.measured + one.reused),
                        )
                    })
                    .collect();
                let (full_reports, in_full) = run(&session, &runtime(1));
                for ((case, _), (full, again)) in
                    plans.iter().zip(full_reports.iter().zip(&reports))
                {
                    assert!(
                        full == again,
                        "{name} {what} {case}: {}",
                        difference(full, again)
                    );
                }
                for (least, took) in least.iter_mut().zip([reading, meshing, again, in_full]) {
                    *least = took.min(*least);
                }
            }
            let [reading, meshing, again, in_full] = least.map(|took| took.as_secs_f64());
            let (taken, asked) = counts
                .values()
                .fold((0, 0), |(taken, asked), one| (taken + one.0, asked + one.1));
            counts.retain(|_, (measured, _)| *measured > 0);
            println!(
                "{name} #{wall} {what}: reading {reading:.3} s, meshing {meshing:.3} s ({:.0} % \
                 of a check again), checking {again:.3} s, in full {in_full:.3} s; measured \
                 {taken} of {asked}: {counts:?}",
                100.0 * (reading + meshing) / (reading + meshing + again),
            );
        }
    }
}

/// What preparing the bodies of a model again costs after one wall moved
/// (#688, `docs/src/performance.md`): run alone over the files
/// `AXIOVAL_BODY_MODELS` names, by comma, on `AXIOVAL_THREADS` threads or one.
#[test]
#[ignore = "a measurement over the models AXIOVAL_BODY_MODELS names"]
fn what_a_changed_model_prepares() {
    let _alone = alone();
    let threads = std::env::var("AXIOVAL_THREADS").map_or(1, |threads| threads.parse().unwrap());
    let options = geometry::Options::meshes(true)
        .with_exact_boundaries(true)
        .with_parallelism(Parallelism::new(NonZeroUsize::new(threads).unwrap()));
    let named = std::env::var("AXIOVAL_BODY_MODELS").unwrap_or_default();
    for path in named.split(',').filter(|path| !path.is_empty()) {
        let given = Model::read(&std::fs::read_to_string(path).unwrap());
        let mut moved = given.clone();
        let wall = given.at(|class, _| class.starts_with("IFCWALL"));
        let wall = wall
            .iter()
            .map(|at| given.records[*at].0)
            .find(|wall| moved.shift(*wall, 0, 0.05).is_some())
            .expect("a wall to move");
        let (given, moved) = (given.text(), moved.text());
        let bodies = geometry::KeptBodies::new();
        let attached = |text: &str, kept: bool| {
            let mut options = options.clone();
            if kept {
                options = options.with_kept_bodies(bodies.clone());
            }
            let session = axioval::ifc::import_ifc_session("model.ifc", text.as_bytes()).unwrap();
            let source = session.snapshots().next().unwrap().source().clone();
            let bytes = geometry::ModelBytes::from([(source, text.as_bytes().to_vec())]);
            let started = Instant::now();
            let (_, report) = geometry::attach(session, &bytes, options).unwrap();
            (started.elapsed(), format!("{report:?}"))
        };
        let (fresh, _) = attached(&given, false);
        let (first, _) = attached(&given, true);
        let (same, _) = attached(&given, true);
        let (again, kept) = attached(&moved, true);
        let reused = bodies.reused();
        let (full, report) = attached(&moved, false);
        assert!(kept == report, "{path}: other bodies where some are kept");
        println!(
            "{path}, #{wall} moved, {threads} thread(s): without a store {fresh:.2?}, a first \
             attach {first:.2?}, the same model {same:.2?}, the moved wall {again:.2?} ({reused} \
             of {} bodies kept) against {full:.2?}",
            bodies.len(),
        );
    }
}

/// What one moved object saves, and what recording costs a first run, on
/// each public model (`docs/src/performance.md`): run alone, it prints a
/// row a model. One thread, the least of `AXIOVAL_REVISION_RUNS` runs, over
/// the cases `AXIOVAL_REVISION_CASES` names, by comma, or all.
#[test]
#[ignore = "a measurement; the public models where AXIOVAL_PARITY_MODELS names them"]
fn what_moving_one_object_saves() {
    let _alone = alone();
    let runs = std::env::var("AXIOVAL_REVISION_RUNS").map_or(3, |runs| runs.parse().unwrap());
    let chosen = std::env::var("AXIOVAL_REVISION_CASES").unwrap_or_default();
    let mut cases = cases();
    cases.retain(|case| chosen.is_empty() || chosen.split(',').any(|chosen| chosen == case));
    let plans = plans(&cases, &[]);
    let mut models = vec![("generated".to_owned(), building(2))];
    models.extend(public_models());
    let only = std::env::var("AXIOVAL_REVISION_ONLY").unwrap_or_default();
    models.retain(|(name, _)| name.contains(&only));
    for (name, model) in models {
        let given = Model::read(&model);
        let product = [
            "IFCWALL",
            "IFCWALLSTANDARDCASE",
            "IFCBEAM",
            "IFCEARTHWORKSFILL",
            "",
        ]
        .iter()
        .find_map(|wanted| {
            given
                .products()
                .into_iter()
                .map(|at| &given.records[at])
                .find(|(_, class, _)| wanted.is_empty() || class == wanted)
        });
        let Some((product, class, _)) = product.cloned() else {
            continue;
        };
        let mut moved = given.clone();
        if moved.shift(product, 0, 0.05).is_none() {
            continue;
        }
        let sessions = [&given, &moved].map(|model| session(&model.text()).unwrap());
        let run = |session: &EvidenceSession, kept: &dyn Fn() -> Option<KeptMeasurements>| {
            plans
                .iter()
                .map(|(_, plan)| {
                    let runtime = match kept() {
                        Some(kept) => runtime(1).with_kept_measurements(kept),
                        None => runtime(1),
                    };
                    report(&runtime, session, plan.clone()).1
                })
                .sum::<Duration>()
        };
        let mut least = [Duration::MAX; 4];
        let mut counts = (0, 0, 0);
        for _ in 0..runs {
            let kept = KeptMeasurements::new();
            // A first run is timed with a store of its own for each ruleset,
            // or the rulesets would answer one another.
            let took = [
                run(&sessions[1], &|| None),
                {
                    run(&sessions[0], &|| Some(kept.clone()));
                    kept.take_statistics();
                    run(&sessions[1], &|| Some(kept.clone()))
                },
                run(&sessions[0], &|| None),
                run(&sessions[0], &|| Some(KeptMeasurements::new())),
            ];
            counts = totals(&kept.take_statistics());
            for (least, took) in least.iter_mut().zip(took) {
                *least = took.min(*least);
            }
        }
        let [in_full, again, given_in_full, first] = least;
        let (reused, taken, _) = counts;
        // Where the time of checking again goes, by the service asked.
        let kept = KeptMeasurements::new();
        run(&sessions[0], &|| Some(kept.clone()));
        let mut spent: BTreeMap<String, f64> = BTreeMap::new();
        for (_, plan) in &plans {
            let timed = runtime(1)
                .with_rule_timings()
                .with_kept_measurements(kept.clone())
                .run_session(&sessions[1], plan.clone())
                .unwrap();
            for timing in timed.rules().iter().filter_map(|rule| rule.timing.as_ref()) {
                *spent.entry("judging".into()).or_default() +=
                    timing.wall_seconds - timing.host_seconds;
                for service in &timing.services {
                    *spent.entry(service.service.clone()).or_default() += service.seconds;
                }
            }
        }
        let mut spent: Vec<(String, f64)> = spent.into_iter().collect();
        spent.sort_by(|a, b| b.1.total_cmp(&a.1));
        spent.truncate(5);
        println!(
            "{name} ({class}): in full {in_full:.2?}, again {again:.2?} ({:.0} %), measured \
             {taken} of {}; a first run {first:.2?} against {given_in_full:.2?} ({:+.1} %); \
             again went to {spent:.3?}",
            100.0 * again.as_secs_f64() / in_full.as_secs_f64(),
            reused + taken,
            100.0 * (first.as_secs_f64() / given_in_full.as_secs_f64() - 1.0),
        );
    }
}
