//! A combat observation captures both creatures. Destruction uses the other
//! creature, and the delayed reward uses the original combatant.
use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, CaptureKind, CaptureSpec, DurationKind,
    IR_VERSION, Operation, Program, ProgramKind, Register, ScheduleBoundaryKind, ScheduleStep,
    ValueType,
};

use crate::{
    AbilityDefinition, AbilityLinkRole, DefinitionCatalog, TriggerEventKind, TriggerSubject,
};

const OTHER: u16 = 0;
pub const COMBATANT: u16 = 1;

fn capture(tag: u16) -> CaptureSpec {
    CaptureSpec {
        tag,
        kind: CaptureKind::LockedTarget,
        value_type: ValueType::Object,
    }
}

#[must_use]
pub fn observe_combat() -> Program {
    let other = Register::new(0, ValueType::Object);
    let combatant = Register::new(1, ValueType::Object);
    let ability = Register::new(2, ValueType::Ability);
    let boundary = Register::new(3, ValueType::ScheduleBoundary);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![other, combatant, ability],
        captures: vec![capture(OTHER), capture(COMBATANT)],
        required_capabilities: BTreeSet::from([Capability::CoreAction(
            ActionKind::ScheduleProgram,
        )]),
        operations: vec![
            Operation::Capture {
                capture_tag: OTHER,
                value: other,
            },
            Operation::Capture {
                capture_tag: COMBATANT,
                value: combatant,
            },
            Operation::ConstScheduleBoundary {
                out: boundary,
                value: ScheduleBoundaryKind::any(ScheduleStep::EndOfCombat),
            },
            Operation::ApplyAction {
                kind: ActionKind::ScheduleProgram,
                inputs: vec![ability, boundary],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

#[must_use]
pub fn destroy_and_arm() -> Program {
    let target = Register::new(0, ValueType::Target);
    let combatant = Register::new(1, ValueType::Object);
    let ability = Register::new(2, ValueType::Ability);
    let regeneration_allowed = Register::new(3, ValueType::Bool);
    let duration = Register::new(4, ValueType::Duration);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![target, combatant, ability],
        captures: vec![capture(COMBATANT)],
        required_capabilities: BTreeSet::from([Capability::CoreAction(
            ActionKind::ArmDelayedTriggerAfterTargetDestruction,
        )]),
        operations: vec![
            Operation::Capture {
                capture_tag: COMBATANT,
                value: combatant,
            },
            Operation::ConstBool {
                out: regeneration_allowed,
                value: true,
            },
            Operation::ConstDuration {
                out: duration,
                value: DurationKind::Permanent,
            },
            Operation::ApplyAction {
                kind: ActionKind::ArmDelayedTriggerAfterTargetDestruction,
                inputs: vec![target, ability, regeneration_allowed, duration],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

#[must_use]
pub fn is_observer(catalog: &DefinitionCatalog, ability: &AbilityDefinition) -> bool {
    ability
        .link
        .is_some_and(|link| link.role == AbilityLinkRole::LinkedReference)
        && ability.trigger.as_ref().is_some_and(|trigger| {
            trigger.event == TriggerEventKind::CombatBlock
                && trigger.subject == TriggerSubject::AttachedObject
                && trigger.captures.is_empty()
                && trigger.additional_events.is_empty()
        })
        && ability
            .programs
            .resolution
            .and_then(|id| catalog.program(id))
            .is_some_and(is_observation)
}

#[must_use]
pub fn is_observation(program: &Program) -> bool {
    static PROGRAM: std::sync::OnceLock<Program> = std::sync::OnceLock::new();
    program == PROGRAM.get_or_init(observe_combat)
}

#[must_use]
pub fn is_destruction(program: &Program) -> bool {
    static PROGRAM: std::sync::OnceLock<Program> = std::sync::OnceLock::new();
    program == PROGRAM.get_or_init(destroy_and_arm)
}

#[must_use]
pub fn is_reward(catalog: &DefinitionCatalog, ability: &AbilityDefinition) -> bool {
    ability
        .link
        .is_some_and(|link| link.role == crate::DELAYED_FOLLOWUP_LINK_ROLE)
        && ability.trigger.as_ref().is_some_and(|trigger| {
            trigger.event == TriggerEventKind::StepOrPhase
                && trigger.step == Some(crate::TriggerStep::End)
                && trigger.subject == TriggerSubject::Any
                && trigger.additional_events.is_empty()
                && trigger.captures.is_empty()
        })
        && catalog
            .linked_ability_with_role(ability.id, AbilityLinkRole::Pair)
            .and_then(|id| catalog.ability(id))
            .and_then(|pair| pair.programs.resolution)
            .and_then(|id| catalog.program(id))
            .is_some_and(is_destruction)
}
