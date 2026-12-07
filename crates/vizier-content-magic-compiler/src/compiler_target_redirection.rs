//! Damage from one targeted attacking creature is redirected to the ability's source.

use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, CaptureKind, CaptureSpec, DurationKind,
    IR_VERSION, Operation, Program, ProgramKind, Register, ValueType,
};

use crate::{
    DamageReplacementAmount, DamageReplacementOutcome, DamageSourceSpec, EffectDuration,
    EffectRecipient, EffectSpec, PermanentType, TargetChooser, TargetSpecPredicate,
};

pub(super) const TARGET_DAMAGE_REDIRECTION_CAPTURE: u16 =
    vizier_content_magic::TARGET_DAMAGE_REDIRECTION_CAPTURE;

pub(super) fn lower_spec(spec: &crate::AbilitySpec) -> Option<Program> {
    let [target_spec] = spec.targets.as_slice() else {
        return None;
    };
    let [
        EffectSpec::Primitive(crate::EffectPrimitive::ReplaceDamage {
            amount: DamageReplacementAmount::All,
            recipient: EffectRecipient::AbilityController,
            source: DamageSourceSpec::Target,
            outcome: DamageReplacementOutcome::RedirectToSource,
        }),
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    if spec.duration != Some(EffectDuration::UntilEndOfTurn)
        || target_spec.minimum != 1
        || target_spec.maximum != 1
        || !target_spec.distinct
        || target_spec.chooser != TargetChooser::AbilityController
        || !matches!(
            target_spec.predicate,
            TargetSpecPredicate::PermanentCharacteristics {
                required_types: ref types,
                attacking: Some(true),
                ..
            } if types == &[PermanentType::Creature]
        )
    {
        return None;
    }
    let target = Register::new(0, ValueType::Target);
    let ability = Register::new(1, ValueType::Ability);
    let duration = Register::new(2, ValueType::Duration);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target, ability],
        captures: vec![CaptureSpec {
            tag: TARGET_DAMAGE_REDIRECTION_CAPTURE,
            kind: CaptureKind::LockedTarget,
            value_type: ValueType::Target,
        }],
        required_capabilities: BTreeSet::from([
            Capability::TargetValidation,
            Capability::CoreAction(ActionKind::CreateReplacementEffect),
        ]),
        operations: vec![
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::Capture {
                capture_tag: TARGET_DAMAGE_REDIRECTION_CAPTURE,
                value: target,
            },
            Operation::ConstDuration {
                out: duration,
                value: DurationKind::UntilEndOfTurn,
            },
            Operation::ApplyAction {
                kind: ActionKind::CreateReplacementEffect,
                inputs: vec![ability, duration],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    })
}
