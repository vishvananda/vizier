//! Bind the objects observed by a state trigger.
use oracle_ir::counter::{CounterKind as OracleCounter, CounterName};

use super::{
    Lowered, Lowering, NodeCapability, NodeTrigger, TYPE, TriggerControllerScope, TriggerEventKind,
    TriggerObservationCondition, TriggerSubject, ir, spec,
};

pub(super) fn object_state(
    lowering: &mut Lowering,
    event: &ir::EventSpec,
    filter: &ir::ObjectFilter,
) -> Lowered<NodeTrigger> {
    let ir::ObjectFilter::AllOf(filters) = filter else {
        return Err(lowering.refuse(
            TYPE,
            event,
            NodeCapability::Engine("state trigger over this subject test"),
        ));
    };
    if lowering.battlefield_only()
        && let Some(guard) = crate::oracle_node::scoped::observed_permanents(filters)
    {
        let mut trigger = spec(TriggerEventKind::StateTrigger, TriggerSubject::Any);
        trigger.observation_condition = Some(TriggerObservationCondition::PermanentSet(guard));
        trigger.controller_scope = TriggerControllerScope::SourceController;
        return Ok(NodeTrigger::single(trigger, true));
    }
    let ([
        ir::ObjectFilter::HasKeyword(keyword),
        ir::ObjectFilter::SameObject(ir::ObjectRef::Source),
    ]
    | [
        ir::ObjectFilter::SameObject(ir::ObjectRef::Source),
        ir::ObjectFilter::HasKeyword(keyword),
    ]) = filters.as_slice()
    else {
        return Err(lowering.refuse(
            TYPE,
            event,
            NodeCapability::Engine("state trigger over this subject test"),
        ));
    };
    let keyword = crate::oracle_node::keyword::granted(lowering, keyword)?;
    if !lowering.battlefield_only() {
        return Err(lowering.refuse(TYPE, event, NodeCapability::Slot("state trigger zone")));
    }
    let mut trigger = spec(TriggerEventKind::StateTrigger, TriggerSubject::Any);
    trigger.observation_condition = Some(TriggerObservationCondition::SourceHasKeyword(keyword));
    trigger.controller_scope = TriggerControllerScope::SourceController;
    Ok(NodeTrigger::single(trigger, true))
}

/// The condition of a state trigger, as the catalog's permanent-set test
/// states it.
pub(super) fn state_condition(
    lowering: &mut Lowering,
    condition: &ir::Condition,
) -> Lowered<Option<crate::EffectCondition>> {
    if let ir::Condition::ObjectMatches {
        object: ir::ObjectRef::Source,
        filter,
    } = condition
        && let Some(bound) = few_source_counters(lowering, filter)?
    {
        return Ok(Some(bound));
    }
    super::super::scoped::permanent_state(lowering, condition)
}

/// "N or fewer counters" on the source: the opposite of a minimum, which the
/// source's counter test states.
fn few_source_counters(
    lowering: &mut Lowering,
    filter: &ir::ObjectFilter,
) -> Lowered<Option<crate::EffectCondition>> {
    let ir::ObjectFilter::Counters {
        comparison,
        kind: Some(kind),
        value: ir::Expr::Constant(value),
    } = filter
    else {
        return Ok(None);
    };
    let minimum = match comparison {
        ir::Comparison::LessOrEqual => value.checked_add(1),
        ir::Comparison::Less => Some(*value),
        ir::Comparison::Equal if *value == 0 => Some(1),
        ir::Comparison::Equal
        | ir::Comparison::Greater
        | ir::Comparison::GreaterOrEqual
        | ir::Comparison::NotEqual
        | ir::Comparison::SameParity
        | ir::Comparison::DifferentParity => None,
    };
    let Some(count) = minimum
        .and_then(|minimum| u32::try_from(minimum).ok())
        .filter(|minimum| *minimum >= 1)
    else {
        return Ok(None);
    };
    let counter = super::super::vocabulary::counter_kind(lowering, kind)?;
    Ok(Some(crate::EffectCondition::Not(Box::new(
        crate::EffectCondition::SourceCounterCountAtLeast { counter, count },
    ))))
}

/// The filter is checked as the attack is declared, with no second
/// check at resolution (rules 603.2 and 603.4).
pub(super) fn filtered_attack(
    event: &ir::EventSpec,
    condition: &ir::Condition,
) -> Option<NodeTrigger> {
    use ir::{ObjectEvent, ObjectFilter, ObjectRef, PlayerRef};
    if !matches!(
        event,
        ir::EventSpec::Object {
            event: ObjectEvent::Attacks,
            objects: ObjectFilter::SameObject(ObjectRef::Source)
        }
    ) {
        return None;
    }
    let observation = if matches!(
        condition,
        ir::Condition::ObjectMatches {
            object: ObjectRef::Source,
            filter: ObjectFilter::State(ir::ObjectState::Saddled)
        }
    ) {
        TriggerObservationCondition::SourceSaddled
    } else {
        let (PlayerRef::AbilityController, filter, 1) =
            super::super::values::control_count(condition)?
        else {
            return None;
        };
        let ObjectFilter::Property {
            property: ir::Property::Power,
            test:
                ir::NumberTest::Compare {
                    comparison: ir::Comparison::GreaterOrEqual,
                    value: ir::Expr::Constant(bound),
                },
        } = super::super::targets::creature_refinement(filter)?
        else {
            return None;
        };
        TriggerObservationCondition::ControllerControlsCreaturePowerAtLeast(*bound)
    };
    let mut observed = spec(TriggerEventKind::AttackersDeclared, TriggerSubject::Source);
    observed.observation_condition = Some(observation);
    Some(NodeTrigger::single(observed, true))
}

