//! The regulating areas and lines of a zoning plan (`XPlanGML`) as context
//! zones, with the values its areas state (#321, #603).
//!
//! `openbim-xplanung` reads the document: `XPlanGML` 5.0 to 6.1, an extract
//! or the answer of a feature service, arcs included. What is said here is
//! only which of its features are zones, under which neutral key each of
//! their values is read, and what is not read:
//!
//! | feature                              | kind             | shape |
//! |--------------------------------------|------------------|-------|
//! | `BP_BaugebietsTeilFlaeche`           | `use-area`       | area  |
//! | `BP_UeberbaubareGrundstuecksFlaeche` | `buildable-area` | area  |
//! | `BP_BauGrenze`                       | `building-limit` | line  |
//! | `BP_BauLinie`                        | `building-line`  | line  |
//!
//! Every other feature is no zone, and so is one of these that is only a
//! note, lies on another level than the ground, or holds for some storeys or
//! heights alone: a footprint judged by it would be judged by what does not
//! bind it. They are counted by class ([`ContextZones::passed_over`]), never
//! dropped in silence.
//!
//! A value is read under its key only where it holds outright: one stated
//! twice differently, one holding under some of the permitted roofs, one that
//! starts or ends with an event, a height above anything but the terrain and
//! one the reader cannot make out are unread, each saying why. What a plan's
//! texts add, and what a later plan changes, is in neither.

use std::collections::{BTreeMap, BTreeSet};

use axioval_engine::{ContextZone, ContextZones, PlanPolygon, ZoneReference, ZoneShape, ZoneValue};
use axioval_ir::wording::Listed as _;
use openbim_xplanung::{
    Bound, Document, Feature, Flat, Height, Limit, Quantity, Segment, Shape, Stipulations,
};

/// How far the chords an arc is read as may leave it, in metres: added to the
/// accuracy the caller states for the boundaries.
const ARC_DEVIATION: f64 = 0.001;

/// The features read: their class, the kind of zone and whether it is an area
/// stating values (else a line).
const FEATURES: &[(&str, &str, bool)] = &[
    ("BP_BaugebietsTeilFlaeche", "use-area", true),
    ("BP_UeberbaubareGrundstuecksFlaeche", "buildable-area", true),
    ("BP_BauGrenze", "building-limit", false),
    ("BP_BauLinie", "building-line", false),
];

/// The namespace every version of `XPlanGML` begins its own with.
const NAMESPACE: &[u8] = b"http://www.xplanung.de/xplangml";

/// Whether `bytes` are a GML document of a zoning plan rather than of another
/// exchange: its namespace is named in it.
#[must_use]
pub fn is_zoning_plan(bytes: &[u8]) -> bool {
    bytes
        .windows(NAMESPACE.len())
        .any(|window| window == NAMESPACE)
}

