use std::collections::BTreeMap;

use prost::Message;
use vizier_core::{
    ArenaSlotSnapshot, DenseArena, EventSeq, GenerationalArena, GenerationalArenaSnapshot, MatchId,
    StateRevision, ValidateDomain,
};
use vizier_protocol::vizier::{core::v1 as core, mtg::v2 as wire};

use super::{
    MAXIMUM_CHECKPOINT_BYTES, WireError, bounded, decode_authority, decode_component,
    decode_continuation_id, decode_designation, decode_effect, decode_end_reason, decode_entity,
    decode_execution, decode_flow, decode_game_id, decode_hash, decode_knowledge, decode_lki,
    decode_object, decode_outcome, decode_owner_binding, decode_player, decode_player_state,
    decode_record, decode_record_schema, decode_region, decode_relation, decode_rng,
    decode_rng_algorithm, decode_scheduler, decode_seat_id, decode_team, decode_team_id,
    decode_transaction_id, encode_authority, encode_component, encode_continuation_id,
    encode_designation, encode_effect, encode_end_reason, encode_entity, encode_execution,
    encode_flow, encode_game_id, encode_hash, encode_knowledge, encode_lki, encode_object,
    encode_outcome, encode_owner_binding, encode_player, encode_player_state, encode_record,
    encode_record_schema, encode_region, encode_relation, encode_rng, encode_rng_algorithm,
    encode_scheduler, encode_seat_id, encode_team, encode_team_id, encode_transaction_id, required,
};
use crate::state::{
    CodecVersion, ExecutionState, FlowStatus, GameInstanceState, GameInstanceStatus,
    KnowledgeState, MTG_EVENT_CODEC_VERSION, MTG_STATE_CODEC_VERSION, MTG_STATE_HASH_PROFILE,
    MagicState, MagicStateRecord, MatchHeader, MatchStatus, ParticipantState, SeatState,
    SuspendedParent, Timestamp,
};

#[path = "state_game_history.rs"]
mod game_history;
#[path = "state_rules_history.rs"]
pub(super) mod rules_history;
pub(crate) use rules_history::{
    decode_fact as decode_history_fact, decode_rules_history, encode_fact as encode_history_fact,
    encode_rules_history,
};

/// Encodes a bounded, typed authoritative Protobuf snapshot.
#[must_use]
pub fn encode_snapshot_bytes(value: &MagicState) -> Vec<u8> {
    encode_state(value).encode_to_vec()
}

/// Decodes and validates a private authoritative Protobuf snapshot.
///
/// # Errors
///
/// Returns an error for oversized or malformed input, an unsupported schema,
/// invalid domain data, or a canonical hash mismatch.
pub fn decode_snapshot_bytes(
    bytes: &[u8],
    pack: &crate::CardPack,
) -> Result<MagicState, WireError> {
    let state = decode_snapshot_bytes_unchecked(bytes)?;
    crate::state::validate_pinned_content(&state, pack).map_err(|_| {
        WireError::new(
            super::WireErrorKind::InvalidContentReference,
            "snapshot.state",
        )
    })?;
    Ok(state)
}

pub(super) fn decode_snapshot_bytes_unchecked(bytes: &[u8]) -> Result<MagicState, WireError> {
    if bytes.len() > MAXIMUM_CHECKPOINT_BYTES {
        return Err(WireError::new(
            super::WireErrorKind::MessageTooLarge,
            "snapshot",
        ));
    }
    let value = wire::MagicStateSnapshot::decode(bytes)
        .map_err(|_| WireError::new(super::WireErrorKind::MalformedProtobuf, "snapshot"))?;
    decode_state(value)
}

