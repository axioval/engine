//! The words of city models, for telling where a rule names one
//! ([`axioval_engine::neutrality`]).

use axioval_engine::RelationshipKind;
use axioval_engine::neutrality::SourceWords;

/// The types of city objects, and their one relationship.
#[derive(Clone, Copy, Debug, Default)]
pub struct CityWords;

impl SourceWords for CityWords {
    fn relationship(&self, name: &str) -> Option<Option<RelationshipKind>> {
        (name == crate::CHILDREN).then_some(Some(RelationshipKind::Aggregation))
    }

    fn class(&self, name: &str) -> bool {
        crate::kinds::is_class(name)
    }
}
