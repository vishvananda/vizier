//! Exact typed entry instruction retaining the enchanted creature's incarnation.
use std::collections::BTreeSet;
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    ProposalKind, QueryKind, Register, ValueType,
};

#[must_use]
pub fn program(tap_attached: bool) -> Program {
    let controller = Register::new(1, ValueType::Player);
    let attached = Register::new(0, ValueType::Object);
    let power = Register::new(3, ValueType::Int);
    let zero = Register::new(4, ValueType::Int);
    let amount = Register::new(5, ValueType::Int);
    let attached_target = Register::new(6, ValueType::Target);
    let tapped = Register::new(7, ValueType::Bool);
    let mut operations = Vec::new();
    let mut required_capabilities =
        BTreeSet::from([Capability::StateQuery, Capability::DamageProposal]);
    if tap_attached {
        required_capabilities.insert(Capability::CoreAction(ActionKind::SetObjectTapped));
        operations.extend([
            Operation::AsTarget {
                out: attached_target,
                input: attached,
            },
            Operation::ConstBool {
                out: tapped,
                value: true,
            },
            Operation::ApplyAction {
                kind: ActionKind::SetObjectTapped,
                inputs: vec![attached_target, tapped],
                continuation_slot: None,
                item_bound: 1,
            },
        ]);
    }
    operations.extend([
        Operation::Capture {
            capture_tag: vizier_rules::DAMAGE_SOURCE_CAPTURE,
            value: attached,
        },
        Operation::Query {
            out: power,
            kind: QueryKind::ObjectPower,
            inputs: vec![attached],
        },
        Operation::ConstInt {
            out: zero,
            value: 0,
        },
        Operation::CheckedSubtractFloorZero {
            out: amount,
            left: power,
            right: zero,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::Damage,
            inputs: vec![controller, amount],
        },
        Operation::Return,
    ]);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![attached, controller],
        captures: vec![vizier_rules::CaptureSpec {
            tag: vizier_rules::DAMAGE_SOURCE_CAPTURE,
            kind: vizier_rules::CaptureKind::SourceAtCreation,
            value_type: ValueType::Object,
        }],
        required_capabilities,
        operations,
    }
}

/// The pinned entry instruction, separately from ordinary attachment queries.
#[must_use]
pub fn is_program(value: &Program) -> bool {
    *value == program(true)
}

#[must_use]
pub fn is_ability(catalog: &crate::DefinitionCatalog, ability: &crate::AbilityDefinition) -> bool {
    ability.kind == crate::AbilityKind::Triggered
        && ability
            .traits
            .contains(&crate::AbilityTrait::UsesAttachedObject)
        && ability.trigger.as_ref().is_some_and(|trigger| {
            trigger.event == crate::TriggerEventKind::ZoneChange
                && trigger.subject == crate::TriggerSubject::Source
                && trigger.to_zone == Some(crate::AbilityZone::Battlefield)
                && trigger.captures.is_empty()
        })
        && ability
            .programs
            .resolution
            .and_then(|id| catalog.program(id))
            .is_some_and(is_program)
}
