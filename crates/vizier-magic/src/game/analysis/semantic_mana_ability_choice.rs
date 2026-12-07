//! Recipient-bound forced mana-source choice during spell resolution.

use super::{SemanticPendingManaAbilityChoice, SemanticSelectedManaSource, pending_subject};
use crate::game::analysis::simulation_actions::Context;
use crate::game::in_flight::{InFlightStage, InFlightSubject};
use crate::{CommandOrigin, MagicEngine, SimulationError};

pub(super) fn export(
    engine: &MagicEngine,
    context: &Context,
) -> Result<Option<SemanticPendingManaAbilityChoice>, SimulationError> {
    let Some(cursor) = engine.in_flight.as_ref() else {
        return Ok(None);
    };
    let InFlightStage::ManaAbilityChoice { lands } = &cursor.stage else {
        return Ok(None);
    };
    if !matches!(cursor.subject, InFlightSubject::ResolutionSpell(_))
        || engine.decision_authority(cursor.decision_player) != Some(context.view.viewer)
        || engine.boundary_work.is_some()
        || cursor.meta.origin != CommandOrigin::Player
        || cursor.evaluation.is_some()
        || cursor.boundary_damage.is_some()
        || !cursor.activated_special_mana.is_empty()
        || !cursor.object_group_selections.is_empty()
        || !cursor.discard_placement_selections.is_empty()
        || !cursor.rule_replacement_selections.is_empty()
        || crate::game::forced_mana_transfer::validate_in_flight(engine, cursor).is_err()
    {
        return Ok(None);
    }
    let Some(subject) = pending_subject(cursor, context)? else {
        return Ok(None);
    };
    let lands = match lands
        .iter()
        .map(|land| context.bound_object(*land))
        .collect::<Result<Vec<_>, _>>()
    {
        Ok(lands) => lands,
        Err(SimulationError::IncompleteKnowledge) => return Ok(None),
        Err(error) => return Err(error),
    };
    let selected_sources = match cursor
        .activated_mana_abilities
        .iter()
        .map(|activation| {
            Ok(SemanticSelectedManaSource {
                source: context.bound_object(activation.source)?,
                ability_ordinal: activation.ability_ordinal,
                mana_kind: activation.mana_kind,
                sacrifice: activation
                    .sacrifice
                    .map(|object| context.bound_object(object))
                    .transpose()?,
                counters_removed: activation.counters_removed,
            })
        })
        .collect::<Result<Vec<_>, SimulationError>>()
    {
        Ok(selected) => selected,
        Err(SimulationError::IncompleteKnowledge) => return Ok(None),
        Err(error) => return Err(error),
    };
    let candidates = crate::game::forced_mana_transfer::pending(engine)
        .ok_or(SimulationError::InvalidObservation)?
        .sources
        .iter()
        .map(|activation| {
            Ok(SemanticSelectedManaSource {
                source: context.bound_object(activation.source)?,
                ability_ordinal: activation.ability_ordinal,
                mana_kind: activation.mana_kind,
                sacrifice: activation
                    .sacrifice
                    .map(|object| context.bound_object(object))
                    .transpose()?,
                counters_removed: activation.counters_removed,
            })
        })
        .collect::<Result<Vec<_>, SimulationError>>()?;
    Ok(Some(SemanticPendingManaAbilityChoice {
        subject,
        command_player: cursor.meta.player,
        decision_player: cursor.decision_player,
        lands,
        selected_sources,
        candidates,
    }))
}
