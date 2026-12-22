//! A host of several straight extrusions read as one plate (#508): the
//! layers of a wall exported as a whole with no body of its own, or the
//! several items of one body.
//!
//! Every item is an extrusion of a rectangle or a free polygon, all along
//! one direction from profiles turned alike, so the face's axes name one
//! direction in each. Cut across, the items fill bands of the face at each
//! depth; between two depths where an item begins, ends or has a corner,
//! every edge runs straight. The host's thickness is the items' together,
//! its middle plane halfway through it, as one solid's is.
//!
//! What it holds is asked where it is needed:
//!
//! - An opening counts only where the items hold its whole section at every
//!   depth of the host: there they are one plate, and the middle plane is
//!   the plate's. A layer ending lower or shorter elsewhere changes neither.
//! - The face's area is known only where every layer ends where its
//!   neighbours do, so the host has one outline. A pier on one side, or a
//!   layer drawn past the others, makes the middle plane of the whole no
//!   face of the wall, and is refused.
//!
//! Items closer than [`FLUSH`] touch, and what is thinner is left out: they
//! are written apart by the rounding of their placements.

use super::{
    ARBITRARY, Arc, Axis, BodyFacts, Evidence, FLUSH, FaceAxes, Host, NotEvaluatedReason, ObjectId,
    Polygon, ROUNDING, RuleContext, Shape, Span, Unavailable, Vector, dot, exact_shape, family,
    invalid, minus, parallel, read_host, swept_item,
};

/// A wall states no more layers and stretches than this.
const MOST_ITEMS: i64 = 128;

/// How far the axes of two items may lie apart, as unit vectors, and still
/// be one: the rounding of a composed placement.
const TURNED: f64 = ROUNDING;

/// What the names of a whole's parts' items start with, before their number.
const PARTS: &str = "Parts.Item";

/// A host's face: of one extrusion, or of several making up a plate.
pub(crate) enum Face {
    One(Host),
    Plate(Plate),
}

/// Several extrusions between two parallel faces.
pub(crate) struct Plate {
    origin: Vector,
    /// The common directions of the items' profiles' X and Y and of their
    /// extrusion.
    frame: [Vector; 3],
    /// The box round them, along each.
    bounds: [Span; 3],
    axes: FaceAxes,
    /// Through the host, from one outer face to the other.
    layers: Vec<Layer>,
    /// Whether its items are its parts', the host having no body.
    of_parts: bool,
    evidence: Vec<Evidence>,
}

/// The host between two depths, no item beginning or ending within.
struct Layer {
    from: f64,
    to: f64,
    patches: Vec<Patch>,
}

/// A rectangle of the face: spans along its length and its height.
type Rect = [Span; 2];

/// What one item fills of the face in a layer.
enum Patch {
    /// A rectangle at the layer's near side and at its far side, straight
    /// in between.
    Band(Rect, Rect),
    /// A free outline in the profile's plane, which is the face's.
    Outline(Arc<Polygon>),
}

/// One extrusion in the plate's frame.
struct Item {
    rings: Vec<Vec<[f64; 2]>>,
    depth: Span,
}

fn incomplete(message: impl Into<String>) -> Unavailable {
    (NotEvaluatedReason::IncompleteEvidence, message.into())
}

/// The frame coordinate of an axis: X, Y, then the extrusion's.
fn place(axis: Axis) -> usize {
    axis.profile().unwrap_or(2)
}

/// Reads a host's face: of its one straight extrusion ([`read_host`]), of
/// the several its body holds, or of its parts' where it has no body.
pub(crate) fn read_face(
    context: &RuleContext<'_>,
    id: &ObjectId,
    axes: FaceAxes,
) -> Result<Face, Unavailable> {
    let object = context
        .project
        .object(id)
        .ok_or_else(|| invalid(message!("host {id} is not in the project", id)))?;
    let mut body = BodyFacts::of(context, object)?;
    let stated = (|| {
        Ok(match body.integer("Count")? {
            Some(1) => None,
            Some(count) => Some((count, "Item")),
            None => body.integer("Parts.Count")?.map(|count| (count, PARTS)),
        })
    })();
    let read = match stated {
        // Its own refusal says why a host without a body has no face.
        Ok(None) => return read_host(context, id).map(Face::One),
        Ok(Some((count, prefix))) => Plate::read(&mut body, count, prefix, axes),
        Err(error) => Err(error),
    };
    match read {
        Ok(mut plate) => {
            plate.evidence = body.into_evidence();
            Ok(Face::Plate(plate))
        }
        Err((reason, message)) => Err((reason, message!("host {id}: {message}", id, message))),
    }
}

