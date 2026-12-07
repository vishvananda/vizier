//! The recipient checkpoint envelope. Its header names every family present
//! with its version, and an importer checks the header against the families
//! it supports before decoding any family. Every checkpoint requires all
//! three families; each keeps its own codec and bounds. The decoded parts
//! must then agree on recipient, content, participants and rights.
use std::collections::BTreeMap;

use prost::Message;
use vizier_content_magic::CardDefId;
use vizier_core::PlayerId;
use vizier_magic::recipient::knowledge::MAX_ZONE_KNOWLEDGE_CARDS;
use vizier_magic::{CardPack, RecipientCheckpoint, RecipientCheckpointError, SemanticHiddenRights};
use vizier_protocol::vizier::recipient::v1 as wire;

use super::recipient_knowledge::{decode_scope, encode_scope};
use super::{
    RECIPIENT_GRAPH_CODEC_VERSION, RECIPIENT_KNOWLEDGE_CODEC_VERSION, RecipientKnowledgeCodecError,
    WireError, WireErrorKind, decode_recipient_knowledge, decode_reference_graph,
    encode_recipient_knowledge, encode_reference_graph,
};

/// Version of the envelope: its header and how it carries families.
pub const RECIPIENT_CHECKPOINT_ENVELOPE_VERSION: u32 = 1;
/// Version of the hidden rights family's fields and meanings.
pub const RECIPIENT_RIGHTS_CODEC_VERSION: u32 = 1;
/// An encoded checkpoint above this size rejects before decoding. Each
/// family's own bound also applies.
pub const MAXIMUM_RECIPIENT_CHECKPOINT_BYTES: usize = 24 * 1024 * 1024;
/// Participants the rights family may describe, as for knowledge.
const MAXIMUM_PLAYERS: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum RecipientFamily {
    Knowledge,
    ReferenceGraph,
    HiddenRights,
}

impl RecipientFamily {
    /// Every family, each required in every checkpoint.
    pub const ALL: [Self; 3] = [Self::Knowledge, Self::ReferenceGraph, Self::HiddenRights];

    /// This build's version of the family.
    #[must_use]
    pub const fn version(self) -> u32 {
        match self {
            Self::Knowledge => RECIPIENT_KNOWLEDGE_CODEC_VERSION,
            Self::ReferenceGraph => RECIPIENT_GRAPH_CODEC_VERSION,
            Self::HiddenRights => RECIPIENT_RIGHTS_CODEC_VERSION,
        }
    }

    const fn wire(self) -> wire::Family {
        match self {
            Self::Knowledge => wire::Family::Knowledge,
            Self::ReferenceGraph => wire::Family::ReferenceGraph,
            Self::HiddenRights => wire::Family::HiddenRights,
        }
    }

    fn from_wire(value: i32) -> Option<Self> {
        match wire::Family::try_from(value).ok()? {
            wire::Family::Knowledge => Some(Self::Knowledge),
            wire::Family::ReferenceGraph => Some(Self::ReferenceGraph),
            wire::Family::HiddenRights => Some(Self::HiddenRights),
            wire::Family::Unspecified => None,
        }
    }
}

/// The families, and the version of each, an importer supports.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecipientCapabilities {
    families: BTreeMap<RecipientFamily, u32>,
}

impl RecipientCapabilities {
    /// Every family at this build's version.
    #[must_use]
    pub fn current() -> Self {
        Self {
            families: RecipientFamily::ALL
                .into_iter()
                .map(|family| (family, family.version()))
                .collect(),
        }
    }

    /// These capabilities without `family`.
    #[must_use]
    pub fn without(mut self, family: RecipientFamily) -> Self {
        self.families.remove(&family);
        self
    }

    /// These capabilities with `family` at `version` only.
    #[must_use]
    pub fn with(mut self, family: RecipientFamily, version: u32) -> Self {
        self.families.insert(family, version);
        self
    }

