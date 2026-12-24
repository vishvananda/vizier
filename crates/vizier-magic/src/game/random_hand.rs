use super::{EngineFault, knowledge, query::RulesQuery, random_discard};
use crate::state::{MagicEventKind, RegionRandomSelectionEvent, RulesSource, ZoneKind};
use vizier_core::PlayerId;

pub(super) fn inspect_one<'a>(
    engine: impl Into<RulesQuery<'a>>,
    source: &RulesSource,
    viewer: PlayerId,
    player: PlayerId,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    let engine = engine.into();
    engine.player(player).ok_or(EngineFault::DrawPlayer)?;
    let hand = engine.location(ZoneKind::Hand, Some(player));
    let candidates = engine.objects_in(hand).to_vec();
    if candidates.is_empty() {
        return Ok(());
    }
    let rng_before = engine.rng_snapshot();
    let (selected, rng_after, draws) = random_discard::select(candidates.clone(), 1, rng_before)?;
    mutations.push(MagicEventKind::RegionRandomSelection(
        Box::new(RegionRandomSelectionEvent {
            game: engine.address().game,
            region: hand.region,
            candidates,
            selected: selected.clone(),
            rng_before,
            rng_after,
            draws,
        }),
    ));
    if let Some(mut event) = knowledge::objects_mutation(engine, source, viewer, &selected)? {
        knowledge::record_observation(&mut event, viewer, crate::state::CardObservation::Looked);
        mutations.push(MagicEventKind::CardsLookedAt {
            game: engine.address().game,
            player: viewer,
            count: 1,
        });
        mutations.push(event);
    }
    Ok(())
}
