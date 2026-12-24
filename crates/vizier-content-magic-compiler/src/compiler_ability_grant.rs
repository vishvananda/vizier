//! A grant instance carries its multiplicity through the shared ability layer.
use vizier_rules::{ContributionKind, Operation, Program};

pub(crate) fn independent_contribution(ordinal: u32) -> Program {
    let mut program = crate::compiler_static::targeted_grant_ability_program(ordinal, false);
    for operation in &mut program.operations {
        if let Operation::EmitContribution {
            kind: ContributionKind::GrantAbility,
            inputs,
        } = operation
        {
            *operation = Operation::EmitContribution {
                kind: ContributionKind::GrantAbilityInstance,
                inputs: std::mem::take(inputs),
            };
        }
    }
    program
}

/// The most abilities that one printed ability grants.
pub(crate) const MAXIMUM_GRANTS: usize = 8;

/// The ordinal that stands for the first granted ability of a body until the
/// printed ability is known. No definition has an ordinal in this range.
const PLACEHOLDER: u32 = u32::MAX / 16;

/// Name a later grant of the ability, as the grants of earlier modes
/// precede it.
pub(crate) fn shift_placeholder(program: &mut Program, earlier: usize) {
    if placeholder_index(program).is_none() {
        return;
    }
    if let Some(Operation::ConstInt { value, .. }) = program.operations.first_mut() {
        *value += i64::try_from(earlier).expect("bounded grants");
    }
}

/// Which of its body's granted abilities this grant names, while a frame must
/// still name the ordinal. Its capture names the recipient of its own
/// creation.
pub(crate) fn placeholder_index(program: &Program) -> Option<usize> {
    let ordinal = program.operations.iter().find_map(|operation| {
        if let Operation::ConstInt { value, .. } = operation {
            u32::try_from(*value).ok()
        } else {
            None
        }
    })?;
    let index = usize::try_from(ordinal.checked_sub(PLACEHOLDER)?).ok()?;
    if index >= MAXIMUM_GRANTS {
        return None;
    }
    let expected = independent_contribution(ordinal);
    (program.kind == expected.kind && program.operations == expected.operations).then_some(index)
}

/// The grant whose ordinal a frame must still name.
pub(crate) fn placeholder_contribution(index: usize) -> Program {
    independent_contribution(PLACEHOLDER + u32::try_from(index).expect("bounded grants"))
}

/// The ordinal of one granted ability of the printed ability `printed`. The
/// first takes the companion ordinal. Only a printed ability has more.
pub(crate) fn grant_ordinal(printed: usize, index: usize) -> u32 {
    if index == 0 {
        return crate::oracle_node::attachment::companion_ordinal(printed);
    }
    (u32::MAX / 8)
        .checked_sub(u32::try_from(printed * MAXIMUM_GRANTS + index).expect("grant place"))
        .expect("grant ordinal")
}
