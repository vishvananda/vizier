pub mod agenda;
mod cast_timing;
pub use cast_timing::CastTiming;
mod bargain;
mod casualty;
pub mod ignored_restrictions;
mod teamwork;
pub use bargain::BargainPayment;
pub use casualty::CasualtyPayment;
pub use teamwork::TeamworkPayment;
mod build;
mod combat_membership;
pub mod commander;
pub mod emblem;
pub mod variant_deck;
pub use combat_membership::remove_from_combat;
pub use commander::COMMANDER_DESIGNATION;
pub mod attraction;
pub mod case;
pub use attraction::ATTRACTION_LIGHTS;
mod specialized_card;
pub use specialized_card::CardSpecialization;
mod characteristic_effect_index;
pub mod characteristics;
pub mod class_level;
mod conditional_duration_effect_index;
mod content_validation;
mod copy_layers;
mod created_watcher_index;
mod event_pinned_validation;
pub use event_pinned_validation::validate_pinned_event;
pub mod craft;
mod day_night;
mod day_night_entry;
pub mod exile_record;
pub mod leveler;
pub mod retained_static;
pub use dungeon_progress::actions as dungeon_actions;
pub use dungeon_progress::values as dungeon;
#[cfg(feature = "test-support")]
pub mod dungeon_progress;
#[cfg(not(feature = "test-support"))]
mod dungeon_progress;
pub use day_night::DayNight;
pub use dungeon_progress::DungeonProgress;
mod entity;
pub mod keyword_counter_stamps;
mod player_control;
mod player_map;
pub use keyword_counter_stamps::KeywordCounterStamps;
pub use player_control::authority_as_turn_begins;
pub use player_control::{ControlSpan, PlayerControl};
pub use player_map::PlayerMap;
#[path = "entity_splice.rs"]
mod splice;
pub use splice::SplicedText;
mod entity_combat_mapping;
mod entity_cost_mapping;
mod locked_cost;
pub use locked_cost::MagicCost;
mod entity_resource_requirement;
pub mod fast_hash;
mod fast_search_key;
pub use entity_combat_mapping::{CombatMapError, CombatMapper, CombatMappingResult, MappedCombat};
mod entity_duration_mapping;
mod entity_effect_mapping;
mod entity_permanent_mapping;
mod entity_representation_mapping;
mod entity_turn_mapping;
mod forecast_reveal;
mod mana_pick;
mod miracle_reveal;
pub use entity_turn_mapping::{MappedTurn, TurnMapError, TurnMapper, TurnMappingResult};
pub use mana_pick::{ManaCombination, ManaPick};
mod devour_hash;
mod evaluated_proposal;
mod evaluation;
mod evaluation_voting;
pub use evaluation_voting::{VoteChoice, VotingInstruction};
pub use vizier_engine::voting::Voting as VotingBallots;
pub mod damage_occurrence_ledger;
mod evaluation_clash;
mod evaluation_counter_choice;
mod evaluation_damage;
mod evaluation_hash;
mod evaluation_object_selection;
pub use evaluation_object_selection::SelectionTest;
mod evaluation_players_selection;
mod evaluation_public_library_piles;
mod evaluation_simultaneous_sacrifice;
pub use evaluation_players_selection::{PlayerObjectAnswer, PlayersObjectSelectionInstruction};
pub use evaluation_public_library_piles::{PublicLibraryPilePhase, PublicLibraryPileRequest};
pub use evaluation_simultaneous_sacrifice::{
    SacrificeAnswer, SacrificeDomains, SacrificePreparation, SimultaneousSacrificeInstruction,
};
#[cfg(feature = "test-support")]
pub mod event;
#[cfg(not(feature = "test-support"))]
mod event;
pub mod regeneration_receipt;
#[cfg(feature = "search-journal-experiment")]
pub use event::journal::experiment as journal_experiment;
pub use meld_join::component_creation as event_component_creation;
#[cfg(feature = "test-support")]
pub mod event_hash;
#[cfg(not(feature = "test-support"))]
mod event_hash;
pub use event_hash::{hash_damage_life_loss, hash_damage_prevention};
#[cfg(feature = "test-support")]
pub mod game_entity_store;
#[cfg(not(feature = "test-support"))]
mod game_entity_store;
mod value_mapping;
#[macro_use]
mod game_entity_access;
mod game_effects;
#[cfg(feature = "test-support")]
pub mod game_indexes;
#[cfg(not(feature = "test-support"))]
mod game_indexes;
mod game_instances;
mod game_objects;
mod game_records;
mod game_relations;
mod graph_validation;
mod object_marker_index;
pub use graph_validation::MAXIMUM_STATE_ITEMS;
pub use graph_validation::object::{role_matches_zone, validate_copiable_shape};
pub use graph_validation::relation::relation_endpoints_match;
pub use graph_validation::validate_designations as validate_designation_graph;
pub use graph_validation::{region_allows_containers, validate_region_configuration};
pub use graph_validation::{
    valid_control_acquisition, valid_death_receipt, valid_permanent_history, validate_counter_bag,
};
pub mod celebration;
pub mod citys_blessing;
pub mod enduring_story;
pub mod ring;
mod sneak_choices;
mod web_slinging;
pub use web_slinging::WEB_SLINGING_CAST;
mod speed;
pub use sneak_choices::SNEAK_CAST;
#[cfg(any(test, feature = "test-support"))]
pub use sneak_choices::assert_sneak_choices_contract;
#[cfg(feature = "test-support")]
pub mod speed_hash_tests;
pub use speed::{InherentAbilityKind, InherentAbilityState, PendingTriggerOrigin, PlayerSpeed};
pub mod region_shuffle;
mod resolution_mutation;
mod resolution_mutation_hash;
pub mod room_doors;
pub mod room_entry;
pub use resolution_mutation::{
    ArrivalControlLoss, AttackingEntry, AuraReanimationBinding, ConditionalZoneMoveFollowup,
    ConditionalZoneMovePlan, LibraryEdit, LibraryEnd, LibraryReorder, LibraryShuffle,
    RandomDiscardInstruction, ReorderedDeck, ResolutionMutation,
};
pub use room_doors::{RoomDoor, RoomDoorChange, RoomDoors, RoomUnlock};
mod snapshot_characteristics;
pub use snapshot_characteristics::validate_snapshot_characteristics;
mod gift;
#[cfg(feature = "test-support")]
pub mod hash;
#[cfg(not(feature = "test-support"))]
mod hash;
pub use gift::GiftPromise;
#[cfg(feature = "test-support")]
pub mod hash_entity;
#[cfg(not(feature = "test-support"))]
mod hash_entity;
mod hash_key;
mod hash_key_day_night;
mod history_family;
#[cfg(test)]
mod history_mayhem_tests;
mod history_move;
mod history_observation;
mod ids;
pub mod imprint;
pub mod initiative;
mod instance_access;
mod interception_layout;
pub use interception_layout::{
    CaptureLayout, CaptureSlot, interception_captures_match, interception_layout,
};
mod component_store;
pub use component_store::ComponentStore;
mod last_known_store;
mod meld_join;
pub use meld_join::{MeldJoinPlan, propose_meld_join};
mod melded_components;
mod merkle_hash;
#[cfg(feature = "test-support")]
pub mod mutated_components;
#[cfg(not(feature = "test-support"))]
mod mutated_components;
pub use mutated_components::extra_departures;
pub mod object_information;
mod object_information_designations;
pub use last_known_store::LastKnownStore;
mod opening_hand;
pub mod opponent_counter_condition;
mod outside_game;
pub mod perpetual;
mod planeswalker_damage;
mod player_tally;
#[cfg(any(test, feature = "performance-harness", feature = "test-support"))]
pub mod profile;
#[cfg(feature = "scan-profiling")]
#[doc(hidden)]
pub mod scan_profile;

