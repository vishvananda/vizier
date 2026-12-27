use std::error::Error;

use prost::Message;
use vizier_protocol::vizier::{
    core::v1 as core,
    mtg::v2 as mtg,
    protocol::v1::{
        self as protocol, ConnectionId, ContentVersion, MagicSnapshotPayload, ProtocolLimits,
        ServerEnvelope, ServerWelcome, client_decision, client_envelope, server_envelope,
    },
};
use vizier_protocol::{FrameErrorKind, MTG_SCHEMA_VERSION};

use crate::{
    ClientKernel, ConnectionStatus, KernelEffect, TargetGroupInput, TargetInput, UiIntent,
    VariableInput,
};

const MATCH_ID: [u8; 16] = [7; 16];
const CONNECTION_ID: [u8; 16] = [4; 16];

#[test]
fn hello_runs_without_a_browser() {
    let mut kernel = ClientKernel::new(&MATCH_ID, &CONNECTION_ID).expect("kernel");
    let start = kernel.start().expect("start");
    assert!(matches!(start.effects[0], KernelEffect::Send { .. }));
    assert!(matches!(
        start.effects[1],
        KernelEffect::PersistSession { .. }
    ));

    let welcome = server(
        1,
        0,
        server_envelope::Payload::Welcome(ServerWelcome {
            selected: Some(version()),
            content: Some(content()),
            capabilities: capabilities(),
            resume_token: vec![9; 32],
            limits: Some(limits()),
            actor: Some(core::ActorId { value: 17 }),
        }),
    );
    let output = kernel
        .ingest_server_frame(&welcome.encode_to_vec())
        .expect("welcome");
    assert_eq!(output.model.connection, ConnectionStatus::Active);
    assert!(matches!(
        kernel.start().expect_err("second start"),
        crate::KernelError::InvalidStartState
    ));
}

#[test]
fn malformed_checkpoint_preserves_the_json_source() {
    let error = ClientKernel::restore(&MATCH_ID, &CONNECTION_ID, "{")
        .err()
        .expect("malformed checkpoint");
    assert!(matches!(
        &error,
        crate::KernelError::SessionCheckpointDecode(_)
    ));
    assert!(error.source().is_some());
}

#[test]
fn sequence_gaps_request_recovery_without_applying_the_frame() {
    let mut kernel = ClientKernel::new(&MATCH_ID, &CONNECTION_ID).expect("kernel");
    kernel.start().expect("start");
    let gap = server(
        2,
        0,
        server_envelope::Payload::Welcome(ServerWelcome {
            selected: Some(version()),
            content: Some(content()),
            capabilities: capabilities(),
            resume_token: vec![1; 32],
            limits: Some(limits()),
            actor: Some(core::ActorId { value: 17 }),
        }),
    );
    let output = kernel
        .ingest_server_frame(&gap.encode_to_vec())
        .expect("typed recovery output");
    assert_eq!(output.model.connection, ConnectionStatus::Reconnecting);
    assert!(matches!(output.effects[0], KernelEffect::Reconnect));
    assert!(matches!(output.effects[1], KernelEffect::Render));
    assert!(matches!(
        output.effects[2],
        KernelEffect::PersistSession { .. }
    ));
}

#[test]
fn invalid_snapshot_is_atomic_and_the_sequence_can_be_retried() {
    let mut kernel = connected_kernel();
    let before = kernel.model().clone();
    let mut invalid = snapshot(4, 4_000_001);
    invalid
        .client
        .as_mut()
        .expect("client")
        .battlefield
        .push(mtg::VisiblePermanent {
            lineage: 1,
            handle: Some(core::ViewHandle { value: 99 }),
            definition: Some(mtg::CardDefinitionId { value: 1 }),
            owner: Some(core::PlayerId { value: 1 }),
            controller: Some(core::PlayerId { value: 1 }),
            tapped: false,
            damage: 0,
            power: Some(2),
            toughness: Some(2),
            token_definition: None,
            face_down: false,
            colors: Vec::new(),
            printing_id: None,
            finish_id: None,
        });
    let failed = server(
        2,
        4,
        server_envelope::Payload::MtgSnapshot(MagicSnapshotPayload {
            snapshot: Some(invalid),
        }),
    );
    assert!(matches!(
        kernel
            .ingest_server_frame(&failed.encode_to_vec())
            .expect_err("missing permanent detail"),
        crate::KernelError::Frame(error) if error.kind == FrameErrorKind::InvalidReference
    ));
    assert_eq!(kernel.model(), &before);

    let corrected = server(
        2,
        4,
        server_envelope::Payload::MtgSnapshot(MagicSnapshotPayload {
            snapshot: Some(snapshot(4, 4_000_001)),
        }),
    );
    let output = kernel
        .ingest_server_frame(&corrected.encode_to_vec())
        .expect("same sequence remains available");
    assert_eq!(output.model.revision, 4);
}

#[test]
fn exact_duplicates_are_idempotent_and_conflicts_are_rejected() {
    let mut kernel = connected_kernel();
    let frame = server(
        2,
        4,
        server_envelope::Payload::MtgSnapshot(MagicSnapshotPayload {
            snapshot: Some(snapshot(4, 4_000_001)),
        }),
    )
    .encode_to_vec();
    let first = kernel.ingest_server_frame(&frame).expect("first frame");
    let duplicate = kernel.ingest_server_frame(&frame).expect("exact duplicate");
    assert_eq!(duplicate.model, first.model);
    assert!(duplicate.effects.is_empty());

    let conflict = server(
        2,
        4,
        server_envelope::Payload::LocalLobby(protocol::LocalLobbyView::default()),
    );
    assert!(matches!(
        kernel
            .ingest_server_frame(&conflict.encode_to_vec())
            .expect_err("conflicting duplicate"),
        crate::KernelError::ConflictingServerSequence
    ));
}

