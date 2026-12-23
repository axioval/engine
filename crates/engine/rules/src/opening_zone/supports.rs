//! A host's supports and connecting members, and where they lie in its
//! face.

use axioval_ir::wording::Listed as _;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};

use axioval_engine::{
    NotEvaluatedReason, ParameterDescriptor, ParameterType, ProximityError, ProximityRequest,
    ProximityServiceHandle, RuleContext,
};
use axioval_ir::contract::Selector;
use axioval_ir::{Evidence, Object, ObjectId};

use super::face::{Axis, Extent, FaceAxes, Host, Solid, Span, gap, separation};
use super::{distance, exceeds, keeps, misses, reaches};
use crate::counts::Population;
use crate::level_spacing::{metres, shown};
use crate::solid_distance::SolidDistance;
use crate::support::{Parameters, Traversal, Unavailable, invalid};

/// How a rule finds a host's supports and what it requires of them.
pub(super) struct SupportConfig<'a> {
    path: Option<Traversal>,
    #[cfg(feature = "parity-reference")]
    pub(super) selector: &'a Selector,
    // The selector's lifetime, which only the parity reference reads.
    marker: std::marker::PhantomData<&'a Selector>,
    contact: Option<f64>,
    distance: Option<f64>,
    /// The distance as a fraction of the host's span or depth.
    ratio: Option<(f64, Reference)>,
    clearance: Option<f64>,
}

/// The host extent a support distance ratio multiplies.
#[derive(Clone, Copy)]
enum Reference {
    /// Along the face's length axis: the host's length.
    Span,
    /// Along the face's height axis: the host's depth.
    Depth,
}

impl Reference {
    fn parse(value: &str) -> Result<Self, Unavailable> {
        match value {
            "span" => Ok(Self::Span),
            "depth" => Ok(Self::Depth),
            other => Err(invalid(message!(
                "`support_distance_reference` `{other}` is unsupported; use `span` or `depth`",
                other
            ))),
        }
    }

    fn axis(self, axes: FaceAxes) -> Axis {
        match self {
            Self::Span => axes.length,
            Self::Depth => axes.height,
        }
    }

    fn noun(self) -> &'static str {
        match self {
            Self::Span => "span",
            Self::Depth => "depth",
        }
    }
}

/// The distance an opening must keep from each support of one host, as an
/// interval sure to hold the exact requirement, and how a message words it.
struct Required {
    low: f64,
    high: f64,
    text: String,
}

impl<'a> SupportConfig<'a> {
    pub(super) fn parameters() -> Vec<ParameterDescriptor> {
        vec![
            ParameterDescriptor::optional("support_path", ParameterType::StringList),
            ParameterDescriptor::optional("support_selector", ParameterType::Selector),
            ParameterDescriptor::optional("support_gap", ParameterType::Quantity),
            ParameterDescriptor::optional("support_distance", ParameterType::Quantity),
            ParameterDescriptor::optional("support_distance_ratio", ParameterType::Number),
            ParameterDescriptor::optional("support_distance_reference", ParameterType::String),
            ParameterDescriptor::optional("support_clearance", ParameterType::Quantity),
        ]
    }

