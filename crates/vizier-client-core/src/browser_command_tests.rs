#[test]
fn browser_restore_recovers_from_a_legacy_command_identity_collision() {
    let mut original = connected_kernel();
    original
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
    original
        .apply_intent(UiIntent::TakeAction {
            offer_id: 4_000_001,
            objects: Vec::new(),
            player: None,
            blocks: Vec::new(),
            bands: Vec::new(),
            damage_assignments: Vec::new(),
        })
        .expect("legacy command");
    let checkpoint = original.checkpoint_json().expect("checkpoint");
    let nonce = [3_u8; 8];
    let mut restored =
        ClientKernel::restore_browser(&MATCH_ID, &CONNECTION_ID, &checkpoint, &nonce)
            .expect("browser restore");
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
    restored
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
    restored
        .ingest_server_frame(
            &server(
                5,
                4,
                server_envelope::Payload::MtgSnapshot(MagicSnapshotPayload {
                    snapshot: Some(snapshot(4, 4_000_001)),
                }),
            )
            .encode_to_vec(),
        )
        .expect("resumed snapshot");
    let mut rejected = server(
        6,
        4,
        server_envelope::Payload::CommandRejected(protocol::CommandRejected {
            code: "command_id_payload_mismatch".to_owned(),
            ..protocol::CommandRejected::default()
        }),
    );
    rejected.command_id = Some(core::ClientCommandId { value: 1 });
    let recovered = restored
        .ingest_server_frame(&rejected.encode_to_vec())
        .expect("collision rejection");
    assert!(recovered.effects.iter().any(|effect| matches!(
        effect,
        KernelEffect::CommandReceipt { command_id, revision: 4, rejection: Some(code) }
            if command_id == "1" && code == "command_id_payload_mismatch"
    )));
    assert_eq!(
        recovered.model.error.as_deref(),
        Some("action_identity_recovered_retry")
    );

    let retried = restored
        .apply_intent(UiIntent::TakeAction {
            offer_id: 4_000_001,
            objects: Vec::new(),
            player: None,
            blocks: Vec::new(),
            bands: Vec::new(),
            damage_assignments: Vec::new(),
        })
        .expect("retry after recovery");
    assert_eq!(
        command_id(&sent_envelope(&retried)),
        Some(u64::from_le_bytes(nonce) | (1 << 62))
    );
}

#[test]
fn fresh_browser_kernel_starts_in_its_nonce_namespace() {
    let nonce = [5_u8; 8];
    let mut kernel = ClientKernel::new_browser(&MATCH_ID, &CONNECTION_ID, &nonce).expect("kernel");
    kernel.start().expect("start");
    kernel
        .ingest_server_frame(
            &server(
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
            )
            .encode_to_vec(),
        )
        .expect("welcome");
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
    let output = kernel
        .apply_intent(UiIntent::TakeAction {
            offer_id: 4_000_001,
            objects: Vec::new(),
            player: None,
            blocks: Vec::new(),
            bands: Vec::new(),
            damage_assignments: Vec::new(),
        })
        .expect("command");
    assert_eq!(
        command_id(&sent_envelope(&output)),
        Some(u64::from_le_bytes(nonce) | (1 << 62))
    );
    let expected = (u64::from_le_bytes(nonce) | (1 << 62)).to_string();
    assert!(output.effects.iter().any(|effect| matches!(
        effect, KernelEffect::CommandSubmitted { command_id } if command_id == &expected
    )));
    let json = serde_json::to_value(&output).expect("effect JSON");
    assert_eq!(json["effects"][1]["command_id"], expected);
}
