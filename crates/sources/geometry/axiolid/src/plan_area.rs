//! Plan-projected footprint and overlap areas.
//!
//! ADR 0004: this module measures areas; whether a storey's spaces cover
//! enough of it, or a space lies within a compartment, is a rule's decision.
//!
//! A planar mesh is the object's shape, so its footprint measures exactly. A
//! tessellated mesh lies within its declared chord deviation `d` of the true
//! surface, so the true footprint boundary lies within `d` of the measured
//! one. The two regions then differ only inside a band of width `2d` along
//! the measured boundary, whose area is at most `2·P·d + π·d²` for a
//! boundary of length `P`. The area is reported as that interval, never as a
//! point.
//!
//! Corners written turned and rounded no longer lie over one another. Where
//! the overlay refuses such a footprint, and for an object's own area and
//! perimeter wherever its corners show it, the corners are settled and what
//! that leaves open counts as deviation (`plan_area/rounded.rs`, #540): an interval
//! holding the value meant, never exact.
//!
//! A bodiless group the host declares (a zone) has the union of its members'
//! footprints. Membership is semantic, so the host states it; a member without
//! a body, an unmeasured member or undecided membership refuses, never zero.
//!
//! An uncovered area is the footprint less its overlap with the union of the
//! cover's footprints grown by a radius `r`. A disc has no exact polygon, so
//! the grown cover is bracketed between the cover grown by a regular polygon
//! inside the disc and one around it: the uncovered area lies between the
//! two, and both reach exactly `r` along the plan axes, so only corners can
//! differ. A tessellated cover with deviation `d` is bracketed the same way
//! between growth by `r − d` and `r + d` (every point within `r − d` of the
//! measured cover lies within `r` of the true one, and every point within `r`
//! of the true cover within `r + d` of the measured one). When `r < d` the
//! inner growth is the measured cover itself, widened by its band. The
//! subject's own band widens both ends.
//!
//! A band between two footprints is the convex hull of both, cut to the
//! positions along the band's direction that both reach. The hull's
//! vertices are footprint vertices, but the two cuts are computed, so each
//! cut is moved by `CUT_MARGIN` (0.1 µm, more for large coordinates) inwards for the
//! surely covered part and outwards for the possibly covered one: the area
//! outside the bands lies between the two. A band bounded by a tessellated
//! footprint refuses; its hull is not bounded here.

use axioval_ir::wording::Listed as _;
use std::collections::BTreeMap;

use axiolid_core::{Point2, Point3};
use axiolid_mesh::TriMesh;
use axiolid_overlay::{Polygon, Ring};
use axioval_engine::{
    ContentDigest, CoverageEvidence, CoverageRequest, ElevationCover, ElevationRequest,
    FootprintOutline, FootprintPerimeter, GeometryFidelity, PlanArea, PlanAreaError,
    PlanAreaService, PlanBand,
};
use axioval_ir::{Evidence, ObjectId, SourceId};

pub(crate) mod rounded;

use crate::content::Declared;
use crate::geometry::{AxiolidGeometry, Extent, ROUNDED_WITHIN, Triangle, triangles};
use crate::planar::{
    Disc, OVERLAY_SNAP, PlanarRefusal, certified_perimeter, grown_polygons, grown_region, hull_of,
    kept_fan_triangle, measured_footprint, plan_footprint, plan_overlap_area,
    polygons_overlap_area, projected_polygons, ring_perimeter, snapping_area,
};
use crate::walking_surface::coordinate_rounding;

/// How far a computed band cut is moved, in metres, plus `CUT_SCALE` of the
/// largest coordinate it is computed from: far above the rounding of a dot
/// product and of a point on a hull edge, and above the overlay's linear
/// tolerance, so a cut never lands on a hull vertex it would be refused
/// beside.
const CUT_MARGIN: f64 = 1e-7;
const CUT_SCALE: f64 = 1e-12;

/// Overlay tolerance: tight, because exact evidence must not be laundered
/// through a loose one.
const LINEAR_TOLERANCE: f64 = 1e-9;

/// Coordinates from which a footprint is measured about a point of its own:
/// the overlay's grid is as fine as the coordinates it is handed are small
/// ([`OVERLAY_SNAP`]).
pub(crate) const LOCAL_FROM: f64 = 1.0e5;
const ANGULAR_TOLERANCE: f64 = 1e-9;

/// A measured footprint and the triangles it was measured from.
pub(crate) struct Footprint {
    pub(crate) soup: Vec<Triangle>,
    pub(crate) area: f64,
    pub(crate) perimeter: f64,
    pub(crate) deviation: f64,
    /// The part of `deviation` that corners rounded apart add
    /// ([`rounded`]); zero for a footprint of the corners as they are.
    pub(crate) rounding: f64,
}

