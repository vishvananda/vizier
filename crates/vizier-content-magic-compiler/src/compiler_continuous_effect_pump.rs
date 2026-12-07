use vizier_rules::{
    ActionKind, Capability, ContributionKind, Operation, Program, ProgramKind, Register, ValueType,
};

use super::{
    COMBINED_KEYWORD_CAPTURE, append_stat_resolution, captured_keyword_contribution_at,
    captured_power_toughness_contribution, captured_power_toughness_contribution_for_recipient,
};
use crate::ability_spec::ObjectCountConsumer;
use crate::compiler_continuous_captures::{recipient_capture, value_captures};
use crate::compiler_object_count::{append_amount, excludes_source, invocation};
use crate::{AbilityKind, AbilitySpec, EffectDuration, EffectRecipient, EffectSpec};

pub(crate) fn counted_pump_resolution(
    effect: &EffectSpec,
    kind: AbilityKind,
    duration: EffectDuration,
) -> Option<Program> {
    let EffectSpec::CountedObjects {
        amount: power,
        consumer:
            ObjectCountConsumer::ModifyPowerToughness {
                toughness,
                recipient,
            },
    } = effect
    else {
        return None;
    };
    let (target, source) = match recipient {
        EffectRecipient::Target => (
            Some(ValueType::Target),
            excludes_source(power) || excludes_source(toughness),
        ),
        EffectRecipient::Source => (None, true),
        _ => return None,
    };
    let (mut program, bindings, mut registers) = invocation(kind, target, source)?;
    let ability = registers.next(ValueType::Ability);
    program.parameters.push(ability);
    let power_register = append_amount(&mut program, &mut registers, bindings, power)?;
    let toughness_register = if power == toughness {
        power_register
    } else {
        append_amount(&mut program, &mut registers, bindings, toughness)?
    };
    let duration_register = registers.next(ValueType::Duration);
    append_stat_resolution(
        &mut program.operations,
        bindings.target.or(bindings.source)?,
        power_register,
        Some(toughness_register),
        ability,
        (duration_register, duration),
    );
    program.captures.extend([recipient_capture(*recipient)?]);
    program.captures.extend(value_captures());
    program
        .required_capabilities
        .insert(Capability::CoreAction(ActionKind::CreateContinuousEffect));
    Some(program)
}

