//! One entity read by its attributes' names, for what no published reader
//! covers: a name another release uses, or an unset attribute, states nothing.

use ifc_model::{Entity, EntityId, Model, Value};

use crate::release::Release;

/// One entity with the attribute names its release declares.
pub(crate) struct Instance<'m> {
    pub(crate) id: EntityId,
    pub(crate) entity: &'m Entity,
    names: Vec<&'static str>,
}

impl<'m> Instance<'m> {
    /// The entity `id` of `model`.
    pub(crate) fn of(release: Release, model: &'m Model, id: EntityId) -> Result<Self, String> {
        let entity = model
            .get(id)
            .ok_or_else(|| message!("{id} is referenced but not in the model", id))?;
        Ok(Self {
            id,
            entity,
            names: release.schema.attribute_names(&entity.type_name),
        })
    }

    pub(crate) fn declares(&self, name: &str) -> bool {
        self.names.contains(&name)
    }

    /// The value of an attribute; `None` where it is unset or the release
    /// declares none of this name.
    pub(crate) fn value(&self, name: &str) -> Option<&'m Value> {
        let slot = self.names.iter().position(|declared| *declared == name)?;
        match self.entity.attribute(slot).map(Value::unwrap_typed) {
            None | Some(Value::Null | Value::Derived) => None,
            value => value,
        }
    }

    /// The text of the first of `names` that is stated.
    pub(crate) fn text(&self, names: &[&str]) -> Result<Option<String>, String> {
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

    pub(crate) fn reference(&self, name: &str) -> Result<Option<EntityId>, String> {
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

    pub(crate) fn references(&self, name: &str) -> Result<Vec<EntityId>, String> {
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
