use super::CanonicalHasher;
pub(super) use super::static_helpers::{hash_life_gain, hash_set_color};
use vizier_content_magic::inspected_library_hand::Remainder;
use vizier_content_magic::program_hash::{
    hash_duration_condition, hash_duration_player, hash_duration_step,
};

#[path = "hash_program_special/activation.rs"]
mod activation;
pub(super) use activation::hash_activation_spec;
#[path = "hash_program_special/chosen_movement.rs"]
mod chosen_movement;
#[cfg(test)]
pub(super) use chosen_movement::assert_returned_condition_hash_contract;
#[path = "hash_program_special/collect_evidence.rs"]
mod collect_evidence;
#[path = "hash_program_special/object_owner.rs"]
mod object_owner;
#[path = "hash_program_special/related_objects.rs"]
mod related_objects;
#[path = "hash_program_special/schedule.rs"]
mod schedule;
pub(super) use schedule::hash_schedule_effect;

pub(super) fn hash_combat_membership(
    hash: &mut CanonicalHasher,
    kind: vizier_rules::CombatMembershipKind,
    selection: &crate::ObjectSetSelection,
) {
    use crate::ObjectSetSelection;
    use vizier_rules::CombatMembershipKind;
    match (kind, selection) {
        (CombatMembershipKind::Remove, ObjectSetSelection::Single(recipient)) => {
            hash.tag(98);
            super::hash_effect_recipient(hash, *recipient);
        }
        (CombatMembershipKind::BecomeUnblocked, ObjectSetSelection::Related(selector)) => {
            hash.tag(crate::semantic_tag::objects::EFFECT_MAKE_OBJECTS_UNBLOCKED);
            hash_related_object_set_selector(hash, selector);
        }
        _ => {
            hash.tag(crate::semantic_tag::objects::EFFECT_CHANGE_COMBAT_MEMBERSHIP);
            hash.tag(kind.tag());
            match selection {
                ObjectSetSelection::Single(recipient) => {
                    hash.tag(1);
                    super::hash_effect_recipient(hash, *recipient);
                }
                ObjectSetSelection::Related(selector) => {
                    hash.tag(2);
                    hash_related_object_set_selector(hash, selector);
                }
            }
        }
    }
}

pub(super) fn hash_mana_or_mass_damage_effect(
    hash: &mut CanonicalHasher,
    effect: &crate::EffectSpec,
) -> bool {
    match effect {
        crate::EffectSpec::Primitive(crate::EffectPrimitive::ProduceResources {
            stored_kind: Some(crate::ManaKindSource::ChosenColor),
            ..
        }) => hash.bytes(b"mana.add-source-chosen-color-v1"),
        crate::EffectSpec::Primitive(crate::EffectPrimitive::ProduceResources {
            stored_kind: Some(crate::ManaKindSource::NotedInteger(slot)),
            dynamic_count: None,
            validation: opponent_land,
            ..
        }) => {
            hash.tag(126);
            hash.u32(u32::from(*slot));
            hash.bool(*opponent_land);
        }
        crate::EffectSpec::Primitive(crate::EffectPrimitive::ProduceResources {
            choices,
            recipient,
            stored_kind: None,
            dynamic_count: Some(count),
            validation: opponent_land,
        }) => {
            hash.bytes(b"mana.add-dynamic-v1");
            super::hash_add_mana_outputs(
                hash,
                choices,
                *recipient == crate::ResourceRecipient::AbilityController,
            );
            match recipient {
                crate::ResourceRecipient::TargetPlayer => hash.bytes(b"resource-target-player-v1"),
                crate::ResourceRecipient::ActivePlayer => hash.bytes(b"resource-active-player-v1"),
                crate::ResourceRecipient::ActivatingPlayer
                | crate::ResourceRecipient::AbilityController => {}
            }
            hash_resolution_number_expression(hash, count);
            hash.bool(*opponent_land);
        }
        crate::EffectSpec::Primitive(crate::EffectPrimitive::ProduceResources {
            choices,
            recipient,
            stored_kind: None,
            dynamic_count: None,
            validation: opponent_land,
        }) => {
            super::hash_add_mana_outputs(
                hash,
                choices,
                *recipient == crate::ResourceRecipient::AbilityController,
            );
            match recipient {
                crate::ResourceRecipient::TargetPlayer => hash.bytes(b"resource-target-player-v1"),
                crate::ResourceRecipient::ActivePlayer => hash.bytes(b"resource-active-player-v1"),
                crate::ResourceRecipient::ActivatingPlayer
                | crate::ResourceRecipient::AbilityController => {}
            }
            hash.bool(*opponent_land);
        }
        crate::EffectSpec::Primitive(crate::EffectPrimitive::MassDamage {
            opponents_only,
            exclude_source,
            amount,
            permanent_types,
            required_subtypes,
            excluded_subtypes,
            keyword,
            attacking,
            players,
        }) => {
            super::hash_mass_damage_effect(
                hash,
                amount,
                permanent_types,
                required_subtypes,
                *keyword,
                *attacking,
                *players,
            );
            if *opponents_only {
                hash.bytes(b"mass-damage-opponents-only-v1");
            }
            if *exclude_source {
                hash.bytes(b"mass-damage-excludes-source-v1");
            }
            if !excluded_subtypes.is_empty() {
                hash.bytes(b"mass-damage-excluded-subtypes-v1");
                hash.u32(u32::try_from(excluded_subtypes.len()).expect("bounded subtype count"));
                for subtype in excluded_subtypes {
                    hash.bytes(subtype.as_bytes());
                }
            }
        }
        _ => return false,
    }
    true
}

pub(crate) fn hash_zone_move_destination(
    hash: &mut CanonicalHasher,
    destination: crate::ZoneMoveDestination,
) {
    match destination {
        crate::ZoneMoveDestination::OwnerHand => hash.tag(1),
        crate::ZoneMoveDestination::SharedRegion { region, placement } => {
            hash.tag(5);
            super::hash_region_kind(hash, region);
            hash.tag(match placement {
                crate::ZoneMovePlacement::Top => 1,
                crate::ZoneMovePlacement::Bottom => 2,
            });
        }
        crate::ZoneMoveDestination::OwnerRegion { region, placement } => {
            hash.tag(4);
            super::hash_region_kind(hash, region);
            hash.tag(match placement {
                crate::ZoneMovePlacement::Top => 1,
                crate::ZoneMovePlacement::Bottom => 2,
            });
        }
        crate::ZoneMoveDestination::SourceControllerBattlefield => hash.tag(2),
        crate::ZoneMoveDestination::SourceControllerBattlefieldTapped => hash.tag(6),
        crate::ZoneMoveDestination::OwnerBattlefieldTapped => hash.tag(7),
        crate::ZoneMoveDestination::PlayerRegion {
            region,
            player,
            placement,
        } => {
            hash.tag(3);
            super::hash_region_kind(hash, region);
            hash_effect_player(hash, player);
            hash.tag(match placement {
                crate::ZoneMovePlacement::Top => 1,
                crate::ZoneMovePlacement::Bottom => 2,
            });
        }
    }
}

pub(super) fn hash_subgame_effect(hash: &mut CanonicalHasher, effect: &crate::EffectSpec) -> bool {
    match effect {
        crate::EffectSpec::PlaySubgame {
            definition,
            aftermath,
        } => {
            hash.tag(crate::semantic_tag::procedures::EFFECT_PLAY_SUBGAME);
            hash.tag(match definition.decks {
                crate::SubgameDeckSource::Libraries => 1,
            });
            hash.tag(match definition.result_players {
                crate::SubgameResultPlayers::Nonwinners => 1,
                crate::SubgameResultPlayers::Winners => 2,
                crate::SubgameResultPlayers::Participants => 3,
            });
            super::hash_effect_spec(hash, aftermath);
        }
        crate::EffectSpec::SelectedPlayersLoseLifeFraction { divisor, rounding } => {
            hash.tag(crate::semantic_tag::procedures::EFFECT_SELECTED_PLAYERS_LOSE_LIFE_FRACTION);
            hash.u32(u32::from(*divisor));
            hash.tag(rounding.tag());
        }
        _ => return false,
    }
    true
}