impl Face {
    pub(crate) fn origin(&self) -> Vector {
        match self {
            Self::One(host) => host.origin,
            Self::Plate(plate) => plate.origin,
        }
    }

    pub(crate) fn axis(&self, axis: Axis) -> (Vector, Span) {
        match self {
            Self::One(host) => host.axis(axis),
            Self::Plate(plate) => (plate.frame[place(axis)], plate.bounds[place(axis)]),
        }
    }

    pub(crate) fn evidence(&self) -> &[Evidence] {
        match self {
            Self::One(host) => &host.evidence,
            Self::Plate(plate) => &plate.evidence,
        }
    }

    /// Whether the host holds an opening's whole section: within a free
    /// outline as deep as the opening goes, or in every layer of a plate.
    /// Its box round the host is checked by the caller.
    pub(crate) fn holds(&self, axes: FaceAxes, length: Span, height: Span, through: Span) -> bool {
        match self {
            Self::One(host) => host.outline.as_ref().is_none_or(|outline| {
                outline
                    .clearance(host.section_rect(axes, length, height, through), 0)
                    .is_some()
            }),
            Self::Plate(plate) => plate
                .layers
                .iter()
                .all(|layer| layer.holds([length, height], axes)),
        }
    }
}

impl Plate {
    fn read(
        body: &mut BodyFacts<'_>,
        count: i64,
        prefix: &str,
        axes: FaceAxes,
    ) -> Result<Self, Unavailable> {
        if !(1..=MOST_ITEMS).contains(&count) {
            return Err(incomplete(message!(
                "the host's body has {count} items, too many to read as layers",
                count
            )));
        }
        let mut frame: Option<(Vector, [Vector; 3])> = None;
        let mut items = Vec::new();
        for index in 1..=count {
            body.enter(&format!("{prefix}{index}."));
            let item = Item::read(body, &mut frame);
            body.enter("");
            items.push(item.map_err(|(reason, message)| {
                (
                    reason,
                    message!(
                        "item {index} of the {count} making it up: {message}",
                        index,
                        count,
                        message
                    ),
                )
            })?);
        }
        let Some((origin, frame)) = frame else {
            return Err(incomplete("the host has no body"));
        };
        let over = |spans: &mut dyn Iterator<Item = Span>| {
            spans.fold((f64::INFINITY, f64::NEG_INFINITY), |all, one| {
                (all.0.min(one.0), all.1.max(one.1))
            })
        };
        let bounds = [
            over(&mut items.iter().map(|item| item.reach(0))),
            over(&mut items.iter().map(|item| item.reach(1))),
            over(&mut items.iter().map(|item| item.depth)),
        ];
        Ok(Self {
            origin,
            frame,
            bounds,
            axes,
            layers: layers(&items, axes)?,
            of_parts: prefix == PARTS,
            evidence: Vec::new(),
        })
    }

    /// Whether it is read from the host's parts, the host having no body.
    pub(crate) fn of_parts(&self) -> bool {
        self.of_parts
    }

    /// The area of the host's face on its middle plane, lower bound first:
    /// a point but where that plane lies between two layers whose ends
    /// differ within [`FLUSH`]. An error where the layers do not all end
    /// alike.
    pub(crate) fn middle_area(&self) -> Result<Span, Unavailable> {
        for pair in self.layers.windows(2) {
            if !alike(&pair[0], &pair[1]) {
                return Err(incomplete(message!(
                    "its layers do not form one plate with common faces: at {through} through it, one ends where the next does not",
                    through = crate::level_spacing::metres(
                        pair[0].to - self.bounds[place(self.axes.through())].0
                    )
                )));
            }
        }
        let through = self.bounds[place(self.axes.through())];
        let middle = f64::midpoint(through.0, through.1);
        let mut at: Vec<&Layer> = self
            .layers
            .iter()
            .filter(|layer| layer.from <= middle + ROUNDING && middle - ROUNDING <= layer.to)
            .collect();
        if at.is_empty() {
            // Between two layers written apart by rounding.
            at = self
                .layers
                .windows(2)
                .filter(|pair| pair[0].to <= middle && middle <= pair[1].from)
                .flatten()
                .collect();
        }
        let areas = at
            .into_iter()
            .map(|layer| layer.area(middle.clamp(layer.from, layer.to)))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(areas
            .iter()
            .fold((f64::INFINITY, 0.0), |(low, high), area| {
                (f64::min(low, *area), f64::max(high, *area))
            }))
    }
}

