//! GML geometry as polygons over shared vertices.
//!
//! GML states every ring's coordinates in full and shares a surface by
//! reference (`xlink:href="#id"`), as a solid does its walls and two building
//! parts the wall between them. A reference is followed within the document
//! only, and one leading back to where it stands is refused. Vertices written
//! as equal numbers are one, so faces that meet share their edge.

use std::collections::{BTreeMap, HashMap};
use std::ops::Range;

use axioval_city::{Lod, Polygon, Stated, StatedKind};

use crate::xml::{Key, Node, Space};

/// The deepest geometries may nest, references followed.
const MAX_NESTING: usize = 64;

/// The most faces read for each element of the document, a shared one counted
/// wherever it is used. A wall is shared by a few solids at most, while
/// references of references could make few elements any number of faces.
const FACES_PER_ELEMENT: usize = 8;

/// Why a geometry is not read.
#[derive(Debug)]
pub(crate) enum Unread {
    /// The document is wrong, and is refused as a whole.
    Malformed(String),
    /// The geometry is of a kind not read, or bounds no surface as written, so
    /// its object has no shape.
    Kind(String),
}

fn malformed(why: impl Into<String>) -> Unread {
    Unread::Malformed(why.into())
}

/// Vertices gathered, those written as equal numbers taken once.
#[derive(Default)]
pub(crate) struct Pool {
    pub(crate) vertices: Vec<[f64; 3]>,
    known: HashMap<[u64; 3], u32>,
}

impl Pool {
    fn add(&mut self, vertex: [f64; 3]) -> Result<u32, Unread> {
        // The sum takes zero's sign away, so its two writings are equal.
        let key = vertex.map(|value| (value + 0.0).to_bits());
        if let Some(index) = self.known.get(&key) {
            return Ok(*index);
        }
        let index = u32::try_from(self.vertices.len())
            .map_err(|_| malformed("the document has too many vertices"))?;
        self.vertices.push(vertex);
        self.known.insert(key, index);
        Ok(index)
    }
}

/// Reads geometries of one document.
pub(crate) struct Reader<'a> {
    by_id: &'a HashMap<&'a str, &'a Node>,
    /// The vertices of the city's coordinates.
    pub(crate) city: Pool,
    /// The vertices of templates, each in its own coordinates.
    pub(crate) library: Pool,
    pub(crate) templates: Vec<Stated>,
    /// The templates read already, by the geometry element they are of.
    placed: HashMap<*const Node, Range<usize>>,
    /// Whether a template is read, so vertices are its own.
    in_library: bool,
    /// The elements being read, to find a reference leading back.
    open: Vec<*const Node>,
    faces: usize,
    most_faces: usize,
}

/// Which of a face's sides is out, and how many numbers a position has.
#[derive(Clone, Copy)]
struct Context {
    flipped: bool,
    dimension: usize,
}

impl<'a> Reader<'a> {
    /// A reader of a document of `elements` elements, those with an id
    /// `by_id`.
    pub(crate) fn new(by_id: &'a HashMap<&'a str, &'a Node>, elements: usize) -> Self {
        Self {
            by_id,
            city: Pool::default(),
            library: Pool::default(),
            templates: Vec::new(),
            placed: HashMap::new(),
            in_library: false,
            open: Vec::new(),
            faces: 0,
            most_faces: elements.saturating_mul(FACES_PER_ELEMENT),
        }
    }

