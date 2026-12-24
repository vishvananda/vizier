#[path = "trigger_aura_contract_dispatch.rs"]
mod aura_contract_dispatch;
use aura_contract_dispatch::render_aura_contract;
#[path = "trigger_attachment_damage_contract.rs"]
mod attachment_damage_contract;
use attachment_damage_contract::render_attachment_damage_contract;
use vizier_rules::{ActionKind, Operation, ProgramKind, ProposalKind, RegionKind, SelectorKind};

#[path = "trigger_artifact_name_group_render.rs"]
mod artifact_name_group;
#[path = "trigger_attached_render.rs"]
mod attached;
#[path = "trigger_attached_combat_draw_render.rs"]
mod attached_combat_draw;
#[path = "trigger_attached_combat_graveyard_return_render.rs"]
mod attached_combat_graveyard_return;
#[path = "trigger_attached_combat_life_loss_render.rs"]
mod attached_combat_life_loss;
#[path = "trigger_attached_counter_damage_render.rs"]
mod attached_counter_damage;
#[path = "trigger_attached_damage_bounce_render.rs"]
mod attached_damage_bounce;
#[path = "trigger_attached_damage_control_render.rs"]
mod attached_damage_control;
#[path = "trigger_attached_end_step_damage_render.rs"]
mod attached_end_step_damage;
#[path = "trigger_attached_entry_untap_render.rs"]
mod attached_entry_untap;
#[path = "trigger_attached_land_counter_render.rs"]
mod attached_land_counter;
#[path = "trigger_attached_land_death_return_render.rs"]
mod attached_land_death_return;
#[path = "trigger_attached_object_return_render.rs"]
mod attached_object_return;
#[path = "trigger_attached_player_combat_render.rs"]
mod attached_player_combat;
#[path = "trigger_attached_search_render.rs"]
mod attached_search;
#[path = "trigger_attached_step_copy_token_render.rs"]
mod attached_step_copy_token;
use super::trigger_attached_upkeep_damage_owner_render as attached_upkeep_damage_owner;
#[path = "trigger_attached_upkeep_object_return_render.rs"]
mod attached_upkeep_object_return;
#[path = "trigger_attached_zone_draw_render.rs"]
mod attached_zone_draw;
#[path = "trigger_attacked_controller_render.rs"]
mod attacked_controller;
#[path = "trigger_aura_damage_destroy_render.rs"]
mod aura_damage_destroy;
#[path = "trigger_aura_reincarnation_render.rs"]
mod aura_reincarnation;
#[path = "trigger_aura_upkeep_counter_damage_destroy_render.rs"]
mod aura_upkeep_counter_damage_destroy;
#[path = "trigger_card_damage_render.rs"]
mod card_damage;
#[path = "trigger_combat_destroy_render.rs"]
mod combat_destroy;
#[path = "trigger_combat_destroy_nonblack_render.rs"]
mod combat_destroy_nonblack;
#[path = "trigger_combat_draw_render.rs"]
mod combat_draw;
#[path = "trigger_combat_regeneration_render.rs"]
mod combat_regeneration;
#[path = "combat_role_render.rs"]
mod combat_role;
#[path = "trigger_divided_damage_render.rs"]
mod divided_damage;
#[path = "trigger_end_step_no_attack_sacrifice_render.rs"]
mod end_step_no_attack_sacrifice;
#[path = "trigger_enter_tapped_render.rs"]
mod enter_tapped;
#[path = "trigger_graveyard_combat_damage_render.rs"]
mod graveyard_combat_damage;
#[path = "trigger_optional_damage_draw_render.rs"]
mod optional_damage_draw;
#[path = "trigger_related_keyword_render.rs"]
mod related_keyword;
#[path = "trigger_upkeep_discard_render.rs"]
mod upkeep_discard;

use super::decode::ProgramDecoder;
use crate::{
    AbilityDefinition, AbilitySource, AbilityTrait, DefinitionCatalog, ManaColor, PermanentType,
    ResolutionPaymentCost, ResolutionPaymentOutcome, ResolutionSacrificeChooser,
    ResolutionSacrificeOutcome, TargetPredicate, TriggerConditionDefinition,
    TriggerControllerScope, TriggerEventKind, TriggerPlayer, TriggerStep,
};

#[path = "trigger_attached_combat_keyword_render.rs"]
mod attached_combat_keyword;
#[path = "trigger_cardpack_render.rs"]
mod cardpack;
#[path = "trigger_land_entry_return.rs"]
mod land_entry_return;
#[path = "trigger_life_loss_render.rs"]
mod life_loss;
#[path = "trigger_linked_exile_render.rs"]
mod linked_exile;
#[path = "trigger_linked_target_exile_render.rs"]
mod linked_target_exile;
use super::trigger_public_object_move as public_object_move;
#[path = "trigger_sacrifice_render.rs"]
pub(super) mod sacrifice;
#[path = "trigger_source_attack_defender_mill_render.rs"]
mod source_attack_defender_mill;
#[path = "trigger_source_attack_draw_render.rs"]
mod source_attack_draw;
pub(super) use source_attack_draw::is_unqualified_source_attack;
#[path = "trigger_unblocked_sacrifice_render.rs"]
mod unblocked_sacrifice;
#[path = "trigger_upkeep_control_render.rs"]
mod upkeep_control;
#[path = "trigger_variable_payment_render.rs"]
mod variable_payment;
use super::fragments::{
    TokenBuilder, attached_subject, indefinite_article, indefinite_article_for_text,
    mana_cost_tokens, object_subject, target_phrase,
};
use super::token::{NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken, TermCase};
pub(super) use cardpack::{
    render_entry_unless_creatures_sacrificed, render_upkeep_destroy_unless_sacrifices,
};

