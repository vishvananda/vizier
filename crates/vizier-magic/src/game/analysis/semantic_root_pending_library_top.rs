//! Recover pinned library choices without replaying their committed prefix.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::{BTreeMap, BTreeSet};

use super::{pending_meta, record_pending_command, restore_prior_groups};
use crate::game::in_flight::{InFlightAction, InFlightSubject};
use crate::{
    AnalysisHandle, MagicCommand, MagicEngine, ObjectGroupChoiceSpec, SemanticPendingObjectGroup,
    SemanticReferenceGraph, SimulationError,
};
use vizier_core::ObjectId;

use crate::game::{
    knowledge, resolution_evaluation::ordered_observation, semantic_setup::SemanticSetup,
};
use crate::state::{ObjectReference, RulesSource, ZoneKind};

/// Restore the causal grant for the surviving observation. The initial
/// modal selection also needs this grant so that its answer can advance
/// to the order without replaying the look or earlier modes.
pub(in crate::game::analysis) fn stage_ordered_observation(
    setup: &mut SemanticSetup,
    graph: &SemanticReferenceGraph,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
) -> Result<(), SimulationError> {
    use SimulationError::InvalidObservation;
    let Some(choice) = graph.pending_object_group.as_ref().filter(|choice| {
        choice.kind == crate::ObjectGroupChoiceKind::LibrarySelection
            && (choice.ordered || choice.mode_position.is_some())
    }) else {
        return Ok(());
    };
    let engine = setup.engine();
    let Some(object) = engine.active_flow().stack.live_resolving() else {
        return Ok(());
    };
    let modal = choice
        .mode_position
        .and_then(|mode| ordered_observation::modal_hand_window(engine, object, mode));
    let bound = if let Some(selection) = &modal {
        selection.inspected_count
    } else if choice.ordered {
        let Some(bound) = ordered_observation::mode_bound(engine, object, choice.mode_position)
        else {
            return Ok(());
        };
        bound
    } else {
        return Ok(());
    };
    let count = choice.inspected.len();
    if !choice.prior.is_empty()
        || !choice.prior_placements.is_empty()
        || engine.decision_authority(choice.decision_player) != Some(graph.viewer)
        || choice.source.and_then(|source| bindings.get(&source)) != Some(&object)
        || count != choice.candidates.len()
    {
        return Err(InvalidObservation);
    }
    let query = engine.rules_query();
    let library = engine.location(ZoneKind::Library, Some(choice.decision_player));
    if choice.ordered {
        if !(2..=usize::from(bound)).contains(&count)
            || usize::try_from(choice.minimum) != Ok(count)
            || choice.maximum != choice.minimum
        {
            return Err(InvalidObservation);
        }
    } else if let Some(selection) = &modal
        && (count == 0
            || count != query.objects_in(library).len().min(usize::from(bound))
            || choice.minimum != u32::from(selection.require_count)
            || choice.maximum != 1)
    {
        return Err(InvalidObservation);
    }
    let facts = &knowledge::ObjectKnowledgeSpec::SELECTED_POSITION;
    let mut rows = choice
        .inspected
        .iter()
        .map(|row| {
            let card = *bindings.get(&row.handle).ok_or(InvalidObservation)?;
            let depth = usize::try_from(row.depth.ok_or(InvalidObservation)?)
                .map_err(|_| InvalidObservation)?;
            if row.owner != choice.decision_player
                || query.objects_in(library).iter().rev().nth(depth) != Some(&card)
                || !query
                    .object_knowledge(graph.viewer, card)
                    .contains(facts.facts)
            {
                return Err(InvalidObservation);
            }
            Ok((depth, card))
        })
        .collect::<Result<Vec<_>, _>>()?;
    rows.sort_unstable();
    if rows.windows(2).any(|pair| pair[0].0 == pair[1].0)
        || (modal.is_some() && rows.iter().map(|row| row.0).ne(0..count))
    {
        return Err(InvalidObservation);
    }
    let cards = rows.into_iter().map(|(_, card)| card).collect::<Vec<_>>();
    let events = knowledge::objects_mutations_with(
        query,
        &RulesSource::Object(ObjectReference::Live(object)),
        &[choice.decision_player],
        &cards,
        facts,
    )
    .map_err(|_| InvalidObservation)?;
    setup.stage(events).map_err(|_| InvalidObservation)
}