impl Footprint {
    /// Whether it is known but for the rounding of its coordinates, those of
    /// its corners or those a placement far out leaves.
    pub(crate) fn is_rounded(&self) -> bool {
        self.deviation - self.rounding <= ROUNDED_WITHIN
    }

    /// What an inexact footprint's object is, as a refusal states it.
    pub(crate) fn inexact(&self) -> &'static str {
        if self.deviation > self.rounding {
            "is a tessellation"
        } else {
            "is written with corners rounded apart"
        }
    }
}

/// Measures plan areas of registered meshes using Axiolid.
#[derive(Debug)]
pub struct AxiolidPlanAreaService {
    geometry: AxiolidGeometry,
    source: SourceId,
    /// Exact voids of bodiless openings, or `None` when unmeasured.
    voids: Declared<BTreeMap<ObjectId, Option<TriMesh>>>,
}

impl AxiolidPlanAreaService {
    /// The geometry the footprints are gathered from.
    pub(crate) fn geometry(&self) -> &AxiolidGeometry {
        &self.geometry
    }

    /// The origin of the local frame `source`'s meshes are stated in
    /// (#372), for reporting positions in model coordinates.
    pub(crate) fn local_origin(&self, source: &SourceId) -> axioval_engine::LocalOrigin {
        self.geometry.local_origin(source)
    }

    /// Creates a service over the supplied geometry.
    #[must_use]
    pub fn new(geometry: AxiolidGeometry, source: SourceId) -> Self {
        Self {
            geometry,
            source,
            voids: Declared::default(),
        }
    }

    /// The state a service of `kind` measures footprints in (#409): what
    /// it answers from beside its geometry.
    pub(crate) fn state(&self, kind: &str) -> ContentDigest {
        self.geometry.state(
            kind,
            Some(&self.source),
            Some(self.voids.digest_looked_up()),
        )
    }

    /// The exact void of an opening the geometry declares bodiless, so an
    /// effect can continue through it into a connected space.
    #[must_use]
    pub fn with_opening_void(mut self, opening: ObjectId, mesh: TriMesh) -> Self {
        self.voids.insert(opening, Some(mesh));
        self
    }

    /// An opening whose void has no exact mesh: an effect is never continued
    /// through it, and a coverage it may widen keeps its upper bound at the
    /// whole footprint.
    #[must_use]
    pub fn with_unmeasured_opening_void(mut self, opening: ObjectId) -> Self {
        self.voids.insert(opening, None);
        self
    }

    /// The exact void of a bodiless opening, or why there is none.
    pub(crate) fn void(&self, opening: &ObjectId) -> Result<&TriMesh, String> {
        match self.voids.get(opening) {
            Some(Some(mesh)) => Ok(mesh),
            Some(None) => Err(message!("the void of {opening} was not measured", opening)),
            None => Err(message!("{opening} has neither a body nor a void", opening)),
        }
    }

    /// The source every measurement's evidence names.
    pub(crate) fn source(&self) -> &SourceId {
        &self.source
    }

    /// Whether the host declared the object bodiless.
    pub(crate) fn has_no_body(&self, object: &ObjectId) -> bool {
        self.geometry.has_no_body(object)
    }

    /// Boxes the object surely lies within: its mesh's grown by its
    /// deviation, or the bound of an unmeasured body.
    pub(crate) fn boxes(&self, object: &ObjectId) -> Option<Vec<Extent>> {
        self.geometry.certified_boxes(object).or_else(|| {
            self.geometry
                .enclosing_extent(object)
                .map(|extent| vec![extent])
        })
    }

    fn deviation(&self, object: &ObjectId) -> Result<f64, PlanAreaError> {
        match self.geometry.fidelity(object) {
            Ok(GeometryFidelity::Exact) => Ok(0.0),
            Ok(GeometryFidelity::Tessellated {
                chord_deviation_metres,
            }) => Ok(chord_deviation_metres),
            Err(_) => Err(PlanAreaError::InvalidMeasurement),
        }
    }

    /// The object's plan triangles, footprint area and perimeter, and the
    /// largest chord deviation among the meshes they came from.
    pub(crate) fn measure(&self, object: &ObjectId) -> Result<Footprint, PlanAreaError> {
        let (soup, deviation) = self.shadow(object)?;
        let measured = united(object, soup)?;
        Ok(Footprint {
            area: measured.area(),
            perimeter: measured.perimeter(),
            soup: measured.soup,
            deviation: deviation + measured.rounding,
            rounding: measured.rounding,
        })
    }

