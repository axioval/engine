//! What the errors of the libraries this crate calls say, in their own
//! words, by variant: so a message quoting one keeps a code and arguments
//! ([`axioval_ir::wording::library`]). A variant left out here, one a later
//! release adds, or one it words anew is quoted as it stands.

use axiolid_contracts::GeomError;
use axiolid_model::GraphError;
use axioval_ir::wording::{Quoted, Verbatim, library};
use ifc_alignment::AlignmentError;
use ifc_geometry::GeometryError;

/// A library's error whose variants are worded here.
pub(crate) trait Worded {
    /// The library's text, noted by its variant.
    fn worded(&self) -> String;
}

impl Worded for GeometryError {
    #[allow(clippy::too_many_lines, unreachable_patterns)] // One arm a variant.
    fn worded(&self) -> String {
        library(self, || {
            match self {
        GeometryError::MissingEntity { referrer, missing } => message!("{referrer} references missing entity {missing}", referrer, missing),
        GeometryError::MissingAttribute { entity, type_name, attribute } => message!("{entity} ({type_name}) has no {attribute}", entity, type_name = Verbatim(type_name), attribute = Verbatim(attribute)),
        GeometryError::WrongValueKind { entity, type_name, attribute, expected, found } => message!("{entity} ({type_name}).{attribute}: expected {expected}, found {found}", entity, type_name = Verbatim(type_name), attribute = Verbatim(attribute), expected = Quoted(expected), found = Quoted(found)),
        GeometryError::WrongEntityType { entity, actual, expected } => message!("{entity} is {actual}, not a {expected}", entity, actual = Quoted(actual), expected = Quoted(expected)),
        GeometryError::Unsupported { type_name, entity, detail } => message!("{type_name} ({entity}) is valid IFC but not yet interpreted: {detail}", type_name = Verbatim(type_name), entity, detail = Quoted(detail)),
        GeometryError::CyclicChain { kind, entity } => message!("cyclic {kind} chain through {entity}", kind = Quoted(kind), entity),
        GeometryError::UnitRecordDamaged { entity, diagnostic } => message!("{entity} is a unit record the reader reported (diagnostic {diagnostic}), so the model's units are not shown", entity, diagnostic),
        GeometryError::UnitsIncomplete { diagnostics } => message!("{diagnostics} reader diagnostics may hide a unit record, so the model's units are not shown", diagnostics),
        GeometryError::ChainTooDeep { kind, entity, limit } => message!("{kind} chain through {entity} exceeded depth {limit}", kind = Quoted(kind), entity, limit),
        GeometryError::AggregateTooLarge { entity, type_name, requested, what, limit } => message!("{entity} ({type_name}) declares {requested} {what}, over the limit of {limit}", entity, type_name = Verbatim(type_name), requested, what = Quoted(what), limit),
        GeometryError::CompilationRefused { entity, reason } => message!("{entity} could not be compiled: {reason}", entity, reason = Quoted(reason)),
        GeometryError::NotASolid { entity, closure } => message!("{entity} is not a solid (closure {closure}); it has no volume", entity, closure = Quoted(format!("{closure:?}"))),
        GeometryError::LayerNotSplit { layer, product, cause } => message!("layer {layer} of {product} could not be split from its Body: {cause}", layer, product, cause = Quoted(cause)),
        GeometryError::OpeningNotSubtracted { opening, host, cause } => message!("opening {opening} could not be subtracted from {host}: {cause}", opening, host, cause = Quoted(cause)),
        GeometryError::CachedPlacementMismatch { placement, cached, distance, derived, tolerance } => message!("{placement} (IFCLINEARPLACEMENT): the cached CartesianPosition {cached} is {distance} m from the position {derived} its RelativePlacement derives, beyond the model's tolerance of {tolerance} m", placement, cached = Quoted(format!("{cached:?}")), distance, derived = Quoted(format!("{derived:?}")), tolerance),
        GeometryError::SeamSideUnsupported { placement, basis, distance } => message!("{placement} (IFCLINEARPLACEMENT): DistanceAlong lies on a tangent discontinuity of basis curve {basis} at {distance} m, where IFC4.3 ADD2 (8.9.3.48.3) takes the tangent of the previous segment; the curve evaluator reads only the segment that starts there", placement, basis, distance),
        GeometryError::CurvePathUnsupported { placement, basis } => message!("{placement} (IFCLINEARPLACEMENT): basis curve {basis} is a curve relation (pieces of curves laid end to end), and the curve evaluator evaluates single curves only", placement, basis),
        GeometryError::PathPieceLengthUnstated { placement, basis } => message!("{placement} (IFCLINEARPLACEMENT): basis curve {basis} holds a span whose ends lie at distances that are quadratures (a span between distances along a relation reaching a piece whose length is a quadrature, an arc-length trim of an ellipse or a B-spline against its sense); a curve path for the evaluator needs them, and only an execution provider computes them", placement, basis),
        GeometryError::CurvePathOpenEndUnsupported { placement, basis } => message!("{placement} (IFCLINEARPLACEMENT): basis curve {basis} holds a piece whose length is a quadrature, which the curve evaluator would have to measure itself, and it reads curve paths of stated spans only", placement, basis),
        GeometryError::PathPointOffCurve { placement, basis } => message!("{placement} (IFCLINEARPLACEMENT): basis curve {basis} is trimmed at a point that does not lie on its ellipse or B-spline", placement, basis),
        GeometryError::PathPointAmbiguous { placement, basis } => message!("{placement} (IFCLINEARPLACEMENT): basis curve {basis} is trimmed at a point its ellipse or B-spline passes through more than once, so the point names no one place on it", placement, basis),
        GeometryError::CurvePathBoundUnsupported { placement, basis } => message!("{placement} (IFCLINEARPLACEMENT): basis curve {basis} is trimmed at a parameter or a point of an ellipse or a B-spline, which the curve evaluator would have to locate itself, and it reads curve paths of spans stated as distances only", placement, basis),
        GeometryError::PathJointDistancesUnsupported { placement, basis } => message!("{placement} (IFCLINEARPLACEMENT): basis curve {basis} has joints after a piece whose length is a quadrature, and the curve evaluator does not certify where they lie", placement, basis),
        GeometryError::PlacementSeamWindowRefused { placement, basis, distance, refusal } => message!("{placement} (IFCLINEARPLACEMENT): along basis curve {basis} at {distance} m, {refusal}", placement, basis, distance, refusal = Quoted(refusal)),
        GeometryError::GridAxisWithoutGrid { axis } => message!("grid axis {axis} belongs to no IfcGrid, so it has no placement frame", axis),
        GeometryError::PlacementRelToConflict { placement, stated, implied } => message!("{placement}: PlacementRelTo {stated} resolves to a different frame than {implied}, the placement of the alignment or grid it is defined on", placement, stated, implied),
        GeometryError::Degenerate { entity, type_name, detail } => message!("{entity} ({type_name}) is geometrically invalid: {detail}", entity, type_name = Verbatim(type_name), detail = Quoted(detail)),
        GeometryError::Units(detail) => message!("unit resolution failed: {detail}", detail = Quoted(detail)),
        GeometryError::LengthUnitUndeclared { .. } => "the model declares no length unit (no IfcProject, no UnitsInContext, or no LENGTHUNIT in it), so its coordinates have no scale".to_owned(),
        GeometryError::AngleUnitUndeclared { entity } => message!("{entity} holds a plane angle, and the project declares no PLANEANGLEUNIT", entity),
        GeometryError::UnitUnreadable { unit, unit_type, detail } => message!("{unit} ({unit_type}) cannot be read: {detail}", unit, unit_type = Verbatim(unit_type), detail = Quoted(detail)),
        GeometryError::UnitsAmbiguous { first, second, kind } => message!("{first} and {second} are both the model's {kind}; IFC allows one", first, second, kind = Quoted(kind)),
            _ => String::new(),
        }
        })
    }
}

