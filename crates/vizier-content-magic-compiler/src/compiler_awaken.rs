//! CR 702.113: announce an alternative cost and extra target as one casting form.
use crate::CompiledCard;
use vizier_rules::{ActionKind, Capability, Operation, Register, ValueType};

/// Append the extra target to the ordinary spell's parameter list. Keep
/// the action after the ordinary instructions, including their continuations.
pub(crate) fn append(
    program: &mut vizier_rules::Program,
    next: u16,
    target_spec: u32,
    counters: u16,
) -> Result<(), String> {
    let target = Register::new(next, ValueType::Target);
    let amount = Register::new(
        next.checked_add(1).ok_or("awaken register bound")?,
        ValueType::Int,
    );
    program.parameters.push(target);
    if program.operations.pop() != Some(Operation::Return) {
        return Err("awaken body must end with Return".into());
    }
    program.operations.extend([
        Operation::ValidateTarget {
            target,
            target_spec,
        },
        Operation::ConstInt {
            out: amount,
            value: i64::from(counters),
        },
        Operation::ApplyAction {
            kind: ActionKind::Awaken,
            inputs: vec![target, amount],
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ]);
    program.required_capabilities.extend([
        Capability::TargetValidation,
        Capability::CounterChangeProposal,
        Capability::CoreAction(ActionKind::Awaken),
    ]);
    Ok(())
}

/// The casting option, rather than the ordinary spell instruction, requires
/// these capabilities. Keep ordinary mechanic descriptors stable.
pub(super) fn required_capabilities(card: &CompiledCard) -> impl Iterator<Item = Capability> + '_ {
    card.all_abilities()
        .filter(|ability| {
            ability
                .spec
                .mode_choice
                .as_ref()
                .is_some_and(|choice| choice.extension.awaken.is_some())
        })
        .flat_map(|ability| {
            ability
                .modes
                .iter()
                .flat_map(|mode| mode.program.required_capabilities.iter().copied())
        })
}

#[cfg(all(test, feature = "oracle-grammar"))]
#[path = "compiler_awaken_tests.rs"]
mod tests;