pub(super) fn hash_resolution_movement_effect(
    hash: &mut CanonicalHasher,
    effect: &crate::EffectSpec,
) -> bool {
    match effect {
        crate::EffectSpec::Primitive(crate::EffectPrimitive::MoveSource(
            crate::SourceMovement {
                object:
                    vizier_content_text::effect::SourceMovementObject::ImmediateSuccessor { origin },
                destination,
                optional,
                followup: None,
            },
        )) => {
            hash.bytes(b"effect.move-immediate-source-successor-v1");
            super::hash_region_kind(hash, *origin);
            hash_zone_move_destination(hash, *destination);
            hash.bool(*optional);
        }

        crate::EffectSpec::Primitive(crate::EffectPrimitive::MoveTarget(movement)) => {
            hash_move_target(hash, movement.destination);
            if movement.optional {
                crate::semantic_tag::hash_extended_tag(
                    hash,
                    crate::semantic_tag::objects::EFFECT_MAY_MOVE_TARGET,
                );
            }
            hash.bool(movement.exile_on_departure);
            hash.bool(movement.granted.is_some());
            if let Some(granted) = &movement.granted {
                hash.u32(granted.ordinal);
                crate::hash::hash_ability_ast(hash, &granted.ability);
            }
        }
        crate::EffectSpec::Primitive(crate::EffectPrimitive::Optional { chooser, effects }) => {
            if let (None, [effect]) = (chooser, effects.as_slice()) {
                // Keep established optional-single-effect hashes unchanged.
                hash.bytes(b"optional-effect-v1");
                super::hash_effect_spec(hash, effect);
            } else {
                hash.bytes(b"optional-sequence-v1");
                hash.bool(chooser.is_some());
                if let Some(chooser) = chooser {
                    super::hash_effect_recipient(hash, *chooser);
                }
                hash.u64(effects.len() as u64);
                for effect in effects {
                    super::hash_effect_spec(hash, effect);
                }
            }
        }
        crate::EffectSpec::Primitive(crate::EffectPrimitive::MoveSource(
            crate::SourceMovement {
                object: vizier_content_text::effect::SourceMovementObject::Source,
                optional: false,
                followup: None,
                destination,
            },
        )) => {
            hash.tag(crate::semantic_tag::objects::EFFECT_MOVE_SOURCE);
            hash_zone_move_destination(hash, *destination);
        }
        crate::EffectSpec::LibraryTop(crate::LibraryTopAction::AttachedControllerLandBranch {
            power,
            toughness,
        }) => {
            hash.bytes(b"library-top-attached-controller-land-branch-v1");
            hash.i64(*power);
            hash.i64(*toughness);
        }
        crate::EffectSpec::LibraryTop(crate::LibraryTopAction::PlotNonlandRestToHand { count }) => {
            hash.bytes(b"plot-library-top-v1");
            hash.u32(u32::from(*count));
        }
        crate::EffectSpec::LibraryTop(crate::LibraryTopAction::RevealedDraw {
            count,
            disposition,
        }) => {
            crate::semantic_tag::hash_extended_tag(
                hash,
                crate::semantic_tag::objects::EFFECT_DRAW_REVEAL_THEN_MAY_CAST,
            );
            hash.u32(u32::from(*count));
            match disposition {
                vizier_rules::RevealedDrawDisposition::MayCastWithoutManaCost => hash.tag(1),
                vizier_rules::RevealedDrawDisposition::DiscardUnlessCardTypes(mask) => {
                    hash.tag(2);
                    hash.u32(u32::from(*mask));
                }
            }
        }
        crate::EffectSpec::LibraryTop(crate::LibraryTopAction::ExileForPlay {
            count,
            duration,
        }) => {
            crate::semantic_tag::hash_extended_tag(
                hash,
                crate::semantic_tag::objects::EFFECT_EXILE_TOP_CARDS_FOR_PLAY,
            );
            hash.u32(u32::from(*count));
            vizier_rules::program_hash::hash_duration_kind(hash, duration);
        }
        crate::EffectSpec::LibraryTop(crate::LibraryTopAction::ExileForPlayIfFreerunning {
            ordinary_count,
        }) => {
            crate::semantic_tag::hash_extended_tag(
                hash,
                crate::semantic_tag::objects::EFFECT_EXILE_TOP_CARDS_FOR_PLAY_IF_FREERUNNING,
            );
            hash.u32(u32::from(*ordinary_count));
        }
        crate::EffectSpec::LibraryTop(crate::LibraryTopAction::ExileUntilNextExile) => {
            crate::semantic_tag::hash_extended_tag(
                hash,
                crate::semantic_tag::procedures::EFFECT_REPLACE_TOP_EXILE_GRANT,
            );
        }
        crate::EffectSpec::LibraryTop(crate::LibraryTopAction::ExileAndPlayDuringResolution {
            count,
        }) => {
            crate::semantic_tag::hash_extended_tag(
                hash,
                crate::semantic_tag::objects::EFFECT_EXILE_TOP_AND_PLAY_DURING_RESOLUTION,
            );
            hash.u32(u32::from(*count));
        }
        crate::EffectSpec::LibraryTop(crate::LibraryTopAction::ChooseInspectedCardToHand {
            count,
            remainder,
            choice,
        }) => {
            crate::semantic_tag::hash_extended_tag(
                hash,
                crate::semantic_tag::objects::EFFECT_CHOOSE_INSPECTED_LIBRARY_CARD_TO_HAND,
            );
            hash.u32(u32::from(*count));
            match remainder {
                Remainder::RandomBottom => hash.bool(false),
                Remainder::ChosenBottom => hash.bool(true),
                Remainder::Graveyard(()) => {
                    hash.tag(crate::semantic_tag::objects::INSPECTED_LIBRARY_REMAINDER_GRAVEYARD);
                }
            }
            super::search_selection::hash_choice(hash, choice);
        }
        crate::EffectSpec::LibraryTop(crate::LibraryTopAction::ChooseInspectedPlacement {
            card_type,
            tapped,
            fallback,
        }) => {
            crate::semantic_tag::hash_extended_tag(
                hash,
                crate::semantic_tag::objects::EFFECT_CHOOSE_INSPECTED_LIBRARY_TOP_PLACEMENT,
            );
            // The high bit distinguishes the single-offer procedure while
            // preserving the existing bottom-fallback signature.
            let keep = *fallback == vizier_content_magic::inspected_top_placement::Fallback::Keep;
            hash.tag(card_type.runtime_bit() | (u8::from(keep) << 7));
            hash.bool(*tapped);
        }
        crate::EffectSpec::LibraryTop(crate::LibraryTopAction::RandomExileAndReorder {
            look,
            count,
        }) => {
            hash.tag(crate::semantic_tag::objects::EFFECT_RANDOMLY_EXILE_TOP_CARDS);
            hash.u32(u32::from(*look));
            hash.u32(u32::from(*count));
        }
        crate::EffectSpec::LibraryTop(
            crate::LibraryTopAction::ExileFaceDownToHandAtNextEndStep,
        ) => {
            hash.tag(
                crate::semantic_tag::objects::EFFECT_EXILE_TOP_CARD_FACE_DOWN_UNTIL_NEXT_END_STEP,
            );
        }
        crate::EffectSpec::Primitive(crate::EffectPrimitive::MoveSource(
            crate::SourceMovement {
                object: vizier_content_text::effect::SourceMovementObject::Source,
                optional: false,
                destination,
                followup: Some(crate::SourceMovementFollowup::Effects(effects)),
            },
        )) => {
            hash.tag(crate::semantic_tag::objects::EFFECT_MOVE_SOURCE_THEN);
            hash_zone_move_destination(hash, *destination);
            super::hash_len(hash, effects.len());
            for effect in effects {
                super::hash_effect_spec(hash, effect);
            }
        }
        crate::EffectSpec::Primitive(crate::EffectPrimitive::CopyObject { object }) => {
            hash.bytes(b"copy-object-v1");
            hash.u32(u32::from(*object));
        }
        crate::EffectSpec::CopiedCardCastThenConvertSource => {
            hash.bytes(b"cast-copy-convert-source-v1");
        }
        crate::EffectSpec::Primitive(crate::EffectPrimitive::MoveResolutionObject {
            object: object_index,
            destination,
            entry: entry_counter,
        }) => {
            hash.tag(crate::semantic_tag::objects::EFFECT_MOVE_RESOLUTION_OBJECT);
            hash.u32(u32::from(*object_index));
            hash_zone_move_destination(hash, *destination);
            if let Some((counter, count)) = entry_counter {
                hash.bytes(b"move-resolution-entry-counter-v1");
                hash.tag(counter.tag());
                hash.u32(u32::from(*count));
            }
        }
        crate::EffectSpec::Primitive(crate::EffectPrimitive::ChangeResolutionObjectOwner {
            object: object_index,
            owner,
            required_region,
        }) => object_owner::hash(hash, *object_index, *owner, *required_region),
        _ => return false,
    }
    true
}