impl Worded for GeomError {
    #[allow(clippy::too_many_lines, unreachable_patterns)] // One arm a variant.
    fn worded(&self) -> String {
        library(self, || match self {
            GeomError::InvalidInput(detail) => {
                message!("invalid geometry input: {detail}", detail = Quoted(detail))
            }
            GeomError::Unsupported { backend, operation } => message!(
                "backend `{backend}` does not support {operation}",
                backend = Verbatim(backend),
                operation = Quoted(format!("{operation:?}"))
            ),
            GeomError::UnsupportedInput {
                backend,
                operation,
                input,
            } => message!(
                "backend `{backend}` cannot apply {operation} to `{input}`",
                backend = Verbatim(backend),
                operation = Quoted(format!("{operation:?}")),
                input = Verbatim(input)
            ),
            GeomError::Unavailable { backend, reason } => message!(
                "backend `{backend}` is unavailable: {reason}",
                backend = Verbatim(backend),
                reason = Quoted(reason)
            ),
            GeomError::BackendContractViolation { backend, detail } => message!(
                "backend `{backend}` violated its contract: {detail}",
                backend = Verbatim(backend),
                detail = Quoted(detail)
            ),
            GeomError::NotManifold(detail) => {
                message!("input is not manifold: {detail}", detail = Quoted(detail))
            }
            GeomError::Degenerate(detail) => message!(
                "numerically degenerate input: {detail}",
                detail = Quoted(detail)
            ),
            GeomError::BudgetExceeded { resource } => message!(
                "operation exceeded its {resource} budget",
                resource = Quoted(resource)
            ),
            GeomError::Cancelled => "operation cancelled".to_owned(),
            _ => String::new(),
        })
    }
}

