//! The objects each measured value and member list is defined for (#501),
//! as the registry states them, are those the engine measures: an object of
//! another kind is refused naming the value, its kind and the kinds it is
//! defined for, and one of the domain never for its kind.
#![allow(missing_docs)]

#[path = "common/calls.rs"]
mod calls;

use std::sync::Arc;

use axioval_engine::{
    CapabilityRegistry, MeasuredValues, ObjectNature, PropertyResolutionError, ServiceRegistry,
    SourceSnapshot, TypeHierarchyError, TypeHierarchyService, TypeHierarchyServiceHandle,
    measured_members_bound, measured_value,
};
use axioval_ir::measured::{
    MEASURED_MEMBERS, MEASURED_VALUES, MeasuredCall, MeasuredDomain, OBJECT_KINDS, ObjectKind,
};
use axioval_ir::{Object, ObjectId, Project, SourceId};

use calls::call;

fn source() -> SourceId {
    SourceId::new("model", "ifc").unwrap()
}

/// An invented vocabulary: each kind is named after what it is, `mystery`
/// leaves open which physical element it is, and `dialect` is no type of
/// the source.
struct Vocabulary {
    snapshots: Vec<SourceSnapshot>,
    /// Whether it says what its kinds are at all.
    mapped: bool,
}

fn kind_named(kind: &str) -> Option<ObjectKind> {
    OBJECT_KINDS
        .iter()
        .copied()
        .find(|known| format!("{known:?}") == kind)
}

impl TypeHierarchyService for Vocabulary {
    fn source_snapshots(&self) -> &[SourceSnapshot] {
        &self.snapshots
    }

    fn is_a(&self, kind: &str, ancestor: &str) -> Result<bool, TypeHierarchyError> {
        Ok(kind == ancestor)
    }

    fn nature(&self, kind: &str) -> Result<ObjectNature, TypeHierarchyError> {
        if !self.mapped {
            return Err(TypeHierarchyError::Unmapped(kind.to_owned()));
        }
        if kind == "mystery" {
            return Ok(ObjectNature::Physical);
        }
        let known = kind_named(kind).ok_or(TypeHierarchyError::UnknownType(kind.to_owned()))?;
        Ok(match known.within().unwrap_or(known) {
            ObjectKind::Physical => ObjectNature::Physical,
            ObjectKind::Spatial => ObjectNature::Spatial,
            ObjectKind::Void => ObjectNature::Void,
            ObjectKind::Virtual => ObjectNature::Virtual,
            _ => ObjectNature::Abstract,
        })
    }

    fn object_kind(&self, kind: &str) -> Result<Option<ObjectKind>, TypeHierarchyError> {
        Ok(kind_named(kind))
    }
}

/// One object of each kind named, called as its kind.
fn session(kinds: &[&str], mapped: bool) -> (Project, ServiceRegistry) {
    let objects = kinds.iter().map(|kind| Object::new(id(kind), *kind));
    let project = Project::new(objects.collect()).unwrap();
    let registry = axioval_rules::register_builtins(CapabilityRegistry::new()).unwrap();
    let mut services = ServiceRegistry::new();
    services
        .register(TypeHierarchyServiceHandle::new(Arc::new(Vocabulary {
            snapshots: vec![SourceSnapshot::try_new(source(), "1", "sha256:one").unwrap()],
            mapped,
        })))
        .unwrap();
    registry.install_measured(&mut services, &project);
    (project, services)
}

fn id(kind: &str) -> ObjectId {
    ObjectId::new(source(), kind).unwrap()
}

/// Why each of `objects` is refused for its kind; `None` for any other
/// answer, an unregistered service included.
fn refused(
    services: &ServiceRegistry,
    project: &Project,
    (call, member): (&MeasuredCall, bool),
    objects: &[&ObjectId],
) -> Vec<Option<String>> {
    let errors: Vec<Option<PropertyResolutionError>> = if member {
        objects
            .iter()
            .map(|object| measured_members_bound(services, object, call).err())
            .collect()
    } else {
        MeasuredValues::of(services, project)
            .read_bound_batch(call.name(), call, objects)
            .into_iter()
            .map(Result::err)
            .collect()
    };
    errors
        .into_iter()
        .map(|error| match error {
            Some(PropertyResolutionError::InvalidArgument(why))
                if why.contains("` is defined for") =>
            {
                Some(why)
            }
            _ => None,
        })
        .collect()
}

