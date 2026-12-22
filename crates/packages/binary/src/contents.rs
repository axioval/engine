//! Everything a file holds, typed.

use std::borrow::Cow;
use std::collections::BTreeMap;

use axioval_ir::{
    DefinitionPackage, NotEvaluatedReason, Report, ReportTable, RuleSetPackage, Severity,
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};

use crate::container::{Part, SKIPPABLE, write};
use crate::mesh::check_order;
use crate::{Container, Error, Kind, Mesh, Section, Source};

/// The member of a check result that is its report.
const REPORT: &str = "report";

/// Everything one file holds.
///
/// [`Contents::to_bytes`] writes it and [`Contents::from_bytes`] reads the
/// same back: equal contents are equal bytes, and a file that reads writes
/// back unchanged, but for a member some other writer left out although its
/// contract states a default for it, which is then written.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Contents {
    /// Definition packages, in the order given.
    pub definitions: Vec<DefinitionPackage>,
    /// Rulesets, in the order given.
    pub rulesets: Vec<RuleSetPackage>,
    /// A report.
    pub report: Option<Report>,
    /// What a check recorded beside its report; needs one.
    pub check: Option<CheckRecord>,
    /// Report tables that travel without a report, such as a takeoff.
    pub tables: Option<Vec<ReportTable>>,
    /// Meshes, in order of object, each object once.
    pub meshes: Vec<Mesh>,
    /// Sections of kinds a newer minor version added and marked as safe to
    /// pass over: kept, and written back as they are.
    pub unknown: Vec<UnknownSection>,
}

/// A section this version does not know.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnknownSection {
    /// Its kind.
    pub kind: u32,
    /// Its bytes.
    pub bytes: Vec<u8>,
}

/// The members of a check result other than its report, as the program that
/// ran the check states them (`axioval check --report` writes such a result
/// as JSON): integrity records, the objects named, how bodies were meshed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckRecord(Vec<u8>);

impl CheckRecord {
    /// The record as `T`, every member kept.
    ///
    /// # Errors
    ///
    /// When `T` does not keep a member.
    pub fn read<T: Serialize + DeserializeOwned>(&self) -> Result<T, Error> {
        axioval_cbor::from_slice_exact(&self.0, axioval_cbor::Limits::default())
            .map_err(|error| Error::Contents(format!("the check record: {error}")))
    }
}

/// How many outcomes there are of each kind.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OutcomeCounts {
    /// Findings.
    pub findings: u64,
    /// Outcomes that were not evaluated.
    pub not_evaluated: u64,
}

/// The counts of a report, to show before or without reading it.
///
/// A reader of the whole file holds them to the report; one reading the
/// summary alone trusts the writer.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Summary {
    /// All outcomes.
    pub outcomes: OutcomeCounts,
    /// Findings by severity, for each there is.
    pub severities: BTreeMap<Severity, u64>,
    /// Not-evaluated outcomes by reason, for each there is.
    pub reasons: BTreeMap<NotEvaluatedReason, u64>,
    /// Outcomes by rule, for every rule with an outcome or a rule summary.
    pub rules: BTreeMap<String, OutcomeCounts>,
    /// The report's tables.
    pub tables: u64,
}

impl Summary {
    /// The counts of `report`.
    #[must_use]
    pub fn of(report: &Report) -> Self {
        let mut summary = Self {
            tables: report.tables.len() as u64,
            ..Self::default()
        };
        for rule in &report.rules {
            summary.rules.entry(rule.rule_id.to_string()).or_default();
        }
        for finding in &report.findings {
            summary.outcomes.findings += 1;
            *summary
                .severities
                .entry(finding.severity.clone())
                .or_default() += 1;
            let rule = summary.rules.entry(finding.rule_id.to_string());
            rule.or_default().findings += 1;
        }
        for outcome in &report.not_evaluated {
            summary.outcomes.not_evaluated += 1;
            *summary.reasons.entry(outcome.reason.clone()).or_default() += 1;
            let rule = summary.rules.entry(outcome.rule_id.to_string());
            rule.or_default().not_evaluated += 1;
        }
        summary
    }
}

fn encoded<T: Serialize + ?Sized>(value: &T, what: &str) -> Result<Cow<'static, [u8]>, Error> {
    axioval_cbor::to_vec(value)
        .map(Cow::Owned)
        .map_err(Error::writing(what))
}

/// The parts of a file in order.
#[derive(Default)]
struct Parts<'a>(Vec<Part<'a>>);

