//! Generated Protobuf boundary messages and descriptor-backed text parsing.

#[cfg(feature = "reflection")]
use std::fmt;
#[cfg(feature = "reflection")]
use std::sync::OnceLock;

#[cfg(feature = "reflection")]
use prost::Message;
#[cfg(feature = "reflection")]
use prost_reflect::{DescriptorPool, DynamicMessage};

#[path = "../../vizier-client-protocol/src/frame.rs"]
mod frame;
#[path = "../../vizier-client-protocol/src/player_view.rs"]
mod player_view;
#[path = "../../vizier-client-protocol/src/player_view_contract.rs"]
mod player_view_contract;
#[path = "../../vizier-client-protocol/src/player_view_history.rs"]
mod player_view_history;
#[path = "../../vizier-client-protocol/src/public_mtg.rs"]
mod public_mtg;
mod view_cards;
pub use public_mtg::{BOOLEAN_FALSE_CARD_NAME, BOOLEAN_TRUE_CARD_NAME};

pub use view_cards::{ViewCards, view_cards};

pub use player_view::{decode_player_view_client, decode_player_view_client_at_delivery};
pub use player_view_contract::{
    MAXIMUM_PLAYER_VIEW_BYTES, MAXIMUM_PLAYER_VIEW_DECK_CARDS, MAXIMUM_PLAYER_VIEW_HISTORY_ANCHORS,
    MAXIMUM_PLAYER_VIEW_HISTORY_BATCHES, MAXIMUM_PLAYER_VIEW_HISTORY_BYTES,
    MAXIMUM_PLAYER_VIEW_PARTICIPANTS, PLAYER_VIEW_HISTORY_CODEC_VERSION,
    PLAYER_VIEW_SCHEMA_VERSION, PRESENTED_PLAYER_VIEW_SCHEMA_VERSION,
};
pub use player_view_history::decode_player_view_history;

pub use frame::{
    FIRST_POLICY_COMMAND_ID, FrameError, FrameErrorKind, MAXIMUM_CLIENT_FRAME_BYTES,
    MAXIMUM_CUSTOM_DECK_CARDS, MAXIMUM_SERVER_FRAME_BYTES, ValidatedClientEnvelope,
    ValidatedServerEnvelope, decode_client_frame, decode_server_frame, validate_client_envelope,
    validate_server_envelope,
};

#[allow(
    clippy::doc_markdown,
    clippy::large_enum_variant,
    clippy::must_use_candidate,
    reason = "prost owns generated layouts and source outside the workspace"
)]
mod generated {
    include!(concat!(env!("OUT_DIR"), "/vizier.rs"));
}

pub use generated::vizier;

#[cfg(feature = "reflection")]
const DESCRIPTOR_BYTES: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/vizier_descriptor.bin"));
#[cfg(feature = "reflection")]
static DESCRIPTORS: OnceLock<DescriptorPool> = OnceLock::new();
#[cfg(feature = "reflection")]
pub const MAXIMUM_TEXT_MESSAGE_BYTES: usize = 1024 * 1024;

/// Returns the descriptor pool generated from the checked-in schema tree.
///
/// # Panics
///
/// Panics when the build script emitted an invalid descriptor set. A successful
/// package build guarantees this invariant.
#[must_use]
#[cfg(feature = "reflection")]
pub fn descriptor_pool() -> &'static DescriptorPool {
    DESCRIPTORS.get_or_init(|| {
        DescriptorPool::decode(DESCRIPTOR_BYTES)
            .expect("the build-generated descriptor set must be valid")
    })
}

