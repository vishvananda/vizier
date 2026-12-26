use std::env;
use std::fs;
use std::path::PathBuf;

use prost::Message;
use serde::Serialize;
use serde_json::Value;
use vizier_client_core::{ClientKernel, KernelOutput, TargetGroupInput, TargetInput, UiIntent};
use vizier_protocol::MTG_SCHEMA_VERSION;
use vizier_protocol::vizier::{
    core::v1 as core,
    mtg::v2 as mtg,
    protocol::v1::{
        self as protocol, ConnectionId, ContentVersion, MagicSnapshotPayload, ProtocolLimits,
        ServerEnvelope, ServerWelcome, server_envelope,
    },
};

const MATCH_ID: [u8; 16] = [7; 16];
const CONNECTION_ID: [u8; 16] = [4; 16];
const COMMAND_NONCE: [u8; 8] = [5; 8];

#[derive(Serialize)]
struct Transcript {
    version: u32,
    match_id: String,
    connection_id: String,
    command_nonce: String,
    steps: Vec<Step>,
}

#[derive(Serialize)]
struct Step {
    operation: &'static str,
    input: Option<String>,
    expected: Option<Value>,
    expected_error: Option<String>,
}

fn main() {
    let destination = env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .expect("usage: generate_client_transcript OUTPUT");
    let mut kernel = ClientKernel::new_browser(&MATCH_ID, &CONNECTION_ID, &COMMAND_NONCE)
        .expect("browser kernel");
    let mut steps = Vec::new();

    push_output(&mut steps, "start", None, kernel.start().expect("start"));
    let welcome = server(1, 0, server_envelope::Payload::Welcome(welcome()));
    push_server(&mut steps, &mut kernel, &welcome);
    push_server(&mut steps, &mut kernel, &welcome);
    let mut invalid = snapshot();
    invalid
        .client
        .as_mut()
        .expect("client")
        .battlefield
        .push(mtg::VisiblePermanent {
            handle: Some(core::ViewHandle { value: 99 }),
            definition: Some(mtg::CardDefinitionId { value: 1 }),
            owner: Some(core::PlayerId { value: 1 }),
            controller: Some(core::PlayerId { value: 1 }),
            damage: 0,
            power: Some(2),
            toughness: Some(2),
            ..mtg::VisiblePermanent::default()
        });
    push_server_error(
        &mut steps,
        &mut kernel,
        &server(
            2,
            4,
            server_envelope::Payload::MtgSnapshot(MagicSnapshotPayload {
                snapshot: Some(invalid),
            }),
        ),
        "invalid_reference",
    );
    push_server(
        &mut steps,
        &mut kernel,
        &server(
            2,
            4,
            server_envelope::Payload::MtgSnapshot(MagicSnapshotPayload {
                snapshot: Some(snapshot()),
            }),
        ),
    );
    push_intent(
        &mut steps,
        &mut kernel,
        UiIntent::TakeAction {
            offer_id: 4_000_001,
            objects: Vec::new(),
            player: None,
            blocks: Vec::new(),
            bands: Vec::new(),
            damage_assignments: Vec::new(),
        },
        r#"{"kind":"take_action","offer_id":4000001,"objects":[],"player":null,"blocks":[],"bands":[],"damage_assignments":[]}"#,
    );
    push_server(&mut steps, &mut kernel, &decision_envelope());
    push_intent(
        &mut steps,
        &mut kernel,
        UiIntent::ChooseTargets {
            decision_id: 71,
            decision_revision: 4,
            groups: vec![TargetGroupInput {
                group_id: 3,
                targets: vec![TargetInput::Player(2)],
                divisions: Vec::new(),
            }],
        },
        r#"{"kind":"choose_targets","decision_id":71,"decision_revision":4,"groups":[{"group_id":3,"targets":[{"kind":"player","value":2}],"divisions":[]}]}"#,
    );
    let mut rejected = server(
        4,
        4,
        server_envelope::Payload::CommandRejected(protocol::CommandRejected {
            code: "target_changed".to_owned(),
            retryable: false,
            minimum_resume_event: None,
        }),
    );
    rejected.command_id = Some(core::ClientCommandId {
        value: browser_command_id(),
    });
    push_server(&mut steps, &mut kernel, &rejected);
    push_server(
        &mut steps,
        &mut kernel,
        &server(
            5,
            4,
            server_envelope::Payload::Terminal(protocol::TerminalResult {
                winners: vec![core::PlayerId { value: 2 }],
                reason: "end_reason_life_total".to_owned(),
            }),
        ),
    );
    push_output(
        &mut steps,
        "transport_closed",
        None,
        kernel.transport_closed(),
    );

    let transcript = Transcript {
        version: 1,
        match_id: hex(&MATCH_ID),
        connection_id: hex(&CONNECTION_ID),
        command_nonce: hex(&COMMAND_NONCE),
        steps,
    };
    if let Some(parent) = destination.parent() {
        fs::create_dir_all(parent).expect("create transcript directory");
    }
    fs::write(
        destination,
        serde_json::to_string_pretty(&transcript).expect("serialize transcript") + "\n",
    )
    .expect("write transcript");
}

