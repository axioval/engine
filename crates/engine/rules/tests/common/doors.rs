//! Door leaves as an object-frame service states them, for capabilities
//! that read door swings.

use std::collections::BTreeMap;
use std::sync::Arc;

use axioval_engine::{
    ClearanceOutcome, ClearanceRequest, ContainmentEvidence, ContainmentOutcome,
    ContainmentRequest, DoorLeaf, DoorLeaves, DoorLeavesError, FreeAreaEvidence, FreeAreaRequest,
    FreeSpaceError, FreeSpaceService, FreeSpaceServiceHandle, HingeSide, LeafMotion, LeafPosition,
    MetricDirection, MetricFrame, MetricPoint, ObjectFrame, ObjectFrameError, ObjectFrameService,
    ObjectFrameServiceHandle, ObjectFront, PlacementOutcome, PlacementRequest, SourceSnapshot,
    SwingSector, UnplacedLeaf,
};
use axioval_ir::{Evidence, ObjectId};

use super::{id, source};

fn direction(vector: [f64; 3]) -> MetricDirection {
    MetricDirection::try_new(vector).unwrap()
}

/// Doors by local id: their leaves, or why they are unknown. Objects not
/// listed are not doors. An object is placed only where [`Doors::placed`]
/// says where.
pub struct Doors {
    placed: BTreeMap<ObjectId, ObjectFrame>,
    snapshots: Vec<SourceSnapshot>,
    leaves: BTreeMap<ObjectId, Result<DoorLeaves, DoorLeavesError>>,
}

impl Default for Doors {
    fn default() -> Self {
        Self {
            placed: BTreeMap::new(),
            snapshots: vec![SourceSnapshot::try_new(source(), "r1", "sha256:1").unwrap()],
            leaves: BTreeMap::new(),
        }
    }
}

/// One hinged leaf `width` wide, hinged at `hinge`, closed towards
/// `closed` and opening towards `open` (both horizontal).
pub fn hinged(
    hinge: [f64; 3],
    closed: [f64; 3],
    open: [f64; 3],
    width: f64,
    double: bool,
) -> DoorLeaf {
    let side = if closed[0] * open[1] - closed[1] * open[0] > 0.0 {
        HingeSide::Left
    } else {
        HingeSide::Right
    };
    let sector =
        SwingSector::try_new(hinge, width, direction(closed), direction(open), double).unwrap();
    DoorLeaf::try_new(
        LeafPosition::NotDefined,
        if double {
            LeafMotion::DoubleSwing
        } else {
            LeafMotion::Swing
        },
        hinge,
        direction(closed),
        direction(open),
        direction([0.0, 0.0, 1.0]),
        width,
        Some(0.04),
        Some(side),
        Some(sector),
    )
    .unwrap()
}

/// One sliding leaf from `origin` along `along`.
pub fn sliding(origin: [f64; 3], along: [f64; 3], width: f64) -> DoorLeaf {
    let along = direction(along);
    let [x, y, _] = along.components();
    DoorLeaf::try_new(
        LeafPosition::NotDefined,
        LeafMotion::Slide(along),
        origin,
        along,
        direction([-y, x, 0.0]),
        direction([0.0, 0.0, 1.0]),
        width,
        None,
        None,
        None,
    )
    .unwrap()
}

/// One bottom-hung window panel `width` wide and `height` high, its bottom
/// hinge from `hinge` along +x, tilting open towards +y.
pub fn bottom_hung(hinge: [f64; 3], width: f64, height: f64) -> DoorLeaf {
    let (along, open, up) = (
        direction([1.0, 0.0, 0.0]),
        direction([0.0, 1.0, 0.0]),
        direction([0.0, 0.0, 1.0]),
    );
    DoorLeaf::try_new(
        LeafPosition::NotDefined,
        LeafMotion::Tilt,
        hinge,
        along,
        open,
        up,
        width,
        None,
        None,
        None,
    )
    .unwrap()
    .with_height(height)
    .unwrap()
    .with_tilt(SwingSector::try_new(hinge, height, up, open, false).unwrap())
    .unwrap()
}

impl Doors {
    /// `local` is a door with `leaves`, `overall` wide with a lining
    /// `lining` thick.
    pub fn door(
        mut self,
        local: &str,
        leaves: Vec<DoorLeaf>,
        overall: f64,
        lining: Option<f64>,
    ) -> Self {
        let door = id(local);
        let answer = DoorLeaves::try_new(
            door.clone(),
            "TEST",
            overall,
            lining,
            leaves,
            Evidence::exact(source(), format!("leaves:{local}")),
        )
        .unwrap();
        self.leaves.insert(door, Ok(answer));
        self
    }

    /// `local` is a door operated as `operation`, with one hinged leaf as
    /// wide as the door and no lining stated.
    pub fn operated(mut self, local: &str, operation: &str, overall: f64) -> Self {
        let door = id(local);
        let leaf = hinged([0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], overall, false);
        let answer = DoorLeaves::try_new(
            door.clone(),
            operation,
            overall,
            None,
            vec![leaf],
            Evidence::exact(source(), format!("leaves:{local}")),
        )
        .unwrap();
        self.leaves.insert(door, Ok(answer));
        self
    }

