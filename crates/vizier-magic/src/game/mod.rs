mod actions;
mod actions_search_fast;
mod engine_record;
mod state_rule_host;
pub use engine_record::{MagicEngineRecord, StoredOutcome, StoredResume};
pub(crate) mod ability_resolutions;
#[cfg(test)]
mod ability_resolutions_tests;
mod actions_cast_request;
mod activation;
mod activation_announcement;
mod activation_condition_distinct_power;
mod activation_condition_flying;
mod activation_condition_total_power;
mod activation_stack;
mod activation_timing;
mod activation_variables_validation;
mod addendum;
mod additional_cost;
mod adventure_inventory;
mod adventure_layout;
mod adventure_ownership;
mod aftermath;
mod airbend;
mod alternative_cost_variables;
mod analysis;
mod analysis_observation;
mod annihilator;
#[cfg(test)]
mod announced_x_tests;
mod ascend;
mod attach_object;
mod attached_object_detach;
mod attached_object_move;
mod attached_object_return;
mod attached_restriction_ignore;
#[cfg(test)]
mod attached_restriction_ignore_tests;
mod attack_ban;
mod attack_cap;
mod attack_defenders;
mod attack_direction;
mod attack_drag;
mod attack_eligibility;
mod aura_entry;
mod aura_reanimation;
mod aura_reattachment;
mod aura_reincarnation;
mod battle;
mod cast_record;
mod crime_history;
mod cumulative_upkeep_act;
pub use attack_defenders::{AttackerDefender, VisibleDefender};
mod artifact_name_group_win;
mod attack_requirement;
mod attacking_tokens;
mod aura_indestructible_replacement;
#[cfg(test)]
mod aura_packet_view_tests;
mod aura_resolution;
mod awaken;
#[cfg(test)]
mod back_face_entry_choice_tests;
mod bargain;
mod basic_land_type_choice;
mod bestow;
mod block_oracle;
mod blocking_predicates;
mod bloodthirst;
#[cfg(test)]
mod boast_tests;
mod bolster;
mod boundary;
mod boundary_work;
pub use boundary_work::{
    BoundaryGameFrame, BoundaryObservedTrigger, BoundaryTurnStart, BoundaryWork,
};
mod buyback;
mod cast_method;
mod cast_origin;
pub(crate) mod casting_abilities;
mod casting_branch;
mod casting_form;
mod casting_form_offer;
mod casting_payment_admission;
mod casualty;
mod casualty_variable;
mod chosen_color_mana;
#[cfg(test)]
mod chosen_color_mana_choice_tests;
mod chosen_hand_discard;
mod chosen_object_sequence;
mod cloak;
mod cloak_pile;
mod coin_flip_life_stakes;
mod collect_evidence;
mod collect_evidence_cast;
mod collect_evidence_triggers;
mod companion;
mod crime_audit;
pub use companion::CompanionSelection;
#[cfg(test)]
pub(crate) fn assert_companion_contract() {
    companion::tests::contract();
}
#[cfg(test)]
mod cycling_tests;
mod face_down_cost;
#[cfg(test)]
mod face_down_exile_filter_tests;
mod first_draw_reveal;
mod forbidden_change;
mod forecast;
#[cfg(test)]
mod granted_protection_scale_tests;
mod land_entry_values;
mod ninjutsu;
#[cfg(test)]
mod rebellion_of_the_flamekin_tests;
#[cfg(test)]
mod relative_power_tests;
mod skulk;
mod sneak;
mod sneak_recipient;
mod teamwork;
mod teamwork_announcement;
#[cfg(test)]
mod yuriko_the_tigers_shadow_tests;

#[cfg(test)]
pub(crate) fn assert_coin_flip_life_stakes_contract() {
    coin_flip_life_stakes::assert_coin_flip_life_stakes_contract();
}

