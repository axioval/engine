//! `opening-zone`: each opening lies within its host and inside the zone
//! the host allows openings in.

use axioval_ir::wording::Listed as _;
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::LazyLock;

use axioval_engine::{
    CapabilityEvaluation, CompiledRule, MeasuredMemo, NotEvaluatedReason, ParameterDescriptor,
    ParameterType, RuleCapability, RuleContext,
};
use axioval_ir::contract::{ParameterValue, Selector};
use axioval_ir::{Evidence, Object, ObjectId, QuantityDimension};

use crate::body_facts::BodyFacts;
use crate::counts::Population;
use crate::level_spacing::{metres, shown};
use crate::plan_area::{Verdict, judge_length};
use crate::support::{Parameters, Traversal, Unavailable, invalid};

mod dimensions;
pub(crate) mod face;
mod lists;
mod measured;
mod mesh_host;
mod outline;
#[cfg(feature = "parity-reference")]
pub(crate) mod reference;
mod supports;
mod template;
mod void;
mod zones;

use face::{Axis, Extent, FLUSH, FaceAxes, Host, ROUNDING, Solid, Span, Vector, gap, read_host};
use supports::{SupportConfig, Supports};
use void::Void;

pub(crate) use lists::ZoneMeasures;
pub(crate) use measured::PlacementMeasures;

/// The capability's id.
const ID: &str = "axioval:capability.opening-zone";

/// The template, built once.
static TEMPLATE: LazyLock<axioval_engine::template::Template> = LazyLock::new(template::template);

/// Its plans, prepared once per rule.
static PLANS: crate::templates::Plans = crate::templates::Plans::new();

/// Requires each selected opening to lie within its host's face and inside
/// the zone the rule allows: clear of the host's ends by `end_distance`,
/// clear of its edges (or of its flanges, with `zone` `web`) by
/// `edge_distance` and at most `edge_distance_maximum` from the edges
/// `maximum_edges` names (`top`, `bottom` or `both`, the high and low ends
/// of `height_axis`; `both` by default), `opening_spacing` clear of every
/// other opening in the
/// same host, `support_distance` along the host from each of its supports
/// (with `support_distance_ratio`, at least that fraction of the host's
/// `span` or `depth`, `support_distance_reference`) and `support_clearance` clear of their footprints in the face, and
/// inside one of the allowed `zones`: rows of insets from the ends, the
/// bottom and the top, each the larger of a fraction of the host's span or
/// depth and a minimum length; and the distances the `dimensions` table
/// bounds, from an opening to the nearest other opening of the host or to
/// one of its edges.
///
/// The host is what `host_path` reaches from the opening among the
/// `host_selector` objects (with IFC, `IfcRelVoidsElement` backward). An
/// opening reaching no such host is not checked; one reaching an object
/// whose selection is undecided is not evaluated. An element reaching
/// several hosts is placed and judged in each: with the derived
/// `axioval:derived.intersects`, a duct or pipe with no void modelled is
/// judged in every beam or wall it passes through.
///
/// Both bodies are read from the reserved body set (`axioval:body`), save an
/// opening that is not one straight extrusion, which is placed from its
/// measured void (`void.rs`, #473), and a host that is not one, which is read
/// from its measured body (`mesh_host.rs`, #534), every distance an interval
/// judged as a whole: a stated host must be one straight extrusion perpendicular to its
/// profile, of a profile family whose outline the set bounds (rectangles,
/// circles, ellipses and the I, T, U, C, Z and L sections, centred on their
/// position, and free outlines of straight edges, with or without voids);
/// a stated opening is of a rectangle, rounded rectangle, circle, ellipse or
/// free outline. The host's axes are named by the rule:
/// `length_axis` and `height_axis` are two of `extrusion`, `profile-x` and
/// `profile-y` (a beam: `extrusion` and `profile-y`; a wall extruded up
/// from its plan outline: `profile-x` and `extrusion`), and the third runs
/// through the host. The opening's extent along each face axis is exact:
/// the support of its section swept along its extrusion. Anything else is
/// not evaluated, never approximated.
///
/// A host of a free outline (a wall with a mitred end) has bounds that
/// differ across it. Where the rule's face crosses the outline, the opening
/// must lie inside the outline over the whole depth it passes through the
/// host, and its distance from the host's ends and edges is the least over
/// that depth, measured to the outline itself. Both are exact when the
/// opening is extruded straight through the host; otherwise only the box
/// its extents span is known there, which can pass an opening but never
/// find one. An outline with a curved edge is not evaluated.
///
/// Distances between openings are clear distances in the host's face.
/// Between two rectangles whose sides run along the face axes and which are
/// extruded through the host they are exact; between any other pair only
/// the distance of their extents is known, a lower bound, which can pass a
/// pair but never find one.
///
/// A host's supports are the members it rests on or that connect to it:
/// what `support_path` reaches from the host (with IFC,
/// `IfcRelConnectsElements:either`, which takes in
/// `IfcRelConnectsPathElements`), and the objects that come within
/// `support_gap` of the host in space, both among the `support_selector`
/// objects. Each support must be one straight extrusion the body set bounds;
/// its extent along a face axis is an interval sure to hold the true one,
/// and one sure to lie within it, the same where the outline is exact. A
/// finding needs the inner interval, a pass the outer one; in between, or
/// with a support whose relation or selection is undecided and which may
/// come too close, the opening is not evaluated.
///
/// An opening whose area in the face is below `minimum_opening_area` is
/// ignored: not judged, and no neighbour or target of another. Its area is
/// its section's where it is extruded through the host, and otherwise known
/// small only when the box its extents span is; an opening that may be
/// either is not evaluated, and a possible neighbour.
///
/// An opening reaching past its host's box by no more than 10 µm, the
/// depth within which the cut test takes an opening as touching its host,
/// lies flush on that face: inside the host, its extent taken to end on
/// the face. One reaching surely further lies partly outside, and one
/// whose overhang cannot be told from that depth is not evaluated.
///
/// Positions are composed from placements in binary arithmetic, so every
/// bound is widened by a nanometre, far below any modelling tolerance.
pub struct OpeningZone;