/// Parses Protobuf Text Format and transcodes it to a generated message.
///
/// # Errors
///
/// Returns an error when the message name is absent, the text violates the
/// schema, or the requested generated type differs from the named descriptor.
#[cfg(feature = "reflection")]
pub fn parse_text_message<M>(full_name: &str, input: &str) -> Result<M, TextMessageError>
where
    M: Message + Default,
{
    if input.len() > MAXIMUM_TEXT_MESSAGE_BYTES {
        return Err(TextMessageError::InputTooLarge {
            actual: input.len(),
            maximum: MAXIMUM_TEXT_MESSAGE_BYTES,
        });
    }
    let descriptor = descriptor_pool()
        .get_message_by_name(full_name)
        .ok_or_else(|| TextMessageError::UnknownMessage(full_name.to_owned()))?;
    let dynamic =
        DynamicMessage::parse_text_format(descriptor, input).map_err(TextMessageError::Parse)?;
    dynamic.transcode_to().map_err(TextMessageError::Transcode)
}

/// Serializes a generated message with the canonical Protobuf JSON mapping.
///
/// # Errors
///
/// Returns an error when the message name is absent, the generated value does
/// not match that descriptor, or JSON serialization fails.
#[cfg(feature = "reflection")]
pub fn serialize_proto_json<M>(
    full_name: &str,
    message: &M,
) -> Result<String, ProtoJsonMessageError>
where
    M: Message,
{
    let descriptor = descriptor_pool()
        .get_message_by_name(full_name)
        .ok_or_else(|| ProtoJsonMessageError::UnknownMessage(full_name.to_owned()))?;
    let mut dynamic = DynamicMessage::new(descriptor);
    dynamic
        .transcode_from(message)
        .map_err(ProtoJsonMessageError::Transcode)?;
    serde_json::to_string_pretty(&dynamic).map_err(ProtoJsonMessageError::Json)
}

/// Deserializes canonical `ProtoJSON` into a generated message.
///
/// Unknown JSON fields are rejected by the descriptor-backed decoder.
///
/// # Errors
///
/// Returns an error when the message name is absent, the input is too large,
/// the JSON violates the Protobuf schema, or the generated type differs from
/// the named descriptor.
#[cfg(feature = "reflection")]
pub fn deserialize_proto_json<M>(full_name: &str, input: &str) -> Result<M, ProtoJsonMessageError>
where
    M: Message + Default,
{
    if input.len() > MAXIMUM_TEXT_MESSAGE_BYTES {
        return Err(ProtoJsonMessageError::InputTooLarge {
            actual: input.len(),
            maximum: MAXIMUM_TEXT_MESSAGE_BYTES,
        });
    }
    let descriptor = descriptor_pool()
        .get_message_by_name(full_name)
        .ok_or_else(|| ProtoJsonMessageError::UnknownMessage(full_name.to_owned()))?;
    let mut deserializer = serde_json::Deserializer::from_str(input);
    let dynamic = DynamicMessage::deserialize(descriptor, &mut deserializer)
        .map_err(ProtoJsonMessageError::Json)?;
    deserializer.end().map_err(ProtoJsonMessageError::Json)?;
    dynamic
        .transcode_to()
        .map_err(ProtoJsonMessageError::Transcode)
}

/// A bounded category for descriptor-backed `ProtoJSON` failures.
#[derive(Debug)]
#[cfg(feature = "reflection")]
pub enum ProtoJsonMessageError {
    InputTooLarge { actual: usize, maximum: usize },
    UnknownMessage(String),
    Json(serde_json::Error),
    Transcode(prost::DecodeError),
}

#[cfg(feature = "reflection")]
impl fmt::Display for ProtoJsonMessageError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InputTooLarge { actual, maximum } => write!(
                formatter,
                "ProtoJSON input contains {actual} bytes; maximum is {maximum}"
            ),
            Self::UnknownMessage(name) => write!(formatter, "unknown Protobuf message {name}"),
            Self::Json(error) => write!(formatter, "invalid ProtoJSON: {error}"),
            Self::Transcode(error) => write!(formatter, "ProtoJSON message type mismatch: {error}"),
        }
    }
}

#[cfg(feature = "reflection")]
impl std::error::Error for ProtoJsonMessageError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Json(error) => Some(error),
            Self::Transcode(error) => Some(error),
            Self::InputTooLarge { .. } | Self::UnknownMessage(_) => None,
        }
    }
}

