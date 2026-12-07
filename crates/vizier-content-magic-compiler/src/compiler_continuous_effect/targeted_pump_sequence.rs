use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, Capability, DurationKind, Operation, Program, ProgramKind, Register, ValueType,
};

use super::{
    AbilitySpec, EffectDuration, EffectRecipient, EffectSpec, NumberExpr,
    captured_power_toughness_contribution, effect_captures,
};

pub(crate) fn contributions(spec: &AbilitySpec) -> Option<Vec<Program>> {
    (spec.kind == crate::AbilityKind::Spell
        && spec.duration == Some(EffectDuration::UntilEndOfTurn)
        && spec.targets.len() >= 2
        && spec.targets.len() == spec.effects.len()
        && spec
            .targets
            .iter()
            .all(|target| target.minimum == 1 && target.maximum == 1)
        && spec.effects.iter().all(|effect| {
            matches!(
                effect,
                EffectSpec::Pump {
                    power: NumberExpr::Constant(_),
                    toughness: NumberExpr::Constant(_),
                    recipient: EffectRecipient::Target,
                }
            )
        }))
    .then(|| vec![captured_power_toughness_contribution()])
}

pub(crate) fn resolution(spec: &AbilitySpec) -> Option<Program> {
    if spec.kind != crate::AbilityKind::Spell
        || spec.duration != Some(EffectDuration::UntilEndOfTurn)
        || spec.targets.len() < 2
        || spec.targets.len() != spec.effects.len()
        || spec
            .targets
            .iter()
            .any(|target| target.minimum != 1 || target.maximum != 1)
    {
        return None;
    }
    let pumps = spec
        .effects
        .iter()
        .map(|effect| match effect {
            EffectSpec::Pump {
                power: NumberExpr::Constant(power),
                toughness: NumberExpr::Constant(toughness),
                recipient: EffectRecipient::Target,
            } => Some((*power, *toughness)),
            _ => None,
        })
        .collect::<Option<Vec<_>>>()?;

    let target_count = u16::try_from(spec.targets.len()).ok()?;
    let targets = (0..target_count)
        .map(|index| Register::new(index, ValueType::Target))
        .collect::<Vec<_>>();
    let ability = Register::new(target_count, ValueType::Ability);
    let mut next_register = target_count.checked_add(1)?;
    let mut operations = Vec::with_capacity(pumps.len().checked_mul(8)?.checked_add(1)?);

    for (index, (target, (power_value, toughness_value))) in
        targets.iter().copied().zip(pumps).enumerate()
    {
        let target_spec = u32::try_from(index.checked_add(1)?).ok()?;
        let power = take_register(&mut next_register, ValueType::Int)?;
        let toughness = take_register(&mut next_register, ValueType::Int)?;
        let duration = take_register(&mut next_register, ValueType::Duration)?;
        operations.extend([
            Operation::ValidateTarget {
                target,
                target_spec,
            },
            Operation::ConstInt {
                out: power,
                value: power_value,
            },
            Operation::ConstInt {
                out: toughness,
                value: toughness_value,
            },
            Operation::Capture {
                capture_tag: super::TARGET_CAPTURE,
                value: target,
            },
            Operation::Capture {
                capture_tag: super::POWER_CAPTURE,
                value: power,
            },
            Operation::Capture {
                capture_tag: super::TOUGHNESS_CAPTURE,
                value: toughness,
            },
            Operation::ConstDuration {
                out: duration,
                value: DurationKind::UntilEndOfTurn,
            },
            Operation::ApplyAction {
                kind: ActionKind::CreateContinuousEffect,
                inputs: vec![ability, duration],
                continuation_slot: None,
                item_bound: 1,
            },
        ]);
    }
    operations.push(Operation::Return);

    let mut parameters = targets;
    parameters.push(ability);
    Some(Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters,
        captures: effect_captures(),
        required_capabilities: BTreeSet::from([
            Capability::TargetValidation,
            Capability::CoreAction(ActionKind::CreateContinuousEffect),
        ]),
        operations,
    })
}

fn take_register(next: &mut u16, value_type: ValueType) -> Option<Register> {
    let register = Register::new(*next, value_type);
    *next = next.checked_add(1)?;
    Some(register)
}
