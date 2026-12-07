//! Entry count replacements use the same typed count program as resolving effects.
use super::StaticOperation;
use crate::graveyard_count_program::{self, Outcome};
use vizier_rules::{ActionKind, Operation, Program, ProgramKind};

pub(super) fn decode(program: &Program) -> Option<StaticOperation> {
    if program.kind != ProgramKind::Replacement {
        return None;
    }
    let counter = program.operations.iter().find_map(|op| match op {
        Operation::ApplyAction {
            kind: ActionKind::PutEntryCounters,
            inputs,
            ..
        } => inputs.get(1),
        _ => None,
    })?;
    let kind = program.operations.iter().find_map(|op| match op {
        Operation::ConstInt { out, value } if out == counter => {
            crate::CounterKind::from_runtime_tag(*value)
        }
        _ => None,
    })?;
    graveyard_count_program::decode(program, Outcome::Entry(kind)).map(|card_type| {
        StaticOperation::EntersWithGraveyardCardTypeCounters {
            counter: kind,
            card_type,
        }
    })
}
