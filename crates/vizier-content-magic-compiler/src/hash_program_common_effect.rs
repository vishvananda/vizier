fn hash_source_power_damage(hash: &mut CanonicalHasher, damage: &crate::SourcePowerDamage) {
    use crate::SourcePowerDamage;
    use crate::semantic_tag::hash_extended_tag;
    use crate::semantic_tag::objects::{
        EFFECT_DAMAGE_FROM_EACH_ANNOUNCED_SOURCE, EFFECT_DAMAGE_FROM_EACH_CREATURE_TO_ITSELF,
        EFFECT_DAMAGE_FROM_FILTERED_SOURCES,
    };
    use vizier_content_magic::filtered_source_damage::SourceFilter;

    match damage {
        SourcePowerDamage::AnnouncedTargets => {
            hash_extended_tag(hash, EFFECT_DAMAGE_FROM_EACH_ANNOUNCED_SOURCE);
        }
        SourcePowerDamage::CreatureSelfDamage => {
            hash_extended_tag(hash, EFFECT_DAMAGE_FROM_EACH_CREATURE_TO_ITSELF);
        }
        SourcePowerDamage::FilteredSources(filter) => {
            hash_extended_tag(hash, EFFECT_DAMAGE_FROM_FILTERED_SOURCES);
            match filter {
                SourceFilter::ControlledCreatureSubtypes { first, second } => {
                    hash.tag(0);
                    hash.bytes(first.as_bytes());
                    hash.bytes(second.as_bytes());
                }
                SourceFilter::OtherControlledSubtype { subtype } => {
                    hash.tag(1);
                    hash.bytes(subtype.as_bytes());
                }
            }
        }
    }
}

