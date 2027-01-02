//! Canonical, source-blind rendering of public card semantics.
//!
//! The compiler and formatter share the terminals in [`vocabulary`]. The
//! runtime renderer never reads imported Oracle text.

mod ability_source;
pub(crate) use render::spell_cantrip_render::split_trailing_controller_draw;
mod addendum_render;
mod ascend_branch_render;
pub(crate) use ability_source::AbilitySource;
mod action_render;
mod activated_power_damage_render;
mod attached_blocker_destruction_render;
mod attached_damage_redirection_render;
mod chosen_source_target_prevention_render;
pub(crate) use mana_render::decode_choices as decode_mana_choices;
mod alliance_render;
mod annihilator_control_render;
mod attached_action_render;
mod attached_animation_render;
mod attached_type_grant_render;
mod attack_player_render;
mod backup_render;
mod behold_render;
mod boast_render;
pub use boast_render::is_boast as is_boast_activation;
mod bounded_library_search_render;
mod chosen_color_protection_render;
mod random_missing_counter_render;
mod source_successor_render;
mod teamwork_render;
pub(crate) use action_render::{
    DecodedPump, decode_added_mana, decode_combined_pump_keyword, decode_mana_controller_damage,
    decode_pump, decode_regenerate, decode_set_tapped,
};
mod activation_count_render;
mod activation_distinct_power;
mod activation_snow;
mod activation_total_power;
mod adamant_render;
mod adapt_render;
mod affinity_render;
mod afterlife_render;
mod artifact_animation_render;
mod ascend_render;
mod attached_activated_grant_render;
mod attached_aura_characteristics_render;
mod attached_characteristic_group_render;
mod attached_characteristics_render;
mod attached_conditional_keyword_render;
mod attached_destroy_render;
mod attached_granted_characteristic_group_render;
mod attached_keyword_pump_grant_render;
mod attached_named_activated_render;
mod attached_object_animation_render;
mod attached_permanent_return_render;
mod attached_source_return_render;
mod attached_tap_life_loss_render;
mod attached_trigger_render;
mod aura_action_render;
mod aura_return_render;
mod battalion_render;
mod bestow_render;
mod bolster_render;
mod cache;
mod canonical_ability;
#[cfg(test)]
mod cantrip_render_tests;
mod cascade_render;
mod case_render;
mod cast_counter_render;
mod celebration_render;
mod champion_render;
mod channel_render;
mod chosen_attacking_render;
mod chosen_creature_type_render;
mod chosen_type_pump_render;
mod clash_render;
mod class_render;
mod cleave_render;
mod cohort_render;
mod collect_evidence_render;
mod combat_branch_render;
mod combat_global_render;
mod combat_payment_render;
mod combat_protection_render;
mod combat_restriction_render;
#[path = "commander_render.rs"]
mod commander;
mod complex_render;
mod conditional_snow_damage_render;
mod connive_render;
mod constellation_render;
mod continuous_render;
mod contract_render;
mod controller_render;
mod corrupted_render;
mod cost_only_render;
mod counter_conditional_render;
mod counter_mana_convert_render;
mod coven_render;
mod craft_render;
mod crew_render;
mod cycling_render;
mod damage_recipient_render;
mod damage_scry_render;
mod deck_copies_render;
mod decode;
mod object_count_render;
pub use decode::land_mana_scope;
mod discover_composed_render;
mod discover_render;
mod granting_source_controller_sacrifice_draw_render;
mod pack_tactics_render;
mod renew_render;
mod tap_next_untap_render;
mod voting_per_ballot_render;
mod voting_render;
mod waterbend_render;
#[cfg(test)]
pub(crate) use decode::trigger_scry_decoding_requires_the_controllers_library_as_destination;
#[cfg(test)]
pub(crate) use decode::{
    decodes_chosen_x_damage_and_controller_gain, rejects_unbound_amount_and_wrong_life_recipient,
};
mod airbend_render;
mod chroma_render;
mod converge_consumers_render;
mod converge_entry_draw_render;
mod converge_render;
mod convert_trigger_render;
mod converted_cast_render;
mod day_change_render;
mod death_group_render;
mod decayed_render;
mod decode_aura_return;
mod decode_marked_land;
mod decode_numeric;
mod decode_pump_constant;
mod decode_support;
mod decode_trigger;
mod departure_counter_render;
mod detain_render;
mod disturb_render;
mod domain_render;
mod each_opponent_damage_render;
mod earthbend_render;
mod echo_render;
mod eerie_render;
mod embalm_render;
mod emerge_render;
mod enchanted_opponent_draw_render;
mod end_step_damage_counter_render;
mod enters_attach_equipment_render;
mod nontoken_death_token_render;
mod offering_render;
use source_entry_return_render::pump_set as enters_pump_set_render;
mod controlled_entry_counter_render;
mod enters_pump_target_render;
mod entry_aura_equipment_return_render;
mod entry_destroy_render;
mod entry_search_render;
mod entry_spell_return_render;
mod entry_target_counter_render;
mod entwine_render;
mod escalate_render;
mod escape_render;
mod eternalize_render;
mod evoke_render;
mod exert_render;
mod remove_all_counters_render;
use venture_render::exile_play_render;
mod delayed_damage_render;
mod endure_render;
mod expansion_render;
mod fabricate_render;
mod fading_render;
mod ferocious_render;
mod flashback_render;
mod flip_render;
mod flurry_render;
mod food_render;
mod for_mirrodin_render;
mod forecast_render;
#[path = "contract_foretell_render.rs"]
mod foretell_render;
mod fragments;
mod goad_render;
mod granted_source_render;
mod harmonize_render;
mod top_exile_grant_render;
use venture_render::group_life_loss_render;
mod attachment_counter_trigger_render;
mod cloak_pile_render;
mod controlled_death_source_power_render;
mod counter_distribution_render;
mod counter_doubling_render;
mod counter_set_render;
mod fateful_hour_render;
mod freerunning_render;
mod hand_zone_render;
mod hellbent_render;
mod heroic_render;
mod imprint_render;
mod incubate_render;
mod infusion_render;
mod inspected_placement_render;
mod inspired_render;
mod investigate_render;
mod investigate_rider_render;
mod investigate_set_render;
mod job_select_render;
mod kinship_render;
pub use kinship_render::decode_kinship_payoff;
mod land_counter_choice_render;
mod land_type_render;
mod landfall_render;
mod leg_capability_render;
mod leveler_render;
mod library_search_render;
mod library_search_staged_render;
mod library_selected_effects_render;
mod lieutenant_render;
mod life_exchange_render;
mod life_gain_counter_render;
mod linked_exile_payment_render;
mod madness_render;
mod magecraft_render;
mod mana_chosen_color_choice_render;
mod mana_chosen_color_render;
mod mana_reflexive_render;
mod mana_render;
mod max_speed_render;
mod mayhem_render;
mod meld_render;
mod mill_decode;
mod mill_variable_render;
mod miracle_render;
mod misc_draw_token_render;
mod next_spell_copy_render;
mod ordered_counter_doubling_render;
mod permanent_guard_render;
mod prowl_render;
mod source_attack_condition_render;
mod source_trigger_sequence_render;
mod spectacle_render;
mod spell_cost_offer_render;
pub(crate) mod subtype_plural;
mod valiant_render;
pub use mill_decode::{decode_entry_mill, source_sacrifice_mill_cost};
mod awaken_render;
mod compleated_render;
mod damage_from_each_render;
mod filtered_source_damage_render;
mod graft_render;
mod hand_discard_render;
mod impending_render;
mod kicked_entry_render;
mod misc_render;
mod misc_render_leg;
mod modal_render;
mod modular_render;
mod monarch_render;
mod monstrosity_render;
mod morbid_render;
mod morbid_token_render;
mod mutate_render;
mod ninjutsu_render;
mod noun_plural;
mod numeric_render;
mod optional_target_move_decode;
mod outlast_render;
mod overload_render;
mod plot_render;
mod prepared_render;
mod room_door_trigger_render;
mod room_render;
mod rule_effect_attached_attack_render;
mod rule_effect_render;
mod saga_render;
mod sneak_render;
mod spell_mastery_render;
mod splice_render;
mod sunburst_render;
mod surge_render;
mod survival_render;
mod suspect_render;
mod suspend_render;
mod target_counter_bundle_render;
mod target_counter_pair_render;
mod web_slinging_render;
pub use numeric_render::decode_chosen_damage_division;
pub use numeric_render::{announced_division_total, divides_counted_total};

