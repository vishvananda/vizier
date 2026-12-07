use super::*;
use serde_json::{Value, json};

fn text_view() -> recipient::PlayerView {
    let mut view = view();
    let client = view.client.as_mut().unwrap();
    client.stack.push(mtg::VisibleStackObject {
        handle: Some(core::ViewHandle { value: 22 }),
        definition: Some(mtg::CardDefinitionId { value: 1 }),
        owner: Some(core::PlayerId { value: 1 }),
        controller: Some(core::PlayerId { value: 1 }),
        lineage: 19,
        ..mtg::VisibleStackObject::default()
    });
    client.priority.as_mut().unwrap().stack_size = 1;
    client.decision = Some(mtg::TypedDecision {
        decision_revision: 4,
        subject: Some(core::PlayerId { value: 1 }),
        authority: Some(core::PlayerId { value: 1 }),
        decision: Some(core::DecisionId { value: 71 }),
        prompt: "Order triggers".into(),
        request: Some(mtg::typed_decision::Request::TriggerOrder(
            mtg::TriggerOrderRequest {
                candidates: [1, 2]
                    .map(|option_id| mtg::TriggerOrderCandidate {
                        option_id,
                        ability: Some(mtg::AbilityDefinitionId { value: 8 }),
                        ..mtg::TriggerOrderCandidate::default()
                    })
                    .to_vec(),
            },
        )),
        ..mtg::TypedDecision::default()
    });
    view.decision_parent = Some(core::ClientCommandId { value: 9 });
    view.text_recipes = vec![recipient::VisibleTextRecipe {
        object: Some(core::ViewHandle { value: 22 }),
        text: Some(recipient::TextRecipeBody::default()),
    }];
    view.trigger_text_recipes = vec![recipient::TriggerTextRecipe {
        candidate_id: 1,
        text: Some(recipient::TextRecipeBody::default()),
    }];
    view
}
fn text() -> Value {
    let blocks = json!([{ "tokens": [{ "kind": "text", "text": "Draw a card." }],
        "provenance": "printed", "ability": 8 }]);
    json!({ "schema_version": 1, "root_epoch": "18446744073709551615",
        "match_id": "07".repeat(16), "viewer": 1, "revision": "4", "projected_event": "3",
        "projection_epoch": "1", "cardpack_hash": "03".repeat(32),
        "objects": [{ "handle": "22", "rules_text": blocks, "rules_text_complete": true }],
        "triggers": [{ "option_id": 1, "rules_text": blocks, "rules_text_complete": true }] })
}
fn apply(
    kernel: &mut ClientKernel,
    delivery: &str,
    text: &Value,
) -> Result<crate::KernelOutput, crate::KernelError> {
    kernel.apply_player_view_text(
        delivery,
        "18446744073709551615",
        &serde_json::to_vec(text).unwrap(),
    )
}

#[test]
fn text_updates_the_one_model_without_protocol_or_action_changes() {
    let mut kernel = connected();
    kernel.ingest_server_frame(&frame(2, &text_view())).unwrap();
    let checkpoint = kernel.checkpoint_json().unwrap();
    let before = kernel.model().clone();
    let output = apply(&mut kernel, "2", &text()).unwrap();
    assert_eq!(output.effects, vec![KernelEffect::Render]);
    assert_eq!(kernel.checkpoint_json().unwrap(), checkpoint);
    assert!(output.model.stack[0].rules_text_complete);
    assert!(output.model.decision.as_ref().unwrap().trigger_order[0].rules_text_complete);
    assert_eq!(
        output.model.stack[0].rules_text[0].tokens[0].text,
        "Draw a card."
    );
    assert_eq!(output.model.actions, before.actions);
    assert_eq!(output.model.pending_commands, before.pending_commands);
    assert_eq!(output.model.decision_parent, before.decision_parent);
    assert_eq!(output.model.revision, before.revision);
    assert_eq!(
        apply(&mut kernel, "2", &text()).unwrap().model,
        output.model
    );
}