/// Reads the regulating areas and lines of the `XPlanGML` document `bytes`,
/// the file `name`, whose boundaries are stated within `accuracy_metres`, with
/// the values its areas state.
///
/// # Errors
///
/// Why the document is refused, naming the feature: it is no `XPlanGML` of a
/// version read; a zone without its `gml:id` or a geometry that can be read;
/// no reference system, several, or one whose axis order is not known; two
/// zones of one id; no zone at all; and an accuracy not finite and
/// non-negative.
pub fn read_zoning_plan(
    bytes: &[u8],
    name: &str,
    accuracy_metres: f64,
) -> Result<ContextZones, String> {
    let document = Document::read(bytes)
        .map_err(|error| message!("the zoning plan is not read: {error}", error))?;
    let mut zones = Vec::new();
    let mut references = Vec::new();
    let mut passed_over: BTreeMap<String, usize> = BTreeMap::new();
    for (index, feature) in document.features.iter().enumerate() {
        let class = feature.class();
        let Some((_, kind, area)) = FEATURES.iter().find(|(read, ..)| *read == class) else {
            *passed_over.entry(class.to_owned()).or_default() += 1;
            continue;
        };
        let stated = document.stipulations(feature);
        if let Some(why) = no_zone(&stated) {
            *passed_over.entry(format!("{class} ({why})")).or_default() += 1;
            continue;
        }
        let number = index + 1;
        let refuse =
            |why: String| message!("feature {number} (`{class}`): {why}", number, class, why);
        let id = feature
            .id()
            .map(str::trim)
            .filter(|id| !id.is_empty())
            .ok_or_else(|| refuse("it states no `gml:id`".into()))?;
        let shapes = shapes(&document, feature, *area)
            .map_err(|why| refuse(message!("`{id}`: {why}", id, why)))?;
        references.push(shapes.reference);
        let values = if *area {
            values(&stated)
        } else {
            BTreeMap::new()
        };
        let several = shapes.parts.len() > 1;
        for (part, shape) in shapes.parts.into_iter().enumerate() {
            // A line in several parts is as many zones, told by their number.
            let id = if several {
                format!("{id}/{part}", part = part + 1)
            } else {
                id.to_owned()
            };
            zones.push(
                ContextZone::try_new(id, *kind, shape, accuracy_metres + shapes.off, number)
                    .map_err(refuse)?
                    .with_values(values.clone()),
            );
        }
    }
    if zones.is_empty() {
        let read: Vec<String> = FEATURES
            .iter()
            .map(|(class, ..)| format!("`{class}`"))
            .collect();
        return Err(message!(
            "it states no feature that is a zone here ({read_names})",
            read_names = read.listed(", ")
        ));
    }
    let reference = ZoneReference::of_names(references, document.srs().as_deref())?;
    Ok(
        ContextZones::new(name, ContextZones::digest(bytes), reference, zones)?
            .read_as("xplan-gml")
            .with_passed_over(passed_over),
    )
}

/// Why a feature of a class read is no zone a building is judged by; `None`
/// where it is one. A plan that does not say whether it binds is taken to.
fn no_zone(stated: &Stipulations) -> Option<&'static str> {
    if stated.binding == Some(false) {
        Some("not binding")
    } else if stated.level.is_some_and(|level| level != 0) {
        Some("not on the ground")
    } else if stated.storeys.is_some() || !stated.height_ranges.is_empty() {
        Some("for some storeys or heights only")
    } else {
        None
    }
}

/// A feature's geometry as zones hold it.
struct Shapes {
    parts: Vec<ZoneShape>,
    reference: Option<String>,
    /// How far its chords may lie off its arcs.
    off: f64,
}

fn shapes(document: &Document, feature: &Feature, area: bool) -> Result<Shapes, String> {
    let geometry = document
        .geometry(feature)?
        .ok_or("it states no `position`")?;
    let bent = |curve: &openbim_xplanung::Curve| {
        curve
            .segments
            .iter()
            .any(|segment| !matches!(segment, Segment::Line(_)))
    };
    let arcs = match &geometry.shape {
        Shape::Areas(areas) => areas
            .iter()
            .any(|area| bent(&area.exterior) || area.interior.iter().any(bent)),
        Shape::Curves(curves) => curves.iter().any(bent),
        Shape::Points(_) => false,
    };
    let shapes = match (geometry.flat(ARC_DEVIATION)?, area) {
        (Flat::MultiPolygon(areas), true) => {
            let mut polygons = Vec::with_capacity(areas.len());
            for rings in areas {
                let mut rings = rings.into_iter().map(open);
                let outer = rings.next().unwrap_or_default();
                polygons.push(
                    PlanPolygon::try_new(outer, rings.collect())
                        .map_err(|error| error.to_string())?,
                );
            }
            vec![ZoneShape::Area(polygons)]
        }
        (Flat::MultiLineString(lines), false) => lines
            .into_iter()
            .map(|line| ZoneShape::Line(apart(line)))
            .collect(),
        (_, true) => return Err("its `position` is not an area".into()),
        (_, false) => return Err("its `position` is not a line".into()),
    };
    if shapes.is_empty() {
        return Err("its `position` is empty".into());
    }
    Ok(Shapes {
        parts: shapes,
        reference: geometry.srs,
        off: if arcs { ARC_DEVIATION } else { 0.0 },
    })
}

