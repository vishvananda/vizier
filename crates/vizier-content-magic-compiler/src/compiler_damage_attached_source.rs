use crate::{AbilityZone, EffectRecipient, EffectSpec};
use std::collections::BTreeSet;

use vizier_rules::{
    CONTINUATION_VERSION, Capability, CaptureKind, CaptureSpec, DAMAGE_SOURCE_CAPTURE, IR_VERSION,
    Operation, Program, ProgramKind, ProposalKind, QueryKind, Register, ValueType,
};

pub(super) fn lower_effects(spec: &crate::AbilitySpec) -> Option<Program> {
    let [target_spec] = spec.targets.as_slice() else {
        return None;
    };
    let [
        crate::EffectSpec::Primitive(crate::EffectPrimitive::AttachedObjectDamage {
            amount: crate::NumberExpr::Constant(amount),
            recipient: crate::EffectRecipient::Target,
        }),
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    if target_spec.minimum != 1 || target_spec.maximum != 1 || !target_spec.distinct {
        return None;
    }

    if spec
        .trigger
        .as_ref()
        .is_some_and(|trigger| trigger.subject == crate::TriggerSubject::AttachedObject)
    {
        let subject = Register::new(0, ValueType::Object);
        let target = Register::new(1, ValueType::Target);
        let damage = Register::new(2, ValueType::Int);
        return Some(Program {
            version: IR_VERSION,
            continuation_version: CONTINUATION_VERSION,
            kind: ProgramKind::TriggerResolution,
            parameters: vec![subject, target],
            captures: vec![CaptureSpec {
                tag: DAMAGE_SOURCE_CAPTURE,
                kind: CaptureKind::SourceAtCreation,
                value_type: ValueType::Object,
            }],
            required_capabilities: BTreeSet::from([
                Capability::TargetValidation,
                Capability::DamageProposal,
            ]),
            operations: vec![
                Operation::Capture {
                    capture_tag: DAMAGE_SOURCE_CAPTURE,
                    value: subject,
                },
                Operation::ValidateTarget {
                    target,
                    target_spec: 1,
                },
                Operation::ConstInt {
                    out: damage,
                    value: *amount,
                },
                Operation::ProposeEvent {
                    kind: ProposalKind::Damage,
                    inputs: vec![target, damage],
                },
                Operation::Return,
            ],
        });
    }

    let source = Register::new(0, ValueType::Object);
    let target = Register::new(1, ValueType::Target);
    let attached = Register::new(2, ValueType::Object);
    let damage = Register::new(3, ValueType::Int);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![source, target],
        captures: vec![
            CaptureSpec {
                tag: 0,
                kind: CaptureKind::SourceAtCreation,
                value_type: ValueType::Object,
            },
            CaptureSpec {
                tag: DAMAGE_SOURCE_CAPTURE,
                kind: CaptureKind::SourceAtCreation,
                value_type: ValueType::Object,
            },
        ],
        required_capabilities: BTreeSet::from([
            Capability::StateQuery,
            Capability::TargetValidation,
            Capability::DamageProposal,
        ]),
        operations: vec![
            Operation::Capture {
                capture_tag: 0,
                value: source,
            },
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::Query {
                out: attached,
                kind: QueryKind::AttachedObject,
                inputs: vec![source],
            },
            Operation::Capture {
                capture_tag: DAMAGE_SOURCE_CAPTURE,
                value: attached,
            },
            Operation::ConstInt {
                out: damage,
                value: *amount,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::Damage,
                inputs: vec![target, damage],
            },
            Operation::Return,
        ],
    })
}

pub(crate) fn hash_effect(
    hash: &mut vizier_core::CanonicalHasher,
    effect: &crate::EffectSpec,
) -> bool {
    let crate::EffectSpec::Primitive(crate::EffectPrimitive::AttachedObjectDamage {
        amount,
        recipient,
    }) = effect
    else {
        return false;
    };
    hash.bytes(b"damage-from-attached-object-v1");
    crate::hash::hash_number_expr(hash, amount);
    crate::hash::hash_effect_recipient(hash, *recipient);
    true
}

#[cfg(test)]
pub(crate) fn power_damage() -> Program {
    lower_program(false)
}

pub(crate) fn lower_entry_power_damage(spec: &crate::AbilitySpec) -> Option<Program> {
    let trigger = spec.trigger.as_ref()?;
    (spec.kind == crate::AbilityKind::Triggered
        && trigger.event == crate::TriggerEventKind::ZoneChange
        && trigger.to_zone == Some(AbilityZone::Battlefield)
        && trigger.controller_scope == crate::TriggerControllerScope::SourceController
        && trigger.subject == crate::TriggerSubject::Source)
        .then_some(())?;
    lower_composed_effects(&spec.effects)
}

pub(crate) fn lower_composed_effects(effects: &[EffectSpec]) -> Option<Program> {
    let [
        EffectSpec::SetTapped {
            tapped: true,
            recipient: crate::EffectRecipient::AttachedObject,
        },
        EffectSpec::Primitive(crate::EffectPrimitive::AttachedObjectDamage {
            amount: crate::NumberExpr::Variable(crate::NumberVariable::Star),
            recipient: EffectRecipient::AbilityController,
        }),
    ] = effects
    else {
        return None;
    };
    Some(lower_program(true))
}

fn lower_program(tap_attached: bool) -> Program {
    vizier_content_magic::attached_entry_power_damage_program::program(tap_attached)
}

#[cfg(test)]
pub(crate) mod tests {
    use vizier_rules::{CaptureKind, DAMAGE_SOURCE_CAPTURE, Operation, QueryKind, ValueType};

    pub(crate) fn lowers_attached_damage_with_a_captured_live_source_query() {
        let card = crate::compiler_activated_tests::compile_activation_fixture(
            "Enchant creature you control\n{R}: Enchanted creature deals 1 damage to target creature with flying.",
            "Enchantment — Aura",
        );
        let ability = card
            .abilities
            .iter()
            .find(|ability| ability.spec.activation.is_some())
            .expect("attached damage activation");
        let program = &ability.program;
        assert!(program.captures.iter().any(|capture| {
            capture.tag == DAMAGE_SOURCE_CAPTURE
                && capture.kind == CaptureKind::SourceAtCreation
                && capture.value_type == ValueType::Object
        }));
        assert!(program.operations.iter().any(|operation| matches!(
            operation,
            Operation::Query {
                kind: QueryKind::AttachedObject,
                inputs,
                ..
            } if matches!(inputs.as_slice(), [source] if program.parameters.contains(source)
                && source.value_type == ValueType::Object)
        )));
    }
}