struct Config<'a> {
    hosts: Traversal,
    host_selector: &'a Selector,
    axes: FaceAxes,
    // The template bounds by the rule's own parameters; the reference
    // reads them here, and a host known only by its box is held to them
    // here for what is surely too near it.
    end_distance: Option<f64>,
    edge_distance: Option<f64>,
    /// The largest distance allowed from the low and the high edge.
    edge_maximum: Option<(f64, bool, bool)>,
    web: bool,
    spacing: Option<f64>,
    supports: Option<SupportConfig<'a>>,
    zones: Vec<zones::Zone>,
    dimensions: Vec<dimensions::Dimension<'a>>,
    minimum_area: Option<f64>,
}

pub(crate) fn distance(
    parameters: &Parameters<'_>,
    name: &str,
) -> Result<Option<f64>, Unavailable> {
    match parameters.quantity(name)? {
        None => Ok(None),
        Some((value, QuantityDimension::Length)) if value >= 0.0 => Ok(Some(value)),
        Some(_) => Err(invalid(message!(
            "`{name}` is not a non-negative length",
            name
        ))),
    }
}

impl<'a> Config<'a> {
    fn parse(rule: &'a CompiledRule) -> Result<Self, Unavailable> {
        let parameters = Parameters(rule);
        let host_path = parameters
            .strings("host_path")?
            .ok_or_else(|| invalid("parameter `host_path` is required"))?;
        let axes = FaceAxes::parse(
            parameters.required_string("length_axis")?,
            parameters.required_string("height_axis")?,
        )?;
        let web = match parameters.string("zone")? {
            None | Some("section") => false,
            Some("web") if axes.height == Axis::ProfileY => true,
            Some("web") => {
                return Err(invalid(
                    "`zone` `web` lies between the flanges, across `profile-y`: it needs \
                     `height_axis` `profile-y`",
                ));
            }
            Some(other) => {
                return Err(invalid(message!(
                    "`zone` `{other}` is unsupported; use `section` or `web`",
                    other
                )));
            }
        };
        let hosts = Traversal::path(host_path)?;
        let host_selector = parameters
            .selector("host_selector")?
            .unwrap_or(&Selector::All);
        let end_distance = distance(&parameters, "end_distance")?;
        let edge_distance = distance(&parameters, "edge_distance")?;
        Ok(Self {
            hosts,
            host_selector,
            axes,
            end_distance,
            edge_distance,
            edge_maximum: match (
                distance(&parameters, "edge_distance_maximum")?,
                parameters.string("maximum_edges")?,
            ) {
                (None, None) => None,
                (None, Some(_)) => {
                    return Err(invalid("`maximum_edges` needs `edge_distance_maximum`"));
                }
                (Some(maximum), None | Some("both")) => Some((maximum, true, true)),
                (Some(maximum), Some("bottom")) => Some((maximum, true, false)),
                (Some(maximum), Some("top")) => Some((maximum, false, true)),
                (Some(_), Some(other)) => {
                    return Err(invalid(message!(
                        "`maximum_edges` `{other}` is unsupported; use `top`, `bottom` or `both`",
                        other
                    )));
                }
            },
            web,
            spacing: distance(&parameters, "opening_spacing")?,
            supports: SupportConfig::parse(&parameters)?,
            zones: zones::parse(&parameters)?,
            dimensions: dimensions::parse(&parameters)?,
            minimum_area: crate::opening_area::minimum_area(&parameters)?,
        })
    }
}

/// The capability's parameters.
pub(crate) fn parameters() -> Vec<ParameterDescriptor> {
    let mut parameters = vec![
        ParameterDescriptor::required("host_path", ParameterType::StringList),
        ParameterDescriptor::optional("host_selector", ParameterType::Selector),
        ParameterDescriptor::required("length_axis", ParameterType::String),
        ParameterDescriptor::required("height_axis", ParameterType::String),
        ParameterDescriptor::optional("end_distance", ParameterType::Quantity),
        ParameterDescriptor::optional("edge_distance", ParameterType::Quantity),
        ParameterDescriptor::optional("edge_distance_maximum", ParameterType::Quantity),
        ParameterDescriptor::optional("maximum_edges", ParameterType::String),
        ParameterDescriptor::optional("zone", ParameterType::String),
        ParameterDescriptor::optional("opening_spacing", ParameterType::Quantity),
        ParameterDescriptor::optional("zones", ParameterType::Table(zones::COLUMNS)),
        ParameterDescriptor::optional("minimum_opening_area", ParameterType::Quantity),
        ParameterDescriptor::optional("dimensions", ParameterType::Table(dimensions::COLUMNS)),
    ];
    parameters.extend(SupportConfig::parameters());
    parameters
}

