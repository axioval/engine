//! The one-of parameter groups of measured values and member lists: which
//! parameters a request must state one alternative of, as data.
//!
//! The registry refuses a name by this table ([`super::parse`]), the engine
//! refuses a bound call by it, and the authoring catalogue lists it, so the
//! three cannot differ.

use std::collections::BTreeSet;

use super::{MeasuredArgument, MeasuredCall, MeasuredDescriptor, MeasuredError};

/// The alternatives of one group: each the keys stated together.
type Alternatives = &'static [&'static [&'static str]];

/// An object, or an area of context, reached by its zone's id or its kind.
const ZONE: Alternatives = &[&["zone"], &["stands_in"]];
/// Counterparts reached by distance, by shared group or by zone.
const REACH: Alternatives = &[&["radius"], &["group"], &["zone"]];
/// Related objects reached by one relationship or by a path.
const RELATED: Alternatives = &[&["relationship"], &["path"]];
/// How far sources reach: one range for all, or each its own.
const RANGE: Alternatives = &[&["range"], &["range_property"]];
/// [`RANGE`], with a capacity per unit of what a source states.
const CAPACITY: Alternatives = &[
    &["range", "capacity_property", "capacity_multiplier"],
    &["range", "capacity_property", "capacity_multiplier_property"],
    &["range_property", "capacity_property", "capacity_multiplier"],
    &[
        "range_property",
        "capacity_property",
        "capacity_multiplier_property",
    ],
];

/// Every measured value and member list with a one-of group, and the
/// group's alternatives.
const ONE_OF: &[(&[&str], Alternatives)] = &[
    (&["extent"], &[&["axis"], &["direction"]]),
    (&["thickness"], &[&["direction"], &["face"]]),
    (
        &[
            "setback_outside_area",
            "zone_angle",
            "zone_area",
            "zone_distance",
            "zone_inside_area",
            "zone_length",
            "zone_neighbours",
            "zone_outside_area",
            "zone_value",
        ],
        ZONE,
    ),
    (&["count_within"], &[&["radius"], &["zone"]]),
    (
        &["max_within", "mean_within", "min_within", "sum_within"],
        REACH,
    ),
    (&["storey_end"], RELATED),
    (
        &["compositions"],
        &[&["selection", "relationship"], &["selection", "path"]],
    ),
    (&["allocations"], &[&["selection"]]),
    (
        &["numbering"],
        &[
            &["prefix_length"],
            &["gap_free"],
            &["prefix_length", "gap_free"],
        ],
    ),
    (
        &[
            "effective_capacity",
            "effective_missing",
            "effective_unread",
        ],
        CAPACITY,
    ),
    (
        &[
            "effective_area",
            "effective_covered",
            "effective_reaching",
            "effective_share",
        ],
        RANGE,
    ),
    (
        &["shelf_clear_height", "shelf_length"],
        &[&["doors"], &["openings"], &["doors", "openings"]],
    ),
    (
        &["space_connections"],
        &[
            &["door_selector"],
            &["opening_selector"],
            &["door_selector", "opening_selector"],
        ],
    ),
    // Its surfaces are the project's, so nothing measures it without them.
    (&["guard_surfaces"], &[&["surfaces"]]),
    (
        &["door_clear_width"],
        &[
            &["stated"],
            &["from_leaves"],
            &["overall", "deduction"],
            &["stated", "from_leaves"],
            &["stated", "overall", "deduction"],
            &["from_leaves", "overall", "deduction"],
            &["stated", "from_leaves", "overall", "deduction"],
        ],
    ),
    (
        &["door_clear_height"],
        &[&["stated"], &["overall"], &["stated", "overall"]],
    ),
    (
        &["light_area", "light_size", "light_step"],
        &[
            &["light_area_table"],
            &["frame_width"],
            &["light_area_table", "frame_width"],
        ],
    ),
    (&["free_placements"], &[&["diameter"], &["width", "length"]]),
    (
        &["free_floor_fit"],
        &[&["diameter_metres"], &["width_metres", "length_metres"]],
    ),
];

impl MeasuredDescriptor {
    /// The value's one-of group, if it has one: of all the parameters the
    /// alternatives name, a request states exactly those of one
    /// alternative. Each of them is listed as not required, since no
    /// request needs that one.
    #[must_use]
    pub fn one_of(&self) -> Option<&'static [&'static [&'static str]]> {
        ONE_OF
            .iter()
            .find(|(names, _)| names.contains(&self.name))
            .map(|(_, alternatives)| *alternatives)
    }
}

impl MeasuredCall {
    /// Whether the call states exactly one alternative of its value's
    /// one-of group ([`MeasuredDescriptor::one_of`]), counting every
    /// argument it names.
    ///
    /// # Errors
    ///
    /// The parameters missing, or the one stated beside an alternative.
    pub fn check_one_of(&self) -> Result<(), MeasuredError> {
        check(self.descriptor, |key| self.arguments.contains_key(key))
    }

    /// [`Self::check_one_of`] of a name as written, where two alternatives
    /// may stand side by side if all but one are named by reference: a
    /// template writes both, and drops the one its rule does not state.
    pub(super) fn check_written(&self) -> Result<(), MeasuredError> {
        let Err(refused) = self.check_one_of() else {
            return Ok(());
        };
        let referenced = |key: &str| {
            matches!(
                self.arguments.get(key),
                Some(MeasuredArgument::Parameter(_))
            )
        };
        let stated = |key: &str| self.arguments.contains_key(key);
        let open = self
            .descriptor
            .one_of()
            .into_iter()
            .flatten()
            .any(|alternative| {
                alternative.iter().all(|key| stated(key))
                    && keys(self.descriptor)
                        .iter()
                        .all(|key| alternative.contains(key) || !stated(key) || referenced(key))
            });
        if open { Ok(()) } else { Err(refused) }
    }
}

/// Every key the group's alternatives name, once, in their order.
fn keys(descriptor: &MeasuredDescriptor) -> Vec<&'static str> {
    let mut seen = BTreeSet::new();
    descriptor
        .one_of()
        .into_iter()
        .flatten()
        .copied()
        .flatten()
        .copied()
        .filter(|key| seen.insert(*key))
        .collect()
}

