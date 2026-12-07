//! Bind the two announced incarnations before selecting a counter during resolution.

use oracle_ir_grammar::model::ir;

use super::{Lowered, activation, activation_costs};
use crate::{
    EffectSpec, PermanentType, TargetSpecPredicate,
    ability_spec::{activated_effects, one},
};

pub(super) fn activated(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    operation: &ir::Operation,
) -> Option<Lowered> {
    let ir::Operation::MoveCounters {
        actor: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        from: ir::ObjectSet::One(from),
        to: ir::ObjectSet::One(to),
        kind: None,
        amount: ir::MovedCounters::One,
    } = operation
    else {
        return None;
    };
    let [donor, recipient] = announcement.targets.as_slice() else {
        return None;
    };
    if announcement.modes.is_some()
        || !permanent_target(donor, 0)
        || !permanent_target(recipient, 1)
        || !target_ref(from, 0)
        || !target_ref(to, 1)
    {
        return None;
    }

    let distinct = |filter: &ir::ObjectFilter| {
        matches!(filter, ir::ObjectFilter::Not(exclusion)
            if matches!(exclusion.as_ref(), ir::ObjectFilter::SameObject(referenced) if target_ref(referenced, 0)))
    };
    let creature = |filter: &ir::ObjectFilter| {
        matches!(
            filter,
            ir::ObjectFilter::CardType(oracle_ir_grammar::model::mtg_types::CardType::Creature)
        )
    };
    let (donor, recipient) = match (&donor.filter, &recipient.filter) {
        (
            ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController)),
            filter,
        ) if distinct(filter) => (
            activation_costs::controlled_permanent(),
            TargetSpecPredicate::PermanentOtherThanTarget { target_group: 1 },
        ),
        (filter, ir::ObjectFilter::AllOf(filters))
            if creature(filter)
                && filters.len() == 2
                && filters.iter().any(creature)
                && filters.iter().any(distinct) =>
        {
            (
                TargetSpecPredicate::PermanentTypes(vec![PermanentType::Creature]),
                TargetSpecPredicate::PermanentTypesOtherThanTarget {
                    target_group: 1,
                    card_types: vec![PermanentType::Creature],
                },
            )
        }
        _ => return None,
    };

    Some((
        activated_effects(
            activation::fixed_activation(cost, limits)?,
            vec![one(donor), one(recipient)],
            vec![EffectSpec::MoveChosenCounterBetweenTargets],
            None,
        ),
        "activated.move_chosen_counter",
        "counter.move_chosen",
    ))
}

fn permanent_target(spec: &ir::TargetSpec, slot: u16) -> bool {
    spec.slot.0 == slot
        && spec.chooser.is_none()
        && spec.players.is_none()
        && spec.distribute.is_none()
        && spec.constraints.is_empty()
        && matches!(spec.count, ir::Count::Exactly(ir::Expr::Constant(1)))
        && super::target_domain(spec, &ir::ObjectKind::Permanent, ir::EventZone::Battlefield)
}

fn target_ref(reference: &ir::ObjectRef, slot: u16) -> bool {
    matches!(reference, ir::ObjectRef::Target { slot: ir::TargetSlot(found), index: 0 } if *found == slot)
}

pub(super) fn source_death(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    operation: &ir::Operation,
) -> Option<Lowered> {
    let ir::Operation::DuplicateCounters {
        from:
            ir::CounterSource::On(ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::Source))),
        to: ir::Recipients::Objects(ir::ObjectSet::One(target)),
        copies: ir::CounterCopies::All,
        kind: None,
    } = operation
    else {
        return None;
    };
    let specification = super::single_target(announcement)?;
    if !super::zone_triggers::is_source_death(event)
        || !target_ref(target, 0)
        || !activation::controlled_creatures(&specification.filter)
    {
        return None;
    }
    let predicate = super::spell_program::creature_filter(specification)?;
    let mut ast =
        crate::compiler_triggers::source_death_trigger_ast(EffectSpec::DuplicateDepartedCounters);
    if let crate::AbilityAst::TriggeredEffects { targets, .. } = &mut ast {
        targets.push(one(predicate));
    }
    let mechanic = "trigger.source_death_duplicate_counters";
    Some((ast, mechanic, mechanic))
}

