use std::fmt;

use prost::Message;

use crate::public_mtg;
use crate::vizier::{core::v1 as core, mtg::v2 as mtg, protocol::v1 as wire};

pub const MAXIMUM_CLIENT_FRAME_BYTES: usize = 32 * 1024;
pub const MAXIMUM_SERVER_FRAME_BYTES: usize = 1024 * 1024;
pub const MAXIMUM_CUSTOM_DECK_CARDS: usize = 1_000;
/// First command ID reserved for commands initiated by host priority policy.
pub const FIRST_POLICY_COMMAND_ID: u64 = 1 << 63;
const PROTOCOL_MAJOR: u32 = 1;
const PROTOCOL_MINOR: u32 = 1;
const ID_BYTES: usize = 16;
const TOKEN_BYTES: usize = 32;

#[path = "frame_helpers.rs"]
mod helpers;

use helpers::{exact_bytes, required, required_positive_command, required_ref, validate_meta};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameErrorKind {
    CollectionTooLarge,
    DuplicateKey,
    EmptyCollection,
    FrameTooLarge,
    IncompatibleVersion,
    InvalidActor,
    InvalidAmount,
    InvalidCombat,
    InvalidCommandId,
    InvalidCount,
    InvalidCounter,
    InvalidCursor,
    InvalidDeckPreset,
    InvalidError,
    InvalidId,
    InvalidLength,
    InvalidLimits,
    InvalidLobby,
    InvalidPermanent,
    InvalidPhaseStep,
    InvalidPlayer,
    InvalidRange,
    InvalidReference,
    InvalidResume,
    InvalidResumeToken,
    InvalidSequence,
    InvalidShape,
    InvalidStopProfile,
    InvalidTerminal,
    InvalidText,
    InvalidValue,
    InvalidYield,
    InvalidYieldId,
    MalformedProtobuf,
    MissingField,
    StaleCursor,
    UnknownEnum,
    UnknownHandle,
    UnsupportedVersion,
    WrongMatch,
}

impl FrameErrorKind {
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::CollectionTooLarge => "collection_too_large",
            Self::DuplicateKey => "duplicate_key",
            Self::EmptyCollection => "empty_collection",
            Self::FrameTooLarge => "frame_too_large",
            Self::IncompatibleVersion => "incompatible_version",
            Self::InvalidActor => "invalid_actor",
            Self::InvalidAmount => "invalid_amount",
            Self::InvalidCombat => "invalid_combat",
            Self::InvalidCommandId => "invalid_command_id",
            Self::InvalidCount => "invalid_count",
            Self::InvalidCounter => "invalid_counter",
            Self::InvalidCursor => "invalid_cursor",
            Self::InvalidDeckPreset => "invalid_deck_preset",
            Self::InvalidError => "invalid_error",
            Self::InvalidId => "invalid_id",
            Self::InvalidLength => "invalid_length",
            Self::InvalidLimits => "invalid_limits",
            Self::InvalidLobby => "invalid_lobby",
            Self::InvalidPermanent => "invalid_permanent",
            Self::InvalidPhaseStep => "invalid_phase_step",
            Self::InvalidPlayer => "invalid_player",
            Self::InvalidRange => "invalid_range",
            Self::InvalidReference => "invalid_reference",
            Self::InvalidResume => "invalid_resume",
            Self::InvalidResumeToken => "invalid_resume_token",
            Self::InvalidSequence => "invalid_sequence",
            Self::InvalidShape => "invalid_shape",
            Self::InvalidStopProfile => "invalid_stop_profile",
            Self::InvalidTerminal => "invalid_terminal",
            Self::InvalidText => "invalid_text",
            Self::InvalidValue => "invalid_value",
            Self::InvalidYield => "invalid_yield",
            Self::InvalidYieldId => "invalid_yield_id",
            Self::MalformedProtobuf => "malformed_protobuf",
            Self::MissingField => "missing_field",
            Self::StaleCursor => "stale_cursor",
            Self::UnknownEnum => "unknown_enum",
            Self::UnknownHandle => "unknown_handle",
            Self::UnsupportedVersion => "unsupported_version",
            Self::WrongMatch => "wrong_match",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrameError {
    pub kind: FrameErrorKind,
    pub detail: String,
    source: Option<prost::DecodeError>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ValidatedClientEnvelope(wire::ClientEnvelope);

impl ValidatedClientEnvelope {
    #[must_use]
    pub fn into_inner(self) -> wire::ClientEnvelope {
        self.0
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ValidatedServerEnvelope(wire::ServerEnvelope);

impl ValidatedServerEnvelope {
    #[must_use]
    pub fn into_inner(self) -> wire::ServerEnvelope {
        self.0
    }
}

impl FrameError {
    pub(crate) fn new(kind: FrameErrorKind, detail: impl Into<String>) -> Self {
        Self {
            kind,
            detail: detail.into(),
            source: None,
        }
    }

    pub(crate) fn malformed(source: prost::DecodeError) -> Self {
        Self {
            kind: FrameErrorKind::MalformedProtobuf,
            detail: source.to_string(),
            source: Some(source),
        }
    }

    #[must_use]
    pub const fn code(&self) -> &'static str {
        self.kind.code()
    }
}

impl fmt::Display for FrameError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}: {}", self.code(), self.detail)
    }
}

