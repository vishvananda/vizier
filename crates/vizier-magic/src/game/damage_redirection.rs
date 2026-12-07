use vizier_content_magic::StaticRestriction;
use vizier_core::{ObjectId, PlayerId};

use super::{EngineFault, MagicEngine};
use crate::state::{
    EffectKind, ObjectReference, ObjectRole, RuleQueryKind, RuleTag, RulesSource, ZoneKind,
    derive_characteristics_shared, duration_active,
};

pub(super) const ACTIVATED_UNBLOCKED_DAMAGE_REDIRECTION: RuleTag = RuleTag(116_004);

impl MagicEngine {
    pub(super) fn unblocked_damage_redirectors(
        &self,
        player: PlayerId,
    ) -> Result<Vec<ObjectId>, EngineFault> {
        let mut redirectors = Vec::new();
        for object in self
            .objects_in(self.location(ZoneKind::Battlefield, None))
            .iter()
            .copied()
        {
            let Some(state) = self.state.objects().get(object) else {
                return Err(EngineFault::Characteristics);
            };
            let ObjectRole::Permanent(permanent) = &state.role else {
                continue;
            };
            if permanent.tapped || permanent.phased_out {
                continue;
            }
            let characteristics = derive_characteristics_shared(
                &self.state,
                self.pack.catalog(),
                &self.characteristic_rules,
                object,
            )
            .map_err(|_| EngineFault::Characteristics)?;
            if characteristics.controller != Some(player) {
                continue;
            }
            let redirects = characteristics
                .abilities
                .iter()
                .filter_map(|ability| self.pack.catalog().ability(*ability))
                .flat_map(|ability| self.pack.ability_static_restrictions(ability))
                .any(|(_, restriction)| {
                    *restriction == StaticRestriction::RedirectUnblockedCombatDamageToSource
                });
            if redirects {
                redirectors.push(object);
            }
        }
        for (_, effect) in self.state.active_effects() {
            if !duration_active(&self.state, &effect.duration) || effect.controller != Some(player)
            {
                continue;
            }
            let EffectKind::Query(query) = &effect.kind else {
                continue;
            };
            if query.kind != RuleQueryKind::Restriction
                || query.query != ACTIVATED_UNBLOCKED_DAMAGE_REDIRECTION
                || !effect.captured.is_empty()
            {
                continue;
            }
            let RulesSource::Object(ObjectReference::Live(object)) = &effect.source else {
                continue;
            };
            if self.state.objects().get(*object).is_some_and(|state| {
                matches!(state.role, ObjectRole::Permanent(ref permanent) if !permanent.phased_out)
            }) {
                redirectors.push(*object);
            }
        }
        redirectors.sort_unstable();
        redirectors.dedup();
        Ok(redirectors)
    }
}
