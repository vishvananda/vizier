#[allow(
    clippy::wildcard_imports,
    reason = "this private hashing shard shares its parent module's entry points"
)]
use super::*;
use crate::activated_ability_cards as ability_cards;

fn hash_trigger_rule(hash: &mut CanonicalHasher, rule: &crate::TriggerRuleSpec) {
    use vizier_content_magic::{TriggerCauseEvent, TriggerRuleEffect};
    let filter = |hash: &mut CanonicalHasher, filter: Option<&crate::TriggerRuleFilterSpec>| {
        hash.bool(filter.is_some());
        let Some(filter) = filter else {
            return;
        };
        vizier_rules::program_hash::hash_predicate(hash, &filter.predicate);
        hash.u32(u32::try_from(filter.inputs.len()).unwrap_or(u32::MAX));
        for input in &filter.inputs {
            match input {
                crate::TargetSpecPredicateInput::Controller => hash.tag(1),
                crate::TargetSpecPredicateInput::Subtype(subtype) => {
                    hash.tag(2);
                    hash.bytes(subtype.as_bytes());
                }
                crate::TargetSpecPredicateInput::Source => hash.tag(3),
                crate::TargetSpecPredicateInput::ChosenX => hash.tag(4),
                crate::TargetSpecPredicateInput::EventPlayer => hash.tag(6),
                crate::TargetSpecPredicateInput::EventAmount => hash.tag(7),
                crate::TargetSpecPredicateInput::SourceTimesKicked => hash.tag(12),
                crate::TargetSpecPredicateInput::ControllerGraveyardSize => hash.tag(15),
                crate::TargetSpecPredicateInput::ScaledX { times, plus } => {
                    hash.tag(14);
                    hash.tag(*times);
                    hash.tag(*plus);
                }
                crate::TargetSpecPredicateInput::SourceSuccessor => hash.tag(8),
                crate::TargetSpecPredicateInput::EventSuccessor => hash.tag(13),
                crate::TargetSpecPredicateInput::DefendingPlayer => hash.tag(9),
                crate::TargetSpecPredicateInput::ActivePlayer => hash.tag(10),
                crate::TargetSpecPredicateInput::EventObject(number) => {
                    hash.tag(11);
                    hash.u32(u32::from(number.tag()));
                }
                crate::TargetSpecPredicateInput::Counted(value) => {
                    crate::hash::target_spec::hash_computed_input(hash, value);
                }
            }
        }
    };
    hash.bytes(b"static-trigger-rule-v1");
    hash.tag(match rule.effect {
        TriggerRuleEffect::AdditionalTime if rule.own_rooms => 3,
        TriggerRuleEffect::AdditionalTime => 1,
        TriggerRuleEffect::DoesNotTrigger => 2,
    });
    filter(hash, rule.abilities.as_ref());
    match &rule.cause {
        Some(cause) => {
            hash.tag(match cause.event {
                TriggerCauseEvent::Enters => 1,
                TriggerCauseEvent::Dies => 2,
                TriggerCauseEvent::LeavesBattlefield => 3,
                TriggerCauseEvent::Attacks => 4,
                TriggerCauseEvent::CastsOrCopies => 5,
                TriggerCauseEvent::TurnsFaceUp => 6,
                TriggerCauseEvent::Draws => 7,
                TriggerCauseEvent::ControllerGainsLife => 8,
            });
            filter(hash, cause.object.as_ref());
        }
        None => hash.tag(0),
    }
}