/// Checks the declaration as the capability did, in its order and words:
/// the parameters the lists name, by their own names.
pub(crate) fn check_arguments(
    stated: &BTreeMap<String, ParameterValue>,
) -> Result<(), Unavailable> {
    let rule = crate::light_area::synthesised(stated.clone());
    Config::parse(&rule).map(|_| ())
}

impl RuleCapability for OpeningZone {
    /// The openings the rule selects and their hosts, through the proximity
    /// service: a body the body set does not place is read from its measured
    /// surface (#473, #534), a host's with those of its openings of the kinds
    /// the rule selects (`Judge::may_measure`). With `support_gap` (#448)
    /// contact with supports is measured on those their selector picks too.
    /// Either selector defaults to every object, so a rule stating none may
    /// ask anything.
    fn geometry_reach(&self, rule: &axioval_engine::CompiledRule) -> axioval_engine::GeometryReach {
        let contact = crate::reach::states(rule, "support_gap");
        if !crate::reach::selects(rule, "host_selector")
            || contact && !crate::reach::selects(rule, "support_selector")
        {
            return axioval_engine::GeometryReach::Unbounded;
        }
        let selectors: &[&str] = if contact {
            &["host_selector", "support_selector"]
        } else {
            &["host_selector"]
        };
        crate::reach::selected(rule, selectors, crate::reach::of![ProximityServiceHandle])
    }

    fn id(&self) -> &'static str {
        ID
    }

    fn parameters(&self) -> Vec<ParameterDescriptor> {
        parameters()
    }

    fn grades_deviation(&self) -> bool {
        true
    }

    fn evaluate(&self, context: &RuleContext<'_>, rule: &CompiledRule) -> CapabilityEvaluation {
        crate::templates::run((&TEMPLATE, &PLANS), context, rule)
    }

    fn template(&self) -> Option<&axioval_engine::template::Template> {
        Some(&TEMPLATE)
    }
}

/// An opening laid against a host's axes, from its host's section origin.
struct Laid {
    length: Extent,
    height: Extent,
    through: Extent,
    /// Whether it holds the rectangle its inner extents span in the face.
    exact: bool,
    /// Whether it holds the rectangle [`Host::section_rect`] builds of its
    /// inner extents in the host's section plane, at every depth.
    section_exact: bool,
    /// Its area in the face, least and most, where known.
    area: Option<Span>,
    /// What an opening placed from its measured void is known by; `None`
    /// for one straight extrusion.
    meshed: Option<String>,
}

/// An opening's body as read: one straight extrusion the body set states,
/// or the measured void of any other body.
enum Body {
    Swept(Solid),
    Measured(Void),
}

impl Body {
    fn read(context: &RuleContext<'_>, opening: &Object) -> Result<Self, Unavailable> {
        let mut facts = BodyFacts::of(context, opening)?;
        match face::unswept(&mut facts, "opening")? {
            None => Solid::opening(context, opening).map(Self::Swept),
            Some(why) => {
                Void::read(context, opening, &why, facts.into_evidence()).map(Self::Measured)
            }
        }
    }

    fn evidence(&self) -> &[Evidence] {
        match self {
            Self::Swept(solid) => &solid.evidence,
            Self::Measured(void) => void.evidence(),
        }
    }

    /// Lays the opening against `host`'s `axes`: its length, its height and
    /// through it.
    fn lay(&self, host: Vector, axes: [Vector; 3], faces: FaceAxes) -> Laid {
        let solid = match self {
            Self::Measured(void) => return void.lay(host, axes),
            Self::Swept(solid) => solid,
        };
        let [length, height, through] = axes;
        let boxed = solid.aligned_box(axes);
        let exact =
            boxed || solid.aligned_rectangle(length, height) && solid.direction_along(through);
        let (along, up) = (solid.extent(host, length), solid.extent(host, height));
        let side = |extent: Extent| extent.outer.1 - extent.outer.0;
        Laid {
            length: along,
            height: up,
            through: solid.extent(host, through),
            exact,
            // Across a host extruded in its face, an opening extruded through
            // it keeps one extent along the face's profile axis at every depth.
            section_exact: exact
                || (faces.through() != Axis::Extrusion && solid.direction_along(through)),
            // Its section's area when extruded through the host.
            area: solid
                .section_area()
                .filter(|_| solid.extruded_along(through))
                .or_else(|| boxed.then(|| side(along) * side(up)))
                .map(|area| (area, area)),
            meshed: None,
        }
    }
}

