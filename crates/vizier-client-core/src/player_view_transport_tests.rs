use super::*;
use vizier_protocol::vizier::recipient::v1 as recipient;

#[path = "player_view_history_transport_tests.rs"]
mod history;

#[path = "player_view_text_tests.rs"]
mod text_tests;

#[path = "player_view_delivery_tests.rs"]
mod delivery_tests;

#[path = "player_view_resume_tests.rs"]
mod resume_tests;

#[path = "recipient_action_tests.rs"]
mod recipient_action_tests;

fn connected() -> ClientKernel {
    connected_with_limit(1024 * 1024)
}

fn connected_with_limit(maximum_snapshot_bytes: u32) -> ClientKernel {
    let mut kernel = ClientKernel::new(&MATCH_ID, &CONNECTION_ID).unwrap();
    kernel.enable_player_view().unwrap();
    let hello = sent_envelope(&kernel.start().unwrap());
    let Some(client_envelope::Payload::Hello(hello)) = hello.payload else {
        panic!("hello")
    };
    assert_eq!(hello.capabilities, vec![1, 3]);
    kernel
        .ingest_server_frame(
            &server(
                1,
                0,
                server_envelope::Payload::Welcome(ServerWelcome {
                    selected: Some(version()),
                    content: Some(content()),
                    capabilities: vec![1, 3],
                    resume_token: vec![9; 32],
                    limits: Some(ProtocolLimits {
                        maximum_snapshot_bytes,
                        ..limits()
                    }),
                    actor: Some(core::ActorId { value: 17 }),
                }),
            )
            .encode_to_vec(),
        )
        .unwrap();
    kernel
}

fn view() -> recipient::PlayerView {
    recipient::PlayerView {
        schema_version: vizier_protocol::PRESENTED_PLAYER_VIEW_SCHEMA_VERSION,
        match_id: Some(core::MatchId {
            value: MATCH_ID.to_vec(),
        }),
        client_schema_version: MTG_SCHEMA_VERSION,
        viewer: Some(core::PlayerId { value: 1 }),
        revision: Some(core::StateRevision { value: 4 }),
        projection_epoch: 1,
        client: Some(client_state(4, 4_000_001)),
        recipient: Some(recipient::RecipientCheckpoint {
            header: Some(recipient::Header {
                envelope_version: 1,
                scope: Some(recipient::StreamScope {
                    session: MATCH_ID.to_vec(),
                    recipient: 1,
                    rules: vec![2; 32],
                    content: vec![3; 32],
                    schema: 1,
                }),
                capabilities: [1, 2, 3]
                    .map(|family| recipient::Capability { family, version: 1 })
                    .to_vec(),
            }),
            // These client-only fixtures test the opaque boundary, not root admission.
            families: vec![vec![1], vec![2], vec![3]],
        }),
        presentation: Some(recipient::MatchPresentation {
            participants: vec![recipient::ParticipantPresentation {
                player: Some(core::PlayerId { value: 1 }),
                display_name: "Player".into(),
                deck_back_id: "standard".into(),
            }],
            art_publication_hash: vec![],
        }),
        deck_context: Some(recipient::MatchDeckContext {
            format_policy_hash: vec![4; 32],
            decks: vec![recipient::StartingDeckDisclosure {
                player: Some(core::PlayerId { value: 1 }),
                cards: 60,
                ..recipient::StartingDeckDisclosure::default()
            }],
        }),
        evaluation: Some(recipient::PlayerEvaluationFacts::default()),
        ..recipient::PlayerView::default()
    }
}

fn frame(sequence: u64, view: &recipient::PlayerView) -> Vec<u8> {
    server(
        sequence,
        view.revision.as_ref().unwrap().value,
        server_envelope::Payload::PlayerView(protocol::PlayerViewPayload {
            view: view.encode_to_vec(),
        }),
    )
    .encode_to_vec()
}

#[test]
fn view_renders_through_shared_mapper_and_preserves_exact_extensions() {
    let mut kernel = connected();
    let view = view();
    let mut raw = view.encode_to_vec();
    // Unknown field 100 is preserved for the recipient worker, not reencoded away.
    raw.extend_from_slice(&[0xa0, 0x06, 0x01]);
    let output = kernel
        .ingest_server_frame(
            &server(
                2,
                4,
                server_envelope::Payload::PlayerView(protocol::PlayerViewPayload {
                    view: raw.clone(),
                }),
            )
            .encode_to_vec(),
        )
        .unwrap();
    assert_eq!(output.model.actions[0].id, 4_000_001);
    assert_eq!(output.model.viewer, Some(1));
    assert_eq!(output.model.player_view_delivery.as_deref(), Some("2"));
    assert!(
        matches!(&output.effects[0], KernelEffect::AcceptedPlayerView { bytes, delivery } if bytes == &raw && delivery == "2")
    );
    let duplicate = kernel
        .ingest_server_frame(
            &server(
                2,
                4,
                server_envelope::Payload::PlayerView(protocol::PlayerViewPayload { view: raw }),
            )
            .encode_to_vec(),
        )
        .unwrap();
    assert!(duplicate.effects.is_empty());
}