impl std::error::Error for FrameError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        self.source
            .as_ref()
            .map(|source| source as &(dyn std::error::Error + 'static))
    }
}

/// Decodes and validates one client WebSocket payload.
///
/// # Errors
///
/// Returns a bounded protocol error when the frame is oversized, malformed, or
/// violates a version-1 envelope invariant.
pub fn decode_client_frame(bytes: &[u8]) -> Result<ValidatedClientEnvelope, FrameError> {
    if bytes.len() > MAXIMUM_CLIENT_FRAME_BYTES {
        return Err(FrameError::new(
            FrameErrorKind::FrameTooLarge,
            "client frame exceeds 32 KiB",
        ));
    }
    let message = wire::ClientEnvelope::decode(bytes).map_err(FrameError::malformed)?;
    validate_client_envelope(&message)?;
    Ok(ValidatedClientEnvelope(message))
}

/// Decodes and validates one server WebSocket payload for protocol tests and
/// trusted gateways.
///
/// # Errors
///
/// Returns a bounded protocol error when the frame is oversized, malformed, or
/// violates a version-1 envelope invariant.
pub fn decode_server_frame(bytes: &[u8]) -> Result<ValidatedServerEnvelope, FrameError> {
    if bytes.len() > MAXIMUM_SERVER_FRAME_BYTES {
        return Err(FrameError::new(
            FrameErrorKind::FrameTooLarge,
            "server frame exceeds 1 MiB",
        ));
    }
    let message = wire::ServerEnvelope::decode(bytes).map_err(FrameError::malformed)?;
    validate_server_envelope(&message)?;
    Ok(ValidatedServerEnvelope(message))
}

