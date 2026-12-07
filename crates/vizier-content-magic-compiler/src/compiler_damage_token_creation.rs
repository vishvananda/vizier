//! Lower a damage trigger that creates one token per captured damage.
use crate::TriggerPlayer;
use std::collections::BTreeSet;
use vizier_rules::{
    Capability, Operation, Program, ProgramKind, ProposalKind, Register, ValueType,
};

pub(super) fn program(player: TriggerPlayer) -> Option<Program> {
    if !matches!(
        player,
        TriggerPlayer::SubjectController | TriggerPlayer::AbilityController
    ) {
        return None;
    }
    let amount = Register::new(1, ValueType::Int);
    let definition = Register::new(2, ValueType::Definition);
    let mut required_capabilities = BTreeSet::from([Capability::CreateTokenProposal]);
    let (recipient, parameters, mut operations) = if player == TriggerPlayer::SubjectController {
        let subject = Register::new(0, ValueType::Object);
        let controller = Register::new(3, ValueType::Player);
        required_capabilities.insert(Capability::ControllerQuery);
        (
            controller,
            vec![subject, amount, definition],
            vec![Operation::Query {
                out: controller,
                kind: vizier_rules::QueryKind::Controller,
                inputs: vec![subject],
            }],
        )
    } else {
        let controller = Register::new(0, ValueType::Player);
        (controller, vec![controller, amount, definition], Vec::new())
    };
    operations.extend([
        Operation::ProposeEvent {
            kind: ProposalKind::CreateToken,
            inputs: vec![definition, recipient, amount],
        },
        Operation::Return,
    ]);
    Some(Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters,
        captures: Vec::new(),
        required_capabilities,
        operations,
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use vizier_rules::Operation;

    pub(crate) fn subject_controller_gets_one_token_per_captured_damage() {
        let program = program(TriggerPlayer::SubjectController).expect("supported recipient");
        let subject = Register::new(0, ValueType::Object);
        let amount = Register::new(1, ValueType::Int);
        let definition = Register::new(2, ValueType::Definition);
        let controller = Register::new(3, ValueType::Player);
        assert_eq!(program.parameters, vec![subject, amount, definition]);
        assert!(
            program
                .required_capabilities
                .contains(&Capability::ControllerQuery)
        );
        assert!(matches!(
            program.operations.as_slice(),
            [
                Operation::Query {
                    out,
                    kind: vizier_rules::QueryKind::Controller,
                    inputs,
                },
                Operation::ProposeEvent {
                    kind: ProposalKind::CreateToken,
                    inputs: proposal_inputs,
                },
                Operation::Return,
            ] if *out == controller
                && inputs == &vec![subject]
                && proposal_inputs == &vec![definition, controller, amount]
        ));
    }

    pub(crate) fn ability_controller_and_damage_amount_follow_event_parameters() {
        let program = program(TriggerPlayer::AbilityController).expect("supported recipient");
        let controller = Register::new(0, ValueType::Player);
        let amount = Register::new(1, ValueType::Int);
        let definition = Register::new(2, ValueType::Definition);
        assert_eq!(program.parameters, vec![controller, amount, definition]);
        assert!(matches!(
            program.operations.as_slice(),
            [
                Operation::ProposeEvent {
                    kind: ProposalKind::CreateToken,
                    inputs,
                },
                Operation::Return,
            ] if inputs == &vec![definition, controller, amount]
        ));
    }
}
