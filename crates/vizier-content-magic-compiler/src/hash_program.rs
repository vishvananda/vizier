#[path = "hash_program_cost.rs"]
pub(super) mod costs;
#[path = "hash_program_dynamic_mana_restrictions.rs"]
mod dynamic_mana_restrictions;
#[path = "hash_program_modes.rs"]
mod modes;
use super::target_spec::hash_target_spec_predicate;
use super::{CanonicalHasher, hash_len};
use super::{hash_mana_color, hash_option_ability_zone};
use crate::EffectSpec;
use crate::EffectSpec::CounterTargetUnlessControllerPays as CounterPayment;
use crate::compiler_counter;
use crate::semantic_tag::continuous::{
    BASE_POWER_TOUGHNESS_RECIPIENT_MANA_VALUE,
    EFFECT_CAN_ATTACK_AS_THOUGH_NO_DEFENDER_UNTIL_END_OF_TURN,
    EFFECT_CANT_BE_BLOCKED_BY_WALLS_UNTIL_END_OF_TURN, EFFECT_CHANGE_CARD_TYPES,
    EFFECT_GRANT_RAMPAGE,
};
use crate::semantic_tag::mana::{
    EFFECT_FORCED_LAND_MANA_TRANSFER, EFFECT_SACRIFICE_MANA_VALUE_ANY_COMBINATION,
    EFFECT_SACRIFICE_MANA_VALUE_CHOSEN_COLOR,
};
use crate::semantic_tag::objects::{
    EFFECT_CHOOSE_STORED_INTEGER, EFFECT_ENTERS_CHOOSE_STORED_INTEGER,
    EFFECT_ENTERS_PAY_LIFE_AND_STORE,
};
use crate::semantic_tag::procedures::{
    EFFECT_EXILE_TARGET_LINKED_TO_SOURCE, EFFECT_REVEAL_HAND_AND_DISCARD_RANDOM_CREATURE,
};
use crate::semantic_tag::turns::{
    EFFECT_CREATE_DELAYED_CONTROLLER_CHANGE_TRIGGER, EFFECT_CREATE_DELAYED_SPELL_CAST_TRIGGER,
    EFFECT_CREATE_DELAYED_TRIGGER, EFFECT_CREATE_DELAYED_ZONE_CHANGE_OR_UNTAP_TRIGGER,
    EFFECT_CREATE_DELAYED_ZONE_CHANGE_TRIGGER, EFFECT_PREVENT_COMBAT_DAMAGE_TO_AND_BY,
    EFFECT_SET_BASE_POWER, EFFECT_SET_BASE_POWER_TOUGHNESS,
    EFFECT_SET_BASE_TOUGHNESS_TO_TARGET_POWER,
};
#[path = "hash_program_combat.rs"]
mod combat;
#[path = "hash_program_creation_attachment.rs"]
mod creation_attachment;
#[path = "hash_program_damage_redirection.rs"]
mod damage_redirection;
#[path = "hash_program_entry_tapped.rs"]
mod entry_tapped;
#[path = "hash_program_search_selection.rs"]
mod search_selection;
#[path = "hash_program_source_counter.rs"]
mod source_counter;
use source_counter::hash_source_counter_effect;
#[path = "hash_program_special.rs"]
mod special;
pub(crate) use special::{hash_effect_player, hash_object_set_selector};
#[path = "hash_program_trigger_condition.rs"]
mod trigger_condition;
#[path = "hash_program_trigger_observation.rs"]
mod trigger_observation;
pub(super) use special::hash_zone_move_destination;
#[path = "hash_static_damage.rs"]
mod static_damage;
#[path = "hash_static_selector.rs"]
mod static_selector;
#[path = "hash_program_types.rs"]
pub(crate) mod types;
pub(crate) use special::hash_effect_condition;
use static_selector::hash_selected_permanent_effects;
pub(crate) use static_selector::hash_static_selector;
pub(super) use types::hash_permanent_types;
use types::{hash_basic_land_type, hash_mana_cost, hash_mana_kind, hash_permanent_type};
use vizier_content_magic::program_hash::{
    hash_duration_condition, hash_duration_player, hash_duration_step, hash_proposal_kind,
    hash_region_kind, hash_schedule_boundary_kind,
};
pub(super) use vizier_content_magic::program_hash::{hash_number, hash_programs};

fn hash_target_count_binding(hash: &mut CanonicalHasher, binding: crate::TargetCountBinding) {
    match binding {
        crate::TargetCountBinding::Fixed => {}
        crate::TargetCountBinding::ExactlyChosenX => hash.bytes(b"target-count-equals-x-v1"),
        crate::TargetCountBinding::UpToSourceCounters(counter) => {
            hash.bytes(b"source-counter-target-maximum-v1");
            hash.i64(counter.runtime_tag());
        }
    }
}

pub(super) fn hash_ability_spec(hash: &mut CanonicalHasher, value: &crate::AbilitySpec) {
    types::hash_ability_kind(hash, value.kind);
    hash_len(hash, value.active_zones.len());
    for zone in &value.active_zones {
        hash_option_ability_zone(hash, Some(*zone));
    }
    special::hash_activation_spec(hash, value.activation.as_ref());
    costs::hash(hash, &value.additional_costs);
    types::hash_optional_mana_kind_set(hash, value.variable_mana_requirement);
    if let Some(kind) = value.variable_mana_life_gain_bound {
        hash.tag(2);
        types::hash_mana_kind(hash, kind);
    }
    hash.tag(match value.variable_maximum {
        None => 0,
        Some(crate::VariableMaximum::ControlledSnowLands) => 1,
        Some(crate::VariableMaximum::GreatestControlledToughness) => 2,
        Some(crate::VariableMaximum::PlayersInGame) => 3,
    });
    hash_len(hash, value.targets.len());
    for target in &value.targets {
        hash.u32(u32::from(target.minimum));
        hash.u32(u32::from(target.maximum));
        hash_target_count_binding(hash, target.count_binding);
        hash_target_spec_predicate(hash, &target.predicate);
        hash.bool(target.distinct);
        hash.tag(match target.chooser {
            crate::TargetChooser::AbilityController => 1,
            crate::TargetChooser::AbilityControllerForEachOpponent => 3,
            crate::TargetChooser::AbilityControllerForEachPlayer => 4,
            crate::TargetChooser::OpponentChosenByAbilityController => 2,
            crate::TargetChooser::EventPlayer => 5,
            crate::TargetChooser::EventObjectController => 6,
            crate::TargetChooser::DefendingPlayer => 7,
            crate::TargetChooser::Random => 8,
            crate::TargetChooser::ControllerOfFirstTarget => 9,
        });
    }
    modes::hash_choice(hash, value.mode_choice.as_ref());
    if let Some(trigger) = &value.trigger {
        hash.bool(true);
        trigger.event.hash_into(hash);
        hash_len(hash, trigger.additional_events.len());
        for event in &trigger.additional_events {
            event.hash_into(hash);
        }
        hash.tag(trigger.step.map_or(0, crate::TriggerStep::tag));
        special::hash_source_tap_condition(hash, trigger.source_tap_condition);
        hash.tag(match trigger.activation_cost_filter {
            crate::TriggerActivationCostFilter::Any => 1,
            crate::TriggerActivationCostFilter::DoesNotTapSource => 2,
            crate::TriggerActivationCostFilter::TapsSource => 3,
        });
        hash.tag(match trigger.activation_kind_filter {
            crate::TriggerActivationKindFilter::Any => 1,
            crate::TriggerActivationKindFilter::Mana => 2,
            crate::TriggerActivationKindFilter::NonMana => 3,
            crate::TriggerActivationKindFilter::Loyalty => 4,
            crate::TriggerActivationKindFilter::Exhaust => 5,
            crate::TriggerActivationKindFilter::PowerUp => 6,
            crate::TriggerActivationKindFilter::ManaOfChosenColor => 7,
            crate::TriggerActivationKindFilter::Keyword(mask) => 32 + mask,
        });
        trigger_condition::hash(hash, trigger.intervening_condition.as_ref());
        hash_option_ability_zone(hash, trigger.from_zone);
        hash_option_ability_zone(hash, trigger.to_zone);
        hash.tag(trigger.zone_change_reason.tag());
        match &trigger.object_filter {
            Some(predicate) => {
                hash.bool(true);
                hash_target_spec_predicate(hash, predicate);
            }
            None => hash.bool(false),
        }
        hash.tag(match trigger.controller_scope {
            crate::TriggerControllerScope::Any => 1,
            crate::TriggerControllerScope::SourceController => 2,
            crate::TriggerControllerScope::AttachedController => 3,
            crate::TriggerControllerScope::OpponentOfSourceController => 4,
            crate::TriggerControllerScope::ChosenPlayer => 5,
        });
        hash.bool(trigger.exclude_source);
        special::hash_trigger_subject(hash, trigger.subject);
        // Preserve the original trigger hash traversal while sourcing the
        // semantic staging fields from their ability-level owner.
        special::hash_resolution_staging(hash, value);
        trigger_observation::hash(hash, trigger.observation_condition.as_ref());
    } else {
        hash.bool(false);
        if value.resolution_payment.is_some()
            || value.resolution_sacrifice.is_some()
            || value.resolution_object_choice.is_some()
            || !value.resolution_objects.is_empty()
        {
            hash.bytes(b"ability-resolution-staging-v1");
            special::hash_resolution_staging(hash, value);
        }
    }
    hash_len(hash, value.effects.len());
    for effect in &value.effects {
        hash_effect_spec(hash, effect);
    }
    hash_effect_duration(hash, value.duration.clone());
}

