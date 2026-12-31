//! Noncopiable keyword grants from completed Magic rules procedures.
use super::{CurrentCharacteristics, suspect};
use crate::state::perpetual::AbilityChange;
use crate::state::{
    MANA_HASTE_DESIGNATION, MagicState, RIOT_HASTE_DESIGNATION, Timestamp, TypedValue,
    keyword_counter_stamps,
};
use std::cmp::Reverse;
use vizier_content_magic::{AbilityDefId, DefinitionCatalog, GrantedKeyword, named_conjure};
use vizier_core::ObjectId;

pub(super) struct Pending {
    suspect: Option<Timestamp>,
    riot: Option<Timestamp>,
    exalted: Option<Timestamp>,
    counter_grants: Vec<(Timestamp, GrantedKeyword)>,
    perpetual: Vec<(Timestamp, AbilityChange)>,
}
impl Pending {
    pub(super) fn new(state: &MagicState, object: ObjectId) -> Self {
        let mut counter_grants = state
            .objects()
            .get(object)
            .and_then(|state| state.keyword_counter_stamps.as_deref())
            .map_or_else(Vec::new, |stamps| {
                stamps
                    .iter()
                    .filter_map(|(&kind, &time)| {
                        keyword_counter_stamps::keyword(kind).map(|keyword| (time, keyword))
                    })
                    .collect()
            });
        counter_grants.sort_unstable_by_key(|(time, _)| Reverse(*time));
        let mut perpetual: Vec<_> = state.objects().get(object).map_or_else(Vec::new, |state| {
            crate::state::perpetual::ability_changes(&state.designations).collect()
        });
        perpetual.sort_unstable_by_key(|change| Reverse(*change));
        Self {
            suspect: suspect::timestamp(state, object),
            riot: riot_timestamp(state, object),
            exalted: state
                .objects()
                .get(object)
                .and_then(|object| object.keyword_counter_stamps.as_deref())
                .and_then(|stamps| stamps.get(&crate::counter_kind::EXALTED_COUNTER))
                .copied(),
            counter_grants,
            perpetual,
        }
    }
    pub(super) fn grant_before(
        &mut self,
        limit: Option<Timestamp>,
        catalog: &DefinitionCatalog,
        current: &mut CurrentCharacteristics,
    ) {
        while let Some(&(timestamp, change)) = self.perpetual.last()
            && limit.is_none_or(|limit| timestamp <= limit)
        {
            self.perpetual.pop();
            match change {
                AbilityChange::Grant(keyword) => {
                    if let Err(index) = current.keywords.binary_search(&keyword) {
                        current.keywords.insert(index, keyword);
                    }
                }
                // Each instance functions on its own (rule 113.2c).
                AbilityChange::GrantAbility(ability) => {
                    let index = current
                        .abilities
                        .partition_point(|existing| *existing <= ability);
                    current.abilities.insert(index, ability);
                }
                // A removal takes what the other rules granted before it.
                AbilityChange::LoseDoubleTeam => {
                    current
                        .abilities
                        .retain(|ability| !double_team(catalog, *ability));
                }
                AbilityChange::LoseAll => {
                    self.grant_rules(Some(timestamp), catalog, current);
                    current.abilities.clear();
                    current.keywords.clear();
                }
                AbilityChange::Lose(keyword) => {
                    self.grant_rules(Some(timestamp), catalog, current);
                    if let Ok(index) = current.keywords.binary_search(&keyword) {
                        current.keywords.remove(index);
                    }
                }
            }
        }
        self.grant_rules(limit, catalog, current);
    }

    fn grant_rules(
        &mut self,
        limit: Option<Timestamp>,
        catalog: &DefinitionCatalog,
        current: &mut CurrentCharacteristics,
    ) {
        suspect::grant_before(&mut self.suspect, limit, catalog, current);
        // A counter that has the timestamp of an effect was put on after it
        // (rule 613.7c): one ability takes all abilities from a creature and
        // then puts a keyword counter on it.
        // Membership follows layer six. The instance query reads the live
        // number only while this grant survives ability removal.
        if self
            .exalted
            .is_some_and(|time| limit.is_none_or(|limit| time < limit))
        {
            self.exalted = None;
            if let Some(id) = catalog.exalted_counter_ability()
                && let Err(index) = current.abilities.binary_search(&id)
            {
                current.abilities.insert(index, id);
            }
        }
        while let Some(&(timestamp, keyword)) = self.counter_grants.last()
            && limit.is_none_or(|limit| timestamp < limit)
        {
            self.counter_grants.pop();
            if let Some(keyword) = catalog.registries.keywords.id_for(keyword.oracle_name())
                && let Err(index) = current.keywords.binary_search(&keyword)
            {
                current.keywords.insert(index, keyword);
            }
        }
        if self
            .riot
            .is_some_and(|timestamp| limit.is_none_or(|limit| timestamp <= limit))
        {
            self.riot = None;
            if let Some(haste) = catalog.registries.keywords.id_for("Haste")
                && let Err(index) = current.keywords.binary_search(&haste)
            {
                current.keywords.insert(index, haste);
            }
        }
    }
}
/// The newest haste that a designation gives: from riot, or from the mana
/// spent on the permanent's spell.
pub(super) fn riot_timestamp(state: &MagicState, object: ObjectId) -> Option<Timestamp> {
    state
        .objects()
        .get(object)?
        .designations
        .iter()
        .filter(|d| d.value == TypedValue::Bool(true))
        .filter(|d| {
            d.kind == RIOT_HASTE_DESIGNATION
                || d.kind == MANA_HASTE_DESIGNATION && {
                    // The haste can end with its turn.
                    super::note_board_read();
                    crate::state::duration_active(state, &d.duration)
                }
        })
        .map(|d| d.created_at)
        .max()
}

/// A double team ability: its program conjures the duplicate.
fn double_team(catalog: &DefinitionCatalog, ability: AbilityDefId) -> bool {
    catalog
        .ability(ability)
        .and_then(|ability| ability.programs.resolution)
        .and_then(|program| catalog.program(program))
        .is_some_and(|program| {
            named_conjure::applies(&program.operations, vizier_rules::ActionKind::DoubleTeam)
        })
}
