use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use prost::Message;
use serde::{Deserialize, Serialize};
use vizier_protocol::vizier::{
    core::v1 as core,
    mtg::v2 as mtg,
    protocol::v1::{
        self as protocol, Capability, ClientEnvelope, ClientHello, ProtocolVersion,
        client_decision, client_envelope, server_envelope,
    },
};
use vizier_protocol::{
    FIRST_POLICY_COMMAND_ID, MTG_SCHEMA_VERSION, decode_server_frame, validate_client_envelope,
};

use crate::intent::{CombatDamageInput, TargetInput, UiIntent};
use crate::model::{ConnectionStatus, KernelEffect, KernelOutput, RenderModel};
use crate::render::{RenderError, apply_lobby, apply_snapshot};

const PROTOCOL_MAJOR: u32 = 1;
const PROTOCOL_MINOR: u32 = 1;
const MAXIMUM_RETAINED_SERVER_FINGERPRINTS: usize = 64;
const MAXIMUM_RETAINED_SERVER_BYTES: usize = 2 * 1024 * 1024;
const SESSION_CHECKPOINT_VERSION: u32 = 1;
const BROWSER_COMMAND_NAMESPACE_BIT: u64 = 1 << 62;

#[path = "kernel_command.rs"]
mod command;
mod persistence;
mod player_view;
mod player_view_text;
mod recipient_action;
#[path = "kernel_server.rs"]
mod server;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum ViewTransport {
    #[default]
    Legacy,
    PlayerView,
}

impl ViewTransport {
    #[expect(
        clippy::trivially_copy_pass_by_ref,
        reason = "serde's skip_serializing_if predicate must borrow its field"
    )]
    const fn is_legacy(&self) -> bool {
        matches!(self, Self::Legacy)
    }
    fn capabilities(self) -> BTreeSet<i32> {
        BTreeSet::from([
            Capability::Mtg as i32,
            match self {
                Self::Legacy => Capability::SnapshotFallback as i32,
                Self::PlayerView => Capability::PlayerView as i32,
            },
        ])
    }
}

#[derive(Clone)]
pub struct ClientKernel {
    match_id: Vec<u8>,
    connection_id: Vec<u8>,
    next_client_sequence: u64,
    next_command_id: u64,
    collision_recovery_command_id: Option<u64>,
    last_server_sequence: u64,
    retained_server_frames: BTreeMap<u64, Vec<u8>>,
    pending_commands: BTreeSet<u64>,
    pending_requests: BTreeMap<u64, PendingRequest>,
    decision_parent: Option<(u64, u64)>,
    unparented_decision: Option<u64>,
    actor: Option<u64>,
    resume_token: Option<Vec<u8>>,
    negotiated: Option<NegotiatedSession>,
    view_transport: ViewTransport,
    player_view_text: Option<player_view_text::TextBinding>,
    recipient_actions: Option<recipient_action::ActionBinding>,
    model: RenderModel,
}

#[derive(Clone, PartialEq)]
struct NegotiatedSession {
    selected: ProtocolVersion,
    content: protocol::ContentVersion,
    capabilities: BTreeSet<i32>,
    limits: protocol::ProtocolLimits,
    actor: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "bytes", rename_all = "snake_case")]
enum PendingRequest {
    Command(Vec<u8>),
    Decision(Vec<u8>),
}

impl ClientKernel {
    /// Creates a disconnected client kernel for one match and connection.
    ///
    /// # Errors
    ///
    /// Returns an error unless both identities contain exactly sixteen bytes.
    pub fn new(match_id: &[u8], connection_id: &[u8]) -> Result<Self, KernelError> {
        if match_id.len() != 16 {
            return Err(KernelError::InvalidMatchId);
        }
        if connection_id.len() != 16 {
            return Err(KernelError::InvalidConnectionId);
        }
        Ok(Self {
            match_id: match_id.to_vec(),
            connection_id: connection_id.to_vec(),
            next_client_sequence: 1,
            next_command_id: 1,
            collision_recovery_command_id: None,
            last_server_sequence: 0,
            retained_server_frames: BTreeMap::new(),
            pending_commands: BTreeSet::new(),
            pending_requests: BTreeMap::new(),
            decision_parent: None,
            unparented_decision: None,
            actor: None,
            resume_token: None,
            negotiated: None,
            view_transport: ViewTransport::Legacy,
            player_view_text: None,
            recipient_actions: None,
            model: RenderModel::default(),
        })
    }

    /// Creates a browser client in a nonce-derived command-ID namespace.
    ///
    /// # Errors
    ///
    /// Returns an error unless the identities and command nonce have their
    /// required fixed widths.
    pub fn new_browser(
        match_id: &[u8],
        connection_id: &[u8],
        command_nonce: &[u8],
    ) -> Result<Self, KernelError> {
        let mut kernel = Self::new(match_id, connection_id)?;
        kernel.next_command_id = browser_command_namespace(command_nonce)?;
        Ok(kernel)
    }

