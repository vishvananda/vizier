fn hash_phasing_effect(hash: &mut CanonicalHasher, effect: &crate::EffectSpec) -> bool {
    let Some((recipient, return_condition)) = effect.phasing() else {
        return false;
    };
    let recipient = match recipient {
        crate::PhasingSubject::Individual(recipient) => recipient,
        crate::PhasingSubject::ControlledPermanents(player) => {
            hash.bytes(b"phase-out-controlled-permanents-v1");
            special::hash_effect_player(hash, player);
            match return_condition {
                crate::PhasingReturn::NextUntap => hash.bytes(b"next-untap"),
                crate::PhasingReturn::SourceLeaves { phase_in_tapped } => {
                    hash.bytes(b"source-leaves");
                    hash.bool(phase_in_tapped);
                }
            }
            return true;
        }
    };
    match return_condition {
        crate::PhasingReturn::SourceLeaves { phase_in_tapped } => {
            special::hash_source_bound_phasing(hash, recipient, phase_in_tapped);
        }
        crate::PhasingReturn::NextUntap => match recipient {
            crate::EffectRecipient::AttachedObject => {
                hash.bytes(b"phase-out-attached-object-until-next-untap-v1");
            }
            crate::EffectRecipient::Target => {
                hash.bytes(b"phase-out-target-until-next-untap-v1");
            }
            _ => {
                hash.bytes(b"phase-out-until-next-untap-v1");
                hash_effect_recipient(hash, recipient);
            }
        },
    }
    true
}
