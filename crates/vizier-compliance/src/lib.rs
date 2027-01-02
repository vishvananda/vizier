//! Portable compliance-language adapter for Vizier's production MTG engine.

#[cfg(test)]
mod activated_corpus_review_tests;
#[cfg(test)]
mod activated_prevention_packet_tests;
mod adapter;
#[cfg(test)]
mod afflict_foundation_tests;
#[cfg(test)]
mod alliance_entry_packet_tests;
#[cfg(test)]
mod ally_discount_packet_review_tests;
#[cfg(test)]
mod artifact_protection_foundation_tests;
#[cfg(test)]
mod artifact_regeneration_packet_tests;
#[cfg(test)]
mod assign_as_unblocked_foundation_tests;
#[cfg(test)]
mod attached_aura_packet_review_tests;
#[cfg(test)]
mod attached_effect_packet_tests;
#[cfg(test)]
mod attached_return_packet_tests;
#[cfg(test)]
mod aura_counter_damage_packet_tests;
#[cfg(test)]
mod aura_event_packet_review_tests;
#[cfg(test)]
mod aura_event_root_tests;
#[cfg(test)]
mod aura_masticore_packet_review_tests;
#[cfg(test)]
mod aura_split_second_packet_tests;
#[cfg(test)]
mod aura_token_packet_tests;
#[cfg(test)]
mod aura_trigger_review_tests;
#[cfg(test)]
mod awaken_foundation_tests;
#[cfg(test)]
mod backup_foundation_tests;
#[cfg(test)]
mod battalion_foundation_tests;
#[cfg(test)]
mod behold_foundation_tests;
#[cfg(test)]
mod blitz_foundation_tests;
#[cfg(test)]
mod bloodrush_foundation_tests;
#[cfg(test)]
mod boast_packet_tests;
#[cfg(test)]
mod bolster_suspend_packet_tests;
#[cfg(test)]
mod borne_flash_packet_tests;
#[cfg(test)]
mod bounce_regeneration_packet_tests;
#[cfg(test)]
mod bounded_flying_activation_packet_tests;
#[cfg(test)]
mod bushido_buyback_packet_tests;
#[cfg(test)]
mod bushido_packet_tests;
#[cfg(test)]
mod cantrip_packet_tests;
#[cfg(test)]
mod cast_token_transform_packet_tests;
#[cfg(test)]
mod casualty_recipient_tests;
#[cfg(test)]
mod casualty_variable_recipient_tests;
#[cfg(test)]
mod celebration_foundation_tests;
#[cfg(test)]
mod changeling_packet_tests;
#[cfg(test)]
mod characterization_tests;
#[cfg(test)]
mod charm_packet_review_tests;
#[cfg(test)]
mod choose_one_or_more_foundation_tests;
#[cfg(test)]
mod choose_two_foundation_tests;
#[cfg(test)]
mod chosen_color_land_packet_tests;
#[cfg(test)]
mod class_static_original_tests;
#[cfg(test)]
mod class_template_recipient_tests;
mod codec;
#[cfg(test)]
mod combat_attachment_packet_review_tests;
#[cfg(test)]
mod combat_draw_packet_review_tests;
#[cfg(test)]
mod combat_investigate_packet_tests;
#[cfg(test)]
mod combat_keyword_multiple_instances_tests;
#[cfg(test)]
mod commander_draw_life_tests;
#[cfg(test)]
mod commander_foundation_tests;
mod content;
#[cfg(test)]
mod event_body_packet_tests;
#[cfg(test)]
mod rally_retained_tests;
#[cfg(test)]
mod training_retained_tests;
pub use content::with_variant_emblem_templates;
mod content_support;
#[cfg(test)]
mod controlled_cast_foundation_tests;
#[cfg(test)]
mod convert_foundation_tests;
#[cfg(test)]
mod converted_cast_foundation_tests;
#[cfg(test)]
mod corpus_aura_mana_review_tests;
#[cfg(test)]
mod corpus_keyword_spell_packet_tests;
#[cfg(test)]
mod corpus_modal_packet_review_tests;
#[cfg(test)]
mod corpus_packet_review_tests;
#[cfg(test)]
mod corpus_permanent_packet_review_tests;
#[cfg(test)]
mod corpus_snow_ward_packet_tests;
#[cfg(test)]
mod corpus_speed_dredge_packet_tests;
#[cfg(test)]
mod corpus_token_return_packet_tests;
#[cfg(test)]
mod countered_creatures_archive_tests;
#[cfg(test)]
mod cycling_packet_tests;
#[cfg(test)]
mod damage_activation_tests;
#[cfg(test)]
mod dash_modular_packet_tests;
#[cfg(test)]
mod deathtouch_level_packet_tests;
#[cfg(test)]
mod deck_copies_foundation_tests;
#[cfg(test)]
mod defender_keyword_packet_tests;
#[cfg(test)]
mod defender_packet_tests;
#[cfg(test)]
mod descend_foundation_tests;
#[cfg(test)]
mod dies_draw_flying_packet_tests;
#[cfg(test)]
mod discover_chosen_x_archive_tests;
#[cfg(test)]
mod discover_foundation_tests;
#[cfg(test)]
mod disturb_foundation_tests;
#[cfg(test)]
mod draw_template_tests;
#[cfg(test)]
mod dredge_foundation_tests;
#[cfg(test)]
mod dredge_root_tests;
#[cfg(test)]
mod echo_clockwork_packet_tests;
mod elaborate;
#[cfg(test)]
mod embalm_color_packet_tests;
#[cfg(test)]
mod energy_foundation_tests;
#[cfg(test)]
mod entry_creature_packet_tests;
#[cfg(test)]
mod entry_draw_aura_packet_tests;
#[cfg(test)]
mod entry_other_damage_foundation_tests;
#[cfg(test)]
mod entry_reduction_numeric_archive_tests;
#[cfg(test)]
mod entry_reduction_packet_tests;
#[cfg(test)]
mod entry_tap_stun_foundation_tests;
#[cfg(test)]
mod flash_cleanup_foundation_tests;
#[cfg(test)]
mod foundation_kicked_entry_original_tests;
#[cfg(test)]
mod foundation_numeric_unprinted_tests;
#[cfg(test)]
mod foundation_persist_vanishing_original_tests;
#[cfg(test)]
mod foundation_unprinted_combat_effects_tests;
#[cfg(test)]
mod freerunning_foundation_tests;
#[cfg(test)]
mod graveyard_replacement_foundation_tests;
#[cfg(test)]
mod hideaway_foundation_tests;
#[cfg(test)]
mod kicked_entry_packet_review_tests;
#[cfg(test)]
mod kicker_mayhem_packet_review_tests;
#[cfg(test)]
mod lieutenant_foundation_tests;
#[cfg(test)]
mod linked_target_exile_foundation_tests;
#[cfg(test)]
mod madness_variable_original_tests;
#[cfg(test)]
mod oil_counter_packet_review_tests;
mod oracle_identity;
#[cfg(test)]
mod second_draw_counter_variant_original_tests;
pub use oracle_identity::is_published_oracle_id;
#[cfg(test)]
mod professional_wrestler_packet_tests;
#[cfg(test)]
mod prowl_packet_tests;
#[cfg(test)]
mod resting_land_recruitment_packet_tests;
#[cfg(test)]
mod returning_aura_packet_review_tests;
#[cfg(test)]
mod snow_activation_packet_tests;
#[cfg(test)]
mod snow_hybrid_packet_review_tests;
#[cfg(test)]
mod spectacle_foundation_tests;
#[cfg(test)]
mod tap_splicer_packet_review_tests;
#[cfg(test)]
mod temporary_control_role_packet_tests;
#[cfg(test)]
mod time_travel_foundation_tests;
#[cfg(test)]
mod tribal_anthem_packet_review_tests;
#[cfg(test)]
mod upkeep_token_packet_review_tests;
#[cfg(test)]
mod variant_emblem_tests;