/// An opening placed in one of its hosts' faces.
#[derive(Clone)]
struct Placed {
    host: ObjectId,
    /// Extents along the length and height axes, from the host's section
    /// origin: both intervals one for a straight extrusion.
    length: Extent,
    height: Extent,
    /// Its extent across the host, from the host's section origin.
    through: Extent,
    /// Whether the face projection holds the inner extents' rectangle; it
    /// lies in the outer extents' always.
    exact: bool,
    /// Whether the opening holds, in the host's section plane, the
    /// rectangle [`Host::section_rect`] builds of its inner extents: it is
    /// extruded through a host whose face holds the extrusion, or it is
    /// `exact`.
    section_exact: bool,
    /// Whether its area may be under `minimum_opening_area` or not.
    may_be_small: bool,
    /// How it lies against its host's box along the length and the height
    /// axis.
    fit: [Fit; 2],
    /// What it is known by where it is placed from its measured void, or in
    /// a host read from its measured body.
    meshed: Option<Meshed>,
    evidence: Vec<Evidence>,
}

/// What a placement read from a measured surface is known by.
#[derive(Clone)]
struct Meshed {
    why: String,
    /// Whether only the host's box is known ([`face::Measured::loose`]).
    boxed: bool,
}

/// How an opening's extent along one face axis lies against its host's.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Fit {
    /// Within the host's bounds, or past them by no more than [`FLUSH`]:
    /// flush on the face.
    Within,
    /// Surely past them by more than [`FLUSH`].
    Beyond,
    /// Past them by [`FLUSH`] within the rounding, or within the doubt of a
    /// measured extent: whether it lies flush or reaches past cannot be
    /// told.
    Open,
}

/// How `extent` lies against `bounds`, and the extent with each end
/// surely within [`FLUSH`] past its bound taken to end on it.
fn fit(mut extent: Extent, bounds: Span) -> (Extent, Fit) {
    // How far an end lies past its bound, at least and at most.
    let fit = |least: f64, most: f64| {
        if most <= FLUSH - ROUNDING {
            Fit::Within
        } else if least > FLUSH + ROUNDING {
            Fit::Beyond
        } else {
            Fit::Open
        }
    };
    let low = fit(bounds.0 - extent.inner.0, bounds.0 - extent.outer.0);
    let high = fit(extent.inner.1 - bounds.1, extent.outer.1 - bounds.1);
    if low == Fit::Within {
        extent.outer.0 = extent.outer.0.max(bounds.0);
        extent.inner.0 = extent.inner.0.max(bounds.0);
    }
    if high == Fit::Within {
        extent.outer.1 = extent.outer.1.min(bounds.1);
        extent.inner.1 = extent.inner.1.min(bounds.1);
    }
    let both = if low == Fit::Beyond || high == Fit::Beyond {
        Fit::Beyond
    } else if low == Fit::Open || high == Fit::Open {
        Fit::Open
    } else {
        Fit::Within
    };
    (extent, both)
}

/// The rectangle an opening occupies in its host's section plane.
#[derive(Clone, Copy)]
struct Section {
    /// Holds it at every depth within the host.
    outer: [Span; 2],
    /// Lies within it at every depth, where one is known.
    inner: Option<[Span; 2]>,
    /// Whether a measured void the host's outline may pass beside or through
    /// is left open there, rather than found apart: nothing along the
    /// outline surely reaches past the host.
    open: bool,
}

impl Placed {
    fn section(&self, host: &Host, axes: FaceAxes) -> Section {
        let across =
            |through| host.section_rect(axes, self.length.outer, self.height.outer, through);
        let outer = across(self.through.outer);
        let open = self.meshed.is_some()
            && ![axes.length, axes.height]
                .into_iter()
                .zip(self.fit)
                .any(|(axis, fit)| fit == Fit::Beyond && host.outlined(axis));
        // The part of the host it passes through hangs on whether it meets
        // the host, or an L's web, at all. Where its bounds disagree, the
        // host's whole width holds either.
        let within = across(self.through.inner)
            .iter()
            .zip(outer)
            .all(|(inner, outer)| outer.0 <= inner.0 && inner.1 <= outer.1);
        if !within {
            return Section {
                outer: across((f64::INFINITY, f64::INFINITY)),
                inner: None,
                open,
            };
        }
        Section {
            outer,
            open,
            inner: self.section_exact.then(|| {
                host.section_rect(
                    axes,
                    self.length.inner,
                    self.height.inner,
                    self.through.inner,
                )
            }),
        }
    }

    /// Why a distance to its host's outline is known only within bounds.
    fn bounds(&self) -> String {
        const BOUNDS: &str = "where it lies in the host's section is known only within bounds";
        match &self.meshed {
            Some(Meshed { why, .. }) => message!("{why}, so {BOUNDS}", why, BOUNDS),
            None => BOUNDS.to_owned(),
        }
    }

    /// Why it may cross its host's outline.
    fn may_cross(&self) -> String {
        if let Some(Meshed { why, boxed: true }) = &self.meshed {
            return message!(
                "whether it lies inside its host {host} is undecided: {why}",
                host = self.host.local_id,
                why
            );
        }
        message!(
            "it may cross the edge of its host {host}'s outline: {bounds}",
            host = self.host.local_id,
            bounds = match self.meshed {
                Some(_) => self.bounds(),
                None => message!(
                    "it is not extruded straight through the host, so {bounds}",
                    bounds = self.bounds()
                ),
            }
        )
    }

    /// Why its area in the face may be below the minimum.
    fn small_undecided(&self) -> String {
        message!(
            "whether its area in its host {host} is below `minimum_opening_area` is undecided: {why}",
            host = self.host.local_id,
            why = self
                .meshed
                .as_ref()
                .map_or("it is not extruded through the host", |meshed| &meshed.why)
        )
    }

