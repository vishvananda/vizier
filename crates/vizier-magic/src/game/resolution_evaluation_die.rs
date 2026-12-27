//! Commit a die roll before the next instruction reads its result (rules
//! 706.2 and 608.2c). Each draw is a public random outcome that replay checks.
//! A permanent that adds a die and ignores the lowest roll adds one draw, and
//! the highest draw is the result (rule 706.6).
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_core::{ObjectId, PlayerId};

use vizier_content_magic::StaticRestriction;

use std::collections::BTreeSet;

use super::{Step, resolution_prefix, stage_prepared};
use crate::game::{EngineFault, MagicEngine, loss, random_outcome};
use crate::state::{
    CauseRef, EvaluationValue, MagicEventKind, PerformedKeywordAction, ProgramEvaluation, ZoneKind,
};

/// Draw the faces of one roll that keeps one result, stage the outcomes and
/// capture the number shown. A roll of no dice is no roll and shows 0.
pub(super) fn step(
    view: &MagicEngine,
    object: ObjectId,
    evaluation: &mut ProgramEvaluation,
    cause: CauseRef,
    (player, sides, dice): (PlayerId, u32, u16),
) -> Result<Step, EngineFault> {
    let mut plan = resolution_prefix(view, object);
    let mut rng = view.state.rng;
    let mut highest = None;
    let draws = if dice == 0 {
        0
    } else {
        u32::from(dice)
            .checked_add(extra_dice(view, player)?)
            .ok_or(EngineFault::ProgramEvaluation)?
    };
    // Work is one read of each battlefield ability source and one draw for
    // each die.
    for _ in 0..draws {
        let (index, after, outcome) =
            random_outcome::index(view.state.active_game_id(), rng, u64::from(sides))?;
        rng = after;
        highest = highest.max(Some(index));
        plan.before.push(outcome);
    }
    let result = match highest {
        Some(index) => i64::try_from(index)
            .ok()
            .and_then(|index| index.checked_add(1))
            .ok_or(EngineFault::ProgramEvaluation)?,
        None => 0,
    };
    if highest.is_some() {
        // The observers of a roll read who made it (rule 706).
        plan.before.push(MagicEventKind::KeywordActionPerformed {
            game: view.state.active_game_id(),
            player,
            action: PerformedKeywordAction::RollDie,
            amount: u64::try_from(result).map_err(|_| EngineFault::ProgramEvaluation)?,
            object: None,
            other: None,
        });
    }
    if result == i64::from(sides) {
        plan.before.push(highest_natural(view, player, sides));
    }
    let (state, initial, events) = stage_prepared(view, object, cause, plan)?;
    let continuation = &mut evaluation.continuation.state;
    continuation
        .invalid_captures
        .remove(&vizier_rules::DIE_RESULT_CAPTURE);
    continuation.captures.insert(
        vizier_rules::DIE_RESULT_CAPTURE,
        EvaluationValue::Int(result),
    );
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

/// The events of one roll of several dice and what the roll gives.
pub(in crate::game) struct Roll {
    pub(in crate::game) events: Vec<MagicEventKind>,
    pub(in crate::game) total: i64,
    /// The lowest result that the roll keeps.
    low: i64,
    odd: usize,
    different: usize,
    /// How many kept dice show each of the faces 1 to 6.
    faces: [i64; 6],
}

/// Draw the faces of one roll.
pub(in crate::game) fn draw(
    view: &MagicEngine,
    player: PlayerId,
    sides: u32,
    dice: u16,
) -> Result<Roll, EngineFault> {
    let mut events = Vec::new();
    let mut rng = view.state.rng;
    let extra = if dice == 0 {
        0
    } else {
        extra_dice(view, player)?
    };
    let draws = u32::from(dice)
        .checked_add(extra)
        .ok_or(EngineFault::ProgramEvaluation)?;
    let mut results = Vec::new();
    for _ in 0..draws {
        let (index, after, outcome) =
            random_outcome::index(view.state.active_game_id(), rng, u64::from(sides))?;
        rng = after;
        let result = i64::try_from(index)
            .ok()
            .and_then(|index| index.checked_add(1))
            .ok_or(EngineFault::ProgramEvaluation)?;
        results.push(result);
        events.push(outcome);
    }
    results.sort_unstable();
    let ignored = usize::try_from(extra).map_err(|_| EngineFault::ProgramEvaluation)?;
    let kept = results.get(ignored..).unwrap_or_default();
    let total = kept
        .iter()
        .try_fold(0_i64, |total, result| total.checked_add(*result))
        .ok_or(EngineFault::ProgramEvaluation)?;
    let odd = kept.iter().filter(|result| *result % 2 != 0).count();
    let different = kept.iter().collect::<BTreeSet<_>>().len();
    let low = kept.first().copied().unwrap_or_default();
    // Work is one visit of each kept die.
    let mut faces = [0_i64; 6];
    for result in kept {
        let face = usize::try_from(*result - 1).ok();
        if let Some(count) = face.and_then(|face| faces.get_mut(face)) {
            *count += 1;
        }
    }
    // Each kept die has its result. An observer of the whole roll that reads
    // none triggers once for these events (rule 603.2c).
    for result in kept {
        events.push(MagicEventKind::KeywordActionPerformed {
            game: view.state.active_game_id(),
            player,
            action: PerformedKeywordAction::RollDie,
            amount: u64::try_from(*result).map_err(|_| EngineFault::ProgramEvaluation)?,
            object: None,
            other: None,
        });
        if *result == i64::from(sides) {
            events.push(highest_natural(view, player, sides));
        }
    }
    Ok(Roll {
        events,
        total,
        low,
        odd,
        different,
        faces,
    })
}

/// Roll several dice as one roll (rule 706). A permanent that adds a die
/// adds one draw to the whole roll, and the lowest results are ignored (rule
/// 706.6). The receipt is the total, the number of odd results and the number
/// of different results. A roll of no dice is no roll.
pub(super) fn several(
    view: &MagicEngine,
    object: ObjectId,
    evaluation: &mut ProgramEvaluation,
    cause: CauseRef,
    (player, sides, dice): (PlayerId, u32, u16),
) -> Result<Step, EngineFault> {
    let mut plan = resolution_prefix(view, object);
    let Roll {
        events: rolled,
        total,
        low,
        odd,
        different,
        faces,
    } = draw(view, player, sides, dice)?;
    plan.before.extend(rolled);
    let (state, initial, events) = stage_prepared(view, object, cause, plan)?;
    // Only some programs read the lowest result or the count of a face, and
    // a record holds no capture that its program does not declare.
    let declared: Vec<u16> = view
        .pack
        .catalog()
        .program(evaluation.program)
        .map(|program| program.captures.iter().map(|capture| capture.tag).collect())
        .unwrap_or_default();
    let continuation = &mut evaluation.continuation.state;
    for (tag, value) in [
        (vizier_rules::DIE_RESULT_CAPTURE, total),
        (vizier_rules::DIE_LOW_CAPTURE, low),
        (
            vizier_rules::DIE_ODD_CAPTURE,
            i64::try_from(odd).map_err(|_| EngineFault::ProgramEvaluation)?,
        ),
        (
            vizier_rules::DIE_DIFFERENT_CAPTURE,
            i64::try_from(different).map_err(|_| EngineFault::ProgramEvaluation)?,
        ),
    ]
    .into_iter()
    .chain(vizier_rules::DIE_FACE_CAPTURES.into_iter().zip(faces))
    {
        let optional =
            tag == vizier_rules::DIE_LOW_CAPTURE || vizier_rules::DIE_FACE_CAPTURES.contains(&tag);
        if optional && !declared.contains(&tag) {
            continue;
        }
        continuation.invalid_captures.remove(&tag);
        continuation
            .captures
            .insert(tag, EvaluationValue::Int(value));
    }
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

/// A die of `sides` sides showed its highest number (rule 706.2).
fn highest_natural(view: &MagicEngine, player: PlayerId, sides: u32) -> MagicEventKind {
    MagicEventKind::KeywordActionPerformed {
        game: view.state.active_game_id(),
        player,
        action: PerformedKeywordAction::RollHighestNatural,
        amount: u64::from(sides),
        object: None,
        other: None,
    }
}

/// The dice that the player's permanents add to one roll.
pub(in crate::game) fn extra_dice(
    view: &MagicEngine,
    player: PlayerId,
) -> Result<u32, EngineFault> {
    let query = view.rules_query();
    let mut extra = 0;
    for &source in query.battlefield_ability_sources(query.location(ZoneKind::Battlefield, None)) {
        if loss::source_has_restriction(query, source, player, &StaticRestriction::RollExtraDie)? {
            extra += 1;
        }
    }
    Ok(extra)
}

#[cfg(test)]
#[path = "resolution_evaluation_die_tests.rs"]
mod tests;