    #[cfg(any(feature = "wasm", test))]
    pub(crate) fn restore_browser(
        match_id: &[u8],
        connection_id: &[u8],
        checkpoint_json: &str,
        command_nonce: &[u8],
    ) -> Result<Self, KernelError> {
        let mut kernel = Self::restore(match_id, connection_id, checkpoint_json)?;
        let browser_command_id = browser_command_namespace(command_nonce)?;
        if kernel.pending_commands.is_empty() {
            kernel.next_command_id = kernel.next_command_id.max(browser_command_id);
        } else {
            kernel.collision_recovery_command_id = Some(browser_command_id);
        }
        Ok(kernel)
    }

    /// Starts protocol negotiation and returns the encoded hello effect.
    ///
    /// # Errors
    ///
    /// Returns an error unless the kernel is newly created or if its fixed
    /// hello envelope cannot be encoded.
    pub fn start(&mut self) -> Result<KernelOutput, KernelError> {
        self.start_with_admission(&[])
    }

    /// Selects the single-view wire contract before negotiation.
    ///
    /// This staging port does not enable a host or bypass its graph-coverage
    /// gate. A session cannot downgrade to legacy snapshots or separate prompts.
    ///
    /// # Errors
    /// Returns an error after negotiation has started.
    pub fn enable_player_view(&mut self) -> Result<(), KernelError> {
        if self.model.connection != ConnectionStatus::Created {
            return Err(KernelError::InvalidStartState);
        }
        self.view_transport = ViewTransport::PlayerView;
        Ok(())
    }

    /// Starts protocol negotiation with one opaque Game admission capability.
    ///
    /// # Errors
    ///
    /// Returns an error unless the kernel is newly created, the capability is
    /// empty or exactly 32 bytes, and the hello envelope can be encoded.
    pub fn start_with_admission(
        &mut self,
        admission_capability: &[u8],
    ) -> Result<KernelOutput, KernelError> {
        if self.model.connection != ConnectionStatus::Created {
            return Err(KernelError::InvalidStartState);
        }
        let mut staged = self.clone();
        staged.model.connection = ConnectionStatus::Connecting;
        let envelope = staged.client_envelope(client_envelope::Payload::Hello(ClientHello {
            minimum: Some(version()),
            maximum: Some(version()),
            capabilities: staged.view_transport.capabilities().into_iter().collect(),
            cached_content: staged
                .negotiated
                .as_ref()
                .map(|session| session.content.clone()),
            admission_capability: admission_capability.to_vec(),
        }))?;
        let output = staged.send_output(&envelope)?;
        *self = staged;
        Ok(output)
    }

    /// Applies one bounded server frame and returns ordered host effects.
    ///
    /// # Errors
    ///
    /// Returns a stable code for malformed, misrouted, or out-of-order input.
    pub fn ingest_server_frame(&mut self, bytes: &[u8]) -> Result<KernelOutput, KernelError> {
        let envelope = decode_server_frame(bytes)
            .map_err(|error| KernelError::from_frame(&error))?
            .into_inner();
        self.validate_envelope_route(&envelope)?;
        match self.classify_server_sequence(envelope.server_message_seq, bytes)? {
            ServerSequence::Duplicate => return Ok(self.output(Vec::new())),
            ServerSequence::Gap if self.is_snapshot_resume_welcome(&envelope) => {}
            ServerSequence::Gap => {
                let mut staged = self.clone();
                staged.model.connection = ConnectionStatus::Reconnecting;
                staged.expire_player_view();
                let mut effects = vec![KernelEffect::Reconnect, KernelEffect::Render];
                if staged.view_transport == ViewTransport::PlayerView {
                    effects.push(KernelEffect::InvalidatePlayerView);
                }
                let output = staged.output_with_persistence(effects)?;
                *self = staged;
                return Ok(output);
            }
            ServerSequence::Next => {}
        }
        let payload = envelope
            .payload
            .as_ref()
            .ok_or(KernelError::MissingPayload)?;
        self.validate_payload_state(payload)?;
        if matches!(
            payload,
            server_envelope::Payload::MtgSnapshot(_) | server_envelope::Payload::PlayerView(_)
        ) && self
            .negotiated
            .as_ref()
            .is_some_and(|session| bytes.len() > session.limits.maximum_snapshot_bytes as usize)
        {
            return Err(KernelError::NegotiatedSnapshotLimit);
        }
        let mut staged = self.clone();
        staged.last_server_sequence = envelope.server_message_seq;
        let revision = envelope
            .revision
            .as_ref()
            .ok_or(KernelError::MissingRevision)?
            .value;
        let command_id = envelope.command_id.as_ref().map(|value| value.value);
        let mut effects = staged.apply_server_payload(
            envelope.payload.ok_or(KernelError::MissingPayload)?,
            revision,
            command_id,
        )?;
        staged.retain_server_frame(envelope.server_message_seq, bytes);
        staged.model.pending_commands = staged.pending_commands.len();
        effects.push(KernelEffect::Render);
        let output = staged.output_with_persistence(effects)?;
        *self = staged;
        Ok(output)
    }

