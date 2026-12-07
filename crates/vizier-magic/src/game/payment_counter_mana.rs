use super::super::{MagicEngine, ManaAbilityActivation};
use crate::state::{StackChoices, TargetRef, VariableId};

impl MagicEngine {
    /// A present bound identifies an activation with a counter election.
    pub(in crate::game) fn mana_counter_payment_limit(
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
        activation: ManaAbilityActivation,
    ) -> u32 {
        self.mana_production(ManaAbilityActivation {
            counters_removed: Some(0),
            ..activation
        })
        .map_or(0, |production| {
            production.units().iter().fold(0_u32, |sum, unit| {
                sum.saturating_add(u32::try_from(unit.amount.get()).unwrap_or(u32::MAX))
            })
        })
    }

    // An unresolved offer uses a bounded quote for display. Searches and
    // committed payments bind an exact amount before asking for production.
    pub(super) fn mana_source_counter_choices(
        &self,
        activation: ManaAbilityActivation,
        variable: u16,
    ) -> Option<StackChoices> {
        let limit = self.mana_counter_payment_limit(activation)?;
        let amount = activation.counters_removed.unwrap_or_else(|| limit.min(1));
        (amount <= limit).then(|| StackChoices {
            variables: [(VariableId(u32::from(variable)), i64::from(amount).into())].into(),
            ..Default::default()
        })
    }
}
