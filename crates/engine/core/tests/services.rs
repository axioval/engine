//! Typed host-service registry behavior.
#![allow(missing_docs)]
use axioval_engine::{ServiceRegistry, ServiceRegistryError};
#[derive(Debug, PartialEq)]
struct UnitScale(f64);
#[test]
fn services_are_type_safe_and_duplicate_registration_fails() {
    let mut services = ServiceRegistry::new();
    services.register(UnitScale(0.001)).unwrap();
    assert_eq!(services.get::<UnitScale>(), Some(&UnitScale(0.001)));
    assert_eq!(
        services.register(UnitScale(1.0)),
        Err(ServiceRegistryError::Duplicate)
    );
}

mod memo {
    use std::cell::Cell;

    use axioval_engine::{MeasuredMemo, ServiceRegistry};

    #[test]
    fn a_measurement_is_taken_once_per_key() {
        let memo = MeasuredMemo::default();
        let taken = Cell::new(0);
        let measure = |value: u32| {
            taken.set(taken.get() + 1);
            value
        };
        assert_eq!(memo.get_or_measure(("wall", 1_u8), || measure(10)), 10);
        assert_eq!(memo.get_or_measure(("wall", 1_u8), || measure(20)), 10);
        assert_eq!(memo.get_or_measure(("wall", 2_u8), || measure(30)), 30);
        assert_eq!(taken.get(), 2);
    }

    #[test]
    fn keys_and_values_of_other_types_never_meet() {
        let memo = MeasuredMemo::default();
        memo.insert("wall", 1_u32);
        memo.insert("wall", "one");
        assert_eq!(memo.get::<&str, u32>(&"wall"), Some(1));
        assert_eq!(memo.get::<&str, &str>(&"wall"), Some("one"));
        assert_eq!(memo.get::<&str, u64>(&"wall"), None);
        // An insert replaces what was memoized for its key.
        memo.insert("wall", 2_u32);
        assert_eq!(memo.get_with(&"wall", |value: &u32| value * 10), Some(20));
    }

    #[test]
    fn without_a_run_nothing_is_memoized() {
        let services = ServiceRegistry::new();
        let taken = Cell::new(0);
        for _ in 0..2 {
            MeasuredMemo::of(&services, "wall", || taken.set(taken.get() + 1));
        }
        assert_eq!(taken.get(), 2);
    }

    #[test]
    fn clones_share_what_they_memoized() {
        let memo = MeasuredMemo::default();
        let shared = memo.clone();
        memo.insert(1_u8, 'a');
        assert_eq!(shared.get::<u8, char>(&1), Some('a'));
    }
}

mod kinds {
    use std::sync::Arc;
    use std::sync::Mutex;

    use axioval_engine::{
        ObjectNature, SourceSnapshot, TypeHierarchyError, TypeHierarchyService,
        TypeHierarchyServiceHandle,
    };
    use axioval_ir::SourceId;
    use axioval_ir::measured::ObjectKind;

    /// A schema that knows walls and doors, keeping what it is asked.
    struct Schema([SourceSnapshot; 1], Arc<Mutex<Vec<String>>>);

    impl TypeHierarchyService for Schema {
        fn source_snapshots(&self) -> &[SourceSnapshot] {
            &self.0
        }

        fn is_a(&self, kind: &str, ancestor: &str) -> Result<bool, TypeHierarchyError> {
            Ok(kind == ancestor)
        }

        fn nature(&self, kind: &str) -> Result<ObjectNature, TypeHierarchyError> {
            self.1.lock().unwrap().push(format!("nature {kind}"));
            match kind {
                "wall" | "door" => Ok(ObjectNature::Physical),
                _ => Err(TypeHierarchyError::UnknownType(kind.to_owned())),
            }
        }

        fn object_kind(&self, kind: &str) -> Result<Option<ObjectKind>, TypeHierarchyError> {
            self.1.lock().unwrap().push(format!("kind {kind}"));
            match kind {
                "wall" => Ok(None),
                "door" => Ok(Some(ObjectKind::Door)),
                _ => Err(TypeHierarchyError::UnknownType(kind.to_owned())),
            }
        }
    }

    /// What a kind is, is asked once and answered alike ever after, refusals
    /// included; another question or an uncovered source is its own.
    #[test]
    fn a_schema_is_asked_once_what_each_kind_is() {
        let source = SourceId::new("cad", "m").unwrap();
        let asked = Arc::new(Mutex::new(Vec::new()));
        let snapshot = SourceSnapshot::try_new(source.clone(), "r", "f").unwrap();
        let handle = TypeHierarchyServiceHandle::new(Arc::new(Schema([snapshot], asked.clone())));
        let other = SourceId::new("cad", "n").unwrap();
        for handle in [&handle, &handle.clone(), &handle] {
            assert_eq!(
                handle.object_kind(&source, "door"),
                Ok(Some(ObjectKind::Door))
            );
            assert_eq!(handle.object_kind(&source, "wall"), Ok(None));
            assert_eq!(handle.nature(&source, "wall"), Ok(ObjectNature::Physical));
            assert_eq!(
                handle.object_kind(&source, "gnome"),
                Err(TypeHierarchyError::UnknownType("gnome".into()))
            );
            assert_eq!(
                handle.object_kind(&other, "door"),
                Err(TypeHierarchyError::UncoveredSource(other.clone()))
            );
        }
        assert_eq!(
            *asked.lock().unwrap(),
            ["kind door", "kind wall", "nature wall", "kind gnome"]
        );
    }
}
