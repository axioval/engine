//! What a barrier leaves open along its length (#628, #623): the member lists
//! `barrier_openings`, `footholds` and `underside_gaps`; and the local
//! distances between two surfaces, `surface_distances`.
//!
//! A run the guard service tells nothing of becomes a possible member whose
//! fields state why: a rule over the list is then not evaluated rather than
//! passed on the parts that were measured.

use axioval_engine::{
    BarrierEvidence, BarrierFindings, BarrierOpening, BarrierQuestion, BarrierRequest, BarrierRun,
    BarrierUnderside, Foothold, GuardServiceHandle, LocalHeightRequest, LocalHeights, LocalOrigin,
    MeasuredMember, MeasuredProvider, Measurement, MemberFields, MemberValue, NotEvaluatedReason,
    PropertyResolutionError, ProximityServiceHandle, RuleContext, SubjectSurface,
};
use axioval_ir::measured::{MeasuredArgument, MeasuredCall};
use axioval_ir::{Evidence, ObjectId, QuantityDimension};

use crate::height_above::{beneath, proximity_reason};
use crate::measured_kinds::{interval, refused};
use crate::places::{END, KEY, POINT, Place, START, keep_unique, key, ordered};
use crate::support::{Unavailable, invalid, local_origin};

/// Measures the lists of a barrier and between surfaces.
pub(crate) struct BarrierMeasures;

const OPENINGS: &str = "barrier_openings";
const FOOTHOLDS: &str = "footholds";
const DISTANCES: &str = "surface_distances";
const UNDERSIDES: &str = "underside_gaps";

fn number(call: &MeasuredCall, key: &str) -> Option<f64> {
    match call.argument(key) {
        Some(MeasuredArgument::Length(value) | MeasuredArgument::Number(value)) => Some(*value),
        _ => None,
    }
}

fn band(call: &MeasuredCall) -> Result<(f64, f64), Unavailable> {
    let band = (
        number(call, "from").unwrap_or(0.0),
        number(call, "to").unwrap_or(f64::INFINITY),
    );
    if band.0 < band.1 || (band.0 <= band.1 && !matches!(call.name(), OPENINGS | FOOTHOLDS)) {
        Ok(band)
    } else {
        Err(invalid("`to` is not above `from`"))
    }
}

fn proximity<'c>(context: &'c RuleContext<'_>) -> Result<&'c ProximityServiceHandle, Unavailable> {
    context.services.get().ok_or_else(|| {
        (
            NotEvaluatedReason::MissingService,
            "proximity service is not registered".to_owned(),
        )
    })
}

/// Words the values of one member.
struct Wording<'a> {
    list: &'a str,
    object: &'a ObjectId,
    evidence: &'a Evidence,
    origin: LocalOrigin,
    /// How far a place told may lie off, in metres.
    within: f64,
}