    /// The element `property` refers to by `xlink:href`, if it does.
    pub(crate) fn target(&self, property: &Node) -> Result<Option<&'a Node>, String> {
        let Some(href) = property.attribute(Key::Href) else {
            return Ok(None);
        };
        let id = href.strip_prefix('#').ok_or_else(|| {
            message!(
                "a `{name}` refers to `{href}`, outside the document, which is not read",
                name = property.name,
                href
            )
        })?;
        self.by_id.get(id).copied().map(Some).ok_or_else(|| {
            message!(
                "a `{name}` refers to `{href}`, no element",
                name = property.name,
                href
            )
        })
    }

    /// What `property` holds: its element, or the one it refers to.
    fn held(&self, property: &'a Node) -> Result<Vec<&'a Node>, Unread> {
        if !property.children.is_empty() {
            return Ok(property.children.iter().collect());
        }
        match self.target(property).map_err(Unread::Malformed)? {
            Some(target) => Ok(vec![target]),
            None => Err(malformed(message!(
                "a `{name}` holds no geometry and refers to none",
                name = property.name
            ))),
        }
    }

    /// Reads within `node`, refusing it where it is being read already.
    pub(crate) fn within<T>(
        &mut self,
        node: &Node,
        read: impl FnOnce(&mut Self) -> Result<T, Unread>,
    ) -> Result<T, Unread> {
        let at = std::ptr::from_ref(node);
        if self.open.contains(&at) {
            return Err(malformed(message!(
                "a reference leads from {label} back to itself",
                label = node.label()
            )));
        }
        if self.open.len() >= MAX_NESTING {
            return Err(malformed(message!(
                "references nest more than {MAX_NESTING} deep at {label}",
                MAX_NESTING,
                label = node.label()
            )));
        }
        self.open.push(at);
        let result = read(self);
        self.open.pop();
        result
    }

    /// What the geometry property `property` states.
    pub(crate) fn property(&mut self, property: &'a Node) -> Result<Vec<StatedKind>, Unread> {
        let context = Context {
            flipped: false,
            dimension: 3,
        }
        .under(property)?;
        let mut stated = Vec::new();
        for geometry in self.held(property)? {
            stated.extend(self.geometry(geometry, context)?);
        }
        Ok(stated)
    }

    fn geometry(&mut self, node: &'a Node, context: Context) -> Result<Vec<StatedKind>, Unread> {
        if node.space != Space::Gml {
            return Err(Unread::Kind(message!(
                "a `{name}` is no GML geometry",
                name = node.name
            )));
        }
        let context = context.under(node)?;
        self.within(node, |reader| match &*node.name {
            "Point" | "MultiPoint" | "LineString" | "Curve" | "MultiCurve" | "CompositeCurve"
            | "OrientableCurve" => Ok(vec![StatedKind::Pointwise]),
            "Solid" => Ok(vec![StatedKind::Solids(vec![reader.solid(node, context)?])]),
            "MultiSolid" | "CompositeSolid" => {
                let mut solids = Vec::new();
                for member in members(node, &["solidMember", "solidMembers"]) {
                    for solid in reader.held(member)? {
                        for kind in reader.geometry(solid, context)? {
                            match kind {
                                StatedKind::Solids(more) => solids.extend(more),
                                _ => {
                                    return Err(malformed(message!(
                                        "{label} has a member that is no solid",
                                        label = node.label()
                                    )));
                                }
                            }
                        }
                    }
                }
                Ok(vec![StatedKind::Solids(solids)])
            }
            "MultiGeometry" => {
                let mut all = Vec::new();
                for member in members(node, &["geometryMember", "geometryMembers"]) {
                    for geometry in reader.held(member)? {
                        all.extend(reader.geometry(geometry, context)?);
                    }
                }
                Ok(all)
            }
            _ => {
                let mut faces = Vec::new();
                reader.faces_of(node, context, &mut faces)?;
                Ok(vec![StatedKind::Surfaces(faces)])
            }
        })
    }

    /// Every shell's faces, the outer one's first.
    fn solid(&mut self, node: &'a Node, context: Context) -> Result<Vec<Polygon>, Unread> {
        let mut faces = Vec::new();
        if node.child("exterior").is_none() {
            return Err(malformed(message!(
                "{label} has no `exterior`",
                label = node.label()
            )));
        }
        for name in ["exterior", "interior"] {
            for shell in members(node, &[name]) {
                for surface in self.held(shell)? {
                    self.surface(surface, context, &mut faces)?;
                }
            }
        }
        Ok(faces)
    }

    fn surface(
        &mut self,
        node: &'a Node,
        context: Context,
        faces: &mut Vec<Polygon>,
    ) -> Result<(), Unread> {
        if node.space != Space::Gml {
            return Err(Unread::Kind(message!(
                "a `{name}` is no GML surface",
                name = node.name
            )));
        }
        let context = context.under(node)?;
        self.within(node, |reader| reader.faces_of(node, context, faces))
    }

    /// The faces of a surface element, the element itself already entered.
    fn faces_of(
        &mut self,
        node: &'a Node,
        context: Context,
        faces: &mut Vec<Polygon>,
    ) -> Result<(), Unread> {
        // An empty composite counts too, or a chain of them would be free.
        self.faces += 1;
        if self.faces > self.most_faces {
            return Err(malformed(message!(
                "its geometries, references followed, have more than {most_faces} faces, {FACES_PER_ELEMENT} for each of its elements",
                most_faces = self.most_faces,
                FACES_PER_ELEMENT
            )));
        }
        match &*node.name {
            "Polygon" | "PolygonPatch" | "Triangle" | "Rectangle" => {
                faces.push(self.polygon(node, context)?);
            }
            "OrientableSurface" => {
                let flipped = match node.attribute(Key::Orientation) {
                    None | Some("+") => context.flipped,
                    Some("-") => !context.flipped,
                    Some(other) => {
                        return Err(malformed(message!(
                            "{label} has the orientation `{other}`, neither `+` nor `-`",
                            label = node.label(),
                            other
                        )));
                    }
                };
                let base = node.child("baseSurface").ok_or_else(|| {
                    malformed(message!(
                        "{label} has no `baseSurface`",
                        label = node.label()
                    ))
                })?;
                for surface in self.held(base)? {
                    self.surface(surface, Context { flipped, ..context }, faces)?;
                }
            }
            "MultiSurface" | "CompositeSurface" | "Shell" => {
                for member in members(node, &["surfaceMember", "surfaceMembers"]) {
                    for surface in self.held(member)? {
                        self.surface(surface, context, faces)?;
                    }
                }
            }
            "Surface" | "PolyhedralSurface" | "TriangulatedSurface" | "Tin" => {
                for patches in members(node, &["patches", "polygonPatches", "trianglePatches"]) {
                    for patch in &patches.children {
                        self.surface(patch, context, faces)?;
                    }
                }
            }
            other => {
                return Err(Unread::Kind(message!(
                    "its geometry holds a `{other}`, which is not read",
                    other
                )));
            }
        }
        Ok(())
    }

    fn polygon(&mut self, node: &'a Node, context: Context) -> Result<Polygon, Unread> {
        let mut rings = Vec::new();
        for name in ["exterior", "interior"] {
            for boundary in members(node, &[name]) {
                let [ring] = boundary.children.as_slice() else {
                    return Err(malformed(message!(
                        "an `{name}` of {label} holds no single ring",
                        name,
                        label = node.label()
                    )));
                };
                if !ring.is_gml("LinearRing") {
                    return Err(Unread::Kind(message!(
                        "its geometry holds a `{name}` for a ring, which is not read",
                        name = ring.name
                    )));
                }
                let mut ring = self
                    .ring(ring, context.under(ring)?)
                    .map_err(|why| match why {
                        Unread::Malformed(why) => malformed(message!(
                            "a ring of {label}: {why}",
                            label = node.label(),
                            why
                        )),
                        Unread::Kind(why) => Unread::Kind(message!(
                            "a ring of {label}: {why}",
                            label = node.label(),
                            why
                        )),
                    })?;
                if context.flipped {
                    ring.reverse();
                }
                rings.push(ring);
            }
            if rings.is_empty() {
                return Err(malformed(message!(
                    "{label} has no `exterior`",
                    label = node.label()
                )));
            }
        }
        let holes = rings.split_off(1);
        let outer = rings.remove(0);
        Ok(Polygon { outer, holes })
    }

    /// A ring's vertices, the last, which repeats the first, left out. One
    /// that does not close leaves its object without a shape: which edge
    /// closes it, or which corner is missing, is not stated.
    fn ring(&mut self, ring: &Node, context: Context) -> Result<Vec<u32>, Unread> {
        let mut numbers = Vec::new();
        for positions in &ring.children {
            match &*positions.name {
                "posList" | "pos" => {
                    let context = context.under(positions)?;
                    if context.dimension != 3 {
                        return Err(malformed(message!(
                            "its positions have {dimension} numbers, and a city model's have three",
                            dimension = context.dimension
                        )));
                    }
                    numbers.extend(self::numbers(positions.text()).map_err(Unread::Malformed)?);
                }
                other => {
                    return Err(Unread::Kind(message!(
                        "its geometry states positions by `{other}`, which is not read",
                        other
                    )));
                }
            }
        }
        let (points, rest) = numbers.as_chunks::<3>();
        if !rest.is_empty() {
            return Err(malformed(message!(
                "it has {numbers} numbers, no whole positions",
                numbers = numbers.len()
            )));
        }
        let pool = if self.in_library {
            &mut self.library
        } else {
            &mut self.city
        };
        let mut vertices = points
            .iter()
            .map(|point| pool.add(*point))
            .collect::<Result<Vec<u32>, Unread>>()?;
        if vertices.len() < 4 {
            return Err(Unread::Kind(message!(
                "it has {vertices} positions, fewer than four",
                vertices = vertices.len()
            )));
        }
        if vertices.pop().as_ref() != vertices.first() {
            return Err(Unread::Kind("it does not end where it starts".into()));
        }
        Ok(vertices)
    }

    /// The instances an implicit geometry's `property` states at `lod`.
    pub(crate) fn implicit(
        &mut self,
        property: &'a Node,
        lod: Option<Lod>,
    ) -> Result<Vec<Stated>, Unread> {
        let mut stated = Vec::new();
        for implicit in self.held(property)? {
            if &*implicit.name != "ImplicitGeometry" {
                return Err(malformed(message!(
                    "a `{name}` holds a `{name_2}`, no implicit geometry",
                    name = property.name,
                    name_2 = implicit.name
                )));
            }
            // 2.0 and 3.0 name it differently.
            let relative = implicit
                .child("relativeGMLGeometry")
                .or_else(|| implicit.child("relativeGeometry"));
            let Some(relative) = relative else {
                return Err(Unread::Kind(
                    "its shape is in a library file, which is not read".into(),
                ));
            };
            let at = implicit
                .child("referencePoint")
                .ok_or_else(|| malformed("an implicit geometry has no `referencePoint`"))?;
            let at = self.point(at)?;
            let matrix = match implicit.child("transformationMatrix") {
                None => IDENTITY,
                Some(matrix) => numbers(matrix.text())
                    .map_err(Unread::Malformed)?
                    .try_into()
                    .map_err(|_| malformed("a `transformationMatrix` has not 16 numbers"))?,
            };
            #[allow(clippy::float_cmp)] // The affine row as written.
            let affine = matrix[12..] == [0.0, 0.0, 0.0, 1.0];
            if !affine {
                return Err(malformed("a `transformationMatrix` is not affine"));
            }
            for template in self.template(relative)? {
                stated.push(Stated {
                    lod,
                    kind: StatedKind::Instance {
                        template,
                        at,
                        matrix,
                    },
                });
            }
        }
        Ok(stated)
    }

    fn point(&mut self, property: &'a Node) -> Result<u32, Unread> {
        let held = self.held(property)?;
        let position = match held.as_slice() {
            [point] if point.is_gml("Point") => point.child("pos"),
            _ => None,
        };
        let position =
            position.ok_or_else(|| malformed("a `referencePoint` states no `pos` of a `Point`"))?;
        let [x, y, z] = numbers(position.text()).map_err(Unread::Malformed)?[..] else {
            return Err(malformed("a `referencePoint` has not three numbers"));
        };
        self.city.add([x, y, z])
    }

    /// The templates of the geometry `relative` holds, read once however
    /// often it is placed.
    fn template(&mut self, relative: &'a Node) -> Result<Range<usize>, Unread> {
        let held = self.held(relative)?;
        let [geometry] = held.as_slice() else {
            return Err(malformed(message!(
                "a `{name}` holds no single geometry",
                name = relative.name
            )));
        };
        let key = std::ptr::from_ref(*geometry);
        if let Some(known) = self.placed.get(&key) {
            return Ok(known.clone());
        }
        let context = Context {
            flipped: false,
            dimension: 3,
        };
        self.in_library = true;
        let read = self.geometry(geometry, context);
        self.in_library = false;
        let first = self.templates.len();
        self.templates
            .extend(read?.into_iter().map(|kind| Stated { lod: None, kind }));
        let range = first..self.templates.len();
        self.placed.insert(key, range.clone());
        Ok(range)
    }
}

