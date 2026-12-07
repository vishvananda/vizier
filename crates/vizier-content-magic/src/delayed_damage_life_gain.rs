//! Canonical programs for a target's damage events watched through this turn.
use std::collections::BTreeSet;
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, DurationKind, IR_VERSION, Operation, Program,
    ProgramKind, ProposalKind, Register, ValueType,
};

#[must_use]
pub fn registration_program() -> Program {
    let target = Register::new(0, ValueType::Target);
    let ability = Register::new(1, ValueType::Ability);
    let duration = Register::new(2, ValueType::Duration);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target, ability],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::TargetValidation,
            Capability::CoreAction(ActionKind::CreateDelayedTriggeredAbility),
        ]),
        operations: vec![
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::ConstDuration {
                out: duration,
                value: DurationKind::UntilEndOfTurn,
            },
            Operation::ApplyAction {
                kind: ActionKind::CreateDelayedTriggeredAbility,
                inputs: vec![ability, target, duration],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

#[must_use]
pub fn payload_program() -> Program {
    let player = Register::new(0, ValueType::Player);
    let amount = Register::new(1, ValueType::Int);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![player, amount],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::LifeChangeProposal]),
        operations: vec![
            Operation::ProposeEvent {
                kind: ProposalKind::LifeChange,
                inputs: vec![player, amount],
            },
            Operation::Return,
        ],
    }
}

/// Recognize the linked observer and its complete producing program.
#[must_use]
pub fn is_linked_payload(
    catalog: &crate::DefinitionCatalog,
    ability: &crate::AbilityDefinition,
) -> bool {
    if ability.kind != crate::AbilityKind::Triggered
        || !ability
            .link
            .is_some_and(|link| link.role == crate::AbilityLinkRole::Pair)
        || !ability.trigger.as_ref().is_some_and(|trigger| {
            trigger.event == crate::TriggerEventKind::Damage
                && trigger.subject == crate::TriggerSubject::Source
                && trigger.object_filter.is_none()
                && trigger.step.is_none()
                && trigger.captures.is_empty()
        })
        || ability
            .programs
            .resolution
            .and_then(|id| catalog.program(id))
            != Some(&payload_program())
    {
        return false;
    }
    let Some(caller) = catalog
        .linked_ability_with_role(ability.id, crate::AbilityLinkRole::LinkedReference)
        .and_then(|id| catalog.ability(id))
    else {
        return false;
    };
    caller.owner == ability.owner
        && catalog.linked_ability_pair(caller.id) == Some(ability.id)
        && caller
            .programs
            .resolution
            .and_then(|id| catalog.program(id))
            == Some(&registration_program())
}
