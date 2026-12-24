use vizier_core::{DeterministicRng, RngSnapshot};

use super::{EngineFault, MagicEngine};
use crate::state::{GameInstanceId, MagicEventKind, RandomOutcomeEvent};

pub(super) fn binary(
    engine: &MagicEngine,
    rng_before: RngSnapshot,
) -> Result<(bool, RngSnapshot, MagicEventKind), EngineFault> {
    let (result, after, event) = index(engine.state.active_game_id(), rng_before, 2)?;
    Ok((result == 1, after, event))
}

pub(super) fn index(
    game: GameInstanceId,
    rng_before: RngSnapshot,
    domain: u64,
) -> Result<(u64, RngSnapshot, MagicEventKind), EngineFault> {
    let mut rng = DeterministicRng::from_snapshot(rng_before);
    let draw = rng
        .uniform_index(domain)
        .map_err(|_| EngineFault::ProgramEvaluation)?;
    let rng_after = rng.snapshot();
    Ok((
        draw.result,
        rng_after,
        MagicEventKind::RandomOutcome(Box::new(RandomOutcomeEvent {
            game,
            rng_before,
            rng_after,
            draw,
        })),
    ))
}
