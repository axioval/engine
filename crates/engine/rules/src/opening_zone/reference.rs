//! The implementation `opening-zone`'s template replaced, kept to hold the
//! template to on generated inputs (`parity-reference` only).

use std::borrow::Cow;
use std::collections::BTreeMap;

use axioval_engine::{
    CapabilityEvaluation, CompiledRule, Deviation, NotEvaluatedReason, ParameterDescriptor,
    RuleCapability, RuleContext,
};
use axioval_ir::{Evidence, Finding, Object, ObjectId};

use super::dimensions::{Applied, Verdict};
use super::face::{Host, ROUNDING};
use super::supports::{Decided, Opening, Supports, SupportsRead};
use super::{
    Clearance, Config, Judge, Placed, Section, list, misses, reaches, stated, stated_clear,
};
use crate::counts::Population;
use crate::level_spacing::metres;
use crate::selection::select_objects;
use crate::support::{Unavailable, finding};

/// `opening-zone` as it was evaluated before it ran as a template.
pub struct OpeningZone;

/// A finding's message and, where it misses a bound, by how far.
type Found = (String, Option<Deviation>);

impl RuleCapability for OpeningZone {
    fn id(&self) -> &'static str {
        super::ID
    }

    fn parameters(&self) -> Vec<ParameterDescriptor> {
        super::parameters()
    }

    fn grades_deviation(&self) -> bool {
        true
    }

    fn evaluate(&self, context: &RuleContext<'_>, rule: &CompiledRule) -> CapabilityEvaluation {
        let config = match Config::parse(rule) {
            Ok(config) => config,
            Err((reason, message)) => {
                return CapabilityEvaluation::not_evaluated(
                    reason,
                    format!("opening-zone: {message}"),
                );
            }
        };
        let (selected, mut evaluation) = select_objects(context, &rule.selector);
        let openings = Population::of(context, &rule.selector);
        let hosts = Population::of(context, config.host_selector);
        let support_population = config
            .supports
            .as_ref()
            .map(|supports| Population::of(context, supports.selector));
        let dimension_selections = super::dimensions::Selections::of(context, &config.dimensions);
        let supports_read = SupportsRead::default();
        let mut judge = Judge {
            once_per_run: false,
            dimensions: &dimension_selections,
            context,
            rule,
            config: &config,
            hosts: &hosts,
            bodies: Cow::Owned(BTreeMap::new()),
            placed: Cow::Owned(BTreeMap::new()),
            supports: support_population
                .as_ref()
                .zip(config.supports.as_ref())
                .map(|(population, config)| {
                    Supports::new(context, config, population, &supports_read)
                }),
        };
        // Every opening that may be selected is placed, so spacing sees the
        // undecided ones too.
        let candidates: Vec<&Object> = context
            .project
            .objects()
            .filter(|object| openings.contains(&object.id))
            .collect();
        for opening in &candidates {
            let placed = judge.place(opening);
            judge.placed.to_mut().insert(opening.id.clone(), placed);
        }
        for opening in selected {
            judge.judge(opening, &openings, &mut evaluation);
        }
        evaluation
    }
}

impl Judge<'_, '_> {
    fn judge(
        &self,
        opening: &Object,
        openings: &Population,
        evaluation: &mut CapabilityEvaluation,
    ) {
        let placements = match self.placed.get(&opening.id) {
            Some(Ok(placements)) => placements,
            Some(Err((reason, message))) => {
                evaluation.push_object_not_evaluated(
                    opening.id.clone(),
                    reason.clone(),
                    message.clone(),
                );
                return;
            }
            None => {
                evaluation.push_object_not_evaluated(
                    opening.id.clone(),
                    NotEvaluatedReason::IncompleteEvidence,
                    "the opening was not placed".to_owned(),
                );
                return;
            }
        };
        for placed in placements {
            match placed {
                Ok(placed) if placed.may_be_small => evaluation.push_object_not_evaluated(
                    opening.id.clone(),
                    NotEvaluatedReason::IncompleteEvidence,
                    placed.small_undecided(),
                ),
                Ok(placed) => self.judge_in(opening, placed, openings, evaluation),
                Err((reason, message)) => evaluation.push_object_not_evaluated(
                    opening.id.clone(),
                    reason.clone(),
                    message.clone(),
                ),
            }
        }
    }

