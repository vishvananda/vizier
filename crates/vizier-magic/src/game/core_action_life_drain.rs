//! Magic's opponent selection and life-event hooks for the shared drain owner.
use vizier_core::PlayerId;
use vizier_engine::life_drain::{LifeDrainError, LifeDrainHooks, drain_life};

use super::{EngineFault, query::RulesQuery};
use crate::state::MagicEventKind;

struct Hooks<'a, 'b> {
    query: RulesQuery<'a>,
    events: &'b mut Vec<MagicEventKind>,
}

impl LifeDrainHooks for Hooks<'_, '_> {
    type Player = PlayerId;
    type Error = EngineFault;

    fn lose_life(&mut self, player: &PlayerId, amount: i64) -> Result<i64, EngineFault> {
        let Some(event) =
            super::trigger_life::change_after(self.query, self.events.iter(), *player, -amount)?
        else {
            return Ok(0);
        };
        let lost = match &event {
            MagicEventKind::LifeChanged { before, after, .. } => before
                .checked_sub(*after)
                .map_err(|_| EngineFault::LifeOverflow)?
                .get(),
            _ => return Err(EngineFault::InvalidResolutionEffect),
        };
        self.events.push(event);
        // The staging of the event changes the loss (rule 614.1a). The
        // drain reads the life that is lost in the end.
        super::counted_replacement::life_lost(self.query, *player, lost)
    }

    fn gain_life(&mut self, player: &PlayerId, amount: i64) -> Result<(), EngineFault> {
        super::trigger_effect::push_life_change(self.query, self.events, *player, amount)
    }
}

pub(super) fn plan(
    query: RulesQuery<'_>,
    players: &[PlayerId],
    controller: PlayerId,
    amount: i64,
    events: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    let opponents = players.iter().copied().filter(|player| {
        query.player_is_playing(*player) && query.players_are_opponents(controller, *player)
    });
    drain_life(&mut Hooks { query, events }, opponents, &controller, amount)
        .map(|_| ())
        .map_err(|error| match error {
            LifeDrainError::Hook(error) => error,
            LifeDrainError::InvalidAmount => EngineFault::InvalidResolutionEffect,
            LifeDrainError::Overflow => EngineFault::LifeOverflow,
        })
}

#[cfg(test)]
#[path = "core_action_life_drain_tests.rs"]
pub(crate) mod tests;
