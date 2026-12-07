//! Evaluate state-dependent entry conditions before the shared counter collector.
use super::evaluator::RuntimeQueries;
use super::{EngineFault, query::RulesQuery};
use crate::state::{CounterKindId, GameInt};
use std::collections::BTreeMap;
use vizier_content_magic::AbilityDefId;
use vizier_content_magic::entry_counter_quantity::EntryCounterQuery;

pub(super) struct EntryCounterSource {
    pub object: crate::state::ObjectReference,
    pub sunburst_counter: Option<vizier_content_magic::CounterKind>,
}

impl RulesQuery<'_> {
    pub(super) fn entry_counters_for_spell(
        &self,
        abilities: &[AbilityDefId],
        chosen_x: Option<GameInt>,
        cast_source: Option<EntryCounterSource>,
        designations: &[crate::state::DesignationState],
        controller: vizier_core::PlayerId,
    ) -> Result<BTreeMap<CounterKindId, GameInt>, EngineFault> {
        let mut counters =
            self.entry_counters_for_abilities(abilities, chosen_x, cast_source, controller)?;
        super::saga::read_ahead_lore(self.pack, abilities, designations, &mut counters)?;
        Ok(counters)
    }
    pub(super) fn entry_counters_for_abilities(
        &self,
        abilities: &[AbilityDefId],
        chosen_x: Option<GameInt>,
        cast_source: Option<EntryCounterSource>,
        controller: vizier_core::PlayerId,
    ) -> Result<BTreeMap<CounterKindId, GameInt>, EngineFault> {
        let deaths = if self.pack.entry_counters_need_death_history(abilities) {
            self.creatures_died_this_turn()
                .ok_or(EngineFault::ProgramEvaluation)?
        } else {
            0
        };
        let mut counters = self
            .pack
            .entry_counters_for_abilities(
                abilities,
                &crate::cardpack::entry_counter_context::EntryCounterContext {
                    sunburst_counter: cast_source
                        .as_ref()
                        .and_then(|source| source.sunburst_counter),
                    graveyard_card_types: super::undergrowth::entry_counts(
                        *self, abilities, controller,
                    )?,
                    chosen_x,
                    creature_died: deaths > 0,
                    revolt: super::revolt::active(*self, controller)
                        .ok_or(EngineFault::ProgramEvaluation)?,
                    mana: cast_source
                        .as_ref()
                        .map_or_else(super::mana_spent::CastingMana::default, |source| {
                            super::mana_spent::source_payment(*self, &source.object)
                        }),
                    kicked: cast_source.is_some_and(|source| {
                        super::kicked_entry::was_kicked(*self, &source.object)
                    }),
                    opponents_damage: if self.pack.entry_counters_need_damage_history(abilities) {
                        super::bloodthirst::opponents_damage(*self, controller)?
                    } else {
                        0
                    },
                    prospective_count: Some(&|query| {
                        match query {
                            EntryCounterQuery::CreaturesDiedThisTurn => Ok(deaths),
                            EntryCounterQuery::Creatures => {
                                super::draw_life_count::creatures(*self, controller, -1)
                            }
                            EntryCounterQuery::Subtype(subtype) => {
                                super::draw_life_count::creatures(
                                    *self,
                                    controller,
                                    i64::from(subtype.index()),
                                )
                            }
                            EntryCounterQuery::CreaturesWithCounter(counter) => {
                                super::countered_creatures::count(
                                    *self,
                                    controller,
                                    counter.runtime_tag(),
                                )
                            }
                        }
                        .map_err(|_| crate::CardPackError::EntryCounterOverflow)
                    }),
                },
                |threshold| {
                    super::creature_power::count(*self, controller, threshold)
                        .map(|count| count > 0)
                        .map_err(|_| crate::CardPackError::EntryCounterOverflow)
                },
            )
            .map_err(|_| EngineFault::ProgramEvaluation)?;
        if let Some(lore) = super::saga::entry_lore(self.pack, abilities) {
            counters.insert(super::counter_kind::LORE_COUNTER, lore);
        }
        Ok(counters)
    }
}

#[cfg(test)]
#[path = "entry_counters_tests.rs"]
pub(crate) mod tests;