/// Validates a decoded client envelope before actor admission.
///
/// # Errors
///
/// Returns a stable error code and player-safe detail for invalid envelopes.
pub fn validate_client_envelope(value: &wire::ClientEnvelope) -> Result<(), FrameError> {
    validate_common(
        value.protocol.as_ref(),
        value.match_id.as_ref(),
        value.connection_id.as_ref(),
        value.client_message_seq,
    )?;
    match value.payload.as_ref() {
        Some(wire::client_envelope::Payload::Hello(hello)) => validate_hello(hello),
        Some(wire::client_envelope::Payload::Command(command)) => {
            nonzero_delivery(command.player_view_delivery)?;
            validate_meta(value.match_id.as_ref(), command.meta.as_ref())?;
            required(&command.last_applied_event, "command.last_applied_event")?;
            match command.game.as_ref() {
                Some(wire::client_command::Game::Mtg(mtg)) => public_mtg::validate_command(mtg),
                None => Err(FrameError::new(
                    FrameErrorKind::MissingField,
                    "command game payload is required",
                )),
            }
        }
        Some(wire::client_envelope::Payload::Decision(decision)) => {
            nonzero_delivery(decision.player_view_delivery)?;
            validate_meta(value.match_id.as_ref(), decision.meta.as_ref())?;
            required(&decision.last_applied_event, "decision.last_applied_event")?;
            match decision.answer.as_ref() {
                Some(wire::client_decision::Answer::MtgTargets(value)) => {
                    public_mtg::validate_target_answer(value)?;
                }
                Some(wire::client_decision::Answer::MtgPayment(value)) => {
                    public_mtg::validate_payment_answer(value)?;
                }
                Some(wire::client_decision::Answer::MtgVariables(value)) => {
                    public_mtg::validate_variable_answer(value)?;
                }
                Some(wire::client_decision::Answer::MtgModes(value)) => {
                    public_mtg::validate_mode_answer(value)?;
                }
                Some(wire::client_decision::Answer::MtgVenture(value)) => {
                    public_mtg::validate_venture_answer(value)?;
                }
                Some(wire::client_decision::Answer::MtgProliferate(value)) => {
                    public_mtg::validate_proliferate_answer(value)?;
                }
                Some(wire::client_decision::Answer::MtgValue(value)) => {
                    public_mtg::validate_value_answer(value)?;
                }
                Some(wire::client_decision::Answer::MtgObject(value)) => {
                    public_mtg::validate_object_answer(value)?;
                }
                Some(wire::client_decision::Answer::MtgTapState(value)) => {
                    public_mtg::validate_tap_state_answer(value)?;
                }
                Some(wire::client_decision::Answer::MtgBasicLandType(value)) => {
                    public_mtg::validate_basic_land_type_answer(value)?;
                }
                Some(wire::client_decision::Answer::MtgTextWordSubstitution(value)) => {
                    public_mtg::validate_text_word_substitution_answer(value)?;
                }
                Some(wire::client_decision::Answer::MtgManaAbility(value)) => {
                    public_mtg::validate_mana_ability_answer(value)?;
                }
                Some(wire::client_decision::Answer::MtgDamageInterception(value)) => {
                    public_mtg::validate_damage_interception_answer(value)?;
                }
                Some(wire::client_decision::Answer::MtgReplacement(value)) => {
                    public_mtg::validate_replacement_answer(value)?;
                }
                Some(wire::client_decision::Answer::MtgObjectGroup(value)) => {
                    public_mtg::validate_object_group_answer(value)?;
                }
                Some(wire::client_decision::Answer::MtgTriggerOrder(value)) => {
                    public_mtg::validate_trigger_order_answer(value)?;
                }
                Some(wire::client_decision::Answer::MtgComponent(value)) => {
                    public_mtg::validate_component_answer(value)?;
                }
                Some(wire::client_decision::Answer::MtgDiscardPlacement(value)) => {
                    public_mtg::validate_discard_placement_answer(value)?;
                }
                Some(wire::client_decision::Answer::Cancel(value)) => {
                    public_mtg::validate_cancellation(value)?;
                }
                None => {
                    return Err(FrameError::new(
                        FrameErrorKind::MissingField,
                        "decision answer is required",
                    ));
                }
            }
            Ok(())
        }
        Some(wire::client_envelope::Payload::Ack(ack)) => {
            if ack.server_message_seq == 0 || ack.projection_epoch == 0 {
                return Err(FrameError::new(
                    FrameErrorKind::InvalidCursor,
                    "acknowledgment cursors must be positive",
                ));
            }
            required(&ack.applied_revision, "ack.applied_revision")?;
            required(&ack.applied_event, "ack.applied_event")?;
            Ok(())
        }
        Some(wire::client_envelope::Payload::Resume(resume)) => {
            if resume.resume_token.len() != TOKEN_BYTES {
                return Err(FrameError::new(
                    FrameErrorKind::InvalidResumeToken,
                    "resume token must contain exactly 32 bytes",
                ));
            }
            let revision = required(&resume.applied_revision, "resume.applied_revision")?.value;
            let event = required(&resume.applied_event, "resume.applied_event")?.value;
            if resume.projection_epoch == 0 && (revision != 0 || event != 0) {
                return Err(FrameError::new(
                    FrameErrorKind::InvalidCursor,
                    "a missing projection epoch requires empty projection cursors",
                ));
            }
            Ok(())
        }
        Some(wire::client_envelope::Payload::LocalSeatClaim(claim)) => {
            validate_local_seat(claim.seat)?;
            validate_deck_selection(claim.deck.as_ref())?;
            exact_bytes(
                &required(&claim.cardpack_hash, "seat_claim.cardpack_hash")?.value,
                32,
                "seat_claim.cardpack_hash",
            )
        }
        Some(wire::client_envelope::Payload::StopProfile(update)) => {
            validate_stop_profile(required(&update.profile, "stop_profile.profile")?)
        }
        Some(wire::client_envelope::Payload::YieldPriority(request)) => {
            if required(&request.yield_id, "yield.yield_id")?.value == 0 {
                return Err(FrameError::new(
                    FrameErrorKind::InvalidYield,
                    "yield ID must be positive",
                ));
            }
            validate_enum(request.kind, &wire::YieldKind::Unspecified, "yield kind")?;
            validate_enum(
                request.turn,
                &wire::TurnRelation::Unspecified,
                "turn relation",
            )?;
            validate_yield(request)
        }
        None => Err(FrameError::new(
            FrameErrorKind::MissingField,
            "client payload is required",
        )),
    }
}