fn hash_common_effect(hash: &mut CanonicalHasher, effect: &crate::EffectSpec) -> bool {
    if hash_phasing_effect(hash, effect)
        || hash_shared_characteristic_effect(hash, effect)
        || hash_waterbend_effect(hash, effect)
        || hash_hand_and_fraction_effect(hash, effect)
        || hash_controlled_basic_land_effect(hash, effect)
        || hash_target_toughness_conditional_pump(hash, effect)
    {
        return true;
    }
    match effect {
        EffectSpec::Recruit { token } => {
            hash.bytes(b"recruit-v1");
            hash_token_spec(hash, &crate::ResolutionNumberExpression::Constant(1), token);
        }
        EffectSpec::Learn => hash.bytes(b"learn-v1"),
        EffectSpec::ResolveLandDestructionPayment {
            selector,
            regeneration_allowed,
            damage,
            payment,
        } => {
            hash.tag(crate::semantic_tag::damage::EFFECT_DESTROY_ALL_THEN_DAMAGE_UNLESS_PAID);
            hash_permanent_selector(hash, selector);
            hash.bool(*regeneration_allowed);
            hash.u32(u32::from(*damage));
            hash.u32(*payment);
        }
        EffectSpec::PaymentProtectedDestruction { .. } => {
            hash_payment_protected_destruction(hash, effect);
        }
        EffectSpec::ReanimateAttachedGraveyardCreature { tapped } => {
            hash.bytes(b"reanimate-attached-graveyard-creature-v1");
            hash.bool(*tapped);
        }
        EffectSpec::Pump { .. } => hash_pump(hash, effect),
        EffectSpec::TargetPumpThenOptionalEquipment {
            power,
            toughness,
            subtype,
            untap,
        } => {
            crate::semantic_tag::hash_extended_tag(
                hash,
                crate::semantic_tag::objects::EFFECT_TARGET_PUMP_THEN_OPTIONAL_EQUIPMENT,
            );
            hash.i64(*power);
            hash.i64(*toughness);
            hash.bytes(subtype.as_bytes());
            hash.bool(*untap);
        }
        EffectSpec::RampageGrant {
            only_if_absent,
            amount,
            recipient,
            granted_ability_ordinal,
        } => {
            hash.tag(EFFECT_GRANT_RAMPAGE);
            hash.bool(*only_if_absent);
            hash.i64(*amount);
            hash_effect_recipient(hash, *recipient);
            hash.u32(*granted_ability_ordinal);
        }
        EffectSpec::CombatCountPowerToughness { .. } => {
            combat::hash_combat_count_power_toughness(hash, effect);
        }

        EffectSpec::AnimateObjectSet { .. } => hash_animate_object_set(hash, effect),

        EffectSpec::CantBeBlockedUntilEndOfTurn { recipient } => {
            hash.tag(53);
            if *recipient != crate::EffectRecipient::Target {
                hash_effect_recipient(hash, *recipient);
            }
        }
        EffectSpec::WallEvasionUntilEndOfTurn => {
            hash.tag(EFFECT_CANT_BE_BLOCKED_BY_WALLS_UNTIL_END_OF_TURN);
        }
        EffectSpec::CantBeRegeneratedUntilEndOfTurn => {
            hash.tag(crate::semantic_tag::continuous::EFFECT_CANT_BE_REGENERATED_UNTIL_END_OF_TURN);
        }
        EffectSpec::SetTapped { tapped, recipient } => hash_set_tapped(hash, *tapped, *recipient),
        EffectSpec::ScheduledSpellAbility { recipient, effect } => {
            hash.bytes(b"scheduled-spell-ability-v1");
            hash_effect_recipient(hash, *recipient);
            hash_effect_spec(hash, effect);
        }
        EffectSpec::PositionAttachedObjectInLibrary { from_top } => {
            hash.bytes(b"position-attached-object-in-owner-library-v1");
            hash.u32(*from_top);
        }
        EffectSpec::Primitive(crate::EffectPrimitive::ManageLinkedExile { recipient, kind }) => {
            hash.tag(EFFECT_EXILE_TARGET_LINKED_TO_SOURCE);
            hash_effect_recipient(hash, *recipient);
            hash.tag(kind.tag());
        }
        EffectSpec::GiveAbility {
            recipient,
            granted,
            granted_ability_ordinal,
            ..
        } => {
            hash.tag(crate::semantic_tag::continuous::EFFECT_GIVE_ABILITY);
            hash_effect_recipient(hash, *recipient);
            hash.u32(*granted_ability_ordinal);
            crate::hash::hash_ability_ast(hash, granted);
        }
        EffectSpec::JobSelect(token) => hash_job_select(hash, token),
        effect @ EffectSpec::Primitive(crate::EffectPrimitive::TokenCreationAttached { .. }) => {
            crate::compiler_role_token::hash_creation(hash, effect);
        }
        EffectSpec::Incubate { amount, token } => {
            crate::semantic_tag::hash_extended_tag(
                hash,
                crate::semantic_tag::objects::EFFECT_INCUBATE,
            );
            hash_token_spec(hash, amount, token);
        }
        EffectSpec::CreateToken { count, token } => hash_token_spec(hash, count, token),
        EffectSpec::CreateTokenWithAttachmentCounters { token } => {
            crate::semantic_tag::hash_extended_tag(
                hash,
                crate::semantic_tag::objects::EFFECT_CREATE_TOKEN_WITH_ATTACHMENT_COUNTERS,
            );
            hash_token_spec(hash, &crate::ResolutionNumberExpression::Constant(1), token);
        }
        EffectSpec::Bolster { amount } => crate::compiler_bolster::hash(hash, *amount),
        EffectSpec::Amass {
            subtype,
            amount,
            token,
        } => {
            crate::semantic_tag::hash_extended_tag(
                hash,
                crate::semantic_tag::objects::EFFECT_AMASS,
            );
            hash.bytes(subtype.as_bytes());
            hash.u32(u32::from(*amount));
            hash_token_spec(hash, &crate::ResolutionNumberExpression::Constant(1), token);
        }
        EffectSpec::ChooseTappedState { recipient } => hash_tap_state_choice(hash, *recipient),
        EffectSpec::MoveChosenCounterBetweenTargets => crate::semantic_tag::hash_extended_tag(
            hash,
            crate::semantic_tag::objects::EFFECT_MOVE_CHOSEN_COUNTER,
        ),
        EffectSpec::DistributeCountersAtResolution { counter, amount } => {
            crate::semantic_tag::hash_extended_tag(
                hash,
                crate::semantic_tag::objects::EFFECT_DISTRIBUTE_COUNTERS_AT_RESOLUTION,
            );
            hash.i64(counter.runtime_tag());
            hash.tag(amount.tag());
        }
        EffectSpec::SimultaneousSacrifice { pair, followup } => {
            crate::semantic_tag::hash_extended_tag(
                hash,
                crate::semantic_tag::objects::EFFECT_SIMULTANEOUS_SACRIFICE,
            );
            hash.i64(pair.scope.tag());
            for domain in pair.domains {
                hash.i64(domain.tag());
            }
            match followup {
                None => hash.tag(0),
                Some(crate::compiler_simultaneous_sacrifice::Followup::Damage(damage)) => {
                    hash.tag(1);
                    hash.i64(*damage);
                }
                Some(crate::compiler_simultaneous_sacrifice::Followup::OptionalCraftedAttacker) => {
                    hash.tag(2);
                }
            }
        }
        EffectSpec::DuplicateDepartedCounters => crate::semantic_tag::hash_extended_tag(
            hash,
            crate::semantic_tag::objects::EFFECT_DUPLICATE_DEPARTED_SOURCE_COUNTERS,
        ),
        EffectSpec::ConjureNamedCard { name } => {
            crate::semantic_tag::hash_extended_tag(
                hash,
                crate::semantic_tag::procedures::EFFECT_CONJURE_NAMED_CARD,
            );
            hash.bytes(name.as_bytes());
        }
        EffectSpec::EmblemCreation { abilities } => {
            crate::semantic_tag::hash_extended_tag(
                hash,
                crate::semantic_tag::objects::EFFECT_CREATE_EMBLEM,
            );
            hash.u32(u32::try_from(abilities.len()).expect("bounded emblem abilities"));
            for ability in abilities {
                hash_ability_spec(hash, &crate::AbilitySpec::from_ast(ability));
            }
        }
        EffectSpec::LandQualifiedMana(scope) => {
            crate::semantic_tag::hash_extended_tag(
                hash,
                crate::semantic_tag::objects::EFFECT_LAND_QUALIFIED_MANA,
            );
            hash.tag(*scope as u8);
        }
        EffectSpec::AdjustExistingCounters => crate::semantic_tag::hash_extended_tag(
            hash,
            crate::semantic_tag::objects::EFFECT_ADJUST_EXISTING_COUNTERS,
        ),
        EffectSpec::PlaceCountersByObjectValue {
            counter,
            amount,
            selection,
        } => {
            crate::semantic_tag::hash_extended_tag(
                hash,
                crate::semantic_tag::objects::EFFECT_PLACE_COUNTERS_BY_OBJECT_VALUE,
            );
            hash.i64(counter.runtime_tag());
            hash.tag(match amount {
                crate::ObjectNumericValue::Toughness => 0,
                crate::ObjectNumericValue::Power => 1,
                crate::ObjectNumericValue::ManaValue => 2,
            });
            special::hash_object_set_selector(hash, selection);
        }
        EffectSpec::ScalarValueChoice(choice) => hash_scalar_value_choice(hash, choice),
        EffectSpec::ReplacementEffect(spec) => hash_replacement_effect(hash, spec),
        EffectSpec::CounterTarget(crate::EffectRecipient::Target) => hash.tag(9),
        EffectSpec::CounterTarget(recipient) => {
            hash.bytes(b"effect.counter-stack-object-v1");
            crate::hash::hash_effect_recipient(hash, *recipient);
        }
        CounterPayment(spec) => compiler_counter::hash_effect(hash, spec),
        EffectSpec::CombatTargetPayment {
            full_payment,
            partial_payment,
            unpaid_blockers_gain_first_strike,
        } => {
            hash.tag(108);
            hash.i64(*full_payment);
            hash.i64(*partial_payment);
            if *unpaid_blockers_gain_first_strike {
                hash.bytes(b"unpaid-blockers-gain-first-strike-v1");
            }
        }
        EffectSpec::CreateLifePaidManaPermission(spec) => {
            special::hash_life_paid_mana_permission(hash, spec);
        }
        EffectSpec::DestroyTargetsThenDamageCreaturesAndPlayersByDestroyedCount => hash.tag(80),
        EffectSpec::ForcedLandManaTransfer => hash.tag(EFFECT_FORCED_LAND_MANA_TRANSFER),
        EffectSpec::ChooseAndDestroyOneObject { .. } | EffectSpec::DestroyAll { .. } => {
            special::hash_destruction_effect(hash, effect);
        }
        EffectSpec::SetColor(color) => special::hash_set_color(hash, *color),
        EffectSpec::SetControllerToUniqueGreatestLifePlayer { recipient } => {
            hash.tag(
                crate::semantic_tag::continuous::EFFECT_SET_CONTROLLER_TO_UNIQUE_GREATEST_LIFE_PLAYER,
            );
            hash_effect_recipient(hash, *recipient);
        }
        EffectSpec::SetController {
            recipient,
            controller,
        } => {
            hash.tag(crate::semantic_tag::continuous::EFFECT_SET_CONTROLLER);
            hash_effect_recipient(hash, *recipient);
            special::hash_effect_player(hash, *controller);
        }
        EffectSpec::ControlTargetForgoingCombatDamage => {
            hash.tag(crate::semantic_tag::continuous::EFFECT_CONTROL_TARGET_FORGOING_COMBAT_DAMAGE);
        }
        EffectSpec::SetBasicLandTypeUntilSourceLeaves {
            land_type,
            until_controller_untap,
            duration,
        } => {
            if *until_controller_untap {
                hash.tag(127);
                hash_basic_land_type(hash, *land_type);
            } else if duration == &Some(crate::EffectDuration::Permanent) {
                hash_permanent_basic_land_type(hash, effect);
            } else {
                hash_basic_land_type_effect(hash, *land_type);
            }
        }
        EffectSpec::GrantExtraTurn => hash.tag(14),
        EffectSpec::ForEachObjectSetManaAndLife {
            selector,
            color,
            life,
        } => {
            if *color == crate::ManaColor::Colorless && *life == 1 {
                hash.tag(
                    crate::semantic_tag::objects::EFFECT_GAIN_MANA_AND_LIFE_FOR_EACH_OBJECT_SET,
                );
                special::hash_object_set_selector(hash, selector);
            } else {
                hash.tag(crate::semantic_tag::objects::EFFECT_ADD_MANA_FOR_EACH_OBJECT_SET);
                special::hash_object_set_selector(hash, selector);
                hash_mana_color(hash, *color);
                hash.i64(*life);
            }
        }
        _ => return false,
    }
    true
}