const fn browser_command_id() -> u64 {
    u64::from_le_bytes(COMMAND_NONCE) | (1 << 62)
}

fn push_server(steps: &mut Vec<Step>, kernel: &mut ClientKernel, envelope: &ServerEnvelope) {
    let bytes = envelope.encode_to_vec();
    let output = kernel.ingest_server_frame(&bytes).expect("server frame");
    push_output(steps, "server_frame", Some(hex(&bytes)), output);
}

fn push_server_error(
    steps: &mut Vec<Step>,
    kernel: &mut ClientKernel,
    envelope: &ServerEnvelope,
    expected_error: &str,
) {
    let bytes = envelope.encode_to_vec();
    let error = kernel
        .ingest_server_frame(&bytes)
        .expect_err("invalid server frame");
    assert_eq!(error.code(), expected_error);
    steps.push(Step {
        operation: "server_frame_error",
        input: Some(hex(&bytes)),
        expected: None,
        expected_error: Some(error.code().to_owned()),
    });
}

fn push_intent(
    steps: &mut Vec<Step>,
    kernel: &mut ClientKernel,
    intent: UiIntent,
    json: &'static str,
) {
    let output = kernel.apply_intent(intent).expect("intent");
    push_output(steps, "intent", Some(json.to_owned()), output);
}

fn push_output(
    steps: &mut Vec<Step>,
    operation: &'static str,
    input: Option<String>,
    output: KernelOutput,
) {
    let mut expected = serde_json::to_value(output).expect("output value");
    expected.sort_all_objects();
    steps.push(Step {
        operation,
        input,
        expected: Some(expected),
        expected_error: None,
    });
}

fn welcome() -> ServerWelcome {
    ServerWelcome {
        selected: Some(version()),
        content: Some(ContentVersion {
            engine_build: Some(core::Hash256 { value: vec![1; 32] }),
            ruleset_hash: Some(core::Hash256 { value: vec![2; 32] }),
            cardpack_hash: Some(core::Hash256 { value: vec![3; 32] }),
            format_policy_hash: Some(core::Hash256 { value: vec![4; 32] }),
            rng_algorithm: 1,
            state_codec_version: 1,
            event_codec_version: 1,
            hash_profile: 1,
            ..ContentVersion::default()
        }),
        capabilities: vec![
            protocol::Capability::Mtg as i32,
            protocol::Capability::SnapshotFallback as i32,
        ],
        resume_token: vec![9; 32],
        limits: Some(ProtocolLimits {
            maximum_inbound_bytes: 32 * 1024,
            maximum_snapshot_bytes: 1024 * 1024,
            maximum_pending_inputs: 16,
        }),
        actor: Some(core::ActorId { value: 17 }),
    }
}