fn check(
    descriptor: &'static MeasuredDescriptor,
    stated: impl Fn(&str) -> bool,
) -> Result<(), MeasuredError> {
    let Some(alternatives) = descriptor.one_of() else {
        return Ok(());
    };
    let named: Vec<&str> = keys(descriptor)
        .into_iter()
        .filter(|key| stated(key))
        .collect();
    // What each alternative holding everything named still lacks.
    let lacking: Vec<Vec<&str>> = alternatives
        .iter()
        .filter(|alternative| named.iter().all(|key| alternative.contains(key)))
        .map(|alternative| {
            alternative
                .iter()
                .copied()
                .filter(|key| !named.contains(key))
                .collect()
        })
        .collect();
    if lacking.iter().any(Vec::is_empty) {
        return Ok(());
    }
    let name = descriptor.name.to_owned();
    // The least that completes an alternative, not what may stand beside it.
    let least: Vec<Vec<&str>> = lacking
        .iter()
        .filter(|keys| {
            !lacking
                .iter()
                .any(|other| other.len() < keys.len() && other.iter().all(|key| keys.contains(key)))
        })
        .cloned()
        .collect();
    if !least.is_empty() {
        return Err(MeasuredError::MissingOneOf {
            name,
            alternatives: listed(&least),
        });
    }
    Err(MeasuredError::Invalid {
        name,
        key: (*named.last().unwrap_or(&"")).to_owned(),
        detail: format!(
            "it is stated beside {}; state only {}",
            named[..named.len().saturating_sub(1)]
                .iter()
                .map(|key| format!("`{key}`"))
                .collect::<Vec<_>>()
                .join(" and "),
            listed(alternatives)
        ),
    })
}

