//! The Magic kinship envelope, shared by lowering and its structural decoder.
use vizier_rules::{ActionKind, Operation, QueryKind, Register, SelectorKind, ValueType};

#[must_use]
pub fn prefix() -> Vec<Operation> {
    crate::inspection::prefix(crate::inspection::Test::SharesSourceCreatureType)
}

/// Recognize the one-card opponent discard tail after register relocation.
/// Reconstructors must not replay an arbitrary effect merely sharing the prefix.
#[must_use]
pub fn is_discard(program: &vizier_rules::Program) -> bool {
    use vizier_rules::{IterationAuthority, ProgramKind};
    let controller = Register::new(1, ValueType::Player);
    let players = Register::new(17, ValueType::PlayerSet);
    let player = Register::new(18, ValueType::Player);
    let opponent = Register::new(19, ValueType::Bool);
    let bound = vizier_rules::MAXIMUM_BOUNDED_ITEMS;
    let mut expected = prefix();
    expected.extend([
        Operation::Select {
            out: players,
            selector: SelectorKind::PlayersInTurnOrder,
            inputs: vec![],
            maximum: bound,
        },
        Operation::ForEach {
            collection: players,
            item: player,
            maximum: bound,
            authority: IterationAuthority::FiniteCollection,
            operations: vec![
                Operation::Query {
                    out: opponent,
                    kind: QueryKind::PlayersAreOpponents,
                    inputs: vec![controller, player],
                },
                Operation::If {
                    condition: opponent,
                    then_operations: vec![Operation::ApplyAction {
                        kind: ActionKind::DiscardChosen,
                        inputs: vec![player, player],
                        continuation_slot: Some(2),
                        item_bound: bound,
                    }],
                    else_operations: vec![],
                },
            ],
        },
        Operation::Return,
    ]);
    program.kind == ProgramKind::TriggerResolution
        && program.parameters == [Register::new(0, ValueType::Object), controller]
        && program.captures.is_empty()
        && program.operations == expected
}
