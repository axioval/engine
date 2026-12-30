//! The words of the IFC releases this adapter reads, for telling where a rule
//! names one ([`axioval_engine::neutrality`]).

use axioval_engine::RelationshipKind;
use axioval_engine::neutrality::SourceWords;
use ifc_schema::Schema;

use crate::relationships::entity_of;
use crate::release::schemas;

/// The classes and relationships of IFC2X3, IFC4 and IFC4X3.
#[derive(Clone, Copy, Debug, Default)]
pub struct IfcWords;

fn declared(name: &str) -> Option<&'static Schema> {
    schemas()
        .into_iter()
        .find(|schema| schema.entity(name).is_some())
}

impl SourceWords for IfcWords {
    fn relationship(&self, name: &str) -> Option<Option<RelationshipKind>> {
        let schema = declared(name)?;
        schema.is_a(name, "IfcRelationship").then(|| {
            RelationshipKind::ALL.into_iter().find(|kind| {
                entity_of(kind.relationship().as_str())
                    .is_ok_and(|entity| entity.eq_ignore_ascii_case(name))
            })
        })
    }

    fn class(&self, name: &str) -> bool {
        declared(name).is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relationships_are_told_with_the_neutral_kind_that_says_the_same() {
        let of = |name: &str| IfcWords.relationship(name);
        assert_eq!(
            of("IfcRelVoidsElement"),
            Some(Some(RelationshipKind::Voids))
        );
        assert_eq!(of("IfcRelNests"), Some(None));
        assert_eq!(of("IfcWall"), None);
        assert_eq!(of("axioval:relationship.voids"), None);
        assert!(IfcWords.class("IfcWall") && IfcWords.class("IfcAlignment"));
        assert!(!IfcWords.class("Wall"));
    }
}