const IDENTITY: [f64; 16] = [
    1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
];

impl Context {
    fn under(self, node: &Node) -> Result<Self, Unread> {
        let dimension = match node.attribute(Key::Dimension) {
            None => self.dimension,
            Some(text) => text.parse().map_err(|_| {
                malformed(message!("an `srsDimension` is `{text}`, no number", text))
            })?,
        };
        Ok(Self { dimension, ..self })
    }
}

/// The GML children of `node` named one of `names`, in order.
fn members<'n, 'm>(
    node: &'n Node,
    names: &'m [&'m str],
) -> impl Iterator<Item = &'n Node> + use<'n, 'm> {
    node.children
        .iter()
        .filter(move |child| child.space == Space::Gml && names.contains(&&*child.name))
}

/// The finite numbers of a list.
pub(crate) fn numbers(text: &str) -> Result<Vec<f64>, String> {
    text.split_ascii_whitespace()
        .map(|number| {
            number
                .parse()
                .ok()
                .filter(|value: &f64| value.is_finite())
                .ok_or_else(|| message!("`{number}` is no finite number", number))
        })
        .collect()
}

/// The geometries of an object by level of detail, those of its bounding
/// surfaces apart: they restate faces of its solid, or are all it has.
#[derive(Default)]
pub(crate) struct Levels {
    pub(crate) own: Vec<Stated>,
    pub(crate) bounding: BTreeMap<Lod, Vec<Polygon>>,
}

