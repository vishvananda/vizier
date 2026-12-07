use super::*;

#[test]
fn trigger_order_request_renders_options_and_sends_opaque_permutation() {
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
    kernel
        .apply_intent(UiIntent::TakeAction {
            offer_id: 4_000_001,
            objects: vec![],
            player: None,
            blocks: vec![],
            bands: vec![],
            damage_assignments: vec![],
        })
        .expect("parent command");
    let request = mtg::TypedDecision {
        decision: Some(core::DecisionId { value: 87 }),
        decision_revision: 4,
        subject: Some(core::PlayerId { value: 1 }),
        authority: Some(core::PlayerId { value: 1 }),
        cancelable: false,
        prompt: "Order triggers from bottom to top".to_owned(),
        request: Some(mtg::typed_decision::Request::TriggerOrder(
            mtg::TriggerOrderRequest {
                candidates: (1..=2)
                    .map(|option_id| mtg::TriggerOrderCandidate {
                        option_id,
                        source: None,
                        ability: (option_id == 1).then_some(mtg::AbilityDefinitionId { value: 1 }),
                        rules_text: vec![],
                        rules_text_complete: false,
                    })
                    .collect(),
            },
        )),
    };
    kernel
        .ingest_server_frame(
            &server(
                3,
                4,
                server_envelope::Payload::Decision(protocol::DecisionRequest {
                    parent_command_id: Some(core::ClientCommandId { value: 1 }),
                    deadline_unix_ms: None,
                    decision: Some(protocol::decision_request::Decision::Mtg(request)),
                }),
            )
            .encode_to_vec(),
        )
        .expect("ordering request");
    let decision = kernel.model().decision.as_ref().expect("decision");
    assert!(!decision.cancelable);
    assert_eq!(
        decision
            .trigger_order
            .iter()
            .map(|candidate| (candidate.option_id, candidate.ability))
            .collect::<Vec<_>>(),
        [(1, Some(1)), (2, None)]
    );
    let output = kernel
        .apply_intent(UiIntent::ChooseTriggerOrder {
            decision_id: 87,
            decision_revision: 4,
            order: vec![2, 1],
        })
        .expect("answer");
    let KernelEffect::Send { bytes } = &output.effects[0] else {
        panic!("send");
    };
    let envelope = vizier_protocol::decode_client_frame(bytes)
        .expect("frame")
        .into_inner();
    let client_envelope::Payload::Decision(decision) = envelope.payload.expect("payload") else {
        panic!("decision");
    };
    let client_decision::Answer::MtgTriggerOrder(answer) = decision.answer.expect("answer") else {
        panic!("trigger order");
    };
    assert_eq!(answer.decision.expect("id").value, 87);
    assert_eq!(answer.decision_revision, 4);
    assert_eq!(answer.order, [2, 1]);
}
