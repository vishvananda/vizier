//! Reconstruct a contested graveyard move from the public state-based inputs.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::destruction_protection::{replay_resolution_history, replay_sba_history};
use super::{bound_battlefield, pending_meta, record_pending};
use crate::game::analysis::semantic_references::{bind_death_option, effect_handles};
use crate::game::damage_death_replacement::DeathAnswer;
use crate::game::in_flight::{
    InFlightAction, InFlightStage, InFlightSubject, RuleReplacementProposal,
    RuleReplacementSelection,
};
use crate::game::resolution_evaluation::destruction::{self, Question};
use crate::game::state_based_choice::{Action, Derived};
use crate::game::state_based_death_choice as death;
use crate::{
    AnalysisHandle, MagicEngine, MagicOutcome, SemanticPendingDeathReplacement,
    SemanticReferenceGraph, SimulationError,
};
use std::collections::BTreeMap;
use vizier_core::{ObjectId, PlayerId};

pub(super) fn restore(
    engine: &mut MagicEngine,
    graph: &SemanticReferenceGraph,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    players: &[PlayerId],
    choice: &SemanticPendingDeathReplacement,
) -> Result<(), SimulationError> {
    let invalid = SimulationError::InvalidObservation;
    let maximum = crate::MAX_ENUMERATED_OBJECT_CANDIDATES;
    if !players.contains(&choice.command_player)
        || !players.contains(&choice.decision_player)
        || engine.decision_authority(choice.decision_player) != Some(graph.viewer)
        || engine.in_flight.is_some()
        || choice.options.len() < 2
        || choice.options.len() > maximum
        || choice.prior_objects.len() > maximum
        || choice.prior.len() > maximum
        || choice.prior_protections.len() > maximum
    {
        return Err(invalid);
    }
    if let Some(stack_object) = choice.stack_object {
        return restore_resolution(engine, graph, bindings, choice, stack_object);
    }
    let bound = |handle| bound_battlefield(graph, bindings, handle);
    let target = bound(choice.target)?;
    let objects = choice
        .prior_objects
        .iter()
        .copied()
        .map(bound)
        .collect::<Result<Vec<_>, _>>()?;
    let mut prior = Vec::new();
    let mut history = Vec::new();
    let protections =
        replay_sba_history(engine, graph, bindings, &objects, &choice.prior_protections)?;
    for answer in &choice.prior {
        let Derived::Pending(derived) =
            death::derive(engine, &objects, &protections, &prior).map_err(|_| invalid)?
        else {
            return Err(invalid);
        };
        let InFlightStage::ReplacementChoice { proposal, options } =
            derived.stage().map_err(|_| invalid)?
        else {
            return Err(invalid);
        };
        let object = bound(answer.target)?;
        if !matches!(proposal, RuleReplacementProposal::DeathZoneMove { target, .. } if target == object)
        {
            return Err(invalid);
        }
        let selected = options
            .iter()
            .copied()
            .find(|option| option.id == answer.option)
            .ok_or(invalid)?;
        prior.push(DeathAnswer {
            target: object,
            ordinal: answer.option,
        });
        history.push((proposal, selected));
    }
    let Derived::Pending(derived) =
        death::derive(engine, &objects, &protections, &prior).map_err(|_| invalid)?
    else {
        return Err(invalid);
    };
    let Action::Death {
        choice: derived_choice,
        ..
    } = &derived.action
    else {
        return Err(invalid);
    };
    let chooser = engine
        .rules_query()
        .surviving_rule_chooser(derived.controller)
        .ok_or(invalid)?;
    if derived_choice.target != target || chooser != choice.decision_player {
        return Err(invalid);
    }
    let handles = effect_handles(engine)?;
    let bind = |object| {
        bindings
            .iter()
            .find_map(|(handle, id)| (*id == object).then_some(*handle))
            .ok_or(invalid)
    };
    let options = derived_choice
        .candidates
        .iter()
        .copied()
        .map(|option| bind_death_option(option, &handles, &bind))
        .collect::<Result<Vec<_>, _>>()?;
    if options != choice.options {
        return Err(invalid);
    }
    let stage = derived.stage().map_err(|_| invalid)?;
    let meta = pending_meta(engine, choice.command_player);
    let mut cursor = InFlightAction::after_boundary(
        &engine.state,
        meta,
        InFlightSubject::TurnBoundary,
        chooser,
        stage,
    )
    .map_err(|_| invalid)?;
    cursor.rule_replacement_selections = protections;
    for (proposal, selected) in history {
        cursor
            .rule_replacement_selections
            .push(crate::game::in_flight::RuleReplacementSelection {
                proposal,
                selected: Some(selected),
                applied_program: None,
            });
    }
    cursor.refresh_hash();
    engine.in_flight = Some(cursor);
    engine.validate_in_flight().map_err(|_| invalid)?;
    let pending = engine.pending_replacement_decision().ok_or(invalid)?;
    record_pending(engine, meta, MagicOutcome::SuspendedReplacement(pending));
    Ok(())
}