fn hash_move_target(hash: &mut CanonicalHasher, destination: crate::ZoneMoveDestination) {
    hash.tag(12);
    hash_zone_move_destination(hash, destination);
}

pub(crate) fn hash_effect_player(hash: &mut CanonicalHasher, player: crate::EffectPlayer) {
    hash.tag(match player {
        crate::EffectPlayer::SourceOwner => 1,
        crate::EffectPlayer::TriggerEventPlayer => 5,
        crate::EffectPlayer::AbilityController => 2,
        crate::EffectPlayer::Target => 3,
        crate::EffectPlayer::OpponentOfAbilityController => 4,
    });
}

pub(super) fn hash_source_bound_phasing(
    hash: &mut CanonicalHasher,
    recipient: crate::EffectRecipient,
    phase_in_tapped: bool,
) {
    hash.tag(crate::semantic_tag::objects::EFFECT_PHASE_OUT_UNTIL_SOURCE_LEAVES);
    super::hash_effect_recipient(hash, recipient);
    hash.bool(phase_in_tapped);
}

pub(super) fn hash_life_paid_mana_permission(
    hash: &mut CanonicalHasher,
    spec: &crate::LifePaidManaPermissionSpec,
) {
    hash.tag(79);
    hash.u32(spec.life_cost);
    super::hash_mana_kind(hash, spec.mana_kind);
    hash.u32(spec.mana_amount);
    match spec.duration.clone() {
        crate::EffectDuration::UntilEndOfTurn => hash.tag(1),
        crate::EffectDuration::UntilEndOfCombat => hash.tag(2),
        crate::EffectDuration::WhileSource => hash.tag(3),
        crate::EffectDuration::UntilNextTurn { player } => {
            hash.tag(8);
            hash.tag(match player {
                vizier_rules::DurationPlayer::EffectController => 1,
                vizier_rules::DurationPlayer::PermittedPlayer => 2,
            });
        }
        crate::EffectDuration::Permanent => hash.tag(4),
        crate::EffectDuration::WhileSourceRemainsTapped => hash.tag(5),
        crate::EffectDuration::WhileConditions(conditions) => {
            hash.tag(6);
            super::hash_len(hash, conditions.len());
            for condition in conditions {
                hash_duration_condition(hash, condition);
            }
        }
        crate::EffectDuration::UntilNextStep { player, step } => {
            hash.tag(7);
            hash_duration_player(hash, player);
            hash_duration_step(hash, step);
        }
    }
}

pub(super) fn hash_trigger_player(hash: &mut CanonicalHasher, player: crate::TriggerPlayer) {
    match player {
        crate::TriggerPlayer::AbilityController => hash.tag(1),
        crate::TriggerPlayer::OpponentOfAbilityController => hash.tag(8),
        crate::TriggerPlayer::FirstWillingOpponent => hash.tag(9),
        crate::TriggerPlayer::SubjectController => hash.tag(2),
        crate::TriggerPlayer::EventActor => hash.tag(10),
        crate::TriggerPlayer::ActivePlayer => hash.tag(3),
        crate::TriggerPlayer::AnyPlayer => hash.tag(6),
        crate::TriggerPlayer::DefendingPlayer => hash.tag(7),
        crate::TriggerPlayer::TargetOwner { target_group } => {
            hash.tag(4);
            hash.u32(u32::from(target_group));
        }
        crate::TriggerPlayer::TargetPlayer { target_group } => {
            hash.tag(5);
            hash.u32(u32::from(target_group));
        }
    }
}

pub(super) fn hash_trigger_subject(hash: &mut CanonicalHasher, subject: crate::TriggerSubject) {
    hash.tag(subject.runtime_tag());
    if let crate::TriggerSubject::ControlledCreatureSubtypeCombatDamage(subtype) = subject {
        hash.u32(subtype.index());
    }
    if let crate::TriggerSubject::MatchingDamage(watch) = subject
        && watch.fixed_tag().is_none()
    {
        hash.u32(u32::from(watch.code()));
    }
}

