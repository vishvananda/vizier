mod action_preview;
#[cfg(test)]
mod amplify_tests;
mod analysis_abilities;
mod analysis_action;
mod analysis_combat;
mod analysis_decks;
mod analysis_facts;
mod analysis_hypothesis;
mod analysis_opening;
mod analysis_search;
mod variable_domain;
pub use analysis_search::{
    SimulationSearchRequest, decode_decision_search_response, decode_simulation_search_request,
    decode_simulation_search_response, encode_decision_search_response,
    encode_simulation_search_request, encode_simulation_search_response,
};
mod analysis_simulation;
pub use analysis_combat::{
    MAXIMUM_ANALYSIS_OBSERVATION_BYTES, MAXIMUM_ANALYSIS_QUERY_BYTES, decode_combat_observation,
    decode_combat_query, encode_combat_observation, encode_combat_query,
    encode_combat_query_result,
};
pub use analysis_decks::{
    SimulationDeclaredPrior, decode_simulation_decklists, decode_simulation_prior,
    encode_simulation_decklists, encode_simulation_prior,
};
pub use analysis_hypothesis::{decode_simulation_hypothesis, encode_simulation_hypothesis};
pub use analysis_simulation::{decode_simulation_observation, encode_simulation_observation};
mod analysis_observation;
pub use analysis_observation::encode_analysis_observation;
#[cfg(test)]
mod celebration_tests;
mod checkpoint;
mod checkpoint_error;
mod client_history;
mod client_projection;
mod client_projection_actions;
mod history_move;
#[cfg(test)]
mod mayhem_history_tests;
mod trigger_order;
#[cfg(test)]
mod valiant_tests;
pub use trigger_order::{decode_trigger_order_selection, encode_trigger_order_selection};
mod client_projection_mode;
mod client_projection_object_choice;
mod client_projection_text_word;
mod client_proliferate;
mod client_replacement_projection;
mod client_rules_text_projection;
use checkpoint::venture::client as client_venture;
mod day_night;
mod decision_value;
mod domain_codec;
#[cfg(test)]
mod forecast_tests;
use checkpoint::venture::dungeon;
pub use decision_value::{decode_value_selection, encode_value_selection};
mod bidding;
mod bounded_draws;
mod effect;
mod evaluation;
mod evaluation_group;
mod evaluation_value;
mod library_piles;
pub use evaluation::{decode_evaluation_continuation, encode_evaluation_continuation};
mod event;
mod execution;
mod gift;
mod knowledge;
mod recipient_checkpoint;
pub use recipient_checkpoint::{
    MAXIMUM_RECIPIENT_CHECKPOINT_BYTES, RECIPIENT_CHECKPOINT_ENVELOPE_VERSION,
    RECIPIENT_RIGHTS_CODEC_VERSION, RecipientCapabilities, RecipientCheckpointCodecError,
    RecipientFamily, decode_recipient_checkpoint, encode_recipient_checkpoint,
};
mod recipient_graph;
mod recipient_payment;
mod recipient_search;
pub use recipient_payment::{
    decode_recipient_action, decode_recipient_payment_report, encode_recipient_action,
    encode_recipient_payment_report,
};
pub use recipient_search::{
    MAXIMUM_RECIPIENT_SEARCH_PREFIX, MAXIMUM_RECIPIENT_SEARCH_REQUEST_BYTES,
    RECIPIENT_SEARCH_REQUEST_VERSION, RecipientSearchRequest, decode_recipient_search_request,
    encode_recipient_search_request,
};
mod recipient_graph_ids;
#[cfg(test)]
mod recipient_test_games;
pub use recipient_graph::{
    MAXIMUM_RECIPIENT_GRAPH_BYTES, RECIPIENT_GRAPH_CODEC_VERSION, decode_reference_graph,
    encode_reference_graph,
};
#[cfg(test)]
mod infusion_tests;
mod recipient_history;
mod recipient_knowledge;
#[cfg(test)]
mod revolt_tests;
pub use recipient_history::{
    MAXIMUM_RECIPIENT_HISTORY_BYTES, RECIPIENT_HISTORY_CODEC_VERSION, RecipientHistoryCodecError,
    apply_recipient_history_batch, decode_recipient_history_checkpoint,
    encode_recipient_history_batch, encode_recipient_history_checkpoint,
};
pub use recipient_knowledge::{
    MAXIMUM_RECIPIENT_KNOWLEDGE_BYTES, RECIPIENT_KNOWLEDGE_CODEC_VERSION,
    RecipientKnowledgeCodecError, decode_recipient_knowledge, encode_recipient_knowledge,
};
mod blitz_cost;
mod casualty_payment;
#[cfg(test)]
mod collect_evidence_tests;
mod dash_cost;
#[cfg(test)]
mod dash_tests;
mod emerge_cost;
mod freerunning_cost;
mod mana_requirement_kind;
mod object;
mod offspring_cost;
#[cfg(test)]
mod phyrexian_payment_tests;
mod player_view;
mod prowl_cost;
mod second_kicker;
mod spectacle_cost;
mod surge_cost;
mod warp_cost;
mod web_slinging;
pub use player_view::{
    DecodedPlayerViewHistory, MAXIMUM_PLAYER_VIEW_BYTES, PLAYER_VIEW_SCHEMA_VERSION,
    PRESENTED_PLAYER_VIEW_SCHEMA_VERSION, PlayerViewCodecError, PlayerViewPresentation,
    ViewCardPrinting, ViewParticipantPresentation, decode_player_view,
    decode_player_view_with_history, decode_presented_player_view,
    decode_presented_player_view_history_input, decode_presented_player_view_with_history,
    encode_player_view, encode_presented_player_view,
};
mod attack_defenders;
mod projection;
mod record;
mod replicate;
mod speed;
mod state;
#[cfg(test)]
mod state_tests;
mod topology;
#[cfg(test)]
mod variant_coverage;