pub(super) fn hash_static_effect(hash: &mut CanonicalHasher, effect: &crate::EffectSpec) -> bool {
    use crate::EffectSpec;
    if hash_cardpack_static_effect(hash, effect) {
        return true;
    }
    if hash_landwalk_effect(hash, effect) || hash_counter_scaled_characteristics(hash, effect) {
        return true;
    }
    match effect {
        EffectSpec::StaticPowerToughness {
            power,
            toughness,
            selector,
            keyword,
        } => {
            hash.tag(15);
            hash_static_power_toughness(hash, *power, *toughness, selector, *keyword);
        }
        EffectSpec::StaticGrantAbility {
            selector,
            granted_ability_ordinal,
        } => {
            hash.tag(89);
            hash_static_selector(hash, selector);
            hash.u32(*granted_ability_ordinal);
        }
        EffectSpec::StaticBlockPowerRestriction(restriction) => {
            hash_static_block_power_restriction(hash, restriction);
        }
        EffectSpec::AttackIfDefenderControlsUntappedCreaturePowerAtLeast(minimum) => {
            hash.tag(153);
            hash.i64(*minimum);
        }
        EffectSpec::StaticUntapRestriction(subject) => {
            hash_static_untap_restriction(hash, *subject);
        }
        EffectSpec::StaticUntapMaximum {
            permanent_type,
            maximum,
            source_tap_condition,
        } => {
            hash.tag(67);
            hash_permanent_type(hash, *permanent_type);
            hash.u32(u32::from(*maximum));
            special::hash_source_tap_condition(hash, *source_tap_condition);
        }
        EffectSpec::StaticOriginalExpansionActionRestriction { expansion } => {
            hash.tag(
                crate::semantic_tag::objects::EFFECT_STATIC_ORIGINAL_EXPANSION_ACTION_RESTRICTION,
            );
            hash.u64(expansion.raw());
        }
        EffectSpec::StaticOptionalSkipTurnWhileTapped => hash.tag(90),
        EffectSpec::OmitDrawStep { .. } => hash_omit_draw_step(hash, effect),
        EffectSpec::StaticMaximumHandSize { player, maximum } => {
            hash.tag(95);
            hash.i64(player.runtime_tag());
            hash.i64(maximum.runtime_value());
        }
        EffectSpec::StaticEffectDiscardMayTopdeck(rule) => hash_static_rule_effect(hash, rule),
        EffectSpec::RevealedDrawDeniableForLife { life } => {
            hash.tag(
                crate::semantic_tag::continuous::EFFECT_STATIC_REPLACE_DRAW_WITH_REVEAL_DENIABLE_FOR_LIFE,
            );
            hash.i64(*life);
        }
        EffectSpec::StaticDamageInterception {
            source,
            recipient,
            condition,
            outcome,
        } => static_damage::hash_interception(hash, source, *recipient, *condition, *outcome),
        EffectSpec::StaticCantBeBlockedByPermanentTypes { restriction } => match restriction {
            crate::BlockerRestrictionSpec::PermanentTypes(permanent_types) => {
                hash.tag(99);
                hash.u32(u32::try_from(permanent_types.len()).expect("bounded type count"));
                for permanent_type in permanent_types {
                    hash_permanent_type(hash, *permanent_type);
                }
            }
            crate::BlockerRestrictionSpec::Keyword(keyword) => {
                hash.tag(crate::semantic_tag::continuous::EFFECT_STATIC_CANT_BE_BLOCKED_BY_KEYWORD);
                hash.i64(keyword.runtime_tag());
            }
        },
        EffectSpec::BasicLandManaReplacement {
            replacements,
            selector,
        } => {
            hash.tag(crate::semantic_tag::mana::EFFECT_STATIC_BASIC_LAND_MANA_REPLACEMENT);
            hash.u32(u32::try_from(replacements.len()).expect("bounded replacement count"));
            for (from, to) in replacements {
                hash_basic_land_type(hash, *from);
                hash_mana_color(hash, *to);
            }
            hash_static_selector(hash, selector);
        }
        EffectSpec::LandPlayAllowance { additional } => {
            crate::semantic_tag::hash_extended_tag(
                hash,
                crate::semantic_tag::continuous::EFFECT_STATIC_ADDITIONAL_LAND_PLAYS,
            );
            hash.u32(*additional);
        }
        EffectSpec::StaticUnlimitedLandPlays => hash.tag(85),
        EffectSpec::StaticManaSpendAs { actual, allowed_as } => {
            hash.tag(18);
            hash_mana_kind(hash, *actual);
            hash_mana_kind(hash, *allowed_as);
        }
        EffectSpec::AdditionalSacrificeSwampPerBlackManaSymbol { subject } => {
            hash.tag(111);
            hash.tag(match subject {
                crate::CostModificationSubject::Spell => 1,
                crate::CostModificationSubject::ActivatedAbility => 2,
            });
        }
        EffectSpec::StaticSpellCostIncrease {
            color,
            modification,
        } => static_helpers::hash_spell_cost_modifier(hash, *color, *modification),
        EffectSpec::InstantSorcerySpellCostReduction { amount } => {
            crate::semantic_tag::hash_extended_tag(
                hash,
                crate::semantic_tag::mana::EFFECT_INSTANT_SORCERY_SPELL_COST_REDUCTION,
            );
            hash.u32(*amount);
        }
        EffectSpec::ChosenCardTypeSpellCostReduction { amount } => {
            crate::semantic_tag::hash_extended_tag(
                hash,
                crate::semantic_tag::mana::EFFECT_CHOSEN_CARD_TYPE_SPELL_COST_REDUCTION,
            );
            hash.u32(*amount);
        }
        EffectSpec::Affinity { quality } => crate::compiler_affinity::hash_quality(hash, quality),
        EffectSpec::ActivatedAbilitiesFromCards(source) => hash_card_abilities(hash, *source),
        EffectSpec::MorphCostIncrease { generic } => {
            hash.tag(100);
            hash.u32(*generic);
        }
        EffectSpec::StaticActivatedAbilityCostModification {
            selector,
            modification,
        } => match (selector, modification) {
            (crate::ActivatedCostScope::Permanent(selector), modification) => {
                static_helpers::hash_activated_cost_modifier(hash, *selector, *modification);
            }
            (
                crate::ActivatedCostScope::ControllerNonmana,
                crate::StaticGenericCostModification::Reduce {
                    amount,
                    minimum_total_mana: 1,
                },
            ) => {
                crate::semantic_tag::hash_extended_tag(
                    hash,
                    crate::semantic_tag::mana::EFFECT_CONTROLLER_NONMANA_ACTIVATION_REDUCTION,
                );
                hash.u32(*amount);
            }
            (crate::ActivatedCostScope::ControllerNonmana, modification) => {
                hash.bytes(b"activated-cost-controller-nonmana-unsupported-v1");
                match modification {
                    crate::StaticGenericCostModification::Increase(amount) => {
                        hash.tag(1);
                        hash.u32(*amount);
                    }
                    crate::StaticGenericCostModification::IncreaseColored { color, amount } => {
                        hash.tag(2);
                        hash_mana_color(hash, *color);
                        hash.u32(*amount);
                    }
                    crate::StaticGenericCostModification::Reduce {
                        amount,
                        minimum_total_mana,
                    } => {
                        hash.tag(3);
                        hash.u32(*amount);
                        hash.u32(*minimum_total_mana);
                    }
                    crate::StaticGenericCostModification::LoyaltyCounters(amount) => {
                        hash.tag(4);
                        hash.u32(*amount);
                    }
                }
            }
        },
        EffectSpec::StaticControl { selector } => {
            hash.tag(22);
            hash_static_selector(hash, selector);
        }
        EffectSpec::StaticBasicLandType {
            land_type,
            selector,
            nonbasic_only,
        } => {
            hash.tag(if *nonbasic_only { 155 } else { 54 });
            hash_basic_land_type(hash, *land_type);
            hash_static_selector(hash, selector);
        }
        EffectSpec::StaticAttachedChosenBasicLandType { selector } => {
            hash.tag(87);
            hash_static_selector(hash, selector);
        }
        EffectSpec::StaticAnimateBasicLand {
            power,
            toughness,
            color,
            selector,
        } => {
            hash.tag(56);
            hash.i64(*power);
            hash.i64(*toughness);
            hash.bool(color.is_some());
            if let Some(color) = color {
                hash_mana_color(hash, *color);
            }
            hash_static_selector(hash, selector);
        }
        effect => return hash_static_combat_effect(hash, effect),
    }
    true
}

