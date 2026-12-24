//! Structural grids (#591): every `IfcGrid` with its `UAxes`, `VAxes` and
//! `WAxes`, placed in the model.
//!
//! An axis follows a curve in the grid's own plane. Straight and circular ones
//! are read exactly as drawn: an `IfcPolyline` or `IfcIndexedPolyCurve` whose
//! points lie on one line, an `IfcLine` (without ends), an `IfcCircle`, an arc
//! index, an `IfcTrimmedCurve` of a line or a circle, and an
//! `IfcCompositeCurve` of one such segment. Any other curve is handed on by its
//! entity's name, never approximated. A grid that is not level has no plan and
//! is refused.

use std::f64::consts::TAU;
use std::sync::{Arc, OnceLock};

use axioval_engine::comparison::SURFACE_ROUNDING;
use axioval_engine::{
    GridAxis, GridCurve, GridError, ObjectFrameError, ObjectFrameService, SourceSnapshot,
    StructuralGrid, StructuralGridService,
};
use axioval_ir::{Evidence, ObjectId, PropertyValue, SourceId};
use ifc_model::{EntityId, Model, Value};

use crate::frames::IfcObjectFrames;
use crate::instance::Instance;
use crate::measure::si_value;
use crate::release::Release;

type P2 = [f64; 2];

pub(crate) struct IfcGrids {
    release: Release,
    model: Arc<Model>,
    snapshots: Arc<[SourceSnapshot]>,
    frames: IfcObjectFrames,
    /// Read from the model alone, so kept with it.
    grids: OnceLock<Result<Vec<StructuralGrid>, GridError>>,
}

/// Where a grid's plane lies: its origin and its first two axes in plan, and
/// the metres of one project length unit.
struct Plane {
    origin: P2,
    right: P2,
    forward: P2,
    metres: f64,
}

impl Plane {
    fn point(&self, [x, y]: P2) -> P2 {
        [0, 1].map(|axis| {
            self.origin[axis] + self.metres * (x * self.right[axis] + y * self.forward[axis])
        })
    }

    /// The angle in the model of a direction in the plane.
    fn angle(&self, angle: f64) -> f64 {
        let (s, c) = angle.sin_cos();
        let turned = [0, 1].map(|axis| c * self.right[axis] + s * self.forward[axis]);
        turned[1].atan2(turned[0])
    }

    /// Whether the plane looks down, so that turns run the other way.
    fn turned_over(&self) -> bool {
        self.right[0] * self.forward[1] - self.right[1] * self.forward[0] < 0.0
    }

    fn placed(&self, curve: GridCurve) -> GridCurve {
        match curve {
            GridCurve::Straight { from, to, endless } => GridCurve::Straight {
                from: self.point(from),
                to: self.point(to),
                endless,
            },
            GridCurve::Circular {
                centre,
                radius,
                start,
                sweep,
            } => GridCurve::Circular {
                centre: self.point(centre),
                radius: radius * self.metres,
                start: self.angle(if self.turned_over() {
                    start + sweep
                } else {
                    start
                }),
                sweep,
            },
            other @ GridCurve::Other(_) => other,
        }
    }
}

/// A basis curve of a trimmed one, by its own parameter.
enum Basis {
    /// `from + t·by`.
    Line { from: P2, by: P2 },
    /// `centre + radius·(cos t·x + sin t·y)`, `y` a quarter turn left of
    /// `x`, or right of it where `mirrored`.
    Circle {
        centre: P2,
        radius: f64,
        x: f64,
        mirrored: bool,
    },
}

impl IfcGrids {
    pub(crate) fn new(
        release: Release,
        model: Arc<Model>,
        snapshots: Arc<[SourceSnapshot]>,
    ) -> Self {
        Self {
            release,
            frames: IfcObjectFrames::new(release, model.clone(), snapshots.clone()),
            model,
            snapshots,
            grids: OnceLock::new(),
        }
    }

