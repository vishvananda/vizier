//! Magic's active-source hook for the shared life-change procedure.
use super::{EngineFault, query::RulesQuery};
use crate::state::MagicEventKind;
use vizier_core::PlayerId;
use vizier_engine::life_change::{LifeChangeError, LifeChangeHooks};

pub(super) struct Hooks<'a>(pub(super) RulesQuery<'a>);
impl LifeChangeHooks for Hooks<'_> {
    type Player = PlayerId;
    type Error = EngineFault;

    fn gain_allowed(&self, player: &PlayerId) -> Result<bool, EngineFault> {
        Ok(!super::prohibition::player_prohibited(
            self.0,
            *player,
            super::prohibition::PlayerAct::GainLife,
        )?)
    }
}

/// Whether a rule says that the player cannot lose life (rule 119.8).
pub(super) fn loss_prohibited(
    query: RulesQuery<'_>,
    player: PlayerId,
) -> Result<bool, EngineFault> {
    super::prohibition::player_prohibited(query, player, super::prohibition::PlayerAct::LoseLife)
}

/// Whether no amount of life but zero leaves the player, so none can be
/// paid (rules 119.4b and 119.8).
pub(super) fn payment_locked(query: RulesQuery<'_>, player: PlayerId) -> bool {
    super::rule_query_effect::player_has_rule(
        query,
        player,
        super::rule_query_effect::PLAYER_LIFE_TOTAL_LOCKED,
    ) || loss_prohibited(query, player).unwrap_or(true)
}

pub(super) fn gain_allowed(query: RulesQuery<'_>, player: PlayerId) -> Result<bool, EngineFault> {
    Hooks(query).gain_allowed(&player)
}

/// Whether an exchange can give the player this life total (rules 119.7,
/// 119.8 and 701.12a).
pub(super) fn may_become(
    query: RulesQuery<'_>,
    player: PlayerId,
    total: i64,
) -> Result<bool, EngineFault> {
    let Some(before) = query.player(player).map(|state| state.life.get()) else {
        return Ok(false);
    };
    if total == before {
        return Ok(true);
    }
    if super::rule_query_effect::player_has_rule(
        query,
        player,
        super::rule_query_effect::PLAYER_LIFE_TOTAL_LOCKED,
    ) {
        return Ok(false);
    }
    if total > before {
        gain_allowed(query, player)
    } else {
        loss_prohibited(query, player).map(|prohibited| !prohibited)
    }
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
    if amount < 0 && loss_prohibited(query, player)? {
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
            loss_prohibited(query, *player).map(|prohibited| !prohibited)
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
