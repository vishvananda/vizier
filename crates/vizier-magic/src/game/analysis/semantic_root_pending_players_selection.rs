//! Restore a choice by one of several players who each choose objects of
//! theirs for one instruction. The view does not hold another player's
//! finished choice of hand cards: the root takes it from the hypothesis
//! (rule 101.4a).
#![forbid(clippy::wildcard_enum_match_arm)]
use std::collections::{BTreeMap, BTreeSet};

use super::{multiplayer_group, pending_meta, record_pending_command, restore_prior_groups};
use crate::game::in_flight::{InFlightAction, InFlightSubject, ObjectGroupSelection};
use crate::game::resolution_evaluation::players_selection;
use crate::{
    AnalysisHandle, MagicCommand, MagicEngine, SemanticPendingObjectGroup, SemanticReferenceGraph,
    SemanticRootHypothesis, SimulationError,
};
use vizier_core::ObjectId;

/// The cards of a graveyard are public (rule 400.2), so another player can
/// rebuild an unordered choice among them.
pub(super) fn public_graveyard(
    engine: &MagicEngine,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    choice: &SemanticPendingObjectGroup,
) -> bool {
    !choice.ordered
        && !choice.candidates.is_empty()
        && choice.candidates.iter().all(|handle| {
            let query = engine.rules_query();
            bindings
                .get(handle)
                .and_then(|object| query.object(*object))
                .and_then(|row| query.active_game().regions.get(row.location.region))
                .is_some_and(|region| region.kind == crate::state::ZoneKind::Graveyard)
        })
}

pub(super) fn restore(
    engine: &mut MagicEngine,
    graph: &SemanticReferenceGraph,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    choice: &SemanticPendingObjectGroup,
    subject: InFlightSubject,
    hypothesis: &SemanticRootHypothesis,
) -> Result<bool, SimulationError> {
    let (InFlightSubject::ResolutionSpell(object) | InFlightSubject::ResolutionAbility(object)) =
        subject
    else {
        return Ok(false);
    };
    if choice.kind != crate::ObjectGroupChoiceKind::LibrarySelection
        || !players_selection::supports(engine, object)
    {
        return Ok(false);
    }
    let error = SimulationError::InvalidObservation;
    if !choice.completed_sacrifice_slots.is_empty()
        || !choice.prior_placements.is_empty()
        || !choice.inspected.is_empty()
        || choice.resource_payment.is_some()
        || choice.combat_declaration.is_some()
        || choice.mandatory_payment
        || choice.optional_sacrifice_or_damage
    {
        return Err(error);
    }
    if !hypothesis.concealed_discard_placements.is_empty() {
        return Err(SimulationError::InvalidHypothesis);
    }
    let mut permitted = restore_prior_groups(graph, bindings, &choice.prior)?
        .into_iter()
        .zip(&choice.prior);
    let mut evaluation =
        players_selection::initial(engine, object, choice.mode_position).map_err(|_| error)?;
    let public_order = players_selection::graveyard_order(engine, &evaluation);
    if engine.decision_authority(choice.decision_player) != Some(graph.viewer)
        && !public_order
        && !public_graveyard(engine, bindings, choice)
    {
        return Err(error);
    }
    // A public order has no concealed candidates. Require a positioned
    // library row for each one, even when a hypothesis supplies the deck.
    if public_order {
        let visible = graph
            .visible_library
            .iter()
            .map(|card| card.handle)
            .collect::<BTreeSet<_>>();
        if choice
            .candidates
            .iter()
            .chain(choice.prior.iter().flat_map(|p| &p.candidates))
            .any(|handle| !visible.contains(handle))
        {
            return Err(error);
        }
    }
    let mut answers = Vec::new();
    let mut used = BTreeSet::new();
    // An owner can have earlier answers in this very request. Replay all
    // visible rows before stopping at the decision player.
    let expected = loop {
        let (player, spec) = players_selection::next_choice(engine, object, &evaluation)
            .map_err(|_| error)?
            .ok_or(error)?;
        if player == choice.decision_player && permitted.len() == 0 {
            break spec;
        }
        let answer = if players_selection::concealed(
            engine,
            &evaluation,
            graph.viewer,
            player,
            spec.ordered,
        ) {
            let ordinal = u32::try_from(answers.len()).map_err(|_| SimulationError::WorkBudget)?;
            let objects = multiplayer_group::concealed_answer(
                engine, hypothesis, ordinal, player, &spec, &mut used,
            )?;
            ObjectGroupSelection {
                choice: spec.clone(),
                objects,
            }
        } else {
            let (answer, row) = permitted.next().ok_or(error)?;
            if row.decision_player != player || !answer.choice.same_selection_domain(&spec) {
                return Err(error);
            }
            // The recipient's presentation order must re-export exactly.
            answer
        };
        players_selection::record(&mut evaluation, player, &spec, &answer.objects)
            .map_err(|_| error)?;
        answers.push(answer);
    };
    if permitted.next().is_some() {
        return Err(error);
    }
    if hypothesis
        .concealed_group_answers
        .keys()
        .any(|key| !used.contains(key))
    {
        return Err(SimulationError::InvalidHypothesis);
    }
    let mut candidates = choice
        .candidates
        .iter()
        .map(|handle| bindings.get(handle).copied().ok_or(error))
        .collect::<Result<Vec<_>, _>>()?;
    candidates.sort_unstable();
    if candidates != expected.candidates
        || choice.source.and_then(|h| bindings.get(&h)).copied() != expected.source
        || choice.minimum != expected.minimum
        || choice.maximum != expected.maximum
        || choice.ordered != expected.ordered
    {
        return Err(error);
    }
    let meta = pending_meta(engine, choice.command_player);
    let mut cursor = InFlightAction::for_object_group_choice(
        &engine.state,
        meta,
        choice.decision_player,
        InFlightSubject::ResolutionAbility(object),
        expected,
    )
    .map_err(|_| error)?;
    cursor.evaluation = Some(evaluation);
    cursor.object_group_selections = answers;
    cursor.refresh_hash();
    engine.in_flight = Some(cursor);
    engine.validate_in_flight().map_err(|_| error)?;
    let outcome = crate::game::resolution_evaluation::pending_outcome(
        engine,
        engine.in_flight.as_ref().ok_or(error)?,
    );
    record_pending_command(engine, meta, MagicCommand::PassPriority, outcome);
    Ok(true)
}
