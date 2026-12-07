//! Decode the kicker guard and the existing entry action, refusing malformed riders.
use super::{StaticOperation, StaticProgramError};
use vizier_rules::{ActionKind, Operation, Program, ProgramKind, QueryKind, ValueType};

pub(super) fn decode(program: &Program) -> Result<Option<StaticOperation>, StaticProgramError> {
    let [
        Operation::Query {
            out: kicked,
            kind: QueryKind::SpellWasKicked,
            inputs,
        },
        Operation::If {
            condition,
            then_operations,
            else_operations,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Ok(None);
    };
    if program.kind != ProgramKind::Replacement
        || kicked.value_type != ValueType::Bool
        || condition != kicked
        || !inputs.is_empty()
        || !else_operations.is_empty()
        || !program.captures.is_empty()
    {
        return Err(StaticProgramError);
    }
    let [incoming] = program.parameters.as_slice() else {
        return Err(StaticProgramError);
    };
    let (entry, keyword) = match then_operations.as_slice() {
        [
            entry @ ..,
            Operation::ConstInt { out, value },
            Operation::ApplyAction {
                kind: ActionKind::GrantEntryKeyword,
                inputs,
                continuation_slot: None,
                item_bound: 1,
            },
        ] => {
            if out.value_type != ValueType::Int || inputs.as_slice() != [*incoming, *out] {
                return Err(StaticProgramError);
            }
            (
                entry,
                Some(crate::GrantedKeyword::from_runtime_tag(*value).ok_or(StaticProgramError)?),
            )
        }
        entry => (entry, None),
    };
    let mut inner = program.clone();
    inner.operations = entry.to_vec();
    inner.operations.push(Operation::Return);
    let StaticOperation::EntersWithCounters { counter, count } =
        super::decode_static_operation(&inner)?
    else {
        return Err(StaticProgramError);
    };
    Ok(Some(StaticOperation::EntersWithCountersIfKicked {
        counter,
        count,
        keyword,
    }))
}
