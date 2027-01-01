#![forbid(clippy::wildcard_enum_match_arm)]
use crate::{DamageWatch, TriggerSubject};

pub(super) const fn tag(subject: TriggerSubject) -> u8 {
    subject.runtime_tag()
}

pub(super) const fn from_tag(tag: u8) -> Option<TriggerSubject> {
    Some(match tag {
        1 => TriggerSubject::Any,
        2 => TriggerSubject::Source,
        3 => TriggerSubject::AttachedObject,
        4 => TriggerSubject::DamagedBySourceThisTurn,
        5 => TriggerSubject::DamageRecipientSource,
        6 => TriggerSubject::DamageRecipientController,
        7 => TriggerSubject::CombatAttacker,
        8 => TriggerSubject::CombatBlocker,
        9 => TriggerSubject::TokenCreatedBySource,
        10 => TriggerSubject::SourceCombatDamage,
        11 => TriggerSubject::EnteredTappedPermanent,
        12 => TriggerSubject::SourceOrMatching,
        13 => TriggerSubject::LoneAttacker,
        14 => TriggerSubject::SourceWithTwoOtherAttackers,
        15 => TriggerSubject::ControlledCreatureTokensCombatDamage,
        16 => TriggerSubject::AttackerAgainstController,
        17 => TriggerSubject::SourceWithGreaterPowerAttacker,
        18 => TriggerSubject::SourceAttackingMostLifePlayer,
        19 => TriggerSubject::ControlledEnchantedCreatureCombatDamage,
        20 => TriggerSubject::AttacksAttachedPlayer,
        21 => TriggerSubject::AttacksAttachedOrSourcePlayer,
        22 => TriggerSubject::PlayerAttacksSourceController,
        23 => TriggerSubject::DamageRecipientAttachedObject,
        24 => TriggerSubject::AttachedObjectCombatDamage,
        25 => TriggerSubject::AttachedObjectMatching,
        26 => TriggerSubject::AttachedCreatureCombatDamage,
        27 => TriggerSubject::AttachedCreatureDamage,
        28 => TriggerSubject::AttachedCombatDamageRecipient,
        29 => TriggerSubject::DamagedAttachedObject,
        30 => TriggerSubject::AttachedDamageRecipientObject,
        31 => TriggerSubject::DamagedByAttachedSourceThisTurn,
        32 => TriggerSubject::EnchantedCreatureCombatDamage,
        34 => TriggerSubject::SourceAttackingAlone,
        35 => TriggerSubject::ControlledCreatureCombatDamage,
        36..=39 => match DamageWatch::from_fixed_tag(tag) {
            Some(watch) => TriggerSubject::MatchingDamage(watch),
            None => return None,
        },
        40 => TriggerSubject::SimultaneousMatching,
        42 => TriggerSubject::TargetedPlayer,
        62 => TriggerSubject::AttachedAttacker,
        63 => TriggerSubject::EachBlockedAttacker {
            lesser_power_only: false,
        },
        64 => TriggerSubject::EachBlockingCreature {
            lesser_power_only: false,
        },
        65 => TriggerSubject::EachBlockedAttacker {
            lesser_power_only: true,
        },
        66 => TriggerSubject::EachBlockingCreature {
            lesser_power_only: true,
        },
        67 => TriggerSubject::OtherPlayerStep,
        _ => return None,
    })
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    #[test]
    fn other_player_step_keeps_a_distinct_fixed_tag() {
        assert_eq!(tag(TriggerSubject::OtherPlayerStep), 67);
        assert_eq!(from_tag(67), Some(TriggerSubject::OtherPlayerStep));
        assert_ne!(
            tag(TriggerSubject::OtherPlayerStep),
            tag(TriggerSubject::Any)
        );
        assert_eq!(from_tag(255), None);
    }

    fn fixed(tag: u8) -> TriggerSubject {
        TriggerSubject::MatchingDamage(DamageWatch::from_fixed_tag(tag).expect("fixed damage tag"))
    }

    #[test]
    fn pair_directions_and_comparisons_are_distinct_catalog_subjects() {
        for lesser_power_only in [false, true] {
            for subject in [
                TriggerSubject::EachBlockedAttacker { lesser_power_only },
                TriggerSubject::EachBlockingCreature { lesser_power_only },
            ] {
                assert_eq!(from_tag(tag(subject)), Some(subject));
            }
        }
        assert_eq!(from_tag(255), None);
    }

    pub(crate) fn source_union_tag_round_trips_and_preserves_previous_tags() {
        // Payload-bearing subject tags must not be accepted by the tag-only decoder.
        assert_eq!(from_tag(33), None);
        assert_eq!(from_tag(255), None);
        for (subject, expected) in [
            (TriggerSubject::Any, 1),
            (TriggerSubject::AttackerAgainstController, 16),
            (TriggerSubject::Source, 2),
            (TriggerSubject::AttachedObject, 3),
            (TriggerSubject::DamagedBySourceThisTurn, 4),
            (TriggerSubject::DamagedByAttachedSourceThisTurn, 31),
            (TriggerSubject::EnchantedCreatureCombatDamage, 32),
            (TriggerSubject::DamageRecipientSource, 5),
            (TriggerSubject::DamageRecipientController, 6),
            (TriggerSubject::CombatAttacker, 7),
            (TriggerSubject::CombatBlocker, 8),
            (TriggerSubject::TokenCreatedBySource, 9),
            (TriggerSubject::SourceCombatDamage, 10),
            (TriggerSubject::EnteredTappedPermanent, 11),
            (TriggerSubject::SourceOrMatching, 12),
            (TriggerSubject::LoneAttacker, 13),
            (TriggerSubject::SourceWithTwoOtherAttackers, 14),
            (TriggerSubject::SourceWithGreaterPowerAttacker, 17),
            (TriggerSubject::SourceAttackingMostLifePlayer, 18),
            (TriggerSubject::SourceAttackingAlone, 34),
            (TriggerSubject::ControlledCreatureCombatDamage, 35),
            (TriggerSubject::ControlledCreatureTokensCombatDamage, 15),
            (TriggerSubject::ControlledEnchantedCreatureCombatDamage, 19),
            (TriggerSubject::AttacksAttachedPlayer, 20),
            (TriggerSubject::AttacksAttachedOrSourcePlayer, 21),
            (TriggerSubject::PlayerAttacksSourceController, 22),
            (TriggerSubject::DamageRecipientAttachedObject, 23),
            (TriggerSubject::AttachedObjectCombatDamage, 24),
            (TriggerSubject::AttachedObjectMatching, 25),
            (TriggerSubject::AttachedCreatureCombatDamage, 26),
            (TriggerSubject::AttachedCreatureDamage, 27),
            (TriggerSubject::AttachedCombatDamageRecipient, 28),
            (TriggerSubject::DamagedAttachedObject, 29),
            (TriggerSubject::AttachedDamageRecipientObject, 30),
            (fixed(36), 36),
            (fixed(37), 37),
            (fixed(38), 38),
            (fixed(39), 39),
            (TriggerSubject::SimultaneousMatching, 40),
            (TriggerSubject::TargetedPlayer, 42),
            (TriggerSubject::AttachedAttacker, 62),
            (
                TriggerSubject::EachBlockedAttacker {
                    lesser_power_only: false,
                },
                63,
            ),
            (
                TriggerSubject::EachBlockingCreature {
                    lesser_power_only: false,
                },
                64,
            ),
            (
                TriggerSubject::EachBlockedAttacker {
                    lesser_power_only: true,
                },
                65,
            ),
            (
                TriggerSubject::EachBlockingCreature {
                    lesser_power_only: true,
                },
                66,
            ),
        ] {
            assert_eq!(tag(subject), expected);
            assert_eq!(from_tag(expected), Some(subject));
        }
        assert_eq!(from_tag(0), None);
        assert_eq!(from_tag(33), None);
        // The coded tag carries a payload, so the tag alone is refused.
        assert_eq!(from_tag(41), None);
        for code in 0..1536 {
            if let Some(watch) = DamageWatch::from_code(code) {
                assert_eq!(watch.code(), code);
                assert!(watch.has_recipient());
                assert_eq!(tag(TriggerSubject::MatchingDamage(watch)), 41);
            }
        }
        for tag in 36..=39 {
            let watch = DamageWatch::from_fixed_tag(tag).unwrap();
            assert_eq!(DamageWatch::from_code(watch.code()), None);
        }
    }
}
