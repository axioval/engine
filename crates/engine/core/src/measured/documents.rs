//! The member lists `documents` and `approvals` ([`DocumentMeasures`]): what
//! an object refers to, as its source states it ([`crate::documents`]).

use std::collections::BTreeMap;

use axioval_ir::measured::MeasuredCall;
use axioval_ir::{Evidence, MEASURED_SET, ObjectId};

use super::provider::{MeasuredMember, MeasuredProvider, Measurement, MemberValue};
use crate::RuleContext;
use crate::documents::{
    DocumentError, DocumentServiceHandle, Documents, StatedApproval, StatedDate, StatedDocument,
};
use crate::properties::PropertyResolutionError;

const DOCUMENTS: &str = "documents";
const APPROVALS: &str = "approvals";

/// Reads the member lists `documents` and `approvals` over the document
/// service.
#[derive(Clone, Copy, Debug, Default)]
pub struct DocumentMeasures;

/// The fields of one member, each located in the statement it comes from.
struct Fields {
    at: String,
    fields: BTreeMap<&'static str, MemberValue>,
}

impl Fields {
    fn of(list: &str, locator: &str) -> Self {
        Self {
            at: format!("{list}#{locator}"),
            fields: BTreeMap::new(),
        }
    }

    fn null(&self, field: &str) -> MemberValue {
        MemberValue::Measured(Measurement::Absent {
            locator: format!("{}:{field}", self.at),
        })
    }

    fn text(mut self, field: &'static str, value: Option<&String>) -> Self {
        let value = value.map_or_else(
            || self.null(field),
            |text| MemberValue::Text { text: text.clone() },
        );
        self.fields.insert(field, value);
        self
    }

    fn date(mut self, field: &'static str, value: &StatedDate) -> Self {
        let value = match value {
            Ok(Some(value)) => MemberValue::Date {
                value: *value,
                locator: format!("{}:{field}", self.at),
            },
            Ok(None) => self.null(field),
            Err(why) => MemberValue::Undecided { why: why.clone() },
        };
        self.fields.insert(field, value);
        self
    }

    fn truth(mut self, field: &'static str, value: bool) -> Self {
        let locator = format!("{}:{field}", self.at);
        self.fields
            .insert(field, MemberValue::Truth { value, locator });
        self
    }

    fn member(self) -> MeasuredMember {
        MeasuredMember {
            certain: true,
            exact: true,
            fields: self.fields,
            evidence: Vec::new(),
        }
    }
}

/// How a finding names one: its identity, and its number or name.
fn words(locator: &str, identification: Option<&String>, name: Option<&String>) -> String {
    match identification.or(name) {
        Some(called) => format!("{locator} ({called})"),
        None => locator.to_owned(),
    }
}

fn document(list: &str, stated: &StatedDocument) -> MeasuredMember {
    let called = words(
        &stated.locator,
        stated.identification.as_ref(),
        stated.name.as_ref(),
    );
    Fields::of(list, &stated.locator)
        .text("citation", Some(&called))
        .text("identification", stated.identification.as_ref())
        .text("name", stated.name.as_ref())
        .text("description", stated.description.as_ref())
        .text("location", stated.location.as_ref())
        .text("revision", stated.revision.as_ref())
        .text("purpose", stated.purpose.as_ref())
        .text("format", stated.format.as_ref())
        .text("status", stated.status.as_ref())
        .date("valid_from", &stated.valid_from)
        .date("valid_until", &stated.valid_until)
        .truth("from_type", stated.from_type)
        .member()
}

fn approval(list: &str, stated: &StatedApproval) -> MeasuredMember {
    let called = words(
        &stated.locator,
        stated.identification.as_ref(),
        stated.name.as_ref(),
    );
    Fields::of(list, &stated.locator)
        .text("citation", Some(&called))
        .text("identification", stated.identification.as_ref())
        .text("name", stated.name.as_ref())
        .text("description", stated.description.as_ref())
        .text("status", stated.status.as_ref())
        .text("level", stated.level.as_ref())
        .text("qualifier", stated.qualifier.as_ref())
        .date("approved_on", &stated.approved_on)
        .truth("from_type", stated.from_type)
        .member()
}

fn read(
    name: &str,
    object: &ObjectId,
    context: &RuleContext<'_>,
) -> Result<Documents, PropertyResolutionError> {
    let service = context
        .services
        .get::<DocumentServiceHandle>()
        .ok_or_else(|| {
            PropertyResolutionError::MissingService(message!(
                "no document service is registered, so `{name}` cannot be read",
                name
            ))
        })?;
    service.documents(object).map_err(|error| {
        let why = message!(
            "`{MEASURED_SET}` member list `{name}` of {object}: {error}",
            MEASURED_SET,
            name,
            object,
            error
        );
        match error {
            DocumentError::InexactEvidence
            | DocumentError::Invalid(_)
            | DocumentError::ResponseRequestMismatch => PropertyResolutionError::InvalidValue,
            DocumentError::Conflicting(_) => PropertyResolutionError::Conflicting(why),
            _ => PropertyResolutionError::Unavailable(why),
        }
    })
}

impl MeasuredProvider for DocumentMeasures {
    fn names(&self) -> &'static [&'static str] {
        &[]
    }

    fn member_lists(&self) -> &'static [&'static str] {
        &[DOCUMENTS, APPROVALS]
    }

    fn members(
        &self,
        call: &MeasuredCall,
        object: &ObjectId,
        context: &RuleContext<'_>,
    ) -> Result<Vec<MeasuredMember>, PropertyResolutionError> {
        self.members_cited(call, object, context)
            .map(|(members, _)| members)
    }

    fn members_cited(
        &self,
        call: &MeasuredCall,
        object: &ObjectId,
        context: &RuleContext<'_>,
    ) -> Result<(Vec<MeasuredMember>, Vec<Evidence>), PropertyResolutionError> {
        let read = read(call.name(), object, context)?;
        let list = &read.evidence().locator;
        let members = if call.name() == APPROVALS {
            read.approvals()
                .iter()
                .map(|stated| approval(list, stated))
                .collect()
        } else {
            read.documents()
                .iter()
                .map(|stated| document(list, stated))
                .collect()
        };
        Ok((members, vec![read.evidence().clone()]))
    }

    fn measure(
        &self,
        call: &MeasuredCall,
        object: &ObjectId,
        _: &RuleContext<'_>,
    ) -> Result<Measurement, PropertyResolutionError> {
        Err(PropertyResolutionError::MissingService(message!(
            "`{call}` of {object} is a member list, not a measured value",
            call = call.name(),
            object
        )))
    }
}