#[test]
fn newer_projection_epoch_replaces_an_older_revision() {
    let mut kernel = connected_kernel();
    kernel
        .ingest_server_frame(
            &server(
                2,
                9,
                server_envelope::Payload::MtgSnapshot(MagicSnapshotPayload {
                    snapshot: Some(snapshot(9, 9_000_001)),
                }),
            )
            .encode_to_vec(),
        )
        .expect("initial epoch");
    let mut replacement = snapshot(1, 1_000_001);
    replacement.projection_epoch = 2;
    kernel
        .ingest_server_frame(
            &server(
                3,
                1,
                server_envelope::Payload::MtgSnapshot(MagicSnapshotPayload {
                    snapshot: Some(replacement),
                }),
            )
            .encode_to_vec(),
        )
        .expect("replacement epoch");

    assert_eq!(kernel.model().revision, 1);
    assert_eq!(kernel.model().projection_epoch, 2);
    assert_eq!(kernel.model().actions[0].id, 1_000_001);

    assert!(matches!(
        kernel
            .ingest_server_frame(
                &server(
                    4,
                    10,
                    server_envelope::Payload::MtgSnapshot(MagicSnapshotPayload {
                        snapshot: Some(snapshot(10, 10_000_001)),
                    }),
                )
                .encode_to_vec(),
            )
            .expect_err("old epoch"),
        crate::KernelError::StaleSnapshot
    ));
}

#[test]
fn snapshot_renders_acks_and_encodes_offered_action() {
    let mut kernel = connected_kernel();
    let snapshot = server(
        2,
        4,
        server_envelope::Payload::MtgSnapshot(MagicSnapshotPayload {
            snapshot: Some(snapshot(4, 4_000_001)),
        }),
    );

    let output = kernel
        .ingest_server_frame(&snapshot.encode_to_vec())
        .expect("snapshot");
    assert_eq!(output.model.revision, 4);
    assert_eq!(
        output.model.turn.as_ref().expect("turn").phase,
        "phase_precombat_main"
    );
    assert_eq!(output.model.actions[0].id, 4_000_001);
    assert!(matches!(output.effects[0], KernelEffect::Send { .. }));

    let output = kernel
        .apply_intent(UiIntent::TakeAction {
            offer_id: 4_000_001,
            objects: Vec::new(),
            player: None,
            blocks: Vec::new(),
            bands: Vec::new(),
            damage_assignments: Vec::new(),
        })
        .expect("take offered action");
    let KernelEffect::Send { bytes } = &output.effects[0] else {
        panic!("send effect")
    };
    let envelope = vizier_protocol::decode_client_frame(bytes)
        .expect("client command")
        .into_inner();
    let client_envelope::Payload::Command(command) = envelope.payload.expect("payload") else {
        panic!("command")
    };
    let Some(protocol::client_command::Game::Mtg(command)) = command.game else {
        panic!("Magic command");
    };
    assert!(matches!(
        command.kind,
        Some(mtg::magic_command::Kind::TakeAction(_))
    ));
    assert_eq!(output.model.pending_commands, 1);
}

#[test]
fn snapshot_renders_token_definition_as_negative_manifest_key() {
    let mut kernel = connected_kernel();
    let mut projected = snapshot(4, 4_000_001);
    let client = projected.client.as_mut().expect("client state");
    client.battlefield.push(mtg::VisiblePermanent {
        lineage: 1,
        handle: Some(core::ViewHandle { value: 41 }),
        definition: None,
        token_definition: Some(mtg::TokenDefinitionId { value: 0 }),
        owner: Some(core::PlayerId { value: 1 }),
        controller: Some(core::PlayerId { value: 1 }),
        power: Some(1),
        toughness: Some(1),
        ..mtg::VisiblePermanent::default()
    });
    client.permanent_details.push(mtg::VisiblePermanentDetail {
        handle: Some(core::ViewHandle { value: 41 }),
        ..mtg::VisiblePermanentDetail::default()
    });
    let snapshot = server(
        2,
        4,
        server_envelope::Payload::MtgSnapshot(MagicSnapshotPayload {
            snapshot: Some(projected),
        }),
    );

    let output = kernel
        .ingest_server_frame(&snapshot.encode_to_vec())
        .expect("token snapshot");

    assert_eq!(output.model.battlefield[0].definition, Some(-1));
}

#[test]
fn snapshot_renders_optional_printing_and_finish_identity() {
    let mut kernel = connected_kernel();
    let mut projected = snapshot(4, 4_000_001);
    projected
        .client
        .as_mut()
        .expect("client state")
        .zones
        .push(mtg::VisibleZone {
            kind: mtg::VisibleZoneKind::Hand as i32,
            owner: Some(core::PlayerId { value: 1 }),
            count: 1,
            cards: vec![mtg::VisibleCard {
                handle: Some(core::ViewHandle { value: 42 }),
                definition: Some(mtg::CardDefinitionId { value: 1 }),
                owner: Some(core::PlayerId { value: 1 }),
                lineage: 7,
                printing_id: Some("01234567-89ab-4cde-8fab-0123456789ab".to_owned()),
                finish_id: Some("vizier_prismatic_v1".to_owned()),
            }],
        });
    let frame = server(
        2,
        4,
        server_envelope::Payload::MtgSnapshot(MagicSnapshotPayload {
            snapshot: Some(projected),
        }),
    );

    let output = kernel
        .ingest_server_frame(&frame.encode_to_vec())
        .expect("presented snapshot");
    let card = &output.model.zones[0].cards[0];
    assert_eq!(card.owner, 1);
    assert_eq!(
        card.printing_id.as_deref(),
        Some("01234567-89ab-4cde-8fab-0123456789ab")
    );
    assert_eq!(card.finish.as_deref(), Some("vizier_prismatic_v1"));
}