#[cfg(test)]
mod additional_cost_counted_tests;
#[cfg(test)]
mod aura_packet_tests;
#[cfg(test)]
mod available_mana_scale_tests;
#[cfg(test)]
mod cardpack_parts_tests;
mod cascade;
mod case;
mod champion;
mod class_level;
#[cfg(test)]
mod cleave_tests;
mod combat;
mod combat_attached_triggers;
mod combat_attack_payment;
mod combat_banding;
mod combat_blocker_count;
mod combat_casting_restriction;
mod combat_companion;
mod combat_declaration_payment;
mod combat_effect;
#[cfg(test)]
mod combat_horsemanship_tests;
#[cfg(test)]
mod combat_melee_tests;
pub(crate) mod combat_membership;
mod combat_opponents;
mod combat_pair_triggers;
mod combat_partition;
mod combat_partition_unblocked_triggers;
mod combat_reassignment;
mod combat_target_payment;
#[cfg(test)]
mod combat_targeting_tests;
#[cfg(test)]
pub(crate) mod combat_tests;
mod combat_trigger_definitions;
mod command;
mod command_object_group;
mod command_resume;
mod commander_cast;
mod commander_modes;
mod commander_redirect;
mod commander_return;
mod committed_hash;
#[cfg(test)]
mod computed_mana_scale_tests;
mod concession;
pub(crate) mod condition_program;
mod conditional_zone_move;
#[cfg(test)]
mod conformity_eligibility_tests;
#[cfg(test)]
mod conformity_layer_tests;
mod conjured_card;
mod conspire;
mod conspire_grant;
pub(crate) mod control_continuity;
mod converge;
mod copy_effect;
mod core_action_counter_distribution;
mod core_action_face_up;
mod core_action_life_drain;
mod core_action_plan;
mod core_action_primitives;
mod cost_condition;
mod cost_count;
mod counted_replacement;
mod counter_actor;
mod counter_designation;
mod counter_destruction_replacement;
mod counter_duplicate;
mod counter_kind;
mod counter_limit;
mod counter_move;
mod counter_placement_triggers;
#[cfg(test)]
mod counter_placement_triggers_tests;
mod counter_removal_trigger;
#[cfg(test)]
mod counter_removal_trigger_tests;
mod counter_remove_all;
mod counter_replacement;
pub(crate) mod countered_creatures;
#[cfg(test)]
mod coven_tests;
pub(crate) mod creature_power;
mod decision_commands;
mod decision_enumeration;
mod decision_indices;
mod decision_modes;
mod decision_objects;
mod decision_scalar;
mod decision_targets;
mod decision_trigger_order;
#[cfg(test)]
mod defined_value_scale_tests;
mod destruction_life_payment;
mod destruction_payment;
mod draw_life_count;
mod dungeon;
mod earthbend;
mod effect_capture_layout;
mod energy_cast;
mod entry_base;
mod entry_effects;
mod entry_life_payment;
mod entry_object_payment;
mod entry_operations;
#[cfg(test)]
mod entry_other_damage_tests;
mod entry_payment;
mod entry_restriction;
mod entry_results;
#[cfg(test)]
mod entry_search_tests;
mod entry_tapped_life;
mod entry_values;
#[cfg(test)]
mod equipment_mana_tests;
mod event_tallies;
#[cfg(test)]
mod evolve_tests;
mod face_up_choice;
#[cfg(test)]
mod fighting_chance_tests;
#[cfg(test)]
mod full_game_tests;
mod game_action;
#[cfg(test)]
mod granted_static_scale_tests;
pub(crate) mod graveyard_exile_rule;
#[cfg(test)]
mod hellbent_tests;
#[cfg(test)]
mod hexproof_from_tests;
#[cfg(test)]
mod hexproof_tests;
#[cfg(test)]
mod hymn_to_tourach_tests;
#[cfg(test)]
mod increment_tests;
#[cfg(test)]
mod infect_tests;
mod initiative;
#[cfg(test)]
mod initiative_tests;
mod land_animation;
mod life_paid_mana;
mod live_rules;
#[cfg(test)]
mod max_speed_graveyard_tests;
#[cfg(test)]
mod max_speed_tests;
#[cfg(test)]
mod offered_sacrifice_scale_tests;
mod pair_history;
#[cfg(test)]
mod performed_totals_tests;
mod permanent_designation;
mod perpetual;
#[cfg(test)]
mod perpetual_tests;
#[cfg(test)]
mod piles_tests;
#[cfg(test)]
mod planeswalker_damage_tests;
mod player_departure;
pub(crate) mod player_facts;
pub(in crate::game) mod player_relations;
#[cfg(test)]
mod projection_offered_library_tests;
mod random_block_assignment;
mod remembered_player;
mod repeated_graveyard_choice;
mod resolution_evaluation_revealed_creature;
mod resource_equalization;
mod resource_production;
mod room;
mod rule_query_effect;
mod self_granted_ability_identity;
#[cfg(test)]
mod shroud_tests;
#[cfg(test)]
mod soul_immolation_tests;
mod specialize;
mod speed;
#[cfg(test)]
mod speed_tests;
mod stack_fact;
mod stack_object;
mod stack_sweep;
#[cfg(test)]
mod station_tests;
#[cfg(test)]
mod subtype_grant_tests;
#[cfg(test)]
pub(crate) mod test_support;
mod trigger_capture_schema;
#[cfg(test)]
mod type_dependency_scale_tests;
mod value_choice;
mod value_effect;
mod zone_move_followups;
#[cfg(test)]
pub(crate) use counter_kind::*;
#[cfg(not(test))]
pub(crate) use counter_kind::{
    MINUS_ONE_MINUS_ONE_COUNTER, PLUS_ONE_PLUS_ONE_COUNTER, POISON_COUNTER, TIME_COUNTER,
};
#[doc(hidden)]
pub use source_counter::kind_id as counter_kind_id;
pub(crate) use source_counter::kind_id_from_runtime_tag as counter_kind_from_runtime_tag;
mod any_player_sacrifice_damage;
mod batch_optional_payments;
pub use batch_optional_payments::{BatchOptionalPaymentAnswer, BatchPaymentElection};
mod action_replacement;
mod blitz;
mod blitz_recipient;
#[cfg(test)]
mod blitz_tests;
mod cast_costs;
pub(crate) mod casting_mana;
pub(in crate::game) mod cipher;
#[cfg(test)]
mod combat3_rule_tests;
mod combat_player_rule;
mod controlled_combat_player_hits;
mod controlled_play;
mod converted_cast;
mod copy_entry;
mod copy_entry_changes;
mod copy_spell;
mod copy_spell_each;
mod copy_spell_object;
mod copy_spell_resolving;
#[cfg(test)]
mod corrupted_tests;
mod cost_activation;
mod cost_activation_filter;
mod cost_affinity;
mod cost_chosen_card_type;
mod cost_colored;
mod cost_increase;
mod cost_increase_targeting;
mod cost_party;
mod cost_power_up;
mod cost_query_regions;
mod cost_raid;
mod cost_recipient;
mod cost_spell_filter;
mod cost_stack_sources;
mod cost_tapped_target;
#[cfg(test)]
mod counter_duration_tests;
mod counter_unless_paid;
mod craft;
mod craft_activated;
mod crafted_attack_selection;
mod created_watchers;
mod damage;
mod damage_as_unblocked;
mod damage_death_replacement;
#[cfg(test)]
mod damage_death_rider_tests;
mod damage_history;
mod damage_interception_policy;
mod damage_life_gain;
mod damage_life_loss;
mod damage_order;
mod damage_outcome;
mod damage_prevention_prohibition;
mod damage_result_life_gain;
mod damage_result_tap;
mod damage_toxic;
#[cfg(test)]
mod damage_toxic_tests;
mod damage_triggers;
mod dash;
#[cfg(test)]
mod dash_tests;
mod day_night;
mod day_night_abilities;
#[cfg(test)]
mod day_night_tests;
#[cfg(test)]
mod deathtouch_foundation_tests;
#[cfg(test)]
mod deathtouch_tests;
mod delayed_destruction;
mod delayed_free_cast;
mod demonstrate_copy;
mod described_subjects;
mod designation_expiration;
mod destruction_count_damage;
mod destruction_protection;
mod destruction_replacement;
mod detain;
mod discard_replacement;
mod discard_to_battlefield;
mod disguise;
mod disturb;
mod draw;
mod draw_body_replacement;
mod draw_choose_cards_pay_life;
mod draw_ordinal;
mod draw_replacement_rules;
mod draw_return_choice;
mod draw_selection_replacement;
#[cfg(test)]
mod draw_then_put_on_library_tests;
mod draw_trigger_attached_controller;
mod dredge;
mod duration_occurrence;
mod each_player_discard_up_to_damage;
mod each_player_put_permanent;
mod effect_action;
mod effect_creation;
mod effect_power_toughness;
mod effective_ability_identity;
mod effective_mana;
#[cfg(test)]
mod embalm_tests;
mod emblem_watchers;
mod emerge;
mod enchanted_creature_return_hand;
mod enchanted_damage_trigger;
mod enlist_attack;
#[cfg(test)]
mod enlist_player_view_tests;
mod entry_characteristics;
mod entry_count;
mod entry_counters;
mod entry_exile;
mod entry_stored_integer;
mod entwine;
mod equipment_attachment;
mod equipment_mana;
mod error;
mod escalate;
mod escalate_recipient;
mod escape;
#[cfg(test)]
mod eternalize_tests;
mod evaluator;
mod event_body;
mod event_group_triggers;
mod event_members;
mod evoke;
#[cfg(test)]
mod evoke_tests;
mod evolve_act;
mod exert;
mod exert_attack;
mod exile_play_permission;
pub(crate) mod exile_record;
mod exile_return_transformed;
mod expansion_restriction;
mod exploit;
mod face_down_cast;
mod fight;
pub(crate) mod filtered_history;
mod finished_vote;
mod flash_cleanup;
#[cfg(test)]
mod flash_cleanup_tests;
mod flashback;
mod flip;
#[cfg(test)]
mod flying_only_block_tests;
mod forced_blocking;
mod forced_mana_transfer;
mod forced_sacrifice;
mod foretell;
mod fractional_resource_sequence;
mod freerunning;
mod fuse;
#[cfg(test)]
mod fuse_tests;
mod gift;
mod goad_requirement;
#[cfg(test)]
mod goaded_blocking_tests;
mod graveyard_cast_discard_recipient;
mod graveyard_discard;
mod graveyard_land_play;
#[cfg(test)]
mod graveyard_land_play_tests;
#[cfg(test)]
mod graveyard_land_play_wire_tests;
mod graveyard_power_cast;
mod graveyard_spell_permission;
mod graveyard_watchers;
#[cfg(test)]
mod guarded_emblem_tests;
mod hand_discard_filter;
#[cfg(test)]
mod hand_discard_filter_tests;
#[cfg(test)]
mod hand_discard_player_view_tests;
#[cfg(test)]
mod hand_mana_source_tests;
mod hand_reset;
mod hand_size;
mod held_as_cast;
mod hidden_agenda;
#[cfg(test)]
mod history_disclosure_tests;
mod impending;
mod imprint;
#[doc(hidden)]
pub mod in_flight;
mod in_flight_subject;
mod incubate;
mod intimidate;
mod jump_start;
mod keyword_action_blight;
mod keyword_offer;
mod kicked_entry;
mod kicker_components;
mod kicker_record;
mod kicker_variable;
mod kinship;
mod knowledge;
mod land_play_permission;
#[cfg(test)]
mod land_play_permission_tests;
mod land_play_triggers;
mod legend_rule;
#[cfg(test)]
mod legend_rule_tests;
#[cfg(test)]
mod leveler_tests;
mod library_inspection;
mod library_search;
mod library_search_act;
mod library_top_exile;
mod library_top_permission;
#[cfg(test)]
mod library_top_permission_tests;
mod library_top_reorder;
mod licid;
mod life_change_triggers;
mod life_gain_increase;
mod life_gain_prohibition;
#[cfg(test)]
mod life_gain_prohibition_tests;
mod life_replacement;
#[cfg(test)]
mod lifelink_tests;
mod lingering_static;
mod linked_exile;
mod linked_exile_mana;
mod linked_keyword_cast;
mod linked_target_exile;
mod look_permission;
mod loss;
mod loss_replacement;
#[cfg(test)]
mod loss_replacement_tests;
mod madness;
#[cfg(test)]
mod madness_foundation_tests;
mod madness_variable;
mod mana;
#[cfg(test)]
mod mana3_scale_tests;
mod mana_ability_activation;
mod mana_activation_triggers;
mod mana_colors_among;
mod mana_combination;
mod mana_damage;
mod mana_floating;
mod mana_next_untap;
mod mana_permission;
pub(crate) mod mana_spent;
mod mana_unit_restrictions;
mod manifest;
mod marked_land;
#[cfg(test)]
mod marked_land_tests;
mod mayhem;
#[cfg(test)]
mod megamorph_tests;
mod meld;
mod milled_card_selection;
mod mode_chooser;
mod modes_chosen;
mod object_change;
mod open_decision;
mod opponent_marks;
mod spent_mana_sources;
#[cfg(test)]
mod tizerus_charger_tests;
pub use open_decision::OpenDecision;
mod combat_cost_grant;
mod epic;
mod paradigm;
#[cfg(test)]
mod paradox_tests;
mod player_rule_effect;
mod prowl;
mod prowl_history;
#[cfg(test)]
mod recruit_tests;
mod top_exile_grant;
use meld::entry as meld_entry;
mod entering_match;
mod miracle;
#[cfg(test)]
mod miracle_tests;
mod modal_dfc_entry;
#[cfg(test)]
mod modal_repeat_tests;
mod mode;
mod mode_variables;
mod monarch;
#[cfg(test)]
mod monarch_tests;
mod monstrosity;
mod morph;
mod mulligan;
mod mulligan_choice;
mod multiplayer_group_history;
mod mutate;
#[cfg(test)]
mod node_activated_tests;
#[cfg(test)]
mod node_activation_observer_tests;
#[cfg(test)]
mod node_affinity_tests;
#[cfg(test)]
mod node_attachment_tests;
#[cfg(test)]
mod node_aven_courier_tests;
#[cfg(test)]
mod node_becomes_target_tests;
#[cfg(test)]
mod node_binding_tests;
#[cfg(test)]
mod node_cast_keyword_tests;
#[cfg(test)]
mod node_casting_tests;
#[cfg(test)]
mod node_component_tests;
#[cfg(test)]
mod node_counter_cost_tests;
#[cfg(test)]
mod node_discard_hand_tests;
#[cfg(test)]
mod node_enchant_tests;
#[cfg(test)]
mod node_energy_activation_tests;
#[cfg(test)]
mod node_energy_casting_tests;
#[cfg(test)]
mod node_fetch_search_tests;
#[cfg(test)]
mod node_flow_tests;
#[cfg(test)]
mod node_keyword_action_tests;
#[cfg(test)]
mod node_keyword_tests;
#[cfg(test)]
mod node_kicker_tests;
#[cfg(test)]
mod node_library_selection_tests;
#[cfg(test)]
mod node_mana_choice_tests;
#[cfg(test)]
mod node_mechanic_tests;
#[cfg(test)]
mod node_mechanic_trigger_tests;
#[cfg(test)]
mod node_operation_tests;
#[cfg(test)]
mod node_panorama_search_tests;
#[cfg(test)]
mod node_replacement_tests;
#[cfg(test)]
mod node_return_after_tests;
#[cfg(test)]
mod node_reveal_regression_tests;
#[cfg(test)]
mod node_rule_tests;
#[cfg(test)]
mod node_scavenge_tests;
#[cfg(test)]
mod node_scoped_tests;
#[cfg(test)]
mod node_search_quality_tests;
#[cfg(test)]
mod node_search_tests;
#[cfg(test)]
mod node_search_then_choice_tests;
#[cfg(test)]
mod node_sequence_tests;
#[cfg(test)]
mod node_single_library_tests;
#[cfg(test)]
mod node_spell_admission_tests;
#[cfg(test)]
mod node_spell_continuous_tests;
#[cfg(test)]
mod node_spell_group_tests;
#[cfg(test)]
mod node_spell_history_tests;
#[cfg(test)]
mod node_spell_mode_tests;
#[cfg(test)]
mod node_spell_sequence_tests;
#[cfg(test)]
mod node_spell_set_tests;
#[cfg(test)]
mod node_spell_target_tests;
#[cfg(test)]
mod node_spell_text_tests;
#[cfg(test)]
mod node_splice_tests;
#[cfg(test)]
mod node_static_tests;
#[cfg(test)]
mod node_triggered_tests;
#[cfg(test)]
mod node_ward_discard_tests;
mod object_choice;
mod object_owner;
mod object_provenance;
mod offered_cost;
mod offspring;
#[cfg(test)]
mod offspring_tests;
mod opening_battlefield;
#[cfg(test)]
mod opening_battlefield_tests;
mod opening_hands;
mod opening_start;
mod opponent_target_groups;
mod optional_attachment;
mod optional_destruction;
mod optional_resolution;
mod ordered_zone_move;
mod ordered_zones;
mod outside_game_choice;
mod outside_game_entry;
mod outside_game_replacement;
mod overload;
mod owner_bound_evasion;
mod paid_flash;
mod payment;
mod ring;
#[cfg(test)]
mod static_guard_scaling_tests;
#[cfg(test)]
mod target_relation_scale_tests;
pub use payment::{AssistContribution, AssistManaStage, AssistManaWindows, AssistProgress};
mod payment_choice;
#[path = "payment_each_player_damage.rs"]
mod payment_each_player_damage;
mod payment_floating;
mod payment_preview;
mod payment_stage;
mod program_source_parameter;
mod projection_history;
mod suspect;
mod token_damage_target;
mod token_damage_trigger;
pub use projection_history::{VisibleHistoryFact, VisibleHistoryObject};
mod turn_history;
#[doc(hidden)]
pub use payment_stage::PaymentPart;
mod happenings;
mod keyword_cost;
mod loyalty_activation;
mod object_act_triggers;
mod payment_memo;
mod payment_rank;
mod payment_requirement;
mod payment_resolution;
mod payment_search;
mod permanent_entry_effects;
mod permanent_entry_programs;
mod permanent_resolution;
mod permanent_tap_triggers;
#[cfg(test)]
mod permission_entry_tests;
pub(crate) mod phasing;
mod phasing_keyword;
mod phasing_prohibition;
mod phasing_triggers;
mod phyrexian_payment;
#[path = "phyrexian_spell_payment.rs"]
mod phyrexian_spell_payment;
mod planeswalker_loyalty;
mod play_gate;
mod play_grant;
mod play_grant_cost;
mod play_grant_use;
mod play_permission;
mod play_rider;
mod player_action_triggers;
mod player_choice;
mod player_control;
mod player_counter_cost;
mod player_counter_payment;
#[cfg(test)]
mod player_hexproof_tests;
mod player_view;
mod player_view_called_coin_receipt;
mod player_view_history_session;
pub(crate) mod recipient_zone_card;
#[cfg(test)]
mod trigger_color_words_tests;
pub(crate) mod trigger_once_each_turn;
pub use player_view_called_coin_receipt::{AdmittedCalledCoinReceipt, CalledCoinReceipt};
mod player_view_library_mill_receipt;
mod player_view_milled_selection_receipt;
mod player_view_object_coin_receipt;
pub use player_view_history_session::{
    AdmittedPlayerViewHistory, MAX_PLAYER_VIEW_HISTORY_BATCHES, PlayerViewHistoryBatch,
    PlayerViewHistoryBoundary, PlayerViewHistoryError, PlayerViewHistoryEvidence,
    PlayerViewHistorySession, PlayerViewHistorySummary, PreparedPlayerViewHistory,
};
pub use player_view_library_mill_receipt::{AdmittedLibraryMillReceipt, LibraryMillReceipt};
pub use player_view_milled_selection_receipt::{
    AdmittedMilledSelectionReceipt, MilledSelectionReceipt,
};
pub use player_view_object_coin_receipt::{
    AdmittedObjectCoinReceipt, ObjectCoinReceipt, ObjectCoinReceiptRow,
};
mod editor;
mod player_view_render;
mod plot;
mod plot_library;
#[cfg(test)]
mod plot_tests;
mod pool_mechanics;
mod prepared;
mod prevention;
mod prevention_infect;
#[cfg(feature = "performance-harness")]
pub(crate) mod profiling;
mod program_action;
mod prohibition;
mod projection;
mod protection;
#[cfg(test)]
mod prototype_tests;
mod puzzle;
pub use editor::{
    EditorActionStatus, EditorAttachment, EditorAttachmentTarget, EditorPaidMana,
    EditorRecordedAction, EditorSetupStart, EditorSideboardCard, EditorSpell, EditorSpellChoices,
    EditorSpellDiscovery, EditorSpellDivision, EditorSpellModes, EditorSpellUnavailable,
    EditorStackTargetGroup, EditorStackTargetOptions, EditorTargetReplacement, EditorTurnBoundary,
    EditorTurnHistory, EditorZone, PositionAction, PositionDraft, PositionEdit, PositionEditError,
    PositionSetup,
};
mod captured_damage_recipient_target;
mod query;
mod query_environment;
mod query_historic_target;
mod query_mana_value;
use query_mana_value::meld_value as query_meld_mana_value;
#[cfg(test)]
pub(crate) use query_meld_mana_value::assert_combined_value;
mod devour_count;
pub(crate) mod entry_counter_choice;
mod planar_deck;
mod planar_die;
mod query_spell_program;
mod query_target_bounds;
mod query_target_offers;
mod query_target_relations;
mod query_transmute;
mod radiation;
#[cfg(test)]
mod raid_tests;
mod random_discard;
mod random_hand;
mod random_outcome;
mod random_targets;
mod rebound;
#[cfg(test)]
mod rebound_tests;
mod recipient_checkpoint;
mod recipient_committed_replay;
mod recipient_disclosure;
mod recipient_history_source;
mod reconfigure;
mod retrace;
mod riot;
pub(crate) mod tribute;
mod unleash;
pub use recipient_history_source::{HistorySourceError, RecipientHistoryBindings};
mod recipient_history_capture;
mod recipient_history_publisher;
pub use recipient_history_publisher::RecipientHistoryPublisher;
mod recipient_history_rebind;
pub use recipient_history_rebind::{RecipientHistoryRebind, RecipientHistoryRebindRecord};
mod attraction;
mod celebration;
pub(crate) mod infusion;
mod recipient_hand;
mod recipient_knowledge_export;
mod recipient_knowledge_publisher;
mod recipient_knowledge_stream;
mod recipient_library;
mod recipient_shuffle;
mod recopy;
mod reflexive_creation;
mod regeneration;
mod regeneration_prohibition;
mod regeneration_reflexive;
#[cfg(test)]
mod renown_tests;
mod replicate_grant;
mod resolution_ante_payment;
mod resolution_card_payment;
mod resolution_discard;
mod resolution_dispatch;
mod resolution_each_player_ante;
mod resolution_evaluation;
mod revolt;
mod rules_history_source_event;
mod spectacle;
mod spell_casting_prohibition;
mod spell_change;
mod spell_exit;
mod spell_prohibition;
mod splice;
mod split_cast;
mod spree;
mod spree_offer;
mod standing_bound;
mod standing_spells;
mod starting_player;
#[cfg(test)]
mod target_sacrifice_tests;
mod targeting_history;
#[cfg(test)]
mod targeting_history_tests;
mod ward_triggers;
pub(crate) use resolution_evaluation::{
    verify_invocations as verify_resolution_invocations,
    verify_invocations_from as verify_resolution_invocations_from,
};
mod amass;
mod attachment_information;
mod aura_return_attached;
mod chosen_life_payment;
mod replicate;
mod resolution_number;
mod resolution_number_player;
mod resolution_object_choice;
mod resolution_object_payment;
mod resolution_object_set_choice;
mod resolution_opponent_control;
mod resolution_payment_stage;
mod resolution_permanent_selection;
mod resolution_reflexive_payment;
mod resolution_resource_payment;
mod resolution_sacrifice;
mod resolution_sacrifice_attached;
mod resolution_sacrifice_prefix;
mod resolution_staged_spell;
mod resolve;
#[cfg(test)]
mod resolve_empty_spell_tests;
mod resolve_targets;
mod resolves_instead;
mod return_target_and_auras;
mod sacrifice;
mod saddle;
pub(crate) mod saga;
#[cfg(test)]
mod scenario_faults2_tests;
mod schedule;
mod semantic_setup;
mod setup;
mod variant_deck;
pub use setup::HandSizeSetup;
mod granted_grantor;
mod token_attachment_counters;
pub use puzzle::{PuzzleCard, PuzzleSetup, PuzzleSetupError};
mod compleated;
mod gained_suspend;
mod haunt;
mod library_reorder;
mod living_weapon;
mod scenario;
#[cfg(test)]
mod shadow_tests;
mod shuffle;
mod skip_replacement;
mod sole_question;
mod soulbond;
pub(crate) mod source_counter;
mod source_counter_condition;
mod state_based;
mod state_based_choice;
mod state_based_death_choice;
mod state_based_protection;
mod static_ability_sources;
pub(crate) mod static_predicate;
mod stored_integer;
mod storied;
#[cfg(test)]
mod storied_player_view_tests;
mod storm;
mod subgame_return;
mod subgame_start;
mod sunburst;
mod supertype_landwalk;
mod surge;
#[cfg(test)]
mod survival_tests;
mod suspend;
pub(crate) mod suspend_control;
mod tap_state_choice;
mod target_chooser;
mod target_hand_search;
mod target_player_mana;
mod target_reassignment;
mod target_selection;
mod targeting_restriction;
#[cfg(test)]
mod tests;
mod text_word_choice;
mod text_words;
mod token_copy_exceptions;
use meld::token_attacking;
mod token_blocking;
mod token_creation;
mod token_creation_attachment;
mod token_creation_reflexive;
#[cfg(test)]
mod token_loyalty_tests;
#[cfg(test)]
mod granted_spell_switch_tests;
mod token_role;
mod transaction_query;
mod transform;
mod transform_guard;
mod trigger_condition;
mod trigger_controller_binding;
mod trigger_damage;
mod trigger_effect;
mod trigger_event_values;
mod trigger_life;
mod trigger_order;
mod trigger_parameter_role;
mod trigger_placement;
mod trigger_reference;
mod trigger_rule;
mod trigger_tapped;
mod triggers;
mod turn;
mod turn_cleanup;
mod turn_end;
mod turn_face_down;
mod turn_optional_untap;
mod turn_preparation;
mod turn_queries;
mod turn_query_attack_history;
mod turn_window;
mod types;
mod uncast_entry;
mod unspent_mana;
#[cfg(test)]
mod upkeep_transform_tests;
pub use scenario::*;
#[cfg(test)]
mod printed_exact_mana_value_x_tests;
mod umbra_armor;
#[cfg(test)]
mod umbra_armor_tests;
#[cfg(test)]
mod umbra_armor_wire_tests;
mod unblockable;
mod untap_step_restriction;
mod variable;
#[cfg(test)]
mod variable_flagbearer_price_tests;
#[cfg(test)]
use dungeon::venture_proofs as venture_tests;
mod viewer;
mod visible_mana_requirement;
mod void_history;
pub(in crate::game) mod warp;
mod warp_exile;
#[cfg(test)]
mod warp_tests;
mod web_slinging;
#[cfg(test)]
mod wither_tests;
mod world_rule;
mod zone_move;
mod zone_trigger_subject;

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

