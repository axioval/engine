//! Which outcomes were left open for a fact about the model data.

use std::collections::BTreeSet;

use axioval_engine::SourceSnapshot;
use axioval_ir::ObjectId;
use axioval_ir::causes::Blame;

use crate::{ModelData, OPEN_SURFACE, model_data_code};

/// A body has no volume because its faces do not close.
const OPEN_VOLUME: &str = "is an open surface, which encloses no volume";
/// Neither the subject nor the object it meets is a closed solid.
const OPEN_PAIR: &str = "but neither body is a closed solid";
/// An obstacle in a space's band is no closed solid.
const OPEN_OBSTACLE: [&str; 2] = [
    "reaches below the headroom band but is not a closed solid",
    "reaches into the band but is not a closed solid",
];
/// A model's frame differs from the first one's.
const OTHER_FRAME: &str = "` is not in the coordinate system of `";
/// A space boundary is stated narrower than the mesh tolerance.
const NARROW_BOUNDARY: &str = "its stated boundary is narrower than ";

/// Tells the causes ([`axioval_ir::causes::causes`]) that are facts about
/// the model data, for its author to put right, from the others: a product
/// without a shape representation, a face whose boundary crosses itself,
/// openings that remove a whole body, geometry invalid as written, a space
/// boundary narrower than the mesh tolerance, a model in another coordinate
/// system than the one it is checked with, and a body that is no closed
/// solid where every body the outcome rests on is authored open. Anything
/// else is not known for one.
///
/// The causes are read in English, objects included, so they are summed up
/// with their words ([`axioval_ir::causes::Words`]).
#[derive(Clone, Debug, Default)]
pub struct ModelDataCauses {
    /// The objects whose faces, as authored, do not close.
    open: BTreeSet<ObjectId>,
}

impl ModelDataCauses {
    /// With what the bridge found about the models of `snapshots`
    /// ([`crate::GeometryReport::model_data`]).
    pub fn new<'a>(
        found: &[ModelData],
        snapshots: impl IntoIterator<Item = &'a SourceSnapshot>,
    ) -> Self {
        let mut open = BTreeSet::new();
        for snapshot in snapshots {
            let prefix = format!("ifc:{}:open-surface:", snapshot.fingerprint());
            open.extend(
                found
                    .iter()
                    .filter(|note| note.code == OPEN_SURFACE)
                    .filter_map(|note| note.locator.strip_prefix(&prefix))
                    .filter_map(|local| ObjectId::new(snapshot.source().clone(), local).ok()),
            );
        }
        Self { open }
    }

    /// Whether the cause is a fact about the model data.
    #[must_use]
    pub fn explain(&self, blame: &Blame<'_>) -> bool {
        let cause = blame.cause;
        let named_are_open = || {
            !blame.objects.is_empty() && blame.objects.iter().all(|body| self.open.contains(*body))
        };
        // A reason is known with what passes it on: `mesh compilation
        // refused: ...`.
        let known = |message: &String| model_data_code(message).is_some();
        if blame.messages.iter().any(known)
            || cause.starts_with(NARROW_BOUNDARY)
            || (cause.starts_with('`') && cause.contains(OTHER_FRAME))
        {
            true
        } else if cause.contains(OPEN_PAIR) {
            // Two bodies: one named, one the outcome is about.
            let subject = blame.outcome.scope.object();
            named_are_open() && subject.is_some_and(|body| self.open.contains(body))
        } else if cause.ends_with(OPEN_VOLUME)
            || OPEN_OBSTACLE.iter().any(|known| cause.contains(known))
        {
            named_are_open()
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axioval_ir::{NotEvaluated, NotEvaluatedReason, RuleId, SourceId};

    #[test]
    fn an_open_body_is_model_data_only_where_it_is_authored_open() {
        let source = SourceId::new("ifc-step", "m.ifc").unwrap();
        let object = |local: &str| ObjectId::new(source.clone(), local).unwrap();
        let snapshot = SourceSnapshot::try_new(source.clone(), "f", "f").unwrap();
        let note = |code, local: &str| ModelData {
            code,
            message: String::new(),
            locator: format!("ifc:f:open-surface:{local}"),
        };
        let known = ModelDataCauses::new(
            &[
                note(OPEN_SURFACE, "#1"),
                note(OPEN_SURFACE, "#2"),
                note(crate::VOIDED_BODY, "#3"),
            ],
            [&snapshot],
        );
        let [one, two, three] = ["#1", "#2", "#3"].map(object);
        let explained = |about: &ObjectId, cause: &str, objects: &[&ObjectId]| {
            let outcome = NotEvaluated {
                rule_id: RuleId::new("r").unwrap(),
                scope: about.clone().into(),
                reason: NotEvaluatedReason::IncompleteEvidence,
                message: String::new(),
                location: None,
                explanation: None,
                wording: None,
            };
            known.explain(&Blame {
                outcome: &outcome,
                cause,
                messages: &["the count is unavailable".to_owned(), cause.to_owned()],
                objects: objects.iter().copied().collect(),
            })
        };
        assert!(explained(&three, "no shape representation", &[]));
        assert!(!explained(&three, "no body representation", &[]));
        // The kernel's own words are known by what the bridge says before.
        let ring = "authored polygon face 0 cannot be triangulated: its rings do not bound a region: profile outer ring intersects itself";
        let refused = format!("mesh compilation refused: invalid geometry input: {ring}");
        assert!(explained(&three, &refused, &[]));
        assert!(!explained(&three, ring, &[]));
        let moved = "`ifc-step:b.ifc` is not in the coordinate system of `ifc-step:a.ifc` (world frame moved by 1 m)";
        assert!(explained(&three, moved, &[]));
        assert!(!explained(
            &three,
            &moved.replace("not in", "not known to be in"),
            &[]
        ));
        assert!(explained(&three, OPEN_VOLUME, &[&one]));
        assert!(!explained(&one, OPEN_VOLUME, &[&three]));
        assert!(!explained(&one, OPEN_VOLUME, &[]));
        let pair = "surfaces meet it, but neither body is a closed solid, so touching";
        assert!(explained(&one, pair, &[&two]));
        assert!(!explained(&three, pair, &[&two]));
        let band = "it reaches into the band but is not a closed solid, so";
        assert!(explained(&three, band, &[&two]));
        assert!(!explained(&one, band, &[&two, &three]));
    }
}