pub(super) fn hash_trigger_player_change(
    hash: &mut CanonicalHasher,
    effect: &crate::TriggerEffect,
) {
    hash.tag(20);
    match effect {
        crate::TriggerEffect::GainLife { player, amount } => {
            hash.tag(1);
            hash_trigger_player(hash, *player);
            hash.i64(*amount);
        }
        crate::TriggerEffect::MayGainLife { player, amount } => {
            hash.tag(13);
            hash_trigger_player(hash, *player);
            hash.i64(*amount);
        }
        crate::TriggerEffect::LoseLife { player, amount } => {
            hash.tag(11);
            hash_trigger_player(hash, *player);
            hash.i64(*amount);
        }
        crate::TriggerEffect::DamagedPlayerLosesLifeFraction { divisor, rounding } => {
            crate::semantic_tag::hash_extended_tag(
                hash,
                crate::semantic_tag::damage::EFFECT_DAMAGED_PLAYER_LOSES_LIFE_FRACTION,
            );
            hash.u32(u32::from(*divisor));
            hash.tag(rounding.tag());
        }
        crate::TriggerEffect::LoseLifeEqualToGraveyardCardTypeCount { player, card_type } => {
            hash.tag(18);
            hash_trigger_player(hash, *player);
            hash.tag(card_type.runtime_bit());
        }
        crate::TriggerEffect::GainLifeEqualToCapturedDamage { player } => {
            hash.tag(10);
            hash_trigger_player(hash, *player);
        }
        crate::TriggerEffect::CreateTokenEqualToCapturedDamage { player, token } => {
            hash.tag(23);
            hash_trigger_player(hash, *player);
            hash.bytes(b"create-token-per-captured-damage-v1");
            crate::hash::hash_token_spec(
                hash,
                &crate::ResolutionNumberExpression::Constant(1),
                token,
            );
        }
        crate::TriggerEffect::DealDamageEqualToCapturedDamage { player } => {
            hash.tag(12);
            hash_trigger_player(hash, *player);
        }
        crate::TriggerEffect::DealDamageEqualToReceivedDamageToAttachedController => hash.tag(27),
        crate::TriggerEffect::DealDamageEqualToCapturedDamageToAttachedObject => hash.tag(28),
        crate::TriggerEffect::DealDamageEqualToCapturedDamageToSubjectController => hash.tag(29),
        crate::TriggerEffect::DealDamage { player, amount } => {
            hash.tag(2);
            hash_trigger_player(hash, *player);
            hash.i64(*amount);
        }
        crate::TriggerEffect::DealDamageUnlessSourceAcquiredThisTurn { amount } => {
            hash.tag(32);
            hash.i64(*amount);
        }
        crate::TriggerEffect::AttachedObjectDealsDamageToOwner { amount } => {
            hash.tag(26);
            hash.i64(*amount);
        }
        crate::TriggerEffect::AddManaUntilEndOfPhase { color, amount } => {
            hash.tag(20);
            super::hash_mana_color(hash, *color);
            match amount {
                crate::ManaAmount::Constant(value) => {
                    hash.tag(1);
                    hash.u32(*value);
                }
                crate::ManaAmount::SourcePower => hash.tag(2),
                crate::ManaAmount::CapturedDamage => hash.tag(3),
            }
        }
        crate::TriggerEffect::AddManaUntilEndOfTurn { color, amount } => {
            hash.tag(21);
            super::hash_mana_color(hash, *color);
            match amount {
                crate::ManaAmount::Constant(value) => {
                    hash.tag(1);
                    hash.u32(*value);
                }
                crate::ManaAmount::SourcePower => hash.tag(2),
                crate::ManaAmount::CapturedDamage => hash.tag(3),
            }
        }
        crate::TriggerEffect::AddMana {
            player,
            color,
            amount,
        } => {
            hash.tag(6);
            hash_trigger_player(hash, *player);
            super::hash_mana_color(hash, *color);
            hash.u32(*amount);
        }
        crate::TriggerEffect::AddManaOfProducedKind { player, amount } => {
            hash.tag(7);
            hash_trigger_player(hash, *player);
            hash.u32(*amount);
        }
        crate::TriggerEffect::AddManaOfSourceChosenColor { player, amount } => {
            hash.tag(21);
            hash_trigger_player(hash, *player);
            hash.u32(*amount);
        }
        crate::TriggerEffect::AddManaChoosingColorUntilEndOfTurn { player, amount } => {
            hash.tag(33);
            hash_trigger_player(hash, *player);
            hash.u32(*amount);
        }
        crate::TriggerEffect::MayAddManaForSnowLand {
            color,
            normal_amount,
            snow_amount,
        } => {
            hash.tag(16);
            super::hash_mana_color(hash, *color);
            hash.u32(*normal_amount);
            hash.u32(*snow_amount);
        }
        crate::TriggerEffect::DealDamageEqualToControlledBasicLands { player, land_type } => {
            hash.tag(5);
            hash_trigger_player(hash, *player);
            super::types::hash_basic_land_type(hash, *land_type);
        }
        crate::TriggerEffect::DealDamageEqualToControlledSnowLands { player } => {
            hash.tag(17);
            hash_trigger_player(hash, *player);
        }
        crate::TriggerEffect::DealDamageEqualToActivePlayerCharacteristicCount { selector } => {
            hash.tag(10);
            super::hash_characteristic_count(hash, *selector);
        }
        crate::TriggerEffect::DealDamageEqualToUntappedLandsAtTurnStart { player } => {
            hash.tag(8);
            hash_trigger_player(hash, *player);
        }
        crate::TriggerEffect::PlayerChangeByHandSize {
            player,
            proposal,
            difference,
        } => {
            hash.tag(9);
            hash_trigger_player(hash, *player);
            super::hash_proposal_kind(hash, *proposal);
            match difference {
                crate::HandSizeDifference::HandSizeMinus(value) => {
                    hash.tag(1);
                    hash.i64(*value);
                }
                crate::HandSizeDifference::ConstantMinusHandSize(value) => {
                    hash.tag(2);
                    hash.i64(*value);
                }
            }
        }
        crate::TriggerEffect::DamageSubjectControllerEqualToToughness => hash.tag(3),
        crate::TriggerEffect::GainLifeAndDrawEqualToSubjectToughness => hash.tag(24),
        crate::TriggerEffect::PutPlusOneCounterOnSource => hash.tag(4),
        crate::TriggerEffect::PutCounterOnSubject { counter, amount } => {
            hash.tag(14);
            hash.i64(counter.runtime_tag());
            hash.u32(*amount);
        }
        crate::TriggerEffect::DoubleSubjectControllerLife => hash.tag(22),
        crate::TriggerEffect::DealDamageToHistoricalRecipients { amount } => {
            hash.tag(13);
            hash.i64(*amount);
        }
        crate::TriggerEffect::PutCounterOnPlayer { counter, amount } => {
            hash.tag(15);
            hash.i64(counter.runtime_tag());
            hash.u32(*amount);
        }
    }
}

pub(super) fn hash_resolution_payment(
    hash: &mut CanonicalHasher,
    payment: Option<&crate::ability_spec::ResolutionPaymentSpec>,
) {
    let Some(payment) = payment else {
        hash.bool(false);
        return;
    };
    hash.bool(true);
    match &payment.cost {
        crate::ResolutionPaymentCostSpec::FixedReflexive { cost, reflexive } => {
            hash.tag(22);
            super::types::hash_mana_cost(hash, cost);
            hash.u32(reflexive.ordinal);
            crate::hash::hash_ability_ast(hash, &reflexive.ability);
        }
        crate::ability_spec::ResolutionPaymentCostSpec::Fixed(cost) => {
            hash.tag(1);
            super::types::hash_mana_cost(hash, cost);
        }
        crate::ability_spec::ResolutionPaymentCostSpec::PlayerCounters {
            counter,
            minimum,
            reflexive,
        } => {
            hash.tag(22);
            hash.tag(counter.tag());
            hash.u32(u32::from(*minimum));
            hash.u32(reflexive.ordinal);
            crate::hash::hash_ability_ast(hash, &reflexive.ability);
        }
        crate::ability_spec::ResolutionPaymentCostSpec::AnyAmount => hash.tag(2),
        crate::ability_spec::ResolutionPaymentCostSpec::AnyLife { optional } => {
            hash.tag(30);
            hash.bool(*optional);
        }
        crate::ability_spec::ResolutionPaymentCostSpec::SourceCounters { counter, amount } => {
            hash.tag(8);
            hash.i64(counter.runtime_tag());
            hash_resolution_number_expression(hash, amount);
        }
        crate::ability_spec::ResolutionPaymentCostSpec::DynamicGeneric(expression) => {
            hash.tag(6);
            hash_resolution_number_expression(hash, expression);
        }
        crate::ability_spec::ResolutionPaymentCostSpec::PerSelectedPermanent {
            cost,
            selection,
        } => {
            hash.tag(if selection.excluded_keywords.is_empty() {
                3
            } else {
                11
            });
            super::types::hash_mana_cost(hash, cost);
            hash_resolution_selection(hash, selection);
        }
        crate::ability_spec::ResolutionPaymentCostSpec::PerSourceCounter { cost, counter } => {
            hash.tag(5);
            super::types::hash_mana_cost(hash, cost);
            hash.i64(counter.runtime_tag());
        }
        crate::ability_spec::ResolutionPaymentCostSpec::SourcePowerLife => hash.tag(49),
        crate::ability_spec::ResolutionPaymentCostSpec::PerSourceCounterLife {
            amount,
            counter,
        } => {
            hash.tag(15);
            hash.u32(u32::from(*amount));
            hash.i64(counter.runtime_tag());
        }
        crate::ability_spec::ResolutionPaymentCostSpec::PerSourceCounterPlacement {
            counter,
            placed_counter,
            amount,
        } => {
            hash.tag(20);
            hash.i64(counter.runtime_tag());
            hash.i64(placed_counter.runtime_tag());
            hash.u32(u32::from(*amount));
        }
        crate::ability_spec::ResolutionPaymentCostSpec::PerSourceCounterAndLife {
            cost,
            counter,
            life,
        } => {
            hash.tag(16);
            super::types::hash_mana_cost(hash, cost);
            hash.i64(counter.runtime_tag());
            hash.u32(u32::from(*life));
        }
        crate::ability_spec::ResolutionPaymentCostSpec::MoveSelectedPermanents {
            destination,
            selection,
            quantity_variable,
            minimum,
            maximum,
            exact_source_counter,
            mandatory,
        } => {
            if *mandatory {
                hash.tag(24);
            } else {
                hash.tag(
                    match (selection.excluded_keywords.is_empty(), exact_source_counter) {
                        (true, None) => 9,
                        (false, None) => 12,
                        (true, Some(_)) => 13,
                        (false, Some(_)) => 14,
                    },
                );
            }
            super::hash_option_ability_zone(hash, Some(*destination));
            hash_resolution_selection(hash, selection);
            hash.u32(u32::from(*quantity_variable));
            hash.u32(u32::from(*minimum));
            hash.u32(u32::from(*maximum));
            if let Some(counter) = exact_source_counter {
                hash.i64(counter.runtime_tag());
            }
        }
        crate::ability_spec::ResolutionPaymentCostSpec::MoveSelectedCards {
            zone,
            owner,
            object,
            count,
            destination,
        } => {
            hash.tag(28);
            super::hash_option_ability_zone(hash, Some(*zone));
            hash.tag(match owner {
                crate::TargetOwnerRelation::Any => 1,
                crate::TargetOwnerRelation::SourceController => 2,
                crate::TargetOwnerRelation::OpponentOfSourceController => 3,
            });
            hash.bool(object.is_some());
            if let Some(object) = object {
                hash_selection_predicate(hash, object);
            }
            hash.u32(u32::from(*count));
            super::hash_option_ability_zone(hash, Some(*destination));
        }
        crate::ability_spec::ResolutionPaymentCostSpec::CostList { mana, parts } => {
            hash.tag(29);
            hash.bool(mana.is_some());
            if let Some(mana) = mana {
                super::types::hash_mana_cost(hash, mana);
            }
            super::costs::hash(hash, parts);
        }
        crate::ability_spec::ResolutionPaymentCostSpec::DiscardCards { count } => {
            hash.tag(4);
            hash.u32(u32::from(*count));
        }
        crate::ability_spec::ResolutionPaymentCostSpec::MillCards { count } => {
            hash.tag(25);
            hash.u32(u32::from(*count));
        }
        crate::ability_spec::ResolutionPaymentCostSpec::FixedPlayerCounters { counter, amount } => {
            hash.tag(26);
            hash.i64(counter.runtime_tag());
            hash.u32(u32::from(*amount));
        }
        crate::ability_spec::ResolutionPaymentCostSpec::Life { amount } => {
            hash.tag(7);
            hash.u32(u32::from(*amount));
        }
        crate::ability_spec::ResolutionPaymentCostSpec::CollectEvidence {
            exile_event_card,
            minimum_mana_value,
            reflexive,
        } => collect_evidence::hash(
            hash,
            *exile_event_card,
            *minimum_mana_value,
            reflexive.as_ref(),
        ),
        crate::ability_spec::ResolutionPaymentCostSpec::AnteTopCardOfLibrary => hash.tag(10),
    }
    hash_trigger_player(hash, payment.payer);
    hash.tag(match payment.effect_on {
        crate::ResolutionPaymentOutcome::Paid => 1,
        crate::ResolutionPaymentOutcome::Declined => 2,
    });
    if payment.repetition == crate::ResolutionPaymentRepetition::ForEachLifeLost {
        hash.tag(2);
    }
    super::hash_len(hash, payment.preparation_effects.len());
    for effect in &payment.preparation_effects {
        super::hash_effect_spec(hash, effect);
    }
    super::hash_len(hash, payment.alternate_effects.len());
    for effect in &payment.alternate_effects {
        super::hash_effect_spec(hash, effect);
    }
}

