use super::super::{MagicEngine, ManaAbilityActivation};
use crate::state::{ManaPick, StackChoices, TargetRef, VariableId};

impl MagicEngine {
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
        let (_, variable) = self
            .effective_mana_ability_definition(activation.source, activation.ability_ordinal)?
            .activation_time_source_counter_payment()?;
        let amount = i64::from(divided_total(activation)?);
        Some(StackChoices {
            variables: [(VariableId(u32::from(variable)), amount.into())].into(),
            ..Default::default()
        })
    }

    /// The activation with the number of counters that `choices` announce.
    pub(in crate::game) fn with_announced_counters(
        &self,
        mut activation: ManaAbilityActivation,
        choices: &StackChoices,
    ) -> ManaAbilityActivation {
        if let Some((_, variable)) = self
            .effective_mana_ability_definition(activation.source, activation.ability_ordinal)
            .and_then(
                vizier_content_magic::AbilityDefinition::activation_time_source_counter_payment,
            )
        {
            activation.counters_removed = choices
                .variables
                .get(&VariableId(u32::from(variable)))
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
