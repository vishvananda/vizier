use vizier_core::PlayerId;
use vizier_rules::MAXIMUM_BOUNDED_ITEMS;

use super::{EngineFault, query::RulesQuery};
use crate::state::{MagicEventKind, ObjectRole, TargetRef, ZoneKind};

pub(super) fn tap_land_mutations<'a>(
    engine: impl Into<RulesQuery<'a>>,
    player: PlayerId,
    mana_ability_only: bool,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let engine = engine.into();
    engine.player(player).ok_or(EngineFault::SpellController)?;
    let battlefield = engine.objects_in(engine.location(ZoneKind::Battlefield, None));
    if battlefield.len() > usize::from(MAXIMUM_BOUNDED_ITEMS) {
        return Err(EngineFault::ProgramEvaluation);
    }
    let land_type = engine
        .pack
        .land_type()
        .ok_or(EngineFault::Characteristics)?;
    let mut mutations = Vec::new();
    for object in battlefield {
        if !matches!(engine.object(*object).map(|object| &object.role),
            Some(ObjectRole::Permanent(permanent)) if !permanent.phased_out)
        {
            continue;
        }
        let current = engine
            .current_characteristics(*object)
            .map_err(|_| EngineFault::Characteristics)?;
        if current.controller != Some(player)
            || !current.type_line.card_types.contains(&land_type)
            || (mana_ability_only
                && engine
                    .effective_mana_ability_definitions(*object)
                    .is_empty())
        {
            continue;
        }
        super::trigger_tapped::push_mutation(
            engine,
            None,
            &TargetRef::Object(*object),
            true,
            Some(player),
            &mut mutations,
        )?;
    }
    Ok(mutations)
}

pub(super) fn empty_mana_pool_mutation<'a>(
    engine: impl Into<RulesQuery<'a>>,
    player: PlayerId,
) -> Result<Option<MagicEventKind>, EngineFault> {
    let engine = engine.into();
    let player_state = engine.player(player).ok_or(EngineFault::SpellController)?;
    Ok(
        (!player_state.mana.is_empty()).then(|| MagicEventKind::ManaChanged {
            game: engine.address().game,
            player,
            before: player_state.mana.clone(),
            after: Vec::new(),
        }),
    )
}