#[test]
fn lobby_claim_uses_a_canonical_preset_and_hash() {
    let mut kernel = connected_kernel();
    let output = kernel
        .apply_intent(UiIntent::ClaimSeat {
            seat: protocol::LocalSeat::PlayerA as i32,
            deck_preset_id: "red_bolts_v1".to_owned(),
            cardpack_hash: "03".repeat(32),
        })
        .expect("seat claim");
    let KernelEffect::Send { bytes } = &output.effects[0] else {
        panic!("send effect")
    };
    let envelope = vizier_protocol::decode_client_frame(bytes)
        .expect("seat frame")
        .into_inner();
    let client_envelope::Payload::LocalSeatClaim(claim) = envelope.payload.expect("payload") else {
        panic!("seat claim")
    };
    assert_eq!(
        claim.deck,
        Some(protocol::local_seat_claim::Deck::DeckPresetId(
            "red_bolts_v1".to_owned()
        ))
    );
    assert_eq!(claim.cardpack_hash.expect("hash").value, vec![0x03; 32]);
}

#[test]
fn lobby_claim_encodes_a_custom_deck_as_definition_ids() {
    let mut kernel = connected_kernel();
    let output = kernel
        .apply_intent(UiIntent::ClaimSeatWithCustomDeck {
            seat: protocol::LocalSeat::PlayerA as i32,
            cards: vec![0, 17, 17],
            cardpack_hash: "03".repeat(32),
        })
        .expect("custom seat claim");
    let KernelEffect::Send { bytes } = &output.effects[0] else {
        panic!("send effect")
    };
    let envelope = vizier_protocol::decode_client_frame(bytes)
        .expect("seat frame")
        .into_inner();
    let client_envelope::Payload::LocalSeatClaim(claim) = envelope.payload.expect("payload") else {
        panic!("seat claim")
    };
    let Some(protocol::local_seat_claim::Deck::CustomDeck(deck)) = claim.deck else {
        panic!("custom deck")
    };
    assert_eq!(
        deck.cards
            .into_iter()
            .map(|definition| definition.value)
            .collect::<Vec<_>>(),
        vec![0, 17, 17]
    );
}

#[test]
fn lobby_claim_cannot_override_negotiated_content() {
    let mut kernel = connected_kernel();
    assert!(matches!(
        kernel
            .apply_intent(UiIntent::ClaimSeat {
                seat: protocol::LocalSeat::PlayerA as i32,
                deck_preset_id: "red_bolts_v1".to_owned(),
                cardpack_hash: "11".repeat(32),
            })
            .expect_err("mismatched cardpack"),
        crate::KernelError::CardpackMismatch
    ));
    assert_eq!(kernel.model().pending_commands, 0);
}

#[test]
fn restored_session_retries_the_same_command_and_advances_identity() {
    let mut kernel = connected_kernel();
    kernel
        .ingest_server_frame(
            &server(
                2,
                4,
                server_envelope::Payload::MtgSnapshot(MagicSnapshotPayload {
                    snapshot: Some(snapshot(4, 4_000_001)),
                }),
            )
            .encode_to_vec(),
        )
        .expect("snapshot");
    let first = kernel
        .apply_intent(UiIntent::TakeAction {
            offer_id: 4_000_001,
            objects: Vec::new(),
            player: None,
            blocks: Vec::new(),
            bands: Vec::new(),
            damage_assignments: Vec::new(),
        })
        .expect("first command");
    let first_command = sent_envelope(&first);
    let checkpoint = kernel.checkpoint_json().expect("checkpoint");
    assert_eq!(
        ClientKernel::restore(&MATCH_ID, &CONNECTION_ID, &checkpoint)
            .expect("restore")
            .model()
            .pending_commands,
        1
    );
    assert!(matches!(
        ClientKernel::restore(&MATCH_ID, &[5; 16], &checkpoint)
            .err()
            .expect("wrong connection"),
        crate::KernelError::SessionCheckpointIdentityMismatch
    ));

    let mut restored =
        ClientKernel::restore(&MATCH_ID, &CONNECTION_ID, &checkpoint).expect("restore");
    restored
        .apply_intent(UiIntent::Resume {
            resume_token: "09".repeat(32),
        })
        .expect("resume request");
    restored
        .ingest_server_frame(
            &server(
                3,
                4,
                server_envelope::Payload::Welcome(ServerWelcome {
                    selected: Some(version()),
                    content: Some(content()),
                    capabilities: capabilities(),
                    resume_token: vec![8; 32],
                    limits: Some(limits()),
                    actor: Some(core::ActorId { value: 17 }),
                }),
            )
            .encode_to_vec(),
        )
        .expect("renewed welcome");
    let resumed = restored
        .ingest_server_frame(
            &server(
                4,
                4,
                server_envelope::Payload::Resume(protocol::ResumeResult {
                    mode: protocol::ResumeMode::Snapshot as i32,
                    rotated_resume_token: vec![8; 32],
                    rejection_code: None,
                }),
            )
            .encode_to_vec(),
        )
        .expect("resume result");
    let retried = resumed
        .effects
        .iter()
        .find_map(|effect| match effect {
            KernelEffect::Send { bytes } => Some(
                vizier_protocol::decode_client_frame(bytes)
                    .ok()?
                    .into_inner(),
            ),
            _ => None,
        })
        .expect("retry frame");
    assert_eq!(
        command_id(&retried),
        command_id(&first_command),
        "retry preserves command identity"
    );
    assert_ne!(
        retried.client_message_seq, first_command.client_message_seq,
        "transport sequence advances independently"
    );

    let mut committed = server(
        5,
        5,
        server_envelope::Payload::CommandCommitted(protocol::CommandCommitted {}),
    );
    committed.command_id = Some(core::ClientCommandId { value: 1 });
    let acknowledged = restored
        .ingest_server_frame(&committed.encode_to_vec())
        .expect("commit");
    assert!(acknowledged.effects.iter().any(|effect| matches!(
        effect,
        KernelEffect::CommandReceipt { command_id, revision: 5, rejection: None }
            if command_id == "1"
    )));
    restored
        .ingest_server_frame(
            &server(
                6,
                5,
                server_envelope::Payload::MtgSnapshot(MagicSnapshotPayload {
                    snapshot: Some(snapshot(5, 5_000_001)),
                }),
            )
            .encode_to_vec(),
        )
        .expect("replacement snapshot");
    let second = restored
        .apply_intent(UiIntent::TakeAction {
            offer_id: 5_000_001,
            objects: Vec::new(),
            player: None,
            blocks: Vec::new(),
            bands: Vec::new(),
            damage_assignments: Vec::new(),
        })
        .expect("second command");
    assert_eq!(command_id(&sent_envelope(&second)), Some(2));
}

