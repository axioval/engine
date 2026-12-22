//! The surfaces a city object states, at one level of detail, as polygons a
//! host can mesh.
//!
//! Nothing here meshes or knows a kernel: a shape is picked at a level of
//! detail, its vertices taken less a base exactly ([`crate::decimal`]), and
//! each solid, and the loose surfaces together, handed over as polygons with
//! holes over positions of their own.

use axioval_ir::wording::Listed as _;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt;

use crate::CityRole;
use crate::decimal::{Axis, Decimal};
use crate::kinds;
use crate::model::CityModel;

/// A level of detail, `X` or `X.Y`; `2` and `2.0` are one.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct Lod {
    major: u8,
    minor: u8,
}

impl Lod {
    /// The level `text` writes, `None` when it is no `X` or `X.Y` of single
    /// digits.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let digit = |byte: u8| byte.is_ascii_digit().then(|| byte - b'0');
        match text.as_bytes() {
            [major] => Some(Self {
                major: digit(*major)?,
                minor: 0,
            }),
            [major, b'.', minor] => Some(Self {
                major: digit(*major)?,
                minor: digit(*minor)?,
            }),
            _ => None,
        }
    }
}

impl fmt::Display for Lod {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.minor {
            0 => write!(f, "{}", self.major),
            minor => write!(f, "{}.{minor}", self.major),
        }
    }
}

/// Which level of detail an object is measured at.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum LodChoice {
    /// The highest level each object states a surface at.
    #[default]
    Highest,
    /// The highest level of one major level: `2` takes 2.2 before 2.
    Major(u8),
    /// Exactly one level.
    Exactly(Lod),
}

impl LodChoice {
    /// `X` for a major level, `X.Y` for exactly one; `None` for anything
    /// else.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let lod = Lod::parse(text)?;
        Some(if text.len() == 1 {
            Self::Major(lod.major)
        } else {
            Self::Exactly(lod)
        })
    }

    fn admits(self, lod: Lod) -> bool {
        match self {
            Self::Highest => true,
            Self::Major(major) => lod.major == major,
            Self::Exactly(chosen) => lod == chosen,
        }
    }
}

/// A planar face: its outer ring and its holes, as positions' indices.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Polygon {
    /// The outer ring, not closed: its last vertex is joined to its first.
    pub outer: Vec<u32>,
    /// The holes, written the same way.
    pub holes: Vec<Vec<u32>>,
}

impl Polygon {
    /// The outer ring, then every hole.
    pub fn rings(&self) -> impl Iterator<Item = &Vec<u32>> {
        std::iter::once(&self.outer).chain(&self.holes)
    }
}

/// Surfaces stated together: one solid's shells, or an object's loose
/// surfaces. Vertices the file repeats at one place are one position.
#[derive(Clone, Debug, PartialEq)]
pub struct CityPiece {
    /// Whether the file states them as a solid's boundary.
    pub solid: bool,
    /// The positions, less the base they were asked for.
    pub positions: Vec<[f64; 3]>,
    /// The faces.
    pub polygons: Vec<Polygon>,
}

/// An object's surfaces at one level of detail.
#[derive(Clone, Debug, PartialEq)]
pub struct CityShape {
    /// The level taken.
    pub lod: Lod,
    /// The solids, then the loose surfaces, if any.
    pub pieces: Vec<CityPiece>,
}

/// Why an object has no shape to mesh.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Unshaped {
    /// The file states no body of it: no geometry, points or lines only, or
    /// a footprint (level of detail 0) of something that stands up.
    NoBody(String),
    /// It states one, but not at the level of detail chosen.
    OtherLod(String),
    /// Its geometry is stated, but cannot be read as faces.
    Unreadable(String),
}

impl fmt::Display for Unshaped {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoBody(why) | Self::OtherLod(why) | Self::Unreadable(why) => f.write_str(why),
        }
    }
}

/// A geometry as a file states it, its polygons over the model's vertices.
#[derive(Clone, Debug)]
pub struct Stated {
    /// Its level of detail; an instance may leave it to its template.
    pub lod: Option<Lod>,
    /// What it states.
    pub kind: StatedKind,
}