pub(super) fn controlled_enchanted_creature(filter: &ir::ObjectFilter) -> bool {
    let ir::ObjectFilter::AllOf(parts) = filter else {
        return false;
    };
    parts.len() == 3
        && parts
            .iter()
            .any(|part| matches!(part, ir::ObjectFilter::CardType(super::CardType::Creature)))
        && parts
            .iter()
            .any(|part| matches!(part, ir::ObjectFilter::State(ir::ObjectState::Enchanted)))
        && parts.iter().any(|part| {
            matches!(
                part,
                ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(
                    ir::PlayerRef::AbilityController
                ))
            )
        })
}

/// "Whenever one or more counters are put on ...", "are removed from ..." and
/// each counter of them (rules 122.6 and 603.2c). `occurrence` is the counter
/// change and `event` the printed event around it.
pub(super) fn counters_changed(
    lowering: &mut Lowering,
    event: &ir::EventSpec,
    occurrence: &ir::EventSpec,
    each: bool,
) -> Lowered<NodeTrigger> {
    let ir::EventSpec::Counters {
        change,
        kind,
        objects,
        by,
    } = occurrence
    else {
        return Err(lowering.refuse(TYPE, event, NodeCapability::Engine("counter change")));
    };
    let removed = match change {
        ir::CounterChange::Put => false,
        ir::CounterChange::Removed => true,
        ir::CounterChange::LastRemoved => {
            return Err(lowering.refuse(
                TYPE,
                event,
                NodeCapability::Engine("grouped last counter removal observer"),
            ));
        }
    };
    let actor = lowering.field("by", |lowering| match by {
        None => Ok(None),
        Some(players) => match super::scope_of(players) {
            Some(TriggerControllerScope::Any) => Ok(None),
            Some(scope) => Ok(Some(scope)),
            None => Err(lowering.refuse(
                "PlayerSet",
                players,
                NodeCapability::Engine("this player relation at the observer of an act"),
            )),
        },
    })?;
    let watched = if let Some(kind) = kind {
        let counter = super::super::vocabulary::counter_kind(lowering, kind)?;
        match (removed, each) {
            (false, false) => TriggerEventKind::CountersPlaced(counter),
            (false, true) => TriggerEventKind::CounterPlaced(counter),
            (true, false) => TriggerEventKind::CountersRemoved(counter),
            (true, true) => TriggerEventKind::CounterRemoved(counter),
        }
    } else if each {
        // One trigger for each counter has no one record of their kinds.
        return Err(lowering.refuse(
            TYPE,
            event,
            NodeCapability::Engine("one trigger for each counter of any kind"),
        ));
    } else if removed {
        TriggerEventKind::AnyCountersRemoved
    } else {
        TriggerEventKind::AnyCountersPlaced
    };
    let source = matches!(objects, ir::ObjectFilter::SameObject(ir::ObjectRef::Source));
    // An exiled card observes the counters that leave it.
    let exiled =
        removed && source && lowering.zones.as_deref() == Some(&[crate::AbilityZone::Exile]);
    if !lowering.battlefield_only() && !exiled {
        return Err(lowering.refuse(
            TYPE,
            event,
            NodeCapability::Engine("counter placement observer outside the battlefield"),
        ));
    }
    let mut trigger = if source {
        let mut trigger = spec(watched, TriggerSubject::Source);
        trigger.controller_scope = TriggerControllerScope::SourceController;
        NodeTrigger::single(trigger, true)
    } else {
        super::super::group_trigger::lower(lowering, objects, watched, TriggerSubject::Any)?
    };
    if let Some(scope) = actor {
        for spec in std::iter::once(&mut trigger.spec).chain(&mut trigger.alternatives) {
            if spec.observation_condition.is_some() {
                return Err(lowering.refuse(
                    TYPE,
                    event,
                    NodeCapability::Engine("program condition beside this observation"),
                ));
            }
            spec.observation_condition = Some(TriggerObservationCondition::CountersBy(scope));
        }
    }
    Ok(trigger)
}

