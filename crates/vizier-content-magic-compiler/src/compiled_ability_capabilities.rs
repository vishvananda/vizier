use std::collections::BTreeSet;

use vizier_rules::Capability;

use crate::CompiledAbility;

pub(crate) fn required_capabilities(ability: &CompiledAbility) -> BTreeSet<Capability> {
    std::iter::once(&ability.program)
        .chain(ability.condition_program.iter())
        .chain(ability.payment_preparation_program.iter())
        .chain(ability.payment_alternate_program.iter())
        .chain(ability.continuous_programs.iter())
        .chain(
            ability.modes.iter().flat_map(|mode| {
                std::iter::once(&mode.program).chain(mode.continuous_programs.iter())
            }),
        )
        .flat_map(|program| program.required_capabilities.iter().copied())
        .collect()
}
