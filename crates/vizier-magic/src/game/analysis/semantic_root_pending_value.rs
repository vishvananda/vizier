//! Rederive a scalar stack decision from the recipient's current root.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::{pending_meta, record_pending_command};
use crate::game::in_flight::InFlightAction;
use crate::game::{resolution_each_player_ante, resolution_evaluation::called_coins};
use crate::state::ObjectRole;
use crate::{
    AnalysisHandle, MagicCommand, MagicEngine, SemanticPendingValueChoice, SemanticReferenceGraph,
    SemanticValueChoiceSubject, SimulationError,
};
use std::collections::BTreeMap;
use vizier_core::{ObjectId, PlayerId};

pub(super) fn restore(
    engine: &mut MagicEngine,
    graph: &SemanticReferenceGraph,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    players: &[PlayerId],
    choice: &SemanticPendingValueChoice,
    coin_receipt: Option<&crate::AdmittedCalledCoinReceipt>,
) -> Result<(), SimulationError> {
    use SimulationError as Error;
    let (handle, spell_subject) = match choice.subject {
        SemanticValueChoiceSubject::Spell(handle) => (handle, true),
        SemanticValueChoiceSubject::Ability(handle) => (handle, false),
    };
    let observer = engine.decision_authority(choice.decision_player) != Some(graph.viewer);
    if !players.contains(&choice.command_player)
        || !players.contains(&choice.decision_player)
        || observer
            && !crate::game::resolution_evaluation::creature_types::pinned(graph, &engine.pack)
        || choice.candidates.is_empty()
        || choice.candidates.len() > usize::from(u16::MAX)
        || choice.prior.len() > 32
        || (!choice.committed_prefix && !choice.historical_queries.is_empty())
    {
        return Err(Error::InvalidObservation);
    }
    let entry = graph
        .stack
        .iter()
        .find(|entry| entry.object == handle && entry.spell.is_some() == spell_subject)
        .ok_or(Error::InvalidObservation)?;
    let object = *bindings.get(&handle).ok_or(Error::InvalidObservation)?;
    let role = engine
        .state
        .objects()
        .get(object)
        .map(|row| &row.role)
        .ok_or(Error::InvalidObservation)?;
    let meta = pending_meta(engine, choice.command_player);
    if !matches!(
        (choice.subject, role),
        (SemanticValueChoiceSubject::Spell(_), ObjectRole::Spell(_))
            | (
                SemanticValueChoiceSubject::Ability(_),
                ObjectRole::StackAbility(_)
            )
    ) {
        return Err(Error::InvalidObservation);
    }
    if let Some(wins) = choice.called_coin_wins {
        if spell_subject
            || choice.candidates != called_coins::CALLS
            || !choice.prior.is_empty()
            || choice.committed_prefix
            || !choice.historical_queries.is_empty()
            || choice.player_iteration.is_some()
            || choice.time_travel.is_some()
            || choice.counter_adjustments.is_some()
            || choice.counter_choice.is_some()
            || !coin_receipt.is_some_and(|receipt| {
                receipt.binds(
                    handle,
                    entry.references.source,
                    choice.decision_player,
                    wins,
                )
            })
        {
            return Err(Error::InvalidObservation);
        }
        let evaluation = called_coins::rebuild(engine, object, choice.decision_player, wins)
            .map_err(|_| Error::InvalidObservation)?;
        return install(engine, object, meta, choice, Some(evaluation));
    }
    if coin_receipt.is_some() {
        return Err(Error::InvalidObservation);
    }
    if spell_subject && resolution_each_player_ante::is_resolving(engine, object) {
        let progress =
            resolution_each_player_ante::progress(engine, object, choice.decision_player)
                .ok_or(Error::InvalidObservation)?;
        if !choice.prior.is_empty()
            || choice.committed_prefix
            || !choice.historical_queries.is_empty()
            || choice.time_travel.is_some()
            || choice.counter_adjustments.is_some()
            || choice.counter_choice.is_some()
            || choice.player_iteration.as_ref() != Some(&progress)
        {
            return Err(Error::InvalidObservation);
        }
        return install(engine, object, meta, choice, None);
    }
    if choice.player_iteration.is_some() {
        return Err(Error::InvalidObservation);
    }
    if let Some(progress) = &choice.counter_choice {
        if !choice.prior.is_empty()
            || choice.committed_prefix
            || !choice.historical_queries.is_empty()
            || choice.time_travel.is_some()
            || choice.counter_adjustments.is_some()
        {
            return Err(Error::InvalidObservation);
        }
        let holder = *bindings
            .get(&progress.holder)
            .ok_or(Error::InvalidObservation)?;
        let evaluation = crate::game::resolution_evaluation::counter_choice::rebuild(
            engine,
            object,
            choice.decision_player,
            &progress.picks,
        )
        .map_err(|_| Error::InvalidObservation)?;
        let (_, question) =
            crate::game::resolution_evaluation::counter_choice::current(engine, &evaluation)
                .ok_or(Error::InvalidObservation)?;
        if question.holder != holder || question.kind != progress.current_kind {
            return Err(Error::InvalidObservation);
        }
        return install(engine, object, meta, choice, Some(evaluation));
    }
    let (evaluation, committed) = if let Some(progress) = &choice.counter_adjustments {
        if spell_subject
            || !choice.prior.is_empty()
            || choice.committed_prefix
            || !choice.historical_queries.is_empty()
            || choice.time_travel.is_some()
        {
            return Err(Error::InvalidObservation);
        }
        (
            crate::game::resolution_evaluation::counter_adjustment::rebuild(
                engine,
                object,
                choice.decision_player,
                progress,
            )
            .map_err(|_| Error::InvalidObservation)?,
            false,
        )
    } else if let Some(progress) = &choice.time_travel {
        if !choice.prior.is_empty()
            || choice.committed_prefix
            || !choice.historical_queries.is_empty()
        {
            return Err(Error::InvalidObservation);
        }
        (
            crate::game::resolution_evaluation::rebuild_time_travel_prefix(
                engine,
                object,
                choice.decision_player,
                progress,
            )
            .map_err(|_| Error::InvalidObservation)?,
            false,
        )
    } else if engine.resolution_progress.is_some() {
        if !choice.prior.is_empty() || !choice.historical_queries.is_empty() {
            return Err(Error::InvalidObservation);
        }
        (
            crate::game::resolution_evaluation::rebuild_staged_value(
                engine,
                object,
                choice.decision_player,
            )
            .map_err(|_| Error::InvalidObservation)?,
            true,
        )
    } else {
        crate::game::resolution_evaluation::rebuild_scalar_prefix(
            engine,
            object,
            choice.decision_player,
            &choice.prior,
            &choice.historical_queries,
        )
        .map_err(|_| Error::InvalidObservation)?
    };
    // A sampled selection fills one concealed slot. It cannot override the
    // public wait, add an answer or replace a recipient-visible identity.
    if crate::game::resolution_evaluation::guess::question(engine, &evaluation)
        .map_err(|_| Error::InvalidObservation)?
        .is_some_and(|question| question.conceals_selection())
    {
        let progress = graph
            .resolution_progress
            .as_ref()
            .ok_or(Error::InvalidObservation)?;
        let recorded = engine
            .resolution_progress
            .as_ref()
            .ok_or(Error::InvalidObservation)?;
        if progress.wait != recorded.wait
            || progress.visit.is_some()
            || !progress.answers.is_empty()
            || !progress.values.is_empty()
            || !matches!(progress.selections.as_slice(), [objects] if objects.as_slice() == [None])
        {
            return Err(Error::InvalidObservation);
        }
    }
    if committed != choice.committed_prefix
        || observer
            && !crate::game::resolution_evaluation::creature_types::public_visit(
                engine,
                &evaluation,
            )
    {
        return Err(Error::InvalidObservation);
    }
    install(engine, object, meta, choice, Some(evaluation))
}

fn install(
    engine: &mut MagicEngine,
    object: ObjectId,
    meta: crate::MagicCommandMeta,
    choice: &SemanticPendingValueChoice,
    evaluation: Option<crate::state::ProgramEvaluation>,
) -> Result<(), SimulationError> {
    use SimulationError as Error;
    let mut cursor = InFlightAction::for_resolution_value_choice(
        &engine.state,
        meta,
        object,
        choice.decision_player,
        choice.candidates.clone(),
    )
    .map_err(|_| Error::InvalidObservation)?;
    cursor.evaluation = evaluation;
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
    Ok(())
}
