//! Whether an object's body is closed and in one piece (#660).

use axioval_ir::{Evidence, ObjectId};

/// What is wrong with a body's surface, if anything.
///
/// Edges, faces and pairs of faces are those of the mesh the host made of the
/// body, so how many there are depends on it; that there are none does not.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BodyQuality {
    pub object: ObjectId,
    /// Whether every piece of the surface encloses a volume.
    pub closed: bool,
    /// The edges no face, or no face the other way round, carries on from.
    pub open_edges: u64,
    /// How many parts do not touch, `(least, most)`; a hollow inside one is
    /// none of its own.
    pub pieces: (u64, u64),
    /// The pairs of faces that cross, or lie on one another facing the same
    /// way, `(least, most)`.
    pub crossings: (u64, u64),
    /// The faces without area.
    pub flat_faces: u64,
    /// Exact where the mesh is the body's exact shape.
    pub evidence: Evidence,
}
