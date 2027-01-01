use super::{CanonicalHasher, hash_permanent_type};
use crate::{
    StaticDamageCardType, StaticDamageCondition, StaticDamageOutcome, StaticDamageRecipient,
    StaticDamageSource,
};

pub(super) fn hash_interception(
    hash: &mut CanonicalHasher,
    source: &StaticDamageSource,
    recipient: StaticDamageRecipient,
    condition: StaticDamageCondition,
    outcome: StaticDamageOutcome,
) {
    hash.tag(98);
    match source {
        StaticDamageSource::Any => hash.tag(1),
        StaticDamageSource::ChosenColor => hash.tag(4),
        StaticDamageSource::LastChosenColor => hash.tag(5),
        StaticDamageSource::AttachedObject => hash.tag(6),
        StaticDamageSource::PermanentTypes(permanent_types)
        | StaticDamageSource::BattlefieldTypes(permanent_types) => {
            hash.tag(
                if matches!(source, StaticDamageSource::BattlefieldTypes(_)) {
                    7
                } else {
                    2
                },
            );
            hash.u32(u32::try_from(permanent_types.len()).expect("bounded type count"));
            for permanent_type in permanent_types {
                hash_permanent_type(hash, *permanent_type);
            }
        }
        StaticDamageSource::CardTypes(card_types)
        | StaticDamageSource::ChosenColorSpells(card_types) => {
            hash.tag(if matches!(source, StaticDamageSource::CardTypes(_)) {
                5
            } else {
                8
            });
            hash.u32(u32::try_from(card_types.len()).expect("bounded card type count"));
            for card_type in card_types {
                hash.tag(match card_type {
                    StaticDamageCardType::Instant => 1,
                    StaticDamageCardType::Sorcery => 2,
                });
            }
        }
        StaticDamageSource::Subtype(subtype) | StaticDamageSource::BattlefieldSubtype(subtype) => {
            hash.tag(
                if matches!(source, StaticDamageSource::BattlefieldSubtype(_)) {
                    8
                } else {
                    3
                },
            );
            hash.bytes(subtype.as_bytes());
        }
        StaticDamageSource::UnblockedCreature => hash.tag(9),
    }
    hash.tag(match recipient {
        StaticDamageRecipient::Source => 1,
        StaticDamageRecipient::SourceAndCreaturesBandedWithSource => 2,
        StaticDamageRecipient::Controller => 3,
        StaticDamageRecipient::AttachedObject => 4,
        StaticDamageRecipient::All => 5,
        StaticDamageRecipient::AttachedObjectAndSource => 6,
        StaticDamageRecipient::ControllerCreatures => 7,
        StaticDamageRecipient::ControllerAndOtherPermanents => 8,
    });
    hash.tag(match condition {
        StaticDamageCondition::Always => 1,
        StaticDamageCondition::SourceAttacking => 2,
        StaticDamageCondition::SourceUntapped => 3,
        StaticDamageCondition::CombatOnly => 4,
        StaticDamageCondition::AttachedObjectNotEnchantment => 5,
        StaticDamageCondition::SourceUntappedCombat => 6,
    });
    match outcome {
        StaticDamageOutcome::Prevent => hash.tag(1),
        StaticDamageOutcome::AsInfect => hash.tag(8),
        StaticDamageOutcome::RedirectToSource => hash.tag(2),
        StaticDamageOutcome::RedirectToAttachedObject => hash.tag(5),
        StaticDamageOutcome::RedirectToAttachedObjectController => hash.tag(6),
        StaticDamageOutcome::RedirectToSourceController => hash.tag(7),
        StaticDamageOutcome::ControllerLifeFloor { minimum } => {
            hash.tag(3);
            hash.i64(minimum);
        }
        StaticDamageOutcome::ColorlessSourceForColors { mask } => {
            hash.tag(4);
            hash.u64(u64::from(mask));
        }
    }
}