#[cfg(test)]
mod annihilator_foundation_tests;
#[cfg(test)]
mod called_coin_receipt_tests;
#[cfg(test)]
mod case_foundation_tests;
#[cfg(test)]
mod chosen_color_mana_foundation_tests;
#[cfg(test)]
mod converge_crystal_foundation_tests;
#[cfg(test)]
mod craft_activated_foundation_tests;
#[cfg(test)]
mod entry_tapped_menace_packet_tests;
#[cfg(test)]
mod entry_token_packet_tests;
#[cfg(test)]
mod equipment_keyword_packet_tests;
#[cfg(test)]
mod equipment_packet_review_tests;
mod error;
#[cfg(test)]
mod escape_exalted_packet_tests;
#[cfg(test)]
mod escape_foundation_tests;
#[cfg(test)]
mod evolve_land_count_packet_tests;
#[cfg(test)]
mod evolve_tests;
#[cfg(test)]
mod exalted_mana_packet_tests;
mod execute;
#[cfg(test)]
mod exert_exhaust_packet_tests;
#[cfg(test)]
mod exert_node_tests;
#[cfg(test)]
mod exploit_foundation_tests;
#[cfg(test)]
mod fabricate_tests;
#[cfg(test)]
mod fading_foundation_tests;
mod fixture;
#[cfg(test)]
mod flash_aura_centaur_packet_tests;
#[cfg(test)]
mod flashback_adventure_packet_tests;
#[cfg(test)]
mod flashback_packet_tests;
#[cfg(test)]
mod flip_foundation_tests;
#[cfg(test)]
mod flying_activation_card_packet_tests;
#[cfg(test)]
mod flying_activation_packet_tests;
#[cfg(test)]
mod flying_composition_packet_tests;
#[cfg(test)]
mod flying_haste_packet_tests;
#[cfg(test)]
mod flying_keyword_packet_tests;
#[cfg(test)]
mod flying_only_packet_tests;
#[cfg(test)]
mod flying_regeneration_packet_tests;
#[cfg(test)]
mod flying_restriction_packet_tests;
#[cfg(test)]
mod flying_scry_packet_tests;
#[cfg(test)]
mod flying_static_packet_tests;
#[cfg(test)]
mod flying_upkeep_packet_tests;
#[cfg(test)]
mod fuse_foundation_tests;
#[cfg(test)]
mod graft_foundation_tests;
#[cfg(test)]
mod hand_inspection_draw_tests;
#[cfg(test)]
mod haste_card_packet_tests;
#[cfg(test)]
mod haste_combat_packet_tests;
#[cfg(test)]
mod haste_hexproof_packet_tests;
#[cfg(test)]
mod heist_view_tests;
#[cfg(test)]
mod hellbent_activation_packet_tests;
#[cfg(test)]
mod heroic_foundation_tests;
#[cfg(test)]
mod hexproof_summoning_packet_tests;
#[cfg(test)]
mod horsemanship_ascend_packet_tests;
#[cfg(test)]
mod hybrid_card_packet_tests;
#[cfg(test)]
mod hybrid_keyword_packet_tests;
#[cfg(test)]
mod hybrid_modifier_packet_tests;
#[cfg(test)]
mod ice_integration_tests;
#[cfg(test)]
mod improvise_morbid_packet_tests;
#[cfg(test)]
mod increment_foundation_tests;
#[cfg(test)]
mod infect_level_packet_tests;
#[cfg(test)]
mod inspired_lifecycle_tests;
#[cfg(test)]
mod irreducible_synthetic_edges_tests;
#[cfg(test)]
mod jump_foundation_tests;
#[cfg(test)]
mod land_entry_damage_tests;
#[cfg(test)]
mod land_entry_scry_original_tests;
#[cfg(test)]
mod land_entry_surveil_tests;
#[cfg(test)]
mod legend_simultaneous_original_tests;
#[cfg(test)]
mod legendary_static_packet_tests;
#[cfg(test)]
mod leveler_regeneration_packet_tests;
#[cfg(test)]
mod library_mill_work_tests;
#[cfg(test)]
mod library_top_permission_tests;
#[cfg(test)]
mod library_top_target_tests;
#[cfg(test)]
mod licid_foundation_tests;
#[cfg(test)]
mod living_metal_tests;
#[cfg(test)]
mod look_and_reveal_tests;
#[cfg(test)]
mod lord_packet_tests;
#[cfg(test)]
mod lurrus_graveyard_tests;
#[cfg(test)]
mod madness_card_packet_tests;
#[cfg(test)]
mod madness_magecraft_speed_packet_tests;
#[cfg(test)]
mod megamorph_equipment_packet_tests;
#[cfg(test)]
mod meld_foundation_tests;
#[cfg(test)]
mod milled_selection_receipt_tests;
#[cfg(test)]
mod modal_face_foundation_tests;
#[cfg(test)]
mod modular_foundation_tests;
#[cfg(test)]
mod morph_card_packet_tests;
#[cfg(test)]
mod morph_phyrexian_packet_tests;
#[cfg(test)]
mod named_conjure_tests;
#[cfg(test)]
mod noncreature_oil_foundation_tests;
#[cfg(test)]
mod object_coin_receipt_tests;
mod observation_text;
mod observe;
#[cfg(test)]
mod offered_sacrifice_scale_tests;
#[cfg(test)]
mod ogw_devoid_activation_tests;
#[cfg(test)]
mod opening_battlefield_tests;
#[cfg(test)]
mod opponent_modifier_case_tests;
#[cfg(test)]
mod oracle_restriction_packet_tests;
#[cfg(test)]
mod outlast_foundation_tests;
#[cfg(test)]
mod pack_tactics_foundation_tests;
mod parse;
#[cfg(test)]
mod persist_integration_tests;
#[cfg(test)]
mod persist_station_packet_review_tests;
#[cfg(test)]
mod player_hexproof_foundation_tests;
#[cfg(test)]
mod power_up_foundation_tests;
#[cfg(test)]
mod protection_card_packet_tests;
#[cfg(test)]
mod pump_scry_packet_tests;
#[cfg(test)]
mod random_combat_expiry_tests;
#[cfg(test)]
mod random_discard_draw_tests;
#[cfg(test)]
mod random_missing_counter_trace_tests;
#[cfg(test)]
mod ransom_note_foundation_tests;
#[cfg(test)]
mod reach_activation_packet_tests;
mod recipient_root_case_audit;
#[cfg(test)]
mod relative_power_foundation_tests;
#[cfg(test)]
mod renown_cascade_packet_tests;
#[cfg(test)]
mod required_block_foundation_tests;
#[cfg(test)]
mod restraint_packet_tests;
#[cfg(test)]
mod restricted_destruction_card_tests;
#[cfg(test)]
mod return_the_favor_root_tests;
#[cfg(test)]
mod reviewed_card_packet_tests;
#[cfg(test)]
mod ritual_of_steel_packet_tests;
#[cfg(test)]
mod sacrifice_activation_packet_tests;
#[cfg(test)]
mod script_permanents;
#[cfg(test)]
mod shadow_shroud_packet_tests;
#[cfg(test)]
mod shuffle_exile_recipient_tests;
#[cfg(test)]
mod simultaneous_sacrifice_root_tests;
#[cfg(test)]
mod skulk_foundation_tests;
#[cfg(test)]
mod sorcerer_role_foundation_tests;
#[cfg(test)]
mod spell_copy_return_root_tests;
#[cfg(test)]
mod spell_mastery_payment_tests;
#[cfg(test)]
mod splice_nonmana_tests;
#[cfg(test)]
mod splice_other_cost_tests;
#[cfg(test)]
mod splice_soulshift_packet_tests;
#[cfg(test)]
mod surveil_equipment_mana_packet_tests;
#[cfg(test)]
mod surveyed_land_packet_tests;
#[cfg(test)]
mod survival_foundation_tests;
mod syntax;
#[cfg(test)]
mod tapped_target_cost_foundation_tests;
#[cfg(test)]
mod targeted_removal_packet_tests;
#[cfg(test)]
mod team_pump_packet_tests;
#[cfg(test)]
mod temporary_control_foundation_tests;
#[cfg(test)]
mod temporary_control_root_tests;
#[cfg(test)]
mod temporary_exile_foundation_tests;
#[cfg(test)]
mod threshold_aura_packet_tests;
#[cfg(test)]
mod threshold_evasion_packet_tests;
#[cfg(test)]
mod token_improvise_packet_tests;
#[cfg(test)]
mod transmute_foundation_tests;
#[cfg(test)]
mod treasure_undying_packet_tests;
#[cfg(test)]
mod turn_keyword_foundation_tests;
#[cfg(test)]
mod typecycling_packet_tests;
#[cfg(test)]
mod upkeep_transform_packet_tests;
#[cfg(test)]
mod upkeep_transform_tests;
#[cfg(test)]
mod virtuous_role_foundation_tests;
#[cfg(test)]
mod waterbend_integration_tests;
#[cfg(test)]
mod web_slinging_foundation_tests;

