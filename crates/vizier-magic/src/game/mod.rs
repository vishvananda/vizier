mod actions;
mod engine_record;
pub use engine_record::{MagicEngineRecord, StoredOutcome, StoredResume};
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
mod ascend;
mod attach_object;
mod attached_object_detach;
mod attached_object_move;
mod attached_object_return;
mod attached_restriction_ignore;
#[cfg(test)]
mod attached_restriction_ignore_tests;
mod attack_defenders;
mod attack_eligibility;
pub(crate) use attack_eligibility::uses_query as uses_attack_eligibility;
mod aura_entry;
mod aura_reanimation;
mod aura_reattachment;
mod aura_reincarnation;
pub use attack_defenders::{AttackerDefender, VisibleDefender};
mod artifact_name_group_win;
mod attack_requirement;
mod attacking_tokens;
mod aura_indestructible_replacement;
#[cfg(test)]
mod aura_packet_view_tests;
mod aura_resolution;
mod awaken;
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
mod forecast;
mod land_entry_values;
mod ninjutsu;
#[cfg(test)]
mod relative_power_tests;
mod skulk;
mod sneak;
mod sneak_recipient;
mod teamwork;
mod teamwork_announcement;

#[cfg(test)]
pub(crate) fn assert_coin_flip_life_stakes_contract() {
    coin_flip_life_stakes::assert_coin_flip_life_stakes_contract();
}