fn hash_landwalk_effect(hash: &mut CanonicalHasher, effect: &crate::EffectSpec) -> bool {
    match effect {
        crate::EffectSpec::StaticLandwalkSubtype { subtype } => {
            hash.tag(100);
            hash.bytes(subtype.as_bytes());
        }
        crate::EffectSpec::LandwalkLandQuality(quality) => {
            crate::semantic_tag::hash_extended_tag(
                hash,
                crate::semantic_tag::combat::EFFECT_LANDWALK_LAND_QUALITY,
            );
            hash.i64(quality.runtime_tag());
        }
        crate::EffectSpec::SnowLandwalkSubtype { subtype } => {
            hash.tag(100);
            hash.bool(true);
            hash.bytes(subtype.as_bytes());
        }
        crate::EffectSpec::LandwalkDoesNotApply => {
            hash.tag(crate::semantic_tag::combat::EFFECT_LANDWALK_DOES_NOT_APPLY);
        }
        _ => return false,
    }
    true
}

fn hash_static_rule_effect(hash: &mut CanonicalHasher, rule: &crate::StaticRuleEffect) {
    match rule {
        crate::StaticRuleEffect::Trigger(rule) => hash_trigger_rule(hash, rule),
        crate::StaticRuleEffect::PlayersCantGainLife => {
            hash.bytes(b"players-cant-gain-life-v1");
        }
        crate::StaticRuleEffect::OpponentsMustChooseFlagbearer => {
            hash.bytes(b"opponents-must-choose-flagbearer-v1");
        }
        crate::StaticRuleEffect::PlayLandsFromGraveyard => {
            hash.bytes(b"play-lands-from-graveyard-v1");
        }
        crate::StaticRuleEffect::Teamwork(threshold) => {
            crate::semantic_tag::hash_extended_tag(hash, 7016);
            hash.u32(u32::from(*threshold));
        }
        crate::StaticRuleEffect::LibraryTopTypes { look, types } => {
            hash.bytes(b"library-top-types-v1");
            hash.bool(*look);
            hash.u32(
                types
                    .iter()
                    .fold(0_u32, |bits, t| bits | u32::from(t.runtime_bit())),
            );
        }
        crate::StaticRuleEffect::CollectEvidenceAlternativeCost(threshold) => {
            crate::semantic_tag::hash_extended_tag(hash, 7015);
            hash.u32(u32::from(*threshold));
        }
        crate::StaticRuleEffect::RevealLibraryTop => crate::semantic_tag::hash_extended_tag(
            hash,
            crate::semantic_tag::continuous::EFFECT_REVEAL_LIBRARY_TOP,
        ),
        crate::StaticRuleEffect::LookAtLibraryTop => crate::semantic_tag::hash_extended_tag(
            hash,
            crate::semantic_tag::continuous::EFFECT_LOOK_AT_LIBRARY_TOP,
        ),
        crate::StaticRuleEffect::CastLibraryTopSubtype(subtype) => {
            crate::semantic_tag::hash_extended_tag(
                hash,
                crate::semantic_tag::continuous::EFFECT_CAST_LIBRARY_TOP_SUBTYPE,
            );
            hash.bytes(subtype.as_bytes());
        }
        crate::StaticRuleEffect::OwnTurnLimitedGraveyardPermanentCast(maximum) => {
            crate::semantic_tag::hash_extended_tag(
                hash,
                crate::semantic_tag::continuous::EFFECT_OWN_TURN_LIMITED_GRAVEYARD_CAST,
            );
            hash.u32(u32::from(*maximum));
        }
        crate::StaticRuleEffect::Companion(condition) => {
            crate::semantic_tag::hash_extended_tag(hash, 7091);
            let (tag, operand) = condition.encoding();
            hash.tag(tag);
            hash.u32(operand);
        }
        crate::StaticRuleEffect::ControllerHasHexproof => {
            crate::semantic_tag::hash_extended_tag(
                hash,
                crate::semantic_tag::continuous::EFFECT_CONTROLLER_HAS_HEXPROOF,
            );
        }
        crate::StaticRuleEffect::BeginGameOnBattlefield => {
            crate::semantic_tag::hash_extended_tag(hash, 7016);
        }
        crate::StaticRuleEffect::ProtectionFromArtifacts => crate::semantic_tag::hash_extended_tag(
            hash,
            crate::semantic_tag::continuous::EFFECT_PROTECTION_FROM_ARTIFACTS,
        ),
        crate::StaticRuleEffect::ProtectionFromInstants => crate::semantic_tag::hash_extended_tag(
            hash,
            crate::semantic_tag::continuous::EFFECT_PROTECTION_FROM_INSTANTS,
        ),
        crate::StaticRuleEffect::DiscardMayTopdeck => hash.tag(96),
        crate::StaticRuleEffect::PlayWithHandRevealed => {
            hash.tag(crate::semantic_tag::continuous::EFFECT_STATIC_PLAY_WITH_HAND_REVEALED);
        }
        crate::StaticRuleEffect::PlayersPlayWithHandsRevealed => hash
            .tag(crate::semantic_tag::continuous::EFFECT_STATIC_PLAYERS_PLAY_WITH_HANDS_REVEALED),
        crate::StaticRuleEffect::ReplaceDrawWithRevealTopCreature => hash.tag(
            crate::semantic_tag::continuous::EFFECT_STATIC_REPLACE_DRAW_WITH_REVEAL_TOP_CREATURE,
        ),
        crate::StaticRuleEffect::MayAssignCombatDamageAsUnblocked => {
            crate::semantic_tag::hash_extended_tag(
                hash,
                crate::semantic_tag::continuous::EFFECT_MAY_ASSIGN_COMBAT_DAMAGE_AS_UNBLOCKED,
            );
        }
        crate::StaticRuleEffect::CantBeBlockedByLowerPower => {
            crate::semantic_tag::hash_extended_tag(
                hash,
                crate::semantic_tag::continuous::EFFECT_CANT_BE_BLOCKED_BY_LOWER_POWER,
            );
        }
        crate::StaticRuleEffect::CantBeBlockedExceptByThreeOrMore => {
            crate::semantic_tag::hash_extended_tag(
                hash,
                crate::semantic_tag::continuous::EFFECT_MINIMUM_THREE_BLOCKERS,
            );
        }
        crate::StaticRuleEffect::CantBeBlockedByMoreThanOne => {
            crate::semantic_tag::hash_extended_tag(
                hash,
                crate::semantic_tag::continuous::EFFECT_CANT_BE_BLOCKED_BY_MORE_THAN_ONE,
            );
        }
        crate::StaticRuleEffect::CantBeBlockedByBlockerPowerAtLeast(minimum_power) => {
            hash.tag(156);
            hash.i64(*minimum_power);
        }
        crate::StaticRuleEffect::CantBeBlockedByBlockerPowerAtMost(maximum_power) => {
            crate::semantic_tag::hash_extended_tag(
                hash,
                crate::semantic_tag::continuous::EFFECT_CANT_BE_BLOCKED_BY_BLOCKER_POWER_AT_MOST,
            );
            hash.i64(*maximum_power);
        }
        crate::StaticRuleEffect::BlockableOnlyByWallsOrFlying => hash.tag(157),
        crate::StaticRuleEffect::MustBeBlockedIfAble => crate::semantic_tag::hash_extended_tag(
            hash,
            crate::semantic_tag::continuous::EFFECT_MUST_BE_BLOCKED_IF_ABLE,
        ),
        crate::StaticRuleEffect::CanBlockOnlyFlying => crate::semantic_tag::hash_extended_tag(
            hash,
            crate::semantic_tag::continuous::EFFECT_CAN_BLOCK_ONLY_FLYING,
        ),
        crate::StaticRuleEffect::OpponentsPermanentTypesEnterTapped { permanent_types } => {
            hash.tag(158);
            hash_len(hash, permanent_types.len());
            for permanent_type in permanent_types {
                hash_permanent_type(hash, *permanent_type);
            }
        }
        crate::StaticRuleEffect::InitializeDayAsEnters => hash.u32(0x674C),
        crate::StaticRuleEffect::PermanentsEnterTapped => hash.tag(159),
        crate::StaticRuleEffect::PlayersCantCastSpells => hash.u32(0x674A),
        crate::StaticRuleEffect::SplitSecond => hash.tag(255),
        crate::StaticRuleEffect::FlashWithCleanupSacrifice => {
            crate::semantic_tag::hash_extended_tag(
                hash,
                crate::semantic_tag::continuous::EFFECT_FLASH_WITH_CLEANUP_SACRIFICE,
            );
        }
        crate::StaticRuleEffect::ExileSourceInsteadOfGraveyard => {
            crate::semantic_tag::hash_extended_tag(
                hash,
                crate::semantic_tag::continuous::EFFECT_EXILE_SOURCE_INSTEAD_OF_GRAVEYARD,
            );
        }
        crate::StaticRuleEffect::ExileInstantOrSorceryCardsInsteadOfGraveyard => {
            crate::semantic_tag::hash_extended_tag(
                hash,
                crate::semantic_tag::continuous::EFFECT_EXILE_INSTANT_OR_SORCERY_CARDS_INSTEAD_OF_GRAVEYARD,
            );
        }
        crate::StaticRuleEffect::DoubleDamageFromControlledOddManaSources => {
            hash.bytes(b"static.double-damage-controlled-odd-mana-source-v1");
        }
        crate::StaticRuleEffect::SpellCantBeCountered => hash.tag(246),
        crate::StaticRuleEffect::ControllerCreatureSpellsCantBeCountered => {
            crate::semantic_tag::hash_extended_tag(
                hash,
                crate::semantic_tag::continuous::EFFECT_CONTROLLER_CREATURE_SPELLS_CANT_BE_COUNTERED,
            );
        }
        crate::StaticRuleEffect::OpponentsCantCastSpellsDuringControllersTurn => hash.tag(247),
        crate::StaticRuleEffect::OpponentsCantCastSpellsWithManaValueAtMost(maximum) => {
            hash.u32(0x674B);
            hash.u32(*maximum);
        }
        crate::StaticRuleEffect::PermanentTypesEnterTapped { permanent_types } => {
            hash.tag(162);
            hash_len(hash, permanent_types.len());
            for permanent_type in permanent_types {
                hash_permanent_type(hash, *permanent_type);
            }
        }
    }
}

