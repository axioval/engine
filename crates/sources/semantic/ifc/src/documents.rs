//! Documents and approvals objects refer to, through `IfcRelAssociatesDocument`
//! and `IfcRelAssociatesApproval` (#593).
//!
//! An object refers to an `IfcDocumentInformation` directly or through an
//! `IfcDocumentReference`, and to an `IfcApproval`; so may its type, whose
//! occurrences share it. The object's own come first, and one both refer to is
//! listed once, as the object's.
//!
//! A reference and the information it points to are one document: what
//! identifies and describes it is the information's, its location the
//! reference's own, else the information's. IFC2X3 states a location only on
//! references, which an information lists (`DocumentReferences`) and which name
//! no information themselves; the two are matched by that list.
//!
//! What names the objects (an association without objects or without a target)
//! leaves every object's documents unread when malformed, since whom it
//! concerns is unknown. A malformed document concerns the objects that refer to
//! it alone.

use std::collections::BTreeMap;
use std::sync::{Arc, OnceLock};

use axioval_engine::{
    DocumentError, DocumentService, Documents, SourceSnapshot, StatedApproval, StatedDate,
    StatedDocument,
};
use axioval_ir::wording::Listed as _;
use axioval_ir::{Date, DateTime, Evidence, ObjectId};
use ifc_model::{Entity, EntityId, Model, Value};

use crate::attributes::{TypeIndex, index_types};
use crate::release::Release;

/// Object -> what it refers to and the association stating it, in the
/// model's order.
type Associations = BTreeMap<EntityId, Vec<(EntityId, EntityId)>>;

struct Index {
    documents: Associations,
    approvals: Associations,
    types: TypeIndex,
    /// The references an IFC2X3 information lists, and back.
    references: BTreeMap<EntityId, Vec<EntityId>>,
    informations: BTreeMap<EntityId, Vec<EntityId>>,
}

pub(crate) struct IfcDocuments {
    release: Release,
    model: Arc<Model>,
    snapshots: Arc<[SourceSnapshot]>,
    /// Read from the model alone, so kept with it.
    index: OnceLock<Result<Index, String>>,
}

impl IfcDocuments {
    pub(crate) fn new(
        release: Release,
        model: Arc<Model>,
        snapshots: Arc<[SourceSnapshot]>,
    ) -> Self {
        Self {
            release,
            model,
            snapshots,
            index: OnceLock::new(),
        }
    }

    fn entity(&self, object: &ObjectId) -> Result<EntityId, DocumentError> {
        object
            .local_id
            .strip_prefix('#')
            .and_then(|digits| digits.parse::<u64>().ok())
            .map(EntityId)
            .filter(|id| self.model.get(*id).is_some())
            .ok_or_else(|| DocumentError::UnknownObject(object.clone()))
    }

    fn index(&self) -> Result<&Index, DocumentError> {
        self.index
            .get_or_init(|| self.build())
            .as_ref()
            .map_err(|why| DocumentError::Unreadable(why.clone()))
    }

    fn build(&self) -> Result<Index, String> {
        let mut references: BTreeMap<EntityId, Vec<EntityId>> = BTreeMap::new();
        let mut informations: BTreeMap<EntityId, Vec<EntityId>> = BTreeMap::new();
        for information in self.model.ids_of_type("IfcDocumentInformation") {
            let read = self.instance(*information)?;
            for reference in read.references("DocumentReferences")? {
                references.entry(*information).or_default().push(reference);
                informations
                    .entry(reference)
                    .or_default()
                    .push(*information);
            }
        }
        Ok(Index {
            documents: self.associations("IfcRelAssociatesDocument", "RelatingDocument")?,
            approvals: self.associations("IfcRelAssociatesApproval", "RelatingApproval")?,
            types: index_types(self.release.schema, &self.model)?,
            references,
            informations,
        })
    }

