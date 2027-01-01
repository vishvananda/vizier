//! Attribute an omitted mana offer to the controlled cast's spend restriction.

use crate::game::controlled_play;
use crate::game::in_flight::InFlightStage;
use crate::state::ManaKind;
use crate::{AnalysisHandle, CardPack};

use super::recipient_payment::materialize_position;
use super::{PaymentOutcomeScope, PaymentPlanningLimits, SemanticSearchRequest, SimulationError};

/// Prove the named lands would otherwise offer mana at this payment boundary
/// and that the controlled spell's contribution check excluded those offers.
/// The evidence comes from the chooser's independently reconstructed position.
///
/// # Errors
/// Rejects non-payment roots, foreign handles, and unavailable cost queries.
pub fn quote_controlled_mana_refusal(
    pack: &CardPack,
    request: &SemanticSearchRequest<'_>,
    sources: &[AnalysisHandle],
    color: Option<ManaKind>,
) -> Result<bool, SimulationError> {
    if sources.is_empty()
        || sources.iter().any(|source| {
            !request
                .graph
                .battlefield
                .iter()
                .any(|row| row.handle == *source)
        })
    {
        return Err(SimulationError::InvalidAction);
    }
    let (position, _) = materialize_position(
        pack,
        request,
        PaymentPlanningLimits {
            outcome_scope: PaymentOutcomeScope::CostBoundary,
            ..Default::default()
        },
    )?;
    let engine = position.engine();
    let cursor = engine
        .in_flight
        .as_ref()
        .ok_or(SimulationError::InvalidAction)?;
    if !matches!(cursor.stage, InFlightStage::Payment(_))
        || !controlled_play::is_instructed_cast(engine, cursor.subject)
    {
        return Err(SimulationError::InvalidAction);
    }
    let before = engine.payable_mana_abilities_before_instruction(
        cursor.decision_player,
        cursor.subject,
        &cursor.activated_mana_abilities,
    );
    let mut after = before.clone();
    controlled_play::mana::retain(
        engine,
        cursor.decision_player,
        cursor.subject,
        &cursor.activated_mana_abilities,
        &mut after,
    );
    for handle in sources {
        let object = position
            .root_bindings()
            .get(handle)
            .ok_or(SimulationError::InvalidAction)?;
        let mut denied = false;
        for offer in before.iter().filter(|offer| offer.source == *object) {
            let units = engine
                .mana_units_for(cursor.decision_player, *offer)
                .ok_or(SimulationError::QueryUnavailable)?;
            if units
                .iter()
                .any(|unit| color.is_none_or(|kind| kind == unit.kind))
            {
                if after.contains(offer) {
                    return Ok(false);
                }
                denied = true;
            }
        }
        if !denied {
            return Ok(false);
        }
    }
    Ok(true)
}
