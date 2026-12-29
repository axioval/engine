//! Repeated members along a straight line as a measured member list
//! (`line_spacing`): the members an object reaches, each placed along a
//! direction through the object by its body's directional extent, ordered
//! by station, with the gap from the member before it and, on the first
//! and the last, the gap from the object's ends.
//!
//! A station is measured from where the object begins along the direction
//! (the lower end of its own extent), to a member's centre (the middle of
//! its extent); `from` and `to` are where the member begins and ends. A
//! gap is between centres, or with `gap=clear` between the faces the
//! extents bound. Every value is an interval holding the exact one, rounded
//! outward, and exact only as every extent it comes from is.
//!
//! The line may also follow the object itself (`along`, #636): an axis of its
//! own placement or the longer side of its footprint, which are straight lines
//! as before, or the outline of its footprint all round or the axis it is swept
//! along ([`Course`]). On these a member's station is the foot of its centre;
//! its ends are told only where the course runs straight past the whole of it.
//! An outline has no ends: its first member follows its last.
//!
//! The order is never guessed: two neighbours in the listing by station
//! are consecutive only where every order the station intervals allow
//! keeps them so (as `pairs` decides it), otherwise the later's `gap` is
//! undecided, and so are `first`, `last` and the end gaps where the end
//! member is not surely the end one.

use axioval_engine::{
    DirectionalExtent, MeasuredMember, MeasuredProvider, Measurement, MemberAxisServiceHandle,
    MemberFields, MemberValue, MetricDirection, NotEvaluatedReason, ObjectFrameServiceHandle,
    PlanSpanServiceHandle, PropertyResolutionError, RuleContext, VerticalExtentServiceHandle,
    edge_curves::outermost,
};
use axioval_ir::measured::{MeasuredArgument, MeasuredCall};
use axioval_ir::{Evidence, ObjectId, QuantityDimension};

use crate::body_extent::extent_error;
use crate::course::Course;
use crate::measured_kinds::{interval, objects_of_kinds, refused};
use crate::places::{POINT, Place};
use crate::support::{Traversal, Unavailable, invalid, local_origin};

/// Measures `line_spacing`.
pub(crate) struct LineSpacingMeasures;

const LIST: &str = "line_spacing";

/// An interval `[lower, upper]` of metres along the direction.
type Span = (f64, f64);

/// `left - right` for intervals, rounded outward.
fn minus(left: Span, right: Span) -> Span {
    ((left.0 - right.1).next_down(), (left.1 - right.0).next_up())
}

/// The middle of the interval between `low` and `high`, rounded outward.
fn middle(low: Span, high: Span) -> Span {
    (
        f64::midpoint(low.0, high.0).next_down(),
        f64::midpoint(low.1, high.1).next_up(),
    )
}

/// One body along the line: where it begins and ends and its centre.
struct Placed {
    object: ObjectId,
    /// Those standing beside it, in one row with it.
    beside: Vec<ObjectId>,
    /// Where it begins and ends, or why that is not told.
    ends: Result<(Span, Span), String>,
    centre: Span,
    /// The point of the line at its centre and how far the true one may lie
    /// from it, where it is known.
    at: Option<([f64; 2], f64)>,
    evidence: Vec<Evidence>,
}

impl Placed {
    /// `spread` is how much more any end may be off than `extent` says.
    fn of(object: ObjectId, extent: &DirectionalExtent, spread: f64) -> Self {
        let end = |end: axioval_engine::ElevationInterval| {
            (end.lower_metres() - spread, end.upper_metres() + spread)
        };
        let (low, high) = (end(extent.lower()), end(extent.upper()));
        let mut evidence = extent.evidence().clone();
        evidence.exact &= spread <= 0.0;
        Self {
            object,
            beside: Vec::new(),
            ends: Ok((low, high)),
            centre: middle(low, high),
            at: None,
            evidence: vec![evidence],
        }
    }

    fn exact(&self) -> bool {
        self.evidence.iter().all(|evidence| evidence.exact)
    }
}

/// The line the members lie along: from where to where, whether it closes on
/// itself, and what it rests on.
struct Line {
    from: Span,
    to: Span,
    closed: bool,
    evidence: Vec<Evidence>,
}

impl Line {
    fn exact(&self) -> bool {
        self.evidence.iter().all(|evidence| evidence.exact)
    }