impl<'a> Parts<'a> {
    fn push(&mut self, kind: u32, flags: u32, bytes: impl Into<Cow<'a, [u8]>>) {
        let ordinal = match self.0.last() {
            Some(last) if last.kind == kind => last.ordinal + 1,
            _ => 0,
        };
        self.0.push(Part {
            kind,
            ordinal,
            flags,
            bytes: bytes.into(),
        });
    }
}

impl Contents {
    /// The contents of a whole check result: `result` is a map with a member
    /// `report`, as `axioval check --report` writes it.
    ///
    /// # Errors
    ///
    /// When `result` cannot be written as CBOR or has no report.
    pub fn of_result(result: &impl Serialize) -> Result<Self, Error> {
        let limits = axioval_cbor::Limits {
            max_items: usize::MAX,
            ..axioval_cbor::Limits::default()
        };
        let what = "the check result";
        let bytes = axioval_cbor::to_vec(result).map_err(Error::writing(what))?;
        let (rest, report) = axioval_cbor::split_member(&bytes, REPORT, limits)
            .map_err(Error::writing(what))?
            .ok_or_else(|| Error::Contents("the check result has no report".into()))?;
        let report =
            axioval_cbor::from_slice_exact(report, limits).map_err(Error::writing(what))?;
        Ok(Self {
            report: Some(report),
            check: Some(CheckRecord(rest)),
            ..Self::default()
        })
    }

    /// The file holding the contents.
    ///
    /// # Errors
    ///
    /// When they contradict each other (a check record without a report,
    /// meshes out of order, a triangle naming no vertex) or hold a number
    /// that is not finite, or an unknown section of a known kind.
    pub fn to_bytes(&self) -> Result<Vec<u8>, Error> {
        let mut parts = Parts::default();
        if let Some(report) = &self.report {
            let summary = encoded(&Summary::of(report), "the summary")?;
            parts.push(Kind::Summary as u32, 0, summary);
            parts.push(Kind::Report as u32, 0, encoded(report, "the report")?);
        }
        if let Some(CheckRecord(record)) = &self.check {
            if self.report.is_none() {
                return Err(Error::Contents("a check record needs its report".into()));
            }
            parts.push(Kind::Check as u32, 0, record);
        }
        for package in &self.definitions {
            let what = format!("the definition package {}", package.package.id);
            parts.push(Kind::Definitions as u32, 0, encoded(package, &what)?);
        }
        for ruleset in &self.rulesets {
            let what = format!("the ruleset {}", ruleset.package.id);
            parts.push(Kind::Ruleset as u32, 0, encoded(ruleset, &what)?);
        }
        if let Some(tables) = &self.tables {
            parts.push(Kind::Tables as u32, 0, encoded(tables, "the tables")?);
        }
        if !self.meshes.is_empty() {
            check_order(self.meshes.iter().map(|mesh| &mesh.object))?;
            let infos = self.meshes.iter().map(Mesh::info);
            let infos = infos.collect::<Result<Vec<_>, _>>()?;
            parts.push(Kind::Meshes as u32, 0, encoded(&infos, "the mesh list")?);
            for mesh in &self.meshes {
                parts.push(Kind::Positions as u32, 0, mesh.position_bytes());
            }
            for mesh in &self.meshes {
                parts.push(Kind::Triangles as u32, 0, mesh.triangle_bytes());
            }
        }
        for section in &self.unknown {
            if Kind::from_code(section.kind).is_some() {
                let kind = section.kind;
                return Err(Error::Contents(format!(
                    "sections of kind {kind} are known"
                )));
            }
            parts.push(section.kind, SKIPPABLE, &section.bytes);
        }
        // Kinds not known are not all numbered above the known ones.
        let mut parts = parts.0;
        parts.sort_by_key(|part| part.kind);
        if parts
            .windows(2)
            .any(|pair| pair[0].kind == pair[1].kind && pair[0].ordinal >= pair[1].ordinal)
        {
            return Err(Error::Contents(
                "unknown sections of one kind are not together".into(),
            ));
        }
        write(&parts)
    }

    /// Reads everything the file `bytes` holds, every byte of it checked.
    ///
    /// # Errors
    ///
    /// When a rule of the format is broken, a document is not what its
    /// contract writes, or holds a member this version does not know, or
    /// when the summary is not the report's.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, Error> {
        Container::read(bytes)?.contents()
    }
}

impl<S: Source> Container<S> {
    /// The CBOR document in `section`, as `T`, every member kept.
    pub(crate) fn document<T: Serialize + DeserializeOwned>(
        &self,
        section: Section,
    ) -> Result<T, Error> {
        axioval_cbor::from_slice_exact(&self.bytes(section)?, self.limits().cbor)
            .map_err(Error::document(section))
    }

