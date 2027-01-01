//! Canonical resource proposal with an explicit mana lifetime.
use super::EngineFault;
use super::query::RulesQuery;
use crate::state::{MagicEventKind, ObjectReference};
use vizier_core::PlayerId;

pub(super) fn mutation<'a>(
    engine: impl Into<RulesQuery<'a>>,
    source: ObjectReference,
    player: PlayerId,
    kind: crate::state::ManaKind,
    amount: u32,
    restrictions: &[vizier_content_magic::ManaSpendRestrictionDefinition],
    expires: crate::state::ManaExpiry,
) -> Result<MagicEventKind, EngineFault> {
    let engine = engine.into();
    let before = engine
        .player(player)
        .map(|state| state.mana.clone())
        .ok_or(EngineFault::SpellController)?;
    let mut after = before.clone();
    let (restrictions, riders) =
        super::mana_unit_restrictions::for_units(engine, &source, restrictions)
            .ok_or(EngineFault::AbilityDefinition)?;
    let snow = engine.source_is_snow(&source)?;
    let added = crate::state::ManaUnit {
        kind,
        amount: i64::from(amount).into(),
        source,
        produced_by: engine.next_event(),
        restrictions,
        riders,
        snow,
        cast_only: None,
        expires,
    };
    let rewards = super::mana_activation_triggers::resolution_rewards(engine, player, &added)?;
    after.push(added);
    after.extend(rewards);
    Ok(MagicEventKind::ManaChanged {
        game: engine.address().game,
        player,
        before,
        after,
    })
}