fn hash_target_toughness_conditional_pump(
    hash: &mut CanonicalHasher,
    effect: &crate::EffectSpec,
) -> bool {
    let EffectSpec::TargetToughnessConditionalPump {
        threshold,
        power,
        high_toughness,
        low_toughness_subtract,
        recipient,
    } = effect
    else {
        return false;
    };
    hash.tag(crate::semantic_tag::continuous::EFFECT_PUMP_POWER_BY_TARGET_POWER);
    hash.tag(2);
    hash.i64(*threshold);
    hash.i64(*power);
    hash.i64(*high_toughness);
    hash.i64(*low_toughness_subtract);
    hash_effect_recipient(hash, *recipient);
    true
}

fn hash_set_base_power_toughness(hash: &mut CanonicalHasher, effect: &crate::EffectSpec) {
    let EffectSpec::Primitive(crate::EffectPrimitive::SetBaseCharacteristics { value, recipient }) =
        effect
    else {
        unreachable!("base power/toughness hash dispatcher");
    };
    match value {
        crate::BasePowerToughnessValue::Fixed { power, toughness } => {
            // Preserve semantic identities across the source-node consolidation.
            hash.tag(if toughness.is_some() {
                EFFECT_SET_BASE_POWER_TOUGHNESS
            } else {
                EFFECT_SET_BASE_POWER
            });
            hash_number(hash, Some(power));
            if let Some(toughness) = toughness {
                hash_number(hash, Some(toughness));
            }
        }
        crate::BasePowerToughnessValue::RecipientManaValue => {
            hash.tag(BASE_POWER_TOUGHNESS_RECIPIENT_MANA_VALUE);
        }
        crate::BasePowerToughnessValue::TargetPowerPlus(amount) => {
            crate::semantic_tag::hash_extended_tag(hash, EFFECT_SET_BASE_TOUGHNESS_TO_TARGET_POWER);
            hash.i64(*amount);
        }
    }
    hash_effect_recipient(hash, *recipient);
}

