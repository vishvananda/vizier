//! Ordinary single-kind doubling on the resolving ability's source.
use oracle_ir_grammar::model::ir;

use crate::{
    CounterChangeAmount, EffectPrimitive, EffectRecipient, EffectSpec, SourceTapCondition,
    TriggerControllerScope, TriggerStep, ability_spec,
};

use super::{Lowered, activation, permanents, single_operation, unannounced};

pub(super) fn source_effect(operation: &ir::Operation) -> Option<EffectSpec> {
    let ir::Operation::DoubleCounters {
        objects: ir::ObjectSet::One(ir::ObjectRef::Source),
        kind: Some(kind),
    } = operation
    else {
        return None;
    };
    Some(EffectSpec::Primitive(
        EffectPrimitive::ChangeObjectCounters {
            optional: false,
            counter: Some(permanents::counter(kind)?),
            amount: CounterChangeAmount::SourceCount,
            recipient: EffectRecipient::Source,
        },
    ))
}

pub(super) fn activated(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    operation: &ir::Operation,
) -> Option<Lowered> {
    if !unannounced(announcement) || !super::unrestricted_activation(limits) {
        return None;
    }
    let activation = activation::fixed_activation(cost, limits)?;
    Some((
        ability_spec::activated_effects(activation, vec![], vec![source_effect(operation)?], None),
        "activated.double_source_counters",
        "counter.double_source",
    ))
}

pub(super) fn triggered(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    if !unannounced(announcement) {
        return None;
    }
    let effect = source_effect(single_operation(body)?)?;
    let (trigger, syntax) = match event {
        ir::EventSpec::Turn {
            players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            point: ir::TurnPoint::UpkeepBegins,
        } => (
            ability_spec::step_trigger_spec(
                TriggerStep::Upkeep,
                TriggerControllerScope::SourceController,
                SourceTapCondition::Any,
            ),
            "trigger.upkeep_double_source_counters",
        ),
        ir::EventSpec::Object {
            event: ir::ObjectEvent::Attacks,
            objects: ir::ObjectFilter::SameObject(ir::ObjectRef::Source),
        } => (
            crate::compiler_triggers::source_attack_draw::source_attack_trigger(),
            "trigger.source_attacks_double_counters",
        ),
        _ => return None,
    };
    Some((
        ability_spec::trigger_ast(trigger, vec![effect]),
        syntax,
        "counter.double_source",
    ))
}

pub(super) fn spell(announcement: &ir::Announcement, body: &ir::Program) -> Option<Lowered> {
    use ir::{Instruction, ObjectFilter, ObjectRef, ObjectSet, Operation};
    use oracle_ir_grammar::model::mtg_types::CardType;
    let specification = super::single_target(announcement)?;
    if !matches!(
        &specification.filter,
        ObjectFilter::CardType(CardType::Creature)
    ) && !activation::controlled_creatures(&specification.filter)
    {
        return None;
    }
    let [
        Instruction::Effect {
            operation: place, ..
        },
        Instruction::Effect {
            operation:
                Operation::DoubleCounters {
                    objects:
                        ObjectSet::One(ObjectRef::Target {
                            slot: ir::TargetSlot(0),
                            index: 0,
                        }),
                    kind: Some(kind),
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let (objects, counter, seed) = super::counters::placement(place)?;
    if !matches!(
        objects,
        ObjectSet::One(ObjectRef::Target {
            slot: ir::TargetSlot(0),
            index: 0
        })
    ) || counter != permanents::counter(kind)?
    {
        return None;
    }
    let effect = |amount| {
        EffectSpec::Primitive(EffectPrimitive::ChangeObjectCounters {
            optional: false,
            counter: Some(counter),
            amount,
            recipient: EffectRecipient::Target,
        })
    };
    let target = super::spell_program::creature_filter(specification)?;
    Some((
        ability_spec::spell_effects(
            vec![ability_spec::one(target)],
            vec![
                effect(CounterChangeAmount::Fixed(seed)),
                effect(CounterChangeAmount::RecipientCount),
            ],
            None,
        ),
        "spell.seed_then_double_target_counters",
        "counter.seed_then_double_target",
    ))
}
