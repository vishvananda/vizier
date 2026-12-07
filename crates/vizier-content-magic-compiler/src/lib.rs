//! Offline source normalization and Oracle-to-IR compilation.

#[cfg(test)]
mod ability_owner_tests;
mod ability_references;
mod ability_spec;
mod ability_static_rule;
mod activated_ability_cards;
mod artifact;
#[cfg(test)]
mod artifact_tests;
#[allow(
    clippy::large_enum_variant,
    reason = "Typed target recipients keep their existing inline predicate representation"
)]
mod authoring;
#[doc(hidden)]
pub mod capacity_fixture;
#[cfg(test)]
mod capacity_tests;
mod catalog_ability_syntax;
mod catalog_builder;
mod catalog_compiler;
pub use catalog_ability_syntax::{AbilityBinding, AbilityBindings, AbilitySource, LinkedAbility};
mod catalog_frame_syntax;
pub use catalog_frame_syntax::{FrameBinding, FrameBindings, FrameDefinition, FrameSubject};
#[cfg(test)]
mod catalog_tests;
mod characteristic_count;
#[cfg(test)]
mod characteristic_count_tests;
#[cfg(test)]
mod characteristic_creature_count_tests;
#[cfg(test)]
mod characteristic_land_count_tests;
#[cfg(test)]
mod class_draw_shape_tests;
mod class_trigger_shape;
mod compiled_ability_capabilities;
#[cfg(test)]
mod compiled_ability_capabilities_tests;
mod compiler;
mod compiler_ability_grant;
mod compiler_activated;
mod compiler_activated_aura_control;
mod compiler_activated_aura_protection;
mod compiler_activated_aura_type_grant;
#[cfg(test)]
mod compiler_activated_aura_untap;
#[cfg(test)]
mod compiler_activated_capability_tests;
mod compiler_activated_characteristic_bundle;
mod compiler_activated_color;
mod compiler_activated_damage;
mod compiler_activated_granted_sacrifice_draw;
#[cfg(test)]
mod compiler_activated_keyword_tests;
#[cfg(test)]
mod compiler_activated_mana_tests;
#[cfg(test)]
mod compiler_activated_power_up_tests;
mod compiler_activated_random_sacrifice;
mod compiler_activated_self_pump;
mod compiler_activated_snow;
#[cfg(test)]
mod compiler_activated_source_return_assertions;
#[cfg(test)]
mod compiler_activated_team_keyword_tests;
#[cfg(test)]
mod compiler_activated_tests;
#[cfg(test)]
mod compiler_activated_zone_move_cost_tests;
#[cfg(test)]
mod compiler_activation_flying_tests;
mod compiler_activation_graveyard;
mod compiler_activation_mana;
mod compiler_adamant;
mod compiler_adamant_composed;
mod compiler_adapt;
mod compiler_addendum;
#[cfg(test)]
pub(crate) mod compiler_additional_cost_tests;
mod compiler_adventure;
mod compiler_affinity;
mod compiler_afterlife;
#[cfg(test)]
mod compiler_aftermath;
mod compiler_airbend;
mod compiler_animation;
mod compiler_annihilator;
mod compiler_annihilator_control;
mod compiler_ante;
mod compiler_artifact_animation;
#[cfg(test)]
mod compiler_assigned_aura_oracle_tests;
#[cfg(test)]
mod compiler_assigned_aura_tests;
#[cfg(test)]
mod compiler_assigned_corpus_aura_tests;
#[cfg(test)]
mod compiler_assist_tests;
mod compiler_attached_characteristic_override;
#[cfg(test)]
mod compiler_attached_characteristic_override_tests;
#[cfg(test)]
mod compiler_attached_conditional_keyword;
#[cfg(test)]
mod compiler_attached_controller_hand_size;
#[cfg(test)]
mod compiler_attached_hand_size;
#[cfg(test)]
mod compiler_attached_land_characteristics;
mod compiler_attached_land_types;
#[cfg(test)]
mod compiler_attached_lock_tests;
#[cfg(test)]
mod compiler_attached_oracle_tests;
mod compiler_attached_return_token;
mod compiler_attack_player;
mod compiler_attack_requirement;
mod compiler_attacking_prevention;
mod compiler_aura;
#[cfg(test)]
mod compiler_aura_card_cap_tests;
mod compiler_aura_characteristics;
#[cfg(test)]
mod compiler_aura_compound;
mod compiler_aura_continuous;
#[cfg(test)]
mod compiler_aura_graveyard_count;
#[cfg(test)]
mod compiler_aura_noncommander;
mod compiler_aura_owner_bound_evasion;
#[cfg(test)]
mod compiler_aura_packet;
#[cfg(test)]
mod compiler_aura_packet_tests;
#[cfg(test)]
mod compiler_aura_trigger_support_tests;
#[cfg(test)]
mod compiler_aura_union_tests;
#[cfg(test)]
mod compiler_aura_vehicle_tests;
mod compiler_awaken;
mod compiler_backup;
mod compiler_banding;
mod compiler_banding_removal;
#[cfg(test)]
mod compiler_banding_tests;
mod compiler_bargain;
mod compiler_behold;
mod compiler_bestow;
#[cfg(test)]
mod compiler_bestow_flying_tests;
#[cfg(test)]
mod compiler_bestow_order_tests;
mod compiler_blight;
mod compiler_blocker_combat_prevention;
mod compiler_bloodthirst;
mod compiler_bolster;
mod compiler_buyback;
mod compiler_cascade;
mod compiler_case;
mod compiler_cast_copy;
#[cfg(test)]
mod compiler_casting_attacked_tests;
mod compiler_casting_timing;
mod compiler_casualty;
mod compiler_casualty_variable;
mod compiler_champion;
#[cfg(test)]
mod compiler_changeling_tests;
mod compiler_chosen_creature_type;
mod compiler_chosen_player;
mod compiler_chosen_type_pump;
mod compiler_cipher;
mod compiler_clash;
mod compiler_class;
mod compiler_clause_parts;
mod compiler_cloak;
mod compiler_collect_evidence;
#[cfg(test)]
mod compiler_collect_evidence_activation_tests;
#[cfg(test)]
mod compiler_collect_evidence_additional;
mod compiler_combat_assignment;
mod compiler_combat_modification;
mod compiler_combat_partition;
mod compiler_combat_protection;
mod compiler_commander;
#[cfg(test)]
mod compiler_commander_draw_life_tests;
mod compiler_companion;
#[cfg(test)]
mod compiler_conditional_duration_tests;
mod compiler_conditional_toughness_pump;
mod compiler_connive;
mod compiler_connive_plan;
mod compiler_conspire;
mod compiler_conspire_grant;
mod compiler_continuous_captures;
mod compiler_continuous_effect;
mod compiler_control;
mod compiler_control_bounded;
mod compiler_control_related;
mod compiler_controlled_creature_pump;
mod compiler_controlled_play;
mod compiler_converge;
mod compiler_converge_consumers;
#[cfg(test)]
mod compiler_converge_crystal_tests;
mod compiler_converge_entry_draw;
#[cfg(test)]
mod compiler_converge_render_tests;
mod compiler_convert;
#[cfg(test)]
mod compiler_convert_adapt_tests;
mod compiler_convert_trigger;
mod compiler_converted_cast;
#[cfg(test)]
mod compiler_convoke_devour_order_tests;
#[cfg(test)]
mod compiler_convoke_tests;
mod compiler_coordinated_land_selection;
mod compiler_copy;
mod compiler_copy_token;
mod compiler_cost_modifier;
#[cfg(test)]
mod compiler_cost_modifier_graveyard;
#[cfg(test)]
mod compiler_cost_modifier_instant_sorcery;
#[cfg(test)]
mod compiler_cost_modifier_tapped_target;
mod compiler_counter_mana_convert;
#[cfg(test)]
mod compiler_creature_type_choice_tests;
mod compiler_crew;
#[cfg(test)]
mod compiler_curiosity_family_tests;
mod compiler_day_entry;
#[cfg(test)]
mod compiler_day_night_tests;
mod compiler_deck_copies;
mod compiler_discover;
mod compiler_discover_composed;
#[cfg(test)]
mod compiler_discover_tests;
mod compiler_equip;
mod compiler_evoke;
mod compiler_flanking;
mod compiler_room;
#[cfg(test)]
mod compiler_room_printed_tests;
mod compiler_selected_keyword;
mod compiler_teamwork;
mod compiler_voting;
mod compiler_voting_per_ballot;
#[cfg(test)]
mod keyword_layout_tests;
pub use compiler_equip::equip_target_spec;
mod compiler_amass;
mod compiler_amass_composed;
#[cfg(test)]
mod compiler_amass_composed_tests;
#[cfg(test)]
mod compiler_amass_return_tests;
mod compiler_amplify;
mod compiler_ascend;
mod compiler_attachment_counters;
mod compiler_blitz;
mod compiler_casting_text_forms;
mod compiler_chroma;
mod compiler_chroma_reveal;
mod compiler_cleave;
mod compiler_copy_activation;
#[cfg(test)]
mod compiler_corpus_cap_aura_tests;
#[cfg(test)]
mod compiler_corpus_cap_tests;
#[cfg(test)]
mod compiler_corrupted;
#[cfg(test)]
mod compiler_cost_modifier_targeted_tests;
mod compiler_cost_only;
mod compiler_costs;
mod compiler_count_scaled;
mod compiler_counter;
mod compiler_counter_conditional;
mod compiler_counter_move;
mod compiler_counter_placement;
mod compiler_counter_set;
mod compiler_counter_source_power;
mod compiler_countered_creatures;
mod compiler_coven;
mod compiler_craft;
mod compiler_damage;
mod compiler_damage_attached_source;
#[cfg(test)]
mod compiler_damage_draw;
mod compiler_damage_from_each;
mod compiler_damage_source_power;
mod compiler_damage_targeted_set;
mod compiler_dash;
#[cfg(test)]
mod compiler_deathtouch_foundation_tests;
mod compiler_delayed_draw;
#[cfg(test)]
mod compiler_delayed_draw_all_tests;
#[cfg(test)]
mod compiler_delayed_draw_tests;
mod compiler_delayed_keyword;
mod compiler_delayed_life_gain;
mod compiler_delirium;
#[cfg(test)]
mod compiler_delirium_tests;
#[cfg(test)]
mod compiler_delve_tests;
mod compiler_descend;
mod compiler_destroy_related_blockers;
#[cfg(test)]
mod compiler_destroy_then_draw_tests;
mod compiler_destruction;
mod compiler_destruction_payment;
mod compiler_destruction_payment_choice;
mod compiler_destruction_replacement;
mod compiler_detach_attached_object;
#[cfg(test)]
mod compiler_detain;
mod compiler_devoid;
#[cfg(test)]
mod compiler_devoid_tests;
mod compiler_devour;
#[cfg(test)]
mod compiler_disappear_tests;
mod compiler_discard;
mod compiler_discard_followup;
mod compiler_discard_optional;
mod compiler_discard_revealed;
mod compiler_discard_revealed_hosts;
mod compiler_discard_trigger;
mod compiler_disguise;
mod compiler_disturb;
mod compiler_domain;
mod compiler_domain_pump;
#[cfg(test)]
mod compiler_double_strike_tests;
mod compiler_draw;
mod compiler_draw_choose_cards;
mod compiler_draw_each_player;
mod compiler_draw_life;
mod compiler_entry_counter_quantity;
pub use compiler_entry_counter_quantity::{EntryCounterAmount, EntryCounterCountSpec};
mod compiler_draw_observation;
mod compiler_draw_replacement;
mod compiler_fixed_draw_life;
mod compiler_player_events;
mod compiler_selected_count;
pub use compiler_draw_life::DrawLifeCount;
mod compiler_dredge;
mod compiler_emerge;
mod compiler_emerge_tokens;
use compiler_dungeon::compiler_draw_reveal_cast;
#[cfg(test)]
mod compiler_boast_tests;
#[cfg(test)]
mod compiler_drk_capability_tests;
mod compiler_dungeon;
mod compiler_each_opponent_damage;
mod compiler_each_player;
mod compiler_earthbend;
mod compiler_echo;
mod compiler_effects;
mod compiler_embalm;
mod compiler_emblem;
mod compiler_endure;
#[cfg(test)]
mod compiler_endure_tests;
mod compiler_enlist;
mod compiler_entry;
mod compiler_entry_choice;
mod compiler_entry_discard;
#[cfg(test)]
mod compiler_entry_tapped_life_tests;
mod compiler_equalization;
mod compiler_escape;
mod compiler_exert;
#[cfg(test)]
mod compiler_exhaust_tests;
mod compiler_expansion;
mod compiler_exploit;
mod compiler_explore;
mod compiler_explore_target;
mod compiler_extort;
mod compiler_extremal_destruction;
mod compiler_fabricate;
#[cfg(test)]
mod compiler_fabricate_tests;
mod compiler_face_down_cast;
mod compiler_fading;
mod compiler_fateful_hour;
#[cfg(test)]
mod compiler_fem_tests;
mod compiler_ferocious;
mod compiler_fight;
mod compiler_fingerprint;
mod compiler_firebending;
#[cfg(test)]
mod compiler_formidable;
mod compiler_group_keyword;
mod compiler_named_conjure;
pub use compiler_firebending::ManaAmount;
mod compiler_activation_word;
mod compiler_aura_reincarnation;
#[cfg(test)]
mod compiler_borne_flash_tests;
mod compiler_celebration;
mod compiler_conditional_named_modifier;
#[cfg(test)]
mod compiler_fixed_opponent_damage_tests;
mod compiler_flash_cleanup;
#[cfg(test)]
mod compiler_flash_tests;
mod compiler_flashback;
mod compiler_flip;
#[cfg(test)]
mod compiler_flip_tests;
mod compiler_food;
mod compiler_for_mirrodin;
#[cfg(test)]
mod compiler_foretell;
mod compiler_frame_coverage;
mod compiler_freerunning;
mod compiler_fuse;
#[cfg(test)]
mod compiler_fuse_tests;
mod compiler_gift;
mod compiler_gift_riders;
mod compiler_global_attack;
mod compiler_global_cast_flash;
mod compiler_goad;
mod compiler_graft;
mod compiler_granted_ability;
#[cfg(test)]
mod compiler_granted_aura_trigger_tests;
mod compiler_graveyard_discard;
mod compiler_graveyard_exile;
#[cfg(test)]
mod compiler_graveyard_land_play;
mod compiler_hand_inspection;
mod compiler_hand_reset;
mod compiler_hand_size_condition;
mod compiler_harmonize;
mod compiler_hellbent;
mod compiler_hexproof_from;
#[cfg(test)]
mod compiler_hexproof_tests;
mod compiler_hideaway;
#[cfg(test)]
mod compiler_horsemanship_tests;
#[cfg(test)]
mod compiler_ice_capability_tests;
mod compiler_ice_combat;
#[cfg(test)]
mod compiler_ice_cumulative_tests;
#[cfg(test)]
mod compiler_ice_delayed_draw_tests;
#[cfg(test)]
mod compiler_ice_proofs;
#[cfg(test)]
pub(crate) mod compiler_ice_snow_tests;
#[cfg(test)]
mod compiler_ice_tests;
mod compiler_imprint;
#[cfg(test)]
mod compiler_imprint_tests;
#[cfg(test)]
mod compiler_improvise_tests;
mod compiler_incubate;
#[cfg(test)]
mod compiler_indestructible_foundation_tests;
#[cfg(test)]
mod compiler_infect_tests;
mod compiler_infusion;
mod compiler_initiative;
#[cfg(test)]
mod compiler_intimidate_tests;
mod compiler_investigate;
pub(crate) mod compiler_investigate_rider;
mod compiler_investigate_set;
mod compiler_job_select;
#[cfg(test)]
mod compiler_jump_start;
mod compiler_keyword_choice;
#[cfg(test)]
mod compiler_keyword_order_tests;
mod compiler_keywords;
#[cfg(test)]
mod compiler_keywords_multi_protection_tests;
#[cfg(test)]
mod compiler_keywords_ward_tests;
mod compiler_kicked_entry;
mod compiler_kicker;
mod compiler_kinship;
mod compiler_land_counter_choice;
mod compiler_land_entry_return;
mod compiler_land_subtypes;
mod compiler_land_type;
mod compiler_learn;
#[cfg(test)]
mod compiler_leg_capability_tests;
mod compiler_leveler;
mod compiler_library_search;
#[cfg(test)]
mod compiler_library_search_basic_land_tests;
mod compiler_library_top_permission;
#[cfg(test)]
mod compiler_library_top_reveal_tests;
#[cfg(test)]
pub(crate) mod compiler_library_top_tests;
mod compiler_licid;
#[cfg(test)]
mod compiler_licid_tests;
mod compiler_lieutenant;
mod compiler_life_draw;
mod compiler_life_exchange;
mod compiler_life_paid_mana;
mod compiler_linked_exile;
mod compiler_linked_exile_mana;
mod compiler_living_metal;
mod compiler_madness;
#[cfg(test)]
mod compiler_madness_tests;
mod compiler_mana;
#[cfg(test)]
mod compiler_mana_counter_tests;
mod compiler_mana_reflexive;
mod compiler_mana_replacement;
mod compiler_manifest;
mod compiler_manifest_dread;
mod compiler_max_speed;
#[cfg(test)]
mod compiler_max_speed_tests;
mod compiler_mayhem;
#[cfg(test)]
mod compiler_megamorph;
mod compiler_prowl;
mod compiler_prowl_effects;
mod compiler_prowl_riders;
mod compiler_public_object_move;
mod compiler_put_attacking;
mod compiler_radiance;
mod compiler_recruit;
mod compiler_selected_library;
mod compiler_spectacle;
#[path = "ability_spec/meld.rs"]
mod meld_spec;
pub use meld_spec::MeldSpec;
mod compiler_meld;
pub(crate) use compiler_meld::abilities as compiler_meld_abilities;
pub(crate) use compiler_meld::attack as compiler_meld_attack;
pub(crate) use compiler_meld::program as compiler_meld_program;
use compiler_meld::sources as meld_sources;
pub use meld_sources::meld_source_names;
#[cfg(test)]
mod compiler_menace_tests;
mod compiler_metalcraft;
#[cfg(test)]
mod compiler_metalcraft_tests;
mod compiler_miracle;
#[cfg(test)]
mod compiler_miracle_tests;
mod compiler_mobilize;
mod compiler_modal;
#[cfg(test)]
mod compiler_modal_choose_one_or_more_tests;
#[cfg(test)]
mod compiler_modal_choose_two_tests;
#[cfg(test)]
mod compiler_modal_commander_tests;
#[cfg(test)]
mod compiler_modal_destruction_tests;
#[cfg(test)]
mod compiler_modal_dfc_tests;
#[cfg(test)]
mod compiler_modal_draw_tests;
#[cfg(test)]
mod compiler_modal_repeat_tests;
#[cfg(test)]
mod compiler_modal_topdeck_tests;
mod compiler_modular;
mod compiler_monarch;
mod compiler_monstrosity;
mod compiler_morbid;
#[cfg(test)]
mod compiler_morph;
#[cfg(test)]
mod compiler_morph_cost_tests;
mod compiler_movement_results;
mod compiler_mutate;
mod compiler_myriad;
mod compiler_ninjutsu;
mod compiler_numeric;
mod compiler_object_count;
mod compiler_object_set;
mod compiler_object_set_controlled;
mod compiler_object_set_move;
mod compiler_observed_pump;
mod compiler_offspring;
mod compiler_opening_battlefield;
mod compiler_squad;
pub use vizier_content_magic::SquadCost;
mod compiler_bounded_player_draws;
mod compiler_library_mill_walk;
mod compiler_living_weapon;
mod compiler_modifier_tap;
mod compiler_opponent_card_flow;
mod compiler_opponent_counter_pump;
#[cfg(test)]
mod compiler_opponent_creatures_tests;
mod compiler_optional_destruction;
mod compiler_opus;
mod compiler_ordered_zones;
#[cfg(test)]
mod compiler_ordered_zones_surveil_composed_tests;
mod compiler_outlast;
mod compiler_paid_flash;
mod compiler_paradox;
#[cfg(test)]
mod compiler_parameterized_keyword_order;
mod compiler_parley;
#[cfg(test)]
mod compiler_party;
mod compiler_permanent_condition;
#[cfg(test)]
mod compiler_permanent_condition_tests;
mod compiler_permanent_guard;
mod compiler_phasing;
mod compiler_player_counters;
#[cfg(test)]
mod compiler_player_hexproof;
mod compiler_player_life_loss;
#[cfg(test)]
mod compiler_players_cant_gain_life;
mod compiler_plot;
mod compiler_populate;
mod compiler_power_destroy_riders;
mod compiler_prepare;
mod compiler_prevention;
mod compiler_prevention_target;
mod compiler_program_remap;
mod compiler_program_sequence;
mod compiler_proliferate;
#[cfg(test)]
mod compiler_protection_artifact_tests;
#[cfg(test)]
mod compiler_protection_color_tests;
#[cfg(test)]
mod compiler_protection_keyword_order_tests;
mod compiler_prototype;
mod compiler_public_library_piles;
mod compiler_pump_scry;
#[cfg(test)]
mod compiler_pump_surveil_tests;
mod compiler_raid;
mod compiler_raid_not_attacked;
mod compiler_random;
mod compiler_ravenous;
mod compiler_rebound;
mod compiler_reconfigure;
mod compiler_reflexive;
mod compiler_reminder;
mod compiler_renown;
mod compiler_replicate;
mod compiler_resolution_movement;
mod compiler_resolution_number;
mod compiler_resolution_object;
mod compiler_resolution_selection;
mod compiler_resource_payment;
#[cfg(test)]
mod compiler_retrace;
mod compiler_revealed_creature;
mod compiler_revolt;
mod compiler_riot;
mod compiler_role_composed;
mod compiler_role_damage;
mod compiler_role_entry_reflexive;
mod compiler_role_reflexive;
mod compiler_role_token;
mod compiler_simultaneous_sacrifice;
mod compiler_sneak;
mod compiler_time_travel;
mod compiler_tribute;
mod compiler_turn_mana;
mod compiler_young_hero_role;
pub use ability_spec::{CapturedRuleProcedure, CapturedRuleSelection};
pub use activated_ability_cards::Source as ActivatedAbilityCardSource;
mod compiler_haunt;
#[cfg(test)]
mod compiler_read_ahead_tests;
mod compiler_rule_effect;
mod compiler_rule_effect_procedure;
mod compiler_ruleset;
#[cfg(test)]
mod compiler_sacrifice_or_pay;
mod compiler_saddle;
mod compiler_saga;
mod compiler_schedule;
mod compiler_schedule_cancellable;
#[cfg(test)]
mod compiler_shadow_tests;
#[cfg(test)]
mod compiler_shroud_tests;
mod compiler_skip_replacement;
#[cfg(test)]
mod compiler_skulk_tests;
mod compiler_snow_land;
mod compiler_snow_predicate;
mod compiler_soulbond;
mod compiler_soulbond_static;
mod compiler_source_count_condition;
#[cfg(test)]
pub(crate) mod compiler_source_counter_activation_tests;
mod compiler_source_counter_draw;
#[cfg(test)]
mod compiler_source_counter_targets;
mod compiler_source_counters;
mod compiler_source_counters_death_condition;
mod compiler_source_keyword_order;
mod compiler_source_power_condition;
mod compiler_source_power_mana;
mod compiler_speed;
#[cfg(test)]
mod compiler_speed_tests;
mod compiler_spell_additional_cost;
#[cfg(test)]
mod compiler_spell_mastery;
mod compiler_spell_prohibition;
mod compiler_splice;
#[cfg(test)]
mod compiler_splice_tests;
mod compiler_split;
#[cfg(test)]
mod compiler_split_second_render_tests;
mod compiler_staged_counter_payment;
mod compiler_static;
mod compiler_static_attached_aura;
#[cfg(test)]
mod compiler_static_attached_aura_tests;
mod compiler_static_color_effects;
#[cfg(test)]
mod compiler_static_color_power_toughness;
mod compiler_static_damage;
mod compiler_static_flying_blocking;
#[cfg(test)]
mod compiler_static_flying_blocking_tests;
mod compiler_static_flying_only;
#[cfg(test)]
mod compiler_static_grant_tests;
mod compiler_static_graveyard_abilities;
mod compiler_static_land_play;
#[cfg(test)]
mod compiler_static_lord_support;
#[cfg(test)]
mod compiler_static_other_controlled;
#[cfg(test)]
mod compiler_static_other_controlled_subtype_support;
#[cfg(test)]
mod compiler_static_other_creatures;
#[cfg(test)]
mod compiler_static_other_subtype_keyword;
#[cfg(test)]
mod compiler_static_other_subtype_power_toughness;
mod compiler_static_power_toughness;
mod compiler_static_replacement;
mod compiler_static_required_blocking;
mod compiler_static_restrictions;
mod compiler_static_selected;
mod compiler_static_targeting_color;
#[cfg(test)]
mod compiler_static_turn_keyword;
mod compiler_static_turn_restrictions;
#[cfg(test)]
mod compiler_static_unlimited_blocking_tests;
mod compiler_station;
mod compiler_station_counters;
mod compiler_station_grants;
#[cfg(test)]
mod compiler_step_trigger_tests;
mod compiler_storage_counters;
mod compiler_stored_integer;
mod compiler_storied;
mod compiler_storm;
#[cfg(test)]
mod compiler_strive;
mod compiler_structured;
mod compiler_subgame;
mod compiler_sunburst;
mod compiler_support;
mod compiler_support_temporary_control;
mod compiler_surge;
mod compiler_suspect;
mod compiler_suspect_lower;
mod compiler_suspend;
mod compiler_tap;
mod compiler_tap_damage;
mod compiler_tap_next_untap;
mod compiler_tap_state_draw;
mod compiler_tap_target;
#[cfg(test)]
mod compiler_tap_up_to_two_tests;
mod compiler_target_counter_bundle;
mod compiler_target_exile;
mod compiler_target_group_effect;
mod compiler_target_player;
mod compiler_target_prevention;
mod compiler_target_redirection;
use compiler_dungeon::compiler_target_rule;
mod compiler_temporary_control;
mod compiler_temporary_control_role;
mod compiler_temporary_pump;
#[cfg(test)]
mod compiler_temporary_pump_treasure_tests;
mod compiler_text_words;
mod compiler_threshold;
mod compiler_token;
mod compiler_token_copy;
mod compiler_token_copy_exceptions;
mod compiler_token_damage;
mod compiler_token_reminder;
pub use compiler_token::predefined_token;
mod authoring_mana;
pub use authoring_mana::{
    AuthoringManaCost, AuthoringManaError, MAX_AUTHORING_COST_BYTES, parse_authoring_mana_cost,
};
mod authoring_vocabulary;
pub use authoring_vocabulary::{
    AuthoringChoice, AuthoringManaChoice, AuthoringSubtype, AuthoringVocabulary,
    authoring_vocabulary, authoring_vocabulary_from_catalog,
};
mod compiler_context_syntax;
mod compiler_self_temporary;
mod compiler_target_sacrifice;
mod compiler_toxic;
#[cfg(test)]
mod compiler_transform_keyword_order_tests;
mod compiler_trigger_cardpack_lowering;
mod compiler_trigger_condition;
mod compiler_trigger_controller_binding;
mod compiler_trigger_counter_double_power_draw;
mod compiler_trigger_died_condition;
mod compiler_trigger_effect_sequence;
mod compiler_trigger_effect_sequence_many;
#[cfg(test)]
mod compiler_triggered_divided_damage;
#[cfg(test)]
mod compiler_triggered_entry_divided_damage;
mod compiler_triggers;
#[cfg(test)]
mod compiler_triggers_land_damage_tests;
mod compiler_turn_damage;
mod compiler_turn_face_up;
mod compiler_types;
pub use compiler_context_syntax::{
    AbilityContextSource, AbilityContextSubject, AbilityContextSyntax,
};
#[cfg(test)]
mod compiler_umbra_armor_tests;
mod compiler_unblocked_redirection;
mod compiler_undergrowth;
mod compiler_undying;
mod compiler_untap_step;
mod compiler_upkeep;
#[cfg(test)]
mod compiler_upkeep_counter;
mod compiler_value_choice;
mod compiler_value_choice_attached;
mod compiler_vanishing;
#[cfg(test)]
mod compiler_vanishing_tests;
#[cfg(test)]
mod compiler_variable_source_counter_tests;
mod compiler_variable_x;
use compiler_dungeon::venture as compiler_venture;
mod compiler_virtuous_role;
mod compiler_vivid;
mod compiler_void;
mod compiler_ward;
mod compiler_warp;
mod compiler_waterbend;
#[cfg(test)]
mod compiler_waterbend_cast;
mod compiler_web_slinging;
#[cfg(test)]
mod compiler_wither_tests;
mod compiler_zone_move;
mod coverage;
#[cfg(test)]
use compiler_dungeon::source_tests as dungeon_sources_tests;
#[cfg(test)]
mod compiler_selector_tests;
mod effect_structure;
mod evidence;
mod hash;
mod land_count_contribution;
mod life_fraction;
mod middle_tier;
mod oracle_comparison;
mod player_life;
#[cfg(test)]
mod rule_operand_render_tests;
mod rules_text;
#[cfg(test)]
mod rules_text_keyword_position_tests;
#[cfg(test)]
mod rules_text_prowess_tests;
#[cfg(test)]
mod rules_text_static_targeted_cost_tests;
#[cfg(test)]
mod rules_text_static_tests;
#[cfg(test)]
mod rules_text_tests;
#[cfg(test)]
mod runtime_static_cost_tests;
#[cfg(test)]
mod runtime_static_land_play_permission_tests;
#[cfg(test)]
mod runtime_static_permission_tests;
#[cfg(test)]
mod runtime_static_program_tests;
#[cfg(test)]
mod runtime_static_restriction_tests;
mod scryfall;
#[cfg(test)]
mod scryfall_tests;
pub mod self_spell_cost_reduction;
mod semantic_tag;
mod semantics;
mod source;
pub use compiler_dungeon::source_geometry as source_dungeon;
mod source_flip;
mod source_owner_life;
#[cfg(test)]
mod spell_contract_tests;
mod token_key;
mod token_vocabulary;
#[cfg(test)]
mod validate;