pub(crate) fn encode_state(value: &MagicState) -> wire::MagicStateSnapshot {
    let state_hash = value.canonical_hash();
    let record = value.serialization_record();
    // Entities live in game runtimes; these views flatten them through the directories.
    let objects = record.objects().snapshot();
    let effects = record.effects().snapshot();
    let relations = record.relations().snapshot();
    let records = record.records().values().map(encode_record).collect();
    // Exhaustive on purpose: extending the state record requires a wire decision.
    let MagicStateRecord {
        header,
        participants,
        // Duplicates the header's root game; decode rebuilds it from there.
        root_game: _,
        instances,
        components,
        owner_bindings,
        // The entity and record views above encode every directory entry.
        object_directory: _,
        effect_directory: _,
        relation_directory: _,
        last_known,
        record_schemas,
        record_directory: _,
        scheduler,
        revision,
        next_event,
        next_transaction,
        next_timestamp,
        next_trigger,
        rng,
        event_chain_hash,
        status,
    } = record;
    wire::MagicStateSnapshot {
        header: Some(encode_header(&header)),
        participants: Some(encode_participants(&participants)),
        instances: instances.values().map(encode_instance).collect(),
        retired_instances: instances
            .records()
            .values()
            .iter()
            .filter_map(|record| match record {
                crate::state::GameInstanceRecord::Retired(history) => {
                    Some(game_history::encode_history(history))
                }
                crate::state::GameInstanceRecord::Live(_) => None,
            })
            .collect(),
        components: components.values().iter().map(encode_component).collect(),
        owner_bindings: owner_bindings
            .values()
            .iter()
            .map(encode_owner_binding)
            .collect(),
        object_slots: objects.slots.into_iter().map(encode_object_slot).collect(),
        object_free: objects.free,
        effect_slots: effects.slots.into_iter().map(encode_effect_slot).collect(),
        effect_free: effects.free,
        relation_slots: relations
            .slots
            .into_iter()
            .map(encode_relation_slot)
            .collect(),
        relation_free: relations.free,
        last_known: last_known.values().iter().map(encode_lki).collect(),
        record_schemas: record_schemas.values().map(encode_record_schema).collect(),
        records,
        scheduler: Some(encode_scheduler(&scheduler)),
        revision: Some(core::StateRevision { value: revision.0 }),
        next_event: Some(core::EventSeq {
            value: next_event.0,
        }),
        next_transaction: Some(encode_transaction_id(next_transaction)),
        next_timestamp: next_timestamp.0,
        next_trigger: Some(super::encode_trigger_id(next_trigger)),
        rng: Some(encode_rng(rng)),
        event_chain_hash: Some(encode_hash(event_chain_hash)),
        status: Some(encode_match_status(&status)),
        state_hash: Some(encode_hash(state_hash)),
    }
}

