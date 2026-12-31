//! The objects a measured value is defined for
//! ([`axioval_ir::measured::MeasuredDomain`]), asked of the source's type
//! hierarchy before anything is measured: a service measures any body it is
//! given, so a wall's own height would answer for `clear_height`.
//!
//! An object is refused only where its source says what it is and that is
//! outside the domain, or where the source's own schema does not know its
//! type. A source that maps no vocabulary, or an object whose kind leaves
//! open which it is (a proxy), is measured, and what it measures is the
//! service's to judge.

use std::cell::RefCell;

use axioval_ir::measured::{MeasuredCall, MeasuredDomain, ObjectKind};
use axioval_ir::wording::recording;
use axioval_ir::{MEASURED_SET, ObjectId};

use super::{MeasuredName, Measures};
use crate::Roles;
use crate::concepts::{TypeHierarchyError, TypeHierarchyServiceHandle};
use crate::properties::PropertyResolutionError;

impl MeasuredName {
    /// The objects the value is defined for, with the parameters it states.
    fn defined_for(&self) -> MeasuredDomain {
        match self {
            Self::Plain(name) => MeasuredDomain::of(name),
            Self::BottomAboveLevel(_) => MeasuredDomain::of(super::MEASURED_BOTTOM_ABOVE_LEVEL),
            Self::BoundaryArea { .. } => MeasuredDomain::of(super::MEASURED_BOUNDARY_AREA),
            Self::Surface(call)
            | Self::Angle(call, _)
            | Self::Clearance(call)
            | Self::Space(call)
            | Self::Level(call)
            | Self::Area(call)
            | Self::Dimension(call)
            | Self::Alignment(call)
            | Self::Section(call)
            | Self::Profile(call)
            | Self::SightDistance(call)
            | Self::Terrain(call)
            | Self::Scan(call)
            | Self::Provided(call) => call.defined_for(),
        }
    }

    /// The call it is measured by, where it states parameters.
    pub(super) fn call(&self) -> Option<&MeasuredCall> {
        match self {
            Self::Plain(_) | Self::BottomAboveLevel(_) | Self::BoundaryArea { .. } => None,
            Self::Surface(call)
            | Self::Angle(call, _)
            | Self::Clearance(call)
            | Self::Space(call)
            | Self::Level(call)
            | Self::Area(call)
            | Self::Dimension(call)
            | Self::Alignment(call)
            | Self::Section(call)
            | Self::Profile(call)
            | Self::SightDistance(call)
            | Self::Terrain(call)
            | Self::Scan(call)
            | Self::Provided(call) => Some(call),
        }
    }

    /// Whether some kind of object is outside its domain.
    pub(super) fn narrow(&self) -> bool {
        matches!(self.defined_for(), MeasuredDomain::Kinds(_))
    }

    /// Its name, as the registry spells it.
    fn name(&self) -> &'static str {
        match self {
            Self::Plain(name) => name,
            Self::BottomAboveLevel(_) => super::MEASURED_BOTTOM_ABOVE_LEVEL,
            Self::BoundaryArea { .. } => super::MEASURED_BOUNDARY_AREA,
            Self::Surface(call)
            | Self::Angle(call, _)
            | Self::Clearance(call)
            | Self::Space(call)
            | Self::Level(call)
            | Self::Area(call)
            | Self::Dimension(call)
            | Self::Alignment(call)
            | Self::Section(call)
            | Self::Profile(call)
            | Self::SightDistance(call)
            | Self::Terrain(call)
            | Self::Scan(call)
            | Self::Provided(call) => call.name(),
        }
    }
}

impl Measures {
    /// What tells the kind of an object: its source, else its roles.
    fn told(&self) -> (Option<&TypeHierarchyServiceHandle>, Option<&Roles>) {
        (self.hierarchy.as_ref(), self.roles.as_deref())
    }

    /// Refuses `object` where the value `name` is not defined for it.
    pub(super) fn defined(
        &self,
        name: &MeasuredName,
        object: &ObjectId,
    ) -> Result<(), PropertyResolutionError> {
        let domain = name.defined_for();
        if !matches!(domain, MeasuredDomain::Kinds(_)) {
            return Ok(());
        }
        let kind = self.kinds.get(object).map(String::as_str);
        check(domain, name.name(), object, kind, self.told())
    }

    /// [`Self::defined`] of each of `objects`. They mostly come in the
    /// project's order, so each one's kind is looked for just after the last
    /// one's before the whole project is searched for it.
    pub(super) fn each_defined(
        &self,
        name: &MeasuredName,
        objects: &[&ObjectId],
    ) -> Vec<Result<(), PropertyResolutionError>> {
        /// How many objects ahead one is looked for: past the few of another
        /// kind lying between two selected ones.
        const AHEAD: usize = 4;
        let domain = name.defined_for();
        let name = name.name();
        let mut after = self.kinds.range::<ObjectId, _>(..);
        objects
            .iter()
            .map(|object| {
                let mut near = after.clone();
                let kind = if let Some((_, kind)) =
                    near.by_ref().take(AHEAD).find(|(id, _)| *id == *object)
                {
                    after = near;
                    Some(kind)
                } else {
                    after = self.kinds.range::<ObjectId, _>(*object..);
                    after
                        .clone()
                        .next()
                        .filter(|(id, _)| *id == *object)
                        .map(|(_, kind)| kind)
                };
                let kind = kind.map(String::as_str);
                check(domain, name, object, kind, self.told())
            })
            .collect()
    }
}