pub(super) fn render_trigger_contract(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    mechanic: &str,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if let Some(rendered) = render_attached_player(catalog, ability, mechanic)
        .or_else(|| render_attached_zone_trigger(catalog, face, ability, mechanic))
        .or_else(|| render_attachment_damage_contract(catalog, face, ability, mechanic))
        .or_else(|| render_aura_contract(catalog, face, ability, mechanic))
    {
        return rendered;
    }
    match mechanic {
        "trigger.resolution_discard_or_sacrifice_source" => {
            upkeep_discard::render(catalog, face, ability)
        }

        "trigger.source_enters_linked_target_exile"
        | "trigger.source_leaves_return_linked_target" => {
            linked_target_exile::render(catalog, face, ability, mechanic)
        }
        "trigger.attacked_controller_life_loss" => attacked_controller::render(catalog, ability),
        "trigger.attached_combat_subject_controller_life_loss" => {
            attached_combat_life_loss::render(catalog, face, ability)
        }

        "trigger.source_entry_return_controlled_land" => {
            land_entry_return::render(catalog, ability)
        }
        "trigger.public_object_move" | "trigger.public_object_tap_state" => {
            public_object_move::render(catalog, face, ability)
        }
        "trigger.source_enters_monarch" => super::monarch_render::render(catalog, face, ability),
        "trigger.target_source_sacrifice" => {
            super::target_sacrifice_render::render(catalog, face, ability)
        }
        "trigger.controlled_permanent_enters_tapped_untap" => {
            enter_tapped::render(catalog, ability)
        }
        "continuous.other_combat_role_pump_by_count" => combat_role::render(catalog, face, ability),
        "continuous.source_combat_role_pump_by_subtype_count" => {
            combat_role::render_source_subtype_count(catalog, face, ability)
        }
        "continuous.source_power_toughness_until_end_of_turn" => {
            combat_role::render_source_blocks_keyword_pump(catalog, face, ability)
        }
        "continuous.bandmates_grant_keyword_until_end_of_turn" => {
            related_keyword::render(catalog, face, ability)
        }
        "trigger.combat_block_delayed_destroy" => combat_destroy::render(catalog, ability),
        "trigger.combat_relation_regeneration_prohibition" => {
            combat_regeneration::render(catalog, ability)
        }
        "trigger.combat_block_pump_keyword" => {
            card_damage::render_combat_damage_pump(catalog, ability)
        }
        "trigger.combat_damage_player_life_fraction" => {
            graveyard_combat_damage::render_fraction(catalog, face, ability)
        }
        "trigger.combat_damage_graveyard_count_life_loss" => {
            graveyard_combat_damage::render(catalog, ability)
        }
        "trigger.source_combat_damage_controller_draw" => combat_draw::render(catalog, ability),
        "trigger.source_attack_controller_draw" => source_attack_draw::render(catalog, ability),
        "trigger.source_attacks_defending_player_mill" => {
            source_attack_defender_mill::render(catalog, face, ability)
        }
        "trigger.source_attack_inspected_top_placement" => {
            super::inspected_placement_render::source_attack(catalog, face, ability)
        }
        "trigger.source_combat_damage_optional_draw" => {
            optional_damage_draw::render_source_combat_damage(catalog, face, ability)
        }
        "trigger.source_leaves_mass_damage_subtype" => {
            card_damage::render_source_leaves_mass_damage_subtype(catalog, ability)
        }
        "trigger.source_zone_change_attached_tap_remove_all_counters" => {
            super::remove_all_counters_render::render(catalog, ability)
        }
        "trigger.source_zone_change_attached_tap"
        | "trigger.source_zone_change_attached_permanent_tap" => {
            render_attached_entry_tap(catalog, ability)
        }
        "trigger.source_zone_change_object_set_tap" => {
            render_object_set_entry_tap(catalog, ability)
        }
        "trigger.resolution_variable_mana_payment" => {
            variable_payment::render(catalog, face, ability)
        }
        "trigger.upkeep_select_permanents_pay_per_selected" | "turn.upkeep_selection_payment" => {
            render_per_selected_payment(catalog, ability)
        }
        "trigger.resolution_sacrifice_choice" => render_sacrifice_choice(catalog, face, ability),
        "trigger.upkeep_destroy_then_controller_damage" => {
            super::trigger_destroy_damage_render::render_upkeep_destroy_then_damage(
                catalog, face, ability,
            )
        }
        "trigger.last_source_counter_removed_attached_destroy_damage" => {
            super::trigger_destroy_damage_render::render_last_counter_removed_attached_damage(
                catalog, ability,
            )
        }
        "trigger.upkeep_source_counter_removal" => {
            super::trigger_dynamic_render::render_counter_trigger(catalog, face, ability)
        }
        "trigger.upkeep_destroy_unless_sacrifice_basic_lands" => {
            render_upkeep_destroy_unless_sacrifices(catalog, face, ability)
        }
        "trigger.any_player_sacrifice_lands_or_damage"
        | "trigger.any_player_sacrifice_permanents_or_damage" => {
            cardpack::render_any_player_sacrifice_lands_or_damage(catalog, face, ability)
        }
        "trigger.batch_optional_opponent_damage" => {
            cardpack::render_entry_batch_optional_damage(catalog, face, ability)
        }
        "trigger.upkeep_active_player_chosen_color_damage" => {
            cardpack::render_opponent_upkeep_chosen_color_damage(catalog, face, ability)
        }
        "trigger.attached_artifact_copy_name_group_win" => {
            artifact_name_group::render(catalog, ability)
        }
        "token.exile_created_on_source_leave" => {
            cardpack::render_exile_created_token_on_source_leave(catalog, face, ability)
        }
        "trigger.created_object_leaves_force_source_sacrifice" => {
            cardpack::render_sacrifice_source_on_created_token_leave(catalog, face, ability)
        }
        "trigger.life_loss_sacrifice_unless_discard" => life_loss::render(catalog, face, ability),
        "trigger.creature_death_controller_sacrifice_land" => {
            sacrifice::render_creature_death_sacrifice_land(catalog, ability)
        }
        "trigger.enters_sacrifice_creature" => {
            sacrifice::render_enters_sacrifice_creature(catalog, ability)
        }
        "trigger.resolution_sacrifice_land" => {
            sacrifice::render_enters_sacrifice_land(catalog, ability)
        }
        "trigger.resolution_counter_observed_spell" => {
            sacrifice::render_spell_cast_counter_unless_sacrifice_permanent(catalog, ability)
        }
        "trigger.resolution_active_player_sacrifice_permanent" => {
            sacrifice::render_each_player_upkeep_sacrifice_permanent(catalog, ability)
        }
        "trigger.resolution_basic_land_sacrifice_untap" => {
            sacrifice::render_upkeep_basic_land_sacrifice_untap(catalog, face, ability)
        }
        "trigger.resolution_optional_sacrifice_or_effect" => {
            render_optional_sacrifice_or_effect(catalog, face, ability)
        }
        "trigger.optional_sacrifice_divided_damage" => {
            divided_damage::render(catalog, face, ability)
        }
        "trigger.resolution_optional_target_and_source_untap" => {
            super::trigger_optional_untap_render::render(catalog, face, ability)
        }
        "trigger.resolution_sacrifice_object_condition" => {
            render_sacrifice_object_condition(catalog, face, ability)
        }
        "trigger.upkeep_may_sacrifice_source_return_linked" => {
            linked_exile::render(catalog, face, ability)
        }
        "trigger.upkeep_sacrifice_set_or_opponent_control" => {
            upkeep_control::render(catalog, face, ability)
        }
        "trigger.resolution_payment_then_opponent_choice" => {
            render_payment_then_choice(catalog, face, ability)
        }
        "trigger.persistent_marked_land_counter_cleanup" => {
            render_marked_land_cleanup(catalog, face, ability)
        }
        "trigger.land_subtype_mana_ability" => render_land_subtype_mana(catalog, ability),
        "trigger.global_land_mana_ability" => render_global_land_mana(catalog, ability),
        "trigger.end_step_intervening_condition" => {
            render_end_step_condition(catalog, face, ability)
        }
        "trigger.end_step_source_controller_did_not_attack_sacrifice" => {
            end_step_no_attack_sacrifice::render(catalog, face, ability)
        }
        "trigger.end_step_attached_object_attack_condition" => {
            render_attached_end_step_destroy(catalog, face, ability)
        }
        "trigger.end_step_composed_source_condition" => {
            render_end_step_composed_source_condition(catalog, face, ability)
        }
        "trigger.end_step_source_destroy_and_counter_damage" => {
            super::source_counter_render::render_end_step_source_destroy_and_counter_damage(
                catalog, face, ability,
            )
        }
        "trigger.damage_opponent_random_discard" => render_damage_discard(catalog, ability),
        "damage.prevention.combat_to_and_by_source" => {
            render_source_blocks_combat_prevention(catalog, face, ability)
        }
        "trigger.zone_change_return_to_owner_hand" => {
            render_zone_change_return_to_owner_hand(catalog, ability)
        }
        "trigger.attacker_unblocked_optional_damage" => {
            render_attached_unblocked_optional_damage(catalog, face, ability)
        }
        "trigger.unblocked_sacrifice_destroy" => {
            unblocked_sacrifice::render_destroy(catalog, face, ability)
        }
        "trigger.unblocked_sacrifice_discard" => {
            unblocked_sacrifice::render_discard(catalog, face, ability)
        }
        "trigger.damage_player_chosen_discard" => render_damage_chosen_discard(catalog, ability),
        "trigger.damage_history_end_step_return_control_loss" => {
            render_damage_history_return(catalog, ability)
        }
        "damage.result_conditional_source_tap" => render_discard_or_damage(catalog, face, ability),
        "damage.result_conditional_source_tap_sacrifice" => {
            render_sacrifice_or_damage(catalog, face, ability)
        }
        "phasing.until_source_leaves" => render_source_bound_phasing(catalog, face, ability),
        _ => Err(RulesTextErrorKind::UnsupportedMechanic),
    }
}