type Field = (&'static str, MemberValue);

impl Wording<'_> {
    fn of(&self, field: &str, bounds: (f64, f64), dimension: QuantityDimension) -> MemberValue {
        MemberValue::Measured(interval(
            bounds,
            Some(dimension),
            self.evidence.exact,
            self.locator(field),
        ))
    }

    fn locator(&self, field: &str) -> String {
        format!(
            "{}:{}:{field};{}",
            self.list, self.object, self.evidence.locator
        )
    }

    fn length(&self, field: &str, bounds: (f64, f64)) -> MemberValue {
        self.of(field, bounds, QuantityDimension::Length)
    }

    fn place(&self, what: &str, at: [f64; 3]) -> MemberValue {
        let [x, y, z] = self.origin.point_to_model(at);
        let text = match what {
            "opening" => message!("opening at ({x:.3}, {y:.3}, {z:.3})", x, y, z),
            "foothold" => message!("foothold at ({x:.3}, {y:.3}, {z:.3})", x, y, z),
            "least" => message!("least at ({x:.3}, {y:.3}, {z:.3})", x, y, z),
            "greatest" => message!("greatest at ({x:.3}, {y:.3}, {z:.3})", x, y, z),
            _ => message!("not measured at ({x:.3}, {y:.3}, {z:.3})", x, y, z),
        };
        MemberValue::Text { text }
    }

    /// The coordinates of `at` under `names`.
    fn point(&self, names: [&'static str; 3], at: [f64; 3]) -> Vec<Field> {
        self.placed(at, self.within)
            .fields(names, &|field| self.locator(field))
    }

    fn placed(&self, [x, y, z]: [f64; 3], within: f64) -> Place {
        let height = Some((z - within, z + within));
        Place::new(self.origin, [x, y], within, height)
    }

    /// Where a run begins and ends in plan, and its key.
    fn run(&self, run: &BarrierRun) -> (Vec<Field>, MemberValue) {
        self.between(
            "run",
            run.ends
                .map(|end| Place::new(self.origin, end, run.within, None)),
        )
    }

    /// Where a part along the barrier begins and ends, and its key.
    fn between(&self, kind: &str, ends: [Place; 2]) -> (Vec<Field>, MemberValue) {
        let ends = ordered(ends);
        let mut fields = ends[0].fields(START, &|field| self.locator(field));
        fields.extend(ends[1].fields(END, &|field| self.locator(field)));
        (fields, key(kind, &ends))
    }

    fn member(&self, certain: bool, fields: MemberFields) -> MeasuredMember {
        MeasuredMember {
            certain,
            exact: self.evidence.exact,
            fields,
            evidence: vec![self.evidence.clone()],
        }
    }

    fn stated<const N: usize>(
        &self,
        certain: bool,
        placed: Vec<Field>,
        measured: [Field; N],
    ) -> MeasuredMember {
        self.member(certain, placed.into_iter().chain(measured).collect())
    }

    /// Where a distance is least and where greatest.
    fn extremes(&self, least: [f64; 3], greatest: [f64; 3]) -> Vec<Field> {
        let mut fields = self.point(["least_x", "least_y", "least_z"], least);
        fields.extend(self.point(["greatest_x", "greatest_y", "greatest_z"], greatest));
        fields
    }

    fn opening(&self, opening: &BarrierOpening) -> MeasuredMember {
        let (placed, key) = self.run(&opening.run);
        let mut fields = vec![(KEY, key)];
        fields.extend(placed);
        fields.extend(self.point(POINT, opening.at));
        self.stated(
            true,
            fields,
            [
                ("sphere", self.length("sphere", opening.sphere)),
                ("width", self.length("width", opening.width)),
                ("height", self.length("height", opening.height)),
                (
                    "run_length",
                    self.length("run_length", (opening.run.length, opening.run.length)),
                ),
                ("place", self.place("opening", opening.at)),
            ],
        )
    }

    fn foothold(&self, held: &Foothold) -> MeasuredMember {
        let ends = held.ends.map(|end| self.placed(end, self.within));
        let (mut fields, key) = self.between("foothold", ends);
        fields.push((KEY, key));
        fields.extend(self.point(POINT, held.at));
        self.stated(
            held.certain,
            fields,
            [
                ("height", self.length("height", held.lowest)),
                (
                    "height_highest",
                    self.length("height_highest", held.highest),
                ),
                ("depth", self.length("depth", held.depth)),
                ("length", self.length("length", held.length)),
                (
                    "slope",
                    self.of(
                        "slope",
                        (held.slope, held.slope),
                        QuantityDimension::PlaneAngle,
                    ),
                ),
                ("place", self.place("foothold", held.at)),
            ],
        )
    }

    fn underside(&self, gap: &BarrierUnderside) -> MeasuredMember {
        let (mut fields, _) = self.run(&gap.run);
        fields.extend(self.extremes(gap.least_at, gap.greatest_at));
        self.stated(
            true,
            fields,
            [
                ("least", self.length("least", gap.least)),
                ("greatest", self.length("greatest", gap.greatest)),
                ("length", self.length("length", gap.length)),
                ("band_length", self.length("band_length", gap.band_length)),
                ("least_place", self.place("least", gap.least_at)),
                ("greatest_place", self.place("greatest", gap.greatest_at)),
            ],
        )
    }

    fn distances(&self, found: &LocalHeights) -> MeasuredMember {
        let area =
            |field: &str, bounds: (f64, f64)| self.of(field, bounds, QuantityDimension::Area);
        self.stated(
            true,
            self.extremes(found.least_at, found.greatest_at),
            [
                ("least", self.length("least", found.least)),
                ("greatest", self.length("greatest", found.greatest)),
                ("area", area("area", found.area)),
                ("band_area", area("band_area", found.band_area)),
                (
                    "uncovered_area",
                    area("uncovered_area", found.uncovered_area),
                ),
                ("least_place", self.place("least", found.least_at)),
                ("greatest_place", self.place("greatest", found.greatest_at)),
            ],
        )
    }

    /// A part nothing is told of, as a member there may be.
    fn unknown(&self, why: &str, at: [f64; 3]) -> MeasuredMember {
        let fields = axioval_ir::measured::member_descriptor(self.list)
            .map(|list| list.fields)
            .unwrap_or_default();
        let mut stated: MemberFields = fields
            .iter()
            .map(|field| {
                let why = why.to_owned();
                (field.name, MemberValue::Undecided { why })
            })
            .collect();
        for name in ["place", "least_place"] {
            if let Some(place) = stated.get_mut(name) {
                *place = self.place("", at);
            }
        }
        if stated.get("x").is_some() {
            for (name, value) in self.point(POINT, at) {
                stated.insert(name, value);
            }
        }
        MeasuredMember {
            exact: false,
            ..self.member(false, stated)
        }
    }

    fn listed(&self, found: &BarrierEvidence) -> Vec<MeasuredMember> {
        let mut members: Vec<MeasuredMember> = match &found.found {
            BarrierFindings::Openings(found) => found.iter().map(|one| self.opening(one)).collect(),
            BarrierFindings::Footholds(found) => {
                found.iter().map(|one| self.foothold(one)).collect()
            }
            BarrierFindings::Underside(found) => {
                found.iter().map(|one| self.underside(one)).collect()
            }
        };
        members.extend(found.gaps.iter().map(|gap| self.unknown(&gap.why, gap.at)));
        keep_unique(&mut members);
        members
    }
}

fn listed(
    call: &MeasuredCall,
    object: &ObjectId,
    context: &RuleContext<'_>,
) -> Result<Vec<MeasuredMember>, Unavailable> {
    let band = band(call)?;
    let metres = |key: &str| number(call, key).unwrap_or(0.0);
    let origin = local_origin(context, &object.source);
    if call.name() == DISTANCES {
        let service = proximity(context)?;
        let surfaces = if call.argument("surface").is_some() {
            beneath(service, (call, "surface"), object, 0.0, context)?
        } else {
            Vec::new()
        };
        let edge = match call.choice("edge") {
            Some("bottom") if surfaces.is_empty() => {
                return Err(invalid(
                    "without `surface` the distance is that from the top",
                ));
            }
            Some("bottom") => SubjectSurface::Bottom,
            _ => SubjectSurface::Top,
        };
        let found = service
            .measure_local_heights(&LocalHeightRequest {
                subject: object.clone(),
                edge,
                surfaces,
                band,
            })
            .map_err(|error| (proximity_reason(&error), error.to_string()))?;
        let wording = Wording {
            list: DISTANCES,
            object,
            evidence: &found.evidence,
            origin,
            within: found.within,
        };
        return Ok(vec![wording.distances(&found)]);
    }
    let service = context
        .services
        .get::<GuardServiceHandle>()
        .ok_or_else(|| {
            (
                NotEvaluatedReason::MissingService,
                "guard service is not registered".to_owned(),
            )
        })?;
    let reach = metres("reach");
    let surfaces = beneath(proximity(context)?, (call, "over"), object, reach, context)?;
    let found = service
        .measure_barrier(&BarrierRequest {
            barrier: object.clone(),
            surfaces,
            band,
            reach,
            overhang: metres("overhang"),
            question: match call.name() {
                FOOTHOLDS => BarrierQuestion::Footholds {
                    room: metres("clear"),
                    depth: metres("depth"),
                    steepest: metres("slope").to_radians(),
                },
                UNDERSIDES => BarrierQuestion::Underside {
                    supports: metres("support_width"),
                    bridged: metres("bridge"),
                },
                _ => BarrierQuestion::Openings,
            },
        })
        .map_err(|error| (NotEvaluatedReason::IncompleteEvidence, error.to_string()))?;
    let wording = Wording {
        list: call.name(),
        object,
        evidence: &found.evidence,
        origin,
        within: found.within,
    };
    Ok(wording.listed(&found))
}

impl MeasuredProvider for BarrierMeasures {
    fn names(&self) -> &'static [&'static str] {
        &[]
    }

    fn member_lists(&self) -> &'static [&'static str] {
        &[OPENINGS, FOOTHOLDS, DISTANCES, UNDERSIDES]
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
        listed(call, object, context).map_err(refused(call.name(), object))
    }
}
