use vizier_content_magic::{AffinityQuality, decode_affinity};
use vizier_core::{ObjectId, PlayerId};

use super::MagicEngine;
use super::cost_increase::{AppliedCostAdjustment, reduce_generic_cost};
use crate::state::{
    CurrentCharacteristics, GameInt, ManaRequirement, ObjectReference, ObjectRole, RulesSource,
    derive_characteristics_shared,
};

impl MagicEngine {
    pub(super) fn affinity_reductions(
        &self,
        spell: ObjectId,
        caster: PlayerId,
        characteristics: &CurrentCharacteristics,
        requirements: &mut Vec<ManaRequirement>,
    ) -> Option<Vec<AppliedCostAdjustment>> {
        let mut reductions = Vec::new();
        for quality in characteristics
            .abilities
            .iter()
            .filter_map(|ability| self.pack.catalog().ability(*ability))
            .flat_map(|ability| ability.programs.continuous.iter())
            .filter_map(|program| self.pack.catalog().program(*program))
            .filter_map(decode_affinity)
        {
            let count = self.affinity_permanent_count(spell, caster, &quality)?;
            let amount = reduce_generic_cost(requirements, count, 0)?;
            if amount > GameInt::ZERO {
                reductions.push(AppliedCostAdjustment {
                    source: RulesSource::Object(ObjectReference::Live(spell)),
                    amount,
                });
            }
        }
        // A spell with undaunted costs {1} less for each opponent of its
        // caster (rule 702.125a).
        let undaunted = self
            .pack
            .catalog()
            .registries
            .keywords
            .id_for("Undaunted")
            .is_some_and(|keyword| characteristics.keywords.contains(&keyword));
        if undaunted {
            let amount = reduce_generic_cost(requirements, self.opponent_count(caster)?, 0)?;
            if amount > GameInt::ZERO {
                reductions.push(AppliedCostAdjustment {
                    source: RulesSource::Object(ObjectReference::Live(spell)),
                    amount,
                });
            }
        }
        Some(reductions)
    }

    pub(super) fn opponent_count(&self, player: PlayerId) -> Option<u32> {
        let query = self.rules_query();
        let count = query
            .players_in_apnap_order_iter()
            .filter(|other| query.players_are_opponents(player, *other))
            .count();
        u32::try_from(count).ok()
    }

    pub(super) fn affinity_permanent_count(
        &self,
        spell: ObjectId,
        caster: PlayerId,
        quality: &AffinityQuality,
    ) -> Option<u32> {
        let game = self.state.objects().get(spell)?.game;
        let matching = self.state.objects().iter().filter(|(object, value)| {
            if value.game != game
                || !matches!(&value.role, ObjectRole::Permanent(permanent) if !permanent.phased_out)
                || self.controller(*object) != Some(caster)
            {
                return false;
            }
            match quality {
                AffinityQuality::Tokens => value
                    .representation
                    .card_like()
                    .is_some_and(crate::state::CardLikeRepresentation::is_token),
                AffinityQuality::PermanentType(kind) => self
                    .pack
                    .catalog()
                    .registries
                    .card_types
                    .id_for(kind.oracle_name())
                    .is_some_and(|kind| {
                        derive_characteristics_shared(
                            &self.state,
                            self.pack.catalog(),
                            &self.characteristic_rules,
                            *object,
                        )
                        .is_ok_and(|current| current.type_line.card_types.contains(&kind))
                    }),
                AffinityQuality::Subtype(name) => self
                    .pack
                    .catalog()
                    .registries
                    .subtypes
                    .id_for(name)
                    .is_some_and(|subtype| {
                        derive_characteristics_shared(
                            &self.state,
                            self.pack.catalog(),
                            &self.characteristic_rules,
                            *object,
                        )
                        .is_ok_and(|current| current.type_line.subtypes.contains(&subtype))
                    }),
            }
        });
        u32::try_from(matching.count()).ok()
    }
}