    /// How long a closed line is.
    fn round(&self) -> f64 {
        self.to.1 - self.from.0
    }
}

fn missing(service: &str) -> Unavailable {
    (
        NotEvaluatedReason::MissingService,
        message!("the {service} service is not registered", service),
    )
}

fn incomplete(why: String) -> Unavailable {
    (NotEvaluatedReason::IncompleteEvidence, why)
}

fn extents<'c>(context: &RuleContext<'c>) -> Result<&'c VerticalExtentServiceHandle, Unavailable> {
    context
        .services
        .get()
        .ok_or_else(|| missing("vertical-extent"))
}

fn spans<'c>(context: &RuleContext<'c>) -> Result<&'c PlanSpanServiceHandle, Unavailable> {
    context.services.get().ok_or_else(|| missing("plan-span"))
}

/// What the members are placed along.
enum Along {
    /// A direction, off by no more than an angle.
    Straight(MetricDirection, f64, Vec<Evidence>),
    /// A course, in plan or in space.
    Course(Course, bool, Vec<Evidence>),
}

#[allow(clippy::too_many_lines)] // One arm per kind of line.
fn along(
    call: &MeasuredCall,
    object: &ObjectId,
    context: &RuleContext<'_>,
) -> Result<Along, Unavailable> {
    let direction = |vector: [f64; 3]| {
        MetricDirection::try_new(vector).map_err(|_| invalid("`direction` is no direction"))
    };
    let choice = match (call.argument("direction"), call.choice("along")) {
        (Some(MeasuredArgument::Vector(vector)), None) => {
            return Ok(Along::Straight(direction(*vector)?, 0.0, Vec::new()));
        }
        (None, Some(choice)) => choice,
        _ => return Err(invalid("either `direction` or `along` is required")),
    };
    match choice {
        "own_x" | "own_y" | "own_z" => {
            let own = context
                .services
                .get::<ObjectFrameServiceHandle>()
                .ok_or_else(|| missing("object-frame"))?
                .object_frame(object)
                .map_err(|error| incomplete(error.to_string()))?;
            let axis = match choice {
                "own_x" => own.frame().right(),
                "own_y" => own.frame().forward(),
                _ => own.frame().up(),
            };
            Ok(Along::Straight(axis, 0.0, vec![own.evidence().clone()]))
        }
        "long" => {
            let rectangle = spans(context)?
                .measure_rectangle(object)
                .map_err(|error| incomplete(message!("{object}: {error}", object, error)))?;
            let [first, second] = rectangle.half_extents_metres();
            let longer = if first.0 > second.1 {
                0
            } else if second.0 > first.1 {
                1
            } else {
                return Err(incomplete(message!(
                    "neither side of the rectangle about {object} is surely the longer",
                    object
                )));
            };
            let [x, y] = rectangle.axes()[longer];
            let off = rectangle.axis_error_radians();
            let mut evidence = rectangle.evidence().clone();
            evidence.exact = off <= 0.0;
            Ok(Along::Straight(
                direction([x, y, 0.0])?,
                off,
                vec![evidence],
            ))
        }
        "outline" => {
            let outline = spans(context)?
                .measure_outline(object)
                .map_err(|error| incomplete(message!("{object}: {error}", object, error)))?;
            let mut outer = outline.rings().iter().filter(|ring| area(ring) > 0.0);
            let (Some(ring), None) = (outer.next(), outer.next()) else {
                return Err(incomplete(message!(
                    "the footprint of {object} has not one outline",
                    object
                )));
            };
            // Begun at a point another delivery begins at, too.
            let first = outermost(ring);
            let points = ring[first..]
                .iter()
                .chain(&ring[..first])
                .map(|[x, y]| [*x, *y, 0.0])
                .collect();
            // The grid a plan is united on moves the corner of an exact body by
            // less than a micrometre, which is rounding; the outline of a
            // tessellated one lies as far off as its chords do.
            let off = if outline.evidence().exact {
                0.0
            } else {
                outline.within_metres()
            };
            let course = Course::new(points, true, off)
                .ok_or_else(|| incomplete(message!("{object} has no outline", object)))?;
            Ok(Along::Course(
                course,
                true,
                vec![outline.evidence().clone()],
            ))
        }
        _ => {
            let followed = context
                .services
                .get::<MemberAxisServiceHandle>()
                .ok_or_else(|| missing("member-axis"))?
                .member_axes(object)
                .map_err(|error| incomplete(error.to_string()))?;
            let [axis] = followed.axes() else {
                return Err(incomplete(message!(
                    "{object} follows {count} axes, not one",
                    object,
                    count = followed.axes().len()
                )));
            };
            let course = Course::new(axis.course.clone(), false, followed.off())
                .ok_or_else(|| incomplete(message!("{object} has no axis", object)))?;
            Ok(Along::Course(
                course,
                false,
                vec![followed.evidence().clone()],
            ))
        }
    }
}

