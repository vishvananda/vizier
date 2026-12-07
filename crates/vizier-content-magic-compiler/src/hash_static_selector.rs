use super::{CanonicalHasher, hash_len, hash_mana_color, hash_permanent_type};

pub(crate) fn hash_static_selector(
    hash: &mut CanonicalHasher,
    selector: &crate::StaticPermanentSelector,
) {
    hash_len(hash, selector.permanent_types.len());
    for permanent_type in &selector.permanent_types {
        hash.tag(match permanent_type {
            crate::PermanentType::Artifact => 1,
            crate::PermanentType::Creature => 2,
            crate::PermanentType::Enchantment => 3,
            crate::PermanentType::Land => 4,
            crate::PermanentType::Planeswalker => 5,
        });
    }
    hash_len(hash, selector.excluded_permanent_types.len());
    for permanent_type in &selector.excluded_permanent_types {
        hash.tag(match permanent_type {
            crate::PermanentType::Artifact => 1,
            crate::PermanentType::Creature => 2,
            crate::PermanentType::Enchantment => 3,
            crate::PermanentType::Land => 4,
            crate::PermanentType::Planeswalker => 5,
        });
    }
    hash_len(hash, selector.subtypes.len());
    for subtype in &selector.subtypes {
        hash.bytes(subtype.as_bytes());
    }
    if let Some(supertype) = selector.supertype {
        hash.tag(201);
        hash.tag(u8::try_from(supertype.runtime_tag()).expect("supertype tag fits in a byte"));
    }
    match selector.color {
        Some(color) => {
            hash.bool(true);
            hash_mana_color(hash, color);
        }
        None => hash.bool(false),
    }
    hash.tag(match selector.controller {
        crate::StaticControllerScope::Any => 1,
        crate::StaticControllerScope::SourceController => 2,
        crate::StaticControllerScope::EnchantedPlayer => 3,
        crate::StaticControllerScope::OpponentOfSourceController => 4,
    });
    match selector.tapped {
        Some(tapped) => {
            hash.bool(true);
            hash.bool(tapped);
        }
        None => hash.bool(false),
    }
    match selector.source_tapped {
        Some(tapped) => {
            hash.bool(true);
            hash.bool(tapped);
        }
        None => hash.bool(false),
    }
    hash.bool(selector.attacking);
    if selector.blocking {
        hash.tag(64);
    }
    if let Some(counter) = selector.with_counter {
        hash.bytes(b"selector-with-counter-v1");
        hash.i64(counter.runtime_tag());
    }
    hash.tag(selector.object_relation.tag());
}

