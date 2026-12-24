//! A card that returns from temporary exile asks its controller what any entry
//! asks: the host of an Aura (CR 303.4f) and the choices of an as-enters
//! ability (CR 614.1c and 614.12a). The boundary stops, and the entry
//! questions of a resolution own each question, its answer and the public
//! history of the answers. The cards return together after the last one
//! (CR 610.3c).
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::VecDeque;

use vizier_core::{ObjectId, PlayerId};

use super::{
    LINKED_EXILE_RULE, Release, object_is_in_exile, releasable, release_events, returning,
};
use crate::game::in_flight::{InFlightAction, InFlightSubject};
use crate::game::query_environment::RulesEnvironment;
use crate::game::resolution_evaluation::entry_integer;
use crate::game::{EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{
    EntryIntegerInstruction, EvaluationContinuation, EvaluationRegisterFile, EvaluationRequest,
    EvaluationState, MagicEventKind, MagicState, ObjectRole, ProgramEvaluation, ResolutionMutation,
    RulesSource, ZoneChangeRequest, ZoneDestination,
};

/// Whether an arrival can ask: an ability of the card asks as it enters, or it
/// is an Aura with two hosts or more. One read of the abilities of each card,
/// and one preview for each Aura card.
pub(super) fn may_ask(
    state: &MagicState,
    queries: RulesEnvironment<'_>,
    requests: &[ZoneChangeRequest],
) -> Result<bool, EngineFault> {
    for request in requests {
        if asks(state, queries, request)? {
            return Ok(true);
        }
    }
    Ok(false)
}

fn asks(
    state: &MagicState,
    queries: RulesEnvironment<'_>,
    request: &ZoneChangeRequest,
) -> Result<bool, EngineFault> {
    // A card that returns to a hand or to a graveyard does not enter.
    if entering_player(request).is_none() {
        return Ok(false);
    }
    let pack = queries.pack;
    let definition = state
        .objects()
        .get(request.object)
        .and_then(|object| object.representation.card_like()?.card_definition());
    if let Some(definition) = definition {
        let abilities = pack
            .iter_abilities(definition)
            .map(|ability| ability.id)
            .collect::<Vec<_>>();
        if crate::game::entry_payment::asks_on_entry(pack, state, request)
            || !pack.entry_value_choices(&abilities).is_empty()
            || pack
                .entry_life_payment_for_abilities(abilities.iter().copied())
                .is_some()
            || pack
                .entry_integer_with_riot(&abilities, pack.riot_instances(&abilities))
                .is_some()
        {
            return Ok(true);
        }
    }
    Ok(
        crate::game::aura_entry::return_hosts(state, queries, request)?
            .is_some_and(|hosts| hosts.len() > 1),
    )
}

/// The player that a move gives the card to.
fn entering_player(request: &ZoneChangeRequest) -> Option<PlayerId> {
    let ZoneDestination::Move { role, .. } = &request.destination else {
        return None;
    };
    match role.as_ref() {
        ObjectRole::Permanent(permanent) => Some(permanent.base_controller),
        ObjectRole::ZoneCard
        | ObjectRole::Spell(_)
        | ObjectRole::StackAbility(_)
        | ObjectRole::InherentAbility(_)
        | ObjectRole::Emblem { .. } => None,
    }
}

/// The moves of the release in the order of their questions (CR 101.4).
fn ordered(
    state: &MagicState,
    queries: RulesEnvironment<'_>,
    release: &Release<'_>,
) -> Result<Vec<ZoneChangeRequest>, EngineFault> {
    let mut requests = returning(state, queries.pack, queries.rules, release)?;
    let order = queries
        .query(state)
        .players_in_apnap_order_iter()
        .collect::<Vec<_>>();
    requests.sort_by_key(|request| {
        entering_player(request).and_then(|player| order.iter().position(|&entry| entry == player))
    });
    Ok(requests)
}

/// The release that waits for an answer: the player and the card of the first
/// question that it can have.
pub(in crate::game) fn waiting(
    state: &MagicState,
    queries: RulesEnvironment<'_>,
) -> Result<Option<(PlayerId, ObjectId)>, EngineFault> {
    let Some(release) = releasable(state) else {
        return Ok(None);
    };
    for request in ordered(state, queries, &release)? {
        if asks(state, queries, &request)? {
            return Ok(entering_player(&request).map(|player| (player, request.object)));
        }
    }
    Ok(None)
}

/// Whether the card waits to return and can have a question.
pub(in crate::game) fn returns(engine: &MagicEngine, card: ObjectId) -> bool {
    releasable(&engine.state).is_some()
        && engine.state.objects().get(card).is_some_and(|object| {
            object_is_in_exile(&engine.state, card) && matches!(object.role, ObjectRole::ZoneCard)
        })
}

/// The waiting entry with no answer yet, rebuilt from the public state.
pub(in crate::game) fn initial(engine: &MagicEngine) -> Result<ProgramEvaluation, EngineFault> {
    let release = releasable(&engine.state).ok_or(EngineFault::InvalidInFlightCursor)?;
    let requests = ordered(&engine.state, engine.query_environment(), &release)?;
    if requests.is_empty() {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    Ok(ProgramEvaluation {
        // No program runs: the return is an action of the rules.
        program: crate::game::query_spell_program::CORE_SPELL_PROGRAM,
        splice_ordinal: None,
        mode_ordinal: None,
        completed_mode_credit: 0,
        clash_replenished_work: 0,
        completed_vote: None,
        awaits_discard_placement: false,
        caller: None,
        entry_copy_answers: Vec::new(),
        continuation: EvaluationContinuation {
            registers: EvaluationRegisterFile { values: Vec::new() },
            state: EvaluationState {
                validated_targets: std::collections::BTreeSet::new(),
                invalid_registers: std::collections::BTreeSet::new(),
                captures: std::collections::BTreeMap::new(),
                invalid_captures: std::collections::BTreeSet::new(),
                remaining_work: 0,
            },
            cursor: crate::state::EvaluationCursor {
                root_next: 0,
                frames: Vec::new(),
                complete: false,
            },
            failed: false,
        },
        requests: VecDeque::from([EvaluationRequest::EntryInteger(EntryIntegerInstruction {
            complete: true,
            match_id: engine.state.header.match_id,
            mutations: vec![ResolutionMutation::ZoneChanges(requests)],
            answered: Vec::new(),
            defenders: Vec::new(),
            values: Vec::new(),
            recorded: None,
            copies_settled: false,
        })]),
    })
}

fn request_of(evaluation: &ProgramEvaluation) -> Result<&EntryIntegerInstruction, EngineFault> {
    let Some(EvaluationRequest::EntryInteger(request)) = evaluation.requests.front() else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    Ok(request)
}

/// The events that return the cards, with every question of the entry
/// answered.
fn settled(
    engine: &MagicEngine,
    evaluation: &ProgramEvaluation,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let (mut events, requests) = entry_integer::settled_entry(engine, request_of(evaluation)?)?;
    let release = releasable(&engine.state).ok_or(EngineFault::InvalidInFlightCursor)?;
    events.extend(release_events(
        &engine.state,
        &engine.pack,
        &engine.characteristic_rules,
        &release,
        requests,
    )?);
    Ok(events)
}

/// Ask the first question after the boundary stopped. A release whose cards
/// turn out to have nothing to ask gives its events for the caller to commit.
pub(in crate::game) fn open(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
) -> Result<Option<Vec<MagicEventKind>>, EngineFault> {
    let evaluation = initial(engine)?;
    let Some((player, entrant, stage)) =
        entry_integer::question(engine, request_of(&evaluation)?, &[])?
    else {
        return settled(engine, &evaluation).map(Some);
    };
    let mut cursor = InFlightAction::after_boundary(
        &engine.state,
        meta,
        InFlightSubject::ReturnEntry(entrant),
        player,
        stage,
    )?;
    cursor.evaluation = Some(evaluation);
    cursor.refresh_hash();
    engine.in_flight = Some(cursor);
    Ok(None)
}

/// Commit a settled release.
pub(in crate::game) fn commit(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    events: Vec<MagicEventKind>,
) -> MagicOutcome {
    engine.commit(meta, RulesSource::Rule(LINKED_EXILE_RULE), events)
}

/// Go on after an answer: ask the next question, or return the cards.
pub(in crate::game) fn advance(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    evaluation: ProgramEvaluation,
) -> MagicOutcome {
    let asked = request_of(&evaluation).and_then(|request| {
        entry_integer::question(engine, request, &evaluation.entry_copy_answers)
    });
    match asked {
        Ok(Some((player, entrant, stage))) => {
            let Some(cursor) = engine.in_flight.as_mut() else {
                return crate::game::command::faulted(EngineFault::InvalidInFlightCursor);
            };
            cursor.subject = InFlightSubject::ReturnEntry(entrant);
            crate::game::resolution_evaluation::continue_entry_choice(
                engine, player, stage, evaluation,
            )
        }
        Ok(None) => match settled(engine, &evaluation) {
            Ok(events) => {
                let pending = engine.in_flight.take();
                let outcome = commit(engine, meta, events);
                if !outcome.accepted_boundary() {
                    engine.in_flight = pending;
                }
                outcome
            }
            Err(error) => crate::game::command::faulted(error),
        },
        Err(error) => crate::game::command::faulted(error),
    }
}

/// Whether the cursor holds the waiting question of the release.
pub(in crate::game) fn validate(
    engine: &MagicEngine,
    cursor: &InFlightAction,
) -> Result<(), EngineFault> {
    let evaluation = cursor
        .evaluation
        .as_ref()
        .ok_or(EngineFault::InvalidInFlightCursor)?;
    if releasable(&engine.state).is_none() {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    let request = request_of(evaluation)?;
    let asked = entry_integer::question(engine, request, &evaluation.entry_copy_answers)?;
    if asked.is_none_or(|(player, entrant, _)| {
        player != cursor.decision_player || cursor.subject != InFlightSubject::ReturnEntry(entrant)
    }) {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    // The answers so far are the whole difference from the rebuilt entry.
    entry_integer::validate(engine, cursor, request)
}
