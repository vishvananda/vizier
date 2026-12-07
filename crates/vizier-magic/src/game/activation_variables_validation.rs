//! Validate activation-time numeric choices against their cost and source counters.
use super::{AbilityActivation, MagicEngine};
use crate::state::StackChoices;
impl MagicEngine {
    pub(super) fn activation_variables_valid(
        &self,
        activation: AbilityActivation,
        choices: &StackChoices,
    ) -> bool {
        self.effective_activated_ability_definition(activation.source, activation.ability_ordinal)
            .is_some_and(|ability| {
                if self.pack.activation_has_variable_mana_cost(ability)
                    || ability.activation.as_ref().is_some_and(|definition| {
                        definition.loyalty_cost
                            == Some(vizier_content_magic::LoyaltyCost::RemoveChosenX)
                    })
                    || self.pack.ability_has_variable_additional_cost(ability)
                    || ability.activation_time_source_counter_payment().is_some()
                {
                    choices.variables.len() == 1
                        && choices
                            .variables
                            .get(&crate::state::VariableId(0))
                            .is_some_and(|value| {
                                value.get() >= super::variable::activation_minimum_x(self, ability)
                            })
                        && ability
                            .activation
                            .as_ref()
                            .and_then(|activation| activation.variable_mana_cost_counter)
                            .is_none_or(|counter| {
                                super::source_counter::target_count(
                                    self.rules_query(),
                                    &crate::state::TargetRef::Object(activation.source),
                                    counter.runtime_tag(),
                                )
                                .is_some_and(|expected| {
                                    choices
                                        .variables
                                        .get(&crate::state::VariableId(0))
                                        .is_some_and(|value| value.get() == expected)
                                })
                            })
                        && ability.activation_time_source_counter_payment().is_none_or(
                            |(counter, _)| {
                                super::source_counter::target_count(
                                    self.rules_query(),
                                    &crate::state::TargetRef::Object(activation.source),
                                    counter.runtime_tag(),
                                )
                                .is_some_and(|available| {
                                    choices
                                        .variables
                                        .get(&crate::state::VariableId(0))
                                        .is_some_and(|value| value.get() <= available)
                                })
                            },
                        )
                        && self
                            .locked_activation_mana_cost_for_source(
                                activation.source,
                                ability,
                                &choices.variables,
                            )
                            .is_some()
                } else {
                    choices.variables.is_empty()
                }
            })
    }
}