    /// Converts one semantic UI intention into a validated client frame.
    ///
    /// # Errors
    ///
    /// Returns a stable code for stale offers, stale decisions, invalid hashes,
    /// or an intention that requires a match view before one exists.
    pub fn apply_intent(&mut self, intent: UiIntent) -> Result<KernelOutput, KernelError> {
        let mut staged = self.clone();
        let output = staged.apply_intent_once(intent)?;
        *self = staged;
        Ok(output)
    }

    fn apply_intent_once(&mut self, intent: UiIntent) -> Result<KernelOutput, KernelError> {
        if !matches!(intent, UiIntent::Resume { .. })
            && self.model.connection != ConnectionStatus::Active
        {
            return Err(KernelError::SessionNotActive);
        }
        if matches!(intent, UiIntent::Resume { .. })
            && !matches!(
                self.model.connection,
                ConnectionStatus::Created | ConnectionStatus::Reconnecting
            )
        {
            return Err(KernelError::InvalidResumeState);
        }
        let payload = match intent {
            UiIntent::ClaimSeat {
                seat,
                deck_preset_id,
                cardpack_hash,
            } => self.claim_seat(
                seat,
                protocol::local_seat_claim::Deck::DeckPresetId(deck_preset_id),
                &cardpack_hash,
            )?,
            UiIntent::ClaimSeatWithCustomDeck {
                seat,
                cards,
                cardpack_hash,
            } => self.claim_seat(
                seat,
                protocol::local_seat_claim::Deck::CustomDeck(protocol::CustomDeck {
                    cards: cards
                        .into_iter()
                        .map(|value| mtg::CardDefinitionId { value })
                        .collect(),
                }),
                &cardpack_hash,
            )?,
            UiIntent::TakeAction {
                offer_id,
                objects,
                player,
                blocks,
                bands,
                damage_assignments,
            } => self.take_action(offer_id, objects, player, blocks, bands, damage_assignments)?,
            UiIntent::ChooseTargets {
                decision_id,
                decision_revision,
                groups,
            } => self.choose_targets(decision_id, decision_revision, groups)?,
            UiIntent::ChooseVariables {
                decision_id,
                decision_revision,
                variables,
            } => self.choose_variables(decision_id, decision_revision, variables)?,
            UiIntent::ChooseModes {
                decision_id,
                decision_revision,
                modes,
            } => self.choose_modes(decision_id, decision_revision, modes)?,
            UiIntent::ChooseValue {
                decision_id,
                decision_revision,
                domain,
                value,
            } => self.choose_value(decision_id, decision_revision, &domain, value)?,
            UiIntent::ChooseVenture {
                decision_id,
                decision_revision,
                option_index,
            } => self.choose_venture(decision_id, decision_revision, option_index)?,
            UiIntent::ChooseProliferate {
                decision_id,
                decision_revision,
                objects,
                players,
            } => self.choose_proliferate(decision_id, decision_revision, objects, players)?,
            UiIntent::ChooseObject {
                decision_id,
                decision_revision,
                object,
            } => self.choose_object(decision_id, decision_revision, object)?,
            UiIntent::ChooseTappedState {
                decision_id,
                decision_revision,
                tapped,
            } => self.choose_tapped_state(decision_id, decision_revision, tapped)?,
            UiIntent::ChooseBasicLandType {
                decision_id,
                decision_revision,
                land_type,
            } => self.choose_basic_land_type(decision_id, decision_revision, land_type)?,
            UiIntent::ChooseTextWordSubstitution {
                decision_id,
                decision_revision,
                domain,
                from,
                to,
            } => self.choose_text_word_substitution(
                decision_id,
                decision_revision,
                domain,
                from,
                to,
            )?,
            UiIntent::ChooseManaAbility {
                decision_id,
                decision_revision,
                offer_id,
            } => self.choose_mana_ability(decision_id, decision_revision, offer_id)?,
            UiIntent::ChooseDamageInterception {
                decision_id,
                decision_revision,
                option_id,
            } => self.choose_damage_interception(decision_id, decision_revision, option_id)?,
            UiIntent::ChooseReplacement {
                decision_id,
                decision_revision,
                option_id,
            } => self.choose_replacement(decision_id, decision_revision, option_id)?,
            UiIntent::ChooseObjectGroup {
                decision_id,
                decision_revision,
                objects,
            } => self.choose_object_group(decision_id, decision_revision, objects)?,
            UiIntent::ChooseTriggerOrder {
                decision_id,
                decision_revision,
                order,
            } => self.choose_trigger_order(decision_id, decision_revision, order)?,
            UiIntent::ChooseComponent {
                decision_id,
                decision_revision,
                component,
            } => self.choose_component(decision_id, decision_revision, component)?,
            UiIntent::ChooseDiscardPlacement {
                decision_id,
                decision_revision,
                library_top,
            } => self.choose_discard_placement(decision_id, decision_revision, library_top)?,
            UiIntent::ChoosePayment {
                assist_player,
                assist_amount,
                decision_id,
                decision_revision,
                choice,
                payment_offer_ids,
                phyrexian_life,
                counter_payments,
                floating_assignments,
                prospective_sources,
            } => self.choose_payment(
                (decision_id, decision_revision),
                choice,
                payment_offer_ids,
                phyrexian_life,
                (assist_player, assist_amount),
                (counter_payments, floating_assignments, prospective_sources),
            )?,
            UiIntent::CancelDecision {
                decision_id,
                decision_revision,
            } => self.cancel_decision(decision_id, decision_revision)?,
            UiIntent::UpdateStops {
                revision,
                phase_stops,
                conditions,
                auto_pass_without_useful_action,
            } => client_envelope::Payload::StopProfile(protocol::StopProfileUpdate {
                profile: Some(protocol::StopProfile {
                    revision,
                    phase_stops: phase_stops
                        .into_iter()
                        .map(|stop| protocol::PhaseStop {
                            turn: stop.turn,
                            phase: stop.phase,
                            step: stop.step,
                        })
                        .collect(),
                    conditions,
                    auto_pass_without_useful_action,
                }),
            }),
            UiIntent::YieldPriority {
                yield_id,
                yield_kind,
                turn,
                phase,
                step,
            } => client_envelope::Payload::YieldPriority(protocol::YieldPriority {
                yield_id: Some(protocol::YieldId { value: yield_id }),
                kind: yield_kind,
                turn,
                phase,
                step,
            }),
            UiIntent::Resume { resume_token } => self.resume(&resume_token)?,
        };
        let envelope = self.client_envelope(payload)?;
        self.send_output(&envelope)
    }

