//! Commit a roll of the planar die before the next instruction (rules 901.9
//! and 608.2c). The face is a public random outcome that replay checks.
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_core::{ObjectId, PlayerId};

use super::{Step, resolution_prefix, stage_prepared};
use crate::game::{EngineFault, MagicEngine, planar_die, random_outcome};
use crate::state::CauseRef;

pub(super) fn step(
    view: &MagicEngine,
    object: ObjectId,
    cause: CauseRef,
    player: PlayerId,
) -> Result<Step, EngineFault> {
    let mut plan = resolution_prefix(view, object);
    let (index, _, outcome) =
        random_outcome::index(view.state.active_game_id(), view.state.rng, 6)?;
    plan.before.push(outcome);
    plan.before.extend(planar_die::roll_events(
        view.rules_query(),
        player,
        planar_die::face(index),
    ));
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