/// Twice the area of a ring, positive where it runs counter-clockwise.
fn area(ring: &[[f64; 2]]) -> f64 {
    let first = ring.first().copied().unwrap_or_default();
    ring.windows(2)
        .map(|pair| {
            let [a, b] = [pair[0], pair[1]].map(|p| [p[0] - first[0], p[1] - first[1]]);
            a[0] * b[1] - a[1] * b[0]
        })
        .sum()
}

/// `member` along `course`: the foot of its centre, and its ends where the
/// course runs straight past all of it.
fn on_course(
    (course, plan): (&Course, bool),
    member: &ObjectId,
    context: &RuleContext<'_>,
) -> Result<Placed, Unavailable> {
    let centre = spans(context)?
        .measure_centre(member)
        .map_err(|error| incomplete(message!("{member}: {error}", member, error)))?;
    let extents = extents(context)?;
    let because = |error: &axioval_engine::VerticalExtentError| {
        let (reason, why) = extent_error(error);
        (reason, message!("{id}: {why}", id = member, why))
    };
    let mut evidence = vec![centre.evidence().clone()];
    let [x, y] = centre.point();
    let (mut at, mut within) = ([x, y, 0.0], centre.radius_metres());
    if !plan {
        let height = extents
            .measure_vertical_extent(member)
            .map_err(|error| because(&error))?;
        let end = |end: axioval_engine::ElevationInterval| (end.lower_metres(), end.upper_metres());
        let (low, high) = middle(end(height.bottom()), end(height.top()));
        at[2] = f64::midpoint(low, high);
        within += (high - low) / 2.0;
        evidence.push(height.evidence().clone());
    }
    let foot = course.foot(at, within);
    let turned = || message!("the line turns beside {member}", member);
    let ends = MetricDirection::try_new(foot.direction)
        .map_err(|_| turned())
        .and_then(|direction| {
            let extent = extents
                .measure_directional_extent(member, direction)
                .map_err(|error| because(&error).1)?;
            let reach = Placed::of(member.clone(), &extent, course.off);
            evidence.push(extent.evidence().clone());
            // From the model's origin to the course's own place there.
            let foot_along: f64 = foot.at.iter().zip(foot.direction).map(|(p, d)| p * d).sum();
            let middle = f64::midpoint(foot.station.0, foot.station.1);
            let shifted = |span: Span| {
                let by = middle - foot_along;
                ((span.0 + by).next_down(), (span.1 + by).next_up())
            };
            let (low, high) = reach.ends?;
            let (low, high) = (shifted(low), shifted(high));
            let (from, to) = foot.straight;
            if low.0 < from - 1.0e-9 || high.1 > to + 1.0e-9 {
                return Err(turned());
            }
            Ok((low, high))
        });
    Ok(Placed {
        object: member.clone(),
        beside: Vec::new(),
        ends,
        centre: foot.station,
        at: Some(([foot.at[0], foot.at[1]], within + course.off)),
        evidence,
    })
}

