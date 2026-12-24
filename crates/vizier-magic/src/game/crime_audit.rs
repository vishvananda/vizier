//! Reconstruct CR 700.13 observations from committed announcement boundaries.
use vizier_core::{ObjectId, PlayerId};

use super::query::RulesQuery;
use super::{EngineFault, MagicEngine, SimulationError};
use crate::state::{
    CastMethod, EventTransaction, MagicEventKind, ObjectReference, ObjectRole, ObjectState,
    StackChoices, TargetRef, ZoneKind,
};

impl MagicEngine {
    /// Reports the sources of the player's committed crimes in announcement order.
    ///
    /// # Errors
    /// Requires the complete native journal. Returns a fault if an announcement
    /// or its source cannot be reconstructed at the event that committed it.
    #[doc(hidden)]
    pub fn audit_committed_crimes(&self, player: PlayerId) -> Result<Vec<String>, SimulationError> {
        if self.journal_base_state.is_some() {
            return Err(SimulationError::IncompleteKnowledge);
        }
        let mut state = self
            .initial_state
            .lock()
            .map_err(|_| SimulationError::InvalidObservation)?
            .clone();
        let mut names = Vec::new();
        for batch in &self.batches {
            let mut transaction = EventTransaction::new(
                &mut state,
                super::command::MAXIMUM_EVENT_TRANSACTION_ENTRIES,
            );
            for event in &batch.events {
                let trigger_announcement = match &event.kind {
                    MagicEventKind::StackChoicesChanged { object, .. } => {
                        super::trigger_placement::is_pending_target(
                            transaction.state(),
                            &self.pack,
                            *object,
                        )
                        .then_some(*object)
                    }
                    _ => None,
                };
                transaction.stage(event).map_err(replay_error)?;
                let state = transaction.state();
                let mut observe = |row: &ObjectState| -> Result<(), SimulationError> {
                    let flow = state
                        .active_or_enclosing_flow(row.game)
                        .ok_or(SimulationError::InvalidObservation)?;
                    let query = self
                        .query_environment()
                        .for_flow(state, flow.address())
                        .map_err(|_| SimulationError::InvalidObservation)?;
                    if let Some(name) = committed_crime(query, row, player)? {
                        names.push(name);
                    }
                    Ok(())
                };
                match &event.kind {
                    MagicEventKind::ZoneChanged(batch) => {
                        for row in batch.transitions.iter().flat_map(|row| &row.successors) {
                            if matches!(row.object.role, ObjectRole::Spell(_)) {
                                observe(&row.object)?;
                            }
                        }
                    }
                    MagicEventKind::ObjectCreated { object, .. }
                        if matches!(object.role, ObjectRole::StackAbility(_)) =>
                    {
                        observe(object)?;
                    }
                    MagicEventKind::StackChoicesChanged { .. } => {
                        if let Some(object) = trigger_announcement {
                            observe(
                                state
                                    .objects()
                                    .get(object)
                                    .ok_or(SimulationError::InvalidObservation)?,
                            )?;
                        }
                    }
                    _ => {}
                }
            }
            transaction.commit().map_err(replay_error)?;
        }
        Ok(names)
    }
}

fn replay_error(_: crate::state::EventApplyError) -> SimulationError {
    SimulationError::RulesFault(EngineFault::EventApply)
}

/// The player who put this spell or ability on the stack and the choices made
/// for it. A copy is not cast or activated.
pub(super) fn announced(object: &ObjectState) -> Option<(PlayerId, &StackChoices)> {
    match &object.role {
        ObjectRole::Spell(spell) if spell.cast_via != CastMethod::Copy => {
            Some((spell.controller, &spell.choices))
        }
        ObjectRole::StackAbility(ability) if !ability.is_copy => {
            Some((ability.controller, &ability.choices))
        }
        _ => None,
    }
}

/// CR 700.13: a target is an opponent, something an opponent controls, or a
/// card in an opponent's graveyard. One pass over the chosen targets.
pub(super) fn targets_opponent(
    query: RulesQuery<'_>,
    player: PlayerId,
    choices: &StackChoices,
) -> Result<bool, SimulationError> {
    for target in choices.targets() {
        let opponent = match target {
            TargetRef::Player(player) => Some(*player),
            TargetRef::Object(target) => target_player(query, *target)?,
            TargetRef::Team(_) => None,
        };
        if opponent.is_some_and(|target| query.players_are_opponents(player, target)) {
            return Ok(true);
        }
    }
    Ok(false)
}

fn committed_crime(
    query: RulesQuery<'_>,
    object: &ObjectState,
    player: PlayerId,
) -> Result<Option<String>, SimulationError> {
    let Some((controller, choices)) = announced(object) else {
        return Ok(None);
    };
    if controller != player || !targets_opponent(query, player, choices)? {
        return Ok(None);
    }
    let mut source = if let ObjectRole::StackAbility(ability) = &object.role {
        ability.source.clone()
    } else {
        ObjectReference::Live(object.id)
    };
    query
        .resume_information_reference(&mut source)
        .ok_or(SimulationError::IncompleteKnowledge)?;
    let name = match source {
        ObjectReference::Live(object) => {
            query
                .current_characteristics(object)
                .map_err(|_| SimulationError::RulesFault(EngineFault::Characteristics))?
                .name
        }
        ObjectReference::LastKnown(id) => {
            query
                .last_known(id)
                .ok_or(SimulationError::IncompleteKnowledge)?
                .characteristics
                .name
        }
    };
    let name = query
        .pack
        .catalog()
        .registries
        .card_names
        .get(name)
        .ok_or(SimulationError::IncompleteKnowledge)?;
    Ok(Some(name.external_id.clone()))
}

fn target_player(
    query: RulesQuery<'_>,
    target: ObjectId,
) -> Result<Option<PlayerId>, SimulationError> {
    let mut reference = ObjectReference::Live(target);
    query
        .resume_information_reference(&mut reference)
        .ok_or(SimulationError::IncompleteKnowledge)?;
    let object = query
        .reference_object(&reference)
        .ok_or(SimulationError::IncompleteKnowledge)?;
    let region = query
        .active_game()
        .regions
        .get(object.location.region)
        .ok_or(SimulationError::IncompleteKnowledge)?;
    match region.kind {
        ZoneKind::Battlefield | ZoneKind::Stack => {
            let controller = match reference {
                ObjectReference::Live(object) => query.controller(object),
                ObjectReference::LastKnown(id) => query
                    .last_known(id)
                    .and_then(|row| row.characteristics.controller),
            };
            controller
                .map(Some)
                .ok_or(SimulationError::IncompleteKnowledge)
        }
        ZoneKind::Graveyard => query
            .reference_owner(&reference)
            .map(Some)
            .ok_or(SimulationError::IncompleteKnowledge),
        _ => Ok(None),
    }
}
