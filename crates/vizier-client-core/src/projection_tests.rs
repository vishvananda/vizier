use super::*;

#[test]
fn stack_ability_source_and_exact_text_reach_the_frontend_model() {
    let mut kernel = connected_kernel();
    let mut projected = snapshot(4, 4_000_001);
    projected
        .client
        .as_mut()
        .expect("client")
        .stack
        .push(mtg::VisibleStackObject {
            handle: Some(core::ViewHandle { value: 42 }),
            lineage: 42,
            owner: Some(core::PlayerId { value: 1 }),
            controller: Some(core::PlayerId { value: 1 }),
            object_kind: Some(mtg::StackObjectKind::StackObjectActivatedAbility as i32),
            source_definition: Some(mtg::CardDefinitionId { value: 7 }),
            rules_text_complete: true,
            rules_text: vec![mtg::VisibleRulesTextBlock {
                tokens: vec![mtg::VisibleRulesTextToken {
                    kind: mtg::VisibleRulesTextTokenKind::Text as i32,
                    text: "Sacrifice Projection Relic: Draw two cards.".to_owned(),
                }],
                provenance: mtg::VisibleRulesTextProvenance::Printed as i32,
                ability: Some(mtg::AbilityDefinitionId { value: 8 }),
            }],
            ..mtg::VisibleStackObject::default()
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
        .expect("source snapshot");
    let ability = &output.model.stack[0];
    assert_eq!(ability.definition, None);
    assert_eq!(ability.source, None);
    assert_eq!(ability.source_definition, Some(7));
    assert_eq!(
        ability.object_kind.as_deref(),
        Some("stack_object_activated_ability")
    );
    assert!(ability.rules_text_complete);
    assert_eq!(ability.rules_text[0].ability, Some(8));
    assert_eq!(
        ability.rules_text[0].tokens[0].text,
        "Sacrifice Projection Relic: Draw two cards."
    );
    let json = serde_json::to_value(ability).expect("frontend JSON");
    assert_eq!(json["source_definition"], 7);
    assert_eq!(json["object_kind"], "stack_object_activated_ability");
    assert!(json.get("source").is_none());
}

#[test]
fn snapshot_renders_selected_mana_kind_on_action_offer() {
    let mut kernel = connected_kernel();
    let mut projected = snapshot(4, 4_000_001);
    projected
        .client
        .as_mut()
        .expect("client state")
        .battlefield
        .push(mtg::VisiblePermanent {
            lineage: 1,
            handle: Some(core::ViewHandle { value: 41 }),
            definition: Some(mtg::CardDefinitionId { value: 1 }),
            owner: Some(core::PlayerId { value: 1 }),
            controller: Some(core::PlayerId { value: 1 }),
            colors: vec![mtg::Color::Red as i32],
            ..mtg::VisiblePermanent::default()
        });
    projected
        .client
        .as_mut()
        .expect("client state")
        .permanent_details
        .push(mtg::VisiblePermanentDetail {
            handle: Some(core::ViewHandle { value: 41 }),
            rules_text: vec![mtg::VisibleRulesTextBlock {
                tokens: vec![
                    mtg::VisibleRulesTextToken {
                        kind: mtg::VisibleRulesTextTokenKind::TapSymbol as i32,
                        text: "{T}".to_owned(),
                    },
                    mtg::VisibleRulesTextToken {
                        kind: mtg::VisibleRulesTextTokenKind::Text as i32,
                        text: ": Add ".to_owned(),
                    },
                    mtg::VisibleRulesTextToken {
                        kind: mtg::VisibleRulesTextTokenKind::ManaSymbol as i32,
                        text: "{R}.".to_owned(),
                    },
                ],
                provenance: mtg::VisibleRulesTextProvenance::Granted as i32,
                ability: Some(mtg::AbilityDefinitionId { value: 7 }),
            }],
            rules_text_complete: true,
            ..mtg::VisiblePermanentDetail::default()
        });
    let action = &mut projected.client.as_mut().expect("client state").actions[0];
    action.kind = mtg::VisibleActionKind::ActivateManaAbility as i32;
    action.source = Some(core::ViewHandle { value: 41 });
    action.ability_ordinal = Some(0);
    action.mana_kind = Some(mtg::ManaKind::Red as i32);
    action.label = "Add red".to_owned();
    action.auto_payment_sources = vec![core::ViewHandle { value: 41 }];
    let payment_decision = mtg::TypedDecision {
        decision_revision: 4,
        subject: Some(core::PlayerId { value: 1 }),
        authority: Some(core::PlayerId { value: 1 }),
        cancelable: true,
        prompt: "Pay mana".to_owned(),
        decision: Some(core::DecisionId { value: 71 }),
        request: Some(mtg::typed_decision::Request::ManaPayment(
            mtg::ManaPaymentRequest {
                phyrexian_life_available: 0,
                kicker_available: false,
                second_kicker_available: false,
                replicate_available: Vec::new(),
                bargain_available: 0,
                buyback_available: false,
                remaining: vec![mtg::ManaRequirementView {
                    kind: mtg::ManaRequirementKind::Red as i32,
                    amount: 1,
                }],
                sources: vec![
                    mtg::ManaSourceOffer {
                        offer_id: Some(mtg::ManaSourceOfferId { value: 19 }),
                        source: Some(core::ViewHandle { value: 41 }),
                        effect_handle: None,
                        ability: "Tap".to_owned(),
                        output: "Add red".to_owned(),
                        restriction: String::new(),
                        ability_ordinal: 0,
                        mana_kind: Some(mtg::ManaKind::Red as i32),
                        mana_combination: None,
                        cost: String::new(),
                        triggered_mana_options: Vec::new(),
                        counter_payment_limit: None,
                        counter_payment_base: 0,
                        sacrifice: None,
                    },
                    mtg::ManaSourceOffer {
                        offer_id: Some(mtg::ManaSourceOfferId { value: 21 }),
                        source: None,
                        effect_handle: Some(7),
                        ability: "Channel".to_owned(),
                        output: "Add colorless".to_owned(),
                        restriction: String::new(),
                        ability_ordinal: 0,
                        mana_kind: Some(mtg::ManaKind::Colorless as i32),
                        mana_combination: None,
                        cost: "1 life".to_owned(),
                        triggered_mana_options: Vec::new(),
                        counter_payment_limit: None,
                        counter_payment_base: 0,
                        sacrifice: None,
                    },
                ],
                auto_pay_available: false,
                sacrifices: vec![mtg::SacrificeOffer {
                    offer_id: Some(mtg::ManaSourceOfferId { value: 20 }),
                    object: Some(core::ViewHandle { value: 41 }),
                    label: "Sacrifice creature".to_owned(),
                    counter: None,
                }],
                suggested_sources: vec![core::ViewHandle { value: 41 }],
                floating: Vec::new(),
                ..Default::default()
            },
        )),
    };
    projected.client.as_mut().expect("client state").decision = Some(payment_decision.clone());
    let snapshot = server(
        2,
        4,
        server_envelope::Payload::MtgSnapshot(MagicSnapshotPayload {
            snapshot: Some(projected),
        }),
    );

    let output = kernel
        .ingest_server_frame(&snapshot.encode_to_vec())
        .expect("snapshot");

    assert_eq!(output.model.actions[0].mana_kind.as_deref(), Some("red"));
    assert_eq!(output.model.actions[0].auto_payment_sources, [41]);
    assert_eq!(output.model.battlefield[0].colors, [mtg::Color::Red as i32]);
    assert_eq!(
        output.model.battlefield[0].rules_text[0].provenance,
        "granted"
    );
    assert_eq!(
        output.model.battlefield[0].rules_text[0].tokens[0].kind,
        "tap_symbol"
    );
    assert!(output.model.battlefield[0].rules_text_complete);
    assert!(output.model.decision.is_none());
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
    let output = kernel
        .ingest_server_frame(
            &server(
                3,
                4,
                server_envelope::Payload::Decision(protocol::DecisionRequest {
                    parent_command_id: Some(core::ClientCommandId { value: 1 }),
                    deadline_unix_ms: None,
                    decision: Some(protocol::decision_request::Decision::Mtg(payment_decision)),
                }),
            )
            .encode_to_vec(),
        )
        .expect("payment decision");
    let payment = output
        .model
        .decision
        .as_ref()
        .expect("decision")
        .payment
        .as_ref()
        .expect("payment");
    assert_eq!(payment.sources[0].mana_kind.as_deref(), Some("red"));
    assert_eq!(payment.sources[1].effect_handle, Some(7));
    let sacrifice = &payment.sacrifices[0];
    assert_eq!((sacrifice.offer_id, sacrifice.object), (20, 41));
    assert_eq!(payment.suggested_sources, [41]);
}

#[test]
fn selected_split_half_reaches_browser_model_without_text_matching() {
    for index in [None, Some(0), Some(1)] {
        let mut kernel = connected_kernel();
        let mut projected = snapshot(4, 4_000_001);
        projected
            .client
            .as_mut()
            .unwrap()
            .stack
            .push(mtg::VisibleStackObject {
                handle: Some(core::ViewHandle { value: 42 }),
                owner: Some(core::PlayerId { value: 1 }),
                controller: Some(core::PlayerId { value: 1 }),
                split_face_index: index,
                ..mtg::VisibleStackObject::default()
            });
        let frame = server(
            2,
            4,
            server_envelope::Payload::MtgSnapshot(MagicSnapshotPayload {
                snapshot: Some(projected),
            }),
        );
        let output = kernel.ingest_server_frame(&frame.encode_to_vec()).unwrap();
        let json = serde_json::to_value(&output.model.stack[0]).unwrap();
        assert_eq!(
            json.get("split_face_index")
                .and_then(serde_json::Value::as_u64),
            index.map(u64::from)
        );
    }
}
