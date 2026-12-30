//! What a rule compared for every object it judged, passes included (#701).
//!
//! A report states a comparison with a finding. A host that shows how the
//! measured values lie around a limit needs those of the objects that pass as
//! well, so it registers [`ObjectComparisons`] in the session of a dry run and
//! takes them after it. A run without the service records nothing and pays
//! nothing, and its report is the same either way.

use std::sync::{Arc, Mutex, PoisonError};

use axioval_ir::{Comparison, ObjectId};
use serde::Serialize;

/// How a rule judged an object.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum JudgedAs {
    /// It meets the rule.
    Passed,
    /// It does not.
    Failed,
    /// It cannot be told.
    NotEvaluated,
}

/// One comparison a rule made for one object, or for one of several places of
/// it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct ObjectComparison {
    /// The rule's id.
    pub rule: String,
    /// The object judged.
    pub object: ObjectId,
    /// What this comparison came to. An exception the rule grants beside it may
    /// still leave the object without a finding.
    pub verdict: JudgedAs,
    /// The value and its limits, as a finding states them. `None` where no
    /// single number was compared, such as where a shape fits: how much larger
    /// it could be was not measured.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub comparison: Option<Comparison>,
    /// The parameters of the rule that are part of what was measured, such as
    /// the diameter of a free circle. With another value of one of them the
    /// object has to be measured again; a limit that is not among them is only
    /// compared with the value.
    pub measured_with: Arc<[String]>,
}

impl ObjectComparison {
    /// A comparison `rule` made for `object`.
    #[must_use]
    pub fn new(
        rule: String,
        object: ObjectId,
        verdict: JudgedAs,
        comparison: Option<Comparison>,
        measured_with: Arc<[String]>,
    ) -> Self {
        Self {
            rule,
            object,
            verdict,
            comparison,
            measured_with,
        }
    }

    /// Whether a limit it was held to is part of what was measured, so that
    /// another limit may come to another value.
    #[must_use]
    pub fn is_limit_measured(&self) -> bool {
        self.comparison.as_ref().is_some_and(|comparison| {
            [&comparison.at_least, &comparison.at_most]
                .into_iter()
                .flatten()
                .filter_map(|limit| limit.parameter.as_deref())
                .any(|limit| self.measured_with.iter().any(|name| name == limit))
        })
    }
}

/// A host service in which built-in checks record what they compared for every
/// object they judged. Clones share what it records.
#[derive(Clone, Debug, Default)]
pub struct ObjectComparisons(Arc<Mutex<Vec<ObjectComparison>>>);

impl ObjectComparisons {
    /// An empty recorder.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Records one comparison.
    pub fn record(&self, comparison: ObjectComparison) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(comparison);
    }

    /// Everything recorded, each once, by rule and object.
    #[must_use]
    pub fn take(&self) -> Vec<ObjectComparison> {
        let mut recorded =
            std::mem::take(&mut *self.0.lock().unwrap_or_else(PoisonError::into_inner));
        recorded.sort();
        recorded.dedup();
        recorded
    }
}