/// The mana kinds in an object-mana-value split, in variable and remainder order.
#[must_use]
pub fn decode_mana_value_combination(
    program: &vizier_rules::Program,
) -> Option<(crate::ManaKind, crate::ManaKind)> {
    decode::ProgramDecoder::new(program)
        .ok()?
        .mana_value_in_any_combination()
        .ok()
}
mod token_damage_render;
mod transform_render;
mod transmute_render;
mod two_target_return_render;
mod typecycling_render;
mod upkeep_transform_render;
pub(crate) use numeric_render::decode_targeted_damage;
mod bargain_render;
mod blight_render;
mod bounded_player_draw_render;
mod controlled_permanent_count_render;
mod descend_render;
mod discard_followup_render;
mod draw_life_render;
mod entry_discard_draw_render;
mod entry_energy_payment_render;
mod entry_energy_render;
mod entry_instruction_render;
pub(crate) mod entry_other_damage_render;
mod explore_target_render;
mod fight_render;
mod fixed_draw_life_render;
mod initiative_render;
mod inspected_library_move_render;
mod learn_render;
mod library_mill_walk_render;
mod licid_render;
mod living_weapon_render;
mod map_token_render;
mod modal_instruction_render;
mod modifier_tap_render;
mod object_coin_flips_render;
mod object_set_animation_render;
mod object_set_decode;
mod one_or_both_render;
mod opponents_life_loss_render;
mod opus_render;
mod ordered_object_effects_render;
mod ordered_render;
mod paid_flash_render;
mod parley_render;
mod permanent_condition_color_render;
mod permanent_condition_render;
mod planeswalker_effect_render;
mod player_condition_render;
mod player_counter_render;
mod populate_render;
mod power_destroy_rider_render;
mod prevention_render;
mod private_inspection_render;
mod proliferate_render;
mod prototype_render;
mod public_library_pile_render;
mod radiance_render;
mod raid_render;
mod rally_render;
mod random_render;
mod ravenous_render;
mod reconfigure_render;
mod recruit_render;
mod reinforce_render;
mod render;
mod render_keyword_interleave;
mod render_keyword_order;
mod render_keyword_position;
mod render_split;
mod repartee_render;
mod resolution_movement_render;
mod resource_payment_gain_render;
mod resource_payment_render;
mod revealed_creature_render;
mod revolt_render;
mod role_composed_render;
mod role_damage_render;
mod role_reflexive_render;
mod role_token_render;
mod sacrificed_power_render;
mod saddle_render;
mod scavenge_render;
mod schedule_captured_render;
mod schedule_decode;
mod schedule_draw_render;
mod schedule_object_set_decode;
mod schedule_object_set_render;
mod schedule_payload;
mod schedule_render;
mod schedule_trigger_render;
mod search_controller_exile_render;
mod second_draw_counter_render;
mod selected_characteristic_change_render;
mod selected_movement_decode;
mod simultaneous_sacrifice_render;
mod snow_land_render;
mod source;
mod source_combat_counter_render;
mod source_combat_pump_render;
mod step_player_events_render;
mod target_group_decode;
mod young_hero_role_render;
pub use action_render::decode_bushido;
pub use source_combat_pump_render::decode_attacks_self_pump;
mod attached_source_counter_render;
mod source_counter_render;
mod source_trigger_effect_render;
mod time_travel_render;
mod tribute_render;
use source_entry_return_render::attack_tokens as source_attack_tokens_render;
mod haunt_render;
mod source_entry_return_render;
use source_entry_return_render::spell_return as source_spell_return_render;
mod attached_granted_ability_group_render;
mod selected_count_render;
mod speed_render;
mod static_assign_as_unblocked_render;
mod static_attached_type_animation_render;
mod static_blocker_power_render;
mod static_characteristic_render;
mod static_cost_filter_render;
mod static_cost_modifier_render;
mod static_flying_blocking_render;
mod static_landwalk_render;
mod static_render;
mod static_selected_render;
mod static_wall_render;
mod station_render;
mod station_striation_render;
mod storied_render;
mod subgame_render;
mod support_render;
mod tap_damage_render;
mod tap_draw_render;
mod tap_opponents_render;
mod tap_render;
mod tapped_target_cost_render;
mod target_exile_render;
mod target_group_tap;
mod target_phasing_render;
mod target_power_render;
mod target_sacrifice_render;
use venture_render::target_rule_render;
mod attached_grant_group_render;
mod attached_keyword_grant_render;
mod attachment_counter_token_render;
mod conditional_attached_keyword_group_render;
mod temporary_control_render;
mod temporary_control_role_render;
mod temporary_control_until_end_render;
mod token;
mod token_creation_attachment_render;
mod token_lifecycle_render;
mod trigger_attached_copy_upkeep_render;
mod trigger_attached_creature_return_render;
mod trigger_attached_damage_token_render;
mod trigger_attached_horror_return_render;
mod trigger_attached_return_token_render;
mod trigger_attached_toughness_life_draw_render;
mod trigger_attached_upkeep_damage_owner_render;
mod trigger_attached_upkeep_random_discard_render;
mod trigger_attached_upkeep_render;
mod trigger_attachment_token_render;
mod trigger_combat_relation_render;
mod trigger_contract_render;
mod trigger_copy_activation_render;
mod trigger_destroy_damage_render;
mod trigger_destroy_unless_paid_render;
mod trigger_draw_destroy_render;
mod trigger_dynamic_render;
mod trigger_entry_effect_render;
mod trigger_ice_combat_render;
mod trigger_modal_render;
mod trigger_optional_untap_render;
mod trigger_owner_hand_render;
mod trigger_public_object_move;
mod trigger_render;
use venture_render::unless_resource_render;
mod upkeep_counter_render;
mod venture_render;
mod ward_render;
pub use render::is_prowess_keyword;
pub use trigger_render::decode_source_entry_damage;
mod fixed_step_counter_render;
mod paradox_render;
mod trigger_snow_render;
mod trigger_source_death_damage_render;
mod trigger_step_counter_render;
mod trigger_unblocked_poison_render;
mod trigger_unblocked_render;
mod trigger_upkeep_creature_sacrifice_render;
mod trigger_upkeep_life_loss_render;
mod typed_action_render;
mod unblocked_optional_damage_render;
mod undergrowth_render;
mod unearth_render;
mod vanishing_render;
mod vocabulary;
#[cfg(test)]
pub(crate) mod vocabulary_characteristic_subtype_tests;
mod vocabulary_subgame;
#[cfg(test)]
#[path = "vocabulary_tests.rs"]
pub(crate) mod vocabulary_tests;
mod zone_render;

