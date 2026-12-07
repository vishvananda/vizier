use crate::{
    ActivationTracking, ReminderPolicy, RulesTextRenderer, build_catalog,
    compile_cardpack_artifact, compile_json_line, default_ruleset, draft_evidence, encode_cardpack,
    load_cardpack, ruleset_for_cards,
};

fn source(text: &str) -> String {
    serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000009177",
        "name": "Generic Exhaust Subject", "layout": "normal", "mana_cost": "{0}",
        "type_line": "Creature", "power": "2", "toughness": "3",
        "oracle_text": text, "keywords": ["Exhaust"]
    })
    .to_string()
}

pub(crate) fn exhaust_costs_effects_rendering_and_codec_round_trip() {
    let ruleset = default_ruleset().unwrap();
    for name in [
        "Generic Exhaust Subject",
        "Generic Exhaust Subject, Example",
    ] {
        let text = format!("Exhaust — {{3}}: Put a double strike counter on {name}.");
        let mut json: serde_json::Value = serde_json::from_str(&source(&text)).unwrap();
        json["name"] = "Generic Exhaust Subject, Example".into();
        let card = compile_json_line(&json.to_string(), &ruleset).unwrap();
        let linked = ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
        let catalog = build_catalog(vec![card], &linked).unwrap();
        let report =
            RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert!(report.is_complete());
        assert_eq!(report.plain_text(&catalog).unwrap(), text);
    }
    for text in [
        "Exhaust — {3}: Put a double strike counter on this creature.",
        "Exhaust — {3}{R}: Put two +1/+1 counters on this creature.",
        "Exhaust — {6}{G}: Put three +1/+1 counters on this creature.",
        "Exhaust — {T}, Sacrifice this creature: Draw a card.",
        "Exhaust — {T}: Add {C}.",
    ] {
        let json = source(text);
        let card = compile_json_line(&json, &ruleset).expect(text);
        assert_eq!(
            card.abilities[0].spec.activation.as_ref().unwrap().tracking,
            ActivationTracking::Exhaust
        );
        let linked = ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
        let catalog = build_catalog(vec![card.clone()], &linked).unwrap();
        let report =
            RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{text}: {:?}", report.errors);
        assert_eq!(report.plain_text(&catalog).unwrap(), text);
        let evidence = draft_evidence(&[card]).unwrap();
        let bytes = compile_cardpack_artifact(&json, &evidence).unwrap();
        let loaded = load_cardpack(&bytes).unwrap();
        assert_eq!(
            loaded.catalog.abilities[0]
                .activation
                .as_ref()
                .unwrap()
                .tracking,
            ActivationTracking::Exhaust
        );
        assert_eq!(encode_cardpack(&loaded).unwrap(), bytes);
    }
}

pub(crate) fn exhaust_reminder_multiple_abilities_and_near_misses() {
    let ruleset = default_ruleset().unwrap();
    let text = "Exhaust — {0}: Put a +1/+1 counter on this creature. (Activate each exhaust ability only once.)\nExhaust — {1}: Draw a card.";
    let card = compile_json_line(&source(text), &ruleset).unwrap();
    assert_eq!(card.abilities.len(), 2);
    assert!(
        card.abilities
            .iter()
            .all(|ability| ability.spec.activation.as_ref().unwrap().tracking
                == ActivationTracking::Exhaust)
    );
    for text in [
        "Exhaust",
        "Exhaust — Draw a card.",
        "Exhaustion — {0}: Draw a card.",
        "Exhaust — {0}: Draw a card. Activate only once each turn.",
    ] {
        assert!(
            compile_json_line(&source(text), &ruleset).is_err(),
            "{text}"
        );
    }
    let card = compile_json_line(&source("{0}: Draw a card."), &ruleset).unwrap();
    assert_eq!(
        card.abilities[0].spec.activation.as_ref().unwrap().tracking,
        ActivationTracking::None
    );
}

#[test]
fn exhaust_and_power_up_keep_distinct_tracking_in_one_cardpack() {
    let json = source(
        "Power-up — {0}: Put a +1/+1 counter on this creature.\nExhaust — {0}: Put a +1/+1 counter on this creature.",
    );
    let card = crate::compile_oracle_fixture(&json, &default_ruleset().unwrap()).unwrap();
    assert_eq!(card.abilities.len(), 2);
    let evidence = draft_evidence(&[card]).unwrap();
    let bytes = crate::compile_oracle_fixture_artifact(&json, &evidence).unwrap();
    let loaded = load_cardpack(&bytes).unwrap();
    let tracking = loaded
        .catalog
        .abilities
        .iter()
        .map(|ability| ability.activation.as_ref().unwrap().tracking)
        .collect::<Vec<_>>();
    assert_eq!(
        tracking,
        [ActivationTracking::PowerUp, ActivationTracking::Exhaust]
    );
    let mut changed = loaded.catalog.clone();
    changed.abilities[0].activation.as_mut().unwrap().tracking = ActivationTracking::Exhaust;
    assert_ne!(changed.canonical_hash(), loaded.catalog.canonical_hash());
    assert_eq!(encode_cardpack(&loaded).unwrap(), bytes);
}