/// A bounded category for text fixture loading failures.
#[derive(Debug)]
#[cfg(feature = "reflection")]
pub enum TextMessageError {
    InputTooLarge { actual: usize, maximum: usize },
    UnknownMessage(String),
    Parse(prost_reflect::text_format::ParseError),
    Transcode(prost::DecodeError),
}

#[cfg(feature = "reflection")]
impl fmt::Display for TextMessageError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InputTooLarge { actual, maximum } => write!(
                formatter,
                "Protobuf text input contains {actual} bytes; maximum is {maximum}"
            ),
            Self::UnknownMessage(name) => write!(formatter, "unknown Protobuf message {name}"),
            Self::Parse(error) => write!(formatter, "invalid Protobuf Text Format: {error}"),
            Self::Transcode(error) => write!(formatter, "text message type mismatch: {error}"),
        }
    }
}

#[cfg(feature = "reflection")]
impl std::error::Error for TextMessageError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Parse(error) => Some(error),
            Self::Transcode(error) => Some(error),
            Self::InputTooLarge { .. } | Self::UnknownMessage(_) => None,
        }
    }
}

#[cfg(all(test, feature = "reflection"))]
mod tests {
    use std::collections::BTreeSet;
    use std::error::Error;
    use std::fmt;

    use prost::Message;
    use prost_reflect::{Kind, MessageDescriptor};

    use super::{
        MAXIMUM_TEXT_MESSAGE_BYTES, TextMessageError, decode_client_frame, descriptor_pool,
        deserialize_proto_json, parse_text_message, serialize_proto_json, validate_client_envelope,
        validate_server_envelope,
    };
    use crate::vizier::test::compliance::v1::{
        ComplianceExpectation, ComplianceHeader, ComplianceInput, ComplianceObservation,
        ExpectedResult, StateDescriptor,
    };
    use crate::vizier::test::v1::{MagicScenario, ProtocolTranscript, protocol_message};