pub use ability_spec::{
    AbilitySpec, ActivatedCostScope, ActivationSpec, AdditionalCostExtension, AdditionalCostSpec,
    AwakenSpec, BasePowerToughnessValue, BinaryBranchKind, BlockPowerRestriction, BlockProhibition,
    BlockerRestrictionSpec, BoundedZoneCardTypes, CleaveCostSpec, CloakSpec, CombatCountSpec,
    CombatParticipationRole, CostModificationSubject, CounterChangeAmount, DamageLifeGainLimit,
    DamagePreventionAmount, DamagePreventionRider, DamagePreventionSubject,
    DamageReplacementAmount, DamageReplacementOutcome, DamageSourceSpec, DelayedObjectEvent,
    DestructionPaymentPayer, DestructionPaymentSelection, EffectCondition, EffectDuration,
    EffectPlayer, EffectRecipient, EffectSpec, EvenlyDividedDamageRecipients, ExploitPayoff,
    FaceUpSubject, FightParticipant, GrantedMoveAbility, HandResetDraw, HandResetMovement,
    HandShufflePlayers, InspectionSubject, LibrarySearchPlan, LibraryTopAction,
    LifePaidManaPermissionSpec, LinkedExileProcedureKind, ManaKindSource, ManaValueOutput,
    ModeChoiceExtension, ModeChoiceSpec, ModeSpec, ObjectNumericValue, ObjectRelationKind,
    ObjectSetDestruction, ObjectSetExtremum, ObjectSetFilter, ObjectSetSelection,
    ObjectSetSelector, ObjectSetTapHistory, ObjectSetZoneChangeFollowup, ObjectSetZoneChangeReason,
    ObjectSetZoneChangeSelection, PhasingReturn, PhasingSubject, PlayerCounterRecipients,
    PreventedDamageKind, PreventionPaymentSpec, RandomHandProcedureKind, RelatedObjectSetSelector,
    ReplacementEffectSpec, ResolutionNumberExpressionSpec, ResolutionObjectChoiceSpec,
    ResolutionObjectSpec, ResolutionPaymentCostSpec, ResolutionPaymentSpec,
    ResolutionSacrificeSpec, ResourceSequenceKind, ScheduledObjectAction, ScheduledPayload,
    SourceCounterCostSpec, SourcePowerDamage, SpellCopySpec, SpellEffectSpec,
    StaticPermanentEffect, StaticRuleEffect, TargetChooser, TargetCountBinding,
    TargetCountCostIncreaseSpec, TargetMoveSpec, TargetSpec, TargetSpecCharacteristic,
    TargetSpecCharacteristicComparison, TargetSpecComparison, TargetSpecControllerRelation,
    TargetSpecNumericComparison, TargetSpecNumericValue, TargetSpecObjectRole,
    TargetSpecOwnerRelation, TargetSpecPredicate, TriggerConditionSpec,
    TriggerObservationCondition, TriggerSpec, UnblockedDamageAmount, VariableDefinition,
};
pub use artifact::{CardPackCompileError, card_source_hash};
#[cfg(test)]
pub(crate) use artifact::{
    compile_cardpack_artifact, compile_oracle_fixture_artifact,
    compile_oracle_fixture_artifact_with_ruleset,
};
pub use authoring::{
    AbilityAst, CreatureTarget, DestroyTargetSelector, HandSizeDifference, KeywordConstraint,
    MagicAbilityVocabulary, MassDamageSelector, MoveTargetSelector, PermanentSelector,
    ResolutionObjectOwnerSpec, SetTappedRecipient, StaticPermanentSelector, TokenEntryMode,
    TokenSpec, TriggerEffect, ZoneMoveDestination, ZoneMovePlacement,
};
pub use catalog_builder::build_catalog;
pub use catalog_compiler::{
    CatalogAppendError, CatalogCompilationError, CatalogCompiler, CatalogRulesTextPolicy,
    CompiledCatalog, CompiledExecutionCatalog, compile_catalog, compile_inputs, extend_catalog,
    link_catalog_dependencies,
};
pub use class_trigger_shape::decode_dies_draw;
pub use compiler::{
    CardCompilerInput, CompiledAbility, CompiledCard, CompiledMode, CompiledToken, FrameSource,
    FrameSyntax, FrameSyntaxSubject, StructuredAbility, compile_structured_card, default_ruleset,
};
#[cfg(feature = "oracle-grammar")]
pub use compiler::{OracleGrammarCompiler, OracleGrammarLoadError, OracleGrammarSnapshot};
#[cfg(test)]
pub(crate) use compiler::{
    audit_oracle_fixtures, compile_json_line, compile_oracle_fixture, compiler_hash,
};
pub use compiler_reminder::ReminderError;
pub use compiler_splice::{SpliceQualificationSpec, SpliceSpec};
pub use compiler_triggers::exalted::exalted_keyword;
pub use compiler_triggers::mentor::mentor_keyword;
pub use compiler_triggers::prowess_keyword;
pub use compiler_triggers::rampage_keyword;
pub use evidence::{
    EVIDENCE_VERSION, EvidenceError, EvidenceManifest, PromotedCards, draft_evidence, promote_cards,
};
pub use middle_tier::MiddleTierUsage;
pub use oracle_comparison::{
    normalize_oracle_for_card_comparison, normalize_oracle_for_comparison,
};
pub use scryfall::{
    ScryfallAdapterError, ScryfallSetImportError, SetInventory, SetInventoryCard,
    decode_scryfall_json_line, import_scryfall_set_json_lines, import_scryfall_sets_json_lines,
};
pub use semantics::ruleset_for_cards;
pub use source::{
    CardComponentSource, CardFaceSource, CardSource, ComponentRelation, NormalizeError,
    NormalizeErrorKind, NormalizedCard, PrintingFacts, TypeLine as SourceTypeLine, normalize,
};
pub use vizier_content_magic::CardTypeChangeMode;
pub use vizier_content_magic::*;
pub use vizier_rules::{
    DurationCharacteristic, DurationComparison, DurationCondition, DurationObject, DurationPlayer,
    DurationStep, MAXIMUM_BOUNDED_ITEMS, ProposalKind, RegionKind, ScheduleBoundaryKind,
    ScheduleStep,
};

