//! Canonical hash of an activated ability's cost, timing and conditions.
use vizier_core::CanonicalHasher;

pub(in super::super) fn hash_activation_spec(
    hash: &mut CanonicalHasher,
    activation: Option<&crate::ActivationSpec>,
) {
    match activation {
        Some(activation) => {
            hash.bool(true);
            hash.bool(activation.mana_cost.is_some());
            if let Some(cost) = &activation.mana_cost {
                super::super::types::hash_mana_cost(hash, cost);
            }
            if let Some(cost) = activation.dynamic_mana_cost {
                hash.tag(1);
                hash.tag(match cost {
                    crate::ActivationManaCost::AttachedObjectManaCost => 1,
                    crate::ActivationManaCost::Waterbend => 2,
                    crate::ActivationManaCost::SourceObjectManaCost => 3,
                    crate::ActivationManaCost::SourceObjectManaValue => 4,
                });
            }
            hash.tag(if activation.untaps_source {
                2
            } else {
                u8::from(activation.taps_source)
            });
            hash.bool(activation.source_disposition.is_sacrifice());
            if activation.source_disposition == crate::ActivationSourceDisposition::Exile {
                hash.tag(crate::semantic_tag::procedures::ACTIVATION_SOURCE_EXILE_COST);
            }
            if activation.source_disposition == crate::ActivationSourceDisposition::Discard {
                hash.tag(29);
            }
            if activation.source_disposition == crate::ActivationSourceDisposition::Cycle {
                hash.tag(30);
            }
            hash.tag(
                u8::from(activation.mana_ability)
                    | (u8::from(activation.notes_mana_kind_slot.is_some()) << 1),
            );
            if let Some(slot) = activation.notes_mana_kind_slot {
                hash.u32(u32::from(slot));
            }
            super::super::hash_len(hash, activation.mana_kind_choices.len());
            for color in &activation.mana_kind_choices {
                super::super::hash_mana_color(hash, *color);
            }
            super::super::hash_len(hash, activation.mana_spend_restrictions.len());
            super::super::dynamic_mana_restrictions::hash(
                hash,
                &activation.mana_spend_restrictions,
            );
            activation.timing.hash_into(hash);
            if let Some(subtype) = &activation.graveyard_subtype {
                hash.tag(12);
                hash.bytes(subtype.as_bytes());
            }
            super::super::hash_len(hash, activation.conditions.len());
            for condition in &activation.conditions {
                match condition.value {
                    crate::ActivationConditionValue::ActivatorGraveyardSubtype(subtype) => {
                        hash.tag(12);
                        hash.u32(subtype.index());
                    }
                    crate::ActivationConditionValue::AbilityConditionProgram => hash.tag(25),
                    crate::ActivationConditionValue::SourceClassLevel => hash.tag(9),
                    crate::ActivationConditionValue::ActivatorHandSize => hash.tag(1),
                    crate::ActivationConditionValue::ActivatorControlsCreaturePowerAtLeast(
                        threshold,
                    ) => {
                        hash.tag(11);
                        hash.i64(threshold);
                    }
                    crate::ActivationConditionValue::ActivatorControlsCreatureWithFlying => {
                        hash.tag(8);
                    }
                    crate::ActivationConditionValue::ActivatorCreatureTotalPower => hash.tag(14),
                    crate::ActivationConditionValue::ActivatorDistinctCreaturePowerCount => {
                        hash.tag(10);
                    }
                    crate::ActivationConditionValue::CreatureCardsAboveSource => hash.tag(2),
                    crate::ActivationConditionValue::SourceIsBlocked => hash.tag(4),
                    crate::ActivationConditionValue::SourceAttackedThisTurn => hash.tag(13),
                    crate::ActivationConditionValue::SourceCounterCount(counter) => {
                        hash.tag(3);
                        hash.i64(counter.runtime_tag());
                    }
                    crate::ActivationConditionValue::ActivatorControlsSnowLand => hash.tag(5),
                    crate::ActivationConditionValue::ActivatorControlsSnowMountain => hash.tag(6),
                    crate::ActivationConditionValue::DefendingPlayerControlsSnowLand => {
                        hash.tag(7);
                    }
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
                        hash.tag(
                            qualifier.map_or(0, vizier_content_magic::SpellCastQualifier::tag),
                        );
                    }
                }
                hash.tag(condition.comparison.tag());
                hash.i64(condition.operand);
            }
            match activation.tracking {
                crate::ActivationTracking::None => hash.tag(1),
                crate::ActivationTracking::Exhaust => hash.tag(7),
                crate::ActivationTracking::ThisAbilityThisTurn => hash.tag(2),
                crate::ActivationTracking::OnceEachTurn => hash.tag(3),
                crate::ActivationTracking::OncePerObject => hash.tag(8),
                crate::ActivationTracking::PowerUp => hash.tag(6),
                crate::ActivationTracking::AtMostEachTurn(count) => {
                    hash.tag(4);
                    hash.u32(count);
                }
                crate::ActivationTracking::AtMostEachTurnByControlledSnowBasicLand(land_type) => {
                    hash.tag(5);
                    hash.tag(land_type.runtime_bit());
                }
            }
            hash.tag(activation.authority.tag());
            // The equip mark is absent from other abilities, whose recorded
            // hashes do not change.
            if activation.equip {
                hash.tag(9);
            }
        }
        None => hash.bool(false),
    }
}