#[cfg(test)]
mod checkpoint_damage {
    mod tests {
        use vizier_core::ObjectId;
        use vizier_magic::state::EffectId;

        use super::super::checkpoint::damage::{
            decode_damage_interception, encode_damage_interception,
        };
        use crate::DamageInterception;

        #[test]
        fn object_scoped_damage_interception_round_trips() {
            for value in [
                DamageInterception::EffectForObject {
                    effect: EffectId::from_parts(7, 3),
                    object: ObjectId::from_parts(11, 5),
                },
                DamageInterception::DeclineForObject {
                    effect: EffectId::from_parts(13, 2),
                    object: ObjectId::from_parts(17, 9),
                },
            ] {
                assert_eq!(
                    decode_damage_interception(encode_damage_interception(value)),
                    Ok(value)
                );
            }
        }
    }
}

use std::fmt;

pub use checkpoint::{
    EncodedPendingDecision, decode_checkpoint_bytes, decode_stored_command,
    encode_checkpoint_bytes, encode_compacted_checkpoint_bytes, encode_pending_decision,
    encode_stored_command,
};
pub(crate) use domain_codec::*;
pub(crate) use effect::*;
pub(crate) use event::{
    decode_batch, decode_command_origin, decode_event, encode_batch, encode_command_origin,
    encode_event,
};
pub use event::{
    decode_committed_batch, decode_replay_bytes, encode_committed_batch, encode_replay_bytes,
};
pub use execution::encode_boundary as encode_boundary_stage;
pub(crate) use execution::*;
pub(crate) use knowledge::*;
pub(crate) use object::*;
pub use projection::*;
pub(crate) use record::*;
pub(crate) use state::{
    decode_header, decode_history_fact, decode_match_status, decode_rules_history, decode_state,
    encode_header, encode_history_fact, encode_match_status, encode_rules_history, encode_state,
};
pub use state::{decode_snapshot_bytes, encode_snapshot_bytes};
pub(crate) use topology::*;

/// Snapshot, replay and projection wire meaning.
///
/// Version 39 carries the legend-rule survivor choice as a suspended
/// state-based decision. A version-38 reader has no encoding for that pending
/// decision, so snapshots written here are not readable by it and no upcaster
/// is supplied; pinned engines keep their exact tuple.
// Version 41 retains every player's last turn start for continuous control.
// Older saved games continue on their pinned runtime; missing history is not
// reconstructed from private replay data or guessed during checkpoint import.
mod cast_timing;

pub const MTG_WIRE_SCHEMA_VERSION: u32 = 165;
pub const MTG_HASH_PROFILE: u32 = 17;
pub const MAXIMUM_CHECKPOINT_BYTES: usize = 16 * 1024 * 1024;
pub const MAXIMUM_REPLAY_BATCHES: usize = 1_000_000;
pub const MAXIMUM_COLLECTION_ITEMS: usize = 1_000_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WireErrorKind {
    ActorMismatch,
    CollectionTooLarge,
    CommitmentMismatch,
    DuplicateKey,
    EmptyCollection,
    FutureRevision,
    HashMismatch,
    HeaderMismatch,
    InFlightState,
    InFlightOutcomeMismatch,
    InvalidActor,
    InvalidArena,
    InvalidBatchEnvelope,
    InvalidBoundaryWork,
    InvalidBits,
    InvalidContentReference,
    InvalidCommandOrigin,
    InvalidCursor,
    InvalidDecision,
    InvalidDomain,
    InvalidEnum,
    InvalidHash,
    InvalidId,
    InvalidInFlight,
    InvalidKey,
    InvalidOfferParameters,
    InvalidSuspendedCount,
    InvalidTarget,
    MalformedProtobuf,
    MatchMismatch,
    MessageTooLarge,
    MissingField,
    MissingInFlightCommand,
    MissingOfferSource,
    OrphanedSuspendedOutcome,
    OutOfRange,
    PrivateCommand,
    ReplayMismatch,
    StaleOffer,
    UnissuedHandle,
    UnknownEnum,
    UnknownHandle,
    UnknownTag,
    UnsupportedAction,
    UnsupportedDecision,
    UnsupportedTarget,
    UnsupportedVersion,
}