    #[must_use]
    pub fn transport_closed(&mut self) -> KernelOutput {
        if self.model.connection == ConnectionStatus::Closed {
            return self.output(Vec::new());
        }
        self.model.connection = ConnectionStatus::Reconnecting;
        self.expire_player_view();
        let mut effects = vec![KernelEffect::Reconnect, KernelEffect::Render];
        if self.view_transport == ViewTransport::PlayerView {
            effects.push(KernelEffect::InvalidatePlayerView);
        }
        self.output(effects)
    }

    #[must_use]
    pub fn model(&self) -> &RenderModel {
        &self.model
    }

    fn apply_server_payload(
        &mut self,
        payload: server_envelope::Payload,
        revision: u64,
        command_id: Option<u64>,
    ) -> Result<Vec<KernelEffect>, KernelError> {
        match payload {
            server_envelope::Payload::Welcome(welcome) => self.apply_welcome(welcome),
            server_envelope::Payload::MtgSnapshot(payload) => {
                let snapshot = payload.snapshot.ok_or(KernelError::MissingSnapshot)?;
                self.apply_match_snapshot(&snapshot, revision)?;
                Ok(vec![self.ack_effect()?])
            }
            server_envelope::Payload::PlayerView(payload) => {
                self.apply_player_view(&payload.view, revision)?;
                Ok(vec![
                    KernelEffect::AcceptedPlayerView {
                        bytes: payload.view,
                        delivery: self.last_server_sequence.to_string(),
                    },
                    self.ack_effect()?,
                ])
            }
            server_envelope::Payload::LocalLobby(lobby) => {
                self.model.revision = revision;
                apply_lobby(&mut self.model, lobby);
                Ok(Vec::new())
            }
            server_envelope::Payload::StopProfile(state) => self.apply_stop_profile(state),
            server_envelope::Payload::CommandCommitted(_) => {
                self.apply_command_receipt(command_id, revision, None)
            }
            server_envelope::Payload::CommandRejected(rejection) => {
                self.apply_command_receipt(command_id, revision, Some(rejection.code))
            }
            server_envelope::Payload::Resume(resume) => self.apply_resume_result(resume),
            server_envelope::Payload::Terminal(result) => {
                self.model.terminal = Some(crate::model::RenderTerminal {
                    winners: result
                        .winners
                        .into_iter()
                        .map(|player| player.value)
                        .collect(),
                    reason: result.reason,
                });
                Ok(Vec::new())
            }
            server_envelope::Payload::PlayerError(error) => {
                self.model.error = Some(error.code);
                Ok(Vec::new())
            }
            server_envelope::Payload::Decision(request) => {
                self.apply_decision_request(request)?;
                Ok(Vec::new())
            }
            server_envelope::Payload::CommandReceived(_) => Ok(Vec::new()),
        }
    }