    const SCENARIO: &str = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/mtg/lethal_bolt_disconnect.textproto"
    ));
    const PROTOCOL_TRANSCRIPT: &str = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/protocol/mtg_reconnect.textproto"
    ));

    #[test]
    fn text_scenario_parses_and_round_trips_as_binary() {
        let scenario: MagicScenario =
            parse_text_message("vizier.test.v1.MagicScenario", SCENARIO).expect("parse scenario");

        assert_eq!(
            scenario.header.as_ref().map(|header| header.name.as_str()),
            Some("lethal Bolt with suspended target and reconnect")
        );
        assert_eq!(scenario.steps.len(), 8);

        let bytes = scenario.encode_to_vec();
        let decoded = MagicScenario::decode(bytes.as_slice()).expect("decode scenario");
        assert_eq!(decoded, scenario);
    }

    #[test]
    fn compliance_messages_round_trip_as_binary() {
        let input = ComplianceInput {
            header: Some(ComplianceHeader {
                language_version: 2,
                case_id: "vector.binary".to_owned(),
                name: "Binary interchange".to_owned(),
                rules_release: "mcr-2026-08-07".to_owned(),
                oracle_release: "oracle-2026-08-22".to_owned(),
                default_profile: "isolated_action_v3".to_owned(),
                ..ComplianceHeader::default()
            }),
            state: Some(StateDescriptor::default()),
            ..ComplianceInput::default()
        };
        let expectation = ComplianceExpectation {
            schema_version: 1,
            result: ExpectedResult::Legal.into(),
            ..ComplianceExpectation::default()
        };
        let observation = ComplianceObservation {
            schema_version: 1,
            state: Some(StateDescriptor::default()),
            ..ComplianceObservation::default()
        };

        assert_binary_round_trip(&input);
        assert_binary_round_trip(&expectation);
        assert_binary_round_trip(&observation);
    }

    #[test]
    fn compliance_messages_round_trip_through_proto_json() {
        let expectation = ComplianceExpectation {
            schema_version: 1,
            result: ExpectedResult::Illegal.into(),
            ..ComplianceExpectation::default()
        };
        let json = serialize_proto_json(
            "vizier.test.compliance.v1.ComplianceExpectation",
            &expectation,
        )
        .expect("serialize");
        let decoded: ComplianceExpectation =
            deserialize_proto_json("vizier.test.compliance.v1.ComplianceExpectation", &json)
                .expect("deserialize");

        assert_eq!(decoded, expectation);
        assert!(json.contains("EXPECTED_RESULT_ILLEGAL"));
    }

    fn assert_binary_round_trip<M>(message: &M)
    where
        M: Message + Default + PartialEq + fmt::Debug,
    {
        let bytes = message.encode_to_vec();
        let decoded = M::decode(bytes.as_slice()).expect("decode generated message");
        assert_eq!(decoded, *message);
    }

    #[test]
    fn protocol_transcript_is_valid_and_round_trips() {
        let mut transcript: ProtocolTranscript =
            parse_text_message("vizier.test.v1.ProtocolTranscript", PROTOCOL_TRANSCRIPT)
                .expect("parse transcript");
        for message in &mut transcript.messages {
            let Some(protocol_message::Direction::Server(server)) = message.direction.as_mut()
            else {
                continue;
            };
            let Some(crate::vizier::protocol::v1::server_envelope::Payload::MtgSnapshot(payload)) =
                server.payload.as_mut()
            else {
                continue;
            };
            let snapshot = payload.snapshot.as_mut().expect("retained snapshot");
            assert!(matches!(
                snapshot.schema_version,
                42 | 43
                    | 44
                    | 45
                    | 46
                    | 47
                    | 48
                    | 52
                    | 53
                    | 54
                    | 55
                    | 56
                    | 57
                    | 58
                    | 59
                    | 60
                    | 61
                    | 62
                    | 63
                    | 64
                    | 65
                    | 66
                    | 67
                    | 68
                    | 69
                    | 70
                    | 72
                    | 73
                    | 74
                    | 75
                    | 76
                    | 77
                    | 78
                    | 80 // Validated target transcript before counted casting costs.
                    | 81 // Target transcript before designation support.
                    | 82 // Retained target schema before copied mana costs and revolt.
                    | 83 // Retained target schema before meld continuations.
                    | super::public_mtg::MTG_SCHEMA_VERSION
            ));
            snapshot.schema_version = super::public_mtg::MTG_SCHEMA_VERSION;
        }
        assert_eq!(transcript.messages.len(), 9);
        validate_transcript(&transcript).expect("coherent transcript");
        for message in &transcript.messages {
            match message.direction.as_ref().expect("transcript direction") {
                protocol_message::Direction::Client(client) => {
                    validate_client_envelope(client).expect("valid client envelope");
                    assert_eq!(
                        decode_client_frame(&client.encode_to_vec())
                            .expect("decode client")
                            .into_inner(),
                        *client
                    );
                }
                protocol_message::Direction::Server(server) => {
                    validate_server_envelope(server).expect("valid server envelope");
                }
                protocol_message::Direction::Closed(_) => {}
            }
        }

        let encoded = transcript.encode_to_vec();
        assert_eq!(
            ProtocolTranscript::decode(encoded.as_slice()).expect("decode transcript"),
            transcript
        );
    }

    #[test]
    fn protocol_transcript_rejects_broken_routes_and_cursors() {
        let transcript: ProtocolTranscript =
            parse_text_message("vizier.test.v1.ProtocolTranscript", PROTOCOL_TRANSCRIPT)
                .expect("parse transcript");

        let mut broken = transcript.clone();
        let protocol_message::Direction::Client(client) = broken.messages[3]
            .direction
            .as_mut()
            .expect("client command")
        else {
            panic!("client command");
        };
        client.client_message_seq = 3;
        assert_eq!(validate_transcript(&broken), Err(TranscriptError::Sequence));

        let mut broken = transcript.clone();
        let protocol_message::Direction::Client(client) =
            broken.messages[6].direction.as_mut().expect("resume")
        else {
            panic!("resume");
        };
        let crate::vizier::protocol::v1::client_envelope::Payload::Resume(resume) =
            client.payload.as_mut().expect("resume payload")
        else {
            panic!("resume payload");
        };
        resume.last_server_message_seq = 2;
        assert_eq!(
            validate_transcript(&broken),
            Err(TranscriptError::ResumeCursor)
        );

        let mut broken = transcript.clone();
        let protocol_message::Direction::Server(server) = broken.messages[8]
            .direction
            .as_mut()
            .expect("recovered snapshot")
        else {
            panic!("recovered snapshot");
        };
        let crate::vizier::protocol::v1::server_envelope::Payload::MtgSnapshot(snapshot) =
            server.payload.as_mut().expect("snapshot payload")
        else {
            panic!("snapshot payload");
        };
        snapshot
            .snapshot
            .as_mut()
            .expect("snapshot")
            .projection_epoch = 1;
        assert_eq!(
            validate_transcript(&broken),
            Err(TranscriptError::ProjectionEpoch)
        );

        let mut broken = transcript.clone();
        let protocol_message::Direction::Server(server) =
            broken.messages[1].direction.as_mut().expect("welcome")
        else {
            panic!("welcome");
        };
        let crate::vizier::protocol::v1::server_envelope::Payload::Welcome(welcome) =
            server.payload.as_mut().expect("welcome payload")
        else {
            panic!("welcome payload");
        };
        welcome
            .content
            .as_mut()
            .expect("content")
            .cardpack_hash
            .as_mut()
            .expect("cardpack hash")
            .value
            .pop();
        assert_eq!(validate_transcript(&broken), Err(TranscriptError::Content));
    }

    #[test]
    fn text_input_limit_is_checked_before_parse() {
        let oversized = " ".repeat(MAXIMUM_TEXT_MESSAGE_BYTES + 1);

        assert!(matches!(
            parse_text_message::<MagicScenario>("vizier.test.v1.MagicScenario", &oversized),
            Err(TextMessageError::InputTooLarge {
                actual,
                maximum: MAXIMUM_TEXT_MESSAGE_BYTES
            }) if actual == MAXIMUM_TEXT_MESSAGE_BYTES + 1
        ));
    }

    #[test]
    fn text_parse_failure_preserves_its_parser_source() {
        let error = parse_text_message::<MagicScenario>(
            "vizier.test.v1.MagicScenario",
            "not valid text protobuf",
        )
        .expect_err("invalid text format");
        assert!(matches!(&error, TextMessageError::Parse(_)));
        assert!(error.source().is_some());
    }

    #[test]
    fn typed_values_are_not_recursive_on_the_wire() {
        assert!(
            descriptor_pool()
                .get_message_by_name("vizier.mtg.v2.TypedList")
                .is_none()
        );
        let typed_value = descriptor_pool()
            .get_message_by_name("vizier.mtg.v2.TypedValue")
            .expect("typed value descriptor");
        assert!(typed_value.get_field_by_name("list").is_none());
    }

    #[test]
    fn player_server_envelope_cannot_reach_private_message_types() {
        let root = descriptor_pool()
            .get_message_by_name("vizier.protocol.v1.ServerEnvelope")
            .expect("server envelope descriptor");
        let mut reachable = BTreeSet::new();
        collect_messages(&root, &mut reachable);

        for forbidden in [
            "vizier.core.v1.ObjectId",
            "vizier.core.v1.RngState",
            "vizier.core.v1.RngDraw",
            "vizier.mtg.v2.MagicStateSnapshot",
            "vizier.mtg.v2.CommittedEvent",
            "vizier.mtg.private.v2.PrivateCheckpoint",
            "vizier.mtg.v2.ObjectState",
            "vizier.protocol.v1.OperatorError",
        ] {
            assert!(
                !reachable.contains(forbidden),
                "player envelope reaches private type {forbidden}"
            );
        }
    }

    #[test]
    fn semantic_fields_have_distinct_wire_domains() {
        for (message, field, expected) in [
            (
                "vizier.mtg.v2.TakeOfferedAction",
                "offer_id",
                "vizier.mtg.v2.ActionOfferId",
            ),
            (
                "vizier.mtg.v2.ManaPaymentDecision",
                "payment_offer_ids",
                "vizier.mtg.v2.ManaSourceOfferId",
            ),
            (
                "vizier.mtg.v2.VisibleTurn",
                "turn_id",
                "vizier.mtg.v2.TurnId",
            ),
            (
                "vizier.mtg.v2.VisiblePriorityContext",
                "grant_id",
                "vizier.mtg.v2.PriorityGrantId",
            ),
            (
                "vizier.mtg.v2.VisibleCombat",
                "combat_id",
                "vizier.mtg.v2.CombatId",
            ),
            (
                "vizier.mtg.v2.ActionOffer",
                "offer_id",
                "vizier.mtg.v2.ActionOfferId",
            ),
            (
                "vizier.mtg.v2.TypeLine",
                "supertypes",
                "vizier.mtg.v2.SupertypeId",
            ),
            (
                "vizier.mtg.v2.MagicStateSnapshot",
                "next_transaction",
                "vizier.mtg.v2.TransactionId",
            ),
            (
                "vizier.mtg.private.v2.InFlightAction",
                "base_transaction",
                "vizier.mtg.v2.TransactionId",
            ),
            (
                "vizier.protocol.v1.YieldPriority",
                "yield_id",
                "vizier.protocol.v1.YieldId",
            ),
        ] {
            let descriptor = descriptor_pool()
                .get_message_by_name(message)
                .unwrap_or_else(|| panic!("missing descriptor {message}"));
            let actual = descriptor
                .get_field_by_name(field)
                .unwrap_or_else(|| panic!("missing field {message}.{field}"))
                .kind();
            assert!(
                matches!(actual, Kind::Message(value) if value.full_name() == expected),
                "{message}.{field} is not {expected}"
            );
        }

        for (message, field, expected) in [
            (
                "vizier.mtg.v2.MatchHeader",
                "rng_algorithm",
                "vizier.core.v1.RngState.Algorithm",
            ),
            (
                "vizier.mtg.v2.LayerAddress",
                "layer",
                "vizier.mtg.v2.ContinuousLayer",
            ),
            (
                "vizier.mtg.v2.LayerAddress",
                "power_toughness_sublayer",
                "vizier.mtg.v2.PowerToughnessLayer",
            ),
        ] {
            let descriptor = descriptor_pool()
                .get_message_by_name(message)
                .unwrap_or_else(|| panic!("missing descriptor {message}"));
            let actual = descriptor
                .get_field_by_name(field)
                .unwrap_or_else(|| panic!("missing field {message}.{field}"))
                .kind();
            assert!(
                matches!(actual, Kind::Enum(value) if value.full_name() == expected),
                "{message}.{field} is not {expected}"
            );
        }
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum TranscriptError {
        Content,
        Match,
        ProjectionEpoch,
        ResumeCursor,
        Route,
        Sequence,
    }

    fn validate_transcript(transcript: &ProtocolTranscript) -> Result<(), TranscriptError> {
        let mut match_id = None;
        let mut connection = None;
        let mut client_sequence = 0;
        let mut server_sequence = 0;
        let mut revision = 0;
        let mut event = 0;
        let mut projection_epoch = 0;
        let mut closed = None;
        for message in &transcript.messages {
            match message.direction.as_ref().expect("transcript direction") {
                protocol_message::Direction::Client(client) => {
                    check_route(
                        &mut match_id,
                        &mut connection,
                        client.match_id.as_ref(),
                        client.connection_id.as_ref(),
                        closed.is_some(),
                    )?;
                    if closed.is_some() {
                        client_sequence = 0;
                        server_sequence = 0;
                    }
                    if client.client_message_seq != client_sequence + 1 {
                        return Err(TranscriptError::Sequence);
                    }
                    client_sequence = client.client_message_seq;
                    if let Some(crate::vizier::protocol::v1::client_envelope::Payload::Resume(
                        resume,
                    )) = &client.payload
                    {
                        let Some((last_server, last_revision, last_event, last_epoch)) =
                            closed.take()
                        else {
                            return Err(TranscriptError::ResumeCursor);
                        };
                        if resume.last_server_message_seq != last_server
                            || resume.applied_revision.as_ref().map(|value| value.value)
                                != Some(last_revision)
                            || resume.applied_event.as_ref().map(|value| value.value)
                                != Some(last_event)
                            || resume.projection_epoch != last_epoch
                        {
                            return Err(TranscriptError::ResumeCursor);
                        }
                    }
                }
                protocol_message::Direction::Server(server) => {
                    check_route(
                        &mut match_id,
                        &mut connection,
                        server.match_id.as_ref(),
                        server.connection_id.as_ref(),
                        false,
                    )?;
                    if server.server_message_seq != server_sequence + 1 {
                        return Err(TranscriptError::Sequence);
                    }
                    server_sequence = server.server_message_seq;
                    revision = server
                        .revision
                        .as_ref()
                        .map_or(revision, |value| value.value);
                    event = server
                        .last_event
                        .as_ref()
                        .map_or(event, |value| value.value);
                    match server.payload.as_ref() {
                        Some(crate::vizier::protocol::v1::server_envelope::Payload::Welcome(
                            welcome,
                        )) => {
                            let content =
                                welcome.content.as_ref().ok_or(TranscriptError::Content)?;
                            for hash in [
                                content.engine_build.as_ref(),
                                content.ruleset_hash.as_ref(),
                                content.cardpack_hash.as_ref(),
                                content.format_policy_hash.as_ref(),
                            ] {
                                if hash.is_none_or(|hash| hash.value.len() != 32) {
                                    return Err(TranscriptError::Content);
                                }
                            }
                            if content
                                .extension_hashes
                                .iter()
                                .any(|hash| hash.value.len() != 32)
                                || !matches!(
                                    crate::vizier::core::v1::rng_state::Algorithm::try_from(
                                        content.rng_algorithm
                                    ),
                                    Ok(crate::vizier::core::v1::rng_state::Algorithm::VizierChacha20V1)
                                )
                            {
                                return Err(TranscriptError::Content);
                            }
                        }
                        Some(
                            crate::vizier::protocol::v1::server_envelope::Payload::MtgSnapshot(
                                payload,
                            ),
                        ) => {
                            let epoch = payload
                                .snapshot
                                .as_ref()
                                .ok_or(TranscriptError::ProjectionEpoch)?
                                .projection_epoch;
                            if epoch <= projection_epoch {
                                return Err(TranscriptError::ProjectionEpoch);
                            }
                            projection_epoch = epoch;
                        }
                        _ => {}
                    }
                }
                protocol_message::Direction::Closed(_) => {
                    closed = Some((server_sequence, revision, event, projection_epoch));
                    connection = None;
                }
            }
        }
        Ok(())
    }

    fn check_route(
        expected_match: &mut Option<Vec<u8>>,
        expected_connection: &mut Option<Vec<u8>>,
        match_id: Option<&crate::vizier::core::v1::MatchId>,
        connection: Option<&crate::vizier::protocol::v1::ConnectionId>,
        allow_new_connection: bool,
    ) -> Result<(), TranscriptError> {
        let actual_match = match_id.ok_or(TranscriptError::Match)?.value.clone();
        if expected_match.get_or_insert_with(|| actual_match.clone()) != &actual_match {
            return Err(TranscriptError::Match);
        }
        let actual_connection = connection.ok_or(TranscriptError::Route)?.value.clone();
        if allow_new_connection || expected_connection.is_none() {
            *expected_connection = Some(actual_connection);
        } else if expected_connection.as_ref() != Some(&actual_connection) {
            return Err(TranscriptError::Route);
        }
        Ok(())
    }

    fn collect_messages(message: &MessageDescriptor, reachable: &mut BTreeSet<String>) {
        if !reachable.insert(message.full_name().to_owned()) {
            return;
        }
        for field in message.fields() {
            if let Kind::Message(child) = field.kind() {
                collect_messages(&child, reachable);
            }
        }
    }
}