pub use adapter::{
    AdapterCapabilities, AdapterResult, MAXIMUM_HEADER_BYTES, MAXIMUM_INPUT_BYTES, ability_list,
    capabilities, execute_source, execute_source_with_path, expand_source, run_batch,
    run_batch_paired, run_batch_with_path,
};
pub use adapter::{
    ability_list_in_oracle_pack, check_published_oracle_pack, execute_source_in_match_pack,
    execute_source_in_oracle_pack, expand_source_in_oracle_pack, run_batch_in_match_pack,
    run_batch_in_oracle_pack,
};
pub use codec::{COMPLIANCE_SCHEMA_VERSION, serialize_input};
#[cfg(test)]
pub(crate) use content::{
    CasePackCompiler, compile_case_pack, compile_fixture_pack, compile_local_definitions,
};
pub use elaborate::{
    COMPLIANCE_LANGUAGE_VERSION, DEFAULT_PROFILE, DEFAULT_PROFILE_VERSION, ElaborationCatalog,
    ORACLE_RELEASE, RULES_RELEASE, elaborate_input, elaborate_input_with_catalog,
};
pub use error::{ComplianceError, ComplianceErrorKind};
pub use execute::{
    CaseCategory, ExecutedFixture, ExecutionPath, ExecutionReport, PlayerViewSession,
    execute_fixture, execute_fixture_with_path,
};
pub use fixture::{BuiltFixture, build_fixture};
pub use observation_text::{OBSERVATION_LANGUAGE_VERSION, serialize_observation};
pub use observe::observe;
pub use parse::parse_input;
pub use syntax::{Document, SourceSpan, Statement, SyntaxError, Token, TokenValue, parse_document};