pub(crate) fn decode_state(mut value: wire::MagicStateSnapshot) -> Result<MagicState, WireError> {
    check_state_bounds(&value)?;
    let header = decode_header(required(value.header, "snapshot.header")?)?;
    let match_id = header.match_id;
    let participants = decode_participants(required(value.participants, "snapshot.participants")?)?;
    let expected_hash = decode_hash(
        required(value.state_hash, "snapshot.state_hash")?,
        "state_hash",
    )?;
    let mut record_schemas = BTreeMap::new();
    for schema in std::mem::take(&mut value.record_schemas) {
        let schema = decode_record_schema(schema)?;
        if record_schemas.insert(schema.id, schema).is_some() {
            return Err(WireError::new(
                super::WireErrorKind::DuplicateKey,
                "record_schemas",
            ));
        }
    }
    let mut instances =
        game_history::decode_instances(value.instances, value.retired_instances, match_id)?;
    let relation_directory = instances
        .load_relations(GenerationalArenaSnapshot {
            slots: value
                .relation_slots
                .into_iter()
                .map(decode_relation_slot)
                .collect::<Result<_, _>>()?,
            free: value.relation_free,
        })
        .map_err(|_| WireError::new(super::WireErrorKind::InvalidArena, "relations"))?;
    let effect_directory = instances
        .load_effects(GenerationalArenaSnapshot {
            slots: value
                .effect_slots
                .into_iter()
                .map(decode_effect_slot)
                .collect::<Result<_, _>>()?,
            free: value.effect_free,
        })
        .map_err(|_| WireError::new(super::WireErrorKind::InvalidArena, "effects"))?;
    let object_directory = instances
        .load_objects(GenerationalArenaSnapshot {
            slots: value
                .object_slots
                .into_iter()
                .map(decode_object_slot)
                .collect::<Result<_, _>>()?,
            free: value.object_free,
        })
        .map_err(|_| WireError::new(super::WireErrorKind::InvalidArena, "objects"))?;
    let record_directory = instances
        .load_records(
            value
                .records
                .into_iter()
                .map(decode_record)
                .collect::<Result<_, _>>()?,
        )
        .map_err(|_| WireError::new(super::WireErrorKind::InvalidArena, "records"))?;
    let state = MagicState::from_serialization_record(MagicStateRecord {
        root_game: header.root_game,
        header,
        participants,
        instances,
        components: dense(
            value
                .components
                .into_iter()
                .map(decode_component)
                .collect::<Result<_, _>>()?,
            "components",
        )?,
        owner_bindings: dense(
            value
                .owner_bindings
                .into_iter()
                .map(decode_owner_binding)
                .collect::<Result<_, _>>()?,
            "owner_bindings",
        )?,
        object_directory,
        effect_directory,
        relation_directory,
        last_known: dense(
            value
                .last_known
                .into_iter()
                .map(decode_lki)
                .collect::<Result<_, _>>()?,
            "last_known",
        )?,
        record_schemas,
        record_directory,
        scheduler: decode_scheduler(required(value.scheduler, "snapshot.scheduler")?)?,
        revision: StateRevision(required(value.revision, "snapshot.revision")?.value),
        next_event: EventSeq(required(value.next_event, "snapshot.next_event")?.value),
        next_transaction: decode_transaction_id(
            value.next_transaction,
            "snapshot.next_transaction",
        )?,
        next_timestamp: Timestamp(value.next_timestamp),
        next_trigger: super::decode_trigger_id(value.next_trigger, "snapshot.next_trigger")?,
        rng: decode_rng(required(value.rng, "snapshot.rng")?, match_id)?,
        event_chain_hash: decode_hash(
            required(value.event_chain_hash, "snapshot.event_chain_hash")?,
            "event_chain_hash",
        )?,
        status: decode_match_status(required(value.status, "snapshot.status")?)?,
    });
    if !committed_boundary(&state) {
        return Err(WireError::new(
            super::WireErrorKind::InFlightState,
            "snapshot.instances",
        ));
    }
    state
        .validate()
        .map_err(|_| WireError::new(super::WireErrorKind::InvalidDomain, "snapshot.state"))?;
    if state.canonical_hash() != expected_hash {
        return Err(WireError::new(
            super::WireErrorKind::HashMismatch,
            "snapshot.state_hash",
        ));
    }
    Ok(state)
}

fn committed_boundary(state: &MagicState) -> bool {
    state
        .serialization_record()
        .instances
        .values()
        .all(|instance| {
            matches!(
                instance.execution,
                ExecutionState::Ready
                    | ExecutionState::Faulted { .. }
                    | ExecutionState::SuspendedBySubgame { .. }
            ) && instance
                .flows
                .iter()
                .all(|(_, flow)| !matches!(flow.status, FlowStatus::AwaitingDecision { .. }))
        })
}

pub(crate) fn encode_header(value: &MatchHeader) -> wire::MatchHeader {
    let MatchHeader {
        match_id,
        root_game,
        engine_build,
        ruleset_hash,
        cardpack_hash,
        format_hash,
        extension_hashes,
        rng_algorithm,
        state_codec_version,
        event_codec_version,
        state_hash_profile,
    } = value;
    wire::MatchHeader {
        match_id: Some(core::MatchId {
            value: match_id.0.to_vec(),
        }),
        root_game: Some(encode_game_id(*root_game)),
        engine_build: Some(encode_hash(*engine_build)),
        ruleset_hash: Some(encode_hash(*ruleset_hash)),
        cardpack_hash: Some(encode_hash(*cardpack_hash)),
        format_hash: Some(encode_hash(*format_hash)),
        extension_hashes: extension_hashes.iter().copied().map(encode_hash).collect(),
        rng_algorithm: encode_rng_algorithm(*rng_algorithm),
        state_codec_version: state_codec_version.0,
        event_codec_version: event_codec_version.0,
        state_hash_profile: *state_hash_profile,
    }
}

