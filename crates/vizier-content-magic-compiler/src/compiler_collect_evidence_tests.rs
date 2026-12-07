use crate::{
    ReminderPolicy, RulesTextRenderer, compile_cardpack_artifact, compile_json_line,
    default_ruleset, draft_evidence, load_cardpack,
};

pub(crate) fn ward_threshold_cost_round_trips_and_renders_from_typed_payment() {
    for threshold in [1, 4, 10, 65535] {
        let text = format!("Ward—Collect evidence {threshold}.");
        let source = serde_json::json!({
            "oracle_id":"00000000-0000-4000-8000-000000005959",
            "name":"Generic Evidence Ward", "layout":"normal",
            "type_line":"Creature", "power":"2", "toughness":"2",
            "oracle_text":text, "keywords":["Ward", "Collect evidence"]
        })
        .to_string();
        let card = compile_json_line(&source, &default_ruleset().unwrap()).unwrap();
        let evidence = draft_evidence(&[card]).unwrap();
        let bytes = compile_cardpack_artifact(&source, &evidence).unwrap();
        let pack = load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&pack).unwrap(), bytes);
        let payment = pack.catalog.abilities[0]
            .resolution_payment
            .as_ref()
            .unwrap();
        assert_eq!(
            payment.cost,
            vizier_content_magic::ResolutionPaymentCost::CollectEvidence {
                minimum_mana_value: threshold,
                reflexive_ordinal: None
            }
        );
        let rendered = RulesTextRenderer::new(&pack.catalog, ReminderPolicy::None)
            .render_card(pack.catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(rendered.plain_text(&pack.catalog).unwrap(), text);
    }
}

pub(crate) fn optional_instruction_and_collection_trigger_round_trip_and_render() {
    let text = "At the beginning of combat on your turn, you may collect evidence 4.\nWhenever you collect evidence, investigate.";
    let source = serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-000000005960",
        "name":"Generic Evidence Investigator", "layout":"normal", "mana_cost":"{2}",
        "type_line":"Creature", "power":"2", "toughness":"2",
        "oracle_text":text, "keywords":["Collect evidence", "Investigate"]
    })
    .to_string();
    let card = compile_json_line(&source, &default_ruleset().unwrap()).unwrap();
    let evidence = draft_evidence(&[card]).unwrap();
    let bytes = compile_cardpack_artifact(&source, &evidence).unwrap();
    let pack = load_cardpack(&bytes).unwrap();
    assert_eq!(crate::encode_cardpack(&pack).unwrap(), bytes);
    assert!(
        pack.catalog.abilities.iter().any(|ability| ability
            .trigger
            .as_ref()
            .is_some_and(|trigger| trigger.event
                == vizier_content_magic::TriggerEventKind::EvidenceCollected))
    );
    let report = RulesTextRenderer::new(&pack.catalog, ReminderPolicy::None)
        .render_card(pack.catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    let expected = format!(
        "{text} (Create a Clue token. It's an artifact with \"{{2}}, Sacrifice this token: Draw a card.\")"
    );
    assert_eq!(report.plain_text(&pack.catalog).unwrap(), expected);
}

pub(crate) fn reflexive_and_alternative_costs_round_trip_from_generic_oracle() {
    for text in [
        "You may collect evidence 10 rather than pay the mana cost for spells you cast.",
        "Whenever this creature attacks, you may collect evidence 3. When you do, put a +1/+1 counter on target creature you control.",
    ] {
        let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000005969",
            "name":"Generic Collection Subject", "layout":"normal", "type_line":"Creature",
            "power":"2", "toughness":"3", "oracle_text":text, "keywords":["Collect evidence"]})
        .to_string();
        let compiled = compile_json_line(&source, &default_ruleset().unwrap()).unwrap();
        let evidence = draft_evidence(&[compiled]).unwrap();
        let bytes = compile_cardpack_artifact(&source, &evidence).unwrap();
        let pack = load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&pack).unwrap(), bytes);
        let report = RulesTextRenderer::new(&pack.catalog, ReminderPolicy::None)
            .render_card(pack.catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(report.plain_text(&pack.catalog).unwrap(), text);
    }
}