#[cfg(test)]
mod artifact_aura_original_tests;
#[cfg(test)]
mod eerie_dsk_original_tests;
#[cfg(test)]
mod eerie_foundation_original_tests;
#[cfg(test)]
mod eerie_player_view_tests;
#[cfg(test)]
mod enlist_foundation_tests;
#[cfg(test)]
mod ki_counter_foundation_tests;
#[cfg(test)]
mod kinship_player_view_tests;
#[cfg(test)]
mod mobilize_foundation_tests;
#[cfg(test)]
mod myriad_foundation_tests;
#[cfg(test)]
mod player_view_afterlife_tests;
#[cfg(test)]
mod player_view_aftermath_tests;
#[cfg(test)]
mod player_view_airbend_tests;
#[cfg(test)]
mod player_view_alliance_tests;
#[cfg(test)]
mod player_view_bargain_tests;
#[cfg(test)]
mod player_view_blight_tests;
#[cfg(test)]
mod player_view_bolster_tests;
#[cfg(test)]
mod player_view_chosen_color_mana_tests;
#[cfg(test)]
mod player_view_compliance_tests;
#[cfg(test)]
mod player_view_connive_tests;
#[cfg(test)]
mod player_view_creature_type_tests;
#[cfg(test)]
mod player_view_detain_tests;
#[cfg(test)]
mod player_view_emerge_tests;
#[cfg(test)]
mod player_view_forecast_tests;
#[cfg(test)]
mod player_view_graveyard_cost_tests;
#[cfg(test)]
mod player_view_intimidate_tests;
#[cfg(test)]
mod player_view_library_reveal_tests;
#[cfg(test)]
mod player_view_merged_cantrip_tests;
#[cfg(test)]
mod player_view_paradox_tests;
#[cfg(test)]
mod player_view_phyrexian_payment_tests;
#[cfg(test)]
mod player_view_renown_tests;
#[cfg(test)]
mod player_view_return_surveil_tests;
#[cfg(test)]
mod player_view_sneak_tests;
#[cfg(test)]
mod player_view_strive_tests;
#[cfg(test)]
mod player_view_teamwork_tests;
#[cfg(test)]
mod precombat_keyword_duration_tests;
#[cfg(test)]
mod umbra_armor_foundation_tests;

