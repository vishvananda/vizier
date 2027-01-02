//! Derive the same replacement and its options from the pinned stack program.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::{bound_battlefield, pending_meta, record_pending};
use crate::game::analysis::semantic_references::life_gain_choice;
use crate::game::in_flight::{
    InFlightAction, InFlightStage, InFlightSubject, ObjectGroupSelection, RuleReplacementProposal,
};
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
        || !choice.valid_token_order()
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
    let staged = engine.active_flow().stack.live_resolving() == Some(object);
    if life::pending_stack_object(engine) != Some(object)
        || staged
            != (choice.token_input.is_some()
                || !choice.token_groups.is_empty()
                || choice.token_remaining_work.is_some())
        || (!staged
            && !choice.token_copies.is_empty()
            && engine.stack_object_after_pass(choice.command_player) != Some(object))
    {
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
    let mut outcome = if staged {
        use crate::game::resolution_evaluation::token_order;
        if !choice.counted || paid.is_some() {
            return Err(invalid);
        }
        let evaluation = token_order::rebuild(
            engine,
            object,
            choice.decision_player,
            choice.populate_remaining,
            choice.token_input.is_some(),
            !choice.token_groups.is_empty(),
            choice.token_remaining_work,
        )
        .map_err(|_| invalid)?;
        let input = choice
            .token_input
            .map(|handle| bindings.get(&handle).copied().ok_or(invalid))
            .transpose()?;
        let mut groups = Vec::new();
        for &(group, target) in &choice.token_groups {
            if !players.contains(&PlayerId(group)) {
                return Err(invalid);
            }
            groups.push((
                group,
                target
                    .map(|handle| bound_battlefield(graph, bindings, handle))
                    .transpose()?,
            ));
        }
        // Reissue the selected request using a fresh cursor. No proposed
        // options or earlier answers are accepted before the planner runs.
        let subject = match role {
            ObjectRole::Spell(_) => InFlightSubject::ResolutionSpell(object),
            ObjectRole::StackAbility(_) => InFlightSubject::ResolutionAbility(object),
            ObjectRole::ZoneCard
            | ObjectRole::Permanent(_)
            | ObjectRole::Emblem { .. }
            | ObjectRole::InherentAbility(_) => return Err(invalid),
        };
        let mut cursor = InFlightAction::after_boundary(
            &engine.state,
            meta,
            subject,
            choice.decision_player,
            InFlightStage::ReplacementChoice {
                proposal: RuleReplacementProposal::TokenCreation {
                    player: choice.decision_player,
                    occurrence: 0,
                    input,
                    groups,
                },
                options: Vec::new(),
            },
        )
        .map_err(|_| invalid)?;
        cursor.evaluation = Some(evaluation);
        cursor.refresh_hash();
        engine.in_flight = Some(cursor);
        token_order::resume(engine, meta)
    } else {
        match (life::answered_again(engine, meta, object, paid), role) {
            (Some(outcome), _) => outcome,
            (None, ObjectRole::Spell(role)) => engine.resolve_spell(meta, object, &role),
            (None, ObjectRole::StackAbility(role)) => {
                engine.resolve_stack_ability(meta, object, &role)
            }
            (
                None,
                ObjectRole::ZoneCard
                | ObjectRole::Permanent(_)
                | ObjectRole::Emblem { .. }
                | ObjectRole::InherentAbility(_),
            ) => return Err(invalid),
        }
    };
    record_pending(engine, meta, outcome.clone());
    let mut chosen = choice.prior.iter().enumerate();
    let answers = choice.prior.len() + choice.declines.len();
    for index in 0..answers {
        let MagicOutcome::SuspendedReplacement(prompt) = outcome else {
            return Err(invalid);
        };
        if prompt.authority != graph.viewer || life::pending(engine).is_none() {
            return Err(invalid);
        }
        let option = if choice
            .declines
            .contains(&u32::try_from(index).map_err(|_| invalid)?)
        {
            if !prompt
                .options
                .iter()
                .all(|candidate| candidate.kind.optional_token_copy())
            {
                return Err(invalid);
            }
            0
        } else {
            let (position, &previous) = chosen.next().ok_or(invalid)?;
            let source = bound_battlefield(graph, bindings, previous)?;
            let selected = prompt
                .options
                .iter()
                .find(|option| option.source == Some(source))
                .ok_or(invalid)?;
            if !choice.token_copies.is_empty()
                && !choice.matches_copy_role(
                    choice.options.len() + position,
                    previous,
                    selected.kind,
                )
            {
                return Err(invalid);
            }
            selected.id
        };
        outcome = engine.submit(
            crate::MagicCommandMeta {
                actor: ActorId(u64::from(graph.viewer.0)),
                player: prompt.player,
                ..meta
            },
            MagicCommand::ChooseReplacement {
                decision_id: prompt.id,
                decision_revision: prompt.expected_revision,
                option,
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
        || matches!(
            proposal,
            RuleReplacementProposal::CountedEvent { .. }
                | RuleReplacementProposal::TokenCreation { .. }
        ) != choice.counted
        || matches!(proposal, RuleReplacementProposal::TokenCreation { .. })
            == choice.token_copies.is_empty()
        || pending.authority != graph.viewer
        || pending.options != *options
        || cursor.rule_replacement_selections.len() != answers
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
        if !choice.matches_copy_role(rebound.len(), handle, option.kind) {
            return Err(invalid);
        }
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