/// Whether an object the source calls `kind` is one of the kind `asked`, finer
/// kinds included; `None` where neither the source nor the object's roles
/// tell. As for the domain of a measured value, the source's own word stands
/// before a role's (ADR 0010).
///
/// # Errors
///
/// The hierarchy cannot place the object: its source states no vocabulary, or
/// one that does not know the kind.
pub fn is_of_kind(
    asked: ObjectKind,
    (object, kind): (&ObjectId, &str),
    hierarchy: &TypeHierarchyServiceHandle,
    roles: Option<&Roles>,
) -> Result<Option<bool>, TypeHierarchyError> {
    if let Some(own) = hierarchy.object_kind(&object.source, kind)? {
        return Ok(Some(own.is(asked)));
    }
    let nature = ObjectKind::from(hierarchy.nature(&object.source, kind)?);
    if nature.is(asked) {
        return Ok(Some(true));
    }
    if !asked.is(nature) {
        return Ok(Some(false));
    }
    let told = roles.and_then(|roles| roles.kind(object));
    Ok(told
        .filter(|told| told.is(nature))
        .map(|told| told.is(asked)))
}

/// What a value `name` defined for `domain` is refused with.
fn outside(name: &str, domain: MeasuredDomain, why: &str) -> String {
    message!(
        "`{name}` is defined for {described} only, and {why}",
        name,
        described = domain.described(),
        why
    )
}

/// The refusal of an object of the source kind `kind`: the same words for
/// every object of it, so the last ones are kept, unless the parts of the
/// message are being recorded.
fn of_kind(name: &str, domain: MeasuredDomain, kind: &str) -> String {
    thread_local! {
        static LAST: RefCell<Option<(String, MeasuredDomain, String, String)>> =
            const { RefCell::new(None) };
    }
    let words = || {
        outside(
            name,
            domain,
            &message!("the object is of kind `{kind}`", kind),
        )
    };
    if recording() {
        return words();
    }
    LAST.with_borrow_mut(|last| match last {
        Some((of, over, was, words)) if of == name && *over == domain && was == kind => {
            words.clone()
        }
        _ => {
            let words = words();
            *last = Some((name.to_owned(), domain, kind.to_owned(), words.clone()));
            words
        }
    })
}

/// Refuses `object`, of the source kind `kind`, where `hierarchy` says it
/// is outside `domain`, the domain of the value or list `name`: naming the
/// value, the object's kind and the kinds it is defined for.
pub(super) fn check(
    domain: MeasuredDomain,
    name: &str,
    object: &ObjectId,
    kind: Option<&str>,
    (hierarchy, roles): (Option<&TypeHierarchyServiceHandle>, Option<&Roles>),
) -> Result<(), PropertyResolutionError> {
    let (MeasuredDomain::Kinds(_), Some(kind), Some(hierarchy)) = (domain, kind, hierarchy) else {
        return Ok(());
    };
    // A template drops what stands before the object, so the value is named
    // again after it.
    let refused = |words: String| {
        Err(PropertyResolutionError::InvalidArgument(message!(
            "`{MEASURED_SET}` value `{name}` of {object}: {refused}",
            MEASURED_SET,
            name,
            object,
            refused = words
        )))
    };
    let source = &object.source;
    let held = match hierarchy.object_kind(source, kind) {
        Ok(Some(own)) => domain.holds(own),
        Ok(None) => match hierarchy.nature(source, kind) {
            Ok(nature) => {
                let nature = ObjectKind::from(nature);
                // What the source leaves open a role may tell (ADR 0010).
                match roles.and_then(|roles| roles.kind(object)) {
                    Some(told) if told.is(nature) => {
                        if !domain.holds(told) {
                            return refused(outside(
                                name,
                                domain,
                                "a role of the object states another kind",
                            ));
                        }
                        true
                    }
                    _ => domain.may_hold(nature),
                }
            }
            Err(TypeHierarchyError::Unmapped(_) | TypeHierarchyError::UncoveredSource(_)) => true,
            Err(error) => return refused(outside(name, domain, &error.to_string())),
        },
        Err(TypeHierarchyError::Unmapped(_) | TypeHierarchyError::UncoveredSource(_)) => true,
        Err(error) => return refused(outside(name, domain, &error.to_string())),
    };
    if held {
        return Ok(());
    }
    refused(of_kind(name, domain, kind))
}

#[cfg(test)]
mod tests {
    use axioval_ir::measured::{MeasuredDomain, ObjectKind};

    use super::{of_kind, outside};

    /// The words kept from the last refusal are never another value's, kind's
    /// or domain's.
    #[test]
    fn a_refusal_names_its_own_value_and_kind() {
        let doors = MeasuredDomain::Kinds(&[ObjectKind::Door]);
        let both = MeasuredDomain::Kinds(&[ObjectKind::Door, ObjectKind::Window]);
        for _ in 0..2 {
            for (name, domain, kind) in [
                ("leaf_count", doors, "IfcWall"),
                ("leaf_count", doors, "IfcWall"),
                ("leaf_count", doors, "IfcSlab"),
                ("leaf_width", doors, "IfcSlab"),
                ("leaf_width", both, "IfcSlab"),
            ] {
                assert_eq!(
                    of_kind(name, domain, kind),
                    outside(name, domain, &format!("the object is of kind `{kind}`")),
                );
            }
        }
    }
}
