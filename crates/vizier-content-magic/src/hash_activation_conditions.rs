use vizier_core::CanonicalHasher;

pub(super) fn hash_activation_conditions(
    hash: &mut CanonicalHasher,
    conditions: &[crate::ActivationCondition],
) {
    for condition in conditions {
        match condition.value {
            crate::ActivationConditionValue::ActivatorGraveyardSubtype(subtype) => {
                hash.tag(12);
                hash.u32(subtype.index());
            }
            crate::ActivationConditionValue::AbilityConditionProgram => hash.tag(25),
            crate::ActivationConditionValue::SourceClassLevel => hash.tag(9),
            crate::ActivationConditionValue::ActivatorHandSize => hash.tag(1),
            crate::ActivationConditionValue::ActivatorControlsCreaturePowerAtLeast(threshold) => {
                hash.tag(11);
                hash.i64(threshold);
            }
            crate::ActivationConditionValue::ActivatorControlsCreatureWithFlying => hash.tag(8),
            crate::ActivationConditionValue::ActivatorCreatureTotalPower => hash.tag(14),
            crate::ActivationConditionValue::ActivatorDistinctCreaturePowerCount => hash.tag(10),
            crate::ActivationConditionValue::CreatureCardsAboveSource => hash.tag(2),
            crate::ActivationConditionValue::SourceIsBlocked => hash.tag(4),
            crate::ActivationConditionValue::SourceAttackedThisTurn => hash.tag(13),
            crate::ActivationConditionValue::SourceCounterCount(counter) => {
                hash.tag(3);
                hash.i64(counter.runtime_tag());
            }
            crate::ActivationConditionValue::ActivatorControlsSnowLand => hash.tag(5),
            crate::ActivationConditionValue::ActivatorControlsSnowMountain => hash.tag(6),
            crate::ActivationConditionValue::DefendingPlayerControlsSnowLand => hash.tag(7),
            crate::ActivationConditionValue::AttachedObjectIsWhite => hash.tag(15),
            crate::ActivationConditionValue::ActivatorObjectCount(count) => {
                hash.tag(16);
                for byte in count.encoding() {
                    hash.tag(byte);
                }
            }
            crate::ActivationConditionValue::ActivatorHasCitysBlessing => hash.tag(17),
            crate::ActivationConditionValue::SourcePower => hash.tag(18),
            crate::ActivationConditionValue::SourceIsAttacking => hash.tag(19),
            crate::ActivationConditionValue::CreaturesDiedThisTurn => hash.tag(20),
            crate::ActivationConditionValue::ActivatorAttackedThisTurn => hash.tag(21),
            crate::ActivationConditionValue::ActivatorGraveyardCardTypes => hash.tag(22),
            crate::ActivationConditionValue::MaximumOpponentPoison => hash.tag(23),
            crate::ActivationConditionValue::ActivatorSpellsCastThisTurn(qualifier) => {
                hash.tag(24);
                hash.tag(qualifier.map_or(0, crate::SpellCastQualifier::tag));
            }
        }
        hash.tag(condition.comparison.tag());
        hash.i64(condition.operand);
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::hash_activation_conditions;
    use vizier_core::CanonicalHasher;

    pub(crate) fn attached_white_activation_condition_has_its_own_hash_encoding() {
        let condition = crate::ActivationCondition {
            value: crate::ActivationConditionValue::AttachedObjectIsWhite,
            comparison: vizier_rules::IntegerComparison::GreaterThanOrEqual,
            operand: 1,
        };
        let mut hash = CanonicalHasher::new(b"activation-condition-test");
        hash_activation_conditions(&mut hash, &[condition]);
        let encoded = hash.finish();

        let other = crate::ActivationCondition {
            value: crate::ActivationConditionValue::DefendingPlayerControlsSnowLand,
            comparison: vizier_rules::IntegerComparison::GreaterThanOrEqual,
            operand: 1,
        };
        let mut other_hash = CanonicalHasher::new(b"activation-condition-test");
        hash_activation_conditions(&mut other_hash, &[other]);
        assert_ne!(encoded, other_hash.finish());
    }
}