    fn apply_welcome(
        &mut self,
        welcome: protocol::ServerWelcome,
    ) -> Result<Vec<KernelEffect>, KernelError> {
        let selected = welcome.selected.ok_or(KernelError::MissingVersion)?;
        if selected != version() {
            return Err(KernelError::IncompatibleVersion);
        }
        let content = welcome.content.ok_or(KernelError::MissingContent)?;
        let cardpack_hash = content
            .cardpack_hash
            .as_ref()
            .ok_or(KernelError::MissingCardpackHash)?
            .value
            .clone();
        if cardpack_hash.len() != 32 {
            return Err(KernelError::InvalidCardpackHash);
        }
        let capabilities = welcome.capabilities.into_iter().collect::<BTreeSet<_>>();
        if capabilities != self.view_transport.capabilities() {
            return Err(KernelError::MissingRequiredCapability);
        }
        let limits = welcome.limits.ok_or(KernelError::MissingLimits)?;
        let actor = welcome.actor.ok_or(KernelError::MissingActor)?.value;
        if actor == 0 {
            return Err(KernelError::InvalidActor);
        }
        let negotiated = NegotiatedSession {
            selected,
            content,
            capabilities,
            limits,
            actor,
        };
        if self
            .negotiated
            .as_ref()
            .is_some_and(|current| current != &negotiated)
        {
            return Err(KernelError::NegotiatedSessionChanged);
        }
        self.model.cardpack_hash = Some(encode_hex(&cardpack_hash));
        self.actor = Some(actor);
        self.negotiated = Some(negotiated);
        self.resume_token = Some(welcome.resume_token.clone());
        if self.model.connection == ConnectionStatus::Connecting {
            self.model.connection = ConnectionStatus::Active;
        }
        Ok(vec![KernelEffect::PersistResumeToken {
            bytes: welcome.resume_token,
        }])
    }

    fn apply_match_snapshot(
        &mut self,
        snapshot: &mtg::MagicViewSnapshot,
        envelope_revision: u64,
    ) -> Result<(), KernelError> {
        let previous_revision = self.model.revision;
        let revision = snapshot
            .revision
            .as_ref()
            .ok_or(KernelError::MissingRevision)?
            .value;
        if snapshot.schema_version != MTG_SCHEMA_VERSION || revision != envelope_revision {
            return Err(KernelError::InvalidSnapshot);
        }
        if self.model.projection_epoch > snapshot.projection_epoch
            || (self.model.projection_epoch == snapshot.projection_epoch
                && self.model.revision > revision)
        {
            return Err(KernelError::StaleSnapshot);
        }
        apply_snapshot(&mut self.model, snapshot).map_err(KernelError::Render)?;
        self.model.decision_parent = None;
        let projected_decision = self.model.decision.as_ref().map(|decision| decision.id);
        if revision > previous_revision
            && projected_decision.is_none()
            && self.decision_parent.is_none()
            && !self.pending_commands.is_empty()
        {
            // A command can hand its decision to another viewer. That viewer
            // submits the terminal answer, so this connection receives the
            // advanced snapshot but no CommandCommitted envelope. The newer
            // authoritative revision is the terminal acknowledgement for the
            // original viewer.
            self.pending_commands.clear();
            self.pending_requests.clear();
            if let Some(recovery) = self.collision_recovery_command_id.take() {
                self.next_command_id = self.next_command_id.max(recovery);
            }
        }
        if projected_decision.is_some_and(|decision| {
            self.decision_parent
                .is_none_or(|(parent, _)| decision != parent)
        }) {
            // A snapshot projects the authoritative decision state, but only
            // the following DecisionRequest identifies the command it resumes.
            // Keep the projection non-actionable during that frame boundary.
            self.unparented_decision = projected_decision;
            self.model.decision = None;
        } else {
            self.unparented_decision = None;
        }
        self.model.error = None;
        Ok(())
    }

    fn apply_stop_profile(
        &mut self,
        state: protocol::StopProfileState,
    ) -> Result<Vec<KernelEffect>, KernelError> {
        let profile = state.acknowledged.ok_or(KernelError::MissingStopProfile)?;
        self.model.stop_profile_revision = Some(profile.revision);
        let rendered = crate::model::RenderStopProfile {
            revision: profile.revision,
            phase_stops: profile
                .phase_stops
                .into_iter()
                .map(|stop| crate::model::RenderPhaseStop {
                    turn: stop.turn,
                    phase: stop.phase,
                    step: stop.step,
                })
                .collect(),
            conditions: profile.conditions,
            auto_pass_without_useful_action: profile.auto_pass_without_useful_action,
        };
        self.model.stop_profile = Some(rendered.clone());
        self.model.active_yield_id = state.active_yield_id.map(|value| value.value);
        Ok(vec![KernelEffect::PersistStopProfile {
            json: serde_json::to_string(&rendered)
                .map_err(KernelError::StopProfileSerialization)?,
        }])
    }