#[cfg(test)]
mod aura_packet_tests;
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
mod combat_declaration_payment;
mod combat_effect;
#[cfg(test)]
mod combat_horsemanship_tests;
#[cfg(test)]
mod combat_melee_tests;
pub(crate) mod combat_membership;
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
mod commander_return;
mod committed_hash;
mod concession;
mod conditional_zone_move;
mod conjured_card;
mod conspire;
mod conspire_grant;
pub(crate) mod control_continuity;
mod converge;
mod core_action_counter_distribution;
mod core_action_face_up;
mod core_action_life_drain;
mod core_action_plan;
mod core_action_primitives;
mod counter_designation;
mod counter_duplicate;
mod counter_kind;
mod counter_move;
mod counter_removal_trigger;
#[cfg(test)]
mod counter_removal_trigger_tests;
mod counter_remove_all;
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
mod destruction_life_payment;
mod destruction_payment;
mod draw_life_count;
mod dungeon;
mod earthbend;
mod effect_capture_layout;
mod energy_cast;
mod entry_life_payment;
#[cfg(test)]
mod entry_other_damage_tests;
mod entry_restriction;
#[cfg(test)]
mod entry_search_tests;
mod entry_tapped_life;
mod entry_values;
#[cfg(test)]
mod equipment_mana_tests;
#[cfg(test)]
mod evolve_tests;
#[cfg(test)]
mod full_game_tests;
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
#[cfg(test)]
mod max_speed_graveyard_tests;
#[cfg(test)]
mod max_speed_tests;
#[cfg(test)]
mod planeswalker_damage_tests;
mod player_departure;
mod random_block_assignment;
mod repeated_graveyard_choice;
mod resolution_evaluation_revealed_creature;
mod resource_equalization;
mod resource_production;
mod room;
mod rule_query_effect;
mod self_granted_ability_identity;
#[cfg(test)]
mod shroud_tests;
mod speed;
#[cfg(test)]
mod speed_tests;
mod stack_object;
#[cfg(test)]
mod station_tests;
#[cfg(test)]
mod subtype_grant_tests;
#[cfg(test)]
mod test_support;
mod trigger_capture_schema;
mod value_choice;
mod value_effect;
mod zone_move_followups;
pub(crate) use counter_kind::{
    AGE_COUNTER, CARRION_COUNTER, CHARGE_COUNTER, CORPSE_COUNTER, CREDIT_COUNTER, CUBE_COUNTER,
    DEPLETION_COUNTER, DOOM_COUNTER, HEALING_COUNTER, HUNGER_COUNTER, ICE_COUNTER, JAVELIN_COUNTER,
    MINUS_ONE_MINUS_ONE_COUNTER, MINUS_TWO_MINUS_TWO_COUNTER, MINUS_ZERO_MINUS_ONE_COUNTER,
    MINUS_ZERO_MINUS_TWO_COUNTER, MUSIC_COUNTER, NET_COUNTER, PARALYZATION_COUNTER, PIN_COUNTER,
    PLUS_ONE_PLUS_ONE_COUNTER, PLUS_ONE_PLUS_TWO_COUNTER, PLUS_ONE_PLUS_ZERO_COUNTER,
    PLUS_TWO_PLUS_TWO_COUNTER, PLUS_TWO_PLUS_ZERO_COUNTER, PLUS_ZERO_PLUS_ONE_COUNTER,
    PLUS_ZERO_PLUS_TWO_COUNTER, POISON_COUNTER, SLEIGHT_COUNTER, SPORE_COUNTER, STORAGE_COUNTER,
    TIDE_COUNTER, TIME_COUNTER, VITALITY_COUNTER, WIND_COUNTER,
};
#[doc(hidden)]
pub use source_counter::kind_id as counter_kind_id;
pub(crate) use source_counter::kind_id_from_runtime_tag as counter_kind_from_runtime_tag;
mod any_player_sacrifice_damage;
mod batch_optional_payments;
pub use batch_optional_payments::{BatchOptionalPaymentAnswer, BatchPaymentElection};
mod blitz;
mod blitz_recipient;
#[cfg(test)]
mod blitz_tests;
pub(in crate::game) mod cipher;
mod controlled_combat_player_hits;
mod controlled_play;
mod converted_cast;
mod copy_entry;
mod copy_spell;
mod copy_spell_object;
#[cfg(test)]
mod corrupted_tests;
mod cost_affinity;
mod cost_chosen_card_type;
mod cost_graveyard;
mod cost_increase;
mod cost_increase_targeting;
mod cost_party;
mod cost_power_up;
mod cost_query_regions;
mod cost_raid;
mod cost_tapped_target;
mod cost_vivid;
#[cfg(test)]
mod counter_duration_tests;
mod counter_unless_paid;
mod counter_unless_paid_sequence;
mod craft;
mod craft_activated;
mod crafted_attack_selection;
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
mod damage_redirection;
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
mod designation_expiration;
mod destruction_count_damage;
mod destruction_protection;
mod destruction_replacement;
mod detain;
mod discard_replacement;
mod disguise;
mod disturb;
mod draw;
mod draw_choose_cards_pay_life;
mod draw_ordinal;
mod draw_replacement_rules;
mod draw_selection_replacement;
#[cfg(test)]
mod draw_then_put_on_library_tests;
mod draw_trigger_attached_controller;
mod dredge;
mod each_player_discard_up_to_damage;
mod each_player_put_permanent;
mod effect_action;
mod effect_creation;
mod effect_power_toughness;
mod effective_ability_identity;
mod effective_mana;
#[cfg(test)]
mod embalm_tests;
mod emerge;
mod enchanted_creature_return_hand;
mod enchanted_damage_trigger;
mod enlist_attack;
#[cfg(test)]
mod enlist_player_view_tests;
mod entry_characteristics;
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
mod evoke;
#[cfg(test)]
mod evoke_tests;
mod exert;
mod exert_attack;
mod exile_play_permission;
mod exile_return_transformed;
mod expansion_restriction;
mod exploit;
mod face_down_cast;
mod fight;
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
mod graveyard_cast_discard_recipient;
mod graveyard_discard;
mod graveyard_land_play;
#[cfg(test)]
mod graveyard_land_play_tests;
#[cfg(test)]
mod graveyard_land_play_wire_tests;
mod graveyard_power_cast;
mod graveyard_spell_permission;
mod hand_discard_filter;
#[cfg(test)]
mod hand_discard_filter_tests;
#[cfg(test)]
mod hand_discard_player_view_tests;
mod hand_reset;
mod hand_size;
#[cfg(test)]
mod history_disclosure_tests;
mod imprint;
#[doc(hidden)]
pub mod in_flight;
mod in_flight_subject;
mod incubate;
mod intimidate;
mod jump_start;
mod keyword_action_blight;
mod kicked_entry;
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
mod loss;
mod madness;
#[cfg(test)]
mod madness_foundation_tests;
mod madness_variable;
mod mana;
mod mana_ability_activation;
mod mana_activation_triggers;
mod mana_damage;
mod mana_floating;
mod mana_next_untap;
mod mana_permission;
pub(crate) mod mana_spent;
mod manifest;
mod marked_land;
#[cfg(test)]
mod marked_land_tests;
mod mayhem;
#[cfg(test)]
mod megamorph_tests;
mod meld;
mod milled_card_selection;
#[cfg(test)]
mod paradox_tests;
mod prowl;
mod prowl_history;
#[cfg(test)]
mod recruit_tests;
mod top_exile_grant;
mod undergrowth;
use meld::entry as meld_entry;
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
mod object_choice;
mod object_owner;
mod object_provenance;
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
mod outside_game_entry;
mod outside_game_replacement;
mod overload;
mod owner_bound_evasion;
mod paid_flash;
mod payment;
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
mod loyalty_activation;
mod payment_memo;
mod payment_requirement;
mod payment_resolution;
mod payment_search;
mod permanent_entry_effects;
mod permanent_entry_programs;
mod permanent_resolution;
mod permanent_tap_triggers;
pub(crate) mod phasing;
mod phasing_keyword;
mod phyrexian_payment;
#[path = "phyrexian_spell_payment.rs"]
mod phyrexian_spell_payment;
mod planeswalker_loyalty;
mod player_choice;
mod player_counter_payment;
#[cfg(test)]
mod player_hexproof_tests;
mod player_view;
mod player_view_called_coin_receipt;
mod player_view_history_session;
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
mod projection;
mod protection;
#[cfg(test)]
mod prototype_tests;
mod provoke;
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
mod query_spell_program;
mod query_target_offers;
mod query_transmute;
#[cfg(test)]
mod raid_tests;
mod random_discard;
mod random_hand;
mod random_outcome;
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
pub use recipient_history_source::{HistorySourceError, RecipientHistoryBindings};
mod recipient_history_capture;
mod recipient_history_publisher;
pub use recipient_history_publisher::RecipientHistoryPublisher;
mod recipient_history_rebind;
pub use recipient_history_rebind::{RecipientHistoryRebind, RecipientHistoryRebindRecord};
mod celebration;
pub(crate) mod infusion;
mod recipient_hand;
mod recipient_knowledge_export;
mod recipient_knowledge_publisher;
mod recipient_knowledge_stream;
mod recipient_library;
mod recipient_shuffle;
mod recopy;
mod regeneration;
mod regeneration_prohibition;
mod regeneration_reflexive;
#[cfg(test)]
mod renown_tests;
mod resolution_ante_payment;
mod resolution_discard;
mod resolution_dispatch;
mod resolution_each_player_ante;
mod resolution_evaluation;
mod revolt;
mod rules_history_source_event;
mod spectacle;
mod spell_casting_prohibition;
mod spell_prohibition;
mod splice;
mod split_cast;
mod spree;
mod spree_offer;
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
mod return_target_and_auras;
mod sacrifice;
mod saddle;
pub(crate) mod saga;
mod schedule;
mod semantic_setup;
mod setup;
pub use setup::HandSizeSetup;
mod token_attachment_counters;
pub use puzzle::{PuzzleCard, PuzzleSetup, PuzzleSetupError};
mod haunt;
mod library_reorder;
mod living_weapon;
mod scenario;
#[cfg(test)]
mod shadow_tests;
mod shuffle;
mod skip_replacement;
mod soulbond;
pub(crate) mod source_counter;
mod source_counter_condition;
mod state_based;
mod state_based_choice;
mod state_based_death_choice;
mod state_based_protection;
mod static_ability_sources;
mod stored_integer;
mod storied;
#[cfg(test)]
mod storied_player_view_tests;
mod storm;
mod stun;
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
mod token_creation;
mod token_creation_attachment;
mod token_creation_reflexive;
mod token_role;
mod transaction_query;
mod transform;
mod transform_guard;
mod trigger_condition;
mod trigger_controller_binding;
mod trigger_damage;
mod trigger_effect;
mod trigger_life;
mod trigger_order;
mod trigger_parameter_role;
mod trigger_placement;
mod trigger_reference;
mod trigger_tapped;
mod triggers;
mod turn;
mod turn_cleanup;
mod turn_optional_untap;
mod turn_preparation;
mod turn_queries;
mod turn_query_attack_history;
mod types;
#[cfg(test)]
mod upkeep_transform_tests;
pub use scenario::*;
mod umbra_armor;
#[cfg(test)]
mod umbra_armor_tests;
#[cfg(test)]
mod umbra_armor_wire_tests;
mod unblockable;
mod untap_step_restriction;
mod variable;
#[cfg(test)]
use dungeon::venture_proofs as venture_tests;
mod viewer;
mod visible_mana_requirement;
mod void_history;
mod warp;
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

