//! A delayed combat-pair observation grants a keyword to its retained object.
use std::collections::BTreeSet;
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, CaptureKind, CaptureSpec, DurationKind,
    IR_VERSION, Operation, Program, ProgramKind, Register, ValueType,
};

#[must_use]
pub fn resolution(keyword: i64) -> Program {
    let subject = Register::new(0, ValueType::Object);
    let ability = Register::new(1, ValueType::Ability);
    let target = Register::new(2, ValueType::Target);
    let duration = Register::new(3, ValueType::Duration);
    let value = Register::new(4, ValueType::Int);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![subject, ability],
        captures: vec![
            CaptureSpec {
                tag: 0,
                kind: CaptureKind::LockedTarget,
                value_type: ValueType::Target,
            },
            CaptureSpec {
                tag: 1,
                kind: CaptureKind::ChosenValue,
                value_type: ValueType::Int,
            },
        ],
        required_capabilities: BTreeSet::from([Capability::CoreAction(
            ActionKind::CreateContinuousEffect,
        )]),
        operations: vec![
            Operation::AsTarget {
                out: target,
                input: subject,
            },
            Operation::Capture {
                capture_tag: 0,
                value: target,
            },
            Operation::ConstInt {
                out: value,
                value: keyword,
            },
            Operation::Capture {
                capture_tag: 1,
                value,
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
            Operation::Return,
        ],
    }
}

#[must_use]
pub fn keyword(program: &Program) -> Option<i64> {
    let Operation::ConstInt { value, .. } = program.operations.get(2)? else {
        return None;
    };
    (program == &resolution(*value)).then_some(*value)
}

/// The paired payload and its registration must agree on the retained event
/// object and the lifetime of the subscription.
#[must_use]
pub fn valid_linked(
    catalog: &crate::DefinitionCatalog,
    ability: &crate::AbilityDefinition,
) -> bool {
    use crate::{AbilityKind, AbilityLinkRole, TriggerEventKind, TriggerSubject};
    let Some(trigger) = ability.trigger.as_ref() else {
        return false;
    };
    if ability.kind != AbilityKind::Triggered
        || !ability
            .link
            .is_some_and(|link| link.role == AbilityLinkRole::Pair)
        || trigger.event != TriggerEventKind::BecomesBlocking
        || trigger.additional_events != [TriggerEventKind::BecomesBlocked]
        || trigger.subject != TriggerSubject::Source
        || !trigger.captures.is_empty()
        || ability
            .programs
            .resolution
            .and_then(|id| catalog.program(id))
            .and_then(keyword)
            .and_then(crate::GrantedKeyword::from_runtime_tag)
            .is_none()
    {
        return false;
    }
    let Some(source) = catalog
        .linked_ability_with_role(ability.id, AbilityLinkRole::LinkedReference)
        .and_then(|id| catalog.ability(id))
    else {
        return false;
    };
    if source.owner != ability.owner
        || source
            .link
            .zip(ability.link)
            .is_none_or(|(a, b)| a.group != b.group)
        || catalog.linked_ability_pair(source.id) != Some(ability.id)
    {
        return false;
    }
    let [contribution] = source.programs.continuous.as_slice() else {
        return false;
    };
    if catalog
        .program(*contribution)
        .and_then(|program| crate::decode_static_operation(program).ok())
        != Some(crate::StaticOperation::GrantCapturedKeyword {
            target_capture: 0,
            keyword_capture: 1,
        })
    {
        return false;
    }
    let Some(program) = source
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
    else {
        return false;
    };
    let [object, armed] = program.parameters.as_slice() else {
        return false;
    };
    let [
        Operation::ConstDuration {
            out: duration,
            value: DurationKind::UntilEndOfCombat,
        },
        Operation::AsTarget { out: target, input },
        Operation::ApplyAction {
            kind: ActionKind::CreateDelayedTriggeredAbility,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return false;
    };
    program.kind == ProgramKind::TriggerResolution
        && object.value_type == ValueType::Object
        && armed.value_type == ValueType::Ability
        && target.value_type == ValueType::Target
        && duration.value_type == ValueType::Duration
        && input == object
        && inputs.as_slice() == [*armed, *target, *duration]
        && [object.index, armed.index, target.index, duration.index]
            .iter()
            .copied()
            .collect::<BTreeSet<_>>()
            .len()
            == 4
}

#[must_use]
pub fn valid_if_pair(
    catalog: &crate::DefinitionCatalog,
    ability: &crate::AbilityDefinition,
) -> bool {
    let pair = ability
        .link
        .is_some_and(|link| link.role == crate::AbilityLinkRole::Pair)
        && ability.trigger.as_ref().is_some_and(|trigger| {
            trigger.event == crate::TriggerEventKind::BecomesBlocking
                && trigger.additional_events == [crate::TriggerEventKind::BecomesBlocked]
                && trigger.subject == crate::TriggerSubject::Source
        });
    !pair || valid_linked(catalog, ability)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pair_keyword_program_requires_the_retained_object_and_turn_duration() {
        let program = resolution(7);
        assert_eq!(keyword(&program), Some(7));
        let mut wrong = program.clone();
        if let Operation::ConstDuration { value, .. } = &mut wrong.operations[4] {
            *value = DurationKind::UntilEndOfCombat;
        }
        assert_eq!(keyword(&wrong), None);
        wrong = program;
        if let Operation::AsTarget { input, .. } = &mut wrong.operations[0] {
            *input = Register::new(4, ValueType::Object);
        }
        assert_eq!(keyword(&wrong), None);
    }
}