impl Worded for AlignmentError {
    #[allow(clippy::too_many_lines, unreachable_patterns)] // One arm a variant.
    fn worded(&self) -> String {
        library(self, || match self {
            AlignmentError::MissingEntity { entity } => {
                message!("missing alignment entity {entity}", entity)
            }
            AlignmentError::WrongType {
                entity,
                actual,
                expected,
            } => message!(
                "{entity} is {actual}; expected {expected}",
                entity,
                actual = Verbatim(actual),
                expected = Verbatim(expected)
            ),
            AlignmentError::MissingAttribute {
                entity,
                name,
                index,
            } => message!(
                "{entity} misses {name} at slot {index}",
                entity,
                name = Verbatim(name),
                index
            ),
            AlignmentError::InvalidAttribute {
                entity,
                name,
                index,
            } => message!(
                "{entity} has invalid {name} at slot {index}",
                entity,
                name = Verbatim(name),
                index
            ),
            AlignmentError::InvalidUnits { detail } => {
                message!("invalid alignment units: {detail}", detail = Quoted(detail))
            }
            AlignmentError::AngleUnitUndeclared { entity } => message!(
                "{entity} holds a plane angle, and the project declares no PLANEANGLEUNIT",
                entity
            ),
            AlignmentError::InvalidSegment { entity, detail } => message!(
                "invalid alignment segment {entity}: {detail}",
                entity,
                detail = Quoted(detail)
            ),
            AlignmentError::Unsupported {
                type_name,
                entity,
                detail,
            } => message!(
                "unsupported {type_name} at {entity}: {detail}",
                type_name = Verbatim(type_name),
                entity,
                detail = Quoted(detail)
            ),
            AlignmentError::Graph { detail } => message!(
                "invalid neutral alignment graph: {detail}",
                detail = Quoted(detail)
            ),
            AlignmentError::MissingSchema => "no FILE_SCHEMA token was declared".to_owned(),
            AlignmentError::AmbiguousSchema { tokens } => message!(
                "ambiguous FILE_SCHEMA tokens: {tokens}",
                tokens = Quoted(format!("{tokens:?}"))
            ),
            AlignmentError::UnsupportedSchema { token } => message!(
                "unsupported schema {token}: alignment entities require IFC4X3 ADD2",
                token = Verbatim(token)
            ),
            AlignmentError::ProfileDiscontinuity {
                seam,
                entity,
                actual,
                previous,
                expected,
            } => message!(
                "vertical {seam} discontinuity at {entity}: starts at {actual}, but {previous} ends at {expected}",
                seam = Quoted(seam),
                entity,
                actual,
                previous,
                expected
            ),
            AlignmentError::DanglingReference {
                entity,
                attribute,
                target,
            } => message!(
                "{entity}.{attribute} references missing {target}",
                entity,
                attribute = Verbatim(attribute),
                target
            ),
            AlignmentError::OutOfRange {
                quantity,
                value,
                entity,
            } => message!(
                "{quantity} {value} lies outside the range {entity} covers",
                quantity = Quoted(quantity),
                value,
                entity
            ),
            AlignmentError::AmbiguousStation {
                station,
                alignment,
                distances,
            } => message!(
                "station {station} of {alignment} labels several distances along: {distances}",
                station,
                alignment,
                distances = Quoted(format!("{distances:?}"))
            ),
            AlignmentError::BudgetExceeded {
                max_depth,
                max_nodes,
            } => message!(
                "traversal exceeded bounds (max_depth={max_depth}, max_nodes={max_nodes})",
                max_depth,
                max_nodes
            ),
            _ => String::new(),
        })
    }
}

