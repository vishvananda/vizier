//! Rebuild direct choices without replaying their committed public prefix.
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::game::in_flight::InFlightSubject;

use super::{
    AnalysisHandle, BTreeMap, InFlightAction, MagicEngine, MagicOutcome, ObjectId, PlayerId,
    SemanticObjectChoiceOrigin, SemanticPendingObjectChoice, SemanticPendingSubject,
    SemanticReferenceGraph, SimulationError, evaluated_discard, pending_meta, random_blocks,
    random_hand_life, record_pending, restore_subject, source_choice,
};

#[path = "semantic_root_pending_attached_restrictions.rs"]
mod attached_restrictions;

#[path = "semantic_root_destruction_choice.rs"]
mod destruction_choice;
#[path = "semantic_root_pending_entry_copy.rs"]
mod entry_copy;

pub(super) fn restore(
    engine: &mut MagicEngine,
    graph: &SemanticReferenceGraph,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    players: &[PlayerId],
    choice: &SemanticPendingObjectChoice,
) -> Result<(), SimulationError> {
    use SimulationError as Error;
    match choice.subject {
        SemanticPendingSubject::SpecialAction(_) => {
            return random_blocks::restore(engine, graph, bindings, players, choice);
        }
        SemanticPendingSubject::ActivatedAbility { .. } => {
            return attached_restrictions::restore(engine, graph, bindings, players, choice);
        }
        SemanticPendingSubject::Cast(_)
        | SemanticPendingSubject::CastBack(_)
        | SemanticPendingSubject::CastFace { .. }
        | SemanticPendingSubject::ResolutionSpell(_)
        | SemanticPendingSubject::ResolutionAbility(_)
        | SemanticPendingSubject::RetainedResolutionAbility(_)
        | SemanticPendingSubject::ReturnEntry(_)
        | SemanticPendingSubject::TurnBoundary
        | SemanticPendingSubject::CombatDeclaration => {}
    }
    match choice.origin {
        SemanticObjectChoiceOrigin::EvaluatedEntryCopy => {
            return entry_copy::restore(engine, graph, bindings, players, choice);
        }
        SemanticObjectChoiceOrigin::EvaluatedCloakSubset { mode_position } => {
            return super::cloak_subset::restore(
                engine,
                graph,
                bindings,
                players,
                choice,
                mode_position,
            );
        }
        SemanticObjectChoiceOrigin::EvaluatedPopulate { remaining } => {
            return super::populate::restore(engine, graph, bindings, players, choice, remaining);
        }
        SemanticObjectChoiceOrigin::EvaluatedBlight => {
            return super::blight::restore(engine, graph, bindings, players, choice);
        }
        SemanticObjectChoiceOrigin::EvaluatedDrawCast => {
            return restore_draw_cast(engine, graph, bindings, choice);
        }
        SemanticObjectChoiceOrigin::Direct => {}
        SemanticObjectChoiceOrigin::EvaluatedSource => {
            return source_choice::restore(engine, graph, bindings, players, choice);
        }
        SemanticObjectChoiceOrigin::EvaluatedDiscard
        | SemanticObjectChoiceOrigin::EvaluatedConnive { .. } => {
            return evaluated_discard::restore(engine, graph, bindings, players, choice);
        }
        SemanticObjectChoiceOrigin::EvaluatedRandomHandLife => {
            return random_hand_life::restore(engine, graph, bindings, players, choice);
        }
    }
    if !players.contains(&choice.command_player) || !players.contains(&choice.decision_player) {
        return Err(Error::InvalidObservation);
    }
    let subject = restore_subject(engine, graph, bindings, choice.subject)?;
    let rebuilt_discover =
        crate::game::resolution_evaluation::rebuild_discover_direct(engine, subject.object())
            .ok()
            .or_else(|| {
                crate::game::resolution_evaluation::cipher::rebuild(engine, subject.object()).ok()
            });
    if let Some(evaluation) = &rebuilt_discover {
        let mut provisional = InFlightAction::for_resolution_object_choice(
            &engine.state,
            pending_meta(engine, choice.command_player),
            subject.object(),
            choice.decision_player,
            Vec::new(),
        )
        .map_err(|_| Error::InvalidObservation)?;
        provisional.evaluation = Some(evaluation.clone());
        engine.in_flight = Some(provisional);
    }
    let public_cascade =
        super::super::super::super::semantic_announcement_visibility::public_object_selection(
            engine,
            subject.object(),
        );
    let controlled =
        crate::game::controlled_play::current_choice(engine.rules_query(), subject.object());
    let authority = controlled
        .as_ref()
        .map(|(_, controller, _)| *controller)
        .or_else(|| {
            // A resolution decision can suspend before the resolving marker
            // commits. The already bound spell is still the source of control.
            let InFlightSubject::ResolutionSpell(spell) = subject else {
                return None;
            };
            crate::game::controlled_play::resolving_spell_authority(
                engine.rules_query(),
                choice.decision_player,
                spell,
            )
        })
        .or_else(|| engine.decision_authority(choice.decision_player));
    if !public_cascade && authority != Some(graph.viewer) {
        return Err(Error::InvalidObservation);
    }
    let object = subject.object();
    let expected_cascade = crate::game::cascade::current_candidates(engine, object);
    if expected_cascade.is_some() && !public_cascade {
        return Err(Error::InvalidObservation);
    }

    let (candidates, chosen) = bind_choice_objects(engine, subject.object(), choice, bindings)?;
    if crate::game::soulbond::public_choice(engine, object) {
        let (holder, mut eligible, true) =
            crate::game::resolution_object_choice::current_object_choice(engine, object)
                .ok_or(Error::InvalidObservation)?
        else {
            return Err(Error::InvalidObservation);
        };
        eligible.sort_unstable();
        if choice.decision_player != holder
            || eligible.is_empty()
            || eligible != candidates
            || !chosen.is_empty()
            || !choice.inspected.is_empty()
            || !choice.ordered_inspection.is_empty()
            || !choice.retained_candidates.is_empty()
            || choice.explicit_look
        {
            return Err(Error::InvalidObservation);
        }
    }
    if let Some((player, _, expected)) = controlled {
        let expected = expected
            .into_iter()
            .collect::<std::collections::BTreeSet<_>>();
        let offered = candidates
            .iter()
            .copied()
            .collect::<std::collections::BTreeSet<_>>();
        if player != choice.decision_player
            || expected != offered
            || offered.len() != candidates.len()
            || !chosen.is_empty()
            || !choice.inspected.is_empty()
            || !choice.ordered_inspection.is_empty()
        {
            return Err(Error::InvalidObservation);
        }
    }
    if let Some((player, expected)) =
        crate::game::combat_target_payment::order::current_choice(engine, object, &chosen)
    {
        let mut supplied = candidates.clone();
        supplied.sort_unstable();
        if player != choice.decision_player
            || supplied != expected
            || !choice.inspected.is_empty()
            || !choice.ordered_inspection.is_empty()
        {
            return Err(Error::InvalidObservation);
        }
    }
    if let Some((player, mut expected)) =
        crate::game::destruction_life_payment::choice::current(engine, object, &chosen)
    {
        let mut supplied = candidates.clone();
        supplied.sort_unstable();
        expected.sort_unstable();
        if player != choice.decision_player
            || supplied != expected
            || !choice.inspected.is_empty()
            || !choice.ordered_inspection.is_empty()
        {
            return Err(Error::InvalidObservation);
        }
    }
    if crate::game::aura_reattachment::current_choice(engine, object).is_some_and(
        |(player, expected)| {
            player != choice.decision_player
                || expected != candidates
                || !chosen.is_empty()
                || !choice.inspected.is_empty()
                || !choice.ordered_inspection.is_empty()
        },
    ) {
        return Err(Error::InvalidObservation);
    }
    if crate::game::optional_resolution::exile::ability(engine, object).is_some()
        && (choice.explicit_look
            || !choice.retained_candidates.is_empty()
            || !chosen.is_empty()
            || !choice.inspected.is_empty()
            || !choice.ordered_inspection.is_empty()
            || crate::game::optional_resolution::exile::choice(engine, object).is_none_or(
                |(player, expected)| {
                    player != choice.decision_player
                        || expected != candidates
                        || expected != [object]
                },
            ))
    {
        return Err(Error::InvalidObservation);
    }
    if crate::game::optional_resolution::public_combat_damage_choice(engine, object)
        .or_else(|| crate::game::optional_resolution::public_token_choice(engine, object))
        .or_else(|| crate::game::optional_resolution::public_spell_copy_choice(engine, object))
        .is_some_and(|(player, expected)| {
            player != choice.decision_player
                || expected != candidates
                || !chosen.is_empty()
                || !choice.inspected.is_empty()
                || !choice.ordered_inspection.is_empty()
        })
    {
        return Err(Error::InvalidObservation);
    }
    if !choice.ordered_inspection.is_empty()
        && (candidates.contains(&object) || chosen.contains(&object))
        && crate::game::library_top_reorder::current_candidates(
            engine.rules_query(),
            object,
            &chosen,
        )
        .as_deref()
            != Some(candidates.as_slice())
    {
        return Err(Error::InvalidObservation);
    }
    if expected_cascade.is_some_and(|expected| {
        expected != candidates
            || !chosen.is_empty()
            || !choice.inspected.is_empty()
            || !choice.ordered_inspection.is_empty()
    }) {
        return Err(Error::InvalidObservation);
    }
    let rebuilt_destruction =
        crate::game::resolution_evaluation::destruction::rebuild(engine, object, &chosen).ok();
    let meta = pending_meta(engine, choice.command_player);
    let mut cursor = match choice.subject {
        SemanticPendingSubject::ResolutionSpell(_) => {
            InFlightAction::for_spell_resolution_object_choice(
                &engine.state,
                meta,
                object,
                choice.decision_player,
                candidates.clone(),
            )
        }
        SemanticPendingSubject::ResolutionAbility(_) => {
            InFlightAction::for_resolution_object_choice(
                &engine.state,
                meta,
                object,
                choice.decision_player,
                candidates.clone(),
            )
        }
        SemanticPendingSubject::Cast(_)
        | SemanticPendingSubject::CastBack(_)
        | SemanticPendingSubject::CastFace { .. }
        | SemanticPendingSubject::RetainedResolutionAbility(_)
        | SemanticPendingSubject::SpecialAction(_)
        | SemanticPendingSubject::ActivatedAbility { .. }
        | SemanticPendingSubject::ReturnEntry(_)
        | SemanticPendingSubject::TurnBoundary
        | SemanticPendingSubject::CombatDeclaration => return Err(Error::InvalidObservation),
    }
    .map_err(|_| Error::InvalidObservation)?;
    if !chosen.is_empty() && rebuilt_destruction.is_none() {
        match choice.subject {
            SemanticPendingSubject::ResolutionSpell(_) => cursor
                .continue_spell_resolution_object_choice(
                    object,
                    choice.decision_player,
                    candidates,
                    chosen,
                ),
            SemanticPendingSubject::ResolutionAbility(_) => cursor.continue_ability_object_choice(
                object,
                choice.decision_player,
                candidates,
                chosen,
            ),
            SemanticPendingSubject::Cast(_)
            | SemanticPendingSubject::CastBack(_)
            | SemanticPendingSubject::CastFace { .. }
            | SemanticPendingSubject::RetainedResolutionAbility(_)
            | SemanticPendingSubject::SpecialAction(_)
            | SemanticPendingSubject::ActivatedAbility { .. }
            | SemanticPendingSubject::ReturnEntry(_)
            | SemanticPendingSubject::TurnBoundary
            | SemanticPendingSubject::CombatDeclaration => {
                unreachable!("checked resolving subject")
            }
        }
        .map_err(|_| Error::InvalidObservation)?;
    }
    if let Some(evaluation) = rebuilt_destruction {
        destruction_choice::attach(engine, &mut cursor, object, choice, bindings, evaluation)?;
    }
    if let Some(evaluation) = rebuilt_discover {
        cursor.evaluation = Some(evaluation);
        cursor.refresh_hash();
    }
    engine.in_flight = Some(cursor);
    engine
        .validate_in_flight()
        .map_err(|_| Error::InvalidObservation)?;
    if !choice.ordered_inspection.is_empty() {
        let (_, _, actual) =
            crate::game::library_top_reorder::current_inspected_order(engine.rules_query(), object)
                .or_else(|| crate::game::library_top_exile::current_inspected_order(engine, object))
                .or_else(|| crate::game::plot_library::current_inspected_order(engine, object))
                .ok_or(Error::InvalidObservation)?;
        let expected = choice
            .ordered_inspection
            .iter()
            .map(|handle| {
                bindings
                    .get(handle)
                    .copied()
                    .ok_or(Error::InvalidObservation)
            })
            .collect::<Result<Vec<_>, _>>()?;
        if expected != actual {
            return Err(Error::InvalidObservation);
        }
    }
    let pending = engine
        .pending_object_choice_decision()
        .ok_or(Error::InvalidObservation)?;
    record_pending(engine, meta, MagicOutcome::SuspendedObjectChoice(pending));
    Ok(())
}

