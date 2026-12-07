use super::{
    ClientEnvelope, ClientKernel, ConnectionStatus, KernelEffect, KernelError, KernelOutput,
    MAXIMUM_RETAINED_SERVER_BYTES, MAXIMUM_RETAINED_SERVER_FINGERPRINTS, Message, ServerSequence,
    client_envelope, core, protocol, server_envelope, validate_client_envelope, version,
};

impl ClientKernel {
    /// Snapshot resume abandons unacknowledged deliveries, but the server does
    /// not reuse their numbers. Only a pinned, reconnecting `PlayerView` session
    /// can advance to its new Welcome; staged `apply_welcome` still validates the
    /// exact content, actor, capabilities, version and limits before commit.
    pub(super) fn is_snapshot_resume_welcome(&self, frame: &protocol::ServerEnvelope) -> bool {
        self.view_transport == super::ViewTransport::PlayerView
            && self.model.connection == ConnectionStatus::Reconnecting
            && self.negotiated.is_some()
            && frame.server_message_seq.checked_add(3).is_some()
            && matches!(frame.payload, Some(server_envelope::Payload::Welcome(_)))
    }

    pub(super) fn client_envelope(
        &mut self,
        payload: client_envelope::Payload,
    ) -> Result<ClientEnvelope, KernelError> {
        let sequence = self.next_client_sequence;
        self.next_client_sequence = self
            .next_client_sequence
            .checked_add(1)
            .ok_or(KernelError::ClientSequenceOverflow)?;
        Ok(ClientEnvelope {
            protocol: Some(version()),
            match_id: Some(core::MatchId {
                value: self.match_id.clone(),
            }),
            connection_id: Some(protocol::ConnectionId {
                value: self.connection_id.clone(),
            }),
            client_message_seq: sequence,
            payload: Some(payload),
        })
    }

    pub(super) fn send_output(
        &mut self,
        envelope: &ClientEnvelope,
    ) -> Result<KernelOutput, KernelError> {
        validate_client_envelope(envelope).map_err(|error| KernelError::from_frame(&error))?;
        self.record_pending_request(envelope)?;
        // Keep Send first for existing adapters. Receipt-aware adapters collect
        // CommandSubmitted from the batch before dispatching its network effects.
        let mut effects = vec![KernelEffect::Send {
            bytes: envelope.encode_to_vec(),
        }];
        let meta = match envelope.payload.as_ref() {
            Some(client_envelope::Payload::Command(value)) => value.meta.as_ref(),
            Some(client_envelope::Payload::Decision(value)) => value.meta.as_ref(),
            _ => None,
        };
        if let Some(command_id) = meta.and_then(|meta| meta.command_id.as_ref()) {
            effects.push(KernelEffect::CommandSubmitted {
                command_id: command_id.value.to_string(),
            });
        }
        self.output_with_persistence(effects)
    }

    pub(super) fn ack_effect(&mut self) -> Result<KernelEffect, KernelError> {
        let envelope =
            self.client_envelope(client_envelope::Payload::Ack(protocol::ClientAck {
                server_message_seq: self.last_server_sequence,
                applied_revision: Some(core::StateRevision {
                    value: self.model.revision,
                }),
                applied_event: Some(core::EventSeq {
                    value: self.model.projected_event,
                }),
                projection_epoch: self.model.projection_epoch,
            }))?;
        validate_client_envelope(&envelope).map_err(|error| KernelError::from_frame(&error))?;
        Ok(KernelEffect::Send {
            bytes: envelope.encode_to_vec(),
        })
    }

    pub(super) fn validate_payload_state(
        &self,
        payload: &server_envelope::Payload,
    ) -> Result<(), KernelError> {
        let incompatible = match self.view_transport {
            super::ViewTransport::Legacy => {
                matches!(payload, server_envelope::Payload::PlayerView(_))
            }
            super::ViewTransport::PlayerView => matches!(
                payload,
                server_envelope::Payload::MtgSnapshot(_)
                    | server_envelope::Payload::Decision(_)
                    | server_envelope::Payload::Terminal(_)
            ),
        };
        if incompatible {
            return Err(KernelError::ViewTransportMismatch);
        }
        let valid = match self.model.connection {
            ConnectionStatus::Created | ConnectionStatus::Closed => false,
            ConnectionStatus::Connecting => {
                matches!(payload, server_envelope::Payload::Welcome(_))
            }
            ConnectionStatus::Reconnecting => matches!(
                payload,
                server_envelope::Payload::Welcome(_)
                    | server_envelope::Payload::Resume(_)
                    | server_envelope::Payload::PlayerError(_)
            ),
            ConnectionStatus::Active => !matches!(
                payload,
                server_envelope::Payload::Welcome(_) | server_envelope::Payload::Resume(_)
            ),
        };
        if valid {
            Ok(())
        } else {
            Err(KernelError::InvalidPayloadState)
        }
    }

    pub(super) fn validate_envelope_route(
        &self,
        envelope: &protocol::ServerEnvelope,
    ) -> Result<(), KernelError> {
        if envelope.match_id.as_ref().map(|id| id.value.as_slice())
            != Some(self.match_id.as_slice())
        {
            return Err(KernelError::WrongMatch);
        }
        if envelope
            .connection_id
            .as_ref()
            .map(|id| id.value.as_slice())
            != Some(self.connection_id.as_slice())
        {
            return Err(KernelError::WrongConnection);
        }
        Ok(())
    }

    pub(super) fn classify_server_sequence(
        &self,
        actual: u64,
        bytes: &[u8],
    ) -> Result<ServerSequence, KernelError> {
        let expected = self
            .last_server_sequence
            .checked_add(1)
            .ok_or(KernelError::ServerSequenceOverflow)?;
        if actual == expected {
            Ok(ServerSequence::Next)
        } else if actual <= self.last_server_sequence {
            match self.retained_server_frames.get(&actual) {
                Some(retained) if retained == bytes => Ok(ServerSequence::Duplicate),
                Some(_) => Err(KernelError::ConflictingServerSequence),
                None => Err(KernelError::ExpiredServerSequence),
            }
        } else {
            Ok(ServerSequence::Gap)
        }
    }

    pub(super) fn retain_server_frame(&mut self, sequence: u64, bytes: &[u8]) {
        self.retained_server_frames.insert(sequence, bytes.to_vec());
        while self.retained_server_frames.len() > MAXIMUM_RETAINED_SERVER_FINGERPRINTS
            || self
                .retained_server_frames
                .values()
                .map(Vec::len)
                .sum::<usize>()
                > MAXIMUM_RETAINED_SERVER_BYTES
        {
            let Some(oldest) = self.retained_server_frames.keys().next().copied() else {
                break;
            };
            self.retained_server_frames.remove(&oldest);
        }
    }

    pub(super) fn output(&self, effects: Vec<KernelEffect>) -> KernelOutput {
        KernelOutput {
            model: self.model.clone(),
            effects,
        }
    }
}