mod search_group;
mod search_history;
#[cfg(feature = "search-journal-experiment")]
mod search_journal_experiment;
#[cfg(feature = "search-journal-experiment")]
pub use search_journal_experiment::{ExperimentalEdge, ExperimentalRewind};

use vizier_content_magic::RulesTextCache;
use vizier_core::{ActorId, ClientCommandId, MatchId, ObjectId, PlayerId, ValidateDomain};

use crate::CardPack;
use crate::state::{
    CardSubstrate, CharacteristicRules, CommittedBatch, ComponentArrangement, ComponentOrigin,
    ComponentOwner, MagicState, ObjectReference,
};

pub use activation::mana_ability_needs_activation;
pub use adventure_inventory::{
    AdventureCardOrigin, AdventureInventory, AdventureInventoryError, AdventureTerminalInventory,
};
pub use adventure_ownership::{
    AdventureCardOwnership, AdventureOwnership, AdventureTerminalOwnership,
};
pub(crate) use analysis::visit_material_board;
pub use analysis::*;
pub use analysis_observation::*;
pub use decision_enumeration::{
    BoundedDecisionChoices, DecisionEnumerationError, MAX_ENUMERATED_DECISION_CHOICES,
    MAX_ENUMERATED_DECISION_VARIABLES,
};
pub use decision_modes::MAX_ENUMERATED_DECISION_MODES;
pub use decision_objects::{MAX_ENUMERATED_OBJECT_CANDIDATES, MAX_ENUMERATED_OBJECT_POSITIONS};
pub use decision_targets::{
    MAX_ENUMERATED_TARGET_CANDIDATES, MAX_ENUMERATED_TARGET_GROUPS,
    MAX_ENUMERATED_TARGET_POSITIONS, VisibleTargetSelection,
};
pub use error::{CommandRejection, EngineFault, EngineRestoreError, ReplayError, SetupError};
pub use evaluator::{EvaluationError, RegionObjectKnowledge};
pub use mana_damage::{BoundaryDamageProgress, BoundaryDamageResume, BoundaryDamageSelection};
pub use mana_floating::VisibleFloatingManaOffer;
pub use payment_choice::{
    FloatingManaAssignment, ManaPaymentChoice, PaymentOfferError, PaymentSelection,
    PaymentTriggeredMana,
};
pub use player_view::{
    PlayerView, PlayerViewDecisionScope, PlayerViewError, PlayerViewFence, VisibleAbilityText,
    VisibleKeywordText, VisibleTextRecipe,
};
pub use recipient_checkpoint::{RecipientCheckpoint, RecipientCheckpointError};
pub use recipient_hand::{ObservedHandMove, RecipientHandError};
pub use recipient_knowledge_publisher::{KnowledgeSourceError, RecipientKnowledgePublisher};
pub use recipient_knowledge_stream::RecipientStreamError;
pub use recipient_library::{
    ObservedLibraryMove, ObservedLibraryMoves, ObservedLibraryReorder, ObservedLibraryReveal,
    RecipientLibraryError,
};
pub use recipient_shuffle::{ObservedLibraryShuffle, RecipientShuffleError};
pub use types::*;
pub use viewer::{ProjectionPurpose, ViewerProjection};