#[test]
fn embedded_prompt_binds_foreign_parent_without_a_separate_request() {
    let mut kernel = connected();
    let mut view = view();
    view.client.as_mut().unwrap().decision = Some(payment_request(71));
    let parent = (1u64 << 62) + 31;
    view.decision_parent = Some(core::ClientCommandId { value: parent });
    let output = kernel.ingest_server_frame(&frame(2, &view)).unwrap();
    assert_eq!(output.model.decision.as_ref().unwrap().id, 71);
    assert_eq!(
        output.model.decision_parent.as_deref(),
        Some(parent.to_string().as_str())
    );
    let output = kernel
        .apply_intent(UiIntent::ChoosePayment {
            floating_assignments: Vec::new(),
            assist_player: None,
            assist_amount: None,
            phyrexian_life: 0,
            decision_id: 71,
            decision_revision: 4,
            choice: 6,
            payment_offer_ids: vec![],
            counter_payments: Vec::new(),
            prospective_sources: Vec::new(),
        })
        .unwrap();
    assert_eq!(command_id(&sent_envelope(&output)), Some(parent));
    assert_eq!(delivery_tests::delivery(&sent_envelope(&output)), Some(2));
    delivery_tests::rejects_zero_delivery(&sent_envelope(&output));
    view.decision_parent = Some(core::ClientCommandId { value: parent + 2 });
    kernel.ingest_server_frame(&frame(3, &view)).unwrap();
    let output = kernel
        .apply_intent(UiIntent::ChoosePayment {
            floating_assignments: Vec::new(),
            assist_player: None,
            assist_amount: None,
            phyrexian_life: 0,
            decision_id: 71,
            decision_revision: 4,
            choice: 6,
            payment_offer_ids: vec![],
            counter_payments: Vec::new(),
            prospective_sources: Vec::new(),
        })
        .unwrap();
    assert_eq!(command_id(&sent_envelope(&output)), Some(parent + 2));
    assert_eq!(delivery_tests::delivery(&sent_envelope(&output)), Some(3));
}

#[test]
fn invalid_scope_is_atomic_and_retryable() {
    let mut kernel = connected();
    let valid = view();
    kernel.ingest_server_frame(&frame(2, &valid)).unwrap();
    for mutation in 0..10 {
        let mut bad = valid.clone();
        match mutation {
            0 => bad.match_id.as_mut().unwrap().value = vec![8; 16],
            1 => bad.schema_version -= 1,
            2 => {
                bad.recipient
                    .as_mut()
                    .unwrap()
                    .header
                    .as_mut()
                    .unwrap()
                    .scope
                    .as_mut()
                    .unwrap()
                    .content = vec![8; 32];
            }
            3 => {
                bad.recipient
                    .as_mut()
                    .unwrap()
                    .header
                    .as_mut()
                    .unwrap()
                    .scope
                    .as_mut()
                    .unwrap()
                    .rules = vec![8; 32];
            }
            4 => bad.deck_context.as_mut().unwrap().format_policy_hash = vec![8; 32],
            5 => bad.decision_parent = Some(core::ClientCommandId { value: 9 }),
            6 => bad.client.as_mut().unwrap().decision = Some(payment_request(71)),
            7 => bad
                .recipient
                .as_mut()
                .unwrap()
                .families
                .pop()
                .map(drop)
                .unwrap(),
            8 => {
                bad.presentation.as_mut().unwrap().participants[0].player =
                    Some(core::PlayerId { value: 2 });
            }
            _ => bad.deck_context.as_mut().unwrap().decks[0]
                .definitions
                .push(1),
        }
        let before = kernel.checkpoint_json().unwrap();
        let model = kernel.model().clone();
        assert!(
            kernel.ingest_server_frame(&frame(3, &bad)).is_err(),
            "mutation {mutation}"
        );
        assert_eq!(kernel.checkpoint_json().unwrap(), before);
        assert_eq!(*kernel.model(), model);
    }
    kernel.ingest_server_frame(&frame(3, &valid)).unwrap();
}