impl Item {
    /// Reads the item under the body facts' prefix into the frame of the
    /// first one read, which sets it.
    fn read(
        body: &mut BodyFacts<'_>,
        frame: &mut Option<(Vector, [Vector; 3])>,
    ) -> Result<Self, Unavailable> {
        let swept = swept_item(body, "it")?;
        if !parallel(swept.direction, swept.normal) {
            return Err(incomplete("it is extruded obliquely to its profile"));
        }
        let family = family(body)?;
        if family != "rectangle" && !ARBITRARY.contains(&family.as_str()) {
            return Err(incomplete(message!(
                "its `{family}` profile is neither a rectangle nor a free polygon",
                family
            )));
        }
        let rings = match exact_shape(body, &family, "host")? {
            Some(Shape::Rectangle { half_x, half_y }) => vec![vec![
                [-half_x, -half_y],
                [half_x, -half_y],
                [half_x, half_y],
                [-half_x, half_y],
            ]],
            Some(Shape::Polygon(polygon)) => polygon.rings().to_vec(),
            _ => return Err(incomplete("its profile has no outline")),
        };
        let (origin, axes) =
            *frame.get_or_insert((swept.origin, [swept.x, swept.y, swept.direction]));
        let along = |a: Vector, b: Vector| {
            let sign = dot(a, b).signum();
            (0..3).all(|axis| (a[axis] - sign * b[axis]).abs() <= TURNED)
        };
        if !along(swept.direction, axes[2]) {
            return Err(incomplete(
                "it is extruded along another direction than the first",
            ));
        }
        if !along(swept.x, axes[0]) || !along(swept.y, axes[1]) {
            return Err(incomplete(
                "its profile is turned against the first's, so the face's axes name no one \
                 direction in both",
            ));
        }
        let from = minus(swept.origin, origin);
        let rings = rings
            .into_iter()
            .map(|ring| {
                ring.into_iter()
                    .map(|[x, y]| {
                        [0, 1].map(|axis| {
                            dot(from, axes[axis])
                                + x * dot(swept.x, axes[axis])
                                + y * dot(swept.y, axes[axis])
                        })
                    })
                    .collect()
            })
            .collect();
        let start = dot(from, axes[2]);
        let end = start + swept.depth * dot(swept.direction, axes[2]);
        Ok(Self {
            rings,
            depth: (start.min(end), start.max(end)),
        })
    }

    /// How far its profile reaches along one of its axes.
    fn reach(&self, axis: usize) -> Span {
        self.rings[0]
            .iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), point| {
                (low.min(point[axis]), high.max(point[axis]))
            })
    }

    /// Its profile's box where it is a rectangle along the axes.
    fn rectangle(&self) -> Option<[Span; 2]> {
        let [ring] = self.rings.as_slice() else {
            return None;
        };
        let bounds = [self.reach(0), self.reach(1)];
        let at_corner = |point: &[f64; 2]| {
            [0, 1].iter().all(|axis| {
                let (low, high) = bounds[*axis];
                (point[*axis] - low).abs() <= ROUNDING || (point[*axis] - high).abs() <= ROUNDING
            })
        };
        (ring.len() == 4 && ring.iter().all(at_corner)).then_some(bounds)
    }

    /// Between two depths `from` and `to` along the profile's axis `across`
    /// with none of its corners between them, the spans it fills along the
    /// other: at the first depth and at the second.
    fn strips(&self, across: usize, from: f64, to: f64) -> Vec<(Span, Span)> {
        let along = 1 - across;
        let mut edges: Vec<(f64, f64)> = self
            .rings
            .iter()
            .flat_map(|ring| ring.iter().zip(ring.iter().cycle().skip(1)))
            .filter(|(a, b)| a[across].min(b[across]) <= from && to <= a[across].max(b[across]))
            .map(|(a, b)| {
                let at = |depth: f64| {
                    let t = (depth - a[across]) / (b[across] - a[across]);
                    a[along] + t * (b[along] - a[along])
                };
                (at(from), at(to))
            })
            .collect();
        edges.sort_by(|a, b| (a.0 + a.1).total_cmp(&(b.0 + b.1)));
        edges
            .as_chunks::<2>()
            .0
            .iter()
            .map(|[low, high]| ((low.0, high.0), (low.1, high.1)))
            .collect()
    }

    /// What it fills of the face between two depths through the host.
    fn patches(&self, axes: FaceAxes, from: f64, to: f64) -> Vec<Patch> {
        let through = place(axes.through());
        if through == 2 {
            if from < self.depth.0 || self.depth.1 < to {
                return Vec::new();
            }
            return vec![match self.rectangle() {
                Some(bounds) => {
                    let rect = [bounds[place(axes.length)], bounds[place(axes.height)]];
                    Patch::Band(rect, rect)
                }
                None => match Polygon::new(self.rings[0].clone(), self.rings[1..].to_vec()) {
                    Ok(polygon) => Patch::Outline(Arc::new(polygon)),
                    // Checked when it was read, before it was turned by
                    // rounding: an outline this near to touching itself is
                    // held to fill nothing.
                    Err(_) => return Vec::new(),
                },
            }];
        }
        // The face runs along the profile's other axis and the extrusion.
        self.strips(through, from, to)
            .into_iter()
            .map(|(near, far)| {
                let rect = |strip: Span| {
                    if axes.length == Axis::Extrusion {
                        [self.depth, strip]
                    } else {
                        [strip, self.depth]
                    }
                };
                Patch::Band(rect(near), rect(far))
            })
            .collect()
    }
}