pub(crate) fn decode_header(value: wire::MatchHeader) -> Result<MatchHeader, WireError> {
    bounded(value.extension_hashes.len(), "header.extension_hashes")?;
    let match_id = decode_header_match_id(required(value.match_id, "header.match_id")?)?;
    let header = MatchHeader {
        match_id,
        root_game: decode_game_id(value.root_game, "header.root_game")?,
        engine_build: decode_hash(
            required(value.engine_build, "header.engine_build")?,
            "header.engine_build",
        )?,
        ruleset_hash: decode_hash(
            required(value.ruleset_hash, "header.ruleset_hash")?,
            "header.ruleset_hash",
        )?,
        cardpack_hash: decode_hash(
            required(value.cardpack_hash, "header.cardpack_hash")?,
            "header.cardpack_hash",
        )?,
        format_hash: decode_hash(
            required(value.format_hash, "header.format_hash")?,
            "header.format_hash",
        )?,
        extension_hashes: value
            .extension_hashes
            .into_iter()
            .map(|hash| decode_hash(hash, "header.extension_hashes"))
            .collect::<Result<_, _>>()?,
        rng_algorithm: decode_rng_algorithm(value.rng_algorithm, "header.rng_algorithm")?,
        state_codec_version: CodecVersion(value.state_codec_version),
        event_codec_version: CodecVersion(value.event_codec_version),
        state_hash_profile: value.state_hash_profile,
    };
    if header.state_codec_version != MTG_STATE_CODEC_VERSION
        || header.event_codec_version != MTG_EVENT_CODEC_VERSION
        || header.state_hash_profile != MTG_STATE_HASH_PROFILE
    {
        return Err(WireError::new(
            super::WireErrorKind::UnsupportedVersion,
            "snapshot.header",
        ));
    }
    Ok(header)
}

fn decode_header_match_id(value: core::MatchId) -> Result<MatchId, WireError> {
    value
        .value
        .try_into()
        .map(MatchId)
        .map_err(|_| WireError::new(super::WireErrorKind::InvalidId, "header.match_id"))
}

pub(super) fn encode_participants(value: &ParticipantState) -> wire::ParticipantState {
    let ParticipantState { seats } = value;
    wire::ParticipantState {
        seats: seats
            .iter()
            .map(|SeatState { seat, player }| wire::SeatState {
                seat: Some(encode_seat_id(*seat)),
                player: Some(encode_player(*player)),
            })
            .collect(),
    }
}

pub(super) fn decode_participants(
    value: wire::ParticipantState,
) -> Result<ParticipantState, WireError> {
    bounded(value.seats.len(), "participants.seats")?;
    Ok(ParticipantState {
        seats: value
            .seats
            .into_iter()
            .map(|seat| {
                Ok(SeatState {
                    seat: decode_seat_id(seat.seat, "participants.seat.id")?,
                    player: decode_player(required(seat.player, "participants.seat.player")?),
                })
            })
            .collect::<Result<_, WireError>>()?,
    })
}

fn dense<K, T>(values: Vec<T>, field: &'static str) -> Result<DenseArena<K, T>, WireError> {
    DenseArena::from_values(values)
        .ok_or_else(|| WireError::new(super::WireErrorKind::CollectionTooLarge, field))
}

fn check_state_bounds(value: &wire::MagicStateSnapshot) -> Result<(), WireError> {
    bounded(
        value
            .instances
            .len()
            .saturating_add(value.retired_instances.len()),
        "all_instances",
    )?;
    for (len, field) in [
        (value.instances.len(), "instances"),
        (value.components.len(), "components"),
        (value.owner_bindings.len(), "owner_bindings"),
        (value.object_slots.len(), "objects"),
        (value.effect_slots.len(), "effects"),
        (value.relation_slots.len(), "relations"),
        (value.last_known.len(), "last_known"),
        (value.record_schemas.len(), "record_schemas"),
        (value.records.len(), "records"),
    ] {
        bounded(len, field)?;
    }
    Ok(())
}

