//! Adjacent temporary control and optional attached Role creation are one spell.

use crate::{AbilityKind, AbilitySpec, EffectDuration, EffectRecipient, EffectSpec, PermanentType};
use vizier_rules::{
    ActionKind, Capability, IterationAuthority, Operation, Program, Register, SelectorKind,
    ValueType,
};

fn is_temporary_control(
    targets: &[crate::TargetSpec],
    effects: &[EffectSpec],
    duration: Option<&EffectDuration>,
) -> bool {
    duration == Some(&EffectDuration::UntilEndOfTurn)
        && matches!(
            targets,
            [target]
                if target.minimum == 1
                    && target.maximum == 1
                    && target.predicate
                        == crate::TargetSpecPredicate::PermanentTypes(vec![PermanentType::Creature])
        )
        && matches!(
            effects,
            [
                EffectSpec::SetController {
                    recipient: EffectRecipient::Target,
                    controller: crate::EffectPlayer::AbilityController,
                },
                EffectSpec::SetTapped {
                    tapped: false,
                    recipient: EffectRecipient::Target,
                },
                EffectSpec::GrantKeyword {
                    keyword: crate::GrantedKeyword::Haste,
                    recipient: EffectRecipient::Target,
                },
            ]
        )
}

fn is_optional_role_creation(
    targets: &[crate::TargetSpec],
    effects: &[EffectSpec],
    duration: Option<&EffectDuration>,
) -> bool {
    duration.is_none()
        && matches!(
            targets,
            [target]
                if target.minimum == 0
                    && target.maximum == 1
                    && target.predicate
                        == crate::TargetSpecPredicate::PermanentTypes(vec![PermanentType::Creature])
        )
        && matches!(
            effects,
            [EffectSpec::Primitive(
                crate::EffectPrimitive::TokenCreationAttached {
                    recipient: EffectRecipient::Target,
                    trigger: None,
                    ..
                }
            )]
        )
}

fn primary_spec(spec: &AbilitySpec) -> Option<AbilitySpec> {
    if spec.kind != AbilityKind::Spell
        || spec.targets.len() != 2
        || spec.mode_choice.is_some()
        || spec.resolution_payment.is_some()
        || spec.resolution_sacrifice.is_some()
        || spec.resolution_object_choice.is_some()
        || !spec.resolution_objects.is_empty()
        || !spec.resolution_mana_spend_restrictions.is_empty()
        || !is_temporary_control(
            &spec.targets[..1],
            &spec.effects[..spec.effects.len().min(3)],
            spec.duration.as_ref(),
        )
        || !is_optional_role_creation(&spec.targets[1..], spec.effects.get(3..)?, None)
        || spec.effects.len() != 4
    {
        return None;
    }
    let mut primary = spec.clone();
    primary.targets.truncate(1);
    primary.effects.truncate(3);
    Some(primary)
}

pub(crate) fn lower(spec: &AbilitySpec) -> Option<Program> {
    let control = primary_spec(spec)?;
    let mut program = crate::compiler_temporary_control::lower(&control)?;
    let ability = *program
        .parameters
        .iter()
        .find(|register| register.value_type == ValueType::Ability)?;
    let controller = *program
        .parameters
        .iter()
        .find(|register| register.value_type == ValueType::Player)?;
    let next = crate::compiler_schedule::plan::maximum_register_index(&program).checked_add(1)?;
    let group = Register::new(next, ValueType::Int);
    let targets = Register::new(next.checked_add(1)?, ValueType::TargetSet);
    let role_target = Register::new(next.checked_add(2)?, ValueType::Target);
    let definition = Register::new(next.checked_add(3)?, ValueType::Definition);
    if program.operations.pop()? != Operation::Return {
        return None;
    }
    program.parameters.push(definition);
    program.required_capabilities.extend([
        Capability::CandidateSelection,
        Capability::TargetValidation,
        Capability::CoreAction(ActionKind::TokenCreationAttached),
        Capability::CreateTokenProposal,
    ]);
    program.operations.extend([
        Operation::ConstInt {
            out: group,
            value: 2,
        },
        Operation::Select {
            out: targets,
            selector: SelectorKind::LegalTargetsInGroup,
            inputs: vec![ability, group],
            maximum: 1,
        },
        Operation::ForEach {
            collection: targets,
            item: role_target,
            maximum: 1,
            authority: IterationAuthority::FiniteCollection,
            operations: vec![
                Operation::ValidateTarget {
                    target: role_target,
                    target_spec: 2,
                },
                Operation::ApplyAction {
                    kind: ActionKind::TokenCreationAttached,
                    inputs: vec![role_target, definition, controller],
                    continuation_slot: None,
                    item_bound: 1,
                },
            ],
        },
        Operation::Return,
    ]);
    Some(program)
}

pub(crate) fn primary(spec: &AbilitySpec) -> Option<AbilitySpec> {
    primary_spec(spec)
}
