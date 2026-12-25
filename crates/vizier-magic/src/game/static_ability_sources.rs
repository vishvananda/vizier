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
        let battlefield = self.objects_in(self.location(ZoneKind::Battlefield, None));
        // A face-up scheme or plane states its rules from the command zone
        // (rules 901.7 and 904.8). An emblem has its own readers.
        let face_up =
            super::triggers::step_sources::command_zone(self.rules_query()).filter(|id| {
                self.state
                    .objects()
                    .get(*id)
                    .is_some_and(|object| matches!(object.role, ObjectRole::ZoneCard))
            });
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
            matches!(
                self.pack.catalog().static_operations(contribution.program),
                Ok([StaticOperation::GrantAbility { .. }
                    | StaticOperation::GrantActivatedAbilitiesFromAllGraveyards
                    | StaticOperation::GrantActivatedAbilitiesFromSet { .. }
                    | StaticOperation::GrantKeywordsFromSet { .. }
                    | StaticOperation::SetCreatureTypesFromSet { .. }])
            )
        })
    }
}
