use std::collections::{BTreeMap, BTreeSet};

use prost::Message;
use serde::{Deserialize, Serialize};
use vizier_protocol::vizier::{
    core::v1 as core,
    protocol::v1::{self as protocol, client_envelope, server_envelope},
};
use vizier_protocol::{FIRST_POLICY_COMMAND_ID, validate_client_envelope};

use super::{
    ClientEnvelope, ClientKernel, ConnectionStatus, KernelEffect, KernelError, KernelOutput,
    NegotiatedSession, PendingRequest, ProtocolVersion, RenderModel, SESSION_CHECKPOINT_VERSION,
    encode_hex, version,
};

const MAXIMUM_SESSION_CHECKPOINT_BYTES: usize = 4 * 1024 * 1024;

#[derive(Debug, Serialize, Deserialize)]
struct SessionCheckpoint {
    version: u32,
    match_id: Vec<u8>,
    connection_id: Vec<u8>,
    next_client_sequence: u64,
    next_command_id: u64,
    last_server_sequence: u64,
    pending_commands: BTreeSet<u64>,
    pending_requests: BTreeMap<u64, PendingRequest>,
    decision_parent: Option<(u64, u64)>,
    resume_token: Option<Vec<u8>>,
    negotiated: Option<NegotiatedCheckpoint>,
    revision: u64,
    projected_event: u64,
    projection_epoch: u64,
    #[serde(default, skip_serializing_if = "super::ViewTransport::is_legacy")]
    view_transport: super::ViewTransport,
}

#[derive(Debug, Serialize, Deserialize)]
struct NegotiatedCheckpoint {
    protocol_major: u32,
    protocol_minor: u32,
    content: ContentCheckpoint,
    capabilities: BTreeSet<i32>,
    maximum_inbound_bytes: u32,
    maximum_snapshot_bytes: u32,
    maximum_pending_inputs: u32,
    actor: u64,
}

#[derive(Debug, Serialize, Deserialize)]
struct ContentCheckpoint {
    engine_build: Vec<u8>,
    ruleset_hash: Vec<u8>,
    cardpack_hash: Vec<u8>,
    format_policy_hash: Vec<u8>,
    extension_hashes: Vec<Vec<u8>>,
    rng_algorithm: i32,
    state_codec_version: u32,
    event_codec_version: u32,
    hash_profile: u32,
}

impl ClientKernel {
    /// Serializes the bounded protocol session needed for reload recovery.
    ///
    /// # Errors
    ///
    /// Returns an error if the checkpoint cannot be represented as JSON.
    pub fn checkpoint_json(&self) -> Result<String, KernelError> {
        let checkpoint = SessionCheckpoint {
            version: SESSION_CHECKPOINT_VERSION,
            match_id: self.match_id.clone(),
            connection_id: self.connection_id.clone(),
            next_client_sequence: self.next_client_sequence,
            next_command_id: self.next_command_id,
            last_server_sequence: self.last_server_sequence,
            pending_commands: self.pending_commands.clone(),
            pending_requests: self.pending_requests.clone(),
            decision_parent: self.decision_parent,
            resume_token: self.resume_token.clone(),
            negotiated: self.negotiated.as_ref().map(NegotiatedCheckpoint::from),
            revision: self.model.revision,
            projected_event: self.model.projected_event,
            projection_epoch: self.model.projection_epoch,
            view_transport: self.view_transport,
        };
        let json = serde_json::to_string(&checkpoint)
            .map_err(KernelError::SessionCheckpointSerialization)?;
        if json.len() > MAXIMUM_SESSION_CHECKPOINT_BYTES {
            Err(KernelError::SessionCheckpointTooLarge)
        } else {
            Ok(json)
        }
    }