pub(crate) const MAXIMUM_LIVE_ARENA_ENTRIES: usize = 1_000_000;
#[doc(hidden)]
pub const DEFAULT_WORK_BUDGET: u32 = 32;

/// Runtime execution profile. Production and Checked retain rollback and
/// canonical hashes; Checked also rescans the full state after each atomic
/// transaction. Search executes the same rules on a disposable engine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExecutionMode {
    Production,
    Checked,
    /// Production semantics for an independently owned search engine: no
    /// canonical commit or event-chain hashes, full-state in-flight fence
    /// hashes, or rollback inverses. Suspended actions still have resume hashes.
    /// The owner must discard the engine after failure and manage replay retention.
    Search,
}

pub struct MagicEngine {
    pub(crate) pack: CardPack,
    /// Shared by every fork: derived from the pack once.
    pub(crate) characteristic_rules: Arc<CharacteristicRules>,
    /// The state the match started from, shared by every fork: a search
    /// forks the engine at every node and never reads it there. Behind a
    /// lock so the engine stays `Send`, since a state's indexes are cells.
    pub(crate) initial_state: Arc<Mutex<MagicState>>,
    /// A compact checkpoint may replay only the batches since this snapshot.
    /// Absent for an ordinary match, whose replay starts at `initial_state`.
    pub(crate) journal_base_state: Option<Arc<Mutex<MagicState>>>,
    pub(crate) state: MagicState,
    pub(crate) idempotency: BTreeMap<(ActorId, ClientCommandId), StoredOutcome>,
    pub(crate) batches: Vec<CommittedBatch>,
    /// Derived from the last accepted boundary; absent from checkpoints.
    committed_hash: Option<committed_hash::CommittedStateHash>,
    /// Projection metadata survives search's deliberate journal truncation.
    pub(crate) had_committed_batch: bool,
    pub(crate) last_priority_grant_cause: PriorityGrantCause,
    pub(crate) in_flight: Option<in_flight::InFlightAction>,
    pub(crate) boundary_work: Option<Box<BoundaryWork>>,
    pub(crate) work_budget: u32,
    pub(crate) execution_mode: ExecutionMode,
    pub(crate) rules_text_cache: Arc<Mutex<RulesTextCache>>,
    /// Mana a search has shown a player can produce without bound: an
    /// assumption of the search, never part of the state, read wherever a
    /// payment asks what the player can pay.
    pub(crate) assumed_unbounded_mana: BTreeMap<PlayerId, ManaLoopAssumption>,
    /// Where the resolution of a rebuilt view waits. It is present only while
    /// the rebuild restores that pause.
    pub(in crate::game) resolution_progress: Option<Box<resolution_evaluation::ResolutionRecord>>,
    /// Private cost-query inputs, excluded from authoritative records and the
    /// complete-state search constructor. Ordinary engines keep this absent.
    pub(in crate::game) cost_query_regions: Option<Arc<cost_query_regions::CostQueryRegions>>,
    /// The count rules that a player put first, while the instruction that
    /// asked commits (rule 616.1). Empty between commands.
    pub(in crate::game) count_order: Vec<ObjectId>,
}