fn hash_animate_object_set(hash: &mut CanonicalHasher, effect: &crate::EffectSpec) {
    let EffectSpec::AnimateObjectSet {
        power,
        toughness,
        selector,
        card_types,
        subtype,
        type_change,
    } = effect
    else {
        unreachable!("object-set animation hash dispatcher")
    };
    hash.tag(crate::semantic_tag::continuous::EFFECT_ANIMATE_OBJECT_SET);
    hash_number(hash, Some(power));
    hash_number(hash, Some(toughness));
    special::hash_object_set_selector(hash, selector);
    hash_card_type_change_effect(
        hash,
        crate::EffectRecipient::Target,
        card_types,
        subtype.as_deref(),
        *type_change,
    );
}

fn hash_permanent_basic_land_type(hash: &mut CanonicalHasher, effect: &crate::EffectSpec) {
    let EffectSpec::SetBasicLandTypeUntilSourceLeaves {
        land_type,
        until_controller_untap: false,
        duration: Some(crate::EffectDuration::Permanent),
    } = effect
    else {
        unreachable!("permanent basic-land-type hash dispatcher")
    };
    hash.tag(86);
    hash.bool(true);
    hash_basic_land_type(hash, *land_type);
}

fn hash_payment_protected_destruction(hash: &mut CanonicalHasher, effect: &crate::EffectSpec) {
    let EffectSpec::PaymentProtectedDestruction {
        selection,
        regeneration_allowed,
        payer,
        mana,
        life,
    } = effect
    else {
        unreachable!("payment-protected destruction hash dispatcher")
    };
    hash.tag(crate::semantic_tag::objects::EFFECT_DESTROY_OBJECT_SET_UNLESS_ANY_PLAYER_PAYS_LIFE);
    match selection {
        crate::DestructionPaymentSelection::Recipient(recipient) => {
            hash.tag(1);
            hash_effect_recipient(hash, *recipient);
        }
        crate::DestructionPaymentSelection::Set(selector) => {
            hash.tag(2);
            special::hash_object_set_selector(hash, selector);
        }
    }
    hash.bool(*regeneration_allowed);
    hash.tag(match payer {
        crate::DestructionPaymentPayer::ObservedPlayer => 1,
        crate::DestructionPaymentPayer::AnyPlayer => 2,
    });
    hash.u32(*mana);
    hash.u32(u32::from(*life));
}

