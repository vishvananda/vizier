//! Magic's entry energy followed by a cast-origin-conditioned exile/cast rule.

use std::collections::BTreeSet;
use vizier_rules::{
    ActionKind, Capability, CaptureKind, CaptureSpec, IntegerComparison, Operation, Program,
    ProgramKind, ProposalKind, Register, ValueType,
};

#[must_use]
pub fn program(count: u32) -> Program {
    let player = Register::new(0, ValueType::Player);
    let was_cast = Register::new(1, ValueType::Int);
    let target = Register::new(2, ValueType::Target);
    let counter = Register::new(3, ValueType::Int);
    let amount = Register::new(4, ValueType::Int);
    let one = Register::new(5, ValueType::Int);
    let condition = Register::new(6, ValueType::Bool);
    let limit = Register::new(7, ValueType::Int);
    let caster = Register::new(8, ValueType::Player);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![player, caster, was_cast],
        captures: vec![CaptureSpec {
            tag: 0,
            kind: CaptureKind::ControllerAtCreation,
            value_type: ValueType::Player,
        }],
        required_capabilities: BTreeSet::from([
            Capability::CounterChangeProposal,
            Capability::ZoneMoveProposal,
            Capability::PlayerDecision,
            Capability::CandidateSelection,
            Capability::RevealProposal,
            Capability::CoreAction(ActionKind::EnergyCast),
        ]),
        operations: vec![
            Operation::Capture {
                capture_tag: 0,
                value: player,
            },
            Operation::AsTarget {
                out: target,
                input: player,
            },
            Operation::ConstInt {
                out: counter,
                value: crate::CounterKind::Energy.runtime_tag(),
            },
            Operation::ConstInt {
                out: amount,
                value: i64::from(count),
            },
            Operation::ProposeEvent {
                kind: ProposalKind::CounterChange,
                inputs: vec![target, counter, amount],
            },
            Operation::ConstInt { out: one, value: 1 },
            Operation::CompareInt {
                out: condition,
                left: was_cast,
                right: one,
                comparison: IntegerComparison::Equal,
            },
            Operation::If {
                condition,
                then_operations: vec![
                    Operation::ConstInt {
                        out: limit,
                        value: i64::MAX,
                    },
                    Operation::ApplyAction {
                        kind: ActionKind::EnergyCast,
                        inputs: vec![player, caster, limit],
                        continuation_slot: Some(0),
                        item_bound: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
                    },
                ],
                else_operations: Vec::new(),
            },
            Operation::Return,
        ],
    }
}

#[must_use]
pub fn amount(program: &Program) -> Option<u32> {
    let Operation::ConstInt { value, .. } = program.operations.get(3)? else {
        return None;
    };
    let count = u32::try_from(*value).ok().filter(|count| *count > 0)?;
    (*program == self::program(count)).then_some(count)
}

#[must_use]
pub fn is_procedure(program: &Program) -> bool {
    amount(program).is_some()
}

pub(crate) fn valid_capture(
    ability: &crate::AbilityDefinition,
    catalog: &crate::DefinitionCatalog,
) -> bool {
    ability.trigger.as_ref().is_some_and(|trigger| {
        trigger.captures == [crate::TriggerCapture::SourceCastFromHand]
            && trigger.event == crate::TriggerEventKind::ZoneChange
            && trigger.subject == crate::TriggerSubject::Source
            && trigger.from_zone.is_none()
            && trigger.to_zone == Some(crate::AbilityZone::Battlefield)
            && trigger.intervening_condition.is_none()
            && ability.targets.is_empty()
            && ability
                .programs
                .resolution
                .and_then(|id| catalog.program(id))
                .is_some_and(is_procedure)
    })
}
