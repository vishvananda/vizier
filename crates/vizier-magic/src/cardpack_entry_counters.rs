//! One counter collector for ordinary, variable, and conditional entry replacements.
use super::{AbilityDefId, BTreeMap, CardDefId, CardPack, CardPackError, StaticOperation};
use vizier_content_magic::entry_counter_quantity::{EntryCounterQuantity, EntryCounterQuery};

impl CardPack {
    /// Returns the counters placed on a permanent by its entry replacements.
    ///
    /// # Errors
    ///
    /// Returns `CardPackError::EntryCounterOverflow` when replacements of the
    /// same counter kind exceed the rules integer range.
    pub fn entry_counters(
        &self,
        id: CardDefId,
    ) -> Result<BTreeMap<crate::state::CounterKindId, crate::state::GameInt>, CardPackError> {
        self.entry_counters_with_chosen_x(id, None)
    }

    pub(crate) fn entry_counters_with_chosen_x(
        &self,
        id: CardDefId,
        chosen_x: Option<crate::state::GameInt>,
    ) -> Result<BTreeMap<crate::state::CounterKindId, crate::state::GameInt>, CardPackError> {
        let abilities = self
            .default_face(id)
            .map_or(&[][..], |face| face.abilities.as_slice());
        self.entry_counters_for_abilities_with_chosen_x(abilities, chosen_x)
    }

    pub(crate) fn entry_counters_for_abilities_with_chosen_x(
        &self,
        abilities: &[AbilityDefId],
        chosen_x: Option<crate::state::GameInt>,
    ) -> Result<BTreeMap<crate::state::CounterKindId, crate::state::GameInt>, CardPackError> {
        self.entry_counters_for_abilities(
            abilities,
            &crate::cardpack::entry_counter_context::EntryCounterContext {
                chosen_x,
                ..Default::default()
            },
            |_| Ok(false),
        )
    }

    pub(crate) fn entry_counters_for_abilities(
        &self,
        abilities: &[AbilityDefId],
        context: &crate::cardpack::entry_counter_context::EntryCounterContext<'_>,
        power_condition: impl Fn(i64) -> Result<bool, CardPackError>,
    ) -> Result<BTreeMap<crate::state::CounterKindId, crate::state::GameInt>, CardPackError> {
        let mut counters = BTreeMap::<crate::state::CounterKindId, crate::state::GameInt>::new();
        if crate::game::saga::frame(self, abilities).is_some() {
            counters.insert(crate::game::saga::LORE_COUNTER, 1.into());
        }
        for ability in abilities {
            let Some(ability) = self.catalog.ability(*ability) else {
                continue;
            };
            let Some(operation) = self.replacement_operation(ability) else {
                continue;
            };
            let (counter, count) = match operation {
                StaticOperation::Bloodthirst { amount } if context.opponents_damage > 0 => (
                    vizier_content_magic::CounterKind::PlusOnePlusOne,
                    crate::state::GameInt::from(amount.map_or(context.opponents_damage, i64::from)),
                ),
                StaticOperation::EntersWithCountersIfKicked { counter, count, .. }
                    if context.kicked =>
                {
                    (counter, crate::state::GameInt::from(i64::from(count)))
                }
                StaticOperation::EntersWithCountersIfCreatureDiedThisTurn { counter, count }
                    if context.creature_died =>
                {
                    (counter, crate::state::GameInt::from(i64::from(count)))
                }
                StaticOperation::EntersWithManaSpentCounters {
                    counter,
                    count,
                    color,
                    minimum,
                } if context.mana.spent(color) >= i64::from(minimum) => {
                    (counter, crate::state::GameInt::from(i64::from(count)))
                }
                StaticOperation::EntersWithCountersIfControllerPermanentLeftThisTurn {
                    counter,
                    count,
                } if context.revolt => (counter, crate::state::GameInt::from(i64::from(count))),
                StaticOperation::Sunburst if context.sunburst_counter.is_some() => (
                    context.sunburst_counter.expect("guarded sunburst entry"),
                    crate::state::GameInt::from(context.mana.colors()),
                ),
                StaticOperation::EntersWithManaColorsCounters { counter } => {
                    (counter, crate::state::GameInt::from(context.mana.colors()))
                }
                StaticOperation::EntersWithCountersIfControllerCreaturePowerAtLeast {
                    counter,
                    count,
                    threshold,
                } if power_condition(threshold)? => {
                    (counter, crate::state::GameInt::from(i64::from(count)))
                }
                StaticOperation::EntersWithGraveyardCardTypeCounters { counter, card_type } => (
                    counter,
                    context
                        .graveyard_card_types
                        .get(&card_type)
                        .copied()
                        .unwrap_or(crate::state::GameInt::ZERO),
                ),
                StaticOperation::EntersWithCounters { counter, count } => {
                    (counter, crate::state::GameInt::from(i64::from(count)))
                }
                StaticOperation::EntersWithCountedCounters(quantity) => {
                    let count = context
                        .prospective_count
                        .map_or(Ok(0), |count| count(quantity.query))?;
                    let count = count
                        .checked_add(i64::from(quantity.offset))
                        .ok_or(CardPackError::EntryCounterOverflow)?;
                    (quantity.counter, crate::state::GameInt::from(count))
                }
                StaticOperation::EntersWithVariableCounters { counter } => {
                    let count = context.chosen_x.unwrap_or(crate::state::GameInt::ZERO);
                    if count < crate::state::GameInt::ZERO {
                        return Err(CardPackError::EntryCounterOverflow);
                    }
                    (counter, count)
                }
                _ => continue,
            };
            let kind = crate::game::source_counter::kind_id(counter);
            if count == crate::state::GameInt::ZERO {
                continue;
            }
            if let Some(total) = counters.get_mut(&kind) {
                *total = total
                    .checked_add(count)
                    .map_err(|_| CardPackError::EntryCounterOverflow)?;
            } else {
                counters.insert(kind, count);
            }
        }
        Ok(counters)
    }

    pub(crate) fn entry_counters_need_damage_history(&self, abilities: &[AbilityDefId]) -> bool {
        abilities
            .iter()
            .filter_map(|id| self.catalog.ability(*id))
            .any(|ability| {
                matches!(
                    self.replacement_operation(ability),
                    Some(StaticOperation::Bloodthirst { .. })
                )
            })
    }

    pub(crate) fn entry_counters_need_death_history(&self, abilities: &[AbilityDefId]) -> bool {
        abilities
            .iter()
            .filter_map(|id| self.catalog.ability(*id))
            .any(|ability| {
                matches!(
                    self.replacement_operation(ability),
                    Some(
                        StaticOperation::EntersWithCountersIfCreatureDiedThisTurn { .. }
                            | StaticOperation::EntersWithCountedCounters(EntryCounterQuantity {
                                query: EntryCounterQuery::CreaturesDiedThisTurn,
                                ..
                            })
                    )
                )
            })
    }
}
