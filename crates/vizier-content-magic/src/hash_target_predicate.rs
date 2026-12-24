use vizier_core::CanonicalHasher;

use crate::TargetPredicate;

pub(super) fn hash_additional(hash: &mut CanonicalHasher, value: &TargetPredicate) -> bool {
    match value {
        TargetPredicate::SpellCharacteristics {
            required_types,
            controller,
            excluding_abilities_from_other_sources,
        } => {
            let name = excluding_abilities_from_other_sources.and_then(|source| source.name);
            hash.tag(if name.is_some() { 90 } else { 30 });
            super::hash_dense_ids(hash, required_types);
            hash.tag(super::target_controller_relation_tag(*controller));
            if name.is_none() {
                hash.bool(excluding_abilities_from_other_sources.is_some());
            }
            if let Some(source) = excluding_abilities_from_other_sources {
                hash.u32(source.card_type.index());
            }
            if let Some(name) = name {
                hash.u32(name.index());
            }
            true
        }

        TargetPredicate::CapturedDamageRecipientCreature => {
            hash.tag(86);
            true
        }
        TargetPredicate::SourceControllerZoneCards { .. }
        | TargetPredicate::SourceControllerZoneCardsWithColors { .. }
        | TargetPredicate::ZoneCards { .. }
        | TargetPredicate::TargetPlayerZoneCards { .. }
        | TargetPredicate::SourceControllerZoneCreatureCardsWithAnySubtype { .. }
        | TargetPredicate::SourceControllerZoneCardsWithAnySubtype { .. }
        | TargetPredicate::SourceControllerZoneCardsWithTypesAndManaValue { .. }
        | TargetPredicate::SourceControllerZoneCardsWithSubtypesAndManaValue { .. } => {
            super::hash_zone_cards_target(hash, value);
            true
        }

        TargetPredicate::SpellSubtypes(subtypes) => {
            hash.tag(82);
            super::hash_dense_ids(hash, subtypes);
            true
        }
        TargetPredicate::FaceDownCreature => {
            hash.tag(83);
            true
        }
        TargetPredicate::NonCommanderCreature => {
            hash.tag(85);
            true
        }
        TargetPredicate::TeamworkConditionalManaValue { types, maximum } => {
            hash.tag(255);
            hash.u32(70194);
            super::hash_dense_ids(hash, types);
            hash.i64(*maximum);
            true
        }

        TargetPredicate::CapturedCombatDamageGraveyardSpell => {
            hash.tag(78);
            true
        }
        TargetPredicate::OpponentPermanentTypes(types) => {
            hash.tag(74);
            super::hash_dense_ids(hash, types);
            true
        }
        TargetPredicate::GiftConditionalSpellTypes(types) => {
            hash.u32(0x6749);
            super::hash_dense_ids(hash, types);
            true
        }
        TargetPredicate::PermanentTypesOrSubtypes {
            card_types,
            subtypes,
        } => {
            hash.tag(68);
            super::hash_dense_ids(hash, card_types);
            super::hash_len(hash, subtypes.len());
            for subtype in subtypes {
                hash.u32(subtype.index());
            }
            true
        }
        TargetPredicate::SpellTargetingSourceControllerPermanent {
            card_types,
            subtypes,
        } => {
            hash.tag(61);
            super::hash_dense_ids(hash, card_types);
            super::hash_dense_ids(hash, subtypes);
            true
        }
        TargetPredicate::PermanentTypesMatchingTarget {
            target_group,
            matching_types,
        } => {
            hash.tag(62);
            hash.u32(u32::from(*target_group));
            super::hash_dense_ids(hash, matching_types);
            true
        }
        TargetPredicate::CreatureWithoutSharedTypesWithTarget { target_group } => {
            hash.tag(69);
            hash.u32(u32::from(*target_group));
            true
        }
        TargetPredicate::PermanentOtherThanTarget { target_group } => {
            hash.tag(91);
            hash.u32(u32::from(*target_group));
            true
        }
        TargetPredicate::PermanentTypesOtherThanTarget {
            target_group,
            card_types,
        } => {
            hash.tag(92);
            hash.u32(u32::from(*target_group));
            super::hash_dense_ids(hash, card_types);
            true
        }
        TargetPredicate::PermanentNotEnchanted => {
            hash.tag(64);
            true
        }
        TargetPredicate::PermanentTypesOtherThanAttachedObject(card_types) => {
            hash.tag(73);
            super::hash_dense_ids(hash, card_types);
            true
        }
        TargetPredicate::Historic => {
            hash.tag(255);
            hash.u32(70195);
            true
        }
        _ => false,
    }
}

pub(super) fn hash_attachment(hash: &mut CanonicalHasher, value: &TargetPredicate) {
    match value {
        TargetPredicate::PermanentAttachedToTypes {
            required_subtypes,
            attached_to_types,
        } => hash_fields(hash, 29, required_subtypes, attached_to_types),
        TargetPredicate::PermanentAttachedToTypesByController {
            required_subtypes,
            attached_to_types,
            controller,
        } => {
            hash_fields(hash, 48, required_subtypes, attached_to_types);
            hash.tag(super::target_controller_relation_tag(*controller));
        }
        _ => unreachable!("called only for attachment target predicates"),
    }
}

