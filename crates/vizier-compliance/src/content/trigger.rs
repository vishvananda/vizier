use super::{
    ability_ordinal, boolean_operand, color_operand, granted_keyword_operand, mana_kind_operand,
    permanent_type_operand, positive_i64_operand, positive_u32_operand, rule_key_operand,
    target_subtype_operand,
};
use crate::ComplianceError;
use vizier_content_magic::{
    AbilityAst, EffectRecipient, EffectSpec, HandSizeDifference, ManaCostExpr, ManaSymbol,
    PermanentType, ProposalKind, SourceTapCondition, StructuredAbility, TargetSpecPredicate,
    TriggerConditionSpec, TriggerControllerScope, TriggerEffect, TriggerEventKind, TriggerPlayer,
    TriggerSpec, TriggerStep, TriggerSubject,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

#[path = "trigger_enter_damage.rs"]
mod enter_damage;
#[path = "trigger_fight.rs"]
mod fight;
#[path = "trigger_opponent_damage.rs"]
mod opponent_damage;
mod zone_change;

pub(super) fn structured(
    index: usize,
    ability: &proto::AbilityDefinition,
) -> Result<StructuredAbility, ComplianceError> {
    let [operation] = ability.operations.as_slice() else {
        return Err(ComplianceError::invalid(
            "local triggered ability requires one operation",
        ));
    };
    if let Some(ability) = enter_damage::structured(index, operation)? {
        return Ok(ability);
    }
    if let Some(ability) = fight::structured(index, operation)? {
        return Ok(ability);
    }
    if let Some(ability) = opponent_damage::structured(index, operation)? {
        return Ok(ability);
    }
    if let Some(ability) = super::stored_integer::trigger(index, operation)? {
        return Ok(ability);
    }
    if let Some(ability) = keyword::structured(index, operation)? {
        return Ok(ability);
    }
    if let Some(ability) = lich_trigger(index, operation)? {
        return Ok(ability);
    }
    if let Some(ability) = source_death_cleanup(index, operation)? {
        return Ok(ability);
    }
    if let Some(ability) = source_death_destroy_related(index, operation)? {
        return Ok(ability);
    }
    if let Some(ability) = source_death_add_mana(index, operation)? {
        return Ok(ability);
    }
    if let Some(ability) = source_death_draw(index, operation)? {
        return Ok(ability);
    }
    if operation.operation_key == "source_dies_create_token" {
        return Ok(StructuredAbility {
            face_index: 0,
            ordinal: ability_ordinal(index)?,
            ast: super::token::source_death_immediate(&operation.operands)?,
        });
    }
    if let Some(ability) = source_death_schedule_token(index, operation)? {
        return Ok(ability);
    }
    if let Some(ability) = source_owner_life_loss(index, operation)? {
        return Ok(ability);
    }
    if let Some(ability) = source_enters_attached(index, operation)? {
        return Ok(ability);
    }
    if let Some(ability) = super::trigger_enters_pump_target::structured(index, operation)? {
        return Ok(ability);
    }
    if let Some(ability) = super::trigger_attack_pump::structured(index, operation)? {
        return Ok(ability);
    }
    if operation.operation_key == "source_enters_schedule_draw_next_upkeep"
        && operation.operands.is_empty()
    {
        return Ok(StructuredAbility {
            face_index: 0,
            ordinal: ability_ordinal(index)?,
            ast: source_entry_trigger_ast(None, vec![super::delayed_draw::effect()]),
        });
    }
    if let Some(ability) = source_entry_library_action(index, operation)? {
        return Ok(ability);
    }
    if let Some(ability) = attached_death_trigger(index, operation)? {
        return Ok(ability);
    }
    if let Some(ability) = damage_history_trigger(index, operation)? {
        return Ok(ability);
    }
    if let Some(ability) = damage_to_source_trigger(index, operation)? {
        return Ok(ability);
    }
    if let Some(ability) = permanent_death_payment_trigger(index, operation)? {
        return Ok(ability);
    }
    if let Some(ability) = attack_payment_trigger(index, operation)? {
        return Ok(ability);
    }
    if let Some(ability) = super::trigger_spell_cast::structured(index, operation)? {
        return Ok(ability);
    }
    if let Some(ability) = mana_activation_trigger(index, operation)? {
        return Ok(ability);
    }
    if let Some(ability) = attached_permanent_tap_trigger(index, operation)? {
        return Ok(ability);
    }
    if let Some(ability) = opponent_permanent_tap_trigger(index, operation)? {
        return Ok(ability);
    }
    if let Some(ability) = random_discard::structured(index, operation)? {
        return Ok(ability);
    }
    if let Some(ability) = delayed::structured(index, operation)? {
        return Ok(ability);
    }
    if let Some(ability) = super::fastbond::trigger(index, operation)? {
        return Ok(ability);
    }
    if let Some(ability) = attached_controller_untap_payment(index, operation)? {
        return Ok(ability);
    }
    if let Some(ability) = attached_controller_life_payment(index, operation)? {
        return Ok(ability);
    }
    if let Some(ability) = upkeep::structured(index, operation)? {
        return Ok(ability);
    }
    if let Some(ability) = draw_step::structured(index, operation)? {
        return Ok(ability);
    }
    if let Some(ability) = active_player_damage(index, operation)? {
        return Ok(ability);
    }
    if let Some(ability) = chosen_player_hand_damage(index, operation)? {
        return Ok(ability);
    }
    if let Some(ability) = active_player_basic_land_damage(index, operation)? {
        return Ok(ability);
    }
    if let Some(ability) = turn_start_land_damage(index, operation)? {
        return Ok(ability);
    }
    if let Some(ability) = end_step_trigger(index, operation)? {
        return Ok(ability);
    }
    if let Some(ability) = state_sacrifice_trigger(index, operation)? {
        return Ok(ability);
    }
    if let Some(ability) = super::clockwork::trigger(index, operation)? {
        return Ok(ability);
    }
    if let Some(ability) = super::scavenging::trigger(index, operation)? {
        return Ok(ability);
    }
    if let Some(ability) = super::living_artifact::trigger(index, operation)? {
        return Ok(ability);
    }
    if let Some(ability) = super::copy::structured_trigger(index, operation)? {
        return Ok(ability);
    }
    if let Some(ability) = combat_block_trigger(index, operation)? {
        return Ok(ability);
    }
    if let ("upkeep_attached_controller_damage", [amount]) = (
        operation.operation_key.as_str(),
        operation.operands.as_slice(),
    ) {
        return Ok(StructuredAbility {
            face_index: 0,
            ordinal: ability_ordinal(index)?,
            ast: step_trigger_ast(
                TriggerStep::Upkeep,
                TriggerControllerScope::Any,
                SourceTapCondition::Any,
                EffectSpec::UpkeepAttachedControllerDamage {
                    amount: positive_i64_operand(amount, "local trigger damage amount")?,
                },
            ),
        });
    }
    zone_change::decode(index, operation)
}
include!("trigger_upkeep_sacrifice.rs");

fn source_entry_library_action(
    index: usize,
    operation: &proto::TypedOperation,
) -> Result<Option<StructuredAbility>, ComplianceError> {
    let effect = match (
        operation.operation_key.as_str(),
        operation.operands.as_slice(),
    ) {
        ("source_enters_draw_card", []) => {
            EffectSpec::Primitive(vizier_content_magic::EffectPrimitive::Draw {
                count: vizier_content_magic::NumberExpr::Constant(1),
                recipient: EffectRecipient::AbilityController,
            })
        }
        ("source_enters_explore", []) => EffectSpec::Explore,
        ("source_enters_scry", [count]) => super::scry::effect(count)?,
        ("source_enters_scry", _) => {
            return Err(ComplianceError::invalid("entry scry requires one count"));
        }
        _ => return Ok(None),
    };
    Ok(Some(StructuredAbility {
        face_index: 0,
        ordinal: ability_ordinal(index)?,
        ast: source_entry_trigger_ast(None, vec![effect]),
    }))
}

fn source_death_draw(
    index: usize,
    operation: &proto::TypedOperation,
) -> Result<Option<StructuredAbility>, ComplianceError> {
    let ("source_dies_draw", [count]) = (
        operation.operation_key.as_str(),
        operation.operands.as_slice(),
    ) else {
        return Ok(None);
    };
    Ok(Some(StructuredAbility {
        face_index: 0,
        ordinal: ability_ordinal(index)?,
        ast: source_death_trigger_ast(EffectSpec::TriggerPlayerDraw {
            player: TriggerPlayer::AbilityController,
            count: positive_u32_operand(count, "local source-death draw count")?,
        }),
    }))
}

fn source_death_add_mana(
    index: usize,
    operation: &proto::TypedOperation,
) -> Result<Option<StructuredAbility>, ComplianceError> {
    let ("source_dies_add_mana", [kind, amount]) = (
        operation.operation_key.as_str(),
        operation.operands.as_slice(),
    ) else {
        return Ok(None);
    };
    Ok(Some(StructuredAbility {
        face_index: 0,
        ordinal: ability_ordinal(index)?,
        ast: source_death_trigger_ast(EffectSpec::TriggerPlayerChange {
            effect: TriggerEffect::AddMana {
                player: TriggerPlayer::AbilityController,
                color: mana_kind_operand(kind)?,
                amount: positive_u32_operand(amount, "local source-death mana amount")?,
            },
        }),
    }))
}

fn source_death_schedule_token(
    index: usize,
    operation: &proto::TypedOperation,
) -> Result<Option<StructuredAbility>, ComplianceError> {
    if operation.operation_key != "source_dies_schedule_token_next_end_step" {
        return Ok(None);
    }
    let (count, token) = super::token::spec(&operation.operands)?;
    Ok(Some(StructuredAbility {
        face_index: 0,
        ordinal: ability_ordinal(index)?,
        ast: source_death_trigger_ast(EffectSpec::ScheduleEffect {
            unless_paid: None,
            boundary: vizier_content_magic::ScheduleBoundaryKind::any(
                vizier_content_magic::ScheduleStep::End,
            ),
            effect: vizier_content_magic::ScheduledPayload::Resolve(Box::new(
                EffectSpec::CreateToken {
                    count: vizier_content_magic::ResolutionNumberExpression::Constant(i64::from(
                        count,
                    )),
                    token,
                },
            )),
        }),
    }))
}

fn combat_block_trigger(
    index: usize,
    operation: &proto::TypedOperation,
) -> Result<Option<StructuredAbility>, ComplianceError> {
    let ("combat_block_delayed_destroy", [source_role, relation, subtype]) = (
        operation.operation_key.as_str(),
        operation.operands.as_slice(),
    ) else {
        return Ok(None);
    };
    Ok(Some(StructuredAbility {
        face_index: 0,
        ordinal: ability_ordinal(index)?,
        ast: trigger_ast(
            TriggerSpec {
                event: TriggerEventKind::CombatBlock,
                step: None,
                source_tap_condition: SourceTapCondition::Any,
                additional_events: Vec::new(),
                activation_cost_filter: vizier_content_magic::TriggerActivationCostFilter::Any,
                activation_kind_filter: vizier_content_magic::TriggerActivationKindFilter::Any,
                observation_condition: None,
                intervening_condition: None,
                from_zone: None,
                to_zone: None,
                zone_change_reason: vizier_content_magic::ZoneChangeReasonFilter::Any,
                object_filter: Some(match rule_key_operand(relation) {
                    Some("subtype") => {
                        TargetSpecPredicate::PermanentSubtype(target_subtype_operand(subtype)?)
                    }
                    Some("non_subtype") => TargetSpecPredicate::PermanentWithoutSubtype(
                        target_subtype_operand(subtype)?,
                    ),
                    _ => {
                        return Err(ComplianceError::invalid(
                            "local combat trigger has an invalid subtype relation",
                        ));
                    }
                }),
                controller_scope: TriggerControllerScope::Any,
                exclude_source: false,
                subject: match rule_key_operand(source_role) {
                    Some("either") => TriggerSubject::Any,
                    Some("attacker") => TriggerSubject::CombatAttacker,
                    Some("blocker") => TriggerSubject::CombatBlocker,
                    _ => {
                        return Err(ComplianceError::invalid(
                            "local combat trigger has an invalid source role",
                        ));
                    }
                },
                resolution_payment: None,
                resolution_sacrifice: None,
            },
            EffectSpec::CreateDelayedDestroy,
        ),
    }))
}

fn state_sacrifice_trigger(
    index: usize,
    operation: &proto::TypedOperation,
) -> Result<Option<StructuredAbility>, ComplianceError> {
    let mut selector = vizier_content_magic::ObjectSetSelector {
        region: vizier_content_magic::RegionKind::Battlefield,
        region_owner: None,
        owner: None,
        controller: Some(vizier_content_magic::EffectRecipient::AbilityController),
        color: None,
        color_negated: false,
        permanent_types: Vec::new(),
        required_subtypes: Vec::new(),
        excluded_subtypes: Vec::new(),
        excluded_keywords: Vec::new(),
        nontoken: false,
        tapped: None,
        tap_history: vizier_content_magic::ObjectSetTapHistory::Any,
        original_expansion: None,
        exclude_source: false,
    };
    match (
        operation.operation_key.as_str(),
        operation.operands.as_slice(),
    ) {
        ("state_no_controlled_subtype_sacrifice_source", [subtype]) => {
            selector
                .required_subtypes
                .push(target_subtype_operand(subtype)?);
        }
        ("state_no_controlled_card_type_sacrifice_source", [permanent_type]) => {
            selector
                .permanent_types
                .push(permanent_type_operand(permanent_type)?);
        }
        ("state_no_permanents_sacrifice_source", [permanent_type]) => {
            selector
                .permanent_types
                .push(permanent_type_operand(permanent_type)?);
            selector.controller = None;
        }
        _ => return Ok(None),
    }
    Ok(Some(StructuredAbility {
        face_index: 0,
        ordinal: ability_ordinal(index)?,
        ast: trigger_ast(
            TriggerSpec {
                event: TriggerEventKind::StateTrigger,
                step: None,
                source_tap_condition: SourceTapCondition::Any,
                additional_events: Vec::new(),
                activation_cost_filter: vizier_content_magic::TriggerActivationCostFilter::Any,
                activation_kind_filter: vizier_content_magic::TriggerActivationKindFilter::Any,
                observation_condition: Some(
                    vizier_content_magic::TriggerObservationCondition::PermanentSet(
                        vizier_content_magic::EffectCondition::Not(Box::new(
                            vizier_content_magic::EffectCondition::ObjectSetNonEmpty(Box::new(
                                selector,
                            )),
                        )),
                    ),
                ),
                intervening_condition: None,
                from_zone: None,
                to_zone: None,
                zone_change_reason: vizier_content_magic::ZoneChangeReasonFilter::Any,
                object_filter: None,
                controller_scope: TriggerControllerScope::SourceController,
                exclude_source: false,
                subject: TriggerSubject::Any,
                resolution_payment: None,
                resolution_sacrifice: None,
            },
            EffectSpec::MoveSourceToOwnerGraveyardAsSacrifice,
        ),
    }))
}

fn lich_trigger(
    index: usize,
    operation: &proto::TypedOperation,
) -> Result<Option<StructuredAbility>, ComplianceError> {
    let ast = match (
        operation.operation_key.as_str(),
        operation.operands.as_slice(),
    ) {
        ("controller_dealt_damage_sacrifice_nontoken_permanents_or_lose", []) => {
            damage_trigger_ast(
                TriggerSubject::DamageRecipientController,
                None,
                EffectSpec::ControllerSacrificesNontokenPermanentsOrLoses,
            )
        }
        ("source_to_graveyard_controller_loses_game", []) => {
            source_death_trigger_ast(EffectSpec::PlayerLosesGame {
                recipient: EffectRecipient::AbilityController,
            })
        }
        _ => return Ok(None),
    };
    Ok(Some(StructuredAbility {
        face_index: 0,
        ordinal: ability_ordinal(index)?,
        ast,
    }))
}

fn direct_upkeep_trigger(
    index: usize,
    operation: &proto::TypedOperation,
) -> Result<Option<StructuredAbility>, ComplianceError> {
    let ast = match (
        operation.operation_key.as_str(),
        operation.operands.as_slice(),
    ) {
        ("upkeep_attached_controller_any_mana_prevent_damage", [amount]) => {
            step_trigger_with_resolution_ast(
                TriggerControllerScope::Any,
                Some(vizier_content_magic::ResolutionPaymentSpec {
                    cost: vizier_content_magic::ResolutionPaymentCostSpec::AnyAmount,
                    payer: TriggerPlayer::ActivePlayer,
                    effect_on: vizier_content_magic::ResolutionPaymentOutcome::Paid,
                    repetition: vizier_content_magic::ResolutionPaymentRepetition::Once,
                    preparation_effects: Vec::new(),
                    alternate_effects: Vec::new(),
                }),
                None,
                EffectSpec::UpkeepAttachedControllerDamagePreventedByPayment {
                    amount: positive_i64_operand(amount, "local prevented damage amount")?,
                },
            )
        }
        ("upkeep_controller_sacrifice_another_creature_or_damage", [amount]) => {
            step_trigger_with_resolution_ast(
                TriggerControllerScope::SourceController,
                None,
                Some(vizier_content_magic::ResolutionSacrificeSpec {
                    unless_opponent_counters: None,
                    predicate: TargetSpecPredicate::PermanentTypes(vec![PermanentType::Creature]),
                    controller: TriggerPlayer::AbilityController,
                    chooser: vizier_content_magic::ResolutionSacrificeChooser::Controller,
                    exclude_source: true,
                    source_only: false,
                    minimum: 1,
                    effect_on: vizier_content_magic::ResolutionSacrificeOutcome::Unavailable,
                }),
                EffectSpec::TriggerPlayerChange {
                    effect: TriggerEffect::DealDamage {
                        player: TriggerPlayer::AbilityController,
                        amount: positive_i64_operand(amount, "local fallback damage amount")?,
                    },
                },
            )
        }
        _ => return Ok(None),
    };
    Ok(Some(StructuredAbility {
        face_index: 0,
        ordinal: ability_ordinal(index)?,
        ast,
    }))
}

fn active_player_damage(
    index: usize,
    operation: &proto::TypedOperation,
) -> Result<Option<StructuredAbility>, ComplianceError> {
    let ("upkeep_active_player_damage", [amount]) = (
        operation.operation_key.as_str(),
        operation.operands.as_slice(),
    ) else {
        return Ok(None);
    };
    Ok(Some(StructuredAbility {
        face_index: 0,
        ordinal: ability_ordinal(index)?,
        ast: step_trigger_ast(
            TriggerStep::Upkeep,
            TriggerControllerScope::Any,
            SourceTapCondition::Any,
            EffectSpec::TriggerPlayerChange {
                effect: TriggerEffect::DealDamage {
                    player: TriggerPlayer::ActivePlayer,
                    amount: positive_i64_operand(amount, "local trigger damage amount")?,
                },
            },
        ),
    }))
}

fn chosen_player_hand_damage(
    index: usize,
    operation: &proto::TypedOperation,
) -> Result<Option<StructuredAbility>, ComplianceError> {
    let ("chosen_player_upkeep_damage_cards_in_hand_minus", [minus]) = (
        operation.operation_key.as_str(),
        operation.operands.as_slice(),
    ) else {
        return Ok(None);
    };
    let minus = super::integer_operand(minus)?;
    if minus < 0 {
        return Err(ComplianceError::invalid(
            "local hand damage subtraction cannot be negative",
        ));
    }
    Ok(Some(StructuredAbility {
        face_index: 0,
        ordinal: ability_ordinal(index)?,
        ast: step_trigger_ast(
            TriggerStep::Upkeep,
            TriggerControllerScope::ChosenPlayer,
            SourceTapCondition::Any,
            EffectSpec::TriggerPlayerChange {
                effect: TriggerEffect::PlayerChangeByHandSize {
                    player: TriggerPlayer::ActivePlayer,
                    proposal: ProposalKind::Damage,
                    difference: HandSizeDifference::HandSizeMinus(minus),
                },
            },
        ),
    }))
}

fn turn_start_land_damage(
    index: usize,
    operation: &proto::TypedOperation,
) -> Result<Option<StructuredAbility>, ComplianceError> {
    if operation.operation_key != "upkeep_active_player_damage_equal_to_turn_start_untapped_lands" {
        return Ok(None);
    }
    if !operation.operands.is_empty() {
        return Err(ComplianceError::invalid(
            "local turn-start land damage takes no operands",
        ));
    }
    Ok(Some(StructuredAbility {
        face_index: 0,
        ordinal: ability_ordinal(index)?,
        ast: step_trigger_ast(
            TriggerStep::Upkeep,
            TriggerControllerScope::Any,
            SourceTapCondition::Any,
            EffectSpec::TriggerPlayerChange {
                effect: TriggerEffect::DealDamageEqualToUntappedLandsAtTurnStart {
                    player: TriggerPlayer::ActivePlayer,
                },
            },
        ),
    }))
}

fn end_step_trigger(
    index: usize,
    operation: &proto::TypedOperation,
) -> Result<Option<StructuredAbility>, ComplianceError> {
    let ("end_step_no_permanents_sacrifice_source", [permanent_type]) = (
        operation.operation_key.as_str(),
        operation.operands.as_slice(),
    ) else {
        return Ok(None);
    };
    Ok(Some(StructuredAbility {
        face_index: 0,
        ordinal: ability_ordinal(index)?,
        ast: trigger_ast(
            TriggerSpec {
                event: TriggerEventKind::StepOrPhase,
                step: Some(TriggerStep::End),
                source_tap_condition: SourceTapCondition::Any,
                additional_events: Vec::new(),
                activation_cost_filter: vizier_content_magic::TriggerActivationCostFilter::Any,
                activation_kind_filter: vizier_content_magic::TriggerActivationKindFilter::Any,
                observation_condition: None,
                intervening_condition: Some(TriggerConditionSpec::NoPermanents {
                    permanent_types: vec![permanent_type_operand(permanent_type)?],
                }),
                from_zone: None,
                to_zone: None,
                zone_change_reason: vizier_content_magic::ZoneChangeReasonFilter::Any,
                object_filter: None,
                controller_scope: TriggerControllerScope::SourceController,
                exclude_source: false,
                subject: TriggerSubject::Any,
                resolution_payment: None,
                resolution_sacrifice: None,
            },
            EffectSpec::MoveSourceToOwnerGraveyardAsSacrifice,
        ),
    }))
}

fn attached_controller_untap_payment(
    index: usize,
    operation: &proto::TypedOperation,
) -> Result<Option<StructuredAbility>, ComplianceError> {
    let ("upkeep_attached_controller_may_pay_untap", [generic]) = (
        operation.operation_key.as_str(),
        operation.operands.as_slice(),
    ) else {
        return Ok(None);
    };
    let generic = u32::try_from(positive_i64_operand(
        generic,
        "local optional payment amount",
    )?)
    .map_err(|_| ComplianceError::invalid("local optional payment amount is too large"))?;
    Ok(Some(StructuredAbility {
        face_index: 0,
        ordinal: ability_ordinal(index)?,
        ast: step_trigger_with_payment_ast(
            TriggerControllerScope::Any,
            TriggerPlayer::ActivePlayer,
            ManaCostExpr {
                symbols: vec![ManaSymbol::Generic(generic)],
            },
            EffectSpec::SetTapped {
                tapped: false,
                recipient: vizier_content_magic::EffectRecipient::AttachedObject,
            },
        ),
    }))
}

fn attached_controller_life_payment(
    index: usize,
    operation: &proto::TypedOperation,
) -> Result<Option<StructuredAbility>, ComplianceError> {
    if operation.operation_key != "upkeep_attached_controller_may_pay_gain_life" {
        return Ok(None);
    }
    let Some((amount, cost)) = operation.operands.split_first() else {
        return Err(ComplianceError::invalid(
            "local attached-controller life payment requires life and mana operands",
        ));
    };
    Ok(Some(StructuredAbility {
        face_index: 0,
        ordinal: ability_ordinal(index)?,
        ast: step_trigger_with_payment_ast(
            TriggerControllerScope::AttachedController,
            TriggerPlayer::ActivePlayer,
            fixed_mana_cost(cost)?,
            EffectSpec::TriggerPlayerChange {
                effect: TriggerEffect::GainLife {
                    player: TriggerPlayer::ActivePlayer,
                    amount: positive_i64_operand(amount, "local triggered life gain")?,
                },
            },
        ),
    }))
}

fn active_player_basic_land_damage(
    index: usize,
    operation: &proto::TypedOperation,
) -> Result<Option<StructuredAbility>, ComplianceError> {
    let ("upkeep_active_player_damage_equal_to_controlled_basic_land", [land_type]) = (
        operation.operation_key.as_str(),
        operation.operands.as_slice(),
    ) else {
        return Ok(None);
    };
    Ok(Some(StructuredAbility {
        face_index: 0,
        ordinal: ability_ordinal(index)?,
        ast: step_trigger_ast(
            TriggerStep::Upkeep,
            TriggerControllerScope::Any,
            SourceTapCondition::Any,
            EffectSpec::TriggerPlayerChange {
                effect: TriggerEffect::DealDamageEqualToControlledBasicLands {
                    player: TriggerPlayer::ActivePlayer,
                    land_type: super::basic_land::operand(land_type)?,
                },
            },
        ),
    }))
}

fn source_enters_attached(
    index: usize,
    operation: &proto::TypedOperation,
) -> Result<Option<StructuredAbility>, ComplianceError> {
    if let ("source_enters_attached_keyword_damage_and_removal", [keyword, amount]) = (
        operation.operation_key.as_str(),
        operation.operands.as_slice(),
    ) {
        let keyword = granted_keyword_operand(keyword)?;
        return Ok(Some(StructuredAbility {
            face_index: 0,
            ordinal: ability_ordinal(index)?,
            ast: source_entry_trigger_ast(
                Some(TriggerConditionSpec::AttachedObjectHasKeyword { keyword }),
                vec![
                    EffectSpec::Primitive(vizier_content_magic::EffectPrimitive::DealDamage {
                        kind: (),
                        amount: vizier_content_magic::NumberExpr::Constant(positive_i64_operand(
                            amount,
                            "local trigger damage amount",
                        )?),
                        recipient: vizier_content_magic::EffectRecipient::AttachedObject,
                    }),
                    EffectSpec::RemoveKeywordFromAttachedWhileSource { keyword },
                ],
            ),
        }));
    }
    let ("source_enters_set_attached_tapped", [tapped]) = (
        operation.operation_key.as_str(),
        operation.operands.as_slice(),
    ) else {
        return Ok(None);
    };
    Ok(Some(StructuredAbility {
        face_index: 0,
        ordinal: ability_ordinal(index)?,
        ast: source_entry_trigger_ast(
            None,
            vec![EffectSpec::SetTapped {
                tapped: boolean_operand(tapped)?,
                recipient: vizier_content_magic::EffectRecipient::AttachedObject,
            }],
        ),
    }))
}

fn source_death_cleanup(
    index: usize,
    operation: &proto::TypedOperation,
) -> Result<Option<StructuredAbility>, ComplianceError> {
    if operation.operation_key != "source_dies_arm_counter_cleanup" {
        return Ok(None);
    }
    let [counter] = operation.operands.as_slice() else {
        return Err(ComplianceError::invalid(
            "local source-death cleanup requires a counter operand",
        ));
    };
    if rule_key_operand(counter) != Some("mire") {
        return Err(ComplianceError::unsupported(
            "local source-death cleanup currently supports mire counters",
        ));
    }
    Ok(Some(StructuredAbility {
        face_index: 0,
        ordinal: ability_ordinal(index)?,
        ast: AbilityAst::TriggeredEffects {
            trigger: Box::new(vizier_content_magic::TriggerSpec {
                event: vizier_content_magic::TriggerEventKind::ZoneChange,
                step: None,
                source_tap_condition: SourceTapCondition::Any,
                additional_events: Vec::new(),
                activation_cost_filter: vizier_content_magic::TriggerActivationCostFilter::Any,
                activation_kind_filter: vizier_content_magic::TriggerActivationKindFilter::Any,
                observation_condition: None,
                intervening_condition: None,
                from_zone: Some(vizier_content_magic::AbilityZone::Battlefield),
                to_zone: Some(vizier_content_magic::AbilityZone::Graveyard),
                zone_change_reason: vizier_content_magic::ZoneChangeReasonFilter::Any,
                object_filter: None,
                controller_scope: TriggerControllerScope::Any,
                exclude_source: false,
                subject: TriggerSubject::Source,
                resolution_payment: None,
                resolution_sacrifice: None,
            }),
            active_zones: vec![vizier_content_magic::AbilityZone::Battlefield],
            targets: Vec::new(),
            mode_choice: None,
            effects: vec![vizier_content_magic::EffectSpec::ArmCounterCleanup {
                counter: vizier_content_magic::CounterKind::Mire,
            }],
            duration: None,
        },
    }))
}

fn source_death_destroy_related(
    index: usize,
    operation: &proto::TypedOperation,
) -> Result<Option<StructuredAbility>, ComplianceError> {
    if operation.operation_key != "source_dies_destroy_related" {
        return Ok(None);
    }
    let [relation, regeneration_allowed] = operation.operands.as_slice() else {
        return Err(ComplianceError::invalid(
            "local related-object destruction requires a relation and regeneration policy",
        ));
    };
    if rule_key_operand(relation) != Some("combat_opponent") {
        return Err(ComplianceError::unsupported(
            "local related-object destruction requires a supported relation kind",
        ));
    }
    Ok(Some(StructuredAbility {
        face_index: 0,
        ordinal: ability_ordinal(index)?,
        ast: source_death_trigger_ast(EffectSpec::DestroyRelatedObjects {
            selector: vizier_content_magic::RelatedObjectSetSelector {
                subject: vizier_content_magic::EffectRecipient::Source,
                relation: vizier_content_magic::ObjectRelationKind::CombatOpponent,
                filters: Vec::new(),
            },
            regeneration_allowed: boolean_operand(regeneration_allowed)?,
        }),
    }))
}

fn source_owner_life_loss(
    index: usize,
    operation: &proto::TypedOperation,
) -> Result<Option<StructuredAbility>, ComplianceError> {
    if operation.operation_key != "source_dies_owner_loses_half_life_rounded_up" {
        return Ok(None);
    }
    if !operation.operands.is_empty() {
        return Err(ComplianceError::invalid(
            "local source-owner half-life loss takes no operands",
        ));
    }
    Ok(Some(StructuredAbility {
        face_index: 0,
        ordinal: ability_ordinal(index)?,
        ast: source_death_trigger_ast(EffectSpec::SourceOwnerLosesHalfLifeRoundedUp),
    }))
}

fn attached_death_trigger(
    index: usize,
    operation: &proto::TypedOperation,
) -> Result<Option<StructuredAbility>, ComplianceError> {
    if operation.operation_key != "attached_creature_dies_damage_toughness"
        || !operation.operands.is_empty()
    {
        return Ok(None);
    }
    Ok(Some(StructuredAbility {
        face_index: 0,
        ordinal: ability_ordinal(index)?,
        ast: trigger_ast(
            TriggerSpec {
                event: TriggerEventKind::ZoneChange,
                step: None,
                source_tap_condition: SourceTapCondition::Any,
                additional_events: Vec::new(),
                activation_cost_filter: vizier_content_magic::TriggerActivationCostFilter::Any,
                activation_kind_filter: vizier_content_magic::TriggerActivationKindFilter::Any,
                observation_condition: None,
                intervening_condition: None,
                from_zone: Some(vizier_content_magic::AbilityZone::Battlefield),
                to_zone: Some(vizier_content_magic::AbilityZone::Graveyard),
                zone_change_reason: vizier_content_magic::ZoneChangeReasonFilter::Any,
                object_filter: Some(TargetSpecPredicate::PermanentTypes(vec![
                    vizier_content_magic::PermanentType::Creature,
                ])),
                controller_scope: TriggerControllerScope::Any,
                exclude_source: false,
                subject: TriggerSubject::AttachedObject,
                resolution_payment: None,
                resolution_sacrifice: None,
            },
            EffectSpec::TriggerPlayerChange {
                effect: TriggerEffect::DamageSubjectControllerEqualToToughness,
            },
        ),
    }))
}

fn damage_history_trigger(
    index: usize,
    operation: &proto::TypedOperation,
) -> Result<Option<StructuredAbility>, ComplianceError> {
    if operation.operation_key != "creature_damaged_by_source_dies_put_counter"
        || !operation.operands.is_empty()
    {
        return Ok(None);
    }
    Ok(Some(StructuredAbility {
        face_index: 0,
        ordinal: ability_ordinal(index)?,
        ast: trigger_ast(
            TriggerSpec {
                event: TriggerEventKind::ZoneChange,
                step: None,
                source_tap_condition: SourceTapCondition::Any,
                additional_events: Vec::new(),
                activation_cost_filter: vizier_content_magic::TriggerActivationCostFilter::Any,
                activation_kind_filter: vizier_content_magic::TriggerActivationKindFilter::Any,
                observation_condition: None,
                intervening_condition: None,
                from_zone: Some(vizier_content_magic::AbilityZone::Battlefield),
                to_zone: Some(vizier_content_magic::AbilityZone::Graveyard),
                zone_change_reason: vizier_content_magic::ZoneChangeReasonFilter::Any,
                object_filter: Some(TargetSpecPredicate::PermanentTypes(vec![
                    vizier_content_magic::PermanentType::Creature,
                ])),
                controller_scope: TriggerControllerScope::Any,
                exclude_source: false,
                subject: TriggerSubject::DamagedBySourceThisTurn,
                resolution_payment: None,
                resolution_sacrifice: None,
            },
            EffectSpec::TriggerPlayerChange {
                effect: TriggerEffect::PutPlusOneCounterOnSource,
            },
        ),
    }))
}

fn damage_to_source_trigger(
    index: usize,
    operation: &proto::TypedOperation,
) -> Result<Option<StructuredAbility>, ComplianceError> {
    if operation.operation_key != "source_is_dealt_damage_put_counter"
        || !operation.operands.is_empty()
    {
        return Ok(None);
    }
    Ok(Some(StructuredAbility {
        face_index: 0,
        ordinal: ability_ordinal(index)?,
        ast: damage_trigger_ast(
            TriggerSubject::DamageRecipientSource,
            None,
            EffectSpec::TriggerPlayerChange {
                effect: TriggerEffect::PutPlusOneCounterOnSource,
            },
        ),
    }))
}

fn permanent_death_payment_trigger(
    index: usize,
    operation: &proto::TypedOperation,
) -> Result<Option<StructuredAbility>, ComplianceError> {
    if operation.operation_key != "permanent_dies_controller_may_pay_gain_life" {
        return Ok(None);
    }
    let [permanent_type, amount, cost @ ..] = operation.operands.as_slice() else {
        return Err(ComplianceError::invalid(
            "local permanent-death payment requires type, life, and mana operands",
        ));
    };
    Ok(Some(StructuredAbility {
        face_index: 0,
        ordinal: ability_ordinal(index)?,
        ast: trigger_ast(
            TriggerSpec {
                event: TriggerEventKind::ZoneChange,
                step: None,
                source_tap_condition: SourceTapCondition::Any,
                additional_events: Vec::new(),
                activation_cost_filter: vizier_content_magic::TriggerActivationCostFilter::Any,
                activation_kind_filter: vizier_content_magic::TriggerActivationKindFilter::Any,
                observation_condition: None,
                intervening_condition: None,
                from_zone: Some(vizier_content_magic::AbilityZone::Battlefield),
                to_zone: Some(vizier_content_magic::AbilityZone::Graveyard),
                zone_change_reason: vizier_content_magic::ZoneChangeReasonFilter::Any,
                object_filter: Some(TargetSpecPredicate::PermanentTypes(vec![
                    permanent_type_operand(permanent_type)?,
                ])),
                controller_scope: TriggerControllerScope::Any,
                exclude_source: false,
                subject: TriggerSubject::Any,
                resolution_payment: Some(vizier_content_magic::ResolutionPaymentSpec {
                    cost: vizier_content_magic::ResolutionPaymentCostSpec::Fixed(fixed_mana_cost(
                        cost,
                    )?),
                    payer: TriggerPlayer::AbilityController,
                    effect_on: vizier_content_magic::ResolutionPaymentOutcome::Paid,
                    repetition: vizier_content_magic::ResolutionPaymentRepetition::Once,
                    preparation_effects: Vec::new(),
                    alternate_effects: Vec::new(),
                }),
                resolution_sacrifice: None,
            },
            EffectSpec::TriggerPlayerChange {
                effect: TriggerEffect::GainLife {
                    player: TriggerPlayer::AbilityController,
                    amount: positive_i64_operand(amount, "local trigger life amount")?,
                },
            },
        ),
    }))
}

fn attack_payment_trigger(
    index: usize,
    operation: &proto::TypedOperation,
) -> Result<Option<StructuredAbility>, ComplianceError> {
    if operation.operation_key != "source_attacks_controller_pay_or_damage" {
        return Ok(None);
    }
    let Some((amount, cost)) = operation.operands.split_first() else {
        return Err(ComplianceError::invalid(
            "local attack payment requires damage and mana operands",
        ));
    };
    Ok(Some(StructuredAbility {
        face_index: 0,
        ordinal: ability_ordinal(index)?,
        ast: trigger_ast(
            TriggerSpec {
                event: TriggerEventKind::AttackersDeclared,
                step: None,
                source_tap_condition: SourceTapCondition::Any,
                additional_events: Vec::new(),
                activation_cost_filter: vizier_content_magic::TriggerActivationCostFilter::Any,
                activation_kind_filter: vizier_content_magic::TriggerActivationKindFilter::Any,
                observation_condition: None,
                intervening_condition: None,
                from_zone: None,
                to_zone: None,
                zone_change_reason: vizier_content_magic::ZoneChangeReasonFilter::Any,
                object_filter: None,
                controller_scope: TriggerControllerScope::Any,
                exclude_source: false,
                subject: TriggerSubject::Source,
                resolution_payment: Some(vizier_content_magic::ResolutionPaymentSpec {
                    cost: vizier_content_magic::ResolutionPaymentCostSpec::Fixed(fixed_mana_cost(
                        cost,
                    )?),
                    payer: TriggerPlayer::AbilityController,
                    effect_on: vizier_content_magic::ResolutionPaymentOutcome::Declined,
                    repetition: vizier_content_magic::ResolutionPaymentRepetition::Once,
                    preparation_effects: Vec::new(),
                    alternate_effects: Vec::new(),
                }),
                resolution_sacrifice: None,
            },
            EffectSpec::TriggerPlayerChange {
                effect: TriggerEffect::DealDamage {
                    player: TriggerPlayer::AbilityController,
                    amount: positive_i64_operand(amount, "local unpaid damage amount")?,
                },
            },
        ),
    }))
}

fn land_mana_damage_trigger(
    index: usize,
    operation: &proto::TypedOperation,
) -> Result<Option<StructuredAbility>, ComplianceError> {
    let ("land_tapped_for_mana_damage_player", [amount]) = (
        operation.operation_key.as_str(),
        operation.operands.as_slice(),
    ) else {
        return Ok(None);
    };
    Ok(Some(StructuredAbility {
        face_index: 0,
        ordinal: ability_ordinal(index)?,
        ast: mana_activation_ast(
            TargetSpecPredicate::PermanentTypes(vec![PermanentType::Land]),
            TriggerSubject::Any,
            EffectSpec::TriggerPlayerChange {
                effect: TriggerEffect::DealDamage {
                    player: TriggerPlayer::ActivePlayer,
                    amount: positive_i64_operand(amount, "local mana-trigger damage amount")?,
                },
            },
        ),
    }))
}

fn mana_activation_trigger(
    index: usize,
    operation: &proto::TypedOperation,
) -> Result<Option<StructuredAbility>, ComplianceError> {
    if let Some(ability) = land_mana_damage_trigger(index, operation)? {
        return Ok(Some(ability));
    }
    if let Some(ability) = attached_land_mana_trigger(index, operation)? {
        return Ok(Some(ability));
    }
    if let Some(ability) = produced_kind_mana_trigger(index, operation)? {
        return Ok(Some(ability));
    }
    land_subtype_mana_trigger(index, operation)
}

fn attached_land_mana_trigger(
    index: usize,
    operation: &proto::TypedOperation,
) -> Result<Option<StructuredAbility>, ComplianceError> {
    let ("attached_land_tapped_for_mana_add_player", [color, amount]) = (
        operation.operation_key.as_str(),
        operation.operands.as_slice(),
    ) else {
        return Ok(None);
    };
    Ok(Some(StructuredAbility {
        face_index: 0,
        ordinal: ability_ordinal(index)?,
        ast: mana_activation_ast(
            TargetSpecPredicate::PermanentTypes(vec![PermanentType::Land]),
            TriggerSubject::AttachedObject,
            EffectSpec::TriggerPlayerChange {
                effect: TriggerEffect::AddMana {
                    player: TriggerPlayer::ActivePlayer,
                    color: color_operand(color)?,
                    amount: positive_u32_operand(amount, "local triggered mana amount")?,
                },
            },
        ),
    }))
}

fn produced_kind_mana_trigger(
    index: usize,
    operation: &proto::TypedOperation,
) -> Result<Option<StructuredAbility>, ComplianceError> {
    let ("land_tapped_for_mana_add_player_produced_kind", [amount]) = (
        operation.operation_key.as_str(),
        operation.operands.as_slice(),
    ) else {
        return Ok(None);
    };
    Ok(Some(StructuredAbility {
        face_index: 0,
        ordinal: ability_ordinal(index)?,
        ast: mana_activation_ast(
            TargetSpecPredicate::PermanentTypes(vec![PermanentType::Land]),
            TriggerSubject::Any,
            EffectSpec::TriggerPlayerChange {
                effect: TriggerEffect::AddManaOfProducedKind {
                    player: TriggerPlayer::ActivePlayer,
                    amount: positive_u32_operand(amount, "local produced-kind mana amount")?,
                },
            },
        ),
    }))
}

fn land_subtype_mana_trigger(
    index: usize,
    operation: &proto::TypedOperation,
) -> Result<Option<StructuredAbility>, ComplianceError> {
    let ("land_subtype_tapped_for_mana_add_player", [subtype, color, amount]) = (
        operation.operation_key.as_str(),
        operation.operands.as_slice(),
    ) else {
        return Ok(None);
    };
    Ok(Some(StructuredAbility {
        face_index: 0,
        ordinal: ability_ordinal(index)?,
        ast: mana_activation_ast(
            TargetSpecPredicate::PermanentSubtype(target_subtype_operand(subtype)?),
            TriggerSubject::Any,
            EffectSpec::TriggerPlayerChange {
                effect: TriggerEffect::AddMana {
                    player: TriggerPlayer::ActivePlayer,
                    color: color_operand(color)?,
                    amount: positive_u32_operand(amount, "local land-subtype mana amount")?,
                },
            },
        ),
    }))
}

fn mana_activation_ast(
    object_filter: TargetSpecPredicate,
    subject: TriggerSubject,
    effect: EffectSpec,
) -> AbilityAst {
    AbilityAst::TriggeredEffects {
        trigger: Box::new(TriggerSpec {
            event: TriggerEventKind::AbilityActivated,
            step: None,
            source_tap_condition: SourceTapCondition::Any,
            additional_events: Vec::new(),
            activation_cost_filter: vizier_content_magic::TriggerActivationCostFilter::TapsSource,
            activation_kind_filter: vizier_content_magic::TriggerActivationKindFilter::Mana,
            observation_condition: None,
            intervening_condition: None,
            from_zone: None,
            to_zone: None,
            zone_change_reason: vizier_content_magic::ZoneChangeReasonFilter::Any,
            object_filter: Some(object_filter),
            controller_scope: TriggerControllerScope::Any,
            exclude_source: false,
            subject,
            resolution_payment: None,
            resolution_sacrifice: None,
        }),
        active_zones: vec![vizier_content_magic::AbilityZone::Battlefield],
        targets: Vec::new(),
        mode_choice: None,
        effects: vec![effect],
        duration: None,
    }
}

fn attached_permanent_tap_trigger(
    index: usize,
    operation: &proto::TypedOperation,
) -> Result<Option<StructuredAbility>, ComplianceError> {
    let ("attached_permanent_tapped_damage_controller", [amount]) = (
        operation.operation_key.as_str(),
        operation.operands.as_slice(),
    ) else {
        return Ok(None);
    };
    Ok(Some(StructuredAbility {
        face_index: 0,
        ordinal: ability_ordinal(index)?,
        ast: permanent_tap_ast(
            None,
            TriggerControllerScope::Any,
            TriggerSubject::AttachedObject,
            EffectSpec::TriggerPlayerChange {
                effect: TriggerEffect::DealDamage {
                    player: TriggerPlayer::ActivePlayer,
                    amount: positive_i64_operand(amount, "local tap-trigger damage amount")?,
                },
            },
        ),
    }))
}

fn opponent_permanent_tap_trigger(
    index: usize,
    operation: &proto::TypedOperation,
) -> Result<Option<StructuredAbility>, ComplianceError> {
    let ("opponent_permanent_tapped_controller_gain_life", [subtype, amount]) = (
        operation.operation_key.as_str(),
        operation.operands.as_slice(),
    ) else {
        return Ok(None);
    };
    Ok(Some(StructuredAbility {
        face_index: 0,
        ordinal: ability_ordinal(index)?,
        ast: permanent_tap_ast(
            Some(TargetSpecPredicate::PermanentSubtype(
                target_subtype_operand(subtype)?,
            )),
            TriggerControllerScope::OpponentOfSourceController,
            TriggerSubject::Any,
            EffectSpec::TriggerPlayerChange {
                effect: TriggerEffect::GainLife {
                    player: TriggerPlayer::AbilityController,
                    amount: positive_i64_operand(amount, "local tap-trigger life amount")?,
                },
            },
        ),
    }))
}

fn permanent_tap_ast(
    object_filter: Option<TargetSpecPredicate>,
    controller_scope: TriggerControllerScope,
    subject: TriggerSubject,
    effect: EffectSpec,
) -> AbilityAst {
    AbilityAst::TriggeredEffects {
        trigger: Box::new(TriggerSpec {
            event: TriggerEventKind::PermanentTapped,
            step: None,
            source_tap_condition: SourceTapCondition::Any,
            additional_events: Vec::new(),
            activation_cost_filter: vizier_content_magic::TriggerActivationCostFilter::Any,
            activation_kind_filter: vizier_content_magic::TriggerActivationKindFilter::Any,
            observation_condition: None,
            intervening_condition: None,
            from_zone: None,
            to_zone: None,
            zone_change_reason: vizier_content_magic::ZoneChangeReasonFilter::Any,
            object_filter,
            controller_scope,
            exclude_source: false,
            subject,
            resolution_payment: None,
            resolution_sacrifice: None,
        }),
        active_zones: vec![vizier_content_magic::AbilityZone::Battlefield],
        targets: Vec::new(),
        mode_choice: None,
        effects: vec![effect],
        duration: None,
    }
}

fn step_trigger_ast(
    step: TriggerStep,
    controller_scope: TriggerControllerScope,
    source_tap_condition: SourceTapCondition,
    effect: EffectSpec,
) -> AbilityAst {
    trigger_ast(
        step_trigger_spec(step, controller_scope, source_tap_condition),
        effect,
    )
}

fn step_trigger_with_payment_ast(
    controller_scope: TriggerControllerScope,
    payer: TriggerPlayer,
    mana_cost: ManaCostExpr,
    effect: EffectSpec,
) -> AbilityAst {
    step_trigger_with_resolution_ast(
        controller_scope,
        Some(vizier_content_magic::ResolutionPaymentSpec {
            cost: vizier_content_magic::ResolutionPaymentCostSpec::Fixed(mana_cost),
            payer,
            effect_on: vizier_content_magic::ResolutionPaymentOutcome::Paid,
            repetition: vizier_content_magic::ResolutionPaymentRepetition::Once,
            preparation_effects: Vec::new(),
            alternate_effects: Vec::new(),
        }),
        None,
        effect,
    )
}

fn step_trigger_with_resolution_ast(
    controller_scope: TriggerControllerScope,
    resolution_payment: Option<vizier_content_magic::ResolutionPaymentSpec>,
    resolution_sacrifice: Option<vizier_content_magic::ResolutionSacrificeSpec>,
    effect: EffectSpec,
) -> AbilityAst {
    let mut trigger = step_trigger_spec(
        TriggerStep::Upkeep,
        controller_scope,
        SourceTapCondition::Any,
    );
    trigger.resolution_payment = resolution_payment;
    trigger.resolution_sacrifice = resolution_sacrifice;
    trigger_ast(trigger, effect)
}

pub(super) fn step_trigger_spec(
    step: TriggerStep,
    controller_scope: TriggerControllerScope,
    source_tap_condition: SourceTapCondition,
) -> TriggerSpec {
    TriggerSpec {
        event: TriggerEventKind::StepOrPhase,
        additional_events: Vec::new(),
        step: Some(step),
        source_tap_condition,
        activation_cost_filter: vizier_content_magic::TriggerActivationCostFilter::Any,
        activation_kind_filter: vizier_content_magic::TriggerActivationKindFilter::Any,
        observation_condition: None,
        intervening_condition: None,
        from_zone: None,
        to_zone: None,
        zone_change_reason: vizier_content_magic::ZoneChangeReasonFilter::Any,
        object_filter: None,
        controller_scope,
        exclude_source: false,
        subject: TriggerSubject::Any,
        resolution_payment: None,
        resolution_sacrifice: None,
    }
}

fn trigger_ast(trigger: TriggerSpec, effect: EffectSpec) -> AbilityAst {
    trigger_ast_with_effects(trigger, vec![effect])
}

fn trigger_ast_with_effects(trigger: TriggerSpec, effects: Vec<EffectSpec>) -> AbilityAst {
    AbilityAst::TriggeredEffects {
        trigger: Box::new(trigger),
        active_zones: vec![vizier_content_magic::AbilityZone::Battlefield],
        targets: Vec::new(),
        mode_choice: None,
        effects,
        duration: None,
    }
}

#[path = "trigger_builders.rs"]
mod builders;
#[path = "trigger_cumulative_upkeep.rs"]
mod cumulative_upkeep;
pub(super) use builders::damage_trigger_ast;
pub(super) use builders::source_death_trigger_ast;
use builders::source_entry_trigger_ast;

#[path = "trigger_mana_cost.rs"]
pub(super) mod mana_cost;
use mana_cost::{fixed_mana_cost, zone_operand};

#[path = "trigger_upkeep.rs"]
mod upkeep;

#[path = "trigger_keyword.rs"]
mod keyword;

#[path = "trigger_delayed.rs"]
mod delayed;
#[path = "trigger_draw_step.rs"]
mod draw_step;
#[path = "trigger_extremal_destruction.rs"]
mod extremal_destruction;
#[path = "trigger_player_life.rs"]
mod player_life;
#[path = "trigger_random_discard.rs"]
mod random_discard;