    /// The support declaration, `None` when the rule makes none.
    pub(super) fn parse(parameters: &Parameters<'a>) -> Result<Option<Self>, Unavailable> {
        let path = parameters
            .strings("support_path")?
            .map(Traversal::path)
            .transpose()?;
        let selector = parameters.selector("support_selector")?;
        let contact = distance(parameters, "support_gap")?;
        let required = distance(parameters, "support_distance")?;
        let clearance = distance(parameters, "support_clearance")?;
        let ratio = match (
            parameters.number("support_distance_ratio")?,
            parameters.string("support_distance_reference")?,
        ) {
            (None, None) => None,
            (Some(ratio), Some(reference)) if ratio.is_finite() && ratio > 0.0 => {
                Some((ratio, Reference::parse(reference)?))
            }
            (Some(_), Some(_)) => {
                return Err(invalid("`support_distance_ratio` must be positive"));
            }
            _ => {
                return Err(invalid(
                    "`support_distance_ratio` and `support_distance_reference` go together",
                ));
            }
        };
        let checks = required.is_some() || ratio.is_some() || clearance.is_some();
        let found = path.is_some() || contact.is_some();
        match (checks, found) {
            (false, false) if selector.is_none() => Ok(None),
            (true, true) => Ok(Some(Self {
                path,
                #[cfg(feature = "parity-reference")]
                selector: selector.unwrap_or(&Selector::All),
                marker: std::marker::PhantomData,
                contact,
                distance: required,
                ratio,
                clearance,
            })),
            (true, false) => Err(invalid(
                "`support_distance` and `support_clearance` need `support_path` or \
                 `support_gap` to find the supports",
            )),
            (false, _) => Err(invalid(
                "`support_path`, `support_gap` and `support_selector` find supports only for \
                 `support_distance` or `support_clearance`",
            )),
        }
    }
}

impl SupportConfig<'_> {
    /// The distance an opening must keep from the supports of `host`: the
    /// fixed `support_distance`, or the larger of it and the ratio times
    /// the host's extent along the reference axis, widened by a rounding
    /// step each way wherever the arithmetic rounded. `None` without either.
    fn required(&self, host: &Host, axes: FaceAxes) -> Option<Required> {
        let Some((ratio, reference)) = self.ratio else {
            return self.distance.map(|fixed| Required {
                low: fixed,
                high: fixed,
                text: metres(fixed),
            });
        };
        let (_, bounds) = host.axis(reference.axis(axes));
        let extent = bounds.1 - bounds.0;
        // Each end of a measured host may be off.
        let off = 2.0 * host.doubt();
        let floor = self.distance.unwrap_or(0.0);
        let low = floor.max(((extent - off).next_down() * ratio).next_down().max(0.0));
        let high = floor.max(((extent + off).next_up() * ratio).next_up());
        let scaled = message!(
            "{ratio} × the host's {noun} {extent}",
            ratio,
            noun = reference.noun(),
            extent = metres(extent)
        );
        let why = match self.distance {
            Some(fixed) => message!(
                "the larger of {fixed} and {scaled}",
                fixed = metres(fixed),
                scaled
            ),
            None => scaled,
        };
        Some(Required {
            low,
            high,
            text: message!("{high} ({why})", high = shown(low, high), why),
        })
    }
}

/// A member found beside a host.
struct Member {
    id: ObjectId,
    /// Whether it surely supports the host and is surely selected.
    decided: bool,
}

/// A host's supports, with the evidence that found them.
struct Found {
    members: Vec<Member>,
    evidence: Vec<Evidence>,
}

/// Whether a candidate touches the host.
enum Contact {
    Apart,
    Touching(Evidence),
    Undecided,
}

/// A member's footprint in the host's face: its extents along the length
/// and height, and a rectangle sure to lie within its projection where one
/// is known.
struct Footprint {
    length: Extent,
    height: Extent,
    inner: Option<[Span; 2]>,
}

impl Footprint {
    /// The member's projection onto the face. It is a rectangle holding
    /// the inner one when the member is extruded along a face axis from a
    /// section across it (its section projects onto the other axis as an
    /// interval holding the inner extent), or through the host from a
    /// rectangle whose sides run along the face axes.
    fn of(solid: &Solid, host: &Host, axes: FaceAxes) -> Self {
        let (length_axis, _) = host.axis(axes.length);
        let (height_axis, _) = host.axis(axes.height);
        let (through, _) = host.axis(axes.through());
        let length = solid.extent(host.origin, length_axis);
        let height = solid.extent(host.origin, height_axis);
        let rectangular = solid.extruded_along(length_axis)
            || solid.extruded_along(height_axis)
            || (solid.extruded_along(through) && solid.aligned_rectangle(length_axis, height_axis));
        Self {
            length,
            height,
            inner: rectangular.then_some([length.inner, height.inner]),
        }
    }

