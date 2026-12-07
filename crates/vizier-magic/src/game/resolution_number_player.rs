//! CR 800.4g–h: replace a departed number chooser without changing the effect owner.

use super::in_flight::{InFlightAction, InFlightStage, InFlightSubject, PlayerChoicePurpose};
use super::{EngineFault, MagicEngine, MagicOutcome};
use vizier_core::PlayerId;

fn controller(engine: &MagicEngine, subject: InFlightSubject) -> Option<PlayerId> {
    let InFlightSubject::ResolutionAbility(object) = subject else {
        return None;
    };
    let query = engine.rules_query();
    let ability = query.resolution_ability(object)?;
    let definition = query.pack.catalog().ability(ability.definition)?;
    // Cost choices use the unpaid-cost rule, not chooser replacement.
    if definition.resolution_payment.is_some() {
        return None;
    }
    engine.resolution_stored_integer_choice(object).ok()??;
    Some(ability.controller)
}

pub(super) fn replacement(
    engine: &MagicEngine,
    subject: InFlightSubject,
) -> Option<(PlayerId, Vec<PlayerId>)> {
    let controller = controller(engine, subject)?;
    let query = engine.rules_query();
    if query.player_is_playing(controller) {
        return None;
    }
    Some((
        query.surviving_rule_chooser(controller)?,
        query.participating_players(),
    ))
}

pub(super) fn validate_selection(
    engine: &MagicEngine,
    cursor: &InFlightAction,
) -> Result<(), EngineFault> {
    let InFlightStage::PlayerChoice {
        candidates,
        purpose: PlayerChoicePurpose::ResolutionNumber(choices),
    } = &cursor.stage
    else {
        return Err(EngineFault::InvalidInFlightChoices);
    };
    if replacement(engine, cursor.subject) != Some((cursor.decision_player, candidates.clone()))
        || *choices != crate::state::StackChoices::default()
    {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    Ok(())
}

pub(super) fn resume(
    engine: &mut MagicEngine,
    player: PlayerId,
    choices: crate::state::StackChoices,
) -> MagicOutcome {
    let Some(mut cursor) = engine.in_flight.clone() else {
        return super::command::faulted(EngineFault::DecisionRouting);
    };
    let result = (|| {
        let variable = engine.expected_in_flight_variable(&cursor)?;
        cursor.decision_player = player;
        cursor.begin_variables(vec![variable], choices)?;
        engine.validate_in_flight_action(&cursor)
    })();
    if let Err(error) = result {
        return super::command::faulted(error);
    }
    engine.in_flight = Some(cursor);
    MagicOutcome::SuspendedVariables(
        engine
            .pending_variable_decision()
            .expect("validated replacement chooser"),
    )
}

pub(super) fn validate_answerer(
    engine: &MagicEngine,
    cursor: &InFlightAction,
) -> Result<(), EngineFault> {
    let Some(controller) = controller(engine, cursor.subject) else {
        return Ok(());
    };
    let query = engine.rules_query();
    if !query.player_is_playing(cursor.decision_player)
        || (query.player_is_playing(controller) && cursor.decision_player != controller)
    {
        return Err(EngineFault::InvalidInFlightVariables);
    }
    Ok(())
}