/// The object that a recipient root gives to a target that was an ability.
/// No object of a game has this identity, so the target is illegal.
pub const DEPARTED_ABILITY_TARGET: vizier_core::ObjectId =
    vizier_core::ObjectId::from_parts(u32::MAX, 1);

/// Without the harness a span is nothing at all, so the engine's spans
/// cost nothing where no profile is read.
#[cfg(not(any(test, feature = "performance-harness", feature = "test-support")))]
pub mod profile {
    /// A span that records nothing.
    pub struct Span;

    impl Drop for Span {
        fn drop(&mut self) {}
    }

    /// Starts a span that records nothing.
    #[inline]
    #[must_use]
    pub fn span(_name: &'static str) -> Span {
        Span
    }
}
mod blitz;
mod dash;
mod emerge;
mod surge;
pub use emerge::EmergeCost;
pub use surge::SurgeCost;
mod freerunning;
mod offspring;
pub mod partial_damage_prevention;
mod proposal;
mod proposal_effect_index;
mod prowl;
mod record_validation;
mod region;
mod region_configuration;
mod rules_history;
pub mod search_profile;
mod selected_entry_face;
mod spectacle;
mod static_contribution_source_index;
mod topology;
mod transition;
mod turn_structure;
#[cfg(feature = "test-support")]
pub mod validate;
#[cfg(not(feature = "test-support"))]
mod validate;
pub use blitz::BlitzCost;
pub use dash::DashCost;
pub use freerunning::FreerunningCost;
pub use offspring::OffspringCost;
pub use prowl::ProwlCost;
pub use spectacle::SpectacleCost;
mod warp;
pub use warp::WarpCost;
mod second_kicker;
pub use second_kicker::SecondKickerPayment;
mod value;

