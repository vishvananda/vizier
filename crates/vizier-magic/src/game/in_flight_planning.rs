//! A narrow private equivalence key for reversible announcement planning.
//! The admitted simulation caller owns the proof that these stages cannot
//! commit effects. This never supplies an observation or a trusted resume fence.
use super::subject_hash::hash_subject;
use super::{
    InFlightAction, InFlightStage, hash_command_origin, hash_object, hash_optional_mana_kind,
    hash_target_groups,
};
use vizier_core::{CanonicalHasher, Hash256};

impl InFlightAction {
    pub(in crate::game) fn reversible_planning_hash(&self) -> Option<Hash256> {
        if self.assist.is_some()
            || self.evaluation.is_some()
            || !self.activated_special_mana.is_empty()
            || !self.object_group_selections.is_empty()
            || !self.discard_placement_selections.is_empty()
            || !self.rule_replacement_selections.is_empty()
            || !matches!(
                self.stage,
                InFlightStage::Targets { .. } | InFlightStage::Payment(_)
            )
        {
            return None;
        }
        let mut hash = CanonicalHasher::new(b"vizier-mtg-reversible-planning-v1");
        hash.u32(self.address.game.index());
        hash.value(&self.address.flow);
        hash.bytes(&self.meta.match_id.0);
        hash.u64(self.meta.actor.0);
        hash.u32(self.meta.player.0);
        hash.u64(self.meta.base_revision.0);
        hash_command_origin(&mut hash, self.meta.origin);
        hash.u32(self.decision_player.0);
        hash_subject(&mut hash, self.subject);
        hash.tag(self.stage.tag());
        match &self.stage {
            InFlightStage::Targets { groups, choices } => {
                hash_target_groups(&mut hash, groups);
                hash.value(choices);
            }
            InFlightStage::Payment(choices) => hash.value(choices),
            _ => return None,
        }
        hash.u64(u64::try_from(self.activated_mana_abilities.len()).ok()?);
        for activation in &self.activated_mana_abilities {
            hash_object(&mut hash, activation.source);
            hash.u32(activation.ability_ordinal);
            hash_optional_mana_kind(&mut hash, activation.mana_kind);
            activation.hash_cost_choices(&mut hash);
        }
        if !self.spent_floating.is_empty() {
            hash.bytes(b"spent-floating");
            hash.u64(u64::try_from(self.spent_floating.len()).ok()?);
            for unit in &self.spent_floating {
                hash.u32(*unit);
            }
        }
        if let Some(mana_ability) = &self.mana_ability {
            super::hash::hash_mana_ability(&mut hash, mana_ability);
        }
        // Retain the complete private rollback base. Only command nonce,
        // decision ID/revision and their derived resume commitment are omitted;
        // none changes execution of a certified reversible prefix.
        hash.u64(self.base_event.0);
        hash.u64(self.base_transaction.0);
        hash.hash(self.base_event_chain_hash);
        hash.hash(self.base_state_hash);
        hash.value(&self.rng_checkpoint);
        Some(hash.finish())
    }
}