fn hash_cardpack_static_effect(hash: &mut CanonicalHasher, effect: &crate::EffectSpec) -> bool {
    match effect {
        crate::EffectSpec::ForbidLandPlaying => hash.tag(243),
        crate::EffectSpec::ForbidLandBattlefieldEntry => hash.tag(244),
        crate::EffectSpec::AnyPlayerMaySacrificePermanentsOrTakeDamage {
            permanent_type,
            count,
            damage,
        } => {
            hash.tag(245);
            hash_permanent_type(hash, *permanent_type);
            hash.u32(u32::from(*count));
            hash.i64(*damage);
        }
        crate::EffectSpec::BatchOptionalSacrificeOrDamage {
            permanent_type,
            count,
            damage,
            opponents_only,
            sacrifice_source,
        } => {
            hash.extended_tag(265);
            hash_permanent_type(hash, *permanent_type);
            hash.u32(u32::from(*count));
            hash.i64(*damage);
            hash.bool(*opponents_only);
            hash.bool(*sacrifice_source);
        }
        _ => return false,
    }
    true
}

/// Combat, attachment and characteristic-definition contributions. Split from
/// the preceding match so neither arm list outgrows the function limit.
fn hash_static_combat_effect(hash: &mut CanonicalHasher, effect: &crate::EffectSpec) -> bool {
    use crate::EffectSpec;
    match effect {
        EffectSpec::StaticOptionalSourceUntap => hash.tag(132),
        EffectSpec::StaticPlayersSkipUntapSteps => hash.tag(55),
        EffectSpec::Sunburst => crate::semantic_tag::hash_extended_tag(
            hash,
            crate::semantic_tag::continuous::EFFECT_SUNBURST,
        ),
        EffectSpec::Bloodthirst(amount) => {
            crate::semantic_tag::hash_extended_tag(
                hash,
                crate::semantic_tag::continuous::EFFECT_BLOODTHIRST,
            );
            hash.bool(amount.is_some());
            if let Some(amount) = amount {
                hash.u32(*amount);
            }
        }
        EffectSpec::Toxic(amount) => {
            crate::semantic_tag::hash_extended_tag(
                hash,
                crate::semantic_tag::continuous::EFFECT_STATIC_TOXIC,
            );
            hash.u32(*amount);
        }
        EffectSpec::StaticProtectionFromColor(color) => match color {
            vizier_content_magic::PermanentSetColor::Constant(color) => {
                hash.tag(25);
                hash_mana_color(hash, *color);
            }
            vizier_content_magic::PermanentSetColor::AnyOfTwo(first, second) => {
                hash.bytes(b"static-protection-color-pair-v1");
                hash_mana_color(hash, *first);
                hash_mana_color(hash, *second);
            }
            vizier_content_magic::PermanentSetColor::SourceChosenColor { slot } => {
                hash.tag(253);
                hash.u32(u32::from(*slot));
            }
        },
        EffectSpec::StaticAttackUnlessDefenderControlsBasicLand(land_type) => {
            hash.tag(27);
            hash_basic_land_type(hash, *land_type);
        }
        EffectSpec::StaticAttacksEachCombatIfAble => hash.tag(68),
        EffectSpec::StaticCantBeBlockedByWalls(prohibition) => hash.tag(match prohibition {
            crate::ability_spec::BlockProhibition::All => 171,
            crate::ability_spec::BlockProhibition::Walls => 69,
        }),
        EffectSpec::StaticRedirectUnblockedCombatDamageToSelf => hash.tag(29),
        EffectSpec::StaticAdditionalBlockCapacity(additional) => {
            hash_static_block_capacity(hash, *additional);
        }
        EffectSpec::CanBlockAnyNumber => hash.tag(248),
        EffectSpec::StaticAttachedProtectionFromColor {
            color,
            selector,
            source_attachment_exempt,
        } => match color {
            vizier_content_magic::PermanentSetColor::Constant(color) => {
                hash_attached_protection(hash, *color, selector, *source_attachment_exempt);
            }
            vizier_content_magic::PermanentSetColor::AnyOfTwo(first, second) => {
                hash.bytes(b"attached-protection-color-pair-v1");
                hash_static_selector(hash, selector);
                hash.bool(*source_attachment_exempt);
                hash_mana_color(hash, *first);
                hash_mana_color(hash, *second);
            }
            vizier_content_magic::PermanentSetColor::SourceChosenColor { slot } => {
                hash.tag(254);
                hash_static_selector(hash, selector);
                hash.bool(*source_attachment_exempt);
                hash.u32(u32::from(*slot));
            }
        },
        EffectSpec::StaticAttachedBlockableOnlyByWalls { selector } => {
            hash.tag(37);
            hash_static_selector(hash, selector);
        }
        EffectSpec::StaticAttachedMustBeBlockedByAllAble {
            selector,
            flying_only,
        } => {
            // Preserve the published tags and operands of both blocking requirements.
            if *flying_only {
                hash.tag(252);
            } else {
                hash.tag(64);
                hash_static_selector(hash, selector);
            }
        }
        EffectSpec::CanAttackAsThoughNoDefenderUntilEndOfTurn {
            selector: Some(selector),
        } => {
            hash_attack(hash, selector);
        }
        EffectSpec::StaticAttachedCanAttackAsThoughHaste {
            selector,
            unless_entered_this_turn,
        } => {
            hash.tag(72);
            hash_static_selector(hash, selector);
            if *unless_entered_this_turn {
                // Extend the published unrestricted-haste hash only for the
                // new conditional form.
                hash.bool(true);
            }
        }
        EffectSpec::Primitive(crate::EffectPrimitive::DefineCharacteristics {
            definitions:
                crate::CharacteristicValues {
                    values: [power, toughness],
                    keys: std::marker::PhantomData,
                },
        }) => {
            hash_characteristic_definition(hash, power.as_ref(), toughness.as_ref());
        }
        EffectSpec::StaticAttachedPowerToughnessHalfControllerBasicLands {
            land_type,
            selector,
        } => {
            hash.tag(66);
            hash_basic_land_type(hash, *land_type);
            hash_static_selector(hash, selector);
        }
        EffectSpec::StaticAnimateNoncreatureArtifactManaValue {
            selector,
            continues_until_end_of_turn_after_source_leaves,
        } => {
            hash.tag(70);
            hash_static_selector(hash, selector);
            hash.bool(*continues_until_end_of_turn_after_source_leaves);
        }
        EffectSpec::StaticRemoveAllAbilities {
            selector,
            continues_until_end_of_turn_after_source_leaves,
        } => {
            hash.tag(127);
            hash_static_selector(hash, selector);
            hash.bool(*continues_until_end_of_turn_after_source_leaves);
        }
        EffectSpec::StaticSelectedPermanentEffects { selector, effects } => {
            hash.tag(71);
            hash_static_selector(hash, selector);
            hash_selected_permanent_effects(hash, effects);
        }
        _ => return false,
    }
    true
}