fn hash_scalar_value_choice(
    hash: &mut CanonicalHasher,
    choice: &crate::ability_spec::ValueChoiceSpec,
) {
    hash.tag(crate::semantic_tag::procedures::EFFECT_CHOOSE_VALUE);
    hash.tag(choice.domain.tag());
    hash_effect_recipient(hash, choice.chooser);
    hash.bool(choice.optional);
    match choice.use_value {
        crate::ability_spec::ChosenValueUse::Record { recipient } => {
            hash.tag(1);
            hash_effect_recipient(hash, recipient);
        }
        crate::ability_spec::ChosenValueUse::SetSourceColors => hash.tag(3),
        crate::ability_spec::ChosenValueUse::SetTargetColor => hash.tag(4),
        crate::ability_spec::ChosenValueUse::RecordAndSetAttachedObjectColors => hash.tag(7),
        crate::ability_spec::ChosenValueUse::RecordAndSetTargetColors => hash.tag(8),
        crate::ability_spec::ChosenValueUse::SetSourceCreatureType => hash.tag(5),
        crate::ability_spec::ChosenValueUse::SetAttachedCreatureType => hash.tag(6),
        crate::ability_spec::ChosenValueUse::CompareTopCard { missed_damage } => {
            hash.tag(2);
            hash.i64(missed_damage);
        }
        crate::ability_spec::ChosenValueUse::ConsultLibrary { initial_exile } => {
            hash.tag(crate::semantic_tag::procedures::EFFECT_CONSULT_LIBRARY_FOR_NAMED_CARD);
            hash.tag(choice.domain.tag());
            hash_effect_recipient(hash, choice.chooser);
            hash.u32(initial_exile);
        }
    }
}