/// What a [`Stated`] geometry is.
#[derive(Clone, Debug)]
pub enum StatedKind {
    /// Points or lines, which bound nothing.
    Pointwise,
    /// Surfaces of no solid.
    Surfaces(Vec<Polygon>),
    /// Solids, each the faces of its outer shell, then of its inner ones.
    Solids(Vec<Vec<Polygon>>),
    /// A template placed at a vertex.
    Instance {
        /// The template's index.
        template: usize,
        /// The model's vertex it is placed at.
        at: u32,
        /// An affine matrix, row by row, applied to the template first.
        matrix: [f64; 16],
    },
    /// A shape the adapter does not read, and why: the object has a body,
    /// and nothing is known of it.
    Unread(String),
}

/// The vertices the geometries of a model index.
#[derive(Clone, Debug)]
pub enum Vertices {
    /// Whole steps of a grid: `translate + v * scale` along each axis.
    Grid {
        /// The step along each axis, positive.
        scale: [f64; 3],
        /// Where the steps start.
        translate: [f64; 3],
        /// The vertices, in steps.
        steps: Vec<[i64; 3]>,
    },
    /// Coordinates as written.
    Written(Vec<[f64; 3]>),
}

/// [`Vertices`] with the grid's steps read once.
#[derive(Debug)]
pub(crate) enum Coordinates {
    Grid([Axis; 3], Vec<[i64; 3]>),
    Written(Vec<[f64; 3]>),
}

impl Coordinates {
    pub(crate) fn of(vertices: Vertices) -> Result<Self, String> {
        match vertices {
            Vertices::Grid {
                scale,
                translate,
                steps,
            } => {
                let axis = |axis: usize| {
                    Axis::new(scale[axis], translate[axis]).ok_or_else(|| {
                        message!(
                            "axis {axis} is scaled by {axis_2}; a scale must be positive",
                            axis,
                            axis_2 = scale[axis]
                        )
                    })
                };
                Ok(Self::Grid([axis(0)?, axis(1)?, axis(2)?], steps))
            }
            Vertices::Written(vertices) => Ok(Self::Written(vertices)),
        }
    }

    pub(crate) fn len(&self) -> usize {
        match self {
            Self::Grid(_, steps) => steps.len(),
            Self::Written(vertices) => vertices.len(),
        }
    }

    /// The vertex `index` less `base`, each coordinate rounded once; `None`
    /// out of the range computed in.
    fn less(&self, index: usize, base: [Decimal; 3]) -> Option<[f64; 3]> {
        let mut point = [0.0; 3];
        for axis in 0..3 {
            point[axis] = match self {
                Self::Grid(axes, steps) => axes[axis].coordinate(steps[index][axis], base[axis])?,
                Self::Written(vertices) => Decimal::of(vertices[index][axis])?.less(base[axis])?,
            };
        }
        Some(point)
    }

    /// What tells the vertex `index` from one at another place.
    fn key(&self, index: usize) -> [i64; 3] {
        match self {
            Self::Grid(_, steps) => steps[index],
            // Equal numbers have equal bits, but for zero's sign.
            #[allow(clippy::cast_possible_wrap)]
            Self::Written(vertices) => vertices[index].map(|v| (v + 0.0).to_bits() as i64),
        }
    }

    /// The largest magnitude of any coordinate, zero without vertices.
    fn reach(&self) -> Option<f64> {
        let zero = Decimal::of(0.0)?;
        match self {
            Self::Grid(axes, steps) => {
                let mut reach = 0.0_f64;
                for (axis, step) in axes.iter().enumerate() {
                    let values = steps.iter().map(|vertex| vertex[axis]);
                    let (Some(low), Some(high)) = (values.clone().min(), values.max()) else {
                        return Some(0.0);
                    };
                    for vertex in [low, high] {
                        reach = reach.max(step.coordinate(vertex, zero)?.abs());
                    }
                }
                Some(reach)
            }
            Self::Written(vertices) => {
                let reach = vertices
                    .iter()
                    .flatten()
                    .fold(0.0_f64, |most, value| most.max(value.abs()));
                reach.is_finite().then_some(reach)
            }
        }
    }
}