include!("browser_command_tests.rs");

#[test]
fn grouped_target_decision_preserves_groups_order_and_divisions() {
    let mut kernel = connected_kernel();
    let typed = grouped_target_request();
    kernel
        .ingest_server_frame(
            &server(
                2,
                4,
                server_envelope::Payload::MtgSnapshot(MagicSnapshotPayload {
                    snapshot: Some(snapshot(4, 4_000_001)),
                }),
            )
            .encode_to_vec(),
        )
        .expect("decision snapshot");
    kernel
        .apply_intent(UiIntent::TakeAction {
            offer_id: 4_000_001,
            objects: Vec::new(),
            player: None,
            blocks: Vec::new(),
            bands: Vec::new(),
            damage_assignments: Vec::new(),
        })
        .expect("parent command");
    kernel
        .ingest_server_frame(
            &server(
                3,
                4,
                server_envelope::Payload::Decision(protocol::DecisionRequest {
                    parent_command_id: Some(core::ClientCommandId { value: 1 }),
                    deadline_unix_ms: None,
                    decision: Some(protocol::decision_request::Decision::Mtg(typed)),
                }),
            )
            .encode_to_vec(),
        )
        .expect("decision request");
    assert_eq!(
        kernel
            .model()
            .decision
            .as_ref()
            .expect("decision")
            .groups
            .len(),
        2
    );
    assert!(matches!(
        kernel
            .apply_intent(UiIntent::ChooseTargets {
                decision_id: 71,
                decision_revision: 3,
                groups: Vec::new(),
            })
            .expect_err("stale decision"),
        crate::KernelError::StaleDecision
    ));

    let output = kernel
        .apply_intent(UiIntent::ChooseTargets {
            decision_id: 71,
            decision_revision: 4,
            groups: vec![
                TargetGroupInput {
                    group_id: 3,
                    targets: vec![TargetInput::Player(2), TargetInput::Player(1)],
                    divisions: vec![2, 1],
                },
                TargetGroupInput {
                    group_id: 8,
                    targets: vec![TargetInput::Player(1)],
                    divisions: Vec::new(),
                },
            ],
        })
        .expect("target response");
    let KernelEffect::Send { bytes } = &output.effects[0] else {
        panic!("send effect")
    };
    let envelope = vizier_protocol::decode_client_frame(bytes)
        .expect("decision frame")
        .into_inner();
    let client_envelope::Payload::Decision(decision) = envelope.payload.expect("payload") else {
        panic!("decision")
    };
    assert_eq!(
        decision
            .meta
            .as_ref()
            .and_then(|meta| meta.player.as_ref())
            .map(|player| player.value),
        Some(2)
    );
    assert_eq!(
        decision
            .meta
            .as_ref()
            .and_then(|meta| meta.actor.as_ref())
            .map(|actor| actor.value),
        Some(17)
    );
    let client_decision::Answer::MtgTargets(answer) = decision.answer.expect("answer") else {
        panic!("grouped targets")
    };
    assert_eq!(
        answer.groups[0].group_id.as_ref().map(|id| id.value),
        Some(3)
    );
    assert_eq!(answer.groups[0].divisions, vec![2, 1]);
    assert_eq!(
        answer.groups[0].targets[0].kind,
        Some(mtg::viewer_target::Kind::Player(core::PlayerId {
            value: 2
        }))
    );
    assert_eq!(
        answer.groups[1].group_id.as_ref().map(|id| id.value),
        Some(8)
    );

    let output = kernel
        .apply_intent(UiIntent::CancelDecision {
            decision_id: 71,
            decision_revision: 4,
        })
        .expect("cancel target selection");
    let KernelEffect::Send { bytes } = &output.effects[0] else {
        panic!("send effect")
    };
    let envelope = vizier_protocol::decode_client_frame(bytes)
        .expect("cancel frame")
        .into_inner();
    let client_envelope::Payload::Decision(decision) = envelope.payload.expect("payload") else {
        panic!("decision")
    };
    let client_decision::Answer::Cancel(cancel) = decision.answer.expect("answer") else {
        panic!("cancellation")
    };
    assert_eq!(cancel.decision.as_ref().map(|id| id.value), Some(71));
    assert_eq!(cancel.decision_revision, 4);

    let mut committed = server(
        4,
        4,
        server_envelope::Payload::CommandCommitted(protocol::CommandCommitted {}),
    );
    committed.command_id = Some(core::ClientCommandId { value: 1 });
    kernel
        .ingest_server_frame(&committed.encode_to_vec())
        .expect("parent committed");
    assert!(kernel.model().decision.is_none());
}

