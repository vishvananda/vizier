use super::speed;
use std::collections::VecDeque;

use prost::Message;
use vizier_core::{ActorId, ClientCommandId, EventSeq, MatchId, RngDraw, StateRevision};
use vizier_protocol::vizier::{core::v1 as core, mtg::v2 as wire};

#[cfg(test)]
use super::game_id;
use super::{
    MAXIMUM_CHECKPOINT_BYTES, MAXIMUM_REPLAY_BATCHES, WireError, bounded, decode_choices,
    decode_combat, decode_component_id, decode_component_owner, decode_copy_state,
    decode_counter_kind_id, decode_damage, decode_effect, decode_entity, decode_execution,
    decode_face, decode_flow_status, decode_game_id, decode_hash, decode_header, decode_lki,
    decode_location, decode_mana, decode_match_status, decode_object, decode_object_grant,
    decode_object_id, decode_participation, decode_pending_trigger, decode_permanent,
    decode_player, decode_priority, decode_provenance, decode_record, decode_record_id,
    decode_reference, decode_region_id, decode_relation, decode_rng_algorithm, decode_scheduler,
    decode_state, decode_team_id, decode_team_participation, decode_turn, decode_turn_usage,
    decode_visibility_scope, encode_choices, encode_combat, encode_component_id,
    encode_component_owner, encode_copy_state, encode_counter_kind_id, encode_damage,
    encode_designation, encode_effect, encode_entity, encode_execution, encode_face,
    encode_flow_status, encode_game_id, encode_hash, encode_header, encode_lki, encode_location,
    encode_mana, encode_match_status, encode_object, encode_object_grant, encode_object_id,
    encode_participation, encode_pending_trigger, encode_permanent, encode_player, encode_priority,
    encode_provenance, encode_record, encode_record_id, encode_reference, encode_region_id,
    encode_relation, encode_rng_algorithm, encode_scheduler, encode_state, encode_team_id,
    encode_team_participation, encode_turn, encode_turn_usage, encode_visibility_scope, required,
};
use crate::CommandOrigin;
use crate::state::{
    CommittedBatch, CommittedEvent, CommittedResult, DamageEvent, DamageRecipient,
    DamageSourceAssignment, DiscardCause, LibraryEdge, LibraryPlacementEvidence,
    LibraryPlacementOrder, MagicEventKind, MagicState, RandomOutcomeEvent, RecordTransition,
    RegionPlacement, RegionRandomSelectionEvent, RegionReorderEvent, RegionShuffleEvent,
    RelationTransition, ZoneChangeBatch, ZoneMoveReason, ZonePosition, ZoneSuccessor,
    ZoneTransition,
};

#[path = "event_collect_evidence.rs"]
mod collect_evidence;
#[path = "event_decode.rs"]
mod decode;
#[path = "event_encode.rs"]
mod encode;

#[path = "event_library_placement.rs"]
pub(super) mod library_placement;

pub(crate) use decode::decode_event_kind;
pub(crate) use decode::decode_region_random_selection;
pub(crate) use decode::{decode_damage_event, decode_zone_batch, encode_zone_batch};
pub(crate) use decode::{decode_placement, encode_placement};
pub(crate) use encode::encode_damage_event;
pub(crate) use encode::encode_event_kind;
pub(crate) use encode::encode_region_random_selection;

#[must_use]
pub fn encode_replay_bytes(initial_state: &MagicState, batches: &[CommittedBatch]) -> Vec<u8> {
    let final_revision = batches
        .last()
        .map_or(initial_state.revision(), |batch| batch.revision);
    let final_next_event = batches
        .last()
        .and_then(|batch| batch.events.last())
        .and_then(|event| event.sequence.0.checked_add(1))
        .map_or(initial_state.next_event(), EventSeq);
    let final_event_chain_hash = batches.last().map_or_else(
        || initial_state.event_chain_hash(),
        |batch| batch.event_chain_hash,
    );
    let final_state_hash = batches
        .last()
        .map_or_else(|| initial_state.canonical_hash(), |batch| batch.state_hash);
    wire::ReplayLog {
        header: Some(encode_header(initial_state.header())),
        initial_state: Some(encode_state(initial_state)),
        batches: batches.iter().map(encode_batch).collect(),
        footer: Some(wire::ReplayFooter {
            revision: Some(core::StateRevision {
                value: final_revision.0,
            }),
            next_event: Some(core::EventSeq {
                value: final_next_event.0,
            }),
            event_chain_hash: Some(encode_hash(final_event_chain_hash)),
            state_hash: Some(encode_hash(final_state_hash)),
        }),
    }
    .encode_to_vec()
}

/// Converts one authoritative batch to its private host and replay message.
#[must_use]
pub fn encode_committed_batch(value: &CommittedBatch) -> wire::CommittedBatch {
    encode_batch(value)
}