/// The items cut through the host at every depth where one begins, ends or
/// has a corner; an error where they leave a gap.
fn layers(items: &[Item], axes: FaceAxes) -> Result<Vec<Layer>, Unavailable> {
    let through = place(axes.through());
    let mut depths: Vec<f64> = if through == 2 {
        items
            .iter()
            .flat_map(|item| [item.depth.0, item.depth.1])
            .collect()
    } else {
        items
            .iter()
            .flat_map(|item| item.rings.iter().flatten().map(|point| point[through]))
            .collect()
    };
    depths.sort_by(f64::total_cmp);
    depths.dedup();
    let mut layers: Vec<Layer> = Vec::new();
    // Where the last layer kept ends.
    let mut reached = depths.first().copied().unwrap_or(0.0);
    for pair in depths.windows(2) {
        let (from, to) = (pair[0], pair[1]);
        if to - from <= FLUSH {
            continue;
        }
        if from - reached > FLUSH {
            return Err(incomplete(
                "its outline has corners too close to be told apart",
            ));
        }
        let patches: Vec<Patch> = items
            .iter()
            .flat_map(|item| item.patches(axes, from, to))
            .collect();
        if patches.is_empty() {
            return Err(incomplete(message!(
                "its items do not form one plate: they leave a gap of {from} through it",
                from = crate::level_spacing::metres(to - from)
            )));
        }
        layers.push(Layer { from, to, patches });
        reached = to;
    }
    if layers.is_empty() {
        return Err(incomplete("it has no thickness"));
    }
    Ok(layers)
}

impl Layer {
    /// Whether the items hold `rect` at every depth of the layer.
    fn holds(&self, rect: Rect, axes: FaceAxes) -> bool {
        let mut bands = Vec::new();
        for patch in &self.patches {
            match patch {
                // Straight in between, a band holds at each depth what it
                // holds at both ends.
                Patch::Band(near, far) => bands
                    .push([0, 1].map(|side| {
                        (near[side].0.max(far[side].0), near[side].1.min(far[side].1))
                    })),
                Patch::Outline(outline) => {
                    let rect = if axes.length == Axis::ProfileX {
                        rect
                    } else {
                        [rect[1], rect[0]]
                    };
                    if outline.clearance(rect, 0).is_some() {
                        return true;
                    }
                }
            }
        }
        covered(rect, &bands)
    }

