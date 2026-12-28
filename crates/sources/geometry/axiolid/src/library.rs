//! The libraries' errors a refusal of this adapter names.

#[cfg(test)]
mod tests {
    /// The variants a refusal may name by its `Debug` text
    /// ([`axioval_ir::wording::debugged`]), each a text of the catalogue.
    const VARIANTS: &[&str] = &[
        "BarrierTooShort",
        "BudgetExceeded",
        "Cancelled",
        "CostCrossing",
        "CrossingObstacles",
        "Degenerate",
        "DegenerateTriangle",
        "Empty",
        "EmptyMesh",
        "EmptyTarget",
        "EvidenceFidelityMismatch",
        "Exceeds",
        "Exhausted",
        "HoleOutsideOuter",
        "HolesOverlap",
        "IndexOutOfRange",
        "InvalidAccuracy",
        "InvalidBarrier",
        "InvalidBudget",
        "InvalidFactor",
        "InvalidFrame",
        "InvalidGap",
        "InvalidMeasurement",
        "InvalidObstacle",
        "InvalidOffsetDistance",
        "InvalidOffsetStyle",
        "InvalidParameter",
        "InvalidRadius",
        "InvalidSpacing",
        "InvalidThreshold",
        "InvalidTolerance",
        "InvalidWeight",
        "MeshNotSurfaceUsable",
        "MeshNotVolumeUsable",
        "MeshNotWindingUsable",
        "MismatchedMaps",
        "NoBody",
        "NoTargets",
        "NoVolume",
        "NonFinite",
        "NonFiniteInput",
        "NonFinitePoint",
        "NonFiniteQuery",
        "NotAQuad",
        "NotATriangle",
        "NotCertified",
        "NotClosed",
        "NotClosedOrientedCycle",
        "NotFiniteAndNonNegative",
        "NotInside",
        "NotPerpendicular",
        "NotRightHanded",
        "NotUnitLength",
        "OverBudget",
        "Overlay",
        "PolygonsOverlap",
        "PositionIndexOutOfRange",
        "Primitive",
        "Refused",
        "RepeatedVertex",
        "RingTooShort",
        "Route",
        "SameObject",
        "SelfIntersecting",
        "SelfIntersection",
        "TargetOutside",
        "TooManyVertices",
        "TriangleIndexOutOfRange",
        "Triangulation",
        "Unavailable",
        "Undecidable",
        "Undecided",
        "Unreachable",
        "Unsettled",
        "UnsupportedProjection",
        "ZeroArea",
        "ZeroDirection",
        "ZeroRadiusArc",
        "ZeroSignedVolume",
        "ZeroSurfaceArea",
    ];

    #[test]
    fn every_variant_has_an_entry() {
        for variant in VARIANTS {
            let entry = format!(": \"{variant}\"");
            assert!(crate::MESSAGES.en.contains(&entry), "{variant}");
        }
    }

    #[test]
    fn the_libraries_name_their_variants_so() {
        use axiolid_overlay::OverlayError;
        use axiolid_route::RouteError;
        for (named, error) in [
            ("ZeroArea", format!("{:?}", OverlayError::ZeroArea)),
            ("Unsettled", format!("{:?}", OverlayError::Unsettled)),
            ("RingTooShort", format!("{:?}", RouteError::RingTooShort)),
        ] {
            assert_eq!(named, error);
            assert!(VARIANTS.contains(&named));
        }
    }
}