/// The members `object` reaches, placed along the line, and the line itself.
fn placed(
    call: &MeasuredCall,
    object: &ObjectId,
    context: &RuleContext<'_>,
) -> Result<(Line, Vec<Placed>), Unavailable> {
    let along = along(call, object, context)?;
    let Some(MeasuredArgument::Path(steps)) = call.argument("member_path") else {
        return Err(invalid("`member_path` is required"));
    };
    let kinds = objects_of_kinds(context, call, "members", object)
        .map_err(|error| (NotEvaluatedReason::BackendUnavailable, error.to_string()))?;
    let universe: Vec<_> = context
        .project
        .objects()
        .filter(|candidate| kinds.contains(&candidate.id))
        .collect();
    let (reached, _) = Traversal::path(steps)?.related(context, object, &universe)?;
    let (line, mut members) = match &along {
        Along::Straight(direction, off, evidence) => {
            let extents = extents(context)?;
            let extent = |id: &ObjectId| {
                extents
                    .measure_directional_extent(id, *direction)
                    .map_err(|error| {
                        let (reason, why) = extent_error(&error);
                        (reason, message!("{id}: {why}", id, why))
                    })
            };
            let own = extent(object)?;
            // A direction off by an angle moves an end by no more than that
            // angle times how far the bodies reach.
            let mut found = vec![(object.clone(), own)];
            for id in &reached {
                found.push((id.clone(), extent(id)?));
            }
            let far = found
                .iter()
                .flat_map(|(_, extent)| {
                    [extent.lower().lower_metres(), extent.upper().upper_metres()]
                })
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), at| {
                    (low.min(at), high.max(at))
                });
            let spread = 2.0 * off * (far.1 - far.0);
            let mut placed = found
                .iter()
                .map(|(id, extent)| Placed::of(id.clone(), extent, spread));
            let own = placed.next().ok_or_else(|| invalid("no line"))?;
            let (from, to) = own.ends.map_err(incomplete)?;
            let line = Line {
                from,
                to,
                closed: false,
                evidence: own.evidence.into_iter().chain(evidence.clone()).collect(),
            };
            let mut members: Vec<Placed> = placed.collect();
            // Where a member stands in plan, as far as that is known.
            if let Some(spans) = context.services.get::<PlanSpanServiceHandle>() {
                for member in &mut members {
                    member.at = spans
                        .measure_centre(&member.object)
                        .ok()
                        .map(|centre| (centre.point(), centre.radius_metres()));
                }
            }
            (line, members)
        }
        Along::Course(course, plan, evidence) => {
            let members = reached
                .iter()
                .map(|member| on_course((course, *plan), member, context))
                .collect::<Result<Vec<_>, _>>()?;
            let line = Line {
                from: (0.0, 0.0),
                to: (course.length(), course.length()),
                closed: course.closed,
                evidence: evidence.clone(),
            };
            (line, members)
        }
    };
    members.sort_by(|left, right| {
        left.centre
            .0
            .total_cmp(&right.centre.0)
            .then(left.centre.1.total_cmp(&right.centre.1))
            .then(left.object.cmp(&right.object))
    });
    if let Some(MeasuredArgument::Length(together)) = call.argument("together") {
        members = in_rows(members, *together);
    }
    if line.closed {
        begin_past_the_widest_gap(&mut members, line.round());
    }
    Ok((line, members))
}

/// Members surely standing no more than `together` apart along the line, one
/// after another in station order, as one: the first with the others beside it,
/// from where the first of them begins to where the last ends.
fn in_rows(members: Vec<Placed>, together: f64) -> Vec<Placed> {
    let mut rows: Vec<Placed> = Vec::with_capacity(members.len());
    for member in members {
        match rows.last_mut() {
            Some(row) if member.centre.1 - row.centre.0 <= together => {
                row.centre = (
                    row.centre.0.min(member.centre.0),
                    row.centre.1.max(member.centre.1),
                );
                row.ends = match (row.ends.clone(), member.ends) {
                    (Ok((low, high)), Ok((its_low, its_high))) => Ok((
                        (low.0.min(its_low.0), low.1.min(its_low.1)),
                        (high.0.max(its_high.0), high.1.max(its_high.1)),
                    )),
                    (Err(why), _) | (_, Err(why)) => Err(why),
                };
                row.evidence.extend(member.evidence);
                row.beside.push(member.object);
            }
            _ => rows.push(member),
        }
    }
    rows
}

/// Puts the members of a closed line `round` long in the order they follow one
/// another in from the far side of the widest gap, stations past the line's
/// end counting on: the order is then that along a line with two ends.
fn begin_past_the_widest_gap(members: &mut [Placed], round: f64) {
    let count = members.len();
    let after = |index: usize| {
        let next = members[(index + 1) % count].centre.0;
        let on = if index + 1 == count { round } else { 0.0 };
        next + on - members[index].centre.0
    };
    let widest = (0..count).max_by(|&a, &b| after(a).total_cmp(&after(b)));
    let first = widest.map_or(0, |index| (index + 1) % count);
    for member in &mut members[..first] {
        let on = |span: Span| (span.0 + round, span.1 + round);
        member.centre = on(member.centre);
        if let Ok((low, high)) = &mut member.ends {
            (*low, *high) = (on(*low), on(*high));
        }
    }
    members.rotate_left(first);
}

