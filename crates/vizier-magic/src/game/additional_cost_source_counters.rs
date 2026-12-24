//! Bind the shared numeric counter-cost planner to an activation's live source.
use super::super::{in_flight::InFlightSubject, source_counter};
use super::{
    AdditionalCostDefinition, MagicEngine, MagicEventKind, ObjectReference, PlayerId, StackChoices,
    ZoneKind,
};
use vizier_content_magic::CounterKind;
use vizier_core::ObjectId;
use vizier_engine::counter_cost::{CounterCostRules, plan_quantities};

struct Rules<'a> {
    engine: &'a MagicEngine,
    player: PlayerId,
    counter: CounterKind,
    prior: &'a [MagicEventKind],
}
impl CounterCostRules for Rules<'_> {
    type Choice = ObjectId;
    type Object = ObjectId;
    fn available(&self, object: &ObjectId) -> Option<(ObjectId, u64)> {
        let state = self.engine.state.objects().get(*object)?;
        if state.location != self.engine.location(ZoneKind::Battlefield, None)
            || self.engine.controller(*object) != Some(self.player)
            || self.engine.selected_mana_activation_disposes(*object)
        {
            return None;
        }
        let kind = source_counter::kind_id(self.counter);
        if !super::super::forbidden_change::can_remove(self.engine.rules_query(), *object, kind) {
            return None;
        }
        let current = source_counter::target_count(
            self.engine.rules_query(),
            &crate::state::TargetRef::Object(*object),
            self.counter.runtime_tag(),
        )?;
        let available = self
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
        Some((*object, u64::try_from(available).ok()?))
    }
}

pub(super) fn maximum(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    counter: CounterKind,
) -> Option<i64> {
    let InFlightSubject::ActivatedAbility(activation) = subject else {
        return None;
    };
    let (_, available) = Rules {
        engine,
        player,
        counter,
        prior: &[],
    }
    .available(&activation.source)?;
    i64::try_from(available).ok()
}

pub(super) fn plan(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    cost: &AdditionalCostDefinition,
    choices: &StackChoices,
    prior: &[MagicEventKind],
) -> Option<Vec<MagicEventKind>> {
    let InFlightSubject::ActivatedAbility(activation) = subject else {
        return None;
    };
    if let AdditionalCostDefinition::PutSourceCounters { counter, count } = cost {
        let source = engine.state.objects().get(activation.source)?;
        if source.location != engine.location(ZoneKind::Battlefield, None)
            || engine.controller(activation.source) != Some(player)
            || !super::super::forbidden_change::can_receive(
                engine.rules_query(),
                activation.source,
                source_counter::kind_id(*counter),
            )
        {
            return None;
        }
        let mut events = prior.to_vec();
        let start = events.len();
        source_counter::change(
            engine,
            &ObjectReference::Live(activation.source),
            counter.runtime_tag(),
            i64::from(*count),
            &mut events,
        )
        .ok()?;
        return Some(events.into_iter().skip(start).collect());
    }
    let AdditionalCostDefinition::RemoveSourceCounters { counter, count } = cost else {
        return None;
    };
    let amount = u64::try_from(super::evaluate_number(count, choices)?).ok()?;
    let rules = Rules {
        engine,
        player,
        counter: *counter,
        prior,
    };
    let payments = plan_quantities(&rules, [(&activation.source, amount)], amount, amount)?;
    let mut events = prior.to_vec();
    let start = events.len();
    for (object, count) in payments {
        source_counter::change(
            engine,
            &ObjectReference::Live(object),
            counter.runtime_tag(),
            -i64::try_from(count).ok()?,
            &mut events,
        )
        .ok()?;
    }
    Some(events.into_iter().skip(start).collect())
}

/// Both numeric source payments and selected counter payments use the shared exact planner.
pub(super) fn append(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    cost: &AdditionalCostDefinition,
    choices: &StackChoices,
    prior: &[MagicEventKind],
    mutations: &mut Vec<MagicEventKind>,
) -> Option<()> {
    if let AdditionalCostDefinition::RemoveSourceCounters { .. }
    | AdditionalCostDefinition::PutSourceCounters { .. } = cost
    {
        mutations.extend(plan(engine, player, subject, cost, choices, prior)?);
    } else {
        let count =
            super::additional_cost_object_choice_count(std::slice::from_ref(cost), choices, 0)?;
        let objects = &choices.ordered_objects[..count.min(choices.ordered_objects.len())];
        super::counter_removal::append(engine, player, cost, objects, prior, mutations)?;
    }
    Some(())
}