#[test]
fn variable_decision_renders_range_and_encodes_answer() {
    let mut kernel = connected_kernel();
    kernel
        .ingest_server_frame(
            &server(
                2,
                4,
                server_envelope::Payload::MtgSnapshot(MagicSnapshotPayload {
                    snapshot: Some(snapshot(4, 4_000_001)),
                }),
            )
            .encode_to_vec(),
        )
        .expect("decision snapshot");
    kernel
        .apply_intent(UiIntent::TakeAction {
            offer_id: 4_000_001,
            objects: Vec::new(),
            player: None,
            blocks: Vec::new(),
            bands: Vec::new(),
            damage_assignments: Vec::new(),
        })
        .expect("parent command");
    kernel
        .ingest_server_frame(
            &server(
                3,
                4,
                server_envelope::Payload::Decision(protocol::DecisionRequest {
                    parent_command_id: Some(core::ClientCommandId { value: 1 }),
                    deadline_unix_ms: None,
                    decision: Some(protocol::decision_request::Decision::Mtg(variable_request())),
                }),
            )
            .encode_to_vec(),
        )
        .expect("variable request");
    let variable = &kernel
        .model()
        .decision
        .as_ref()
        .expect("decision")
        .variables[0];
    assert_eq!(
        (variable.variable, variable.minimum, variable.maximum),
        (0, 0, 5)
    );
    assert_eq!(variable.allowed_values, [0, 3, 5]);

    let output = kernel
        .apply_intent(UiIntent::ChooseVariables {
            decision_id: 72,
            decision_revision: 4,
            variables: vec![VariableInput {
                variable: 0,
                value: 3,
            }],
        })
        .expect("variable response");
    let KernelEffect::Send { bytes } = &output.effects[0] else {
        panic!("send effect")
    };
    let envelope = vizier_protocol::decode_client_frame(bytes)
        .expect("decision frame")
        .into_inner();
    let client_envelope::Payload::Decision(decision) = envelope.payload.expect("payload") else {
        panic!("decision")
    };
    let client_decision::Answer::MtgVariables(answer) = decision.answer.expect("answer") else {
        panic!("variable answer")
    };
    assert_eq!(
        answer.variables[0].variable.as_ref().map(|id| id.value),
        Some(0)
    );
    assert_eq!(answer.variables[0].value, 3);
}

#[test]
fn object_choice_renders_candidates_and_encodes_answer() {
    let mut kernel = connected_kernel();
    kernel
        .ingest_server_frame(
            &server(
                2,
                4,
                server_envelope::Payload::MtgSnapshot(MagicSnapshotPayload {
                    snapshot: Some(snapshot(4, 4_000_001)),
                }),
            )
            .encode_to_vec(),
        )
        .expect("decision snapshot");
    kernel
        .apply_intent(UiIntent::TakeAction {
            offer_id: 4_000_001,
            objects: Vec::new(),
            player: None,
            blocks: Vec::new(),
            bands: Vec::new(),
            damage_assignments: Vec::new(),
        })
        .expect("parent command");
    kernel
        .ingest_server_frame(
            &server(
                3,
                4,
                server_envelope::Payload::Decision(protocol::DecisionRequest {
                    parent_command_id: Some(core::ClientCommandId { value: 1 }),
                    deadline_unix_ms: None,
                    decision: Some(protocol::decision_request::Decision::Mtg(
                        object_choice_request(),
                    )),
                }),
            )
            .encode_to_vec(),
        )
        .expect("object-choice request");
    assert_eq!(
        kernel
            .model()
            .decision
            .as_ref()
            .expect("decision")
            .object_candidates,
        [41, 43]
    );

    let output = kernel
        .apply_intent(UiIntent::ChooseObject {
            decision_id: 73,
            decision_revision: 4,
            object: 43,
        })
        .expect("object-choice response");
    let KernelEffect::Send { bytes } = &output.effects[0] else {
        panic!("send effect")
    };
    let envelope = vizier_protocol::decode_client_frame(bytes)
        .expect("decision frame")
        .into_inner();
    let client_envelope::Payload::Decision(decision) = envelope.payload.expect("payload") else {
        panic!("decision")
    };
    let client_decision::Answer::MtgObject(answer) = decision.answer.expect("answer") else {
        panic!("object-choice answer")
    };
    assert_eq!(answer.decision.as_ref().map(|id| id.value), Some(73));
    assert_eq!(answer.decision_revision, 4);
    assert_eq!(answer.object.as_ref().map(|object| object.value), Some(43));
}

