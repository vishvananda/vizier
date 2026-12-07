//! Upkeep counter threshold damage from an Aura's attached creature.

use crate::{
    AbilityAst, AbilityKind, AbilitySpec, AbilityZone, CounterChangeAmount, CounterKind,
    EffectCondition, EffectPrimitive, EffectRecipient, EffectSpec, NumberExpr, NumberVariable,
    SourceTapCondition, TriggerControllerScope, TriggerEventKind, TriggerStep, TriggerSubject,
};
use vizier_rules::Program;

pub(crate) fn counter_power_destroy(
    counter: CounterKind,
    threshold: u32,
) -> (AbilityAst, &'static str, &'static str) {
    let condition = EffectCondition::AttachedObjectCounterCountAtLeast { counter, threshold };
    let mut trigger = crate::ability_spec::step_trigger_spec(
        TriggerStep::Upkeep,
        TriggerControllerScope::SourceController,
        SourceTapCondition::Any,
    );
    trigger.subject = TriggerSubject::AttachedObject;
    (
        AbilityAst::TriggeredEffects {
            trigger: Box::new(trigger),
            active_zones: vec![AbilityZone::Battlefield],
            targets: Vec::new(),
            mode_choice: None,
            effects: vec![
                EffectSpec::Primitive(EffectPrimitive::ChangeObjectCounters {
                    optional: false,
                    counter: Some(counter),
                    amount: CounterChangeAmount::Fixed(1),
                    recipient: EffectRecipient::AttachedObject,
                }),
                EffectSpec::Conditional {
                    condition: condition.clone(),
                    effect: Box::new(EffectSpec::Primitive(
                        EffectPrimitive::AttachedObjectDamage {
                            amount: NumberExpr::Variable(NumberVariable::Star),
                            recipient: EffectRecipient::SubjectController,
                        },
                    )),
                    otherwise: None,
                },
                EffectSpec::Conditional {
                    condition,
                    effect: Box::new(EffectSpec::DestroyObject {
                        recipient: EffectRecipient::AttachedObject,
                        regeneration_allowed: false,
                    }),
                    otherwise: None,
                },
            ],
            duration: None,
        },
        "trigger.attached_upkeep_counter_power_damage_destroy",
        "trigger.attached_upkeep_counter_power_damage_destroy",
    )
}