/// "When the fourth plan counter is put on this enchantment": the placement
/// that brings the source to that total.
pub(super) fn counter_threshold(
    lowering: &mut Lowering,
    event: &ir::EventSpec,
    kind: &ir::Operand,
    objects: &ir::ObjectFilter,
    nth: &ir::Expr,
) -> Lowered<NodeTrigger> {
    let total = if let ir::Expr::Constant(total) = nth {
        u32::try_from(*total).ok().filter(|total| *total > 0)
    } else {
        None
    };
    let Some(total) = total.filter(|_| {
        lowering.battlefield_only()
            && matches!(objects, ir::ObjectFilter::SameObject(ir::ObjectRef::Source))
    }) else {
        return Err(lowering.refuse(
            TYPE,
            event,
            NodeCapability::Engine(super::object_gap::unobserved_event(event)),
        ));
    };
    let Some(named) = counter_operand(kind) else {
        return Err(lowering.refuse(TYPE, event, NodeCapability::Engine("counter kind")));
    };
    let counter = super::super::vocabulary::counter_kind(lowering, &named)?;
    let mut trigger = spec(
        TriggerEventKind::CountersPlaced(counter),
        TriggerSubject::Source,
    );
    trigger.controller_scope = TriggerControllerScope::SourceController;
    trigger.observation_condition = Some(TriggerObservationCondition::CounterTotalReaches(total));
    Ok(NodeTrigger::single(trigger, true))
}

/// The counter that the grammar names by its vocabulary word.
pub(in super::super) fn counter_operand(kind: &ir::Operand) -> Option<OracleCounter> {
    if let ir::Operand::Vocabulary { family, form } = kind
        && family == "CounterType"
    {
        serde_json::from_value::<CounterName>(serde_json::Value::String(form.clone()))
            .ok()
            .map(OracleCounter::Named)
    } else if let ir::Operand::Term {
        family,
        form,
        operands,
    } = kind
        && family == "CounterType"
        && form == "PTCounter"
        && let [ir::Operand::Integer(power), ir::Operand::Integer(toughness)] = operands.as_slice()
    {
        Some(OracleCounter::PowerToughness(
            i32::try_from(*power).ok()?,
            i32::try_from(*toughness).ok()?,
        ))
    } else {
        None
    }
}

pub(super) fn source_change(
    lowering: &mut Lowering,
    event: &ir::EventSpec,
) -> Lowered<NodeTrigger> {
    if let ir::EventSpec::Counters {
        change,
        kind,
        objects,
        by,
    } = event
    {
        if !matches!(change, ir::CounterChange::LastRemoved) {
            counters_changed(lowering, event, event, true)
        } else if (lowering.battlefield_only()
            || lowering.zones.as_deref() == Some(&[crate::AbilityZone::Exile]))
            && matches!(objects, ir::ObjectFilter::SameObject(ir::ObjectRef::Source))
            && by.is_none()
            && let Some(kind) = kind
        {
            let counter = super::super::vocabulary::counter_kind(lowering, kind)?;
            let mut trigger = spec(
                TriggerEventKind::LastCounterRemoved(counter),
                TriggerSubject::Source,
            );
            trigger.controller_scope = TriggerControllerScope::SourceController;
            Ok(NodeTrigger::single(trigger, true))
        } else {
            // Only the removal of the source's own last counter has an
            // observer (rule 603.2).
            Err(lowering.refuse(
                TYPE,
                event,
                NodeCapability::Engine("last counter removal of another subject or cause"),
            ))
        }
    } else if let ir::EventSpec::ClassLevel { objects, level } = event {
        let Some(number) = lowering.class_level else {
            return Err(lowering.refuse(TYPE, event, NodeCapability::Binding("Class level")));
        };
        if !matches!(objects, ir::ObjectFilter::SameObject(ir::ObjectRef::Source))
            || !matches!(level, ir::Expr::Constant(n) if *n == i64::from(number))
        {
            return Err(lowering.refuse(TYPE, event, NodeCapability::Slot("Class level event")));
        }
        Ok(NodeTrigger::single(
            spec(TriggerEventKind::ClassLevel(number), TriggerSubject::Source),
            true,
        ))
    } else {
        unreachable!("counter or class event")
    }
}

pub(super) fn bind_damage_history(
    condition: &ir::Condition,
    trigger: Option<&mut NodeTrigger>,
) -> bool {
    use crate::TriggerStep;
    // The step collector checks this monotone turn history at observation.
    // The frame later checks that the resolution uses the matching contract.
    if let Some(event) = super::super::turn_history::history_at_least_one(condition)
        && super::super::turn_history::source_damage_death(event)
        && let Some(step) = trigger
        && step.spec.event == TriggerEventKind::StepOrPhase
        && step.spec.step == Some(TriggerStep::End)
        && step.spec.subject == TriggerSubject::Any
        && step.spec.controller_scope == TriggerControllerScope::Any
        && step.spec.additional_events.is_empty()
        && step.alternatives.is_empty()
        && step.captures.is_none()
    {
        step.captures = Some(vec![crate::TriggerCapture::DamagedBySourceThisTurnDied]);
        return true;
    }
    false
}
