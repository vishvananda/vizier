//! Trigger parsing and lowering for combat-damage prevention when the source blocks.

use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    Register, ValueType,
};

use crate::{
    AbilityAst, DamagePreventionAmount, DamagePreventionRider, DamagePreventionSubject,
    DamageSourceSpec, EffectRecipient, EffectSpec, PreventedDamageKind, SourceTapCondition,
    TriggerControllerScope, TriggerStep, TriggerSubject,
};

pub(crate) fn source_blocks() -> (AbilityAst, &'static str, &'static str) {
    let mut trigger = crate::ability_spec::step_trigger_spec(
        TriggerStep::Upkeep,
        TriggerControllerScope::Any,
        SourceTapCondition::Any,
    );
    trigger.event = crate::TriggerEventKind::BecomesBlocking;
    trigger.step = None;
    trigger.subject = TriggerSubject::Source;
    (
        crate::ability_spec::trigger_ast(
            trigger,
            vec![EffectSpec::Primitive(
                crate::EffectPrimitive::PreventDamage {
                    amount: DamagePreventionAmount::All,
                    subject: DamagePreventionSubject::ToAndBy(EffectRecipient::Source),
                    source: DamageSourceSpec::Any,
                    kind: PreventedDamageKind::Combat,
                    rider: DamagePreventionRider::None,
                },
            )],
        ),
        "trigger.source_blocks_combat_damage_prevention",
        "damage.prevention.combat_to_and_by_source",
    )
}

pub(super) fn lower_trigger(spec: &crate::AbilitySpec) -> Option<Program> {
    if spec.kind != crate::AbilityKind::Triggered
        || !matches!(
            spec.effects.as_slice(),
            [EffectSpec::Primitive(
                crate::EffectPrimitive::PreventDamage {
                    amount: DamagePreventionAmount::All,
                    subject: DamagePreventionSubject::ToAndBy(EffectRecipient::Source),
                    source: DamageSourceSpec::Any,
                    kind: PreventedDamageKind::Combat,
                    rider: DamagePreventionRider::None,
                }
            )]
        )
    {
        return None;
    }
    let source = Register::new(0, ValueType::Target);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![source, Register::new(1, ValueType::Player)],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::TargetValidation,
            Capability::CoreAction(ActionKind::CreateObjectCombatDamagePrevention),
        ]),
        operations: vec![
            Operation::ValidateTarget {
                target: source,
                target_spec: vizier_rules::CONTROLLED_SOURCE_OBJECT_TARGET_SPEC,
            },
            Operation::ApplyAction {
                kind: ActionKind::CreateObjectCombatDamagePrevention,
                inputs: vec![source],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    })
}