pub(crate) fn hash_effect_duration(
    hash: &mut CanonicalHasher,
    duration: Option<crate::EffectDuration>,
) {
    match duration {
        None => hash.tag(0),
        Some(crate::EffectDuration::UntilEndOfTurn) => hash.tag(1),
        Some(crate::EffectDuration::WhileSource) => hash.tag(2),
        Some(crate::EffectDuration::UntilEndOfCombat) => hash.tag(3),
        Some(crate::EffectDuration::UntilNextTurn { player }) => {
            hash.tag(8);
            hash.tag(match player {
                vizier_rules::DurationPlayer::EffectController => 1,
                vizier_rules::DurationPlayer::PermittedPlayer => 2,
            });
        }
        Some(crate::EffectDuration::Permanent) => hash.tag(4),
        Some(crate::EffectDuration::WhileSourceRemainsTapped) => hash.tag(5),
        Some(crate::EffectDuration::WhileConditions(conditions)) => {
            hash.tag(6);
            hash_len(hash, conditions.len());
            for condition in conditions {
                hash_duration_condition(hash, condition);
            }
        }
        Some(crate::EffectDuration::UntilNextStep { player, step }) => {
            hash.tag(7);
            hash_duration_player(hash, player);
            hash_duration_step(hash, step);
        }
    }
}
fn hash_player_life_or_prevention_effect(
    hash: &mut CanonicalHasher,
    effect: &crate::EffectSpec,
) -> bool {
    match effect {
        EffectSpec::Primitive(crate::EffectPrimitive::ExchangeLifeTotals {
            two_targets,
            maximum_difference,
        }) => {
            crate::semantic_tag::hash_extended_tag(
                hash,
                crate::semantic_tag::players::EFFECT_EXCHANGE_LIFE_TOTALS,
            );
            hash.bool(*two_targets);
            hash.bool(maximum_difference.is_some());
            if let Some(maximum_difference) = maximum_difference {
                hash.u64(*maximum_difference);
            }
        }
        EffectSpec::Primitive(crate::EffectPrimitive::LifeGain { amount, recipient }) => {
            special::hash_life_gain(hash, amount, *recipient);
        }
        EffectSpec::Primitive(crate::EffectPrimitive::DrainOpponentLife {
            amount,
            beneficiary,
        }) => {
            hash.bytes(b"drain-opponent-life-v1");
            hash_number(hash, Some(amount));
            hash_effect_recipient(hash, *beneficiary);
        }
        EffectSpec::LoseLife { amount, recipient } => {
            crate::semantic_tag::hash_extended_tag(
                hash,
                crate::semantic_tag::players::EFFECT_PLAYER_LIFE_LOSS,
            );
            hash_number(hash, Some(amount));
            hash_effect_recipient(hash, *recipient);
        }
        EffectSpec::ObjectValueChange {
            object,
            player,
            value,
            proposal,
            divisor,
        } => {
            // Preserve the hashes of the previously published life-gain shapes.
            if *proposal == crate::ProposalKind::LifeChange
                && *divisor == 1
                && *value != crate::ObjectNumericValue::Power
            {
                hash.tag(match value {
                    crate::ObjectNumericValue::ManaValue => {
                        crate::semantic_tag::players::EFFECT_GAIN_LIFE_EQUAL_TO_MANA_VALUE
                    }
                    crate::ObjectNumericValue::Toughness => {
                        crate::semantic_tag::players::EFFECT_GAIN_LIFE_EQUAL_TO_TOUGHNESS
                    }
                    crate::ObjectNumericValue::Power => unreachable!("handled general scalar"),
                });
            } else {
                hash.bytes(b"object-value-change-v1");
                hash.tag(match value {
                    crate::ObjectNumericValue::ManaValue => 0,
                    crate::ObjectNumericValue::Toughness => 1,
                    crate::ObjectNumericValue::Power => 2,
                });
                hash.tag(*proposal as u8);
                hash.u32(*divisor);
            }
            hash_effect_recipient(hash, *object);
            hash_effect_recipient(hash, *player);
        }
        EffectSpec::Primitive(crate::EffectPrimitive::PreventDamage {
            amount,
            subject,
            source,
            kind,
            rider,
        }) => hash_prevention_effect(hash, amount, *subject, *source, *kind, rider),
        _ => return false,
    }
    true
}
fn hash_batch_effect(hash: &mut CanonicalHasher, effect: &crate::EffectSpec) -> bool {
    match effect {
        EffectSpec::BinaryBranch {
            kind,
            success,
            failure,
        } => {
            match kind {
                crate::BinaryBranchKind::AlternativeCostPaid(cost) => {
                    hash.extended_tag(7095); // provisional; integration allocates semantic tags
                    match cost {
                        vizier_rules::AlternativeCountCost::Madness => hash.u32(1),
                    }
                }
                crate::BinaryBranchKind::Random => hash.tag(97),
                crate::BinaryBranchKind::PermanentCountParity => {
                    hash.tag(crate::semantic_tag::procedures::EFFECT_PERMANENT_COUNT_PARITY);
                }
                crate::BinaryBranchKind::RepeatingLifeStakes => {
                    hash.tag(crate::semantic_tag::procedures::EFFECT_COIN_FLIP_LIFE_STAKES);
                }
            }
            hash_len(hash, success.len());
            for effect in success {
                hash_effect_spec(hash, effect);
            }
            hash_len(hash, failure.len());
            for effect in failure {
                hash_effect_spec(hash, effect);
            }
        }
        EffectSpec::ManaProduction {
            land_type,
            controller,
            output,
            amount,
        } => {
            hash.tag(if land_type.is_some() && controller.is_none() {
                crate::semantic_tag::mana::EFFECT_MANA_PRODUCTION
            } else {
                crate::semantic_tag::mana::EFFECT_CONTROLLED_LAND_MANA_REPLACEMENT
            });
            if controller.is_some() || land_type.is_none() {
                hash.bool(land_type.is_some());
                if let Some(land_type) = land_type {
                    hash.bytes(land_type.oracle_name().as_bytes());
                }
            } else if let Some(land_type) = land_type {
                hash.bytes(land_type.oracle_name().as_bytes());
            }
            hash_mana_color(hash, *output);
            match amount {
                Some(amount) => {
                    hash.bool(true);
                    hash.u32(*amount);
                }
                None => hash.bool(false),
            }
            if controller.is_some() || land_type.is_none() {
                hash.bool(controller.is_some());
                if let Some(controller) = controller {
                    hash_effect_recipient(hash, *controller);
                }
            }
        }
        EffectSpec::ChangeCombatMembership { kind, selection } => {
            special::hash_combat_membership(hash, *kind, selection);
        }
        EffectSpec::EntersChooseValues {
            choices: crate::ability_spec::EntryChoiceSpec::Characteristics(options),
        } => {
            hash.tag(crate::semantic_tag::objects::EFFECT_ENTRY_CHARACTERISTICS_CHOICE);
            hash_len(hash, options.len());
            for option in options {
                hash.i64(option.power);
                hash.i64(option.toughness);
                hash.bool(option.add_subtype.is_some());
                if let Some(subtype) = &option.add_subtype {
                    hash.bytes(subtype.as_bytes());
                }
                hash_len(hash, option.keywords.len());
                for keyword in &option.keywords {
                    hash.i64(keyword.runtime_tag());
                }
            }
        }
        EffectSpec::Primitive(crate::EffectPrimitive::ChooseStoredInteger {
            timing: crate::StoredIntegerTiming::Entry,
            slot,
            minimum,
            maximum,
            ..
        }) => {
            hash.tag(EFFECT_ENTERS_CHOOSE_STORED_INTEGER);
            hash.u32(u32::from(*slot));
            hash.i64(*minimum);
            hash.i64(*maximum);
        }
        EffectSpec::LifePaymentOnEntry { slot, maximum } => {
            hash.tag(EFFECT_ENTERS_PAY_LIFE_AND_STORE);
            hash.u32(u32::from(*slot));
            static_helpers::hash_characteristic_count(hash, *maximum);
        }
        EffectSpec::RoomDoorChange {
            selection,
            unlock,
            recipient,
        } => {
            hash.bytes(b"room-door-change-v1");
            hash.tag(selection.tag());
            hash.bool(*unlock);
            hash_effect_recipient(hash, *recipient);
        }
        EffectSpec::AdvanceClassLevel { level } => {
            hash.bytes(b"class-level-v1");
            hash.u32(*level);
        }
        EffectSpec::Primitive(crate::EffectPrimitive::ChooseStoredInteger {
            timing: crate::StoredIntegerTiming::Resolution,
            recipient,
            slot,
            minimum,
            maximum,
            optional,
        }) => {
            hash.tag(EFFECT_CHOOSE_STORED_INTEGER);
            hash_effect_recipient(hash, *recipient);
            hash.u32(u32::from(*slot));
            hash.i64(*minimum);
            hash.i64(*maximum);
            hash.bool(*optional);
        }
        _ => return false,
    }
    true
}
include!("hash_program_phasing.rs");
include!("hash_program_common_effect.rs");
include!("hash_program_job_select.rs");
fn hash_controlled_basic_land_effect(
    hash: &mut CanonicalHasher,
    effect: &crate::EffectSpec,
) -> bool {
    let EffectSpec::ControlledBasicLandDamage {
        land_type,
        recipient,
        rounding,
    } = effect
    else {
        return false;
    };
    hash.bytes(b"damage-controlled-basic-land-count-v1");
    hash_basic_land_type(hash, *land_type);
    hash_effect_recipient(hash, *recipient);
    match rounding {
        Some(rounding) => {
            hash.bool(true);
            hash.tag(rounding.tag());
        }
        None => hash.bool(false),
    }
    true
}
fn hash_inspection(hash: &mut CanonicalHasher, subject: crate::InspectionSubject) {
    use crate::InspectionSubject;
    match subject {
        InspectionSubject::TargetObject => {
            crate::semantic_tag::hash_extended_tag(
                hash,
                crate::semantic_tag::objects::EFFECT_INSPECT_TARGET_OBJECT,
            );
        }
        InspectionSubject::TargetHand { random_card } => {
            hash.tag(60);
            hash.bool(random_card);
        }
        InspectionSubject::LibraryTop { owner, count } => {
            if owner == crate::EffectPlayer::Target {
                hash.tag(crate::semantic_tag::objects::EFFECT_INSPECT_LIBRARY_TOP);
            } else {
                crate::semantic_tag::hash_extended_tag(
                    hash,
                    crate::semantic_tag::objects::EFFECT_INSPECT_BOUND_LIBRARY_TOP,
                );
                crate::hash::hash_effect_player(hash, owner);
            }
            hash.u32(u32::from(count));
        }
    }
}

