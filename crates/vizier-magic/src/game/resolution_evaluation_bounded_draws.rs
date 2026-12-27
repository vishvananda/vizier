//! Collect public APNAP quantities before staging ordinary draws or their payoff.
use vizier_core::{CheckedI64, ObjectId, PlayerId};

use super::{Step, stage_prepared};
use crate::game::command::{faulted, rejected};
use crate::game::in_flight::{InFlightAction, InFlightStage, InFlightSubject};
use crate::game::{CommandRejection, EngineFault, MagicEngine, MagicOutcome, PendingVariable};
use crate::state::{
    BoundedDrawBatch, BoundedDrawParticipant, BoundedDrawProgress, CauseRef, CommittedEvent,
    DrawInstruction, EvaluationRequest, EvaluationValue, MagicEventKind, ProgramEvaluation,
    StackChoices, VariableId,
};

#[path = "resolution_bounded_draws_payoff.rs"]
mod payoff;

const VARIABLE: VariableId = VariableId(0);
const INVALID: EngineFault = EngineFault::InvalidInFlightCursor;

fn batch(evaluation: &ProgramEvaluation) -> Option<&BoundedDrawBatch> {
    let EvaluationRequest::BoundedPlayerDraws(batch) = evaluation.requests.back()? else {
        return None;
    };
    Some(batch)
}

fn batch_mut(evaluation: &mut ProgramEvaluation) -> Option<&mut BoundedDrawBatch> {
    let EvaluationRequest::BoundedPlayerDraws(batch) = evaluation.requests.back_mut()? else {
        return None;
    };
    Some(batch)
}

pub(in crate::game) fn progress(cursor: &InFlightAction) -> Option<&BoundedDrawProgress> {
    Some(&batch(cursor.evaluation.as_ref()?)?.progress)
}

fn participants<'a>(
    engine: &'a MagicEngine,
    batch: &BoundedDrawBatch,
) -> impl Iterator<Item = PlayerId> + 'a {
    let others_only = batch.terms.other_players_only;
    let controller = batch.controller;
    engine
        .rules_query()
        .players_in_apnap_order_iter()
        .filter(move |player| !others_only || *player != controller)
}

fn offer(
    engine: &MagicEngine,
    batch: &BoundedDrawBatch,
) -> Result<Option<(PlayerId, PendingVariable)>, EngineFault> {
    let Some(row) = batch
        .progress
        .participants
        .get(usize::from(batch.progress.next_choice))
    else {
        return Ok(None);
    };
    // A player who can't draw may not choose to draw (rule 121.3).
    let maximum = if crate::game::prohibition::player_prohibited(
        engine.rules_query(),
        row.player,
        crate::game::prohibition::PlayerAct::Draw,
    )? {
        0
    } else {
        i64::from(batch.terms.maximum)
    };
    Ok(Some((
        row.player,
        PendingVariable {
            id: VARIABLE,
            minimum: CheckedI64::ZERO,
            maximum: maximum.into(),
            allowed_values: Vec::new(),
        },
    )))
}

fn current_draw(batch: &BoundedDrawBatch) -> Option<DrawInstruction> {
    if batch.progress.payoff_index.is_some() {
        return payoff::current(batch);
    }
    let next = batch
        .progress
        .participants
        .get(usize::from(batch.progress.next_draw))?;
    let count = next.chosen?.checked_sub(next.processed)?;
    (count > 0).then_some(DrawInstruction {
        player: next.player,
        count: i64::from(count),
        observation: None,
    })
}

fn stage_empty(
    view: &MagicEngine,
    object: ObjectId,
    cause: CauseRef,
    decision: Option<(PlayerId, InFlightStage)>,
) -> Result<Step, EngineFault> {
    let plan = super::resolution_prefix(view, object);
    let (state, initial, events) = stage_prepared(view, object, cause, plan)?;
    Ok(Step {
        state,
        initial,
        events,
        decision,
        pending: None,
        complete: false,
        work_required: None,
    })
}