fn hash_static_block_power_restriction(
    hash: &mut CanonicalHasher,
    restriction: &crate::BlockPowerRestriction,
) {
    match restriction {
        crate::BlockPowerRestriction::MinimumPower(minimum) => {
            hash.tag(16);
            hash.i64(*minimum);
        }
        crate::BlockPowerRestriction::MinimumPowerForColor {
            minimum_power,
            color,
        } => {
            hash.tag(crate::semantic_tag::continuous::EFFECT_STATIC_CANT_BLOCK_ATTACKER_COLOR_POWER_AT_LEAST);
            hash.i64(*minimum_power);
            hash.i64(i64::from(color.runtime_bit()));
        }
        crate::BlockPowerRestriction::MinimumPowerUnlessPaid {
            minimum_power,
            generic_cost,
        } => {
            hash.tag(157);
            hash.i64(*minimum_power);
            hash.u32(*generic_cost);
        }
        crate::BlockPowerRestriction::Any => hash.tag(151),
    }
}

fn hash_omit_draw_step(hash: &mut CanonicalHasher, effect: &crate::EffectSpec) {
    let EffectSpec::OmitDrawStep {
        optional,
        life_gain,
    } = effect
    else {
        unreachable!("omit-draw-step hash dispatcher")
    };
    hash.tag(91);
    hash.bool(*optional);
    hash.bool(life_gain.is_some());
    if let Some(life) = life_gain {
        hash.i64(*life);
    }
}