fn hash_hand_and_fraction_effect(hash: &mut CanonicalHasher, effect: &crate::EffectSpec) -> bool {
    match effect {
        EffectSpec::Inspect(subject) => hash_inspection(hash, *subject),
        EffectSpec::Primitive(crate::EffectPrimitive::ChosenDiscard {
            count,
            player,
            chooser,
        }) => {
            if matches!(count, crate::NumberExpr::Constant(1)) {
                hash.tag(52);
            } else {
                hash.tag(205);
                hash_number(hash, Some(count));
            }
            hash_effect_recipient(hash, *player);
            hash_effect_recipient(hash, *chooser);
        }
        EffectSpec::Primitive(crate::EffectPrimitive::LookAtHandAndChooseDiscard {
            count,
            player,
            chooser,
            optional,
            excluded_types,
        }) => {
            if !*optional
                && excluded_types.is_empty()
                && *player == crate::EffectRecipient::Target
                && *chooser == crate::EffectRecipient::AbilityController
            {
                // Preserve the existing required private hand-selection hash.
                hash.tag(154);
                hash_number(hash, Some(count));
                return true;
            }
            hash.tag(218);
            hash.bool(*optional);
            hash_number(hash, Some(count));
            hash_effect_recipient(hash, *player);
            hash_effect_recipient(hash, *chooser);
            hash.tag(u8::try_from(excluded_types.len()).expect("bounded excluded types"));
            for kind in excluded_types {
                hash.tag(kind.runtime_bit());
            }
        }
        EffectSpec::RevealTargetHandAndDealDamageForWhiteCards => hash.tag(157),
        EffectSpec::RepeatCoinFlipDamageUntilBothHeads => hash.tag(158),
        EffectSpec::ObjectSetZoneChange { .. } => hash_object_set_zone_change(hash, effect),
        EffectSpec::Primitive(crate::EffectPrimitive::ResourcePayment {
            resource,
            life_loss,
            optional,
            recipient,
        }) => {
            crate::semantic_tag::hash_extended_tag(
                hash,
                crate::semantic_tag::objects::EFFECT_RESOURCE_PAYMENT,
            );
            hash.tag(resource.tag());
            hash.i64(*life_loss);
            hash.bool(*optional);
            match recipient {
                crate::EffectRecipient::AbilityController => hash.bool(false),
                crate::EffectRecipient::AllPlayers => hash.bool(true),
                _ => {
                    hash.tag(2);
                    hash_effect_recipient(hash, *recipient);
                }
            }
        }
        EffectSpec::ResourceSequence(sequence) => match sequence {
            crate::ResourceSequenceKind::FractionalLoss { divisor } => {
                hash.tag(155);
                hash.u32(u32::from(*divisor));
            }
            crate::ResourceSequenceKind::OptionalDiscardThenDamage { maximum } => {
                hash.tag(156);
                hash.u32(u32::from(*maximum));
            }
            crate::ResourceSequenceKind::CoordinatedTapAndLandDestruction => {
                crate::semantic_tag::hash_extended_tag(
                    hash,
                    crate::semantic_tag::procedures::EFFECT_COORDINATED_TAP_LAND_DESTRUCTION,
                );
            }
            crate::ResourceSequenceKind::EachPlayerMayPutPermanentFromHand => hash.tag(160),
            crate::ResourceSequenceKind::OptionalTopCardAnte { life_total } => {
                hash_tagged_i64(hash, 43, i64::from(*life_total));
            }
        },
        EffectSpec::RandomHandProcedure { recipient, kind } => {
            hash.tag(EFFECT_REVEAL_HAND_AND_DISCARD_RANDOM_CREATURE);
            hash_effect_recipient(hash, *recipient);
            hash.tag(kind.tag());
        }
        _ => return false,
    }
    true
}
fn hash_residual_effect(hash: &mut CanonicalHasher, effect: &crate::EffectSpec) -> bool {
    match effect {
        EffectSpec::AuraAttachment => hash.tag(19),
        EffectSpec::TriggerPlayerChange { effect } => {
            special::hash_trigger_player_change(hash, effect);
        }
        EffectSpec::TapUntappedBasicLandsAndDealDamage { player, land_type } => {
            hash.tag(20);
            hash.tag(12);
            special::hash_trigger_player(hash, *player);
            hash_basic_land_type(hash, *land_type);
        }
        EffectSpec::EntersTapped { unless } => match unless {
            Some(vizier_content_magic::EntryTapException::AnyPlayerLifeAtMost(threshold)) => {
                entry_tapped::hash(hash, *threshold);
            }
            Some(vizier_content_magic::EntryTapException::OpponentsAtLeast(minimum)) => {
                crate::semantic_tag::hash_extended_tag(
                    hash,
                    crate::semantic_tag::objects::EFFECT_ENTERS_TAPPED_UNLESS_OPPONENTS_AT_LEAST,
                );
                hash.u32(u32::from(*minimum));
            }
            Some(vizier_content_magic::EntryTapException::ControlledPermanentThreshold(
                condition,
            )) => {
                crate::semantic_tag::hash_extended_tag(
                    hash,
                    crate::semantic_tag::objects::EFFECT_ENTERS_TAPPED_UNLESS_PERMANENT_THRESHOLD,
                );
                hash.tag(condition.card_type.runtime_bit());
                hash.bool(condition.basic_only);
                hash.bool(condition.exclude_source);
                hash.bool(condition.bound.is_minimum());
                hash.u32(u32::from(condition.bound.count()));
            }
            None => hash.tag(23),
        },
        EffectSpec::EntersChooseValues {
            choices: crate::ability_spec::EntryChoiceSpec::Values(choices),
        } => {
            if choices.as_slice() == [crate::EntryValueKind::Opponent] {
                hash.tag(87);
            } else if choices.as_slice() == [crate::EntryValueKind::BasicLandType] {
                hash.tag(86);
            } else {
                hash.tag(crate::semantic_tag::objects::EFFECT_ENTERS_CHOOSE_VALUES);
                hash_len(hash, choices.len());
                for choice in choices {
                    hash.tag(choice.tag());
                }
            }
        }
        EffectSpec::CounterOrDestroyTarget => hash.tag(24),
        EffectSpec::CreateDelayedDestroy => hash.tag(26),
        EffectSpec::CreateDelayedZoneChangeTrigger {
            event,
            subject,
            effect,
        } => {
            match event {
                crate::DelayedObjectEvent::ZoneChange { from_zone, to_zone } => {
                    hash.tag(EFFECT_CREATE_DELAYED_ZONE_CHANGE_TRIGGER);
                    hash_option_ability_zone(hash, Some(*from_zone));
                    hash_option_ability_zone(hash, Some(*to_zone));
                }
                crate::DelayedObjectEvent::ZoneChangeOrUntap { from_zone, to_zone } => {
                    hash.tag(EFFECT_CREATE_DELAYED_ZONE_CHANGE_OR_UNTAP_TRIGGER);
                    hash_option_ability_zone(hash, Some(*from_zone));
                    hash_option_ability_zone(hash, Some(*to_zone));
                }
                crate::DelayedObjectEvent::ControllerChange => {
                    hash.tag(EFFECT_CREATE_DELAYED_CONTROLLER_CHANGE_TRIGGER);
                }
                crate::DelayedObjectEvent::SpellCast {
                    controller_scope,
                    object_filter,
                } => {
                    hash.tag(EFFECT_CREATE_DELAYED_SPELL_CAST_TRIGGER);
                    hash_target_spec_predicate(hash, object_filter);
                    hash.tag(match controller_scope {
                        crate::TriggerControllerScope::Any => 1,
                        crate::TriggerControllerScope::SourceController => 2,
                        crate::TriggerControllerScope::AttachedController => 3,
                        crate::TriggerControllerScope::OpponentOfSourceController => 4,
                        crate::TriggerControllerScope::ChosenPlayer => 5,
                    });
                }
            }
            hash_effect_recipient(hash, *subject);
            hash_effect_spec(hash, effect);
        }
        EffectSpec::DelayedTrigger { event, effect } => {
            hash.tag(EFFECT_CREATE_DELAYED_TRIGGER);
            event.hash_into(hash);
            hash_effect_spec(hash, effect);
        }
        EffectSpec::MoveSourceToOwnerGraveyardAsSacrifice => hash.tag(28),
        EffectSpec::UpkeepAttachedControllerDamage { amount } => {
            hash_tagged_i64(hash, 30, *amount);
        }
        EffectSpec::ExileTargetGainLifeEqualPower => hash.tag(33),
        EffectSpec::TriggerPlayerDraw { player, count } => {
            hash.tag(35);
            special::hash_trigger_player(hash, *player);
            hash.u32(*count);
        }
        EffectSpec::PlayerMayDraw { player, count } => {
            hash.tag(156);
            special::hash_trigger_player(hash, *player);
            hash.u32(*count);
        }
        EffectSpec::AddControllerManaFromObjectManaValue {
            output,
            object_index,
            additional,
            spend_restrictions,
        } => match output {
            crate::ManaValueOutput::Fixed(color) => {
                hash_dynamic_mana(hash, *color);
                hash.u32(u32::from(*object_index));
                hash.u32(*additional);
                hash_len(hash, spend_restrictions.len());
                dynamic_mana_restrictions::hash(hash, spend_restrictions);
            }
            crate::ManaValueOutput::Combination(colors) => {
                hash.tag(EFFECT_SACRIFICE_MANA_VALUE_ANY_COMBINATION);
                hash_len(hash, colors.len());
                for color in colors {
                    hash_mana_color(hash, *color);
                }
                hash.u32(u32::from(*object_index));
            }
            crate::ManaValueOutput::ChosenColor => {
                crate::semantic_tag::hash_extended_tag(
                    hash,
                    EFFECT_SACRIFICE_MANA_VALUE_CHOSEN_COLOR,
                );
                hash.u32(u32::from(*object_index));
                hash.u32(*additional);
                dynamic_mana_restrictions::hash(hash, spend_restrictions);
            }
        },
        EffectSpec::AnteDiscardHandDrawSeven => hash.tag(40),
        EffectSpec::ResetHands { .. }
        | EffectSpec::Primitive(crate::EffectPrimitive::SearchRegion { .. }) => {
            hash_global_card_flow(hash, effect);
        }
        EffectSpec::AnteEachPlayerTopCard {
            life_total_after_ante: None,
        } => hash.tag(41),
        EffectSpec::AnteEachPlayerTopCard {
            life_total_after_ante: Some(total),
        } => hash_tagged_i64(hash, 43, *total),
        EffectSpec::AnteExchangeTargetWithLibraryTop => hash.tag(42),
        EffectSpec::EvenlyDividedDamage { amount, recipients } => {
            match recipients {
                crate::EvenlyDividedDamageRecipients::LegalTargets => hash.tag(47),
                crate::EvenlyDividedDamageRecipients::TargetControllerCreatures => {
                    hash.bytes(b"damage-target-controller-creatures-even-division-v1");
                }
            }
            hash_number(hash, Some(amount));
        }
        EffectSpec::DividedDamage { amount } => {
            hash.tag(48);
            hash_number(hash, Some(amount));
        }
        EffectSpec::UpkeepAttachedControllerDamagePreventedByPayment { amount } => {
            hash_tagged_i64(hash, 44, *amount);
        }
        EffectSpec::DamageEachPlayerUnlessPaid {
            amount,
            cost,
            alternate_cost,
        } => {
            hash_tagged_i64(hash, 45, *amount);
            hash_mana_cost(hash, cost);
            hash_mana_cost(hash, alternate_cost);
        }
        _ => return false,
    }
    true
}
fn hash_delegated_effect(hash: &mut CanonicalHasher, effect: &crate::EffectSpec) -> bool {
    crate::compiler_selected_library::hash_effect(hash, effect)
        || crate::compiler_aura_reincarnation::hash_effect(hash, effect)
        || crate::compiler_parley::hash_effect(hash, effect)
        || crate::compiler_revealed_creature::hash_effect(hash, effect)
        || crate::compiler_public_library_piles::hash_effect(hash, effect)
        || crate::compiler_bounded_player_draws::hash_effect(hash, effect)
        || crate::compiler_public_object_move::hash_effect(hash, effect)
        || crate::compiler_library_mill_walk::hash_effect(hash, effect)
        || crate::compiler_champion::hash_effect(hash, effect)
        || crate::compiler_put_attacking::hash_effect(hash, effect)
        || crate::compiler_haunt::hash_effect(hash, effect)
        || crate::compiler_token_copy_exceptions::hash_effect(hash, effect)
        || crate::compiler_soulbond::hash_effect(hash, effect)
        || crate::compiler_case::hash_effect(hash, effect)
        || crate::compiler_renown::hash_effect(hash, effect)
        || crate::compiler_monstrosity::hash_effect(hash, effect)
        || crate::compiler_airbend::hash_effect(hash, effect)
        || crate::compiler_earthbend::hash_effect(hash, effect)
        || crate::compiler_clash::hash_effect(hash, effect)
        || crate::compiler_exploit::hash_effect(hash, effect)
        || crate::compiler_explore::hash_effect(hash, effect)
        || crate::compiler_discover::hash_effect(hash, effect)
        || crate::compiler_triggers::entry_energy::hash_effect(hash, effect)
        || crate::compiler_venture::hash_effect(hash, effect)
        || crate::compiler_cloak::hash_effect(hash, effect)
        || crate::compiler_manifest::hash_effect(hash, effect)
        || crate::compiler_hideaway::hash_effect(hash, effect)
        || crate::compiler_chroma::hash_effect(hash, effect)
        || crate::compiler_count_scaled::hash_effect(hash, effect)
        || crate::compiler_selected_count::hash_effect(hash, effect)
        || crate::self_spell_cost_reduction::hash_effect(hash, effect)
        || crate::compiler_domain::hash_effect(hash, effect)
        || crate::compiler_each_opponent_damage::hash_effect(hash, effect)
        || crate::compiler_damage_attached_source::hash_effect(hash, effect)
        || crate::compiler_player_counters::hash_effect(hash, effect)
        || special::hash_mana_or_mass_damage_effect(hash, effect)
        || special::hash_lich_effect(hash, effect)
        || hash_source_counter_effect(hash, effect)
        || hash_static_effect(hash, effect)
        || crate::compiler_copy::hash_effect(hash, effect)
        || crate::compiler_text_words::hash_effect(hash, effect)
        || crate::compiler_target_player::hash_effect(hash, effect)
        || hash_ordered_or_transfer_effect(hash, effect)
        || hash_player_life_or_prevention_effect(hash, effect)
        || special::hash_combat_effect(hash, effect)
        || special::hash_schedule_effect(hash, effect)
        || special::hash_object_action_effect(hash, effect)
        || damage_redirection::hash_damage_redirection_effect(hash, effect)
        || special::hash_keyword_animation_effect(hash, effect)
        || special::hash_resolution_movement_effect(hash, effect)
        || hash_hand_and_fraction_effect(hash, effect)
        || hash_batch_effect(hash, effect)
        || hash_card_flow(hash, effect)
        || creation_attachment::hash(hash, effect)
        || hash_common_effect(hash, effect)
        || hash_residual_effect(hash, effect)
}
fn hash_card_flow(hash: &mut CanonicalHasher, effect: &crate::EffectSpec) -> bool {
    if matches!(
        effect,
        EffectSpec::Primitive(
            crate::EffectPrimitive::Draw { .. }
                | crate::EffectPrimitive::DrawThenDiscardChosen {
                    optional: false,
                    ..
                }
        ) | EffectSpec::Cascade
            | EffectSpec::Connive { .. }
            | EffectSpec::SubsetPhaseOut
            | EffectSpec::LibraryTopChoiceAfterDraw { .. }
            | EffectSpec::ThisTurnDrawnCardsLifeSettlement { .. }
            | EffectSpec::DrawRevealDiscardUnlessCardTypes { .. }
            | EffectSpec::RandomDiscard { .. }
            | EffectSpec::OptionalDraw { .. }
    ) {
        hash_card_flow_effect(hash, effect);
        true
    } else {
        false
    }
}
pub(crate) fn hash_effect_spec(hash: &mut CanonicalHasher, effect: &crate::EffectSpec) {
    if let EffectSpec::SampleMissingSourceCounter(kinds) = effect {
        crate::semantic_tag::hash_extended_tag(
            hash,
            crate::semantic_tag::objects::EFFECT_RANDOM_MISSING_SOURCE_COUNTER,
        );
        hash.i64(kinds.operand());
        return;
    }
    if let EffectSpec::Primitive(crate::EffectPrimitive::IncreaseLifeGain { amount, recipient }) =
        effect
    {
        hash.bytes(b"replacement.increase-life-gain-v1");
        crate::hash::hash_number_expr(hash, amount);
        hash_effect_recipient(hash, *recipient);
        return;
    }
    if crate::compiler_radiance::hash_effect(hash, effect) {
        return;
    }
    if crate::compiler_kinship::hash_effect(hash, effect) {
        return;
    }
    if let EffectSpec::Primitive(crate::EffectPrimitive::TransferCounters {
        donor,
        recipient,
        counter,
        count,
        optional,
    }) = effect
    {
        hash.bytes(b"transfer-counters-v1");
        hash_effect_recipient(hash, *donor);
        hash_effect_recipient(hash, *recipient);
        hash.i64(counter.runtime_tag());
        hash.u32(*count);
        hash.bool(*optional);
        return;
    }
    if matches!(
        effect,
        EffectSpec::Primitive(crate::EffectPrimitive::Reveal)
    ) {
        hash.bytes(b"effect.reveal-chosen-objects-v1");
        return;
    }
    if matches!(
        effect,
        EffectSpec::Primitive(crate::EffectPrimitive::DetachSource)
    ) {
        hash.bytes(b"effect.detach-source-v1");
        return;
    }
    if crate::compiler_attack_player::hash_effect(hash, effect)
        || crate::compiler_discard_revealed::hash_effect(hash, effect)
    {
        return;
    }
    if crate::compiler_endure::hash_effect(hash, effect)
        || crate::compiler_fabricate::hash_effect(hash, effect)
    {
        return;
    }
    if crate::compiler_vivid::hash_effect(hash, effect)
        || crate::compiler_craft::hash_effect(hash, effect)
    {
        return;
    }
    if crate::compiler_draw_life::hash_effect(hash, effect) {
        return;
    }
    if let EffectSpec::Primitive(crate::EffectPrimitive::DiscardOneThenDraw {
        discard,
        count,
        recipient,
        optional,
    }) = effect
    {
        match discard {
            vizier_content_text::effect::DiscardSelection::EntireHand => {
                hash.bytes(b"discard-hand-then-draw-v1");
                hash_number(hash, Some(count));
                hash_effect_recipient(hash, *recipient);
                hash.bool(*optional);
            }
            vizier_content_text::effect::DiscardSelection::OneIfPossible => {
                hash.bytes(b"discard-one-then-draw-if-discarded-v1");
                if *optional {
                    hash.bytes(b"optional-v1");
                    hash_effect_recipient(hash, *recipient);
                }
                if let crate::NumberExpr::Constant(count) = count {
                    // Retain the existing admitted form's hash exactly.
                    hash.u32(u32::try_from(*count).unwrap_or(u32::MAX));
                } else {
                    hash_number(hash, Some(count));
                }
            }
        }
        return;
    }

    if let EffectSpec::ManaColorsSpent { effect } = effect {
        hash.bytes(b"mana-colors-spent-v1");
        hash_effect_spec(hash, effect);
        return;
    }
    if crate::compiler_converge_entry_draw::hash_effect(hash, effect) {
        return;
    }
    if crate::compiler_copy_token::hash_effect(hash, effect) {
        return;
    }
    if crate::compiler_backup::hash_effect(hash, effect) {
        return;
    }
    if let EffectSpec::Gift { kind, token } = effect {
        hash.u32(0x6749);
        hash.tag(kind.tag());
        if let Some(token) = token {
            hash_effect_spec(
                hash,
                &EffectSpec::CreateToken {
                    count: crate::ResolutionNumberExpressionSpec::Constant(1),
                    token: token.clone(),
                },
            );
        }
        return;
    }
    if crate::compiler_monarch::hash_effect(hash, effect) {
        return;
    }
    if crate::compiler_ascend::hash_effect(hash, effect) {
        return;
    }
    if special::hash_subgame_effect(hash, effect) || hash_delegated_effect(hash, effect) {
        return;
    }
    if hash_leg_effect(hash, effect) {
        return;
    }
    hash_non_delegated_effect(hash, effect);
}
fn hash_leg_effect(hash: &mut CanonicalHasher, effect: &crate::EffectSpec) -> bool {
    match effect {
        EffectSpec::Primitive(crate::EffectPrimitive::RemoveDesignation {
            designation: crate::ObjectDesignation::Prepared,
            recipient,
        }) => {
            hash.bytes(b"effect.remove-prepared-object-v1");
            hash_effect_recipient(hash, *recipient);
        }
        EffectSpec::Primitive(crate::EffectPrimitive::RemoveDesignation {
            designation: crate::ObjectDesignation::Suspected,
            recipient,
        }) => {
            crate::semantic_tag::hash_extended_tag(
                hash,
                crate::semantic_tag::objects::EFFECT_REMOVE_SUSPECTED,
            );
            hash_effect_recipient(hash, *recipient);
        }
        EffectSpec::Primitive(crate::EffectPrimitive::AssignDesignation {
            designation: crate::ObjectDesignation::Suspected,
            recipient,
            optional,
        }) => {
            crate::semantic_tag::hash_extended_tag(
                hash,
                crate::semantic_tag::objects::EFFECT_SUSPECT,
            );
            hash_effect_recipient(hash, *recipient);
            hash.bool(*optional);
        }
        EffectSpec::FlipSource => crate::semantic_tag::hash_extended_tag(
            hash,
            crate::semantic_tag::objects::EFFECT_FLIP_SOURCE,
        ),
        EffectSpec::Meld(meld) => {
            crate::semantic_tag::hash_extended_tag(hash, crate::semantic_tag::objects::EFFECT_MELD);
            hash.bytes(meld.partner.as_bytes());
            hash.bytes(meld.result.as_bytes());
            hash.bool(meld.attacking);
        }
        EffectSpec::ConvertThenCreateToken { token } => {
            hash.bytes(b"convert.then-token-v1");
            crate::hash::hash_token_spec(
                hash,
                &crate::ResolutionNumberExpression::Constant(1),
                token,
            );
        }
        EffectSpec::Transform { recipient } => {
            crate::semantic_tag::hash_extended_tag(
                hash,
                crate::semantic_tag::objects::EFFECT_TRANSFORM_OBJECT,
            );
            hash_effect_recipient(hash, *recipient);
        }
        EffectSpec::BecomeSaddled => crate::semantic_tag::hash_extended_tag(
            hash,
            crate::semantic_tag::objects::EFFECT_BECOME_SADDLED,
        ),
        EffectSpec::Enlist => hash.bytes(b"keyword.enlist.reflexive-power-v1"),
        EffectSpec::ExertObject => crate::semantic_tag::hash_extended_tag(
            hash,
            crate::semantic_tag::objects::EFFECT_EXERT_OBJECT,
        ),
        EffectSpec::PrepareObject { recipient } => {
            crate::semantic_tag::hash_extended_tag(
                hash,
                crate::semantic_tag::objects::EFFECT_PREPARE_OBJECT,
            );
            hash_effect_recipient(hash, *recipient);
        }
        EffectSpec::AttributedPowerDamage(damage) => hash_source_power_damage(hash, damage),
        EffectSpec::Fight {
            first,
            second,
            optional,
        } => {
            crate::semantic_tag::hash_extended_tag(hash, crate::semantic_tag::damage::EFFECT_FIGHT);
            for participant in [first, second] {
                match participant {
                    crate::ability_spec::FightParticipant::Source => hash.tag(0),
                    crate::ability_spec::FightParticipant::TargetGroup(group) => {
                        hash.tag(1);
                        hash.u32(u32::from(*group));
                    }
                }
            }
            hash.bool(*optional);
        }
        EffectSpec::SacrificedCreaturesPowerDamageAndExile { recipient } => {
            crate::semantic_tag::hash_extended_tag(
                hash,
                crate::semantic_tag::damage::EFFECT_SACRIFICED_CREATURES_POWER_DAMAGE_AND_EXILE,
            );
            hash_effect_recipient(hash, *recipient);
        }
        _ => return false,
    }
    true
}
fn hash_no_defender_attack(hash: &mut CanonicalHasher) {
    hash.tag(EFFECT_CAN_ATTACK_AS_THOUGH_NO_DEFENDER_UNTIL_END_OF_TURN);
}