    /// Restores a protocol session for an exact match and connection identity.
    ///
    /// # Errors
    ///
    /// Returns an error for oversized, malformed, stale, mismatched, or
    /// internally inconsistent persisted state.
    pub fn restore(match_id: &[u8], connection_id: &[u8], json: &str) -> Result<Self, KernelError> {
        if json.len() > MAXIMUM_SESSION_CHECKPOINT_BYTES {
            return Err(KernelError::SessionCheckpointTooLarge);
        }
        let value = serde_json::from_str::<SessionCheckpoint>(json)
            .map_err(KernelError::SessionCheckpointDecode)?;
        if value.version != SESSION_CHECKPOINT_VERSION {
            return Err(KernelError::UnsupportedSessionCheckpoint);
        }
        if value.match_id != match_id || value.connection_id != connection_id {
            return Err(KernelError::SessionCheckpointIdentityMismatch);
        }
        if value.next_client_sequence == 0
            || value.next_command_id == 0
            || value.next_command_id > FIRST_POLICY_COMMAND_ID
            || value.pending_commands.iter().any(|command| {
                if *command >= FIRST_POLICY_COMMAND_ID {
                    value.decision_parent.map(|(_, parent)| parent) != Some(*command)
                        && !matches!(
                            value.pending_requests.get(command),
                            Some(PendingRequest::Decision(_))
                        )
                } else {
                    *command == 0 || *command >= value.next_command_id
                }
            })
            || value
                .pending_requests
                .keys()
                .any(|command| !value.pending_commands.contains(command))
        {
            return Err(KernelError::InvalidSessionCheckpoint);
        }
        let negotiated = value
            .negotiated
            .map(|session| session.restore(match_id, connection_id, value.resume_token.as_deref()))
            .transpose()?;
        if negotiated
            .as_ref()
            .is_some_and(|s| s.capabilities != value.view_transport.capabilities())
        {
            return Err(KernelError::InvalidSessionCheckpoint);
        }
        if negotiated.is_none()
            && (value.resume_token.is_some()
                || !value.pending_commands.is_empty()
                || value.last_server_sequence != 0)
        {
            return Err(KernelError::InvalidSessionCheckpoint);
        }
        if let Some(session) = &negotiated
            && value.pending_commands.len() > session.limits.maximum_pending_inputs as usize
        {
            return Err(KernelError::InvalidSessionCheckpoint);
        }
        for (command, request) in &value.pending_requests {
            validate_pending_request(
                *command,
                request,
                match_id,
                connection_id,
                value.next_client_sequence,
                value.view_transport,
            )?;
        }
        let mut model = RenderModel {
            connection: if negotiated.is_some() {
                ConnectionStatus::Reconnecting
            } else {
                ConnectionStatus::Created
            },
            revision: value.revision,
            projected_event: value.projected_event,
            projection_epoch: value.projection_epoch,
            pending_commands: value.pending_commands.len(),
            ..RenderModel::default()
        };
        let actor = negotiated.as_ref().map(|session| session.actor);
        model.cardpack_hash = negotiated.as_ref().and_then(|session| {
            session
                .content
                .cardpack_hash
                .as_ref()
                .map(|hash| encode_hex(&hash.value))
        });
        Ok(Self {
            match_id: value.match_id,
            connection_id: value.connection_id,
            next_client_sequence: value.next_client_sequence,
            next_command_id: value.next_command_id,
            collision_recovery_command_id: None,
            last_server_sequence: value.last_server_sequence,
            retained_server_frames: BTreeMap::new(),
            pending_commands: value.pending_commands,
            pending_requests: value.pending_requests,
            decision_parent: value.decision_parent,
            unparented_decision: None,
            actor,
            resume_token: value.resume_token,
            negotiated,
            view_transport: value.view_transport,
            player_view_text: None,
            recipient_actions: None,
            model,
        })
    }

    pub(super) fn output_with_persistence(
        &self,
        mut effects: Vec<KernelEffect>,
    ) -> Result<KernelOutput, KernelError> {
        effects.push(KernelEffect::PersistSession {
            json: self.checkpoint_json()?,
        });
        Ok(self.output(effects))
    }