/// What a geometry's indices stand for.
#[derive(Clone, Copy)]
struct Source<'a> {
    vertices: &'a Coordinates,
    templates: &'a [Stated],
    template_vertices: &'a [[f64; 3]],
}

/// Where a geometry's vertices are read from.
#[derive(Clone, Copy)]
enum Points<'a> {
    File,
    Template { at: [f64; 3], matrix: &'a [f64; 16] },
}

/// A vertex by what the file states, so equal ones are one position.
#[derive(Eq, Hash, PartialEq)]
enum Same {
    File([i64; 3]),
    Template([u64; 3]),
}

const OUT_OF_RANGE: &str = "a vertex lies out of the range coordinates are computed in";

impl Source<'_> {
    fn file_point(&self, index: u32, base: [Decimal; 3]) -> Result<[f64; 3], String> {
        self.vertices
            .less(index as usize, base)
            .ok_or_else(|| OUT_OF_RANGE.into())
    }

    /// `geometry` resolved to the one it instances, if it is an instance.
    fn resolve<'s>(
        &'s self,
        geometry: &'s Stated,
        base: [Decimal; 3],
    ) -> Result<(&'s StatedKind, Points<'s>), String> {
        match &geometry.kind {
            StatedKind::Instance {
                template,
                at,
                matrix,
            } => Ok((
                &self.templates[*template].kind,
                Points::Template {
                    at: self.file_point(*at, base)?,
                    matrix,
                },
            )),
            kind => Ok((kind, Points::File)),
        }
    }

    /// The level of detail of `geometry`, its template's for an instance.
    fn lod(&self, geometry: &Stated) -> Option<Lod> {
        match &geometry.kind {
            StatedKind::Instance { template, .. } => self.templates[*template].lod.or(geometry.lod),
            _ => geometry.lod,
        }
    }

    /// Whether `geometry` states a surface.
    fn has_surface(&self, geometry: &Stated) -> bool {
        let kind = match &geometry.kind {
            StatedKind::Instance { template, .. } => &self.templates[*template].kind,
            kind => kind,
        };
        match kind {
            StatedKind::Surfaces(surfaces) => !surfaces.is_empty(),
            StatedKind::Solids(solids) => solids.iter().any(|solid| !solid.is_empty()),
            StatedKind::Unread(_) => true,
            StatedKind::Pointwise | StatedKind::Instance { .. } => false,
        }
    }
}

/// Positions and faces gathered for one piece.
struct Gather<'a> {
    source: &'a Source<'a>,
    base: [Decimal; 3],
    known: HashMap<Same, u32>,
    /// The rings of faces that collapsed to a line.
    lines: Vec<Vec<u32>>,
    piece: CityPiece,
}

impl<'a> Gather<'a> {
    fn new(source: &'a Source<'a>, base: [Decimal; 3], solid: bool) -> Self {
        Self {
            source,
            base,
            known: HashMap::new(),
            lines: Vec::new(),
            piece: CityPiece {
                solid,
                positions: Vec::new(),
                polygons: Vec::new(),
            },
        }
    }

    fn vertex(&mut self, index: u32, points: Points<'_>) -> Result<u32, String> {
        let same = match points {
            Points::File => Same::File(self.source.vertices.key(index as usize)),
            // Each instance has its reference point, so equal bits there
            // are equal places.
            Points::Template { at, matrix } => {
                Same::Template(self.placed(index, at, matrix).map(f64::to_bits))
            }
        };
        if let Some(known) = self.known.get(&same) {
            return Ok(*known);
        }
        let point = match points {
            Points::File => self.source.file_point(index, self.base)?,
            Points::Template { at, matrix } => self.placed(index, at, matrix),
        };
        if !point.iter().all(|value| value.is_finite()) {
            return Err(OUT_OF_RANGE.into());
        }
        let new = u32::try_from(self.piece.positions.len())
            .map_err(|_| "it has too many vertices".to_owned())?;
        self.piece.positions.push(point);
        self.known.insert(same, new);
        Ok(new)
    }