impl WireErrorKind {
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::ActorMismatch => "actor_mismatch",
            Self::CollectionTooLarge => "collection_too_large",
            Self::CommitmentMismatch => "commitment_mismatch",
            Self::DuplicateKey => "duplicate_key",
            Self::EmptyCollection => "empty_collection",
            Self::FutureRevision => "future_revision",
            Self::HashMismatch => "hash_mismatch",
            Self::HeaderMismatch => "header_mismatch",
            Self::InFlightState => "in_flight_state",
            Self::InFlightOutcomeMismatch => "in_flight_outcome_mismatch",
            Self::InvalidActor => "invalid_actor",
            Self::InvalidArena => "invalid_arena",
            Self::InvalidBatchEnvelope => "invalid_batch_envelope",
            Self::InvalidBoundaryWork => "invalid_boundary_work",
            Self::InvalidBits => "invalid_bits",
            Self::InvalidContentReference => "invalid_content_reference",
            Self::InvalidCommandOrigin => "invalid_command_origin",
            Self::InvalidCursor => "invalid_cursor",
            Self::InvalidDecision => "invalid_decision",
            Self::InvalidDomain => "invalid_domain",
            Self::InvalidEnum => "invalid_enum",
            Self::InvalidHash => "invalid_hash",
            Self::InvalidId => "invalid_id",
            Self::InvalidInFlight => "invalid_in_flight",
            Self::InvalidKey => "invalid_key",
            Self::InvalidOfferParameters => "invalid_offer_parameters",
            Self::InvalidSuspendedCount => "invalid_suspended_count",
            Self::InvalidTarget => "invalid_target",
            Self::MalformedProtobuf => "malformed_protobuf",
            Self::MatchMismatch => "match_mismatch",
            Self::MessageTooLarge => "message_too_large",
            Self::MissingField => "missing_field",
            Self::MissingInFlightCommand => "missing_in_flight_command",
            Self::MissingOfferSource => "missing_offer_source",
            Self::OrphanedSuspendedOutcome => "orphaned_suspended_outcome",
            Self::OutOfRange => "out_of_range",
            Self::PrivateCommand => "private_command",
            Self::ReplayMismatch => "replay_mismatch",
            Self::StaleOffer => "stale_offer",
            Self::UnissuedHandle => "unissued_handle",
            Self::UnknownEnum => "unknown_enum",
            Self::UnknownHandle => "unknown_handle",
            Self::UnknownTag => "unknown_tag",
            Self::UnsupportedAction => "unsupported_action",
            Self::UnsupportedDecision => "unsupported_decision",
            Self::UnsupportedTarget => "unsupported_target",
            Self::UnsupportedVersion => "unsupported_version",
        }
    }
}

impl fmt::Display for WireErrorKind {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.code())
    }
}

impl std::error::Error for WireErrorKind {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WireError {
    pub kind: WireErrorKind,
    pub field: &'static str,
}

impl WireError {
    pub(crate) const fn new(kind: WireErrorKind, field: &'static str) -> Self {
        Self { kind, field }
    }

    #[must_use]
    pub const fn code(&self) -> &'static str {
        self.kind.code()
    }
}

impl fmt::Display for WireError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}: {}", self.kind, self.field)
    }
}

impl std::error::Error for WireError {}

pub(crate) fn required<T>(value: Option<T>, field: &'static str) -> Result<T, WireError> {
    value.ok_or_else(|| WireError::new(WireErrorKind::MissingField, field))
}

/// The budget of a mode choice and the weight of each of its `modes` modes.
/// Both are absent for every other choice.
fn decode_mode_budget(
    total: Option<u32>,
    weights: Vec<u32>,
    modes: usize,
) -> Result<Option<crate::WeightBudget>, WireError> {
    match total {
        None if weights.is_empty() => Ok(None),
        Some(total) if weights.len() == modes && !weights.contains(&0) => {
            Ok(Some(crate::WeightBudget { total, weights }))
        }
        None | Some(_) => Err(WireError::new(WireErrorKind::OutOfRange, "mode_budget")),
    }
}

pub(crate) fn bounded(len: usize, field: &'static str) -> Result<(), WireError> {
    if len > MAXIMUM_COLLECTION_ITEMS {
        Err(WireError::new(WireErrorKind::CollectionTooLarge, field))
    } else {
        Ok(())
    }
}

mod target_relation_rule;
mod voting;

/// The happening of a wire number. An unknown number is refused.
fn decode_happening(code: u32) -> Result<vizier_magic::state::Happening, WireError> {
    vizier_magic::state::Happening::from_code(code)
        .ok_or_else(|| WireError::new(WireErrorKind::InvalidEnum, "history.happened.happening"))
}
