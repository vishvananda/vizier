//! Stage hand movements and persist the resulting public draw quantities.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use vizier_content_magic::ProgramId;
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::{
    HandLibraryTransfer, HandRestockPlan, HandShufflePlayers, Program, hand_restock_plan,
};

use crate::game::command::{BoundaryPreparation, InitialMutation};
use crate::game::in_flight::InFlightStage;
use crate::game::{EngineFault, MagicEngine};
use crate::state::{
    CauseRef, CommittedEvent, DrawInstruction, EvaluationRequest, MagicEventKind, MagicState,
    ObjectReference, ObjectRole, ProgramEvaluation, RulesSource, StackChoices, VariableId,
    ZoneKind,
};

use super::Step;

// Use a disjoint range from assigned casting and other resolving-spell values.
const RECEIPT: u32 = u32::MAX - 4096;

pub(super) fn owns(program: &Program) -> bool {
    hand_restock_plan(program).is_some()
}

fn participants(engine: &MagicEngine, player: Option<PlayerId>) -> Vec<PlayerId> {
    let mut players = engine.players_in_apnap_order();
    if let Some(player) = player {
        players.retain(|participant| *participant == player);
    }
    players
}

pub(super) fn step(
    engine: &MagicEngine,
    object: ObjectId,
    evaluation: &mut ProgramEvaluation,
    cause: CauseRef,
    selected: &[PlayerId],
    maximum: usize,
) -> Result<Step, EngineFault> {
    let (_, _, controller) =
        stack_program_and_choices(&engine.state, object).ok_or(EngineFault::StackObject)?;
    let player = scoped_player(engine, evaluation.program, controller)?;
    let players = participants(engine, player);
    if selected.iter().collect::<BTreeSet<_>>() != players.iter().collect() {
        return Err(EngineFault::InvalidResolutionEffect);
    }
    let (mut step, requests) = stage_hand_restock(
        engine,
        object,
        cause,
        &players,
        maximum,
        Movement::ShuffleAndRestock,
    )?;
    evaluation.requests = requests;
    persist(engine, object, evaluation, cause, &mut step)?;
    Ok(step)
}

pub(super) fn discard_step(
    engine: &MagicEngine,
    object: ObjectId,
    evaluation: &mut ProgramEvaluation,
    cause: CauseRef,
    player: PlayerId,
    bonus: u16,
) -> Result<Step, EngineFault> {
    let (_, _, controller) =
        stack_program_and_choices(&engine.state, object).ok_or(EngineFault::StackObject)?;
    let plan = engine
        .pack
        .catalog()
        .program(evaluation.program)
        .and_then(hand_restock_plan)
        .ok_or(EngineFault::InvalidResolutionEffect)?;
    if player != controller
        || plan != (HandRestockPlan::DiscardControllerHand { bonus_draws: bonus })
    {
        return Err(EngineFault::InvalidResolutionEffect);
    }
    let (mut step, requests) = stage_hand_restock(
        engine,
        object,
        cause,
        &[controller],
        usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS),
        Movement::DiscardAndRestock {
            bonus: u32::from(bonus),
            maximum_draw: u32::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS),
        },
    )?;
    if step.decision.is_none() {
        evaluation.requests = requests;
        persist(engine, object, evaluation, cause, &mut step)?;
    }
    Ok(step)
}

pub(super) fn discard_bonus(engine: &MagicEngine, evaluation: &ProgramEvaluation) -> Option<u16> {
    match engine
        .pack
        .catalog()
        .program(evaluation.program)
        .and_then(hand_restock_plan)?
    {
        HandRestockPlan::DiscardControllerHand { bonus_draws } => Some(bonus_draws),
        HandRestockPlan::Shuffle(_) => None,
    }
}

/// The movement and receipt policy are selected together.
#[derive(Clone, Copy)]
enum Movement {
    ShuffleAndRestock,
    DiscardAndRestock { bonus: u32, maximum_draw: u32 },
}

