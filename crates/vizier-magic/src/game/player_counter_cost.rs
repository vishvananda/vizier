//! Shared exact player-counter payment planning, including prior mutations.
use super::query::RulesQuery;
use crate::state::{MagicEventKind, TargetRef};
use vizier_core::PlayerId;
use vizier_engine::counter_cost::{CounterCostRules, plan_quantities};

struct Rules<'a> {
    engine: RulesQuery<'a>,
    player: PlayerId,
    counter: vizier_content_magic::CounterKind,
    prior: &'a [MagicEventKind],
}

impl CounterCostRules for Rules<'_> {
    type Choice = PlayerId;
    type Object = PlayerId;

    fn available(&self, player: &PlayerId) -> Option<(PlayerId, u64)> {
        if *player != self.player {
            return None;
        }
        let kind = super::source_counter::kind_id(self.counter);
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
                    && *game == self.engine.address().game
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

pub(super) fn plan<'a>(
    engine: impl Into<RulesQuery<'a>>,
    player: PlayerId,
    counter: vizier_content_magic::CounterKind,
    amounts: &[u64],
    prior: &[MagicEventKind],
) -> Option<Vec<MagicEventKind>> {
    let engine = engine.into();
    let payments = plan_quantities(
        &Rules {
            engine,
            player,
            counter,
            prior,
        },
        amounts.iter().map(|amount| (&player, *amount)),
        0,
        u64::MAX,
    )?;
    let mut events = prior.to_vec();
    let start = events.len();
    for (payer, amount) in payments {
        super::source_counter::change_target(
            engine,
            &TargetRef::Player(payer),
            counter.runtime_tag(),
            -i64::try_from(amount).ok()?,
            &mut events,
        )
        .ok()?;
    }
    Some(events.into_iter().skip(start).collect())
}