#[test]
fn tap_state_choice_renders_target_and_encodes_answer() {
    let mut kernel = connected_kernel();
    kernel
        .ingest_server_frame(
            &server(
                2,
                4,
                server_envelope::Payload::MtgSnapshot(MagicSnapshotPayload {
                    snapshot: Some(snapshot(4, 4_000_001)),
                }),
            )
            .encode_to_vec(),
        )
        .expect("decision snapshot");
    kernel
        .apply_intent(UiIntent::TakeAction {
            offer_id: 4_000_001,
            objects: Vec::new(),
            player: None,
            blocks: Vec::new(),
            bands: Vec::new(),
            damage_assignments: Vec::new(),
        })
        .expect("parent command");
    kernel
        .ingest_server_frame(
            &server(
                3,
                4,
                server_envelope::Payload::Decision(protocol::DecisionRequest {
                    parent_command_id: Some(core::ClientCommandId { value: 1 }),
                    deadline_unix_ms: None,
                    decision: Some(protocol::decision_request::Decision::Mtg(
                        tap_state_request(),
                    )),
                }),
            )
            .encode_to_vec(),
        )
        .expect("tap-state request");
    assert_eq!(
        kernel
            .model()
            .decision
            .as_ref()
            .expect("decision")
            .tap_state_target,
        Some(41)
    );

    let output = kernel
        .apply_intent(UiIntent::ChooseTappedState {
            decision_id: 79,
            decision_revision: 4,
            tapped: false,
        })
        .expect("tap-state response");
    let KernelEffect::Send { bytes } = &output.effects[0] else {
        panic!("send effect")
    };
    let envelope = vizier_protocol::decode_client_frame(bytes)
        .expect("decision frame")
        .into_inner();
    let client_envelope::Payload::Decision(decision) = envelope.payload.expect("payload") else {
        panic!("decision")
    };
    let client_decision::Answer::MtgTapState(answer) = decision.answer.expect("answer") else {
        panic!("tap-state answer")
    };
    assert_eq!(answer.decision.as_ref().map(|id| id.value), Some(79));
    assert_eq!(answer.decision_revision, 4);
    assert_eq!(answer.state, mtg::TapState::Untapped as i32);
}

#[test]
fn basic_land_type_choice_renders_options_and_encodes_answer() {
    let mut kernel = connected_kernel();
    kernel
        .ingest_server_frame(
            &server(
                2,
                4,
                server_envelope::Payload::MtgSnapshot(MagicSnapshotPayload {
                    snapshot: Some(snapshot(4, 4_000_001)),
                }),
            )
            .encode_to_vec(),
        )
        .expect("decision snapshot");
    kernel
        .apply_intent(UiIntent::TakeAction {
            offer_id: 4_000_001,
            objects: Vec::new(),
            player: None,
            blocks: Vec::new(),
            bands: Vec::new(),
            damage_assignments: Vec::new(),
        })
        .expect("parent command");
    kernel
        .ingest_server_frame(
            &server(
                3,
                4,
                server_envelope::Payload::Decision(protocol::DecisionRequest {
                    parent_command_id: Some(core::ClientCommandId { value: 1 }),
                    deadline_unix_ms: None,
                    decision: Some(protocol::decision_request::Decision::Mtg(
                        basic_land_type_request(),
                    )),
                }),
            )
            .encode_to_vec(),
        )
        .expect("basic-land-type request");
    assert_eq!(
        kernel
            .model()
            .decision
            .as_ref()
            .expect("decision")
            .basic_land_types,
        [1, 2, 3, 4, 5]
    );

    let output = kernel
        .apply_intent(UiIntent::ChooseBasicLandType {
            decision_id: 83,
            decision_revision: 4,
            land_type: mtg::BasicLandType::Swamp as i32,
        })
        .expect("basic-land-type response");
    let KernelEffect::Send { bytes } = &output.effects[0] else {
        panic!("send effect")
    };
    let envelope = vizier_protocol::decode_client_frame(bytes)
        .expect("decision frame")
        .into_inner();
    let client_envelope::Payload::Decision(decision) = envelope.payload.expect("payload") else {
        panic!("decision")
    };
    let client_decision::Answer::MtgBasicLandType(answer) = decision.answer.expect("answer") else {
        panic!("basic-land-type answer")
    };
    assert_eq!(answer.decision.as_ref().map(|id| id.value), Some(83));
    assert_eq!(answer.decision_revision, 4);
    assert_eq!(answer.land_type, mtg::BasicLandType::Swamp as i32);
}

#[test]
fn damage_interception_choice_renders_options_and_encodes_answer() {
    let mut kernel = connected_kernel();
    kernel
        .ingest_server_frame(
            &server(
                2,
                4,
                server_envelope::Payload::MtgSnapshot(MagicSnapshotPayload {
                    snapshot: Some(snapshot(4, 4_000_001)),
                }),
            )
            .encode_to_vec(),
        )
        .expect("decision snapshot");
    kernel
        .apply_intent(UiIntent::TakeAction {
            offer_id: 4_000_001,
            objects: Vec::new(),
            player: None,
            blocks: Vec::new(),
            bands: Vec::new(),
            damage_assignments: Vec::new(),
        })
        .expect("parent command");
    kernel
        .ingest_server_frame(
            &server(
                3,
                4,
                server_envelope::Payload::Decision(protocol::DecisionRequest {
                    parent_command_id: Some(core::ClientCommandId { value: 1 }),
                    deadline_unix_ms: None,
                    decision: Some(protocol::decision_request::Decision::Mtg(
                        damage_interception_request(),
                    )),
                }),
            )
            .encode_to_vec(),
        )
        .expect("damage interception request");
    let options = &kernel
        .model()
        .decision
        .as_ref()
        .expect("decision")
        .damage_interceptions;
    assert_eq!(options.len(), 2);
    assert_eq!((options[0].id, options[0].kind.as_str()), (4, "prevention"));
    assert_eq!(
        (options[1].id, options[1].kind.as_str()),
        (9, "redirection")
    );

    let output = kernel
        .apply_intent(UiIntent::ChooseDamageInterception {
            decision_id: 89,
            decision_revision: 4,
            option_id: 9,
        })
        .expect("damage interception response");
    let KernelEffect::Send { bytes } = &output.effects[0] else {
        panic!("send effect")
    };
    let envelope = vizier_protocol::decode_client_frame(bytes)
        .expect("decision frame")
        .into_inner();
    let client_envelope::Payload::Decision(decision) = envelope.payload.expect("payload") else {
        panic!("decision")
    };
    let client_decision::Answer::MtgDamageInterception(answer) = decision.answer.expect("answer")
    else {
        panic!("damage interception answer")
    };
    assert_eq!(answer.decision.as_ref().map(|id| id.value), Some(89));
    assert_eq!(answer.decision_revision, 4);
    assert_eq!(answer.option_id, 9);
}