    fn apply_resume_result(
        &mut self,
        result: protocol::ResumeResult,
    ) -> Result<Vec<KernelEffect>, KernelError> {
        let mode = protocol::ResumeMode::try_from(result.mode)
            .map_err(|_| KernelError::UnknownResumeMode)?;
        if mode == protocol::ResumeMode::Rejected {
            let code = result
                .rejection_code
                .unwrap_or_else(|| "resume_rejected".to_owned());
            self.model.connection = ConnectionStatus::Closed;
            self.model.error = Some(code.clone());
            return Ok(vec![KernelEffect::Close { code }]);
        }
        if self.view_transport == ViewTransport::PlayerView
            && mode != protocol::ResumeMode::Snapshot
        {
            return Err(KernelError::ViewTransportMismatch);
        }
        self.model.connection = ConnectionStatus::Active;
        self.resume_token = Some(result.rotated_resume_token.clone());
        let mut effects = vec![KernelEffect::PersistResumeToken {
            bytes: result.rotated_resume_token,
        }];
        effects.extend(self.retry_pending_effects()?);
        Ok(effects)
    }

    fn finish_command(
        &mut self,
        command_id: Option<u64>,
        rejection: Option<String>,
    ) -> Result<(), KernelError> {
        let command_id = command_id.ok_or(KernelError::MissingCommandId)?;
        if !self.pending_commands.remove(&command_id) {
            return Err(KernelError::UnknownCommandId);
        }
        self.pending_requests.remove(&command_id);
        if self
            .decision_parent
            .is_some_and(|(_, parent)| parent == command_id)
        {
            self.decision_parent = None;
            if self.view_transport == ViewTransport::Legacy {
                self.model.decision = None;
                self.model.decision_parent = None;
            }
        }
        let identity_collision = rejection.as_deref() == Some("command_id_payload_mismatch");
        if (identity_collision || self.pending_commands.is_empty())
            && let Some(recovery) = self.collision_recovery_command_id.take()
        {
            self.next_command_id = self.next_command_id.max(recovery);
        }
        if identity_collision {
            self.model.error = Some("action_identity_recovered_retry".to_owned());
        } else {
            self.model.error = rejection;
        }
        Ok(())
    }

    fn apply_command_receipt(
        &mut self,
        command_id: Option<u64>,
        revision: u64,
        rejection: Option<String>,
    ) -> Result<Vec<KernelEffect>, KernelError> {
        let expired = self.view_transport == ViewTransport::PlayerView
            && (revision > self.model.revision
                || self
                    .decision_parent
                    .is_some_and(|(_, parent)| Some(parent) == command_id));
        self.finish_command(command_id, rejection.clone())?;
        let mut effects = vec![KernelEffect::CommandReceipt {
            command_id: command_id.ok_or(KernelError::MissingCommandId)?.to_string(),
            revision,
            rejection,
        }];
        if expired {
            self.expire_player_view();
            effects.push(KernelEffect::InvalidatePlayerView);
        }
        Ok(effects)
    }

    fn apply_decision_request(
        &mut self,
        request: protocol::DecisionRequest,
    ) -> Result<(), KernelError> {
        let parent = request
            .parent_command_id
            .ok_or(KernelError::MissingParentCommand)?
            .value;
        let protocol::decision_request::Decision::Mtg(value) =
            request.decision.ok_or(KernelError::MissingDecision)?;
        let decision_id = value.decision.ok_or(KernelError::MissingDecisionId)?.value;
        let rendered = crate::render::render_decision(&value).map_err(KernelError::Render)?;
        if let Some(open) = &self.model.decision {
            if open.id == rendered.id && open.revision > rendered.revision {
                return Err(KernelError::StaleDecisionRequest);
            }
            if open.id == rendered.id && open.revision == rendered.revision && open != &rendered {
                return Err(KernelError::ConflictingDecisionRequest);
            }
        }
        if !self.pending_commands.contains(&parent) {
            let projected = self
                .model
                .decision
                .as_ref()
                .map(|decision| decision.id)
                .or(self.unparented_decision);
            if projected != Some(decision_id) {
                return Err(KernelError::UnknownParentCommand);
            }
            self.observe_decision_parent(parent);
        }
        self.unparented_decision = None;
        self.decision_parent = Some((decision_id, parent));
        self.model.decision = Some(rendered);
        Ok(())
    }

    fn observe_decision_parent(&mut self, parent: u64) {
        self.pending_commands.retain(|command| {
            *command < FIRST_POLICY_COMMAND_ID
                || *command == parent
                || self.pending_requests.contains_key(command)
        });
        self.pending_commands.insert(parent);
        if parent < FIRST_POLICY_COMMAND_ID {
            self.next_command_id = self.next_command_id.max(parent + 1);
        }
    }
}

fn browser_command_namespace(command_nonce: &[u8]) -> Result<u64, KernelError> {
    let bytes: [u8; 8] = command_nonce
        .try_into()
        .map_err(|_| KernelError::InvalidCommandNonce)?;
    Ok(
        (u64::from_le_bytes(bytes) & (BROWSER_COMMAND_NAMESPACE_BIT - 1))
            | BROWSER_COMMAND_NAMESPACE_BIT,
    )
}

