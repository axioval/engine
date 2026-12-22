//! `reach-overlap` as a template: the radius and the elevation the object
//! states, read first (one not stated its finding), then each item of the
//! measured `reach_overlaps`: the difference in elevation at least
//! `minimum_difference_metres`, a finding only where the discs surely
//! overlap.

use axioval_engine::template::{
    Allowance, Applies, Bound, Check, Choice, Decision, Effect, Form, FormCheck, ItemCheck,
    ItemTest, ItemUnit, Items, Judge, On, OnNull, Operand, Range, Refusals, Requirement, Service,
    Services, Template, TemplateValue, When,
};
use axioval_engine::{ParameterDescriptor, ParameterType};
use axioval_ir::contract::Expression;

/// The capability's id.
pub(crate) const ID: &str = "axioval:capability.reach-overlap";

const OVERLAPS: &str = "reach_overlaps;counterparts=@counterparts;reach=@reach_property;\
                        elevation=@elevation;elevation_property=@elevation_property";

fn parameters() -> Vec<ParameterDescriptor> {
    vec![
        ParameterDescriptor::required("counterparts", ParameterType::Selector),
        ParameterDescriptor::required("reach_property", ParameterType::PropertyReference),
        ParameterDescriptor::required("elevation", ParameterType::String),
        ParameterDescriptor::optional("elevation_property", ParameterType::PropertyReference),
        ParameterDescriptor::required("minimum_difference_metres", ParameterType::Number),
    ]
}

fn declaration() -> Vec<Check> {
    vec![
        Check::Required {
            parameter: "counterparts",
        },
        Check::Required {
            parameter: "reach_property",
        },
        Check::Choice {
            parameter: "elevation",
            options: &["property", "top"],
        },
        Check::Kind {
            parameter: "elevation_property",
        },
        Check::ValueRequires {
            parameter: "elevation",
            value: "property",
            with: &["elevation_property"],
            message: "elevation `property` needs `elevation_property`",
        },
        Check::RequiresValue {
            parameter: "elevation_property",
            with: "elevation",
            value: "property",
            message: "elevation_property applies only to elevation `property`",
        },
        Check::Finite {
            parameters: &["minimum_difference_metres"],
            above: Some(0.0),
            at_least: None,
            message: "minimum_difference_metres must be a positive number of metres",
        },
    ]
}

/// A length the object states, one not stated its finding.
fn stated(name: &'static str, property: &'static str, absent: &'static str) -> TemplateValue {
    TemplateValue {
        name,
        expression: Expression::Property {
            property_set: Some(axioval_ir::MEASURED_SET.to_owned()),
            property: property.to_owned(),
            of: None,
            label: None,
        },
        expect: None,
        absent: Some(absent),
        mismatch: None,
        refused: None,
    }
}

/// Each counterpart whose disc may overlap differs enough in elevation.
fn overlaps() -> FormCheck {
    let apart = ItemTest {
        applies: Applies::default(),
        when: Vec::new(),
        judge: Judge::Range(Box::new(Range {
            value: "difference",
            unit: ItemUnit::Length,
            at_least: vec![Requirement {
                name: "minimum",
                options: vec![Choice {
                    when: Vec::new(),
                    bound: Bound::Operand(Operand::Parameter("minimum_difference_metres")),
                }],
                words: "",
            }],
            at_most: Vec::new(),
            // The rounding of the elevations as they were stated.
            allowance: Allowance::Stated {
                times: 1.0,
                value: "rounding",
            },
            grade: true,
            null: OnNull::Skip,
            unmeasured: None,
        })),
        fail: "its reach overlaps that of {counterpart} by {depth:length} in plan, and their \
               elevations differ by {difference:length}; required at least {minimum:length}",
        undecided: "its reach may overlap that of {counterpart} in plan, and their elevations \
                    differ by {difference:length}, which straddles the required {minimum:length}",
        effects: vec![Effect {
            when: vec![When::Unknown { field: "overlaps" }],
            on: On::Fail,
            message: "its elevation and that of {counterpart} differ by {difference:length}, less \
                      than the required {minimum:length}, and whether their reaches overlap is \
                      undecided: {doubt}",
        }],
        then: None,
        otherwise: None,
        straddled: None,
        related: Some("counterpart"),
    };
    FormCheck {
        values: Vec::new(),
        derived: Vec::new(),
        decision: Decision::Items(Box::new(Items {
            applies: Applies::default(),
            list: OVERLAPS,
            refused: Some("{why}"),
            checks: vec![ItemCheck::Test(Box::new(apart))],
            together: None,
            passing: None,
            texts: Vec::new(),
            merged: false,
            at: None,
            once: false,
            combined: None,
            reason: Some("reason"),
            joined: None,
        })),
        fail: "",
        undecided: "",
        related: None,
        grading: None,
        applies: None,
        unless: None,
        quiet: false,
        ungraded: false,
    }
}

fn form(when: &'static [&'static str], values: Vec<TemplateValue>) -> Form {
    Form {
        when,
        values,
        decision: Decision::Within {
            value: "reach",
            minimum: None,
            maximum: None,
            rounding: Vec::new(),
        },
        fail: "",
        undecided: "",
        members: None,
        table: None,
        scope: None,
        derived: Vec::new(),
        related: None,
        checks: vec![overlaps()],
        unless: Vec::new(),
        grading: None,
        once: Vec::new(),
        joined: None,
        project: Vec::new(),
    }
}

pub(crate) fn template() -> Template {
    let reach = || {
        stated(
            "reach",
            "stated_length;property=@reach_property",
            "missing value: its {reach_property} is not stated",
        )
    };
    let elevation = stated(
        "height",
        "stated_length;property=@elevation_property",
        "missing value: its {elevation_property} is not stated",
    );
    Template {
        id: ID,
        parameters: parameters(),
        grades: true,
        name: "reach-overlap",
        refusals: Refusals::Rule,
        defaults: Vec::new(),
        declaration: declaration(),
        services: Some(Services {
            needs: vec![Service::ObjectFrame],
            message: "the object-frame service, which places the reaches, is not registered",
            only: None,
            whole: false,
        }),
        texts: Vec::new(),
        forms: vec![
            form(&["elevation_property"], vec![reach(), elevation]),
            form(&[], vec![reach()]),
        ],
    }
}