macro_rules! delegated_static_combat_hash_effects {
    () => {
        EffectSpec::StaticProtectionFromColor(_)
            | EffectSpec::StaticAttackUnlessDefenderControlsBasicLand(_)
            | EffectSpec::StaticAttacksEachCombatIfAble
            | EffectSpec::StaticCantBeBlockedByWalls(_)
            | EffectSpec::StaticRedirectUnblockedCombatDamageToSelf
            | EffectSpec::StaticAdditionalBlockCapacity(_)
            | EffectSpec::StaticAttachedProtectionFromColor { .. }
            | EffectSpec::StaticAttachedBlockableOnlyByWalls { .. }
            | EffectSpec::StaticAttachedMustBeBlockedByAllAble { .. }
    };
}

macro_rules! delegated_primitive_hash_effects {
    () => {
        crate::EffectPrimitive::ProduceResources { .. }
            | crate::EffectPrimitive::Optional { .. }
            | crate::EffectPrimitive::SearchRegion { .. }
            | crate::EffectPrimitive::TokenCreationAttached { .. }
            | crate::EffectPrimitive::MassDamage { .. }
            | crate::EffectPrimitive::IncreaseLifeGain { .. }
            | crate::EffectPrimitive::Mill { .. }
            | crate::EffectPrimitive::DrainOpponentLife { .. }
            | crate::EffectPrimitive::TokenCreationWithSourceAttachment { .. }
            | crate::EffectPrimitive::AssignExclusiveDesignation { .. }
            | crate::EffectPrimitive::DealDamage { .. }
            | crate::EffectPrimitive::AttachedObjectDamage { .. }
            | crate::EffectPrimitive::LifeGain { .. }
            | crate::EffectPrimitive::ExchangeLifeTotals { .. }
            | crate::EffectPrimitive::PreventDamage { .. }
            | crate::EffectPrimitive::ReplaceDamage { .. }
            | crate::EffectPrimitive::ScaleCharacteristicsByCounters { .. }
            | crate::EffectPrimitive::DefineCharacteristics { .. }
            | crate::EffectPrimitive::ScaleCharacteristics { .. }
            | crate::EffectPrimitive::ApplyPlayerCounters { .. }
            | crate::EffectPrimitive::DistributeCounters { .. }
            | crate::EffectPrimitive::MoveObjectSet { .. }
            | crate::EffectPrimitive::MoveAttachedObject { .. }
            | crate::EffectPrimitive::DetachSource
            | crate::EffectPrimitive::Reveal
            | crate::EffectPrimitive::CopyObject { .. }
            | crate::EffectPrimitive::MoveSource(_)
            | crate::EffectPrimitive::MoveResolutionObject { .. }
            | crate::EffectPrimitive::ShuffleRegion { .. }
            | crate::EffectPrimitive::ChooseStoredInteger { .. }
            | crate::EffectPrimitive::ChangeResolutionObjectOwner { .. }
            | crate::EffectPrimitive::ManageLinkedExile { .. }
            | crate::EffectPrimitive::MoveTarget(_)
            | crate::EffectPrimitive::AssignDesignation { .. }
            | crate::EffectPrimitive::RemoveDesignation { .. }
            | crate::EffectPrimitive::RevealHandAndChooseDiscard { .. }
            | crate::EffectPrimitive::ChangeObjectCounters { .. }
            | crate::EffectPrimitive::CountersOrToken { .. }
            | crate::EffectPrimitive::TransferCounters { .. }
            | crate::EffectPrimitive::PlaceCountersOnSet { .. }
            | crate::EffectPrimitive::ChosenDiscard { .. }
            | crate::EffectPrimitive::LookAtHandAndChooseDiscard { .. }
    };
}