mod display;

pub use cache::RulesTextCache;
pub use canonical_ability::CanonicalAbility;
pub use display::{
    DisplayTemplate, DisplayWord, DisplayWordForm, DisplayWordValue, basic_land_type_spelling,
    color_spelling,
};
pub use render::{RulesTextRenderer, validate_rules_text_coverage};
pub use source::{OracleTextSidecar, OracleTextSidecarError};
pub use token::{
    CurrentRulesTextError, CurrentRulesTextReport, NumberStyle, NumberToken, PlayerReference,
    ReminderPolicy, RulesTextBlock, RulesTextBlockSource, RulesTextCoverageError, RulesTextError,
    RulesTextErrorKind, RulesTextRenderReport, RulesTextSubstitution, RulesTextToken,
    RulesTextTokenKind, SemanticTokenKind, TermCase,
};
#[doc(hidden)]
pub use vocabulary::{ATTACHED_REANIMATION_ENTRY_TEXT, ATTACHED_REANIMATION_LEAVE_TEXT};
pub use vocabulary::{
    OPPONENT_GRAVEYARD_X_DEFINITION, casting_restriction_text, color_name, mana_kind_name,
    mana_symbol_text, parse_cardinal, parse_casting_restriction, parse_color_name,
    parse_mana_kind_name, parse_nonnegative_cardinal, variable_maximum_text,
};
#[doc(hidden)]
pub use vocabulary::{
    characteristic_subtype_name, characteristic_subtype_tag, noncreature_subtype_card_type,
};
#[doc(hidden)]
pub use vocabulary_subgame::{life_fraction_phrase, subgame_opening_text, subgame_result_subject};

