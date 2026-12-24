//! Canonical tags for typed trigger conditions.
use super::{CanonicalHasher, hash_len, hash_mana_cost};
pub(super) fn hash_trigger_condition(
    hash: &mut CanonicalHasher,
    condition: Option<&crate::TriggerConditionDefinition>,
) {
    match condition {
        Some(crate::TriggerConditionDefinition::Program(program)) => {
            hash.bool(true);
            hash.tag(28);
            hash.u32(program.index());
        }
        Some(crate::TriggerConditionDefinition::CastFact(test)) => {
            hash.bool(true);
            hash.tag(26);
            hash.u32(u32::from(test.code()));
        }
        Some(crate::TriggerConditionDefinition::SourceCasualtyVariablePaid) => {
            hash.bool(true);
            hash.tag(24);
        }
        Some(crate::TriggerConditionDefinition::SourceCasualtyPaid(power)) => {
            hash.bool(true);
            hash.tag(17);
            hash.u32(u32::from(*power));
        }
        Some(crate::TriggerConditionDefinition::SourceNotSolved) => {
            hash.bool(true);
            hash.tag(18);
        }
        Some(crate::TriggerConditionDefinition::SourceTributeNotPaid) => {
            hash.bool(true);
            hash.tag(21);
        }
        Some(crate::TriggerConditionDefinition::SourceNotRenowned) => {
            hash.bool(true);
            hash.tag(15);
        }
        Some(crate::TriggerConditionDefinition::SourceHasNoCounter { counter }) => {
            hash.bool(true);
            hash.tag(12);
            hash.tag(counter.tag());
        }
        Some(crate::TriggerConditionDefinition::SoulbondAvailable) => {
            hash.bool(true);
            hash.tag(13);
        }
        Some(crate::TriggerConditionDefinition::NoSpellsCastLastTurn) => {
            hash.bool(true);
            hash.tag(7);
        }
        Some(crate::TriggerConditionDefinition::PlayerCastTwoOrMoreSpellsLastTurn) => {
            hash.bool(true);
            hash.tag(8);
        }
        Some(crate::TriggerConditionDefinition::SourceWasCast) => {
            hash.bool(true);
            hash.tag(9);
        }
        Some(crate::TriggerConditionDefinition::SourceWasWebSlung) => {
            hash.bool(true);
            hash.tag(23);
        }
        Some(crate::TriggerConditionDefinition::SourceWasEvoked) => {
            hash.bool(true);
            hash.tag(6);
        }
        Some(crate::TriggerConditionDefinition::SourceImpending) => {
            hash.bool(true);
            hash.tag(27);
        }
        Some(crate::TriggerConditionDefinition::SourceSpectaclePaid) => {
            hash.bool(true);
            hash.tag(20);
        }
        Some(crate::TriggerConditionDefinition::SourceProwlPaid) => {
            hash.bool(true);
            hash.tag(22);
        }
        Some(crate::TriggerConditionDefinition::SourceGiftPromised) => {
            hash.bool(true);
            hash.tag(10);
        }
        Some(crate::TriggerConditionDefinition::SourceWasBargained) => {
            hash.bool(true);
            hash.tag(11);
        }
        Some(crate::TriggerConditionDefinition::SourceOffspringPaid(cost)) => {
            hash.bool(true);
            hash.tag(14);
            hash_mana_cost(hash, cost);
        }
        Some(crate::TriggerConditionDefinition::SourceChosenXAtLeast { minimum }) => {
            hash.bool(true);
            hash.tag(19);
            hash.u32(*minimum);
        }
        Some(crate::TriggerConditionDefinition::SourceWasKicked) => {
            hash.bool(true);
            hash.tag(4);
        }
        Some(crate::TriggerConditionDefinition::SourceControlledSincePreviousUpkeep) => {
            hash.bool(true);
            hash.tag(5);
        }
        Some(crate::TriggerConditionDefinition::NoPermanents { card_types }) => {
            hash.bool(true);
            hash.tag(1);
            hash_len(hash, card_types.len());
            for card_type in card_types {
                hash.u32(card_type.index());
            }
        }
        Some(crate::TriggerConditionDefinition::AttachedObjectHasKeyword { keyword }) => {
            hash.bool(true);
            hash.tag(2);
            hash.u32(keyword.index());
        }
        Some(crate::TriggerConditionDefinition::AttachedObjectIsTapped) => {
            hash.bool(true);
            hash.tag(25);
        }
        Some(crate::TriggerConditionDefinition::SourceAttackedOrBlockedThisCombat) => {
            hash.bool(true);
            hash.tag(3);
        }
        Some(crate::TriggerConditionDefinition::SourceManaSpentAtLeast { color, minimum }) => {
            hash.bool(true);
            hash.tag(16);
            hash.tag(color.map_or(0, crate::ManaColor::runtime_bit));
            hash.u32(*minimum);
        }
        None => hash.bool(false),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prowl_and_tribute_conditions_keep_distinct_hashes() {
        let hash = |condition| {
            let mut hash = CanonicalHasher::new(b"trigger-condition-tag-regression");
            hash_trigger_condition(&mut hash, Some(&condition));
            hash.finish()
        };
        assert_ne!(
            hash(crate::TriggerConditionDefinition::SourceTributeNotPaid),
            hash(crate::TriggerConditionDefinition::SourceProwlPaid),
        );
        assert_ne!(
            hash(crate::TriggerConditionDefinition::SourceWasWebSlung),
            hash(crate::TriggerConditionDefinition::SourceProwlPaid),
        );
        assert_ne!(
            hash(crate::TriggerConditionDefinition::AttachedObjectIsTapped),
            hash(crate::TriggerConditionDefinition::SourceWasCast),
        );
    }
}
