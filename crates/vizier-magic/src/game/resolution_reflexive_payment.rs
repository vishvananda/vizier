//! A paid instruction queues its nonintrinsic companion before priority returns.
use super::{EngineFault, MagicEngine};
use crate::state::{MagicEventKind, StackAbilityState};
use vizier_content_magic::{AbilityDefinition, ResolutionPaymentCost, ResolutionPaymentOutcome};

pub(super) fn consequence(
    engine: &MagicEngine,
    ability: &StackAbilityState,
    definition: &AbilityDefinition,
    outcome: ResolutionPaymentOutcome,
) -> Result<Option<MagicEventKind>, EngineFault> {
    let Some(payment) = &definition.resolution_payment else {
        return Ok(None);
    };
    let ResolutionPaymentCost::FixedReflexive {
        reflexive_ordinal, ..
    } = payment.cost
    else {
        return Ok(None);
    };
    if outcome != ResolutionPaymentOutcome::Paid {
        return Ok(None);
    }
    let companion = engine
        .pack
        .catalog()
        .ability_on_owner(definition.owner, reflexive_ordinal)
        .ok_or(EngineFault::AbilityDefinition)?;
    let companion = engine
        .pack
        .catalog()
        .ability(companion)
        .ok_or(EngineFault::AbilityDefinition)?;
    let observed = super::triggers::ObservedTrigger {
        address: engine.rules_query().address(),
        source: ability.source.clone(),
        ability: companion.clone(),
        controller: ability.controller,
        caused_by: engine.state.next_event,
        captured: Vec::new(),
    };
    let mut events = super::triggers::enqueue_triggers(&engine.state, vec![observed])?;
    if events.len() > 1 {
        return Err(EngineFault::AbilityDefinition);
    }
    Ok(events.pop())
}

#[cfg(test)]
#[path = "resolution_reflexive_payment_tests.rs"]
pub(crate) mod tests;