fn object_choice_request() -> mtg::TypedDecision {
    mtg::TypedDecision {
        decision_revision: 4,
        subject: Some(core::PlayerId { value: 2 }),
        authority: Some(core::PlayerId { value: 1 }),
        cancelable: false,
        prompt: "Choose a creature to sacrifice".to_owned(),
        decision: Some(core::DecisionId { value: 73 }),
        request: Some(mtg::typed_decision::Request::ObjectChoice(
            mtg::ObjectSelectionRequest {
                chosen: Vec::new(),
                candidates: [41, 43]
                    .into_iter()
                    .map(|value| core::ViewHandle { value })
                    .collect(),
            },
        )),
    }
}

fn tap_state_request() -> mtg::TypedDecision {
    mtg::TypedDecision {
        decision_revision: 4,
        subject: Some(core::PlayerId { value: 2 }),
        authority: Some(core::PlayerId { value: 1 }),
        cancelable: true,
        prompt: "Tap, untap, or decline".to_owned(),
        decision: Some(core::DecisionId { value: 79 }),
        request: Some(mtg::typed_decision::Request::TapState(
            mtg::TapStateSelectionRequest {
                target: Some(core::ViewHandle { value: 41 }),
                options: vec![mtg::TapState::Tapped as i32, mtg::TapState::Untapped as i32],
            },
        )),
    }
}

fn basic_land_type_request() -> mtg::TypedDecision {
    mtg::TypedDecision {
        decision_revision: 4,
        subject: Some(core::PlayerId { value: 2 }),
        authority: Some(core::PlayerId { value: 1 }),
        cancelable: false,
        prompt: "Choose a basic land type".to_owned(),
        decision: Some(core::DecisionId { value: 83 }),
        request: Some(mtg::typed_decision::Request::BasicLandType(
            mtg::BasicLandTypeSelectionRequest {
                options: vec![
                    mtg::BasicLandType::Plains as i32,
                    mtg::BasicLandType::Island as i32,
                    mtg::BasicLandType::Swamp as i32,
                    mtg::BasicLandType::Mountain as i32,
                    mtg::BasicLandType::Forest as i32,
                ],
            },
        )),
    }
}

fn damage_interception_request() -> mtg::TypedDecision {
    mtg::TypedDecision {
        decision_revision: 4,
        subject: Some(core::PlayerId { value: 1 }),
        authority: Some(core::PlayerId { value: 1 }),
        cancelable: false,
        prompt: "Choose which damage effect applies next".to_owned(),
        decision: Some(core::DecisionId { value: 89 }),
        request: Some(mtg::typed_decision::Request::DamageInterception(
            mtg::DamageInterceptionSelectionRequest {
                options: vec![
                    mtg::DamageInterceptionOption {
                        basis: None,
                        option_id: 4,
                        kind: mtg::DamageInterceptionKind::Prevention as i32,
                        source: None,
                        source_definition: None,
                        prevention_capacity: None,
                        share: None,
                    },
                    mtg::DamageInterceptionOption {
                        basis: None,
                        option_id: 9,
                        kind: mtg::DamageInterceptionKind::Redirection as i32,
                        source: None,
                        source_definition: None,
                        prevention_capacity: None,
                        share: None,
                    },
                ],
                given: Vec::new(),
            },
        )),
    }
}

fn variable_request() -> mtg::TypedDecision {
    mtg::TypedDecision {
        decision_revision: 4,
        subject: Some(core::PlayerId { value: 2 }),
        authority: Some(core::PlayerId { value: 1 }),
        cancelable: true,
        prompt: "Choose X".to_owned(),
        decision: Some(core::DecisionId { value: 72 }),
        request: Some(mtg::typed_decision::Request::Variables(
            mtg::VariableSelectionRequest {
                variables: vec![mtg::VariableRange {
                    allowed_values: vec![0, 3, 5],
                    variable: Some(mtg::VariableId { value: 0 }),
                    minimum: 0,
                    maximum: 5,
                }],
            },
        )),
    }
}

fn grouped_target_request() -> mtg::TypedDecision {
    mtg::TypedDecision {
        decision_revision: 4,
        subject: Some(core::PlayerId { value: 2 }),
        authority: Some(core::PlayerId { value: 1 }),
        cancelable: true,
        prompt: "Choose targets".to_owned(),
        decision: Some(core::DecisionId { value: 71 }),
        request: Some(mtg::typed_decision::Request::Targets(
            mtg::TargetSelectionRequest {
                groups: [3, 8]
                    .into_iter()
                    .map(|group_id| mtg::TargetGroupRequest {
                        group_id: Some(mtg::TargetGroupId { value: group_id }),
                        occurrence_id: Some(mtg::TargetOccurrenceId {
                            value: 71_000 + u64::from(group_id),
                        }),
                        minimum: 1,
                        maximum: if group_id == 3 { 2 } else { 1 },
                        ordered: true,
                        allow_repeated: false,
                        candidate_partitions: Vec::new(),
                        relations: Vec::new(),
                        candidates: [1, 2]
                            .into_iter()
                            .map(|value| mtg::ViewerTarget {
                                kind: Some(mtg::viewer_target::Kind::Player(core::PlayerId {
                                    value,
                                })),
                            })
                            .collect(),
                        prompt: format!("Group {group_id}"),
                        division_total: None,
                        division_at_most: false,
                    })
                    .collect(),
            },
        )),
    }
}

