//! The recipient knowledge checkpoint: one recipient's library and hand
//! knowledge with its observation cursor. Decoding accepts only the canonical
//! encoding and validates every record against the knowledge component and
//! the importer's pinned pack, so a restored checkpoint is a state the
//! reducer could have reached.
use std::collections::BTreeMap;

use prost::Message;
use vizier_content_magic::CardDefId;
use vizier_core::{Hash256, PlayerId};
use vizier_magic::recipient::knowledge::{
    HiddenLineage, KnowledgeError, ZoneKnowledge, ZoneKnowledgeRecord,
};
use vizier_magic::recipient::knowledge_batch::{MemoryCompleteness, RecipientKnowledge};
use vizier_magic::recipient::{
    CursorError, CursorRecord, ObservationCursor, Position, StreamScope,
};
use vizier_magic::{CardPack, SemanticContainerHandle, SemanticLocation, SemanticRegionHandle};
use vizier_protocol::vizier::recipient::v1 as wire;

/// Version of the knowledge checkpoint's fields and meanings.
pub const RECIPIENT_KNOWLEDGE_CODEC_VERSION: u32 = 1;
/// An encoded checkpoint above this size rejects before decoding.
pub const MAXIMUM_RECIPIENT_KNOWLEDGE_BYTES: usize = 4 * 1024 * 1024;
/// Participants one checkpoint may describe.
const MAXIMUM_PLAYERS: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecipientKnowledgeCodecError {
    TooLarge,
    Malformed,
    UnsupportedVersion,
    MissingField(&'static str),
    /// A field outside its domain, or not in canonical order.
    InvalidField(&'static str),
    /// The scope names other rules or content than the pinned pack.
    Content,
    Cursor(CursorError),
    Knowledge(KnowledgeError),
}

type CodecResult<T> = Result<T, RecipientKnowledgeCodecError>;

/// Encodes every field of the knowledge, in canonical order.
#[must_use]
pub fn encode_recipient_knowledge(value: &RecipientKnowledge) -> Vec<u8> {
    let cursor = value.cursor().record();
    wire::KnowledgeCheckpoint {
        schema_version: RECIPIENT_KNOWLEDGE_CODEC_VERSION,
        cursor: Some(wire::Cursor {
            scope: Some(encode_scope(&cursor.scope)),
            head: Some(encode_position(cursor.head)),
            last: cursor.last.map(encode_position),
        }),
        players: value
            .zones()
            .map(|(player, library, hand, lineage)| wire::PlayerKnowledge {
                player: player.0,
                library: Some(encode_zone(library.record())),
                hand: Some(encode_zone(hand.record())),
                hand_origins: lineage
                    .origins()
                    .iter()
                    .map(|(origin, count)| wire::Origin {
                        library: origin.map(encode_location),
                        count: *count,
                    })
                    .collect(),
            })
            .collect(),
        memory: match value.memory() {
            MemoryCompleteness::Absent => wire::MemoryCompleteness::Absent,
            MemoryCompleteness::AccumulatedFrom(_) => wire::MemoryCompleteness::Accumulated,
            MemoryCompleteness::Complete => wire::MemoryCompleteness::Complete,
        } as i32,
        accumulated_from: match value.memory() {
            MemoryCompleteness::AccumulatedFrom(sequence) => sequence,
            MemoryCompleteness::Absent | MemoryCompleteness::Complete => 0,
        },
    }
    .encode_to_vec()
}

/// Decodes a checkpoint for an importer pinned to `pack`.
/// # Errors
/// Rejects oversized or malformed bytes, other versions, missing or
/// out-of-domain fields, non-canonical order, another pack's rules or content,
/// definitions outside the pack, and cursor or knowledge records the
/// components reject.
pub fn decode_recipient_knowledge(
    bytes: &[u8],
    pack: &CardPack,
) -> CodecResult<RecipientKnowledge> {
    use RecipientKnowledgeCodecError as Error;
    if bytes.len() > MAXIMUM_RECIPIENT_KNOWLEDGE_BYTES {
        return Err(Error::TooLarge);
    }
    let message = wire::KnowledgeCheckpoint::decode(bytes).map_err(|_| Error::Malformed)?;
    if message.schema_version != RECIPIENT_KNOWLEDGE_CODEC_VERSION {
        return Err(Error::UnsupportedVersion);
    }
    let cursor = decode_cursor(message.cursor.ok_or(Error::MissingField("cursor"))?)?;
    let scope = cursor.record().scope;
    if scope.rules != pack.ruleset().hash() || scope.content != pack.canonical_hash() {
        return Err(Error::Content);
    }
    if message.players.len() > MAXIMUM_PLAYERS {
        return Err(Error::TooLarge);
    }
    let mut zones = Vec::with_capacity(message.players.len());
    let mut previous = None;
    for player in message.players {
        if player.player == 0 || previous.is_some_and(|previous| previous >= player.player) {
            return Err(Error::InvalidField("players.player"));
        }
        previous = Some(player.player);
        zones.push((
            PlayerId(player.player),
            decode_zone(
                player
                    .library
                    .ok_or(Error::MissingField("players.library"))?,
                pack,
            )?,
            decode_zone(
                player.hand.ok_or(Error::MissingField("players.hand"))?,
                pack,
            )?,
            decode_origins(player.hand_origins)?,
        ));
    }
    if !zones.iter().any(|(player, ..)| *player == scope.recipient) {
        return Err(Error::InvalidField("cursor.scope.recipient"));
    }
    let memory = match (
        wire::MemoryCompleteness::try_from(message.memory),
        message.accumulated_from,
    ) {
        (Ok(wire::MemoryCompleteness::Absent), 0) => MemoryCompleteness::Absent,
        (Ok(wire::MemoryCompleteness::Complete), 0) => MemoryCompleteness::Complete,
        (Ok(wire::MemoryCompleteness::Accumulated), sequence) => {
            MemoryCompleteness::AccumulatedFrom(sequence)
        }
        _ => return Err(Error::InvalidField("memory")),
    };
    RecipientKnowledge::restore(cursor, memory, zones).map_err(Error::Knowledge)
}

pub(super) fn encode_position(position: Position) -> wire::Position {
    wire::Position {
        sequence: position.sequence,
        digest: position.digest.0.to_vec(),
    }
}

fn encode_location(location: SemanticLocation) -> wire::Location {
    wire::Location {
        region: location.region.0,
        container: location.container.map(|container| container.0),
    }
}

fn encode_zone(record: &ZoneKnowledgeRecord) -> wire::Zone {
    wire::Zone {
        location: Some(encode_location(record.location)),
        count: record.count,
        minimum: record
            .minimum
            .iter()
            .map(|(definition, count)| wire::Member {
                definition: definition.index(),
                count: *count,
            })
            .collect(),
        positions: record
            .positions
            .iter()
            .map(|(position, definition)| wire::Placed {
                position: *position,
                definition: definition.index(),
            })
            .collect(),
        withdrawn: record.withdrawn,
    }
}

pub(super) fn encode_scope(scope: &StreamScope) -> wire::StreamScope {
    wire::StreamScope {
        session: scope.session.to_vec(),
        recipient: scope.recipient.0,
        rules: scope.rules.0.to_vec(),
        content: scope.content.0.to_vec(),
        schema: scope.schema,
    }
}

pub(super) fn decode_scope(scope: wire::StreamScope) -> CodecResult<StreamScope> {
    Ok(StreamScope {
        session: scope
            .session
            .try_into()
            .map_err(|_| RecipientKnowledgeCodecError::InvalidField("cursor.scope.session"))?,
        recipient: PlayerId(scope.recipient),
        rules: hash(scope.rules, "cursor.scope.rules")?,
        content: hash(scope.content, "cursor.scope.content")?,
        schema: scope.schema,
    })
}

pub(super) fn decode_cursor(cursor: wire::Cursor) -> CodecResult<ObservationCursor> {
    use RecipientKnowledgeCodecError as Error;
    let scope = cursor.scope.ok_or(Error::MissingField("cursor.scope"))?;
    let record = CursorRecord {
        scope: decode_scope(scope)?,
        head: decode_position(cursor.head.ok_or(Error::MissingField("cursor.head"))?)?,
        last: cursor.last.map(decode_position).transpose()?,
    };
    ObservationCursor::restore(record).map_err(Error::Cursor)
}

pub(super) fn decode_position(position: wire::Position) -> CodecResult<Position> {
    Ok(Position {
        sequence: position.sequence,
        digest: hash(position.digest, "cursor.position.digest")?,
    })
}

fn hash(bytes: Vec<u8>, field: &'static str) -> CodecResult<Hash256> {
    bytes
        .try_into()
        .map(Hash256)
        .map_err(|_| RecipientKnowledgeCodecError::InvalidField(field))
}

fn decode_location(location: wire::Location) -> CodecResult<SemanticLocation> {
    if location.region == 0 || location.container == Some(0) {
        return Err(RecipientKnowledgeCodecError::InvalidField("location"));
    }
    Ok(SemanticLocation {
        region: SemanticRegionHandle(location.region),
        container: location.container.map(SemanticContainerHandle),
    })
}

fn definition(pack: &CardPack, index: u32) -> CodecResult<CardDefId> {
    let definition = CardDefId::from_index(index);
    pack.catalog()
        .card(definition)
        .map(|_| definition)
        .ok_or(RecipientKnowledgeCodecError::InvalidField("definition"))
}

fn decode_zone(zone: wire::Zone, pack: &CardPack) -> CodecResult<ZoneKnowledge> {
    use RecipientKnowledgeCodecError as Error;
    let location = decode_location(zone.location.ok_or(Error::MissingField("zone.location"))?)?;
    let limit = vizier_magic::recipient::knowledge::MAX_ZONE_KNOWLEDGE_CARDS as usize;
    if zone.minimum.len() > limit || zone.positions.len() > limit {
        return Err(Error::TooLarge);
    }
    let mut minimum = BTreeMap::new();
    for member in zone.minimum {
        let card = definition(pack, member.definition)?;
        if minimum
            .last_key_value()
            .is_some_and(|(last, _)| *last >= card)
        {
            return Err(Error::InvalidField("zone.minimum"));
        }
        minimum.insert(card, member.count);
    }
    let mut positions = BTreeMap::new();
    for placed in zone.positions {
        if positions
            .last_key_value()
            .is_some_and(|(last, _)| *last >= placed.position)
        {
            return Err(Error::InvalidField("zone.positions"));
        }
        positions.insert(placed.position, definition(pack, placed.definition)?);
    }
    ZoneKnowledge::restore(ZoneKnowledgeRecord {
        location,
        count: zone.count,
        minimum,
        positions,
        withdrawn: zone.withdrawn,
    })
    .map_err(Error::Knowledge)
}

fn decode_origins(origins: Vec<wire::Origin>) -> CodecResult<HiddenLineage> {
    use RecipientKnowledgeCodecError as Error;
    if origins.len() > MAXIMUM_PLAYERS + 1 {
        return Err(Error::TooLarge);
    }
    let mut restored = BTreeMap::new();
    for origin in origins {
        let library = origin.library.map(decode_location).transpose()?;
        if restored
            .last_key_value()
            .is_some_and(|(last, _)| *last >= library)
        {
            return Err(Error::InvalidField("players.hand_origins"));
        }
        restored.insert(library, origin.count);
    }
    HiddenLineage::restore(restored).map_err(Error::Knowledge)
}

#[cfg(test)]
#[path = "recipient_knowledge_tests.rs"]
mod tests;
