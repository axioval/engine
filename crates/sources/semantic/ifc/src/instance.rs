//! One entity read by its attributes' names, for what no published reader
//! covers: a name another release uses, or an unset attribute, states nothing.

use axioval_ir::{Date, DateTime};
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

    /// The calendar day of a date or date-time attribute: a text from IFC4
    /// on, an entity in IFC2X3.
    pub(crate) fn date(
        &self,
        release: Release,
        model: &'m Model,
        name: &str,
    ) -> Result<Option<Date>, String> {
        match self.value(name) {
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
                        id = self.id,
                        text = text.to_string()
                    )
                })
            }
            Some(Value::Ref(id)) => {
                let mut stated = Self::of(release, model, *id)?;
                if stated.entity.is_type("IFCDATEANDTIME")
                    && let Some(day) = stated.reference("DateComponent")?
                {
                    stated = Self::of(release, model, day)?;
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
                        id = self.id,
                        stated = stated.id
                    )
                })
            }
            Some(_) => Err(message!(
                "{name} of {id} is no calendar date",
                name,
                id = self.id
            )),
        }
    }
}