impl Clone for MagicEngine {
    fn clone(&self) -> Self {
        if self.journal_base_state.is_none()
            && self.idempotency.is_empty()
            && self.batches.is_empty()
            && self.committed_hash.is_none()
            && self.in_flight.is_none()
            && self.boundary_work.is_none()
            && self.assumed_unbounded_mana.is_empty()
            && self.resolution_progress.is_none()
            && self.cost_query_regions.is_none()
            && self.count_order.is_empty()
        {
            Self {
                pack: self.pack.clone(),
                characteristic_rules: Arc::clone(&self.characteristic_rules),
                initial_state: Arc::clone(&self.initial_state),
                journal_base_state: None,
                state: self.state.clone(),
                idempotency: BTreeMap::new(),
                batches: Vec::new(),
                committed_hash: None,
                had_committed_batch: self.had_committed_batch,
                last_priority_grant_cause: self.last_priority_grant_cause,
                in_flight: None,
                boundary_work: None,
                work_budget: self.work_budget,
                execution_mode: self.execution_mode,
                rules_text_cache: Arc::clone(&self.rules_text_cache),
                assumed_unbounded_mana: BTreeMap::new(),
                resolution_progress: None,
                cost_query_regions: None,
                count_order: Vec::new(),
            }
        } else {
            self.clone_with_cold_fields()
        }
    }
}

impl MagicEngine {
    #[cold]
    #[inline(never)]
    fn clone_with_cold_fields(&self) -> Self {
        Self {
            pack: self.pack.clone(),
            characteristic_rules: Arc::clone(&self.characteristic_rules),
            initial_state: Arc::clone(&self.initial_state),
            journal_base_state: self.journal_base_state.clone(),
            state: self.state.clone(),
            idempotency: self.idempotency.clone(),
            batches: self.batches.clone(),
            committed_hash: self.committed_hash.clone(),
            had_committed_batch: self.had_committed_batch,
            last_priority_grant_cause: self.last_priority_grant_cause,
            in_flight: self.in_flight.clone(),
            boundary_work: self.boundary_work.clone(),
            work_budget: self.work_budget,
            execution_mode: self.execution_mode,
            rules_text_cache: Arc::clone(&self.rules_text_cache),
            assumed_unbounded_mana: self.assumed_unbounded_mana.clone(),
            resolution_progress: self.resolution_progress.clone(),
            cost_query_regions: self.cost_query_regions.clone(),
            count_order: self.count_order.clone(),
        }
    }
}

