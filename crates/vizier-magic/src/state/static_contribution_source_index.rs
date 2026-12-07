use std::cell::RefCell;
use std::sync::Arc;

use vizier_content_magic::{DefinitionCatalog, StaticOperation};
use vizier_core::ObjectId;

#[path = "static_contribution_source_index_base.rs"]
mod base;
#[path = "static_contribution_source_cache.rs"]
mod printed;
#[path = "static_contribution_source_refresh.rs"]
mod refresh;
#[cfg(test)]
#[path = "static_contribution_source_refresh_tests.rs"]
mod refresh_tests;
#[path = "static_contribution_source_targets.rs"]
mod targets;
use targets::SourceCandidates;

type Scopes = (bool, bool, bool, bool, bool, bool, bool);

use super::{CharacteristicError, CharacteristicRules, GameInstanceId, MagicState, ObjectRole};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StaticContributionSourceScope {
    All,
    BeforePowerToughness,
    Control,
    BasePowerToughness,
    LandManaProduction,
}

/// The index behind a shared pointer, as the characteristic index is: a
/// clone shares it until either invalidates its own.
#[derive(Debug, Default)]
pub(crate) struct StaticContributionSourceIndexCache {
    index: RefCell<Option<Arc<StaticContributionSourceIndex>>>,
}

#[cfg(test)]
impl StaticContributionSourceIndexCache {
    pub(super) fn is_populated(&self) -> bool {
        self.index.borrow().is_some()
    }
}

impl Clone for StaticContributionSourceIndexCache {
    fn clone(&self) -> Self {
        Self {
            index: RefCell::new(self.index.borrow().clone()),
        }
    }
}

impl PartialEq for StaticContributionSourceIndexCache {
    fn eq(&self, _other: &Self) -> bool {
        true
    }
}

impl Eq for StaticContributionSourceIndexCache {}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct StaticContributionSourceIndex {
    mutation: u64,
    sources: SourceCandidates,
    before_power_toughness: SourceCandidates,
    control: SourceCandidates,
    base_power_toughness: SourceCandidates,
    land_mana_production: SourceCandidates,
    ability_removal_sources: Vec<ObjectId>,
    keyword_removal_sources: Vec<ObjectId>,
    keyword_grant_sources: SourceCandidates,
}

impl MagicState {
    pub(crate) fn static_contribution_source_candidates(
        &self,
        game: GameInstanceId,
        catalog: &DefinitionCatalog,
        rules: &CharacteristicRules,
        scope: StaticContributionSourceScope,
    ) -> Result<Vec<ObjectId>, CharacteristicError> {
        let sources = self.with_static_source_index(game, catalog, rules, |index| {
            index.sources(scope).to_vec()
        })?;
        #[cfg(any(test, feature = "runtime-profiling"))]
        super::profile::record_static_contribution_source_query(sources.len());
        if !sources.is_empty() {
            // A static ability may apply: the derivation reads its sources.
            super::note_board_read();
        }
        Ok(sources)
    }

    /// Whether `object` is a static contribution source as the index of its
    /// game has it, or `None` when that index is absent or out of date.
    pub(crate) fn known_static_source(&self, object: ObjectId) -> Option<bool> {
        let game = self.objects().get(object)?.game;
        let runtime = self.instances.runtime(game)?;
        let index = runtime.indexes.static_sources.index.borrow();
        let index = index.as_ref()?;
        if index.mutation != runtime.objects.mutation() {
            return None;
        }
        Some(
            index.sources.all.binary_search(&object).is_ok()
                || index
                    .before_power_toughness
                    .all
                    .binary_search(&object)
                    .is_ok()
                || index.keyword_removal_sources.binary_search(&object).is_ok(),
        )
    }