fn encode_object_slot(value: ArenaSlotSnapshot<crate::state::ObjectState>) -> wire::ObjectSlot {
    match value {
        ArenaSlotSnapshot::Vacant { generation } => wire::ObjectSlot {
            generation,
            value: None,
        },
        ArenaSlotSnapshot::Occupied { generation, value } => wire::ObjectSlot {
            generation,
            value: Some(encode_object(&value)),
        },
    }
}
fn decode_object_slot(
    value: wire::ObjectSlot,
) -> Result<ArenaSlotSnapshot<crate::state::ObjectState>, WireError> {
    match value.value {
        Some(item) => Ok(ArenaSlotSnapshot::Occupied {
            generation: value.generation,
            value: decode_object(item)?,
        }),
        None => Ok(ArenaSlotSnapshot::Vacant {
            generation: value.generation,
        }),
    }
}
fn encode_effect_slot(value: ArenaSlotSnapshot<crate::state::EffectState>) -> wire::EffectSlot {
    match value {
        ArenaSlotSnapshot::Vacant { generation } => wire::EffectSlot {
            generation,
            value: None,
        },
        ArenaSlotSnapshot::Occupied { generation, value } => wire::EffectSlot {
            generation,
            value: Some(encode_effect(&value)),
        },
    }
}
fn decode_effect_slot(
    value: wire::EffectSlot,
) -> Result<ArenaSlotSnapshot<crate::state::EffectState>, WireError> {
    match value.value {
        Some(item) => Ok(ArenaSlotSnapshot::Occupied {
            generation: value.generation,
            value: decode_effect(item)?,
        }),
        None => Ok(ArenaSlotSnapshot::Vacant {
            generation: value.generation,
        }),
    }
}
fn encode_relation_slot(
    value: ArenaSlotSnapshot<crate::state::RelationState>,
) -> wire::RelationSlot {
    match value {
        ArenaSlotSnapshot::Vacant { generation } => wire::RelationSlot {
            generation,
            value: None,
        },
        ArenaSlotSnapshot::Occupied { generation, value } => wire::RelationSlot {
            generation,
            value: Some(encode_relation(&value)),
        },
    }
}
fn decode_relation_slot(
    value: wire::RelationSlot,
) -> Result<ArenaSlotSnapshot<crate::state::RelationState>, WireError> {
    match value.value {
        Some(item) => Ok(ArenaSlotSnapshot::Occupied {
            generation: value.generation,
            value: decode_relation(item)?,
        }),
        None => Ok(ArenaSlotSnapshot::Vacant {
            generation: value.generation,
        }),
    }
}

#[path = "state_commander.rs"]
mod commander;

pub(crate) fn encode_instance(value: &GameInstanceState) -> wire::GameInstanceState {
    let GameInstanceState {
        id,
        parent,
        status,
        players,
        teams,
        player_ring,
        team_ring,
        decision_authority,
        regions,
        flows,
        designations,
        day_night,
        dungeons,
        commander_history,
        knowledge,
        execution,
        rules_history,
    } = value;
    let flows = flows.snapshot();
    wire::GameInstanceState {
        id: Some(encode_game_id(*id)),
        parent: parent.as_ref().map(encode_parent),
        status: Some(encode_instance_status(status)),
        day_night: super::day_night::encode(*day_night),
        dungeons: super::dungeon::encode_entries(dungeons),
        commander_casts: commander::encode_casts(commander_history),
        commander_damage: commander::encode_damage(commander_history),
        players: players
            .iter()
            .map(|(key, value)| wire::PlayerEntry {
                key: Some(encode_player(*key)),
                value: Some(encode_player_state(value)),
            })
            .collect(),
        teams: teams
            .iter()
            .map(|(key, value)| wire::TeamEntry {
                key: Some(encode_team_id(*key)),
                value: Some(encode_team(value)),
            })
            .collect(),
        player_ring: player_ring.iter().copied().map(encode_player).collect(),
        team_ring: team_ring.iter().copied().map(encode_team_id).collect(),
        decision_authority: decision_authority
            .iter()
            .map(|(key, value)| wire::AuthorityEntry {
                key: Some(encode_player(*key)),
                value: Some(encode_authority(value)),
            })
            .collect(),
        regions: regions.values().iter().map(encode_region).collect(),
        flow_slots: flows.slots.into_iter().map(encode_flow_slot).collect(),
        flow_free: flows.free,
        designations: designations.iter().map(encode_designation).collect(),
        knowledge: knowledge
            .viewers
            .iter()
            .map(|(viewer, value)| encode_knowledge(*viewer, value))
            .collect(),
        execution: Some(encode_execution(execution)),
        rules_history: Some(encode_rules_history(rules_history)),
    }
}

