//! Storied observes current characteristics before state-based removals (CR 702.195).
use super::EngineFault;
use crate::{
    CardPack,
    state::{
        CharacteristicQuery, CharacteristicRules, DesignationKindId, DesignationOccurrenceId,
        DesignationState, Duration, MagicEventKind, MagicState, ObjectRole, RulesSource,
        TypedValue,
        enduring_story::{DESIGNATION, RULE},
    },
};
use std::collections::{BTreeMap, BTreeSet};
use vizier_core::PlayerId;
use vizier_engine::designation_unique::{DesignationAccess, plan_unique};

pub(super) fn permanent_mutations(
    state: &MagicState,
    pack: &CardPack,
    rules: &CharacteristicRules,
    checked: bool,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let catalog = pack.catalog();
    let Some(storied) = catalog.registries.keywords.id_for("Storied") else {
        return Ok(Vec::new());
    };
    let artifact = catalog.registries.card_types.id_for("Artifact");
    let legendary = catalog.registries.supertypes.id_for("Legendary");
    let saga = catalog.registries.subtypes.id_for("Saga");
    let mut query = CharacteristicQuery::cached(state, catalog, rules, checked);
    let mut counts = BTreeMap::<PlayerId, usize>::new();
    let mut controllers = BTreeSet::new();
    for (object, value) in state.active_objects() {
        let ObjectRole::Permanent(permanent) = &value.role else {
            continue;
        };
        if permanent.phased_out {
            continue;
        }
        let current = query
            .derive_shared(object)
            .map_err(|_| EngineFault::Characteristics)?;
        let Some(controller) = current.controller else {
            continue;
        };
        if current.keywords.contains(&storied) {
            controllers.insert(controller);
        }
        if artifact.is_some_and(|kind| current.type_line.card_types.contains(&kind))
            || legendary.is_some_and(|kind| current.type_line.supertypes.contains(&kind))
            || saga.is_some_and(|kind| current.type_line.subtypes.contains(&kind))
        {
            *counts.entry(controller).or_default() += 1;
        }
    }
    Ok(controllers
        .into_iter()
        .filter(|player| counts.get(player).copied().unwrap_or(0) >= 3)
        .filter_map(|player| grant(state, player))
        .collect())
}

fn grant(state: &MagicState, player: PlayerId) -> Option<MagicEventKind> {
    let before = &state.active_instance().players.get(&player)?.designations;
    let access = StoryAccess { state, before };
    let after = plan_unique(&access, DESIGNATION)?;
    Some(MagicEventKind::PlayerDesignationsChanged {
        game: state.active_game_id(),
        player,
        before: before.clone(),
        after,
    })
}

struct StoryAccess<'a> {
    state: &'a MagicState,
    before: &'a [DesignationState],
}
impl DesignationAccess for StoryAccess<'_> {
    type Record = DesignationState;
    fn eligible(&self) -> bool {
        true
    }
    fn records(&self) -> &[DesignationState] {
        self.before
    }
    fn kind(record: &DesignationState) -> DesignationKindId {
        record.kind
    }
    fn create(&self, kind: DesignationKindId) -> DesignationState {
        DesignationState {
            id: DesignationOccurrenceId(self.state.next_transaction.0),
            kind,
            slot: 0,
            value: TypedValue::Bool(true),
            source: RulesSource::Rule(RULE),
            created_at: self.state.next_timestamp,
            duration: Duration::Permanent,
        }
    }
}

#[cfg(test)]
#[path = "storied_tests.rs"]
pub(crate) mod tests;