pub(super) fn step(
    view: &MagicEngine,
    object: ObjectId,
    evaluation: &mut ProgramEvaluation,
    cause: CauseRef,
) -> Result<Step, EngineFault> {
    let batch = batch_mut(evaluation).ok_or(INVALID)?;
    if !view.rules_query().is_resolving_object(object) {
        batch.progress.participants = participants(view, batch)
            .map(|player| {
                let state = view.player(player).ok_or(INVALID)?;
                Ok(BoundedDrawParticipant {
                    player,
                    chosen: None,
                    processed: 0,
                    drawn: 0,
                    draws_before: state.turn_usage.cards_drawn.get(),
                    payoff: None,
                })
            })
            .collect::<Result<_, EngineFault>>()?;
        if batch.progress.participants.len() > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS) {
            return Err(INVALID);
        }
    }
    if let Some((player, variable)) = offer(view, batch)? {
        return stage_empty(
            view,
            object,
            cause,
            Some((
                player,
                InFlightStage::Variables {
                    variables: vec![variable],
                    choices: StackChoices::default(),
                },
            )),
        );
    }
    while usize::from(batch.progress.next_draw) < batch.progress.participants.len() {
        if let Some(draw) = current_draw(batch) {
            evaluation
                .requests
                .push_front(EvaluationRequest::Draw(draw));
            return stage_empty(view, object, cause, None);
        }
        batch.progress.next_draw += 1;
    }
    let Some(mut index) = batch.progress.payoff_index else {
        let result = payoff::start(view, object, cause, batch)?;
        if batch.progress.payoff_index.is_none() {
            evaluation.requests.pop_back();
        }
        return Ok(result);
    };
    while usize::from(index) < batch.progress.participants.len() {
        batch.progress.payoff_index = Some(index);
        if let Some(draw) = payoff::current(batch) {
            evaluation
                .requests
                .push_front(EvaluationRequest::Draw(draw));
            return stage_empty(view, object, cause, None);
        }
        index += 1;
    }
    evaluation.requests.pop_back();
    stage_empty(view, object, cause, None)
}

pub(super) fn record_draw(
    evaluation: &mut ProgramEvaluation,
    request: DrawInstruction,
    events: &[CommittedEvent],
) -> Result<(), EngineFault> {
    let Some(batch) = batch_mut(evaluation) else {
        return Ok(());
    };
    let index = batch
        .progress
        .payoff_index
        .unwrap_or(batch.progress.next_draw);
    let row = batch
        .progress
        .participants
        .get_mut(usize::from(index))
        .ok_or(INVALID)?;
    if request.player != row.player {
        return Err(INVALID);
    }
    let count = u16::try_from(request.count).map_err(|_| INVALID)?;
    let mut actual = 0_i64;
    for event in events {
        if let MagicEventKind::CardsDrawn { player, cards, .. } = &event.kind
            && *player == row.player
        {
            let drawn = i64::try_from(cards.transitions.len()).map_err(|_| INVALID)?;
            actual = actual.checked_add(drawn).ok_or(INVALID)?;
        }
    }
    let (processed, drawn, maximum) = if batch.progress.payoff_index.is_some() {
        let payoff = row.payoff.as_mut().ok_or(INVALID)?;
        (&mut payoff.processed, &mut payoff.drawn, payoff.count)
    } else {
        (
            &mut row.processed,
            &mut row.drawn,
            row.chosen.ok_or(INVALID)?,
        )
    };
    *processed = processed.checked_add(count).ok_or(INVALID)?;
    if *processed > maximum {
        return Err(INVALID);
    }
    *drawn = drawn.checked_add(actual).ok_or(INVALID)?;
    Ok(())
}

pub(in crate::game) fn choose(
    engine: &mut MagicEngine,
    cursor: &InFlightAction,
    choices: &StackChoices,
) -> MagicOutcome {
    let Some(count) = choices
        .variables
        .get(&VARIABLE)
        .and_then(|value| u16::try_from(value.get()).ok())
    else {
        return rejected(CommandRejection::IllegalVariableDecision);
    };
    let Some(mut evaluation) = cursor.evaluation.clone() else {
        return faulted(INVALID);
    };
    if let Err(error) = validate(engine, cursor, &evaluation) {
        return faulted(error);
    }
    let Some(batch) = batch_mut(&mut evaluation) else {
        return faulted(INVALID);
    };
    batch.progress.participants[usize::from(batch.progress.next_choice)].chosen = Some(count);
    batch.progress.next_choice += 1;
    super::run(
        engine,
        cursor.meta,
        cursor.subject.object(),
        evaluation,
        None,
    )
}

fn validate_rows(engine: &MagicEngine, batch: &BoundedDrawBatch) -> Result<(), EngineFault> {
    let progress = &batch.progress;
    let length = progress.participants.len();
    let next_choice = usize::from(progress.next_choice);
    let next_draw = usize::from(progress.next_draw);
    if length > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)
        || next_choice > length
        || next_draw > length
        || (next_choice < length && next_draw != 0)
        || !progress
            .participants
            .iter()
            .map(|row| row.player)
            .eq(participants(engine, batch))
    {
        return Err(INVALID);
    }
    for (index, row) in progress.participants.iter().enumerate() {
        if row.chosen.is_some() != (index < next_choice)
            || row.chosen.is_some_and(|count| count > batch.terms.maximum)
            || row.processed > row.chosen.unwrap_or(0)
            || (index < next_draw && Some(row.processed) != row.chosen)
            || ((index > next_draw || next_choice < length) && row.processed != 0)
            || row.drawn < 0
            || row.draws_before < 0
            || (row.processed == 0 && row.drawn != 0)
            || engine.player(row.player).is_none_or(|player| {
                let actual = row
                    .drawn
                    .checked_add(row.payoff.map_or(0, |payoff| payoff.drawn));
                actual.is_none()
                    || player
                        .turn_usage
                        .cards_drawn
                        .get()
                        .checked_sub(row.draws_before)
                        != actual
            })
        {
            return Err(INVALID);
        }
    }
    payoff::validate(engine, batch)
}