    /// Its extent along an axis as a finding words it.
    fn spans(extent: Extent) -> String {
        message!(
            "{inner} to {outer}",
            inner = stated((extent.outer.0, extent.inner.0)),
            outer = stated((extent.inner.1, extent.outer.1))
        )
    }
}

/// A distance as a finding words it: by its middle where it is known within
/// the micrometre lengths are shown to, by its lower bound where nothing
/// bounds it from above.
fn stated((lower, upper): Span) -> String {
    // A length rounding to nothing reads `0 m`, never `-0 m`.
    let clean = |value: f64| if value.abs() < 5e-7 { 0.0 } else { value };
    if !upper.is_finite() {
        metres(clean(lower))
    } else if upper - lower <= 1e-6 {
        metres(clean(f64::midpoint(lower, upper)))
    } else {
        shown(clean(lower), clean(upper))
    }
}

/// A distance no less than zero as a finding words it.
fn stated_clear((lower, upper): Span) -> String {
    stated((lower.max(0.0), upper.max(0.0)))
}

/// Whether a distance surely reaches `required`.
///
/// This, [`misses`], [`keeps`] and [`exceeds`] allow the rounding every
/// measured length is judged within, once (#369, #556): 2 nm, a nanometre for
/// the surface at either end. The template's ranges allow the same, so
/// neither adds one of its own.
fn reaches(distance: Span, required: f64) -> bool {
    matches!(
        judge_length(distance.0, distance.1, Some(required), None),
        Verdict::Pass
    )
}

/// Whether a distance surely falls short of `required`.
fn misses(distance: Span, required: f64) -> bool {
    matches!(
        judge_length(distance.0, distance.1, Some(required), None),
        Verdict::Fail(_)
    )
}

/// Whether a distance is surely no more than `allowed`.
fn keeps(distance: Span, allowed: f64) -> bool {
    matches!(
        judge_length(distance.0, distance.1, None, Some(allowed)),
        Verdict::Pass
    )
}

/// Whether a distance is surely more than `allowed`.
fn exceeds(distance: Span, allowed: f64) -> bool {
    matches!(
        judge_length(distance.0, distance.1, None, Some(allowed)),
        Verdict::Fail(_)
    )
}

/// The lesser of two distances.
fn least(a: Span, b: Span) -> Span {
    (a.0.min(b.0), a.1.min(b.1))
}

/// An opening's clear distance from its host's edges or flanges.
struct Clearance {
    /// The distance, least and most, negative where the opening reaches
    /// into a flange; most is infinite where only a lower bound is known.
    clear: Span,
    /// Whether it is measured to a free outline.
    outline: bool,
    /// How a finding names what it is measured to.
    what: &'static str,
}

impl Clearance {
    /// The distance and what it is from, as a finding words them.
    fn words(&self) -> String {
        let Self { clear, what, .. } = *self;
        if self.outline {
            message!("is {clear} from {what}", clear = stated_clear(clear), what)
        } else if clear.1 < 0.0 {
            message!(
                "reaches {clear} into {what}",
                clear = stated((-clear.1, -clear.0)),
                what
            )
        } else {
            message!("is {clear} from {what}", clear = stated(clear), what)
        }
    }
}

/// Where an opening is: in each checked host it reaches (none when it
/// reaches none), each placement known or not; unknown altogether when its
/// hosts are.
type Placement = Result<Vec<Result<Placed, Unavailable>>, Unavailable>;

/// Each host's body as read, or why it cannot be.
type Bodies = BTreeMap<ObjectId, Result<Arc<Host>, Unavailable>>;

struct Judge<'r, 'c> {
    context: &'r RuleContext<'c>,
    /// The rule its findings name (the reference's).
    #[cfg(feature = "parity-reference")]
    rule: &'r CompiledRule,
    config: &'r Config<'r>,
    hosts: &'r Population,
    /// The openings the rule may select; none where every object's body may
    /// be measured.
    openings: Option<&'r Population>,
    /// The hosts' bodies and the openings' placements: owned while they
    /// are read and placed, borrowed once a rule's are kept.
    bodies: Cow<'r, Bodies>,
    placed: Cow<'r, BTreeMap<ObjectId, Placement>>,
    supports: Option<Supports<'r, 'c>>,
    /// The selections of each row of the dimensioning table.
    dimensions: &'r dimensions::Selections,
    /// Whether each host's body and each opening's solid are read once
    /// per run, shared by the rules (the template), or once per rule, as
    /// the capability read them (the reference).
    once_per_run: bool,
}

/// A host's body as read, kept for a run.
#[derive(Hash, PartialEq, Eq)]
struct HostRead(ObjectId);

/// A host as read from its measured body, kept for a run: by the axes the
/// rule names and the openings it may measure.
#[derive(Hash, PartialEq, Eq)]
struct MeshRead(ObjectId, FaceAxes, mesh_host::Openings);

/// An opening's body as read, kept for a run.
#[derive(Hash, PartialEq, Eq)]
struct BodyRead(ObjectId);