impl Worded for GraphError {
    #[allow(clippy::too_many_lines, unreachable_patterns)] // One arm a variant.
    fn worded(&self) -> String {
        library(self, || match self {
            GraphError::ForeignReference { reference } => {
                message!("{reference} belongs to another geometry graph", reference)
            }
            GraphError::NonPriorReference { node, reference } => {
                message!("{node} references non-prior {reference}", node, reference)
            }
            GraphError::InvalidReferenceType {
                reference,
                actual,
                expected,
            } => message!(
                "{reference} has node type {actual}; expected {expected}",
                reference,
                actual = Verbatim(actual),
                expected = Verbatim(expected)
            ),
            GraphError::ContradictoryMaster { detail } => message!(
                "contradictory surface-curve master: {detail}",
                detail = Quoted(detail)
            ),
            GraphError::InvalidStation { detail } => {
                message!("invalid station: {detail}", detail = Quoted(detail))
            }
            GraphError::InvalidRuledSurface { detail } => {
                message!("invalid ruled surface: {detail}", detail = Quoted(detail))
            }
            GraphError::UnknownRoot { root, node_count } => message!(
                "root {root} exceeds graph size {node_count}",
                root,
                node_count
            ),
            _ => String::new(),
        })
    }
}

#[cfg(test)]
mod tests {
    /// The variants a refusal may name by its `Debug` text
    /// ([`axioval_ir::wording::debugged`]), each a text of the catalogue.
    const VARIANTS: &[&str] = &[
        "EvidenceFidelityMismatch",
        "InvalidMeasurement",
        "MissingBoundary",
        "NoBody",
        "NotAReference",
        "OverBudget",
        "Refused",
        "SameObject",
        "Unavailable",
        "UnsupportedProjection",
    ];

    #[test]
    fn every_variant_has_an_entry() {
        for variant in VARIANTS {
            let entry = format!(": \"{variant}\"");
            assert!(crate::MESSAGES.en.contains(&entry), "{variant}");
        }
    }

    /// A text a library words anew is quoted from it: then its pattern
    /// above is out of date.
    #[test]
    fn the_libraries_say_what_is_worded_here() {
        use super::*;
        use axioval_ir::wording::{Catalogue, Gaps, Locale, Recording};
        use ifc_model::EntityId;

        let recording = Recording::start();
        let catalogue =
            Catalogue::compile(&[axioval_ir::wording::MESSAGES, crate::MESSAGES]).unwrap();
        let (one, two) = (EntityId(1), EntityId(2));
        for text in [
            GeometryError::GridAxisWithoutGrid { axis: one }.worded(),
            GeomError::Cancelled.worded(),
            AlignmentError::MissingSchema.worded(),
            AlignmentError::DanglingReference {
                entity: one,
                attribute: "Axis",
                target: two,
            }
            .worded(),
        ] {
            let mut gaps = Gaps::default();
            let worded = catalogue.word(&recording, &text, Some(Locale::De), &mut gaps);
            let german = worded.translation.unwrap().message;
            assert!(gaps.is_empty() && german != text, "{text}");
            assert!(!german.contains("Programmbibliothek"), "{german}");
        }
    }
}