fn snapshot() -> mtg::MagicViewSnapshot {
    mtg::MagicViewSnapshot {
        schema_version: MTG_SCHEMA_VERSION,
        viewer: Some(core::PlayerId { value: 1 }),
        revision: Some(core::StateRevision { value: 4 }),
        projection_epoch: 1,
        client: Some(mtg::MagicClientState {
            history: Vec::new(),
            turn: Some(mtg::VisibleTurn {
                turn_id: Some(mtg::TurnId { value: 1 }),
                ordinal: 1,
                active_player: Some(core::PlayerId { value: 1 }),
                phase: mtg::MagicPhase::PrecombatMain as i32,
                step: None,
                step_ordinal: 2,
                cleanup_iteration: 0,
                upcoming_players: Vec::new(),
            }),
            priority: Some(mtg::VisiblePriorityContext {
                grant_id: Some(mtg::PriorityGrantId { value: 4 }),
                holder: Some(core::PlayerId { value: 1 }),
                cause: mtg::PriorityGrantCause::TurnBoundary as i32,
                stack_size: 0,
                has_useful_actions: false,
            }),
            actions: vec![mtg::ActionOffer {
                offer_id: Some(mtg::ActionOfferId { value: 4_000_001 }),
                kind: mtg::VisibleActionKind::PassPriority as i32,
                label: "Pass priority".to_owned(),
                priority_grant_id: Some(mtg::PriorityGrantId { value: 4 }),
                expiry_revision: Some(core::StateRevision { value: 4 }),
                ..mtg::ActionOffer::default()
            }],
            projected_event: Some(core::EventSeq { value: 3 }),
            players: vec![mtg::VisiblePlayer {
                dungeon: None,
                speed: 0,
                speed_increase_triggered: false,
                player: Some(core::PlayerId { value: 1 }),
                life: 20,
                hand_size: 7,
                library_size: 53,
                mana: Some(mtg::VisibleMana::default()),
                ..mtg::VisiblePlayer::default()
            }],
            ..mtg::MagicClientState::default()
        }),
    }
}

fn decision_envelope() -> ServerEnvelope {
    server(
        3,
        4,
        server_envelope::Payload::Decision(protocol::DecisionRequest {
            parent_command_id: Some(core::ClientCommandId {
                value: browser_command_id(),
            }),
            deadline_unix_ms: None,
            decision: Some(protocol::decision_request::Decision::Mtg(
                mtg::TypedDecision {
                    decision_revision: 4,
                    subject: Some(core::PlayerId { value: 1 }),
                    authority: Some(core::PlayerId { value: 1 }),
                    cancelable: true,
                    prompt: "Choose a target".to_owned(),
                    decision: Some(core::DecisionId { value: 71 }),
                    request: Some(mtg::typed_decision::Request::Targets(
                        mtg::TargetSelectionRequest {
                            groups: vec![mtg::TargetGroupRequest {
                                group_id: Some(mtg::TargetGroupId { value: 3 }),
                                occurrence_id: Some(mtg::TargetOccurrenceId { value: 71_003 }),
                                minimum: 1,
                                maximum: 1,
                                ordered: true,
                                allow_repeated: false,
                                candidate_partitions: Vec::new(),
                                relations: Vec::new(),
                                division_total: None,
                                division_at_most: false,
                                candidates: vec![mtg::ViewerTarget {
                                    kind: Some(mtg::viewer_target::Kind::Player(core::PlayerId {
                                        value: 2,
                                    })),
                                }],
                                prompt: "Target player".to_owned(),
                            }],
                        },
                    )),
                },
            )),
        }),
    )
}

fn server(sequence: u64, revision: u64, payload: server_envelope::Payload) -> ServerEnvelope {
    ServerEnvelope {
        protocol: Some(version()),
        match_id: Some(core::MatchId {
            value: MATCH_ID.to_vec(),
        }),
        connection_id: Some(ConnectionId {
            value: CONNECTION_ID.to_vec(),
        }),
        server_message_seq: sequence,
        revision: Some(core::StateRevision { value: revision }),
        first_event: None,
        last_event: None,
        command_id: None,
        payload: Some(payload),
    }
}

const fn version() -> protocol::ProtocolVersion {
    protocol::ProtocolVersion { major: 1, minor: 1 }
}

fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut output = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        output.push(char::from(DIGITS[usize::from(byte >> 4)]));
        output.push(char::from(DIGITS[usize::from(byte & 0x0f)]));
    }
    output
}