    fn outer(&self) -> [Span; 2] {
        [self.length.outer, self.height.outer]
    }
}

/// An opening in a host's face.
pub(super) struct Opening<'p> {
    pub(super) host: &'p ObjectId,
    pub(super) length: Extent,
    pub(super) height: Extent,
    /// Whether its projection holds its inner extents' rectangle.
    pub(super) exact: bool,
}

/// A finding on an opening: its message, evidence and related objects.
pub(super) type SupportFinding = (String, Vec<Evidence>, Vec<ObjectId>);

/// How an opening meets one requirement against its host's supports.
pub(super) enum Decided {
    /// The supports cannot be found, for this reason: the one outcome of
    /// every requirement.
    Unfound(Unavailable),
    /// Every support surely meets it.
    Pass,
    /// A support may not, as the message says.
    Open(String),
    /// Some support surely does not.
    Finding(SupportFinding),
}

/// The supports found and read for each host, kept for a whole rule so
/// that its openings, judged one at a time, find and read each once.
#[derive(Default)]
pub(super) struct SupportsRead {
    found: Mutex<BTreeMap<ObjectId, Result<Arc<Found>, Unavailable>>>,
    solids: Mutex<BTreeMap<ObjectId, Result<Arc<Solid>, Unavailable>>>,
}

/// What `known` holds for `key`, read with `read` the first time.
fn once<T>(
    known: &Mutex<BTreeMap<ObjectId, Result<Arc<T>, Unavailable>>>,
    key: &ObjectId,
    read: impl FnOnce() -> Result<T, Unavailable>,
) -> Result<Arc<T>, Unavailable> {
    let lock = || known.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(known) = lock().get(key) {
        return known.clone();
    }
    let read = read().map(Arc::new);
    lock().insert(key.clone(), read.clone());
    read
}

/// Finds and reads the supports of each host once.
pub(super) struct Supports<'r, 'c> {
    context: &'r RuleContext<'c>,
    config: &'r SupportConfig<'r>,
    population: &'r Population,
    read: &'r SupportsRead,
}

impl<'r, 'c> Supports<'r, 'c> {
    pub(super) fn new(
        context: &'r RuleContext<'c>,
        config: &'r SupportConfig<'r>,
        population: &'r Population,
        read: &'r SupportsRead,
    ) -> Self {
        Self {
            context,
            config,
            population,
            read,
        }
    }

    fn found(&self, host: &ObjectId) -> Result<Arc<Found>, Unavailable> {
        once(&self.read.found, host, || self.find(host))
    }

    fn find(&self, host: &ObjectId) -> Result<Found, Unavailable> {
        let universe: Vec<&Object> = self
            .context
            .project
            .objects()
            .filter(|object| object.id != *host && self.population.contains(&object.id))
            .collect();
        // Whether each member surely supports the host.
        let mut members: BTreeMap<ObjectId, bool> = BTreeMap::new();
        let mut evidence = Vec::new();
        if let Some(path) = &self.config.path {
            let (reached, cited) = path.related(self.context, host, &universe)?;
            evidence.extend(cited);
            members.extend(reached.into_iter().map(|id| (id, true)));
        }
        if let Some(tolerance) = self.config.contact {
            let service = self
                .context
                .services
                .get::<ProximityServiceHandle>()
                .ok_or_else(|| {
                    (
                        NotEvaluatedReason::MissingService,
                        "proximity service is not registered; `support_gap` measures contact"
                            .to_owned(),
                    )
                })?;
            let host_bounds = service.bounds(host).ok();
            for candidate in &universe {
                if members.get(&candidate.id) == Some(&true) {
                    continue;
                }
                match contact(
                    service,
                    host,
                    host_bounds.as_ref(),
                    &candidate.id,
                    tolerance,
                ) {
                    Contact::Apart => {}
                    Contact::Touching(cited) => {
                        evidence.push(cited);
                        members.insert(candidate.id.clone(), true);
                    }
                    Contact::Undecided => {
                        members.entry(candidate.id.clone()).or_insert(false);
                    }
                }
            }
        }
        Ok(Found {
            members: members
                .into_iter()
                .map(|(id, sure)| Member {
                    decided: sure && self.population.matched.contains(&id),
                    id,
                })
                .collect(),
            evidence,
        })
    }

