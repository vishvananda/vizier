use super::*;

#[test]
fn text_word_choice_renders_domain_and_encodes_answer() {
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
                        text_word_request(),
                    )),
                }),
            )
            .encode_to_vec(),
        )
        .expect("text-word request");
    let rendered = kernel.model().decision.as_ref().expect("decision");
    let text_word = rendered.text_word.as_ref().expect("text-word body");
    assert_eq!(text_word.target, 41);
    assert_eq!(text_word.domain, mtg::TextWordDomain::Color as i32);
    assert_eq!(text_word.colors, [1, 2, 3, 4, 5]);

    let output = kernel
        .apply_intent(UiIntent::ChooseTextWordSubstitution {
            decision_id: 87,
            decision_revision: 4,
            domain: mtg::TextWordDomain::Color as i32,
            from: mtg::Color::Red as i32,
            to: mtg::Color::Green as i32,
        })
        .expect("text-word response");
    let KernelEffect::Send { bytes } = &output.effects[0] else {
        panic!("send effect")
    };
    let envelope = vizier_protocol::decode_client_frame(bytes)
        .expect("decision frame")
        .into_inner();
    let client_envelope::Payload::Decision(decision) = envelope.payload.expect("payload") else {
        panic!("decision")
    };
    let client_decision::Answer::MtgTextWordSubstitution(answer) = decision.answer.expect("answer")
    else {
        panic!("text-word answer")
    };
    assert_eq!(answer.decision.as_ref().map(|id| id.value), Some(87));
    assert_eq!(answer.decision_revision, 4);
    assert!(matches!(
        answer.substitution.and_then(|value| value.kind),
        Some(mtg::text_word_substitution::Kind::Color(value))
            if value.from == mtg::Color::Red as i32 && value.to == mtg::Color::Green as i32
    ));
}

fn text_word_request() -> mtg::TypedDecision {
    mtg::TypedDecision {
        decision_revision: 4,
        subject: Some(core::PlayerId { value: 2 }),
        authority: Some(core::PlayerId { value: 1 }),
        cancelable: false,
        prompt: "Choose two different words".to_owned(),
        decision: Some(core::DecisionId { value: 87 }),
        request: Some(mtg::typed_decision::Request::TextWordSubstitution(
            mtg::TextWordSubstitutionRequest {
                target: Some(core::ViewHandle { value: 41 }),
                domain: mtg::TextWordDomain::Color as i32,
                basic_land_type_options: Vec::new(),
                color_options: vec![
                    mtg::Color::White as i32,
                    mtg::Color::Blue as i32,
                    mtg::Color::Black as i32,
                    mtg::Color::Red as i32,
                    mtg::Color::Green as i32,
                ],
            },
        )),
    }
}