    /// A plan point of `object`'s own to measure it about where it lies
    /// [`LOCAL_FROM`] out, whole metres so that moving a corner there is
    /// exact (every coordinate is within a factor of two of the point's);
    /// the origin nearer to it, and for what has no shadow.
    pub(crate) fn origin_of(&self, object: &ObjectId) -> [f64; 2] {
        let corner = self
            .shadow(object)
            .ok()
            .and_then(|(soup, _)| soup.first().map(|triangle| triangle[0]));
        match corner {
            Some(corner) if corner.x.abs().max(corner.y.abs()) >= LOCAL_FROM => {
                [corner.x.floor(), corner.y.floor()]
            }
            _ => [0.0, 0.0],
        }
    }

    /// The object's footprint about `origin`, for what more than its area is
    /// read of (#541): over settled corners wherever they show that they
    /// rounded, as [`Self::own`] reads them, so that no edge nanometres long
    /// is taken for one of the shape's, and what that leaves open is in the
    /// deviation.
    pub(crate) fn known(
        &self,
        object: &ObjectId,
        origin: [f64; 2],
    ) -> Result<Footprint, PlanAreaError> {
        let (soup, deviation) = self.shadow(object)?;
        about(object, soup, deviation, origin)
    }

    /// As [`Self::known`], of the exact void of a bodiless opening, or why
    /// there is none.
    pub(crate) fn known_void(
        &self,
        opening: &ObjectId,
        origin: [f64; 2],
    ) -> Result<Footprint, String> {
        about(opening, triangles(self.void(opening)?), 0.0, origin)
            .map_err(|error| error.to_string())
    }

    /// The object's footprint for its own area or perimeter: as
    /// [`Self::measure`], but over settled corners also where the corners
    /// as they are have a footprint and show that they rounded, so that the
    /// value stated holds the one meant, not that of the nanometres.
    fn own(&self, object: &ObjectId) -> Result<(rounded::Measured, f64), PlanAreaError> {
        let (soup, deviation) = self.shadow(object)?;
        Ok((own(object, soup, deviation)?, deviation))
    }

    /// The object's plan triangles and the largest chord deviation among
    /// the meshes they came from, for what only their corners decide: no
    /// overlay is built, so none can refuse.
    pub(crate) fn shadow(&self, object: &ObjectId) -> Result<(Vec<Triangle>, f64), PlanAreaError> {
        let mut soup = Vec::new();
        let mut deviation = 0.0_f64;
        self.collect(object, None, &mut Vec::new(), &mut soup, &mut deviation)?;
        Ok((soup, deviation))
    }

    /// Gathers the triangles whose plan union is `object`'s footprint.
    ///
    /// A declared group contributes its members' triangles: the overlay
    /// unions them, so members that overlap count once. The union's true
    /// boundary lies within the largest member deviation of the measured one,
    /// so that deviation bounds the whole group's band.
    fn collect(
        &self,
        object: &ObjectId,
        group: Option<&ObjectId>,
        visiting: &mut Vec<ObjectId>,
        soup: &mut Vec<Triangle>,
        deviation: &mut f64,
    ) -> Result<(), PlanAreaError> {
        let named = group.map_or_else(
            || object.to_string(),
            |group| message!("{object} (a member of {group})", object, group),
        );
        if let Some(members) = self.geometry.group_members(object) {
            let members = members.map_err(|reason| {
                PlanAreaError::Unavailable(message!(
                    "the members of {named} are undecided: {reason}",
                    named,
                    reason
                ))
            })?;
            if visiting.contains(object) {
                return Err(PlanAreaError::Unavailable(message!(
                    "{object} is a member of itself, so it has no footprint",
                    object
                )));
            }
            // An empty group is not an empty footprint: nothing states where it is.
            if members.is_empty() {
                return Err(PlanAreaError::Unavailable(message!(
                    "{named} groups nothing, so it has no footprint",
                    named
                )));
            }
            visiting.push(object.clone());
            for member in members {
                self.collect(member, Some(object), visiting, soup, deviation)?;
            }
            visiting.pop();
            return Ok(());
        }
        // A room is no material, but it has a plan of its own.
        if let Some(room) = self.geometry.room(object) {
            let (mesh, within) = room.map_err(|why| {
                PlanAreaError::Unavailable(message!(
                    "the shape of {named} is not known: {why}",
                    named,
                    why
                ))
            })?;
            soup.extend(triangles(mesh));
            *deviation = deviation.max(within);
            return Ok(());
        }
        if self.geometry.has_no_body(object) {
            // A declared bodiless object (a storey) covers nothing, exactly.
            // A group member without a body leaves the group's extent unknown.
            return match group {
                None => Ok(()),
                Some(_) => Err(PlanAreaError::Unavailable(message!(
                    "{named} has no body to give it a footprint",
                    named
                ))),
            };
        }
        // An unmeasured body exists with an unknown extent: never zero.
        if self.geometry.is_unmeasured(object) {
            let why = self.geometry.why_no_mesh(object);
            return Err(PlanAreaError::Unavailable(match group {
                None => why,
                Some(group) => message!("{why} (a member of {group})", why, group),
            }));
        }
        let mesh = self.geometry.mesh(object).ok_or_else(|| match group {
            None => PlanAreaError::UnknownObject(object.clone()),
            Some(_) => {
                PlanAreaError::Unavailable(message!("{named} has no described geometry", named))
            }
        })?;
        soup.extend(triangles(mesh));
        *deviation = deviation.max(self.deviation(object)?);
        Ok(())
    }