/// Apply replacements to the movement before computing the follow-up draw.
/// The returned draw requests must be persisted in an authenticated cursor
/// before exposing a decision or admitting a program that uses this helper.
fn stage_hand_restock(
    engine: &MagicEngine,
    object: ObjectId,
    cause: CauseRef,
    players: &[PlayerId],
    maximum: usize,
    movement: Movement,
) -> Result<(Step, VecDeque<EvaluationRequest>), EngineFault> {
    let requests = match movement {
        Movement::ShuffleAndRestock => crate::game::hand_reset::move_hands_to_libraries(
            engine,
            players,
            HandLibraryTransfer::HandWithRestock,
        )?,
        Movement::DiscardAndRestock { .. } => {
            if players.len() != 1 {
                return Err(EngineFault::InvalidResolutionEffect);
            }
            crate::game::hand_reset::discard_hands(engine, players)?
        }
    };
    if requests.len() > maximum {
        return Err(EngineFault::InvalidResolutionEffect);
    }
    let requested = requests
        .iter()
        .map(|request| request.object)
        .collect::<Vec<_>>();
    let mut plan = super::resolution_prefix(engine, object);
    plan.before_zone_change_batches.push(requests);
    if matches!(movement, Movement::ShuffleAndRestock) {
        plan.library_edits = players
            .iter()
            .copied()
            .map(crate::state::LibraryEdit::shuffle)
            .collect();
    }
    let (state, initial, events) = match engine.prepare_boundary_plan(plan)? {
        BoundaryPreparation::Ready(plan) => super::stage_prepared(engine, object, cause, *plan)?,
        BoundaryPreparation::Discard {
            player,
            source,
            cards,
            ..
        } if matches!(movement, Movement::DiscardAndRestock { .. }) => {
            if players != [player]
                || cards.is_empty()
                || cards.iter().any(|card| !requested.contains(card))
            {
                return Err(EngineFault::InvalidResolutionEffect);
            }
            let (state, initial, events) = super::stage_prepared(
                engine,
                object,
                cause,
                super::resolution_prefix(engine, object),
            )?;
            return Ok((
                Step {
                    state,
                    initial,
                    events,
                    decision: Some((
                        player,
                        InFlightStage::DiscardPlacementChoice {
                            source: Some(source),
                            cards,
                        },
                    )),
                    pending: None,
                    complete: false,
                    work_required: None,
                },
                VecDeque::new(),
            ));
        }
        _ => return Err(EngineFault::InvalidResolutionEffect),
    };
    let draws = match movement {
        Movement::ShuffleAndRestock => draw_receipts(engine, players, &events)?,
        Movement::DiscardAndRestock {
            bonus,
            maximum_draw,
        } => {
            let player = *players
                .first()
                .ok_or(EngineFault::InvalidResolutionEffect)?;
            let count = crate::game::hand_reset::discarded_receipt_plus_bonus(
                engine,
                player,
                &requested,
                &events,
                bonus,
                maximum_draw,
            )?;
            if count == 0 {
                VecDeque::new()
            } else {
                VecDeque::from([EvaluationRequest::Draw(DrawInstruction {
                    player,
                    count,
                    observation: None,
                })])
            }
        }
    };
    Ok((
        Step {
            state,
            initial,
            events,
            decision: None,
            pending: None,
            complete: false,
            work_required: None,
        },
        draws,
    ))
}

fn draw_receipts(
    engine: &MagicEngine,
    players: &[PlayerId],
    events: &[CommittedEvent],
) -> Result<VecDeque<EvaluationRequest>, EngineFault> {
    let hands = players
        .iter()
        .map(|player| (engine.location(ZoneKind::Hand, Some(*player)), *player))
        .collect::<BTreeMap<_, _>>();
    let mut amounts = BTreeMap::<PlayerId, i64>::new();
    for transition in events
        .iter()
        .filter_map(|event| match &event.kind {
            MagicEventKind::ZoneChanged(batch) => Some(&batch.transitions),
            _ => None,
        })
        .flatten()
    {
        let Some(player) = hands.get(&transition.from.location).copied() else {
            continue;
        };
        let library = engine.location(ZoneKind::Library, Some(player));
        if transition
            .successors
            .iter()
            .any(|successor| successor.to.location == library)
        {
            let count = amounts.entry(player).or_default();
            *count = count
                .checked_add(1)
                .ok_or(EngineFault::InvalidResolutionEffect)?;
        }
    }
    Ok(players
        .iter()
        .filter_map(|player| {
            Some(EvaluationRequest::Draw(DrawInstruction {
                player: *player,
                count: *amounts.get(player)?,
                observation: None,
            }))
        })
        .collect())
}