#[cfg(test)]
mod commander_modes_root_tests;
#[cfg(test)]
mod commander_modes_tests;
#[cfg(test)]
mod craft_distinct_types_archive_tests;
#[cfg(test)]
mod fetch_search_tests;
#[cfg(test)]
mod static_token_node_tests;

#[cfg(test)]
mod discard_hand_node_tests;
#[cfg(test)]
mod energy_activation_node_tests;
#[cfg(test)]
mod group_library_choice_tests;
#[cfg(test)]
mod node_activation_observer_tests;
#[cfg(test)]
mod node_becomes_target_tests;
#[cfg(test)]
mod node_keyword_loss_tests;
#[cfg(test)]
mod node_life_gain_total_tests;
#[cfg(test)]
mod node_opposing_caster_payment_tests;
#[cfg(test)]
mod node_remove_all_counters_tests;
#[cfg(test)]
mod node_source_counter_payment_tests;
#[cfg(test)]
mod node_spell_caster_payment_tests;
#[cfg(test)]
mod node_subtype_union_tests;
#[cfg(test)]
mod node_tap_state_tests;
#[cfg(test)]
mod node_turn_player_payment_tests;
#[cfg(test)]
mod node_ward_discard_tests;
#[cfg(test)]
mod noncreature_spell_tests;
#[cfg(test)]
mod perch_gift_archive_tests;
#[cfg(test)]
mod player_view_cloak_tests;
#[cfg(test)]
mod player_view_madness_foundation_tests;
#[cfg(test)]
mod player_view_manifest_dread_tests;
#[cfg(test)]
mod player_view_mentor_tests;
#[cfg(test)]
mod player_view_party_tests;
#[cfg(test)]
mod player_view_planeswalker_tests;
#[cfg(test)]
mod player_view_prototype_tests;
#[cfg(test)]
mod player_view_rebel_search_tests;
#[cfg(test)]
mod player_view_retained_cost_tests;
#[cfg(test)]
mod player_view_retrace_tests;
#[cfg(test)]
mod player_view_saddle_tests;
#[cfg(test)]
mod player_view_suspect_tests;
#[cfg(test)]
mod return_after_tests;
#[cfg(test)]
mod source_counter_cost_node_tests;

