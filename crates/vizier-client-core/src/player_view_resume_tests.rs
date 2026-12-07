//! Append-only snapshot resume never aliases an old issued view receipt.
use super::*;

fn welcome(sequence: u64) -> protocol::ServerEnvelope {
    server(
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
}

fn resume(kernel: &mut ClientKernel) {
    let _ = kernel.transport_closed();
    kernel
        .apply_intent(UiIntent::Resume {
            resume_token: "09".repeat(32),
        })
        .unwrap();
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

fn result(sequence: u64, mode: protocol::ResumeMode) -> Vec<u8> {
    server(
        sequence,
        4,
        server_envelope::Payload::Resume(protocol::ResumeResult {
            mode: mode as i32,
            rotated_resume_token: vec![8; 32],
            rejection_code: None,
        }),
    )
    .encode_to_vec()
}

#[test]
fn snapshot_resume_advances_to_the_issued_high_water_without_rebinding_pending_input() {
    let mut kernel = connected();
    let old = frame(2, &view());
    kernel.ingest_server_frame(&old).unwrap();
    let original = sent_envelope(&kernel.apply_intent(action()).unwrap());
    resume(&mut kernel);
    let output = kernel
        .ingest_server_frame(&welcome(10).encode_to_vec())
        .unwrap();
    assert_eq!(output.model.connection, ConnectionStatus::Reconnecting);
    assert!(output.model.player_view_delivery.is_none());
    assert!(!output.effects.iter().any(|effect| matches!(
        effect,
        KernelEffect::Reconnect | KernelEffect::AcceptedPlayerView { .. }
    )));
    assert!(kernel.apply_intent(action()).is_err());
    let output = kernel
        .ingest_server_frame(&result(11, protocol::ResumeMode::Snapshot))
        .unwrap();
    let retry = output
        .effects
        .iter()
        .find_map(|effect| match effect {
            KernelEffect::Send { bytes } => {
                Some(protocol::ClientEnvelope::decode(bytes.as_slice()).unwrap())
            }
            _ => None,
        })
        .unwrap();
    assert_eq!(retry.payload, original.payload);
    assert_ne!(retry.client_message_seq, original.client_message_seq);
    assert_eq!(delivery_tests::delivery(&retry), Some(2));
    assert!(
        kernel.apply_intent(action()).is_err(),
        "resume control does not issue a view"
    );
    let mut fresh = view();
    fresh.projection_epoch = 2;
    kernel.ingest_server_frame(&frame(12, &fresh)).unwrap();
    assert_eq!(kernel.model().player_view_delivery.as_deref(), Some("12"));
    assert_eq!(kernel.model().projection_epoch, 2);
    assert!(kernel.ingest_server_frame(&old).unwrap().effects.is_empty());
    assert_eq!(kernel.model().player_view_delivery.as_deref(), Some("12"));
    assert!(
        kernel.ingest_server_frame(&frame(3, &view())).is_err(),
        "skipped old root cannot resurrect admission"
    );
}

#[test]
fn a_gap_is_not_permission_to_change_the_pinned_session() {
    let mut kernel = connected();
    kernel.ingest_server_frame(&frame(2, &view())).unwrap();
    resume(&mut kernel);
    let saved = kernel.checkpoint_json().unwrap();
    for kind in 0..4 {
        let mut wrong = welcome(10);
        let Some(server_envelope::Payload::Welcome(value)) = wrong.payload.as_mut() else {
            panic!("welcome")
        };
        match kind {
            0 => value.actor.as_mut().unwrap().value = 18,
            1 => {
                value
                    .content
                    .as_mut()
                    .unwrap()
                    .cardpack_hash
                    .as_mut()
                    .unwrap()
                    .value[0] ^= 1;
            }
            2 => value.capabilities = vec![1, 2],
            _ => value.limits.as_mut().unwrap().maximum_pending_inputs += 1,
        }
        assert!(kernel.ingest_server_frame(&wrong.encode_to_vec()).is_err());
        assert_eq!(kernel.checkpoint_json().unwrap(), saved);
    }
    kernel
        .ingest_server_frame(&welcome(10).encode_to_vec())
        .unwrap();
    let before = kernel.checkpoint_json().unwrap();
    assert!(
        kernel
            .ingest_server_frame(&result(11, protocol::ResumeMode::MatchEnded))
            .is_err()
    );
    assert_eq!(kernel.checkpoint_json().unwrap(), before);
    kernel
        .ingest_server_frame(&result(11, protocol::ResumeMode::Snapshot))
        .unwrap();
}

#[test]
fn ordinary_gaps_and_new_connections_still_cannot_jump() {
    let mut active = connected();
    active.ingest_server_frame(&frame(2, &view())).unwrap();
    assert!(
        active
            .ingest_server_frame(&frame(10, &view()))
            .unwrap()
            .effects
            .contains(&KernelEffect::Reconnect)
    );
    assert!(active.model().player_view_delivery.is_none());
    let mut connecting = ClientKernel::new(&MATCH_ID, &CONNECTION_ID).unwrap();
    connecting.enable_player_view().unwrap();
    connecting.start().unwrap();
    assert!(
        connecting
            .ingest_server_frame(&welcome(10).encode_to_vec())
            .unwrap()
            .effects
            .contains(&KernelEffect::Reconnect)
    );
    let mut legacy = connected_kernel();
    resume(&mut legacy);
    let mut legacy_welcome = welcome(10);
    let Some(server_envelope::Payload::Welcome(value)) = legacy_welcome.payload.as_mut() else {
        panic!("welcome")
    };
    value.capabilities = vec![1, 2];
    assert!(
        legacy
            .ingest_server_frame(&legacy_welcome.encode_to_vec())
            .unwrap()
            .effects
            .contains(&KernelEffect::Reconnect)
    );
}

#[test]
fn snapshot_resume_keeps_exact_u64_cursors_after_reload() {
    let mut kernel = connected();
    kernel.ingest_server_frame(&frame(2, &view())).unwrap();
    resume(&mut kernel);
    let mut restored = ClientKernel::restore(
        &MATCH_ID,
        &CONNECTION_ID,
        &kernel.checkpoint_json().unwrap(),
    )
    .unwrap();
    let high = (1_u64 << 62) + 31;
    restored
        .ingest_server_frame(&welcome(high).encode_to_vec())
        .unwrap();
    restored
        .ingest_server_frame(&result(high + 1, protocol::ResumeMode::Snapshot))
        .unwrap();
    let output = restored
        .ingest_server_frame(&frame(high + 2, &view()))
        .unwrap();
    assert_eq!(
        output.model.player_view_delivery,
        Some((high + 2).to_string())
    );
    let rejected = welcome(u64::MAX).encode_to_vec();
    resume(&mut restored);
    assert!(
        restored
            .ingest_server_frame(&rejected)
            .unwrap()
            .effects
            .contains(&KernelEffect::Reconnect)
    );
}