fn render_optional_sacrifice_or_effect(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = trigger(ability)?;
    let sacrifice =
        ability
            .resolution_sacrifice
            .as_ref()
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "optional sacrifice choice",
            ))?;
    let TargetPredicate::PermanentTypes(types) = &sacrifice.predicate else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "optional sacrifice permanent type",
        ));
    };
    let [card_type] = types.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one optional sacrifice permanent type",
        ));
    };
    if trigger.event != TriggerEventKind::StepOrPhase
        || trigger.step != Some(TriggerStep::Upkeep)
        || trigger.controller_scope != TriggerControllerScope::SourceController
        || ability.resolution_payment.is_some()
        || ability.resolution_object_choice.is_some()
        || sacrifice.chooser != ResolutionSacrificeChooser::Controller
        || sacrifice.effect_on != ResolutionSacrificeOutcome::DeclinedOrUnavailable
        || sacrifice.minimum != 0
        || sacrifice.exclude_source
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "controller upkeep optional sacrifice",
        ));
    }
    let decoder = decoder(catalog, ability)?;
    if !decoder.unique_set_object_tapped()? {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "optional sacrifice fallback source tap",
        ));
    }
    let [_, amount] = decoder.unique_proposal(ProposalKind::Damage)? else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "optional sacrifice fallback damage",
        ));
    };
    let mut output = TokenBuilder::default();
    output.text("At the beginning of your upkeep, you may sacrifice an ");
    output.token(RulesTextToken::CardType(*card_type, TermCase::Lowercase));
    output.text(". If you don't, tap ");
    output.extend(object_subject(catalog, face, false));
    output.text(" and it deals ");
    output.token(number_expr(decoder.number(*amount)?));
    output.text(" damage to you.");
    Ok(output.finish())
}