    fn area(
        &self,
        measured: f64,
        slack: f64,
        cap: f64,
        locator: String,
    ) -> Result<PlanArea, PlanAreaError> {
        if slack == 0.0 {
            return PlanArea::try_new(
                measured,
                measured,
                Evidence::exact(self.source.clone(), locator),
            );
        }
        let evidence = Evidence {
            source: self.source.clone(),
            locator,
            exact: false,
            witness: None,
            place: None,
        };
        PlanArea::try_new(
            (measured - slack).max(0.0),
            (measured + slack).min(cap),
            evidence,
        )
    }
}

/// The footprint about `origin` of `soup`, `object`'s triangles known within
/// `deviation`, as [`own`] measures it.
pub(crate) fn about(
    object: &ObjectId,
    mut soup: Vec<Triangle>,
    deviation: f64,
    origin: [f64; 2],
) -> Result<Footprint, PlanAreaError> {
    if origin != [0.0, 0.0] {
        for point in soup.iter_mut().flatten() {
            *point = Point3::new(point.x - origin[0], point.y - origin[1], point.z);
        }
    }
    let measured = own(object, soup, deviation)?;
    Ok(Footprint {
        area: measured.area(),
        perimeter: measured.perimeter(),
        soup: measured.soup,
        deviation: deviation + measured.rounding,
        rounding: measured.rounding,
    })
}

/// The footprint of `soup`, `object`'s triangles known within `deviation`:
/// of its settled corners where they, or a placement far out, show that they
/// rounded, else as they are.
fn own(
    object: &ObjectId,
    soup: Vec<Triangle>,
    deviation: f64,
) -> Result<rounded::Measured, PlanAreaError> {
    // A body placed far out rounded, whatever its corners show. One stated
    // within what exact evidence allows for, whose corners lie no farther
    // apart than that explains, was moved by its placement alone: its corners
    // are joined and only their move adds to the deviation (#369). Farther
    // out a placement's rounding hides that of the coordinates, which then
    // counts whole.
    let far = deviation > 0.0 && deviation <= ROUNDED_WITHIN;
    if let Some(settled) = rounded::settled(&soup).filter(|settled| settled.rounded || far)
        && let Ok(polygons) = plan_footprint(&settled.soup, tolerance()?)
    {
        let placed = far
            && deviation <= axioval_engine::comparison::SURFACE_ROUNDING
            && settled.moved <= 2.0 * deviation;
        return Ok(rounded::Measured {
            soup: settled.soup,
            polygons,
            rounding: if placed {
                settled.moved
            } else {
                settled.deviation
            },
        });
    }
    united(object, soup)
}

/// The footprint of `soup`, the triangles of what `named` names.
pub(crate) fn united(
    named: &impl std::fmt::Display,
    soup: Vec<Triangle>,
) -> Result<rounded::Measured, PlanAreaError> {
    rounded::footprint(soup, tolerance()?).map_err(|error| {
        PlanAreaError::Unavailable(message!(
            "the footprint of {named} cannot be computed{note}",
            named,
            note = error.note()
        ))
    })
}

pub(crate) fn tolerance() -> Result<axiolid_core::Tolerance, PlanAreaError> {
    axiolid_core::Tolerance::new(LINEAR_TOLERANCE, ANGULAR_TOLERANCE)
        .map_err(|_| PlanAreaError::Unavailable("invalid overlay tolerance".into()))
}

/// The plan overlap of two bodies over their corners settled together
/// ([`rounded`]), and how far that may have moved either's; `None` where
/// that is refused too.
pub(crate) fn settled_overlap(
    one: &[Triangle],
    other: &[Triangle],
) -> Result<Option<(f64, f64)>, PlanAreaError> {
    let rounding =
        coordinate_rounding(one.iter().flatten()).max(coordinate_rounding(other.iter().flatten()));
    let both: Vec<Triangle> = one.iter().chain(other).copied().collect();
    let Some(settled) = rounded::settle(&both, rounding) else {
        return Ok(None);
    };
    let (one, other) = settled.soup.split_at(one.len());
    Ok(plan_overlap_area(one, other, tolerance()?).map(|area| (area, settled.deviation)))
}

