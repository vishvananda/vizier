//! Stage unreplaced life before performing the draws substituted for gains.
use vizier_core::ObjectId;

use super::{INVALID, Step, stage_prepared};
use crate::game::{EngineFault, MagicEngine};
use crate::state::{
    BoundedDrawBatch, BoundedDrawParticipant, BoundedDrawPayoff, CauseRef, DrawInstruction,
};

fn life_amount(batch: &BoundedDrawBatch, row: &BoundedDrawParticipant) -> i64 {
    let shortfall = (i64::from(batch.terms.maximum) - row.drawn).max(0);
    shortfall * i64::from(batch.terms.life_per_undrawn_card)
}

pub(super) fn start(
    view: &MagicEngine,
    object: ObjectId,
    cause: CauseRef,
    batch: &mut BoundedDrawBatch,
) -> Result<Step, EngineFault> {
    let mut plan = super::super::resolution_prefix(view, object);
    for row in &batch.progress.participants {
        let amount = life_amount(batch, row);
        if amount > 0
            && let Some(event) =
                crate::game::effect_creation::life_change_mutation(view, row.player, amount)?
        {
            plan.middle.push(event);
        }
    }
    plan = crate::game::life_replacement::plan(view, plan)?;
    if !plan.draws.is_empty() {
        batch.progress.payoff_index = Some(0);
        let mut draws = plan.draws.drain(..).peekable();
        for row in &mut batch.progress.participants {
            if let Some(next) = draws.next_if(|draw| draw.player == row.player) {
                row.payoff = Some(BoundedDrawPayoff {
                    count: u16::try_from(next.count).map_err(|_| INVALID)?,
                    processed: 0,
                    drawn: 0,
                });
            }
        }
        if draws.next().is_some() {
            return Err(INVALID);
        }
    }
    let (state, initial, events) = stage_prepared(view, object, cause, plan)?;
    Ok(Step {
        state,
        initial,
        events,
        decision: None,
        pending: None,
        complete: false,
        work_required: None,
    })
}

pub(super) fn current(batch: &BoundedDrawBatch) -> Option<DrawInstruction> {
    let row = batch
        .progress
        .participants
        .get(usize::from(batch.progress.payoff_index?))?;
    let payoff = row.payoff?;
    let remaining = payoff.count.checked_sub(payoff.processed)?;
    (remaining > 0).then_some(DrawInstruction {
        player: row.player,
        count: i64::from(remaining),
        observation: None,
    })
}

pub(super) fn validate(engine: &MagicEngine, batch: &BoundedDrawBatch) -> Result<(), EngineFault> {
    let Some(index) = batch.progress.payoff_index.map(usize::from) else {
        return if batch
            .progress
            .participants
            .iter()
            .all(|row| row.payoff.is_none())
        {
            Ok(())
        } else {
            Err(INVALID)
        };
    };
    let len = batch.progress.participants.len();
    if usize::from(batch.progress.next_choice) != len
        || usize::from(batch.progress.next_draw) != len
        || batch
            .progress
            .participants
            .get(index)
            .is_none_or(|row| row.payoff.is_none())
    {
        return Err(INVALID);
    }
    let query = engine.rules_query();
    for (row_index, row) in batch.progress.participants.iter().enumerate() {
        let amount = life_amount(batch, row);
        let replaced = amount > 0
            && crate::game::life_gain_prohibition::gain_allowed(query, row.player)?
            && crate::game::life_replacement::replaces_gain(query, row.player)?;
        if replaced != row.payoff.is_some() {
            return Err(INVALID);
        }
        if let Some(payoff) = row.payoff
            && (i64::from(payoff.count) != amount
                || payoff.processed > payoff.count
                || payoff.drawn < 0
                || (payoff.processed == 0 && payoff.drawn != 0)
                || (row_index < index && payoff.processed != payoff.count)
                || (row_index > index && payoff.processed != 0))
        {
            return Err(INVALID);
        }
    }
    Ok(())
}