#[cfg(test)]
mod player_view_any_player_payment_tests;
#[cfg(test)]
mod player_view_clash_tests;
#[cfg(test)]
mod player_view_entry_mill_tests;
#[cfg(test)]
mod player_view_escalate_tests;
#[cfg(test)]
mod player_view_explicit_payment_tests;
#[cfg(test)]
mod player_view_face_down_tests;
#[cfg(test)]
mod player_view_improvise_foundation_tests;
#[cfg(test)]
mod player_view_library_permission_tests;
#[cfg(test)]
mod player_view_life_payment_tests;
#[cfg(test)]
mod player_view_modal_counter_payment_tests;
#[cfg(test)]
mod player_view_placement_tests;
#[cfg(test)]
mod player_view_player_scalar_tests;
#[cfg(test)]
mod player_view_prepared_tests;
#[cfg(test)]
mod player_view_sequence_tests;
#[cfg(test)]
mod player_view_soulbond_tests;
#[cfg(test)]
mod player_view_spree_tests;
#[cfg(test)]
mod player_view_stack_tests;
#[cfg(test)]
mod player_view_undying_tests;
#[cfg(test)]
mod player_view_unused_trigger_tests;

mod fixture_projection;

#[cfg(test)]
mod max_speed_foundation_tests;
#[cfg(test)]
mod monarch_enchantment_tests;
#[cfg(test)]
mod monarch_foundation_tests;
#[cfg(test)]
mod monarch_root_tests;
#[cfg(test)]
mod oracle_aura_tests;

