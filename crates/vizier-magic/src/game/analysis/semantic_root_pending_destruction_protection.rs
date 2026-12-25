//! Rebuild a destruction replacement prompt from the verified instruction and live effects.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::BTreeMap;
use vizier_core::{ObjectId, PlayerId};

use super::{bound_battlefield, pending_meta, record_pending};
use crate::game::analysis::semantic_references::{bind_destruction_option, effect_handles};
use crate::game::in_flight::{
    InFlightAction, InFlightStage, InFlightSubject, RuleReplacementProposal,
    RuleReplacementSelection,
};
use crate::game::resolution_evaluation::destruction;
use crate::game::{state_based_choice::Derived, state_based_protection};
use crate::state::ProgramEvaluation;
use crate::{
    AnalysisHandle, MagicEngine, MagicOutcome, SemanticDestructionProtectionAnswer,
    SemanticPendingDestructionProtection, SemanticReferenceGraph, SimulationError,
};

pub(super) fn restore(
    engine: &mut MagicEngine,
    graph: &SemanticReferenceGraph,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    players: &[PlayerId],
    choice: &SemanticPendingDestructionProtection,
    coin_receipt: Option<&crate::AdmittedObjectCoinReceipt>,
) -> Result<(), SimulationError> {
    let invalid = SimulationError::InvalidObservation;
    let maximum = crate::MAX_ENUMERATED_OBJECT_CANDIDATES;
    if !players.contains(&choice.command_player)
        || !players.contains(&choice.decision_player)
        || engine.decision_authority(choice.decision_player) != Some(graph.viewer)
        || engine.in_flight.is_some()
        || choice.options.len() < 2
        || choice.options.len() > maximum
        || choice.prior.len() > maximum
    {
        return Err(invalid);
    }
    if choice.coin_flip_count.is_some() != coin_receipt.is_some() {
        return Err(invalid);
    }
    let Some(stack_object) = choice.stack_object else {
        if coin_receipt.is_some() {
            return Err(invalid);
        }
        return restore_sba(engine, graph, bindings, choice);
    };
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
    let target = bound_battlefield(graph, bindings, choice.target)?;
    let coin_evaluation = coin_receipt
        .map(|receipt| restore_coin_batch(engine, graph, bindings, choice, object, receipt))
        .transpose()?;
    let bind = |object| {
        bindings
            .iter()
            .find_map(|(handle, id)| (*id == object).then_some(*handle))
            .ok_or(invalid)
    };
    let handles = effect_handles(engine)?;
    let history = replay_resolution_history(
        engine,
        graph,
        bindings,
        object,
        &choice.prior,
        coin_evaluation.as_ref(),
    )?;
    let (evaluation, chooser, stage) = rebuild(engine, object, &history, coin_evaluation.as_ref())?;
    let InFlightStage::ReplacementChoice { proposal, options } = &stage else {
        return Err(invalid);
    };
    if chooser != choice.decision_player
        || !matches!(proposal, RuleReplacementProposal::Destruction { target: protected, .. } if *protected == target)
        || options
            .iter()
            .copied()
            .map(|option| bind_destruction_option(option, &handles, bind))
            .collect::<Result<Vec<_>, _>>()?
            != choice.options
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
    cursor.evaluation = Some(evaluation);
    cursor.rule_replacement_selections = history;
    cursor.refresh_hash();
    engine.in_flight = Some(cursor);
    engine.validate_in_flight().map_err(|_| invalid)?;
    let pending = engine.pending_replacement_decision().ok_or(invalid)?;
    record_pending(engine, meta, MagicOutcome::SuspendedReplacement(pending));
    Ok(())
}

fn restore_sba(
    engine: &mut MagicEngine,
    graph: &SemanticReferenceGraph,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    choice: &SemanticPendingDestructionProtection,
) -> Result<(), SimulationError> {
    let invalid = SimulationError::InvalidObservation;
    if choice.prior_objects.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES {
        return Err(invalid);
    }
    let objects = choice
        .prior_objects
        .iter()
        .copied()
        .map(|object| bound_battlefield(graph, bindings, object))
        .collect::<Result<Vec<_>, _>>()?;
    let history = replay_sba_history(engine, graph, bindings, &objects, &choice.prior)?;
    let Derived::Pending(current) =
        state_based_protection::derive(engine, &objects, &history, false).map_err(|_| invalid)?
    else {
        return Err(invalid);
    };
    let stage = current.stage().map_err(|_| invalid)?;
    let InFlightStage::ReplacementChoice {
        proposal: RuleReplacementProposal::Destruction { target, .. },
        options,
    } = &stage
    else {
        return Err(invalid);
    };
    let chooser = engine
        .rules_query()
        .surviving_rule_chooser(current.controller)
        .ok_or(invalid)?;
    let handles = effect_handles(engine)?;
    let bind = |object| {
        bindings
            .iter()
            .find_map(|(handle, id)| (*id == object).then_some(*handle))
            .ok_or(invalid)
    };
    if chooser != choice.decision_player
        || *target != bound_battlefield(graph, bindings, choice.target)?
        || options
            .iter()
            .copied()
            .map(|option| bind_destruction_option(option, &handles, bind))
            .collect::<Result<Vec<_>, _>>()?
            != choice.options
    {
        return Err(invalid);
    }
    let meta = pending_meta(engine, choice.command_player);
    let mut cursor = InFlightAction::after_boundary(
        &engine.state,
        meta,
        InFlightSubject::TurnBoundary,
        chooser,
        stage,
    )
    .map_err(|_| invalid)?;
    cursor.rule_replacement_selections = history;
    cursor.refresh_hash();
    engine.in_flight = Some(cursor);
    engine.validate_in_flight().map_err(|_| invalid)?;
    let pending = engine.pending_replacement_decision().ok_or(invalid)?;
    record_pending(engine, meta, MagicOutcome::SuspendedReplacement(pending));
    Ok(())
}

