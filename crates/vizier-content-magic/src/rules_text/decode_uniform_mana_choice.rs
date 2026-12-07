use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, Operation, Program, ProgramKind, RESOURCE_VALIDATION_NONE, ValueType,
};

use crate::ManaKind;

/// The compiler's uniform one-mana choice uses the activation's bounded color
/// domain and a single validated-resource action instead of an explicit If tree.
pub(super) fn decode(program: &Program, allowed: &[ManaKind]) -> Option<Vec<Vec<ManaKind>>> {
    let [player, resource] = program.parameters.as_slice() else {
        return None;
    };
    let [
        Operation::ConstInt {
            out: amount,
            value: 1,
        },
        Operation::ConstInt {
            out: validation,
            value: RESOURCE_VALIDATION_NONE,
        },
        Operation::ApplyAction {
            kind: ActionKind::AddValidatedResource,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    (program.kind == ProgramKind::ActivatedCost
        && program.captures.is_empty()
        && player.value_type == ValueType::Player
        && resource.value_type == ValueType::Int
        && amount.value_type == ValueType::Int
        && validation.value_type == ValueType::Int
        && inputs.as_slice() == [*player, *resource, *amount, *validation]
        && allowed.len() >= 2
        && allowed.iter().copied().collect::<BTreeSet<_>>().len() == allowed.len())
    .then(|| allowed.iter().copied().map(|kind| vec![kind]).collect())
}