pub(super) fn hash_numeric(
    hash: &mut CanonicalHasher,
    comparison: &crate::TargetNumericComparison,
) {
    if comparison.role == crate::TargetObjectRole::Spell
        && comparison.required_types.is_empty()
        && comparison.value == crate::TargetNumericValue::ManaValue
        && comparison.comparison == crate::TargetComparison::Equal
    {
        hash.tag(17);
        super::hash_number(hash, Some(&comparison.operand));
        return;
    }
    hash.tag(28);
    hash.tag(match comparison.role {
        crate::TargetObjectRole::Spell => 1,
        crate::TargetObjectRole::Permanent => 2,
    });
    super::hash_len(hash, comparison.required_types.len());
    for card_type in &comparison.required_types {
        hash.u32(card_type.index());
    }
    match comparison.value {
        crate::TargetNumericValue::ManaValue => hash.tag(1),
        crate::TargetNumericValue::Power => hash.tag(2),
        crate::TargetNumericValue::Toughness => hash.tag(4),
        crate::TargetNumericValue::Counter(kind) => {
            hash.tag(3);
            hash.tag(kind.tag());
        }
    }
    hash.tag(match comparison.comparison {
        crate::TargetComparison::LessThan => 1,
        crate::TargetComparison::LessThanOrEqual => 2,
        crate::TargetComparison::Equal => 3,
        crate::TargetComparison::GreaterThanOrEqual => 4,
    });
    super::hash_number(hash, Some(&comparison.operand));
}

pub(super) fn hash_permanent_characteristics(hash: &mut CanonicalHasher, value: &TargetPredicate) {
    let TargetPredicate::PermanentCharacteristics {
        required_types,
        required_supertypes,
        required_subtypes,
        required_keywords,
        required_colors,
        excluded_types,
        excluded_colors,
        excluded_supertypes,
        excluded_subtypes,
        excluded_keywords,
        controller,
        owner,
        nontoken,
        attacking,
        exclude_source,
        comparisons,
    } = value
    else {
        unreachable!("called only for permanent-characteristics targets");
    };
    hash.tag(16);
    super::hash_len(hash, required_types.len());
    for card_type in required_types {
        hash.u32(card_type.index());
    }
    if !required_supertypes.is_empty() {
        hash.tag(59);
        super::hash_len(hash, required_supertypes.len());
        for supertype in required_supertypes {
            hash.u32(supertype.index());
        }
    }
    super::hash_len(hash, required_subtypes.len());
    for subtype in required_subtypes {
        hash.u32(subtype.index());
    }
    super::hash_len(hash, required_keywords.len());
    for keyword in required_keywords {
        hash.u32(keyword.index());
    }
    if !required_colors.is_empty() || !excluded_keywords.is_empty() {
        hash.tag(42);
        super::hash_len(hash, required_colors.len());
        for color in required_colors {
            super::hash_mana_color(hash, *color);
        }
        super::hash_len(hash, excluded_keywords.len());
        for keyword in excluded_keywords {
            hash.u32(keyword.index());
        }
    }
    super::hash_len(hash, excluded_types.len());
    for card_type in excluded_types {
        hash.u32(card_type.index());
    }
    super::hash_len(hash, excluded_colors.len());
    for color in excluded_colors {
        super::hash_mana_color(hash, *color);
    }
    super::hash_len(hash, excluded_subtypes.len());
    for subtype in excluded_subtypes {
        hash.u32(subtype.index());
    }
    if !excluded_supertypes.is_empty() {
        hash.tag(43);
        super::hash_len(hash, excluded_supertypes.len());
        for supertype in excluded_supertypes {
            hash.u32(supertype.index());
        }
    }
    hash.tag(super::target_controller_relation_tag(*controller));
    hash.tag(match owner {
        crate::TargetOwnerRelation::Any => 1,
        crate::TargetOwnerRelation::SourceController => 2,
        crate::TargetOwnerRelation::OpponentOfSourceController => 3,
    });
    hash.bool(*nontoken);
    hash.bool(attacking.is_some());
    if let Some(attacking) = attacking {
        hash.bool(*attacking);
    }
    hash.bool(*exclude_source);
    super::hash_len(hash, comparisons.len());
    for comparison in comparisons {
        hash.tag(match comparison.target {
            crate::TargetCharacteristic::Power => 1,
            crate::TargetCharacteristic::Toughness => 2,
        });
        hash.tag(match comparison.comparison {
            crate::TargetComparison::LessThan => 1,
            crate::TargetComparison::LessThanOrEqual => 2,
            crate::TargetComparison::Equal => 3,
            crate::TargetComparison::GreaterThanOrEqual => 4,
        });
        hash.tag(match comparison.source {
            crate::TargetCharacteristic::Power => 1,
            crate::TargetCharacteristic::Toughness => 2,
        });
    }
}

pub(super) fn hash_capability_target(hash: &mut CanonicalHasher, value: &TargetPredicate) {
    match value {
        TargetPredicate::SpellCardTypesTargetingSourceControllerPermanent {
            card_types,
            aura_subtype,
        } => {
            hash.tag(66);
            super::hash_dense_ids(hash, card_types);
            hash.bool(aura_subtype.is_some());
            if let Some(aura_subtype) = aura_subtype {
                hash.u32(aura_subtype.index());
            }
        }
        TargetPredicate::CreatureBlockedBySource => hash.tag(40),
        TargetPredicate::CreatureBlockingOrBlockedBySource => hash.tag(67),
        _ => unreachable!("called only for capability target predicates"),
    }
}

fn hash_fields(
    hash: &mut CanonicalHasher,
    tag: u8,
    required_subtypes: &[crate::SubtypeId],
    attached_to_types: &[crate::CardTypeId],
) {
    hash.tag(tag);
    super::hash_len(hash, required_subtypes.len());
    for subtype in required_subtypes {
        hash.u32(subtype.index());
    }
    super::hash_len(hash, attached_to_types.len());
    for card_type in attached_to_types {
        hash.u32(card_type.index());
    }
}