pub(super) fn hash_resolution_staging(hash: &mut CanonicalHasher, value: &crate::AbilitySpec) {
    hash_resolution_payment(hash, value.resolution_payment.as_ref());
    match &value.resolution_sacrifice {
        Some(sacrifice) => {
            hash.bool(true);
            super::hash_target_spec_predicate(hash, &sacrifice.predicate);
            hash_trigger_player(hash, sacrifice.controller);
            hash.tag(match sacrifice.chooser {
                crate::ResolutionSacrificeChooser::Controller => 1,
                crate::ResolutionSacrificeChooser::OpponentChosenByAbilityController => 2,
            });
            if let Some(condition) = sacrifice.unless_opponent_counters {
                hash.tag(64);
                hash.i64(condition.counter.runtime_tag());
                hash.u32(condition.count);
            }
            hash.bool(sacrifice.exclude_source);
            if sacrifice.source_only {
                hash.tag(3);
            }
            hash.u32(u32::from(sacrifice.minimum));
            hash.tag(match sacrifice.effect_on {
                crate::ResolutionSacrificeOutcome::Sacrificed => 1,
                crate::ResolutionSacrificeOutcome::Unavailable => 2,
                crate::ResolutionSacrificeOutcome::Always => 3,
                crate::ResolutionSacrificeOutcome::Declined => 4,
                crate::ResolutionSacrificeOutcome::DeclinedOrUnavailable => 5,
            });
        }
        None => hash.bool(false),
    }
    match &value.resolution_object_choice {
        Some(choice) => {
            hash.bool(true);
            super::search_selection::hash_choice(hash, choice);
        }
        None => hash.bool(false),
    }
    super::hash_len(hash, value.resolution_objects.len());
    for object in &value.resolution_objects {
        match object {
            crate::ResolutionObjectSpec::Source => hash.tag(1),
            crate::ResolutionObjectSpec::TargetGroup(group) => {
                hash.tag(2);
                hash.u32(u32::from(*group));
            }
        }
    }
    super::hash_len(hash, value.resolution_mana_spend_restrictions.len());
    super::dynamic_mana_restrictions::hash(hash, &value.resolution_mana_spend_restrictions);
}

pub(super) fn hash_resolution_number_expression(
    hash: &mut CanonicalHasher,
    expression: &crate::ResolutionNumberExpressionSpec,
) {
    match expression {
        crate::ResolutionNumberExpressionSpec::ControllerDevotion { color } => {
            hash.tag(11);
            hash.tag(color.runtime_bit());
        }
        crate::ResolutionNumberExpressionSpec::SourcePower => hash.tag(10),
        crate::ResolutionNumberExpressionSpec::OpponentsDamageThisTurn => hash.tag(9),
        crate::ResolutionNumberExpressionSpec::AnnouncedSpellX => hash.tag(12),
        crate::ResolutionNumberExpressionSpec::Constant(value) => {
            hash.tag(1);
            hash.i64(*value);
        }
        crate::ResolutionNumberExpressionSpec::ActivationVariable { variable } => {
            hash.tag(4);
            hash.u32(u32::from(*variable));
        }
        crate::ResolutionNumberExpressionSpec::SourceCharacteristicCount { count } => {
            hash.tag(7);
            hash.i64(count.runtime_tag());
        }
        crate::ResolutionNumberExpressionSpec::SourceCounterCount { counter } => {
            hash.tag(5);
            hash.i64(counter.runtime_tag());
        }
        crate::ResolutionNumberExpressionSpec::ResolutionVariable { variable } => {
            hash.tag(6);
            hash.u32(u32::from(*variable));
        }
        crate::ResolutionNumberExpressionSpec::EmergeSacrificeToughness {
            object_index,
            otherwise,
        } => {
            hash.tag(8);
            hash.u32(u32::from(*object_index));
            hash.i64(*otherwise);
        }
        crate::ResolutionNumberExpressionSpec::ObjectManaValue { object_index } => {
            hash.tag(2);
            hash.u32(u32::from(*object_index));
        }
        crate::ResolutionNumberExpressionSpec::SubtractFloorZero {
            minuend,
            subtrahend,
        } => {
            hash.tag(3);
            hash_resolution_number_expression(hash, minuend);
            hash_resolution_number_expression(hash, subtrahend);
        }
    }
}

pub(super) fn hash_source_tap_condition(
    hash: &mut CanonicalHasher,
    condition: crate::SourceTapCondition,
) {
    hash.tag(match condition {
        crate::SourceTapCondition::Any => 1,
        crate::SourceTapCondition::Tapped => 2,
        crate::SourceTapCondition::Untapped => 3,
    });
}

