use super::*;
use crate::KernelOutput;

pub(super) fn delivery(envelope: &protocol::ClientEnvelope) -> Option<u64> {
    match envelope.payload.as_ref().unwrap() {
        client_envelope::Payload::Command(command) => command.player_view_delivery,
        client_envelope::Payload::Decision(decision) => decision.player_view_delivery,
        _ => panic!("action payload"),
    }
}

pub(super) fn rejects_zero_delivery(envelope: &protocol::ClientEnvelope) {
    let mut invalid = envelope.clone();
    match invalid.payload.as_mut().unwrap() {
        client_envelope::Payload::Command(command) => command.player_view_delivery = Some(0),
        client_envelope::Payload::Decision(decision) => decision.player_view_delivery = Some(0),
        _ => panic!("action payload"),
    }
    assert_eq!(
        vizier_protocol::decode_client_frame(&invalid.encode_to_vec())
            .unwrap_err()
            .code(),
        "invalid_sequence"
    );
}

fn action() -> UiIntent {
    UiIntent::TakeAction {
        offer_id: 4_000_001,
        objects: vec![],
        player: None,
        blocks: vec![],
        bands: vec![],
        damage_assignments: vec![],
    }
}

fn resume(kernel: &mut ClientKernel, sequence: u64) -> KernelOutput {
    kernel
        .apply_intent(UiIntent::Resume {
            resume_token: "09".repeat(32),
        })
        .unwrap();
    kernel
        .ingest_server_frame(
            &server(
                sequence,
                4,
                server_envelope::Payload::Welcome(ServerWelcome {
                    selected: Some(version()),
                    content: Some(content()),
                    capabilities: vec![1, 3],
                    resume_token: vec![8; 32],
                    limits: Some(limits()),
                    actor: Some(core::ActorId { value: 17 }),
                }),
            )
            .encode_to_vec(),
        )
        .unwrap();
    kernel
        .ingest_server_frame(
            &server(
                sequence + 1,
                4,
                server_envelope::Payload::Resume(protocol::ResumeResult {
                    mode: protocol::ResumeMode::Snapshot as i32,
                    rotated_resume_token: vec![8; 32],
                    rejection_code: None,
                }),
            )
            .encode_to_vec(),
        )
        .unwrap()
}

fn sends(output: &KernelOutput) -> Vec<protocol::ClientEnvelope> {
    output
        .effects
        .iter()
        .filter_map(|effect| match effect {
            KernelEffect::Send { bytes } => {
                Some(protocol::ClientEnvelope::decode(bytes.as_slice()).unwrap())
            }
            _ => None,
        })
        .collect()
}

#[test]
fn commands_echo_the_delivery_even_when_public_view_bytes_repeat() {
    let mut kernel = connected();
    let view = view();
    kernel.ingest_server_frame(&frame(2, &view)).unwrap();
    let first = sent_envelope(&kernel.apply_intent(action()).unwrap());
    assert_eq!(delivery(&first), Some(2));
    rejects_zero_delivery(&first);
    kernel.ingest_server_frame(&frame(3, &view)).unwrap();
    let second = sent_envelope(&kernel.apply_intent(action()).unwrap());
    assert_eq!(delivery(&second), Some(3));
    // Retry changes the client frame sequence, not the serialized action scope.
    let _ = kernel.transport_closed();
    let output = resume(&mut kernel, 4);
    let messages = sends(&output);
    assert_eq!(messages.len(), 2);
    for (message, original) in messages.iter().zip([first, second]) {
        assert_eq!(message.payload, original.payload);
        assert_ne!(message.client_message_seq, original.client_message_seq);
    }
}

#[test]
fn reload_preserves_retry_scope_but_cannot_issue_fresh_actions() {
    let mut kernel = connected();
    let sequence = (1u64 << 62) + 31;
    let mut saved: serde_json::Value =
        serde_json::from_str(&kernel.checkpoint_json().unwrap()).unwrap();
    saved["last_server_sequence"] = (sequence - 3).into();
    kernel = ClientKernel::restore(&MATCH_ID, &CONNECTION_ID, &saved.to_string()).unwrap();
    resume(&mut kernel, sequence - 2);
    kernel
        .ingest_server_frame(&frame(sequence, &view()))
        .unwrap();
    assert_eq!(
        kernel.model().player_view_delivery,
        Some(sequence.to_string())
    );
    let original = sent_envelope(&kernel.apply_intent(action()).unwrap());
    let checkpoint = kernel.checkpoint_json().unwrap();
    let mut restored = ClientKernel::restore(&MATCH_ID, &CONNECTION_ID, &checkpoint).unwrap();
    assert!(restored.model().player_view_delivery.is_none());
    assert!(restored.apply_intent(action()).is_err());
    let messages = sends(&resume(&mut restored, sequence + 1));
    assert_eq!(messages.len(), 1);
    assert_eq!(messages[0].payload, original.payload);
    assert_eq!(delivery(&messages[0]), Some(sequence));
}

#[test]
fn gaps_and_disconnects_expire_delivery_without_rebinding_saved_requests() {
    let mut kernel = connected();
    kernel.ingest_server_frame(&frame(2, &view())).unwrap();
    kernel.apply_intent(action()).unwrap();
    let output = kernel.ingest_server_frame(&frame(4, &view())).unwrap();
    assert!(output.model.player_view_delivery.is_none());
    assert!(kernel.apply_intent(action()).is_err());
    resume(&mut kernel, 3);
    kernel.ingest_server_frame(&frame(5, &view())).unwrap();
    assert_eq!(kernel.model().player_view_delivery.as_deref(), Some("5"));
    let output = kernel.transport_closed();
    assert!(output.model.player_view_delivery.is_none());
    let before = kernel.checkpoint_json().unwrap();
    assert!(kernel.apply_intent(action()).is_err());
    assert_eq!(kernel.checkpoint_json().unwrap(), before);
    let messages = sends(&resume(&mut kernel, 6));
    assert_eq!(messages.len(), 1);
    assert_eq!(delivery(&messages[0]), Some(2));
}

#[test]
fn legacy_commands_have_no_view_delivery() {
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
        .unwrap();
    assert_eq!(
        delivery(&sent_envelope(&kernel.apply_intent(action()).unwrap())),
        None
    );
}

#[test]
fn restore_rejects_a_modern_pending_request_without_its_original_delivery() {
    let mut kernel = connected();
    kernel.ingest_server_frame(&frame(2, &view())).unwrap();
    let output = kernel.apply_intent(action()).unwrap();
    let mut original = sent_envelope(&output);
    let Some(client_envelope::Payload::Command(command)) = original.payload.as_mut() else {
        panic!("command")
    };
    command.player_view_delivery = None;
    let bytes = command.encode_to_vec();
    let mut checkpoint: serde_json::Value =
        serde_json::from_str(&kernel.checkpoint_json().unwrap()).unwrap();
    let request = checkpoint["pending_requests"]
        .as_object_mut()
        .unwrap()
        .values_mut()
        .next()
        .unwrap();
    request["bytes"] = serde_json::to_value(bytes).unwrap();
    assert!(matches!(
        ClientKernel::restore(&MATCH_ID, &CONNECTION_ID, &checkpoint.to_string()),
        Err(crate::KernelError::InvalidSessionCheckpoint)
    ));
}