/// What a search assumed after finding a mana loop: the kinds the loop
/// makes, and the loop's own announcements, each an object's identity with
/// an ability ordinal (a mana ability marked in the ordinal's high bit),
/// which the assumption stands in for.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ManaLoopAssumption {
    pub(crate) kinds: mana::ManaKindSet,
    pub(crate) loop_steps: Vec<(u64, u32)>,
}

/// The state every fork of an engine shares as the one it started from.
pub(crate) fn share_state(state: MagicState) -> Arc<Mutex<MagicState>> {
    Arc::new(Mutex::new(state))
}

impl MagicEngine {
    /// The state the match started from.
    pub(crate) fn initial_state(&self) -> std::sync::MutexGuard<'_, MagicState> {
        self.initial_state.lock().expect("initial state")
    }

    /// What `player` may take as given when paying: every kind when the
    /// player's state says so, and the kinds a search has assumed.
    pub(crate) fn unlimited_mana_for(&self, player: PlayerId) -> mana::UnlimitedMana {
        mana::UnlimitedMana {
            every_kind: self
                .player(player)
                .is_some_and(|state| state.unlimited_mana),
            kinds: self
                .assumed_unbounded_mana
                .get(&player)
                .map(|assumption| assumption.kinds)
                .unwrap_or_default(),
        }
    }

    #[must_use]
    pub const fn match_id(&self) -> MatchId {
        self.state.header.match_id
    }

    /// Returns the immutable pre-shuffle deck slot behind a physical card.
    /// Presentation hosts use this opaque bridge; rules never consume it.
    #[doc(hidden)]
    #[must_use]
    pub fn deck_presentation_origin(&self, object: ObjectId) -> Option<(PlayerId, u32)> {
        let card = self
            .state
            .objects()
            .get(object)?
            .representation
            .card_like()?;
        let component = match &card.substrate {
            CardSubstrate::Components {
                components,
                arrangement,
                ..
            } => match arrangement {
                ComponentArrangement::Single { component }
                | ComponentArrangement::Merged { top: component } => *component,
                ComponentArrangement::Melded { .. } | ComponentArrangement::Mutated { .. } => {
                    *components.first()?
                }
            },
            CardSubstrate::Token { .. }
            | CardSubstrate::Virtual { .. }
            | CardSubstrate::Opaque { .. } => return None,
        };
        // Ante transfers current ownership; artwork remains attached to the
        // original physical copy and its immutable pre-shuffle slot.
        let initial = self.initial_state();
        let component = initial.components.get(component)?;
        let ComponentOwner::Player(player) = component.owner else {
            return None;
        };
        let ComponentOrigin::Deck { slot, .. } = component.origin else {
            return None;
        };
        Some((player, slot))
    }

    /// Returns the setup slot of a temporary scenario card for presentation.
    #[doc(hidden)]
    #[must_use]
    pub fn scenario_presentation_origin(&self, object: ObjectId) -> Option<u32> {
        let card = self
            .state
            .objects()
            .get(object)?
            .representation
            .card_like()?;
        let component = match &card.substrate {
            CardSubstrate::Components {
                arrangement: ComponentArrangement::Single { component },
                ..
            } => *component,
            _ => return None,
        };
        let initial = self.initial_state();
        let component = initial.components.get(component)?;
        let ComponentOrigin::Scenario { slot } = component.origin else {
            return None;
        };
        Some(slot)
    }

    #[cfg(feature = "performance-harness")]
    #[doc(hidden)]
    #[must_use]
    pub fn profiling_auto_pay_plan(
        &self,
        player: PlayerId,
        subject: vizier_core::ObjectId,
        requirements: &[crate::state::ManaRequirement],
        protected_sources: &[vizier_core::ObjectId],
    ) -> Option<Vec<ManaAbilityActivation>> {
        self.profiling_auto_pay_plan_with_selected(
            player,
            subject,
            requirements,
            &[],
            protected_sources,
        )
    }

    #[cfg(feature = "performance-harness")]
    #[doc(hidden)]
    #[must_use]
    pub fn profiling_auto_pay_plan_with_selected(
        &self,
        player: PlayerId,
        subject: vizier_core::ObjectId,
        requirements: &[crate::state::ManaRequirement],
        selected: &[ManaAbilityActivation],
        protected_sources: &[vizier_core::ObjectId],
    ) -> Option<Vec<ManaAbilityActivation>> {
        self.auto_pay_plan_for_subject_with_payment_selected_and_protected(
            player,
            in_flight::InFlightSubject::Cast(subject),
            requirements,
            selected,
            &[],
            protected_sources,
        )
    }

    #[cfg(feature = "performance-harness")]
    #[doc(hidden)]
    #[must_use]
    pub fn profiling_exhaustive_auto_pay_plan(
        &self,
        player: PlayerId,
        object: vizier_core::ObjectId,
        requirements: &[crate::state::ManaRequirement],
        protected_sources: &[vizier_core::ObjectId],
    ) -> Option<Vec<ManaAbilityActivation>> {
        self.profiling_exhaustive_auto_pay_plan_with_selected(
            player,
            object,
            requirements,
            &[],
            protected_sources,
        )
    }

    #[cfg(feature = "performance-harness")]
    #[doc(hidden)]
    #[must_use]
    pub fn profiling_exhaustive_auto_pay_plan_with_selected(
        &self,
        player: PlayerId,
        object: vizier_core::ObjectId,
        requirements: &[crate::state::ManaRequirement],
        selected: &[ManaAbilityActivation],
        protected_sources: &[vizier_core::ObjectId],
    ) -> Option<Vec<ManaAbilityActivation>> {
        let subject = in_flight::InFlightSubject::Cast(object);
        let base_pool =
            self.mana_after_payment_activations_for_subject(player, subject, selected, &[])?;
        let available = self
            .available_mana_abilities_for_subject(player, subject)
            .into_iter()
            .filter(|activation| {
                !selected
                    .iter()
                    .any(|selected| selected.source == activation.source)
                    && self.mana_source_compatible_with_additional_cost(*activation)
            })
            .collect::<Vec<_>>();
        let spend_kind = self.mana_spend_kind_for_subject(subject);
        self.player(player)?;
        let unlimited_mana = self.unlimited_mana_for(player);
        let permissions = self.mana_spend_permissions_for_subject(player, subject);
        let activation_permissions = self.mana_spend_permissions(player);
        let static_cost_sources = self.static_cost_source_candidates();
        payment_search::find_plan_exhaustive(&payment_search::PlanRequest {
            ranks: &payment_rank::SourceRanks::new(player, protected_sources),
            engine: self,
            player,
            subject,
            available: &available,
            requirements,
            spend_kind,
            unlimited_mana,
            permissions: &permissions,
            activation_permissions: &activation_permissions,
            selected,
            base_pool: &base_pool,
            static_cost_sources: &static_cost_sources,
            required_taps: &[],
        })
    }

    #[must_use]
    pub const fn card_pack(&self) -> &CardPack {
        &self.pack
    }

    #[doc(hidden)]
    pub fn set_execution_mode(&mut self, mode: ExecutionMode) {
        if self.execution_mode == ExecutionMode::Search
            && mode != ExecutionMode::Search
            && let Some(in_flight) = &mut self.in_flight
        {
            in_flight.materialize_deferred_hashes(&self.state);
        }
        self.execution_mode = mode;
    }

    #[must_use]
    pub fn pending_command_id(&self) -> Option<ClientCommandId> {
        self.in_flight
            .as_ref()
            .map(|value| value.meta.command_id)
            .or_else(|| {
                self.boundary_work
                    .as_ref()
                    .map(|value| value.meta.command_id)
            })
    }

    #[doc(hidden)]
    #[must_use]
    pub fn pending_target_decision(&self) -> Option<PendingTargetDecision> {
        let in_flight = self.in_flight.as_ref()?;
        let groups = match &in_flight.stage {
            in_flight::InFlightStage::Targets { groups, .. } => groups.clone(),
            in_flight::InFlightStage::PlayerChoice { candidates, .. } => {
                vec![{
                    let mut group = player_choice::pending_group(candidates);
                    if matches!(
                        &in_flight.stage,
                        in_flight::InFlightStage::PlayerChoice {
                            purpose: in_flight::PlayerChoicePurpose::Gift(_),
                            ..
                        }
                    ) {
                        group.minimum = 0;
                    }
                    group
                }]
            }
            _ => return None,
        };
        Some(PendingTargetDecision {
            id: in_flight.decision,
            player: in_flight.decision_player,
            authority: self.decision_authority(in_flight.decision_player)?,
            // A boundary-owned choice has no stack subject. It names the
            // Siege that needs a protector (rule 704.5x).
            spell: match in_flight.subject.object_opt() {
                Some(object) => object,
                None => battle::protector_choice(&self.state, self.rules_query())?.battle,
            },
            expected_revision: in_flight.decision_revision,
            groups,
        })
    }

    #[doc(hidden)]
    #[must_use]
    pub fn pending_object_choice_decision(&self) -> Option<PendingObjectChoiceDecision> {
        let in_flight = self.in_flight.as_ref()?;
        let in_flight::InFlightStage::ObjectChoice { candidates, .. } = &in_flight.stage else {
            return None;
        };
        Some(PendingObjectChoiceDecision {
            id: in_flight.decision,
            player: in_flight.decision_player,
            authority: self.decision_authority(in_flight.decision_player)?,
            // A boundary-owned state-based choice has no stack subject. Rule
            // 704.5j anchors its decision on a permanent of the group instead.
            source: match in_flight.subject {
                in_flight::InFlightSubject::TurnBoundary => legend_rule::pending_anchor(self)?,
                in_flight::InFlightSubject::SpecialAction(effect) => {
                    random_block_assignment::pending_source(self, effect)?
                }
                subject => subject.object_opt()?,
            },
            expected_revision: in_flight.decision_revision,
            candidates: candidates.clone(),
        })
    }

    /// Returns an object-backed resolution payment through the ordinary
    /// payment-facing adapter boundary.
    #[doc(hidden)]
    #[must_use]
    pub fn pending_resolution_payment_decision(&self) -> Option<PendingObjectChoiceDecision> {
        let decision = self.pending_object_choice_decision()?;
        super::game::resolution_resource_payment::current_candidates(self, decision.source)?;
        Some(decision)
    }

    #[doc(hidden)]
    #[must_use]
    pub fn pending_replacement_decision(&self) -> Option<PendingReplacementDecision> {
        let in_flight = self.in_flight.as_ref()?;
        let in_flight::InFlightStage::ReplacementChoice { options, .. } = &in_flight.stage else {
            return None;
        };
        Some(PendingReplacementDecision {
            id: in_flight.decision,
            player: in_flight.decision_player,
            authority: self.decision_authority(in_flight.decision_player)?,
            expected_revision: in_flight.decision_revision,
            options: options.clone(),
        })
    }

    #[doc(hidden)]
    #[must_use]
    pub fn pending_object_group_decision(&self) -> Option<PendingObjectGroupDecision> {
        let in_flight = self.in_flight.as_ref()?;
        let in_flight::InFlightStage::ObjectGroupChoice {
            source,
            kind,
            minimum,
            maximum,
            ordered,
            candidates,
        } = &in_flight.stage
        else {
            return None;
        };
        Some(PendingObjectGroupDecision {
            id: in_flight.decision,
            player: in_flight.decision_player,
            authority: self.decision_authority(in_flight.decision_player)?,
            source: *source,
            expected_revision: in_flight.decision_revision,
            kind: *kind,
            minimum: *minimum,
            maximum: *maximum,
            ordered: *ordered,
            candidates: candidates.clone(),
        })
    }

    #[doc(hidden)]
    #[must_use]
    pub fn pending_proliferate_decision(&self) -> Option<PendingProliferateDecision> {
        let in_flight = self.in_flight.as_ref()?;
        let in_flight::InFlightStage::ProliferateChoice { objects, players } = &in_flight.stage
        else {
            return None;
        };
        Some(PendingProliferateDecision {
            id: in_flight.decision,
            player: in_flight.decision_player,
            authority: self.decision_authority(in_flight.decision_player)?,
            expected_revision: in_flight.decision_revision,
            candidates: objects.clone(),
            players: players.clone(),
        })
    }

    #[doc(hidden)]
    #[must_use]
    pub fn pending_discard_placement_decision(&self) -> Option<PendingDiscardPlacementDecision> {
        let in_flight = self.in_flight.as_ref()?;
        let in_flight::InFlightStage::DiscardPlacementChoice { source, cards } = &in_flight.stage
        else {
            return None;
        };
        Some(PendingDiscardPlacementDecision {
            id: in_flight.decision,
            player: in_flight.decision_player,
            authority: self.decision_authority(in_flight.decision_player)?,
            source: *source,
            expected_revision: in_flight.decision_revision,
            cards: cards.clone(),
        })
    }

    #[doc(hidden)]
    #[must_use]
    pub fn serialization_record(&self) -> MagicEngineRecord {
        let base = self
            .journal_base_state
            .as_ref()
            .map(|base| base.lock().expect("journal base state").clone());
        self.serialization_record_with(base, &self.batches)
    }

    /// A resumable trusted record with only the journal tail needed by an
    /// open command. The original match state and deduplication remain intact.
    ///
    /// # Errors
    /// Rejects a journal that cannot replay to the retained tail's baseline.
    #[doc(hidden)]
    pub fn compacted_serialization_record(&self) -> Result<MagicEngineRecord, ReplayError> {
        let command = self
            .in_flight
            .as_ref()
            .map(|cursor| cursor.meta.command_id)
            .or_else(|| self.boundary_work.as_ref().map(|work| work.meta.command_id));
        let mut keep_from = self.batches.len();
        if let Some(command) = command {
            while keep_from > 0 && self.batches[keep_from - 1].command == command {
                keep_from -= 1;
            }
        }
        let base = if keep_from == self.batches.len() {
            self.state.clone()
        } else {
            let previous = self
                .journal_base_state
                .as_ref()
                .unwrap_or(&self.initial_state);
            Self::production_replay(
                previous.lock().expect("journal base state").clone(),
                &self.batches[..keep_from],
            )?
        };
        Ok(self.serialization_record_with(Some(base), &self.batches[keep_from..]))
    }

    fn serialization_record_with(
        &self,
        journal_base_state: Option<MagicState>,
        retained_batches: &[CommittedBatch],
    ) -> MagicEngineRecord {
        assert!(
            !cost_query_regions::contains_opaque(&self.state),
            "ephemeral opaque cost objects cannot be serialized"
        );
        // Exhaustive on purpose: new state requires a checkpoint decision.
        let Self {
            initial_state,
            journal_base_state: _,
            state,
            idempotency,
            batches: _,
            committed_hash: _,
            had_committed_batch,
            last_priority_grant_cause,
            in_flight,
            boundary_work,
            work_budget,
            // Supplied/rebuilt at restore; execution mode is host policy.
            pack: _,
            characteristic_rules: _,
            execution_mode: _,
            rules_text_cache: _,
            assumed_unbounded_mana: _,
            cost_query_regions: _,
            resolution_progress: _,
            count_order: _,
        } = self;
        MagicEngineRecord {
            initial_state: initial_state.lock().expect("initial state").clone(),
            journal_base_state,
            state: state.clone(),
            idempotency: idempotency.clone(),
            batches: retained_batches.to_vec(),
            had_committed_batch: *had_committed_batch,
            last_priority_grant_cause: *last_priority_grant_cause,
            in_flight: in_flight.clone(),
            boundary_work: boundary_work.as_deref().cloned(),
            work_budget: *work_budget,
        }
    }

    /// Restores a record produced by a trusted serialization adapter.
    ///
    /// # Errors
    ///
    /// Returns a stable code when domain or suspended-command invariants fail.
    #[doc(hidden)]
    pub fn from_serialization_record(
        pack: CardPack,
        value: MagicEngineRecord,
    ) -> Result<Self, EngineRestoreError> {
        if cost_query_regions::contains_opaque(&value.state)
            || cost_query_regions::contains_opaque(&value.initial_state)
            || value
                .journal_base_state
                .as_ref()
                .is_some_and(cost_query_regions::contains_opaque)
        {
            return Err(EngineRestoreError::InvalidDomain(
                crate::state::StateValidationError::InvalidObjectShape,
            ));
        }
        value
            .initial_state
            .validate()
            .map_err(EngineRestoreError::InvalidInitialDomain)?;
        value
            .state
            .validate()
            .map_err(EngineRestoreError::InvalidDomain)?;
        if let Some(base) = &value.journal_base_state {
            base.validate()
                .map_err(EngineRestoreError::InvalidJournalBaseDomain)?;
        }
        let replay_base = value
            .journal_base_state
            .as_ref()
            .unwrap_or(&value.initial_state);
        if value.initial_state.header != value.state.header
            || replay_base.header != value.state.header
        {
            return Err(EngineRestoreError::ReplayHeaderMismatch);
        }
        let replayed =
            Self::production_replay_with_pack(replay_base.clone(), &value.batches, &pack)
                .map_err(EngineRestoreError::Replay)?;
        if replayed != value.state {
            return Err(EngineRestoreError::ReplayMismatch);
        }
        let characteristic_rules = command::characteristic_rules(&pack);
        if (!value.had_committed_batch
            && (value.state.revision != value.initial_state.revision
                || value.last_priority_grant_cause != PriorityGrantCause::TurnBoundary))
            || value.batches.last().is_some_and(|batch| {
                !value.had_committed_batch
                    || value.last_priority_grant_cause
                        != Self::priority_grant_cause_from(&batch.events)
            })
        {
            return Err(EngineRestoreError::ProjectionMetadata);
        }
        let engine = Self {
            pack,
            characteristic_rules: Arc::new(characteristic_rules),
            initial_state: share_state(value.initial_state),
            journal_base_state: value.journal_base_state.map(share_state),
            state: value.state,
            idempotency: value.idempotency,
            batches: value.batches,
            committed_hash: None,
            had_committed_batch: value.had_committed_batch,
            last_priority_grant_cause: value.last_priority_grant_cause,
            in_flight: value.in_flight,
            boundary_work: value.boundary_work.map(Box::new),
            work_budget: value.work_budget,
            execution_mode: ExecutionMode::Checked,
            rules_text_cache: Arc::new(Mutex::new(RulesTextCache::default())),
            assumed_unbounded_mana: BTreeMap::new(),
            cost_query_regions: None,
            count_order: Vec::new(),
            resolution_progress: None,
        };
        engine.validate_in_flight().map_err(|error| {
            crate::fault_capture::note_subject(|| {
                let card = engine
                    .in_flight
                    .as_ref()
                    .and_then(|cursor| cursor.subject.object_opt())
                    .and_then(|object| engine.card_definition(object))
                    .and_then(|definition| engine.pack.name_for_definition(definition));
                format!(
                    "restore in-flight {card:?} {:?}: {error:?}",
                    engine.in_flight
                )
            });
            EngineRestoreError::InFlight(error)
        })?;
        resolution_evaluation::called_coins::verify_committed(&engine)
            .map_err(EngineRestoreError::InFlight)?;
        resolution_evaluation::object_coins::validate_committed(&engine)
            .map_err(EngineRestoreError::InFlight)?;
        resolution_evaluation::library_mill::validate_committed(&engine)
            .map_err(EngineRestoreError::InFlight)?;
        milled_card_selection::validate_committed(&engine).map_err(EngineRestoreError::InFlight)?;
        crafted_attack_selection::validate_committed(&engine)
            .map_err(EngineRestoreError::InFlight)?;
        command::validate_boundary_work(&engine).map_err(EngineRestoreError::BoundaryWork)?;
        Ok(engine)
    }
}

