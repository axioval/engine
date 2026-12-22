//! Per-phase timings on stderr (`check --timings`).
//!
//! Each phase is printed as soon as it ends, so a run stopped by a time
//! limit still says where its time went. Timings never reach the result:
//! the result of a run with `--timings` is the result of one without. How
//! the run reused its derivations is `--stats`' ([`crate::stats`]).

use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::ThreadId;
use std::time::{Duration, Instant};

use axioval::engine::memory::Size;
use axioval::engine::progress::SubjectObserver;
use axioval::engine::{MemoryBudget, RuleObserver, RuleProgress};
use axioval::ir::{ObjectId, RuleId};

/// Times consecutive phases; silent unless enabled.
#[derive(Debug)]
pub struct Stopwatch {
    /// When the stopwatch and the current phase began; `None` when timings
    /// are off.
    times: Option<(Instant, Instant)>,
    /// How often the rules were run.
    runs: u32,
}

impl Stopwatch {
    /// A stopwatch started now, printing only when `on`.
    pub fn new(on: bool) -> Self {
        Self {
            times: on.then(|| (Instant::now(), Instant::now())),
            runs: 0,
        }
    }

    /// Whether timings are printed.
    pub fn is_on(&self) -> bool {
        self.times.is_some()
    }

    /// Ends the phase `name` (begun at the previous lap) and starts the next.
    pub fn lap(&mut self, name: &str) {
        if let Some((_, last)) = self.times.as_mut() {
            print_phase(name, last.elapsed().as_secs_f64());
            *last = Instant::now();
        }
    }

    /// Ends the phase of a run of all rules, counting it.
    pub fn ran(&mut self) {
        self.runs += 1;
        self.lap("run (all rules)");
    }

    /// Ends the last phase, `name`, and prints the time since the start and
    /// how often the rules were run: a second run reads and meshes every
    /// model again.
    pub fn finish(&mut self, name: &str) {
        self.lap(name);
        if let Some((start, _)) = self.times {
            print_phase("total", start.elapsed().as_secs_f64());
            eprintln!("runs: {}", self.runs);
        }
    }

    /// Restarts the current phase without printing, after time another
    /// clock has already accounted for.
    pub fn skip(&mut self) {
        if let Some((_, last)) = self.times.as_mut() {
            *last = Instant::now();
        }
    }

    /// Prints how the check's memory budget was used, if timings are on
    /// and there is one: `memory: budget …, at most … admitted at once, the
    /// largest step …, N steps waited, … kept released for them`.
    pub fn memory(&self, budget: Option<&MemoryBudget>) {
        if let (true, Some(budget)) = (self.is_on(), budget) {
            let usage = budget.usage();
            eprintln!(
                "memory: budget {}, at most {} admitted at once, the largest step {}, {} steps \
                 waited, {} kept released for them",
                Size(usage.limit),
                Size(usage.most),
                Size(usage.largest),
                usage.waited,
                Size(usage.reclaimed)
            );
        }
    }

    /// The observers printing each rule's time as `rule <id>` as it
    /// finishes, or `None` when timings are off. Rules evaluated at once
    /// are each timed from their own start.
    ///
    /// A rule running for [`LONG`] prints a line saying which subject it is
    /// on and for how long, and another each time its own time has doubled:
    /// a slow rule names another subject, a stuck one the same. A subject
    /// that took as long prints its time once it is judged.
    pub fn rules(&self) -> Option<(RuleObserver, SubjectObserver)> {
        self.is_on().then(|| {
            let running = Arc::new(Mutex::new(Running::default()));
            watch(&running);
            let of_subjects = Arc::clone(&running);
            let rules: RuleObserver = Arc::new(move |rule, progress| {
                let finished = lock(&running).rule(rule, progress, Instant::now());
                if let Some((name, seconds)) = finished {
                    print_phase(&name, seconds);
                }
            });
            let subjects: SubjectObserver = Arc::new(move |rule, object, progress| {
                let thread = std::thread::current().id();
                let long =
                    lock(&of_subjects).subject(thread, (rule, object), progress, Instant::now());
                if let Some((name, seconds)) = long {
                    print_phase(&name, seconds);
                }
            });
            (rules, subjects)
        })
    }
}

/// How long a rule runs before it says which subject it is on, and how long
/// a subject takes to be named once judged.
const LONG: Duration = Duration::from_secs(10);

/// How often the rules running are looked at.
const EVERY: Duration = Duration::from_secs(1);

/// The rules running now, and the subject each thread is on.
#[derive(Default)]
struct Running {
    /// When each rule started, and how often it was told to be running.
    rules: BTreeMap<RuleId, (Instant, u32)>,
    subjects: HashMap<ThreadId, (RuleId, ObjectId, Instant)>,
}

/// A line to print: a phase's name and its seconds.
type Line = (String, f64);

impl Running {
    fn rule(&mut self, rule: &RuleId, progress: RuleProgress, now: Instant) -> Option<Line> {
        match progress {
            RuleProgress::Started => {
                self.rules.insert(rule.clone(), (now, 0));
                None
            }
            RuleProgress::Finished => {
                let (start, _) = self.rules.remove(rule)?;
                Some((
                    format!("rule {rule}"),
                    now.duration_since(start).as_secs_f64(),
                ))
            }
        }
    }

