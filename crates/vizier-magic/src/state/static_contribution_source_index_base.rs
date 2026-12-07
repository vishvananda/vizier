//! Skip the layer-7b static query when no base-setting source is present.
use super::{
    CharacteristicError, CharacteristicRules, DefinitionCatalog, GameInstanceId, MagicState,
    ObjectId, StaticContributionSourceScope,
};
impl MagicState {
    /// A conservative absence proof covering every indexed characteristic
    /// source family, including separate keyword and ability-removal sources.
    /// The caller must also exclude retained effects, which may grant sources.
    pub(crate) fn has_no_static_characteristic_sources(
        &self,
        game: GameInstanceId,
        catalog: &DefinitionCatalog,
        rules: &CharacteristicRules,
    ) -> Result<bool, CharacteristicError> {
        self.with_static_source_index(game, catalog, rules, |index| {
            index.sources.all.is_empty()
                && index.before_power_toughness.all.is_empty()
                && index.base_power_toughness.all.is_empty()
                && index.land_mana_production.all.is_empty()
                && index.ability_removal_sources.is_empty()
                && index.keyword_removal_sources.is_empty()
                && index.keyword_grant_sources.all.is_empty()
        })
    }

    pub(crate) fn has_static_base_power_toughness_sources(
        &self,
        game: GameInstanceId,
        catalog: &DefinitionCatalog,
        rules: &CharacteristicRules,
    ) -> Result<bool, CharacteristicError> {
        self.has_static_contribution_sources(
            game,
            catalog,
            rules,
            StaticContributionSourceScope::BasePowerToughness,
        )
    }

    pub(crate) fn has_static_contribution_sources(
        &self,
        game: GameInstanceId,
        catalog: &DefinitionCatalog,
        rules: &CharacteristicRules,
        scope: StaticContributionSourceScope,
    ) -> Result<bool, CharacteristicError> {
        // A captured grant can introduce a static source absent from the printed
        // source index. The candidate query already widens for these grants;
        // its early-exit predicate must use the same conservative contract.
        if self.characteristic_effects_may_grant_abilities(game, rules)?
            || self.has_retained_static(game)?
        {
            return Ok(true);
        }
        self.with_static_source_index(game, catalog, rules, |index| {
            !index.sources(scope).is_empty()
        })
    }
    pub(crate) fn static_ability_removal_sources(
        &self,
        game: GameInstanceId,
        catalog: &DefinitionCatalog,
        rules: &CharacteristicRules,
    ) -> Result<Vec<ObjectId>, CharacteristicError> {
        let sources = self.with_static_source_index(
            game,
            catalog,
            rules,
            |index| -> Result<_, CharacteristicError> {
                if index.ability_removal_sources.is_empty() {
                    return Ok(Vec::new());
                }
                // A granted ability can change which printed sources qualify.
                let sources = if super::super::verifying_memos()
                    || self.characteristic_effects_may_grant_abilities(game, rules)?
                    || self.has_retained_static(game)?
                {
                    &index.before_power_toughness.all
                } else {
                    &index.ability_removal_sources
                };
                Ok(sources.clone())
            },
        )??;
        #[cfg(any(test, feature = "runtime-profiling"))]
        super::super::profile::record_static_contribution_source_query(sources.len());
        if !sources.is_empty() {
            super::super::note_board_read();
        }
        Ok(sources)
    }
}
