//! Damage resolution from a captured attached-creature damage event.

use std::collections::BTreeSet;
use vizier_rules::{
    CONTINUATION_VERSION, Capability, CaptureKind, CaptureSpec, DAMAGE_SOURCE_CAPTURE, IR_VERSION,
    Operation, Program, ProgramKind, ProposalKind, QueryKind, Register, ValueType,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Recipient {
    /// The ability source deals the damage to the observed creature.
    AttachedObject,
    /// The observed creature deals the damage to its controller.
    SubjectController,
    /// The ability source deals the damage to the observed creature's controller.
    SourceToSubjectController,
}

pub(crate) fn program(recipient: Recipient) -> Program {
    let subject = Register::new(0, ValueType::Object);
    let amount = Register::new(1, ValueType::Int);
    let (target, mut operations, required_capabilities) = match recipient {
        Recipient::AttachedObject => {
            let target = Register::new(2, ValueType::Target);
            (
                target,
                vec![Operation::AsTarget {
                    out: target,
                    input: subject,
                }],
                BTreeSet::from([Capability::DamageProposal]),
            )
        }
        Recipient::SourceToSubjectController => {
            let controller = Register::new(2, ValueType::Player);
            let target = Register::new(3, ValueType::Target);
            (
                target,
                vec![
                    Operation::Query {
                        out: controller,
                        kind: QueryKind::Controller,
                        inputs: vec![subject],
                    },
                    Operation::AsTarget {
                        out: target,
                        input: controller,
                    },
                ],
                BTreeSet::from([Capability::ControllerQuery, Capability::DamageProposal]),
            )
        }
        Recipient::SubjectController => {
            let controller = Register::new(2, ValueType::Player);
            let target = Register::new(3, ValueType::Target);
            (
                target,
                vec![
                    Operation::Capture {
                        capture_tag: DAMAGE_SOURCE_CAPTURE,
                        value: subject,
                    },
                    Operation::Query {
                        out: controller,
                        kind: QueryKind::Controller,
                        inputs: vec![subject],
                    },
                    Operation::AsTarget {
                        out: target,
                        input: controller,
                    },
                ],
                BTreeSet::from([Capability::ControllerQuery, Capability::DamageProposal]),
            )
        }
    };
    operations.extend([
        Operation::ProposeEvent {
            kind: ProposalKind::Damage,
            inputs: vec![target, amount],
        },
        Operation::Return,
    ]);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![subject, amount],
        captures: if recipient == Recipient::SubjectController {
            vec![CaptureSpec {
                tag: DAMAGE_SOURCE_CAPTURE,
                kind: CaptureKind::SourceAtCreation,
                value_type: ValueType::Object,
            }]
        } else {
            Vec::new()
        },
        required_capabilities,
        operations,
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn attached_damage_is_proposed_to_the_captured_creature() {
        let program = program(Recipient::AttachedObject);
        let subject = Register::new(0, ValueType::Object);
        let amount = Register::new(1, ValueType::Int);
        let target = Register::new(2, ValueType::Target);
        assert_eq!(program.parameters, vec![subject, amount]);
        assert!(matches!(
            program.operations.as_slice(),
            [
                Operation::AsTarget { out, input },
                Operation::ProposeEvent {
                    kind: ProposalKind::Damage,
                    inputs,
                },
                Operation::Return,
            ] if *out == target && *input == subject && inputs == &vec![target, amount]
        ));
    }

    pub(crate) fn attached_damage_controller_is_queried_from_the_captured_creature() {
        let program = program(Recipient::SubjectController);
        let subject = Register::new(0, ValueType::Object);
        let amount = Register::new(1, ValueType::Int);
        let controller = Register::new(2, ValueType::Player);
        let target = Register::new(3, ValueType::Target);
        assert_eq!(program.parameters, vec![subject, amount]);
        assert!(
            program
                .required_capabilities
                .contains(&Capability::ControllerQuery)
        );
        assert!(matches!(
            program.operations.as_slice(),
            [
                Operation::Capture { capture_tag: DAMAGE_SOURCE_CAPTURE, value },
                Operation::Query {
                    out,
                    kind: QueryKind::Controller,
                    inputs,
                },
                Operation::AsTarget { out: target_out, input },
                Operation::ProposeEvent {
                    kind: ProposalKind::Damage,
                    inputs: proposal_inputs,
                },
                Operation::Return,
            ] if *value == subject && *out == controller
                && inputs == &vec![subject]
                && *target_out == target
                && *input == controller
                && proposal_inputs == &vec![target, amount]
        ));
    }
}
