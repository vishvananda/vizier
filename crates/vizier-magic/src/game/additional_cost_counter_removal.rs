//! Magic eligibility and mutation hooks for the shared exact counter-cost planner.
use super::super::source_counter;
use super::{
    AdditionalCostDefinition, MagicEngine, MagicEventKind, ObjectReference, PlayerId, StackChoices,
    ZoneKind,
};
use crate::state::TargetRef;
use vizier_core::ObjectId;
use vizier_engine::counter_cost::{CounterCostRules, plan};

struct Rules<'a> {
    engine: &'a MagicEngine,
    player: PlayerId,
    cost: &'a AdditionalCostDefinition,
    prior: &'a [MagicEventKind],
}

impl CounterCostRules for Rules<'_> {
    type Choice = ObjectReference;
    type Object = ObjectId;

    fn available(&self, choice: &ObjectReference) -> Option<(ObjectId, u64)> {
        let ObjectReference::Live(object) = choice else {
            return None;
        };
        let AdditionalCostDefinition::RemoveCounters {
            predicate, counter, ..
        } = self.cost
        else {
            return None;
        };
        let target = TargetRef::Object(*object);
        let state = self.engine.state.objects().get(*object)?;
        if state.location != self.engine.location(ZoneKind::Battlefield, None)
            || self.engine.controller(*object) != Some(self.player)
            || !super::super::query::predicate_matches(
                self.engine,
                predicate,
                self.player,
                None,
                &target,
            )
            || self.engine.selected_mana_activation_disposes(*object)
        {
            return None;
        }
        let current = source_counter::target_count(
            self.engine.rules_query(),
            &target,
            counter.runtime_tag(),
        )?;
        let kind = source_counter::kind_id(*counter);
        let current = self
            .prior
            .iter()
            .rev()
            .find_map(|event| match event {
                MagicEventKind::ObjectCounterChanged {
                    object: changed,
                    kind: changed_kind,
                    after,
                    ..
                } if changed == object && *changed_kind == kind => Some(after.get()),
                _ => None,
            })
            .unwrap_or(current);
        Some((*object, u64::try_from(current).ok()?))
    }
}

pub(super) fn objects(
    engine: &MagicEngine,
    player: PlayerId,
    cost: &AdditionalCostDefinition,
    choices: &StackChoices,
) -> Vec<ObjectId> {
    let rules = Rules {
        engine,
        player,
        cost,
        prior: &[],
    };
    vizier_engine::counter_cost::candidates(
        &rules,
        &battlefield_choices(engine),
        &choices.ordered_objects,
    )
}

pub(super) fn maximum(
    engine: &MagicEngine,
    player: PlayerId,
    cost: &AdditionalCostDefinition,
) -> Option<i64> {
    let rules = Rules {
        engine,
        player,
        cost,
        prior: &[],
    };
    vizier_engine::counter_cost::capacity(&rules, &battlefield_choices(engine), i64::MAX)
}

pub(super) fn has_capacity(
    engine: &MagicEngine,
    player: PlayerId,
    cost: &AdditionalCostDefinition,
    choices: &StackChoices,
) -> bool {
    let AdditionalCostDefinition::RemoveCounters { minimum, .. } = cost else {
        return false;
    };
    let Some(count) = choices
        .variables
        .get(&crate::state::VariableId(0))
        .map(|count| count.get())
    else {
        return false;
    };
    if count < i64::from(*minimum)
        || maximum(engine, player, cost).is_none_or(|maximum| count > maximum)
    {
        return false;
    }
    let Ok(count) = usize::try_from(count) else {
        return false;
    };
    let selected = &choices.ordered_objects[..choices.ordered_objects.len().min(count)];
    plan(
        &Rules {
            engine,
            player,
            cost,
            prior: &[],
        },
        selected,
        0,
        count,
    )
    .is_some()
}

pub(super) fn satisfied(
    engine: &MagicEngine,
    player: PlayerId,
    cost: &AdditionalCostDefinition,
    choices: &StackChoices,
) -> bool {
    let AdditionalCostDefinition::RemoveCounters { minimum, .. } = cost else {
        return false;
    };
    plan(
        &Rules {
            engine,
            player,
            cost,
            prior: &[],
        },
        &choices.ordered_objects,
        *minimum,
        usize::MAX,
    )
    .is_some()
}

pub(super) fn append(
    engine: &MagicEngine,
    player: PlayerId,
    cost: &AdditionalCostDefinition,
    objects: &[ObjectReference],
    prior: &[MagicEventKind],
    mutations: &mut Vec<MagicEventKind>,
) -> Option<()> {
    let AdditionalCostDefinition::RemoveCounters { counter, .. } = cost else {
        return None;
    };
    let grouped = plan(
        &Rules {
            engine,
            player,
            cost,
            prior,
        },
        objects,
        0,
        usize::MAX,
    )?;
    let mut pending = prior.to_vec();
    let start = pending.len();
    for (object, amount) in grouped {
        source_counter::change(
            engine,
            &ObjectReference::Live(object),
            counter.runtime_tag(),
            -i64::try_from(amount).ok()?,
            &mut pending,
        )
        .ok()?;
    }
    mutations.extend(pending.into_iter().skip(start));
    Some(())
}

fn battlefield_choices(engine: &MagicEngine) -> Vec<ObjectReference> {
    engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .map(ObjectReference::Live)
        .collect()
}
