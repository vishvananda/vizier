#[test]
fn an_advanced_snapshot_finishes_a_command_answered_by_another_viewer() {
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
        .expect("action snapshot");
    kernel
        .apply_intent(UiIntent::TakeAction {
            offer_id: 4_000_001,
            objects: Vec::new(),
            player: None,
            blocks: Vec::new(),
            bands: Vec::new(),
            damage_assignments: Vec::new(),
        })
        .expect("command awaiting another viewer");

    kernel
        .ingest_server_frame(
            &server(
                3,
                4,
                server_envelope::Payload::MtgSnapshot(MagicSnapshotPayload {
                    snapshot: Some(snapshot(4, 4_000_001)),
                }),
            )
            .encode_to_vec(),
        )
        .expect("decision projected only to the other viewer");
    assert_eq!(kernel.model().pending_commands, 1);

    kernel
        .ingest_server_frame(
            &server(
                4,
                5,
                server_envelope::Payload::MtgSnapshot(MagicSnapshotPayload {
                    snapshot: Some(snapshot(5, 5_000_001)),
                }),
            )
            .encode_to_vec(),
        )
        .expect("other viewer completed the command");
    assert_eq!(kernel.model().pending_commands, 0);
}

#[test]
fn a_chained_snapshot_waits_for_the_next_decision_parent() {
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
                        grouped_target_request(),
                    )),
                }),
            )
            .encode_to_vec(),
        )
        .expect("target decision");
    kernel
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

    let mut projected = snapshot(4, 4_000_001);
    projected.client.as_mut().expect("client state").decision = Some(payment_request(72));
    kernel
        .ingest_server_frame(
            &server(
                4,
                4,
                server_envelope::Payload::MtgSnapshot(MagicSnapshotPayload {
                    snapshot: Some(projected),
                }),
            )
            .encode_to_vec(),
        )
        .expect("chained snapshot");
    assert!(
        kernel.model().decision.is_none(),
        "the snapshot must not expose an answer before its parent envelope"
    );

    kernel
        .ingest_server_frame(
            &server(
                5,
                4,
                server_envelope::Payload::Decision(protocol::DecisionRequest {
                    parent_command_id: Some(core::ClientCommandId { value: 1 }),
                    deadline_unix_ms: None,
                    decision: Some(protocol::decision_request::Decision::Mtg(payment_request(
                        72,
                    ))),
                }),
            )
            .encode_to_vec(),
        )
        .expect("payment decision");
    assert!(
        kernel
            .model()
            .decision
            .as_ref()
            .is_some_and(|decision| { decision.id == 72 && decision.payment.is_some() })
    );
    let output = kernel
        .apply_intent(UiIntent::ChoosePayment {
            floating_assignments: Vec::new(),
            assist_player: None,
            assist_amount: None,
            phyrexian_life: 0,
            decision_id: 72,
            decision_revision: 4,
            choice: mtg::PaymentChoiceKind::Pay as i32,
            payment_offer_ids: vec![19, 19, 20],
            counter_payments: Vec::new(),
            prospective_sources: Vec::new(),
        })
        .expect("payment response");
    let KernelEffect::Send { bytes } = &output.effects[0] else {
        panic!("payment frame")
    };
    let envelope = vizier_protocol::decode_client_frame(bytes)
        .expect("payment frame")
        .into_inner();
    let client_envelope::Payload::Decision(decision) = envelope.payload.expect("payload") else {
        panic!("decision")
    };
    let client_decision::Answer::MtgPayment(payment) = decision.answer.expect("answer") else {
        panic!("payment answer")
    };
    assert_eq!(payment.choice, mtg::PaymentChoiceKind::Pay as i32);
    assert_eq!(
        payment
            .payment_offer_ids
            .iter()
            .map(|offer| offer.value)
            .collect::<Vec<_>>(),
        [19, 19, 20]
    );
}

#[test]
fn an_initial_payment_snapshot_waits_for_its_decision_parent() {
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
        .expect("action snapshot");
    let mut projected = snapshot(4, 4_000_001);
    projected.client.as_mut().expect("client state").decision = Some(payment_request(72));
    kernel
        .ingest_server_frame(
            &server(
                3,
                4,
                server_envelope::Payload::MtgSnapshot(MagicSnapshotPayload {
                    snapshot: Some(projected),
                }),
            )
            .encode_to_vec(),
        )
        .expect("payment snapshot");
    assert!(
        kernel.model().decision.is_none(),
        "the payment must stay inert until its parent envelope arrives"
    );

    kernel
        .ingest_server_frame(
            &server(
                4,
                4,
                server_envelope::Payload::Decision(protocol::DecisionRequest {
                    parent_command_id: Some(core::ClientCommandId { value: u64::MAX }),
                    deadline_unix_ms: None,
                    decision: Some(protocol::decision_request::Decision::Mtg(payment_request(
                        72,
                    ))),
                }),
            )
            .encode_to_vec(),
        )
        .expect("payment decision");
    assert!(
        kernel
            .model()
            .decision
            .as_ref()
            .is_some_and(|decision| { decision.id == 72 && decision.payment.is_some() })
    );
    let checkpoint = kernel
        .checkpoint_json()
        .expect("policy decision checkpoint");
    let state = serde_json::from_str::<serde_json::Value>(&checkpoint).expect("checkpoint JSON");
    assert_eq!(state["next_command_id"], 1);
    assert_eq!(state["pending_commands"][0], u64::MAX);
    ClientKernel::restore(&MATCH_ID, &CONNECTION_ID, &checkpoint)
        .expect("restore a pending server policy decision");
}