pub(super) fn hash_selected_permanent_effects(
    hash: &mut CanonicalHasher,
    effects: &[crate::StaticPermanentEffect],
) {
    hash_len(hash, effects.len());
    for effect in effects {
        if hash_selected_characteristic(hash, effect) {
            continue;
        }
        match effect {
            crate::StaticPermanentEffect::RequireAttackEachCombatIfAble
            | crate::StaticPermanentEffect::ChangeCardTypes { .. }
            | crate::StaticPermanentEffect::ControlByMonarch
            | crate::StaticPermanentEffect::RestrictAttackOfSourceController
            | crate::StaticPermanentEffect::RemoveAllAbilities
            | crate::StaticPermanentEffect::SetColors(_)
            | crate::StaticPermanentEffect::AddColor(_)
            | crate::StaticPermanentEffect::ProtectionFromMulticolored { .. }
            | crate::StaticPermanentEffect::SetCardName(_)
            | crate::StaticPermanentEffect::GrantActivatedAbilitiesFromLandCardsInGraveyards
            | crate::StaticPermanentEffect::AddSourceChosenColorToAllObjects
            | crate::StaticPermanentEffect::SetSourceChosenColor
            | crate::StaticPermanentEffect::SetBasePowerToughness { .. }
            | crate::StaticPermanentEffect::ModifyPowerToughness { .. }
            | crate::StaticPermanentEffect::ModifyPowerToughnessSnowLands
            | crate::StaticPermanentEffect::GrantKeyword(_)
            | crate::StaticPermanentEffect::GrantSupertype(_)
            | crate::StaticPermanentEffect::RemoveKeyword(_)
            | crate::StaticPermanentEffect::RemoveSupertype(_) => unreachable!("characteristic effects were hashed before restriction dispatch"),
            crate::StaticPermanentEffect::RestrictAuraAttachment {
                source_attachment_exempt,
                preserve_existing,
            } => {
                hash.tag(2);
                hash.bool(*source_attachment_exempt);
                hash.bool(*preserve_existing);
            }
            crate::StaticPermanentEffect::RestrictControllerChangeToOtherPlayers => hash.tag(3),
            crate::StaticPermanentEffect::RestrictBlockersByPermanentTypes(permanent_types) => {
                hash.tag(4);
                hash_len(hash, permanent_types.len());
                for permanent_type in permanent_types {
                    hash_permanent_type(hash, *permanent_type);
                }
            }
            crate::StaticPermanentEffect::RestrictBlockersByPermanentTypesOrColor {
                permanent_types,
                color,
            } => {
                hash.tag(16);
                hash_len(hash, permanent_types.len());
                for permanent_type in permanent_types {
                    hash_permanent_type(hash, *permanent_type);
                }
                hash_mana_color(hash, *color);
            }
            crate::StaticPermanentEffect::RestrictBlockersByColor(color) => {
                hash.tag(8);
                hash_mana_color(hash, *color);
            }
            crate::StaticPermanentEffect::RestrictBlockersByPowerAtLeastIfDefenderControlsSnowLand {
                minimum_power,
            } => {
                hash.tag(17);
                hash.i64(*minimum_power);
            }
            crate::StaticPermanentEffect::RestrictBlockersByPowerAtLeast { minimum_power } => {
                hash.tag(41);
                hash.i64(*minimum_power);
            }
            crate::StaticPermanentEffect::RestrictBlockersUnlessAttackingOwnerOrOwnersPermanent => {
                hash.tag(47);
            }
            crate::StaticPermanentEffect::RestrictTargetingByPermanentTypes {
                origin,
                permanent_types,
            } => {
                hash.tag(5);
                hash.i64(origin.runtime_tag());
                hash_len(hash, permanent_types.len());
                for permanent_type in permanent_types {
                    hash_permanent_type(hash, *permanent_type);
                }
            }
            crate::StaticPermanentEffect::RestrictTargetingByColor { origin, color } => {
                hash.tag(15);
                hash.i64(origin.runtime_tag());
                hash_mana_color(hash, *color);
            }
            crate::StaticPermanentEffect::RestrictAttackUnlessControllerSacrificesLand => {
                hash.tag(7);
            }
            crate::StaticPermanentEffect::RestrictAttackUnlessControllerSacrificesBasicLands {
                count,
                basic_land_type,
            } => {
                hash.tag(15);
                hash.u32(u32::from(*count));
                hash.tag(basic_land_type.runtime_bit());
            }
            crate::StaticPermanentEffect::BlockableOnlyByWalls => hash.tag(8),
            crate::StaticPermanentEffect::CanBlockAnyNumber => hash.tag(29),
            crate::StaticPermanentEffect::RestrictBlockUnlessControllerPays { generic_cost } => {
                hash.tag(41);
                hash.u32(*generic_cost);
            }
            crate::StaticPermanentEffect::RestrictTargetingUnlessAttackedOrBlocked => hash.tag(11),
            crate::StaticPermanentEffect::RestrictAttackUnlessControllerPays { generic_cost } => {
                hash.tag(12);
                hash.u32(*generic_cost);
            }
            crate::StaticPermanentEffect::RestrictAttackersToAlone => hash.tag(9),
            crate::StaticPermanentEffect::CombatParticipationRequirement {
                role,
                minimum_other_creatures,
            } => {
                hash.tag(10);
                hash.i64(match role {
                    crate::CombatParticipationRole::Attacker => 1,
                    crate::CombatParticipationRole::Blocker => 2,
                });
                hash.u32(u32::from(*minimum_other_creatures));
            }
            crate::StaticPermanentEffect::ReplaceLandManaWith(kind) => {
                hash.tag(11);
                hash.i64(match kind {
                    crate::ManaKind::White => 0,
                    crate::ManaKind::Blue => 1,
                    crate::ManaKind::Black => 2,
                    crate::ManaKind::Red => 3,
                    crate::ManaKind::Green => 4,
                    crate::ManaKind::Colorless => 5,
                });
            }
            crate::StaticPermanentEffect::RestrictAttackIfAttackedDuringControllersLastTurn => {
                hash.tag(12);
            }
            crate::StaticPermanentEffect::RestrictControllerSpellCastingByPermanentType(
                permanent_type,
            ) => {
                hash.tag(13);
                hash_permanent_type(hash, *permanent_type);
            }
            crate::StaticPermanentEffect::RestrictAttacking => hash.tag(14),
            crate::StaticPermanentEffect::AssignCombatDamageEqualToToughness => hash.tag(46),
            crate::StaticPermanentEffect::RequireAttackAttachedControllerEachCombatIfAble => {
                hash.tag(48);
            }
            crate::StaticPermanentEffect::RestrictBlocking => hash.tag(38),
            crate::StaticPermanentEffect::RestrictToAtMostOneBlocker => {
                crate::semantic_tag::hash_extended_tag(hash, crate::semantic_tag::continuous::EFFECT_CANT_BE_BLOCKED_BY_MORE_THAN_ONE);
            }
            crate::StaticPermanentEffect::RestrictActivatedAbilities => hash.tag(39),
            crate::StaticPermanentEffect::AllowControllerIgnoreAttachedRestrictions { sacrifice } => {
                hash.tag(40);
                hash.tag(u8::from(*sacrifice));
            }
            crate::StaticPermanentEffect::GrantChosenLandTypeLandwalk => {
                hash.tag(crate::semantic_tag::mana::EFFECT_STATIC_LANDWALK_CHOSEN_BASIC_LAND_TYPE);
            }
            crate::StaticPermanentEffect::GrantChosenSnowLandTypeLandwalk => {
                crate::semantic_tag::hash_extended_tag(
                    hash,
                    crate::semantic_tag::mana::EFFECT_STATIC_LANDWALK_CHOSEN_SNOW_BASIC_LAND_TYPE,
                );
            }
        }
    }
}