    fn instance(&self, id: EntityId) -> Result<Instance<'_>, String> {
        Instance::of(self.release, &self.model, id)
    }

    fn build(&self) -> Result<Vec<StructuralGrid>, GridError> {
        let mut grids = Vec::new();
        for id in self.model.ids_of_type("IfcGrid") {
            grids.push(self.grid(*id)?);
        }
        Ok(grids)
    }

    fn grid(&self, id: EntityId) -> Result<StructuralGrid, GridError> {
        let source = self.snapshots[0].source().clone();
        let unreadable = |why: String| GridError::Unreadable(message!("grid {id}: {why}", id, why));
        let grid = self.instance(id).map_err(unreadable)?;
        let plane = self.plane(&grid, &source).map_err(unreadable)?;
        let mut all = Vec::new();
        for (family, name) in ["UAxes", "VAxes", "WAxes"].into_iter().enumerate() {
            for axis in grid.references(name).map_err(unreadable)? {
                let read = || -> Result<GridAxis, String> {
                    let stated = self.instance(axis)?;
                    let Some(curve) = stated.reference("AxisCurve")? else {
                        return Err(message!("axis {id} follows no curve", id = stated.id));
                    };
                    let mut curve = plane.placed(self.curve(curve)?);
                    if matches!(stated.value("SameSense"), Some(Value::Bool(false)))
                        && let GridCurve::Straight { from, to, .. } = &mut curve
                    {
                        std::mem::swap(from, to);
                    }
                    Ok(GridAxis {
                        locator: stated.id.to_string(),
                        tag: stated.text(&["AxisTag"])?.filter(|tag| !tag.is_empty()),
                        family,
                        curve,
                    })
                };
                all.push(read().map_err(unreadable)?);
            }
        }
        let evidence = Evidence::exact(
            source.clone(),
            format!("ifc:{}:grid:{id}", self.snapshots[0].fingerprint()),
        );
        let name = grid.text(&["Name"]).map_err(unreadable)?;
        StructuralGrid::try_new(source, name, all, evidence)
    }

    fn plane(&self, grid: &Instance<'_>, source: &SourceId) -> Result<Plane, String> {
        let metres = match si_value(&self.model, "IFCLENGTHMEASURE", None, 1.0) {
            Ok(Some(PropertyValue::Quantity { value, .. })) if value > 0.0 => value,
            Ok(_) => return Err("the project states no length unit".to_owned()),
            Err(error) => return Err(error.to_string()),
        };
        let object = ObjectId::new(source.clone(), grid.id.to_string())
            .map_err(|error| error.to_string())?;
        let frame = match self.frames.object_frame(&object) {
            Ok(frame) => frame,
            // Without a placement a grid stands in the model's own frame.
            Err(ObjectFrameError::NotPlaced(_)) => {
                return Ok(Plane {
                    origin: [0.0, 0.0],
                    right: [1.0, 0.0],
                    forward: [0.0, 1.0],
                    metres,
                });
            }
            Err(error) => return Err(error.to_string()),
        };
        let frame = frame.frame();
        let up = frame.up().components();
        if up[0].hypot(up[1]) > 1e-9 {
            return Err("it is not level, so it has no plan".to_owned());
        }
        let plan = |[x, y, _]: [f64; 3]| [x, y];
        Ok(Plane {
            origin: plan(frame.origin().coordinates_metres()),
            right: plan(frame.right().components()),
            forward: plan(frame.forward().components()),
            metres,
        })
    }

    /// The curve `id` in the grid's plane, in project units.
    fn curve(&self, id: EntityId) -> Result<GridCurve, String> {
        let curve = self.instance(id)?;
        let other = || GridCurve::Other(curve.entity.type_name.to_string());
        Ok(match curve.entity.type_name.to_ascii_uppercase().as_str() {
            "IFCPOLYLINE" => {
                let points: Vec<P2> = curve
                    .references("Points")?
                    .into_iter()
                    .map(|point| self.point(point))
                    .collect::<Result<_, _>>()?;
                straight(&points).unwrap_or_else(other)
            }
            "IFCINDEXEDPOLYCURVE" => self.indexed(&curve)?.unwrap_or_else(other),
            "IFCLINE" | "IFCCIRCLE" => match self.basis(&curve)? {
                Some(Basis::Line { from, by }) => GridCurve::Straight {
                    from,
                    to: [from[0] + by[0], from[1] + by[1]],
                    endless: true,
                },
                Some(Basis::Circle { centre, radius, .. }) => GridCurve::Circular {
                    centre,
                    radius,
                    start: 0.0,
                    sweep: TAU,
                },
                None => other(),
            },
            "IFCTRIMMEDCURVE" => self.trimmed(&curve)?.unwrap_or_else(other),
            "IFCCOMPOSITECURVE" => match &curve.references("Segments")?[..] {
                [segment] => match self.instance(*segment)?.reference("ParentCurve")? {
                    Some(parent) if parent != id => self.curve(parent)?,
                    _ => other(),
                },
                _ => other(),
            },
            _ => other(),
        })
    }

    fn numbers(instance: &Instance<'_>, name: &str) -> Result<Vec<f64>, String> {
        match instance.value(name) {
            Some(Value::List(items)) => items.iter().map(|item| number(instance, item)).collect(),
            _ => Err(message!("{id} states no {name}", id = instance.id, name)),
        }
    }

    fn point(&self, id: EntityId) -> Result<P2, String> {
        let point = self.instance(id)?;
        match Self::numbers(&point, "Coordinates")?[..] {
            [x, y] | [x, y, _] => Ok([x, y]),
            _ => Err(message!("{id} is no point of a plane", id)),
        }
    }

    fn direction(&self, id: EntityId) -> Result<P2, String> {
        let direction = self.instance(id)?;
        let ratios = Self::numbers(&direction, "DirectionRatios")?;
        let (x, y) = match ratios[..] {
            [x, y] | [x, y, _] => (x, y),
            _ => (0.0, 0.0),
        };
        let length = x.hypot(y);
        if length > 0.0 && length.is_finite() {
            Ok([x / length, y / length])
        } else {
            Err(message!("{id} is no direction in a plane", id))
        }
    }

    fn required(instance: &Instance<'_>, name: &str) -> Result<EntityId, String> {
        instance
            .reference(name)?
            .ok_or_else(|| message!("{id} states no {name}", id = instance.id, name))
    }

    fn one(instance: &Instance<'_>, name: &str) -> Result<f64, String> {
        instance.value(name).map_or_else(
            || Err(message!("{id} states no {name}", id = instance.id, name)),
            |value| number(instance, value),
        )
    }

    /// A line or a circle in the plane; `None` for anything else, a circle
    /// standing out of the plane included.
    fn basis(&self, curve: &Instance<'_>) -> Result<Option<Basis>, String> {
        if curve.entity.is_type("IFCLINE") {
            let vector = self.instance(Self::required(curve, "Dir")?)?;
            let by = self.direction(Self::required(&vector, "Orientation")?)?;
            let long = Self::one(&vector, "Magnitude")?;
            return Ok(Some(Basis::Line {
                from: self.point(Self::required(curve, "Pnt")?)?,
                by: [long * by[0], long * by[1]],
            }));
        }
        if !curve.entity.is_type("IFCCIRCLE") {
            return Ok(None);
        }
        let position = self.instance(Self::required(curve, "Position")?)?;
        let mirrored = match position.reference("Axis")? {
            None => false,
            Some(axis) => {
                let axis = self.instance(axis)?;
                match Self::numbers(&axis, "DirectionRatios")?[..] {
                    [x, y, z] if x.hypot(y) <= 1e-9 * z.abs() => z < 0.0,
                    _ => return Ok(None),
                }
            }
        };
        let x = match position.reference("RefDirection")? {
            None => 0.0,
            Some(direction) => {
                let [x, y] = self.direction(direction)?;
                y.atan2(x)
            }
        };
        Ok(Some(Basis::Circle {
            centre: self.point(Self::required(&position, "Location")?)?,
            radius: Self::one(curve, "Radius")?,
            x,
            mirrored,
        }))
    }

    fn trimmed(&self, curve: &Instance<'_>) -> Result<Option<GridCurve>, String> {
        let basis = self.instance(Self::required(curve, "BasisCurve")?)?;
        let Some(basis) = self.basis(&basis)? else {
            return Ok(None);
        };
        let agrees = !matches!(curve.value("SenseAgreement"), Some(Value::Bool(false)));
        let (first, second) = (self.trim(curve, "Trim1")?, self.trim(curve, "Trim2")?);
        Ok(Some(match basis {
            Basis::Line { from, by } => {
                let at = |trim: &Trim| match trim {
                    Trim::Point(point) => *point,
                    Trim::Parameter(t) => [from[0] + t * by[0], from[1] + t * by[1]],
                };
                GridCurve::Straight {
                    from: at(&first),
                    to: at(&second),
                    endless: false,
                }
            }
            Basis::Circle {
                centre,
                radius,
                x,
                mirrored,
            } => {
                let turn = match si_value(&self.model, "IFCPLANEANGLEMEASURE", None, 1.0) {
                    Ok(Some(PropertyValue::Quantity { value, .. })) => value,
                    Ok(_) => 1.0,
                    Err(error) => return Err(error.to_string()),
                };
                // The angle in the plane, counter-clockwise from its x axis.
                let at = |trim: &Trim| match trim {
                    Trim::Point(point) => (point[1] - centre[1]).atan2(point[0] - centre[0]),
                    Trim::Parameter(t) if mirrored => x - t * turn,
                    Trim::Parameter(t) => x + t * turn,
                };
                let (from, to) = if agrees == mirrored {
                    (at(&second), at(&first))
                } else {
                    (at(&first), at(&second))
                };
                arc(centre, radius, from, to)
            }
        }))
    }

    fn trim(&self, curve: &Instance<'_>, name: &str) -> Result<Trim, String> {
        let Some(Value::List(items)) = curve.value(name) else {
            return Err(message!("{id} states no {name}", id = curve.id, name));
        };
        // A point says where the curve ends whatever its parameter is.
        for item in items {
            if let Value::Ref(point) = item.unwrap_typed() {
                return self.point(*point).map(Trim::Point);
            }
        }
        match items.first() {
            Some(item) => number(curve, item).map(Trim::Parameter),
            None => Err(message!("{id} states no {name}", id = curve.id, name)),
        }
    }

    fn indexed(&self, curve: &Instance<'_>) -> Result<Option<GridCurve>, String> {
        let list = self.instance(Self::required(curve, "Points")?)?;
        let Some(Value::List(rows)) = list.value("CoordList") else {
            return Err(message!("{id} states no CoordList", id = list.id));
        };
        let points: Vec<P2> = rows
            .iter()
            .map(|row| match row {
                Value::List(row) if row.len() >= 2 => {
                    Ok([number(&list, &row[0])?, number(&list, &row[1])?])
                }
                _ => Err(message!("{id} lists what is no point", id = list.id)),
            })
            .collect::<Result<_, _>>()?;
        let Some(Value::List(segments)) = curve.value("Segments") else {
            return Ok(straight(&points));
        };
        let [Value::Typed { type_name, .. }] = &segments[..] else {
            return Ok(None);
        };
        let Value::List(indices) = segments[0].unwrap_typed() else {
            return Ok(None);
        };
        let chosen: Option<Vec<P2>> = indices
            .iter()
            .map(|index| match index.unwrap_typed() {
                Value::Integer(index) => usize::try_from(index - 1)
                    .ok()
                    .and_then(|index| points.get(index).copied()),
                _ => None,
            })
            .collect();
        let chosen =
            chosen.ok_or_else(|| message!("{id} points past its points", id = curve.id))?;
        Ok(
            match (type_name.to_ascii_uppercase().as_str(), &chosen[..]) {
                ("IFCLINEINDEX", points) => straight(points),
                ("IFCARCINDEX", [from, over, to]) => Some(through(*from, *over, *to)),
                _ => None,
            },
        )
    }
}