    fn single<T: Serialize + DeserializeOwned>(&self, kind: Kind) -> Result<Option<T>, Error> {
        self.section(kind, 0)
            .map(|section| self.document(section))
            .transpose()
    }

    fn several<T: Serialize + DeserializeOwned>(&self, kind: Kind) -> Result<Vec<T>, Error> {
        (0..self.count(kind))
            .filter_map(|ordinal| self.section(kind, ordinal))
            .map(|section| self.document(section))
            .collect()
    }

    /// The counts of the report, read without it.
    ///
    /// # Errors
    ///
    /// When the section is damaged. This and the methods below refuse a
    /// document holding a member this version does not know.
    pub fn summary(&self) -> Result<Option<Summary>, Error> {
        self.single(Kind::Summary)
    }

    /// The report.
    ///
    /// # Errors
    ///
    /// As [`Container::summary`].
    pub fn report(&self) -> Result<Option<Report>, Error> {
        self.single(Kind::Report)
    }

    /// The definition packages.
    ///
    /// # Errors
    ///
    /// As [`Container::summary`].
    pub fn definitions(&self) -> Result<Vec<DefinitionPackage>, Error> {
        self.several(Kind::Definitions)
    }

    /// The rulesets.
    ///
    /// # Errors
    ///
    /// As [`Container::summary`].
    pub fn rulesets(&self) -> Result<Vec<RuleSetPackage>, Error> {
        self.several(Kind::Ruleset)
    }

    /// The tables that travel without a report.
    ///
    /// # Errors
    ///
    /// As [`Container::summary`].
    pub fn tables(&self) -> Result<Option<Vec<ReportTable>>, Error> {
        self.single(Kind::Tables)
    }

    /// The whole check result, report and record joined again, as `T`: what
    /// [`Contents::of_result`] was given. `None` without a check record.
    ///
    /// # Errors
    ///
    /// As [`Container::summary`].
    pub fn result<T: Serialize + DeserializeOwned>(&self) -> Result<Option<T>, Error> {
        let Some(check) = self.section(Kind::Check, 0) else {
            return Ok(None);
        };
        let report = self
            .section(Kind::Report, 0)
            .ok_or_else(|| Error::malformed("the file holds a check record and no report"))?;
        let limits = self.limits().cbor;
        let joined =
            axioval_cbor::join_member(&self.bytes(check)?, REPORT, &self.bytes(report)?, limits)
                .map_err(Error::document(check))?;
        axioval_cbor::from_slice_exact(&joined, limits)
            .map(Some)
            .map_err(Error::document(check))
    }

    /// Everything the file holds, every byte of it checked.
    ///
    /// # Errors
    ///
    /// As [`Contents::from_bytes`].
    pub fn contents(&self) -> Result<Contents, Error> {
        let report = self.report()?;
        if self.summary()? != report.as_ref().map(Summary::of) {
            return Err(Error::malformed("the summary is not the report's"));
        }
        let check = self
            .section(Kind::Check, 0)
            .map(|section| {
                if report.is_none() {
                    return Err(Error::malformed(
                        "the file holds a check record and no report",
                    ));
                }
                let bytes = self.bytes(section)?.into_owned();
                match axioval_cbor::split_member(&bytes, REPORT, self.limits().cbor) {
                    Ok(None) if bytes.first().is_some_and(|byte| byte >> 5 == 5) => {
                        Ok(CheckRecord(bytes))
                    }
                    Ok(_) => Err(Error::malformed(
                        "the check record is not a map without a report",
                    )),
                    Err(error) => Err(Error::document(section)(error)),
                }
            })
            .transpose()?;
        let infos = self.meshes()?;
        let meshes = (0u32..)
            .zip(&infos)
            .map(|(ordinal, info)| self.mesh(ordinal, info))
            .collect::<Result<_, _>>()?;
        let unknown = self
            .sections()
            .iter()
            .filter(|section| Kind::from_code(section.kind).is_none())
            .map(|&section| {
                Ok(UnknownSection {
                    kind: section.kind,
                    bytes: self.bytes(section)?.into_owned(),
                })
            })
            .collect::<Result<_, Error>>()?;
        Ok(Contents {
            definitions: self.definitions()?,
            rulesets: self.rulesets()?,
            report,
            check,
            tables: self.tables()?,
            meshes,
            unknown,
        })
    }
}