#[rustfmt::skip]
macro_rules! delegated_hash_effects {
    () => {
        EffectSpec::SelectedLibraryEffects { .. }
        | EffectSpec::Ascend
        | EffectSpec::Radiance { .. }
        | EffectSpec::Kinship { .. }
        | EffectSpec::ReversibleAuraForm { .. }
        | EffectSpec::Clash { .. }
        | EffectSpec::Explore
        | EffectSpec::Fabricate { .. }
        | EffectSpec::ExileNonlandForEnergyCastFromHand
        | EffectSpec::VentureIntoDungeon
        | EffectSpec::CraftReturnTransformed
        | EffectSpec::ControlledColorsMana | EffectSpec::CraftColorsMana | EffectSpec::LandQualifiedMana(_)
        | EffectSpec::ModifyRelatedObjects { .. }
        | EffectSpec::OptionalDraw { .. }
        | EffectSpec::RedirectTarget
        | EffectSpec::AttachTargetToTarget
        | EffectSpec::RequireAttackAtPlayer
        | EffectSpec::RequireSourceAttackAtRandomOpponent
        | EffectSpec::SampleMissingSourceCounter(_)
        | EffectSpec::AttachSourceToTarget { .. }
        | EffectSpec::DetachAttachedObject
         | EffectSpec::BinaryBranch { .. }
        | EffectSpec::ManaProduction { .. }
        | EffectSpec::ChangeCombatMembership { .. }
        | EffectSpec::DealPowerDamageToTargetAndPreventCombatDamage | EffectSpec::Fight { .. } | EffectSpec::AttributedPowerDamage(_)
        | EffectSpec::OptionalUnblockedDamage { .. }
        | EffectSpec::RepeatCoinFlipDamageUntilBothHeads | EffectSpec::LinkedObjectControlLossSacrifice
        | EffectSpec::EntersChooseValues { choices: crate::ability_spec::EntryChoiceSpec::Characteristics(_) | crate::ability_spec::EntryChoiceSpec::Values(_) }
         | EffectSpec::SourceOwnerLosesHalfLifeRoundedUp
        | EffectSpec::CopiedCardCastThenConvertSource
        | EffectSpec::CreateDyingCreatureExileReplacement { .. }
        | EffectSpec::GainLifeEqualToDamageDealt { .. }
        | EffectSpec::ScheduleEffect { .. }
        | EffectSpec::DestroyObjectSet { .. } | EffectSpec::SacrificeObjectSet { .. }
        | EffectSpec::PaymentProtectedDestruction { .. }
        | EffectSpec::ObjectSetZoneChange { .. }
        | EffectSpec::DestroyRelatedObjects { .. } | EffectSpec::DestroyObject { .. }
        | EffectSpec::RelocateTokensCreatedBySource | EffectSpec::ForceSourceToBeSacrificed
        | EffectSpec::MoveTargetGroupToRegionInChosenOrder { .. }
        | EffectSpec::OrderRegionCardsIntoRegion { .. }
        | EffectSpec::RepeatedRegionCardChoiceWithOptionalManaPayment { .. }
        | EffectSpec::MayAttachObject { .. }
        | EffectSpec::ManaColorsSpent { .. }
        | EffectSpec::Conditional { .. }
        | EffectSpec::GrantKeyword { .. } | EffectSpec::RelatedObjectsGainKeyword { .. } | EffectSpec::AcquireControlOfRelatedObjects { .. }
        | EffectSpec::RemoveKeywordFromAttachedWhileSource { .. }
        | EffectSpec::RemoveKeyword { .. }
        | EffectSpec::ArmCounterCleanup { .. }
        | EffectSpec::LibraryTop(_)
        | EffectSpec::BoundedPlayerDraws(_)
        | EffectSpec::PublicObjectChoice { .. }
        | EffectSpec::MillUntilAndReanimate
        | EffectSpec::MillAllThenReturnEvenCreature { .. }
        | EffectSpec::MayShuffleTargetLibrary
        | EffectSpec::PartitionDefendersAndRestrictBlocks
        | EffectSpec::ReplaceBlockDeclarationWithRandomPiles
        | EffectSpec::ControlOpponentToPlayChosenHandCard
        | EffectSpec::EqualizeLandsHandsCreatures
        | EffectSpec::ChangeTextWords(_)
        | EffectSpec::TapLandsControlledByTargetPlayer { .. }
        | EffectSpec::EmptyTargetPlayerManaPool
        | EffectSpec::MayCastCreatureCardFaceDown
        | EffectSpec::ResolveMadness
        | EffectSpec::MiracleCastInstruction
        | EffectSpec::ReboundChoice
        | EffectSpec::CipherEncode
        | EffectSpec::CipherCastCopy
        | EffectSpec::ExploitPayoff(_)
        | EffectSpec::Exploit
        | EffectSpec::TurnSourceFaceUp { .. } | EffectSpec::TurnSourceFaceUpWithPlusOneCounter
         | EffectSpec::SacrificeBoundObject
        | EffectSpec::ConditionalSourceGraveyardReturn
        | EffectSpec::GainLifeThenDamageControllerCreatureEqualToControllerDamageThisTurn
        | EffectSpec::GainLifeEqualToDamageByPermanentTypeThisTurn { .. }
        | EffectSpec::EntersLoseControllerLifeTotal
        | EffectSpec::EntersAsCopy { .. }
        | EffectSpec::CopyTargetSpell(_) | EffectSpec::BecomeCopyTargetCreature
        | EffectSpec::PlayerLosesGame { .. }
        | EffectSpec::ControllerSacrificesNontokenPermanentsOrLoses
        | EffectSpec::Regenerate { .. }
        | EffectSpec::SetChosenObjectsTapped { .. }
        | EffectSpec::SetObjectTappedIfDamageDealtToTarget { .. }
        | EffectSpec::Inspect(_)
        | EffectSpec::RevealTargetHandAndDealDamageForWhiteCards
        | EffectSpec::ResourceSequence(_)
        | EffectSpec::RandomHandProcedure { .. }
        | EffectSpec::Pump { .. } | EffectSpec::RampageGrant { .. }
        | EffectSpec::CombatCountPowerToughness { .. }
        | EffectSpec::CantBeBlockedUntilEndOfTurn { .. } | EffectSpec::WallEvasionUntilEndOfTurn
        | EffectSpec::CantBeRegeneratedUntilEndOfTurn
        | EffectSpec::SetTapped { .. }
        | EffectSpec::Phasing { .. }
        | EffectSpec::PhaseOutUntilSourceLeaves { .. }
        | EffectSpec::PhaseOutAttachedObjectUntilNextUntap
        | EffectSpec::PositionAttachedObjectInLibrary { .. }
        | EffectSpec::ReturnTargetAndAttachedAurasToOwnersHands { .. }
         | EffectSpec::CreateToken { .. } | EffectSpec::CreateTokenWithAttachmentCounters { .. } | EffectSpec::JobSelect(_) | EffectSpec::ChooseTappedState { .. }
        | EffectSpec::MoveChosenCounterBetweenTargets
        | EffectSpec::DuplicateDepartedCounters
        | EffectSpec::DistributeCountersAtResolution { .. }
        | EffectSpec::SimultaneousSacrifice { .. }
        | EffectSpec::EmblemCreation { .. }
        | EffectSpec::AdjustExistingCounters
        | EffectSpec::PlaceCountersByObjectValue { .. }
        | EffectSpec::ScalarValueChoice(_)
        | EffectSpec::ReplacementEffect(_)
        | EffectSpec::CounterTarget(_)
        | EffectSpec::CounterTargetUnlessControllerPays(_)
        | EffectSpec::CombatTargetPayment { .. }
        | EffectSpec::CreateLifePaidManaPermission(_)
        | EffectSpec::DestroyTargetsThenDamageCreaturesAndPlayersByDestroyedCount
        | EffectSpec::ForcedLandManaTransfer
        | EffectSpec::ChooseAndDestroyOneObject { .. }
        | EffectSpec::DestroyAll { .. }
        | EffectSpec::ResolveLandDestructionPayment { .. }
        | EffectSpec::ReanimateAttachedGraveyardCreature { .. }
        | EffectSpec::SetColor(_)
        | EffectSpec::SetControllerToUniqueGreatestLifePlayer { .. }
        | EffectSpec::SetController { .. }
        | EffectSpec::ControlTargetForgoingCombatDamage
        | EffectSpec::SetBasicLandTypeUntilSourceLeaves { .. }
        | EffectSpec::GrantExtraTurn
        | EffectSpec::StaticPowerToughness { .. }
        | EffectSpec::StaticGrantAbility { .. }
        | EffectSpec::StaticBlockPowerRestriction(_)
        | EffectSpec::AttackIfDefenderControlsUntappedCreaturePowerAtLeast(_)
        | EffectSpec::StaticUntapRestriction(_)
        | EffectSpec::StaticOptionalSourceUntap
        | EffectSpec::StaticUntapMaximum { .. }
        | EffectSpec::StaticPlayersSkipUntapSteps | EffectSpec::StaticOriginalExpansionActionRestriction { .. }
        | EffectSpec::ForbidLandPlaying | EffectSpec::ForbidLandBattlefieldEntry | EffectSpec::AnyPlayerMaySacrificePermanentsOrTakeDamage { .. } | EffectSpec::BatchOptionalSacrificeOrDamage { .. }
        | EffectSpec::StaticOptionalSkipTurnWhileTapped
        | EffectSpec::OmitDrawStep { .. }
        | EffectSpec::StaticMaximumHandSize { .. }
        | EffectSpec::StaticEffectDiscardMayTopdeck(_)
        | EffectSpec::StaticCantLoseForLifeTotal
        | EffectSpec::StaticReplaceLifeGainWithDraw
        | EffectSpec::RevealedDrawDeniableForLife { .. }
        | EffectSpec::StaticDamageInterception { .. } | EffectSpec::StaticCantBeBlockedByPermanentTypes { .. }
        | EffectSpec::StaticLandwalkSubtype { .. } | EffectSpec::LandwalkLandQuality(_)
        | EffectSpec::LandwalkDoesNotApply | EffectSpec::SnowLandwalkSubtype { .. }
        | EffectSpec::BasicLandManaReplacement { .. }
        | EffectSpec::LandPlayAllowance { .. }
        | EffectSpec::StaticUnlimitedLandPlays | EffectSpec::StaticManaSpendAs { .. }
        | EffectSpec::StaticSpellCostIncrease { .. }
        | EffectSpec::ChosenCardTypeSpellCostReduction { .. }
        | EffectSpec::InstantSorcerySpellCostReduction { .. }
        | EffectSpec::Affinity { .. }
        | EffectSpec::SpellCostReduction { .. }
            | EffectSpec::SelfSpellCostReductionIfBargained { .. }
        | EffectSpec::ActivatedAbilitiesFromCards(_) | EffectSpec::AdditionalSacrificeSwampPerBlackManaSymbol { .. }
        | EffectSpec::MorphCostIncrease { .. }
        | EffectSpec::StaticActivatedAbilityCostModification { .. }
        | EffectSpec::StaticControl { .. }
        | EffectSpec::StaticBasicLandType { .. }
        | EffectSpec::StaticAttachedChosenBasicLandType { .. }
        | EffectSpec::StaticAnimateBasicLand { .. }
        | EffectSpec::StaticAnimateNoncreatureArtifactManaValue { .. }
        | EffectSpec::StaticRemoveAllAbilities { .. }
        | EffectSpec::StaticSelectedPermanentEffects { .. } | EffectSpec::Bloodthirst(_) | EffectSpec::Sunburst | EffectSpec::Toxic(_)
        | EffectSpec::CanAttackAsThoughNoDefenderUntilEndOfTurn { selector: Some(_), .. }
        | EffectSpec::StaticAttachedCanAttackAsThoughHaste { .. }
        | EffectSpec::StaticAttachedPowerToughnessHalfControllerBasicLands { .. }
        | EffectSpec::AuraAttachment
        | EffectSpec::EntersTapped { .. }
        | EffectSpec::TriggerPlayerChange { .. }
        | EffectSpec::TapUntappedBasicLandsAndDealDamage { .. }
        | EffectSpec::CounterOrDestroyTarget
        | EffectSpec::CreateDelayedDestroy
        | EffectSpec::CreateDelayedZoneChangeTrigger { .. }
        | EffectSpec::DelayedTrigger { .. }
        | EffectSpec::MoveSourceToOwnerGraveyardAsSacrifice
        | EffectSpec::UpkeepAttachedControllerDamage { .. }
        | EffectSpec::ExileTargetGainLifeEqualPower
        | EffectSpec::AddControllerManaFromObjectManaValue { .. }
        | EffectSpec::AnteEachPlayerTopCard { .. }
        | EffectSpec::AnteExchangeTargetWithLibraryTop
        | EffectSpec::EvenlyDividedDamage { .. }
        | EffectSpec::DividedDamage { .. }
        | EffectSpec::UpkeepAttachedControllerDamagePreventedByPayment { .. }
        | EffectSpec::DamageEachPlayerUnlessPaid { .. }
        | EffectSpec::PutCounterSetBasicLandType { .. }
        | EffectSpec::EntersWithCounters { .. }
        | EffectSpec::EntersWithVariableCounters { .. }
        | EffectSpec::StaticCounterBackedSelfPrevention { .. }
        | EffectSpec::ChangeSourceCounters { .. }
        | EffectSpec::SetChangeBySourceCounters { .. }
        | EffectSpec::SourceCounterDamage { .. }
        | EffectSpec::Populate { .. }
        | EffectSpec::PerformBlight { .. }
        | EffectSpec::TimeTravel { .. }
        | EffectSpec::Proliferate { .. }
        | EffectSpec::PutSourceCountersUpToActivationX { .. }
        | EffectSpec::AddSourceCountersForCreaturesDiedThisTurn { .. }
        | EffectSpec::AddSourceCountersEqualToCapturedDamage { .. }
        | EffectSpec::CreateRuleEffect { .. } | EffectSpec::ApplyCapturedRules(_)
        | EffectSpec::ReassignCombatBlocks { .. }
        | EffectSpec::ForceBlockAllAttackers
        | EffectSpec::LifePaymentOnEntry { .. }
        | EffectSpec::AdvanceClassLevel { .. }
        | EffectSpec::RoomDoorChange { .. }
        | EffectSpec::PlaySubgame { .. }
        | EffectSpec::SelectedPlayersLoseLifeFraction { .. }
        | EffectSpec::LoseLife { .. }
        | EffectSpec::ObjectValueChange { .. }
        | EffectSpec::ControlledBasicLandDamage { .. }
        | EffectSpec::CanBlockAnyNumber
        | EffectSpec::SacrificedCreaturesPowerDamageAndExile { .. }
        | EffectSpec::Bolster { .. }
        | EffectSpec::Amass { .. }
        | EffectSpec::OpponentDamage { .. }

        | EffectSpec::FlipSource
        | EffectSpec::ConvertThenCreateToken { .. }
        | EffectSpec::Transform { .. }
        | EffectSpec::TokenCopyWithKeywordException { .. }
        | EffectSpec::HandCreatureCombatEntry { .. }
        | EffectSpec::Champion(_)
        | EffectSpec::Haunt
        | EffectSpec::Soulbond
        | EffectSpec::Meld(_)
        | EffectSpec::Monstrosity { .. }
        | EffectSpec::Renown { .. }
        | EffectSpec::Backup { .. }
        | EffectSpec::Incubate { .. }
        | EffectSpec::PrepareObject { .. }
        | EffectSpec::BecomeSaddled
        | EffectSpec::Enlist
        | EffectSpec::ExertObject
        | EffectSpec::Airbend { .. } | EffectSpec::Earthbend { .. } | EffectSpec::EarthbendReturn
        | EffectSpec::BasicLandTypeScaled { .. }
        | EffectSpec::DistinctLandTypePowerToughness { .. }
    };
}
fn hash_object_count(hash: &mut CanonicalHasher, count: &crate::ability_spec::ObjectCount) {
    let names = match count {
        crate::ability_spec::ObjectCount::Battlefield {
            selection,
            comparison,
            names,
        } => {
            hash.bytes(b"draw-object-count-v1");
            special::hash_object_set_selector(hash, selection);
            if let Some(filter) = comparison {
                hash.tag(1);
                hash.tag(match filter.property {
                    crate::ObjectNumericValue::ManaValue => 0,
                    crate::ObjectNumericValue::Power => 1,
                    crate::ObjectNumericValue::Toughness => 2,
                });
                hash.tag(filter.comparison.tag());
                hash.i64(filter.value);
            } else {
                hash.tag(0);
            }
            names
        }
        crate::ability_spec::ObjectCount::PlayerCards {
            region,
            owner,
            card_types,
            names,
        } => {
            hash.bytes(b"draw-player-zone-card-count-v1");
            hash_region_kind(hash, *region);
            special::hash_effect_player(hash, *owner);
            hash.tag(
                card_types
                    .iter()
                    .fold(0, |mask, kind| mask | kind.runtime_bit()),
            );
            names
        }
        crate::ability_spec::ObjectCount::AllGraveyardCards {
            owned_by_controller,
            card_types,
            names,
        } => {
            hash.bytes(b"all-graveyard-card-count-v1");
            hash.bool(*owned_by_controller);
            hash.tag(
                card_types
                    .iter()
                    .fold(0, |mask, kind| mask | kind.runtime_bit()),
            );
            names
        }
        crate::ability_spec::ObjectCount::SharedCards {
            region,
            owned_by_controller,
            card_types,
            names,
        } => {
            hash.bytes(b"shared-zone-card-count-v1");
            hash_region_kind(hash, *region);
            hash.bool(*owned_by_controller);
            hash.tag(
                card_types
                    .iter()
                    .fold(0, |mask, kind| mask | kind.runtime_bit()),
            );
            names
        }
        crate::ability_spec::ObjectCount::ControllerHandSize => {
            hash.bytes(b"controller-hand-size-count-v1");
            return;
        }
        crate::ability_spec::ObjectCount::TransitionBefore { result, selection } => {
            hash.bytes(b"transition-before-count-v1");
            hash.u32(*result);
            special::hash_object_set_selector(hash, selection);
            return;
        }
    };
    if let Some(names) = names {
        hash.bytes(b"object-count-name-filter-v1");
        hash.bool(names.exclude);
        hash.u64(u64::try_from(names.names.len()).expect("card name count"));
        for name in &names.names {
            hash.bytes(name.as_bytes());
        }
    }
}