enum Trim {
    Point(P2),
    Parameter(f64),
}

fn number(instance: &Instance<'_>, value: &Value) -> Result<f64, String> {
    match value.unwrap_typed() {
        Value::Real(value) => Ok(*value),
        #[allow(clippy::cast_precision_loss)] // A coordinate written whole.
        Value::Integer(value) => Ok(*value as f64),
        _ => Err(message!("{id} states what is no number", id = instance.id)),
    }
}

/// The arc counter-clockwise from one angle to another; the whole circle where
/// they are one.
fn arc(centre: P2, radius: f64, from: f64, to: f64) -> GridCurve {
    let sweep = (to - from).rem_euclid(TAU);
    GridCurve::Circular {
        centre,
        radius,
        start: from,
        sweep: if sweep <= 1e-12 { TAU } else { sweep },
    }
}

/// The straight line through `points` in order; `None` where they leave it or
/// turn back.
fn straight(points: &[P2]) -> Option<GridCurve> {
    let (from, to) = (*points.first()?, *points.last()?);
    let by = [to[0] - from[0], to[1] - from[1]];
    let length = by[0].hypot(by[1]);
    let mut reached = 0.0;
    for point in points {
        let at = [point[0] - from[0], point[1] - from[1]];
        let along = (at[0] * by[0] + at[1] * by[1]) / length;
        let beside = (by[0] * at[1] - by[1] * at[0]) / length;
        let slack = SURFACE_ROUNDING * length.max(1.0);
        if beside.abs() > slack || along < reached - slack {
            return None;
        }
        reached = along;
    }
    Some(GridCurve::Straight {
        from,
        to,
        endless: false,
    })
}