fn hash_counter_scaled_characteristics(
    hash: &mut CanonicalHasher,
    effect: &crate::EffectSpec,
) -> bool {
    let EffectSpec::Primitive(crate::EffectPrimitive::ScaleCharacteristicsByCounters {
        changes:
            crate::CharacteristicValues {
                values: [power, toughness],
                keys: std::marker::PhantomData,
            },
        counter,
        selector,
        count_source,
    }) = effect
    else {
        return false;
    };
    match count_source {
        crate::ability_spec::CounterCountSource::Source => {
            hash.tag(
                crate::semantic_tag::continuous::EFFECT_STATIC_POWER_TOUGHNESS_BY_SOURCE_COUNTERS,
            );
        }
        crate::ability_spec::CounterCountSource::Opponents => {
            crate::semantic_tag::hash_extended_tag(
                hash,
                crate::semantic_tag::continuous::EFFECT_OPPONENT_COUNTER_POWER_TOUGHNESS,
            );
        }
    }
    match count_source {
        crate::ability_spec::CounterCountSource::Source => {
            hash.i64(counter.runtime_tag());
            hash.i64(*power);
            hash.i64(*toughness);
        }
        crate::ability_spec::CounterCountSource::Opponents => {
            hash.i64(*power);
            hash.i64(*toughness);
            hash.i64(counter.runtime_tag());
        }
    }
    hash_static_selector(hash, selector);
    true
}

