//! Partition static sources by whether they can affect a different object.
use super::{
    CharacteristicError, CharacteristicRules, DefinitionCatalog, GameInstanceId, MagicState,
    ObjectId, ObjectRole, StaticContributionSourceIndex, StaticContributionSourceScope,
    StaticOperation,
};
use crate::state::CardSubstrate;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SourceCandidates {
    pub all: Vec<ObjectId>,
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

    /// The sources of `for_object` for a spell or a card outside the
    /// battlefield: those that reach such an object, and the object itself.
    pub(super) fn reaching(&self, object: ObjectId, reaching: &[ObjectId]) -> Vec<ObjectId> {
        let mut candidates = reaching
            .iter()
            .copied()
            .filter(|source| self.external.binary_search(source).is_ok())
            .collect::<Vec<_>>();
        if self.all.binary_search(&object).is_ok()
            && let Err(position) = candidates.binary_search(&object)
        {
            candidates.insert(position, object);
        }
        candidates
    }

    #[cfg(all(any(test, feature = "test-support"), feature = "performance-harness"))]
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
    /// Every object of `game` that can be the source of a contribution to
    /// some object.
    pub fn static_contribution_sources_in_game(
        &self,
        catalog: &DefinitionCatalog,
        rules: &CharacteristicRules,
        game: GameInstanceId,
    ) -> Result<Vec<ObjectId>, CharacteristicError> {
        if self.characteristic_effects_may_grant_abilities(game, rules)? {
            return Ok(self.objects_that_may_hold_a_static(game));
        }
        self.with_static_source_index(game, catalog, rules, |index| {
            index
                .candidates(StaticContributionSourceScope::All)
                .all
                .clone()
        })
    }

    fn objects_that_may_hold_a_static(&self, game: GameInstanceId) -> Vec<ObjectId> {
        self.objects_in_game(game)
            .filter_map(|(id, object)| {
                (matches!(
                    object.role,
                    ObjectRole::Permanent(_) | ObjectRole::Emblem { .. }
                ) || (matches!(object.role, ObjectRole::ZoneCard) && !object.is_token()))
                .then_some(id)
            })
            .collect()
    }

    pub fn static_contribution_sources_for_object(
        &self,
        catalog: &DefinitionCatalog,
        rules: &CharacteristicRules,
        scope: StaticContributionSourceScope,
        object: ObjectId,
    ) -> Result<Vec<ObjectId>, CharacteristicError> {
        let target = self
            .objects()
            .get(object)
            .ok_or(CharacteristicError::UnknownObject)?;
        let game = target.game;
        let permanent = matches!(target.role, ObjectRole::Permanent(_));
        // A temporary grant can introduce a new static ability. Its recipient
        // need not have been a printed static source; retain all permanents.
        let sources = if self.characteristic_effects_may_grant_abilities(game, rules)? {
            let mut sources = self.objects_that_may_hold_a_static(game);
            // A spell states its own characteristics on the stack (rule
            // 113.6).
            if matches!(target.role, ObjectRole::Spell(_))
                && let Err(position) = sources.binary_search(&object)
            {
                sources.insert(position, object);
            }
            sources
        } else {
            self.with_static_source_index(game, catalog, rules, |index| {
                // A narrower selection must retain the original structural dependency.
                if !index.sources(scope).is_empty() {
                    super::super::note_read(super::super::MemoReads::STRUCTURE);
                }
                if permanent {
                    index.candidates(scope).for_object(object)
                } else {
                    index
                        .candidates(scope)
                        .reaching(object, &index.zone_reaching)
                }
            })?
        };
        if !sources.is_empty() {
            super::super::note_read(super::super::MemoReads::STRUCTURE);
        }
        #[cfg(any(test, feature = "runtime-profiling", feature = "test-support"))]
        super::super::profile::record_static_contribution_source_query(sources.len());
        Ok(sources)
    }

    pub fn keyword_change_sources(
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
            super::super::note_read(super::super::MemoReads::STRUCTURE);
            let mut sources = index.keyword_grant_sources.for_object(object);
            sources.extend_from_slice(&index.keyword_removal_sources);
            sources.sort_unstable();
            sources.dedup();
            sources
        })
    }

    #[cfg(all(any(test, feature = "test-support"), feature = "performance-harness"))]
    pub fn use_full_static_source_scan_for_test(&mut self) {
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
    let zone = match source.role {
        ObjectRole::Permanent(_) => vizier_content_magic::AbilityZone::Battlefield,
        ObjectRole::ZoneCard => {
            let Some((zone, _)) = super::super::characteristics::static_source_scope(state, source)
            else {
                return (false, false, true);
            };
            zone
        }
        ObjectRole::Spell(_)
        | ObjectRole::StackAbility(_)
        | ObjectRole::InherentAbility(_)
        | ObjectRole::Emblem { .. } => return (false, false, true),
    };
    let Some(card) = source.representation.card_like() else {
        return (false, false, true);
    };
    // A Room permanent has the abilities of its unlocked halves (rule 709.5).
    let room = matches!(source.role, ObjectRole::Permanent(_))
        .then(|| super::super::room_doors::room_faces(source, catalog))
        .flatten();
    let abilities = match (room, &card.copy) {
        (Some(faces), _) => std::borrow::Cow::Owned(
            faces
                .iter()
                .filter_map(|face| catalog.face(*face))
                .flat_map(|face| face.abilities.iter().copied())
                .collect::<Vec<_>>(),
        ),
        // A copy has the abilities of its copiable values, also after the
        // copied object has left (rule 707.2).
        (None, Some(copy)) => std::borrow::Cow::Borrowed(copy.copiable.abilities.as_slice()),
        (None, None) => {
            let Some(face) = catalog.face(card.face.face) else {
                return (false, false, true);
            };
            std::borrow::Cow::Borrowed(face.abilities.as_slice())
        }
    };
    let mut removes = false;
    let mut grants = false;
    let mut self_only = true;
    for ability in abilities
        .iter()
        .copied()
        .chain(crate::state::perpetual::granted_abilities(
            &source.designations,
        ))
        .filter_map(|id| catalog.ability(id))
        .filter(|ability| {
            ability.kind == vizier_content_magic::AbilityKind::Static
                && ability.active_zones.zones.contains(&zone)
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
                        matches!(
                            operation,
                            StaticOperation::RemoveSelectedKeyword(_)
                                | StaticOperation::Prohibited(
                                    vizier_rules::ProhibitedAct::HaveKeyword(_)
                                )
                        )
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

/// Whether the card of `object` has an ability that functions in a zone
/// outside the battlefield and affects other objects from there (rule 113.6b).
/// Every face counts, so the answer holds for the card in every zone.
pub(super) fn supplies_from_a_zone(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    object: ObjectId,
) -> bool {
    let Some(card) = state
        .objects()
        .get(object)
        .and_then(|object| object.representation.card_like())
    else {
        return false;
    };
    let definition = match &card.substrate {
        CardSubstrate::Components { definition, .. }
        | CardSubstrate::Virtual { definition, .. } => *definition,
        CardSubstrate::Token { .. } | CardSubstrate::Opaque { .. } => return false,
    };
    catalog.card(definition).is_some_and(|card| {
        card.faces
            .iter()
            .filter_map(|face| catalog.face(*face))
            .flat_map(|face| &face.abilities)
            .filter_map(|ability| catalog.ability(*ability))
            .any(|ability| {
                ability.kind == vizier_content_magic::AbilityKind::Static
                    && ability.active_zones.zones.iter().any(|zone| {
                        !matches!(
                            zone,
                            vizier_content_magic::AbilityZone::Battlefield
                                | vizier_content_magic::AbilityZone::Any
                        )
                    })
                    && ability.static_contributions.iter().any(|contribution| {
                        contribution.selector.object_relation
                            != vizier_content_magic::StaticObjectRelation::Source
                    })
            })
    })
}
