//! Magic's typed counted-reveal plan, built from shared selection and proposals.
use vizier_rules::{
    ActionKind, IterationAuthority, MAXIMUM_BOUNDED_ITEMS, Operation, ProposalKind, QueryKind,
    Register, SelectorKind, ValueType,
};

pub const CONTROLLER: Register = Register::new(1, ValueType::Player);
pub const COUNT: Register = Register::new(7, ValueType::Int);
pub const DEFINITION: Register = Register::new(0, ValueType::Definition);

#[must_use]
pub fn prefix() -> Vec<Operation> {
    let players = Register::new(2, ValueType::PlayerSet);
    let one = Register::new(3, ValueType::Int);
    let tops = Register::new(4, ValueType::ObjectSet);
    let land = Register::new(5, ValueType::Int);
    let nonlands = Register::new(6, ValueType::ObjectSet);
    vec![
        Operation::Select {
            out: players,
            selector: SelectorKind::PlayersInTurnOrder,
            inputs: vec![],
            maximum: MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::ConstInt { out: one, value: 1 },
        Operation::Select {
            out: tops,
            selector: SelectorKind::TopLibraryCardsOfPlayers,
            inputs: vec![players, one],
            maximum: MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::Reveal,
            inputs: vec![tops, players],
        },
        Operation::ConstInt {
            out: land,
            value: i64::from(crate::PermanentType::Land.runtime_bit()),
        },
        Operation::Select {
            out: nonlands,
            selector: SelectorKind::ObjectsInSetWithoutCardType,
            inputs: vec![tops, land],
            maximum: MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::Query {
            out: COUNT,
            kind: QueryKind::ObjectSetSize,
            inputs: vec![nonlands],
        },
    ]
}

#[must_use]
pub fn token_reward() -> Vec<Operation> {
    vec![Operation::ProposeEvent {
        kind: ProposalKind::CreateToken,
        inputs: vec![DEFINITION, CONTROLLER, COUNT],
    }]
}

#[must_use]
pub fn mana_life_reward(color: crate::ManaColor, life: u16) -> Vec<Operation> {
    let kind = Register::new(8, ValueType::Int);
    let per_match = Register::new(9, ValueType::Int);
    let life_amount = Register::new(10, ValueType::Int);
    vec![
        Operation::ConstInt {
            out: kind,
            value: i64::from(color as u8),
        },
        Operation::ApplyAction {
            kind: ActionKind::AddResource,
            inputs: vec![CONTROLLER, kind, COUNT],
            continuation_slot: None,
            item_bound: MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::ConstInt {
            out: per_match,
            value: i64::from(life),
        },
        Operation::CheckedMultiply {
            out: life_amount,
            left: COUNT,
            right: per_match,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::LifeChange,
            inputs: vec![CONTROLLER, life_amount],
        },
    ]
}

#[must_use]
pub fn suffix() -> Vec<Operation> {
    let player = Register::new(11, ValueType::Player);
    vec![
        Operation::ForEach {
            collection: Register::new(2, ValueType::PlayerSet),
            item: player,
            maximum: MAXIMUM_BOUNDED_ITEMS,
            authority: IterationAuthority::FiniteCollection,
            operations: vec![Operation::ProposeEvent {
                kind: ProposalKind::Draw,
                inputs: vec![player, Register::new(3, ValueType::Int)],
            }],
        },
        Operation::Return,
    ]
}