include!("kernel_decision_test_support.rs");

fn connected_kernel() -> ClientKernel {
    let mut kernel = ClientKernel::new(&MATCH_ID, &CONNECTION_ID).expect("kernel");
    kernel.start().expect("start");
    let welcome = server(
        1,
        0,
        server_envelope::Payload::Welcome(ServerWelcome {
            selected: Some(version()),
            content: Some(content()),
            capabilities: capabilities(),
            resume_token: vec![9; 32],
            limits: Some(limits()),
            actor: Some(core::ActorId { value: 17 }),
        }),
    );
    kernel
        .ingest_server_frame(&welcome.encode_to_vec())
        .expect("welcome");
    kernel
}

fn capabilities() -> Vec<i32> {
    vec![
        protocol::Capability::Mtg as i32,
        protocol::Capability::SnapshotFallback as i32,
    ]
}

fn snapshot(revision: u64, offer_id: u64) -> mtg::MagicViewSnapshot {
    mtg::MagicViewSnapshot {
        schema_version: MTG_SCHEMA_VERSION,
        viewer: Some(core::PlayerId { value: 1 }),
        revision: Some(core::StateRevision { value: revision }),
        projection_epoch: 1,
        client: Some(client_state(revision, offer_id)),
    }
}

fn visible_player() -> mtg::VisiblePlayer {
    mtg::VisiblePlayer {
        dungeon: None,
        speed: 0,
        speed_increase_triggered: false,
        monarch: false,
        player: Some(core::PlayerId { value: 1 }),
        life: 20,
        hand_size: 7,
        hand: Vec::new(),
        library_size: 53,
        graveyard_definitions: Vec::new(),
        mana: Some(mtg::VisibleMana::default()),
    }
}

fn client_state(revision: u64, offer_id: u64) -> mtg::MagicClientState {
    mtg::MagicClientState {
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
            grant_id: Some(mtg::PriorityGrantId { value: revision }),
            holder: Some(core::PlayerId { value: 1 }),
            cause: mtg::PriorityGrantCause::TurnBoundary as i32,
            stack_size: 0,
            has_useful_actions: false,
        }),
        zones: Vec::new(),
        permanent_details: Vec::new(),
        combat: None,
        actions: vec![mtg::ActionOffer {
            offer_id: Some(mtg::ActionOfferId { value: offer_id }),
            kind: mtg::VisibleActionKind::PassPriority as i32,
            source: None,
            ability_ordinal: None,
            ability_definition: None,
            mana_kind: None,
            mana_combination: None,
            triggered_mana_options: Vec::new(),
            effect_handle: None,
            label: "Pass priority".to_owned(),
            object_candidates: Vec::new(),
            player_candidates: Vec::new(),
            banding_candidates: Vec::new(),
            auto_payment_sources: Vec::new(),
            damage_defaults: Vec::new(),
            preview: None,
            priority_grant_id: Some(mtg::PriorityGrantId { value: revision }),
            expiry_revision: Some(core::StateRevision { value: revision }),
        }],
        decision: None,
        decision_source: None,
        terminal: None,
        projected_event: Some(core::EventSeq { value: 3 }),
        players: vec![visible_player()],
        battlefield: Vec::new(),
        stack: Vec::new(),
    }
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

fn content() -> ContentVersion {
    ContentVersion {
        engine_build: Some(core::Hash256 { value: vec![1; 32] }),
        ruleset_hash: Some(core::Hash256 { value: vec![2; 32] }),
        cardpack_hash: Some(core::Hash256 { value: vec![3; 32] }),
        format_policy_hash: Some(core::Hash256 { value: vec![4; 32] }),
        rng_algorithm: 1,
        state_codec_version: 1,
        event_codec_version: 1,
        hash_profile: 1,
        ..ContentVersion::default()
    }
}

const fn limits() -> ProtocolLimits {
    ProtocolLimits {
        maximum_inbound_bytes: 32 * 1024,
        maximum_snapshot_bytes: 1024 * 1024,
        maximum_pending_inputs: 16,
    }
}

const fn version() -> vizier_protocol::vizier::protocol::v1::ProtocolVersion {
    vizier_protocol::vizier::protocol::v1::ProtocolVersion { major: 1, minor: 1 }
}

fn sent_envelope(output: &crate::KernelOutput) -> protocol::ClientEnvelope {
    output
        .effects
        .iter()
        .find_map(|effect| match effect {
            KernelEffect::Send { bytes } => vizier_protocol::decode_client_frame(bytes)
                .ok()
                .map(vizier_protocol::ValidatedClientEnvelope::into_inner),
            _ => None,
        })
        .expect("sent client envelope")
}

fn command_id(envelope: &protocol::ClientEnvelope) -> Option<u64> {
    match envelope.payload.as_ref()? {
        client_envelope::Payload::Command(value) => {
            value.meta.as_ref()?.command_id.as_ref().map(|id| id.value)
        }
        client_envelope::Payload::Decision(value) => {
            value.meta.as_ref()?.command_id.as_ref().map(|id| id.value)
        }
        _ => None,
    }
}

#[path = "projection_tests.rs"]
mod projection;

include!("projection_order_tests.rs");

#[path = "entry_value_tests.rs"]
mod entry_values;
#[path = "text_word_tests.rs"]
mod text_words;
#[path = "trigger_order_tests.rs"]
mod trigger_order;

#[path = "face_down_tests.rs"]
mod face_down;

include!("resume_tests.rs");

#[path = "player_view_transport_tests.rs"]
mod player_view_transport;