    /// Judges an opening placed in one of its hosts.
    fn judge_in(
        &self,
        opening: &Object,
        placed: &Placed,
        openings: &Population,
        evaluation: &mut CapabilityEvaluation,
    ) {
        // Placing the opening read its host.
        let Some(Ok(host)) = self.bodies.get(&placed.host).cloned() else {
            return;
        };
        let mut findings = Vec::new();
        let (_, length_bounds) = host.axis(self.config.axes.length);
        let (_, height_bounds) = host.axis(self.config.axes.height);
        let (outside_length, outside_height) = Self::beyond(placed);
        let outside: Vec<String> = [
            ("length", outside_length, placed.length, length_bounds),
            ("height", outside_height, placed.height, height_bounds),
        ]
        .into_iter()
        .filter(|(_, out, _, _)| *out)
        .map(|(name, _, extent, bounds)| {
            format!(
                "along its {name} it spans {}, the host {} to {}",
                Placed::spans(extent),
                metres(bounds.0),
                metres(bounds.1)
            )
        })
        .collect();
        let section = placed.section(&host, self.config.axes);
        let mut crosses_outline = false;
        if outside.is_empty() {
            crosses_outline = self
                .crosses_outline(&host, placed, section, &mut findings)
                .unwrap_or_else(|(reason, message)| {
                    evaluation.push_object_not_evaluated(opening.id.clone(), reason, message);
                    true
                });
        } else {
            findings.push((
                format!(
                    "opening lies partly outside its host {}: {}",
                    placed.host.local_id,
                    outside.join("; ")
                ),
                None,
            ));
        }
        if !outside_length
            && !crosses_outline
            && let Err((reason, message)) = self.ends(&host, placed, section, &mut findings)
        {
            evaluation.push_object_not_evaluated(opening.id.clone(), reason, message);
        }
        if !outside_height
            && !crosses_outline
            && let Err((reason, message)) = self.edges(&host, placed, section, &mut findings)
        {
            evaluation.push_object_not_evaluated(opening.id.clone(), reason, message);
        }
        if !outside_height
            && !crosses_outline
            && let Err((reason, message)) = self.far_edges(&host, placed, section, &mut findings)
        {
            evaluation.push_object_not_evaluated(opening.id.clone(), reason, message);
        }
        if !outside_length && !outside_height && !crosses_outline {
            match self.zone_miss(&host, placed, section) {
                Ok(None) => {}
                Ok(Some(miss)) => findings.push((miss.message, Some(miss.deviation))),
                Err((reason, message)) => {
                    evaluation.push_object_not_evaluated(opening.id.clone(), reason, message);
                }
            }
        }
        if !outside_length && !outside_height && !crosses_outline {
            self.dimensions(opening, placed, &host, section, evaluation);
        }
        if let Some(supports) = &self.supports {
            let face = Opening {
                host: &placed.host,
                length: placed.length,
                height: placed.height,
                exact: placed.exact,
            };
            for decided in supports.judge(&face, &host, self.config.axes) {
                match decided {
                    Decided::Pass => {}
                    Decided::Unfound((reason, message)) => {
                        evaluation.push_object_not_evaluated(opening.id.clone(), reason, message);
                    }
                    Decided::Open(message) => evaluation.push_object_not_evaluated(
                        opening.id.clone(),
                        NotEvaluatedReason::IncompleteEvidence,
                        message,
                    ),
                    Decided::Finding((message, evidence, related)) => {
                        let mut cited = placed.evidence.clone();
                        cited.extend(evidence);
                        evaluation
                            .push_finding(self.finding(opening, placed, message, &cited, &related));
                    }
                }
            }
        }
        self.spacing(opening, placed, openings, findings, evaluation);
    }

