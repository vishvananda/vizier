use super::{
    CanonicalHasher, EffectSpec, hash_effect_recipient, hash_keyword, hash_mana_color, hash_number,
    special,
};
use crate::{CombatCountSpec, CombatParticipationRole, NumberExpr};

pub(super) fn hash_pump_object_set(hash: &mut CanonicalHasher, effect: &crate::EffectSpec) {
    let EffectSpec::Primitive(crate::EffectPrimitive::ModifyCharacteristicsOfSet {
        changes:
            crate::CharacteristicValues {
                values: [power, toughness],
                keys: std::marker::PhantomData,
            },
        selection:
            crate::MagicCharacteristicSetSelection {
                color,
                attacking,
                blocking,
                exclude_source,
                selector,

                relation,
            },
        scale_by_count,
        rider: keyword,
    }) = effect
    else {
        unreachable!("object-set pump effect")
    };
    hash.tag(crate::semantic_tag::continuous::EFFECT_PUMP_OBJECT_SET);
    if *relation == crate::MagicCharacteristicSetRelation::AttachedCreatureAndSharedTypes {
        hash.tag(2);
    }
    hash_number(hash, Some(power));
    hash_number(hash, Some(toughness));
    if let Some(color) = color {
        hash.bool(true);
        hash_mana_color(hash, *color);
    }
    hash.bool(*attacking);
    hash.bool(*blocking);
    if *exclude_source || *scale_by_count {
        hash.bool(*exclude_source);
        hash.bool(*scale_by_count);
    }
    if selector.is_some() || keyword.is_some() {
        hash.tag(1);
        match selector {
            Some(selector) => {
                hash.tag(1);
                special::hash_object_set_selector(hash, selector);
            }
            None => hash.tag(0),
        }
        match keyword {
            Some(keyword) => hash_keyword(hash, 2, *keyword, None),
            None => hash.tag(0),
        }
    }
}

pub(super) fn hash_combat_count_power_toughness(hash: &mut CanonicalHasher, effect: &EffectSpec) {
    let EffectSpec::CombatCountPowerToughness {
        power,
        toughness,
        count,
        recipient,
    } = effect
    else {
        unreachable!("combat-count power/toughness effect")
    };
    match count {
        CombatCountSpec::BlockersBeyondFirst => {
            let (NumberExpr::Constant(power), NumberExpr::Constant(toughness)) = (power, toughness)
            else {
                unreachable!("blocked-count pump uses constant modifiers")
            };
            if power == toughness {
                hash.tag(crate::semantic_tag::continuous::EFFECT_RAMPAGE_PUMP);
                hash.i64(*power);
            } else {
                hash.tag(crate::semantic_tag::continuous::EFFECT_BLOCKED_COUNT_PUMP);
                hash.i64(*power);
                hash.i64(*toughness);
            }
            hash_effect_recipient(hash, *recipient);
        }
        CombatCountSpec::OtherParticipantsWithSubtype { role, subtype } => {
            hash.tag(crate::semantic_tag::continuous::EFFECT_PUMP_SOURCE_BY_COMBAT_ROLE_COUNT);
            hash_number(hash, Some(power));
            hash_number(hash, Some(toughness));
            hash.bool(*role == CombatParticipationRole::Attacker);
            hash.bool(*role == CombatParticipationRole::Blocker);
            hash.bytes(subtype.as_bytes());
        }
    }
}
