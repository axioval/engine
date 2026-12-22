//! Size and time of the binary format against JSON: a report of 30,000
//! outcomes and a mesh of 1,000,000 triangles.
//!
//! `cargo bench -p axioval-binary` prints both; with `AXIOVAL_BENCH_OUT`
//! naming a directory the files are written there, to compress them.
#![allow(missing_docs)]
#![expect(
    clippy::manual_assert_eq,
    reason = "a million numbers are not to be printed"
)]

use std::time::{Duration, Instant};

use axioval_binary::{Container, Contents, Exactness, Kind, Mesh, cbor};
use axioval_ir::{
    Evidence, Finding, NotEvaluated, NotEvaluatedReason, Object, ObjectId, Project, Report, RuleId,
    Severity, SourceId,
};

const OUTCOMES: usize = 30_000;
/// Quads per side of the surface: twice their square is the triangles.
const SIDE: u32 = 708;

fn object(number: usize) -> ObjectId {
    let source = SourceId::new("ifc-step", "building-architecture.ifc").unwrap();
    ObjectId::new(source, format!("#{number}")).unwrap()
}

/// Half findings, half not evaluated, over forty rules; the texts are as
/// long as those of the recorded public reports.
fn report() -> Report {
    let digest = "2c17ecad2b0fbd3335420ee42ba48963b5a395294e86bcdcfc786ee559f9a344";
    let mut report = Report::default();
    for n in 0..OUTCOMES {
        let rule_id = RuleId::new(format!("clearance-rule-{}", n % 40)).unwrap();
        let subject = object(100 + n);
        if n % 2 == 0 {
            let width = f64::from(u32::try_from(n).unwrap()) / 7e4;
            let evidence = [n, n + 1].map(|n| {
                let locator = format!("ifc:sha256:{digest}:relationship:#{n}");
                Evidence::exact(subject.source.clone(), locator)
            });
            let message = format!("clear width is {width} m; required at least 0.9 m");
            report.findings.push(
                Finding::new(rule_id, subject, Severity::Error, message)
                    .with_related([object(n)])
                    .with_evidence(evidence),
            );
        } else {
            report.not_evaluated.push(NotEvaluated {
                rule_id,
                scope: subject.into(),
                reason: NotEvaluatedReason::IncompleteEvidence,
                message: format!("the body of #{n} has no certified distance to its neighbour"),
                location: None,
                explanation: None,
                wording: None,
            });
        }
    }
    let objects = (0..OUTCOMES + 200).map(|n| Object::new(object(n), "wall"));
    let project = Project::new(objects.collect()).unwrap();
    report.identify_findings(&project, "none").unwrap();
    report
}

/// A curved surface: coordinates with every bit used.
fn mesh() -> Mesh {
    let place = |n: u32| f64::from(n) / 97.0;
    let row = SIDE + 1;
    Mesh {
        object: object(1),
        exactness: Exactness::Within {
            deviation_metres: 0.001,
        },
        origin: [0.0; 3],
        colour: None,
        positions: (0..row * row)
            .map(|n| (place(n % row), place(n / row)))
            .map(|(x, y)| [x, y, (x * 1.3).sin() * (y * 0.7).cos()])
            .collect(),
        triangles: (0..SIDE * SIDE)
            .map(|n| n / SIDE * row + n % SIDE)
            .flat_map(|a| [[a, a + 1, a + row], [a + 1, a + row + 1, a + row]])
            .collect(),
    }
}

/// The best of five runs.
fn timed<T>(mut run: impl FnMut() -> T) -> (T, Duration) {
    let mut best = Duration::MAX;
    let mut last = None;
    for _ in 0..5 {
        let start = Instant::now();
        last = Some(run());
        best = best.min(start.elapsed());
    }
    (last.unwrap(), best)
}

fn line(what: &str, bytes: &[u8], write: Duration, read: Duration) {
    println!(
        "{what:<24} {:>12} bytes  write {:>8.2} ms  read {:>8.2} ms",
        bytes.len(),
        write.as_secs_f64() * 1e3,
        read.as_secs_f64() * 1e3
    );
    if let Some(directory) = std::env::var_os("AXIOVAL_BENCH_OUT") {
        let path = std::path::Path::new(&directory).join(what.replace([' ', ','], "-"));
        std::fs::write(path, bytes).unwrap();
    }
}

type Arrays = (Vec<[f64; 3]>, Vec<[u32; 3]>);

fn main() {
    let report = report();
    let contents = Contents {
        report: Some(report.clone()),
        ..Contents::default()
    };
    let (pretty, write) = timed(|| serde_json::to_vec_pretty(&report).unwrap());
    let (back, read) = timed(|| serde_json::from_slice::<Report>(&pretty).unwrap());
    assert!(back == report);
    line("report, JSON", &pretty, write, read);
    let (compact, write) = timed(|| serde_json::to_vec(&report).unwrap());
    let (_, read) = timed(|| serde_json::from_slice::<Report>(&compact).unwrap());
    line("report, compact JSON", &compact, write, read);
    let (binary, write) = timed(|| contents.to_bytes().unwrap());
    let (back, read) = timed(|| Contents::from_bytes(&binary).unwrap());
    assert!(back == contents);
    line("report, binary", &binary, write, read);
    let (_, unchecked) = timed(|| {
        let container = Container::read(&binary).unwrap();
        let section = container.section(Kind::Report, 0).unwrap();
        cbor::from_slice::<Report>(&container.bytes(section).unwrap()).unwrap()
    });
    println!(
        "{:<24} {:.2} ms",
        "read, loss not checked",
        unchecked.as_secs_f64() * 1e3
    );
    let (_, summary) = timed(|| Container::read(&binary).unwrap().summary().unwrap());
    println!(
        "{:<24} {:.3} ms",
        "its summary alone",
        summary.as_secs_f64() * 1e3
    );

    let mesh = mesh();
    println!(
        "{} triangles, {} vertices",
        mesh.triangles.len(),
        mesh.positions.len()
    );
    let (json, write) = timed(|| serde_json::to_vec(&(&mesh.positions, &mesh.triangles)).unwrap());
    let (back, read) = timed(|| serde_json::from_slice::<Arrays>(&json).unwrap());
    assert!(back.0 == mesh.positions);
    line("mesh, compact JSON", &json, write, read);
    let contents = Contents {
        meshes: vec![mesh],
        ..Contents::default()
    };
    let (binary, write) = timed(|| contents.to_bytes().unwrap());
    let (back, read) = timed(|| Contents::from_bytes(&binary).unwrap());
    assert!(back == contents);
    line("mesh, binary", &binary, write, read);
    let ((), open) = timed(|| {
        let container = Container::read(&binary).unwrap();
        container.verify().unwrap();
    });
    println!(
        "{:<24} {:.3} ms",
        "checked, used in place",
        open.as_secs_f64() * 1e3
    );
}
