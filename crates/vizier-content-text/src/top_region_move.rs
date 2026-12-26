//! Counted top-of-region moves lower through shared selection and zone proposals.
use std::collections::BTreeSet;
use vizier_rules::{
    CONTINUATION_VERSION, Capability, IR_VERSION, IterationAuthority, Operation, Program,
    ProgramKind, ProposalKind, RegionKind, Register, SelectorKind, ValueType,
};

/// Build a simultaneous prefix move between caller-supplied regions. The caller admits
/// nonnegative constants or binds the variable parameter; `twice` doubles that
/// parameter with checked arithmetic. Selection remains bounded by the IR limit.
/// `asks_number` names the player on the selection, so that the rules that
/// replace the number of cards are asked.
/// # Panics
/// Panics if a constant is outside the unsigned 16-bit count domain.
#[must_use]
pub fn program(
    amount: crate::IntegerOperand,
    twice: bool,
    validate_target: bool,
    regions: [RegionKind; 2],
    asks_number: bool,
) -> Program {
    let count_value = match amount {
        crate::IntegerOperand::Constant(value) => u16::try_from(value).expect("admitted count"),
        crate::IntegerOperand::Parameter => vizier_rules::MAXIMUM_BOUNDED_ITEMS,
    };
    let mut parameters = Vec::new();
    let target = Register::new(0, ValueType::Player);
    let library = Register::new(1, ValueType::Region);
    let graveyard = Register::new(2, ValueType::Region);
    let count = Register::new(3, ValueType::Int);
    let mut operations = Vec::new();
    let mut required_capabilities = BTreeSet::from([
        Capability::CandidateSelection,
        Capability::RegionQuery,
        Capability::ZoneMoveProposal,
    ]);
    if validate_target {
        required_capabilities.insert(Capability::TargetValidation);
        operations.push(Operation::ValidateTarget {
            target,
            target_spec: 1,
        });
    }
    parameters.push(target);
    let scalar = if amount == crate::IntegerOperand::Parameter {
        let x = Register::new(7, ValueType::Int);
        parameters.push(x);
        if twice {
            operations.push(Operation::CheckedAdd {
                out: count,
                left: x,
                right: x,
            });
        }
        if twice { count } else { x }
    } else {
        count
    };
    operations.extend([
        Operation::ResolveRegion {
            out: library,
            kind: regions[0],
            owner: Some(target),
        },
        Operation::ResolveRegion {
            out: graveyard,
            kind: regions[1],
            owner: Some(target),
        },
    ]);
    let mut indices = 4..;
    operations.extend(move_operations(
        [library, graveyard],
        target,
        scalar,
        if asks_number {
            vizier_rules::MAXIMUM_BOUNDED_ITEMS
        } else {
            count_value
        },
        asks_number.then_some(target),
        |value_type| Register::new(indices.next().expect("register index"), value_type),
    ));
    operations.push(Operation::Return);
    if let crate::IntegerOperand::Constant(value) = amount {
        let index = operations
            .iter()
            .position(|op| matches!(op, Operation::Select { .. }))
            .expect("selection");
        operations.insert(index, Operation::ConstInt { out: count, value });
    }
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters,
        captures: Vec::new(),
        required_capabilities,
        operations,
    }
}

/// Select a bounded prefix using an already lowered amount and move it
/// simultaneously. A mill names its `miller` on the selection, so that the
/// rules that replace the number are asked; then `maximum` is no bound of the
/// amount.
pub fn move_operations(
    [from, to]: [Register; 2],
    player: Register,
    amount: Register,
    maximum: u16,
    miller: Option<Register>,
    mut register: impl FnMut(ValueType) -> Register,
) -> [Operation; 2] {
    let cards = register(ValueType::ObjectSet);
    let card = register(ValueType::Object);
    let target = register(ValueType::Target);
    [
        Operation::Select {
            out: cards,
            selector: SelectorKind::TopObjectsInRegion,
            inputs: [from, amount].into_iter().chain(miller).collect(),
            maximum,
        },
        Operation::Simultaneous {
            maximum,
            operations: vec![Operation::ForEach {
                collection: cards,
                item: card,
                maximum,
                authority: IterationAuthority::FiniteCollection,
                operations: vec![
                    Operation::AsTarget {
                        out: target,
                        input: card,
                    },
                    Operation::ProposeEvent {
                        kind: ProposalKind::ZoneMove,
                        inputs: vec![target, to, player],
                    },
                ],
            }],
        },
    ]
}
