//! CR 702.57: hand-source reveal payment and its scoped upkeep lifetime.
use super::{EngineFault, MagicEngine, in_flight::InFlightSubject, query::RulesQuery};
use crate::state::{
    Duration, KnowledgeMask, MagicEventKind, ObjectReference, RulesSource, TurnIdRef, ZoneKind,
};
use vizier_content_magic::{AbilityDefinition, AdditionalCostDefinition};
use vizier_core::{ObjectId, PlayerId};

pub(super) fn is_ability(ability: &AbilityDefinition) -> bool {
    ability
        .additional_costs
        .iter()
        .any(|cost| matches!(cost, AdditionalCostDefinition::ForecastReveal { .. }))
}

pub(super) fn can_reveal(engine: &MagicEngine, player: PlayerId, subject: InFlightSubject) -> bool {
    let InFlightSubject::ActivatedAbility(activation) = subject else {
        return false;
    };
    let query = engine.rules_query();
    query
        .object(activation.source)
        .is_some_and(|object| object.location == query.location(ZoneKind::Hand, Some(player)))
}

pub(super) fn reveal(
    query: RulesQuery<'_>,
    source: ObjectId,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let viewers = query
        .active_game()
        .players
        .keys()
        .copied()
        .collect::<Vec<_>>();
    super::knowledge::objects_mutations_with(
        query,
        &RulesSource::Object(ObjectReference::Live(source)),
        &viewers,
        &[source],
        &super::knowledge::ObjectKnowledgeSpec {
            facts: KnowledgeMask::ALL,
            duration: Duration::ForecastReveal {
                source: ObjectReference::Live(source),
                scope: TurnIdRef {
                    game: query.address().game,
                    flow: query.active_flow_id(),
                    turn: query.active_flow().turn.turn,
                },
            },
        },
    )
}

/// Freeze a Forecast source before payment while its card is still in hand.
pub(super) fn capture_payment_source(
    engine: &MagicEngine,
    subject: InFlightSubject,
) -> Result<Option<Box<crate::state::LastKnownState>>, EngineFault> {
    let InFlightSubject::ActivatedAbility(activation) = subject else {
        return Ok(None);
    };
    let source = activation.source;
    if engine.source_ability_zone(source) != Some(ZoneKind::Hand)
        || !engine
            .effective_activated_ability_definition(source, activation.ability_ordinal)
            .is_some_and(is_ability)
    {
        return Ok(None);
    }
    let object = engine
        .state
        .objects()
        .get(source)
        .ok_or(EngineFault::AbilityDefinition)?;
    let id = crate::state::LastKnownId::from_index(
        u32::try_from(engine.state.last_known.len()).map_err(|_| EngineFault::EffectIdentity)?,
    );
    let snapshot = crate::state::capture_object_information(
        &engine.state,
        engine.pack.catalog(),
        &engine.characteristic_rules,
        object,
        engine.state.next_event,
        id,
    )
    .map_err(|_| EngineFault::InvalidResolutionEffect)?;
    Ok(Some(Box::new(snapshot)))
}

#[cfg(test)]
#[path = "forecast_tests.rs"]
pub(crate) mod tests;