/// The object a rules target names; team targets are not objects.
pub(super) fn object_target(target: &crate::state::TargetRef) -> Result<ObjectId, EngineFault> {
    match target {
        crate::state::TargetRef::Object(object) => Ok(*object),
        _ => Err(EngineFault::UnsupportedTeamTarget),
    }
}

impl MagicEngine {
    /// The stack ability an object on the stack carries, if it is one.
    pub(super) fn stack_ability(
        &self,
        object: ObjectId,
    ) -> Option<&crate::state::StackAbilityState> {
        match &self.state.objects().get(object)?.role {
            crate::state::ObjectRole::StackAbility(ability) => Some(ability),
            _ => None,
        }
    }
}

#[cfg(test)]
mod undying_tests;
#[cfg(test)]
mod unearth_tests;

#[cfg(test)]
mod multikicker_lifecycle_tests;

mod return_attachments;

#[cfg(test)]
mod aura_return_packet_tests;

#[cfg(test)]
mod node_global_grant_tests;

#[cfg(test)]
mod node_catalog_reader_tests;

#[cfg(test)]
mod node_entry_migration_tests;

#[cfg(test)]
mod node_player_rule_tests;

#[cfg(test)]
mod node_addcost_tests;

#[cfg(test)]
mod node_selector_migration_tests;
#[cfg(test)]
mod node_subtype_union_tests;