fn render_source_bound_phasing(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = trigger(ability)?;
    if trigger.event != TriggerEventKind::ZoneChange
        || trigger.step.is_some()
        || trigger.source_tap_condition != crate::SourceTapCondition::Any
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone != Some(crate::AbilityZone::Battlefield)
        || trigger.zone_change_reason != crate::ZoneChangeReasonFilter::Any
        || trigger.object_filter.is_some()
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.exclude_source
        || trigger.subject != crate::TriggerSubject::Source
        || !trigger.captures.is_empty()
        || ability.resolution_payment.is_some()
        || ability.resolution_sacrifice.is_some()
        || ability.resolution_object_choice.is_some()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "source entry linked phasing trigger",
        ));
    }
    let [target] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one linked phasing target",
        ));
    };
    if target.minimum != 1 || target.maximum != 1 {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "required single linked phasing target",
        ));
    }
    let decoder = decoder(catalog, ability)?;
    let [recipient, phase_in_tapped] =
        decoder.unique_action(ActionKind::PhaseOutUntilSourceLeaves)?
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "linked phasing target and return state",
        ));
    };
    decoder.require_validated_target(*recipient)?;
    let phase_in_tapped = decoder.boolean(*phase_in_tapped)?;

    let mut output = TokenBuilder::default();
    output.text("When ");
    output.extend(object_subject(catalog, face, false));
    output.text(" enters, target ");
    output.extend(target_phrase(catalog, target)?);
    output.text(" phases out until ");
    output.extend(object_subject(catalog, face, false));
    output.text(" leaves the battlefield.");
    if phase_in_tapped {
        output.text(" Tap that creature as it phases in this way.");
    }
    Ok(output.finish())
}

fn render_discard_or_damage(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = trigger(ability)?;
    let payment =
        ability
            .resolution_payment
            .as_ref()
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "discard-or-damage resolution payment",
            ))?;
    if trigger.event != TriggerEventKind::StepOrPhase
        || trigger.step != Some(TriggerStep::Upkeep)
        || trigger.controller_scope != TriggerControllerScope::SourceController
        || trigger.subject != crate::TriggerSubject::Any
        || trigger.source_tap_condition != crate::SourceTapCondition::Any
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.object_filter.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.exclude_source
        || !trigger.captures.is_empty()
        || ability.resolution_sacrifice.is_some()
        || ability.resolution_object_choice.is_some()
        || payment.cost != (ResolutionPaymentCost::DiscardCards { count: 1 })
        || payment.payer != TriggerPlayer::AbilityController
        || payment.effect_on != ResolutionPaymentOutcome::Declined
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "controller-upkeep discard-or-damage trigger",
        ));
    }
    let (amount, tapped) = decoder(catalog, ability)?.damage_result_conditional_source_tap()?;
    if !tapped {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "damage result taps its source",
        ));
    }
    let mut output = TokenBuilder::default();
    output.text("At the beginning of your upkeep, ");
    output.extend(object_subject(catalog, face, false));
    output.text(" deals ");
    output.token(RulesTextToken::Number(NumberToken {
        expression: amount,
        style: NumberStyle::Digits,
    }));
    output.text(
        " damage to you unless you discard a card. If it deals damage to you this way, tap it.",
    );
    Ok(output.finish())
}

fn render_sacrifice_or_damage(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = trigger(ability)?;
    let sacrifice =
        ability
            .resolution_sacrifice
            .as_ref()
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "sacrifice-or-damage resolution sacrifice",
            ))?;
    if trigger.event != TriggerEventKind::StepOrPhase
        || trigger.step != Some(TriggerStep::Upkeep)
        || trigger.controller_scope != TriggerControllerScope::SourceController
        || trigger.subject != crate::TriggerSubject::Any
        || trigger.source_tap_condition != crate::SourceTapCondition::Any
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.object_filter.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.exclude_source
        || !trigger.captures.is_empty()
        || ability.resolution_payment.is_some()
        || ability.resolution_object_choice.is_some()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "controller-upkeep sacrifice-or-damage trigger",
        ));
    }
    if sacrifice.controller != TriggerPlayer::AbilityController
        || sacrifice.chooser != ResolutionSacrificeChooser::Controller
        || !sacrifice.exclude_source
        || sacrifice.minimum != 0
        || sacrifice.effect_on != ResolutionSacrificeOutcome::DeclinedOrUnavailable
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "controller-upkeep sacrifice choice",
        ));
    }
    let TargetPredicate::PermanentTypes(types) = &sacrifice.predicate else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "sacrifice creature predicate",
        ));
    };
    let [creature] = types.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one sacrifice creature predicate",
        ));
    };
    let expected_creature = catalog.registries.card_types.id_for("Creature").ok_or(
        RulesTextErrorKind::MissingSemanticToken(super::SemanticTokenKind::CardType),
    )?;
    if *creature != expected_creature {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "sacrifice creature card type",
        ));
    }
    let (amount, tapped) = decoder(catalog, ability)?.damage_result_conditional_source_tap()?;
    if !tapped {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "damage result taps its source",
        ));
    }
    let mut output = TokenBuilder::default();
    output.text("At the beginning of your upkeep, ");
    output.extend(object_subject(catalog, face, false));
    output.text(" deals ");
    output.token(RulesTextToken::Number(NumberToken {
        expression: amount,
        style: NumberStyle::Digits,
    }));
    output.text(" damage to you unless you sacrifice a ");
    output.token(RulesTextToken::CardType(
        expected_creature,
        TermCase::Lowercase,
    ));
    output.text(" other than ");
    output.extend(object_subject(catalog, face, false));
    output.text(". If ");
    output.extend(object_subject(catalog, face, false));
    output.text(" deals damage to you this way, tap it.");
    Ok(output.finish())
}