#[test]
fn malformed_or_unbound_text_is_atomic() {
    let mut kernel = connected();
    kernel.ingest_server_frame(&frame(2, &text_view())).unwrap();
    let before = kernel.model().clone();
    for mutation in 0..17 {
        let mut bad = text();
        match mutation {
            0 => bad["schema_version"] = json!(2),
            1 => bad["root_epoch"] = json!("1"),
            2 => bad["match_id"] = json!("08".repeat(16)),
            3 => bad["viewer"] = json!(2),
            4 => bad["revision"] = json!("04"),
            5 => bad["projected_event"] = json!("2"),
            6 => bad["projection_epoch"] = json!("2"),
            7 => bad["cardpack_hash"] = json!("04".repeat(32)),
            8 => bad["objects"][0]["handle"] = json!("23"),
            9 => bad["triggers"][0]["option_id"] = json!(3),
            10 => bad["objects"][0]["rules_text"][0]["provenance"] = json!("hidden"),
            11 => bad["objects"][0]["rules_text"][0]["tokens"][0]["kind"] = json!("action"),
            12 => bad["objects"]
                .as_array_mut()
                .unwrap()
                .push(text()["objects"][0].clone()),
            13 => bad["triggers"] = json!([]),
            14 => bad["objects"][0]["rules_text"][0]["tokens"][0]["action"] = json!(1),
            15 => bad["action"] = json!(1),
            _ => bad["objects"][0]["handle"] = json!("022"),
        }
        assert!(
            apply(&mut kernel, "2", &bad).is_err(),
            "mutation {mutation}"
        );
        assert_eq!(*kernel.model(), before, "mutation {mutation}");
    }
    assert!(
        kernel
            .apply_player_view_text("2", "1", &vec![b' '; 1024 * 1024 + 1])
            .is_err()
    );
    assert!(kernel.apply_player_view_text("2", "01", b"{}").is_err());
    apply(&mut kernel, "2", &text()).unwrap();
}

#[test]
fn same_scope_redelivery_receipt_disconnect_and_restore_expire_text() {
    let mut kernel = connected();
    let view = text_view();
    kernel.ingest_server_frame(&frame(2, &view)).unwrap();
    kernel.ingest_server_frame(&frame(3, &view)).unwrap();
    assert!(apply(&mut kernel, "2", &text()).is_err());
    apply(&mut kernel, "3", &text()).unwrap();
    let checkpoint = kernel.checkpoint_json().unwrap();
    let mut restored = ClientKernel::restore(&MATCH_ID, &CONNECTION_ID, &checkpoint).unwrap();
    assert!(apply(&mut restored, "3", &text()).is_err());
    let mut receipt = server(
        4,
        4,
        server_envelope::Payload::CommandCommitted(protocol::CommandCommitted {}),
    );
    receipt.command_id = Some(core::ClientCommandId { value: 9 });
    kernel
        .ingest_server_frame(&receipt.encode_to_vec())
        .unwrap();
    assert!(apply(&mut kernel, "3", &text()).is_err());
    kernel.ingest_server_frame(&frame(5, &view)).unwrap();
    let closed = kernel.transport_closed();
    assert!(closed.effects.contains(&KernelEffect::InvalidatePlayerView));
    assert!(apply(&mut kernel, "5", &text()).is_err());
}

#[test]
fn a_gap_and_reannounced_parent_cannot_accept_old_text() {
    let mut kernel = connected();
    let mut view = text_view();
    kernel.ingest_server_frame(&frame(2, &view)).unwrap();
    view.decision_parent = Some(core::ClientCommandId { value: 11 });
    kernel.ingest_server_frame(&frame(3, &view)).unwrap();
    assert!(apply(&mut kernel, "2", &text()).is_err());
    apply(&mut kernel, "3", &text()).unwrap();
    let gap = kernel.ingest_server_frame(&frame(5, &view)).unwrap();
    assert!(gap.effects.contains(&KernelEffect::InvalidatePlayerView));
    assert!(apply(&mut kernel, "3", &text()).is_err());
}

#[test]
fn text_recipes_cannot_name_concealed_missing_or_duplicate_objects() {
    for mutation in 0..6 {
        let mut kernel = connected();
        let mut view = text_view();
        match mutation {
            0 => view.text_recipes[0].object.as_mut().unwrap().value = 23,
            1 => view.text_recipes.push(view.text_recipes[0].clone()),
            2 => view.trigger_text_recipes[0].candidate_id = 3,
            3 => view.text_recipes[0].text = None,
            4 => {
                let stack = &mut view.client.as_mut().unwrap().stack[0];
                stack.face_down = true;
                stack.definition = None;
            }
            _ => view
                .trigger_text_recipes
                .push(view.trigger_text_recipes[0].clone()),
        }
        assert!(kernel.ingest_server_frame(&frame(2, &view)).is_err());
        assert_eq!(kernel.model().revision, 0);
    }
    let mut legacy = connected_kernel();
    assert!(apply(&mut legacy, "2", &text()).is_err());
}