    #[must_use]
    pub fn supports(&self, family: RecipientFamily, version: u32) -> bool {
        self.families.get(&family) == Some(&version)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecipientCheckpointCodecError {
    TooLarge,
    Malformed,
    /// Another envelope version.
    UnsupportedVersion,
    MissingField(&'static str),
    /// A field outside its domain, or not in canonical order.
    InvalidField(&'static str),
    /// The scope names other rules or content than the pinned pack.
    Content,
    /// A family every checkpoint requires is absent.
    MissingFamily(RecipientFamily),
    /// A family present in a version or shape the importer does not support.
    UnsupportedFamily(RecipientFamily),
    /// A family this build does not know.
    UnknownFamily,
    Knowledge(RecipientKnowledgeCodecError),
    Graph(WireError),
    Checkpoint(RecipientCheckpointError),
}

type CodecResult<T> = Result<T, RecipientCheckpointCodecError>;

/// Encodes the checkpoint with every family at this build's version.
/// # Errors
/// Rejects a graph the graph codec cannot encode.
pub fn encode_recipient_checkpoint(value: &RecipientCheckpoint) -> Result<Vec<u8>, WireError> {
    Ok(encode_recipient_checkpoint_message(value)?.encode_to_vec())
}

pub(super) fn encode_recipient_checkpoint_message(
    value: &RecipientCheckpoint,
) -> Result<wire::RecipientCheckpoint, WireError> {
    let families = [
        (
            RecipientFamily::Knowledge,
            encode_recipient_knowledge(value.knowledge()),
        ),
        (
            RecipientFamily::ReferenceGraph,
            encode_reference_graph(value.graph())?,
        ),
        (RecipientFamily::HiddenRights, encode_rights(value.rights())),
    ];
    Ok(wire::RecipientCheckpoint {
        header: Some(wire::Header {
            envelope_version: RECIPIENT_CHECKPOINT_ENVELOPE_VERSION,
            scope: Some(encode_scope(&value.knowledge().cursor().record().scope)),
            capabilities: families
                .iter()
                .map(|(family, _)| wire::Capability {
                    family: family.wire() as i32,
                    version: family.version(),
                })
                .collect(),
        }),
        families: families.into_iter().map(|(_, bytes)| bytes).collect(),
    })
}

/// Decodes a checkpoint for an importer pinned to `pack` that supports
/// `capabilities`.
/// # Errors
/// Rejects oversized or malformed bytes, another envelope version, a scope
/// for another pack, a header out of canonical order, an absent or
/// unsupported family, anything a family's codec rejects, and parts that
/// do not agree.
pub fn decode_recipient_checkpoint(
    bytes: &[u8],
    pack: &CardPack,
    capabilities: &RecipientCapabilities,
) -> CodecResult<RecipientCheckpoint> {
    use RecipientCheckpointCodecError as Error;
    if bytes.len() > MAXIMUM_RECIPIENT_CHECKPOINT_BYTES {
        return Err(Error::TooLarge);
    }
    let message = wire::RecipientCheckpoint::decode(bytes).map_err(|_| Error::Malformed)?;
    decode_recipient_checkpoint_message(message, pack, capabilities)
}

pub(super) fn decode_recipient_checkpoint_message(
    message: wire::RecipientCheckpoint,
    pack: &CardPack,
    capabilities: &RecipientCapabilities,
) -> CodecResult<RecipientCheckpoint> {
    use RecipientCheckpointCodecError as Error;
    if message.encoded_len() > MAXIMUM_RECIPIENT_CHECKPOINT_BYTES {
        return Err(Error::TooLarge);
    }
    let header = message.header.ok_or(Error::MissingField("header"))?;
    if header.envelope_version != RECIPIENT_CHECKPOINT_ENVELOPE_VERSION {
        return Err(Error::UnsupportedVersion);
    }
    let scope = decode_scope(header.scope.ok_or(Error::MissingField("header.scope"))?)
        .map_err(|_| Error::InvalidField("header.scope"))?;
    if scope.rules != pack.ruleset().hash() || scope.content != pack.canonical_hash() {
        return Err(Error::Content);
    }
    let payloads = negotiate(&header.capabilities, message.families, capabilities)?;
    let knowledge = decode_recipient_knowledge(&payloads[&RecipientFamily::Knowledge], pack)
        .map_err(|error| match error {
            RecipientKnowledgeCodecError::UnsupportedVersion => {
                Error::UnsupportedFamily(RecipientFamily::Knowledge)
            }
            error => Error::Knowledge(error),
        })?;
    if knowledge.cursor().record().scope != scope {
        return Err(Error::InvalidField("header.scope"));
    }
    let graph = decode_reference_graph(&payloads[&RecipientFamily::ReferenceGraph], pack).map_err(
        |error| match error.kind {
            WireErrorKind::UnsupportedVersion => {
                Error::UnsupportedFamily(RecipientFamily::ReferenceGraph)
            }
            _ => Error::Graph(error),
        },
    )?;
    let rights = decode_rights(&payloads[&RecipientFamily::HiddenRights], pack)?;
    RecipientCheckpoint::new(knowledge, graph, rights).map_err(Error::Checkpoint)
}

/// Checks the header's families against the importer's before any family is
/// decoded, and pairs each with its payload.
fn negotiate(
    declared: &[wire::Capability],
    payloads: Vec<Vec<u8>>,
    capabilities: &RecipientCapabilities,
) -> CodecResult<BTreeMap<RecipientFamily, Vec<u8>>> {
    use RecipientCheckpointCodecError as Error;
    if declared.len() != payloads.len() {
        return Err(Error::InvalidField("families"));
    }
    let mut families = BTreeMap::new();
    for (capability, payload) in declared.iter().zip(payloads) {
        let family = RecipientFamily::from_wire(capability.family).ok_or(Error::UnknownFamily)?;
        if families
            .last_key_value()
            .is_some_and(|(last, _)| *last >= family)
        {
            return Err(Error::InvalidField("header.capabilities"));
        }
        if !capabilities.supports(family, capability.version) {
            return Err(Error::UnsupportedFamily(family));
        }
        families.insert(family, payload);
    }
    if let Some(family) = RecipientFamily::ALL
        .into_iter()
        .find(|family| !families.contains_key(family))
    {
        return Err(Error::MissingFamily(family));
    }
    Ok(families)
}

fn encode_rights(rights: &BTreeMap<PlayerId, SemanticHiddenRights>) -> Vec<u8> {
    let members = |members: &BTreeMap<CardDefId, u32>| {
        members
            .iter()
            .map(|(definition, count)| wire::Member {
                definition: definition.index(),
                count: *count,
            })
            .collect()
    };
    wire::HiddenRights {
        schema_version: RECIPIENT_RIGHTS_CODEC_VERSION,
        players: rights
            .iter()
            .map(|(player, rights)| wire::PlayerRights {
                player: player.0,
                library_positions: rights
                    .library_positions
                    .iter()
                    .map(|(position, definition)| wire::Placed {
                        position: *position,
                        definition: definition.index(),
                    })
                    .collect(),
                library_members: members(&rights.library_members),
                hand_members: members(&rights.hand_members),
            })
            .collect(),
    }
    .encode_to_vec()
}

fn decode_rights(
    bytes: &[u8],
    pack: &CardPack,
) -> CodecResult<BTreeMap<PlayerId, SemanticHiddenRights>> {
    use RecipientCheckpointCodecError as Error;
    let message = wire::HiddenRights::decode(bytes).map_err(|_| Error::Malformed)?;
    if message.schema_version != RECIPIENT_RIGHTS_CODEC_VERSION {
        return Err(Error::UnsupportedFamily(RecipientFamily::HiddenRights));
    }
    if message.players.len() > MAXIMUM_PLAYERS {
        return Err(Error::TooLarge);
    }
    let mut rights = BTreeMap::new();
    for player in message.players {
        if player.player == 0
            || rights
                .last_key_value()
                .is_some_and(|(last, _): (&PlayerId, _)| last.0 >= player.player)
        {
            return Err(Error::InvalidField("rights.player"));
        }
        let limit = MAX_ZONE_KNOWLEDGE_CARDS as usize;
        if player.library_positions.len() > limit
            || player.library_members.len() > limit
            || player.hand_members.len() > limit
        {
            return Err(Error::TooLarge);
        }
        let mut library_positions = BTreeMap::new();
        for placed in player.library_positions {
            if library_positions
                .last_key_value()
                .is_some_and(|(last, _)| *last >= placed.position)
            {
                return Err(Error::InvalidField("rights.library_positions"));
            }
            library_positions.insert(placed.position, definition(pack, placed.definition)?);
        }
        rights.insert(
            PlayerId(player.player),
            SemanticHiddenRights {
                library_positions,
                library_members: members(pack, player.library_members)?,
                hand_members: members(pack, player.hand_members)?,
            },
        );
    }
    Ok(rights)
}

fn members(pack: &CardPack, members: Vec<wire::Member>) -> CodecResult<BTreeMap<CardDefId, u32>> {
    let mut decoded = BTreeMap::new();
    for member in members {
        let card = definition(pack, member.definition)?;
        if member.count == 0
            || decoded
                .last_key_value()
                .is_some_and(|(last, _)| *last >= card)
        {
            return Err(RecipientCheckpointCodecError::InvalidField(
                "rights.members",
            ));
        }
        decoded.insert(card, member.count);
    }
    Ok(decoded)
}

fn definition(pack: &CardPack, index: u32) -> CodecResult<CardDefId> {
    let definition = CardDefId::from_index(index);
    pack.catalog()
        .card(definition)
        .map(|_| definition)
        .ok_or(RecipientCheckpointCodecError::InvalidField("definition"))
}

#[cfg(test)]
#[path = "recipient_checkpoint_tests.rs"]
mod tests;