pub(super) fn replay_sba_history(
    engine: &MagicEngine,
    graph: &SemanticReferenceGraph,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    objects: &[ObjectId],
    prior: &[SemanticDestructionProtectionAnswer],
) -> Result<Vec<RuleReplacementSelection>, SimulationError> {
    if prior.is_empty() {
        return Ok(Vec::new());
    }
    let invalid = SimulationError::InvalidObservation;
    let handles = effect_handles(engine)?;
    let bind = |object| {
        bindings
            .iter()
            .find_map(|(handle, id)| (*id == object).then_some(*handle))
            .ok_or(invalid)
    };
    let mut history = Vec::new();
    for answer in prior {
        let Derived::Pending(choice) =
            state_based_protection::derive(engine, objects, &history, true).map_err(|_| invalid)?
        else {
            return Err(invalid);
        };
        let InFlightStage::ReplacementChoice { proposal, options } =
            choice.stage().map_err(|_| invalid)?
        else {
            return Err(invalid);
        };
        let target = bound_battlefield(graph, bindings, answer.target)?;
        if !matches!(proposal, RuleReplacementProposal::Destruction { target: protected, .. } if protected == target)
        {
            return Err(invalid);
        }
        let selected = options
            .into_iter()
            .find(|&option| bind_destruction_option(option, &handles, bind) == Ok(answer.selected))
            .ok_or(invalid)?;
        history.push(RuleReplacementSelection {
            proposal,
            selected: Some(selected),
            applied_program: None,
        });
    }
    Ok(history)
}

/// The protections that were chosen in the destruction that resolves.
pub(super) fn replay_resolution_history(
    engine: &MagicEngine,
    graph: &SemanticReferenceGraph,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    object: ObjectId,
    prior: &[SemanticDestructionProtectionAnswer],
    coin_evaluation: Option<&ProgramEvaluation>,
) -> Result<Vec<RuleReplacementSelection>, SimulationError> {
    let invalid = SimulationError::InvalidObservation;
    let bind = |object| {
        bindings
            .iter()
            .find_map(|(handle, id)| (*id == object).then_some(*handle))
            .ok_or(invalid)
    };
    let handles = effect_handles(engine)?;
    let mut history = Vec::new();
    for answer in prior {
        let (_, _, stage) = rebuild(engine, object, &history, coin_evaluation)?;
        let InFlightStage::ReplacementChoice { proposal, options } = stage else {
            return Err(invalid);
        };
        let protected = bound_battlefield(graph, bindings, answer.target)?;
        if !matches!(proposal, RuleReplacementProposal::Destruction { target, .. } if target == protected)
        {
            return Err(invalid);
        }
        let selected = options
            .into_iter()
            .find(|&option| bind_destruction_option(option, &handles, bind) == Ok(answer.selected))
            .ok_or(invalid)?;
        history.push(RuleReplacementSelection {
            proposal,
            selected: Some(selected),
            applied_program: None,
        });
    }
    Ok(history)
}

fn rebuild(
    engine: &MagicEngine,
    object: ObjectId,
    history: &[RuleReplacementSelection],
    coin_evaluation: Option<&ProgramEvaluation>,
) -> Result<(ProgramEvaluation, PlayerId, InFlightStage), SimulationError> {
    let invalid = SimulationError::InvalidObservation;
    let evaluation = if let Some(coin_evaluation) = coin_evaluation {
        coin_evaluation.clone()
    } else {
        destruction::rebuild_bound_inputs(engine, object, history)
            .map_err(|_| invalid)?
            .0
    };
    let (chooser, stage) = destruction::bound_choice_at_input(engine, object, &evaluation, history)
        .map_err(|_| invalid)?;
    Ok((evaluation, chooser, stage))
}

fn restore_coin_batch(
    engine: &MagicEngine,
    graph: &SemanticReferenceGraph,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    choice: &SemanticPendingDestructionProtection,
    object: ObjectId,
    admitted: &crate::AdmittedObjectCoinReceipt,
) -> Result<ProgramEvaluation, SimulationError> {
    let invalid = SimulationError::InvalidObservation;
    let receipt = admitted.receipt();
    let (mut evaluation, mut request) =
        crate::game::resolution_evaluation::object_coins::rebuild(engine, object)
            .map_err(|_| invalid)?;
    if receipt.player != request.player
        || choice.stack_object != Some(receipt.stack_object)
        || choice.coin_flip_count.map(usize::from) != Some(receipt.flips.len())
        || receipt.flips.len() != request.objects.len()
    {
        return Err(invalid);
    }
    let mut subjects = Vec::with_capacity(receipt.flips.len());
    for flip in &receipt.flips {
        let subject = bound_battlefield(graph, bindings, flip.object)?;
        subjects.push(subject);
        if !flip.heads {
            request.tails.push(subject);
        }
    }
    subjects.sort_unstable();
    if subjects != request.objects {
        return Err(invalid);
    }
    request.tails.sort_unstable();
    request.next = u16::try_from(subjects.len()).map_err(|_| invalid)?;
    evaluation
        .requests
        .push_back(crate::state::EvaluationRequest::ObjectCoinFlips(request));
    Ok(evaluation)
}