pub(super) fn persist(
    engine: &MagicEngine,
    object: ObjectId,
    evaluation: &ProgramEvaluation,
    cause: CauseRef,
    step: &mut Step,
) -> Result<(), EngineFault> {
    if !engine
        .pack
        .catalog()
        .program(evaluation.program)
        .is_some_and(owns)
    {
        return Ok(());
    }
    let (_, choices, _) =
        stack_program_and_choices(&step.state, object).ok_or(EngineFault::StackObject)?;
    let mut after = choices.clone();
    encode(&mut after, &evaluation.requests)?;
    if after == *choices {
        return Ok(());
    }
    let mutation = InitialMutation::Events(vec![MagicEventKind::StackChoicesChanged {
        object,
        before: Box::new(choices.clone()),
        after: Box::new(after),
    }]);
    let (state, events) = engine.preview_initial_mutations(
        &step.state,
        RulesSource::Object(ObjectReference::Live(object)),
        step.events
            .last()
            .map_or(cause, |event| CauseRef::Event(event.sequence)),
        vec![mutation.clone()],
    )?;
    step.state = state;
    step.initial.mutations.push(mutation);
    step.events.extend(events);
    Ok(())
}

fn encode(
    choices: &mut StackChoices,
    requests: &VecDeque<EvaluationRequest>,
) -> Result<(), EngineFault> {
    if !choices.variables.is_empty() && !choices.variables.contains_key(&VariableId(RECEIPT)) {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    choices.variables.clear();
    let draws = remaining_draws(requests)?;
    choices.variables.insert(
        VariableId(RECEIPT),
        i64::try_from(draws.len())
            .map_err(|_| EngineFault::InvalidInFlightCursor)?
            .into(),
    );
    for (index, draw) in (0u32..).zip(draws) {
        let key = RECEIPT + 2 * index + 1;
        choices
            .variables
            .insert(VariableId(key), i64::from(draw.player.0).into());
        choices
            .variables
            .insert(VariableId(key + 1), draw.count.into());
    }
    Ok(())
}

fn remaining_draws(
    requests: &VecDeque<EvaluationRequest>,
) -> Result<Vec<DrawInstruction>, EngineFault> {
    let mut draws = Vec::new();
    for request in requests {
        if let EvaluationRequest::Draw(draw) = request {
            draws.push(*draw);
        } else if let EvaluationRequest::MiracleReveal { remainder, .. } = request {
            draws.extend(*remainder);
        } else {
            return Err(EngineFault::InvalidInFlightCursor);
        }
    }
    Ok(draws)
}

pub(super) fn validate(
    engine: &MagicEngine,
    object: ObjectId,
    evaluation: &ProgramEvaluation,
) -> Result<(), EngineFault> {
    if !engine
        .pack
        .catalog()
        .program(evaluation.program)
        .is_some_and(owns)
    {
        return Ok(());
    }
    if discard_bonus(engine, evaluation).is_some()
        && let Some(cursor) = engine.in_flight.as_ref()
        && let InFlightStage::DiscardPlacementChoice {
            source: Some(source),
            cards,
        } = &cursor.stage
    {
        let expected_source = crate::game::discard_replacement::discard_source(
            engine.rules_query(),
            cursor.decision_player,
        )?;
        if expected_source != Some(*source) {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        let reconstructed =
            rebuild_discard_placement(engine, object, cursor.decision_player, cards)
                .ok_or(EngineFault::InvalidInFlightCursor)??;
        return (reconstructed == *evaluation)
            .then_some(())
            .ok_or(EngineFault::InvalidInFlightCursor);
    }
    let draws = remaining_draws(&evaluation.requests)?;
    decode(engine, object)?
        .into_iter()
        .eq(draws.into_iter().map(EvaluationRequest::Draw))
        .then_some(())
        .ok_or(EngineFault::InvalidInFlightCursor)
}

pub(super) fn discard_restock(engine: &MagicEngine, object: ObjectId) -> Option<(PlayerId, u16)> {
    let (program, _, controller) = stack_program_and_choices(&engine.state, object)?;
    let HandRestockPlan::DiscardControllerHand { bonus_draws } = engine
        .pack
        .catalog()
        .program(program)
        .and_then(hand_restock_plan)?
    else {
        return None;
    };
    Some((controller, bonus_draws))
}

/// Recreate the first pending placement from the typed program and the full
/// still-live hand. No movement or knowledge is committed by this probe.
pub(super) fn rebuild_discard_placement(
    engine: &MagicEngine,
    object: ObjectId,
    player: PlayerId,
    cards: &[ObjectId],
) -> Option<Result<ProgramEvaluation, EngineFault>> {
    let query = engine.rules_query();
    let (controller, bonus_draws) = discard_restock(engine, object)?;
    if !query.is_resolving_object(object) {
        return None;
    }
    Some((|| {
        if player != controller {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        // This exact program creates one batch for one player. The discard
        // planner offers one whole-batch placement and consumes one answer;
        // a second pending placement with an earlier answer is not this path.
        // Revisit this guard if the planner gains multi-replacement staging.
        if engine
            .in_flight
            .as_ref()
            .is_some_and(|cursor| !cursor.discard_placement_selections.is_empty())
        {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        let context = super::context::Context::load(query, object)?;
        let mut evaluation = context.new_evaluation(query)?;
        let chunk = context.resume(query, object, &mut evaluation, u64::MAX)?;
        if !matches!(chunk.effects.as_slice(),
            [crate::game::evaluator::ProgramEffect::CoreAction(
                crate::game::evaluator::CoreActionEffect::DiscardHands {
                    players, restock_bonus: Some(bonus),
                },
            )] if players.as_slice() == [controller] && *bonus == bonus_draws)
        {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        let requests = crate::game::hand_reset::discard_hands(engine, &[controller])?;
        let mut plan = super::resolution_prefix(engine, object);
        plan.before_zone_change_batches.push(requests);
        match engine.prepare_boundary_plan(plan)? {
            BoundaryPreparation::Discard {
                player: offered,
                source,
                cards: offered_cards,
                ..
            } if offered == player
                && offered_cards == cards
                && crate::game::discard_replacement::discard_source(query, player)?
                    == Some(source) =>
            {
                Ok(evaluation)
            }
            _ => Err(EngineFault::InvalidInFlightChoices),
        }
    })())
}

pub(super) fn rebuild_draw(
    engine: &MagicEngine,
    object: ObjectId,
    player: PlayerId,
) -> Option<Result<ProgramEvaluation, EngineFault>> {
    rebuild(engine, object).map(|evaluation| {
        let (evaluation, _) = evaluation?;
        if evaluation
            .pending_draw()
            .is_none_or(|request| request.player != player)
        {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        Ok(evaluation)
    })
}

pub(in crate::game) fn rebuild_miracle(
    engine: &MagicEngine,
    object: ObjectId,
    player: PlayerId,
    card: ObjectId,
) -> Option<Result<ProgramEvaluation, EngineFault>> {
    rebuild(engine, object).map(|evaluation| {
        let (mut evaluation, participant) = evaluation?;
        if participant.is_some_and(|participant| participant != player) {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        let remainder = evaluation
            .pending_draw()
            .filter(|request| request.player == player);
        if remainder.is_some() {
            evaluation.requests.pop_front();
        }
        evaluation
            .requests
            .push_front(EvaluationRequest::MiracleReveal { card, remainder });
        Ok(evaluation)
    })
}

fn rebuild(
    engine: &MagicEngine,
    object: ObjectId,
) -> Option<Result<(ProgramEvaluation, Option<PlayerId>), EngineFault>> {
    let query = engine.rules_query();
    let (program, _, controller) = stack_program_and_choices(&engine.state, object)?;
    if !query.pack.catalog().program(program).is_some_and(owns)
        || !query.is_resolving_object(object)
    {
        return None;
    }
    Some((|| {
        let context = super::context::Context::load(query, object)?;
        let mut evaluation = context.new_evaluation(query)?;
        let chunk = context.resume(query, object, &mut evaluation, u64::MAX)?;
        let program_plan = query
            .pack
            .catalog()
            .program(program)
            .and_then(hand_restock_plan)
            .ok_or(EngineFault::InvalidInFlightCursor)?;
        let matched = match (program_plan, chunk.effects.as_slice()) {
            (
                HandRestockPlan::Shuffle(_),
                [
                    crate::game::evaluator::ProgramEffect::CoreAction(
                        crate::game::evaluator::CoreActionEffect::MoveHandsToLibraries {
                            mode: HandLibraryTransfer::HandWithRestock,
                            ..
                        },
                    ),
                ],
            ) => true,
            (
                HandRestockPlan::DiscardControllerHand { bonus_draws },
                [
                    crate::game::evaluator::ProgramEffect::CoreAction(
                        crate::game::evaluator::CoreActionEffect::DiscardHands {
                            players,
                            restock_bonus: Some(bonus),
                        },
                    ),
                ],
            ) => players.as_slice() == [controller] && *bonus == bonus_draws,
            _ => false,
        };
        if !matched {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        evaluation.requests = decode(engine, object)?;
        Ok((evaluation, scoped_player(engine, program, controller)?))
    })())
}

fn decode(
    engine: &MagicEngine,
    object: ObjectId,
) -> Result<VecDeque<EvaluationRequest>, EngineFault> {
    let (program, choices, controller) =
        stack_program_and_choices(&engine.state, object).ok_or(EngineFault::StackObject)?;
    let player = scoped_player(engine, program, controller)?;
    let get = |key| {
        choices
            .variables
            .get(&VariableId(key))
            .map(|value| value.get())
            .ok_or(EngineFault::InvalidInFlightCursor)
    };
    let size = u32::try_from(get(RECEIPT)?).map_err(|_| EngineFault::InvalidInFlightCursor)?;
    if size > u32::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)
        || choices.variables.len() != (2 * size + 1) as usize
    {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    let mut order = participants(engine, player).into_iter();
    (0..size)
        .map(|index| {
            let key = RECEIPT + 2 * index + 1;
            let player =
                PlayerId(u32::try_from(get(key)?).map_err(|_| EngineFault::InvalidInFlightCursor)?);
            let count = get(key + 1)?;
            if !order.any(|candidate| candidate == player)
                || !(1..=i64::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)).contains(&count)
            {
                return Err(EngineFault::InvalidInFlightCursor);
            }
            Ok(EvaluationRequest::Draw(DrawInstruction {
                player,
                count,
                observation: None,
            }))
        })
        .collect()
}

fn scoped_player(
    engine: &MagicEngine,
    program: ProgramId,
    controller: PlayerId,
) -> Result<Option<PlayerId>, EngineFault> {
    match engine
        .pack
        .catalog()
        .program(program)
        .and_then(hand_restock_plan)
    {
        Some(HandRestockPlan::Shuffle(HandShufflePlayers::All)) => Ok(None),
        Some(
            HandRestockPlan::Shuffle(HandShufflePlayers::AbilityController)
            | HandRestockPlan::DiscardControllerHand { .. },
        ) => Ok(Some(controller)),
        None => Err(EngineFault::InvalidInFlightCursor),
    }
}

fn stack_program_and_choices(
    state: &MagicState,
    object: ObjectId,
) -> Option<(ProgramId, &StackChoices, PlayerId)> {
    match &state.active_object(object)?.role {
        ObjectRole::Spell(spell) => Some((spell.program, &spell.choices, spell.controller)),
        ObjectRole::StackAbility(ability) => {
            Some((ability.program, &ability.choices, ability.controller))
        }
        ObjectRole::ZoneCard
        | ObjectRole::Permanent(_)
        | ObjectRole::InherentAbility(_)
        | ObjectRole::Emblem { .. } => None,
    }
}
