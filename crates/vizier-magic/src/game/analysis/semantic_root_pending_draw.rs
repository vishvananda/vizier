#![forbid(clippy::wildcard_enum_match_arm)]
//! Rederive a public draw-replacement prompt by replaying its bound answers.

use super::{pending_meta, record_pending};
#[path = "semantic_root_pending_dredge.rs"]
mod evaluated;
use crate::game::in_flight::{InFlightStage, InFlightSubject, RuleReplacementProposal};
use crate::state::ObjectRole;
use crate::{
    AnalysisHandle, MagicEngine, MagicOutcome, ReplacementChoiceKind,
    SemanticPendingDrawReplacement, SemanticReferenceGraph, SimulationError,
};
use evaluated::bound_source;
use std::collections::BTreeMap;
use vizier_core::{ObjectId, PlayerId};

pub(super) fn restore(
    engine: &mut MagicEngine,
    graph: &SemanticReferenceGraph,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    players: &[PlayerId],
    choice: &SemanticPendingDrawReplacement,
) -> Result<(), SimulationError> {
    use SimulationError as Error;
    if !players.contains(&choice.command_player)
        || !players.contains(&choice.decision_player)
        || !players.contains(&choice.draw_player)
        || (engine.decision_authority(choice.decision_player) != Some(graph.viewer)
            && !crate::game::dredge::public_wait(graph))
        || choice.prior.len() > 64
        || choice.options.is_empty()
        || choice.options.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES
    {
        return Err(Error::InvalidObservation);
    }
    let meta = pending_meta(engine, choice.command_player);
    let outcome = if choice.remaining_draws.is_some() {
        evaluated::restore(engine, graph, bindings, choice, meta)?
    } else if let Some(handle) = choice.stack_object {
        if !graph.stack.iter().any(|entry| entry.object == handle) {
            return Err(Error::InvalidObservation);
        }
        let object = *bindings.get(&handle).ok_or(Error::InvalidObservation)?;
        if engine.stack_objects().last().copied() != Some(object) {
            return Err(Error::InvalidObservation);
        }
        match engine
            .state
            .objects()
            .get(object)
            .map(|row| row.role.clone())
        {
            Some(ObjectRole::Spell(role)) => engine.resolve_spell(meta, object, &role),
            Some(ObjectRole::StackAbility(role)) => {
                engine.resolve_stack_ability(meta, object, &role)
            }
            Some(
                ObjectRole::ZoneCard
                | ObjectRole::Permanent(_)
                | ObjectRole::InherentAbility(_)
                | ObjectRole::Emblem { .. },
            )
            | None => return Err(Error::InvalidObservation),
        }
    } else {
        if !engine.stack_objects().is_empty() {
            return Err(Error::InvalidObservation);
        }
        engine.advance_empty_stack(meta)
    };
    if !matches!(outcome, MagicOutcome::SuspendedReplacement(_)) {
        return Err(Error::InvalidObservation);
    }
    record_pending(engine, meta, outcome.clone());
    let outcome = replay_prior(engine, graph, bindings, choice, outcome)?;
    let MagicOutcome::SuspendedReplacement(mut pending) = outcome else {
        return Err(Error::InvalidObservation);
    };
    let cursor = engine.in_flight.as_ref().ok_or(Error::InvalidObservation)?;
    let InFlightStage::ReplacementChoice { proposal, options } = &cursor.stage else {
        return Err(Error::InvalidObservation);
    };
    if cursor
        .evaluation
        .as_ref()
        .and_then(crate::state::ProgramEvaluation::pending_draw)
        .map(|request| request.count)
        != choice.remaining_draws
        || !matches!(
            cursor.subject,
            InFlightSubject::TurnBoundary | InFlightSubject::ResolutionAbility(_)
        )
        || cursor.decision_player != choice.decision_player
        || *proposal
            != (RuleReplacementProposal::Draw {
                player: choice.draw_player,
                occurrence: choice.occurrence,
            })
    {
        return Err(Error::InvalidObservation);
    }
    if options.len() != choice.options.len() {
        return Err(Error::InvalidObservation);
    }
    // Option labels belong to the issued decision. Native reconstruction may
    // allocate these same sources in another order; bind the offered domain
    // and preserve each label's source instead of reissuing different labels.
    let mut remaining = options.clone();
    let mut rebound = Vec::with_capacity(choice.options.len());
    for (index, source) in choice.options.iter().enumerate() {
        let source = bound_source(graph, bindings, *source)?;
        let position = remaining
            .iter()
            .position(|option| {
                option.kind == ReplacementChoiceKind::SkipDraw && option.source == Some(source)
            })
            .ok_or(Error::InvalidObservation)?;
        let mut option = remaining.remove(position);
        option.id = u32::try_from(index)
            .ok()
            .and_then(|index| index.checked_add(1))
            .ok_or(Error::InvalidObservation)?;
        rebound.push(option);
    }
    if pending.player != choice.decision_player || pending.options != *options {
        return Err(Error::InvalidObservation);
    }
    let cursor = engine.in_flight.as_mut().ok_or(Error::InvalidObservation)?;
    let InFlightStage::ReplacementChoice { options, .. } = &mut cursor.stage else {
        return Err(Error::InvalidObservation);
    };
    options.clone_from(&rebound);
    cursor.refresh_hash();
    pending.options = rebound;
    let meta = cursor.meta;
    engine
        .validate_in_flight()
        .map_err(|_| Error::InvalidObservation)?;
    record_pending(engine, meta, MagicOutcome::SuspendedReplacement(pending));
    Ok(())
}

fn replay_prior(
    engine: &mut MagicEngine,
    graph: &SemanticReferenceGraph,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    choice: &SemanticPendingDrawReplacement,
    mut outcome: MagicOutcome,
) -> Result<MagicOutcome, SimulationError> {
    use SimulationError as Error;
    for answer in &choice.prior {
        let MagicOutcome::SuspendedReplacement(pending) = &outcome else {
            return Err(Error::InvalidObservation);
        };
        let cursor = engine.in_flight.as_ref().ok_or(Error::InvalidObservation)?;
        let InFlightStage::ReplacementChoice { proposal, options } = &cursor.stage else {
            return Err(Error::InvalidObservation);
        };
        if *proposal
            != (RuleReplacementProposal::Draw {
                player: answer.player,
                occurrence: answer.occurrence,
            })
            || !graph
                .players
                .iter()
                .any(|player| player.id == pending.player)
        {
            return Err(Error::InvalidObservation);
        }
        let option = match answer.source {
            Some(handle) => {
                let source = bound_source(graph, bindings, handle)?;
                pending
                    .options
                    .iter()
                    .find(|option| {
                        option.kind == ReplacementChoiceKind::SkipDraw
                            && option.source == Some(source)
                    })
                    .ok_or(Error::InvalidObservation)?
                    .id
            }
            None => 0,
        };
        let command = pending.choose(option).ok_or(Error::InvalidObservation)?;
        let chooser = pending.player;
        if chooser != graph.viewer
            && crate::game::skip_replacement::public_draw_replacement_chooser(
                engine,
                proposal,
                options,
                &cursor.rule_replacement_selections,
            ) != Some(chooser)
        {
            return Err(Error::InvalidObservation);
        }
        let meta = pending_meta(engine, chooser);
        outcome = engine.submit(meta, command);
    }
    Ok(outcome)
}
