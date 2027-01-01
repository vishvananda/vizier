//! A private optional inspection can lead to another decision, including
//! a conditional reveal. The look alone never reveals or moves a card.
use vizier_rules::{
    ActionKind, DecisionKind, Operation, QueryKind, RegionKind, Register, SelectorKind, ValueType,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Test {
    SharesSourceCreatureType,
    CardType(crate::RegionCardType),
}

#[must_use]
pub fn look_prefix() -> Vec<Operation> {
    let player = Register::new(1, ValueType::Player);
    let options = Register::new(2, ValueType::DecisionOptionSet);
    let looked = Register::new(3, ValueType::Bool);
    let count = Register::new(6, ValueType::Int);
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
    ]);
    operations
}

#[must_use]
pub fn prefix(test: Test) -> Vec<Operation> {
    let mut operations = look_prefix();
    let source = Register::new(0, ValueType::Object);
    let player = Register::new(1, ValueType::Player);
    let matching = Register::new(4, ValueType::Bool);
    let revealed = Register::new(5, ValueType::Bool);
    let count = Register::new(6, ValueType::Int);
    let library = Register::new(7, ValueType::Region);
    let top = Register::new(8, ValueType::ObjectSet);
    let viewers = Register::new(9, ValueType::PlayerSet);
    let select_top = [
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
    ];
    match test {
        Test::SharesSourceCreatureType => operations.push(Operation::Query {
            out: matching,
            kind: QueryKind::LibraryTopSharesSourceCreatureType,
            inputs: vec![source, player],
        }),
        Test::CardType(kind) => {
            // Only the inspected object enters the predicate. An empty
            // library produces the empty set, so the reveal is never offered.
            let eligible = Register::new(12, ValueType::ObjectSet);
            let size = Register::new(13, ValueType::Int);
            operations.extend(select_top.clone());
            operations.extend([
                Operation::SelectMatching {
                    out: eligible,
                    objects: top,
                    predicate: vizier_rules::ObjectPredicate::CardTypes(kind.runtime_bit()),
                    inputs: vec![],
                    maximum: 1,
                },
                Operation::Query {
                    out: size,
                    kind: QueryKind::ObjectSetSize,
                    inputs: vec![eligible],
                },
                Operation::CompareInt {
                    out: matching,
                    left: size,
                    right: count,
                    comparison: vizier_rules::IntegerComparison::Equal,
                },
            ]);
        }
    }
    operations.push(proceed_if(matching));
    operations.extend(choice(
        player,
        Register::new(11, ValueType::DecisionOptionSet),
        revealed,
        1,
    ));
    operations.push(proceed_if(revealed));
    if test == Test::SharesSourceCreatureType {
        operations.extend(select_top);
    }
    operations.extend([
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