#[cfg(test)]
mod entry_question_recipient_tests;
#[cfg(test)]
mod liquimetal_coating_root_tests;
#[cfg(test)]
mod new_print_recipient_support_tests;
#[cfg(test)]
mod oscorp_recipient_root_tests;
#[cfg(test)]
mod read_ahead_foundation_tests;
#[cfg(test)]
mod recipient_resolution_boundary_tests;
#[cfg(test)]
mod reinforce_original_tests;
#[cfg(test)]
mod saga_player_view_tests;
#[cfg(test)]
mod starforged_recipient_root_tests;

#[cfg(test)]
mod menace_requirement_tests;

#[cfg(test)]
mod menace_metalcraft_packet_tests;

#[cfg(test)]
mod subtype_pump_tests;

#[cfg(test)]
mod kicked_entry_foundation_tests;
#[cfg(test)]
mod landwalk_packet_tests;
#[cfg(test)]
mod player_view_collect_evidence_additional_tests;
#[cfg(test)]
mod player_view_collect_evidence_tests;
#[cfg(test)]
mod player_view_council_dilemma_tests;

#[cfg(test)]
mod lifelink_card_packet_tests;
#[cfg(test)]
mod resolve_speed_megamorph_packet_tests;

#[cfg(test)]
mod improvise_entry_card_packet_tests;
#[cfg(test)]
mod player_view_scheduled_x_tests;

#[cfg(test)]
mod rebound_regeneration_packet_tests;

#[cfg(test)]
mod paid_flash_foundation_tests;
#[cfg(test)]
mod player_view_conspire_grant_tests;
#[cfg(test)]
mod player_view_conspire_tests;
#[cfg(test)]
mod player_view_replicate_energy_tests;
#[cfg(test)]
mod player_view_replicate_tests;
#[cfg(test)]
mod player_view_squad_tests;
#[cfg(test)]
mod vigilance_token_packet_tests;

#[cfg(test)]
mod prototype_card_packet_tests;

#[cfg(test)]
mod activated_set_keyword_pair_tests;

#[cfg(test)]
mod player_view_assist_tests;
#[cfg(test)]
mod revealed_discard_foundation_tests;

#[cfg(test)]
mod assist_extort_packet_review_tests;

#[cfg(test)]
mod meld_metalcraft_packet_tests;

#[cfg(test)]
mod confluence_detain_packet_tests;
#[cfg(test)]
mod corpus_static_trigger_packet_tests;
#[cfg(test)]
mod outlast_enlist_packet_review_tests;

#[cfg(test)]
mod mana_freeze_lock_packet_tests;

#[cfg(test)]
mod bounded_recruitment_recipient_tests;

#[cfg(test)]
mod hybrid_activation_packet_review_tests;

#[cfg(test)]
mod mentor_charm_review_tests;

#[cfg(test)]
mod optional_entry_integration_tests;
#[cfg(test)]
mod static_incubate_packet_review_tests;

