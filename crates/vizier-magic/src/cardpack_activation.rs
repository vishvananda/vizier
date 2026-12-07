impl CardPack {
    #[must_use]
    pub fn locked_activation_mana_cost(
        &self,
        ability: &AbilityDefinition,
        variables: &BTreeMap<crate::state::VariableId, crate::state::GameInt>,
    ) -> Option<Vec<crate::state::ManaRequirement>> {
        self.locked_activation_mana_cost_for_object(ability, variables, None)
    }

    #[must_use]
    pub fn locked_activation_mana_cost_for_object(
        &self,
        ability: &AbilityDefinition,
        variables: &BTreeMap<crate::state::VariableId, crate::state::GameInt>,
        object_mana_cost: Option<vizier_content_magic::CostExprId>,
    ) -> Option<Vec<crate::state::ManaRequirement>> {
        let activation = ability.activation.as_ref()?;
        if matches!(
            activation.dynamic_mana_cost,
            Some(
                vizier_content_magic::ActivationManaCost::AttachedObjectManaCost
                    | vizier_content_magic::ActivationManaCost::SourceObjectManaCost
            )
        ) {
            let zero_x =
                BTreeMap::from([(crate::state::VariableId(0), crate::state::GameInt::ZERO)]);
            return self.locked_cost(object_mana_cost?, &zero_x);
        }
        match activation.mana_cost {
            Some(cost) => self.locked_cost(cost, variables),
            None if activation.source_counter_cost.is_some()
                || activation.loyalty_cost.is_some()
                || activation.source_disposition.leaves_battlefield()
                || activation.taps_source
                || activation.untaps_source
                || activation.is_mana_ability
                || !ability.additional_costs.is_empty() =>
            {
                Some(Vec::new())
            }
            None => None,
        }
    }

    pub(crate) fn locked_activation_cost_paying_phyrexian_life(
        &self,
        ability: &AbilityDefinition,
        variables: &BTreeMap<crate::state::VariableId, crate::state::GameInt>,
        object_mana_cost: Option<vizier_content_magic::CostExprId>,
    ) -> Option<(Vec<crate::state::ManaRequirement>, u32)> {
        let activation = ability.activation.as_ref()?;
        let cost = if matches!(
            activation.dynamic_mana_cost,
            Some(
                vizier_content_magic::ActivationManaCost::AttachedObjectManaCost
                    | vizier_content_magic::ActivationManaCost::SourceObjectManaCost
            )
        ) {
            object_mana_cost?
        } else {
            activation.mana_cost?
        };
        self.locked_cost_paying_phyrexian_life(cost, variables)
    }
}
