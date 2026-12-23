//! Time limits of tests held against the time a processor worked (#576).
//!
//! A test that guards a shortcut by how long the work takes fails on a busy
//! machine with the right result where it reads the wall clock: waiting for a
//! core counts. The time a thread or a process had a core does not grow by
//! that. It is read from `/proc` on Linux; elsewhere the wall clock stands in,
//! against [`WALL`] times the limit.
//!
//! A thread's time leaves out what other threads do for it, so work handed to
//! threads is measured as a process of its own.
#![allow(dead_code)]

use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

/// How many times a limit the wall clock may take where it stands in.
const WALL: u32 = 20;

/// The unit of the kernel's times: 100 a second for every program, whatever
/// the kernel itself counts in.
const TICK: Duration = Duration::from_millis(10);

/// Time spent working, or passed on the wall clock where only that is known.
#[derive(Clone, Copy, Debug)]
pub enum Spent {
    Working(Duration),
    Passed(Duration),
}

impl Spent {
    /// Fails where more than `limit` was spent.
    #[track_caller]
    pub fn assert_within(self, limit: Duration) {
        match self {
            Self::Working(time) => assert!(time < limit, "worked {time:?}, not within {limit:?}"),
            Self::Passed(time) => {
                assert!(
                    time < limit * WALL,
                    "took {time:?} by the wall clock, not within {limit:?}"
                );
            }
        }
    }
}

/// The state and the time worked, in user code and in the kernel's, of the
/// thread or process whose `stat` file is `path`; `None` where there is none.
fn stat(path: &str) -> Option<(char, Duration)> {
    let text = std::fs::read_to_string(path).ok()?;
    // The second field, the name, is in brackets and may hold any character.
    let mut fields = text.rsplit_once(')')?.1.split_whitespace();
    let state = fields.next()?.chars().next()?;
    // The state is the third field; the times are the 14th and the 15th.
    let mut times = fields.skip(10).map(|ticks| ticks.parse::<u32>().ok());
    let ticks = times.next()?? + times.next()??;
    Some((state, TICK * ticks))
}

/// The work of the current thread from here on.
pub struct Work {
    before: Option<Duration>,
    started: Instant,
}

impl Work {
    pub fn started() -> Self {
        Self {
            before: Self::now(),
            started: Instant::now(),
        }
    }

    fn now() -> Option<Duration> {
        stat("/proc/thread-self/stat").map(|(_, time)| time)
    }

    pub fn spent(&self) -> Spent {
        match (self.before, Self::now()) {
            (Some(before), Some(now)) => Spent::Working(now.saturating_sub(before)),
            _ => Spent::Passed(self.started.elapsed()),
        }
    }
}

/// Runs `command` to its end as [`Command::output`] does: its output and what
/// all its threads worked together.
///
/// The time is read once the process has ended and before it is waited for,
/// while the kernel still keeps its `stat`. The times of a test's children
/// together would count those of the tests beside it too.
pub fn output(command: &mut Command) -> (Output, Spent) {
    let started = Instant::now();
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let (mut stdout, mut stderr) = (child.stdout.take().unwrap(), child.stderr.take().unwrap());
    let read = |pipe: &mut dyn std::io::Read| {
        let mut bytes = Vec::new();
        pipe.read_to_end(&mut bytes).unwrap();
        bytes
    };
    let (out, err) = std::thread::scope(|scope| {
        let err = scope.spawn(|| read(&mut stderr));
        (read(&mut stdout), err.join().unwrap())
    });
    // Its output is closed, so it ends now if it has not.
    let path = format!("/proc/{}/stat", child.id());
    let worked = loop {
        match stat(&path) {
            Some(('Z' | 'X', time)) => break Some(time),
            Some(_) => std::thread::sleep(Duration::from_millis(1)),
            None => break None,
        }
    };
    let output = Output {
        status: child.wait().unwrap(),
        stdout: out,
        stderr: err,
    };
    let spent = worked.map_or_else(|| Spent::Passed(started.elapsed()), Spent::Working);
    (output, spent)
}

#[test]
fn only_work_is_counted() {
    fn busy() {
        let until = Instant::now() + Duration::from_secs(20);
        let work = Work::started();
        while Instant::now() < until {
            if !matches!(work.spent(), Spent::Working(time) if time < Duration::from_millis(100)) {
                break;
            }
        }
    }
    if !cfg!(target_os = "linux") {
        return;
    }
    let work = Work::started();
    std::thread::sleep(Duration::from_millis(200));
    work.spent().assert_within(Duration::from_millis(50));
    busy();
    let Spent::Working(time) = work.spent() else {
        panic!("{:?}", work.spent());
    };
    assert!(time >= Duration::from_millis(100), "{time:?}");
    // A child's, its output whole and its status its own.
    let (output, spent) = output(Command::new("sh").args([
        "-c",
        "sleep 0.2; i=0; while [ $i -lt 100000 ]; do i=$((i+1)); done; echo out; echo err >&2; exit 3",
    ]));
    assert_eq!(output.status.code(), Some(3));
    assert_eq!(
        (&*output.stdout, &*output.stderr),
        (&b"out\n"[..], &b"err\n"[..])
    );
    assert!(
        matches!(spent, Spent::Working(time) if time > Duration::ZERO),
        "{spent:?}"
    );
}