pub(super) fn hash_combat_effect(hash: &mut CanonicalHasher, effect: &crate::EffectSpec) -> bool {
    if let crate::EffectSpec::ApplyCapturedRules(procedure) = effect {
        hash_procedure(hash, procedure);
        return true;
    }
    if let crate::EffectSpec::CreateRuleEffect {
        rule,
        recipient,
        duration,
    } = effect
    {
        // Preserve the published hashes of the two migrated declarations.
        let implicit_end_of_turn = *rule == vizier_rules::CapturedRuleKind::AttackIfAble
            && *duration == crate::EffectDuration::UntilEndOfTurn;
        if *rule == vizier_rules::CapturedRuleKind::CantBlockSource {
            crate::semantic_tag::hash_extended_tag(
                hash,
                crate::semantic_tag::objects::EFFECT_CREATE_SOURCE_BLOCKING_PROHIBITION,
            );
        } else if matches!(
            rule,
            vizier_rules::CapturedRuleKind::Goad | vizier_rules::CapturedRuleKind::Detain
        ) {
            crate::semantic_tag::hash_extended_tag(
                hash,
                if *rule == vizier_rules::CapturedRuleKind::Detain {
                    crate::semantic_tag::objects::EFFECT_DETAIN
                } else {
                    crate::semantic_tag::objects::EFFECT_GOAD_OBJECT
                },
            );
        } else if *rule == vizier_rules::CapturedRuleKind::LastingGoad {
            hash.bytes(b"rule-lasting-goad-v1");
        } else if *rule == vizier_rules::CapturedRuleKind::AssignsNoCombatDamage {
            hash.bytes(b"rule-assigns-no-combat-damage-v1");
        } else if *rule == vizier_rules::CapturedRuleKind::CantRegenerate {
            hash.bytes(b"rule-cant-regenerate-v1");
        } else if *rule == vizier_rules::CapturedRuleKind::PlayerLifeTotalLocked {
            hash.bytes(b"rule-player-life-total-locked-v1");
        } else if *rule == vizier_rules::CapturedRuleKind::PlayerProtectionFromEverything {
            hash.bytes(b"rule-player-protection-from-everything-v1");
        } else if *rule == vizier_rules::CapturedRuleKind::CastSpellsAsThoughFlash {
            hash.bytes(b"rule-cast-spells-as-though-flash-v1");
        } else if *rule == vizier_rules::CapturedRuleKind::MustBeBlockedIfAble {
            hash.bytes(b"rule-must-be-blocked-if-able-v1");
        } else if *rule == vizier_rules::CapturedRuleKind::MustBeBlockedByAllAble {
            hash.bytes(b"rule-must-be-blocked-by-all-able-v1");
        } else if *rule == vizier_rules::CapturedRuleKind::BlockIfAble {
            hash.bytes(b"rule-block-if-able-v1");
        } else if *rule == vizier_rules::CapturedRuleKind::ExileDyingCreatures {
            hash.bytes(b"rule-exile-dying-creatures-v1");
        } else if *rule == vizier_rules::CapturedRuleKind::ExileDyingOpposingCreatures {
            hash.bytes(b"rule-exile-dying-opposing-creatures-v1");
        } else if *rule
            == vizier_rules::CapturedRuleKind::ExilePermanentsDamagedBySourceInsteadOfDying
        {
            hash.bytes(b"rule-exile-damaged-permanents-v1");
        } else if *rule == vizier_rules::CapturedRuleKind::ExileControlledPermanentsUntilEndStep {
            hash.bytes(b"rule-exile-controlled-permanents-until-end-step-v1");
        } else if *rule == vizier_rules::CapturedRuleKind::ExileOwnedCardsInsteadOfGraveyard {
            hash.bytes(b"rule-exile-owned-cards-v1");
        } else if *rule == vizier_rules::CapturedRuleKind::PlaneswalkByDieIsChaos {
            hash.bytes(b"rule-planeswalk-by-die-is-chaos-v1");
        } else if *rule == vizier_rules::CapturedRuleKind::BlankPlanarRollsAreChaos {
            hash.bytes(b"rule-blank-planar-rolls-are-chaos-v1");
        } else if *rule == vizier_rules::CapturedRuleKind::ControlOpposingBlockers {
            hash.bytes(b"rule-control-opposing-blockers-v1");
        } else {
            hash.tag(match rule {
            vizier_rules::CapturedRuleKind::AttackIfAble if implicit_end_of_turn => 61,
            vizier_rules::CapturedRuleKind::AttackIfAble => {
                crate::semantic_tag::objects::EFFECT_CREATE_RULE_EFFECT
            }
            vizier_rules::CapturedRuleKind::CantBlock => {
                crate::semantic_tag::objects::EFFECT_CREATE_BLOCKING_PROHIBITION
            }
            vizier_rules::CapturedRuleKind::CantRegenerateDamagedBySource => {
                crate::semantic_tag::damage::EFFECT_CREATE_DAMAGE_HISTORY_REGENERATION_PROHIBITION
            }
            vizier_rules::CapturedRuleKind::CantPreventOrRedirectDamageToObject => {
                crate::semantic_tag::damage::EFFECT_CANT_PREVENT_OR_REDIRECT_DAMAGE_TO_OBJECT
            }
            vizier_rules::CapturedRuleKind::ExileDamagedBySourceInsteadOfDying => {
                crate::semantic_tag::damage::EFFECT_EXILE_DAMAGED_BY_SOURCE_INSTEAD_OF_DYING
            }
            vizier_rules::CapturedRuleKind::RememberLinkedExilePayment => {
                crate::semantic_tag::objects::EFFECT_REMEMBER_LINKED_EXILE_PAYMENT
            }
            vizier_rules::CapturedRuleKind::RestoreLinkedExilePayment => {
                crate::semantic_tag::objects::EFFECT_RESTORE_LINKED_EXILE_PAYMENT
            }
            vizier_rules::CapturedRuleKind::ControlBlockers => {
                crate::semantic_tag::objects::EFFECT_CREATE_BLOCKER_CONTROL
            }
            vizier_rules::CapturedRuleKind::CantAttack => {
                crate::semantic_tag::objects::EFFECT_CREATE_ATTACK_PROHIBITION
            }
            vizier_rules::CapturedRuleKind::AssignsNoCombatDamage | vizier_rules::CapturedRuleKind::CantRegenerate | vizier_rules::CapturedRuleKind::PlayerLifeTotalLocked | vizier_rules::CapturedRuleKind::PlayerProtectionFromEverything | vizier_rules::CapturedRuleKind::CastSpellsAsThoughFlash | vizier_rules::CapturedRuleKind::CantBlockSource | vizier_rules::CapturedRuleKind::Goad | vizier_rules::CapturedRuleKind::Detain | vizier_rules::CapturedRuleKind::MustBeBlockedIfAble | vizier_rules::CapturedRuleKind::MustBeBlockedByAllAble | vizier_rules::CapturedRuleKind::BlockIfAble | vizier_rules::CapturedRuleKind::ExileDyingCreatures | vizier_rules::CapturedRuleKind::ExileDyingOpposingCreatures | vizier_rules::CapturedRuleKind::ExilePermanentsDamagedBySourceInsteadOfDying | vizier_rules::CapturedRuleKind::ExileControlledPermanentsUntilEndStep | vizier_rules::CapturedRuleKind::ExileOwnedCardsInsteadOfGraveyard | vizier_rules::CapturedRuleKind::LastingGoad | vizier_rules::CapturedRuleKind::PlaneswalkByDieIsChaos | vizier_rules::CapturedRuleKind::BlankPlanarRollsAreChaos | vizier_rules::CapturedRuleKind::ControlOpposingBlockers => unreachable!("handled above"),
        });
        }
        super::hash_effect_recipient(hash, *recipient);
        if !implicit_end_of_turn {
            super::hash_effect_duration(hash, Some(duration.clone()));
        }
        return true;
    }
    if let crate::EffectSpec::OptionalUnblockedDamage { amount, subject } = effect {
        hash.tag(0);
        hash.tag(3);
        match amount {
            crate::UnblockedDamageAmount::Fixed(value) => {
                hash.tag(1);
                hash.i64(*value);
            }
            crate::UnblockedDamageAmount::PowerPlus(value) => {
                hash.tag(2);
                hash.i64(*value);
            }
        }
        super::hash_effect_recipient(hash, *subject);
        return true;
    }
    let tag = match effect {
        crate::EffectSpec::ReassignCombatBlocks {
            exchange_attackers: false,
        } => crate::semantic_tag::combat::EFFECT_REASSIGN_DEFENDING_BLOCKER,
        crate::EffectSpec::ReassignCombatBlocks {
            exchange_attackers: true,
        } => crate::semantic_tag::combat::EFFECT_REASSIGN_BLOCKS_BETWEEN_ATTACKERS,
        crate::EffectSpec::ForceBlockAllAttackers => {
            crate::semantic_tag::combat::EFFECT_FORCE_BLOCK_ALL_ATTACKERS
        }
        _ => return false,
    };
    hash.tag(tag);
    true
}

