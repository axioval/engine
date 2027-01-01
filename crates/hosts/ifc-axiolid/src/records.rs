//! The records a body is prepared from, digested (#688): in a model that
//! changed, a product whose records are what they were has the body it had.
//!
//! Lowering follows a product's references: its placement up to the last it
//! is relative to, its representation with every item, profile and mapped
//! source below it. A few records it finds the other way round, which the
//! digest therefore covers too: the openings voiding the product and the
//! wholes it is a part of, in the order they are subtracted in; the texture
//! maps of a face set; and, for every product alike, the units, the
//! representation contexts and the schema.
//!
//! Records are told by what they state and never by their number: each
//! reference stands for the place of the record in the order they are
//! reached in, so a file numbered anew keeps its bodies. What a body holds
//! that names records all the same, such as the reason it cannot be meshed,
//! holds only where the numbers are the same as well.
//!
//! **In doubt it is another body.** A position along a line or on a grid is
//! searched for through the whole file, so a product placed by one has the
//! digest of the file.

use std::collections::{BTreeMap, HashMap, VecDeque};

use ifc_model::{EntityId, Model, Value};
use sha2::{Digest as _, Sha256};

use super::prepared::Wanted;

/// What a body is prepared from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Content {
    /// The records by what they state.
    pub(super) shape: [u8; 32],
    /// Their numbers, in the order they are reached in.
    pub(super) numbers: [u8; 32],
}

/// Records whose meaning rests on others found by going through the file.
const SEARCHED: &[&str] = &[
    "IFCALIGNMENT",
    "IFCALIGNMENTCANT",
    "IFCALIGNMENTHORIZONTAL",
    "IFCALIGNMENTSEGMENT",
    "IFCALIGNMENTVERTICAL",
    "IFCAXIS2PLACEMENTLINEAR",
    "IFCDISTANCEEXPRESSION",
    "IFCGRADIENTCURVE",
    "IFCGRID",
    "IFCGRIDPLACEMENT",
    "IFCLINEARPLACEMENT",
    "IFCLINEARPLACEMENTWITHINCLINATION",
    "IFCLINEARPOSITIONINGELEMENT",
    "IFCOFFSETCURVEBYDISTANCES",
    "IFCPOINTBYDISTANCEEXPRESSION",
    "IFCREFERENT",
    "IFCSECTIONEDSOLIDHORIZONTAL",
    "IFCSECTIONEDSURFACE",
    "IFCSEGMENTEDREFERENCECURVE",
    "IFCVIRTUALGRIDINTERSECTION",
];

/// Who wrote a record and when, which no body rests on and every export
/// states anew.
const HISTORY: &str = "IFCOWNERHISTORY";

/// The most wholes a part is followed up through; past them the file is
/// malformed, which its own digest covers.
const MOST_WHOLES: usize = 64;

/// A model's records, with those found the other way round.
pub(super) struct Records<'a> {
    model: &'a Model,
    /// The openings of each host in the order of their numbers, each under
    /// the one host the first relation gives it.
    openings: HashMap<EntityId, Vec<EntityId>>,
    /// The whole each part is aggregated into, by the first relation.
    wholes: HashMap<EntityId, EntityId>,
    /// The texture maps of each face set, in the file's order.
    textures: HashMap<EntityId, Vec<EntityId>>,
    /// The digest of the file.
    file: [u8; 32],
    /// The digest of what every body rests on.
    common: [u8; 32],
}

fn reference(model: &Model, record: EntityId, slot: usize) -> Option<EntityId> {
    model.get(record)?.attribute(slot)?.as_ref_id()
}

impl<'a> Records<'a> {
    /// The records of `model`, read from a file of the digest `file`.
    pub(super) fn new(model: &'a Model, file: [u8; 32]) -> Self {
        // `IfcRelVoidsElement`: slot 4 the host, 5 the opening. An opening
        // two relations give to two hosts is the first one's.
        let mut voidings: Vec<(EntityId, EntityId, EntityId)> = model
            .ids_of_type("IFCRELVOIDSELEMENT")
            .iter()
            .filter_map(|&relation| {
                let host = reference(model, relation, 4)?;
                Some((relation, host, reference(model, relation, 5)?))
            })
            .collect();
        voidings.sort_unstable();
        let mut hosts: BTreeMap<EntityId, EntityId> = BTreeMap::new();
        for (_, host, opening) in voidings {
            hosts.entry(opening).or_insert(host);
        }
        let mut openings: HashMap<EntityId, Vec<EntityId>> = HashMap::new();
        for (opening, host) in hosts {
            openings.entry(host).or_default().push(opening);
        }
        // `IfcRelAggregates`: slot 4 the whole, 5 its parts.
        let mut relations = model.ids_of_type("IFCRELAGGREGATES").to_vec();
        relations.sort_unstable();
        let mut wholes = HashMap::new();
        for relation in relations {
            let Some(whole) = reference(model, relation, 4) else {
                continue;
            };
            let parts = model.get(relation).and_then(|record| record.attribute(5));
            for part in parts.and_then(Value::as_list).unwrap_or_default() {
                if let Some(part) = part.as_ref_id() {
                    wholes.entry(part).or_insert(whole);
                }
            }
        }
        // `IfcIndexedTriangleTextureMap`: slot 1 the face set.
        let mut textures: HashMap<EntityId, Vec<EntityId>> = HashMap::new();
        for &map in model.ids_of_type("IFCINDEXEDTRIANGLETEXTUREMAP") {
            if let Some(set) = reference(model, map, 1) {
                textures.entry(set).or_default().push(map);
            }
        }
        let mut records = Self {
            model,
            openings,
            wholes,
            textures,
            file,
            common: [0; 32],
        };
        let mut common = Walk::new(&records);
        common.text(model.header().schema_token().unwrap_or_default());
        for name in [
            "IFCPROJECT",
            "IFCPROJECTLIBRARY",
            "IFCUNITASSIGNMENT",
            "IFCGEOMETRICREPRESENTATIONCONTEXT",
            "IFCGEOMETRICREPRESENTATIONSUBCONTEXT",
        ] {
            let mut ids = model.ids_of_type(name).to_vec();
            ids.sort_unstable();
            common.number(ids.len() as u64);
            for id in ids {
                common.reach(id);
            }
        }
        records.common = common.finish().shape;
        records
    }

