//! Entry counters use ordinary state queries evaluated in the pre-entry view.

use vizier_rules::{
    ActionKind, Capability, Operation, Program, ProgramKind, QueryKind, Register, ValueType,
};

use crate::{CounterKind, SubtypeId};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryCounterQuery {
    Creatures,
    Subtype(SubtypeId),
    CreaturesWithCounter(CounterKind),
    CreaturesDiedThisTurn,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EntryCounterQuantity {
    pub counter: CounterKind,
    pub query: EntryCounterQuery,
    pub offset: u32,
}

#[must_use]
pub fn program(quantity: EntryCounterQuantity) -> Program {
    let incoming = Register::new(0, ValueType::Target);
    let controller = Register::new(1, ValueType::Player);
    let counter = Register::new(2, ValueType::Int);
    let filter = Register::new(3, ValueType::Int);
    let count = Register::new(4, ValueType::Int);
    let filter_query = match quantity.query {
        EntryCounterQuery::Creatures => Some((QueryKind::ControlledPermanentCount, -1)),
        EntryCounterQuery::Subtype(subtype) => Some((
            QueryKind::ControlledPermanentCount,
            i64::from(subtype.index()),
        )),
        EntryCounterQuery::CreaturesWithCounter(kind) => Some((
            QueryKind::ControlledCreaturesWithCounterCount,
            kind.runtime_tag(),
        )),
        EntryCounterQuery::CreaturesDiedThisTurn => None,
    };
    let mut parameters = vec![incoming];
    let mut operations = vec![Operation::ConstInt {
        out: counter,
        value: quantity.counter.runtime_tag(),
    }];
    let (kind, inputs) = if let Some((query, operand)) = filter_query {
        parameters.push(controller);
        operations.push(Operation::ConstInt {
            out: filter,
            value: operand,
        });
        (query, vec![controller, filter])
    } else {
        (QueryKind::CreaturesDiedThisTurn, Vec::new())
    };
    operations.push(Operation::Query {
        out: count,
        kind,
        inputs,
    });
    let amount = if quantity.offset == 0 {
        count
    } else {
        let offset = Register::new(5, ValueType::Int);
        let amount = Register::new(6, ValueType::Int);
        operations.extend([
            Operation::ConstInt {
                out: offset,
                value: i64::from(quantity.offset),
            },
            Operation::CheckedAdd {
                out: amount,
                left: count,
                right: offset,
            },
        ]);
        amount
    };
    operations.extend([
        Operation::ApplyAction {
            kind: ActionKind::PutEntryCounters,
            inputs: vec![incoming, counter, amount],
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ]);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::Replacement,
        parameters,
        captures: Vec::new(),
        required_capabilities: [
            Capability::StateQuery,
            Capability::CoreAction(ActionKind::PutEntryCounters),
        ]
        .into(),
        operations,
    }
}

#[must_use]
pub fn decode(program: &Program) -> Option<EntryCounterQuantity> {
    let [incoming, parameters @ ..] = program.parameters.as_slice() else {
        return None;
    };
    if program.kind != ProgramKind::Replacement
        || !program.captures.is_empty()
        || incoming.value_type != ValueType::Target
    {
        return None;
    }
    let [
        Operation::ConstInt {
            out: counter,
            value: kind,
        },
        steps @ ..,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    let (query, count, rest) = decode_query(parameters, steps)?;
    if [counter, count]
        .iter()
        .any(|value| value.value_type != ValueType::Int)
    {
        return None;
    }
    let (offset, amount, tail) = match rest {
        [
            Operation::ConstInt {
                out: constant,
                value,
            },
            Operation::CheckedAdd { out, left, right },
            tail @ ..,
        ] if constant.value_type == ValueType::Int
            && out.value_type == ValueType::Int
            && left == count
            && right == constant =>
        {
            (
                u32::try_from(*value).ok().filter(|offset| *offset > 0)?,
                out,
                tail,
            )
        }
        tail => (0, count, tail),
    };
    let [
        Operation::ApplyAction {
            kind: ActionKind::PutEntryCounters,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ] = tail
    else {
        return None;
    };
    (inputs.as_slice() == [*incoming, *counter, *amount]).then_some(EntryCounterQuantity {
        counter: CounterKind::from_runtime_tag(*kind)?,
        query,
        offset,
    })
}

fn decode_query<'program>(
    parameters: &[Register],
    operations: &'program [Operation],
) -> Option<(EntryCounterQuery, &'program Register, &'program [Operation])> {
    if let (
        [],
        [
            Operation::Query {
                out,
                kind: QueryKind::CreaturesDiedThisTurn,
                inputs,
            },
            rest @ ..,
        ],
    ) = (parameters, operations)
        && inputs.is_empty()
    {
        return Some((EntryCounterQuery::CreaturesDiedThisTurn, out, rest));
    }
    let (
        [controller],
        [
            Operation::ConstInt {
                out: filter,
                value: operand,
            },
            Operation::Query {
                out: count,
                kind: query,
                inputs,
            },
            rest @ ..,
        ],
    ) = (parameters, operations)
    else {
        return None;
    };
    if controller.value_type != ValueType::Player
        || filter.value_type != ValueType::Int
        || inputs.as_slice() != [*controller, *filter]
    {
        return None;
    }
    let query = match (*query, *operand) {
        (QueryKind::ControlledPermanentCount, -1) => EntryCounterQuery::Creatures,
        (QueryKind::ControlledPermanentCount, index) => {
            EntryCounterQuery::Subtype(SubtypeId::from_index(u32::try_from(index).ok()?))
        }
        (QueryKind::ControlledCreaturesWithCounterCount, kind) => {
            EntryCounterQuery::CreaturesWithCounter(CounterKind::from_runtime_tag(kind)?)
        }
        _ => return None,
    };
    Some((query, count, rest))
}