    fn solid(&self, id: &ObjectId) -> Result<Arc<Solid>, Unavailable> {
        once(&self.read.solids, id, || {
            self.context
                .project
                .object(id)
                .ok_or_else(|| invalid(message!("{id} is not in the project", id)))
                .and_then(|object| Solid::member(self.context, object, "support"))
        })
    }

    /// Judges an opening against the supports of its host: its distance
    /// from each along the length, and its clearance from each footprint,
    /// each requirement the rule makes once in that order.
    #[allow(clippy::too_many_lines)]
    pub(super) fn judge(&self, opening: &Opening<'_>, host: &Host, axes: FaceAxes) -> Vec<Decided> {
        let found = match self.found(opening.host) {
            Ok(found) => found,
            Err((reason, message)) => {
                return vec![Decided::Unfound((
                    reason,
                    message!(
                        "the supports of its host {host} cannot be found: {message}",
                        host = opening.host,
                        message
                    ),
                ))];
            }
        };
        let measured: Vec<Measured<'_>> = found
            .members
            .iter()
            .map(|member| Measured {
                member,
                footprint: self
                    .solid(&member.id)
                    .map(|solid| (Footprint::of(&solid, host, axes), solid))
                    .map_err(|(_, message)| message),
            })
            .collect();
        let mut decided = Vec::new();
        let mut check = |check: Check<'_>| decided.push(check.decide(&found, &measured));
        let host_id = &opening.host.local_id;
        if let Some(required) = self.config.required(host, axes) {
            let (low, high) = (required.low, required.high);
            let text = &required.text;
            check(Check {
                required: text.clone(),
                bounds: if self.config.ratio.is_some() {
                    "the shapes, or the required distance from the host's extent, are known \
                     only within bounds"
                } else {
                    "the shapes are known only within bounds"
                },
                near: &|footprint| {
                    let near = gap(opening.length.inner, footprint.length.inner);
                    misses((near, near), low).then_some(near)
                },
                clear: &|footprint| {
                    let clear = gap(opening.length.outer, footprint.length.outer);
                    reaches((clear, clear), high)
                },
                message: &|member, near, footprint| {
                    let bound = if footprint.length.is_exact() && opening.length.is_exact() {
                        ""
                    } else {
                        "at most "
                    };
                    message!(
                        "opening is {bound}{near} from support {member} along its host {host_id}; {text} required",
                        bound,
                        near = metres(near),
                        member = member.local_id,
                        host_id,
                        text
                    )
                },
                what: "distance along its host from its supports",
            });
        }
        if let Some(required) = self.config.clearance {
            let (inner, outer) = (
                [opening.length.inner, opening.height.inner],
                [opening.length.outer, opening.height.outer],
            );
            let opening_exact = opening.length.is_exact() && opening.height.is_exact();
            check(Check {
                required: metres(required),
                bounds: "the shapes are known only within bounds",
                near: &|footprint| {
                    let near = separation(inner, footprint.inner?);
                    (opening.exact && misses((near, near), required)).then_some(near)
                },
                clear: &|footprint| {
                    let clear = separation(outer, footprint.outer());
                    reaches((clear, clear), required)
                },
                message: &|member, near, footprint| {
                    let exact =
                        opening_exact && footprint.length.is_exact() && footprint.height.is_exact();
                    if near < 0.0 {
                        message!(
                            "opening overlaps connecting member {member} by {exact}{near} in the face of its host {host_id}",
                            member = member.local_id,
                            exact = if exact { "" } else { "at least " },
                            near = metres(-near),
                            host_id
                        )
                    } else {
                        message!(
                            "opening is {exact}{near} clear of connecting member {member} in the face of its host {host_id}; {required} required",
                            exact = if exact { "" } else { "at most " },
                            near = metres(near),
                            member = member.local_id,
                            host_id,
                            required = metres(required)
                        )
                    }
                },
                what: "clearance from its host's connecting members",
            });
        }
        decided
    }
}