#[test]
fn an_object_outside_a_values_domain_is_refused_for_its_kind_and_one_inside_never() {
    let kinds: Vec<String> = OBJECT_KINDS
        .iter()
        .map(|kind| format!("{kind:?}"))
        .collect();
    let kinds: Vec<&str> = kinds.iter().map(String::as_str).collect();
    let (project, services) = session(&kinds, true);
    let ids: Vec<ObjectId> = kinds.iter().map(|kind| id(kind)).collect();
    let objects: Vec<&ObjectId> = ids.iter().collect();
    let values = MEASURED_VALUES.iter().map(|value| (value, false));
    let members = MEASURED_MEMBERS.iter().map(|members| (&members.list, true));
    let mut narrow = 0;
    for (descriptor, member) in values.chain(members) {
        let name = descriptor.name;
        let group = descriptor.one_of().map_or(&[][..], |group| group[0]);
        let call = call(descriptor, member, group);
        let domain = call.defined_for();
        narrow += usize::from(matches!(domain, MeasuredDomain::Kinds(_)));
        let answers = refused(&services, &project, (&call, member), &objects);
        for (kind, why) in OBJECT_KINDS.iter().zip(answers) {
            assert_eq!(
                why.is_some(),
                !domain.holds(*kind),
                "{name} {kind:?}: {why:?}"
            );
            if let Some(why) = why {
                assert!(why.contains(&format!(": `{name}` is defined")), "{why}");
                assert!(why.contains(&format!("of kind `{kind:?}`")), "{why}");
                assert!(why.contains(&domain.described()), "{why}");
            }
        }
    }
    assert!(narrow > 90, "{narrow}");
}

/// A stated `path` leads to the level: any object's.
#[test]
fn a_level_reached_by_a_path_is_any_objects() {
    let (project, services) = session(&["Physical", "Storey"], true);
    let why = |name: &str| {
        measured_value(&services, &project, &id("Physical"), name)
            .unwrap_err()
            .to_string()
    };
    assert_eq!(
        why("level_index"),
        "`axioval:measured` value `level_index` of model:ifc/Physical: `level_index` is \
         defined for spatial elements only, and the object is of kind `Physical`"
    );
    assert!(!why("level_index;path=contains:backward").contains("defined for"));
}

/// A batch refuses the objects outside the domain and answers the others as
/// it answers them alone, in order.
#[test]
fn a_batch_answers_each_object_as_it_is_answered_alone() {
    let (project, services) = session(&["Space", "Physical", "Storey"], true);
    let values = MeasuredValues::of(&services, &project);
    let ids = ["Physical", "Space", "Storey", "Space"].map(id);
    for name in ["clear_height", "space_height", "level_height", "leaf_count"] {
        let batch = values.read_batch(name, &ids.iter().collect::<Vec<_>>());
        for (object, together) in ids.iter().zip(batch) {
            assert_eq!(together, values.read_batch(name, &[object]).remove(0));
            let alone = measured_value(&services, &project, object, name);
            assert_eq!(together.unwrap_err(), alone.unwrap_err(), "{name} {object}");
        }
    }
}

/// A kind that leaves open which element it is may be a stair, and is no
/// space; one the source's schema does not know is refused; and a source
/// saying nothing of its kinds is measured as before.
#[test]
fn only_what_the_source_says_is_outside_is_refused() {
    let read = |kind: &str, name: &str, mapped: bool| {
        let (project, services) = session(&[kind], mapped);
        measured_value(&services, &project, &id(kind), name)
            .unwrap_err()
            .to_string()
    };
    assert!(!read("mystery", "flight_rise", true).contains("defined for"));
    assert!(read("mystery", "clear_height", true).contains("defined for spaces only"));
    let unknown = read("dialect", "clear_height", true);
    assert!(
        unknown.contains("type `dialect` is not declared by the source schema"),
        "{unknown}"
    );
    assert!(!read("mystery", "clear_height", false).contains("defined for"));
    // A value of any object asks nothing of its kind.
    assert!(!read("dialect", "bottom", true).contains("defined for"));
}