#[doc(hidden)]
pub mod runtime_test_support {
    use vizier_rules::{Program, RestrictionKind};

    use crate::{BasicLandType, ManaColor, ManaKind, PermanentType, UntapRestrictionSubject};

    #[must_use]
    pub fn constant_restriction_program(values: Vec<i64>, kind: RestrictionKind) -> Program {
        crate::compiler_effects::constant_restriction_program(values, kind)
    }

    #[must_use]
    pub fn static_spell_cost_increase_program(color: ManaColor, generic: u32) -> Program {
        crate::compiler_static::static_spell_cost_increase_program(color, generic)
    }

    #[must_use]
    pub fn static_activated_ability_cost_increase_program(
        color: ManaColor,
        permanent_type: PermanentType,
        generic: u32,
    ) -> Program {
        crate::compiler_static::static_activated_ability_cost_increase_program(
            color,
            permanent_type,
            generic,
        )
    }

    #[must_use]
    pub fn static_mana_spend_as_program(actual: ManaKind, allowed_as: ManaKind) -> Program {
        crate::compiler_static::static_mana_spend_as_program(actual, allowed_as)
    }

    #[must_use]
    pub fn static_block_power_restriction_program(minimum_attacker_power: i64) -> Program {
        crate::compiler_static::static_block_power_restriction_program(minimum_attacker_power)
    }