/// The arc from one point over a second to a third: a straight line where
/// they lie on one.
fn through(from: P2, over: P2, to: P2) -> GridCurve {
    let (a, b) = (
        [over[0] - from[0], over[1] - from[1]],
        [to[0] - from[0], to[1] - from[1]],
    );
    let twice = 2.0 * (a[0] * b[1] - a[1] * b[0]);
    let (aa, bb) = (a[0] * a[0] + a[1] * a[1], b[0] * b[0] + b[1] * b[1]);
    if twice.abs() <= 1e-12 * (aa + bb) {
        return GridCurve::Straight {
            from,
            to,
            endless: false,
        };
    }
    let by = [
        (b[1] * aa - a[1] * bb) / twice,
        (a[0] * bb - b[0] * aa) / twice,
    ];
    let centre = [from[0] + by[0], from[1] + by[1]];
    let angle = |point: P2| (point[1] - centre[1]).atan2(point[0] - centre[0]);
    // Turning left over the middle point is counter-clockwise.
    let (first, last) = if twice > 0.0 { (from, to) } else { (to, from) };
    arc(centre, by[0].hypot(by[1]), angle(first), angle(last))
}

impl StructuralGridService for IfcGrids {
    fn source_snapshots(&self) -> &[SourceSnapshot] {
        &self.snapshots
    }