    /// Within the box that holds a free outline, whether the opening
    /// crosses the outline itself; an error when it may, or when whether it
    /// lies flush on a face of the box or past it cannot be told.
    fn crosses_outline(
        &self,
        host: &Host,
        placed: &Placed,
        section: Section,
        findings: &mut Vec<Found>,
    ) -> Result<bool, Unavailable> {
        if let Some(why) = self.flush_undecided(host, placed) {
            return Err((NotEvaluatedReason::IncompleteEvidence, why));
        }
        let Some(crosses) = Self::crossing(host, section) else {
            return Err((NotEvaluatedReason::IncompleteEvidence, placed.may_cross()));
        };
        if !crosses {
            return Ok(false);
        }
        findings.push((
            format!(
                "opening lies partly outside its host {}: it crosses the edge of the host's \
                 outline",
                placed.host.local_id
            ),
            None,
        ));
        Ok(true)
    }

    /// Judges the distance from the host's ends.
    fn ends(
        &self,
        host: &Host,
        placed: &Placed,
        section: Section,
        findings: &mut Vec<Found>,
    ) -> Result<(), Unavailable> {
        let Some(required) = self.config.end_distance else {
            return Ok(());
        };
        let Some(clear) = self.end_clearance(host, placed, section) else {
            return Ok(());
        };
        if reaches(clear, required) {
            return Ok(());
        }
        if !misses(clear, required) {
            return Err((
                NotEvaluatedReason::IncompleteEvidence,
                format!(
                    "its distance from an end of its host {}'s outline may be under {}: {}",
                    placed.host.local_id,
                    metres(required),
                    placed.bounds()
                ),
            ));
        }
        findings.push((
            format!(
                "opening is {} from an end of its host {}; {} required",
                stated_clear(clear),
                placed.host.local_id,
                metres(required)
            ),
            Some(Deviation::below(required, clear.0, clear.1)),
        ));
        Ok(())
    }

    /// Judges the clearance from the host's edges, or from its flanges.
    fn edges(
        &self,
        host: &Host,
        placed: &Placed,
        section: Section,
        findings: &mut Vec<Found>,
    ) -> Result<(), Unavailable> {
        if self.config.edge_distance.is_none() && !self.config.web {
            return Ok(());
        }
        let required = self.config.edge_distance.unwrap_or(0.0);
        let Some(edge) = self.edge_clearance(host, placed, section)? else {
            return Ok(());
        };
        let Clearance { clear, .. } = edge;
        if reaches(clear, required) {
            return Ok(());
        }
        if !misses(clear, required) {
            return Err((
                NotEvaluatedReason::IncompleteEvidence,
                format!(
                    "its distance from an edge of its host {}'s outline may be under {}: {}",
                    placed.host.local_id,
                    metres(required),
                    placed.bounds()
                ),
            ));
        }
        findings.push((
            format!(
                "opening {} of its host {}; {} clear required",
                edge.words(),
                placed.host.local_id,
                metres(required)
            ),
            Some(Deviation::below(required, clear.0, clear.1)),
        ));
        Ok(())
    }

    /// Judges the largest distance allowed from the host's low and high
    /// edges (or flanges, with `zone` `web`). A distance measured to a free
    /// outline from the box the opening may lie in is a lower bound, which can
    /// find an opening too far but never pass one.
    fn far_edges(
        &self,
        host: &Host,
        placed: &Placed,
        section: Section,
        findings: &mut Vec<Found>,
    ) -> Result<(), Unavailable> {
        let Some((maximum, low, high)) = self.config.edge_maximum else {
            return Ok(());
        };
        let Some(clear) = self.far_clearance(host, placed, section)? else {
            return Ok(());
        };
        let what = if self.config.web {
            ["the lower flange", "the upper flange"]
        } else {
            ["the bottom edge", "the top edge"]
        };
        let mut open = Vec::new();
        for (checked, distance, edge) in [(low, clear[0], what[0]), (high, clear[1], what[1])] {
            if !checked {
                continue;
            }
            // A lower bound over the maximum may be farther still.
            if distance.0 > maximum + ROUNDING {
                findings.push((
                    format!(
                        "opening is {} from {edge} of its host {}; at most {} allowed",
                        stated(distance),
                        placed.host.local_id,
                        metres(maximum)
                    ),
                    Some(Deviation::above(maximum, distance.0, distance.1)),
                ));
            } else if distance.1 > maximum + ROUNDING {
                open.push(edge);
            }
        }
        if open.is_empty() {
            return Ok(());
        }
        Err((
            NotEvaluatedReason::IncompleteEvidence,
            format!(
                "its distance from {} of its host {}'s outline may exceed {}: {}",
                open.join(" and "),
                placed.host.local_id,
                metres(maximum),
                placed.bounds()
            ),
        ))
    }