fn hash_card_type_change(
    hash: &mut CanonicalHasher,
    card_types: &[crate::PermanentType],
    subtype: Option<&str>,
    type_change: crate::CardTypeChangeMode,
) {
    crate::semantic_tag::hash_extended_tag(
        hash,
        crate::semantic_tag::continuous::EFFECT_STATIC_CHANGE_CARD_TYPES,
    );
    hash_len(hash, card_types.len());
    for card_type in card_types {
        hash_permanent_type(hash, *card_type);
    }
    match subtype {
        Some(value) => {
            hash.tag(1);
            hash.bytes(value.as_bytes());
        }
        None => hash.tag(0),
    }
    hash.i64(type_change.runtime_tag());
}

fn hash_selected_characteristic(
    hash: &mut CanonicalHasher,
    effect: &crate::StaticPermanentEffect,
) -> bool {
    match effect {
        crate::StaticPermanentEffect::RequireAttackEachCombatIfAble => hash.tag(43),
        crate::StaticPermanentEffect::ChangeCardTypes {
            card_types,
            subtype,
            type_change,
        } => {
            hash_card_type_change(hash, card_types, subtype.as_deref(), *type_change);
        }
        crate::StaticPermanentEffect::ControlByMonarch => hash.tag(42),
        crate::StaticPermanentEffect::RestrictAttackOfSourceController => hash.tag(44),
        crate::StaticPermanentEffect::RemoveAllAbilities => {
            crate::semantic_tag::hash_extended_tag(
                hash,
                crate::semantic_tag::continuous::EFFECT_STATIC_REMOVE_ALL_ABILITIES,
            );
        }
        crate::StaticPermanentEffect::SetColors(colors) => {
            hash.tag(18);
            hash_len(hash, colors.len());
            for color in colors {
                hash_mana_color(hash, *color);
            }
        }
        crate::StaticPermanentEffect::AddColor(color) => {
            hash.tag(28);
            hash_mana_color(hash, *color);
        }
        crate::StaticPermanentEffect::ProtectionFromMulticolored {
            source_attachment_exempt,
        } => {
            hash.tag(31);
            hash.bool(*source_attachment_exempt);
        }
        crate::StaticPermanentEffect::SetCardName(name) => {
            hash.tag(30);
            hash.bytes(name.as_bytes());
        }
        crate::StaticPermanentEffect::GrantActivatedAbilitiesFromLandCardsInGraveyards => {
            hash.tag(19);
        }
        crate::StaticPermanentEffect::AddSourceChosenColorToAllObjects => hash.tag(20),
        crate::StaticPermanentEffect::SetSourceChosenColor => hash.tag(45),
        crate::StaticPermanentEffect::SetBasePowerToughness { power, toughness } => {
            hash.tag(27);
            hash.i64(*power);
            hash.i64(*toughness);
        }
        crate::StaticPermanentEffect::ModifyPowerToughness { power, toughness } => {
            hash.tag(8);
            hash.i64(*power);
            hash.i64(*toughness);
        }
        crate::StaticPermanentEffect::ModifyPowerToughnessSnowLands => hash.tag(16),
        crate::StaticPermanentEffect::GrantKeyword(keyword) => {
            hash.tag(1);
            hash.i64(keyword.runtime_tag());
        }
        crate::StaticPermanentEffect::GrantSupertype(supertype) => {
            hash.tag(16);
            hash.i64(supertype.runtime_tag());
        }
        crate::StaticPermanentEffect::RemoveKeyword(keyword) => {
            hash.tag(6);
            hash.i64(keyword.runtime_tag());
        }
        crate::StaticPermanentEffect::RemoveSupertype(supertype) => {
            hash.tag(17);
            hash.i64(supertype.runtime_tag());
        }
        _ => return false,
    }
    true
}