pub(super) fn validate(
    engine: &MagicEngine,
    cursor: &InFlightAction,
    evaluation: &ProgramEvaluation,
) -> Result<(), EngineFault> {
    let Some(batch) = batch(evaluation) else {
        return Ok(());
    };
    let program = engine
        .pack
        .catalog()
        .program(evaluation.program)
        .ok_or(INVALID)?;
    let continuation = &evaluation.continuation;
    if !matches!(cursor.subject, InFlightSubject::ResolutionAbility(_))
        || vizier_content_magic::bounded_player_draws::decode(program) != Some(batch.terms)
        || !continuation.cursor.frames.is_empty()
        || usize::try_from(continuation.cursor.root_next) != Ok(program.operations.len() - 1)
        || continuation.registers.values.first()
            != Some(&Some(EvaluationValue::Player(batch.controller)))
    {
        return Err(INVALID);
    }
    validate_rows(engine, batch)?;
    match (evaluation.requests.front(), offer(engine, batch)?) {
        (Some(EvaluationRequest::BoundedPlayerDraws(_)), Some((player, variable)))
            if evaluation.requests.len() == 1
                && cursor.decision_player == player
                && matches!(&cursor.stage, InFlightStage::Variables { variables, choices }
                    if variables.as_slice() == std::slice::from_ref(&variable) && *choices == StackChoices::default()) =>
        {
            Ok(())
        }
        (Some(EvaluationRequest::Draw(draw)), None)
            if evaluation.requests.len() == 2 && Some(*draw) == current_draw(batch) =>
        {
            Ok(())
        }
        (Some(EvaluationRequest::MiracleReveal { remainder, .. }), None)
            if evaluation.requests.len() == 2 && *remainder == current_draw(batch) =>
        {
            Ok(())
        }
        _ => Err(INVALID),
    }
}

/// A player who left has no row: the choices and draws of the others stay
/// (rule 800.4a). Work: one pass of the participants.
pub(super) fn remove_departed(evaluation: &mut ProgramEvaluation, leaving: PlayerId) {
    let Some(batch) = batch_mut(evaluation) else {
        return;
    };
    let progress = &mut batch.progress;
    let Some(index) = progress
        .participants
        .iter()
        .position(|row| row.player == leaving)
    else {
        return;
    };
    progress.participants.remove(index);
    for next in [&mut progress.next_choice, &mut progress.next_draw] {
        if usize::from(*next) > index {
            *next -= 1;
        }
    }
    if let Some(payoff) = &mut progress.payoff_index
        && usize::from(*payoff) > index
    {
        *payoff -= 1;
    }
}

pub(in crate::game) fn rebuild(
    engine: &MagicEngine,
    object: ObjectId,
    progress: &BoundedDrawProgress,
) -> Result<ProgramEvaluation, EngineFault> {
    let mut evaluation = super::request_prefix::rebuild_bounded_draws(engine, object)?;
    let batch = batch_mut(&mut evaluation).ok_or(INVALID)?;
    batch.progress.clone_from(progress);
    validate_rows(engine, batch)?;
    Ok(evaluation)
}

pub(in crate::game) fn rebuild_draw(
    engine: &MagicEngine,
    object: ObjectId,
    progress: &BoundedDrawProgress,
    player: PlayerId,
    remaining: Option<i64>,
) -> Result<ProgramEvaluation, EngineFault> {
    let mut evaluation = rebuild(engine, object, progress)?;
    let draw = current_draw(batch(&evaluation).ok_or(INVALID)?).ok_or(INVALID)?;
    if draw.player != player || remaining.is_some_and(|remaining| remaining != draw.count) {
        return Err(INVALID);
    }
    evaluation
        .requests
        .push_front(EvaluationRequest::Draw(draw));
    Ok(evaluation)
}

pub(in crate::game) fn rebuild_miracle(
    engine: &MagicEngine,
    object: ObjectId,
    progress: &BoundedDrawProgress,
    player: PlayerId,
    card: ObjectId,
) -> Result<ProgramEvaluation, EngineFault> {
    let mut evaluation = rebuild(engine, object, progress)?;
    let batch = batch(&evaluation).ok_or(INVALID)?;
    let index = batch
        .progress
        .payoff_index
        .unwrap_or(batch.progress.next_draw);
    let row = batch
        .progress
        .participants
        .get(usize::from(index))
        .ok_or(INVALID)?;
    let drawn = if let Some(payoff) = row.payoff {
        payoff.drawn
    } else {
        row.drawn
    };
    if row.player != player || drawn != 1 {
        return Err(INVALID);
    }
    let remainder = current_draw(batch);
    evaluation
        .requests
        .push_front(EvaluationRequest::MiracleReveal { card, remainder });
    Ok(evaluation)
}