    /// `local` is a door `overall` metres wide whose one swinging leaf,
    /// `width` metres wide and 0.04 m thick, is stated at `MIDDLE`, which
    /// does not place it (#378).
    pub fn unplaced(self, local: &str, overall: f64, lining: Option<f64>, width: f64) -> Self {
        let leaf = UnplacedLeaf::try_new(
            id(local),
            overall,
            lining,
            LeafPosition::Middle,
            LeafMotion::Swing,
            width,
            Some(0.04),
            "UnplacedPanel { set: EntityId(1) }",
            Evidence::exact(source(), format!("unplaced:{local}")),
        )
        .unwrap();
        self.unknown(local, DoorLeavesError::Unplaced(Box::new(leaf)))
    }

    /// `local` is a door whose leaves cannot be read.
    pub fn unknown(mut self, local: &str, error: DoorLeavesError) -> Self {
        self.leaves.insert(id(local), Err(error));
        self
    }

    /// `local` is placed at `origin`, turned by `degrees` anticlockwise.
    #[allow(dead_code)]
    pub fn placed(mut self, local: &str, origin: [f64; 3], degrees: f64) -> Self {
        let (sin, cos) = degrees.to_radians().sin_cos();
        let frame = MetricFrame::try_new(
            MetricPoint::try_new(id(local), origin).unwrap(),
            direction([cos, sin, 0.0]),
            direction([-sin, cos, 0.0]),
            direction([0.0, 0.0, 1.0]),
        )
        .unwrap();
        let frame = ObjectFrame::try_new(
            id(local),
            frame,
            ObjectFront::NotStated,
            Evidence::exact(source(), format!("placement:{local}")),
        )
        .unwrap();
        self.placed.insert(id(local), frame);
        self
    }

    pub fn handle(self) -> ObjectFrameServiceHandle {
        ObjectFrameServiceHandle::new(Arc::new(self))
    }
}

impl ObjectFrameService for Doors {
    fn source_snapshots(&self) -> &[SourceSnapshot] {
        &self.snapshots
    }

    fn object_frame(&self, object: &ObjectId) -> Result<ObjectFrame, ObjectFrameError> {
        self.placed
            .get(object)
            .cloned()
            .ok_or_else(|| ObjectFrameError::NotPlaced(object.clone()))
    }

    fn leaves(&self, door: &ObjectId) -> Result<DoorLeaves, DoorLeavesError> {
        self.leaves
            .get(door)
            .cloned()
            .unwrap_or_else(|| Err(DoorLeavesError::NotADoor(door.clone())))
    }
}

/// Spaces as plan rectangles, answering only whether a footprint's centre
/// lies in one: enough for the probes a door's swing is judged by.
#[derive(Default)]
pub struct Rooms(BTreeMap<ObjectId, ([f64; 2], [f64; 2])>);

impl Rooms {
    pub fn room(mut self, local: &str, low: [f64; 2], high: [f64; 2]) -> Self {
        self.0.insert(id(local), (low, high));
        self
    }

    pub fn handle(self) -> FreeSpaceServiceHandle {
        FreeSpaceServiceHandle::new(Arc::new(self))
    }
}

impl FreeSpaceService for Rooms {
    fn assess_clearance(&self, _: &ClearanceRequest) -> Result<ClearanceOutcome, FreeSpaceError> {
        Err(FreeSpaceError::Unavailable(
            "rooms answer containment only".into(),
        ))
    }
    fn find_placement(&self, _: &PlacementRequest) -> Result<PlacementOutcome, FreeSpaceError> {
        Err(FreeSpaceError::Unavailable(
            "rooms answer containment only".into(),
        ))
    }
    fn measure_free_area(&self, _: &FreeAreaRequest) -> Result<FreeAreaEvidence, FreeSpaceError> {
        Err(FreeSpaceError::Unavailable(
            "rooms answer containment only".into(),
        ))
    }
    fn assess_containment(
        &self,
        request: &ContainmentRequest,
    ) -> Result<ContainmentOutcome, FreeSpaceError> {
        let [x, y, _] = request.frame().origin().coordinates_metres();
        let mut inside = false;
        for scope in request.scopes() {
            let (low, high) = self
                .0
                .get(scope)
                .ok_or_else(|| FreeSpaceError::MissingGeometry(Box::new(scope.clone())))?;
            inside |= low[0] < x && x < high[0] && low[1] < y && y < high[1];
        }
        let proof =
            ContainmentEvidence::try_new(request.clone(), Evidence::exact(source(), "rooms"))?;
        Ok(if inside {
            ContainmentOutcome::Inside(proof)
        } else {
            ContainmentOutcome::Outside(proof)
        })
    }
}