/// Bind unordered candidate membership independently of recipient label order.
/// Other direct procedures keep their positional candidates and chosen answers.
fn bind_choice_objects(
    engine: &MagicEngine,
    object: ObjectId,
    choice: &SemanticPendingObjectChoice,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
) -> Result<(Vec<ObjectId>, Vec<ObjectId>), SimulationError> {
    let bind = |handles: &[AnalysisHandle]| {
        handles
            .iter()
            .map(|handle| {
                bindings
                    .get(handle)
                    .copied()
                    .ok_or(SimulationError::InvalidObservation)
            })
            .collect::<Result<Vec<_>, _>>()
    };
    let mut candidates = bind(&choice.candidates)?;
    let chosen = bind(&choice.chosen)?;
    let hand_order = crate::game::target_hand_search::current_hand_choice(engine, object, &chosen);
    if hand_order.is_some()
        || crate::game::resolution_object_choice::current_object_choice(engine, object).is_some()
        || crate::game::aura_reattachment::current_choice(engine, object).is_some()
        || crate::game::copy_entry::current_candidates(engine, object, &chosen).is_some()
        || crate::game::linked_exile_mana::current_choice(engine.rules_query(), object).is_some()
        || crate::game::resolution_opponent_control::upkeep::creature_choice(engine, object)
            .is_some()
        || crate::game::object_choice::pays_from_a_set(
            engine,
            object,
            &chosen,
            choice.decision_player,
        )
    {
        candidates.sort_unstable();
    }
    if hand_order.is_some_and(|(player, expected)| {
        player != choice.decision_player
            || expected != candidates
            || !choice.inspected.is_empty()
            || !choice.ordered_inspection.is_empty()
    }) {
        return Err(SimulationError::InvalidObservation);
    }
    Ok((candidates, chosen))
}