/// A destination asked while a destruction resolves: the protections first,
/// then the destinations already chosen, each from the verified instruction.
fn restore_resolution(
    engine: &mut MagicEngine,
    graph: &SemanticReferenceGraph,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    choice: &SemanticPendingDeathReplacement,
    stack_object: AnalysisHandle,
) -> Result<(), SimulationError> {
    let invalid = SimulationError::InvalidObservation;
    let object = *bindings.get(&stack_object).ok_or(invalid)?;
    if !choice.prior_objects.is_empty()
        || graph
            .stack
            .last()
            .is_none_or(|entry| entry.object != stack_object)
        || engine.active_flow().stack.live_resolving() != Some(object)
    {
        return Err(invalid);
    }
    let mut history = replay_resolution_history(
        engine,
        graph,
        bindings,
        object,
        &choice.prior_protections,
        None,
    )?;
    let question = |engine: &MagicEngine, history: &[RuleReplacementSelection]| {
        let (input, _) =
            destruction::rebuild_bound_inputs(engine, object, history).map_err(|_| invalid)?;
        let (chooser, stage) = destruction::bound_choice_at_input(engine, object, &input, history)
            .map_err(|_| invalid)?;
        Ok::<_, SimulationError>((input, chooser, stage))
    };
    for answer in &choice.prior {
        let (_, _, stage) = question(engine, &history)?;
        let InFlightStage::ReplacementChoice { proposal, options } = stage else {
            return Err(invalid);
        };
        let target = bound_battlefield(graph, bindings, answer.target)?;
        if !matches!(proposal, RuleReplacementProposal::DeathZoneMove { target: dying, .. } if dying == target)
        {
            return Err(invalid);
        }
        let selected = options
            .into_iter()
            .find(|option| option.id == answer.option)
            .ok_or(invalid)?;
        history.push(RuleReplacementSelection {
            proposal,
            selected: Some(selected),
            applied_program: None,
        });
    }
    let (input, chooser, stage) = question(engine, &history)?;
    let Question::Death(derived) =
        destruction::bound_question(engine, object, &input, &history).map_err(|_| invalid)?
    else {
        return Err(invalid);
    };
    let handles = effect_handles(engine)?;
    let bind = |object| {
        bindings
            .iter()
            .find_map(|(handle, id)| (*id == object).then_some(*handle))
            .ok_or(invalid)
    };
    let options = derived
        .candidates
        .iter()
        .copied()
        .map(|option| bind_death_option(option, &handles, &bind))
        .collect::<Result<Vec<_>, _>>()?;
    if derived.target != bound_battlefield(graph, bindings, choice.target)?
        || chooser != choice.decision_player
        || options != choice.options
    {
        return Err(invalid);
    }
    let meta = pending_meta(engine, choice.command_player);
    let mut cursor = InFlightAction::after_boundary(
        &engine.state,
        meta,
        InFlightSubject::ResolutionAbility(object),
        chooser,
        stage,
    )
    .map_err(|_| invalid)?;
    cursor.evaluation = Some(input);
    cursor.rule_replacement_selections = history;
    cursor.refresh_hash();
    engine.in_flight = Some(cursor);
    engine.validate_in_flight().map_err(|_| invalid)?;
    let pending = engine.pending_replacement_decision().ok_or(invalid)?;
    record_pending(engine, meta, MagicOutcome::SuspendedReplacement(pending));
    Ok(())
}