    fn associations(&self, relationship: &str, target: &str) -> Result<Associations, String> {
        let mut found = Associations::new();
        for association in self.model.ids_of_type(relationship) {
            let read = self.instance(*association)?;
            let Some(target) = read.reference(target)? else {
                return Err(message!(
                    "{association} ({relationship}) has no {target}",
                    association,
                    relationship,
                    target
                ));
            };
            let objects = read.references("RelatedObjects")?;
            if objects.is_empty() {
                return Err(message!(
                    "{association} ({relationship}) names no objects",
                    association,
                    relationship
                ));
            }
            for object in objects {
                let entry = found.entry(object).or_default();
                if !entry.iter().any(|(held, _)| *held == target) {
                    entry.push((target, *association));
                }
            }
        }
        Ok(found)
    }

    fn instance(&self, id: EntityId) -> Result<Instance<'_>, String> {
        let entity = self
            .model
            .get(id)
            .ok_or_else(|| message!("{id} is referenced but not in the model", id))?;
        Ok(Instance {
            id,
            entity,
            names: self.release.schema.attribute_names(&entity.type_name),
        })
    }

    /// What `object` refers to by `associations`, its own first, then what
    /// its type refers to: the target, the association and whether it is the
    /// type's.
    fn referred(
        index: &Index,
        associations: &Associations,
        object: EntityId,
    ) -> Result<Vec<(EntityId, EntityId, bool)>, DocumentError> {
        let of = |holder: EntityId, inherited: bool| {
            associations
                .get(&holder)
                .into_iter()
                .flatten()
                .map(move |(target, association)| (*target, *association, inherited))
        };
        let mut found: Vec<_> = of(object, false).collect();
        match index.types.get(&object).map(Vec::as_slice) {
            None | Some([]) => {}
            Some([(type_object, _)]) => {
                for item in of(*type_object, true) {
                    if !found.iter().any(|(target, ..)| *target == item.0) {
                        found.push(item);
                    }
                }
            }
            Some(several) => {
                return Err(DocumentError::Conflicting(message!(
                    "{object} is typed by {count} type objects",
                    object,
                    count = several.len()
                )));
            }
        }
        Ok(found)
    }

    fn document(
        &self,
        index: &Index,
        id: EntityId,
        from_type: bool,
    ) -> Result<StatedDocument, String> {
        let schema = self.release.schema;
        let target = self.instance(id)?;
        let is = |kind: &str| schema.is_a(&target.entity.type_name, kind);
        let (reference, information) = if is("IfcDocumentReference") {
            let stated = target.reference("ReferencedDocument")?;
            let listed = index.informations.get(&id).map(Vec::as_slice);
            let information = match (stated, listed) {
                (Some(information), _) => Some(information),
                (None, Some([information])) => Some(*information),
                (None, Some([_, _, ..])) => {
                    return Err(message!("{id} is listed by several documents", id));
                }
                _ => None,
            };
            (Some(target), information)
        } else if is("IfcDocumentInformation") {
            (None, Some(id))
        } else {
            return Err(message!(
                "{id} is a {type_name}, not a document",
                id,
                type_name = target.entity.type_name
            ));
        };
        let information = information.map(|id| self.instance(id)).transpose()?;
        if let Some(information) = &information
            && !schema.is_a(&information.entity.type_name, "IfcDocumentInformation")
        {
            return Err(message!(
                "{id} is a {type_name}, not a document",
                id = information.id,
                type_name = information.entity.type_name
            ));
        }
        // The information's own, else the reference's.
        let either = |own: &[&str], referred: &[&str]| -> Result<Option<String>, String> {
            for (instance, names) in [(&information, own), (&reference, referred)] {
                if let Some(instance) = instance
                    && let Some(text) = instance.text(names)?
                {
                    return Ok(Some(text));
                }
            }
            Ok(None)
        };
        let own = |name: &str| -> Result<Option<String>, String> {
            information
                .as_ref()
                .map_or(Ok(None), |instance| instance.text(&[name]))
        };
        let date = |name: &str| -> StatedDate {
            information
                .as_ref()
                .map_or(Ok(None), |instance| self.date(instance, name))
        };
        Ok(StatedDocument {
            locator: id.to_string(),
            identification: either(
                &["Identification", "DocumentId"],
                &["Identification", "ItemReference"],
            )?,
            name: either(&["Name"], &["Name"])?,
            description: either(&["Description"], &["Description"])?,
            location: self.location(index, reference.as_ref(), information.as_ref())?,
            revision: own("Revision")?,
            purpose: own("Purpose")?,
            format: information
                .as_ref()
                .map_or(Ok(None), |instance| self.format(instance))?,
            status: own("Status")?,
            valid_from: date("ValidFrom"),
            valid_until: date("ValidUntil"),
            from_type,
        })
    }

    /// The reference's own location, else the information's, else those of
    /// the references the information lists.
    fn location(
        &self,
        index: &Index,
        reference: Option<&Instance<'_>>,
        information: Option<&Instance<'_>>,
    ) -> Result<Option<String>, String> {
        for instance in [reference, information].into_iter().flatten() {
            if let Some(location) = instance.text(&["Location"])? {
                return Ok(Some(location));
            }
        }
        let mut found: Vec<String> = Vec::new();
        let listed = information.and_then(|information| index.references.get(&information.id));
        for reference in listed.into_iter().flatten() {
            if let Some(location) = self.instance(*reference)?.text(&["Location"])?
                && !found.contains(&location)
            {
                found.push(location);
            }
        }
        Ok((!found.is_empty()).then(|| found.listed(", ")))
    }

    /// `ElectronicFormat`: a text, or in IFC2X3 an entity stating a MIME type
    /// or a file extension.
    fn format(&self, information: &Instance<'_>) -> Result<Option<String>, String> {
        let Some(format) = information.reference("ElectronicFormat").ok().flatten() else {
            return information.text(&["ElectronicFormat"]);
        };
        let format = self.instance(format)?;
        let (content, subtype) = (
            format.text(&["MimeContentType"])?,
            format.text(&["MimeSubtype"])?,
        );
        Ok(match (content, subtype) {
            (Some(content), Some(subtype)) => Some(format!("{content}/{subtype}")),
            (content, _) => content.or(format.text(&["FileExtension"])?),
        })
    }

    /// The calendar day of a date or date-time attribute: a text from IFC4
    /// on, an entity in IFC2X3.
    fn date(&self, instance: &Instance<'_>, name: &str) -> StatedDate {
        match instance.value(name) {
            None => Ok(None),
            Some(Value::Text(text)) => {
                // The day a date-time states is known without its offset.
                let day = match text.split_once('T') {
                    Some((day, _))
                        if text.parse::<DateTime>().is_ok()
                            || format!("{text}Z").parse::<DateTime>().is_ok() =>
                    {
                        day
                    }
                    _ => text,
                };
                day.parse().map(Some).map_err(|_| {
                    message!(
                        "{name} of {id} is `{text}`, no calendar date",
                        name,
                        id = instance.id,
                        text = text.to_string()
                    )
                })
            }
            Some(Value::Ref(id)) => {
                let mut stated = self.instance(*id)?;
                if stated.entity.is_type("IFCDATEANDTIME")
                    && let Some(day) = stated.reference("DateComponent")?
                {
                    stated = self.instance(day)?;
                }
                let part = |name: &str| match stated.value(name) {
                    Some(Value::Integer(value)) => u16::try_from(*value).ok(),
                    _ => None,
                };
                let small = |name: &str| part(name).and_then(|value| u8::try_from(value).ok());
                match (
                    part("YearComponent"),
                    small("MonthComponent"),
                    small("DayComponent"),
                ) {
                    (Some(year), Some(month), Some(day)) => Date::new(year, month, day),
                    _ => None,
                }
                .map(Some)
                .ok_or_else(|| {
                    message!(
                        "{name} of {id} is {stated}, no calendar date",
                        name,
                        id = instance.id,
                        stated = stated.id
                    )
                })
            }
            Some(_) => Err(message!(
                "{name} of {id} is no calendar date",
                name,
                id = instance.id
            )),
        }
    }

    fn approval(&self, id: EntityId, from_type: bool) -> Result<StatedApproval, String> {
        let stated = self.instance(id)?;
        if !self
            .release
            .schema
            .is_a(&stated.entity.type_name, "IfcApproval")
        {
            return Err(message!(
                "{id} is a {type_name}, not an approval",
                id,
                type_name = stated.entity.type_name
            ));
        }
        let given = if stated.declares("TimeOfApproval") {
            "TimeOfApproval"
        } else {
            "ApprovalDateTime"
        };
        Ok(StatedApproval {
            locator: id.to_string(),
            identification: stated.text(&["Identifier"])?,
            name: stated.text(&["Name"])?,
            description: stated.text(&["Description"])?,
            status: stated.text(&["Status", "ApprovalStatus"])?,
            level: stated.text(&["Level", "ApprovalLevel"])?,
            qualifier: stated.text(&["Qualifier", "ApprovalQualifier"])?,
            approved_on: self.date(&stated, given),
            from_type,
        })
    }
}