fn hash_waterbend_effect(hash: &mut CanonicalHasher, effect: &crate::EffectSpec) -> bool {
    let EffectSpec::DiscardUnlessWaterbend { cost, count } = effect else {
        return false;
    };
    crate::semantic_tag::hash_extended_tag(
        hash,
        crate::semantic_tag::players::EFFECT_DISCARD_UNLESS_WATERBEND,
    );
    hash.u32(*cost);
    hash.u32(u32::from(*count));
    true
}

fn hash_shared_characteristic_effect(
    hash: &mut CanonicalHasher,
    effect: &crate::EffectSpec,
) -> bool {
    match effect {
        EffectSpec::Primitive(crate::EffectPrimitive::CharacteristicModifierChoice {
            alternatives,
            recipient,
        }) => {
            hash.bytes(b"choose-characteristic-modifiers-v1");
            for alternative in alternatives {
                for value in &alternative.values {
                    hash_number(hash, Some(value));
                }
            }
            hash_effect_recipient(hash, *recipient);
        }
        EffectSpec::Primitive(crate::EffectPrimitive::ModifyCharacteristicsOfSet { .. }) => {
            combat::hash_pump_object_set(hash, effect);
        }
        EffectSpec::Primitive(crate::EffectPrimitive::SetBaseCharacteristics { .. }) => {
            hash_set_base_power_toughness(hash, effect);
        }
        _ => return false,
    }
    true
}
fn hash_object_set_zone_change(hash: &mut CanonicalHasher, effect: &EffectSpec) {
    use crate::{
        ObjectSetZoneChangeFollowup, ObjectSetZoneChangeReason, ObjectSetZoneChangeSelection,
    };

    if crate::compiler_object_set_move::is_damage_death_control_loss_move(effect) {
        hash.tag(
            crate::semantic_tag::procedures::EFFECT_RETURN_CAPTURED_OBJECT_AND_WATCH_CONTROL_LOSS,
        );
        return;
    }
    let EffectSpec::ObjectSetZoneChange {
        selection,
        excluded_types,
        destination,
        reason,
        reveal,
        followup,
    } = effect
    else {
        unreachable!("object-set movement hash");
    };
    match selection {
        ObjectSetZoneChangeSelection::Region(selector) => {
            hash.tag(159);
            special::hash_object_set_selector(hash, selector);
        }
        ObjectSetZoneChangeSelection::Operand(objects) => {
            hash.bytes(b"effect.move-object-set-operand-v1");
            hash_object_set_operand(hash, objects);
        }
        ObjectSetZoneChangeSelection::DamageDeathArrivalsThisTurn {
            damage_source,
            permanent_type,
        } => {
            hash.bytes(b"effect.move-object-set-from-history-v1");
            hash_effect_recipient(hash, *damage_source);
            hash_permanent_type(hash, *permanent_type);
        }
    }
    hash.u32(u32::try_from(excluded_types.len()).expect("bounded card types"));
    for permanent_type in excluded_types {
        hash_permanent_type(hash, *permanent_type);
    }
    special::hash_zone_move_destination(hash, *destination);
    hash.tag(match reason {
        ObjectSetZoneChangeReason::Move => 1,
        ObjectSetZoneChangeReason::Discard => 2,
    });
    hash.bool(*reveal);
    match followup {
        ObjectSetZoneChangeFollowup::None => hash.tag(0),
        ObjectSetZoneChangeFollowup::DrawPreviousController => hash.tag(1),
        ObjectSetZoneChangeFollowup::ChooseAndReturnExileArrivalsAtNextEndStep => {
            hash.bytes(b"effect.choose-return-exile-arrivals-next-end-v1");
        }
        ObjectSetZoneChangeFollowup::SacrificeArrivalsOnControlLoss { subject } => {
            hash.tag(2);
            hash_effect_recipient(hash, *subject);
        }
    }
}