/// A member with its footprint in the host's face, or why it has none.
struct Measured<'m> {
    member: &'m Member,
    footprint: Result<(Footprint, Arc<Solid>), String>,
}

/// One requirement an opening must meet against every member.
struct Check<'f> {
    /// The requirement as a message words it.
    required: String,
    /// Why a decided member may still be too close.
    bounds: &'static str,
    /// What is measured, in a message.
    what: &'static str,
    /// The measure against the inner footprint, when it surely falls short.
    near: &'f dyn Fn(&Footprint) -> Option<f64>,
    /// Whether the outer footprint surely meets the requirement.
    clear: &'f dyn Fn(&Footprint) -> bool,
    message: &'f dyn Fn(&ObjectId, f64, &Footprint) -> String,
}

impl Check<'_> {
    /// The finding for the members surely too close, or else an outcome
    /// left open when a member may be.
    fn decide(&self, found: &Found, measured: &[Measured<'_>]) -> Decided {
        let mut sure: Vec<(&Member, f64, &Footprint, &Solid)> = Vec::new();
        let mut unknown = Vec::new();
        for Measured { member, footprint } in measured {
            match footprint {
                Ok((footprint, solid)) => match (self.near)(footprint).filter(|_| member.decided) {
                    Some(near) => sure.push((member, near, footprint, solid)),
                    None if (self.clear)(footprint) => {}
                    None if member.decided => {
                        unknown.push(message!(
                            "{member} ({bounds})",
                            member = member.id,
                            bounds = self.bounds
                        ));
                    }
                    None => unknown.push(message!(
                        "{member} (whether it is a selected support of the host is undecided)",
                        member = member.id
                    )),
                },
                Err(why) => unknown.push(message!("{member} ({why})", member = member.id, why)),
            }
        }
        let Some((nearest, near, footprint, _)) = sure
            .iter()
            .min_by(|a, b| a.1.total_cmp(&b.1).then_with(|| a.0.id.cmp(&b.0.id)))
        else {
            if unknown.is_empty() {
                return Decided::Pass;
            }
            return Decided::Open(message!(
                "its {what} may be under {required}: {unknown}",
                what = self.what,
                required = self.required,
                unknown = unknown.listed("; ")
            ));
        };
        let mut evidence = found.evidence.clone();
        for (_, _, _, solid) in &sure {
            evidence.extend(solid.evidence.iter().cloned());
        }
        Decided::Finding((
            (self.message)(&nearest.id, *near, footprint),
            evidence,
            sure.iter().map(|(member, ..)| member.id.clone()).collect(),
        ))
    }
}

/// Whether `candidate` comes within `tolerance` of `host` in space, or
/// lies in it.
fn contact(
    service: &ProximityServiceHandle,
    host: &ObjectId,
    host_bounds: Option<&axioval_engine::ObjectBounds>,
    candidate: &ObjectId,
    tolerance: f64,
) -> Contact {
    match service.bounds(candidate) {
        Err(ProximityError::NoBody) => return Contact::Apart,
        Ok(bounds) => {
            let gap = host_bounds.map(|host| host.enclosing().gap(&bounds.enclosing()));
            if gap.is_some_and(|gap| exceeds((gap, gap), tolerance)) {
                return Contact::Apart;
            }
        }
        Err(_) => {}
    }
    let Ok(request) = ProximityRequest::try_new(host.clone(), candidate.clone()) else {
        return Contact::Undecided;
    };
    match service.measure_distance(&request) {
        Ok(measured) => {
            let distance = SolidDistance::of_solids(&measured).interval();
            if keeps(distance, tolerance) {
                Contact::Touching(measured.evidence().clone())
            } else if exceeds(distance, tolerance) {
                Contact::Apart
            } else {
                Contact::Undecided
            }
        }
        Err(ProximityError::NoBody) => Contact::Apart,
        Err(_) => Contact::Undecided,
    }
}