pub(crate) fn decode_instance(
    value: wire::GameInstanceState,
    match_id: MatchId,
) -> Result<GameInstanceState, WireError> {
    if matches!(
        value
            .status
            .as_ref()
            .and_then(|status| status.kind.as_ref()),
        Some(wire::game_instance_status::Kind::Retired(_))
    ) {
        return Err(WireError::new(
            super::WireErrorKind::InvalidDomain,
            "instance.retired_live_state",
        ));
    }
    let mut players = BTreeMap::new();
    for entry in value.players {
        let key = decode_player(required(entry.key, "instance.player.key")?);
        let player = decode_player_state(required(entry.value, "instance.player.value")?)?;
        if players.insert(key, player).is_some() {
            return Err(WireError::new(
                super::WireErrorKind::DuplicateKey,
                "instance.players",
            ));
        }
    }
    let mut teams = BTreeMap::new();
    for entry in value.teams {
        let team = decode_team(required(entry.value, "instance.team.value")?)?;
        if teams
            .insert(decode_team_id(entry.key, "instance.team.key")?, team)
            .is_some()
        {
            return Err(WireError::new(
                super::WireErrorKind::DuplicateKey,
                "instance.teams",
            ));
        }
    }
    let mut decision_authority = BTreeMap::new();
    for entry in value.decision_authority {
        let key = decode_player(required(entry.key, "instance.authority.key")?);
        let authority = decode_authority(required(entry.value, "instance.authority.value")?)?;
        if decision_authority.insert(key, authority).is_some() {
            return Err(WireError::new(
                super::WireErrorKind::DuplicateKey,
                "instance.decision_authority",
            ));
        }
    }
    let mut viewers = BTreeMap::new();
    for value in value.knowledge {
        let (viewer, knowledge) = decode_knowledge(value)?;
        if viewers.insert(viewer, knowledge).is_some() {
            return Err(WireError::new(
                super::WireErrorKind::DuplicateKey,
                "instance.knowledge",
            ));
        }
    }
    Ok(GameInstanceState {
        id: decode_game_id(value.id, "instance.id")?,
        parent: value.parent.map(decode_parent).transpose()?,
        status: decode_instance_status(required(value.status, "instance.status")?)?,
        day_night: super::day_night::decode(value.day_night)?,
        dungeons: super::dungeon::decode_entries(value.dungeons)?.into(),
        commander_history: commander::decode(value.commander_casts, value.commander_damage)?.into(),
        players: vizier_magic::state::PlayerMap::from(players).into(),
        teams: teams.into(),
        player_ring: value
            .player_ring
            .into_iter()
            .map(decode_player)
            .collect::<Vec<_>>()
            .into(),
        team_ring: value
            .team_ring
            .into_iter()
            .map(|value| decode_team_id(Some(value), "instance.team_ring"))
            .collect::<Result<Vec<_>, _>>()?
            .into(),
        decision_authority: decision_authority.into(),
        regions: dense(
            value
                .regions
                .into_iter()
                .map(decode_region)
                .collect::<Result<_, _>>()?,
            "instance.regions",
        )?
        .into(),
        flows: GenerationalArena::from_snapshot(GenerationalArenaSnapshot {
            slots: value
                .flow_slots
                .into_iter()
                .map(decode_flow_slot)
                .collect::<Result<_, _>>()?,
            free: value.flow_free,
        })
        .map_err(|_| WireError::new(super::WireErrorKind::InvalidArena, "instance.flows"))?
        .into(),
        designations: value
            .designations
            .into_iter()
            .map(decode_designation)
            .collect::<Result<Vec<_>, _>>()?
            .into(),
        knowledge: KnowledgeState { viewers }.into(),
        execution: decode_execution(required(value.execution, "instance.execution")?, match_id)?,
        rules_history: value
            .rules_history
            .map(decode_rules_history)
            .transpose()?
            .unwrap_or_default(),
    })
}

fn encode_flow_slot(value: ArenaSlotSnapshot<crate::state::GameFlowState>) -> wire::FlowSlot {
    match value {
        ArenaSlotSnapshot::Vacant { generation } => wire::FlowSlot {
            generation,
            value: None,
        },
        ArenaSlotSnapshot::Occupied { generation, value } => wire::FlowSlot {
            generation,
            value: Some(encode_flow(&value)),
        },
    }
}
fn decode_flow_slot(
    value: wire::FlowSlot,
) -> Result<ArenaSlotSnapshot<crate::state::GameFlowState>, WireError> {
    match value.value {
        Some(item) => Ok(ArenaSlotSnapshot::Occupied {
            generation: value.generation,
            value: decode_flow(item)?,
        }),
        None => Ok(ArenaSlotSnapshot::Vacant {
            generation: value.generation,
        }),
    }
}