pub use build::*;
pub use characteristic_effect_index::{
    CharacteristicEffectIndexCache, CharacteristicIndexDirtyReason,
};
pub use characteristics::copiable_values_for_object;
pub use characteristics::count_for_player;
pub use characteristics::static_zone_of;
pub use characteristics::values_to_copy;
pub use characteristics::vivid::colors_for_player as vivid_colors_for_player;
pub use characteristics::*;
pub use characteristics::{
    OtherFace, goaders, keep_both_faces, may_be_goaded, other_face_to_copy, token_has_two_faces,
    turn_over,
};
pub use characteristics::{independent_grant_instance_count, static_grant_instance_count};
pub use conditional_duration_effect_index::ConditionalDurationEffectIndexCache;
pub use content_validation::validate_card_like_content;
pub use content_validation::validate_characteristics;
pub use content_validation::validate_designations as validate_designation_content;
pub use content_validation::{StateContentError, validate_pinned_content_with};
pub use created_watcher_index::{
    CREATED_NEXT_SCHEDULE, CREATED_WATCH_SCHEDULE, CreatedWatcherIndexCache,
};
pub use entity::*;
pub use evaluated_proposal::{
    EvaluatedProposal, EvaluatedTokenCopy, EvaluatedTokenCreation, EvaluatedZoneMove,
    SimultaneousProposalKind,
};
pub use evaluation::*;
pub use evaluation_clash::*;
pub use evaluation_counter_choice::{CounterChoiceInstruction, CounterNumberPick};
pub use evaluation_damage::*;
pub use event::journal::EventTransaction;
pub use event::*;
pub use game_effects::{GameEffects, GameEffectsMut};
#[doc(hidden)]
pub use game_entity_store::GameEntityDirectory;
pub use game_instances::*;
pub use game_objects::{GameObjects, GameObjectsMut};
pub use game_records::*;
#[doc(hidden)]
pub use game_relations::{GameRelations, GameRelationsMut};
pub use history_family::*;
pub use history_move::{HistoryDamage, HistoryMove};
pub use history_observation::*;
pub use ids::*;
pub use instance_access::{FlowAccessError, FlowContext};
#[doc(hidden)]
pub use merkle_hash::IncrementalStateHash;
pub use opening_hand::{OpeningHandState, OpeningHandStatus};
pub use planeswalker_damage::{DAMAGE_COUNTERS, DEFENSE_COUNTER, LOYALTY_COUNTER, reduce_loyalty};
pub use player_tally::PlayerTally;
pub use proposal::*;
pub use proposal_effect_index::ProposalEffectIndexCache;
pub use region::*;
pub use region_configuration::*;
pub use rules_history::*;
pub use static_contribution_source_index::{
    Layer7Anthem, Layer7AnthemSlice, Layer7PtEffect, StaticContributionSourceIndexCache,
    StaticContributionSourceScope, battlefield_trigger_bits, is_nonnegative_pure_layer7_pt_effect,
    summarize_pure_layer7_pt_effects,
};
#[cfg(feature = "test-support")]
pub use static_contribution_source_index::{
    PrintedSourceCache, StaticContributionSourceIndex, base_static_contribution_scopes,
};
pub use topology::*;
pub use transition::*;
pub use turn_structure::*;
pub use validate::*;
pub use value::*;
mod attacking_copy;
pub use attacking_copy::AttackingCopyInstruction;

mod turn_usage;
pub use turn_usage::TurnUsageKind;

impl vizier_engine::payment_spend::ResourceUnit for ManaUnit {
    fn quantity(&self) -> vizier_core::CheckedI64 {
        self.amount
    }
    fn set_quantity(&mut self, quantity: vizier_core::CheckedI64) {
        self.amount = quantity;
    }
}

impl vizier_engine::prevention::DamageAmount for DamageRecipient {
    fn amount(&self) -> vizier_core::CheckedI64 {
        match self {
            Self::Player { amount, .. } | Self::Object { amount, .. } => *amount,
        }
    }
    fn set_amount(&mut self, amount: vizier_core::CheckedI64) {
        match self {
            Self::Player { amount: value, .. } | Self::Object { amount: value, .. } => {
                *value = amount;
            }
        }
    }
}