/// Decodes one private host-journal batch for validated semantic replay.
///
/// The production reducer validates revision, event, and hash continuity when
/// the decoded batch is applied. This adapter validates the complete wire
/// shape and match identity before it reaches that reducer.
///
/// # Errors
///
/// Returns an error for a malformed domain value or mismatched match identity.
#[doc(hidden)]
pub fn decode_committed_batch(
    value: wire::CommittedBatch,
    match_id: MatchId,
) -> Result<CommittedBatch, WireError> {
    decode_batch(value, match_id)
}

/// Decodes a bounded semantic replay log and validates every required field.
///
/// # Errors
///
/// Returns an error for oversized input, malformed Protobuf, an unsupported
/// version, missing semantic variants, invalid domain values, incompatible
/// content, or disagreement at any replay boundary.
pub fn decode_replay_bytes(
    bytes: &[u8],
    pack: &crate::CardPack,
) -> Result<(MagicState, Vec<CommittedBatch>), WireError> {
    if bytes.len() > MAXIMUM_CHECKPOINT_BYTES {
        return Err(WireError::new(
            super::WireErrorKind::MessageTooLarge,
            "replay",
        ));
    }
    let value = wire::ReplayLog::decode(bytes)
        .map_err(|_| WireError::new(super::WireErrorKind::MalformedProtobuf, "replay"))?;
    if value.batches.len() > MAXIMUM_REPLAY_BATCHES {
        return Err(WireError::new(
            super::WireErrorKind::CollectionTooLarge,
            "replay.batches",
        ));
    }
    let header = decode_header(required(value.header, "replay.header")?)?;
    let initial_state = decode_state(required(value.initial_state, "replay.initial_state")?)?;
    if initial_state.header() != &header {
        return Err(WireError::new(
            super::WireErrorKind::HeaderMismatch,
            "replay.initial_state.header",
        ));
    }
    crate::state::validate_pinned_content(&initial_state, pack).map_err(|_| {
        WireError::new(
            super::WireErrorKind::InvalidContentReference,
            "replay.initial_state",
        )
    })?;
    let match_id = header.match_id;
    let batches = value
        .batches
        .into_iter()
        .map(|value| decode_batch(value, match_id))
        .collect::<Result<Vec<_>, _>>()?;
    let footer = required(value.footer, "replay.footer")?;
    let final_revision = StateRevision(required(footer.revision, "replay.footer.revision")?.value);
    let final_next_event = EventSeq(required(footer.next_event, "replay.footer.next_event")?.value);
    let final_event_chain_hash = decode_hash(
        required(footer.event_chain_hash, "replay.footer.event_chain_hash")?,
        "replay.footer.event_chain_hash",
    )?;
    let final_state_hash = decode_hash(
        required(footer.state_hash, "replay.footer.state_hash")?,
        "replay.footer.state_hash",
    )?;
    let final_state =
        crate::MagicEngine::production_replay_with_pack(initial_state.clone(), &batches, pack)
            .map_err(|_| WireError::new(super::WireErrorKind::ReplayMismatch, "replay.batches"))?;
    if final_state.revision() != final_revision
        || final_state.next_event() != final_next_event
        || final_state.event_chain_hash() != final_event_chain_hash
        || final_state.canonical_hash() != final_state_hash
    {
        return Err(WireError::new(
            super::WireErrorKind::ReplayMismatch,
            "replay.footer",
        ));
    }
    Ok((initial_state, batches))
}

pub(crate) fn encode_batch(value: &CommittedBatch) -> wire::CommittedBatch {
    let CommittedBatch {
        command,
        actor,
        origin,
        base_revision,
        revision,
        first_event,
        events,
        result,
        event_chain_hash,
        state_hash,
    } = value;
    wire::CommittedBatch {
        command: Some(core::ClientCommandId { value: command.0 }),
        actor: Some(core::ActorId { value: actor.0 }),
        origin: Some(encode_command_origin(*origin)),
        base_revision: Some(core::StateRevision {
            value: base_revision.0,
        }),
        revision: Some(core::StateRevision { value: revision.0 }),
        events: events.iter().map(encode_event).collect(),
        first_event: Some(core::EventSeq {
            value: first_event.0,
        }),
        result: match result {
            CommittedResult::Applied => wire::CommittedResult::Applied.into(),
        },
        event_chain_hash: Some(encode_hash(*event_chain_hash)),
        state_hash: Some(encode_hash(*state_hash)),
    }
}