    fn grids(&self, source: &SourceId) -> Result<Vec<StructuralGrid>, GridError> {
        if source != self.snapshots[0].source() {
            return Err(GridError::UncoveredSource(source.clone()));
        }
        self.grids.get_or_init(|| self.build()).clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_arc_over_a_point_runs_the_way_it_turns() {
        let left = through([5.0, 0.0], [0.0, 5.0], [-5.0, 0.0]);
        let right = through([-5.0, 0.0], [0.0, 5.0], [5.0, 0.0]);
        for curve in [left, right] {
            let GridCurve::Circular {
                centre,
                radius,
                start,
                sweep,
            } = curve
            else {
                panic!("{curve:?}");
            };
            assert!(centre[0].abs() < 1e-12 && centre[1].abs() < 1e-12);
            assert!((radius - 5.0).abs() < 1e-12);
            assert!(start.abs() < 1e-12 && (sweep - TAU / 2.0).abs() < 1e-12);
        }
        assert!(matches!(
            through([0.0, 0.0], [1.0, 1.0], [2.0, 2.0]),
            GridCurve::Straight { .. }
        ));
    }

    #[test]
    fn only_points_on_one_line_in_order_are_straight() {
        assert!(straight(&[[0.0, 0.0], [1.0, 2.0], [2.0, 4.0]]).is_some());
        assert!(straight(&[[0.0, 0.0], [1.0, 2.1], [2.0, 4.0]]).is_none());
        assert!(straight(&[[0.0, 0.0], [3.0, 6.0], [2.0, 4.0]]).is_none());
        assert!(straight(&[]).is_none());
    }

    /// A plane turned over runs an arc the other way round.
    #[test]
    fn a_curve_is_placed_with_its_grid() {
        let quarter = || arc([1.0, 0.0], 2.0, 0.0, TAU / 4.0);
        let up = Plane {
            origin: [10.0, 0.0],
            right: [0.0, 1.0],
            forward: [-1.0, 0.0],
            metres: 0.001,
        };
        let GridCurve::Circular {
            centre,
            radius,
            start,
            sweep,
        } = up.placed(quarter())
        else {
            unreachable!()
        };
        assert!((centre[0] - 10.0).abs() < 1e-12 && (centre[1] - 0.001).abs() < 1e-12);
        assert!((radius - 0.002).abs() < 1e-15);
        assert!((start - TAU / 4.0).abs() < 1e-12 && (sweep - TAU / 4.0).abs() < 1e-12);
        let over = Plane {
            forward: [0.0, -1.0],
            right: [1.0, 0.0],
            ..up
        };
        let GridCurve::Circular { start, .. } = over.placed(quarter()) else {
            unreachable!()
        };
        // From straight ahead, now down, up to the right.
        assert!((start + TAU / 4.0).abs() < 1e-12, "{start}");
    }
}