fn render_per_selected_payment(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = trigger(ability)?;
    let payment =
        ability
            .resolution_payment
            .as_ref()
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "per-selected-permanent payment",
            ))?;
    let ResolutionPaymentCost::PerSelectedPermanent { cost, selection } = &payment.cost else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "per-selected-permanent payment cost",
        ));
    };
    let [card_type] = selection.card_types.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one selected permanent type",
        ));
    };
    if trigger.event != TriggerEventKind::StepOrPhase
        || trigger.step != Some(TriggerStep::Upkeep)
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.subject != crate::TriggerSubject::Any
        || trigger.source_tap_condition != crate::SourceTapCondition::Any
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.object_filter.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.exclude_source
        || !trigger.captures.is_empty()
        || ability.resolution_sacrifice.is_some()
        || ability.resolution_object_choice.is_some()
        || payment.payer != TriggerPlayer::ActivePlayer
        || payment.effect_on != ResolutionPaymentOutcome::Paid
        || selection.controller != Some(TriggerPlayer::ActivePlayer)
        || selection.creator.is_some()
        || selection.object.is_some()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "each-player upkeep selection payment",
        ));
    }
    let tapped = decoder(catalog, ability)?.set_objects_tapped()?;
    let mut output = TokenBuilder::default();
    output.text("At the beginning of each player's upkeep, that player may choose any number of ");
    match selection.tapped {
        Some(true) => output.text("tapped "),
        Some(false) => output.text("untapped "),
        None => {}
    }
    if let Some(color) = selection.color {
        output.token(RulesTextToken::Color(color, TermCase::Lowercase));
        output.text(" ");
    }
    output.token(RulesTextToken::CardType(*card_type, TermCase::Lowercase));
    output.text("s");
    for keyword in &selection.excluded_keywords {
        output.text(" without ");
        output.token(RulesTextToken::Keyword(*keyword, TermCase::Lowercase));
    }
    output.text(" they control and pay ");
    output.extend(mana_cost_tokens(catalog, *cost)?);
    output.text(" for each ");
    output.token(RulesTextToken::CardType(*card_type, TermCase::Lowercase));
    output.text(" chosen this way. If the player does, ");
    output.text(if tapped { "tap those " } else { "untap those " });
    output.token(RulesTextToken::CardType(*card_type, TermCase::Lowercase));
    output.text("s.");
    Ok(output.finish())
}

fn render_end_step_composed_source_condition(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = trigger(ability)?;
    let condition = trigger
        .condition_program
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "composed source trigger condition program",
        ))?;

    if trigger.event != TriggerEventKind::StepOrPhase
        || trigger.step != Some(TriggerStep::End)
        || trigger.controller_scope != TriggerControllerScope::SourceController
        || trigger.subject != crate::TriggerSubject::Any
        || trigger.source_tap_condition != crate::SourceTapCondition::Any
        || trigger.intervening_condition.is_some()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "controller end-step composed source condition",
        ));
    }
    ProgramDecoder::new(condition)?.source_did_not_attack()?;
    let damage = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .and_then(crate::source_control_damage::damage_amount)
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "resolution-time source acquisition damage",
        ))?;
    let mut output = TokenBuilder::default();
    output.text("At the beginning of your end step, if ");
    output.extend(object_subject(catalog, face, false));
    output.text(" didn't attack this turn, it deals ");
    output.token(number_expr(crate::NumberExpr::Constant(damage)));
    output.text(" damage to you unless it came under your control this turn.");
    Ok(output.finish())
}

fn render_attached_entry_tap(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = trigger(ability)?;
    if trigger.event != TriggerEventKind::ZoneChange
        || trigger.subject != crate::TriggerSubject::Source
        || !ability.traits.contains(&AbilityTrait::UsesAttachedObject)
        || !decoder(catalog, ability)?.set_object_tapped()?
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "Aura entry trigger that taps its attached object",
        ));
    }
    Ok(vec![RulesTextToken::Text(
        if catalog
            .registries
            .mechanics
            .get(ability.mechanic)
            .is_some_and(|mechanic| {
                mechanic.external_id == "trigger.source_zone_change_attached_permanent_tap"
            })
        {
            "When this Aura enters, tap enchanted permanent."
        } else {
            "When this Aura enters, tap enchanted creature."
        }
        .to_owned(),
    )])
}