pub(crate) fn decode_batch(
    value: wire::CommittedBatch,
    match_id: MatchId,
) -> Result<CommittedBatch, WireError> {
    if value.events.is_empty() {
        return Err(WireError::new(
            super::WireErrorKind::EmptyCollection,
            "batch.events",
        ));
    }
    let result = match wire::CommittedResult::try_from(value.result) {
        Ok(wire::CommittedResult::Applied) => CommittedResult::Applied,
        Ok(wire::CommittedResult::Unspecified) | Err(_) => {
            return Err(WireError::new(
                super::WireErrorKind::UnknownEnum,
                "batch.result",
            ));
        }
    };
    let batch = CommittedBatch {
        command: ClientCommandId(required(value.command, "batch.command")?.value),
        actor: ActorId(required(value.actor, "batch.actor")?.value),
        origin: decode_command_origin(required(value.origin, "batch.origin")?)?,
        base_revision: StateRevision(required(value.base_revision, "batch.base_revision")?.value),
        revision: StateRevision(required(value.revision, "batch.revision")?.value),
        first_event: EventSeq(required(value.first_event, "batch.first_event")?.value),
        events: value
            .events
            .into_iter()
            .map(|value| decode_event(value, match_id))
            .collect::<Result<_, _>>()?,
        result,
        event_chain_hash: decode_hash(
            required(value.event_chain_hash, "batch.event_chain_hash")?,
            "batch.event_chain_hash",
        )?,
        state_hash: decode_hash(
            required(value.state_hash, "batch.state_hash")?,
            "batch.state_hash",
        )?,
    };
    validate_batch_envelope(&batch)?;
    Ok(batch)
}

pub(crate) fn encode_command_origin(value: CommandOrigin) -> wire::CommandOrigin {
    use wire::command_origin::Kind;
    wire::CommandOrigin {
        kind: Some(match value {
            CommandOrigin::Player => Kind::Player(wire::PlayerCommandOrigin {}),
            CommandOrigin::System => Kind::System(wire::SystemCommandOrigin {}),
            CommandOrigin::PriorityPolicy {
                profile_revision,
                yield_id,
            } => Kind::PriorityPolicy(wire::PriorityPolicyCommandOrigin {
                profile_revision,
                yield_id,
            }),
        }),
    }
}

pub(crate) fn decode_command_origin(
    value: wire::CommandOrigin,
) -> Result<CommandOrigin, WireError> {
    use wire::command_origin::Kind;
    match required(value.kind, "command_origin.kind")? {
        Kind::Player(_) => Ok(CommandOrigin::Player),
        Kind::System(_) => Ok(CommandOrigin::System),
        Kind::PriorityPolicy(value) if value.profile_revision > 0 && value.yield_id != Some(0) => {
            Ok(CommandOrigin::PriorityPolicy {
                profile_revision: value.profile_revision,
                yield_id: value.yield_id,
            })
        }
        Kind::PriorityPolicy(_) => Err(WireError::new(
            super::WireErrorKind::InvalidCommandOrigin,
            "command_origin.priority_policy",
        )),
    }
}

fn validate_batch_envelope(value: &CommittedBatch) -> Result<(), WireError> {
    let first = value
        .events
        .first()
        .ok_or_else(|| WireError::new(super::WireErrorKind::EmptyCollection, "batch.events"))?;
    let contiguous = value.events.windows(2).all(|events| {
        events[0].sequence.0.checked_add(1).map(EventSeq) == Some(events[1].sequence)
    });
    let same_transaction = value
        .events
        .iter()
        .all(|event| event.provenance.transaction == first.provenance.transaction);
    let linked = first.provenance.parent.is_none()
        && value.events.windows(2).all(|events| {
            events[1].provenance.parent == Some(events[0].sequence)
                && events[1].provenance.cause == crate::state::CauseRef::Event(events[0].sequence)
        });
    if value.command.0 == 0
        || value.actor.0 == 0
        || value.base_revision.0.checked_add(1).map(StateRevision) != Some(value.revision)
        || value.first_event != first.sequence
        || first.provenance.cause != crate::state::CauseRef::Command(value.command)
        || !contiguous
        || !same_transaction
        || !linked
    {
        return Err(WireError::new(
            super::WireErrorKind::InvalidBatchEnvelope,
            "batch",
        ));
    }
    Ok(())
}

pub(crate) fn encode_event(value: &CommittedEvent) -> wire::CommittedEvent {
    let CommittedEvent {
        sequence,
        provenance,
        visibility,
        kind,
    } = value;
    wire::CommittedEvent {
        sequence: Some(core::EventSeq { value: sequence.0 }),
        provenance: Some(encode_provenance(provenance)),
        visibility: Some(encode_visibility_scope(visibility)),
        kind: Some(encode_event_kind(kind)),
    }
}

pub(crate) fn decode_event(
    value: wire::CommittedEvent,
    match_id: MatchId,
) -> Result<CommittedEvent, WireError> {
    Ok(CommittedEvent {
        sequence: EventSeq(required(value.sequence, "event.sequence")?.value),
        provenance: decode_provenance(required(value.provenance, "event.provenance")?)?,
        visibility: decode_visibility_scope(required(value.visibility, "event.visibility")?)?,
        kind: decode_event_kind(required(value.kind, "event.kind")?, match_id)?,
    })
}

#[cfg(test)]
#[path = "event_exploit_tests.rs"]
mod exploit_tests;

#[cfg(test)]
#[path = "event_tests.rs"]
mod tests;