fn encode_parent(value: &SuspendedParent) -> wire::SuspendedParent {
    let SuspendedParent {
        game,
        flow,
        continuation,
    } = value;
    wire::SuspendedParent {
        game: Some(encode_game_id(*game)),
        flow: Some(encode_entity(*flow)),
        continuation: Some(encode_continuation_id(*continuation)),
    }
}

fn decode_parent(value: wire::SuspendedParent) -> Result<SuspendedParent, WireError> {
    Ok(SuspendedParent {
        game: decode_game_id(value.game, "game")?,
        flow: decode_entity(required(value.flow, "parent.flow")?)?,
        continuation: decode_continuation_id(value.continuation, "parent.continuation")?,
    })
}

fn encode_complete(
    event: EventSeq,
    outcomes: &[crate::state::PlayerOutcome],
    reason: crate::state::EndReason,
) -> wire::CompleteStatus {
    wire::CompleteStatus {
        event: Some(core::EventSeq { value: event.0 }),
        outcomes: outcomes.iter().copied().map(encode_outcome).collect(),
        reason: Some(encode_end_reason(reason)),
    }
}

fn decode_complete(
    value: wire::CompleteStatus,
) -> Result<
    (
        EventSeq,
        Vec<crate::state::PlayerOutcome>,
        crate::state::EndReason,
    ),
    WireError,
> {
    Ok((
        EventSeq(required(value.event, "complete.event")?.value),
        value
            .outcomes
            .into_iter()
            .map(decode_outcome)
            .collect::<Result<_, _>>()?,
        decode_end_reason(required(value.reason, "complete.reason")?)?,
    ))
}

pub(crate) fn encode_instance_status(value: &GameInstanceStatus) -> wire::GameInstanceStatus {
    use wire::game_instance_status::Kind;
    wire::GameInstanceStatus {
        kind: Some(match value {
            GameInstanceStatus::Running => Kind::Running(wire::Empty {}),
            GameInstanceStatus::Retired { event } => {
                Kind::Retired(core::EventSeq { value: event.0 })
            }
            GameInstanceStatus::Complete {
                event,
                outcomes,
                reason,
            } => Kind::Complete(encode_complete(*event, outcomes, *reason)),
        }),
    }
}
pub(crate) fn decode_instance_status(
    value: wire::GameInstanceStatus,
) -> Result<GameInstanceStatus, WireError> {
    use wire::game_instance_status::Kind;
    match required(value.kind, "instance_status.kind")? {
        Kind::Running(_) => Ok(GameInstanceStatus::Running),
        Kind::Retired(event) => Ok(GameInstanceStatus::Retired {
            event: EventSeq(event.value),
        }),
        Kind::Complete(value) => {
            let (event, outcomes, reason) = decode_complete(value)?;
            Ok(GameInstanceStatus::Complete {
                event,
                outcomes,
                reason,
            })
        }
    }
}

pub(crate) fn encode_match_status(value: &MatchStatus) -> wire::MatchStatus {
    use wire::match_status::Kind;
    wire::MatchStatus {
        kind: Some(match value {
            MatchStatus::InProgress => Kind::InProgress(wire::Empty {}),
            MatchStatus::Ended {
                event,
                outcomes,
                reason,
            } => Kind::Ended(encode_complete(*event, outcomes, *reason)),
        }),
    }
}
pub(crate) fn decode_match_status(value: wire::MatchStatus) -> Result<MatchStatus, WireError> {
    use wire::match_status::Kind;
    match required(value.kind, "match_status.kind")? {
        Kind::InProgress(_) => Ok(MatchStatus::InProgress),
        Kind::Ended(value) => {
            let (event, outcomes, reason) = decode_complete(value)?;
            Ok(MatchStatus::Ended {
                event,
                outcomes,
                reason,
            })
        }
    }
}
