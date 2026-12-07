use vizier_core::CanonicalHasher;

use super::super::replacement;
use super::super::{
    InFlightAction, InFlightStage, hash_discard_placement_selections, hash_object,
    hash_object_group_selections, hash_optional_mana_kind,
};

pub(super) fn hash_remainder(hash: &mut CanonicalHasher, action: &InFlightAction) {
    hash.value(&action.cast_choices);
    if let Some(face) = action.cast_face {
        hash.tag(1);
        hash.u32(face.index());
    } else {
        hash.tag(0);
    }
    hash.u64(
        action
            .activated_mana_abilities
            .len()
            .try_into()
            .expect("source count"),
    );
    for activation in &action.activated_mana_abilities {
        hash_object(hash, activation.source);
        hash.u32(activation.ability_ordinal);
        hash_optional_mana_kind(hash, activation.mana_kind);
        activation.hash_cost_choices(hash);
    }
    super::hash_special_mana_and_floating(hash, action);
    super::hash_random_discard_witnesses(hash, action);
    hash_object_group_selections(hash, &action.object_group_selections);
    if !action.batch_optional_payment_answers.is_empty() {
        hash.bytes(b"batch-optional-payment-answers-v1");
        hash.u64(action.batch_optional_payment_answers.len() as u64);
        for answer in &action.batch_optional_payment_answers {
            hash.u32(answer.player.0);
            match &answer.election {
                crate::BatchPaymentElection::Decline => hash.tag(0),
                crate::BatchPaymentElection::Damage => hash.tag(1),
                crate::BatchPaymentElection::Sacrifice(objects) => {
                    hash.tag(2);
                    hash.u64(objects.len() as u64);
                    for object in objects {
                        hash_object(hash, *object);
                    }
                }
            }
        }
    }
    hash_discard_placement_selections(hash, &action.discard_placement_selections);
    if !matches!(action.stage, InFlightStage::ReplacementChoice { .. })
        && !action.rule_replacement_selections.is_empty()
    {
        hash.bytes(b"completed-rule-replacements");
        replacement::hash_selections(hash, &action.rule_replacement_selections);
    }
    hash.u64(action.decision.0);
    hash.u64(action.decision_revision.0);
    hash.u64(action.base_event.0);
    hash.u64(action.base_transaction.0);
    hash.hash(action.base_event_chain_hash);
    hash.hash(action.base_state_hash);
    hash.value(&action.rng_checkpoint);
    if let Some(evaluation) = &action.evaluation {
        hash.bytes(b"evaluated-program-continuation-v1");
        hash.value(evaluation);
    }
}
