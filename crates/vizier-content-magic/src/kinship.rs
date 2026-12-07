//! The Magic kinship envelope, shared by lowering and its structural decoder.
use vizier_rules::{
    ActionKind, DecisionKind, Operation, QueryKind, RegionKind, Register, SelectorKind, ValueType,
};

#[must_use]
pub fn prefix() -> Vec<Operation> {
    let source = Register::new(0, ValueType::Object);
    let player = Register::new(1, ValueType::Player);
    let options = Register::new(2, ValueType::DecisionOptionSet);
    let looked = Register::new(3, ValueType::Bool);
    let matching = Register::new(4, ValueType::Bool);
    let revealed = Register::new(5, ValueType::Bool);
    let count = Register::new(6, ValueType::Int);
    let library = Register::new(7, ValueType::Region);
    let top = Register::new(8, ValueType::ObjectSet);
    let viewers = Register::new(9, ValueType::PlayerSet);
    let mut operations = choice(player, options, looked, 0);
    operations.extend([
        proceed_if(looked),
        Operation::ConstInt {
            out: count,
            value: 1,
        },
        Operation::ApplyAction {
            kind: ActionKind::InspectLibraryTop,
            inputs: vec![player, player, count],
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Query {
            out: matching,
            kind: QueryKind::LibraryTopSharesSourceCreatureType,
            inputs: vec![source, player],
        },
        proceed_if(matching),
    ]);
    operations.extend(choice(
        player,
        Register::new(11, ValueType::DecisionOptionSet),
        revealed,
        1,
    ));
    operations.extend([
        proceed_if(revealed),
        Operation::ResolveRegion {
            out: library,
            kind: RegionKind::Library,
            owner: Some(player),
        },
        Operation::Select {
            out: top,
            selector: SelectorKind::TopObjectsInRegion,
            inputs: vec![library, count],
            maximum: 1,
        },
        Operation::Select {
            out: viewers,
            selector: SelectorKind::PlayersInTurnOrder,
            inputs: vec![],
            maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::ProposeEvent {
            kind: vizier_rules::ProposalKind::Reveal,
            inputs: vec![top, viewers],
        },
    ]);
    operations
}

fn proceed_if(condition: Register) -> Operation {
    Operation::If {
        condition,
        then_operations: vec![],
        else_operations: vec![Operation::Return],
    }
}

fn choice(player: Register, options: Register, out: Register, slot: u16) -> Vec<Operation> {
    vec![
        Operation::Select {
            out: options,
            selector: SelectorKind::BooleanOptions,
            inputs: vec![],
            maximum: 2,
        },
        Operation::Choose {
            out,
            player,
            options,
            kind: DecisionKind::Boolean,
            continuation_slot: slot,
            maximum: 1,
        },
    ]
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