fn validate_deck_selection(
    selection: Option<&wire::local_seat_claim::Deck>,
) -> Result<(), FrameError> {
    match selection {
        Some(wire::local_seat_claim::Deck::DeckPresetId(id))
            if !id.is_empty() && id.len() <= 64 =>
        {
            Ok(())
        }
        Some(wire::local_seat_claim::Deck::DeckPresetId(_)) => Err(FrameError::new(
            FrameErrorKind::InvalidDeckPreset,
            "deck preset ID must contain 1 to 64 bytes",
        )),
        Some(wire::local_seat_claim::Deck::CustomDeck(deck))
            if !deck.cards.is_empty() && deck.cards.len() <= MAXIMUM_CUSTOM_DECK_CARDS =>
        {
            validate_custom_deck(deck)
        }
        Some(wire::local_seat_claim::Deck::CustomDeck(deck)) if deck.cards.is_empty() => Err(
            FrameError::new(FrameErrorKind::EmptyCollection, "custom deck is empty"),
        ),
        Some(wire::local_seat_claim::Deck::CustomDeck(_)) => Err(FrameError::new(
            FrameErrorKind::CollectionTooLarge,
            "custom deck exceeds 1000 cards",
        )),
        None => Err(FrameError::new(
            FrameErrorKind::MissingField,
            "seat claim deck is required",
        )),
    }
}

fn validate_custom_deck(deck: &wire::CustomDeck) -> Result<(), FrameError> {
    if deck.cards.is_empty() {
        return Err(FrameError::new(
            FrameErrorKind::EmptyCollection,
            "custom deck is empty",
        ));
    }
    if deck.cards.len() > MAXIMUM_CUSTOM_DECK_CARDS {
        return Err(FrameError::new(
            FrameErrorKind::CollectionTooLarge,
            "custom deck exceeds 1000 cards",
        ));
    }
    Ok(())
}