/// The part of the convex polygon `hull` (counter-clockwise) whose position
/// along the unit `direction` lies in `[low, high]`, as fan triangles.
fn cut(hull: &[(f64, f64)], direction: [f64; 2], low: f64, high: f64) -> Vec<Polygon> {
    let along = |(x, y): (f64, f64)| x.mul_add(direction[0], y * direction[1]);
    let clip = |points: Vec<(f64, f64)>, keep: &dyn Fn(f64) -> f64| {
        let mut kept = Vec::new();
        for (index, &current) in points.iter().enumerate() {
            let next = points[(index + 1) % points.len()];
            let (a, b) = (keep(along(current)), keep(along(next)));
            if a >= 0.0 {
                kept.push(current);
            }
            if (a >= 0.0) != (b >= 0.0) {
                let t = a / (a - b);
                kept.push((
                    (next.0 - current.0).mul_add(t, current.0),
                    (next.1 - current.1).mul_add(t, current.1),
                ));
            }
        }
        kept
    };
    let mut clipped = clip(hull.to_vec(), &|position| position - low);
    if clipped.len() >= 3 {
        clipped = clip(clipped, &|position| high - position);
    }
    // A cut through a hull vertex repeats it, which the overlay refuses.
    clipped.dedup_by(|a, b| (a.0 - b.0).hypot(a.1 - b.1) < CUT_MARGIN);
    while clipped.len() > 1 {
        let (first, last) = (clipped[0], clipped[clipped.len() - 1]);
        if (first.0 - last.0).hypot(first.1 - last.1) >= CUT_MARGIN {
            break;
        }
        clipped.pop();
    }
    let Some(&apex) = clipped.first() else {
        return Vec::new();
    };
    clipped[1..]
        .windows(2)
        .filter_map(|pair| {
            let ring = Ring {
                points: [apex, pair[0], pair[1]]
                    .into_iter()
                    .map(|(x, y)| Point2::new(x, y))
                    .collect(),
            };
            kept_fan_triangle(&ring).then_some(Polygon {
                outer: ring,
                holes: Vec::new(),
            })
        })
        .collect()
}

/// Area of the band of width `2d` along a boundary of length `perimeter`.
pub(crate) fn band(perimeter: f64, deviation: f64) -> f64 {
    2.0 * perimeter * deviation + std::f64::consts::PI * deviation * deviation
}

/// How much of a measured footprint a cover grown by a radius covers.
struct Covered {
    /// Surely covered: a lower bound on the footprint's part within the
    /// cover grown by the radius less its deviation.
    inner: f64,
    /// The band the sure part loses when the growth is smaller than the
    /// cover's deviation.
    inner_band: f64,
    /// Possibly covered: an upper bound on the part within the cover grown
    /// by the radius plus its deviation.
    outer: f64,
}

/// [`Covered`] from the subject's and the cover's triangles, each cover
/// triangle grown on its own: exact up to the overlay's output snapping.
fn triangle_cover(
    subject: &Footprint,
    cover: &[Triangle],
    deviation: f64,
    growth: f64,
    tolerance: axiolid_core::Tolerance,
) -> Result<Covered, PlanarRefusal> {
    let overlap =
        |polygons| polygons_overlap_area(projected_polygons(&subject.soup), polygons, tolerance);
    // Surely covered: the cover grown by less than the true growth, or the
    // measured cover less its band.
    let (inner, inner_band) = if growth >= deviation {
        (
            overlap(grown_polygons(cover, growth - deviation, Disc::Inscribed))?,
            0.0,
        )
    } else {
        let (_, perimeter) = measured_footprint(cover, tolerance)?;
        (
            overlap(projected_polygons(cover))?,
            band(perimeter, deviation),
        )
    };
    // Possibly covered: the cover grown by more than the true growth.
    let outer = overlap(grown_polygons(
        cover,
        growth + deviation,
        Disc::Circumscribed,
    ))?;
    Ok(Covered {
        inner,
        inner_band,
        outer,
    })
}