    pub(crate) fn validate_static_contribution_source_index(
        &self,
        catalog: &DefinitionCatalog,
        rules: &CharacteristicRules,
    ) -> Result<bool, CharacteristicError> {
        for (game, _) in self.instances.iter() {
            let active =
                StaticContributionSourceIndex::build_active_reference(self, game, catalog, rules)?;
            let may_grant = self.characteristic_effects_may_grant_abilities(game, rules)?;
            let may_grant_removal = may_grant || self.has_retained_static(game)?;
            let valid = self.with_static_source_index(game, catalog, rules, |index| {
                let covers_removal = if may_grant_removal {
                    active.ability_removal_sources.is_empty()
                        || !index.ability_removal_sources.is_empty()
                } else {
                    active
                        .ability_removal_sources
                        .iter()
                        .all(|id| index.ability_removal_sources.binary_search(id).is_ok())
                };
                index
                    .keyword_grant_sources
                    .covers(&active.keyword_grant_sources)
                    && covers_removal
                    && active
                        .keyword_removal_sources
                        .iter()
                        .all(|id| index.keyword_removal_sources.binary_search(id).is_ok())
                    && (may_grant
                        || [
                            StaticContributionSourceScope::All,
                            StaticContributionSourceScope::BeforePowerToughness,
                            StaticContributionSourceScope::Control,
                            StaticContributionSourceScope::BasePowerToughness,
                            StaticContributionSourceScope::LandManaProduction,
                        ]
                        .into_iter()
                        .all(|scope| index.candidates(scope).covers(active.candidates(scope))))
            })?;
            if !valid {
                return Ok(false);
            }
        }
        Ok(true)
    }

    #[cfg(any(test, feature = "performance-harness"))]
    pub(crate) fn invalidate_static_contribution_source_index(&mut self) {
        for game in self
            .instances
            .iter()
            .map(|(game, _)| game)
            .collect::<Vec<_>>()
        {
            self.invalidate_static_contribution_source_index_in(game);
        }
    }

    pub(crate) fn invalidate_static_contribution_source_index_in(&mut self, game: GameInstanceId) {
        #[cfg(any(test, feature = "runtime-profiling"))]
        super::profile::record_static_contribution_source_index_invalidation();
        if let Some(runtime) = self.instances.runtime_mut(game) {
            runtime.indexes.static_sources.index.get_mut().take();
        }
    }

    #[cfg(all(test, feature = "performance-harness"))]
    pub(crate) fn omit_static_contribution_sources_for_test(
        &mut self,
        scope: StaticContributionSourceScope,
    ) {
        let game = self.active_game_id();
        let index = Arc::make_mut(
            self.instances
                .runtime_mut(game)
                .expect("active game")
                .indexes
                .static_sources
                .index
                .get_mut()
                .as_mut()
                .expect("test must build the static contribution source index first"),
        );
        match scope {
            StaticContributionSourceScope::All => index.sources.clear(),
            StaticContributionSourceScope::BasePowerToughness => index.base_power_toughness.clear(),
            StaticContributionSourceScope::Control => index.control.clear(),
            StaticContributionSourceScope::BeforePowerToughness => {
                index.before_power_toughness.clear();
            }
            StaticContributionSourceScope::LandManaProduction => {
                index.land_mana_production.clear();
            }
        }
    }
}

impl StaticContributionSourceIndex {
    fn sources(&self, scope: StaticContributionSourceScope) -> &[ObjectId] {
        match scope {
            StaticContributionSourceScope::All => &self.sources.all,
            StaticContributionSourceScope::Control => &self.control.all,
            StaticContributionSourceScope::BasePowerToughness => &self.base_power_toughness.all,
            StaticContributionSourceScope::BeforePowerToughness => &self.before_power_toughness.all,
            StaticContributionSourceScope::LandManaProduction => &self.land_mana_production.all,
        }
    }

    fn build_base_candidates(
        state: &MagicState,
        game: GameInstanceId,
        catalog: &DefinitionCatalog,
        rules: &CharacteristicRules,
    ) -> Result<Self, CharacteristicError> {
        let mut sources = SourceCandidates::default();
        let mut before_power_toughness = SourceCandidates::default();
        let mut control = SourceCandidates::default();
        let mut base_power_toughness = SourceCandidates::default();
        let mut land_mana_production = SourceCandidates::default();
        let mut ability_removal_sources = Vec::new();
        let mut keyword_removal_sources = Vec::new();
        let mut keyword_grant_sources = SourceCandidates::default();
        let mut printed = printed::PrintedSourceCache::default();
        for (object, value) in state.objects_in_game(game) {
            let (all, before, land_mana, base, removal, self_only, can_control) =
                printed.scopes(state, catalog, rules, object, value)?;
            if removal {
                ability_removal_sources.push(object);
            }
            let (removes, grants, self_grants) =
                targets::printed_keyword_changes(state, catalog, object);
            if removes {
                keyword_removal_sources.push(object);
            }
            if grants {
                keyword_grant_sources.insert(object, self_grants);
            }
            if all {
                sources.insert(object, self_only);
            }
            if can_control {
                control.insert(object, self_only);
            }
            if before {
                before_power_toughness.insert(object, self_only);
            }
            if base {
                base_power_toughness.insert(object, self_only);
            }
            if land_mana {
                land_mana_production.insert(object, self_only);
            }
        }
        #[cfg(any(test, feature = "runtime-profiling"))]
        super::profile::record_static_contribution_source_index_build(
            state.objects_in_game(game).count(),
            sources.all.len(),
        );
        Ok(Self {
            mutation: state
                .instances
                .runtime(game)
                .ok_or(CharacteristicError::UnknownObject)?
                .objects
                .mutation(),
            sources,
            before_power_toughness,
            control,
            base_power_toughness,
            land_mana_production,
            ability_removal_sources,
            keyword_removal_sources,
            keyword_grant_sources,
        })
    }

