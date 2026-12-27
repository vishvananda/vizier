pub mod agenda;
mod cast_timing;
pub use cast_timing::CastTiming;
mod bargain;
mod casualty;
pub(crate) mod ignored_restrictions;
mod teamwork;
pub use bargain::BargainPayment;
pub use casualty::CasualtyPayment;
pub use teamwork::TeamworkPayment;
mod build;
mod combat_membership;
pub mod commander;
pub mod emblem;
pub(crate) mod variant_deck;
pub(crate) use combat_membership::remove_from_combat;
pub use commander::COMMANDER_DESIGNATION;
pub(crate) mod attraction;
pub(crate) mod case;
pub use attraction::ATTRACTION_LIGHTS;
mod specialized_card;
pub use specialized_card::CardSpecialization;
mod characteristic_effect_index;
pub(crate) mod characteristics;
pub(crate) mod class_level;
mod conditional_duration_effect_index;
mod content_validation;
mod copy_layers;
mod created_watcher_index;
mod event_pinned_validation;
pub(crate) use event_pinned_validation::validate_pinned_event;
pub(crate) mod craft;
mod day_night;
mod day_night_entry;
pub(crate) mod exile_record;
pub(crate) mod leveler;
pub(crate) mod retained_static;
pub use dungeon_progress::actions as dungeon_actions;
pub use dungeon_progress::values as dungeon;
mod dungeon_progress;
pub use day_night::DayNight;
pub use dungeon_progress::DungeonProgress;
mod entity;
pub mod keyword_counter_stamps;
mod player_control;
pub use keyword_counter_stamps::KeywordCounterStamps;
pub(crate) use player_control::authority_as_turn_begins;
pub use player_control::{ControlSpan, PlayerControl};
#[path = "entity_splice.rs"]
mod splice;
pub use splice::SplicedText;
mod entity_combat_mapping;
mod entity_cost_mapping;
mod locked_cost;
pub use locked_cost::MagicCost;
mod entity_resource_requirement;
pub(crate) mod fast_hash;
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
pub(crate) mod damage_occurrence_ledger;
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
mod event;
pub(crate) mod regeneration_receipt;
#[cfg(feature = "search-journal-experiment")]
pub(crate) use event::journal::experiment as journal_experiment;
pub(crate) use meld_join::component_creation as event_component_creation;
mod event_hash;
pub(crate) use event_hash::{hash_damage_life_loss, hash_damage_prevention};
#[cfg(test)]
mod event_tests;
mod game_entity_store;
mod value_mapping;
#[macro_use]
mod game_entity_access;
mod game_effects;
mod game_indexes;
mod game_instances;
mod game_objects;
mod game_records;
mod game_relations;
mod graph_validation;
mod object_marker_index;
pub(crate) use graph_validation::MAXIMUM_STATE_ITEMS;
pub(crate) use graph_validation::object::{role_matches_zone, validate_copiable_shape};
pub(crate) use graph_validation::relation::relation_endpoints_match;
pub(crate) use graph_validation::validate_designations as validate_designation_graph;
pub(crate) use graph_validation::{region_allows_containers, validate_region_configuration};
pub(crate) use graph_validation::{
    valid_control_acquisition, valid_death_receipt, validate_counter_bag,
};
pub(crate) mod celebration;
pub(crate) mod citys_blessing;
pub(crate) mod enduring_story;
pub(crate) mod ring;
mod sneak_choices;
mod web_slinging;
pub use web_slinging::WEB_SLINGING_CAST;
mod speed;
pub use sneak_choices::SNEAK_CAST;
#[cfg(test)]
pub(crate) use sneak_choices::assert_sneak_choices_contract;
#[cfg(test)]
mod speed_hash_tests;
pub use speed::{InherentAbilityKind, InherentAbilityState, PendingTriggerOrigin, PlayerSpeed};
pub(crate) mod region_shuffle;
mod resolution_mutation;
mod resolution_mutation_hash;
pub(crate) mod room_doors;
pub(crate) mod room_entry;
pub use resolution_mutation::{
    ArrivalControlLoss, AttackingEntry, AuraReanimationBinding, ConditionalZoneMoveFollowup,
    ConditionalZoneMovePlan, LibraryEdit, LibraryEnd, LibraryReorder, LibraryShuffle,
    RandomDiscardInstruction, ReorderedDeck, ResolutionMutation,
};
pub use room_doors::{RoomDoor, RoomDoorChange, RoomDoors, RoomUnlock};
mod snapshot_characteristics;
pub(crate) use snapshot_characteristics::validate_snapshot_characteristics;
mod gift;
mod hash;
pub use gift::GiftPromise;
mod hash_entity;
mod hash_key;
mod hash_key_day_night;
mod history_family;
#[cfg(test)]
mod history_mayhem_tests;
mod history_move;
mod history_observation;
mod ids;
pub(crate) mod imprint;
pub mod initiative;
mod instance_access;
mod interception_layout;
pub use interception_layout::{
    CaptureLayout, CaptureSlot, interception_captures_match, interception_layout,
};
mod last_known_store;
mod meld_join;
pub use meld_join::{MeldJoinPlan, propose_meld_join};
mod melded_components;
mod merkle_hash;
mod mutated_components;
pub(crate) use mutated_components::extra_departures;
pub(crate) mod object_information;
mod object_information_designations;
pub(crate) use last_known_store::LastKnownStore;
mod opening_hand;
pub(crate) mod opponent_counter_condition;
mod outside_game;
pub(crate) mod perpetual;
mod planeswalker_damage;
mod player_tally;
#[cfg(any(test, feature = "performance-harness"))]
pub mod profile;
#[cfg(feature = "scan-profiling")]
#[doc(hidden)]
pub mod scan_profile;