fn library_choice_scope(
    engine: &MagicEngine,
    choice: &SemanticPendingObjectGroup,
    subject: InFlightSubject,
) -> Option<bool> {
    let ordered_scope = choice.ordered
        && choice.kind == crate::ObjectGroupChoiceKind::LibrarySelection
        && ordered_observation::mode_bound(engine, subject.object(), choice.mode_position)
            .is_some();
    // Direct multi-player groups have a different prior-answer permission owner.
    if !ordered_scope
        && crate::game::resolution_evaluation::rebuild_library_choice_at_mode(
            engine,
            subject.object(),
            choice.decision_player,
            &[],
            choice.mode_position,
        )
        .is_err()
    {
        return None;
    }
    Some(ordered_scope)
}

/// Only a region card move states the region that its selection reads.
fn selection_region(
    request: Option<&crate::state::EvaluationRequest>,
) -> Option<crate::state::ObjectLocation> {
    match request {
        Some(crate::state::EvaluationRequest::RegionCardMove(request)) => Some(request.source),
        None
        | Some(
            crate::state::EvaluationRequest::AttackingCopies(_)
            | crate::state::EvaluationRequest::OutsideCard(_)
            | crate::state::EvaluationRequest::Clash(_)
            | crate::state::EvaluationRequest::Vote(_)
            | crate::state::EvaluationRequest::ManaPayment(_)
            | crate::state::EvaluationRequest::CounterPayment(_)
            | crate::state::EvaluationRequest::EntryDevour(_)
            | crate::state::EvaluationRequest::EntryInteger(_)
            | crate::state::EvaluationRequest::BasicLandSearch(_)
            | crate::state::EvaluationRequest::PerformBlight(_)
            | crate::state::EvaluationRequest::CloakSubset(_)
            | crate::state::EvaluationRequest::Populate(_)
            | crate::state::EvaluationRequest::Proliferate(_)
            | crate::state::EvaluationRequest::Venture(_)
            | crate::state::EvaluationRequest::ResourcePayment(_)
            | crate::state::EvaluationRequest::ValueChoice(_)
            | crate::state::EvaluationRequest::AdjustExistingCounters(_)
            | crate::state::EvaluationRequest::Draw(_)
            | crate::state::EvaluationRequest::DrawCast(_)
            | crate::state::EvaluationRequest::Discard(_)
            | crate::state::EvaluationRequest::Discover(_)
            | crate::state::EvaluationRequest::ConniveDiscard(_)
            | crate::state::EvaluationRequest::ConniveCounter(_)
            | crate::state::EvaluationRequest::ObjectSelection(_)
            | crate::state::EvaluationRequest::Bidding(_)
            | crate::state::EvaluationRequest::BoundedPlayerDraws(_)
            | crate::state::EvaluationRequest::PublicLibraryPiles(_)
            | crate::state::EvaluationRequest::CounterDistribution(_)
            | crate::state::EvaluationRequest::StackCopy(_)
            | crate::state::EvaluationRequest::Retarget(_)
            | crate::state::EvaluationRequest::CounterChoice(_)
            | crate::state::EvaluationRequest::SimultaneousSacrifice(_)
            | crate::state::EvaluationRequest::PlayersObjectSelection(_)
            | crate::state::EvaluationRequest::PhaseOutSubset(_)
            | crate::state::EvaluationRequest::SourceChoice(_)
            | crate::state::EvaluationRequest::Damage(_)
            | crate::state::EvaluationRequest::CoordinatedLandSelection(_)
            | crate::state::EvaluationRequest::LibraryTopChoice(_)
            | crate::state::EvaluationRequest::MiracleReveal { .. }
            | crate::state::EvaluationRequest::Scry(_)
            | crate::state::EvaluationRequest::CalledCoinSeries(_)
            | crate::state::EvaluationRequest::LibraryMillWalk(_)
            | crate::state::EvaluationRequest::ObjectCoinFlips(_)
            | crate::state::EvaluationRequest::RandomHandLife(_),
        ) => None,
    }
}