    fn build_active_reference(
        state: &MagicState,
        game: GameInstanceId,
        catalog: &DefinitionCatalog,
        rules: &CharacteristicRules,
    ) -> Result<Self, CharacteristicError> {
        let mut sources = SourceCandidates::default();
        let mut before_power_toughness = SourceCandidates::default();
        let mut control = SourceCandidates::default();
        let mut base_power_toughness = SourceCandidates::default();
        let mut land_mana_production = SourceCandidates::default();
        let mut ability_removal_sources = Vec::new();
        let mut keyword_removal_sources = Vec::new();
        let mut keyword_grant_sources = SourceCandidates::default();
        for (object, _) in state.objects_in_game(game) {
            let (all, before, land_mana, base, removal, self_only, can_control) =
                active_static_contribution_scopes(state, catalog, rules, object)?;
            if removal {
                ability_removal_sources.push(object);
            }
            let (removes, grants, self_grants) =
                targets::printed_keyword_changes(state, catalog, object);
            if removes {
                keyword_removal_sources.push(object);
            }
            if grants {
                keyword_grant_sources.insert(object, self_grants);
            }
            if all {
                sources.insert(object, self_only);
            }
            if can_control {
                control.insert(object, self_only);
            }
            if before {
                before_power_toughness.insert(object, self_only);
            }
            if base {
                base_power_toughness.insert(object, self_only);
            }
            if land_mana {
                land_mana_production.insert(object, self_only);
            }
        }
        #[cfg(any(test, feature = "runtime-profiling"))]
        super::profile::record_static_contribution_source_reference_scan(
            state.objects_in_game(game).count(),
            sources.all.len(),
        );
        Ok(Self {
            mutation: state
                .instances
                .runtime(game)
                .ok_or(CharacteristicError::UnknownObject)?
                .objects
                .mutation(),
            sources,
            before_power_toughness,
            control,
            base_power_toughness,
            land_mana_production,
            ability_removal_sources,
            keyword_removal_sources,
            keyword_grant_sources,
        })
    }
}

impl MagicState {
    pub(crate) fn copiable_control_source(
        catalog: &DefinitionCatalog,
        rules: &CharacteristicRules,
        object: &super::ObjectState,
    ) -> Result<bool, CharacteristicError> {
        if !matches!(object.role, ObjectRole::Permanent(_)) {
            return Ok(false);
        }
        let abilities = super::characteristics::copiable_ability_ids(object, catalog, rules)?;
        let (_, _, _, _, _, _, can_control) =
            ability_contribution_scopes(catalog, abilities.iter().copied())?;
        Ok(can_control)
    }
}

fn base_static_contribution_scopes(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
) -> Result<Scopes, CharacteristicError> {
    let object_state = state
        .objects()
        .get(object)
        .ok_or(CharacteristicError::UnknownObject)?;
    if !matches!(
        object_state.role,
        ObjectRole::Permanent(_) | ObjectRole::ZoneCard
    ) || (matches!(object_state.role, ObjectRole::ZoneCard) && object_state.is_token())
    {
        return Ok((false, false, false, false, false, true, false));
    }
    // Candidate membership must not depend on mutable level or counter gates.
    // Evaluation filters these copiable abilities at the source's current band.
    let abilities = super::characteristics::copiable_ability_ids(object_state, catalog, rules)?;
    ability_contribution_scopes(
        catalog,
        zone_scoped_abilities(state, catalog, object_state, &abilities),
    )
}