#[cfg(test)]
mod activated_copy_token_archive_tests;
#[cfg(test)]
mod chosen_type_asymmetric_archive_tests;
#[cfg(test)]
mod exhaust_independent_archive_tests;
#[cfg(test)]
mod forecast_creature_reveal_archive_tests;
#[cfg(test)]
mod hexproof_from_green_archive_tests;
#[cfg(test)]
mod ingest_independent_archive_tests;
#[cfg(test)]
mod land_entry_draw_archive_tests;
#[cfg(test)]
mod m15_unprinted_filter_review_tests;
#[cfg(test)]
mod pump_keyword_scry_archive_tests;
#[cfg(test)]
mod repeated_actions_archive_tests;
#[cfg(test)]
mod role_other_controller_archive_tests;
#[cfg(test)]
mod saga_final_sacrifice_archive_tests;
#[cfg(test)]
mod source_sacrifice_pump_archive_tests;
#[cfg(test)]
mod support_spell_six_archive_tests;
#[cfg(test)]
mod synthetic_threshold_archive_tests;
#[cfg(test)]
mod trample_lord_packet_review_tests;
#[cfg(test)]
mod tribal_legend_packet_review_tests;

#[cfg(test)]
mod aura_packet_review_tests;

#[cfg(test)]
mod integrated_recipient_boundary_tests;

#[cfg(test)]
mod activated_aura_packet_review_tests;
#[cfg(test)]
mod aura_granted_control_packet_tests;

#[cfg(test)]
mod attached_damage_packet_tests;
#[cfg(test)]
mod aura_packet_foundation_tests;

#[cfg(test)]
mod death_counter_packet_tests;

#[cfg(test)]
mod attached_aura_review_tests;
#[cfg(test)]
mod aura_activation_packet_tests;
#[cfg(test)]
fn with_test_definitions(source: &str, declarations: &str) -> String {
    if source.contains("\ndefinitions {") {
        source.replacen(
            "\ndefinitions {",
            &format!("\ndefinitions {{ {declarations}"),
            1,
        )
    } else {
        source.replacen(
            "\nstate {",
            &format!("\ndefinitions {{ {declarations} }}\nstate {{"),
            1,
        )
    }
}

#[cfg(test)]
mod aura_attachment_foundation_tests;

#[cfg(test)]
mod attached_token_packet_tests;
#[cfg(test)]
mod aura_corpus_review_tests;
#[cfg(test)]
mod conditional_aura_packet_tests;

#[cfg(test)]
mod aura_death_corpus_review_tests;
#[cfg(test)]
mod aura_draw_packet_tests;
#[cfg(test)]
mod aura_rule_foundation_tests;

#[cfg(test)]
fn oracle_fixture_compiler() -> &'static vizier_content_magic::OracleGrammarCompiler {
    vizier_content_magic::OracleGrammarCompiler::shared().expect("fixture Oracle Grammar")
}

#[cfg(test)]
mod evoke_pitch_archive_tests;
#[cfg(test)]
mod gift_modal_archive_tests;

#[cfg(test)]
mod blood_fountain_archive_tests;

#[cfg(test)]
mod glistening_archive_tests;

#[cfg(test)]
mod sporeweb_hexproof_archive_tests;

#[cfg(test)]
mod station_and_haunt_original_tests;
#[cfg(test)]
mod station_hexmage_archive_tests;

#[cfg(test)]
mod saga_counter_removal_archive_tests;

#[cfg(test)]
mod amass_counter_payment_archive_tests;

#[cfg(test)]
mod innate_flash_alt_cast_original_tests;
#[cfg(test)]
mod rebound_x_original_tests;
#[cfg(test)]
mod scavenge_intrinsic_archive_tests;

#[cfg(test)]
mod riot_intrinsic_archive_tests;

#[cfg(test)]
mod graveyard_exile_foundation_tests;

#[cfg(test)]
mod graveyard_exile_types_foundation_tests;

#[cfg(test)]
mod lurker_roots_tests;
