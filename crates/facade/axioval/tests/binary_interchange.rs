//! The facade's `binary` feature: what it reads and writes are the facade's
//! own `axioval-ir` types.
#![cfg(feature = "binary")]
#![allow(missing_docs)]

use axioval::binary::Contents;
use axioval::ir::Report;

#[test]
fn a_report_reads_back_as_the_facades_own_type() {
    let report: Report = Report::default();
    let contents = Contents {
        report: Some(report.clone()),
        ..Contents::default()
    };
    let back = Contents::from_bytes(&contents.to_bytes().unwrap()).unwrap();
    assert_eq!(back.report, Some(report));
}
