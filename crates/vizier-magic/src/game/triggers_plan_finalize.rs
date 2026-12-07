//! Finish trigger mutations using the same mana coalescer as spell resolution.

use super::{MagicEngine, MagicEventKind, core_action_plan};
use crate::state::TurnMachineState;

pub(super) fn mutations(
    engine: &MagicEngine,
    after: TurnMachineState,
    mutations: &mut Vec<MagicEventKind>,
) {
    core_action_plan::coalesce_mana(mutations);
    let before = engine.active_flow().turn.clone();
    if before != after {
        mutations.push(MagicEventKind::TurnChanged {
            game: engine.state.active_game_id(),
            flow: engine.active_flow_id(),
            before,
            after,
        });
    }
}
