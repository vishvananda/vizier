use super::{CanonicalHasher, hash_len, special};

pub(super) fn hash(hash: &mut CanonicalHasher, condition: Option<&crate::TriggerConditionSpec>) {
    match condition {
        Some(crate::TriggerConditionSpec::Program(program)) => {
            hash.bool(true);
            hash.tag(36);
            super::hash_programs(hash, std::slice::from_ref(&**program));
        }
        Some(crate::TriggerConditionSpec::CastFact(test)) => {
            hash.bool(true);
            hash.tag(34);
            hash.u32(u32::from(test.code()));
        }
        Some(crate::TriggerConditionSpec::SourceCasualtyVariablePaid) => {
            hash.bool(true);
            hash.tag(30);
        }
        Some(crate::TriggerConditionSpec::SourceCasualtyPaid(power)) => {
            hash.bool(true);
            hash.tag(20);
            hash.u32(u32::from(*power));
        }
        Some(crate::TriggerConditionSpec::CaseUnsolved(condition)) => {
            hash.bool(true);
            hash.tag(22);
            special::hash_effect_condition(hash, condition);
        }
        Some(crate::TriggerConditionSpec::SourceHasNoCounter { counter }) => {
            hash.bool(true);
            hash.tag(16);
            hash.tag(counter.tag());
        }
        Some(crate::TriggerConditionSpec::SoulbondAvailable) => {
            hash.bool(true);
            hash.tag(18);
        }
        Some(crate::TriggerConditionSpec::NoSpellsCastLastTurn) => {
            hash.bool(true);
            hash.tag(12);
        }
        Some(crate::TriggerConditionSpec::PlayerCastTwoOrMoreSpellsLastTurn) => {
            hash.bool(true);
            hash.tag(13);
        }
        Some(crate::TriggerConditionSpec::SourceTributeNotPaid) => {
            hash.bool(true);
            hash.tag(26);
        }
        Some(crate::TriggerConditionSpec::SourceNotRenowned) => {
            hash.bool(true);
            hash.tag(19);
        }
        Some(crate::TriggerConditionSpec::SourceWasCast) => {
            hash.bool(true);
            hash.tag(14);
        }
        Some(crate::TriggerConditionSpec::SourceWasWebSlung) => {
            hash.bool(true);
            hash.tag(28);
        }
        Some(crate::TriggerConditionSpec::SourceWasEvoked) => {
            hash.bool(true);
            hash.tag(11);
        }
        Some(crate::TriggerConditionSpec::SourceImpending) => {
            hash.bool(true);
            hash.tag(35);
        }
        Some(crate::TriggerConditionSpec::SourceSpectaclePaid) => {
            hash.bool(true);
            hash.tag(25);
        }
        Some(crate::TriggerConditionSpec::SourceProwlPaid) => {
            hash.bool(true);
            hash.tag(27);
        }
        Some(crate::TriggerConditionSpec::SourceGiftPromised) => {
            hash.bool(true);
            hash.tag(255);
            hash.u32(0x6749);
        }
        Some(crate::TriggerConditionSpec::SourceWasBargained) => {
            hash.bool(true);
            hash.tag(15);
        }
        Some(crate::TriggerConditionSpec::SourceOffspringPaid(cost)) => {
            hash.bool(true);
            hash.tag(255);
            hash.bytes(b"offspring-cost-v1");
            super::hash_mana_cost(hash, cost);
        }
        Some(crate::TriggerConditionSpec::SourceManaSpentAtLeast { color, minimum }) => {
            hash.bool(true);
            hash.tag(255);
            hash.u32(0xad01);
            hash.tag(color.map_or(0, crate::ManaColor::runtime_bit));
            hash.u32(*minimum);
        }
        Some(crate::TriggerConditionSpec::SourceChosenXAtLeast { minimum }) => {
            hash.bool(true);
            hash.tag(23);
            hash.u32(*minimum);
        }
        Some(crate::TriggerConditionSpec::SourceWasKicked) => {
            hash.bool(true);
            hash.tag(4);
        }
        Some(crate::TriggerConditionSpec::SourceControlledSincePreviousUpkeep) => {
            hash.bool(true);
            hash.tag(9);
        }
        Some(crate::TriggerConditionSpec::NoPermanents { permanent_types }) => {
            hash.bool(true);
            hash.tag(1);
            hash_len(hash, permanent_types.len());
            for permanent_type in permanent_types {
                hash.tag(permanent_type.runtime_bit());
            }
        }
        Some(crate::TriggerConditionSpec::AttachedObjectHasKeyword { keyword }) => {
            hash.bool(true);
            hash.tag(2);
            hash.i64(keyword.runtime_tag());
        }
        Some(crate::TriggerConditionSpec::AttachedObjectIsTapped) => {
            hash.bool(true);
            hash.tag(31);
        }
        Some(crate::TriggerConditionSpec::SourceAttackedOrBlockedThisCombat) => {
            hash.bool(true);
            hash.tag(3);
        }
        Some(crate::TriggerConditionSpec::UniqueGreatestLifePlayerExists) => {
            hash.bool(true);
            hash.tag(5);
        }
        Some(crate::TriggerConditionSpec::PermanentCountParity { even }) => {
            hash.bool(true);
            hash.tag(7);
            hash.bool(*even);
        }
        Some(crate::TriggerConditionSpec::SourceControllerPermanentLeftBattlefieldThisTurn) => {
            hash.bool(true);
            hash.tag(20);
        }
        Some(crate::TriggerConditionSpec::SourceControllerCelebration) => {
            hash.bool(true);
            hash.tag(24);
        }
        Some(crate::TriggerConditionSpec::SourceControllerAttackedThisTurn) => {
            hash.bool(true);
            hash.tag(10);
        }
        Some(crate::TriggerConditionSpec::SourceControllerDidNotAttackThisTurn) => {
            hash.bool(true);
            hash.tag(32);
        }
        Some(crate::TriggerConditionSpec::OpponentControlsMoreLands) => {
            hash.bool(true);
            hash.tag(8);
        }
        Some(crate::TriggerConditionSpec::All(conditions)) => {
            hash.bool(true);
            hash.tag(4);
            hash_len(hash, conditions.len());
            for condition in conditions {
                special::hash_effect_condition(hash, condition);
            }
        }
        Some(crate::TriggerConditionSpec::MatchingPermanentsExist { selector }) => {
            hash.bool(true);
            hash.tag(6);
            special::hash_object_set_selector(hash, selector);
        }
        Some(crate::TriggerConditionSpec::AttachedObjectHasRelatedPermanent {
            relation,
            permanent_type,
        }) => {
            hash.bool(true);
            hash.tag(255);
            hash.bytes(b"attached-related-permanent-v1");
            hash.i64(relation.runtime_tag());
            hash.tag(permanent_type.runtime_bit());
        }
        Some(crate::TriggerConditionSpec::EnteringCreatureGreaterPowerOrToughness) => {
            hash.bool(true);
            hash.tag(17);
        }
        Some(crate::TriggerConditionSpec::MeldPartners) => {
            hash.bool(true);
            hash.tag(21);
        }
        Some(crate::TriggerConditionSpec::SpellManaSpentGreaterThanSourcePowerOrToughness) => {
            hash.bool(true);
            hash.tag(29);
        }
        Some(crate::TriggerConditionSpec::SourceToughnessAtMost(maximum)) => {
            hash.bool(true);
            hash.tag(30);
            hash.i64(*maximum);
        }
        Some(crate::TriggerConditionSpec::DepartedObjectHadCounters) => {
            hash.bool(true);
            hash.tag(33);
        }
        None => hash.bool(false),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn increment_and_web_slinging_conditions_have_distinct_hashes() {
        let encoded = |condition| {
            let mut hasher = CanonicalHasher::new(b"trigger-condition-tag-regression");
            hash(&mut hasher, Some(&condition));
            hasher.finish()
        };
        assert_ne!(
            encoded(crate::TriggerConditionSpec::SourceControllerDidNotAttackThisTurn),
            encoded(crate::TriggerConditionSpec::AttachedObjectIsTapped),
        );
        let recipient_hash = |recipient| {
            let mut hasher = CanonicalHasher::new(b"effect-recipient-tag-regression");
            super::super::hash_effect_recipient(&mut hasher, recipient);
            hasher.finish()
        };
        assert_ne!(
            recipient_hash(crate::EffectRecipient::GrantingSourceController),
            recipient_hash(crate::EffectRecipient::TriggerEventObject),
        );
        assert_ne!(
            encoded(crate::TriggerConditionSpec::SpellManaSpentGreaterThanSourcePowerOrToughness),
            encoded(crate::TriggerConditionSpec::SourceWasWebSlung),
        );
    }
}