fn render_object_set_entry_tap(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = trigger(ability)?;
    if trigger.event != TriggerEventKind::ZoneChange
        || trigger.subject != crate::TriggerSubject::Source
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "object-set entry tap trigger",
        ));
    }
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "object-set entry tap program",
        ))?;
    if program.kind != ProgramKind::TriggerResolution {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "object-set entry tap resolution kind",
        ));
    }
    let [
        Operation::ResolveRegion {
            kind: RegionKind::Battlefield,
            owner: None,
            ..
        },
        Operation::ConstInt {
            value: permanent_types,
            ..
        },
        Operation::Select {
            selector: SelectorKind::ObjectsInRegionByCardType,
            inputs,
            ..
        },
        filter,
        Operation::Select {
            selector: filter_selector,
            inputs: filter_inputs,
            ..
        },
        Operation::ConstBool { value: true, .. },
        Operation::ForEach { operations, .. },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "object-set entry tap selector",
        ));
    };
    if inputs.len() != 2
        || (*permanent_types != i64::from(PermanentType::Land.runtime_bit())
            && *permanent_types != i64::from(PermanentType::Creature.runtime_bit()))
        || !matches!(
            operations.as_slice(),
            [
                Operation::AsTarget { .. },
                Operation::ApplyAction {
                    kind: ActionKind::SetObjectTapped,
                    ..
                }
            ]
        )
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "object-set entry tap action",
        ));
    }
    let matches_islands = *permanent_types == i64::from(PermanentType::Land.runtime_bit())
        && matches!(filter, Operation::ConstSubtype { value, .. } if value == "Island")
        && *filter_selector == SelectorKind::ObjectsInSetWithSubtype
        && filter_inputs.len() == 2;
    let matches_red = *permanent_types == i64::from(PermanentType::Creature.runtime_bit())
        && matches!(
            filter,
            Operation::ConstInt { value, .. }
                if *value == i64::from(ManaColor::Red.runtime_bit())
        )
        && *filter_selector == SelectorKind::ObjectsInSetWithColor
        && filter_inputs.len() == 2;
    if !matches_islands && !matches_red {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "object-set entry tap filter",
        ));
    }
    Ok(vec![RulesTextToken::Text(
        if matches_islands {
            "When this enchantment enters, tap all Islands."
        } else {
            "When this enchantment enters, tap all red creatures."
        }
        .to_owned(),
    )])
}

fn render_sacrifice_choice(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let _trigger = trigger(ability)?;
    if ability.resolution_payment.is_some() || ability.resolution_object_choice.is_some() {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "standalone sacrifice choice",
        ));
    }
    let sacrifice =
        ability
            .resolution_sacrifice
            .as_ref()
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "upkeep sacrifice choice",
            ))?;
    let TargetPredicate::PermanentTypes(types) = &sacrifice.predicate else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "sacrificed permanent type",
        ));
    };
    let [card_type] = types.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one sacrificed permanent type",
        ));
    };
    if sacrifice.chooser != ResolutionSacrificeChooser::Controller
        || sacrifice.effect_on != ResolutionSacrificeOutcome::Unavailable
        || sacrifice.minimum != 1
        || !sacrifice.exclude_source
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "sacrifice another permanent or apply effect",
        ));
    }
    let decoder = decoder(catalog, ability)?;
    let [_, amount] = decoder.unique_proposal(ProposalKind::Damage)? else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "unavailable-sacrifice damage",
        ));
    };
    let mut output = TokenBuilder::default();
    output.text("At the beginning of your upkeep, sacrifice a ");
    output.token(RulesTextToken::CardType(*card_type, TermCase::Lowercase));
    output.text(" other than ");
    output.extend(object_subject(catalog, face, false));
    output.text(". If you can't, ");
    output.extend(object_subject(catalog, face, false));
    output.text(" deals ");
    output.token(number_expr(decoder.number(*amount)?));
    output.text(" damage to you.");
    Ok(output.finish())
}

fn render_sacrifice_object_condition(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = trigger(ability)?;
    let sacrifice =
        ability
            .resolution_sacrifice
            .as_ref()
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "conditional sacrifice choice",
            ))?;
    let TargetPredicate::PermanentTypes(types) = &sacrifice.predicate else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "conditionally sacrificed permanent type",
        ));
    };
    let [card_type] = types.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one conditionally sacrificed permanent type",
        ));
    };
    if trigger.event != TriggerEventKind::StepOrPhase
        || trigger.step != Some(TriggerStep::Upkeep)
        || trigger.controller_scope != TriggerControllerScope::SourceController
        || trigger.subject != crate::TriggerSubject::Any
        || ability.resolution_payment.is_some()
        || ability.resolution_object_choice.is_some()
        || sacrifice.chooser != ResolutionSacrificeChooser::Controller
        || sacrifice.effect_on != ResolutionSacrificeOutcome::Sacrificed
        || sacrifice.minimum != 1
        || sacrifice.exclude_source
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "controller upkeep conditional sacrifice",
        ));
    }
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "conditional sacrifice resolution program",
        ))?;
    let [player, resolution_objects] = program.parameters.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "conditional sacrifice program parameters",
        ));
    };
    if player.value_type != vizier_rules::ValueType::Player
        || resolution_objects.value_type != vizier_rules::ValueType::ObjectSet
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "typed conditional sacrifice parameters",
        ));
    }
    let [
        vizier_rules::Operation::ConstSubtype {
            out: subtype_register,
            value: subtype_name,
        },
        vizier_rules::Operation::Select {
            out: matching,
            selector: vizier_rules::SelectorKind::ObjectsInSetWithSubtype,
            inputs: subtype_inputs,
            maximum: 1,
        },
        vizier_rules::Operation::ConstInt {
            out: amount_register,
            value: amount,
        },
        vizier_rules::Operation::ForEach {
            collection,
            maximum: 1,
            operations,
            ..
        },
        vizier_rules::Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "conditional sacrifice subtype program",
        ));
    };
    if subtype_inputs.as_slice() != [*resolution_objects, *subtype_register]
        || collection != matching
        || !matches!(
            operations.as_slice(),
            [vizier_rules::Operation::ProposeEvent {
                kind: ProposalKind::Damage,
                inputs,
            }] if inputs.as_slice() == [*player, *amount_register]
        )
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "conditional sacrifice subtype damage",
        ));
    }
    let subtype = catalog.registries.subtypes.id_for(subtype_name).ok_or(
        RulesTextErrorKind::InvalidProgramShape("registered conditional sacrifice subtype"),
    )?;
    let mut output = TokenBuilder::default();
    output.text("At the beginning of your upkeep, sacrifice ");
    output.text(indefinite_article(catalog, &sacrifice.predicate));
    output.token(RulesTextToken::CardType(*card_type, TermCase::Lowercase));
    output.text(". If you sacrifice ");
    output.text(indefinite_article_for_text(subtype_name));
    output.token(RulesTextToken::Subtype(subtype, TermCase::Canonical));
    output.text(" this way, ");
    output.extend(object_subject(catalog, face, false));
    output.text(" deals ");
    output.token(number(*amount));
    output.text(" damage to you.");
    Ok(output.finish())
}