/// The hosts `traversal` reaches from `object` among `hosts`, none when it
/// reaches none.
pub(crate) fn hosts_of(
    context: &RuleContext<'_>,
    traversal: &Traversal,
    hosts: &Population,
    object: &Object,
) -> Result<(Vec<ObjectId>, Vec<Evidence>), Unavailable> {
    let universe: Vec<&Object> = context
        .project
        .objects()
        .filter(|candidate| hosts.contains(&candidate.id))
        .collect();
    let (reached, evidence) = traversal.related(context, &object.id, &universe)?;
    if let Some(undecided) = reached.iter().find(|id| !hosts.matched.contains(*id)) {
        return Err((
            NotEvaluatedReason::IncompleteEvidence,
            message!(
                "whether {undecided} is a checked host is undecided",
                undecided
            ),
        ));
    }
    Ok((reached, evidence))
}

pub(crate) fn list(ids: &[ObjectId]) -> String {
    ids.iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .listed(", ")
}

impl Judge<'_, '_> {
    fn host_body(&mut self, host: &ObjectId) -> Result<Arc<Host>, Unavailable> {
        if let Some(known) = self.bodies.get(host) {
            return known.clone();
        }
        let read = if let Some((why, evidence)) = mesh_host::unswept(self.context, host) {
            let axes = self.config.axes;
            let openings =
                mesh_host::Openings::of(self.context, host, |opening| self.may_measure(opening));
            let key = MeshRead(host.clone(), axes, openings.clone());
            let read = || {
                mesh_host::read(self.context, host, &why, axes, &openings, evidence).map(Arc::new)
            };
            if self.once_per_run {
                MeasuredMemo::of(self.context.services, key, read)
            } else {
                read()
            }
        } else {
            let read = || read_host(self.context, host).map(Arc::new);
            if self.once_per_run {
                MeasuredMemo::of(self.context.services, HostRead(host.clone()), read)
            } else {
                read()
            }
        };
        self.bodies.to_mut().insert(host.clone(), read.clone());
        read
    }

    /// Whether the rule's geometry reach holds `opening`'s body: a reach
    /// bounds its selectors by type, so it holds every object of a kind the
    /// rule may select; a path derived from geometry, and a measured list
    /// read on its own (`openings` unstated), reach everything.
    fn may_measure(&self, opening: &Object) -> bool {
        let Some(openings) = self.openings else {
            return true;
        };
        self.config
            .hosts
            .relationship
            .contains(axioval_engine::DERIVED_RELATIONSHIP_PREFIX)
            || openings
                .matched
                .iter()
                .chain(&openings.undecided)
                .filter_map(|id| self.context.project.object(id))
                .any(|known| known.id.source == opening.id.source && known.kind() == opening.kind())
    }

    /// The opening's body, read once per run where the hosts' are.
    fn body(&self, opening: &Object) -> Result<Arc<Body>, Unavailable> {
        let read = || Body::read(self.context, opening).map(Arc::new);
        if self.once_per_run {
            MeasuredMemo::of(self.context.services, BodyRead(opening.id.clone()), read)
        } else {
            read()
        }
    }

    fn place(&mut self, opening: &Object) -> Placement {
        let (hosts, evidence) = hosts_of(self.context, &self.config.hosts, self.hosts, opening)?;
        if hosts.is_empty() {
            return Ok(Vec::new());
        }
        let body = self.body(opening);
        Ok(hosts
            .into_iter()
            .map(|host| {
                let body = body.clone()?;
                self.place_in(host, opening, &body, evidence.clone())
            })
            // An opening surely below the minimum area is left out.
            .filter_map(|placed| match placed {
                Ok(None) => None,
                Ok(Some(placed)) => Some(Ok(placed)),
                Err(error) => Some(Err(error)),
            })
            .collect())
    }

    /// Places an opening's body in one host's face; `None` when its area
    /// there is surely below the minimum.
    fn place_in(
        &mut self,
        host: ObjectId,
        opening: &Object,
        body: &Body,
        mut evidence: Vec<Evidence>,
    ) -> Result<Option<Placed>, Unavailable> {
        let face = self.host_body(&host)?;
        // Positions stated and measured meet: both must stand in one frame.
        if matches!(body, Body::Measured(_)) || face.measured.is_some() {
            for (object, what) in [(&host, "in its host"), (&opening.id, "from its body")] {
                void::stated_as_measured(self.context, object).map_err(|(reason, why)| {
                    (
                        reason,
                        message!(
                            "it cannot be placed {what} {object}: {why}",
                            what,
                            object,
                            why
                        ),
                    )
                })?;
            }
        }
        let axes = self.config.axes;
        let (length_axis, length_bounds) = face.axis(axes.length);
        let (height_axis, height_bounds) = face.axis(axes.height);
        let (through, _) = face.axis(axes.through());
        let mut laid = body.lay(face.origin, [length_axis, height_axis, through], axes);
        if let Some(measured) = &face.measured {
            // Its bounds are known no better than the host's body.
            for extent in [&mut laid.length, &mut laid.height, &mut laid.through] {
                *extent = extent.widened(measured.doubt);
            }
            laid.meshed = measured.loose.clone().or(laid.meshed).or_else(|| {
                Some(message!(
                    "its host is read from its measured body, known within {doubt}",
                    doubt = metres(measured.doubt)
                ))
            });
        }
        let (length, length_fit) = fit(laid.length, length_bounds);
        let (height, height_fit) = fit(laid.height, height_bounds);
        let mut may_be_small = false;
        if let Some(minimum) = self.config.minimum_area {
            let below = |area: f64| crate::limits::less_area(area, minimum);
            // Its area in the face where known, otherwise at most the box
            // its extents span.
            let side = |extent: Extent| extent.outer.1 - extent.outer.0;
            let (least, most) = laid.area.unwrap_or((0.0, side(length) * side(height)));
            if below(most) {
                return Ok(None);
            }
            may_be_small = laid.area.is_none() || below(least);
        }
        evidence.extend(body.evidence().iter().cloned());
        evidence.extend(face.evidence.iter().cloned());
        Ok(Some(Placed {
            host,
            length,
            height,
            through: laid.through,
            exact: laid.exact,
            section_exact: laid.section_exact,
            may_be_small,
            fit: [length_fit, height_fit],
            meshed: laid.meshed.map(|why| Meshed {
                why,
                boxed: face.loose().is_some(),
            }),
            evidence,
        }))
    }