/// The object that a recipient root gives to a target that was an ability.
/// No object of a game has this identity, so the target is illegal.
pub(crate) const DEPARTED_ABILITY_TARGET: vizier_core::ObjectId =
    vizier_core::ObjectId::from_parts(u32::MAX, 1);

/// Without the harness a span is nothing at all, so the engine's spans
/// cost nothing where no profile is read.
#[cfg(not(any(test, feature = "performance-harness")))]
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
pub(crate) mod partial_damage_prevention;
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
#[cfg(test)]
mod subgame_event_tests;
mod topology;
mod transition;
#[cfg(test)]
mod transition_tests;
mod turn_structure;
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
pub(crate) use characteristic_effect_index::{
    CharacteristicEffectIndexCache, CharacteristicIndexDirtyReason,
};
pub(crate) use characteristics::copiable_values_for_object;
pub(crate) use characteristics::count_for_player;
pub(crate) use characteristics::static_zone_of;
pub(crate) use characteristics::values_to_copy;
pub(crate) use characteristics::vivid::colors_for_player as vivid_colors_for_player;
pub use characteristics::*;
pub(crate) use characteristics::{
    OtherFace, goaders, keep_both_faces, may_be_goaded, other_face_to_copy, token_has_two_faces,
    turn_over,
};
pub(crate) use characteristics::{independent_grant_instance_count, static_grant_instance_count};
pub(crate) use conditional_duration_effect_index::ConditionalDurationEffectIndexCache;
pub(crate) use content_validation::validate_card_like_content;
pub(crate) use content_validation::validate_characteristics;
pub(crate) use content_validation::validate_designations as validate_designation_content;
pub use content_validation::{StateContentError, validate_pinned_content};
pub(crate) use created_watcher_index::{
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
pub(crate) use event::journal::EventTransaction;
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
pub(crate) use planeswalker_damage::{
    DAMAGE_COUNTERS, DEFENSE_COUNTER, LOYALTY_COUNTER, reduce_loyalty,
};
pub use player_tally::PlayerTally;
pub use proposal::*;
pub(crate) use proposal_effect_index::ProposalEffectIndexCache;
pub use region::*;
pub use region_configuration::*;
pub use rules_history::*;
pub(crate) use static_contribution_source_index::{
    StaticContributionSourceIndexCache, StaticContributionSourceScope,
};
pub use topology::*;
pub use transition::*;
pub use turn_structure::*;
pub use validate::*;
pub use value::*;
mod attacking_copy;
pub use attacking_copy::AttackingCopyInstruction;

mod turn_usage;
pub(crate) use turn_usage::TurnUsageKind;
