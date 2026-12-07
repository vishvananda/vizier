//! Partition static sources by whether they can affect a different object.
use super::{
    CharacteristicError, CharacteristicRules, DefinitionCatalog, GameInstanceId, MagicState,
    ObjectId, ObjectRole, StaticContributionSourceIndex, StaticContributionSourceScope,
    StaticOperation,
};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct SourceCandidates {
    pub(super) all: Vec<ObjectId>,
    external: Vec<ObjectId>,
}

impl SourceCandidates {
    pub(super) fn covers(&self, active: &Self) -> bool {
        active
            .all
            .iter()
            .all(|id| self.all.binary_search(id).is_ok())
            && active
                .external
                .iter()
                .all(|id| self.external.binary_search(id).is_ok())
    }

    pub(super) fn insert(&mut self, source: ObjectId, self_only: bool) {
        insert_id(&mut self.all, source);
        if !self_only {
            insert_id(&mut self.external, source);
        }
    }

    pub(super) fn remove(&mut self, source: ObjectId) {
        remove_id(&mut self.all, source);
        remove_id(&mut self.external, source);
    }

    pub(super) fn for_object(&self, object: ObjectId) -> Vec<ObjectId> {
        let mut candidates = self.external.clone();
        if self.all.binary_search(&object).is_ok()
            && let Err(position) = candidates.binary_search(&object)
        {
            candidates.insert(position, object);
        }
        candidates
    }

    #[cfg(all(test, feature = "performance-harness"))]
    pub(super) fn clear(&mut self) {
        self.all.clear();
        self.external.clear();
    }
}

pub(super) fn insert_id(ids: &mut Vec<ObjectId>, id: ObjectId) {
    if let Err(position) = ids.binary_search(&id) {
        ids.insert(position, id);
    }
}

pub(super) fn remove_id(ids: &mut Vec<ObjectId>, id: ObjectId) {
    if let Ok(position) = ids.binary_search(&id) {
        ids.remove(position);
    }
}

impl StaticContributionSourceIndex {
    pub(super) fn candidates(&self, scope: StaticContributionSourceScope) -> &SourceCandidates {
        match scope {
            StaticContributionSourceScope::All => &self.sources,
            StaticContributionSourceScope::Control => &self.control,
            StaticContributionSourceScope::BeforePowerToughness => &self.before_power_toughness,
            StaticContributionSourceScope::BasePowerToughness => &self.base_power_toughness,
            StaticContributionSourceScope::LandManaProduction => &self.land_mana_production,
        }
    }
}

impl MagicState {
    pub(crate) fn static_contribution_sources_for_object(
        &self,
        catalog: &DefinitionCatalog,
        rules: &CharacteristicRules,
        scope: StaticContributionSourceScope,
        object: ObjectId,
    ) -> Result<Vec<ObjectId>, CharacteristicError> {
        let game = self
            .objects()
            .get(object)
            .ok_or(CharacteristicError::UnknownObject)?
            .game;
        // A temporary grant can introduce a new static ability. Its recipient
        // need not have been a printed static source; retain all permanents.
        let sources = if self.characteristic_effects_may_grant_abilities(game, rules)? {
            self.objects_in_game(game)
                .filter_map(|(id, object)| {
                    (matches!(object.role, ObjectRole::Permanent(_))
                        || (matches!(object.role, ObjectRole::ZoneCard) && !object.is_token()))
                    .then_some(id)
                })
                .collect()
        } else {
            self.with_static_source_index(game, catalog, rules, |index| {
                // A narrower selection must retain the original board dependency.
                if !index.sources(scope).is_empty() {
                    super::super::note_board_read();
                }
                index.candidates(scope).for_object(object)
            })?
        };
        if !sources.is_empty() {
            super::super::note_board_read();
        }
        #[cfg(any(test, feature = "runtime-profiling"))]
        super::super::profile::record_static_contribution_source_query(sources.len());
        Ok(sources)
    }

    pub(crate) fn keyword_change_sources(
        &self,
        game: GameInstanceId,
        catalog: &DefinitionCatalog,
        rules: &CharacteristicRules,
        object: ObjectId,
    ) -> Result<Vec<ObjectId>, CharacteristicError> {
        self.with_static_source_index(game, catalog, rules, |index| {
            if index.keyword_removal_sources.is_empty() {
                return Vec::new();
            }
            super::super::note_board_read();
            let mut sources = index.keyword_grant_sources.for_object(object);
            sources.extend_from_slice(&index.keyword_removal_sources);
            sources.sort_unstable();
            sources.dedup();
            sources
        })
    }

    #[cfg(all(test, feature = "performance-harness"))]
    pub(crate) fn use_full_static_source_scan_for_test(&mut self) {
        let game = self.active_game_id();
        let all_objects = self.objects_in_game(game).map(|(id, _)| id).collect();
        let cache = &mut self
            .instances
            .runtime_mut(game)
            .unwrap()
            .indexes
            .static_sources;
        let index =
            std::sync::Arc::make_mut(cache.index.get_mut().as_mut().expect("warm source index"));
        for sources in [
            &mut index.sources,
            &mut index.before_power_toughness,
            &mut index.base_power_toughness,
            &mut index.land_mana_production,
        ] {
            sources.external.clone_from(&sources.all);
        }
        index.keyword_removal_sources = all_objects;
        index
            .keyword_grant_sources
            .external
            .clone_from(&index.sources.all);
    }
}

/// Match the printed-face semantics of the timestamp-ordered keyword pass.
/// Candidate selection may be broader than evaluation, but never narrower.
pub(super) fn printed_keyword_changes(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    object: ObjectId,
) -> (bool, bool, bool) {
    let Some(source) = state.objects().get(object) else {
        return (false, false, true);
    };
    if !matches!(source.role, ObjectRole::Permanent(_)) {
        return (false, false, true);
    }
    let Some(face) = source
        .representation
        .card_like()
        .and_then(|card| catalog.face(card.face.face))
    else {
        return (false, false, true);
    };
    let mut removes = false;
    let mut grants = false;
    let mut self_only = true;
    for ability in face
        .abilities
        .iter()
        .filter_map(|id| catalog.ability(*id))
        .filter(|ability| {
            ability.kind == vizier_content_magic::AbilityKind::Static
                && ability
                    .active_zones
                    .zones
                    .contains(&vizier_content_magic::AbilityZone::Battlefield)
        })
    {
        removes |= ability
            .programs
            .continuous
            .iter()
            .filter_map(|id| catalog.program(*id))
            .any(|program| {
                vizier_content_magic::decode_static_global_keyword_removal(program).is_some()
            });
        for contribution in &ability.static_contributions {
            removes |= catalog
                .program(contribution.program)
                .is_some_and(|program| {
                    vizier_content_magic::decode_static_global_keyword_removal(program).is_some()
                });
            removes |= catalog
                .static_operations(contribution.program)
                .is_ok_and(|operations| {
                    operations.iter().any(|operation| {
                        matches!(operation, StaticOperation::RemoveSelectedKeyword(_))
                    })
                });
            if catalog
                .static_operations(contribution.program)
                .is_ok_and(|operations| {
                    operations.iter().any(|operation| {
                        matches!(
                            operation,
                            StaticOperation::GrantSelectedKeyword(_)
                                | StaticOperation::ModifyPowerToughness {
                                    keyword: Some(_),
                                    ..
                                }
                        )
                    })
                })
            {
                grants = true;
                self_only &= contribution.selector.object_relation
                    == vizier_content_magic::StaticObjectRelation::Source;
            }
        }
    }
    (removes, grants, self_only)
}