fn active_static_contribution_scopes(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
) -> Result<Scopes, CharacteristicError> {
    let object_state = state
        .objects()
        .get(object)
        .ok_or(CharacteristicError::UnknownObject)?;
    if !matches!(
        object_state.role,
        ObjectRole::Permanent(_) | ObjectRole::ZoneCard
    ) || (matches!(object_state.role, ObjectRole::ZoneCard) && object_state.is_token())
    {
        return Ok((false, false, false, false, false, true, false));
    }
    let current = super::derive_without_static(state, catalog, rules, object)?;
    ability_contribution_scopes(
        catalog,
        zone_scoped_abilities(state, catalog, object_state, &current.abilities),
    )
}

fn ability_contribution_scopes(
    catalog: &DefinitionCatalog,
    abilities: impl Iterator<Item = vizier_content_magic::AbilityDefId>,
) -> Result<Scopes, CharacteristicError> {
    let mut all = false;
    let mut before = false;
    let mut land_mana = false;
    let mut base = false;
    let mut removal = false;
    let mut self_only = true;
    let mut can_control = false;
    for ability in abilities {
        for contribution in &catalog
            .ability(ability)
            .ok_or(CharacteristicError::UnknownAbility)?
            .static_contributions
        {
            all = true;
            self_only &= contribution.selector.object_relation
                == vizier_content_magic::StaticObjectRelation::Source;
            let operations = catalog
                .static_operations(contribution.program)
                .map_err(|_| CharacteristicError::UnknownEffectOperation)?;
            can_control |= operations.iter().any(|operation| {
                matches!(
                    operation,
                    StaticOperation::SetControllerToSourceController
                        | StaticOperation::SetControllerToMonarch
                        | StaticOperation::GrantAbility { .. }
                )
            });
            removal |= operations.iter().any(|operation| {
                matches!(operation, StaticOperation::RemoveAllAbilities { .. })
                    || super::characteristics::removes_abilities_in_type_layer(operation)
            });
            // Exclude only operations known to affect numeric characteristics.
            // Mixed and unclassified programs remain candidates for earlier layers.
            before |= operations.iter().any(|operation| {
                !matches!(
                    operation,
                    StaticOperation::ModifyPowerToughness { keyword: None, .. }
                        | StaticOperation::ModifyAttachedPowerToughnessHalfControllerBasicLands(_)
                        | StaticOperation::ModifyAttachedPowerToughnessSnowLands
                        | StaticOperation::SetConstantBasePowerToughness { .. }
                )
            });
            base |= operations.iter().any(|operation| {
                matches!(
                    operation,
                    StaticOperation::SetConstantBasePowerToughness { .. }
                        | StaticOperation::AnimateBasicLand { .. }
                )
            });
            land_mana |= operations
                .iter()
                .any(|operation| matches!(operation, StaticOperation::LandManaProduction(_)));
        }
    }
    Ok((
        all,
        before,
        land_mana,
        base,
        removal,
        self_only,
        can_control,
    ))
}

// Nonpermanent cards can supply only their own explicitly zone-scoped grants.
// Ordinary battlefield statics in a hand or library are not index candidates.
fn zone_scoped_abilities<'a>(
    state: &MagicState,
    catalog: &'a DefinitionCatalog,
    object: &super::ObjectState,
    abilities: &'a [vizier_content_magic::AbilityDefId],
) -> impl Iterator<Item = vizier_content_magic::AbilityDefId> + 'a {
    let zone_card = matches!(object.role, ObjectRole::ZoneCard);
    let scope = zone_card
        .then(|| super::characteristics::static_source_scope(state, object))
        .flatten();
    abilities.iter().copied().filter(move |id| {
        !zone_card
            || catalog.ability(*id).is_some_and(|ability| {
                scope.is_some_and(|(zone, _)| {
                    ability.active_zones.zones.contains(&zone)
                        || ability
                            .active_zones
                            .zones
                            .contains(&vizier_content_magic::AbilityZone::Any)
                }) && ability.static_contributions.iter().any(|contribution| {
                    contribution.selector.object_relation
                        == vizier_content_magic::StaticObjectRelation::Source
                })
            })
    })
}