/// Validates a decoded server envelope before a client applies it.
///
/// # Errors
///
/// Returns a stable error when common ordering fields or the payload are
/// invalid.
pub fn validate_server_envelope(value: &wire::ServerEnvelope) -> Result<(), FrameError> {
    validate_common(
        value.protocol.as_ref(),
        value.match_id.as_ref(),
        value.connection_id.as_ref(),
        value.server_message_seq,
    )?;
    required(&value.revision, "revision")?;
    validate_event_span(value)?;
    if value.command_id.as_ref().is_some_and(|id| id.value == 0) {
        return Err(FrameError::new(
            FrameErrorKind::InvalidCommandId,
            "command ID must be positive",
        ));
    }
    let payload = value.payload.as_ref().ok_or_else(|| {
        FrameError::new(FrameErrorKind::MissingField, "server payload is required")
    })?;
    match payload {
        wire::server_envelope::Payload::Welcome(welcome) => {
            validate_version(*required(&welcome.selected, "welcome.selected")?)?;
            public_mtg::validate_content(required(&welcome.content, "welcome.content")?)?;
            validate_capabilities(&welcome.capabilities)?;
            validate_limits(required(&welcome.limits, "welcome.limits")?)?;
            if required(&welcome.actor, "welcome.actor")?.value == 0 {
                return Err(FrameError::new(
                    FrameErrorKind::InvalidActor,
                    "welcome actor is zero",
                ));
            }
            if welcome.resume_token.len() != TOKEN_BYTES {
                return Err(FrameError::new(
                    FrameErrorKind::InvalidResumeToken,
                    "resume token must contain exactly 32 bytes",
                ));
            }
        }
        wire::server_envelope::Payload::MtgSnapshot(snapshot) => {
            let snapshot = required(&snapshot.snapshot, "mtg_snapshot.snapshot")?;
            public_mtg::validate_snapshot(snapshot)?;
            if snapshot.revision.as_ref() != value.revision.as_ref() {
                return Err(FrameError::new(
                    FrameErrorKind::StaleCursor,
                    "snapshot and envelope revisions differ",
                ));
            }
        }
        wire::server_envelope::Payload::PlayerView(payload) => {
            let view = crate::decode_player_view_client_at_delivery(
                &payload.view,
                value.server_message_seq,
            )?;
            if view.match_id != value.match_id || view.revision != value.revision {
                return Err(FrameError::new(
                    FrameErrorKind::StaleCursor,
                    "player view and envelope scope differ",
                ));
            }
        }
        wire::server_envelope::Payload::Decision(decision) => {
            if required(&decision.parent_command_id, "decision.parent_command_id")?.value == 0 {
                return Err(FrameError::new(
                    FrameErrorKind::InvalidCommandId,
                    "decision parent command ID must be positive",
                ));
            }
            match required(&decision.decision, "decision payload")? {
                wire::decision_request::Decision::Mtg(value) => {
                    public_mtg::validate_typed_decision(value)?;
                }
            }
        }
        wire::server_envelope::Payload::Resume(resume) => {
            let mode = wire::ResumeMode::try_from(resume.mode)
                .map_err(|_| FrameError::new(FrameErrorKind::UnknownEnum, "unknown resume mode"))?;
            if mode == wire::ResumeMode::Unspecified {
                return Err(FrameError::new(
                    FrameErrorKind::UnknownEnum,
                    "resume mode is unspecified",
                ));
            }
            validate_resume_result(resume, mode)?;
        }
        wire::server_envelope::Payload::PlayerError(error) => {
            let category = wire::ErrorCategory::try_from(error.category).map_err(|_| {
                FrameError::new(FrameErrorKind::UnknownEnum, "unknown error category")
            })?;
            if category == wire::ErrorCategory::Unspecified
                || error.code.is_empty()
                || error.code.len() > 256
                || error
                    .correlation_id
                    .as_ref()
                    .is_some_and(|value| value.is_empty() || value.len() > 256)
            {
                return Err(FrameError::new(
                    FrameErrorKind::InvalidError,
                    "player error requires category and code",
                ));
            }
        }
        wire::server_envelope::Payload::LocalLobby(lobby) => {
            if lobby.seats.len() > 2 || lobby.deck_presets.len() > 64 {
                return Err(FrameError::new(
                    FrameErrorKind::CollectionTooLarge,
                    "local lobby collection exceeds its bound",
                ));
            }
            let mut seats = std::collections::BTreeSet::new();
            for seat in &lobby.seats {
                validate_local_seat(seat.seat)?;
                if !seats.insert(seat.seat) {
                    return Err(FrameError::new(
                        FrameErrorKind::DuplicateKey,
                        "local lobby seat",
                    ));
                }
                if seat.own_seat && !seat.occupied {
                    return Err(FrameError::new(
                        FrameErrorKind::InvalidLobby,
                        "own seat is not occupied",
                    ));
                }
                if seat.own_deck.is_some() != seat.own_seat {
                    return Err(FrameError::new(
                        FrameErrorKind::InvalidLobby,
                        "own deck and own seat disagree",
                    ));
                }
                match seat.own_deck.as_ref() {
                    Some(wire::local_seat_view::OwnDeck::OwnDeckPresetId(id))
                        if id.is_empty() || id.len() > 64 =>
                    {
                        return Err(FrameError::new(
                            FrameErrorKind::InvalidDeckPreset,
                            "own deck preset ID must contain 1 to 64 bytes",
                        ));
                    }
                    Some(wire::local_seat_view::OwnDeck::OwnCustomDeck(deck)) => {
                        validate_custom_deck(deck)?;
                    }
                    _ => {}
                }
            }
            let mut presets = std::collections::BTreeSet::new();
            if lobby.deck_presets.iter().any(|preset| {
                preset.preset_id.is_empty()
                    || preset.preset_id.len() > 64
                    || preset.display_name.is_empty()
                    || preset.display_name.len() > 256
                    || preset.summary.len() > 4_096
                    || !presets.insert(preset.preset_id.as_str())
            }) {
                return Err(FrameError::new(
                    FrameErrorKind::InvalidDeckPreset,
                    "lobby contains an invalid deck preset",
                ));
            }
        }
        wire::server_envelope::Payload::StopProfile(state) => {
            validate_stop_profile(required(&state.acknowledged, "stop_profile.acknowledged")?)?;
        }
        wire::server_envelope::Payload::CommandReceived(_)
        | wire::server_envelope::Payload::CommandCommitted(_) => {
            required_positive_command(value.command_id.as_ref())?;
        }
        wire::server_envelope::Payload::CommandRejected(rejection) => {
            required_positive_command(value.command_id.as_ref())?;
            if rejection.code.is_empty() || rejection.code.len() > 256 {
                return Err(FrameError::new(
                    FrameErrorKind::InvalidError,
                    "invalid rejection code",
                ));
            }
        }
        wire::server_envelope::Payload::Terminal(terminal) => {
            if terminal.winners.len() > 64
                || terminal.reason.is_empty()
                || terminal.reason.len() > 256
            {
                return Err(FrameError::new(
                    FrameErrorKind::InvalidTerminal,
                    "invalid terminal result",
                ));
            }
            let mut winners = std::collections::BTreeSet::new();
            if terminal
                .winners
                .iter()
                .any(|winner| winner.value == 0 || !winners.insert(winner.value))
            {
                return Err(FrameError::new(
                    FrameErrorKind::InvalidTerminal,
                    "invalid terminal winners",
                ));
            }
        }
    }
    Ok(())
}