/// Whether a member is the first (or the last): surely, surely not, or
/// undecided (`None`).
type End = Option<bool>;

/// Whether each member surely follows the one before it, and whether each
/// surely is or is not the first and the last: a neighbour is decided only
/// where every order the centres allow keeps the two neighbours.
fn decided(members: &[Placed]) -> (Vec<bool>, Vec<End>, Vec<End>) {
    let count = members.len();
    let mut before = vec![f64::NEG_INFINITY; count + 1];
    for (place, member) in members.iter().enumerate() {
        before[place + 1] = before[place].max(member.centre.1);
    }
    let mut after = vec![f64::INFINITY; count + 1];
    for (place, member) in members.iter().enumerate().rev() {
        after[place] = after[place + 1].min(member.centre.0);
    }
    let follows = (0..count)
        .map(|place| {
            place > 0 && {
                let (earlier, later) = (members[place - 1].centre, members[place].centre);
                earlier.1 < later.0 && before[place - 1] < earlier.0 && after[place + 1] > later.1
            }
        })
        .collect();
    // Surely first where it surely lies before every other, surely not
    // where another surely lies before it; the mirror for the last.
    let end = |place: usize, first: bool| -> End {
        let centre = members[place].centre;
        let others = members
            .iter()
            .enumerate()
            .filter(|(other, _)| *other != place)
            .map(|(_, member)| member.centre);
        if first {
            let (beyond, before) = others
                .fold((f64::INFINITY, f64::INFINITY), |(low, up), other| {
                    (low.min(other.0), up.min(other.1))
                });
            if centre.1 < beyond {
                Some(true)
            } else if before < centre.0 {
                Some(false)
            } else {
                None
            }
        } else {
            let (beyond, after) = others.fold(
                (f64::NEG_INFINITY, f64::NEG_INFINITY),
                |(up, low), other| (up.max(other.1), low.max(other.0)),
            );
            if centre.0 > beyond {
                Some(true)
            } else if after > centre.1 {
                Some(false)
            } else {
                None
            }
        }
    };
    let first = (0..count).map(|place| end(place, true)).collect();
    let last = (0..count).map(|place| end(place, false)).collect();
    (follows, first, last)
}

/// How far apart two members, or a member and an end, are: clear or between
/// centres.
fn apart(clear: bool, earlier: &Placed, later: &Placed) -> Result<Span, String> {
    if !clear {
        return Ok(minus(later.centre, earlier.centre));
    }
    let (low, _) = later.ends.clone()?;
    let (_, high) = earlier.ends.clone()?;
    Ok(minus(low, high))
}