fn hash_card_abilities(hash: &mut CanonicalHasher, source: ability_cards::Source) {
    match source {
        ability_cards::Source::AllGraveyardCreatures => hash.tag(249),
        ability_cards::Source::LinkedExile => ability_cards::hash_linked_exile(hash),
        ability_cards::Source::CraftedExileOnceEachTurn => {
            hash.bytes(b"craft.activated-abilities-once-per-turn-v1");
        }
    }
}

#[cfg(test)]
mod activated_scope_hash_tests {
    use super::*;
    use crate::{ActivatedCostScope, EffectSpec, StaticGenericCostModification};

    #[test]
    fn both_activated_cost_scopes_keep_their_existing_hashes() {
        let modification = StaticGenericCostModification::Reduce {
            amount: 2,
            minimum_total_mana: 1,
        };
        let mut old_zirda = CanonicalHasher::new(b"activated-scope-test");
        crate::semantic_tag::hash_extended_tag(
            &mut old_zirda,
            crate::semantic_tag::mana::EFFECT_CONTROLLER_NONMANA_ACTIVATION_REDUCTION,
        );
        old_zirda.u32(2);
        let mut new_zirda = CanonicalHasher::new(b"activated-scope-test");
        assert!(hash_static_effect(
            &mut new_zirda,
            &EffectSpec::StaticActivatedAbilityCostModification {
                selector: ActivatedCostScope::ControllerNonmana,
                modification,
            }
        ));
        assert_eq!(old_zirda.finish(), new_zirda.finish());

        let selector = crate::StaticActivatedAbilitySelector {
            color: None,
            permanent_type: crate::PermanentType::Artifact,
            object_relation: crate::StaticObjectRelation::Any,
            target_relation: crate::StaticActivatedAbilityTargetRelation::Any,
            ability_filter: crate::StaticActivatedAbilityFilter::Any,
        };
        let mut old_permanent = CanonicalHasher::new(b"activated-scope-test");
        static_helpers::hash_activated_cost_modifier(&mut old_permanent, selector, modification);
        let mut new_permanent = CanonicalHasher::new(b"activated-scope-test");
        assert!(hash_static_effect(
            &mut new_permanent,
            &EffectSpec::StaticActivatedAbilityCostModification {
                selector: ActivatedCostScope::Permanent(selector),
                modification,
            }
        ));
        assert_eq!(old_permanent.finish(), new_permanent.finish());
    }
}
