use super::{NoQueries, ProgramEffect, RuntimeValue, evaluate};
use std::collections::BTreeSet;
use vizier_core::PlayerId;
use vizier_rules::{
    Capability, Operation, Program, ProgramKind, ProposalKind, Register, RulesetBuilder, ValueType,
};

pub(super) fn zero_draw_is_event_free_and_preserves_following_effects() {
    let player = Register::new(0, ValueType::Player);
    let count = Register::new(1, ValueType::Int);
    let loss = Register::new(2, ValueType::Int);
    let program = Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![player, count],
        captures: vec![],
        required_capabilities: BTreeSet::from([
            Capability::DrawProposal,
            Capability::LifeChangeProposal,
        ]),
        operations: vec![
            Operation::ProposeEvent {
                kind: ProposalKind::Draw,
                inputs: vec![player, count],
            },
            Operation::ConstInt {
                out: loss,
                value: -1,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::LifeChange,
                inputs: vec![player, loss],
            },
            Operation::Return,
        ],
    };
    let mut builder = RulesetBuilder::default();
    for capability in &program.required_capabilities {
        builder.provide_capability(*capability);
    }
    let ruleset = builder.freeze().unwrap();
    assert_eq!(
        evaluate(
            &NoQueries,
            &ruleset,
            &program,
            vec![RuntimeValue::Player(PlayerId(1)), RuntimeValue::Int(0)]
        ),
        Ok(vec![ProgramEffect::LifeChange {
            player: PlayerId(1),
            amount: -1
        }])
    );
    assert_eq!(
        evaluate(
            &NoQueries,
            &ruleset,
            &program,
            vec![RuntimeValue::Player(PlayerId(1)), RuntimeValue::Int(-1)]
        ),
        Err(super::EvaluationError::InvalidDrawCount(-1))
    );
}