    pub(super) fn record_pending_request(
        &mut self,
        envelope: &ClientEnvelope,
    ) -> Result<(), KernelError> {
        match envelope.payload.as_ref() {
            Some(client_envelope::Payload::Command(value)) => {
                let id = command_id(value.meta.as_ref())?;
                self.pending_requests
                    .insert(id, PendingRequest::Command(value.encode_to_vec()));
            }
            Some(client_envelope::Payload::Decision(value)) => {
                let id = command_id(value.meta.as_ref())?;
                self.pending_requests
                    .insert(id, PendingRequest::Decision(value.encode_to_vec()));
            }
            _ => {}
        }
        Ok(())
    }

    pub(super) fn retry_pending_effects(&mut self) -> Result<Vec<KernelEffect>, KernelError> {
        let requests = self.pending_requests.values().cloned().collect::<Vec<_>>();
        requests
            .into_iter()
            .map(|request| {
                let payload = match request {
                    PendingRequest::Command(bytes) => client_envelope::Payload::Command(
                        protocol::ClientCommand::decode(bytes.as_slice())
                            .map_err(KernelError::InvalidPendingCommand)?,
                    ),
                    PendingRequest::Decision(bytes) => client_envelope::Payload::Decision(
                        protocol::ClientDecision::decode(bytes.as_slice())
                            .map_err(KernelError::InvalidPendingDecision)?,
                    ),
                };
                let envelope = self.client_envelope(payload)?;
                validate_client_envelope(&envelope)
                    .map_err(|error| KernelError::from_frame(&error))?;
                Ok(KernelEffect::Send {
                    bytes: envelope.encode_to_vec(),
                })
            })
            .collect()
    }
}

impl From<&NegotiatedSession> for NegotiatedCheckpoint {
    fn from(value: &NegotiatedSession) -> Self {
        Self {
            protocol_major: value.selected.major,
            protocol_minor: value.selected.minor,
            content: ContentCheckpoint::from(&value.content),
            capabilities: value.capabilities.clone(),
            maximum_inbound_bytes: value.limits.maximum_inbound_bytes,
            maximum_snapshot_bytes: value.limits.maximum_snapshot_bytes,
            maximum_pending_inputs: value.limits.maximum_pending_inputs,
            actor: value.actor,
        }
    }
}

impl NegotiatedCheckpoint {
    fn restore(
        self,
        match_id: &[u8],
        connection_id: &[u8],
        resume_token: Option<&[u8]>,
    ) -> Result<NegotiatedSession, KernelError> {
        let selected = ProtocolVersion {
            major: self.protocol_major,
            minor: self.protocol_minor,
        };
        let content = self.content.into_protocol();
        let limits = protocol::ProtocolLimits {
            maximum_inbound_bytes: self.maximum_inbound_bytes,
            maximum_snapshot_bytes: self.maximum_snapshot_bytes,
            maximum_pending_inputs: self.maximum_pending_inputs,
        };
        let welcome = protocol::ServerWelcome {
            selected: Some(selected),
            content: Some(content.clone()),
            capabilities: self.capabilities.iter().copied().collect(),
            resume_token: resume_token.unwrap_or_default().to_vec(),
            limits: Some(limits),
            actor: Some(core::ActorId { value: self.actor }),
        };
        let envelope = protocol::ServerEnvelope {
            protocol: Some(version()),
            match_id: Some(core::MatchId {
                value: match_id.to_vec(),
            }),
            connection_id: Some(protocol::ConnectionId {
                value: connection_id.to_vec(),
            }),
            server_message_seq: 1,
            revision: Some(core::StateRevision { value: 0 }),
            first_event: None,
            last_event: None,
            command_id: None,
            payload: Some(server_envelope::Payload::Welcome(welcome)),
        };
        vizier_protocol::validate_server_envelope(&envelope)
            .map_err(|error| KernelError::from_frame(&error))?;
        Ok(NegotiatedSession {
            selected,
            content,
            capabilities: self.capabilities,
            limits,
            actor: self.actor,
        })
    }
}