    #[must_use]
    pub fn static_additional_block_capacity_program(additional: u16) -> Program {
        crate::compiler_static::static_additional_block_capacity_program(additional)
    }

    #[must_use]
    pub fn static_attack_basic_land_requirement_program(land_type: BasicLandType) -> Program {
        crate::compiler_static::static_attack_basic_land_requirement_program(land_type)
    }

    #[must_use]
    pub fn static_untap_restriction_program(subject: UntapRestrictionSubject) -> Program {
        crate::compiler_static::static_untap_restriction_program(subject)
    }

    #[must_use]
    pub fn static_players_skip_untap_steps_program() -> Program {
        crate::compiler_static::static_players_skip_untap_steps_program()
    }

    #[must_use]
    pub fn static_redirect_unblocked_combat_damage_to_self_program() -> Program {
        crate::compiler_static::static_redirect_unblocked_combat_damage_to_self_program()
    }
}

#[cfg(test)]
mod compiler_static_sliver_tests;
#[cfg(test)]
mod snow_mana_tests;

/// Shared cold syntax inventory and admitted receipt projection.
pub mod syntax_evidence;

/// Independently admitted, stable per-card syntax evidence drafts.
pub mod card_syntax_evidence;

pub mod evidence_v1;

#[cfg(test)]
mod compiler_conditional_color_tests;
#[cfg(test)]
mod compiler_static_attached_activation_restriction;
mod compiler_static_attached_permanent_restrictions;

pub use ability_spec::{
    EffectPrimitive, MagicAttachedMovementPolicy, MagicCharacteristic, MagicCharacteristicKeys,
    MagicCharacteristicSetRelation, MagicCharacteristicSetSelection, MagicCounterSetSelection,
    MagicDesignation, MagicEffectVocabulary, MagicLibraryRegion, MagicMovementSetSelection,
    ObjectDesignation, ResourceRecipient, SourceMovement, SourceMovementFollowup,
};
pub use vizier_content_text::characteristics::CharacteristicValues;
pub use vizier_content_text::effect::{ObjectSetChoice, SourceMovementObject, StoredIntegerTiming};

mod compiler_damage_controller_life;

mod compiler_damage_token_creation;
mod compiler_damage_trigger_attached;
#[cfg(all(test, feature = "oracle-grammar"))]
mod published_test_sources;
