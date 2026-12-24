//! A selection that chance makes: the game draws from a finite set with its
//! recorded randomness, and no player decides.
//!
//! Each draw is one recorded outcome of the match's one random source, so a
//! replay checks it. The outcomes name no object; only the program holds the
//! drawn objects, and a later move shows them as far as its zones do.
//! Fewer objects than the count takes all of them, and no object draws
//! nothing (rule 609.3). Work: linear in the candidates for each draw.
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_core::{ObjectId, RngSnapshot};

use super::super::{Step, resolution_prefix, stage_prepared};
use super::{store_selection, validate_instruction};
use crate::game::{EngineFault, MagicEngine, random_outcome};
use crate::state::{
    CauseRef, GameInstanceId, MagicEventKind, ObjectSelectionInstruction, ProgramEvaluation,
};

pub(super) fn step(
    view: &MagicEngine,
    object: ObjectId,
    evaluation: &mut ProgramEvaluation,
    cause: CauseRef,
    request: &ObjectSelectionInstruction,
) -> Result<Step, EngineFault> {
    validate_instruction(view, request)?;
    let mut plan = resolution_prefix(view, object);
    let selected = draw(
        view.rules_query().address().game,
        view.rules_query().rng_snapshot(),
        request.candidates.clone(),
        usize::from(request.count),
        &mut plan.before,
    )?;
    store_selection(evaluation, &selected);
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

/// Draw up to `count` of the candidates, with one recorded event for each.
fn draw(
    game: GameInstanceId,
    mut rng: RngSnapshot,
    mut remaining: Vec<ObjectId>,
    count: usize,
    events: &mut Vec<MagicEventKind>,
) -> Result<Vec<ObjectId>, EngineFault> {
    let count = count.min(remaining.len());
    let mut selected = Vec::with_capacity(count);
    for _ in 0..count {
        let domain = u64::try_from(remaining.len()).map_err(|_| EngineFault::ProgramEvaluation)?;
        let (index, after, event) = random_outcome::index(game, rng, domain)?;
        let index = usize::try_from(index).map_err(|_| EngineFault::ProgramEvaluation)?;
        selected.push(remaining.swap_remove(index));
        events.push(event);
        rng = after;
    }
    Ok(selected)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_draw_from_a_thousand_candidates_takes_each_at_most_once() {
        let candidates = (1..=1_000)
            .map(|slot| ObjectId::from_parts(slot, 1))
            .collect::<Vec<_>>();
        let rng = vizier_core::DeterministicRng::new(vizier_core::MatchId([1; 16]), [7; 32], 0);
        let mut events = Vec::new();
        let drawn = draw(
            GameInstanceId::from_index(0),
            rng.snapshot(),
            candidates.clone(),
            1_000,
            &mut events,
        )
        .unwrap();
        assert_eq!(events.len(), 1_000);
        let distinct = drawn.iter().collect::<std::collections::BTreeSet<_>>();
        assert_eq!(distinct.len(), candidates.len());
    }
}
