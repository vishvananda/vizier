//! Apply text changes to literal filters at the point where they read state.

use super::sequence::{Cursor, block_at};
use super::{EvaluationError, Operation, RegisterFile, RuntimeQueries, RuntimeValue};
use crate::state::TextWordSubstitution;
use vizier_rules::{QueryKind, Register, SelectorKind};

#[derive(Clone, Copy)]
enum Word {
    ColorMask,
    BasicLandMask,
    Subtype,
}

/// Restore literal operands after evaluating the instruction. A register can
/// also be read by another instruction or retained across a suspension.
pub(super) fn substitute_operands(
    queries: &dyn RuntimeQueries,
    root: &[Operation],
    cursor: &Cursor,
    operation: &Operation,
    registers: &mut RegisterFile,
) -> Result<Vec<(u16, RuntimeValue)>, EvaluationError> {
    let Some((operands, word)) = word_operands(operation, registers) else {
        return Ok(Vec::new());
    };
    let substitutions = queries.source_text_substitutions();
    let mut originals = Vec::new();
    if substitutions.is_empty() {
        return Ok(originals);
    }
    for register in operands {
        if originals.iter().any(|(index, _)| *index == register.index)
            || !is_literal(root, cursor, *register)?
        {
            continue;
        }
        let Some(original) = registers.get(register.index) else {
            continue;
        };
        let replacement = substitutions
            .iter()
            .fold(original.clone(), |value, change| {
                substitute(word, value, *change)
            });
        if replacement != *original
            && let Some(original) = registers.insert(register.index, replacement)
        {
            originals.push((register.index, original));
        }
    }
    Ok(originals)
}

fn word_operands<'a>(
    operation: &'a Operation,
    registers: &RegisterFile,
) -> Option<(&'a [Register], Word)> {
    match operation {
        Operation::ApplyAction { kind, inputs, .. } => {
            source_color_word(*kind, inputs, registers)
        }
        Operation::Select {
            selector, inputs, ..
        } => match (*selector, inputs.as_slice()) {
            (SelectorKind::ObjectsInRegionByBasicLandType, [_, operand]) => {
                Some((std::slice::from_ref(operand), Word::BasicLandMask))
            }
            (SelectorKind::ObjectsInSetWithColor, [_, operand])
            | (SelectorKind::ObjectsInRegionByCardTypeWithoutColor, [_, _, operand]) => {
                Some((std::slice::from_ref(operand), Word::ColorMask))
            }
            (
                SelectorKind::ObjectsInSetWithSubtype | SelectorKind::ObjectsInSetWithoutSubtype,
                [_, operand],
            ) => Some((std::slice::from_ref(operand), Word::Subtype)),
            (SelectorKind::ObjectsInSetWithAnySubtype, [_, subtypes @ ..]) => {
                Some((subtypes, Word::Subtype))
            }
            _ => None,
        },
        // A subtype input holds a word; a player input passes unchanged.
        Operation::SelectMatching { inputs, .. }
        | Operation::CountMoves { inputs, .. }
        | Operation::ChooseOutsideCard { inputs, .. } => Some((inputs.as_slice(), Word::Subtype)),
        Operation::Query {
            kind: QueryKind::TargetHasColors,
            inputs,
            ..
        } => {
            let [_, operand] = inputs.as_slice() else {
                return None;
            };
            Some((std::slice::from_ref(operand), Word::ColorMask))
        }
        _ => None,
    }
}

/// Only literal colors of a source are color words (rule 612.2). At
/// both uses of the filter, the caller skips computed mask registers.
fn source_color_word<'a>(
    action: vizier_rules::ActionKind,
    inputs: &'a [Register],
    registers: &RegisterFile,
) -> Option<(&'a [Register], Word)> {
    use vizier_rules::{ActionKind, ChosenSourceFilterKind, DamageSideForm};

    let (kind, mask) = match (action, inputs) {
        (ActionKind::ChooseDamageSource, [kind, mask]) => (kind, mask),
        (
            ActionKind::CreateDamageEffect,
            [_, _, _, _, _, _, _, _, form, _, _, _, kind, mask, ..],
        ) if super::int_value(registers, form.index).ok()? == DamageSideForm::Chosen.tag() => {
            (kind, mask)
        }
        _ => return None,
    };
    (super::int_value(registers, kind.index).ok()? == ChosenSourceFilterKind::Color.runtime_tag())
        .then_some((std::slice::from_ref(mask), Word::ColorMask))
}

fn is_literal(
    root: &[Operation],
    cursor: &Cursor,
    register: Register,
) -> Result<bool, EvaluationError> {
    let is_definition = |operation: &Operation| {
        matches!(operation,
            Operation::ConstInt { out, .. } | Operation::ConstSubtype { out, .. } if *out == register
        )
    };
    // Verified inner blocks inherit their outer scope. Sibling blocks can
    // reuse register numbers, so only inspect the currently executing path.
    for frame in cursor.frames.iter().rev() {
        let block = block_at(root, &frame.path)?;
        if block.iter().take(frame.next as usize).any(is_definition) {
            return Ok(true);
        }
    }
    Ok(root
        .iter()
        .take(cursor.root_next as usize)
        .any(is_definition))
}

fn substitute(word: Word, value: RuntimeValue, change: TextWordSubstitution) -> RuntimeValue {
    match (word, value, change) {
        (Word::ColorMask, RuntimeValue::Int(bits), TextWordSubstitution::Color { from, to }) => {
            RuntimeValue::Int(substitute_bit(
                bits,
                crate::payloads::color_to_mana(from).runtime_bit(),
                crate::payloads::color_to_mana(to).runtime_bit(),
            ))
        }
        (
            Word::BasicLandMask,
            RuntimeValue::Int(bits),
            TextWordSubstitution::BasicLandType { from, to },
        ) => RuntimeValue::Int(substitute_bit(bits, from.runtime_bit(), to.runtime_bit())),
        (
            Word::Subtype,
            RuntimeValue::Subtype(name),
            TextWordSubstitution::BasicLandType { from, to },
        ) if name.eq_ignore_ascii_case(from.oracle_name()) => {
            RuntimeValue::Subtype(to.oracle_name().to_owned())
        }
        (_, value, _) => value,
    }
}

fn substitute_bit(bits: i64, from: u8, to: u8) -> i64 {
    let from = i64::from(from);
    if bits & from == 0 {
        bits
    } else {
        (bits & !from) | i64::from(to)
    }
}