/// The items of one object: its members in order along the line.
#[allow(clippy::too_many_lines)] // One field after another, each worded.
fn items(
    call: &MeasuredCall,
    object: &ObjectId,
    context: &RuleContext<'_>,
) -> Result<Vec<MeasuredMember>, Unavailable> {
    let clear = call.choice("gap") == Some("clear");
    let (line, members) = placed(call, object, context)?;
    let (follows, first, last) = decided(&members);
    let count = members.len();
    let length = Some(QuantityDimension::Length);
    let origin = local_origin(context, &object.source);
    let mut items = Vec::with_capacity(count);
    for (place, member) in members.iter().enumerate() {
        // The member before it: on a closed line, the first's is the last.
        let round = line.round();
        let before = match place.checked_sub(1) {
            Some(before) => Some((&members[before], 0.0, follows[place])),
            None if line.closed => {
                let last_one = &members[count - 1];
                let surely = first[0] == Some(true) && last[count - 1] == Some(true);
                Some((last_one, round, surely))
            }
            None => None,
        };
        let exact =
            line.exact() && member.exact() && before.is_none_or(|(before, _, _)| before.exact());
        let locator = |field: &str| format!("{LIST}:{object}:{}:{field}", member.object);
        let end_exact = line.exact() && member.exact();
        let told = |span: Result<Span, String>, exact: bool, field: &str| match span {
            Ok(span) => MemberValue::Measured(interval(span, length, exact, locator(field))),
            Err(why) => MemberValue::Undecided { why },
        };
        let along = |span: Result<Span, String>, field: &str| {
            let station = span.map(|span| {
                let (low, high) = minus(span, line.from);
                // Counted on past the end of a closed line, back on it.
                let back = if line.closed && f64::midpoint(low, high) >= round {
                    round
                } else {
                    0.0
                };
                (low - back, high - back)
            });
            told(station, end_exact, field)
        };
        let undecided = |what: &str| MemberValue::Undecided {
            why: message!(
                "whether {object} comes {what} along the line is undecided by the stations measured",
                object = member.object,
                what
            ),
        };
        let absent = |field: &str| {
            MemberValue::Measured(Measurement::Absent {
                locator: locator(field),
            })
        };
        let gap = match before {
            _ if !line.closed && first[place] == Some(true) => absent("gap"),
            Some((earlier, on, true)) => told(
                apart(clear, earlier, member).map(|(low, high)| (low + on, high + on)),
                exact,
                "gap",
            ),
            _ => MemberValue::Undecided {
                why: message!(
                    "which member {object} follows along the line is undecided by the stations measured",
                    object = member.object
                ),
            },
        };
        let ends = member.ends.clone();
        let end_gap = |end: End, field: &str, what: &str, span: Result<Span, String>| match end {
            _ if line.closed => absent(field),
            Some(true) => told(span, end_exact, field),
            Some(false) => absent(field),
            None => undecided(what),
        };
        let start = if clear {
            ends.clone().map(|(low, _)| minus(low, line.from))
        } else {
            Ok(minus(member.centre, line.from))
        };
        let rest = if clear {
            ends.clone().map(|(_, high)| minus(line.to, high))
        } else {
            Ok(minus(line.to, member.centre))
        };
        let truth = |end: End, what: &str| match end {
            _ if line.closed => MemberValue::Truth {
                value: false,
                locator: locator(what),
            },
            Some(value) => MemberValue::Truth {
                value,
                locator: locator(what),
            },
            None => undecided(what),
        };
        let mut fields = MemberFields::from([
            (
                "member",
                MemberValue::Objects {
                    objects: std::iter::once(&member.object)
                        .chain(&member.beside)
                        .cloned()
                        .collect(),
                },
            ),
            (
                "what",
                MemberValue::Text {
                    text: member.object.to_string(),
                },
            ),
            ("station", along(Ok(member.centre), "station")),
            ("from", along(ends.clone().map(|(low, _)| low), "from")),
            ("to", along(ends.map(|(_, high)| high), "to")),
            ("gap", gap),
            (
                "start_gap",
                end_gap(first[place], "start_gap", "first", start),
            ),
            ("end_gap", end_gap(last[place], "end_gap", "last", rest)),
            ("first", truth(first[place], "first")),
            ("last", truth(last[place], "last")),
        ]);
        let lies = member
            .at
            .map(|(at, within)| Place::new(origin, at, within, None).fields(POINT, &locator));
        fields.extend(lies.unwrap_or_else(|| {
            let unknown = || MemberValue::Undecided {
                why: message!(
                    "where {object} stands in plan is not measured",
                    object = member.object
                ),
            };
            vec![("x", unknown()), ("y", unknown())]
        }));
        items.push(MeasuredMember {
            certain: true,
            exact,
            evidence: member
                .evidence
                .iter()
                .chain(before.iter().flat_map(|(before, _, _)| &before.evidence))
                .chain(&line.evidence)
                .cloned()
                .collect(),
            fields,
        });
    }
    Ok(items)
}

impl MeasuredProvider for LineSpacingMeasures {
    fn names(&self) -> &'static [&'static str] {
        &[]
    }

    fn member_lists(&self) -> &'static [&'static str] {
        &[LIST]
    }

    fn measure(
        &self,
        _: &MeasuredCall,
        _: &ObjectId,
        _: &RuleContext<'_>,
    ) -> Result<Measurement, PropertyResolutionError> {
        Err(PropertyResolutionError::InvalidRequest)
    }

    fn members(
        &self,
        call: &MeasuredCall,
        object: &ObjectId,
        context: &RuleContext<'_>,
    ) -> Result<Vec<MeasuredMember>, PropertyResolutionError> {
        items(call, object, context).map_err(refused(call.name(), object))
    }
}
