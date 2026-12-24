use std::collections::BTreeSet;

use vizier_rules::Capability;

use crate::CompiledAbility;

pub(crate) fn required_capabilities(ability: &CompiledAbility) -> BTreeSet<Capability> {
    std::iter::once(&ability.program)
        .chain(ability.condition_program.iter())
        .chain(
            ability
                .activation_cost_adjustment
                .iter()
                .map(|adjustment| &adjustment.program),
        )
        .chain(ability.static_value.iter().map(|value| &value.program))
        .chain(ability.target_bound_programs())
        .chain(ability.payment_preparation_program.iter())
        .chain(ability.payment_alternate_program.iter())
        .chain(ability.event_body.iter())
        .chain(ability.continuous_programs.iter())
        .chain(
            ability.modes.iter().flat_map(|mode| {
                std::iter::once(&mode.program).chain(mode.continuous_programs.iter())
            }),
        )
        .chain(
            ability
                .spec
                .mode_choice
                .iter()
                .filter_map(|choice| choice.extension.maximum_condition.as_ref())
                .filter_map(crate::ModeCountSpec::program),
        )
        .flat_map(|program| program.required_capabilities.iter().copied())
        .collect()
}
