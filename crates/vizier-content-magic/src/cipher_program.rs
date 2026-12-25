//! Typed program forms for the two parts of cipher (CR 702.99).

use std::collections::BTreeSet;
use vizier_rules::{ActionKind, Capability, Operation, Program, ProgramKind};

/// Encoding is the last instruction of a resolving spell, after its primary
/// effects. Prefix registers and targeting remain unchanged.
#[must_use]
pub fn append_encoding(mut prefix: Program) -> Option<Program> {
    if prefix.kind != ProgramKind::Resolution
        || !matches!(prefix.operations.last(), Some(Operation::Return))
        || has_cipher(&prefix.operations)
    {
        return None;
    }
    let slot = next_slot(&prefix.operations)?;
    prefix.operations.pop();
    prefix
        .operations
        .push(action(ActionKind::CipherEncode, slot));
    prefix.operations.push(Operation::Return);
    add_capabilities(&mut prefix, ActionKind::CipherEncode);
    Some(prefix)
}

#[must_use]
pub fn encoding_program() -> Program {
    let mut program = empty(ProgramKind::Resolution);
    program
        .operations
        .insert(0, action(ActionKind::CipherEncode, 0));
    add_capabilities(&mut program, ActionKind::CipherEncode);
    program
}

/// The ordinal of the paradigm trigger of a face. A face has at most one.
pub const PARADIGM_ORDINAL: u32 = u32::MAX / 4;

/// The ordinal of the epic trigger of a face. A face has at most one.
pub const EPIC_ORDINAL: u32 = u32::MAX / 8;

/// Whether the ability is the trigger that the face of an epic spell holds.
#[must_use]
pub fn is_epic_trigger(
    catalog: &crate::DefinitionCatalog,
    ability: &crate::AbilityDefinition,
) -> bool {
    ability.trigger.as_ref().is_some_and(|trigger| {
        trigger.event == crate::TriggerEventKind::StepOrPhase
            && trigger.step == Some(crate::TriggerStep::Upkeep)
    }) && ability.active_zones.zones == [crate::AbilityZone::Stack]
        && ability
            .programs
            .resolution
            .and_then(|id| catalog.program(id))
            .is_some_and(|program| *program == crate::casualty::copy_program())
}

/// A damage trigger casts a copy of the encoded card. It does not copy the
/// original spell's targets, choices, or payments.
#[must_use]
pub fn cast_copy_program() -> Program {
    let mut program = empty(ProgramKind::TriggerResolution);
    program
        .operations
        .insert(0, action(ActionKind::CipherCastCopy, 0));
    add_capabilities(&mut program, ActionKind::CipherCastCopy);
    program
}

/// Recover the primary spell from the canonical encoding suffix. Extra
/// capabilities are retained: the prefix may require the same capabilities.
#[must_use]
pub fn decode_encoding_prefix(program: &Program) -> Option<Program> {
    let [prefix @ .., encoding, Operation::Return] = program.operations.as_slice() else {
        return None;
    };
    if program.kind != ProgramKind::Resolution
        || *encoding != action(ActionKind::CipherEncode, next_slot(prefix)?)
        || has_cipher(prefix)
        || !has_capabilities(program, ActionKind::CipherEncode)
    {
        return None;
    }
    let mut primary = program.clone();
    primary.operations = prefix.to_vec();
    primary.operations.push(Operation::Return);
    primary
        .required_capabilities
        .remove(&Capability::CoreAction(ActionKind::CipherEncode));
    Some(primary)
}

#[must_use]
pub fn is_cast_copy(program: &Program) -> bool {
    *program == cast_copy_program()
}

fn empty(kind: ProgramKind) -> Program {
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind,
        parameters: Vec::new(),
        captures: Vec::new(),
        required_capabilities: BTreeSet::new(),
        operations: vec![Operation::Return],
    }
}

fn action(kind: ActionKind, slot: u16) -> Operation {
    Operation::ApplyAction {
        kind,
        inputs: Vec::new(),
        continuation_slot: Some(slot),
        item_bound: 1,
    }
}

fn add_capabilities(program: &mut Program, action: ActionKind) {
    program
        .required_capabilities
        .insert(Capability::CoreAction(action));
    program
        .required_capabilities
        .extend(action.contract().required_capabilities);
}

fn has_capabilities(program: &Program, action: ActionKind) -> bool {
    program
        .required_capabilities
        .contains(&Capability::CoreAction(action))
        && action
            .contract()
            .required_capabilities
            .iter()
            .all(|capability| program.required_capabilities.contains(capability))
}

fn has_cipher(operations: &[Operation]) -> bool {
    operations.iter().any(|operation| match operation {
        Operation::ApplyAction {
            kind: ActionKind::CipherEncode | ActionKind::CipherCastCopy,
            ..
        } => true,
        Operation::If {
            then_operations,
            else_operations,
            ..
        } => has_cipher(then_operations) || has_cipher(else_operations),
        Operation::ForEach { operations, .. }
        | Operation::Simultaneous { operations, .. }
        | Operation::ProposeZoneMoveThen { operations, .. } => has_cipher(operations),
        _ => false,
    })
}

fn next_slot(operations: &[Operation]) -> Option<u16> {
    let mut next = 0;
    for operation in operations {
        let candidate = match operation {
            Operation::Choose {
                continuation_slot, ..
            }
            | Operation::ApplyAction {
                continuation_slot: Some(continuation_slot),
                ..
            } => continuation_slot.checked_add(1)?,
            Operation::If {
                then_operations,
                else_operations,
                ..
            } => next_slot(then_operations)?.max(next_slot(else_operations)?),
            Operation::ForEach { operations, .. }
            | Operation::Simultaneous { operations, .. }
            | Operation::ProposeZoneMoveThen { operations, .. } => next_slot(operations)?,
            _ => 0,
        };
        next = next.max(candidate);
    }
    Some(next)
}

#[cfg(test)]
#[path = "cipher_program_tests.rs"]
pub(crate) mod tests;