    /// The area of the face at `depth`.
    fn area(&self, depth: f64) -> Result<f64, Unavailable> {
        let t = (depth - self.from) / (self.to - self.from);
        let mut bands: Vec<Rect> = Vec::new();
        for patch in &self.patches {
            match patch {
                Patch::Band(near, far) => bands.push([0, 1].map(|side| {
                    (
                        near[side].0 + t * (far[side].0 - near[side].0),
                        near[side].1 + t * (far[side].1 - near[side].1),
                    )
                })),
                Patch::Outline(outline) if self.patches.len() == 1 => return Ok(outline.area()),
                Patch::Outline(_) => {
                    return Err(incomplete(
                        "its middle plane passes through several items, one of a free outline, \
                         so the face they fill together is not known",
                    ));
                }
            }
        }
        Ok(cells(&bands)
            .filter(|cell| bands.iter().any(|band| within(*cell, *band)))
            .map(|[length, height]| (length.1 - length.0) * (height.1 - height.0))
            .sum())
    }

    /// What it fills at its near or its far side: its bands and outlines.
    fn side(&self, far: bool) -> (Vec<Rect>, Vec<&Polygon>) {
        let (mut bands, mut outlines) = (Vec::new(), Vec::new());
        for patch in &self.patches {
            match patch {
                Patch::Band(first, second) => bands.push(if far { *second } else { *first }),
                Patch::Outline(outline) => outlines.push(outline.as_ref()),
            }
        }
        (bands, outlines)
    }
}

/// Whether two neighbouring layers fill the same of the face where they
/// meet.
fn alike(one: &Layer, next: &Layer) -> bool {
    let ((bands, outlines), (others, other_outlines)) = (one.side(true), next.side(false));
    outlines.len() == other_outlines.len()
        && outlines
            .iter()
            .all(|outline| other_outlines.iter().any(|other| same(outline, other)))
        && other_outlines
            .iter()
            .all(|other| outlines.iter().any(|outline| same(outline, other)))
        && bands.iter().all(|band| covered(*band, &others))
        && others.iter().all(|band| covered(*band, &bands))
}

/// Whether two outlines have the same corners in the same order, wherever
/// each starts and whichever way it runs, to within [`FLUSH`].
fn same(one: &Polygon, other: &Polygon) -> bool {
    let near = |a: &[f64; 2], b: &[f64; 2]| (0..2).all(|axis| (a[axis] - b[axis]).abs() <= FLUSH);
    let ring = |a: &Vec<[f64; 2]>, b: &Vec<[f64; 2]>| {
        a.len() == b.len()
            && (0..b.len()).any(|shift| {
                (0..a.len()).all(|index| near(&a[index], &b[(shift + index) % b.len()]))
                    || (0..a.len())
                        .all(|index| near(&a[index], &b[(shift + b.len() - index) % b.len()]))
            })
    };
    one.rings().len() == other.rings().len()
        && ring(&one.rings()[0], &other.rings()[0])
        && one.rings()[1..]
            .iter()
            .all(|void| other.rings()[1..].iter().any(|with| ring(void, with)))
}

fn within(cell: Rect, rect: Rect) -> bool {
    (0..2).all(|side| {
        let middle = f64::midpoint(cell[side].0, cell[side].1);
        rect[side].0 <= middle && middle <= rect[side].1
    })
}

/// The cells the sides of some rectangles cut the plane into.
fn cells(rects: &[Rect]) -> impl Iterator<Item = Rect> + use<> {
    let cuts = [0, 1].map(|side| {
        let mut cuts: Vec<f64> = rects
            .iter()
            .flat_map(|rect| [rect[side].0, rect[side].1])
            .collect();
        cuts.sort_by(f64::total_cmp);
        cuts.dedup();
        cuts
    });
    let [lengths, heights] = cuts;
    let spans = |cuts: Vec<f64>| {
        cuts.windows(2)
            .map(|cut| (cut[0], cut[1]))
            .collect::<Vec<_>>()
    };
    let heights = spans(heights);
    spans(lengths).into_iter().flat_map(move |length| {
        heights
            .clone()
            .into_iter()
            .map(move |height| [length, height])
    })
}

/// Whether `bands` together cover `rect`, leaving out what is no wider than
/// [`FLUSH`].
fn covered(rect: Rect, bands: &[Rect]) -> bool {
    let clipped: Vec<Rect> = bands
        .iter()
        .map(|band| {
            [0, 1].map(|side| {
                (
                    band[side].0.clamp(rect[side].0, rect[side].1),
                    band[side].1.clamp(rect[side].0, rect[side].1),
                )
            })
        })
        .chain([rect])
        .collect();
    cells(&clipped)
        .filter(|cell| cell.iter().all(|side| side.1 - side.0 > FLUSH))
        .all(|cell| bands.iter().any(|band| within(cell, *band)))
}
