//! Magic's active-source hook for the shared life-change procedure.
use super::{EngineFault, query::RulesQuery};
use crate::state::{MagicEventKind, ObjectRole, ZoneKind};
use vizier_content_magic::StaticRestriction;
use vizier_core::PlayerId;
use vizier_engine::life_change::{LifeChangeError, LifeChangeHooks};

pub(super) struct Hooks<'a>(pub(super) RulesQuery<'a>);
impl LifeChangeHooks for Hooks<'_> {
    type Player = PlayerId;
    type Error = EngineFault;

    fn gain_allowed(&self, _: &PlayerId) -> Result<bool, EngineFault> {
        let query = self.0;
        for source in query.objects_in(query.location(ZoneKind::Battlefield, None)) {
            let Some(object) = query.object(*source) else {
                continue;
            };
            let ObjectRole::Permanent(permanent) = &object.role else {
                continue;
            };
            if permanent.phased_out {
                continue;
            }
            let current = query
                .current_characteristics_shared(*source)
                .map_err(|_| EngineFault::Characteristics)?;
            if current
                .abilities
                .iter()
                .filter_map(|ability| query.pack.catalog().ability(*ability))
                .flat_map(|ability| query.pack.ability_static_restrictions(ability))
                .any(|(_, restriction)| restriction == &StaticRestriction::PlayersCantGainLife)
            {
                return Ok(false);
            }
        }
        Ok(true)
    }
}

pub(super) fn gain_allowed(query: RulesQuery<'_>, player: PlayerId) -> Result<bool, EngineFault> {
    Hooks(query).gain_allowed(&player)
}

pub(super) fn change(
    query: RulesQuery<'_>,
    player: PlayerId,
    before: vizier_core::CheckedI64,
    amount: i64,
) -> Result<Option<vizier_core::CheckedI64>, EngineFault> {
    if amount != 0
        && super::rule_query_effect::player_has_rule(
            query,
            player,
            super::rule_query_effect::PLAYER_LIFE_TOTAL_LOCKED,
        )
    {
        return Ok(None);
    }
    vizier_engine::life_change::change(&Hooks(query), &player, before.get(), amount)
        .map(|after| after.map(Into::into))
        .map_err(|error| match error {
            LifeChangeError::Hook(error) => error,
            LifeChangeError::Overflow => EngineFault::LifeOverflow,
        })
}

/// Guard raw event plans too (e.g. life-total setting). Used before replacement
/// selection, so a forbidden gain cannot turn into a draw instead.
pub(super) fn allowed(query: RulesQuery<'_>, event: &MagicEventKind) -> Result<bool, EngineFault> {
    if let MagicEventKind::LifeChanged {
        game,
        player,
        before,
        after,
    } = event
        && *game == query.address().game
        && after != before
    {
        if super::rule_query_effect::player_has_rule(
            query,
            *player,
            super::rule_query_effect::PLAYER_LIFE_TOTAL_LOCKED,
        ) {
            return Ok(false);
        }
        return if after > before {
            Hooks(query).gain_allowed(player)
        } else {
            Ok(true)
        };
    }
    Ok(true)
}

/// A boundary can temporarily have no active game while a child is retired.
/// Only a positive life change requires an active-game restriction query.
pub(super) fn allowed_at_boundary(
    state: &crate::state::MagicState,
    queries: super::query_environment::RulesEnvironment<'_>,
    event: &MagicEventKind,
) -> Result<bool, EngineFault> {
    if matches!(event, MagicEventKind::LifeChanged { before, after, .. } if after != before) {
        return allowed(queries.query(state), event);
    }
    Ok(true)
}