    /// The template vertex `index` under `matrix` (row by row), at `at`.
    fn placed(&self, index: u32, at: [f64; 3], matrix: &[f64; 16]) -> [f64; 3] {
        let [x, y, z] = self.source.template_vertices[index as usize];
        std::array::from_fn(|row| {
            let m = &matrix[4 * row..4 * row + 4];
            at[row] + (m[0].mul_add(x, m[1].mul_add(y, m[2] * z)) + m[3])
        })
    }

    /// A ring over positions, a vertex repeated beside itself (and at the
    /// ring's two ends) taken once; one of fewer than three points has
    /// collapsed to a point or a line.
    fn ring(&mut self, ring: &[u32], points: Points<'_>) -> Result<Vec<u32>, String> {
        let mut kept = Vec::with_capacity(ring.len());
        for &index in ring {
            let vertex = self.vertex(index, points)?;
            if kept.last() != Some(&vertex) {
                kept.push(vertex);
            }
        }
        while kept.len() > 1 && kept.first() == kept.last() {
            kept.pop();
        }
        Ok(kept)
    }

    fn add(&mut self, polygons: &[Polygon], points: Points<'_>) -> Result<(), String> {
        for polygon in polygons {
            let outer = self.ring(&polygon.outer, points)?;
            if collapsed(&outer) {
                self.lines.push(outer);
                continue;
            }
            let mut holes = Vec::new();
            for hole in &polygon.holes {
                let hole = self.ring(hole, points)?;
                // A hole of no area takes nothing from its face.
                if !collapsed(&hole) {
                    holes.push(hole);
                }
            }
            self.piece.polygons.push(Polygon { outer, holes });
        }
        Ok(())
    }

    /// The piece. A face whose vertices fell together to a line, as rounding
    /// to whole millimetres does to a sliver, is left out where the line is
    /// an edge of other faces, so that no point of the surface is lost.
    fn finish(self) -> Result<CityPiece, String> {
        if self.lines.is_empty() {
            return Ok(self.piece);
        }
        let mut edges = BTreeSet::new();
        for ring in self.piece.polygons.iter().flat_map(Polygon::rings) {
            for (index, &from) in ring.iter().enumerate() {
                let to = ring[(index + 1) % ring.len()];
                edges.extend([(from, to), (to, from), (from, from)]);
            }
        }
        let kept = |line: &Vec<u32>| {
            line.iter()
                .enumerate()
                .all(|(index, &from)| edges.contains(&(from, line[(index + 1) % line.len()])))
        };
        if self.lines.iter().all(kept) {
            Ok(self.piece)
        } else {
            Err("a face has a ring of fewer than three different points".into())
        }
    }
}

fn collapsed(ring: &[u32]) -> bool {
    ring.iter().collect::<BTreeSet<_>>().len() < 3
}

impl CityModel {
    /// How the object `id` stands in space, `None` for no object.
    #[must_use]
    pub fn role(&self, id: &str) -> Option<CityRole> {
        self.objects.get(id).map(|object| kinds::role(&object.kind))
    }

    /// The children of `id` that are parts of its body: building, bridge
    /// and tunnel parts, installations and constructive elements, in id
    /// order. Rooms, storeys and furniture are not.
    #[must_use]
    pub fn parts(&self, id: &str) -> Vec<&str> {
        self.children(id)
            .filter(|child| {
                self.objects
                    .get(*child)
                    .is_some_and(|object| kinds::is_part(&object.kind))
            })
            .collect()
    }

    /// The first vertex, a place near the whole city
    /// to measure about; `None` for a file without vertices.
    #[must_use]
    pub fn anchor(&self) -> Option<[f64; 3]> {
        let zero = [Decimal::of(0.0)?; 3];
        (self.vertices.len() > 0)
            .then(|| self.source().file_point(0, zero).ok())
            .flatten()
    }

