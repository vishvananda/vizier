//! Prevention of the combat damage one targeted object would deal.
//!
//! The prevention owner in `compiler_prevention` covers shields keyed on the
//! damage recipient. This shard keys the shield on the damage source, so the
//! targeted creature still receives combat damage normally.
use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, CaptureKind, CaptureSpec, IR_VERSION, Operation,
    Program, ProgramKind, Register, SOURCE_ONLY_COMBAT_PREVENTION_CAPTURE, ValueType,
};

use crate::{
    DamagePreventionAmount, DamagePreventionRider, DamagePreventionSubject, DamageSourceSpec,
    EffectSpec, PreventedDamageKind,
};

pub(super) fn lower_effect(effect: &EffectSpec) -> Option<Program> {
    if !matches!(
        effect,
        EffectSpec::Primitive(crate::EffectPrimitive::PreventDamage {
            amount: DamagePreventionAmount::All,
            subject: DamagePreventionSubject::All,
            source: DamageSourceSpec::Target,
            kind: PreventedDamageKind::Combat,
            rider: DamagePreventionRider::None,
        })
    ) {
        return None;
    }
    let target = Register::new(0, ValueType::Target);
    let source_only = Register::new(1, ValueType::Bool);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target],
        captures: vec![CaptureSpec {
            tag: SOURCE_ONLY_COMBAT_PREVENTION_CAPTURE,
            kind: CaptureKind::ChosenValue,
            value_type: ValueType::Bool,
        }],
        required_capabilities: BTreeSet::from([
            Capability::TargetValidation,
            Capability::CoreAction(ActionKind::CreateObjectCombatDamagePrevention),
        ]),
        operations: vec![
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::ConstBool {
                out: source_only,
                value: true,
            },
            Operation::Capture {
                capture_tag: SOURCE_ONLY_COMBAT_PREVENTION_CAPTURE,
                value: source_only,
            },
            Operation::ApplyAction {
                kind: ActionKind::CreateObjectCombatDamagePrevention,
                inputs: vec![target],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    })
}

#[cfg(test)]
pub(crate) fn assert_warning_compiles_to_targeted_combat_prevention() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let warning = crate::compile_oracle_fixture(
        r#"{"oracle_id":"c5ba0f0f-65c5-4ffa-987a-f320b401ec8f","name":"Warning","layout":"normal","mana_cost":"{W}","type_line":"Instant","oracle_text":"Prevent all combat damage that would be dealt by target attacking creature this turn.","colors":["W"],"keywords":[]}"#,
        &ruleset,
    )
    .expect("targeted combat damage prevention");
    assert!(matches!(
        warning.abilities[0].spec.effects.as_slice(),
        [EffectSpec::Primitive(
            crate::EffectPrimitive::PreventDamage {
                amount: crate::DamagePreventionAmount::All,
                subject: crate::DamagePreventionSubject::All,
                source: crate::DamageSourceSpec::Target,
                kind: crate::PreventedDamageKind::Combat,
                rider: crate::DamagePreventionRider::None,
            }
        )]
    ));
    assert!(matches!(
        warning.abilities[0].program.operations.as_slice(),
        [
            Operation::ValidateTarget { .. },
            Operation::ConstBool { value: true, .. },
            Operation::Capture { capture_tag, .. },
            Operation::ApplyAction {
                kind: ActionKind::CreateObjectCombatDamagePrevention,
                inputs,
                ..
            },
            Operation::Return,
        ] if *capture_tag == SOURCE_ONLY_COMBAT_PREVENTION_CAPTURE && inputs.len() == 1
    ));
}