fn render_payment_then_choice(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let _trigger = trigger(ability)?;
    if ability.resolution_object_choice.is_some() {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "payment followed by a sacrifice choice",
        ));
    }
    let payment = ability
        .resolution_payment
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape("upkeep payment"))?;
    let ResolutionPaymentCost::Fixed(cost) = payment.cost else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "fixed upkeep payment",
        ));
    };
    let sacrifice =
        ability
            .resolution_sacrifice
            .as_ref()
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "opponent-chosen sacrifice",
            ))?;
    let TargetPredicate::PermanentTypes(types) = &sacrifice.predicate else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "opponent-chosen permanent type",
        ));
    };
    let [card_type] = types.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one opponent-chosen permanent type",
        ));
    };
    if sacrifice.chooser != ResolutionSacrificeChooser::OpponentChosenByAbilityController
        || sacrifice.effect_on != ResolutionSacrificeOutcome::Always
        || sacrifice.minimum != 1
        || !decoder(catalog, ability)?.set_object_tapped()?
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "unpaid tap and opponent-chosen sacrifice",
        ));
    }
    let mut output = TokenBuilder::default();
    output.text("At the beginning of your upkeep, unless you pay ");
    output.extend(mana_cost_tokens(catalog, cost)?);
    output.text(", tap ");
    output.extend(object_subject(catalog, face, false));
    output.text(" and sacrifice a ");
    output.token(RulesTextToken::CardType(*card_type, TermCase::Lowercase));
    output.text(" of an opponent's choice.");
    Ok(output.finish())
}

fn render_marked_land_cleanup(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let counter = decoder(catalog, ability)?.marked_land_cleanup(ability)?;
    let mut output = TokenBuilder::default();
    output.text("When ");
    output.extend(object_subject(catalog, face, false));
    output.text(" is put into a graveyard from the battlefield, at the beginning of each of your upkeeps for the rest of the game, remove all ");
    output.text(counter.source_name());
    output.text(" counters from a land that ");
    output.text(counter.source_article());
    output.text(counter.source_phrase());
    output.text(" was put onto with ");
    output.extend(object_subject(catalog, face, false));
    output.text(" but that ");
    output.text(counter.source_article());
    output.text(counter.source_phrase());
    output.text(" has not been removed from with ");
    output.extend(object_subject(catalog, face, false));
    output.text(".");
    Ok(output.finish())
}

fn render_land_subtype_mana(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = trigger(ability)?;
    let Some(TargetPredicate::PermanentSubtypes(subtypes)) = &trigger.object_filter else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "land-subtype mana trigger",
        ));
    };
    let [subtype] = subtypes.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one mana-trigger land subtype",
        ));
    };
    let mana = decoder(catalog, ability)?.add_resource()?;
    let kind = mana.kind.ok_or(RulesTextErrorKind::InvalidProgramShape(
        "fixed additional mana kind",
    ))?;
    if mana.amount != 1 {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one additional mana",
        ));
    }
    let mut output = TokenBuilder::default();
    output.text("Whenever a ");
    output.token(RulesTextToken::Subtype(*subtype, TermCase::Canonical));
    output.text(" is tapped for mana, its controller adds an additional ");
    output.token(RulesTextToken::ManaSymbol(crate::ManaSymbol::Kind(kind)));
    output.text(".");
    Ok(output.finish())
}

fn render_global_land_mana(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let mana = decoder(catalog, ability)?.add_resource()?;
    if mana.kind.is_some() || mana.amount != 1 {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one mana of produced kind",
        ));
    }
    Ok(vec![RulesTextToken::Text(
        "Whenever a player taps a land for mana, that player adds one mana of any type that land produced."
            .to_owned(),
    )])
}

fn render_end_step_condition(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = trigger(ability)?;
    let Some(TriggerConditionDefinition::NoPermanents { card_types }) =
        &trigger.intervening_condition
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "no-permanents intervening condition",
        ));
    };
    let [card_type] = card_types.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one absent permanent type",
        ));
    };
    if trigger.step != Some(TriggerStep::End) {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "end-step source sacrifice",
        ));
    }
    decoder(catalog, ability)?.sacrificed_target()?;
    let mut output = TokenBuilder::default();
    output.text("At the beginning of the end step, if no ");
    output.token(RulesTextToken::CardType(*card_type, TermCase::Lowercase));
    output.text("s are on the battlefield, sacrifice ");
    output.extend(object_subject(catalog, face, false));
    output.text(".");
    Ok(output.finish())
}

fn render_attached_end_step_destroy(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = trigger(ability)?;
    if trigger.event != TriggerEventKind::StepOrPhase
        || trigger.step != Some(TriggerStep::End)
        || trigger.controller_scope != TriggerControllerScope::AttachedController
        || trigger.subject != crate::TriggerSubject::AttachedObject
        || trigger.source_tap_condition != crate::SourceTapCondition::Any
        || trigger.intervening_condition.is_some()
        || ability.programs.condition.is_some()
        || trigger.captures != [crate::TriggerCapture::StepAttachedObject]
        || !ability.traits.contains(&AbilityTrait::UsesAttachedObject)
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached end-step destroy trigger axes",
        ));
    }
    let resolution = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "attached end-step resolution program",
        ))?;
    if *resolution != crate::attached_destroy_damage_program::destroy_subject_if_it_did_not_attack()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached end-step conditional destruction",
        ));
    }

    let mut output = TokenBuilder::default();
    output.text("At the beginning of the end step of ");
    output.extend(super::fragments::attached_subject(catalog, face, false)?);
    output.text("'s controller, destroy that creature if it didn't attack this turn.");
    Ok(output.finish())
}

