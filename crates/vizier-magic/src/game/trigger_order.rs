use super::command::rejected;
use super::in_flight::{InFlightAction, InFlightStage, InFlightSubject};
use super::{
    CommandRejection, EngineFault, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome,
    PendingTriggerOrderDecision,
};
use crate::state::{FlowAddress, MatchStatus, PriorityState, RuleTag, RulesSource};

impl MagicEngine {
    #[must_use]
    pub fn pending_trigger_order_decision(&self) -> Option<PendingTriggerOrderDecision> {
        let cursor = self.in_flight.as_ref()?;
        let InFlightStage::TriggerOrder { candidates } = &cursor.stage else {
            return None;
        };
        Some(PendingTriggerOrderDecision {
            id: cursor.decision,
            player: cursor.decision_player,
            authority: self.decision_authority(cursor.decision_player)?,
            expected_revision: cursor.decision_revision,
            candidates: candidates.clone(),
        })
    }
}

pub(super) fn begin_pending(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
) -> Result<bool, EngineFault> {
    if engine.in_flight.is_some()
        || engine.active_flow().stack.resolving.is_some()
        || matches!(engine.state.status, MatchStatus::Ended { .. })
        || super::trigger_placement::pending_target(&engine.state, &engine.pack).is_some()
    {
        return Ok(false);
    }
    let Some((player, candidates)) = super::trigger_placement::order_candidates(&engine.state)
    else {
        return Ok(false);
    };
    engine.in_flight = Some(InFlightAction::for_trigger_order(
        &engine.state,
        meta,
        player,
        candidates,
    )?);
    Ok(true)
}

pub(super) fn validate(engine: &MagicEngine, cursor: &InFlightAction) -> Result<(), EngineFault> {
    let expected = FlowAddress {
        game: engine.state.active_game_id(),
        flow: engine.active_flow_id(),
    };
    let InFlightStage::TriggerOrder { candidates } = &cursor.stage else {
        return Err(EngineFault::InvalidInFlightChoices);
    };
    if cursor.subject != InFlightSubject::TriggerPlacement(expected)
        || !matches!(
            engine.active_flow().priority,
            PriorityState::TriggerPlacement { .. }
        )
        || engine.active_flow().stack.resolving.is_some()
        || super::trigger_placement::pending_target(&engine.state, &engine.pack).is_some()
        || super::trigger_placement::order_candidates(&engine.state).as_ref()
            != Some(&(cursor.decision_player, candidates.clone()))
        || !cursor.activated_mana_abilities.is_empty()
        || !cursor.activated_special_mana.is_empty()
        || !cursor.object_group_selections.is_empty()
        || !cursor.discard_placement_selections.is_empty()
    {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    Ok(())
}

pub(super) fn resume(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    command: MagicCommand,
) -> MagicOutcome {
    let MagicCommand::ChooseTriggerOrder {
        decision_id,
        decision_revision,
        order,
    } = &command
    else {
        return rejected(CommandRejection::IllegalObjectDecision);
    };
    let (key, _) = match engine.stored_resume(meta, &command) {
        Ok(found) => found,
        Err(outcome) => return *outcome,
    };
    if let Err(error) = engine.validate_meta(meta) {
        return rejected(error);
    }
    let Some(cursor) = engine.in_flight.as_ref() else {
        return rejected(CommandRejection::NoPendingDecision);
    };
    if cursor.decision_player != meta.player
        || !cursor.matches_resume_meta(meta)
        || cursor.decision != *decision_id
        || cursor.decision_revision != *decision_revision
        || cursor.validate_fence_in(engine).is_err()
        || validate(engine, cursor).is_err()
    {
        return rejected(CommandRejection::IllegalObjectDecision);
    }
    let InFlightStage::TriggerOrder { candidates } = &cursor.stage else {
        return rejected(CommandRejection::IllegalObjectDecision);
    };
    let Some(triggers) = order
        .iter()
        .map(|id| {
            id.checked_sub(1)
                .and_then(|index| candidates.get(index as usize))
                .copied()
        })
        .collect::<Option<Vec<_>>>()
    else {
        return rejected(CommandRejection::IllegalObjectDecision);
    };
    let Some(event) =
        super::trigger_placement::ordered_event(&engine.state, meta.player, &triggers)
    else {
        return rejected(CommandRejection::IllegalObjectDecision);
    };
    let suspended = engine.in_flight.take().expect("validated trigger order");
    let outcome = engine.commit(meta, RulesSource::Rule(RuleTag(603)), vec![event]);
    if matches!(
        outcome,
        MagicOutcome::Committed(_) | MagicOutcome::WorkYield(_)
    ) {
        if let Some(next) = engine.in_flight.as_mut() {
            next.meta.actor = suspended.meta.actor;
            next.meta.player = suspended.meta.player;
            next.meta.origin = suspended.meta.origin;
            next.refresh_hash();
        }
        return engine.record_resumed_outcome(key, meta, command, outcome);
    }
    engine.in_flight = Some(suspended);
    outcome
}