    /// Whether the opening surely reaches past its host's box, by more than
    /// it may lie flush within, along its length and along its height.
    fn beyond(placed: &Placed) -> (bool, bool) {
        (placed.fit[0] == Fit::Beyond, placed.fit[1] == Fit::Beyond)
    }

    /// Where the opening surely reaches past its host's box, as a finding
    /// words it, along each axis it does.
    fn outside(&self, host: &Host, placed: &Placed) -> Vec<String> {
        self.reaching(host, placed, Fit::Beyond)
    }

    /// The axes along which the opening lies against its host's box as
    /// `fit`, with both spans.
    fn reaching(&self, host: &Host, placed: &Placed, fit: Fit) -> Vec<String> {
        [
            ("length", placed.length, self.config.axes.length),
            ("height", placed.height, self.config.axes.height),
        ]
        .into_iter()
        .zip(placed.fit)
        .filter(|(_, found)| *found == fit)
        .map(|((name, extent, axis), _)| {
            let (_, bounds) = host.axis(axis);
            message!(
                "along its {name} it spans {extent}, the host {bounds} to {bounds_2}",
                name,
                extent = Placed::spans(extent),
                bounds = metres(bounds.0),
                bounds_2 = metres(bounds.1)
            )
        })
        .collect()
    }

    /// Why whether the opening lies inside its host's box is undecided:
    /// reaching surely past it along no axis, along one it reaches past by
    /// about [`FLUSH`], so it may lie flush or not. None where it is
    /// decided.
    fn flush_undecided(&self, host: &Host, placed: &Placed) -> Option<String> {
        if placed.fit.contains(&Fit::Beyond) {
            return None;
        }
        let open = self.reaching(host, placed, Fit::Open);
        (!open.is_empty()).then(|| {
            message!("whether it lies partly outside its host {host} is undecided: {open}, past it by {metres} within {is_some}, the depth it may lie flush within", host = placed.host.local_id, open = open.listed("; "), metres = metres(FLUSH), is_some = if placed.meshed.is_some() {
                    "the doubt of what is measured"
                } else {
                    "the rounding"
                })
        })
    }

    /// Within the box that holds a free outline, whether the opening
    /// crosses the outline itself: `None` when it may, its place in the
    /// host's section known only within bounds.
    fn crossing(host: &Host, section: Section) -> Option<bool> {
        let clear = |outline: &outline::Polygon, rect| outline.clearance(rect, 0).is_some();
        // The box holds the host; what else it holds is not known.
        if host.loose().is_some() {
            return None;
        }
        match &host.outline {
            None => Some(false),
            Some(outline) if clear(outline, section.outer) => Some(false),
            // The outline passes through a part surely the opening's.
            Some(outline) => section
                .inner
                .is_some_and(|inner| !clear(outline, inner))
                .then_some(true),
        }
    }

    /// The opening's clear distances along `axis` from its `extent` to the
    /// host's boundary, towards lower and towards higher coordinates, each
    /// least and most. The box the opening lies in is no farther from the
    /// boundary than the opening, and what surely is the opening's no
    /// nearer. To a face across the axis the extent's ends are the
    /// opening's own; to a free outline the most is known only of a
    /// rectangle the opening holds, and infinite without one. `None` when
    /// the outline passes through the outer rectangle, which is found apart;
    /// where that is open ([`Section::open`]) the least is nothing. A host
    /// of which only its box is known ends at the box's side or before it:
    /// the distance to the side is the most, and an opening inside it may
    /// be as near as it likes.
    fn clearance(host: &Host, axis: Axis, extent: Extent, section: Section) -> Option<[Span; 2]> {
        if host.loose().is_some() {
            let (low, high) = host.clearance(axis, extent.inner, section.outer)?;
            return Some([(low.min(0.0), low), (high.min(0.0), high)]);
        }
        let (low, high) = match host.clearance(axis, extent.outer, section.outer) {
            Some(clear) => clear,
            None if section.open && Self::crossing(host, section).is_none() => (0.0, 0.0),
            None => return None,
        };
        let most = if host.outlined(axis) {
            section
                .inner
                .and_then(|inner| host.clearance(axis, extent.inner, inner))
        } else {
            host.clearance(axis, extent.inner, section.outer)
        };
        let (most_low, most_high) = most.unwrap_or((f64::INFINITY, f64::INFINITY));
        Some([(low, most_low.max(low)), (high, most_high.max(high))])
    }