fn hash_object_count_amount(
    hash: &mut CanonicalHasher,
    amount: &crate::ability_spec::ObjectCountAmount,
) {
    use crate::ability_spec::ObjectCountAmount;
    match amount {
        ObjectCountAmount::Constant(value) => {
            hash.bytes(b"object-count-constant-v1");
            hash.u32(*value);
        }
        ObjectCountAmount::Count(count) => hash_object_count(hash, count),
        ObjectCountAmount::Add(left, right) => {
            hash.bytes(b"add-object-count-v1");
            hash_object_count_amount(hash, left);
            hash_object_count_amount(hash, right);
        }
        ObjectCountAmount::Scaled(amount, factor) => {
            hash_object_count_amount(hash, amount);
            if factor.get() != 1 {
                hash.bytes(b"scaled-object-count-v1");
                hash.u32(factor.get());
            }
        }
        ObjectCountAmount::Divided {
            numerator,
            divisor,
            rounding,
        } => {
            hash_object_count_amount(hash, numerator);
            if divisor.get() != 1 {
                hash.bytes(b"divided-object-count-v1");
                hash.u32(divisor.get());
                hash.tag(rounding.tag());
            }
        }
        ObjectCountAmount::Negated(amount) => {
            hash.bytes(b"negated-object-count-v1");
            hash_object_count_amount(hash, amount);
        }
    }
}