/// The points of a line, none beside itself.
fn apart(mut line: Vec<[f64; 2]>) -> Vec<[f64; 2]> {
    line.dedup();
    line
}

/// A closed ring without its last point, which repeats the first.
fn open(ring: Vec<[f64; 2]>) -> Vec<[f64; 2]> {
    let mut ring = apart(ring);
    if ring.len() > 1 && ring.first() == ring.last() {
        ring.pop();
    }
    ring
}

/// One statement of a value: the value, whether an angle in degrees, and
/// what in the file states it.
type Statement = (f64, bool, String);

/// The key a limit is read under, if any.
fn limit_key(limit: &Limit) -> Option<String> {
    let of = match limit.quantity {
        Quantity::CoverageRatio => "coverage_ratio",
        Quantity::FloorAreaRatio => "floor_area_ratio",
        Quantity::FullStoreys => "storeys",
        Quantity::RoofPitch => "roof_pitch",
        _ => return None,
    };
    key(of, limit.bound)
}

/// The key of a bound of `of`; `None` for one that takes an exception, which
/// does not hold outright.
fn key(of: &str, bound: Bound) -> Option<String> {
    let suffix = match bound {
        Bound::Minimum => "_min",
        Bound::Maximum => "_max",
        Bound::Exact => "",
        _ => return None,
    };
    Some(format!("{of}{suffix}"))
}

/// The points of a building heights are read of, by their code's meaning.
const POINTS: [&str; 3] = ["eaves", "ridge", "top"];

/// What a feature states of the keys read.
#[derive(Default)]
struct Read {
    found: BTreeMap<String, Vec<Statement>>,
    unread: BTreeMap<String, String>,
}

impl Read {
    fn limits(&mut self, limits: &[Limit]) {
        for limit in limits {
            if let Some(key) = limit_key(limit) {
                self.found.entry(key).or_default().push((
                    limit.value,
                    limit.quantity == Quantity::RoofPitch,
                    limit.property.clone(),
                ));
            }
        }
    }

    fn heights(&mut self, heights: &[Height]) {
        for height in heights {
            let Some(code) = &height.point else { continue };
            let Some(point) = code.meaning.filter(|point| POINTS.contains(point)) else {
                continue;
            };
            let Some(key) = key(&format!("{point}_height"), height.bound) else {
                continue;
            };
            let datum = height.datum.as_ref();
            if datum.and_then(|datum| datum.meaning) == Some("ground") {
                let element = match height.bound {
                    Bound::Minimum => "hMin",
                    Bound::Maximum => "hMax",
                    _ => "hZwingend",
                };
                self.found.entry(key).or_default().push((
                    height.metres,
                    false,
                    format!("hoehenangabe[{}].{element}", code.code),
                ));
            } else {
                let why = match (datum, &height.datum_text) {
                    (Some(datum), _) => message!(
                        "it is stated above the reference `{reference}`, not above the terrain",
                        reference = datum.code
                    ),
                    (None, Some(text)) => message!(
                        "it is stated above the reference `{reference}`, not above the terrain",
                        reference = text
                    ),
                    (None, None) => "it is stated above no reference".to_owned(),
                };
                self.unread.entry(key).or_insert(why);
            }
        }
    }
}