/// One entity with the attribute names its release declares.
struct Instance<'m> {
    id: EntityId,
    entity: &'m Entity,
    names: Vec<&'static str>,
}

impl Instance<'_> {
    fn declares(&self, name: &str) -> bool {
        self.names.contains(&name)
    }

    /// The value of an attribute; `None` where it is unset or the release
    /// declares none of this name.
    fn value(&self, name: &str) -> Option<&Value> {
        let slot = self.names.iter().position(|declared| *declared == name)?;
        match self.entity.attribute(slot).map(Value::unwrap_typed) {
            None | Some(Value::Null | Value::Derived) => None,
            value => value,
        }
    }

    /// The text of the first of `names` that is stated.
    fn text(&self, names: &[&str]) -> Result<Option<String>, String> {
        for name in names {
            match self.value(name) {
                None => {}
                Some(Value::Text(text) | Value::Enum(text)) => return Ok(Some(text.to_string())),
                Some(_) => {
                    return Err(message!("{name} of {id} is no text", name, id = self.id));
                }
            }
        }
        Ok(None)
    }

    fn reference(&self, name: &str) -> Result<Option<EntityId>, String> {
        match self.value(name) {
            None => Ok(None),
            Some(Value::Ref(id)) => Ok(Some(*id)),
            Some(_) => Err(message!(
                "{name} of {id} is no reference",
                name,
                id = self.id
            )),
        }
    }

    fn references(&self, name: &str) -> Result<Vec<EntityId>, String> {
        let malformed = || {
            message!(
                "{name} of {id} lists what is no reference",
                name,
                id = self.id
            )
        };
        match self.value(name) {
            None => Ok(Vec::new()),
            Some(Value::List(items)) => items
                .iter()
                .map(|item| match item.unwrap_typed() {
                    Value::Ref(id) => Ok(*id),
                    _ => Err(malformed()),
                })
                .collect(),
            Some(_) => Err(malformed()),
        }
    }
}

impl DocumentService for IfcDocuments {
    fn source_snapshots(&self) -> &[SourceSnapshot] {
        &self.snapshots
    }

    fn documents(&self, object: &ObjectId) -> Result<Documents, DocumentError> {
        let id = self.entity(object)?;
        let index = self.index()?;
        let mut associations = Vec::new();
        let mut documents = Vec::new();
        for (target, association, inherited) in Self::referred(index, &index.documents, id)? {
            associations.push(association.to_string());
            documents.push(
                self.document(index, target, inherited)
                    .map_err(DocumentError::Unreadable)?,
            );
        }
        let mut approvals = Vec::new();
        for (target, association, inherited) in Self::referred(index, &index.approvals, id)? {
            associations.push(association.to_string());
            approvals.push(
                self.approval(target, inherited)
                    .map_err(DocumentError::Unreadable)?,
            );
        }
        let stated = if associations.is_empty() {
            "none".to_owned()
        } else {
            associations.join(",")
        };
        let evidence = Evidence::exact(
            object.source.clone(),
            format!(
                "ifc:{}:documents:{id}:{stated}",
                self.snapshots[0].fingerprint()
            ),
        );
        Documents::try_new(object.clone(), documents, approvals, evidence)
    }
}
