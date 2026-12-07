use crate::ResolutionSacrificeDefinition;
use vizier_core::CanonicalHasher;

/// Preserve existing sacrifice hashes and commit the optional opponent guard.
pub(super) fn hash(hash: &mut CanonicalHasher, sacrifice: Option<&ResolutionSacrificeDefinition>) {
    match sacrifice {
        Some(sacrifice) => {
            hash.bool(true);
            super::hash_target_predicate(hash, &sacrifice.predicate);
            super::hash_trigger_player(hash, sacrifice.controller);
            hash.tag(match sacrifice.chooser {
                crate::ResolutionSacrificeChooser::Controller => 1,
                crate::ResolutionSacrificeChooser::OpponentChosenByAbilityController => 2,
            });
            if let Some(condition) = sacrifice.unless_opponent_counters {
                hash.tag(64);
                hash.i64(condition.counter.runtime_tag());
                hash.u32(condition.count);
            }
            hash.bool(sacrifice.exclude_source);
            if sacrifice.source_only {
                hash.tag(3);
            }
            hash.u32(u32::from(sacrifice.minimum));
            hash.tag(match sacrifice.effect_on {
                crate::ResolutionSacrificeOutcome::Sacrificed => 1,
                crate::ResolutionSacrificeOutcome::Unavailable => 2,
                crate::ResolutionSacrificeOutcome::Always => 3,
                crate::ResolutionSacrificeOutcome::Declined => 4,
                crate::ResolutionSacrificeOutcome::DeclinedOrUnavailable => 5,
            });
        }
        None => hash.bool(false),
    }
}
