//! Derive the same mandatory replacement from the pinned stack program.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::{bound_battlefield, pending_meta, record_pending};
use crate::game::analysis::semantic_references::life_gain_choice;
use crate::game::in_flight::{InFlightStage, ObjectGroupSelection, RuleReplacementProposal};
use crate::game::life_replacement as life;
use crate::state::ObjectRole;
use crate::{
    AnalysisHandle, MagicCommand, MagicEngine, MagicOutcome, SemanticPendingLifeGainReplacement,
    SemanticReferenceGraph, SimulationError,
};
use std::collections::BTreeMap;
use vizier_core::{ActorId, ObjectId, PlayerId};

pub(super) fn restore(
    engine: &mut MagicEngine,
    graph: &SemanticReferenceGraph,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    players: &[PlayerId],
    choice: &SemanticPendingLifeGainReplacement,
) -> Result<(), SimulationError> {
    use SimulationError as Error;
    let invalid = Error::InvalidObservation;
    if !players.contains(&choice.command_player)
        || !players.contains(&choice.decision_player)
        || engine.decision_authority(choice.decision_player) != Some(graph.viewer)
        || choice.options.len() < 2
        || choice.options.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES
        || choice.prior.len()
            > crate::game::analysis::semantic_references::MAXIMUM_LIFE_GAIN_ANSWERS
        || (choice.gain <= 0) != choice.counted
        || graph
            .stack
            .last()
            .is_none_or(|entry| entry.object != choice.stack_object)
    {
        return Err(invalid);
    }
    let object = *bindings.get(&choice.stack_object).ok_or(invalid)?;
    if life::pending_stack_object(engine) != Some(object) {
        return Err(invalid);
    }
    let role = engine
        .rules_query()
        .object(object)
        .ok_or(invalid)?
        .role
        .clone();
    let meta = pending_meta(engine, choice.command_player);
    let paid = restored_payment(engine, bindings, object, &choice.paid)?;
    let mut outcome = match (life::answered_again(engine, meta, object, paid), role) {
        (Some(outcome), _) => outcome,
        (None, ObjectRole::Spell(role)) => engine.resolve_spell(meta, object, &role),
        (None, ObjectRole::StackAbility(role)) => engine.resolve_stack_ability(meta, object, &role),
        (
            None,
            ObjectRole::ZoneCard
            | ObjectRole::Permanent(_)
            | ObjectRole::Emblem { .. }
            | ObjectRole::InherentAbility(_),
        ) => return Err(invalid),
    };
    record_pending(engine, meta, outcome.clone());
    for &previous in &choice.prior {
        let MagicOutcome::SuspendedReplacement(prompt) = outcome else {
            return Err(invalid);
        };
        if prompt.authority != graph.viewer || life::pending(engine).is_none() {
            return Err(invalid);
        }
        let source = bound_battlefield(graph, bindings, previous)?;
        let option = prompt
            .options
            .iter()
            .find(|option| option.source == Some(source))
            .ok_or(invalid)?;
        outcome = engine.submit(
            crate::MagicCommandMeta {
                actor: ActorId(u64::from(graph.viewer.0)),
                player: prompt.player,
                ..meta
            },
            MagicCommand::ChooseReplacement {
                decision_id: prompt.id,
                decision_revision: prompt.expected_revision,
                option: option.id,
            },
        );
    }

    let MagicOutcome::SuspendedReplacement(mut pending) = outcome else {
        return Err(invalid);
    };
    let cursor = engine.in_flight.as_mut().ok_or(invalid)?;
    let InFlightStage::ReplacementChoice { proposal, options } = &mut cursor.stage else {
        return Err(invalid);
    };
    if life_gain_choice::asked(proposal)
        != Some((choice.decision_player, choice.gain, choice.occurrence))
        || matches!(proposal, RuleReplacementProposal::CountedEvent { .. }) != choice.counted
        || pending.authority != graph.viewer
        || pending.options != *options
        || cursor.rule_replacement_selections.len() != choice.prior.len()
        || options.len() != choice.options.len()
    {
        return Err(invalid);
    }
    let mut remaining = options.clone();
    let mut rebound = Vec::new();
    for &handle in &choice.options {
        let source = bound_battlefield(graph, bindings, handle)?;
        let index = remaining
            .iter()
            .position(|option| option.source == Some(source))
            .ok_or(invalid)?;
        let mut option = remaining.remove(index);
        option.id = u32::try_from(rebound.len() + 1).map_err(|_| invalid)?;
        rebound.push(option);
    }
    options.clone_from(&rebound);
    cursor.refresh_hash();
    pending.options = rebound;
    engine.validate_in_flight().map_err(|_| invalid)?;
    record_pending(engine, meta, MagicOutcome::SuspendedReplacement(pending));
    Ok(())
}

/// The answer of the payment that the plan moved, on the rebuilt game.
fn restored_payment(
    engine: &MagicEngine,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    object: ObjectId,
    paid: &[AnalysisHandle],
) -> Result<Option<ObjectGroupSelection>, SimulationError> {
    if paid.is_empty() {
        return Ok(None);
    }
    let invalid = SimulationError::InvalidObservation;
    let (_, choice) =
        crate::game::resolution_object_payment::answered_choice(engine, object).ok_or(invalid)?;
    let objects = paid
        .iter()
        .map(|handle| bindings.get(handle).copied().ok_or(invalid))
        .collect::<Result<Vec<_>, _>>()?;
    if objects
        .iter()
        .any(|object| !choice.candidates.contains(object))
        || crate::game::collect_evidence::payment(engine.rules_query(), object)
            .is_some_and(|payment| !payment.accepts(engine.rules_query(), &objects))
    {
        return Err(invalid);
    }
    Ok(Some(ObjectGroupSelection { choice, objects }))
}