fn render_attached_unblocked_optional_damage(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = trigger(ability)?;
    if trigger.event != TriggerEventKind::AttackerUnblocked
        || trigger.controller_scope != TriggerControllerScope::SourceController
        || trigger.subject != crate::TriggerSubject::AttachedObject
        || trigger.source_tap_condition != crate::SourceTapCondition::Any
        || trigger.intervening_condition.is_some()
        || ability.programs.condition.is_some()
        || !ability.traits.contains(&AbilityTrait::UsesAttachedObject)
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached unblocked optional trigger axes",
        ));
    }
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "attached unblocked optional resolution",
        ))?;
    if !ability.traits.contains(&AbilityTrait::OptionalResolution)
        || !crate::unblocked_assignment_and_discard::is_program(program)
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached unblocked assignment and discard",
        ));
    }
    let mut output = TokenBuilder::default();
    output.text("Whenever ");
    output.extend(super::fragments::attached_subject(catalog, face, false)?);
    output.text(" attacks and isn't blocked, you may have it assign no combat damage this turn. If you do, defending player discards a card at random.");
    Ok(output.finish())
}

fn render_zone_change_return_to_owner_hand(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = trigger(ability)?;
    let Some(TargetPredicate::PermanentTypes(types)) = &trigger.object_filter else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "zone-change return card type",
        ));
    };
    let [card_type] = types.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one zone-change return card type",
        ));
    };
    if trigger.event != TriggerEventKind::ZoneChange
        || trigger.from_zone != Some(crate::AbilityZone::Battlefield)
        || trigger.to_zone != Some(crate::AbilityZone::Graveyard)
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.observation_condition
            != Some(crate::TriggerObservationCondition::ToSourceControllersZone)
        || trigger.subject != crate::TriggerSubject::Any
        || trigger.exclude_source
        || trigger.zone_change_reason != crate::ZoneChangeReasonFilter::Any
        || trigger.intervening_condition.is_some()
        || ability.programs.condition.is_some()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "zone-change return trigger axes",
        ));
    }
    super::trigger_owner_hand_render::validate_program(catalog, ability)?;
    let mut output = TokenBuilder::default();
    output.text("Whenever a ");
    output.token(RulesTextToken::CardType(*card_type, TermCase::Lowercase));
    output.text(" is put into your graveyard from the battlefield, return it to your hand.");
    Ok(output.finish())
}

fn render_damage_discard(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = trigger(ability)?;
    if trigger.event != TriggerEventKind::Damage
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.subject != crate::TriggerSubject::Source
        || trigger.object_filter != Some(TargetPredicate::OpponentPlayer)
        || decoder(catalog, ability)?.action_integer(ActionKind::DiscardRandom, 1)? != 1
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "source damage to opponent random discard",
        ));
    }
    Ok(vec![RulesTextToken::Text(
        "Whenever this creature deals damage to an opponent, that player discards a card at random."
            .to_owned(),
    )])
}

fn render_damage_chosen_discard(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = trigger(ability)?;
    if trigger.event != TriggerEventKind::Damage
        || trigger.controller_scope != TriggerControllerScope::Any
        || !matches!(
            trigger.subject,
            crate::TriggerSubject::Source | crate::TriggerSubject::SourceCombatDamage
        )
        || trigger.object_filter != Some(TargetPredicate::Player)
        || decoder(catalog, ability)
            .and_then(|value| value.require_action(ActionKind::DiscardChosen))
            .is_err()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "source damage to player chosen discard",
        ));
    }
    let qualifier = if trigger.subject == crate::TriggerSubject::SourceCombatDamage {
        "combat "
    } else {
        ""
    };
    Ok(vec![RulesTextToken::Text(format!(
        "Whenever this creature deals {qualifier}damage to a player, that player discards a card."
    ))])
}

fn render_damage_history_return(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = trigger(ability)?;
    if trigger.event != TriggerEventKind::StepOrPhase
        || trigger.step != Some(TriggerStep::End)
        || trigger.source_tap_condition != crate::SourceTapCondition::Any
        || !trigger.additional_events.is_empty()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.object_filter.is_some()
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.exclude_source
        || trigger.subject != crate::TriggerSubject::Any
        || trigger.captures.as_slice() != [crate::TriggerCapture::DamagedBySourceThisTurnDied]
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "end-step damage-history return trigger",
        ));
    }
    if crate::damage_history_return::linked_sacrifice(catalog, ability.id).is_none() {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "linked loss-of-control sacrifice",
        ));
    }
    Ok(vec![RulesTextToken::Text(
        "At the beginning of each end step, if a creature dealt damage by this creature this turn died, put that card onto the battlefield under your control. Sacrifice it when you lose control of this creature."
            .to_owned(),
    )])
}

include!("trigger_contract_render_tail.rs");

include!("trigger_attached_player_dispatch.rs");

#[cfg(test)]
pub(in crate::rules_text) fn assert_attached_object_return_render_contract() {
    attached_object_return::tests::assert_attached_object_return_contracts_match_their_subject_and_destination();
}

include!("trigger_attached_zone_dispatch.rs");

pub(super) fn render_attached_counter_group(
    renderer: &super::RulesTextRenderer<'_>,
    catalog: &DefinitionCatalog,
    ids: &[crate::AbilityDefId],
) -> Result<Option<super::RulesTextBlock>, RulesTextErrorKind> {
    attached_land_counter::render_group(renderer, catalog, ids)
}