fn hash_object_set_operand(
    hash: &mut CanonicalHasher,
    objects: &crate::ability_spec::ObjectSetOperand,
) {
    use crate::ability_spec::ObjectSetOperand;
    match objects {
        ObjectSetOperand::AnnouncedTargets => hash.tag(1),
        ObjectSetOperand::Region(selector) => {
            hash.tag(5);
            special::hash_object_set_selector(hash, selector);
        }
        ObjectSetOperand::Before(result) => {
            hash.tag(2);
            hash.u32(*result);
        }
        ObjectSetOperand::After(result) => {
            hash.tag(3);
            hash.u32(*result);
        }
        ObjectSetOperand::InRegion { objects, region } => {
            hash.tag(4);
            hash_object_set_operand(hash, objects);
            hash_region_kind(hash, *region);
        }
    }
}

fn hash_non_delegated_effect(hash: &mut CanonicalHasher, effect: &crate::EffectSpec) {
    use crate::ability_spec::ObjectCountConsumer;
    match effect {
        EffectSpec::BindObjectResult { result, effect } => {
            hash.bytes(b"bind-object-result-v1");
            hash.u32(*result);
            hash_effect_spec(hash, effect);
        }
        EffectSpec::CountedObjects { amount, consumer } => {
            match consumer {
                ObjectCountConsumer::Draw => {}
                ObjectCountConsumer::DamageTarget => {
                    hash.bytes(b"damage-target-object-count-v1");
                }
                ObjectCountConsumer::MillTarget => hash.bytes(b"mill-target-object-count-v1"),
                ObjectCountConsumer::GainLife { to_target } => {
                    hash.bytes(b"life-gain-object-count-v1");
                    hash.bool(*to_target);
                }
                ObjectCountConsumer::CreateTokens { token } => {
                    hash.bytes(b"create-token-object-count-v1");
                    token_spec::hash_token_entry(hash, token);
                    token_spec::hash_token_definition(hash, token);
                }
                ObjectCountConsumer::ModifyPowerToughness {
                    toughness,
                    recipient,
                } => {
                    hash.bytes(b"counted-power-toughness-v1");
                    hash_effect_recipient(hash, *recipient);
                    hash_object_count_amount(hash, amount);
                    hash_object_count_amount(hash, toughness);
                    return;
                }
            }
            hash_object_count_amount(hash, amount);
        }
        EffectSpec::ForEachObjectSet { selector, effect } => {
            if let crate::ability_spec::ObjectSetOperand::Region(region) = selector
                && **region == crate::compiler_object_set::creature_selector(None, None)
                && matches!(
                    effect.as_ref(),
                    EffectSpec::Primitive(crate::EffectPrimitive::RemoveDesignation {
                        designation: crate::ObjectDesignation::Suspected,
                        recipient: crate::EffectRecipient::Target,
                    })
                )
            {
                // Preserve the published Lammasu source fingerprint.
                hash.bytes(b"object.clear-battlefield-creature-suspected-v1");
            } else {
                if let crate::ability_spec::ObjectSetOperand::Region(region) = selector {
                    hash.bytes(b"effect.for-each-object-set-v1");
                    special::hash_object_set_selector(hash, region);
                } else {
                    hash.bytes(b"effect.for-each-bound-object-set-v1");
                    hash_object_set_operand(hash, selector);
                }
                hash_effect_spec(hash, effect);
            }
        }

        EffectSpec::AttackingTokenBatchWithDelayedSacrifice { count, token } => {
            hash.bytes(b"effect.attacking-token-batch-v1");
            hash_token_spec(
                hash,
                &crate::ResolutionNumberExpression::Constant(i64::from(*count)),
                token,
            );
        }
        EffectSpec::OfferAttackingCopiesForOtherOpponents { token } => {
            hash.bytes(b"attacking-copies-for-other-opponents-v1");
            hash_token_spec(hash, &crate::ResolutionNumberExpression::Constant(1), token);
        }
        EffectSpec::WinIfArtifactNameGroupAtLeast { minimum } => {
            hash.bytes(b"artifact-name-group-win-after-copy-v1");
            hash.u32(*minimum);
        }
        EffectSpec::CanAttackAsThoughNoDefenderUntilEndOfTurn { selector: None } => {
            hash_no_defender_attack(hash);
        }
        EffectSpec::AuraReturn(policy) => match policy {
            vizier_rules::AttachedAuraReturnKind::HostAndAllAurasToOwnerHands => {
                hash.bytes(b"return-attached-creature-and-all-auras-v1");
            }
            vizier_rules::AttachedAuraReturnKind::SourceAuraToBattlefieldAttached => {
                hash.bytes(b"return-source-aura-attached-v1");
            }
        },
        EffectSpec::WarpExileSource => hash.bytes(b"warp-exile-source-v1"),
        EffectSpec::PlotSource => hash.bytes(b"plot-source-v1"),

        crate::effect_structure::card_flow_leaf_effects!() => {
            unreachable!("hashed by card-flow owner")
        }
        crate::effect_structure::characteristic_effects!() => {
            unreachable!("hashed by characteristic owners")
        }
        EffectSpec::Cloak(_) | EffectSpec::Manifest { .. } => {
            unreachable!("hashed by face-down entry owner")
        }
        EffectSpec::Primitive(crate::EffectPrimitive::Copy { .. }) => {
            unreachable!("hashed by copy owner")
        }
        EffectSpec::Primitive(crate::EffectPrimitive::ResourcePayment { .. }) => {
            unreachable!("hashed by resource payment owner")
        }
        EffectSpec::Primitive(delegated_primitive_hash_effects!()) => {
            unreachable!("hashed by primitive owner")
        }
        delegated_static_combat_hash_effects!() => unreachable!("hashed by static combat owner"),
        delegated_hash_effects!() => unreachable!("hashed by delegated owner"),
    }
}
fn hash_land_type_counter(
    hash: &mut CanonicalHasher,
    counter: crate::CounterKind,
    land_type: crate::BasicLandType,
) {
    hash.tag(50);
    hash.i64(counter.runtime_tag());
    hash.tag(land_type.runtime_bit());
}
fn hash_ordered_or_transfer_effect(hash: &mut CanonicalHasher, effect: &crate::EffectSpec) -> bool {
    if crate::compiler_conspire::hash_effect(hash, effect)
        || crate::compiler_replicate::hash_effect(hash, effect)
        || crate::compiler_storm::hash_effect(hash, effect)
        || crate::compiler_ordered_zones::hash_effect(hash, effect)
        || crate::compiler_combat_partition::hash_effect(hash, effect)
        || crate::compiler_controlled_play::hash_effect(hash, effect)
        || crate::compiler_face_down_cast::hash_effect(hash, effect)
        || crate::compiler_madness::hash_effect(hash, effect)
        || crate::compiler_miracle::hash_effect(hash, effect)
        || crate::compiler_rebound::hash_effect(hash, effect)
        || crate::compiler_cipher::hash_effect(hash, effect)
        || crate::compiler_turn_face_up::hash_effect(hash, effect)
        || crate::compiler_equalization::hash_effect(hash, effect)
    {
        true
    } else if matches!(
        effect,
        crate::EffectSpec::GainLifeThenDamageControllerCreatureEqualToControllerDamageThisTurn
    ) {
        hash.tag(75);
        true
    } else if let crate::EffectSpec::GainLifeEqualToDamageByPermanentTypeThisTurn {
        permanent_type,
        multiplier,
    } = effect
    {
        hash.tag(79);
        hash.tag(permanent_type.runtime_bit());
        hash.i64(*multiplier);
        true
    } else {
        false
    }
}
fn hash_tagged_i64(hash: &mut CanonicalHasher, tag: u8, value: i64) {
    hash.tag(tag);
    hash.i64(value);
}
fn hash_basic_land_type_effect(hash: &mut CanonicalHasher, land_type: crate::BasicLandType) {
    hash.tag(86);
    hash_basic_land_type(hash, land_type);
}
fn hash_set_tapped(hash: &mut CanonicalHasher, tapped: bool, recipient: crate::EffectRecipient) {
    hash.tag(8);
    hash.bool(tapped);
    hash_effect_recipient(hash, recipient);
}
fn hash_prevention_effect(
    hash: &mut CanonicalHasher,
    amount: &crate::DamagePreventionAmount,
    subject: crate::DamagePreventionSubject,
    source: crate::DamageSourceSpec,
    kind: crate::PreventedDamageKind,
    rider: &crate::DamagePreventionRider,
) {
    hash.tag(45);
    match amount {
        crate::DamagePreventionAmount::Next(amount) => {
            hash.tag(1);
            hash_number(hash, Some(amount));
        }
        crate::DamagePreventionAmount::All => hash.tag(2),
        crate::DamagePreventionAmount::AllBut(amount) => {
            hash.tag(3);
            hash_number(hash, Some(amount));
        }
        crate::DamagePreventionAmount::HalfRoundedDown => hash.tag(4),
    }
    match subject {
        crate::DamagePreventionSubject::Recipient(recipient) => {
            hash.tag(1);
            hash_effect_recipient(hash, recipient);
        }
        crate::DamagePreventionSubject::All => hash.tag(2),
        crate::DamagePreventionSubject::ToAndBy(recipient) => {
            hash.tag(EFFECT_PREVENT_COMBAT_DAMAGE_TO_AND_BY);
            hash_effect_recipient(hash, recipient);
        }
    }
    match source {
        crate::DamageSourceSpec::Any => hash.tag(1),
        crate::DamageSourceSpec::Source => hash.tag(5),
        crate::DamageSourceSpec::Target => hash.tag(7),
        crate::DamageSourceSpec::FlyingCreatures => hash.tag(8),
        crate::DamageSourceSpec::AttackingCreaturesWithoutFlying => hash.tag(10),
        crate::DamageSourceSpec::Chosen { color } => {
            hash.tag(2);
            hash.bool(color.is_some());
            if let Some(color) = color {
                hash_mana_color(hash, color);
            }
        }
        crate::DamageSourceSpec::ChosenColors(mask) => {
            hash.tag(12);
            hash.tag(mask);
        }
        crate::DamageSourceSpec::ChosenPermanentType(permanent_type) => {
            hash.tag(4);
            hash.tag(permanent_type.runtime_bit());
        }
        crate::DamageSourceSpec::ChosenUnblockedCreature => hash.tag(3),
        crate::DamageSourceSpec::UnblockedCombatCreatures => hash.tag(6),
        crate::DamageSourceSpec::AttackingCreaturesOfColor(color) => {
            hash.tag(9);
            hash_mana_color(hash, color);
        }
    }
    hash.tag(match kind {
        crate::PreventedDamageKind::Any => 1,
        crate::PreventedDamageKind::Combat => 2,
    });
    match rider {
        crate::DamagePreventionRider::None => hash.tag(1),
        crate::DamagePreventionRider::RepeatablePayment(payment) => {
            hash.tag(2);
            hash_mana_cost(hash, &payment.mana_cost);
            hash.i64(payment.amount);
        }
        crate::DamagePreventionRider::GainLifeEqualToPrevented => hash.tag(3),
        crate::DamagePreventionRider::PutCountersEqualToPrevented { counter, per } => {
            hash.tag(4);
            hash.i64(counter.runtime_tag());
            hash.i64(*per);
        }
    }
}
#[path = "hash_program_card_flow.rs"]
mod card_flow;
use card_flow::hash_global_card_flow;
include!("hash_program_mana_addition.rs");
pub(super) use static_helpers::hash_add_mana_outputs;
include!("hash_program_effect_tail.rs");
#[path = "hash_program_static_effect.rs"]
mod static_effect;
use static_effect::hash_static_effect;
#[path = "hash_token_spec.rs"]
mod token_spec;
pub(crate) use token_spec::{hash_token_definition, hash_token_entry, hash_token_spec};
#[path = "hash_program_static_helpers.rs"]
mod static_helpers;
pub(crate) use static_helpers::hash_effect_recipient;
#[allow(
    clippy::wildcard_imports,
    reason = "the private hashing shard preserves established module entry points"
)]
pub(super) use static_helpers::*;
#[cfg(test)]
#[path = "hash_program_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "hash_program_movement_tests.rs"]
mod movement_tests;

#[cfg(test)]
#[path = "hash_program_shared_choice_region_tests.rs"]
mod shared_choice_region_tests;