/// [`Covered`] from the subject's and the cover's united footprints (#419),
/// for triangles past the overlay budget: a finely tessellated beam's
/// shadows grown one by one lie over one another along its whole length.
///
/// The overlay snaps the united footprints by up to `δ`
/// ([`OVERLAY_SNAP`] of the largest coordinate, at least a metre), so
/// every point of the measured cover lies within `δ` of the united one and
/// back. The sure part grows the united cover by `δ` less, the possible
/// part by `δ` more; a growth under `δ` takes the united cover itself, less
/// the area the snapping may have added to it. The subject's footprint
/// moves by its own snapping, which the two parts lose and gain. The
/// bracket is therefore never a point.
fn united_cover(
    subject: &Footprint,
    cover: &[Triangle],
    deviation: f64,
    growth: f64,
    tolerance: axiolid_core::Tolerance,
) -> Result<Covered, PlanarRefusal> {
    let own = plan_footprint(&subject.soup, tolerance)?;
    let united = plan_footprint(cover, tolerance)?;
    let magnitude = own
        .iter()
        .chain(&united)
        .flat_map(|polygon| std::iter::once(&polygon.outer).chain(&polygon.holes))
        .flat_map(|ring| &ring.points)
        .fold(1.0_f64, |size, point| {
            size.max(point.x.abs()).max(point.y.abs())
        });
    let snap = OVERLAY_SNAP * magnitude;
    // Both sides of a footprint's boundary may have moved.
    let (own_slack, united_slack) = (2.0 * snapping_area(&own), 2.0 * snapping_area(&united));
    let overlap = |polygons| polygons_overlap_area(own.clone(), polygons, tolerance);
    let sure = growth - deviation - snap;
    let inner = if sure >= 0.0 {
        overlap(grown_region(&united, sure, Disc::Inscribed))? - own_slack
    } else {
        overlap(united.clone())? - own_slack - united_slack
    };
    let inner_band = if growth >= deviation {
        0.0
    } else {
        let perimeter: f64 = united
            .iter()
            .flat_map(|polygon| std::iter::once(&polygon.outer).chain(&polygon.holes))
            .map(ring_perimeter)
            .sum();
        band(perimeter, deviation)
    };
    let outer = overlap(grown_region(
        &united,
        growth + deviation + snap,
        Disc::Circumscribed,
    ))? + own_slack;
    Ok(Covered {
        inner: inner.max(0.0),
        inner_band,
        outer,
    })
}

crate::content::measured_content!(
    AxiolidPlanAreaService,
    |service| service.geometry,
    service.state("plan-area")
);

impl PlanAreaService for AxiolidPlanAreaService {
    fn content(&self) -> Option<&dyn axioval_engine::MeasuredContent> {
        Some(self)
    }

    fn measure_footprint(&self, object: &ObjectId) -> Result<PlanArea, PlanAreaError> {
        let (footprint, deviation) = self.own(object)?;
        self.area(
            footprint.area(),
            band(footprint.perimeter(), deviation + footprint.rounding),
            f64::INFINITY,
            locator!("footprint:{object}", object),
        )
    }

    /// The union's boundary, its rounding bounded; a tessellated body's
    /// true boundary lies within its chord deviation `d` of the measured
    /// one, which moves a convex ring's length by at most `2πd`.
    /// The outer rings of the overlay's union of every object's plan
    /// triangles (a declared group's members' included), holes left out.
    /// The rings are the union's boundary as the overlay computes it, as a
    /// perimeter is; a tessellated body's true boundary lies within the
    /// largest chord deviation of them.
    fn measure_footprint_outline(
        &self,
        objects: &[ObjectId],
    ) -> Result<FootprintOutline, PlanAreaError> {
        let mut soup = Vec::new();
        let mut deviation = 0.0_f64;
        for object in objects {
            self.collect(object, None, &mut Vec::new(), &mut soup, &mut deviation)?;
        }
        let first = objects.first().ok_or(PlanAreaError::InvalidMeasurement)?;
        let named = if objects.len() == 1 {
            first.to_string()
        } else {
            message!(
                "{first} and {objects} more",
                first,
                objects = objects.len() - 1
            )
        };
        let footprint = united(&named, soup)?;
        let polygons = footprint.polygons;
        let deviation = deviation + footprint.rounding;
        if polygons.is_empty() {
            return Err(PlanAreaError::Unavailable(message!(
                "{named} has no footprint to trace",
                named
            )));
        }
        let rings = polygons
            .iter()
            .map(|polygon| {
                polygon
                    .outer
                    .points
                    .iter()
                    .map(|point| [point.x, point.y])
                    .collect()
            })
            .collect();
        let evidence = Evidence {
            source: self.source.clone(),
            locator: locator!(
                "footprint-outline:{first}+{objects}",
                first,
                objects = objects.len() - 1
            ),
            exact: deviation == 0.0,
            witness: None,
            place: None,
        };
        FootprintOutline::try_new(objects.to_vec(), rings, deviation, evidence)
    }