impl Levels {
    /// Every geometry: the object's own, and at each level the faces of its
    /// bounding surfaces none of them states.
    pub(crate) fn finish(self) -> Vec<Stated> {
        let mut all = self.own;
        for (lod, faces) in self.bounding {
            let mut known: std::collections::HashSet<Vec<Vec<u32>>> = all
                .iter()
                .filter(|stated| stated.lod == Some(lod))
                .flat_map(|stated| match &stated.kind {
                    StatedKind::Surfaces(faces) => faces.iter().collect::<Vec<_>>(),
                    StatedKind::Solids(solids) => solids.iter().flatten().collect(),
                    _ => Vec::new(),
                })
                .map(face_key)
                .collect();
            let more: Vec<Polygon> = faces
                .into_iter()
                .filter(|face| known.insert(face_key(face)))
                .collect();
            if !more.is_empty() {
                all.push(Stated {
                    lod: Some(lod),
                    kind: StatedKind::Surfaces(more),
                });
            }
        }
        all
    }
}

/// A face by its vertices alone, whichever it starts at and whichever way
/// round it runs.
fn face_key(face: &Polygon) -> Vec<Vec<u32>> {
    let mut rings: Vec<Vec<u32>> = face
        .rings()
        .map(|ring| {
            let start = (0..ring.len())
                .min_by_key(|index| ring[*index])
                .unwrap_or(0);
            let onwards: Vec<u32> = ring[start..]
                .iter()
                .chain(&ring[..start])
                .copied()
                .collect();
            let mut back = onwards.clone();
            if let Some(rest) = back.get_mut(1..) {
                rest.reverse();
            }
            onwards.min(back)
        })
        .collect();
    if let Some(holes) = rings.get_mut(1..) {
        holes.sort_unstable();
    }
    rings
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_face_is_one_whichever_way_it_is_written() {
        let face = |outer: &[u32]| Polygon {
            outer: outer.to_vec(),
            holes: Vec::new(),
        };
        let key = face_key(&face(&[4, 7, 2, 9]));
        assert_eq!(key, face_key(&face(&[2, 9, 4, 7])));
        assert_eq!(key, face_key(&face(&[9, 2, 7, 4])));
        assert_ne!(key, face_key(&face(&[4, 2, 7, 9])));
    }

    #[test]
    fn numbers_are_finite() {
        assert_eq!(numbers(" 1 -2.5\n3e2 ").unwrap(), [1.0, -2.5, 300.0]);
        for text in ["1,5", "NaN", "inf", "1 x"] {
            assert!(numbers(text).is_err(), "{text}");
        }
    }
}