fn validate_local_seat(value: i32) -> Result<(), FrameError> {
    validate_enum(value, &wire::LocalSeat::Unspecified, "local seat")
}

fn validate_stop_profile(profile: &wire::StopProfile) -> Result<(), FrameError> {
    if profile.revision == 0 || profile.phase_stops.len() > 64 || profile.conditions.len() > 16 {
        return Err(FrameError::new(
            FrameErrorKind::InvalidStopProfile,
            "stop profile requires a positive revision and at most 64 phase stops",
        ));
    }
    let mut stops = std::collections::BTreeSet::new();
    for stop in &profile.phase_stops {
        validate_enum(stop.turn, &wire::TurnRelation::Unspecified, "turn relation")?;
        public_mtg::validate_phase_step(stop.phase, stop.step)?;
        if !stops.insert((stop.turn, stop.phase, stop.step)) {
            return Err(FrameError::new(
                FrameErrorKind::DuplicateKey,
                "duplicate phase stop",
            ));
        }
    }
    let mut conditions = std::collections::BTreeSet::new();
    for condition in &profile.conditions {
        validate_enum(
            *condition,
            &wire::StopCondition::Unspecified,
            "stop condition",
        )?;
        if !conditions.insert(*condition) {
            return Err(FrameError::new(
                FrameErrorKind::DuplicateKey,
                "duplicate stop condition",
            ));
        }
    }
    Ok(())
}

