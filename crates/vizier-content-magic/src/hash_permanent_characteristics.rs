fn hash_permanent_characteristics_target(hash: &mut CanonicalHasher, value: &TargetPredicate) {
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
    hash_len(hash, required_types.len());
    for card_type in required_types {
        hash.u32(card_type.index());
    }
    if !required_supertypes.is_empty() {
        hash.tag(59);
        hash_len(hash, required_supertypes.len());
        for supertype in required_supertypes {
            hash.u32(supertype.index());
        }
    }
    hash_len(hash, required_subtypes.len());
    for subtype in required_subtypes {
        hash.u32(subtype.index());
    }
    hash_len(hash, required_keywords.len());
    for keyword in required_keywords {
        hash.u32(keyword.index());
    }
    if !required_colors.is_empty() || !excluded_keywords.is_empty() {
        hash.tag(42);
        hash_len(hash, required_colors.len());
        for color in required_colors {
            hash_mana_color(hash, *color);
        }
        hash_len(hash, excluded_keywords.len());
        for keyword in excluded_keywords {
            hash.u32(keyword.index());
        }
    }
    hash_len(hash, excluded_types.len());
    for card_type in excluded_types {
        hash.u32(card_type.index());
    }
    hash_len(hash, excluded_colors.len());
    for color in excluded_colors {
        hash_mana_color(hash, *color);
    }
    hash_len(hash, excluded_subtypes.len());
    for subtype in excluded_subtypes {
        hash.u32(subtype.index());
    }
    if !excluded_supertypes.is_empty() {
        hash.tag(43);
        hash_len(hash, excluded_supertypes.len());
        for supertype in excluded_supertypes {
            hash.u32(supertype.index());
        }
    }
    hash.tag(target_controller_relation_tag(*controller));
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
    hash_len(hash, comparisons.len());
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
