//! Direct mana-cost dependencies retained with an ability's typed definition.
use crate::ability_spec::ResolutionPaymentCostSpec;
use crate::{
    AbilityDefinition, CatalogError, CompiledAbility, CostExprId, ManaCostExpr,
    ResolutionPaymentCost,
};
pub(super) fn bindings(
    source: &CompiledAbility,
    definition: &AbilityDefinition,
) -> Result<Vec<(CostExprId, ManaCostExpr)>, CatalogError> {
    let mut costs = Vec::new();
    for (id, expected) in [
        (
            definition.activation.as_ref().and_then(|a| a.mana_cost),
            source
                .spec
                .activation
                .as_ref()
                .and_then(|a| a.mana_cost.as_ref()),
        ),
        (
            definition
                .target_count_cost_increase
                .as_ref()
                .map(|c| c.cost),
            source
                .spec
                .target_count_cost_increase
                .as_ref()
                .map(|c| &c.cost),
        ),
        (
            definition
                .mode_choice
                .as_ref()
                .and_then(|m| m.entwine.as_ref())
                .map(|e| e.mana_cost),
            source
                .spec
                .mode_choice
                .as_ref()
                .and_then(|m| m.extension.entwine.as_ref())
                .map(|e| &e.mana_cost),
        ),
        (
            definition
                .mode_choice
                .as_ref()
                .and_then(|m| m.escalate.as_ref())
                .map(|e| e.mana_cost),
            source
                .spec
                .mode_choice
                .as_ref()
                .and_then(|m| m.extension.escalate.as_ref())
                .map(|e| &e.mana_cost),
        ),
        (
            definition
                .resolution_payment
                .as_ref()
                .and_then(|p| payment_id(&p.cost)),
            source
                .spec
                .resolution_payment
                .as_ref()
                .and_then(|p| payment_cost(&p.cost)),
        ),
    ] {
        match (id, expected) {
            (Some(id), Some(cost)) => costs.push((id, cost.clone())),
            (None, None) => {}
            (Some(_), None) | (None, Some(_)) => return Err(CatalogError::InvalidReference),
        }
    }
    Ok(costs)
}
fn payment_cost(cost: &ResolutionPaymentCostSpec) -> Option<&ManaCostExpr> {
    match cost {
        ResolutionPaymentCostSpec::Fixed(cost)
        | ResolutionPaymentCostSpec::FixedReflexive { cost, .. }
        | ResolutionPaymentCostSpec::PerSelectedPermanent { cost, .. }
        | ResolutionPaymentCostSpec::PerSourceCounter { cost, .. }
        | ResolutionPaymentCostSpec::PerSourceCounterAndLife { cost, .. } => Some(cost),
        ResolutionPaymentCostSpec::PlayerCounters { .. }
        | ResolutionPaymentCostSpec::CollectEvidence { .. }
        | ResolutionPaymentCostSpec::AnyAmount
        | ResolutionPaymentCostSpec::DynamicGeneric(_)
        | ResolutionPaymentCostSpec::SourceCounters { .. }
        | ResolutionPaymentCostSpec::MoveSelectedPermanents { .. }
        | ResolutionPaymentCostSpec::PerSourceCounterLife { .. }
        | ResolutionPaymentCostSpec::PerSourceCounterPlacement { .. }
        | ResolutionPaymentCostSpec::DiscardCards { .. }
        | ResolutionPaymentCostSpec::MillCards { .. }
        | ResolutionPaymentCostSpec::Life { .. }
        | ResolutionPaymentCostSpec::AnteTopCardOfLibrary => None,
    }
}
fn payment_id(cost: &ResolutionPaymentCost) -> Option<CostExprId> {
    match cost {
        ResolutionPaymentCost::Fixed(cost)
        | ResolutionPaymentCost::FixedReflexive { cost, .. }
        | ResolutionPaymentCost::PerSelectedPermanent { cost, .. }
        | ResolutionPaymentCost::PerSourceCounter { cost, .. }
        | ResolutionPaymentCost::PerSourceCounterAndLife { cost, .. } => Some(*cost),
        ResolutionPaymentCost::PlayerCounters { .. }
        | ResolutionPaymentCost::CollectEvidence { .. }
        | ResolutionPaymentCost::AnyAmount
        | ResolutionPaymentCost::DynamicGeneric(_)
        | ResolutionPaymentCost::SourceCounters { .. }
        | ResolutionPaymentCost::MoveSelectedPermanents { .. }
        | ResolutionPaymentCost::PerSourceCounterLife { .. }
        | ResolutionPaymentCost::PerSourceCounterPlacement { .. }
        | ResolutionPaymentCost::DiscardCards { .. }
        | ResolutionPaymentCost::MillCards { .. }
        | ResolutionPaymentCost::Life { .. }
        | ResolutionPaymentCost::AnteTopCardOfLibrary => None,
    }
}