    fn measure_footprint_perimeter(
        &self,
        object: &ObjectId,
    ) -> Result<FootprintPerimeter, PlanAreaError> {
        let (footprint, deviation) = self.own(object)?;
        let polygons = &footprint.polygons;
        let (perimeter, rounding) = certified_perimeter(polygons);
        let rings: usize = polygons.iter().map(|polygon| 1 + polygon.holes.len()).sum();
        #[allow(clippy::cast_precision_loss)]
        let tessellation = 2.0 * std::f64::consts::PI * deviation * rings as f64;
        let slack = rounding + tessellation;
        let (least, greatest) = if footprint.rounding > 0.0 {
            rounded::outline_length(polygons, &footprint.soup, footprint.rounding).map_err(
                |why| {
                    PlanAreaError::Unavailable(message!(
                        "the perimeter of {object} is not known: {why}",
                        object,
                        why
                    ))
                },
            )?
        } else {
            (perimeter, perimeter)
        };
        let locator = locator!("footprint-perimeter:{object}", object);
        if slack == 0.0 && footprint.rounding == 0.0 {
            return FootprintPerimeter::try_new(
                object.clone(),
                perimeter,
                perimeter,
                Evidence::exact(self.source.clone(), locator),
            );
        }
        let evidence = Evidence {
            source: self.source.clone(),
            locator,
            exact: false,
            witness: None,
            place: None,
        };
        FootprintPerimeter::try_new(
            object.clone(),
            (least - slack).next_down().max(0.0),
            (greatest + slack).next_up(),
            evidence,
        )
    }

    fn measure_plan_overlap(
        &self,
        first: &ObjectId,
        second: &ObjectId,
    ) -> Result<PlanArea, PlanAreaError> {
        let one = self.measure(first)?;
        let other = self.measure(second)?;
        let (overlap, settled) = match plan_overlap_area(&one.soup, &other.soup, tolerance()?) {
            Some(overlap) => (overlap, 0.0),
            // The corners of one may lie nanometres off the other's.
            None => settled_overlap(&one.soup, &other.soup)?.ok_or_else(|| {
                PlanAreaError::Unavailable(message!(
                    "the overlap of {first} and {second} cannot be computed",
                    first,
                    second
                ))
            })?,
        };
        // The overlap's boundary runs along both footprints' boundaries, so
        // either one's band can move it.
        let slack = band(one.perimeter, one.deviation + settled)
            + band(other.perimeter, other.deviation + settled);
        // An overlap never exceeds either footprint.
        let cap = (one.area + band(one.perimeter, one.deviation))
            .min(other.area + band(other.perimeter, other.deviation));
        self.area(
            overlap.min(one.area).min(other.area),
            slack,
            cap,
            locator!("plan-overlap:{first}:{second}", first, second),
        )
    }

    fn measure_uncovered_area(
        &self,
        object: &ObjectId,
        cover: &[ObjectId],
        growth_metres: f64,
    ) -> Result<PlanArea, PlanAreaError> {
        if !growth_metres.is_finite() || growth_metres < 0.0 {
            return Err(PlanAreaError::Unavailable(message!(
                "a growth of {growth_metres} m is not a non-negative length",
                growth_metres
            )));
        }
        let subject = self.measure(object)?;
        let mut soup = Vec::new();
        let mut deviation = 0.0_f64;
        for member in cover {
            let footprint = self.measure(member)?;
            soup.extend(footprint.soup);
            deviation = deviation.max(footprint.deviation);
        }
        let tolerance = tolerance()?;
        // Triangle by triangle first; past the overlay budget or the
        // check's memory budget, over the united footprints (#419, #407),
        // whose snapping widens the bracket.
        let (covered, united) =
            match triangle_cover(&subject, &soup, deviation, growth_metres, tolerance) {
                Err(
                    PlanarRefusal::OverBudget(_)
                    | PlanarRefusal::Memory(_)
                    | PlanarRefusal::Subdivision(_),
                ) => (
                    united_cover(&subject, &soup, deviation, growth_metres, tolerance),
                    true,
                ),
                covered => (covered, false),
            };
        let covered = covered.map_err(|error| {
            PlanAreaError::Unavailable(message!(
                "the cover of {object} cannot be computed{note}",
                object,
                note = error.note()
            ))
        })?;
        let (inner, outer) = (
            covered.inner.min(subject.area),
            covered.outer.min(subject.area),
        );
        let subject_band = band(subject.perimeter, subject.deviation);
        let upper = (subject.area - inner + subject_band + covered.inner_band)
            .min(subject.area + subject_band)
            .max(0.0);
        let lower = (subject.area - outer - subject_band).max(0.0).min(upper);
        let locator = locator!(
            "uncovered-area:{object}:{growth_metres}:{cover}{value}",
            object,
            growth_metres,
            cover = cover
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .listed(","),
            value = if united { ";united" } else { "" }
        );
        #[allow(clippy::float_cmp)]
        let exact = lower == upper;
        PlanArea::try_new(
            lower,
            upper,
            Evidence {
                source: self.source.clone(),
                locator,
                exact,
                witness: None,
                place: None,
            },
        )
    }