/// The target group and announced total for a supported chosen damage division.
/// This is pinned compiled-program metadata, not a parse of display text.
#[must_use]
pub fn chosen_damage_division(program: &vizier_rules::Program) -> Option<(u32, crate::NumberExpr)> {
    let decoder = decode::ProgramDecoder::new(program).ok()?;
    let (group, total, _) = decoder.chosen_division_damage().ok()?;
    Some((group, total))
}

/// A complete scheduling producer whose numeric captures are a public target's
/// nonnegative power and a literal zero. The full instruction and capture
/// contract is checked; arbitrary chosen or queried integers are not admitted.
#[must_use]
pub fn scheduled_target_power_boundary(
    program: &vizier_rules::Program,
) -> Option<vizier_rules::ScheduleBoundaryKind> {
    let schedule = schedule_decode::captured_schedule(program)?;
    (matches!(
        schedule.immediate,
        schedule_decode::Immediate::Continuous { target_power: true }
    ) && schedule.subject.kind == vizier_rules::CaptureKind::LockedTarget
        && schedule.subject.tag == 0
        && !schedule.source_release
        && schedule.threshold.is_none())
    .then_some(schedule.boundary)
    .flatten()
}

/// A complete producer whose chosen capture is one public basic-land-type
/// enum. This does not admit arbitrary queried or chosen scalar values.
#[must_use]
pub fn scheduled_land_type_choice_boundary(
    program: &vizier_rules::Program,
) -> Option<vizier_rules::ScheduleBoundaryKind> {
    trigger_ice_combat_render::chosen_snow_landwalk_schedule(program).ok()
}

