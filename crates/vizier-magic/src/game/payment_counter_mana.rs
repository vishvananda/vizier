use super::super::{MagicEngine, ManaAbilityActivation};
use crate::state::{ManaPick, StackChoices, TargetRef, VariableId};

impl MagicEngine {
    /// The variable whose value the mana of this ability reads: the number of
    /// counters that it removes, or the X of its cost (rule 107.3a).
    pub(in crate::game) fn mana_announced_variable(
        &self,
        ability: &vizier_content_magic::AbilityDefinition,
    ) -> Option<VariableId> {
        if let Some((_, variable)) = ability.activation_time_source_counter_payment() {
            return Some(VariableId(u32::from(variable)));
        }
        (ability
            .activation
            .as_ref()
            .is_some_and(|activation| activation.is_mana_ability)
            && (self.pack.activation_has_variable_mana_cost(ability)
                || self.pack.ability_has_variable_additional_cost(ability)))
        .then_some(VariableId(0))
    }

    /// The number that the activation states, or one for an offer.
    pub(in crate::game) fn stated_mana_number(&self, activation: ManaAbilityActivation) -> i64 {
        mana_counters_removed(activation).map_or(1, i64::from)
    }

    /// A present bound identifies an activation with a counter election. A
    /// division of the mana among colors states the number that it removes.
    pub(in crate::game) fn mana_counter_payment_limit(
        &self,
        activation: ManaAbilityActivation,
    ) -> Option<u32> {
        if divided_total(activation).is_some() {
            return None;
        }
        self.mana_counters_available(activation)
    }

    /// The counters that an activation can remove from its source.
    pub(in crate::game) fn mana_counters_available(
        &self,
        activation: ManaAbilityActivation,
    ) -> Option<u32> {
        let (counter, _) = self
            .effective_mana_ability_definition(activation.source, activation.ability_ordinal)?
            .activation_time_source_counter_payment()?;
        let count = super::super::source_counter::target_count(
            self.rules_query(),
            &TargetRef::Object(activation.source),
            counter.runtime_tag(),
        )?;
        Some(u32::try_from(count.clamp(0, i64::from(u32::MAX))).expect("clamped counter count"))
    }

    pub(in crate::game) fn mana_source_selection_matches(
        &self,
        offer: ManaAbilityActivation,
        selected: ManaAbilityActivation,
    ) -> bool {
        offer.offer() == selected.offer()
            && offer
                .counters_removed
                .is_none_or(|amount| selected.counters_removed == Some(amount))
            && match (
                self.mana_counter_payment_limit(offer),
                selected.counters_removed,
            ) {
                (Some(limit), Some(amount)) => amount <= limit,
                (None, None) => true,
                (None, Some(_)) | (Some(_), None) => false,
            }
    }

    pub(in crate::game) fn mana_counter_payment_base(
        &self,
        player: vizier_core::PlayerId,
        activation: ManaAbilityActivation,
    ) -> u32 {
        self.mana_production_for(
            player,
            ManaAbilityActivation {
                counters_removed: Some(0),
                ..activation
            },
        )
        .map_or(0, |production| {
            production.units().iter().fold(0_u32, |sum, unit| {
                sum.saturating_add(u32::try_from(unit.amount.get()).unwrap_or(u32::MAX))
            })
        })
    }

    /// A division of the mana states the number of counters that it removes,
    /// so the activation asks for no X.
    pub(in crate::game) fn divided_counter_choices(
        &self,
        activation: ManaAbilityActivation,
    ) -> Option<StackChoices> {
        let variable = self.mana_announced_variable(
            self.effective_mana_ability_definition(activation.source, activation.ability_ordinal)?,
        )?;
        let amount = i64::from(divided_total(activation)?);
        Some(StackChoices {
            variables: [(variable, amount.into())].into(),
            ..Default::default()
        })
    }

    /// The activation with the number that `choices` announce.
    pub(in crate::game) fn with_announced_counters(
        &self,
        mut activation: ManaAbilityActivation,
        choices: &StackChoices,
    ) -> ManaAbilityActivation {
        if let Some(variable) = self
            .effective_mana_ability_definition(activation.source, activation.ability_ordinal)
            .and_then(|ability| self.mana_announced_variable(ability))
        {
            activation.counters_removed = choices
                .variables
                .get(&variable)
                .and_then(|value| u32::try_from(value.get()).ok());
        }
        activation
    }

    // An unresolved offer uses a bounded quote for display. Searches and
    // committed payments bind an exact amount before asking for production.
    pub(super) fn mana_counter_quote(&self, activation: ManaAbilityActivation) -> Option<u32> {
        let limit = self.mana_counters_available(activation)?;
        let amount = mana_counters_removed(activation).unwrap_or_else(|| limit.min(1));
        (amount <= limit).then_some(amount)
    }
}

/// The number that a division of the mana among colors states.
fn divided_total(activation: ManaAbilityActivation) -> Option<u32> {
    match activation.mana_kind {
        Some(ManaPick::Combination(combination)) => Some(combination.total()),
        Some(ManaPick::Kind(_) | ManaPick::Replacement { .. }) | None => None,
    }
}

/// The counters that this activation removes, when it states them.
pub(super) fn mana_counters_removed(activation: ManaAbilityActivation) -> Option<u32> {
    divided_total(activation).or(activation.counters_removed)
}