    /// The opening's clear distance from the nearer end of its host; none
    /// where the host has no ends along its length.
    fn end_clearance(&self, host: &Host, placed: &Placed, section: Section) -> Option<Span> {
        let [low, high] = Self::clearance(host, self.config.axes.length, placed.length, section)?;
        Some(least(low, high))
    }

    /// The opening's clear distance from its host's nearer edge (or, with
    /// `zone` `web`, flange), negative where it reaches into a flange, and
    /// whether it is measured to a free outline. None where the outline
    /// bounds no edge across it.
    fn edge_clearance(
        &self,
        host: &Host,
        placed: &Placed,
        section: Section,
    ) -> Result<Option<Clearance>, Unavailable> {
        Ok(self
            .far_clearance(host, placed, section)?
            .map(|[low, high]| Clearance {
                clear: least(low, high),
                // Across a free outline, the edges are where the outline is.
                outline: !self.config.web && host.outlined(self.config.axes.height),
                what: if self.config.web {
                    "the flanges"
                } else {
                    "an edge"
                },
            }))
    }

    /// The web zone of the host, refused for a profile without one.
    fn web(host: &Host, placed: &Placed) -> Result<Span, Unavailable> {
        host.web.ok_or_else(|| {
            if host.measured.is_some() {
                return (
                    NotEvaluatedReason::IncompleteEvidence,
                    message!(
                        "its host {host}'s body is a `{family}`, whose section states no flanges",
                        host = placed.host.local_id,
                        family = host.family
                    ),
                );
            }
            (
                NotEvaluatedReason::IncompleteEvidence,
                message!(
                    "its host {host}'s `{family}` profile has no web between flanges",
                    host = placed.host.local_id,
                    family = host.family
                ),
            )
        })
    }

    /// The opening's distances from its host's low and high edges (or, with
    /// `zone` `web`, flanges), each least and most; none where the outline
    /// bounds no edge across it.
    fn far_clearance(
        &self,
        host: &Host,
        placed: &Placed,
        section: Section,
    ) -> Result<Option<[Span; 2]>, Unavailable> {
        if self.config.web {
            let web = Self::web(host, placed)?;
            let Extent { inner, outer } = placed.height;
            return Ok(Some([
                (outer.0 - web.0, inner.0 - web.0),
                (web.1 - outer.1, web.1 - inner.1),
            ]));
        }
        Ok(Self::clearance(
            host,
            self.config.axes.height,
            placed.height,
            section,
        ))
    }

    /// The other openings that are or may be placed in `placed`'s host:
    /// each placement there, or `None` for one whose placement is unknown.
    fn neighbours<'p>(
        &'p self,
        opening: &Object,
        placed: &Placed,
    ) -> Vec<(&'p ObjectId, Option<&'p Placed>)> {
        let mut neighbours = Vec::new();
        for (other, state) in self.placed.iter() {
            if *other == opening.id {
                continue;
            }
            match state {
                Ok(placements) => {
                    for placement in placements {
                        match placement {
                            // It may be too small to count.
                            Ok(neighbour) if neighbour.host == placed.host => neighbours
                                .push((other, (!neighbour.may_be_small).then_some(neighbour))),
                            Ok(_) => {}
                            Err(_) => neighbours.push((other, None)),
                        }
                    }
                }
                Err(_) => neighbours.push((other, None)),
            }
        }
        neighbours
    }

    /// The other openings of the same host closer than `required`: those
    /// surely so, and those that may be.
    fn spacing_of<'p>(
        &'p self,
        opening: &Object,
        placed: &Placed,
        openings: &Population,
        required: f64,
    ) -> Spacing<'p> {
        let mut spacing = Spacing {
            sure: Vec::new(),
            unknown: Vec::new(),
        };
        for (other, neighbour) in self.neighbours(opening, placed) {
            // Its host is unknown: it may be this one's.
            let Some(neighbour) = neighbour else {
                spacing.unknown.push(other.clone());
                continue;
            };
            // The boxes they lie in are no farther apart than they are, the
            // rectangles they hold no nearer.
            let apart = |pick: fn(&Extent) -> Span| {
                gap(pick(&placed.length), pick(&neighbour.length))
                    .hypot(gap(pick(&placed.height), pick(&neighbour.height)))
            };
            let least = apart(|extent| extent.outer);
            if reaches((least, least), required) {
                continue;
            }
            let clear = (least, apart(|extent| extent.inner).max(least));
            if placed.exact
                && neighbour.exact
                && misses(clear, required)
                && openings.matched.contains(other)
            {
                spacing.sure.push((other.clone(), clear, neighbour));
            } else {
                spacing.unknown.push(other.clone());
            }
        }
        spacing
    }
}

/// The openings of a host closer to one than the spacing allows: those
/// surely so, with their clear distance, and those that may be.
struct Spacing<'p> {
    sure: Vec<(ObjectId, Span, &'p Placed)>,
    unknown: Vec<ObjectId>,
}

impl Spacing<'_> {
    /// The least clear distance of those surely too close.
    fn nearest(&self) -> Span {
        self.sure
            .iter()
            .map(|(_, clear, _)| *clear)
            .fold((f64::INFINITY, f64::INFINITY), least)
    }
}