    fn subject(
        &mut self,
        thread: ThreadId,
        (rule, object): (&RuleId, &ObjectId),
        progress: RuleProgress,
        now: Instant,
    ) -> Option<Line> {
        match progress {
            RuleProgress::Started => {
                self.subjects
                    .insert(thread, (rule.clone(), object.clone(), now));
                None
            }
            RuleProgress::Finished => {
                let (_, _, start) = self.subjects.remove(&thread)?;
                let taken = now.duration_since(start);
                (taken >= LONG).then(|| (format!("rule {rule} on {object}"), taken.as_secs_f64()))
            }
        }
    }

    /// The rules to be told of at `now`: those running for [`LONG`], twice
    /// that, four times that and so on since the last look.
    fn long(&mut self, now: Instant) -> Vec<Line> {
        let mut lines = Vec::new();
        for (rule, (start, told)) in &mut self.rules {
            let running = now.duration_since(*start);
            let mut due = false;
            while LONG
                .checked_mul(1_u32.checked_shl(*told).unwrap_or(u32::MAX))
                .is_some_and(|after| running >= after)
            {
                *told += 1;
                due = true;
            }
            if !due {
                continue;
            }
            let mut on: Vec<(Duration, &ObjectId)> = self
                .subjects
                .values()
                .filter(|(of, _, _)| of == rule)
                .map(|(_, object, since)| (now.duration_since(*since), object))
                .collect();
            // The one it has been on for longest first.
            on.sort_by(|a, b| b.cmp(a));
            let mut name = format!("rule {rule} still running");
            if let Some((since, object)) = on.first() {
                let _ = write!(name, ", on {object} for {:.3} s", since.as_secs_f64());
            }
            if on.len() > 1 {
                let _ = write!(name, " and {} more", on.len() - 1);
            }
            lines.push((name, running.as_secs_f64()));
        }
        lines
    }
}

fn lock(running: &Mutex<Running>) -> MutexGuard<'_, Running> {
    running.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Prints the rules running long until the observers are dropped. Without a
/// thread to spare for it they are only timed.
fn watch(running: &Arc<Mutex<Running>>) {
    let running = Arc::downgrade(running);
    let _ = std::thread::Builder::new()
        .name("axioval-timings".into())
        .spawn(move || {
            loop {
                std::thread::sleep(EVERY);
                let Some(running) = running.upgrade() else {
                    return;
                };
                let lines = lock(&running).long(Instant::now());
                for (name, seconds) in lines {
                    print_phase(&name, seconds);
                }
            }
        });
}

/// One line per phase: `timing: <seconds> s <phase>`.
fn print_phase(name: &str, seconds: f64) {
    eprintln!("timing: {seconds:>10.3} s {name}");
}

#[cfg(test)]
mod tests {
    use axioval::ir::SourceId;

    use super::*;

    fn id(local: &str) -> ObjectId {
        ObjectId::new(SourceId::new("ifc-step", "m.ifc").unwrap(), local).unwrap()
    }

    fn names(lines: Vec<Line>) -> Vec<String> {
        lines.into_iter().map(|(name, _)| name).collect()
    }

    #[test]
    fn a_long_rule_names_the_subject_it_is_on_each_time_its_time_doubles() {
        let start = Instant::now();
        let at = |seconds: u64| start + Duration::from_secs(seconds);
        let rule = RuleId::new("exits").unwrap();
        let thread = std::thread::current().id();
        let other = std::thread::spawn(|| std::thread::current().id())
            .join()
            .unwrap();
        let mut running = Running::default();
        assert_eq!(running.rule(&rule, RuleProgress::Started, at(0)), None);
        // Reading what the whole rule needs, on no subject yet.
        assert!(running.long(at(9)).is_empty());
        assert_eq!(names(running.long(at(10))), ["rule exits still running"]);
        let started = RuleProgress::Started;
        let _ = running.subject(thread, (&rule, &id("#1")), started, at(12));
        assert!(running.long(at(19)).is_empty());
        assert_eq!(
            names(running.long(at(20))),
            ["rule exits still running, on ifc-step:m.ifc/#1 for 8.000 s"]
        );
        let _ = running.subject(other, (&rule, &id("#2")), started, at(30));
        assert!(running.long(at(39)).is_empty());
        // Looked at late, it is told of once.
        assert_eq!(
            names(running.long(at(95))),
            ["rule exits still running, on ifc-step:m.ifc/#1 for 83.000 s and 1 more"]
        );
        assert!(running.long(at(100)).is_empty());
        // A subject that took long is named with its time, another is not.
        let finished = RuleProgress::Finished;
        assert_eq!(
            running.subject(thread, (&rule, &id("#1")), finished, at(102)),
            Some(("rule exits on ifc-step:m.ifc/#1".to_owned(), 90.0))
        );
        let _ = running.subject(thread, (&rule, &id("#3")), started, at(102));
        assert_eq!(
            running.subject(thread, (&rule, &id("#3")), finished, at(103)),
            None
        );
        assert_eq!(
            running.rule(&rule, finished, at(110)),
            Some(("rule exits".to_owned(), 110.0))
        );
        assert!(running.long(at(1_000)).is_empty());
    }
}