/// `` `a`, `b` with `c` or `d` ``.
fn listed(alternatives: &[impl AsRef<[&'static str]>]) -> String {
    let each: Vec<String> = alternatives
        .iter()
        .map(|keys| {
            keys.as_ref()
                .iter()
                .map(|key| format!("`{key}`"))
                .collect::<Vec<_>>()
                .join(" with ")
        })
        .collect();
    match each.as_slice() {
        [] => String::new(),
        [one] => one.clone(),
        [first @ .., last] => format!("{} or {last}", first.join(", ")),
    }
}

#[cfg(test)]
mod tests {
    use super::super::{
        MEASURED_MEMBERS, MEASURED_VALUES, MeasuredDescriptor, MeasuredError,
        MeasuredParameterKind, parse, parse_members,
    };
    use super::{ONE_OF, keys};

    fn descriptors() -> impl Iterator<Item = &'static MeasuredDescriptor> {
        MEASURED_VALUES
            .iter()
            .chain(MEASURED_MEMBERS.iter().map(|members| &members.list))
    }

    /// A value the parameter `key` of `descriptor` takes, as written beside
    /// `stated`.
    fn sample(descriptor: &MeasuredDescriptor, key: &str, stated: &[&str]) -> String {
        match descriptor.parameter(key).unwrap().kind {
            // A search's shape is the one whose dimensions are stated.
            MeasuredParameterKind::Choice { .. } if key == "shape" => {
                if stated.iter().any(|key| key.starts_with("width")) {
                    "rectangle"
                } else {
                    "circle"
                }
                .to_owned()
            }
            MeasuredParameterKind::Choice { options }
            | MeasuredParameterKind::Choices { options } => options[0].to_owned(),
            MeasuredParameterKind::Vector => "1,0,0".to_owned(),
            MeasuredParameterKind::Polygon => "0:0,1:0,0:1".to_owned(),
            MeasuredParameterKind::Table => "@rows".to_owned(),
            MeasuredParameterKind::Truth => "true".to_owned(),
            MeasuredParameterKind::Length { .. }
            | MeasuredParameterKind::Number { .. }
            | MeasuredParameterKind::Angle { .. }
            | MeasuredParameterKind::Area { .. } => "1".to_owned(),
            _ => "Thing".to_owned(),
        }
    }

    /// `descriptor`'s name with its required parameters and `stated`.
    fn written(descriptor: &MeasuredDescriptor, stated: &[&str]) -> String {
        descriptor
            .parameters
            .iter()
            .filter(|parameter| parameter.required || stated.contains(&parameter.key))
            .fold(descriptor.name.to_owned(), |name, parameter| {
                format!(
                    "{name};{}={}",
                    parameter.key,
                    sample(descriptor, parameter.key, stated)
                )
            })
    }

    fn parsed(descriptor: &MeasuredDescriptor, stated: &[&str]) -> Result<(), MeasuredError> {
        let written = written(descriptor, stated);
        if MEASURED_VALUES
            .iter()
            .any(|value| value.name == descriptor.name)
        {
            parse(&written)
        } else {
            parse_members(&written)
        }
        .map(drop)
    }

    /// Every group names registered values once and parameters they take,
    /// none of them required or defaulted: those are no alternative.
    #[test]
    fn a_group_names_optional_parameters_of_registered_values() {
        for (names, alternatives) in ONE_OF {
            assert!(!alternatives.is_empty());
            for name in *names {
                let found: Vec<_> = descriptors().filter(|d| d.name == *name).collect();
                assert_eq!(found.len(), 1, "{name}");
                assert_eq!(
                    ONE_OF
                        .iter()
                        .filter(|(names, _)| names.contains(name))
                        .count(),
                    1,
                    "{name}"
                );
                for key in keys(found[0]) {
                    let parameter = found[0]
                        .parameter(key)
                        .unwrap_or_else(|| panic!("`{name}` takes no `{key}`"));
                    assert!(
                        !parameter.required && parameter.default.is_none(),
                        "{name} {key}"
                    );
                }
            }
        }
        // Whatever takes a zone by id or by kind has the group.
        for descriptor in descriptors() {
            if descriptor.parameter("zone").is_some() && descriptor.parameter("stands_in").is_some()
            {
                assert_eq!(
                    descriptor.one_of(),
                    Some(super::ZONE),
                    "{}",
                    descriptor.name
                );
            }
        }
    }

    /// The registry accepts a value stating exactly one alternative and
    /// refuses every other choice of the group's parameters, by name; a
    /// value without a group needs no more than its required parameters.
    #[test]
    fn a_name_states_exactly_one_alternative() {
        for descriptor in descriptors() {
            let name = descriptor.name;
            let Some(alternatives) = descriptor.one_of() else {
                assert_eq!(parsed(descriptor, &[]), Ok(()), "{name}");
                continue;
            };
            let keys = keys(descriptor);
            for chosen in 0_u32..1 << keys.len() {
                let stated: Vec<&str> = keys
                    .iter()
                    .enumerate()
                    .filter(|(index, _)| chosen & (1 << index) != 0)
                    .map(|(_, key)| *key)
                    .collect();
                let one = alternatives.iter().any(|alternative| {
                    alternative.len() == stated.len()
                        && alternative.iter().all(|key| stated.contains(key))
                });
                let answer = parsed(descriptor, &stated);
                if one {
                    assert_eq!(answer, Ok(()), "{name} {stated:?}");
                    continue;
                }
                let refused = answer.unwrap_err();
                assert!(
                    matches!(
                        refused,
                        MeasuredError::MissingOneOf { .. } | MeasuredError::Invalid { .. }
                    ),
                    "{name} {stated:?}: {refused}"
                );
                assert!(refused.to_string().contains(keys[0]) || !stated.is_empty());
            }
        }
    }

    #[test]
    fn a_refusal_names_what_is_missing_or_one_too_many() {
        for (name, expected) in [
            ("thickness", "`thickness` needs `direction` or `face`"),
            (
                "thickness;direction=x;face=top",
                "`thickness` parameter `face`: it is stated beside `direction`; state only \
                 `direction` or `face`",
            ),
            (
                "door_clear_width",
                "`door_clear_width` needs `stated`, `from_leaves` or `overall` with `deduction`",
            ),
            (
                "door_clear_width;stated=Width;overall=Width",
                "`door_clear_width` needs `deduction`",
            ),
            (
                "sum_within;to=a;value=b",
                "`sum_within` needs `radius`, `group` or `zone`",
            ),
            (
                "effective_capacity;sources=a;range=1;capacity_property=b",
                "`effective_capacity` needs `capacity_multiplier` or \
                 `capacity_multiplier_property`",
            ),
            (
                "effective_capacity;sources=a;range=1;capacity_multiplier=2",
                "`effective_capacity` needs `capacity_property`",
            ),
            (
                "effective_capacity;sources=a;range=1",
                "`effective_capacity` needs `capacity_property` with `capacity_multiplier` or \
                 `capacity_property` with `capacity_multiplier_property`",
            ),
        ] {
            assert_eq!(parse(name).unwrap_err().to_string(), expected);
        }
    }

    /// Two alternatives by reference stand side by side as written, for a
    /// template to drop one; a call keeping both is refused.
    #[test]
    fn two_referenced_alternatives_are_open_until_bound() {
        let both = "storey_end;end=top;storeys=S;relationship=@relationship;path=@path";
        let call = parse(both).unwrap();
        assert!(call.check_one_of().is_err());
        assert!(parse("storey_end;end=top;storeys=S;relationship=r;path=p").is_err());
        assert!(parse("storey_end;end=top;storeys=S;direction=forward").is_err());
        // A shape needs its own dimensions.
        for (name, expected) in [
            (
                "free_placements;shape=circle;height=2;width=1;length=1",
                "`free_placements` needs `diameter`",
            ),
            (
                "free_floor_fit;shape=rectangle;height_metres=2;diameter_metres=1",
                "`free_floor_fit` needs `width_metres`",
            ),
        ] {
            assert_eq!(parse_members(name).unwrap_err().to_string(), expected);
        }
    }
}
