//! What a model calls its objects.

use std::collections::BTreeMap;

use axioval_engine::{
    EvidenceSession, PropertyRequest, PropertyResolution, PropertyResolutionServiceHandle,
};
use axioval_ir::{ATTRIBUTE_SET, ObjectId, PropertyValue};

/// The `Name` the model states of each of `objects`, for
/// [`axioval_ir::names::Names::objects`]: every object of a session
/// (`session.project()`), or the ones a report names, its resources
/// included. An object without a name, with a blank one or one that cannot
/// be read has no entry; nor has an object of a source whose adapter states
/// no attributes. The session may be federated and hold geometry.
#[must_use]
pub fn object_names<'a>(
    session: &EvidenceSession,
    objects: impl IntoIterator<Item = &'a ObjectId>,
) -> BTreeMap<ObjectId, String> {
    let Some(properties) = session.service::<PropertyResolutionServiceHandle>() else {
        return BTreeMap::new();
    };
    objects
        .into_iter()
        .filter_map(|object| {
            let request =
                PropertyRequest::try_new(object.clone(), Some(ATTRIBUTE_SET.to_owned()), "Name")
                    .ok()?;
            let PropertyResolution::Present(resolved) = properties.resolve(&request).ok()? else {
                return None;
            };
            match &resolved.property().value {
                PropertyValue::String(name) if !name.trim().is_empty() => {
                    Some((object.clone(), name.clone()))
                }
                _ => None,
            }
        })
        .collect()
}