pub(crate) fn destroy_then_set_pump_resolution(spec: &AbilitySpec) -> Option<Program> {
    let [
        EffectSpec::DestroyObject {
            recipient: EffectRecipient::Target,
            regeneration_allowed,
        },
        pump @ EffectSpec::Primitive(crate::EffectPrimitive::ModifyCharacteristicsOfSet {
            rider: None,
            ..
        }),
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    if spec.kind != AbilityKind::Spell
        || spec.targets.len() != 1
        || spec.targets[0].minimum != 1
        || spec.targets[0].maximum != 1
    {
        return None;
    }
    let mut program =
        super::object_set_pump_resolution(pump, spec.duration.clone()?, ProgramKind::Resolution);
    let index = crate::compiler::spell_cantrip::next_register_index(&program)?;
    let target = Register::new(index, ValueType::Target);
    let regeneration = Register::new(index.checked_add(1)?, ValueType::Bool);
    program.parameters.push(target);
    program.operations.splice(
        0..0,
        [
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::ConstBool {
                out: regeneration,
                value: *regeneration_allowed,
            },
            Operation::ApplyAction {
                kind: ActionKind::DestroyObject,
                inputs: vec![target, regeneration],
                continuation_slot: None,
                item_bound: 1,
            },
        ],
    );
    program.required_capabilities.extend([
        Capability::TargetValidation,
        Capability::CoreAction(ActionKind::DestroyObject),
    ]);
    Some(program)
}

pub(crate) fn object_set_pump_pair_resolution(spec: &AbilitySpec) -> Option<Program> {
    if !matches!(
        spec.kind,
        AbilityKind::Spell | AbilityKind::Triggered | AbilityKind::Activated
    ) {
        return None;
    }
    let [first, second] = spec.effects.as_slice() else {
        return None;
    };
    if !matches!(
        first,
        EffectSpec::Primitive(crate::EffectPrimitive::ModifyCharacteristicsOfSet { .. })
    ) || !matches!(
        second,
        EffectSpec::Primitive(crate::EffectPrimitive::ModifyCharacteristicsOfSet { .. })
    ) {
        return None;
    }
    let duration = spec.duration.clone()?;
    Some(super::combat_role::object_set_pump_pair_resolution(
        first,
        second,
        &duration,
        if spec.kind == AbilityKind::Triggered {
            ProgramKind::TriggerResolution
        } else {
            ProgramKind::Resolution
        },
    ))
}

pub(super) fn contributions(spec: &AbilitySpec) -> Option<Vec<Program>> {
    if crate::compiler_fight::modifier(spec).is_some() {
        return Some(vec![captured_power_toughness_contribution()]);
    }
    if let Some(contributions) = crate::compiler_flanking::contributions(spec) {
        return Some(contributions);
    }
    if spec.kind == AbilityKind::Spell
        && spec.duration.is_some()
        && spec.targets.len() >= 2
        && spec.targets.len() == spec.effects.len()
        && spec.effects.iter().all(|effect| {
            matches!(
                effect,
                EffectSpec::Pump {
                    recipient: EffectRecipient::Target,
                    ..
                }
            )
        })
    {
        return Some(vec![captured_power_toughness_contribution()]);
    }
    if matches!(
        spec.effects.as_slice(),
        [
            EffectSpec::Primitive(crate::EffectPrimitive::ModifyCharacteristicsOfSet { .. }),
            EffectSpec::Primitive(crate::EffectPrimitive::ModifyCharacteristicsOfSet { .. })
        ] | [
            EffectSpec::Primitive(crate::EffectPrimitive::ModifyCharacteristicsOfSet { .. }),
            EffectSpec::Primitive(crate::EffectPrimitive::Draw {
                count: crate::NumberExpr::Constant(_),
                recipient: EffectRecipient::AbilityController,
            })
        ]
    ) {
        let has_keyword = spec.effects.iter().any(|effect| {
            matches!(
                effect,
                EffectSpec::Primitive(crate::EffectPrimitive::ModifyCharacteristicsOfSet {
                    rider: Some(_),
                    ..
                })
            )
        });
        let mut contributions = vec![captured_power_toughness_contribution()];
        if has_keyword {
            contributions.push(captured_keyword_contribution_at(COMBINED_KEYWORD_CAPTURE));
        }
        return Some(contributions);
    }
    match spec.effects.as_slice() {
        [
            EffectSpec::CountedObjects {
                consumer: ObjectCountConsumer::ModifyPowerToughness { recipient, .. },
                ..
            },
        ] => Some(vec![captured_power_toughness_contribution_for_recipient(
            ContributionKind::ModifyPowerToughness,
            *recipient,
        )?]),
        [EffectSpec::Primitive(crate::EffectPrimitive::CharacteristicModifierChoice { .. })] => {
            Some(vec![captured_power_toughness_contribution()])
        }
        [
            EffectSpec::Pump {
                recipient: EffectRecipient::Source,
                ..
            },
        ] if spec.kind == AbilityKind::Triggered && spec.duration.is_some() => Some(vec![
            captured_power_toughness_contribution_for_recipient(
                ContributionKind::ModifyPowerToughness,
                EffectRecipient::Source,
            )
            .expect("source is a characteristic recipient"),
        ]),
        [
            EffectSpec::Primitive(crate::EffectPrimitive::ModifyCharacteristicsOfSet {
                rider: Some(_),
                ..
            }),
        ] => Some(vec![
            captured_power_toughness_contribution(),
            captured_keyword_contribution_at(COMBINED_KEYWORD_CAPTURE),
        ]),
        [
            EffectSpec::Pump {
                recipient: EffectRecipient::AttachedObject,
                ..
            },
        ] if spec.duration.is_some() => Some(vec![captured_power_toughness_contribution()]),
        _ => None,
    }
}