#[derive(Clone)]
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
    pub(crate) boundary_work: Option<BoundaryWork>,
    pub(crate) work_budget: u32,
    pub(crate) execution_mode: ExecutionMode,
    pub(crate) rules_text_cache: Arc<Mutex<RulesTextCache>>,
    /// Mana a search has shown a player can produce without bound: an
    /// assumption of the search, never part of the state, read wherever a
    /// payment asks what the player can pay.
    pub(crate) assumed_unbounded_mana: BTreeMap<PlayerId, ManaLoopAssumption>,
    /// Private cost-query inputs, excluded from authoritative records and the
    /// complete-state search constructor. Ordinary engines keep this absent.
    pub(in crate::game) cost_query_regions: Option<Arc<cost_query_regions::CostQueryRegions>>,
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
            protected_sources,
            static_cost_sources: &static_cost_sources,
            required_taps: &[],
        })
    }

    #[must_use]
    pub const fn card_pack(&self) -> &CardPack {
        &self.pack
    }

    #[doc(hidden)]
    pub const fn set_execution_mode(&mut self, mode: ExecutionMode) {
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
            spell: in_flight.subject.object(),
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
            boundary_work: boundary_work.clone(),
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
            boundary_work: value.boundary_work,
            work_budget: value.work_budget,
            execution_mode: ExecutionMode::Checked,
            rules_text_cache: Arc::new(Mutex::new(RulesTextCache::default())),
            assumed_unbounded_mana: BTreeMap::new(),
            cost_query_regions: None,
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