pub(super) fn hash_object_action_effect(
    hash: &mut CanonicalHasher,
    effect: &crate::EffectSpec,
) -> bool {
    match effect {
        crate::EffectSpec::Regenerate { recipient, rider } => {
            hash.tag(21);
            super::hash_effect_recipient(hash, *recipient);
            if let Some(rider) = rider {
                hash.bytes(b"regeneration-shield-rider-v1");
                hash.u32(rider.ordinal);
                crate::hash::hash_ability_ast(hash, &rider.ability);
            }
        }
        crate::EffectSpec::DestroyObject {
            recipient,
            regeneration_allowed,
        } => {
            hash.tag(crate::semantic_tag::objects::EFFECT_DESTROY_OBJECT);
            super::hash_effect_recipient(hash, *recipient);
            hash.bool(*regeneration_allowed);
        }
        crate::EffectSpec::DestroyRelatedObjects {
            selector,
            regeneration_allowed,
        } => {
            hash.tag(crate::semantic_tag::objects::EFFECT_DESTROY_RELATED_OBJECTS);
            hash_related_object_set_selector(hash, selector);
            hash.bool(*regeneration_allowed);
        }
        crate::EffectSpec::RelocateTokensCreatedBySource => {
            hash.tag(crate::semantic_tag::objects::EFFECT_EXILE_TOKENS_CREATED_BY_SOURCE);
        }
        crate::EffectSpec::ForceSourceToBeSacrificed => {
            hash.tag(crate::semantic_tag::objects::EFFECT_SACRIFICE_SOURCE);
        }
        crate::EffectSpec::RelatedObjectsGainKeyword { keyword, selector } => {
            hash.tag(crate::semantic_tag::objects::EFFECT_GRANT_KEYWORD_TO_RELATED_OBJECTS);
            hash_related_object_set_selector(hash, selector);
            hash.i64(keyword.runtime_tag());
        }
        crate::EffectSpec::ModifyRelatedObjects { counter, selector } => {
            hash.extended_tag(crate::semantic_tag::objects::EFFECT_MODIFY_RELATED_OBJECTS);
            hash_related_object_set_selector(hash, selector);
            hash.i64(counter.runtime_tag());
        }
        crate::EffectSpec::AcquireControlOfRelatedObjects {
            controller,
            selector,
        } => {
            crate::semantic_tag::hash_extended_tag(
                hash,
                crate::semantic_tag::objects::EFFECT_SET_CONTROLLER_RELATED_OBJECTS,
            );
            hash_related_object_set_selector(hash, selector);
            hash_effect_player(hash, *controller);
        }
        crate::EffectSpec::SacrificeObjectSet {
            selector,
            count: None,
            otherwise,
        } if otherwise.is_empty() => {
            hash.tag(crate::semantic_tag::objects::EFFECT_SACRIFICE_OBJECT_SET);
            hash_object_set_selector(hash, selector);
        }
        // A counted or fallback-bearing sacrifice carries its own tag so the
        // plain whole-set form keeps its established bytes.
        crate::EffectSpec::SacrificeObjectSet {
            selector,
            count,
            otherwise,
        } => {
            hash.tag(crate::semantic_tag::objects::EFFECT_SACRIFICE_OBJECT_SET_OR_EFFECTS);
            hash_object_set_selector(hash, selector);
            hash.u32(count.map_or(0, u32::from));
            hash.u32(u32::try_from(otherwise.len()).expect("bounded fallback effects"));
            for effect in otherwise {
                super::hash_effect_spec(hash, effect);
            }
        }
        crate::EffectSpec::Primitive(crate::EffectPrimitive::PlaceCountersOnSet {
            counter,
            amount,
            selection,
        }) => {
            if let Some(keyword) = selection.required_keyword {
                crate::semantic_tag::hash_extended_tag(
                    hash,
                    crate::semantic_tag::objects::EFFECT_PLACE_COUNTERS_ON_KEYWORD_SET,
                );
                hash.i64(keyword.runtime_tag());
            } else {
                hash.tag(255);
                hash.u32(0x90303);
            }
            hash.i64(counter.runtime_tag());
            hash.i64(*amount);
            hash_object_set_selector(hash, &selection.selector);
            if selection.explicit_simultaneous {
                hash.bytes(b"simultaneous-counter-set-v1");
            }
        }
        crate::EffectSpec::Primitive(crate::EffectPrimitive::MoveObjectSet {
            choice: vizier_content_text::effect::ObjectSetChoice::Top(count),
            selection,
            destination,
        }) => {
            crate::semantic_tag::hash_extended_tag(
                hash,
                crate::semantic_tag::procedures::EFFECT_MOVE_REGION_TOP,
            );
            hash.u32(u32::from(*count));
            hash_object_set_selector(hash, &selection.selector);
            match selection.object_owner {
                Some(owner) => {
                    hash.tag(1);
                    super::hash_effect_recipient(hash, owner);
                }
                None => hash.tag(0),
            }
            hash_move_target(hash, *destination);
        }
        crate::EffectSpec::Primitive(crate::EffectPrimitive::MoveObjectSet {
            choice: vizier_content_text::effect::ObjectSetChoice::One,
            selection,
            destination,
        }) => {
            chosen_movement::hash(hash, selection, *destination);
        }
        crate::EffectSpec::Primitive(crate::EffectPrimitive::MoveObjectSet {
            choice: vizier_content_text::effect::ObjectSetChoice::All,
            selection:
                crate::MagicMovementSetSelection {
                    selector,
                    object_owner,
                },
            destination,
        }) => {
            hash.tag(crate::semantic_tag::objects::EFFECT_MOVE_OBJECT_SET);
            hash_object_set_selector(hash, selector);
            match object_owner {
                Some(owner) => {
                    hash.tag(1);
                    super::hash_effect_recipient(hash, *owner);
                }
                None => hash.tag(0),
            }
            hash_move_target(hash, *destination);
        }
        crate::EffectSpec::Primitive(crate::EffectPrimitive::ShuffleRegion {
            region: crate::MagicLibraryRegion { player },
        }) => {
            hash.tag(crate::semantic_tag::objects::EFFECT_SHUFFLE_LIBRARY);
            hash_effect_player(hash, *player);
        }
        crate::EffectSpec::MoveTargetGroupToRegionInChosenOrder {
            target_group,
            player,
            destination,
        } => {
            hash.tag(crate::semantic_tag::objects::EFFECT_MOVE_TARGET_GROUP_IN_CHOSEN_ORDER);
            hash.u32(u32::from(*target_group));
            hash_effect_player(hash, *player);
            hash_move_target(hash, *destination);
        }
        crate::EffectSpec::MayAttachObject {
            player,
            source,
            selector,
        } => {
            hash.tag(crate::semantic_tag::objects::EFFECT_MAY_ATTACH_OBJECT);
            hash_trigger_player(hash, *player);
            super::hash_effect_recipient(hash, *source);
            hash_object_set_selector(hash, selector);
        }
        crate::EffectSpec::SetChosenObjectsTapped {
            tapped,
            selector,
            combat_roles,
            restrict_next_untap,
        } => {
            if combat_roles.is_empty() && !restrict_next_untap {
                if let Some(selector) = selector {
                    hash.tag(102);
                    hash_object_set_selector(hash, selector);
                } else {
                    hash.tag(100);
                }
                hash.bool(tapped.expect("ordinary object-set tap state"));
                return true;
            }
            hash.bytes(b"combat-object-set-tap-state-v1");
            hash.bool(tapped.is_some());
            if let Some(tapped) = tapped {
                hash.bool(*tapped);
            }
            hash.bool(*restrict_next_untap);
            hash.u32(u32::try_from(combat_roles.len()).expect("bounded combat roles"));
            for role in combat_roles {
                hash.bool(*role == crate::CombatParticipationRole::Attacker);
            }
            if let Some(selector) = selector {
                hash.tag(102);
                hash_object_set_selector(hash, selector);
            }
        }
        crate::EffectSpec::SetObjectTappedIfDamageDealtToTarget { tapped } => {
            hash.tag(101);
            hash.bool(*tapped);
        }
        _ => return false,
    }
    true
}