fn encode_combat_damage(
    value: CombatDamageInput,
) -> Result<mtg::CombatDamageDivision, KernelError> {
    use mtg::combat_damage_division::Recipient;
    let recipient = match value.recipient {
        TargetInput::Object(object) => Recipient::Object(core::ViewHandle { value: object }),
        TargetInput::Player(player) => Recipient::Player(core::PlayerId { value: player }),
        TargetInput::Team(_) => return Err(KernelError::InvalidCombatDamageTarget),
    };
    Ok(mtg::CombatDamageDivision {
        source: Some(core::ViewHandle {
            value: value.source,
        }),
        recipient: Some(recipient),
        amount: value.amount,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ServerSequence {
    Next,
    Duplicate,
    Gap,
}

fn encode_target(value: TargetInput) -> mtg::ViewerTarget {
    use mtg::viewer_target::Kind;
    mtg::ViewerTarget {
        kind: Some(match value {
            TargetInput::Player(value) => Kind::Player(core::PlayerId { value }),
            TargetInput::Object(value) => Kind::Object(core::ViewHandle { value }),
            TargetInput::Team(value) => Kind::Team(mtg::TeamId { value }),
        }),
    }
}

fn decode_hex(value: &str, bytes: usize) -> Result<Vec<u8>, KernelError> {
    if value.len() != bytes.saturating_mul(2) {
        return Err(KernelError::InvalidHexLength);
    }
    value
        .as_bytes()
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| {
            let high = hex_digit(pair[0]).ok_or(KernelError::InvalidHex)?;
            let low = hex_digit(pair[1]).ok_or(KernelError::InvalidHex)?;
            Ok((high << 4) | low)
        })
        .collect()
}

fn encode_hex(value: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut output = String::with_capacity(value.len().saturating_mul(2));
    for byte in value {
        output.push(char::from(DIGITS[usize::from(byte >> 4)]));
        output.push(char::from(DIGITS[usize::from(byte & 0x0f)]));
    }
    output
}

const fn hex_digit(value: u8) -> Option<u8> {
    match value {
        b'0'..=b'9' => Some(value - b'0'),
        b'a'..=b'f' => Some(value - b'a' + 10),
        b'A'..=b'F' => Some(value - b'A' + 10),
        _ => None,
    }
}

const fn version() -> ProtocolVersion {
    ProtocolVersion {
        major: PROTOCOL_MAJOR,
        minor: PROTOCOL_MINOR,
    }
}

#[derive(Debug)]
pub enum KernelError {
    Frame(vizier_protocol::FrameError),
    Render(RenderError),
    CardpackMismatch,
    ClientSequenceOverflow,
    CommandIdOverflow,
    ConflictingDecisionRequest,
    ConflictingServerSequence,
    DecisionNotCancelable,
    ExpiredServerSequence,
    IncompatibleVersion,
    InvalidActor,
    InvalidCardpackHash,
    InvalidCombatDamageTarget,
    InvalidCommandNonce,
    InvalidConnectionId,
    InvalidHex,
    InvalidHexLength,
    InvalidMatchId,
    InvalidPayloadState,
    InvalidPendingCommand(prost::DecodeError),
    InvalidPendingDecision(prost::DecodeError),
    InvalidResumeState,
    InvalidSessionCheckpoint,
    SessionCheckpointDecode(serde_json::Error),
    InvalidSnapshot,
    InvalidPlayerView,
    InvalidPlayerViewText,
    InvalidRecipientAction,
    ViewTransportMismatch,
    InvalidStartState,
    MatchNotStarted,
    MissingActor,
    MissingCardpackHash,
    MissingCommandId,
    MissingContent,
    MissingDecision,
    MissingDecisionId,
    MissingDecisionParent,
    MissingLimits,
    MissingNegotiatedContent,
    MissingNegotiatedSession,
    MissingParentCommand,
    MissingPlayerViewDelivery,
    MissingPayload,
    MissingRequiredCapability,
    MissingRevision,
    MissingSnapshot,
    MissingStopProfile,
    MissingVersion,
    NegotiatedSessionChanged,
    NegotiatedSnapshotLimit,
    PendingCommandIdMismatch,
    PendingCommandLimit,
    ServerSequenceOverflow,
    SessionCheckpointIdentityMismatch,
    SessionCheckpointSerialization(serde_json::Error),
    SessionCheckpointTooLarge,
    SessionNotActive,
    StaleDecision,
    StaleDecisionRequest,
    StaleOffer,
    StaleSnapshot,
    StopProfileSerialization(serde_json::Error),
    UnknownCommandId,
    UnknownParentCommand,
    UnknownResumeMode,
    UnsupportedSessionCheckpoint,
    WrongConnection,
    WrongMatch,
}

impl KernelError {
    #[must_use]
    pub const fn code(&self) -> &'static str {
        match self {
            Self::Frame(error) => error.code(),
            Self::Render(_) | Self::InvalidSnapshot => "invalid_snapshot",
            Self::InvalidPlayerView => "invalid_player_view",
            Self::InvalidPlayerViewText => "invalid_player_view_text",
            Self::InvalidRecipientAction => "invalid_recipient_action",
            Self::ViewTransportMismatch => "view_transport_mismatch",
            Self::CardpackMismatch => "cardpack_mismatch",
            Self::ClientSequenceOverflow => "client_sequence_overflow",
            Self::CommandIdOverflow => "command_id_overflow",
            Self::ConflictingDecisionRequest => "conflicting_decision_request",
            Self::ConflictingServerSequence => "conflicting_server_sequence",
            Self::DecisionNotCancelable => "decision_not_cancelable",
            Self::ExpiredServerSequence => "expired_server_sequence",
            Self::IncompatibleVersion => "incompatible_version",
            Self::InvalidActor => "invalid_actor",
            Self::InvalidCardpackHash => "invalid_cardpack_hash",
            Self::InvalidCombatDamageTarget => "invalid_combat_damage_target",
            Self::InvalidCommandNonce => "invalid_command_nonce",
            Self::InvalidConnectionId => "invalid_connection_id",
            Self::InvalidHex => "invalid_hex",
            Self::InvalidHexLength => "invalid_hex_length",
            Self::InvalidMatchId => "invalid_match_id",
            Self::InvalidPayloadState => "invalid_payload_state",
            Self::InvalidPendingCommand(_) => "invalid_pending_command",
            Self::InvalidPendingDecision(_) => "invalid_pending_decision",
            Self::InvalidResumeState => "invalid_resume_state",
            Self::InvalidSessionCheckpoint | Self::SessionCheckpointDecode(_) => {
                "invalid_session_checkpoint"
            }
            Self::InvalidStartState => "invalid_start_state",
            Self::MatchNotStarted => "match_not_started",
            Self::MissingActor => "missing_actor",
            Self::MissingCardpackHash => "missing_cardpack_hash",
            Self::MissingCommandId => "missing_command_id",
            Self::MissingContent => "missing_content",
            Self::MissingDecision => "missing_decision",
            Self::MissingDecisionId => "missing_decision_id",
            Self::MissingDecisionParent => "missing_decision_parent",
            Self::MissingLimits => "missing_limits",
            Self::MissingNegotiatedContent => "missing_negotiated_content",
            Self::MissingNegotiatedSession => "missing_negotiated_session",
            Self::MissingParentCommand => "missing_parent_command",
            Self::MissingPlayerViewDelivery => "missing_player_view_delivery",
            Self::MissingPayload => "missing_payload",
            Self::MissingRequiredCapability => "missing_required_capability",
            Self::MissingRevision => "missing_revision",
            Self::MissingSnapshot => "missing_snapshot",
            Self::MissingStopProfile => "missing_stop_profile",
            Self::MissingVersion => "missing_version",
            Self::NegotiatedSessionChanged => "negotiated_session_changed",
            Self::NegotiatedSnapshotLimit => "negotiated_snapshot_limit",
            Self::PendingCommandIdMismatch => "pending_command_id_mismatch",
            Self::PendingCommandLimit => "pending_command_limit",
            Self::ServerSequenceOverflow => "server_sequence_overflow",
            Self::SessionCheckpointIdentityMismatch => "session_checkpoint_identity_mismatch",
            Self::SessionCheckpointSerialization(_) => "session_checkpoint_serialization",
            Self::SessionCheckpointTooLarge => "session_checkpoint_too_large",
            Self::SessionNotActive => "session_not_active",
            Self::StaleDecision => "stale_decision",
            Self::StaleDecisionRequest => "stale_decision_request",
            Self::StaleOffer => "stale_offer",
            Self::StaleSnapshot => "stale_snapshot",
            Self::StopProfileSerialization(_) => "stop_profile_serialization",
            Self::UnknownCommandId => "unknown_command_id",
            Self::UnknownParentCommand => "unknown_parent_command",
            Self::UnknownResumeMode => "unknown_resume_mode",
            Self::UnsupportedSessionCheckpoint => "unsupported_session_checkpoint",
            Self::WrongConnection => "wrong_connection",
            Self::WrongMatch => "wrong_match",
        }
    }

    fn from_frame(error: &vizier_protocol::FrameError) -> Self {
        Self::Frame(error.clone())
    }
}

impl fmt::Display for KernelError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.code())
    }
}

impl std::error::Error for KernelError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Frame(error) => Some(error),
            Self::Render(error) => Some(error),
            Self::InvalidPendingCommand(error) | Self::InvalidPendingDecision(error) => Some(error),
            Self::SessionCheckpointDecode(error)
            | Self::SessionCheckpointSerialization(error)
            | Self::StopProfileSerialization(error) => Some(error),
            _ => None,
        }
    }
}
