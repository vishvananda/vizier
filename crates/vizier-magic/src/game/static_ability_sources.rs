use vizier_content_magic::{AbilityDefinition, StaticOperation};
use vizier_core::ObjectId;

use super::MagicEngine;
use crate::state::room_doors::candidate_ability_ids;
use crate::state::{ObjectRole, ZoneKind};

pub(super) struct StaticAbilitySourceCandidates {
    pub(super) sources: Vec<ObjectId>,
    #[cfg(any(test, feature = "runtime-profiling"))]
    pub(super) objects_scanned: usize,
    #[cfg(any(test, feature = "runtime-profiling"))]
    pub(super) grant_fallback: bool,
}

impl MagicEngine {
    pub(super) fn static_ability_source_candidates(
        &self,
        matches_ability: impl Fn(&AbilityDefinition) -> bool,
    ) -> StaticAbilitySourceCandidates {
        if self.rules_query().has_observer_free_battlefield() {
            if crate::state::verifying_memos() {
                let full = self.static_ability_source_candidates_full(&matches_ability);
                assert!(
                    full.sources.is_empty(),
                    "observer-free battlefield disagreed with static ability source candidates"
                );
            }
            return StaticAbilitySourceCandidates {
                sources: Vec::new(),
                #[cfg(any(test, feature = "runtime-profiling"))]
                objects_scanned: 0,
                #[cfg(any(test, feature = "runtime-profiling"))]
                grant_fallback: false,
            };
        }
        let game = self.state.active_game_id();
        if let Some(non_pt) = self.state.non_pt_observer_candidates(
            game,
            self.pack.catalog(),
            &self.characteristic_rules,
        ) {
            let mut candidates = Vec::new();
            let mut abilities_may_be_granted = false;
            for &source in &non_pt {
                let Some(object) = self.state.objects().get(source) else {
                    continue;
                };
                let ObjectRole::Permanent(permanent) = &object.role else {
                    continue;
                };
                if permanent.phased_out {
                    continue;
                }
                let Ok(abilities) =
                    candidate_ability_ids(object, self.pack.catalog(), &self.characteristic_rules)
                else {
                    continue;
                };
                let mut matched = false;
                for ability in abilities
                    .iter()
                    .filter_map(|ability| self.pack.catalog().ability(*ability))
                {
                    matched |= matches_ability(ability);
                    abilities_may_be_granted |= self.ability_grants_ability(ability);
                }
                if matched {
                    candidates.push(source);
                }
            }
            if !abilities_may_be_granted {
                let fast = StaticAbilitySourceCandidates {
                    sources: candidates,
                    #[cfg(any(test, feature = "runtime-profiling"))]
                    objects_scanned: non_pt.len(),
                    #[cfg(any(test, feature = "runtime-profiling"))]
                    grant_fallback: false,
                };
                if crate::state::verifying_memos() {
                    let full = self.static_ability_source_candidates_full(&matches_ability);
                    let mut fast_sorted = fast.sources.clone();
                    let mut full_sorted = full.sources;
                    fast_sorted.sort_unstable();
                    full_sorted.sort_unstable();
                    assert_eq!(
                        fast_sorted, full_sorted,
                        "non-pt observer candidates disagreed with full static ability scan"
                    );
                }
                return fast;
            }
        }
        self.static_ability_source_candidates_full(&matches_ability)
    }

    fn static_ability_source_candidates_full(
        &self,
        matches_ability: &impl Fn(&AbilityDefinition) -> bool,
    ) -> StaticAbilitySourceCandidates {
        let battlefield = self.objects_in(self.location(ZoneKind::Battlefield, None));
        // A face-up scheme or plane states its rules from the command zone
        // (rules 901.7 and 904.8). An emblem has its own readers.
        let face_up = super::triggers::step_sources::face_up_cards(self.rules_query());
        let mut active = Vec::with_capacity(battlefield.len());
        let mut candidates = Vec::new();
        let mut abilities_may_be_granted = false;
        for source in battlefield.iter().copied().chain(face_up) {
            let Some(object) = self.state.objects().get(source) else {
                continue;
            };
            match &object.role {
                ObjectRole::Permanent(permanent) if !permanent.phased_out => {}
                ObjectRole::ZoneCard => {}
                ObjectRole::Permanent(_)
                | ObjectRole::Spell(_)
                | ObjectRole::StackAbility(_)
                | ObjectRole::InherentAbility(_)
                | ObjectRole::Emblem { .. } => continue,
            }
            active.push(source);
            let Ok(abilities) =
                candidate_ability_ids(object, self.pack.catalog(), &self.characteristic_rules)
            else {
                continue;
            };
            let mut matched = false;
            for ability in abilities
                .iter()
                .filter_map(|ability| self.pack.catalog().ability(*ability))
            {
                matched |= matches_ability(ability);
                abilities_may_be_granted |= self.ability_grants_ability(ability);
            }
            if matched {
                candidates.push(source);
            }
        }
        // A resolving effect can give an object an ability too.
        abilities_may_be_granted |= battlefield.first().is_some_and(|first| {
            self.state.objects().get(*first).is_some_and(|object| {
                self.state
                    .characteristic_effects_may_grant_abilities(
                        object.game,
                        &self.characteristic_rules,
                    )
                    .unwrap_or(true)
            })
        });
        if abilities_may_be_granted {
            candidates = active;
        }
        StaticAbilitySourceCandidates {
            sources: candidates,
            #[cfg(any(test, feature = "runtime-profiling"))]
            objects_scanned: battlefield.len(),
            #[cfg(any(test, feature = "runtime-profiling"))]
            grant_fallback: abilities_may_be_granted,
        }
    }

    fn ability_grants_ability(&self, ability: &AbilityDefinition) -> bool {
        ability.static_contributions.iter().any(|contribution| {
            self.pack
                .catalog()
                .static_operations(contribution.program)
                .is_ok_and(|operations| {
                    operations.iter().any(|operation| {
                        matches!(
                            operation,
                            StaticOperation::GrantAbility { .. }
                                | StaticOperation::GrantActivatedAbilitiesFromAllGraveyards
                                | StaticOperation::GrantActivatedAbilitiesFromSet { .. }
                                | StaticOperation::GrantKeywordsFromSet { .. }
                                | StaticOperation::SetCreatureTypesFromSet { .. }
                        )
                    })
                })
        })
    }
}