fn hash_object_set_destroy(
    hash: &mut CanonicalHasher,
    selector: &crate::ObjectSetSelector,
    conditions: &[crate::EffectCondition],
    regeneration_allowed: bool,
) {
    hash_object_set_selector(hash, selector);
    hash.u32(u32::try_from(conditions.len()).expect("bounded condition count"));
    for condition in conditions {
        hash_effect_condition(hash, condition);
    }
    hash.bool(regeneration_allowed);
}

pub(super) fn hash_choice_destruction(
    hash: &mut CanonicalHasher,
    selector: &crate::ObjectSetSelector,
    extremum: Option<crate::ObjectSetExtremum>,
    regeneration_allowed: bool,
    optional: bool,
) {
    hash.tag(88);
    hash_object_set_selector(hash, selector);
    hash.tag(match extremum {
        None => 0,
        Some(crate::ObjectSetExtremum::LeastPower) => 1,
    });
    hash.bool(regeneration_allowed);
    hash.bool(optional);
}

pub(super) fn hash_destruction_effect(hash: &mut CanonicalHasher, effect: &crate::EffectSpec) {
    match effect {
        crate::EffectSpec::ChooseAndDestroyOneObject {
            selector,
            extremum,
            regeneration_allowed,
            optional,
        } => hash_choice_destruction(hash, selector, *extremum, *regeneration_allowed, *optional),
        crate::EffectSpec::DestroyAll {
            selector,
            regeneration_allowed,
        } => {
            hash.tag(if *regeneration_allowed { 11 } else { 32 });
            super::hash_permanent_selector(hash, selector);
        }
        _ => unreachable!("destruction effects are dispatched by the caller"),
    }
}

pub(super) fn hash_related_object_set_selector(
    hash: &mut CanonicalHasher,
    selector: &crate::RelatedObjectSetSelector,
) {
    related_objects::hash_selector(hash, selector);
}

pub(crate) fn hash_object_set_selector(
    hash: &mut CanonicalHasher,
    selector: &crate::ObjectSetSelector,
) {
    super::hash_region_kind(hash, selector.region);
    if let Some(owner) = selector.region_owner {
        hash.tag(crate::semantic_tag::objects::OBJECT_SET_REGION_OWNER);
        hash_effect_player(hash, owner);
    }
    super::hash_permanent_types(hash, &selector.permanent_types);
    match selector.controller {
        Some(recipient) => {
            hash.tag(1);
            super::hash_effect_recipient(hash, recipient);
        }
        None => hash.tag(0),
    }
    if let Some(owner) = selector.owner {
        hash.tag(crate::semantic_tag::objects::OBJECT_SET_OWNER);
        hash_effect_player(hash, owner);
    }
    hash.u32(
        u32::try_from(selector.required_subtypes.len()).expect("bounded required subtype count"),
    );
    for subtype in &selector.required_subtypes {
        hash.bytes(subtype.as_bytes());
    }
    hash.u32(
        u32::try_from(selector.excluded_subtypes.len()).expect("bounded excluded subtype count"),
    );
    for subtype in &selector.excluded_subtypes {
        hash.bytes(subtype.as_bytes());
    }
    if !selector.excluded_keywords.is_empty() {
        hash.tag(crate::semantic_tag::objects::OBJECT_SET_EXCLUDED_KEYWORDS);
        hash.u32(
            u32::try_from(selector.excluded_keywords.len())
                .expect("bounded excluded keyword count"),
        );
        for keyword in &selector.excluded_keywords {
            hash.i64(keyword.runtime_tag());
        }
    }
    if selector.nontoken {
        hash.tag(crate::semantic_tag::objects::OBJECT_SET_NONTOKEN);
    }
    if let Some(tapped) = selector.tapped {
        hash.tag(crate::semantic_tag::objects::OBJECT_SET_TAPPED);
        hash.bool(tapped);
    }
    if let Some(expansion) = selector.original_expansion {
        hash.tag(crate::semantic_tag::objects::OBJECT_SET_ORIGINAL_EXPANSION);
        hash.u64(expansion.raw());
    }
    if selector.exclude_source {
        hash.tag(crate::semantic_tag::objects::OBJECT_SET_EXCLUDE_SOURCE);
    }
    if let Some(color) = selector.color {
        hash.tag(crate::semantic_tag::objects::OBJECT_SET_COLOR);
        if selector.color_negated {
            hash.tag(crate::semantic_tag::objects::OBJECT_SET_COLOR_NEGATED);
        }
        match color {
            crate::PermanentSetColor::Constant(color) => {
                hash.tag(1);
                super::hash_mana_color(hash, color);
            }
            crate::PermanentSetColor::SourceChosenColor { slot } => {
                hash.tag(2);
                hash.u32(u32::from(slot));
            }
            crate::PermanentSetColor::AnyOfTwo(first, second) => {
                hash.tag(3);
                super::hash_mana_color(hash, first);
                super::hash_mana_color(hash, second);
            }
        }
    }
}

include!("hash_effect_condition.rs");

pub(super) fn hash_lich_effect(hash: &mut CanonicalHasher, effect: &crate::EffectSpec) -> bool {
    use crate::EffectSpec;
    hash.tag(match effect {
        EffectSpec::EntersLoseControllerLifeTotal => {
            crate::semantic_tag::players::EFFECT_ENTERS_LOSE_CONTROLLER_LIFE_TOTAL
        }
        EffectSpec::PlayerLosesGame {
            recipient: crate::EffectRecipient::AbilityController,
        } => crate::semantic_tag::players::EFFECT_CONTROLLER_LOSES_GAME,
        EffectSpec::PlayerLosesGame {
            recipient: crate::EffectRecipient::Target,
        } => crate::semantic_tag::players::EFFECT_TARGET_PLAYER_LOSES_GAME,
        EffectSpec::ControllerSacrificesNontokenPermanentsOrLoses => {
            crate::semantic_tag::players::EFFECT_CONTROLLER_SACRIFICES_NONTOKEN_PERMANENTS_OR_LOSES
        }
        EffectSpec::StaticCantLoseForLifeTotal => {
            crate::semantic_tag::continuous::EFFECT_STATIC_CANT_LOSE_FOR_LIFE_TOTAL
        }
        EffectSpec::StaticReplaceLifeGainWithDraw => {
            crate::semantic_tag::continuous::EFFECT_STATIC_REPLACE_LIFE_GAIN_WITH_DRAW
        }
        _ => return false,
    });
    true
}

include!("hash_keyword_animation_effect.rs");

include!("hash_resolution_selection.rs");
include!("hash_program_captured_procedure.rs");
