//! Splice's qualification and cost belong to the revealing face, not its spell program.

use crate::{CardTypeId, CostExprId, SubtypeId, TypeLine};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpliceQualification {
    CardTypes(Vec<CardTypeId>),
    Subtype(SubtypeId),
}

impl SpliceQualification {
    /// Tests the host's characteristics without changing them (CR 702.47).
    #[must_use]
    pub fn matches(&self, host: &TypeLine) -> bool {
        match self {
            Self::CardTypes(types) => types.iter().any(|kind| host.card_types.contains(kind)),
            Self::Subtype(subtype) => host.subtypes.contains(subtype),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpliceDefinition {
    pub qualification: SpliceQualification,
    pub cost: CostExprId,
    pub additional_costs: Vec<crate::AdditionalCostDefinition>,
}