pub(crate) fn lower(spec: &AbilitySpec) -> Option<Program> {
    let trigger = spec.trigger.as_ref()?;
    if spec.kind != AbilityKind::Triggered
        || trigger.event != TriggerEventKind::StepOrPhase
        || trigger.step != Some(TriggerStep::Upkeep)
        || trigger.controller_scope != TriggerControllerScope::SourceController
        || trigger.subject != TriggerSubject::AttachedObject
        || !spec.targets.is_empty()
        || spec.duration.is_some()
    {
        return None;
    }
    let [
        EffectSpec::Primitive(EffectPrimitive::ChangeObjectCounters {
            optional: false,
            counter: Some(counter),
            amount: CounterChangeAmount::Fixed(1),
            recipient: EffectRecipient::AttachedObject,
        }),
        EffectSpec::Conditional {
            condition:
                EffectCondition::AttachedObjectCounterCountAtLeast {
                    counter: damage_counter,
                    threshold,
                },
            effect: damage_effect,
            otherwise: None,
        },
        EffectSpec::Conditional {
            condition:
                EffectCondition::AttachedObjectCounterCountAtLeast {
                    counter: destroy_counter,
                    threshold: destroy_threshold,
                },
            effect: destroy_effect,
            otherwise: None,
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    if counter != damage_counter
        || counter != destroy_counter
        || threshold != destroy_threshold
        || *counter != CounterKind::PlusOnePlusZero
        || !matches!(
            damage_effect.as_ref(),
            EffectSpec::Primitive(EffectPrimitive::AttachedObjectDamage {
                amount: NumberExpr::Variable(NumberVariable::Star),
                recipient: EffectRecipient::SubjectController,
            })
        )
        || !matches!(
            destroy_effect.as_ref(),
            EffectSpec::DestroyObject {
                recipient: EffectRecipient::AttachedObject,
                regeneration_allowed: false,
            }
        )
    {
        return None;
    }
    Some(
        vizier_content_magic::attached_counter_power_damage_destroy_program(
            *counter, 1, *threshold,
        ),
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use super::lower;
    use crate::{AbilitySpec, EffectCondition, EffectSpec, NumberExpr, TriggerStep};
    use vizier_rules::{ActionKind, Operation, ProposalKind, QueryKind, Register, ValueType};

    pub(crate) fn attached_upkeep_counter_threshold_damages_power_then_prevents_regeneration() {
        let clause = "At the beginning of your upkeep, put a +1/+0 counter on enchanted creature. If that creature has three or more +1/+0 counters on it, it deals damage equal to its power to its controller, then destroy that creature and it can't be regenerated.";
        let ability = crate::compiler_aura::compile_attached_fixture("creature", clause);
        let syntax = ability.syntax_form;
        let mechanic = ability.mechanic_id;
        let ast = ability.ast;
        assert_eq!(
            syntax,
            "trigger.attached_upkeep_counter_power_damage_destroy"
        );
        assert_eq!(
            mechanic,
            "trigger.attached_upkeep_counter_power_damage_destroy"
        );
        let spec = AbilitySpec::from_ast(&ast);
        assert_eq!(
            spec.trigger.as_ref().and_then(|trigger| trigger.step),
            Some(TriggerStep::Upkeep)
        );
        assert!(matches!(
            spec.effects.as_slice(),
            [
                EffectSpec::Primitive(crate::EffectPrimitive::ChangeObjectCounters { .. }),
                EffectSpec::Conditional {
                    condition: EffectCondition::AttachedObjectCounterCountAtLeast {
                        threshold: 3,
                        ..
                    },
                    effect,
                    ..
                },
                EffectSpec::Conditional { effect: destroy, .. },
            ] if matches!(effect.as_ref(), EffectSpec::Primitive(crate::EffectPrimitive::AttachedObjectDamage {
                amount: NumberExpr::Variable(crate::NumberVariable::Star), ..
            })) && matches!(destroy.as_ref(), EffectSpec::DestroyObject {
                regeneration_allowed: false, ..
            })
        ));
        let program = lower(&spec).expect("attached counter threshold program");
        let counter_instruction = program
            .operations
            .iter()
            .position(|op| {
                matches!(
                    op,
                    Operation::ProposeEvent {
                        kind: ProposalKind::CounterChange,
                        ..
                    }
                )
            })
            .unwrap();
        let count_query = program
            .operations
            .iter()
            .position(|op| {
                matches!(
                    op,
                    Operation::Query {
                        kind: QueryKind::ObjectReferenceCounterCount,
                        ..
                    }
                )
            })
            .unwrap();
        assert!(
            counter_instruction < count_query,
            "read the actual replaced counter result"
        );
        let source = Register::new(0, ValueType::Object);
        let attached = Register::new(7, ValueType::Object);
        assert_eq!(program.parameters, [source, attached]);
        assert!(program.operations.iter().any(|operation| matches!(
            operation,
            Operation::Query {
                out: Register { index: 2, value_type: ValueType::Int },
                kind: QueryKind::ObjectReferenceCounterCount,
                inputs,
            } if inputs == &[attached, Register::new(1, ValueType::Int)]
        )));
        assert!(program.operations.iter().any(|operation| matches!(
            operation,
            Operation::If { then_operations, .. }
                if then_operations.iter().any(|operation| matches!(operation,
                    Operation::ProposeEvent { kind: ProposalKind::Damage, .. }
                ))
        )));
        assert!(program.operations.iter().any(|operation| matches!(
            operation,
            Operation::If { then_operations, .. }
                if then_operations.iter().any(|operation| matches!(operation,
                    Operation::ApplyAction { kind: ActionKind::DestroyObject, .. }
                ))
        )));
    }
}
