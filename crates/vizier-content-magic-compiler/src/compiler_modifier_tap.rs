//! Compose the ordinary modifier program with a matching tap-state action.

use crate::{
    AbilityKind, AbilitySpec, EffectDuration, EffectPrimitive, EffectRecipient, EffectSpec,
    MagicCharacteristicSetRelation, NumberExpr, SpellEffectSpec,
};
use vizier_rules::{ActionKind, Capability, Operation, Program, Register, ValueType};

enum TapRecipient {
    Target { tapped: bool, tap_first: bool },
    ControlledCreatures,
}

pub(super) fn supported(spec: &SpellEffectSpec) -> bool {
    sequence(&spec.effects, spec.targets.len(), spec.duration.as_ref()).is_some()
}

fn sequence<'a>(
    effects: &'a [EffectSpec],
    target_count: usize,
    duration: Option<&EffectDuration>,
) -> Option<(&'a [EffectSpec], TapRecipient)> {
    if duration != Some(&EffectDuration::UntilEndOfTurn) {
        return None;
    }
    let (rider, primary) = effects.split_last()?;
    if target_count == 1 {
        if let EffectSpec::SetTapped {
            tapped,
            recipient: EffectRecipient::Target,
        } = rider
            && target_modifier(primary)
        {
            return Some((
                primary,
                TapRecipient::Target {
                    tapped: *tapped,
                    tap_first: false,
                },
            ));
        }
        let [
            EffectSpec::SetTapped {
                tapped: false,
                recipient: EffectRecipient::Target,
            },
            primary @ ..,
        ] = effects
        else {
            return None;
        };
        let starts_with_pump = matches!(primary.first(), Some(EffectSpec::Pump { .. }));
        return (starts_with_pump && target_modifier(primary)).then_some((
            primary,
            TapRecipient::Target {
                tapped: false,
                tap_first: true,
            },
        ));
    }
    let [
        EffectSpec::Primitive(EffectPrimitive::ModifyCharacteristicsOfSet {
            selection,
            changes,
            scale_by_count: false,
            ..
        }),
    ] = primary
    else {
        return None;
    };
    if target_count != 0
        || selection.color.is_some()
        || selection.attacking
        || selection.blocking
        || selection.exclude_source
        || selection.relation != MagicCharacteristicSetRelation::Any
        || !matches!(
            changes.values,
            [NumberExpr::Constant(_), NumberExpr::Constant(_)]
        )
    {
        return None;
    }
    let EffectSpec::SetChosenObjectsTapped {
        tapped: Some(false),
        selector: Some(selector),
        combat_roles,
        restrict_next_untap: false,
    } = rider
    else {
        return None;
    };
    (combat_roles.is_empty()
        && selection.selector.as_ref() == Some(selector)
        && *selector
            == crate::compiler_object_set::creature_selector(
                None,
                Some(EffectRecipient::AbilityController),
            ))
    .then_some((primary, TapRecipient::ControlledCreatures))
}

fn target_modifier(effects: &[EffectSpec]) -> bool {
    matches!(
        effects,
        [EffectSpec::Pump {
            power: NumberExpr::Constant(_),
            toughness: NumberExpr::Constant(_),
            recipient: EffectRecipient::Target,
        } | EffectSpec::GrantKeyword {
            recipient: EffectRecipient::Target,
            ..
        }] | [
            EffectSpec::Pump {
                power: NumberExpr::Constant(_),
                toughness: NumberExpr::Constant(_),
                recipient: EffectRecipient::Target,
            },
            EffectSpec::GrantKeyword {
                recipient: EffectRecipient::Target,
                ..
            },
        ]
    )
}

fn spell_sequence(spec: &AbilitySpec) -> Option<(&[EffectSpec], TapRecipient)> {
    if spec.kind != AbilityKind::Spell
        || spec.mode_choice.as_ref().is_some_and(|choice| {
            choice.modes.first().is_none_or(|mode| {
                mode.effects != spec.effects
                    || mode.targets != spec.targets
                    || mode.duration != spec.duration
            })
        })
        || spec
            .targets
            .iter()
            .any(|target| target.minimum != 1 || target.maximum != 1)
    {
        return None;
    }
    sequence(&spec.effects, spec.targets.len(), spec.duration.as_ref())
}

pub(super) fn primary(spec: &AbilitySpec) -> Option<AbilitySpec> {
    let (effects, _) = spell_sequence(spec)?;
    let mut base = spec.clone();
    base.mode_choice = None;
    base.effects = effects.to_vec();
    Some(base)
}

pub(super) fn lower(spec: &AbilitySpec) -> Option<Program> {
    let (effects, tap_recipient) = spell_sequence(spec)?;
    let mut base = spec.clone();
    base.mode_choice = None;
    base.effects = effects.to_vec();
    let mut program = crate::compiler::lower_spec(&base);
    let mut registers = crate::compiler_object_set::RegisterAllocator::at(
        crate::compiler::spell_cantrip::next_register_index(&program)?,
    );
    if program.operations.pop()? != Operation::Return {
        return None;
    }
    match tap_recipient {
        TapRecipient::Target { tapped, tap_first } => {
            let [target, _] = program.parameters.as_slice() else {
                return None;
            };
            let target = *target;
            if target.value_type != ValueType::Target {
                return None;
            }
            let operations = target_tapped_operations(&mut registers, target, tapped);
            if tap_first {
                if !matches!(program.operations.first(),
                    Some(Operation::ValidateTarget { target: validated, target_spec: 1 })
                        if *validated == target
                ) {
                    return None;
                }
                program.operations.splice(1..1, operations);
            } else {
                program.operations.extend(operations);
            }
        }
        TapRecipient::ControlledCreatures => {
            let Operation::ForEach { collection, .. } = program.operations.last()? else {
                return None;
            };
            let operations = crate::compiler_object_set::set_selected_tapped_operations(
                *collection,
                false,
                &mut registers,
            );
            program.operations.extend(operations);
        }
    }
    program
        .required_capabilities
        .insert(Capability::CoreAction(ActionKind::SetObjectTapped));
    program.operations.push(Operation::Return);
    Some(program)
}

fn target_tapped_operations(
    registers: &mut crate::compiler_object_set::RegisterAllocator,
    target: Register,
    tapped: bool,
) -> [Operation; 2] {
    let state = registers.next(ValueType::Bool);
    [
        Operation::ConstBool {
            out: state,
            value: tapped,
        },
        Operation::ApplyAction {
            kind: ActionKind::SetObjectTapped,
            inputs: vec![target, state],
            continuation_slot: None,
            item_bound: 1,
        },
    ]
}