#[test]
fn transport_is_pinned_through_restore_and_never_falls_back_per_position() {
    let mut kernel = connected();
    kernel.ingest_server_frame(&frame(2, &view())).unwrap();
    assert!(matches!(
        kernel.enable_player_view(),
        Err(crate::KernelError::InvalidStartState)
    ));
    assert!(matches!(
        kernel.ingest_server_frame(
            &server(
                3,
                4,
                server_envelope::Payload::MtgSnapshot(MagicSnapshotPayload {
                    snapshot: Some(snapshot(4, 4_000_001))
                })
            )
            .encode_to_vec()
        ),
        Err(crate::KernelError::ViewTransportMismatch)
    ));
    assert!(matches!(
        kernel.ingest_server_frame(
            &server(
                3,
                4,
                server_envelope::Payload::Decision(protocol::DecisionRequest {
                    parent_command_id: Some(core::ClientCommandId { value: 9 }),
                    deadline_unix_ms: None,
                    decision: Some(protocol::decision_request::Decision::Mtg(payment_request(
                        71
                    ))),
                })
            )
            .encode_to_vec()
        ),
        Err(crate::KernelError::ViewTransportMismatch)
    ));
    assert!(matches!(
        connected_kernel().ingest_server_frame(&frame(2, &view())),
        Err(crate::KernelError::ViewTransportMismatch)
    ));
    let json = kernel.checkpoint_json().unwrap();
    let restored = ClientKernel::restore(&MATCH_ID, &CONNECTION_ID, &json).unwrap();
    assert_eq!(restored.checkpoint_json().unwrap(), json);
    let downgrade = json.replace(
        "\"view_transport\":\"player_view\"",
        "\"view_transport\":\"legacy\"",
    );
    assert!(ClientKernel::restore(&MATCH_ID, &CONNECTION_ID, &downgrade).is_err());
}

#[test]
fn negotiated_frame_limit_and_event_fences_apply_to_player_view() {
    let mut kernel = connected();
    let mut view = view();
    view.client.as_mut().unwrap().projected_event = Some(core::EventSeq { value: 10 });
    kernel.ingest_server_frame(&frame(2, &view)).unwrap();
    view.client.as_mut().unwrap().projected_event = Some(core::EventSeq { value: 9 });
    assert!(matches!(
        kernel.ingest_server_frame(&frame(3, &view)),
        Err(crate::KernelError::StaleSnapshot)
    ));
    view.client.as_mut().unwrap().projected_event = Some(core::EventSeq { value: 10 });
    let mut kernel = connected_with_limit(1);
    assert!(matches!(
        kernel.ingest_server_frame(&frame(2, &view)),
        Err(crate::KernelError::NegotiatedSnapshotLimit)
    ));
}

#[test]
fn an_owned_command_waits_for_its_receipt_when_the_view_arrives_first() {
    let mut kernel = connected();
    let mut view = view();
    kernel.ingest_server_frame(&frame(2, &view)).unwrap();
    kernel
        .apply_intent(UiIntent::TakeAction {
            offer_id: 4_000_001,
            objects: vec![],
            player: None,
            blocks: vec![],
            bands: vec![],
            damage_assignments: vec![],
        })
        .unwrap();
    view.revision = Some(core::StateRevision { value: 5 });
    view.client = Some(client_state(5, 5_000_001));
    let advanced = kernel.ingest_server_frame(&frame(3, &view)).unwrap();
    assert_eq!(advanced.model.pending_commands, 1);
    let mut receipt = server(
        4,
        5,
        server_envelope::Payload::CommandCommitted(protocol::CommandCommitted {}),
    );
    receipt.command_id = Some(core::ClientCommandId { value: 1 });
    let output = kernel
        .ingest_server_frame(&receipt.encode_to_vec())
        .unwrap();
    assert_eq!(output.model.pending_commands, 0);
    assert_eq!(output.model.player_view_delivery.as_deref(), Some("3"));
    assert!(
        matches!(&output.effects[0], KernelEffect::CommandReceipt { command_id, revision: 5, rejection: None } if command_id == "1")
    );
}

#[test]
fn a_receipt_cannot_redraw_an_embedded_prompt_without_a_view() {
    let mut kernel = connected();
    let mut view = view();
    view.client.as_mut().unwrap().decision = Some(payment_request(71));
    view.decision_parent = Some(core::ClientCommandId { value: 9 });
    let original = kernel.ingest_server_frame(&frame(2, &view)).unwrap();
    let mut receipt = server(
        3,
        4,
        server_envelope::Payload::CommandCommitted(protocol::CommandCommitted {}),
    );
    receipt.command_id = Some(core::ClientCommandId { value: 9 });
    let output = kernel
        .ingest_server_frame(&receipt.encode_to_vec())
        .unwrap();
    assert_eq!(output.model.decision, original.model.decision);
    assert_eq!(output.model.decision_parent, original.model.decision_parent);
    assert!(output.effects.contains(&KernelEffect::InvalidatePlayerView));
    assert!(output.model.player_view_delivery.is_none());
    assert!(
        kernel
            .apply_intent(UiIntent::CancelDecision {
                decision_id: 71,
                decision_revision: 4
            })
            .is_err()
    );
    view.client.as_mut().unwrap().decision = None;
    view.decision_parent = None;
    let output = kernel.ingest_server_frame(&frame(4, &view)).unwrap();
    assert!(output.model.decision.is_none());
    assert!(output.model.decision_parent.is_none());
}
