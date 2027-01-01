use vizier_core::{DeterministicRng, ObjectId, PlayerId, RngDraw};

use super::EngineFault;
use crate::state::{LibraryShuffle, MagicEventKind, MagicState, RegionShuffleEvent, ZoneKind};

pub(super) fn library_event(
    state: &MagicState,
    player: PlayerId,
) -> Result<MagicEventKind, EngineFault> {
    library_event_excluding(state, &LibraryShuffle::whole(player))
}

pub(super) fn library_event_excluding(
    state: &MagicState,
    shuffle: &LibraryShuffle,
) -> Result<MagicEventKind, EngineFault> {
    let library = super::query::location(state, ZoneKind::Library, Some(shuffle.player));
    region_event(state, library.region, &shuffle.excluded)
}

/// A graveyard has a public order (404.1–2). Use the same replay-checked
/// permutation as a library, with no held-aside cards or library action.
pub(super) fn graveyard_event(
    engine: &super::MagicEngine,
    player: PlayerId,
) -> Result<MagicEventKind, EngineFault> {
    let graveyard = engine
        .rules_query()
        .optional_location(ZoneKind::Graveyard, Some(player))
        .ok_or(EngineFault::ProgramEvaluation)?;
    engine
        .query_environment()
        .require_complete_region(&engine.state, graveyard)?;
    region_event(&engine.state, graveyard.region, &[])
}

fn region_event(
    state: &MagicState,
    id: crate::state::RegionId,
    exclusions: &[ObjectId],
) -> Result<MagicEventKind, EngineFault> {
    let region = super::query::active_game(state)
        .regions
        .get(id)
        .ok_or(EngineFault::ProgramEvaluation)?;
    let before = region.loose_objects.clone();
    let mut requested = exclusions.to_vec();
    requested.sort_unstable();
    let mut excluded = Vec::new();
    if !requested.is_empty() {
        excluded.extend(
            before
                .iter()
                .copied()
                .filter(|object| requested.binary_search(object).is_ok()),
        );
        excluded.sort_unstable();
    }
    let mut rng = DeterministicRng::from_snapshot(state.rng);
    let rng_before = rng.snapshot();
    let (after, draws) = shuffled_objects(&before, &excluded, &mut rng)?;
    let after_identity_epoch = region
        .identity_epoch
        .checked_add(1)
        .ok_or(EngineFault::ProgramEvaluation)?;
    Ok(MagicEventKind::RegionShuffled(Box::new(
        RegionShuffleEvent {
            game: state.active_game_id(),
            region: id,
            before: before.to_vec(),
            after,
            excluded,
            before_identity_epoch: region.identity_epoch,
            after_identity_epoch,
            rng_before,
            rng_after: rng.snapshot(),
            draws,
        },
    )))
}

pub(super) fn shuffled_objects(
    before: &[ObjectId],
    excluded: &[ObjectId],
    rng: &mut DeterministicRng,
) -> Result<(Vec<ObjectId>, Vec<RngDraw>), EngineFault> {
    let mut after = before.to_vec();
    let mut draws = Vec::with_capacity(before.len().saturating_sub(excluded.len() + 1));
    crate::state::region_shuffle::permute(&mut after, excluded, rng, |draw| {
        draws.push(draw);
        Some(())
    })
    .ok_or(EngineFault::ProgramEvaluation)?;
    Ok((after, draws))
}
