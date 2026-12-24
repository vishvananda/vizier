//! Counters of any kind as a cost (CR 118.3, 601.2h): "remove a counter from
//! a creature you control" and "remove two counters from this creature". The
//! payer names each counter as a permanent and a kind. One pass over the
//! battlefield and over the counter kinds of its permanents finds the choices.
use super::super::source_counter;
use super::{AdditionalCostDefinition, MagicEngine, MagicEventKind, ObjectReference, PlayerId};
use crate::game::in_flight::InFlightSubject;
use crate::state::{CounterKindId, CounterPick, ZoneKind};
use vizier_content_magic::TargetPredicate;
use vizier_engine::counter_cost::{CounterCostRules, plan};

struct Rules<'a> {
    engine: &'a MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    predicate: &'a TargetPredicate,
    prior: &'a [MagicEventKind],
}

impl Rules<'_> {
    fn permanent(&self, object: vizier_core::ObjectId) -> bool {
        self.engine.controlled_cost_object_matches(
            self.player,
            self.subject,
            self.predicate,
            object,
        ) && !self.engine.selected_mana_activation_disposes(object)
    }

    fn count(&self, pick: CounterPick) -> Option<u64> {
        let current = self
            .engine
            .state
            .objects()
            .get(pick.object)?
            .counters
            .get(&pick.kind)
            .map_or(0, |count| count.get());
        let current = self
            .prior
            .iter()
            .rev()
            .find_map(|event| match event {
                MagicEventKind::ObjectCounterChanged {
                    object,
                    kind,
                    after,
                    ..
                } if *object == pick.object && *kind == pick.kind => Some(after.get()),
                _ => None,
            })
            .unwrap_or(current);
        u64::try_from(current).ok()
    }

    /// Every permanent and kind that has a counter to give, in battlefield
    /// and then kind order.
    fn stock(&self) -> Vec<(CounterPick, u64)> {
        let mut stock = Vec::new();
        for &object in self
            .engine
            .objects_in(self.engine.location(ZoneKind::Battlefield, None))
        {
            if !self.permanent(object) {
                continue;
            }
            let Some(state) = self.engine.state.objects().get(object) else {
                continue;
            };
            let kinds = state
                .counters
                .keys()
                .copied()
                .collect::<Vec<CounterKindId>>();
            for kind in kinds {
                let pick = CounterPick { object, kind };
                if let Some(count) = self.count(pick)
                    && count > 0
                {
                    stock.push((pick, count));
                }
            }
        }
        stock
    }
}

impl CounterCostRules for Rules<'_> {
    type Choice = CounterPick;
    type Object = CounterPick;

    fn available(&self, pick: &CounterPick) -> Option<(CounterPick, u64)> {
        if !self.permanent(pick.object)
            || !super::super::forbidden_change::can_remove(
                self.engine.rules_query(),
                pick.object,
                pick.kind,
            )
        {
            return None;
        }
        Some((*pick, self.count(*pick)?))
    }
}

fn rules<'a>(
    engine: &'a MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    cost: &'a AdditionalCostDefinition,
    prior: &'a [MagicEventKind],
) -> Option<(Rules<'a>, u16)> {
    let AdditionalCostDefinition::RemoveAnyCounters { predicate, count } = cost else {
        return None;
    };
    Some((
        Rules {
            engine,
            player,
            subject,
            predicate,
            prior,
        },
        *count,
    ))
}

/// The counters that the payer can name next, after `picks`.
pub(super) fn offers(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    cost: &AdditionalCostDefinition,
    picks: &[CounterPick],
) -> Vec<CounterPick> {
    let Some((rules, count)) = rules(engine, player, subject, cost, &[]) else {
        return Vec::new();
    };
    if picks.len() >= usize::from(count) {
        return Vec::new();
    }
    let Some(spent) = plan(&rules, picks, 0, usize::from(count)) else {
        return Vec::new();
    };
    let spent = spent
        .into_iter()
        .collect::<std::collections::BTreeMap<_, _>>();
    rules
        .stock()
        .into_iter()
        .filter(|(pick, available)| spent.get(pick).copied().unwrap_or(0) < *available)
        .map(|(pick, _)| pick)
        .collect()
}

/// Whether the payer controls enough counters after `picks`.
pub(super) fn has_capacity(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    cost: &AdditionalCostDefinition,
    picks: &[CounterPick],
) -> bool {
    let Some((rules, count)) = rules(engine, player, subject, cost, &[]) else {
        return false;
    };
    plan(&rules, picks, 0, usize::from(count)).is_some()
        && rules
            .stock()
            .into_iter()
            .try_fold(0u64, |total, (_, available)| total.checked_add(available))
            .is_none_or(|total| total >= u64::from(count))
}

/// The picks that the rules leave no choice about: every counter must go, or
/// one permanent has one kind of counter. Empty when the payer has a choice.
pub(super) fn forced(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    cost: &AdditionalCostDefinition,
    picks: &[CounterPick],
) -> Vec<CounterPick> {
    let Some((rules, count)) = rules(engine, player, subject, cost, &[]) else {
        return Vec::new();
    };
    let Some(remaining) = usize::from(count)
        .checked_sub(picks.len())
        .filter(|remaining| *remaining > 0)
    else {
        return Vec::new();
    };
    let Some(spent) = plan(&rules, picks, 0, usize::from(count)) else {
        return Vec::new();
    };
    let spent = spent
        .into_iter()
        .collect::<std::collections::BTreeMap<_, _>>();
    let left = rules
        .stock()
        .into_iter()
        .filter_map(|(pick, available)| {
            let left = available.checked_sub(spent.get(&pick).copied().unwrap_or(0))?;
            (left > 0).then_some((pick, left))
        })
        .collect::<Vec<_>>();
    let needed = u64::try_from(remaining).unwrap_or(u64::MAX);
    let total = left.iter().fold(0u64, |total, (_, available)| {
        total.saturating_add(*available)
    });
    if total < needed || (total > needed && left.len() != 1) {
        return Vec::new();
    }
    let mut forced = Vec::with_capacity(remaining);
    for (pick, available) in left {
        let take = usize::try_from(available)
            .unwrap_or(usize::MAX)
            .min(remaining - forced.len());
        forced.extend(std::iter::repeat_n(pick, take));
    }
    forced
}

pub(super) fn satisfied(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    cost: &AdditionalCostDefinition,
    picks: &[CounterPick],
) -> bool {
    rules(engine, player, subject, cost, &[])
        .is_some_and(|(rules, count)| plan(&rules, picks, count, usize::from(count)).is_some())
}

/// The counter changes of the named picks (CR 122.1).
pub(super) fn append(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    cost: &AdditionalCostDefinition,
    picks: &[CounterPick],
    prior: &[MagicEventKind],
    mutations: &mut Vec<MagicEventKind>,
) -> Option<()> {
    let (rules, count) = rules(engine, player, subject, cost, prior)?;
    let grouped = plan(&rules, picks, count, usize::from(count))?;
    let mut pending = prior.to_vec();
    let start = pending.len();
    for (pick, amount) in grouped {
        source_counter::change_kind(
            engine.rules_query(),
            &ObjectReference::Live(pick.object),
            pick.kind,
            -i64::try_from(amount).ok()?,
            &mut pending,
        )
        .ok()?;
    }
    mutations.extend(pending.into_iter().skip(start));
    Some(())
}