    /// The largest magnitude of any vertex's coordinates, in the file's
    /// unit; `None` when one is out of range.
    #[must_use]
    pub fn reach(&self) -> Option<f64> {
        self.vertices.reach()
    }

    /// The surfaces the object `id` states at the level of detail `choice`
    /// picks, their positions less `base`, each coordinate rounded once.
    ///
    /// Every geometry of the level is taken, each solid a piece of its own
    /// and the loose surfaces one piece. Level 0 is a footprint: it is the
    /// shape of a stretch of land, never of an object that stands up.
    ///
    /// # Errors
    ///
    /// Why the object has no shape ([`Unshaped`]).
    pub fn shape(
        &self,
        id: &str,
        choice: LodChoice,
        base: [f64; 3],
    ) -> Result<CityShape, Unshaped> {
        let source = self.source();
        let object = self
            .objects
            .get(id)
            .ok_or_else(|| Unshaped::NoBody("no city object".into()))?;
        let land = kinds::role(&object.kind) == CityRole::Land;
        if object.geometry.is_empty() {
            return Err(Unshaped::NoBody("the file states no geometry of it".into()));
        }
        // By level, highest last.
        let mut levels: BTreeMap<Lod, Vec<&Stated>> = BTreeMap::new();
        let mut footprint = false;
        for geometry in &object.geometry {
            if !source.has_surface(geometry) {
                continue;
            }
            let Some(lod) = source.lod(geometry) else {
                return Err(Unshaped::Unreadable(match &geometry.kind {
                    StatedKind::Unread(why) => why.clone(),
                    _ => "its geometry states no level of detail".into(),
                }));
            };
            if lod.major == 0 && !land {
                footprint = true;
                continue;
            }
            levels.entry(lod).or_default().push(geometry);
        }
        let Some((&lod, geometries)) = levels.iter().rev().find(|(lod, _)| choice.admits(**lod))
        else {
            return Err(if !levels.is_empty() {
                let stated: Vec<String> = levels.keys().map(ToString::to_string).collect();
                Unshaped::OtherLod(message!(
                    "it states no surface at the level of detail chosen, only at {stated}",
                    stated = stated.listed(", ")
                ))
            } else if footprint {
                Unshaped::NoBody(
                    "the file states only its footprint (level of detail 0), no body".into(),
                )
            } else {
                Unshaped::NoBody("the file states only points or lines of it, no surface".into())
            });
        };
        let base = base.map(Decimal::of);
        let [Some(x), Some(y), Some(z)] = base else {
            return Err(Unshaped::Unreadable(OUT_OF_RANGE.into()));
        };
        self.pieces(geometries, [x, y, z])
            .map(|pieces| CityShape { lod, pieces })
            .map_err(Unshaped::Unreadable)
    }

    fn source(&self) -> Source<'_> {
        Source {
            vertices: &self.vertices,
            templates: &self.templates,
            template_vertices: &self.template_vertices,
        }
    }

    fn pieces(&self, geometries: &[&Stated], base: [Decimal; 3]) -> Result<Vec<CityPiece>, String> {
        let source = self.source();
        let mut pieces = Vec::new();
        let mut loose = Gather::new(&source, base, false);
        for geometry in geometries {
            let (kind, points) = source.resolve(geometry, base)?;
            match kind {
                StatedKind::Surfaces(polygons) => loose.add(polygons, points)?,
                StatedKind::Solids(solids) => {
                    for polygons in solids.iter().filter(|solid| !solid.is_empty()) {
                        let mut solid = Gather::new(&source, base, true);
                        solid.add(polygons, points)?;
                        pieces.push(solid.finish()?);
                    }
                }
                StatedKind::Unread(why) => return Err(why.clone()),
                StatedKind::Pointwise | StatedKind::Instance { .. } => {}
            }
        }
        let loose = loose.finish()?;
        if !loose.polygons.is_empty() {
            pieces.push(loose);
        }
        Ok(pieces)
    }
}