impl From<&protocol::ContentVersion> for ContentCheckpoint {
    fn from(value: &protocol::ContentVersion) -> Self {
        Self {
            engine_build: hash_bytes(value.engine_build.as_ref()),
            ruleset_hash: hash_bytes(value.ruleset_hash.as_ref()),
            cardpack_hash: hash_bytes(value.cardpack_hash.as_ref()),
            format_policy_hash: hash_bytes(value.format_policy_hash.as_ref()),
            extension_hashes: value
                .extension_hashes
                .iter()
                .map(|hash| hash.value.clone())
                .collect(),
            rng_algorithm: value.rng_algorithm,
            state_codec_version: value.state_codec_version,
            event_codec_version: value.event_codec_version,
            hash_profile: value.hash_profile,
        }
    }
}

impl ContentCheckpoint {
    fn into_protocol(self) -> protocol::ContentVersion {
        protocol::ContentVersion {
            engine_build: Some(core::Hash256 {
                value: self.engine_build,
            }),
            ruleset_hash: Some(core::Hash256 {
                value: self.ruleset_hash,
            }),
            cardpack_hash: Some(core::Hash256 {
                value: self.cardpack_hash,
            }),
            format_policy_hash: Some(core::Hash256 {
                value: self.format_policy_hash,
            }),
            extension_hashes: self
                .extension_hashes
                .into_iter()
                .map(|value| core::Hash256 { value })
                .collect(),
            rng_algorithm: self.rng_algorithm,
            state_codec_version: self.state_codec_version,
            event_codec_version: self.event_codec_version,
            hash_profile: self.hash_profile,
        }
    }
}

fn validate_pending_request(
    command: u64,
    request: &PendingRequest,
    match_id: &[u8],
    connection_id: &[u8],
    sequence: u64,
    transport: super::ViewTransport,
) -> Result<(), KernelError> {
    let payload = match request {
        PendingRequest::Command(bytes) => client_envelope::Payload::Command(
            protocol::ClientCommand::decode(bytes.as_slice())
                .map_err(KernelError::InvalidPendingCommand)?,
        ),
        PendingRequest::Decision(bytes) => client_envelope::Payload::Decision(
            protocol::ClientDecision::decode(bytes.as_slice())
                .map_err(KernelError::InvalidPendingDecision)?,
        ),
    };
    let meta = match &payload {
        client_envelope::Payload::Command(value) => value.meta.as_ref(),
        client_envelope::Payload::Decision(value) => value.meta.as_ref(),
        _ => None,
    };
    let delivery = match &payload {
        client_envelope::Payload::Command(value) => value.player_view_delivery,
        client_envelope::Payload::Decision(value) => value.player_view_delivery,
        _ => None,
    };
    if transport == super::ViewTransport::PlayerView && delivery.is_none() {
        return Err(KernelError::InvalidSessionCheckpoint);
    }
    if command_id(meta)? != command {
        return Err(KernelError::PendingCommandIdMismatch);
    }
    let envelope = ClientEnvelope {
        protocol: Some(version()),
        match_id: Some(core::MatchId {
            value: match_id.to_vec(),
        }),
        connection_id: Some(protocol::ConnectionId {
            value: connection_id.to_vec(),
        }),
        client_message_seq: sequence,
        payload: Some(payload),
    };
    validate_client_envelope(&envelope).map_err(|error| KernelError::from_frame(&error))
}

fn command_id(meta: Option<&core::CommandMeta>) -> Result<u64, KernelError> {
    meta.and_then(|meta| meta.command_id.as_ref())
        .map(|id| id.value)
        .ok_or(KernelError::MissingCommandId)
}

fn hash_bytes(value: Option<&core::Hash256>) -> Vec<u8> {
    value.map_or_else(Vec::new, |hash| hash.value.clone())
}