    /// What `wanted` is prepared from.
    pub(super) fn content(&self, wanted: &Wanted) -> Content {
        let mut walk = Walk::new(self);
        walk.shape.update(self.common);
        let (kind, product, cut): (u8, _, &[EntityId]) = match wanted {
            Wanted::Void(opening) => (0, *opening, &[]),
            Wanted::Body(product) => (1, *product, &[]),
            Wanted::Cut(product, openings) => (2, *product, openings),
            Wanted::Boundary(product, openings) => (3, *product, openings),
        };
        walk.shape.update([kind]);
        walk.reach(product);
        // The wholes it is a part of, nearest first, and every opening of
        // theirs and its own as they are ordered among one another.
        let mut hosts = vec![product];
        while let Some(whole) = self.wholes.get(hosts.last().unwrap_or(&product)) {
            if hosts.contains(whole) || hosts.len() > MOST_WHOLES {
                walk.whole_file();
                break;
            }
            hosts.push(*whole);
        }
        walk.number(hosts.len() as u64);
        for whole in &hosts[1..] {
            walk.reach(*whole);
        }
        let mut openings = Vec::new();
        for (at, host) in hosts.iter().enumerate() {
            for opening in self.openings.get(host).into_iter().flatten() {
                openings.push((*opening, at));
            }
        }
        openings.sort_unstable();
        walk.number(openings.len() as u64);
        for (opening, at) in openings {
            walk.reach(opening);
            walk.number(at as u64);
        }
        walk.number(cut.len() as u64);
        for opening in cut {
            walk.reach(*opening);
        }
        walk.finish()
    }
}

/// One walk through the records, first reached first.
struct Walk<'r, 'a> {
    records: &'r Records<'a>,
    /// The place of each record reached.
    places: HashMap<EntityId, u64>,
    waiting: VecDeque<EntityId>,
    shape: Sha256,
    numbers: Sha256,
    searched: bool,
}

impl<'r, 'a> Walk<'r, 'a> {
    fn new(records: &'r Records<'a>) -> Self {
        Self {
            records,
            places: HashMap::new(),
            waiting: VecDeque::new(),
            shape: Sha256::new(),
            numbers: Sha256::new(),
            searched: false,
        }
    }

    fn number(&mut self, number: u64) {
        self.shape.update(number.to_le_bytes());
    }

    fn text(&mut self, text: &str) {
        self.number(text.len() as u64);
        self.shape.update(text);
    }

    /// Makes the digest that of the file.
    fn whole_file(&mut self) {
        self.searched = true;
    }

    /// Writes `record` by its place, and queues it where it is new.
    fn reach(&mut self, record: EntityId) {
        let next = self.places.len() as u64;
        let place = *self.places.entry(record).or_insert(next);
        if place == next {
            self.waiting.push_back(record);
            self.numbers.update(record.0.to_le_bytes());
        }
        self.number(place);
    }

    fn value(&mut self, value: &Value) {
        let tag = |walk: &mut Self, tag: u8| walk.shape.update([tag]);
        match value {
            Value::Null => tag(self, 0),
            Value::Derived => tag(self, 1),
            Value::Bool(truth) => {
                tag(self, 2);
                self.shape.update([u8::from(*truth)]);
            }
            Value::LogicalUnknown => tag(self, 3),
            Value::Integer(number) => {
                tag(self, 4);
                self.shape.update(number.to_le_bytes());
            }
            Value::Real(number) => {
                tag(self, 5);
                self.number(number.to_bits());
            }
            Value::Text(text) => {
                tag(self, 6);
                self.text(text);
            }
            Value::Binary(text) => {
                tag(self, 7);
                self.text(text);
            }
            Value::Enum(text) => {
                tag(self, 8);
                self.text(text);
            }
            Value::Ref(record) => match self.records.model.get(*record) {
                None => tag(self, 9),
                Some(entity) if entity.is_type(HISTORY) => tag(self, 10),
                Some(_) => {
                    tag(self, 11);
                    self.reach(*record);
                }
            },
            Value::List(items) => {
                tag(self, 12);
                self.number(items.len() as u64);
                for item in items {
                    self.value(item);
                }
            }
            Value::Typed { type_name, value } => {
                tag(self, 13);
                self.text(type_name);
                self.value(value);
            }
        }
    }

    /// Goes through every record reached.
    fn finish(mut self) -> Content {
        let records = self.records;
        while let Some(record) = self.waiting.pop_front() {
            let Some(entity) = records.model.get(record) else {
                self.shape.update([14]);
                continue;
            };
            self.searched |= SEARCHED.iter().any(|name| entity.is_type(name));
            self.text(&entity.type_name);
            self.number(entity.attributes.len() as u64);
            for value in &entity.attributes {
                self.value(value);
            }
            let maps = records.textures.get(&record).map_or(&[][..], Vec::as_slice);
            self.number(maps.len() as u64);
            for map in maps {
                self.reach(*map);
            }
        }
        if self.searched {
            self.shape.update(records.file);
        }
        Content {
            shape: self.shape.finalize().into(),
            numbers: self.numbers.finalize().into(),
        }
    }
}