    fn measure_outside_bands(
        &self,
        object: &ObjectId,
        bands: &[PlanBand],
    ) -> Result<PlanArea, PlanAreaError> {
        let subject = self.measure(object)?;
        let (mut inner, mut outer) = (Vec::new(), Vec::new());
        for band in bands {
            let [first, second] = band.objects();
            let direction = band.direction();
            let mut points = Vec::new();
            let mut reach = (f64::NEG_INFINITY, f64::INFINITY);
            for member in [first, second] {
                let footprint = self.measure(member)?;
                if footprint.deviation > 0.0 {
                    return Err(PlanAreaError::Unavailable(message!(
                        "{member} {inexact}, so the band it bounds is not measured",
                        member,
                        inexact = footprint.inexact()
                    )));
                }
                let vertices: Vec<(f64, f64)> = footprint
                    .soup
                    .iter()
                    .flatten()
                    .map(|point| (point.x, point.y))
                    .collect();
                if vertices.is_empty() {
                    return Err(PlanAreaError::Unavailable(message!(
                        "{member} has no footprint to bound a band",
                        member
                    )));
                }
                let positions = vertices
                    .iter()
                    .map(|(x, y)| x.mul_add(direction[0], y * direction[1]));
                let low = positions.clone().fold(f64::INFINITY, f64::min);
                let high = positions.fold(f64::NEG_INFINITY, f64::max);
                reach = (reach.0.max(low), reach.1.min(high));
                points.extend(vertices);
            }
            let size = points
                .iter()
                .fold(0.0_f64, |size, (x, y)| size.max(x.abs()).max(y.abs()));
            let margin = CUT_SCALE.mul_add(size, CUT_MARGIN);
            let hull = hull_of(points);
            inner.extend(cut(&hull, direction, reach.0 + margin, reach.1 - margin));
            outer.extend(cut(&hull, direction, reach.0 - margin, reach.1 + margin));
        }
        let tolerance = tolerance()?;
        let overlap = |polygons: Vec<Polygon>| {
            polygons_overlap_area(projected_polygons(&subject.soup), polygons, tolerance)
                .map(|area| area.min(subject.area))
                .map_err(|error| {
                    PlanAreaError::Unavailable(message!(
                        "the bands over {object} cannot be computed{note}",
                        object,
                        note = error.note()
                    ))
                })
        };
        let (inner, outer) = (overlap(inner)?, overlap(outer)?);
        let subject_band = band(subject.perimeter, subject.deviation);
        let upper = (subject.area - inner + subject_band).max(0.0);
        let lower = (subject.area - outer - subject_band).max(0.0).min(upper);
        let locator = locator!(
            "outside-bands:{object}:{bands}",
            object,
            bands = bands
                .iter()
                .map(|band| {
                    let [first, second] = band.objects();
                    let [x, y] = band.direction();
                    locator!("{first}|{second}|({x:.6},{y:.6})", first, second, x, y)
                })
                .collect::<Vec<_>>()
                .listed(",")
        );
        #[allow(clippy::float_cmp)]
        let exact = lower == upper;
        PlanArea::try_new(
            lower,
            upper,
            Evidence {
                source: self.source.clone(),
                locator,
                exact,
                witness: None,
                place: None,
            },
        )
    }

    fn measure_coverage(
        &self,
        request: &CoverageRequest,
    ) -> Result<CoverageEvidence, PlanAreaError> {
        crate::coverage::measure(self, request)
    }

    fn measure_region_cover(
        &self,
        request: &axioval_engine::RegionCoverRequest,
    ) -> Result<axioval_engine::RegionCover, PlanAreaError> {
        crate::region_cover::measure(self, request)
    }

    fn measure_elevation_cover(
        &self,
        request: &ElevationRequest,
    ) -> Result<ElevationCover, PlanAreaError> {
        crate::elevation::measure(self, request)
    }

    fn measure_zone_area(
        &self,
        request: &axioval_engine::ZoneAreaRequest,
    ) -> Result<axioval_engine::ZoneArea, PlanAreaError> {
        crate::zone_area::measure(self, request)
    }

    fn measure_setback(
        &self,
        request: &axioval_engine::SetbackRequest,
    ) -> Result<axioval_engine::SetbackArea, PlanAreaError> {
        crate::setback::measure(self, request)
    }
}
