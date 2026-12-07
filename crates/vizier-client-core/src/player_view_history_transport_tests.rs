//! Opaque presentation/transport tests, not primitive or executable-root admission.
use super::*;

fn history(view: &recipient::PlayerView, delivery: u64) -> recipient::HistoryViewDelivery {
    let scope = view
        .recipient
        .as_ref()
        .unwrap()
        .header
        .as_ref()
        .unwrap()
        .scope
        .clone();
    let decision =
        view.client
            .as_ref()
            .unwrap()
            .decision
            .as_ref()
            .map(|d| recipient::HistoryViewDecision {
                id: d.decision.as_ref().unwrap().value,
                revision: d.decision_revision,
                subject: d.subject.as_ref().unwrap().value,
                authority: d.authority.as_ref().unwrap().value,
            });
    recipient::HistoryViewDelivery {
        schema_version: vizier_protocol::PLAYER_VIEW_HISTORY_CODEC_VERSION,
        boundary: Some(recipient::HistoryViewBoundary {
            scope: scope.clone(),
            projection_epoch: view.projection_epoch,
            delivery,
            revision: view.revision.as_ref().unwrap().value,
            projected_event: view
                .client
                .as_ref()
                .unwrap()
                .projected_event
                .as_ref()
                .unwrap()
                .value,
            decision,
            decision_parent: view.decision_parent.as_ref().map(|id| id.value),
        }),
        rebind: Some(recipient::HistoryGraphRebind {
            position: Some(recipient::Cursor {
                scope,
                head: Some(recipient::Position {
                    sequence: 0,
                    digest: vec![0; 32],
                }),
                last: None,
            }),
            projection_epoch: view.projection_epoch,
            flow: 1,
            turns: vec![recipient::HistoryAnchorMapping {
                graph: 1,
                stream: 1,
            }],
            snapshots: vec![],
        }),
        // Opaque dummy evidence, like these fixtures' dummy graph families.
        bootstrap: Some(vec![1]),
        committed: vec![],
        pending: None,
        summary: recipient::HistoryViewSummary::Explicit as i32,
        ..recipient::HistoryViewDelivery::default()
    }
}

#[test]
fn history_is_forwarded_unchanged_under_the_actual_frame_delivery() {
    let mut kernel = connected();
    let mut view = view();
    view.history = Some(history(&view, 2).encode_to_vec());
    assert!(vizier_protocol::decode_player_view_client(&view.encode_to_vec()).is_err());
    let output = kernel.ingest_server_frame(&frame(2, &view)).unwrap();
    assert!(
        matches!(&output.effects[0], KernelEffect::AcceptedPlayerView { bytes, delivery } if bytes == &view.encode_to_vec() && delivery == "2")
    );
    let before = kernel.checkpoint_json().unwrap();
    assert!(kernel.ingest_server_frame(&frame(3, &view)).is_err());
    assert_eq!(kernel.checkpoint_json().unwrap(), before);
    view.history = Some(history(&view, 3).encode_to_vec());
    kernel.ingest_server_frame(&frame(3, &view)).unwrap();
}

#[test]
fn all_history_scope_fields_and_canonical_encoding_are_checked_before_render() {
    let mut kernel = connected();
    let mut view = view();
    view.client.as_mut().unwrap().decision = Some(payment_request(71));
    view.decision_parent = Some(core::ClientCommandId { value: 99 });
    let valid = history(&view, 2);
    for mutation in 0..17 {
        let mut bad = valid.clone();
        let boundary = bad.boundary.as_mut().unwrap();
        match mutation {
            0 => boundary.delivery += 1,
            1 => boundary.projection_epoch += 1,
            2 => boundary.revision += 1,
            3 => boundary.projected_event += 1,
            4 => boundary.scope.as_mut().unwrap().recipient = 2,
            5 => boundary.scope.as_mut().unwrap().session[0] ^= 1,
            6 => boundary.scope.as_mut().unwrap().rules[0] ^= 1,
            7 => boundary.scope.as_mut().unwrap().content[0] ^= 1,
            8 => boundary.decision_parent = Some(98),
            9 => boundary.decision.as_mut().unwrap().id += 1,
            10 => boundary.decision.as_mut().unwrap().revision += 1,
            11 => boundary.decision.as_mut().unwrap().subject += 1,
            12 => boundary.decision.as_mut().unwrap().authority += 1,
            13 => bad.rebind.as_mut().unwrap().projection_epoch += 1,
            14 => bad
                .rebind
                .as_mut()
                .unwrap()
                .turns
                .push(recipient::HistoryAnchorMapping {
                    graph: 2,
                    stream: 1,
                }),
            15 => bad.schema_version += 1,
            _ => bad.summary = 0,
        }
        view.history = Some(bad.encode_to_vec());
        let before = kernel.checkpoint_json().unwrap();
        assert!(
            kernel.ingest_server_frame(&frame(2, &view)).is_err(),
            "mutation {mutation}"
        );
        assert_eq!(kernel.checkpoint_json().unwrap(), before);
    }
    let mut unknown = valid.encode_to_vec();
    unknown.extend_from_slice(&[0xa0, 0x06, 0x01]);
    view.history = Some(unknown);
    assert!(kernel.ingest_server_frame(&frame(2, &view)).is_err());
    view.history = Some(valid.encode_to_vec());
    kernel.ingest_server_frame(&frame(2, &view)).unwrap();
}