pub(super) fn restore(
    engine: &mut MagicEngine,
    graph: &SemanticReferenceGraph,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    choice: &SemanticPendingObjectGroup,
    subject: InFlightSubject,
) -> Result<bool, SimulationError> {
    use SimulationError as Error;
    // A later library instruction must not claim the revealed-hand prefix.
    // Its unordered discard is restored by the direct choice owner below.
    if choice.kind == crate::ObjectGroupChoiceKind::CleanupDiscard
        && !choice.ordered
        && crate::game::chosen_hand_discard::is_spell(engine, subject.object())
    {
        return Ok(false);
    }
    let Some(ordered_scope) = library_choice_scope(engine, choice, subject) else {
        return Ok(false);
    };
    let prior = restore_prior_groups(graph, bindings, &choice.prior)?;
    if choice
        .prior
        .iter()
        .any(|prior| prior.decision_player != choice.decision_player)
    {
        return Err(Error::InvalidObservation);
    }
    let evaluation = if ordered_scope {
        if !prior.is_empty() {
            return Err(Error::InvalidObservation);
        }
        ordered_observation::rebuild(
            engine,
            subject.object(),
            choice.decision_player,
            choice.mode_position,
        )
    } else {
        crate::game::resolution_evaluation::rebuild_library_choice_at_mode(
            engine,
            subject.object(),
            choice.decision_player,
            &prior,
            choice.mode_position,
        )
    }
    .map_err(|_| Error::InvalidObservation)?;
    if evaluation.mode_ordinal != choice.mode_position {
        return Err(Error::InvalidObservation);
    }
    let hand_choice = matches!(
        evaluation.requests.front(),
        Some(crate::state::EvaluationRequest::LibraryTopChoice(_))
    );
    let region_card_move = matches!(
        evaluation.requests.front(),
        Some(crate::state::EvaluationRequest::RegionCardMove(_))
    );
    let selection_source = selection_region(evaluation.requests.front());
    let inspected_owner = if let Some(crate::state::EvaluationRequest::ObjectSelection(request)) =
        evaluation.requests.front()
    {
        request.library_owner
    } else if matches!(
        evaluation.requests.front(),
        Some(
            crate::state::EvaluationRequest::Discover(_)
                | crate::state::EvaluationRequest::BasicLandSearch(_)
        )
    ) {
        Some(choice.decision_player)
    } else {
        None
    };
    // The offered cards of a planar deck are revealed to every player, so
    // none of them is an inspected card (rule 701.20a).
    let deck_choice = inspected_owner.is_some_and(|owner| {
        engine
            .rules_query()
            .optional_location(crate::state::ZoneKind::Command, Some(owner))
            .is_some_and(|deck| {
                choice.candidates.iter().all(|handle| {
                    bindings
                        .get(handle)
                        .is_some_and(|object| engine.objects_in(deck).contains(object))
                })
            })
    });
    let inspected_owner = inspected_owner.filter(|_| !deck_choice);
    let inspected_search = inspected_owner.is_some();
    // The same choice protocol is also used by this exact public battlefield
    // program. Never treat its candidates as inspected or concealed cards.
    let selected_battlefield = matches!(
        evaluation.requests.front(),
        Some(crate::state::EvaluationRequest::ObjectSelection(request))
            if request.library_owner.is_none()
    ) && engine.pack.catalog().program(evaluation.program)
        == Some(&vizier_content_magic::selected_owned_nonland_exile_return_program());
    if let Some(owner) = inspected_owner {
        let inspected = choice
            .inspected
            .iter()
            .map(|card| card.handle)
            .collect::<BTreeSet<_>>();
        let offered = choice.candidates.iter().copied().collect::<BTreeSet<_>>();
        // A search of several zones also offers cards of the graveyard and
        // hand, which the searcher sees without an inspection.
        let unseen_offer = offered.difference(&inspected).any(|handle| {
            let graveyard = engine.location(crate::state::ZoneKind::Graveyard, Some(owner));
            let hand = engine.location(crate::state::ZoneKind::Hand, Some(owner));
            bindings.get(handle).is_none_or(|object| {
                // A hand of another player is offered only as far as the
                // searcher's view shows it.
                !engine.objects_in(graveyard).contains(object)
                    && (!engine.objects_in(hand).contains(object)
                        || (owner != choice.decision_player
                            && !graph
                                .visible_other_hands
                                .iter()
                                .any(|card| card.handle == *handle && card.owner == owner)))
            })
        });
        if unseen_offer
            // An inspected card that is not offered was chosen by an earlier
            // answer. The record of the pause, from the graph or from the
            // hypothesis, holds that answer.
            || inspected.difference(&offered).any(|handle| {
                bindings.get(handle).is_none_or(|object| {
                    !engine.resolution_progress.iter().any(|record| {
                        record.selections.iter().flatten().any(|chosen| {
                            *chosen == crate::state::ObjectReference::Live(*object)
                        })
                    })
                })
            })
            || inspected.len() != choice.inspected.len()
            || choice.inspected.iter().any(|card| {
                card.owner != owner
                    || bindings.get(&card.handle).is_none_or(|object| {
                        engine.card_definition(*object) != Some(card.definition)
                            || engine.owner(*object) != Some(card.owner)
                    })
            })
        {
            return Err(Error::InvalidObservation);
        }
    }
    let empty_private_hand_move = selection_source
        == Some(engine.location(crate::state::ZoneKind::Hand, Some(choice.decision_player)))
        && choice.minimum == 0
        && choice.maximum == 0;
    if (!inspected_search && !choice.inspected.is_empty())
        || (choice.candidates.is_empty() && !empty_private_hand_move)
        || choice.candidates.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES
        || choice.candidates.iter().collect::<BTreeSet<_>>().len() != choice.candidates.len()
        || ((hand_choice || inspected_search || deck_choice || region_card_move)
            && choice.candidates.windows(2).any(|pair| pair[0] >= pair[1]))
        || choice
            .source
            .and_then(|handle| bindings.get(&handle))
            .copied()
            != Some(subject.object())
    {
        return Err(Error::InvalidObservation);
    }
    let mut candidates = choice
        .candidates
        .iter()
        .map(|handle| {
            let hand = graph
                .recipient_hand
                .iter()
                .any(|card| card.handle == *handle)
                || graph
                    .visible_other_hands
                    .iter()
                    .any(|card| card.handle == *handle);
            if region_card_move
                && bindings.get(handle).is_none_or(|object| {
                    !engine
                        .objects_in(selection_source.expect("region request has a source"))
                        .contains(object)
                })
            {
                return Err(Error::InvalidObservation);
            }
            let library = graph
                .visible_library
                .iter()
                .any(|card| card.handle == *handle);
            let battlefield =
                selected_battlefield && graph.battlefield.iter().any(|row| row.handle == *handle);
            if (selected_battlefield && !battlefield)
                || (hand_choice && !hand)
                || (!hand_choice
                    && !inspected_search
                    && !deck_choice
                    && !region_card_move
                    && !library
                    && !battlefield)
            {
                return Err(Error::InvalidObservation);
            }
            bindings
                .get(handle)
                .copied()
                .ok_or(Error::InvalidObservation)
        })
        .collect::<Result<Vec<_>, _>>()?;
    if hand_choice || inspected_search || deck_choice || region_card_move {
        candidates.sort_unstable();
    }
    // The selection lists library cards that its chooser cannot place in
    // the order of its own rule.
    if let Some(crate::state::EvaluationRequest::ObjectSelection(request)) =
        evaluation.requests.front()
        && let Some(owner) = request.library_owner
    {
        crate::game::resolution_evaluation::object_selection::hide_library_order(
            engine,
            choice.decision_player,
            owner,
            &mut candidates,
        );
    }
    let meta = pending_meta(engine, choice.command_player);
    let mut cursor = InFlightAction::for_object_group_choice(
        &engine.state,
        meta,
        choice.decision_player,
        InFlightSubject::ResolutionAbility(subject.object()),
        ObjectGroupChoiceSpec {
            source: Some(subject.object()),
            kind: choice.kind,
            minimum: choice.minimum,
            maximum: choice.maximum,
            ordered: choice.ordered,
            candidates,
        },
    )
    .map_err(|_| Error::InvalidObservation)?;
    cursor.evaluation = Some(evaluation);
    cursor.object_group_selections = prior;
    cursor.refresh_hash();
    engine.in_flight = Some(cursor);
    engine
        .validate_in_flight()
        .map_err(|_| Error::InvalidObservation)?;
    let outcome = crate::game::resolution_evaluation::pending_outcome(
        engine,
        engine.in_flight.as_ref().ok_or(Error::InvalidObservation)?,
    );
    record_pending_command(engine, meta, MagicCommand::PassPriority, outcome);
    Ok(true)
}

/// A public reveal has no private candidates or prior answers.
pub(super) fn restore_public_reveal(
    engine: &mut MagicEngine,
    graph: &SemanticReferenceGraph,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    choice: &SemanticPendingObjectGroup,
    subject: InFlightSubject,
) -> Result<bool, SimulationError> {
    let Ok(evaluation) = crate::game::resolution_evaluation::rebuild_library_choice_prefix(
        engine,
        subject.object(),
        choice.decision_player,
        &[],
    ) else {
        return Ok(false);
    };
    if !crate::game::resolution_evaluation::public_library_reveal(engine, &evaluation)
        || (choice.kind == crate::ObjectGroupChoiceKind::CleanupDiscard
            && (choice.mode_position.is_some()
                || !choice.prior_placements.is_empty()
                || !choice.completed_sacrifice_slots.is_empty()))
        || !choice.prior.is_empty()
        || !choice.inspected.is_empty()
    {
        return Ok(false);
    }
    restore(engine, graph, bindings, choice, subject)
}