/// A capture-free source watcher registered by its complete pinned program.
#[must_use]
pub fn scheduled_spell_cast_duration(
    program: &vizier_rules::Program,
) -> Option<vizier_rules::DurationKind> {
    schedule_decode::spell_cast_schedule(program)
}

/// The boundary and the cost of a delayed trigger that a named player may
/// cancel. Only the last instruction of its producer states them, so the
/// instructions before it need no proof. The registration keeps the payer
/// alone.
#[must_use]
pub fn scheduled_cancellation(
    program: &vizier_rules::Program,
) -> Option<(vizier_rules::ScheduleBoundaryKind, u32)> {
    use vizier_rules::{ActionKind, Operation, ProgramKind, ValueType};
    let [
        ..,
        Operation::ConstScheduleBoundary { out: when, value },
        Operation::ConstInt {
            out: price,
            value: cost,
        },
        Operation::ApplyAction {
            kind: ActionKind::ScheduleCancellableProgram,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    let [ability, boundary, payer, amount] = inputs.as_slice() else {
        return None;
    };
    let bound = |register: &vizier_rules::Register, kind| {
        register.value_type == kind && program.parameters.contains(register)
    };
    if program.kind != ProgramKind::TriggerResolution
        || !program.captures.is_empty()
        || boundary != when
        || amount != price
        || !bound(ability, ValueType::Ability)
        || !bound(payer, ValueType::Player)
    {
        return None;
    }
    let cost = u32::try_from(*cost).ok()?;
    (1..=u32::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS))
        .contains(&cost)
        .then_some((*value, cost))
}

/// The pinned top-library face-down move and its delayed registration.
#[must_use]
pub fn scheduled_face_down_source(program: &vizier_rules::Program) -> bool {
    zone_render::validate_top_library_card_face_down_program(program).is_ok()
}

/// The declaration's player and exact attackers are the two public inputs.
#[must_use]
pub fn destroys_nonattackers_from_observed_group(
    catalog: &crate::DefinitionCatalog,
    ability: &crate::AbilityDefinition,
) -> bool {
    ability.trigger.as_ref().is_some_and(|trigger| {
        trigger.event == crate::TriggerEventKind::AttackersDeclared
            && trigger.additional_events.is_empty()
            && trigger.captures.is_empty()
            && trigger.controller_scope == crate::TriggerControllerScope::Any
            && trigger.subject == crate::TriggerSubject::Any
    }) && ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .and_then(object_set_decode::destruction)
        .is_some_and(|decoded| {
            decoded
                .conditions
                .contains(&(vizier_rules::QueryKind::ObjectInSet, false))
        })
}

/// An ordered delayed destruction reads its captured player, attack group and registration turn start.
#[must_use]
pub fn registered_turn_nonattacker_destruction(program: &vizier_rules::Program) -> bool {
    use vizier_rules::{QueryKind, ValueType};
    matches!(program.parameters.as_slice(), [player, attackers, timestamp]
        if [player.value_type, attackers.value_type, timestamp.value_type]
            == [ValueType::Player, ValueType::ObjectSet, ValueType::Int])
        && object_set_decode::destruction(program).is_some_and(|decoded| {
            decoded.selection.controlled()
                && decoded.regeneration
                && decoded.conditions.as_slice()
                    == [
                        (QueryKind::ObjectContinuouslyControlledSinceTimestamp, true),
                        (QueryKind::ObjectInSet, false),
                    ]
        })
}

/// Prove both sides of a linked delayed move before replacing a private
/// predecessor witness with the current card that the payload actually reads.
#[must_use]
pub fn scheduled_face_down_return(
    catalog: &crate::DefinitionCatalog,
    producer: crate::ProgramId,
    payload: crate::AbilityDefId,
) -> bool {
    let Some(linked) = catalog.ability(payload) else {
        return false;
    };
    let Some(caller) = catalog
        .linked_ability_with_role(payload, crate::AbilityLinkRole::LinkedReference)
        .and_then(|id| catalog.ability(id))
    else {
        return false;
    };
    if linked.owner != caller.owner
        || caller.programs.resolution != Some(producer)
        || catalog.linked_ability_pair(caller.id) != Some(payload)
        || catalog
            .program(producer)
            .is_none_or(|program| !scheduled_face_down_source(program))
    {
        return false;
    }
    let boundary = vizier_rules::ScheduleBoundaryKind::controller(vizier_rules::ScheduleStep::End);
    schedule_payload::linked_payload(catalog, caller, Some(boundary))
        .is_some_and(|(decoded, _)| matches!(decoded.action, schedule_payload::PayloadAction::OwnerHand))
        && linked.programs.resolution.and_then(|id| catalog.program(id))
            .is_some_and(|program| matches!(program.parameters.first(), Some(register) if register.value_type == vizier_rules::ValueType::Object))
}
mod activation_suffix_render;

#[path = "contract_blitz_render.rs"]
mod blitz_render;
#[path = "contract_dash_render.rs"]
mod dash_render;
mod offspring_render;
mod squad_render;
mod void_render;
#[path = "contract_warp_render.rs"]
mod warp_render;
#[cfg(test)]
pub(crate) fn assert_packet_contracts() {
    static_render::assert_unrestricted_attached_object_prevention_renders_both_directions();
    attached_keyword_pump_grant_render::tests::attached_pump_keyword_and_granted_trigger_render_as_one_clause();
    static_render::conditional_keyword_pair::tests::recognizes_distinct_controlled_color_conditions(
    );
    static_render::conditional_keyword_pair::tests::rejects_conditions_that_need_more_than_the_or_color_wording();
    render::resolution::assert_attached_toxic_render_contract();
    vocabulary::characteristic_subtype_vocabulary_tests::newly_supported_characteristic_subtypes_roundtrip_without_moving_existing_tags();
    static_selected_render::characteristic_render::attached_land_creature::tests::distinguishes_land_animation_with_and_without_trample();
    static_selected_render::characteristic_render::aura_subtype::tests::recognizes_a_single_attached_creature_subtype_change();
    static_selected_render::characteristic_render::aura_subtype::tests::rejects_other_type_change_shapes();
    static_selected_render::fealty_render::tests::recognizes_fealty_rules_only_for_the_attached_object();
    static_selected_render::restriction_render::tests::renders_each_defender_of_a_group_attack_charge();
    static_render::attached_untap::assert_packet_contracts();
    static_render::transformation::assert_packet_contracts();
    static_selected_render::assert_aura_animation_contract();
    subtype_plural::tests::assert_oracle_plural_forms();
    trigger_contract_render::assert_attached_object_return_render_contract();
    vocabulary::assert_elemental_subtype_contract();
}

pub(crate) fn is_targeted_discover(
    catalog: &crate::DefinitionCatalog,
    ability: &crate::AbilityDefinition,
) -> bool {
    discover_composed_render::render(catalog, ability).is_ok()
}

#[cfg(test)]
pub(crate) use render::gift_text_retains_the_parameter_and_delivery_boundary;

mod trigger_attached_damage_destroy_render;
mod trigger_entry_optional_hand_discard_render;

mod trigger_attached_creature_type_return_render;

mod trigger_attached_controller_return_render;