/// The values an area states, by their neutral keys.
fn values(stated: &Stipulations) -> BTreeMap<String, ZoneValue> {
    let mut read = Read::default();
    read.limits(&stated.limits);
    read.heights(&stated.heights);
    // Several roofs are alternatives: what only some of them limit does not
    // hold for a building under another.
    let roofs: Vec<Read> = stated
        .roofs
        .iter()
        .map(|roof| {
            let mut read = Read::default();
            read.limits(&roof.pitch);
            read.heights(&roof.heights);
            read
        })
        .collect();
    let under_roofs: BTreeSet<String> = roofs
        .iter()
        .flat_map(|roof| roof.found.keys().chain(roof.unread.keys()).cloned())
        .collect();
    for key in under_roofs {
        if roofs
            .iter()
            .any(|roof| !roof.found.contains_key(&key) && !roof.unread.contains_key(&key))
        {
            read.unread
                .entry(key)
                .or_insert_with(|| "it is stated for some of the permitted roofs only".to_owned());
            continue;
        }
        for roof in &roofs {
            if let Some(found) = roof.found.get(&key) {
                read.found
                    .entry(key.clone())
                    .or_default()
                    .extend(found.iter().cloned());
            }
            if let Some(why) = roof.unread.get(&key) {
                read.unread
                    .entry(key.clone())
                    .or_insert_with(|| why.clone());
            }
        }
    }
    for issue in &stated.issues {
        for key in keys_of(&issue.property) {
            read.unread.insert(
                key,
                message!(
                    "`{property}` is not read: {detail}",
                    property = issue.property,
                    detail = issue.detail
                ),
            );
        }
    }
    let mut values: BTreeMap<String, ZoneValue> = read
        .found
        .into_iter()
        .map(|(key, statements)| {
            let value = settled(&key, &statements);
            (key, value)
        })
        .collect();
    for (key, why) in read.unread {
        values.insert(key, ZoneValue::Unread { why });
    }
    if stated.conditional {
        for value in values.values_mut() {
            *value = ZoneValue::Unread {
                why: "it holds only from or until an event the plan names".to_owned(),
            };
        }
    }
    values
}

/// What statements of one key come to: the value they agree on.
fn settled(key: &str, statements: &[Statement]) -> ZoneValue {
    let (value, degrees, statement) = statements[0].clone();
    #[allow(clippy::float_cmp)] // Equal as stated.
    if statements.iter().any(|(other, ..)| *other != value) {
        return ZoneValue::Unread {
            why: message!(
                "`{key}` is stated differently by {statement}",
                key,
                statement = statements
                    .iter()
                    .map(|(value, _, statement)| message!(
                        "`{statement}` {value}",
                        statement,
                        value
                    ))
                    .collect::<Vec<_>>()
                    .listed(" and ")
            ),
        };
    }
    ZoneValue::Stated {
        value,
        degrees,
        statement,
    }
}

/// The keys a property that cannot be read might have stated.
fn keys_of(property: &str) -> Vec<String> {
    let bounds = |of: &str| ["", "_min", "_max"].map(|bound| format!("{of}{bound}"));
    let name = property.rsplit('/').next().unwrap_or(property);
    if name.starts_with("GRZ") {
        bounds("coverage_ratio").to_vec()
    } else if name.starts_with("GFZ") {
        bounds("floor_area_ratio").to_vec()
    } else if matches!(name, "Z" | "Zmin" | "Zmax" | "Zzwingend") {
        bounds("storeys").to_vec()
    } else if name.starts_with("DN") {
        bounds("roof_pitch").to_vec()
    } else if property.contains("dachgestaltung") || property.contains("dachform") {
        bounds("roof_pitch")
            .into_iter()
            .chain(all_heights())
            .collect()
    } else if name.starts_with('h') || name.starts_with("bezugspunkt") {
        all_heights()
    } else {
        Vec::new()
    }
}

fn all_heights() -> Vec<String> {
    POINTS
        .iter()
        .flat_map(|point| ["", "_min", "_max"].map(|bound| format!("{point}_height{bound}")))
        .collect()
}