fn validate_enum<E>(value: i32, unspecified: &E, field: &str) -> Result<(), FrameError>
where
    E: TryFrom<i32> + PartialEq,
{
    let value = E::try_from(value)
        .map_err(|_| FrameError::new(FrameErrorKind::UnknownEnum, format!("unknown {field}")))?;
    if value == *unspecified {
        return Err(FrameError::new(
            FrameErrorKind::UnknownEnum,
            format!("{field} is unspecified"),
        ));
    }
    Ok(())
}

fn nonzero_delivery(delivery: Option<u64>) -> Result<(), FrameError> {
    if delivery == Some(0) {
        return Err(FrameError::new(
            FrameErrorKind::InvalidSequence,
            "player_view_delivery must be nonzero when present",
        ));
    }
    Ok(())
}

fn validate_common(
    protocol: Option<&wire::ProtocolVersion>,
    match_id: Option<&core::MatchId>,
    connection_id: Option<&wire::ConnectionId>,
    sequence: u64,
) -> Result<(), FrameError> {
    validate_version(*required_ref(protocol, "protocol")?)?;
    exact_bytes(
        &required_ref(match_id, "match_id")?.value,
        ID_BYTES,
        "match_id",
    )?;
    exact_bytes(
        &required_ref(connection_id, "connection_id")?.value,
        ID_BYTES,
        "connection_id",
    )?;
    if sequence == 0 {
        return Err(FrameError::new(
            FrameErrorKind::InvalidSequence,
            "message sequence must be positive",
        ));
    }
    Ok(())
}

fn validate_version(value: wire::ProtocolVersion) -> Result<(), FrameError> {
    if value.major != PROTOCOL_MAJOR || value.minor > PROTOCOL_MINOR {
        return Err(FrameError::new(
            FrameErrorKind::IncompatibleVersion,
            format!("unsupported protocol {}.{}", value.major, value.minor),
        ));
    }
    Ok(())
}

fn validate_hello(value: &wire::ClientHello) -> Result<(), FrameError> {
    let minimum = required(&value.minimum, "hello.minimum")?;
    let maximum = required(&value.maximum, "hello.maximum")?;
    let selected = (PROTOCOL_MAJOR, PROTOCOL_MINOR);
    if (minimum.major, minimum.minor) > selected || (maximum.major, maximum.minor) < selected {
        return Err(FrameError::new(
            FrameErrorKind::IncompatibleVersion,
            format!("client range does not include protocol {PROTOCOL_MAJOR}.{PROTOCOL_MINOR}"),
        ));
    }
    validate_capabilities(&value.capabilities)?;
    if let Some(content) = &value.cached_content {
        public_mtg::validate_content(content)?;
    }
    if !value.admission_capability.is_empty() {
        exact_bytes(
            &value.admission_capability,
            TOKEN_BYTES,
            "hello.admission_capability",
        )?;
    }
    Ok(())
}

fn validate_capabilities(values: &[i32]) -> Result<(), FrameError> {
    if values.len() > 16 {
        return Err(FrameError::new(
            FrameErrorKind::CollectionTooLarge,
            "too many capabilities",
        ));
    }
    let mut seen = std::collections::BTreeSet::new();
    for capability in values {
        let capability = wire::Capability::try_from(*capability).map_err(|_| {
            FrameError::new(FrameErrorKind::UnknownEnum, "unknown client capability")
        })?;
        if capability == wire::Capability::Unspecified {
            return Err(FrameError::new(
                FrameErrorKind::UnknownEnum,
                "client capability is unspecified",
            ));
        }
        if !seen.insert(capability) {
            return Err(FrameError::new(
                FrameErrorKind::DuplicateKey,
                "duplicate capability",
            ));
        }
    }
    Ok(())
}

