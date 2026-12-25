//! Compose typed resolution programs with disjoint local registers.
use crate::AbilitySpec;
use std::collections::{BTreeMap, BTreeSet};
use vizier_rules::{CaptureSpec, Operation, Program, Register, ValueType};
pub(crate) fn sequence(spec: &AbilitySpec) -> Option<Program> {
    if let Some(program) = crate::compiler::lower_one_effect_spec(spec) {
        return Some(program);
    }
    sequence_effects(spec)
}

/// Sequence an already admitted multi-instruction shape without retrying its dispatcher.
pub(crate) fn sequence_effects(spec: &AbilitySpec) -> Option<Program> {
    sequence_with(spec, crate::compiler::lower_one_effect_spec)
}

pub(super) fn sequence_with(
    spec: &AbilitySpec,
    lower_leaf: impl Fn(&AbilitySpec) -> Option<Program>,
) -> Option<Program> {
    let (first, rest) = spec.effects.split_first()?;
    let mut one = spec.clone();
    one.effects = vec![first.clone()];
    let mut program = lower_leaf(&one)?;
    for effect in rest {
        one.effects = vec![effect.clone()];
        let next = lower_leaf(&one)?;
        // Multiple characteristic effects have a canonical combined lowering.
        if !program.captures.is_empty() || !next.captures.is_empty() {
            return None;
        }
        let operations = bind(&mut program, next)?;
        if program.operations.pop()? != Operation::Return {
            return None;
        }
        program.operations.extend(operations);
    }
    Some(program)
}

pub(crate) fn bind(primary: &mut Program, branch: Program) -> Option<Vec<Operation>> {
    bind_placed(primary, branch, &BTreeMap::new())
}

/// `bind`, with the register of the primary program already chosen for some
/// parameters of the branch. `placed` is keyed by the branch register. The
/// other parameters bind by their order among parameters of one type.
pub(crate) fn bind_placed(
    primary: &mut Program,
    branch: Program,
    placed: &BTreeMap<u16, Register>,
) -> Option<Vec<Operation>> {
    let occupied = continuation_slots(&primary.operations);
    let incoming = continuation_slots(&branch.operations);
    let slot_offset = if occupied.is_disjoint(&incoming) {
        0
    } else {
        let offset = occupied.last()?.checked_add(1)?;
        incoming.last()?.checked_add(offset)?;
        offset
    };
    let mut next = crate::compiler::spell_cantrip::next_register_index(primary)?;
    let mut bindings = BTreeMap::new();
    for parameter in &branch.parameters {
        if let Some(value) = placed.get(&parameter.index) {
            bindings.insert(parameter.index, *value);
            continue;
        }
        let ordinal = branch
            .parameters
            .iter()
            .take_while(|p| p.index != parameter.index)
            .filter(|p| p.value_type == parameter.value_type)
            .count();
        let mapped = primary
            .parameters
            .iter()
            .filter(|p| p.value_type == parameter.value_type)
            .nth(ordinal)
            .copied();
        let mapped = if let Some(mapped) = mapped {
            mapped
        } else {
            let value = Register::new(next, parameter.value_type);
            next = next.checked_add(1)?;
            primary.parameters.push(value);
            value
        };
        bindings.insert(parameter.index, mapped);
    }
    let offset = next;
    let relocated = |r: Register| {
        bindings
            .get(&r.index)
            .copied()
            .unwrap_or_else(|| Register::new(r.index + offset, r.value_type))
    };
    let mut operations = branch.operations;
    crate::compiler_schedule::plan::maximum_register_index(&Program {
        operations: operations.clone(),
        ..primary.clone()
    })
    .checked_add(offset)?;
    crate::compiler_program_remap::operations(&mut operations, &relocated, slot_offset);
    primary
        .required_capabilities
        .extend(branch.required_capabilities);
    let mut tags = BTreeMap::new();
    for mut capture in branch.captures {
        let moved = receipt_capture_tag(capture, &relocated);
        if moved != capture.tag {
            tags.insert(capture.tag, moved);
            capture.tag = moved;
        }
        if !primary.captures.contains(&capture) {
            primary.captures.push(capture);
        }
    }
    retag_loads(&mut operations, &tags);
    Some(operations)
}

/// The capture of a move or destruction receipt has the register of the
/// receipt in its tag, so it moves with that register.
fn receipt_capture_tag(capture: CaptureSpec, relocated: &impl Fn(Register) -> Register) -> u16 {
    let receipt = |index| relocated(Register::new(index, ValueType::ObjectSet));
    if let Some(index) = capture.tag.checked_sub(0x8000)
        && index < 0x4000
        && vizier_rules::zone_move_arrivals_capture(receipt(index)).is_some()
        && Some(capture)
            == vizier_rules::zone_move_arrivals_capture(Register::new(index, ValueType::ObjectSet))
    {
        0x8000 + receipt(index).index
    } else if vizier_rules::holds_graveyard_departures(capture.tag) {
        let index = capture.tag - 0xc000;
        vizier_rules::graveyard_departures_capture(receipt(index))
            .map_or(capture.tag, |moved| moved.tag)
    } else {
        capture.tag
    }
}

fn retag_loads(operations: &mut [Operation], tags: &BTreeMap<u16, u16>) {
    for operation in operations {
        if let Operation::LoadCapture { capture_tag, .. } = operation {
            if let Some(tag) = tags.get(capture_tag) {
                *capture_tag = *tag;
            }
        } else if let Operation::If {
            then_operations,
            else_operations,
            ..
        } = operation
        {
            retag_loads(then_operations, tags);
            retag_loads(else_operations, tags);
        } else if let Operation::ForEach { operations, .. }
        | Operation::Simultaneous { operations, .. }
        | Operation::ProposeZoneMoveThen { operations, .. } = operation
        {
            retag_loads(operations, tags);
        }
    }
}

pub(super) fn continuation_slots(operations: &[Operation]) -> BTreeSet<u16> {
    let mut slots = BTreeSet::new();
    collect_slots(operations, &mut slots);
    slots
}

fn collect_slots(operations: &[Operation], slots: &mut BTreeSet<u16>) {
    for operation in operations {
        match operation {
            Operation::Choose {
                continuation_slot, ..
            }
            | Operation::ApplyAction {
                continuation_slot: Some(continuation_slot),
                ..
            } => {
                slots.insert(*continuation_slot);
            }
            Operation::If {
                then_operations,
                else_operations,
                ..
            } => {
                collect_slots(then_operations, slots);
                collect_slots(else_operations, slots);
            }
            Operation::ForEach { operations, .. }
            | Operation::Simultaneous { operations, .. }
            | Operation::ProposeZoneMoveThen { operations, .. } => collect_slots(operations, slots),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ability_spec::spell_effects;
    use vizier_rules::ActionKind;

    #[test]
    fn ordered_scry_steps_use_distinct_continuations() {
        let effects = [1, 2]
            .map(crate::compiler_ordered_zones::scry_effect)
            .to_vec();
        let spec = AbilitySpec::from_ast(&spell_effects(Vec::new(), effects, None));
        let program = sequence_effects(&spec).expect("two independently lowered scry steps");
        crate::default_ruleset().unwrap().verify(&program).unwrap();
        let slots: Vec<_> = program
            .operations
            .iter()
            .filter_map(|operation| match operation {
                Operation::ApplyAction {
                    kind: ActionKind::ReorderRegionTop,
                    continuation_slot,
                    ..
                } => *continuation_slot,
                _ => None,
            })
            .collect();
        assert_eq!(slots, [0, 1]);
    }
}