#[cfg(test)]
mod node_explore_lki_tests;

#[cfg(test)]
mod node_orc_source_tests;

#[cfg(test)]
mod node_scry_checkpoint_tests;

#[cfg(test)]
mod node_source_tapped_group_tests;

#[cfg(test)]
mod node_attached_condition_tests;

#[cfg(test)]
mod node_flashback_permission_tests;

#[cfg(test)]
mod node_player_condition_tests;

#[cfg(test)]
mod node_upkeep_player_tests;

#[cfg(test)]
mod node_attacking_condition_tests;

#[cfg(test)]
mod node_characteristic_tests;

#[cfg(test)]
mod node_changeling_tests;

#[cfg(test)]
mod node_multiple_static_keywords_tests;

#[cfg(test)]
mod node_attached_control_tests;

#[cfg(test)]
mod node_difference_tests;
#[cfg(test)]
mod node_event_subject_tests;
#[cfg(test)]
mod node_flicker_tests;
#[cfg(test)]
mod node_graveyard_take_tests;
#[cfg(test)]
mod node_keyword_loss_tests;
#[cfg(test)]
mod node_library_tops_tests;
#[cfg(test)]
mod node_literal_color_tests;
#[cfg(test)]
mod node_literal_color_text_tests;
#[cfg(test)]
mod node_matching_transition_tests;
#[cfg(test)]
mod node_prepared_entry_tests;
#[cfg(test)]
mod node_snow_grant_tests;
#[cfg(test)]
mod node_source_zone_tests;
#[cfg(test)]
mod node_successor_tests;

#[cfg(test)]
mod node_other_condition_tests;

#[cfg(test)]
mod node_switch_tests;

#[cfg(test)]
mod node_single_base_tests;

#[cfg(test)]
mod node_block_capacity_foreign_equipment_tests;
#[cfg(test)]
mod node_block_capacity_tests;

#[cfg(test)]
mod node_temp_attack_tests;

#[cfg(test)]
mod node_defender_exception_tests;

#[cfg(test)]
mod node_toughness_damage_tests;

#[cfg(test)]
mod node_companion_tests;
#[cfg(test)]
mod node_craft_tests;

#[cfg(test)]
mod node_gift_tests;
#[cfg(test)]
mod node_graveyard_exile_cost_tests;

#[cfg(test)]
mod node_graveyard_exile_types_tests;

#[cfg(test)]
mod player_loops2_scale_tests;

#[cfg(test)]
mod boreal_outrider_tests;