fn validate_limits(value: &wire::ProtocolLimits) -> Result<(), FrameError> {
    if value.maximum_inbound_bytes == 0
        || value.maximum_inbound_bytes as usize > MAXIMUM_CLIENT_FRAME_BYTES
        || value.maximum_snapshot_bytes == 0
        || value.maximum_snapshot_bytes as usize > MAXIMUM_SERVER_FRAME_BYTES
        || value.maximum_pending_inputs == 0
        || value.maximum_pending_inputs > 4_096
    {
        return Err(FrameError::new(
            FrameErrorKind::InvalidLimits,
            "invalid protocol limits",
        ));
    }
    Ok(())
}

fn validate_yield(value: &wire::YieldPriority) -> Result<(), FrameError> {
    use wire::YieldKind;
    validate_enum(
        value.turn,
        &wire::TurnRelation::Unspecified,
        "turn relation",
    )?;
    if required(&value.yield_id, "yield.yield_id")?.value == 0 {
        return Err(FrameError::new(
            FrameErrorKind::InvalidYieldId,
            "yield ID must be positive",
        ));
    }
    let kind = YieldKind::try_from(value.kind)
        .map_err(|_| FrameError::new(FrameErrorKind::UnknownEnum, "unknown yield kind"))?;
    match kind {
        YieldKind::UntilPhase if value.phase.is_some() && value.step.is_none() => {
            public_mtg::validate_phase_step(value.phase.expect("present"), None)
        }
        YieldKind::UntilStep if value.phase.is_none() && value.step.is_some() => validate_enum(
            value.step.expect("present"),
            &mtg::MagicStep::Unspecified,
            "yield step",
        ),
        YieldKind::UntilStackChange | YieldKind::UntilOpponentAction
            if value.phase.is_none() && value.step.is_none() =>
        {
            Ok(())
        }
        YieldKind::Unspecified => Err(FrameError::new(FrameErrorKind::UnknownEnum, "yield kind")),
        _ => Err(FrameError::new(
            FrameErrorKind::InvalidYield,
            "yield kind fields disagree",
        )),
    }
}

fn validate_event_span(value: &wire::ServerEnvelope) -> Result<(), FrameError> {
    match (value.first_event.as_ref(), value.last_event.as_ref()) {
        (Some(first), Some(last)) if first.value > 0 && first.value <= last.value => Ok(()),
        (None, None) => Ok(()),
        _ => Err(FrameError::new(
            FrameErrorKind::InvalidCursor,
            "invalid event span",
        )),
    }
}

fn validate_resume_result(
    value: &wire::ResumeResult,
    mode: wire::ResumeMode,
) -> Result<(), FrameError> {
    match mode {
        wire::ResumeMode::Snapshot | wire::ResumeMode::MatchEnded => {
            if value.rotated_resume_token.len() != TOKEN_BYTES || value.rejection_code.is_some() {
                return Err(FrameError::new(
                    FrameErrorKind::InvalidResume,
                    "invalid accepted resume",
                ));
            }
        }
        wire::ResumeMode::Rejected => {
            if !value.rotated_resume_token.is_empty()
                || value.rejection_code.as_deref().is_none_or(str::is_empty)
                || value
                    .rejection_code
                    .as_ref()
                    .is_some_and(|code| code.len() > 256)
            {
                return Err(FrameError::new(
                    FrameErrorKind::InvalidResume,
                    "invalid rejected resume",
                ));
            }
        }
        wire::ResumeMode::Unspecified => unreachable!("validated resume mode"),
    }
    Ok(())
}

#[cfg(test)]
#[path = "frame_tests.rs"]
mod tests;
