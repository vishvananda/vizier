//! Non-hand cast quantities and source-counter doubling use ordinary query/proposal IR.
use crate::{CounterKind, NumberExpr, NumberQuery};
use vizier_rules::{
    Capability, Operation, Program, ProgramKind, ProposalKind, QueryKind, Register, ValueType,
};
#[must_use]
pub fn count() -> NumberExpr {
    NumberExpr::Extension(NumberQuery::ControllerNonhandSpellsCastThisTurn)
}
#[must_use]
pub fn count_plus_one() -> NumberExpr {
    NumberExpr::Add(Box::new(NumberExpr::Constant(1)), Box::new(count()))
}
#[must_use]
pub fn draw(kind: ProgramKind) -> Program {
    let controller = Register::new(0, ValueType::Player);
    let count = Register::new(1, ValueType::Int);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind,
        parameters: vec![controller],
        captures: vec![],
        required_capabilities: [Capability::StateQuery, Capability::DrawProposal].into(),
        operations: vec![
            Operation::Query {
                out: count,
                kind: QueryKind::PlayerNonhandSpellsCastThisTurn,
                inputs: vec![controller],
            },
            Operation::ProposeEvent {
                kind: ProposalKind::Draw,
                inputs: vec![controller, count],
            },
            Operation::Return,
        ],
    }
}
#[must_use]
pub fn double_source_counters(counter: CounterKind, kind: ProgramKind) -> Program {
    let source = Register::new(0, ValueType::Target);
    let counter_reg = Register::new(1, ValueType::Int);
    let count = Register::new(2, ValueType::Int);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind,
        parameters: vec![source],
        captures: vec![],
        required_capabilities: [Capability::StateQuery, Capability::CounterChangeProposal].into(),
        operations: vec![
            Operation::ConstInt {
                out: counter_reg,
                value: counter.runtime_tag(),
            },
            Operation::Query {
                out: count,
                kind: QueryKind::ObjectCounterCount,
                inputs: vec![source, counter_reg],
            },
            Operation::ProposeEvent {
                kind: ProposalKind::CounterChange,
                inputs: vec![source, counter_reg, count],
            },
            Operation::Return,
        ],
    }
}
