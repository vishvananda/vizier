//! Energy is a repeatable casting cost, paid atomically with the spell's costs.
use super::{CastingCost, InFlightSubject, MagicEngine};
use crate::state::{MagicEventKind, StackChoices, TargetRef};
use vizier_core::PlayerId;
use vizier_engine::counter_cost::{CounterCostRules, plan_quantities};

struct Rules<'a> {
    engine: &'a MagicEngine,
    player: PlayerId,
    prior: &'a [MagicEventKind],
}

impl CounterCostRules for Rules<'_> {
    type Choice = PlayerId;
    type Object = PlayerId;

    fn available(&self, player: &PlayerId) -> Option<(PlayerId, u64)> {
        if *player != self.player {
            return None;
        }
        let kind = super::super::counter_kind::ENERGY_COUNTER;
        let current = self
            .engine
            .player(*player)?
            .counters
            .get(&kind)
            .copied()
            .unwrap_or(vizier_core::CheckedI64::ZERO)
            .get();
        let available = self
            .prior
            .iter()
            .rev()
            .find_map(|event| {
                if let MagicEventKind::PlayerCounterChanged {
                    game,
                    player: changed,
                    kind: counter,
                    after,
                    ..
                } = event
                    && *game == self.engine.state.active_game_id()
                    && changed == player
                    && *counter == kind
                {
                    Some(after.get())
                } else {
                    None
                }
            })
            .unwrap_or(current);
        Some((*player, u64::try_from(available).ok()?))
    }
}

pub(in crate::game) fn plan(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    choices: &StackChoices,
    prior: &[MagicEventKind],
) -> Option<Vec<MagicEventKind>> {
    let mut quantities = Vec::new();
    for (id, count) in &choices.replicate_payments {
        if *count == 0 || *count > u32::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS) {
            return None;
        }
        if let CastingCost::Energy(each) = super::cost(engine, subject, *id)? {
            if each == 0 {
                return None;
            }
            quantities.push((&player, u64::from(each).checked_mul(u64::from(*count))?));
        }
    }
    let payments = plan_quantities(
        &Rules {
            engine,
            player,
            prior,
        },
        quantities,
        0,
        u64::MAX,
    )?;
    let mut events = prior.to_vec();
    let start = events.len();
    for (payer, amount) in payments {
        super::super::source_counter::change_target(
            engine,
            &TargetRef::Player(payer),
            vizier_content_magic::CounterKind::Energy.runtime_tag(),
            -i64::try_from(amount).ok()?,
            &mut events,
        )
        .ok()?;
    }
    Some(events.into_iter().skip(start).collect())
}

#[cfg(test)]
#[path = "replicate_energy_tests.rs"]
pub(in crate::game) mod tests;