fn restore_draw_cast(
    engine: &mut MagicEngine,
    graph: &SemanticReferenceGraph,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    choice: &SemanticPendingObjectChoice,
) -> Result<(), SimulationError> {
    use crate::game::resolution_evaluation::{draw_cast, exile_play};

    use SimulationError as Error;

    let source = graph
        .draw_cast_source
        .as_ref()
        .ok_or(Error::InvalidObservation)?;
    let request = draw_cast::instruction(engine).ok_or(Error::InvalidObservation)?;
    if source.selected.is_some()
        || (engine.decision_authority(choice.decision_player) != Some(graph.viewer)
            && exile_play::private_offer(engine, request))
        || source.command_player != choice.command_player
        || source.player != choice.decision_player
        || !choice.chosen.is_empty()
        || choice
            .inspected
            .iter()
            .any(|card| request.offer.is_none() || !source.drawn.contains(&card.handle))
        || !choice.ordered_inspection.is_empty()
    {
        return Err(Error::InvalidObservation);
    }
    let evaluation = engine
        .in_flight
        .as_ref()
        .and_then(|cursor| cursor.evaluation.clone())
        .ok_or(Error::InvalidObservation)?;
    let object = *bindings
        .get(&source.source)
        .ok_or(Error::InvalidObservation)?;
    let subject = restore_subject(engine, graph, bindings, choice.subject)?;
    if subject.object_opt() != Some(object)
        || !matches!(
            choice.subject,
            SemanticPendingSubject::ResolutionSpell(_)
                | SemanticPendingSubject::ResolutionAbility(_)
        )
    {
        return Err(Error::InvalidObservation);
    }
    let candidates =
        crate::game::resolution_evaluation::draw_cast::current_candidates(engine, object)
            .ok_or(Error::InvalidObservation)?;
    let received = choice
        .candidates
        .iter()
        .map(|handle| {
            bindings
                .get(handle)
                .copied()
                .ok_or(Error::InvalidObservation)
        })
        .collect::<Result<std::collections::BTreeSet<_>, _>>()?;
    if received != candidates.iter().copied().collect() {
        return Err(Error::InvalidObservation);
    }
    let meta = pending_meta(engine, choice.command_player);
    let mut cursor = InFlightAction::for_resolution_object_choice(
        &engine.state,
        meta,
        object,
        choice.decision_player,
        candidates,
    )
    .map_err(|_| Error::InvalidObservation)?;
    cursor.evaluation = Some(evaluation);
    cursor.refresh_hash();
    engine.in_flight = Some(cursor);
    engine
        .validate_in_flight()
        .map_err(|_| Error::InvalidObservation)?;
    let outcome = crate::game::resolution_evaluation::pending_outcome(
        engine,
        engine.in_flight.as_ref().ok_or(Error::InvalidObservation)?,
    );
    record_pending(engine, meta, outcome);
    Ok(())
}
