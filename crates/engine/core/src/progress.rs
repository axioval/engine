//! Which subject a rule is on, told to a host while the rule runs
//! ([`crate::Runtime::with_subject_observer`], #515).
//!
//! The runtime enters the observer on the thread evaluating a rule, and
//! [`crate::Parallelism::map_ordered`] on the workers judging its subjects.
//! What judges or measures an object says so with [`subject`]; only the
//! outermost object counts, so a counterpart measured for a subject is not
//! told as one. Without an observer nothing is told and nothing is copied.

use std::cell::RefCell;
use std::sync::Arc;

use axioval_ir::{ObjectId, RuleId};

use crate::RuleProgress;

/// A host's observer of the subjects rules are on
/// ([`crate::Runtime::with_subject_observer`]), such as one telling a slow
/// rule from a stuck one. It sees ids only, never outcomes, and cannot change
/// a report. It is called on the thread the subject is judged on, at its
/// start and its finish; one subject may start and finish several times, its
/// values being read before it is judged.
pub type SubjectObserver = Arc<dyn Fn(&RuleId, &ObjectId, RuleProgress) + Send + Sync>;

/// The rule a thread evaluates and who is told of its subjects.
#[derive(Clone)]
pub(crate) struct Watch {
    observer: SubjectObserver,
    rule: RuleId,
    /// Whether a subject is being judged already.
    busy: bool,
}

thread_local! {
    static WATCH: RefCell<Option<Watch>> = const { RefCell::new(None) };
}

/// Puts back the watch it replaced when dropped.
pub(crate) struct Entered(Option<Watch>);

impl Drop for Entered {
    fn drop(&mut self) {
        let outer = self.0.take();
        WATCH.with(|watch| *watch.borrow_mut() = outer);
    }
}

/// Makes `watch` the calling thread's until the guard is dropped.
pub(crate) fn enter(watch: Option<Watch>) -> Entered {
    Entered(WATCH.with(|current| std::mem::replace(&mut *current.borrow_mut(), watch)))
}

/// Tells `observer`, if any, of `rule`'s subjects on this thread until the
/// guard is dropped.
pub(crate) fn rule(observer: Option<&SubjectObserver>, rule: &RuleId) -> Entered {
    enter(observer.map(|observer| Watch {
        observer: Arc::clone(observer),
        rule: rule.clone(),
        busy: false,
    }))
}

/// The calling thread's watch, for a worker it starts.
pub(crate) fn current() -> Option<Watch> {
    WATCH.with(|watch| watch.borrow().clone())
}

/// A subject being judged, told finished when dropped.
#[must_use = "the subject is told finished when this is dropped"]
pub struct Subject(Option<(Watch, ObjectId)>);

/// Tells the rule's observer, if there is one, that the rule is on `object`
/// until the guard is dropped. Within another subject it tells nothing.
pub fn subject(object: &ObjectId) -> Subject {
    let watch = WATCH.with(|watch| {
        let mut watch = watch.borrow_mut();
        let watch = watch.as_mut().filter(|watch| !watch.busy)?;
        watch.busy = true;
        Some(watch.clone())
    });
    Subject(watch.map(|watch| {
        (watch.observer)(&watch.rule, object, RuleProgress::Started);
        (watch, object.clone())
    }))
}

impl Drop for Subject {
    fn drop(&mut self) {
        let Some((told, object)) = self.0.take() else {
            return;
        };
        WATCH.with(|watch| {
            if let Some(watch) = watch.borrow_mut().as_mut() {
                watch.busy = false;
            }
        });
        (told.observer)(&told.rule, &object, RuleProgress::Finished);
    }
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroUsize;
    use std::sync::Mutex;

    use axioval_ir::SourceId;

    use super::*;
    use crate::Parallelism;

    fn id(local: &str) -> ObjectId {
        ObjectId::new(SourceId::new("cad", "m").unwrap(), local).unwrap()
    }

    type Log = Arc<Mutex<Vec<(String, RuleProgress)>>>;

    fn logging() -> (SubjectObserver, Log) {
        let log = Log::default();
        let told = Arc::clone(&log);
        let observer: SubjectObserver = Arc::new(move |rule, object, progress| {
            let told_of = format!("{rule} {}", object.local_id);
            told.lock().unwrap().push((told_of, progress));
        });
        (observer, log)
    }

    #[test]
    fn only_the_outermost_object_of_a_watched_rule_is_told() {
        let (observer, log) = logging();
        // No rule is watched.
        drop(subject(&id("before")));
        {
            let _rule = rule(Some(&observer), &RuleId::new("r").unwrap());
            {
                let _subject = subject(&id("a"));
                drop(subject(&id("counterpart")));
            }
            drop(subject(&id("b")));
        }
        drop(subject(&id("after")));
        let seen = |name: &str, progress| (name.to_owned(), progress);
        assert_eq!(
            *log.lock().unwrap(),
            [
                seen("r a", RuleProgress::Started),
                seen("r a", RuleProgress::Finished),
                seen("r b", RuleProgress::Started),
                seen("r b", RuleProgress::Finished),
            ]
        );
    }

    /// Workers tell of the subjects they judge, and of nothing while the
    /// thread that started them is on a subject.
    #[test]
    fn workers_tell_of_their_subjects_too() {
        let (observer, log) = logging();
        let _rule = rule(Some(&observer), &RuleId::new("r").unwrap());
        let parallel = Parallelism::new(NonZeroUsize::new(4).unwrap());
        let objects: Vec<ObjectId> = (0..32).map(|index| id(&index.to_string())).collect();
        parallel.map_ordered(&objects, |object| drop(subject(object)));
        assert_eq!(log.lock().unwrap().len(), 64);
        let _subject = subject(&id("a"));
        parallel.map_ordered(&objects, |object| drop(subject(object)));
        assert_eq!(log.lock().unwrap().len(), 65);
    }
}