    /// Judges every row of the dimensioning table whose `source` selects
    /// the opening.
    fn dimensions(
        &self,
        opening: &Object,
        placed: &Placed,
        host: &Host,
        section: Section,
        evaluation: &mut CapabilityEvaluation,
    ) {
        for applied in self.applied(opening, placed, host, section) {
            let (index, measure) = match applied {
                Applied::Undecided(message) => {
                    evaluation.push_object_not_evaluated(
                        opening.id.clone(),
                        NotEvaluatedReason::IncompleteEvidence,
                        message,
                    );
                    continue;
                }
                Applied::Measured(_, Err((reason, message))) => {
                    evaluation.push_object_not_evaluated(opening.id.clone(), reason, message);
                    continue;
                }
                Applied::Measured(index, Ok(measure)) => (index, measure),
            };
            let dimension = &self.config.dimensions[index];
            match dimension.bound.judge(measure.distance, dimension.tolerance) {
                Verdict::Holds => {}
                Verdict::Misses(required, deviation) => {
                    let mut evidence = placed.evidence.clone();
                    let mut related = Vec::new();
                    if let Some((target, neighbour)) = measure.target {
                        evidence.extend(neighbour.evidence.iter().cloned());
                        related.push(target.clone());
                    }
                    evaluation.push_graded_finding(
                        self.finding(
                            opening,
                            placed,
                            format!("{}; {required} ({})", measure.words, dimension.label),
                            &evidence,
                            &related,
                        ),
                        deviation,
                    );
                }
                Verdict::Undecided => evaluation.push_object_not_evaluated(
                    opening.id.clone(),
                    NotEvaluatedReason::IncompleteEvidence,
                    measure.open,
                ),
            }
        }
    }

    /// Judges the clear distance to the other openings of the same host and
    /// records every finding of `opening`.
    fn spacing(
        &self,
        opening: &Object,
        placed: &Placed,
        openings: &Population,
        mut findings: Vec<Found>,
        evaluation: &mut CapabilityEvaluation,
    ) {
        let mut evidence = placed.evidence.clone();
        let mut related = Vec::new();
        if let Some(required) = self.config.spacing {
            let spacing = self.spacing_of(opening, placed, openings, required);
            if spacing.sure.is_empty() {
                if !spacing.unknown.is_empty() {
                    evaluation.push_object_not_evaluated(
                        opening.id.clone(),
                        NotEvaluatedReason::IncompleteEvidence,
                        format!(
                            "its clear distance to {} may be under {}: their outlines or \
                             hosts are not known exactly",
                            list(&spacing.unknown),
                            metres(required)
                        ),
                    );
                }
            } else {
                let nearest = spacing.nearest();
                findings.push((
                    format!(
                        "opening is {} clear of another opening in its host {}; {} required",
                        stated(nearest),
                        placed.host.local_id,
                        metres(required)
                    ),
                    Some(Deviation::below(required, nearest.0, nearest.1)),
                ));
                for (other, _, neighbour) in spacing.sure {
                    evidence.extend(neighbour.evidence.iter().cloned());
                    related.push(other);
                }
            }
        }
        for (message, deviation) in findings {
            evaluation.push_finding_deviating(
                self.finding(opening, placed, message, &evidence, &related),
                deviation,
            );
        }
    }

    fn finding(
        &self,
        opening: &Object,
        placed: &Placed,
        message: String,
        evidence: &[Evidence],
        related: &[ObjectId],
    ) -> Finding {
        let mut related = related.to_vec();
        related.push(placed.host.clone());
        finding(self.rule, &opening.id, message, evidence.to_vec(), related)
    }
}
