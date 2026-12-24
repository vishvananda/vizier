//! Evaluate state-dependent entry conditions before the shared counter collector.
use super::evaluator::RuntimeQueries;
use super::{EngineFault, query::RulesQuery};
use crate::state::{CounterKindId, GameInt};
use std::collections::BTreeMap;
use vizier_content_magic::AbilityDefId;

/// Read the rules as the entering object has the choices that it makes as it
/// enters (CR 614.12, 614.12a). A count "of the chosen type" reads them from
/// the object. Work is one staged change of one object.
pub(super) fn with_entry_choices<T>(
    query: RulesQuery<'_>,
    object: vizier_core::ObjectId,
    designations: &[crate::state::DesignationState],
    read: impl FnOnce(RulesQuery<'_>) -> Result<T, EngineFault>,
) -> Result<T, EngineFault> {
    let Some(state) = query.object(object) else {
        return read(query);
    };
    let before = state.designations.clone();
    let mut after = before.clone();
    after.extend(
        designations
            .iter()
            .filter(|chosen| !before.iter().any(|held| held.id == chosen.id))
            .cloned(),
    );
    if after == before {
        return read(query);
    }
    query.with_staged_changes(
        &crate::state::RulesSource::Rule(ENTRY_CHOICE_RULE),
        crate::state::CauseRef::Rule(ENTRY_CHOICE_RULE),
        &[crate::state::MagicEventKind::ObjectDesignationsChanged {
            object,
            before,
            after,
        }],
        read,
    )
}

const ENTRY_CHOICE_RULE: crate::state::RuleTag = crate::state::RuleTag(614);

pub(super) struct EntryCounterSource {
    pub object: crate::state::ObjectReference,
    pub sunburst_counter: Option<vizier_content_magic::CounterKind>,
}

impl RulesQuery<'_> {
    pub(super) fn entry_counters_for_spell(
        &self,
        abilities: &[AbilityDefId],
        chosen_x: Option<GameInt>,
        cast_source: &EntryCounterSource,
        designations: &[crate::state::DesignationState],
        controller: vizier_core::PlayerId,
        entering: vizier_core::ObjectId,
    ) -> Result<BTreeMap<CounterKindId, GameInt>, EngineFault> {
        let mut counters = self.entry_counters_for_abilities(
            abilities,
            chosen_x,
            Some(cast_source),
            controller,
            Some(entering),
        )?;
        super::saga::read_ahead_lore(self.pack, abilities, designations, &mut counters)?;
        Ok(counters)
    }
    pub(super) fn entry_counters_for_abilities(
        &self,
        abilities: &[AbilityDefId],
        chosen_x: Option<GameInt>,
        cast_source: Option<&EntryCounterSource>,
        controller: vizier_core::PlayerId,
        entering: Option<vizier_core::ObjectId>,
    ) -> Result<BTreeMap<CounterKindId, GameInt>, EngineFault> {
        let deaths = if self.pack.entry_counters_need_death_history(abilities) {
            self.creatures_died_this_turn()
                .ok_or(EngineFault::ProgramEvaluation)?
        } else {
            0
        };
        let entry = super::entry_count::EntryCountSource {
            object: cast_source.map(|source| &source.object),
            controller,
            chosen_x: chosen_x.map_or(0, GameInt::get),
        };
        let prospective = |program: vizier_content_magic::ProgramId, register: u16| {
            super::entry_count::count(*self, program, register, entry)
                .map_err(|_| crate::CardPackError::EntryCounterOverflow)
        };
        let holds = |program: vizier_content_magic::ProgramId| {
            let entering = entering.ok_or(crate::CardPackError::EntryCounterOverflow)?;
            super::condition_program::holds_for_entry(*self, program, entering, controller)
                .map_err(|_| crate::CardPackError::EntryCounterOverflow)
        };
        let mut counters = self
            .pack
            .entry_counters_for_abilities(
                abilities,
                &crate::cardpack::entry_counter_context::EntryCounterContext {
                    sunburst_counter: cast_source.and_then(|source| source.sunburst_counter),
                    chosen_x,
                    creature_died: deaths > 0,
                    revolt: super::revolt::active(*self, controller)
                        .ok_or(EngineFault::ProgramEvaluation)?,
                    mana: cast_source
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
                    prospective_count: Some(&prospective),
                    condition: Some(&holds),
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