pub(super) fn conditional(
    event: &ir::EventSpec,
    condition: &ir::Condition,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    let ir::Condition::ObjectMatches { object, filter } = condition else {
        return None;
    };
    if !matches!(
        filter,
        ir::ObjectFilter::Counters {
            kind: None,
            comparison: ir::Comparison::Greater,
            value: ir::Expr::Constant(0),
        }
    ) {
        return None;
    }
    let operation = super::single_operation(body)?;
    let (mut ast, syntax, mechanic) = matches!(object, ir::ObjectRef::Source)
        .then(|| source_death(event, announcement, operation))
        .flatten()
        .or_else(|| optional_death(event, object, announcement, operation))?;
    let crate::AbilityAst::TriggeredEffects { trigger, .. } = &mut ast else {
        return None;
    };
    trigger.intervening_condition = Some(crate::TriggerConditionSpec::DepartedObjectHadCounters);
    Some((ast, syntax, mechanic))
}

fn optional_death(
    event: &ir::EventSpec,
    observed: &ir::ObjectRef,
    announcement: &ir::Announcement,
    operation: &ir::Operation,
) -> Option<Lowered> {
    let ir::Operation::DuplicateCounters {
        from: ir::CounterSource::On(ir::Recipients::Objects(ir::ObjectSet::One(donor))),
        to: ir::Recipients::Objects(ir::ObjectSet::Targets(ir::TargetSlot(0))),
        copies: ir::CounterCopies::All,
        kind: None,
    } = operation
    else {
        return None;
    };
    let specification = super::lone_target_slot(announcement)?;
    if specification.players.is_some()
        || !matches!(specification.count, ir::Count::UpTo(ir::Expr::Constant(1)))
        || !(activation::controlled_creatures(&specification.filter)
            || matches!(
                specification.filter,
                ir::ObjectFilter::CardType(oracle_ir_grammar::model::mtg_types::CardType::Creature)
            ))
    {
        return None;
    }
    let predicate = super::spell_program::creature_filter(specification)?;
    let mut ast =
        crate::compiler_triggers::source_death_trigger_ast(EffectSpec::DuplicateDepartedCounters);
    let crate::AbilityAst::TriggeredEffects {
        trigger, targets, ..
    } = &mut ast
    else {
        return None;
    };
    match (observed, donor) {
        (ir::ObjectRef::Source, ir::ObjectRef::Source)
            if super::zone_triggers::is_source_death(event) => {}
        (ir::ObjectRef::EventSubject, ir::ObjectRef::EventSubject)
            if source_or_other_controlled_creature_dies(event) =>
        {
            trigger.subject = crate::TriggerSubject::SourceOrMatching;
            trigger.object_filter = Some(crate::TargetSpecPredicate::PermanentTypes(vec![
                crate::PermanentType::Creature,
            ]));
            trigger.controller_scope = crate::TriggerControllerScope::SourceController;
        }
        _ => return None,
    }
    targets.push(crate::TargetSpec {
        minimum: 0,
        ..one(predicate)
    });
    let mechanic = "trigger.source_death_duplicate_counters";
    Some((ast, mechanic, mechanic))
}

fn source_or_other_controlled_creature_dies(event: &ir::EventSpec) -> bool {
    let ir::EventSpec::AnyOf(events) = event else {
        return false;
    };
    let [left, right] = events.as_slice() else {
        return false;
    };
    let other = if super::zone_triggers::is_source_death(left) {
        right
    } else if super::zone_triggers::is_source_death(right) {
        left
    } else {
        return false;
    };
    matches!(other, ir::EventSpec::ZoneChange {
        from: Some(ir::EventZone::Battlefield),
        to: ir::EventZone::Graveyard,
        objects: ir::ObjectFilter::AllOf(filters),
    } if super::pump_triggers::other_controlled_creatures(filters))
}

pub(super) fn source_entry_adjust(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    operation: &ir::Operation,
) -> Option<Lowered> {
    let ir::Operation::EachCounterKind {
        actor: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        among: ir::ObjectSet::One(subject),
        options,
        optional: false,
    } = operation
    else {
        return None;
    };
    let [
        ir::CounterStep::PutThatKind(put),
        ir::CounterStep::RemoveThatKind(remove),
    ] = options.as_slice()
    else {
        return None;
    };
    let target = super::single_target(announcement)?;
    if !super::is_source_entry(event)
        || !target_ref(subject, 0)
        || !target_ref(put, 0)
        || !target_ref(remove, 0)
        || !matches!(target.filter, ir::ObjectFilter::Any)
        || target.kind != ir::TargetKind::Object(ir::ObjectDomain::permanent())
    {
        return None;
    }

    let mut ast = crate::compiler_triggers::source_entry_trigger_ast(
        None,
        None,
        vec![EffectSpec::AdjustExistingCounters],
    );
    let crate::AbilityAst::TriggeredEffects { targets, .. } = &mut ast else {
        return None;
    };
    targets.push(one(crate::TargetSpecPredicate::Permanent));
    let mechanic = "trigger.source_entry_adjust_existing_counters";
    Some((ast, mechanic, mechanic))
}
